//! The Files tab: what went between the phone and this PC.

use crate::session::{Phone, Status};
use crate::theme::{self, colors, glyph};
use crate::transfers::{State, Transfer};
use crate::{motion, transfer, widgets};
use eframe::egui::{self, Align, Id, Layout, RichText, Ui};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::Arc;

const SEND_BUTTON: egui::Vec2 = egui::vec2(260.0, 42.0);

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    All,
    FromPhone,
    ToPhone,
}

pub struct FilesPage {
    shown: Shown,
}

impl Default for FilesPage {
    fn default() -> Self {
        Self { shown: Shown::All }
    }
}

impl FilesPage {
    pub fn show(&mut self, ui: &mut Ui, phone: &Arc<Phone>) {
        ui.horizontal(|ui| {
            ui.label(theme::title("Files"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, "Received files").clicked() {
                    open_received_folder(phone);
                }
            });
        });
        ui.add_space(6.0);
        send_card(ui, phone);
        ui.add_space(10.0);
        widgets::segments(ui, "files", &[(Shown::All, "All"), (Shown::FromPhone, "From phone"), (Shown::ToPhone, "To phone")], &mut self.shown);
        ui.add_space(10.0);
        let wanted = |transfer: &Transfer| match self.shown {
            Shown::All => true,
            Shown::FromPhone => transfer.to_pc,
            Shown::ToPhone => !transfer.to_pc,
        };
        let transfers: Vec<Transfer> = phone.transfers.list().into_iter().filter(wanted).collect();
        if transfers.is_empty() {
            theme::message(ui, glyph::FOLDER, "Nothing here yet", "What you send and receive shows up here");
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (index, transfer) in transfers.iter().enumerate() {
                motion::row(ui, Id::new(("transfer", transfer.id)), index, 0.0, |ui| {
                    egui::Frame::new().fill(colors().raised).corner_radius(16).inner_margin(14).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        file_row(ui, transfer);
                    });
                });
            }
        });
    }
}

/// Choosing or dropping files sends them at once.
fn send_card(ui: &mut Ui, phone: &Arc<Phone>) {
    egui::Frame::new().fill(colors().raised).corner_radius(18).inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            let connected = phone.status() == Status::Connected;
            let size = egui::vec2(ui.available_width().min(SEND_BUTTON.x), SEND_BUTTON.y);
            if widgets::main_button(ui, connected, glyph::SEND, "Choose files to send", size) {
                phone.choose_files();
            }
            let hint = if connected { "Or drop them anywhere in this window" } else { "You can send when your phone is connected" };
            ui.label(RichText::new(hint).small().color(colors().muted));
        });
    });
}

fn file_row(ui: &mut Ui, transfer: &Transfer) {
    let direction = if transfer.to_pc { glyph::DOWNLOAD } else { glyph::UPLOAD };
    ui.horizontal(|ui| {
        ui.label(direction);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            match &transfer.state {
                State::Saved(path) if widgets::card_button(ui, "Show").clicked() => {
                    run_explorer(&format!("/select,\"{}\"", path.display()));
                }
                State::Text(text) if widgets::card_button(ui, "Copy").clicked() => ui.ctx().copy_text(text.clone()),
                _ => {}
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(&transfer.name).truncate()));
        });
    });
    let color = if matches!(transfer.state, State::Failed(_)) { colors().problem } else { colors().muted };
    ui.add(egui::Label::new(RichText::new(transfer.state.describe()).small().color(color)).truncate());
    if let State::Moving { done, total } = transfer.state {
        let part = total.filter(|total| *total > 0 && done > 0).map(|total| done as f32 / total as f32);
        widgets::progress(ui, Id::new(("progress", transfer.id)), part);
    }
}

fn open_received_folder(phone: &Phone) {
    let opened = transfer::received_folder().and_then(|folder| {
        std::fs::create_dir_all(&folder)?;
        run_explorer(&format!("\"{}\"", folder.display()));
        Ok(())
    });
    if let Err(error) = opened {
        phone.notify(format!("Couldn't open the folder: {error}"));
    }
}

fn run_explorer(arguments: &str) {
    if let Err(error) = Command::new("explorer.exe").raw_arg(arguments).spawn() {
        eprintln!("explorer: {error}");
    }
}
