//! Input event codes (linux/input-event-codes.h) and the Xbox 360 pad profile.
//!
//! The virtual device replicates the kernel `xpad` driver's Xbox 360 wired pad exactly:
//! identical key and axis codes, ranges and the Y-axis convention. Many games and SDL's
//! controller database identify mappings by the *order* of codes, so matching xpad is what
//! makes "works without configuration" true.

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;
pub const EV_FF: u16 = 0x15;
pub const EV_UINPUT: u16 = 0x0101;
pub const SYN_REPORT: u16 = 0;

pub const UI_FF_UPLOAD: u16 = 1;
pub const UI_FF_ERASE: u16 = 2;

pub const FF_RUMBLE: u16 = 0x50;
pub const FF_GAIN: u16 = 0x60;

pub const BUS_USB: u16 = 0x03;

// Buttons as used by xpad for the Xbox 360 pad. Note xpad's historic use of BTN_X (=0x133)
// for the X button and BTN_Y (=0x134) for the Y button.
pub const BTN_A: u16 = 0x130;
pub const BTN_B: u16 = 0x131;
pub const BTN_X: u16 = 0x133;
pub const BTN_Y: u16 = 0x134;
pub const BTN_TL: u16 = 0x136;
pub const BTN_TR: u16 = 0x137;
pub const BTN_SELECT: u16 = 0x13a;
pub const BTN_START: u16 = 0x13b;
pub const BTN_MODE: u16 = 0x13c;
pub const BTN_THUMBL: u16 = 0x13d;
pub const BTN_THUMBR: u16 = 0x13e;

pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_Z: u16 = 0x02;
pub const ABS_RX: u16 = 0x03;
pub const ABS_RY: u16 = 0x04;
pub const ABS_RZ: u16 = 0x05;
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;

/// Identity of the virtual pad: Microsoft Xbox 360 wired controller IDs, as used by xpad
/// (`bcdDevice` 0x0114 is the common revision present in SDL's controller database). The
/// device *name* identifies it as a NvidiaShieldControllerRemap virtual device.
pub const VIRTUAL_VENDOR: u16 = 0x045e;
pub const VIRTUAL_PRODUCT: u16 = 0x028e;
pub const VIRTUAL_VERSION: u16 = 0x0114;

use nvidiashieldcontrollerremap_core::xbox::buttons as xb;

/// (XInput mask, evdev key code) in xpad's registration order.
pub const BUTTON_MAP: [(u16, u16); 11] = [
    (xb::A, BTN_A),
    (xb::B, BTN_B),
    (xb::X, BTN_X),
    (xb::Y, BTN_Y),
    (xb::LEFT_SHOULDER, BTN_TL),
    (xb::RIGHT_SHOULDER, BTN_TR),
    (xb::BACK, BTN_SELECT),
    (xb::START, BTN_START),
    (xb::GUIDE, BTN_MODE),
    (xb::LEFT_THUMB, BTN_THUMBL),
    (xb::RIGHT_THUMB, BTN_THUMBR),
];

/// (code, min, max, fuzz, flat) – xpad's ranges for the Xbox 360 pad.
pub const AXES: [(u16, i32, i32, i32, i32); 8] = [
    (ABS_X, -32768, 32767, 16, 128),
    (ABS_Y, -32768, 32767, 16, 128),
    (ABS_Z, 0, 255, 0, 0),
    (ABS_RX, -32768, 32767, 16, 128),
    (ABS_RY, -32768, 32767, 16, 128),
    (ABS_RZ, 0, 255, 0, 0),
    (ABS_HAT0X, -1, 1, 0, 0),
    (ABS_HAT0Y, -1, 1, 0, 0),
];

/// Converts an [`XboxState`](nvidiashieldcontrollerremap_core::XboxState) into evdev absolute values in
/// xpad convention, in the order of [`AXES`].
pub fn abs_values(s: &nvidiashieldcontrollerremap_core::XboxState) -> [i32; 8] {
    use nvidiashieldcontrollerremap_core::xbox::flip_y;
    let (dx, dy) = s.dpad_xy();
    [
        s.lx as i32,
        flip_y(s.ly) as i32, // xpad: up = negative
        s.left_trigger as i32,
        s.rx as i32,
        flip_y(s.ry) as i32,
        s.right_trigger as i32,
        dx as i32,
        -(dy as i32), // HAT0Y: up = -1
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use nvidiashieldcontrollerremap_core::XboxState;

    #[test]
    fn xpad_conventions() {
        let s = XboxState { ly: 32767, buttons: xb::DPAD_UP | xb::DPAD_LEFT, left_trigger: 255, ..Default::default() };
        let v = abs_values(&s);
        assert_eq!(v[1], -32768, "stick up is negative on evdev");
        assert_eq!(v[2], 255);
        assert_eq!((v[6], v[7]), (-1, -1), "hat up-left");
        let n = abs_values(&XboxState::NEUTRAL);
        assert_eq!(n, [0, -1, 0, 0, -1, 0, 0, 0]);
    }

    #[test]
    fn every_xbox_button_has_a_code_except_dpad() {
        let covered = BUTTON_MAP.iter().fold(0u16, |a, (m, _)| a | m);
        let dpad = xb::DPAD_UP | xb::DPAD_DOWN | xb::DPAD_LEFT | xb::DPAD_RIGHT;
        assert_eq!(covered | dpad, xb::ALL);
        // Codes sorted ascending = SDL button indices b0..b10 of the Xbox 360 mapping.
        let mut codes: Vec<u16> = BUTTON_MAP.iter().map(|(_, c)| *c).collect();
        let orig = codes.clone();
        codes.sort();
        assert_eq!(codes, orig);
    }
}
