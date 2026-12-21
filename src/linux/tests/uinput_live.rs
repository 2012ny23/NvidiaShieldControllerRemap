//! Real-kernel test of the virtual pad: create it through /dev/uinput, read the events back
//! from the evdev node the kernel creates, and exercise force feedback the way a game does.
//!
//! Requires write access to /dev/uinput (CI runs it with `sudo`). Skips itself otherwise and
//! says so on stderr; it is never reported as a pass without running.

#![cfg(target_os = "linux")]

use nvidiashieldcontrollerremap_core::engine::VirtualPad;
use nvidiashieldcontrollerremap_core::xbox::buttons;
use nvidiashieldcontrollerremap_core::XboxState;
use nvidiashieldcontrollerremap_linux::codes::*;
use nvidiashieldcontrollerremap_linux::ioctl::{ioc, iow, IOC_READ};
use nvidiashieldcontrollerremap_linux::uinput::{check_available, UinputPad};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

const EVIOCGID: libc::Ioctl = ioc(IOC_READ, b'E', 0x02, std::mem::size_of::<libc::input_id>());
const EVIOCSFF: libc::Ioctl = iow::<libc::ff_effect>(b'E', 0x80);

fn find_event_node(phys: &str) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir("/sys/class/input").ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("event") {
            continue;
        }
        let p = std::fs::read_to_string(e.path().join("device/phys")).unwrap_or_default();
        if p.trim() == phys {
            return Some(std::path::PathBuf::from("/dev/input").join(n));
        }
    }
    None
}

fn read_events(fd: i32, timeout: Duration) -> Vec<libc::input_event> {
    let mut out = Vec::new();
    let end = Instant::now() + timeout;
    let sz = std::mem::size_of::<libc::input_event>();
    let mut buf = vec![0u8; sz * 64];
    while Instant::now() < end {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            for c in buf[..n as usize].chunks_exact(sz) {
                out.push(unsafe { std::ptr::read_unaligned(c.as_ptr().cast()) });
            }
        } else {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    out
}

#[test]
fn uinput_virtual_pad_roundtrip() {
    if let Err(e) = check_available() {
        // CI sets NVIDIASHIELDCONTROLLERREMAP_REQUIRE_UINPUT=1 so a missing uinput fails instead of skipping.
        if std::env::var_os("NVIDIASHIELDCONTROLLERREMAP_REQUIRE_UINPUT").is_some() {
            panic!("uinput required but unavailable: {e}");
        }
        eprintln!("SKIPPED: {e}");
        return;
    }
    let phys = format!("nvidiashieldcontrollerremap-test/{}", std::process::id());
    let mut pad =
        UinputPad::create("NvidiaShieldControllerRemap Virtual X-Box 360 Pad", &phys).expect("create uinput pad");

    let mut node = None;
    let end = Instant::now() + Duration::from_secs(3);
    while node.is_none() && Instant::now() < end {
        node = find_event_node(&phys);
        std::thread::sleep(Duration::from_millis(50));
    }
    let node = node.expect("kernel created an event node for the virtual pad");
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&node)
        .expect("open event node");
    let fd = f.as_raw_fd();

    let mut id: libc::input_id = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { libc::ioctl(fd, EVIOCGID, &mut id) }, 0);
    assert_eq!((id.bustype, id.vendor, id.product), (BUS_USB, 0x045e, 0x028e));

    let state = XboxState {
        buttons: buttons::A | buttons::DPAD_UP,
        left_trigger: 255,
        lx: 1000,
        ly: 32767,
        ..Default::default()
    };
    pad.update(&state).unwrap();
    let evs = read_events(fd, Duration::from_millis(300));
    let has = |t: u16, c: u16, v: i32| evs.iter().any(|e| e.type_ == t && e.code == c && e.value == v);
    assert!(has(EV_KEY, BTN_A, 1), "A pressed");
    assert!(has(EV_ABS, ABS_X, 1000));
    assert!(has(EV_ABS, ABS_Y, -32768), "up is negative on evdev (xpad convention)");
    assert!(has(EV_ABS, ABS_Z, 255));
    assert!(has(EV_ABS, ABS_HAT0Y, -1), "d-pad up");

    // Force feedback exactly like SDL/games: upload an FF_RUMBLE effect, then play it.
    let mut eff: libc::ff_effect = unsafe { std::mem::zeroed() };
    eff.type_ = FF_RUMBLE;
    eff.id = -1;
    eff.replay.length = 500;
    let rumble = libc::ff_rumble_effect { strong_magnitude: 0xC000, weak_magnitude: 0x4000 };
    unsafe { std::ptr::write_unaligned(eff.u.as_mut_ptr().cast(), rumble) };
    let r = unsafe { libc::ioctl(fd, EVIOCSFF, &mut eff) };
    assert_eq!(r, 0, "upload accepted: {}", std::io::Error::last_os_error());
    let mut play: libc::input_event = unsafe { std::mem::zeroed() };
    play.type_ = EV_FF;
    play.code = eff.id as u16;
    play.value = 1;
    let n = unsafe { libc::write(fd, (&play as *const libc::input_event).cast(), std::mem::size_of_val(&play)) };
    assert!(n > 0);
    let mut got = None;
    let end = Instant::now() + Duration::from_secs(2);
    while got.is_none() && Instant::now() < end {
        got = pad.poll_rumble();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(got, Some((0xC000, 0x4000)));
    // Effect length 500 ms: auto-stop.
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(pad.poll_rumble(), Some((0, 0)));

    drop(pad);
    std::thread::sleep(Duration::from_millis(200));
    assert!(find_event_node(&phys).is_none(), "virtual pad removed when dropped");
}
