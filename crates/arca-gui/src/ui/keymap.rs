use super::actions::Shortcut;
use crate::i18n::Strings;
use eframe::egui::{self, Key};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A key with the modifiers held for it. Ctrl is the command key, so it is
/// Cmd on a Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Chord {
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) alt: bool,
    pub(crate) key: Key,
}

impl Chord {
    pub(crate) fn new(key: Key, modifiers: egui::Modifiers) -> Chord {
        Chord {
            ctrl: modifiers.command,
            shift: modifiers.shift,
            alt: modifiers.alt,
            key,
        }
    }

    /// Reads `ctrl-shift-n`, the form gui.conf and the tables use.
    pub(crate) fn parse(spec: &str) -> Option<Chord> {
        let spec = spec.trim().to_ascii_lowercase();
        let mut chord = Chord {
            ctrl: false,
            shift: false,
            alt: false,
            key: Key::A,
        };
        let mut rest = spec.as_str();
        loop {
            if let Some(after) = rest.strip_prefix("ctrl-") {
                chord.ctrl = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("shift-") {
                chord.shift = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("alt-") {
                chord.alt = true;
                rest = after;
            } else {
                break;
            }
        }
        chord.key = key_named(rest)?;
        Some(chord)
    }

    pub(crate) fn spec(self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("ctrl-");
        }
        if self.shift {
            out.push_str("shift-");
        }
        if self.alt {
            out.push_str("alt-");
        }
        out.push_str(&self.key.name().to_ascii_lowercase());
        out
    }

    pub(crate) fn label(self, s: &'static Strings) -> String {
        super::dialogs::shortcut_label(&self.spec(), s)
    }

    /// Whether a text box keeps this chord for itself. Without Ctrl or Alt
    /// a key is text, and some chords with them edit or move through it.
    fn quiet_while_typing(self) -> bool {
        let moves = matches!(
            self.key,
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
        );
        if self.ctrl {
            moves
                || matches!(
                    self.key,
                    Key::Z
                        | Key::Y
                        | Key::D
                        | Key::A
                        | Key::Home
                        | Key::End
                        | Key::Backspace
                        | Key::Delete
                )
        } else if self.alt {
            moves || self.key == Key::Enter
        } else {
            true
        }
    }

    fn function_key(self) -> bool {
        let name = self.key.name();
        name.len() > 1 && name.starts_with('F') && name[1..].bytes().all(|b| b.is_ascii_digit())
    }
}

/// A key name as gui.conf or a table writes it, matched loosely: `up` and
/// `arrowup`, `esc` and `escape`.
pub(crate) fn key_named(name: &str) -> Option<Key> {
    let name = match name {
        "arrowup" => "up",
        "arrowdown" => "down",
        "arrowleft" => "left",
        "arrowright" => "right",
        "esc" => "escape",
        "add" => "plus",
        "subtract" => "minus",
        "return" => "enter",
        other => other,
    };
    if name.chars().count() == 1 {
        return Key::from_name(&name.to_ascii_uppercase());
    }
    Key::ALL
        .iter()
        .copied()
        .find(|key| key.name().eq_ignore_ascii_case(name))
}

/// Why a chord cannot be given to a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Typing, moving through the list and the keys the system keeps.
    Reserved,
    /// Ctrl+Alt is AltGr on many layouts, so it would eat characters such as
    /// @ and # on a Spanish keyboard.
    AltGr,
}

pub(crate) fn refusal(chord: Chord) -> Option<Refusal> {
    if chord.ctrl && chord.alt {
        return Some(Refusal::AltGr);
    }
    if !chord.ctrl && !chord.alt {
        return (!chord.function_key()).then_some(Refusal::Reserved);
    }
    let reserved = if chord.alt {
        matches!(chord.key, Key::F4 | Key::Space | Key::Tab | Key::Escape)
    } else {
        matches!(
            chord.key,
            Key::Plus | Key::Minus | Key::Equals | Key::Num0 | Key::Escape
        ) || (!chord.shift
            && matches!(
                chord.key,
                Key::C
                    | Key::X
                    | Key::V
                    | Key::A
                    | Key::Num1
                    | Key::Num2
                    | Key::Num3
                    | Key::Num4
                    | Key::Num5
                    | Key::Num6
                    | Key::Num7
                    | Key::Num8
                    | Key::Num9
            ))
    };
    reserved.then_some(Refusal::Reserved)
}

