//! The single Beside window: the tabs, and the phone's apps and screen.

use crate::adb::PhoneApp;
use crate::app_icons::AppIcons;
use crate::lock::{AppLock, Purpose};
use crate::protocol::{self, Position, Size, TouchAction, KEY_BACK, META_CTRL, META_SHIFT};
use crate::session::{fit, Phone, Status};
use crate::settings::Settings;
use crate::connect_page::ConnectPage;
use crate::files_page::FilesPage;
use crate::inbox::Call;
use crate::inbox_page::InboxPage;
use crate::motion::{self, Pace};
use crate::theme::{self, colors, glyph, Appearance};
use crate::updates::{self, Updates, Version};
use crate::widgets::{self, Flow, Tab};
use crate::{device, toasts, tray};
use eframe::egui::{self, Align, Color32, Event, Key, Layout, Modifiers, RichText, Sense, TextureHandle, TextureOptions};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

const RAIL_WIDTH: f32 = 64.0;
const APP_LIST_WIDTH: f32 = 220.0;
const APP_LIST_WIDTHS: std::ops::RangeInclusive<f32> = 170.0..=340.0;
const ROW_HEIGHT: f32 = 42.0;
const ROW_ICON: f32 = 28.0;
const HEADER_HEIGHT: f32 = 48.0;
const NAV_HEIGHT: f32 = 52.0;
/// Of a call, and of the news about a newer Beside.
const BAR_HEIGHT: f32 = 58.0;
const NAV_BUTTON: egui::Vec2 = egui::vec2(104.0, 36.0);
const SCREEN_MARGIN: f32 = 12.0;
const SCREEN_CORNER: u8 = 18;
const RESIZE_STEP: f32 = 1.12;
const SMALLEST_SCREEN: f32 = 360.0;
/// Room for the taskbar and the window's title when enlarging.
const DESKTOP_MARGIN: f32 = 90.0;
/// A page appears faster than anyone waits for it.
const PAGE_DISTANCE: f32 = 22.0;
const POINTS_PER_SCROLL_STEP: f32 = 50.0;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Apps,
    Files,
    Notifications,
    Settings,
}

const PAGES: [(Page, &str, &str); 4] = [
    (Page::Apps, glyph::APPS, "Apps"),
    (Page::Files, glyph::FOLDER, "Files"),
    (Page::Notifications, glyph::BELL, "Notifications"),
    (Page::Settings, glyph::SETTINGS, "Settings"),
];

pub struct BesideApp {
    phone: Arc<Phone>,
    screen: Option<TextureHandle>,
    icons: AppIcons,
    app_list_width: f32,
    opened_at: Instant,
    /// Kept while the message fades out.
    last_notice: String,
    video: Size,
    search: String,
    focus_search: bool,
    page: Page,
    /// How far below its place a new page starts, or above it when negative.
    page_from: f32,
    files: FilesPage,
    inbox: InboxPage,
    connect: ConnectPage,
    /// Asked to forget the phone, and not yet answered whether that is certain.
    confirms_forgetting: bool,
    pc_name: String,
    show_apps: bool,
    open_app: Option<PhoneApp>,
    /// Apps opened since connecting, newest first.
    recent: Vec<PhoneApp>,
    settings: Settings,
    updates: Updates,
    lock: AppLock,
    /// Where the pointer holds down the phone's screen.
    touching: Option<Position>,
    /// The user went on here although the phone is in use.
    continues_here: bool,
    had_focus: bool,
    /// Whether the keyboard gave text since V was last released. See send_keys.
    got_text: bool,
    explained_tray: bool,
}

/// What the user picked in the app list.
enum Choice {
    Open(PhoneApp),
    Close(PhoneApp),
}

impl BesideApp {
    pub fn new(context: &eframe::CreationContext, show_stats: bool, open_first: Option<String>) -> Self {
        theme::apply(&context.egui_ctx);
        let window = window_handle(context);
        let phone = Phone::new(context.egui_ctx.clone(), window, show_stats);
        let settings = Settings::load();
        apply_settings(&phone, &settings);
        theme::choose(&context.egui_ctx, settings.appearance);
        if let Some(package) = open_first {
            phone.request_app(package);
        }
        phone.start();
        start_tray(&phone);
        let updates = Updates::default();
        updates.start(settings.update_notices, context.egui_ctx.clone());
        let drawing = phone.clone();
        tray::keep_drawing(window, move || drawing.drawn.swap(false, Ordering::Relaxed));
        Self {
            phone,
            screen: None,
            icons: AppIcons::default(),
            app_list_width: APP_LIST_WIDTH,
            opened_at: Instant::now(),
            last_notice: String::new(),
            video: Size { width: 720, height: 1600 },
            search: String::new(),
            focus_search: true,
            show_apps: true,
            page: Page::Apps,
            page_from: PAGE_DISTANCE,
            files: FilesPage::default(),
            inbox: InboxPage::default(),
            connect: ConnectPage::default(),
            confirms_forgetting: false,
            pc_name: device::pc_name(),
            open_app: None,
            recent: Vec::new(),
            lock: AppLock::new(window, settings.app_lock),
            settings,
            updates,
            touching: None,
            continues_here: false,
            had_focus: false,
            got_text: false,
            explained_tray: false,
        }
    }

