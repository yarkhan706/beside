//! Keeps a connection to the phone: starts the server there, moves video, sound, input and clipboard.

use crate::adb::{parse_apps, Adb, CallKey, Forward, PhoneApp};
use crate::clipboard;
use crate::companion::{self, Companion};
use crate::hidden_screen::{self, HiddenScreen};
use crate::history::History;
use crate::inbox::{Call, Inbox};
use crate::known::Known;
use crate::decoder::Decoder;
use crate::pictures::PictureQueue;
use crate::protocol::{self, DeviceMessage, Packet, Size};
use crate::transfers::{State, Transfers};
use crate::toasts::{self, Notification};
use crate::{audio, device, file_picker, protocol::read_device_message, transfer, tray};
use anyhow::{bail, Context, Result};
use eframe::egui;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SERVER: &[u8] = include_bytes!("../assets/scrcpy-server");
const SERVER_VERSION: &str = "5.2";
const SERVER_PATH: &str = "/data/local/tmp/beside-server.jar";
const APP_LIST_SERVER_PATH: &str = "/data/local/tmp/beside-apps.jar";
/// Without a window only the clipboard is needed, which spares the phone's battery.
const BACKGROUND_OPTIONS: &str = "log_level=info tunnel_forward=true send_device_meta=false video=false audio=false power_on=false";
const WINDOW_OPTIONS: &str = "log_level=info tunnel_forward=true send_device_meta=false \
    video_codec=h264 video_bit_rate=4000000 max_fps=60 new_display=720x1600/280 vd_system_decorations=false \
    audio=false power_on=false keep_active=true";
/// Android takes the sound away from the phone while this runs.
const SOUND_OPTIONS: &str = "log_level=info tunnel_forward=true send_device_meta=false video=false control=false audio_codec=raw power_on=false";
/// Its own file, because each server deletes the one it was started from.
const SOUND_SERVER_PATH: &str = "/data/local/tmp/beside-sound.jar";
const SOUND_CHECK_INTERVAL: Duration = Duration::from_millis(150);

const COPY_SETTLES: Duration = Duration::from_millis(200);
const RETRY_DELAY: Duration = Duration::from_secs(2);
const PAUSE_CHECK: Duration = Duration::from_millis(200);
const CONNECT_ATTEMPTS: u32 = 100;
const CONNECT_RETRY_DELAY: Duration = Duration::from_millis(100);
/// Laptop Wi-Fi dozes between video packets and adds about 50 ms of delay unless it keeps sending.
const KEEP_AWAKE_INTERVAL: Duration = Duration::from_millis(5);
const DISCARD_PORT: u16 = 9;
const NOTICE_TIME: Duration = Duration::from_secs(6);
/// How long a call may take to be answered or to end.
const CALL_TIME: Duration = Duration::from_millis(2500);
const CALL_CHECK: Duration = Duration::from_millis(100);

#[derive(Clone, PartialEq)]
pub enum Status {
    Connecting,
    Connected,
    Waiting(String),
    /// The user ended the connection, here or on the phone.
    Disconnected,
}

/// How far connecting a new phone is.
#[derive(Clone, PartialEq)]
pub enum Pairing {
    Ready,
    Working,
    Paired,
    /// No phone nearby says that it shows a code. Some networks hide that.
    NotSeen,
    Failed(String),
}

/// State shared between the window and the connection threads.
pub struct Phone {
    pub adb: Adb,
    pub companion: Companion,
    pub transfers: Transfers,
    pub inbox: Inbox,
    pub history: History,
    window_handle: isize,
    threads: Mutex<Vec<JoinHandle<()>>>,
    /// True while the window is closed and only the tray icon is left.
    background: AtomicBool,
    pub show_notifications: AtomicBool,
    pub hide_notification_text: AtomicBool,
    /// Whether the phone's sound should come out of this PC instead of the phone.
    pub sound_here: AtomicBool,
    /// Set whenever the window is drawn.
    pub drawn: AtomicBool,
    /// Goes up when the phone has sent app icons.
    pub icons_version: AtomicU32,
    open_request: Mutex<Option<String>>,
    /// The PC clipboard version whose picture the phone already has.
    shared_picture: Mutex<u32>,
    /// The PC clipboard version that Beside itself put there.
    own_clipboard: AtomicU32,
    window: egui::Context,
    show_stats: bool,
    stopping: AtomicBool,
    paused_here: AtomicBool,
    paused_on_phone: AtomicBool,
    known: Mutex<Known>,
    pairing: Mutex<Pairing>,
    /// Set when everything about the phone was forgotten, until the window has done its part.
    pub starts_over: AtomicBool,
    /// Whether someone uses the phone itself right now.
    in_use: AtomicBool,
    pub hidden_screen: HiddenScreen,
    status: Mutex<Status>,
    apps: Mutex<Vec<PhoneApp>>,
    pub pictures: PictureQueue,
    pub copy_screenshots: AtomicBool,
    /// Whether the phone gets what is copied on the PC without the window being used.
    pub shares_copies: AtomicBool,
    notice: Mutex<Option<(String, Instant)>>,
    link: Mutex<Option<Link>>,
    clipboard: Mutex<String>,
}

