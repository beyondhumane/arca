use super::actions::*;
use super::browser::{column_slot, scroll_target, ROW_HEIGHT};
use super::dialogs::{dialog_max_height, dialog_width, keystroke};
use super::layout::*;
use super::sidebar::folder_children;
use super::*;
use crate::tree::Folder;

#[test]
fn shell_keeps_compact_and_normal_startup_sizes() {
    assert_eq!(shell_size(true), COMPACT_SIZE);
    assert_eq!(shell_size(false), NORMAL_SIZE);
    assert!(MINIMUM_SIZE.0 <= NORMAL_SIZE.0);
    assert!(MINIMUM_SIZE.1 <= NORMAL_SIZE.1);
}

#[test]
fn dialogs_fit_compact_and_normal_viewports() {
    for (width, height) in [MINIMUM_SIZE, COMPACT_SIZE, NORMAL_SIZE, (480., 280.)] {
        for kind in [
            ModalKind::Add,
            ModalKind::Settings,
            ModalKind::Shortcuts,
            ModalKind::Conflict,
            ModalKind::Password,
        ] {
            assert!(dialog_width(kind, width) <= width - 32.);
            assert!(dialog_max_height(height) + 96. <= height.max(256.));
            assert!(dialog_max_height(height) >= 160.);
        }
    }
    assert_eq!(dialog_width(ModalKind::Add, NORMAL_SIZE.0), 640.);
    assert_eq!(dialog_width(ModalKind::Settings, 1200.), 1040.);
}

#[test]
fn the_side_buttons_of_the_mouse_go_back_and_forward() {
    assert_eq!(
        side_button(egui::PointerButton::Extra1),
        Some(Shortcut::Back)
    );
    assert_eq!(
        side_button(egui::PointerButton::Extra2),
        Some(Shortcut::Forward)
    );
    assert_eq!(side_button(egui::PointerButton::Primary), None);
    assert_eq!(side_button(egui::PointerButton::Middle), None);
}

#[test]
fn breadcrumbs_keep_root_and_nearest_folders() {
    assert_eq!(breadcrumb_indices(4, 1000.), ((0..4).collect(), Vec::new()));
    assert_eq!(breadcrumb_indices(6, 1000.), (vec![0, 2, 3, 4, 5], vec![1]));
    assert_eq!(breadcrumb_indices(6, 800.), (vec![0, 4, 5], vec![1, 2, 3]));
}

#[test]
fn one_click_selects_a_folder_unless_panes_follow_it() {
    let mut folder = crate::up_row("parent/child/");
    folder.up = false;
    folder.is_dir = true;
    assert!(!super::browser::click_opens_folder(&folder, false, false));
    assert!(super::browser::click_opens_folder(&folder, false, true));
    assert!(!super::browser::click_opens_folder(&folder, true, true));
    let mut file = folder.clone();
    file.is_dir = false;
    assert!(!super::browser::click_opens_folder(&file, false, true));
    let up = crate::up_row("parent/");
    assert!(!super::browser::click_opens_folder(&up, false, true));
}

