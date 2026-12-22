//! End-to-end test of the Linux backend through the real kernel HID stack.
//!
//! A simulated SHIELD controller (`shield_sim`; first 2017, then 2015) is created with `/dev/uhid`.
//! The kernel binds hid-generic and creates a hidraw node exactly as for real hardware; the actual
//! daemon (`Daemon<LinuxPlatform>`) then discovers it, creates the uinput Xbox 360 pad, and we check:
//!
//! * every button, stick, trigger and D-pad direction of the "controller" arrives as the right
//!   evdev event and nothing else moves,
//! * a game's FF_RUMBLE effect on the virtual pad runs the motors of the "controller", and stopping
//!   it stops them,
//! * unplugging releases every input and removes the virtual pad (no ghost controller).
//!
//! The virtual device uses BUS_VIRTUAL so the in-kernel hid-nvidia-shield driver (USB/BT only)
//! does not claim it. Requires root, uhid and uinput: CI runs it with sudo. Skips otherwise
//! (fails instead when NVIDIASHIELDCONTROLLERREMAP_REQUIRE_UINPUT is set).

#![cfg(target_os = "linux")]

use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{Daemon, Event, StopKind};
use nvidiashieldcontrollerremap_linux::codes::*;
use nvidiashieldcontrollerremap_linux::ioctl::iow;
use nvidiashieldcontrollerremap_linux::platform::LinuxPlatform;
use shield_sim::uhid::UhidLink;
use shield_sim::{Action, Button, Controller, Device, Dpad, Model, Side};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};

const EVIOCSFF: libc::Ioctl = iow::<libc::ff_effect>(b'E', 0x80);

fn find_virtual_pad(hidraw_name: &str) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir("/sys/class/input").ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("event") {
            continue;
        }
        let phys = std::fs::read_to_string(e.path().join("device/phys")).unwrap_or_default();
        if phys.contains(hidraw_name) && phys.starts_with("nvidiashieldcontrollerremap/") {
            return Some(std::path::PathBuf::from("/dev/input").join(n));
        }
    }
    None
}

/// Button and axis events as (type, code, value), read while the controller keeps working.
fn read_events(pad: &mut Device<UhidLink>, fd: i32, timeout: Duration) -> Vec<(u16, u16, i32)> {
    let sz = std::mem::size_of::<libc::input_event>();
    let mut out = Vec::new();
    let mut buf = vec![0u8; sz * 64];
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            for c in buf[..n as usize].chunks_exact(sz) {
                let e: libc::input_event = unsafe { std::ptr::read_unaligned(c.as_ptr().cast()) };
                if e.type_ == EV_KEY || e.type_ == EV_ABS {
                    out.push((e.type_, e.code, e.value));
                }
            }
        } else {
            pad.wait(Duration::from_millis(5)).unwrap();
        }
    }
    out
}

/// The events that one change causes: waits for the first, then a little longer for any others.
fn next_events(pad: &mut Device<UhidLink>, fd: i32) -> Vec<(u16, u16, i32)> {
    let end = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    while events.is_empty() && Instant::now() < end {
        events = read_events(pad, fd, Duration::from_millis(5));
    }
    events.extend(read_events(pad, fd, Duration::from_millis(40)));
    events
}

/// Lets the controller work until its left motor runs at this level.
fn wait_motor(pad: &mut Device<UhidLink>, level: f64) {
    let end = Instant::now() + Duration::from_secs(5);
    while pad.controller().rumble().left != level {
        assert!(Instant::now() < end, "left motor not at {level}: {:?}", pad.controller().rumble_history());
        pad.wait(Duration::from_millis(5)).unwrap();
    }
}

