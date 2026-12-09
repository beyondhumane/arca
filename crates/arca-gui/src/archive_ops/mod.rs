//! Blocking archive jobs and their command-line entry points.

mod comments;
#[cfg(test)]
mod comments_tests;
mod edit;
#[cfg(test)]
mod edit_tests;
mod io;
#[cfg(all(test, feature = "rar"))]
mod rar_tests;
mod repair;
#[cfg(test)]
mod repair_tests;
#[cfg(test)]
mod sevenz_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
mod streams_tests;
#[cfg(test)]
mod xz_tests;
pub(crate) use comments::{notice_line, read_comments, Comments};
pub(crate) use edit::{can_edit, editable};
pub(crate) use io::*;
pub(crate) use repair::{repairable, repaired_name};

use crate::i18n::Strings;
use crate::{archive_stem, detect, human, moved_name, sum_for, Format, INSTALLER_LIMIT};
use arca_core::{Codec, Level};
use std::collections::HashSet;
use std::fs;
#[cfg(test)]
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

/// What a new RAR can have that the other formats have no place for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RarExtras {
    pub(crate) solid: bool,
    pub(crate) recovery: Option<u8>,
}

pub(crate) enum Job {
    Extract {
        archives: Vec<PathBuf>,
        dest: Destination,
        password: Option<String>,
    },
    Test {
        archive: PathBuf,
        password: Option<String>,
        // The names to check, or all of them. A selection is checked by walking
        // the whole archive and skipping what is not in the set: the entries
        // have to be read in the order they are filed anyway.
        only: Option<HashSet<String>>,
    },
    // Rewriting an archive with a different password, or with none.
    Password {
        archive: PathBuf,
        current: Option<String>,
        new: Option<String>,
    },
    // Taking entries out. A zip has no hole to leave behind, so this rebuilds
    // the archive without them.
    Delete {
        archive: PathBuf,
        names: Vec<String>,
        password: Option<String>,
    },
    CopyTo {
        archive: PathBuf,
        dest: PathBuf,
    },
    // Getting the new version. Not a job that ends in a text to show: it ends
    // in an installer to run, and running it closes Arca.
    Update {
        tag: String,
        installer: String,
        sums: String,
    },
    // Dragging entries onto a folder of the same archive.
    Move {
        archive: PathBuf,
        // Pairs of what a name is now and what it becomes, without the slash a
        // folder carries: both spellings are handled where the move is made.
        moves: Vec<(String, String)>,
        password: Option<String>,
    },
    NewFolder {
        archive: PathBuf,
        // The whole path with the slash already on it, worked out where the
        // folder you are looking at is known.
        name: String,
        password: Option<String>,
    },
    Rename {
        archive: PathBuf,
        // Both are full paths inside the archive, not the names on their own:
        // renaming happens in the folder you are looking at and the entries are
        // stored by their whole path.
        from: String,
        to: String,
        // A folder is not one entry but everything filed under it, so the whole
        // branch moves. There is no entry for it to be renamed on its own.
        folder: bool,
        password: Option<String>,
    },
    Compress {
        out: PathBuf,
        inputs: Vec<PathBuf>,
        format: Format,
        codec: Codec,
        // What a 7z is compressed with; the other formats ignore it.
        sevenz: arca_7z::Compression,
        level: Level,
        password: Option<String>,
        hide_names: bool,
        // What only a RAR takes; the other formats ignore it.
        rar: RarExtras,
        volume: Option<u64>,
    },
    // Putting files in. Same rebuild as Delete, and for the same reason: the
    // central directory is at the end of the file.
    Add {
        archive: PathBuf,
        inputs: Vec<PathBuf>,
        // Where inside the archive they land, which is the folder the window is
        // showing. Empty means the root.
        dir: String,
        codec: Codec,
        level: Level,
        password: Option<String>,
    },
    Comment {
        archive: PathBuf,
        entry: Option<String>,
        text: String,
        password: Option<String>,
    },
    Repair {
        archive: PathBuf,
        out: PathBuf,
        password: Option<String>,
    },
}

