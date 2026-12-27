//! The notifications that are on the phone right now, newest first. They are never written to disk.

use crate::toasts::{Line, Notification};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LISTED: usize = 100;
const MAX_DISMISSED: usize = 200;
/// Messages of one chat before its newest.
const MAX_EARLIER: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Message,
    Call,
    Email,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    Ringing,
    Active,
}

#[derive(Clone)]
pub struct Item {
    pub notification: Notification,
    read: bool,
    /// False after reconnecting, until the phone has said that it still has this one.
    confirmed: bool,
}

#[derive(Default)]
pub struct Inbox(Mutex<Listed>);

#[derive(Default)]
struct Listed {
    items: VecDeque<Item>,
    /// Key and time of what the user cleared here, so that reconnecting does not bring it back.
    dismissed: VecDeque<(String, u64)>,
}

impl Inbox {
    pub fn add(&self, notification: Notification) {
        self.insert(notification, false);
    }

    /// The phone lists everything it has after connecting, which is not news.
    pub fn start_listing(&self) {
        for item in &mut self.0.lock().unwrap().items {
            item.confirmed = false;
        }
    }

    pub fn list_current(&self, notification: Notification) {
        let mut listed = self.0.lock().unwrap();
        let known = listed.items.iter_mut().find(|item| item.notification.key == notification.key);
        match known {
            Some(item) if item.notification.text == notification.text && item.notification.call == notification.call => {
                item.confirmed = true;
                stack(&mut item.notification, notification.earlier);
            }
            _ => {
                drop(listed);
                self.insert(notification, true);
            }
        }
    }

    pub fn finish_listing(&self) {
        self.0.lock().unwrap().items.retain(|item| item.confirmed);
    }

    fn insert(&self, mut notification: Notification, read: bool) {
        let mut listed = self.0.lock().unwrap();
        if listed.dismissed.iter().any(|(key, time)| *key == notification.key && *time == notification.time) {
            return;
        }
        if let Some(known) = listed.items.iter().find(|item| item.notification.key == notification.key) {
            let known = &known.notification;
            if known.call.is_none() && notification.call.is_none() {
                let newest = Line { text: known.text.clone(), time: known.sent };
                stack(&mut notification, known.earlier.iter().cloned().chain([newest]));
            }
        }
        listed.items.retain(|item| item.notification.key != notification.key);
        let place = listed.items.iter().position(|item| item.notification.time <= notification.time).unwrap_or(listed.items.len());
        listed.items.insert(place, Item { notification, read, confirmed: true });
        listed.items.truncate(MAX_LISTED);
    }

    /// The notification is gone from the phone.
    pub fn remove(&self, key: &str) {
        self.0.lock().unwrap().items.retain(|item| item.notification.key != key);
    }

    /// Clears these here.
    pub fn dismiss(&self, keys: &[String]) {
        let mut listed = self.0.lock().unwrap();
        let (gone, kept) = std::mem::take(&mut listed.items).into_iter().partition(|item| keys.contains(&item.notification.key));
        listed.items = kept;
        let gone: VecDeque<Item> = gone;
        listed.dismissed.extend(gone.into_iter().map(|item| (item.notification.key, item.notification.time)));
        let extra = listed.dismissed.len().saturating_sub(MAX_DISMISSED);
        listed.dismissed.drain(..extra);
    }

    /// Calls that ring or go on right now.
    pub fn calls(&self) -> Vec<Notification> {
        let listed = self.0.lock().unwrap();
        listed.items.iter().map(|item| &item.notification).filter(|notification| notification.call.is_some()).cloned().collect()
    }

    pub fn call(&self, key: &str) -> Option<Call> {
        self.calls().into_iter().find(|call| call.key == key)?.call
    }

    /// Without the phone, nobody knows whether a call still goes on.
    pub fn forget_calls(&self) {
        self.0.lock().unwrap().items.retain(|item| item.notification.call.is_none());
    }

    pub fn clear(&self) {
        *self.0.lock().unwrap() = Listed::default();
    }

    pub fn mark_read(&self) {
        for item in &mut self.0.lock().unwrap().items {
            item.read = true;
        }
    }

    pub fn unread(&self) -> usize {
        self.0.lock().unwrap().items.iter().filter(|item| !item.read).count()
    }

    pub fn list(&self) -> Vec<Item> {
        self.0.lock().unwrap().items.iter().cloned().collect()
    }
}

/// Puts earlier messages of the same chat under its newest one.
fn stack(notification: &mut Notification, lines: impl IntoIterator<Item = Line>) {
    let newest = Line { text: notification.text.clone(), time: notification.sent };
    for line in lines {
        if !line.text.is_empty() && line != newest && !notification.earlier.contains(&line) {
            notification.earlier.push(line);
        }
    }
    notification.earlier.sort_by_key(|line| std::cmp::Reverse(line.time));
    notification.earlier.truncate(MAX_EARLIER);
}

