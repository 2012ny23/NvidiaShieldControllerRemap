//! Device discovery through sysfs.
//!
//! For each `/sys/class/hidraw/hidrawN` the HID parent's `uevent` gives `HID_ID`
//! (`bus:vendor:product`), `HID_NAME`, `HID_UNIQ` (Bluetooth address / USB serial) and the bound
//! driver. The input nodes created for the same HID device are found below
//! `device/input/inputM/{eventK,jsK}`.
//!
//! All functions take the sysfs and /dev roots as parameters so they are unit-tested against
//! a synthetic tree.

use nvidiashieldcontrollerremap_core::engine::DeviceInfo;
use nvidiashieldcontrollerremap_core::ids::{self, Transport};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidrawNode {
    /// e.g. `hidraw3`
    pub name: String,
    /// `/dev/hidraw3`
    pub devnode: PathBuf,
    /// Canonical sysfs directory of the HID device (`.../0005:0955:7214.0008`).
    pub hid_dir: PathBuf,
    pub bus: u16,
    pub vendor_id: u16,
    pub product_id: u16,
    pub hid_name: String,
    pub uniq: String,
    pub driver: Option<String>,
    /// `/dev/input/eventK` and `/dev/input/jsK` belonging to the same HID device.
    pub input_nodes: Vec<PathBuf>,
    /// sysfs paths of those input nodes (for `udevadm trigger`).
    pub input_syspaths: Vec<PathBuf>,
    /// The report descriptor declares a Generic Desktop / Game Pad collection.
    pub is_gamepad: bool,
}

/// A SHIELD HID device that has no hidraw node (typically bound to `hid-nvidia-shield`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnboundHid {
    pub hid_dir: PathBuf,
    pub driver: Option<String>,
}

pub fn parse_uevent(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

fn uevent_get<'a>(kv: &'a [(String, String)], key: &str) -> Option<&'a str> {
    kv.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// True if a HID report descriptor contains `Usage Page (Generic Desktop)` followed by
/// `Usage (Game Pad)` (or Joystick) – i.e. the gamepad collection.
pub fn descriptor_has_gamepad(desc: &[u8]) -> bool {
    desc.windows(4).any(|w| w[0] == 0x05 && w[1] == 0x01 && w[2] == 0x09 && (w[3] == 0x05 || w[3] == 0x04))
}

fn input_nodes(hid_dir: &Path, dev_root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut nodes = Vec::new();
    let mut syspaths = Vec::new();
    let Ok(inputs) = fs::read_dir(hid_dir.join("input")) else { return (nodes, syspaths) };
    for input in inputs.flatten() {
        let Ok(children) = fs::read_dir(input.path()) else { continue };
        for child in children.flatten() {
            let n = child.file_name().to_string_lossy().to_string();
            if (n.starts_with("event") || n.starts_with("js"))
                && n[if n.starts_with("js") { 2 } else { 5 }..].chars().all(|c| c.is_ascii_digit())
            {
                nodes.push(dev_root.join("input").join(&n));
                syspaths.push(child.path());
            }
        }
    }
    nodes.sort();
    syspaths.sort();
    (nodes, syspaths)
}

/// Lists hidraw nodes (any vendor) with their HID properties.
pub fn scan_hidraw(sys_root: &Path, dev_root: &Path) -> Vec<HidrawNode> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(sys_root.join("class/hidraw")) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let dev_link = e.path().join("device");
        let Ok(hid_dir) = fs::canonicalize(&dev_link) else { continue };
        let Ok(text) = fs::read_to_string(hid_dir.join("uevent")) else { continue };
        let kv = parse_uevent(&text);
        let Some((bus, vid, pid)) = uevent_get(&kv, "HID_ID").and_then(ids::parse_linux_hid_id) else { continue };
        let desc = fs::read(hid_dir.join("report_descriptor")).unwrap_or_default();
        let (input_nodes, input_syspaths) = input_nodes(&hid_dir, dev_root);
        out.push(HidrawNode {
            devnode: dev_root.join(&name),
            name,
            bus,
            vendor_id: vid,
            product_id: pid,
            hid_name: uevent_get(&kv, "HID_NAME").unwrap_or("").to_string(),
            uniq: uevent_get(&kv, "HID_UNIQ").unwrap_or("").to_string(),
            driver: uevent_get(&kv, "DRIVER").map(str::to_string),
            input_nodes,
            input_syspaths,
            // An unreadable descriptor is not a reason to reject the device.
            is_gamepad: desc.is_empty() || descriptor_has_gamepad(&desc),
            hid_dir,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Supported SHIELD controllers among the hidraw nodes.
pub fn find_controllers(sys_root: &Path, dev_root: &Path, extra_pids: &[u16]) -> Vec<HidrawNode> {
    scan_hidraw(sys_root, dev_root)
        .into_iter()
        .filter(|n| ids::is_supported(n.vendor_id, n.product_id, extra_pids) && n.is_gamepad)
        .collect()
}

/// SHIELD HID devices without a hidraw node (e.g. claimed by the in-kernel
/// `hid-nvidia-shield` driver, which does not create one).
pub fn find_unbound(sys_root: &Path) -> Vec<UnboundHid> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(sys_root.join("bus/hid/devices")) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // Name format: BBBB:VVVV:PPPP.NNNN
        let parts: Vec<&str> = name.split([':', '.']).collect();
        if parts.len() != 4 {
            continue;
        }
        let (Ok(vid), Ok(pid)) = (u16::from_str_radix(parts[1], 16), u16::from_str_radix(parts[2], 16)) else {
            continue;
        };
        if !ids::is_supported(vid, pid, &[]) {
            continue;
        }
        let Ok(dir) = fs::canonicalize(e.path()) else { continue };
        if dir.join("hidraw").exists() {
            continue;
        }
        let driver =
            fs::read_link(dir.join("driver")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()));
        out.push(UnboundHid { hid_dir: dir, driver });
    }
    out
}

