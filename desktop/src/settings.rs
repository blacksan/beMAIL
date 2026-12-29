//! The app's own settings, kept as JSON in the user's configuration folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

pub const CHECK_CHOICES: [u32; 5] = [5, 10, 15, 30, 60];
pub const UNDO_CHOICES: [u32; 5] = [0, 5, 10, 20, 30];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub check_every_minutes: u32,
    /// Off unless asked for: remote images tell the sender the mail was opened.
    pub show_remote_images: bool,
    pub undo_send_seconds: u32,
    /// Look recipients up on the mail server of the sending account too.
    pub search_directory: bool,
    pub notifications: bool,
    /// Ring the calendar's reminders.
    pub reminders: bool,
    /// Width and height of the main window.
    pub window: Option<(f32, f32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            check_every_minutes: 10,
            show_remote_images: false,
            undo_send_seconds: 10,
            search_directory: true,
            notifications: true,
            reminders: true,
            window: None,
        }
    }
}

impl Settings {
    /// The defaults if there is no file yet or it cannot be read.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let partial = path.with_extension("part");
        std::fs::write(&partial, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(partial, path)
    }
}

/// Where the app keeps its settings, the web engine's data and temporary copies.
pub fn data_dir() -> PathBuf {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("beMAIL")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_load_and_bad_files_give_defaults() {
        let dir = std::env::temp_dir().join(format!("bemail-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let settings = Settings {
            theme: ThemeChoice::Dark,
            window: Some((1200., 700.)),
            ..Settings::default()
        };
        settings.save(&path).expect("save");
        assert_eq!(Settings::load(&path), settings);
        std::fs::write(&path, "{\"undo_send_seconds\": 5}").expect("write");
        assert_eq!(Settings::load(&path).undo_send_seconds, 5);
        assert!(
            Settings::load(&path).search_directory,
            "on unless turned off"
        );
        std::fs::write(&path, "not json").expect("write");
        assert_eq!(Settings::load(&path), Settings::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
