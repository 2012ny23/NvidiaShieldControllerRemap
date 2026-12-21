//! Platform-independent part of the Windows HidHide integration.
//!
//! HidHide (MIT, Nefarius Software Solutions) is configured through IOCTLs on its control
//! device `\\.\HidHide` (codes from `Shared/HidHideIoctlContract.h`). Device and application
//! lists are exchanged as `REG_MULTI_SZ`-style UTF-16 buffers.
//!
//! Everything that can be decided without Windows lives here so it is unit-tested on every
//! platform:
//!
//! * multi-string encoding/decoding identical to HidHide's own CLI,
//! * merging our entries into lists **without disturbing entries of other applications**,
//! * the whitelist rule including HidHide's "inverse" mode (where the list becomes a
//!   *block*-list and we must therefore **not** be on it),
//! * the ownership record that lets `restore-access` / uninstall remove exactly what we added.

use serde::{Deserialize, Serialize};

/// `CTL_CODE(DeviceType, Function, Method, Access)`.
pub const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}
const IO_CONTROL_DEVICE_TYPE: u32 = 32769;
const METHOD_BUFFERED: u32 = 0;
const FILE_READ_DATA: u32 = 1;

pub const IOCTL_GET_WHITELIST: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2048, METHOD_BUFFERED, FILE_READ_DATA);
pub const IOCTL_SET_WHITELIST: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2049, METHOD_BUFFERED, FILE_READ_DATA);
pub const IOCTL_GET_BLACKLIST: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2050, METHOD_BUFFERED, FILE_READ_DATA);
pub const IOCTL_SET_BLACKLIST: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2051, METHOD_BUFFERED, FILE_READ_DATA);
pub const IOCTL_GET_ACTIVE: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2052, METHOD_BUFFERED, FILE_READ_DATA);
pub const IOCTL_SET_ACTIVE: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2053, METHOD_BUFFERED, FILE_READ_DATA);
pub const IOCTL_GET_WLINVERSE: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2054, METHOD_BUFFERED, FILE_READ_DATA);
pub const IOCTL_SET_WLINVERSE: u32 = ctl_code(IO_CONTROL_DEVICE_TYPE, 2055, METHOD_BUFFERED, FILE_READ_DATA);

/// HidHide control device path.
pub const CONTROL_DEVICE: &str = r"\\.\HidHide";

