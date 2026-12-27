//! App lock: hides the phone until Windows Hello confirms who is there.

use eframe::egui;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{factory, HSTRING};
use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows_future::IAsyncOperation;

const LOCK_AFTER: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Unlock,
    TurnOn,
    TurnOff,
}

pub struct AppLock {
    window: isize,
    locked: bool,
    last_used: Instant,
    question: Option<(Purpose, Receiver<bool>)>,
}

impl AppLock {
    pub fn new(window: isize, locked: bool) -> Self {
        Self { window, locked, last_used: Instant::now(), question: None }
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn is_asking(&self) -> bool {
        self.question.is_some()
    }

    pub fn lock(&mut self) {
        self.locked = true;
    }

    /// For a new user, who may not be able to answer Windows Hello for the old one.
    pub fn start_over(&mut self) {
        self.locked = false;
        self.question = None;
    }

    /// Returns true when Beside had been left alone long enough to lock. The check comes before
    /// counting the current use, because a covered window only finds out once it is used again.
    pub fn is_overdue(&mut self, used_now: bool) -> bool {
        let overdue = !self.locked && self.last_used.elapsed() >= LOCK_AFTER;
        if used_now {
            self.last_used = Instant::now();
        }
        overdue
    }

    pub fn ask(&mut self, purpose: Purpose, context: &egui::Context) {
        if self.is_asking() {
            return;
        }
        let (answer, question) = channel();
        let window = self.window;
        let context = context.clone();
        thread::spawn(move || {
            let confirmed = verify(window).unwrap_or_else(|error| {
                eprintln!("Windows Hello: {error}");
                false
            });
            let _ = answer.send(confirmed);
            context.request_repaint();
        });
        self.question = Some((purpose, question));
    }

    /// Returns what was asked and whether Windows Hello confirmed it, once there is an answer.
    pub fn answer(&mut self) -> Option<(Purpose, bool)> {
        let (purpose, question) = self.question.as_ref()?;
        let confirmed = match question.try_recv() {
            Ok(confirmed) => confirmed,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => false,
        };
        let purpose = *purpose;
        self.question = None;
        if purpose == Purpose::Unlock && confirmed {
            self.locked = false;
            self.last_used = Instant::now();
        }
        Some((purpose, confirmed))
    }
}

fn verify(window: isize) -> windows::core::Result<bool> {
    unsafe {
        let _already_initialised = CoInitializeEx(None, COINIT_MULTITHREADED);
        let verifier = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let reason = HSTRING::from("Beside needs to know it's you");
        let request: IAsyncOperation<UserConsentVerificationResult> =
            verifier.RequestVerificationForWindowAsync(HWND(window as *mut _), &reason)?;
        Ok(request.get()? == UserConsentVerificationResult::Verified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coming_back_too_late_still_locks() {
        let mut lock = AppLock::new(0, false);
        lock.last_used = Instant::now().checked_sub(LOCK_AFTER).unwrap();
        assert!(lock.is_overdue(true));
        assert!(!lock.is_overdue(true));
    }
}
