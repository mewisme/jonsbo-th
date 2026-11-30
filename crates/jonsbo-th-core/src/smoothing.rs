//! Exponential smoothing that never hides a rapid temperature rise.

use serde::{Deserialize, Serialize};

/// Smoothing strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Smoothing {
    #[default]
    Off,
    Light,
    Medium,
}

impl Smoothing {
    fn alpha(self) -> f32 {
        match self {
            Self::Off => 1.0,
            Self::Light => 0.5,
            Self::Medium => 0.3,
        }
    }
}

/// A rise of at least this many °C above the state snaps to the raw value.
const SNAP_RISE_C: f32 = 5.0;

/// EMA filter state.
#[derive(Debug, Default)]
pub struct Smoother {
    state: Option<f32>,
}

impl Smoother {
    pub fn push(&mut self, raw: f32, mode: Smoothing) -> f32 {
        let next = match self.state {
            Some(s) if raw - s < SNAP_RISE_C => s + mode.alpha() * (raw - s),
            _ => raw,
        };
        self.state = Some(next);
        next
    }

    /// Forget history (call on sensor loss).
    pub fn reset(&mut self) {
        self.state = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_is_identity() {
        let mut s = Smoother::default();
        for v in [40.0, 41.0, 39.0, 60.0, 10.0] {
            assert_eq!(s.push(v, Smoothing::Off), v);
        }
    }

    #[test]
    fn light_averages_small_changes() {
        let mut s = Smoother::default();
        assert_eq!(s.push(40.0, Smoothing::Light), 40.0);
        assert_eq!(s.push(44.0, Smoothing::Light), 42.0);
        assert!((s.push(36.0, Smoothing::Medium) - 40.2).abs() < 1e-4);
    }

    #[test]
    fn rise_of_five_snaps() {
        let mut s = Smoother::default();
        s.push(40.0, Smoothing::Medium);
        assert_eq!(s.push(45.0, Smoothing::Medium), 45.0);
        assert_eq!(s.push(60.0, Smoothing::Medium), 60.0);
    }

    #[test]
    fn reset_forgets() {
        let mut s = Smoother::default();
        s.push(40.0, Smoothing::Medium);
        s.reset();
        assert_eq!(s.push(41.0, Smoothing::Medium), 41.0);
    }
}
