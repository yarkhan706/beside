//! Talks to the Beside app on the phone: notifications, files, text and pictures.
//! It has its own connection, so it keeps working while the window is closed.

use crate::adb::Forward;
use crate::device;
use crate::direct::DirectFile;
use crate::inbox::{self, Call, Kind};
use crate::protocol::read_u32;
use crate::session::Phone;
use crate::toasts::{Line, Notification, Toasts};
use crate::transfer::{self, unused_name};
use crate::transfers::State;
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Data::Json::{JsonObject, JsonValue};

const PHONE_SOCKET: &str = "localabstract:app.beside.phone";
const PURPOSE_EVENTS: u8 = b'E';
const PURPOSE_FILE: u8 = b'F';
const PURPOSE_DIRECT_FILE: u8 = b'D';
const PURPOSE_PICTURE: u8 = b'P';
const PURPOSE_ICONS: u8 = b'I';
/// From this version on, the phone app wants to know what this PC is called.
const KNOWS_PC_NAME: u32 = 2;
/// From this version on, the phone app can forget a PC and says whether it knows one.
const CAN_FORGET: u32 = 3;
/// From this version on, the phone app answers and ends calls, and clears notifications.
const TAKES_ORDERS: u32 = 4;
const RETRY_DELAY: Duration = Duration::from_secs(5);
const STOP_CHECK: Duration = Duration::from_millis(200);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
const STALLED_TIME: Duration = Duration::from_secs(30);
const MAX_CHUNK_BYTES: usize = 1 << 20;
const MAX_NAME_LENGTH: usize = 150;
const MAX_ICON_BYTES: usize = 1 << 20;

#[derive(Default)]
pub struct Companion {
    /// Set once the phone app has answered.
    port: Mutex<Option<u16>>,
    events: Mutex<Option<TcpStream>>,
    has_icons: AtomicBool,
    takes_orders: AtomicBool,
}

struct OfferedFile {
    id: i32,
    name: String,
    size: Option<u64>,
}

enum Event {
    /// The version says what the phone app understands.
    Hello { version: u32, knows_no_pc: bool },
    /// The phone app has saved the name of this PC.
    Met,
    /// The user wants both devices to forget each other.
    Forget,
    /// Whether the phone itself is unlocked with its screen on.
    InUse(bool),
    /// The user disconnected on the phone.
    Paused,
    Notification(Notification),
    /// One that the phone already had when it connected. `Listed` follows the last one.
    Current(Notification),
    Listed,
    Removed(String),
    File(OfferedFile),
    Text { id: i32, text: String },
}

impl Companion {
    pub fn is_connected(&self) -> bool {
        self.port.lock().unwrap().is_some()
    }

    /// Connects, and reconnects whenever the connection ends, until Beside quits.
    pub fn run(&self, phone: &Arc<Phone>) {
        let mut toasts = Toasts::new();
        while !phone.is_stopping() {
            if phone.is_paused_here() {
                thread::sleep(STOP_CHECK);
                continue;
            }
            if let Err(error) = self.serve(phone, &mut toasts) {
                phone.log(format_args!("phone app: {error:#}"));
            }
            *self.port.lock().unwrap() = None;
            *self.events.lock().unwrap() = None;
            self.takes_orders.store(false, Ordering::Relaxed);
            phone.set_in_use(false);
            toasts.stop_ringing();
            phone.inbox.forget_calls();
            phone.repaint();
            let ended = Instant::now();
            while !phone.is_stopping() && ended.elapsed() < RETRY_DELAY {
                thread::sleep(STOP_CHECK);
            }
        }
    }

    pub fn stop(&self) {
        if let Some(events) = &*self.events.lock().unwrap() {
            let _ = events.shutdown(Shutdown::Both);
        }
    }

    /// Tells the phone to do something with one of its notifications. Returns whether it was sent.
    pub fn order(&self, what: &str, key: &str) -> bool {
        let sent = self.takes_orders.load(Ordering::Relaxed) && describe(what, &[("key", key)]).and_then(|line| self.write(&line)).is_ok();
        if !sent {
            eprintln!("the phone cannot be told to {what}");
        }
        sent
    }

