//! Bugs found by driving the driver with the simulator. Each test failed before its fix.

use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::Event;
use nvidiashieldcontrollerremap_core::session::Session;
use nvidiashieldcontrollerremap_core::xbox::buttons as xi;
use shield_sim::{Action, Button, Controller, Device, Host, MemoryLink, Model, Side, XboxState};
use std::time::{Duration, Instant};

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

/// Lets time pass until something is true. How long that takes depends on how busy the computer is,
/// so tests wait for a result instead of a fixed time.
fn until(pad: &mut Device<MemoryLink>, what: &str, mut done: impl FnMut(&Device<MemoryLink>) -> bool) {
    let end = Instant::now() + T;
    while !done(pad) {
        assert!(Instant::now() < end, "{}: {what}: {:?}", pad.controller().model(), pad.controller().rumble_history());
        pad.wait(ms(1)).unwrap();
    }
}

fn off(pad: &Device<MemoryLink>) -> bool {
    pad.controller().rumble().is_off()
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
        let mut cfg = with_rumble();
        cfg.buttons.nvidia_button_as_guide = false;
        let host = Host::start(cfg);
        let mut pad = host.connect(model).unwrap();
        pad.press(Button::Nvidia).unwrap();
        pad.stick(Side::Left, 0.2, 0.0).unwrap();
        host.wait_for(&mut pad, T, |s| s.lx > 0 && s.buttons == 0).unwrap();
        host.rumble(&pad, 0xFFFF, 0);
        until(&mut pad, "full rumble", |p| p.controller().rumble().left == 1.0);

        let mut cfg = with_rumble();
        cfg.rumble.strength = 0.25;
        cfg.sticks.deadzone = 20000;
        cfg.buttons.nvidia_button_as_guide = true;
        host.send(Event::Reload(Box::new(cfg)));
        host.wait_for(&mut pad, T, |s| *s == XboxState { buttons: xi::GUIDE, ..XboxState::NEUTRAL }).unwrap();
        until(&mut pad, "a quarter of it", |p| (p.controller().rumble().left - 0.25).abs() < 0.001);
    }
}

#[test]
fn motors_are_off_during_sleep() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        host.rumble(&pad, 0xFFFF, 0xFFFF);
        until(&mut pad, "rumble", |p| !off(p));
        host.send(Event::Suspending);
        until(&mut pad, "off for sleep", off);
        let changes = pad.controller().rumble_history().len();
        pad.wait(ms(600)).unwrap();
        assert_eq!(pad.controller().rumble_history().len(), changes, "{model}: not refreshed");
        // The game never stopped asking.
        host.send(Event::Resumed);
        until(&mut pad, "on again", |p| !off(p));
    }
}

#[test]
fn a_short_rumble_is_felt_on_an_idle_controller() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        for i in 1..=10 {
            // Over before the driver can look, as when the computer is busy.
            host.rumble(&pad, 0xFFFF, 0);
            host.rumble(&pad, 0, 0);
            until(&mut pad, "on and off", |p| p.controller().rumble_history().len() == 2 * i);
        }
    }
}

#[test]
fn a_failed_write_does_not_end_rumble() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        host.rumble(&pad, 0xFFFF, 0);
        until(&mut pad, "rumble", |p| !off(p));
        // The request to stop is lost. The 2015 controller would rumble until unplugged.
        host.fail_writes(&pad, 1);
        host.rumble(&pad, 0, 0);
        until(&mut pad, "stopped", off);
        host.rumble(&pad, 0xFFFF, 0);
        until(&mut pad, "still works", |p| !off(p));
        assert!(host.status().controllers[0].rumble_enabled);

        // A controller that takes nothing is left alone, and its input keeps working.
        host.fail_writes(&pad, u32::MAX);
        until(&mut pad, "given up", |_| !host.status().controllers[0].rumble_enabled);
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

