//! HID representation of an Xbox 360-compatible pad, used by the macOS virtual device.
//!
//! macOS has no XInput. The virtual device created by the macOS backend therefore presents a
//! HID game pad whose 20-byte input report has the same layout as the Xbox 360 wired
//! controller's USB report:
//!
//! ```text
//! 0: 0x00 (message type)   1: 0x14 (length 20)
//! 2-3: buttons, little endian, XInput bit layout
//! 4: LT  5: RT  6-7: LX  8-9: LY  10-11: RX  12-13: RY  14-19: reserved
//! ```
//!
//! The report descriptor below was written for this project from the USB HID Usage Tables.
//! Button usages are assigned so that generic HID consumers (SDL's IOKit backend, browsers'
//! Gamepad API, Steam) enumerate them in the conventional Xbox 360 order
//! (A, B, X, Y, LB, RB, L3, R3, Start, Back, Guide, D-pad). Axes use the HID convention
//! (Y positive = **down**), so the Y values are flipped from XInput convention when encoded.
//!
//! Output report (rumble), Xbox 360 format: `00 08 00 <large> <small> 00 00 00`.

use crate::xbox::{buttons as xb, flip_y, XboxState};

pub const INPUT_REPORT_LEN: usize = 20;
pub const OUTPUT_REPORT_LEN: usize = 8;

/// HID report descriptor (no report IDs). Bit order within bytes 2–3 follows XInput:
/// bit 0 Up, 1 Down, 2 Left, 3 Right, 4 Start, 5 Back, 6 L3, 7 R3,
/// bit 8 LB, 9 RB, 10 Guide, 11 (padding), 12 A, 13 B, 14 X, 15 Y.
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,        // Usage Page (Generic Desktop)
    0x09, 0x05,        // Usage (Game Pad)
    0xA1, 0x01,        // Collection (Application)
    //   bytes 0-1: constant header (type, length)
    0x75, 0x08,        //   Report Size (8)
    0x95, 0x02,        //   Report Count (2)
    0x81, 0x01,        //   Input (Constant)
    //   byte 2: Up, Down, Left, Right -> buttons 12..15
    0x05, 0x09,        //   Usage Page (Button)
    0x15, 0x00,        //   Logical Minimum (0)
    0x25, 0x01,        //   Logical Maximum (1)
    0x75, 0x01,        //   Report Size (1)
    0x95, 0x04,        //   Report Count (4)
    0x19, 0x0C,        //   Usage Minimum (Button 12)
    0x29, 0x0F,        //   Usage Maximum (Button 15)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)
    //   Start, Back, L3, R3 -> buttons 9, 10, 7, 8
    0x95, 0x04,        //   Report Count (4)
    0x09, 0x09,        //   Usage (Button 9)
    0x09, 0x0A,        //   Usage (Button 10)
    0x09, 0x07,        //   Usage (Button 7)
    0x09, 0x08,        //   Usage (Button 8)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)
    //   byte 3: LB, RB, Guide -> buttons 5, 6, 11; then 1 padding bit
    0x95, 0x03,        //   Report Count (3)
    0x09, 0x05,        //   Usage (Button 5)
    0x09, 0x06,        //   Usage (Button 6)
    0x09, 0x0B,        //   Usage (Button 11)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)
    0x95, 0x01,        //   Report Count (1)
    0x81, 0x01,        //   Input (Constant)
    //   A, B, X, Y -> buttons 1..4
    0x95, 0x04,        //   Report Count (4)
    0x19, 0x01,        //   Usage Minimum (Button 1)
    0x29, 0x04,        //   Usage Maximum (Button 4)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)
    //   bytes 4-5: triggers Z / Rz, 0..255
    0x05, 0x01,        //   Usage Page (Generic Desktop)
    0x15, 0x00,        //   Logical Minimum (0)
    0x26, 0xFF, 0x00,  //   Logical Maximum (255)
    0x75, 0x08,        //   Report Size (8)
    0x95, 0x02,        //   Report Count (2)
    0x09, 0x32,        //   Usage (Z)
    0x09, 0x35,        //   Usage (Rz)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)
    //   bytes 6-13: X, Y, Rx, Ry, signed 16-bit
    0x16, 0x00, 0x80,  //   Logical Minimum (-32768)
    0x26, 0xFF, 0x7F,  //   Logical Maximum (32767)
    0x75, 0x10,        //   Report Size (16)
    0x95, 0x04,        //   Report Count (4)
    0x09, 0x30,        //   Usage (X)
    0x09, 0x31,        //   Usage (Y)
    0x09, 0x33,        //   Usage (Rx)
    0x09, 0x34,        //   Usage (Ry)
    0x81, 0x02,        //   Input (Data, Variable, Absolute)
    //   bytes 14-19: reserved
    0x75, 0x08,        //   Report Size (8)
    0x95, 0x06,        //   Report Count (6)
    0x81, 0x01,        //   Input (Constant)
    //   output: 8-byte rumble report (vendor defined)
    0x06, 0x00, 0xFF,  //   Usage Page (Vendor Defined 0xFF00)
    0x09, 0x01,        //   Usage (0x01)
    0x15, 0x00,        //   Logical Minimum (0)
    0x26, 0xFF, 0x00,  //   Logical Maximum (255)
    0x75, 0x08,        //   Report Size (8)
    0x95, 0x08,        //   Report Count (8)
    0x91, 0x02,        //   Output (Data, Variable, Absolute)
    0xC0,              // End Collection
];

