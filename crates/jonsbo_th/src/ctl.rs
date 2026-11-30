//! Service management verbs: install, uninstall, start, stop, restart, status, autostart.

use crate::service::SERVICE_NAME;
use std::time::{Duration, Instant};
use windows::Win32::System::Services::{
    ChangeServiceConfigW, CloseServiceHandle, ENUM_SERVICE_TYPE, OpenSCManagerW, OpenServiceW,
    SC_MANAGER_CONNECT, SERVICE_AUTO_START, SERVICE_CHANGE_CONFIG, SERVICE_DEMAND_START,
    SERVICE_ERROR, SERVICE_NO_CHANGE,
};
use windows::Win32::UI::Shell::IsUserAnAdmin;
use windows::core::w;
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl, ServiceFailureActions,
    ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState, ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;
const ERROR_SERVICE_ALREADY_RUNNING: i32 = 1056;
const ERROR_SERVICE_NOT_ACTIVE: i32 = 1062;

fn is_admin() -> bool {
    // SAFETY: no arguments.
    unsafe { IsUserAnAdmin() }.as_bool()
}

/// Prints the standard error and returns false when not elevated.
fn require_admin(verb: &str) -> bool {
    if is_admin() {
        return true;
    }
    eprintln!("error: '{verb}' requires an elevated (Administrator) terminal");
    false
}

fn os_code(e: &windows_service::Error) -> Option<i32> {
    match e {
        windows_service::Error::Winapi(io) => io.raw_os_error(),
        _ => None,
    }
}

fn manager(access: ServiceManagerAccess) -> Result<ServiceManager, String> {
    ServiceManager::local_computer(None::<&str>, access)
        .map_err(|e| format!("cannot open service manager: {e}"))
}

fn wait_for(svc: &windows_service::service::Service, want: ServiceState, limit: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        if svc.query_status().is_ok_and(|s| s.current_state == want) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Opens the service, mapping "not installed" to a readable message.
fn open(
    mgr: &ServiceManager,
    access: ServiceAccess,
) -> Result<windows_service::service::Service, String> {
    mgr.open_service(SERVICE_NAME, access)
        .map_err(|e| match os_code(&e) {
            Some(ERROR_SERVICE_DOES_NOT_EXIST) => {
                format!("service {SERVICE_NAME} is not installed (run 'install')")
            }
            _ => format!("cannot open service: {e}"),
        })
}

fn report(r: Result<(), String>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

pub fn install() -> i32 {
    if !require_admin("install") {
        return 5;
    }
    report((|| {
        let mgr = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let info = ServiceInfo {
            name: SERVICE_NAME.into(),
            display_name: "Jonsbo TH Temperature Display".into(),
            service_type: ServiceType::OWN_PROCESS,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: vec!["service".into()],
            dependencies: vec![],
            account_name: None, // LocalSystem: the PawnIO device allows only Administrators/SYSTEM
            account_password: None,
        };
        let svc = mgr
            .create_service(&info, ServiceAccess::CHANGE_CONFIG | ServiceAccess::START)
            .map_err(|e| format!("cannot create service: {e}"))?;
        svc.set_description(
            "Sends the Intel CPU package temperature to a Jonsbo TH-240/TH-360 display.",
        )
        .map_err(|e| e.to_string())?;
        let restart = ServiceAction {
            action_type: ServiceActionType::Restart,
            delay: Duration::from_secs(5),
        };
        svc.update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(86_400)),
            reboot_msg: None,
            command: None,
            actions: Some(vec![restart.clone(), restart.clone(), restart]),
        })
        .map_err(|e| format!("cannot set recovery actions: {e}"))?;
        println!("installed service {SERVICE_NAME} (automatic start, LocalSystem)");
        Ok(())
    })())
}

pub fn uninstall() -> i32 {
    if !require_admin("uninstall") {
        return 5;
    }
    report((|| {
        let mgr = manager(ServiceManagerAccess::CONNECT)?;
        let svc = open(
            &mgr,
            ServiceAccess::STOP | ServiceAccess::QUERY_STATUS | ServiceAccess::DELETE,
        )?;
        if svc
            .query_status()
            .is_ok_and(|s| s.current_state != ServiceState::Stopped)
        {
            let _ = svc.stop();
            if !wait_for(&svc, ServiceState::Stopped, Duration::from_secs(10)) {
                return Err("service did not stop within 10 s".into());
            }
        }
        svc.delete()
            .map_err(|e| format!("cannot delete service: {e}"))?;
        println!("removed service {SERVICE_NAME}");
        println!(
            "PawnIO and {} were left in place; delete the folder manually if desired.",
            crate::log::data_dir().display()
        );
        Ok(())
    })())
}

