//! Per-controller processing: report → mapped state, change detection, layout validation,
//! rumble and (experimental) battery bookkeeping.
//!
//! A `Session` is pure logic; it never performs I/O. The engine feeds it raw reports and
//! forwards what it returns.

use crate::config::Config;
use crate::ids::Model;
use crate::mapping::{Mapper, HOME_MASK};
use crate::protocol::{self, BatteryInfo, ChargerInfo};
use crate::remap::Remapper;
use crate::report::{min_state_report_len, parse_report_for, ParsedReport, RawState, ReportError};
use crate::rumble::RumbleState;
use crate::stick::CenterCalibrator;
use crate::xbox::XboxState;
use std::time::{Duration, Instant};

/// After this many state reports, all of them shorter than the model's layout needs, the device
/// is considered to use an unsupported layout.
pub const LAYOUT_PROBE_REPORTS: u32 = 50;
/// Consecutive malformed reports after which a device is released.
pub const MAX_CONSECUTIVE_MALFORMED: u32 = 500;
/// Battery query interval when `experimental.battery_query` is enabled.
pub const BATTERY_QUERY_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Health {
    Ok,
    /// The device's reports do not match the verified layout; release it.
    Unsupported(String),
}

/// Counters exposed in status output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    pub state_reports: u64,
    pub ignored_reports: u64,
    pub command_responses: u64,
    pub malformed_reports: u64,
    pub state_changes: u64,
}

#[derive(Debug, Clone)]
pub struct Session {
    model: Model,
    mapper: Mapper,
    remapper: Remapper,
    auto_center: bool,
    calibrators: [CenterCalibrator; 4],
    last_output: Option<XboxState>,
    last_raw: Option<RawState>,
    consecutive_malformed: u32,
    short_state_reports: u32,
    any_valid_state: bool,
    pub counters: Counters,
    pub rumble: RumbleState,
    rumble_strength: f64,
    /// What the game asked for, before `rumble_strength`.
    rumble_request: (u16, u16),
    pub battery: Option<BatteryInfo>,
    pub charger: Option<ChargerInfo>,
    battery_query: bool,
    last_battery_query: Option<Instant>,
    health: Health,
}

impl Session {
    /// A session for the 2017 controller.
    pub fn new(cfg: &Config) -> Session {
        Session::for_model(cfg, Model::Shield2017)
    }

    pub fn for_model(cfg: &Config, model: Model) -> Session {
        Session {
            model,
            mapper: Mapper::from_config(cfg),
            remapper: Remapper::from_config(&cfg.buttons),
            auto_center: cfg.sticks.auto_center,
            calibrators: Default::default(),
            last_output: None,
            last_raw: None,
            consecutive_malformed: 0,
            short_state_reports: 0,
            any_valid_state: false,
            counters: Counters::default(),
            rumble: RumbleState::new(model),
            rumble_strength: cfg.rumble.strength,
            rumble_request: (0, 0),
            battery: None,
            charger: None,
            battery_query: cfg.experimental.battery_query,
            last_battery_query: None,
            health: Health::Ok,
        }
    }

    /// Applies a new configuration without losing device state. Returns the current input under the
    /// new mapping if that differs: a controller may not repeat a state that does not change.
    pub fn reconfigure(&mut self, cfg: &Config) -> Option<XboxState> {
        self.mapper = Mapper::from_config(cfg);
        self.remapper = Remapper::from_config(&cfg.buttons);
        self.auto_center = cfg.sticks.auto_center;
        self.rumble_strength = cfg.rumble.strength;
        self.battery_query = cfg.experimental.battery_query;
        self.set_rumble(self.rumble_request.0, self.rumble_request.1);
        // After `invalidate_output` the last report says nothing about now; wait for the next one.
        self.last_output?;
        let raw = self.last_raw?;
        self.emit(&raw)
    }

    pub fn mapper(&self) -> &Mapper {
        &self.mapper
    }

    pub fn health(&self) -> &Health {
        &self.health
    }

    pub fn last_raw(&self) -> Option<&RawState> {
        self.last_raw.as_ref()
    }

    pub fn last_output(&self) -> Option<&XboxState> {
        self.last_output.as_ref()
    }

    /// Forces the next state report to be emitted even if unchanged (after a resume or when a
    /// virtual pad was recreated).
    pub fn invalidate_output(&mut self) {
        self.last_output = None;
    }

    fn emit(&mut self, raw: &RawState) -> Option<XboxState> {
        self.apply_auto_center(raw);
        self.output(raw, Instant::now())
    }

    /// Turbo changes the output without any input. Call it when [`Session::turbo_wait`] has passed.
    pub fn tick(&mut self, now: Instant) -> Option<XboxState> {
        self.remapper.next_change(now)?;
        // After `invalidate_output` the last report says nothing about now; wait for the next one.
        self.last_output?;
        let raw = self.last_raw?;
        self.output(&raw, now)
    }

    /// How long until [`Session::tick`] is needed, if a turbo button is held.
    pub fn turbo_wait(&self, now: Instant) -> Option<Duration> {
        self.last_output?;
        self.remapper.next_change(now)
    }

