//! The controller itself: input state, report encoding, and its answers to output reports.

use crate::Model;
use std::fmt;
use std::time::Duration;

/// Every button of either controller. The D-pad is separate ([`Dpad`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    L3,
    R3,
    Start,
    Back,
    Home,
    Nvidia,
    /// 2015 controller only.
    VolumeUp,
    /// 2015 controller only.
    VolumeDown,
}

impl Button {
    pub const ALL: [Button; 14] = [
        Button::A,
        Button::B,
        Button::X,
        Button::Y,
        Button::LB,
        Button::RB,
        Button::L3,
        Button::R3,
        Button::Start,
        Button::Back,
        Button::Home,
        Button::Nvidia,
        Button::VolumeUp,
        Button::VolumeDown,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Button::A => "A",
            Button::B => "B",
            Button::X => "X",
            Button::Y => "Y",
            Button::LB => "LB",
            Button::RB => "RB",
            Button::L3 => "L3",
            Button::R3 => "R3",
            Button::Start => "Start",
            Button::Back => "Back",
            Button::Home => "Home",
            Button::Nvidia => "Nvidia",
            Button::VolumeUp => "VolumeUp",
            Button::VolumeDown => "VolumeDown",
        }
    }

    /// Case-insensitive, and `volume-up` is the same as `VolumeUp`.
    pub fn from_name(name: &str) -> Option<Button> {
        let name = name.replace('-', "");
        Button::ALL.into_iter().find(|b| b.name().eq_ignore_ascii_case(&name))
    }

    /// Report byte and bit of this button, or `None` if the model does not have it.
    fn location(self, model: Model) -> Option<(usize, u8)> {
        let face = if model == Model::Shield2015 { 1 } else { 3 };
        Some(match (self, model) {
            (Button::A, _) => (face, 0x01),
            (Button::B, _) => (face, 0x02),
            (Button::X, _) => (face, 0x04),
            (Button::Y, _) => (face, 0x08),
            (Button::LB, _) => (face, 0x10),
            (Button::RB, _) => (face, 0x20),
            (Button::L3, _) => (face, 0x40),
            (Button::R3, _) => (face, 0x80),
            (Button::Start, Model::Shield2015) => (2, 0x02),
            (Button::VolumeUp, Model::Shield2015) => (2, 0x08),
            (Button::VolumeDown, Model::Shield2015) => (2, 0x10),
            (Button::Nvidia, Model::Shield2015) => (2, 0x20),
            (Button::Back, Model::Shield2015) => (2, 0x40),
            (Button::Home, Model::Shield2015) => (2, 0x80),
            (Button::Start, Model::Shield2017) => (4, 0x01),
            (Button::Home, Model::Shield2017) => (17, 0x01),
            (Button::Back, Model::Shield2017) => (17, 0x02),
            (Button::Nvidia, Model::Shield2017) => (17, 0x04),
            (Button::VolumeUp | Button::VolumeDown, Model::Shield2017) => return None,
        })
    }

    pub fn exists_on(self, model: Model) -> bool {
        self.location(model).is_some()
    }
}

/// D-pad position. The hat value on the wire is the discriminant; `Off` is sent as 128.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Dpad {
    Up = 0,
    UpRight = 1,
    Right = 2,
    DownRight = 3,
    Down = 4,
    DownLeft = 5,
    Left = 6,
    UpLeft = 7,
    #[default]
    Off = 128,
}

impl Dpad {
    pub const DIRECTIONS: [Dpad; 8] =
        [Dpad::Up, Dpad::UpRight, Dpad::Right, Dpad::DownRight, Dpad::Down, Dpad::DownLeft, Dpad::Left, Dpad::UpLeft];

