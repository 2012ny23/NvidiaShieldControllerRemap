//! SHIELD (v01.04, "Thunderstrike") host-command protocol: rumble, battery and charger.
//!
//! Verification status: the request/response framing below was cross-checked against two
//! independent open-source implementations:
//!
//! * SDL `src/joystick/hidapi/SDL_hidapi_shield.c` (zlib licence), and
//! * Linux `drivers/hid/hid-nvidia-shield.c` (GPL-2.0, written by an NVIDIA engineer).
//!
//! Only facts on which **both agree** are used for features that are enabled by the user:
//!
//! * Requests are 33-byte output reports with report ID `0x04`; responses arrive as input
//!   reports with ID `0x03` and echo the command byte at offset 1.
//! * Rumble (haptics) is command `0x39` (57) with payload `[0x01 (update/enable), left, right]`.
//!   Motor amplitudes range 0–32 (kernel: "range from 0 to 32 inclusively"; SDL uses ≤ 31).
//! * Battery is command `0x07`, charger is command `0x3A` (58).
//!
//! Battery payload **disagreement**: SDL reads report byte 5 as a 0–5 level (×20 %), while the
//! kernel driver documents byte 5 as reserved and reads a percentage at report byte 14. Because
//! the two disagree and neither was verified on hardware by this project, battery information
//! is only shown as "experimental" in status output, with both interpretations.
//!
//! The 2015 controller (v01.03) has no host commands. Its only output report is ID `0x01`, 7 bytes:
//! left and right motor as unsigned 16-bit LE, then two zero bytes. SDL and Syniurge's
//! ShieldControllerWinDriver agree on this.
//!
//! macOS: SDL notes that sending output reports to this controller on macOS hangs for several
//! seconds, so the macOS backend never sends commands.

use crate::ids::Model;

/// Report ID of host-command requests (output reports).
pub const REPORT_ID_COMMAND_REQUEST: u8 = 0x04;
/// Report ID of host-command responses (input reports).
pub const REPORT_ID_COMMAND_RESPONSE: u8 = 0x03;
/// Total size of request/response reports including the report ID.
pub const COMMAND_REPORT_LEN: usize = 33;

pub const CMD_FIRMWARE_VERSION: u8 = 0x01;
pub const CMD_LED: u8 = 0x06;
pub const CMD_BATTERY: u8 = 0x07;
pub const CMD_BOARD_INFO: u8 = 0x10;
pub const CMD_HAPTICS: u8 = 0x39;
pub const CMD_CHARGER: u8 = 0x3A;

/// Report ID and total size of the 2015 controller's rumble output report.
pub const REPORT_ID_RUMBLE_2015: u8 = 0x01;
pub const RUMBLE_2015_REPORT_LEN: usize = 7;

/// Size of the largest output report sent to a controller model.
pub fn output_report_len(model: Model) -> usize {
    match model {
        Model::Shield2015 => RUMBLE_2015_REPORT_LEN,
        Model::Shield2017 => COMMAND_REPORT_LEN,
    }
}

/// Builds the rumble report for a controller model. Amplitudes are in the model's own units
/// (see [`motor_max`]).
pub fn rumble_report(model: Model, left: u16, right: u16) -> Vec<u8> {
    match model {
        Model::Shield2015 => {
            let mut r = vec![0u8; RUMBLE_2015_REPORT_LEN];
            r[0] = REPORT_ID_RUMBLE_2015;
            r[1..3].copy_from_slice(&left.to_le_bytes());
            r[3..5].copy_from_slice(&right.to_le_bytes());
            r
        }
        Model::Shield2017 => {
            let clamp = |v: u16| v.min(MOTOR_MAX as u16) as u8;
            haptics_request(clamp(left), clamp(right)).to_vec()
        }
    }
}

/// Largest motor amplitude of a controller model.
pub fn motor_max(model: Model) -> u16 {
    match model {
        Model::Shield2015 => u16::MAX,
        Model::Shield2017 => MOTOR_MAX as u16,
    }
}

/// Maximum motor amplitude accepted by the 2017 controller.
pub const MOTOR_MAX: u8 = 32;

/// A parsed host-command response (report ID 0x03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandResponse {
    pub command: u8,
    pub sequence: u8,
    /// Report bytes 3..33.
    pub payload: [u8; COMMAND_REPORT_LEN - 3],
    /// Number of payload bytes actually received.
    pub payload_len: usize,
}

/// Builds a request with an empty payload.
pub fn simple_request(command: u8) -> [u8; COMMAND_REPORT_LEN] {
    let mut r = [0u8; COMMAND_REPORT_LEN];
    r[0] = REPORT_ID_COMMAND_REQUEST;
    r[1] = command;
    r
}

/// Builds a haptics request. Amplitudes are clamped to 0–32.
pub fn haptics_request(left: u8, right: u8) -> [u8; COMMAND_REPORT_LEN] {
    let mut r = simple_request(CMD_HAPTICS);
    r[3] = 0x01; // update / enable
    r[4] = left.min(MOTOR_MAX);
    r[5] = right.min(MOTOR_MAX);
    r
}

