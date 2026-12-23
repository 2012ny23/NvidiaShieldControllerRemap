//! Device lifecycle engine shared by all operating-system backends.
//!
//! The engine owns the rules that make the product safe, so that every backend gets them
//! identically:
//!
//! 1. **Open** the physical controller (without hiding it).
//! 2. **Create the virtual pad.** If this fails, the physical controller is left untouched
//!    (never hidden), the failure is reported and retried with back-off.
//! 3. **Suppress** the physical controller (HidHide / EVIOCGRAB / IOKit seize) only after a
//!    working virtual pad exists.
//! 4. **Remap loop**: report → [`Session`] → virtual pad; rumble back to the device.
//! 5. **Ordered cleanup** – also on panic: stop rumble → send a neutral state (nothing can stay
//!    pressed) → destroy the virtual pad (no ghost controller) → release suppression when the
//!    exit reason requires it ([`ExitReason::restores_access`]).
//!
//! The [`Daemon`] supervises one worker thread per physical controller, reacts to hot-plug
//! notifications, sleep/resume, pause/resume and configuration reloads, and isolates panics
//! of individual workers.

use crate::config::Config;
use crate::ids::{Model, Transport};
use crate::session::{diagnostic_line, Health, Session};
use crate::status::{ControllerStatus, DaemonStatus};
use crate::xbox::XboxState;
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Identity and properties of one physical controller interface.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceInfo {
    /// Stable key for this device node (hidraw path, Windows interface path, IOKit registry ID).
    pub key: String,
    /// Path used to open the device.
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub transport: Transport,
    /// USB serial number or Bluetooth address, when available.
    pub serial: Option<String>,
    pub name: String,
}

impl DeviceInfo {
    pub fn model(&self) -> Model {
        Model::from_product_id(self.product_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOutcome {
    Report(usize),
    Timeout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    /// The device is gone.
    Disconnected(String),
    /// Temporarily not accessible (permissions not yet applied, exclusive access by another
    /// process, …). Retried with back-off.
    Busy(String),
    /// Any other I/O failure.
    Io(String),
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeviceError::Disconnected(m) => write!(f, "disconnected: {m}"),
            DeviceError::Busy(m) => write!(f, "busy: {m}"),
            DeviceError::Io(m) => write!(f, "I/O error: {m}"),
        }
    }
}

/// Why the daemon (or a worker) is stopping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StopKind {
    /// The operating system is shutting down / rebooting: keep persistent hiding so that the
    /// controller is hidden from the very start of the next session.
    SystemShutdown,
    /// The service was stopped by an administrator or uninstalled: restore access.
    ServiceStop,
    /// The user paused remapping: restore access.
    Pause,
    /// Configuration reload: workers restart immediately, keep hiding.
    Reload,
}

/// Why a worker ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitReason {
    Disconnected,
    Stopped(StopKind),
    Unsupported(String),
    VirtualFailed(String),
    OpenFailed(String),
    Panicked(String),
}

impl ExitReason {
    /// Whether the physical controller must be made accessible to applications again.
    ///
    /// Hiding is kept only when the device simply disappeared (it is gone anyway and keeping the
    /// entry hides it from the start when it returns), when the system shuts down, or during a
    /// configuration reload. Every failure path restores access.
    pub fn restores_access(&self) -> bool {
        !matches!(
            self,
            ExitReason::Disconnected
                | ExitReason::Stopped(StopKind::SystemShutdown)
                | ExitReason::Stopped(StopKind::Reload)
        )
    }
}

impl std::fmt::Display for ExitReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExitReason::Disconnected => write!(f, "disconnected"),
            ExitReason::Stopped(k) => write!(f, "stopped ({k:?})"),
            ExitReason::Unsupported(m) => write!(f, "unsupported device: {m}"),
            ExitReason::VirtualFailed(m) => write!(f, "virtual controller failed: {m}"),
            ExitReason::OpenFailed(m) => write!(f, "could not open device: {m}"),
            ExitReason::Panicked(m) => write!(f, "internal error (recovered): {m}"),
        }
    }
}