    pub fn from_name(name: &str) -> Option<Dpad> {
        Some(match name.to_ascii_lowercase().replace('-', "").as_str() {
            "up" => Dpad::Up,
            "upright" => Dpad::UpRight,
            "right" => Dpad::Right,
            "downright" => Dpad::DownRight,
            "down" => Dpad::Down,
            "downleft" => Dpad::DownLeft,
            "left" => Dpad::Left,
            "upleft" => Dpad::UpLeft,
            "off" => Dpad::Off,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left = 0,
    Right = 1,
}

/// Anything that can be done to a controller. Scripts, the server and the convenience methods of
/// [`Device`](crate::Device) all end up here.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Press(Button),
    Release(Button),
    Dpad(Dpad),
    /// −1…1 each. Positive x is right, positive y is **up**.
    Stick(Side, f64, f64),
    /// Device units: 0–65535, centre 32768, larger y is **down**.
    StickRaw(Side, u16, u16),
    /// 0 (released) … 1 (fully pressed).
    Trigger(Side, f64),
    TriggerRaw(Side, u16),
    /// Finger on the touchpad, 0…1 from the top left. 2015 controller only.
    Touch(f64, f64),
    TouchEnd,
    TouchClick(bool),
    /// Lets go of everything.
    Neutral,
    /// Battery charge in percent, as reported on request. 2017 controller only.
    Battery(u8),
    /// Charging cable. 2017 controller only.
    Charger(bool),
    /// Random stick movement of up to this many device units in every report (0 = off).
    Noise(u16),
    /// Loses the next n state reports.
    DropReports(u32),
    /// Cuts every state report to n bytes (`None` = off).
    Truncate(Option<usize>),
    /// Sends these bytes as they are.
    Raw(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimError(pub String);

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SimError {}

/// What the motors are doing, 0…1 each.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rumble {
    /// Left motor: strong, low frequency.
    pub left: f64,
    /// Right motor: weak, high frequency.
    pub right: f64,
}

impl Rumble {
    pub fn is_off(&self) -> bool {
        self.left == 0.0 && self.right == 0.0
    }
}

const CENTER: u16 = 0x8000;
/// How many rumble changes are remembered.
const RUMBLE_HISTORY: usize = 1000;

/// A simulated SHIELD controller.
///
/// It performs no I/O and has no clock of its own: [`apply`](Self::apply) changes it,
/// [`advance`](Self::advance) lets time pass, [`take_reports`](Self::take_reports) returns what it
/// sent, and [`receive_output`](Self::receive_output) is what the computer sends to it. The same
/// calls always give the same bytes, including with noise.
#[derive(Debug, Clone)]
pub struct Controller {
    model: Model,
    report_len: usize,
    interval: Option<Duration>,
    motor_timeout: Option<Duration>,
    now: Duration,
    next_stream: Duration,

    pressed: Vec<Button>,
    dpad: Dpad,
    sticks: [(u16, u16); 2],
    triggers: [u16; 2],
    touch: Option<(f64, f64)>,
    touch_click: bool,

    counter: u8,
    battery: u8,
    charger: bool,
    led: u8,
    motors: (u16, u16),
    motors_set_at: Duration,
    rumble_history: Vec<(Duration, Rumble)>,

    noise: u16,
    rng: u64,
    drop: u32,
    truncate: Option<usize>,
    queue: Vec<Vec<u8>>,
}

impl Controller {
    pub fn new(model: Model) -> Controller {
        Controller {
            model,
            report_len: match model {
                Model::Shield2015 => 16,
                Model::Shield2017 => 33,
            },
            interval: None,
            motor_timeout: match model {
                Model::Shield2015 => None,
                Model::Shield2017 => Some(Duration::from_secs(1)),
            },
            now: Duration::ZERO,
            next_stream: Duration::ZERO,
            pressed: Vec::new(),
            dpad: Dpad::Off,
            sticks: [(CENTER, CENTER); 2],
            triggers: [0; 2],
            touch: None,
            touch_click: false,
            counter: 0,
            battery: 80,
            charger: false,
            led: 8,
            motors: (0, 0),
            motors_set_at: Duration::ZERO,
            rumble_history: Vec::new(),
            noise: 0,
            rng: 0x9E37_79B9_7F4A_7C15,
            drop: 0,
            truncate: None,
            queue: Vec::new(),
        }
    }

    /// Repeats the current state this often, in addition to every change. Off by default.
    pub fn with_interval(mut self, interval: Option<Duration>) -> Controller {
        self.interval = interval.map(|i| i.max(Duration::from_millis(1)));
        self.next_stream = self.now + self.interval.unwrap_or_default();
        self
    }

    /// 2017 controller: sends 18-byte reports, without the second trigger pair at bytes 19–22,
    /// instead of 33-byte ones. No effect on the 2015 controller.
    pub fn with_short_reports(mut self, short: bool) -> Controller {
        if self.model == Model::Shield2017 {
            self.report_len = if short { 18 } else { 33 };
        }
        self
    }

    /// How long the motors run after the last rumble report. `None` = until told to stop.
    pub fn with_motor_timeout(mut self, timeout: Option<Duration>) -> Controller {
        self.motor_timeout = timeout;
        self
    }

    pub fn model(&self) -> Model {
        self.model
    }

    pub fn vendor_id(&self) -> u16 {
        0x0955
    }

    pub fn product_id(&self) -> u16 {
        match self.model {
            Model::Shield2015 => 0x7210,
            Model::Shield2017 => 0x7214,
        }
    }

    /// The name the controller reports.
    pub fn name(&self) -> &'static str {
        match self.model {
            Model::Shield2015 => "NVIDIA Controller v01.03",
            Model::Shield2017 => "NVIDIA Controller v01.04",
        }
    }

    /// Simulated time since the controller was created.
    pub fn now(&self) -> Duration {
        self.now
    }

    pub fn is_pressed(&self, button: Button) -> bool {
        self.pressed.contains(&button)
    }

    pub fn rumble(&self) -> Rumble {
        let max = match self.model {
            Model::Shield2015 => 65535.0,
            Model::Shield2017 => 32.0,
        };
        Rumble { left: self.motors.0 as f64 / max, right: self.motors.1 as f64 / max }
    }

    /// Every change of the motors with its time, oldest first (the last 1000).
    pub fn rumble_history(&self) -> &[(Duration, Rumble)] {
        &self.rumble_history
    }

    /// Whether this model can do `action` and its numbers make sense.
    pub fn check(model: Model, action: &Action) -> Result<(), SimError> {
        let only = |wanted: Model, what: &str| {
            if model == wanted {
                Ok(())
            } else {
                Err(SimError(format!("the {model} controller has no {what}")))
            }
        };
        let within = |value: f64, min: f64, max: f64, what: &str| {
            // Also refuses NaN.
            if (min..=max).contains(&value) {
                Ok(())
            } else {
                Err(SimError(format!("{what} must be between {min} and {max}, not {value}")))
            }
        };
        match action {
            Action::Press(b) | Action::Release(b) if !b.exists_on(model) => {
                Err(SimError(format!("the {model} controller has no {} button", b.name())))
            }
            Action::Stick(_, x, y) => within(*x, -1.0, 1.0, "stick x").and(within(*y, -1.0, 1.0, "stick y")),
            Action::Trigger(_, v) => within(*v, 0.0, 1.0, "trigger"),
            Action::Touch(x, y) => only(Model::Shield2015, "touchpad")
                .and(within(*x, 0.0, 1.0, "touch x"))
                .and(within(*y, 0.0, 1.0, "touch y")),
            Action::TouchEnd | Action::TouchClick(_) => only(Model::Shield2015, "touchpad"),
            Action::Battery(p) => {
                only(Model::Shield2017, "battery report").and(within(*p as f64, 0.0, 100.0, "battery"))
            }
            Action::Charger(_) => only(Model::Shield2017, "charger report"),
            Action::Raw(bytes) if bytes.is_empty() || bytes.len() > 4096 => {
                Err(SimError("a raw report has 1 to 4096 bytes".into()))
            }
            _ => Ok(()),
        }
    }

    pub fn apply(&mut self, action: &Action) -> Result<(), SimError> {
        self.apply_all(std::slice::from_ref(action))
    }

    /// Does several things at the same moment, so that they arrive in one state report. If one of
    /// them is not possible, none is done.
    pub fn apply_all(&mut self, actions: &[Action]) -> Result<(), SimError> {
        for a in actions {
            Self::check(self.model, a)?;
        }
        let (mut state, mut touch) = (false, false);
        for a in actions {
            match a {
                Action::Press(b) => {
                    if !self.pressed.contains(b) {
                        self.pressed.push(*b);
                    }
                    state = true;
                }
                Action::Release(b) => {
                    self.pressed.retain(|p| p != b);
                    state = true;
                }
                Action::Dpad(d) => {
                    self.dpad = *d;
                    state = true;
                }
                Action::Stick(side, x, y) => {
                    self.sticks[*side as usize] = (stick_units(*x), stick_units(-*y));
                    state = true;
                }
                Action::StickRaw(side, x, y) => {
                    self.sticks[*side as usize] = (*x, *y);
                    state = true;
                }
                Action::Trigger(side, v) => {
                    self.triggers[*side as usize] = (v * 65535.0).round() as u16;
                    state = true;
                }
                Action::TriggerRaw(side, v) => {
                    self.triggers[*side as usize] = *v;
                    state = true;
                }
                Action::Touch(x, y) => {
                    self.touch = Some((*x, *y));
                    touch = true;
                }
                Action::TouchEnd => {
                    self.touch = None;
                    touch = true;
                }
                Action::TouchClick(down) => {
                    self.touch_click = *down;
                    touch = true;
                }
                Action::Neutral => {
                    touch |= self.touch.is_some() || self.touch_click;
                    self.let_go();
                    state = true;
                }
                Action::Battery(p) => self.battery = *p,
                Action::Charger(on) => self.charger = *on,
                Action::Noise(n) => self.noise = *n,
                Action::DropReports(n) => self.drop = *n,
                Action::Truncate(n) => self.truncate = *n,
                Action::Raw(bytes) => self.queue.push(bytes.clone()),
            }
        }
        if state {
            self.send_state();
        }
        if touch {
            self.queue.push(self.touch_report().to_vec());
        }
        Ok(())
    }

    fn let_go(&mut self) {
        self.pressed.clear();
        self.dpad = Dpad::Off;
        self.sticks = [(CENTER, CENTER); 2];
        self.triggers = [0; 2];
        self.touch = None;
        self.touch_click = false;
    }

    /// Losing the connection: nothing is held any more, the motors stop, unsent reports are lost.
    pub(crate) fn disconnected(&mut self) {
        self.let_go();
        self.queue.clear();
        self.set_motors(0, 0);
        self.next_stream = self.now + self.interval.unwrap_or_default();
    }

    /// Lets simulated time pass: repeats the state at the configured interval and stops the motors
    /// when they have not been refreshed.
    pub fn advance(&mut self, time: Duration) {
        let end = self.now + time;
        if let Some(interval) = self.interval {
            while self.next_stream <= end {
                self.now = self.next_stream.max(self.now);
                self.next_stream += interval;
                self.send_state();
            }
        }
        if let (Some(timeout), true) = (self.motor_timeout, self.motors != (0, 0)) {
            let stop = self.motors_set_at + timeout;
            if stop <= end {
                self.now = stop;
                self.set_motors(0, 0);
            }
        }
        self.now = end;
    }

    /// When the next repeated state report is due.
    pub(crate) fn next_report_in(&self) -> Option<Duration> {
        self.interval.map(|_| self.next_stream.saturating_sub(self.now))
    }

    /// The input reports sent since the last call, each including its report ID.
    pub fn take_reports(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.queue)
    }

    /// The state report for the current input, without noise or faults.
    pub fn state_report(&self) -> Vec<u8> {
        self.encode(self.sticks)
    }

    fn encode(&self, sticks: [(u16, u16); 2]) -> Vec<u8> {
        let mut r = vec![0u8; self.report_len];
        r[0] = 0x01;
        for b in &self.pressed {
            if let Some((byte, bit)) = b.location(self.model) {
                r[byte] |= bit;
            }
        }
        let mut put = |at: usize, v: u16| r[at..at + 2].copy_from_slice(&v.to_le_bytes());
        let [(lx, ly), (rx, ry)] = sticks;
        let [lt, rt] = self.triggers;
        match self.model {
            Model::Shield2015 => {
                put(4, lx);
                put(6, ly);
                put(8, rx);
                put(10, ry);
                put(12, lt);
                put(14, rt);
                r[3] = self.dpad as u8;
            }
            Model::Shield2017 => {
                put(5, lt);
                put(7, rt);
                put(9, lx);
                put(11, ly);
                put(13, rx);
                put(15, ry);
                if self.report_len >= 23 {
                    // SDL reads the triggers here.
                    put(19, lt);
                    put(21, rt);
                }
                r[1] = self.counter;
                r[2] = self.dpad as u8;
            }
        }
        r
    }

    /// The touchpad report of the 2015 controller. SDL reads x from 0x70 to 0xC0 and y from 0x40 to
    /// 0x55, bit 7 set when no finger is on the pad, and bit 0 for a click.
    fn touch_report(&self) -> [u8; 6] {
        let (x, y) = self.touch.unwrap_or_default();
        [
            0x02,
            if self.touch.is_none() { 0x80 } else { 0 } | self.touch_click as u8,
            0x70 + (x * 80.0).round() as u8,
            0,
            0x40 + (y * 21.0).round() as u8,
            0,
        ]
    }

    fn random_offset(&mut self) -> i32 {
        // xorshift64: repeatable, and good enough for jitter.
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng % (2 * self.noise as u64 + 1)) as i32 - self.noise as i32
    }

