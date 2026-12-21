//! Virtual Xbox 360-compatible pad via `/dev/uinput`, with force-feedback (rumble).
//!
//! The kernel destroys a uinput device when its file descriptor is closed, so a virtual pad
//! can never outlive the process – no ghost controller even after a crash.

use crate::codes::*;
use crate::ioctl::*;
use nvidiashieldcontrollerremap_core::engine::VirtualPad;
use nvidiashieldcontrollerremap_core::XboxState;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const UINPUT_PATH: &str = "/dev/uinput";
const FF_EFFECTS_MAX: u32 = 16;

fn ioctl_int(fd: libc::c_int, req: libc::Ioctl, val: libc::c_int) -> std::io::Result<()> {
    if unsafe { libc::ioctl(fd, req, val) } < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn event(type_: u16, code: u16, value: i32) -> libc::input_event {
    // SAFETY: input_event is plain old data; zero time lets the kernel stamp it.
    let mut ev: libc::input_event = unsafe { std::mem::zeroed() };
    ev.type_ = type_;
    ev.code = code;
    ev.value = value;
    ev
}

/// Checks that a virtual pad can be created (used by the preflight).
pub fn check_available() -> Result<(), String> {
    match OpenOptions::new().read(true).write(true).custom_flags(libc::O_CLOEXEC).open(UINPUT_PATH) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(format!("{UINPUT_PATH} does not exist (is the uinput kernel module loaded?)"))
        }
        Err(e) => Err(format!("cannot open {UINPUT_PATH}: {e}")),
    }
}

#[derive(Default)]
struct FfShared {
    /// Latest rumble (strong, weak) and whether it changed since last poll.
    current: (u16, u16),
    changed: bool,
    stop_at: Option<Instant>,
}

pub struct UinputPad {
    file: Arc<File>,
    name: String,
    last: Option<XboxState>,
    ff: Arc<Mutex<FfShared>>,
    ff_stop: Arc<AtomicBool>,
    ff_thread: Option<JoinHandle<()>>,
}

impl UinputPad {
    pub fn create(name: &str, phys: &str) -> Result<UinputPad, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(Path::new(UINPUT_PATH))
            .map_err(|e| format!("open {UINPUT_PATH}: {e}"))?;
        let fd = file.as_raw_fd();
        let err = |what: &str, e: std::io::Error| format!("{what}: {e}");

        ioctl_int(fd, UI_SET_EVBIT, EV_KEY as i32).map_err(|e| err("UI_SET_EVBIT EV_KEY", e))?;
        ioctl_int(fd, UI_SET_EVBIT, EV_ABS as i32).map_err(|e| err("UI_SET_EVBIT EV_ABS", e))?;
        ioctl_int(fd, UI_SET_EVBIT, EV_FF as i32).map_err(|e| err("UI_SET_EVBIT EV_FF", e))?;
        ioctl_int(fd, UI_SET_FFBIT, FF_RUMBLE as i32).map_err(|e| err("UI_SET_FFBIT", e))?;
        for (_, code) in BUTTON_MAP {
            ioctl_int(fd, UI_SET_KEYBIT, code as i32).map_err(|e| err("UI_SET_KEYBIT", e))?;
        }
        for (code, min, max, fuzz, flat) in AXES {
            ioctl_int(fd, UI_SET_ABSBIT, code as i32).map_err(|e| err("UI_SET_ABSBIT", e))?;
            let setup = libc::uinput_abs_setup {
                code,
                absinfo: libc::input_absinfo { value: 0, minimum: min, maximum: max, fuzz, flat, resolution: 0 },
            };
            if unsafe { libc::ioctl(fd, UI_ABS_SETUP, &setup) } < 0 {
                return Err(err("UI_ABS_SETUP", std::io::Error::last_os_error()));
            }
        }

        let mut setup: libc::uinput_setup = unsafe { std::mem::zeroed() };
        setup.id = libc::input_id {
            bustype: BUS_USB,
            vendor: VIRTUAL_VENDOR,
            product: VIRTUAL_PRODUCT,
            version: VIRTUAL_VERSION,
        };
        for (i, b) in name.bytes().take(libc::UINPUT_MAX_NAME_SIZE - 1).enumerate() {
            setup.name[i] = b as libc::c_char;
        }
        setup.ff_effects_max = FF_EFFECTS_MAX;
        if unsafe { libc::ioctl(fd, UI_DEV_SETUP, &setup) } < 0 {
            return Err(err("UI_DEV_SETUP", std::io::Error::last_os_error()));
        }
        if let Ok(c) = std::ffi::CString::new(phys) {
            // Best effort: identifies the source controller in `evtest` / logs.
            unsafe {
                libc::ioctl(fd, UI_SET_PHYS, c.as_ptr());
            }
        }
        if unsafe { libc::ioctl(fd, UI_DEV_CREATE) } < 0 {
            return Err(err("UI_DEV_CREATE", std::io::Error::last_os_error()));
        }

