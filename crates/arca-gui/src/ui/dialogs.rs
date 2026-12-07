use super::keymap::{Keymap, COMMANDS};
use super::theme::{hex, mono_font, palette_of, text_font, text_size};
use super::themes::{self, Theme};
use super::widgets::*;
use super::*;
use crate::settings::{FileIcons, TitleBar, TEXT_LEAST, TEXT_MOST};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as icon;

pub(super) const ARCHIVE_PASSWORD_FIELD: &str = "arca-archive-password";

pub(crate) fn dialog_width(kind: ModalKind, window: f32) -> f32 {
    let wanted: f32 = match kind {
        ModalKind::Settings => 1040.0,
        ModalKind::Shortcuts => 720.0,
        ModalKind::Search => 640.0,
        ModalKind::Add => 640.0,
        ModalKind::Conflict => 560.0,
        ModalKind::Update => 560.0,
        ModalKind::Checksums | ModalKind::Compare | ModalKind::Benchmark => 720.0,
        _ => 448.0,
    };
    wanted.min(window - 32.0).max(240.0)
}

pub(crate) fn dialog_max_height(window: f32) -> f32 {
    (window - 96.0).max(160.0)
}

type ShortcutRow = (Vec<String>, &'static str);

/// The keys that do not change, as the second column of the table shows them.
pub(crate) fn fixed_rows(s: &'static Strings) -> Vec<(&'static [&'static str], &'static str)> {
    vec![
        (&["ctrl-c"], s.copy_word),
        (&["ctrl-x"], s.cut_word),
        (&["ctrl-v"], s.paste_word),
        (&["ctrl-a"], s.select_all),
        (&["escape"], s.clear_selection),
        (&["space"], s.toggle_word),
        (&["+", "-"], s.select_group),
        (&["delete"], s.delete_word),
        (&["enter"], s.open_word),
        (&["backspace", "left"], s.up),
        (&["right"], s.enter_folder),
        (&["up", "down"], s.move_word),
        (&["home", "end"], s.move_word),
        (&["pageup", "pagedown"], s.move_word),
        (&["tab"], s.focus_word),
        (&["a"], s.jump_word),
        (&["ctrl-1", "ctrl-9"], s.go_to_tab),
        (&["ctrl-plus", "ctrl-minus", "ctrl-0"], s.text_size_title),
    ]
}

/// The table of keys: the commands with whatever keys they have now, then the
/// keys that cannot be changed.
pub(crate) fn shortcut_rows(map: &Keymap, s: &'static Strings) -> [Vec<ShortcutRow>; 2] {
    let commands = COMMANDS
        .iter()
        .enumerate()
        .filter(|(index, _)| !map.chords(*index).is_empty())
        .map(|(index, command)| {
            let keys = map
                .chords(index)
                .iter()
                .map(|chord| chord.label(s))
                .collect();
            (keys, command.label(s))
        })
        .collect();
    let fixed = fixed_rows(s)
        .into_iter()
        .map(|(keys, what)| {
            let keys = keys.iter().map(|key| shortcut_label(key, s)).collect();
            (keys, what)
        })
        .collect();
    [commands, fixed]
}

pub(crate) fn keystroke(spec: &str, mac: bool, s: &'static Strings) -> String {
    if spec.len() == 1 {
        return spec.to_uppercase();
    }
    let parts: Vec<String> = spec
        .split('-')
        .map(|part| match part {
            "ctrl" if mac => "\u{2318}".into(),
            "ctrl" => "Ctrl".into(),
            "alt" if mac => "\u{2325}".into(),
            "alt" => "Alt".into(),
            "shift" if mac => "\u{21e7}".into(),
            "shift" => s.key_shift.into(),
            "escape" => s.key_escape.into(),
            "delete" => s.key_delete.into(),
            "backspace" => s.key_backspace.into(),
            "enter" => s.key_enter.into(),
            "space" => s.key_space.into(),
            "tab" => s.key_tab.into(),
            "left" => "\u{2190}".into(),
            "right" => "\u{2192}".into(),
            "up" => "\u{2191}".into(),
            "down" => "\u{2193}".into(),
            "home" => s.key_home.into(),
            "end" => s.key_end.into(),
            "pageup" => s.key_page_up.into(),
            "pagedown" => s.key_page_down.into(),
            other => super::keymap::key_named(other)
                .filter(|key| key.symbol_or_name().chars().count() == 1)
                .map_or_else(
                    || other.to_uppercase(),
                    |key| key.symbol_or_name().to_string(),
                ),
        })
        .collect();
    parts.join(if mac { "" } else { "+" })
}

pub(crate) fn shortcut_label(spec: &str, s: &'static Strings) -> String {
    if spec.is_empty() {
        return String::new();
    }
    keystroke(spec, cfg!(target_os = "macos"), s)
}

fn shortcuts_table(ui: &mut egui::Ui, map: &Keymap, s: &'static Strings) {
    ui.columns(2, |columns| {
        for (column, rows) in columns.iter_mut().zip(shortcut_rows(map, s)) {
            egui::Grid::new(ui_id(column, "keys"))
                .num_columns(2)
                .min_col_width(120.0)
                .spacing([12.0, 6.0])
                .show(column, |ui| {
                    for (keys, what) in rows {
                        ui.horizontal(|ui| {
                            for key in keys {
                                kbd(ui, &key);
                            }
                        });
                        ui.label(what);
                        ui.end_row();
                    }
                });
        }
    });
}

pub(crate) fn section_words(section: SettingsSection, s: &'static Strings) -> Vec<&'static str> {
    match section {
        SettingsSection::General => vec![s.language, s.name_encoding, s.show_hidden],
        SettingsSection::Archives => vec![s.defaults_title, s.into_subfolder],
        SettingsSection::Passwords => vec![s.master_password, s.saved_title, s.try_without_asking],
        SettingsSection::Appearance => vec![
            s.theme,
            s.current_theme,
            s.library_section,
            s.add_theme,
            s.font_title,
            s.text_size_title,
            s.title_bar_title,
            s.motion_title,
            s.file_icons_title,
        ],
        SettingsSection::Views => vec![s.default_view, s.show_preview_panel, s.show_folder_tree],
        SettingsSection::Updates => vec![
            s.check_updates,
            s.update_status,
            s.check_now,
            s.channel_title,
            s.channel_preview,
        ],
        SettingsSection::Keybindings => vec![s.shortcuts_title, s.keys_change, s.keys_reset_all],
        SettingsSection::About => Vec::new(),
    }
}

fn ui_id(ui: &egui::Ui, salt: &str) -> egui::Id {
    ui.id().with(salt)
}

impl Shell {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let fade = egui::Id::new("arca-modal-fade");
        let Some(kind) = self.modal_kind() else {
            theme::forget(ctx, fade);
            return;
        };
        let width = dialog_width(kind, ctx.content_rect().width());
        let p = palette_of(ctx);
        let modal = egui::Modal::new(egui::Id::new(("arca-modal", kind as u8))).frame(
            egui::Frame::popup(&ctx.global_style())
                .fill(hex(p.surface))
                .stroke(egui::Stroke::new(1.0, theme::alpha(p.border, 0.8)))
                .corner_radius(9)
                .inner_margin(if matches!(kind, ModalKind::Settings | ModalKind::Search) {
                    0
                } else {
                    18
                }),
        );
        let tallest = dialog_max_height(ctx.content_rect().height());
        let measured = egui::Id::new(("arca-modal-content", kind as u8));
        let wanted = ctx
            .data(|data| data.get_temp::<f32>(measured))
            .unwrap_or(0.0)
            .min(tallest);
        let response = modal.show(ctx, |ui| {
            ui.multiply_opacity(theme::appear(ui.ctx(), fade));
            ui.set_width(width);
            if kind == ModalKind::Settings {
                ui.set_height((ctx.content_rect().height() - 64.0).clamp(320.0, 760.0));
                self.settings_dialog(ui);
                return;
            }
            if kind == ModalKind::Search {
                self.search_dialog(ui);
                return;
            }
            let pinned = if kind == ModalKind::Add {
                ui.spacing().interact_size.y + 20.0
            } else {
                0.0
            };
            let shown = egui::ScrollArea::vertical()
                .max_height(tallest - pinned)
                .min_scrolled_height((wanted - pinned).max(64.0))
                .auto_shrink([false, true])
                .show(ui, |ui| match kind {
                    ModalKind::Password => self.password_dialog(ui),
                    ModalKind::Conflict => self.conflict_dialog(ui),
                    ModalKind::Delete => self.delete_dialog(ui),
                    ModalKind::Drop => self.drop_dialog(ui),
                    ModalKind::Add => self.add_dialog(ui),
                    ModalKind::Settings | ModalKind::Search => {}
                    ModalKind::Shortcuts => {
                        let s = self.controller.s();
                        heading(ui, s.shortcuts_title);
                        ui.add_space(8.0);
                        shortcuts_table(ui, &self.keymap, s);
                    }
                    ModalKind::NewFolder | ModalKind::Mask | ModalKind::Label => {
                        self.name_dialog(ui, kind)
                    }
                    ModalKind::Format => self.format_dialog(ui),
                    ModalKind::Properties => self.properties_dialog(ui),
                    ModalKind::Checksums => self.checksums_dialog(ui),
                    ModalKind::Compare => self.compare_dialog(ui),
                    ModalKind::Update => self.update_dialog(ui),
                    ModalKind::Benchmark => self.bench_dialog(ui),
                    ModalKind::Comment => self.comment_dialog(ui),
                    ModalKind::Repaired => self.repaired_dialog(ui),
                });
            ui.ctx()
                .data_mut(|data| data.insert_temp(measured, shown.content_size.y));
            if kind == ModalKind::Add {
                self.add_footer(ui);
            }
        });
        if response.should_close() && self.modal_kind() == Some(kind) {
            self.cancel_modal(kind);
        }
    }

    pub(super) fn footer_buttons(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
        ui.add_space(12.0);
        let height = ui.spacing().interact_size.y + 8.0;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), height),
            egui::Layout::right_to_left(egui::Align::Center),
            add,
        );
    }

    pub(super) fn password_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let state = &self.controller.state;
        let setting = matches!(state.waiting_on_password, Some(Pending::NewPassword(_)));
        let opening = matches!(
            state.waiting_on_password,
            Some(Pending::Extract(_) | Pending::OpenArchive | Pending::Read(_))
        );
        let removable = setting && state.entries.iter().any(|entry| entry.encrypted);
        heading(
            ui,
            if setting {
                s.set_password
            } else {
                s.password_needed
            },
        );
        let (hint, warn) = if setting {
            (s.new_password, false)
        } else if state.password_wrong {
            if state.notice == s.password_or_corrupt {
                (s.password_or_corrupt, true)
            } else {
                (s.password_wrong, true)
            }
        } else {
            (s.password_hint, false)
        };
        ui.label(RichText::new(hint).color(hex(if warn { p.danger } else { p.muted })));
        ui.add_space(8.0);
        let mut value = self.controller.state.password_input.clone();
        let edit = super::widgets::field(ui, &mut value)
            .id(egui::Id::new(ARCHIVE_PASSWORD_FIELD))
            .password(true)
            .desired_width(f32::INFINITY);
        let field = super::widgets::secret_edit(ui, edit);
        super::widgets::named(&field, hint);
        // Read before the focus is handed back below: once the field has it
        // again, egui no longer counts it as lost and Enter would do nothing.
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
        if field.changed() {
            self.controller
                .dispatch(AppAction::SetPasswordInput(value.clone()));
        }
        let picked = opening.then(|| self.saved_password_rows(ui)).flatten();
        let mut submit = entered;
        let mut cancel = false;
        let mut remove = false;
        Self::footer_buttons(ui, |ui| {
            let label = if setting {
                s.set_password
            } else if opening {
                s.open_word
            } else {
                s.continue_word
            };
            submit |= primary_button(ui, label, true).clicked();
            if removable {
                remove = secondary_button(ui, s.remove_password, true).clicked();
            }
            cancel = secondary_button(ui, s.cancel, true).clicked();
        });
        if let Some(index) = picked {
            self.controller.use_offered(index);
        } else if remove {
            self.controller
                .dispatch(AppAction::SubmitPassword(String::new()));
        } else if submit {
            self.controller.dispatch(AppAction::SubmitPassword(value));
        } else if cancel {
            self.cancel_modal(ModalKind::Password);
        }
    }

    /// The name is taken where a file is going. Source and destination side
    /// by side with size and date, a new name to type, and overwrite, skip,
    /// rename or cancel, the way Dolphin asks; "apply to all" makes the
    /// answer stick for the rest of the run.
    fn conflict_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let Some((_, path)) = self.controller.conflict() else {
            return;
        };
        let path = path.to_string();
        let from = self.controller.conflict_from().map(str::to_string);
        let dest = std::path::Path::new(&path);
        let leaf = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        if self
            .conflict_name
            .as_ref()
            .is_none_or(|(key, _)| key != &path)
        {
            self.conflict_name = Some((path.clone(), suggested_name(dest)));
        }
        let p = palette_of(ui.ctx());
        heading(ui, s.conflict_title);
        ui.label(fill(s.will_overwrite, &[("name", &leaf)]));
        ui.add_space(10.0);
        let side = |ui: &mut egui::Ui, title: &str, path: Option<&str>| {
            ui.label(RichText::new(title).strong().color(hex(p.muted)));
            ui.add_space(4.0);
            let Some(path) = path else {
                ui.label(RichText::new(s.in_archive_word).color(hex(p.muted)));
                return;
            };
            let file = std::path::Path::new(path);
            let meta = std::fs::metadata(file).ok();
            let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
            let glyph = if is_dir { icon::FOLDER } else { icon::FILE };
            ui.horizontal(|ui| {
                ui.label(
                    super::theme::icon_text(glyph)
                        .size(28.0)
                        .color(hex(p.focus)),
                );
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(path)
                                .color(hex(p.muted))
                                .size(text_size(ui.style(), -2.0)),
                        )
                        .truncate(),
                    );
                    if let Some(meta) = &meta {
                        if !is_dir {
                            ui.label(format!(
                                "{}: {}",
                                s.col_size,
                                crate::model::human(meta.len())
                            ));
                        }
                        let mtime = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs() as i64);
                        ui.label(format!("{}: {}", s.col_modified, crate::model::when(mtime)));
                    }
                });
            });
        };
        ui.columns(2, |cols| {
            side(&mut cols[0], s.source_word, from.as_deref());
            side(&mut cols[1], s.destination_word, Some(&path));
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(s.new_name);
            if let Some((_, name)) = self.conflict_name.as_mut() {
                let wide = field(ui, name).desired_width(f32::INFINITY);
                super::widgets::named(&ui.add(wide), s.new_name);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            switch(ui, &mut self.conflict_all, s.apply_all);
            ui.label(s.apply_all);
        });
        ui.add_space(8.0);
        let all = self.conflict_all;
        let typed = self
            .conflict_name
            .as_ref()
            .map(|(_, name)| name.trim().to_string())
            .filter(|name| !name.is_empty());
        let mut answer = None;
        Self::footer_buttons(ui, |ui| {
            if primary_button(ui, s.overwrite_word, true).clicked() {
                answer = Some((
                    if all {
                        Answer::ReplaceAll
                    } else {
                        Answer::Replace
                    },
                    None,
                ));
            }
            if secondary_button(ui, s.no, true).clicked() {
                answer = Some((if all { Answer::SkipAll } else { Answer::Skip }, None));
            }
            if secondary_button(ui, s.rename_button, typed.is_some() || all).clicked() {
                answer = Some(if all {
                    (Answer::RenameAll, None)
                } else {
                    (Answer::Rename, typed.clone())
                });
            }
            if secondary_button(ui, s.cancel, true).clicked() {
                answer = Some((Answer::Cancel, None));
            }
        });
        if let Some((answer, name)) = answer {
            self.conflict_name = None;
            self.conflict_all = false;
            self.answer_conflict(answer, name);
        }
    }

    fn properties_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let Some(props) = &self.properties else {
            return;
        };
        let mut close = false;
        let mut go: Option<(std::path::PathBuf, bool)> = None;
        let mut copy = None;
        ui.horizontal(|ui| {
            let (badge, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(badge, 8, super::theme::alpha(p.focus, 0.16));
            ui.painter().text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                if props.is_dir {
                    icon::FOLDER
                } else {
                    icon::FILE
                },
                super::theme::icon_font(24.0),
                hex(p.link),
            );
            ui.add_space(6.0);
            // The button first, so that the name wraps in what is left of
            // the row instead of running under it.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if icon_button(ui, icon::X, s.close_word, true).clicked() {
                    close = true;
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&props.name)
                                .strong()
                                .size(text_size(ui.style(), 3.0)),
                        )
                        .wrap(),
                    );
                    let kind = if props.is_dir {
                        s.folder_word
                    } else {
                        s.file_word
                    };
                    ui.label(
                        RichText::new(kind)
                            .size(text_size(ui.style(), -1.0))
                            .color(hex(p.muted)),
                    );
                });
            });
        });
        ui.add_space(10.0);
        let at_least = |text: String| {
            if props.counting {
                "\u{2026}".to_string()
            } else if props.capped {
                format!("≥ {text}")
            } else {
                text
            }
        };
        let home = crate::controller::disk::home_dir();
        let location = props
            .path
            .parent()
            .map(|dir| match &home {
                Some(home) if dir.starts_with(home) => {
                    let rest = dir.strip_prefix(home).unwrap_or(dir);
                    if rest.as_os_str().is_empty() {
                        "~".to_string()
                    } else {
                        format!("~/{}", rest.display())
                    }
                }
                _ => dir.display().to_string(),
            })
            .unwrap_or_default();
        let yes_no = |on: bool| if on { s.yes_word } else { s.no_word };
        let mut rows: Vec<(&str, String)> = vec![
            (s.location_word, location),
            (s.col_size, at_least(crate::model::human(props.size))),
        ];
        if props.is_dir {
            rows.push((
                s.contains_word,
                at_least(fill(
                    s.files_and_folders,
                    &[
                        ("files", &props.files.to_string()),
                        ("folders", &props.folders.to_string()),
                    ],
                )),
            ));
        }
        if let Some(when) = props.modified {
            rows.push((s.col_modified, stamp(when)));
        }
        rows.push((s.hidden_word, yes_no(props.hidden).to_string()));
        rows.push((s.pinned_word, yes_no(props.pinned).to_string()));
        for (label, value) in rows {
            ui.horizontal(|ui| {
                ui.add_sized(
                    egui::vec2(110.0, 20.0),
                    egui::Label::new(
                        RichText::new(label.to_uppercase())
                            .size(text_size(ui.style(), -2.5))
                            .strong()
                            .extra_letter_spacing(0.8)
                            .color(hex(p.muted)),
                    )
                    .halign(egui::Align::LEFT),
                );
                ui.add(egui::Label::new(value).wrap());
            });
            ui.separator();
        }
        if let Some(mode) = props.mode {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(s.permissions_word.to_uppercase())
                        .size(text_size(ui.style(), -2.5))
                        .strong()
                        .extra_letter_spacing(0.8)
                        .color(hex(p.muted)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}   {mode:03o}", rwx(mode)))
                            .monospace()
                            .size(text_size(ui.style(), -1.0))
                            .color(hex(p.muted)),
                    );
                });
            });
            ui.add_space(4.0);
            for (who, name, shift) in [
                (s.owner_word, props.owner.as_str(), 6),
                (s.group_word, props.group.as_str(), 3),
                (s.others_word, "", 0),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        egui::vec2(80.0, 24.0),
                        egui::Label::new(who).halign(egui::Align::LEFT),
                    );
                    ui.label(
                        RichText::new(name)
                            .size(text_size(ui.style(), -1.0))
                            .color(hex(p.muted)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (bit, letter) in [(1u32, "x"), (2, "w"), (4, "r")] {
                            let on = (mode >> shift) & bit != 0;
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(26.0, 22.0), egui::Sense::hover());
                            let ink = if on { hex(p.link) } else { hex(p.muted) };
                            ui.painter().rect_stroke(
                                rect,
                                5,
                                egui::Stroke::new(
                                    1.0,
                                    if on { hex(p.focus) } else { hex(p.border) },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                if on { letter } else { "–" },
                                mono_font(ui.style(), -1.0),
                                ink,
                            );
                        }
                    });
                });
            }
        }
        Self::footer_buttons(ui, |ui| {
            if secondary_button(ui, s.copy_path, true).clicked() {
                copy = Some(props.path.display().to_string());
            }
            if primary_button(ui, s.open_word, true).clicked() {
                go = Some((props.path.clone(), props.is_dir));
            }
        });
        if let Some(text) = copy {
            self.copy_text(vec![text]);
        }
        if let Some((path, is_dir)) = go {
            self.properties = None;
            if is_dir {
                self.controller.dispatch(AppAction::Browse(path));
            } else {
                self.controller.dispatch(AppAction::Open(path));
            }
            return;
        }
        if close {
            self.properties = None;
        }
    }

    fn delete_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let names = self
            .controller
            .state
            .confirm_delete
            .clone()
            .unwrap_or_default();
        heading(ui, s.delete_word);
        ui.label(fill(s.confirm_delete, &[("n", &names.len().to_string())]));
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                for name in names.iter().take(50) {
                    ui.label(RichText::new(name).color(hex(p.muted)));
                }
            });
        let mut choice = None;
        Self::footer_buttons(ui, |ui| {
            if danger_button(ui, s.delete_word).clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                choice = Some(true);
            }
            if secondary_button(ui, s.cancel, true).clicked() {
                choice = Some(false);
            }
        });
        if let Some(choice) = choice {
            self.controller.dispatch(AppAction::ConfirmDelete(choice));
        }
    }

    fn drop_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let names: Vec<String> = self
            .controller
            .state
            .confirm_drop
            .iter()
            .flatten()
            .map(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string())
            })
            .collect();
        heading(ui, s.drop_title);
        ui.label(
            RichText::new(format!("{} {}", s.dropped_word, names.join(", "))).color(hex(p.muted)),
        );
        let mut choice = None;
        Self::footer_buttons(ui, |ui| {
            if primary_button(ui, s.open_word, true).clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                choice = Some(DropChoice::Open);
            }
            if secondary_button(ui, s.add_to_archive, true).clicked() {
                choice = Some(DropChoice::Add);
            }
            if secondary_button(ui, s.cancel, true).clicked() {
                choice = Some(DropChoice::Cancel);
            }
        });
        if let Some(choice) = choice {
            self.controller.dispatch(AppAction::AnswerDrop(choice));
        }
    }

    fn pickers(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let format = self.controller.state.settings.new_format;
        let codec = self.controller.state.settings.new_codec;
        let level = self.controller.state.settings.new_level;
        let (mut new_format, mut new_codec, mut new_level) = (format, codec, level);
        egui::Grid::new(ui.id().with("pickers"))
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label(s.format);
                egui::ComboBox::from_id_salt("format")
                    .selected_text(format.label())
                    .show_ui(ui, |ui| {
                        for candidate in AppController::create_formats() {
                            ui.selectable_value(&mut new_format, candidate, candidate.label());
                        }
                    });
                ui.end_row();
                ui.label(s.compressor);
                match AppController::compressor_for(format, codec) {
                    Compressor::Fixed(name) => {
                        ui.label(name);
                    }
                    Compressor::SevenZ(compression) => {
                        ui.label(self.controller.sevenz_name(compression));
                    }
                    Compressor::Codec { codec, editable } => {
                        let chosen = ui
                            .add_enabled_ui(editable, |ui| {
                                codec_combo(ui, &self.controller, "codec", codec, None)
                            })
                            .inner;
                        if let Some(codec) = chosen {
                            new_codec = codec;
                        }
                    }
                }
                ui.end_row();
                ui.label(s.level);
                egui::ComboBox::from_id_salt("level")
                    .selected_text(self.controller.level_name(level))
                    .show_ui(ui, |ui| {
                        for candidate in AppController::LEVEL_PRESETS {
                            ui.selectable_value(
                                &mut new_level,
                                candidate,
                                self.controller.level_name(candidate),
                            );
                        }
                    });
                ui.end_row();
            });
        if (new_format, new_codec, new_level) != (format, codec, level) {
            self.controller
                .set_archive_defaults(new_format, new_codec, new_level);
        }
    }

    /// The compress box, in the language of the settings pages: a header
    /// with the count and size, cards for the name, the place, the format
    /// and the password, and the content as a list with sizes.
    fn add_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let inputs = self.controller.state.pending_inputs.clone();
        let count = inputs.len();
        let facts = match &self.input_facts {
            Some((read_for, facts)) if *read_for == inputs => facts.clone(),
            _ => {
                let facts: super::InputFacts = std::rc::Rc::new(
                    inputs
                        .iter()
                        .map(|path| {
                            let meta = std::fs::metadata(path).ok();
                            let size = meta.as_ref().filter(|m| m.is_file()).map(|m| m.len());
                            (size, meta.is_some_and(|m| m.is_dir()))
                        })
                        .collect(),
                );
                self.input_facts = Some((inputs.clone(), facts.clone()));
                facts
            }
        };
        let sizes: Vec<Option<u64>> = facts.iter().map(|(size, _)| *size).collect();
        let total: u64 = sizes.iter().flatten().sum();
        ui.horizontal(|ui| {
            ui.label(
                super::theme::icon_text(icon::ARCHIVE)
                    .size(30.0)
                    .color(hex(p.focus)),
            );
            ui.add_space(4.0);
            ui.vertical(|ui| {
                heading(ui, s.compress_title);
                let summary = if total > 0 {
                    format!("{count} {} · {}", s.items_word, crate::model::human(total))
                } else {
                    format!("{count} {}", s.items_word)
                };
                ui.label(RichText::new(summary).color(hex(p.muted)));
            });
        });
        ui.add_space(12.0);

        let ext = format!(".{}", self.controller.state.format.extension());
        let auto_label = fill(s.auto_extension, &[("ext", &ext)]);
        let mut auto = self.controller.state.auto_extension;
        let mut auto_changed = false;
        card(ui, s.output_name, None, false, |ui| {
            let name = ui.add(
                super::widgets::field(ui, &mut self.controller.state.output_name)
                    .desired_width(f32::INFINITY),
            );
            super::widgets::named(&name, s.output_name);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                auto_changed = switch(ui, &mut auto, &auto_label).changed();
                ui.label(RichText::new(&auto_label).color(hex(p.muted)));
            });
        });
        if auto_changed {
            self.controller.state.auto_extension = auto;
        }
        let beside = inputs
            .first()
            .and_then(|path| path.parent())
            .map(|dir| dir.display().to_string())
            .unwrap_or_else(|| format!("/{}", self.controller.state.active_pane().directory));
        let mut place = self
            .controller
            .state
            .output_dir
            .as_ref()
            .map(|dir| dir.display().to_string())
            .unwrap_or_else(|| beside.clone());
        let mut browse = false;
        let mut typed = false;
        card(ui, s.save_in, None, false, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    browse = icon_button(ui, icon::FOLDER_OPEN, s.browse_word, true).clicked();
                    let field =
                        ui.add(super::widgets::field(ui, &mut place).desired_width(f32::INFINITY));
                    super::widgets::named(&field, s.save_in);
                    typed = field.changed();
                });
            });
        });
        if typed {
            let trimmed = place.trim();
            self.controller.state.output_dir = (!trimmed.is_empty() && trimmed != beside)
                .then(|| std::path::PathBuf::from(trimmed));
        }
        if browse {
            self.begin_dialog(DialogKind::PickOutputDir);
        }

        let format = self.controller.state.format;
        let mut chosen = format;
        card(ui, s.format, None, true, |ui| {
            egui::ComboBox::from_id_salt("compress-format")
                .selected_text(format.label())
                .width(200.0)
                .show_ui(ui, |ui| {
                    for candidate in AppController::create_formats() {
                        ui.selectable_value(&mut chosen, candidate, candidate.label());
                    }
                });
        });
        if chosen != format {
            self.controller.set_create_format(chosen);
        }
        let format = self.controller.state.format;
        let mut pick = None;
        let mut sevenz_pick = None;
        card(ui, s.col_method, None, true, |ui| {
            match self.controller.compressor() {
                Compressor::Fixed(name) => {
                    ui.label(RichText::new(name).color(hex(p.muted)));
                }
                Compressor::Codec {
                    codec,
                    editable: true,
                } => {
                    pick = codec_combo(ui, &self.controller, "compress-method", codec, Some(200.0));
                }
                Compressor::Codec { codec, .. } => {
                    ui.label(RichText::new(self.controller.codec_name(codec)).color(hex(p.muted)));
                }
                Compressor::SevenZ(compression) => {
                    sevenz_pick = sevenz_combo(ui, &self.controller, compression);
                }
            }
        });
        if let Some(codec) = pick {
            self.controller.set_codec(codec);
        }
        if let Some(compression) = sevenz_pick {
            self.controller.set_sevenz(compression);
        }
        let level = self.controller.state.level;
        let mut at = u32::from(level.get());
        let level_label = self.controller.level_name(level);
        let mut moved = false;
        card(ui, s.level, Some(&level_label), true, |ui| {
            // The card lays inline controls out right to left.
            ui.label(
                RichText::new(s.max_word)
                    .size(text_size(ui.style(), -1.0))
                    .color(hex(p.muted)),
            );
            ui.spacing_mut().slider_width = 220.0;
            moved = ui
                .add(
                    egui::Slider::new(&mut at, u32::from(Level::MIN)..=u32::from(Level::MAX))
                        .step_by(1.0)
                        .show_value(false),
                )
                .changed();
            ui.label(
                RichText::new(s.min_word)
                    .size(text_size(ui.style(), -1.0))
                    .color(hex(p.muted)),
            );
        });
        if moved {
            self.controller.set_level(Level::new(at as u8));
        }

        if matches!(format, Format::Zip | Format::SevenZ | Format::Rar) {
            let show = self.add_show_password;
            let mut toggle = false;
            let mut hide_names = self.controller.state.hide_names;
            let mut hide_changed = false;
            card(
                ui,
                s.password_word,
                Some(s.password_optional),
                false,
                |ui| {
                    ui.horizontal(|ui| {
                        let eye = if show { icon::EYE_SLASH } else { icon::EYE };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            toggle = icon_button(ui, eye, s.show_password_word, true).clicked();
                            let edit =
                                super::widgets::field(ui, &mut self.controller.state.add_password)
                                    .password(!show)
                                    .desired_width(f32::INFINITY);
                            let field = secret_edit(ui, edit);
                            super::widgets::named(&field, s.password_word);
                        });
                    });
                    if crate::controller::hides_names(format) {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            hide_changed = switch(ui, &mut hide_names, s.hide_names).changed();
                            ui.label(s.hide_names);
                        });
                    }
                },
            );
            if toggle {
                self.add_show_password = !show;
            }
            if hide_changed {
                self.controller.state.hide_names = hide_names;
            }
        }
        if format == Format::Rar {
            let mut rar = self.controller.state.rar;
            card(ui, s.rar_options, None, false, |ui| {
                ui.horizontal(|ui| {
                    switch(ui, &mut rar.solid, s.solid_archive);
                    ui.label(s.solid_archive);
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let mut on = rar.recovery.is_some();
                    if switch(ui, &mut on, s.recovery_record).changed() {
                        rar.recovery = on.then_some(3);
                    }
                    ui.label(s.recovery_record);
                    if let Some(percent) = rar.recovery.as_mut() {
                        let max = arca_rar::create_limits::MAX_RECOVERY_PERCENT;
                        ui.add(egui::DragValue::new(percent).range(1..=max).suffix(" %"));
                    }
                });
            });
            self.controller.state.rar = rar;
        }
        let mut choice = self.controller.state.volume;
        let custom = choice == crate::model::VolumeChoice::Custom;
        card(ui, s.split_word, None, true, |ui| {
            egui::ComboBox::from_id_salt("compress-volume")
                .selected_text(choice.label(s))
                .width(160.0)
                .show_ui(ui, |ui| {
                    for candidate in crate::model::VolumeChoice::ALL {
                        ui.selectable_value(&mut choice, candidate, candidate.label(s));
                    }
                });
            if custom {
                let size = ui.add(
                    super::widgets::field(ui, &mut self.controller.state.volume_text)
                        .hint_text("250m")
                        .desired_width(90.0),
                );
                super::widgets::named(&size, s.volume_custom);
            }
        });
        self.controller.state.volume = choice;
        if custom {
            let bad = !self.controller.state.volume_text.trim().is_empty()
                && self.controller.volume_size().is_err();
            let color = if bad { p.warning } else { p.muted };
            let hint = match format {
                Format::Rar => s.rar_volume_hint,
                _ => s.volume_hint,
            };
            ui.label(RichText::new(hint).small().color(hex(color)));
            ui.add_space(6.0);
        }
        if let Some(note) = self.controller.create_policy_note() {
            ui.label(RichText::new(note).small().color(hex(p.warning)));
            ui.add_space(6.0);
        }

        sides(
            ui,
            |ui| {
                ui.label(RichText::new(s.content_word).strong());
            },
            |ui| {
                if secondary_button(ui, s.remove_all, count > 0).clicked() {
                    self.controller.state.pending_inputs.clear();
                }
                ui.menu_button(format!("{}  {}", icon::PLUS, s.add_word), |ui| {
                    if menu_entry(ui, icon::FILE_PLUS, s.add_files_word, "", true).clicked() {
                        self.begin_dialog(DialogKind::PickInputs { folders: false });
                    }
                    if menu_entry(ui, icon::FOLDER_PLUS, s.add_folders_word, "", true).clicked() {
                        self.begin_dialog(DialogKind::PickInputs { folders: true });
                    }
                });
            },
        );
        ui.add_space(4.0);
        let mut remove = None;
        egui::Frame::new()
            .fill(super::theme::alpha(p.background, 0.55))
            .stroke(egui::Stroke::new(1.0, super::theme::alpha(p.border, 0.6)))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(96.0);
                if count == 0 {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(s.drop_inputs_here).color(hex(p.muted)));
                    });
                    return;
                }
                // The height of the remove button, the tallest thing in a row.
                let row_height = 28.0;
                egui::ScrollArea::vertical().max_height(180.0).show_rows(
                    ui,
                    row_height,
                    count,
                    |ui, shown| {
                        for (index, path) in inputs
                            .iter()
                            .enumerate()
                            .skip(shown.start)
                            .take(shown.len())
                        {
                            ui.horizontal(|ui| {
                                let is_dir = facts[index].1;
                                let glyph = if is_dir { icon::FOLDER } else { icon::FILE };
                                ui.label(
                                    super::theme::icon_text(glyph)
                                        .size(15.0)
                                        .color(hex(if is_dir { p.focus } else { p.muted })),
                                );
                                let name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| path.display().to_string());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(ui, icon::X, s.remove_input, true).clicked()
                                        {
                                            remove = Some(index);
                                        }
                                        let size = match sizes[index] {
                                            Some(bytes) => crate::model::human(bytes),
                                            None if is_dir => s.folder_word.to_string(),
                                            None => String::new(),
                                        };
                                        ui.label(RichText::new(size).color(hex(p.muted)));
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.add(egui::Label::new(name).truncate());
                                            },
                                        );
                                    },
                                );
                            });
                        }
                    },
                );
            });
        if let Some(index) = remove {
            self.controller.state.pending_inputs.remove(index);
        }
    }

    /// The compress box's buttons, outside the scrolling part so that
    /// they stay in reach however low the window is.
    fn add_footer(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let count = self.controller.state.pending_inputs.len();
        let mut start = false;
        let mut cancel = false;
        Self::footer_buttons(ui, |ui| {
            let ready = count > 0 && self.controller.volume_size().is_ok();
            start = primary_button(ui, s.compress_title, ready).clicked();
            cancel = secondary_button(ui, s.cancel, true).clicked();
        });
        if start {
            self.start_add();
        } else if cancel {
            self.cancel_modal(ModalKind::Add);
        }
    }

    /// The new-version box: what it is, what changed, and the two ways out.
    fn update_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let Some(release) = self.controller.state.update.clone() else {
            return;
        };
        let installed = crate::controller::VERSION.trim_start_matches('v');
        let available = release.tag.trim_start_matches('v');
        let mut close = false;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 8.0, theme::alpha(p.focus, 0.18));
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                icon::DOWNLOAD_SIMPLE,
                super::theme::icon_font(22.0),
                hex(p.focus),
            );
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = icon_button(ui, icon::X, s.cancel, true).clicked();
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    heading(ui, &fill(s.update_title, &[("version", available)]));
                    ui.label(
                        RichText::new(fill(
                            s.update_versions,
                            &[("installed", installed), ("available", available)],
                        ))
                        .size(text_size(ui.style(), -1.0))
                        .color(hex(p.muted)),
                    );
                });
            });
        });
        ui.add_space(14.0);
        section_title(ui, &fill(s.whats_new, &[("version", available)]));
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(theme::alpha(p.background, 0.55))
            .stroke(egui::Stroke::new(1.0, theme::alpha(p.border, 0.6)))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let notes = changelog_only(&release.notes);
                        if notes.trim().is_empty() {
                            ui.label(RichText::new(s.no_notes).color(hex(p.muted)));
                        } else {
                            release_notes(ui, &p, notes);
                        }
                    });
            });
        ui.add_space(10.0);
        if ui
            .link(RichText::new(s.view_release).color(hex(p.link)).underline())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.controller.open_release_page();
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(s.review_notes)
                .size(text_size(ui.style(), -1.0))
                .color(hex(p.muted)),
        );
        let label = s.download_update;
        let mut go = false;
        let mut cancel = false;
        Self::footer_buttons(ui, |ui| {
            go = primary_button(ui, label, true).clicked();
            cancel = secondary_button(ui, s.cancel, true).clicked();
        });
        if go {
            self.controller.state.show_update = false;
            self.controller.start_update();
        } else if cancel || close {
            self.controller.state.show_update = false;
        }
    }

    fn name_dialog(&mut self, ui: &mut egui::Ui, kind: ModalKind) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let (title, hint, confirm) = if kind == ModalKind::NewFolder {
            (s.new_folder, s.folder_name, s.new_folder)
        } else if kind == ModalKind::Label {
            (s.label_title, s.label_hint, s.label_title)
        } else if self.controller.state.picking_group.unwrap_or(true) {
            (s.select_group, s.mask_hint, s.start)
        } else {
            (s.deselect_group, s.mask_hint, s.start)
        };
        heading(ui, title);
        let description = if kind == ModalKind::NewFolder {
            format!("{hint}: /{}", self.controller.state.active_pane().directory)
        } else if kind == ModalKind::Label {
            let device = self.device_label.as_ref().map(|v| v.device.clone());
            format!("{hint} · {}", device.unwrap_or_default())
        } else {
            hint.to_string()
        };
        ui.label(RichText::new(description).color(hex(p.muted)));
        ui.add_space(6.0);
        let field =
            ui.add(super::widgets::field(ui, &mut self.name_value).desired_width(f32::INFINITY));
        super::widgets::named(&field, title);
        if self.focus_name {
            field.request_focus();
            self.focus_name = false;
        }
        let mut ok = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut cancel = false;
        Self::footer_buttons(ui, |ui| {
            ok |= primary_button(ui, confirm, true).clicked();
            cancel = secondary_button(ui, s.cancel, true).clicked();
        });
        if ok {
            self.confirm_name(kind);
        } else if cancel {
            self.cancel_modal(kind);
        }
    }

    fn format_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let Some((volume, mut fs, mut label)) = self.device_format.clone() else {
            return;
        };
        let name = volume.name(s.volume_word);
        heading(ui, &fill(s.format_title, &[("name", &name)]));
        ui.label(
            RichText::new(fill(
                s.format_warning,
                &[("name", &name), ("device", &volume.device)],
            ))
            .color(hex(p.danger)),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(s.filesystem_word).color(hex(p.muted)));
            egui::ComboBox::from_id_salt("arca-format-fs")
                .selected_text(crate::controller::disk::FORMATS[fs])
                .show_ui(ui, |ui| {
                    for (index, option) in crate::controller::disk::FORMATS.iter().enumerate() {
                        ui.selectable_value(&mut fs, index, *option);
                    }
                });
        });
        ui.add_space(4.0);
        ui.label(RichText::new(s.label_hint).color(hex(p.muted)));
        let field = ui.add(super::widgets::field(ui, &mut label).desired_width(f32::INFINITY));
        super::widgets::named(&field, s.label_hint);
        let mut go = false;
        let mut cancel = false;
        Self::footer_buttons(ui, |ui| {
            go = danger_button(ui, s.format_button).clicked();
            cancel = secondary_button(ui, s.cancel, true).clicked();
        });
        if go {
            self.device_format = None;
            self.controller.format_volume(
                &volume,
                crate::controller::disk::FORMATS[fs],
                label.trim(),
            );
        } else if cancel {
            self.device_format = None;
        } else {
            self.device_format = Some((volume, fs, label));
        }
    }

    fn settings_dialog(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let sections = [
            (SettingsSection::General, s.settings_general, icon::GEAR_SIX),
            (
                SettingsSection::Archives,
                s.settings_archives,
                icon::ARCHIVE,
            ),
            (SettingsSection::Passwords, s.settings_passwords, icon::KEY),
            (
                SettingsSection::Appearance,
                s.settings_appearance,
                icon::PALETTE,
            ),
            (SettingsSection::Views, s.settings_views, icon::SIDEBAR),
            (
                SettingsSection::Keybindings,
                s.shortcuts_title,
                icon::KEYBOARD,
            ),
            (
                SettingsSection::Updates,
                s.settings_updates,
                icon::ARROW_CIRCLE_DOWN,
            ),
            (SettingsSection::About, s.settings_about, icon::INFO),
        ];
        let query = self.settings_query.trim().to_lowercase();
        let matching: Vec<_> = sections
            .iter()
            .filter(|(section, label, _)| {
                query.is_empty()
                    || std::iter::once(*label)
                        .chain(section_words(*section, s))
                        .any(|word| word.to_lowercase().contains(&query))
            })
            .copied()
            .collect();
        if let Some((first, _, _)) = matching.first() {
            if !matching
                .iter()
                .any(|(section, _, _)| *section == self.settings_section)
            {
                self.settings_section = *first;
            }
        }
        let size = egui::vec2(ui.available_width(), ui.available_height());
        let (whole, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let compact = whole.width() < 700.0;
        let nav_width = if compact { 52.0 } else { 220.0 };
        let nav = egui::Rect::from_min_size(whole.min, egui::vec2(nav_width, whole.height()));
        ui.painter().rect_filled(
            nav,
            egui::CornerRadius {
                nw: 9,
                sw: 9,
                ne: 0,
                se: 0,
            },
            theme::alpha(p.background, 0.35),
        );
        ui.painter().vline(
            nav.right(),
            nav.y_range(),
            egui::Stroke::new(1.0, theme::alpha(p.border, 0.6)),
        );
        let inset = if compact {
            egui::vec2(8.0, 12.0)
        } else {
            egui::vec2(12.0, 18.0)
        };
        let mut rail = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(nav.shrink2(inset))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        rail.spacing_mut().item_spacing.y = 2.0;
        if compact {
            rail.menu_button(theme::icon_text(icon::MAGNIFYING_GLASS).size(16.0), |ui| {
                let field = ui.add(
                    super::widgets::field(ui, &mut self.settings_query)
                        .hint_text(s.settings_search)
                        .desired_width(200.0),
                );
                super::widgets::named(&field, s.settings_search);
            })
            .response
            .on_hover_text(s.settings_search);
        } else {
            let field = rail.add(
                super::widgets::field(ui, &mut self.settings_query)
                    .hint_text(format!("{}  {}", icon::MAGNIFYING_GLASS, s.settings_search))
                    .margin(egui::vec2(8.0, 5.0))
                    .desired_width(f32::INFINITY),
            );
            super::widgets::named(&field, s.settings_search);
        }
        rail.add_space(10.0);
        if matching.is_empty() && !compact {
            rail.label(RichText::new(s.settings_no_match).color(hex(p.muted)));
        }
        for (section, label, glyph) in &matching {
            let on = self.settings_section == *section;
            if nav_item(&mut rail, glyph, label, on, compact).clicked() {
                self.settings_section = *section;
            }
        }
        let page = egui::Rect::from_min_max(egui::pos2(nav.right() + 1.0, whole.top()), whole.max);
        let mut body = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(page)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let title = sections
            .iter()
            .find(|(section, _, _)| *section == self.settings_section)
            .map_or(s.settings, |(_, label, _)| *label);
        let bar = body
            .allocate_ui_with_layout(
                egui::vec2(page.width(), 44.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add_space(20.0);
                    let mut cancel = false;
                    sides(
                        ui,
                        |ui| {
                            ui.label(RichText::new(title).font(theme::display(15.0)).strong());
                        },
                        |ui| {
                            ui.add_space(8.0);
                            cancel = icon_button(ui, icon::X, s.cancel, true).clicked();
                        },
                    );
                    if cancel {
                        self.cancel_modal(ModalKind::Settings);
                    }
                },
            )
            .response
            .rect;
        body.painter().hline(
            page.x_range(),
            bar.bottom(),
            egui::Stroke::new(1.0, theme::alpha(p.border, 0.5)),
        );
        egui::ScrollArea::vertical()
            .id_salt("settings-page")
            .auto_shrink(false)
            .show(&mut body, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 24,
                        top: 18,
                        bottom: 26,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.settings_page(ui);
                    });
            });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        match self.settings_section {
            SettingsSection::General => self.settings_general(ui),
            SettingsSection::Archives => {
                section_title(ui, s.defaults_title);
                card(ui, s.defaults_title, None, false, |ui| self.pickers(ui));
                let mut on = self.controller.state.into_subfolder;
                card(ui, s.into_subfolder, Some(s.subfolder_hint), true, |ui| {
                    if switch(ui, &mut on, s.into_subfolder).changed() {
                        self.settings_activate(SettingsControl::Subfolder);
                    }
                });
            }
            SettingsSection::Passwords => self.settings_passwords(ui),
            SettingsSection::Appearance => self.settings_appearance(ui),
            SettingsSection::Views => self.settings_views(ui),
            SettingsSection::Keybindings => self.settings_keys(ui),
            SettingsSection::Updates => self.settings_updates(ui),
            SettingsSection::About => {
                egui::Frame::new()
                    .fill(theme::alpha(p.background, 0.55))
                    .stroke(egui::Stroke::new(1.0, theme::alpha(p.border, 0.6)))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Image::from_bytes(
                                    "bytes://arca-mark.svg",
                                    crate::assets::MARK,
                                )
                                .fit_to_exact_size(egui::Vec2::splat(56.0)),
                            );
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!("Arca {}", crate::controller::VERSION))
                                        .font(theme::display(18.0)),
                                );
                                ui.label(RichText::new(s.about_blurb).color(hex(p.muted)));
                            });
                        });
                    });
            }
        }
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        card(ui, s.language, Some(s.language_hint), false, |ui| {
            self.choices(ui, SettingsSection::General);
        });
        let page = self.controller.state.settings.page;
        let current = arca_zip::pages::Page::ALL
            .iter()
            .find(|(candidate, _, _)| *candidate == page)
            .map_or("", |(_, _, label)| *label);
        let mut chosen = page;
        card(ui, s.name_encoding, Some(s.encoding_hint), true, |ui| {
            egui::ComboBox::from_id_salt("settings-page")
                .selected_text(current)
                .width(200.0)
                .show_ui(ui, |ui| {
                    for (candidate, _, label) in arca_zip::pages::Page::ALL {
                        ui.selectable_value(&mut chosen, candidate, label);
                    }
                });
        });
        if chosen != page {
            self.controller.reread_names(chosen);
        }
        let mut hidden = self.controller.state.settings.show_hidden;
        card(ui, s.show_hidden, Some(s.hidden_hint), true, |ui| {
            if switch(ui, &mut hidden, s.show_hidden).changed() {
                self.controller.dispatch(AppAction::SetShowHidden(hidden));
            }
        });
    }

    fn settings_views(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let panes =
            self.controller.state.settings.browser_view == crate::settings::BrowserView::Panes;
        card(
            ui,
            s.default_view,
            Some(s.view_hint),
            false,
            |ui| match segmented(ui, &[(s.panes_view, panes), (s.details_view, !panes)]) {
                Some(0) if !panes => self.switch_view(crate::settings::BrowserView::Panes, false),
                Some(1) if panes => self.switch_view(
                    crate::settings::BrowserView::Details,
                    self.controller.state.settings.flat,
                ),
                _ => {}
            },
        );
        let mut peek = self.controller.state.settings.next_pane;
        let mut peek_changed = false;
        card(ui, s.next_pane, Some(s.next_pane_hint), true, |ui| {
            peek_changed = switch(ui, &mut peek, s.next_pane).changed();
        });
        if peek_changed {
            self.set_next_pane(peek);
        }
        let mut folder_peek = self.controller.state.settings.folder_peek;
        card(ui, s.folder_peek, Some(s.folder_peek_hint), true, |ui| {
            if switch(ui, &mut folder_peek, s.folder_peek).changed() {
                self.controller
                    .update_settings(|settings| settings.folder_peek = folder_peek);
            }
        });
        let mut pointer_focus = self.controller.state.settings.pointer_focus;
        card(
            ui,
            s.pointer_focus,
            Some(s.pointer_focus_hint),
            true,
            |ui| {
                if switch(ui, &mut pointer_focus, s.pointer_focus).changed() {
                    self.controller
                        .update_settings(|settings| settings.pointer_focus = pointer_focus);
                }
            },
        );
        for (label, hint, pick) in [
            (
                s.show_preview_panel,
                s.preview_hint,
                (|settings| &mut settings.preview_visible) as fn(&mut crate::Settings) -> &mut bool,
            ),
            (s.show_folder_tree, s.tree_hint, |settings| {
                &mut settings.folders
            }),
        ] {
            card(ui, label, Some(hint), true, |ui| {
                let mut on = *pick(&mut self.controller.state.settings);
                if switch(ui, &mut on, label).changed() {
                    self.controller
                        .update_settings(|settings| *pick(settings) = on);
                }
            });
        }
    }

    fn choices(&mut self, ui: &mut egui::Ui, section: SettingsSection) {
        let s = self.controller.s();
        let lang = self.controller.state.settings.lang;
        let theme = self.controller.state.settings.theme;
        let mut shown = Vec::new();
        for control in SettingsControl::ALL {
            let (owner, on, label) = match control {
                SettingsControl::LangSystem => {
                    (SettingsSection::General, lang.is_none(), s.theme_system)
                }
                SettingsControl::LangEn => (
                    SettingsSection::General,
                    lang == Some(Lang::En),
                    Lang::En.label(),
                ),
                SettingsControl::LangEs => (
                    SettingsSection::General,
                    lang == Some(Lang::Es),
                    Lang::Es.label(),
                ),
                SettingsControl::LangUk => (
                    SettingsSection::General,
                    lang == Some(Lang::Uk),
                    Lang::Uk.label(),
                ),
                SettingsControl::ThemeSystem => (
                    SettingsSection::Appearance,
                    theme == ThemePreference::System,
                    s.theme_system,
                ),
                SettingsControl::ThemeLight => (
                    SettingsSection::Appearance,
                    theme == ThemePreference::Light,
                    s.theme_light,
                ),
                SettingsControl::ThemeDark => (
                    SettingsSection::Appearance,
                    theme == ThemePreference::Dark,
                    s.theme_dark,
                ),
                SettingsControl::Updates | SettingsControl::Subfolder => continue,
            };
            if owner == section {
                shown.push((control, label, on));
            }
        }
        let labels: Vec<_> = shown.iter().map(|(_, label, on)| (*label, *on)).collect();
        if let Some(index) = segmented(ui, &labels) {
            let (control, _, on) = shown[index];
            if !on {
                self.settings_activate(control);
            }
        }
    }

    fn settings_appearance(&mut self, ui: &mut egui::Ui) {
        use crate::settings::FontChoice;
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let dark_now = ui.visuals().dark_mode;
        section_title(ui, s.theme_section);
        card(ui, s.theme, Some(s.theme_hint), false, |ui| {
            self.choices(ui, SettingsSection::Appearance);
        });
        let settings = &self.controller.state.settings;
        let current = if dark_now {
            settings.dark_theme.clone()
        } else {
            settings.light_theme.clone()
        };
        card(
            ui,
            s.current_theme,
            Some(s.current_theme_hint),
            true,
            |ui| {
                ui.label(egui::RichText::new(&current).strong());
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(66.0, 22.0), egui::Sense::hover());
                paint_swatch(ui, rect, p);
            },
        );

        ui.add_space(12.0);
        section_title(ui, s.library_section);
        ui.horizontal(|ui| {
            let field = ui.add(
                super::widgets::field(ui, &mut self.theme_query)
                    .hint_text(s.search_themes)
                    .background_color(hex(p.raised))
                    .desired_width(240.0),
            );
            super::widgets::named(&field, s.search_themes);
            let f = self.theme_filter;
            if let Some(i) = segmented(
                ui,
                &[
                    (s.filter_all, f == 0),
                    (s.kind_light, f == 1),
                    (s.kind_dark, f == 2),
                ],
            ) {
                self.theme_filter = i;
            }
        });
        ui.add_space(6.0);
        let query = self.theme_query.to_lowercase();
        let filter = self.theme_filter;
        let shown: Vec<Theme> = self
            .themes
            .iter()
            .filter(|t| match filter {
                1 => !t.dark,
                2 => t.dark,
                _ => true,
            })
            .filter(|t| t.name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        let clicks = self.theme_library(ui, &shown, dark_now);
        if clicks.add && self.theme_draft.is_none() {
            self.theme_error = None;
            self.theme_draft = Some(Theme {
                name: String::new(),
                dark: dark_now,
                palette: p,
                custom: true,
            });
        }
        let saved = self.theme_draft_editor(ui);
        if let Some(name) = clicks.remove {
            self.remove_theme(&name);
        }
        if let Some(t) = saved.or(clicks.pick) {
            self.apply_theme_choice(&t, dark_now);
        }
        if let Some(error) = &self.theme_error {
            ui.add_space(4.0);
            ui.colored_label(hex(p.danger), error);
        }

        ui.add_space(12.0);
        section_title(ui, s.text_section);
        let font = self.controller.state.settings.font.clone();
        let mut font_pick = None;
        let mut from_file = false;
        card(ui, s.font_title, Some(s.font_hint), false, |ui| {
            font_pick = segmented(
                ui,
                &[
                    ("Inter", font == FontChoice::Inter),
                    ("Sora", font == FontChoice::Sora),
                    ("Hack", font == FontChoice::Mono),
                    ("Ubuntu", font == FontChoice::Ubuntu),
                ],
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                from_file = secondary_button(ui, s.font_file, true).clicked();
                if let FontChoice::File(path) = &font {
                    ui.label(egui::RichText::new(path).small().color(hex(p.muted)));
                }
            });
        });
        let chosen = match font_pick {
            Some(0) => Some(FontChoice::Inter),
            Some(1) => Some(FontChoice::Sora),
            Some(2) => Some(FontChoice::Mono),
            Some(3) => Some(FontChoice::Ubuntu),
            _ if from_file => rfd::FileDialog::new()
                .add_filter("Fonts", &["ttf", "otf", "ttc"])
                .pick_file()
                .map(|path| FontChoice::File(path.to_string_lossy().into_owned())),
            _ => None,
        };
        let size = self.controller.state.settings.text_size;
        let mut size_step = None;
        let hint = fill(
            s.text_size_hint,
            &[
                ("least", &format!("{TEXT_LEAST:.0}")),
                ("most", &format!("{TEXT_MOST:.0}")),
            ],
        );
        card(ui, s.text_size_title, Some(&hint), true, |ui| {
            size_step = stepper(
                ui,
                &format!("{size:.0}"),
                size > TEXT_LEAST,
                size < TEXT_MOST,
            );
        });
        ui.add_space(12.0);
        section_title(ui, s.motion_section);
        let mut motion = self.controller.state.settings.motion;
        let mut motion_changed = false;
        card(ui, s.motion_title, Some(s.motion_hint), true, |ui| {
            motion_changed = switch(ui, &mut motion, s.motion_title).changed();
        });
        ui.add_space(12.0);
        section_title(ui, s.title_bar_title);
        let custom = self.controller.state.settings.title_bar == TitleBar::Custom;
        let mut bar_pick = None;
        card(ui, s.title_bar_title, Some(s.title_bar_hint), false, |ui| {
            bar_pick = segmented(
                ui,
                &[(s.title_bar_system, !custom), (s.title_bar_custom, custom)],
            );
        });
        ui.add_space(12.0);
        section_title(ui, s.file_icons_title);
        let system = self.controller.state.settings.file_icons == FileIcons::System;
        let mut icons_pick = None;
        card(
            ui,
            s.file_icons_title,
            Some(s.file_icons_hint),
            false,
            |ui| {
                icons_pick = segmented(
                    ui,
                    &[(s.title_bar_system, system), (s.title_bar_custom, !system)],
                );
            },
        );
        if chosen.is_none()
            && size_step.is_none()
            && !motion_changed
            && bar_pick.is_none()
            && icons_pick.is_none()
        {
            return;
        }
        self.controller.update_settings(|settings| {
            if let Some(font) = chosen {
                settings.font = font;
            }
            if let Some(step) = size_step {
                settings.text_size = (size + f32::from(step)).clamp(TEXT_LEAST, TEXT_MOST);
            }
            if motion_changed {
                settings.motion = motion;
            }
            if let Some(i) = bar_pick {
                settings.title_bar = if i == 0 {
                    TitleBar::System
                } else {
                    TitleBar::Custom
                };
            }
            if let Some(i) = icons_pick {
                settings.file_icons = if i == 0 {
                    FileIcons::System
                } else {
                    FileIcons::Arca
                };
            }
        });
    }

    fn theme_library(&self, ui: &mut egui::Ui, shown: &[Theme], dark_now: bool) -> LibraryClicks {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let settings = &self.controller.state.settings;
        let (dark_name, light_name) = (&settings.dark_theme, &settings.light_theme);
        let mut pick = None;
        let mut remove = None;
        let mut add = false;
        let folder = themes::folder()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        egui::Frame::new()
            .fill(theme::alpha(p.background, 0.55))
            .stroke(egui::Stroke::new(1.0, theme::alpha(p.border, 0.6)))
            .corner_radius(6)
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("theme-library")
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for t in shown {
                            let active = t.dark == dark_now
                                && &t.name == if t.dark { dark_name } else { light_name };
                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 40.0),
                                egui::Sense::click(),
                            );
                            let lit = ui
                                .ctx()
                                .animate_bool(response.id, response.hovered() || active);
                            let painter = ui.painter();
                            painter.rect_filled(
                                rect.shrink(1.0),
                                4,
                                theme::alpha(p.focus, 0.03 + 0.11 * lit),
                            );
                            let swatch = egui::Rect::from_min_size(
                                egui::pos2(rect.left() + 12.0, rect.center().y - 11.0),
                                egui::vec2(66.0, 22.0),
                            );
                            paint_swatch(ui, swatch, t.palette);
                            let painter = ui.painter();
                            painter.text(
                                egui::pos2(rect.left() + 92.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &t.name,
                                text_font(ui.style(), 0.0),
                                hex(if active { p.focus } else { p.text }),
                            );
                            let kind = if t.dark { s.kind_dark } else { s.kind_light };
                            painter.text(
                                egui::pos2(rect.right() - 16.0, rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                kind.to_uppercase(),
                                text_font(ui.style(), -2.5),
                                hex(p.muted),
                            );
                            if t.custom {
                                let bin = egui::Rect::from_center_size(
                                    egui::pos2(rect.right() - 76.0, rect.center().y),
                                    egui::vec2(24.0, 24.0),
                                );
                                let del = ui
                                    .interact(bin, response.id.with("delete"), egui::Sense::click())
                                    .on_hover_text(s.delete_word);
                                ui.painter().text(
                                    bin.center(),
                                    egui::Align2::CENTER_CENTER,
                                    egui_phosphor::regular::TRASH,
                                    theme::icon_font(14.0),
                                    hex(if del.hovered() { p.danger } else { p.muted }),
                                );
                                if del.clicked() {
                                    remove = Some(t.name.clone());
                                    continue;
                                }
                            }
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::RadioButton,
                                    true,
                                    active,
                                    &t.name,
                                )
                            });
                            if response.clicked() {
                                pick = Some(t.clone());
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    sides(
                        ui,
                        |ui| {
                            ui.label(
                                egui::RichText::new(fill(s.custom_themes_in, &[("path", &folder)]))
                                    .small()
                                    .color(hex(p.muted)),
                            );
                        },
                        |ui| {
                            add = secondary_button(ui, &format!("+  {}", s.add_theme), true)
                                .clicked();
                        },
                    );
                });
            });
        LibraryClicks { pick, remove, add }
    }

    fn theme_draft_editor(&mut self, ui: &mut egui::Ui) -> Option<Theme> {
        let mut draft = self.theme_draft.take()?;
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let mut keep = true;
        let mut save = false;
        ui.add_space(8.0);
        egui::Frame::new()
            .fill(theme::alpha(p.background, 0.55))
            .stroke(egui::Stroke::new(1.0, theme::alpha(p.border, 0.6)))
            .corner_radius(6)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(s.add_theme).strong());
                ui.add_space(4.0);
                let field = ui.add(
                    super::widgets::field(ui, &mut draft.name)
                        .hint_text(s.theme_name)
                        .desired_width(f32::INFINITY),
                );
                super::widgets::named(&field, s.theme_name);
                ui.add_space(4.0);
                if let Some(i) = segmented(
                    ui,
                    &[(s.kind_dark, draft.dark), (s.kind_light, !draft.dark)],
                ) {
                    draft.dark = i == 0;
                }
                ui.add_space(6.0);
                let per_column = theme::Palette::KEYS.len().div_ceil(3);
                ui.columns(3, |columns| {
                    for (i, key) in theme::Palette::KEYS.iter().enumerate() {
                        let ui = &mut columns[i / per_column];
                        let Some(slot) = draft.palette.slot(key) else {
                            continue;
                        };
                        let mut rgb = [(*slot >> 16) as u8, (*slot >> 8) as u8, *slot as u8];
                        let line = egui::vec2(ui.available_width(), 28.0);
                        ui.allocate_ui_with_layout(
                            line,
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                if ui.color_edit_button_srgb(&mut rgb).changed() {
                                    *slot = (rgb[0] as u32) << 16
                                        | (rgb[1] as u32) << 8
                                        | rgb[2] as u32;
                                }
                                ui.label(s.palette_labels[i]);
                            },
                        );
                    }
                });
                let taken = themes::builtin_name(draft.name.trim());
                if taken {
                    ui.add_space(4.0);
                    ui.colored_label(hex(p.danger), s.theme_name_taken);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let ready = !draft.name.trim().is_empty() && !taken;
                    save = primary_button(ui, s.save_theme, ready).clicked();
                    if secondary_button(ui, s.cancel, true).clicked() {
                        keep = false;
                    }
                });
            });
        if save {
            draft.name = draft.name.trim().to_string();
            match themes::save(&draft) {
                Ok(()) => {
                    self.theme_error = None;
                    self.themes = themes::all();
                    self.look.clear();
                    return Some(draft);
                }
                Err(error) => {
                    self.theme_error =
                        Some(fill(s.theme_save_failed, &[("error", &error.to_string())]));
                    keep = true;
                }
            }
        }
        if keep {
            self.theme_draft = Some(draft);
        } else {
            self.theme_error = None;
        }
        None
    }

    fn remove_theme(&mut self, name: &str) {
        if let Err(error) = already_gone(themes::delete(name)) {
            let s = self.controller.s();
            self.theme_error = Some(fill(
                s.theme_delete_failed,
                &[("name", name), ("error", &error.to_string())],
            ));
            return;
        }
        self.theme_error = None;
        self.themes = themes::all();
        self.look.clear();
        self.controller
            .update_settings(|settings| forget_theme(settings, name));
    }

    fn apply_theme_choice(&mut self, t: &Theme, dark_now: bool) {
        let follow = self.controller.update_settings(|settings| {
            if t.dark {
                settings.dark_theme = t.name.clone();
            } else {
                settings.light_theme = t.name.clone();
            }
            settings.theme == ThemePreference::System && dark_now == t.dark
        });
        if !follow {
            self.set_theme(if t.dark {
                ThemePreference::Dark
            } else {
                ThemePreference::Light
            });
        }
    }

    fn settings_keys(&mut self, ui: &mut egui::Ui) {
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        section_title(ui, s.keys_commands);
        muted(ui, s.keys_hint);
        if let Some(notice) = &self.key_notice {
            ui.label(RichText::new(notice).color(hex(p.focus)));
        }
        ui.add_space(6.0);
        let mut change = None;
        let mut clear = None;
        let mut reset = None;
        egui::Grid::new("arca-keys-grid")
            .num_columns(3)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (index, command) in COMMANDS.iter().enumerate() {
                    ui.label(command.label(s));
                    ui.horizontal(|ui| {
                        if self.capturing == Some(index) {
                            ui.label(RichText::new(s.keys_press).italics().color(hex(p.focus)));
                        } else if self.keymap.chords(index).is_empty() {
                            ui.label(RichText::new(s.keys_none).color(hex(p.muted)));
                        } else {
                            for chord in self.keymap.chords(index) {
                                kbd(ui, &chord.label(s));
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.small_button(s.keys_change).clicked() {
                            change = Some(index);
                        }
                        let bound = !self.keymap.chords(index).is_empty();
                        if icon_button(ui, icon::X, s.keys_remove, bound).clicked() {
                            clear = Some(index);
                        }
                        let moved = !self.keymap.is_default(index);
                        if icon_button(ui, icon::ARROW_COUNTER_CLOCKWISE, s.keys_reset, moved)
                            .clicked()
                        {
                            reset = Some(index);
                        }
                    });
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        let untouched = (0..COMMANDS.len()).all(|index| self.keymap.is_default(index));
        let reset_all = secondary_button(ui, s.keys_reset_all, !untouched).clicked();
        if change.is_some() {
            self.capturing = change;
            self.key_notice = None;
        } else if clear.is_some() || reset.is_some() || reset_all {
            if let Some(index) = clear {
                self.keymap.clear(index);
            }
            if let Some(index) = reset {
                self.keymap.reset(index);
            }
            if reset_all {
                self.keymap = Keymap::default();
            }
            self.capturing = None;
            self.key_notice = None;
            self.keys_changed();
        }
        ui.add_space(12.0);
        section_title(ui, s.keys_fixed);
        egui::Grid::new("arca-fixed-keys")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (keys, what) in fixed_rows(s) {
                    ui.horizontal(|ui| {
                        for key in keys {
                            kbd(ui, &shortcut_label(key, s));
                        }
                    });
                    ui.label(what);
                    ui.end_row();
                }
            });
    }

    fn settings_updates(&mut self, ui: &mut egui::Ui) {
        use crate::controller::UpdateCheck;
        use crate::settings::Channel;
        let s = self.controller.s();
        let state = &self.controller.state;
        let found = state.update.clone();
        let status = match (state.update_check, &found) {
            (UpdateCheck::Checking, _) => s.checking.to_string(),
            (UpdateCheck::Failed, _) => s.check_failed.to_string(),
            (_, Some(release)) => fill(s.update_ready, &[("version", &release.tag)]),
            (UpdateCheck::Current, None) => s.up_to_date.to_string(),
            _ => s.updates_hint.to_string(),
        };
        let description = format!("Arca {} \u{b7} {status}", crate::controller::VERSION);
        let busy = state.update_check == UpdateCheck::Checking;
        section_title(ui, s.status_section);
        let mut check = false;
        let mut install = false;
        card(ui, s.update_status, Some(&description), true, |ui| {
            if found.is_some() {
                let label = fill(
                    s.update_ready,
                    &[("version", found.as_ref().map_or("", |r| &r.tag))],
                );
                install = primary_button(ui, &label, true).clicked();
            } else {
                let label = if busy { s.checking } else { s.check_now };
                check = secondary_button(ui, label, !busy).clicked();
            }
        });
        if check {
            self.controller.check_for_updates();
        }
        if install {
            self.controller.state.show_update = true;
        }
        ui.add_space(12.0);
        section_title(ui, s.preferences_section);
        let mut ask = self.controller.state.settings.ask_on_drop;
        let mut ask_changed = false;
        card(
            ui,
            s.ask_on_drop_title,
            Some(s.ask_on_drop_hint),
            true,
            |ui| {
                ask_changed = switch(ui, &mut ask, s.ask_on_drop_title).changed();
            },
        );
        if ask_changed {
            self.controller
                .update_settings(|settings| settings.ask_on_drop = ask);
        }
        let mut on = self.controller.state.settings.updates;
        let mut toggled = false;
        card(ui, s.check_updates, Some(s.updates_hint), true, |ui| {
            toggled = switch(ui, &mut on, s.check_updates).changed();
        });
        if toggled {
            self.settings_activate(SettingsControl::Updates);
        }
        let preview = self.controller.state.settings.channel == Channel::Preview;
        let hint = if preview {
            s.channel_preview_hint
        } else {
            s.channel_stable_hint
        };
        let mut pick = None;
        card(ui, s.channel_title, Some(hint), false, |ui| {
            pick = segmented(
                ui,
                &[(s.channel_stable, !preview), (s.channel_preview, preview)],
            );
        });
        let channel = match pick {
            Some(0) if preview => Some(Channel::Stable),
            Some(1) if !preview => Some(Channel::Preview),
            _ => None,
        };
        if let Some(channel) = channel {
            let controller = &mut self.controller;
            controller.update_settings(|settings| settings.channel = channel);
            controller.state.update = None;
            controller.state.update_check = UpdateCheck::Idle;
            if controller.state.settings.updates {
                controller.check_for_updates();
            }
        }
        if let Some(release) = &found {
            ui.add_space(12.0);
            section_title(ui, s.notes_section);
            let title = fill(s.whats_new, &[("version", &release.tag)]);
            let mut open = false;
            card(ui, &title, None, true, |ui| {
                open = secondary_button(ui, s.open_notes, true).clicked();
            });
            if open {
                self.controller.open_release_page();
            }
        }
    }

    fn settings_activate(&mut self, control: SettingsControl) {
        match control {
            SettingsControl::LangSystem => self.controller.dispatch(AppAction::SetLanguage(None)),
            SettingsControl::LangEn => self
                .controller
                .dispatch(AppAction::SetLanguage(Some(Lang::En))),
            SettingsControl::LangEs => self
                .controller
                .dispatch(AppAction::SetLanguage(Some(Lang::Es))),
            SettingsControl::LangUk => self
                .controller
                .dispatch(AppAction::SetLanguage(Some(Lang::Uk))),
            SettingsControl::ThemeSystem => self.set_theme(ThemePreference::System),
            SettingsControl::ThemeLight => self.set_theme(ThemePreference::Light),
            SettingsControl::ThemeDark => self.set_theme(ThemePreference::Dark),
            SettingsControl::Updates => {
                let updates = self.controller.update_settings(|settings| {
                    settings.updates = !settings.updates;
                    settings.updates
                });
                if updates {
                    self.controller.ask_about_updates();
                }
            }
            SettingsControl::Subfolder => {
                let on = !self.controller.state.into_subfolder;
                self.controller.set_into_subfolder(on);
            }
        }
    }
}