    fn send_state(&mut self) {
        self.counter = self.counter.wrapping_add(1);
        let mut sticks = self.sticks;
        if self.noise > 0 {
            for (x, y) in &mut sticks {
                *x = (*x as i32 + self.random_offset()).clamp(0, 65535) as u16;
                *y = (*y as i32 + self.random_offset()).clamp(0, 65535) as u16;
            }
        }
        if self.drop > 0 {
            self.drop -= 1;
            return;
        }
        let mut r = self.encode(sticks);
        if let Some(n) = self.truncate {
            r.truncate(n.max(1));
        }
        self.queue.push(r);
    }

    fn set_motors(&mut self, left: u16, right: u16) {
        self.motors_set_at = self.now;
        if self.motors != (left, right) {
            self.motors = (left, right);
            if self.rumble_history.len() == RUMBLE_HISTORY {
                self.rumble_history.remove(0);
            }
            self.rumble_history.push((self.now, self.rumble()));
        }
    }

    /// Handles an output report from the computer. Answers appear in
    /// [`take_reports`](Self::take_reports).
    ///
    /// A report the controller is not known to accept is an error and changes nothing. A real
    /// controller would stay silent, so this is how mistakes in a driver become visible.
    pub fn receive_output(&mut self, report: &[u8]) -> Result<(), SimError> {
        match self.model {
            Model::Shield2015 => self.output_2015(report),
            Model::Shield2017 => self.output_2017(report),
        }
    }

