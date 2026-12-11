use super::disk::ancestors_of;
use super::disk::{
    copy_tree, could_not, desktop_app, duplicate_target, split_exec, transfer_trees,
};
use super::*;
use crate::test_support::Room;

fn settle(controller: &mut AppController) {
    let end = Instant::now() + std::time::Duration::from_secs(30);
    while controller.state.busy
        || controller.working()
        || controller.state.preview.status == PreviewStatus::Loading
    {
        assert!(!controller.receive());
        controller.poll_preview();
        assert!(Instant::now() < end, "worker did not complete");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn names(controller: &AppController) -> Vec<String> {
    controller
        .visible_rows()
        .iter()
        .filter(|row| !row.up)
        .map(|row| row.label.clone())
        .collect()
}

fn populated() -> Room {
    let room = Room::new();
    std::fs::create_dir_all(room.path("nested/deeper")).unwrap();
    std::fs::write(room.path("nested/deeper/leaf.txt"), b"leaf").unwrap();
    std::fs::write(room.path("nested/note.txt"), b"note").unwrap();
    std::fs::write(room.path("top.txt"), b"top level").unwrap();
    std::fs::write(room.path(".hidden"), b"shh").unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("attrib")
        .arg("+h")
        .arg(room.path(".hidden"))
        .status()
        .unwrap()
        .success());
    room
}

#[test]
fn disk_paths_round_trip_through_entry_names() {
    let room = Room::new();
    let dir = disk_dir(&room.0);
    assert!(
        dir.ends_with('/'),
        "a folder name keeps its trailing slash: {dir}"
    );
    assert_eq!(disk_path(&dir), room.0);
    let file = format!("{dir}top.txt");
    assert_eq!(disk_path(&file), room.path("top.txt"));
    #[cfg(unix)]
    assert_eq!(disk_path(""), PathBuf::from("/"));
}

#[test]
fn only_paths_a_listing_can_name_are_pasted() {
    let room = Room::new();
    assert!(super::disk::reaches(&room.path("top.txt")));
    #[cfg(windows)]
    {
        assert!(super::disk::reaches(Path::new(r"\\?\C:\Temp\a.txt")));
        assert!(!super::disk::reaches(Path::new(r"\\server\share\a.txt")));
    }
}

#[test]
fn ancestors_walk_down_from_the_top() {
    assert_eq!(ancestors_of(""), vec![String::new()]);
    assert_eq!(
        ancestors_of("home/user/docs/"),
        vec![
            String::new(),
            "home/".to_string(),
            "home/user/".to_string(),
            "home/user/docs/".to_string(),
        ]
    );
}

#[test]
fn browsing_lists_folders_as_they_are_entered() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    assert!(app.on_disk());
    assert!(!app.state.busy);
    assert_eq!(app.state.active_pane().directory, disk_dir(&room.0));
    assert_eq!(names(&app), vec!["nested", "top.txt"]);

    let nested = disk_dir(&room.path("nested"));
    let loaded = |app: &AppController, dir: &str| {
        app.state
            .disk
            .as_ref()
            .is_some_and(|disk| disk.loaded.contains(dir))
    };
    assert!(
        !loaded(&app, &nested),
        "children are read on entry, not ahead"
    );

    app.go_to(nested.clone());
    assert!(loaded(&app, &nested));
    assert_eq!(names(&app), vec!["deeper", "note.txt"]);
    assert!(app.can_go_up());
    app.go_up();
    assert_eq!(app.state.active_pane().directory, disk_dir(&room.0));
    assert_eq!(names(&app), vec!["nested", "top.txt"]);
    assert_eq!(
        app.state
            .entries
            .iter()
            .filter(|e| e.name == nested)
            .count(),
        1,
        "walking back does not list the folder twice"
    );
}

#[test]
fn hidden_files_follow_the_setting() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    assert!(!names(&app).iter().any(|name| name == ".hidden"));
    app.dispatch(AppAction::SetShowHidden(true));
    assert!(app.state.settings.show_hidden);
    assert!(names(&app).iter().any(|name| name == ".hidden"));
    app.dispatch(AppAction::SetShowHidden(false));
    assert!(!names(&app).iter().any(|name| name == ".hidden"));
}

