//! The "update interval" choices: how often the service reads the CPU temperature and
//! therefore how often the number on the display can change (`sample_ms` in the config).
//! The frame cadence to the display (`transmit_ms`) is not offered: other values flicker.

/// Presets in milliseconds, in the order shown (all inside the service's 500..=5000 range).
pub const PRESETS_MS: [u32; 4] = [500, 1000, 2000, 5000];

/// Index of the preset equal to `sample_ms`, or -1 for a custom value set in `config.toml`.
pub fn index_of(sample_ms: u32) -> i32 {
    PRESETS_MS
        .iter()
        .position(|&p| p == sample_ms)
        .map_or(-1, |i| i as i32)
}

pub fn from_index(i: i32) -> Option<u32> {
    usize::try_from(i)
        .ok()
        .and_then(|i| PRESETS_MS.get(i))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jonsbo_th_core::config::Config;

    #[test]
    fn presets_round_trip_and_custom_values_select_nothing() {
        for (i, ms) in PRESETS_MS.iter().enumerate() {
            assert_eq!(index_of(*ms), i as i32);
            assert_eq!(from_index(i as i32), Some(*ms));
        }
        assert_eq!(index_of(1500), -1);
        assert_eq!(from_index(-1), None);
        assert_eq!(from_index(4), None);
    }

    #[test]
    fn every_preset_is_a_valid_service_config() {
        for ms in PRESETS_MS {
            Config {
                sample_ms: ms,
                ..Config::default()
            }
            .validate()
            .unwrap();
        }
    }
}
