//! Device node restart (DIF_PROPERTYCHANGE / DICS_PROPCHANGE).
//!
//! HidHide only blocks *new* opens. When a controller is hidden for the first time, restarting
//! its HID collection device nodes makes applications that already had it open lose their
//! handles; when the device returns it is hidden from them.

use crate::wstr::{last_error_string, wide};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;

pub fn restart(instance_id: &str) -> Result<(), String> {
    unsafe {
        let set = SetupDiCreateDeviceInfoList(std::ptr::null(), std::ptr::null_mut());
        if set == -1 {
            return Err(format!("SetupDiCreateDeviceInfoList: {}", last_error_string()));
        }
        let result = (|| {
            let mut data: SP_DEVINFO_DATA = std::mem::zeroed();
            data.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            let id = wide(instance_id);
            if SetupDiOpenDeviceInfoW(set, id.as_ptr(), std::ptr::null_mut(), 0, &mut data) == 0 {
                return Err(format!("SetupDiOpenDeviceInfo({instance_id}): {}", last_error_string()));
            }
            let params = SP_PROPCHANGE_PARAMS {
                ClassInstallHeader: SP_CLASSINSTALL_HEADER {
                    cbSize: std::mem::size_of::<SP_CLASSINSTALL_HEADER>() as u32,
                    InstallFunction: DIF_PROPERTYCHANGE,
                },
                StateChange: DICS_PROPCHANGE,
                Scope: DICS_FLAG_CONFIGSPECIFIC,
                HwProfile: 0,
            };
            if SetupDiSetClassInstallParamsW(
                set,
                &data,
                &params.ClassInstallHeader,
                std::mem::size_of::<SP_PROPCHANGE_PARAMS>() as u32,
            ) == 0
            {
                return Err(format!("SetupDiSetClassInstallParams: {}", last_error_string()));
            }
            if SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, set, &data) == 0 {
                return Err(format!("SetupDiCallClassInstaller: {}", last_error_string()));
            }
            Ok(())
        })();
        SetupDiDestroyDeviceInfoList(set);
        result
    }
}
