//! `shield-sim`: the simulator on the command line.

use shield_sim::server::{parse_model, system_link, Server};
use shield_sim::{Controller, Device, Link, Model, NullLink, Script, Step};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::ExitCode;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::Duration;

const HELP: &str = "\
shield-sim: simulated NVIDIA SHIELD controllers

  shield-sim run FILE [options]    run a script ('-' reads it from standard input)
  shield-sim type [options]        type script lines and see what the controller sends
  shield-sim serve                 JSON lines on standard input and output, for other languages

Options:
  --model 2015|2017    which controller (default: 2017)
  --device             Linux, as root: create a device that every program can see
  --interval MS        also repeat the current state every MS milliseconds
  --short              2017: 18-byte reports instead of 33-byte ones

Every report is printed as time (ms) and bytes, which 'nvidiashieldcontrollerremap replay' can read.
A script looks like this:

  press A
  wait 100ms
  release A
  stick left 0.5 1 & trigger right 1

All commands are described in docs/simulator.md.";

struct Options {
    model: Model,
    device: bool,
    interval: Option<Duration>,
    short: bool,
    file: Option<String>,
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options { model: Model::Shield2017, device: false, interval: None, short: false, file: None };
    let mut args = args.iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--model" => o.model = parse_model(args.next().ok_or("--model needs 2015 or 2017")?)?,
            "--device" => o.device = true,
            "--short" => o.short = true,
            "--interval" => {
                let ms = args.next().and_then(|v| v.parse().ok()).filter(|ms| (1..=60_000).contains(ms));
                o.interval = Some(Duration::from_millis(ms.ok_or("--interval needs 1 to 60000")?));
            }
            f if o.file.is_none() && (f == "-" || !f.starts_with('-')) => o.file = Some(f.into()),
            other => return Err(format!("unexpected argument '{other}'")),
        }
    }
    Ok(o)
}

/// Prints everything a device does.
struct Printer {
    device: Device<Box<dyn Link>>,
    problems: usize,
    last_rumble: Option<Duration>,
}

impl Printer {
    fn connect(o: &Options) -> Result<Printer, String> {
        let link = if o.device { system_link()? } else { Box::new(NullLink) as Box<dyn Link> };
        let controller = Controller::new(o.model).with_short_reports(o.short).with_interval(o.interval);
        let device = Device::connect(controller, link).map_err(|e| e.to_string())?;
        println!("# {} connected", device.controller().name());
        Ok(Printer { device, problems: 0, last_rumble: None })
    }

    fn print(&mut self) -> io::Result<()> {
        let mut out = io::stdout().lock();
        for r in self.device.take_sent() {
            let bytes: Vec<String> = r.bytes.iter().map(|b| format!("{b:02x}")).collect();
            writeln!(out, "{:.1} IN {}", r.at.as_secs_f64() * 1000.0, bytes.join(" "))?;
        }
        for (at, rumble) in self.device.controller().rumble_history() {
            if self.last_rumble.is_none_or(|last| *at > last) {
                let ms = at.as_secs_f64() * 1000.0;
                writeln!(out, "# {ms:.1} rumble left={:.2} right={:.2}", rumble.left, rumble.right)?;
                self.last_rumble = Some(*at);
            }
        }
        for p in &self.device.problems()[self.problems..] {
            writeln!(out, "# PROBLEM: {p}")?;
        }
        self.problems = self.device.problems().len();
        out.flush()
    }

    fn run(&mut self, text: &str) -> Result<(), String> {
        let script = Script::parse(self.device.controller().model(), text).map_err(|e| e.to_string())?;
        for (_, step) in &script.steps {
            match step {
                // Print while waiting, not only afterwards.
                Step::Wait(time) if self.device.link().realtime() => {
                    let mut left = *time;
                    while !left.is_zero() {
                        let part = left.min(Duration::from_millis(20));
                        self.device.wait(part).map_err(|e| e.to_string())?;
                        self.print().map_err(|e| e.to_string())?;
                        left -= part;
                    }
                }
                step => self.device.step(step).map_err(|e| e.to_string())?,
            }
            self.print().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// Lines of standard input, read in the background so that devices keep working meanwhile.
fn input_lines() -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn run(args: &[String]) -> Result<(), String> {
    let (command, rest) = args.split_first().map(|(c, r)| (c.as_str(), r)).unwrap_or(("help", &[]));
    match command {
        "run" => {
            let o = parse_options(rest)?;
            let file = o.file.as_deref().ok_or("which file? ('-' for standard input)")?;
            let mut text = String::new();
            if file == "-" {
                io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
            } else {
                text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            }
            // Before connecting, so that a mistake is found first.
            Script::parse(o.model, &text).map_err(|e| format!("{file}: {e}"))?;
            Printer::connect(&o)?.run(&text)
        }
        "type" => {
            let o = parse_options(rest)?;
            if let Some(f) = o.file {
                return Err(format!("unexpected argument '{f}'"));
            }
            let mut p = Printer::connect(&o)?;
            if io::stdin().is_terminal() {
                println!("# try: tap A   (Ctrl+D ends)");
            }
            let lines = input_lines();
            loop {
                match lines.recv_timeout(Duration::from_millis(2)) {
                    Ok(line) => {
                        if let Err(e) = p.run(&line) {
                            println!("# {e}");
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        p.device.service().map_err(|e| e.to_string())?;
                        p.print().map_err(|e| e.to_string())?;
                    }
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                }
            }
        }
        "serve" => {
            if let Some(a) = rest.first() {
                return Err(format!("unexpected argument '{a}'"));
            }
            let mut server = Server::default();
            let lines = input_lines();
            loop {
                match lines.recv_timeout(Duration::from_millis(2)) {
                    Ok(line) if line.trim().is_empty() => {}
                    Ok(line) => {
                        let mut out = io::stdout().lock();
                        // The client is gone when this fails.
                        if writeln!(out, "{}", server.handle(&line)).and_then(|()| out.flush()).is_err() {
                            return Ok(());
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => server.service(),
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                }
            }
        }
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            Ok(())
        }
        other => Err(format!("unknown command '{other}'; see 'shield-sim help'")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("shield-sim: {e}");
            ExitCode::FAILURE
        }
    }
}