    fn output(&mut self, raw: &RawState, now: Instant) -> Option<XboxState> {
        let out = self.remapper.apply(self.mapper.map(raw), raw.buttons_system, HOME_MASK, now);
        if self.last_output == Some(out) {
            return None;
        }
        self.last_output = Some(out);
        self.counters.state_changes += 1;
        Some(out)
    }

    /// Feeds one raw input report. Returns `Some(state)` when the Xbox output changed.
    pub fn on_report(&mut self, buf: &[u8]) -> Option<XboxState> {
        match parse_report_for(self.model, buf) {
            Ok(ParsedReport::State(raw)) => {
                self.consecutive_malformed = 0;
                self.any_valid_state = true;
                self.counters.state_reports += 1;
                self.last_raw = Some(raw);
                self.emit(&raw)
            }
            Ok(ParsedReport::CommandResponse(resp)) => {
                // Report 0x03 never influences controller input.
                self.counters.command_responses += 1;
                if let Some(b) = protocol::parse_battery(&resp) {
                    self.battery = Some(b);
                } else if let Some(c) = protocol::parse_charger(&resp) {
                    self.charger = Some(c);
                }
                None
            }
            Ok(ParsedReport::Ignored { .. }) => {
                self.counters.ignored_reports += 1;
                None
            }
            Err(err) => {
                self.counters.malformed_reports += 1;
                self.consecutive_malformed += 1;
                if let ReportError::TruncatedState { .. } = err {
                    self.short_state_reports += 1;
                    if !self.any_valid_state && self.short_state_reports >= LAYOUT_PROBE_REPORTS {
                        self.health = Health::Unsupported(format!(
                            "{} state reports shorter than {} bytes; this is not the {} report layout",
                            self.short_state_reports,
                            min_state_report_len(self.model),
                            self.model
                        ));
                    }
                }
                if self.consecutive_malformed >= MAX_CONSECUTIVE_MALFORMED {
                    self.health = Health::Unsupported(format!(
                        "{} consecutive malformed reports (last: {err})",
                        self.consecutive_malformed
                    ));
                }
                None
            }
        }
    }

    fn apply_auto_center(&mut self, raw: &RawState) {
        if !self.auto_center {
            return;
        }
        let [lx, ly, rx, ry] = &mut self.calibrators;
        let (left, right) = (&mut self.mapper.left, &mut self.mapper.right);
        for (calibrator, value, center) in [
            (lx, raw.lx, &mut left.center_x),
            (ly, raw.ly, &mut left.center_y),
            (rx, raw.rx, &mut right.center_x),
            (ry, raw.ry, &mut right.center_y),
        ] {
            if let Some(c) = calibrator.feed(value) {
                *center = c;
            }
        }
    }

    /// Records a rumble request from the virtual pad (16-bit magnitudes).
    pub fn set_rumble(&mut self, strong: u16, weak: u16) {
        self.rumble_request = (strong, weak);
        // Left motor = strong/low-frequency, right motor = weak/high-frequency (as SDL and
        // the kernel driver do).
        self.rumble.set(
            protocol::motor_amplitude(self.model, strong, self.rumble_strength),
            protocol::motor_amplitude(self.model, weak, self.rumble_strength),
        );
    }

    /// Output reports that should be written to the device now (rumble, battery queries).
    pub fn pending_output(&mut self, now: Instant, rumble_enabled: bool) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        if rumble_enabled {
            if let Some(r) = self.rumble.poll(now) {
                out.push(r);
            }
        } else {
            // Rumble may have been switched off in the configuration while the motors were running.
            out.extend(self.rumble.suspend());
        }
        // The 2015 controller has no host commands.
        if self.battery_query
            && self.model == Model::Shield2017
            && self.last_battery_query.is_none_or(|t| now.duration_since(t) >= BATTERY_QUERY_INTERVAL)
        {
            self.last_battery_query = Some(now);
            out.push(protocol::simple_request(protocol::CMD_CHARGER).to_vec());
            out.push(protocol::simple_request(protocol::CMD_BATTERY).to_vec());
        }
        out
    }
}

/// One-line diagnostic rendering of a raw state and its mapped output, in the spirit of the
/// earlier implementation's debug output (`LXraw=… LTraw=… LT=…`).
pub fn diagnostic_line(raw: &RawState, out: &XboxState) -> String {
    let alt = match (raw.alt_lt, raw.alt_rt) {
        (Some(a), Some(b)) => format!(" alt19_22=({a},{b})"),
        _ => String::new(),
    };
    format!(
        "len={} hat={} b3={:#04x} b4={:#04x} b17={:#04x} LXraw={} LYraw={} RXraw={} RYraw={} LTraw={} RTraw={}{} \
         => buttons=[{}] LX={} LY={} RX={} RY={} LT={:.3} RT={:.3}",
        raw.len,
        raw.hat,
        raw.buttons_main,
        raw.buttons_start,
        raw.buttons_system,
        raw.lx,
        raw.ly,
        raw.rx,
        raw.ry,
        raw.lt,
        raw.rt,
        alt,
        out.pressed_names(),
        out.lx,
        out.ly,
        out.rx,
        out.ry,
        out.left_trigger_fine as f64 / 65535.0,
        out.right_trigger_fine as f64 / 65535.0,
    )
}
