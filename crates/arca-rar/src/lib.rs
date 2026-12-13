//! RAR support: reading any family, and creating new RAR5 archives, solid or
//! not, encrypted or not, whole or as volumes, with or without a recovery
//! record. Existing archives are never modified.

use arca_core::{Entry, Error, Level, Result};
use std::path::{Path, PathBuf};

mod memory;
mod naming;
#[cfg(feature = "rar")]
mod reader;
#[cfg(feature = "rar")]
mod repair;
#[cfg(feature = "rar")]
mod volumes;
#[cfg(feature = "rar")]
mod writer;

pub use memory::{pack_in_memory, MemoryArchive};
pub use naming::{first_volume_name, set_stem};

/// Ceilings enforced by [`create_rar`], chosen to match what the reader
/// accepts so every archive Arca writes is one Arca can open again.
/// They describe the API, not the build, so clients can show them even
/// when the `rar` feature is off.
pub mod create_limits {
    const MIB: u64 = 1024 * 1024;
    /// Members per archive, the same as the reader's header-count limit.
    pub const MAX_ENTRIES: usize = 100_000;
    /// UTF-8 bytes in one member name, after backslashes become slashes.
    pub const MAX_NAME_BYTES: usize = arca_core::limits::MAX_NAME;
    /// Bytes in one source file.
    pub const MAX_MEMBER_BYTES: u64 = 4 * 1024 * MIB;
    /// Bytes across all source files.
    pub const MAX_TOTAL_BYTES: u64 = 16 * 1024 * MIB;
    /// Estimated header bytes: names plus a fixed allowance per member.
    pub const MAX_HEADER_BYTES: u64 = 64 * MIB;
    /// Managed writer memory: compression workspace, retained headers and
    /// spool bookkeeping. Not a process-RAM limit; see `rars::WriterResources`.
    /// The writer charges each compression job about 260 MiB however little
    /// it uses, and admits as many jobs as fit, so this is what lets the cores
    /// work side by side: sixteen jobs on 144 MiB of mixed files stayed under
    /// 230 MiB resident in all.
    pub const WRITER_MEMORY_BYTES: u64 = 4096 * MIB;
    /// Logical bytes the writer may spool to disk beside the output.
    pub const MAX_SPOOL_BYTES: u64 = 16 * 1024 * MIB;
    /// Volumes in one set, the same as the reader opens.
    pub const MAX_VOLUMES: usize = 256;
    /// The smallest volume size accepted, recovery record and headers included.
    pub const MIN_VOLUME_BYTES: u64 = 64 * 1024;
    /// The largest recovery record, as a percentage of the archive.
    pub const MAX_RECOVERY_PERCENT: u8 = 100;
    /// The largest member the writer applies a data filter to. The reader
    /// decodes a filtered member whole, up to this many bytes.
    pub const MAX_FILTERED_MEMBER_BYTES: u64 = 64 * MIB;
}

pub use arca_core::extraction::Conflict;
pub use arca_core::Progress;

pub struct RarArchive {
    entries: Vec<Entry>,
    // The Unix permissions each member recorded, where it was made on Unix.
    #[cfg(feature = "rar")]
    modes: Vec<Option<u32>>,
    #[cfg(feature = "rar")]
    inner: volumes::Volumes,
}

impl RarArchive {
    /// Opens a standalone archive or a complete set from any volume. Siblings
    /// are resolved only in the selected directory when the selected archive's
    /// metadata requires volumes. Numbered and legacy sets resolve to volume one.
    ///
    /// Available volume numbers/flags and split metadata are checked; checksums
    /// are verified while decoding. RAR has no universal set identifier, so
    /// unrelated unsplit volumes with matching metadata cannot always be
    /// distinguished. Older families also lack reliable volume ordinals.
    pub fn open(path: &Path, password: Option<&str>) -> Result<Self> {
        Self::open_with_progress(path, password, &|_, _, _| true)
    }

