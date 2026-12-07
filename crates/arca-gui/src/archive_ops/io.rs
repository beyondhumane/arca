//! Archive readers, extractors, and filesystem writers.

use crate::{archive_stem, container_of, detect, Container, Format, Message};
use arca_core::volumes::Output;
use arca_core::{Codec, Entry, Level};
use arca_tar::{TarReader, TarWriter};
use arca_zip::ZipArchive;
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;

pub(crate) const BUF: usize = 256 * 1024;

// Bytes of one entry between two looks at "carry on?". Progress is otherwise
// only reported between entries, so one huge file would be written to the end
// whatever the answer was.
const STEP: u64 = 4 << 20;

struct Watched<'a, W: Write> {
    inner: W,
    notify: &'a (dyn Fn(usize, usize, &str) -> bool + Sync),
    progress: (usize, usize, &'a str),
    since: u64,
    cancelled: bool,
}

impl<W: Write> Write for Watched<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.since >= STEP {
            self.since = 0;
            let (done, total, name) = self.progress;
            if !(self.notify)(done, total, name) {
                self.cancelled = true;
                // Not `Interrupted`: `io::copy` and `write_all` retry that one.
                return Err(std::io::Error::other("cancelled"));
            }
        }
        let n = self.inner.write(buf)?;
        self.since += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

// Writes one entry to `path` while keeping `notify` in the loop, so a pause
// holds and a stop lands inside the file rather than after it. A stop, like
// any other failure, takes the half-written file away with it, and a file that
// was already there and answered Replace stays untouched until the entry has
// come out whole. `stamp` is the time and, where the format keeps them, the
// Unix permissions to give it.
fn unpack(
    path: &Path,
    (mtime, mode): (Option<i64>, Option<u32>),
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    progress: (usize, usize, &str),
    fill: impl FnOnce(&mut dyn Write) -> arca_core::Result<u64>,
) -> arca_core::Result<u64> {
    let write = |file: &mut File| -> arca_core::Result<u64> {
        let mut out = Watched {
            inner: BufWriter::with_capacity(BUF, &mut *file),
            notify,
            progress,
            since: 0,
            cancelled: false,
        };
        let result = fill(&mut out);
        let Watched {
            inner, cancelled, ..
        } = out;
        if cancelled {
            return Err(arca_core::Error::Cancelled);
        }
        let n = result?;
        let file = inner.into_inner().map_err(|e| e.into_error())?;
        arca_core::extraction::set_mtime(file, mtime);
        arca_core::extraction::set_executable(file, mode);
        Ok(n)
    };
    arca_core::extraction::write_new_or_staged(path, write)
}

pub(crate) fn open_source(archive: &Path, format: Format) -> arca_core::Result<Box<dyn Read>> {
    if arca_stream::handles(format) {
        return Ok(arca_stream::open(archive, format)?);
    }
    let f = BufReader::with_capacity(BUF, arca_core::volumes::open(archive)?);
    Ok(match format {
        Format::TarGz => Box::new(flate2::read::MultiGzDecoder::new(f)),
        _ => Box::new(f),
    })
}

/// Passes the bytes through and asks `notify` every few megabytes whether to
/// carry on, so one large stream can still be stopped halfway.
pub(crate) struct Paced<'a, R> {
    inner: R,
    name: &'a str,
    notify: &'a (dyn Fn(usize, usize, &str) -> bool + Sync),
    at: (usize, usize),
    since: u64,
    stopped: bool,
}

impl<'a, R: Read> Paced<'a, R> {
    pub(crate) fn new(
        inner: R,
        name: &'a str,
        notify: &'a (dyn Fn(usize, usize, &str) -> bool + Sync),
    ) -> Self {
        Self {
            inner,
            name,
            notify,
            at: (0, 1),
            since: 0,
            stopped: false,
        }
    }

    /// Reports the stream as entry `done` of `total` rather than the only one.
    fn at(mut self, done: usize, total: usize) -> Self {
        self.at = (done, total);
        self
    }

    pub(crate) fn check<T>(&self, result: arca_core::Result<T>) -> arca_core::Result<T> {
        if self.stopped {
            return Err(arca_core::Error::Cancelled);
        }
        result
    }
}

impl<R: Read> Read for Paced<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.since >= STEP {
            self.since = 0;
            if !(self.notify)(self.at.0, self.at.1, self.name) {
                self.stopped = true;
                return Err(std::io::Error::other("cancelled"));
            }
        }
        let n = self.inner.read(buf)?;
        if n == 0 && !buf.is_empty() && !(self.notify)(self.at.0, self.at.1, self.name) {
            self.stopped = true;
            return Err(std::io::Error::other("cancelled"));
        }
        self.since += n as u64;
        Ok(n)
    }
}

fn staged_path(out: &Path) -> PathBuf {
    let mut name = out.file_name().unwrap_or_default().to_os_string();
    name.push(".arca-new");
    out.with_file_name(name)
}

// Written under a temporary name beside `out` and renamed once complete, so a
// stop or a failure halfway leaves no truncated archive under the real name.
pub(crate) fn staged<T>(
    out: &Path,
    write: impl FnOnce(BufWriter<Output>) -> arca_core::Result<T>,
) -> arca_core::Result<T> {
    staged_parts(out, None, write).map(|(v, _)| v)
}

// The same, cut into parts of `volume` bytes when there is one. Whoever calls
// this has already asked before replacing an existing set. Answers with the
// bytes written in all.
fn staged_parts<T>(
    out: &Path,
    volume: Option<u64>,
    write: impl FnOnce(BufWriter<Output>) -> arca_core::Result<T>,
) -> arca_core::Result<(T, u64)> {
    arca_core::volumes::staged(out, volume, true, |o| {
        write(BufWriter::with_capacity(BUF, o))
    })
}

