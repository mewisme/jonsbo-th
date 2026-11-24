//! HID discovery and output. Discovery and `open` never write to the device.
// Items are wired up by the sensor/engine/write-test commits that follow.
#![allow(dead_code)]

use hidapi::{HidApi, HidDevice};
use jonsbo_th_core::protocol::{
    self, DescriptorError, DeviceProfile, REPORT_LEN, VID, validate_descriptor,
};
use std::ffi::CString;

/// Errors from opening or writing a display.
#[derive(Debug)]
pub enum DeviceError {
    Hid(String),
    Descriptor(DescriptorError),
    ShortWrite(usize),
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hid(e) => write!(f, "HID error: {e}"),
            Self::Descriptor(e) => write!(f, "descriptor rejected: {e}"),
            Self::ShortWrite(n) => write!(f, "short write: {n} of {REPORT_LEN} bytes"),
        }
    }
}

impl std::error::Error for DeviceError {}

/// Sink for output reports.
pub trait Display: Send {
    fn write(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), DeviceError>;
}

/// A matched HID interface.
#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub profile: &'static DeviceProfile,
}

/// Every HID interface with the Jonsbo VID, matched or not (for `probe`).
pub struct Candidate {
    pub path: CString,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub profile: Option<&'static DeviceProfile>,
}

/// Lists all interfaces with VID `0x5131`. Read-only.
pub fn candidates(api: &HidApi) -> Vec<Candidate> {
    api.device_list()
        .filter(|d| d.vendor_id() == VID)
        .map(|d| Candidate {
            path: d.path().to_owned(),
            vid: d.vendor_id(),
            pid: d.product_id(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            product: d.product_string().map(str::to_owned),
            serial: d.serial_number().map(str::to_owned),
            profile: protocol::profile_for(
                d.vendor_id(),
                d.product_id(),
                d.usage_page(),
                d.usage(),
            ),
        })
        .collect()
}

/// Interfaces that match a supported profile. Read-only.
pub fn discover(api: &HidApi) -> Vec<DeviceInfo> {
    candidates(api)
        .into_iter()
        .filter_map(|c| {
            Some(DeviceInfo {
                path: c.path.to_string_lossy().into_owned(),
                vid: c.vid,
                pid: c.pid,
                usage_page: c.usage_page,
                usage: c.usage,
                product: c.product,
                serial: c.serial,
                profile: c.profile?,
            })
        })
        .collect()
}

/// Reads the report descriptor of an opened device.
pub fn read_descriptor(dev: &HidDevice) -> Result<Vec<u8>, DeviceError> {
    let mut buf = [0u8; hidapi::MAX_REPORT_DESCRIPTOR_SIZE];
    let n = dev
        .get_report_descriptor(&mut buf)
        .map_err(|e| DeviceError::Hid(e.to_string()))?;
    Ok(buf[..n].to_vec())
}

/// An opened, descriptor-validated display.
pub struct HidDisplay {
    dev: HidDevice,
}

/// Opens `info` and validates its descriptor before returning. Never writes.
pub fn open(api: &HidApi, info: &DeviceInfo) -> Result<HidDisplay, DeviceError> {
    let path = CString::new(info.path.as_str()).map_err(|e| DeviceError::Hid(e.to_string()))?;
    let dev = api
        .open_path(&path)
        .map_err(|e| DeviceError::Hid(e.to_string()))?;
    validate_descriptor(&read_descriptor(&dev)?).map_err(DeviceError::Descriptor)?;
    Ok(HidDisplay { dev })
}

impl Display for HidDisplay {
    fn write(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), DeviceError> {
        let n = self
            .dev
            .write(report)
            .map_err(|e| DeviceError::Hid(e.to_string()))?;
        if n == REPORT_LEN {
            Ok(())
        } else {
            Err(DeviceError::ShortWrite(n))
        }
    }
}

/// Records frames instead of writing them.
#[derive(Default)]
pub struct MockDisplay {
    pub frames: Vec<[u8; REPORT_LEN]>,
}

impl Display for MockDisplay {
    fn write(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), DeviceError> {
        self.frames.push(*report);
        Ok(())
    }
}
