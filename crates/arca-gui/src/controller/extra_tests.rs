use super::jobs_tests::{refuses_every_edit, settle};
use super::*;

fn cabinet() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../arca-extra/tests/fixtures/lzx.cab")
}

#[test]
fn a_cabinet_opens_read_only() {
    let mut controller = AppController::new(Settings::default());
    controller.load_listing(cabinet(), None);
    settle(&mut controller);
    assert!(!controller.state.error, "{}", controller.state.notice);
    assert_eq!(controller.state.format, Format::Cab);
    assert!(controller.state.window_title.contains("CAB: read-only"));
    assert!(controller
        .state
        .entries
        .iter()
        .any(|e| e.name == "docs/big.txt"));
}

#[test]
fn cabinet_entries_read_extract_and_test() {
    let archive = cabinet();
    let entries = list_entries(&archive, None, &|_, _, _| true).unwrap().0;
    let mut out = Vec::new();
    read_entry(&archive, 0, &mut out, None, &|_, _, _| true).unwrap();
    assert_eq!(out, b"hello from a cabinet\n");
    let path = extract_one(&archive, &entries[0], None, &|_, _, _| true).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"hello from a cabinet\n");
    let dest = tempfile::tempdir().unwrap();
    let mut left_out = 0;
    let bytes = crate::archive_ops::extract_reporting(
        &archive,
        dest.path(),
        &[],
        &|_, _, _| true,
        &|_| Answer::Replace,
        None,
        &mut left_out,
    )
    .unwrap();
    assert!(bytes > 100_000);
    assert!(dest.path().join("docs/big.txt").is_file());
    let (good, bad) = test_archive(&archive, None, None, &|_, _, _| true).unwrap();
    assert_eq!((good, bad.len()), (2, 0));
    let only: HashSet<String> = ["a.txt".to_string()].into();
    let (good, bad) = test_archive(&archive, Some(&only), None, &|_, _, _| true).unwrap();
    assert_eq!((good, bad.len()), (1, 0));
}

#[test]
fn cabinet_mutation_jobs_are_rejected_before_touching_it() {
    let archive = cabinet();
    refuses_every_edit(&archive, "a.txt", &["read-only"]);
}
