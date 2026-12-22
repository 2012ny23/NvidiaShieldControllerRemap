//! Device lifecycle tests against an in-memory backend (`mock.rs`).
//!
//! These exercise the *real* engine (`nvidiashieldcontrollerremap_core::engine`) used by every OS backend:
//! connection, disconnection and reconnection, crash containment and recovery, virtual
//! controller failure, pause/resume, sleep/wake, configuration reload, duplicate-input
//! prevention (hiding), multiple controllers and rumble forwarding.

mod mock;

use mock::{wait_until, MockPlatform, World};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{Daemon, Event, Shared, StopKind};
use nvidiashieldcontrollerremap_core::xbox::{buttons, XboxState};
use nvidiashieldcontrollerremap_tests::R;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

struct Harness {
    world: Arc<World>,
    tx: Sender<Event>,
    shared: Arc<Shared>,
    handle: Option<JoinHandle<StopKind>>,
}

impl Harness {
    fn start(cfg: Config, setup: impl FnOnce(&World)) -> Harness {
        let world = Arc::new(World::default());
        setup(&world);
        let platform = Arc::new(MockPlatform { world: world.clone() });
        let daemon = Daemon::new(platform, cfg);
        let shared = daemon.shared();
        let (tx, rx) = channel();
        let handle = std::thread::spawn(move || daemon.run(rx));
        Harness { world, tx, shared, handle: Some(handle) }
    }

    fn stop(&mut self, kind: StopKind) -> StopKind {
        self.tx.send(Event::Stop(kind)).unwrap();
        self.handle.take().unwrap().join().unwrap()
    }

    fn active(&self, key: &str) -> bool {
        self.shared.status_snapshot().controllers.iter().any(|c| c.key == key && c.phase == "active")
    }

    fn phase(&self, key: &str) -> Option<String> {
        self.shared.status_snapshot().controllers.iter().find(|c| c.key == key).map(|c| c.phase.clone())
    }

    fn last_state(&self, key: &str) -> Option<XboxState> {
        self.world.pad(key).states.last().copied()
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        if self.handle.is_some() {
            let _ = self.tx.send(Event::Stop(StopKind::ServiceStop));
            let _ = self.handle.take().unwrap().join();
        }
    }
}

fn press_a() -> Vec<u8> {
    R { b3: 0x01, ..R::default() }.bytes()
}

#[test]
fn connect_remap_and_hide() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")), "controller becomes active");
    assert!(h.world.pad("c1").alive, "virtual pad exists");
    assert!(h.world.hidden("c1"), "physical controller hidden");
    h.world.push("c1", press_a());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.buttons == buttons::A)));
    // Ordering: virtual pad is created before the physical controller is hidden.
    let ev = h.world.events();
    let created = ev.iter().position(|e| e == "c1: pad created").unwrap();
    let hidden = ev.iter().position(|e| e == "c1: suppress").unwrap();
    assert!(created < hidden);
}

#[test]
fn disconnect_releases_inputs_and_removes_virtual_pad() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.world.push("c1", R { b3: 0xFF, lt: 65535, rt: 65535, lx: 0, ..R::default() }.bytes());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.right_trigger == 255)));
    h.world.unplug("c1");
    assert!(wait_until(T, || !h.world.pad("c1").alive), "no ghost controller after disconnect");
    assert_eq!(h.world.pad("c1").states.last(), Some(&XboxState::NEUTRAL), "all inputs released before removal");
    let ev = h.world.events();
    let neutral = ev.iter().rposition(|e| e == "c1: pad neutral").unwrap();
    let destroyed = ev.iter().rposition(|e| e == "c1: pad destroyed").unwrap();
    assert!(neutral < destroyed);
    assert!(wait_until(T, || h.shared.status_snapshot().controllers.is_empty()));
}

#[test]
fn reconnect_creates_a_fresh_virtual_pad() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.world.unplug("c1");
    assert!(wait_until(T, || !h.world.pad("c1").alive));
    h.world.plug("c1");
    h.tx.send(Event::Rescan).unwrap();
    assert!(wait_until(T, || h.world.pad("c1").alive && h.world.pad("c1").created == 2));
    assert!(wait_until(T, || h.active("c1")));
    h.world.push("c1", press_a());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.buttons == buttons::A)));
}

