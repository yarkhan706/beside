//! Beside's own controls. What is selected flows from place to place like a drop.

use crate::fluid::{drop, paint_column, paint_pair, paint_row};
use crate::motion::{self, fade, follow, pressed_size, scaled, Pace};
use crate::theme::colors;
use crate::water;
use eframe::egui::{self, Align2, Color32, FontId, Id, Rect, Response, Sense, Stroke, Ui, WidgetInfo, WidgetType};

const TAB_SIZE: f32 = 46.0;
const TAB_GAP: f32 = 10.0;
const TAB_DROP: f32 = 21.0;
const SEGMENT_HEIGHT: f32 = 34.0;
const SEGMENT_PADDING: f32 = 15.0;
const SWITCH: egui::Vec2 = egui::vec2(46.0, 26.0);
const SWITCH_ROW: f32 = 54.0;
const PROGRESS_HEIGHT: f32 = 12.0;
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_PADDING: egui::Vec2 = egui::vec2(14.0, 6.0);
const ICON_BUTTON: egui::Vec2 = egui::vec2(36.0, 32.0);

pub struct Tab {
    pub glyph: &'static str,
    pub label: &'static str,
    pub unread: usize,
}

/// A column of icons. Returns the one that was clicked.
pub fn tabs(ui: &mut Ui, tabs: &[Tab], selected: usize) -> Option<usize> {
    let top = ui.cursor().top() + TAB_SIZE / 2.0;
    let x = ui.max_rect().center().x;
    let wanted = top + selected as f32 * (TAB_SIZE + TAB_GAP);
    let water = water::flow(ui.ctx(), ui.id().with("tab water"), wanted, TAB_DROP);
    let covers = paint_column(ui.painter(), x, water, TAB_DROP, colors().ink);

    let mut clicked = None;
    for (index, tab) in tabs.iter().enumerate() {
        let center = egui::pos2(x, top + index as f32 * (TAB_SIZE + TAB_GAP));
        let area = Rect::from_center_size(center, egui::Vec2::splat(TAB_SIZE));
        let response = ui.interact(area, ui.id().with(tab.label), Sense::click());
        response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, index == selected, tab.label));
        let covered = covers(center.y);
        let hover = fade(ui.ctx(), response.id.with("hover"), response.hovered() && index != selected);
        let color = colors().ink.lerp_to_gamma(colors().on_ink, covered);
        // Never larger than normal at rest, because that would blur the icon.
        let pressed = pressed_size(ui, &response);
        scaled(ui, center, pressed, |ui| {
            // It grows from the middle, like a drop that surfaces.
            ui.painter().circle_filled(center, TAB_DROP * (0.7 + 0.3 * hover), colors().raised.gamma_multiply(hover * (1.0 - covered)));
            ui.painter().text(center, Align2::CENTER_CENTER, tab.glyph, FontId::proportional(18.0), color);
        });
        paint_badge(ui, response.id.with("badge"), center + egui::vec2(14.0, -14.0), tab.unread);
        paint_focus(ui, &response, area, TAB_SIZE / 2.0);
        if response.on_hover_text(tab.label).clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

/// Grows out of nothing when the first unread item arrives.
fn paint_badge(ui: &Ui, id: Id, center: egui::Pos2, count: usize) {
    let size = follow(ui.ctx(), id, if count > 0 { 1.0 } else { 0.0 }, Pace::Quick);
    if count == 0 {
        return;
    }
    let text = if count > 99 { "99".into() } else { count.to_string() };
    ui.painter().circle_filled(center, 10.0 * size, colors().panel);
    ui.painter().circle_filled(center, 8.5 * size, colors().ink);
    ui.painter().text(center, Align2::CENTER_CENTER, text, FontId::proportional(10.0), colors().on_ink.gamma_multiply(size.min(1.0)));
}

fn paint_focus(ui: &Ui, response: &Response, area: Rect, corner: f32) {
    if response.has_focus() {
        ui.painter().rect_stroke(area, corner, Stroke::new(1.5_f32, colors().muted), egui::StrokeKind::Outside);
    }
}

