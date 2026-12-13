use super::theme::{self, hex, palette_of};
use super::widgets::*;
use super::*;
use eframe::egui::{self, Sense};
use egui_phosphor::regular as icon;

const TAB_HEIGHT: f32 = 30.0;
const TAB_MOST: f32 = 220.0;
const TAB_LEAST: f32 = 110.0;

/// How wide each tab is: as wide as fits, between the two bounds. Below the
/// lower one the strip scrolls instead of cutting names down to nothing.
pub(crate) fn tab_width(room: f32, count: usize) -> f32 {
    if count == 0 {
        return TAB_MOST;
    }
    let gaps = TAB_GAP * (count - 1) as f32;
    ((room - gaps) / count as f32).clamp(TAB_LEAST, TAB_MOST)
}

/// The slot a tab dragged to `x` lands in.
pub(crate) fn tab_slot(x: f32, left: f32, width: f32, count: usize) -> usize {
    if count == 0 || width <= 0.0 {
        return 0;
    }
    (((x - left) / width).floor().max(0.0) as usize).min(count - 1)
}

/// The order the tabs are drawn in while the one at `from` is carried over
/// the slot `to`: the others close up around the gap it will land in.
pub(crate) fn tab_order(count: usize, from: usize, to: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).filter(|index| *index != from).collect();
    if from < count {
        order.insert(to.min(order.len()), from);
    }
    order
}

enum TabClick {
    Pick(usize),
    Close(usize),
    New,
    Move(usize, usize),
}

const TAB_GAP: f32 = 2.0;
const TAB_SLIDE: f32 = 0.14;
const TAB_GROW: f32 = 0.16;

impl Shell {
    /// The row of tabs. With Arca drawing the title bar it is always there,
    /// as in the Explorer and the browsers, since it shares the row with the
    /// window buttons. Under the system's title bar a lone tab would be a bar
    /// of its own holding the name the title already says.
    pub(super) fn tabs_shown(&self) -> bool {
        !self.controller.state.one_shot && (self.own_title_bar() || self.controller.tab_count() > 1)
    }

