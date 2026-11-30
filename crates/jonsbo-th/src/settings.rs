//! Window preferences. They are kept apart from the hardware config (they live in the user's
//! profile, not in `%ProgramData%`).

use serde::{Deserialize, Serialize};
use std::path::Path;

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

/// A missing or unreadable file yields the defaults: preferences must never block the app.
pub fn load_from(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

/// Writes through a unique temporary file and a rename, never into the target directly, and
/// never through a link.
pub fn save_to(path: &Path, settings: &Settings) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::windows::fs::MetadataExt;
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other("settings path has no folder"))?;
    std::fs::create_dir_all(dir)?;
    for p in [dir, path] {
        if let Ok(m) = std::fs::symlink_metadata(p)
            && m.file_attributes() & 0x400 != 0
        {
            return Err(std::io::Error::other(format!("{} is a link", p.display())));
        }
    }
    let text = toml::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(text.as_bytes())?;
    f.as_file().sync_all()?;
    f.persist(path).map_err(|e| e.error)?;
    Ok(())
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
