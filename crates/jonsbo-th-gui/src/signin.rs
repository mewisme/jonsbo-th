//! Opening the GUI, minimized in the tray, when a user signs in.
//!
//! Done with a Scheduled Task that runs with the highest privileges available to the user
//! (the GUI needs elevation, and a Run key entry would show a UAC prompt at every sign-in).
//! The task belongs to the Users group, so every account that signs in gets the tray icon.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const TASK_NAME: &str = "Jonsbo TH GUI";
/// Argument the task passes: start hidden in the tray, never prompt.
pub const MINIMIZED_ARG: &str = "--minimized";
/// `S-1-5-32-545`, the built-in Users group.
const USERS_SID: &str = "S-1-5-32-545";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Task definition that starts `exe` minimized at every sign-in.
pub fn task_xml(exe: &Path) -> String {
    let exe = xml_escape(&exe.display().to_string());
    format!(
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
      <Command>{exe}</Command>
      <Arguments>{MINIMIZED_ARG}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// UTF-16 LE with a byte-order mark, the encoding `schtasks /XML` is guaranteed to accept.
fn utf16_le_bom(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

/// True when the task is registered. Asking the Task Scheduler (rather than reading its
/// registry cache, which standard accounts cannot open) works with or without elevation.
pub fn is_enabled() -> bool {
    schtasks(&["/Query", "/TN", TASK_NAME]).is_ok()
}

fn schtasks(args: &[&str]) -> Result<(), String> {
    let out = Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("schtasks.exe: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(if out.stderr.is_empty() {
        &out.stdout
    } else {
        &out.stderr
    });
    Err(format!("schtasks failed: {}", text.trim()))
}

/// Where the task definition is written before registering: the service's data folder is
/// writable only by administrators, so nobody can swap the file between write and read.
fn definition_path() -> Result<PathBuf, String> {
    let base = std::env::var_os("PROGRAMDATA").ok_or("PROGRAMDATA is not set")?;
    let dir = PathBuf::from(base).join("JonsboTH");
    if !dir.is_dir() {
        return Err(format!(
            "{} does not exist yet; start the service once first",
            dir.display()
        ));
    }
    Ok(dir.join("gui-task.xml"))
}

/// Registers or removes the task. Needs administrator rights.
pub fn set_enabled(on: bool) -> Result<(), String> {
    if !on {
        // Removing a task that is not there is success.
        return match schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]) {
            Err(_) if !is_enabled() => Ok(()),
            other => other,
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file = definition_path()?;
    std::fs::write(&file, utf16_le_bom(&task_xml(&exe)))
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let result = schtasks(&[
        "/Create",
        "/TN",
        TASK_NAME,
        "/XML",
        &file.display().to_string(),
        "/F",
    ]);
    let _ = std::fs::remove_file(&file);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_runs_the_exe_minimized_for_every_user_with_the_highest_rights() {
        let xml = task_xml(Path::new(r"C:\Program Files\JonsboTH\jonsbo-th-gui.exe"));
        assert!(xml.contains(r"<Command>C:\Program Files\JonsboTH\jonsbo-th-gui.exe</Command>"));
        assert!(xml.contains("<Arguments>--minimized</Arguments>"));
        assert!(xml.contains("<GroupId>S-1-5-32-545</GroupId>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<LogonTrigger>"));
        // A GUI that runs for days must not be killed by the default 72 h limit.
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }

    #[test]
    fn paths_are_escaped_so_the_definition_stays_well_formed() {
        let xml = task_xml(Path::new(r"C:\A & B\<x>\gui.exe"));
        assert!(xml.contains(r"C:\A &amp; B\&lt;x&gt;\gui.exe"));
        assert!(!xml.contains("& B"));
    }

    #[test]
    fn definition_is_utf16_with_a_byte_order_mark() {
        let bytes = utf16_le_bom("a\u{e9}");
        assert_eq!(bytes, [0xFF, 0xFE, b'a', 0, 0xE9, 0]);
    }
}
