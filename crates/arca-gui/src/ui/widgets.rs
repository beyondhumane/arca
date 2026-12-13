use super::theme::{self, hex, palette_of, BLUE, BLUE_HOVER, BLUE_PRESSED, WHITE};
use eframe::egui::{
    self, Color32, Response, RichText, Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType,
};

/// Names a text field for screen readers. Its placeholder is read as a hint
/// and is gone as soon as anything is typed, so it cannot be the name.
pub(crate) fn named(response: &Response, name: &str) {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_label(name));
}

/// Gives a menu opened from an icon the name a screen reader reads and the
/// tooltip a pointer shows; the glyph alone says nothing to either.
pub(crate) trait NamedMenu {
    fn named_menu(self, name: &str) -> Response;
}

impl NamedMenu for Response {
    fn named_menu(self, name: &str) -> Response {
        self.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
        self.on_hover_text(name)
    }
}

/// A row of text that gives way to the controls at its right end.
///
/// The right side is laid out first and the left gets exactly the width that
/// is left, so long text is cut with an ellipsis where the controls start
/// instead of running under them, and short text is never cut early by a
/// guessed width. Every text on the left truncates, and shows the whole of it
/// on hover.
pub(crate) fn sides<L, R>(
    ui: &mut Ui,
    left: impl FnOnce(&mut Ui) -> L,
    right: impl FnOnce(&mut Ui) -> R,
) -> (L, R) {
    egui::containers::Sides::new()
        .shrink_left()
        .truncate()
        .show(ui, left, right)
}

/// Lays out `add` in exactly the space left in `ui`, clipped to it.
///
/// A resizable panel takes the width of whatever it holds, and keeps it: a
/// long line inside made it wider than the user had left it, for good. In
/// here the panel's width is the limit and nothing inside can push it out.
pub(crate) fn contained<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let rect = ui.available_rect_before_wrap();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(*ui.layout()));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    let result = add(&mut child);
    ui.advance_cursor_after_rect(rect);
    result
}

/// One line of `text` no wider than `width`, ending in an ellipsis when it
/// had to be cut, for text painted straight into a rect: the painter clips
/// at the rect's edge mid-letter and gives no sign anything is missing.
pub(crate) fn one_line(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

/// The tallest a menu may be: the window, less a margin. The popup is moved
/// to stay inside the window, but one taller than the window cannot be, and
/// its ends were cut off.
pub(crate) fn menu_room(ctx: &egui::Context) -> f32 {
    (ctx.content_rect().height() - 24.0).max(96.0)
}

/// The contents of a menu, scrolling once they are taller than the window,
/// the way a long native menu scrolls when the screen runs out.
pub(crate) fn fitted<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let room = menu_room(ui.ctx());
    // egui measures a new popup inside a default 400-point box and keeps
    // that height, so a menu has to ask for the window itself.
    ui.set_max_height(room);
    egui::ScrollArea::vertical()
        .id_salt("arca-menu-scroll")
        .max_height(room)
        .show(ui, add)
        .inner
}

/// A square button holding one glyph, named for screen readers by its tip.
pub(crate) fn icon_button(ui: &mut Ui, glyph: &str, tip: &str, enabled: bool) -> Response {
    icon_toggle(ui, glyph, tip, enabled, false)
}

pub(crate) fn icon_toggle(
    ui: &mut Ui,
    glyph: &str,
    tip: &str,
    enabled: bool,
    selected: bool,
) -> Response {
    let p = palette_of(ui.ctx());
    let text = theme::icon_text(glyph).size(16.0);
    let button = egui::Button::new(text)
        .min_size(Vec2::splat(28.0))
        .selected(selected)
        .frame_when_inactive(selected);
    let response = ui.add_enabled(enabled, button);
    let tip = tip.to_string();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &tip));
    let response = response.on_hover_text(tip.as_str());
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            6,
            Stroke::new(2.0, hex(p.focus)),
            egui::StrokeKind::Inside,
        );
    }
    response
}