    pub(super) fn tab_strip(&mut self, ui: &mut egui::Ui) {
        if !self.tabs_shown() {
            return;
        }
        let s = self.controller.s();
        let p = palette_of(ui.ctx());
        let ctx = ui.ctx().clone();
        let labels = self.controller.tab_labels();
        let count = labels.len();
        let active = self.controller.active_tab();
        let can_change = self.controller.can_change_tab() && self.modal_kind().is_none();
        let mut click = None;
        region(ui, egui::accesskit::Role::TabList, s.tabs_region);
        ui.spacing_mut().item_spacing.x = 2.0;
        let room = ui.available_width() - 36.0;
        let width = eased_width(&ctx, tab_width(room, count), count);
        let grow = tab_growth(&ctx, &labels);
        let widths: Vec<f32> = grow.iter().map(|grown| width * grown).collect();
        let total = widths.iter().sum::<f32>() + TAB_GAP * count.saturating_sub(1) as f32;
        let reach_id = egui::Id::new("arca-tab-reach");
        let reached = ctx
            .data(|data| data.get_temp::<f32>(reach_id))
            .unwrap_or(0.0);
        let drag_id = egui::Id::new("arca-tab-drag");
        let carried = ctx
            .data(|data| data.get_temp::<(u64, f32)>(drag_id))
            .and_then(|(id, grab)| {
                let from = labels.iter().position(|label| label.id == id)?;
                Some((from, grab))
            });
        if carried.is_none() || !can_change {
            ctx.data_mut(|data| data.remove::<(u64, f32)>(drag_id));
        }
        let carried = carried.filter(|_| can_change);
        let pointer = ctx.pointer_interact_pos().map(|pos| pos.x);
        egui::ScrollArea::horizontal()
            .id_salt("arca-tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_width(room)
            .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL)
            .show(ui, |ui| {
                let (strip, _) = ui.allocate_exact_size(
                    egui::vec2(total.max(reached), TAB_HEIGHT),
                    Sense::hover(),
                );
                let target = carried.zip(pointer).map(|((from, grab), x)| {
                    let middle = x - grab + width / 2.0;
                    let to = tab_slot(middle, strip.left(), width + TAB_GAP, count);
                    (from, to, x - grab)
                });
                let order = match target {
                    Some((from, to, _)) => tab_order(count, from, to),
                    None => (0..count).collect(),
                };
                let mut rects = vec![egui::Rect::NOTHING; count];
                let mut x = 0.0;
                for &index in &order {
                    let key = egui::Id::new(("arca-tab-x", labels[index].id));
                    let left = match target {
                        Some((from, _, left)) if from == index => {
                            let left = left.clamp(strip.left(), strip.right() - widths[index]);
                            ctx.animate_value_with_time(key, left - strip.left(), 0.0);
                            left
                        }
                        _ => strip.left() + ctx.animate_value_with_time(key, x, TAB_SLIDE),
                    };
                    rects[index] = egui::Rect::from_min_size(
                        egui::pos2(left, strip.top()),
                        egui::vec2(widths[index], TAB_HEIGHT),
                    );
                    x += widths[index] + TAB_GAP;
                }
                let reach = rects
                    .iter()
                    .map(|rect| rect.right() - strip.left())
                    .fold(0.0, f32::max);
                ctx.data_mut(|data| data.insert_temp(reach_id, reach));
                let mut drawn: Vec<usize> = (0..count).collect();
                if let Some((from, _, _)) = target {
                    drawn.retain(|index| *index != from);
                    drawn.push(from);
                }
                for index in drawn {
                    let label = &labels[index];
                    let rect = rects[index];
                    let carrying = target.is_some_and(|(from, _, _)| from == index);
                    let (response, done) = tab(
                        ui,
                        rect,
                        label,
                        index == active,
                        can_change,
                        carrying,
                        &p,
                        s,
                    );
                    if let Some(done) = done {
                        click = Some(match done {
                            Tab::Pick => TabClick::Pick(index),
                            Tab::Close => TabClick::Close(index),
                        });
                    }
                    if !can_change {
                        continue;
                    }
                    if response.drag_started() {
                        let origin = ctx.input(|i| i.pointer.press_origin());
                        if let Some(pos) = origin.or(response.interact_pointer_pos()) {
                            let grab = pos.x - rect.left();
                            ctx.data_mut(|data| data.insert_temp(drag_id, (label.id, grab)));
                        }
                    }
                    if response.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    if response.drag_stopped() {
                        if let Some((from, to, _)) = target.filter(|(from, ..)| *from == index) {
                            if from != to {
                                click = Some(TabClick::Move(from, to));
                            }
                        }
                        ctx.data_mut(|data| data.remove::<(u64, f32)>(drag_id));
                    }
                }
            });
        if icon_button(ui, icon::PLUS, s.new_tab, can_change).clicked() {
            click = Some(TabClick::New);
        }
        match click {
            Some(TabClick::Pick(index)) => self.switch_tab(index),
            Some(TabClick::Close(index)) => self.close_tab(index),
            Some(TabClick::New) => self.new_tab(None),
            Some(TabClick::Move(from, to)) => self.controller.move_tab(from, to),
            None => {}
        }
    }
}

/// The width tabs are drawn at. It follows the window at once, but for a
/// moment after a tab opens or closes it eases to the new width, so the tabs
/// that slide into place are not all resized under them in a single frame.
fn eased_width(ctx: &egui::Context, width: f32, count: usize) -> f32 {
    let id = egui::Id::new("arca-tab-count");
    let now = ctx.input(|input| input.time);
    let (seen, since) = ctx
        .data(|data| data.get_temp::<(usize, f64)>(id))
        .unwrap_or((count, f64::NEG_INFINITY));
    let since = if seen == count { since } else { now };
    ctx.data_mut(|data| data.insert_temp(id, (count, since)));
    let easing = if now - since < f64::from(TAB_SLIDE) {
        TAB_SLIDE
    } else {
        0.0
    };
    ctx.animate_value_with_time(egui::Id::new("arca-tab-width"), width, easing)
}

