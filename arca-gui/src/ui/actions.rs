use super::{COMPACT_SIZE, NORMAL_SIZE};
use crate::*;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowAction {
    NewFolderWith,
    Open,
    OpenInPane,
    OpenInNewTab,
    OpenWith,
    ExtractSelection,
    ExtractHere,
    TestSelection,
    Checksums,
    View,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Rename,
    MoveTo,
    CopyTo,
    Compress,
    CopyPath,
    CopyNames,
    SelectAll,
    NewFolder,
    Pin,
    Properties,
    Trash,
    Delete,
    ExtractAll,
    TestArchive,
    Compare,
    CompareFolder,
    Comment,
    Repair,
}

impl RowAction {
    pub(crate) const ALL: [RowAction; 32] = [
        RowAction::NewFolderWith,
        RowAction::Open,
        RowAction::OpenInPane,
        RowAction::OpenInNewTab,
        RowAction::OpenWith,
        RowAction::ExtractSelection,
        RowAction::ExtractHere,
        RowAction::TestSelection,
        RowAction::Checksums,
        RowAction::View,
        RowAction::Cut,
        RowAction::Copy,
        RowAction::Paste,
        RowAction::Duplicate,
        RowAction::Rename,
        RowAction::MoveTo,
        RowAction::CopyTo,
        RowAction::Compress,
        RowAction::CopyPath,
        RowAction::CopyNames,
        RowAction::SelectAll,
        RowAction::NewFolder,
        RowAction::Pin,
        RowAction::Properties,
        RowAction::Trash,
        RowAction::Delete,
        RowAction::ExtractAll,
        RowAction::TestArchive,
        RowAction::Compare,
        RowAction::CompareFolder,
        RowAction::Comment,
        RowAction::Repair,
    ];

    /// What the menu offers where there is no row under the pointer: the
    /// space under the last one is the folder itself, not an entry.
    /// The menu over the empty part of the list also carries what the
    /// toolbar used to: compressing, extracting and testing the whole thing.
    pub(crate) const EMPTY_SPACE: [RowAction; 8] = [
        RowAction::NewFolder,
        RowAction::Paste,
        RowAction::SelectAll,
        RowAction::Pin,
        RowAction::Compress,
        RowAction::Properties,
        RowAction::ExtractAll,
        RowAction::TestArchive,
    ];

    /// Whether the entry is about the place being pointed at rather than the
    /// thing sitting in it. The tree runs the first kind inside the folder and
    /// the second from the folder above it, with that folder picked alone.
    pub(crate) fn about_the_place(self) -> bool {
        matches!(
            self,
            RowAction::Open
                | RowAction::Paste
                | RowAction::SelectAll
                | RowAction::NewFolder
                | RowAction::ExtractAll
                | RowAction::TestArchive
        )
    }

    pub(crate) fn destination(self, row: Option<&Row>, directory: &str) -> Option<String> {
        matches!(self, Self::Paste | Self::NewFolder).then(|| {
            row.filter(|row| row.is_dir)
                .map_or(directory, |row| row.path.as_str())
                .to_string()
        })
    }

    /// Pasting into, or making a folder inside, the folder under the pointer
    /// says so by that folder's name; inside the folder being shown it says
    /// nothing, because that is what the entry always means.
    pub(crate) fn destination_label(
        self,
        label: &str,
        row: Option<&Row>,
        directory: &str,
        s: &'static Strings,
    ) -> String {
        match self.destination(row, directory) {
            Some(path) if path != directory => {
                let leaf = path
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or(&path);
                format!("{label} {}", fill(s.in_named, &[("name", leaf)]))
            }
            _ => label.to_string(),
        }
    }