impl HidrawNode {
    pub fn transport(&self) -> Transport {
        Transport::from_linux_bus(self.bus)
    }

    pub fn to_device_info(&self) -> DeviceInfo {
        let transport = self.transport();
        DeviceInfo {
            key: self.devnode.to_string_lossy().to_string(),
            path: self.devnode.to_string_lossy().to_string(),
            vendor_id: self.vendor_id,
            product_id: self.product_id,
            transport,
            serial: (!self.uniq.is_empty()).then(|| self.uniq.clone()),
            name: if self.hid_name.is_empty() {
                format!("SHIELD controller ({})", self.name)
            } else {
                format!("{} ({}, {})", self.hid_name, transport, self.name)
            },
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    pub fn fake_tree(root: &Path) -> (PathBuf, PathBuf) {
        let sys = root.join("sys");
        let dev = root.join("dev");
        let _ = fs::remove_dir_all(root);
        let gamepad_desc = [0x05u8, 0x01, 0x09, 0x05, 0xA1, 0x01, 0xC0];
        let mk = |hid: &str, hidraw: &str, uevent: &str, event: Option<&str>, desc: &[u8]| {
            let hid_dir = sys.join("devices/virtual/x").join(hid);
            fs::create_dir_all(hid_dir.join("hidraw").join(hidraw)).unwrap();
            fs::write(hid_dir.join("uevent"), uevent).unwrap();
            fs::write(hid_dir.join("report_descriptor"), desc).unwrap();
            if let Some(ev) = event {
                fs::create_dir_all(hid_dir.join("input/input7").join(ev)).unwrap();
                fs::create_dir_all(hid_dir.join("input/input7/js0")).unwrap();
                fs::create_dir_all(hid_dir.join("input/input7/capabilities")).unwrap();
            }
            let class = sys.join("class/hidraw").join(hidraw);
            fs::create_dir_all(&class).unwrap();
            symlink(&hid_dir, class.join("device")).unwrap();
            let bus = sys.join("bus/hid/devices");
            fs::create_dir_all(&bus).unwrap();
            symlink(&hid_dir, bus.join(hid)).unwrap();
        };
        mk(
            "0005:0955:7214.0008",
            "hidraw3",
            "DRIVER=hid-generic\nHID_ID=0005:00000955:00007214\nHID_NAME=NVIDIA Controller v01.04\nHID_UNIQ=aa:bb:cc:dd:ee:ff\n",
            Some("event12"),
            &gamepad_desc,
        );
        mk(
            "0003:046D:C52B.0001",
            "hidraw0",
            "DRIVER=hid-generic\nHID_ID=0003:0000046D:0000C52B\nHID_NAME=Logitech USB Receiver\n",
            None,
            &[0x05, 0x01, 0x09, 0x06],
        );
        mk(
            "0003:0955:7210.0002",
            "hidraw1",
            "DRIVER=hid-generic\nHID_ID=0003:00000955:00007210\nHID_NAME=NVIDIA Controller v01.03\n",
            None,
            &gamepad_desc,
        );
        // A 2017 controller claimed by hid-nvidia-shield: no hidraw directory.
        let ns = sys.join("devices/virtual/x/0003:0955:7214.0009");
        fs::create_dir_all(&ns).unwrap();
        fs::write(ns.join("uevent"), "DRIVER=nvidia-shield\nHID_ID=0003:00000955:00007214\n").unwrap();
        let drv = sys.join("bus/hid/drivers/nvidia-shield");
        fs::create_dir_all(&drv).unwrap();
        symlink(&drv, ns.join("driver")).unwrap();
        symlink(&ns, sys.join("bus/hid/devices/0003:0955:7214.0009")).unwrap();
        (sys, dev)
    }

    #[test]
    fn discovers_only_supported_controllers() {
        let root = std::env::temp_dir().join(format!("sax-sysfs-{}", std::process::id()));
        let (sys, dev) = fake_tree(&root);
        let all = scan_hidraw(&sys, &dev);
        assert_eq!(all.len(), 3);
        let found = find_controllers(&sys, &dev, &[]);
        assert_eq!(found.len(), 1, "only 0955:7214 by default");
        let c = &found[0];
        assert_eq!(c.devnode, dev.join("hidraw3"));
        assert_eq!(c.transport(), Transport::Bluetooth);
        assert_eq!(c.uniq, "aa:bb:cc:dd:ee:ff");
        assert_eq!(c.input_nodes, vec![dev.join("input/event12"), dev.join("input/js0")]);
        assert!(c.is_gamepad);
        let info = c.to_device_info();
        assert!(info.name.contains("NVIDIA Controller v01.04"));
        assert_eq!(info.serial.as_deref(), Some("aa:bb:cc:dd:ee:ff"));
        // Opt-in PID (2015 controller) becomes visible only when configured.
        assert_eq!(find_controllers(&sys, &dev, &[0x7210]).len(), 2);
        let unbound = find_unbound(&sys);
        assert_eq!(unbound.len(), 1);
        assert_eq!(unbound[0].driver.as_deref(), Some("nvidia-shield"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn descriptor_detection() {
        assert!(descriptor_has_gamepad(&[0x05, 0x01, 0x09, 0x05]));
        assert!(!descriptor_has_gamepad(&[0x05, 0x01, 0x09, 0x06]));
        assert!(!descriptor_has_gamepad(&[]));
    }
}