    fn open(&mut self, app: PhoneApp) {
        if self.phone.status() == Status::Connected {
            self.phone.start_app(&app.package);
            self.recent.retain(|recent| *recent != app);
            self.recent.insert(0, app.clone());
            self.open_app = Some(app);
            self.go_to(Page::Apps);
            self.opened_at = Instant::now();
        }
    }

    fn go_to(&mut self, page: Page) {
        if self.page != page {
            // The new page comes from the side of its tab.
            let place = |wanted: Page| PAGES.iter().position(|(page, ..)| *page == wanted);
            self.page_from = if place(page) > place(self.page) { PAGE_DISTANCE } else { -PAGE_DISTANCE };
            self.page = page;
        }
    }

    fn close(&mut self, app: PhoneApp) {
        self.recent.retain(|recent| *recent != app);
        if self.open_app.as_ref() == Some(&app) {
            self.go_home();
        }
        self.phone.close_app(app);
    }

    fn open_requested_app(&mut self) {
        if let (Some(app), Status::Connected) = (self.phone.requested_app(), self.phone.status()) {
            self.phone.finish_app_request();
            self.open(app);
        }
    }

    /// The close button leaves Beside running near the clock. Its menu there has Quit.
    fn keep_running_when_closed(&mut self, context: &egui::Context) {
        if !context.input(|input| input.viewport().close_requested()) {
            return;
        }
        context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if self.settings.app_lock {
            self.lock.lock();
        }
        self.open_app = None;
        self.recent.clear();
        self.phone.hide_window();
        if !std::mem::replace(&mut self.explained_tray, true) {
            toasts::announce("Beside is still running", "Find it near the clock. Right-click it there to quit.");
        }
    }

    fn lock_now(&mut self) {
        self.lock.lock();
        if self.open_app.is_some() {
            self.go_home();
        }
    }

    fn update_lock(&mut self, context: &egui::Context) {
        if let Some((purpose, confirmed)) = self.lock.answer() {
            match (purpose, confirmed) {
                (Purpose::TurnOn, true) => self.set_app_lock(true),
                (Purpose::TurnOff, true) => self.set_app_lock(false),
                (Purpose::Unlock, true) => {}
                (_, false) => self.phone.notify("Windows Hello didn't confirm it was you"),
            }
        }
        let used = context.input(|input| !input.events.is_empty());
        if self.lock.is_overdue(used) && self.settings.app_lock {
            self.lock_now();
        }
    }

    fn set_app_lock(&mut self, on: bool) {
        self.settings.app_lock = on;
        self.settings_changed();
        self.phone.notify(if on { "App lock is on" } else { "App lock is off" });
    }

    /// After forgetting the phone, everything is as on the first day.
    fn start_over(&mut self, context: &egui::Context) {
        self.settings = Settings::default();
        self.settings_changed();
        theme::choose(context, self.settings.appearance);
        self.lock.start_over();
        self.connect = ConnectPage::default();
        self.confirms_forgetting = false;
        self.open_app = None;
        self.recent.clear();
        self.search.clear();
        self.screen = None;
        self.go_to(Page::Apps);
    }

    fn is_paused(&self) -> bool {
        self.settings.pause_in_use && self.phone.is_in_use() && !self.continues_here
    }

    /// Lifts the finger when the phone's screen goes away under it.
    fn let_go(&mut self) {
        if let Some(position) = self.touching.take() {
            self.phone.send(protocol::touch(TouchAction::Up, position));
        }
    }

    fn settings_changed(&self) {
        apply_settings(&self.phone, &self.settings);
        self.updates.turn(self.settings.update_notices);
        if let Err(error) = self.settings.save() {
            self.phone.notify(format!("Couldn't save settings: {error}"));
        }
    }

    fn send_dropped_files(&mut self, context: &egui::Context) {
        let files: Vec<_> = context.input(|input| input.raw.dropped_files.iter().filter_map(|file| file.path.clone()).collect());
        if !files.is_empty() {
            self.phone.send_files(files);
            self.go_to(Page::Files);
        }
    }

    fn go_home(&mut self) {
        self.phone.go_home();
        self.open_app = None;
        self.show_apps = true;
        self.focus_search = true;
        self.search.clear();
    }

    fn go_back(&self) {
        self.phone.send(protocol::key_press(KEY_BACK, 0));
    }

