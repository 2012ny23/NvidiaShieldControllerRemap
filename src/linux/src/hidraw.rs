//! Physical controller access via hidraw, plus evdev grabbing and ACL hygiene.

use crate::ioctl::EVIOCGRAB;
use nvidiashieldcontrollerremap_core::engine::{DeviceError, ExitReason, PhysicalDevice, ReadOutcome};
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct HidrawDevice {
    file: File,
    writable: bool,
    name: String,
    /// Physical evdev nodes (event*, js*) of the same HID device.
    input_nodes: Vec<PathBuf>,
    /// Open, grabbed evdev nodes.
    grabbed: Vec<File>,
    /// Strip foreign ACL entries from these nodes while hidden.
    acl_watch: Option<AclWatch>,
}

fn map_io(e: std::io::Error, what: &str) -> DeviceError {
    match e.raw_os_error() {
        Some(libc::ENODEV) | Some(libc::ENXIO) | Some(libc::ENOENT) | Some(libc::EIO) | Some(libc::ESHUTDOWN) => {
            DeviceError::Disconnected(format!("{what}: {e}"))
        }
        Some(libc::EACCES) | Some(libc::EPERM) | Some(libc::EBUSY) => DeviceError::Busy(format!("{what}: {e}")),
        _ => DeviceError::Io(format!("{what}: {e}")),
    }
}

impl HidrawDevice {
    pub fn open(path: &Path, name: &str, input_nodes: Vec<PathBuf>) -> Result<HidrawDevice, DeviceError> {
        let rw = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(path);
        let (file, writable) = match rw {
            Ok(f) => (f, true),
            Err(_) => {
                let f = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                    .open(path)
                    .map_err(|e| map_io(e, &path.display().to_string()))?;
                (f, false)
            }
        };
        Ok(HidrawDevice { file, writable, name: name.to_string(), input_nodes, grabbed: Vec::new(), acl_watch: None })
    }

    fn release_grabs(&mut self) {
        for f in self.grabbed.drain(..) {
            unsafe {
                libc::ioctl(f.as_raw_fd(), EVIOCGRAB, 0 as libc::c_int);
            }
        }
    }
}

impl PhysicalDevice for HidrawDevice {
    fn read_report(&mut self, buf: &mut [u8], timeout: Duration) -> Result<ReadOutcome, DeviceError> {
        let mut pfds = [
            libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: self.acl_watch.as_ref().map_or(-1, |w| w.fd), events: libc::POLLIN, revents: 0 },
        ];
        let ms = timeout.as_millis().min(i32::MAX as u128) as libc::c_int;
        let r = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, ms) };
        if r < 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::EINTR) {
                return Ok(ReadOutcome::Timeout);
            }
            return Err(map_io(e, "poll"));
        }
        if pfds[1].revents & libc::POLLIN != 0 {
            if let Some(w) = self.acl_watch.as_mut() {
                w.service();
            }
        }
        let rev = pfds[0].revents;
        if rev == 0 {
            return Ok(ReadOutcome::Timeout);
        }
        if rev & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 && rev & libc::POLLIN == 0 {
            return Err(DeviceError::Disconnected(format!("{}: hang-up", self.name)));
        }
        match self.file.read(buf) {
            Ok(0) => Err(DeviceError::Disconnected(format!("{}: end of file", self.name))),
            Ok(n) => Ok(ReadOutcome::Report(n)),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(ReadOutcome::Timeout),
            Err(e) => Err(map_io(e, "read")),
        }
    }

    fn write_output(&mut self, report: &[u8]) -> Result<(), DeviceError> {
        match self.file.write(report) {
            Ok(n) if n == report.len() => Ok(()),
            Ok(n) => Err(DeviceError::Io(format!("short write {n}/{}", report.len()))),
            Err(e) => Err(map_io(e, "write")),
        }
    }

    fn can_write_output(&self) -> bool {
        self.writable
    }

    fn suppress(&mut self) -> Result<bool, DeviceError> {
        // Node permissions are handled by udev + the root helper (see access.rs). Here we add
        // EVIOCGRAB so no other reader – including privileged ones such as a compositor that
        // received the fd through logind – gets events, and we keep foreign ACLs stripped.
        let hidden_by_udev = Path::new(crate::FLAG_HIDE).exists();
        let mut grabbed_any = false;
        for node in &self.input_nodes {
            let name = node.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if !name.starts_with("event") {
                continue; // joydev nodes cannot be grabbed; they are permission-hidden
            }
            match OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(node) {
                Ok(f) => {
                    let r = unsafe { libc::ioctl(f.as_raw_fd(), EVIOCGRAB, 1 as libc::c_int) };
                    if r == 0 {
                        grabbed_any = true;
                        self.grabbed.push(f);
                    } else {
                        log::warn!(
                            "[{}] EVIOCGRAB {} failed: {}",
                            self.name,
                            node.display(),
                            std::io::Error::last_os_error()
                        );
                    }
                }
                Err(e) => log::warn!("[{}] cannot open {} for grabbing: {e}", self.name, node.display()),
            }
        }
        if hidden_by_udev {
            let mut nodes = self.input_nodes.clone();
            if let Ok(p) = std::fs::read_link(format!("/proc/self/fd/{}", self.file.as_raw_fd())) {
                nodes.push(p);
            }
            self.acl_watch = AclWatch::new(nodes);
        }
        Ok(hidden_by_udev || grabbed_any)
    }

    fn release(&mut self, _reason: &ExitReason) {
        // Grabs are per-process and released here (and by the kernel on exit). Node
        // permissions are restored by `linux-restore` when the service stops.
        self.release_grabs();
        self.acl_watch = None;
    }
}

impl Drop for HidrawDevice {
    fn drop(&mut self) {
        self.release_grabs();
    }
}

/// Watches device nodes for attribute changes and removes extended ACL entries that would give
/// other users access (logind re-applies "uaccess" ACLs on session changes on some systems).
/// Requires the service user to own the nodes, which the udev rule arranges while hiding.
pub struct AclWatch {
    fd: libc::c_int,
    paths: Vec<CString>,
}

impl AclWatch {
    pub fn new(paths: Vec<PathBuf>) -> Option<AclWatch> {
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let mut c_paths = Vec::new();
        for p in paths {
            let Ok(c) = CString::new(p.as_os_str().as_encoded_bytes()) else { continue };
            unsafe {
                libc::inotify_add_watch(fd, c.as_ptr(), libc::IN_ATTRIB);
            }
            c_paths.push(c);
        }
        let w = AclWatch { fd, paths: c_paths };
        w.strip_all();
        Some(w)
    }

    fn strip_all(&self) {
        let name = c"system.posix_acl_access";
        for p in &self.paths {
            // Ignore errors: ENODATA = no ACL, EPERM = not owner (hiding disabled).
            unsafe {
                libc::removexattr(p.as_ptr(), name.as_ptr());
            }
        }
    }

    /// Drains pending inotify events and re-strips ACLs if anything changed.
    pub fn service(&mut self) {
        let mut buf = [0u8; 1024];
        let mut changed = false;
        loop {
            let n = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            changed = true;
        }
        if changed {
            self.strip_all();
        }
    }
}

impl Drop for AclWatch {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.fd);
        }
    }
}
