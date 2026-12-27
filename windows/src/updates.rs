//! Looks once a day whether a newer Beside is out. It only tells; the user downloads it from Beside's page.

use anyhow::{Context as _, Result};
use eframe::egui;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{h, w, HSTRING, PCWSTR};
use windows::Data::Json::JsonObject;
use windows::Foundation::Uri;
use windows::Web::Http::HttpClient;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const NEWEST: &HSTRING = h!("https://api.github.com/repos/yarkhan706/beside/releases/latest");
/// Fixed, so that an answer from the internet never decides what is opened.
const DOWNLOADS: PCWSTR = w!("https://yarkhan706.github.io/beside/#download");
const BETWEEN_CHECKS: Duration = Duration::from_secs(24 * 60 * 60);
const AFTER_FAILURE: Duration = Duration::from_secs(60 * 60);
/// Connecting to the phone comes first.
const AFTER_START: Duration = Duration::from_secs(20);
/// How soon turning the setting on has an effect.
const NAP: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Version([u32; 3]);

impl Version {
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self([0; 3]))
    }

    /// Reads "0.6.3" or "v0.6.3", and nothing else.
    fn parse(text: &str) -> Option<Self> {
        let numbers = text.strip_prefix('v').unwrap_or(text).split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u32>>>()?;
        Some(Self(numbers.try_into().ok()?))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(formatter, "{major}.{minor}.{patch}")
    }
}

#[derive(Default)]
struct State {
    is_on: bool,
    newest: Option<Version>,
    /// The user wants to hear about this one later. Forgotten when Beside ends.
    postponed: Option<Version>,
}

impl State {
    fn to_tell(&self, current: Version) -> Option<Version> {
        self.newest.filter(|newest| self.is_on && *newest > current && self.postponed != Some(*newest))
    }
}

#[derive(Default, Clone)]
pub struct Updates(Arc<Mutex<State>>);

impl Updates {
    pub fn start(&self, is_on: bool, context: egui::Context) {
        self.turn(is_on);
        let updates = self.clone();
        std::thread::spawn(move || updates.keep_checking(&context));
    }

    pub fn turn(&self, is_on: bool) {
        self.0.lock().unwrap().is_on = is_on;
    }

    pub fn to_tell(&self) -> Option<Version> {
        self.0.lock().unwrap().to_tell(Version::current())
    }

    pub fn postpone(&self, version: Version) {
        self.0.lock().unwrap().postponed = Some(version);
    }

    fn keep_checking(&self, context: &egui::Context) {
        let mut next = Instant::now() + AFTER_START;
        loop {
            std::thread::sleep(NAP);
            if Instant::now() < next || !self.0.lock().unwrap().is_on {
                continue;
            }
            let answer = ask_newest();
            next = Instant::now() + if answer.is_ok() { BETWEEN_CHECKS } else { AFTER_FAILURE };
            match answer {
                Ok(version) => {
                    self.0.lock().unwrap().newest = Some(version);
                    context.request_repaint();
                }
                // Being offline is normal, and nothing the user has to know.
                Err(error) => eprintln!("updates: {error:#}"),
            }
        }
    }
}

fn ask_newest() -> Result<Version> {
    let client = HttpClient::new()?;
    // GitHub refuses requests without a name.
    client.DefaultRequestHeaders()?.UserAgent()?.ParseAdd(h!("Beside"))?;
    let answer = client.GetStringAsync(&Uri::CreateUri(NEWEST)?)?.get()?;
    version_in(&answer.to_string())
}

fn version_in(answer: &str) -> Result<Version> {
    let name = JsonObject::Parse(&HSTRING::from(answer))?.GetNamedString(h!("tag_name"))?.to_string();
    Version::parse(&name).context("the newest release has no usable version")
}

pub fn open_downloads() {
    unsafe { ShellExecuteW(None, w!("open"), DOWNLOADS, None, None, SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("v0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.10.12"));
        assert_eq!(version("v0.6.3").to_string(), "0.6.3");
    }

    #[test]
    fn anything_else_is_not_a_version() {
        for text in ["", "v", "0.6", "0.6.3.1", "0.6.x", "0.7.0-beta", "https://example.com"] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
    }

    #[test]
    fn this_version_can_be_read() {
        assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn only_a_newer_version_is_told_until_postponed() {
        let version = |text| Version::parse(text);
        let current = version("0.6.3").unwrap();
        let mut state = State { is_on: true, ..Default::default() };
        assert_eq!(state.to_tell(current), None);
        for old in ["0.6.2", "0.6.3"] {
            state.newest = version(old);
            assert_eq!(state.to_tell(current), None);
        }
        state.newest = version("0.6.4");
        assert_eq!(state.to_tell(current), version("0.6.4"));
        state.postponed = state.newest;
        assert_eq!(state.to_tell(current), None);
        state.newest = version("0.7.0");
        assert_eq!(state.to_tell(current), version("0.7.0"));
        state.is_on = false;
        assert_eq!(state.to_tell(current), None);
    }

    #[test]
    fn the_version_is_found_in_the_answer() {
        assert_eq!(version_in(r#"{"id":1,"tag_name":"v0.7.0","assets":[]}"#).unwrap().to_string(), "0.7.0");
        assert!(version_in(r#"{"message":"Not Found"}"#).is_err());
        assert!(version_in("<html>").is_err());
    }

    /// Run by hand with --ignored: needs the internet.
    #[test]
    #[ignore]
    fn github_answers() {
        println!("newest: {}", ask_newest().unwrap());
    }
}
