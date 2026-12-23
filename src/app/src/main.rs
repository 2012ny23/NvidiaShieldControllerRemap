//! `nvidiashieldcontrollerremap` – service and command-line tool.
//!
//! The same executable is the background service (Windows service, systemd unit, launchd
//! agent) and the administration tool. Normal operation needs no commands at all; these exist
//! for installers, diagnostics and support.

use nvidiashieldcontrollerremap_core::config::{Config, DEFAULT_CONFIG_TOML};
use nvidiashieldcontrollerremap_core::engine::{PhysicalDevice, Platform, ReadOutcome};
use nvidiashieldcontrollerremap_core::ids::Model;
use nvidiashieldcontrollerremap_core::replay::{parse_capture, CaptureLine};
use nvidiashieldcontrollerremap_core::report::{
    parse_report_for, ParsedReport, MIN_STATE_REPORT_LEN_2015, REPORT_ID_STATE,
};
use nvidiashieldcontrollerremap_core::session::{diagnostic_line, Session};
use std::time::{Duration, Instant};

const HELP: &str = "\
NvidiaShieldControllerRemap – NVIDIA SHIELD controller as an Xbox-compatible controller

USAGE: nvidiashieldcontrollerremap <command> [options]

Everyday commands
  status                 Show the service state and connected controllers
  summary                The same in plain language (used by the macOS NvidiaShieldControllerRemap app)
  pause                  Stop remapping (Windows/macOS: the physical controller is returned
                         to applications; Linux: see docs/troubleshooting.md)
  resume                 Resume remapping
  reload                 Re-read the configuration file

Diagnostics
  diagnose [seconds]     List detected controllers and print decoded input (default 20 s)
  replay <capture.txt>   Decode a captured HID log (hex/list/debug formats)
  check-config [file]    Validate a configuration file
  print-default-config   Print the default configuration
  version                Print the version

Service management (used by the installers)
  run                    Run in the foreground (Ctrl+C to stop)
  service                Windows: entry point used by the Service Control Manager
  install-service        Windows: install/update and start the service (admin)
  uninstall-service      Windows: stop and remove the service, remove HidHide entries (admin)
  restore-access         Windows: remove NvidiaShieldControllerRemap's HidHide device entries (admin)
  linux-prepare          Linux: privileged pre-start step run by systemd (root)
  linux-restore          Linux: privileged post-stop step run by systemd (root)
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    if !matches!(cmd, "run" | "service") {
        // The reader of a pipe, such as `| head`, may leave early. That is not a crash.
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if info.payload().downcast_ref::<String>().is_some_and(|m| m.starts_with("failed printing to stdout")) {
                std::process::exit(0);
            }
            default(info);
        }));
    }
    let rest = &args.get(1..).unwrap_or(&[]);
    let code = match cmd {
        "help" | "-h" | "--help" => {
            print!("{HELP}");
            0
        }
        "version" | "-V" | "--version" => {
            println!(
                "{} {}",
                nvidiashieldcontrollerremap_core::PRODUCT_NAME,
                nvidiashieldcontrollerremap_core::VERSION
            );
            0
        }
        "print-default-config" => {
            print!("{DEFAULT_CONFIG_TOML}");
            0
        }
        "check-config" => check_config(rest.first().map(String::as_str)),
        "replay" => match rest.first() {
            Some(p) => replay(p),
            None => {
                eprintln!("usage: nvidiashieldcontrollerremap replay <capture.txt>");
                2
            }
        },
        "status" | "summary" | "pause" | "resume" | "reload" => control(cmd),
        "diagnose" => {
            let secs = rest.first().and_then(|s| s.parse().ok()).unwrap_or(20).min(86_400);
            os::diagnose(secs)
        }
        other => os::command(other, rest),
    };
    std::process::exit(code);
}

fn check_config(path: Option<&str>) -> i32 {
    let path = path.map(std::path::PathBuf::from).unwrap_or_else(os::config_path);
    match std::fs::read_to_string(&path) {
        Ok(text) => match Config::from_toml(&text) {
            Ok(_) => {
                println!("{}: OK", path.display());
                0
            }
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                1
            }
        },
        Err(e) => {
            eprintln!("{}: {e} (defaults are used when the file is missing)", path.display());
            1
        }
    }
}

fn control(cmd: &str) -> i32 {
    match os::control_request(cmd) {
        Ok(reply) => {
            let mut lines = reply.lines();
            let head = lines.next().unwrap_or("");
            let body: Vec<&str> = lines.collect();
            if !body.is_empty() {
                println!("{}", body.join("\n"));
            }
            if head == "ok" {
                if cmd == "pause" {
                    if let Some(note) = os::PAUSE_NOTE {
                        println!("{note}");
                    }
                }
                if body.is_empty() {
                    println!("ok");
                }
                0
            } else {
                1
            }
        }
        Err(e) => {
            eprintln!("{e}");
            if cfg!(target_os = "linux") && e.contains("Permission denied") {
                eprintln!("Run the command again with sudo in front.");
            } else {
                eprintln!("Is the NvidiaShieldControllerRemap service running?");
            }
            1
        }
    }
}