#[test]
fn conflict_actions_answer_every_supported_choice() {
    let answers = [
        Answer::Replace,
        Answer::ReplaceAll,
        Answer::Skip,
        Answer::SkipAll,
        Answer::Rename,
        Answer::RenameAll,
        Answer::Cancel,
    ];
    for answer in answers {
        let mut controller = AppController::new(Settings::default());
        let (tx, rx) = channel();
        controller.enqueue(crate::controller::Task::new(
            "asking",
            "x",
            Box::new(move |messages, replies, _, _| {
                let _ = messages.send(crate::controller::Message::Conflict(
                    "already-there.txt".into(),
                ));
                let _ = tx.send(replies.recv());
                let _ = messages.send(crate::controller::Message::Done(String::new()));
            }),
        ));
        while controller.conflict().is_none() {
            controller.receive();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        controller.dispatch(AppAction::AnswerConflict(answer, None));
        assert_eq!(rx.recv().unwrap().unwrap(), answer);
        assert!(controller.conflict().is_none());
    }
}

#[test]
fn shift_f10_opens_the_row_menu_from_the_keyboard() {
    assert_eq!(
        shortcut_for(false, true, false, "f10", false),
        Some(Shortcut::ContextMenu)
    );
    assert_eq!(shortcut_for(false, true, false, "f10", true), None);
    assert_eq!(shortcut_for(false, false, false, "f10", false), None);
}

#[test]
fn background_events_are_blocked_by_modals_and_native_pickers() {
    assert!(background_event_allowed(false, false));
    assert!(!background_event_allowed(true, false));
    assert!(!background_event_allowed(false, true));
    assert!(!background_event_allowed(true, true));
}

#[test]
fn the_extraction_picker_opens_beside_the_archive() {
    let folder = std::env::temp_dir().join("picker");
    let archive = folder.join("a.zip");
    assert_eq!(picker_start(Some(&archive)), Some(folder));
    assert_eq!(picker_start(Some(Path::new("a.zip"))), None);
    assert_eq!(picker_start(None), None);
}

#[test]
fn clipboard_actions_require_capability_idle_archive_and_selection() {
    assert!(clipboard_action_allowed(true, true, true, 1, true));
    assert!(!clipboard_action_allowed(false, true, true, 1, true));
    assert!(!clipboard_action_allowed(true, false, true, 1, true));
    assert!(!clipboard_action_allowed(true, true, false, 1, true));
    assert!(!clipboard_action_allowed(true, true, true, 0, true));
    assert!(clipboard_action_allowed(true, true, true, 0, false));
    assert!(!clipboard_action_allowed(true, true, false, 0, false));
}

#[test]
fn moving_the_cursor_scrolls_only_as_far_as_it_has_to() {
    let height = ROW_HEIGHT * 10.0;
    assert_eq!(scroll_target(0.0, height, 3, ROW_HEIGHT), 0.0);
    assert_eq!(
        scroll_target(ROW_HEIGHT * 20.0, height, 5, ROW_HEIGHT),
        ROW_HEIGHT * 5.0
    );
    assert_eq!(scroll_target(0.0, height, 10, ROW_HEIGHT), ROW_HEIGHT);
    assert_eq!(scroll_target(0.0, height, 9, ROW_HEIGHT), 0.0);
}

#[test]
fn every_column_reads_its_width_from_its_own_slot() {
    // The widths vector is the one written to gui.conf: the name first,
    // then `Columns::ALL` in order. A slot off by one would hand a column
    // the width of its neighbour and the file would still load.
    assert_eq!(column_slot(SortColumn::Name), 0);
    for (index, (column, _)) in Columns::ALL.iter().enumerate() {
        assert_eq!(column_slot(*column), index + 1);
    }
    let widths = Settings::default_widths();
    assert_eq!(widths.len(), Columns::ALL.len() + 1);
    // A column cannot be pulled below what it needs to stay readable.
    assert!(Settings::least(0) > Settings::least(1));
}

#[test]
fn read_only_archives_never_offer_mutation_actions() {
    for action in [
        RowAction::Rename,
        RowAction::Delete,
        RowAction::Cut,
        RowAction::Paste,
        RowAction::NewFolder,
    ] {
        assert!(action.writable_only());
    }
    for action in [
        RowAction::Open,
        RowAction::View,
        RowAction::Copy,
        RowAction::ExtractSelection,
        RowAction::TestSelection,
    ] {
        assert!(!action.writable_only());
    }
}

#[test]
fn the_row_menu_only_offers_the_clipboard_where_there_is_one() {
    // A menu entry that can never do anything is worse than no entry, so
    // copy, cut and paste are left out rather than greyed out.
    let offered: Vec<bool> = RowAction::ALL.iter().map(|a| a.offered(false)).collect();
    assert!(RowAction::ALL.iter().all(|a| a.offered(true)));
    for action in [RowAction::Copy, RowAction::Paste] {
        assert_eq!(offered[action as usize], clipboard::AVAILABLE);
    }
    assert_eq!(offered[RowAction::Cut as usize], clipboard::CUTS);
    assert!(offered[RowAction::Open as usize]);
    assert!(offered[RowAction::Delete as usize]);
    // The element id of each menu row is built from `action as usize`, so
    // an action added out of order would silently share an id.
    for (index, action) in RowAction::ALL.iter().enumerate() {
        assert_eq!(*action as usize, index);
    }
}

#[test]
fn a_paste_on_disk_moves_copies_or_duplicates_like_the_explorer() {
    let roots = vec!["C:/a/one.txt".to_string(), "C:/b/two/".to_string()];
    assert_eq!(
        paste_plan(&roots, true, "C:/b/"),
        PastePlan {
            moved: vec!["C:/a/one.txt".into()],
            ..PastePlan::default()
        }
    );
    assert_eq!(
        paste_plan(&roots, false, "C:/b/"),
        PastePlan {
            copied: vec!["C:/a/one.txt".into()],
            duplicated: vec!["C:/b/two".into()],
            ..PastePlan::default()
        }
    );
    assert_eq!(
        paste_plan(&roots, false, "c:/A/").duplicated,
        vec!["C:/a/one.txt".to_string()]
    );
    let faded = cut_rows(&roots);
    for row in ["C:/a/one.txt", "C:/b/two/", "C:/b/two"] {
        assert!(faded.contains(row), "{row}");
    }
}

#[test]
fn the_menu_under_the_last_row_asks_for_nothing_that_needs_a_row() {
    // It is built with an index past the end, so an entry that reads the
    // row would do nothing at best, and act on a stale one at worst.
    for action in RowAction::EMPTY_SPACE {
        assert!(matches!(
            action,
            RowAction::NewFolder
                | RowAction::Paste
                | RowAction::SelectAll
                | RowAction::Pin
                | RowAction::Properties
                | RowAction::Compress
                | RowAction::ExtractAll
                | RowAction::TestArchive
        ));
        assert!(
            action.about_the_place()
                || matches!(
                    action,
                    RowAction::Compress | RowAction::Pin | RowAction::Properties
                )
        );
    }
    // Making a folder is the reason the menu exists, and it is the one
    // entry the row menu must not repeat.
    assert!(RowAction::EMPTY_SPACE.contains(&RowAction::NewFolder));
}

#[test]
fn the_tree_works_a_place_from_inside_it_and_a_thing_from_above_it() {
    // `folder_action` navigates by this. Reading it the wrong way round
    // would make a folder in the folder above the one clicked, or rename
    // that one instead of the one the menu was opened on.
    for action in [
        RowAction::Open,
        RowAction::Paste,
        RowAction::SelectAll,
        RowAction::NewFolder,
    ] {
        assert!(action.about_the_place());
    }
    for action in [
        RowAction::Rename,
        RowAction::Delete,
        RowAction::Copy,
        RowAction::Cut,
        RowAction::CopyNames,
        RowAction::ExtractSelection,
        RowAction::TestSelection,
    ] {
        assert!(!action.about_the_place());
    }
}

#[test]
fn every_folder_of_the_tree_is_named_by_the_path_it_navigates_to() {
    // The id is what `Navigate` is dispatched with, so a nested folder
    // whose id is only its own name would send the window to the wrong
    // place -- or nowhere.
    let mut root = Folder::default();
    let src = root.kids.entry("src".to_string()).or_default();
    src.kids.entry("deep".to_string()).or_default();
    root.kids.entry("docs".to_string()).or_default();

    let items = folder_children(&root, "");
    let ids = items.iter().map(|item| item.1.clone()).collect::<Vec<_>>();
    assert_eq!(ids, vec!["docs/".to_string(), "src/".to_string()]);
    let nested = folder_children(items[1].2, &items[1].1);
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].1, "src/deep/");
    assert_eq!(nested[0].0, "deep");
}

#[test]
fn shortcuts_are_spelled_the_way_the_platform_spells_them() {
    let en = crate::i18n::strings(super::Lang::En);
    let es = crate::i18n::strings(super::Lang::Es);
    assert_eq!(keystroke("ctrl-shift-c", false, en), "Ctrl+Shift+C");
    assert_eq!(keystroke("ctrl-shift-c", true, en), "⌘⇧C");
    assert_eq!(keystroke("alt-left", false, en), "Alt+←");
    assert_eq!(keystroke("+", false, en), "+");
    assert_eq!(keystroke("f5", false, en), "F5");
    assert_eq!(keystroke("shift-delete", false, en), "Shift+Delete");
    assert_eq!(keystroke("shift-delete", false, es), "Mayús+Supr");
    assert_eq!(keystroke("shift-delete", true, es), "⇧Supr");
    assert_eq!(keystroke("enter", false, es), "Intro");
}

#[test]
fn a_new_window_is_offered_where_a_new_tab_is() {
    for on_disk in [true, false] {
        assert_eq!(
            RowAction::OpenInNewWindow.shown(on_disk),
            RowAction::OpenInNewTab.shown(on_disk)
        );
    }
    assert!(RowAction::OpenInNewWindow.shown(true));
    assert!(!RowAction::OpenInNewWindow.shown(false));
    for lang in [super::Lang::En, super::Lang::Es, super::Lang::Uk] {
        let s = crate::i18n::strings(lang);
        assert!(!RowAction::OpenInNewWindow.label(s).0.is_empty());
        assert_ne!(s.open_in_new_window, s.open_in_new_tab);
    }
}

#[test]
fn every_menu_shortcut_is_a_spec_the_formatter_knows() {
    let en = crate::i18n::strings(super::Lang::En);
    for action in RowAction::ALL {
        let (_, keys) = action.label(en);
        assert!(
            keys.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{keys}"
        );
    }
    assert_eq!(RowAction::Copy.label(en).1, "ctrl-c");
    assert_eq!(RowAction::Trash.label(en).1, "delete");
}