#[test]
fn an_archive_on_disk_opens_in_place_and_closes_back_onto_its_row() {
    let room = populated();
    let archive = room.archive(None, false);
    let archive_name = archive.file_name().unwrap().to_string_lossy().to_string();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    let index = app
        .state
        .entries
        .iter()
        .position(|entry| entry.name == disk_dir(&room.0) + &archive_name)
        .expect("the archive is listed");

    app.open_disk_entry(index);
    settle(&mut app);
    assert_eq!(app.state.archive.as_deref(), Some(archive.as_path()));
    assert!(!app.on_disk());
    assert!(app.can_close_archive());
    assert_eq!(app.state.format, Format::SevenZ);
    assert_eq!(names(&app), vec!["source"]);
    assert!(app.writable(), "a 7z opened from the disk can be changed");

    app.go_up();
    assert!(app.on_disk());
    assert!(app.state.archive.is_none());
    assert_eq!(app.state.active_pane().directory, disk_dir(&room.0));
    let cursor = app.state.browser.panes[app.state.browser.active].cursor;
    let rows = app.visible_rows();
    let under_cursor = cursor
        .and_then(|i| rows.get(i))
        .map(|row| row.label.clone());
    assert_eq!(under_cursor.as_deref(), Some(archive_name.as_str()));
}

#[test]
fn a_folder_opened_from_the_disk_is_remembered_for_the_next_start() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    let nested = disk_dir(&room.path("nested"));
    app.go_to(nested.clone());
    app.remember_folder();
    let remembered = app.state.settings.last_folder.clone();
    assert_eq!(
        remembered.as_deref(),
        Some(room.path("nested").to_str().unwrap())
    );

    let settings = Settings {
        last_folder: remembered,
        ..Settings::default()
    };
    let mut next = AppController::new(settings);
    next.start_browsing();
    assert!(next.on_disk());
    assert_eq!(next.state.active_pane().directory, nested);

    let gone = Settings {
        last_folder: Some(room.path("missing").to_string_lossy().to_string()),
        ..Settings::default()
    };
    let mut fallback = AppController::new(gone);
    fallback.start_browsing();
    assert!(fallback.on_disk());
    assert_ne!(
        fallback.state.active_pane().directory,
        disk_dir(&room.path("missing"))
    );
}

#[test]
fn pinned_folders_toggle_and_persist_in_settings() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    let nested = room.path("nested");
    assert!(app.pinned_places().is_empty());
    app.dispatch(AppAction::TogglePinned(nested.clone()));
    assert!(app.is_pinned(&nested));
    let pinned = app.pinned_places();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].kind, PlaceKind::Pinned);
    assert_eq!(pinned[0].label, "nested");
    assert_eq!(pinned[0].path, nested);
    app.dispatch(AppAction::TogglePinned(nested.clone()));
    assert!(!app.is_pinned(&nested));
    assert!(app.state.settings.pinned.is_empty());
}

#[test]
fn ticked_rows_resolve_to_absolute_paths_for_compressing() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    let rows = app.visible_rows();
    for row in rows.iter().filter(|row| !row.up) {
        app.set_checked(row, true);
    }
    let mut paths = app.selected_disk_paths();
    paths.sort();
    assert_eq!(paths, vec![room.path("nested"), room.path("top.txt")]);
}

#[test]
fn archive_only_actions_stay_off_while_browsing_the_disk() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    assert!(!app.writable());
    assert!(!app.can_close_archive());
    let rows = app.visible_rows();
    for row in rows.iter().filter(|row| !row.up) {
        app.set_checked(row, true);
    }
    // Removing from the disk asks first, like removing from a zip, and
    // nothing goes until the answer is yes.
    app.request_delete();
    assert!(app.state.confirm_delete.is_some());
    assert!(!app.state.error);
    app.confirm_delete(false);
    assert!(app.state.confirm_delete.is_none());
    assert!(std::fs::metadata(room.path("top.txt")).is_ok());
}

