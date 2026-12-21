//! End-to-end test of the Linux backend through the real kernel HID stack.
//!
//! A software SHIELD controller (VID 0x0955; PID 0x7214 for 2017, then 0x7210 for 2015) is created
//! with `/dev/uhid`. The kernel
//! binds hid-generic and creates a hidraw node exactly as for real hardware; the actual daemon
//! (`Daemon<LinuxPlatform>`) then discovers it, creates the uinput Xbox 360 pad, and we check:
//!
//! * a pressed A + fully pressed RT on the "controller" arrives as BTN_A=1 / ABS_RZ=255,
//! * a game's FF_RUMBLE effect on the virtual pad reaches the "controller" as that
//!   model's rumble output report,
//! * unplugging releases every input and removes the virtual pad (no ghost controller).
//!
//! The virtual device uses BUS_VIRTUAL so the in-kernel hid-nvidia-shield driver (USB/BT only)
//! does not claim it. Requires root, uhid and uinput: CI runs it with sudo. Skips otherwise
//! (fails instead when NVIDIASHIELDCONTROLLERREMAP_REQUIRE_UINPUT is set).

#![cfg(target_os = "linux")]

use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{Daemon, Event, StopKind};
use nvidiashieldcontrollerremap_core::report::build_state_report;
use nvidiashieldcontrollerremap_linux::codes::*;
use nvidiashieldcontrollerremap_linux::ioctl::iow;
use nvidiashieldcontrollerremap_linux::platform::LinuxPlatform;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};

const UHID_DESTROY: u32 = 1;
const UHID_OUTPUT: u32 = 6; // 7 is the legacy OUTPUT_EV
const UHID_CREATE2: u32 = 11;
const UHID_INPUT2: u32 = 12;
const UHID_EVENT_SIZE: usize = 4 + 128 + 64 + 64 + 2 + 2 + 4 + 4 + 4 + 4 + 4096; // packed uhid_event
const BUS_VIRTUAL: u16 = 0x06;
const EVIOCSFF: libc::Ioctl = iow::<libc::ff_effect>(b'E', 0x80);

/// Game pad collection with input report 1 (17 bytes), input report 3 and output report 4.
const DESCRIPTOR: &[u8] = &[
    0x05, 0x01, 0x09, 0x05, 0xA1, 0x01, // Generic Desktop / Game Pad / Application
    0x85, 0x01, 0x06, 0x00, 0xFF, 0x09, 0x01, // Report ID 1, vendor usage
    0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x11, 0x81, 0x02, // 17 bytes input
    0x85, 0x03, 0x09, 0x02, 0x95, 0x20, 0x81, 0x02, // Report ID 3: 32 bytes input
    0x85, 0x04, 0x09, 0x03, 0x95, 0x20, 0x91, 0x02, // Report ID 4: 32 bytes output
    0xC0,
];

/// The structure of the 2015 controller's descriptor: a Logical Minimum between usage page and
/// usage, output report 1 in a nested collection, and a second collection with the touchpad.
const DESCRIPTOR_2015: &[u8] = &[
    0x05, 0x01, 0x15, 0x00, 0x09, 0x05, 0xA1, 0x01, // Generic Desktop / Logical Min / Game Pad
    0x85, 0x01, 0x06, 0x00, 0xFF, 0x09, 0x01, // Report ID 1, vendor usage
    0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x0F, 0x81, 0x02, // 15 bytes input
    0xA1, 0x01, 0x09, 0x02, 0x95, 0x06, 0x91, 0x02, 0xC0, // 6 bytes output
    0xC0, //
    0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, // Generic Desktop / Mouse / Application
    0x85, 0x02, 0x06, 0x00, 0xFF, 0x09, 0x03, 0x95, 0x05, 0x81, 0x02, // Report ID 2, 5 bytes input
    0xC0,
];

/// One simulated controller model and what is expected of it.
struct Sim {
    name: &'static str,
    uniq: &'static str,
    product_id: u32,
    descriptor: &'static [u8],
    /// A pressed and RT fully pressed (raw 65535 – the historical "-1" value).
    report: Vec<u8>,
    /// Rumble output report for (0xFFFF, 0x8000).
    rumble: Vec<u8>,
}