#[test]
fn a_modifier_shortcut_still_works_while_a_text_field_has_the_keyboard() {
    // Ctrl+O is never text, so it must not wait behind the filter box; F5
    // is a key a text field could want, so it must.
    assert_eq!(
        shortcut_for(true, false, false, "o", true),
        Some(Shortcut::Open)
    );
    assert_eq!(
        shortcut_for(true, true, false, "c", true),
        Some(Shortcut::CopyNames)
    );
    assert_eq!(
        shortcut_for(false, false, true, "w", true),
        Some(Shortcut::ExtractHere)
    );
    assert_eq!(shortcut_for(false, false, false, "f5", true), None);
    assert_eq!(shortcut_for(false, false, false, "escape", true), None);
    assert_eq!(
        shortcut_for(false, false, false, "f5", false),
        Some(Shortcut::Refresh)
    );
    // Ctrl+Shift+C is the names as text, not the files.
    assert_eq!(shortcut_for(true, true, false, "o", false), None);
    assert_eq!(shortcut_for(false, false, false, "q", false), None);
    // The keypad's plus picks a group and its minus drops one; both are
    // bare keys, so both stand aside for a text field.
    assert_eq!(
        shortcut_for(false, false, false, "+", false),
        Some(Shortcut::PickGroup(true))
    );
    assert_eq!(
        shortcut_for(false, false, false, "minus", false),
        Some(Shortcut::PickGroup(false))
    );
    assert_eq!(shortcut_for(false, false, false, "+", true), None);
    assert_eq!(
        shortcut_for(true, false, false, "z", false),
        Some(Shortcut::Undo)
    );
    assert_eq!(
        shortcut_for(false, false, false, "f3", false),
        Some(Shortcut::View)
    );
}

#[test]
fn history_shortcuts_yield_to_text_editing() {
    assert_eq!(shortcut_for(true, false, false, "z", true), None);
    for (key, action) in [("left", Shortcut::Back), ("right", Shortcut::Forward)] {
        assert_eq!(shortcut_for(false, false, true, key, false), Some(action));
        assert_eq!(shortcut_for(false, false, true, key, true), None);
        assert_eq!(shortcut_for(false, false, false, key, false), None);
    }
}

#[test]
fn the_explorer_shortcuts_mean_what_they_mean_there() {
    let cases = [
        (true, true, false, "n", Shortcut::NewFolder),
        (true, false, false, "w", Shortcut::CloseTab),
        (true, false, false, "t", Shortcut::NewTab),
        (false, false, true, "t", Shortcut::Test),
        (true, false, false, "d", Shortcut::Duplicate),
        (false, false, true, "enter", Shortcut::Properties),
        (false, false, true, "up", Shortcut::Up),
        (false, false, true, "d", Shortcut::EditPath),
        (false, false, true, "p", Shortcut::TogglePreview),
        (false, false, false, "f4", Shortcut::EditPath),
    ];
    for (ctrl, shift, alt, key, action) in cases {
        assert_eq!(
            shortcut_for(ctrl, shift, alt, key, false),
            Some(action),
            "{key}"
        );
    }
    // Ctrl+N stays Compress; only with Shift is it a folder.
    assert_eq!(
        shortcut_for(true, false, false, "n", false),
        Some(Shortcut::Compress)
    );
    // Keys that would move a caret or open something while a name is being
    // typed are left to the text box.
    for (alt, key) in [(true, "enter"), (true, "up"), (false, "f4")] {
        assert_eq!(shortcut_for(false, false, alt, key, true), None, "{key}");
    }
    // Alt+D reaches the path bar from a filter box, as it does in the Explorer.
    assert_eq!(
        shortcut_for(false, false, true, "d", true),
        Some(Shortcut::EditPath)
    );
}

#[test]
fn context_destinations_name_the_clicked_folder_or_containing_directory() {
    let mut row = crate::up_row("parent/child/");
    for action in [RowAction::Paste, RowAction::NewFolder] {
        assert_eq!(
            action.destination(Some(&row), "parent/child/"),
            Some("parent/".into())
        );
        row.up = false;
        row.path = "parent/child/".into();
        assert_eq!(
            action.destination(Some(&row), "parent/"),
            Some(row.path.clone())
        );
        row.is_dir = false;
        assert_eq!(
            action.destination(Some(&row), "parent/"),
            Some("parent/".into())
        );
        assert_eq!(action.destination(None, ""), Some(String::new()));
        for lang in super::super::Lang::ALL {
            let s = crate::i18n::strings(lang);
            let (label, _) = action.label(s);
            // Inside the folder being shown the entry says only what it does;
            // over another folder it names that folder, by its leaf alone.
            assert_eq!(action.destination_label(label, None, "", s), label);
            let mut folder = crate::up_row("parent/child/deeper/");
            folder.up = false;
            let named = action.destination_label(label, Some(&folder), "parent/", s);
            assert!(
                named.starts_with(label) && named.ends_with("child"),
                "{named}"
            );
            assert!(!named.contains('/'));
        }
        row = crate::up_row("parent/child/");
    }
    for action in [RowAction::Delete, RowAction::Rename, RowAction::Copy] {
        assert!(action.destination(Some(&row), "parent/child/").is_none());
    }
}

#[test]
fn every_settings_control_has_its_own_slot_in_draw_order() {
    // The dialog builds each control's element id from `control as
    // usize`, so a control added out of order would silently share an
    // id with another one.
    for (index, control) in SettingsControl::ALL.iter().enumerate() {
        assert_eq!(*control as usize, index);
    }
}

#[test]
fn empty_folder_label_is_not_reported_as_archive_contents() {
    // Every language, because the point of the label is that it says the
    // folder is empty rather than that the archive is unreadable, and a
    // translation that loses the difference is the same bug in Spanish.
    for lang in super::super::Lang::ALL {
        let s = crate::i18n::strings(lang);
        assert_eq!(empty_state_aria_label(false, false, "", s), s.empty_folder);
        assert_eq!(
            empty_state_aria_label(false, false, "  ", s),
            s.empty_folder
        );
        assert_eq!(empty_state_aria_label(false, false, "zip", s), s.no_matches);
        assert_eq!(empty_state_aria_label(false, true, "", s), s.cannot_open);
        assert_eq!(empty_state_aria_label(true, false, "", s), s.opening);
        assert_ne!(s.opening, s.empty_folder);
        assert_ne!(s.empty_folder, s.cannot_open);
    }
}

#[test]
fn a_searched_row_says_where_it_is_below_the_folder_searched() {
    let row = crate::Row {
        label: "redist.txt".to_string(),
        path: "Game/_CommonRedist/DirectX/redist.txt".to_string(),
        kind: crate::tree::Kind::Text,
        is_dir: false,
        entry: Some(0),
        size: 1,
        packed: 1,
        method: "deflate",
        encrypted: false,
        zipcrypto: false,
        count: 0,
        mtime: None,
        created: None,
        accessed: None,
        attributes: 0,
        crc32: None,
        up: false,
    };
    let s = crate::i18n::strings(super::super::Lang::En);
    // Searching from a folder: the way back to the archive root is already
    // in the breadcrumbs and does not need repeating on every row.
    assert_eq!(
        column_text(&row, SortColumn::Path, s, "Game/_CommonRedist/"),
        "DirectX"
    );
    // A hit sitting directly in the folder being searched has nothing to add.
    assert_eq!(
        column_text(&row, SortColumn::Path, s, "Game/_CommonRedist/DirectX/"),
        ""
    );
    // The flat view reads from the top, so it keeps the whole folder.
    assert_eq!(
        column_text(&row, SortColumn::Path, s, ""),
        "Game/_CommonRedist/DirectX"
    );
}