/// Encodes an [`XboxState`] as a 20-byte input report.
pub fn encode_input(state: &XboxState) -> [u8; INPUT_REPORT_LEN] {
    let mut r = [0u8; INPUT_REPORT_LEN];
    r[0] = 0x00;
    r[1] = INPUT_REPORT_LEN as u8;
    // Bit 11 is padding in the descriptor; XInput never sets it.
    let b = state.buttons & xb::ALL;
    r[2..4].copy_from_slice(&b.to_le_bytes());
    r[4] = state.left_trigger;
    r[5] = state.right_trigger;
    r[6..8].copy_from_slice(&state.lx.to_le_bytes());
    r[8..10].copy_from_slice(&flip_y(state.ly).to_le_bytes());
    r[10..12].copy_from_slice(&state.rx.to_le_bytes());
    r[12..14].copy_from_slice(&flip_y(state.ry).to_le_bytes());
    r
}

/// Parses an Xbox 360-format rumble output report → (large, small) 8-bit motor values.
pub fn parse_rumble_output(report: &[u8]) -> Option<(u8, u8)> {
    // Some stacks prepend a zero report ID for descriptors without report IDs.
    let r = if report.len() == OUTPUT_REPORT_LEN + 1 && report[0] == 0 { &report[1..] } else { report };
    if r.len() >= 5 && r[0] == 0x00 && r[1] == 0x08 {
        Some((r[3], r[4]))
    } else {
        None
    }
}

