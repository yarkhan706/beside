//! The user's choices, kept in a small text file in their home folder.

use crate::theme::Appearance;
use std::path::PathBuf;

const APP_LOCK: &str = "app_lock";
const COPY_SCREENSHOTS: &str = "copy_screenshots";
const SHARE_COPIES: &str = "share_copies";
const SHOW_NOTIFICATIONS: &str = "show_notifications";
const SOUND_HERE: &str = "sound_here";
const PAUSE_IN_USE: &str = "pause_in_use";
const UPDATE_NOTICES: &str = "update_notices";
const APPEARANCE: &str = "appearance";
const APPEARANCES: [(&str, Appearance); 3] = [("windows", Appearance::LikeWindows), ("light", Appearance::Light), ("dark", Appearance::Dark)];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub app_lock: bool,
    pub copy_screenshots: bool,
    /// Off means that the phone gets what is copied here only once the window is used.
    pub share_copies: bool,
    pub show_notifications: bool,
    /// Off means that the phone keeps its sound.
    pub sound_here: bool,
    /// Show nothing here while someone uses the phone itself.
    pub pause_in_use: bool,
    /// Ask GitHub once a day whether a newer Beside is out.
    pub update_notices: bool,
    pub appearance: Appearance,
}

impl Default for Settings {
    fn default() -> Self {
        Self { app_lock: false, copy_screenshots: true, share_copies: true, show_notifications: true, sound_here: false, pause_in_use: false, update_notices: true, appearance: Appearance::LikeWindows }
    }
}

impl Settings {
    pub fn load() -> Self {
        let text = path().and_then(|path| std::fs::read_to_string(path).ok());
        text.map(|text| Self::parse(&text)).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = path().ok_or(std::io::ErrorKind::NotFound)?;
        std::fs::create_dir_all(path.parent().ok_or(std::io::ErrorKind::NotFound)?)?;
        std::fs::write(path, self.to_text())
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let on = value.trim() == "true";
            match key.trim() {
                APP_LOCK => settings.app_lock = on,
                COPY_SCREENSHOTS => settings.copy_screenshots = on,
                SHARE_COPIES => settings.share_copies = on,
                SHOW_NOTIFICATIONS => settings.show_notifications = on,
                SOUND_HERE => settings.sound_here = on,
                PAUSE_IN_USE => settings.pause_in_use = on,
                UPDATE_NOTICES => settings.update_notices = on,
                APPEARANCE => {
                    let known = APPEARANCES.iter().find(|(name, _)| *name == value.trim());
                    settings.appearance = known.map_or(settings.appearance, |(_, appearance)| *appearance);
                }
                _ => {}
            }
        }
        settings
    }

    fn to_text(&self) -> String {
        let appearance = APPEARANCES.iter().find(|(_, appearance)| *appearance == self.appearance).map_or("", |(name, _)| name);
        format!(
            "{APP_LOCK}={}\n{COPY_SCREENSHOTS}={}\n{SHARE_COPIES}={}\n{SHOW_NOTIFICATIONS}={}\n{SOUND_HERE}={}\n{PAUSE_IN_USE}={}\n{UPDATE_NOTICES}={}\n{APPEARANCE}={appearance}\n",
            self.app_lock, self.copy_screenshots, self.share_copies, self.show_notifications, self.sound_here, self.pause_in_use, self.update_notices
        )
    }
}

/// Where Beside keeps its own small files.
pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".beside"))
}

fn path() -> Option<PathBuf> {
    Some(folder()?.join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_saving() {
        let settings = Settings { app_lock: true, copy_screenshots: false, share_copies: false, show_notifications: false, sound_here: true, pause_in_use: true, update_notices: false, appearance: Appearance::Light };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn unknown_lines_are_ignored() {
        assert_eq!(Settings::parse("hello\nfuture=true\n"), Settings::default());
    }
}