    /// What it is called, and the keys that do the same thing as a
    /// `keystroke` spec. A menu that does not name the shortcut is a menu
    /// nobody graduates from.
    pub(crate) fn label(self, s: &'static Strings) -> (&'static str, &'static str) {
        match self {
            RowAction::Open => (s.open_word, "enter"),
            RowAction::OpenWith => (s.open_with, ""),
            RowAction::NewFolderWith => (s.new_folder_with, ""),
            RowAction::Duplicate => (s.duplicate_word, "ctrl-d"),
            RowAction::MoveTo => (s.move_to, ""),
            RowAction::CopyTo => (s.copy_to, ""),
            RowAction::Properties => (s.properties_word, "alt-enter"),
            RowAction::Trash => (s.trash_word, "delete"),
            RowAction::OpenInPane => (s.open_in_pane, ""),
            RowAction::OpenInNewTab => (s.open_in_new_tab, ""),
            RowAction::ExtractSelection => (s.extract_selected, ""),
            RowAction::ExtractHere => (s.extract_here, "alt-w"),
            RowAction::TestSelection => (s.test_selection, ""),
            RowAction::Checksums => (s.checksums_word, ""),
            RowAction::View => (s.view_word, "f3"),
            RowAction::Rename => (s.rename_word, "f2"),
            RowAction::Delete => (s.delete_word, "delete"),
            RowAction::Copy => (s.copy_word, "ctrl-c"),
            RowAction::Cut => (s.cut_word, "ctrl-x"),
            RowAction::Paste => (s.paste_word, "ctrl-v"),
            RowAction::CopyNames => (s.copy_names, "ctrl-shift-c"),
            RowAction::SelectAll => (s.select_all, "ctrl-a"),
            RowAction::NewFolder => (s.new_folder, "ctrl-shift-n"),
            RowAction::Compress => (s.compress_selection, "ctrl-n"),
            RowAction::CopyPath => (s.copy_path, ""),
            RowAction::Pin => (s.pin_word, ""),
            RowAction::ExtractAll => (s.extract_all, "ctrl-e"),
            RowAction::TestArchive => (s.test_word, "alt-t"),
            RowAction::Compare => (s.compare_with, ""),
            RowAction::CompareFolder => (s.compare_with_folder, ""),
            RowAction::Comment => (s.comment_action, ""),
            RowAction::Repair => (s.repair_action, ""),
        }
    }