#[test]
fn a_file_on_disk_previews_without_an_archive() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    let index = app
        .state
        .entries
        .iter()
        .position(|entry| entry.name.ends_with("top.txt"))
        .unwrap();
    app.request_preview(index);
    settle(&mut app);
    assert_eq!(app.state.preview.status, PreviewStatus::Ready);
    assert_eq!(app.state.preview.index, Some(index));
    let shown = app.state.preview.entry.as_ref().map(|entry| entry.size);
    assert_eq!(shown, Some("top level".len() as u64));
}

#[test]
fn an_archive_listing_that_lands_after_closing_is_ignored() {
    let room = populated();
    let archive = room.archive(None, false);
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    app.open(archive.clone());
    assert!(app.state.busy && app.state.listing);
    app.close_archive();
    assert!(app.on_disk());
    let (tx, rx) = std::sync::mpsc::channel();
    app.state.channel = Some(rx);
    tx.send(Message::Listing(
        archive,
        Ok((Vec::new(), Vec::new())),
        None,
    ))
    .unwrap();
    app.receive();
    assert!(app.on_disk());
    assert!(app.state.archive.is_none());
    let shown = names(&app);
    assert!(shown.iter().any(|name| name == "top.txt"), "{shown:?}");
    assert!(!shown.iter().any(|name| name == "late"), "{shown:?}");
}

#[test]
fn refreshing_the_disk_keeps_the_selection_by_name() {
    let room = populated();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    let rows = app.visible_rows();
    let top = rows
        .iter()
        .position(|row| row.label == "top.txt")
        .expect("top.txt listed");
    app.set_pane_cursor(app.state.browser.active, Some(top));
    let entry = rows[top].entry.expect("a file row has an entry");
    app.state.active_pane_mut().checked[entry] = true;
    assert_eq!(app.selected_disk_paths(), vec![room.path("top.txt")]);

    std::fs::write(room.path("aaa.txt"), b"sorts first").unwrap();
    app.refresh_disk();
    assert_eq!(app.selected_disk_paths(), vec![room.path("top.txt")]);
    let rows = app.visible_rows();
    let cursor = app
        .state
        .active_pane()
        .cursor
        .expect("cursor survives a refresh");
    assert_eq!(rows[cursor].label, "top.txt");
    assert!(names(&app).contains(&"aaa.txt".to_string()));
}

#[cfg(unix)]
#[test]
fn a_name_with_a_backslash_is_left_out_rather_than_split() {
    let room = populated();
    let odd = room.path("a\\b");
    std::fs::create_dir(&odd).unwrap();
    std::fs::write(odd.join("inside.txt"), b"x").unwrap();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    assert_eq!(
        names(&app),
        vec!["nested".to_string(), "top.txt".to_string()]
    );
    assert!(app.state.entries.iter().all(|e| !e.name.contains('\\')));
}

#[test]
fn a_remembered_flat_view_does_not_apply_on_disk() {
    let room = populated();
    let mut app = AppController::new(Settings {
        flat: true,
        ..Default::default()
    });
    app.transition_browser_view(false, true);
    app.browse_disk(&room.0);
    app.enter_folder_from_pane(
        app.state.browser.active,
        &format!("{}nested/", disk_dir(&room.0)),
    );
    assert!(!app.flat());
    assert_eq!(
        names(&app),
        vec!["deeper".to_string(), "note.txt".to_string()]
    );
}

#[test]
fn a_duplicate_sits_beside_the_original_with_copy_in_its_name() {
    let room = populated();
    let first = duplicate_target(&room.path("top.txt")).unwrap();
    assert_eq!(first, room.path("top copy.txt"));
    std::fs::write(&first, b"x").unwrap();
    assert_eq!(
        duplicate_target(&room.path("top.txt")).unwrap(),
        room.path("top copy 2.txt")
    );
    assert_eq!(
        duplicate_target(&room.path("nested")).unwrap(),
        room.path("nested copy")
    );
}

