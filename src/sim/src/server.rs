//! The simulator for other programming languages: one JSON object per line in, one per line out.
//! The messages are documented in `docs/simulator.md`.

use crate::controller::{hex, Controller};
use crate::device::{Device, Link, NullLink};
use crate::script::{parse_hex, Script, Step};
use crate::Model;
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::session::Session;
use nvidiashieldcontrollerremap_core::XboxState;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub fn parse_model(name: &str) -> Result<Model, String> {
    match name {
        "2015" => Ok(Model::Shield2015),
        "2017" => Ok(Model::Shield2017),
        _ => Err(format!("model must be 2015 or 2017, not '{name}'")),
    }
}

/// The kernel link where there is one.
pub fn system_link() -> Result<Box<dyn Link>, String> {
    #[cfg(target_os = "linux")]
    return Ok(Box::new(crate::uhid::UhidLink::new()));
    #[cfg(not(target_os = "linux"))]
    Err("a system device can only be created on Linux".into())
}

struct Entry {
    device: Device<Box<dyn Link>>,
    session: Session,
    problems_told: usize,
}

impl Entry {
    /// Feeds what was sent to the driver's decoder and returns it.
    fn sent(&mut self) -> Vec<Value> {
        let sent = self.device.take_sent();
        for r in &sent {
            self.session.on_report(&r.bytes);
        }
        sent.iter().map(|r| json!({"at_ms": ms(r.at), "hex": hex(&r.bytes)})).collect()
    }

    fn state(&mut self) -> Map<String, Value> {
        let c = self.device.controller();
        let rumble = c.rumble();
        let mut m = Map::new();
        m.insert("at_ms".into(), json!(ms(c.now())));
        m.insert("plugged".into(), json!(self.device.is_plugged()));
        let output = self.session.last_output().copied().unwrap_or(XboxState::NEUTRAL);
        m.insert("xbox".into(), if self.device.is_plugged() { xbox_json(&output) } else { Value::Null });
        m.insert("rumble".into(), json!({"left": rumble.left, "right": rumble.right}));
        let problems = self.device.problems();
        m.insert("problems".into(), json!(problems[self.problems_told.min(problems.len())..]));
        self.problems_told = problems.len();
        m
    }
}

fn ms(d: Duration) -> f64 {
    d.as_micros() as f64 / 1000.0
}

pub fn xbox_json(s: &XboxState) -> Value {
    use nvidiashieldcontrollerremap_core::xbox::buttons::NAMES;
    let pressed: Vec<&str> = NAMES.iter().filter(|(bit, _)| s.pressed(*bit)).map(|(_, name)| *name).collect();
    json!({"buttons": pressed, "lt": s.left_trigger, "rt": s.right_trigger,
           "lx": s.lx, "ly": s.ly, "rx": s.rx, "ry": s.ry})
}

/// The controllers of one client.
#[derive(Default)]
pub struct Server {
    controllers: BTreeMap<u64, Entry>,
    last_number: u64,
}

