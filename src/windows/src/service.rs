//! Windows service integration: SCM entry point, installation with recovery actions,
//! removal, and console mode.

use crate::{daemon, paths, SERVICE_DESCRIPTION, SERVICE_DISPLAY_NAME, SERVICE_NAME};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::engine::{Event, StopKind};
use std::ffi::{OsStr, OsString};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_service::service::*;
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

define_windows_service!(ffi_service_main, service_main);

/// Called by `nvidiashieldcontrollerremap.exe service` (the command line registered with the SCM).
pub fn run_dispatcher() -> Result<(), String> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|e| format!("service dispatcher: {e}"))
}

fn service_main(_args: Vec<OsString>) {
    let (cfg, cfg_err) = Config::load_or_default(&paths::config_path());
    daemon::init_logging(&cfg, false);
    if let Some(e) = cfg_err {
        log::error!("configuration: {e}");
    }
    let (tx, rx) = channel::<Event>();
    let handler_tx = Mutex::new(tx.clone());
    let event_handler = move |control| -> ServiceControlHandlerResult {
        let send = |e: Event| {
            if let Ok(t) = handler_tx.lock() {
                let _ = t.send(e);
            }
        };
        match control {
            ServiceControl::Stop => {
                send(Event::Stop(StopKind::ServiceStop));
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Shutdown | ServiceControl::Preshutdown => {
                send(Event::Stop(StopKind::SystemShutdown));
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::PowerEvent(p) => {
                match p {
                    PowerEventParam::Suspend => send(Event::Suspending),
                    PowerEventParam::ResumeAutomatic | PowerEventParam::ResumeSuspend => send(Event::Resumed),
                    _ => {}
                }
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    };
    let status = match service_control_handler::register(SERVICE_NAME, event_handler) {
        Ok(s) => s,
        Err(e) => {
            log::error!("cannot register service control handler: {e}");
            return;
        }
    };
    let set = |state: ServiceState, code: u32| {
        let _ = status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN | ServiceControlAccept::POWER_EVENT
            } else {
                ServiceControlAccept::empty()
            },
            exit_code: ServiceExitCode::Win32(code),
            checkpoint: 0,
            wait_hint: Duration::from_secs(10),
            process_id: None,
        });
    };

    let guard = match daemon::acquire_instance() {
        Ok(g) => g,
        Err(e) => {
            log::error!("{e}");
            set(ServiceState::Stopped, 1);
            return;
        }
    };
    set(ServiceState::Running, 0);
    let kind = daemon::run(tx, rx, cfg);
    log::info!("service stopped ({kind:?})");
    drop(guard);
    set(ServiceState::Stopped, 0);
}

static CONSOLE_TX: OnceLock<Mutex<Sender<Event>>> = OnceLock::new();

unsafe extern "system" fn ctrl_handler(_ctrl: u32) -> windows_sys::core::BOOL {
    if let Some(tx) = CONSOLE_TX.get() {
        if let Ok(t) = tx.lock() {
            let _ = t.send(Event::Stop(StopKind::ServiceStop));
        }
    }
    1
}

/// Foreground mode for diagnostics (`nvidiashieldcontrollerremap run`). Ctrl+C stops and restores access.
pub fn run_console() -> i32 {
    let (cfg, cfg_err) = Config::load_or_default(&paths::config_path());
    daemon::init_logging(&cfg, true);
    if let Some(e) = cfg_err {
        log::error!("configuration: {e}");
    }
    let _guard = match daemon::acquire_instance() {
        Ok(g) => g,
        Err(e) => {
            log::error!(
                "{e} (stop the NvidiaShieldControllerRemap service first: `sc stop NvidiaShieldControllerRemap`)"
            );
            return 1;
        }
    };
    let (tx, rx) = channel::<Event>();
    let _ = CONSOLE_TX.set(Mutex::new(tx.clone()));
    unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(ctrl_handler), 1);
    }
    daemon::run(tx, rx, cfg);
    0
}