    /// The Phosphor glyph drawn in front of the menu entry.
    pub(crate) fn glyph(self) -> &'static str {
        use egui_phosphor::regular as icon;
        match self {
            RowAction::Open => icon::ARROW_SQUARE_OUT,
            RowAction::OpenWith => icon::APP_WINDOW,
            RowAction::NewFolderWith => icon::FOLDER_SIMPLE_PLUS,
            RowAction::Duplicate => icon::COPY_SIMPLE,
            RowAction::MoveTo => icon::ARROW_ELBOW_RIGHT,
            RowAction::CopyTo => icon::FOLDER_NOTCH_PLUS,
            RowAction::Properties => icon::INFO,
            RowAction::Trash => icon::TRASH_SIMPLE,
            RowAction::OpenInPane => icon::COLUMNS_PLUS_RIGHT,
            RowAction::OpenInNewTab => icon::TABS,
            RowAction::ExtractSelection | RowAction::ExtractAll => icon::EXPORT,
            RowAction::ExtractHere => icon::DOWNLOAD_SIMPLE,
            RowAction::TestSelection | RowAction::TestArchive => icon::CHECK_CIRCLE,
            RowAction::Checksums => icon::HASH,
            RowAction::View => icon::EYE,
            RowAction::Rename => icon::PENCIL_SIMPLE,
            RowAction::Delete => icon::FILE_X,
            RowAction::Copy => icon::COPY,
            RowAction::Cut => icon::SCISSORS,
            RowAction::Paste => icon::CLIPBOARD,
            RowAction::CopyNames => icon::CLIPBOARD_TEXT,
            RowAction::SelectAll => icon::SELECTION_ALL,
            RowAction::NewFolder => icon::FOLDER_PLUS,
            RowAction::Compress => icon::PACKAGE,
            RowAction::CopyPath => icon::LINK,
            RowAction::Pin => icon::PUSH_PIN,
            RowAction::Compare => icon::GIT_DIFF,
            RowAction::CompareFolder => icon::FOLDERS,
            RowAction::Comment => icon::CHAT_TEXT,
            RowAction::Repair => icon::WRENCH,
        }
    }

    /// Whether a rule goes above this one. Looking at an entry, changing it,
    /// moving it through the clipboard and working on the selection are four
    /// different things, and twelve entries in one run is a wall.
    pub(crate) fn starts_group(self) -> bool {
        matches!(
            self,
            RowAction::Open
                | RowAction::Cut
                | RowAction::MoveTo
                | RowAction::Compress
                | RowAction::CopyPath
                | RowAction::Properties
                | RowAction::Trash
                | RowAction::NewFolder
                | RowAction::ExtractAll
                | RowAction::Compare
        )
    }

    /// Copy, cut and paste are left out rather than greyed out where the shell
    /// has nowhere to put them: a menu entry that can never do anything is
    /// worse than no entry.
    pub(crate) fn writable_only(self) -> bool {
        matches!(
            self,
            Self::Rename
                | Self::Delete
                | Self::Cut
                | Self::Paste
                | Self::NewFolder
                | Self::NewFolderWith
                | Self::Duplicate
                | Self::MoveTo
                | Self::Trash
                | Self::Comment
        )
    }

    /// On the disk the shell keeps its own list of what was cut or copied,
    /// so the three are always there.
    pub(crate) fn offered(self, on_disk: bool) -> bool {
        match self {
            RowAction::Cut => on_disk || clipboard::CUTS,
            RowAction::Copy | RowAction::Paste => on_disk || clipboard::AVAILABLE,
            _ => true,
        }
    }

    /// Whether the entry makes sense where the list is showing: the disk has
    /// nothing to extract or test, and an archive has no path to copy.
    pub(crate) fn shown(self, on_disk: bool) -> bool {
        if on_disk {
            !matches!(
                self,
                Self::ExtractSelection
                    | Self::ExtractHere
                    | Self::TestSelection
                    | Self::ExtractAll
                    | Self::TestArchive
                    | Self::Comment
            ) && (!matches!(self, Self::OpenWith) || cfg!(any(target_os = "linux", windows)))
        } else {
            !matches!(
                self,
                Self::Compress
                    | Self::OpenInNewTab
                    | Self::CopyPath
                    | Self::Pin
                    | Self::OpenWith
                    | Self::NewFolderWith
                    | Self::Duplicate
                    | Self::MoveTo
                    | Self::CopyTo
                    | Self::Properties
                    | Self::Trash
                    | Self::Repair
            )
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsControl {
    LangSystem,
    LangEn,
    LangEs,
    LangUk,
    ThemeSystem,
    ThemeLight,
    ThemeDark,
    Updates,
    Subfolder,
}

impl SettingsControl {
    pub(crate) const ALL: [SettingsControl; 9] = [
        SettingsControl::LangSystem,
        SettingsControl::LangEn,
        SettingsControl::LangEs,
        SettingsControl::LangUk,
        SettingsControl::ThemeSystem,
        SettingsControl::ThemeLight,
        SettingsControl::ThemeDark,
        SettingsControl::Updates,
        SettingsControl::Subfolder,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    General,
    Archives,
    Passwords,
    Appearance,
    Views,
    Keybindings,
    Updates,
    About,
}

/// A pane header button, acted on once the panes are drawn: some of these
/// rebuild the pane list, which must not happen under the loop drawing it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PaneAction {
    Close(usize),
    Reload(usize),
    Up(usize),
    Filter(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalKind {
    Password,
    Conflict,
    Delete,
    Drop,
    Add,
    NewFolder,
    Mask,
    Settings,
    Shortcuts,
    Search,
    Properties,
    Update,
    Checksums,
    Compare,
    Label,
    Format,
    Benchmark,
    Comment,
    Repaired,
}

pub(crate) fn column_text(
    row: &Row,
    column: SortColumn,
    s: &'static Strings,
    root: &str,
) -> String {
    {
        match column {
            SortColumn::Name => row.label.clone(),
            SortColumn::Size => human(row.size),
            SortColumn::Packed => human(row.packed),
            SortColumn::Method => {
                if row.is_dir {
                    format!("{} {}", row.count, s.items_word)
                } else if row.encrypted {
                    let scheme = if row.zipcrypto {
                        "ZipCrypto"
                    } else {
                        "AES-256"
                    };
                    format!("{scheme} {}", row.method)
                } else {
                    row.method.to_string()
                }
            }
            SortColumn::Saved => format!("{:.0}%", saved_of(row) * 100.0),
            SortColumn::Modified => when(row.mtime),
            SortColumn::Created => when(row.created),
            SortColumn::Accessed => when(row.accessed),
            SortColumn::Attributes => attribute_letters(row.attributes),
            SortColumn::Crc => {
                if row.is_dir {
                    "—".to_string()
                } else {
                    row.crc32
                        .map(|crc| format!("{crc:08X}"))
                        .unwrap_or_default()
                }
            }
            SortColumn::Type => arca_icons::cache_key(&row.label, row.is_dir),
            SortColumn::Path => {
                let folder = folder_of(&row.path);
                folder
                    .strip_prefix(root.trim_end_matches('/'))
                    .map(|rest| rest.trim_start_matches('/'))
                    .unwrap_or(folder)
                    .to_string()
            }
        }
    }
}

#[derive(Clone)]
pub(crate) enum DialogKind {
    Open,
    /// What to put in a new archive. Windows has one native dialog for files
    /// and another for folders, so which one this opens has to be said up
    /// front; the picks pile up in the same list either way.
    PickInputs {
        folders: bool,
    },
    /// The folder a new archive goes in.
    PickOutputDir,
    Extract {
        only_checked: bool,
    },
    /// Files or folders to put inside the archive that is already open.
    AddFiles {
        folders: bool,
    },
    /// A copy of the open archive under another name, which is the thing to do
    /// before a change nobody is sure about.
    SaveCopy {
        name: String,
        directory: PathBuf,
    },
    /// Where the picked files on the disk are moved or copied to.
    CarryTo {
        roots: Vec<String>,
        copy: bool,
    },
    Compare {
        first: Option<PathBuf>,
        folder: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OverflowAction {
    Release,
    AddFiles,
    AddFolders,
    NewFolder,
    Undo,
    SaveCopy,
    Comment,
    Repair,
}

/// A selection being drawn by pulling across the list.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shortcut {
    ContextMenu,
    Open,
    Compress,
    ExtractAll,
    ExtractHere,
    Test,
    Refresh,
    Invert,
    ClearSelection,
    CopyNames,
    Shortcuts,
    Undo,
    Rename,
    View,
    Back,
    Forward,
    EditPath,
    Search,
    /// A mask that picks names, or one that drops them.
    PickGroup(bool),
    Properties,
    NewFolder,
    Up,
    CloseTab,
    TogglePreview,
    Duplicate,
    NewTab,
    CycleTab(bool),
    /// Counted from 0; `usize::MAX` is the last one, as Ctrl+9 is in a browser.
    GoToTab(usize),
}

/// Reading a key press, with no state and no side effects, so the table of
/// shortcuts can be checked without a window.
///
/// `typing` only silences the keys that carry no modifier: F5 inside a filter
/// box is a key, but Ctrl+O is never text.
pub(crate) fn shortcut_for(
    secondary: bool,
    shift: bool,
    alt: bool,
    key: &str,
    typing: bool,
) -> Option<Shortcut> {
    // The ones the Explorer has taught everybody (Ctrl+Shift+N, Alt+Enter,
    // Alt+Up, Alt+D, F4, Ctrl+T, Ctrl+W, Ctrl+Tab, Alt+P) mean here what they mean there.
    if secondary && shift {
        return match key {
            "c" => Some(Shortcut::CopyNames),
            "n" => Some(Shortcut::NewFolder),
            "tab" => Some(Shortcut::CycleTab(false)),
            _ => None,
        };
    }
    if secondary {
        return match key {
            "o" => Some(Shortcut::Open),
            "n" => Some(Shortcut::Compress),
            "e" => Some(Shortcut::ExtractAll),
            "t" => Some(Shortcut::NewTab),
            "tab" | "pagedown" => Some(Shortcut::CycleTab(true)),
            "pageup" => Some(Shortcut::CycleTab(false)),
            "9" => Some(Shortcut::GoToTab(usize::MAX)),
            digit @ ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8") => {
                Some(Shortcut::GoToTab(digit.parse::<usize>().ok()? - 1))
            }
            "l" => Some(Shortcut::EditPath),
            "k" => Some(Shortcut::Search),
            "i" => Some(Shortcut::Invert),
            "w" => Some(Shortcut::CloseTab),
            "z" if !typing => Some(Shortcut::Undo),
            "d" if !typing => Some(Shortcut::Duplicate),
            _ => None,
        };
    }
    if alt {
        return match key {
            "w" => Some(Shortcut::ExtractHere),
            "t" => Some(Shortcut::Test),
            "d" => Some(Shortcut::EditPath),
            "p" => Some(Shortcut::TogglePreview),
            "enter" if !typing => Some(Shortcut::Properties),
            "up" | "arrowup" if !typing => Some(Shortcut::Up),
            "left" | "arrowleft" if !typing => Some(Shortcut::Back),
            "right" | "arrowright" if !typing => Some(Shortcut::Forward),
            _ => None,
        };
    }
    if shift && !secondary && !alt && key == "f10" && !typing {
        return Some(Shortcut::ContextMenu);
    }
    if typing {
        return None;
    }
    match key {
        "f1" => Some(Shortcut::Shortcuts),
        "f2" => Some(Shortcut::Rename),
        "f3" => Some(Shortcut::View),
        "f4" => Some(Shortcut::EditPath),
        "f5" => Some(Shortcut::Refresh),
        "escape" => Some(Shortcut::ClearSelection),
        // The keypad plus and minus, where WinRAR has kept picking a group by
        // name since before there were menus to put it in. Its third one, the
        // keypad star for inverting, cannot be told from any other asterisk by
        // a toolkit, so that one stays on Ctrl+I alone.
        "+" | "plus" | "add" => Some(Shortcut::PickGroup(true)),
        "-" | "minus" | "subtract" => Some(Shortcut::PickGroup(false)),
        _ => None,
    }
}

pub(crate) fn background_event_allowed(modal: bool, native_picker: bool) -> bool {
    !modal && !native_picker
}

pub(crate) fn clipboard_action_allowed(
    available: bool,
    idle: bool,
    has_archive: bool,
    selected: usize,
    needs_selection: bool,
) -> bool {
    available && idle && has_archive && (!needs_selection || selected > 0)
}

/// What an empty list says. An archive still being read has no rows yet, and
/// saying the folder is empty then is saying something false.
pub(crate) fn empty_state_aria_label(
    listing: bool,
    error: bool,
    filter: &str,
    s: &'static Strings,
) -> &'static str {
    if listing {
        s.opening
    } else if error {
        s.cannot_open
    } else if filter.trim().is_empty() {
        s.empty_folder
    } else {
        s.no_matches
    }
}

pub(crate) fn apply_startup(controller: &mut AppController, startup: Startup) {
    // A window opened by the Explorer entries exists for that one job and
    // closes when it is done; one opened to browse stays.
    controller.state.one_shot = !matches!(startup, Startup::Browse(_));
    match startup {
        Startup::Browse(Some(path)) => controller.open(path),
        Startup::Browse(None) => controller.start_browsing(),
        Startup::Run(job) => controller.run_job(job),
        Startup::Add(files) => controller.dispatch(AppAction::PrepareCompress(files)),
    }
}

pub(crate) fn shell_size(compact: bool) -> (f32, f32) {
    if compact {
        COMPACT_SIZE
    } else {
        NORMAL_SIZE
    }
}

/// The side buttons of a mouse go back and forward through the folders, as
/// they do in the Explorer and in every browser.
pub(crate) fn side_button(button: eframe::egui::PointerButton) -> Option<Shortcut> {
    match button {
        eframe::egui::PointerButton::Extra1 => Some(Shortcut::Back),
        eframe::egui::PointerButton::Extra2 => Some(Shortcut::Forward),
        _ => None,
    }
}

/// The row F2 renames: the one under the cursor if it is selected, otherwise
/// the only selected row. Renaming acts on the selection, as copying and
/// deleting do; the cursor on its own only says where the keyboard is.
pub(crate) fn rename_target(
    rows: &[Row],
    cursor: Option<usize>,
    checked: impl Fn(&Row) -> bool,
) -> Option<&Row> {
    let under = cursor
        .and_then(|index| rows.get(index))
        .filter(|row| !row.up && checked(row));
    if under.is_some() {
        return under;
    }
    let mut picked = rows.iter().filter(|row| !row.up && checked(row));
    match (picked.next(), picked.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}