    pub fn open_with_progress(
        path: &Path,
        password: Option<&str>,
        progress: &Progress<'_>,
    ) -> Result<Self> {
        #[cfg(feature = "rar")]
        return reader::open(path, password, progress);
        #[cfg(not(feature = "rar"))]
        {
            let _ = (path, password, progress);
            Err(disabled())
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn test(&self, password: Option<&str>, progress: &Progress<'_>) -> Result<()> {
        #[cfg(feature = "rar")]
        return reader::test(self, password, progress);
        #[cfg(not(feature = "rar"))]
        {
            let _ = (password, progress);
            Err(disabled())
        }
    }

    /// Checks a password against the first encrypted file only, decoding as
    /// little of the archive as gets there, instead of all of it as [`test`]
    /// does. A wrong password fails here; a right one says nothing about
    /// whether the rest of the archive is intact.
    ///
    /// [`test`]: Self::test
    pub fn check_password(&self, password: &str, progress: &Progress<'_>) -> Result<()> {
        #[cfg(feature = "rar")]
        return reader::check_password(self, password, progress);
        #[cfg(not(feature = "rar"))]
        {
            let _ = (password, progress);
            Err(disabled())
        }
    }

    pub fn read_entry(&self, index: usize, password: Option<&str>) -> Result<Vec<u8>> {
        #[cfg(feature = "rar")]
        return reader::read_entry(self, index, password);
        #[cfg(not(feature = "rar"))]
        {
            let _ = (index, password);
            Err(disabled())
        }
    }

    /// Decodes the archive once and streams each file into the writer `open`
    /// gives for its index in [`entries`], or skips it on `None`. Nothing is
    /// written to disk. Solid predecessors are decoded whatever is asked for,
    /// and a damaged member stops the whole pass.
    ///
    /// [`entries`]: Self::entries
    pub fn read_entries_to(
        &self,
        password: Option<&str>,
        progress: &Progress<'_>,
        open: &mut dyn FnMut(usize) -> Option<Box<dyn std::io::Write>>,
    ) -> Result<()> {
        #[cfg(feature = "rar")]
        return reader::read_entries_to(self, password, progress, open);
        #[cfg(not(feature = "rar"))]
        {
            let _ = (password, progress, open);
            Err(disabled())
        }
    }

    /// The archive comment, from the first volume, if it has one. A RAR 4
    /// comment is compressed, so it is decoded under the same limits as a
    /// member, and held to 1 MiB.
    pub fn comment(&self, password: Option<&str>) -> Result<Option<String>> {
        #[cfg(feature = "rar")]
        return reader::comment(self, password);
        #[cfg(not(feature = "rar"))]
        {
            let _ = password;
            Err(disabled())
        }
    }

    /// Verifies the entire stream in private staging before touching destinations.
    /// Publication errors can leave earlier verified files in place; it is not a
    /// transaction over the destination directory. Solid predecessors are decoded
    /// and count against limits even when they are not selected.
    pub fn extract(
        &self,
        dest: &Path,
        wanted: &[bool],
        password: Option<&str>,
        progress: &Progress<'_>,
        conflict: &dyn Fn(&Path) -> Conflict,
    ) -> Result<u64> {
        #[cfg(feature = "rar")]
        return reader::extract(self, dest, wanted, password, progress, conflict);
        #[cfg(not(feature = "rar"))]
        {
            let _ = (dest, wanted, password, progress, conflict);
            Err(disabled())
        }
    }
}

/// What [`repair`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repaired {
    /// Whether anything was wrong. When nothing was, nothing is written.
    pub changed: bool,
    /// Whether damaged member data was rebuilt, rather than only the
    /// recovery record or the end of the archive.
    pub data_repaired: bool,
}

/// Rebuilds a damaged single-volume RAR at `output` from the recovery record
/// it carries, which the archive must have been made with. `input` is only
/// read and `output` may not be it. The result is staged beside `output`,
/// opened and tested (unless its data is encrypted and no password is
/// given), and only then given its name.
///
/// An archive whose headers are too damaged to be parsed cannot be repaired
/// this way: the recovery record is found through them.
pub fn repair(
    input: &Path,
    output: &Path,
    password: Option<&str>,
    progress: &Progress<'_>,
) -> Result<Repaired> {
    #[cfg(feature = "rar")]
    return repair::repair(input, output, password, progress);
    #[cfg(not(feature = "rar"))]
    {
        let _ = (input, output, password, progress);
        Err(disabled())
    }
}

/// The error for modifying an existing RAR archive, which stays unsupported.
pub fn read_only() -> Error {
    arca_core::Format::Rar.read_only()
}

/// One member of a new archive: the file or directory to read and the name
/// it gets inside the archive. Directories are stored as single empty entries;
/// walking a tree is the caller's job, as it is for the other writers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreateOptions<'a> {
    pub level: Level,
    /// Compresses the members as one stream, each against those before it.
    pub solid: bool,
    /// Encrypts every member with AES-256, as WinRAR's `-p`. Must not be empty.
    pub password: Option<&'a str>,
    /// Encrypts the headers too, so names cannot be listed without the
    /// password, as WinRAR's `-hp`. Requires `password`.
    pub hide_names: bool,
    /// Writes a volume set whose files are each at most this many bytes, as
    /// WinRAR's `-v`, at least [`create_limits::MIN_VOLUME_BYTES`].
    pub volume: Option<u64>,
    /// Adds a recovery record of this percentage, 1 to 100, to the archive or
    /// to each volume, as WinRAR's `-rr`.
    pub recovery: Option<u8>,
}