fn entry_job(ui: &Ui, glyph: &str, label: &str, enabled: bool) -> egui::text::LayoutJob {
    let p = palette_of(ui.ctx());
    let style = ui.style();
    let ink = if enabled {
        style.visuals.text_color()
    } else {
        style.visuals.weak_text_color()
    };
    // The trailing dots belong to entries that go on to ask where; a plain
    // verb reads better without them, even when a picker follows.
    let label = label.trim_end_matches('…');
    let mut job = egui::text::LayoutJob::default();
    job.append(
        glyph,
        0.0,
        egui::TextFormat {
            font_id: theme::icon_font(15.0),
            color: if enabled { hex(p.muted) } else { ink },
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    job.append(
        label,
        9.0,
        egui::TextFormat {
            font_id: egui::TextStyle::Body.resolve(style),
            color: ink,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    job
}

/// A context-menu entry: glyph, label and the shortcut at the far end. The
/// glyph comes from the icon font, so it is laid out as its own section
/// rather than relying on the text font to carry it.
pub(crate) fn menu_entry(
    ui: &mut Ui,
    glyph: &str,
    label: &str,
    keys: &str,
    enabled: bool,
) -> Response {
    let p = palette_of(ui.ctx());
    let job = entry_job(ui, glyph, label, enabled);
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(job).shortcut_text(egui::RichText::new(keys).color(hex(p.muted))),
    );
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// A menu entry that is one of a set, with a tick where the shortcut goes
/// when it is the one in force.
pub(crate) fn pick_entry(ui: &mut Ui, glyph: &str, label: &str, on: bool) -> Response {
    marked_entry(
        ui,
        glyph,
        label,
        on.then_some(egui_phosphor::regular::CHECK),
    )
}

/// A sort-menu entry: the column's glyph and label, with the direction
/// arrow where the shortcut goes for the column in force.
pub(crate) fn sort_entry(
    ui: &mut Ui,
    glyph: &str,
    label: &str,
    on: bool,
    ascending: bool,
) -> Response {
    let arrow = if ascending {
        egui_phosphor::regular::ARROW_UP
    } else {
        egui_phosphor::regular::ARROW_DOWN
    };
    marked_entry(ui, glyph, label, on.then_some(arrow))
}

fn marked_entry(ui: &mut Ui, glyph: &str, label: &str, mark: Option<&str>) -> Response {
    let p = palette_of(ui.ctx());
    let job = entry_job(ui, glyph, label, true);
    let mark = match mark {
        Some(mark) => theme::icon_text(mark).color(hex(p.focus)),
        None => egui::RichText::new(" "),
    };
    ui.add(egui::Button::new(job).shortcut_text(mark))
}

/// Adds a field that holds a secret. egui keeps every field's undo history
/// in its memory and never wipes it, so this field's is emptied each frame it
/// is drawn: otherwise Ctrl+Z would bring back a password the window has
/// already taken out of the field and let go of.
pub(crate) fn secret_edit(ui: &mut Ui, edit: egui::TextEdit<'_>) -> Response {
    let response = ui.add(edit);
    if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), response.id) {
        state.clear_undoer();
        state.store(ui.ctx(), response.id);
    }
    response
}

/// A secret field with a button inside its right edge that shows and hides
/// what is typed, as browser and Windows password boxes have. The button is
/// there only while the field holds something, and the secret goes back to
/// dots when the field is emptied or not drawn for a frame, so a dialog never
/// opens with a password on show.
pub(crate) fn revealable(
    ui: &mut Ui,
    edit: egui::TextEdit<'_>,
    id: egui::Id,
    empty: bool,
    show_tip: &str,
    hide_tip: &str,
) -> Response {
    const BUTTON: f32 = 26.0;
    let key = id.with("shown");
    let frame = ui.ctx().cumulative_frame_nr();
    let last: Option<(bool, u64)> = ui.data(|d| d.get_temp(key));
    let mut shown = !empty && last.is_some_and(|(shown, seen)| shown && seen + 1 >= frame);
    let edit = edit.id(id).password(!shown).margin(egui::Margin {
        left: 8,
        right: 8 + BUTTON as i8,
        top: 4,
        bottom: 4,
    });
    let response = secret_edit(ui, edit);
    if !empty {
        let p = palette_of(ui.ctx());
        let rect = egui::Rect::from_center_size(
            egui::pos2(
                response.rect.right() - 4.0 - BUTTON / 2.0,
                response.rect.center().y,
            ),
            Vec2::splat(BUTTON),
        );
        let eye = ui.interact(rect, id.with("reveal"), Sense::click());
        if eye.clicked() {
            shown = !shown;
            response.request_focus();
        }
        let tip = if shown { hide_tip } else { show_tip }.to_string();
        eye.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, shown, &tip));
        let eye = eye.on_hover_text(tip.as_str());
        let painter = ui.painter_at(response.rect);
        if eye.hovered() || eye.has_focus() {
            painter.rect_filled(rect.shrink(1.0), 6, theme::alpha(p.text, 0.08));
        }
        let t = ui.ctx().animate_bool_responsive(eye.id, shown);
        let tint = if eye.hovered() { p.text } else { p.muted };
        for (glyph, weight) in [
            (egui_phosphor::regular::EYE, 1.0 - t),
            (egui_phosphor::regular::EYE_SLASH, t),
        ] {
            if weight > 0.01 {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    theme::icon_font(13.0 + 3.0 * weight),
                    theme::alpha(tint, weight),
                );
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(key, (shown, frame)));
    response
}

/// A full-width password field with its reveal button, named for screen
/// readers by its placeholder.
pub(crate) fn secret_input(
    ui: &mut Ui,
    text: &mut String,
    id: &str,
    hint: &str,
    s: &crate::i18n::Strings,
) -> Response {
    let empty = text.is_empty();
    let edit = field(ui, text).hint_text(hint).desired_width(f32::INFINITY);
    let response = revealable(
        ui,
        edit,
        egui::Id::new(id),
        empty,
        s.show_password_word,
        s.hide_word,
    );
    named(&response, hint);
    response
}

/// A switch with its label beside it, the label clickable too.
pub(crate) fn labeled_switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    ui.horizontal(|ui| {
        let mut response = switch(ui, on, label);
        if ui
            .add(egui::Label::new(label).sense(Sense::click()))
            .clicked()
        {
            *on = !*on;
            response.mark_changed();
        }
        response
    })
    .inner
}

