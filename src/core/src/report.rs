//! Raw HID input report parsing for the SHIELD controllers.
//!
//! # 2017 controller (v01.04)
//!
//! Byte offsets are zero-indexed **including** the report ID byte, exactly as delivered by
//! hidapi on Windows, by `read()` on a Linux hidraw node and by IOKit input-report callbacks.
//!
//! | Offset | Meaning                                   | Encoding                     |
//! |--------|-------------------------------------------|------------------------------|
//! | 0      | Report ID, `0x01` for controller state    |                              |
//! | 1      | Changing counter – **not** input          | ignored                      |
//! | 2      | D-pad hat (0–7, 128 = neutral)            | u8                           |
//! | 3      | A B X Y LB RB L3 R3 (bits 0–7)            | bitfield                     |
//! | 4      | Start (bit 0)                             | bitfield                     |
//! | 5–6    | Left trigger                              | **unsigned** 16-bit LE       |
//! | 7–8    | Right trigger                             | **unsigned** 16-bit LE       |
//! | 9–10   | Left stick X                              | unsigned 16-bit LE, centre 32768 |
//! | 11–12  | Left stick Y                              | unsigned 16-bit LE           |
//! | 13–14  | Right stick X                             | unsigned 16-bit LE           |
//! | 15–16  | Right stick Y                             | unsigned 16-bit LE           |
//! | 17     | NVIDIA (bit 0), Back (bit 1), Home (bit 2)| bitfield                     |
//! | 19–22  | Second trigger pair read by SDL (optional, diagnostic only) | unsigned 16-bit LE |
//!
//! The triggers are decoded as unsigned values directly from the bytes, so the historical
//! signed-integer wrap (65535 read as −1 ⇒ "released") cannot occur.
//!
//! # 2015 controller (v01.03)
//!
//! | Offset | Meaning                                                             |
//! |--------|---------------------------------------------------------------------|
//! | 0      | Report ID, `0x01`                                                   |
//! | 1      | A B X Y LB RB L3 R3 (bits 0–7)                                      |
//! | 2      | Start 0x02, Volume+ 0x08, Volume− 0x10, NVIDIA 0x20, Back 0x40, Home 0x80 |
//! | 3      | D-pad hat (0–7, anything else = neutral)                            |
//! | 4–11   | Left stick X, Y, right stick X, Y (unsigned 16-bit LE)              |
//! | 12–15  | Left, right trigger (unsigned 16-bit LE)                            |
//!
//! Sources: SDL's driver and the report descriptor documented by Syniurge's
//! ShieldControllerWinDriver, which agree. The state is translated into the 2017 bit positions
//! of [`RawState`], so the mapping itself stays in one place ([`crate::mapping`]). The volume
//! buttons and the touchpad (report `0x02`) have no Xbox equivalent and are not mapped.

use crate::ids::Model;
use crate::mapping::{BACK_MASK, HOME_MASK, NVIDIA_MASK, START_MASK};
use crate::protocol::{CommandResponse, COMMAND_REPORT_LEN, REPORT_ID_COMMAND_RESPONSE};

/// Report ID of the controller state input report.
pub const REPORT_ID_STATE: u8 = 0x01;
/// Length (including report ID) of the 2015 controller's state report.
pub const MIN_STATE_REPORT_LEN_2015: usize = 16;
/// Minimum length (including report ID) required for the 2017 controller.
pub const MIN_STATE_REPORT_LEN: usize = 18;
/// Length from which the optional second trigger pair (bytes 19–22) is present.
pub const ALT_TRIGGER_REPORT_LEN: usize = 23;
/// Upper bound on report sizes we will look at (defensive; real reports are ≤ 64 bytes).
pub const MAX_REPORT_LEN: usize = 1024;

/// Decoded fields of a state report, still in raw device units. Byte numbers refer to the 2017
/// layout; reports of the 2015 controller are translated to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawState {
    /// Byte 1. Exposed for diagnostics only; never interpreted as input.
    pub counter: u8,
    /// Byte 2, hat switch.
    pub hat: u8,
    /// Byte 3: A, B, X, Y, LB, RB, L3, R3.
    pub buttons_main: u8,
    /// Byte 4: Start (bit 0).
    pub buttons_start: u8,
    /// Bytes 5–6.
    pub lt: u16,
    /// Bytes 7–8.
    pub rt: u16,
    /// Bytes 9–10.
    pub lx: u16,
    /// Bytes 11–12.
    pub ly: u16,
    /// Bytes 13–14.
    pub rx: u16,
    /// Bytes 15–16.
    pub ry: u16,
    /// Byte 17: NVIDIA (bit 0), Back (bit 1), Home (bit 2).
    pub buttons_system: u8,
    /// Bytes 19–20 when the report is at least 23 bytes long (SDL reads triggers here).
    pub alt_lt: Option<u16>,
    /// Bytes 21–22 when the report is at least 23 bytes long.
    pub alt_rt: Option<u16>,
    /// Length of the report this state was decoded from.
    pub len: usize,
}

