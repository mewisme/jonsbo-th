//! GUI-only preferences. They live in the user's profile and are never sent to the service,
//! so the theme applies even while the service is stopped.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow Windows.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn index(self) -> i32 {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    /// Unknown indexes fall back to following Windows.
    pub fn from_index(i: i32) -> Self {
        match i {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
}

/// `%LOCALAPPDATA%\Jonsbo TH\gui.toml`.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Jonsbo TH").join("gui.toml"))
}

/// A missing or unreadable file yields the defaults: preferences must never block the app.
pub fn load_from(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_to(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(settings).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

pub fn load() -> Settings {
    default_path().map_or_else(Settings::default, |p| load_from(&p))
}

pub fn save(settings: &Settings) -> std::io::Result<()> {
    let path = default_path().ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
    save_to(&path, settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("nested").join("gui.toml");
        assert_eq!(load_from(&p), Settings::default());
        let s = Settings { theme: Theme::Dark };
        save_to(&p, &s).unwrap();
        assert_eq!(load_from(&p), s);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("gui.toml");
        std::fs::write(&p, "theme = \"purple\"").unwrap();
        assert_eq!(load_from(&p), Settings::default());
    }

    #[test]
    fn theme_index_round_trips_and_unknown_means_system() {
        for t in [Theme::System, Theme::Light, Theme::Dark] {
            assert_eq!(Theme::from_index(t.index()), t);
        }
        assert_eq!(Theme::from_index(99), Theme::System);
    }
}