/// A command that can be given keys, with the name gui.conf knows it by.
pub(crate) struct Command {
    pub(crate) id: &'static str,
    pub(crate) shortcut: Shortcut,
    pub(crate) defaults: &'static [&'static str],
}

// The ones the Explorer has taught everybody (Ctrl+Shift+N, Alt+Enter, Alt+Up,
// Alt+D, F4, Ctrl+T, Ctrl+W, Ctrl+Tab, Alt+P) mean here what they mean there.
pub(crate) const COMMANDS: &[Command] = &[
    Command {
        id: "open",
        shortcut: Shortcut::Open,
        defaults: &["ctrl-o"],
    },
    Command {
        id: "compress",
        shortcut: Shortcut::Compress,
        defaults: &["ctrl-n"],
    },
    Command {
        id: "extract_all",
        shortcut: Shortcut::ExtractAll,
        defaults: &["ctrl-e"],
    },
    Command {
        id: "extract_here",
        shortcut: Shortcut::ExtractHere,
        defaults: &["alt-w"],
    },
    Command {
        id: "test",
        shortcut: Shortcut::Test,
        defaults: &["alt-t"],
    },
    Command {
        id: "view",
        shortcut: Shortcut::View,
        defaults: &["f3"],
    },
    Command {
        id: "refresh",
        shortcut: Shortcut::Refresh,
        defaults: &["f5", "ctrl-r"],
    },
    Command {
        id: "filter",
        shortcut: Shortcut::Filter,
        defaults: &["ctrl-f"],
    },
    Command {
        id: "search",
        shortcut: Shortcut::Search,
        defaults: &["ctrl-k"],
    },
    Command {
        id: "undo",
        shortcut: Shortcut::Undo,
        defaults: &["ctrl-z"],
    },
    Command {
        id: "invert",
        shortcut: Shortcut::Invert,
        defaults: &["ctrl-i"],
    },
    Command {
        id: "rename",
        shortcut: Shortcut::Rename,
        defaults: &["f2"],
    },
    Command {
        id: "new_folder",
        shortcut: Shortcut::NewFolder,
        defaults: &["ctrl-shift-n"],
    },
    Command {
        id: "duplicate",
        shortcut: Shortcut::Duplicate,
        defaults: &["ctrl-d"],
    },
    Command {
        id: "copy_names",
        shortcut: Shortcut::CopyNames,
        defaults: &["ctrl-shift-c"],
    },
    Command {
        id: "properties",
        shortcut: Shortcut::Properties,
        defaults: &["alt-enter"],
    },
    Command {
        id: "edit_path",
        shortcut: Shortcut::EditPath,
        defaults: &["ctrl-l", "alt-d", "f4"],
    },
    Command {
        id: "up",
        shortcut: Shortcut::Up,
        defaults: &["alt-up"],
    },
    Command {
        id: "back",
        shortcut: Shortcut::Back,
        defaults: &["alt-left"],
    },
    Command {
        id: "forward",
        shortcut: Shortcut::Forward,
        defaults: &["alt-right"],
    },
    Command {
        id: "context_menu",
        shortcut: Shortcut::ContextMenu,
        defaults: &["shift-f10"],
    },
    Command {
        id: "new_tab",
        shortcut: Shortcut::NewTab,
        defaults: &["ctrl-t"],
    },
    Command {
        id: "close_tab",
        shortcut: Shortcut::CloseTab,
        defaults: &["ctrl-w"],
    },
    Command {
        id: "next_tab",
        shortcut: Shortcut::CycleTab(true),
        defaults: &["ctrl-tab", "ctrl-pagedown"],
    },
    Command {
        id: "previous_tab",
        shortcut: Shortcut::CycleTab(false),
        defaults: &["ctrl-shift-tab", "ctrl-pageup"],
    },
    Command {
        id: "preview",
        shortcut: Shortcut::TogglePreview,
        defaults: &["alt-p"],
    },
    Command {
        id: "folders",
        shortcut: Shortcut::ToggleFolders,
        defaults: &[],
    },
    Command {
        id: "hidden_files",
        shortcut: Shortcut::ToggleHidden,
        defaults: &["ctrl-h"],
    },
    Command {
        id: "full_screen",
        shortcut: Shortcut::FullScreen,
        defaults: &["f11"],
    },
    Command {
        id: "settings",
        shortcut: Shortcut::Settings,
        defaults: &["ctrl-comma"],
    },
    Command {
        id: "shortcuts",
        shortcut: Shortcut::Shortcuts,
        defaults: &["f1"],
    },
];