fn rename_entry_name(name: &str, from: &str, to: &str, folder: bool) -> String {
    let from = from.trim_end_matches('/');
    let to = to.trim_end_matches('/');
    if !folder {
        return if name == from {
            to.to_string()
        } else {
            name.to_string()
        };
    }
    let under = format!("{from}/");
    let moved = format!("{to}/");
    if name == from || name == under {
        moved
    } else if let Some(rest) = name.strip_prefix(&under) {
        format!("{moved}{rest}")
    } else {
        name.to_string()
    }
}

pub(crate) enum Startup {
    Browse(Option<PathBuf>),
    Run(Job),
    Add(Vec<PathBuf>),
}

pub(crate) fn quick_output(inputs: &[PathBuf], format: Format) -> PathBuf {
    let first = &inputs[0];
    let dir = first.parent().map(PathBuf::from).unwrap_or_default();
    let stem = if inputs.len() == 1 {
        let name = first
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into());
        if first.is_dir() || format.stream_tar().is_some() {
            name
        } else {
            Path::new(&name)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or(name)
        }
    } else {
        dir.file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into())
    };
    dir.join(format!("{stem}.{}", format.extension()))
}

pub(crate) fn parse_args() -> Startup {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Startup::Browse(None);
    }
    let rest: Vec<PathBuf> = args[1..].iter().map(PathBuf::from).collect();
    match args[0].as_str() {
        "--extract-here" if !rest.is_empty() => Startup::Run(Job::Extract {
            archives: rest,
            dest: Destination::Beside,
            password: None,
        }),
        "--extract-to-folder" if !rest.is_empty() => Startup::Run(Job::Extract {
            archives: rest,
            dest: Destination::Subfolder,
            password: None,
        }),
        "--test" if !rest.is_empty() => Startup::Run(Job::Test {
            archive: rest[0].clone(),
            only: None,
            password: None,
        }),
        "--add" if !rest.is_empty() => Startup::Add(rest),
        "--add-quick" if !rest.is_empty() => Startup::Run(Job::Compress {
            out: quick_output(&rest, Format::Zip),
            inputs: rest,
            format: Format::Zip,
            codec: Codec::Deflate,
            sevenz: arca_7z::Compression::Lzma2,
            level: Level::NORMAL,
            password: None,
            hide_names: false,
            rar: RarExtras::default(),
            volume: None,
        }),
        other if !other.starts_with("--") => Startup::Browse(Some(PathBuf::from(other))),
        _ => Startup::Browse(None),
    }
}

pub(crate) fn fill(template: &str, pairs: &[(&str, &str)]) -> String {
    let mut s = template.to_string();
    for (key, value) in pairs {
        s = s.replace(&format!("{{{key}}}"), value);
    }
    s
}