/// Converts a 16-bit rumble magnitude (Linux force-feedback, SDL) to a motor amplitude.
pub fn motor_amplitude(model: Model, magnitude: u16, strength: f64) -> u16 {
    let s = if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 1.0 };
    ((magnitude as f64 / 65535.0) * s * motor_max(model) as f64).round() as u16
}

/// [`motor_amplitude`] for the 2017 controller.
pub fn motor_from_u16(magnitude: u16, strength: f64) -> u8 {
    motor_amplitude(Model::Shield2017, magnitude, strength) as u8
}

/// Converts an 8-bit XInput motor value (ViGEm notifications) to a motor amplitude.
pub fn motor_from_u8(value: u8, strength: f64) -> u8 {
    motor_from_u16((value as u16) * 257, strength)
}

/// Battery information, experimental (see module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatteryInfo {
    /// Kernel-driver interpretation: percent at report byte 14 (payload offset 11).
    pub percent_kernel_layout: Option<u8>,
    /// SDL interpretation: level 0–5 at report byte 5 (payload offset 2), shown ×20 %.
    pub level_sdl_layout: Option<u8>,
}

/// Charger information (both sources agree byte 3 = connected).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChargerInfo {
    pub connected: bool,
    /// Kernel layout: byte 4 = type (0 none, 1 trickle, 2 normal).
    pub charge_type: u8,
    /// Kernel layout: byte 5 = state (0 unknown, 1 disabled, 2 charging, 3 full, 8 failed).
    pub state: u8,
}

pub fn parse_battery(resp: &CommandResponse) -> Option<BatteryInfo> {
    if resp.command != CMD_BATTERY {
        return None;
    }
    let percent = (resp.payload_len > 11).then(|| resp.payload[11]).filter(|p| *p <= 100);
    let level = (resp.payload_len > 2).then(|| resp.payload[2]).filter(|l| *l <= 5);
    Some(BatteryInfo { percent_kernel_layout: percent, level_sdl_layout: level })
}

pub fn parse_charger(resp: &CommandResponse) -> Option<ChargerInfo> {
    if resp.command != CMD_CHARGER || resp.payload_len < 1 {
        return None;
    }
    Some(ChargerInfo {
        connected: resp.payload[0] != 0,
        charge_type: if resp.payload_len > 1 { resp.payload[1] } else { 0 },
        state: if resp.payload_len > 2 { resp.payload[2] } else { 0 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::{parse_report, ParsedReport};

    #[test]
    fn haptics_layout_matches_sdl_and_kernel() {
        let r = haptics_request(10, 40);
        assert_eq!(r.len(), 33);
        assert_eq!(&r[..6], &[0x04, 0x39, 0x00, 0x01, 10, 32]);
        assert!(r[6..].iter().all(|b| *b == 0));
    }

    #[test]
    fn rumble_2015_layout_matches_sdl() {
        assert_eq!(rumble_report(Model::Shield2015, 0x1234, 0xABCD), [0x01, 0x34, 0x12, 0xCD, 0xAB, 0, 0]);
        assert_eq!(rumble_report(Model::Shield2017, 10, 40), haptics_request(10, 32));
        assert_eq!(motor_amplitude(Model::Shield2015, 65535, 1.0), 65535);
        assert_eq!(motor_amplitude(Model::Shield2015, 65535, 0.5), 32768);
        for m in [Model::Shield2015, Model::Shield2017] {
            assert_eq!(rumble_report(m, 1, 1).len(), output_report_len(m));
        }
    }

    #[test]
    fn motor_scaling() {
        assert_eq!(motor_from_u16(0, 1.0), 0);
        assert_eq!(motor_from_u16(65535, 1.0), 32);
        assert_eq!(motor_from_u16(65535, 0.5), 16);
        assert_eq!(motor_from_u8(255, 1.0), 32);
        assert_eq!(motor_from_u8(128, 1.0), 16);
        assert_eq!(motor_from_u16(65535, f64::NAN), 32);
    }

    #[test]
    fn response_roundtrip_through_report_parser() {
        let mut r = [0u8; 33];
        r[0] = REPORT_ID_COMMAND_RESPONSE;
        r[1] = CMD_BATTERY;
        r[5] = 4; // SDL layout level
        r[14] = 77; // kernel layout percent
        let ParsedReport::CommandResponse(resp) = parse_report(&r).unwrap() else { panic!() };
        let b = parse_battery(&resp).unwrap();
        assert_eq!(b.level_sdl_layout, Some(4));
        assert_eq!(b.percent_kernel_layout, Some(77));
        assert!(parse_charger(&resp).is_none());

        r[1] = CMD_CHARGER;
        r[3] = 1;
        r[4] = 2;
        r[5] = 2;
        let ParsedReport::CommandResponse(resp) = parse_report(&r).unwrap() else { panic!() };
        assert_eq!(parse_charger(&resp), Some(ChargerInfo { connected: true, charge_type: 2, state: 2 }));
    }

    #[test]
    fn implausible_battery_values_are_dropped() {
        let mut resp = CommandResponse { command: CMD_BATTERY, sequence: 0, payload: [0xFF; 30], payload_len: 30 };
        let b = parse_battery(&resp).unwrap();
        assert_eq!(b, BatteryInfo::default());
        resp.payload_len = 1;
        assert_eq!(parse_battery(&resp).unwrap(), BatteryInfo::default());
    }
}
