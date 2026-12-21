//! Tolerant parser for captured HID traffic.
//!
//! Used by the regression tests (`tests/parser`) and by `nvidiashieldcontrollerremap replay <file>`.
//! Each non-empty line is classified as one of:
//!
//! * **Raw report** – a Python/JSON list of decimal or `0x` bytes (`[1, 23, 128, …]`, what
//!   hidapi's `read()` returns and what `shield_debug.py`-style tools print), or a sequence of
//!   two-digit hex bytes separated by spaces, commas, colons or dashes (`01 17 80 …`), or one
//!   contiguous hex string (`011780…`). Optional prefixes such as `report:` or `12.345 IN` are
//!   skipped.
//! * **Debug sample** – the earlier implementation's debug output, e.g.
//!   `LXraw=32768 LYraw=32768 RXraw=32768 RYraw=32768 LTraw=0 RTraw=-1 LT=0.000 RT=0.000`.
//!   Signed raw trigger values are converted with the documented fix (`raw + 65536`).
//! * Anything else is reported as skipped (never an error), so annotated captures work.

use crate::report::{build_state_report, REPORT_ID_STATE};
use crate::trigger::signed_to_unsigned;

#[derive(Debug, Clone, PartialEq)]
pub enum CaptureLine {
    Report { line: usize, bytes: Vec<u8> },
    Debug { line: usize, sample: DebugSample },
    Skipped { line: usize },
}

/// Fields of a legacy debug line. Missing fields are `None`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DebugSample {
    pub lx: Option<i32>,
    pub ly: Option<i32>,
    pub rx: Option<i32>,
    pub ry: Option<i32>,
    pub lt: Option<i32>,
    pub rt: Option<i32>,
    /// The *old* (buggy) normalised trigger outputs printed by that line, if present.
    pub lt_out: Option<f64>,
    pub rt_out: Option<f64>,
}

impl DebugSample {
    /// Builds a synthetic v01.04 report carrying the sample's raw axis values.
    pub fn to_report(&self) -> [u8; 18] {
        let u = |v: Option<i32>, d: u16| v.map(signed_to_unsigned).unwrap_or(d);
        build_state_report(
            128,
            0,
            0,
            u(self.lt, 0),
            u(self.rt, 0),
            u(self.lx, 32768),
            u(self.ly, 32768),
            u(self.rx, 32768),
            u(self.ry, 32768),
            0,
        )
    }
}

fn parse_debug(line: &str) -> Option<DebugSample> {
    let mut s = DebugSample::default();
    let mut found = false;
    for tok in line.split_whitespace() {
        let Some((k, v)) = tok.split_once('=') else { continue };
        let v = v.trim_end_matches(',');
        match k {
            "LXraw" => s.lx = v.parse().ok(),
            "LYraw" => s.ly = v.parse().ok(),
            "RXraw" => s.rx = v.parse().ok(),
            "RYraw" => s.ry = v.parse().ok(),
            "LTraw" => s.lt = v.parse().ok(),
            "RTraw" => s.rt = v.parse().ok(),
            "LT" => s.lt_out = v.parse().ok(),
            "RT" => s.rt_out = v.parse().ok(),
            _ => continue,
        }
        found = true;
    }
    (found && (s.lt.is_some() || s.rt.is_some() || s.lx.is_some())).then_some(s)
}

fn parse_list(inner: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for tok in inner.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()) {
        let v = if let Some(h) = tok.strip_prefix("0x").or_else(|| tok.strip_prefix("0X")) {
            u16::from_str_radix(h, 16).ok()?
        } else {
            tok.parse::<u16>().ok()?
        };
        out.push(u8::try_from(v).ok()?);
    }
    (!out.is_empty()).then_some(out)
}

fn is_hex_byte(t: &str) -> bool {
    let t = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    t.len() == 2 && t.chars().all(|c| c.is_ascii_hexdigit())
}

