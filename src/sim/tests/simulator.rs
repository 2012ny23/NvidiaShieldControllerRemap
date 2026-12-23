//! The simulator, and both controllers through the real driver engine.

use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::Event;
use nvidiashieldcontrollerremap_core::session::Session;
use nvidiashieldcontrollerremap_core::xbox::buttons as xi;
use shield_sim::server::Server;
use shield_sim::{
    Action, Button, Controller, Device, Dpad, Host, MemoryLink, Model, NullLink, Script, Side, XboxState,
};
use std::time::{Duration, Instant};

const T: Duration = Duration::from_secs(5);
const MODELS: [Model; 2] = [Model::Shield2015, Model::Shield2017];

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Lets time pass until something is true, however long a busy computer takes.
fn until(pad: &mut Device<MemoryLink>, mut done: impl FnMut(&Device<MemoryLink>) -> bool) -> bool {
    let end = Instant::now() + T;
    while !done(pad) {
        if Instant::now() >= end {
            return false;
        }
        pad.wait(ms(1)).unwrap();
    }
    true
}

/// Every control and what a game must see.
fn inputs() -> Vec<(Action, XboxState)> {
    let n = XboxState::NEUTRAL;
    let mut v = Vec::new();
    for (button, bit) in [
        (Button::A, xi::A),
        (Button::B, xi::B),
        (Button::X, xi::X),
        (Button::Y, xi::Y),
        (Button::LB, xi::LEFT_SHOULDER),
        (Button::RB, xi::RIGHT_SHOULDER),
        (Button::L3, xi::LEFT_THUMB),
        (Button::R3, xi::RIGHT_THUMB),
        (Button::Start, xi::START),
        (Button::Back, xi::BACK),
        (Button::Home, xi::GUIDE),
        (Button::Nvidia, xi::GUIDE),
    ] {
        v.push((Action::Press(button), XboxState { buttons: bit, ..n }));
    }
    let (u, d, l, r) = (xi::DPAD_UP, xi::DPAD_DOWN, xi::DPAD_LEFT, xi::DPAD_RIGHT);
    for (dir, bits) in Dpad::DIRECTIONS.into_iter().zip([u, u | r, r, d | r, d, d | l, l, u | l]) {
        v.push((Action::Dpad(dir), XboxState { buttons: bits, ..n }));
    }
    v.extend([
        (Action::Stick(Side::Left, 1.0, 0.0), XboxState { lx: 32767, ..n }),
        (Action::Stick(Side::Left, -1.0, 0.0), XboxState { lx: -32768, ..n }),
        (Action::Stick(Side::Left, 0.0, 1.0), XboxState { ly: 32767, ..n }),
        (Action::Stick(Side::Left, 0.0, -1.0), XboxState { ly: -32768, ..n }),
        (Action::Stick(Side::Right, 1.0, 0.0), XboxState { rx: 32767, ..n }),
        (Action::Stick(Side::Right, -1.0, 0.0), XboxState { rx: -32768, ..n }),
        (Action::Stick(Side::Right, 0.0, 1.0), XboxState { ry: 32767, ..n }),
        (Action::Stick(Side::Right, 0.0, -1.0), XboxState { ry: -32768, ..n }),
        (Action::Trigger(Side::Left, 1.0), XboxState { left_trigger: 255, left_trigger_fine: 65535, ..n }),
        (Action::Trigger(Side::Right, 1.0), XboxState { right_trigger: 255, right_trigger_fine: 65535, ..n }),
    ]);
    v
}

#[test]
fn every_input_reaches_the_game() {
    for model in MODELS {
        let host = Host::start(Config::default());
        let mut pad = host.connect(model).unwrap();
        assert!(host.is_hidden(&pad));
        for (action, want) in inputs() {
            pad.apply(action.clone()).unwrap();
            host.wait_for(&mut pad, T, |s| *s == want).unwrap_or_else(|e| panic!("{model} {action:?}: {e}"));
            pad.neutral().unwrap();
            host.wait_for(&mut pad, T, |s| *s == XboxState::NEUTRAL).unwrap();
        }
    }
}