#[test]
fn a_failed_copy_says_which_file_and_why() {
    let room = populated();
    let missing = room.path("gone.txt");
    let (path, error) = copy_tree(&missing, &room.path("copy.txt")).unwrap_err();
    assert_eq!(path, missing);
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    let s = crate::i18n::strings(crate::i18n::Lang::En);
    let reason = error.to_string();
    assert_eq!(
        could_not(s, true, &path, &error),
        format!("Could not copy gone.txt: {reason}")
    );
    assert_eq!(
        could_not(s, false, &path, &error),
        format!("Could not move gone.txt: {reason}")
    );
}

#[test]
fn a_desktop_file_is_an_opener_when_it_names_the_mime_type() {
    let text = "[Desktop Entry]\nType=Application\nName=Pad\nExec=pad %U\nMimeType=text/plain;text/x-log;\n";
    let app = desktop_app(text, "text/x-log").unwrap();
    assert_eq!((app.name.as_str(), app.exec.as_str()), ("Pad", "pad %U"));
    assert!(desktop_app(text, "image/png").is_none());
    let hidden = "[Desktop Entry]\nType=Application\nName=Pad\nExec=pad\nMimeType=text/plain;\nNoDisplay=true\n";
    assert!(desktop_app(hidden, "text/plain").is_none());
    assert_eq!(
        split_exec("\"/opt/my app/bin\" --open %f"),
        vec!["/opt/my app/bin", "--open", "%f"]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn only_volumes_that_are_not_the_system_count_as_devices() {
    use super::disk::volumes_from_lsblk;
    let text = concat!(
        "NAME=\"loop0\" PATH=\"/dev/loop0\" LABEL=\"\" MOUNTPOINT=\"/snap/core/1\" RM=\"0\" HOTPLUG=\"0\" FSTYPE=\"squashfs\" SIZE=\"74M\" TYPE=\"loop\" MODEL=\"\"\n",
        "NAME=\"vda\" PATH=\"/dev/vda\" LABEL=\"\" MOUNTPOINT=\"\" RM=\"0\" HOTPLUG=\"0\" FSTYPE=\"\" SIZE=\"50G\" TYPE=\"disk\" MODEL=\"\"\n",
        "NAME=\"vda1\" PATH=\"/dev/vda1\" LABEL=\"cloudimg-rootfs\" MOUNTPOINT=\"/\" RM=\"0\" HOTPLUG=\"0\" FSTYPE=\"ext4\" SIZE=\"49G\" TYPE=\"part\" MODEL=\"\"\n",
        "NAME=\"vda15\" PATH=\"/dev/vda15\" LABEL=\"UEFI\" MOUNTPOINT=\"/boot/efi\" RM=\"0\" HOTPLUG=\"0\" FSTYPE=\"vfat\" SIZE=\"99M\" TYPE=\"part\" MODEL=\"\"\n",
        "NAME=\"vda2\" PATH=\"/dev/vda2\" LABEL=\"\" MOUNTPOINT=\"[SWAP]\" RM=\"0\" HOTPLUG=\"0\" FSTYPE=\"swap\" SIZE=\"2G\" TYPE=\"part\" MODEL=\"\"\n",
        "NAME=\"vda3\" PATH=\"/dev/vda3\" LABEL=\"\" MOUNTPOINT=\"/home\" RM=\"0\" HOTPLUG=\"0\" FSTYPE=\"ext4\" SIZE=\"20G\" TYPE=\"part\" MODEL=\"\"\n",
        "NAME=\"vdb\" PATH=\"/dev/vdb\" LABEL=\"\" MOUNTPOINT=\"/mnt/host_share\" RM=\"0\" HOTPLUG=\"0\" FSTYPE=\"ext4\" SIZE=\"10G\" TYPE=\"disk\" MODEL=\"\"\n",
        "NAME=\"sdb1\" PATH=\"/dev/sdb1\" LABEL=\"My\\x20Stick\" MOUNTPOINT=\"\" RM=\"1\" HOTPLUG=\"1\" FSTYPE=\"vfat\" SIZE=\"7.5G\" TYPE=\"part\" MODEL=\"\"\n",
        "NAME=\"sdc1\" PATH=\"/dev/sdc1\" LABEL=\"\" MOUNTPOINT=\"/media/me/disk\" RM=\"1\" HOTPLUG=\"1\" FSTYPE=\"exfat\" SIZE=\"1.8T\" TYPE=\"part\" MODEL=\"Elements\"\n",
    );
    let found = volumes_from_lsblk(text);
    let devices: Vec<&str> = found.iter().map(|v| v.device.as_str()).collect();
    assert_eq!(devices, vec!["/dev/vdb", "/dev/sdb1", "/dev/sdc1"]);
    assert_eq!(found[0].name("volume"), "host_share");
    assert_eq!(found[1].name("volume"), "My Stick");
    assert!(found[1].mount.is_none() && found[1].removable);
    assert_eq!(found[1].place(), std::path::PathBuf::from("/dev/sdb1"));
    assert_eq!(found[2].name("volume"), "Elements 1.8T");
}

#[test]
fn a_file_dropped_from_another_program_is_copied_into_the_folder_shown() {
    let room = Room::new();
    std::fs::create_dir_all(room.path("elsewhere")).unwrap();
    std::fs::create_dir_all(room.path("shown")).unwrap();
    std::fs::write(room.path("elsewhere/note.txt"), b"note").unwrap();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.path("shown"));
    settle(&mut app);
    app.dropped(vec![room.path("elsewhere/note.txt")]);
    settle(&mut app);
    assert!(!app.state.error, "{}", app.state.notice);
    assert!(app.state.archive.is_none());
    assert_eq!(std::fs::read(room.path("shown/note.txt")).unwrap(), b"note");
    assert!(room.path("elsewhere/note.txt").exists());
}

#[test]
fn an_archive_dropped_back_on_its_own_folder_opens() {
    let room = Room::new();
    std::fs::write(room.path("inside.txt"), b"inside").unwrap();
    let archive = room.path("here.zip");
    crate::archive_ops::compress(
        &archive,
        &[room.path("inside.txt")],
        crate::Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.0);
    settle(&mut app);
    app.dropped(vec![archive.clone()]);
    settle(&mut app);
    assert_eq!(app.state.archive.as_deref(), Some(archive.as_path()));
}

#[test]
fn dragging_out_hands_over_each_dragged_row_as_itself() {
    let room = populated();
    let top = disk_dir(&room.path("top.txt"))
        .trim_end_matches('/')
        .to_string();
    let nested = disk_dir(&room.path("nested"));
    let paths = super::disk::drag_paths(&[top, nested, String::new()]);
    assert_eq!(paths.len(), 2);
    assert_eq!(
        std::fs::canonicalize(&paths[0]).unwrap(),
        std::fs::canonicalize(room.path("top.txt")).unwrap()
    );
    assert_eq!(
        std::fs::canonicalize(&paths[1]).unwrap(),
        std::fs::canonicalize(room.path("nested")).unwrap()
    );
}

// The sidebar reads the machine on a thread: asking for places never waits on
// the disk, and the answer arrives a little later.
#[test]
fn places_and_drives_are_read_off_the_drawing_thread() {
    let mut app = AppController::new(Settings::default());
    assert!(app.places().is_empty());
    let started = std::time::Instant::now();
    assert!(
        app.refresh_volumes(),
        "the first reading starts on its own thread"
    );
    assert!(started.elapsed() < std::time::Duration::from_millis(50));
    while app.refresh_volumes() {
        assert!(started.elapsed() < std::time::Duration::from_secs(30));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if super::disk::home_dir().is_some() {
        assert_eq!(app.places()[0].kind, super::disk::PlaceKind::Home);
    }
    assert!(
        !app.refresh_volumes(),
        "nothing is read again before it is due"
    );
}

// Changing only the case of a name is a rename like any other, though on a
// disk that ignores case the new name already "exists".
#[test]
fn a_name_can_change_only_its_case() {
    let room = Room::new();
    std::fs::write(room.path("note.txt"), b"x").unwrap();
    let mut app = AppController::new(Settings::default());
    let dir = super::disk::disk_dir(&room.path(""));
    let dir = if dir.ends_with('/') {
        dir
    } else {
        format!("{dir}/")
    };
    app.rename_on_disk(&format!("{dir}note.txt"), &format!("{dir}Note.txt"));
    assert!(!app.state.error, "{}", app.state.notice);
    let names: Vec<String> = std::fs::read_dir(room.path(""))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["Note.txt"]);
}

fn carry_with(
    picked: &[(std::path::PathBuf, String)],
    dest: &Path,
    copy: bool,
    answer: crate::archive_ops::Answer,
) -> Result<usize, String> {
    let s = crate::i18n::strings(crate::i18n::Lang::En);
    transfer_trees(
        picked,
        dest,
        copy,
        &|_, _, _| true,
        &|_, _| (answer, None),
        s,
    )
}

#[test]
fn replacing_a_folder_merges_it_and_keeps_what_only_the_destination_had() {
    use crate::archive_ops::Answer;
    for copy in [false, true] {
        let room = Room::new();
        for (path, text) in [
            ("from/box/both.txt", "new"),
            ("from/box/inner/new.txt", "new"),
            ("from/box/.hidden", "new"),
            ("to/box/both.txt", "old"),
            ("to/box/only-here.txt", "kept"),
            ("to/box/inner/old.txt", "kept"),
        ] {
            std::fs::create_dir_all(room.path(path).parent().unwrap()).unwrap();
            std::fs::write(room.path(path), text).unwrap();
        }
        std::fs::create_dir_all(room.path("from/box/empty")).unwrap();
        let picked = [(room.path("from/box"), "box".to_string())];
        assert_eq!(
            carry_with(&picked, &room.path("to"), copy, Answer::Replace),
            Ok(1)
        );
        let read = |p: &str| std::fs::read_to_string(room.path(p)).unwrap();
        assert_eq!(read("to/box/both.txt"), "new");
        assert_eq!(read("to/box/only-here.txt"), "kept");
        assert_eq!(read("to/box/inner/old.txt"), "kept");
        assert_eq!(read("to/box/inner/new.txt"), "new");
        assert_eq!(read("to/box/.hidden"), "new");
        assert!(room.path("to/box/empty").is_dir());
        assert_eq!(room.path("from/box").exists(), copy, "copy {copy}");
    }
}

#[test]
fn replacing_a_folder_with_itself_leaves_it_alone() {
    use crate::archive_ops::Answer;
    for copy in [false, true] {
        let room = populated();
        let before = std::fs::read_dir(room.path("nested")).unwrap().count();
        let picked = [(room.path("nested"), "nested".to_string())];
        assert_eq!(carry_with(&picked, &room.0, copy, Answer::Replace), Ok(0));
        let spelled = room.path("nested").join("..");
        assert_eq!(carry_with(&picked, &spelled, copy, Answer::Replace), Ok(0));
        let shouted = room.0.join("NESTED");
        if shouted.exists() {
            let spelled = shouted.join("..");
            assert_eq!(carry_with(&picked, &spelled, copy, Answer::Replace), Ok(0));
        }
        let inside = [(room.path("nested"), "nested".to_string())];
        assert_eq!(
            carry_with(&inside, &room.path("nested/deeper"), copy, Answer::Replace),
            Ok(0)
        );
        assert_eq!(
            std::fs::read_dir(room.path("nested")).unwrap().count(),
            before
        );
    }
}

#[cfg(windows)]
#[test]
fn a_folder_with_a_file_in_use_is_not_half_moved() {
    use crate::archive_ops::Answer;
    use std::os::windows::fs::OpenOptionsExt;
    let room = Room::new();
    std::fs::create_dir_all(room.path("from/box")).unwrap();
    std::fs::create_dir_all(room.path("to")).unwrap();
    std::fs::write(room.path("from/box/free.txt"), "free").unwrap();
    std::fs::write(room.path("from/box/busy.txt"), "busy").unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(room.path("from/box/busy.txt"))
        .unwrap();
    let picked = [(room.path("from/box"), "box".to_string())];
    assert!(carry_with(&picked, &room.path("to"), false, Answer::Replace).is_err());
    drop(held);
    assert_eq!(
        std::fs::read_to_string(room.path("from/box/free.txt")).unwrap(),
        "free"
    );
    assert_eq!(
        std::fs::read_to_string(room.path("from/box/busy.txt")).unwrap(),
        "busy"
    );
    assert!(!room.path("to/box").exists());
}
