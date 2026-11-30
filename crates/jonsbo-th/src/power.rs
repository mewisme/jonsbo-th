//! Sleep and wake notifications for the display thread.
//!
//! The callback runs on a system thread and only queues a command; it needs no window, so it
//! works while the app is hidden in the tray.

use crate::runtime::RuntimeCommand;
use jonsbo_th_engine::engine::Command;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, PowerRegisterSuspendResumeNotification,
    PowerUnregisterSuspendResumeNotification,
};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;

const PBT_APMSUSPEND: u32 = 0x4;
const PBT_APMRESUMECRITICAL: u32 = 0x6;
const PBT_APMRESUMESUSPEND: u32 = 0x7;
const PBT_APMRESUMEAUTOMATIC: u32 = 0x12;

/// Lives for the whole process so the callback never sees a freed pointer.
static SENDER: OnceLock<Sender<RuntimeCommand>> = OnceLock::new();

/// What a power broadcast means for the engine.
pub fn command_for(event: u32) -> Option<Command> {
    match event {
        PBT_APMSUSPEND => Some(Command::Suspend),
        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL => {
            Some(Command::Resume)
        }
        _ => None,
    }
}

unsafe extern "system" fn on_power(
    _context: *const c_void,
    event: u32,
    _setting: *const c_void,
) -> u32 {
    if let (Some(cmd), Some(tx)) = (command_for(event), SENDER.get()) {
        let _ = tx.send(RuntimeCommand::Engine(cmd));
    }
    ERROR_SUCCESS.0
}

/// An active subscription; unsubscribes on drop.
pub struct Subscription(HPOWERNOTIFY);

impl Subscription {
    pub fn register(tx: Sender<RuntimeCommand>) -> Result<Self, String> {
        let _ = SENDER.set(tx);
        let params = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_power),
            Context: std::ptr::null_mut(),
        };
        let mut handle = std::ptr::null_mut();
        // SAFETY: `params` outlives the call (the system copies what it needs); the handle is
        // released in `drop`.
        let rc = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw const params).cast_mut().cast()),
                &mut handle,
            )
        };
        if rc.0 != 0 {
            return Err(format!(
                "PowerRegisterSuspendResumeNotification failed: error {}",
                rc.0
            ));
        }
        Ok(Self(HPOWERNOTIFY(handle as isize)))
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful registration and is released once.
        unsafe {
            let _ = PowerUnregisterSuspendResumeNotification(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suspend_and_every_resume_flavour_map_to_commands() {
        assert!(matches!(
            command_for(PBT_APMSUSPEND),
            Some(Command::Suspend)
        ));
        for e in [
            PBT_APMRESUMEAUTOMATIC,
            PBT_APMRESUMESUSPEND,
            PBT_APMRESUMECRITICAL,
        ] {
            assert!(matches!(command_for(e), Some(Command::Resume)));
        }
        assert!(command_for(0xA).is_none(), "power status change is ignored");
    }
}