impl Command {
    pub(crate) fn label(&self, s: &'static Strings) -> &'static str {
        match self.shortcut {
            Shortcut::Open => s.open,
            Shortcut::Compress => s.compress,
            Shortcut::ExtractAll => s.extract_all,
            Shortcut::ExtractHere => s.extract_here,
            Shortcut::Test => s.test_word,
            Shortcut::View => s.view_word,
            Shortcut::Refresh => s.refresh_word,
            Shortcut::Filter => s.find_word,
            Shortcut::Search => s.search_word,
            Shortcut::Undo => s.undo_word,
            Shortcut::Invert => s.invert_selection,
            Shortcut::Rename => s.rename_word,
            Shortcut::NewFolder => s.new_folder,
            Shortcut::Duplicate => s.duplicate_word,
            Shortcut::CopyNames => s.copy_names,
            Shortcut::Properties => s.properties_word,
            Shortcut::EditPath => s.edit_path,
            Shortcut::Up => s.up,
            Shortcut::Back => s.back,
            Shortcut::Forward => s.forward,
            Shortcut::ContextMenu => s.context_menu,
            Shortcut::NewTab => s.new_tab,
            Shortcut::CloseTab => s.close_tab,
            Shortcut::CycleTab(true) => s.next_tab,
            Shortcut::CycleTab(false) => s.previous_tab,
            Shortcut::TogglePreview => s.preview_panel,
            Shortcut::ToggleFolders => s.show_folder_tree,
            Shortcut::ToggleHidden => s.hidden_files,
            Shortcut::FullScreen => s.full_screen,
            Shortcut::Settings => s.settings,
            Shortcut::Shortcuts => s.shortcuts_title,
            Shortcut::ClearSelection | Shortcut::PickGroup(_) | Shortcut::GoToTab(_) => "",
        }
    }

    fn default_chords(&self) -> Vec<Chord> {
        self.defaults
            .iter()
            .filter_map(|spec| Chord::parse(spec))
            .collect()
    }
}

/// The keys every command answers to: the defaults, with whatever was
/// changed in Settings on top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Keymap {
    chords: Vec<Vec<Chord>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap {
            chords: COMMANDS.iter().map(Command::default_chords).collect(),
        }
    }
}

impl Keymap {
    /// The map with the changes kept in gui.conf. A line naming a command
    /// that no longer exists, or a key that cannot be read or given away, is
    /// left out rather than taking the command's keys with it.
    pub(crate) fn from_overrides(overrides: &BTreeMap<String, String>) -> Keymap {
        let mut map = Keymap::default();
        for (id, value) in overrides {
            let Some(index) = COMMANDS.iter().position(|command| command.id == id) else {
                continue;
            };
            let chords = if value.trim() == "none" {
                Some(Vec::new())
            } else {
                value
                    .split(',')
                    .map(|spec| Chord::parse(spec).filter(|chord| refusal(*chord).is_none()))
                    .collect::<Option<Vec<_>>>()
                    .filter(|chords| !chords.is_empty())
            };
            let Some(chords) = chords else {
                continue;
            };
            for chord in &chords {
                map.take(*chord);
            }
            map.chords[index] = chords;
        }
        map
    }