#[test]
fn virtual_pad_failure_never_hides_the_physical_controller() {
    let h = Harness::start(Config::default(), |w| {
        w.plug("c1");
        w.pad_fail.store(true, Ordering::SeqCst);
    });
    assert!(wait_until(T, || h.world.opens.load(Ordering::SeqCst) >= 1));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!h.world.hidden("c1"), "must stay accessible when no virtual pad exists");
    assert!(!h.world.events().iter().any(|e| e == "c1: suppress"));
    // Recovers automatically once the backend works again (retry with back-off).
    h.world.pad_fail.store(false, Ordering::SeqCst);
    assert!(wait_until(Duration::from_secs(8), || h.active("c1")));
    assert!(h.world.hidden("c1"));
}

#[test]
fn failing_backend_preflight_leaves_everything_accessible() {
    let h = Harness::start(Config::default(), |w| {
        w.plug("c1");
        w.preflight_fail.store(true, Ordering::SeqCst);
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(h.world.opens.load(Ordering::SeqCst), 0);
    assert!(!h.world.hidden("c1"));
    let st = h.shared.status_snapshot();
    assert!(!st.backend_ok);
    assert!(st.to_text().contains("UNAVAILABLE"));
    // The controller is still listed (read-only), so status never says "none connected".
    assert!(h.phase("c1").is_some_and(|p| p.contains("left untouched")), "{:?}", h.phase("c1"));
    assert!(!st.to_text().contains("none connected"));
    // Hot-plug while unavailable: listed, never opened.
    h.world.plug("c2");
    h.tx.send(Event::Rescan).unwrap();
    assert!(wait_until(T, || h.phase("c2").is_some()));
    h.world.unplug("c1");
    h.tx.send(Event::Rescan).unwrap();
    assert!(wait_until(T, || h.phase("c1").is_none()));
    assert_eq!(h.world.opens.load(Ordering::SeqCst), 0);
}

#[test]
fn worker_crash_is_contained_and_recovered() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.world.push("c1", press_a());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.buttons == buttons::A)));
    h.world.devices.lock().unwrap().get_mut("c1").unwrap().panic_on_next_read = true;
    // Cleanup runs during unwinding: inputs released, pad destroyed, physical restored.
    assert!(wait_until(T, || h.world.events().iter().any(|e| e == "c1: release (unhide)")));
    assert_eq!(h.world.pad("c1").states.last(), Some(&XboxState::NEUTRAL));
    // ...and the controller comes back by itself.
    assert!(wait_until(Duration::from_secs(8), || h.world.pad("c1").created >= 2 && h.active("c1")));
}

#[test]
fn pause_returns_controller_and_resume_takes_it_back() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.tx.send(Event::Pause).unwrap();
    assert!(wait_until(T, || !h.world.pad("c1").alive && !h.world.hidden("c1")));
    assert!(wait_until(T, || h.shared.status_snapshot().paused));
    assert!(wait_until(T, || h.phase("c1").is_some_and(|p| p.starts_with("paused"))));
    // Paused: rescans must not grab it again.
    h.tx.send(Event::Rescan).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!h.world.pad("c1").alive);
    h.tx.send(Event::Resume).unwrap();
    assert!(wait_until(T, || h.active("c1") && h.world.hidden("c1")));
}

#[test]
fn service_stop_restores_access_but_system_shutdown_keeps_hiding() {
    let mut h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    assert_eq!(h.stop(StopKind::ServiceStop), StopKind::ServiceStop);
    assert!(!h.world.hidden("c1"));
    assert!(!h.world.pad("c1").alive);

    let mut h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.stop(StopKind::SystemShutdown);
    assert!(h.world.hidden("c1"), "persistent hiding survives a reboot");
    assert!(!h.world.pad("c1").alive, "but no virtual pad is left behind");
}

