//! Daemon status, shared between the engine, the control channel and the CLI.

use crate::ids::Transport;
use crate::protocol::{BatteryInfo, ChargerInfo};
use crate::session::Counters;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub struct ControllerStatus {
    pub key: String,
    pub name: String,
    pub transport: Transport,
    pub product_id: u16,
    pub serial: Option<String>,
    pub slot: usize,
    pub phase: String,
    pub virtual_name: Option<String>,
    pub hidden: bool,
    pub rumble_enabled: bool,
    pub counters: Counters,
    pub battery: Option<BatteryInfo>,
    pub charger: Option<ChargerInfo>,
    pub last_error: Option<String>,
}

impl ControllerStatus {
    pub fn new(
        key: &str,
        name: &str,
        transport: Transport,
        product_id: u16,
        serial: Option<String>,
        slot: usize,
    ) -> Self {
        ControllerStatus {
            key: key.to_string(),
            name: name.to_string(),
            transport,
            product_id,
            serial,
            slot,
            phase: "starting".into(),
            virtual_name: None,
            hidden: false,
            rumble_enabled: false,
            counters: Counters::default(),
            battery: None,
            charger: None,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DaemonStatus {
    pub version: String,
    pub platform: String,
    pub paused: bool,
    pub backend_ok: bool,
    pub backend_message: String,
    pub controllers: Vec<ControllerStatus>,
    /// Notes such as "device X released: unsupported layout".
    pub notes: Vec<String>,
}

impl DaemonStatus {
    pub fn controller_mut(&mut self, key: &str) -> Option<&mut ControllerStatus> {
        self.controllers.iter_mut().find(|c| c.key == key)
    }

    pub fn upsert(&mut self, s: ControllerStatus) {
        if let Some(c) = self.controller_mut(&s.key) {
            *c = s;
        } else {
            self.controllers.push(s);
            self.controllers.sort_by_key(|c| c.slot);
        }
    }

    pub fn remove(&mut self, key: &str) {
        self.controllers.retain(|c| c.key != key);
    }

    pub fn note(&mut self, msg: impl Into<String>) {
        self.notes.push(msg.into());
        let n = self.notes.len();
        if n > 20 {
            self.notes.drain(..n - 20);
        }
    }

    /// Human readable multi-line rendering used by `nvidiashieldcontrollerremap status`.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "NvidiaShieldControllerRemap {} ({})", self.version, self.platform);
        let _ = writeln!(s, "state: {}", if self.paused { "paused" } else { "running" });
        let _ = writeln!(
            s,
            "virtual controller backend: {}{}",
            if self.backend_ok { "ok" } else { "UNAVAILABLE" },
            if self.backend_message.is_empty() { String::new() } else { format!(" - {}", self.backend_message) }
        );
        if self.controllers.is_empty() {
            let _ = writeln!(s, "controllers: none connected");
        }
        for c in &self.controllers {
            let _ = writeln!(s, "controller #{}: {} [{} PID {:#06x}]", c.slot + 1, c.name, c.transport, c.product_id);
            if let Some(serial) = &c.serial {
                let _ = writeln!(s, "  id: {serial}");
            }
            let _ = writeln!(s, "  phase: {}", c.phase);
            let _ = writeln!(s, "  virtual: {}", c.virtual_name.as_deref().unwrap_or("-"));
            let _ = writeln!(s, "  physical hidden: {}", if c.hidden { "yes" } else { "no" });
            let _ = writeln!(s, "  rumble: {}", if c.rumble_enabled { "on" } else { "off" });
            let k = &c.counters;
            let _ = writeln!(
                s,
                "  reports: {} state, {} changes, {} ignored, {} command, {} malformed",
                k.state_reports, k.state_changes, k.ignored_reports, k.command_responses, k.malformed_reports
            );
            if let Some(b) = &c.battery {
                let _ = writeln!(
                    s,
                    "  battery (experimental): kernel-layout {} / SDL-layout {}",
                    b.percent_kernel_layout.map(|p| format!("{p}%")).unwrap_or("-".into()),
                    b.level_sdl_layout.map(|l| format!("{}%", l as u32 * 20)).unwrap_or("-".into())
                );
            }
            if let Some(ch) = &c.charger {
                let _ = writeln!(s, "  charger (experimental): connected={} state={}", ch.connected, ch.state);
            }
            if let Some(e) = &c.last_error {
                let _ = writeln!(s, "  last error: {e}");
            }
        }
        for n in &self.notes {
            let _ = writeln!(s, "note: {n}");
        }
        s
    }

    /// Plain-language status for people rather than logs (`nvidiashieldcontrollerremap summary`; shown by the
    /// macOS NvidiaShieldControllerRemap app).
    pub fn to_summary(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "{}",
            if self.paused {
                "NvidiaShieldControllerRemap is paused."
            } else {
                "NvidiaShieldControllerRemap is running."
            }
        );
        let _ = writeln!(s);
        if self.controllers.is_empty() {
            let _ = writeln!(s, "No SHIELD controller is connected.");
            let _ =
                writeln!(s, "Plug it in with a USB cable that carries data, or pair the 2017 model over Bluetooth.");
        }
        for c in &self.controllers {
            let state = match c.phase.as_str() {
                "active" => format!("working as Xbox controller {}", c.slot + 1),
                p if p.starts_with("paused") => "paused, left untouched".to_string(),
                p if p.starts_with("detected") => "connected, left untouched".to_string(),
                other => other.to_string(),
            };
            let transport = c.transport.to_string();
            if c.name.to_ascii_lowercase().contains(&transport.to_ascii_lowercase()) {
                let _ = writeln!(s, "{}: {state}", c.name);
            } else {
                let _ = writeln!(s, "{} ({transport}): {state}", c.name);
            }
        }
        if !self.backend_ok {
            let _ = writeln!(s);
            let _ = writeln!(s, "Virtual Xbox controller: not available.");
            if !self.backend_message.is_empty() {
                let _ = writeln!(s, "{}", self.backend_message);
            }
        }
        for n in &self.notes {
            let _ = writeln!(s, "\nNote: {n}");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(phase: &str, backend_ok: bool, paused: bool) -> DaemonStatus {
        let mut c =
            ControllerStatus::new("k", "NVIDIA Controller v01.04 (Bluetooth)", Transport::Bluetooth, 0x7214, None, 0);
        c.phase = phase.into();
        DaemonStatus {
            version: "1".into(),
            platform: "test".into(),
            paused,
            backend_ok,
            backend_message: if backend_ok { String::new() } else { "needs an entitlement".into() },
            controllers: vec![c],
            notes: vec![],
        }
    }

    #[test]
    fn summary_is_plain_language() {
        let s = status("active", true, false).to_summary();
        assert!(s.starts_with("NvidiaShieldControllerRemap is running."));
        assert!(s.contains("NVIDIA Controller v01.04 (Bluetooth): working as Xbox controller 1"));
        assert!(!s.contains("not available"));

        let s = status("detected - left untouched (no virtual controller available)", false, false).to_summary();
        assert!(s.contains("(Bluetooth): connected, left untouched"));
        assert!(s.contains("Virtual Xbox controller: not available.\nneeds an entitlement"));

        let s = status("paused - left untouched", true, true).to_summary();
        assert!(s.starts_with("NvidiaShieldControllerRemap is paused."));
        assert!(s.contains("paused, left untouched"));

        let mut st = status("active", true, false);
        st.controllers.clear();
        assert!(st.to_summary().contains("No SHIELD controller is connected."));
        assert!(st.to_text().contains("controllers: none connected"));
        // Transport is appended when the name does not already include it.
        st.controllers.push(ControllerStatus::new("u", "NVIDIA Controller v01.04", Transport::Usb, 0x7214, None, 1));
        st.controllers[0].phase = "active".into();
        assert!(st.to_summary().contains("NVIDIA Controller v01.04 (USB): working as Xbox controller 2"));
    }
}
