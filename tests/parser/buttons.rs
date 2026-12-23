use nvidiashieldcontrollerremap_tests::{with_byte, xi, R, SPEC_BUTTONS};

#[test]
fn neutral_report_maps_to_neutral_state() {
    let s = R::default().map();
    assert_eq!(s.buttons, 0);
    assert_eq!((s.lx, s.ly, s.rx, s.ry), (0, 0, 0, 0));
    assert_eq!((s.left_trigger, s.right_trigger), (0, 0));
}

#[test]
fn every_individual_button() {
    for (name, offset, mask, expected) in SPEC_BUTTONS {
        let bytes = with_byte(offset, mask);
        let s = nvidiashieldcontrollerremap_tests::map_bytes(&bytes).unwrap();
        assert_eq!(s.buttons, expected, "{name}: byte {offset} mask {mask:#04x}");
    }
}

#[test]
fn every_pair_of_buttons_simultaneously() {
    for (i, a) in SPEC_BUTTONS.iter().enumerate() {
        for b in SPEC_BUTTONS.iter().skip(i + 1) {
            let mut bytes = R::default().bytes();
            bytes[a.1] |= a.2;
            bytes[b.1] |= b.2;
            let s = nvidiashieldcontrollerremap_tests::map_bytes(&bytes).unwrap();
            assert_eq!(s.buttons, a.3 | b.3, "{} + {}", a.0, b.0);
        }
    }
}

#[test]
fn all_buttons_at_once() {
    let r = R { b3: 0xFF, b4: 0x01, b17: 0x06, ..R::default() };
    let all = SPEC_BUTTONS.iter().fold(0u16, |a, b| a | b.3);
    assert_eq!(r.map().buttons, all);
}

#[test]
fn every_subset_of_byte3_is_exact() {
    for b3 in 0u16..=255 {
        let s = R { b3: b3 as u8, ..R::default() }.map();
        let mut expected = 0u16;
        for (_, off, mask, x) in SPEC_BUTTONS {
            if off == 3 && (b3 as u8) & mask != 0 {
                expected |= x;
            }
        }
        assert_eq!(s.buttons, expected, "byte3 = {b3:#04x}");
    }
}

#[test]
fn release_clears_buttons() {
    assert_eq!(R { b3: 0x01, ..R::default() }.map().buttons, xi::A);
    assert_eq!(R::default().map().buttons, 0);
}

#[test]
fn undocumented_bits_do_not_produce_input() {
    // Byte 4 bits 1-7 and byte 17 bits 3-7.
    for bit in 1..8 {
        assert_eq!(R { b4: 1 << bit, ..R::default() }.map().buttons, 0, "byte4 bit {bit}");
    }
    for bit in 3..8 {
        assert_eq!(R { b17: 1 << bit, ..R::default() }.map().buttons, 0, "byte17 bit {bit}");
    }
}

#[test]
fn counter_byte_never_affects_output() {
    let base = R { b3: 0x05, lt: 1000, ..R::default() };
    let expected = base.map();
    for c in 0u8..=255 {
        assert_eq!(R { counter: c, ..base }.map(), expected, "counter {c}");
    }
}

#[test]
fn home_and_nvidia_button_are_guide() {
    use nvidiashieldcontrollerremap_core::{config::Config, parse_report, Mapper, ParsedReport};
    let mut only_home = Config::default();
    only_home.buttons.nvidia_button_as_guide = false;
    for (b17, without_nvidia) in [(0x01, xi::GUIDE), (0x04, 0)] {
        let bytes = R { b17, ..R::default() }.bytes();
        let ParsedReport::State(raw) = parse_report(&bytes).unwrap() else { panic!() };
        assert_eq!(Mapper::default().map(&raw).buttons, xi::GUIDE);
        assert_eq!(Mapper::from_config(&only_home).map(&raw).buttons, without_nvidia);
    }
}
