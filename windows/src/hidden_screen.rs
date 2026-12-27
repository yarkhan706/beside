//! Notices apps that Android refuses to show anywhere but on the phone itself, such as Authenticator.
//! Their picture arrives completely black, which would look like a fault.

use crate::session::Phone;
use eframe::egui::{Color32, ColorImage};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const DARKEST: u8 = 6;
/// Looking at some of the pixels is enough. The step is not a divisor of common widths.
const PIXEL_STEP: usize = 97;
/// An app may be black for a moment while it starts, so look again a few times.
const CHECKS: [Duration; 4] = [Duration::from_millis(500), Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)];

#[derive(Default)]
pub struct HiddenScreen {
    black: AtomicBool,
    hidden: AtomicBool,
    /// Goes up when the screen turns black or stops being it, which ends older checks.
    spell: AtomicU32,
}

impl HiddenScreen {
    pub fn is_hidden(&self) -> bool {
        self.hidden.load(Ordering::Relaxed)
    }

    pub fn reset(&self) {
        self.black.store(false, Ordering::Relaxed);
        self.hidden.store(false, Ordering::Relaxed);
        self.spell.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn look_at(phone: &Arc<Phone>, picture: &ColorImage) {
    let black = is_black(picture);
    if phone.hidden_screen.black.load(Ordering::Relaxed) == black {
        return;
    }
    phone.hidden_screen.reset();
    if black {
        phone.hidden_screen.black.store(true, Ordering::Relaxed);
        check(phone);
    }
}

/// Another app was opened. No new picture comes if both are black.
pub fn app_opened(phone: &Arc<Phone>) {
    if phone.hidden_screen.black.load(Ordering::Relaxed) {
        phone.hidden_screen.hidden.store(false, Ordering::Relaxed);
        check(phone);
    }
}

fn check(phone: &Arc<Phone>) {
    let spell = phone.hidden_screen.spell.fetch_add(1, Ordering::Relaxed) + 1;
    let phone = phone.clone();
    thread::spawn(move || {
        for wait in CHECKS {
            thread::sleep(wait);
            let hides = phone.windows_on_display().is_some_and(|(display, windows)| hides_window(&windows, &display));
            if phone.hidden_screen.spell.load(Ordering::Relaxed) != spell {
                return;
            }
            if hides {
                phone.hidden_screen.hidden.store(true, Ordering::Relaxed);
                phone.repaint();
                return;
            }
        }
    });
}

fn is_black(picture: &ColorImage) -> bool {
    let dark = |pixel: &Color32| pixel.r().max(pixel.g()).max(pixel.b()) <= DARKEST;
    picture.pixels.iter().step_by(PIXEL_STEP).all(dark)
}

/// Whether Android's list of windows has a protected one on this display.
fn hides_window(windows: &str, display: &str) -> bool {
    let place = format!("mDisplayId={display}");
    windows.split("Window #").skip(1).any(|window| {
        let is_here = window.split_whitespace().any(|word| word == place);
        let is_protected = window
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix("fl="))
            .any(|flags| flags.split_whitespace().any(|flag| flag == "SECURE"));
        is_here && is_protected && !window.contains("mHasSurface=false")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: &str = "WINDOW MANAGER WINDOWS (dumpsys window windows)
  Window #0 Window{1a u0 com.auth/com.auth.Main}:
    mDisplayId=17 rootTaskId=5 mSession=Session{2b}
    mAttrs={(0,0)(fillxfill) sim={adjust=resize} ty=BASE_APPLICATION
      fl=LAYOUT_IN_SCREEN SECURE HARDWARE_ACCELERATED
      pfl=NO_MOVE_ANIMATION}
    mHasSurface=true isReadyForDisplay()=true
  Window #1 Window{3c u0 com.chat/com.chat.Main}:
    mDisplayId=1 rootTaskId=6
      fl=LAYOUT_IN_SCREEN HARDWARE_ACCELERATED
      pfl=SECURE_LOOKING
  Window #2 Window{4d u0 com.bank/com.bank.Main}:
    mDisplayId=2
      fl=SECURE
    mHasSurface=false
";

    #[test]
    fn protected_apps_are_found_on_their_own_display() {
        assert!(hides_window(WINDOWS, "17"));
        assert!(!hides_window(WINDOWS, "1"));
        assert!(!hides_window(WINDOWS, "2"));
        assert!(!hides_window("", "17"));
    }

    #[test]
    fn one_light_area_means_it_is_not_black() {
        let mut picture = ColorImage::new([720, 100], Color32::from_gray(2));
        assert!(is_black(&picture));
        picture.pixels[30_000..31_000].fill(Color32::WHITE);
        assert!(!is_black(&picture));
    }
}
