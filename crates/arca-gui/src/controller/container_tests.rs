use super::jobs_tests::{refuses_every_edit, settle};
use super::*;
use crate::test_support::GO;

fn container(dir: &Path, name: &str) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let input = dir.join("mimetype");
    fs::write(&input, b"application/epub+zip").unwrap();
    let archive = dir.join(name);
    let files = [arca_zip::Source {
        path: input,
        name: "mimetype".into(),
        size: 20,
        mtime: 0,
        codec: Codec::Store,
        level: Level::STORE,
    }];
    arca_zip::create_zip(&archive, &files, 1, None, GO).unwrap();
    archive
}

#[test]
fn zip_containers_open_with_their_own_label() {
    let dir = std::env::temp_dir().join(format!("arca-container-open-{}", std::process::id()));
    for (name, format, label) in [
        ("app.APK", Format::Apk, "APK"),
        ("book.epub", Format::Epub, "EPUB"),
        ("pkg-1.0-py3-none-any.whl", Format::Whl, "WHL"),
    ] {
        let archive = container(&dir, name);
        let mut controller = AppController::new(Settings::default());
        controller.load_listing(archive.clone(), None);
        settle(&mut controller);
        assert!(!controller.state.error, "{}", controller.state.notice);
        assert_eq!(controller.state.format, format);
        assert_eq!(controller.state.entries.len(), 1);
        assert!(
            controller
                .state
                .window_title
                .contains(&format!("({label}: read-only)")),
            "{}",
            controller.state.window_title
        );
        assert!(controller.state.waiting_on_password.is_none());
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn zip_container_mutation_jobs_are_rejected_before_touching_the_archive() {
    let dir = std::env::temp_dir().join(format!("arca-container-write-{}", std::process::id()));
    let archive = container(&dir, "app.jar");
    refuses_every_edit(&archive, "mimetype", &["JAR", "read-only"]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn zip_container_edit_requests_name_the_real_format() {
    let dir = std::env::temp_dir().join(format!("arca-container-notice-{}", std::process::id()));
    let archive = container(&dir, "comic.cbz");
    let mut controller = AppController::new(Settings::default());
    controller.load_listing(archive.clone(), None);
    settle(&mut controller);
    controller.request_delete();
    assert!(controller.state.error);
    assert!(
        controller.state.notice.contains("CBZ") && controller.state.notice.contains("read-only"),
        "{}",
        controller.state.notice
    );
    controller.state.error = false;
    controller.begin_password_change();
    assert!(
        controller.state.notice.contains("CBZ"),
        "{}",
        controller.state.notice
    );
    let _ = fs::remove_dir_all(dir);
}