/// A one-line text field as tall as the buttons beside it, with the text
/// centred in it; egui's own comes out shorter and sits oddly in a row.
pub(crate) fn field<'t>(ui: &Ui, text: &'t mut dyn egui::TextBuffer) -> egui::TextEdit<'t> {
    let tall = ui.spacing().interact_size.y;
    egui::TextEdit::singleline(text)
        .min_size(egui::vec2(0.0, tall))
        .vertical_align(egui::Align::Center)
        .margin(egui::Margin::symmetric(8, 4))
}

/// The blue call to action of a dialog.
pub(crate) fn primary_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    ui.scope(|ui| {
        let (rest, hover) = if ui.style().visuals.dark_mode {
            (BLUE, BLUE_HOVER)
        } else {
            (BLUE_HOVER, BLUE_PRESSED)
        };
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = hex(rest);
        widgets.hovered.weak_bg_fill = hex(hover);
        widgets.active.weak_bg_fill = hex(BLUE_PRESSED);
        ui.add_enabled(
            enabled,
            egui::Button::new(RichText::new(label).color(hex(WHITE)))
                .min_size(Vec2::new(88.0, 30.0)),
        )
    })
    .inner
}

pub(crate) fn region(ui: &Ui, role: egui::accesskit::Role, label: &str) {
    ui.ctx().accesskit_node_builder(ui.id(), |node| {
        node.set_role(role);
        node.set_label(label.to_string());
    });
}

pub(crate) fn danger_button(ui: &mut Ui, label: &str) -> Response {
    let p = palette_of(ui.ctx());
    ui.add(
        egui::Button::new(RichText::new(label).color(hex(p.state_foreground)))
            .fill(hex(p.danger))
            .min_size(Vec2::new(88.0, 30.0)),
    )
}

pub(crate) fn secondary_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(label).min_size(Vec2::new(88.0, 30.0)),
    )
}

pub(crate) fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::display(17.0)));
}

