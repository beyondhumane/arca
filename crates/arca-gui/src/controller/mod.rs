//! Toolkit-independent application state and action controller.

mod actions;
pub(crate) mod bench;
mod comments;
#[cfg(test)]
mod comments_tests;
mod compare;
pub(crate) use comments::CommentState;
pub(crate) use compare::CompareFilter;
pub(crate) mod disk;
#[cfg(test)]
use disk::disk_dir;
pub(crate) use disk::{disk_path, DiskState, Origin, PlaceKind};
pub(crate) use jobs::{Task, TaskId, TaskStatus};
#[cfg(test)]
mod container_tests;
#[cfg(test)]
mod disk_tests;
mod editing;
#[cfg(test)]
mod editing_tests;
#[cfg(test)]
mod extra_tests;
mod hashes;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod iso_tests;
mod jobs;
#[cfg(test)]
mod jobs_tests;
mod panes;
mod passwords;
#[cfg(test)]
mod passwords_tests;
pub(crate) use passwords::{vault_error, PasswordState, VaultTask};
mod preview;
mod repair;
#[cfg(test)]
mod repair_tests;
pub(crate) use repair::{RepairOffer, RepairState};
#[cfg(all(test, feature = "rar"))]
mod rar_tests;
#[cfg(test)]
mod sevenz_tests;
mod state;
mod tabs;
#[cfg(test)]
mod tabs_tests;
pub(crate) use tabs::TabLabel;
#[cfg(test)]
mod xz_tests;
pub(crate) use actions::*;
pub(crate) use panes::BrowserState;
pub(crate) use preview::{PreviewState, PreviewStatus};
pub(crate) use state::{AppState, UpdateCheck};

use crate::archive_ops::*;
use crate::model::*;
use crate::settings::Settings;
use crate::tree::{children_of, entries_under, kind_of, parent_of, search_under, Row};
use crate::{
    clipboard,
    i18n::{strings, Strings},
    tree,
};
#[cfg(windows)]
use arca_core::Entry;
use arca_core::{Codec, Level};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::time::Instant;

pub(crate) struct AppController {
    pub(crate) state: AppState,
    pub(crate) volumes: Vec<disk::Volume>,
    volumes_at: Option<std::time::Instant>,
    volume_job: Option<disk::DeviceJob>,
    survey: disk::Survey,
    survey_job: Option<disk::SurveyJob>,
    // Bumped by every change to `state.entries`; the rows built from them
    // are kept until it moves. See `entries_changed`.
    entries_gen: u64,
    rows: std::cell::RefCell<RowCache>,
    checksums: hashes::ChecksumState,
    compare: compare::CompareState,
    benchmark: bench::BenchState,
    tabs: tabs::Tabs,
}

/// Rows already built, so that drawing a frame does not build them again. A
/// list of 100,000 entries costs that many strings to sort into folders, and
/// the list is asked for several times a frame.
#[derive(Default)]
struct RowCache {
    stamp: (u64, usize, usize),
    slots: Vec<(RowKey, std::rc::Rc<Vec<Row>>)>,
    by_name: Option<std::rc::Rc<Vec<(String, usize)>>>,
}

type RowKey = (String, String, (SortColumn, bool), bool, bool);

const ROW_SLOTS: usize = 8;

fn rename_destination(path: &str, name: &str) -> String {
    let path = path.trim_end_matches('/');
    match path.rsplit_once('/') {
        Some((parent, _)) => format!("{parent}/{name}"),
        None => name.to_string(),
    }
}

/// What the shell does with a drag out of an archive once it is dropped:
/// it asks for each entry by index, every answer is extracted first, and
/// then it says the drop is over and whether it went through.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Pulled {
    Taking(usize),
    Took(usize, bool),
    Ended(bool),
}

/// How a drop out of an archive turned out.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Dropped {
    /// The bytes of every entry the shell took. Entries it chose not to take,
    /// such as files the user skipped instead of replacing, are not missing.
    Taken(u64),
    /// How many entries could not be extracted.
    Failed(usize),
    /// The shell gave up on the drop, as when its own progress window is
    /// cancelled.
    Abandoned,
}

/// Follows a drop as the shell takes the entries, reporting the bytes taken so
/// far and the entry being taken, until the shell says the drop is over or
/// `stop` is set. A shell that asks for an entry twice, as some do, counts it
/// once.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn follow_drop(
    taken: &std::sync::mpsc::Receiver<Pulled>,
    sizes: &[u64],
    stop: &std::sync::atomic::AtomicBool,
    mut report: impl FnMut(u64, Option<usize>) -> bool,
) -> Dropped {
    use std::sync::mpsc::RecvTimeoutError;
    let mut outcome = vec![None::<bool>; sizes.len()];
    let mut done = 0;
    let mut current = None;
    let mut through = false;
    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
        match taken.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(Pulled::Taking(i)) => current = Some(i),
            Ok(Pulled::Took(i, ok)) => {
                if let Some(slot @ None) = outcome.get_mut(i) {
                    *slot = Some(ok);
                    done += sizes[i];
                }
            }
            Ok(Pulled::Ended(ok)) => {
                through = ok;
                break;
            }
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if !report(done, current) {
            break;
        }
    }
    let failed = outcome.iter().filter(|o| **o == Some(false)).count();
    if failed > 0 {
        Dropped::Failed(failed)
    } else if through || outcome.iter().all(Option::is_some) {
        Dropped::Taken(done)
    } else {
        Dropped::Abandoned
    }
}

fn worker_notify<'a>(
    tx: &'a Sender<Message>,
    stop: &'a std::sync::atomic::AtomicBool,
    hold: &'a std::sync::atomic::AtomicBool,
) -> impl Fn(usize, usize, &str) -> bool + Sync + 'a {
    move |i, n, name| {
        use std::sync::atomic::Ordering;
        if tx.send(Message::Progress(i, n, name.to_string())).is_err() {
            return false;
        }
        while hold.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        !stop.load(Ordering::Relaxed)
    }
}

/// Whether copying this much out of an archive for the clipboard can go
/// without a row in Operations. A few megabytes are extracted before a bar
/// would have finished appearing; gigabytes take long enough that progress,
/// pause and cancel are owed, as for any other extraction.
pub(crate) fn copies_quietly(bytes: u64) -> bool {
    const QUIET_BELOW: u64 = 64 << 20;
    bytes < QUIET_BELOW
}

fn password_error(error: &arca_core::Error) -> bool {
    arca_7z::password_required(error)
        || matches!(error, arca_core::Error::BadPassword)
        || matches!(error, arca_core::Error::Format(text) if text.contains("wrong password"))
}

impl AppController {
    fn read_access(&mut self, action: AppAction) -> bool {
        if self.blocked() || self.state.waiting_on_password.is_some() {
            return false;
        }
        if self.state.archive_password.is_none() && self.state.entries.iter().any(|e| e.encrypted) {
            self.state.password_input.clear();
            self.state.password_wrong = false;
            self.state.waiting_on_password = Some(Pending::Read(Box::new(action)));
            return false;
        }
        true
    }

    fn authenticate(&mut self, pending: Pending, password: Option<String>) {
        let paths = match &pending {
            Pending::Extract(job) => match &**job {
                Job::Extract { archives, .. } => archives.clone(),
                Job::Test { archive, .. } => vec![archive.clone()],
                _ => return,
            },
            Pending::Read(_) => self.state.archive.iter().cloned().collect(),
            _ => return,
        };
        self.state.waiting_on_password = None;
        self.state.password_input.clear();
        self.state.password_wrong = false;
        self.state.close_when_done = false;
        self.show_job(
            self.s().opening,
            paths.first().map(|p| archive_stem(p)).unwrap_or_default(),
            self.state.archive.is_some(),
        );
        let (stop, hold) = self.fresh_flags();
        let prove = self.state.saved.proving();
        self.spawn(0, move |tx| {
            let notify = worker_notify(tx, &stop, &hold);
            let result = paths.iter().try_for_each(|path| {
                if !notify(0, 0, "") {
                    return Err(arca_core::Error::Cancelled);
                }
                check_access(path, password.as_deref(), &notify)?;
                match password.as_deref() {
                    Some(password) if prove => prove_password(path, password),
                    _ => Ok(()),
                }
            });
            if result.as_ref().is_err_and(password_error) {
                let weak = paths.iter().any(|path| weak_password_check(path));
                let _ = tx.send(Message::Weak(paths, weak));
            }
            let _ = tx.send(Message::AccessChecked(pending, password, result));
        });
    }

    fn resume_access(&mut self, pending: Pending, password: Option<String>) {
        if let Some(password) = password.as_deref() {
            self.password_accepted(&pending, password);
        }
        match pending {
            Pending::Extract(mut job) => {
                match &mut *job {
                    Job::Extract { password: pw, .. } | Job::Test { password: pw, .. } => {
                        *pw = password
                    }
                    _ => return,
                }
                self.run_authorized_job(*job);
            }
            Pending::Read(action) => {
                self.state.archive_password = password;
                self.dispatch(*action);
            }
            _ => {}
        }
    }

    fn access_failed(&mut self, pending: Pending, password: Option<&str>, error: arca_core::Error) {
        self.state.busy = false;
        self.state.overlay = false;
        let saved = self.saved_attempt_failed(password);
        if password_error(&error) {
            self.state.password_wrong = password.is_some() && !saved;
            self.state.archive_password = None;
            self.state.waiting_on_password = Some(pending);
            // The error itself is written for a log ("malformed archive: ...: wrong
            // password"), in English whatever the window speaks.
            self.state.notice = if saved {
                self.s().saved_none_fit.to_string()
            } else if matches!(error, arca_core::Error::PasswordOrCorrupt) {
                self.s().password_or_corrupt.to_string()
            } else if password.is_some() {
                self.s().password_wrong.to_string()
            } else {
                self.s().password_needed.to_string()
            };
            self.state.password_notice = Some(self.state.notice.clone());
        } else {
            self.state.waiting_on_password = None;
            self.state.error = !matches!(error, arca_core::Error::Cancelled);
            self.state.notice = if self.state.error {
                error.to_string()
            } else {
                self.s().stopped.to_string()
            };
            if matches!(pending, Pending::OpenArchive) && self.state.origin.is_some() {
                self.close_archive();
            }
        }
    }

    fn forget_password_notice(&mut self) {
        if self.state.password_notice.take().as_ref() == Some(&self.state.notice) {
            self.state.notice.clear();
        }
    }

    pub(crate) fn dispatch(&mut self, action: AppAction) {
        match action {
            AppAction::Open(path) => self.open(path),
            AppAction::Browse(path) => {
                self.state.notice.clear();
                self.state.error = false;
                self.browse_disk(&path);
            }
            AppAction::CloseArchive => self.close_archive(),
            AppAction::Up => self.go_up(),
            AppAction::TogglePinned(path) => self.toggle_pinned(&path),
            AppAction::SetShowHidden(show) => self.set_show_hidden(show),
            AppAction::Refresh => self.refresh(),
            AppAction::Run(job) => self.run_job(job),
            AppAction::ExtractTo { only_checked, dest } => {
                self.start_extract_to(only_checked, dest)
            }
            AppAction::PrepareCompress(paths) => self.prepare_compress(paths),
            AppAction::SetFilter(filter) => self.set_pane_filter(self.state.browser.active, filter),
            AppAction::SelectAllVisible => self.select_all_visible(),
            AppAction::InvertVisible => self.invert_visible(),
            AppAction::Add(paths) => self.add_files(paths),
            AppAction::Drop(paths) => self.dropped(paths),
            AppAction::Copy { cut } => self.copy_to_clipboard(cut),
            AppAction::Paste => self.paste_from_clipboard(),
            AppAction::OpenFile(index) => self.open_file(index),
            AppAction::Preview(index) => self.view_entry(index),
            AppAction::Checksums => self.start_checksums(),
            AppAction::Compare { first, second } => self.start_compare(first, second),
            AppAction::Navigate(path) => self.go_to(path),
            AppAction::Back => self.go_back(),
            AppAction::Forward => self.go_forward(),
            AppAction::SetChecked { row, value } => self.set_checked(&row, value),
            AppAction::SelectOnly(row) => self.select_only(&row),
            AppAction::ClearSelection => self.clear_picked(),
            AppAction::Sort(column) => self.sort_by(column),
            AppAction::ToggleColumn(column) => {
                let on = self.state.settings.columns.on(column);
                self.state.settings.columns.set(column, !on);
                self.save_settings();
            }
            AppAction::SetLanguage(lang) => {
                self.state.settings.lang = lang;
                self.save_settings();
            }
            AppAction::SetTheme(theme) => {
                self.state.settings.theme = theme;
                self.save_settings();
            }
            AppAction::AnswerConflict(answer, name) => self.answer_conflict(answer, name),
            AppAction::CancelPassword => self.cancel_password(),
            AppAction::SetPasswordInput(password) => self.state.password_input = password,
            AppAction::SubmitPassword(password) => self.submit_typed(password),
            AppAction::BeginPasswordChange => self.begin_password_change(),
            AppAction::RequestDelete => self.request_delete(),
            AppAction::ConfirmDelete(confirmed) => self.confirm_delete(confirmed),
            AppAction::AnswerDrop(choice) => self.answer_drop(choice),
            // The worker reads this at the end of every entry. Let it go first,
            // or the news would sit unread until somebody pressed Resume.
            AppAction::CancelTask(id) => self.cancel_task(id),
            AppAction::HoldTask(id, held) => self.hold_task(id, held),
            AppAction::DismissTask(id) => self.dismiss_task(id),
            AppAction::ClearFinishedTasks => self.clear_finished_tasks(),
        }
        self.try_saved_passwords();
    }

    /// Whether the archive open can be given a new password: a ZIP that is
    /// whole, since a split one cannot be rewritten.
    pub(crate) fn can_change_password(&self) -> bool {
        self.state.archive.as_deref().is_some_and(|archive| {
            self.state.format == Format::Zip && !arca_core::volumes::is_part(archive)
        })
    }

    pub(crate) fn begin_password_change(&mut self) {
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        if arca_core::volumes::is_part(&archive) || detect(&archive) != Some(Format::Zip) {
            self.state.notice = self.cannot_change(detect(&archive));
            self.state.error = true;
            return;
        }
        if self.blocked() {
            return;
        }
        let job = Job::Password {
            archive,
            current: self.state.archive_password.clone(),
            new: None,
        };
        self.state.password_input.clear();
        // Two questions at most, and never none: the password the archive
        // already has, when it has one and the window does not know it, and
        // then the one it is about to get.
        let locked = self.state.entries.iter().any(|entry| entry.encrypted)
            && self.state.archive_password.is_none();
        self.state.waiting_on_password = Some(if locked {
            Pending::CurrentPassword(Box::new(job))
        } else {
            Pending::NewPassword(Box::new(job))
        });
    }

