//! Per-user agent entry point (launchd LaunchAgent in the Aqua session).

use crate::platform::MacPlatform;
use crate::{notify, sleepwatch};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::control::unix::{serve, ConfigLoader};
use nvidiashieldcontrollerremap_core::engine::{Daemon, Event, StopKind};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// `~/Library/Application Support/NvidiaShieldControllerRemap`
pub fn user_dir() -> PathBuf {
    home().join("Library/Application Support/NvidiaShieldControllerRemap")
}

/// User configuration if present, otherwise the system-wide one installed by the package.
pub fn config_path() -> PathBuf {
    if let Some(p) = std::env::var_os("NVIDIASHIELDCONTROLLERREMAP_CONFIG") {
        return PathBuf::from(p);
    }
    let user = user_dir().join("config.toml");
    if user.exists() {
        user
    } else {
        PathBuf::from("/Library/Application Support/NvidiaShieldControllerRemap/config.toml")
    }
}

pub fn control_socket_path() -> PathBuf {
    user_dir().join("control.sock")
}

pub fn log_path() -> PathBuf {
    home().join("Library/Logs/NvidiaShieldControllerRemap/nvidiashieldcontrollerremap.log")
}

pub fn run() -> i32 {
    let cfg_path = config_path();
    let (cfg, cfg_err) = Config::load_or_default(&cfg_path);
    nvidiashieldcontrollerremap_core::logging::init(Some(&log_path()), true, &cfg.general.log_level);
    if let Some(e) = cfg_err {
        log::error!("configuration: {e}");
    }
    let dir = user_dir();
    let _ = std::fs::create_dir_all(&dir);
    let lock = match std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("agent.lock")) {
        Ok(f) => f,
        Err(e) => {
            log::error!("lock file: {e}");
            return 1;
        }
    };
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        log::error!("another NvidiaShieldControllerRemap instance is already running for this user");
        return 1;
    }

    let sigset = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::sigaddset(&mut set, libc::SIGHUP);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };

    let daemon = Daemon::new(Arc::new(MacPlatform), cfg);
    let shared = daemon.shared();
    let (tx, rx) = channel::<Event>();
    let stop = Arc::new(AtomicBool::new(false));
    let _ = notify::spawn(tx.clone(), stop.clone());
    let _ = sleepwatch::spawn(tx.clone(), stop.clone());
    let loader: ConfigLoader = Arc::new(move || Config::load_or_default(&cfg_path));
    if let Err(e) = serve(control_socket_path(), tx.clone(), shared, loader.clone(), stop.clone()) {
        log::warn!("control socket unavailable: {e}");
    }
    {
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("signals".into())
            .spawn(move || loop {
                let mut sig: libc::c_int = 0;
                if unsafe { libc::sigwait(&sigset, &mut sig) } != 0 {
                    continue;
                }
                if sig == libc::SIGHUP {
                    let (c, err) = loader();
                    match err {
                        Some(e) => log::error!("reload rejected: {e}"),
                        None => {
                            let _ = tx.send(Event::Reload(Box::new(c)));
                        }
                    }
                } else {
                    let _ = tx.send(Event::Stop(StopKind::ServiceStop));
                    break;
                }
            })
            .ok();
    }
    let kind = daemon.run(rx);
    stop.store(true, Ordering::Release);
    log::info!("stopped ({kind:?})");
    0
}