struct Link {
    serial: String,
    controls: Sender<Vec<u8>>,
    /// The session ends when this socket closes.
    main: TcpStream,
    display: Option<String>,
    home: Option<String>,
}

impl Phone {
    pub fn new(window: egui::Context, window_handle: isize, show_stats: bool) -> Arc<Self> {
        Arc::new(Self {
            adb: Adb::locate(),
            companion: Companion::default(),
            transfers: Transfers::default(),
            inbox: Inbox::default(),
            history: History::load(),
            window_handle,
            threads: Mutex::default(),
            background: AtomicBool::new(false),
            show_notifications: AtomicBool::new(false),
            hide_notification_text: AtomicBool::new(true),
            sound_here: AtomicBool::new(false),
            drawn: AtomicBool::new(false),
            icons_version: AtomicU32::new(0),
            open_request: Mutex::default(),
            shared_picture: Mutex::new(0),
            own_clipboard: AtomicU32::new(0),
            window,
            show_stats,
            stopping: AtomicBool::new(false),
            paused_here: AtomicBool::new(false),
            paused_on_phone: AtomicBool::new(false),
            known: Mutex::new(Known::load()),
            pairing: Mutex::new(Pairing::Ready),
            starts_over: AtomicBool::new(false),
            in_use: AtomicBool::new(false),
            hidden_screen: HiddenScreen::default(),
            status: Mutex::new(Status::Connecting),
            apps: Mutex::default(),
            pictures: PictureQueue::default(),
            copy_screenshots: AtomicBool::new(false),
            shares_copies: AtomicBool::new(false),
            notice: Mutex::default(),
            link: Mutex::default(),
            clipboard: Mutex::default(),
        })
    }

    /// Starts the connections, which last until shut_down.
    pub fn start(self: &Arc<Self>) {
        let (session, app) = (self.clone(), self.clone());
        let threads = [thread::spawn(move || session.run()), thread::spawn(move || companion::run(&app))];
        self.threads.lock().unwrap().extend(threads);
    }

    /// Ends the connections and waits until nothing is left running on the phone.
    pub fn shut_down(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.end_session();
        self.companion.stop();
        let threads = std::mem::take(&mut *self.threads.lock().unwrap());
        for thread in threads {
            let _ = thread.join();
        }
    }

    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    /// Stays disconnected until connect, or until Beside is started again.
    pub fn disconnect(&self) {
        self.paused_here.store(true, Ordering::Relaxed);
        self.end_session();
        self.companion.stop();
    }

    pub fn connect(&self) {
        self.paused_here.store(false, Ordering::Relaxed);
        if self.is_paused_on_phone() {
            self.notify("It was disconnected on your phone. Press Connect there");
        }
    }

    /// The phone's choice holds until the phone itself takes it back.
    pub fn set_paused_on_phone(&self, paused: bool) {
        if self.paused_on_phone.swap(paused, Ordering::Relaxed) != paused && paused {
            self.end_session();
        }
    }

    pub fn is_paused_here(&self) -> bool {
        self.paused_here.load(Ordering::Relaxed)
    }

    pub fn is_paused_on_phone(&self) -> bool {
        self.paused_on_phone.load(Ordering::Relaxed)
    }

    fn is_paused(&self) -> bool {
        self.is_paused_here() || self.is_paused_on_phone()
    }

    /// The phone's model, once it has been connected.
    pub fn name(&self) -> String {
        self.known.lock().unwrap().name().unwrap_or("Your phone").to_string()
    }

    pub fn find_phone(&self) -> Result<String> {
        let known = self.known.lock().unwrap().clone();
        self.adb.find_phone(&known)
    }

    pub fn has_phone(&self) -> bool {
        self.known.lock().unwrap().has_phone()
    }

    pub fn is_forgotten(&self, serial: &str) -> bool {
        let id = self.adb.identify(serial);
        self.known.lock().unwrap().is_forgotten(&id)
    }

    /// Whether the phone app has ever saved the name of this PC.
    pub fn has_met(&self, serial: &str) -> bool {
        let id = self.adb.identify(serial);
        self.known.lock().unwrap().has_met(&id)
    }

    pub fn meet(&self, serial: &str) {
        let id = self.adb.identify(serial);
        self.change_known(|known| known.meet(&id));
    }

    fn remember(&self, serial: &str, name: &str) -> Result<()> {
        let id = self.adb.identify(serial);
        // In one step, so that forgetting cannot come in between.
        let is_other = self.change_known(|known| (!known.is_forgotten(&id)).then(|| known.remember(&id, name)));
        if is_other.context("this phone was just forgotten")? {
            self.apps.lock().unwrap().clear();
        }
        *self.pairing.lock().unwrap() = Pairing::Ready;
        Ok(())
    }

