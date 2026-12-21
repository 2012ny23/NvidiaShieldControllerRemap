//! Virtual game pad through `IOHIDUserDevice` (requires the
//! `com.apple.developer.hid.virtual.device` entitlement).

use crate::ffi::*;
use nvidiashieldcontrollerremap_core::engine::VirtualPad;
use nvidiashieldcontrollerremap_core::x360_hid;
use nvidiashieldcontrollerremap_core::XboxState;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

pub const ENTITLEMENT: &str = "com.apple.developer.hid.virtual.device";

#[link(name = "Security", kind = "framework")]
extern "C" {
    fn SecTaskCreateFromSelf(allocator: CFAllocatorRef) -> *const c_void;
    fn SecTaskCopyValueForEntitlement(
        task: *const c_void,
        entitlement: CFStringRef,
        error: *mut *const c_void,
    ) -> CFTypeRef;
}

/// Whether this process carries the virtual-HID entitlement (checked without creating a device).
pub fn has_entitlement() -> bool {
    unsafe {
        let task = Cf(SecTaskCreateFromSelf(kCFAllocatorDefault));
        if task.is_null() {
            return false;
        }
        let key = cfstr(ENTITLEMENT);
        let v = Cf(SecTaskCopyValueForEntitlement(task.0, key.0, std::ptr::null_mut()));
        !v.is_null()
    }
}

type RumbleSlot = Mutex<Option<(u8, u8)>>;

extern "C" fn set_report_cb(
    refcon: *mut c_void,
    ty: IOHIDReportType,
    _id: u32,
    report: *const u8,
    len: CFIndex,
) -> IOReturn {
    if refcon.is_null() || report.is_null() || len <= 0 || ty != kIOHIDReportTypeOutput {
        return kIOReturnSuccess;
    }
    let slot = unsafe { &*(refcon as *const RumbleSlot) };
    let data = unsafe { std::slice::from_raw_parts(report, len as usize) };
    if let Some(r) = x360_hid::parse_rumble_output(data) {
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    }
    kIOReturnSuccess
}

pub struct UserDevicePad {
    dev: IOHIDUserDeviceRef,
    queue: dispatch_queue_t,
    rumble: Arc<RumbleSlot>,
    name: String,
}

unsafe impl Send for UserDevicePad {}

impl UserDevicePad {
    pub fn create(slot: usize) -> Result<UserDevicePad, String> {
        let name = "NvidiaShieldControllerRemap Virtual Controller (Xbox 360 compatible)";
        let desc = Cf(unsafe {
            CFDataCreate(
                kCFAllocatorDefault,
                x360_hid::REPORT_DESCRIPTOR.as_ptr(),
                x360_hid::REPORT_DESCRIPTOR.len() as CFIndex,
            )
        });
        // Identity: Xbox 360 wired (045e:028e) with VersionNumber 0. On macOS, SDL's HIDAPI
        // Xbox 360 driver only accepts an IOKit 045e:028e device if it is driven by the
        // 360Controller kext or has version 0 (the identity Steam's own virtual gamepad uses);
        // any other version is left to GameController.framework, which ignores virtual HID
        // devices. Version 0 also selects SDL's macOS Y-axis convention, which is exactly what
        // `x360_hid::encode_input` produces (up = negative). Product string must not be
        // "GamePad-N" (that is how SDL recognises Steam's own slots).
        let (vid, pid, ver) = (cfnum_i64(0x045e), cfnum_i64(0x028e), cfnum_i64(0x0000));
        let (page, usage) = (cfnum_i64(0x01), cfnum_i64(0x05));
        let location = cfnum_i64(0x5341_0000 + slot as i64);
        // macOS replaces this with "Virtual" unless the creator holds Apple's private
        // user-access-device entitlement; set anyway for completeness.
        let transport = cfstr("USB");
        let product = cfstr(name);
        let manufacturer = cfstr("NvidiaShieldControllerRemap");
        let serial = cfstr(&format!("nvidiashieldcontrollerremap-{}", slot + 1));
        let props = dict(&[
            ("ReportDescriptor", &desc),
            ("VendorID", &vid),
            ("ProductID", &pid),
            ("VersionNumber", &ver),
            ("PrimaryUsagePage", &page),
            ("PrimaryUsage", &usage),
            ("LocationID", &location),
            ("Transport", &transport),
            ("Product", &product),
            ("Manufacturer", &manufacturer),
            ("SerialNumber", &serial),
        ]);
        let dev = unsafe { IOHIDUserDeviceCreateWithProperties(kCFAllocatorDefault, props.0, 0) };
        if dev.is_null() {
            return Err(format!(
                "macOS refused to create the virtual HID device; this build is not signed with the \
                 '{ENTITLEMENT}' entitlement (granted by Apple on request)"
            ));
        }
        let rumble: Arc<RumbleSlot> = Arc::new(Mutex::new(None));
        // The callback may still run while cancellation completes asynchronously; keep one
        // reference alive for the lifetime of the process (a few bytes per virtual pad).
        let refcon = Arc::into_raw(rumble.clone()) as *mut c_void;
        unsafe {
            let queue =
                dispatch_queue_create(c"com.nvidiashieldcontrollerremap.virtual-hid".as_ptr(), std::ptr::null());
            IOHIDUserDeviceSetDispatchQueue(dev, queue);
            IOHIDUserDeviceRegisterSetReportCallback(dev, set_report_cb, refcon);
            IOHIDUserDeviceActivate(dev);
            Ok(UserDevicePad { dev, queue, rumble, name: name.to_string() })
        }
    }
}

impl VirtualPad for UserDevicePad {
    fn update(&mut self, s: &XboxState) -> Result<(), String> {
        let report = x360_hid::encode_input(s);
        let r = unsafe {
            IOHIDUserDeviceHandleReportWithTimeStamp(
                self.dev,
                mach_absolute_time(),
                report.as_ptr(),
                report.len() as CFIndex,
            )
        };
        if r == kIOReturnSuccess {
            Ok(())
        } else {
            Err(format!("IOHIDUserDeviceHandleReport failed ({r:#x})"))
        }
    }

    fn poll_rumble(&mut self) -> Option<(u16, u16)> {
        self.rumble.lock().unwrap_or_else(|e| e.into_inner()).take().map(|(l, s)| (l as u16 * 257, s as u16 * 257))
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Drop for UserDevicePad {
    fn drop(&mut self) {
        unsafe {
            IOHIDUserDeviceCancel(self.dev);
            CFRelease(self.dev as CFTypeRef);
            dispatch_release(self.queue);
        }
    }
}