fn wait_for_state(service: &windows_service::service::Service, state: ServiceState, timeout: Duration) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        match service.query_status() {
            Ok(s) if s.current_state == state => return true,
            Ok(_) => std::thread::sleep(Duration::from_millis(200)),
            Err(_) => return false,
        }
    }
    false
}

/// Installs (or updates) and starts the service. Idempotent.
pub fn install() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(|e| format!("open service manager (administrator rights required): {e}"))?;
    let info = ServiceInfo {
        name: OsString::from(SERVICE_NAME),
        display_name: OsString::from(SERVICE_DISPLAY_NAME),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe.clone(),
        launch_arguments: vec![OsString::from("service")],
        dependencies: vec![],
        account_name: None, // LocalSystem: required for HidHide configuration
        account_password: None,
    };
    let access =
        ServiceAccess::QUERY_STATUS | ServiceAccess::START | ServiceAccess::STOP | ServiceAccess::CHANGE_CONFIG;
    let service = match manager.open_service(SERVICE_NAME, access) {
        Ok(s) => {
            s.change_config(&info).map_err(|e| format!("update service: {e}"))?;
            s
        }
        Err(_) => manager.create_service(&info, access).map_err(|e| format!("create service: {e}"))?,
    };
    service.set_description(SERVICE_DESCRIPTION).map_err(|e| e.to_string())?;
    // Recovery: restart twice; on the third failure within a day restore normal access to the
    // physical controller instead of looping.
    let restore_cmd = format!("\"{}\" restore-access", exe.display());
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(86_400)),
            reboot_msg: None,
            command: Some(OsString::from(restore_cmd)),
            actions: Some(vec![
                ServiceAction { action_type: ServiceActionType::Restart, delay: Duration::from_secs(2) },
                ServiceAction { action_type: ServiceActionType::Restart, delay: Duration::from_secs(10) },
                ServiceAction { action_type: ServiceActionType::RunCommand, delay: Duration::from_secs(0) },
            ]),
        })
        .map_err(|e| format!("set recovery actions: {e}"))?;
    service.set_failure_actions_on_non_crash_failures(true).map_err(|e| e.to_string())?;

    let _ = std::fs::create_dir_all(paths::data_dir());
    if !paths::config_path().exists() {
        let _ = std::fs::write(paths::config_path(), nvidiashieldcontrollerremap_core::config::DEFAULT_CONFIG_TOML);
    }
    match service.query_status() {
        Ok(s) if s.current_state == ServiceState::Running => {
            let _ = service.stop();
            wait_for_state(&service, ServiceState::Stopped, Duration::from_secs(15));
        }
        _ => {}
    }
    service.start(&[] as &[&OsStr]).map_err(|e| format!("start service: {e}"))?;
    if !wait_for_state(&service, ServiceState::Running, Duration::from_secs(15)) {
        return Err("service did not reach the running state".into());
    }
    Ok(())
}

/// Stops and deletes the service, then removes our HidHide entries (devices and whitelist).
pub fn uninstall() -> Result<(), String> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|e| format!("open service manager: {e}"))?;
    if let Ok(service) =
        manager.open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE)
    {
        if let Ok(s) = service.query_status() {
            if s.current_state != ServiceState::Stopped {
                let _ = service.stop();
                wait_for_state(&service, ServiceState::Stopped, Duration::from_secs(20));
            }
        }
        service.delete().map_err(|e| format!("delete service: {e}"))?;
    }
    restore_access(true)
}

/// Removes HidHide entries created by NvidiaShieldControllerRemap. Also run by the SCM after repeated crashes.
pub fn restore_access(including_whitelist: bool) -> Result<(), String> {
    match crate::hidhide::HidHide::connect(paths::hidhide_record_path(), false) {
        Some(h) => h.restore_all(including_whitelist),
        None => Ok(()),
    }
}
