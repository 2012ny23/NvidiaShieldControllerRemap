//! The real driver engine running against simulated controllers, entirely in memory.

use crate::controller::Controller;
use crate::device::{Device, Link};
use crate::Model;
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{
    Daemon, DeviceError, DeviceInfo, Event, ExitReason, PhysicalDevice, Platform, ReadOutcome, Shared, StopKind,
    VirtualPad,
};
use nvidiashieldcontrollerremap_core::ids::Transport;
use nvidiashieldcontrollerremap_core::rumble::RumbleInbox;
use nvidiashieldcontrollerremap_core::status::DaemonStatus;
use nvidiashieldcontrollerremap_core::XboxState;
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Port {
    model: Model,
    name: &'static str,
    connected: bool,
    /// Counts connections, so that a driver still holding the previous one notices.
    generation: u64,
    hidden: bool,
    input: VecDeque<Vec<u8>>,
    output: VecDeque<Vec<u8>>,
    pad: Option<Vec<XboxState>>,
    rumble: RumbleInbox,
    failing_writes: u32,
}

#[derive(Default)]
struct World {
    ports: Mutex<BTreeMap<String, Port>>,
    changed: Condvar,
}

impl World {
    fn ports(&self) -> MutexGuard<'_, BTreeMap<String, Port>> {
        self.ports.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The connection of a [`Device`] to a [`Host`].
pub struct MemoryLink {
    world: Arc<World>,
    events: Sender<Event>,
    key: String,
}

impl Link for MemoryLink {
    fn plug(&mut self, controller: &Controller) -> io::Result<()> {
        let mut ports = self.world.ports();
        let port = ports.entry(self.key.clone()).or_default();
        port.model = controller.model();
        port.name = controller.name();
        port.connected = true;
        port.generation += 1;
        port.input.clear();
        port.output.clear();
        drop(ports);
        let _ = self.events.send(Event::Rescan);
        Ok(())
    }

    fn unplug(&mut self) -> io::Result<()> {
        if let Some(port) = self.world.ports().get_mut(&self.key) {
            port.connected = false;
        }
        self.world.changed.notify_all();
        let _ = self.events.send(Event::Rescan);
        Ok(())
    }

    fn send(&mut self, report: &[u8]) -> io::Result<()> {
        if let Some(port) = self.world.ports().get_mut(&self.key) {
            port.input.push_back(report.to_vec());
        }
        self.world.changed.notify_all();
        Ok(())
    }