pub fn start() -> i32 {
    if !require_admin("start") {
        return 5;
    }
    report((|| {
        let mgr = manager(ServiceManagerAccess::CONNECT)?;
        let svc = open(&mgr, ServiceAccess::START | ServiceAccess::QUERY_STATUS)?;
        match svc.start::<&str>(&[]) {
            Ok(()) => {}
            Err(e) if os_code(&e) == Some(ERROR_SERVICE_ALREADY_RUNNING) => {
                println!("already running");
                return Ok(());
            }
            Err(e) => return Err(format!("cannot start: {e}")),
        }
        if !wait_for(&svc, ServiceState::Running, Duration::from_secs(10)) {
            return Err("service did not reach Running within 10 s".into());
        }
        println!("running");
        Ok(())
    })())
}

fn stop_inner() -> Result<(), String> {
    let mgr = manager(ServiceManagerAccess::CONNECT)?;
    let svc = open(&mgr, ServiceAccess::STOP | ServiceAccess::QUERY_STATUS)?;
    match svc.stop() {
        Ok(_) => {}
        Err(e) if os_code(&e) == Some(ERROR_SERVICE_NOT_ACTIVE) => return Ok(()),
        Err(e) => return Err(format!("cannot stop: {e}")),
    }
    if wait_for(&svc, ServiceState::Stopped, Duration::from_secs(10)) {
        Ok(())
    } else {
        Err("service did not stop within 10 s".into())
    }
}

pub fn stop() -> i32 {
    if !require_admin("stop") {
        return 5;
    }
    let r = stop_inner();
    if r.is_ok() {
        println!("stopped");
    }
    report(r)
}

pub fn restart() -> i32 {
    if !require_admin("restart") {
        return 5;
    }
    if let Err(e) = stop_inner() {
        eprintln!("error: {e}");
        return 1;
    }
    start()
}

pub fn status() -> i32 {
    let r = (|| {
        let mgr = manager(ServiceManagerAccess::CONNECT)?;
        let svc = match mgr.open_service(
            SERVICE_NAME,
            ServiceAccess::QUERY_STATUS | ServiceAccess::QUERY_CONFIG,
        ) {
            Ok(s) => s,
            Err(e) if os_code(&e) == Some(ERROR_SERVICE_DOES_NOT_EXIST) => {
                println!("not installed");
                return Ok(());
            }
            Err(e) => return Err(format!("cannot open service: {e}")),
        };
        let st = svc.query_status().map_err(|e| e.to_string())?;
        println!("state: {:?}", st.current_state);
        if let Ok(c) = svc.query_config() {
            println!("start type: {:?}", c.start_type);
        }
        Ok(())
    })();
    report(r)
}

/// `Some(true)` when the installed service starts automatically.
pub fn autostart_enabled() -> Option<bool> {
    let mgr = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).ok()?;
    let svc = mgr
        .open_service(SERVICE_NAME, ServiceAccess::QUERY_CONFIG)
        .ok()?;
    Some(svc.query_config().ok()?.start_type == ServiceStartType::AutoStart)
}

pub fn autostart(arg: Option<&str>) -> i32 {
    let (verb, start_type) = match arg {
        Some("on") => ("autostart on", SERVICE_AUTO_START),
        Some("off") => ("autostart off", SERVICE_DEMAND_START),
        _ => {
            eprintln!("usage: jonsbo-th-service autostart on|off");
            return 2;
        }
    };
    if !require_admin(verb) {
        return 5;
    }
    // SAFETY: handles are closed on every path; all optional string arguments are None
    // together with SERVICE_NO_CHANGE so only the start type is modified.
    let r = unsafe {
        let scm = match OpenSCManagerW(None, None, SC_MANAGER_CONNECT) {
            Ok(h) => h,
            Err(e) => return report(Err(format!("cannot open service manager: {e}"))),
        };
        let svc = OpenServiceW(scm, w!("JonsboTH"), SERVICE_CHANGE_CONFIG);
        let r = match &svc {
            Ok(svc) => ChangeServiceConfigW(
                *svc,
                ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                start_type,
                SERVICE_ERROR(SERVICE_NO_CHANGE),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .map_err(|e| format!("cannot change start type: {e}")),
            Err(e) => Err(format!("cannot open service (is it installed?): {e}")),
        };
        if let Ok(svc) = svc {
            let _ = CloseServiceHandle(svc);
        }
        let _ = CloseServiceHandle(scm);
        r
    };
    if r.is_ok() {
        println!("{verb}: done");
    }
    report(r)
}
