//! Pure mapping from the engine's status (and driver presence) to what the window shows.
//! Everything the UI needs is decided here so it can be unit-tested.

use crate::chart;
use jonsbo_th_core::source::SourceKind;
use jonsbo_th_engine::engine::EngineStatus;

/// The single state the window is in. It decides the status pill, the main panel and
/// which settings are usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// A transient condition (first sensor read pending).
    Loading,
    Working,
    WaitingDisplay,
    SensorProblem,
    DriverMissing,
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
        }
    }

    pub fn pill(self) -> &'static str {
        match self {
            Self::Loading => "Connecting...",
            Self::Working => "Working",
            Self::WaitingDisplay => "Waiting for display",
            Self::SensorProblem => "Sensor problem",
            Self::DriverMissing => "Driver missing",
        }
    }
}

/// Colour tone of the status pill: 0 ok, 1 warning, 2 error, 3 neutral.
fn tone(p: Phase) -> i32 {
    match p {
        Phase::Working => 0,
        Phase::WaitingDisplay => 1,
        Phase::SensorProblem | Phase::DriverMissing => 2,
        Phase::Loading => 3,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatusView {
    pub phase: Phase,
    pub tone: i32,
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
    pub sensor: String,
    pub usb_ids: String,
    pub product: String,
    pub device_path: String,
    pub last_error: String,
    /// Plain-ASCII report the user can paste into a bug report.
    pub diagnostics: String,
}

/// Turns a raw sensor error into an actionable message.
pub fn actionable(error: &str) -> String {
    if error.contains("PawnIO driver") {
        format!("{error}. Install it with: winget install namazso.PawnIO")
    } else if error.contains("access to PawnIO denied") {
        format!("{error}. Quit Jonsbo TH and open it again as Administrator.")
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

fn with_diagnostics(mut v: StatusView, driver_installed: bool) -> StatusView {
    let text = format!(
        "Jonsbo TH diagnostics\nVersion: {}\nStatus: {}\nPawnIO driver: {}\nShowing: {}\nSource: {}\nDevice IDs: {}\nProduct: {}\nDevice path: {}\nLast update: {}\nLast error: {}\n",
        env!("CARGO_PKG_VERSION"),
        v.phase.pill(),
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

/// Builds the view for one poll. `driver_installed` comes from the registry (or is forced
/// true in dry-run mode, which needs no driver). `config_error` is why the config file was
/// not used at startup, if it was not.
pub fn build(
    s: &EngineStatus,
    config_error: Option<&str>,
    driver_installed: bool,
    now_ms: u64,
) -> StatusView {
    let dash = || "--".to_string();
    let last_error = s.last_error.as_deref().map(actionable);
    let config_note = config_error.map(|e| format!("config: {e} (running with defaults)"));
    let phase = if s.kind == SourceKind::CpuTemp && !driver_installed {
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
    let mut v = StatusView {
        phase,
        tone: tone(phase),
        device_label: "No display".into(),
        temp_text: dash(),
        kind: s.kind,
        unit: s.kind.unit().symbol(),
        caption: s.kind.caption(),
        value: None,
        gauge_fraction: 0.0,
        band: 3,
        display_text: String::new(),
        updated_text: age(s.last_update_unix_ms, now_ms),
        problem_title: String::new(),
        problem_body: String::new(),
        problem_steps: String::new(),
        sensor: s.source_name.map_or_else(dash, str::to_owned),
        usb_ids: dash(),
        product: dash(),
        device_path: dash(),
        last_error: [last_error.clone(), config_note]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("; "),
        diagnostics: String::new(),
    };
    if v.last_error.is_empty() {
        v.last_error = "none".into();
    }
    if let Some(d) = &s.device {
        v.usb_ids = format!("{:04X}:{:04X}", d.vid, d.pid);
        v.product = d.product.clone().unwrap_or_else(dash);
        v.device_path = d.path.clone();
    }
    if s.connected {
        v.device_label = s.device.as_ref().map_or_else(
            || "Display connected".into(),
            |d| format!("{} connected", d.name),
        );
    }
    if let (Some(t), true) = (s.value, s.source_ok) {
        v.value = Some(t);
        v.temp_text = format!("{t:.0}");
        v.gauge_fraction = chart::gauge_fraction(t, s.kind.gauge_max());
        v.band = s.kind.band(t);
        if s.connected {
            // The protocol saturates at 99.
            v.display_text = format!("Display shows {:.0} {}", t.min(99.0), v.unit);
        }
    }
    match phase {
        Phase::DriverMissing => v.problem_title = "PawnIO driver required".into(),
        Phase::SensorProblem => {
            v.problem_title = format!("Cannot read the {}", s.kind.label());
            v.problem_body = last_error.unwrap_or_default();
        }
        Phase::WaitingDisplay => {
            v.problem_title = "Waiting for the display".into();
            v.problem_body = format!(
                "The {} is being read, but no display was found.",
                s.kind.label()
            );
            v.problem_steps = steps(&[
                "Check the USB header cable.",
                "Close the official Jonsbo PC Monitor app.",
            ]);
        }
        Phase::Loading | Phase::Working => {}
    }
    with_diagnostics(v, driver_installed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jonsbo_th_engine::device::DeviceSummary;

    fn status() -> EngineStatus {
        EngineStatus {
            connected: true,
            device: Some(DeviceSummary {
                name: "Jonsbo TH-240/TH-360".into(),
                vid: 0x5131,
                pid: 0x2007,
                product: Some("FBB".into()),
                path: "p".into(),
            }),
            kind: SourceKind::CpuTemp,
            value: Some(47.0),
            source_name: Some("PawnIO IntelMSR (CPU Package)"),
            source_ok: true,
            last_error: None,
            last_update_unix_ms: Some(10_000),
        }
    }

    fn phase(s: &EngineStatus, driver: bool) -> Phase {
        build(s, None, driver, 0).phase
    }

    #[test]
    fn healthy_status_shows_the_reading_and_what_the_display_shows() {
        let v = build(&status(), None, true, 12_000);
        assert_eq!(v.phase, Phase::Working);
        assert_eq!(v.temp_text, "47");
        assert_eq!(v.band, 0);
        assert!((v.gauge_fraction - 0.47).abs() < 1e-6);
        assert_eq!(v.display_text, "Display shows 47 \u{b0}C");
        assert_eq!(v.updated_text, "2 s ago");
        assert_eq!(v.usb_ids, "5131:2007");
        assert_eq!(v.last_error, "none");
    }

    #[test]
    fn display_text_saturates_at_the_protocol_limit() {
        let mut s = status();
        s.value = Some(104.0);
        let v = build(&s, None, true, 0);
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
        assert_eq!(phase(&status(), true), Phase::Working);
        assert_eq!(phase(&waiting, true), Phase::WaitingDisplay);
        assert_eq!(phase(&sensor, true), Phase::SensorProblem);
        assert_eq!(phase(&starting, true), Phase::Loading);
        assert_eq!(phase(&no_reading, true), Phase::Loading);
        assert_eq!(phase(&EngineStatus::default(), true), Phase::Loading);
    }

    #[test]
    fn the_driver_matters_only_for_the_temperature() {
        assert_eq!(phase(&status(), false), Phase::DriverMissing);
        let usage = EngineStatus {
            kind: SourceKind::CpuUsage,
            value: Some(36.0),
            ..status()
        };
        let v = build(&usage, None, false, 0);
        assert_eq!(v.phase, Phase::Working);
        assert_eq!((v.temp_text.as_str(), v.unit), ("36", "%"));
    }

    #[test]
    fn no_reading_is_a_dash_never_zero() {
        let mut s = status();
        s.value = None;
        s.source_ok = false;
        s.last_error = Some("PawnIO driver not installed or not running".into());
        let v = build(&s, None, true, 0);
        assert_eq!(v.temp_text, "--");
        assert_eq!(v.band, 3);
        assert_eq!(v.gauge_fraction, 0.0);
        assert!(v.problem_body.contains("winget install namazso.PawnIO"));
        assert_eq!(v.problem_title, "Cannot read the CPU temperature");
    }

    #[test]
    fn waiting_for_display_gives_a_checklist_but_keeps_the_reading() {
        let mut s = status();
        s.connected = false;
        s.device = None;
        let v = build(&s, None, true, 0);
        assert_eq!(v.temp_text, "47");
        assert!(v.problem_steps.contains("USB header cable"));
        assert!(v.display_text.is_empty());
        assert_eq!(v.device_label, "No display");
    }

    #[test]
    fn a_config_that_could_not_be_used_is_named_in_the_error() {
        let v = build(&status(), Some("bad key"), true, 0);
        assert_eq!(v.last_error, "config: bad key (running with defaults)");
    }

    #[test]
    fn access_denied_points_at_administrator_not_at_a_service() {
        let mut s = status();
        s.source_ok = false;
        s.value = None;
        s.last_error = Some("access to PawnIO denied (run Jonsbo TH as Administrator)".into());
        let v = build(&s, None, true, 0);
        assert!(v.problem_body.contains("as Administrator"));
        assert!(!v.problem_body.contains("LocalSystem"));
    }

    #[test]
    fn diagnostics_are_plain_ascii_and_name_the_state() {
        let mut s = status();
        s.last_error = Some("bad \u{b0} value".into());
        let v = build(&s, None, true, 0);
        assert!(v.diagnostics.is_ascii());
        assert!(v.diagnostics.contains("Status: Working"));
        assert!(v.diagnostics.contains("PawnIO driver: installed"));
        assert!(v.diagnostics.contains("bad ? value"));
    }
}
