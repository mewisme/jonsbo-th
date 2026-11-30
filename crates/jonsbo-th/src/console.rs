//! Console output for the command-line modes of a GUI-subsystem executable.

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE,
    STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows::core::{PCWSTR, w};

fn is_open(h: windows::core::Result<HANDLE>) -> bool {
    h.is_ok_and(|h| !h.is_invalid() && !h.0.is_null())
}

fn connect(which: STD_HANDLE, device: PCWSTR, write: bool) {
    // SAFETY: plain handle queries; a handle that was redirected by the caller is kept.
    unsafe {
        if is_open(GetStdHandle(which)) {
            return;
        }
        let access = if write { GENERIC_WRITE } else { GENERIC_READ };
        if let Ok(h) = CreateFileW(
            device,
            access.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) && h != INVALID_HANDLE_VALUE
        {
            let _ = SetStdHandle(which, h);
        }
    }
}

/// Lets `println!`, `eprintln!` and stdin reach the console that started this process,
/// unless the caller already redirected them. Must run before the first use of stdio.
pub fn attach() {
    // SAFETY: no pointers; failure just means there is no parent console.
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
    connect(STD_OUTPUT_HANDLE, w!("CONOUT$"), true);
    connect(STD_ERROR_HANDLE, w!("CONOUT$"), true);
    connect(STD_INPUT_HANDLE, w!("CONIN$"), false);
}
