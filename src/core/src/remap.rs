//! Optional changes on top of the verified mapping: other buttons, turbo and a second layout.
//!
//! Works on the finished [`XboxState`], so the verified mapping itself stays untouched and both
//! controller models behave the same. Without settings, [`Remapper::apply`] changes nothing.
//! `browser/chrome/core.js` (`customize`) follows the same rules.
//!
//! * **remap**: a button acts as another one, or as nothing. Several buttons may act as the same one.
//! * **turbo**: while the button is held, what it does is pressed and released over and over.
//! * **layer**: while the layer button is held, other buttons follow a second table. Buttons that
//!   are not in it keep their normal function. The layer button itself then does nothing else.

use crate::config::Buttons;
use crate::mapping::NVIDIA_MASK;
use crate::xbox::{buttons as xb, XboxState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// A button of the controller, or what it acts as. The names are those of an Xbox controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    Back,
    Start,
    #[serde(alias = "ls")]
    L3,
    #[serde(alias = "rs")]
    R3,
    Up,
    Down,
    Left,
    Right,
    #[serde(alias = "guide")]
    Home,
    /// Only on the SHIELD controller; an Xbox controller has no such button.
    Nvidia,
    /// Only as a target: the button does nothing.
    None,
}

/// Number of physical buttons, triggers included.
const COUNT: usize = Button::None as usize;

/// In the order of [`Button`], with the output bit. The triggers and NVIDIA have none.
const SOURCES: [(Button, u16); COUNT] = [
    (Button::A, xb::A),
    (Button::B, xb::B),
    (Button::X, xb::X),
    (Button::Y, xb::Y),
    (Button::Lb, xb::LEFT_SHOULDER),
    (Button::Rb, xb::RIGHT_SHOULDER),
    (Button::Lt, 0),
    (Button::Rt, 0),
    (Button::Back, xb::BACK),
    (Button::Start, xb::START),
    (Button::L3, xb::LEFT_THUMB),
    (Button::R3, xb::RIGHT_THUMB),
    (Button::Up, xb::DPAD_UP),
    (Button::Down, xb::DPAD_DOWN),
    (Button::Left, xb::DPAD_LEFT),
    (Button::Right, xb::DPAD_RIGHT),
    (Button::Home, xb::GUIDE),
    (Button::Nvidia, 0),
];

/// A trigger counts as a pressed button above this (XInput's own threshold, 0-255).
pub const TRIGGER_PRESSED: u8 = 30;

pub type ButtonTable = BTreeMap<Button, Button>;

