//! PawnIO driver detection and the first-run install helpers (copy command, open site).

use windows::Win32::Foundation::{ERROR_SUCCESS, GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

pub const WINGET_COMMAND: &str = "winget install namazso.PawnIO";
pub const SITE_URL: &str = "https://pawnio.eu";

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

/// Puts `text` on the clipboard as Unicode text, owned by the window `hwnd`.
pub fn copy_to_clipboard(hwnd: HWND, text: &str) -> Result<(), String> {
    struct Open;
    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: only constructed after `OpenClipboard` succeeded.
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * size_of::<u16>();
    // SAFETY: standard clipboard protocol: the global block is filled while locked and handed
    // to the clipboard only when `SetClipboardData` succeeds; otherwise it is freed here.
    unsafe {
        OpenClipboard(Some(hwnd)).map_err(|e| format!("clipboard: {e}"))?;
        let _open = Open;
        EmptyClipboard().map_err(|e| format!("clipboard: {e}"))?;
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|e| format!("clipboard: {e}"))?;
        let ptr = GlobalLock(mem);
        if ptr.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err("clipboard: cannot lock memory".into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.cast::<u16>(), wide.len());
        let _ = GlobalUnlock(mem);
        if let Err(e) = SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(mem.0))) {
            let _ = GlobalFree(Some(mem));
            return Err(format!("clipboard: {e}"));
        }
    }
    Ok(())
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
