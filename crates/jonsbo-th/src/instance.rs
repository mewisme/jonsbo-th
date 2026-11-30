//! Process-wide exclusion.
//!
//! * One app per desktop session: a second launch asks the running one to show its window.
//! * One hardware owner per machine: `Global\JonsboTH.Instance` is held from before the
//!   device is opened until after the engine thread has been joined, so no two processes
//!   (another session, a legacy service still running, a diagnostic write test) ever write
//!   to the display at once.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL,
    LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

/// Only SYSTEM and Administrators may even open it.
const GLOBAL_SDDL: PCWSTR = w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)");

#[derive(Clone, Copy)]
pub enum Kind {
    Production,
    /// Hardware-free run with its own names, so it never collides with the installed app.
    Mock,
}

impl Kind {
    fn mutex(self) -> PCWSTR {
        match self {
            Self::Production => w!("Local\\JonsboTH.Gui"),
            Self::Mock => w!("Local\\JonsboTH.Tray.Mock"),
        }
    }

    fn show_event(self) -> PCWSTR {
        match self {
            Self::Production => w!("Local\\JonsboTH.Gui.Show"),
            Self::Mock => w!("Local\\JonsboTH.Tray.Mock.Show"),
        }
    }
}

fn close(h: HANDLE) {
    if !h.is_invalid() && !h.0.is_null() {
        // SAFETY: a handle this module created, closed exactly once.
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

#[derive(Debug)]
pub enum GuardError {
    /// Held by another process (another session, the old service, a diagnostic run).
    Busy,
    Os(String),
}

/// Exclusive right to talk to the display; released on drop.
pub struct HardwareGuard(HANDLE);

impl HardwareGuard {
    pub fn acquire() -> Result<Self, GuardError> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: valid SDDL literal; the descriptor is freed below.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                GLOBAL_SDDL,
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        }
        .map_err(|e| GuardError::Os(format!("build security descriptor: {e}")))?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        // SAFETY: valid NUL-terminated name and attributes that outlive the call.
        let result = unsafe {
            let r = CreateMutexW(Some(&sa), false, w!("Global\\JonsboTH.Instance"));
            let existed = GetLastError() == ERROR_ALREADY_EXISTS;
            (r, existed)
        };
        // SAFETY: allocated by the conversion call above.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
        match result {
            (Ok(h), false) => Ok(Self(h)),
            (Ok(h), true) => {
                close(h);
                Err(GuardError::Busy)
            }
            // The old service created it at a higher integrity level: also "taken".
            (Err(e), _) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => Err(GuardError::Busy),
            (Err(e), _) => Err(GuardError::Os(e.to_string())),
        }
    }
}

impl Drop for HardwareGuard {
    fn drop(&mut self) {
        close(self.0);
    }
}

/// Held by the first app of a session for its whole life.
pub struct Primary {
    local: HANDLE,
    /// Auto-reset event a later launch signals.
    show: HANDLE,
    _hardware: Option<HardwareGuard>,
}

pub enum Acquired {
    Primary(Primary),
    /// The app already runs in this session (it was asked to show itself when `signal`).
    AlreadyRunning,
    /// Another session, or the previous service, owns the display.
    Busy,
    Error(String),
}

/// Becomes the primary instance of this session. `signal` asks a running instance to show
/// its window (not wanted for the sign-in launch).
pub fn acquire(kind: Kind, signal: bool) -> Acquired {
    // SAFETY: valid NUL-terminated names; handles are closed by `Primary::drop`.
    unsafe {
        let mutex = CreateMutexW(None, false, kind.mutex());
        let exists = mutex.is_err() || GetLastError() == ERROR_ALREADY_EXISTS;
        if exists {
            if let Ok(h) = mutex {
                close(h);
            }
            if signal && let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, kind.show_event()) {
                let _ = SetEvent(ev);
                close(ev);
            }
            return Acquired::AlreadyRunning;
        }
        let local = mutex.unwrap_or_default();
        let hardware = match kind {
            Kind::Production => match HardwareGuard::acquire() {
                Ok(g) => Some(g),
                Err(GuardError::Busy) => {
                    close(local);
                    return Acquired::Busy;
                }
                Err(GuardError::Os(e)) => {
                    close(local);
                    return Acquired::Error(e);
                }
            },
            Kind::Mock => None,
        };
        // Without the event a second launch just cannot raise us; keep running.
        let show = CreateEventW(None, false, false, kind.show_event()).unwrap_or_default();
        Acquired::Primary(Primary {
            local,
            show,
            _hardware: hardware,
        })
    }
}

impl Primary {
    /// True once per request from a later launch.
    pub fn show_requested(&self) -> bool {
        if self.show.is_invalid() || self.show.0.is_null() {
            return false;
        }
        // SAFETY: the event handle stays valid until `drop`.
        unsafe { WaitForSingleObject(self.show, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Primary {
    fn drop(&mut self) {
        close(self.show);
        close(self.local);
    }
}
