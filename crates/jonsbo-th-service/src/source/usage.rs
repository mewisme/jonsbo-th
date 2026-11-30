//! Total CPU load from the kernel's cumulative processor times (`GetSystemTimes`).

use super::{Source, SourceError};
use jonsbo_th_core::source::SourceKind;
use std::time::Duration;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::GetSystemTimes;

/// Cumulative 100 ns tick counters. `kernel` includes `idle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Times {
    idle: u64,
    kernel: u64,
    user: u64,
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

fn read_times() -> Result<Times, SourceError> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: three live out-pointers.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }
        .map_err(|e| SourceError::Io(e.code().0 as u32))?;
    Ok(Times {
        idle: ticks(idle),
        kernel: ticks(kernel),
        user: ticks(user),
    })
}

/// Percentage of non-idle time between two snapshots; `None` when no time has passed.
fn usage_percent(prev: Times, now: Times) -> Option<f32> {
    let total = now
        .kernel
        .wrapping_sub(prev.kernel)
        .wrapping_add(now.user.wrapping_sub(prev.user));
    if total == 0 {
        return None;
    }
    let idle = now.idle.wrapping_sub(prev.idle);
    let busy = total.saturating_sub(idle);
    Some((busy as f64 / total as f64 * 100.0) as f32)
}

/// CPU load averaged over the time since the previous read.
pub struct CpuUsage {
    prev: Times,
}

impl CpuUsage {
    /// Takes the baseline snapshot. Waits briefly so the first read covers a real interval.
    pub fn open() -> Result<Self, SourceError> {
        let prev = read_times()?;
        std::thread::sleep(Duration::from_millis(100));
        Ok(Self { prev })
    }
}

impl Source for CpuUsage {
    fn kind(&self) -> SourceKind {
        SourceKind::CpuUsage
    }

    fn name(&self) -> &'static str {
        "Windows processor times (total CPU)"
    }

    fn read(&mut self) -> Result<f32, SourceError> {
        let now = read_times()?;
        let pct = usage_percent(self.prev, now).ok_or(SourceError::NotReady)?;
        self.prev = now;
        if !(0.0..=100.0).contains(&pct) {
            return Err(SourceError::Implausible(pct as i32));
        }
        Ok(pct)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(idle: u64, kernel: u64, user: u64) -> Times {
        Times { idle, kernel, user }
    }

    #[test]
    fn fully_idle_and_fully_busy() {
        // 100 ticks passed in kernel+user; all of it idle.
        assert_eq!(usage_percent(t(0, 0, 0), t(100, 100, 0)), Some(0.0));
        // None of it idle.
        assert_eq!(usage_percent(t(0, 0, 0), t(0, 60, 40)), Some(100.0));
    }

    #[test]
    fn kernel_time_includes_idle() {
        // kernel 80 (of which idle 50) + user 20 = 100 total; busy = 30 + 20.
        let p = usage_percent(t(0, 0, 0), t(50, 80, 20)).unwrap();
        assert!((p - 50.0).abs() < 1e-4, "{p}");
    }

    #[test]
    fn no_elapsed_time_is_not_ready() {
        assert_eq!(usage_percent(t(5, 10, 10), t(5, 10, 10)), None);
    }

    #[test]
    fn the_real_counters_give_a_plausible_value() {
        let mut s = CpuUsage::open().unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let v = s.read().unwrap();
        assert!((0.0..=100.0).contains(&v), "{v}");
    }
}
