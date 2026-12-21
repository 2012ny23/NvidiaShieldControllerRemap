//! Minimal CoreFoundation / IOKit / libdispatch declarations used by the backend.
#![allow(non_upper_case_globals, non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_void, CStr, CString};

pub type CFTypeRef = *const c_void;
pub type CFAllocatorRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFNumberRef = *const c_void;
pub type CFDataRef = *const c_void;
pub type CFSetRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFMutableDictionaryRef = *mut c_void;
pub type CFRunLoopRef = *mut c_void;
pub type CFIndex = isize;
pub type CFTypeID = usize;
pub type Boolean = u8;
pub type CFNumberType = CFIndex;
pub type CFStringEncoding = u32;
pub type CFTimeInterval = f64;

pub type IOReturn = i32;
pub type IOOptionBits = u32;
pub type io_object_t = u32;
pub type io_service_t = io_object_t;
pub type mach_port_t = u32;
pub type IOHIDManagerRef = *mut c_void;
pub type IOHIDDeviceRef = *mut c_void;
pub type IOHIDUserDeviceRef = *mut c_void;
pub type IOHIDReportType = u32;
pub type dispatch_queue_t = *mut c_void;

pub const kCFNumberSInt32Type: CFNumberType = 3;
pub const kCFNumberSInt64Type: CFNumberType = 4;
pub const kCFStringEncodingUTF8: CFStringEncoding = 0x0800_0100;
pub const kCFRunLoopRunTimedOut: i32 = 3;
pub const kIOReturnSuccess: IOReturn = 0;
pub const kIOHIDOptionsTypeNone: IOOptionBits = 0;
pub const kIOHIDOptionsTypeSeizeDevice: IOOptionBits = 1;
pub const kIOHIDReportTypeInput: IOHIDReportType = 0;
pub const kIOHIDReportTypeOutput: IOHIDReportType = 1;
pub const kIOMainPortDefault: mach_port_t = 0;

#[repr(C)]
pub struct CFDictionaryKeyCallBacks {
    _private: [u8; 0],
}
#[repr(C)]
pub struct CFDictionaryValueCallBacks {
    _private: [u8; 0],
}

pub type IOHIDReportCallback = extern "C" fn(
    context: *mut c_void,
    result: IOReturn,
    sender: *mut c_void,
    report_type: IOHIDReportType,
    report_id: u32,
    report: *mut u8,
    report_length: CFIndex,
);
pub type IOHIDCallback = extern "C" fn(context: *mut c_void, result: IOReturn, sender: *mut c_void);
pub type IOHIDDeviceCallback =
    extern "C" fn(context: *mut c_void, result: IOReturn, sender: *mut c_void, device: IOHIDDeviceRef);