    pub(crate) fn sort_by(&mut self, column: SortColumn) {
        let order = if self.state.active_pane().order.0 == column {
            (column, !self.state.active_pane().order.1)
        } else {
            (column, true)
        };
        self.set_pane_order(self.state.browser.active, order);
    }

    pub(crate) fn start_extract_to(&mut self, only_checked: bool, mut dest: PathBuf) {
        if !self.read_access(AppAction::ExtractTo {
            only_checked,
            dest: dest.clone(),
        }) {
            return;
        }
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        if self.state.into_subfolder {
            dest = dest.join(archive_stem(&archive));
        }
        let wanted = if only_checked {
            self.state.active_pane().checked.clone()
        } else {
            vec![true; self.state.entries.len()]
        };
        let s = self.s();
        let total = wanted.iter().filter(|b| **b).count();
        let pw = self.state.archive_password.clone();
        self.state.close_when_done = false;
        let source = archive.clone();
        let dest_folder = dest.clone();
        let mut task = Task::new(
            s.extracting,
            archive_stem(&archive),
            Box::new(move |tx, reply_rx, stop, hold| {
                let notify = worker_notify(&tx, &stop, &hold);
                let ask = conflict_asker(&tx, &reply_rx);
                let mut left_out = 0;
                let result = extract_reporting(
                    &archive,
                    &dest,
                    &wanted,
                    &notify,
                    &ask,
                    pw.as_deref(),
                    &mut left_out,
                );
                let _ = tx.send(match result {
                    Ok(bytes) => {
                        let mut done = fill(
                            s.extracted_to,
                            &[
                                ("size", &human(bytes)),
                                ("dest", &dest.display().to_string()),
                            ],
                        );
                        if left_out > 0 {
                            done.push_str(". ");
                            done.push_str(&fill(s.links_left_out, &[("n", &left_out.to_string())]));
                        }
                        Message::Done(done)
                    }
                    Err(e) => Message::Failed(e.to_string()),
                });
            }),
        )
        .reading([source])
        .filling([dest_folder])
        .total(total);
        task.stop_leaves_files = true;
        self.enqueue(task);
    }

    pub(crate) fn submit_password(&mut self, password: String) {
        // Empty is an answer only to "what should it be": nothing, meaning take
        // the password off. Everywhere else it is a press on an empty box.
        if password.is_empty()
            && !matches!(
                self.state.waiting_on_password,
                Some(Pending::NewPassword(_))
            )
        {
            return;
        }
        let Some(pending) = self.state.waiting_on_password.take() else {
            return;
        };
        self.state.password_input.clear();
        // Whatever the last attempt left in the status bar is answered by this
        // one; a wrong password writes a fresh notice from `access_failed`.
        self.state.notice.clear();
        self.state.error = false;
        match pending {
            pending @ (Pending::Extract(_) | Pending::Read(_)) => {
                self.authenticate(pending, Some(password))
            }
            Pending::OpenArchive => {
                if let Some(path) = self.state.archive.clone() {
                    self.load_listing(path, Some(password));
                }
            }
            Pending::CurrentPassword(job) => {
                if let Job::Password { archive, new, .. } = *job {
                    self.state.archive_password = Some(password.clone());
                    self.state.waiting_on_password =
                        Some(Pending::NewPassword(Box::new(Job::Password {
                            archive,
                            current: Some(password),
                            new,
                        })));
                }
            }
            Pending::NewPassword(job) => {
                if let Job::Password {
                    archive, current, ..
                } = *job
                {
                    self.run_job(Job::Password {
                        archive,
                        current,
                        new: (!password.is_empty()).then_some(password),
                    });
                }
            }
        }
    }

    /// Opens the add box, with whatever was just picked added to it.
    ///
    /// Adding rather than replacing is what lets a selection be built out of
    /// both files and folders: the native dialog only offers one or the other,
    /// so a mixed selection takes more than one pass through here.
    /// Compress borrows `state.format` for the new archive's format, so leaving
    /// it without creating anything gives back the format of what is open;
    /// otherwise a read-only archive would show the ZIP editing controls.
    pub(crate) fn cancel_compress(&mut self) {
        self.state.view = View::Browse;
        if let Some(format) = self.state.archive.as_deref().and_then(detect) {
            self.state.format = format;
        }
    }
    pub(crate) fn prepare_compress(&mut self, inputs: Vec<PathBuf>) {
        if !Self::create_formats().contains(&self.state.format) {
            self.state.format = Self::default_format(&self.state.settings);
        }
        if !matches!(self.state.view, View::Add) {
            self.state.pending_inputs.clear();
            self.state.output_name.clear();
        }
        for path in inputs {
            if !self.state.pending_inputs.contains(&path) {
                self.state.pending_inputs.push(path);
            }
        }
        // Only while the box has no name in it, so a name typed by hand is not
        // overwritten by the next folder added.
        if self.state.output_name.is_empty() && !self.state.pending_inputs.is_empty() {
            self.state.output_name = quick_output(&self.state.pending_inputs, self.state.format)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
        }
        self.state.view = View::Add;
    }

    /// The formats the new-archive selector offers, in selector order. RAR
    /// is creatable only in a build with the `rar` feature, and Zstandard
    /// only with `codecs-native`; the selector maps by value, so leaving one
    /// out shifts nothing.
    pub(crate) fn create_formats() -> Vec<Format> {
        Format::CREATABLE
            .into_iter()
            .filter(|format| *format != Format::Rar || cfg!(feature = "rar"))
            .filter(|format| {
                !matches!(format, Format::Zst | Format::TarZst) || cfg!(feature = "codecs-native")
            })
            .collect()
    }

    /// The format a new archive starts out as: the one saved in Settings when
    /// this build can create it, ZIP otherwise.
    pub(crate) fn default_format(settings: &Settings) -> Format {
        if Self::create_formats().contains(&settings.new_format) {
            settings.new_format
        } else {
            Format::Zip
        }
    }

    /// The volume size the compress box asks for: none, a preset, or what was
    /// typed, where a number on its own is taken as MB. A RAR volume is never
    /// smaller than the RAR writer accepts.
    pub(crate) fn volume_size(&self) -> Result<Option<u64>, ()> {
        let size = match self.state.volume {
            VolumeChoice::Custom => {
                let typed = self.state.volume_text.trim();
                let typed = if !typed.is_empty() && typed.bytes().all(|b| b.is_ascii_digit()) {
                    format!("{typed}m")
                } else {
                    typed.to_string()
                };
                arca_core::volumes::parse_size(&typed)
                    .map(Some)
                    .map_err(|_| ())?
            }
            preset => preset.bytes(),
        };
        match size {
            Some(size)
                if self.state.format == Format::Rar
                    && size < arca_rar::create_limits::MIN_VOLUME_BYTES =>
            {
                Err(())
            }
            size => Ok(size),
        }
    }