struct LibraryClicks {
    pick: Option<Theme>,
    remove: Option<String>,
    add: bool,
}

fn already_gone(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn forget_theme(settings: &mut crate::settings::Settings, name: &str) {
    let fresh = crate::settings::Settings::default();
    if settings.dark_theme == name {
        settings.dark_theme = fresh.dark_theme;
    }
    if settings.light_theme == name {
        settings.light_theme = fresh.light_theme;
    }
}

fn paint_swatch(ui: &egui::Ui, rect: egui::Rect, palette: theme::Palette) {
    let painter = ui.painter();
    painter.rect(
        rect,
        5,
        hex(palette.background),
        egui::Stroke::new(1.0, hex(palette.border)),
        egui::StrokeKind::Inside,
    );
    for (i, color) in [palette.focus, palette.danger, palette.muted, palette.text]
        .into_iter()
        .enumerate()
    {
        painter.circle_filled(
            egui::pos2(rect.left() + 12.0 + i as f32 * 14.0, rect.center().y),
            4.0,
            hex(color),
        );
    }
}

/// A file's time as the date and time the clock here showed then.
fn stamp(when: std::time::SystemTime) -> String {
    let secs = when
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    crate::model::civil(arca_core::to_local_wall(secs))
}

fn rwx(mode: u32) -> String {
    (0..9)
        .rev()
        .map(|bit| {
            if mode & (1 << bit) == 0 {
                '-'
            } else {
                ['x', 'w', 'r'][(bit % 3) as usize]
            }
        })
        .collect()
}

/// "name (1).ext", or the next number that is free beside `taken`.
fn suggested_name(taken: &std::path::Path) -> String {
    let dir = taken
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let stem = taken
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = taken
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    (1..10_000u32)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|name| !dir.join(name).exists())
        .unwrap_or(stem)
}