/// Checks the `[buttons]` settings.
pub fn validate(cfg: &Buttons) -> Result<(), String> {
    for (name, table) in [("remap", &cfg.remap), ("layer", &cfg.layer)] {
        if table.contains_key(&Button::None) {
            return Err(format!("buttons.{name}: 'none' is not a button; use it on the right side"));
        }
        if table.values().any(|t| *t == Button::Nvidia) {
            return Err(format!("buttons.{name}: a button cannot act as 'nvidia', which Xbox controllers do not have"));
        }
    }
    if cfg.turbo.contains(&Button::None) || cfg.layer_button == Some(Button::None) {
        return Err("buttons: 'none' is not a button".into());
    }
    if !(1.0..=20.0).contains(&cfg.turbo_rate) {
        return Err("buttons.turbo_rate must be between 1 and 20 presses per second".into());
    }
    if !cfg.layer.is_empty() && cfg.layer_button.is_none() {
        return Err("buttons.layer needs buttons.layer_button, the button that you hold to use it".into());
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Remapper {
    active: bool,
    normal: [Button; COUNT],
    layer: [Button; COUNT],
    layer_button: Option<Button>,
    turbo: [bool; COUNT],
    /// Half a turbo period: how long a press or a release lasts.
    turbo_half: Duration,
    /// Since when each turbo button is held.
    held_since: [Option<Instant>; COUNT],
}

impl Remapper {
    pub fn from_config(cfg: &Buttons) -> Remapper {
        let mut normal = SOURCES.map(|(b, _)| b);
        normal[Button::Nvidia as usize] = if cfg.nvidia_button_as_guide { Button::Home } else { Button::None };
        let set = |table: &mut [Button; COUNT], changes: &ButtonTable| {
            for (from, to) in changes {
                if let Some(t) = table.get_mut(*from as usize) {
                    *t = *to;
                }
            }
        };
        set(&mut normal, &cfg.remap);
        let mut layer = normal;
        set(&mut layer, &cfg.layer);
        let mut turbo = [false; COUNT];
        for b in &cfg.turbo {
            if let Some(t) = turbo.get_mut(*b as usize) {
                *t = true;
            }
        }
        Remapper {
            active: !cfg.remap.is_empty() || !cfg.turbo.is_empty() || cfg.layer_button.is_some(),
            normal,
            layer,
            layer_button: cfg.layer_button,
            turbo,
            turbo_half: Duration::from_secs_f64(0.5 / cfg.turbo_rate.clamp(1.0, 20.0)),
            held_since: [None; COUNT],
        }
    }

    /// `system` is the raw byte with the Home and NVIDIA buttons, `home_mask` its Home bit.
    pub fn apply(&mut self, state: XboxState, system: u8, home_mask: u8, now: Instant) -> XboxState {
        if !self.active {
            return state;
        }
        // (as 0-255, as 0-65535, counts as pressed)
        let digital = |on: bool| if on { (255u8, 65535u16, true) } else { (0, 0, false) };
        let analog = |v: u8, fine: u16| (v, fine, v > TRIGGER_PRESSED);
        let input = |b: Button, bit: u16| match b {
            Button::Lt => analog(state.left_trigger, state.left_trigger_fine),
            Button::Rt => analog(state.right_trigger, state.right_trigger_fine),
            // Not from `state`, where the NVIDIA button may be in it as well.
            Button::Home => digital(system & home_mask != 0),
            Button::Nvidia => digital(system & NVIDIA_MASK != 0),
            _ => digital(state.buttons & bit != 0),
        };
        let layer_on = self.layer_button.is_some_and(|b| input(b, SOURCES[b as usize].1).2);
        let table = if layer_on { &self.layer } else { &self.normal };

        let mut out = XboxState {
            buttons: 0,
            left_trigger: 0,
            left_trigger_fine: 0,
            right_trigger: 0,
            right_trigger_fine: 0,
            ..state
        };
        for (i, (source, bit)) in SOURCES.into_iter().enumerate() {
            let (value, fine, pressed) = input(source, bit);
            if self.turbo[i] {
                if !pressed {
                    self.held_since[i] = None;
                } else {
                    let since = *self.held_since[i].get_or_insert(now);
                    if self.half_periods(since, now) % 2 == 1 {
                        continue;
                    }
                }
            }
            if self.layer_button == Some(source) {
                continue;
            }
            match table[i] {
                Button::Lt => {
                    out.left_trigger = out.left_trigger.max(value);
                    out.left_trigger_fine = out.left_trigger_fine.max(fine);
                }
                Button::Rt => {
                    out.right_trigger = out.right_trigger.max(value);
                    out.right_trigger_fine = out.right_trigger_fine.max(fine);
                }
                Button::Nvidia | Button::None => {}
                target if pressed => out.buttons |= SOURCES[target as usize].1,
                _ => {}
            }
        }
        out
    }

    fn half_periods(&self, since: Instant, now: Instant) -> u128 {
        now.saturating_duration_since(since).as_nanos() / self.turbo_half.as_nanos().max(1)
    }

    /// How long until turbo presses or releases something next. `None` if no turbo button is held.
    pub fn next_change(&self, now: Instant) -> Option<Duration> {
        self.held_since
            .iter()
            .flatten()
            .map(|since| {
                let next = self.turbo_half * (self.half_periods(*since, now) as u32).saturating_add(1);
                (*since + next).saturating_duration_since(now)
            })
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::mapping::HOME_MASK;

    fn remapper(toml: &str) -> Remapper {
        Remapper::from_config(&Config::from_toml(toml).unwrap().buttons)
    }

    fn pressed(buttons: u16) -> XboxState {
        XboxState { buttons, lx: 1234, ..XboxState::NEUTRAL }
    }

    fn run(r: &mut Remapper, buttons: u16) -> XboxState {
        r.apply(pressed(buttons), 0, HOME_MASK, Instant::now())
    }

    #[test]
    fn the_source_table_is_in_order() {
        for (i, (b, _)) in SOURCES.into_iter().enumerate() {
            assert_eq!(b as usize, i);
        }
    }

    #[test]
    fn nothing_changes_without_settings() {
        let mut r = remapper("");
        for bit in 0..16 {
            let s = pressed(1 << bit);
            assert_eq!(r.apply(s, 0xFF, HOME_MASK, Instant::now()), s);
        }
    }

    #[test]
    fn unlisted_buttons_keep_their_function() {
        // A table that changes only the NVIDIA button: everything else must come out as it went in.
        let mut r = remapper("[buttons.remap]\nnvidia = 'a'\n");
        for (mask, name) in xb::NAMES {
            let system = if mask == xb::GUIDE { HOME_MASK } else { 0 };
            assert_eq!(r.apply(pressed(mask), system, HOME_MASK, Instant::now()), pressed(mask), "{name}");
        }
        let s = XboxState {
            left_trigger: 7,
            left_trigger_fine: 1800,
            right_trigger: 200,
            right_trigger_fine: 51400,
            ..pressed(0)
        };
        assert_eq!(r.apply(s, 0, HOME_MASK, Instant::now()), s);
        assert_eq!(r.apply(pressed(0), NVIDIA_MASK, HOME_MASK, Instant::now()), pressed(xb::A));
    }

    #[test]
    fn swap_disable_and_triggers() {
        let mut r = remapper("[buttons.remap]\na='b'\nb='a'\nx='none'\nlb='lt'\nlt='y'\nrt='lt'\nguide='start'\n");
        assert_eq!(run(&mut r, xb::A).buttons, xb::B);
        assert_eq!(run(&mut r, xb::A | xb::B).buttons, xb::A | xb::B);
        assert_eq!(run(&mut r, xb::X).buttons, 0);
        let s = run(&mut r, xb::LEFT_SHOULDER);
        assert_eq!((s.buttons, s.left_trigger, s.left_trigger_fine), (0, 255, 65535));
        // A trigger that acts as a button needs a real press; one that acts as a trigger stays analog.
        let t = |l: u8, r: u8| XboxState {
            left_trigger: l,
            left_trigger_fine: l as u16 * 257,
            right_trigger: r,
            right_trigger_fine: r as u16 * 257,
            ..XboxState::NEUTRAL
        };
        assert_eq!(r.apply(t(30, 0), 0, HOME_MASK, Instant::now()), XboxState::NEUTRAL);
        assert_eq!(r.apply(t(31, 0), 0, HOME_MASK, Instant::now()).buttons, xb::Y);
        assert_eq!(r.apply(t(0, 9), 0, HOME_MASK, Instant::now()), t(9, 0));
        assert_eq!(r.apply(pressed(xb::GUIDE), HOME_MASK, HOME_MASK, Instant::now()).buttons, xb::START);
    }

    #[test]
    fn nvidia_as_guide_and_home_stay_apart() {
        let mut r = remapper("[buttons]\nnvidia_button_as_guide = true\n[buttons.remap]\nhome = 'none'\n");
        assert_eq!(r.apply(pressed(xb::GUIDE), NVIDIA_MASK, HOME_MASK, Instant::now()).buttons, xb::GUIDE);
        assert_eq!(r.apply(pressed(xb::GUIDE), HOME_MASK, HOME_MASK, Instant::now()).buttons, 0);
    }

    #[test]
    fn layer() {
        let mut r = remapper("[buttons]\nlayer_button='lb'\n[buttons.remap]\nb='x'\n[buttons.layer]\na='up'\n");
        assert_eq!(run(&mut r, xb::A).buttons, xb::A);
        assert_eq!(run(&mut r, xb::LEFT_SHOULDER).buttons, 0);
        assert_eq!(run(&mut r, xb::LEFT_SHOULDER | xb::A).buttons, xb::DPAD_UP);
        // Not in the layer: as usual, including the normal remap.
        assert_eq!(run(&mut r, xb::LEFT_SHOULDER | xb::B).buttons, xb::X);
        // Letting go of the layer button first leaves nothing stuck.
        assert_eq!(run(&mut r, xb::A).buttons, xb::A);
        assert_eq!(run(&mut r, 0).buttons, 0);
    }

    #[test]
    fn turbo() {
        let mut r = remapper("[buttons]\nturbo=['a']\nturbo_rate=10\n[buttons.remap]\na='y'\n");
        let t0 = Instant::now();
        let at = |r: &mut Remapper, ms: u64, b: u16| {
            r.apply(pressed(b), 0, HOME_MASK, t0 + Duration::from_millis(ms)).buttons
        };
        assert_eq!(r.next_change(t0), None);
        for (ms, want) in [(0, xb::Y), (49, xb::Y), (51, 0), (99, 0), (101, xb::Y), (151, 0), (1001, xb::Y)] {
            assert_eq!(at(&mut r, ms, xb::A), want, "{ms}");
        }
        assert_eq!(r.next_change(t0 + Duration::from_millis(1010)), Some(Duration::from_millis(40)));
        assert_eq!(at(&mut r, 1060, xb::A | xb::B), xb::B, "other buttons are not affected");
        assert_eq!(at(&mut r, 1070, 0), 0);
        assert_eq!(r.next_change(t0), None);
        assert_eq!(at(&mut r, 1080, xb::A), xb::Y, "a new press starts pressed");
    }

    #[test]
    fn mistakes_are_explained() {
        for (toml, part) in [
            ("[buttons.remap]\nq='a'\n", "unknown variant"),
            ("[buttons.remap]\nnone='a'\n", "not a button"),
            ("[buttons.remap]\na='nvidia'\n", "nvidia"),
            ("[buttons]\nturbo=['none']\n", "not a button"),
            ("[buttons]\nturbo_rate=0\n", "turbo_rate"),
            ("[buttons]\nturbo_rate=nan\n", "turbo_rate"),
            ("[buttons.layer]\na='b'\n", "layer_button"),
        ] {
            let e = Config::from_toml(toml).unwrap_err();
            assert!(e.contains(part), "{toml}: {e}");
        }
    }
}
