//! Shared helpers for the NvidiaShieldControllerRemap test-suite.
//!
//! The expectations in these tests are written **literally from the specification tables**
//! (docs/controller-protocol.md), not from the constants in `nvidiashieldcontrollerremap-core`, so a refactor
//! that accidentally changes the verified mapping makes the tests fail.

use nvidiashieldcontrollerremap_core::report::build_state_report;
use nvidiashieldcontrollerremap_core::{Mapper, XboxState};

/// A fluent builder for synthetic v01.04 reports.
#[derive(Clone, Copy)]
pub struct R {
    pub hat: u8,
    pub b3: u8,
    pub b4: u8,
    pub lt: u16,
    pub rt: u16,
    pub lx: u16,
    pub ly: u16,
    pub rx: u16,
    pub ry: u16,
    pub b17: u8,
    pub counter: u8,
}

impl Default for R {
    fn default() -> Self {
        R { hat: 128, b3: 0, b4: 0, lt: 0, rt: 0, lx: 32768, ly: 32768, rx: 32768, ry: 32768, b17: 0, counter: 0 }
    }
}

impl R {
    pub fn bytes(&self) -> Vec<u8> {
        let mut r = build_state_report(
            self.hat, self.b3, self.b4, self.lt, self.rt, self.lx, self.ly, self.rx, self.ry, self.b17,
        )
        .to_vec();
        r[1] = self.counter;
        r
    }

    /// Parses + maps with the default (verified) configuration.
    pub fn map(&self) -> XboxState {
        map_bytes(&self.bytes()).expect("state report")
    }
}

pub fn map_bytes(bytes: &[u8]) -> Option<XboxState> {
    match nvidiashieldcontrollerremap_core::parse_report(bytes) {
        Ok(nvidiashieldcontrollerremap_core::ParsedReport::State(raw)) => Some(Mapper::default().map(&raw)),
        _ => None,
    }
}

/// XInput button masks, restated from the XInput documentation (not imported).
pub mod xi {
    pub const UP: u16 = 0x0001;
    pub const DOWN: u16 = 0x0002;
    pub const LEFT: u16 = 0x0004;
    pub const RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const L3: u16 = 0x0040;
    pub const R3: u16 = 0x0080;
    pub const LB: u16 = 0x0100;
    pub const RB: u16 = 0x0200;
    pub const GUIDE: u16 = 0x0400;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

/// The digital button table of the specification: (name, byte offset, bit mask, XInput mask).
pub const SPEC_BUTTONS: [(&str, usize, u8, u16); 11] = [
    ("A", 3, 0x01, xi::A),
    ("B", 3, 0x02, xi::B),
    ("X", 3, 0x04, xi::X),
    ("Y", 3, 0x08, xi::Y),
    ("LB", 3, 0x10, xi::LB),
    ("RB", 3, 0x20, xi::RB),
    ("L3", 3, 0x40, xi::L3),
    ("R3", 3, 0x80, xi::R3),
    ("Start", 4, 0x01, xi::START),
    ("Back", 17, 0x02, xi::BACK),
    ("Guide", 17, 0x04, xi::GUIDE), // the NVIDIA button; Home (0x01) is Guide too
];

/// Neutral 18-byte report with one byte modified.
pub fn with_byte(offset: usize, value: u8) -> Vec<u8> {
    let mut r = R::default().bytes();
    r[offset] = value;
    r
}