    /// Text the create and settings dialogs show for a format that has its
    /// own fixed compressor instead of the ZIP codec picker, so nothing is
    /// accepted and then dropped.
    pub(crate) fn create_policy_note(&self) -> Option<&'static str> {
        match self.state.format {
            Format::Rar => Some(self.s().rar_create_policy),
            _ => None,
        }
    }

    /// Saves whether extracting goes into a folder named after the archive.
    pub(crate) fn set_into_subfolder(&mut self, on: bool) {
        self.update_settings(|settings| settings.into_subfolder = on);
        self.state.into_subfolder = on;
    }

    /// Saves what new archives start out as and applies it to the next one.
    /// The format is left alone while an archive is being browsed, because
    /// then `state.format` is the format of what is open.
    pub(crate) fn set_archive_defaults(&mut self, format: Format, codec: Codec, level: Level) {
        self.update_settings(|settings| {
            settings.new_format = format;
            settings.new_codec = codec;
            settings.new_level = level;
        });
        if self.state.archive.is_none() || matches!(self.state.view, View::Add) {
            self.set_create_format(format);
        }
        self.state.codec = codec;
        self.state.level = level;
    }

    pub(crate) const CODECS: [Codec; 3] = [Codec::Store, Codec::Deflate, Codec::Zstd];
    pub(crate) const LEVEL_PRESETS: [Level; 4] =
        [Level::STORE, Level::FAST, Level::NORMAL, Level::BEST];

    pub(crate) fn compressor(&self) -> Compressor {
        if self.state.format == Format::SevenZ {
            return Compressor::SevenZ(self.state.sevenz);
        }
        Self::compressor_for(self.state.format, self.state.codec)
    }

    pub(crate) fn compressor_for(format: Format, codec: Codec) -> Compressor {
        match format {
            Format::SevenZ | Format::TarXz | Format::Xz => Compressor::Fixed("LZMA2"),
            Format::Gz => Compressor::Fixed("Deflate"),
            Format::TarBz2 | Format::Bz2 => Compressor::Fixed("bzip2"),
            Format::TarZst | Format::Zst => Compressor::Fixed("Zstandard"),
            Format::Rar => Compressor::Fixed("RAR"),
            Format::Zip => Compressor::Codec {
                codec,
                editable: true,
            },
            _ => Compressor::Codec {
                codec,
                editable: false,
            },
        }
    }

    pub(crate) fn set_codec(&mut self, codec: Codec) {
        self.state.codec = codec;
    }

    pub(crate) fn set_sevenz(&mut self, compression: arca_7z::Compression) {
        self.state.sevenz = compression;
    }

    /// The 7z methods this build writes.
    pub(crate) fn sevenz_methods() -> impl Iterator<Item = arca_7z::Compression> {
        arca_7z::Compression::ALL
            .into_iter()
            .filter(|c| c.available())
    }

    pub(crate) fn sevenz_name(&self, compression: arca_7z::Compression) -> &'static str {
        match compression {
            arca_7z::Compression::Store => self.s().codec_store,
            other => other.name(),
        }
    }

    pub(crate) fn set_level(&mut self, level: Level) {
        self.state.level = level;
    }

    pub(crate) fn set_notice(&mut self, notice: impl Into<String>, error: bool) {
        self.state.notice = notice.into();
        self.state.error = error;
    }

    pub(crate) fn update_settings<R>(&mut self, change: impl FnOnce(&mut Settings) -> R) -> R {
        let changed = change(&mut self.state.settings);
        self.save_settings();
        changed
    }

    /// Widths change on every frame of a drag and are written once it ends.
    pub(crate) fn set_column_width(&mut self, slot: usize, width: f32, persist: bool) {
        if let Some(stored) = self.state.settings.widths.get_mut(slot) {
            *stored = width;
        }
        if persist {
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        if let Err(error) = self.state.settings.save() {
            let notice = fill(
                self.s().settings_not_saved,
                &[("error", &error.to_string())],
            );
            self.set_notice(notice, true);
        }
    }

    pub(crate) fn set_create_format(&mut self, format: Format) {
        let suggested = |format| {
            (!self.state.pending_inputs.is_empty()).then(|| {
                quick_output(&self.state.pending_inputs, format)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
        };
        if let (Some(old), Some(new)) = (suggested(self.state.format), suggested(format)) {
            if old == self.state.output_name {
                self.state.output_name = new;
                self.state.format = format;
                self.state.hide_names &= hides_names(format);
                return;
            }
        }
        if !self.state.output_name.is_empty() {
            let path = Path::new(&self.state.output_name);
            let stem = archive_stem(path);
            self.state.output_name = path
                .with_file_name(format!("{stem}.{}", format.extension()))
                .to_string_lossy()
                .to_string();
        }
        self.state.format = format;
        if !hides_names(format) {
            self.state.hide_names = false;
        }
    }

    pub(crate) fn compression_job(&self) -> Option<Job> {
        let first = self.state.pending_inputs.first()?;
        let format = self.state.format;
        let typed = self.state.output_name.trim();
        let name = if typed.is_empty() {
            format!("archive.{}", format.extension())
        } else if !self.state.auto_extension
            || typed
                .to_ascii_lowercase()
                .ends_with(&format!(".{}", format.extension()))
        {
            typed.to_string()
        } else {
            Path::new(typed)
                .with_file_name(format!(
                    "{}.{}",
                    archive_stem(Path::new(typed)),
                    format.extension()
                ))
                .to_string_lossy()
                .to_string()
        };
        let password = (matches!(format, Format::Zip | Format::SevenZ | Format::Rar)
            && !self.state.add_password.is_empty())
        .then(|| self.state.add_password.clone());
        let volume = self.volume_size().ok()?;
        Some(Job::Compress {
            out: self
                .state
                .output_dir
                .clone()
                .unwrap_or_else(|| first.parent().unwrap_or(Path::new("")).to_path_buf())
                .join(name),
            inputs: self.state.pending_inputs.clone(),
            format,
            codec: self.state.codec,
            sevenz: self.state.sevenz,
            level: self.state.level,
            password,
            hide_names: hides_names(format) && self.state.hide_names,
            rar: match format {
                Format::Rar => self.state.rar,
                _ => Default::default(),
            },
            volume,
        })
    }
    pub(crate) fn select_all_visible(&mut self) {
        self.cancel_preview();
        for row in self.visible_rows().iter() {
            self.set_checked_projection(row, true);
        }
    }
    pub(crate) fn invert_visible(&mut self) {
        let rows = self.visible_rows();
        let values: Vec<bool> = rows.iter().map(|r| !self.is_checked(r)).collect();
        self.cancel_preview();
        for (r, v) in rows.iter().zip(values) {
            self.set_checked_projection(r, v);
        }
    }
    pub(crate) fn request_delete(&mut self) {
        if !self.can_change() {
            self.state.notice = self.cannot_change(Some(self.state.format));
            self.state.error = true;
            return;
        }
        let names = self.selected_names();
        if !names.is_empty() {
            self.state.confirm_delete = Some(names);
        }
    }
    pub(crate) fn confirm_delete(&mut self, yes: bool) {
        if let Some(names) = self.state.confirm_delete.take() {
            if yes {
                if let Some(archive) = self.state.archive.clone() {
                    self.run_job(Job::Delete {
                        archive,
                        names,
                        password: self.state.archive_password.clone(),
                    });
                } else if self.on_disk() {
                    let roots = self.selected_roots();
                    self.remove_on_disk(&roots, false);
                }
            }
        }
    }
    pub(crate) fn answer_drop(&mut self, choice: DropChoice) {
        if let Some(paths) = self.state.confirm_drop.take() {
            match choice {
                DropChoice::Open => {
                    if let Some(p) = paths.into_iter().next() {
                        self.open(p);
                    }
                }
                DropChoice::Add => self.add_files(paths),
                DropChoice::Cancel => {}
            }
        }
    }

    pub(crate) fn new(settings: Settings) -> Self {
        let format = Self::default_format(&settings);
        let (codec, level) = (settings.new_codec, settings.new_level);
        let into_subfolder = settings.into_subfolder;
        AppController {
            volumes: Vec::new(),
            volumes_at: None,
            volume_job: None,
            survey: Default::default(),
            survey_job: None,
            entries_gen: 0,
            rows: Default::default(),
            checksums: Default::default(),
            compare: Default::default(),
            benchmark: Default::default(),
            tabs: tabs::Tabs::new(format),
            state: AppState {
                view: View::Browse,
                settings,
                archive: None,
                entries: Vec::new(),
                channel: None,
                notice: String::new(),
                error: false,
                busy: false,
                listing: false,
                done_count: 0,
                total_count: 0,
                current_file: String::new(),
                started: None,
                format,
                codec,
                sevenz: arca_7z::Compression::Lzma2,
                level,
                into_subfolder,
                pending_inputs: Vec::new(),
                output_name: String::new(),
                output_dir: None,
                auto_extension: true,
                close_when_done: false,
                one_shot: false,
                title: String::new(),
                window_title: "Arca".to_string(),
                disk: None,
                origin: None,
                show_settings: false,
                tasks: Vec::new(),
                next_task: 0,
                waiting_on_password: None,
                password_wrong: false,
                password_notice: None,
                password_input: String::new(),
                add_password: String::new(),
                hide_names: false,
                rar: Default::default(),
                volume: VolumeChoice::None,
                volume_text: String::new(),
                archive_password: None,
                archive_bytes: None,
                reread_dir: None,
                reread_queued: None,
                history: vec![String::new()],
                here: 0,
                confirm_delete: None,
                clip_dir: None,
                cut_names: HashSet::new(),
                confirm_drop: None,
                renaming: None,
                asking_folder: false,
                undo: None,
                update: None,
                update_rx: None,
                update_check: UpdateCheck::Idle,
                asked_about_updates: false,
                subject: String::new(),
                overlay: false,
                stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                hold: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                viewing: None,
                picking_group: None,
                folders: tree::Folder::default(),
                last_click: None,
                cut_armed: None,
                cut_pending: None,
                show_shortcuts: false,
                show_update: false,
                quiet: false,
                saved: PasswordState::default(),
                comments: CommentState::default(),
                repair: RepairState::default(),
                browser: BrowserState::default(),
                preview: PreviewState::default(),
            },
        }
    }
    pub(crate) fn summary(&self) -> String {
        let s = self.s();
        if self.on_disk() {
            let rows = self.rows_for(
                &self.state.active_pane().directory,
                "",
                (SortColumn::Name, true),
                false,
                false,
            );
            let raw: u64 = rows
                .iter()
                .filter(|row| !row.is_dir)
                .map(|row| row.size)
                .sum();
            return format!(
                "{} {} \u{b7} {} {}",
                rows.len(),
                if rows.len() == 1 {
                    s.item_word
                } else {
                    s.items_word
                },
                human(raw),
                s.in_folder
            );
        }
        let n = self.state.entries.iter().filter(|e| !e.is_dir).count();
        let raw: u64 = self.state.entries.iter().map(|e| e.size).sum();
        let packed: u64 = match self.state.archive_bytes {
            Some(bytes) if whole_stream(self.state.format) => bytes,
            _ => self.state.entries.iter().map(|e| e.compressed_size).sum(),
        };
        // A plain .tar is a little larger than what it holds, and "-2% saved"
        // says nothing anybody wants to know.
        let ratio = if raw == 0 {
            0.0
        } else {
            ((1.0 - packed as f64 / raw as f64) * 100.0).max(0.0)
        };
        format!(
            "{n} {} \u{b7} {} {} \u{b7} {} {} \u{b7} {ratio:.1}% {}",
            s.files_word,
            human(raw),
            s.uncompressed_word,
            human(packed),
            s.in_archive,
            s.saved_word
        )
    }
    pub(crate) fn go_back(&mut self) {
        if self.can_go_back() {
            self.state.here -= 1;
            self.navigate_panes(self.state.history[self.state.here].clone());
        }
    }
    pub(crate) fn selected_roots(&self) -> Vec<String> {
        self.selection_roots(&self.state.active_pane().directory, |index| {
            self.state
                .active_pane()
                .checked
                .get(index)
                .copied()
                .unwrap_or(false)
        })
    }

    pub(crate) fn pane_selected_roots(&self, pane: usize) -> Vec<String> {
        if pane == self.state.browser.active {
            return self.selected_roots();
        }
        let Some(pane) = self.state.browser.panes.get(pane) else {
            return Vec::new();
        };
        self.selection_roots(&pane.directory, |index| pane.is_checked(index))
    }

    fn selection_roots(&self, directory: &str, checked: impl Fn(usize) -> bool) -> Vec<String> {
        let names: Vec<String> = self
            .state
            .entries
            .iter()
            .map(|e| e.name.replace('\\', "/"))
            .collect();
        // Whether everything under a prefix is ticked, worked out once per
        // prefix: the same ancestors come round again for every file in a
        // folder, and there can be thousands of them.
        let mut whole: HashMap<String, bool> = HashMap::new();
        let mut roots: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for (i, full) in names.iter().enumerate() {
            if !checked(i) {
                continue;
            }
            let trimmed = full.trim_end_matches('/');
            let mut root = trimmed.to_string();
            // Shortest ancestor first: the outermost folder that is ticked all
            // the way down is the one that was meant.
            let mut at = 0usize;
            while let Some(cut) = trimmed[at..].find('/') {
                at += cut + 1;
                let prefix = &trimmed[..at];
                if !self.flat() && prefix.len() <= directory.len() {
                    continue;
                }
                let all = *whole.entry(prefix.to_string()).or_insert_with(|| {
                    names
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| n.starts_with(prefix))
                        .all(|(j, _)| checked(j))
                });
                if all {
                    root = prefix.trim_end_matches('/').to_string();
                    break;
                }
            }
            if seen.insert(root.clone()) {
                roots.push(root);
            }
        }
        roots
    }

    // Ctrl+C and Ctrl+X. The clipboard carries paths, not archive entries, so
    // what is picked is extracted into a folder of its own under the temporary
    // directory first and those paths are what the shell is handed.
    //
    // A cut marks the rows and asks the shell to move rather than copy, which
    // is what empties the temporary folder afterwards. The entries leave the
    // archive only once that has happened; see `cut_landed`.
    pub(crate) fn clear_picked(&mut self) {
        self.cancel_preview();
        self.state
            .active_pane_mut()
            .checked
            .iter_mut()
            .for_each(|c| *c = false);
        self.state.active_pane_mut().cursor = None;
        // A row number means something else in the folder now on screen.
        self.state.last_click = None;
    }
    pub(crate) fn go_forward(&mut self) {
        if self.can_go_forward() {
            self.state.here += 1;
            self.navigate_panes(self.state.history[self.state.here].clone());
        }
    }
    fn cannot_change(&self, format: Option<Format>) -> String {
        let split = self
            .state
            .archive
            .as_deref()
            .is_some_and(arca_core::volumes::is_part);
        match format {
            _ if split => self.s().split_read_only.to_string(),
            Some(f) if !f.can_write() => f.read_only().to_string(),
            Some(f) if editable(f) => self.s().only_zip_can_change.to_string(),
            _ => self.s().only_archives_change.to_string(),
        }
    }

    fn cannot_run(&self, job: &Job, format: Option<Format>) -> String {
        let message = self.cannot_change(format);
        if matches!(job, Job::Comment { .. }) && message == self.s().only_zip_can_change {
            self.s().comment_only_zip.to_string()
        } else {
            message
        }
    }

    pub(crate) fn s(&self) -> &'static Strings {
        strings(self.state.settings.effective_lang())
    }
    // Whether taking the ticked entries out by name takes exactly what lands
    // on the disk: no entry left behind shares a ticked name, and no two
    // ticked ones land on one path, which a case-blind disk or a renamed
    // character would make them do.
    fn cut_lands_whole(&self, dir: &Path) -> bool {
        let mut named: HashMap<&str, usize> = HashMap::new();
        for entry in &self.state.entries {
            *named.entry(entry.name.as_str()).or_default() += 1;
        }
        let mut landing = HashSet::new();
        self.state
            .entries
            .iter()
            .zip(&self.state.active_pane().checked)
            .filter(|(_, &on)| on)
            .all(|(entry, _)| {
                named.get(entry.name.as_str()) == Some(&1)
                    && arca_core::safe_name(&entry.name).is_ok_and(|path| {
                        landing.insert(arca_core::extraction::claim_key(&dir.join(path)))
                    })
            })
    }

    fn picked_files(&self, dir: &Path) -> Vec<PathBuf> {
        self.state
            .entries
            .iter()
            .zip(&self.state.active_pane().checked)
            .filter(|(entry, &on)| on && !entry.is_dir)
            .filter_map(|(entry, _)| arca_core::safe_name(&entry.name).ok())
            .map(|path| dir.join(path))
            .collect()
    }

    pub(crate) fn selected_names(&self) -> Vec<String> {
        self.state
            .entries
            .iter()
            .zip(&self.state.active_pane().checked)
            .filter(|(_, &on)| on)
            .map(|(e, _)| e.name.clone())
            .collect()
    }

    // The top of what is ticked. A folder with every one of its entries ticked
    // stands for all of them, so a copy hands the clipboard one folder instead
    // of the fifteen hundred files inside it, and the Explorer pastes a folder
    // rather than a heap of loose files.
    /// Gives up on an archive still being read and goes back to where the
    /// window was. The reading thread is told to stop and whatever it still
    /// sends is not listened to.
    pub(crate) fn cancel_opening(&mut self) {
        if !self.state.listing {
            return;
        }
        self.state
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.state.channel = None;
        self.state.busy = false;
        self.state.listing = false;
        self.state.overlay = false;
        self.state.view = View::Browse;
        self.close_archive();
    }

    pub(crate) fn cancel_password(&mut self) {
        let was_job = matches!(self.state.waiting_on_password, Some(Pending::Extract(_)));
        let was_opening = matches!(self.state.waiting_on_password, Some(Pending::OpenArchive));
        self.state.waiting_on_password = None;
        self.forget_attempts();
        if was_opening && self.state.origin.is_some() && self.state.archive_password.is_none() {
            self.close_archive();
        }
        self.state.password_input.clear();
        self.state.password_wrong = false;
        self.state.reread_dir = None;
        // Only a job left the window on the running view with nothing running.
        if was_job {
            self.state.view = View::Browse;
        }
    }
    // The version kept for undo is a whole copy of the archive beside it, so
    // it goes as soon as the window stops offering to put it back. Unless the
    // archive itself is missing: a rewrite whose last rename failed leaves the
    // old version only there, and it is the one copy left.
    pub(crate) fn drop_undo(&mut self) {
        if let Some((archive, _)) = self.state.undo.take() {
            if archive.exists() {
                let _ = fs::remove_file(undo_path(&archive));
            }
        }
    }

    // Puts the archive back the way it was before the last change.
    //
    // A swap of two names, because the version before the change was moved
    // aside rather than thrown away. There is one step and no more: taking it
    // back leaves nothing to take back, and the sidecar goes with it.
    pub(crate) fn undo_last(&mut self) {
        if self.blocked() {
            return;
        }
        if let Some((archive, _)) = &self.state.undo {
            if let Some(tab) = self.tab_showing(archive) {
                self.switch_tab(tab);
            }
        }
        let Some((archive, word)) = self.state.undo.take() else {
            return;
        };
        let keep = undo_path(&archive);
        if !keep.exists() {
            return;
        }
        let pw = self.state.archive_password.clone();
        // One rename, which replaces the archive where there is one: removing
        // it first would lose it if the rename then failed, and would fail
        // outright when a rewrite left no archive behind.
        if let Err(e) = fs::rename(&keep, &archive) {
            self.state.notice = e.to_string();
            self.state.error = true;
            self.state.undo = Some((archive, word));
            return;
        }
        self.open_with_password(archive, pw);
    }

    // Offers to take a change back once it has landed. One that failed left
    // the archive as it was, and whatever was on offer before still holds;
    // except when it failed after the archive stepped aside, which leaves the
    // kept version as the only copy and putting it back as the way out.
    pub(crate) fn keep_undo(&mut self, undo: (PathBuf, &'static str), landed: bool) {
        let stranded = !undo.0.exists() && undo_path(&undo.0).exists();
        if !landed && !stranded {
            return;
        }
        // A change to the same archive replaced the kept version itself when
        // it stepped the archive aside; anything else would leave it orphaned.
        if self.state.undo.as_ref().map(|(archive, _)| archive) != Some(&undo.0) {
            self.drop_undo();
        }
        self.state.undo = Some(undo);
    }

    // Reads the names in the archive again under another code page.
    //
    // Only the person looking at it can know which one an unflagged zip was
    // written in, so it is a choice and not a guess, and the choice is
    // remembered.
    pub(crate) fn reread_names(&mut self, page: arca_zip::pages::Page) {
        self.state.settings.page = page;
        self.save_settings();
        for e in &mut self.state.entries {
            if e.utf8 {
                continue;
            }
            e.name = arca_zip::pages::decode(&e.raw_name, page);
            e.is_dir = e.name.ends_with('/') || e.name.ends_with('\\');
        }
        self.entries_changed();
        self.state.folders = tree::folders_of(&self.state.entries);
        self.clear_picked();
        self.state.active_pane_mut().cursor = None;
        self.state.active_pane_mut().directory.clear();
        self.state.history = vec![String::new()];
        self.state.here = 0;
        self.reset_browser_panes();
        self.state.notice = self.summary();
        self.state.error = false;
    }

    /// A fresh pair of flags for a job about to start, handed back so the
    /// worker and the window end up holding the same two.
    ///
    /// Fresh rather than lowered: a thread that was told to stop may still be
    /// on its way out, and it must not read the flag the next job is watching.
    pub(crate) fn fresh_flags(
        &mut self,
    ) -> (
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        self.state
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.state
            .hold
            .store(false, std::sync::atomic::Ordering::Relaxed);
        self.state.stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.state.hold = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        (self.state.stop.clone(), self.state.hold.clone())
    }

    /// Where a running job is shown: over the list it was started from, or as
    /// the whole window when it came from the Explorer and there is no list
    /// behind it to go back to.
    pub(crate) fn show_job(&mut self, verb: &str, subject: String, from_here: bool) {
        self.state.title = verb.to_string();
        self.state.subject = subject;
        self.state.overlay = matches!(self.state.view, View::Browse) && from_here;
        if !self.state.overlay {
            self.state.view = View::Running;
            self.state.window_title = if self.state.subject.is_empty() {
                "Arca".to_string()
            } else {
                format!("{} - {}", self.state.title, self.state.subject)
            };
        }
    }

    // Asks, once, whether there is a newer Arca.
    //
    // On a thread and without a word: something nobody asked for must not make
    // the window look busy. If the answer never comes -- no network, no reply,
    // a machine that says no -- nothing happens and nothing is said. There is
    // nothing here worth a complaint.
    pub(crate) fn ask_about_updates(&mut self) {
        if self.state.asked_about_updates || !self.state.settings.updates {
            return;
        }
        self.check_for_updates();
    }

    // The same question, asked now because somebody pressed the button.
    pub(crate) fn check_for_updates(&mut self) {
        if self.state.update_rx.is_some() {
            return;
        }
        self.state.asked_about_updates = true;
        self.state.update_check = UpdateCheck::Checking;
        let (tx, rx) = channel::<Result<Option<Release>, ()>>();
        self.state.update_rx = Some(rx);
        let api = match self.state.settings.channel {
            crate::settings::Channel::Stable => RELEASES_API,
            crate::settings::Channel::Preview => RELEASES_PREVIEW_API,
        };
        let running = VERSION.to_string();
        std::thread::spawn(move || {
            // GitHub turns away anything that does not name itself, and naming
            // the program and its version is what a user agent is for. Nothing
            // else is sent: no machine, no user, no archive.
            let agent = format!("Arca/{running}");
            let Ok(reply) = arca_net::get(api, &agent) else {
                let _ = tx.send(Err(()));
                return;
            };
            let answer = release_of(&reply)
                .ok_or(())
                .map(|release| newer(&running, &release.tag).then_some(release));
            let _ = tx.send(answer);
        });
    }

    // Takes the new version: gets the file for this machine, checks it
    // against the published sums and puts it in place.
    pub(crate) fn start_update(&mut self) {
        match self.state.update.clone() {
            Some(Release {
                tag,
                installer: Some(installer),
                sums: Some(sums),
                ..
            }) => self.run_job(Job::Update {
                tag,
                installer,
                sums,
            }),
            _ => {
                self.state.notice = self.s().update_failed.to_string();
                self.state.error = true;
            }
        }
    }

    pub(crate) fn open_release_page(&self) {
        let url = match &self.state.update {
            Some(release)
                if release
                    .tag
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) =>
            {
                format!(
                    "https://github.com/beyondhumane/arca/releases/tag/{}",
                    release.tag
                )
            }
            _ => RELEASES_PAGE.to_string(),
        };
        let _ = launch_with_system(Path::new(&url));
    }

    // Moves what was being carried into `target`, which is a folder's path or
    // the empty string for the root.
    //
    // One job for all of it. A move is a rename with a different folder in
    // front of it, and a rename is a rewrite of the whole archive: doing them
    // one at a time would rewrite it once per file.
    pub(crate) fn move_into(&mut self, roots: &[String], target: &str) {
        if self.on_disk() {
            self.move_on_disk(roots, target);
            return;
        }
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        let s = self.s();
        let mut moves: Vec<(String, String)> = Vec::new();
        for root in roots {
            let from = root.trim_end_matches('/').to_string();
            let leaf = from.rsplit('/').next().unwrap_or(&from).to_string();
            let to = format!("{target}{leaf}");
            // Already there, or into itself: nothing to do rather than a
            // rewrite that changes nothing.
            if from == to || to.starts_with(&format!("{from}/")) {
                continue;
            }
            moves.push((from, to));
        }
        if moves.is_empty() {
            return;
        }
        // Nothing in the destination may already answer to the name. The
        // archive would take it -- a zip can hold the same name twice -- and
        // what came out afterwards would be anybody's guess.
        let taken: HashSet<&str> = self
            .state
            .entries
            .iter()
            .map(|e| e.name.trim_end_matches('/'))
            .collect();
        if let Some((_, to)) = moves.iter().find(|(_, to)| taken.contains(to.as_str())) {
            let leaf = to.rsplit('/').next().unwrap_or(to);
            self.state.notice = fill(s.name_taken, &[("name", leaf)]);
            self.state.error = true;
            return;
        }
        self.run_job(Job::Move {
            archive,
            moves,
            password: self.state.archive_password.clone(),
        });
    }

    pub(crate) fn extract_here(&mut self) {
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        self.run_job(Job::Extract {
            archives: vec![archive],
            dest: if self.state.into_subfolder {
                Destination::Subfolder
            } else {
                Destination::Beside
            },
            password: self.state.archive_password.clone(),
        });
    }
    /// Everything under a folder picked, and nothing else.
    ///
    /// The tree points at folders the list may not be showing, so the pick is
    /// made from the path and not from a row on screen.
    pub(crate) fn pick_folder(&mut self, path: &str) {
        self.go_to(parent_of(&normalized_dir(path)));
        self.clear_picked();
        for i in entries_under(&self.state.entries, path) {
            self.state.active_pane_mut().checked[i] = true;
        }
    }

    pub(crate) fn set_checked(&mut self, row: &Row, value: bool) {
        // Nothing behind it, and its path is the folder above: ticking it would
        // pick everything in the archive up to and including where you came
        // from. Select all has to leave it alone.
        if row.up {
            return;
        }
        if !self.is_visible(row) {
            return;
        }
        self.cancel_preview();
        self.set_checked_projection(row, value);
    }

    pub(crate) fn select_only(&mut self, row: &Row) {
        self.cancel_preview();
        self.state.active_pane_mut().checked.fill(false);
        if !row.up && self.is_visible(row) {
            self.set_checked_projection(row, true);
        }
    }

    fn is_visible(&self, row: &Row) -> bool {
        self.visible_rows()
            .iter()
            .any(|r| r.path == row.path && r.entry == row.entry)
    }

    fn set_checked_projection(&mut self, row: &Row, value: bool) {
        if row.up {
            return;
        }
        match row.entry {
            Some(i) => {
                if let Some(on) = self.state.active_pane_mut().checked.get_mut(i) {
                    *on = value;
                }
            }
            None => {
                for i in entries_under(&self.state.entries, &row.path) {
                    self.state.active_pane_mut().checked[i] = value;
                }
            }
        }
    }

    // Double clicking a file pulls that one entry out to a temporary folder and
    // hands it to whatever the system opens it with. It runs on its own thread
    // because the entry can be large, and reports through the same progress
    // window as everything else.
    //
    // What is carried is the rows the drag picked up, not the selection: a row
    // dragged without being ticked first is the whole of what is meant. Each
    // file keeps its path from the folder its root sits in, so a dragged
    // folder lands as that folder.
    #[cfg(windows)]
    pub(crate) fn dragged_files(&self, roots: &[String]) -> Vec<(Entry, String)> {
        self.state
            .entries
            .iter()
            .filter(|e| !e.is_dir)
            .filter_map(|e| {
                let full = e.name.replace('\\', "/");
                let rel = roots.iter().find_map(|root| {
                    let root = root.trim_end_matches('/');
                    let inside = full == root || full.starts_with(&format!("{root}/"));
                    let parent = root.rfind('/').map_or(0, |at| at + 1);
                    inside.then(|| full[parent..].to_string())
                })?;
                Some((e.clone(), rel.replace('/', "\\")))
            })
            .filter(|(_, rel)| !rel.is_empty())
            .collect()
    }

    // Dragging rows out of the window. The window waits while the pointer is
    // carrying them, as any drag source does, and is free again at the drop.
    //
    // Nothing is extracted here. The shell is handed a list of names and sizes
    // and, after the drop, asks for one file at a time on a thread of its own
    // behind its own progress window, so a drag that is thought better of costs
    // nothing, and a drag of six gigabytes starts as fast as a drag of one file.
    pub(crate) fn go_to(&mut self, path: String) {
        self.navigate_panes(path);
        self.record_pane_history();
        self.refresh_disk_title();
        self.remember_folder();
    }

    pub(crate) fn remember(&mut self, path: &Path) {
        let text = path.to_string_lossy().to_string();
        self.state.settings.recent.retain(|p| *p != text);
        self.state.settings.recent.insert(0, text);
        self.state.settings.recent.truncate(10);
        self.save_settings();
    }
    pub(crate) fn spawn<F>(&mut self, total: usize, work: F)
    where
        F: FnOnce(&Sender<Message>) + Send + 'static,
    {
        let (tx, rx) = channel();
        self.state.channel = Some(rx);
        self.state.busy = true;
        self.state.quiet = false;
        self.state.error = false;
        self.state.done_count = 0;
        self.state.total_count = total;
        self.state.current_file.clear();
        self.state.started = Some(Instant::now());
        std::thread::spawn(move || {
            work(&tx);
        });
    }

    // The folders of the archive down the side, the way WinRAR and the Explorer
    // both offer one.
    //
    // It earns its place in a deep archive, where walking to a folder six
    // levels down and back is a dozen double clicks. Off by default: in a flat
    // archive it would be an empty column taking a fifth of the window.
    pub(crate) fn can_go_forward(&self) -> bool {
        self.state.here + 1 < self.state.history.len()
    }
    pub(crate) fn codec_name(&self, c: Codec) -> &'static str {
        let s = self.s();
        match c {
            Codec::Store => s.codec_store,
            Codec::Deflate => s.codec_deflate,
            Codec::Zstd => s.codec_zstd,
        }
    }
    /// Drags the selection out of the window. Nothing is extracted here: the
    /// shell is handed names and sizes, and once the drop has happened it asks
    /// for one entry at a time, which is extracted then, into a folder of this
    /// drag's own that goes when the drop is over. The drop gets a row in
    /// Operations like any other extraction.
    #[cfg(windows)]
    pub(crate) fn drag_out(&mut self, roots: &[String]) {
        if self.on_disk() {
            // Files that already exist go as themselves, the way the Explorer
            // drags them: nothing is walked or read here, and whoever takes the
            // drop copies or moves them with its own progress. The folder is
            // read again whatever the drag says it did: a move the shell carries
            // out itself reports no effect at all, so that the source does not
            // delete what has already gone.
            let paths = disk::drag_paths(roots);
            arca_drag::drag_files(&paths);
            self.dispatch(AppAction::Refresh);
            return;
        }
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        if detect(&archive) == Some(Format::SevenZ) {
            self.state.notice = self.s().sevenz_copy.to_string();
            return;
        }
        let picked = self.dragged_files(roots);
        if picked.is_empty() {
            return;
        }
        let items: Vec<arca_drag::Item> = picked
            .iter()
            .map(|(e, name)| arca_drag::Item {
                name: name.clone(),
                size: e.size,
                mtime: e.mtime,
            })
            .collect();
        let password = self.state.archive_password.clone();
        let entries: Vec<Entry> = picked.into_iter().map(|(e, _)| e).collect();
        let sizes: Vec<u64> = entries.iter().map(|e| e.size).collect();
        let total: u64 = sizes.iter().sum();
        let names: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let room = std::env::temp_dir()
            .join("Arca")
            .join(format!("drag-{stamp:x}"));
        let (pulled, taken) = channel::<Pulled>();
        let s = self.s();
        let leftover = room.clone();
        let task = Task::new(
            s.extracting,
            archive_stem(&archive),
            Box::new(move |tx, _, stop, _| {
                let outcome = follow_drop(&taken, &sizes, &stop, |done, i| {
                    let name = i.map(|i| names[i].clone()).unwrap_or_default();
                    tx.send(Message::Progress(done as usize, total as usize, name))
                        .is_ok()
                });
                // The shell may still be letting go of the last file it read.
                if fs::remove_dir_all(&leftover).is_err() && leftover.exists() {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    let _ = fs::remove_dir_all(&leftover);
                }
                let _ = tx.send(match outcome {
                    _ if stop.load(std::sync::atomic::Ordering::Relaxed) => {
                        Message::Failed(arca_core::Error::Cancelled.to_string())
                    }
                    Dropped::Taken(bytes) => {
                        Message::Done(fill(s.dragged_out, &[("size", &human(bytes))]))
                    }
                    Dropped::Failed(failed) => {
                        Message::Failed(fill(s.drag_out_failed, &[("n", &failed.to_string())]))
                    }
                    Dropped::Abandoned => Message::Failed(arca_core::Error::Cancelled.to_string()),
                });
            }),
        )
        .reading([archive.clone()])
        .total(total as usize);
        let (stop, hold) = (task.stop.clone(), task.hold.clone());
        let ended = {
            let pulled = pulled.clone();
            Box::new(move |through: bool| {
                let _ = pulled.send(Pulled::Ended(through));
            })
        };
        let deliver = Box::new(move |i: usize| {
            use std::sync::atomic::Ordering::Relaxed;
            let entry = entries.get(i).ok_or(arca_drag::Refused::Failed)?;
            let _ = pulled.send(Pulled::Taking(i));
            let gate = |_: usize, _: usize, _: &str| {
                while hold.load(Relaxed) && !stop.load(Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
                !stop.load(Relaxed)
            };
            let path = if gate(0, 0, "") {
                extract_one_into(&room, &archive, entry, password.as_deref(), &gate)
                    .map_err(|_| arca_drag::Refused::Failed)
            } else {
                Err(arca_drag::Refused::Cancelled)
            };
            let path = match path {
                Err(_) if stop.load(Relaxed) => Err(arca_drag::Refused::Cancelled),
                other => other,
            };
            let _ = pulled.send(Pulled::Took(i, path.is_ok()));
            path
        });
        if arca_drag::drag(items, deliver, ended) != arca_drag::Effect::None {
            let mut task = task;
            task.in_bytes = true;
            self.enqueue(task);
        }
    }

    #[cfg(not(windows))]
    pub(crate) fn drag_out(&mut self, _roots: &[String]) {}

    /// Takes back a cut that has not been pasted, as Esc does in the Explorer:
    /// the rows stop fading and a paste no longer takes the entries out. A cut
    /// still being extracted is stopped before it reaches the clipboard. Gives
    /// back the copies the clipboard was handed, so the window can let go of
    /// the clipboard if it still holds them.
    pub(crate) fn cancel_cut(&mut self) -> Option<Vec<PathBuf>> {
        if let Some((armed_by, _)) = &self.state.cut_armed {
            if let Some(task) = self.state.tasks.iter().find(|t| t.id == *armed_by) {
                task.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let cut = self
            .state
            .cut_pending
            .take()
            .or_else(|| self.state.cut_armed.take().map(|(_, cut)| cut))?;
        self.state.cut_names.clear();
        Some(cut.paths)
    }

    // Whether the cut waiting on a paste has had it.
    //
    // Windows never says. What it does instead, when the clipboard asked for a
    // move rather than a copy, is take the files out of the folder they were
    // handed over in, so their absence is the evidence, together with the
    // witness beside them still being there: a sweep of the temporary folder
    // takes that too. It is checked when the window gets the keyboard back,
    // because pasting somewhere else means having gone somewhere else first.
    //
    // Only all of them counts. A cut that is half gone is more likely to be a
    // paste still running than one that finished, and leaving the entries where
    // they are costs nothing: they will still be there next time. Every way
    // this can be wrong leaves the archive untouched, which is the side to be
    // wrong on when there is no undo.
    pub(crate) fn cut_landed(&mut self) {
        let Some(cut) = &self.state.cut_pending else {
            return;
        };
        if self.blocked() || self.state.archive.as_ref() != Some(&cut.archive) {
            return;
        }
        let gone = |path: &Path| {
            path.symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        };
        if !cut.paths.iter().all(|p| gone(p)) {
            return;
        }
        if gone(&cut.witness) || archive_seen(&cut.archive) != cut.seen {
            self.state.cut_pending = None;
            self.state.cut_names.clear();
            return;
        }
        let Some(cut) = self.state.cut_pending.take() else {
            return;
        };
        self.state.cut_names.clear();
        self.run_job(Job::Delete {
            archive: cut.archive,
            names: cut.names,
            password: self.state.archive_password.clone(),
        });
    }

    // What is picked, named the way it should land where it is dropped: the
    // folder on screen is the base, so dragging a folder out puts that folder
    // down rather than scattering what was inside it.
    /// The level as the box shows it: the number, with its name when it is
    /// one of the four named ones.
    pub(crate) fn level_name(&self, l: Level) -> String {
        let s = self.s();
        let name = match l {
            Level::STORE => Some(s.level_none),
            Level::FAST => Some(s.level_fast),
            Level::NORMAL => Some(s.level_normal),
            Level::BEST => Some(s.level_best),
            _ => None,
        };
        match name {
            Some(name) => format!("{l} \u{b7} {name}"),
            None => l.to_string(),
        }
    }
    pub(crate) fn can_go_back(&self) -> bool {
        self.state.here > 0
    }
    pub(crate) fn add_files(&mut self, inputs: Vec<PathBuf>) {
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        self.run_job(Job::Add {
            archive,
            inputs,
            dir: self.state.active_pane().directory.clone(),
            codec: self.state.codec,
            level: self.state.level,
            password: self.state.archive_password.clone(),
        });
    }

    // What a drop means depends on what the window is already showing. With
    // nothing open there is only one thing it can be, and that is what it has
    // always done: open it. With an archive open, dropping a file on it means
    // putting the file inside, which is what every other archiver does and what
    // opening a second archive over the first never was.
    //
    // The exception is dropping an archive onto an archive, which is honestly
    // both, so it asks instead of picking one and being wrong half the time.
    pub(crate) fn copy_to_clipboard(&mut self, cut: bool) {
        if !self.read_access(AppAction::Copy { cut }) {
            return;
        }
        let s: &'static Strings = self.s();
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        // Only some archives can have entries taken out of them in place; from
        // any other a cut could never finish, so it is a copy.
        let asked_cut = cut;
        let cut = cut && self.writable();
        let roots = self.selected_roots();
        if roots.is_empty() {
            return;
        }
        // A folder of its own per copy, so the paths already on the clipboard
        // never end up pointing at something a later copy overwrote.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp = match fs::canonicalize(std::env::temp_dir()) {
            Ok(path) => clipboard::shell_path(path),
            Err(error) => {
                self.state.notice = error.to_string();
                self.state.error = true;
                return;
            }
        };
        let dir = temp.join("Arca").join(format!("clip-{stamp:x}"));
        let previous = self.state.clip_dir.replace(dir.clone());
        let names = self.selected_names();
        let cut = cut && self.cut_lands_whole(&dir);
        let cut_kept = asked_cut && !cut && self.writable();
        let files: Vec<PathBuf> = if cut {
            self.picked_files(&dir)
        } else {
            Vec::new()
        };
        let witness = dir.with_extension("cut");
        // Before the old folder is thrown away further down: an earlier cut
        // still waiting was watching for those files to disappear, and this is
        // about to delete them itself.
        self.state.cut_armed = None;
        self.state.cut_pending = None;
        self.state.cut_names = if cut {
            names.iter().cloned().collect()
        } else {
            HashSet::new()
        };
        // Where each picked thing will land once extracted. Worked out here
        // rather than in the thread because it is also what a pending cut has
        // to watch, and not every archive can have entries taken out of it.
        let landed: Vec<PathBuf> = roots
            .iter()
            .filter_map(|r| arca_core::safe_name(r).ok())
            .map(|r| dir.join(r))
            .collect();
        let armed = (cut && detect(&archive).is_some_and(editable)).then(|| Cut {
            archive: archive.clone(),
            paths: landed.clone(),
            names,
            witness: witness.clone(),
            seen: archive_seen(&archive),
        });
        // One clipboard at a time: a later copy deletes the folder of the one
        // before it and takes the clipboard over, so it runs after it.
        let clipboard = temp.join("Arca").join("clipboard");

        let wanted = self.state.active_pane().checked.clone();
        let total = wanted.iter().filter(|b| **b).count();
        let bytes: u64 = self
            .state
            .entries
            .iter()
            .zip(&wanted)
            .filter(|(_, on)| **on)
            .map(|(e, _)| e.size)
            .sum();
        let quiet = copies_quietly(bytes);
        let ready = fill(s.on_clipboard, &[("n", &roots.len().to_string())]);
        let quiet = quiet && !cut_kept;
        let pw = self.state.archive_password.clone();
        self.state.close_when_done = false;
        let source = archive.clone();
        let verb = if cut { s.cut_word } else { s.copy_word };
        let mut task = Task::new(
            verb,
            archive_stem(&archive),
            Box::new(move |tx, _, stop, hold| {
                let notify = worker_notify(&tx, &stop, &hold);
                // A folder nobody has seen yet has nothing in it to overwrite, so
                // there is no question to put on screen.
                let ask = |_: &Path| Answer::Replace;
                let outcome = extract(&archive, &dir, &wanted, &notify, &ask, pw.as_deref())
                    .map_err(|e| e.to_string())
                    .and_then(|_| {
                        // A cut only stays one when every file it would take
                        // out of the archive is on the disk to be pasted. A
                        // link Windows would not make, or a file something
                        // took away as it was written, leaves it a copy.
                        let cut = cut && landed_whole(&files) && leave_witness(&witness).is_ok();
                        clipboard::set_files(&landed, cut).map(|()| cut)
                    });
                // Only once the new list is on the clipboard: until that moment the
                // old paths are still what a paste would reach for. A copy that
                // never got there takes its own half-filled folder with it.
                let stale = if outcome.is_ok() { previous } else { Some(dir) };
                if let Some(stale) = stale {
                    let _ = fs::remove_file(stale.with_extension("cut"));
                    let _ = fs::remove_dir_all(stale);
                }
                let _ = tx.send(match outcome {
                    // A small copy says nothing: copying somewhere else does not
                    // announce itself either, and an empty message hands the
                    // status bar back to the summary of what is open. A large one
                    // had a row in Operations, and the row says it is done.
                    Ok(true) => {
                        let _ = tx.send(Message::CutReady);
                        Message::Done(if quiet { String::new() } else { ready })
                    }
                    Ok(false) if cut || cut_kept => Message::Done(s.cut_kept_as_copy.to_string()),
                    Ok(false) => Message::Done(if quiet { String::new() } else { ready }),
                    Err(why) => Message::Failed(fill(s.clipboard_failed, &[("why", &why)])),
                });
            }),
        )
        .reading([source])
        .writing([clipboard])
        .total(total);
        task.quiet = quiet;
        let id = self.enqueue(task);
        self.state.cut_armed = armed.map(|cut| (id, cut));
    }

    pub(crate) fn open_file(&mut self, index: usize) {
        if self.on_disk() {
            self.open_disk_entry(index);
            return;
        }
        if !self.read_access(AppAction::OpenFile(index)) {
            return;
        }
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        let Some(entry) = self.state.entries.get(index).cloned() else {
            return;
        };
        if entry.is_dir {
            return;
        }
        let password = self.state.archive_password.clone();
        let s = self.s();
        self.state.close_when_done = false;
        let source = archive.clone();
        let subject = entry.name.clone();
        let task = Task::new(
            s.opening,
            subject,
            Box::new(move |tx, _, stop, hold| {
                let _ = tx.send(Message::Progress(0, 1, entry.name.clone()));
                let notify = worker_notify(&tx, &stop, &hold);
                let outcome =
                    extract_one(&archive, &entry, password.as_deref(), &notify).and_then(|path| {
                        let path = clipboard::shell_path(path);
                        if !notify(1, 1, &entry.name) {
                            return Err(arca_core::Error::Cancelled);
                        }
                        launch_with_system(&path).map(|()| path)
                    });
                let _ = tx.send(match outcome {
                    Ok(path) => Message::Done(fill(
                        s.opened_with_system,
                        &[("name", &path.display().to_string())],
                    )),
                    Err(e) => Message::Failed(e.to_string()),
                });
            }),
        )
        .reading([source])
        .total(1);
        self.enqueue(task);
    }

    // Everything the keyboard does to the list, in one place. `rows` is what is
    // on screen right now, which is what the arrows should walk: filtering or
    // changing folder changes the list under the cursor, so it is clamped here
    // rather than tracked separately.
    pub(crate) fn receive(&mut self) -> bool {
        self.poll_preview();
        // The answer about a newer version, if it ever came. Its own channel,
        // because it is not a job and must not make the window look busy.
        if let Some(rx) = &self.state.update_rx {
            match rx.try_recv() {
                Ok(Ok(found)) => {
                    self.state.update_check = if found.is_some() {
                        UpdateCheck::Found
                    } else {
                        UpdateCheck::Current
                    };
                    // The box with the notes comes up once, when a newer
                    // version is first heard of; after that the status bar
                    // keeps the offer.
                    self.state.show_update = found.is_some();
                    self.state.update = found;
                    self.state.update_rx = None;
                }
                Ok(Err(())) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.state.update_check = UpdateCheck::Failed;
                    self.state.update_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut close = false;
        let mut resume = None;
        let messages: Vec<_> = self
            .state
            .channel
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for m in messages {
            match m {
                Message::Listing(path, result, password) => {
                    if self.on_disk() {
                        continue;
                    }
                    self.state.busy = false;
                    self.state.listing = false;
                    self.state.overlay = false;
                    self.state.view = View::Browse;
                    close = true;
                    let (v, notices) = match result {
                        Ok(listing) => listing,
                        Err(error) => {
                            self.access_failed(Pending::OpenArchive, password.as_deref(), error);
                            continue;
                        }
                    };
                    if let Some(password) = password.as_deref() {
                        self.password_accepted(&Pending::OpenArchive, password);
                    }
                    self.state.archive_password = password;
                    self.state.waiting_on_password = None;
                    self.state.password_wrong = false;
                    self.forget_password_notice();
                    if v.iter().any(|e| e.encrypted) && self.state.archive_password.is_none() {
                        self.state.password_input.clear();
                        self.state.password_wrong = false;
                        self.state.archive_password = None;
                        self.state.waiting_on_password = Some(Pending::OpenArchive);
                    }
                    self.state.active_pane_mut().checked = vec![false; v.len()];
                    self.state.folders = tree::folders_of(&v);
                    self.state.entries = v;
                    self.entries_changed();
                    if let Some(f) = detect(&path) {
                        self.state.format = f;
                    }
                    self.state.archive_bytes = arca_core::volumes::open(&path)
                        .and_then(|source| Ok(source.len()?))
                        .ok();
                    // The name of what is open goes where every other
                    // program puts it, which frees a whole row above the
                    // list for nothing at all.
                    self.state.window_title = format!(
                        "{} - Arca{}",
                        path.file_name()
                            .map(|x| x.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        read_only_suffix(detect(&path))
                    );
                    // Opening clears the status line; one still standing here is
                    // the result of the job whose rewrite this listing reloads.
                    if !notices.is_empty() && self.state.notice.is_empty() {
                        self.state.notice = notices.join(" ");
                        self.state.error = false;
                    }
                    self.state.archive = Some(path);
                    let restore_dir = self.state.reread_dir.take();
                    self.state.history = vec![String::new()];
                    self.state.here = 0;
                    self.state.active_pane_mut().directory = restore_dir
                        .map(|dir| nearest_existing_dir(&self.state.entries, &dir))
                        .unwrap_or_default();
                    if !self.state.active_pane().directory.is_empty() {
                        self.state.history = vec![self.state.active_pane().directory.clone()];
                    }
                    self.reset_browser_panes();
                    self.state.busy = false;
                    close = true;
                }
                Message::AccessChecked(pending, password, result) => {
                    self.state.busy = false;
                    self.state.overlay = false;
                    close = true;
                    match result {
                        Ok(()) => {
                            self.forget_password_notice();
                            resume = Some((pending, password));
                        }
                        Err(error) => self.access_failed(pending, password.as_deref(), error),
                    }
                }
                Message::Progress(done, total, name) => {
                    self.state.done_count = done;
                    self.state.total_count = total;
                    self.state.current_file = name;
                }
                Message::Weak(archives, weak) => self.state.saved.note_weak(archives, weak),
                Message::Comments(path, comments) => {
                    self.state.comments.listed = comments.map(|c| (path, c));
                }
                // The rest is what a task says, and tasks have channels of
                // their own.
                Message::Repaired(..)
                | Message::Created(..)
                | Message::ConflictBetween(..)
                | Message::Conflict(..)
                | Message::Done(..)
                | Message::Failed(..)
                | Message::Downloaded(..)
                | Message::CutReady => {}
            }
        }
        if close {
            self.state.channel = None;
            self.state.quiet = false;
            if !self.state.entries.is_empty() && self.state.notice.is_empty() {
                self.state.notice = self.summary();
            }
        }
        let close_window = self.poll_tasks();
        self.poll_checksums();
        self.poll_compare();
        self.poll_bench();
        if let Some((pending, password)) = resume {
            self.resume_access(pending, password);
        }
        self.try_saved_passwords();
        close_window
    }
    pub(crate) fn paste_from_clipboard(&mut self) {
        let Some(archive) = self.state.archive.clone() else {
            return;
        };
        let here = fs::canonicalize(&archive).unwrap_or_else(|_| archive.clone());
        // Pasting the archive into itself would have the rewrite reading the
        // file it is replacing.
        let inputs: Vec<PathBuf> = clipboard::files()
            .into_iter()
            .filter(|p| fs::canonicalize(p).unwrap_or_else(|_| p.clone()) != here)
            .collect();
        if inputs.is_empty() {
            self.state.notice = self.s().clipboard_empty.to_string();
            self.state.error = true;
            return;
        }
        self.add_files(inputs);
    }

    // Files from anywhere outside into the folder the window is showing. Both
    // the paste and the drop end here so they cannot answer the same question
    // two different ways.
    /// The folder the visible rows are read against: a deep search lists what
    /// is underneath the folder you are in, so the folder shown beside a row is
    /// the part below here. Empty at the root and in the flat view, where a
    /// path is already read from the top.
    /// The flat view reads every entry from the top, which only means
    /// something inside an archive: on disk the entries are whatever folders
    /// happen to be cached, so the setting waits until an archive is open.
    pub(crate) fn flat(&self) -> bool {
        self.state.settings.flat && !self.on_disk()
    }

    pub(crate) fn row_root(&self) -> &str {
        if self.flat() || self.state.active_pane().filter.trim().is_empty() {
            ""
        } else {
            &self.state.active_pane().directory
        }
    }

    pub(crate) fn visible_rows(&self) -> std::rc::Rc<Vec<Row>> {
        self.rows_for(
            &self.state.active_pane().directory,
            &self.state.active_pane().filter,
            self.state.active_pane().order,
            self.flat(),
            !self.state.browser.columns,
        )
    }

    /// Every change to `state.entries` goes through here or is followed by
    /// it, so that rows built from the old ones are not shown again.
    pub(crate) fn entries_changed(&mut self) {
        self.entries_gen = self.entries_gen.wrapping_add(1);
    }

    fn row_cache(&self) -> std::cell::RefMut<'_, RowCache> {
        let stamp = (
            self.entries_gen,
            self.state.entries.as_ptr() as usize,
            self.state.entries.len(),
        );
        let mut cache = self.rows.borrow_mut();
        if cache.stamp != stamp {
            *cache = RowCache {
                stamp,
                ..RowCache::default()
            };
        }
        cache
    }

    pub(crate) fn rows_for(
        &self,
        directory: &str,
        filter: &str,
        order: (SortColumn, bool),
        flat: bool,
        up: bool,
    ) -> std::rc::Rc<Vec<Row>> {
        let filter = filter.trim().to_lowercase();
        let key: RowKey = (directory.to_string(), filter, order, flat, up);
        if let Some((_, rows)) = self.row_cache().slots.iter().find(|(k, _)| *k == key) {
            return rows.clone();
        }
        let rows = std::rc::Rc::new(self.build_rows(&key.0, &key.1, order, flat, up));
        let mut cache = self.row_cache();
        if cache.slots.len() >= ROW_SLOTS {
            cache.slots.remove(0);
        }
        cache.slots.push((key, rows.clone()));
        rows
    }

    /// The entries sorted by their name with forward slashes, so that the ones
    /// under a folder are one run that starts where its path would sort.
    fn name_index(&self) -> std::rc::Rc<Vec<(String, usize)>> {
        if let Some(index) = &self.row_cache().by_name {
            return index.clone();
        }
        let mut index: Vec<(String, usize)> = self
            .state
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (tree::normalized(e), i))
            .collect();
        index.sort_unstable();
        let index = std::rc::Rc::new(index);
        self.row_cache().by_name = Some(index.clone());
        index
    }

    fn build_rows(
        &self,
        directory: &str,
        filter: &str,
        order: (SortColumn, bool),
        flat: bool,
        up: bool,
    ) -> Vec<Row> {
        // A search reaches down through the folders, so it starts where you
        // are: from the root it still walks the whole archive, and inside a
        // folder it stays under that folder. The flat view is the same list
        // without a name to look for, and it always starts at the root.
        let mut rows = if !filter.is_empty() {
            search_under(
                &self.state.entries,
                if flat { "" } else { directory },
                filter,
            )
        } else if flat {
            self.state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| !e.is_dir)
                .map(|(i, e)| {
                    let full = e.name.replace('\\', "/");
                    Row {
                        // The leaf here and the folder in its own column, the
                        // way WinRAR splits them: a column of paths that all
                        // begin the same way is a column you read the end of.
                        label: full.rsplit('/').next().unwrap_or(&full).to_string(),
                        kind: kind_of(&full, false),
                        path: full,
                        is_dir: false,
                        entry: Some(i),
                        size: e.size,
                        packed: e.compressed_size,
                        method: e.method.name(),
                        encrypted: e.encrypted,
                        zipcrypto: e.zipcrypto,
                        count: 0,
                        mtime: e.mtime,
                        created: e.created,
                        accessed: e.accessed,
                        attributes: e.attributes,
                        crc32: e.crc32,
                        up: false,
                    }
                })
                .collect()
        } else {
            children_of(&self.state.entries, directory)
        };

        let (col, asc) = order;
        rows.sort_by(|x, y| {
            if x.is_dir != y.is_dir {
                return if x.is_dir {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
            let o = match col {
                // Folded a character at a time rather than through two new
                // strings. `to_lowercase()` here allocated twice per
                // comparison, which for fifteen hundred rows is some thirty
                // thousand allocations every time the list is built -- and the
                // list is built on every pointer move while a band is being
                // pulled.
                SortColumn::Name => x
                    .label
                    .chars()
                    .flat_map(char::to_lowercase)
                    .cmp(y.label.chars().flat_map(char::to_lowercase)),
                SortColumn::Size => x.size.cmp(&y.size),
                SortColumn::Packed => x.packed.cmp(&y.packed),
                SortColumn::Method => x.method.cmp(y.method),
                SortColumn::Saved => saved_of(x)
                    .partial_cmp(&saved_of(y))
                    .unwrap_or(std::cmp::Ordering::Equal),
                SortColumn::Modified => x.mtime.cmp(&y.mtime),
                SortColumn::Crc => x.crc32.cmp(&y.crc32),
                // By extension, which is what the type is worked out from:
                // sorting by the words themselves would need the shell asked
                // about every entry in the archive to answer one click.
                SortColumn::Type => arca_icons::cache_key(&x.label, x.is_dir)
                    .cmp(&arca_icons::cache_key(&y.label, y.is_dir)),
                SortColumn::Path => folder_of(&x.path).cmp(folder_of(&y.path)),
                SortColumn::Created => x.created.cmp(&y.created),
                SortColumn::Accessed => x.accessed.cmp(&y.accessed),
                SortColumn::Attributes => x.attributes.cmp(&y.attributes),
            };
            if asc {
                o
            } else {
                o.reverse()
            }
        });
        // Put on after the sort, because it belongs at the top whichever column
        // the list is held by and whichever way round.
        if up && !flat && filter.is_empty() && !directory.is_empty() {
            rows.insert(0, up_row(directory));
        }
        rows
    }
    pub(crate) fn rename_to(&mut self, rows: &[Row], path: &str, name: &str) {
        let Some(row) = rows.iter().find(|r| r.path == path) else {
            return;
        };
        // Against the name the entry is filed under, not the label, which
        // carries the folder a search found the row in.
        let trimmed = row.path.trim_end_matches('/');
        if name == trimmed.rsplit('/').next().unwrap_or(trimmed) {
            return;
        }
        let s = self.s();
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            self.state.notice = s.bad_name.to_string();
            self.state.error = true;
            return;
        }
        // Only against what is in this folder: the same name elsewhere in the
        // archive is somebody else's business.
        if rows
            .iter()
            .any(|r| r.path != path && r.label.eq_ignore_ascii_case(name))
        {
            self.state.notice = fill(s.name_taken, &[("name", name)]);
            self.state.error = true;
            return;
        }
        let to = rename_destination(path, name);
        let Some(archive) = self.state.archive.clone() else {
            if self.on_disk() {
                self.rename_on_disk(path, &to);
            }
            return;
        };
        self.run_job(Job::Rename {
            archive,
            from: path.to_string(),
            to,
            folder: row.is_dir,
            password: self.state.archive_password.clone(),
        });
    }

    // The rule between two columns, and the handle that moves it.
    //
    // The handle is a hand's width either side of the rule and only as tall as
    // the header, which is where every list of files on the machine puts it.
    // The table's own went from the header to the foot of the list, so six
    // columns meant six invisible strips down the length of it and a press
    // near any of them was a column edge rather than the start of a selection.
    // The rule is still drawn the whole way down: that is what tells you which
    // number belongs under which heading halfway down a page.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dropped(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.state.notice.clear();
        self.state.error = false;
        let open_first = |me: &mut Self, paths: Vec<PathBuf>| {
            if let Some(p) = paths.into_iter().next() {
                me.open(p);
            }
        };
        let Some(archive) = self.state.archive.clone() else {
            if self.on_disk() {
                self.dropped_on_disk(paths);
            } else {
                open_first(self, paths);
            }
            return;
        };
        let all_archives = paths.iter().all(|p| detect(p).is_some());
        // With an archive open that cannot be added to there is nothing to
        // weigh up: an archive opens, and anything else has to say why it
        // cannot go in rather than quietly do nothing.
        if !detect(&archive).is_some_and(editable) {
            if all_archives {
                open_first(self, paths);
            } else {
                self.state.notice = self.cannot_change(detect(&archive));
                self.state.error = true;
            }
            return;
        }
        if all_archives {
            self.state.confirm_drop = Some(paths);
            return;
        }
        self.add_files(paths);
    }

    pub(crate) fn view_entry(&mut self, index: usize) {
        if let Some(cursor) = self
            .visible_rows()
            .iter()
            .position(|row| !row.up && !row.is_dir && row.entry == Some(index))
        {
            self.set_pane_cursor(self.state.browser.active, Some(cursor));
        }
        if !self.read_access(AppAction::Preview(index)) {
            return;
        }
        self.request_preview(index);
    }

    // The file being looked at, in its own window over the list.
    pub(crate) fn open(&mut self, path: PathBuf) {
        self.open_with_password(path, None);
    }

    // A listing still on its way can be replaced by opening something else;
    // a mutation in flight cannot, or the archive would be swapped under it.
    pub(crate) fn open_with_password(&mut self, path: PathBuf, password: Option<String>) {
        if (self.state.busy && !self.state.listing) || self.archive_locked() {
            return;
        }
        if self.on_disk() {
            self.state.origin = Some(Origin {
                directory: self.state.active_pane().directory.clone(),
                path: String::new(),
            });
        }
        self.state.channel = None;
        self.state.waiting_on_password = None;
        self.forget_attempts();
        self.state.password_input.clear();
        self.state.password_wrong = false;
        self.state.reread_dir = None;
        self.state.entries.clear();
        self.entries_changed();
        self.state.active_pane_mut().checked.clear();
        self.state.folders = tree::Folder::default();
        self.state.active_pane_mut().directory.clear();
        self.state.history = vec![String::new()];
        self.state.here = 0;
        self.state.active_pane_mut().cursor = None;
        self.state.active_pane_mut().filter.clear();
        self.state.viewing = None;
        self.state.confirm_delete = None;
        self.state.confirm_drop = None;
        self.state.renaming = None;
        self.state.asking_folder = false;
        self.drop_undo();
        self.state.overlay = false;
        self.state.close_when_done = false;
        self.state.view = View::Browse;
        self.state.archive = Some(path.clone());
        if let Some(format) = detect(&path) {
            self.state.format = format;
        }
        self.state.window_title = format!(
            "{} - Arca",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        self.reset_browser_panes();
        self.state.archive_password = None;
        // Whatever was cut belonged to the listing being replaced, and so did
        // whatever the status bar was saying: the summary of the archive being
        // closed sat there over the one that had just opened.
        self.state.cut_names.clear();
        self.state.cut_armed = None;
        self.state.cut_pending = None;
        self.state.notice.clear();
        self.state.error = false;
        self.remember(&path);
        self.load_listing(path, password);
    }

    fn refresh(&mut self) {
        if self.blocked() {
            return;
        }
        if self.on_disk() {
            self.refresh_disk();
            return;
        }
        if let Some(path) = self.state.archive.clone() {
            let dir = self.state.active_pane().directory.clone();
            self.open_with_password(path, self.state.archive_password.clone());
            self.state.reread_dir = Some(dir);
        }
    }

    fn load_listing(&mut self, path: PathBuf, password: Option<String>) {
        self.cancel_preview();
        self.state.listing = true;
        self.show_job(self.s().opening, archive_stem(&path), true);
        let (stop, hold) = self.fresh_flags();
        let comment_label = self.s().archive_comment_word;
        let prove = self.state.saved.proving();
        self.spawn(0, move |tx| {
            let notify = worker_notify(tx, &stop, &hold);
            let result = listing(&path, password.as_deref(), &notify, comment_label)
                .and_then(|listed| match password.as_deref() {
                    Some(password) if prove => prove_password(&path, password).map(|()| listed),
                    _ => Ok(listed),
                })
                .map(|(entries, notices, comments)| {
                    let _ = tx.send(Message::Comments(path.clone(), comments));
                    (entries, notices)
                });
            let _ = tx.send(Message::Listing(path, result, password));
        });
    }

    pub(crate) fn run_job(&mut self, job: Job) {
        if self.blocked() {
            return;
        }
        let mutation = match &job {
            Job::Password { archive, .. }
            | Job::Delete { archive, .. }
            | Job::Rename { archive, .. }
            | Job::Move { archive, .. }
            | Job::NewFolder { archive, .. }
            | Job::Add { archive, .. }
            | Job::Comment { archive, .. } => Some(archive),
            _ => None,
        };
        if mutation.is_some_and(|archive| arca_core::volumes::is_part(archive)) {
            self.state.error = true;
            self.state.notice = self.s().split_read_only.into();
            return;
        }
        if !can_edit(&job) {
            self.state.error = true;
            self.state.notice = self.cannot_run(&job, mutation.and_then(|archive| detect(archive)));
            return;
        }
        let Some(mut job) = self.with_password(job) else {
            return;
        };
        if reread_target(&job, &self.state.active_pane().directory).is_some() {
            self.cancel_preview();
        }
        if let Job::Test {
            archive, password, ..
        } = &mut job
        {
            if password.is_none() && self.state.archive.as_ref() == Some(archive) {
                *password = self.state.archive_password.clone();
            }
        }
        if let Job::Extract { password, .. } | Job::Test { password, .. } = &job {
            let password = password.clone();
            self.authenticate(Pending::Extract(Box::new(job)), password);
            return;
        }
        self.run_authorized_job(job);
    }

    fn run_authorized_job(&mut self, job: Job) {
        if let Job::Password { archive, .. }
        | Job::Delete { archive, .. }
        | Job::Rename { archive, .. }
        | Job::Add { archive, .. }
        | Job::Move { archive, .. }
        | Job::NewFolder { archive, .. }
        | Job::Comment { archive, .. } = &job
        {
            if !can_edit(&job) {
                self.state.notice = self.cannot_run(&job, detect(archive));
                self.state.error = true;
                return;
            }
        }
        let s: &'static Strings = self.s();
        let stop_leaves_files = matches!(job, Job::Extract { .. });
        let verb = match &job {
            Job::Extract { .. } => s.extracting.to_string(),
            Job::Test { .. } => s.testing.to_string(),
            Job::Password { .. } => s.changing_password.to_string(),
            Job::Delete { .. } => s.deleting.to_string(),
            Job::Rename { .. } => s.renaming.to_string(),
            Job::CopyTo { .. } => s.copying_word.to_string(),
            Job::NewFolder { .. } => s.adding.to_string(),
            Job::Move { .. } => s.moving_word.to_string(),
            Job::Compress { .. } => s.compressing.to_string(),
            Job::Add { .. } => s.adding.to_string(),
            Job::Comment { .. } => s.commenting.to_string(),
            Job::Repair { .. } => s.repairing.to_string(),
            // The only verb with a hole in it: which version is coming down is
            // known to the job, not to the list of words.
            Job::Update { tag, .. } => fill(s.update_downloading, &[("version", tag)]),
        };
        // The download measures itself in bytes; everything else counts
        // entries.
        let in_bytes = matches!(job, Job::Update { .. });
        // Getting the new version is asked for from this window's menu; the
        // rest can come from the Explorer, and then there is no list behind it.
        let from_here = self.state.archive.is_some() || matches!(job, Job::Update { .. });
        self.show_job(&verb, subject_of(&job), from_here);
        // Only a window that was opened to do this one job goes away when it is
        // done. Started from the toolbar, finishing a job and closing the whole
        // program is indistinguishable from a crash.
        self.state.close_when_done = self.state.one_shot
            && !matches!(
                job,
                Job::Test { .. }
                    | Job::Password { .. }
                    | Job::Delete { .. }
                    | Job::Rename { .. }
                    | Job::CopyTo { .. }
                    | Job::NewFolder { .. }
                    | Job::Move { .. }
                    | Job::Add { .. }
                    | Job::Comment { .. }
                    | Job::Repair { .. }
            );
        // The file on disk is about to change, so the listing has to be redone.
        //
        // A window that leaves when the job ends has nothing to show, and
        // pointing it at the new archive would cancel its own departure: what
        // decides the window closes is still being on View::Running, and
        // rereading is what puts it back on View::Browse.
        let reread_after = if self.state.close_when_done {
            None
        } else {
            reread_target(&job, &self.state.active_pane().directory)
        };
        // The ones that build the archive again leave the old one beside it.
        // What is kept here is the word for the change, so that offering to
        // take it back can say what it would be taking back.
        let words = self.s();
        let undo = match &job {
            Job::Delete { archive, .. } => Some((archive.clone(), words.delete_word)),
            Job::Rename { archive, .. } => Some((archive.clone(), words.rename_word)),
            Job::Add { archive, .. } => Some((archive.clone(), words.add_to_archive)),
            Job::Password { archive, .. } => Some((archive.clone(), words.password_word)),
            Job::NewFolder { archive, .. } => Some((archive.clone(), words.new_folder)),
            Job::Move { archive, .. } => Some((archive.clone(), words.moving_word)),
            Job::Comment { archive, .. } => Some((archive.clone(), words.comment_word)),
            _ => None,
        };
        let (reads, writes, outputs) = touched_by(&job);
        let mut task = Task::new(
            verb,
            subject_of(&job),
            Box::new(move |tx, reply_rx, stop, hold| {
                let notify = worker_notify(&tx, &stop, &hold);
                // Getting the new version does not end in a text to read but
                // in a file to run, and running it closes Arca. That is why it
                // leaves by its own message and not by Done: who decides to
                // install is the window, not this thread.
                if let Job::Update {
                    installer, sums, ..
                } = &job
                {
                    let _ = tx.send(match download_update(installer, sums, s, &notify) {
                        Ok(path) => Message::Downloaded(path),
                        Err(text) => Message::Failed(text),
                    });
                    return;
                }
                let ask = conflict_asker(&tx, &reply_rx);
                let mut job = job;
                let created = if let Job::Compress {
                    out,
                    password,
                    format,
                    volume,
                    ..
                } = &mut job
                {
                    let output = if *format == Format::Rar {
                        new_only_output(out)
                    } else {
                        creation_output(out, *volume, &ask)
                    };
                    match output {
                        Ok(path) => *out = path,
                        Err(error) => {
                            let _ = tx.send(Message::Failed(error.to_string()));
                            return;
                        }
                    }
                    Some((out.clone(), *format, *volume, password.clone()))
                } else {
                    None
                };
                let repaired = match &job {
                    Job::Repair { out, password, .. } => Some((out.clone(), password.clone())),
                    _ => None,
                };
                let outcome = run_job_blocking(job, s, &notify, &ask);
                if outcome.is_ok() {
                    if let Some((out, format, volume, password)) = created {
                        let path = crate::archive_ops::created_first(&out, format, volume);
                        let _ = tx.send(Message::Created(path, password));
                    }
                }
                if let (Ok(text), Some((path, password))) = (&outcome, repaired) {
                    if path.exists() {
                        let _ = tx.send(Message::Repaired(path, password, text.clone()));
                    }
                }
                let _ = tx.send(match outcome {
                    Ok(text) => Message::Done(text),
                    Err(text) => Message::Failed(text),
                });
            }),
        )
        .reading(reads)
        .writing(writes)
        .filling(outputs);
        task.in_bytes = in_bytes;
        task.stop_leaves_files = stop_leaves_files;
        task.reread_after = reread_after;
        task.undo = undo;
        task.close_when_done = self.state.close_when_done;
        self.enqueue(task);
    }
    pub(crate) fn is_checked(&self, row: &Row) -> bool {
        self.row_is_checked(row, |i| {
            self.state
                .active_pane()
                .checked
                .get(i)
                .copied()
                .unwrap_or(false)
        })
    }

    fn row_is_checked(&self, row: &Row, selected: impl Fn(usize) -> bool) -> bool {
        // The way out of the folder is not a thing that can be picked.
        if row.up {
            return false;
        }
        match row.entry {
            Some(i) => selected(i),
            None => {
                let index = self.name_index();
                let start = index.partition_point(|(name, _)| name.as_str() < row.path.as_str());
                let mut under = index[start..]
                    .iter()
                    .take_while(|(name, _)| name.starts_with(&row.path))
                    .peekable();
                under.peek().is_some() && under.all(|(_, i)| selected(*i))
            }
        }
    }
}

/// The files a job reads, the ones it rewrites and the folders it fills,
/// which is what decides whether two jobs can run at the same time.
fn touched_by(job: &Job) -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
    match job {
        Job::Extract { archives, dest, .. } => {
            let folders = archives
                .iter()
                .map(|a| {
                    let base = a.parent().map(PathBuf::from).unwrap_or_default();
                    match dest {
                        Destination::Beside => base,
                        Destination::Subfolder => base.join(archive_stem(a)),
                    }
                })
                .collect();
            (archives.clone(), Vec::new(), folders)
        }
        Job::Test { archive, .. } => (vec![archive.clone()], Vec::new(), Vec::new()),
        Job::Password { archive, .. }
        | Job::Delete { archive, .. }
        | Job::Rename { archive, .. }
        | Job::Move { archive, .. }
        | Job::NewFolder { archive, .. }
        | Job::Add { archive, .. }
        | Job::Comment { archive, .. } => (Vec::new(), vec![archive.clone()], Vec::new()),
        Job::Repair { archive, out, .. } => (vec![archive.clone()], vec![out.clone()], Vec::new()),
        Job::CopyTo { archive, dest } => (vec![archive.clone()], vec![dest.clone()], Vec::new()),
        Job::Compress {
            out,
            inputs,
            format,
            volume,
            ..
        } => (
            inputs.clone(),
            vec![crate::archive_ops::created_first(out, *format, *volume)],
            Vec::new(),
        ),
        Job::Update { .. } => (Vec::new(), Vec::new(), Vec::new()),
    }
}

/// Where to look again once `job` has finished, the password the archive
/// carries by then, and the folder to restore after rereading it.
///
/// A job that rebuilds the archive leaves the window listing a file that is no
/// longer there. Every one of them belongs here; the jobs that only read
/// (testing, extracting) or write somewhere else (copying, downloading) do not.
///
/// Compressing is the odd one: nothing that was open changed, but what it wrote
/// is an archive and the window that asked for it has nothing else to show.
/// Opening it answers "where did it go", which is the question a window left
/// sitting on its own success is asking.
fn reread_target(job: &Job, current_dir: &str) -> Option<(PathBuf, Option<String>, String)> {
    match job {
        Job::Password { archive, new, .. } => {
            Some((archive.clone(), new.clone(), current_dir.to_string()))
        }
        Job::Delete {
            archive, password, ..
        }
        | Job::Add {
            archive, password, ..
        }
        | Job::NewFolder {
            archive, password, ..
        }
        | Job::Comment {
            archive, password, ..
        } => Some((archive.clone(), password.clone(), current_dir.to_string())),
        Job::Rename {
            archive,
            from,
            to,
            folder,
            password,
        } => Some((
            archive.clone(),
            password.clone(),
            renamed_dir(current_dir, from, to, *folder),
        )),
        Job::Move {
            archive,
            moves,
            password,
        } => Some((
            archive.clone(),
            password.clone(),
            moved_name(current_dir, moves),
        )),
        Job::Compress {
            out,
            password,
            format,
            volume,
            ..
        } => Some((
            crate::archive_ops::created_first(out, *format, *volume),
            password.clone(),
            String::new(),
        )),
        Job::Extract { .. }
        | Job::Test { .. }
        | Job::CopyTo { .. }
        | Job::Update { .. }
        | Job::Repair { .. } => None,
    }
}

/// Whether a new archive of `format` can hide its names behind the password.
pub(crate) fn hides_names(format: Format) -> bool {
    matches!(format, Format::SevenZ | Format::Rar)
}

fn renamed_dir(current_dir: &str, from: &str, to: &str, folder: bool) -> String {
    if !folder {
        return current_dir.to_string();
    }
    let current = normalized_dir(current_dir);
    let from = normalized_dir(from);
    if current == from || current.starts_with(&from) {
        return format!(
            "{}{rest}",
            normalized_dir(to),
            rest = &current[from.len()..]
        );
    }
    current
}

fn normalized_dir(dir: &str) -> String {
    let dir = dir.replace('\\', "/");
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    }
}

