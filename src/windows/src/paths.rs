//! File locations and executable identity.

use crate::wstr::{from_wide, wide, OwnedHandle};
use std::path::PathBuf;
use windows_sys::Win32::Storage::FileSystem::*;

/// `%ProgramData%\NvidiaShieldControllerRemap`
pub fn data_dir() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
        .join("NvidiaShieldControllerRemap")
}

pub fn config_path() -> PathBuf {
    std::env::var_os("NVIDIASHIELDCONTROLLERREMAP_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir().join("config.toml"))
}

pub fn log_path() -> PathBuf {
    data_dir().join("logs").join("nvidiashieldcontrollerremap.log")
}

pub fn hidhide_record_path() -> PathBuf {
    data_dir().join("hidhide-ownership.toml")
}

/// NT image path of the running executable (`\Device\HarddiskVolumeN\...`), the exact form
/// HidHide's driver compares against. Derived from the *running* binary, so the whitelist can
/// never point at a build directory.
pub fn current_exe_nt_path() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let w = wide(&exe.to_string_lossy());
    let h = OwnedHandle(unsafe {
        CreateFileW(
            w.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    });
    if !h.is_valid() {
        return Err(format!("cannot open {}: {}", exe.display(), crate::wstr::last_error_string()));
    }
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(h.0, buf.as_mut_ptr(), buf.len() as u32, VOLUME_NAME_NT) };
    if n == 0 || n as usize >= buf.len() {
        return Err(format!("GetFinalPathNameByHandle: {}", crate::wstr::last_error_string()));
    }
    Ok(from_wide(&buf))
}