/// Total number of input bits declared by [`REPORT_DESCRIPTOR`] (for self-checks).
pub fn descriptor_input_bits() -> usize {
    let d = REPORT_DESCRIPTOR;
    let (mut size, mut count, mut bits, mut i) = (0usize, 0usize, 0usize, 0usize);
    while i < d.len() {
        let prefix = d[i];
        let len = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        let data = d.get(i + 1..i + 1 + len).unwrap_or(&[]);
        let val = data.iter().rev().fold(0usize, |a, b| (a << 8) | *b as usize);
        match prefix & 0xFC {
            0x74 => size = val,
            0x94 => count = val,
            0x80 => bits += size * count,
            _ => {}
        }
        i += 1 + len;
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_declares_exactly_20_bytes() {
        assert_eq!(descriptor_input_bits(), INPUT_REPORT_LEN * 8);
    }

    #[test]
    fn encoding() {
        let s = XboxState {
            buttons: xb::A | xb::DPAD_UP | xb::GUIDE,
            left_trigger: 10,
            right_trigger: 255,
            lx: -32768,
            ly: 32767,
            rx: 1,
            ry: -1,
            ..Default::default()
        };
        let r = encode_input(&s);
        assert_eq!(&r[..2], &[0x00, 0x14]);
        assert_eq!(u16::from_le_bytes([r[2], r[3]]), xb::A | xb::DPAD_UP | xb::GUIDE);
        assert_eq!((r[4], r[5]), (10, 255));
        assert_eq!(i16::from_le_bytes([r[6], r[7]]), -32768);
        assert_eq!(i16::from_le_bytes([r[8], r[9]]), -32768, "up is negative in HID convention");
        assert_eq!(i16::from_le_bytes([r[12], r[13]]), 0);
        assert_eq!(&r[14..], &[0; 6]);
    }

    /// Decodes a report the way SDL's HIDAPI Xbox 360 driver does on macOS for a device it
    /// treats as a Steam virtual gamepad (045e:028e, version 0) — see
    /// `HIDAPI_DriverXbox360_HandleStatePacket` in SDL `src/joystick/hidapi/SDL_hidapi_xbox360.c`
    /// (no Y inversion on that path). Returns (name, pressed) pairs plus axes.
    fn sdl_macos_decode(d: &[u8; INPUT_REPORT_LEN]) -> (Vec<&'static str>, [i32; 6]) {
        let bits: [(usize, u8, &str); 15] = [
            (2, 0x01, "dpad_up"),
            (2, 0x02, "dpad_down"),
            (2, 0x04, "dpad_left"),
            (2, 0x08, "dpad_right"),
            (2, 0x10, "start"),
            (2, 0x20, "back"),
            (2, 0x40, "left_stick"),
            (2, 0x80, "right_stick"),
            (3, 0x01, "left_shoulder"),
            (3, 0x02, "right_shoulder"),
            (3, 0x04, "guide"),
            (3, 0x10, "south"),
            (3, 0x20, "east"),
            (3, 0x40, "west"),
            (3, 0x80, "north"),
        ];
        let pressed = bits.iter().filter(|(i, m, _)| d[*i] & m != 0).map(|(_, _, n)| *n).collect();
        let ax = |i: usize| i16::from_le_bytes([d[i], d[i + 1]]) as i32;
        let axes = [d[4] as i32 * 257 - 32768, d[5] as i32 * 257 - 32768, ax(6), ax(8), ax(10), ax(12)];
        (pressed, axes)
    }

    #[test]
    fn sdl_on_macos_reads_every_button_and_axis_correctly() {
        let cases: [(u16, &str); 15] = [
            (xb::A, "south"),
            (xb::B, "east"),
            (xb::X, "west"),
            (xb::Y, "north"),
            (xb::LEFT_SHOULDER, "left_shoulder"),
            (xb::RIGHT_SHOULDER, "right_shoulder"),
            (xb::BACK, "back"),
            (xb::START, "start"),
            (xb::GUIDE, "guide"),
            (xb::LEFT_THUMB, "left_stick"),
            (xb::RIGHT_THUMB, "right_stick"),
            (xb::DPAD_UP, "dpad_up"),
            (xb::DPAD_DOWN, "dpad_down"),
            (xb::DPAD_LEFT, "dpad_left"),
            (xb::DPAD_RIGHT, "dpad_right"),
        ];
        for (mask, name) in cases {
            let (pressed, _) = sdl_macos_decode(&encode_input(&XboxState { buttons: mask, ..Default::default() }));
            assert_eq!(pressed, vec![name], "button mask {mask:#06x}");
        }
        // SDL gamepad convention: stick up = negative, triggers −32768 (released)…32767 (full).
        let s = XboxState { left_trigger: 255, ly: 32767, ry: -32768, lx: 1234, rx: -5, ..Default::default() };
        let (_, a) = sdl_macos_decode(&encode_input(&s));
        assert_eq!(a, [32767, -32768, 1234, -32768, -5, 32767]);
        let (_, a) = sdl_macos_decode(&encode_input(&XboxState::NEUTRAL));
        assert_eq!(a[0], -32768, "released trigger");
    }

    #[test]
    fn rumble_output() {
        assert_eq!(parse_rumble_output(&[0, 8, 0, 200, 100, 0, 0, 0]), Some((200, 100)));
        assert_eq!(parse_rumble_output(&[0, 0, 8, 0, 200, 100, 0, 0, 0]), Some((200, 100)));
        assert_eq!(parse_rumble_output(&[1, 3, 0]), None);
    }
}
