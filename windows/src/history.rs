//! Every notification that arrived, also after it was replaced or cleared. Messages are private, so the
//! file can only be read by this Windows user.

use crate::inbox::{now, Call, Kind};
use crate::settings;
use crate::toasts::Notification;
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use windows::core::{HSTRING, PCWSTR};
use windows::Data::Json::{JsonArray, JsonObject, JsonValue};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

const MAX_KEPT: usize = 500;
const KEPT_FOR_MILLIS: u64 = 30 * 24 * 3_600_000;
const KINDS: [(&str, Kind); 4] = [("message", Kind::Message), ("call", Kind::Call), ("email", Kind::Email), ("other", Kind::Other)];

#[derive(Clone)]
pub struct Past {
    pub id: u64,
    pub notification: Notification,
}

/// Newest first.
#[derive(Default)]
pub struct History {
    state: Mutex<State>,
    file: Option<PathBuf>,
}

#[derive(Default)]
struct State {
    items: VecDeque<Past>,
    last_id: u64,
}

impl History {
    pub fn load() -> Self {
        let file = settings::folder().map(|folder| folder.join("history.bin"));
        let history = Self { state: Mutex::default(), file };
        if let Some(sealed) = history.file.as_ref().and_then(|file| std::fs::read(file).ok()) {
            match unseal(&sealed).and_then(|text| parse(&String::from_utf8(text)?)) {
                Ok(notifications) => history.state.lock().unwrap().fill(notifications),
                Err(error) => eprintln!("starting a new history: {error:#}"),
            }
        }
        history
    }

    /// Keeps something new.
    pub fn add(&self, notification: &Notification) {
        self.keep(notification, |known| known.time == notification.sent);
    }

    /// Keeps what the phone lists after connecting, unless it is what was known already.
    pub fn add_current(&self, notification: &Notification) {
        self.keep_missed(notification);
        self.keep(notification, |_| true);
    }

    /// Messages of a known chat that came while this PC was away.
    fn keep_missed(&self, notification: &Notification) {
        let latest = self.list().into_iter().map(|past| past.notification).find(|known| known.key == notification.key);
        let Some(latest) = latest else { return };
        for line in notification.earlier.iter().rev().filter(|line| line.time > latest.time) {
            self.keep(&Notification { text: line.text.clone(), sent: line.time, ..notification.clone() }, |known| known.time == line.time);
        }
    }

    fn keep(&self, notification: &Notification, is_same: impl Fn(&Notification) -> bool) {
        // The same call was already kept when it rang.
        if notification.call == Some(Call::Active) {
            return;
        }
        let mut state = self.state.lock().unwrap();
        let latest = state.items.iter().map(|past| &past.notification).find(|known| known.key == notification.key);
        if latest.is_some_and(|known| (&known.title, &known.text) == (&notification.title, &notification.text) && is_same(known)) {
            return;
        }
        // The picture is on disk already, and a call in the history no longer rings.
        let time = notification.sent;
        state.insert(Notification { icon: None, call: None, time, earlier: Vec::new(), ..notification.clone() });
        let oldest = now().saturating_sub(KEPT_FOR_MILLIS);
        state.items.retain(|past| past.notification.time >= oldest);
        state.items.truncate(MAX_KEPT);
        self.save(&state);
    }

    pub fn list(&self) -> Vec<Past> {
        self.state.lock().unwrap().items.iter().cloned().collect()
    }

    pub fn remove(&self, ids: &[u64]) {
        let mut state = self.state.lock().unwrap();
        state.items.retain(|past| !ids.contains(&past.id));
        self.save(&state);
    }

    pub fn clear(&self) {
        let mut state = self.state.lock().unwrap();
        state.items.clear();
        self.save(&state);
    }

    fn save(&self, state: &State) {
        let Some(file) = &self.file else { return };
        let saved = if state.items.is_empty() {
            if file.exists() { std::fs::remove_file(file).map_err(Into::into) } else { Ok(()) }
        } else {
            describe(&state.items).and_then(|text| seal(text.as_bytes())).and_then(|sealed| {
                std::fs::create_dir_all(file.parent().context("no folder")?)?;
                // An interrupted save must not cost the whole history.
                let partial = file.with_extension("part");
                std::fs::write(&partial, sealed)?;
                Ok(std::fs::rename(&partial, file)?)
            })
        };
        if let Err(error) = saved {
            eprintln!("history: {error:#}");
        }
    }
}

impl State {
    fn insert(&mut self, notification: Notification) {
        self.last_id += 1;
        let place = self.items.iter().position(|past| past.notification.time <= notification.time).unwrap_or(self.items.len());
        self.items.insert(place, Past { id: self.last_id, notification });
    }

    /// Takes them newest first, as they are saved.
    fn fill(&mut self, notifications: Vec<Notification>) {
        notifications.into_iter().rev().for_each(|notification| self.insert(notification));
    }
}

