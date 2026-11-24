//! Temperature providers. A provider returns a real reading or an error; never a fabricated value.

// MockProvider is wired up by the engine and `run --mock-temp` commits that follow.
#![allow(dead_code, unused_imports)]

mod mock;
#[cfg(windows)]
mod pawnio;

pub use mock::MockProvider;
#[cfg(windows)]
pub use pawnio::PawnIoIntelPackage;

/// Why a reading is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SensorError {
    DriverMissing,
    AccessDenied,
    UnsupportedCpu,
    /// Win32 error code or NTSTATUS.
    Io(u32),
    /// Value outside the physically plausible range.
    Implausible(i32),
}

impl std::fmt::Display for SensorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DriverMissing => f.write_str("PawnIO driver not installed or not running"),
            Self::AccessDenied => {
                f.write_str("access to PawnIO denied (run as Administrator/SYSTEM)")
            }
            Self::UnsupportedCpu => {
                f.write_str("CPU does not support package thermal readout (Intel only)")
            }
            Self::Io(c) => write!(f, "sensor I/O error 0x{c:08X}"),
            Self::Implausible(v) => write!(f, "implausible sensor value {v}"),
        }
    }
}

impl std::error::Error for SensorError {}

/// Source of CPU package temperature.
pub trait TemperatureProvider: Send {
    fn name(&self) -> &'static str;
    fn read_celsius(&mut self) -> Result<f32, SensorError>;
}
