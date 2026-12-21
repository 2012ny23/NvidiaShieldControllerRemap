//! Suspend/resume detection without D-Bus.
//!
//! `CLOCK_BOOTTIME` keeps counting during suspend while `CLOCK_MONOTONIC` does not, so a jump
//! in their difference means the system was asleep. On resume the daemon releases all virtual
//! inputs, re-checks the backend and rescans (Bluetooth controllers usually reconnect).

use nvidiashieldcontrollerremap_core::engine::Event;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

fn clock_ns(clock: libc::clockid_t) -> i128 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(clock, &mut ts) };
    ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128
}

/// Difference BOOTTIME − MONOTONIC in nanoseconds (total time spent suspended since boot).
pub fn suspended_ns() -> i128 {
    clock_ns(libc::CLOCK_BOOTTIME) - clock_ns(libc::CLOCK_MONOTONIC)
}

/// Decides whether a change in suspended time indicates a resume.
pub fn resumed(prev: i128, now: i128) -> bool {
    now - prev > 1_500_000_000
}

pub fn spawn(events: Sender<Event>, stop: Arc<AtomicBool>) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name("sleepwatch".into()).spawn(move || {
        let mut prev = suspended_ns();
        while !stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_secs(1));
            let now = suspended_ns();
            if resumed(prev, now) {
                log::info!("resume detected (slept {:.1} s)", (now - prev) as f64 / 1e9);
                if events.send(Event::Resumed).is_err() {
                    break;
                }
            }
            prev = now;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_threshold() {
        assert!(!resumed(0, 1_000_000));
        assert!(resumed(0, 5_000_000_000));
        let a = suspended_ns();
        let b = suspended_ns();
        assert!(!resumed(a, b), "no suspend between two reads");
    }
}