    fn output_2015(&mut self, r: &[u8]) -> Result<(), SimError> {
        if r.first() != Some(&0x01) || r.len() != 7 {
            return Err(SimError(format!("not a 7-byte rumble report 0x01: {}", hex(r))));
        }
        if r[5..] != [0, 0] {
            return Err(SimError(format!("the last two bytes of a rumble report must be 0: {}", hex(r))));
        }
        self.set_motors(u16::from_le_bytes([r[1], r[2]]), u16::from_le_bytes([r[3], r[4]]));
        Ok(())
    }

    fn output_2017(&mut self, r: &[u8]) -> Result<(), SimError> {
        if r.first() != Some(&0x04) || r.len() != 33 {
            return Err(SimError(format!("not a 33-byte host command 0x04: {}", hex(r))));
        }
        let command = r[1];
        let mut answer = [0u8; 33];
        answer[0] = 0x03;
        answer[1] = command;
        answer[2] = r[2];
        let p = &mut answer[3..];
        match command {
            // Firmware version
            0x01 => p[..2].copy_from_slice(&0x0104u16.to_le_bytes()),
            // LED: update flag, then 1 = off or 8 = on
            0x06 => {
                if r[3] != 0 {
                    if r[4] != 1 && r[4] != 8 {
                        return Err(SimError(format!("LED state must be 1 or 8, not {}", r[4])));
                    }
                    self.led = r[4];
                }
                p[0] = self.led;
            }
            // Battery: the kernel driver's layout, plus SDL's 0-5 level in the byte the kernel reserves
            0x07 => {
                let millivolts = (3300 + self.battery as u16 * 9).to_le_bytes();
                p[0..2].copy_from_slice(&millivolts);
                p[2] = (self.battery + 10) / 20;
                p[3..5].copy_from_slice(&903u16.to_le_bytes()); // thermistor, 25 degrees Celsius
                p[5..7].copy_from_slice(&millivolts);
                p[7..9].copy_from_slice(&millivolts);
                p[9..11].copy_from_slice(&millivolts);
                p[11] = self.battery;
            }
            // Board revision and serial number
            0x10 => {
                p[..2].copy_from_slice(&0x0100u16.to_le_bytes());
                p[2..16].copy_from_slice(b"SIMULATED00000");
            }
            // Haptics: update flag, left, right
            0x39 => {
                if r[3] != 0 {
                    if r[4] > 32 || r[5] > 32 {
                        return Err(SimError(format!("motor strength is 0 to 32, not {} and {}", r[4], r[5])));
                    }
                    self.set_motors(r[4] as u16, r[5] as u16);
                }
                p[0] = self.motors.0 as u8;
                p[1] = self.motors.1 as u8;
            }
            // Charger: connected, type (0 none, 2 normal), state (1 disabled, 2 charging, 3 full)
            0x3A => {
                let state = match (self.charger, self.battery) {
                    (false, _) => 1,
                    (true, 100) => 3,
                    (true, _) => 2,
                };
                p[..3].copy_from_slice(&[self.charger as u8, if self.charger { 2 } else { 0 }, state]);
            }
            _ => return Err(SimError(format!("unknown host command {command:#04x}"))),
        }
        self.queue.push(answer.to_vec());
        Ok(())
    }

