//! Device identification.
//!
//! Two controllers are claimed by default, each with its own report layout ([`Model`]):
//!
//! * `0x7214` is the 2017 SHIELD controller (P2920, "NVIDIA Controller v01.04"), with the layout
//!   from the original specification.
//! * `0x7210` is the 2015 SHIELD controller ("v01.03"). Its different, 16-byte layout is taken from
//!   two independent sources that agree: SDL's driver and the HID report descriptor documented by
//!   Syniurge's ShieldControllerWinDriver. It has not been tried with a real controller.
//!
//! `0x7212` / `0x7213` were fallback IDs in the earlier Python implementation, but they are the
//! SHIELD remotes (2015 and 2017), not game controllers. Users can opt in to other IDs through
//! `general.extra_product_ids`; the engine then treats them as 2017 controllers, validates the incoming report layout at runtime and releases a
//! device whose reports do not match (see [`crate::session::Health`]).

use std::fmt;

/// NVIDIA Corporation USB/Bluetooth vendor ID.
pub const NVIDIA_VENDOR_ID: u16 = 0x0955;
/// SHIELD controller, second generation (2017, P2920), "NVIDIA Controller v01.04". Verified.
pub const SHIELD_2017_PRODUCT_ID: u16 = 0x7214;
/// SHIELD controller, first generation (2015), "v01.03". Different report layout (see [`Model`]).
pub const SHIELD_2015_PRODUCT_ID: u16 = 0x7210;
/// The SHIELD remotes (2015 and 2017), which are never claimed by default.
pub const REMOTE_PRODUCT_IDS: [u16; 2] = [0x7212, 0x7213];

/// Controller generation, which decides the input report layout and the rumble format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Model {
    /// 2015, "v01.03".
    Shield2015,
    /// 2017, "v01.04". Also used for product IDs the user opted in to.
    #[default]
    Shield2017,
}

impl Model {
    pub fn from_product_id(product_id: u16) -> Model {
        if product_id == SHIELD_2015_PRODUCT_ID {
            Model::Shield2015
        } else {
            Model::Shield2017
        }
    }
}

impl fmt::Display for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Model::Shield2015 => "2015 (v01.03)",
            Model::Shield2017 => "2017 (v01.04)",
        })
    }
}

/// Returns true if `(vendor_id, product_id)` should be claimed by NvidiaShieldControllerRemap.
///
/// `extra_product_ids` comes from the configuration and is empty by default.
pub fn is_supported(vendor_id: u16, product_id: u16, extra_product_ids: &[u16]) -> bool {
    vendor_id == NVIDIA_VENDOR_ID
        && (matches!(product_id, SHIELD_2015_PRODUCT_ID | SHIELD_2017_PRODUCT_ID)
            || extra_product_ids.contains(&product_id))
}

/// Physical transport over which the controller is connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Transport {
    Usb,
    Bluetooth,
    BluetoothLe,
    Unknown,
}

impl Transport {
    /// Linux `HID_ID` bus number (`BUS_USB` = 0x03, `BUS_BLUETOOTH` = 0x05).
    pub fn from_linux_bus(bus: u16) -> Self {
        match bus {
            0x03 => Transport::Usb,
            0x05 => Transport::Bluetooth,
            _ => Transport::Unknown,
        }
    }

    /// Classify a Windows HID device instance ID or interface path.
    ///
    /// * USB: `HID\VID_0955&PID_7214...`
    /// * Bluetooth classic (HID profile UUID 0x1124): `HID\{00001124-0000-1000-8000-00805F9B34FB}_VID&00020955_PID&7214...`
    /// * Bluetooth LE (HOGP UUID 0x1812): `HID\{00001812-0000-1000-8000-00805F9B34FB}...`
    pub fn from_windows_id(id: &str) -> Self {
        let upper = id.to_ascii_uppercase();
        if upper.contains("{00001124-0000-1000-8000-00805F9B34FB}") {
            Transport::Bluetooth
        } else if upper.contains("{00001812-0000-1000-8000-00805F9B34FB}") {
            Transport::BluetoothLe
        } else if upper.contains("VID_") {
            Transport::Usb
        } else {
            Transport::Unknown
        }
    }