#[test]
fn arrow_keys_move_the_cursor_by_the_names_egui_gives_them() {
    let name = |key: egui::Key| key.name().to_ascii_lowercase();
    assert_eq!(
        cursor_step(&name(egui::Key::ArrowDown), Some(0), 5),
        Some(1)
    );
    assert_eq!(cursor_step(&name(egui::Key::ArrowUp), Some(3), 5), Some(2));
    assert_eq!(
        cursor_step(&name(egui::Key::ArrowDown), Some(5), 5),
        Some(5)
    );
    assert_eq!(cursor_step(&name(egui::Key::ArrowUp), None, 5), Some(0));
    assert_eq!(cursor_step(&name(egui::Key::PageDown), Some(0), 5), Some(5));
    assert_eq!(cursor_step(&name(egui::Key::End), Some(0), 5), Some(5));
    assert_eq!(cursor_step(&name(egui::Key::Home), Some(4), 5), Some(0));
    assert_eq!(cursor_step(&name(egui::Key::A), Some(4), 5), None);
}

#[test]
fn settings_search_finds_a_section_by_the_settings_inside_it() {
    use super::dialogs::section_words;
    let s = crate::i18n::strings(crate::i18n::Lang::En);
    assert!(section_words(SettingsSection::Appearance, s)
        .iter()
        .any(|word| word.to_lowercase().contains("theme")));
}

#[test]
fn columns_show_whole_panes_and_keep_the_active_one() {
    use super::browser::column_slots;
    assert_eq!(column_slots(2, 1, 240., 9., 1000.), (0, 240.));
    let (first, width) = column_slots(5, 4, 240., 9., 700.);
    assert_eq!(first, 3);
    assert!((width * 2. + 9. * 2. - 700. - 9.).abs() < 0.01);
    assert_eq!(column_slots(5, 1, 240., 9., 700.).0, 1);
    assert_eq!(column_slots(3, 2, 240., 9., 100.), (2, 100.));
}

#[test]
fn resize_edges_pick_corners_then_sides_and_nothing_inside() {
    use egui::ResizeDirection as D;
    let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(800.0, 600.0));
    let at = |x: f32, y: f32| super::resize_edge(rect, egui::pos2(x, y)).map(|(d, _)| d);
    assert_eq!(at(2.0, 2.0), Some(D::NorthWest));
    assert_eq!(at(798.0, 598.0), Some(D::SouthEast));
    assert_eq!(at(400.0, 598.0), Some(D::South));
    assert_eq!(at(798.0, 300.0), Some(D::East));
    assert_eq!(at(2.0, 300.0), Some(D::West));
    assert_eq!(at(400.0, 2.0), Some(D::North));
    assert_eq!(at(10.0, 598.0), Some(D::SouthWest));
    assert_eq!(at(400.0, 300.0), None);
    assert_eq!(at(-1.0, 300.0), None);
}

#[test]
fn clipboard_notices_and_progress_read_in_each_language() {
    use crate::i18n::{strings, Lang};
    let en = strings(Lang::En);
    assert_eq!(
        en.clipboard_windows_only,
        "File clipboard integration is available on Windows only."
    );
    assert_eq!(
        fill(
            en.progress_status,
            &[("verb", "Extracting"), ("progress", "3 / 9")]
        ),
        "Extracting \u{b7} 3 / 9"
    );
    let es = strings(Lang::Es);
    assert_ne!(es.clipboard_windows_only, en.clipboard_windows_only);
    assert_ne!(es.preparing_move, en.preparing_move);
    assert_ne!(es.preparing_copy, en.preparing_copy);
    assert_ne!(es.preparing_move, es.preparing_copy);
}

#[test]
fn f2_starts_renaming_a_file_on_disk_too() {
    let room = crate::test_support::Room::new();
    std::fs::write(room.path("note.txt"), b"note").unwrap();
    let ctx = egui::Context::default();
    let mut shell = Shell::new(&ctx, crate::Startup::Browse(None));
    shell.controller = crate::controller::AppController::new(crate::settings::Settings::default());
    shell.controller.browse_disk(&room.path(""));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while shell.controller.state.busy || shell.controller.working() {
        shell.controller.receive();
        assert!(std::time::Instant::now() < end, "listing did not finish");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let index = shell
        .controller
        .visible_rows()
        .iter()
        .position(|row| row.label == "note.txt")
        .unwrap();
    shell.controller.state.active_pane_mut().cursor = Some(index);
    shell.shortcut(Shortcut::Rename);
    assert!(
        shell.controller.state.renaming.is_none(),
        "the cursor alone is not a selection"
    );
    let row = shell.controller.visible_rows()[index].clone();
    shell.controller.set_checked(&row, true);
    shell.shortcut(Shortcut::Rename);
    let renaming = shell.controller.state.renaming.clone();
    assert_eq!(
        renaming.map(|(_, label)| label).as_deref(),
        Some("note.txt")
    );
}

#[test]
fn f2_on_the_row_that_goes_up_renames_nothing() {
    let room = crate::test_support::Room::new();
    std::fs::create_dir(room.path("inner")).unwrap();
    let ctx = egui::Context::default();
    let mut shell = Shell::new(&ctx, crate::Startup::Browse(None));
    shell.controller = crate::controller::AppController::new(crate::settings::Settings::default());
    shell.controller.browse_disk(&room.path("inner"));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while shell.controller.state.busy || shell.controller.working() {
        shell.controller.receive();
        assert!(std::time::Instant::now() < end, "listing did not finish");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let up = shell
        .controller
        .visible_rows()
        .iter()
        .position(|row| row.up)
        .expect("a folder below the top has a row that goes up");
    shell.controller.state.active_pane_mut().cursor = Some(up);
    shell.shortcut(Shortcut::Rename);
    assert!(shell.controller.state.renaming.is_none());
}

// Properties opens on one look at the path; a folder is walked separately,
// and only the walk answers for its size and what it holds.
#[test]
fn properties_of_a_folder_wait_for_the_walk_to_give_a_size() {
    let room = crate::test_support::Room::new();
    let dir = room.path("tree");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("a.txt"), b"12345").unwrap();
    std::fs::write(dir.join("sub/b.txt"), b"678").unwrap();
    let glance = inspect(&dir, false, false);
    assert!(glance.is_dir && glance.counting);
    assert_eq!((glance.files, glance.size), (0, 0));
    let walked = inspect(&dir, false, true);
    assert!(!walked.counting);
    assert_eq!((walked.files, walked.folders, walked.size), (2, 1, 8));
    let file = inspect(&dir.join("a.txt"), false, false);
    assert!(!file.counting);
    assert_eq!(file.size, 5);
}

// A band pulled with Ctrl held keeps what was picked: its starting point is
// read per row on show, the index the rows look themselves up by, and not per
// entry of the archive, which is a different order inside any folder.
#[test]
fn a_ctrl_band_starts_from_the_rows_already_picked() {
    let ctx = egui::Context::default();
    let mut shell = Shell::new(&ctx, crate::Startup::Browse(None));
    let mut c = crate::controller::AppController::new(crate::settings::Settings::default());
    c.state.entries = ["dir/a.txt", "dir/b.txt", "dir/c.txt", "root.txt"]
        .iter()
        .map(|name| arca_core::Entry {
            name: name.to_string(),
            raw_name: name.as_bytes().to_vec(),
            size: 1,
            compressed_size: 1,
            method: arca_core::Method::Store,
            crc32: None,
            is_dir: false,
            mtime: None,
            created: None,
            accessed: None,
            attributes: 0,
            offset: 0,
            utf8: true,
            encrypted: false,
            zipcrypto: false,
            aes_strength: None,
        })
        .collect();
    c.state.active_pane_mut().checked = vec![true, false, false, false];
    c.state.active_pane_mut().directory = "dir/".into();
    shell.controller = c;
    let rows = shell.controller.visible_rows();
    let base = shell.marquee_base(None, true);
    assert_eq!(base.len(), rows.len());
    for (row, picked) in rows.iter().zip(&base) {
        assert_eq!(*picked, row.path == "dir/a.txt", "{}", row.path);
    }
    assert!(shell.marquee_base(None, false).iter().all(|picked| !picked));
}

fn frame_of(width: f32, height: f32) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        )),
        ..Default::default()
    }
}

