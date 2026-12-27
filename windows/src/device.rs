//! What the phone and this PC are called.

use crate::adb::Adb;
use anyhow::Result;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

const COMPUTER: PCWSTR = w!("HARDWARE\\DESCRIPTION\\System\\BIOS");
/// What some makers leave in place of a name.
const NOT_NAMES: [&str; 5] = ["system product name", "to be filled by o.e.m.", "default string", "system version", "not applicable"];

pub fn phone_name(adb: &Adb, serial: &str) -> Result<String> {
    let answer = adb.run_on(serial, &["shell", "getprop ro.product.manufacturer; getprop ro.product.model"])?;
    let mut lines = answer.lines().map(str::trim);
    Ok(describe_phone(lines.next().unwrap_or_default(), lines.next().unwrap_or_default()))
}

fn describe_phone(maker: &str, model: &str) -> String {
    let says_maker = model.to_lowercase().starts_with(&maker.to_lowercase());
    if model.is_empty() {
        "Your phone".into()
    } else if says_maker || maker.eq_ignore_ascii_case("google") {
        model.into()
    } else {
        let mut letters = maker.chars();
        let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
        format!("{first}{} {model}", letters.as_str())
    }
}

pub fn pc_name() -> String {
    let read = |name| read_text(name).unwrap_or_default();
    describe_pc(&read(w!("SystemManufacturer")), &read(w!("SystemProductName")), &read(w!("SystemVersion")))
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "Your PC".into())
}

fn describe_pc(maker: &str, product: &str, version: &str) -> Option<String> {
    // Lenovo keeps the name people know in the version, and only a code in the product.
    let name = if maker.eq_ignore_ascii_case("lenovo") && !version.trim().is_empty() { version } else { product };
    // "15-fb3xxx" stands for a whole range of models and tells nobody anything.
    let words: Vec<&str> = name.split_whitespace().filter(|word| !word.ends_with("xxx")).collect();
    let name = words.join(" ");
    (!name.is_empty() && !NOT_NAMES.contains(&name.to_lowercase().as_str())).then_some(name)
}

fn read_text(name: PCWSTR) -> Option<String> {
    let mut text = [0_u16; 256];
    let mut bytes = size_of_val(&text) as u32;
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, COMPUTER, name, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut bytes)) };
    read.ok().ok()?;
    let end = text.iter().position(|unit| *unit == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_get_the_name_people_know() {
        assert_eq!(describe_phone("Google", "Pixel 7"), "Pixel 7");
        assert_eq!(describe_phone("samsung", "SM-S911B"), "Samsung SM-S911B");
        assert_eq!(describe_phone("OnePlus", "OnePlus 12"), "OnePlus 12");
        assert_eq!(describe_phone("", ""), "Your phone");
    }

    #[test]
    fn computers_get_the_name_people_know() {
        assert_eq!(describe_pc("HP", "Victus by HP Gaming Laptop 15-fb3xxx", "").unwrap(), "Victus by HP Gaming Laptop");
        assert_eq!(describe_pc("LENOVO", "82K2", "IdeaPad Gaming 3").unwrap(), "IdeaPad Gaming 3");
        assert_eq!(describe_pc("Dell Inc.", "XPS 13 9310", "").unwrap(), "XPS 13 9310");
        assert_eq!(describe_pc("ASUS", "System Product Name", "System Version"), None);
    }

    #[test]
    fn this_computer_has_a_name() {
        assert!(!pc_name().is_empty());
    }
}