fn nearest_existing_dir(entries: &[arca_core::Entry], desired: &str) -> String {
    let mut dir = normalized_dir(desired);
    loop {
        if dir.is_empty() {
            return dir;
        }
        let prefix = dir.trim_end_matches('/');
        if entries.iter().any(|entry| {
            let name = entry.name.replace('\\', "/");
            (entry.is_dir && name.trim_end_matches('/') == prefix) || name.starts_with(&dir)
        }) {
            return dir;
        }
        dir = parent_of(&dir);
    }
}

#[cfg(test)]
mod reread_tests {
    use super::*;

    fn archive() -> PathBuf {
        PathBuf::from("a.zip")
    }

    /// Every job that rebuilds the archive has to ask for a reread. This is
    /// written against the job list rather than against one case, because the
    /// bug it is here for was a job quietly missing from the list.
    #[test]
    fn jobs_that_rewrite_the_archive_are_reread() {
        let rewrites = [
            Job::NewFolder {
                archive: archive(),
                name: "f/".into(),
                password: None,
            },
            Job::Move {
                archive: archive(),
                moves: vec![("a".into(), "b/a".into())],
                password: None,
            },
            Job::Delete {
                archive: archive(),
                names: vec!["a".into()],
                password: None,
            },
            Job::Rename {
                archive: archive(),
                from: "a".into(),
                to: "b".into(),
                folder: false,
                password: None,
            },
            Job::Comment {
                archive: archive(),
                entry: None,
                text: "note".into(),
                password: None,
            },
        ];
        // Named by position rather than by value: `Job` carries passwords in
        // the clear and must not learn to print itself.
        for (ix, job) in rewrites.iter().enumerate() {
            assert_eq!(
                reread_target(job, "").map(|(path, _, _)| path),
                Some(archive()),
                "job {ix} rewrites the archive and must be reread"
            );
        }
    }

