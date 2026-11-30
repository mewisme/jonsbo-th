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
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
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

/// `FILE_ATTRIBUTE_REPARSE_POINT`: symlinks and junctions.
const REPARSE_POINT: u32 = 0x400;
/// `ServiceSpecific` exit code when the data directory cannot be trusted.
const EXIT_DATA_DIR: u32 = 2;

fn sid_to_string(sid: PSID) -> Result<String, String> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` is a valid SID; the string is freed by the guard.
    unsafe { ConvertSidToStringSidW(sid, &mut text) }.map_err(|e| format!("format SID: {e}"))?;
    let _guard = LocalMem(text.0.cast());
    // SAFETY: NUL-terminated string just produced by the conversion call.
    unsafe { text.to_string() }.map_err(|e| format!("SID text: {e}"))
}

/// Owner of `path` as a SID string.
fn owner_sid(path: &HSTRING) -> Result<String, String> {
    let mut owner = PSID::default();
    let mut owner_sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: out-pointers are live locals; `owner` points into `owner_sd`, freed by the guard.
    let rc = unsafe {
        GetNamedSecurityInfoW(
            path,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            &mut owner_sd,
        )
    };
    let _guard = LocalMem(owner_sd.0);
    if rc != ERROR_SUCCESS {
        return Err(format!("read owner: error {}", rc.0));
    }
    sid_to_string(owner)
}

/// SID of the account this process runs as (SYSTEM for the service).
fn current_user_sid() -> Result<String, String> {
    struct Token(HANDLE);
    impl Drop for Token {
        fn drop(&mut self) {
            // SAFETY: handle opened below, closed exactly once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let mut handle = HANDLE::default();
    // SAFETY: the pseudo handle needs no closing; `handle` is a live out-pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) }
        .map_err(|e| format!("open process token: {e}"))?;
    let token = Token(handle);
    let mut len = 0u32;
    // SAFETY: size query only; a null buffer with length 0 is allowed.
    unsafe {
        let _ = GetTokenInformation(token.0, TokenUser, None, 0, &mut len);
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: `buf` holds `len` writable bytes.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &mut len,
        )
    }
    .map_err(|e| format!("read token user: {e}"))?;
    // SAFETY: the buffer starts with a TOKEN_USER; it is only byte-aligned, so read unaligned.
    let user = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_USER>()) };
    sid_to_string(user.User.Sid)
}

fn is_reparse(dir: &std::path::Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_attributes() & REPARSE_POINT != 0)
}

/// Moves an untrusted directory out of the way (renaming never follows links) so a fresh,
/// correctly secured one can be created. Its contents stay available for inspection.
fn quarantine(dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let name = dir
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let target = dir.with_file_name(format!("{name}.untrusted-{stamp}"));
    std::fs::rename(dir, &target)
        .map_err(|e| format!("move untrusted {} aside: {e}", dir.display()))?;
    Ok(target)
}

/// Makes sure `%ProgramData%\JonsboTH` exists, belongs to a trusted owner (SYSTEM, Administrators
/// or the account running this process), is not a link, and carries the restrictive protected
/// DACL (SYSTEM/Admins full, Users read). An existing directory that fails the owner or link
/// check is renamed aside and replaced. Anything else that goes wrong is an error: there is no
/// fallback to default ACLs.
pub fn ensure_data_dir() -> Result<(), String> {
    let dir = logger::data_dir();
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let path = HSTRING::from(dir.as_os_str());
    let me = current_user_sid()?;
    let trusted = |sid: &str| sid == SID_SYSTEM || sid == SID_ADMINISTRATORS || sid == me;

    if std::fs::symlink_metadata(&dir).is_ok() {
        let owner_ok = owner_sid(&path).is_ok_and(|s| trusted(&s));
        if is_reparse(&dir) || !owner_ok {
            quarantine(&dir)?;
        }
    }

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

    // Verify what is there now (it may have been recreated by someone else in between).
    let owner = owner_sid(&path).map_err(|e| format!("{}: {e}", dir.display()))?;
    if is_reparse(&dir) || !trusted(&owner) {
        return Err(format!(
            "{} is a link or is owned by {owner}; refusing to use it",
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

/// Records why the service refused to start, in `startup-error.log` beside the executable.
fn report_startup_failure(message: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::write(
            exe.with_file_name("startup-error.log"),
            format!("{message}\n"),
        );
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
        // Windows sends ResumeAutomatic on every wake and ResumeSuspend when the user caused it;
        // reacting to all of them means a missed one cannot leave the engine suspended.
        ServiceControl::PowerEvent(
            PowerEventParam::ResumeAutomatic
            | PowerEventParam::ResumeSuspend
            | PowerEventParam::ResumeCritical,
        ) => {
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

    // The data directory holds the config and logs; never serve from one that cannot be
    // trusted. The reason goes next to the executable (admin-only) and the SCM exit code.
    if let Err(e) = ensure_data_dir() {
        report_startup_failure(&e);
        handle.set_service_status(status(
            ServiceState::Stopped,
            ServiceControlAccept::empty(),
            ServiceExitCode::ServiceSpecific(EXIT_DATA_DIR),
        ))?;
        return Ok(());
    }
    logger::init(false);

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
