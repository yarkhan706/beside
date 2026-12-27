//! Runs adb and reads what it says about the phone.

use crate::known::{phone_id, Known};
use anyhow::{bail, Context, Result};
use std::net::SocketAddr;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WIRELESS_SERIAL_MARKER: &str = "_adb-tls-connect";
const EMULATOR_MARKER: &str = "emulator-";
/// Only adb is allowed to send this. 32 lets it reach an app that was stopped.
const FORGET_COMMAND: &str = "am broadcast -f 32 -n app.beside.phone/.ForgetReceiver";
const CONNECT_TRIES: u32 = 10;
const CONNECT_RETRY_DELAY: Duration = Duration::from_secs(1);
const PAIRING_MARKER: &str = "_adb-tls-pairing";

#[derive(Clone)]
pub struct Adb {
    path: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhoneApp {
    pub name: String,
    pub package: String,
}

impl Adb {
    /// Prefers an adb.exe next to Beside, then the one its installer adds, then the Android SDK, then PATH.
    pub fn locate() -> Self {
        let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf()));
        let beside = folder.as_ref().map(|folder| folder.join("adb.exe"));
        let installed = folder.map(|folder| folder.join("platform-tools/adb.exe"));
        let sdk = std::env::var_os("ANDROID_HOME").map(|home| PathBuf::from(home).join("platform-tools/adb.exe"));
        let path = [beside, installed, sdk].into_iter().flatten().find(|path| path.is_file());
        Self { path: path.unwrap_or_else(|| PathBuf::from("adb")) }
    }

    /// Setting ANDROID_SERIAL picks a certain phone, as it does for adb itself.
    pub fn find_phone(&self, known: &Known) -> Result<String> {
        if let Ok(serial) = std::env::var("ANDROID_SERIAL") {
            return Ok(serial);
        }
        let devices = self.run(&["devices"])?;
        // The address alone does not tell that this is a forgotten phone.
        let is_allowed = |serial: &&str| !known.is_forgotten(&self.identify(serial));
        allowed_phones(&devices, known).into_iter().find(is_allowed).map(str::to_string).context("Phone not found. Check Wi-Fi and Wireless debugging")
    }

    /// What stays the same however adb reaches the phone. Only a plain address has to be looked up.
    pub fn identify(&self, serial: &str) -> String {
        let asked = serial.contains(':').then(|| self.run_on(serial, &["shell", "getprop ro.serialno"]).ok()).flatten();
        let id = asked.as_deref().map(str::trim).filter(|id| !id.is_empty());
        id.unwrap_or_else(|| phone_id(serial)).to_string()
    }

    /// Where a phone nearby that is being paired can be reached. A phone that scanned a QR code uses
    /// the name from that code.
    pub fn pairing_address(&self, name: Option<&str>) -> Result<Option<SocketAddr>> {
        Ok(parse_pairing_address(&self.run(&["mdns", "services"])?, name))
    }

    /// Returns adb's name for the phone, if adb tells it.
    pub fn pair(&self, address: SocketAddr, code: &str) -> Result<Option<String>> {
        let said = self.run(&["pair", &address.to_string(), code])?;
        if !said.contains("Successfully paired") {
            bail!("{}", said.trim());
        }
        Ok(parse_paired(&said))
    }

    /// Connects to a phone that was just paired. It can take the phone a moment to be ready.
    pub fn connect_paired(&self, name: &str) -> bool {
        let service = format!("{name}.{WIRELESS_SERIAL_MARKER}._tcp");
        for _ in 0..CONNECT_TRIES {
            let is_ready = self.run(&["devices"]).is_ok_and(|devices| ready_phones(&devices).any(|serial| serial.starts_with(name)));
            if is_ready || self.run(&["connect", &service]).is_ok_and(|said| is_connected(&said)) {
                return true;
            }
            thread::sleep(CONNECT_RETRY_DELAY);
        }
        false
    }

    /// Makes the Beside app forget this PC, also when the app is not running. Returns whether it did.
    pub fn forget_on_phone(&self, serial: &str) -> bool {
        let said = self.run_on(serial, &["shell", FORGET_COMMAND]);
        said.is_ok_and(|said| said.contains("result=1"))
    }

    /// The names under which forgotten phones are connected right now.
    pub fn forgotten_phones(&self, known: &Known) -> Result<Vec<String>> {
        let devices = self.run(&["devices"])?;
        Ok(ready_phones(&devices).filter(|serial| known.is_forgotten(&self.identify(serial))).map(str::to_string).collect())
    }

    /// Ends adb's own connection, unless it is a cable.
    pub fn disconnect(&self, serial: &str) -> Result<()> {
        if serial.contains(WIRELESS_SERIAL_MARKER) || serial.contains(':') {
            self.run(&["disconnect", serial])?;
        }
        Ok(())
    }

    pub fn run(&self, args: &[&str]) -> Result<String> {
        let output = self.command(args).output().context("Could not run adb")?;
        if !output.status.success() {
            bail!("adb {}: {}", args[0], String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    pub fn run_on(&self, serial: &str, args: &[&str]) -> Result<String> {
        self.run(&[&["-s", serial], args].concat())
    }

    pub fn spawn_shell(&self, serial: &str, command: &str) -> Result<Child> {
        self.command(&["-s", serial, "shell", command])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Could not run adb")
    }

    pub fn wifi_address(&self, serial: &str) -> Option<String> {
        parse_ipv4(&self.run_on(serial, &["shell", "ip -4 -o addr show wlan0"]).ok()?)
    }

    /// Answers or ends a normal call as the keys of a phone do. Only while the phone app has one,
    /// because the keys do other things otherwise.
    pub fn press_call_key(&self, serial: &str, dialer: &str, key: CallKey) -> Result<()> {
        let known = self.run_on(serial, &["shell", "cmd telecom get-default-dialer"])?;
        if !known.lines().any(|line| line.trim() == dialer) {
            bail!("{dialer} is not the phone app");
        }
        self.run_on(serial, &["shell", &format!("input keyevent {}", key as u32)])?;
        Ok(())
    }

    /// Removes an app from Recents, as swiping it away does. It can still receive messages.
    pub fn close_app(&self, serial: &str, package: &str) -> Result<()> {
        for task in find_tasks(&self.run_on(serial, &["shell", "am stack list"])?, package) {
            self.run_on(serial, &["shell", &format!("am stack remove {task}")])?;
        }
        Ok(())
    }

    /// The phone's home screen for extra displays. Android must be told exactly which one to open,
    /// or it opens on the phone's real screen instead.
    pub fn extra_home(&self, serial: &str) -> Option<String> {
        let query = "cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.SECONDARY_HOME";
        parse_component(&self.run_on(serial, &["shell", query]).ok()?)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.path);
        command.args(args).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
        command
    }
}

#[derive(Clone, Copy)]
pub enum CallKey {
    Answer = 5,
    End = 6,
}

/// A local port that reaches a socket on the phone, for as long as this exists.
pub struct Forward {
    adb: Adb,
    serial: String,
    pub port: u16,
}

impl Forward {
    pub fn open(adb: &Adb, serial: &str, phone_socket: &str) -> Result<Self> {
        let port = adb.run_on(serial, &["forward", "tcp:0", phone_socket])?;
        let port = port.trim().parse().context("adb gave no port")?;
        Ok(Self { adb: adb.clone(), serial: serial.to_string(), port })
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        let _ = self.adb.run_on(&self.serial, &["forward", "--remove", &format!("tcp:{}", self.port)]);
    }
}

fn ready_phones(devices: &str) -> impl Iterator<Item = &str> {
    let ready = devices.lines().filter_map(|line| line.trim_end().strip_suffix("\tdevice"));
    // An emulator is there for testing. It must never take the place of a phone that is away.
    ready.filter(|serial| !serial.starts_with(EMULATOR_MARKER))
}

/// The phones that may be used, best first: the one from last time, and then Wi-Fi over USB.
fn allowed_phones<'a>(devices: &'a str, known: &Known) -> Vec<&'a str> {
    let mut allowed: Vec<&str> = ready_phones(devices).filter(|serial| !known.is_forgotten(serial)).collect();
    allowed.sort_by_key(|serial| (!known.is_phone(serial), !serial.contains(WIRELESS_SERIAL_MARKER)));
    allowed
}