    /// The password the archive carries afterwards is the new one, not the one
    /// it was opened with, or the reread would ask for a password that no
    /// longer opens it.
    #[test]
    fn a_password_job_is_reread_with_the_new_password() {
        let job = Job::Password {
            archive: archive(),
            current: Some("old".into()),
            new: Some("new".into()),
        };
        assert_eq!(
            reread_target(&job, "folder/"),
            Some((archive(), Some("new".to_string()), "folder/".to_string()))
        );
    }

    /// Reading an archive, or writing a different one, leaves the listing alone.
    #[test]
    fn jobs_that_leave_the_archive_alone_are_not_reread() {
        let job = Job::Test {
            archive: archive(),
            only: None,
            password: None,
        };
        assert!(reread_target(&job, "").is_none());
    }

    #[test]
    fn rewritten_archive_restores_the_folder_after_a_folder_rename() {
        assert_eq!(
            renamed_dir(
                "Projects/Big Ambitions/Levels/",
                "Projects/Big Ambitions/",
                "Projects/Renamed",
                true
            ),
            "Projects/Renamed/Levels/"
        );
        assert_eq!(
            renamed_dir(
                "Other/",
                "Projects/Big Ambitions/",
                "Projects/Renamed",
                true
            ),
            "Other/"
        );
    }