fn uhid_create(f: &mut std::fs::File, sim: &Sim) {
    let mut ev = vec![0u8; UHID_EVENT_SIZE];
    ev[0..4].copy_from_slice(&UHID_CREATE2.to_ne_bytes());
    let name = sim.name.as_bytes();
    ev[4..4 + name.len()].copy_from_slice(name);
    let phys = b"nvidiashieldcontrollerremap-test";
    ev[132..132 + phys.len()].copy_from_slice(phys);
    let uniq = sim.uniq.as_bytes();
    ev[196..196 + uniq.len()].copy_from_slice(uniq);
    let mut o = 260;
    ev[o..o + 2].copy_from_slice(&(sim.descriptor.len() as u16).to_ne_bytes());
    o += 2;
    ev[o..o + 2].copy_from_slice(&BUS_VIRTUAL.to_ne_bytes());
    o += 2;
    ev[o..o + 4].copy_from_slice(&0x0955u32.to_ne_bytes());
    o += 4;
    ev[o..o + 4].copy_from_slice(&sim.product_id.to_ne_bytes());
    o += 4 + 4 + 4; // version, country
    ev[o..o + sim.descriptor.len()].copy_from_slice(sim.descriptor);
    f.write_all(&ev).expect("UHID_CREATE2");
}

fn uhid_input(f: &mut std::fs::File, report: &[u8]) {
    let mut ev = vec![0u8; UHID_EVENT_SIZE];
    ev[0..4].copy_from_slice(&UHID_INPUT2.to_ne_bytes());
    ev[4..6].copy_from_slice(&(report.len() as u16).to_ne_bytes());
    ev[6..6 + report.len()].copy_from_slice(report);
    f.write_all(&ev).expect("UHID_INPUT2");
}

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