pub(crate) fn list_entries(
    archive: &Path,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> arca_core::Result<(Vec<Entry>, Vec<String>)> {
    let Some(format) = detect(archive) else {
        return Err(arca_core::Error::Unsupported(format!(
            "unrecognized extension in '{}'",
            archive.display()
        )));
    };
    match format.container() {
        Container::Rar => {
            let a = arca_rar::RarArchive::open_with_progress(archive, password, notify)?;
            Ok((a.entries().to_vec(), Vec::new()))
        }
        Container::Iso => {
            let a = arca_iso::IsoArchive::open_with_progress(archive, notify)?;
            Ok((a.entries().to_vec(), a.notices().to_vec()))
        }
        Container::Extra => {
            let a = arca_extra::ExtraArchive::open_with_progress(archive, format, notify)?;
            Ok((a.entries().to_vec(), a.notices().to_vec()))
        }
        Container::Disk => {
            let a = arca_disk::DiskArchive::open_with_progress(archive, format, notify)?;
            Ok((a.entries().to_vec(), a.notices().to_vec()))
        }
        Container::Zip => Ok((
            ZipArchive::open(arca_core::volumes::open(archive)?)?
                .entries()
                .to_vec(),
            Vec::new(),
        )),
        Container::SevenZ => Ok((
            arca_7z::SevenZArchive::open(arca_core::volumes::open(archive)?, password)?
                .entries()
                .to_vec(),
            Vec::new(),
        )),
        Container::Gz | Container::Xz | Container::Bz2 | Container::Zst => {
            Ok((vec![arca_stream::entry(archive, format)?], Vec::new()))
        }
        Container::Tar
        | Container::TarGz
        | Container::TarXz
        | Container::TarBz2
        | Container::TarZst => {
            let mut r = TarReader::new(open_source(archive, format)?);
            let mut v = Vec::new();
            while let Some(e) = r.next_entry()? {
                v.push(e.entry.clone());
                r.skip_data(&e)?;
            }
            Ok((v, Vec::new()))
        }
    }
}

/// What the window reads to open an archive: its entries, the notices for
/// the status line, among them the archive comment, and every comment it
/// keeps. With a password it is checked first. A ZIP's central directory is
/// read once for all of it.
pub(crate) fn listing(
    archive: &Path,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    comment_label: &str,
) -> arca_core::Result<(Vec<Entry>, Vec<String>, Option<super::Comments>)> {
    if detect(archive).map(|f| f.container()) == Some(Container::Zip) {
        let a = ZipArchive::open(arca_core::volumes::open(archive)?)?;
        if password.is_some() {
            zip_access(archive, a.entries(), password)?;
        }
        if !notify(0, 0, "") {
            return Err(arca_core::Error::Cancelled);
        }
        let comments = super::comments::zip_comments(&a);
        let notices = super::notice_line(&comments.archive, comment_label)
            .into_iter()
            .collect();
        return Ok((a.entries().to_vec(), notices, Some(comments)));
    }
    if password.is_some() {
        check_access(archive, password, notify)?;
    }
    if !notify(0, 0, "") {
        return Err(arca_core::Error::Cancelled);
    }
    let (entries, mut notices) = list_entries(archive, password, notify)?;
    let comments = super::read_comments(archive, password);
    if container_of(archive) == Some(Container::Rar) {
        let text = comments.as_ref().map_or("", |c| c.archive.as_str());
        notices.extend(super::notice_line(text, comment_label));
    }
    Ok((entries, notices, comments))
}

fn zip_access(archive: &Path, entries: &[Entry], password: Option<&str>) -> arca_core::Result<()> {
    if !entries.iter().any(|e| e.encrypted) {
        return Ok(());
    }
    let password = password.ok_or(arca_core::Error::PasswordRequired)?;
    arca_zip::check_password(&mut arca_core::volumes::open(archive)?, entries, password)
}

/// Whether a password for `archive` is only checked against ZipCrypto's one
/// byte, which one wrong password in 256 gets past, and always the same one.
pub(crate) fn weak_password_check(archive: &Path) -> bool {
    container_of(archive) == Some(Container::Zip)
        && arca_core::volumes::open(archive)
            .ok()
            .and_then(|source| ZipArchive::open(source).ok())
            .is_some_and(|a| a.entries().iter().any(|e| e.encrypted && e.zipcrypto))
}

/// Proves a password that passed ZipCrypto's one-byte check by decrypting
/// the smallest ZipCrypto entry that has contents and checking its CRC. An
/// empty entry proves nothing: the CRC of nothing is zero for any password.
pub(crate) fn prove_password(archive: &Path, password: &str) -> arca_core::Result<()> {
    if container_of(archive) != Some(Container::Zip) {
        return Ok(());
    }
    let a = ZipArchive::open(arca_core::volumes::open(archive)?)?;
    let Some(entry) = a
        .entries()
        .iter()
        .filter(|e| e.encrypted && e.zipcrypto && !e.is_dir && e.size > 0)
        .min_by_key(|e| e.compressed_size)
    else {
        return Ok(());
    };
    let mut source = arca_core::volumes::open(archive)?;
    match arca_zip::extract_entry_with(&mut source, entry, std::io::sink(), Some(password)) {
        Ok(_) => Ok(()),
        Err(error @ (arca_core::Error::Io(_) | arca_core::Error::Cancelled)) => Err(error),
        Err(_) => Err(arca_core::Error::PasswordOrCorrupt),
    }
}

pub(crate) fn check_access(
    archive: &Path,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> arca_core::Result<()> {
    match container_of(archive) {
        Some(Container::Rar) => {
            let a = arca_rar::RarArchive::open_with_progress(archive, password, notify)?;
            if a.entries().iter().any(|e| e.encrypted) {
                let password = password.ok_or(arca_core::Error::PasswordRequired)?;
                a.check_password(password, notify)
            } else {
                Ok(())
            }
        }
        Some(Container::SevenZ) => {
            let mut a = arca_7z::SevenZArchive::open(arca_core::volumes::open(archive)?, password)?;
            if a.has_encrypted() && password.is_none() {
                return Err(arca_core::Error::PasswordRequired);
            }
            a.validate_encrypted(&mut |p| notify(p.entries_done, p.entries_total, p.name))
        }
        Some(Container::Zip) => {
            let a = ZipArchive::open(arca_core::volumes::open(archive)?)?;
            zip_access(archive, a.entries(), password)
        }
        Some(_) => Ok(()),
        None => Err(arca_core::Error::Unsupported("unknown format".into())),
    }
}

/// Where the version before the last change is kept, so it can be put back.
pub(crate) fn undo_path(archive: &Path) -> PathBuf {
    let mut name = archive.as_os_str().to_os_string();
    name.push(".arca-undo");
    PathBuf::from(name)
}

/// Moves the archive out of the way instead of letting the new one overwrite
/// it, so that the change can be taken back.
///
/// A move, not a copy: the file stays on the volume it was already on and
/// nothing is read or written, so keeping the old version costs the time of a
/// directory entry however big the archive is. What it does cost is the space,
/// until the next change replaces it or the window closes.
pub(crate) fn step_aside(archive: &Path) -> std::io::Result<()> {
    let keep = undo_path(archive);
    if keep.exists() {
        fs::remove_file(&keep)?;
    }
    fs::rename(archive, &keep)
}

// The archive is the only copy of what is inside it, so the new one is written
// beside it and read back in full by `write` before the original steps aside.
pub(crate) fn rewrite_zip<T>(
    archive: &Path,
    write: impl FnOnce(&Path) -> arca_core::Result<T>,
) -> std::result::Result<T, String> {
    let temp = staged_path(archive);
    let value = write(&temp).map_err(|e| {
        let _ = fs::remove_file(&temp);
        e.to_string()
    })?;
    step_aside(archive).map_err(|e| e.to_string())?;
    fs::rename(&temp, archive).map_err(|e| e.to_string())?;
    Ok(value)
}

// One entry straight into memory, for looking at rather than for keeping.
//
// The same walk as `extract_one` without the file at the end of it: a viewer
// that wrote to the temporary folder on the way would have extracted the thing
// it was only supposed to show.
#[cfg(test)]
pub(crate) fn read_entry(
    archive: &Path,
    index: usize,
    out: &mut Vec<u8>,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> arca_core::Result<()> {
    let Some(format) = detect(archive) else {
        return Err(arca_core::Error::Unsupported("unknown format".into()));
    };
    match format.container() {
        Container::SevenZ => {
            let mut a = arca_7z::SevenZArchive::open(arca_core::volumes::open(archive)?, password)?;
            *out = a.read_entry(index, crate::VIEW_LIMIT, &mut |p| {
                notify(p.entries_done, p.entries_total, p.name)
            })?;
        }
        Container::Rar => {
            let a = arca_rar::RarArchive::open(archive, password)?;
            *out = a.read_entry(index, password)?;
        }
        Container::Iso => {
            *out = arca_iso::IsoArchive::open(archive)?.read_entry(index)?;
        }
        Container::Extra => {
            *out = arca_extra::ExtraArchive::open(archive, format)?.read_entry(index)?;
        }
        Container::Disk => {
            *out = arca_disk::DiskArchive::open(archive, format)?.read_entry(index)?;
        }
        Container::Zip => {
            let mut a = ZipArchive::open(arca_core::volumes::open(archive)?)?;
            a.extract_to_with(index, out, password)?;
        }
        Container::Gz | Container::Xz | Container::Bz2 | Container::Zst => {
            if index != 0 {
                return Err(arca_core::Error::Format(
                    "that entry is not in the archive any more".into(),
                ));
            }
            let name = arca_stream::output_name(archive);
            let mut source = Paced::new(arca_stream::open(archive, format)?, &name, notify);
            out.clear();
            let result = std::io::copy(&mut source, out).map_err(Into::into);
            source.check(result)?;
        }
        Container::Tar
        | Container::TarGz
        | Container::TarXz
        | Container::TarBz2
        | Container::TarZst => {
            // A tar has no index, so the only way to one entry is through all
            // the ones before it.
            let mut r = TarReader::new(open_source(archive, format)?);
            let mut at = 0usize;
            while let Some(e) = r.next_entry()? {
                if at == index {
                    r.copy_data(&e, out)?;
                    return Ok(());
                }
                r.skip_data(&e)?;
                at += 1;
            }
            return Err(arca_core::Error::Format(
                "that entry is not in the archive any more".into(),
            ));
        }
    }
    Ok(())
}

fn listed_index(entry: &Entry, entries: &[Entry], kind: &str) -> arca_core::Result<usize> {
    let index = usize::try_from(entry.offset)
        .map_err(|_| arca_core::Error::Format(format!("invalid {kind} entry index")))?;
    if entries.get(index).is_none_or(|e| e.name != entry.name) {
        return Err(arca_core::Error::Format(format!(
            "{kind} entry changed since listing"
        )));
    }
    Ok(index)
}

pub(crate) fn extract_one(
    archive: &Path,
    entry: &Entry,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> arca_core::Result<PathBuf> {
    let room = fs::canonicalize(std::env::temp_dir())?
        .join("Arca")
        .join(archive_stem(archive));
    extract_one_into(&room, archive, entry, password, notify)
}

/// Extracts one entry under `room`, keeping its path inside the archive, and
/// gives back where it landed.
pub(crate) fn extract_one_into(
    room: &Path,
    archive: &Path,
    entry: &Entry,
    password: Option<&str>,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> arca_core::Result<PathBuf> {
    let Some(format) = detect(archive) else {
        return Err(arca_core::Error::Unsupported("unknown format".into()));
    };
    match format.container() {
        Container::Rar => {
            let a = arca_rar::RarArchive::open_with_progress(archive, password, notify)?;
            let index = listed_index(entry, a.entries(), "RAR")?;
            let mut wanted = vec![false; a.entries().len()];
            wanted[index] = true;
            a.extract(room, &wanted, password, notify, &|_| {
                arca_rar::Conflict::Overwrite
            })?;
            Ok(room.join(arca_core::safe_name(&entry.name)?))
        }
        Container::Iso => {
            let a = arca_iso::IsoArchive::open(archive)?;
            let index = listed_index(entry, a.entries(), "ISO")?;
            let mut wanted = vec![false; a.entries().len()];
            wanted[index] = true;
            a.extract(room, &wanted, &|_, _, _| true, &|_| {
                arca_iso::Conflict::Overwrite
            })?;
            Ok(room.join(arca_core::safe_name(&entry.name)?))
        }
        Container::Extra => {
            let a = arca_extra::ExtraArchive::open(archive, format)?;
            let index = listed_index(entry, a.entries(), format.label())?;
            let mut wanted = vec![false; a.entries().len()];
            wanted[index] = true;
            if let Some(arca_extra::Link::Hard(target)) = a.link(index) {
                if let Some(source) = a.entries().iter().position(|e| e.name == target) {
                    wanted[source] = true;
                }
            }
            a.extract(room, &wanted, notify, &|_| arca_extra::Conflict::Overwrite)?;
            Ok(room.join(arca_core::safe_name(&entry.name)?))
        }
        Container::Disk => {
            let a = arca_disk::DiskArchive::open(archive, format)?;
            let index = listed_index(entry, a.entries(), format.label())?;
            let mut wanted = vec![false; a.entries().len()];
            wanted[index] = true;
            a.extract(room, &wanted, notify, &|_| arca_disk::Conflict::Overwrite)?;
            Ok(room.join(arca_core::safe_name(&entry.name)?))
        }
        Container::SevenZ => {
            let path = room.join(arca_core::safe_name(&entry.name)?);
            let mut a = arca_7z::SevenZArchive::open(arca_core::volumes::open(archive)?, password)?;
            let index = listed_index(entry, a.entries(), "7z")?;
            let mut destination = arca_core::extraction::Destination::new(room);
            a.extract(
                &[index],
                &mut |_, e, reader| {
                    write_sevenz_entry(&mut destination, e, reader, &|_| Answer::Replace)
                        .map(|_| ())
                },
                &mut |p| notify(p.entries_done, p.entries_total, p.name),
            )?;
            Ok(path)
        }
        Container::Gz | Container::Xz | Container::Bz2 | Container::Zst => {
            let path = room.join(arca_core::safe_name(&entry.name)?);
            let source = arca_stream::open(archive, format)?;
            let mut source = Paced::new(source, &entry.name, notify);
            let result = arca_core::extraction::Destination::new(room).write_entry(
                &entry.name,
                false,
                None,
                &mut source,
                &mut |_| arca_core::extraction::Conflict::Overwrite,
            );
            source.check(result)?;
            Ok(path)
        }
        Container::Zip => {
            let path = room.join(arca_core::safe_name(&entry.name)?);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut source = BufReader::with_capacity(BUF, arca_core::volumes::open(archive)?);
            unpack(
                &path,
                (entry.mtime, None),
                notify,
                (0, 1, &entry.name),
                |out| arca_zip::extract_entry_with(&mut source, entry, out, password),
            )?;
            Ok(path)
        }
        Container::Tar
        | Container::TarGz
        | Container::TarXz
        | Container::TarBz2
        | Container::TarZst => {
            let path = room.join(arca_core::safe_name(&entry.name)?);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            // A tar has no index, so the only way to one entry is through all
            // the ones before it.
            let mut r = TarReader::new(open_source(archive, format)?);
            while let Some(e) = r.next_entry()? {
                if e.entry.name == entry.name && !e.entry.is_dir && e.is_plain() {
                    unpack(
                        &path,
                        (entry.mtime, Some(e.mode)),
                        notify,
                        (0, 1, &entry.name),
                        |mut out| r.copy_data(&e, &mut out),
                    )?;
                    return Ok(path);
                }
                r.skip_data(&e)?;
            }
            Err(arca_core::Error::Format(format!(
                "'{}' is not in the archive any more",
                entry.name
            )))
        }
    }
}

// Whatever the desktop opens this kind of file with. The child is left to run
// on its own; the window does not wait for it and does not care what it was.
#[cfg(windows)]
pub(crate) fn launch_with_system(path: &Path) -> arca_core::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // The empty pair of quotes is the window title `start` insists on eating.
    // Without it a quoted path becomes the title and nothing opens. No /WAIT
    // either: that would leave a cmd sitting around until the viewer is closed.
    std::process::Command::new("cmd")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/C", "start", ""])
        .arg(path)
        .spawn()
        .map_err(arca_core::Error::Io)?;
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn launch_with_system(path: &Path) -> arca_core::Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(path)
        .spawn()
        .map_err(arca_core::Error::Io)?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Replace,
    ReplaceAll,
    Skip,
    SkipAll,
    Rename,
    RenameAll,
    Cancel,
}

// The worker asks the window and blocks until it answers. The "all" answers
// stick, so the question is asked once and not per file.
pub(crate) fn conflict_asker<'a>(
    tx: &'a Sender<Message>,
    replies: &'a std::sync::mpsc::Receiver<Answer>,
) -> impl Fn(&Path) -> Answer + 'a {
    let sticky = std::cell::Cell::new(None::<Answer>);
    move |path: &Path| {
        if let Some(a) = sticky.get() {
            return a;
        }
        if tx
            .send(Message::Conflict(path.display().to_string()))
            .is_err()
        {
            return Answer::Cancel;
        }
        let answer = replies.recv().unwrap_or(Answer::Cancel);
        if matches!(
            answer,
            Answer::ReplaceAll | Answer::SkipAll | Answer::RenameAll | Answer::Cancel
        ) {
            sticky.set(Some(answer));
        }
        answer
    }
}

// `claimed` holds the names this run has already handed out. A .zip decides
// every destination before writing anything, so `exists()` alone would give two
// entries with the same name the same free name.
pub(crate) fn free_name(path: &Path, claimed: &HashSet<PathBuf>) -> PathBuf {
    let dir = path.parent().map(PathBuf::from).unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for n in 1..10_000u32 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() && !claimed.contains(&arca_core::extraction::claim_key(&candidate)) {
            return candidate;
        }
    }
    path.to_path_buf()
}

// Returns None when the entry must be skipped, and Err on cancel.
pub(crate) fn dest_path(
    dest: &Path,
    name: &str,
    is_dir: bool,
    ask: &dyn Fn(&Path) -> Answer,
    claimed: &mut HashSet<PathBuf>,
    made: &mut HashSet<PathBuf>,
) -> arca_core::Result<Option<PathBuf>> {
    let path = dest.join(arca_core::safe_name(name)?);
    let folder = if is_dir {
        Some(path.as_path())
    } else {
        path.parent()
    };
    if let Some(p) = folder {
        if !made.contains(p) {
            fs::create_dir_all(p)?;
            made.insert(p.to_path_buf());
        }
    }
    if is_dir {
        return Ok(None);
    }
    if !path.exists() && !claimed.contains(&arca_core::extraction::claim_key(&path)) {
        claimed.insert(arca_core::extraction::claim_key(&path));
        return Ok(Some(path));
    }
    let chosen = match ask(&path) {
        Answer::Replace | Answer::ReplaceAll => path,
        Answer::Skip | Answer::SkipAll => return Ok(None),
        Answer::Rename | Answer::RenameAll => {
            let renamed = free_name(&path, claimed);
            if renamed == path {
                return Err(arca_core::Error::Limit(
                    "no free extraction name available".into(),
                ));
            }
            renamed
        }
        Answer::Cancel => return Err(arca_core::Error::Cancelled),
    };
    claimed.insert(arca_core::extraction::claim_key(&chosen));
    Ok(Some(chosen))
}

/// RAR creation never replaces a file, so an occupied output name is refused
/// up front with the writer's own wording instead of a conflict prompt whose
/// Replace answer could only fail.
pub(crate) fn new_only_output(out: &Path) -> arca_core::Result<PathBuf> {
    if out.exists() {
        return Err(arca_core::Error::Io(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!(
                "'{}' already exists; Arca creates new RAR archives only and never replaces a file. Pick another name",
                out.display()
            ),
        )));
    }
    Ok(out.to_path_buf())
}

