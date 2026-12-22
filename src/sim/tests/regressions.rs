//! Bugs found by driving the driver with the simulator. Each test failed before its fix.

use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::Event;
use nvidiashieldcontrollerremap_core::session::Session;
use nvidiashieldcontrollerremap_core::xbox::buttons as xi;
use shield_sim::{Action, Button, Controller, Host, Model, Side, XboxState};
use std::time::Duration;

const T: Duration = Duration::from_secs(5);
const MODELS: [Model; 2] = [Model::Shield2015, Model::Shield2017];

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn with_rumble() -> Config {
    let mut cfg = Config::default();
    cfg.rumble.enabled = true;
    cfg
}

/// Moves the left stick through raw positions and returns what a game sees at the end.
fn left_stick(s: &mut Session, c: &mut Controller, positions: impl IntoIterator<Item = (u16, u16)>) -> (i16, i16) {
    for (x, y) in positions {
        c.apply(&Action::StickRaw(Side::Left, x, y)).unwrap();
        for r in c.take_reports() {
            s.on_report(&r);
        }
    }
    let out = s.last_output().unwrap();
    (out.lx, out.ly)
}

#[test]
fn auto_center_keeps_full_range() {
    for model in MODELS {
        for rescale in [true, false] {
            for center in [30268u16, 35268] {
                let mut cfg = Config::default();
                cfg.sticks.auto_center = true;
                cfg.sticks.rescale = rescale;
                let (mut s, mut c) = (Session::for_model(&cfg, model), Controller::new(model));
                let rest = (0..40).map(|i| (center + i % 2, center + i % 2));
                assert_eq!(left_stick(&mut s, &mut c, rest), (0, 0));
                assert_eq!(left_stick(&mut s, &mut c, [(0, 0)]), (-32768, 32767), "{model} {center} {rescale}");
                assert_eq!(left_stick(&mut s, &mut c, [(65535, 65535)]), (32767, -32768), "{model} {center} {rescale}");
            }
        }
    }
}

#[test]
fn auto_center_does_not_mistake_a_slow_push_for_rest() {
    for model in MODELS {
        for step in [50u16, 100, 187, 300, 399] {
            let mut cfg = Config::default();
            cfg.sticks.auto_center = true;
            let (mut s, mut c) = (Session::for_model(&cfg, model), Controller::new(model));
            left_stick(&mut s, &mut c, (0..60).map(|i| (32768 + i * step, 32768)));
            // Just outside the deadzone on both sides: only right if the centre did not move.
            assert!(left_stick(&mut s, &mut c, [(32768 + 1900, 32768)]).0 > 0, "{model} {step}");
            assert!(left_stick(&mut s, &mut c, [(32768 - 1900, 32768)]).0 < 0, "{model} {step}");
        }
    }
}

#[test]
fn new_settings_apply_to_what_is_already_held() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        pad.press(Button::Nvidia).unwrap();
        pad.stick(Side::Left, 0.2, 0.0).unwrap();
        host.wait_for(&mut pad, T, |s| s.lx > 0 && s.buttons == 0).unwrap();
        host.rumble(&pad, 0xFFFF, 0);
        pad.wait(ms(100)).unwrap();
        assert_eq!(pad.controller().rumble().left, 1.0);

        let mut cfg = with_rumble();
        cfg.rumble.strength = 0.25;
        cfg.sticks.deadzone = 20000;
        cfg.buttons.nvidia_button_as_guide = true;
        host.send(Event::Reload(Box::new(cfg)));
        host.wait_for(&mut pad, T, |s| *s == XboxState { buttons: xi::GUIDE, ..XboxState::NEUTRAL }).unwrap();
        pad.wait(ms(100)).unwrap();
        assert!((pad.controller().rumble().left - 0.25).abs() < 0.001, "{model}: {:?}", pad.controller().rumble());
    }
}

#[test]
fn motors_are_off_during_sleep() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        host.rumble(&pad, 0xFFFF, 0xFFFF);
        pad.wait(ms(100)).unwrap();
        assert!(!pad.controller().rumble().is_off());
        host.send(Event::Suspending);
        pad.wait(ms(200)).unwrap();
        assert!(pad.controller().rumble().is_off(), "{model}");
        pad.wait(ms(600)).unwrap();
        assert!(pad.controller().rumble().is_off(), "{model}: not refreshed");
        // The game never stopped asking.
        host.send(Event::Resumed);
        pad.wait(ms(200)).unwrap();
        assert!(!pad.controller().rumble().is_off(), "{model}");
    }
}

#[test]
fn a_short_rumble_is_felt_on_an_idle_controller() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        for i in 1..=10 {
            host.rumble(&pad, 0xFFFF, 0);
            pad.wait(ms(35)).unwrap();
            host.rumble(&pad, 0, 0);
            pad.wait(ms(65)).unwrap();
            assert_eq!(pad.controller().rumble_history().len(), 2 * i, "{model}: on and off");
        }
    }
}

#[test]
fn a_failed_write_does_not_end_rumble() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        host.rumble(&pad, 0xFFFF, 0);
        pad.wait(ms(100)).unwrap();
        // The request to stop is lost. The 2015 controller would rumble until unplugged.
        host.fail_writes(&pad, 1);
        host.rumble(&pad, 0, 0);
        pad.wait(ms(900)).unwrap();
        assert!(pad.controller().rumble().is_off(), "{model}");
        host.rumble(&pad, 0xFFFF, 0);
        pad.wait(ms(100)).unwrap();
        assert!(!pad.controller().rumble().is_off(), "{model}: rumble still works");
        assert!(host.status().controllers[0].rumble_enabled);

        // A controller that takes nothing is left alone, and its input keeps working.
        host.fail_writes(&pad, u32::MAX);
        pad.wait(ms(2000)).unwrap();
        assert!(!host.status().controllers[0].rumble_enabled, "{model}");
        pad.press(Button::A).unwrap();
        host.wait_for(&mut pad, T, |s| s.buttons == xi::A).unwrap();
    }
}

#[test]
fn nothing_is_written_when_rumble_is_off() {
    for model in MODELS {
        let mut s = Session::for_model(&Config::default(), model);
        s.set_rumble(0xFFFF, 0xFFFF);
        assert!(s.pending_output(std::time::Instant::now(), false).is_empty());
        assert_eq!(s.rumble.stop_request(), None, "{model}: not at the end either");
    }
}
