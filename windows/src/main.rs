#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
mod app;
mod app_icons;
mod audio;
mod clipboard;
mod color;
mod companion;
mod connect_page;
mod decoder;
mod device;
mod direct;
mod file_picker;
mod files_page;
mod fluid;
mod hidden_screen;
mod history;
mod icon;
mod inbox;
mod inbox_page;
mod invitation;
mod known;
mod lock;
mod motion;
mod pictures;
mod protocol;
mod qr;
mod session;
mod settings;
mod theme;
mod toasts;
mod transfer;
mod transfers;
mod tray;
mod updates;
mod water;
mod widgets;

use eframe::egui::{IconData, ViewportBuilder};

fn main() -> eframe::Result {
    let arguments: Vec<String> = std::env::args().collect();
    let show_stats = arguments.iter().any(|argument| argument == "--stats");
    // "--open com.whatsapp" opens that app as soon as the phone connects.
    let open_first = arguments.iter().skip_while(|argument| *argument != "--open").nth(1).cloned();
    // "--quit" ends a Beside that is already running, also when only its tray icon is left.
    let quit = arguments.iter().any(|argument| argument == "--quit");
    if !tray::is_first_instance(quit) || quit {
        return Ok(());
    }
    let window_icon = IconData { rgba: icon::pixels(icon::SIZE), width: icon::SIZE, height: icon::SIZE };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_title("Beside").with_icon(window_icon).with_inner_size([720.0, 840.0]).with_min_inner_size([440.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("Beside", options, Box::new(move |context| Ok(Box::new(app::BesideApp::new(context, show_stats, open_first)))))
}
