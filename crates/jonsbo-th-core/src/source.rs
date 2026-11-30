//! What the display can show: the kinds of input, their unit and how a GUI should present them.
//!
//! A *source* produces one number per sample. Adding a source means a new [`SourceKind`]
//! variant here, an implementation of the engine's `Source` trait, and a match arm in the
//! engine's source factory; the engine, config and window are generic over the kind.

use serde::{Deserialize, Serialize};

/// Unit of a source's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Celsius,
    Percent,
}

impl Unit {
    /// Text shown after the number.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "\u{b0}C",
            Self::Percent => "%",
        }
    }
}

/// The input shown on the display. Stored in `config.toml` as `source = "cpu_temp"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// Intel CPU package temperature.
    #[default]
    CpuTemp,
    /// Total CPU load across all logical processors.
    CpuUsage,
}

impl SourceKind {
    pub const ALL: [Self; 2] = [Self::CpuTemp, Self::CpuUsage];

    /// Identifier used in `config.toml`.
    pub fn id(self) -> &'static str {
        match self {
            Self::CpuTemp => "cpu_temp",
            Self::CpuUsage => "cpu_usage",
        }
    }

    /// Name for a settings list.
    pub fn label(self) -> &'static str {
        match self {
            Self::CpuTemp => "CPU temperature",
            Self::CpuUsage => "CPU usage",
        }
    }

    /// Short caption under the big number.
    pub fn caption(self) -> &'static str {
        match self {
            Self::CpuTemp => "CPU Package",
            Self::CpuUsage => "CPU usage",
        }
    }

    pub fn unit(self) -> Unit {
        match self {
            Self::CpuTemp => Unit::Celsius,
            Self::CpuUsage => Unit::Percent,
        }
    }

    /// Value at which a gauge is full.
    pub fn gauge_max(self) -> f32 {
        100.0
    }

    /// Values from which a reading is coloured "warm" and "hot". Display only.
    pub fn bands(self) -> (f32, f32) {
        match self {
            Self::CpuTemp => (60.0, 80.0),
            Self::CpuUsage => (70.0, 90.0),
        }
    }

    /// Colour band of `value`: 0 normal, 1 warm, 2 hot.
    pub fn band(self, value: f32) -> i32 {
        let (warm, hot) = self.bands();
        if value < warm {
            0
        } else if value < hot {
            1
        } else {
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_match_the_serialized_names() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct W {
            source: SourceKind,
        }
        for k in SourceKind::ALL {
            let text = toml::to_string(&W { source: k }).unwrap();
            assert_eq!(text, format!("source = \"{}\"\n", k.id()));
            assert_eq!(toml::from_str::<W>(&text).unwrap().source, k);
        }
    }

    #[test]
    fn default_is_the_temperature() {
        assert_eq!(SourceKind::default(), SourceKind::CpuTemp);
    }

    #[test]
    fn bands_split_at_the_documented_limits() {
        let k = SourceKind::CpuTemp;
        assert_eq!(
            [k.band(59.9), k.band(60.0), k.band(79.9), k.band(80.0)],
            [0, 1, 1, 2]
        );
        let k = SourceKind::CpuUsage;
        assert_eq!(
            [k.band(69.9), k.band(70.0), k.band(89.9), k.band(90.0)],
            [0, 1, 1, 2]
        );
    }

    #[test]
    fn units_have_symbols() {
        assert_eq!(SourceKind::CpuTemp.unit().symbol(), "\u{b0}C");
        assert_eq!(SourceKind::CpuUsage.unit().symbol(), "%");
    }
}