/// A row of choices with one selected. The mark flows to a new one like water.
pub fn segments<T: Copy + PartialEq>(ui: &mut Ui, name: &str, choices: &[(T, &str)], selected: &mut T) {
    let font = FontId::proportional(13.0);
    let widths: Vec<f32> = choices
        .iter()
        .map(|(_, label)| ui.fonts(|fonts| fonts.layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE)).size().x + SEGMENT_PADDING * 2.0)
        .collect();
    let (area, _) = ui.allocate_exact_size(egui::vec2(widths.iter().sum(), SEGMENT_HEIGHT), Sense::hover());
    ui.painter().rect_filled(area, SEGMENT_HEIGHT / 2.0, colors().raised);

    let id = ui.id().with(name);
    let mut left = area.left();
    let mut places = Vec::new();
    for ((choice, label), width) in choices.iter().zip(&widths) {
        let place = Rect::from_min_size(egui::pos2(left, area.top()), egui::vec2(*width, SEGMENT_HEIGHT));
        let response = ui.interact(place, id.with(label), Sense::click());
        if response.clicked() {
            *selected = *choice;
        }
        places.push((place, response));
        left = place.right();
    }
    let index = choices.iter().position(|(choice, _)| choice == selected).unwrap_or(0);
    let wanted = places[index].0.shrink(3.0);
    // Measured from the left of the page, so that moving the whole row is not animated.
    let origin = ui.max_rect().left();
    let mut water = water::flow(ui.ctx(), id.with("water"), wanted.center().x - origin, wanted.width() / 2.0);
    water.front += origin;
    water.back += origin;
    let width = |name: &str, pace| egui::vec2(follow(ui.ctx(), id.with(name), wanted.width(), pace), wanted.height());
    let marks = paint_row(ui.painter(), wanted.center().y, water, [width("front", Pace::Quick), width("back", Pace::Trailing)], colors().ink);
    for (at, ((_, label), (place, response))) in choices.iter().zip(&places).enumerate() {
        response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, at == index, *label));
        let inside = marks.map(|mark| (mark.intersect(*place).width() / wanted.width()).clamp(0.0, 1.0) * (mark.height() / wanted.height()).min(1.0));
        let inside = inside[0].max(inside[1]);
        let hover = fade(ui.ctx(), response.id.with("hover"), response.hovered());
        let still = colors().muted.lerp_to_gamma(colors().ink, hover);
        ui.painter().text(place.center(), Align2::CENTER_CENTER, label, font.clone(), still.lerp_to_gamma(colors().on_ink, inside));
        paint_focus(ui, response, *place, SEGMENT_HEIGHT / 2.0);
    }
}

/// A line with a switch at its end. Returns whether it was clicked.
pub fn switch(ui: &mut Ui, label: &str, detail: &str, on: bool) -> bool {
    let (area, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), SWITCH_ROW), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, label));
    let track = Rect::from_center_size(egui::pos2(area.right() - SWITCH.x / 2.0, area.center().y), SWITCH);
    let ends = [track.left() + 13.0, track.right() - 13.0];
    let target = ends[usize::from(on)] - track.left();
    let front = track.left() + follow(ui.ctx(), response.id.with("front"), target, Pace::Quick);
    let back = track.left() + follow(ui.ctx(), response.id.with("back"), target, Pace::Trailing);
    let strength = fade(ui.ctx(), response.id.with("on"), on);
    let track_color = colors().hovered.lerp_to_gamma(colors().ink, strength);
    let drop_color = colors().muted.lerp_to_gamma(colors().on_ink, strength);
    ui.painter().rect_filled(track, SWITCH.y / 2.0, track_color);
    let y = track.center().y;
    // The drop swells under the finger, like the ones on the phone.
    let pressed = follow(ui.ctx(), response.id.with("pressed"), if response.is_pointer_button_down_on() { 1.0 } else { 0.0 }, Pace::Quick);
    let size = 7.0 + 2.0 * strength + 1.5 * pressed;
    paint_pair(ui.painter(), drop(front, y, size), drop(back, y, size - (front - back).abs() * 0.2), 2.4, drop_color);
    paint_focus(ui, &response, area.expand2(egui::vec2(6.0, 0.0)), 12.0);

    let text = ui.painter().with_clip_rect(area.with_max_x(track.left() - 12.0).intersect(ui.clip_rect()));
    let middle = area.left_center();
    text.text(middle - egui::vec2(0.0, 9.0), Align2::LEFT_CENTER, label, FontId::proportional(14.0), colors().ink);
    text.text(middle + egui::vec2(0.0, 10.0), Align2::LEFT_CENTER, detail, FontId::proportional(12.0), colors().muted);
    response.clicked()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Flow {
    None,
    ToPc,
    ToPhone,
}

