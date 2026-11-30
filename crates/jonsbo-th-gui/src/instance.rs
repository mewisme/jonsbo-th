//! One GUI per desktop session: a second launch asks the running one to show its window.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows::core::w;

/// Held by the first instance for its whole life.
pub struct Primary {
    /// Auto-reset event the second instance signals.
    show: HANDLE,
}

pub enum Instance {
    /// This is the first GUI.
    Primary(Primary),
    /// Another GUI runs; it has been asked to show its window.
    AlreadyRunning,
}

/// Becomes the primary instance, or tells the running one to show itself.
pub fn acquire() -> Instance {
    // SAFETY: valid NUL-terminated names; handles intentionally live for the whole process.
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\JonsboTH.Gui"));
        let exists = mutex.is_err() || GetLastError() == ERROR_ALREADY_EXISTS;
        if exists {
            if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, w!("Local\\JonsboTH.Gui.Show")) {
                let _ = SetEvent(ev);
            }
            return Instance::AlreadyRunning;
        }
        match CreateEventW(None, false, false, w!("Local\\JonsboTH.Gui.Show")) {
            Ok(show) => Instance::Primary(Primary { show }),
            // Without the event a second launch just cannot raise us; keep running.
            Err(_) => Instance::Primary(Primary {
                show: HANDLE::default(),
            }),
        }
    }
}

impl Primary {
    /// True once per request from a later launch.
    pub fn show_requested(&self) -> bool {
        if self.show.is_invalid() {
            return false;
        }
        // SAFETY: the event handle stays valid for the process lifetime.
        unsafe { WaitForSingleObject(self.show, 0) == windows::Win32::Foundation::WAIT_OBJECT_0 }
    }
}
