//! Where the app keeps its files. Production paths come from the Windows known-folder API
//! (never from environment variables) and are used only after the trust checks in
//! [`crate::trust`]; a mock data directory (dry-run mode) is used as given.

use crate::trust;
use jonsbo_th_core::config::Config;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::ERROR_ALREADY_EXISTS;
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_ProgramData, FOLDERID_ProgramFiles, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::core::{GUID, HSTRING, w};

/// Owner Administrators; SYSTEM and Administrators full control, Users read-only.
const DATA_DIR_SDDL: windows::core::PCWSTR =
    w!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;BU)");

pub struct DataPaths {
    pub config: PathBuf,
    pub logs: PathBuf,
    pub theme: PathBuf,
    /// Apply the trust checks before reading or appending existing files.
    pub secure: bool,
}

pub fn known_folder(id: &GUID) -> Result<PathBuf, String> {
    // SAFETY: `id` is a valid GUID; the returned string is freed with CoTaskMemFree below.
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }
        .map_err(|e| format!("known folder: {e}"))?;
    // SAFETY: NUL-terminated string just returned by the shell.
    let text = unsafe { path.to_string() };
    // SAFETY: allocated by the shell with the COM allocator.
    unsafe { CoTaskMemFree(Some(path.0.cast())) };
    Ok(PathBuf::from(
        text.map_err(|e| format!("known folder: {e}"))?,
    ))
}

/// `%ProgramFiles%\JonsboTH\jonsbo-th.exe`, the only place sign-in startup may point at.
pub fn trusted_exe() -> Result<PathBuf, String> {
    Ok(known_folder(&FOLDERID_ProgramFiles)?
        .join("JonsboTH")
        .join("jonsbo-th.exe"))
}

fn create_secured_dir(dir: &Path) -> Result<(), String> {
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: valid SDDL literal; the descriptor is freed by the guard.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            DATA_DIR_SDDL,
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .map_err(|e| format!("build security descriptor: {e}"))?;
    let _guard = trust::LocalMem(sd.0);
    let sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: `sa` and the wide path are live for the call.
    match unsafe { CreateDirectoryW(&HSTRING::from(dir.as_os_str()), Some(&sa)) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() => Ok(()),
        Err(e) => Err(format!("create {}: {e}", dir.display())),
    }
}

/// Creates `dir` with the protected DACL when it is missing, then insists on the trust
/// policy whether or not it was already there. Nothing existing is repaired or moved.
fn ensure_trusted_dir(dir: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(dir).is_err() {
        create_secured_dir(dir)?;
    }
    trust::check_dir(dir)
}

/// `%ProgramData%\JonsboTH` (config, logs) and `%LOCALAPPDATA%\Jonsbo TH\gui.toml` (theme).
pub fn production() -> Result<DataPaths, String> {
    let dir = known_folder(&FOLDERID_ProgramData)?.join("JonsboTH");
    ensure_trusted_dir(&dir)?;
    let logs = dir.join("logs");
    if std::fs::symlink_metadata(&logs).is_err() {
        std::fs::create_dir(&logs).map_err(|e| format!("create {}: {e}", logs.display()))?;
    }
    trust::check_dir(&logs)?;
    let paths = DataPaths {
        config: dir.join("config.toml"),
        theme: known_folder(&FOLDERID_LocalAppData)?
            .join("Jonsbo TH")
            .join("gui.toml"),
        logs,
        secure: true,
    };
    trust::check_file(&paths.logs.join("jonsbo_th.log"))?;
    Ok(paths)
}

/// Everything inside an existing directory chosen for a hardware-free run.
pub fn mock(dir: &Path) -> Result<DataPaths, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not an existing directory", dir.display()));
    }
    let logs = dir.join("logs");
    std::fs::create_dir_all(&logs).map_err(|e| format!("create {}: {e}", logs.display()))?;
    Ok(DataPaths {
        config: dir.join("config.toml"),
        theme: dir.join("gui.toml"),
        logs,
        secure: false,
    })
}

impl DataPaths {
    /// Loads the config (defaults when the file does not exist yet).
    pub fn read_config(&self) -> Result<Config, String> {
        if self.secure {
            trust::check_file(&self.config)?;
        }
        Config::load(&self.config).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_paths_stay_inside_the_directory() {
        let d = tempfile::tempdir().unwrap();
        let p = mock(d.path()).unwrap();
        for f in [&p.config, &p.logs, &p.theme] {
            assert!(f.starts_with(d.path()));
        }
        assert!(p.logs.is_dir());
        assert_eq!(p.read_config().unwrap(), Config::default());
        assert!(mock(&d.path().join("missing")).is_err());
    }

    #[test]
    fn known_folders_resolve() {
        assert!(known_folder(&FOLDERID_ProgramData).unwrap().is_absolute());
        assert!(trusted_exe().unwrap().ends_with("JonsboTH\\jonsbo-th.exe"));
    }
}