fn is_connected(said: &str) -> bool {
    said.starts_with("connected to") || said.starts_with("already connected to")
}

fn parse_pairing_address(services: &str, name: Option<&str>) -> Option<SocketAddr> {
    let is_wanted = |line: &&str| line.contains(PAIRING_MARKER) && name.is_none_or(|name| line.split_whitespace().next() == Some(name));
    services.lines().filter(is_wanted).find_map(|line| line.split_whitespace().last()?.parse().ok())
}

fn parse_paired(said: &str) -> Option<String> {
    let name = said.split("[guid=").nth(1)?.split(']').next()?;
    name.starts_with("adb-").then(|| name.to_string())
}

/// Finds the root tasks that contain the package.
fn find_tasks(listing: &str, package: &str) -> Vec<u32> {
    let mut tasks = Vec::new();
    let mut root: Option<u32> = None;
    for line in listing.lines() {
        if let Some(rest) = line.strip_prefix("RootTask id=") {
            root = rest.split_whitespace().next().and_then(|id| id.parse().ok());
        } else if let Some((_, activity)) = line.trim_start().strip_prefix("taskId=").and_then(|rest| rest.split_once(": ")) {
            if activity.split('/').next() == Some(package) {
                tasks.extend(root.take());
            }
        }
    }
    tasks
}

fn parse_component(activities: &str) -> Option<String> {
    let is_component = |text: &&str| text.split_once('/').is_some_and(|(package, _)| is_package(package));
    activities.lines().map(str::trim).find(is_component).map(str::to_string)
}

fn parse_ipv4(addresses: &str) -> Option<String> {
    let after_inet = addresses.split("inet ").nth(1)?;
    Some(after_inet.split('/').next()?.to_string())
}

