//! Shared headless runtime (engine + IPC) and the Windows SCM integration.

use crate::engine::{self, Command, DisplayFactory, Engine, EngineStatus, SensorFactory};
use crate::ipc_server::{self, Backend, StopEvent};
use crate::{ctl, log as logger, run};
use jonsbo_th_core::config::Config;
use jonsbo_th_core::ipc::RuntimeStatus;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::core::{HSTRING, w};
use windows_service::service::{
    PowerEventParam, ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState,
    ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

pub const SERVICE_NAME: &str = "JonsboTH";

define_windows_service!(ffi_service_main, service_main);

/// Creates `%ProgramData%\JonsboTH` with a restrictive DACL (SYSTEM/Admins full, Users read).
/// An existing directory is left untouched.
pub fn ensure_data_dir() {
    let dir = logger::data_dir();
    if dir.exists() {
        return;
    }
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: valid SDDL literal; the descriptor is freed below.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;BU)"),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .is_ok();
    if ok {
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        // SAFETY: `sa` and the wide path are live for the call.
        let _ = unsafe { CreateDirectoryW(&HSTRING::from(dir.as_os_str()), Some(&sa)) };
        // SAFETY: allocated by the conversion call above.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
    }
    // Fall back to default ACLs only if the secured creation failed for another reason.
    let _ = std::fs::create_dir_all(&dir);
}

/// State shared between the engine thread and the IPC thread.
pub struct Shared {
    status: Arc<Mutex<EngineStatus>>,
    config: Mutex<Config>,
    config_error: Mutex<Option<String>>,
    config_path: PathBuf,
    tx: SyncSender<Command>,
}

impl Backend for Shared {
    fn status(&self) -> RuntimeStatus {
        let s = self
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        RuntimeStatus {
            service_version: env!("CARGO_PKG_VERSION").into(),
            connected: s.connected,
            device: s.device,
            temp_c: s.temp_c,
            sensor_provider: s
                .sensor_name
                .unwrap_or("PawnIO IntelMSR (CPU Package)")
                .into(),
            sensor_ok: s.sensor_ok,
            last_update_unix_ms: s.last_update_unix_ms,
            last_error: s.last_error,
            config_error: self
                .config_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            autostart: ctl::autostart_enabled().unwrap_or(false),
        }
    }

    fn config(&self) -> Config {
        self.config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_config(&self, cfg: Config) -> Result<(), (String, String)> {
        cfg.validate()
            .map_err(|e| ("invalid".to_string(), e.to_string()))?;
        cfg.save(&self.config_path)
            .map_err(|e| ("write".to_string(), e.to_string()))?;
        *self.config.lock().unwrap_or_else(|e| e.into_inner()) = cfg.clone();
        *self.config_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.send(Command::ConfigChanged(cfg))
    }

    fn reconnect(&self) -> Result<(), (String, String)> {
        self.send(Command::Reconnect)
    }
}

impl Shared {
    fn send(&self, cmd: Command) -> Result<(), (String, String)> {
        self.tx.try_send(cmd).map_err(|e| match e {
            TrySendError::Full(_) => ("busy".to_string(), "service is busy, retry".to_string()),
            TrySendError::Disconnected(_) => {
                ("stopping".to_string(), "service is stopping".to_string())
            }
        })
    }
}

/// Runs engine and IPC server until a `Stop` command arrives. Blocks the calling thread.
pub fn run_headless(
    sensor: SensorFactory,
    display: DisplayFactory,
    tx: SyncSender<Command>,
    rx: &Receiver<Command>,
) {
    let config_path = logger::data_dir().join("config.toml");
    let (cfg, config_error) = match Config::load(&config_path) {
        Ok(c) => (c, None),
        Err(e) => {
            log::warn!("{e}; running with defaults");
            (Config::default(), Some(e.to_string()))
        }
    };
    if !config_path.exists() && config_error.is_none() {
        let _ = cfg.save(&config_path);
    }
    let status = Arc::new(Mutex::new(EngineStatus::default()));
    let shared = Arc::new(Shared {
        status: status.clone(),
        config: Mutex::new(cfg.clone()),
        config_error: Mutex::new(config_error),
        config_path,
        tx,
    });
    let stop = Arc::new(StopEvent::new().expect("create stop event"));
    let ipc = {
        let (backend, stop) = (shared as Arc<dyn Backend>, stop.clone());
        std::thread::Builder::new()
            .name("ipc".into())
            .spawn(move || {
                if let Err(e) = ipc_server::serve(backend, stop) {
                    log::error!("IPC server stopped: {e}");
                }
            })
            .ok()
    };
    let mut engine = Engine::new(cfg, sensor, display, status, Instant::now());
    engine::run_loop(&mut engine, rx);
    drop(engine);
    stop.signal();
    if let Some(h) = ipc {
        let _ = h.join();
    }
}

/// Entry for `jonsbo_th.exe service` (launched by the SCM).
pub fn dispatch() -> i32 {
    match service_dispatcher::start(SERVICE_NAME, ffi_service_main) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: not started by the service control manager: {e}");
            1
        }
    }
}

fn service_main(_args: Vec<OsString>) {
    ensure_data_dir();
    logger::init(false);
    if let Err(e) = run_service() {
        log::error!("service failed: {e}");
    }
}

fn status(
    state: ServiceState,
    accept: ServiceControlAccept,
    exit: ServiceExitCode,
) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: accept,
        exit_code: exit,
        checkpoint: 0,
        wait_hint: if matches!(
            state,
            ServiceState::StopPending | ServiceState::StartPending
        ) {
            Duration::from_secs(10)
        } else {
            Duration::ZERO
        },
        process_id: None,
    }
}

fn run_service() -> windows_service::Result<()> {
    let (tx, rx) = sync_channel::<Command>(16);
    let handler_tx = tx.clone();
    let handle = service_control_handler::register(SERVICE_NAME, move |ctl| match ctl {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = handler_tx.send(Command::Stop);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::PowerEvent(PowerEventParam::Suspend) => {
            let _ = handler_tx.try_send(Command::Suspend);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::PowerEvent(PowerEventParam::ResumeAutomatic) => {
            let _ = handler_tx.try_send(Command::Resume);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::PowerEvent(_) | ServiceControl::Interrogate => {
            ServiceControlHandlerResult::NoError
        }
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;
    handle.set_service_status(status(
        ServiceState::StartPending,
        ServiceControlAccept::empty(),
        ServiceExitCode::Win32(0),
    ))?;

    if !run::acquire_instance_mutex() {
        log::error!("another jonsbo_th instance is running");
        handle.set_service_status(status(
            ServiceState::Stopped,
            ServiceControlAccept::empty(),
            ServiceExitCode::Win32(1056), // ERROR_SERVICE_ALREADY_RUNNING
        ))?;
        return Ok(());
    }
    log::info!("service starting (v{})", env!("CARGO_PKG_VERSION"));
    handle.set_service_status(status(
        ServiceState::Running,
        ServiceControlAccept::STOP
            | ServiceControlAccept::SHUTDOWN
            | ServiceControlAccept::POWER_EVENT,
        ServiceExitCode::Win32(0),
    ))?;
    run_headless(
        run::sensor_factory(None),
        run::display_factory(false),
        tx,
        &rx,
    );
    log::info!("service stopped");
    handle.set_service_status(status(
        ServiceState::Stopped,
        ServiceControlAccept::empty(),
        ServiceExitCode::Win32(0),
    ))
}