    /// A HID report descriptor that declares this controller's reports, for creating a system
    /// device. It has the right IDs, sizes and collections, but is not a copy of the real one: the
    /// fields inside each report are declared as plain bytes.
    pub fn descriptor(&self) -> Vec<u8> {
        let state = (self.report_len - 1) as u8;
        match self.model {
            Model::Shield2015 => vec![
                0x05, 0x01, 0x15, 0x00, 0x09, 0x05, 0xA1, 0x01, // Generic Desktop, Game Pad
                0x85, 0x01, 0x06, 0x00, 0xFF, 0x09, 0x01, // report 1, vendor usage
                0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, state, 0x81, 0x02, // input
                0xA1, 0x01, 0x09, 0x02, 0x95, 0x06, 0x91, 0x02, 0xC0, // 6 bytes output
                0xC0, //
                0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, // Generic Desktop, Mouse
                0x85, 0x02, 0x06, 0x00, 0xFF, 0x09, 0x03, 0x95, 0x05, 0x81, 0x02, // report 2, 5 bytes
                0xC0,
            ],
            Model::Shield2017 => vec![
                0x05, 0x01, 0x09, 0x05, 0xA1, 0x01, // Generic Desktop, Game Pad
                0x85, 0x01, 0x06, 0x00, 0xFF, 0x09, 0x01, // report 1, vendor usage
                0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, state, 0x81, 0x02, // input
                0x85, 0x03, 0x09, 0x02, 0x95, 0x20, 0x81, 0x02, // report 3, 32 bytes input
                0x85, 0x04, 0x09, 0x03, 0x95, 0x20, 0x91, 0x02, // report 4, 32 bytes output
                0xC0,
            ],
        }
    }
}

/// −1…1 to device units, so that 0 is the centre and both ends are reached.
fn stick_units(v: f64) -> u16 {
    let span = if v < 0.0 { 32768.0 } else { 32767.0 };
    (32768.0 + v * span).round() as u16
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}
