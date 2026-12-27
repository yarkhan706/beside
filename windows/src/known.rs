//! Which phone this PC belongs to, and which ones it was told to forget.

use crate::settings;
use std::path::PathBuf;

const PHONE: &str = "phone";
const NAME: &str = "name";
const MET: &str = "met";
const FORGOTTEN: &str = "forgotten";
const WIRELESS_SERVICE: &str = "._adb-tls-connect";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    phone: Option<String>,
    name: Option<String>,
    /// The Beside app on the phone has said that it knows this PC.
    met: bool,
    /// adb still remembers these, so Beside has to leave them alone until they are paired again.
    forgotten: Vec<String>,
}

impl Known {
    pub fn load() -> Self {
        let text = path().and_then(|path| std::fs::read_to_string(path).ok());
        text.map(|text| Self::parse(&text)).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = path().ok_or(std::io::ErrorKind::NotFound)?;
        std::fs::create_dir_all(path.parent().ok_or(std::io::ErrorKind::NotFound)?)?;
        std::fs::write(path, self.to_text())
    }

    pub fn has_phone(&self) -> bool {
        self.phone.is_some()
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn is_phone(&self, serial: &str) -> bool {
        self.phone.as_deref() == Some(phone_id(serial))
    }

    pub fn is_forgotten(&self, serial: &str) -> bool {
        self.forgotten.iter().any(|id| id == phone_id(serial))
    }

    /// Returns whether this is another phone than before.
    pub fn remember(&mut self, serial: &str, name: &str) -> bool {
        let is_other = !self.is_phone(serial);
        if is_other {
            self.met = false;
        }
        self.phone = Some(phone_id(serial).to_string());
        self.name = Some(name.to_string());
        is_other
    }

    pub fn meet(&mut self, serial: &str) {
        self.met |= self.is_phone(serial);
    }

    pub fn has_met(&self, serial: &str) -> bool {
        self.met && self.is_phone(serial)
    }

    /// Returns the phone that was forgotten.
    pub fn forget(&mut self) -> Option<String> {
        let phone = self.phone.take()?;
        self.name = None;
        self.met = false;
        if !self.forgotten.contains(&phone) {
            self.forgotten.push(phone.clone());
        }
        Some(phone)
    }

    /// Pairing again is how a forgotten phone comes back. Without knowing which it was, allow all.
    pub fn allow_again(&mut self, serial: Option<&str>) {
        match serial {
            Some(serial) => self.forgotten.retain(|id| id != phone_id(serial)),
            None => self.forgotten.clear(),
        }
    }

    fn parse(text: &str) -> Self {
        let mut known = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                PHONE => known.phone = Some(value.into()),
                NAME => known.name = Some(value.into()),
                MET => known.met = value == "true",
                FORGOTTEN => known.forgotten.push(value.into()),
                _ => {}
            }
        }
        known
    }

    fn to_text(&self) -> String {
        let mut text = format!("{MET}={}\n", self.met);
        let phone = self.phone.iter().map(|id| (PHONE, id));
        let name = self.name.iter().map(|name| (NAME, name));
        for (key, value) in phone.chain(name).chain(self.forgotten.iter().map(|id| (FORGOTTEN, id))) {
            text.push_str(&format!("{key}={value}\n"));
        }
        text
    }
}

/// The part of adb's name for a phone that stays the same over USB, Wi-Fi and another port.
pub fn phone_id(serial: &str) -> &str {
    let service = serial.split(WIRELESS_SERVICE).next().unwrap_or(serial);
    match service.strip_prefix("adb-").and_then(|rest| rest.rsplit_once('-')) {
        Some((id, _)) => id,
        None => service.rsplit_once(':').map_or(service, |(address, _)| address),
    }
}

fn path() -> Option<PathBuf> {
    Some(settings::folder()?.join("phone.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIRELESS: &str = "adb-SER1-aBcDeF._adb-tls-connect._tcp";

    #[test]
    fn a_phone_is_the_same_over_usb_and_wifi() {
        assert_eq!(phone_id(WIRELESS), "SER1");
        assert_eq!(phone_id("adb-SER1-aBcDeF (2)._adb-tls-connect._tcp"), "SER1");
        assert_eq!(phone_id("SER1"), "SER1");
        assert_eq!(phone_id("192.168.1.8:41234"), "192.168.1.8");
    }

    #[test]
    fn a_forgotten_phone_stays_away_until_it_is_paired_again() {
        let mut known = Known::default();
        assert!(known.remember(WIRELESS, "Pixel 7"));
        assert!(!known.remember("SER1", "Pixel 7"));
        known.meet(WIRELESS);
        assert!(known.has_met("SER1"));
        assert_eq!(known.forget().as_deref(), Some("SER1"));
        assert!(!known.has_phone() && known.name().is_none() && !known.has_met(WIRELESS));
        assert!(known.is_forgotten(WIRELESS) && known.is_forgotten("SER1") && !known.is_forgotten("SER2"));
        assert_eq!(known.forget(), None);
        known.allow_again(Some("adb-SER1-other"));
        assert!(!known.is_forgotten(WIRELESS));
    }

    #[test]
    fn another_phone_has_not_met_this_pc() {
        let mut known = Known::default();
        known.remember("SER1", "A");
        known.meet("SER1");
        known.remember("SER2", "B");
        assert!(!known.has_met("SER2"));
    }

    #[test]
    fn it_survives_saving() {
        let mut known = Known::default();
        assert_eq!(Known::parse(&known.to_text()), known);
        known.remember("SER1", "A");
        known.forget();
        known.remember("SER2", "B = C");
        known.meet("SER2");
        assert_eq!(Known::parse(&known.to_text()), known);
    }
}