    /// What gui.conf keeps: only the commands whose keys were changed.
    pub(crate) fn overrides(&self) -> BTreeMap<String, String> {
        COMMANDS
            .iter()
            .zip(&self.chords)
            .filter(|(command, chords)| command.default_chords() != **chords)
            .map(|(command, chords)| {
                let value = if chords.is_empty() {
                    "none".to_string()
                } else {
                    chords
                        .iter()
                        .map(|chord| chord.spec())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                (command.id.to_string(), value)
            })
            .collect()
    }

    pub(crate) fn chords(&self, index: usize) -> &[Chord] {
        self.chords.get(index).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn is_default(&self, index: usize) -> bool {
        COMMANDS
            .get(index)
            .is_none_or(|command| command.default_chords() == self.chords(index))
    }

    pub(crate) fn command_for(&self, chord: Chord, typing: bool) -> Option<Shortcut> {
        if typing && chord.quiet_while_typing() {
            return None;
        }
        let index = self
            .chords
            .iter()
            .position(|chords| chords.contains(&chord))?;
        Some(COMMANDS[index].shortcut)
    }

    /// Gives `chord` to the command at `index` in place of its keys, and
    /// says which command it was taken from, if any.
    pub(crate) fn bind(&mut self, index: usize, chord: Chord) -> Option<usize> {
        let loser = self.take(chord).filter(|loser| *loser != index);
        if let Some(chords) = self.chords.get_mut(index) {
            *chords = vec![chord];
        }
        loser
    }

    pub(crate) fn clear(&mut self, index: usize) {
        if let Some(chords) = self.chords.get_mut(index) {
            chords.clear();
        }
    }

    /// Puts a command's own keys back, taking them from whatever had them.
    pub(crate) fn reset(&mut self, index: usize) {
        let Some(command) = COMMANDS.get(index) else {
            return;
        };
        let chords = command.default_chords();
        for chord in &chords {
            self.take(*chord);
        }
        self.chords[index] = chords;
    }

    fn take(&mut self, chord: Chord) -> Option<usize> {
        let index = self
            .chords
            .iter()
            .position(|chords| chords.contains(&chord))?;
        self.chords[index].retain(|held| *held != chord);
        Some(index)
    }

    /// The keys shown beside a command, given by the key it has out of the
    /// box: whatever it was moved to, nothing if it was taken away, and the
    /// key itself for those that cannot be changed.
    pub(crate) fn label_for(&self, spec: &str, s: &'static Strings) -> String {
        let Some(chord) = Chord::parse(spec) else {
            return super::dialogs::shortcut_label(spec, s);
        };
        let owner = COMMANDS
            .iter()
            .position(|command| command.default_chords().contains(&chord));
        match owner {
            Some(index) => self
                .chords(index)
                .first()
                .map(|chord| chord.label(s))
                .unwrap_or_default(),
            None => super::dialogs::shortcut_label(spec, s),
        }
    }
}

fn keymap_id() -> egui::Id {
    egui::Id::new("arca-keymap")
}

/// Hands the map to the parts of the window drawn away from the shell, such
/// as the menus of the folder tree.
pub(crate) fn publish(ctx: &egui::Context, map: &Keymap) {
    ctx.data_mut(|data| data.insert_temp(keymap_id(), Arc::new(map.clone())));
}

/// The keys shown beside a command anywhere in the window. See
/// [`Keymap::label_for`].
pub(crate) fn bound_label(ctx: &egui::Context, spec: &str, s: &'static Strings) -> String {
    match ctx.data(|data| data.get_temp::<Arc<Keymap>>(keymap_id())) {
        Some(map) => map.label_for(spec, s),
        None => Keymap::default().label_for(spec, s),
    }
}

/// The keys that cannot be changed: the ones that type, move through the
/// list, and copy and paste, which a text box needs to mean the same.
pub(crate) fn fixed_shortcut(chord: Chord, typing: bool) -> Option<Shortcut> {
    if chord.ctrl && !chord.shift && !chord.alt {
        let tab = match chord.key {
            Key::Num1 => Some(0),
            Key::Num2 => Some(1),
            Key::Num3 => Some(2),
            Key::Num4 => Some(3),
            Key::Num5 => Some(4),
            Key::Num6 => Some(5),
            Key::Num7 => Some(6),
            Key::Num8 => Some(7),
            Key::Num9 => Some(usize::MAX),
            _ => None,
        };
        return tab.map(Shortcut::GoToTab);
    }
    if typing || chord.ctrl || chord.alt || chord.shift {
        return None;
    }
    // The keypad plus and minus, where WinRAR has kept picking a group by
    // name since before there were menus to put it in. Its third one, the
    // keypad star for inverting, cannot be told from any other asterisk by
    // a toolkit, so that one stays on Ctrl+I alone.
    match chord.key {
        Key::Escape => Some(Shortcut::ClearSelection),
        Key::Plus => Some(Shortcut::PickGroup(true)),
        Key::Minus => Some(Shortcut::PickGroup(false)),
        _ => None,
    }
}
