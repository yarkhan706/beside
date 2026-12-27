//! What a new user sees: how to connect a phone to this PC for the first time.

use crate::invitation::Invitation;
use crate::qr;
use crate::session::{Pairing, Phone};
use crate::theme::{self, colors, glyph};
use crate::widgets;
use eframe::egui::{self, Align, Color32, Key, Layout, Rect, RichText, Sense, Ui};
use std::sync::Arc;
use std::time::Duration;

const CODE_LENGTH: usize = 6;
const WIDTH: f32 = 340.0;
const QR_WIDTH: f32 = 230.0;
/// Scanners need this many light squares around the code.
const QR_MARGIN: usize = 4;
/// Keeps telling the invitation that it is on the screen.
const SHOWN_INTERVAL: Duration = Duration::from_secs(2);
const TURN_ON: &str = "On your phone, open Beside and press Open Wireless debugging. Turn it on. Both devices need the same Wi-Fi.";
const SCAN: &str = "There, tap Pair device with QR code and scan this:";
const TYPE: &str = "There, tap Pair device with pairing code. Keep it open and type the code here:";

#[derive(Default)]
pub struct ConnectPage {
    invitation: Option<Arc<Invitation>>,
    types_code: bool,
    code: String,
    address: String,
}

impl ConnectPage {
    pub fn show(&mut self, ui: &mut Ui, phone: &Arc<Phone>) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space(24.0);
                ui.set_max_width(WIDTH.min(ui.available_width()));
                ui.label(theme::title("Connect your phone"));
                ui.add_space(12.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.label(format!("1.  {TURN_ON}"));
                    ui.add_space(4.0);
                    ui.label(format!("2.  {}", if self.types_code { TYPE } else { SCAN }));
                });
                ui.add_space(12.0);
                let pairing = phone.pairing();
                if self.types_code {
                    self.form(ui, phone, &pairing);
                } else {
                    self.invite(ui, phone, &pairing);
                }
                ui.add_space(8.0);
                say(ui, pairing, self.types_code);
                ui.add_space(8.0);
                let other = if self.types_code { "Scan a QR code instead" } else { "Type a code instead" };
                if widgets::button(ui, other).clicked() {
                    self.types_code ^= true;
                    self.invitation = None;
                }
            });
        });
    }

    fn invite(&mut self, ui: &mut Ui, phone: &Arc<Phone>, pairing: &Pairing) {
        let failed = matches!(pairing, Pairing::Failed(_));
        if self.invitation.as_ref().is_none_or(|invitation| invitation.is_used() && failed) {
            match Invitation::create(phone) {
                Ok(invitation) => self.invitation = Some(invitation),
                Err(error) => {
                    eprintln!("invitation: {error:#}");
                    self.types_code = true;
                }
            }
        }
        if let Some(invitation) = &self.invitation {
            invitation.show();
            ui.ctx().request_repaint_after(SHOWN_INTERVAL);
            paint_code(ui, &invitation.code);
        }
    }

    fn form(&mut self, ui: &mut Ui, phone: &Arc<Phone>, pairing: &Pairing) {
        let code = field(ui, &mut self.code, "Pairing code");
        self.code.retain(|c| c.is_ascii_digit());
        self.code.truncate(CODE_LENGTH);
        let mut entered = code.lost_focus();
        if *pairing == Pairing::NotSeen || !self.address.is_empty() {
            entered |= field(ui, &mut self.address, "IP address and port").lost_focus();
        }
        ui.add_space(6.0);
        let ready = self.code.len() == CODE_LENGTH && *pairing != Pairing::Working;
        let size = egui::vec2(ui.available_width(), 42.0);
        let clicked = widgets::main_button(ui, ready, glyph::CONNECT, "Connect", size);
        if clicked || (ready && entered && ui.input(|input| input.key_pressed(Key::Enter))) {
            phone.pair(self.code.clone(), self.address.clone());
        }
    }
}

fn say(ui: &mut Ui, pairing: Pairing, types_code: bool) {
    let (text, color) = match pairing {
        Pairing::Ready if types_code => return,
        Pairing::Ready => ("Waiting for your phone…".into(), colors().muted),
        Pairing::Working => ("Connecting…".into(), colors().muted),
        Pairing::Paired => ("Paired. Connecting…".into(), colors().muted),
        Pairing::NotSeen => ("Can't see your phone. Type the IP address and port shown under its code.".into(), colors().problem),
        Pairing::Failed(reason) => (reason, colors().problem),
    };
    ui.label(RichText::new(text).color(color));
}

/// Always dark on light, because not every scanner reads the reverse.
fn paint_code(ui: &mut Ui, code: &qr::Modules) {
    let per_point = ui.ctx().pixels_per_point();
    let squares = qr::SIZE + QR_MARGIN * 2;
    // Whole pixels keep the squares sharp and equal.
    let square = (QR_WIDTH * per_point / squares as f32).floor().max(1.0) / per_point;
    let (area, response) = ui.allocate_exact_size(egui::Vec2::splat(square * squares as f32), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, "QR code to scan with your phone"));
    let corner = ((area.min.to_vec2() * per_point).round() / per_point).to_pos2();
    ui.painter().rect_filled(Rect::from_min_size(corner, area.size()), 14.0, Color32::WHITE);
    let mut shape = egui::Mesh::default();
    for (y, row) in code.iter().enumerate() {
        for x in (0..qr::SIZE).filter(|x| row[*x]) {
            let place = egui::vec2((x + QR_MARGIN) as f32, (y + QR_MARGIN) as f32) * square;
            shape.add_colored_rect(Rect::from_min_size(corner + place, egui::Vec2::splat(square)), Color32::BLACK);
        }
    }
    ui.painter().add(shape);
}

fn field(ui: &mut Ui, text: &mut String, hint: &str) -> egui::Response {
    let margin = egui::Margin::symmetric(12, 10);
    ui.add(egui::TextEdit::singleline(text).hint_text(hint).margin(margin).desired_width(f32::INFINITY))
}