fn replay(path: &str) -> i32 {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{path}: {e}");
            return 1;
        }
    };
    let cfg = Config::load_or_default(&os::config_path()).0;
    let lines = parse_capture(&text);
    let model = capture_model(&lines);
    eprintln!("report layout: {model}");
    let mut session = Session::for_model(&cfg, model);
    let (mut reports, mut skipped) = (0, 0);
    for line in lines {
        let (no, bytes) = match line {
            CaptureLine::Report { line, bytes } => (line, bytes),
            CaptureLine::Debug { line, sample } => (line, sample.to_report().to_vec()),
            CaptureLine::Skipped { .. } => {
                skipped += 1;
                continue;
            }
        };
        reports += 1;
        match parse_report_for(model, &bytes) {
            Ok(ParsedReport::State(raw)) => {
                session.on_report(&bytes);
                if let Some(out) = session.last_output() {
                    println!("{no:>6}: {}", diagnostic_line(&raw, out));
                }
            }
            Ok(ParsedReport::CommandResponse(r)) => {
                println!("{no:>6}: command response cmd={:#04x} (ignored for input)", r.command)
            }
            Ok(ParsedReport::Ignored { report_id, len }) => {
                println!("{no:>6}: report id {report_id:#04x}, {len} bytes (ignored)")
            }
            Err(e) => println!("{no:>6}: rejected: {e}"),
        }
    }
    eprintln!("{reports} reports decoded, {skipped} lines skipped; health: {:?}", session.health());
    0
}

/// Guesses the controller from the capture: state reports of the 2015 controller are 16 bytes long,
/// those of the 2017 controller at least 18. Shorter ones are cut off and say nothing.
fn capture_model(lines: &[CaptureLine]) -> Model {
    let mut longest = 0;
    for l in lines {
        match l {
            CaptureLine::Report { bytes, .. } if bytes.first() == Some(&REPORT_ID_STATE) => {
                longest = longest.max(bytes.len())
            }
            CaptureLine::Debug { .. } => return Model::Shield2017,
            _ => {}
        }
    }
    if longest == MIN_STATE_REPORT_LEN_2015 {
        Model::Shield2015
    } else {
        Model::Shield2017
    }
}

