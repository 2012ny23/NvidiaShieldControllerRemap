//! Kernel hot-plug notifications over `NETLINK_KOBJECT_UEVENT` (no libudev dependency).
//!
//! Kernel uevents arrive *before* udev has applied permissions; the engine's open/retry
//! back-off handles that window.

use nvidiashieldcontrollerremap_core::engine::Event;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Uevent {
    pub action: String,
    pub devpath: String,
    pub subsystem: String,
    pub driver: Option<String>,
    pub hid_id: Option<String>,
}

/// Parses `ACTION@DEVPATH\0KEY=VALUE\0...`. Returns `None` for libudev-format messages.
pub fn parse(msg: &[u8]) -> Option<Uevent> {
    let mut parts = msg.split(|b| *b == 0).filter(|p| !p.is_empty());
    let header = std::str::from_utf8(parts.next()?).ok()?;
    let (action, devpath) = header.split_once('@')?;
    let mut ev = Uevent { action: action.to_string(), devpath: devpath.to_string(), ..Default::default() };
    for p in parts {
        let Ok(s) = std::str::from_utf8(p) else { continue };
        if let Some((k, v)) = s.split_once('=') {
            match k {
                "SUBSYSTEM" => ev.subsystem = v.to_string(),
                "DRIVER" => ev.driver = Some(v.to_string()),
                "HID_ID" => ev.hid_id = Some(v.to_string()),
                _ => {}
            }
        }
    }
    Some(ev)
}

/// Whether an event may change the set of controllers.
pub fn is_relevant(ev: &Uevent) -> bool {
    matches!(ev.subsystem.as_str(), "hidraw" | "hid" | "input" | "misc")
        && matches!(ev.action.as_str(), "add" | "remove" | "bind" | "unbind" | "change")
}

/// Spawns the listener thread. Returns `Err` if the socket cannot be created; the daemon then
/// relies on its periodic rescan.
pub fn spawn(events: Sender<Event>, stop: Arc<AtomicBool>) -> std::io::Result<std::thread::JoinHandle<()>> {
    let fd =
        unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, libc::NETLINK_KOBJECT_UEVENT) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
    addr.nl_groups = 1; // kernel uevents
    let r = unsafe {
        libc::bind(fd, (&addr as *const libc::sockaddr_nl).cast(), std::mem::size_of::<libc::sockaddr_nl>() as u32)
    };
    if r < 0 {
        let e = std::io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(e);
    }
    std::thread::Builder::new().name("uevent".into()).spawn(move || {
        let mut buf = vec![0u8; 8192];
        while !stop.load(Ordering::Acquire) {
            let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            if unsafe { libc::poll(&mut pfd, 1, 500) } <= 0 {
                continue;
            }
            let n = unsafe { libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT) };
            if n <= 0 {
                continue;
            }
            if let Some(ev) = parse(&buf[..n as usize]) {
                if is_relevant(&ev) {
                    if ev.driver.as_deref() == Some("nvidia-shield") && ev.action == "bind" {
                        log::warn!(
                            "the in-kernel hid-nvidia-shield driver claimed a SHIELD controller; it provides no \
                             hidraw node. Restart the service (it unloads the module) or reinstall the package."
                        );
                    }
                    log::debug!("uevent {} {} ({})", ev.action, ev.devpath, ev.subsystem);
                    if events.send(Event::Rescan).is_err() {
                        break;
                    }
                }
            }
        }
        unsafe { libc::close(fd) };
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kernel_messages() {
        let msg = b"add@/devices/virtual/misc/uhid/0005:0955:7214.0008/hidraw/hidraw3\0ACTION=add\0DEVPATH=/devices/virtual/misc/uhid/0005:0955:7214.0008/hidraw/hidraw3\0SUBSYSTEM=hidraw\0MAJOR=239\0MINOR=3\0DEVNAME=hidraw3\0SEQNUM=4242\0";
        let ev = parse(msg).unwrap();
        assert_eq!(ev.action, "add");
        assert_eq!(ev.subsystem, "hidraw");
        assert!(is_relevant(&ev));
        let bind = parse(b"bind@/devices/x/0003:0955:7214.0009\0SUBSYSTEM=hid\0DRIVER=nvidia-shield\0HID_ID=0003:00000955:00007214\0").unwrap();
        assert_eq!(bind.driver.as_deref(), Some("nvidia-shield"));
        assert!(is_relevant(&bind));
        let net = parse(b"add@/devices/virtual/net/veth0\0SUBSYSTEM=net\0").unwrap();
        assert!(!is_relevant(&net));
        assert!(parse(b"libudev\0\xfe\xed\xca\xfe").is_none());
        assert!(parse(b"").is_none());
    }
}
