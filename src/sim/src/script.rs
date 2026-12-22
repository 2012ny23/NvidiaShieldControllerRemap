//! Input described as text. The language is documented in `docs/simulator.md`.

use crate::controller::{Action, Button, Controller, Dpad, Side, SimError};
use crate::Model;
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Everything in one step happens at the same moment.
    Do(Vec<Action>),
    Wait(Duration),
    Unplug,
    Plug,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    /// 1-based.
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ScriptError {}

/// A parsed script: steps with the line each one came from.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Script {
    pub steps: Vec<(usize, Step)>,
}

/// Limits that keep a typo such as `repeat 1000000000` from using up the computer.
const MAX_STEPS: usize = 1_000_000;
const MAX_DURATION: Duration = Duration::from_secs(3600);
const DEFAULT_TAP: Duration = Duration::from_millis(50);

impl Script {
    /// Parses a script and checks that `model` can do everything in it.
    pub fn parse(model: Model, text: &str) -> Result<Script, ScriptError> {
        /// An unfinished `repeat`: how often, its line, and the steps before it.
        struct Block {
            times: usize,
            line: usize,
            before: Vec<(usize, Step)>,
        }
        let mut open: Vec<Block> = Vec::new();
        // The steps of the innermost open block, or of the script.
        let mut steps: Vec<(usize, Step)> = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line_no = i + 1;
            let err = |message: String| ScriptError { line: line_no, message };
            let code = line.split('#').next().unwrap_or_default();
            for statement in code.split(';') {
                let words: Vec<&str> = statement.split_whitespace().collect();
                match words.as_slice() {
                    [] => {}
                    ["repeat", n] => {
                        let times = n.parse().map_err(|_| err(format!("'{n}' is not a number of times")))?;
                        open.push(Block { times, line: line_no, before: std::mem::take(&mut steps) });
                    }
                    ["end"] => {
                        let Block { times, before, .. } =
                            open.pop().ok_or_else(|| err("'end' without 'repeat'".into()))?;
                        let block = std::mem::replace(&mut steps, before);
                        if block.len().saturating_mul(times).saturating_add(steps.len()) > MAX_STEPS {
                            return Err(err(format!("more than {MAX_STEPS} steps")));
                        }
                        for _ in 0..times {
                            steps.extend_from_slice(&block);
                        }
                    }
                    _ => {
                        for step in parse_statement(statement).map_err(&err)? {
                            if let Step::Do(actions) = &step {
                                for a in actions {
                                    Controller::check(model, a).map_err(|e: SimError| err(e.0))?;
                                }
                            }
                            steps.push((line_no, step));
                        }
                    }
                }
            }
        }
        if let Some(block) = open.pop() {
            return Err(ScriptError { line: block.line, message: "'repeat' without 'end'".into() });
        }
        let script = Script { steps };
        if script.duration() > MAX_DURATION {
            return Err(ScriptError { line: 1, message: "the script takes longer than an hour".into() });
        }
        Ok(script)
    }

    /// Total of all waits.
    pub fn duration(&self) -> Duration {
        self.steps.iter().fold(Duration::ZERO, |sum, (_, s)| match s {
            Step::Wait(d) => sum.saturating_add(*d),
            _ => sum,
        })
    }
}

fn parse_statement(statement: &str) -> Result<Vec<Step>, String> {
    let words: Vec<&str> = statement.split_whitespace().collect();
    match words.as_slice() {
        ["wait", d] => Ok(vec![Step::Wait(duration(d)?)]),
        ["plug"] => Ok(vec![Step::Plug]),
        ["unplug"] => Ok(vec![Step::Unplug]),
        ["tap", rest @ ..] => {
            let (names, time) = match rest.split_last() {
                Some((last, names)) if !names.is_empty() && Button::from_name(last).is_none() => {
                    (names, duration(last)?)
                }
                _ => (rest, DEFAULT_TAP),
            };
            let buttons = buttons(names)?;
            Ok(vec![
                Step::Do(buttons.iter().map(|b| Action::Press(*b)).collect()),
                Step::Wait(time),
                Step::Do(buttons.iter().map(|b| Action::Release(*b)).collect()),
            ])
        }
        _ => {
            let mut actions = Vec::new();
            for part in statement.split('&') {
                actions.extend(parse_actions(&part.split_whitespace().collect::<Vec<_>>())?);
            }
            Ok(vec![Step::Do(actions)])
        }
    }
}