/// Result of parsing one HID input report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedReport {
    /// A controller state report (ID 0x01).
    State(RawState),
    /// A host-command response (ID 0x03): rumble acknowledgement, battery, charger, …
    CommandResponse(CommandResponse),
    /// A report with another ID; ignored by design.
    Ignored { report_id: u8, len: usize },
}

/// Reasons a report is rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportError {
    /// Zero-length read.
    Empty,
    /// State report shorter than the controller's layout needs.
    TruncatedState { len: usize, min: usize },
    /// Report longer than [`MAX_REPORT_LEN`].
    Oversized { len: usize },
}

impl std::fmt::Display for ReportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReportError::Empty => write!(f, "empty report"),
            ReportError::TruncatedState { len, min } => {
                write!(f, "state report truncated ({len} < {min} bytes)")
            }
            ReportError::Oversized { len } => write!(f, "report oversized ({len} bytes)"),
        }
    }
}

#[inline]
fn le16(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([buf[offset], buf[offset + 1]])
}

/// Minimum state report length for a controller model.
pub fn min_state_report_len(model: Model) -> usize {
    match model {
        Model::Shield2015 => MIN_STATE_REPORT_LEN_2015,
        Model::Shield2017 => MIN_STATE_REPORT_LEN,
    }
}

/// Parses one raw HID input report of the given controller. Never panics, whatever the input.
pub fn parse_report_for(model: Model, buf: &[u8]) -> Result<ParsedReport, ReportError> {
    match model {
        Model::Shield2015 => parse_report_2015(buf),
        Model::Shield2017 => parse_report(buf),
    }
}

fn parse_report_2015(buf: &[u8]) -> Result<ParsedReport, ReportError> {
    if buf.is_empty() {
        return Err(ReportError::Empty);
    }
    if buf.len() > MAX_REPORT_LEN {
        return Err(ReportError::Oversized { len: buf.len() });
    }
    if buf[0] != REPORT_ID_STATE {
        return Ok(ParsedReport::Ignored { report_id: buf[0], len: buf.len() });
    }
    if buf.len() < MIN_STATE_REPORT_LEN_2015 {
        return Err(ReportError::TruncatedState { len: buf.len(), min: MIN_STATE_REPORT_LEN_2015 });
    }
    let bit = |mask: u8, to: u8| if buf[2] & mask != 0 { to } else { 0 };
    Ok(ParsedReport::State(RawState {
        counter: 0,
        hat: buf[3],
        buttons_main: buf[1],
        buttons_start: bit(0x02, START_MASK),
        lt: le16(buf, 12),
        rt: le16(buf, 14),
        lx: le16(buf, 4),
        ly: le16(buf, 6),
        rx: le16(buf, 8),
        ry: le16(buf, 10),
        buttons_system: bit(0x20, NVIDIA_MASK) | bit(0x40, BACK_MASK) | bit(0x80, HOME_MASK),
        alt_lt: None,
        alt_rt: None,
        len: buf.len(),
    }))
}

/// Parses one raw HID input report of the 2017 controller. Never panics, whatever the input.
pub fn parse_report(buf: &[u8]) -> Result<ParsedReport, ReportError> {
    if buf.is_empty() {
        return Err(ReportError::Empty);
    }
    if buf.len() > MAX_REPORT_LEN {
        return Err(ReportError::Oversized { len: buf.len() });
    }
    match buf[0] {
        REPORT_ID_STATE => {
            if buf.len() < MIN_STATE_REPORT_LEN {
                return Err(ReportError::TruncatedState { len: buf.len(), min: MIN_STATE_REPORT_LEN });
            }
            let (alt_lt, alt_rt) = if buf.len() >= ALT_TRIGGER_REPORT_LEN {
                (Some(le16(buf, 19)), Some(le16(buf, 21)))
            } else {
                (None, None)
            };
            Ok(ParsedReport::State(RawState {
                counter: buf[1],
                hat: buf[2],
                buttons_main: buf[3],
                buttons_start: buf[4],
                lt: le16(buf, 5),
                rt: le16(buf, 7),
                lx: le16(buf, 9),
                ly: le16(buf, 11),
                rx: le16(buf, 13),
                ry: le16(buf, 15),
                buttons_system: buf[17],
                alt_lt,
                alt_rt,
                len: buf.len(),
            }))
        }
        REPORT_ID_COMMAND_RESPONSE if buf.len() >= 3 => {
            let mut payload = [0u8; COMMAND_REPORT_LEN - 3];
            let n = (buf.len() - 3).min(payload.len());
            payload[..n].copy_from_slice(&buf[3..3 + n]);
            Ok(ParsedReport::CommandResponse(CommandResponse {
                command: buf[1],
                sequence: buf[2],
                payload,
                payload_len: n,
            }))
        }
        id => Ok(ParsedReport::Ignored { report_id: id, len: buf.len() }),
    }
}

