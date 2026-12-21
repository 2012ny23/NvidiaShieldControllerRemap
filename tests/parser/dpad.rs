use nvidiashieldcontrollerremap_tests::{xi, R};

#[test]
fn all_dpad_directions_including_diagonals() {
    let table: [(u8, u16, &str); 9] = [
        (0, xi::UP, "up"),
        (1, xi::UP | xi::RIGHT, "up-right"),
        (2, xi::RIGHT, "right"),
        (3, xi::DOWN | xi::RIGHT, "down-right"),
        (4, xi::DOWN, "down"),
        (5, xi::DOWN | xi::LEFT, "down-left"),
        (6, xi::LEFT, "left"),
        (7, xi::UP | xi::LEFT, "up-left"),
        (128, 0, "neutral"),
    ];
    for (raw, expected, name) in table {
        assert_eq!(R { hat: raw, ..R::default() }.map().buttons, expected, "{name}");
    }
}

#[test]
fn documented_alternative_neutral_values() {
    for raw in [0x08u8, 0x0F, 0xFF] {
        assert_eq!(R { hat: raw, ..R::default() }.map().buttons, 0, "hat {raw:#04x}");
    }
}

#[test]
fn dpad_release_and_rotation_sequence() {
    // Rolling the thumb around the D-pad and releasing must never leave a direction held.
    let seq = [0u8, 1, 2, 3, 4, 5, 6, 7, 0, 128];
    let mut last = 0;
    for h in seq {
        last = R { hat: h, ..R::default() }.map().buttons;
    }
    assert_eq!(last, 0);
}

#[test]
fn dpad_combines_with_face_buttons() {
    let s = R { hat: 3, b3: 0x01, ..R::default() }.map();
    assert_eq!(s.buttons, xi::DOWN | xi::RIGHT | xi::A);
}
