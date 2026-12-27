//! The Notifications tab: what is on the phone right now, and everything that came before.

use crate::app_icons::AppIcons;
use crate::inbox::{describe_age, now, Item, Kind};
use crate::session::Phone;
use crate::history::Past;
use crate::toasts::Notification;
use crate::theme::{self, colors, glyph};
use crate::{motion, widgets};
use eframe::egui::{self, Align, Align2, FontId, Id, Layout, Rect, RichText, Sense, Ui, WidgetInfo, WidgetType};
use std::time::{Duration, Instant};

const ICON: f32 = 36.0;
/// The rest is in the history.
const MAX_LINES: usize = 8;
const AGES_CHANGE: Duration = Duration::from_secs(30);

/// Holds the kind that is shown, or nothing for all of them.
#[derive(Default)]
pub struct InboxPage {
    kind: Option<Kind>,
    shows_history: bool,
    /// Keys of what was just cleared here. They fade out before they are really gone.
    leaving: Vec<String>,
    leaving_since: Option<Instant>,
}

impl InboxPage {
    pub fn show(&mut self, ui: &mut Ui, phone: &Phone, icons: &mut AppIcons) {
        phone.inbox.mark_read();
        let leaving = self.leave(ui, phone);
        ui.ctx().request_repaint_after(AGES_CHANGE);
        if self.shows_history {
            self.history(ui, phone, icons);
        } else {
            self.current(ui, phone, icons, leaving);
        }
    }

    fn choices(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        widgets::segments(ui, "when", &[(false, "Now"), (true, "History")], &mut self.shows_history);
        ui.add_space(6.0);
        let kinds = [(None, "All"), (Some(Kind::Message), "Messages"), (Some(Kind::Call), "Calls"), (Some(Kind::Email), "Email"), (Some(Kind::Other), "Other")];
        widgets::segments(ui, "kinds", &kinds, &mut self.kind);
        ui.add_space(10.0);
    }

    /// Clearing here changes nothing on the phone.
    fn history(&mut self, ui: &mut Ui, phone: &Phone, icons: &mut AppIcons) {
        let items: Vec<Past> = phone.history.list().into_iter().filter(|past| self.kind.is_none_or(|kind| past.notification.kind == kind)).collect();
        ui.horizontal(|ui| {
            ui.label(theme::title("Notifications"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.kind.is_none() { "Clear history" } else { "Clear these" };
                if !items.is_empty() && widgets::button(ui, label).on_hover_text("Removes them from this PC for good").clicked() {
                    phone.history.remove(&items.iter().map(|past| past.id).collect::<Vec<_>>());
                }
            });
        });
        self.choices(ui);
        if items.is_empty() {
            theme::message(ui, glyph::BELL, "No history yet", "Everything that arrives is kept here for 30 days");
            return;
        }
        egui::ScrollArea::vertical().id_salt("history").auto_shrink(false).show(ui, |ui| {
            for (index, past) in items.iter().enumerate() {
                motion::row(ui, Id::new(("past", past.id)), index, 0.0, |ui| {
                    if notification_row(ui, phone, icons, &past.notification, "Remove from history") {
                        phone.history.remove(&[past.id]);
                    }
                });
            }
        });
    }