/// Where a new archive goes, asking first when the name is taken. With a
/// volume size the name that counts is the set's first part, and a new name
/// is one whose first part is free.
pub(crate) fn creation_output(
    out: &Path,
    volume: Option<u64>,
    ask: &dyn Fn(&Path) -> Answer,
) -> arca_core::Result<PathBuf> {
    let first = |p: &Path| arca_core::volumes::first_output(p, volume);
    if !first(out).exists() {
        return Ok(out.to_path_buf());
    }
    match ask(&first(out)) {
        Answer::Replace | Answer::ReplaceAll => Ok(out.to_path_buf()),
        Answer::Rename | Answer::RenameAll => {
            let mut tried = HashSet::new();
            loop {
                let renamed = free_name(out, &tried);
                if renamed == out {
                    return Err(arca_core::Error::Limit(
                        "no free archive name available".into(),
                    ));
                }
                if !first(&renamed).exists() {
                    return Ok(renamed);
                }
                tried.insert(arca_core::extraction::claim_key(&renamed));
            }
        }
        _ => Err(arca_core::Error::Cancelled),
    }
}

fn write_sevenz_entry(
    destination: &mut arca_core::extraction::Destination,
    entry: &Entry,
    reader: &mut dyn Read,
    ask: &dyn Fn(&Path) -> Answer,
) -> arca_core::Result<u64> {
    // This callback runs only after encrypted content has been validated.
    write_entry(
        destination,
        &entry.name,
        entry.is_dir,
        entry.mtime,
        reader,
        ask,
    )
}