pub(crate) fn muted(ui: &mut Ui, text: impl Into<String>) -> Response {
    let p = palette_of(ui.ctx());
    ui.label(RichText::new(text.into()).color(hex(p.muted)))
}

/// Muted text a step smaller than the body.
pub(crate) fn small_muted(ui: &mut Ui, text: impl Into<String>) -> Response {
    let p = palette_of(ui.ctx());
    ui.label(
        RichText::new(text.into())
            .size(theme::text_size(ui.style(), -1.0))
            .color(hex(p.muted)),
    )
}

pub(crate) fn group_label(ui: &mut Ui, text: &str) {
    let p = palette_of(ui.ctx());
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(
            RichText::new(text.to_uppercase())
                .size(theme::text_size(ui.style(), -2.5))
                .strong()
                .extra_letter_spacing(0.6)
                .color(hex(p.muted)),
        );
    });
    ui.add_space(2.0);
}

/// The faint, outlined box a settings card is drawn in; the margin is the
/// caller's.
pub(crate) fn card_frame(p: &theme::Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(theme::alpha(p.background, 0.55))
        .stroke(Stroke::new(1.0, theme::alpha(p.border, 0.6)))
        .corner_radius(6)
}

/// A settings card: a title, an optional description, and its control.
pub(crate) fn card(
    ui: &mut Ui,
    title: &str,
    description: Option<&str>,
    inline: bool,
    control: impl FnOnce(&mut Ui),
) {
    let p = palette_of(ui.ctx());
    card_frame(&p)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let words = |ui: &mut Ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width());
                    ui.label(RichText::new(title.trim_end_matches(':')).strong());
                    if let Some(description) = description {
                        ui.add(
                            egui::Label::new(
                                RichText::new(description)
                                    .size(theme::text_size(ui.style(), -1.0))
                                    .color(hex(p.muted)),
                            )
                            .wrap(),
                        );
                    }
                });
            };
            if inline {
                // The control goes down first so that the words get what is
                // left, and a clear gap, instead of running into it.
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        control(ui);
                        ui.add_space(24.0);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), words);
                    });
                });
            } else {
                words(ui);
                ui.add_space(6.0);
                control(ui);
            }
        });
    ui.add_space(8.0);
}

/// A section title inside a settings page.
pub(crate) fn section_title(ui: &mut Ui, text: &str) {
    let p = palette_of(ui.ctx());
    ui.add_space(6.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(theme::text_size(ui.style(), -2.0))
            .strong()
            .extra_letter_spacing(1.0)
            .color(hex(p.muted)),
    );
    ui.add_space(6.0);
}

/// An on/off switch with the semantics of a checkbox.
pub(crate) fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let p = palette_of(ui.ctx());
    let size = Vec2::new(34.0, 18.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    let track = if *on { hex(p.focus) } else { hex(p.raised) };
    ui.painter().rect(
        rect,
        9,
        track,
        Stroke::new(1.0, hex(p.border)),
        egui::StrokeKind::Inside,
    );
    let x = egui::lerp(rect.left() + 9.0..=rect.right() - 9.0, t);
    let knob = if *on {
        hex(p.state_foreground)
    } else {
        hex(p.muted)
    };
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 6.0, knob);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            11,
            Stroke::new(1.5, hex(p.focus)),
            egui::StrokeKind::Outside,
        );
    }
    let label = label.to_string();
    let value = *on;
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, value, &label));
    response
}

/// A row of mutually exclusive choices drawn as one segmented control.
pub(crate) fn segmented(ui: &mut Ui, choices: &[(&str, bool)]) -> Option<usize> {
    let p = palette_of(ui.ctx());
    let mut picked = None;
    egui::Frame::new()
        .fill(hex(p.raised))
        .corner_radius(6)
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let gap = 2.0;
            let count = choices.len().max(1) as f32;
            let each = (ui.available_width() - gap * (count - 1.0)) / count;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (index, (label, on)) in choices.iter().enumerate() {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(each, 26.0), Sense::click());
                    let fill = if *on {
                        theme::alpha(p.focus, 0.28)
                    } else if response.hovered() {
                        theme::alpha(p.focus, 0.12)
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(rect, 5, fill);
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            rect,
                            5,
                            Stroke::new(1.5, hex(p.focus)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        *label,
                        theme::text_font(ui.style(), 0.0),
                        if *on { hex(p.text) } else { hex(p.muted) },
                    );
                    let text = label.to_string();
                    let selected = *on;
                    response.widget_info(|| {
                        WidgetInfo::selected(WidgetType::RadioButton, true, selected, &text)
                    });
                    if response.clicked() {
                        picked = Some(index);
                    }
                }
            });
        });
    picked
}