const LONG_NAME: &str =
    "game-Halo__Combat_Evolved_(build_201)_[Linux,_i386,_Xbox_US_Rev_2_Assets].tar.xz";

#[test]
fn long_text_stops_where_the_buttons_beside_it_start() {
    let ctx = egui::Context::default();
    let mut seen = None;
    for _ in 0..3 {
        ctx.run_ui(frame_of(380.0, 200.0), |ui| {
            let (text, buttons) = super::widgets::sides(
                ui,
                |ui| ui.label(format!("Extracting · {LONG_NAME}")),
                |ui| (ui.button("Stop"), ui.button("Pause")),
            );
            seen = Some((text.rect, buttons.0.rect, buttons.1.rect, ui.max_rect()));
        })
        .textures_delta
        .clear();
    }
    let (text, stop, pause, area) = seen.unwrap();
    assert!(text.width() > 40.0, "{text:?}");
    assert!(text.right() <= pause.left(), "{text:?} runs into {pause:?}");
    assert!(pause.right() <= stop.left());
    assert!(stop.right() <= area.right() + 0.5);
}

#[test]
fn short_text_beside_buttons_is_never_cut() {
    let ctx = egui::Context::default();
    let mut seen = None;
    for _ in 0..3 {
        ctx.run_ui(frame_of(380.0, 200.0), |ui| {
            let natural = ui
                .painter()
                .layout_no_wrap(
                    "notes.zip".into(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    egui::Color32::WHITE,
                )
                .size()
                .x;
            let (text, _) =
                super::widgets::sides(ui, |ui| ui.label("notes.zip"), |ui| ui.button("Stop"));
            seen = Some((text.rect.width(), natural));
        })
        .textures_delta
        .clear();
    }
    let (shown, natural) = seen.unwrap();
    assert!((shown - natural).abs() < 0.5, "{shown} against {natural}");
}

#[test]
fn a_long_line_in_a_resizable_panel_does_not_widen_it() {
    let ctx = egui::Context::default();
    let mut width = 0.0;
    for _ in 0..5 {
        ctx.run_ui(frame_of(1200.0, 700.0), |ui| {
            let shown = egui::Panel::right("panel")
                .default_size(300.0)
                .size_range(280.0..=800.0)
                .resizable(true)
                .show(ui, |ui| {
                    super::widgets::contained(ui, |ui| {
                        ui.horizontal(|ui| ui.label(LONG_NAME.repeat(4)));
                    })
                });
            width = shown.response.rect.width();
        })
        .textures_delta
        .clear();
    }
    assert!((width - 300.0).abs() < 1.0, "the panel grew to {width}");
}

#[test]
fn f2_renames_the_selection_and_not_just_the_cursor() {
    let row = |path: &str| {
        let mut row = crate::up_row("x/");
        row.up = false;
        row.path = path.to_string();
        row.label = path.to_string();
        row
    };
    let rows = vec![crate::up_row("x/"), row("a"), row("b"), row("c")];
    let none = |_: &crate::Row| false;
    assert!(rename_target(&rows, Some(2), none).is_none());

    let only_c = |r: &crate::Row| r.path == "c";
    assert_eq!(rename_target(&rows, Some(1), only_c).unwrap().path, "c");
    assert_eq!(rename_target(&rows, None, only_c).unwrap().path, "c");

    let b_and_c = |r: &crate::Row| r.path == "b" || r.path == "c";
    assert_eq!(rename_target(&rows, Some(2), b_and_c).unwrap().path, "b");
    assert!(rename_target(&rows, Some(1), b_and_c).is_none());

    let everything = |_: &crate::Row| true;
    assert!(rename_target(&rows, Some(0), everything).is_none());
}

#[test]
fn tabs_are_moved_through_the_way_a_browser_and_the_explorer_do() {
    let cases = [
        (true, false, "tab", Shortcut::CycleTab(true)),
        (true, true, "tab", Shortcut::CycleTab(false)),
        (true, false, "pagedown", Shortcut::CycleTab(true)),
        (true, false, "pageup", Shortcut::CycleTab(false)),
        (true, false, "1", Shortcut::GoToTab(0)),
        (true, false, "8", Shortcut::GoToTab(7)),
        (true, false, "9", Shortcut::GoToTab(usize::MAX)),
    ];
    for (ctrl, shift, key, action) in cases {
        assert_eq!(
            shortcut_for(ctrl, shift, false, key, false),
            Some(action),
            "{key}"
        );
        assert_eq!(
            shortcut_for(ctrl, shift, false, key, true),
            Some(action),
            "{key} while typing"
        );
    }
    assert_eq!(shortcut_for(false, false, false, "1", false), None);
    assert_eq!(shortcut_for(true, false, false, "0", false), None);
}

#[test]
fn tabs_share_the_strip_and_scroll_once_they_would_get_too_narrow() {
    use super::tabs::{tab_slot, tab_width};
    assert_eq!(tab_width(1000.0, 2), 220.0);
    assert_eq!(tab_width(600.0, 4), 148.5);
    for count in 1..=5 {
        let width = tab_width(600.0, count);
        assert!(
            width * count as f32 + 2.0 * (count - 1) as f32 <= 600.0,
            "{count}"
        );
    }
    assert_eq!(tab_width(600.0, 20), 110.0);
    assert_eq!(tab_slot(5.0, 0.0, 100.0, 3), 0);
    assert_eq!(tab_slot(150.0, 0.0, 100.0, 3), 1);
    assert_eq!(tab_slot(900.0, 0.0, 100.0, 3), 2);
    assert_eq!(tab_slot(-40.0, 0.0, 100.0, 3), 0);
}

#[test]
fn a_carried_tab_opens_a_gap_where_it_will_land_and_the_rest_close_up() {
    use super::tabs::tab_order;
    assert_eq!(tab_order(4, 0, 0), vec![0, 1, 2, 3]);
    assert_eq!(tab_order(4, 0, 2), vec![1, 2, 0, 3]);
    assert_eq!(tab_order(4, 3, 0), vec![3, 0, 1, 2]);
    assert_eq!(tab_order(4, 1, 9), vec![0, 2, 3, 1]);
    assert_eq!(tab_order(1, 0, 0), vec![0]);
    assert_eq!(tab_order(2, 5, 0), vec![0, 1]);
}

#[test]
fn a_name_painted_into_a_cell_ends_in_an_ellipsis_and_never_past_it() {
    let ctx = egui::Context::default();
    let mut seen = None;
    ctx.run_ui(frame_of(800.0, 200.0), |ui| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let cut =
            super::widgets::one_line(ui, LONG_NAME, font.clone(), egui::Color32::WHITE, 160.0);
        let whole = super::widgets::one_line(ui, "notes.zip", font, egui::Color32::WHITE, 160.0);
        seen = Some((
            cut.elided,
            cut.size().x,
            cut.rows
                .iter()
                .flat_map(|row| row.glyphs.iter())
                .map(|glyph| glyph.chr)
                .collect::<String>(),
            whole.elided,
            whole.text().to_string(),
        ));
    })
    .textures_delta
    .clear();
    let (elided, width, text, short_elided, short) = seen.unwrap();
    assert!(elided && width <= 160.0, "{width}");
    assert!(text.ends_with('…'), "{text}");
    assert!(!short_elided);
    assert_eq!(short, "notes.zip");
}