/// Decodes a multi-string buffer; empty strings (terminators) are skipped, like HidHide does.
pub fn decode_multi_sz(buf: &[u16]) -> Vec<String> {
    buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// Encodes strings as a multi-string: each string NUL-terminated, plus a final NUL.
pub fn encode_multi_sz(items: &[String]) -> Vec<u16> {
    let mut out = Vec::new();
    for s in items {
        out.extend(s.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

fn eq_ci(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Returns the list with `ours` added (case-insensitive de-duplication, existing order and
/// entries of other applications preserved), or `None` if nothing changes.
pub fn plan_add(current: &[String], ours: &[String]) -> Option<Vec<String>> {
    let mut out = current.to_vec();
    let mut changed = false;
    for o in ours {
        if !out.iter().any(|c| eq_ci(c, o)) {
            out.push(o.clone());
            changed = true;
        }
    }
    changed.then_some(out)
}

/// Returns the list with `ours` removed, or `None` if nothing changes.
pub fn plan_remove(current: &[String], ours: &[String]) -> Option<Vec<String>> {
    let out: Vec<String> = current.iter().filter(|c| !ours.iter().any(|o| eq_ci(c, o))).cloned().collect();
    (out.len() != current.len()).then_some(out)
}

/// The application list must contain our executable when HidHide is in normal mode
/// (allow-list) and must **not** contain it in inverse mode (block-list).
pub fn plan_whitelist(current: &[String], our_image: &str, inverse: bool) -> Option<Vec<String>> {
    let ours = [our_image.to_string()];
    if inverse {
        plan_remove(current, &ours)
    } else {
        plan_add(current, &ours)
    }
}

/// What NvidiaShieldControllerRemap changed in HidHide's configuration, persisted so that
/// `restore-access` and the uninstaller remove exactly our entries and nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnershipRecord {
    /// Device instance paths we added to the device (black) list.
    pub devices: Vec<String>,
    /// Full image names we added to the application (white) list.
    pub applications: Vec<String>,
    /// True if cloaking was off and we switched it on.
    pub enabled_cloaking: bool,
}

impl OwnershipRecord {
    pub fn parse(text: &str) -> OwnershipRecord {
        toml::from_str(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        format!(
            "# Written by NvidiaShieldControllerRemap. Lists the HidHide entries it created so they can be removed\n\
             # again without touching entries made by other applications.\n{}",
            toml::to_string(self).unwrap_or_default()
        )
    }

    pub fn add_device(&mut self, id: &str) {
        if !self.devices.iter().any(|d| eq_ci(d, id)) {
            self.devices.push(id.to_string());
        }
    }

    pub fn add_application(&mut self, image: &str) {
        if !self.applications.iter().any(|d| eq_ci(d, image)) {
            self.applications.push(image.to_string());
        }
    }
}

/// Decides whether cloaking may be switched on. If it is off and the device list contains
/// entries that are not ours, switching it on would also activate *their* entries, so we only
/// do it when forced by configuration.
pub fn may_enable_cloaking(device_list: &[String], ours: &[String], force: bool) -> bool {
    force || device_list.iter().all(|d| ours.iter().any(|o| eq_ci(d, o)))
}

/// Whether cloaking should be switched off on restore: only if we switched it on and no
/// entries of other applications remain.
pub fn should_disable_cloaking(record: &OwnershipRecord, remaining_devices: &[String]) -> bool {
    record.enabled_cloaking && remaining_devices.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn ioctl_codes_match_hidhide_contract() {
        // CTL_CODE(32769, 2048, METHOD_BUFFERED, FILE_READ_DATA) = 0x80016000
        assert_eq!(IOCTL_GET_WHITELIST, 0x8001_6000);
        assert_eq!(IOCTL_SET_WHITELIST, 0x8001_6004);
        assert_eq!(IOCTL_GET_BLACKLIST, 0x8001_6008);
        assert_eq!(IOCTL_SET_BLACKLIST, 0x8001_600C);
        assert_eq!(IOCTL_GET_ACTIVE, 0x8001_6010);
        assert_eq!(IOCTL_SET_ACTIVE, 0x8001_6014);
        assert_eq!(IOCTL_GET_WLINVERSE, 0x8001_6018);
        assert_eq!(IOCTL_SET_WLINVERSE, 0x8001_601C);
    }

    #[test]
    fn multi_sz_roundtrip() {
        let items = v(&[r"HID\VID_0955&PID_7214\1", r"HID\{00001124-0000}\2"]);
        let enc = encode_multi_sz(&items);
        assert_eq!(*enc.last().unwrap(), 0);
        assert_eq!(enc[enc.len() - 2], 0);
        assert_eq!(decode_multi_sz(&enc), items);
        assert_eq!(encode_multi_sz(&[]), vec![0]);
        assert!(decode_multi_sz(&[0, 0]).is_empty());
        assert!(decode_multi_sz(&[]).is_empty());
    }

    #[test]
    fn add_and_remove_preserve_foreign_entries() {
        let current = v(&["OTHER\\A", r"hid\vid_0955&pid_7214\1"]);
        assert_eq!(plan_add(&current, &v(&[r"HID\VID_0955&PID_7214\1"])), None, "case-insensitive");
        let added = plan_add(&current, &v(&["X"])).unwrap();
        assert_eq!(added, v(&["OTHER\\A", r"hid\vid_0955&pid_7214\1", "X"]));
        let removed = plan_remove(&added, &v(&[r"HID\VID_0955&PID_7214\1", "X"])).unwrap();
        assert_eq!(removed, v(&["OTHER\\A"]));
        assert_eq!(plan_remove(&removed, &v(&["nope"])), None);
    }

    #[test]
    fn whitelist_respects_inverse_mode() {
        let img = r"\Device\HarddiskVolume3\Program Files\NvidiaShieldControllerRemap\nvidiashieldcontrollerremap.exe";
        assert_eq!(plan_whitelist(&[], img, false), Some(v(&[img])));
        assert_eq!(plan_whitelist(&v(&[img]), img, false), None);
        assert_eq!(plan_whitelist(&v(&[img, "other"]), img, true), Some(v(&["other"])));
        assert_eq!(plan_whitelist(&v(&["other"]), img, true), None);
    }

    #[test]
    fn cloaking_rules() {
        let ours = v(&["A"]);
        assert!(may_enable_cloaking(&[], &ours, false));
        assert!(may_enable_cloaking(&v(&["a"]), &ours, false));
        assert!(!may_enable_cloaking(&v(&["A", "FOREIGN"]), &ours, false));
        assert!(may_enable_cloaking(&v(&["A", "FOREIGN"]), &ours, true));
        let rec = OwnershipRecord { enabled_cloaking: true, ..Default::default() };
        assert!(should_disable_cloaking(&rec, &[]));
        assert!(!should_disable_cloaking(&rec, &v(&["FOREIGN"])));
        assert!(!should_disable_cloaking(&OwnershipRecord::default(), &[]));
    }

    #[test]
    fn ownership_record_roundtrip() {
        let mut r = OwnershipRecord::default();
        r.add_device("HID\\X");
        r.add_device("hid\\x");
        r.add_application("\\Device\\HarddiskVolume1\\a.exe");
        r.enabled_cloaking = true;
        assert_eq!(r.devices.len(), 1);
        let back = OwnershipRecord::parse(&r.to_text());
        assert_eq!(back, r);
        assert_eq!(OwnershipRecord::parse("garbage ==="), OwnershipRecord::default());
    }
}
