use std::fs;
use std::path::Path;
use std::process::Command;

fn ok(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_arca"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    String::from_utf8(output.stdout).unwrap()
}

fn formats() -> Vec<&'static str> {
    let mut formats = vec!["tar", "tar.gz", "tar.xz", "tar.bz2", "zip", "7z"];
    if cfg!(feature = "codecs-native") {
        formats.push("tar.zst");
    }
    if cfg!(feature = "rar") {
        formats.push("rar");
    }
    formats
}

#[test]
fn empty_folders_are_kept_in_every_format_that_has_folders() {
    let room = tempfile::tempdir().unwrap();
    let dir = room.path();
    let tree = dir.join("tree");
    fs::create_dir_all(tree.join("empty")).unwrap();
    fs::create_dir_all(tree.join("a/b/deeper")).unwrap();
    fs::write(tree.join("a/file.txt"), b"content").unwrap();

    for ext in formats() {
        let archive = format!("out.{ext}");
        ok(dir, &["create", &archive, "tree", "-l", "1"]);

        let listing = ok(dir, &["list", &archive]);
        for folder in ["tree/empty", "tree/a/b/deeper"] {
            assert!(listing.contains(folder), "{ext}: {folder} in {listing}");
        }

        let dest = format!("x-{}", ext.replace('.', "-"));
        ok(dir, &["extract", &archive, "-o", &dest]);
        let out = dir.join(&dest);
        assert!(out.join("tree/empty").is_dir(), "{ext}");
        assert!(out.join("tree/a/b/deeper").is_dir(), "{ext}");
        assert_eq!(fs::read(out.join("tree/a/file.txt")).unwrap(), b"content");
    }
}

#[test]
fn an_empty_folder_alone_makes_an_archive() {
    let room = tempfile::tempdir().unwrap();
    let dir = room.path();
    fs::create_dir_all(dir.join("nothing")).unwrap();
    for ext in ["tar.xz", "zip"] {
        let archive = format!("alone.{ext}");
        ok(dir, &["create", &archive, "nothing"]);
        let dest = format!("y-{}", ext.replace('.', "-"));
        ok(dir, &["extract", &archive, "-o", &dest]);
        assert!(dir.join(&dest).join("nothing").is_dir(), "{ext}");
    }
}
