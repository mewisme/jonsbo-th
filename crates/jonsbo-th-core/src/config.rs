//! Versioned configuration, stored as TOML, written atomically.

use crate::smoothing::Smoothing;
use crate::source::SourceKind;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub sample_ms: u32,
    pub transmit_ms: u32,
    pub smoothing: Smoothing,
    /// What the display shows.
    pub source: SourceKind,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            sample_ms: 1000,
            transmit_ms: 200,
            smoothing: Smoothing::Off,
            source: SourceKind::default(),
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    Invalid(String),
    Parse(String),
    UnsupportedVersion(u32),
    Io(std::io::Error),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(m) => write!(f, "invalid config: {m}"),
            Self::Parse(m) => write!(f, "cannot parse config: {m}"),
            Self::UnsupportedVersion(v) => write!(
                f,
                "config version {v} is not supported (expected {CONFIG_VERSION})"
            ),
            Self::Io(e) => write!(f, "config I/O error: {e}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.version != CONFIG_VERSION {
            return Err(ConfigError::UnsupportedVersion(self.version));
        }
        if !(500..=5000).contains(&self.sample_ms) {
            return Err(ConfigError::Invalid(format!(
                "sample_ms {} outside 500..=5000",
                self.sample_ms
            )));
        }
        if !(200..=250).contains(&self.transmit_ms) {
            return Err(ConfigError::Invalid(format!(
                "transmit_ms {} outside 200..=250",
                self.transmit_ms
            )));
        }
        Ok(())
    }

    /// Parses TOML (unknown keys and unsupported versions are errors) and validates.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let cfg: Self = toml::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Missing file yields defaults; any other failure is returned.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(t) => Self::from_toml(&t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(ConfigError::Io(e)),
        }
    }

    /// Writes a unique temporary file next to `path`, flushes it to disk, then renames it over
    /// `path`. A failure leaves the previous file untouched and removes the temporary one.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        use std::io::Write;
        self.validate()?;
        let text = toml::to_string_pretty(self).map_err(|e| ConfigError::Parse(e.to_string()))?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut f = tempfile::NamedTempFile::new_in(dir).map_err(ConfigError::Io)?;
        f.write_all(text.as_bytes()).map_err(ConfigError::Io)?;
        f.as_file().sync_all().map_err(ConfigError::Io)?;
        f.persist(path).map_err(|e| ConfigError::Io(e.error))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_valid_and_round_trip() {
        let c = Config::default();
        c.validate().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        let c2 = Config {
            transmit_ms: 250,
            smoothing: Smoothing::Light,
            ..c
        };
        c2.save(&p).unwrap();
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no temp file left"
        );
        assert_eq!(Config::load(&p).unwrap(), c2);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Config::load(&dir.path().join("none.toml")).unwrap(),
            Config::default()
        );
    }

    #[test]
    fn bounds_rejected_with_field_name() {
        for (s, t, field) in [
            (499, 500, "sample_ms"),
            (5001, 500, "sample_ms"),
            (1000, 199, "transmit_ms"),
            (1000, 251, "transmit_ms"),
        ] {
            let c = Config {
                sample_ms: s,
                transmit_ms: t,
                ..Config::default()
            };
            assert!(c.validate().unwrap_err().to_string().contains(field));
        }
    }

    #[test]
    fn unsupported_versions_and_unknown_keys_are_refused() {
        for v in [0u32, 2] {
            assert!(matches!(
                Config::from_toml(&format!("version = {v}")),
                Err(ConfigError::UnsupportedVersion(x)) if x == v
            ));
        }
        assert!(matches!(
            Config::from_toml("sample_msec = 1000"),
            Err(ConfigError::Parse(_))
        ));
        assert_eq!(Config::from_toml("").unwrap().version, CONFIG_VERSION);
    }

    #[test]
    fn failed_save_keeps_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        Config::default().save(&p).unwrap();
        let before = std::fs::read(&p).unwrap();
        let bad = Config {
            sample_ms: 1,
            ..Config::default()
        };
        assert!(bad.save(&p).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), before);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn partial_file_fills_defaults_and_bad_values_fail() {
        assert_eq!(
            Config::from_toml("smoothing = \"medium\"")
                .unwrap()
                .smoothing,
            Smoothing::Medium
        );
        assert!(Config::from_toml("sample_ms = 10").is_err());
        assert!(Config::from_toml("smoothing = \"x\"").is_err());
    }

    #[test]
    fn source_defaults_and_round_trips_by_name() {
        assert_eq!(Config::from_toml("").unwrap().source, SourceKind::CpuTemp);
        assert_eq!(
            Config::from_toml("source = \"cpu_usage\"").unwrap().source,
            SourceKind::CpuUsage
        );
        assert!(Config::from_toml("source = \"gpu_temp\"").is_err());
    }
}