    fn receive_picture(&mut self, context: &egui::Context) {
        let Some((picture, more_waiting)) = self.phone.pictures.next() else { return };
        if more_waiting {
            context.request_repaint();
        }
        self.video = Size { width: picture.size[0] as u32, height: picture.size[1] as u32 };
        match &mut self.screen {
            Some(screen) => screen.set(picture, TextureOptions::LINEAR),
            None => self.screen = Some(context.load_texture("phone", picture, TextureOptions::LINEAR)),
        }
    }

    fn share_clipboard_on_focus(&mut self, context: &egui::Context) {
        let focused = context.input(|input| input.focused);
        if focused && !self.had_focus {
            self.phone.share_pc_clipboard();
        }
        self.had_focus = focused;
    }

    fn rail(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        let tab = |(page, glyph, label): (Page, &'static str, &'static str)| {
            let unread = if page == Page::Notifications && self.page != page { self.phone.inbox.unread() } else { 0 };
            Tab { glyph, label, unread }
        };
        let selected = PAGES.iter().position(|(page, ..)| *page == self.page).unwrap_or(0);
        match widgets::tabs(ui, &PAGES.map(tab), selected).map(|index| PAGES[index].0) {
            // Clicking Apps again makes room for the phone.
            Some(Page::Apps) if self.page == Page::Apps => self.show_apps = !self.show_apps,
            Some(page) => self.go_to(page),
            None => {}
        }
        if self.settings.app_lock {
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                ui.add_space(10.0);
                if widgets::icon_button(ui, glyph::LOCK, "Lock").clicked() {
                    self.lock_now();
                }
            });
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, status: &Status) {
        ui.horizontal_centered(|ui| {
            let flow = match self.phone.transfers.moving() {
                (true, _) => Flow::ToPc,
                (false, true) => Flow::ToPhone,
                _ => Flow::None,
            };
            widgets::connection(ui, *status == Status::Connected, flow);
            let text = match (status, flow) {
                (Status::Connected, Flow::ToPc) => "Receiving…",
                (Status::Connected, Flow::ToPhone) => "Sending…",
                (Status::Connected, Flow::None) => "Connected",
                (Status::Connecting, _) => "Connecting…",
                (Status::Waiting(_), _) => "Reconnecting…",
                (Status::Disconnected, _) => "Disconnected",
            };
            let text = if self.phone.has_phone() { format!("{} · {text}", self.phone.name()) } else { "No phone yet".into() };
            motion::appear(ui, egui::Id::new(("status", &text)), egui::vec2(0.0, 5.0), |ui| {
                ui.add(egui::Label::new(RichText::new(text).color(colors().muted)).truncate());
            });
            if self.page != Page::Apps {
                return;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if self.open_app.is_some() {
                    let (icon, label) = if self.settings.sound_here {
                        (glyph::SOUND, "Sound plays here. Click to keep it on the phone")
                    } else {
                        (glyph::NO_SOUND, "Sound stays on the phone. Click to play it here")
                    };
                    if widgets::icon_button(ui, icon, label).clicked() {
                        self.settings.sound_here ^= true;
                        self.settings_changed();
                    }
                }
                if widgets::icon_button(ui, glyph::LARGER, "Larger phone screen").clicked() {
                    self.resize_screen(ui.ctx(), RESIZE_STEP);
                }
                if widgets::icon_button(ui, glyph::SMALLER, "Smaller phone screen").clicked() {
                    self.resize_screen(ui.ctx(), 1.0 / RESIZE_STEP);
                }
            });
        });
    }

    /// A call on the phone, above every page for as long as it lasts.
    fn call_bar(&mut self, context: &egui::Context, frame: egui::Frame) {
        for call in self.phone.inbox.calls() {
            let rings = call.call == Some(Call::Ringing);
            let id = egui::Id::new(("call", &call.key));
            let bar = egui::TopBottomPanel::top(id).exact_height(BAR_HEIGHT).show_separator_line(false).frame(frame.fill(colors().raised));
            bar.show(context, |ui| {
                let detail = if rings { format!("{} · Incoming call", call.app) } else { format!("{} · In a call on your phone", call.app) };
                let name = if call.title.is_empty() { &call.app } else { &call.title };
                device_row(ui, glyph::CALL, name, &detail, |ui| {
                    if widgets::card_button(ui, if rings { "Decline" } else { "End call" }).clicked() {
                        self.phone.end_call(&call);
                    }
                    if rings && widgets::main_button(ui, true, glyph::CALL, "Answer", egui::Vec2::ZERO) {
                        self.phone.answer_call(&call);
                    }
                });
            });
        }
    }

    fn update_bar(&self, context: &egui::Context, frame: egui::Frame) {
        let Some(version) = self.updates.to_tell() else { return };
        let bar = egui::TopBottomPanel::top("update").exact_height(BAR_HEIGHT).show_separator_line(false).frame(frame.fill(colors().raised));
        bar.show(context, |ui| {
            device_row(ui, glyph::DOWNLOAD, &format!("Beside {version} is out"), "Get it for this PC and your phone", |ui| {
                if widgets::card_button(ui, "Later").clicked() {
                    self.updates.postpone(version);
                }
                if widgets::main_button(ui, true, glyph::DOWNLOAD, "Download", egui::Vec2::ZERO) {
                    updates::open_downloads();
                }
            });
        });
    }

    /// Resizes the window so that it fits the phone's screen exactly.
    fn resize_screen(&self, context: &egui::Context, factor: f32) {
        let around = egui::vec2(RAIL_WIDTH + SCREEN_MARGIN * 2.0, HEADER_HEIGHT + NAV_HEIGHT + SCREEN_MARGIN * 2.0);
        let list = if self.show_apps { self.app_list_width } else { 0.0 };
        let space = context.screen_rect().size() - around - egui::vec2(list, 0.0);
        let current = fit(self.video, space.max(egui::vec2(1.0, 1.0)));
        let desktop = context.input(|input| input.viewport().monitor_size).map_or(f32::INFINITY, |size| size.y);
        let tallest = (desktop - DESKTOP_MARGIN - around.y).max(SMALLEST_SCREEN);
        let height = (current.y * factor).clamp(SMALLEST_SCREEN, tallest);
        let width = height * current.x / current.y;
        let window = egui::vec2(width + list, height) + around;
        context.send_viewport_cmd(egui::ViewportCommand::InnerSize(window));
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::title("Settings"));
        ui.add_space(12.0);
        section(ui, "Devices", |ui| self.devices(ui));
        ui.label(RichText::new("Look").small().color(colors().muted));
        let before = self.settings.appearance;
        let choices = [(Appearance::LikeWindows, "Like Windows"), (Appearance::Light, "Light"), (Appearance::Dark, "Dark")];
        widgets::segments(ui, "appearance", &choices, &mut self.settings.appearance);
        if self.settings.appearance != before {
            theme::choose(ui.ctx(), self.settings.appearance);
            self.settings_changed();
        }
        ui.add_space(12.0);
        section(ui, "From your phone", |ui| {
            let notifications = &mut self.settings.show_notifications;
            let popups = widgets::switch(ui, "Notification pop-ups", "The Notifications tab always has them", *notifications);
            *notifications ^= popups;
            let screenshots = &mut self.settings.copy_screenshots;
            let copies = widgets::switch(ui, "Copy screenshots", "Paste them on this PC right after taking them", *screenshots);
            *screenshots ^= copies;
            let sound = &mut self.settings.sound_here;
            let plays = widgets::switch(ui, "Play sound on this PC", "Only while an app is open here. Your phone is silent meanwhile", *sound);
            *sound ^= plays;
            let pause = &mut self.settings.pause_in_use;
            let pauses = widgets::switch(ui, "Pause while I use my phone", "Needs the Beside app on your phone", *pause);
            *pause ^= pauses;
            if popups || copies || plays || pauses {
                self.settings_changed();
            }
        });
        section(ui, "To your phone", |ui| {
            let detail = "Skips copies marked private. When off, it waits for a click here";
            if widgets::switch(ui, "Send what I copy right away", detail, self.settings.share_copies) {
                self.settings.share_copies ^= true;
                self.settings_changed();
            }
        });
        section(ui, "Privacy", |ui| {
            let locked = self.settings.app_lock;
            if widgets::switch(ui, "App lock", "Ask Windows Hello before showing your phone", locked) {
                self.lock.ask(if locked { Purpose::TurnOff } else { Purpose::TurnOn }, ui.ctx());
            }
        });
        section(ui, "Updates", |ui| {
            let detail = format!("Asks GitHub once a day. You have {}", Version::current());
            if widgets::switch(ui, "Tell me about new versions", &detail, self.settings.update_notices) {
                self.settings.update_notices ^= true;
                self.settings_changed();
            }
        });
    }

    fn devices(&mut self, ui: &mut egui::Ui) {
        if !self.phone.has_phone() {
            device_row(ui, glyph::PHONE, "No phone yet", "Connect one in the Apps tab", |_| {});
            device_row(ui, glyph::LAPTOP, &self.pc_name, "This PC", |_| {});
            return;
        }
        let status = self.phone.status();
        let detail = match status {
            Status::Connected => "Connected",
            Status::Connecting => "Connecting…",
            Status::Waiting(_) => "Not found. Trying again…",
            Status::Disconnected => "Disconnected",
        };
        device_row(ui, glyph::PHONE, &self.phone.name(), detail, |ui| {
            if status == Status::Disconnected {
                if widgets::card_button(ui, "Connect").clicked() {
                    self.phone.connect();
                }
            } else if widgets::card_button(ui, "Disconnect").clicked() {
                self.phone.disconnect();
            }
        });
        device_row(ui, glyph::LAPTOP, &self.pc_name, "This PC", |_| {});
        self.forgetting(ui);
    }

    fn forgetting(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if !self.confirms_forgetting {
            self.confirms_forgetting = widgets::card_button(ui, "Disconnect and forget").clicked();
        } else {
            let detail = "Clears the phone's name, apps and lists, and all settings of Beside, here and on the phone. \
                It needs a new pairing code to come back. Files you received stay.";
            ui.label(RichText::new(detail).small().color(colors().muted));
            ui.horizontal(|ui| {
                if widgets::card_button(ui, "Forget").clicked() {
                    self.phone.forget();
                }
                if widgets::card_button(ui, "Cancel").clicked() {
                    self.confirms_forgetting = false;
                }
            });
        }
        ui.add_space(8.0);
    }

    fn paused(&mut self, ui: &mut egui::Ui) {
        theme::message(ui, glyph::PAUSE, "Paused", "You are using your phone");
        if button_below_message(ui, glyph::PLAY, "Continue") {
            self.continues_here = true;
        }
    }

    fn disconnected(&self, ui: &mut egui::Ui) {
        let on_phone = self.phone.is_paused_on_phone();
        let detail = if on_phone { "Press Connect in Beside on your phone" } else { "Nothing is shared until you connect again" };
        theme::message(ui, glyph::PHONE, "Disconnected", detail);
        if !on_phone && button_below_message(ui, glyph::CONNECT, "Connect") {
            self.phone.connect();
        }
    }

    fn locked_screen(&mut self, context: &egui::Context) {
        egui::CentralPanel::default().show(context, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space(ui.available_height() * 0.4);
                ui.label(RichText::new(glyph::LOCK).size(40.0).color(colors().ink));
                ui.add_space(12.0);
                ui.label(theme::title("Beside is locked"));
                ui.add_space(12.0);
                if widgets::large_button(ui, !self.lock.is_asking(), glyph::LOCK, "Unlock", NAV_BUTTON) {
                    self.lock.ask(Purpose::Unlock, context);
                }
            });
        });
    }

    fn open_apps(&mut self, ui: &mut egui::Ui) -> Option<Choice> {
        let mut choice = None;
        ui.label(RichText::new("Open").small().color(colors().muted));
        for app in self.recent.clone() {
            let row = self.app_row(ui, &app, "open");
            let close = egui::Rect::from_center_size(row.rect.right_center() - egui::vec2(20.0, 0.0), egui::vec2(28.0, 28.0));
            let label = format!("Close {}", app.name);
            let button = ui.interact(close, row.id.with("close"), Sense::click());
            button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
            let color = if button.hovered() { colors().ink } else { colors().muted };
            ui.painter().text(close.center(), egui::Align2::CENTER_CENTER, glyph::CLOSE, egui::FontId::proportional(11.0), color);
            if button.on_hover_text(label).clicked() {
                choice = Some(Choice::Close(app));
            } else if row.clicked() {
                choice = Some(Choice::Open(app));
            }
        }
        ui.add_space(4.0);
        ui.separator();
        choice
    }

    /// An app's icon and name. The background fades in under the pointer.
    fn app_row(&mut self, ui: &mut egui::Ui, app: &PhoneApp, section: &str) -> egui::Response {
        let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
        // Named after the app, because the list reuses positions while scrolling.
        let row = ui.interact(area, ui.id().with((section, &app.package)), Sense::click());
        row.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &app.name));
        let selected = self.open_app.as_ref() == Some(app);
        let strength = motion::fade(ui.ctx(), row.id.with("hover"), row.hovered() || selected);
        ui.painter().rect_filled(area.shrink2(egui::vec2(0.0, 1.0)), 10.0, colors().raised.gamma_multiply(strength));
        let icon = egui::Rect::from_center_size(area.left_center() + egui::vec2(22.0, 0.0), egui::Vec2::splat(ROW_ICON));
        self.icons.paint(ui, &app.package, &app.name, icon);
        let name = egui::Rect::from_min_max(egui::pos2(icon.right() + 10.0, area.top()), area.max - egui::vec2(8.0, 0.0));
        let color = if selected || row.hovered() { colors().ink } else { colors().ink.gamma_multiply(0.85) };
        let font = egui::FontId::proportional(14.0);
        ui.painter().with_clip_rect(name.intersect(ui.clip_rect())).text(name.left_center(), egui::Align2::LEFT_CENTER, &app.name, font, color);
        row
    }

    fn app_list(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        let hint = format!("{}  Search apps", glyph::SEARCH);
        let search = egui::TextEdit::singleline(&mut self.search).hint_text(hint).margin(egui::Margin::symmetric(10, 8)).desired_width(f32::INFINITY);
        let search = ui.add(search);
        if std::mem::take(&mut self.focus_search) {
            search.request_focus();
        }
        let open_first = search.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        ui.add_space(6.0);
        let mut choice = if self.recent.is_empty() { None } else { self.open_apps(ui) };

        let wanted = self.search.to_lowercase();
        let all = self.phone.apps();
        let shown: Vec<&PhoneApp> = all.iter().filter(|app| app.name.to_lowercase().contains(&wanted)).collect();
        if shown.is_empty() {
            ui.weak(if all.is_empty() { "Loading apps…" } else { "No apps match" });
        }
        if let (true, Some(first)) = (open_first, shown.first()) {
            choice = Some(Choice::Open((*first).clone()));
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW_HEIGHT, shown.len(), |ui, rows| {
            for app in &shown[rows] {
                if self.app_row(ui, app, "all").clicked() {
                    choice = Some(Choice::Open((*app).clone()));
                }
            }
        });
        match choice {
            Some(Choice::Open(app)) => self.open(app),
            Some(Choice::Close(app)) => self.close(app),
            None => {}
        }
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            let buttons_width = NAV_BUTTON.x * 2.0 + ui.spacing().item_spacing.x;
            ui.add_space((ui.available_width() - buttons_width).max(0.0) / 2.0);
            let enabled = self.open_app.is_some() && !self.is_paused();
            if nav_button(ui, enabled, glyph::BACK, "Back") {
                self.go_back();
            }
            if nav_button(ui, enabled, glyph::HOME, "Home") {
                self.go_home();
            }
        });
    }

    /// A message that slides in above the buttons and fades away.
    fn show_notice(&mut self, context: &egui::Context) {
        let notice = self.phone.notice();
        let strength = motion::fade(context, "notice".into(), notice.is_some());
        let risen = motion::follow(context, "notice rises".into(), if notice.is_some() { 1.0 } else { 0.0 }, Pace::Trailing);
        if let Some(notice) = notice {
            self.last_notice = notice;
        }
        if strength == 0.0 {
            return;
        }
        let raised = NAV_HEIGHT + 4.0 + 14.0 * risen;
        egui::Area::new("notice".into()).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -raised)).interactable(false).show(context, |ui| {
            ui.set_opacity(strength);
            egui::Frame::new().fill(colors().hovered).corner_radius(18).inner_margin(egui::Margin::symmetric(16, 9)).show(ui, |ui| {
                ui.set_max_width(context.screen_rect().width() - 64.0);
                ui.label(&self.last_notice);
            });
        });
    }

    fn apps_page(&mut self, context: &egui::Context, status: &Status, frame: egui::Frame) {
        if !self.phone.has_phone() {
            let frame = egui::Frame::new().fill(colors().background).inner_margin(18);
            egui::CentralPanel::default().frame(frame).show(context, |ui| self.connect.show(ui, &self.phone));
            return;
        }
        egui::TopBottomPanel::bottom("navigation").exact_height(NAV_HEIGHT).show_separator_line(false).frame(frame).show(context, |ui| self.navigation(ui));
        let list = egui::SidePanel::left("apps").default_width(APP_LIST_WIDTH).width_range(APP_LIST_WIDTHS).show_separator_line(false).frame(frame);
        if let Some(list) = list.show_animated(context, self.show_apps, |ui| self.app_list(ui)) {
            self.app_list_width = list.response.rect.width();
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(colors().background)).show(context, |ui| self.phone_area(ui, status));
    }

    fn phone_area(&mut self, ui: &mut egui::Ui, status: &Status) {
        let shown = self.screen.as_ref().filter(|_| *status == Status::Connected && self.open_app.is_some()).map(|screen| screen.id());
        if let Some(texture) = shown.filter(|_| !self.is_paused() && !self.phone.hidden_screen.is_hidden()) {
            self.phone_screen(ui, texture);
            return;
        }
        self.let_go();
        match (status, &self.open_app) {
            (Status::Connected, _) if self.is_paused() => self.paused(ui),
            (Status::Connected, Some(_)) if self.phone.hidden_screen.is_hidden() => {
                theme::message(ui, glyph::LOCK, "This app hides its screen", "Android shows it only on the phone itself. Open it there");
            }
            (Status::Connected, _) => theme::message(ui, glyph::PHONE, "Choose an app to open", "Your phone stays locked"),
            (Status::Connecting, _) => theme::message(ui, glyph::PHONE, "Connecting to your phone…", ""),
            (Status::Disconnected, _) => self.disconnected(ui),
            (Status::Waiting(reason), _) => theme::message(ui, glyph::PHONE, "Trying to reconnect", reason),
        }
    }

    fn phone_screen(&mut self, ui: &mut egui::Ui, texture: egui::TextureId) {
        let size = fit(self.video, ui.available_size() - egui::Vec2::splat(SCREEN_MARGIN * 2.0));
        let area = egui::Rect::from_center_size(ui.max_rect().center(), size);
        let opened = self.opened_at.elapsed().as_secs_f32();
        let opening = motion::settle(opened, Pace::Trailing);
        if opening != 1.0 {
            ui.ctx().request_repaint();
        }
        let shown = egui::Rect::from_center_size(area.center(), size * (0.92 + 0.08 * opening));
        egui::Image::new((texture, shown.size()))
            .corner_radius(SCREEN_CORNER)
            .tint(Color32::WHITE.gamma_multiply(motion::settle(opened, Pace::Fade).min(1.0)))
            .paint_at(ui, shown);
        let response = ui.interact(area, ui.id().with("phone screen"), Sense::click_and_drag());

        if response.secondary_clicked() {
            self.go_back();
        }
        self.send_touch(ui, &response, area);
        if response.hovered() {
            self.send_scroll(ui, area);
        }
        if !ui.ctx().wants_keyboard_input() {
            self.send_keys(ui);
        }
    }

    fn send_touch(&mut self, ui: &egui::Ui, response: &egui::Response, area: egui::Rect) {
        let (pointer, pressed, down, moved) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.latest_pos(), pointer.primary_pressed(), pointer.primary_down(), pointer.is_moving())
        });
        let Some(pointer) = pointer else { return };
        let position = self.to_video(pointer, area);
        if pressed && response.contains_pointer() {
            self.touching = Some(position);
            self.phone.send(protocol::touch(TouchAction::Down, position));
        } else if self.touching.is_some() && !down {
            self.touching = None;
            self.phone.send(protocol::touch(TouchAction::Up, position));
        } else if self.touching.is_some() && moved {
            self.touching = Some(position);
            self.phone.send(protocol::touch(TouchAction::Move, position));
        }
    }

    fn send_scroll(&self, ui: &egui::Ui, area: egui::Rect) {
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else { return };
        let position = self.to_video(pointer, area);
        let events = ui.input(|input| input.events.clone());
        for event in events {
            if let Event::MouseWheel { unit, delta, .. } = event {
                let steps = if unit == egui::MouseWheelUnit::Point { delta / POINTS_PER_SCROLL_STEP } else { delta };
                self.phone.send(protocol::scroll(position, steps.x, steps.y));
            }
        }
    }

    /// egui reports nothing when a picture is pasted, except that V is released without having typed
    /// or pasted any text.
    fn send_keys(&mut self, ui: &egui::Ui) {
        for event in ui.input(|input| input.events.clone()) {
            match &event {
                Event::Text(_) | Event::Paste(_) => self.got_text = true,
                Event::Key { key: Key::V, pressed: false, .. } => {
                    if !std::mem::take(&mut self.got_text) {
                        self.phone.paste_pc_picture();
                    }
                }
                Event::Key { pressed: false, .. } => self.got_text = false,
                _ => {}
            }
            let message = match event {
                Event::Text(text) => Some(protocol::text(&text)),
                Event::Paste(text) => Some(protocol::set_clipboard(&text, true)),
                Event::Copy => Some(protocol::copy_from_phone()),
                Event::Key { key, pressed: true, modifiers, .. } => {
                    android_key(key, modifiers).map(|code| protocol::key_press(code, android_meta(modifiers)))
                }
                _ => None,
            };
            if let Some(message) = message {
                self.phone.send(message);
            }
        }
    }

    fn to_video(&self, pointer: egui::Pos2, area: egui::Rect) -> Position {
        let inside = (area.clamp(pointer) - area.min) / area.size();
        let last_x = self.video.width as f32 - 1.0;
        let last_y = self.video.height as f32 - 1.0;
        Position { x: (inside.x * last_x) as i32, y: (inside.y * last_y) as i32, screen: self.video }
    }
}