/// The part of the notes that says what changed. The release workflow
/// appends sections after the changelog (Downloads, Unsigned binaries)
/// that the box has no use for: everything from the second top-level
/// heading on is left out.
pub(crate) fn changelog_only(notes: &str) -> &str {
    let mut seen = false;
    let mut at = 0;
    for line in notes.split_inclusive('\n') {
        if line.starts_with("## ") {
            if seen {
                return &notes[..at];
            }
            seen = true;
        }
        at += line.len();
    }
    notes
}

/// Release notes as GitHub writes them, read as far as a dialog needs:
/// headings in bold, bullets with a dot, the HTML comment the generator
/// leaves at the top dropped, and the rest as wrapped text.
pub(crate) fn release_notes(ui: &mut egui::Ui, p: &theme::Palette, notes: &str) {
    let mut in_comment = false;
    let mut blank = false;
    ui.spacing_mut().item_spacing.y = 4.0;
    for raw in notes.lines() {
        let mut line = raw.trim_end();
        if in_comment {
            match line.find("-->") {
                Some(at) => {
                    line = line[at + 3..].trim_start();
                    in_comment = false;
                }
                None => continue,
            }
        }
        if let Some(at) = line.find("<!--") {
            match line[at..].find("-->") {
                Some(end) => {
                    let joined = format!("{}{}", &line[..at], &line[at + end + 3..]);
                    if joined.trim().is_empty() {
                        continue;
                    }
                    bullet_or_text(ui, p, joined.trim_end());
                    blank = false;
                    continue;
                }
                None => {
                    in_comment = true;
                    line = line[..at].trim_end();
                }
            }
        }
        if line.trim().is_empty() {
            if !blank {
                ui.add_space(6.0);
            }
            blank = true;
            continue;
        }
        blank = false;
        let trimmed = line.trim_start();
        // A table row: the cells with a dot between them, the ruler dropped.
        if let Some(row) = trimmed.strip_prefix('|') {
            let cells: Vec<&str> = row
                .trim_end_matches('|')
                .split('|')
                .map(str::trim)
                .filter(|cell| !cell.is_empty())
                .collect();
            if cells
                .iter()
                .all(|cell| cell.chars().all(|c| matches!(c, '-' | ':')))
            {
                continue;
            }
            ui.add(egui::Label::new(plain_markdown(&cells.join("  \u{b7}  "))).wrap());
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let title = plain_markdown(rest.trim_start_matches('#').trim());
            ui.add_space(2.0);
            ui.label(
                RichText::new(title)
                    .strong()
                    .size(text_size(ui.style(), 1.0)),
            );
            continue;
        }
        bullet_or_text(ui, p, trimmed);
    }
}