impl CreateOptions<'_> {
    /// Refuses what no archive can be made with, before any input is read:
    /// an empty password, hidden names without one, a recovery record outside
    /// 1 to 100 percent, and volumes smaller than
    /// [`create_limits::MIN_VOLUME_BYTES`]. [`create_rar`] checks it again.
    pub fn check(&self) -> Result<()> {
        if self.hide_names && self.password.is_none_or(str::is_empty) {
            return Err(Error::Format(
                "hiding RAR names requires a nonempty password".into(),
            ));
        }
        if self.password.is_some_and(str::is_empty) {
            return Err(Error::Format(
                "RAR encryption requires a nonempty password".into(),
            ));
        }
        if let Some(percent) = self.recovery {
            if percent == 0 || percent > create_limits::MAX_RECOVERY_PERCENT {
                return Err(Error::Format(format!(
                    "a RAR recovery record is 1 to {} percent, not {percent}",
                    create_limits::MAX_RECOVERY_PERCENT
                )));
            }
        }
        if let Some(size) = self.volume {
            if size < create_limits::MIN_VOLUME_BYTES {
                return Err(Error::Limit(format!(
                    "a RAR volume must hold at least {} bytes, not {size}",
                    create_limits::MIN_VOLUME_BYTES
                )));
            }
        }
        Ok(())
    }
}

impl Default for CreateOptions<'_> {
    fn default() -> Self {
        Self {
            level: Level::NORMAL,
            solid: false,
            password: None,
            hide_names: false,
            volume: None,
            recovery: None,
        }
    }
}