#[test]
fn reports_match_the_documented_layout() {
    // Written out by hand from docs/controller-protocol.md.
    let mut c = Controller::new(Model::Shield2015);
    c.apply_all(&[
        Action::Press(Button::A),
        Action::Press(Button::VolumeUp),
        Action::Press(Button::Home),
        Action::Dpad(Dpad::Left),
        Action::StickRaw(Side::Left, 0x1234, 0x5678),
        Action::StickRaw(Side::Right, 0x9ABC, 0xDEF0),
        Action::TriggerRaw(Side::Left, 0x0102),
        Action::TriggerRaw(Side::Right, 0x0304),
    ])
    .unwrap();
    assert_eq!(c.take_reports(), [[1, 1, 0x88, 6, 0x34, 0x12, 0x78, 0x56, 0xBC, 0x9A, 0xF0, 0xDE, 2, 1, 4, 3]]);
    c.apply_all(&[Action::Touch(1.0, 0.0), Action::TouchClick(true)]).unwrap();
    c.apply(&Action::Neutral).unwrap();
    let r = c.take_reports();
    assert_eq!(r[0], [2, 0x01, 0xC0, 0, 0x40, 0]);
    assert_eq!(r[1], [1, 0, 0, 128, 0, 128, 0, 128, 0, 128, 0, 128, 0, 0, 0, 0]);
    assert_eq!(r[2], [2, 0x80, 0x70, 0, 0x40, 0]);

    let mut c = Controller::new(Model::Shield2017);
    c.apply_all(&[
        Action::Press(Button::R3),
        Action::Press(Button::Start),
        Action::Press(Button::Nvidia),
        Action::StickRaw(Side::Left, 0x1234, 0x5678),
        Action::StickRaw(Side::Right, 0x9ABC, 0xDEF0),
        Action::TriggerRaw(Side::Left, 0x0102),
        Action::TriggerRaw(Side::Right, 0xFFFF),
    ])
    .unwrap();
    let r = c.take_reports().remove(0);
    let want = [1, 1, 128, 0x80, 1, 2, 1, 0xFF, 0xFF, 0x34, 0x12, 0x78, 0x56, 0xBC, 0x9A, 0xF0, 0xDE, 4, 0, 2, 1];
    assert_eq!(r[..21], want);
    assert_eq!((r.len(), &r[21..23]), (33, &[0xFF, 0xFF][..]));
    let mut c = Controller::new(Model::Shield2017).with_short_reports(true);
    c.apply(&Action::Neutral).unwrap();
    assert_eq!(c.take_reports()[0].len(), 18);
}

#[test]
fn rumble_runs_refreshes_and_stops() {
    for model in MODELS {
        let mut cfg = Config::default();
        cfg.rumble.enabled = true;
        cfg.rumble.strength = 1.0;
        let host = Host::start(cfg);
        let mut pad = host.connect(model).unwrap();
        host.rumble(&pad, 0xFFFF, 0x8000);
        // Longer than the 2017 controller runs its motors without a refresh.
        pad.wait(ms(1500)).unwrap();
        let r = pad.controller().rumble();
        assert!(r.left == 1.0 && (r.right - 0.5).abs() < 0.001, "{model}: {r:?}");
        assert_eq!(pad.controller().rumble_history().len(), 1, "{model}: never stopped in between");
        host.rumble(&pad, 0, 0);
        assert!(until(&mut pad, |p| p.controller().rumble().is_off()), "{model}");
        assert_eq!(pad.problems(), [] as [String; 0], "{model}");
    }
}

#[test]
fn motors_stop_without_a_refresh() {
    let mut c = Controller::new(Model::Shield2017);
    let mut on = [0u8; 33];
    on[..6].copy_from_slice(&[4, 0x39, 0, 1, 32, 8]);
    c.receive_output(&on).unwrap();
    assert_eq!(c.take_reports()[0][..5], [3, 0x39, 0, 32, 8]);
    c.advance(ms(999));
    assert_eq!((c.rumble().left, c.rumble().right), (1.0, 0.25));
    c.advance(ms(500));
    assert!(c.rumble().is_off());
    assert_eq!(c.rumble_history()[1].0, ms(1000));
}

#[test]
fn driver_mistakes_are_reported_and_ignored() {
    let mut c = Controller::new(Model::Shield2015);
    for bad in [&[][..], &[1, 0, 0, 0, 0, 0], &[4, 0x39, 0, 1, 9, 9, 0], &[1, 1, 1, 1, 1, 0, 1]] {
        c.receive_output(bad).unwrap_err();
    }
    let mut c17 = Controller::new(Model::Shield2017);
    let mut too_strong = [0u8; 33];
    too_strong[..6].copy_from_slice(&[4, 0x39, 0, 1, 33, 0]);
    let mut unknown = [0u8; 33];
    unknown[..2].copy_from_slice(&[4, 0x7F]);
    for bad in [&[][..], &[4, 0x39, 0, 1, 9, 9], &too_strong, &unknown] {
        c17.receive_output(bad).unwrap_err();
    }
    assert!(c.rumble().is_off() && c17.rumble().is_off());
    assert!(c.take_reports().is_empty() && c17.take_reports().is_empty());
}