/// An opened physical controller.
pub trait PhysicalDevice {
    /// Reads one input report into `buf` (including the report ID byte).
    fn read_report(&mut self, buf: &mut [u8], timeout: Duration) -> Result<ReadOutcome, DeviceError>;
    /// Writes one output report (host command). Only called when [`Self::can_write_output`].
    fn write_output(&mut self, report: &[u8]) -> Result<(), DeviceError>;
    fn can_write_output(&self) -> bool;
    /// Hides / grabs / seizes the physical controller. `Ok(false)` = not possible here
    /// (reported in status, remapping continues).
    fn suppress(&mut self) -> Result<bool, DeviceError>;
    /// Releases suppression as appropriate for `reason` (see [`ExitReason::restores_access`]).
    fn release(&mut self, reason: &ExitReason);
}

/// A virtual Xbox-compatible controller.
pub trait VirtualPad {
    fn update(&mut self, state: &XboxState) -> Result<(), String>;
    /// Latest rumble request `(strong, weak)` as 16-bit magnitudes, if it changed. A rumble that
    /// started and ended since the last call is returned first, and its end by the next call.
    fn poll_rumble(&mut self) -> Option<(u16, u16)>;
    fn name(&self) -> String;
}

/// One operating-system backend.
pub trait Platform: Send + Sync + 'static {
    type Device: PhysicalDevice;
    type Pad: VirtualPad;

    fn name(&self) -> String;
    /// Lists supported controllers currently present.
    fn enumerate(&self, cfg: &Config) -> Vec<DeviceInfo>;
    fn open(&self, info: &DeviceInfo, cfg: &Config) -> Result<Self::Device, DeviceError>;
    fn create_pad(&self, info: &DeviceInfo, slot: usize) -> Result<Self::Pad, String>;
    /// Checks that the virtual controller backend works (at start, on resume, periodically
    /// while failing). A failing preflight must leave every physical controller accessible.
    fn preflight(&self, _cfg: &Config) -> Result<String, String> {
        Ok(String::new())
    }
    /// Called after all workers stopped, also for a pause.
    fn on_daemon_stop(&self, _kind: StopKind) {}
    fn read_timeout(&self) -> Duration {
        Duration::from_millis(50)
    }
}

const CONFIG_NOTE: &str = "the settings file has a mistake, so the default settings are used: ";

/// State shared between the daemon, its workers and the control channel.
pub struct Shared {
    config: RwLock<Arc<Config>>,
    config_generation: AtomicU64,
    pub status: Mutex<DaemonStatus>,
}

impl Shared {
    pub fn new(cfg: Config, platform_name: String) -> Arc<Shared> {
        Arc::new(Shared {
            config: RwLock::new(Arc::new(cfg)),
            config_generation: AtomicU64::new(0),
            status: Mutex::new(DaemonStatus {
                version: crate::VERSION.to_string(),
                platform: platform_name,
                ..Default::default()
            }),
        })
    }

