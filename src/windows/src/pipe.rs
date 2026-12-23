//! Control channel over a local named pipe.
//!
//! Access: SYSTEM and Administrators full control; interactive users may read/write (status,
//! pause, resume, reload). Remote clients are rejected.

use crate::wstr::{last_error, wide, OwnedHandle};
use nvidiashieldcontrollerremap_core::config::Config;
use nvidiashieldcontrollerremap_core::control::handle_line;
use nvidiashieldcontrollerremap_core::engine::{Event, Shared};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Pipes::*;

const SDDL: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)";

pub type ConfigLoader = Arc<dyn Fn() -> (Config, Option<String>) + Send + Sync>;

fn read_line(h: HANDLE) -> String {
    let mut out = Vec::new();
    let mut buf = [0u8; 256];
    loop {
        let mut n = 0u32;
        let ok = unsafe { ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, &mut n, std::ptr::null_mut()) };
        if ok == 0 || n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.contains(&b'\n') || out.len() > 256 {
            break;
        }
    }
    String::from_utf8_lossy(&out).lines().next().unwrap_or("").to_string()
}

fn write_all(h: HANDLE, data: &[u8]) {
    let mut n = 0u32;
    unsafe {
        WriteFile(h, data.as_ptr(), data.len() as u32, &mut n, std::ptr::null_mut());
        FlushFileBuffers(h);
    }
}

pub fn serve(
    events: Sender<Event>,
    shared: Arc<Shared>,
    load: ConfigLoader,
    stop: Arc<AtomicBool>,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name("control-pipe".into()).spawn(move || {
        let sddl = wide(SDDL);
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            );
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let name = wide(crate::PIPE_NAME);
        while !stop.load(Ordering::Acquire) {
            let h = OwnedHandle(unsafe {
                CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    4096,
                    4096,
                    0,
                    if sd.is_null() { std::ptr::null() } else { &sa },
                )
            });
            if !h.is_valid() {
                log::warn!("control pipe unavailable: {}", crate::wstr::last_error_string());
                return;
            }
            let connected =
                unsafe { ConnectNamedPipe(h.0, std::ptr::null_mut()) } != 0 || last_error() == ERROR_PIPE_CONNECTED;
            if !connected || stop.load(Ordering::Acquire) {
                continue;
            }
            // On its own thread, so that a client that sends or reads nothing cannot block the others.
            let (events, shared, load) = (events.clone(), shared.clone(), load.clone());
            let _ = std::thread::Builder::new().name("control-client".into()).spawn(move || {
                let h = h;
                let line = read_line(h.0);
                let reply = handle_line(&line, &events, &shared, &*load);
                write_all(h.0, reply.as_bytes());
                unsafe { DisconnectNamedPipe(h.0) };
            });
        }
    })
}

/// Wakes a server blocked in `ConnectNamedPipe` so it can observe the stop flag.
pub fn wake_server() {
    let _ = request("ping");
}

/// Client side.
pub fn request(command: &str) -> Result<String, String> {
    let name = wide(crate::PIPE_NAME);
    let open = || {
        OwnedHandle(unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        })
    };
    let mut h = open();
    for _ in 0..5 {
        // Another client was faster.
        if h.is_valid() || last_error() != ERROR_PIPE_BUSY {
            break;
        }
        unsafe { WaitNamedPipeW(name.as_ptr(), 1000) };
        h = open();
    }
    if !h.is_valid() {
        return Err(format!(
            "cannot reach the NvidiaShieldControllerRemap service: {}",
            crate::wstr::last_error_string()
        ));
    }
    write_all(h.0, format!("{command}\n").as_bytes());
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let mut n = 0u32;
        let ok = unsafe { ReadFile(h.0, buf.as_mut_ptr(), buf.len() as u32, &mut n, std::ptr::null_mut()) };
        if ok == 0 || n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    Ok(String::from_utf8_lossy(&out).to_string())
}
