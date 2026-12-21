use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::trigger::TriggerProfileName;
use nvidiashieldcontrollerremap_core::{parse_report, Mapper, ParsedReport};
use nvidiashieldcontrollerremap_tests::R;

fn map_with(cfg: &Config, r: R) -> nvidiashieldcontrollerremap_core::XboxState {
    let ParsedReport::State(raw) = parse_report(&r.bytes()).unwrap() else { panic!() };
    Mapper::from_config(cfg).map(&raw)
}

#[test]
fn lt_is_bytes_5_6_and_rt_is_bytes_7_8_not_swapped() {
    let mut b = R::default().bytes();
    b[5..7].copy_from_slice(&65535u16.to_le_bytes());
    let s = nvidiashieldcontrollerremap_tests::map_bytes(&b).unwrap();
    assert_eq!((s.left_trigger, s.right_trigger), (255, 0), "bytes 5-6 drive LT only");

    let mut b = R::default().bytes();
    b[7..9].copy_from_slice(&65535u16.to_le_bytes());
    let s = nvidiashieldcontrollerremap_tests::map_bytes(&b).unwrap();
    assert_eq!((s.left_trigger, s.right_trigger), (0, 255), "bytes 7-8 drive RT only");
}

#[test]
fn released_trigger_is_zero() {
    let s = R::default().map();
    assert_eq!((s.left_trigger, s.right_trigger, s.left_trigger_fine, s.right_trigger_fine), (0, 0, 0, 0));
}

#[test]
fn full_depression_at_65535_is_maximum_and_never_releases() {
    // The historical bug: 0xFFFF decoded as signed -1 => "released".
    let bytes = [0xFFu8, 0xFF];
    assert_eq!(i16::from_le_bytes(bytes), -1, "signed decoding would wrap");
    assert_eq!(u16::from_le_bytes(bytes), 65535);
    for _ in 0..1000 {
        let s = R { lt: 65535, rt: 65535, ..R::default() }.map();
        assert_eq!((s.left_trigger, s.right_trigger), (255, 255));
        assert_eq!((s.left_trigger_fine, s.right_trigger_fine), (65535, 65535));
    }
}

#[test]
fn full_travel_0_to_65535_monotonic_both_triggers() {
    let mut prev = (0u8, 0u8, 0u16, 0u16);
    for raw in 0u32..=65535 {
        let s = R { lt: raw as u16, rt: raw as u16, ..R::default() }.map();
        let cur = (s.left_trigger, s.right_trigger, s.left_trigger_fine, s.right_trigger_fine);
        assert!(cur.0 >= prev.0 && cur.1 >= prev.1 && cur.2 >= prev.2 && cur.3 >= prev.3, "raw {raw}");
        assert_eq!(cur.0, cur.1, "triggers must behave identically");
        prev = cur;
    }
    assert_eq!(prev, (255, 255, 65535, 65535));
}

#[test]
fn signed_wraparound_boundary_32767_32768() {
    let a = R { rt: 32767, ..R::default() }.map();
    let b = R { rt: 32768, ..R::default() }.map();
    let c = R { rt: 32769, ..R::default() }.map();
    assert!(a.right_trigger_fine < b.right_trigger_fine && b.right_trigger_fine < c.right_trigger_fine);
    assert!(a.right_trigger > 100 && c.right_trigger < 160, "half travel is half output");
}

#[test]
fn partial_depression_is_partial() {
    for raw in [5000u16, 16384, 32768, 49152, 60000] {
        let s = R { lt: raw, ..R::default() }.map();
        assert!(s.left_trigger > 0 && s.left_trigger < 255, "raw {raw} -> {}", s.left_trigger);
    }
}

#[test]
fn independent_and_simultaneous() {
    let s = R { lt: 65535, rt: 0, ..R::default() }.map();
    assert_eq!((s.left_trigger, s.right_trigger), (255, 0));
    let s = R { lt: 0, rt: 65535, ..R::default() }.map();
    assert_eq!((s.left_trigger, s.right_trigger), (0, 255));
    let s = R { lt: 20000, rt: 50000, ..R::default() }.map();
    assert!(s.left_trigger < s.right_trigger);
    let s = R { lt: 65535, rt: 65535, ..R::default() }.map();
    assert_eq!((s.left_trigger, s.right_trigger), (255, 255));
}

#[test]
fn release_returns_smoothly_to_zero() {
    let mut prev = 255u8;
    for raw in (0u32..=65535).rev().step_by(97) {
        let s = R { rt: raw as u16, ..R::default() }.map();
        assert!(s.right_trigger <= prev);
        prev = s.right_trigger;
    }
    assert_eq!(R { rt: 0, ..R::default() }.map().right_trigger, 0);
}

#[test]
fn trigger_deadzone_250() {
    assert_eq!(R { lt: 250, ..R::default() }.map().left_trigger_fine, 0);
    assert!(R { lt: 251, ..R::default() }.map().left_trigger_fine > 0);
}

#[test]
fn legacy_v4_profile_preserved() {
    let mut cfg = Config::default();
    cfg.triggers.profile = TriggerProfileName::LegacyV4;
    assert_eq!(map_with(&cfg, R { lt: 250, ..R::default() }).left_trigger, 0);
    assert_eq!(map_with(&cfg, R { lt: 8000, ..R::default() }).left_trigger, 255);
    assert_eq!(map_with(&cfg, R { lt: 65535, ..R::default() }).left_trigger, 255);
    // Curve 0.65: halfway to full-scale is well above half output.
    let mid = map_with(&cfg, R { lt: 250 + (8000 - 250) / 2, ..R::default() }).left_trigger;
    assert!(mid > 150 && mid < 190, "{mid}");
}

#[test]
fn custom_curve_profile() {
    let mut cfg = Config::default();
    cfg.triggers.profile = TriggerProfileName::Custom;
    cfg.triggers.deadzone = 0;
    cfg.triggers.full_scale = 65535;
    cfg.triggers.curve = 2.0;
    let mid = map_with(&cfg, R { lt: 32768, ..R::default() }).left_trigger;
    assert!((60..=68).contains(&mid), "{mid}");
    assert_eq!(map_with(&cfg, R { lt: 65535, ..R::default() }).left_trigger, 255);
}

#[test]
fn alternate_trigger_source_falls_back_on_short_reports() {
    use nvidiashieldcontrollerremap_core::config::TriggerSource;
    let mut cfg = Config::default();
    cfg.triggers.source = TriggerSource::Bytes19To22;
    // 18-byte report: no bytes 19-22, verified bytes are used.
    assert_eq!(map_with(&cfg, R { lt: 65535, ..R::default() }).left_trigger, 255);
    // 23+ byte report with data at 19-22.
    let mut b = R::default().bytes();
    b.resize(33, 0);
    b[21..23].copy_from_slice(&65535u16.to_le_bytes());
    let ParsedReport::State(raw) = parse_report(&b).unwrap() else { panic!() };
    let s = Mapper::from_config(&cfg).map(&raw);
    assert_eq!((s.left_trigger, s.right_trigger), (0, 255));
    // Default source ignores 19-22.
    assert_eq!(Mapper::default().map(&raw).right_trigger, 0);
}
