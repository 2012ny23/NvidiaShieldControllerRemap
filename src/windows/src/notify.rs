//! HID arrival/removal notifications without a window (`CM_Register_Notification`).

use nvidiashieldcontrollerremap_core::engine::Event;
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;

pub struct Registration {
    handle: HCMNOTIFICATION,
    _ctx: Box<Mutex<Sender<Event>>>,
}

unsafe impl Send for Registration {}

unsafe extern "system" fn callback(
    _h: HCMNOTIFICATION,
    context: *const core::ffi::c_void,
    _action: CM_NOTIFY_ACTION,
    _data: *const CM_NOTIFY_EVENT_DATA,
    _size: u32,
) -> u32 {
    if !context.is_null() {
        let tx = &*(context as *const Mutex<Sender<Event>>);
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(Event::Rescan);
        }
    }
    0 // ERROR_SUCCESS
}

pub fn register(events: Sender<Event>) -> Result<Registration, String> {
    let ctx = Box::new(Mutex::new(events));
    let mut filter: CM_NOTIFY_FILTER = unsafe { std::mem::zeroed() };
    filter.cbSize = std::mem::size_of::<CM_NOTIFY_FILTER>() as u32;
    filter.FilterType = CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE;
    filter.u.DeviceInterface.ClassGuid = GUID_DEVINTERFACE_HID;
    let mut handle: HCMNOTIFICATION = std::ptr::null_mut();
    let r = unsafe {
        CM_Register_Notification(&filter, (&*ctx as *const Mutex<Sender<Event>>).cast(), Some(callback), &mut handle)
    };
    if r != CR_SUCCESS {
        return Err(format!("CM_Register_Notification failed ({r})"));
    }
    Ok(Registration { handle, _ctx: ctx })
}

impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            CM_Unregister_Notification(self.handle);
        }
    }
}
