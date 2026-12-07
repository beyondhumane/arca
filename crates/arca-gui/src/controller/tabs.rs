//! Several places open in one window, the way the Explorer has them since
//! Windows 11.
//!
//! The tab in front lives where it always has, in `AppState`. The others are
//! kept here whole, listing included, and swapped in when they are picked:
//! going back to a tab reads nothing from the disk and costs the same for an
//! archive of ten entries as for one of a million. Only what says where a tab
//! is and what it holds moves; settings, the running operations, the saved
//! passwords and the box that makes a new archive belong to the window.

use super::*;
use std::time::SystemTime;

/// Everything that says where one tab is and what it shows.
pub(crate) struct Place {
    browser: BrowserState,
    archive: Option<PathBuf>,
    entries: Vec<arca_core::Entry>,
    folders: tree::Folder,
    history: Vec<String>,
    here: usize,
    origin: Option<Origin>,
    disk: Option<DiskState>,
    format: Format,
    archive_password: Option<String>,
    archive_bytes: Option<u64>,
    window_title: String,
    reread_dir: Option<String>,
    cut_names: HashSet<String>,
    comments: CommentState,
    notice: String,
    error: bool,
    /// When the archive was last written, as it stood when the tab went to
    /// the back. An operation can rewrite it meanwhile, and what is kept here
    /// would then be a listing of something that no longer exists.
    stamp: Option<SystemTime>,
}

impl Place {
    fn empty(format: Format) -> Self {
        Place {
            browser: BrowserState::default(),
            archive: None,
            entries: Vec::new(),
            folders: tree::Folder::default(),
            history: Vec::new(),
            here: 0,
            origin: None,
            disk: None,
            format,
            archive_password: None,
            archive_bytes: None,
            window_title: String::new(),
            reread_dir: None,
            cut_names: HashSet::new(),
            comments: CommentState::default(),
            notice: String::new(),
            error: false,
            stamp: None,
        }
    }

    fn exchange(&mut self, state: &mut AppState) {
        use std::mem::swap;
        swap(&mut self.browser, &mut state.browser);
        swap(&mut self.archive, &mut state.archive);
        swap(&mut self.entries, &mut state.entries);
        swap(&mut self.folders, &mut state.folders);
        swap(&mut self.history, &mut state.history);
        swap(&mut self.here, &mut state.here);
        swap(&mut self.origin, &mut state.origin);
        swap(&mut self.disk, &mut state.disk);
        swap(&mut self.format, &mut state.format);
        swap(&mut self.archive_password, &mut state.archive_password);
        swap(&mut self.archive_bytes, &mut state.archive_bytes);
        swap(&mut self.window_title, &mut state.window_title);
        swap(&mut self.reread_dir, &mut state.reread_dir);
        swap(&mut self.cut_names, &mut state.cut_names);
        swap(&mut self.comments, &mut state.comments);
        swap(&mut self.notice, &mut state.notice);
        swap(&mut self.error, &mut state.error);
    }
}

/// The places in the tabs behind the one in front. `slots[active]` is a
/// stand-in: what that tab shows is in `AppState`.
pub(crate) struct Tabs {
    slots: Vec<Place>,
    ids: Vec<u64>,
    next_id: u64,
    active: usize,
}

impl Tabs {
    pub(crate) fn new(format: Format) -> Self {
        Tabs {
            slots: vec![Place::empty(format)],
            ids: vec![0],
            next_id: 1,
            active: 0,
        }
    }
}

/// What a tab strip needs to draw one tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TabLabel {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) archive: bool,
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

fn label_of(id: u64, archive: Option<&PathBuf>, directory: &str, root: &str) -> TabLabel {
    if let Some(archive) = archive {
        return TabLabel {
            id,
            name: archive
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            archive: true,
        };
    }
    let leaf = directory
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    TabLabel {
        id,
        name: if leaf.is_empty() { root } else { leaf }.to_string(),
        archive: false,
    }
}

impl AppController {
    pub(crate) fn tab_count(&self) -> usize {
        self.tabs.slots.len()
    }

    pub(crate) fn active_tab(&self) -> usize {
        self.tabs.active
    }

    pub(crate) fn tab_labels(&self) -> Vec<TabLabel> {
        let s = self.s();
        (0..self.tabs.slots.len())
            .map(|tab| {
                if tab == self.tabs.active {
                    label_of(
                        self.tabs.ids[tab],
                        self.state.archive.as_ref(),
                        &self.state.active_pane().directory,
                        self.root_label(),
                    )
                } else {
                    let place = &self.tabs.slots[tab];
                    let root = if place.archive.is_some() {
                        s.archive_root
                    } else {
                        s.computer_word
                    };
                    let pane = &place.browser.panes[place.browser.active];
                    label_of(
                        self.tabs.ids[tab],
                        place.archive.as_ref(),
                        &pane.directory,
                        root,
                    )
                }
            })
            .collect()
    }