/// `− 13 +` in one piece: returns -1 or +1 when a side is pressed.
pub(crate) fn stepper(ui: &mut Ui, shown: &str, can_dec: bool, can_inc: bool) -> Option<i8> {
    let p = palette_of(ui.ctx());
    let mut step = None;
    let tall = ui.spacing().interact_size.y;
    egui::Frame::new()
        .fill(hex(p.raised))
        .stroke(Stroke::new(1.0, hex(p.border)))
        .corner_radius(6)
        .show(ui, |ui| {
            // Always minus, number, plus: `horizontal` would follow a
            // right-to-left parent and turn it round.
            let want = egui::vec2(2.0 * (tall + 6.0) + tall + 10.0, tall);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(want, layout, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let side = |ui: &mut Ui, label: &str, on: bool| {
                    ui.add_enabled(
                        on,
                        egui::Button::new(RichText::new(label).size(15.0).color(hex(p.focus)))
                            .frame(false)
                            .min_size(egui::vec2(tall + 6.0, tall)),
                    )
                };
                if side(ui, "−", can_dec).clicked() {
                    step = Some(-1);
                }
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(tall + 10.0, tall), Sense::hover());
                ui.painter()
                    .vline(rect.left(), rect.y_range(), Stroke::new(1.0, hex(p.border)));
                ui.painter().vline(
                    rect.right(),
                    rect.y_range(),
                    Stroke::new(1.0, hex(p.border)),
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    shown,
                    egui::TextStyle::Body.resolve(ui.style()),
                    hex(p.text),
                );
                if side(ui, "+", can_inc).clicked() {
                    step = Some(1);
                }
            });
        });
    step
}

/// A key cap, as drawn in the shortcut sheet and the footer.
pub(crate) fn kbd(ui: &mut Ui, keys: &str) {
    let p = palette_of(ui.ctx());
    egui::Frame::new()
        .fill(hex(p.raised))
        .stroke(Stroke::new(1.0, hex(p.border)))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(
                RichText::new(keys)
                    .monospace()
                    .size(theme::text_size(ui.style(), -2.0)),
            );
        });
}

/// The keys of one shortcut, `Ctrl+Shift+N`, split into one cap each. A
/// trailing `++` is the plus key itself, not an empty part.
pub(crate) fn key_parts(label: &str) -> Vec<&str> {
    match label.strip_suffix("++") {
        Some(head) => head.split('+').chain(["+"]).collect(),
        None if label == "+" => vec!["+"],
        None => label.split('+').collect(),
    }
}

/// A shortcut drawn as separate key caps, in reading order whichever way
/// `ui` lays things out.
pub(crate) fn keycaps(ui: &mut Ui, label: &str) {
    let p = palette_of(ui.ctx());
    let mut parts = key_parts(label);
    if ui.layout().prefer_right_to_left() {
        parts.reverse();
    }
    let font = egui::FontId::proportional(theme::text_size(ui.style(), -1.0));
    let ink = ui.visuals().text_color();
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, 4.0);
    for part in parts {
        let galley = ui
            .painter()
            .layout_no_wrap(part.to_string(), font.clone(), ink);
        let size = Vec2::new((galley.size().x + 14.0).max(24.0), galley.size().y + 6.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter();
        painter.rect(
            rect,
            5,
            hex(p.raised),
            Stroke::new(1.0, hex(p.border)),
            egui::StrokeKind::Inside,
        );
        painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    }
    ui.spacing_mut().item_spacing.x = gap;
}