fn parse_actions(words: &[&str]) -> Result<Vec<Action>, String> {
    Ok(vec![match words {
        ["press", names @ ..] => return Ok(buttons(names)?.into_iter().map(Action::Press).collect()),
        ["release", names @ ..] => return Ok(buttons(names)?.into_iter().map(Action::Release).collect()),
        ["neutral"] => Action::Neutral,
        ["dpad", d] => Action::Dpad(Dpad::from_name(d).ok_or_else(|| {
            format!(
                "'{d}' is not a D-pad direction (up, up-right, right, down-right, down, down-left, left, up-left, off)"
            )
        })?),
        ["stick", s, x, y] => Action::Stick(side(s)?, number(x)?, number(y)?),
        ["stick-raw", s, x, y] => Action::StickRaw(side(s)?, number(x)?, number(y)?),
        ["trigger", s, v] => Action::Trigger(side(s)?, number(v)?),
        ["trigger-raw", s, v] => Action::TriggerRaw(side(s)?, number(v)?),
        ["touch", "off"] => Action::TouchEnd,
        ["touch", x, y] => Action::Touch(number(x)?, number(y)?),
        ["touch-click", v] => Action::TouchClick(on_off(v)?),
        ["battery", p] => Action::Battery(number(p)?),
        ["charger", v] => Action::Charger(on_off(v)?),
        ["noise", "off"] => Action::Noise(0),
        ["noise", n] => Action::Noise(number(n)?),
        ["drop", n] => Action::DropReports(number(n)?),
        ["truncate", "off"] => Action::Truncate(None),
        ["truncate", n] => Action::Truncate(Some(number(n)?)),
        ["raw", bytes @ ..] => Action::Raw(parse_hex(&bytes.concat())?),
        [] => return Err("something is missing next to '&'".into()),
        [first, ..] => {
            return Err(format!(
                "'{first}' is not a command, or it needs something else after it: '{}'",
                words.join(" ")
            ))
        }
    }])
}

fn buttons(names: &[&str]) -> Result<Vec<Button>, String> {
    if names.is_empty() {
        return Err("which button?".into());
    }
    names.iter().map(|n| Button::from_name(n).ok_or_else(|| format!("'{n}' is not a button"))).collect()
}

fn side(s: &str) -> Result<Side, String> {
    match s {
        "left" => Ok(Side::Left),
        "right" => Ok(Side::Right),
        _ => Err(format!("'{s}' should be left or right")),
    }
}

fn on_off(s: &str) -> Result<bool, String> {
    match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("'{s}' should be on or off")),
    }
}

fn number<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("'{s}' is not a number that fits here"))
}

fn duration(s: &str) -> Result<Duration, String> {
    let bad = || format!("'{s}' is not a time such as 100ms or 1.5s");
    let (value, scale) =
        if let Some(v) = s.strip_suffix("ms") { (v, 0.001) } else { (s.strip_suffix('s').ok_or_else(bad)?, 1.0) };
    let seconds: f64 = value.parse::<f64>().map_err(|_| bad())? * scale;
    // Also refuses NaN and infinity.
    if !(0.0..=MAX_DURATION.as_secs_f64()).contains(&seconds) {
        return Err(bad());
    }
    Ok(Duration::from_secs_f64(seconds))
}

/// Hex bytes, with or without spaces.
pub(crate) fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    let digits: Vec<u32> = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_digit(16).ok_or_else(|| format!("'{c}' is not a hex digit")))
        .collect::<Result<_, _>>()?;
    if digits.is_empty() || digits.len() % 2 != 0 {
        return Err("expected pairs of hex digits, such as 01 ff".into());
    }
    Ok(digits.chunks(2).map(|d| (d[0] * 16 + d[1]) as u8).collect())
}
