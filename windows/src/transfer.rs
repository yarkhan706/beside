//! Files from the PC to the phone, and pictures in and out of the PC clipboard.

use crate::adb::Adb;
use anyhow::{Context, Result};
use arboard::ImageData;
use image::{ImageFormat, RgbaImage};
use std::io::{BufRead, BufReader, Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Child;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

pub const PHONE_FOLDER: &str = "/sdcard/Download/Beside";
const SCREENSHOT_FOLDER: &str = "/sdcard/Pictures/Screenshots";

/// Prints the newest screenshot's name when one was just taken. Checking its age matters, because
/// deleting a screenshot also changes the folder and leaves an old one as the newest.
/// The empty line each second makes the loop end once nobody is listening.
const WATCH_SCREENSHOTS: &str = "cd /sdcard/Pictures/Screenshots || exit; last=$(stat -c %y .); \
    while sleep 1; do echo; now=$(stat -c %y .); \
    if [ \"$now\" != \"$last\" ]; then last=$now; newest=$(ls -t | head -n 1); \
    if [ -n \"$newest\" ] && [ $(($(date +%s) - $(stat -c %Y \"$newest\"))) -lt 10 ]; then echo \"$newest\"; fi; fi; done";

/// Copies one file and returns where it was saved on the phone.
pub fn send_file(adb: &Adb, serial: &str, file: &Path) -> Result<String> {
    let name = file.file_name().context("this is not a file")?.to_string_lossy();
    let listing = adb.run_on(serial, &["shell", &format!("mkdir -p {PHONE_FOLDER} && ls -a {PHONE_FOLDER}")])?;
    let taken: Vec<&str> = listing.lines().map(str::trim_end).collect();
    let destination = format!("{PHONE_FOLDER}/{}", unused_name(&name, &taken));
    adb.run_on(serial, &["push", &file.to_string_lossy(), &destination])?;
    Ok(destination)
}

/// Calls `found` with each new screenshot's name until the phone disconnects.
pub fn watch_screenshots(output: impl Read, mut found: impl FnMut(&str)) {
    let mut previous = String::new();
    for line in BufReader::new(output).lines().map_while(Result::ok) {
        let name = line.trim();
        if !name.is_empty() && name != previous {
            previous = name.to_string();
            found(name);
        }
    }
}

pub fn start_screenshot_watcher(adb: &Adb, serial: &str) -> Result<Child> {
    adb.spawn_shell(serial, WATCH_SCREENSHOTS)
}

pub fn copy_screenshot(adb: &Adb, serial: &str, name: &str) -> Result<()> {
    let local = std::env::temp_dir().join("beside-screenshot");
    adb.run_on(serial, &["pull", &format!("{SCREENSHOT_FOLDER}/{name}"), &local.to_string_lossy()])?;
    let bytes = std::fs::read(&local);
    let _ = std::fs::remove_file(&local);
    let picture = image::load_from_memory(&bytes?)?.into_rgba8();
    let (width, height) = picture.dimensions();
    let picture = ImageData { width: width as usize, height: height as usize, bytes: picture.into_raw().into() };
    arboard::Clipboard::new()?.set_image(picture)?;
    Ok(())
}

/// Changes each time anything is copied on the PC.
pub fn clipboard_version() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Returns the copied picture as a PNG, or nothing if something else is copied.
pub fn copied_picture() -> Result<Option<Vec<u8>>> {
    let picture = match arboard::Clipboard::new()?.get_image() {
        Ok(picture) => picture,
        Err(arboard::Error::ContentNotAvailable) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let pixels = RgbaImage::from_raw(picture.width as u32, picture.height as u32, picture.bytes.into_owned());
    let mut png = Cursor::new(Vec::new());
    pixels.context("unexpected picture size")?.write_to(&mut png, ImageFormat::Png)?;
    Ok(Some(png.into_inner()))
}

/// Where files from the phone are saved. Users can move their Downloads folder, so ask Windows.
pub fn received_folder() -> Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None)?;
        let downloads = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(PathBuf::from(downloads?).join("Beside"))
    }
}

/// "photo.jpg" becomes "photo (1).jpg" when there already is one.
pub fn unused_name(name: &str, taken: &[&str]) -> String {
    let is_taken = |candidate: &str| taken.iter().any(|existing| existing.eq_ignore_ascii_case(candidate));
    if !is_taken(name) {
        return name.to_string();
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (1..).map(|number| format!("{stem} ({number}){extension}")).find(|candidate| !is_taken(candidate)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_files_are_never_replaced() {
        assert_eq!(unused_name("a.jpg", &[]), "a.jpg");
        assert_eq!(unused_name("a.jpg", &["A.JPG", "a (1).jpg"]), "a (2).jpg");
        assert_eq!(unused_name("notes", &["notes"]), "notes (1)");
        assert_eq!(unused_name(".env", &[".env"]), ".env (1)");
    }
}