    /// Classify an IOKit `kIOHIDTransportKey` string ("USB", "Bluetooth", "Bluetooth Low Energy").
    pub fn from_iokit(transport: &str) -> Self {
        match transport {
            "USB" => Transport::Usb,
            "Bluetooth" => Transport::Bluetooth,
            "Bluetooth Low Energy" | "BluetoothLowEnergy" => Transport::BluetoothLe,
            _ => Transport::Unknown,
        }
    }
}

impl fmt::Display for Transport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Transport::Usb => "USB",
            Transport::Bluetooth => "Bluetooth",
            Transport::BluetoothLe => "Bluetooth LE",
            Transport::Unknown => "unknown",
        })
    }
}

/// Parses VID/PID from a Windows HID interface path or instance ID, e.g.
/// `\\?\hid#vid_0955&pid_7214&mi_00#...` or `HID\{00001124-...}_VID&00020955_PID&7214\...`.
///
/// Used only as a cheap pre-filter; the Windows backend confirms the IDs with
/// `HidD_GetAttributes` before opening a device for reading.
pub fn parse_windows_vid_pid(path: &str) -> Option<(u16, u16)> {
    let upper = path.to_ascii_uppercase();
    let vid = if let Some(i) = upper.find("VID_") {
        u16::from_str_radix(upper.get(i + 4..i + 8)?, 16).ok()?
    } else {
        // Bluetooth form: VID&0002xxxx (0002 = USB-IF assigned vendor ID source)
        let i = upper.find("VID&")?;
        u16::from_str_radix(upper.get(i + 8..i + 12)?, 16).ok()?
    };
    let pid = if let Some(i) = upper.find("PID_") {
        u16::from_str_radix(upper.get(i + 4..i + 8)?, 16).ok()?
    } else {
        let i = upper.find("PID&")?;
        u16::from_str_radix(upper.get(i + 4..i + 8)?, 16).ok()?
    };
    Some((vid, pid))
}

/// Parses a Linux `HID_ID` uevent value, e.g. `0005:00000955:00007214` → `(bus, vid, pid)`.
pub fn parse_linux_hid_id(value: &str) -> Option<(u16, u16, u16)> {
    let mut parts = value.trim().split(':');
    let bus = u32::from_str_radix(parts.next()?, 16).ok()?;
    let vid = u32::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u32::from_str_radix(parts.next()?, 16).ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((bus as u16, (vid & 0xFFFF) as u16, (pid & 0xFFFF) as u16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_controllers_are_supported_by_default() {
        assert!(is_supported(0x0955, 0x7210, &[]));
        assert_eq!(Model::from_product_id(0x7210), Model::Shield2015);
        assert_eq!(Model::from_product_id(0x7214), Model::Shield2017);
        assert_eq!(Model::from_product_id(0x7213), Model::Shield2017);
        assert!(is_supported(0x0955, 0x7214, &[]));
        for pid in REMOTE_PRODUCT_IDS {
            assert!(!is_supported(0x0955, pid, &[]), "pid {pid:#06x} must be opt-in");
        }
        assert!(!is_supported(0x045e, 0x7214, &[]));
        assert!(is_supported(0x0955, 0x7213, &[0x7213]));
    }

    #[test]
    fn windows_paths() {
        assert_eq!(
            parse_windows_vid_pid(
                r"\\?\hid#vid_0955&pid_7214&mi_00#8&2b8f1f5c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
            ),
            Some((0x0955, 0x7214))
        );
        assert_eq!(
            parse_windows_vid_pid(r"HID\{00001124-0000-1000-8000-00805F9B34FB}_VID&00020955_PID&7214\9&1234&0&0000"),
            Some((0x0955, 0x7214))
        );
        assert_eq!(parse_windows_vid_pid(r"HID\ConvertedDevice&Col01\5&abc"), None);
        assert_eq!(Transport::from_windows_id(r"HID\VID_0955&PID_7214\x"), Transport::Usb);
        assert_eq!(
            Transport::from_windows_id(r"HID\{00001124-0000-1000-8000-00805f9b34fb}_VID&00020955_PID&7214\x"),
            Transport::Bluetooth
        );
    }

    #[test]
    fn linux_hid_id() {
        assert_eq!(parse_linux_hid_id("0005:00000955:00007214"), Some((5, 0x0955, 0x7214)));
        assert_eq!(parse_linux_hid_id("0003:00000955:00007214\n"), Some((3, 0x0955, 0x7214)));
        assert_eq!(parse_linux_hid_id("garbage"), None);
        assert_eq!(Transport::from_linux_bus(5), Transport::Bluetooth);
    }
}