#[test]
fn a_menu_taller_than_the_window_scrolls_inside_it() {
    let ctx = egui::Context::default();
    let mut shown = None;
    for _ in 0..3 {
        ctx.run_ui(frame_of(500.0, 300.0), |ui| {
            let area = egui::Area::new(egui::Id::new("menu"))
                .fixed_pos(egui::pos2(10.0, 10.0))
                .constrain(true)
                .show(ui.ctx(), |ui| {
                    super::widgets::fitted(ui, |ui| {
                        for n in 0..60 {
                            let _ = ui.button(format!("entry {n}"));
                        }
                    })
                });
            shown = Some(area.response.rect);
        })
        .textures_delta
        .clear();
    }
    let rect = shown.unwrap();
    assert!(rect.height() > 96.0, "{rect:?}");
    assert!(
        rect.bottom() <= 300.0 && rect.top() >= 0.0,
        "{rect:?} leaves the window"
    );
}

#[test]
fn a_menu_that_fits_the_window_is_shown_whole_and_moved_inside_it() {
    let ctx = egui::Context::default();
    let mut shown = None;
    let mut entries = 0.0;
    for _ in 0..4 {
        ctx.run_ui(frame_of(1000.0, 900.0), |ui| {
            let area = egui::Area::new(egui::Id::new("menu"))
                .fixed_pos(egui::pos2(10.0, 850.0))
                .constrain(true)
                .show(ui.ctx(), |ui| {
                    super::widgets::fitted(ui, |ui| {
                        let top = ui.cursor().top();
                        for n in 0..30 {
                            let _ = ui.button(format!("entry {n}"));
                        }
                        entries = ui.cursor().top() - top;
                    })
                });
            shown = Some(area.response.rect);
        })
        .textures_delta
        .clear();
    }
    let rect = shown.unwrap();
    assert!(entries > 450.0, "{entries}");
    // Less the gap the layout leaves after the last entry.
    assert!(rect.height() + 4.0 >= entries, "{rect:?} cuts {entries}");
    assert!(rect.bottom() <= 900.0 && rect.top() >= 0.0, "{rect:?}");
}

fn chord(spec: &str) -> super::keymap::Chord {
    super::keymap::Chord::parse(spec).unwrap()
}

fn command_index(shortcut: Shortcut) -> usize {
    super::keymap::COMMANDS
        .iter()
        .position(|command| command.shortcut == shortcut)
        .unwrap()
}

#[test]
fn the_keys_arca_comes_with_are_each_given_once_and_can_all_be_given() {
    let map = super::keymap::Keymap::default();
    let mut seen = std::collections::HashSet::new();
    for (index, command) in super::keymap::COMMANDS.iter().enumerate() {
        assert_eq!(
            map.chords(index).len(),
            command.defaults.len(),
            "{}",
            command.id
        );
        for held in map.chords(index) {
            assert!(seen.insert(*held), "{} twice", held.spec());
            assert_eq!(super::keymap::refusal(*held), None, "{}", held.spec());
            assert_eq!(super::keymap::Chord::parse(&held.spec()), Some(*held));
        }
    }
    let ids: std::collections::HashSet<_> = super::keymap::COMMANDS
        .iter()
        .map(|command| command.id)
        .collect();
    assert_eq!(ids.len(), super::keymap::COMMANDS.len());
}

#[test]
fn a_command_given_new_keys_answers_to_them_and_not_the_old_ones() {
    let mut map = super::keymap::Keymap::default();
    let open = command_index(Shortcut::Open);
    assert_eq!(map.bind(open, chord("ctrl-shift-o")), None);
    assert_eq!(
        map.command_for(chord("ctrl-shift-o"), false),
        Some(Shortcut::Open)
    );
    assert_eq!(map.command_for(chord("ctrl-o"), false), None);
    assert!(!map.is_default(open));
    map.reset(open);
    assert!(map.is_default(open));
    assert_eq!(
        map.command_for(chord("ctrl-o"), false),
        Some(Shortcut::Open)
    );
}

#[test]
fn keys_taken_from_another_command_leave_it_and_say_which_it_was() {
    let mut map = super::keymap::Keymap::default();
    let open = command_index(Shortcut::Open);
    let compress = command_index(Shortcut::Compress);
    assert_eq!(map.bind(open, chord("ctrl-n")), Some(compress));
    assert!(map.chords(compress).is_empty());
    assert_eq!(
        map.command_for(chord("ctrl-n"), false),
        Some(Shortcut::Open)
    );
    // Putting a command's own keys back takes them from whoever had them.
    map.reset(compress);
    assert_eq!(
        map.command_for(chord("ctrl-n"), false),
        Some(Shortcut::Compress)
    );
    assert!(map.chords(open).is_empty());
}

#[test]
fn keys_kept_for_typing_moving_and_the_system_cannot_be_given() {
    use super::keymap::{refusal, Refusal};
    for spec in ["ctrl-alt-o", "ctrl-alt-e", "ctrl-shift-alt-q"] {
        assert_eq!(refusal(chord(spec)), Some(Refusal::AltGr), "{spec}");
    }
    for spec in [
        "a",
        "shift-a",
        "enter",
        "space",
        "escape",
        "delete",
        "shift-delete",
        "up",
        "tab",
        "ctrl-c",
        "ctrl-x",
        "ctrl-v",
        "ctrl-a",
        "ctrl-1",
        "ctrl-9",
        "ctrl-plus",
        "ctrl-minus",
        "ctrl-0",
        "alt-f4",
        "alt-space",
        "alt-tab",
    ] {
        assert_eq!(refusal(chord(spec)), Some(Refusal::Reserved), "{spec}");
    }
    for spec in [
        "f6",
        "shift-f6",
        "ctrl-shift-o",
        "alt-q",
        "ctrl-j",
        "ctrl-shift-c",
    ] {
        assert_eq!(refusal(chord(spec)), None, "{spec}");
    }
}

#[test]
fn a_key_without_ctrl_or_alt_given_to_a_command_stays_quiet_in_a_text_box() {
    let mut map = super::keymap::Keymap::default();
    let refresh = command_index(Shortcut::Refresh);
    map.bind(refresh, chord("f6"));
    assert_eq!(map.command_for(chord("f6"), false), Some(Shortcut::Refresh));
    assert_eq!(map.command_for(chord("f6"), true), None);
    map.bind(refresh, chord("alt-q"));
    assert_eq!(
        map.command_for(chord("alt-q"), true),
        Some(Shortcut::Refresh)
    );
    map.bind(refresh, chord("ctrl-shift-z"));
    assert_eq!(map.command_for(chord("ctrl-shift-z"), true), None);
}