fn read_events(fd: i32, timeout: Duration) -> Vec<libc::input_event> {
    let sz = std::mem::size_of::<libc::input_event>();
    let mut out = Vec::new();
    let mut buf = vec![0u8; sz * 64];
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            for c in buf[..n as usize].chunks_exact(sz) {
                out.push(unsafe { std::ptr::read_unaligned(c.as_ptr().cast()) });
            }
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    out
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
fn software_shield_2017_end_to_end() {
    end_to_end(Sim {
        name: "NVIDIA Controller v01.04 (uhid test)",
        uniq: "00:11:22:33:44:55",
        product_id: 0x7214,
        descriptor: DESCRIPTOR,
        report: build_state_report(128, 0x01, 0, 0, 65535, 32768, 32768, 32768, 32768, 0).to_vec(),
        rumble: vec![0x04, 0x39, 0x00, 0x01, 32, 16],
    });
}

#[test]
fn software_shield_2015_end_to_end() {
    end_to_end(Sim {
        name: "NVIDIA Controller v01.03 (uhid test)",
        uniq: "00:11:22:33:44:66",
        product_id: 0x7210,
        descriptor: DESCRIPTOR_2015,
        report: vec![1, 0x01, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0, 0xFF, 0xFF],
        rumble: vec![0x01, 0xFF, 0xFF, 0x00, 0x80, 0, 0],
    });
}

/// Each daemon claims every SHIELD controller it finds, so the tests must not overlap.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn end_to_end(sim: Sim) {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let need = std::env::var_os("NVIDIASHIELDCONTROLLERREMAP_REQUIRE_UINPUT").is_some();
    let uhid = std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open("/dev/uhid");
    let (mut uhid, ok_uinput) = match (uhid, nvidiashieldcontrollerremap_linux::uinput::check_available()) {
        (Ok(f), Ok(())) => (f, true),
        (u, i) => {
            let msg = format!("uhid: {:?}, uinput: {:?}", u.err().map(|e| e.to_string()), i.err());
            if need {
                panic!("required kernel interfaces unavailable: {msg}");
            }
            eprintln!("SKIPPED: {msg}");
            return;
        }
    };
    assert!(ok_uinput);
    uhid_create(&mut uhid, &sim);

    // Wait for the kernel to create the hidraw node of our "controller".
    let platform = LinuxPlatform::default();
    let cfg = {
        let mut c = Config::default();
        c.rumble.enabled = true;
        c
    };
    let info = wait(Duration::from_secs(5), || {
        use nvidiashieldcontrollerremap_core::engine::Platform;
        platform.enumerate(&cfg).into_iter().find(|d| d.serial.as_deref() == Some(sim.uniq))
    })
    .expect("hidraw node for the uhid SHIELD controller");
    let hidraw_name = info.path.rsplit('/').next().unwrap().to_string();

    // Run the real daemon.
    let daemon = Daemon::new(Arc::new(LinuxPlatform::default()), cfg);
    let (tx, rx) = channel();
    let handle = std::thread::spawn(move || daemon.run(rx));

    let pad = wait(Duration::from_secs(10), || find_virtual_pad(&hidraw_name)).expect("virtual Xbox 360 pad created");
    let f = std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(&pad).unwrap();
    let fd = f.as_raw_fd();
    let _ = read_events(fd, Duration::from_millis(200)); // drain initial state

    uhid_input(&mut uhid, &sim.report);
    let evs = read_events(fd, Duration::from_millis(500));
    let has = |t: u16, c: u16, v: i32| evs.iter().any(|e| e.type_ == t && e.code == c && e.value == v);
    assert!(
        has(EV_KEY, BTN_A, 1),
        "A pressed on the virtual pad: {:?}",
        evs.iter().map(|e| (e.type_, e.code, e.value)).collect::<Vec<_>>()
    );
    assert!(has(EV_ABS, ABS_RZ, 255), "RT fully pressed");

    // Rumble from a "game" → rumble output report on the controller.
    let mut eff: libc::ff_effect = unsafe { std::mem::zeroed() };
    eff.type_ = FF_RUMBLE;
    eff.id = -1;
    let r = libc::ff_rumble_effect { strong_magnitude: 0xFFFF, weak_magnitude: 0x8000 };
    unsafe { std::ptr::write_unaligned(eff.u.as_mut_ptr().cast(), r) };
    assert_eq!(unsafe { libc::ioctl(fd, EVIOCSFF, &mut eff) }, 0, "FF upload");
    let mut play: libc::input_event = unsafe { std::mem::zeroed() };
    play.type_ = EV_FF;
    play.code = eff.id as u16;
    play.value = 1;
    unsafe { libc::write(fd, (&play as *const libc::input_event).cast(), std::mem::size_of_val(&play)) };
    let haptics = wait(Duration::from_secs(3), || {
        let mut ev = vec![0u8; UHID_EVENT_SIZE];
        while let Ok(n) = uhid.read(&mut ev) {
            if n >= 4 && u32::from_ne_bytes(ev[0..4].try_into().unwrap()) == UHID_OUTPUT {
                let data = &ev[4..4 + sim.rumble.len()];
                if data[0] == sim.rumble[0] {
                    return Some(data.to_vec());
                }
            }
        }
        None
    })
    .expect("rumble output report reached the controller");
    assert_eq!(haptics, sim.rumble);

    // Unplug: inputs released, virtual pad removed.
    let mut destroy = vec![0u8; UHID_EVENT_SIZE];
    destroy[0..4].copy_from_slice(&UHID_DESTROY.to_ne_bytes());
    uhid.write_all(&destroy).unwrap();
    let evs = read_events(fd, Duration::from_millis(500));
    assert!(evs.iter().any(|e| e.type_ == EV_KEY && e.code == BTN_A && e.value == 0), "A released before removal");
    assert!(
        wait(Duration::from_secs(5), || find_virtual_pad(&hidraw_name).is_none().then_some(())).is_some(),
        "no ghost pad"
    );

    tx.send(Event::Stop(StopKind::ServiceStop)).unwrap();
    handle.join().unwrap();
}