    fn change_known<T>(&self, change: impl FnOnce(&mut Known) -> T) -> T {
        let mut known = self.known.lock().unwrap();
        let before = known.clone();
        let result = change(&mut known);
        if *known != before {
            if let Err(error) = known.save() {
                eprintln!("could not save which phone this is: {error}");
            }
        }
        result
    }

    /// Both devices forget each other.
    pub fn forget(self: &Arc<Self>) {
        self.start_over();
        let phone = self.clone();
        self.finish_forgetting(move |serials| {
            let mut told = false;
            for serial in serials {
                told |= phone.adb.forget_on_phone(serial);
            }
            if !told {
                phone.notify("Your phone didn't answer. Press Disconnect and forget there too");
            }
        });
    }

    /// The phone forgot this PC, so this PC forgets it too.
    pub fn forgotten_by_phone(self: &Arc<Self>) {
        self.start_over();
        self.finish_forgetting(|_| {});
    }

    /// Makes this PC as it was before its first phone. Received files stay.
    fn start_over(&self) {
        self.change_known(Known::forget);
        self.paused_here.store(false, Ordering::Relaxed);
        self.paused_on_phone.store(false, Ordering::Relaxed);
        *self.pairing.lock().unwrap() = Pairing::Ready;
        *self.notice.lock().unwrap() = None;
        self.finish_app_request();
        self.end_session();
        self.clear_lists();
        self.starts_over.store(true, Ordering::Relaxed);
        self.repaint();
    }

    /// What takes a moment. The phone is told first, because that needs the connection.
    fn finish_forgetting(self: &Arc<Self>, tell: impl FnOnce(&[String]) + Send + 'static) {
        let phone = self.clone();
        thread::spawn(move || {
            let known = phone.known.lock().unwrap().clone();
            let serials = phone.adb.forgotten_phones(&known).unwrap_or_default();
            tell(&serials);
            phone.companion.stop();
            for serial in &serials {
                if let Err(error) = phone.adb.disconnect(serial) {
                    eprintln!("forget: {error:#}");
                }
            }
            // Again, because something may have arrived in the meantime.
            phone.clear_lists();
            phone.companion.forget_icons();
            phone.icons_version.fetch_add(1, Ordering::Relaxed);
            *phone.shared_picture.lock().unwrap() = 0;
            toasts::clear_all();
            phone.repaint();
        });
    }

    fn clear_lists(&self) {
        self.apps.lock().unwrap().clear();
        self.inbox.clear();
        self.history.clear();
        self.transfers.clear();
        self.clipboard.lock().unwrap().clear();
    }

    pub fn pairing(&self) -> Pairing {
        self.pairing.lock().unwrap().clone()
    }

    /// Pairs with the phone that shows this code. The address may be empty.
    pub fn pair(self: &Arc<Self>, code: String, address: String) {
        *self.pairing.lock().unwrap() = Pairing::Working;
        let phone = self.clone();
        thread::spawn(move || {
            let result = phone.try_pair(&code, &address);
            phone.finish_pairing(result, "That didn't work. Check the code, and keep it open on your phone.");
        });
    }

    fn try_pair(&self, code: &str, address: &str) -> Result<Pairing> {
        let address = match address.trim() {
            "" => self.adb.pairing_address(None)?,
            typed => match typed.parse::<SocketAddr>() {
                Ok(address) => Some(address),
                Err(_) => return Ok(Pairing::Failed("The address looks like 192.168.1.8:37313.".into())),
            },
        };
        let Some(address) = address else { return Ok(Pairing::NotSeen) };
        self.pair_at(address, code)
    }

    /// Pairs with a phone that scanned this PC's code. Returns whether there was one.
    pub fn accept(&self, name: &str, password: &str) -> bool {
        // Without an answer from adb, there simply is no phone yet.
        let Ok(Some(address)) = self.adb.pairing_address(Some(name)) else { return false };
        *self.pairing.lock().unwrap() = Pairing::Working;
        self.repaint();
        let result = self.pair_at(address, password);
        self.finish_pairing(result, "That didn't work. Scan the new code.");
        true
    }

    fn pair_at(&self, address: SocketAddr, code: &str) -> Result<Pairing> {
        let serial = self.adb.pair(address, code)?;
        self.change_known(|known| known.allow_again(serial.as_deref()));
        let connected = serial.is_none_or(|serial| self.adb.connect_paired(&serial));
        let problem = "Paired, but your phone didn't connect. Turn its Wireless debugging off and on.";
        Ok(if connected { Pairing::Paired } else { Pairing::Failed(problem.into()) })
    }

    fn finish_pairing(&self, result: Result<Pairing>, problem: &str) {
        *self.pairing.lock().unwrap() = result.unwrap_or_else(|error| {
            eprintln!("pairing: {error:#}");
            Pairing::Failed(problem.into())
        });
        self.repaint();
    }

