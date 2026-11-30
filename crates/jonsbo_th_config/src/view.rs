//! Pure mapping from service replies to display strings (unit-tested).

use jonsbo_th_core::ipc::{IpcError, RuntimeStatus};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusView {
    pub state: &'static str, // "ok" | "offline"
    pub banner: String,
    pub banner_hint: String,
    pub model: String,
    pub connection: String,
    pub temperature: String,
    pub sensor: String,
    pub sensor_status: String,
    pub last_update: String,
    pub service_state: String,
    pub usb_ids: String,
    pub product: String,
    pub device_path: String,
    pub last_error: String,
    pub autostart: bool,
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

pub fn from_status(s: &RuntimeStatus, now_ms: u64) -> StatusView {
    let dash = || "--".to_string();
    let (model, ids, product, path) = match &s.device {
        Some(d) => (
            d.name.clone(),
            format!("{:04X}:{:04X}", d.vid, d.pid),
            d.product.clone().unwrap_or_else(dash),
            d.path.clone(),
        ),
        None => ("Jonsbo TH-240/TH-360".into(), dash(), dash(), dash()),
    };
    let last_error = s.last_error.as_deref().map(actionable);
    let config_note = s
        .config_error
        .as_ref()
        .map(|e| format!("config: {e} (running with defaults)"));
    StatusView {
        state: "ok",
        banner: String::new(),
        banner_hint: String::new(),
        model,
        connection: if s.connected {
            "Connected".into()
        } else {
            "Display not found. Check the USB header cable and that the official Jonsbo app is closed.".into()
        },
        temperature: s.temp_c.map_or_else(dash, |t| format!("{t:.0} \u{b0}C")),
        sensor: s.sensor_provider.clone(),
        sensor_status: if s.sensor_ok { "OK".into() } else { last_error.clone().unwrap_or_else(|| "Starting...".into()) },
        last_update: age(s.last_update_unix_ms, now_ms),
        service_state: format!("Running (v{})", s.service_version),
        usb_ids: ids,
        product,
        device_path: path,
        last_error: [last_error, config_note].into_iter().flatten().collect::<Vec<_>>().join("; ").trim().to_owned(),
        autostart: s.autostart,
    }
    .with_default_error()
}

impl StatusView {
    fn with_default_error(mut self) -> Self {
        if self.last_error.is_empty() {
            self.last_error = "none".into();
        }
        self
    }
}

pub fn from_error(e: &IpcError) -> StatusView {
    let (banner, hint) = match e {
        IpcError::Unavailable => (
            "Service not running".to_string(),
            "Start it below (administrator approval required). If it is not installed, run 'jonsbo-th-service install' in an elevated terminal.".to_string(),
        ),
        IpcError::Busy => ("Service busy".into(), "Another client is connected; retrying.".into()),
        IpcError::Remote { code, message } if code == "version" => (
            "Version mismatch".into(),
            format!("{message}. Update the service and this app to the same release."),
        ),
        other => ("Cannot talk to the service".into(), other.to_string()),
    };
    StatusView {
        state: "offline",
        banner,
        banner_hint: hint,
        model: "--".into(),
        connection: "--".into(),
        temperature: "--".into(),
        sensor: "--".into(),
        sensor_status: "--".into(),
        last_update: "--".into(),
        service_state: "Not reachable".into(),
        usb_ids: "--".into(),
        product: "--".into(),
        device_path: "--".into(),
        last_error: "--".into(),
        autostart: false,
    }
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
            temp_c: Some(47.0),
            sensor_provider: "PawnIO IntelMSR (CPU Package)".into(),
            sensor_ok: true,
            last_update_unix_ms: Some(10_000),
            last_error: None,
            config_error: None,
            autostart: true,
        }
    }

    #[test]
    fn healthy_status() {
        let v = from_status(&status(), 12_000);
        assert_eq!(v.state, "ok");
        assert_eq!(v.temperature, "47 \u{b0}C");
        assert_eq!(v.usb_ids, "5131:2007");
        assert_eq!(v.last_update, "2 s ago");
        assert_eq!(v.last_error, "none");
        assert!(v.autostart);
    }

    #[test]
    fn missing_reading_is_a_dash_never_zero() {
        let mut s = status();
        s.temp_c = None;
        s.sensor_ok = false;
        s.last_error = Some("PawnIO driver not installed or not running".into());
        let v = from_status(&s, 0);
        assert_eq!(v.temperature, "--");
        assert!(v.sensor_status.contains("winget install namazso.PawnIO"));
    }

    #[test]
    fn disconnected_display_is_actionable() {
        let mut s = status();
        s.connected = false;
        s.device = None;
        assert!(from_status(&s, 0).connection.contains("USB header cable"));
    }

    #[test]
    fn offline_variants() {
        let v = from_error(&IpcError::Unavailable);
        assert_eq!(
            (v.state, v.banner.as_str()),
            ("offline", "Service not running")
        );
        assert_eq!(v.temperature, "--");
        let v = from_error(&IpcError::Remote {
            code: "version".into(),
            message: "x".into(),
        });
        assert_eq!(v.banner, "Version mismatch");
    }
}