fn write_entry(
    destination: &mut arca_core::extraction::Destination,
    name: &str,
    is_dir: bool,
    mtime: Option<i64>,
    reader: &mut dyn Read,
    ask: &dyn Fn(&Path) -> Answer,
) -> arca_core::Result<u64> {
    destination
        .write_entry(name, is_dir, mtime, reader, &mut |path| {
            conflict_of(ask(path))
        })
        .map(|written| written.unwrap_or(0))
}

fn conflict_of(answer: Answer) -> arca_core::extraction::Conflict {
    use arca_core::extraction::Conflict;
    match answer {
        Answer::Replace | Answer::ReplaceAll => Conflict::Overwrite,
        Answer::Skip | Answer::SkipAll => Conflict::Skip,
        Answer::Rename | Answer::RenameAll => Conflict::Rename,
        Answer::Cancel => Conflict::Cancel,
    }
}

pub(crate) fn extract(
    archive: &Path,
    dest: &Path,
    wanted: &[bool],
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    ask: &dyn Fn(&Path) -> Answer,
    password: Option<&str>,
) -> arca_core::Result<u64> {
    extract_reporting(archive, dest, wanted, notify, ask, password, &mut 0)
}

// A .zip is random access: the central directory says where every entry starts,
// so one thread per core can each open the file and decompress a different one.
// A .tar is a single stream, and a .tar.gz a single gzip stream on top of it, so
// there is nothing to split there and that branch stays sequential.
//
// The directories and the overwrite questions are settled first, in one thread.
// Asking the window from several threads at once would put the same dialog on
// screen twice, and racing on which name is free gives a different result every
// run.
//
// `links_left_out` is told how many links of a TAR were not made, because
// their target lies outside `dest` or this system cannot make them.
pub(crate) fn extract_reporting(
    archive: &Path,
    dest: &Path,
    wanted: &[bool],
    // Told how far along this is, and answers whether to carry on. False is
    // somebody pressing stop.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    ask: &dyn Fn(&Path) -> Answer,
    password: Option<&str>,
    links_left_out: &mut usize,
) -> arca_core::Result<u64> {
    let Some(format) = detect(archive) else {
        return Err(arca_core::Error::Unsupported("unknown format".into()));
    };
    if format.container() == Container::Rar {
        let a = arca_rar::RarArchive::open_with_progress(archive, password, notify)?;
        return a.extract(dest, wanted, password, notify, &|path| match ask(path) {
            Answer::Replace | Answer::ReplaceAll => arca_rar::Conflict::Overwrite,
            Answer::Skip | Answer::SkipAll => arca_rar::Conflict::Skip,
            Answer::Rename | Answer::RenameAll => arca_rar::Conflict::Rename,
            Answer::Cancel => arca_rar::Conflict::Cancel,
        });
    }
    if format == Format::Iso {
        let a = arca_iso::IsoArchive::open_with_progress(archive, notify)?;
        return a.extract(dest, wanted, notify, &|path| match ask(path) {
            Answer::Replace | Answer::ReplaceAll => arca_iso::Conflict::Overwrite,
            Answer::Skip | Answer::SkipAll => arca_iso::Conflict::Skip,
            Answer::Rename | Answer::RenameAll => arca_iso::Conflict::Rename,
            Answer::Cancel => arca_iso::Conflict::Cancel,
        });
    }
    if format.container() == Container::Extra {
        let a = arca_extra::ExtraArchive::open_with_progress(archive, format, notify)?;
        let done = a.extract(dest, wanted, notify, &|path| match ask(path) {
            Answer::Replace | Answer::ReplaceAll => arca_extra::Conflict::Overwrite,
            Answer::Skip | Answer::SkipAll => arca_extra::Conflict::Skip,
            Answer::Rename | Answer::RenameAll => arca_extra::Conflict::Rename,
            Answer::Cancel => arca_extra::Conflict::Cancel,
        })?;
        *links_left_out = done.refused.len();
        return Ok(done.bytes);
    }
    if format.container() == Container::Disk {
        let a = arca_disk::DiskArchive::open_with_progress(archive, format, notify)?;
        let done = a.extract(dest, wanted, notify, &|path| match ask(path) {
            Answer::Replace | Answer::ReplaceAll => arca_disk::Conflict::Overwrite,
            Answer::Skip | Answer::SkipAll => arca_disk::Conflict::Skip,
            Answer::Rename | Answer::RenameAll => arca_disk::Conflict::Rename,
            Answer::Cancel => arca_disk::Conflict::Cancel,
        })?;
        *links_left_out = done.refused.len();
        return Ok(done.bytes);
    }
    if format != Format::SevenZ {
        fs::create_dir_all(dest)?;
    }
    let mut bytes = 0u64;
    let mut claimed: HashSet<PathBuf> = HashSet::new();

    match format.container() {
        Container::SevenZ => {
            let mut a = arca_7z::SevenZArchive::open(arca_core::volumes::open(archive)?, password)?;
            let mut destination = arca_core::extraction::Destination::new(dest);
            let indices: Vec<_> = (0..a.len())
                .filter(|&i| wanted.is_empty() || wanted.get(i).copied().unwrap_or(false))
                .collect();
            a.extract(
                &indices,
                &mut |_, e, reader| {
                    bytes += write_sevenz_entry(&mut destination, e, reader, ask)?;
                    Ok(())
                },
                &mut |p| notify(p.entries_done, p.entries_total, p.name),
            )?;
        }
        Container::Rar | Container::Iso | Container::Extra | Container::Disk => {
            return Err(format.read_only())
        }
        Container::Zip => {
            let a = ZipArchive::open(arca_core::volumes::open(archive)?)?;
            let mut jobs: Vec<(Entry, PathBuf)> = Vec::new();
            let mut made = HashSet::new();
            for (i, e) in a.entries().iter().enumerate() {
                if !wanted.is_empty() && !wanted.get(i).copied().unwrap_or(true) {
                    continue;
                }
                if let Some(path) =
                    dest_path(dest, &e.name, e.is_dir, ask, &mut claimed, &mut made)?
                {
                    jobs.push((e.clone(), path));
                }
            }
            drop(a);
            // Two entries of one name both answered Replace: the later one is
            // what extracting in order leaves, and writing both from two
            // threads at once would leave a mix of the two.
            let mut seen = HashSet::new();
            jobs.reverse();
            jobs.retain(|(e, path)| {
                e.is_dir || seen.insert(arca_core::extraction::claim_key(path))
            });
            jobs.reverse();

            let total = jobs.len();
            let done = AtomicUsize::new(0);
            let written: Vec<u64> = jobs
                .par_iter()
                .map_init(
                    || None,
                    |source, (e, path)| {
                        let source = match source {
                            Some(open) => open,
                            empty => empty.insert(arca_zip::ExtractionReader::with_capacity(
                                BUF,
                                arca_core::volumes::open(archive)?,
                            )?),
                        };
                        let at = (done.load(Ordering::Relaxed), total, e.name.as_str());
                        let w = unpack(path, (e.mtime, None), notify, at, |out| {
                            arca_zip::extract_entry_with(source, e, out, password)
                        })?;
                        if !notify(done.fetch_add(1, Ordering::Relaxed) + 1, total, &e.name) {
                            return Err(arca_core::Error::Cancelled);
                        }
                        Ok(w)
                    },
                )
                .collect::<arca_core::Result<Vec<u64>>>()?;
            bytes = written.iter().sum();
            let _ = notify(total, total, "");
        }
        Container::Gz | Container::Xz | Container::Bz2 | Container::Zst => {
            if wanted.first().copied().unwrap_or(true) {
                let name = arca_stream::output_name(archive);
                let source = arca_stream::open(archive, format)?;
                let mut source = Paced::new(source, &name, notify);
                let mut destination = arca_core::extraction::Destination::new(dest);
                let result = write_entry(&mut destination, &name, false, None, &mut source, ask);
                bytes = source.check(result)?;
            }
            let _ = notify(1, 1, "");
        }
        // Each file goes in under a temporary name and is renamed only once
        // its data has been read to the end, so a corrupt or truncated archive
        // never leaves a short file under the real name. Links are made last,
        // by `Destination`, and only those that stay inside `dest`.
        Container::Tar
        | Container::TarGz
        | Container::TarXz
        | Container::TarBz2
        | Container::TarZst => {
            let mut r = TarReader::new(open_source(archive, format)?);
            let mut destination = arca_core::extraction::Destination::new(dest);
            let mut answer = |path: &Path| conflict_of(ask(path));
            let total = wanted.len();
            let mut i = 0usize;
            while let Some(e) = r.next_entry()? {
                if !notify(i, total, &e.entry.name) {
                    return Err(arca_core::Error::Cancelled);
                }
                if !wanted.is_empty() && !wanted.get(i).copied().unwrap_or(true) {
                    r.skip_data(&e)?;
                    i += 1;
                    continue;
                }
                if let Some(target) = e.symlink() {
                    destination.write_symlink(&e.entry.name, target)?;
                } else if let Some(target) = e.hard_link() {
                    let (mtime, mode) = (e.entry.mtime, Some(e.mode));
                    destination.write_hard_link(&e.entry.name, target, mtime, mode, &mut answer)?;
                }
                if e.is_plain() {
                    let name = e.entry.name.as_str();
                    let written = r.with_data(&e, |data| {
                        let mut data = Paced::new(data, name, notify).at(i, total);
                        let result = destination.write_file(
                            name,
                            e.entry.is_dir,
                            e.entry.mtime,
                            Some(e.mode),
                            &mut data,
                            &mut answer,
                        );
                        data.check(result)
                    })?;
                    bytes += written.unwrap_or(0);
                } else {
                    r.skip_data(&e)?;
                }
                i += 1;
            }
            arca_stream::drain(&mut r.into_inner())?;
            destination.make_links(&mut answer)?;
            *links_left_out = destination.refused().len();
            let _ = notify(i, i, "");
        }
    }
    Ok(bytes)
}