fn bullet_or_text(ui: &mut egui::Ui, p: &theme::Palette, line: &str) {
    let bullet = line
        .strip_prefix("* ")
        .or_else(|| line.strip_prefix("- "))
        .or_else(|| line.strip_prefix("+ "));
    match bullet {
        Some(text) => {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("\u{2022}").color(hex(p.focus)));
                ui.add(egui::Label::new(plain_markdown(text)).wrap());
            });
        }
        None => {
            ui.add(egui::Label::new(plain_markdown(line)).wrap());
        }
    }
}

/// Markdown reduced to its words: emphasis marks dropped and a link kept
/// as its text. The addresses are not lost, only not here: the release page
/// has them all, and it is one click below.
pub(crate) fn plain_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(mid) = rest[open..].find("](") else {
            break;
        };
        let Some(end) = rest[open + mid + 2..].find(')') else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..open + mid]);
        rest = &rest[open + mid + 2 + end + 1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// The ZIP codec picker both the create and the settings dialogs show.
/// Returns the codec picked this frame, if it differs from `codec`.
fn codec_combo(
    ui: &mut egui::Ui,
    controller: &AppController,
    id: &str,
    codec: Codec,
    width: Option<f32>,
) -> Option<Codec> {
    let mut chosen = codec;
    let mut combo = egui::ComboBox::from_id_salt(id).selected_text(controller.codec_name(codec));
    if let Some(width) = width {
        combo = combo.width(width);
    }
    combo.show_ui(ui, |ui| {
        for candidate in AppController::CODECS {
            ui.selectable_value(&mut chosen, candidate, controller.codec_name(candidate));
        }
    });
    (chosen != codec).then_some(chosen)
}

/// The 7z method picker of the create dialog. Returns the method picked this
/// frame, if it differs from `compression`.
fn sevenz_combo(
    ui: &mut egui::Ui,
    controller: &AppController,
    compression: arca_7z::Compression,
) -> Option<arca_7z::Compression> {
    let mut chosen = compression;
    egui::ComboBox::from_id_salt("compress-sevenz")
        .selected_text(controller.sevenz_name(compression))
        .width(200.0)
        .show_ui(ui, |ui| {
            for candidate in AppController::sevenz_methods() {
                ui.selectable_value(&mut chosen, candidate, controller.sevenz_name(candidate));
            }
        })
        .response
        .on_hover_text(controller.s().sevenz_method_tip);
    (chosen != compression).then_some(chosen)
}

#[cfg(test)]
mod theme_tests {
    use super::{already_gone, forget_theme};
    use crate::settings::Settings;

    #[test]
    fn removing_a_theme_in_use_falls_back_to_the_defaults() {
        let fresh = Settings::default();
        let mut settings = Settings {
            dark_theme: "Mine".into(),
            light_theme: "Other".into(),
            ..Settings::default()
        };
        forget_theme(&mut settings, "Mine");
        assert_eq!(settings.dark_theme, fresh.dark_theme);
        assert_eq!(settings.light_theme, "Other");
    }

    #[test]
    fn only_a_missing_theme_file_counts_as_removed() {
        use std::io::{Error, ErrorKind};
        assert!(already_gone(Ok(())).is_ok());
        assert!(already_gone(Err(ErrorKind::NotFound.into())).is_ok());
        let denied = already_gone(Err(Error::from(ErrorKind::PermissionDenied)));
        assert_eq!(denied.unwrap_err().kind(), ErrorKind::PermissionDenied);
    }
}

#[cfg(test)]
mod notes_tests {
    use super::{changelog_only, plain_markdown};

    #[test]
    fn the_changelog_stops_where_the_downloads_begin() {
        let notes = "<!-- x -->\n## [0.8.2](u) (2026)\n\n### Maintenance\n\n* a\n\n## Downloads\n\n| a | b |\n## Unsigned binaries\n";
        assert_eq!(
            changelog_only(notes),
            "<!-- x -->\n## [0.8.2](u) (2026)\n\n### Maintenance\n\n* a\n\n"
        );
        assert_eq!(changelog_only("just words"), "just words");
    }

    #[test]
    fn markdown_loses_its_marks_but_keeps_its_words() {
        assert_eq!(plain_markdown("**bold** and `code`"), "bold and code");
        assert_eq!(
            plain_markdown("by @x in https://github.com/o/r/pull/1"),
            "by @x in https://github.com/o/r/pull/1"
        );
        assert_eq!(
            plain_markdown("see [the docs](https://a.b)"),
            "see the docs"
        );
        assert_eq!(
            plain_markdown("[#47](https://a.b/47) ([f56](https://a.b/c))"),
            "#47 (f56)"
        );
    }
}