#[test]
fn unsupported_layout_is_released_and_not_retried() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    for _ in 0..60 {
        h.world.push("c1", vec![0x01; 16]); // 2015-style 16-byte reports
    }
    assert!(wait_until(T, || !h.world.pad("c1").alive && !h.world.hidden("c1")));
    let created = h.world.pad("c1").created;
    h.tx.send(Event::Rescan).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(h.world.pad("c1").created, created, "blocked until it reconnects");
    assert!(h.shared.status_snapshot().notes.iter().any(|n| n.contains("released")));
}

#[test]
fn multiple_controllers_are_independent() {
    let h = Harness::start(Config::default(), |w| {
        w.plug("c1");
        w.plug("c2");
    });
    assert!(wait_until(T, || h.active("c1") && h.active("c2")));
    let (s1, s2) = (h.world.pad("c1").slot, h.world.pad("c2").slot);
    assert_ne!(s1, s2, "each controller gets its own slot");
    h.world.push("c1", press_a());
    h.world.push("c2", R { b3: 0x02, ..R::default() }.bytes());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.buttons == buttons::A)
        && h.last_state("c2").is_some_and(|s| s.buttons == buttons::B)));
    h.world.unplug("c1");
    assert!(wait_until(T, || !h.world.pad("c1").alive));
    assert!(h.world.pad("c2").alive, "unplugging one controller leaves the other");
    h.world.push("c2", R { b3: 0x04, ..R::default() }.bytes());
    assert!(wait_until(T, || h.last_state("c2").is_some_and(|s| s.buttons == buttons::X)));
}

#[test]
fn suspend_and_resume_release_inputs_and_resync() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.world.push("c1", press_a());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.buttons == buttons::A)));
    h.tx.send(Event::Suspending).unwrap();
    assert!(wait_until(T, || h.last_state("c1") == Some(XboxState::NEUTRAL)), "nothing stays pressed across sleep");
    let neutrals = || h.world.events().iter().filter(|e| *e == "c1: pad neutral").count();
    let before = neutrals();
    h.tx.send(Event::Resumed).unwrap();
    // The resume resync has to come before new input.
    assert!(wait_until(T, || neutrals() > before));
    assert_eq!(h.last_state("c1"), Some(XboxState::NEUTRAL));
    // The same (unchanged) report is re-emitted after resync.
    h.world.push("c1", press_a());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.buttons == buttons::A)));
}

#[test]
fn rumble_is_forwarded_only_when_enabled() {
    let mut cfg = Config::default();
    cfg.rumble.enabled = true;
    let h = Harness::start(cfg, |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.world.rumble_requests.lock().unwrap().insert("c1".into(), (65535, 32768));
    assert!(wait_until(T, || h.world.written("c1").iter().any(|r| r[..6] == [0x04, 0x39, 0x00, 0x01, 32, 16])));
    h.world.unplug("c1");
    assert!(wait_until(T, || !h.world.pad("c1").alive));

    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.world.rumble_requests.lock().unwrap().insert("c1".into(), (65535, 65535));
    std::thread::sleep(Duration::from_millis(200));
    assert!(h.world.written("c1").is_empty(), "rumble is opt-in");
}

#[test]
fn controller_2015_is_mapped_and_rumbles_through_the_engine() {
    let mut cfg = Config::default();
    cfg.rumble.enabled = true;
    let mut h = Harness::start(cfg, |w| {
        w.plug("2015");
        w.plug("c1");
    });
    assert!(wait_until(T, || h.active("2015") && h.active("c1")), "both models at once");
    // B on the 2015 layout, A on the 2017 layout.
    h.world.push("2015", vec![1, 0x02, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0, 0, 0]);
    h.world.push("c1", R { b3: 0x01, ..R::default() }.bytes());
    assert!(wait_until(T, || h.last_state("2015").is_some_and(|s| s.buttons == buttons::B)));
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.buttons == buttons::A)));

    h.world.rumble_requests.lock().unwrap().insert("2015".into(), (0xFFFF, 0x8000));
    assert!(wait_until(T, || h.world.written("2015").contains(&vec![1, 0xFF, 0xFF, 0x00, 0x80, 0, 0])));
    h.stop(StopKind::ServiceStop);
    assert_eq!(h.world.written("2015").last(), Some(&vec![1, 0, 0, 0, 0, 0, 0]), "motors stopped on exit");
}

