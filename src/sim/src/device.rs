//! A simulated controller connected to something.

use crate::controller::{Action, Button, Controller, Dpad, Side, SimError};
use crate::script::{Script, Step};
use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};

/// Where a simulated controller is connected.
pub trait Link {
    fn plug(&mut self, controller: &Controller) -> io::Result<()>;
    fn unplug(&mut self) -> io::Result<()>;
    /// Delivers one input report.
    fn send(&mut self, report: &[u8]) -> io::Result<()>;
    /// Output reports that arrived since the last call. Must not block.
    fn receive(&mut self) -> io::Result<Vec<Vec<u8>>>;
    /// Whether waiting takes real time. If not, waits are instant and only the simulated clock moves.
    fn realtime(&self) -> bool {
        true
    }
}

impl Link for Box<dyn Link> {
    fn plug(&mut self, controller: &Controller) -> io::Result<()> {
        (**self).plug(controller)
    }
    fn unplug(&mut self) -> io::Result<()> {
        (**self).unplug()
    }
    fn send(&mut self, report: &[u8]) -> io::Result<()> {
        (**self).send(report)
    }
    fn receive(&mut self) -> io::Result<Vec<Vec<u8>>> {
        (**self).receive()
    }
    fn realtime(&self) -> bool {
        (**self).realtime()
    }
}

/// Connected to nothing. For looking at the reports themselves ([`Device::take_sent`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct NullLink;

impl Link for NullLink {
    fn plug(&mut self, _: &Controller) -> io::Result<()> {
        Ok(())
    }
    fn unplug(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn send(&mut self, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
    fn receive(&mut self) -> io::Result<Vec<Vec<u8>>> {
        Ok(Vec::new())
    }
    fn realtime(&self) -> bool {
        false
    }
}

/// An input report and when it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentReport {
    pub at: Duration,
    pub bytes: Vec<u8>,
}

/// How many sent reports and problems are remembered.
const MAX_LOG: usize = 1_000_000;
const MAX_PROBLEMS: usize = 1000;
/// How often a waiting device looks for output reports.
const SERVICE_INTERVAL: Duration = Duration::from_millis(2);

/// A [`Controller`] connected through a [`Link`].
///
/// Everything happens inside calls to it: output reports such as rumble are only handled during
/// [`wait`](Self::wait), [`service`](Self::service) or an input change.
pub struct Device<L: Link> {
    controller: Controller,
    link: L,
    plugged: bool,
    last: Instant,
    sent: VecDeque<SentReport>,
    problems: Vec<String>,
}

fn io_error(e: SimError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, e)
}

impl<L: Link> Device<L> {
    /// Connects a controller.
    pub fn connect(controller: Controller, mut link: L) -> io::Result<Device<L>> {
        link.plug(&controller)?;
        Ok(Device {
            controller,
            link,
            plugged: true,
            last: Instant::now(),
            sent: VecDeque::new(),
            problems: Vec::new(),
        })
    }

    pub fn controller(&self) -> &Controller {
        &self.controller
    }

    pub fn link(&self) -> &L {
        &self.link
    }

    pub fn is_plugged(&self) -> bool {
        self.plugged
    }

    /// The input reports sent since the last call (at most the newest million).
    pub fn take_sent(&mut self) -> Vec<SentReport> {
        std::mem::take(&mut self.sent).into()
    }

    /// Output reports that the controller would not have understood: driver mistakes.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Handles waiting output reports and sends what is due. Returns immediately.
    pub fn service(&mut self) -> io::Result<()> {
        if self.link.realtime() {
            let now = Instant::now();
            self.controller.advance(now.duration_since(self.last));
            self.last = now;
        }
        // Before the output reports, so that input goes out in the order it was made.
        self.flush()?;
        if self.plugged {
            for report in self.link.receive()? {
                if let Err(e) = self.controller.receive_output(&report) {
                    if self.problems.len() < MAX_PROBLEMS {
                        self.problems.push(e.0);
                    }
                }
            }
        }
        self.flush()
    }

