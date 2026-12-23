//! The verified SHIELD (v01.04) → Xbox mapping.
//!
//! This is the single place where the mapping is defined; every OS backend consumes the
//! resulting [`XboxState`]. The tables below are the authoritative mapping from the
//! range-fixed v4 implementation and must not be changed while refactoring.
//!
//! | Xbox      | Byte | Mask |      | Xbox  | Source                          |
//! |-----------|------|------|------|-------|---------------------------------|
//! | A         | 3    | 0x01 |      | LX    | 9–10 u16                        |
//! | B         | 3    | 0x02 |      | LY    | 11–12 u16, inverted             |
//! | X         | 3    | 0x04 |      | RX    | 13–14 u16                       |
//! | Y         | 3    | 0x08 |      | RY    | 15–16 u16, inverted             |
//! | LB        | 3    | 0x10 |      | LT    | 5–6 u16 (unsigned)              |
//! | RB        | 3    | 0x20 |      | RT    | 7–8 u16 (unsigned)              |
//! | L3        | 3    | 0x40 |      | D-pad | byte 2 hat                      |
//! | R3        | 3    | 0x80 |
//! | Start     | 4    | 0x01 |
//! | Back      | 17   | 0x02 |
//! | Guide     | 17   | 0x04 |  (NVIDIA button; the specification calls it Home)
//! | Guide     | 17   | 0x01 |  (Home button; added later, see docs/controller-protocol.md)

use crate::config::{Config, TriggerSource};
use crate::dpad::hat_to_buttons;
use crate::report::RawState;
use crate::stick::{self, StickParams};
use crate::trigger::TriggerProfile;
use crate::xbox::{buttons as xb, XboxState};

/// (byte-3 bit mask, Xbox button) pairs.
pub const MAIN_BUTTONS: [(u8, u16); 8] = [
    (0x01, xb::A),
    (0x02, xb::B),
    (0x04, xb::X),
    (0x08, xb::Y),
    (0x10, xb::LEFT_SHOULDER),
    (0x20, xb::RIGHT_SHOULDER),
    (0x40, xb::LEFT_THUMB),
    (0x80, xb::RIGHT_THUMB),
];
/// Byte 4, bit 0: Start / Menu / Play.
pub const START_MASK: u8 = 0x01;
/// Byte 17, bit 0: Home → Guide.
pub const HOME_MASK: u8 = 0x01;
/// Byte 17, bit 1: Back / View.
pub const BACK_MASK: u8 = 0x02;
/// Byte 17, bit 2: NVIDIA logo button → Guide unless `nvidia_button_as_guide` is off.
pub const NVIDIA_MASK: u8 = 0x04;

/// Converts raw states into Xbox states according to a configuration.
#[derive(Debug, Clone)]
pub struct Mapper {
    pub left: StickParams,
    pub right: StickParams,
    pub triggers: TriggerProfile,
    pub trigger_source: TriggerSource,
    pub nvidia_button_as_guide: bool,
    pub swap_sticks: bool,
}

impl Default for Mapper {
    fn default() -> Self {
        Mapper::from_config(&Config::default())
    }
}

impl Mapper {
    pub fn from_config(cfg: &Config) -> Mapper {
        Mapper {
            left: cfg.left_stick(),
            right: cfg.right_stick(),
            triggers: cfg.trigger_profile().unwrap_or(TriggerProfile::LINEAR),
            trigger_source: cfg.triggers.source,
            nvidia_button_as_guide: cfg.buttons.nvidia_button_as_guide,
            swap_sticks: cfg.sticks.swap,
        }
    }

    /// Maps the digital inputs only.
    #[inline]
    pub fn buttons(&self, raw: &RawState) -> u16 {
        let mut b = 0u16;
        for (mask, button) in MAIN_BUTTONS {
            if raw.buttons_main & mask != 0 {
                b |= button;
            }
        }
        if raw.buttons_start & START_MASK != 0 {
            b |= xb::START;
        }
        if raw.buttons_system & BACK_MASK != 0 {
            b |= xb::BACK;
        }
        if raw.buttons_system & HOME_MASK != 0 {
            b |= xb::GUIDE;
        }
        if self.nvidia_button_as_guide && raw.buttons_system & NVIDIA_MASK != 0 {
            b |= xb::GUIDE;
        }
        b | hat_to_buttons(raw.hat)
    }

    /// Raw trigger values according to the configured source.
    #[inline]
    pub fn raw_triggers(&self, raw: &RawState) -> (u16, u16) {
        match self.trigger_source {
            TriggerSource::Bytes5To8 => (raw.lt, raw.rt),
            // Fall back to the verified bytes when the report is too short for 19–22.
            TriggerSource::Bytes19To22 => (raw.alt_lt.unwrap_or(raw.lt), raw.alt_rt.unwrap_or(raw.rt)),
        }
    }

    /// Full mapping.
    pub fn map(&self, raw: &RawState) -> XboxState {
        // Each stick keeps its own deadzone and centre when they are swapped.
        let mut left = stick::process(raw.lx, raw.ly, &self.left);
        let mut right = stick::process(raw.rx, raw.ry, &self.right);
        if self.swap_sticks {
            std::mem::swap(&mut left, &mut right);
        }
        let ((lx, ly), (rx, ry)) = (left, right);
        let (lt_raw, rt_raw) = self.raw_triggers(raw);
        let (lt, lt_fine) = self.triggers.apply(lt_raw);
        let (rt, rt_fine) = self.triggers.apply(rt_raw);
        XboxState {
            buttons: self.buttons(raw),
            left_trigger: lt,
            right_trigger: rt,
            left_trigger_fine: lt_fine,
            right_trigger_fine: rt_fine,
            lx,
            ly,
            rx,
            ry,
        }
    }
}
