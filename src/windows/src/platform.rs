//! [`Platform`] implementation for Windows.

use crate::hid::{self, HidDevice, HidInterface, Suppressor};
use crate::hidhide::HidHide;
use crate::vigem::{self, VigemPad};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{DeviceError, DeviceInfo, Platform, StopKind};
use nvidiashieldcontrollerremap_core::ids::Transport;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
struct Group {
    gamepad: HidInterface,
    /// Instance IDs of the collections to hide: all of the same physical controller except a
    /// mouse. The 2015 controller's touchpad is one, and games do not read it as a controller.
    members: Vec<String>,
}

pub struct WindowsPlatform {
    pub hidhide: Option<Arc<HidHide>>,
    groups: Mutex<HashMap<String, Group>>,
}

impl WindowsPlatform {
    pub fn new(hidhide: Option<Arc<HidHide>>) -> WindowsPlatform {
        WindowsPlatform { hidhide, groups: Mutex::new(HashMap::new()) }
    }

    /// Removes every device entry NvidiaShieldControllerRemap added to HidHide.
    pub fn restore_access(&self) {
        if let Some(h) = &self.hidhide {
            if let Err(e) = h.restore_all(false) {
                log::warn!("HidHide restore failed: {e}");
            }
        }
    }
}

/// Groups collections by their parent device node (one physical controller) and picks the
/// gamepad collection as the one to read.
fn group_interfaces(all: Vec<HidInterface>) -> Vec<Group> {
    let mut by_parent: BTreeMap<String, Vec<HidInterface>> = BTreeMap::new();
    for i in all {
        let key = i.parent_instance_id.clone().unwrap_or_else(|| i.instance_id.clone());
        by_parent.entry(key).or_default().push(i);
    }
    by_parent
        .into_values()
        .filter_map(|mut v| {
            v.sort_by(|a, b| a.instance_id.cmp(&b.instance_id));
            let members = v.iter().filter(|i| !i.is_mouse()).map(|i| i.instance_id.clone()).collect();
            let gamepad = v.into_iter().find(|i| i.is_gamepad())?;
            Some(Group { gamepad, members })
        })
        .collect()
}

impl Platform for WindowsPlatform {
    type Device = HidDevice;
    type Pad = VigemPad;

    fn name(&self) -> String {
        format!("Windows (ViGEmBus, {})", if self.hidhide.is_some() { "HidHide" } else { "HidHide not installed" })
    }

    fn enumerate(&self, cfg: &Config) -> Vec<DeviceInfo> {
        let groups = group_interfaces(hid::enumerate_supported(&cfg.general.extra_product_ids));
        let mut map = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        map.clear();
        groups
            .into_iter()
            .map(|g| {
                let transport = Transport::from_windows_id(&g.gamepad.instance_id);
                let info = DeviceInfo {
                    key: g.gamepad.path.to_ascii_lowercase(),
                    path: g.gamepad.path.clone(),
                    vendor_id: g.gamepad.vendor_id,
                    product_id: g.gamepad.product_id,
                    transport,
                    serial: None,
                    name: format!("NVIDIA SHIELD Controller ({transport})"),
                };
                map.insert(info.key.clone(), g);
                info
            })
            .collect()
    }

    fn open(&self, info: &DeviceInfo, cfg: &Config) -> Result<HidDevice, DeviceError> {
        let g = self
            .groups
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&info.key)
            .cloned()
            .ok_or_else(|| DeviceError::Disconnected("device no longer enumerated".into()))?;

        let suppressor: Option<Arc<dyn Suppressor>> =
            if cfg.general.hide_physical { self.hidhide.clone().map(|h| h as Arc<dyn Suppressor>) } else { None };

        // First time this controller is hidden: add it now and restart its collections so
        // applications that already opened it lose their handles. The engine retries the
        // open shortly after; from then on the entry persists across reconnects and reboots.
        if let (Some(hh), true) = (&self.hidhide, cfg.general.hide_physical) {
            hh.set_force_enable(cfg.windows.force_enable_hidhide);
            match hh.hide_devices(&g.members) {
                Ok(o) if o.newly_added && o.active && cfg.windows.restart_device_on_first_hide => {
                    log::info!("[{}] hidden for the first time; restarting its device nodes", info.name);
                    for id in &g.members {
                        if let Err(e) = crate::devnode::restart(id) {
                            log::warn!("restart of {id} failed: {e}");
                        }
                    }
                    return Err(DeviceError::Busy("restarting the controller to apply hiding".into()));
                }
                Ok(_) => {}
                Err(e) => log::warn!("[{}] HidHide: {e}", info.name),
            }
        }
        HidDevice::open(&g.gamepad, g.members.clone(), suppressor)
    }

    fn create_pad(&self, _info: &DeviceInfo, slot: usize) -> Result<VigemPad, String> {
        VigemPad::create(slot)
    }

    fn preflight(&self, cfg: &Config) -> Result<String, String> {
        match vigem::check_available() {
            Ok(()) => {
                if !cfg.general.hide_physical {
                    self.restore_access();
                }
                Ok(if self.hidhide.is_some() {
                    "ViGEmBus (Xbox 360 target) + HidHide".into()
                } else {
                    "ViGEmBus (Xbox 360 target); HidHide not installed: physical controller stays visible".into()
                })
            }
            Err(e) => {
                // No virtual controller possible: never leave the physical one hidden.
                self.restore_access();
                Err(e)
            }
        }
    }

    fn on_daemon_stop(&self, kind: StopKind) {
        if matches!(kind, StopKind::ServiceStop | StopKind::Pause) {
            self.restore_access();
        }
    }

    fn read_timeout(&self) -> Duration {
        Duration::from_millis(100)
    }
}