    pub fn config(&self) -> Arc<Config> {
        self.config.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn config_generation(&self) -> u64 {
        self.config_generation.load(Ordering::Acquire)
    }

    pub fn set_config(&self, cfg: Config) {
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(cfg);
        self.config_generation.fetch_add(1, Ordering::AcqRel);
    }

    /// Shows in the status that the settings file could not be used at start.
    pub fn note_config_problem(&self, problem: &str) {
        log::error!("configuration: {problem}; using defaults");
        self.with_status(|s| s.note(format!("{CONFIG_NOTE}{problem}")));
    }

    pub fn status_snapshot(&self) -> DaemonStatus {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn with_status<R>(&self, f: impl FnOnce(&mut DaemonStatus) -> R) -> R {
        f(&mut self.status.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn with_controller(&self, key: &str, f: impl FnOnce(&mut ControllerStatus)) {
        self.with_status(|s| {
            if let Some(c) = s.controller_mut(key) {
                f(c)
            }
        })
    }
}

/// Per-worker control flags.
#[derive(Default)]
pub struct WorkerControl {
    stop: Mutex<Option<StopKind>>,
    resync: AtomicBool,
    asleep: AtomicBool,
}

impl WorkerControl {
    pub fn request_stop(&self, kind: StopKind) {
        let mut s = self.stop.lock().unwrap_or_else(|e| e.into_inner());
        if s.is_none() {
            *s = Some(kind);
        }
    }
    fn stop_requested(&self) -> Option<StopKind> {
        *self.stop.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Asks the worker to send a neutral state and re-emit the next real state.
    pub fn request_resync(&self) {
        self.resync.store(true, Ordering::Release);
    }
    /// While the system sleeps the motors stay off, whatever the game last asked for.
    pub fn set_asleep(&self, asleep: bool) {
        self.asleep.store(asleep, Ordering::Release);
    }
    fn is_asleep(&self) -> bool {
        self.asleep.load(Ordering::Acquire)
    }
    fn take_resync(&self) -> bool {
        self.resync.swap(false, Ordering::AcqRel)
    }
}

/// Ensures the cleanup order even when the worker panics.
struct Cleanup<D: PhysicalDevice, V: VirtualPad> {
    dev: Option<D>,
    pad: Option<V>,
    session_stop: Option<Vec<u8>>,
    reason: Option<ExitReason>,
}

impl<D: PhysicalDevice, V: VirtualPad> Cleanup<D, V> {
    fn finish(&mut self) {
        let reason = self.reason.clone().unwrap_or_else(|| ExitReason::Panicked("worker unwound".into()));
        if let (Some(dev), Some(stop)) = (self.dev.as_mut(), self.session_stop.take()) {
            if dev.can_write_output() {
                // Nobody sends it again later, and the 2015 controller never stops by itself.
                let _ = (0..MAX_WRITE_FAILURES).any(|_| dev.write_output(&stop).is_ok());
            }
        }
        if let Some(mut pad) = self.pad.take() {
            // Release every input before the virtual controller disappears.
            let _ = pad.update(&XboxState::NEUTRAL);
            drop(pad);
        }
        if let Some(mut dev) = self.dev.take() {
            dev.release(&reason);
            drop(dev);
        }
    }
}

impl<D: PhysicalDevice, V: VirtualPad> Drop for Cleanup<D, V> {
    fn drop(&mut self) {
        self.finish();
    }
}

/// Longest wait for input while rumble is on. Rumble requests are only looked at between reads, so
/// this is how late rumble can start and stop on an idle controller.
const RUMBLE_POLL: Duration = Duration::from_millis(10);
/// Failed output reports in a row after which a controller gets no more of them.
const MAX_WRITE_FAILURES: u32 = 3;
const WRITE_RETRY_DELAY: Duration = Duration::from_millis(500);

/// Runs one controller until it disconnects, fails or is asked to stop.
pub fn run_worker<P: Platform>(
    platform: &P,
    info: &DeviceInfo,
    slot: usize,
    ctl: &WorkerControl,
    shared: &Shared,
) -> ExitReason {
    let mut cfg = shared.config();
    let mut cfg_gen = shared.config_generation();
    let key = info.key.clone();

    shared.with_controller(&key, |c| c.phase = "opening".into());
    let dev = match platform.open(info, &cfg) {
        Ok(d) => d,
        Err(DeviceError::Disconnected(_)) => return ExitReason::Disconnected,
        Err(e) => return ExitReason::OpenFailed(e.to_string()),
    };

    shared.with_controller(&key, |c| c.phase = "creating virtual controller".into());
    let pad = match platform.create_pad(info, slot) {
        Ok(p) => p,
        Err(e) => {
            let reason = ExitReason::VirtualFailed(e);
            let mut dev = dev;
            dev.release(&reason);
            return reason;
        }
    };

    let mut guard: Cleanup<P::Device, P::Pad> =
        Cleanup { dev: Some(dev), pad: Some(pad), session_stop: None, reason: None };
    let vname = guard.pad.as_ref().map(|p| p.name());

    if let Err(e) = guard.pad.as_mut().unwrap().update(&XboxState::NEUTRAL) {
        guard.reason = Some(ExitReason::VirtualFailed(e.clone()));
        return ExitReason::VirtualFailed(e);
    }

    let mut hidden = false;
    if cfg.general.hide_physical {
        match guard.dev.as_mut().unwrap().suppress() {
            Ok(h) => hidden = h,
            Err(DeviceError::Disconnected(_)) => {
                guard.reason = Some(ExitReason::Disconnected);
                return ExitReason::Disconnected;
            }
            Err(e) => {
                log::warn!("[{}] could not hide the physical controller: {e}", info.name);
                shared.with_controller(&key, |c| c.last_error = Some(format!("hide failed: {e}")));
            }
        }
    }

    let can_write = guard.dev.as_ref().unwrap().can_write_output();
    shared.with_controller(&key, |c| {
        c.phase = "active".into();
        c.virtual_name = vname.clone();
        c.hidden = hidden;
        c.rumble_enabled = cfg.rumble.enabled && can_write;
    });
    log::info!(
        "[{}] active: {} -> {} (physical {})",
        info.name,
        info.transport,
        vname.as_deref().unwrap_or("?"),
        if hidden { "hidden" } else { "visible" }
    );

    let mut session = Session::for_model(&cfg, info.model());
    let mut buf = vec![0u8; 256];
    let mut io_errors = 0u32;
    let mut write_failures = 0u32;
    let mut write_after = Instant::now();
    let mut last_status = Instant::now();
    let mut diag_window = (Instant::now(), 0u32);

    let reason = loop {
        if let Some(kind) = ctl.stop_requested() {
            break ExitReason::Stopped(kind);
        }
        if ctl.take_resync() {
            if let Err(e) = guard.pad.as_mut().unwrap().update(&XboxState::NEUTRAL) {
                break ExitReason::VirtualFailed(e);
            }
            session.invalidate_output();
        }
        let generation = shared.config_generation();
        if generation != cfg_gen {
            cfg_gen = generation;
            cfg = shared.config();
            if let Some(state) = session.reconfigure(&cfg) {
                if let Err(e) = guard.pad.as_mut().unwrap().update(&state) {
                    break ExitReason::VirtualFailed(e);
                }
            }
            let works = can_write && write_failures < MAX_WRITE_FAILURES;
            shared.with_controller(&key, |c| c.rumble_enabled = cfg.rumble.enabled && works);
        }
        let mut timeout = platform.read_timeout();
        if cfg.rumble.enabled && can_write {
            timeout = timeout.min(RUMBLE_POLL);
        }
        if let Some(wait) = session.turbo_wait(Instant::now()) {
            timeout = timeout.min(wait.max(Duration::from_millis(1)));
        }

        match guard.dev.as_mut().unwrap().read_report(&mut buf, timeout) {
            Ok(ReadOutcome::Report(n)) => {
                io_errors = 0;
                let n = n.min(buf.len());
                // Before the report: a controller may send it only once.
                if ctl.take_resync() {
                    if let Err(e) = guard.pad.as_mut().unwrap().update(&XboxState::NEUTRAL) {
                        break ExitReason::VirtualFailed(e);
                    }
                    session.invalidate_output();
                }
                if let Some(state) = session.on_report(&buf[..n]) {
                    if let Err(e) = guard.pad.as_mut().unwrap().update(&state) {
                        break ExitReason::VirtualFailed(e);
                    }
                    if cfg.general.diagnostic {
                        let now = Instant::now();
                        if now.duration_since(diag_window.0) >= Duration::from_secs(1) {
                            diag_window = (now, 0);
                        }
                        if diag_window.1 < 20 {
                            diag_window.1 += 1;
                            if let Some(raw) = session.last_raw() {
                                log::info!("[{}] {}", info.name, diagnostic_line(raw, &state));
                            }
                        }
                    }
                }
            }
            Ok(ReadOutcome::Timeout) => {}
            Err(DeviceError::Disconnected(_)) => break ExitReason::Disconnected,
            Err(e) => {
                io_errors += 1;
                if io_errors == 1 {
                    log::warn!("[{}] read error: {e}", info.name);
                }
                if io_errors >= 20 {
                    break ExitReason::Disconnected;
                }
                thread::sleep(Duration::from_millis(10));
            }
        }

        if let Some(state) = session.tick(Instant::now()) {
            if let Err(e) = guard.pad.as_mut().unwrap().update(&state) {
                break ExitReason::VirtualFailed(e);
            }
        }

        if let Health::Unsupported(msg) = session.health() {
            break ExitReason::Unsupported(msg.clone());
        }

        let writing = can_write && write_failures < MAX_WRITE_FAILURES;
        let rumble = cfg.rumble.enabled && !ctl.is_asleep();
        // One request at a time, so that the next cannot replace one that was never sent.
        if !(writing && rumble && session.rumble.is_unsent()) {
            if let Some((strong, weak)) = guard.pad.as_mut().unwrap().poll_rumble() {
                session.set_rumble(strong, weak);
            }
        }
        if writing && Instant::now() >= write_after {
            for report in session.pending_output(Instant::now(), rumble) {
                if let Err(e) = guard.dev.as_mut().unwrap().write_output(&report) {
                    write_failures += 1;
                    write_after = Instant::now() + WRITE_RETRY_DELAY;
                    session.rumble.write_failed();
                    if write_failures == 1 {
                        log::warn!("[{}] output report failed, trying again: {e}", info.name);
                    } else if write_failures == MAX_WRITE_FAILURES {
                        log::warn!("[{}] rumble/battery disabled for this connection: {e}", info.name);
                        shared.with_controller(&key, |c| {
                            c.rumble_enabled = false;
                            c.last_error = Some(format!("output report failed: {e}"));
                        });
                    }
                    break;
                }
                write_failures = 0;
            }
            if cfg.rumble.enabled && session.rumble.is_active() {
                guard.session_stop = Some(crate::protocol::rumble_report(info.model(), 0, 0));
            }
        }

        if last_status.elapsed() >= Duration::from_millis(500) {
            last_status = Instant::now();
            let counters = session.counters;
            let battery = session.battery;
            let charger = session.charger;
            shared.with_controller(&key, |c| {
                c.counters = counters;
                c.battery = battery;
                c.charger = charger;
            });
        }
    };

    if let Some(stop) = session.rumble.stop_request() {
        guard.session_stop = Some(stop);
    }
    guard.reason = Some(reason.clone());
    guard.finish();
    reason
}

/// Events delivered to the daemon by the OS backend and the control channel.
#[derive(Debug, Clone)]
pub enum Event {
    /// Device arrival/removal (debounced).
    Rescan,
    /// The system is about to sleep.
    Suspending,
    /// The system resumed.
    Resumed,
    Pause,
    Resume,
    Reload(Box<Config>),
    Stop(StopKind),
}

struct Worker {
    handle: JoinHandle<ExitReason>,
    ctl: Arc<WorkerControl>,
    slot: usize,
    info: DeviceInfo,
    started: Instant,
}

/// Supervises one worker per physical controller.
pub struct Daemon<P: Platform> {
    platform: Arc<P>,
    shared: Arc<Shared>,
    workers: HashMap<String, Worker>,
    paused: bool,
    backend_ok: bool,
    /// key → (retry at, attempts)
    backoff: HashMap<String, (Instant, u32)>,
    /// Devices released as unsupported; ignored until they disappear.
    blocked: HashSet<String>,
    rescan_at: Option<Instant>,
    last_rescan: Instant,
    next_periodic: Instant,
    next_preflight: Option<Instant>,
}

/// Periodic safety-net rescan (hot-plug notifications are the primary mechanism).
pub const PERIODIC_RESCAN: Duration = Duration::from_secs(30);
const RESCAN_DEBOUNCE: Duration = Duration::from_millis(150);

impl<P: Platform> Daemon<P> {
    pub fn new(platform: Arc<P>, cfg: Config) -> Daemon<P> {
        let paused = cfg.general.start_paused;
        let shared = Shared::new(cfg, platform.name());
        shared.with_status(|s| s.paused = paused);
        Daemon {
            platform,
            shared,
            workers: HashMap::new(),
            paused,
            backend_ok: false,
            backoff: HashMap::new(),
            blocked: HashSet::new(),
            rescan_at: None,
            last_rescan: Instant::now(),
            next_periodic: Instant::now() + PERIODIC_RESCAN,
            next_preflight: None,
        }
    }

    pub fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    fn preflight(&mut self) {
        let cfg = self.shared.config();
        match self.platform.preflight(&cfg) {
            Ok(msg) => {
                if !self.backend_ok {
                    log::info!(
                        "virtual controller backend ready{}",
                        if msg.is_empty() { String::new() } else { format!(": {msg}") }
                    );
                }
                self.backend_ok = true;
                self.next_preflight = None;
                self.shared.with_status(|s| {
                    s.backend_ok = true;
                    s.backend_message = msg;
                });
            }
            Err(msg) => {
                if self.backend_ok || self.next_preflight.is_none() {
                    log::error!(
                        "virtual controller backend unavailable: {msg}. Physical controllers are left accessible."
                    );
                }
                self.backend_ok = false;
                self.next_preflight = Some(Instant::now() + PERIODIC_RESCAN);
                self.shared.with_status(|s| {
                    s.backend_ok = false;
                    s.backend_message = msg;
                });
            }
        }
    }

    fn free_slot(&self) -> usize {
        let used: HashSet<usize> = self.workers.values().map(|w| w.slot).collect();
        (0..).find(|i| !used.contains(i)).unwrap_or(0)
    }

    fn spawn(&mut self, info: DeviceInfo) {
        let slot = self.free_slot();
        let ctl = Arc::new(WorkerControl::default());
        let platform = self.platform.clone();
        let shared = self.shared.clone();
        let wctl = ctl.clone();
        let winfo = info.clone();
        self.shared.with_status(|s| {
            s.upsert(ControllerStatus::new(
                &info.key,
                &info.name,
                info.transport,
                info.product_id,
                info.serial.clone(),
                slot,
            ))
        });
        log::info!("controller detected: {} ({}, {})", info.name, info.transport, info.path);
        let spawned =
            thread::Builder::new().name(format!("controller-{}", slot + 1)).spawn(move || {
                match catch_unwind(AssertUnwindSafe(|| run_worker(&*platform, &winfo, slot, &wctl, &shared))) {
                    Ok(r) => r,
                    Err(p) => {
                        let msg = p
                            .downcast_ref::<&str>()
                            .map(|s| s.to_string())
                            .or_else(|| p.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "panic".into());
                        ExitReason::Panicked(msg)
                    }
                }
            });
        match spawned {
            Ok(handle) => {
                self.workers.insert(info.key.clone(), Worker { handle, ctl, slot, info, started: Instant::now() });
            }
            Err(e) => {
                log::error!("could not start worker thread: {e}");
                self.shared.with_status(|s| s.remove(&info.key));
            }
        }
    }

    fn reap(&mut self) {
        let finished: Vec<String> =
            self.workers.iter().filter(|(_, w)| w.handle.is_finished()).map(|(k, _)| k.clone()).collect();
        for key in finished {
            let w = self.workers.remove(&key).expect("worker exists");
            let reason = w.handle.join().unwrap_or_else(|_| ExitReason::Panicked("join failed".into()));
            let ran_for = w.started.elapsed();
            self.after_exit(&key, &w.info, reason, ran_for);
        }
    }

    fn after_exit(&mut self, key: &str, info: &DeviceInfo, reason: ExitReason, ran_for: Duration) {
        let now = Instant::now();
        match &reason {
            ExitReason::Disconnected => {
                log::info!("[{}] disconnected; virtual controller removed", info.name);
                self.backoff.insert(key.to_string(), (now + Duration::from_millis(300), 0));
                self.shared.with_status(|s| s.remove(key));
            }
            ExitReason::Stopped(_) => {
                self.shared.with_status(|s| s.remove(key));
            }
            ExitReason::Unsupported(m) => {
                log::warn!("[{}] released: {m}", info.name);
                self.blocked.insert(key.to_string());
                self.shared.with_status(|s| {
                    s.remove(key);
                    s.note(format!("{} released: {m}", info.name));
                });
            }
            other => {
                // A worker that ran for a while before failing starts a fresh back-off sequence.
                let previous = if ran_for >= Duration::from_secs(30) {
                    0
                } else {
                    self.backoff.get(key).map(|b| b.1).unwrap_or(0)
                };
                let attempts = previous + 1;
                let delay = Duration::from_millis(match attempts {
                    1 => 1000,
                    2 => 2000,
                    3 => 5000,
                    4 => 10_000,
                    _ => 30_000,
                });
                log::warn!("[{}] {other}; retrying in {:?}", info.name, delay);
                self.backoff.insert(key.to_string(), (now + delay, attempts));
                if matches!(other, ExitReason::VirtualFailed(_)) {
                    // Re-check the backend; on failure every controller stays accessible.
                    self.preflight();
                }
                self.shared.with_status(|s| {
                    if let Some(c) = s.controller_mut(key) {
                        c.phase = format!("waiting to retry ({other})");
                        c.last_error = Some(other.to_string());
                        c.hidden = false;
                        c.virtual_name = None;
                    }
                });
            }
        }
    }

    /// While paused, or while no virtual controller can be created, controllers are never
    /// opened. They are still listed (read-only enumeration) so `status` shows what is
    /// connected and that it is being left untouched, instead of "none connected".
    fn list_untouched(&mut self) {
        let cfg = self.shared.config();
        let present = self.platform.enumerate(&cfg);
        let phase = if self.paused {
            "paused - left untouched"
        } else {
            "detected - left untouched (no virtual controller available)"
        };
        let running: HashSet<String> = self.workers.keys().cloned().collect();
        let present_keys: HashSet<&str> = present.iter().map(|d| d.key.as_str()).collect();
        self.shared.with_status(|s| {
            s.controllers.retain(|c| running.contains(&c.key) || present_keys.contains(c.key.as_str()));
            for (i, info) in present.iter().enumerate() {
                if running.contains(&info.key) {
                    continue;
                }
                let mut st = ControllerStatus::new(
                    &info.key,
                    &info.name,
                    info.transport,
                    info.product_id,
                    info.serial.clone(),
                    i,
                );
                st.phase = phase.into();
                s.upsert(st);
            }
        });
    }

    fn rescan(&mut self) {
        self.rescan_at = None;
        self.last_rescan = Instant::now();
        if self.paused || !self.backend_ok {
            self.list_untouched();
            return;
        }
        let cfg = self.shared.config();
        let present = self.platform.enumerate(&cfg);
        let present_keys: HashSet<&str> = present.iter().map(|d| d.key.as_str()).collect();
        self.blocked.retain(|k| present_keys.contains(k.as_str()));
        self.backoff.retain(|k, _| present_keys.contains(k.as_str()));
        // Remove stale status entries of devices that are neither running nor present.
        let running: HashSet<String> = self.workers.keys().cloned().collect();
        self.shared.with_status(|s| {
            s.controllers.retain(|c| running.contains(&c.key) || present_keys.contains(c.key.as_str()))
        });
        let now = Instant::now();
        for info in present {
            if self.workers.contains_key(&info.key) || self.blocked.contains(&info.key) {
                continue;
            }
            if let Some((at, _)) = self.backoff.get(&info.key) {
                if *at > now {
                    continue;
                }
            }
            self.spawn(info);
        }
    }

    fn stop_all(&mut self, kind: StopKind) {
        for w in self.workers.values() {
            w.ctl.request_stop(kind);
        }
        let keys: Vec<String> = self.workers.keys().cloned().collect();
        for key in keys {
            if let Some(w) = self.workers.remove(&key) {
                let reason = w.handle.join().unwrap_or_else(|_| ExitReason::Panicked("join failed".into()));
                log::info!("[{}] {reason}", w.info.name);
                self.shared.with_status(|s| s.remove(&key));
            }
        }
    }

    fn next_deadline(&self) -> Instant {
        let mut d = self.next_periodic;
        if let Some(r) = self.rescan_at {
            d = d.min(r);
        }
        if let Some(p) = self.next_preflight {
            d = d.min(p);
        }
        let now = Instant::now();
        for (k, (at, _)) in &self.backoff {
            if *at > now && !self.workers.contains_key(k) {
                d = d.min(*at);
            }
        }
        // Reap finished workers promptly.
        d.min(Instant::now() + Duration::from_millis(250))
    }

    /// Runs until a `Stop` event arrives or the event channel closes. Returns the stop kind.
    pub fn run(mut self, events: Receiver<Event>) -> StopKind {
        log::info!("{} {} starting on {}", crate::PRODUCT_NAME, crate::VERSION, self.platform.name());
        self.preflight();
        if self.paused {
            log::info!("starting paused");
            self.platform.on_daemon_stop(StopKind::Pause);
        }
        self.rescan();
        loop {
            let deadline = self.next_deadline();
            let wait = deadline.saturating_duration_since(Instant::now());
            match events.recv_timeout(wait) {
                Ok(Event::Rescan) => {
                    let at = Instant::now() + RESCAN_DEBOUNCE;
                    self.rescan_at = Some(self.rescan_at.map_or(at, |r| r.min(at)));
                }
                Ok(Event::Suspending) => {
                    log::info!("system suspending: releasing all virtual inputs");
                    for w in self.workers.values() {
                        w.ctl.set_asleep(true);
                        w.ctl.request_resync();
                    }
                }
                Ok(Event::Resumed) => {
                    log::info!("system resumed: resynchronising controllers");
                    for w in self.workers.values() {
                        w.ctl.set_asleep(false);
                        w.ctl.request_resync();
                    }
                    self.backoff.clear();
                    self.preflight();
                    self.rescan();
                }
                Ok(Event::Pause) => {
                    if !self.paused {
                        log::info!("paused: physical controllers returned to applications");
                        self.paused = true;
                        self.stop_all(StopKind::Pause);
                        // Also controllers that are unplugged now but were left hidden.
                        self.platform.on_daemon_stop(StopKind::Pause);
                        self.shared.with_status(|s| s.paused = true);
                        self.list_untouched();
                    }
                }
                Ok(Event::Resume) => {
                    if self.paused {
                        log::info!("resumed");
                        self.paused = false;
                        self.shared.with_status(|s| s.paused = false);
                        self.backoff.clear();
                        self.rescan();
                    }
                }
                Ok(Event::Reload(cfg)) => {
                    let old = self.shared.config();
                    let restart = old.general.hide_physical != cfg.general.hide_physical
                        || old.general.extra_product_ids != cfg.general.extra_product_ids;
                    crate::logging::set_level(&cfg.general.log_level);
                    self.shared.set_config(*cfg);
                    self.shared.with_status(|s| s.notes.retain(|n| !n.starts_with(CONFIG_NOTE)));
                    log::info!("configuration reloaded");
                    if restart {
                        self.stop_all(StopKind::Reload);
                        // Hidden again below, if that is still wanted.
                        self.platform.on_daemon_stop(StopKind::Pause);
                        self.blocked.clear();
                    }
                    self.rescan();
                }
                Ok(Event::Stop(kind)) => {
                    log::info!("stopping ({kind:?})");
                    self.stop_all(kind);
                    self.platform.on_daemon_stop(kind);
                    return kind;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.stop_all(StopKind::ServiceStop);
                    self.platform.on_daemon_stop(StopKind::ServiceStop);
                    return StopKind::ServiceStop;
                }
            }

            self.reap();
            let now = Instant::now();
            if self.next_preflight.is_some_and(|p| p <= now) {
                self.preflight();
                if self.backend_ok {
                    self.rescan();
                }
            }
            let backoff_due = self
                .backoff
                .iter()
                .any(|(k, (at, _))| *at <= now && *at > self.last_rescan && !self.workers.contains_key(k));
            if self.rescan_at.is_some_and(|r| r <= now) || backoff_due {
                self.rescan();
            }
            if now >= self.next_periodic {
                self.next_periodic = now + PERIODIC_RESCAN;
                self.rescan();
            }
        }
    }
}
