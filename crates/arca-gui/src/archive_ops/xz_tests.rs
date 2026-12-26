use super::*;
use crate::test_support::{leftovers, make, replace, sample, Room, GO};
use arca_core::Error;
use std::collections::HashSet;

#[test]
fn xz_names_aliases_and_contents_are_detected() {
    let room = Room::new();
    assert_eq!(detect(Path::new("A/B.TXZ")), Some(Format::TarXz));
    assert_eq!(detect(Path::new("A/B.Tar.Xz")), Some(Format::TarXz));
    assert_eq!(detect(Path::new("A/notes.TXT.XZ")), Some(Format::Xz));
    let source = sample(&room);
    let archive = room.path("bundle.tar.xz");
    make(&archive, &[source], Format::TarXz).unwrap();
    let renamed = room.path("bundle.xz");
    fs::copy(&archive, &renamed).unwrap();
    assert_eq!(detect(&renamed), Some(Format::TarXz));
    let plain = room.path("one.txt.xz");
    make(&plain, &[room.path("source/a.txt")], Format::Xz).unwrap();
    let misnamed = room.path("one.tar.xz");
    fs::copy(&plain, &misnamed).unwrap();
    assert_eq!(detect(&misnamed), Some(Format::Xz));
    assert_eq!(archive_stem(&archive), "bundle");
}

#[test]
fn tar_xz_lists_previews_tests_and_extracts() {
    let room = Room::new();
    let source = sample(&room);
    let archive = room.path("bundle.txz");
    make(&archive, &[source], Format::TarXz).unwrap();
    assert!(leftovers(&room.0).is_empty());
    let (entries, _) = list_entries(&archive, None, GO).unwrap();
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "source/",
            "source/a.txt",
            "source/inner/",
            "source/inner/b.bin"
        ]
    );
    let mut preview = Vec::new();
    read_entry(&archive, 1, &mut preview, None, GO).unwrap();
    assert_eq!(preview, b"first contents");
    assert_eq!(test_archive(&archive, None, None, GO).unwrap(), (2, vec![]));
    let only: HashSet<String> = ["source/inner/b.bin".to_string()].into();
    assert_eq!(test_archive(&archive, Some(&only), None, GO).unwrap().0, 1);
    let dest = room.path("out");
    let written = extract(&archive, &dest, &[], GO, &replace, None).unwrap();
    assert_eq!(written, 300_000 + 14);
    assert_eq!(
        fs::read(dest.join("source/inner/b.bin")).unwrap(),
        vec![7u8; 300_000]
    );
    let picked = room.path("picked");
    extract(
        &archive,
        &picked,
        &[false, false, false, true],
        GO,
        &replace,
        None,
    )
    .unwrap();
    assert!(!picked.join("source/a.txt").exists());
    assert!(picked.join("source/inner/b.bin").exists());
    let opened = extract_one(&archive, &entries[3], None, GO).unwrap();
    assert_eq!(fs::read(&opened).unwrap(), vec![7u8; 300_000]);
    let _ = fs::remove_dir_all(opened.parent().unwrap().parent().unwrap());
}

#[test]
fn standalone_xz_is_one_entry_named_after_the_archive() {
    let room = Room::new();
    sample(&room);
    let input = room.path("source/inner/b.bin");
    assert_eq!(
        quick_output(std::slice::from_ref(&input), Format::Xz)
            .file_name()
            .unwrap(),
        "b.bin.xz"
    );
    let archive = room.path("b.bin.xz");
    let (from, _) = make(&archive, std::slice::from_ref(&input), Format::Xz).unwrap();
    assert_eq!(from, 300_000);
    let (entries, _) = list_entries(&archive, None, GO).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "b.bin");
    assert_eq!(entries[0].size, 300_000);
    let mut preview = Vec::new();
    read_entry(&archive, 0, &mut preview, None, GO).unwrap();
    assert_eq!(preview.len(), 300_000);
    assert!(read_entry(&archive, 1, &mut preview, None, GO).is_err());
    assert_eq!(test_archive(&archive, None, None, GO).unwrap(), (1, vec![]));
    let dest = room.path("out");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("b.bin"), b"older").unwrap();
    let rename = |_: &Path| Answer::Rename;
    assert_eq!(
        extract(&archive, &dest, &[], GO, &rename, None).unwrap(),
        300_000
    );
    assert_eq!(fs::read(dest.join("b.bin")).unwrap(), b"older");
    assert_eq!(fs::read(dest.join("b (1).bin")).unwrap().len(), 300_000);
    let opened = extract_one(&archive, &entries[0], None, GO).unwrap();
    assert_eq!(fs::read(&opened).unwrap().len(), 300_000);
    let _ = fs::remove_dir_all(opened.parent().unwrap());
}

