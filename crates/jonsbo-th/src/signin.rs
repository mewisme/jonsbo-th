//! Opening the app, minimized in the tray, when a user signs in.
//!
//! Done with a Scheduled Task that runs with the highest privileges available to the user
//! (the app needs elevation to reach the hardware, and a Run key entry would show a UAC
//! prompt at every sign-in). The task belongs to the Users group, so every account that signs
//! in gets the tray icon.
//!
//! The task is registered through the Task Scheduler COM API, and only for the installed copy
//! in Program Files whose path and permissions pass [`crate::trust`]: the task runs the file
//! elevated, so it must not be one an unprivileged user could replace.

use crate::cli::MINIMIZED_ARG;
use crate::{paths, trust};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::TaskScheduler::{
    IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE,
    TASK_DONT_ADD_PRINCIPAL_ACE, TASK_LOGON_GROUP, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, HRESULT, Interface};

pub const TASK_NAME: &str = "Jonsbo TH GUI";
/// `S-1-5-32-545`, the built-in Users group.
const USERS_SID: &str = "S-1-5-32-545";
/// Owner Administrators; SYSTEM and Administrators full control, Users read-only.
const TASK_SDDL: &str = "O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;BU)";
const NOT_TRUSTED: &str =
    "Sign-in startup requires the trusted Jonsbo TH installation in Program Files.";

/// Text safe to put in XML: refuses what XML 1.0 cannot carry instead of altering it.
fn xml_text(p: &Path) -> Result<String, String> {
    let s = p.to_str().ok_or("path is not valid Unicode")?;
    if s.chars().any(|c| {
        (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{FFFE}' | '\u{FFFF}')
    }) {
        return Err("path contains characters that cannot be stored in the task".into());
    }
    Ok(s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;"))
}

/// Task definition that starts `exe` minimized at every sign-in.
pub fn task_xml(exe: &Path) -> Result<String, String> {
    let dir = exe.parent().ok_or("executable has no folder")?;
    let (command, dir) = (xml_text(exe)?, xml_text(dir)?);
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Opens the Jonsbo TH tray icon when you sign in.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <Delay>PT10S</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <GroupId>{USERS_SID}</GroupId>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      <Arguments>{MINIMIZED_ARG}</Arguments>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    ))
}

/// COM initialised for the current thread.
struct Com;

impl Com {
    fn init() -> Result<Self, String> {
        // SAFETY: balanced by `CoUninitialize` in `drop`.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|e| format!("COM: {e}"))?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: matches the successful `CoInitializeEx` in `init`.
        unsafe { CoUninitialize() };
    }
}

fn folder() -> Result<ITaskFolder, String> {
    let err = |e: windows::core::Error| format!("Task Scheduler: {e}");
    // SAFETY: COM is initialised on this thread by the caller; plain interface calls.
    unsafe {
        let service: ITaskService =
            CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none).map_err(err)?;
        service.GetFolder(&BSTR::from("\\")).map_err(err)
    }
}

fn is_not_found(e: &windows::core::Error) -> bool {
    [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND]
        .iter()
        .any(|c| e.code() == HRESULT::from_win32(c.0))
}

fn same_path(a: &str, b: &str) -> bool {
    let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    // SAFETY: both slices are valid for the call.
    unsafe { CompareStringOrdinal(&a, &b, true) == CSTR_EQUAL }
}