/// Creates a new RAR5 archive at `output` from `sources`, in the order given,
/// and returns the files it published: `output` alone, or the volumes in
/// order when [`CreateOptions::volume`] asks for a set.
///
/// A set is named as WinRAR names one: `name.part1.rar`, `name.part2.rar` and
/// so on for `name.rar`, with as many digits as the last number needs
/// (`part01` for a set of ten or more). A set that fits in one volume is
/// published as `output` itself.
///
/// Policy:
/// - `output` must not exist, not even as a dangling link; nothing is ever
///   replaced. For a volume set, no `name.partN.rar` may exist either. Its
///   parent directory must exist. A `.cbr` output is refused.
/// - Names use `/` (backslashes are converted), must be relative, free of
///   `..`, drive letters, control characters, `:<>"|?*`, Windows device names
///   and trailing dots or spaces, and unique without regard to case. A file
///   may not share a name with a directory implied by another member.
/// - Sources must be regular files or directories; symbolic links and special
///   files are refused rather than followed. Sizes are checked against
///   [`create_limits`] up front and again while reading: a source that changes
///   size, modification time or identity during the write fails the write.
/// - Everything is written to a uniquely named `.arca-*.rar.part` file in the
///   output directory, with any spooling beside it, then reopened with the
///   reader and fully decoded. Only an archive that passes is published, via a
///   hard link so the name appears complete or not at all. On filesystems
///   without hard links the name is reserved exclusively and the staged file
///   is renamed over the reservation. A volume set is staged as a whole in a
///   private `.arca-*.rar.parts` directory there, opened and decoded from its
///   first volume with the password, and its volumes are then given their
///   names one by one without replacing anything, the first one last; if one
///   cannot be, those already named are removed again. Cancellation, write
///   errors and failed verification leave no file behind at `output` or in
///   its directory.
/// - An encrypted archive encrypts every member, directories included, with
///   the same password; with `hide_names` the headers are encrypted as well.
///
/// `progress` receives `(members done, members total, member name)` during
/// the source scan, the write (including compression progress inside large
/// members) and the verification pass; returning `false` cancels and yields
/// [`Error::Cancelled`]. The last call precedes publication, so a `false`
/// there still leaves nothing behind; nothing is reported once the archive
/// has its name.
pub fn create_rar(
    output: &Path,
    sources: &[Source],
    options: &CreateOptions<'_>,
    progress: &Progress<'_>,
) -> Result<Vec<PathBuf>> {
    #[cfg(feature = "rar")]
    return writer::create(output, sources, options, progress);
    #[cfg(not(feature = "rar"))]
    {
        let _ = (output, sources, options, progress);
        Err(disabled_writer())
    }
}

/// The first volume [`create_rar`] published for `output` with a volume size:
/// `output` itself when the set fitted in one, else `name.part1.rar` with as
/// many digits as the set needed. Before creation, or when nothing is there,
/// it is `output`.
pub fn first_volume(output: &Path) -> PathBuf {
    if output.exists() {
        return output.to_path_buf();
    }
    let digits = create_limits::MAX_VOLUMES.to_string().len();
    (1..=digits)
        .map(|width| output.with_file_name(numbered_set(output, width).name(1)))
        .find(|path| path.exists())
        .unwrap_or_else(|| output.to_path_buf())
}

/// The `name.partN.rar` volumes, `N` written with `width` digits, of a set
/// made at `output`, where `name` is its file name without a final `.rar` in
/// any case.
fn numbered_set(output: &Path, width: usize) -> naming::Naming {
    let name = output
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let at = name.len().saturating_sub(4);
    let stem = match name.get(at..) {
        Some(extension) if extension.eq_ignore_ascii_case(".rar") => &name[..at],
        _ => &name,
    };
    naming::Naming::Numbered {
        stem: stem.into(),
        width,
    }
}

#[cfg(not(feature = "rar"))]
fn disabled() -> Error {
    Error::Unsupported("RAR reading is disabled in this build; rebuild with --features rar".into())
}

#[cfg(not(feature = "rar"))]
fn disabled_writer() -> Error {
    Error::Unsupported("RAR creation is disabled in this build; rebuild with --features rar".into())
}

#[cfg(all(test, not(feature = "rar")))]
mod tests {
    use super::*;

    #[test]
    fn disabled_reader_never_opens_the_file() {
        assert!(
            matches!(RarArchive::open(Path::new("not-present.rar"), None), Err(Error::Unsupported(message)) if message.contains("--features rar"))
        );
    }

    #[test]
    fn disabled_writer_touches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("new.rar");
        let sources = [Source {
            path: PathBuf::from("not-present.txt"),
            name: "not-present.txt".into(),
        }];
        let result = create_rar(&output, &sources, &CreateOptions::default(), &|_, _, _| {
            true
        });
        assert!(
            matches!(result, Err(Error::Unsupported(message)) if message.contains("RAR creation") && message.contains("--features rar"))
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