    /// The next phone has other apps.
    pub fn forget_icons(&self) {
        self.has_icons.store(false, Ordering::Relaxed);
        if let Some(folder) = icon_folder().filter(|folder| folder.exists()) {
            if let Err(error) = std::fs::remove_dir_all(folder) {
                eprintln!("app icons: {error}");
            }
        }
    }

    /// Puts a PNG on the phone's clipboard.
    pub fn send_picture(&self, png: &[u8]) -> Result<()> {
        let port = self.port.lock().unwrap().context("Pasting pictures needs the Beside app on your phone")?;
        let mut socket = open(port, PURPOSE_PICTURE)?;
        socket.set_read_timeout(Some(STALLED_TIME))?;
        socket.write_all(&u32::try_from(png.len())?.to_be_bytes())?;
        socket.write_all(png)?;
        socket.read_exact(&mut [0]).context("The phone did not take the picture")
    }

    fn serve(&self, phone: &Arc<Phone>, toasts: &mut Toasts) -> Result<()> {
        let serial = phone.find_phone()?;
        let forward = Forward::open(&phone.adb, &serial, PHONE_SOCKET)?;
        let events = open(forward.port, PURPOSE_EVENTS)?;
        *self.events.lock().unwrap() = Some(events.try_clone()?);
        if phone.is_stopping() || phone.is_paused_here() || phone.is_forgotten(&serial) {
            return Ok(());
        }
        let (files, offered) = channel();
        let receiver = FileReceiver { phone: phone.clone(), serial: serial.clone(), port: forward.port };
        thread::spawn(move || receiver.run(offered));

        for line in BufReader::new(events).lines() {
            match parse_event(&line?) {
                Ok(Event::Paused) => {
                    phone.set_paused_on_phone(true);
                    bail!("disconnected on the phone");
                }
                Ok(Event::Hello { version, knows_no_pc }) => {
                    phone.set_paused_on_phone(false);
                    self.takes_orders.store(version >= TAKES_ORDERS, Ordering::Relaxed);
                    if knows_no_pc && phone.has_met(&serial) {
                        phone.forgotten_by_phone();
                        bail!("forgotten on the phone while this PC was away");
                    }
                    if version >= CAN_FORGET && !knows_no_pc {
                        phone.meet(&serial);
                    }
                    if version >= KNOWS_PC_NAME {
                        self.write(&describe("pc", &[("name", &device::pc_name())])?)?;
                    }
                    *self.port.lock().unwrap() = Some(forward.port);
                    phone.inbox.start_listing();
                    if !self.has_icons.swap(true, Ordering::Relaxed) {
                        fetch_icons_in_background(phone, forward.port);
                    }
                }
                Ok(Event::Met) => phone.meet(&serial),
                Ok(Event::Forget) => {
                    phone.forgotten_by_phone();
                    bail!("forgotten on the phone");
                }
                Ok(Event::InUse(in_use)) => phone.set_in_use(in_use),
                Ok(Event::Notification(notification)) => {
                    phone.history.add(&notification);
                    phone.inbox.add(notification.clone());
                    phone.repaint();
                    toasts.show(phone, notification);
                }
                Ok(Event::Current(notification)) => {
                    phone.history.add_current(&notification);
                    phone.inbox.list_current(notification);
                }
                Ok(Event::Listed) => {
                    phone.inbox.finish_listing();
                    phone.repaint();
                }
                Ok(Event::Removed(key)) => {
                    phone.inbox.remove(&key);
                    phone.repaint();
                    toasts.remove(&key);
                }
                Ok(Event::File(file)) => files.send(file).context("file receiver stopped")?,
                Ok(Event::Text { id, text }) => {
                    let copied = phone.receive_text(&text);
                    self.reply(id, copied.map(|()| "Copied. Paste it on your PC with Ctrl+V".into()));
                }
                Err(error) => eprintln!("phone app sent something unexpected: {error:#}"),
            }
        }
        bail!("not running on the phone")
    }