pub(crate) fn test_archive(
    archive: &Path,
    only: Option<&HashSet<String>>,
    password: Option<&str>,
    // Told how far along this is, and answers whether to carry on. False is
    // somebody pressing stop.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> arca_core::Result<(usize, Vec<String>)> {
    let Some(format) = detect(archive) else {
        return Err(arca_core::Error::Unsupported("unknown format".into()));
    };
    let mut good = 0usize;
    let mut bad = Vec::new();

    match format.container() {
        Container::SevenZ => {
            let mut a = arca_7z::SevenZArchive::open(arca_core::volumes::open(archive)?, password)?;
            let indices: Vec<_> = a
                .entries()
                .iter()
                .enumerate()
                .filter(|(_, e)| only.is_none_or(|set| set.contains(&e.name)))
                .map(|(i, _)| i)
                .collect();
            if only.is_none() {
                a.test(&mut |p| notify(p.entries_done, p.entries_total, p.name))?;
                good = a.entries().iter().filter(|e| !e.is_dir).count();
            } else {
                a.extract(
                    &indices,
                    &mut |_, e, reader| {
                        std::io::copy(reader, &mut std::io::sink())?;
                        good += usize::from(!e.is_dir);
                        Ok(())
                    },
                    &mut |p| notify(p.entries_done, p.entries_total, p.name),
                )?;
            }
        }
        Container::Rar => {
            let a = arca_rar::RarArchive::open_with_progress(archive, password, notify)?;
            a.test(password, notify)?;
            good = a.entries().iter().filter(|e| !e.is_dir).count();
        }
        Container::Iso => {
            let a = arca_iso::IsoArchive::open_with_progress(archive, notify)?;
            let wanted: Vec<bool> = match only {
                Some(set) => a.entries().iter().map(|e| set.contains(&e.name)).collect(),
                None => Vec::new(),
            };
            good = a.test(&wanted, notify)?;
        }
        Container::Extra => {
            let a = arca_extra::ExtraArchive::open_with_progress(archive, format, notify)?;
            let wanted: Vec<bool> = match only {
                Some(set) => a.entries().iter().map(|e| set.contains(&e.name)).collect(),
                None => Vec::new(),
            };
            good = a.test(&wanted, notify)?;
        }
        Container::Disk => {
            let a = arca_disk::DiskArchive::open_with_progress(archive, format, notify)?;
            let wanted: Vec<bool> = match only {
                Some(set) => a.entries().iter().map(|e| set.contains(&e.name)).collect(),
                None => Vec::new(),
            };
            good = a.test(&wanted, notify)?;
        }
        Container::Zip => {
            let mut a = ZipArchive::open(arca_core::volumes::open(archive)?)?;
            let total = a.len();
            for i in 0..total {
                let name = a.entries()[i].name.clone();
                if !notify(i, total, &name) {
                    return Err(arca_core::Error::Cancelled);
                }
                if a.entries()[i].is_dir || only.is_some_and(|set| !set.contains(&name)) {
                    continue;
                }
                match a.extract_to_with(i, std::io::sink(), password) {
                    Ok(_) => good += 1,
                    Err(e) => bad.push(format!("{name}: {e}")),
                }
            }
            let _ = notify(total, total, "");
        }
        Container::Gz | Container::Xz | Container::Bz2 | Container::Zst => {
            let name = arca_stream::output_name(archive);
            if only.is_none_or(|set| set.contains(&name)) {
                let source = arca_stream::open(archive, format)?;
                let mut source = Paced::new(source, &name, notify);
                let result = arca_stream::drain(&mut source);
                match source.check(result) {
                    Ok(_) => good = 1,
                    Err(arca_core::Error::Cancelled) => return Err(arca_core::Error::Cancelled),
                    Err(err) => bad.push(format!("{name}: {err}")),
                }
            }
            let _ = notify(1, 1, "");
        }
        Container::Tar
        | Container::TarGz
        | Container::TarXz
        | Container::TarBz2
        | Container::TarZst => {
            let mut r = TarReader::new(open_source(archive, format)?);
            let mut i = 0usize;
            while let Some(e) = r.next_entry()? {
                if !notify(i, i + 1, &e.entry.name) {
                    return Err(arca_core::Error::Cancelled);
                }
                if e.entry.is_dir || only.is_some_and(|set| !set.contains(&e.entry.name)) {
                    r.skip_data(&e)?;
                } else {
                    match r.with_data(&e, |data| Ok(std::io::copy(data, &mut std::io::sink())?)) {
                        Ok(_) => good += 1,
                        Err(err) => bad.push(format!("{}: {err}", e.entry.name)),
                    }
                }
                i += 1;
            }
            arca_stream::drain(&mut r.into_inner())?;
            let _ = notify(i, i, "");
        }
    }
    Ok((good, bad))
}

