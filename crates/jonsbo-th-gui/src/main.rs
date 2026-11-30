//! Jonsbo TH GUI: a single status window. Talks to the service over the named pipe; closing
//! the window exits this process only. The process runs elevated so it can start, stop and
//! reconfigure the service through `jonsbo-th-service.exe`.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod chart;
mod driver;
mod refresh;
mod settings;
mod view;

use jonsbo_th_core::config::Config;
use jonsbo_th_core::ipc::{self, IpcError, Request, Response, RuntimeStatus};
use jonsbo_th_core::smoothing::Smoothing;
use settings::Theme;
use slint::{ComponentHandle, SharedString, Timer, TimerMode};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use view::{Phase, StatusView};
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

slint::include_modules!();

/// How long a toggled autostart switch ignores the (stale) value reported by the service.
const AUTOSTART_HOLD: Duration = Duration::from_secs(4);
const NOTICE_TIMEOUT: Duration = Duration::from_secs(3);
/// The service config is re-read every this many one-second polls.
const CONFIG_REFRESH_POLLS: u32 = 5;
/// The only link the footer can open; the UI passes no URL.
const AUTHOR_GITHUB_URL: &str = "https://github.com/mewisme";

enum Job {
    Poll,
    Change(Change),
    Reconnect,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// A setting edited in the window; everything else in the config is sent back untouched.
#[derive(Clone, Copy)]
enum Change {
    Smoothing(Smoothing),
    SampleMs(u32),
}

impl Change {
    fn apply(self, c: Config) -> Config {
        match self {
            Self::Smoothing(smoothing) => Config { smoothing, ..c },
            Self::SampleMs(sample_ms) => Config { sample_ms, ..c },
        }
    }
}

fn smoothing_index(s: Smoothing) -> i32 {
    match s {
        Smoothing::Off => 0,
        Smoothing::Light => 1,
        Smoothing::Medium => 2,
    }
}

fn smoothing_from_index(i: i32) -> Smoothing {
    match i {
        1 => Smoothing::Light,
        2 => Smoothing::Medium,
        _ => Smoothing::Off,
    }
}

fn apply_view(
    ui: &AppWindow,
    v: &StatusView,
    spark: Option<&chart::Sparkline>,
    keep_autostart: bool,
) {
    let s = ui.global::<AppState>();
    s.set_phase(v.phase.id().into());
    s.set_pill(v.phase.pill().into());
    s.set_tone(v.tone);
    s.set_reachable(v.reachable);
    s.set_device_label(v.device_label.as_str().into());
    s.set_temp_text(v.temp_text.as_str().into());
    s.set_band(v.band);
    s.set_gauge_value(chart::gauge_arc(v.gauge_fraction).into());
    s.set_display_text(v.display_text.as_str().into());
    s.set_updated_text(v.updated_text.as_str().into());
    s.set_chart_commands(spark.map_or_else(SharedString::new, |p| p.commands.as_str().into()));
    s.set_chart_range(spark.map_or_else(SharedString::new, |p| p.range.as_str().into()));
    s.set_chart_span(spark.map_or_else(SharedString::new, |p| p.span.as_str().into()));
    s.set_problem_title(v.problem_title.as_str().into());
    s.set_problem_body(v.problem_body.as_str().into());
    s.set_problem_steps(v.problem_steps.as_str().into());
    s.set_service_state(v.service_state.as_str().into());
    s.set_sensor(v.sensor.as_str().into());
    s.set_usb_ids(v.usb_ids.as_str().into());
    s.set_product(v.product.as_str().into());
    s.set_device_path(v.device_path.as_str().into());
    s.set_last_error(v.last_error.as_str().into());
    s.set_diagnostics(v.diagnostics.as_str().into());
    if !keep_autostart {
        s.set_autostart(v.autostart);
    }
}

/// Shows `text` in the notice line and clears it after a few seconds.
fn notify(ui: &slint::Weak<AppWindow>, text: impl Into<SharedString>) {
    let Some(ui) = ui.upgrade() else { return };
    ui.global::<AppState>().set_notice(text.into());
    let weak = ui.as_weak();
    Timer::single_shot(NOTICE_TIMEOUT, move || {
        if let Some(ui) = weak.upgrade() {
            ui.global::<AppState>().set_notice(SharedString::new());
        }
    });
}

/// Runs `jonsbo-th-service.exe <args>` elevated. This process is already elevated, so Windows
/// does not prompt again. Does not wait.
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

fn status_of(reply: Result<Response, IpcError>) -> Result<RuntimeStatus, IpcError> {
    match reply {
        Ok(Response::Status(s)) => Ok(s),
        Ok(other) => Err(IpcError::Protocol(format!("unexpected reply {other:?}"))),
        Err(e) => Err(e),
    }
}

/// Owns everything that talks to the service: polling, the cached config and the history.
fn spawn_worker(
    ui: slint::Weak<AppWindow>,
    inflight: Arc<AtomicBool>,
    autostart_hold_until: Arc<AtomicU64>,
) -> SyncSender<Job> {
    let (tx, rx) = sync_channel::<Job>(8);
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            // The service's config as last read.
            let mut config: Option<Config> = None;
            let mut history = chart::History::default();
            let mut polls = 0u32;
            for job in rx {
                match job {
                    Job::Poll => {
                        let status = status_of(ipc::request(&Request::GetStatus));
                        let mut synced = None;
                        polls = polls.wrapping_add(1);
                        match &status {
                            // Read on connect, then every few polls so changes made elsewhere
                            // (another client, an edited config.toml) show up in the controls.
                            Ok(_) if config.is_none() || polls % CONFIG_REFRESH_POLLS == 0 => {
                                if let Ok(Response::Config(c)) = ipc::request(&Request::GetConfig)
                                    && config.as_ref() != Some(&c)
                                {
                                    synced = Some((c.smoothing, c.sample_ms));
                                    config = Some(c);
                                }
                            }
                            Ok(_) => {}
                            Err(_) => config = None,
                        }
                        let view = view::build(&status, driver::pawnio_installed(), now_ms());
                        match (view.phase, view.temp_c) {
                            (Phase::Working, Some(t)) => history.push(t),
                            (Phase::Working | Phase::Loading | Phase::WaitingDisplay, _) => {}
                            _ => history.clear(),
                        }
                        let spark = history.sparkline();
                        let hold = autostart_hold_until.load(Ordering::Relaxed) > now_ms();
                        let _ = ui.upgrade_in_event_loop(move |ui| {
                            apply_view(&ui, &view, spark.as_ref(), hold);
                            if let Some((smoothing, sample_ms)) = synced {
                                let s = ui.global::<AppState>();
                                s.set_smoothing_index(smoothing_index(smoothing));
                                s.set_refresh_index(refresh::index_of(sample_ms));
                            }
                        });
                        inflight.store(false, Ordering::Release);
                    }
                    Job::Change(change) => {
                        let current = match config.clone() {
                            Some(c) => Some(c),
                            None => match ipc::request(&Request::GetConfig) {
                                Ok(Response::Config(c)) => Some(c),
                                _ => None,
                            },
                        };
                        let result = match current {
                            Some(c) => {
                                let next = change.apply(c);
                                match ipc::request(&Request::SetConfig {
                                    config: next.clone(),
                                }) {
                                    Ok(Response::Ok) => {
                                        config = Some(next);
                                        Ok(())
                                    }
                                    Ok(other) => Err(format!("unexpected reply {other:?}")),
                                    Err(e) => Err(e.to_string()),
                                }
                            }
                            None => Err("cannot read the service configuration".into()),
                        };
                        if let Err(msg) = result {
                            // Re-read on the next poll so the control shows the real value.
                            config = None;
                            let ui = ui.clone();
                            let _ = ui.clone().upgrade_in_event_loop(move |_| {
                                notify(&ui, format!("Could not save: {msg}"));
                            });
                        }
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
/// (Done at run time instead of a manifest so test executables stay runnable unelevated;
/// `JONSBO_TH_GUI_NO_ELEVATE` skips it for development.)
fn ensure_elevated() -> bool {
    // SAFETY: no arguments or pointers.
    if std::env::var_os("JONSBO_TH_GUI_NO_ELEVATE").is_some()
        || unsafe { IsUserAnAdmin() }.as_bool()
    {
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
    let state = ui.global::<AppState>();
    state.set_version_text(format!("v{}", env!("CARGO_PKG_VERSION")).into());
    state.set_gauge_track(chart::gauge_arc(1.0).into());
    state.set_driver_command(driver::WINGET_COMMAND.into());
    let mut prefs = settings::load();
    state.set_theme_index(prefs.theme.index());

    let inflight = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicU64::new(0));
    let tx = spawn_worker(ui.as_weak(), inflight.clone(), hold.clone());

    state.on_smoothing_changed({
        let tx = tx.clone();
        move |i| {
            let _ = tx.try_send(Job::Change(Change::Smoothing(smoothing_from_index(i))));
        }
    });
    state.on_refresh_changed({
        let tx = tx.clone();
        move |i| {
            if let Some(ms) = refresh::from_index(i) {
                let _ = tx.try_send(Job::Change(Change::SampleMs(ms)));
            }
        }
    });
    state.on_theme_changed({
        let w = ui.as_weak();
        move |i| {
            prefs.theme = Theme::from_index(i);
            if let Err(e) = settings::save(&prefs) {
                notify(&w, format!("Could not save the theme: {e}"));
            }
        }
    });
    state.on_autostart_toggled({
        let (w, hold) = (ui.as_weak(), hold.clone());
        move |on| {
            hold.store(
                now_ms() + AUTOSTART_HOLD.as_millis() as u64,
                Ordering::Relaxed,
            );
            if let Err(e) = run_elevated(if on { "autostart on" } else { "autostart off" }) {
                hold.store(0, Ordering::Relaxed);
                notify(&w, e);
            }
        }
    });
    state.on_start_service({
        let w = ui.as_weak();
        move || {
            if let Err(e) = run_elevated("start") {
                notify(&w, e);
            }
        }
    });
    state.on_restart_service({
        let w = ui.as_weak();
        move || match run_elevated("restart") {
            Ok(()) => notify(&w, "Restarting the service..."),
            Err(e) => notify(&w, e),
        }
    });
    state.on_reconnect({
        let tx = tx.clone();
        move || {
            let _ = tx.try_send(Job::Reconnect);
        }
    });
    state.on_open_logs(open_logs);
    state.on_copy_diagnostics({
        let w = ui.as_weak();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let text = ui.global::<AppState>().get_diagnostics();
            match driver::copy_to_clipboard(&text) {
                Ok(()) => notify(&w, "Diagnostics copied."),
                Err(e) => notify(&w, e),
            }
        }
    });
    state.on_copy_driver_command({
        let w = ui.as_weak();
        move || match driver::copy_to_clipboard(driver::WINGET_COMMAND) {
            Ok(()) => notify(&w, "Copied."),
            Err(e) => notify(&w, e),
        }
    });
    state.on_open_driver_site(|| driver::open_url(driver::SITE_URL));
    state.on_open_github(|| driver::open_url(AUTHOR_GITHUB_URL));

    let timer = Timer::default();
    let poll = move || {
        if !inflight.swap(true, Ordering::AcqRel) && tx.try_send(Job::Poll).is_err() {
            inflight.store(false, Ordering::Release);
        }
    };
    poll();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), poll);
    ui.run()
}
