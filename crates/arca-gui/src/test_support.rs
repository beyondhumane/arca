use crate::archive_ops::{compress, run_job_blocking, Answer, Job};
use crate::i18n::{strings, Lang};
use crate::Format;
use arca_core::{Codec, Entry, Level};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const GO: &(dyn Fn(usize, usize, &str) -> bool + Sync) = &|_, _, _| true;

pub(crate) struct Room(pub(crate) PathBuf);

impl Room {
    pub(crate) fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = crate::clipboard::shell_path(fs::canonicalize(std::env::temp_dir()).unwrap());
        let path = temp.join(format!("arca-gui-7z-{}-{serial}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub(crate) fn archive(&self, password: Option<&str>, hidden: bool) -> PathBuf {
        let source = self.0.join("source");
        fs::create_dir_all(source.join("empty")).unwrap();
        fs::write(source.join("a.txt"), b"first contents").unwrap();
        fs::write(source.join("b.txt"), b"second contents").unwrap();
        let out = self.0.join(format!(
            "{}.7z",
            self.0.file_name().unwrap().to_string_lossy()
        ));
        compress(
            &out,
            &[source],
            Format::SevenZ,
            Codec::Deflate,
            Level::NORMAL,
            GO,
            (password, hidden),
        )
        .unwrap();
        out
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.0.join(Path::new(name))
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn replace(_: &Path) -> Answer {
    Answer::Replace
}

pub(crate) fn run(job: Job) -> Result<String, String> {
    run_job_blocking(job, strings(Lang::En), GO, &|_| Answer::Cancel)
}

/// The names in `dir` that a write left under its temporary name.
pub(crate) fn leftovers(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".arca-new"))
        .collect()
}

pub(crate) fn sample(room: &Room) -> PathBuf {
    let source = room.path("source");
    fs::create_dir_all(source.join("inner")).unwrap();
    fs::write(source.join("a.txt"), b"first contents").unwrap();
    fs::write(source.join("inner/b.bin"), vec![7u8; 300_000]).unwrap();
    source
}

pub(crate) fn make(
    out: &Path,
    inputs: &[PathBuf],
    format: Format,
) -> arca_core::Result<(u64, u64)> {
    compress(
        out,
        inputs,
        format,
        Codec::Deflate,
        Level::FAST,
        GO,
        (None, false),
    )
}

/// A ZIP of two files whose archive comment is "antes".
pub(crate) fn commented_zip(room: &Room, name: &str) -> PathBuf {
    let path = room.path(name);
    let mut w = arca_zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (entry, data) in [("a.txt", &b"first file"[..]), ("dir/b.txt", b"second file")] {
        w.add(entry, data, Codec::Deflate, Level::NORMAL, None)
            .unwrap();
    }
    w.set_comment("antes".as_bytes()).unwrap();
    w.finish().unwrap();
    path
}

pub(crate) fn entry(name: &str, is_dir: bool, size: u64) -> Entry {
    Entry {
        raw_name: name.as_bytes().to_vec(),
        utf8: true,
        name: name.to_string(),
        size,
        compressed_size: size,
        method: arca_core::Method::Store,
        crc32: None,
        is_dir,
        mtime: None,
        created: None,
        accessed: None,
        attributes: 0,
        offset: 0,
        encrypted: false,
        zipcrypto: false,
        aes_strength: None,
    }
}
