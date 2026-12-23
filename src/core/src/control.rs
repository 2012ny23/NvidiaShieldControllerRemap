//! Local control protocol (one request line → one response text).
//!
//! Transports: a Unix domain socket on Linux/macOS and a named pipe on Windows. Both carry the
//! same line protocol, implemented here once:
//!
//! ```text
//! status | summary | pause | resume | reload | version | ping
//! ```
//!
//! Responses start with `ok` or `error`, followed by a newline and an optional body.

use crate::config::Config;
use crate::engine::{Event, Shared};
use std::sync::mpsc::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Status,
    Summary,
    Pause,
    Resume,
    Reload,
    Version,
    Ping,
}

impl Command {
    pub fn parse(line: &str) -> Result<Command, String> {
        match line.trim().to_ascii_lowercase().as_str() {
            "status" => Ok(Command::Status),
            "summary" => Ok(Command::Summary),
            "pause" => Ok(Command::Pause),
            "resume" => Ok(Command::Resume),
            "reload" => Ok(Command::Reload),
            "version" => Ok(Command::Version),
            "ping" => Ok(Command::Ping),
            other => Err(format!("unknown command '{other}'")),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Command::Status => "status",
            Command::Summary => "summary",
            Command::Pause => "pause",
            Command::Resume => "resume",
            Command::Reload => "reload",
            Command::Version => "version",
            Command::Ping => "ping",
        }
    }
}

/// Executes one request line. `load_config` re-reads the configuration file from disk.
pub fn handle_line(
    line: &str,
    events: &Sender<Event>,
    shared: &Shared,
    load_config: &dyn Fn() -> (Config, Option<String>),
) -> String {
    let cmd = match Command::parse(line) {
        Ok(c) => c,
        Err(e) => return format!("error\n{e}\n"),
    };
    let send = |ev: Event| -> String {
        match events.send(ev) {
            Ok(()) => "ok\n".to_string(),
            Err(_) => "error\ndaemon is shutting down\n".to_string(),
        }
    };
    match cmd {
        Command::Ping => "ok\npong\n".into(),
        Command::Version => format!("ok\n{} {}\n", crate::PRODUCT_NAME, crate::VERSION),
        Command::Status => format!("ok\n{}", shared.status_snapshot().to_text()),
        Command::Summary => format!("ok\n{}", shared.status_snapshot().to_summary()),
        Command::Pause => send(Event::Pause),
        Command::Resume => send(Event::Resume),
        Command::Reload => {
            let (cfg, err) = load_config();
            match err {
                Some(e) => format!("error\n{e}\nThe settings were not changed.\n"),
                None => send(Event::Reload(Box::new(cfg))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn commands_roundtrip() {
        for c in [
            Command::Status,
            Command::Summary,
            Command::Pause,
            Command::Resume,
            Command::Reload,
            Command::Version,
            Command::Ping,
        ] {
            assert_eq!(Command::parse(c.as_str()).unwrap(), c);
        }
        assert!(Command::parse("rm -rf /").is_err());
    }

    #[test]
    fn handle_sends_events() {
        let (tx, rx) = channel();
        let shared = Shared::new(Config::default(), "test".into());
        let ok = || (Config::default(), None);
        assert!(handle_line("pause", &tx, &shared, &ok).starts_with("ok"));
        assert!(matches!(rx.try_recv(), Ok(Event::Pause)));
        assert!(handle_line("status", &tx, &shared, &ok).contains("NvidiaShieldControllerRemap"));
        assert!(handle_line("summary", &tx, &shared, &ok).contains("No SHIELD controller is connected."));
        let bad = || (Config::default(), Some("broken".to_string()));
        assert!(handle_line("reload", &tx, &shared, &bad).starts_with("error"));
        assert!(rx.try_recv().is_err(), "invalid config must not be applied");
        assert!(handle_line("bogus", &tx, &shared, &ok).starts_with("error"));
    }
}

/// Unix domain socket transport (Linux and macOS).
#[cfg(unix)]
pub mod unix {
    use super::handle_line;
    use crate::config::Config;
    use crate::engine::{Event, Shared};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::Arc;
    use std::time::Duration;

    pub type ConfigLoader = Arc<dyn Fn() -> (Config, Option<String>) + Send + Sync>;

    pub fn serve(
        path: PathBuf,
        events: Sender<Event>,
        shared: Arc<Shared>,
        load: ConfigLoader,
        stop: Arc<AtomicBool>,
    ) -> std::io::Result<std::thread::JoinHandle<()>> {
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        // Owner and group (the service group) only.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o660))?;
        listener.set_nonblocking(true)?;
        std::thread::Builder::new().name("control".into()).spawn(move || {
            while !stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_client(stream, &events, &shared, &*load);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(100))
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
            let _ = std::fs::remove_file(&path);
        })
    }

    fn handle_client(
        stream: UnixStream,
        events: &Sender<Event>,
        shared: &Shared,
        load: &dyn Fn() -> (Config, Option<String>),
    ) -> std::io::Result<()> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        BufReader::new(stream.try_clone()?.take(256)).read_line(&mut line)?;
        let reply = handle_line(&line, events, shared, load);
        (&stream).write_all(reply.as_bytes())
    }

    /// Client side, used by `nvidiashieldcontrollerremap status|pause|resume|reload`.
    pub fn request(path: &Path, command: &str) -> Result<String, String> {
        let mut s =
            UnixStream::connect(path).map_err(|e| format!("cannot reach the service at {}: {e}", path.display()))?;
        s.set_read_timeout(Some(Duration::from_secs(5))).ok();
        s.write_all(format!("{command}\n").as_bytes()).map_err(|e| e.to_string())?;
        let mut out = String::new();
        s.read_to_string(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::sync::mpsc::channel;

        #[test]
        fn socket_roundtrip() {
            let dir = std::env::temp_dir().join(format!("sax-ctl-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("c.sock");
            let (tx, rx) = channel();
            let shared = Shared::new(Config::default(), "test".into());
            let stop = Arc::new(AtomicBool::new(false));
            let load: ConfigLoader = Arc::new(|| (Config::default(), None));
            let h = serve(path.clone(), tx, shared, load, stop.clone()).unwrap();
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o660);
            assert!(request(&path, "ping").unwrap().contains("pong"));
            assert!(request(&path, "pause").unwrap().starts_with("ok"));
            assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Event::Pause)));
            stop.store(true, Ordering::Release);
            h.join().unwrap();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
