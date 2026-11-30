//! Pure mapping from service replies (and driver presence) to what the window shows.
//! Everything the UI needs is decided here so it can be unit-tested.

use crate::chart;
use jonsbo_th_core::ipc::{IpcError, RuntimeStatus};
use jonsbo_th_core::source::SourceKind;

/// The single state the window is in. It decides the status pill, the main panel and
/// which settings are usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No answer yet, or a transient condition (service busy, first sensor read pending).
    Loading,
    Working,
    WaitingDisplay,
    SensorProblem,
    DriverMissing,
    ServiceStopped,
    ServiceError,
}

impl Phase {
    /// Identifier used by the UI.
    pub fn id(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Working => "working",
            Self::WaitingDisplay => "waiting",
            Self::SensorProblem => "sensor",
            Self::DriverMissing => "driver",
            Self::ServiceStopped => "stopped",
            Self::ServiceError => "error",
        }
    }

    pub fn pill(self) -> &'static str {
        match self {
            Self::Loading => "Connecting...",
            Self::Working => "Working",
            Self::WaitingDisplay => "Waiting for display",
            Self::SensorProblem => "Sensor problem",
            Self::DriverMissing => "Driver missing",
            Self::ServiceStopped => "Service stopped",
            Self::ServiceError => "Service error",
        }
    }
}