    /// Tells the phone what became of something it sent.
    fn reply(&self, id: i32, result: Result<String>) {
        if let Err(error) = describe_result(id, &result).and_then(|line| self.write(&line)) {
            eprintln!("reply to phone: {error:#}");
        }
    }

    fn write(&self, line: &str) -> Result<()> {
        let events = self.events.lock().unwrap();
        Ok(events.as_ref().context("disconnected")?.write_all(line.as_bytes())?)
    }
}

fn fetch_icons_in_background(phone: &Arc<Phone>, port: u16) {
    let phone = phone.clone();
    thread::spawn(move || {
        let fetched = open(port, PURPOSE_ICONS).and_then(|socket| save_icons(BufReader::new(socket)));
        if let Err(error) = fetched {
            eprintln!("app icons: {error:#}");
            phone.companion.has_icons.store(false, Ordering::Relaxed);
        }
        phone.icons_version.fetch_add(1, Ordering::Relaxed);
        phone.repaint();
    });
}

fn save_icons(mut from: impl Read) -> Result<()> {
    loop {
        let mut length = [0; 2];
        from.read_exact(&mut length)?;
        let mut package = vec![0; u16::from_be_bytes(length).into()];
        from.read_exact(&mut package)?;
        if package.is_empty() {
            return Ok(());
        }
        let length = read_u32(&mut from)? as usize;
        if length > MAX_ICON_BYTES {
            bail!("unexpected icon of {length} bytes");
        }
        let mut png = vec![0; length];
        from.read_exact(&mut png)?;
        save_icon(&String::from_utf8(package)?, &png)?;
    }
}

pub fn save_icon(package: &str, png: &[u8]) -> Result<PathBuf> {
    let path = icon_path(package).context("unexpected package name")?;
    std::fs::create_dir_all(path.parent().context("no folder")?)?;
    std::fs::write(&path, png)?;
    Ok(path)
}

/// Receives the offered files one after another.
struct FileReceiver {
    phone: Arc<Phone>,
    serial: String,
    port: u16,
}

impl FileReceiver {
    fn run(self, offered: Receiver<OfferedFile>) {
        for file in offered {
            let result = self.receive(&file);
            if let Err(error) = &result {
                eprintln!("file: {error:#}");
            }
            let place = result.map(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                format!("On your PC: Downloads\\Beside\\{name}")
            });
            self.phone.companion.reply(file.id, place);
        }
    }

    fn receive(&self, file: &OfferedFile) -> Result<PathBuf> {
        let phone = &self.phone;
        let entry = phone.transfers.add(&file.name, true, State::Moving { done: 0, total: file.size });
        let started = Instant::now();
        let mut last_shown = Instant::now();
        let mut done = 0;
        let result = transfer::received_folder().and_then(|folder| {
            let mut source = self.open_source(file.id)?;
            save(&mut source, &folder, &file.name, |length| {
                done += length as u64;
                if last_shown.elapsed() >= PROGRESS_INTERVAL {
                    last_shown = Instant::now();
                    phone.transfers.update(entry, State::Moving { done, total: file.size });
                    phone.repaint();
                }
            })
        });
        match &result {
            Ok(path) => {
                let speed = done as f64 / 1e6 / started.elapsed().as_secs_f64();
                phone.log(format_args!("received {done} bytes at {speed:.1} MB/s"));
                phone.transfers.update(entry, State::Saved(path.clone()));
                phone.notify(format!("Received {}", file.name));
            }
            Err(error) => {
                phone.transfers.update(entry, State::Failed(error.to_string()));
                phone.notify(format!("{} didn't arrive", file.name));
            }
        }
        result
    }

    /// Prefers Wi-Fi directly. Some networks stop devices from reaching each other, so adb is the fallback.
    fn open_source(&self, id: i32) -> Result<Source> {
        match self.open_direct(id) {
            Ok(direct) => return Ok(Source::Direct(direct)),
            Err(error) => self.phone.log(format_args!("using the slower route: {error:#}")),
        }
        let mut socket = open(self.port, PURPOSE_FILE)?;
        socket.set_read_timeout(Some(STALLED_TIME))?;
        socket.write_all(&id.to_be_bytes())?;
        Ok(Source::Adb { socket, chunk: Vec::new() })
    }

    fn open_direct(&self, id: i32) -> Result<DirectFile> {
        let address = self.phone.adb.wifi_address(&self.serial).context("the phone is not on Wi-Fi")?;
        let mut socket = open(self.port, PURPOSE_DIRECT_FILE)?;
        socket.set_read_timeout(Some(STALLED_TIME))?;
        socket.write_all(&id.to_be_bytes())?;
        socket.write_all(&(address.len() as u16).to_be_bytes())?;
        socket.write_all(address.as_bytes())?;
        DirectFile::open(&mut socket, &address)
    }
}

