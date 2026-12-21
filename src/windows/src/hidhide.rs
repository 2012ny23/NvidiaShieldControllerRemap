//! HidHide client (IOCTLs on `\\.\HidHide`), with ownership tracking so that only entries
//! created by NvidiaShieldControllerRemap are ever removed.

use crate::hid::Suppressor;
use crate::wstr::{last_error_string, wide, OwnedHandle};
use nvidiashieldcontrollerremap_core::hidhide::*;
use std::path::PathBuf;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::GENERIC_READ;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

pub struct HidHide {
    record_path: PathBuf,
    force_enable: Mutex<bool>,
    lock: Mutex<()>,
}

fn open_control() -> Result<OwnedHandle, String> {
    let p = wide(CONTROL_DEVICE);
    let h = unsafe {
        CreateFileW(
            p.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    let h = OwnedHandle(h);
    if h.is_valid() {
        Ok(h)
    } else {
        Err(format!("HidHide control device not available: {}", last_error_string()))
    }
}

fn get_list(h: &OwnedHandle, code: u32) -> Result<Vec<String>, String> {
    unsafe {
        let mut needed = 0u32;
        if DeviceIoControl(h.0, code, std::ptr::null(), 0, std::ptr::null_mut(), 0, &mut needed, std::ptr::null_mut())
            == 0
        {
            return Err(format!("HidHide query failed: {}", last_error_string()));
        }
        let mut buf = vec![0u16; (needed as usize / 2).max(1)];
        let size = (buf.len() * 2) as u32;
        if DeviceIoControl(
            h.0,
            code,
            std::ptr::null(),
            0,
            buf.as_mut_ptr().cast(),
            size,
            &mut needed,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(format!("HidHide query failed: {}", last_error_string()));
        }
        buf.truncate(needed as usize / 2);
        Ok(decode_multi_sz(&buf))
    }
}

fn set_list(h: &OwnedHandle, code: u32, items: &[String]) -> Result<(), String> {
    let buf = encode_multi_sz(items);
    unsafe {
        let mut needed = 0u32;
        if DeviceIoControl(
            h.0,
            code,
            buf.as_ptr().cast(),
            (buf.len() * 2) as u32,
            std::ptr::null_mut(),
            0,
            &mut needed,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(format!("HidHide update failed: {}", last_error_string()));
        }
    }
    Ok(())
}

fn get_bool(h: &OwnedHandle, code: u32) -> Result<bool, String> {
    let mut b: u8 = 0;
    let mut needed = 0u32;
    unsafe {
        if DeviceIoControl(
            h.0,
            code,
            std::ptr::null(),
            0,
            (&mut b as *mut u8).cast(),
            1,
            &mut needed,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(format!("HidHide query failed: {}", last_error_string()));
        }
    }
    Ok(b != 0)
}

fn set_bool(h: &OwnedHandle, code: u32, v: bool) -> Result<(), String> {
    let b: u8 = v as u8;
    let mut needed = 0u32;
    unsafe {
        if DeviceIoControl(
            h.0,
            code,
            (&b as *const u8).cast(),
            1,
            std::ptr::null_mut(),
            0,
            &mut needed,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(format!("HidHide update failed: {}", last_error_string()));
        }
    }
    Ok(())
}

/// Result of a hide request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HideOutcome {
    /// At least one entry was newly added to the device list.
    pub newly_added: bool,
    /// Cloaking is active, i.e. the devices are actually hidden.
    pub active: bool,
}

impl HidHide {
    /// Returns `None` if HidHide is not installed.
    pub fn connect(record_path: PathBuf, force_enable: bool) -> Option<HidHide> {
        open_control().ok()?;
        Some(HidHide { record_path, force_enable: Mutex::new(force_enable), lock: Mutex::new(()) })
    }

    pub fn set_force_enable(&self, v: bool) {
        *self.force_enable.lock().unwrap_or_else(|e| e.into_inner()) = v;
    }

    fn record(&self) -> OwnershipRecord {
        std::fs::read_to_string(&self.record_path).map(|t| OwnershipRecord::parse(&t)).unwrap_or_default()
    }

    fn save(&self, r: &OwnershipRecord) {
        if let Some(d) = self.record_path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = std::fs::write(&self.record_path, r.to_text()) {
            log::warn!("cannot save HidHide ownership record {}: {e}", self.record_path.display());
        }
    }

    /// Ensures `image` (an NT image path) may see hidden devices, honouring inverse mode.
    pub fn ensure_whitelisted(&self, image: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let h = open_control()?;
        let inverse = get_bool(&h, IOCTL_GET_WLINVERSE)?;
        let current = get_list(&h, IOCTL_GET_WHITELIST)?;
        if let Some(new) = plan_whitelist(&current, image, inverse) {
            set_list(&h, IOCTL_SET_WHITELIST, &new)?;
            if !inverse {
                let mut r = self.record();
                r.add_application(image);
                self.save(&r);
            }
            log::info!(
                "HidHide: {} {image}",
                if inverse { "removed from block-list (inverse mode):" } else { "whitelisted" }
            );
        }
        Ok(())
    }

    /// Adds devices to the device list and makes sure cloaking is on (see
    /// [`may_enable_cloaking`]).
    pub fn hide_devices(&self, ids: &[String]) -> Result<HideOutcome, String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let h = open_control()?;
        let current = get_list(&h, IOCTL_GET_BLACKLIST)?;
        let mut rec = self.record();
        let mut newly_added = false;
        if let Some(new) = plan_add(&current, ids) {
            set_list(&h, IOCTL_SET_BLACKLIST, &new)?;
            newly_added = true;
        }
        for id in ids {
            rec.add_device(id);
        }
        let mut active = get_bool(&h, IOCTL_GET_ACTIVE)?;
        if !active {
            let list = get_list(&h, IOCTL_GET_BLACKLIST)?;
            let force = *self.force_enable.lock().unwrap_or_else(|e| e.into_inner());
            if may_enable_cloaking(&list, &rec.devices, force) {
                set_bool(&h, IOCTL_SET_ACTIVE, true)?;
                rec.enabled_cloaking = true;
                active = true;
                log::info!("HidHide: cloaking enabled");
            } else {
                log::warn!(
                    "HidHide cloaking is off and other applications have devices on its list; not enabling it \
                     (set windows.force_enable_hidhide = true to override). The SHIELD controller stays visible."
                );
            }
        }
        self.save(&rec);
        Ok(HideOutcome { newly_added, active })
    }

    /// Removes the given devices (only if we added them).
    pub fn unhide_devices(&self, ids: &[String]) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let h = open_control()?;
        let mut rec = self.record();
        let ours: Vec<String> =
            ids.iter().filter(|i| rec.devices.iter().any(|d| d.eq_ignore_ascii_case(i))).cloned().collect();
        let current = get_list(&h, IOCTL_GET_BLACKLIST)?;
        if let Some(new) = plan_remove(&current, &ours) {
            set_list(&h, IOCTL_SET_BLACKLIST, &new)?;
        }
        rec.devices.retain(|d| !ours.iter().any(|o| o.eq_ignore_ascii_case(d)));
        let remaining = get_list(&h, IOCTL_GET_BLACKLIST)?;
        if should_disable_cloaking(&rec, &remaining) {
            set_bool(&h, IOCTL_SET_ACTIVE, false)?;
            rec.enabled_cloaking = false;
        }
        self.save(&rec);
        Ok(())
    }

    /// Removes every device entry we own (and, with `applications`, our whitelist entries).
    pub fn restore_all(&self, applications: bool) -> Result<(), String> {
        let rec = self.record();
        self.unhide_devices(&rec.devices)?;
        if applications {
            let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            let h = open_control()?;
            let mut rec = self.record();
            let current = get_list(&h, IOCTL_GET_WHITELIST)?;
            if let Some(new) = plan_remove(&current, &rec.applications) {
                set_list(&h, IOCTL_SET_WHITELIST, &new)?;
            }
            rec.applications.clear();
            self.save(&rec);
        }
        Ok(())
    }
}

impl Suppressor for HidHide {
    fn hide(&self, ids: &[String]) -> Result<bool, String> {
        self.hide_devices(ids).map(|o| o.active)
    }

    fn unhide(&self, ids: &[String]) {
        if let Err(e) = self.unhide_devices(ids) {
            log::warn!("HidHide: could not unhide devices: {e}");
        }
    }
}
