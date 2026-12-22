//! Rumble forwarding state machine.
//!
//! Turns "the game wants motors at (strong, weak)" into a minimal stream of rumble reports:
//!
//! * a request is sent immediately when the amplitudes change;
//! * while any motor is running the request is re-sent every [`REFRESH_INTERVAL`] because the
//!   controller stops its motors on its own after a while (SDL re-sends every 500 ms for the
//!   same reason);
//! * when the game stops rumble a single stop request (0, 0) is sent;
//! * requests are rate limited to one per [`MIN_INTERVAL`] to protect the Bluetooth link.

use crate::ids::Model;
use crate::protocol::{motor_max, rumble_report};
use std::time::{Duration, Instant};

pub const REFRESH_INTERVAL: Duration = Duration::from_millis(400);
pub const MIN_INTERVAL: Duration = Duration::from_millis(8);

/// Where a virtual pad keeps the game's rumble until the engine takes it. Only the latest level
/// counts, except that a rumble that is over before the engine looked is still played briefly.
#[derive(Debug, Clone, Default)]
pub struct RumbleInbox {
    missed: Option<(u16, u16)>,
    latest: Option<(u16, u16)>,
}

impl RumbleInbox {
    pub fn put(&mut self, strong: u16, weak: u16) {
        let level = (strong, weak);
        if level == (0, 0) {
            self.missed = self.latest.filter(|l| *l != (0, 0)).or(self.missed);
        }
        self.latest = Some(level);
    }

    pub fn take(&mut self) -> Option<(u16, u16)> {
        self.missed.take().or_else(|| self.latest.take())
    }
}

#[derive(Debug, Clone)]
pub struct RumbleState {
    model: Model,
    wanted: (u16, u16),
    sent: Option<(u16, u16)>,
    last_send: Option<Instant>,
    /// The last request may not have reached the controller.
    lost: bool,
}

impl Default for RumbleState {
    fn default() -> Self {
        Self::new(Model::default())
    }
}

impl RumbleState {
    pub fn new(model: Model) -> Self {
        RumbleState { model, wanted: (0, 0), sent: None, last_send: None, lost: false }
    }

    /// Records the desired amplitudes (0–[`motor_max`] each).
    pub fn set(&mut self, left: u16, right: u16) {
        let max = motor_max(self.model);
        self.wanted = (left.min(max), right.min(max));
    }

    pub fn wanted(&self) -> (u16, u16) {
        self.wanted
    }

    pub fn is_active(&self) -> bool {
        self.wanted != (0, 0) || self.may_be_running()
    }

    /// Whether the controller has yet to be told the wanted amplitudes.
    pub fn is_unsent(&self) -> bool {
        self.lost || self.sent.unwrap_or((0, 0)) != self.wanted
    }

    fn may_be_running(&self) -> bool {
        self.sent.is_some_and(|s| s != (0, 0) || self.lost)
    }

    /// The last request could not be written, so it has to be sent again.
    pub fn write_failed(&mut self) {
        self.lost = true;
    }

    /// Returns the next request to send, if any.
    pub fn poll(&mut self, now: Instant) -> Option<Vec<u8>> {
        if let Some(last) = self.last_send {
            if now.duration_since(last) < MIN_INTERVAL {
                return None;
            }
        }
        let changed = self.lost || self.sent != Some(self.wanted);
        let refresh = self.wanted != (0, 0) && self.last_send.is_none_or(|l| now.duration_since(l) >= REFRESH_INTERVAL);
        // Never send an initial "stop" when nothing has ever been started.
        let first_stop = self.sent.is_none() && self.wanted == (0, 0);
        if (changed && !first_stop) || refresh {
            self.sent = Some(self.wanted);
            self.lost = false;
            self.last_send = Some(now);
            return Some(rumble_report(self.model, self.wanted.0, self.wanted.1));
        }
        None
    }

    /// Request that stops running motors while rumble is switched off. Remembers what the game
    /// wants, so that rumble continues when it is switched on again.
    pub fn suspend(&mut self) -> Option<Vec<u8>> {
        if !self.may_be_running() {
            return None;
        }
        self.sent = Some((0, 0));
        self.lost = false;
        Some(rumble_report(self.model, 0, 0))
    }

    /// Request that stops the motors, if they may be running (used on shutdown/disconnect).
    pub fn stop_request(&mut self) -> Option<Vec<u8>> {
        self.wanted = (0, 0);
        self.suspend()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_on_change_refreshes_and_stops() {
        let t0 = Instant::now();
        let mut r = RumbleState::default();
        assert!(r.poll(t0).is_none(), "nothing to do initially");
        r.set(10, 20);
        let p = r.poll(t0).unwrap();
        assert_eq!((p[4], p[5]), (10, 20));
        assert!(r.poll(t0 + Duration::from_millis(100)).is_none());
        let p = r.poll(t0 + Duration::from_millis(450)).unwrap();
        assert_eq!((p[4], p[5]), (10, 20), "refresh while running");
        r.set(0, 0);
        let p = r.poll(t0 + Duration::from_millis(460)).unwrap();
        assert_eq!((p[4], p[5]), (0, 0));
        assert!(r.poll(t0 + Duration::from_millis(2000)).is_none(), "no refresh when stopped");
    }

    #[test]
    fn rate_limited() {
        let t0 = Instant::now();
        let mut r = RumbleState::default();
        r.set(5, 5);
        assert!(r.poll(t0).is_some());
        r.set(6, 6);
        assert!(r.poll(t0 + Duration::from_millis(1)).is_none());
        assert!(r.poll(t0 + Duration::from_millis(10)).is_some());
    }

    #[test]
    fn stop_request_only_when_needed() {
        let mut r = RumbleState::default();
        assert!(r.stop_request().is_none());
        r.set(1, 0);
        let _ = r.poll(Instant::now());
        assert!(r.stop_request().is_some());
        assert!(r.stop_request().is_none());
        // Wanted by the game, but never sent because rumble is off.
        r.set(5, 5);
        assert!(r.stop_request().is_none());
    }

    #[test]
    fn inbox_keeps_a_rumble_that_is_already_over() {
        let mut i = RumbleInbox::default();
        assert_eq!(i.take(), None);
        i.put(1, 0);
        i.put(2, 0);
        assert_eq!((i.take(), i.take()), (Some((2, 0)), None), "only the latest level");
        i.put(3, 0);
        i.put(0, 0);
        i.put(0, 0);
        assert_eq!((i.take(), i.take(), i.take()), (Some((3, 0)), Some((0, 0)), None));
    }

    #[test]
    fn lost_requests_are_sent_again() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut r = RumbleState::default();
        r.write_failed(); // another kind of report failed before any rumble
        assert!(r.poll(t0).is_none() && r.stop_request().is_none());
        r.set(5, 5);
        assert!(r.poll(t0).is_some());
        r.set(0, 0);
        assert!(r.poll(at(20)).is_some());
        r.write_failed();
        assert!(r.is_active(), "the motors may still be running");
        assert_eq!(r.poll(at(40)), Some(rumble_report(Model::Shield2017, 0, 0)));
        assert!(r.poll(at(60)).is_none() && !r.is_active());
    }
}