    pub fn is_in_use(&self) -> bool {
        self.in_use.load(Ordering::Relaxed)
    }

    pub fn set_in_use(&self, in_use: bool) {
        if self.in_use.swap(in_use, Ordering::Relaxed) != in_use {
            self.repaint();
        }
    }

    /// The number of the display that Beside shows, and Android's list of all windows.
    pub fn windows_on_display(&self) -> Option<(String, String)> {
        let (serial, display) = {
            let link = self.link.lock().unwrap();
            let link = link.as_ref()?;
            (link.serial.clone(), link.display.clone()?)
        };
        let windows = self.adb.run_on(&serial, &["shell", "dumpsys window windows"]).ok()?;
        Some((display, windows))
    }

    /// Opens an app on the display that Beside shows.
    pub fn start_app(self: &Arc<Self>, package: &str) {
        self.send(protocol::start_app(package));
        hidden_screen::app_opened(self);
    }

    /// Prints details when Beside is started with --stats.
    pub fn log(&self, text: std::fmt::Arguments) {
        if self.show_stats {
            eprintln!("{text}");
        }
    }

    pub fn repaint(&self) {
        self.window.request_repaint();
    }

    pub fn show_window(&self) {
        self.set_background(false);
        tray::show_window(self.window_handle);
        self.repaint();
    }

    pub fn hide_window(&self) {
        self.set_background(true);
        let window = self.window_handle;
        // On another thread, because the window must first finish handling its close button.
        thread::spawn(move || tray::hide_window(window));
    }

    pub fn is_in_background(&self) -> bool {
        self.background.load(Ordering::Relaxed)
    }

    fn set_background(&self, background: bool) {
        if self.background.swap(background, Ordering::Relaxed) != background {
            self.set_status(Status::Connecting);
            self.end_session();
        }
    }

    fn end_session(&self) {
        if let Some(link) = self.link.lock().unwrap().take() {
            let _ = link.main.shutdown(Shutdown::Both);
        }
    }

    pub fn wants_notifications(&self) -> bool {
        self.show_notifications.load(Ordering::Relaxed)
    }

    pub fn hides_notification_text(&self) -> bool {
        self.hide_notification_text.load(Ordering::Relaxed)
    }

    pub fn open_from_notification(&self, package: &str) {
        self.request_app(package.to_string());
        self.show_window();
    }

    /// Opens an app as soon as the window is unlocked and connected.
    pub fn request_app(&self, package: String) {
        *self.open_request.lock().unwrap() = Some(package);
    }

    pub fn requested_app(&self) -> Option<PhoneApp> {
        let package = self.open_request.lock().unwrap().clone()?;
        self.apps.lock().unwrap().iter().find(|app| app.package == package).cloned()
    }

    pub fn finish_app_request(&self) {
        *self.open_request.lock().unwrap() = None;
    }

    /// Puts text sent from the phone on the PC's clipboard.
    pub fn receive_text(&self, text: &str) -> Result<()> {
        *self.clipboard.lock().unwrap() = text.to_string();
        arboard::Clipboard::new()?.set_text(text)?;
        self.transfers.add("Text", true, State::Text(text.to_string()));
        self.notify("Text from your phone copied. Paste it with Ctrl+V");
        Ok(())
    }

    /// Something was copied on the PC. Gives it to the phone, unless the user turned that off.
    pub fn pc_copied(self: &Arc<Self>) {
        if !self.shares_copies.load(Ordering::Relaxed) || self.status() != Status::Connected {
            return;
        }
        let phone = self.clone();
        thread::spawn(move || {
            // Programs copy in several steps, and what Beside put there itself is noted just after.
            let copied = clipboard::version();
            thread::sleep(COPY_SETTLES);
            if clipboard::version() == copied {
                phone.share_pc_clipboard();
            }
        });
    }

    /// Gives the phone what is copied on the PC, if it does not have it yet and it is not private.
    pub fn share_pc_clipboard(self: &Arc<Self>) {
        if self.status() != Status::Connected || clipboard::is_private() {
            return;
        }
        match clipboard::text() {
            Ok(Some(text)) => self.share_pc_text(text),
            Ok(None) => self.share_pc_picture(),
            Err(error) => eprintln!("clipboard: {error:#}"),
        }
    }

    fn share_pc_text(&self, text: String) {
        let mut last = self.clipboard.lock().unwrap();
        if !text.is_empty() && *last != text {
            self.send(protocol::set_clipboard(&text, false));
            *last = text;
        }
    }

    fn share_pc_picture(self: &Arc<Self>) {
        let is_new = clipboard::version() != self.own_clipboard.load(Ordering::Relaxed);
        if is_new && self.companion.is_connected() {
            let phone = self.clone();
            thread::spawn(move || {
                if let Err(error) = phone.copy_picture_to_phone() {
                    eprintln!("picture: {error:#}");
                }
            });
        }
    }

