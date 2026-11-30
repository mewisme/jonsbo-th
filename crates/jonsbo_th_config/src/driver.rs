//! PawnIO driver detection and the first-run install helpers (copy command, open site).

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

pub const WINGET_COMMAND: &str = "winget install namazso.PawnIO";
pub const SITE_URL: &str = "https://pawnio.eu";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// True when the PawnIO driver service is registered. The key is readable without elevation.
pub fn pawnio_installed() -> bool {
    let mut key = HKEY::default();
    // SAFETY: valid NUL-terminated key path and out-pointer for the call.
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Services\PawnIO"),
            None,
            KEY_READ,
            &mut key,
        )
    };
    if rc != ERROR_SUCCESS {
        return false;
    }
    // SAFETY: `key` was opened above and is closed exactly once.
    unsafe {
        let _ = RegCloseKey(key);
    }
    true
}

/// Puts `text` on the clipboard through `clip.exe` (ASCII only).
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut child = Command::new("clip.exe")
        .stdin(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("clip.exe: {e}"))?;
    child
        .stdin
        .take()
        .ok_or("clip.exe: no stdin")?
        .write_all(text.as_bytes())
        .map_err(|e| format!("clip.exe: {e}"))?;
    let status = child.wait().map_err(|e| format!("clip.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("clip.exe exited with {status}"))
    }
}

/// Opens `url` in the default browser.
pub fn open_url(url: &str) {
    // SAFETY: valid wide strings for the duration of the call.
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}
