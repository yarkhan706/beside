//! Shows the phone's notifications as Windows notifications.

use crate::companion::save_icon;
use crate::inbox::{Call, Kind};
use crate::session::Phone;
use crate::{icon, settings};
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use windows::core::{h, w, Array, IInspectable, Interface, HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};

const APP_ID: PCWSTR = w!("Beside.App");
const APP_KEY: PCWSTR = w!(r"Software\Classes\AppUserModelId\Beside.App");
/// Clicks are only reported while Beside still holds the notification.
const MAX_CLICKABLE: usize = 50;

/// An earlier message of the same chat.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub time: u64,
}

#[derive(Clone)]
pub struct Notification {
    pub key: String,
    pub package: String,
    pub app: String,
    pub title: String,
    pub text: String,
    /// A PNG in Base64.
    pub icon: Option<String>,
    pub kind: Kind,
    /// Only for a call that rings or goes on.
    pub call: Option<Call>,
    /// When it was posted, in milliseconds since 1970.
    pub time: u64,
    /// When the message in it was sent, which stays the same if the app posts it again.
    pub sent: u64,
    /// Newest first.
    pub earlier: Vec<Line>,
}

pub struct Toasts {
    /// With the keys of their notifications.
    clickable: VecDeque<(String, ToastNotification)>,
    /// Windows keeps ringing until these are taken away.
    ringing: Vec<String>,
    shown: u64,
}

const ANSWER: &str = "answer";
const DECLINE: &str = "decline";

impl Toasts {
    pub fn new() -> Self {
        if let Err(error) = register() {
            eprintln!("notifications: {error:#}");
        }
        Self { clickable: VecDeque::new(), ringing: Vec::new(), shown: 0 }
    }

    pub fn show(&mut self, phone: &Arc<Phone>, notification: Notification) {
        if notification.call.is_some() {
            // A call that was answered keeps its key, but must stop ringing.
            self.remove(&notification.key);
        }
        if !phone.wants_notifications() || notification.call == Some(Call::Active) {
            return;
        }
        match self.try_show(phone, notification) {
            Ok(()) => phone.log(format_args!("notification shown")),
            Err(error) => eprintln!("notification: {error:#}"),
        }
    }

    fn try_show(&mut self, phone: &Arc<Phone>, notification: Notification) -> Result<()> {
        let icon = notification.icon.as_deref().and_then(|icon| save_icon(&notification.package, &decode(icon).ok()?).ok());
        let (title, text) = if phone.hides_notification_text() {
            (notification.app.as_str(), "New notification")
        } else {
            (notification.title.as_str(), notification.text.as_str())
        };
        let toast = build(title, text, &notification.app, icon.as_deref(), notification.call.is_some())?;
        // Windows would replace one with the same tag. The group is what they have in common.
        self.shown += 1;
        toast.SetTag(&HSTRING::from(self.shown.to_string()))?;
        toast.SetGroup(&group(&notification.key))?;
        let phone = phone.clone();
        let key = notification.key.clone();
        if notification.call.is_some() {
            self.ringing.push(key.clone());
        }
        toast.Activated(&TypedEventHandler::new(move |_, pressed: windows::core::Ref<IInspectable>| {
            match pressed_button(pressed.as_ref()).as_str() {
                ANSWER => phone.answer_call(&notification),
                DECLINE => phone.end_call(&notification),
                _ => phone.open_from_notification(&notification.package),
            }
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(h!("Beside.App"))?.Show(&toast)?;
        self.clickable.push_back((key, toast));
        if self.clickable.len() > MAX_CLICKABLE {
            self.clickable.pop_front();
        }
        Ok(())
    }

    /// The phone is out of reach, so nobody can answer any more.
    pub fn stop_ringing(&mut self) {
        for key in std::mem::take(&mut self.ringing) {
            self.remove(&key);
        }
    }

    /// Clears a notification that was dismissed on the phone.
    pub fn remove(&mut self, key: &str) {
        self.ringing.retain(|ringing| ringing != key);
        // One that is still on the screen has to be hidden. The history has only those that left it.
        if let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(h!("Beside.App")) {
            for (_, toast) in self.clickable.iter().filter(|(shown, _)| shown == key) {
                let _ = notifier.Hide(toast);
            }
        }
        self.clickable.retain(|(shown, _)| shown != key);
        // Fails when the user already cleared it here, which is fine.
        let _ = ToastNotificationManager::History().and_then(|history| history.RemoveGroupWithId(&group(key), h!("Beside.App")));
    }
}

fn pressed_button(pressed: Option<&IInspectable>) -> String {
    let details = pressed.and_then(|pressed| pressed.cast::<ToastActivatedEventArgs>().ok());
    details.and_then(|details| details.Arguments().ok()).unwrap_or_default().to_string()
}

/// Clears everything Beside showed.
pub fn clear_all() {
    // Fails when there is nothing to clear.
    let _ = ToastNotificationManager::History().and_then(|history| history.ClearWithId(h!("Beside.App")));
}

/// Tells the user something about Beside itself.
pub fn announce(title: &str, text: &str) {
    let shown = build(title, text, "", None, false)
        .and_then(|toast| Ok(ToastNotificationManager::CreateToastNotifierWithId(h!("Beside.App"))?.Show(&toast)?));
    if let Err(error) = shown {
        eprintln!("notification: {error:#}");
    }
}

/// Windows shows notifications only from apps it knows by name.
fn register() -> Result<()> {
    set_value(w!("DisplayName"), "Beside")?;
    if let Some(path) = settings::folder().map(|folder| folder.join("beside.png")) {
        std::fs::create_dir_all(path.parent().context("no folder")?)?;
        image::save_buffer(&path, &icon::pixels(icon::SIZE), icon::SIZE, icon::SIZE, image::ColorType::Rgba8)?;
        set_value(w!("IconUri"), &path.to_string_lossy())?;
    }
    unsafe { SetCurrentProcessExplicitAppUserModelID(APP_ID)? };
    Ok(())
}

fn set_value(name: PCWSTR, value: &str) -> Result<()> {
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let bytes = (value.len() * size_of::<u16>()) as u32;
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, APP_KEY, name, REG_SZ.0, Some(value.as_ptr().cast()), bytes).ok()? };
    Ok(())
}

fn build(title: &str, text: &str, app: &str, icon: Option<&Path>, rings: bool) -> Result<ToastNotification> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(describe(title, text, app, icon, rings)))?;
    Ok(ToastNotification::CreateToastNotification(&xml)?)
}