pub(crate) fn collect_files(inputs: &[PathBuf]) -> std::io::Result<Vec<(PathBuf, String)>> {
    collect_sources(inputs, false, Some(&mut Vec::new()))
}

/// [`collect_files`] with the folders as well, each named with a slash at the
/// end, so that an empty one is not lost on the way in.
pub(crate) fn collect_tree(inputs: &[PathBuf]) -> std::io::Result<Vec<(PathBuf, String)>> {
    collect_sources(inputs, true, Some(&mut Vec::new()))
}

/// Ceilings for walking the sources of a new RAR archive. The writer checks
/// the same ones again, so these only keep the walk itself from growing past
/// what the writer would refuse anyway.
#[derive(Clone, Copy)]
pub(crate) struct RarSourceLimits {
    pub(crate) entries: usize,
    pub(crate) name_bytes: usize,
    pub(crate) member_bytes: u64,
    pub(crate) total_bytes: u64,
}

impl RarSourceLimits {
    pub(crate) const WRITER: Self = Self {
        entries: arca_rar::create_limits::MAX_ENTRIES,
        name_bytes: arca_rar::create_limits::MAX_NAME_BYTES,
        member_bytes: arca_rar::create_limits::MAX_MEMBER_BYTES,
        total_bytes: arca_rar::create_limits::MAX_TOTAL_BYTES,
    };
}

/// Walks `inputs` into RAR members the same way `collect_sources` does for 7z,
/// without recursion: a stack of pending paths replaces the call stack, and
/// every path counts against the entries ceiling and the stop request before
/// it is queued, so neither a wide nor a deep tree can grow any list past the
/// ceiling before the writer sees it.
pub(crate) fn collect_rar_sources(
    inputs: &[PathBuf],
    limits: &RarSourceLimits,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
) -> arca_core::Result<Vec<arca_rar::Source>> {
    struct Pending {
        path: PathBuf,
        base: PathBuf,
    }

    struct Walk<'a> {
        limits: &'a RarSourceLimits,
        notify: &'a (dyn Fn(usize, usize, &str) -> bool + Sync),
        out: Vec<arca_rar::Source>,
        pending: Vec<Pending>,
        total_bytes: u64,
    }

    impl Walk<'_> {
        fn member_name(path: &Path, base: &Path) -> String {
            let rel = path.strip_prefix(base).unwrap_or(path);
            rel.to_string_lossy().replace('\\', "/")
        }

        /// Accounts for one more path about to be remembered anywhere: the
        /// output list and the queue together never exceed the ceiling.
        fn reserve(&mut self, queued_extra: usize, name: &str) -> arca_core::Result<()> {
            let seen = self.out.len() + self.pending.len() + queued_extra;
            if !(self.notify)(self.out.len(), seen + 1, name) {
                return Err(arca_core::Error::Cancelled);
            }
            if seen >= self.limits.entries {
                return Err(arca_core::Error::Limit(format!(
                    "RAR archive would hold more than {} members",
                    self.limits.entries
                )));
            }
            if name.len() > self.limits.name_bytes {
                return Err(arca_core::Error::Limit(format!(
                    "RAR member name of {} bytes exceeds {}",
                    name.len(),
                    self.limits.name_bytes
                )));
            }
            Ok(())
        }

        fn queue(&mut self, path: PathBuf, base: &Path) -> arca_core::Result<()> {
            let name = Self::member_name(&path, base);
            self.reserve(0, &name)?;
            self.pending.push(Pending {
                path,
                base: base.to_path_buf(),
            });
            Ok(())
        }

        fn visit(&mut self, item: Pending) -> arca_core::Result<()> {
            let Pending { path, base } = item;
            let meta = fs::symlink_metadata(&path)?;
            let name = Self::member_name(&path, &base);
            if meta.is_dir() {
                let rel = path.strip_prefix(&base).unwrap_or(&path);
                if rel.components().any(|c| c != std::path::Component::CurDir) {
                    self.out.push(arca_rar::Source {
                        path: path.clone(),
                        name: format!("{name}/"),
                    });
                }
                let mut children: Vec<PathBuf> = Vec::new();
                for child in fs::read_dir(&path)? {
                    let child = child?.path();
                    let child_name = Self::member_name(&child, &base);
                    self.reserve(children.len(), &child_name)?;
                    children.push(child);
                }
                children.sort();
                for child in children.into_iter().rev() {
                    self.pending.push(Pending {
                        path: child,
                        base: base.clone(),
                    });
                }
            } else if meta.is_file() {
                if meta.len() > self.limits.member_bytes {
                    return Err(arca_core::Error::Limit(format!(
                        "RAR member '{name}' exceeds {} bytes",
                        self.limits.member_bytes
                    )));
                }
                self.total_bytes = self
                    .total_bytes
                    .checked_add(meta.len())
                    .filter(|n| *n <= self.limits.total_bytes)
                    .ok_or_else(|| {
                        arca_core::Error::Limit(format!(
                            "RAR archive input exceeds {} bytes",
                            self.limits.total_bytes
                        ))
                    })?;
                self.out.push(arca_rar::Source { path, name });
            } else {
                return Err(arca_core::Error::Unsupported(format!(
                    "RAR source '{}' is not a regular file or directory; links are not followed",
                    path.display()
                )));
            }
            Ok(())
        }
    }

    let mut walk = Walk {
        limits,
        notify,
        out: Vec::new(),
        pending: Vec::new(),
        total_bytes: 0,
    };
    for input in inputs.iter().rev() {
        let base = input.parent().unwrap_or(Path::new(""));
        walk.queue(input.clone(), base)?;
    }
    while let Some(item) = walk.pending.pop() {
        walk.visit(item)?;
    }
    Ok(walk.out)
}

/// A symbolic link a TAR stores as one: its name, what it holds, its time.
type Link = (String, String, i64);

/// The files under `inputs`, the folders too when `directories`, and in
/// `links` the symbolic links among them, which are never followed. Without
/// `links` anything that is neither a file nor a folder is an error.
fn collect_sources(
    inputs: &[PathBuf],
    directories: bool,
    mut links: Option<&mut Vec<Link>>,
) -> std::io::Result<Vec<(PathBuf, String)>> {
    fn walk(
        p: &Path,
        meta: fs::Metadata,
        base: &Path,
        out: &mut Vec<(PathBuf, String)>,
        directories: bool,
        links: &mut Option<&mut Vec<Link>>,
    ) -> std::io::Result<()> {
        let rel = p.strip_prefix(base).unwrap_or(p);
        let name = rel.to_string_lossy().replace('\\', "/");
        if meta.is_dir() {
            if directories && rel.components().any(|c| c != std::path::Component::CurDir) {
                out.push((p.to_path_buf(), format!("{name}/")));
            }
            let mut children: Vec<_> = fs::read_dir(p)?.collect::<std::io::Result<Vec<_>>>()?;
            children.sort_by_key(|d| d.file_name());
            for c in children {
                walk(&c.path(), c.metadata()?, base, out, directories, links)?;
            }
        } else if meta.is_file() {
            out.push((p.to_path_buf(), name));
        } else if let Some(links) = links {
            if let Some(target) = arca_tar::link_target(p, &meta) {
                links.push((name, target, mtime_of(&meta)));
            }
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "7z sources must be regular files or directories",
            ));
        }
        Ok(())
    }

    let mut v = Vec::new();
    for e in inputs {
        let base = e.parent().unwrap_or(Path::new(""));
        let meta = fs::symlink_metadata(e)?;
        walk(e, meta, base, &mut v, directories, &mut links)?;
    }
    Ok(v)
}

/// The symbolic links of a new TAR, after its files.
fn add_links<W: Write>(w: &mut TarWriter<W>, links: &[Link]) -> arca_core::Result<()> {
    for (name, target, mtime) in links {
        w.add_link(name, target, *mtime, b'2')?;
    }
    Ok(())
}

