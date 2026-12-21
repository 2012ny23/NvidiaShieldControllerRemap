//! Minimal, dependency-free logger with size-based log rotation.
//!
//! * `nvidiashieldcontrollerremap.log` is rotated at [`MAX_LOG_BYTES`]; [`KEEP_FILES`] old files are kept
//!   (`.1` newest … `.5` oldest), so disk usage is bounded (~6 MiB).
//! * Optionally mirrors to stderr (systemd journal / foreground runs).
//! * The level can be changed at runtime (configuration reload).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_LOG_BYTES: u64 = 1024 * 1024;
pub const KEEP_FILES: u32 = 5;

static LOGGER: OnceLock<Logger> = OnceLock::new();
static LEVEL: AtomicUsize = AtomicUsize::new(3); // info

struct FileSink {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

struct Logger {
    file: Option<Mutex<FileSink>>,
    stderr: bool,
}

fn level_from_str(s: &str) -> log::LevelFilter {
    match s {
        "error" => log::LevelFilter::Error,
        "warn" => log::LevelFilter::Warn,
        "debug" => log::LevelFilter::Debug,
        "trace" => log::LevelFilter::Trace,
        _ => log::LevelFilter::Info,
    }
}

/// Changes the active log level.
pub fn set_level(level: &str) {
    let f = level_from_str(level);
    LEVEL.store(f as usize, Ordering::Relaxed);
    log::set_max_level(f);
}

/// Installs the logger. `file` = path of the log file (directory is created), `stderr` = also
/// write to standard error. Safe to call more than once (later calls only change the level).
pub fn init(file: Option<&Path>, stderr: bool, level: &str) {
    let logger = LOGGER.get_or_init(|| {
        let sink = file.map(|p| {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let f = OpenOptions::new().create(true).append(true).open(p).ok();
            let size = f.as_ref().and_then(|f| f.metadata().ok()).map(|m| m.len()).unwrap_or(0);
            Mutex::new(FileSink { path: p.to_path_buf(), file: f, size })
        });
        Logger { file: sink, stderr }
    });
    let _ = log::set_logger(logger);
    set_level(level);
}

fn rotated(path: &Path, n: u32) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

fn rotate(sink: &mut FileSink) {
    sink.file = None;
    let _ = std::fs::remove_file(rotated(&sink.path, KEEP_FILES));
    for i in (1..KEEP_FILES).rev() {
        let _ = std::fs::rename(rotated(&sink.path, i), rotated(&sink.path, i + 1));
    }
    let _ = std::fs::rename(&sink.path, rotated(&sink.path, 1));
    sink.file = OpenOptions::new().create(true).append(true).open(&sink.path).ok();
    sink.size = 0;
}

/// RFC 3339 UTC timestamp with milliseconds, without external crates.
pub fn timestamp(t: SystemTime) -> String {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let ms = d.subsec_millis();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        (metadata.level() as usize) <= LEVEL.load(Ordering::Relaxed)
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let thread = std::thread::current();
        let line = format!(
            "{} {:<5} [{}] {}\n",
            timestamp(SystemTime::now()),
            record.level(),
            thread.name().unwrap_or("main"),
            record.args()
        );
        if self.stderr {
            let _ = std::io::stderr().write_all(line.as_bytes());
        }
        if let Some(sink) = &self.file {
            let mut sink = sink.lock().unwrap_or_else(|e| e.into_inner());
            if sink.size + line.len() as u64 > MAX_LOG_BYTES {
                rotate(&mut sink);
            }
            if let Some(f) = sink.file.as_mut() {
                if f.write_all(line.as_bytes()).is_ok() {
                    sink.size += line.len() as u64;
                }
            }
        }
    }

    fn flush(&self) {
        if let Some(sink) = &self.file {
            if let Some(f) = sink.lock().unwrap_or_else(|e| e.into_inner()).file.as_mut() {
                let _ = f.flush();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn timestamps() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        let t = UNIX_EPOCH + Duration::from_millis(1_795_545_360_123);
        assert_eq!(timestamp(t), "2026-11-24T18:36:00.123Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400); // 2000-02-29
        assert_eq!(&timestamp(leap)[..10], "2000-02-29");
    }

    #[test]
    fn rotation_keeps_bounded_number_of_files() {
        let dir = std::env::temp_dir().join(format!("sax-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.log");
        let mut sink = FileSink {
            path: path.clone(),
            file: OpenOptions::new().create(true).append(true).open(&path).ok(),
            size: 0,
        };
        for _ in 0..(KEEP_FILES + 3) {
            sink.file.as_mut().unwrap().write_all(b"x").unwrap();
            rotate(&mut sink);
        }
        assert!(path.exists());
        for i in 1..=KEEP_FILES {
            assert!(rotated(&path, i).exists(), "missing .{i}");
        }
        assert!(!rotated(&path, KEEP_FILES + 1).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