    fn current(&mut self, ui: &mut Ui, phone: &Phone, icons: &mut AppIcons, leaving: f32) {
        let items: Vec<Item> = phone.inbox.list().into_iter().filter(|item| self.kind.is_none_or(|kind| item.notification.kind == kind)).collect();
        ui.horizontal(|ui| {
            ui.label(theme::title("Notifications"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.kind.is_none() { "Clear all" } else { "Clear these" };
                let clearable = items.iter().filter(|item| item.notification.call.is_none());
                let keys: Vec<String> = clearable.map(|item| item.notification.key.clone()).collect();
                if !keys.is_empty() && widgets::button(ui, label).on_hover_text("Clears them on your phone too").clicked() {
                    self.clear(keys);
                }
            });
        });
        self.choices(ui);
        if items.is_empty() {
            theme::message(ui, glyph::BELL, "All clear", "New notifications from your phone appear here");
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (index, item) in items.iter().enumerate() {
                let key = &item.notification.key;
                let gone = if self.leaving.contains(key) { leaving } else { 0.0 };
                motion::row(ui, Id::new(("notification", key)), index, gone, |ui| {
                    if notification_row(ui, phone, icons, &item.notification, "Clear here and on your phone") {
                        self.clear(vec![key.clone()]);
                    }
                });
            }
        });
    }

    fn clear(&mut self, keys: Vec<String>) {
        self.leaving.extend(keys);
        self.leaving_since.get_or_insert_with(Instant::now);
    }

    /// Returns how far the cleared ones have left, from 0 to 1, and removes them at the end.
    fn leave(&mut self, ui: &Ui, phone: &Phone) -> f32 {
        let Some(since) = self.leaving_since else { return 0.0 };
        let gone = since.elapsed().as_secs_f32() / motion::LEAVE;
        ui.ctx().request_repaint();
        if gone < 1.0 && motion::moves() {
            return gone;
        }
        phone.clear_notifications(&std::mem::take(&mut self.leaving));
        self.leaving_since = None;
        0.0
    }
}

/// Clicking opens the app. Returns whether the button in the corner was clicked, which clears it.
fn notification_row(ui: &mut Ui, phone: &Phone, icons: &mut AppIcons, notification: &Notification, clears: &str) -> bool {
    let card = egui::Frame::new().fill(colors().raised).corner_radius(16).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            let (icon, _) = ui.allocate_exact_size(egui::Vec2::splat(ICON), Sense::hover());
            icons.paint(ui, &notification.package, &notification.app, icon);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 28.0);
                let age = describe_age(notification.time, now());
                ui.add(egui::Label::new(RichText::new(format!("{} · {age}", notification.app)).small().color(colors().muted)).truncate());
                if !notification.title.is_empty() {
                    ui.add(egui::Label::new(theme::strong(&notification.title)).truncate());
                }
                if !notification.text.is_empty() {
                    ui.add(egui::Label::new(&notification.text).wrap());
                }
                for line in notification.earlier.iter().take(MAX_LINES) {
                    ui.separator();
                    ui.label(RichText::new(describe_age(line.time, now())).small().color(colors().muted));
                    ui.add(egui::Label::new(&line.text).wrap());
                }
                if let Some(more) = notification.earlier.len().checked_sub(MAX_LINES).filter(|more| *more > 0) {
                    ui.label(RichText::new(format!("{more} more before these")).small().color(colors().muted));
                }
            });
        });
    });
    let area = card.response.rect;
    let row = ui.interact(area, ui.id().with("open"), Sense::click());
    row.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Open {}: {}", notification.app, notification.title)));
    let hover = motion::fade(ui.ctx(), row.id.with("hover"), row.contains_pointer() || row.has_focus());
    ui.painter().rect_stroke(area, 16.0, egui::Stroke::new(1.0_f32, colors().muted.gamma_multiply(hover)), egui::StrokeKind::Inside);

    if notification.call.is_some() {
        if row.clicked() {
            phone.request_app(notification.package.clone());
        }
        return false;
    }
    let corner = Rect::from_center_size(area.right_top() + egui::vec2(-20.0, 20.0), egui::Vec2::splat(28.0));
    let clear = ui.interact(corner, ui.id().with("clear"), Sense::click());
    clear.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Clear {}", notification.title)));
    let color = if clear.hovered() { colors().ink } else { colors().muted };
    ui.painter().text(corner.center(), Align2::CENTER_CENTER, glyph::CLOSE, FontId::proportional(11.0), color);
    let cleared = clear.on_hover_text(clears).clicked();
    if row.clicked() && !cleared {
        phone.request_app(notification.package.clone());
    }
    cleared
}