enum Source {
    Direct(DirectFile),
    Adb { socket: TcpStream, chunk: Vec<u8> },
}

impl Source {
    /// Returns the next part of the file, or nothing once all of it has arrived.
    fn next(&mut self) -> Result<Option<&[u8]>> {
        match self {
            Self::Direct(file) => file.next(),
            Self::Adb { socket, chunk } => {
                let length = read_u32(socket)? as usize;
                if length > MAX_CHUNK_BYTES {
                    bail!("unexpected chunk of {length} bytes");
                }
                chunk.resize(length, 0);
                socket.read_exact(chunk)?;
                Ok((length > 0).then_some(chunk.as_slice()))
            }
        }
    }
}

/// Saves under a temporary name first, so an interrupted file never looks complete.
fn save(source: &mut Source, folder: &Path, name: &str, mut progress: impl FnMut(usize)) -> Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let listing: Vec<String> =
        std::fs::read_dir(folder)?.filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().into_owned())).collect();
    let taken: Vec<&str> = listing.iter().map(String::as_str).collect();
    let name = unused_name(&safe_name(name), &taken);
    let partial = folder.join(format!("{name}.part"));
    let mut write = || -> Result<()> {
        let mut file = File::create(&partial)?;
        while let Some(part) = source.next().context("the connection was lost")? {
            file.write_all(part)?;
            progress(part.len());
        }
        Ok(())
    };
    if let Err(error) = write() {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    let path = folder.join(name);
    std::fs::rename(&partial, &path)?;
    Ok(path)
}

/// Turns the phone's file name into one that Windows accepts and that stays inside the folder.
fn safe_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']).trim_start();
    if cleaned.is_empty() {
        return "Shared file".into();
    }
    let (stem, extension) = cleaned.rsplit_once('.').map_or((cleaned, None), |(stem, extension)| (stem, Some(extension)));
    let device = cleaned.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let is_numbered = |prefix: &str| device.strip_prefix(prefix).is_some_and(|rest| rest.chars().count() == 1);
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) || is_numbered("COM") || is_numbered("LPT");
    let mut safe = if reserved { "_".to_string() } else { String::new() };
    safe.extend(stem.chars().take(MAX_NAME_LENGTH));
    if let Some(extension) = extension {
        safe.push('.');
        safe.extend(extension.chars().take(20));
    }
    safe
}

fn open(port: u16, purpose: u8) -> Result<TcpStream> {
    let mut socket = TcpStream::connect(("127.0.0.1", port))?;
    socket.set_nodelay(true)?;
    socket.write_all(&[purpose])?;
    Ok(socket)
}