#[test]
fn battery_and_charger_answers_are_understood() {
    let mut cfg = Config::default();
    cfg.experimental.battery_query = true;
    let mut session = Session::for_model(&cfg, Model::Shield2017);
    let mut c = Controller::new(Model::Shield2017);
    c.apply_all(&[Action::Battery(60), Action::Charger(true)]).unwrap();
    for request in session.pending_output(std::time::Instant::now(), false) {
        c.receive_output(&request).unwrap();
    }
    for r in c.take_reports() {
        assert_eq!(session.on_report(&r), None);
    }
    let (b, ch) = (session.battery.unwrap(), session.charger.unwrap());
    assert_eq!((b.percent_kernel_layout, b.level_sdl_layout), (Some(60), Some(3)));
    assert_eq!((ch.connected, ch.charge_type, ch.state), (true, 2, 2));
}

#[test]
fn unplugging_leaves_nothing_behind() {
    for model in MODELS {
        let host = Host::start(Config::default());
        let mut pad = host.connect(model).unwrap();
        pad.press(Button::A).unwrap();
        host.wait_for(&mut pad, T, |s| s.buttons == xi::A).unwrap();
        pad.unplug().unwrap();
        assert!(until(&mut pad, |p| host.xbox(p).is_none()), "{model}: no ghost controller");
        pad.plug().unwrap();
        host.wait_for(&mut pad, T, |s| *s == XboxState::NEUTRAL).unwrap();
        // It works again, and the button is no longer held.
        pad.wait(ms(100)).unwrap();
        pad.press(Button::B).unwrap();
        host.wait_for(&mut pad, T, |s| s.buttons == xi::B).unwrap();
    }
}

#[test]
fn both_controllers_at_once_and_pause() {
    let host = Host::start(Config::default());
    let mut old = host.connect(Model::Shield2015).unwrap();
    let mut new = host.connect(Model::Shield2017).unwrap();
    old.press(Button::X).unwrap();
    new.press(Button::Y).unwrap();
    host.wait_for(&mut old, T, |s| s.buttons == xi::X).unwrap();
    host.wait_for(&mut new, T, |s| s.buttons == xi::Y).unwrap();
    host.send(Event::Pause);
    assert!(until(&mut old, |old| host.xbox(old).is_none() && host.xbox(&new).is_none()));
    assert!(until(&mut old, |old| !host.is_hidden(old) && !host.is_hidden(&new)), "given back to other programs");
}

#[test]
fn faults() {
    for model in MODELS {
        let mut d = Device::connect(Controller::new(model), NullLink).unwrap();
        d.run_text("truncate 5; press A; truncate off; drop 2; press B; press X; press Y; raw 7f 01").unwrap();
        let sent = d.take_sent();
        assert_eq!(sent.iter().map(|r| r.bytes.len()).collect::<Vec<_>>()[..1], [5]);
        assert_eq!(sent.len(), 3);
        let mut s = Session::for_model(&Config::default(), model);
        let seen: Vec<_> = sent.iter().map(|r| s.on_report(&r.bytes).map(|x| x.buttons)).collect();
        assert_eq!(seen, [None, Some(xi::A | xi::B | xi::X | xi::Y), None]);
        assert_eq!((s.counters.malformed_reports, s.counters.ignored_reports), (1, 1));

        // Jitter within the deadzone does not reach the game, and is the same every time.
        let noisy = || {
            let c = Controller::new(model).with_interval(Some(ms(4)));
            let mut d = Device::connect(c, NullLink).unwrap();
            d.run_text("noise 500; wait 1s").unwrap();
            d.take_sent()
        };
        let sent = noisy();
        assert_eq!(sent.len(), 250);
        assert_eq!(sent, noisy());
        assert!(sent.windows(2).any(|w| w[0].bytes[8..12] != w[1].bytes[8..12]));
        let mut s = Session::for_model(&Config::default(), model);
        for r in &sent {
            assert!(s.on_report(&r.bytes).is_none_or(|x| x == XboxState::NEUTRAL));
        }
    }
}

