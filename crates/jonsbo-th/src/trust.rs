//! Trust policy for what an elevated Jonsbo TH reads, writes or registers to run at sign-in:
//! the object must not be a link, must belong to SYSTEM, Administrators or TrustedInstaller,
//! and nobody else may be allowed more than read and execute.

use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
    DACL_SECURITY_INFORMATION, GetAce, GetAclInformation, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID,
};
use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
use windows::core::{HSTRING, PWSTR};

const SID_SYSTEM: &str = "S-1-5-18";
const SID_ADMINISTRATORS: &str = "S-1-5-32-544";
const SID_TRUSTED_INSTALLER: &str =
    "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

const FILE_GENERIC_READ: u32 = 0x0012_0089;
const FILE_GENERIC_EXECUTE: u32 = 0x0012_00A0;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_EXECUTE: u32 = 0x2000_0000;
/// Everything an untrusted principal may be granted.
const READ_EXECUTE: u32 = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE | GENERIC_READ | GENERIC_EXECUTE;

const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const ACCESS_DENIED_ACE_TYPE: u8 = 1;
const INHERIT_ONLY_ACE: u8 = 0x08;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// Frees a `LocalAlloc`-family allocation on drop.
pub struct LocalMem(pub *mut core::ffi::c_void);

impl Drop for LocalMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: allocated by a Win32 call documented to require `LocalFree`.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0)));
            }
        }
    }
}

pub fn sid_to_string(sid: PSID) -> Result<String, String> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` is a valid SID; the string is freed by the guard.
    unsafe { ConvertSidToStringSidW(sid, &mut text) }.map_err(|e| format!("format SID: {e}"))?;
    let _guard = LocalMem(text.0.cast());
    // SAFETY: NUL-terminated string just produced by the conversion call.
    unsafe { text.to_string() }.map_err(|e| format!("SID text: {e}"))
}

fn is_trusted_principal(sid: &str) -> bool {
    sid == SID_SYSTEM || sid == SID_ADMINISTRATORS || sid == SID_TRUSTED_INSTALLER
}

/// Applies the owner and DACL policy to a descriptor's parts. `dacl` must belong to a
/// descriptor that outlives the call.
pub fn check_security(owner: PSID, dacl: *const ACL) -> Result<(), String> {
    let owner = sid_to_string(owner)?;
    if !is_trusted_principal(&owner) {
        return Err(format!("owned by {owner}"));
    }
    if dacl.is_null() {
        return Err("has no DACL, so everyone has full access".into());
    }
    let mut size = ACL_SIZE_INFORMATION::default();
    // SAFETY: `dacl` is a valid ACL; `size` is a live out-buffer of the stated length.
    unsafe {
        GetAclInformation(
            dacl,
            (&raw mut size).cast(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    }
    .map_err(|e| format!("read ACL: {e}"))?;
    for i in 0..size.AceCount {
        let mut ace: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `i` is below the ACE count and `ace` is a live out-pointer.
        unsafe { GetAce(dacl, i, &mut ace) }.map_err(|e| format!("read ACE: {e}"))?;
        // SAFETY: GetAce returned a pointer to an ACE inside the ACL; ACEs are only 4-byte
        // aligned and start with an ACE_HEADER, so read it unaligned.
        let header = unsafe { std::ptr::read_unaligned(ace.cast::<ACE_HEADER>()) };
        match header.AceType {
            ACCESS_DENIED_ACE_TYPE => continue,
            ACCESS_ALLOWED_ACE_TYPE => {}
            other => return Err(format!("has an unsupported access control entry ({other})")),
        }
        if header.AceFlags & INHERIT_ONLY_ACE != 0 {
            continue;
        }
        let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
        // SAFETY: an allow ACE is a header, a mask and a SID; the SID starts at `SidStart`.
        let (mask, sid) = unsafe {
            (
                std::ptr::read_unaligned(&raw const (*ace).Mask),
                PSID((&raw mut (*ace).SidStart).cast()),
            )
        };
        let sid = sid_to_string(sid)?;
        if !is_trusted_principal(&sid) && mask & !READ_EXECUTE != 0 {
            return Err(format!("{sid} is allowed more than read and execute"));
        }
    }
    Ok(())
}

fn is_link(meta: &std::fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn hard_links(path: &Path) -> Result<u32, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is valid while `file` lives; `info` is a live out-buffer.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(|e| e.to_string())?;
    Ok(info.nNumberOfLinks)
}

/// Owner and DACL of `path`, judged by [`check_security`].
fn check_path_security(path: &Path) -> Result<(), String> {
    let mut owner = PSID::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: out-pointers are live locals; `owner` and `dacl` point into `sd`, which the
    // guard frees only after the check.
    let rc = unsafe {
        GetNamedSecurityInfoW(
            &HSTRING::from(path.as_os_str()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut dacl),
            None,
            &mut sd,
        )
    };
    let _guard = LocalMem(sd.0);
    if rc != ERROR_SUCCESS {
        return Err(format!("cannot read its security: error {}", rc.0));
    }
    check_security(owner, dacl)
}

/// An existing directory that is safe to trust.
pub fn check_dir(path: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if is_link(&meta) || !meta.is_dir() {
        return Err(format!("{} is a link or not a directory", path.display()));
    }
    check_path_security(path).map_err(|e| format!("{} {e}", path.display()))
}

/// A file that is safe to trust. A missing file is fine: the caller will create it.
pub fn check_file(path: &Path) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if is_link(&meta) || !meta.is_file() {
        return Err(format!(
            "{} is a link or not a regular file",
            path.display()
        ));
    }
    match hard_links(path) {
        Ok(1) => {}
        Ok(n) => return Err(format!("{} has {n} hard links", path.display())),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    check_path_security(path).map_err(|e| format!("{} {e}", path.display()))
}

/// Like [`check_file`] but the file must exist.
pub fn check_existing_file(path: &Path) -> Result<(), String> {
    std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    check_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{GetSecurityDescriptorDacl, GetSecurityDescriptorOwner};
    use windows::core::{BOOL, HSTRING};

    fn verdict(sddl: &str) -> Result<(), String> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: valid SDDL string; the descriptor is freed by the guard.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(sddl),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        }
        .unwrap();
        let _g = LocalMem(sd.0);
        let mut owner = PSID::default();
        let (mut defaulted, mut present) = (BOOL::default(), BOOL::default());
        let mut dacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: out-pointers are live; results point into `sd`.
        unsafe {
            GetSecurityDescriptorOwner(sd, &mut owner, &mut defaulted).unwrap();
            GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted).unwrap();
        }
        check_security(owner, dacl)
    }

    #[test]
    fn administrators_own_and_users_may_only_read() {
        verdict("O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FRFX;;;BU)").unwrap();
        // Inherit-only entries do not apply to the object itself.
        verdict("O:SYD:P(A;;FA;;;SY)(A;OICIIO;FA;;;BU)").unwrap();
    }

    #[test]
    fn users_that_may_write_or_own_the_object_are_refused() {
        assert!(verdict("O:BAD:P(A;;FA;;;SY)(A;;FA;;;BU)").is_err());
        assert!(verdict("O:BAD:P(A;;FA;;;SY)(A;;FRFW;;;BU)").is_err());
        assert!(verdict("O:BUD:P(A;;FA;;;SY)(A;;FA;;;BA)").is_err());
        // A deny cannot make up for a broad allow.
        assert!(verdict("O:BAD:P(D;;FW;;;BU)(A;;FA;;;WD)").is_err());
    }
}