/// The small drop is the phone and the big one the PC. They join when connected, and files travel between them.
pub fn connection(ui: &mut Ui, connected: bool, flow: Flow) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(56.0, 28.0), Sense::hover());
    let apart = if connected { 24.0 } else { 36.0 };
    let apart = follow(ui.ctx(), ui.id().with("apart"), apart, Pace::Trailing);
    let y = area.center().y;
    let pc = drop(area.right() - 11.0, y, 9.0);
    let phone = drop(pc.center.x - apart, y, 5.5);
    let color = colors().muted.lerp_to_gamma(colors().ink, fade(ui.ctx(), ui.id().with("connected"), connected));
    paint_pair(ui.painter(), phone, pc, 2.4, color);
    if flow == Flow::None || !motion::moves() {
        return;
    }
    let along = (ui.input(|input| input.time) * 0.8).fract() as f32;
    let along = if flow == Flow::ToPc { along } else { 1.0 - along };
    let moving = drop(phone.center.x + (pc.center.x - phone.center.x) * along, y, 5.0 * (std::f32::consts::PI * along).sin());
    paint_pair(ui.painter(), phone, moving, 1.8, color);
    paint_pair(ui.painter(), moving, pc, 1.8, color);
    ui.ctx().request_repaint();
}

/// A line that fills up behind a drop. Without a known end, the drop wanders.
pub fn progress(ui: &mut Ui, id: Id, done: Option<f32>) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), PROGRESS_HEIGHT), Sense::hover());
    let (start, end, y) = (area.left() + 5.0, area.right() - 5.0, area.center().y);
    let line = |from: f32, to: f32, color| {
        let line = Rect::from_min_max(egui::pos2(from - 2.0, y - 2.0), egui::pos2(to + 2.0, y + 2.0));
        ui.painter().rect_filled(line, 2.0, color);
    };
    line(start, end, colors().hovered);
    let (front, back) = match done {
        Some(done) => {
            let target = done.clamp(0.0, 1.0);
            let front = start + (end - start) * follow(ui.ctx(), id.with("front"), target, Pace::Trailing).clamp(0.0, 1.0);
            line(start, front, colors().ink);
            (front, (front - 9.0).max(start))
        }
        None if motion::moves() => {
            ui.ctx().request_repaint();
            let time = ui.input(|input| input.time) * 1.8;
            let place = |time: f64| start + (end - start) * (0.5 - 0.5 * time.cos() as f32);
            (place(time), place(time - 0.12))
        }
        None => (start, start),
    };
    paint_pair(ui.painter(), drop(front, y, 5.0), drop(back, y, 2.5), 2.6, colors().ink);
}

/// A button that answers at once: it lights up under the pointer and gives way when pressed.
pub fn button(ui: &mut Ui, text: &str) -> Response {
    paint_button(ui, text, text, egui::Vec2::ZERO, colors().raised)
}

/// The same, for on top of a card.
pub fn card_button(ui: &mut Ui, text: &str) -> Response {
    paint_button(ui, text, text, egui::Vec2::ZERO, colors().hovered)
}

/// `label` is the name for screen readers. A disabled button only shows.
pub fn large_button(ui: &mut Ui, enabled: bool, glyph: &str, label: &str, size: egui::Vec2) -> bool {
    ui.add_enabled_ui(enabled, |ui| paint_button(ui, &format!("{glyph}  {label}"), label, size, colors().raised).clicked()).inner
}

/// The one thing a page is for.
pub fn main_button(ui: &mut Ui, enabled: bool, glyph: &str, label: &str, size: egui::Vec2) -> bool {
    ui.add_enabled_ui(enabled, |ui| paint_button(ui, &format!("{glyph}  {label}"), label, size, colors().ink).clicked()).inner
}

/// Only an icon. The label is its tooltip and its name for screen readers.
pub fn icon_button(ui: &mut Ui, glyph: &str, label: &str) -> Response {
    paint_button(ui, glyph, label, ICON_BUTTON, Color32::TRANSPARENT).on_hover_text(label)
}

fn paint_button(ui: &mut Ui, text: &str, label: &str, smallest: egui::Vec2, fill: Color32) -> Response {
    let written = if fill == colors().ink { colors().on_ink } else { colors().ink };
    let text = ui.painter().layout_no_wrap(text.into(), FontId::proportional(14.0), written);
    let size = (text.size() + BUTTON_PADDING * 2.0).max(smallest).max(egui::vec2(0.0, BUTTON_HEIGHT));
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    let hover = fade(ui.ctx(), response.id.with("hover"), response.hovered());
    let lit = if fill == colors().ink {
        fill.lerp_to_gamma(colors().background, 0.18)
    } else if fill == colors().hovered {
        fill.lerp_to_gamma(colors().ink, 0.14)
    } else {
        colors().hovered
    };
    let pressed = pressed_size(ui, &response);
    scaled(ui, area.center(), pressed, |ui| {
        ui.painter().rect_filled(area, area.height() / 2.0, fill.lerp_to_gamma(lit, hover));
        ui.painter().galley(area.center() - text.size() / 2.0, text, written);
    });
    paint_focus(ui, &response, area, area.height() / 2.0);
    response
}
