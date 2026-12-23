//! # nvidiashieldcontrollerremap-core
//!
//! Platform-independent heart of NvidiaShieldControllerRemap:
//!
//! * [`report`]   – parsing of raw NVIDIA SHIELD (2015 and 2017) HID input reports.
//! * [`mapping`]  – the verified SHIELD → Xbox mapping (buttons, sticks, triggers, D-pad).
//! * [`remap`]    – optional other buttons, turbo and second layout on top of it.
//! * [`stick`], [`trigger`], [`dpad`] – the individual axis/hat transforms.
//! * [`protocol`] – host-command reports (rumble, battery, charger) cross-checked against
//!   two independent open-source drivers (SDL and the Linux `hid-nvidia-shield` driver).
//! * [`engine`]   – the device lifecycle state machine shared by every OS backend:
//!   open → create virtual pad → suppress physical device → remap loop → ordered cleanup.
//! * [`config`], [`logging`], [`control`], [`status`] – configuration, rotating logs,
//!   the local control protocol and status reporting.
//! * [`hidhide`]  – pure (testable) parts of the Windows HidHide integration.
//! * [`replay`]   – tolerant parser for captured HID traffic used by regression tests and
//!   the `nvidiashieldcontrollerremap replay` command.
//!
//! Nothing in this crate touches the operating system; everything here is covered by the
//! automated test-suite on every CI platform.

pub mod config;
pub mod control;
pub mod dpad;
pub mod engine;
pub mod hidhide;
pub mod ids;
pub mod logging;
pub mod mapping;
pub mod protocol;
pub mod remap;
pub mod replay;
pub mod report;
pub mod rumble;
pub mod session;
pub mod status;
pub mod stick;
pub mod trigger;
pub mod x360_hid;
pub mod xbox;

pub use config::Config;
pub use mapping::Mapper;
pub use report::{parse_report, ParsedReport, RawState, ReportError};
pub use xbox::XboxState;

/// Product name used in logs, status output and virtual device names.
pub const PRODUCT_NAME: &str = "NvidiaShieldControllerRemap";
/// Crate / product version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