    #[test]
    fn rewritten_archive_restores_the_folder_after_a_move() {
        assert_eq!(
            moved_name("Old/Levels/", &[("Old".into(), "New/Old".into())]),
            "New/Old/Levels/"
        );
    }

    #[test]
    fn deleted_folder_restores_the_nearest_existing_parent() {
        let entries = vec![arca_core::Entry {
            name: "kept/file.txt".into(),
            size: 0,
            compressed_size: 0,
            method: arca_core::Method::Store,
            crc32: None,
            is_dir: false,
            mtime: None,
            created: None,
            accessed: None,
            attributes: 0,
            offset: 0,
            raw_name: Vec::new(),
            utf8: true,
            encrypted: false,
            zipcrypto: false,
            aes_strength: None,
        }];
        assert_eq!(nearest_existing_dir(&entries, "gone/child/"), "");
        assert_eq!(nearest_existing_dir(&entries, "kept/"), "kept/");
    }

    #[test]
    fn folder_rename_destination_is_a_sibling_not_a_child() {
        assert_eq!(rename_destination("Big Ambitions/", "Renamed"), "Renamed");
        assert_eq!(
            rename_destination("Projects/Big Ambitions/", "Renamed"),
            "Projects/Renamed"
        );
        assert_eq!(rename_destination("file.txt", "new.txt"), "new.txt");
    }
}