/// The path of this executable, when it is exactly the installed one and passes the checks.
fn trusted_self() -> Result<PathBuf, String> {
    let expected = paths::trusted_exe()?;
    let me = std::fs::canonicalize(std::env::current_exe().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let me = me.to_string_lossy();
    let me = me.strip_prefix(r"\\?\").unwrap_or(&me);
    let exp = expected.to_string_lossy();
    if !same_path(me, &exp) {
        return Err(NOT_TRUSTED.into());
    }
    let app_dir = expected.parent().ok_or(NOT_TRUSTED)?;
    let program_files = app_dir.parent().ok_or(NOT_TRUSTED)?;
    for dir in [program_files, app_dir] {
        trust::check_dir(dir).map_err(|e| format!("{NOT_TRUSTED} ({e})"))?;
    }
    trust::check_existing_file(&expected).map_err(|e| format!("{NOT_TRUSTED} ({e})"))?;
    Ok(expected)
}

fn registered(folder: &ITaskFolder) -> Result<Option<IRegisteredTask>, String> {
    // SAFETY: plain interface call with a live BSTR.
    match unsafe { folder.GetTask(&BSTR::from(TASK_NAME)) } {
        Ok(t) => Ok(Some(t)),
        Err(e) if is_not_found(&e) => Ok(None),
        Err(e) => Err(format!("Task Scheduler: {e}")),
    }
}

/// True when the sign-in task exists, is enabled and starts this installed executable.
/// Asking the Task Scheduler works with or without elevation. Needs COM on this thread.
pub fn is_enabled() -> Result<bool, String> {
    let folder = folder()?;
    let Some(task) = registered(&folder)? else {
        return Ok(false);
    };
    let err = |e: windows::core::Error| format!("Task Scheduler: {e}");
    // SAFETY: plain interface calls on live COM objects.
    let (enabled, command, args) = unsafe {
        let enabled = task.Enabled().map_err(err)?.as_bool();
        let actions = task.Definition().map_err(err)?.Actions().map_err(err)?;
        let mut count = 0;
        actions.Count(&mut count).map_err(err)?;
        if count != 1 {
            return Ok(false);
        }
        let exec: IExecAction = actions.get_Item(1).map_err(err)?.cast().map_err(err)?;
        let (mut command, mut args) = (BSTR::new(), BSTR::new());
        exec.Path(&mut command).map_err(err)?;
        exec.Arguments(&mut args).map_err(err)?;
        (enabled, command.to_string(), args.to_string())
    };
    let expected = paths::trusted_exe()?;
    Ok(enabled && args == MINIMIZED_ARG && same_path(&command, &expected.to_string_lossy()))
}

/// Registers or removes the task. Needs administrator rights and the trusted installation.
/// Needs COM on this thread.
pub fn set_enabled(on: bool) -> Result<(), String> {
    let exe = trusted_self()?;
    let folder = folder()?;
    let err = |e: windows::core::Error| format!("Task Scheduler: {e}");
    if !on {
        // SAFETY: plain interface call with a live BSTR.
        return match unsafe { folder.DeleteTask(&BSTR::from(TASK_NAME), 0) } {
            Err(e) if !is_not_found(&e) => Err(err(e)),
            _ => Ok(()),
        };
    }
    let xml = task_xml(&exe)?;
    // SAFETY: plain interface call; every argument is a live BSTR or VARIANT.
    unsafe {
        folder
            .RegisterTask(
                &BSTR::from(TASK_NAME),
                &BSTR::from(xml),
                TASK_CREATE_OR_UPDATE.0 | TASK_DONT_ADD_PRINCIPAL_ACE.0,
                &VARIANT::from(BSTR::from(USERS_SID)),
                &VARIANT::default(),
                TASK_LOGON_GROUP,
                &VARIANT::from(BSTR::from(TASK_SDDL)),
            )
            .map_err(err)?;
    }
    Ok(())
}

/// [`set_enabled`] for the command line: sets COM up itself.
pub fn set_enabled_blocking(on: bool) -> Result<(), String> {
    let _com = Com::init()?;
    set_enabled(on)
}

/// What the app should show after a request; `enabled` is `None` when it could not be read.
pub struct Outcome {
    pub enabled: Option<bool>,
    pub notice: Option<String>,
}

enum Request {
    Query,
    Set(bool),
}

/// Runs every Task Scheduler request, in order, on one thread of its own. The window and the
/// tray both go through it, so two requests never overlap.
pub struct Controller {
    tx: Option<Sender<Request>>,
    join: Option<JoinHandle<()>>,
}

impl Controller {
    pub fn start(report: impl Fn(Outcome) + Send + 'static) -> Result<Self, String> {
        let (tx, rx) = channel();
        let join = std::thread::Builder::new()
            .name("signin".into())
            .spawn(move || {
                let com = Com::init();
                for request in rx {
                    let outcome = match (&com, request) {
                        (Err(e), _) => Outcome {
                            enabled: None,
                            notice: Some(e.clone()),
                        },
                        (Ok(_), Request::Query) => match is_enabled() {
                            Ok(b) => Outcome {
                                enabled: Some(b),
                                notice: None,
                            },
                            Err(e) => Outcome {
                                enabled: None,
                                notice: Some(e),
                            },
                        },
                        (Ok(_), Request::Set(on)) => {
                            let result = set_enabled(on);
                            Outcome {
                                enabled: is_enabled().ok(),
                                notice: result.err(),
                            }
                        }
                    };
                    report(outcome);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            tx: Some(tx),
            join: Some(join),
        })
    }

    fn send(&self, r: Request) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(r);
        }
    }

    pub fn query(&self) {
        self.send(Request::Query);
    }

    pub fn set(&self, on: bool) {
        self.send(Request::Set(on));
    }

    /// Finishes what is queued and joins the thread. Idempotent.
    pub fn shutdown(&mut self) {
        self.tx = None;
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_runs_the_exe_minimized_for_every_user_with_the_highest_rights() {
        let xml = task_xml(Path::new(r"C:\Program Files\JonsboTH\jonsbo-th.exe")).unwrap();
        assert!(xml.contains(r"<Command>C:\Program Files\JonsboTH\jonsbo-th.exe</Command>"));
        assert!(xml.contains("<Arguments>--minimized</Arguments>"));
        assert!(xml.contains(r"<WorkingDirectory>C:\Program Files\JonsboTH</WorkingDirectory>"));
        assert!(xml.contains("<GroupId>S-1-5-32-545</GroupId>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<LogonTrigger>"));
        assert!(xml.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
        // An app that runs for days must not be killed by the default 72 h limit.
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }

    #[test]
    fn paths_are_escaped_and_unrepresentable_ones_refused() {
        let xml = task_xml(Path::new(r"C:\A & B\<x>\jonsbo-th.exe")).unwrap();
        assert!(xml.contains(r"C:\A &amp; B\&lt;x&gt;\jonsbo-th.exe"));
        assert!(!xml.contains("& B"));
        assert!(task_xml(Path::new("C:\\bad\u{1}\\a.exe")).is_err());
    }

    #[test]
    fn an_exe_outside_program_files_is_never_registered() {
        // The test executable lives under target\, not in the installed location.
        assert_eq!(trusted_self().unwrap_err(), NOT_TRUSTED);
        assert!(same_path(r"C:\PROGRAM FILES\x", r"c:\program files\X"));
    }
}
