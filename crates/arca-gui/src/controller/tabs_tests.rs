use super::*;
use crate::test_support::Room;

fn settle(controller: &mut AppController) {
    let end = Instant::now() + std::time::Duration::from_secs(60);
    while controller.state.busy || controller.working() {
        assert!(!controller.receive());
        assert!(Instant::now() < end, "worker did not complete");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn shown(controller: &AppController) -> Vec<String> {
    controller
        .visible_rows()
        .iter()
        .filter(|row| !row.up)
        .map(|row| row.label.clone())
        .collect()
}

fn zip(room: &Room, name: &str, files: &[&str]) -> PathBuf {
    let source = room.path(&format!("{name}-source"));
    fs::create_dir_all(&source).unwrap();
    for file in files {
        fs::write(source.join(file), file.as_bytes()).unwrap();
    }
    let out = room.path(&format!("{name}.zip"));
    compress(
        &out,
        &[source],
        Format::Zip,
        Codec::Deflate,
        Level::FAST,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    out
}

fn two_folders() -> Room {
    let room = Room::new();
    fs::create_dir_all(room.path("left/inner")).unwrap();
    fs::write(room.path("left/one.txt"), b"1").unwrap();
    fs::create_dir_all(room.path("right")).unwrap();
    fs::write(room.path("right/two.txt"), b"2").unwrap();
    room
}

#[test]
fn each_tab_keeps_its_own_folder_rows_and_history() {
    let room = two_folders();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.path("left"));
    settle(&mut app);
    app.go_to(disk_dir(&room.path("left/inner")));
    settle(&mut app);
    app.go_back();
    settle(&mut app);
    assert!(shown(&app).contains(&"one.txt".to_string()));
    assert!(app.can_go_forward());

    assert!(app.new_tab(Some(room.path("right"))));
    settle(&mut app);
    assert_eq!(app.tab_count(), 2);
    assert_eq!(app.active_tab(), 1);
    assert_eq!(shown(&app), vec!["two.txt".to_string()]);
    assert!(!app.can_go_forward());

    assert!(app.switch_tab(0));
    settle(&mut app);
    assert!(shown(&app).contains(&"one.txt".to_string()));
    assert!(app.can_go_forward(), "the history came back with the tab");
    let labels = app.tab_labels();
    assert_eq!(labels[0].name, "left");
    assert_eq!(labels[1].name, "right");
    assert!(!labels[0].archive && !labels[1].archive);
}

#[test]
fn going_back_to_an_archive_tab_reads_nothing() {
    let room = Room::new();
    let archive = zip(&room, "bundle", &["a.txt", "b.txt"]);
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    settle(&mut app);
    assert!(app.new_tab(Some(archive.clone())));
    settle(&mut app);
    assert_eq!(app.state.archive.as_ref(), Some(&archive));
    let listed = app.state.entries.len();
    assert!(listed >= 2);
    assert_eq!(app.tab_labels()[1].name, "bundle.zip");
    assert!(app.tab_labels()[1].archive);

    assert!(app.switch_tab(0));
    settle(&mut app);
    assert!(app.on_disk());
    assert!(shown(&app).contains(&"bundle.zip".to_string()));

    assert!(app.switch_tab(1));
    assert!(!app.state.listing, "the listing was kept, not read again");
    assert!(!app.state.busy);
    assert_eq!(app.state.entries.len(), listed);
    assert_eq!(app.state.archive.as_ref(), Some(&archive));
    assert_eq!(app.tab_showing(&archive), None);
    assert!(app.switch_tab(0));
    assert_eq!(app.tab_showing(&archive), Some(1));
}

#[test]
fn an_archive_rewritten_behind_its_tab_is_read_again() {
    let room = Room::new();
    let archive = zip(&room, "bundle", &["a.txt"]);
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    settle(&mut app);
    assert!(app.new_tab(Some(archive.clone())));
    settle(&mut app);
    let before = app.state.entries.len();
    assert!(app.switch_tab(0));
    settle(&mut app);

    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::remove_file(&archive).unwrap();
    let rebuilt = zip(&room, "bundle", &["a.txt", "b.txt", "c.txt"]);
    assert_eq!(rebuilt, archive);

    assert!(app.switch_tab(1));
    settle(&mut app);
    assert!(
        app.state.entries.len() > before,
        "{} entries after the rewrite, {before} before",
        app.state.entries.len()
    );
}

#[test]
fn closing_the_tab_in_front_brings_its_neighbour_and_the_last_one_stays() {
    let room = two_folders();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.path("left"));
    settle(&mut app);
    assert!(app.new_tab(Some(room.path("right"))));
    settle(&mut app);
    assert!(app.new_tab(Some(room.path("left/inner"))));
    settle(&mut app);
    assert_eq!(app.tab_count(), 3);

    assert!(app.switch_tab(1));
    settle(&mut app);
    assert!(app.close_tab(1));
    settle(&mut app);
    assert_eq!(app.tab_count(), 2);
    assert_eq!(app.active_tab(), 1);
    assert_eq!(app.tab_labels()[1].name, "inner");
    assert_eq!(app.tab_labels()[0].name, "left");

    assert!(app.close_tab(0));
    assert_eq!(app.tab_count(), 1);
    assert_eq!(app.active_tab(), 0);
    assert_eq!(app.tab_labels()[0].name, "inner");
    assert!(!app.close_tab(0), "the window's last tab is the window's");
}

#[test]
fn a_tab_being_read_cannot_be_put_away() {
    let room = Room::new();
    let archive = zip(&room, "bundle", &["a.txt"]);
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    settle(&mut app);
    assert!(app.new_tab(None));
    settle(&mut app);
    app.open(archive);
    assert!(app.state.listing);
    assert!(!app.switch_tab(0));
    assert!(!app.new_tab(None));
    assert!(!app.cycle_tab(true));
    settle(&mut app);
    assert!(app.cycle_tab(true));
    assert_eq!(app.active_tab(), 0);
}

#[test]
fn a_window_opened_for_one_job_has_no_tabs() {
    let mut app = AppController::new(Settings::default());
    app.state.one_shot = true;
    assert!(!app.new_tab(None));
    assert_eq!(app.tab_count(), 1);
}

#[test]
fn moving_a_tab_keeps_the_one_in_front_in_front() {
    let room = two_folders();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.path("left"));
    settle(&mut app);
    assert!(app.new_tab(Some(room.path("right"))));
    settle(&mut app);
    assert!(app.new_tab(Some(room.path("left/inner"))));
    settle(&mut app);
    let names = |app: &AppController| -> Vec<String> {
        app.tab_labels()
            .into_iter()
            .map(|label| label.name)
            .collect()
    };
    assert_eq!(names(&app), ["left", "right", "inner"]);

    app.move_tab(2, 0);
    assert_eq!(names(&app), ["inner", "left", "right"]);
    assert_eq!(app.active_tab(), 0);

    app.move_tab(1, 2);
    assert_eq!(names(&app), ["inner", "right", "left"]);
    assert_eq!(app.active_tab(), 0);
    assert_eq!(shown(&app), Vec::<String>::new());

    assert!(app.switch_tab(2));
    settle(&mut app);
    assert!(shown(&app).contains(&"one.txt".to_string()));
}

#[test]
fn undo_goes_to_the_tab_that_holds_the_archive() {
    let room = Room::new();
    let archive = zip(&room, "bundle", &["a.txt", "b.txt"]);
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    settle(&mut app);
    assert!(app.new_tab(Some(archive.clone())));
    settle(&mut app);
    let name = app
        .state
        .entries
        .iter()
        .find(|entry| entry.name.ends_with("a.txt"))
        .unwrap()
        .name
        .clone();
    app.run_job(Job::Delete {
        archive: archive.clone(),
        names: vec![name],
        password: None,
    });
    settle(&mut app);
    assert!(app.state.undo.is_some());
    let fewer = app.state.entries.len();

    assert!(app.switch_tab(0));
    settle(&mut app);
    app.undo_last();
    settle(&mut app);
    assert_eq!(app.active_tab(), 1);
    assert_eq!(app.state.archive.as_ref(), Some(&archive));
    assert!(app.state.entries.len() > fewer);
}
