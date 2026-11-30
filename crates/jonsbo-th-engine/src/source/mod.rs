//! Sources of the number shown on the display. A source returns a real reading or an error;
//! never a fabricated value.

mod mock;
#[cfg(windows)]
mod pawnio;
#[cfg(windows)]
mod usage;

use jonsbo_th_core::source::SourceKind;
pub use mock::MockProvider;
#[cfg(windows)]
pub use pawnio::PawnIoIntelPackage;
#[cfg(windows)]
pub use usage::CpuUsage;

/// Why a reading is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    DriverMissing,
    AccessDenied,
    UnsupportedCpu,
    /// Win32 error code or NTSTATUS.
    Io(u32),
    /// Value outside the physically plausible range.
    Implausible(i32),
    /// No data yet (not enough time has passed since the previous sample).
    NotReady,
}

impl std::fmt::Display for SourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DriverMissing => f.write_str("PawnIO driver not installed or not running"),
            Self::AccessDenied => {
                f.write_str("access to PawnIO denied (run Jonsbo TH as Administrator)")
            }
            Self::UnsupportedCpu => {
                f.write_str("CPU does not support package thermal readout (Intel only)")
            }
            Self::Io(c) => write!(f, "sensor I/O error 0x{c:08X}"),
            Self::Implausible(v) => write!(f, "implausible sensor value {v}"),
            Self::NotReady => f.write_str("no data yet"),
        }
    }
}

impl std::error::Error for SourceError {}

/// Producer of one number per sample, in the unit of its [`SourceKind`].
pub trait Source: Send {
    fn kind(&self) -> SourceKind;
    fn name(&self) -> &'static str;
    fn read(&mut self) -> Result<f32, SourceError>;
}