/// One that rings stays until it is answered.
fn describe(title: &str, text: &str, app: &str, icon: Option<&Path>, rings: bool) -> String {
    let image = icon.map(|path| {
        let address = path.to_string_lossy().replace('\\', "/");
        format!(r#"<image placement="appLogoOverride" src="file:///{}"/>"#, escape(&address))
    });
    let button = |label: &str, name: &str| format!(r#"<action content="{label}" arguments="{name}" activationType="foreground"/>"#);
    let (scenario, actions) = if rings {
        (r#" scenario="incomingCall""#, format!("<actions>{}{}</actions>", button("Answer", ANSWER), button("Decline", DECLINE)))
    } else {
        ("", String::new())
    };
    format!(
        r#"<toast{scenario}><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text><text placement="attribution">{}</text>{}</binding></visual>{actions}</toast>"#,
        escape(title),
        escape(text),
        escape(app),
        image.unwrap_or_default()
    )
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\n' => escaped.push(c),
            // XML has no way to hold these.
            _ if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            _ => escaped.push(c),
        }
    }
    escaped
}

fn decode(base64: &str) -> Result<Vec<u8>> {
    let mut bytes = Array::<u8>::new();
    CryptographicBuffer::CopyToByteArray(&CryptographicBuffer::DecodeFromBase64String(&HSTRING::from(base64))?, &mut bytes)?;
    Ok(bytes.to_vec())
}

/// Android's keys are longer than Windows allows.
fn group(key: &str) -> HSTRING {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    HSTRING::from(format!("{:016x}", hasher.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_text_cannot_change_the_notification() {
        let xml = describe("</text><b>", "a & \"b\"\u{1}\nc", "App", Some(Path::new("C:\\x y\\i.png")), true);
        assert!(xml.contains("incomingCall") && xml.contains(r#"arguments="answer""#));
        assert!(!describe("", "", "", None, false).contains("action"));
        let document = XmlDocument::new().unwrap();
        document.LoadXml(&HSTRING::from(&xml)).unwrap();
        assert!(xml.contains("&lt;/text&gt;&lt;b&gt;"));
        assert!(xml.contains("a &amp; &quot;b&quot;\nc"));
        assert!(xml.contains("file:///C:/x y/i.png"));
    }
}