    pub fn paste_pc_picture(self: &Arc<Self>) {
        self.in_background(|phone, _| {
            if phone.copy_picture_to_phone()? {
                phone.send(protocol::key_press(protocol::KEY_PASTE, 0));
            }
            Ok(())
        });
    }

    /// Returns whether the PC's clipboard holds a picture. The lock makes a paste wait for a copy.
    fn copy_picture_to_phone(&self) -> Result<bool> {
        let mut shared = self.shared_picture.lock().unwrap();
        let version = clipboard::version();
        if *shared != version {
            let Some(png) = clipboard::picture()? else { return Ok(false) };
            self.companion.send_picture(&png)?;
            *shared = version;
        }
        Ok(true)
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn apps(&self) -> Vec<PhoneApp> {
        self.apps.lock().unwrap().clone()
    }

    /// A short message about something that just happened.
    pub fn notice(&self) -> Option<String> {
        let notice = self.notice.lock().unwrap();
        notice.as_ref().filter(|(_, since)| since.elapsed() < NOTICE_TIME).map(|(text, _)| text.clone())
    }

    pub fn notify(&self, text: impl Into<String>) {
        *self.notice.lock().unwrap() = Some((text.into(), Instant::now()));
        self.window.request_repaint();
        self.window.request_repaint_after(NOTICE_TIME);
    }

    /// Clears notifications here and on the phone.
    pub fn clear_notifications(&self, keys: &[String]) {
        for key in keys {
            self.companion.order("clear", key);
        }
        self.inbox.dismiss(keys);
    }

    pub fn answer_call(self: &Arc<Self>, call: &Notification) {
        self.handle_call(call, CallKey::Answer);
    }

    pub fn end_call(self: &Arc<Self>, call: &Notification) {
        self.handle_call(call, CallKey::End);
    }

    /// Presses the button in the app that has the call. If that does nothing, Android's own keys
    /// still work for normal calls.
    fn handle_call(self: &Arc<Self>, call: &Notification, key: CallKey) {
        let (package, id) = (call.package.clone(), call.key.clone());
        self.in_background(move |phone, serial| {
            let (order, before) = match key {
                CallKey::Answer => ("answer", Some(Call::Ringing)),
                CallKey::End => ("end", phone.inbox.call(&id)),
            };
            let pressed = phone.companion.order(order, &id) && phone.wait_for_call(&id, before);
            let handled = pressed || (phone.adb.press_call_key(serial, &package, key).is_ok() && phone.wait_for_call(&id, before));
            match key {
                CallKey::Answer if !handled => phone.notify("Couldn't answer from here. Answer on your phone"),
                CallKey::Answer if !phone.inbox.calls().is_empty() => phone.notify("Answered. Talk on your phone"),
                CallKey::End if !handled => phone.notify("Couldn't end the call from here. Use your phone"),
                _ => {}
            }
            Ok(())
        });
    }

    /// Returns whether the call is no longer as it was.
    fn wait_for_call(&self, key: &str, before: Option<Call>) -> bool {
        let asked = Instant::now();
        while asked.elapsed() < CALL_TIME {
            if self.inbox.call(key) != before {
                return true;
            }
            thread::sleep(CALL_CHECK);
        }
        false
    }

    pub fn close_app(self: &Arc<Self>, app: PhoneApp) {
        self.in_background(move |phone, serial| {
            phone.adb.close_app(serial, &app.package)?;
            phone.notify(format!("Closed {}", app.name));
            Ok(())
        });
    }

    pub fn choose_files(self: &Arc<Self>) {
        let phone = self.clone();
        file_picker::choose_files(self.window_handle, move |files| match files {
            Ok(files) => phone.send_files(files),
            Err(error) => phone.notify(format!("Couldn't choose files: {error}")),
        });
    }

    pub fn send_files(self: &Arc<Self>, files: Vec<PathBuf>) {
        self.in_background(move |phone, serial| {
            let total = files.len();
            for (index, file) in files.iter().enumerate() {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                phone.notify(format!("Sending {name} ({} of {total})…", index + 1));
                let size = file.metadata().ok().map(|data| data.len());
                let entry = phone.transfers.add(&name, false, State::Moving { done: 0, total: size });
                let sent = transfer::send_file(&phone.adb, serial, file);
                phone.transfers.update(entry, match &sent {
                    Ok(_) => State::OnPhone("Downloads/Beside".into()),
                    Err(error) => State::Failed(error.to_string()),
                });
                phone.send(protocol::scan_file(&sent?));
            }
            let sent = if total == 1 { "Sent".to_string() } else { format!("Sent {total} files") };
            phone.notify(format!("{sent} to Downloads/Beside"));
            Ok(())
        });
    }

    /// Runs a phone task without holding up the window, and reports it if it fails.
    fn in_background(self: &Arc<Self>, task: impl FnOnce(&Arc<Self>, &str) -> Result<()> + Send + 'static) {
        let Some(serial) = self.link.lock().unwrap().as_ref().map(|link| link.serial.clone()) else {
            self.notify("Your phone is not connected");
            return;
        };
        let phone = self.clone();
        thread::spawn(move || {
            if let Err(error) = task(&phone, &serial) {
                eprintln!("{error:#}");
                phone.notify(format!("Didn't work: {error}"));
            }
        });
    }

    pub fn send(&self, message: Vec<u8>) {
        if let Some(link) = &*self.link.lock().unwrap() {
            // A closed channel means the connection just ended; the retry loop handles that.
            let _ = link.controls.send(message);
        }
    }

    /// Leaves the open app without Android's Home key, which would wake the phone's real screen.
    pub fn go_home(self: &Arc<Self>) {
        let target = self.link.lock().unwrap().as_ref().and_then(|link| {
            Some((link.serial.clone(), link.display.clone()?, link.home.clone()?))
        });
        let Some((serial, display, home)) = target else { return };
        let phone = self.clone();
        thread::spawn(move || {
            let command = format!(
                "am start --display {display} -a android.intent.action.MAIN -c android.intent.category.SECONDARY_HOME -n '{home}'"
            );
            if let Err(error) = phone.adb.run_on(&serial, &["shell", &command]) {
                eprintln!("home: {error}");
            }
        });
    }

    /// Connects, and reconnects whenever the connection ends, until Beside quits.
    fn run(self: &Arc<Self>) {
        while !self.is_stopping() {
            if self.is_paused() {
                if self.status() != Status::Disconnected {
                    self.set_status(Status::Disconnected);
                }
                thread::sleep(PAUSE_CHECK);
                continue;
            }
            self.set_status(Status::Connecting);
            let background = self.background.load(Ordering::Relaxed);
            let ended = self.run_session(background);
            *self.link.lock().unwrap() = None;
            self.pictures.clear();
            self.hidden_screen.reset();
            if self.has_changed(background) {
                continue;
            }
            if let Err(error) = ended {
                eprintln!("session: {error:#}");
                self.set_status(Status::Waiting(error.to_string()));
            }
            thread::sleep(RETRY_DELAY);
        }
    }

    /// Whether a session started for this mode should give way.
    fn has_changed(&self, background: bool) -> bool {
        self.is_stopping() || self.is_paused() || self.background.load(Ordering::Relaxed) != background
    }

    fn run_session(self: &Arc<Self>, background: bool) -> Result<()> {
        let serial = self.find_phone()?;
        self.remember(&serial, &device::phone_name(&self.adb, &serial)?)?;
        self.load_apps_in_background(&serial);
        let _screenshots = self.watch_screenshots(&serial)?;
        if background {
            self.run_clipboard_session(&serial)
        } else {
            self.run_window_session(&serial)
        }
    }

    fn run_window_session(self: &Arc<Self>, serial: &str) -> Result<()> {
        let home = self.adb.extra_home(serial);
        let mut server = Server::start(self, serial, SERVER_PATH, WINDOW_OPTIONS)?;
        // The server expects the video and control connections in this order.
        let video = server.connect_first()?;
        let control = server.open_socket()?;
        self.set_link(serial, &video, &control, home)?;
        self.watch_server_output(&mut server)?;
        let _sound = Sound::start(self, serial);
        let clipboard_reader = self.clone();
        thread::spawn(move || clipboard_reader.receive_clipboard(control));
        let _wifi_awake = self.adb.wifi_address(serial).map(WifiAwake::start);
        self.finish_connecting(serial, false)?;
        self.show_video(video)
    }

    fn run_clipboard_session(self: &Arc<Self>, serial: &str) -> Result<()> {
        let mut server = Server::start(self, serial, SERVER_PATH, BACKGROUND_OPTIONS)?;
        let control = server.connect_first()?;
        self.set_link(serial, &control, &control, None)?;
        self.watch_server_output(&mut server)?;
        self.finish_connecting(serial, true)?;
        self.receive_clipboard(control);
        bail!("Connection to the phone was lost")
    }

    fn set_link(&self, serial: &str, main: &TcpStream, control: &TcpStream, home: Option<String>) -> Result<()> {
        let (controls, queued) = channel();
        let writer = control.try_clone()?;
        thread::spawn(move || write_controls(writer, queued));
        let link = Link { serial: serial.to_string(), controls, main: main.try_clone()?, display: None, home };
        *self.link.lock().unwrap() = Some(link);
        Ok(())
    }

    fn finish_connecting(&self, serial: &str, background: bool) -> Result<()> {
        if self.has_changed(background) || self.is_forgotten(serial) {
            bail!("no longer needed");
        }
        self.set_status(Status::Connected);
        Ok(())
    }

    fn watch_server_output(self: &Arc<Self>, server: &mut Server) -> Result<()> {
        let output = server.process.stdout.take().context("no server output")?;
        let phone = self.clone();
        thread::spawn(move || phone.read_server_output(output));
        Ok(())
    }

    fn watch_screenshots(self: &Arc<Self>, serial: &str) -> Result<KillOnDrop> {
        let mut watcher = transfer::start_screenshot_watcher(&self.adb, serial)?;
        let output = watcher.stdout.take().context("no screenshot watcher output")?;
        let phone = self.clone();
        let serial = serial.to_string();
        thread::spawn(move || {
            transfer::watch_screenshots(output, |name| {
                if !phone.copy_screenshots.load(Ordering::Relaxed) {
                    return;
                }
                match transfer::copy_screenshot(&phone.adb, &serial, name) {
                    Ok(()) => {
                        phone.own_clipboard.store(clipboard::version(), Ordering::Relaxed);
                        phone.notify("Screenshot copied. Paste it with Ctrl+V");
                    }
                    Err(error) => eprintln!("screenshot: {error:#}"),
                }
            })
        });
        Ok(KillOnDrop(watcher))
    }

    fn show_video(self: &Arc<Self>, mut socket: TcpStream) -> Result<()> {
        protocol::read_u32(&mut socket).context("Connection to the phone was lost")?;
        let mut decoder: Option<Decoder> = None;
        let mut setup = Vec::new();
        let mut stats = Stats::new(self.show_stats);
        loop {
            match protocol::read_packet(&mut socket).context("Connection to the phone was lost")? {
                Packet::Session(size) => decoder = Some(Decoder::new(size)?),
                Packet::Config(data) => setup = data,
                Packet::Media(data) => {
                    let decoder = decoder.as_mut().context("the phone sent video before its size")?;
                    setup.extend(data);
                    let started = Instant::now();
                    let picture = decoder.decode(&setup)?;
                    stats.decoded_in(started.elapsed(), &self.pictures);
                    setup.clear();
                    if let Some(picture) = picture {
                        hidden_screen::look_at(self, &picture);
                        self.pictures.push(picture);
                        self.window.request_repaint();
                    }
                }
            }
        }
    }

    fn receive_clipboard(&self, mut socket: TcpStream) {
        while let Ok(message) = read_device_message(&mut socket) {
            let DeviceMessage::Clipboard(text) = message else { continue };
            *self.clipboard.lock().unwrap() = text.clone();
            if let Err(error) = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text)) {
                eprintln!("clipboard: {error}");
            }
        }
    }

    fn read_server_output(&self, output: impl Read) {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if let Some(display) = parse_display(&line) {
                if let Some(link) = &mut *self.link.lock().unwrap() {
                    link.display = Some(display);
                }
            }
            if self.show_stats {
                eprintln!("phone: {line}");
            }
        }
    }

    fn load_apps_in_background(self: &Arc<Self>, serial: &str) {
        if !self.apps.lock().unwrap().is_empty() {
            return;
        }
        let phone = self.clone();
        let serial = serial.to_string();
        thread::spawn(move || match phone.list_apps(&serial) {
            Ok(_) if phone.is_forgotten(&serial) => {}
            Ok(apps) => {
                *phone.apps.lock().unwrap() = apps;
                phone.window.request_repaint();
            }
            Err(error) => eprintln!("apps: {error:#}"),
        });
    }

    fn list_apps(&self, serial: &str) -> Result<Vec<PhoneApp>> {
        push_server(&self.adb, serial, APP_LIST_SERVER_PATH)?;
        let command = format!("{}; rm -f {APP_LIST_SERVER_PATH}", server_command(APP_LIST_SERVER_PATH, "list_apps=true"));
        let apps = parse_apps(&self.adb.run_on(serial, &["shell", &command])?);
        if apps.is_empty() {
            bail!("the phone returned no apps");
        }
        Ok(apps)
    }

    fn set_status(&self, status: Status) {
        *self.status.lock().unwrap() = status;
        self.window.request_repaint();
    }
}

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The server process on the phone and the local port that reaches it.
struct Server {
    process: Child,
    forward: Forward,
}

