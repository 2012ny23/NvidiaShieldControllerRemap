//! Service entry point for Linux (systemd `Type=simple`, unprivileged user).

use crate::control::{self, ConfigLoader};
use crate::platform::LinuxPlatform;
use crate::{sleepwatch, uevent, CONFIG_PATH, CONTROL_SOCKET, EXIT_BACKEND_UNAVAILABLE, LOG_DIR, RUNTIME_DIR};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{Daemon, Event, StopKind};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Where runtime files go: the systemd runtime directory when it is writable, otherwise the
/// user's runtime directory (developer / foreground runs).
pub fn runtime_dir() -> PathBuf {
    let sys = Path::new(RUNTIME_DIR);
    if is_writable_dir(sys) {
        return sys.to_path_buf();
    }
    if let Some(x) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(x).join("nvidiashieldcontrollerremap");
    }
    std::env::temp_dir().join(format!("nvidiashieldcontrollerremap-{}", unsafe { libc::getuid() }))
}

fn is_writable_dir(p: &Path) -> bool {
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()) else { return false };
    p.is_dir() && unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0
}

pub fn control_socket_path() -> PathBuf {
    let sys = PathBuf::from(CONTROL_SOCKET);
    // Without sudo, the folder cannot be read: that is not the same as a service that is not running.
    if !matches!(sys.try_exists(), Ok(false)) {
        sys
    } else {
        runtime_dir().join("control.sock")
    }
}

pub fn config_path() -> PathBuf {
    std::env::var_os("NVIDIASHIELDCONTROLLERREMAP_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(CONFIG_PATH))
}

/// Holds an exclusive `flock` for the lifetime of the process (single instance).
pub struct InstanceLock(#[allow(dead_code)] std::fs::File);

pub fn acquire_instance_lock(dir: &Path) -> Result<InstanceLock, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join("daemon.lock");
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("another NvidiaShieldControllerRemap instance is already running".into());
    }
    Ok(InstanceLock(f))
}

fn block_signals() -> libc::sigset_t {
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::sigaddset(&mut set, libc::SIGHUP);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    }
}

/// Runs the service. Returns the process exit code.
pub fn run() -> i32 {
    let cfg_path = config_path();
    let (cfg, cfg_err) = Config::load_or_default(&cfg_path);
    let log_file = Path::new(LOG_DIR).is_dir().then(|| Path::new(LOG_DIR).join("nvidiashieldcontrollerremap.log"));
    let log_file = log_file.filter(|p| is_writable_dir(p.parent().unwrap()));
    nvidiashieldcontrollerremap_core::logging::init(log_file.as_deref(), true, &cfg.general.log_level);

    let rt = runtime_dir();
    let _lock = match acquire_instance_lock(&rt) {
        Ok(l) => l,
        Err(e) => {
            log::error!("{e}");
            return 1;
        }
    };

    let sigset = block_signals();
    let platform = Arc::new(LinuxPlatform::default());
    let daemon = Daemon::new(platform, cfg);
    let shared = daemon.shared();
    if let Some(e) = cfg_err {
        shared.note_config_problem(&e);
    }
    let (tx, rx) = channel::<Event>();
    let stop = Arc::new(AtomicBool::new(false));
    let backend_failed = Arc::new(AtomicBool::new(false));

    if let Err(e) = uevent::spawn(tx.clone(), stop.clone()) {
        log::warn!("hot-plug notifications unavailable ({e}); relying on periodic rescans");
    }
    let _ = sleepwatch::spawn(tx.clone(), stop.clone());

    let loader_path = cfg_path.clone();
    let loader: ConfigLoader = Arc::new(move || Config::load_or_default(&loader_path));
    match control::serve(rt.join("control.sock"), tx.clone(), shared.clone(), loader.clone(), stop.clone()) {
        Ok(_) => {}
        Err(e) => log::warn!("control socket unavailable: {e}"),
    }

    // Signals: SIGTERM/SIGINT stop, SIGHUP reloads the configuration.
    {
        let tx = tx.clone();
        let loader = loader.clone();
        std::thread::Builder::new()
            .name("signals".into())
            .spawn(move || loop {
                let mut sig: libc::c_int = 0;
                if unsafe { libc::sigwait(&sigset, &mut sig) } != 0 {
                    continue;
                }
                match sig {
                    libc::SIGHUP => {
                        let (c, err) = loader();
                        match err {
                            Some(e) => log::error!("reload rejected: {e}"),
                            None => {
                                let _ = tx.send(Event::Reload(Box::new(c)));
                            }
                        }
                    }
                    _ => {
                        let _ = tx.send(Event::Stop(StopKind::ServiceStop));
                        break;
                    }
                }
            })
            .ok();
    }

    // Exit (so systemd runs linux-restore and does not restart) if the virtual controller
    // backend stays unavailable: the physical controller must not remain hidden.
    {
        let (tx, shared, stop, failed) = (tx.clone(), shared.clone(), stop.clone(), backend_failed.clone());
        std::thread::Builder::new()
            .name("backend-watchdog".into())
            .spawn(move || {
                let mut bad_since: Option<Instant> = None;
                while !stop.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_secs(1));
                    let ok = shared.status_snapshot().backend_ok;
                    bad_since = if ok { None } else { bad_since.or(Some(Instant::now())) };
                    if bad_since.is_some_and(|t| t.elapsed() > Duration::from_secs(10)) {
                        log::error!(
                            "virtual controller backend unavailable; exiting so the physical controller is restored"
                        );
                        failed.store(true, Ordering::Release);
                        let _ = tx.send(Event::Stop(StopKind::ServiceStop));
                        break;
                    }
                }
            })
            .ok();
    }

    let kind = daemon.run(rx);
    stop.store(true, Ordering::Release);
    log::info!("stopped ({kind:?})");
    if backend_failed.load(Ordering::Acquire) {
        EXIT_BACKEND_UNAVAILABLE
    } else {
        0
    }
}