fn parse_event(line: &str) -> Result<Event> {
    let json = JsonObject::Parse(&HSTRING::from(line))?;
    let text = |name: &str| json.GetNamedString(&HSTRING::from(name)).map(|value| value.to_string());
    let number = |name: &str| json.GetNamedNumber(&HSTRING::from(name));
    let yes = |name: &str| json.GetNamedBoolean(&HSTRING::from(name));
    let earlier = || -> Result<Vec<Line>> {
        let messages = json.GetNamedArray(&HSTRING::from("earlier"))?;
        let mut lines = Vec::new();
        for index in 0..messages.Size()? {
            let message = messages.GetObjectAt(index)?;
            let text = message.GetNamedString(&HSTRING::from("text"))?.to_string();
            lines.push(Line { text, time: message.GetNamedNumber(&HSTRING::from("time"))? as u64 });
        }
        lines.reverse();
        Ok(lines)
    };
    let notification = || -> Result<Notification> {
        let time = number("time").map_or_else(|_| inbox::now(), |time| time as u64);
        Ok(Notification {
            key: text("key")?,
            package: text("package")?,
            app: text("app")?,
            title: text("title")?,
            text: text("text")?,
            icon: text("icon").ok(),
            kind: match text("kind").unwrap_or_default().as_str() {
                "MESSAGES" => Kind::Message,
                "CALLS" => Kind::Call,
                "EMAIL" => Kind::Email,
                _ => Kind::Other,
            },
            call: match text("call").unwrap_or_default().as_str() {
                "RINGING" => Some(Call::Ringing),
                "ACTIVE" => Some(Call::Active),
                _ => None,
            },
            time,
            sent: number("sent").map_or(time, |sent| sent as u64),
            earlier: earlier().unwrap_or_default(),
        })
    };
    Ok(match text("type")?.as_str() {
        "hello" => Event::Hello { version: number("version").unwrap_or(1.0) as u32, knows_no_pc: yes("new").unwrap_or(false) },
        "met" => Event::Met,
        "forget" => Event::Forget,
        "in_use" => Event::InUse(yes("value")?),
        "paused" => Event::Paused,
        "notification" => Event::Notification(notification()?),
        "current" => Event::Current(notification()?),
        "listed" => Event::Listed,
        "removed" => Event::Removed(text("key")?),
        "file" => {
            let size = number("size").ok().filter(|size| *size >= 0.0).map(|size| size as u64);
            Event::File(OfferedFile { id: number("id")? as i32, name: text("name")?, size })
        }
        "text" => Event::Text { id: number("id")? as i32, text: text("text")? },
        other => bail!("unknown event {other}"),
    })
}

fn describe_result(id: i32, result: &Result<String>) -> Result<String> {
    let json = JsonObject::new()?;
    let place = result.as_deref().unwrap_or_default();
    json.SetNamedValue(&HSTRING::from("id"), &JsonValue::CreateNumberValue(id.into())?)?;
    json.SetNamedValue(&HSTRING::from("ok"), &JsonValue::CreateBooleanValue(result.is_ok())?)?;
    json.SetNamedValue(&HSTRING::from("place"), &JsonValue::CreateStringValue(&HSTRING::from(place))?)?;
    Ok(format!("{}\n", json.Stringify()?))
}

fn describe(kind: &str, details: &[(&str, &str)]) -> Result<String> {
    let json = JsonObject::new()?;
    for (key, value) in [("type", kind)].iter().chain(details) {
        json.SetNamedValue(&HSTRING::from(*key), &JsonValue::CreateStringValue(&HSTRING::from(*value))?)?;
    }
    Ok(format!("{}\n", json.Stringify()?))
}

pub fn run(phone: &Arc<Phone>) {
    phone.companion.run(phone);
}

/// Icons are saved by package name, so it must not be able to point anywhere else.
pub fn icon_path(package: &str) -> Option<PathBuf> {
    let valid = crate::adb::is_package(package) && !package.contains("..");
    valid.then(|| icon_folder().map(|folder| folder.join(format!("{package}.png")))).flatten()
}