impl Server {
    fn start(phone: &Phone, serial: &str, path: &str, options: &str) -> Result<Self> {
        push_server(&phone.adb, serial, path)?;
        let id = SystemTime::now().duration_since(UNIX_EPOCH)?.subsec_nanos();
        let forward = Forward::open(&phone.adb, serial, &format!("localabstract:scrcpy_{id:08x}"))?;
        let options = format!("scid={id:08x} {options}");
        let process = phone.adb.spawn_shell(serial, &server_command(path, &options))?;
        Ok(Self { process, forward })
    }

    /// adb accepts connections before the server listens, so wait for the server's first byte.
    fn connect_first(&mut self) -> Result<TcpStream> {
        for _ in 0..CONNECT_ATTEMPTS {
            let mut socket = self.open_socket()?;
            if socket.read_exact(&mut [0]).is_ok() {
                return Ok(socket);
            }
            if self.process.try_wait()?.is_some() {
                bail!("The phone refused to start Beside");
            }
            thread::sleep(CONNECT_RETRY_DELAY);
        }
        bail!("The phone did not answer")
    }

    fn open_socket(&self) -> Result<TcpStream> {
        let socket = TcpStream::connect(("127.0.0.1", self.forward.port))?;
        socket.set_nodelay(true)?;
        Ok(socket)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// Sends tiny packets to the phone until dropped.
struct WifiAwake(Arc<AtomicBool>);

impl WifiAwake {
    fn start(phone_address: String) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let keep_running = running.clone();
        thread::spawn(move || {
            let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else { return };
            while keep_running.load(Ordering::Relaxed) {
                // Losing one of these packets, or a moment without Wi-Fi, does not matter.
                let _ = socket.send_to(&[0; 2], (phone_address.as_str(), DISCARD_PORT));
                thread::sleep(KEEP_AWAKE_INTERVAL);
            }
        });
        Self(running)
    }
}

impl Drop for WifiAwake {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Moves the phone's sound to this PC and back, whenever the user asks for it, until dropped.
struct Sound(Arc<AtomicBool>);

impl Sound {
    fn start(phone: &Arc<Phone>, serial: &str) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let (keep_running, phone, serial) = (running.clone(), phone.clone(), serial.to_string());
        thread::spawn(move || {
            let wanted = || keep_running.load(Ordering::Relaxed) && phone.sound_here.load(Ordering::Relaxed);
            while keep_running.load(Ordering::Relaxed) {
                if wanted() {
                    if let Err(error) = play_sound(&phone, &serial, wanted) {
                        eprintln!("sound: {error:#}");
                        thread::sleep(RETRY_DELAY);
                    }
                }
                thread::sleep(SOUND_CHECK_INTERVAL);
            }
        });
        Self(running)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Ending the server gives the sound back to the phone.
fn play_sound(phone: &Phone, serial: &str, wanted: impl Fn() -> bool) -> Result<()> {
    let mut server = Server::start(phone, serial, SOUND_SERVER_PATH, SOUND_OPTIONS)?;
    let socket = server.connect_first()?;
    let incoming = socket.try_clone()?;
    let player = thread::spawn(move || audio::play(incoming));
    while wanted() && !player.is_finished() {
        thread::sleep(SOUND_CHECK_INTERVAL);
    }
    let _ = socket.shutdown(Shutdown::Both);
    let ended = player.join().unwrap_or_else(|_| bail!("the player stopped"));
    if wanted() { ended } else { Ok(()) }
}

/// Prints pictures per second when Beside is started with --stats.
struct Stats {
    enabled: bool,
    since: Instant,
    slowest_decode: Duration,
}

impl Stats {
    fn new(enabled: bool) -> Self {
        Self { enabled, since: Instant::now(), slowest_decode: Duration::ZERO }
    }

