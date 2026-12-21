//! Privileged preparation and restoration, run as root by systemd around the unprivileged
//! service (`ExecStartPre=+nvidiashieldcontrollerremap linux-prepare`, `ExecStopPost=+nvidiashieldcontrollerremap linux-restore`).
//!
//! `prepare`:
//! 1. makes `/dev/uinput` available to the service user only (ACL entry for that user);
//! 2. unloads the in-kernel `hid-nvidia-shield` driver if it claimed a controller (it exposes no
//!    hidraw node; the package also ships a modprobe blacklist so it is not auto-loaded again);
//! 3. raises the flags read by the udev rule (`active`, and `hide-physical` if configured);
//! 4. strips existing ACLs from the controller's nodes and re-triggers udev for exactly those
//!    devices, so the rule's ownership/visibility settings take effect immediately.
//!
//! `restore` undoes 3–4 (and the uinput ACL), so stopping or uninstalling the service always
//! gives the physical controller back to applications with the distribution's default rules.

use crate::sysfs;
use crate::{FLAG_ACTIVE, FLAG_HIDE, RUNTIME_DIR, SERVICE_USER};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::ids;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(cmd: &str, args: &[&str]) -> Result<(), String> {
    let out = Command::new(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{cmd} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// sysfs paths of every hidraw and input node belonging to supported SHIELD HID devices.
pub fn shield_syspaths(sys_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(sys_root.join("bus/hid/devices")) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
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
        let Ok(dir) = std::fs::canonicalize(e.path()) else { continue };
        if let Ok(hr) = std::fs::read_dir(dir.join("hidraw")) {
            out.extend(hr.flatten().map(|h| h.path()));
        }
        if let Ok(inputs) = std::fs::read_dir(dir.join("input")) {
            for i in inputs.flatten() {
                out.push(i.path());
                if let Ok(children) = std::fs::read_dir(i.path()) {
                    for c in children.flatten() {
                        let n = c.file_name().to_string_lossy().to_string();
                        // The 2015 controller's touchpad also gets a mouse* node.
                        if n.starts_with("event") || n.starts_with("js") || n.starts_with("mouse") {
                            out.push(c.path());
                        }
                    }
                }
            }
        }
    }
    out.sort();
    out
}

fn devnodes(sys_root: &Path) -> Vec<PathBuf> {
    shield_syspaths(sys_root)
        .iter()
        .filter_map(|p| {
            let n = p.file_name()?.to_string_lossy().to_string();
            if n.starts_with("hidraw") {
                Some(PathBuf::from("/dev").join(n))
            } else if n.starts_with("event") || n.starts_with("js") || n.starts_with("mouse") {
                Some(PathBuf::from("/dev/input").join(n))
            } else {
                None
            }
        })
        .collect()
}

fn strip_acl(path: &Path) {
    if let Ok(c) = CString::new(path.as_os_str().as_encoded_bytes()) {
        unsafe {
            libc::removexattr(c.as_ptr(), c"system.posix_acl_access".as_ptr());
        }
    }
}

fn trigger(sys_root: &Path) {
    let paths: Vec<String> = shield_syspaths(sys_root).iter().map(|p| p.to_string_lossy().to_string()).collect();
    if paths.is_empty() {
        return;
    }
    let mut args = vec!["trigger", "--action=change", "--settle"];
    args.extend(paths.iter().map(String::as_str));
    if let Err(e) = run("udevadm", &args) {
        log::warn!("targeted udev trigger failed ({e}); falling back to subsystem trigger");
        let _ = run("udevadm", &["trigger", "--action=change", "--subsystem-match=hidraw", "--subsystem-match=input"]);
        let _ = run("udevadm", &["settle", "--timeout=5"]);
    }
}

pub fn prepare(cfg: &Config) -> Result<(), String> {
    let sys = Path::new("/sys");
    std::fs::create_dir_all(RUNTIME_DIR).map_err(|e| format!("{RUNTIME_DIR}: {e}"))?;

    if !Path::new(crate::uinput::UINPUT_PATH).exists() {
        if let Err(e) = run("modprobe", &["uinput"]) {
            log::warn!("{e}");
        }
    }
    let acl = format!("u:{SERVICE_USER}:rw");
    if let Err(e) = run("setfacl", &["-m", &acl, crate::uinput::UINPUT_PATH]) {
        log::warn!("granting {SERVICE_USER} access to /dev/uinput failed: {e}");
    }

    let claimed: Vec<_> =
        sysfs::find_unbound(sys).into_iter().filter(|u| u.driver.as_deref() == Some("nvidia-shield")).collect();
    if !claimed.is_empty() {
        log::info!("unloading hid_nvidia_shield so the controller is driven by hid-generic (hidraw)");
        if let Err(e) = run("modprobe", &["-r", "hid_nvidia_shield"]) {
            log::warn!("{e}");
        }
    }

    std::fs::write(FLAG_ACTIVE, b"1\n").map_err(|e| format!("{FLAG_ACTIVE}: {e}"))?;
    if cfg.general.hide_physical {
        std::fs::write(FLAG_HIDE, b"1\n").map_err(|e| format!("{FLAG_HIDE}: {e}"))?;
        for n in devnodes(sys) {
            strip_acl(&n);
        }
    } else {
        let _ = std::fs::remove_file(FLAG_HIDE);
    }
    trigger(sys);
    Ok(())
}

pub fn restore() -> Result<(), String> {
    let _ = std::fs::remove_file(FLAG_HIDE);
    let _ = std::fs::remove_file(FLAG_ACTIVE);
    trigger(Path::new("/sys"));
    let _ = run("setfacl", &["-x", &format!("u:{SERVICE_USER}"), crate::uinput::UINPUT_PATH]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The udev rules cannot use the constants from `ids`, so check that they name the same PIDs.
    #[test]
    fn udev_rules_cover_the_supported_controllers() {
        for rules in [
            include_str!("../../../installers/linux/common/69-nvidiashieldcontrollerremap.rules"),
            include_str!("../../../installers/linux/common/99-nvidiashieldcontrollerremap-late.rules"),
        ] {
            for subsystem in ["hidraw", "input"] {
                let line = rules
                    .lines()
                    .find(|l| l.starts_with(&format!("SUBSYSTEM==\"{subsystem}\"")))
                    .expect("rule for the subsystem");
                assert!(line.contains(r#"KERNELS=="????:0955:721[04].*""#), "{line}");
                assert!(line.contains("_device\"") || line.contains("setfacl -b"), "{line}");
            }
        }
        for pid in 0..=u16::MAX {
            assert_eq!(ids::is_supported(ids::NVIDIA_VENDOR_ID, pid, &[]), matches!(pid, 0x7210 | 0x7214));
        }
    }

    #[test]
    fn finds_shield_nodes_only() {
        let root = std::env::temp_dir().join(format!("sax-access-{}", std::process::id()));
        let (sys, _dev) = crate::sysfs::tests::fake_tree(&root);
        let paths = shield_syspaths(&sys);
        let names: Vec<String> = paths.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert!(names.contains(&"hidraw3".to_string()));
        assert!(names.contains(&"event12".to_string()));
        assert!(names.contains(&"js0".to_string()));
        assert!(!names.contains(&"hidraw0".to_string()), "Logitech receiver must never be touched");
        assert!(names.contains(&"hidraw1".to_string()), "2015 controller");
        assert!(!names.contains(&"hidraw2".to_string()), "unvalidated PID must not be hidden by default");
        let _ = std::fs::remove_dir_all(&root);
    }
}