pub(crate) fn mtime_of(m: &fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
pub(crate) fn compress(
    out: &Path,
    inputs: &[PathBuf],
    format: Format,
    codec: Codec,
    level: Level,
    // Told how far along this is, and answers whether to carry on. False is
    // somebody pressing stop.
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    encryption: (Option<&str>, bool),
) -> arca_core::Result<(u64, u64)> {
    compress_split(out, None, inputs, format, codec, level, notify, encryption)
}

/// [`compress_with`] for a 7z compressed with LZMA2.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn compress_split(
    out: &Path,
    volume: Option<u64>,
    inputs: &[PathBuf],
    format: Format,
    codec: Codec,
    level: Level,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    encryption: (Option<&str>, bool),
) -> arca_core::Result<(u64, u64)> {
    let codecs = (
        codec,
        arca_7z::Compression::Lzma2,
        super::RarExtras::default(),
    );
    compress_with(
        out, volume, inputs, format, codecs, level, notify, encryption,
    )
}

/// The first file a finished creation of `out` left: `out` itself, its first
/// split part, or the first volume of a RAR set, whose name depends on how
/// many volumes it took.
pub(crate) fn created_first(out: &Path, format: Format, volume: Option<u64>) -> PathBuf {
    match (format, volume) {
        (Format::Rar, Some(_)) => arca_rar::first_volume(out),
        _ => arca_core::volumes::first_output(out, volume),
    }
}