fn wait<T>(timeout: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + timeout;
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn simulated_shield_2017_end_to_end() {
    end_to_end(Model::Shield2017);
}

#[test]
fn simulated_shield_2015_end_to_end() {
    end_to_end(Model::Shield2015);
}

/// Every control with the event it must cause: (action, type, code, value).
fn inputs() -> Vec<(Action, u16, u16, i32)> {
    let mut v: Vec<(Action, u16, u16, i32)> = [
        (Button::A, BTN_A),
        (Button::B, BTN_B),
        (Button::X, BTN_X),
        (Button::Y, BTN_Y),
        (Button::LB, BTN_TL),
        (Button::RB, BTN_TR),
        (Button::L3, BTN_THUMBL),
        (Button::R3, BTN_THUMBR),
        (Button::Start, BTN_START),
        (Button::Back, BTN_SELECT),
        (Button::Home, BTN_MODE),
    ]
    .into_iter()
    .map(|(b, code)| (Action::Press(b), EV_KEY, code, 1))
    .collect();
    v.extend([
        (Action::Dpad(Dpad::Up), EV_ABS, ABS_HAT0Y, -1),
        (Action::Dpad(Dpad::Right), EV_ABS, ABS_HAT0X, 1),
        (Action::Dpad(Dpad::Down), EV_ABS, ABS_HAT0Y, 1),
        (Action::Dpad(Dpad::Left), EV_ABS, ABS_HAT0X, -1),
        (Action::Trigger(Side::Left, 1.0), EV_ABS, ABS_Z, 255),
        (Action::Trigger(Side::Right, 1.0), EV_ABS, ABS_RZ, 255),
        // Up is negative on Linux, as with the kernel's xpad driver.
        (Action::Stick(Side::Left, 1.0, 0.0), EV_ABS, ABS_X, 32767),
        (Action::Stick(Side::Left, -1.0, 0.0), EV_ABS, ABS_X, -32768),
        (Action::Stick(Side::Left, 0.0, 1.0), EV_ABS, ABS_Y, -32768),
        (Action::Stick(Side::Left, 0.0, -1.0), EV_ABS, ABS_Y, 32767),
        (Action::Stick(Side::Right, 1.0, 0.0), EV_ABS, ABS_RX, 32767),
        (Action::Stick(Side::Right, -1.0, 0.0), EV_ABS, ABS_RX, -32768),
        (Action::Stick(Side::Right, 0.0, 1.0), EV_ABS, ABS_RY, -32768),
        (Action::Stick(Side::Right, 0.0, -1.0), EV_ABS, ABS_RY, 32767),
    ]);
    v
}

fn play(fd: i32, effect: &libc::ff_effect, value: i32) {
    let mut ev: libc::input_event = unsafe { std::mem::zeroed() };
    ev.type_ = EV_FF;
    ev.code = effect.id as u16;
    ev.value = value;
    let size = std::mem::size_of_val(&ev);
    assert_eq!(unsafe { libc::write(fd, (&ev as *const libc::input_event).cast(), size) }, size as isize);
}

/// Each daemon claims every SHIELD controller it finds, so the tests must not overlap.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn end_to_end(model: Model) {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let need = std::env::var_os("NVIDIASHIELDCONTROLLERREMAP_REQUIRE_UINPUT").is_some();
    let uinput = nvidiashieldcontrollerremap_linux::uinput::check_available();
    let mut pad = match (Device::connect(Controller::new(model), UhidLink::new()), uinput) {
        (Ok(p), Ok(())) => p,
        (p, i) => {
            let msg = format!("uhid: {:?}, uinput: {:?}", p.err().map(|e| e.to_string()), i.err());
            if need {
                panic!("required kernel interfaces unavailable: {msg}");
            }
            eprintln!("SKIPPED: {msg}");
            return;
        }
    };
    let hidraw = pad.link().hidraw().expect("hidraw node of the simulated controller");
    let hidraw_name = hidraw.file_name().unwrap().to_string_lossy().to_string();

    // Run the real daemon.
    let mut cfg = Config::default();
    cfg.rumble.enabled = true;
    cfg.rumble.strength = 1.0;
    let daemon = Daemon::new(Arc::new(LinuxPlatform::default()), cfg);
    let (tx, rx) = channel();
    let handle = std::thread::spawn(move || daemon.run(rx));

    let node = wait(Duration::from_secs(10), || find_virtual_pad(&hidraw_name)).expect("virtual Xbox 360 pad created");
    let f = std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(&node).unwrap();
    let fd = f.as_raw_fd();
    let _ = read_events(&mut pad, fd, Duration::from_millis(200)); // drain initial state

    for (action, kind, code, value) in inputs() {
        pad.apply(action.clone()).unwrap();
        assert_eq!(next_events(&mut pad, fd), [(kind, code, value)], "{action:?}");
        pad.neutral().unwrap();
        // A centred Y axis is -1, because xpad (and so this pad) inverts Y with a bitwise not.
        let rest = if kind == EV_ABS && matches!(code, ABS_Y | ABS_RY) { -1 } else { 0 };
        assert_eq!(next_events(&mut pad, fd), [(kind, code, rest)], "{action:?} released");
    }

    // Rumble from a "game" runs the motors of the controller.
    let mut eff: libc::ff_effect = unsafe { std::mem::zeroed() };
    eff.type_ = FF_RUMBLE;
    eff.id = -1;
    let r = libc::ff_rumble_effect { strong_magnitude: 0xFFFF, weak_magnitude: 0x8000 };
    unsafe { std::ptr::write_unaligned(eff.u.as_mut_ptr().cast(), r) };
    assert_eq!(unsafe { libc::ioctl(fd, EVIOCSFF, &mut eff) }, 0, "FF upload");
    play(fd, &eff, 1);
    wait_motor(&mut pad, 1.0);
    pad.wait(Duration::from_millis(1500)).unwrap();
    let motors = pad.controller().rumble();
    assert!(motors.left == 1.0 && (motors.right - 0.5).abs() < 0.001, "still running after 1.5 s: {motors:?}");
    // A second effect that ends does not end the first.
    let mut other = eff;
    other.id = -1;
    assert_eq!(unsafe { libc::ioctl(fd, EVIOCSFF, &mut other) }, 0, "second FF upload");
    play(fd, &other, 1);
    pad.wait(Duration::from_millis(100)).unwrap();
    play(fd, &other, 0);
    pad.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(pad.controller().rumble().left, 1.0, "{:?}", pad.controller().rumble_history());
    play(fd, &eff, 0);
    wait_motor(&mut pad, 0.0);
    assert!(pad.controller().rumble().is_off());
    assert_eq!(pad.problems(), [] as [String; 0], "every output report was valid");

    // Unplug: inputs released, virtual pad removed.
    pad.press(Button::A).unwrap();
    assert_eq!(next_events(&mut pad, fd), [(EV_KEY, BTN_A, 1)]);
    pad.unplug().unwrap();
    let evs = read_events(&mut pad, fd, Duration::from_millis(500));
    assert!(evs.contains(&(EV_KEY, BTN_A, 0)), "A released before removal: {evs:?}");
    assert!(
        wait(Duration::from_secs(5), || find_virtual_pad(&hidraw_name).is_none().then_some(())).is_some(),
        "no ghost pad"
    );

    tx.send(Event::Stop(StopKind::ServiceStop)).unwrap();
    handle.join().unwrap();
}