/// Parses the server's app list. A long name puts its package on the following line.
pub fn parse_apps(listing: &str) -> Vec<PhoneApp> {
    let mut apps = Vec::new();
    let mut long_name: Option<String> = None;
    for line in listing.lines() {
        let line = line.trim();
        let entry = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
        match (entry, long_name.take()) {
            (Some(entry), _) => match entry.rsplit_once(char::is_whitespace) {
                Some((name, package)) if is_package(package) => apps.push(new_app(name, package)),
                _ => long_name = Some(entry.to_string()),
            },
            (None, Some(name)) if is_package(line) => apps.push(new_app(&name, line)),
            _ => {}
        }
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

fn new_app(name: &str, package: &str) -> PhoneApp {
    PhoneApp { name: name.trim().to_string(), package: package.to_string() }
}

pub fn is_package(text: &str) -> bool {
    text.contains('.') && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wireless_phone_is_preferred_over_usb() {
        let devices = "List of devices attached\nUSB1\tdevice\nadb-X._adb-tls-connect._tcp\tdevice\n";
        assert_eq!(allowed_phones(devices, &Known::default())[0], "adb-X._adb-tls-connect._tcp");
    }

    #[test]
    fn offline_and_unauthorized_phones_are_skipped() {
        assert_eq!(allowed_phones("List of devices attached\nemulator-5554\tdevice\n", &Known::default()), [""; 0]);
        assert_eq!(allowed_phones("List of devices attached\nA\toffline\nB\tunauthorized\n", &Known::default()), [""; 0]);
    }

    #[test]
    fn the_phone_from_last_time_comes_first_and_a_forgotten_one_never() {
        let devices = "List of devices attached\nadb-NEW-x._adb-tls-connect._tcp\tdevice\nOLD\tdevice\n";
        let mut known = Known::default();
        known.remember("OLD", "Old");
        assert_eq!(allowed_phones(devices, &known)[0], "OLD");
        known.forget();
        assert_eq!(allowed_phones(devices, &known)[0], "adb-NEW-x._adb-tls-connect._tcp");
        assert_eq!(allowed_phones("OLD\tdevice\n", &known), [""; 0]);
    }

    #[test]
    fn pairing_is_understood() {
        let services = "List of discovered mdns services\nadb-S-x\t_adb-tls-connect._tcp\t192.168.1.8:40000\nadb-S-x\t_adb-tls-pairing._tcp\t192.168.1.8:37313\n";
        assert_eq!(parse_pairing_address(services, None).unwrap().to_string(), "192.168.1.8:37313");
        assert_eq!(parse_pairing_address("List of discovered mdns services\n", None), None);
        assert_eq!(parse_pairing_address(services, Some("beside-A")), None);
        let scanned = format!("{services}beside-A\t_adb-tls-pairing._tcp\t192.168.1.9:40001\n");
        assert_eq!(parse_pairing_address(&scanned, Some("beside-A")).unwrap().to_string(), "192.168.1.9:40001");
        assert!(is_connected("already connected to x") && !is_connected("failed to connect to x"));
        assert_eq!(parse_paired("Successfully paired to 192.168.1.8:37313 [guid=adb-S-x]\n").unwrap(), "adb-S-x");
        assert_eq!(parse_paired("Successfully paired"), None);
    }

    #[test]
    fn apps_are_parsed_and_sorted() {
        let listing = "[server] INFO: List of apps:\n * Settings      com.android.settings\n - Google Maps   com.google.maps\n";
        let names: Vec<_> = parse_apps(listing).into_iter().map(|app| (app.name, app.package)).collect();
        assert_eq!(names, [
            ("Google Maps".into(), "com.google.maps".into()),
            ("Settings".to_string(), "com.android.settings".to_string()),
        ]);
    }

    #[test]
    fn long_app_name_uses_the_next_line() {
        let apps = parse_apps(" - A very long application name indeed\n        com.long.name\n");
        assert_eq!(apps, [new_app("A very long application name indeed", "com.long.name")]);
    }

    #[test]
    fn only_tasks_of_the_app_are_found() {
        let listing = "RootTask id=11 bounds=[0,0] displayId=0\n configuration={}\n  taskId=11: com.chat/.Main visible=true\n\n\
            RootTask id=1 bounds=[0,0] displayId=0\n  taskId=2: com.launcher/.Home visible=false\n\n\
            RootTask id=12 displayId=40\n  taskId=12: com.chat.beta/.Main visible=true\n";
        assert_eq!(find_tasks(listing, "com.chat"), [11]);
        assert!(find_tasks(listing, "com.none").is_empty());
    }

    #[test]
    fn extra_home_screen_is_found() {
        let activities = "1 activities found:\n  Activity #0:\n    priority=0 isDefault=true\n    com.launcher/com.launcher.Second\n";
        assert_eq!(parse_component(activities).unwrap(), "com.launcher/com.launcher.Second");
        assert_eq!(parse_component("No activities found\n"), None);
    }

    #[test]
    fn wifi_address_is_extracted() {
        assert_eq!(parse_ipv4("30: wlan0    inet 192.168.1.8/24 brd 192.168.1.255").unwrap(), "192.168.1.8");
        assert_eq!(parse_ipv4(""), None);
    }
}
