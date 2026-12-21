use nvidiashieldcontrollerremap_tests::R;

#[test]
fn centre_maps_to_zero() {
    let s = R::default().map();
    assert_eq!((s.lx, s.ly, s.rx, s.ry), (0, 0, 0, 0));
}

#[test]
fn left_stick_axes_use_bytes_9_to_12() {
    // Offsets 9-10 (LX) and 11-12 (LY), little endian.
    let mut b = R::default().bytes();
    b[9..11].copy_from_slice(&65535u16.to_le_bytes());
    let s = nvidiashieldcontrollerremap_tests::map_bytes(&b).unwrap();
    assert_eq!(s.lx, 32767);
    assert_eq!((s.ly, s.rx, s.ry), (0, 0, 0));

    let mut b = R::default().bytes();
    b[11..13].copy_from_slice(&0u16.to_le_bytes());
    let s = nvidiashieldcontrollerremap_tests::map_bytes(&b).unwrap();
    assert_eq!(s.ly, 32767, "raw LY 0 (up) must be positive (up) in Xbox convention");
    assert_eq!((s.lx, s.rx, s.ry), (0, 0, 0));
}

#[test]
fn right_stick_axes_use_bytes_13_to_16() {
    let mut b = R::default().bytes();
    b[13..15].copy_from_slice(&0u16.to_le_bytes());
    b[15..17].copy_from_slice(&65535u16.to_le_bytes());
    let s = nvidiashieldcontrollerremap_tests::map_bytes(&b).unwrap();
    assert_eq!(s.rx, -32768);
    assert_eq!(s.ry, -32768, "raw RY 65535 (down) must be negative (down)");
    assert_eq!((s.lx, s.ly), (0, 0));
}

#[test]
fn full_deflection_all_directions() {
    let cases = [
        (R { lx: 0, ..R::default() }, (-32768, 0, 0, 0)),
        (R { lx: 65535, ..R::default() }, (32767, 0, 0, 0)),
        (R { ly: 0, ..R::default() }, (0, 32767, 0, 0)),
        (R { ly: 65535, ..R::default() }, (0, -32768, 0, 0)),
        (R { rx: 0, ..R::default() }, (0, 0, -32768, 0)),
        (R { rx: 65535, ..R::default() }, (0, 0, 32767, 0)),
        (R { ry: 0, ..R::default() }, (0, 0, 0, 32767)),
        (R { ry: 65535, ..R::default() }, (0, 0, 0, -32768)),
    ];
    for (r, (lx, ly, rx, ry)) in cases {
        let s = r.map();
        assert_eq!((s.lx, s.ly, s.rx, s.ry), (lx, ly, rx, ry));
    }
}

#[test]
fn default_deadzone_is_1800_raw_units() {
    for d in [0i32, 1, 900, 1800] {
        for sign in [-1, 1] {
            let v = (32768 + sign * d) as u16;
            let s = R { lx: v, ly: v, rx: v, ry: v, ..R::default() }.map();
            assert_eq!((s.lx, s.ly, s.rx, s.ry), (0, 0, 0, 0), "offset {}", sign * d);
        }
    }
    let s = R { lx: 32768 + 1801, ..R::default() }.map();
    assert!(s.lx > 0);
}

#[test]
fn direction_and_monotonicity_full_sweep() {
    let mut prev_x = i16::MIN;
    let mut prev_y = i16::MAX;
    for raw in (0u32..=65535).step_by(3) {
        let s = R { lx: raw as u16, ly: raw as u16, ..R::default() }.map();
        assert!(s.lx >= prev_x, "LX must increase with raw value ({raw})");
        assert!(s.ly <= prev_y, "LY must decrease with raw value (inverted) ({raw})");
        prev_x = s.lx;
        prev_y = s.ly;
    }
}

#[test]
fn deadzone_is_configurable() {
    use nvidiashieldcontrollerremap_core::{config::Config, parse_report, Mapper, ParsedReport};
    let mut cfg = Config::default();
    cfg.sticks.deadzone = 0;
    let bytes = R { lx: 32768 + 100, ..R::default() }.bytes();
    let ParsedReport::State(raw) = parse_report(&bytes).unwrap() else { panic!() };
    assert!(Mapper::from_config(&cfg).map(&raw).lx > 0);
    assert_eq!(Mapper::default().map(&raw).lx, 0);
}