/// Creates `out` from `inputs`, cut into parts of `volume` bytes named
/// `out.001`, `out.002` and so on when there is a volume size, or into RAR
/// volumes `out.part1.rar`, `out.part2.rar` for a RAR. A ZIP is compressed
/// with the first codec, a 7z with the second, and a RAR takes the extras.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compress_with(
    out: &Path,
    volume: Option<u64>,
    inputs: &[PathBuf],
    format: Format,
    (codec, sevenz, rar): (Codec, arca_7z::Compression, super::RarExtras),
    level: Level,
    notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
    encryption: (Option<&str>, bool),
) -> arca_core::Result<(u64, u64)> {
    if format == Format::Iso || detect(out) == Some(Format::Iso) {
        return Err(arca_iso::read_only());
    }
    let (password, hide_names) = encryption;
    if !format.can_create() {
        return Err(format.read_only());
    }
    if let Some(named) = detect(out).filter(|named| !named.can_create()) {
        return Err(named.read_only());
    }
    if password.is_some() && !matches!(format, Format::Zip | Format::SevenZ | Format::Rar) {
        return Err(arca_core::Error::Unsupported(
            "encryption requires ZIP, 7z or RAR".into(),
        ));
    }
    if hide_names && !matches!(format, Format::SevenZ | Format::Rar) {
        return Err(arca_core::Error::Unsupported(
            "hidden names require 7z or RAR".into(),
        ));
    }
    if format == Format::Rar {
        let options = arca_rar::CreateOptions {
            level,
            solid: rar.solid,
            password,
            hide_names,
            volume,
            recovery: rar.recovery,
        };
        options.check()?;
        let sources = collect_rar_sources(inputs, &RarSourceLimits::WRITER, notify)?;
        let source_bytes = sources
            .iter()
            .filter_map(|source| fs::metadata(&source.path).ok())
            .filter(|meta| meta.is_file())
            .map(|meta| meta.len())
            .sum();
        let final_size = arca_rar::create_rar(out, &sources, &options, notify)?
            .iter()
            .filter_map(|path| fs::metadata(path).ok())
            .map(|meta| meta.len())
            .sum();
        return Ok((source_bytes, final_size));
    }
    let own = arca_core::extraction::OwnOutput::new(out);
    let mut links = Vec::new();
    let mut files = collect_sources(
        inputs,
        format.stream_tar().is_none(),
        (format != Format::SevenZ).then_some(&mut links),
    )?;
    files.retain(|(path, name)| name.ends_with('/') || !own.is_own(path));
    if let Some(tar) = format.stream_tar() {
        if !(inputs.len() == 1 && files.len() == 1 && inputs[0].is_file()) {
            return Err(arca_core::Error::Unsupported(format!(
                "{} holds exactly one file; make a .{} to keep several",
                format.label(),
                tar.extension()
            )));
        }
    }
    let total = files.len();
    let mut source_bytes = 0u64;

    let written = match format.container() {
        Container::SevenZ => {
            let mut sources = Vec::with_capacity(files.len());
            for (path, name) in &files {
                let meta = fs::metadata(path)?;
                if meta.is_file() {
                    source_bytes += meta.len();
                }
                sources.push(arca_7z::Source {
                    path: path.clone(),
                    name: name.clone(),
                });
            }
            let options = arca_7z::CreateOptions {
                level,
                password,
                hide_names,
                compression: sevenz,
            };
            staged_parts(out, volume, |w| {
                arca_7z::create_7z_into(w, &sources, &options, &mut |p| {
                    notify(p.entries_done, p.entries_total, p.name)
                })?
                .flush()?;
                Ok(())
            })?
            .1
        }
        Container::Rar | Container::Iso | Container::Extra | Container::Disk => {
            return Err(format.read_only())
        }
        Container::Zip => {
            let mut sources = Vec::with_capacity(files.len());
            for (path, name) in &files {
                let meta = fs::metadata(path)?;
                let size = if meta.is_dir() { 0 } else { meta.len() };
                source_bytes += size;
                sources.push(arca_zip::Source {
                    path: path.clone(),
                    name: name.clone(),
                    size,
                    mtime: mtime_of(&meta),
                    codec,
                    level,
                });
            }
            staged_parts(out, volume, |w| {
                arca_zip::create_zip_into(w, &sources, 0, password, notify)?.flush()?;
                Ok(())
            })?
            .1
        }
        Container::Tar | Container::TarGz => {
            fn tar_into<W: Write>(
                sink: W,
                (files, links): (&[(PathBuf, String)], &[Link]),
                notify: &(dyn Fn(usize, usize, &str) -> bool + Sync),
                bytes: &mut u64,
            ) -> arca_core::Result<W> {
                let mut w = TarWriter::new(sink);
                for (i, (path, name)) in files.iter().enumerate() {
                    if !notify(i, files.len(), name) {
                        return Err(arca_core::Error::Cancelled);
                    }
                    let meta = fs::metadata(path)?;
                    if name.ends_with('/') {
                        let (time, mode) = (mtime_of(&meta), arca_tar::mode_of(&meta));
                        w.add(name, 0, time, mode, std::io::empty())?;
                        continue;
                    }
                    let f = BufReader::with_capacity(BUF, File::open(path)?);
                    w.add(
                        name,
                        meta.len(),
                        mtime_of(&meta),
                        arca_tar::mode_of(&meta),
                        f,
                    )?;
                    *bytes += meta.len();
                }
                add_links(&mut w, links)?;
                w.finish()
            }
            let sources = (files.as_slice(), links.as_slice());
            staged_parts(out, volume, |raw| {
                if format == Format::TarGz {
                    let gz = arca_stream::gzip(raw, level)?;
                    tar_into(gz, sources, notify, &mut source_bytes)?
                        .finish()?
                        .flush()?;
                } else {
                    tar_into(raw, sources, notify, &mut source_bytes)?.flush()?;
                }
                Ok(())
            })?
            .1
        }
        Container::TarXz | Container::TarBz2 | Container::TarZst => {
            staged_parts(out, volume, |f| {
                let mut w = TarWriter::new(arca_stream::encoder(f, format, level, 0, None)?);
                for (i, (path, name)) in files.iter().enumerate() {
                    if !notify(i, total, name) {
                        return Err(arca_core::Error::Cancelled);
                    }
                    let meta = fs::metadata(path)?;
                    if name.ends_with('/') {
                        let (time, mode) = (mtime_of(&meta), arca_tar::mode_of(&meta));
                        w.add(name, 0, time, mode, std::io::empty())?;
                        continue;
                    }
                    let mut f = Paced::new(
                        BufReader::with_capacity(BUF, File::open(path)?),
                        name,
                        notify,
                    );
                    let result = w.add(
                        name,
                        meta.len(),
                        mtime_of(&meta),
                        arca_tar::mode_of(&meta),
                        &mut f,
                    );
                    f.check(result)?;
                    source_bytes += meta.len();
                }
                if !notify(total, total, "") {
                    return Err(arca_core::Error::Cancelled);
                }
                add_links(&mut w, &links)?;
                w.finish()?.finish()?.flush()?;
                Ok(())
            })?
            .1
        }
        Container::Gz | Container::Xz | Container::Bz2 | Container::Zst => {
            staged_parts(out, volume, |f| {
                let (path, name) = &files[0];
                let size = fs::metadata(path)?.len();
                let mut e = arca_stream::encoder(f, format, level, 0, Some(size))?;
                let mut f = Paced::new(
                    BufReader::with_capacity(BUF, File::open(path)?),
                    name,
                    notify,
                );
                let result = std::io::copy(&mut f, &mut e).map_err(Into::into);
                source_bytes = f.check(result)?;
                e.finish()?.flush()?;
                Ok(())
            })?
            .1
        }
    };
    let _ = notify(total, total, "");
    Ok((source_bytes, written))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destination {
    Beside,
    Subfolder,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("arca-io-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn one_big_zip(dir: &Path) -> PathBuf {
        let path = dir.join("big.zip");
        let mut zip = arca_zip::ZipWriter::new(File::create(&path).unwrap());
        zip.add(
            "big.bin",
            std::io::repeat(7).take(3 * STEP),
            Codec::Deflate,
            Level::NORMAL,
            None,
        )
        .unwrap();
        zip.finish().unwrap();
        path
    }

    #[test]
    fn rewrite_zip_moves_the_new_archive_in_and_keeps_the_old_one() {
        let dir = room("rewrite-ok");
        let archive = dir.join("a.zip");
        fs::write(&archive, b"old").unwrap();
        let wrote = rewrite_zip(&archive, |temp| {
            assert_eq!(temp, dir.join("a.zip.arca-new"));
            fs::write(temp, b"new")?;
            Ok(3)
        });
        assert_eq!(wrote, Ok(3));
        assert_eq!(fs::read(&archive).unwrap(), b"new");
        assert_eq!(fs::read(undo_path(&archive)).unwrap(), b"old");
        assert!(!dir.join("a.zip.arca-new").exists());
    }

    #[test]
    fn rewrite_zip_failure_removes_the_temp_and_leaves_the_archive() {
        let dir = room("rewrite-fail");
        let archive = dir.join("a.zip");
        fs::write(&archive, b"old").unwrap();
        let wrote: std::result::Result<(), String> = rewrite_zip(&archive, |temp| {
            fs::write(temp, b"half")?;
            Err(arca_core::Error::Cancelled)
        });
        assert_eq!(wrote, Err(arca_core::Error::Cancelled.to_string()));
        assert_eq!(fs::read(&archive).unwrap(), b"old");
        assert!(!undo_path(&archive).exists());
        assert!(!dir.join("a.zip.arca-new").exists());
    }

    #[test]
    fn stopping_inside_one_big_entry_removes_the_half_written_file() {
        let dir = room("stop");
        let archive = one_big_zip(&dir);
        let dest = dir.join("out");
        let looks = AtomicUsize::new(0);
        let result = extract(
            &archive,
            &dest,
            &[],
            &|_, _, _| looks.fetch_add(1, Ordering::Relaxed) < 1,
            &|_| Answer::Replace,
            None,
        );
        assert!(
            matches!(result, Err(arca_core::Error::Cancelled)),
            "{result:?}"
        );
        assert!(!dest.join("big.bin").exists());
        assert!(
            looks.load(Ordering::Relaxed) >= 2,
            "one entry has to be asked about more than once"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_big_entry_comes_out_whole_when_nobody_stops_it() {
        let dir = room("whole");
        let archive = one_big_zip(&dir);
        let dest = dir.join("out");
        let written = extract(
            &archive,
            &dest,
            &[],
            &|_, _, _| true,
            &|_| Answer::Replace,
            None,
        )
        .unwrap();
        assert_eq!(written, 3 * STEP);
        assert_eq!(fs::metadata(dest.join("big.bin")).unwrap().len(), 3 * STEP);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn listed(name: &str, offset: u64) -> Entry {
        Entry {
            raw_name: name.as_bytes().to_vec(),
            utf8: true,
            name: name.to_string(),
            size: 0,
            compressed_size: 0,
            method: arca_core::Method::Store,
            crc32: None,
            is_dir: false,
            mtime: None,
            created: None,
            accessed: None,
            attributes: 0,
            offset,
            encrypted: false,
            zipcrypto: false,
            aes_strength: None,
        }
    }

    #[test]
    fn an_entry_is_found_again_only_where_it_was_listed() {
        let entries = [listed("a.txt", 0), listed("b.txt", 1)];
        assert_eq!(
            listed_index(&listed("b.txt", 1), &entries, "RAR").unwrap(),
            1
        );
        for stale in [listed("c.txt", 1), listed("b.txt", 2)] {
            let err = listed_index(&stale, &entries, "ISO").unwrap_err();
            assert_eq!(
                err.to_string(),
                arca_core::Error::Format("ISO entry changed since listing".into()).to_string()
            );
        }
    }

    #[test]
    fn extracted_files_keep_the_time_the_archive_recorded() {
        let dir = room("mtime");
        let archive = dir.join("dated.zip");
        let when = 1_600_000_000;
        let mut zip = arca_zip::ZipWriter::new(File::create(&archive).unwrap());
        zip.add(
            "dated.txt",
            &b"dated"[..],
            Codec::Store,
            Level::STORE,
            Some(when),
        )
        .unwrap();
        zip.finish().unwrap();
        let dest = dir.join("out");
        extract(
            &archive,
            &dest,
            &[],
            &|_, _, _| true,
            &|_| Answer::Cancel,
            None,
        )
        .unwrap();
        let modified = fs::metadata(dest.join("dated.txt"))
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(modified, when as u64);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancelling_the_conflict_prompt_is_a_stop_not_a_broken_archive() {
        let dir = room("cancel");
        let archive = one_big_zip(&dir);
        let dest = dir.join("out");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("big.bin"), b"keep").unwrap();
        let result = extract(
            &archive,
            &dest,
            &[],
            &|_, _, _| true,
            &|_| Answer::Cancel,
            None,
        );
        assert!(
            matches!(result, Err(arca_core::Error::Cancelled)),
            "{result:?}"
        );
        assert_eq!(fs::read(dest.join("big.bin")).unwrap(), b"keep");
        fs::remove_dir_all(&dir).unwrap();
    }

    // A TAR goes through the same guarded destination as the command line:
    // a stop inside a big entry takes the half-written file with it, and the
    // links that are not made are counted for the window to report.
    #[test]
    fn tar_extraction_stops_inside_an_entry_and_counts_the_links_left_out() {
        let dir = room("tar-links");
        let archive = dir.join("links.tar");
        let mut tar = TarWriter::new(File::create(&archive).unwrap());
        tar.add("big.bin", 3 * STEP, 0, 0o644, std::io::repeat(7))
            .unwrap();
        tar.add_link("near", "big.bin", 0, b'2').unwrap();
        tar.add_link("far", "/etc/passwd", 0, b'2').unwrap();
        tar.add_link("up", "../outside", 0, b'2').unwrap();
        tar.add_link("hard", "big.bin", 0, b'1').unwrap();
        tar.finish().unwrap();

        let dest = dir.join("out");
        let looks = AtomicUsize::new(0);
        let stopped = extract(
            &archive,
            &dest,
            &[],
            &|_, _, _| looks.fetch_add(1, Ordering::Relaxed) < 1,
            &|_| Answer::Replace,
            None,
        );
        assert!(
            matches!(stopped, Err(arca_core::Error::Cancelled)),
            "{stopped:?}"
        );
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);

        let mut left_out = 0;
        let written = extract_reporting(
            &archive,
            &dest,
            &[],
            &|_, _, _| true,
            &|_| Answer::Replace,
            None,
            &mut left_out,
        )
        .unwrap();
        assert_eq!(written, 3 * STEP);
        assert_eq!(fs::metadata(dest.join("hard")).unwrap().len(), 3 * STEP);
        assert!(!dest.join("far").exists() && !dest.join("up").exists());
        assert!(!dir.join("outside").exists());
        if cfg!(unix) {
            assert_eq!(left_out, 2);
            assert!(fs::symlink_metadata(dest.join("near"))
                .unwrap()
                .file_type()
                .is_symlink());
        } else {
            assert_eq!(left_out, 3);
            assert!(fs::symlink_metadata(dest.join("near")).is_err());
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
