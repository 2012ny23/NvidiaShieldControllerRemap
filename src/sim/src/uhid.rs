//! Connects a simulated controller to the Linux kernel through `/dev/uhid`, so that every program
//! on the computer sees it as a real HID device. Needs root (or write access to `/dev/uhid`).

use crate::controller::Controller;
use crate::device::Link;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

// Event numbers and offsets of the packed `struct uhid_event` (linux/uhid.h).
const UHID_DESTROY: u32 = 1;
const UHID_OUTPUT: u32 = 6;
const UHID_GET_REPORT: u32 = 9;
const UHID_GET_REPORT_REPLY: u32 = 10;
const UHID_CREATE2: u32 = 11;
const UHID_INPUT2: u32 = 12;
const UHID_SET_REPORT: u32 = 13;
const UHID_SET_REPORT_REPLY: u32 = 14;
const DATA_MAX: usize = 4096;
const EVENT_SIZE: usize = 4 + 128 + 64 + 64 + 2 + 2 + 4 * 4 + DATA_MAX;
/// Keeps the kernel's own hid-nvidia-shield driver away: it only takes USB and Bluetooth devices.
const BUS_VIRTUAL: u16 = 0x06;

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

pub struct UhidLink {
    file: Option<File>,
    serial: String,
}

impl Default for UhidLink {
    fn default() -> Self {
        Self::new()
    }
}

impl UhidLink {
    pub fn new() -> UhidLink {
        let [_, _, p1, p0] = std::process::id().to_be_bytes();
        let n = NEXT_ID.fetch_add(1, Ordering::Relaxed) as u8;
        UhidLink { file: None, serial: format!("02:53:49:{p1:02x}:{p0:02x}:{n:02x}") }
    }

    /// The serial number under which the system lists the controller (`HID_UNIQ`).
    pub fn serial(&self) -> &str {
        &self.serial
    }

    /// The controller's `/dev/hidrawN`.
    pub fn hidraw(&self) -> Option<PathBuf> {
        let wanted = format!("HID_UNIQ={}", self.serial);
        std::fs::read_dir("/sys/class/hidraw").ok()?.flatten().find_map(|e| {
            let text = std::fs::read_to_string(e.path().join("device/uevent")).ok()?;
            text.lines().any(|l| l == wanted).then(|| PathBuf::from("/dev").join(e.file_name()))
        })
    }

    fn write(&mut self, kind: u32, body: &[u8]) -> io::Result<()> {
        let file = self.file.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let mut event = vec![0u8; EVENT_SIZE];
        event[..4].copy_from_slice(&kind.to_ne_bytes());
        event[4..4 + body.len()].copy_from_slice(body);
        file.write_all(&event)
    }
}

fn text<const N: usize>(s: &str) -> [u8; N] {
    let mut out = [0u8; N];
    // Leaves at least one zero at the end.
    let n = s.len().min(N - 1);
    out[..n].copy_from_slice(&s.as_bytes()[..n]);
    out
}

impl Link for UhidLink {
    fn plug(&mut self, controller: &Controller) -> io::Result<()> {
        let file = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open("/dev/uhid");
        self.file =
            Some(file.map_err(|e| {
                io::Error::new(e.kind(), format!("/dev/uhid: {e} (run as root, after 'modprobe uhid')"))
            })?);
        let descriptor = controller.descriptor();
        let mut body = Vec::with_capacity(EVENT_SIZE);
        body.extend_from_slice(&text::<128>(controller.name()));
        body.extend_from_slice(&text::<64>("shield-sim"));
        body.extend_from_slice(&text::<64>(&self.serial));
        body.extend_from_slice(&(descriptor.len() as u16).to_ne_bytes());
        body.extend_from_slice(&BUS_VIRTUAL.to_ne_bytes());
        body.extend_from_slice(&(controller.vendor_id() as u32).to_ne_bytes());
        body.extend_from_slice(&(controller.product_id() as u32).to_ne_bytes());
        body.extend_from_slice(&[0; 8]); // version, country
        body.extend_from_slice(&descriptor);
        self.write(UHID_CREATE2, &body)?;
        let end = Instant::now() + Duration::from_secs(5);
        while self.hidraw().is_none() {
            if Instant::now() >= end {
                self.file = None;
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the kernel created no hidraw device"));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    fn unplug(&mut self) -> io::Result<()> {
        let result = self.write(UHID_DESTROY, &[]);
        self.file = None;
        result
    }

    fn send(&mut self, report: &[u8]) -> io::Result<()> {
        let report = &report[..report.len().min(DATA_MAX)];
        let mut body = (report.len() as u16).to_ne_bytes().to_vec();
        body.extend_from_slice(report);
        self.write(UHID_INPUT2, &body)
    }

    fn receive(&mut self) -> io::Result<Vec<Vec<u8>>> {
        let mut out = Vec::new();
        let mut event = vec![0u8; EVENT_SIZE];
        loop {
            let file = self.file.as_mut().ok_or(io::ErrorKind::NotConnected)?;
            match file.read(&mut event) {
                Ok(n) if n >= 4 => {}
                Ok(_) => return Ok(out),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(out),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
            let u16_at = |at: usize| u16::from_ne_bytes([event[at], event[at + 1]]) as usize;
            match u32::from_ne_bytes([event[0], event[1], event[2], event[3]]) {
                UHID_OUTPUT => {
                    let len = u16_at(4 + DATA_MAX).min(DATA_MAX);
                    out.push(event[4..4 + len].to_vec());
                }
                // Unanswered requests would block the asking program for seconds.
                UHID_SET_REPORT => {
                    let len = u16_at(10).min(DATA_MAX);
                    out.push(event[12..12 + len].to_vec());
                    let mut body = event[4..8].to_vec();
                    body.extend_from_slice(&0u16.to_ne_bytes());
                    self.write(UHID_SET_REPORT_REPLY, &body)?;
                }
                UHID_GET_REPORT => {
                    let mut body = event[4..8].to_vec();
                    body.extend_from_slice(&(libc::EIO as u16).to_ne_bytes());
                    self.write(UHID_GET_REPORT_REPLY, &body)?;
                }
                _ => {}
            }
        }
    }
}
