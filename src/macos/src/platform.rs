//! [`Platform`] implementation for macOS.

use crate::hid::{self, MacDevice};
use crate::virtual_pad::{self, UserDevicePad};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{DeviceError, DeviceInfo, Platform};
use std::time::Duration;

#[derive(Default)]
pub struct MacPlatform;

impl Platform for MacPlatform {
    type Device = MacDevice;
    type Pad = UserDevicePad;

    fn name(&self) -> String {
        "macOS (IOKit + IOHIDUserDevice)".into()
    }

    fn enumerate(&self, cfg: &Config) -> Vec<DeviceInfo> {
        hid::enumerate(&cfg.general.extra_product_ids)
    }

    fn open(&self, info: &DeviceInfo, _cfg: &Config) -> Result<MacDevice, DeviceError> {
        let id: u64 = info.path.parse().map_err(|_| DeviceError::Io("bad registry id".into()))?;
        MacDevice::open(id, &info.name)
    }

    fn create_pad(&self, _info: &DeviceInfo, slot: usize) -> Result<UserDevicePad, String> {
        UserDevicePad::create(slot)
    }

    fn preflight(&self, _cfg: &Config) -> Result<String, String> {
        if virtual_pad::has_entitlement() {
            Ok("IOHIDUserDevice (Xbox 360 report layout)".into())
        } else {
            Err(format!(
                "macOS only lets apps signed with Apple's HID Virtual Device entitlement ({}) create \
                 a virtual controller, and this build is not. Your SHIELD controller is left untouched; \
                 games that use SDL 2.26 or newer support it directly.",
                virtual_pad::ENTITLEMENT
            ))
        }
    }

    fn read_timeout(&self) -> Duration {
        Duration::from_millis(100)
    }
}
