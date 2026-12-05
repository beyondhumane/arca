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
    (room / count as f32).clamp(TAB_LEAST, TAB_MOST)
}

/// The slot a tab dragged to `x` lands in.
pub(crate) fn tab_slot(x: f32, left: f32, width: f32, count: usize) -> usize {
    if count == 0 || width <= 0.0 {
        return 0;
    }
    (((x - left) / width).floor().max(0.0) as usize).min(count - 1)
}

enum TabClick {
    Pick(usize),
    Close(usize),
    New,
    Move(usize, usize),
}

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
        let labels = self.controller.tab_labels();
        let active = self.controller.active_tab();
        let can_change = self.controller.can_change_tab() && self.modal_kind().is_none();
        let mut click = None;
        region(ui, egui::accesskit::Role::TabList, s.tabs_region);
        ui.spacing_mut().item_spacing.x = 2.0;
        let room = ui.available_width() - 36.0;
        let width = tab_width(room, labels.len());
        egui::ScrollArea::horizontal()
            .id_salt("arca-tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_width(room)
            .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL)
            .show(ui, |ui| {
                let left = ui.cursor().min.x;
                ui.horizontal(|ui| {
                    for (index, label) in labels.iter().enumerate() {
                        if let Some(done) =
                            tab(ui, label, index == active, can_change, width, &p, s)
                        {
                            click = Some(match done {
                                Tab::Pick => TabClick::Pick(index),
                                Tab::Close => TabClick::Close(index),
                                Tab::Dragged(x) => TabClick::Move(
                                    index,
                                    tab_slot(x, left, width + 2.0, labels.len()),
                                ),
                            });
                        }
                    }
                });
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

enum Tab {
    Pick,
    Close,
    Dragged(f32),
}

fn tab(
    ui: &mut egui::Ui,
    label: &crate::controller::TabLabel,
    front: bool,
    can_change: bool,
    width: f32,
    p: &theme::Palette,
    s: &'static Strings,
) -> Option<Tab> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, TAB_HEIGHT), Sense::hover());
    let id = egui::Id::new(("arca-tab", label.id));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, front, &label.name)
    });
    if front {
        let seen = egui::Id::new("arca-tab-front");
        if ui.data(|data| data.get_temp::<u64>(seen)) != Some(label.id) {
            ui.data_mut(|data| data.insert_temp(seen, label.id));
            response.scroll_to_me(None);
        }
    }
    let hovered = response.hovered();
    let fill = if front {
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
    ui.painter().rect_filled(rect, corner, fill);
    if front {
        ui.painter().hline(
            rect.x_range().shrink(6.0),
            rect.top() + 1.0,
            egui::Stroke::new(2.0, hex(p.focus)),
        );
    }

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
    let ink = if front { hex(p.text) } else { hex(p.muted) };
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        glyph,
        theme::icon_font(15.0),
        hex(p.focus),
    );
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
    ui.painter().galley(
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
            ui.painter()
                .rect_filled(close_rect, 4, theme::alpha(p.border, 0.6));
        }
        ui.painter().text(
            close_rect.center(),
            egui::Align2::CENTER_CENTER,
            icon::X,
            theme::icon_font(12.0),
            ink,
        );
    }
    let closing = closing.on_hover_text(s.close_tab);
    let response = if elided {
        response.on_hover_text(&label.name)
    } else {
        response
    };

    if !can_change {
        return None;
    }
    if closing.clicked() || response.middle_clicked() {
        return Some(Tab::Close);
    }
    if response.dragged() && response.drag_delta().x.abs() > 0.0 {
        if let Some(pos) = response.interact_pointer_pos() {
            if !rect.contains(egui::pos2(pos.x, rect.center().y)) {
                return Some(Tab::Dragged(pos.x));
            }
        }
    }
    if response.clicked() && !front {
        return Some(Tab::Pick);
    }
    None
}