/// Gets the installer and checks it against the sums published beside it.
///
/// That protects against a download cut short or corrupted on the way. It does
/// not protect against a poisoned release, because the sum comes from the same
/// place as the file: for that these binaries would have to be signed, and they
/// are not yet.
pub(crate) fn download_update(
    installer: &str,
    sums: &str,
    s: &'static Strings,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> std::result::Result<PathBuf, String> {
    use sha2::{Digest, Sha256};

    let agent = format!("Arca/{}", crate::controller::VERSION);
    let name = installer
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .ok_or_else(|| s.update_failed.to_string())?;

    // The sums first, which are four lines: if those cannot be fetched there is
    // no sense in pulling five megabytes down to not be able to check them.
    let listing = arca_net::get(sums, &agent).map_err(|_| s.update_failed.to_string())?;
    let want = sum_for(&listing, name).ok_or_else(|| s.update_failed.to_string())?;

    let body = arca_net::fetch(installer, &agent, INSTALLER_LIMIT, &|so_far, total| {
        notify(so_far, total.unwrap_or(0), name)
    })
    .map_err(|_| s.update_failed.to_string())?;

    let got: [u8; 32] = Sha256::digest(&body).into();
    if got != want {
        return Err(s.update_tampered.to_string());
    }

    let path = std::env::temp_dir().join(name);
    fs::write(&path, &body).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Runs the installer and stands aside.
///
/// `/update=1` is ours, not Inno's, and tells the installer to open Arca again
/// when it finishes. The Explorer is never closed by the installer: it moves
/// the shell menu DLL it holds aside instead.
///
/// Arca is deliberately not closed here: Inno sees that the program it is about
/// to replace is open and closes it itself.
#[cfg(windows)]
pub(crate) fn install_update(path: &Path, _s: &'static Strings) -> std::result::Result<(), String> {
    std::process::Command::new(path)
        .args([
            "/VERYSILENT",
            "/NOCANCEL",
            "/NORESTART",
            // Not the Restart Manager: the installer reopens Arca itself with
            // /update=1, and both doing it would give two windows.
            "/NORESTARTAPPLICATIONS",
            "/update=1",
        ])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Puts the new version where this one is.
///
/// An AppImage is one file and is swapped for the new one. Otherwise the
/// tar.gz holds the two binaries, which go next to the running one: the old
/// file is renamed aside first, because a running program can be renamed but
/// not written over, and the new one takes its place. The copy that is
/// running keeps running until it is closed; the next start is the new one.
#[cfg(not(windows))]
pub(crate) fn install_update(path: &Path, s: &'static Strings) -> std::result::Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
        if path.extension().is_some_and(|ext| ext == "AppImage") {
            return replace_binary(path, &appimage).map_err(|error| update_error(error, s));
        }
    }
    let dir = exe.parent().ok_or_else(|| s.update_failed.to_string())?;
    let unpack = std::env::temp_dir().join(format!("arca-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&unpack);
    fs::create_dir_all(&unpack).map_err(|e| e.to_string())?;
    let unpacked = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(path)
        .arg("-C")
        .arg(&unpack)
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !unpacked {
        let _ = fs::remove_dir_all(&unpack);
        return Err(s.update_failed.to_string());
    }
    let mut outcome = Ok(());
    for name in ["arca-gui", "arca"] {
        let Some(new) = find_file(&unpack, name, 2) else {
            continue;
        };
        if let Err(error) = replace_binary(&new, &dir.join(name)) {
            outcome = Err(update_error(error, s));
            break;
        }
    }
    let _ = fs::remove_dir_all(&unpack);
    let _ = fs::remove_file(path);
    outcome
}

#[cfg(not(windows))]
fn update_error(error: std::io::Error, s: &Strings) -> String {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        s.update_unwritable.to_string()
    } else {
        error.to_string()
    }
}

#[cfg(not(windows))]
fn find_file(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
        if path.is_dir() && depth > 0 {
            if let Some(found) = find_file(&path, name, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn replace_binary(new: &Path, target: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let staged = target.with_extension("arca-new");
    let aside = target.with_extension("arca-old");
    fs::copy(new, &staged)?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
    let _ = fs::remove_file(&aside);
    if target.exists() {
        fs::rename(target, &aside)?;
    }
    if let Err(error) = fs::rename(&staged, target) {
        let _ = fs::rename(&aside, target);
        let _ = fs::remove_file(&staged);
        return Err(error);
    }
    let _ = fs::remove_file(&aside);
    Ok(())
}

pub(crate) fn run_job_blocking(
    job: Job,
    s: &'static Strings,
    // Told how far along this is, and answers whether to carry on. False is
    // somebody pressing stop.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    ask: &dyn Fn(&Path) -> Answer,
) -> std::result::Result<String, String> {
    let mutation = match &job {
        Job::Password { archive, .. }
        | Job::Delete { archive, .. }
        | Job::Rename { archive, .. }
        | Job::Move { archive, .. }
        | Job::NewFolder { archive, .. }
        | Job::Add { archive, .. }
        | Job::Comment { archive, .. } => Some(archive),
        _ => None,
    };
    if let Some(format) = mutation.and_then(|p| detect(p)).filter(|f| !f.can_write()) {
        return Err(format.read_only().to_string());
    }
    match job {
        Job::Extract {
            archives,
            dest,
            password,
        } => {
            let archives = crate::model::one_per_set(archives);
            if archives.is_empty() {
                return Err(s.nothing_to_do.to_string());
            }
            if archives.iter().any(|a| detect(a).is_none()) {
                return Err(s.unknown_format.to_string());
            }
            let mut total = 0u64;
            let mut last = PathBuf::new();
            for a in &archives {
                let base = a.parent().map(PathBuf::from).unwrap_or_default();
                let target = match dest {
                    Destination::Beside => base,
                    Destination::Subfolder => base.join(archive_stem(a)),
                };
                total += extract(a, &target, &[], notify, ask, password.as_deref())
                    .map_err(|e| e.to_string())?;
                last = target;
            }
            Ok(fill(
                s.extracted_to,
                &[
                    ("size", &human(total)),
                    ("dest", &last.display().to_string()),
                ],
            ))
        }
        Job::Test {
            archive,
            only,
            password,
        } => {
            if detect(&archive).is_none() {
                return Err(s.unknown_format.to_string());
            }
            let (good, bad) = test_archive(&archive, only.as_ref(), password.as_deref(), notify)
                .map_err(|e| e.to_string())?;
            if bad.is_empty() {
                Ok(fill(s.verified_ok, &[("n", &good.to_string())]))
            } else {
                Err(format!(
                    "{}: {}",
                    fill(
                        s.errors_found,
                        &[("good", &good.to_string()), ("bad", &bad.len().to_string())]
                    ),
                    bad.join("; ")
                ))
            }
        }
        // Built next to the original and read back in full before it replaces
        // it. The archive is the only copy of what is inside it.
        Job::Password {
            archive,
            current,
            new,
        } => {
            if detect(&archive) != Some(Format::Zip) {
                return Err(s.only_zip_can_change.to_string());
            }
            rewrite_zip(&archive, |temp| {
                arca_zip::rewrite_password(
                    &archive,
                    temp,
                    current.as_deref(),
                    new.as_deref(),
                    notify,
                )
            })?;
            let name = archive
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            Ok(fill(
                if new.is_some() {
                    s.password_set
                } else {
                    s.password_removed
                },
                &[("name", &name)],
            ))
        }
        // Same shape as the password rewrite, and the same care: the archive
        // is the only copy of what is inside it, so the new one is built
        // alongside, read back in full, and only then moved over.
        Job::Delete {
            archive,
            names,
            password,
        } => {
            if !detect(&archive).is_some_and(editable) {
                return Err(s.only_archives_change.to_string());
            }
            let doomed: HashSet<String> = names.into_iter().collect();
            rewrite_zip(&archive, |temp| {
                edit::remove_entries(
                    &archive,
                    temp,
                    password.as_deref(),
                    &|e| !doomed.contains(&e.name),
                    notify,
                )
            })?;
            let gone = doomed.len();
            Ok(fill(s.deleted, &[("n", &gone.to_string())]))
        }
        Job::CopyTo { archive, dest } => {
            // Copied by hand rather than with `fs::copy`, which says nothing
            // until it is finished: a three gigabyte archive would be a window
            // that had stopped answering for a minute. This one has a bar and a
            // way out, like everything else that takes a while.
            //
            // A split set comes out joined into one file: its first part alone
            // would be a truncated archive.
            let total = arca_core::volumes::open(&archive)
                .and_then(|source| Ok(source.len()?))
                .unwrap_or(0);
            let name = dest
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            // Staged rather than created in place: the destination can be the
            // archive itself under another spelling of its path, and creating
            // it would truncate the only copy before a byte had been read.
            let copied = io::staged(&dest, |mut to| -> arca_core::Result<u64> {
                let mut from = BufReader::with_capacity(BUF, arca_core::volumes::open(&archive)?);
                let mut buf = vec![0u8; BUF];
                let mut done = 0u64;
                loop {
                    let n = from.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    to.write_all(&buf[..n])?;
                    done += n as u64;
                    // The counters are whole megabytes: a bar that redraws once
                    // per sixty-four kilobytes is a bar drawing itself instead
                    // of the copy getting on with it.
                    if !notify(
                        (done / (1 << 20)) as usize,
                        (total / (1 << 20)).max(1) as usize,
                        &name,
                    ) {
                        return Err(arca_core::Error::Cancelled);
                    }
                }
                to.flush()?;
                Ok(done)
            });
            match copied {
                Ok(bytes) => Ok(fill(
                    s.copied_to,
                    &[
                        ("size", &human(bytes)),
                        ("dest", &dest.display().to_string()),
                    ],
                )),
                Err(e) => Err(match e {
                    arca_core::Error::Io(e) => e.to_string(),
                    e => e.to_string(),
                }),
            }
        }
        Job::Rename {
            archive,
            from,
            to,
            folder,
            password,
        } => {
            if !detect(&archive).is_some_and(editable) {
                return Err(s.only_archives_change.to_string());
            }
            // A folder answers to two spellings: some tools file an entry for
            // the folder itself with a slash on the end, others only file what
            // is inside it. Both have to move, and neither can be assumed.
            let rename = |name: &str| rename_entry_name(name, &from, &to, folder);
            rewrite_zip(&archive, |temp| {
                edit::rename_entries(
                    &archive,
                    temp,
                    password.as_deref(),
                    &|e| rename(&e.name),
                    notify,
                )
            })?;
            // Nothing to say: the new name is in the list, which is where the
            // eye already is. An empty word here leaves the summary of the
            // archive standing, which is what the bar is for.
            Ok(String::new())
        }
        Job::Compress {
            out,
            inputs,
            format,
            codec,
            sevenz,
            level,
            password,
            hide_names,
            rar,
            volume,
        } => {
            if inputs.is_empty() {
                return Err(s.nothing_to_do.to_string());
            }
            if let Some(tar) = format.stream_tar() {
                if !(inputs.len() == 1 && inputs[0].is_file()) {
                    return Err(fill(
                        s.stream_one_file,
                        &[("format", format.label()), ("tar", tar.label())],
                    ));
                }
            }
            let (from, to) = compress_with(
                &out,
                volume,
                &inputs,
                format,
                (codec, sevenz, rar),
                level,
                notify,
                (password.as_deref(), hide_names),
            )
            .map_err(|e| e.to_string())?;
            let pct = if from == 0 {
                0.0
            } else {
                (1.0 - to as f64 / from as f64) * 100.0
            };
            Ok(fill(
                s.created,
                &[
                    (
                        "name",
                        &created_first(&out, format, volume).display().to_string(),
                    ),
                    ("from", &human(from)),
                    ("to", &human(to)),
                    ("pct", &format!("{pct:.1}%")),
                ],
            ))
        }
        // Same care as Delete and the password rewrite: built alongside, read
        // back in full, and only then moved over the original.
        Job::Add {
            archive,
            inputs,
            dir,
            codec,
            level,
            password,
        } => {
            if !detect(&archive).is_some_and(editable) {
                return Err(s.only_archives_change.to_string());
            }
            if inputs.is_empty() {
                return Err(s.nothing_to_do.to_string());
            }
            let extra: Vec<arca_zip::Addition> = collect_tree(&inputs)
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|(source, name)| arca_zip::Addition {
                    source: (!name.ends_with('/')).then_some(source),
                    name: format!("{dir}{name}"),
                    codec,
                    level,
                })
                .collect();
            if extra.is_empty() {
                return Err(s.nothing_to_do.to_string());
            }
            let files = extra.iter().filter(|a| a.source.is_some()).count();
            let n = if files == 0 { extra.len() } else { files };
            rewrite_zip(&archive, |temp| {
                edit::add_entries(&archive, temp, password.as_deref(), &extra, notify)
            })?;
            Ok(fill(s.added, &[("n", &n.to_string())]))
        }
        Job::Comment {
            archive,
            entry,
            text,
            ..
        } => {
            if detect(&archive) != Some(Format::Zip) {
                return Err(s.comment_only_zip.to_string());
            }
            let comments = arca_zip::Comments {
                archive: entry.is_none().then_some(text.as_bytes()),
                entry: entry.as_deref().map(|name| (name, text.as_bytes())),
            };
            rewrite_zip(&archive, |temp| {
                arca_zip::set_comments(&archive, temp, &comments, notify)
            })?;
            Ok(s.comment_saved.to_string())
        }
        Job::Repair {
            archive,
            out,
            password,
        } => repair::repair(&archive, &out, password.as_deref(), s, notify).map(|(text, _)| text),
        // Not reached: getting the new version is handled earlier, on the
        // thread that starts the job, because it ends in a file to run and not
        // in a text to show.
        Job::Update { .. } => Err(s.update_failed.to_string()),
        Job::Move {
            archive,
            moves,
            password,
        } => {
            if !detect(&archive).is_some_and(editable) {
                return Err(s.only_archives_change.to_string());
            }
            // All of them in one pass. Moving is renaming with a different
            // folder in front, and renaming is a rewrite of the whole archive:
            // five files moved one at a time would be five rewrites.
            rewrite_zip(&archive, |temp| {
                edit::rename_entries(
                    &archive,
                    temp,
                    password.as_deref(),
                    &|e| moved_name(&e.name, &moves),
                    notify,
                )
            })?;
            // The list says where everything is now, which is the whole answer.
            Ok(String::new())
        }
        Job::NewFolder {
            archive,
            name,
            password,
        } => {
            if !detect(&archive).is_some_and(editable) {
                return Err(s.only_archives_change.to_string());
            }
            let extra = [arca_zip::Addition {
                // No file behind it: a folder in a zip is a name and nothing
                // else.
                source: None,
                name,
                codec: Codec::Store,
                level: Level::STORE,
            }];
            rewrite_zip(&archive, |temp| {
                edit::add_entries(&archive, temp, password.as_deref(), &extra, notify)
            })?;
            // Nothing to say: the folder is in the list, which is where the eye
            // already is.
            Ok(String::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{rename_entry_name, run_job_blocking, Answer, Job};
    use crate::i18n::{strings, Lang};
    use crate::test_support::Room;
    use std::fs;

    fn copy(room: &Room, carry_on: bool) -> (std::path::PathBuf, Result<String, String>) {
        let archive = room.path("source.zip");
        let dest = room.path("copy.zip");
        if !carry_on {
            fs::write(&archive, vec![7u8; 2 << 20]).unwrap();
        }
        let result = run_job_blocking(
            Job::CopyTo {
                archive,
                dest: dest.clone(),
            },
            strings(Lang::En),
            &move |_, _, _| carry_on,
            &|_| Answer::Cancel,
        );
        (dest, result)
    }

    #[test]
    fn stopped_copy_reports_cancelled_and_removes_the_partial_file() {
        let room = Room::new();
        let (dest, result) = copy(&room, false);
        assert_eq!(result, Err(arca_core::Error::Cancelled.to_string()));
        assert!(!dest.exists());
    }

    #[test]
    fn copy_onto_the_archive_under_another_spelling_keeps_it() {
        let room = Room::new();
        let archive = room.path("source.zip");
        let body = vec![7u8; 3 << 20];
        fs::write(&archive, &body).unwrap();
        fs::create_dir(room.path("sub")).unwrap();
        let dest = room.path("sub").join("..").join("source.zip");
        assert_ne!(dest, archive);
        let result = run_job_blocking(
            Job::CopyTo {
                archive: archive.clone(),
                dest: dest.clone(),
            },
            strings(Lang::En),
            &|_, _, _| true,
            &|_| Answer::Cancel,
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(fs::read(&archive).unwrap(), body);
        assert!(!room.path("source.zip.arca-new").exists());
    }

    #[test]
    fn failed_copy_reports_the_io_error_itself() {
        let room = Room::new();
        let (dest, result) = copy(&room, true);
        let expected = fs::File::open(room.path("source.zip"))
            .unwrap_err()
            .to_string();
        assert_eq!(result, Err(expected));
        assert!(!dest.exists());
    }

    #[cfg(not(windows))]
    #[test]
    fn update_error_only_calls_permission_denied_unwritable() {
        use std::io::{Error, ErrorKind};
        let s = crate::i18n::strings(crate::i18n::Lang::En);
        assert_eq!(
            super::update_error(Error::from(ErrorKind::PermissionDenied), s),
            s.update_unwritable
        );
        let full = Error::new(ErrorKind::StorageFull, "no space left on device");
        assert_eq!(super::update_error(full, s), "no space left on device");
    }

    #[test]
    fn folder_rename_handles_the_row_path_trailing_slash() {
        assert_eq!(
            rename_entry_name(
                "Big Ambitions/Big Ambitions_Data/file",
                "Big Ambitions/",
                "Renamed",
                true
            ),
            "Renamed/Big Ambitions_Data/file"
        );
        assert_eq!(
            rename_entry_name("Big Ambitions/", "Big Ambitions/", "Renamed", true),
            "Renamed/"
        );
    }

    #[test]
    fn file_rename_only_changes_the_exact_entry() {
        assert_eq!(
            rename_entry_name("folder/file.txt", "folder/file.txt", "new.txt", false),
            "new.txt"
        );
        assert_eq!(
            rename_entry_name("folder/file.txt.bak", "folder/file.txt", "new.txt", false),
            "folder/file.txt.bak"
        );
    }

    fn zip_with_comment(room: &Room, name: &str, comment: &[u8]) -> std::path::PathBuf {
        let path = room.path(name);
        let mut w = arca_zip::ZipWriter::new(fs::File::create(&path).unwrap());
        w.add(
            "a.txt",
            &b"a"[..],
            arca_core::Codec::Store,
            arca_core::Level::STORE,
            None,
        )
        .unwrap();
        w.set_comment(comment).unwrap();
        w.finish().unwrap();
        path
    }

    fn notice(archive: &std::path::Path, label: &str) -> Option<String> {
        let (_, notices, _) = super::listing(archive, None, &|_, _, _| true, label).ok()?;
        notices.into_iter().next()
    }

    #[test]
    fn a_zip_comment_becomes_one_clean_status_line() {
        let room = Room::new();
        let label = strings(Lang::Es).archive_comment_word;
        let commented = zip_with_comment(&room, "c.zip", b"line one\r\n\x1b[31mline two\t ");
        assert_eq!(
            notice(&commented, label).as_deref(),
            Some("Comentario del archivo: line one [31mline two")
        );
        let (entries, _, comments) =
            super::listing(&commented, None, &|_, _, _| true, label).unwrap();
        assert_eq!(entries.len(), 1);
        let comments = comments.unwrap();
        assert!(comments.archive.starts_with("line one"));
        assert!(comments.archive.ends_with("line two\t "));

        let long = zip_with_comment(&room, "long.zip", &[b'x'; 500]);
        let cut = notice(&long, "C").unwrap();
        assert_eq!(cut.chars().count(), "C: ".len() + 160 + 1);
        assert!(cut.ends_with('…'));

        let plain = zip_with_comment(&room, "plain.zip", b"");
        assert_eq!(notice(&plain, label), None);
        let tar = room.path("not.tar");
        fs::write(&tar, b"").unwrap();
        assert_eq!(notice(&tar, label), None);
    }
}