/// One row of a settings list: `label` on the left, `trailing` laid out from
/// the right edge, a soft fill under the pointer or when `marked`.
pub(crate) fn list_row(
    ui: &mut Ui,
    id: egui::Id,
    label: &str,
    marked: bool,
    sense: Sense,
    trailing: impl FnOnce(&mut Ui),
) -> Response {
    let p = palette_of(ui.ctx());
    let rect = egui::Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 40.0));
    let response = ui.interact(rect, id, sense);
    let fill = if marked {
        theme::alpha(p.focus, 0.14)
    } else if response.hovered() {
        theme::alpha(p.text, 0.04)
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect.shrink(2.0), 4, fill);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(12.0, 0.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
        |ui| {
            trailing(ui);
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(label).truncate());
            });
        },
    );
    ui.advance_cursor_after_rect(rect);
    response
}

/// A row in a list of places or folders, with room for a glyph.
pub(crate) fn nav_item(
    ui: &mut Ui,
    glyph: &str,
    label: &str,
    selected: bool,
    rail: bool,
) -> Response {
    let p = palette_of(ui.ctx());
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let visuals = ui.style().interact_selectable(&response, selected);
    if response.dnd_hover_payload::<super::DraggedRows>().is_some() {
        ui.painter()
            .rect_filled(rect, 6, theme::alpha(p.focus, 0.18));
        ui.painter().rect_stroke(
            rect,
            6,
            Stroke::new(1.5, hex(p.focus)),
            egui::StrokeKind::Inside,
        );
    }
    if selected || response.hovered() || response.has_focus() {
        let fill = if selected {
            theme::alpha(p.focus, 0.18)
        } else {
            theme::alpha(p.focus, 0.12)
        };
        ui.painter().rect_filled(rect, 6, fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            6,
            Stroke::new(1.5, hex(p.focus)),
            egui::StrokeKind::Inside,
        );
    }
    let glyph_at = if rail {
        rect.center()
    } else {
        egui::pos2(rect.left() + 14.0, rect.center().y)
    };
    ui.painter().text(
        glyph_at,
        egui::Align2::CENTER_CENTER,
        glyph,
        theme::icon_font(15.0),
        if selected { hex(p.focus) } else { hex(p.muted) },
    );
    if !rail {
        let galley = one_line(
            ui,
            label,
            theme::text_font(ui.style(), 0.0),
            visuals.text_color(),
            rect.width() - 36.0,
        );
        ui.painter().galley(
            egui::pos2(rect.left() + 30.0, rect.center().y - galley.size().y / 2.0),
            galley,
            Color32::PLACEHOLDER,
        );
    }
    let label = label.to_string();
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, &label));
    if rail {
        response.on_hover_text(label.as_str())
    } else {
        response
    }
}

/// A thin horizontal bar of progress, with an accessible value.
pub(crate) fn progress(ui: &mut Ui, fraction: Option<f32>) -> Response {
    let p = palette_of(ui.ctx());
    // Not animated while the amount is unknown: an animated bar asks for a
    // frame at the display's rate for as long as it is on screen, and with
    // rounded corners egui draws no spinner in it to show for that.
    let bar = egui::ProgressBar::new(fraction.unwrap_or(0.0))
        .desired_height(6.0)
        .fill(hex(p.spark))
        .corner_radius(3);
    ui.add(bar)
}

/// The box a settings list sits in: rows touch, a rule between them.
pub(crate) fn list_card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let p = palette_of(ui.ctx());
    card_frame(&p)
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
}

/// The faint line between two rows of a [`list_card`].
pub(crate) fn row_rule(ui: &mut Ui) {
    let p = palette_of(ui.ctx());
    ui.painter().hline(
        ui.max_rect().x_range().shrink(12.0),
        ui.cursor().top(),
        Stroke::new(1.0, theme::alpha(p.border, 0.45)),
    );
}

/// Room for one icon button that is only there some of the time, so the
/// buttons beside it stay put when it comes and goes.
pub(crate) fn slot(ui: &mut Ui, shown: bool, add: impl FnOnce(&mut Ui)) {
    if shown {
        add(ui);
    } else {
        ui.add_space(28.0 + ui.spacing().item_spacing.x);
    }
}