#[test]
fn standalone_xz_refuses_folders_and_several_files() {
    let room = Room::new();
    let source = sample(&room);
    let out = room.path("many.xz");
    for inputs in [
        vec![source.clone()],
        vec![source.join("a.txt"), source.join("inner/b.bin")],
    ] {
        assert!(matches!(
            make(&out, &inputs, Format::Xz),
            Err(Error::Unsupported(m)) if m.contains(".tar.xz")
        ));
        assert!(!out.exists());
    }
    assert!(leftovers(&room.0).is_empty());
}

#[test]
fn stopped_or_failed_creation_leaves_no_archive() {
    let room = Room::new();
    let source = sample(&room);
    let big = room.path("big.bin");
    let data: Vec<u8> = (0..9u32 << 20)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    fs::write(&big, &data).unwrap();
    let stop: Notify<'_> = &|_, _, _| false;
    for (out, inputs, format) in [
        (room.path("big.bin.xz"), vec![big.clone()], Format::Xz),
        (room.path("all.tar.xz"), vec![source.clone()], Format::TarXz),
    ] {
        let result = compress(
            &out,
            &inputs,
            format,
            Codec::Deflate,
            Level::STORE,
            stop,
            (None, false),
        );
        assert!(matches!(result, Err(Error::Cancelled)), "{format:?}");
        assert!(!out.exists());
    }
    let busy = room.path("taken.tar.xz");
    fs::create_dir(&busy).unwrap();
    fs::create_dir(room.path("taken.tar.xz.arca-new")).unwrap();
    assert!(make(&busy, &[source], Format::TarXz).is_err());
    assert!(busy.is_dir());
    fs::remove_dir(room.path("taken.tar.xz.arca-new")).unwrap();
    assert!(leftovers(&room.0).is_empty());
}

#[test]
fn damaged_xz_reports_errors_and_publishes_nothing() {
    let room = Room::new();
    let source = sample(&room);
    let plain = room.path("b.bin.xz");
    make(&plain, &[source.join("inner/b.bin")], Format::Xz).unwrap();
    let mut bytes = fs::read(&plain).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x55;
    fs::write(&plain, &bytes).unwrap();
    let (good, bad) = test_archive(&plain, None, None, GO).unwrap();
    assert_eq!(good, 0);
    assert_eq!(bad.len(), 1);
    let dest = room.path("out");
    assert!(extract(&plain, &dest, &[], GO, &replace, None).is_err());
    assert_eq!(fs::read_dir(&dest).map_or(0, |d| d.count()), 0);
    let mut preview = b"unchanged".to_vec();
    assert!(read_entry(&plain, 0, &mut preview, None, GO).is_err());

    let archive = room.path("bundle.tar.xz");
    make(&archive, &[source], Format::TarXz).unwrap();
    let full = fs::read(&archive).unwrap();
    let cut = room.path("cut.tar.xz");
    for keep in [full.len() - 1, full.len() / 2, 40] {
        fs::write(&cut, &full[..keep]).unwrap();
        let dest = room.path(&format!("cut-{keep}"));
        assert!(extract(&cut, &dest, &[], GO, &replace, None).is_err());
        assert!(!dest.join("source/inner/b.bin").exists());
        assert!(test_archive(&cut, None, None, GO).map_or(true, |(_, bad)| !bad.is_empty()));
    }
}

