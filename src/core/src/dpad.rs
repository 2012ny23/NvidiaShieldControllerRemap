//! D-pad hat switch (report byte 2).
//!
//! | Raw | Direction  |
//! |-----|------------|
//! | 0   | Up         |
//! | 1   | Up-right   |
//! | 2   | Right      |
//! | 3   | Down-right |
//! | 4   | Down       |
//! | 5   | Down-left  |
//! | 6   | Left       |
//! | 7   | Up-left    |
//! | 128 | Neutral (observed) |
//!
//! `0x08`, `0x0F` and `0xFF` are also treated as neutral (as in the previous implementation),
//! and so is **every other value outside 0–7**: an unexpected value releases the D-pad rather
//! than leaving a direction held.

use crate::xbox::buttons;

/// Values explicitly documented as neutral.
pub const NEUTRAL_VALUES: [u8; 4] = [0x80, 0x08, 0x0F, 0xFF];

/// Converts a raw hat value into XInput D-pad button bits.
#[inline]
pub fn hat_to_buttons(hat: u8) -> u16 {
    use buttons::{DPAD_DOWN as D, DPAD_LEFT as L, DPAD_RIGHT as R, DPAD_UP as U};
    match hat {
        0 => U,
        1 => U | R,
        2 => R,
        3 => D | R,
        4 => D,
        5 => D | L,
        6 => L,
        7 => U | L,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox::buttons::*;

    #[test]
    fn all_eight_directions() {
        let expected = [
            DPAD_UP,
            DPAD_UP | DPAD_RIGHT,
            DPAD_RIGHT,
            DPAD_DOWN | DPAD_RIGHT,
            DPAD_DOWN,
            DPAD_DOWN | DPAD_LEFT,
            DPAD_LEFT,
            DPAD_UP | DPAD_LEFT,
        ];
        for (raw, exp) in expected.iter().enumerate() {
            assert_eq!(hat_to_buttons(raw as u8), *exp, "hat {raw}");
        }
    }

    #[test]
    fn neutral_and_invalid_values_release() {
        for v in NEUTRAL_VALUES {
            assert_eq!(hat_to_buttons(v), 0);
        }
        for v in 8u8..=255 {
            assert_eq!(hat_to_buttons(v), 0, "invalid hat {v} must be neutral");
        }
    }

    #[test]
    fn never_opposite_directions() {
        for v in 0u8..=255 {
            let b = hat_to_buttons(v);
            assert!(!(b & DPAD_UP != 0 && b & DPAD_DOWN != 0));
            assert!(!(b & DPAD_LEFT != 0 && b & DPAD_RIGHT != 0));
        }
    }
}
