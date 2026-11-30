//! Jonsbo TH: one resident tray app. The window, the tray icon and the display loop live in
//! this process; closing the window hides it, and Quit stops everything.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod bench;
mod chart;
mod cli;
mod console;
mod driver;
mod instance;
mod log;
mod paths;
mod power;
mod refresh;
mod runtime;
mod settings;
mod signin;
mod tray;
mod trust;
mod view;
mod writetest;

use jonsbo_th_core::config::Config;
use jonsbo_th_core::smoothing::Smoothing;
use jonsbo_th_core::source::SourceKind;
use jonsbo_th_engine::engine::Command;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use runtime::{ConfigChange, Options, Runtime, RuntimeCommand};
use settings::Theme;
use slint::{CloseRequestResponse, ComponentHandle, SharedString, Timer, TimerMode};
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use view::{Phase, StatusView};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

slint::include_modules!();

const NOTICE_TIMEOUT: Duration = Duration::from_secs(3);
/// The only link the footer can open; the UI passes no URL.
const AUTHOR_GITHUB_URL: &str = "https://github.com/mewisme";

/// Asks the sign-in controller to turn the task on or off, disabling the controls meanwhile.
type SetSignIn = dyn Fn(&AppWindow, bool);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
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

fn apply_view(ui: &AppWindow, v: &StatusView, spark: Option<&chart::Sparkline>) {
    let s = ui.global::<AppState>();
    s.set_phase(v.phase.id().into());
    s.set_pill(v.phase.pill().into());
    s.set_tone(v.tone);
    s.set_device_label(v.device_label.as_str().into());
    s.set_temp_text(v.temp_text.as_str().into());
    s.set_unit_text(v.unit.into());
    s.set_caption(v.caption.into());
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
    s.set_sensor(v.sensor.as_str().into());
    s.set_usb_ids(v.usb_ids.as_str().into());
    s.set_product(v.product.as_str().into());
    s.set_device_path(v.device_path.as_str().into());
    s.set_last_error(v.last_error.as_str().into());
    s.set_diagnostics(v.diagnostics.as_str().into());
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

fn open_folder(dir: &Path) {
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

/// The window handle clipboard calls need.
fn hwnd_of(ui: &AppWindow) -> Option<HWND> {
    match ui.window().window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}

fn copy_text(ui: &slint::Weak<AppWindow>, text: &str, done: &str) {
    let Some(win) = ui.upgrade() else { return };
    match hwnd_of(&win).ok_or_else(|| "clipboard: no window".to_owned()) {
        Ok(hwnd) => match driver::copy_to_clipboard(hwnd, text) {
            Ok(()) => notify(ui, done),
            Err(e) => notify(ui, e),
        },
        Err(e) => notify(ui, e),
    }
}

/// The app always runs elevated: the sensor driver and the display need it. A non-elevated
/// launch re-runs this executable through UAC and exits; declining UAC just exits. (Done at
/// run time instead of a manifest so test executables stay runnable unelevated.)
fn ensure_elevated(minimized: bool) -> bool {
    // SAFETY: no arguments or pointers.
    if unsafe { IsUserAnAdmin() }.as_bool() {
        return true;
    }
    // The sign-in task never asks for a password: a limited account just gets no tray icon.
    if minimized {
        return false;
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

/// Reports a startup failure: a dialog for a launch the user made, silence for the
/// sign-in launch (the log has the details when it was already open).
fn fail(minimized: bool, text: &str) -> i32 {
    ::log::error!("startup failed: {text}");
    if !minimized {
        // SAFETY: valid wide strings for the duration of the call.
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(text),
                w!("Jonsbo TH"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    1
}

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mode = match cli::parse(&args) {
        Ok(m) => m,
        Err(e) => {
            console::attach();
            eprintln!("error: {e}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    let code = match mode {
        cli::Mode::App { minimized, mock } => run_app(minimized, mock),
        other => {
            console::attach();
            cli::run_diagnostic(&other)
        }
    };
    std::process::exit(code);
}

fn run_app(minimized: bool, mock: Option<cli::Mock>) -> i32 {
    let is_mock = mock.is_some();
    if !is_mock && !ensure_elevated(minimized) {
        return 0;
    }
    let kind = if is_mock {
        instance::Kind::Mock
    } else {
        instance::Kind::Production
    };
    let primary = match instance::acquire(kind, !minimized) {
        instance::Acquired::Primary(p) => Rc::new(p),
        // The running app was asked to show its window.
        instance::Acquired::AlreadyRunning => return 0,
        instance::Acquired::Busy => {
            return if minimized {
                0
            } else {
                fail(
                    minimized,
                    "Jonsbo TH is already running in another session, or the previous service is still running.",
                )
            };
        }
        instance::Acquired::Error(e) => return fail(minimized, &e),
    };
    let paths = match &mock {
        Some(m) => paths::mock(&m.data_dir),
        None => paths::production(),
    };
    let paths = match paths {
        Ok(p) => Arc::new(p),
        Err(e) => return fail(minimized, &format!("Cannot use the data folder: {e}")),
    };
    log::init(&paths.logs, false);
    ::log::info!(
        "jonsbo-th {} starting{}",
        env!("CARGO_PKG_VERSION"),
        if is_mock { " (dry run)" } else { "" }
    );
    let options = Options {
        mock_temp: mock.as_ref().map(|m| m.temp),
        dry_run: is_mock,
    };
    let runtime = match Runtime::start(paths.clone(), &options) {
        Ok(r) => Rc::new(RefCell::new(r)),
        Err(e) => return fail(minimized, &e),
    };
    let power = power::Subscription::register(runtime.borrow().sender());
    let power_note = match &power {
        Ok(_) => "registered".to_owned(),
        Err(e) => {
            ::log::warn!("{e}");
            format!("not registered ({e}); the display still reconnects by itself")
        }
    };
    let result = run_window(minimized, is_mock, &paths, &primary, &runtime, &power_note);
    // Stop in this order: no more sleep/wake events, then the display loop (which releases
    // the hardware), and only then give up the machine-wide display lock held by `primary`.
    drop(power);
    runtime.borrow_mut().shutdown();
    ::log::info!("jonsbo-th stopped");
    match result {
        Ok(()) => 0,
        Err(e) => fail(minimized, &format!("Cannot open the window: {e}")),
    }
}

fn run_window(
    minimized: bool,
    is_mock: bool,
    paths: &Arc<paths::DataPaths>,
    primary: &Rc<instance::Primary>,
    runtime: &Rc<RefCell<Runtime>>,
    power_note: &str,
) -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let state = ui.global::<AppState>();
    state.set_version_text(format!("v{}", env!("CARGO_PKG_VERSION")).into());
    state.set_gauge_track(chart::gauge_arc(1.0).into());
    state.set_driver_command(driver::WINGET_COMMAND.into());
    let prefs = Rc::new(RefCell::new(settings::load_from(&paths.theme)));
    state.set_theme_index(prefs.borrow().theme.index());

    state.on_smoothing_changed({
        let runtime = runtime.clone();
        move |i| {
            runtime
                .borrow()
                .send(RuntimeCommand::Change(ConfigChange::Smoothing(
                    smoothing_from_index(i),
                )));
        }
    });
    state.on_refresh_changed({
        let runtime = runtime.clone();
        move |i| {
            if let Some(ms) = refresh::from_index(i) {
                runtime
                    .borrow()
                    .send(RuntimeCommand::Change(ConfigChange::SampleMs(ms)));
            }
        }
    });
    state.on_theme_changed({
        let (w, prefs, path) = (ui.as_weak(), prefs.clone(), paths.theme.clone());
        move |i| {
            let mut p = prefs.borrow_mut();
            p.theme = Theme::from_index(i);
            if let Err(e) = settings::save_to(&path, &p) {
                notify(&w, format!("Could not save the theme: {e}"));
            }
        }
    });

    // Sign-in startup: every Task Scheduler request goes through one controller thread. Not
    // offered in a dry run, which must never touch the machine-wide task.
    let signin_ctl: Rc<RefCell<Option<signin::Controller>>> = Rc::new(RefCell::new(None));
    if !is_mock {
        let weak = ui.as_weak();
        match signin::Controller::start(move |outcome| {
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let s = ui.global::<AppState>();
                s.set_signin_busy(false);
                if let Some(on) = outcome.enabled {
                    s.set_open_at_signin(on);
                }
                if let Some(n) = outcome.notice {
                    notify(&ui.as_weak(), n);
                }
            });
        }) {
            Ok(c) => {
                c.query();
                *signin_ctl.borrow_mut() = Some(c);
                state.set_signin_available(true);
            }
            Err(e) => ::log::warn!("sign-in controller: {e}"),
        }
    }
    let set_signin: Rc<SetSignIn> = Rc::new({
        let ctl = signin_ctl.clone();
        move |ui, on| {
            if let Some(c) = ctl.borrow().as_ref() {
                ui.global::<AppState>().set_signin_busy(true);
                c.set(on);
            }
        }
    });
    state.on_open_at_signin_toggled({
        let (w, set_signin) = (ui.as_weak(), set_signin.clone());
        move |on| {
            if let Some(ui) = w.upgrade() {
                set_signin(&ui, on);
            }
        }
    });

    state.on_reconnect({
        let runtime = runtime.clone();
        move || {
            runtime
                .borrow()
                .send(RuntimeCommand::Engine(Command::Reconnect));
        }
    });
    state.on_open_logs({
        let logs = paths.logs.clone();
        move || open_folder(&logs)
    });
    state.on_copy_diagnostics({
        let w = ui.as_weak();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let text = ui.global::<AppState>().get_diagnostics();
            copy_text(&w, &text, "Diagnostics copied.");
        }
    });
    state.on_copy_driver_command({
        let w = ui.as_weak();
        move || copy_text(&w, driver::WINGET_COMMAND, "Copied.")
    });
    state.on_open_driver_site(|| driver::open_url(driver::SITE_URL));
    state.on_open_github(|| driver::open_url(AUTHOR_GITHUB_URL));

    let tray = Rc::new(RefCell::new(match tray::Tray::new() {
        Ok(t) => Some(t),
        Err(e) => {
            ::log::warn!("tray unavailable: {e}");
            None
        }
    }));
    // Closing the window hides it to the tray; without a tray there is nothing to come back
    // to, so closing quits.
    ui.window().on_close_requested({
        let has_tray = tray.borrow().is_some();
        move || {
            if !has_tray {
                let _ = slint::quit_event_loop();
            }
            CloseRequestResponse::HideWindow
        }
    });

    let tray_timer = Timer::default();
    tray_timer.start(TimerMode::Repeated, Duration::from_millis(250), {
        let (ui_weak, tray, runtime, primary, ctl, logs) = (
            ui.as_weak(),
            tray.clone(),
            runtime.clone(),
            primary.clone(),
            signin_ctl.clone(),
            paths.logs.clone(),
        );
        let mut tick = 0u32;
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if primary.show_requested() {
                show_window(&ui, ctl.borrow().as_ref());
            }
            let mut guard = tray.borrow_mut();
            let Some(t) = guard.as_mut() else { return };
            for action in t.poll() {
                match action {
                    tray::Action::Open => show_window(&ui, ctl.borrow().as_ref()),
                    tray::Action::Reconnect => runtime
                        .borrow()
                        .send(RuntimeCommand::Engine(Command::Reconnect)),
                    tray::Action::ToggleSignIn => {
                        let on = !ui.global::<AppState>().get_open_at_signin();
                        set_signin(&ui, on);
                    }
                    tray::Action::OpenLogs => open_folder(&logs),
                    tray::Action::Quit => {
                        let _ = slint::quit_event_loop();
                    }
                }
            }
            tick = tick.wrapping_add(1);
            if tick % 4 == 1 {
                t.update(tray_shown(&ui));
            }
        }
    });

    let poll_timer = Timer::default();
    let mut poll = {
        let (ui_weak, runtime) = (ui.as_weak(), runtime.clone());
        let power_note = power_note.to_owned();
        let mut history = chart::History::default();
        let mut history_kind = SourceKind::default();
        let mut synced: Option<Config> = None;
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let (status, config) = runtime.borrow().snapshot();
            let driver_ok = is_mock || driver::pawnio_installed();
            let mut view = view::build(&status, config.error.as_deref(), driver_ok, now_ms());
            view.diagnostics
                .push_str(&format!("Power notifications: {}\n", ascii(&power_note)));
            if view.kind != history_kind {
                // Values of different units must never share a chart.
                history.clear();
                history_kind = view.kind;
            }
            match (view.phase, view.value) {
                (Phase::Working, Some(t)) => history.push(t),
                (Phase::Working | Phase::Loading | Phase::WaitingDisplay, _) => {}
                _ => history.clear(),
            }
            let spark = history.sparkline(view.unit);
            apply_view(&ui, &view, spark.as_ref());
            // Controls follow what is actually applied, also after a save that failed.
            if let Some(e) = &config.save_failure {
                notify(&ui_weak, format!("Could not save: {e}"));
            }
            if synced.as_ref() != Some(&config.applied) || config.save_failure.is_some() {
                let s = ui.global::<AppState>();
                s.set_smoothing_index(smoothing_index(config.applied.smoothing));
                s.set_refresh_index(refresh::index_of(config.applied.sample_ms));
                synced = Some(config.applied);
            }
        }
    };
    poll();
    poll_timer.start(TimerMode::Repeated, Duration::from_secs(1), poll);
    // Started by the sign-in task: stay in the tray (unless there is no tray to find us in).
    if !(minimized && tray.borrow().is_some()) {
        ui.show()?;
    }
    let result = slint::run_event_loop_until_quit();
    // Remove the icon now so no ghost icon is left in the notification area.
    tray.borrow_mut().take();
    tray_timer.stop();
    poll_timer.stop();
    if let Some(mut c) = signin_ctl.borrow_mut().take() {
        c.shutdown();
    }
    result
}

fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect()
}

fn show_window(ui: &AppWindow, signin: Option<&signin::Controller>) {
    let _ = ui.show();
    ui.window().set_minimized(false);
    if let Some(c) = signin {
        c.query();
    }
}

/// What the tray should currently display, read from the UI state.
fn tray_shown(ui: &AppWindow) -> tray::Shown {
    let s = ui.global::<AppState>();
    let text = s.get_temp_text();
    let value = text
        .parse::<f32>()
        .ok()
        .map(|v| v.round().clamp(0.0, 255.0) as u8);
    let reading = format!("{}: {}{}", s.get_caption(), text, s.get_unit_text());
    let pill = s.get_pill().to_string();
    tray::Shown {
        value,
        band: s.get_band(),
        tooltip: format!(
            "Jonsbo TH - {}",
            if value.is_some() { &reading } else { &pill }
        ),
        status_line: if value.is_some() { reading } else { pill },
        sign_in: s.get_open_at_signin(),
        sign_in_enabled: s.get_signin_available() && !s.get_signin_busy(),
    }
}