fn parse_hex_tokens(line: &str) -> Option<Vec<u8>> {
    // Use the longest trailing run of hex-byte tokens (skips "IN", timestamps, labels).
    let toks: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c == ',' || c == ':' || c == '-' || c == '|')
        .filter(|t| !t.is_empty())
        .collect();
    let mut best: &[&str] = &[];
    let mut start = 0;
    for i in 0..=toks.len() {
        if i == toks.len() || !is_hex_byte(toks[i]) {
            if i - start > best.len() {
                best = &toks[start..i];
            }
            start = i + 1;
        }
    }
    if best.len() < 4 {
        return None;
    }
    best.iter().map(|t| u8::from_str_radix(t.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()).collect()
}

fn parse_contiguous_hex(line: &str) -> Option<Vec<u8>> {
    let tok = line.split_whitespace().max_by_key(|t| t.len())?;
    if tok.len() < 8 || tok.len() % 2 != 0 || !tok.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..tok.len()).step_by(2).map(|i| u8::from_str_radix(&tok[i..i + 2], 16).ok()).collect()
}

/// Parses a whole capture file.
pub fn parse_capture(text: &str) -> Vec<CaptureLine> {
    let mut out = Vec::new();
    for (i, raw_line) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(sample) = parse_debug(line) {
            out.push(CaptureLine::Debug { line: line_no, sample });
            continue;
        }
        if let (Some(a), Some(b)) = (line.find('['), line.rfind(']')) {
            if a < b {
                if let Some(bytes) = parse_list(&line[a + 1..b]) {
                    out.push(CaptureLine::Report { line: line_no, bytes });
                    continue;
                }
            }
        }
        if let Some(bytes) = parse_hex_tokens(line).or_else(|| parse_contiguous_hex(line)) {
            out.push(CaptureLine::Report { line: line_no, bytes });
            continue;
        }
        out.push(CaptureLine::Skipped { line: line_no });
    }
    out
}

/// Convenience: only the state reports (report ID 0x01) of a capture, in order, with debug
/// samples converted to synthetic reports.
pub fn state_reports(text: &str) -> Vec<(usize, Vec<u8>)> {
    parse_capture(text)
        .into_iter()
        .filter_map(|l| match l {
            CaptureLine::Report { line, bytes } if bytes.first() == Some(&REPORT_ID_STATE) => Some((line, bytes)),
            CaptureLine::Debug { line, sample } => Some((line, sample.to_report().to_vec())),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        let text = "\
# comment
[1, 23, 128, 0, 0, 0, 0, 0, 0, 0, 128, 0, 128, 0, 128, 0, 128, 0]
01 17 80 00 00 00 00 00 00 00 80 00 80 00 80 00 80 00
12.345 IN: 01:17:80:00:00:00:00:00:00:00:80:00:80:00:80:00:80:00
011780000000000000008000800080008000
[0x03, 0x07, 0x00, 0x01]
LXraw=32768 LYraw=32768 RXraw=32768 RYraw=32768 LTraw=0 RTraw=-1 LT=0.000 RT=0.000
connected to device
";
        let lines = parse_capture(text);
        let reports: Vec<_> = lines.iter().filter(|l| matches!(l, CaptureLine::Report { .. })).collect();
        assert_eq!(reports.len(), 5);
        for l in &lines[..4] {
            let CaptureLine::Report { bytes, .. } = l else { panic!("{l:?}") };
            assert_eq!(bytes.len(), 18);
            assert_eq!(bytes[0], 1);
            assert_eq!(bytes[2], 0x80);
        }
        let CaptureLine::Debug { sample, .. } = &lines[5] else { panic!() };
        assert_eq!(sample.rt, Some(-1));
        let rep = sample.to_report();
        assert_eq!(u16::from_le_bytes([rep[7], rep[8]]), 65535);
        assert!(matches!(lines[6], CaptureLine::Skipped { .. }));
        assert_eq!(state_reports(text).len(), 5);
    }

    #[test]
    fn rejects_out_of_range_list_values() {
        assert!(matches!(parse_capture("[1, 256, 3]")[0], CaptureLine::Skipped { .. }));
    }
}