#[test]
fn plugged_in_while_paused_is_not_hidden() {
    for m in MODELS {
        let h = Host::start(Config::default());
        let mut p = h.connect(m).unwrap();
        p.unplug().unwrap();
        until(&mut p, "gone", |_| h.status().controllers.is_empty());
        h.send(Event::Pause);
        until(&mut p, "paused", |_| h.status().paused);
        p.plug().unwrap();
        until(&mut p, "listed", |_| phases(&h).starts_with("paused"));
        assert!(!h.is_hidden(&p), "{m}: status says '{}' but hidden from every program", phases(&h));
    }
}

#[test]
fn reload_hide_off_shows_controller() {
    let h = Host::start(Config::default());
    let mut p = h.connect(Model::Shield2017).unwrap();
    assert!(h.is_hidden(&p));
    let mut c = Config::default();
    c.general.hide_physical = false;
    h.send(Event::Reload(Box::new(c)));
    until(&mut p, "status hidden no", |_| {
        h.status().controllers.first().is_some_and(|c| c.phase == "active" && !c.hidden)
    });
    assert!(!h.is_hidden(&p), "status says hidden: no, but it is hidden");
}

#[test]
fn released_controller_is_explained_in_summary() {
    let h = Host::start(Config::default());
    let mut p = h.connect(Model::Shield2017).unwrap();
    for _ in 0..60 {
        p.apply(Action::Raw(vec![1; 16])).unwrap();
    }
    until(&mut p, "released", |_| !h.status().notes.is_empty());
    let s = h.status().to_summary();
    assert!(s.contains("released"));
}

#[test]
fn a_failed_write_at_exit_still_stops_the_motors() {
    for model in MODELS {
        let host = Host::start(with_rumble());
        let mut pad = host.connect(model).unwrap();
        host.rumble(&pad, 0xFFFF, 0xFFFF);
        until(&mut pad, "rumble", |p| !off(p));
        host.fail_writes(&pad, 1);
        drop(host);
        pad.wait(Duration::from_millis(5)).unwrap();
        assert!(off(&pad), "{model}");
    }
}

fn phases(host: &Host) -> String {
    host.status().controllers.iter().map(|c| c.phase.clone()).collect::<Vec<_>>().join(",")
}

#[test]
fn turbo_repeats_without_new_input_and_stops() {
    let mut cfg = Config::from_toml("[buttons]\nturbo = ['a']\nturbo_rate = 20\n[buttons.remap]\na = 'b'\n").unwrap();
    cfg.rumble.enabled = false;
    for model in MODELS {
        let host = Host::start(cfg.clone());
        let mut pad = host.connect(model).unwrap();
        pad.press(Button::A).unwrap();
        until(&mut pad, "repeats", |p| host.xbox_history(p).iter().filter(|s| s.buttons == xi::B).count() >= 5);
        pad.release(Button::A).unwrap();
        host.wait_for(&mut pad, T, |s| s.buttons == 0).unwrap();
        pad.wait(Duration::from_millis(100)).unwrap();
        assert_eq!(host.xbox(&pad).unwrap().buttons, 0, "{model}");
    }
}

/// A controller that does not repeat its state: what is pressed right after waking up must arrive and stay.
#[test]
fn press_right_after_resume() {
    let h = Host::start(Config::default());
    let mut p = h.connect(Model::Shield2017).unwrap();
    let mut lost = 0;
    for i in 0..20 {
        h.send(Event::Suspending);
        p.wait(ms(150)).unwrap();
        h.send(Event::Resumed);
        p.wait(ms(2 + i % 10)).unwrap();
        p.press(Button::A).unwrap();
        p.wait(ms(150)).unwrap();
        lost += (h.xbox(&p).unwrap().buttons != xi::A) as u32;
        p.neutral().unwrap();
        p.wait(ms(20)).unwrap();
    }
    assert_eq!(lost, 0, "of 20 held buttons were released again");
}
