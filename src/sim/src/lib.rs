//! Simulated NVIDIA SHIELD controllers, for testing without hardware.
//!
//! | Layer | Use it to |
//! |---|---|
//! | [`Controller`] | build the exact bytes a 2015 or 2017 controller sends, and decode what is sent to it. No I/O, no clock of its own |
//! | [`Script`] | describe input as text (`press A; wait 100ms; release A`) |
//! | [`Device`] | connect a controller to something: nothing ([`NullLink`]), the driver in memory ([`Host`]) or the Linux kernel ([`uhid::UhidLink`]) |
//! | [`Host`] | run the real driver engine against simulated controllers, on every operating system |
//!
//! ```
//! use shield_sim::{Button, Host, Model, Side};
//! use std::time::Duration;
//!
//! let host = Host::start(Default::default());
//! let mut pad = host.connect(Model::Shield2015).unwrap();
//! pad.press(Button::A).unwrap();
//! pad.trigger(Side::Right, 1.0).unwrap();
//! let xbox = host.wait_for(&mut pad, Duration::from_secs(5), |s| s.right_trigger == 255).unwrap();
//! assert_eq!(xbox.pressed_names(), "A");
//! ```
//!
//! The report layouts here are written out again from `docs/controller-protocol.md` and do not use
//! the driver's own encoder or offsets, so a mistake in the driver is not repeated by the simulator.
//! What is assumed rather than known about real controllers is listed in `docs/simulator.md`.

mod controller;
mod device;
mod host;
mod script;
pub mod server;
#[cfg(target_os = "linux")]
pub mod uhid;

pub use controller::{Action, Button, Controller, Dpad, Rumble, Side, SimError};
pub use device::{Device, Link, NullLink, SentReport};
pub use host::{Host, MemoryLink};
pub use nvidiashieldcontrollerremap_core::ids::Model;
pub use nvidiashieldcontrollerremap_core::XboxState;
pub use script::{Script, ScriptError, Step};