#[test]
fn switching_rumble_off_by_reload_stops_the_motors() {
    for key in ["2015", "c1"] {
        let mut cfg = Config::default();
        cfg.rumble.enabled = true;
        let h = Harness::start(cfg, |w| w.plug(key));
        assert!(wait_until(T, || h.active(key)));
        h.world.rumble_requests.lock().unwrap().insert(key.into(), (0xFFFF, 0xFFFF));
        assert!(wait_until(T, || !h.world.written(key).is_empty()));
        h.tx.send(Event::Reload(Box::default())).unwrap();
        let motors_off = |r: &Vec<u8>| if key == "2015" { r[1..5] == [0; 4] } else { r[4..6] == [0; 2] };
        assert!(wait_until(T, || h.world.written(key).last().is_some_and(motors_off)), "{key}");
        // The game keeps asking, but rumble stays off.
        let n = h.world.written(key).len();
        h.world.rumble_requests.lock().unwrap().insert(key.into(), (0x8000, 0x8000));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(h.world.written(key).len(), n, "{key}");
        // Switched on again: the game's current request is played.
        let mut cfg = Config::default();
        cfg.rumble.enabled = true;
        h.tx.send(Event::Reload(Box::new(cfg))).unwrap();
        assert!(wait_until(T, || h.world.written(key).last().is_some_and(|r| !motors_off(r))), "{key}");
    }
}

#[test]
fn hide_physical_false_never_suppresses() {
    let mut cfg = Config::default();
    cfg.general.hide_physical = false;
    let h = Harness::start(cfg, |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    assert!(!h.world.hidden("c1"));
}

#[test]
fn reload_applies_new_mapping_without_reconnect() {
    let h = Harness::start(Config::default(), |w| w.plug("c1"));
    assert!(wait_until(T, || h.active("c1")));
    h.world.push("c1", R { lt: 8000, ..R::default() }.bytes());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.left_trigger > 0 && s.left_trigger < 255)));
    let mut cfg = Config::default();
    cfg.triggers.profile = nvidiashieldcontrollerremap_core::trigger::TriggerProfileName::LegacyV4;
    h.tx.send(Event::Reload(Box::new(cfg))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    h.world.push("c1", R { lt: 8000, counter: 9, ..R::default() }.bytes());
    assert!(wait_until(T, || h.last_state("c1").is_some_and(|s| s.left_trigger == 255)));
    assert_eq!(h.world.pad("c1").created, 1, "no reconnect needed");
}

#[test]
fn start_paused_leaves_controller_alone() {
    let mut cfg = Config::default();
    cfg.general.start_paused = true;
    let h = Harness::start(cfg, |w| w.plug("c1"));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(h.world.opens.load(Ordering::SeqCst), 0);
    assert!(h.phase("c1").is_some_and(|p| p.starts_with("paused")));
    h.tx.send(Event::Resume).unwrap();
    assert!(wait_until(T, || h.active("c1")));
}

#[test]
fn crash_while_rumbling_stops_the_motors_of_both_models() {
    for (key, stop) in [
        ("2015", vec![1u8, 0, 0, 0, 0, 0, 0]),
        ("c1", {
            let mut r = vec![0u8; 33];
            (r[0], r[1], r[3]) = (0x04, 0x39, 0x01);
            r
        }),
    ] {
        let mut cfg = Config::default();
        cfg.rumble.enabled = true;
        let h = Harness::start(cfg, |w| w.plug(key));
        assert!(wait_until(T, || h.active(key)));
        h.world.rumble_requests.lock().unwrap().insert(key.into(), (0xFFFF, 0xFFFF));
        assert!(wait_until(T, || !h.world.written(key).is_empty()));
        h.world.rumble_requests.lock().unwrap().remove(key);
        h.world.devices.lock().unwrap().get_mut(key).unwrap().panic_on_next_read = true;
        assert!(wait_until(T, || h.world.written(key).contains(&stop)), "{key}: {:?}", h.world.written(key));
    }
}
