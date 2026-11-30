//! Jonsbo TH configuration GUI. Talks to the service over the named pipe; closing the
//! window exits this process only. The service is never touched except through UAC-elevated CLI calls.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod driver;
mod view;

use jonsbo_th_core::config::{Config, Theme};
use jonsbo_th_core::ipc::{self, IpcError, Request, Response};
use jonsbo_th_core::smoothing::Smoothing;
use slint::{ComponentHandle, SharedString, Timer, TimerMode};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use view::StatusView;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

slint::include_modules!();

enum Job {
    Poll { load_config: bool },
    Apply(Config),
    Reconnect,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn apply_view(ui: &AppWindow, v: &StatusView) {
    ui.set_state(v.state.into());
    ui.set_banner(v.banner.as_str().into());
    ui.set_banner_hint(v.banner_hint.as_str().into());
    ui.set_model(v.model.as_str().into());
    ui.set_connection(v.connection.as_str().into());
    ui.set_temperature(v.temperature.as_str().into());
    ui.set_sensor(v.sensor.as_str().into());
    ui.set_sensor_status(v.sensor_status.as_str().into());
    ui.set_last_update(v.last_update.as_str().into());
    ui.set_service_state(v.service_state.as_str().into());
    ui.set_usb_ids(v.usb_ids.as_str().into());
    ui.set_product(v.product.as_str().into());
    ui.set_device_path(v.device_path.as_str().into());
    ui.set_last_error(v.last_error.as_str().into());
    ui.set_autostart(v.autostart);
}

fn apply_config(ui: &AppWindow, c: &Config) {
    ui.set_sample_ms(c.sample_ms as i32);
    ui.set_transmit_ms(c.transmit_ms as i32);
    ui.set_smoothing_index(match c.smoothing {
        Smoothing::Off => 0,
        Smoothing::Light => 1,
        Smoothing::Medium => 2,
    });
    ui.set_theme_index(match c.theme {
        Theme::System => 0,
        Theme::Light => 1,
        Theme::Dark => 2,
    });
}

fn config_from_ui(ui: &AppWindow) -> Config {
    Config {
        sample_ms: ui.get_sample_ms().max(0) as u32,
        transmit_ms: ui.get_transmit_ms().max(0) as u32,
        smoothing: match ui.get_smoothing_index() {
            1 => Smoothing::Light,
            2 => Smoothing::Medium,
            _ => Smoothing::Off,
        },
        theme: match ui.get_theme_index() {
            1 => Theme::Light,
            2 => Theme::Dark,
            _ => Theme::System,
        },
        ..Config::default()
    }
}

/// Runs `jonsbo-th-service.exe <args>` elevated through UAC. Does not wait.
fn run_elevated(args: &str) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("jonsbo-th-service.exe");
    if !exe.exists() {
        return Err(format!("{} not found next to this app", exe.display()));
    }
    // SAFETY: all string arguments are valid wide strings that outlive the call.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            &HSTRING::from(exe.as_os_str()),
            &HSTRING::from(args),
            PCWSTR::null(),
            SW_HIDE,
        )
    };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        Err("administrator approval was declined or failed".into())
    }
}