        let file = Arc::new(file);
        let ff = Arc::new(Mutex::new(FfShared::default()));
        let ff_stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (file, ff, stop) = (file.clone(), ff.clone(), ff_stop.clone());
            std::thread::Builder::new()
                .name("uinput-ff".into())
                .spawn(move || ff_loop(&file, &ff, &stop))
                .map_err(|e| format!("spawn ff thread: {e}"))?
        };
        Ok(UinputPad { file, name: name.to_string(), last: None, ff, ff_stop, ff_thread: Some(thread) })
    }

    fn write_events(&self, events: &[libc::input_event]) -> Result<(), String> {
        let bytes = unsafe { std::slice::from_raw_parts(events.as_ptr().cast::<u8>(), std::mem::size_of_val(events)) };
        let n = unsafe { libc::write(self.file.as_raw_fd(), bytes.as_ptr().cast(), bytes.len()) };
        if n < 0 {
            return Err(format!("uinput write: {}", std::io::Error::last_os_error()));
        }
        Ok(())
    }
}

impl VirtualPad for UinputPad {
    fn update(&mut self, s: &XboxState) -> Result<(), String> {
        let mut evs = Vec::with_capacity(24);
        let prev = self.last;
        for (mask, code) in BUTTON_MAP {
            let now = s.buttons & mask != 0;
            if prev.is_none_or(|p| (p.buttons & mask != 0) != now) {
                evs.push(event(EV_KEY, code, now as i32));
            }
        }
        let vals = abs_values(s);
        let prev_vals = prev.map(|p| abs_values(&p));
        for (i, (code, ..)) in AXES.iter().enumerate() {
            if prev_vals.is_none_or(|p| p[i] != vals[i]) {
                evs.push(event(EV_ABS, *code, vals[i]));
            }
        }
        if evs.is_empty() {
            return Ok(());
        }
        evs.push(event(EV_SYN, SYN_REPORT, 0));
        self.write_events(&evs)?;
        self.last = Some(*s);
        Ok(())
    }

    fn poll_rumble(&mut self) -> Option<(u16, u16)> {
        let mut ff = self.ff.lock().unwrap_or_else(|e| e.into_inner());
        if ff.stop_at.is_some_and(|t| Instant::now() >= t) {
            ff.stop_at = None;
            if ff.current != (0, 0) {
                ff.current = (0, 0);
                ff.changed = true;
            }
        }
        if ff.changed {
            ff.changed = false;
            Some(ff.current)
        } else {
            None
        }
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Drop for UinputPad {
    fn drop(&mut self) {
        self.ff_stop.store(true, Ordering::Release);
        if let Some(t) = self.ff_thread.take() {
            let _ = t.join();
        }
        unsafe {
            libc::ioctl(self.file.as_raw_fd(), UI_DEV_DESTROY);
        }
    }
}

/// Services force-feedback uploads/erases and play events. The kernel blocks the game's
/// `EVIOCSFF` call until we answer an upload, so this runs on its own thread.
fn ff_loop(file: &File, shared: &Mutex<FfShared>, stop: &AtomicBool) {
    let fd = file.as_raw_fd();
    let mut effects: HashMap<i16, (u16, u16, u16)> = HashMap::new(); // id -> (strong, weak, length ms)
    let ev_size = std::mem::size_of::<libc::input_event>();
    let mut buf = vec![0u8; ev_size * 16];
    while !stop.load(Ordering::Acquire) {
        let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        let r = unsafe { libc::poll(&mut pfd, 1, 100) };
        if r <= 0 {
            continue;
        }
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            continue;
        }
        for chunk in buf[..n as usize].chunks_exact(ev_size) {
            // SAFETY: chunk is exactly one input_event as written by the kernel.
            let ev: libc::input_event = unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast()) };
            match (ev.type_, ev.code) {
                (EV_UINPUT, UI_FF_UPLOAD) => {
                    let mut up: libc::uinput_ff_upload = unsafe { std::mem::zeroed() };
                    up.request_id = ev.value as u32;
                    if unsafe { libc::ioctl(fd, UI_BEGIN_FF_UPLOAD, &mut up) } < 0 {
                        continue;
                    }
                    if up.effect.type_ == FF_RUMBLE {
                        // SAFETY: for FF_RUMBLE the union holds ff_rumble_effect.
                        let rumble: libc::ff_rumble_effect =
                            unsafe { std::ptr::read_unaligned(up.effect.u.as_ptr().cast()) };
                        effects.insert(
                            up.effect.id,
                            (rumble.strong_magnitude, rumble.weak_magnitude, up.effect.replay.length),
                        );
                        up.retval = 0;
                    } else {
                        up.retval = -libc::EINVAL;
                    }
                    unsafe {
                        libc::ioctl(fd, UI_END_FF_UPLOAD, &up);
                    }
                }
                (EV_UINPUT, UI_FF_ERASE) => {
                    let mut er: libc::uinput_ff_erase = unsafe { std::mem::zeroed() };
                    er.request_id = ev.value as u32;
                    if unsafe { libc::ioctl(fd, UI_BEGIN_FF_ERASE, &mut er) } < 0 {
                        continue;
                    }
                    effects.remove(&(er.effect_id as i16));
                    er.retval = 0;
                    unsafe {
                        libc::ioctl(fd, UI_END_FF_ERASE, &er);
                    }
                }
                (EV_FF, FF_GAIN) => {}
                (EV_FF, id) => {
                    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                    if ev.value > 0 {
                        if let Some((strong, weak, len)) = effects.get(&(id as i16)) {
                            s.current = (*strong, *weak);
                            s.changed = true;
                            s.stop_at = (*len > 0).then(|| Instant::now() + Duration::from_millis(*len as u64));
                        }
                    } else {
                        s.current = (0, 0);
                        s.changed = true;
                        s.stop_at = None;
                    }
                }
                _ => {}
            }
        }
    }
}
