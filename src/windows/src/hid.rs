//! HID enumeration and overlapped I/O.

use crate::wstr::{from_wide, last_error, wide, OwnedHandle};
use nvidiashieldcontrollerremap_core::engine::{DeviceError, ExitReason, PhysicalDevice, ReadOutcome};
use nvidiashieldcontrollerremap_core::{ids, protocol};
use std::sync::Arc;
use std::time::Duration;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

/// One HID top-level collection (Windows exposes each as its own device interface).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidInterface {
    pub path: String,
    pub instance_id: String,
    pub parent_instance_id: Option<String>,
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: u16,
    pub output_len: u16,
}

impl HidInterface {
    pub fn is_gamepad(&self) -> bool {
        self.usage_page == 0x01 && (self.usage == 0x05 || self.usage == 0x04)
    }

    pub fn is_mouse(&self) -> bool {
        self.usage_page == 0x01 && self.usage == 0x02
    }
}

/// Paths of all present HID interfaces.
pub fn list_interface_paths() -> Vec<String> {
    unsafe {
        let mut len = 0u32;
        if CM_Get_Device_Interface_List_SizeW(
            &mut len,
            &GUID_DEVINTERFACE_HID,
            std::ptr::null(),
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
            || len == 0
        {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(
            &GUID_DEVINTERFACE_HID,
            std::ptr::null(),
            buf.as_mut_ptr(),
            len,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
        {
            return Vec::new();
        }
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

fn instance_id_of_interface(path: &str) -> Option<String> {
    unsafe {
        let p = wide(path);
        let mut ty: DEVPROPTYPE = 0;
        let mut buf = vec![0u16; 512];
        let mut size = (buf.len() * 2) as u32;
        let r = CM_Get_Device_Interface_PropertyW(
            p.as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut ty,
            buf.as_mut_ptr().cast(),
            &mut size,
            0,
        );
        (r == CR_SUCCESS).then(|| from_wide(&buf))
    }
}

fn parent_instance_id(instance_id: &str) -> Option<String> {
    unsafe {
        let id = wide(instance_id);
        let mut inst = 0u32;
        if CM_Locate_DevNodeW(&mut inst, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
        let mut parent = 0u32;
        if CM_Get_Parent(&mut parent, inst, 0) != CR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; 512];
        (CM_Get_Device_IDW(parent, buf.as_mut_ptr(), buf.len() as u32, 0) == CR_SUCCESS).then(|| from_wide(&buf))
    }
}

fn open_handle(path: &str, access: u32, overlapped: bool) -> Result<OwnedHandle, u32> {
    let p = wide(path);
    let h = unsafe {
        CreateFileW(
            p.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            if overlapped { FILE_FLAG_OVERLAPPED } else { 0 },
            std::ptr::null_mut(),
        )
    };
    let h = OwnedHandle(h);
    if h.is_valid() {
        Ok(h)
    } else {
        Err(last_error())
    }
}

/// Queries one interface. Opens it with zero access rights, which works even when another
/// process holds it exclusively.
pub fn query(path: &str) -> Option<HidInterface> {
    // Cheap pre-filter on the path before touching the device.
    if let Some((vid, _)) = ids::parse_windows_vid_pid(path) {
        if vid != ids::NVIDIA_VENDOR_ID {
            return None;
        }
    }
    let h = open_handle(path, 0, false).ok()?;
    unsafe {
        let mut attrs: HIDD_ATTRIBUTES = std::mem::zeroed();
        attrs.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
        if !HidD_GetAttributes(h.0, &mut attrs) {
            return None;
        }
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        let mut pp: PHIDP_PREPARSED_DATA = 0;
        if HidD_GetPreparsedData(h.0, &mut pp) {
            let ok = HidP_GetCaps(pp, &mut caps) == HIDP_STATUS_SUCCESS;
            HidD_FreePreparsedData(pp);
            if !ok {
                return None;
            }
        } else {
            return None;
        }
        let instance_id = instance_id_of_interface(path)?;
        Some(HidInterface {
            path: path.to_string(),
            parent_instance_id: parent_instance_id(&instance_id),
            instance_id,
            vendor_id: attrs.VendorID,
            product_id: attrs.ProductID,
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            input_len: caps.InputReportByteLength,
            output_len: caps.OutputReportByteLength,
        })
    }
}

/// All collections of supported controllers.
pub fn enumerate_supported(extra_pids: &[u16]) -> Vec<HidInterface> {
    list_interface_paths()
        .iter()
        .filter_map(|p| query(p))
        .filter(|i| ids::is_supported(i.vendor_id, i.product_id, extra_pids))
        .collect()
}

/// Hides / unhides the collections of one physical controller.
pub trait Suppressor: Send + Sync {
    fn hide(&self, instance_ids: &[String]) -> Result<bool, String>;
    fn unhide(&self, instance_ids: &[String]);
}

struct Overlapped {
    ov: OVERLAPPED,
    event: OwnedHandle,
    buf: Vec<u8>,
}

impl Overlapped {
    fn new(len: usize) -> Result<Box<Overlapped>, DeviceError> {
        let ev = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if ev.is_null() {
            return Err(DeviceError::Io("CreateEvent failed".into()));
        }
        let mut o = Box::new(Overlapped {
            ov: unsafe { std::mem::zeroed() },
            event: OwnedHandle(ev),
            buf: vec![0u8; len.max(1)],
        });
        o.ov.hEvent = o.event.0;
        Ok(o)
    }
}

fn map_win32(code: u32, what: &str) -> DeviceError {
    let msg = format!("{what}: {}", std::io::Error::from_raw_os_error(code as i32));
    match code {
        ERROR_DEVICE_NOT_CONNECTED
        | ERROR_OPERATION_ABORTED
        | ERROR_INVALID_HANDLE
        | ERROR_GEN_FAILURE
        | ERROR_BAD_COMMAND
        | ERROR_FILE_NOT_FOUND
        | ERROR_DEVICE_REMOVED
        | ERROR_NO_SUCH_DEVICE => DeviceError::Disconnected(msg),
        ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_BUSY => DeviceError::Busy(msg),
        _ => DeviceError::Io(msg),
    }
}

pub struct HidDevice {
    handle: OwnedHandle,
    read: Box<Overlapped>,
    write: Box<Overlapped>,
    pending: bool,
    input_len: usize,
    output_len: usize,
    /// Size of the output reports this controller model takes.
    min_output_len: usize,
    suppressor: Option<Arc<dyn Suppressor>>,
    group: Vec<String>,
}

// The OVERLAPPED structures are owned and only used by the worker thread that owns the device.
unsafe impl Send for HidDevice {}

impl HidDevice {
    pub fn open(
        iface: &HidInterface,
        group: Vec<String>,
        suppressor: Option<Arc<dyn Suppressor>>,
    ) -> Result<HidDevice, DeviceError> {
        let handle = match open_handle(&iface.path, GENERIC_READ | GENERIC_WRITE, true) {
            Ok(h) => h,
            Err(_) => open_handle(&iface.path, GENERIC_READ, true).map_err(|e| map_win32(e, "open HID device"))?,
        };
        unsafe {
            HidD_SetNumInputBuffers(handle.0, 64);
        }
        Ok(HidDevice {
            handle,
            read: Overlapped::new(iface.input_len as usize)?,
            write: Overlapped::new(iface.output_len as usize)?,
            pending: false,
            input_len: iface.input_len as usize,
            output_len: iface.output_len as usize,
            min_output_len: protocol::output_report_len(ids::Model::from_product_id(iface.product_id)),
            suppressor,
            group,
        })
    }

    fn cancel_pending(&mut self) {
        if self.pending {
            unsafe {
                CancelIoEx(self.handle.0, &self.read.ov);
                let mut n = 0u32;
                GetOverlappedResult(self.handle.0, &self.read.ov, &mut n, 1);
            }
            self.pending = false;
        }
    }
}

impl PhysicalDevice for HidDevice {
    fn read_report(&mut self, out: &mut [u8], timeout: Duration) -> Result<ReadOutcome, DeviceError> {
        unsafe {
            if !self.pending {
                ResetEvent(self.read.event.0);
                let mut n = 0u32;
                let ok = ReadFile(
                    self.handle.0,
                    self.read.buf.as_mut_ptr(),
                    self.input_len as u32,
                    &mut n,
                    &mut self.read.ov,
                );
                if ok == 0 {
                    let e = last_error();
                    if e != ERROR_IO_PENDING {
                        return Err(map_win32(e, "ReadFile"));
                    }
                }
                self.pending = true;
            }
            let ms = timeout.as_millis().min(u32::MAX as u128 - 1) as u32;
            match WaitForSingleObject(self.read.event.0, ms) {
                WAIT_TIMEOUT => Ok(ReadOutcome::Timeout),
                WAIT_OBJECT_0 => {
                    self.pending = false;
                    let mut n = 0u32;
                    if GetOverlappedResult(self.handle.0, &self.read.ov, &mut n, 0) == 0 {
                        return Err(map_win32(last_error(), "read"));
                    }
                    let n = (n as usize).min(out.len()).min(self.read.buf.len());
                    out[..n].copy_from_slice(&self.read.buf[..n]);
                    Ok(ReadOutcome::Report(n))
                }
                _ => Err(map_win32(last_error(), "wait")),
            }
        }
    }

    fn write_output(&mut self, report: &[u8]) -> Result<(), DeviceError> {
        if report.len() > self.output_len {
            return Err(DeviceError::Io(format!("output report {} > {} bytes", report.len(), self.output_len)));
        }
        let w = &mut self.write;
        w.buf.iter_mut().for_each(|b| *b = 0);
        w.buf[..report.len()].copy_from_slice(report);
        unsafe {
            ResetEvent(w.event.0);
            let mut n = 0u32;
            if WriteFile(self.handle.0, w.buf.as_ptr(), self.output_len as u32, &mut n, &mut w.ov) == 0 {
                let e = last_error();
                if e != ERROR_IO_PENDING {
                    return Err(map_win32(e, "WriteFile"));
                }
                if WaitForSingleObject(w.event.0, 250) != WAIT_OBJECT_0 {
                    CancelIoEx(self.handle.0, &w.ov);
                    GetOverlappedResult(self.handle.0, &w.ov, &mut n, 1);
                    return Err(DeviceError::Io("output report timed out".into()));
                }
                if GetOverlappedResult(self.handle.0, &w.ov, &mut n, 0) == 0 {
                    return Err(map_win32(last_error(), "write"));
                }
            }
        }
        Ok(())
    }

    fn can_write_output(&self) -> bool {
        self.output_len >= self.min_output_len
    }

    fn suppress(&mut self) -> Result<bool, DeviceError> {
        match &self.suppressor {
            Some(s) => s.hide(&self.group).map_err(DeviceError::Io),
            None => Ok(false),
        }
    }

    fn release(&mut self, reason: &ExitReason) {
        self.cancel_pending();
        if reason.restores_access() {
            if let Some(s) = &self.suppressor {
                s.unhide(&self.group);
            }
        }
    }
}

impl Drop for HidDevice {
    fn drop(&mut self) {
        // Never free the buffers while the kernel may still write into them.
        self.cancel_pending();
    }
}