#[test]
fn scripts() {
    let mut d = Device::connect(Controller::new(Model::Shield2015), NullLink).unwrap();
    d.run_text(
        "tap A 100ms # a comment\nrepeat 2\n  press b & trigger right 1; wait 0.5s\n  neutral\nend\ntap volume-up lb\ndpad up-left",
    )
    .unwrap();
    let at: Vec<u128> = d.take_sent().iter().map(|r| r.at.as_millis()).collect();
    assert_eq!(at, [0, 100, 100, 600, 600, 1100, 1100, 1150, 1150]);

    for (text, line, part) in [
        ("press A\npress Q", 2, "'Q' is not a button"),
        ("wait 5", 1, "not a time"),
        ("wait -1s", 1, "not a time"),
        ("wait nans", 1, "not a time"),
        ("\n\nrepeat 2\ntap A", 3, "without 'end'"),
        ("end", 1, "without 'repeat'"),
        ("stick left 2 0", 1, "between -1 and 1"),
        ("trigger left NaN", 1, "between 0 and 1"),
        ("stick-raw left 70000 0", 1, "not a number that fits"),
        ("raw 1", 1, "pairs of hex digits"),
        ("press", 1, "which button"),
        ("press A &", 1, "missing"),
        ("battery 50", 1, "2015"),
        ("repeat 1000000\ntap A\nend", 3, "more than"),
        ("repeat 3; wait 3000s; end", 1, "longer than an hour"),
        ("jump", 1, "'jump' is not a command"),
    ] {
        let e = Script::parse(Model::Shield2015, text).expect_err(text);
        assert!(e.line == line && e.message.contains(part), "{text:?}: {e}");
    }
    let e = Script::parse(Model::Shield2017, "press volume-up").unwrap_err();
    assert!(e.message.contains("2017"), "{e}");
    Script::parse(Model::Shield2017, "touch 0.5 0.5").unwrap_err();
}

#[test]
fn a_refused_step_changes_nothing() {
    let mut c = Controller::new(Model::Shield2017);
    c.apply_all(&[Action::Press(Button::A), Action::Press(Button::VolumeUp)]).unwrap_err();
    assert!(!c.is_pressed(Button::A) && c.take_reports().is_empty());
}

#[test]
fn json_server() {
    let mut s = Server::default();
    let mut ask = |line: &str| -> serde_json::Value { serde_json::from_str(&s.handle(line)).unwrap() };
    for (model, pid) in [("2015", 0x7210), ("2017", 0x7214)] {
        let a = ask(&format!(r#"{{"id":"x","cmd":"connect","model":"{model}"}}"#));
        assert_eq!((&a["ok"], &a["id"], &a["product_id"]), (&true.into(), &"x".into(), &pid.into()), "{a}");
        let n = &a["controller"];
        let a = ask(&format!(
            r#"{{"cmd":"do","controller":{n},"script":"press A & trigger left 1; wait 10ms; release A"}}"#
        ));
        assert_eq!(a["reports"].as_array().unwrap().len(), 2, "{a}");
        assert_eq!(a["reports"][1]["at_ms"], 10.0);
        assert_eq!((&a["xbox"]["lt"], &a["xbox"]["buttons"]), (&255.into(), &serde_json::json!([])));
        let hex =
            if model == "2015" { "01 ffff 0080 0000".into() } else { format!("04 39 00 01 20 10{}", " 00".repeat(27)) };
        let a = ask(&format!(r#"{{"cmd":"output","controller":{n},"hex":"{hex}"}}"#));
        assert_eq!(a["rumble"]["left"], 1.0, "{a}");
        assert_eq!(a["reports"].as_array().unwrap().len(), if model == "2015" { 0 } else { 1 });
        let a = ask(&format!(r#"{{"cmd":"do","controller":{n},"script":"unplug"}}"#));
        assert_eq!((&a["xbox"], &a["plugged"]), (&serde_json::Value::Null, &false.into()));
        assert_eq!(ask(&format!(r#"{{"cmd":"disconnect","controller":{n}}}"#))["ok"], true);
        assert_eq!(ask(&format!(r#"{{"cmd":"state","controller":{n}}}"#))["ok"], false);
    }
    for bad in ["", "[]", "{", r#"{"cmd":"fly"}"#, r#"{"cmd":"connect"}"#, r#"{"cmd":"connect","model":"2016"}"#] {
        let a = ask(bad);
        assert!(a["ok"] == false && a["error"].is_string(), "{bad}: {a}");
    }
}