/// Builds a synthetic v01.04 state report (used by tests, the replay tool and diagnostics).
#[allow(clippy::too_many_arguments)]
pub fn build_state_report(
    hat: u8,
    buttons_main: u8,
    buttons_start: u8,
    lt: u16,
    rt: u16,
    lx: u16,
    ly: u16,
    rx: u16,
    ry: u16,
    buttons_system: u8,
) -> [u8; MIN_STATE_REPORT_LEN] {
    let mut r = [0u8; MIN_STATE_REPORT_LEN];
    r[0] = REPORT_ID_STATE;
    r[2] = hat;
    r[3] = buttons_main;
    r[4] = buttons_start;
    r[5..7].copy_from_slice(&lt.to_le_bytes());
    r[7..9].copy_from_slice(&rt.to_le_bytes());
    r[9..11].copy_from_slice(&lx.to_le_bytes());
    r[11..13].copy_from_slice(&ly.to_le_bytes());
    r[13..15].copy_from_slice(&rx.to_le_bytes());
    r[15..17].copy_from_slice(&ry.to_le_bytes());
    r[17] = buttons_system;
    r
}

/// A neutral (nothing pressed, sticks centred, D-pad neutral) synthetic report.
pub fn neutral_report() -> [u8; MIN_STATE_REPORT_LEN] {
    build_state_report(128, 0, 0, 0, 0, 32768, 32768, 32768, 32768, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_offsets_little_endian() {
        let r = build_state_report(3, 0xA5, 0x01, 0x1234, 0xFFFF, 1, 2, 0xFFFE, 0x8000, 0x06);
        let ParsedReport::State(s) = parse_report(&r).unwrap() else { panic!() };
        assert_eq!(s.hat, 3);
        assert_eq!(s.buttons_main, 0xA5);
        assert_eq!(s.buttons_start, 0x01);
        assert_eq!(s.lt, 0x1234);
        assert_eq!(s.rt, 0xFFFF, "trigger must be read unsigned");
        assert_eq!((s.lx, s.ly, s.rx, s.ry), (1, 2, 0xFFFE, 0x8000));
        assert_eq!(s.buttons_system, 0x06);
        assert_eq!(s.alt_lt, None);
    }

    #[test]
    fn counter_byte_is_not_input() {
        let mut a = neutral_report();
        let mut b = neutral_report();
        a[1] = 0x00;
        b[1] = 0xFF;
        let (ParsedReport::State(sa), ParsedReport::State(sb)) = (parse_report(&a).unwrap(), parse_report(&b).unwrap())
        else {
            panic!()
        };
        assert_ne!(sa.counter, sb.counter);
        assert_eq!(RawState { counter: 0, ..sa }, RawState { counter: 0, ..sb });
    }

    #[test]
    fn alt_triggers_only_when_long_enough() {
        let mut r = vec![0u8; 33];
        r[..18].copy_from_slice(&neutral_report());
        r[19..21].copy_from_slice(&0xABCDu16.to_le_bytes());
        r[21..23].copy_from_slice(&0x0102u16.to_le_bytes());
        let ParsedReport::State(s) = parse_report(&r).unwrap() else { panic!() };
        assert_eq!(s.alt_lt, Some(0xABCD));
        assert_eq!(s.alt_rt, Some(0x0102));
    }

    #[test]
    fn rejects_empty_truncated_oversized() {
        assert_eq!(parse_report(&[]), Err(ReportError::Empty));
        for len in 1..MIN_STATE_REPORT_LEN {
            let mut r = vec![0u8; len];
            r[0] = REPORT_ID_STATE;
            assert_eq!(parse_report(&r), Err(ReportError::TruncatedState { len, min: MIN_STATE_REPORT_LEN }));
        }
        let big = vec![1u8; MAX_REPORT_LEN + 1];
        assert!(matches!(parse_report(&big), Err(ReportError::Oversized { .. })));
    }

    #[test]
    fn ignores_other_report_ids() {
        let r = [0x02u8, 1, 2, 3];
        assert_eq!(parse_report(&r), Ok(ParsedReport::Ignored { report_id: 2, len: 4 }));
    }
}