/// The password button asks before it writes.
///
/// It used to build the job with no new password in it and run it, so the one
/// thing the button could do was take a password off.
/// The add box is built up, not replaced, and a window nobody handed a job to
/// on the command line survives the job it was asked for.
///
/// Both of these were bugs: compressing from the toolbar closed the whole
/// program when it finished, and a second pass through the picker threw away
/// the first one, which is why a selection could never mix files and folders.
#[cfg(test)]
mod compress_tests {
    use super::*;

    #[test]
    fn picking_twice_keeps_both_picks_and_the_typed_name() {
        let mut controller = AppController::new(Settings::default());
        controller.prepare_compress(vec![PathBuf::from("/tmp/a.txt")]);
        let derived = controller.state.output_name.clone();
        assert!(!derived.is_empty());
        controller.state.output_name = "mine.zip".into();
        controller.prepare_compress(vec![
            PathBuf::from("/tmp/folder"),
            PathBuf::from("/tmp/a.txt"),
        ]);
        assert_eq!(
            controller.state.pending_inputs,
            vec![PathBuf::from("/tmp/a.txt"), PathBuf::from("/tmp/folder")]
        );
        assert_eq!(controller.state.output_name, "mine.zip");
    }

    #[test]
    fn opening_the_box_afresh_starts_from_nothing() {
        let mut controller = AppController::new(Settings::default());
        controller.prepare_compress(vec![PathBuf::from("/tmp/a.txt")]);
        controller.state.view = View::Browse;
        controller.prepare_compress(Vec::new());
        assert!(controller.state.pending_inputs.is_empty());
        assert!(controller.state.output_name.is_empty());
        assert!(matches!(controller.state.view, View::Add));
    }