pub type IOHIDUserDeviceSetReportCallback = extern "C" fn(
    refcon: *mut c_void,
    report_type: IOHIDReportType,
    report_id: u32,
    report: *const u8,
    report_length: CFIndex,
) -> IOReturn;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub static kCFAllocatorDefault: CFAllocatorRef;
    pub static kCFRunLoopDefaultMode: CFStringRef;
    pub static kCFTypeDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
    pub static kCFTypeDictionaryValueCallBacks: CFDictionaryValueCallBacks;

    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    pub fn CFNumberGetTypeID() -> CFTypeID;
    pub fn CFStringGetTypeID() -> CFTypeID;
    pub fn CFNumberCreate(alloc: CFAllocatorRef, the_type: CFNumberType, value_ptr: *const c_void) -> CFNumberRef;
    pub fn CFNumberGetValue(number: CFNumberRef, the_type: CFNumberType, value_ptr: *mut c_void) -> Boolean;
    pub fn CFStringCreateWithCString(
        alloc: CFAllocatorRef,
        c_str: *const c_char,
        encoding: CFStringEncoding,
    ) -> CFStringRef;
    pub fn CFStringGetCString(
        s: CFStringRef,
        buffer: *mut c_char,
        size: CFIndex,
        encoding: CFStringEncoding,
    ) -> Boolean;
    pub fn CFDataCreate(alloc: CFAllocatorRef, bytes: *const u8, length: CFIndex) -> CFDataRef;
    pub fn CFDictionaryCreateMutable(
        alloc: CFAllocatorRef,
        capacity: CFIndex,
        key_callbacks: *const CFDictionaryKeyCallBacks,
        value_callbacks: *const CFDictionaryValueCallBacks,
    ) -> CFMutableDictionaryRef;
    pub fn CFDictionarySetValue(dict: CFMutableDictionaryRef, key: *const c_void, value: *const c_void);
    pub fn CFSetGetCount(set: CFSetRef) -> CFIndex;
    pub fn CFSetGetValues(set: CFSetRef, values: *mut *const c_void);
    pub fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    pub fn CFRunLoopRunInMode(mode: CFStringRef, seconds: CFTimeInterval, return_after_source_handled: Boolean) -> i32;
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    pub fn IOHIDManagerCreate(alloc: CFAllocatorRef, options: IOOptionBits) -> IOHIDManagerRef;
    pub fn IOHIDManagerSetDeviceMatching(manager: IOHIDManagerRef, matching: CFDictionaryRef);
    pub fn IOHIDManagerCopyDevices(manager: IOHIDManagerRef) -> CFSetRef;
    pub fn IOHIDManagerRegisterDeviceMatchingCallback(
        manager: IOHIDManagerRef,
        callback: IOHIDDeviceCallback,
        context: *mut c_void,
    );
    pub fn IOHIDManagerRegisterDeviceRemovalCallback(
        manager: IOHIDManagerRef,
        callback: IOHIDDeviceCallback,
        context: *mut c_void,
    );
    pub fn IOHIDManagerScheduleWithRunLoop(manager: IOHIDManagerRef, run_loop: CFRunLoopRef, mode: CFStringRef);
    pub fn IOHIDManagerOpen(manager: IOHIDManagerRef, options: IOOptionBits) -> IOReturn;

    pub fn IOHIDDeviceCreate(alloc: CFAllocatorRef, service: io_service_t) -> IOHIDDeviceRef;
    pub fn IOHIDDeviceGetService(device: IOHIDDeviceRef) -> io_service_t;
    pub fn IOHIDDeviceGetProperty(device: IOHIDDeviceRef, key: CFStringRef) -> CFTypeRef;
    pub fn IOHIDDeviceOpen(device: IOHIDDeviceRef, options: IOOptionBits) -> IOReturn;
    pub fn IOHIDDeviceClose(device: IOHIDDeviceRef, options: IOOptionBits) -> IOReturn;
    pub fn IOHIDDeviceScheduleWithRunLoop(device: IOHIDDeviceRef, run_loop: CFRunLoopRef, mode: CFStringRef);
    pub fn IOHIDDeviceUnscheduleFromRunLoop(device: IOHIDDeviceRef, run_loop: CFRunLoopRef, mode: CFStringRef);
    pub fn IOHIDDeviceRegisterInputReportCallback(
        device: IOHIDDeviceRef,
        report: *mut u8,
        report_length: CFIndex,
        callback: Option<IOHIDReportCallback>,
        context: *mut c_void,
    );
    pub fn IOHIDDeviceRegisterRemovalCallback(
        device: IOHIDDeviceRef,
        callback: Option<IOHIDCallback>,
        context: *mut c_void,
    );

    pub fn IORegistryEntryGetRegistryEntryID(entry: io_object_t, entry_id: *mut u64) -> i32;
    pub fn IORegistryEntryIDMatching(entry_id: u64) -> CFMutableDictionaryRef;
    pub fn IOServiceGetMatchingService(main_port: mach_port_t, matching: CFDictionaryRef) -> io_service_t;
    pub fn IOObjectRelease(object: io_object_t) -> i32;

    pub fn IOHIDUserDeviceCreateWithProperties(
        alloc: CFAllocatorRef,
        properties: CFDictionaryRef,
        options: IOOptionBits,
    ) -> IOHIDUserDeviceRef;
    pub fn IOHIDUserDeviceRegisterSetReportCallback(
        device: IOHIDUserDeviceRef,
        callback: IOHIDUserDeviceSetReportCallback,
        refcon: *mut c_void,
    );
    pub fn IOHIDUserDeviceSetDispatchQueue(device: IOHIDUserDeviceRef, queue: dispatch_queue_t);
    pub fn IOHIDUserDeviceActivate(device: IOHIDUserDeviceRef);
    pub fn IOHIDUserDeviceCancel(device: IOHIDUserDeviceRef);
    pub fn IOHIDUserDeviceHandleReportWithTimeStamp(
        device: IOHIDUserDeviceRef,
        timestamp: u64,
        report: *const u8,
        report_length: CFIndex,
    ) -> IOReturn;
}

extern "C" {
    // libSystem: Mach absolute time (the timestamp base IOHID expects) and libdispatch.
    pub fn mach_absolute_time() -> u64;
    pub fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> dispatch_queue_t;
    pub fn dispatch_release(object: *mut c_void);
}

/// Owned CoreFoundation object.
pub struct Cf(pub CFTypeRef);

impl Cf {
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

pub fn cfstr(s: &str) -> Cf {
    let c = CString::new(s).unwrap_or_default();
    Cf(unsafe { CFStringCreateWithCString(kCFAllocatorDefault, c.as_ptr(), kCFStringEncodingUTF8) })
}

pub fn cfnum_i64(v: i64) -> Cf {
    Cf(unsafe { CFNumberCreate(kCFAllocatorDefault, kCFNumberSInt64Type, (&v as *const i64).cast()) })
}

/// Reads an integer property of a HID device.
///
/// # Safety
/// `dev` must be a valid `IOHIDDeviceRef`.
pub unsafe fn device_int(dev: IOHIDDeviceRef, key: &str) -> Option<i64> {
    let k = cfstr(key);
    unsafe {
        let v = IOHIDDeviceGetProperty(dev, k.0);
        if v.is_null() || CFGetTypeID(v) != CFNumberGetTypeID() {
            return None;
        }
        let mut out: i64 = 0;
        (CFNumberGetValue(v, kCFNumberSInt64Type, (&mut out as *mut i64).cast()) != 0).then_some(out)
    }
}

/// Reads a string property of a HID device.
///
/// # Safety
/// `dev` must be a valid `IOHIDDeviceRef`.
pub unsafe fn device_string(dev: IOHIDDeviceRef, key: &str) -> Option<String> {
    let k = cfstr(key);
    unsafe {
        let v = IOHIDDeviceGetProperty(dev, k.0);
        if v.is_null() || CFGetTypeID(v) != CFStringGetTypeID() {
            return None;
        }
        let mut buf = vec![0 as c_char; 512];
        if CFStringGetCString(v, buf.as_mut_ptr(), buf.len() as CFIndex, kCFStringEncodingUTF8) == 0 {
            return None;
        }
        Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }
}

/// Builds a mutable CF dictionary from (key, value) pairs.
pub fn dict(pairs: &[(&str, &Cf)]) -> Cf {
    unsafe {
        let d = CFDictionaryCreateMutable(
            kCFAllocatorDefault,
            0,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        for (k, v) in pairs {
            let key = cfstr(k);
            CFDictionarySetValue(d, key.0, v.0);
        }
        Cf(d as CFTypeRef)
    }
}
