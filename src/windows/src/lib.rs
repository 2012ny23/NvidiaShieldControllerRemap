//! Windows backend for NvidiaShieldControllerRemap.
//!
//! * Physical input: HID top-level collections opened with overlapped I/O (pure Rust,
//!   no hidapi DLL).
//! * Virtual output: a ViGEmBus Xbox 360 target through the pure-Rust `vigem-client` crate
//!   (no `ViGEmClient.dll` to bundle – the PyInstaller packaging problem cannot recur).
//! * Hiding: HidHide, configured through its IOCTL interface. The service whitelists the
//!   *exact path of the running executable* itself at every start, so the whitelist always
//!   matches the installed binary.
//! * Hot-plug: `CM_Register_Notification` (no window, works in a service).
//! * Runs as a Windows service (LocalSystem) with SCM recovery actions; also runs in a console
//!   for diagnostics.

#![cfg(windows)]

pub mod daemon;
pub mod devnode;
pub mod hid;
pub mod hidhide;
pub mod notify;
pub mod paths;
pub mod pipe;
pub mod platform;
pub mod service;
pub mod vigem;
pub mod wstr;

/// Service (SCM) name.
pub const SERVICE_NAME: &str = "NvidiaShieldControllerRemap";
pub const SERVICE_DISPLAY_NAME: &str = "NvidiaShieldControllerRemap Controller Service";
pub const SERVICE_DESCRIPTION: &str =
    "Presents NVIDIA SHIELD controllers as Xbox 360-compatible controllers (ViGEmBus) and hides the physical device (HidHide).";
/// Control pipe.
pub const PIPE_NAME: &str = r"\\.\pipe\NvidiaShieldControllerRemap";
/// Single-instance mutex.
pub const INSTANCE_MUTEX: &str = r"Global\NvidiaShieldControllerRemap.Daemon";