/// Colour tone of the status pill: 0 ok, 1 warning, 2 error, 3 neutral.
fn tone(p: Phase) -> i32 {
    match p {
        Phase::Working => 0,
        Phase::WaitingDisplay => 1,
        Phase::SensorProblem
        | Phase::DriverMissing
        | Phase::ServiceStopped
        | Phase::ServiceError => 2,
        Phase::Loading => 3,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatusView {
    pub phase: Phase,
    pub tone: i32,
    /// The service answered (settings that talk to it are usable).
    pub reachable: bool,
    pub device_label: String,
    /// Big number without unit, `--` when there is no reading.
    pub temp_text: String,
    /// What is shown and the unit of `value`.
    pub kind: SourceKind,
    pub unit: &'static str,
    pub caption: &'static str,
    pub value: Option<f32>,
    pub gauge_fraction: f32,
    /// Colour band of the gauge: 0 normal, 1 warm, 2 hot, 3 inactive.
    pub band: i32,
    pub display_text: String,
    pub updated_text: String,
    pub problem_title: String,
    pub problem_body: String,
    pub problem_steps: String,
    pub service_state: String,
    pub sensor: String,
    pub usb_ids: String,
    pub product: String,
    pub device_path: String,
    pub last_error: String,
    pub autostart: bool,
    /// Plain-ASCII report the user can paste into a bug report.
    pub diagnostics: String,
}

/// Turns a raw sensor error into an actionable message.
pub fn actionable(error: &str) -> String {
    if error.contains("PawnIO driver") {
        format!("{error}. Install it with: winget install namazso.PawnIO")
    } else if error.contains("access to PawnIO denied") {
        format!(
            "{error}. The service must run as LocalSystem; reinstall it from an elevated terminal."
        )
    } else if error.contains("does not support") {
        format!("{error}. This build supports Intel CPUs only.")
    } else {
        error.to_owned()
    }
}

fn age(ms: Option<u64>, now_ms: u64) -> String {
    match ms {
        None => "never".into(),
        Some(t) => {
            let s = now_ms.saturating_sub(t) / 1000;
            if s == 0 {
                "just now".into()
            } else {
                format!("{s} s ago")
            }
        }
    }
}

fn steps(items: &[&str]) -> String {
    items
        .iter()
        .map(|s| format!("\u{2022} {s}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect()
}

fn base(phase: Phase) -> StatusView {
    let dash = || "--".to_string();
    StatusView {
        phase,
        tone: tone(phase),
        reachable: false,
        device_label: "No display".into(),
        temp_text: dash(),
        kind: SourceKind::default(),
        unit: SourceKind::default().unit().symbol(),
        caption: SourceKind::default().caption(),
        value: None,
        gauge_fraction: 0.0,
        band: 3,
        display_text: String::new(),
        updated_text: dash(),
        problem_title: String::new(),
        problem_body: String::new(),
        problem_steps: String::new(),
        service_state: "Not reachable".into(),
        sensor: dash(),
        usb_ids: dash(),
        product: dash(),
        device_path: dash(),
        last_error: "none".into(),
        autostart: false,
        diagnostics: String::new(),
    }
}

fn with_diagnostics(mut v: StatusView, driver_installed: bool) -> StatusView {
    let text = format!(
        "Jonsbo TH diagnostics\nGUI version: {}\nStatus: {}\nService: {}\nPawnIO driver: {}\nShowing: {}\nSource: {}\nDevice IDs: {}\nProduct: {}\nDevice path: {}\nLast update: {}\nLast error: {}\n",
        env!("CARGO_PKG_VERSION"),
        v.phase.pill(),
        v.service_state,
        if driver_installed {
            "installed"
        } else {
            "missing"
        },
        v.kind.label(),
        v.sensor,
        v.usb_ids,
        v.product,
        v.device_path,
        v.updated_text,
        v.last_error,
    );
    v.diagnostics = ascii(&text);
    v
}

/// Builds the view for one poll. `driver_installed` comes from the registry, so a missing
/// driver is reported even while the service is stopped.
pub fn build(
    result: &Result<RuntimeStatus, IpcError>,
    driver_installed: bool,
    now_ms: u64,
) -> StatusView {
    let v = match result {
        Err(e) => from_error(e, driver_installed),
        Ok(s) => from_status(s, driver_installed, now_ms),
    };
    with_diagnostics(v, driver_installed)
}

fn from_error(e: &IpcError, driver_installed: bool) -> StatusView {
    if !driver_installed {
        return driver_missing(base(Phase::DriverMissing));
    }
    match e {
        IpcError::Unavailable => {
            let mut v = base(Phase::ServiceStopped);
            v.problem_title = "The service is not running".into();
            v.problem_body =
                "Jonsbo TH reads and sends the temperature from a background service.".into();
            v.problem_steps =
                steps(&["If it was never installed, run the Jonsbo TH installer again."]);
            v
        }
        IpcError::Busy => base(Phase::Loading),
        IpcError::Remote { code, message } if code == "version" => {
            let mut v = base(Phase::ServiceError);
            v.problem_title = "Version mismatch".into();
            v.problem_body =
                format!("{message}. Update the service and this app to the same release.");
            v
        }
        other => {
            let mut v = base(Phase::ServiceError);
            v.problem_title = "Cannot talk to the service".into();
            v.problem_body = other.to_string();
            v
        }
    }
}

fn driver_missing(mut v: StatusView) -> StatusView {
    v.problem_title = "PawnIO driver required".into();
    v
}

fn from_status(s: &RuntimeStatus, driver_installed: bool, now_ms: u64) -> StatusView {
    let dash = || "--".to_string();
    let last_error = s.last_error.as_deref().map(actionable);
    let config_note = s
        .config_error
        .as_ref()
        .map(|e| format!("config: {e} (running with defaults)"));
    let phase = if !driver_installed {
        Phase::DriverMissing
    } else if !s.source_ok && s.last_error.is_none() {
        Phase::Loading
    } else if !s.source_ok {
        Phase::SensorProblem
    } else if !s.connected {
        Phase::WaitingDisplay
    } else if s.value.is_none() {
        Phase::Loading
    } else {
        Phase::Working
    };
    let mut v = base(phase);
    v.reachable = true;
    v.autostart = s.autostart;
    v.service_state = format!("Running (v{})", s.service_version);
    v.kind = s.source;
    v.unit = s.source.unit().symbol();
    v.caption = s.source.caption();
    v.sensor = s.source_name.clone();
    v.updated_text = age(s.last_update_unix_ms, now_ms);
    v.last_error = [last_error.clone(), config_note]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("; ");
    if v.last_error.is_empty() {
        v.last_error = "none".into();
    }
    if let Some(d) = &s.device {
        v.usb_ids = format!("{:04X}:{:04X}", d.vid, d.pid);
        v.product = d.product.clone().unwrap_or_else(dash);
        v.device_path = d.path.clone();
    }
    v.device_label = if s.connected {
        s.device.as_ref().map_or_else(
            || "Display connected".into(),
            |d| format!("{} connected", d.name),
        )
    } else {
        "No display".into()
    };
    if let (Some(t), true) = (s.value, s.source_ok) {
        v.value = Some(t);
        v.temp_text = format!("{t:.0}");
        v.gauge_fraction = chart::gauge_fraction(t, s.source.gauge_max());
        v.band = s.source.band(t);
        if s.connected {
            // The protocol saturates at 99.
            v.display_text = format!("Display shows {:.0} {}", t.min(99.0), v.unit);
        }
    }
    match phase {
        Phase::DriverMissing => v = driver_missing(v),
        Phase::SensorProblem => {
            v.problem_title = "Cannot read the CPU temperature".into();
            v.problem_body = last_error.unwrap_or_default();
        }
        Phase::WaitingDisplay => {
            v.problem_title = "Waiting for the display".into();
            v.problem_body = "The temperature is being read, but no display was found.".into();
            v.problem_steps = steps(&[
                "Check the USB header cable.",
                "Close the official Jonsbo PC Monitor app.",
            ]);
        }
        _ => {}
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use jonsbo_th_core::ipc::DeviceSummary;

    fn status() -> RuntimeStatus {
        RuntimeStatus {
            service_version: "0.1.0".into(),
            device: Some(DeviceSummary {
                name: "Jonsbo TH-240/TH-360".into(),
                vid: 0x5131,
                pid: 0x2007,
                product: Some("FBB".into()),
                path: "p".into(),
            }),
            connected: true,
            source: SourceKind::CpuTemp,
            value: Some(47.0),
            source_name: "PawnIO IntelMSR (CPU Package)".into(),
            source_ok: true,
            last_update_unix_ms: Some(10_000),
            last_error: None,
            config_error: None,
            autostart: true,
        }
    }

    fn phase(r: Result<RuntimeStatus, IpcError>, driver: bool) -> Phase {
        build(&r, driver, 0).phase
    }

    #[test]
    fn healthy_status_shows_the_reading_and_what_the_display_shows() {
        let v = build(&Ok(status()), true, 12_000);
        assert_eq!(v.phase, Phase::Working);
        assert_eq!(v.temp_text, "47");
        assert_eq!(v.band, 0);
        assert!((v.gauge_fraction - 0.47).abs() < 1e-6);
        assert_eq!(v.display_text, "Display shows 47 \u{b0}C");
        assert_eq!(v.updated_text, "2 s ago");
        assert_eq!(v.usb_ids, "5131:2007");
        assert_eq!(v.last_error, "none");
        assert!(v.reachable && v.autostart);
    }

    #[test]
    fn display_text_saturates_at_the_protocol_limit() {
        let mut s = status();
        s.value = Some(104.0);
        let v = build(&Ok(s), true, 0);
        assert_eq!(v.display_text, "Display shows 99 \u{b0}C");
        assert_eq!(v.band, 2);
        assert_eq!(v.gauge_fraction, 1.0);
    }

    #[test]
    fn each_condition_maps_to_one_phase() {
        let mut waiting = status();
        waiting.connected = false;
        waiting.device = None;
        let mut sensor = status();
        sensor.source_ok = false;
        sensor.value = None;
        sensor.last_error = Some("access to PawnIO denied".into());
        let mut starting = status();
        starting.source_ok = false;
        starting.value = None;
        let mut no_reading = status();
        no_reading.value = None;
        assert_eq!(phase(Ok(status()), true), Phase::Working);
        assert_eq!(phase(Ok(waiting), true), Phase::WaitingDisplay);
        assert_eq!(phase(Ok(sensor), true), Phase::SensorProblem);
        assert_eq!(phase(Ok(starting), true), Phase::Loading);
        assert_eq!(phase(Ok(no_reading), true), Phase::Loading);
        assert_eq!(
            phase(Err(IpcError::Unavailable), true),
            Phase::ServiceStopped
        );
        assert_eq!(phase(Err(IpcError::Busy), true), Phase::Loading);
        assert_eq!(
            phase(Err(IpcError::Protocol("x".into())), true),
            Phase::ServiceError
        );
    }

    #[test]
    fn missing_driver_wins_even_when_the_service_is_stopped() {
        assert_eq!(phase(Ok(status()), false), Phase::DriverMissing);
        assert_eq!(
            phase(Err(IpcError::Unavailable), false),
            Phase::DriverMissing
        );
    }

    #[test]
    fn no_reading_is_a_dash_never_zero() {
        let mut s = status();
        s.value = None;
        s.source_ok = false;
        s.last_error = Some("PawnIO driver not installed or not running".into());
        let v = build(&Ok(s), true, 0);
        assert_eq!(v.temp_text, "--");
        assert_eq!(v.band, 3);
        assert_eq!(v.gauge_fraction, 0.0);
        assert!(v.problem_body.contains("winget install namazso.PawnIO"));
    }

    #[test]
    fn waiting_for_display_gives_a_checklist_but_keeps_the_reading() {
        let mut s = status();
        s.connected = false;
        s.device = None;
        let v = build(&Ok(s), true, 0);
        assert_eq!(v.temp_text, "47");
        assert!(v.problem_steps.contains("USB header cable"));
        assert!(v.display_text.is_empty());
        assert_eq!(v.device_label, "No display");
    }

    #[test]
    fn version_mismatch_is_named() {
        let v = build(
            &Err(IpcError::Remote {
                code: "version".into(),
                message: "x".into(),
            }),
            true,
            0,
        );
        assert_eq!(v.problem_title, "Version mismatch");
        assert!(!v.reachable);
    }

    #[test]
    fn diagnostics_are_plain_ascii_and_name_the_state() {
        let mut s = status();
        s.last_error = Some("bad \u{b0} value".into());
        let v = build(&Ok(s), true, 0);
        assert!(v.diagnostics.is_ascii());
        assert!(v.diagnostics.contains("Status: Working"));
        assert!(v.diagnostics.contains("PawnIO driver: installed"));
        assert!(v.diagnostics.contains("bad ? value"));
    }
}