    fn flush(&mut self) -> io::Result<()> {
        let at = self.controller.now();
        for bytes in self.controller.take_reports() {
            if self.plugged {
                self.link.send(&bytes)?;
                if self.sent.len() == MAX_LOG {
                    self.sent.pop_front();
                }
                self.sent.push_back(SentReport { at, bytes });
            }
        }
        Ok(())
    }

    /// Several changes at the same moment, in one report.
    pub fn apply_all(&mut self, actions: &[Action]) -> io::Result<()> {
        self.service()?;
        self.controller.apply_all(actions).map_err(io_error)?;
        self.service()
    }

    pub fn apply(&mut self, action: Action) -> io::Result<()> {
        self.apply_all(&[action])
    }

    pub fn press(&mut self, button: Button) -> io::Result<()> {
        self.apply(Action::Press(button))
    }

    pub fn release(&mut self, button: Button) -> io::Result<()> {
        self.apply(Action::Release(button))
    }

    pub fn dpad(&mut self, direction: Dpad) -> io::Result<()> {
        self.apply(Action::Dpad(direction))
    }

    /// −1…1 each, positive y is up.
    pub fn stick(&mut self, side: Side, x: f64, y: f64) -> io::Result<()> {
        self.apply(Action::Stick(side, x, y))
    }

    /// 0…1.
    pub fn trigger(&mut self, side: Side, value: f64) -> io::Result<()> {
        self.apply(Action::Trigger(side, value))
    }

    /// Lets go of everything.
    pub fn neutral(&mut self) -> io::Result<()> {
        self.apply(Action::Neutral)
    }

    /// Sends an output report to the controller directly, as if the computer had. The answers are
    /// sent like any other input report.
    pub fn receive_output(&mut self, report: &[u8]) -> Result<(), SimError> {
        self.controller.receive_output(report)?;
        self.service().map_err(|e| SimError(e.to_string()))
    }

    /// Lets time pass, while handling output reports.
    pub fn wait(&mut self, time: Duration) -> io::Result<()> {
        if self.link.realtime() {
            let end = Instant::now() + time;
            loop {
                self.service()?;
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Ok(());
                }
                std::thread::sleep(left.min(SERVICE_INTERVAL));
            }
        }
        // One repeated report at a time, so that each is recorded with its own time.
        let mut left = time;
        while let Some(due) = self.controller.next_report_in().filter(|due| *due <= left) {
            self.controller.advance(due);
            left -= due;
            self.service()?;
        }
        self.controller.advance(left);
        self.service()
    }

    /// Pulls the plug. Everything is let go and the motors stop.
    pub fn unplug(&mut self) -> io::Result<()> {
        if self.plugged {
            self.service()?;
            self.link.unplug()?;
            self.plugged = false;
            self.controller.disconnected();
        }
        Ok(())
    }

    pub fn plug(&mut self) -> io::Result<()> {
        if !self.plugged {
            self.controller.disconnected();
            self.link.plug(&self.controller)?;
            self.plugged = true;
        }
        Ok(())
    }

    pub fn step(&mut self, step: &Step) -> io::Result<()> {
        match step {
            Step::Do(actions) => self.apply_all(actions),
            Step::Wait(time) => self.wait(*time),
            Step::Plug => self.plug(),
            Step::Unplug => self.unplug(),
        }
    }

    pub fn run(&mut self, script: &Script) -> io::Result<()> {
        script.steps.iter().try_for_each(|(_, step)| self.step(step))
    }

    /// Parses and runs a script.
    pub fn run_text(&mut self, text: &str) -> io::Result<()> {
        let script =
            Script::parse(self.controller.model(), text).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        self.run(&script)
    }
}

impl<L: Link> Drop for Device<L> {
    fn drop(&mut self) {
        let _ = self.unplug();
    }
}
