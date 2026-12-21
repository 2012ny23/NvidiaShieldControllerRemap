//! An in-memory OS backend for lifecycle tests.

use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::*;
use nvidiashieldcontrollerremap_core::ids::Transport;
use nvidiashieldcontrollerremap_core::XboxState;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct DevState {
    pub queue: VecDeque<Vec<u8>>,
    pub connected: bool,
    pub hidden: bool,
    pub written: Vec<Vec<u8>>,
    pub panic_on_next_read: bool,
}

#[derive(Default, Clone)]
pub struct PadRecord {
    pub alive: bool,
    pub states: Vec<XboxState>,
    pub created: usize,
    pub slot: usize,
}

#[derive(Default)]
pub struct World {
    pub devices: Mutex<HashMap<String, DevState>>,
    pub pads: Mutex<HashMap<String, PadRecord>>,
    pub rumble_requests: Mutex<HashMap<String, (u16, u16)>>,
    pub events: Mutex<Vec<String>>,
    pub pad_fail: AtomicBool,
    pub preflight_fail: AtomicBool,
    pub opens: AtomicUsize,
}

impl World {
    pub fn log(&self, e: impl Into<String>) {
        self.events.lock().unwrap().push(e.into());
    }

    pub fn plug(&self, key: &str) {
        let mut d = self.devices.lock().unwrap();
        let e = d.entry(key.to_string()).or_default();
        e.connected = true;
        e.queue.clear();
    }

    pub fn unplug(&self, key: &str) {
        if let Some(d) = self.devices.lock().unwrap().get_mut(key) {
            d.connected = false;
        }
    }

    pub fn push(&self, key: &str, report: Vec<u8>) {
        self.devices.lock().unwrap().get_mut(key).unwrap().queue.push_back(report);
    }

    pub fn hidden(&self, key: &str) -> bool {
        self.devices.lock().unwrap().get(key).map(|d| d.hidden).unwrap_or(false)
    }

    pub fn pad(&self, key: &str) -> PadRecord {
        self.pads.lock().unwrap().get(key).cloned().unwrap_or_default()
    }

    pub fn written(&self, key: &str) -> Vec<Vec<u8>> {
        self.devices.lock().unwrap().get(key).map(|d| d.written.clone()).unwrap_or_default()
    }

    pub fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

pub struct MockPlatform {
    pub world: Arc<World>,
}

pub struct MockDevice {
    key: String,
    world: Arc<World>,
}

pub struct MockPad {
    key: String,
    world: Arc<World>,
}

impl PhysicalDevice for MockDevice {
    fn read_report(&mut self, buf: &mut [u8], timeout: Duration) -> Result<ReadOutcome, DeviceError> {
        let deadline = Instant::now() + timeout;
        loop {
            {
                let mut d = self.world.devices.lock().unwrap();
                let st = d.get_mut(&self.key).ok_or(DeviceError::Disconnected("gone".into()))?;
                if !st.connected {
                    return Err(DeviceError::Disconnected("unplugged".into()));
                }
                if st.panic_on_next_read {
                    st.panic_on_next_read = false;
                    drop(d);
                    panic!("simulated crash in device read");
                }
                if let Some(r) = st.queue.pop_front() {
                    buf[..r.len()].copy_from_slice(&r);
                    return Ok(ReadOutcome::Report(r.len()));
                }
            }
            if Instant::now() >= deadline {
                return Ok(ReadOutcome::Timeout);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn write_output(&mut self, report: &[u8]) -> Result<(), DeviceError> {
        self.world.devices.lock().unwrap().get_mut(&self.key).unwrap().written.push(report.to_vec());
        Ok(())
    }

    fn can_write_output(&self) -> bool {
        true
    }

    fn suppress(&mut self) -> Result<bool, DeviceError> {
        self.world.devices.lock().unwrap().get_mut(&self.key).unwrap().hidden = true;
        self.world.log(format!("{}: suppress", self.key));
        Ok(true)
    }

    fn release(&mut self, reason: &ExitReason) {
        if reason.restores_access() {
            if let Some(d) = self.world.devices.lock().unwrap().get_mut(&self.key) {
                d.hidden = false;
            }
            self.world.log(format!("{}: release (unhide)", self.key));
        } else {
            self.world.log(format!("{}: release (keep hidden)", self.key));
        }
    }
}

impl VirtualPad for MockPad {
    fn update(&mut self, state: &XboxState) -> Result<(), String> {
        let mut pads = self.world.pads.lock().unwrap();
        let p = pads.get_mut(&self.key).unwrap();
        p.states.push(*state);
        if *state == XboxState::NEUTRAL {
            drop(pads);
            self.world.log(format!("{}: pad neutral", self.key));
        }
        Ok(())
    }

    fn poll_rumble(&mut self) -> Option<(u16, u16)> {
        self.world.rumble_requests.lock().unwrap().remove(&self.key)
    }

    fn name(&self) -> String {
        format!("mock pad for {}", self.key)
    }
}

impl Drop for MockPad {
    fn drop(&mut self) {
        if let Some(p) = self.world.pads.lock().unwrap().get_mut(&self.key) {
            p.alive = false;
        }
        self.world.log(format!("{}: pad destroyed", self.key));
    }
}

impl Platform for MockPlatform {
    type Device = MockDevice;
    type Pad = MockPad;

    fn name(&self) -> String {
        "mock".into()
    }

    fn enumerate(&self, _cfg: &Config) -> Vec<DeviceInfo> {
        let d = self.world.devices.lock().unwrap();
        let mut v: Vec<DeviceInfo> = d
            .iter()
            .filter(|(_, s)| s.connected)
            .map(|(k, _)| DeviceInfo {
                key: k.clone(),
                path: k.clone(),
                vendor_id: 0x0955,
                product_id: if k.starts_with("2015") { 0x7210 } else { 0x7214 },
                transport: Transport::Usb,
                serial: None,
                name: k.clone(),
            })
            .collect();
        v.sort_by(|a, b| a.key.cmp(&b.key));
        v
    }

    fn open(&self, info: &DeviceInfo, _cfg: &Config) -> Result<MockDevice, DeviceError> {
        self.world.opens.fetch_add(1, Ordering::SeqCst);
        let d = self.world.devices.lock().unwrap();
        match d.get(&info.key) {
            Some(s) if s.connected => Ok(MockDevice { key: info.key.clone(), world: self.world.clone() }),
            _ => Err(DeviceError::Disconnected("not present".into())),
        }
    }

    fn create_pad(&self, info: &DeviceInfo, slot: usize) -> Result<MockPad, String> {
        if self.world.pad_fail.load(Ordering::SeqCst) {
            return Err("virtual bus unavailable".into());
        }
        let mut pads = self.world.pads.lock().unwrap();
        let p = pads.entry(info.key.clone()).or_default();
        p.alive = true;
        p.created += 1;
        p.slot = slot;
        p.states.clear();
        drop(pads);
        self.world.log(format!("{}: pad created", info.key));
        Ok(MockPad { key: info.key.clone(), world: self.world.clone() })
    }

    fn preflight(&self, _cfg: &Config) -> Result<String, String> {
        if self.world.preflight_fail.load(Ordering::SeqCst) {
            Err("bus driver not installed".into())
        } else {
            Ok("mock bus".into())
        }
    }

    fn read_timeout(&self) -> Duration {
        Duration::from_millis(5)
    }
}

/// Polls `cond` until it is true or `timeout` elapses.
pub fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    cond()
}
