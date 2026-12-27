//! What is on the PC's clipboard, and whether it may leave this PC.

use anyhow::{Context, Result};
use arboard::{Clipboard, Error};
use image::{ImageFormat, RgbaImage};
use std::io::Cursor;
use std::thread::sleep;
use std::time::Duration;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

/// Password managers add one of these to what they copy, whatever it holds.
const PRIVATE_MARKS: [PCWSTR; 2] = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")];
/// Or one of these, holding a zero.
const PERMISSIONS: [PCWSTR; 2] = [w!("CanUploadToCloudClipboard"), w!("CanIncludeInClipboardHistory")];
const OPEN_TRIES: u32 = 5;
const OPEN_PAUSE: Duration = Duration::from_millis(10);

/// Changes each time anything is copied on the PC.
pub fn version() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Whether the program that copied this asked for it to stay on this PC.
pub fn is_private() -> bool {
    let marked = PRIVATE_MARKS.iter().any(|&mark| format_of(mark).is_some());
    marked || PERMISSIONS.iter().filter_map(|&name| format_of(name)).any(|format| forbids(&read(format)))
}

/// What cannot be read counts as a no.
fn forbids(permission: &Option<Vec<u8>>) -> bool {
    permission.as_ref().is_none_or(|bytes| bytes.iter().all(|byte| *byte == 0))
}

/// The number of this format, if the clipboard has it now.
fn format_of(name: PCWSTR) -> Option<u32> {
    unsafe {
        let format = RegisterClipboardFormatW(name);
        IsClipboardFormatAvailable(format).is_ok().then_some(format)
    }
}

fn read(format: u32) -> Option<Vec<u8>> {
    unsafe {
        // Another program may have the clipboard open for a moment.
        (0..OPEN_TRIES).find(|_| OpenClipboard(None).inspect_err(|_| sleep(OPEN_PAUSE)).is_ok())?;
        let bytes = GetClipboardData(format).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let start = GlobalLock(memory);
            if start.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(start.cast::<u8>(), GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        });
        let _ = CloseClipboard();
        bytes
    }
}

/// Returns the copied text, or nothing if something else is copied.
pub fn text() -> Result<Option<String>> {
    match Clipboard::new()?.get_text() {
        Ok(text) => Ok(Some(text)),
        Err(Error::ContentNotAvailable) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Returns the copied picture as a PNG, or nothing if something else is copied.
pub fn picture() -> Result<Option<Vec<u8>>> {
    let picture = match Clipboard::new()?.get_image() {
        Ok(picture) => picture,
        Err(Error::ContentNotAvailable) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let pixels = RgbaImage::from_raw(picture.width as u32, picture.height as u32, picture.bytes.into_owned());
    let mut png = Cursor::new(Vec::new());
    pixels.context("unexpected picture size")?.write_to(&mut png, ImageFormat::Png)?;
    Ok(Some(png.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_or_nothing_readable_forbids() {
        assert!(forbids(&Some(vec![0, 0, 0, 0])));
        assert!(forbids(&Some(Vec::new())));
        assert!(forbids(&None));
        assert!(!forbids(&Some(vec![1, 0, 0, 0])));
    }
}
