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
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::core::{BOOL, HSTRING, PWSTR, w};
use windows_service::service::{
    PowerEventParam, ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState,
    ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

pub const SERVICE_NAME: &str = "JonsboTH";

define_windows_service!(ffi_service_main, service_main);

/// Frees a `LocalAlloc`-family allocation on drop.
struct LocalMem(*mut core::ffi::c_void);

impl Drop for LocalMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: allocated by a Win32 call documented to require `LocalFree`.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0)));
            }
        }
    }
}

const DATA_DIR_SDDL: windows::core::PCWSTR =
    w!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;BU)");
const SID_SYSTEM: &str = "S-1-5-18";
const SID_ADMINISTRATORS: &str = "S-1-5-32-544";

/// Creates `%ProgramData%\JonsboTH` if missing, then verifies it is owned by SYSTEM or
/// Administrators and (re)applies the restrictive protected DACL (SYSTEM/Admins full,
/// Users read), whether or not the directory already existed. Fails closed: an
/// untrusted owner or a failed DACL update is an error, never a fallback to default ACLs.
pub fn ensure_data_dir() -> Result<(), String> {
    let dir = logger::data_dir();
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let path = HSTRING::from(dir.as_os_str());
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: valid SDDL literal; the descriptor is freed by `_sd_guard`.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            DATA_DIR_SDDL,
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .map_err(|e| format!("build security descriptor: {e}"))?;
    let _sd_guard = LocalMem(sd.0);
    let sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: `sa` and the wide path are live for the call.
    if let Err(e) = unsafe { CreateDirectoryW(&path, Some(&sa)) }
        && e.code() != ERROR_ALREADY_EXISTS.to_hresult()
    {
        return Err(format!("create {}: {e}", dir.display()));
    }

    // Owner check: a directory pre-created by an unprivileged user keeps WRITE_DAC for
    // that user no matter what the DACL says.
    let mut owner = PSID::default();
    let mut owner_sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: out-pointers are live locals; `owner` points into `owner_sd`, freed by the guard.
    let rc = unsafe {
        GetNamedSecurityInfoW(
            &path,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            &mut owner_sd,
        )
    };
    let _owner_guard = LocalMem(owner_sd.0);
    if rc != ERROR_SUCCESS {
        return Err(format!("read owner of {}: error {}", dir.display(), rc.0));
    }
    let mut sid_str = PWSTR::null();
    // SAFETY: `owner` is a valid SID inside `owner_sd`; the string is freed by the guard.
    unsafe { ConvertSidToStringSidW(owner, &mut sid_str) }
        .map_err(|e| format!("format owner SID: {e}"))?;
    let _sid_guard = LocalMem(sid_str.0.cast());
    // SAFETY: NUL-terminated string just produced by the conversion call.
    let sid = unsafe { sid_str.to_string() }.map_err(|e| format!("owner SID: {e}"))?;
    if sid != SID_SYSTEM && sid != SID_ADMINISTRATORS {
        return Err(format!(
            "{} is owned by {sid}, expected SYSTEM or Administrators; refusing to use it",
            dir.display()
        ));
    }

    let mut present = BOOL::default();
    let mut defaulted = BOOL::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    // SAFETY: out-pointers are live locals; `dacl` points into `sd`, which outlives its use.
    unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) }
        .map_err(|e| format!("read DACL: {e}"))?;
    // SAFETY: `dacl` is the DACL of `sd`; the path is live.
    let rc = unsafe {
        SetNamedSecurityInfoW(
            &path,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            None,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(format!("apply DACL to {}: error {}", dir.display(), rc.0));
    }
    Ok(())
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

/// Entry for `jonsbo-th-service.exe service` (launched by the SCM).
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
    if let Err(e) = ensure_data_dir() {
        // The data directory cannot be trusted, so nothing is logged or served from it.
        eprintln!("error: data directory: {e}");
        return;
    }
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
        log::error!("another jonsbo-th-service instance is running");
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
