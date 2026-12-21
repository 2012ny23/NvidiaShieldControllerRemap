//! Hot-plug notifications via an IOHIDManager on a dedicated run-loop thread.

use crate::ffi::*;
use nvidiashieldcontrollerremap_core::engine::Event;
use nvidiashieldcontrollerremap_core::ids;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

extern "C" fn changed(ctx: *mut c_void, _r: IOReturn, _s: *mut c_void, _d: IOHIDDeviceRef) {
    if ctx.is_null() {
        return;
    }
    let tx = unsafe { &*(ctx as *const Mutex<Sender<Event>>) };
    if let Ok(t) = tx.lock() {
        let _ = t.send(Event::Rescan);
    }
}

pub fn spawn(events: Sender<Event>, stop: Arc<AtomicBool>) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name("hid-notify".into()).spawn(move || {
        let ctx = Box::new(Mutex::new(events));
        unsafe {
            let mgr = Cf(IOHIDManagerCreate(kCFAllocatorDefault, 0) as CFTypeRef);
            if mgr.is_null() {
                return;
            }
            let vid = cfnum_i64(ids::NVIDIA_VENDOR_ID as i64);
            let matching = dict(&[("VendorID", &vid)]);
            let m = mgr.0 as IOHIDManagerRef;
            IOHIDManagerSetDeviceMatching(m, matching.0);
            let p = (&*ctx as *const Mutex<Sender<Event>>) as *mut c_void;
            IOHIDManagerRegisterDeviceMatchingCallback(m, changed, p);
            IOHIDManagerRegisterDeviceRemovalCallback(m, changed, p);
            IOHIDManagerScheduleWithRunLoop(m, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
            while !stop.load(Ordering::Acquire) {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.5, 0);
            }
        }
        drop(ctx);
    })
}