#[test]
fn a_stop_during_a_small_xz_job_publishes_nothing() {
    let room = Room::new();
    let source = sample(&room);
    let stop: Notify<'_> = &|_, _, _| false;
    let small = source.join("a.txt");
    let out = room.path("a.txt.xz");
    let result = compress(
        &out,
        std::slice::from_ref(&small),
        Format::Xz,
        Codec::Deflate,
        Level::FAST,
        stop,
        (None, false),
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(!out.exists());
    let tarxz = room.path("tiny.tar.xz");
    let result = compress(
        &tarxz,
        std::slice::from_ref(&small),
        Format::TarXz,
        Codec::Deflate,
        Level::FAST,
        &|i, _, _| i == 0,
        (None, false),
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(!tarxz.exists());
    make(&out, &[small], Format::Xz).unwrap();
    let dest = room.path("out");
    assert!(matches!(
        extract(&out, &dest, &[], stop, &replace, None),
        Err(Error::Cancelled)
    ));
    assert!(!dest.join("a.txt").exists());
    assert!(matches!(
        test_archive(&out, None, None, stop),
        Err(Error::Cancelled)
    ));
    assert!(leftovers(&room.0).is_empty());
}

// Two ZIP entries of one name, both replaced: the later one wins, as it would
// extracting in order, and never a mix of the two written at once.
#[test]
fn the_later_of_two_same_named_zip_entries_is_the_one_extracted() {
    let room = Room::new();
    let archive = room.path("dup.zip");
    let mut zip = arca_zip::ZipWriter::new(File::create(&archive).unwrap());
    for body in [&b"first"[..], &b"second, which is longer"[..]] {
        zip.add("dup.txt", body, Codec::Store, Level::STORE, None)
            .unwrap();
    }
    zip.finish().unwrap();
    for run in 0..20 {
        let dest = room.path(&format!("out{run}"));
        extract(&archive, &dest, &[], GO, &replace, None).unwrap();
        assert_eq!(
            fs::read(dest.join("dup.txt")).unwrap(),
            b"second, which is longer"
        );
    }
}

// Replacing a file with an entry that then fails to come out, here for a wrong
// password, leaves the file that was there as it was.
#[test]
fn a_failed_replace_keeps_the_file_it_would_have_replaced() {
    let room = Room::new();
    let archive = room.path("locked.zip");
    let mut zip = arca_zip::ZipWriter::new(File::create(&archive).unwrap());
    zip.add_with_password(
        "keep.txt",
        &b"from the archive"[..],
        Codec::Deflate,
        Level::FAST,
        None,
        Some("right"),
    )
    .unwrap();
    zip.finish().unwrap();
    let dest = room.path("out");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("keep.txt"), b"mine").unwrap();
    assert!(extract(&archive, &dest, &[], GO, &replace, Some("wrong")).is_err());
    assert_eq!(fs::read(dest.join("keep.txt")).unwrap(), b"mine");
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
}

// Two names that differ only in case are one file on Windows and macOS, and
// must not be written by two threads at once there.
#[test]
fn zip_entries_that_differ_only_in_case_are_one_file_where_the_disk_says_so() {
    let room = Room::new();
    let archive = room.path("case.zip");
    let mut zip = arca_zip::ZipWriter::new(File::create(&archive).unwrap());
    for (name, body) in [
        ("Readme.txt", &b"upper"[..]),
        ("readme.txt", &b"lower, later"[..]),
    ] {
        zip.add(name, body, Codec::Store, Level::STORE, None)
            .unwrap();
    }
    zip.finish().unwrap();
    let dest = room.path("out");
    extract(&archive, &dest, &[], GO, &replace, None).unwrap();
    if cfg!(any(windows, target_os = "macos")) {
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
        assert_eq!(fs::read(dest.join("readme.txt")).unwrap(), b"lower, later");
    } else {
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 2);
    }
}

// An archive written into the folder it is made from, over an older copy of
// itself, leaves both the older copy and itself out.
#[test]
fn an_archive_made_inside_its_own_folder_leaves_itself_out() {
    let room = Room::new();
    let source = sample(&room);
    for format in [Format::Zip, Format::Tar, Format::TarGz, Format::SevenZ] {
        let out = source.join(format!("pack.{}", format.extension()));
        fs::write(&out, b"an older archive").unwrap();
        make(&out, std::slice::from_ref(&source), format).unwrap();
        let (entries, _) = list_entries(&out, None, GO).unwrap();
        assert!(
            entries.iter().all(|e| !e.name.contains("pack.")),
            "{format:?}: {:?}",
            entries.iter().map(|e| &e.name).collect::<Vec<_>>()
        );
        fs::remove_file(&out).unwrap();
    }
}

// Stopping halfway through an archive that replaces another leaves the other
// one where it was, for the formats that used to write in place.
#[test]
fn a_stopped_replacement_keeps_the_archive_it_was_replacing() {
    let room = Room::new();
    let source = sample(&room);
    let stop: Notify<'_> = &|_, _, _| false;
    for format in [Format::Zip, Format::Tar, Format::TarGz] {
        let out = room.path(&format!("old.{}", format.extension()));
        fs::write(&out, b"keep me").unwrap();
        let r = compress(
            &out,
            std::slice::from_ref(&source),
            format,
            Codec::Deflate,
            Level::FAST,
            stop,
            (None, false),
        );
        assert!(r.is_err(), "{format:?}");
        assert_eq!(fs::read(&out).unwrap(), b"keep me", "{format:?}");
        assert!(leftovers(&room.0).is_empty(), "{format:?}");
    }
}

// Two archives called the same in different folders: opening from the second
// must not write over the copy the first one handed to another program.
#[test]
fn opening_from_two_archives_with_one_name_keeps_both_copies() {
    let room = Room::new();
    let opened: Vec<(PathBuf, &str)> = ["first", "second"]
        .into_iter()
        .map(|text| {
            let dir = room.path(text);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("note.txt"), text).unwrap();
            let archive = dir.join("same.zip");
            make(&archive, &[dir.join("note.txt")], Format::Zip).unwrap();
            let entries = list_entries(&archive, None, GO).unwrap().0;
            let opened = extract_one(&archive, &entries[0], None, GO).unwrap();
            let again = extract_one(&archive, &entries[0], None, GO).unwrap();
            assert_eq!(opened, again, "opening it again reuses its folder");
            (opened, text)
        })
        .collect();
    let read: Vec<_> = opened
        .iter()
        .map(|(path, _)| fs::read_to_string(path).unwrap())
        .collect();
    for (path, _) in &opened {
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
    assert_eq!(read, ["first", "second"]);
}
