//! Sleep/wake detection: on macOS `CLOCK_MONOTONIC` includes time asleep while
//! `CLOCK_UPTIME_RAW` does not.

use nvidiashieldcontrollerremap_core::engine::Event;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

fn ns(clock: libc::clockid_t) -> i128 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(clock, &mut ts) };
    ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128
}

pub fn spawn(events: Sender<Event>, stop: Arc<AtomicBool>) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name("sleepwatch".into()).spawn(move || {
        let asleep = || ns(libc::CLOCK_MONOTONIC) - ns(libc::CLOCK_UPTIME_RAW);
        let mut prev = asleep();
        while !stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_secs(1));
            let now = asleep();
            if now - prev > 1_500_000_000 && events.send(Event::Resumed).is_err() {
                break;
            }
            prev = now;
        }
    })
}
