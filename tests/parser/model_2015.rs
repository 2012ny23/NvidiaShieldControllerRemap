//! The 2015 controller (v01.03, 0955:7210).
//!
//! Expected offsets and bits are restated literally from docs/controller-protocol.md.

use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::ids::Model;
use nvidiashieldcontrollerremap_core::report::{parse_report_for, ReportError};
use nvidiashieldcontrollerremap_core::session::{Health, Session, LAYOUT_PROBE_REPORTS};
use nvidiashieldcontrollerremap_core::XboxState;
use nvidiashieldcontrollerremap_tests::xi;
use std::time::{Duration, Instant};

const NEUTRAL: [u8; 16] = [1, 0, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0, 0, 0];

fn session() -> Session {
    Session::for_model(&Config::default(), Model::Shield2015)
}

fn map(set: impl FnOnce(&mut [u8; 16])) -> XboxState {
    let mut r = NEUTRAL;
    set(&mut r);
    session().on_report(&r).expect("state report")
}

#[test]
fn neutral_is_neutral() {
    assert_eq!(map(|_| {}), XboxState::NEUTRAL);
    for hat in 8..=255u8 {
        assert_eq!(map(|r| r[3] = hat), XboxState::NEUTRAL, "hat {hat}");
    }
}

#[test]
fn every_button_bit() {
    let byte1 = [xi::A, xi::B, xi::X, xi::Y, xi::LB, xi::RB, xi::L3, xi::R3];
    for (bit, want) in byte1.into_iter().enumerate() {
        assert_eq!(map(|r| r[1] = 1 << bit).buttons, want, "byte 1 bit {bit}");
    }
    // Bit 0 unused, Start, unused, Volume+, Volume-, NVIDIA (unmapped by default), Back, Home.
    let byte2 = [0, xi::START, 0, 0, 0, 0, xi::BACK, xi::GUIDE];
    for (bit, want) in byte2.into_iter().enumerate() {
        assert_eq!(map(|r| r[2] = 1 << bit).buttons, want, "byte 2 bit {bit}");
    }
    let mut cfg = Config::default();
    cfg.buttons.nvidia_button_as_guide = true;
    let mut r = NEUTRAL;
    r[2] = 0x20;
    assert_eq!(Session::for_model(&cfg, Model::Shield2015).on_report(&r).unwrap().buttons, xi::GUIDE);
}

#[test]
fn dpad() {
    let (u, d, l, r) = (xi::UP, xi::DOWN, xi::LEFT, xi::RIGHT);
    for (hat, want) in [u, u | r, r, d | r, d, d | l, l, u | l].into_iter().enumerate() {
        assert_eq!(map(|b| b[3] = hat as u8).buttons, want, "hat {hat}");
    }
}

#[test]
fn axes_and_triggers_are_independent() {
    let full = |o: usize| map(|r| r[o..o + 2].copy_from_slice(&[0xFF, 0xFF]));
    let n = XboxState::NEUTRAL;
    assert_eq!(full(4), XboxState { lx: 32767, ..n });
    assert_eq!(full(6), XboxState { ly: -32768, ..n });
    assert_eq!(full(8), XboxState { rx: 32767, ..n });
    assert_eq!(full(10), XboxState { ry: -32768, ..n });
    assert_eq!(full(12), XboxState { left_trigger: 255, left_trigger_fine: 65535, ..n });
    assert_eq!(full(14), XboxState { right_trigger: 255, right_trigger_fine: 65535, ..n });
    // Little-endian: the second byte is the high one.
    assert!(map(|r| r[13] = 0x80).left_trigger > 120);
    assert!(map(|r| r[12] = 0x80).left_trigger < 2);
}

#[test]
fn touchpad_and_short_reports_are_not_input() {
    let mut s = session();
    s.on_report(&NEUTRAL);
    assert_eq!(s.on_report(&[2, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]), None);
    assert_eq!(s.counters.ignored_reports, 1);
    for len in 1..16 {
        assert_eq!(
            parse_report_for(Model::Shield2015, &NEUTRAL[..len]),
            Err(ReportError::TruncatedState { len, min: 16 })
        );
    }
    assert_eq!(parse_report_for(Model::Shield2015, &[]), Err(ReportError::Empty));

    let mut s = session();
    for _ in 0..LAYOUT_PROBE_REPORTS {
        s.on_report(&NEUTRAL[..15]);
    }
    assert!(matches!(s.health(), Health::Unsupported(m) if m.contains("2015")));
}

#[test]
fn rumble_uses_the_7_byte_report() {
    let mut cfg = Config::default();
    cfg.experimental.battery_query = true; // must not send 2017 host commands
    let mut s = Session::for_model(&cfg, Model::Shield2015);
    let t = Instant::now();
    assert!(s.pending_output(t, true).is_empty());
    s.set_rumble(0xFFFF, 0x8000);
    let out = s.pending_output(t, true);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].len(), 7);
    assert_eq!(out[0][0], 0x01);
    let motor = |i: usize| u16::from_le_bytes([out[0][i], out[0][i + 1]]) as f64;
    let strength = cfg.rumble.strength;
    assert!((motor(1) - 65535.0 * strength).abs() <= 1.0);
    assert!((motor(3) - 32768.0 * strength).abs() <= 1.0);
    s.set_rumble(0, 0);
    assert_eq!(s.pending_output(t + Duration::from_millis(20), true), vec![vec![1, 0, 0, 0, 0, 0, 0]]);
    assert!(s.pending_output(t + Duration::from_secs(5), true).is_empty(), "stopped only once");
}

#[test]
fn length_limits() {
    let mut long = NEUTRAL.to_vec();
    long[1] = 0x02;
    long.resize(64, 0xFF);
    assert_eq!(session().on_report(&long).unwrap().buttons, xi::B, "padding is tolerated");
    long.resize(1025, 0);
    assert_eq!(parse_report_for(Model::Shield2015, &long), Err(ReportError::Oversized { len: 1025 }));
}