#[test]
fn changed_keys_survive_gui_conf_and_only_the_changes_are_written() {
    let mut map = super::keymap::Keymap::default();
    map.bind(command_index(Shortcut::Open), chord("f6"));
    map.clear(command_index(Shortcut::Test));
    map.bind(command_index(Shortcut::ToggleFolders), chord("ctrl-b"));
    let settings = crate::settings::Settings {
        keys: map.overrides(),
        ..Default::default()
    };
    let text = settings.text();
    assert!(text.contains("key.open = f6\n"), "{text}");
    assert!(text.contains("key.test = none\n"), "{text}");
    assert!(text.contains("key.folders = ctrl-b\n"), "{text}");
    assert!(!text.contains("key.compress"), "{text}");
    let back = crate::settings::Settings::parse(&text);
    assert_eq!(super::keymap::Keymap::from_overrides(&back.keys), map);
    assert!(super::keymap::Keymap::default().overrides().is_empty());
}

#[test]
fn a_gui_conf_written_by_hand_cannot_break_the_keys() {
    let back = crate::settings::Settings::parse(
        "key.no_such_command = ctrl-q\nkey.open = ctrl-alt-o\nkey.compress = ctrl-nonsense\nkey.view = f6, alt-q\nkey.refresh = ctrl-o\n",
    );
    let map = super::keymap::Keymap::from_overrides(&back.keys);
    assert_eq!(
        map.command_for(chord("ctrl-n"), false),
        Some(Shortcut::Compress)
    );
    assert_eq!(map.command_for(chord("f6"), false), Some(Shortcut::View));
    assert_eq!(map.command_for(chord("alt-q"), false), Some(Shortcut::View));
    assert_eq!(map.command_for(chord("f3"), false), None);
    // A key given in gui.conf wins over the command that had it out of the box.
    assert_eq!(
        map.command_for(chord("ctrl-o"), false),
        Some(Shortcut::Refresh)
    );
    assert!(map.chords(command_index(Shortcut::Open)).is_empty());
}

#[test]
fn menus_and_the_table_of_keys_show_the_keys_a_command_has_now() {
    let s = crate::i18n::strings(super::Lang::En);
    let mut map = super::keymap::Keymap::default();
    assert_eq!(map.label_for("ctrl-o", s), "Ctrl+O");
    assert_eq!(map.label_for("ctrl-v", s), "Ctrl+V");
    map.bind(command_index(Shortcut::Open), chord("f6"));
    assert_eq!(map.label_for("ctrl-o", s), "F6");
    let [commands, fixed] = super::dialogs::shortcut_rows(&map, s);
    assert!(commands.contains(&(vec!["F6".to_string()], s.open)));
    assert!(fixed
        .iter()
        .any(|(keys, what)| keys == &["Ctrl+C"] && *what == s.copy_word));
    map.clear(command_index(Shortcut::Open));
    assert_eq!(map.label_for("ctrl-o", s), "");
    let [commands, _] = super::dialogs::shortcut_rows(&map, s);
    assert!(commands.iter().all(|(_, what)| *what != s.open));
    assert_eq!(
        super::keymap::Keymap::default().label_for("ctrl-comma", s),
        "Ctrl+,"
    );
}

#[test]
fn a_tab_flung_in_one_move_lands_where_it_was_carried() {
    let ctx = egui::Context::default();
    let mut shell = Shell::new(&ctx, crate::Startup::Browse(None));
    shell.controller = crate::controller::AppController::new(crate::settings::Settings::default());
    assert!(shell.controller.new_tab(None));
    assert!(shell.controller.new_tab(None));
    let before: Vec<u64> = shell.controller.tab_labels().iter().map(|t| t.id).collect();
    assert_eq!(before.len(), 3);
    let width = super::tabs::tab_width(800.0 - 36.0, 3);
    let pressed = egui::pos2(2.0 * (width + 2.0) + width / 2.0, 10.0);
    let carried = egui::pos2(width / 2.0 + 2.0, 10.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let frames = [
        vec![],
        vec![egui::Event::PointerMoved(pressed), button(pressed, true)],
        vec![egui::Event::PointerMoved(carried)],
        vec![button(carried, false)],
        vec![],
    ];
    for events in frames {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| shell.tab_strip(ui));
        })
        .textures_delta
        .clear();
    }
    let after: Vec<u64> = shell.controller.tab_labels().iter().map(|t| t.id).collect();
    assert_eq!(after, vec![before[2], before[0], before[1]]);
}

#[test]
fn closing_a_tab_in_the_middle_of_a_drag_leaves_the_others_in_order() {
    for closed in [2usize, 1] {
        let ctx = egui::Context::default();
        let mut shell = Shell::new(&ctx, crate::Startup::Browse(None));
        shell.controller =
            crate::controller::AppController::new(crate::settings::Settings::default());
        assert!(shell.controller.new_tab(None));
        assert!(shell.controller.new_tab(None));
        let before: Vec<u64> = shell.controller.tab_labels().iter().map(|t| t.id).collect();
        let width = super::tabs::tab_width(800.0 - 36.0, 3);
        let pressed = egui::pos2(2.0 * (width + 2.0) + width / 2.0, 10.0);
        let carried = egui::pos2(width / 2.0 + 2.0, 10.0);
        let further = egui::pos2(width / 2.0 + 1.0, 10.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let frames = [
            vec![],
            vec![egui::Event::PointerMoved(pressed), button(pressed, true)],
            vec![egui::Event::PointerMoved(carried)],
            vec![egui::Event::PointerMoved(further)],
            vec![button(further, false)],
            vec![],
        ];
        for (step, events) in frames.into_iter().enumerate() {
            if step == 3 {
                shell.close_tab(closed);
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 400.0),
                )),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| shell.tab_strip(ui));
            })
            .textures_delta
            .clear();
        }
        let after: Vec<u64> = shell.controller.tab_labels().iter().map(|t| t.id).collect();
        let expected = if closed == 2 {
            vec![before[0], before[1]]
        } else {
            vec![before[2], before[0]]
        };
        assert_eq!(after, expected, "closed tab {closed}");
        assert!(shell.controller.active_tab() < after.len());
    }
}

#[test]
fn closing_the_middle_tab_never_slides_the_next_one_under_the_new_tab_button() {
    for window in [800.0, 420.0] {
        let ctx = egui::Context::default();
        let mut shell = Shell::new(&ctx, crate::Startup::Browse(None));
        shell.controller =
            crate::controller::AppController::new(crate::settings::Settings::default());
        assert!(shell.controller.new_tab(None));
        assert!(shell.controller.new_tab(None));
        let last = shell.controller.tab_labels()[2].id;
        let frame = |shell: &mut Shell, step: u32| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(window, 400.0),
                )),
                time: Some(f64::from(step) / 60.0),
                ..Default::default()
            };
            let mut row = egui::Rect::NOTHING;
            ctx.run_ui(input, |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        row = ui.horizontal(|ui| shell.tab_strip(ui)).response.rect;
                    });
            })
            .textures_delta
            .clear();
            let tab = ctx
                .read_response(egui::Id::new(("arca-tab", last)))
                .expect("the last tab is drawn")
                .rect;
            (row, tab)
        };
        let mut settled = (egui::Rect::NOTHING, egui::Rect::NOTHING);
        for step in 0..30 {
            settled = frame(&mut shell, step);
        }
        let button = settled.0.right() - settled.1.right();
        assert!(
            button > 10.0,
            "{window}: room for the + button, got {button}"
        );
        shell.close_tab(1);
        let mut previous_width = settled.1.width();
        for step in 30..70 {
            let (row, tab) = frame(&mut shell, step);
            assert!(
                tab.right() <= row.right() - button + 0.5,
                "{window}, frame {step}: tab ends at {} but + starts at {}",
                tab.right(),
                row.right() - button
            );
            assert!(
                (tab.width() - previous_width).abs() < 0.5 * previous_width,
                "{window}, frame {step}: width jumped from {previous_width} to {}",
                tab.width()
            );
            previous_width = tab.width();
        }
    }
}

