//! Xbox-compatible output state, in XInput conventions.
//!
//! * Buttons use the XInput/XUSB `wButtons` bit layout (identical on every backend so the
//!   mapping is defined exactly once).
//! * Sticks are signed 16-bit, **Y positive = up** (XInput convention). Backends that use the
//!   Linux evdev or HID convention (Y positive = down) convert at the edge.
//! * Triggers are provided both as 8-bit (XInput) and as full-resolution 16-bit values.

/// XInput `wButtons` bit masks.
pub mod buttons {
    pub const DPAD_UP: u16 = 0x0001;
    pub const DPAD_DOWN: u16 = 0x0002;
    pub const DPAD_LEFT: u16 = 0x0004;
    pub const DPAD_RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LEFT_THUMB: u16 = 0x0040;
    pub const RIGHT_THUMB: u16 = 0x0080;
    pub const LEFT_SHOULDER: u16 = 0x0100;
    pub const RIGHT_SHOULDER: u16 = 0x0200;
    pub const GUIDE: u16 = 0x0400;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;

    /// All defined bits.
    pub const ALL: u16 = DPAD_UP
        | DPAD_DOWN
        | DPAD_LEFT
        | DPAD_RIGHT
        | START
        | BACK
        | LEFT_THUMB
        | RIGHT_THUMB
        | LEFT_SHOULDER
        | RIGHT_SHOULDER
        | GUIDE
        | A
        | B
        | X
        | Y;

    /// Human readable names, for diagnostics.
    pub const NAMES: [(u16, &str); 15] = [
        (A, "A"),
        (B, "B"),
        (X, "X"),
        (Y, "Y"),
        (LEFT_SHOULDER, "LB"),
        (RIGHT_SHOULDER, "RB"),
        (LEFT_THUMB, "L3"),
        (RIGHT_THUMB, "R3"),
        (START, "Start"),
        (BACK, "Back"),
        (GUIDE, "Guide"),
        (DPAD_UP, "Up"),
        (DPAD_DOWN, "Down"),
        (DPAD_LEFT, "Left"),
        (DPAD_RIGHT, "Right"),
    ];
}

/// Complete state of one virtual Xbox-compatible controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct XboxState {
    /// XInput button bits, see [`buttons`].
    pub buttons: u16,
    /// Left trigger, 0–255.
    pub left_trigger: u8,
    /// Right trigger, 0–255.
    pub right_trigger: u8,
    /// Left trigger at full resolution, 0–65535 (same curve as `left_trigger`).
    pub left_trigger_fine: u16,
    /// Right trigger at full resolution, 0–65535.
    pub right_trigger_fine: u16,
    /// Left stick X, −32768…32767, positive = right.
    pub lx: i16,
    /// Left stick Y, −32768…32767, positive = up.
    pub ly: i16,
    /// Right stick X.
    pub rx: i16,
    /// Right stick Y, positive = up.
    pub ry: i16,
}

impl XboxState {
    /// Everything released and centred. Sent before a virtual controller is removed so no input
    /// can remain "stuck" in a game.
    pub const NEUTRAL: XboxState = XboxState {
        buttons: 0,
        left_trigger: 0,
        right_trigger: 0,
        left_trigger_fine: 0,
        right_trigger_fine: 0,
        lx: 0,
        ly: 0,
        rx: 0,
        ry: 0,
    };

    #[inline]
    pub fn pressed(&self, mask: u16) -> bool {
        self.buttons & mask == mask
    }

    /// D-pad as (x, y) with x: −1 left / +1 right, y: −1 down / +1 up.
    pub fn dpad_xy(&self) -> (i8, i8) {
        let x = self.pressed(buttons::DPAD_RIGHT) as i8 - self.pressed(buttons::DPAD_LEFT) as i8;
        let y = self.pressed(buttons::DPAD_UP) as i8 - self.pressed(buttons::DPAD_DOWN) as i8;
        (x, y)
    }

    /// Space separated list of pressed button names (diagnostics).
    pub fn pressed_names(&self) -> String {
        let names: Vec<&str> = buttons::NAMES.iter().filter(|(m, _)| self.pressed(*m)).map(|(_, n)| *n).collect();
        if names.is_empty() {
            "-".to_string()
        } else {
            names.join(" ")
        }
    }
}

/// Converts an XInput-convention Y value (up positive) to the evdev/HID convention (down
/// positive) exactly like the Linux `xpad` driver does (`~value`, i.e. `-value - 1`), which
/// maps the full range −32768…32767 onto itself without overflow.
#[inline]
pub fn flip_y(value: i16) -> i16 {
    !value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flip_y_is_total_and_involutive() {
        assert_eq!(flip_y(32767), -32768);
        assert_eq!(flip_y(-32768), 32767);
        assert_eq!(flip_y(0), -1);
        for v in [-32768i16, -1, 0, 1, 1234, 32767] {
            assert_eq!(flip_y(flip_y(v)), v);
        }
    }

    #[test]
    fn button_bits_are_unique() {
        let mut seen = 0u16;
        for (mask, _) in buttons::NAMES {
            assert_eq!(mask.count_ones(), 1);
            assert_eq!(seen & mask, 0);
            seen |= mask;
        }
        assert_eq!(seen, buttons::ALL);
    }
}
