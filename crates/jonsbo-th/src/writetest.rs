//! `probe --write-test`: the only code path that writes test values to hardware.
//! It runs on a fully validated, profile-matched device after an explicit `YES`.

use jonsbo_th_core::protocol::{self, DeviceProfile, REPORT_LEN};
use jonsbo_th_engine::device::{DeviceError, Display};
use std::time::Duration;

/// Values shown in order; 100 exercises saturation at the display maximum.
pub const SEQUENCE: [u8; 4] = [42, 0, 99, 100];

pub fn confirmed(input: &str) -> bool {
    input.trim() == "YES"
}

/// Sends every `SEQUENCE` value for `hold`, one frame per `cadence`.
/// Returns the number of frames written.
pub fn run(
    display: &mut dyn Display,
    profile: &DeviceProfile,
    hold: Duration,
    cadence: Duration,
    sleep: &mut dyn FnMut(Duration),
) -> Result<usize, DeviceError> {
    let per_value = (hold.as_millis() / cadence.as_millis().max(1)).max(1) as usize;
    let mut buf = [0u8; REPORT_LEN];
    let mut sent = 0;
    for t in SEQUENCE {
        protocol::encode(&mut buf, t, profile);
        println!("sending {t} (display byte {})", buf[4]);
        for _ in 0..per_value {
            display.write(&buf)?;
            sent += 1;
            sleep(cadence);
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Rec(Vec<u8>, Option<usize>);
    impl Display for Rec {
        fn write(&mut self, r: &[u8; REPORT_LEN]) -> Result<(), DeviceError> {
            if self.1 == Some(self.0.len()) {
                return Err(DeviceError::Hid("gone".into()));
            }
            self.0.push(r[4]);
            Ok(())
        }
    }

    #[test]
    fn only_exact_yes_confirms() {
        assert!(confirmed("YES\r\n"));
        for s in ["", "yes", "Y", "YES!", "no"] {
            assert!(!confirmed(s), "{s:?}");
        }
    }

    #[test]
    fn sequence_clamps_and_paces() {
        let mut d = Rec::default();
        let mut slept = Vec::new();
        let n = run(
            &mut d,
            &protocol::PROFILES[0],
            Duration::from_secs(3),
            Duration::from_millis(500),
            &mut |x| slept.push(x),
        )
        .unwrap();
        assert_eq!(n, 24);
        assert_eq!(&d.0[..6], &[42; 6]);
        assert_eq!(&d.0[6..12], &[0; 6]);
        assert_eq!(&d.0[12..18], &[99; 6]);
        assert_eq!(&d.0[18..], &[99; 6], "100 must saturate at 99");
        assert!(slept.iter().all(|s| *s == Duration::from_millis(500)));
    }

    #[test]
    fn write_error_aborts() {
        let mut d = Rec(Vec::new(), Some(3));
        let r = run(
            &mut d,
            &protocol::PROFILES[0],
            Duration::from_secs(1),
            Duration::from_millis(500),
            &mut |_| {},
        );
        assert!(r.is_err());
        assert_eq!(d.0.len(), 3);
    }
}