/// How far each tab has grown in since it was opened, from 0 to 1. The tabs
/// there when the strip is first drawn are taken as grown.
fn tab_growth(ctx: &egui::Context, labels: &[crate::controller::TabLabel]) -> Vec<f32> {
    let id = egui::Id::new("arca-tab-born");
    let now = ctx.input(|input| input.time);
    let known = ctx.data(|data| data.get_temp::<std::collections::HashMap<u64, f64>>(id));
    let first = known.is_none();
    let mut born = known.unwrap_or_default();
    born.retain(|tab, _| labels.iter().any(|label| label.id == *tab));
    let mut growing = false;
    let grown = labels
        .iter()
        .map(|label| {
            let start = *born
                .entry(label.id)
                .or_insert(if first { now - 1.0 } else { now });
            let done = ((now - start) as f32 / TAB_GROW).clamp(0.0, 1.0);
            growing |= done < 1.0;
            egui::emath::easing::cubic_out(done)
        })
        .collect();
    ctx.data_mut(|data| data.insert_temp(id, born));
    if growing {
        ctx.request_repaint();
    }
    grown
}

enum Tab {
    Pick,
    Close,
}

#[allow(clippy::too_many_arguments)]
fn tab(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    label: &crate::controller::TabLabel,
    front: bool,
    can_change: bool,
    carrying: bool,
    p: &theme::Palette,
    s: &'static Strings,
) -> (egui::Response, Option<Tab>) {
    let id = egui::Id::new(("arca-tab", label.id));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, front, &label.name)
    });
    if front && !carrying {
        let seen = egui::Id::new("arca-tab-front");
        if ui.data(|data| data.get_temp::<u64>(seen)) != Some(label.id) {
            ui.data_mut(|data| data.insert_temp(seen, label.id));
            response.scroll_to_me(None);
        }
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let hovered = response.hovered() || carrying;
    let fill = if front || carrying {
        hex(p.background)
    } else if hovered {
        theme::alpha(p.border, 0.35)
    } else {
        egui::Color32::TRANSPARENT
    };
    let corner = egui::CornerRadius {
        nw: 7,
        ne: 7,
        sw: 0,
        se: 0,
    };
    if carrying {
        painter.rect_filled(
            rect.translate(egui::vec2(0.0, 2.0)),
            corner,
            theme::alpha(p.border, 0.5),
        );
    }
    painter.rect_filled(rect, corner, fill);

    let close_size = 20.0;
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 6.0 - close_size / 2.0, rect.center().y),
        egui::vec2(close_size, close_size),
    );
    let glyph = if label.archive {
        icon::FILE_ARCHIVE
    } else {
        icon::FOLDER
    };
    let ink = if front || carrying {
        hex(p.text)
    } else {
        hex(p.muted)
    };
    match super::icons::system_icon(ui.ctx(), &label.name, !label.archive, 16.0) {
        Some(texture) => super::icons::paint(
            &painter,
            &texture,
            egui::pos2(rect.left() + 18.0, rect.center().y),
            16.0,
            false,
        ),
        None => {
            painter.text(
                egui::pos2(rect.left() + 10.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                glyph,
                theme::icon_font(15.0),
                hex(p.focus),
            );
        }
    }
    let text_left = rect.left() + 32.0;
    let text_room = (close_rect.left() - 4.0 - text_left).max(0.0);
    let galley = one_line(
        ui,
        &label.name,
        egui::TextStyle::Body.resolve(ui.style()),
        ink,
        text_room,
    );
    let elided = galley.elided;
    painter.galley(
        egui::pos2(text_left, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );

    let closing = ui.interact(close_rect, id.with("close"), Sense::click());
    closing.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, can_change, s.close_tab)
    });
    if front || hovered || closing.hovered() {
        if closing.hovered() {
            painter.rect_filled(close_rect, 4, theme::alpha(p.border, 0.6));
        }
        painter.text(
            close_rect.center(),
            egui::Align2::CENTER_CENTER,
            icon::X,
            theme::icon_font(12.0),
            ink,
        );
    }
    let closing = closing.on_hover_text(s.close_tab);
    let response = if elided && !carrying {
        response.on_hover_text(&label.name)
    } else {
        response
    };

    if !can_change {
        return (response, None);
    }
    if closing.clicked() || response.middle_clicked() {
        return (response, Some(Tab::Close));
    }
    if response.clicked() && !front {
        return (response, Some(Tab::Pick));
    }
    (response, None)
}
