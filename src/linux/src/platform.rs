//! [`Platform`] implementation for Linux.

use crate::hidraw::HidrawDevice;
use crate::sysfs::{self, HidrawNode};
use crate::uinput::{self, UinputPad};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{DeviceError, DeviceInfo, Platform};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

pub struct LinuxPlatform {
    pub sys_root: PathBuf,
    pub dev_root: PathBuf,
    nodes: Mutex<HashMap<String, HidrawNode>>,
    warned_unbound: Mutex<bool>,
}

impl Default for LinuxPlatform {
    fn default() -> Self {
        LinuxPlatform {
            sys_root: PathBuf::from("/sys"),
            dev_root: PathBuf::from("/dev"),
            nodes: Mutex::new(HashMap::new()),
            warned_unbound: Mutex::new(false),
        }
    }
}

impl Platform for LinuxPlatform {
    type Device = HidrawDevice;
    type Pad = UinputPad;

    fn name(&self) -> String {
        "Linux (hidraw + uinput)".into()
    }

    fn enumerate(&self, cfg: &Config) -> Vec<DeviceInfo> {
        let found = sysfs::find_controllers(&self.sys_root, &self.dev_root, &cfg.general.extra_product_ids);
        let unbound = sysfs::find_unbound(&self.sys_root);
        {
            let mut warned = self.warned_unbound.lock().unwrap_or_else(|e| e.into_inner());
            if !unbound.is_empty() && !*warned {
                *warned = true;
                for u in &unbound {
                    log::warn!(
                        "SHIELD controller at {} has no hidraw node (driver: {}). NvidiaShieldControllerRemap needs the generic \
                         HID driver; restart the service to unload hid_nvidia_shield.",
                        u.hid_dir.display(),
                        u.driver.as_deref().unwrap_or("none")
                    );
                }
            } else if unbound.is_empty() {
                *warned = false;
            }
        }
        let mut map = self.nodes.lock().unwrap_or_else(|e| e.into_inner());
        map.clear();
        found
            .into_iter()
            .map(|n| {
                let info = n.to_device_info();
                map.insert(info.key.clone(), n);
                info
            })
            .collect()
    }

    fn open(&self, info: &DeviceInfo, _cfg: &Config) -> Result<HidrawDevice, DeviceError> {
        let inputs = self
            .nodes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&info.key)
            .map(|n| n.input_nodes.clone())
            .unwrap_or_default();
        HidrawDevice::open(std::path::Path::new(&info.path), &info.name, inputs)
    }

    fn create_pad(&self, info: &DeviceInfo, slot: usize) -> Result<UinputPad, String> {
        let node = info.path.rsplit('/').next().unwrap_or("hidraw");
        UinputPad::create(
            "NvidiaShieldControllerRemap Virtual X-Box 360 Pad",
            &format!("nvidiashieldcontrollerremap/{node}/pad{}", slot + 1),
        )
    }

    fn preflight(&self, _cfg: &Config) -> Result<String, String> {
        uinput::check_available().map(|_| "uinput".to_string())
    }

    fn read_timeout(&self) -> Duration {
        Duration::from_millis(100)
    }
}
