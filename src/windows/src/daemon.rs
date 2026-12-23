//! Shared start-up for service mode and console mode.

use crate::hidhide::HidHide;
use crate::paths;
use crate::pipe::{self, ConfigLoader};
use crate::platform::WindowsPlatform;
use crate::wstr::{last_error, wide, OwnedHandle};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{Daemon, Event, StopKind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
use windows_sys::Win32::System::Threading::CreateMutexW;

pub struct InstanceGuard(#[allow(dead_code)] OwnedHandle);

/// System-wide single instance (service and console runs share it).
pub fn acquire_instance() -> Result<InstanceGuard, String> {
    let name = wide(crate::INSTANCE_MUTEX);
    let h = OwnedHandle(unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) });
    if !h.is_valid() {
        return Err(format!("CreateMutex: {}", crate::wstr::last_error_string()));
    }
    if last_error() == ERROR_ALREADY_EXISTS {
        return Err("another NvidiaShieldControllerRemap instance is already running".into());
    }
    Ok(InstanceGuard(h))
}

pub fn init_logging(cfg: &Config, console: bool) {
    let log = paths::log_path();
    nvidiashieldcontrollerremap_core::logging::init(Some(&log), console, &cfg.general.log_level);
}

/// Builds the platform (HidHide client + whitelisting of this exact executable).
pub fn make_platform(cfg: &Config) -> WindowsPlatform {
    let hidhide = HidHide::connect(paths::hidhide_record_path(), cfg.windows.force_enable_hidhide).map(Arc::new);
    match &hidhide {
        Some(h) => match paths::current_exe_nt_path() {
            Ok(image) => {
                if let Err(e) = h.ensure_whitelisted(&image) {
                    log::error!("HidHide whitelist update failed: {e}");
                }
            }
            Err(e) => log::error!("cannot determine executable path for HidHide: {e}"),
        },
        None => log::warn!("HidHide is not installed: the physical SHIELD controller will remain visible to games"),
    }
    WindowsPlatform::new(hidhide)
}

/// Runs the daemon until a Stop event. Returns the stop kind.
pub fn run(tx: Sender<Event>, rx: Receiver<Event>, cfg: Config, cfg_err: Option<String>) -> StopKind {
    let platform = Arc::new(make_platform(&cfg));
    let daemon = Daemon::new(platform, cfg);
    let shared = daemon.shared();
    if let Some(e) = cfg_err {
        shared.note_config_problem(&e);
    }
    let stop = Arc::new(AtomicBool::new(false));

    let _registration = match crate::notify::register(tx.clone()) {
        Ok(r) => Some(r),
        Err(e) => {
            log::warn!("device notifications unavailable ({e}); relying on periodic rescans");
            None
        }
    };
    let cfg_path = paths::config_path();
    let loader: ConfigLoader = Arc::new(move || Config::load_or_default(&cfg_path));
    let _pipe = pipe::serve(tx.clone(), shared, loader, stop.clone());

    let kind = daemon.run(rx);
    stop.store(true, Ordering::Release);
    pipe::wake_server();
    kind
}
