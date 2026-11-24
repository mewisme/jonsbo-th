//! `run` verb: the engine in the foreground, stopped by Ctrl+C.

use crate::device::{self, DeviceError, Display};
use crate::engine::{self, Command, DisplayFactory, Engine, EngineStatus, SensorFactory};
use crate::{log as logger, sensor};
use hidapi::HidApi;
use jonsbo_th_core::config::Config;
use jonsbo_th_core::protocol::REPORT_LEN;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{BOOL, w};

static STOP: OnceLock<SyncSender<Command>> = OnceLock::new();

#[derive(Default)]
pub struct Options {
    pub mock_temp: Option<f32>,
    pub dry_run: bool,
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dry-run" => o.dry_run = true,
            "--mock-temp" => {
                let v = it.next().ok_or("--mock-temp needs a value")?;
                o.mock_temp = Some(
                    v.parse()
                        .map_err(|_| format!("invalid --mock-temp value '{v}'"))?,
                );
            }
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    Ok(o)
}

/// Prints each distinct frame as hex instead of writing to hardware.
struct PrintDisplay(Option<[u8; REPORT_LEN]>);

impl Display for PrintDisplay {
    fn write(&mut self, r: &[u8; REPORT_LEN]) -> Result<(), DeviceError> {
        if self.0.as_ref() != Some(r) {
            println!(
                "{}",
                r.iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            self.0 = Some(*r);
        }
        Ok(())
    }
}

unsafe extern "system" fn on_ctrl(_: u32) -> BOOL {
    if let Some(tx) = STOP.get() {
        let _ = tx.try_send(Command::Stop);
    }
    BOOL(1)
}

/// Takes the single-instance mutex; `false` when another instance holds it.
pub fn acquire_instance_mutex() -> bool {
    // SAFETY: valid NUL-terminated name; the handle is intentionally kept for the process lifetime.
    unsafe {
        let _h = CreateMutexW(None, false, w!("Global\\JonsboTH.Instance"));
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

pub fn sensor_factory(mock: Option<f32>) -> SensorFactory {
    match mock {
        Some(t) => Box::new(move || {
            Ok(Box::new(sensor::MockProvider::fixed(t)) as Box<dyn sensor::TemperatureProvider>)
        }),
        None => Box::new(|| {
            sensor::PawnIoIntelPackage::open()
                .map(|s| Box::new(s) as Box<dyn sensor::TemperatureProvider>)
        }),
    }
}

pub fn display_factory(dry_run: bool) -> DisplayFactory {
    if dry_run {
        return Box::new(|| {
            Ok((
                Box::new(PrintDisplay(None)) as Box<dyn Display>,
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

pub fn run(args: &[String]) -> i32 {
    let opts = match parse_options(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    logger::init(true);
    if !acquire_instance_mutex() {
        eprintln!("error: another jonsbo_th instance is running");
        return 1;
    }
    let cfg = Config::load(&logger::data_dir().join("config.toml")).unwrap_or_else(|e| {
        log::warn!("{e}; using defaults");
        Config::default()
    });
    let (tx, rx) = sync_channel(16);
    let _ = STOP.set(tx);
    // SAFETY: handler is a valid `extern "system"` fn that only does a non-blocking send.
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(on_ctrl), true);
    }
    let status = Arc::new(Mutex::new(EngineStatus::default()));
    let mut engine = Engine::new(
        cfg,
        sensor_factory(opts.mock_temp),
        display_factory(opts.dry_run),
        status,
        Instant::now(),
    );
    engine::run_loop(&mut engine, &rx);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn option_parsing() {
        let o = parse_options(&a(&["--mock-temp", "55", "--dry-run"])).unwrap();
        assert_eq!(o.mock_temp, Some(55.0));
        assert!(o.dry_run);
        assert!(parse_options(&a(&["--mock-temp"])).is_err());
        assert!(parse_options(&a(&["--mock-temp", "abc"])).is_err());
        assert!(parse_options(&a(&["--bogus"])).is_err());
    }
}
