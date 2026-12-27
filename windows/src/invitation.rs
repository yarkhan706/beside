//! A QR code for Android's own scanner in Wireless debugging. The phone that scanned it then looks for
//! this PC under the name in the code, and both prove that they know its password.

use crate::qr;
use crate::session::{Pairing, Phone};
use anyhow::{Context, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::Array;
use windows::Security::Cryptography::CryptographicBuffer;

const LOOK_INTERVAL: Duration = Duration::from_secs(1);
/// Nobody can scan a code that is not on the screen.
const SHOWN_WITHIN: Duration = Duration::from_secs(5);
/// Without letters and digits that look alike. As 32 divides 256, each is equally likely.
const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const NAME_LENGTH: u32 = 8;
const PASSWORD_LENGTH: u32 = 12;

pub struct Invitation {
    name: String,
    password: String,
    pub code: qr::Modules,
    shown: Mutex<Instant>,
    used: AtomicBool,
}

impl Invitation {
    /// Also starts looking for a phone that scanned it, until the page lets go of it.
    pub fn create(phone: &Arc<Phone>) -> Result<Arc<Self>> {
        let (name, password) = (format!("beside-{}", random_text(NAME_LENGTH)?), random_text(PASSWORD_LENGTH)?);
        let code = qr::encode(&describe(&name, &password)).context("the invitation is too long")?;
        let invitation = Arc::new(Self { name, password, code, shown: Mutex::new(Instant::now()), used: AtomicBool::new(false) });
        let (phone, waiting) = (phone.clone(), Arc::downgrade(&invitation));
        thread::spawn(move || {
            while !phone.is_stopping() {
                thread::sleep(LOOK_INTERVAL);
                let Some(invitation) = waiting.upgrade() else { return };
                if invitation.is_shown() && phone.pairing() != Pairing::Working && phone.accept(&invitation.name, &invitation.password) {
                    invitation.used.store(true, Ordering::Relaxed);
                    phone.repaint();
                    return;
                }
            }
        });
        Ok(invitation)
    }

    pub fn show(&self) {
        *self.shown.lock().unwrap() = Instant::now();
    }

    fn is_shown(&self) -> bool {
        self.shown.lock().unwrap().elapsed() < SHOWN_WITHIN
    }

    /// Each code is for one try.
    pub fn is_used(&self) -> bool {
        self.used.load(Ordering::Relaxed)
    }
}

fn describe(name: &str, password: &str) -> String {
    format!("WIFI:T:ADB;S:{name};P:{password};;")
}

fn random_text(length: u32) -> Result<String> {
    let mut bytes = Array::<u8>::new();
    CryptographicBuffer::CopyToByteArray(&CryptographicBuffer::GenerateRandom(length)?, &mut bytes)?;
    Ok(bytes.iter().map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()])).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_invitation_is_different_and_fits() {
        let password = random_text(PASSWORD_LENGTH).unwrap();
        assert_eq!(password.len(), PASSWORD_LENGTH as usize);
        assert_ne!(password, random_text(PASSWORD_LENGTH).unwrap());
        assert!(qr::encode(&describe(&format!("beside-{}", random_text(NAME_LENGTH).unwrap()), &password)).is_some());
    }
}