impl eframe::App for BesideApp {
    fn update(&mut self, context: &egui::Context, _: &mut eframe::Frame) {
        theme::update(context);
        self.phone.drawn.store(true, Ordering::Relaxed);
        self.keep_running_when_closed(context);
        self.receive_picture(context);
        if self.phone.starts_over.swap(false, Ordering::Relaxed) {
            self.start_over(context);
        }
        self.update_lock(context);
        if self.lock.is_locked() {
            self.locked_screen(context);
            return;
        }
        self.share_clipboard_on_focus(context);
        self.open_requested_app();
        self.send_dropped_files(context);
        let status = self.phone.status();
        if status != Status::Connected {
            self.open_app = None;
            self.recent.clear();
        }
        self.continues_here &= self.phone.is_in_use();
        // Taking the sound silences the phone, so do that only for an app that is used here.
        self.phone.sound_here.store(self.settings.sound_here && self.open_app.is_some() && !self.is_paused(), Ordering::Relaxed);
        self.icons.refresh(self.phone.icons_version.load(Ordering::Relaxed));
        // Animations would keep asking to be drawn, and Windows does not draw a window that nobody sees.
        let minimized = context.input(|input| input.viewport().minimized == Some(true));
        if minimized || self.phone.is_in_background() {
            return;
        }
        let panel = |margin: i8| egui::Frame::new().fill(colors().panel).inner_margin(egui::Margin::symmetric(margin, 0));
        egui::SidePanel::left("rail").exact_width(RAIL_WIDTH).resizable(false).show_separator_line(false).frame(panel(0)).show(context, |ui| self.rail(ui));
        egui::TopBottomPanel::top("header").exact_height(HEADER_HEIGHT).show_separator_line(false).frame(panel(8)).show(context, |ui| self.header(ui, &status));
        self.call_bar(context, panel(14));
        self.update_bar(context, panel(14));
        if self.page == Page::Apps {
            self.apps_page(context, &status, panel(8));
        } else {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(colors().background).inner_margin(18)).show(context, |ui| {
                motion::appear(ui, egui::Id::new(("page", self.page as u8)), egui::vec2(0.0, self.page_from), |ui| match self.page {
                    Page::Files => self.files.show(ui, &self.phone),
                    Page::Notifications => self.inbox.show(ui, &self.phone, &mut self.icons),
                    _ => {
                        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.settings_page(ui));
                    }
                });
            });
        }
        self.show_notice(context);
        if context.input(|input| !input.raw.hovered_files.is_empty()) {
            drop_hint(context);
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.phone.shut_down();
    }
}