    /// Whether the tab in front can be put away now. Not while it is being
    /// read, asking for a password or showing an operation instead of a
    /// list: each of those answers to the tab that started it.
    pub(crate) fn can_change_tab(&self) -> bool {
        !self.state.one_shot
            && !self.state.busy
            && !self.state.listing
            && self.state.waiting_on_password.is_none()
            && matches!(self.state.view, View::Browse)
    }

    fn put_away(&mut self) {
        let active = self.tabs.active;
        let stamp = self.state.archive.as_deref().and_then(modified);
        let slot = &mut self.tabs.slots[active];
        slot.exchange(&mut self.state);
        slot.stamp = stamp;
    }

    /// Whatever belonged to the list on screen and is not part of a place:
    /// a preview, a name half typed, a question about it.
    fn forget_transient(&mut self) {
        self.cancel_preview();
        self.state.viewing = None;
        self.state.renaming = None;
        self.state.asking_folder = false;
        self.state.confirm_delete = None;
        self.state.confirm_drop = None;
        self.state.picking_group = None;
        self.state.last_click = None;
        self.entries_changed();
    }

    pub(crate) fn switch_tab(&mut self, to: usize) -> bool {
        if to == self.tabs.active || to >= self.tabs.slots.len() || !self.can_change_tab() {
            return false;
        }
        self.put_away();
        self.tabs.active = to;
        let slot = &mut self.tabs.slots[to];
        let stamp = slot.stamp.take();
        slot.exchange(&mut self.state);
        self.forget_transient();
        if self.on_disk() {
            self.refresh_disk();
            self.refresh_disk_title();
            self.remember_folder();
        } else if let Some(archive) = self.state.archive.clone() {
            if modified(&archive) != stamp {
                self.refresh();
            }
        }
        true
    }

    /// Opens a tab after the one in front and brings it forward: on `target`
    /// when given, a folder or an archive, and otherwise on the folder in
    /// front, or the one holding the archive in front.
    pub(crate) fn new_tab(&mut self, target: Option<PathBuf>) -> bool {
        if !self.can_change_tab() {
            return false;
        }
        let here = match &self.state.archive {
            Some(archive) => archive.parent().map(Path::to_path_buf),
            None => Some(disk_path(&self.state.active_pane().directory)),
        };
        let columns = self.state.browser.columns;
        let free = self.state.browser.free;
        self.put_away();
        let at = self.tabs.active + 1;
        self.tabs
            .slots
            .insert(at, Place::empty(Self::default_format(&self.state.settings)));
        self.tabs.ids.insert(at, self.tabs.next_id);
        self.tabs.next_id += 1;
        self.tabs.active = at;
        let mut fresh = Place::empty(Self::default_format(&self.state.settings));
        fresh.exchange(&mut self.state);
        self.state.browser.columns = columns;
        self.state.browser.free = free;
        self.forget_transient();
        match target {
            Some(path) if !path.is_dir() => {
                let beside = path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.browse_disk(&beside);
                self.open(path);
            }
            Some(path) => self.browse_disk(&path),
            None => match here {
                Some(path) => self.browse_disk(&path),
                None => self.start_browsing(),
            },
        }
        true
    }

    /// Closes a tab. The last one stays: closing it is closing the window,
    /// which is the window's to do.
    pub(crate) fn close_tab(&mut self, tab: usize) -> bool {
        if self.tabs.slots.len() < 2 || tab >= self.tabs.slots.len() {
            return false;
        }
        if tab == self.tabs.active {
            let next = if tab + 1 < self.tabs.slots.len() {
                tab + 1
            } else {
                tab - 1
            };
            if !self.switch_tab(next) {
                return false;
            }
        }
        self.tabs.slots.remove(tab);
        self.tabs.ids.remove(tab);
        if self.tabs.active > tab {
            self.tabs.active -= 1;
        }
        true
    }

    pub(crate) fn cycle_tab(&mut self, forward: bool) -> bool {
        let count = self.tabs.slots.len();
        if count < 2 {
            return false;
        }
        let to = if forward {
            (self.tabs.active + 1) % count
        } else {
            (self.tabs.active + count - 1) % count
        };
        self.switch_tab(to)
    }

    /// Moves a tab to another place in the strip, keeping it in front if it
    /// was.
    pub(crate) fn move_tab(&mut self, from: usize, to: usize) {
        let count = self.tabs.slots.len();
        if from >= count || to >= count || from == to {
            return;
        }
        let place = self.tabs.slots.remove(from);
        self.tabs.slots.insert(to, place);
        let id = self.tabs.ids.remove(from);
        self.tabs.ids.insert(to, id);
        let active = self.tabs.active;
        self.tabs.active = if active == from {
            to
        } else if from < active && to >= active {
            active - 1
        } else if from > active && to <= active {
            active + 1
        } else {
            active
        };
    }

    /// The tab, other than the one in front, that shows `archive`.
    pub(crate) fn tab_showing(&self, archive: &Path) -> Option<usize> {
        self.tabs.slots.iter().enumerate().find_map(|(tab, place)| {
            (tab != self.tabs.active && place.archive.as_deref() == Some(archive)).then_some(tab)
        })
    }
}