    fn decoded_in(&mut self, time: Duration, pictures: &PictureQueue) {
        self.slowest_decode = self.slowest_decode.max(time);
        if self.enabled && self.since.elapsed() >= Duration::from_secs(1) {
            let counts = pictures.take_counts();
            let slowest = self.slowest_decode.as_millis();
            eprintln!(
                "video: {} decoded, {} shown, {} dropped, slowest decode {slowest} ms",
                counts.decoded, counts.shown, counts.dropped
            );
            *self = Self::new(true);
        }
    }
}

fn write_controls(mut socket: TcpStream, queued: Receiver<Vec<u8>>) {
    for message in queued {
        if socket.write_all(&message).is_err() {
            return;
        }
    }
}

fn push_server(adb: &Adb, serial: &str, phone_path: &str) -> Result<()> {
    let file_name = phone_path.rsplit('/').next().unwrap_or(phone_path);
    let local = std::env::temp_dir().join(file_name);
    std::fs::write(&local, SERVER)?;
    adb.run_on(serial, &["push", &local.to_string_lossy(), phone_path])?;
    Ok(())
}

fn server_command(path: &str, options: &str) -> String {
    format!("CLASSPATH={path} app_process / com.genymobile.scrcpy.Server {SERVER_VERSION} {options}")
}

fn parse_display(line: &str) -> Option<String> {
    let id = line.split("New display:").nth(1)?.split("(id=").nth(1)?.split(')').next()?;
    id.chars().all(|c| c.is_ascii_digit()).then(|| id.to_string())
}

/// Largest rectangle with the video's shape that fits the space.
pub fn fit(video: Size, space: egui::Vec2) -> egui::Vec2 {
    let video = egui::vec2(video.width as f32, video.height as f32);
    video * (space.x / video.x).min(space.y / video.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_id_is_found_in_server_output() {
        assert_eq!(parse_display("[server] INFO: New display: 720x1600/280 (id=17)").unwrap(), "17");
        assert_eq!(parse_display("[server] INFO: Device: Pixel 7"), None);
    }

    #[test]
    fn video_keeps_its_shape() {
        let size = fit(Size { width: 720, height: 1600 }, egui::vec2(1000.0, 800.0));
        assert_eq!(size, egui::vec2(360.0, 800.0));
    }
}
