//! Production and dry-run factories for the engine's sources and displays.

use crate::device::{self, DeviceError, Display};
use crate::engine::{self, DisplayFactory, SourceFactory};
use crate::source;
use hidapi::HidApi;
use jonsbo_th_core::protocol::REPORT_LEN;
use jonsbo_th_core::source::SourceKind;

/// Logs each distinct frame as hex instead of writing to hardware.
struct LogDisplay(Option<[u8; REPORT_LEN]>);

impl Display for LogDisplay {
    fn write(&mut self, r: &[u8; REPORT_LEN]) -> Result<(), DeviceError> {
        if self.0.as_ref() != Some(r) {
            log::info!("dry-run frame: {}", hex(r));
            self.0 = Some(*r);
        }
        Ok(())
    }
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Opens the real source for a kind. `mock` replaces only the temperature source, for
/// hardware-free runs.
pub fn source_factory(mock: Option<f32>) -> SourceFactory {
    Box::new(move |kind| {
        let source: Box<dyn source::Source> = match (kind, mock) {
            (SourceKind::CpuTemp, Some(t)) => Box::new(source::MockProvider::fixed(t)),
            (SourceKind::CpuTemp, None) => Box::new(source::PawnIoIntelPackage::open()?),
            (SourceKind::CpuUsage, _) => Box::new(source::CpuUsage::open()?),
        };
        Ok(source)
    })
}

pub fn display_factory(dry_run: bool) -> DisplayFactory {
    if dry_run {
        return Box::new(|| {
            Ok((
                Box::new(LogDisplay(None)) as Box<dyn Display>,
                &jonsbo_th_core::protocol::PROFILES[0],
                engine::mock_summary(),
            ))
        });
    }
    let mut api: Option<HidApi> = None;
    Box::new(move || {
        let api = match &mut api {
            Some(a) => {
                a.refresh_devices().map_err(|e| e.to_string())?;
                a
            }
            slot => slot.insert(HidApi::new().map_err(|e| e.to_string())?),
        };
        let info = device::discover(api)
            .into_iter()
            .next()
            .ok_or("no supported device present")?;
        let disp = device::open(api, &info).map_err(|e| e.to_string())?;
        Ok((
            Box::new(disp) as Box<dyn Display>,
            info.profile,
            info.summary(),
        ))
    })
}