fn icon_folder() -> Option<PathBuf> {
    crate::settings::folder().map(|folder| folder.join("icons"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn source_sending(bytes: &'static [u8]) -> Source {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        thread::spawn(move || listener.accept().unwrap().0.write_all(bytes).unwrap());
        Source::Adb { socket, chunk: Vec::new() }
    }

    fn empty_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("beside-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn complete_file_is_saved_without_replacing_another() {
        let folder = empty_folder("complete");
        for expected in ["a.txt", "a (1).txt"] {
            let path = save(&mut source_sending(b"\0\0\0\x02hi\0\0\0\x01!\0\0\0\0"), &folder, "a.txt", |_| {}).unwrap();
            assert_eq!(path, folder.join(expected));
            assert_eq!(std::fs::read(path).unwrap(), b"hi!");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn interrupted_file_leaves_nothing_behind() {
        let folder = empty_folder("interrupted");
        assert!(save(&mut source_sending(b"\0\0\0\x02hi"), &folder, "a.txt", |_| {}).is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_from_the_phone_cannot_escape_the_folder() {
        assert_eq!(safe_name("..\\..\\evil.exe"), ".._.._evil.exe");
        assert_eq!(safe_name("a/b:c?.jpg"), "a_b_c_.jpg");
        assert_eq!(safe_name(".."), "Shared file");
        assert_eq!(safe_name("nul.txt"), "_nul.txt");
        assert_eq!(safe_name("Com1"), "_Com1");
        assert_eq!(safe_name("command.txt"), "command.txt");
        assert_eq!(safe_name("photo.jpg"), "photo.jpg");
        assert_eq!(safe_name(&"x".repeat(400)).len(), MAX_NAME_LENGTH);
    }

    #[test]
    fn events_are_understood() {
        let Event::File(file) = parse_event(r#"{"type":"file","id":7,"name":"a \"b\".jpg","size":-1}"#).unwrap() else { panic!() };
        assert_eq!((file.id, file.name.as_str(), file.size), (7, "a \"b\".jpg", None));
        assert!(matches!(parse_event(r#"{"type":"hello"}"#).unwrap(), Event::Hello { version: 1, knows_no_pc: false }));
        assert!(matches!(parse_event(r#"{"type":"hello","version":3,"new":true}"#).unwrap(), Event::Hello { version: 3, knows_no_pc: true }));
        assert!(matches!(parse_event(r#"{"type":"met"}"#).unwrap(), Event::Met));
        assert!(matches!(parse_event(r#"{"type":"forget"}"#).unwrap(), Event::Forget));
        assert!(matches!(parse_event(r#"{"type":"in_use","value":true}"#).unwrap(), Event::InUse(true)));
        assert!(parse_event(r#"{"type":"in_use"}"#).is_err());
        assert!(matches!(parse_event(r#"{"type":"paused"}"#).unwrap(), Event::Paused));
        let current = r#"{"type":"current","key":"k","package":"a.b","app":"A","title":"T","text":"x","kind":"CALLS","call":"RINGING","time":5,"sent":4,"earlier":[{"text":"a","time":1},{"text":"b","time":2}]}"#;
        let Event::Current(current) = parse_event(current).unwrap() else { panic!() };
        assert_eq!((current.kind, current.call, current.time), (Kind::Call, Some(Call::Ringing), 5));
        assert_eq!((current.sent, current.earlier.len(), current.earlier[0].text.as_str()), (4, 2, "b"));
        assert!(parse_event(r#"{"type":"future"}"#).is_err());
        assert!(parse_event("nonsense").is_err());
    }

    #[test]
    fn the_phone_learns_the_name_of_this_pc() {
        let line = describe("pc", &[("name", "A \"good\" PC")]).unwrap();
        assert!(line.ends_with('\n'));
        let json = JsonObject::Parse(&HSTRING::from(line.trim())).unwrap();
        assert_eq!(json.GetNamedString(&HSTRING::from("name")).unwrap().to_string(), "A \"good\" PC");
    }

    #[test]
    fn replies_are_escaped() {
        let line = describe_result(7, &Ok("Downloads\\a".into())).unwrap();
        let json = JsonObject::Parse(&HSTRING::from(line.trim())).unwrap();
        assert_eq!(json.GetNamedString(&HSTRING::from("place")).unwrap().to_string(), "Downloads\\a");
    }
}
