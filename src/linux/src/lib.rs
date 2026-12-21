//! Linux backend for ShieldAsXbox.
//!
//! * Physical input: `/dev/hidrawN` (raw reports, identical layout to Windows hidapi).
//! * Virtual output: a `uinput` device that mirrors the kernel `xpad` driver's Xbox 360 pad
//!   (same key/axis codes, ranges and Y convention) so SDL, Steam, Proton/Wine and native
//!   games use their stock Xbox 360 mappings; force feedback (`FF_RUMBLE`) is forwarded.
//! * Duplicate-input prevention: udev rules + a root helper run by systemd (`linux-prepare`/
//!   `linux-restore`) make the controller's nodes accessible only to the service while it
//!   runs; the daemon additionally holds `EVIOCGRAB` on the physical event nodes and strips
//!   ACLs that logind may re-add.
//! * Hot-plug: kernel uevents over netlink; sleep/resume: `CLOCK_BOOTTIME` drift.
//!
//! No custom kernel module is required.

#![cfg(target_os = "linux")]

pub mod access;
pub mod codes;
pub mod control;
pub mod daemon;
pub mod hidraw;
pub mod ioctl;
pub mod platform;
pub mod sleepwatch;
pub mod sysfs;
pub mod uevent;
pub mod uinput;

/// Runtime directory created by systemd (`RuntimeDirectory=shieldasxbox`).
pub const RUNTIME_DIR: &str = "/run/shieldasxbox";
/// Flag: the service is active; udev hands the controller's nodes to the service user.
pub const FLAG_ACTIVE: &str = "/run/shieldasxbox/active";
/// Flag: additionally hide the nodes from everybody else.
pub const FLAG_HIDE: &str = "/run/shieldasxbox/hide-physical";
/// Control socket.
pub const CONTROL_SOCKET: &str = "/run/shieldasxbox/control.sock";
/// System configuration file.
pub const CONFIG_PATH: &str = "/etc/shieldasxbox/config.toml";
/// Log directory (systemd `LogsDirectory=shieldasxbox`).
pub const LOG_DIR: &str = "/var/log/shieldasxbox";
/// Dedicated unprivileged service account.
pub const SERVICE_USER: &str = "shieldasxbox";
/// Exit status for "virtual controller backend unavailable" (systemd: no restart).
pub const EXIT_BACKEND_UNAVAILABLE: i32 = 78;