/// Milliseconds since 1970, as Android counts.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

pub fn describe_age(time: u64, now: u64) -> String {
    let minutes = now.saturating_sub(time) / 60_000;
    match minutes {
        0 => "Now".into(),
        1..60 => format!("{minutes} min"),
        60..1440 => format!("{} h", minutes / 60),
        _ => format!("{} d", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(key: &str, text: &str, time: u64) -> Notification {
        let kind = Kind::Message;
        Notification { key: key.into(), package: "a.b".into(), app: "A".into(), title: "T".into(), text: text.into(), icon: None, kind, call: None, time, sent: time, earlier: Vec::new() }
    }

    fn keys(inbox: &Inbox) -> Vec<String> {
        inbox.list().into_iter().map(|item| item.notification.key).collect()
    }

    #[test]
    fn newest_is_first_and_updates_replace() {
        let inbox = Inbox::default();
        inbox.add(notification("a", "1", 1));
        inbox.add(notification("b", "1", 2));
        inbox.add(notification("a", "2", 3));
        assert_eq!(keys(&inbox), ["a", "b"]);
        assert_eq!(inbox.unread(), 2);
        inbox.mark_read();
        assert_eq!(inbox.unread(), 0);
    }

    #[test]
    fn reconnecting_keeps_what_the_phone_still_has() {
        let inbox = Inbox::default();
        inbox.add(notification("kept", "1", 1));
        inbox.add(notification("gone", "1", 2));
        inbox.start_listing();
        inbox.list_current(notification("kept", "1", 1));
        inbox.list_current(notification("missed", "1", 3));
        inbox.finish_listing();
        assert_eq!(keys(&inbox), ["missed", "kept"]);
        assert_eq!(inbox.unread(), 1);
    }

    #[test]
    fn cleared_ones_stay_away_until_they_change() {
        let inbox = Inbox::default();
        inbox.add(notification("a", "1", 1));
        inbox.dismiss(&["a".into()]);
        inbox.list_current(notification("a", "1", 1));
        assert!(inbox.list().is_empty());
        inbox.add(notification("a", "2", 2));
        assert_eq!(keys(&inbox), ["a"]);
    }

    fn stacked(inbox: &Inbox) -> Vec<String> {
        let newest = inbox.list().remove(0).notification;
        [newest.text].into_iter().chain(newest.earlier.into_iter().map(|line| line.text)).collect()
    }

    #[test]
    fn messages_of_a_chat_stack_with_the_newest_on_top() {
        let inbox = Inbox::default();
        for (text, time) in [("one", 1), ("two", 2), ("ok", 3), ("ok", 4)] {
            inbox.add(notification("chat", text, time));
        }
        assert_eq!(stacked(&inbox), ["ok", "ok", "two", "one"]);
        // The app posts the same message again.
        inbox.add(Notification { sent: 4, ..notification("chat", "ok", 9) });
        assert_eq!(stacked(&inbox), ["ok", "ok", "two", "one"]);
        inbox.remove("chat");
        inbox.add(notification("chat", "new", 10));
        assert_eq!(stacked(&inbox), ["new"]);
    }

    #[test]
    fn messages_that_came_while_away_are_stacked_once() {
        let inbox = Inbox::default();
        inbox.add(notification("chat", "one", 1));
        let earlier = vec![Line { text: "two".into(), time: 2 }, Line { text: "one".into(), time: 1 }];
        inbox.start_listing();
        inbox.list_current(Notification { earlier, ..notification("chat", "three", 3) });
        inbox.finish_listing();
        assert_eq!(stacked(&inbox), ["three", "two", "one"]);
    }

    #[test]
    fn a_call_is_followed_from_ringing_to_its_end() {
        let inbox = Inbox::default();
        inbox.add(notification("message", "1", 1));
        inbox.add(Notification { call: Some(Call::Ringing), ..notification("call", "1", 2) });
        assert_eq!(inbox.call("call"), Some(Call::Ringing));
        inbox.add(Notification { call: Some(Call::Active), ..notification("call", "1", 2) });
        assert_eq!((inbox.call("call"), inbox.calls().len()), (Some(Call::Active), 1));
        inbox.forget_calls();
        assert_eq!(keys(&inbox), ["message"]);
    }

    #[test]
    fn ages_are_short() {
        assert_eq!(describe_age(100_000, 0), "Now");
        assert_eq!(describe_age(0, 5 * 60_000), "5 min");
        assert_eq!(describe_age(0, 3 * 3_600_000), "3 h");
        assert_eq!(describe_age(0, 49 * 3_600_000), "2 d");
    }
}