fn apply_settings(phone: &Phone, settings: &Settings) {
    phone.copy_screenshots.store(settings.copy_screenshots, Ordering::Relaxed);
    phone.shares_copies.store(settings.share_copies, Ordering::Relaxed);
    phone.show_notifications.store(settings.show_notifications, Ordering::Relaxed);
    // Someone who locks Beside would not want messages to pop up for anyone to read.
    phone.hide_notification_text.store(settings.app_lock, Ordering::Relaxed);
}

fn start_tray(phone: &Arc<Phone>) {
    let (shown, quitting, copying) = (phone.clone(), phone.clone(), phone.clone());
    tray::start(tray::Actions {
        show: Box::new(move || shown.show_window()),
        quit: Box::new(move || {
            quitting.shut_down();
            std::process::exit(0);
        }),
        copied: Box::new(move || copying.pc_copied()),
    });
}

fn drop_hint(context: &egui::Context) {
    let painter = context.layer_painter(egui::LayerId::new(egui::Order::Foreground, "drop hint".into()));
    let area = context.screen_rect();
    painter.rect_filled(area, 0.0, Color32::from_black_alpha(200));
    painter.text(area.center(), egui::Align2::CENTER_CENTER, "Drop to send to your phone", egui::FontId::proportional(20.0), Color32::WHITE);
}

