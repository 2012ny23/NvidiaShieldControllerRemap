//! Physical controller access through IOKit.

use crate::ffi::*;
use nvidiashieldcontrollerremap_core::engine::{DeviceError, DeviceInfo, ExitReason, PhysicalDevice, ReadOutcome};
use nvidiashieldcontrollerremap_core::ids::{self, Transport};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::Duration;

const MAX_QUEUE: usize = 256;

/// Enumerates supported controllers.
pub fn enumerate(extra_pids: &[u16]) -> Vec<DeviceInfo> {
    let mut out = Vec::new();
    unsafe {
        let mgr = Cf(IOHIDManagerCreate(kCFAllocatorDefault, 0) as CFTypeRef);
        if mgr.is_null() {
            return out;
        }
        let vid = cfnum_i64(ids::NVIDIA_VENDOR_ID as i64);
        let matching = dict(&[("VendorID", &vid)]);
        IOHIDManagerSetDeviceMatching(mgr.0 as IOHIDManagerRef, matching.0);
        let set = Cf(IOHIDManagerCopyDevices(mgr.0 as IOHIDManagerRef));
        if set.is_null() {
            return out;
        }
        let n = CFSetGetCount(set.0);
        let mut values: Vec<*const c_void> = vec![std::ptr::null(); n.max(0) as usize];
        CFSetGetValues(set.0, values.as_mut_ptr());
        for v in values {
            let dev = v as IOHIDDeviceRef;
            let (Some(vid), Some(pid)) = (device_int(dev, "VendorID"), device_int(dev, "ProductID")) else { continue };
            let (vid, pid) = (vid as u16, pid as u16);
            if !ids::is_supported(vid, pid, extra_pids) {
                continue;
            }
            let page = device_int(dev, "PrimaryUsagePage").unwrap_or(0);
            let usage = device_int(dev, "PrimaryUsage").unwrap_or(0);
            if page != 0x01 || !(usage == 0x05 || usage == 0x04) {
                continue;
            }
            let service = IOHIDDeviceGetService(dev);
            let mut entry_id = 0u64;
            if service == 0 || IORegistryEntryGetRegistryEntryID(service, &mut entry_id) != 0 {
                continue;
            }
            let transport = Transport::from_iokit(&device_string(dev, "Transport").unwrap_or_default());
            let product = device_string(dev, "Product").unwrap_or_else(|| "NVIDIA SHIELD Controller".into());
            out.push(DeviceInfo {
                key: format!("iokit:{entry_id}"),
                path: entry_id.to_string(),
                vendor_id: vid,
                product_id: pid,
                transport,
                serial: device_string(dev, "SerialNumber").filter(|s| !s.is_empty()),
                name: format!("{product} ({transport})"),
            });
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

struct ReportState {
    queue: VecDeque<Vec<u8>>,
    removed: bool,
    buf: Box<[u8; 512]>,
}

extern "C" fn input_cb(
    ctx: *mut c_void,
    result: IOReturn,
    _sender: *mut c_void,
    _ty: IOHIDReportType,
    _id: u32,
    report: *mut u8,
    len: CFIndex,
) {
    if ctx.is_null() || report.is_null() || len <= 0 || result != kIOReturnSuccess {
        return;
    }
    // SAFETY: ctx is the Box<ReportState> owned by MacDevice; callbacks run on the worker's
    // own run loop, i.e. on the same thread that owns the device.
    let st = unsafe { &mut *(ctx as *mut ReportState) };
    let data = unsafe { std::slice::from_raw_parts(report, len as usize) }.to_vec();
    st.queue.push_back(data);
    while st.queue.len() > MAX_QUEUE {
        st.queue.pop_front();
    }
}

extern "C" fn removal_cb(ctx: *mut c_void, _result: IOReturn, _sender: *mut c_void) {
    if !ctx.is_null() {
        unsafe { (*(ctx as *mut ReportState)).removed = true };
    }
}

pub struct MacDevice {
    dev: IOHIDDeviceRef,
    state: Box<ReportState>,
    run_loop: CFRunLoopRef,
    seized: bool,
    name: String,
}

impl MacDevice {
    /// Opens the device identified by its IORegistry entry ID (non-exclusively).
    pub fn open(entry_id: u64, name: &str) -> Result<MacDevice, DeviceError> {
        unsafe {
            let matching = IORegistryEntryIDMatching(entry_id);
            let service = IOServiceGetMatchingService(kIOMainPortDefault, matching as CFDictionaryRef);
            if service == 0 {
                return Err(DeviceError::Disconnected("device not in IORegistry".into()));
            }
            let dev = IOHIDDeviceCreate(kCFAllocatorDefault, service);
            IOObjectRelease(service);
            if dev.is_null() {
                return Err(DeviceError::Disconnected("IOHIDDeviceCreate failed".into()));
            }
            let r = IOHIDDeviceOpen(dev, kIOHIDOptionsTypeNone);
            if r != kIOReturnSuccess {
                CFRelease(dev as CFTypeRef);
                return Err(DeviceError::Busy(format!("IOHIDDeviceOpen failed ({r:#x})")));
            }
            let mut d = MacDevice {
                dev,
                state: Box::new(ReportState { queue: VecDeque::new(), removed: false, buf: Box::new([0u8; 512]) }),
                run_loop: CFRunLoopGetCurrent(),
                seized: false,
                name: name.to_string(),
            };
            d.register();
            IOHIDDeviceScheduleWithRunLoop(dev, d.run_loop, kCFRunLoopDefaultMode);
            Ok(d)
        }
    }

    fn register(&mut self) {
        let ctx = (&mut *self.state as *mut ReportState).cast::<c_void>();
        unsafe {
            IOHIDDeviceRegisterInputReportCallback(self.dev, self.state.buf.as_mut_ptr(), 512, Some(input_cb), ctx);
            IOHIDDeviceRegisterRemovalCallback(self.dev, Some(removal_cb), ctx);
        }
    }

    fn reopen(&mut self, options: IOOptionBits) -> IOReturn {
        unsafe {
            IOHIDDeviceClose(self.dev, 0);
            let r = IOHIDDeviceOpen(self.dev, options);
            self.register();
            r
        }
    }
}

impl PhysicalDevice for MacDevice {
    fn read_report(&mut self, buf: &mut [u8], timeout: Duration) -> Result<ReadOutcome, DeviceError> {
        if self.state.queue.is_empty() && !self.state.removed {
            unsafe {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, timeout.as_secs_f64(), 1);
            }
        }
        if let Some(r) = self.state.queue.pop_front() {
            let n = r.len().min(buf.len());
            buf[..n].copy_from_slice(&r[..n]);
            return Ok(ReadOutcome::Report(n));
        }
        if self.state.removed {
            return Err(DeviceError::Disconnected(format!("{} removed", self.name)));
        }
        Ok(ReadOutcome::Timeout)
    }

    fn write_output(&mut self, _report: &[u8]) -> Result<(), DeviceError> {
        Err(DeviceError::Io("output reports are not sent on macOS".into()))
    }

    fn can_write_output(&self) -> bool {
        false
    }

    fn suppress(&mut self) -> Result<bool, DeviceError> {
        let r = self.reopen(kIOHIDOptionsTypeSeizeDevice);
        if r == kIOReturnSuccess {
            self.seized = true;
            Ok(true)
        } else {
            log::warn!("[{}] exclusive access refused ({r:#x}); the controller stays visible to other apps", self.name);
            let r2 = self.reopen(kIOHIDOptionsTypeNone);
            if r2 != kIOReturnSuccess {
                return Err(DeviceError::Disconnected(format!("reopen failed ({r2:#x})")));
            }
            Ok(false)
        }
    }

    fn release(&mut self, _reason: &ExitReason) {
        // Seizing is process-local and ends when the device is closed (Drop) or the process
        // exits; nothing persists on macOS.
        if self.seized {
            self.seized = false;
            unsafe { IOHIDDeviceClose(self.dev, 0) };
        }
    }
}

impl Drop for MacDevice {
    fn drop(&mut self) {
        unsafe {
            IOHIDDeviceRegisterInputReportCallback(
                self.dev,
                self.state.buf.as_mut_ptr(),
                512,
                None,
                std::ptr::null_mut(),
            );
            IOHIDDeviceRegisterRemovalCallback(self.dev, None, std::ptr::null_mut());
            IOHIDDeviceUnscheduleFromRunLoop(self.dev, self.run_loop, kCFRunLoopDefaultMode);
            IOHIDDeviceClose(self.dev, 0);
            CFRelease(self.dev as CFTypeRef);
        }
    }
}