#[test]
fn a_row_coming_back_into_view_shows_its_state_without_a_fade() {
    use super::browser::fade_time;
    assert_eq!(fade_time(Some(9), 10, 0.1), 0.1);
    assert_eq!(fade_time(Some(10), 10, 0.1), 0.1);
    assert_eq!(fade_time(Some(4), 10, 0.1), 0.0);
    assert_eq!(fade_time(None, 10, 0.1), 0.0);
}

#[test]
fn the_edge_strips_scroll_faster_the_deeper_the_pointer_goes() {
    use super::browser::edge_speed;
    assert_eq!(edge_speed(150.0, 0.0, 300.0), 0.0);
    assert!(edge_speed(10.0, 0.0, 300.0) < 0.0);
    assert!(edge_speed(290.0, 0.0, 300.0) > 0.0);
    assert!(edge_speed(299.0, 0.0, 300.0) > edge_speed(290.0, 0.0, 300.0));
    assert!(edge_speed(5000.0, 0.0, 300.0) <= 2400.0);
    assert_eq!(edge_speed(20.0, 0.0, 30.0), 0.0);
}

fn long_archive_shell(ctx: &egui::Context) -> Shell {
    let mut shell = Shell::new(ctx, crate::Startup::Browse(None));
    let mut c = crate::controller::AppController::new(crate::settings::Settings::default());
    c.state.archive = Some(std::path::PathBuf::from("long.zip"));
    c.state.entries = (0..80)
        .map(|n| {
            let name = format!("file{n:02}.txt");
            arca_core::Entry {
                raw_name: name.as_bytes().to_vec(),
                name,
                size: 1,
                compressed_size: 1,
                method: arca_core::Method::Store,
                crc32: None,
                is_dir: false,
                mtime: None,
                created: None,
                accessed: None,
                attributes: 0,
                offset: 0,
                utf8: true,
                encrypted: false,
                zipcrypto: false,
                aes_strength: None,
            }
        })
        .collect();
    c.state.active_pane_mut().checked = vec![false; 80];
    shell.controller = c;
    shell
}

fn picked(shell: &Shell) -> usize {
    shell
        .controller
        .visible_rows()
        .iter()
        .filter(|row| shell.controller.is_checked(row))
        .count()
}

fn sweep(shell: &mut Shell, ctx: &egui::Context, held: egui::Pos2, extra: &[egui::Event]) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let start = egui::pos2(6.0, 200.0);
    let mut frames = vec![
        vec![],
        vec![egui::Event::PointerMoved(start), button(start, true)],
        vec![egui::Event::PointerMoved(egui::pos2(60.0, 204.0))],
        vec![egui::Event::PointerMoved(held)],
    ];
    for _ in 0..40 {
        frames.push(extra.to_vec());
    }
    frames.push(vec![button(held, false)]);
    for (step, events) in frames.into_iter().enumerate() {
        let mut input = frame_of(800.0, 300.0);
        input.events = events;
        input.time = Some(step as f64 / 60.0);
        ctx.run_ui(input, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| shell.browser(ui));
        })
        .textures_delta
        .clear();
    }
}

#[test]
fn the_wheel_scrolls_the_list_under_a_band_and_the_band_follows() {
    let ctx = egui::Context::default();
    let mut shell = long_archive_shell(&ctx);
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -40.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    };
    sweep(&mut shell, &ctx, egui::pos2(120.0, 210.0), &[wheel]);
    assert!(
        picked(&shell) > 20,
        "the band only picked {} rows",
        picked(&shell)
    );
    assert!(shell.marquee.is_none());
}

#[test]
fn a_band_held_at_the_bottom_edge_scrolls_on_by_itself() {
    let ctx = egui::Context::default();
    let mut shell = long_archive_shell(&ctx);
    sweep(&mut shell, &ctx, egui::pos2(120.0, 296.0), &[]);
    assert!(
        picked(&shell) > 15,
        "the band only picked {} rows",
        picked(&shell)
    );
}

#[test]
fn a_band_left_in_the_middle_does_not_scroll() {
    let ctx = egui::Context::default();
    let mut shell = long_archive_shell(&ctx);
    sweep(&mut shell, &ctx, egui::pos2(120.0, 210.0), &[]);
    assert!(picked(&shell) <= 2, "picked {}", picked(&shell));
}

#[test]
fn system_icons_arrive_without_blocking_and_stay_off_when_unwanted() {
    let ctx = egui::Context::default();
    super::icons::publish(&ctx, false);
    assert!(super::icons::system_icon(&ctx, "a.txt", false, 16.0).is_none());
    super::icons::publish(&ctx, true);
    assert!(
        super::icons::system_icon(&ctx, "a.txt", false, 16.0).is_none(),
        "the first ask only queues the lookup"
    );
    if !cfg!(windows) {
        return;
    }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let texture = loop {
        super::icons::publish(&ctx, true);
        if let Some(found) = super::icons::system_icon(&ctx, "a.txt", false, 16.0) {
            break found;
        }
        assert!(std::time::Instant::now() < end, "the icon never arrived");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(texture.size()[0] >= 16);
    super::icons::publish(&ctx, false);
    assert!(super::icons::system_icon(&ctx, "a.txt", false, 16.0).is_none());
}

#[test]
fn quick_double_clicks_in_a_row_each_open_something() {
    let ctx = egui::Context::default();
    let spot = egui::pos2(50.0, 20.0);
    let run = |time: f64, events: Vec<egui::Event>| {
        let mut opened = false;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 100.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 40.0));
            let response = ui.allocate_rect(rect, egui::Sense::click());
            opened = super::browser::paired_click(ui.ctx(), &response);
        })
        .textures_delta
        .clear();
        opened
    };
    let press = |pressed| egui::Event::PointerButton {
        pos: spot,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    run(0.0, vec![egui::Event::PointerMoved(spot)]);
    let mut opened = Vec::new();
    let mut time = 1.0;
    for _ in 0..4 {
        run(time, vec![press(true)]);
        opened.push(run(time + 0.02, vec![press(false)]));
        time += 0.12;
    }
    assert_eq!(opened, [false, true, false, true]);
    run(time + 1.0, vec![press(true)]);
    assert!(!run(time + 1.02, vec![press(false)]));
    run(time + 2.0, vec![press(true)]);
    assert!(!run(time + 2.02, vec![press(false)]), "too slow to pair");
}