/// Generic live diagnostic: opens the first controller without hiding it or creating a
/// virtual controller and prints every state change.
#[allow(dead_code)]
fn diagnose_with<P: Platform>(platform: &P, secs: u64) -> i32 {
    let cfg = Config::load_or_default(&os::config_path()).0;
    println!("platform: {}", platform.name());
    match platform.preflight(&cfg) {
        Ok(m) => println!("virtual controller backend: ok ({m})"),
        Err(e) => println!("virtual controller backend: UNAVAILABLE - {e}"),
    }
    let devices = platform.enumerate(&cfg);
    if devices.is_empty() {
        println!("no supported SHIELD controller found (vendor 0x0955, product 0x7210 or 0x7214).");
        println!("Check the USB cable, or pair the 2017 controller over Bluetooth; see docs/troubleshooting.md.");
        return 1;
    }
    for (i, d) in devices.iter().enumerate() {
        println!(
            "controller #{}: {} [{}] VID {:#06x} PID {:#06x}{}",
            i + 1,
            d.name,
            d.transport,
            d.vendor_id,
            d.product_id,
            d.serial.as_deref().map(|s| format!(" id {s}")).unwrap_or_default()
        );
    }
    let info = &devices[0];
    println!("report layout: {}", info.model());
    if info.model() == Model::Shield2015 {
        println!("the values below use the 2017 names: b3 = byte 1, b4 and b17 = byte 2 rearranged");
    }
    let mut dev = match platform.open(info, &cfg) {
        Ok(d) => d,
        Err(e) => {
            println!("cannot open {}: {e}", info.name);
            if cfg!(target_os = "linux") && e.to_string().contains("Permission denied") {
                println!("Run the command again with sudo in front.");
            } else {
                println!(
                    "If the service is running with exclusive access, run `nvidiashieldcontrollerremap pause` first."
                );
            }
            return 1;
        }
    };
    println!("reading {} for {secs} s – press buttons, move sticks and triggers...", info.name);
    let mut session = Session::for_model(&cfg, info.model());
    let mut buf = [0u8; 256];
    let end = Instant::now() + Duration::from_secs(secs);
    let mut lengths = std::collections::BTreeMap::new();
    while Instant::now() < end {
        match dev.read_report(&mut buf, Duration::from_millis(100)) {
            Ok(ReadOutcome::Report(n)) => {
                *lengths.entry((buf[0], n)).or_insert(0u64) += 1;
                if session.on_report(&buf[..n]).is_some() {
                    if let (Some(raw), Some(out)) = (session.last_raw(), session.last_output()) {
                        println!("{}", diagnostic_line(raw, out));
                    }
                }
            }
            Ok(ReadOutcome::Timeout) => {}
            Err(e) => {
                println!("device error: {e}");
                break;
            }
        }
    }
    println!("report statistics (id, length -> count): {lengths:?}");
    println!("counters: {:?}", session.counters);
    println!("layout check: {:?}", session.health());
    0
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use nvidiashieldcontrollerremap_linux::{access, daemon};

    pub const PAUSE_NOTE: Option<&str> = Some(
        "Remapping paused. On Linux the physical controller stays reserved for the service; \
         to give it back to applications run: sudo systemctl stop nvidiashieldcontrollerremap",
    );

    pub fn config_path() -> std::path::PathBuf {
        daemon::config_path()
    }

    pub fn control_request(cmd: &str) -> Result<String, String> {
        nvidiashieldcontrollerremap_linux::control::request(&daemon::control_socket_path(), cmd)
    }

    pub fn diagnose(secs: u64) -> i32 {
        diagnose_with(&nvidiashieldcontrollerremap_linux::platform::LinuxPlatform::default(), secs)
    }

    pub fn command(cmd: &str, _rest: &[String]) -> i32 {
        match cmd {
            "run" => daemon::run(),
            "linux-prepare" => {
                nvidiashieldcontrollerremap_core::logging::init(None, true, "info");
                let cfg = Config::load_or_default(&config_path()).0;
                match access::prepare(&cfg) {
                    Ok(()) => 0,
                    Err(e) => {
                        log::error!("{e}");
                        1
                    }
                }
            }
            "linux-restore" | "restore-access" => {
                nvidiashieldcontrollerremap_core::logging::init(None, true, "info");
                match access::restore() {
                    Ok(()) => 0,
                    Err(e) => {
                        log::error!("{e}");
                        1
                    }
                }
            }
            _ => unknown(cmd),
        }
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    use nvidiashieldcontrollerremap_windows::{paths, pipe, platform::WindowsPlatform, service};

    pub const PAUSE_NOTE: Option<&str> = None;

    pub fn config_path() -> std::path::PathBuf {
        paths::config_path()
    }

    pub fn control_request(cmd: &str) -> Result<String, String> {
        pipe::request(cmd)
    }

    pub fn diagnose(secs: u64) -> i32 {
        diagnose_with(&WindowsPlatform::new(None), secs)
    }

    fn report(r: Result<(), String>, ok: &str) -> i32 {
        match r {
            Ok(()) => {
                println!("{ok}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        }
    }

    pub fn command(cmd: &str, _rest: &[String]) -> i32 {
        match cmd {
            "run" => service::run_console(),
            "service" => report(service::run_dispatcher(), "service exited"),
            "install-service" => {
                report(service::install(), "NvidiaShieldControllerRemap service installed and started")
            }
            "uninstall-service" => {
                report(service::uninstall(), "NvidiaShieldControllerRemap service removed; HidHide entries restored")
            }
            "restore-access" => report(
                service::restore_access(false),
                "HidHide device entries created by NvidiaShieldControllerRemap removed",
            ),
            _ => unknown(cmd),
        }
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use nvidiashieldcontrollerremap_macos::daemon;

    pub const PAUSE_NOTE: Option<&str> = None;

    pub fn config_path() -> std::path::PathBuf {
        daemon::config_path()
    }

    pub fn control_request(cmd: &str) -> Result<String, String> {
        nvidiashieldcontrollerremap_core::control::unix::request(&daemon::control_socket_path(), cmd)
    }

    pub fn diagnose(secs: u64) -> i32 {
        diagnose_with(&nvidiashieldcontrollerremap_macos::platform::MacPlatform, secs)
    }

    pub fn command(cmd: &str, _rest: &[String]) -> i32 {
        match cmd {
            "run" => daemon::run(),
            "restore-access" => {
                println!("Nothing to restore on macOS: exclusive access ends when the agent stops.");
                0
            }
            _ => unknown(cmd),
        }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod os {
    pub const PAUSE_NOTE: Option<&str> = None;
    pub fn config_path() -> std::path::PathBuf {
        std::path::PathBuf::from("config.toml")
    }
    pub fn control_request(_cmd: &str) -> Result<String, String> {
        Err("unsupported operating system".into())
    }
    pub fn diagnose(_secs: u64) -> i32 {
        eprintln!("unsupported operating system");
        1
    }
    pub fn command(cmd: &str, _rest: &[String]) -> i32 {
        super::unknown(cmd)
    }
}

fn unknown(cmd: &str) -> i32 {
    eprintln!("unknown command '{cmd}'\n");
    eprint!("{HELP}");
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_model_detection() {
        let m = |lens: &[usize]| {
            let l: Vec<_> = lens.iter().map(|n| CaptureLine::Report { line: 1, bytes: vec![1; *n] }).collect();
            capture_model(&l)
        };
        assert_eq!(m(&[16, 16]), Model::Shield2015);
        assert_eq!(m(&[18, 18]), Model::Shield2017);
        assert_eq!(m(&[16, 18]), Model::Shield2017);
        assert_eq!(m(&[4, 16, 16]), Model::Shield2015, "a cut-off line does not matter");
        assert_eq!(m(&[]), Model::Shield2017);
    }
}
