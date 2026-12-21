use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::session::{Health, Session, LAYOUT_PROBE_REPORTS};
use nvidiashieldcontrollerremap_core::{parse_report, ParsedReport, ReportError};
use nvidiashieldcontrollerremap_tests::R;

#[test]
fn truncated_reports_are_rejected_not_misread() {
    let full = R { b3: 0xFF, lt: 65535, ..R::default() }.bytes();
    for len in 0..18 {
        let r = parse_report(&full[..len]);
        assert!(r.is_err(), "len {len} must be rejected");
    }
    assert!(matches!(parse_report(&full), Ok(ParsedReport::State(_))));
}

#[test]
fn report_id_0x03_is_ignored_for_input() {
    let mut s = Session::new(&Config::default());
    assert!(s.on_report(&R { b3: 0x01, ..R::default() }.bytes()).is_some());
    // A 0x03 report full of 0xFF must not change anything.
    let mut r3 = vec![0xFFu8; 33];
    r3[0] = 0x03;
    assert_eq!(s.on_report(&r3), None);
    assert_eq!(s.last_output().unwrap().buttons, 0x1000);
    assert_eq!(s.counters.command_responses, 1);
}

#[test]
fn unknown_report_ids_are_ignored() {
    let mut s = Session::new(&Config::default());
    for id in [0x00u8, 0x02, 0x04, 0x05, 0x10, 0x7F, 0xFF] {
        let mut r = vec![0xFFu8; 33];
        r[0] = id;
        assert_eq!(s.on_report(&r), None, "report id {id:#04x}");
    }
    assert!(s.last_output().is_none());
    assert_eq!(*s.health(), Health::Ok);
}

#[test]
fn random_garbage_never_panics() {
    // Deterministic xorshift fuzzing of the parser and session.
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut s = Session::new(&Config::default());
    for _ in 0..50_000 {
        let len = (next() % 70) as usize;
        let mut buf: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        if len > 0 && next() % 2 == 0 {
            buf[0] = 0x01;
        }
        let _ = parse_report(&buf);
        let _ = s.on_report(&buf);
    }
}

#[test]
fn malformed_report_does_not_change_last_state() {
    let mut s = Session::new(&Config::default());
    let pressed = s.on_report(&R { b3: 0x02, ..R::default() }.bytes()).unwrap();
    assert_eq!(s.on_report(&[0x01, 0x00, 0x00]), None);
    assert_eq!(*s.last_output().unwrap(), pressed);
    assert_eq!(s.counters.malformed_reports, 1);
}

#[test]
fn wrong_layout_device_is_detected() {
    // 16-byte state reports (the 2015 layout) from a device that is treated as a 2017 controller
    // must be rejected and the device declared unsupported instead of being mis-mapped.
    let mut s = Session::new(&Config::default());
    let short = vec![0x01u8; 16];
    for _ in 0..LAYOUT_PROBE_REPORTS {
        assert_eq!(s.on_report(&short), None);
    }
    assert!(matches!(s.health(), Health::Unsupported(_)));
}

#[test]
fn occasional_short_report_on_valid_device_is_tolerated() {
    let mut s = Session::new(&Config::default());
    s.on_report(&R::default().bytes());
    for _ in 0..(LAYOUT_PROBE_REPORTS * 2) {
        s.on_report(&[0x01; 10]);
        s.on_report(&R::default().bytes());
    }
    assert_eq!(*s.health(), Health::Ok);
}

#[test]
fn errors_are_descriptive() {
    assert_eq!(parse_report(&[]), Err(ReportError::Empty));
    assert_eq!(parse_report(&[1, 2, 3]).unwrap_err().to_string(), "state report truncated (3 < 18 bytes)");
}

#[test]
fn unchanged_reports_are_not_re_emitted() {
    let mut s = Session::new(&Config::default());
    assert!(s.on_report(&R::default().bytes()).is_some());
    for c in 0..10u8 {
        // Only the counter changes.
        assert!(s.on_report(&R { counter: c, ..R::default() }.bytes()).is_none());
    }
    s.invalidate_output();
    assert!(s.on_report(&R::default().bytes()).is_some());
}