    fn receive(&mut self) -> io::Result<Vec<Vec<u8>>> {
        Ok(self.world.ports().get_mut(&self.key).map(|p| p.output.drain(..).collect()).unwrap_or_default())
    }
}

struct SimPlatform {
    world: Arc<World>,
}

struct SimDevice {
    world: Arc<World>,
    key: String,
    generation: u64,
}

struct SimPad {
    world: Arc<World>,
    key: String,
}

fn gone() -> DeviceError {
    DeviceError::Disconnected("unplugged".into())
}

impl PhysicalDevice for SimDevice {
    fn read_report(&mut self, buf: &mut [u8], timeout: Duration) -> Result<ReadOutcome, DeviceError> {
        let end = Instant::now() + timeout;
        let mut ports = self.world.ports();
        loop {
            let port = ports.get_mut(&self.key).ok_or_else(gone)?;
            if !port.connected || port.generation != self.generation {
                return Err(gone());
            }
            if let Some(r) = port.input.pop_front() {
                let n = r.len().min(buf.len());
                buf[..n].copy_from_slice(&r[..n]);
                return Ok(ReadOutcome::Report(n));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(ReadOutcome::Timeout);
            }
            ports = self.world.changed.wait_timeout(ports, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    fn write_output(&mut self, report: &[u8]) -> Result<(), DeviceError> {
        let mut ports = self.world.ports();
        let port = ports.get_mut(&self.key).filter(|p| p.connected && p.generation == self.generation);
        let port = port.ok_or_else(gone)?;
        if port.failing_writes > 0 {
            port.failing_writes -= 1;
            return Err(DeviceError::Io("simulated write error".into()));
        }
        port.output.push_back(report.to_vec());
        Ok(())
    }

    fn can_write_output(&self) -> bool {
        true
    }

    fn suppress(&mut self) -> Result<bool, DeviceError> {
        self.world.ports().get_mut(&self.key).ok_or_else(gone)?.hidden = true;
        Ok(true)
    }

    fn release(&mut self, reason: &ExitReason) {
        if reason.restores_access() {
            if let Some(p) = self.world.ports().get_mut(&self.key) {
                p.hidden = false;
            }
        }
    }
}

impl VirtualPad for SimPad {
    fn update(&mut self, state: &XboxState) -> Result<(), String> {
        let mut ports = self.world.ports();
        let states = ports.get_mut(&self.key).and_then(|p| p.pad.as_mut()).ok_or("the virtual pad is gone")?;
        states.push(*state);
        Ok(())
    }

    fn poll_rumble(&mut self) -> Option<(u16, u16)> {
        self.world.ports().get_mut(&self.key)?.rumble.take()
    }

    fn name(&self) -> String {
        format!("simulated Xbox controller for {}", self.key)
    }
}

impl Drop for SimPad {
    fn drop(&mut self) {
        if let Some(p) = self.world.ports().get_mut(&self.key) {
            p.pad = None;
        }
    }
}

impl Platform for SimPlatform {
    type Device = SimDevice;
    type Pad = SimPad;

    fn name(&self) -> String {
        "simulation".into()
    }

    fn enumerate(&self, _: &Config) -> Vec<DeviceInfo> {
        let ports = self.world.ports();
        let present = ports.iter().filter(|(_, p)| p.connected);
        present
            .map(|(key, p)| DeviceInfo {
                key: key.clone(),
                path: key.clone(),
                vendor_id: 0x0955,
                product_id: if p.model == Model::Shield2015 { 0x7210 } else { 0x7214 },
                transport: Transport::Usb,
                serial: Some(key.clone()),
                name: p.name.into(),
            })
            .collect()
    }

    fn open(&self, info: &DeviceInfo, _: &Config) -> Result<SimDevice, DeviceError> {
        let ports = self.world.ports();
        let port = ports.get(&info.key).filter(|p| p.connected).ok_or_else(gone)?;
        Ok(SimDevice { world: self.world.clone(), key: info.key.clone(), generation: port.generation })
    }

    fn create_pad(&self, info: &DeviceInfo, _: usize) -> Result<SimPad, String> {
        self.world.ports().get_mut(&info.key).ok_or("unplugged")?.pad = Some(Vec::new());
        Ok(SimPad { world: self.world.clone(), key: info.key.clone() })
    }

    /// As on Windows, where hiding outlasts the connection.
    fn on_daemon_stop(&self, kind: StopKind) {
        if matches!(kind, StopKind::ServiceStop | StopKind::Pause) {
            self.world.ports().values_mut().for_each(|p| p.hidden = false);
        }
    }
}

/// The real driver engine, with simulated controllers on one side and simulated virtual Xbox
/// controllers on the other. Works on every operating system and needs no permissions.
pub struct Host {
    world: Arc<World>,
    shared: Arc<Shared>,
    events: Sender<Event>,
    thread: Option<JoinHandle<StopKind>>,
}

impl Host {
    pub fn start(config: Config) -> Host {
        let world = Arc::new(World::default());
        let daemon = Daemon::new(Arc::new(SimPlatform { world: world.clone() }), config);
        let shared = daemon.shared();
        let (events, receiver) = channel();
        let thread = std::thread::spawn(move || daemon.run(receiver));
        Host { world, shared, events, thread: Some(thread) }
    }

    /// Plugs in a controller and waits until the driver uses it.
    pub fn connect(&self, model: Model) -> io::Result<Device<MemoryLink>> {
        self.connect_controller(Controller::new(model))
    }

    pub fn connect_controller(&self, controller: Controller) -> io::Result<Device<MemoryLink>> {
        let key = {
            let mut ports = self.world.ports();
            let key = format!("sim-{}", ports.len() + 1);
            ports.insert(key.clone(), Port::default());
            key
        };
        let link = MemoryLink { world: self.world.clone(), events: self.events.clone(), key };
        let mut device = Device::connect(controller, link)?;
        self.wait_until(&mut device, Duration::from_secs(10), |host, key| host.is_active(key).then_some(()))
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "the driver did not start using the controller"))?;
        Ok(device)
    }

    fn is_active(&self, key: &str) -> bool {
        self.status().controllers.iter().any(|c| c.key == key && c.phase == "active")
    }

    fn wait_until<T>(
        &self,
        device: &mut Device<MemoryLink>,
        timeout: Duration,
        mut done: impl FnMut(&Host, &str) -> Option<T>,
    ) -> Option<T> {
        let end = Instant::now() + timeout;
        loop {
            device.wait(Duration::from_millis(1)).ok()?;
            if let Some(v) = done(self, &device.link().key) {
                return Some(v);
            }
            if Instant::now() >= end {
                return None;
            }
        }
    }

    /// Waits until the virtual Xbox controller of `device` is in a matching state and returns it.
    /// The error says what the state was instead.
    pub fn wait_for(
        &self,
        device: &mut Device<MemoryLink>,
        timeout: Duration,
        matches: impl Fn(&XboxState) -> bool,
    ) -> Result<XboxState, String> {
        self.wait_until(device, timeout, |host, key| host.latest(key).filter(&matches))
            .ok_or_else(|| format!("no matching state within {timeout:?}; the last one was {:?}", self.xbox(device)))
    }

    fn latest(&self, key: &str) -> Option<XboxState> {
        self.world.ports().get(key)?.pad.as_ref()?.last().copied()
    }

    /// What a game sees now. `None` when there is no virtual Xbox controller.
    pub fn xbox(&self, device: &Device<MemoryLink>) -> Option<XboxState> {
        self.latest(&device.link().key)
    }

    /// Everything a game has seen since the virtual Xbox controller appeared.
    pub fn xbox_history(&self, device: &Device<MemoryLink>) -> Vec<XboxState> {
        self.world.ports().get(&device.link().key).and_then(|p| p.pad.clone()).unwrap_or_default()
    }

    /// Whether the physical controller is hidden from games.
    pub fn is_hidden(&self, device: &Device<MemoryLink>) -> bool {
        self.world.ports().get(&device.link().key).is_some_and(|p| p.hidden)
    }

    /// A game asks for rumble on the virtual Xbox controller.
    pub fn rumble(&self, device: &Device<MemoryLink>, strong: u16, weak: u16) {
        if let Some(p) = self.world.ports().get_mut(&device.link().key) {
            p.rumble.put(strong, weak);
        }
    }

    /// The driver's next `count` output reports to this controller fail and are lost.
    pub fn fail_writes(&self, device: &Device<MemoryLink>, count: u32) {
        if let Some(p) = self.world.ports().get_mut(&device.link().key) {
            p.failing_writes = count;
        }
    }

    /// Sends the driver an event such as pause, sleep or a new configuration.
    pub fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }

    pub fn status(&self) -> DaemonStatus {
        self.shared.status_snapshot()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.events.send(Event::Stop(StopKind::ServiceStop));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
