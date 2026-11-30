//! Intel CPU package temperature through the signed PawnIO driver and its IntelMSR module.
//!
//! Package temperature = TjMax (IA32_TEMPERATURE_TARGET[23:16]) - readout
//! (IA32_PACKAGE_THERM_STATUS[22:16]). The TCC offset is not subtracted.

use super::{Source, SourceError};
use jonsbo_th_core::source::SourceKind;
use std::ffi::c_void;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, GENERIC_READ,
    GENERIC_WRITE, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::w;

const IOCTL_PIO_LOAD_BINARY: u32 = 0xA1B2_2084;
const IOCTL_PIO_EXECUTE_FN: u32 = 0xA1B2_2104;
const FN_NAME_LEN: usize = 32;
const MSR_TEMPERATURE_TARGET: u64 = 0x1A2;
const MSR_PACKAGE_THERM_STATUS: u64 = 0x1B1;
const INTEL_MSR: &[u8] = include_bytes!("../../../../assets/pawnio/IntelMSR.bin");

/// Opened PawnIO device with IntelMSR loaded.
pub struct PawnIoIntelPackage {
    handle: HANDLE,
    tjmax: u8,
}

// SAFETY: a device HANDLE may be used from any thread; access is serialised by `&mut self`.
unsafe impl Send for PawnIoIntelPackage {}

fn win32(e: &windows::core::Error) -> u32 {
    (e.code().0 as u32) & 0xFFFF
}

/// CPUID gate: GenuineIntel and package thermal management (leaf 6 EAX bit 6).
fn cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::__cpuid;
        {
            let l0 = __cpuid(0);
            let vendor = [
                l0.ebx.to_le_bytes(),
                l0.edx.to_le_bytes(),
                l0.ecx.to_le_bytes(),
            ]
            .concat();
            vendor == b"GenuineIntel" && l0.eax >= 6 && __cpuid(6).eax & (1 << 6) != 0
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// Builds the EXECUTE_FN input: NUL-padded name then one u64 argument.
fn execute_input(name: &str, arg: u64) -> [u8; FN_NAME_LEN + 8] {
    assert!(name.len() <= FN_NAME_LEN, "PawnIO function name too long");
    let mut buf = [0u8; FN_NAME_LEN + 8];
    buf[..name.len()].copy_from_slice(name.as_bytes());
    buf[FN_NAME_LEN..].copy_from_slice(&arg.to_le_bytes());
    buf
}

fn tjmax_from(msr: u64) -> u8 {
    (msr >> 16) as u8
}

/// `Err(raw readout)` when the "reading valid" bit (31) is clear.
fn readout_from(msr: u64) -> Result<u8, i32> {
    if msr & (1 << 31) == 0 {
        return Err(-1);
    }
    Ok(((msr >> 16) & 0x7F) as u8)
}

fn ioctl(h: HANDLE, code: u32, input: &[u8], out: Option<&mut [u8; 8]>) -> Result<(), SourceError> {
    let mut returned = 0u32;
    let (optr, olen) = match out {
        Some(o) => (Some(o.as_mut_ptr().cast::<c_void>()), 8),
        None => (None, 0),
    };
    // SAFETY: pointers and lengths describe live buffers for the duration of the call.
    unsafe {
        DeviceIoControl(
            h,
            code,
            Some(input.as_ptr().cast::<c_void>()),
            input.len() as u32,
            optr,
            olen,
            Some(&mut returned),
            None,
        )
    }
    .map_err(|e| SourceError::Io(e.code().0 as u32))
}

impl PawnIoIntelPackage {
    pub fn open() -> Result<Self, SourceError> {
        if !cpu_supported() {
            return Err(SourceError::UnsupportedCpu);
        }
        // SAFETY: valid NUL-terminated wide path; other pointers are None.
        let handle = unsafe {
            CreateFileW(
                w!(r"\\?\GLOBALROOT\Device\PawnIO"),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
        .map_err(|e| match win32(&e) {
            c if c == ERROR_FILE_NOT_FOUND.0 || c == ERROR_PATH_NOT_FOUND.0 => {
                SourceError::DriverMissing
            }
            c if c == ERROR_ACCESS_DENIED.0 => SourceError::AccessDenied,
            c => SourceError::Io(c),
        })?;
        let mut s = Self { handle, tjmax: 0 };
        // Drop closes the handle on every early return below.
        ioctl(handle, IOCTL_PIO_LOAD_BINARY, INTEL_MSR, None)
            .map_err(|_| SourceError::UnsupportedCpu)?;
        let target = s.read_msr(MSR_TEMPERATURE_TARGET)?;
        let tjmax = tjmax_from(target);
        if !(80..=115).contains(&tjmax) {
            return Err(SourceError::Implausible(i32::from(tjmax)));
        }
        s.tjmax = tjmax;
        Ok(s)
    }

    pub fn tjmax(&self) -> u8 {
        self.tjmax
    }

    fn read_msr(&self, msr: u64) -> Result<u64, SourceError> {
        let mut out = [0u8; 8];
        ioctl(
            self.handle,
            IOCTL_PIO_EXECUTE_FN,
            &execute_input("ioctl_read_msr", msr),
            Some(&mut out),
        )?;
        Ok(u64::from_le_bytes(out))
    }
}

impl Drop for PawnIoIntelPackage {
    fn drop(&mut self) {
        // SAFETY: handle was opened by `open` and is closed exactly once.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

impl Source for PawnIoIntelPackage {
    fn kind(&self) -> SourceKind {
        SourceKind::CpuTemp
    }

    fn name(&self) -> &'static str {
        "PawnIO IntelMSR (CPU Package)"
    }

    fn read(&mut self) -> Result<f32, SourceError> {
        let status = self.read_msr(MSR_PACKAGE_THERM_STATUS)?;
        let readout = readout_from(status).map_err(SourceError::Implausible)?;
        let temp = i32::from(self.tjmax) - i32::from(readout);
        if !(0..=125).contains(&temp) {
            return Err(SourceError::Implausible(temp));
        }
        Ok(temp as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn module_blob_matches_source_md() {
        let digest: String = Sha256::digest(INTEL_MSR)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let source = include_str!("../../../../assets/pawnio/SOURCE.md");
        assert!(
            source.contains(&digest),
            "IntelMSR.bin hash {digest} not recorded in SOURCE.md"
        );
    }

    #[test]
    fn execute_input_layout() {
        let b = execute_input("ioctl_read_msr", 0x1B1);
        assert_eq!(&b[..14], b"ioctl_read_msr");
        assert!(b[14..32].iter().all(|&x| x == 0));
        assert_eq!(u64::from_le_bytes(b[32..].try_into().unwrap()), 0x1B1);
    }

    #[test]
    fn msr_decoding() {
        assert_eq!(tjmax_from(0x0064_0000), 100);
        assert_eq!(readout_from(0x8023_0000), Ok(0x23));
        assert_eq!(readout_from(0x0023_0000), Err(-1));
        // bits above 22 must not leak into the readout
        assert_eq!(readout_from(0x80FF_0000), Ok(0x7F));
    }
}