impl Server {
    /// Answers one request line. Never fails: errors are answers too.
    pub fn handle(&mut self, line: &str) -> String {
        let request: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => return json!({"ok": false, "error": format!("not JSON: {e}")}).to_string(),
        };
        let mut answer = match self.answer(&request) {
            Ok(mut m) => {
                m.insert("ok".into(), json!(true));
                m
            }
            Err(e) => Map::from_iter([("ok".to_string(), json!(false)), ("error".to_string(), json!(e))]),
        };
        if let Some(id) = request.get("id") {
            answer.insert("id".into(), id.clone());
        }
        Value::Object(answer).to_string()
    }

    /// Lets controllers with a system device answer the computer and repeat their reports. Call
    /// this every few milliseconds between requests.
    pub fn service(&mut self) {
        for e in self.controllers.values_mut() {
            // An error comes back with the next request that needs the device.
            let _ = e.device.service();
            // Nobody asked for these.
            e.sent();
        }
    }

    fn answer(&mut self, request: &Value) -> Result<Map<String, Value>, String> {
        let command = request.get("cmd").and_then(Value::as_str).ok_or("'cmd' is missing")?;
        match command {
            "connect" => self.connect(request),
            "do" => {
                let number = self.number(request)?;
                let text = request.get("script").and_then(Value::as_str).ok_or("'script' is missing")?;
                self.run(number, text)
            }
            "output" => {
                let number = self.number(request)?;
                let bytes = parse_hex(request.get("hex").and_then(Value::as_str).ok_or("'hex' is missing")?)?;
                let entry = self.entry(number)?;
                entry.device.receive_output(&bytes).map_err(|e| e.0)?;
                let reports = entry.sent();
                let mut m = entry.state();
                m.insert("reports".into(), json!(reports));
                Ok(m)
            }
            "state" => {
                let number = self.number(request)?;
                Ok(self.entry(number)?.state())
            }
            "disconnect" => {
                let number = self.number(request)?;
                self.controllers.remove(&number);
                Ok(Map::new())
            }
            other => Err(format!("unknown cmd '{other}' (connect, do, output, state, disconnect)")),
        }
    }

    fn number(&self, request: &Value) -> Result<u64, String> {
        let n = request.get("controller").and_then(Value::as_u64).ok_or("'controller' is missing")?;
        if self.controllers.contains_key(&n) {
            Ok(n)
        } else {
            Err(format!("there is no controller {n}"))
        }
    }

    fn entry(&mut self, number: u64) -> Result<&mut Entry, String> {
        self.controllers.get_mut(&number).ok_or_else(|| format!("there is no controller {number}"))
    }

    fn connect(&mut self, request: &Value) -> Result<Map<String, Value>, String> {
        let model = match request.get("model") {
            Some(Value::String(s)) => parse_model(s)?,
            Some(Value::Number(n)) => parse_model(&n.to_string())?,
            _ => return Err("'model' is missing (2015 or 2017)".into()),
        };
        let flag = |name: &str| match request.get(name) {
            None | Some(Value::Null) => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("'{name}' must be true or false")),
        };
        let interval = match request.get("interval_ms") {
            None | Some(Value::Null) => None,
            Some(v) => match v.as_u64() {
                Some(n) if (1..=60_000).contains(&n) => Some(Duration::from_millis(n)),
                _ => return Err("'interval_ms' must be 1 to 60000".into()),
            },
        };
        let link = if flag("device")? { system_link()? } else { Box::new(NullLink) as Box<dyn Link> };
        let controller = Controller::new(model).with_short_reports(flag("short_reports")?).with_interval(interval);
        let mut m = Map::new();
        m.insert("name".into(), json!(controller.name()));
        m.insert("vendor_id".into(), json!(controller.vendor_id()));
        m.insert("product_id".into(), json!(controller.product_id()));
        m.insert("descriptor".into(), json!(hex(&controller.descriptor())));
        let device = Device::connect(controller, link).map_err(|e| e.to_string())?;
        let session = Session::for_model(&Config::default(), model);
        self.last_number += 1;
        self.controllers.insert(self.last_number, Entry { device, session, problems_told: 0 });
        m.insert("controller".into(), json!(self.last_number));
        Ok(m)
    }

    fn run(&mut self, number: u64, text: &str) -> Result<Map<String, Value>, String> {
        let entry = self.entry(number)?;
        let model = entry.device.controller().model();
        let script = Script::parse(model, text).map_err(|e| e.to_string())?;
        entry.sent();
        let mut reports = Vec::new();
        for (_, step) in &script.steps {
            let entry = self.entry(number)?;
            match step {
                Step::Wait(time) if entry.device.link().realtime() => {
                    // Keep the other controllers alive meanwhile.
                    let end = Instant::now() + *time;
                    loop {
                        for (n, e) in &mut self.controllers {
                            let result = e.device.service();
                            if *n == number {
                                result.map_err(|e| e.to_string())?;
                            } else {
                                e.sent();
                            }
                        }
                        let left = end.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            break;
                        }
                        std::thread::sleep(left.min(Duration::from_millis(2)));
                    }
                }
                step => entry.device.step(step).map_err(|e| e.to_string())?,
            }
            let entry = self.entry(number)?;
            reports.extend(entry.sent());
            if !entry.device.is_plugged() {
                entry.session = Session::for_model(&Config::default(), model);
            }
        }
        let mut m = self.entry(number)?.state();
        m.insert("reports".into(), json!(reports));
        Ok(m)
    }
}
