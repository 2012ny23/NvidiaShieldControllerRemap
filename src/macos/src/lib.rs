//! macOS backend for NvidiaShieldControllerRemap.
//!
//! * Physical input: IOKit `IOHIDDevice` input-report callbacks (raw reports, same layout as
//!   on Windows/Linux). Each controller worker runs its own `CFRunLoop`.
//! * Hiding: the controller is re-opened with `kIOHIDOptionsTypeSeizeDevice` (exclusive
//!   access) only after the virtual pad exists, so other applications stop receiving its
//!   input. Seizing is released when the worker stops or the process exits.
//! * Virtual output: `IOHIDUserDeviceCreateWithProperties` (public IOKit API, macOS 10.15+)
//!   publishing a HID game pad with the Xbox 360 report layout ([`x360_hid`]).
//!
//! **Restricted entitlement.** Creating a virtual HID device requires Apple's
//! `com.apple.developer.hid.virtual.device` entitlement in a provisioning profile. Without it
//! the call returns NULL; NvidiaShieldControllerRemap then reports the backend as unavailable and never seizes
//! the physical controller (SDL 2.26+/SDL 3 games and Steam already support SHIELD controllers
//! natively on macOS). See docs/installation.md.
//!
//! Rumble and battery queries are not sent on macOS: SDL documents that output reports to this
//! controller hang for several seconds on macOS.
//!
//! [`x360_hid`]: nvidiashieldcontrollerremap_core::x360_hid

#![cfg(target_os = "macos")]

pub mod daemon;
pub mod ffi;
pub mod hid;
pub mod notify;
pub mod platform;
pub mod sleepwatch;
pub mod virtual_pad;

pub const AGENT_LABEL: &str = "com.nvidiashieldcontrollerremap.agent";