fn window_handle(context: &eframe::CreationContext) -> isize {
    match context.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

fn nav_button(ui: &mut egui::Ui, enabled: bool, glyph: &str, label: &str) -> bool {
    widgets::large_button(ui, enabled, glyph, label, NAV_BUTTON)
}

fn button_below_message(ui: &mut egui::Ui, glyph: &str, label: &str) -> bool {
    let place = egui::Rect::from_center_size(theme::below_message(ui.max_rect()), NAV_BUTTON);
    ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| widgets::main_button(ui, true, glyph, label, NAV_BUTTON)).inner
}

/// A device's picture and name, with room for a button at the end.
fn device_row(ui: &mut egui::Ui, glyph: &str, name: &str, detail: &str, button: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 54.0), Layout::right_to_left(Align::Center), |ui| {
        button(ui);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(glyph).size(20.0));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(egui::Label::new(name).truncate());
                ui.add(egui::Label::new(RichText::new(detail).small().color(colors().muted)).truncate());
            });
        });
    });
}

/// Settings that belong together.
fn section(ui: &mut egui::Ui, name: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(name).small().color(colors().muted));
    egui::Frame::new().fill(colors().raised).corner_radius(18).inner_margin(egui::Margin::symmetric(18, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
    ui.add_space(12.0);
}

fn android_key(key: Key, modifiers: Modifiers) -> Option<u32> {
    Some(match key {
        Key::Escape => KEY_BACK,
        Key::Enter => 66,
        Key::Backspace => 67,
        Key::Delete => 112,
        Key::Tab => 61,
        Key::ArrowUp => 19,
        Key::ArrowDown => 20,
        Key::ArrowLeft => 21,
        Key::ArrowRight => 22,
        Key::Home => 122,
        Key::End => 123,
        Key::PageUp => 92,
        Key::PageDown => 93,
        Key::A if modifiers.ctrl => 29,
        _ => return None,
    })
}

fn android_meta(modifiers: Modifiers) -> u32 {
    let shift = if modifiers.shift { META_SHIFT } else { 0 };
    let ctrl = if modifiers.ctrl { META_CTRL } else { 0 };
    shift | ctrl
}