    #[test]
    fn picking_again_preserves_the_creatable_format_and_options() {
        for format in AppController::create_formats() {
            let mut controller = AppController::new(Settings::default());
            controller.prepare_compress(Vec::new());
            controller.set_create_format(format);
            let output = format!("chosen.{}", format.extension());
            controller.state.output_name = output.clone();
            controller.state.level = Level::BEST;
            controller.state.add_password = "fixture-password".into();
            for input in ["a.txt", "folder"] {
                controller.dispatch(AppAction::PrepareCompress(vec![PathBuf::from(input)]));
                assert_eq!(controller.state.format, format);
                assert_eq!(controller.state.output_name, output);
                assert_eq!(controller.state.level, Level::BEST);
                assert_eq!(controller.state.add_password, "fixture-password");
                assert!(matches!(controller.compression_job(), Some(Job::Compress {
                    format: job_format, ..
                }) if job_format == format));
            }
            assert_eq!(controller.state.pending_inputs.len(), 2);
        }
    }

    #[test]
    fn new_archives_start_from_the_saved_defaults() {
        let settings = Settings::parse("new_format = 7z\nnew_codec = zstd\nnew_level = 1\n");
        let mut controller = AppController::new(settings);
        assert_eq!(controller.state.format, Format::SevenZ);
        assert_eq!(controller.state.codec, Codec::Zstd);
        assert_eq!(controller.state.level, Level::FAST);
        controller.state.format = Format::Iso;
        controller.prepare_compress(vec![PathBuf::from("a.txt")]);
        assert_eq!(controller.state.format, Format::SevenZ);
        assert_eq!(controller.state.output_name, "a.7z");
    }

    #[test]
    fn extracting_into_a_subfolder_is_remembered() {
        let controller = AppController::new(Settings::parse(
            "into_subfolder = yes
",
        ));
        assert!(controller.state.into_subfolder);
        let controller = AppController::new(Settings::default());
        assert!(!controller.state.into_subfolder);
    }

    #[test]
    fn non_creatable_formats_fall_back_to_zip() {
        let mut unsupported = vec![Format::Cbr, Format::Iso, Format::Cab, Format::Deb];
        if !cfg!(feature = "rar") {
            unsupported.push(Format::Rar);
        }
        for format in unsupported {
            let mut controller = AppController::new(Settings::default());
            controller.state.format = format;
            controller.prepare_compress(vec![PathBuf::from("a.txt")]);
            assert_eq!(controller.state.format, Format::Zip);
            assert_eq!(controller.state.output_name, "a.zip");
        }
    }

    #[test]
    fn a_window_opened_by_hand_stays_open_when_the_job_ends() {
        let mut by_hand = AppController::new(Settings::default());
        by_hand.run_job(compressing(None));
        assert!(!by_hand.state.close_when_done);

        let mut from_explorer = AppController::new(Settings::default());
        from_explorer.state.one_shot = true;
        from_explorer.run_job(compressing(None));
        assert!(from_explorer.state.close_when_done);
    }

    fn compressing(password: Option<String>) -> Job {
        Job::Compress {
            out: std::env::temp_dir().join("arca-close-test.zip"),
            inputs: vec![std::env::temp_dir().join("arca-close-test-input")],
            format: Format::Zip,
            codec: Codec::Deflate,
            sevenz: arca_7z::Compression::Lzma2,
            level: Level::NORMAL,
            password,
            hide_names: false,
            rar: Default::default(),
            volume: None,
        }
    }

    /// The archive that was just written is what the window then shows, with
    /// the password it was given so it does not turn round and ask for one it
    /// already knows.
    ///
    /// Without this the window sat on "Created ..." and an empty list, and the
    /// only way to see what had just been built was to go and open it by hand.
    #[test]
    fn the_new_archive_is_what_the_window_opens_next() {
        let mut controller = AppController::new(Settings::default());
        controller.run_job(compressing(Some("secret".into())));
        assert_eq!(
            controller.pending_reread(),
            Some((
                std::env::temp_dir().join("arca-close-test.zip"),
                Some("secret".to_string()),
                String::new(),
            ))
        );
    }

    /// The two halves have to agree: a window that is leaving must not be sent
    /// to the new archive, because arriving there is what would keep it. What
    /// closes the window is still being on `View::Running`, and a reread is
    /// exactly what puts it back on `View::Browse`.
    #[test]
    fn a_window_that_is_leaving_is_not_sent_to_the_new_archive() {
        let mut controller = AppController::new(Settings::default());
        controller.state.one_shot = true;
        controller.run_job(compressing(None));
        assert!(controller.state.close_when_done);
        assert!(controller.pending_reread().is_none());
    }
}

#[cfg(test)]
mod password_tests {
    use super::*;

    fn controller(encrypted: bool) -> AppController {
        let mut controller = AppController::new(Settings::default());
        controller.state.archive = Some(std::env::temp_dir().join("arca-password-test.zip"));
        controller.state.entries = vec![arca_core::Entry {
            name: "a.txt".into(),
            size: 0,
            compressed_size: 0,
            method: arca_core::Method::Store,
            crc32: None,
            is_dir: false,
            mtime: None,
            created: None,
            accessed: None,
            attributes: 0,
            offset: 0,
            raw_name: Vec::new(),
            utf8: true,
            encrypted,
            zipcrypto: false,
            aes_strength: None,
        }];
        controller.state.active_pane_mut().checked = vec![false];
        controller
    }

    #[test]
    fn a_new_password_attempt_takes_the_old_failure_off_the_status_bar() {
        let mut controller = controller(true);
        controller.access_failed(
            Pending::OpenArchive,
            Some("wrong"),
            arca_core::Error::BadPassword,
        );
        assert!(controller.state.password_wrong);
        assert!(!controller.state.notice.is_empty());
        assert!(matches!(
            controller.state.waiting_on_password,
            Some(Pending::OpenArchive)
        ));

        controller.submit_password("right".into());
        assert!(controller.state.notice.is_empty());
        assert!(!controller.state.error);
        assert!(controller.state.waiting_on_password.is_none());
    }

    #[test]
    fn a_plain_archive_is_asked_what_password_to_put_on_it() {
        let mut controller = controller(false);
        controller.begin_password_change();
        assert!(matches!(
            controller.state.waiting_on_password,
            Some(Pending::NewPassword(_))
        ));
        assert!(!controller.state.busy);
    }

    /// The password it already has does not answer the question of what it
    /// should have next, so the window stays up for the second one.
    #[test]
    fn a_locked_archive_is_asked_for_both_passwords() {
        let mut controller = controller(true);
        controller.begin_password_change();
        assert!(matches!(
            controller.state.waiting_on_password,
            Some(Pending::CurrentPassword(_))
        ));
        controller.submit_password("old".into());
        match &controller.state.waiting_on_password {
            Some(Pending::NewPassword(job)) => match &**job {
                Job::Password { current, new, .. } => {
                    assert_eq!(current.as_deref(), Some("old"));
                    assert!(new.is_none());
                }
                _ => panic!("the held job is the password one"),
            },
            _ => panic!("the new password is still to be asked for"),
        }
    }

    /// What is typed into the second window is the password the archive ends up
    /// with. `reread_after` carries it because the listing has to be reopened
    /// with it; an empty answer is the way to take the password off.
    #[test]
    fn the_answer_is_the_password_the_archive_ends_up_with() {
        for (given, expected) in [("new", Some("new".to_string())), ("", None)] {
            let mut controller = controller(false);
            controller.begin_password_change();
            controller.submit_password(given.into());
            assert_eq!(
                controller.pending_reread().map(|(_, password, _)| password),
                Some(expected),
                "password {given:?}"
            );
        }
    }
}

#[cfg(test)]
mod filter_tests {
    use super::*;

    fn entry(name: &str) -> arca_core::Entry {
        arca_core::Entry {
            raw_name: name.as_bytes().to_vec(),
            utf8: true,
            name: name.to_string(),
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
            encrypted: false,
            zipcrypto: false,
            aes_strength: None,
        }
    }

    fn searching(dir: &str, filter: &str) -> Vec<String> {
        let mut controller = AppController::new(Settings::default());
        controller.state.entries = vec![
            entry("Game/_CommonRedist/oalinst.exe"),
            entry("Game/_CommonRedist/dxwebsetup.exe"),
            entry("Game/_CommonRedist/DirectX/redist.txt"),
            entry("Game/Data/level.dat"),
            entry("Other/redistributable.bin"),
        ];
        controller.state.active_pane_mut().directory = dir.to_string();
        controller.state.active_pane_mut().filter = filter.to_string();
        controller
            .visible_rows()
            .iter()
            .cloned()
            .map(|r| r.label)
            .collect()
    }

    /// The folder a row sits in is not part of the name it is matched against:
    /// matching the whole path made a search for `redist` inside
    /// `_CommonRedist` answer with every file in the folder. Folders match on
    /// their own name too, and are answered with.
    #[test]
    fn a_search_matches_names_and_answers_with_folders_too() {
        assert_eq!(
            searching("", "redist"),
            vec![
                // The folder first, the way the list always sorts.
                "Game/_CommonRedist",
                "Game/_CommonRedist/DirectX/redist.txt",
                "Other/redistributable.bin",
            ]
        );
    }

    /// A hit is named by the path from the folder being searched down, so it
    /// says which folder it came out of without repeating the way back to the
    /// root of the archive.
    #[test]
    fn a_hit_is_named_from_the_folder_being_searched_down() {
        assert_eq!(
            searching("Game/_CommonRedist/", "redist"),
            vec!["DirectX/redist.txt"]
        );
    }

    /// From the root a search reaches the whole archive; from a folder it stays
    /// under that folder.
    #[test]
    fn a_search_is_deep_but_stays_under_the_folder_it_starts_in() {
        assert_eq!(
            searching("", "exe"),
            vec![
                "Game/_CommonRedist/dxwebsetup.exe",
                "Game/_CommonRedist/oalinst.exe",
            ]
        );
        assert_eq!(
            searching("Game/Data/", "exe"),
            Vec::<String>::new(),
            "a search inside one folder does not reach into another"
        );
    }
}

#[cfg(test)]
mod compressor_tests {
    use super::*;

    #[test]
    fn only_zip_lets_the_codec_be_picked() {
        let mut controller = AppController::new(Settings::default());
        for (format, expected) in [
            (
                Format::SevenZ,
                Compressor::SevenZ(arca_7z::Compression::Lzma2),
            ),
            (Format::TarXz, Compressor::Fixed("LZMA2")),
            (Format::Xz, Compressor::Fixed("LZMA2")),
            (Format::TarBz2, Compressor::Fixed("bzip2")),
            (Format::Zst, Compressor::Fixed("Zstandard")),
            (Format::Gz, Compressor::Fixed("Deflate")),
            (Format::Rar, Compressor::Fixed("RAR")),
            (
                Format::Zip,
                Compressor::Codec {
                    codec: Codec::Deflate,
                    editable: true,
                },
            ),
            (
                Format::TarGz,
                Compressor::Codec {
                    codec: Codec::Deflate,
                    editable: false,
                },
            ),
        ] {
            controller.state.format = format;
            assert_eq!(controller.compressor(), expected, "{format:?}");
        }
    }
}

fn landed_whole(files: &[PathBuf]) -> bool {
    files
        .iter()
        .all(|path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()))
}

fn archive_seen(archive: &Path) -> Option<(u64, std::time::SystemTime)> {
    let meta = fs::metadata(archive).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

// Dated 1980 so that anything sweeping the temporary folder by age takes it no
// later than the copies beside it, which carry the archive's own dates.
fn leave_witness(path: &Path) -> std::io::Result<()> {
    let file = fs::File::create(path)?;
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(315_532_800);
    let times = fs::FileTimes::new().set_modified(old).set_accessed(old);
    #[cfg(windows)]
    let times = std::os::windows::fs::FileTimesExt::set_created(times, old);
    file.set_times(times)
}