fn describe(items: &VecDeque<Past>) -> Result<String> {
    let list = JsonArray::new()?;
    for Past { notification, .. } in items {
        let json = JsonObject::new()?;
        let kind = KINDS.iter().find(|(_, kind)| *kind == notification.kind).map_or("other", |(name, _)| name);
        let texts = [
            ("key", notification.key.as_str()),
            ("package", &notification.package),
            ("app", &notification.app),
            ("title", &notification.title),
            ("text", &notification.text),
            ("kind", kind),
        ];
        for (name, text) in texts {
            json.SetNamedValue(&HSTRING::from(name), &JsonValue::CreateStringValue(&HSTRING::from(text))?)?;
        }
        json.SetNamedValue(&HSTRING::from("time"), &JsonValue::CreateNumberValue(notification.time as f64)?)?;
        list.Append(&json)?;
    }
    Ok(list.Stringify()?.to_string())
}

fn parse(text: &str) -> Result<Vec<Notification>> {
    let list = JsonArray::Parse(&HSTRING::from(text))?;
    let mut notifications = Vec::new();
    for index in 0..list.Size()? {
        let json = list.GetObjectAt(index)?;
        let text = |name: &str| json.GetNamedString(&HSTRING::from(name)).map(|value| value.to_string());
        let kind = text("kind")?;
        let time = json.GetNamedNumber(&HSTRING::from("time"))? as u64;
        notifications.push(Notification {
            key: text("key")?,
            package: text("package")?,
            app: text("app")?,
            title: text("title")?,
            text: text("text")?,
            icon: None,
            kind: KINDS.iter().find(|(name, _)| *name == kind).map_or(Kind::Other, |(_, kind)| *kind),
            call: None,
            time,
            sent: time,
            earlier: Vec::new(),
        });
    }
    Ok(notifications)
}

/// Encrypts with a key that Windows keeps for the signed-in user.
fn seal(plain: &[u8]) -> Result<Vec<u8>> {
    let input = blob(plain)?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        Ok(take(output))
    }
}

fn unseal(sealed: &[u8]) -> Result<Vec<u8>> {
    let input = blob(sealed)?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        Ok(take(output))
    }
}

/// Windows only reads from it, although its type says otherwise.
fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB { cbData: bytes.len().try_into()?, pbData: bytes.as_ptr().cast_mut() })
}

/// Copies what Windows gave, and gives its memory back.
unsafe fn take(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(output.pbData.cast())));
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str, ago: u64) -> Notification {
        Notification {
            key: "chat".into(),
            package: "a.b".into(),
            app: "A".into(),
            title: "T".into(),
            text: text.into(),
            icon: None,
            kind: Kind::Message,
            call: None,
            time: now() - ago,
            sent: now() - ago,
            earlier: Vec::new(),
        }
    }

    fn texts(history: &History) -> Vec<String> {
        history.list().into_iter().map(|past| past.notification.text).collect()
    }

    #[test]
    fn a_new_message_does_not_replace_the_one_before() {
        let history = History::default();
        history.add(&message("first", 3000));
        history.add(&message("second", 2000));
        history.add_current(&message("second", 1000));
        assert_eq!(texts(&history), ["second", "first"]);
        history.add(&message("second", 500));
        assert_eq!(texts(&history), ["second", "second", "first"]);
        let newest = history.list()[0].id;
        history.remove(&[newest]);
        assert_eq!(texts(&history), ["second", "first"]);
    }

    #[test]
    fn messages_that_came_while_away_are_kept_too() {
        let history = History::default();
        history.add(&message("one", 5000));
        let line = |text: &str, ago| crate::toasts::Line { text: text.into(), time: now() - ago };
        history.add_current(&Notification { earlier: vec![line("two", 3000), line("before", 9000)], ..message("three", 1000) });
        assert_eq!(texts(&history), ["three", "two", "one"]);
    }

    #[test]
    fn a_call_is_kept_once_and_old_ones_go() {
        let history = History::default();
        history.add(&message("old", KEPT_FOR_MILLIS + 1000));
        history.add(&Notification { call: Some(Call::Ringing), ..message("call", 2000) });
        history.add(&Notification { call: Some(Call::Active), ..message("in a call", 1000) });
        assert_eq!(texts(&history), ["call"]);
        assert!(history.list()[0].notification.call.is_none());
    }

    #[test]
    fn it_survives_saving_and_cannot_be_read_from_the_file() {
        let file = std::env::temp_dir().join(format!("beside-history-{}.bin", std::process::id()));
        let history = History { state: Mutex::default(), file: Some(file.clone()) };
        history.add(&message("private \"words\"\n", 2000));
        history.add(&message("newer", 1000));
        let sealed = std::fs::read(&file).unwrap();
        assert!(!sealed.windows(7).any(|part| part == b"private"));
        let mut loaded = State::default();
        loaded.fill(parse(&String::from_utf8(unseal(&sealed).unwrap()).unwrap()).unwrap());
        let texts: Vec<_> = loaded.items.iter().map(|past| (past.notification.text.as_str(), past.notification.kind)).collect();
        assert_eq!(texts, [("newer", Kind::Message), ("private \"words\"\n", Kind::Message)]);
        history.clear();
        assert!(!file.exists());
    }
}