fn open_logs() {
    let dir = std::env::var_os("PROGRAMDATA")
        .map_or_else(|| "C:\\ProgramData".into(), std::path::PathBuf::from)
        .join("JonsboTH")
        .join("logs");
    // SAFETY: valid wide strings for the duration of the call.
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(dir.as_os_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn spawn_worker(
    ui: slint::Weak<AppWindow>,
    inflight: Arc<AtomicBool>,
    config_loaded: Arc<AtomicBool>,
) -> SyncSender<Job> {
    let (tx, rx) = sync_channel::<Job>(8);
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            for job in rx {
                match job {
                    Job::Poll { load_config } => {
                        let st = ipc::request(&Request::GetStatus);
                        let cfg = match (&st, load_config) {
                            (Ok(Response::Status(_)), true) => {
                                match ipc::request(&Request::GetConfig) {
                                    Ok(Response::Config(c)) => Some(c),
                                    _ => None,
                                }
                            }
                            _ => None,
                        };
                        let (view, ok) = match st {
                            Ok(Response::Status(s)) => (view::from_status(&s, now_ms()), true),
                            Ok(other) => (
                                view::from_error(&IpcError::Protocol(format!(
                                    "unexpected reply {other:?}"
                                ))),
                                false,
                            ),
                            Err(e) => (view::from_error(&e), false),
                        };
                        if cfg.is_some() {
                            config_loaded.store(true, Ordering::Relaxed);
                        }
                        if !ok {
                            config_loaded.store(false, Ordering::Relaxed);
                        }
                        let driver_missing = !driver::pawnio_installed();
                        let _ = ui.upgrade_in_event_loop(move |ui| {
                            ui.set_driver_missing(driver_missing);
                            apply_view(&ui, &view);
                            if let Some(c) = cfg {
                                apply_config(&ui, &c);
                            }
                        });
                        inflight.store(false, Ordering::Release);
                    }
                    Job::Apply(c) => {
                        let msg = match ipc::request(&Request::SetConfig { config: c }) {
                            Ok(Response::Ok) => String::new(),
                            Ok(other) => format!("unexpected reply {other:?}"),
                            Err(e) => e.to_string(),
                        };
                        let _ = ui.upgrade_in_event_loop(move |ui| {
                            ui.set_apply_error(SharedString::from(msg))
                        });
                    }
                    Job::Reconnect => {
                        let _ = ipc::request(&Request::Reconnect);
                    }
                }
            }
        })
        .expect("spawn ipc worker");
    tx
}

/// The GUI always runs elevated so service control needs no further prompts. A non-elevated
/// launch re-runs this executable through UAC and exits; declining UAC just exits.
/// (Done at run time instead of a manifest so test executables stay runnable unelevated.)
fn ensure_elevated() -> bool {
    // SAFETY: no arguments or pointers.
    if unsafe { IsUserAnAdmin() }.as_bool() {
        return true;
    }
    if let Ok(exe) = std::env::current_exe() {
        // SAFETY: all string arguments are valid wide strings that outlive the call.
        let _ = unsafe {
            ShellExecuteW(
                None,
                w!("runas"),
                &HSTRING::from(exe.as_os_str()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
    }
    false
}

fn main() -> Result<(), slint::PlatformError> {
    if !ensure_elevated() {
        return Ok(());
    }
    let ui = AppWindow::new()?;
    ui.set_version_text(format!("GUI v{}", env!("CARGO_PKG_VERSION")).into());
    let inflight = Arc::new(AtomicBool::new(false));
    let config_loaded = Arc::new(AtomicBool::new(false));
    let tx = spawn_worker(ui.as_weak(), inflight.clone(), config_loaded.clone());

    ui.on_apply({
        let (tx, w) = (tx.clone(), ui.as_weak());
        move || {
            if let Some(ui) = w.upgrade() {
                ui.set_apply_error("".into());
                let _ = tx.try_send(Job::Apply(config_from_ui(&ui)));
            }
        }
    });
    ui.on_reconnect({
        let tx = tx.clone();
        move || {
            let _ = tx.try_send(Job::Reconnect);
        }
    });
    let report = {
        let w = ui.as_weak();
        move |r: Result<(), String>| {
            if let (Err(e), Some(ui)) = (r, w.upgrade()) {
                ui.set_apply_error(e.into());
            }
        }
    };
    ui.on_autostart_toggled({
        let report = report.clone();
        move |on| {
            report(run_elevated(if on {
                "autostart on"
            } else {
                "autostart off"
            }))
        }
    });
    ui.on_restart_service({
        let report = report.clone();
        move || report(run_elevated("restart"))
    });
    ui.on_start_service(move || report(run_elevated("start")));
    ui.on_open_logs(open_logs);
    ui.on_copy_driver_command({
        let w = ui.as_weak();
        move || {
            if let Some(ui) = w.upgrade() {
                let msg = match driver::copy_to_clipboard(driver::WINGET_COMMAND) {
                    Ok(()) => "Copied.".to_owned(),
                    Err(e) => e,
                };
                ui.set_copy_status(msg.into());
            }
        }
    });
    ui.on_open_driver_site(|| driver::open_url(driver::SITE_URL));

    let timer = Timer::default();
    let poll = move || {
        if !inflight.swap(true, Ordering::AcqRel)
            && tx
                .try_send(Job::Poll {
                    load_config: !config_loaded.load(Ordering::Relaxed),
                })
                .is_err()
        {
            inflight.store(false, Ordering::Release);
        }
    };
    poll();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), poll);
    ui.run()
}
