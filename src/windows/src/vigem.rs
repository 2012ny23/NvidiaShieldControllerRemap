//! Virtual Xbox 360 controller through ViGEmBus.
//!
//! ViGEmBus can emulate an Xbox 360 wired controller (and a DualShock 4); it has no Xbox One
//! target. To XInput and Windows.Gaming.Input the difference is immaterial: both expose the
//! same buttons, axes and two rumble motors (Xbox One impulse triggers are not available
//! through XInput anyway).

use nvidiashieldcontrollerremap_core::engine::VirtualPad;
use nvidiashieldcontrollerremap_core::rumble::RumbleInbox;
use nvidiashieldcontrollerremap_core::XboxState;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use vigem_client::{Client, TargetId, XButtons, XGamepad, Xbox360Wired};

/// Checks that the ViGEmBus driver is installed and reachable.
pub fn check_available() -> Result<(), String> {
    Client::connect().map(|_| ()).map_err(|e| format!("ViGEmBus is not available ({e:?})"))
}

pub struct VigemPad {
    target: Xbox360Wired<Client>,
    rumble: Arc<Mutex<RumbleInbox>>,
    notifications: Option<JoinHandle<()>>,
    name: String,
}

impl VigemPad {
    pub fn create(slot: usize) -> Result<VigemPad, String> {
        let client = Client::connect().map_err(|e| format!("ViGEmBus connect: {e:?}"))?;
        let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
        target.plugin().map_err(|e| format!("ViGEmBus plug-in: {e:?}"))?;
        target.wait_ready().map_err(|e| format!("ViGEmBus wait_ready: {e:?}"))?;
        let rumble = Arc::new(Mutex::new(RumbleInbox::default()));
        let notifications = match target.request_notification() {
            Ok(req) => {
                let r = rumble.clone();
                Some(req.spawn_thread(move |_, n| {
                    let (large, small) = (n.large_motor as u16 * 257, n.small_motor as u16 * 257);
                    r.lock().unwrap_or_else(|e| e.into_inner()).put(large, small);
                }))
            }
            Err(e) => {
                log::warn!("rumble notifications unavailable: {e:?}");
                None
            }
        };
        let index = target.get_user_index().ok();
        let name = match index {
            Some(i) => format!("Xbox 360-compatible controller (ViGEmBus, XInput player {})", i + 1),
            None => format!("Xbox 360-compatible controller (ViGEmBus, slot {})", slot + 1),
        };
        Ok(VigemPad { target, rumble, notifications, name })
    }
}

impl VirtualPad for VigemPad {
    fn update(&mut self, s: &XboxState) -> Result<(), String> {
        let g = XGamepad {
            buttons: XButtons(s.buttons),
            left_trigger: s.left_trigger,
            right_trigger: s.right_trigger,
            thumb_lx: s.lx,
            thumb_ly: s.ly,
            thumb_rx: s.rx,
            thumb_ry: s.ry,
        };
        self.target.update(&g).map_err(|e| format!("ViGEmBus update: {e:?}"))
    }

    fn poll_rumble(&mut self) -> Option<(u16, u16)> {
        self.rumble.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Drop for VigemPad {
    fn drop(&mut self) {
        // Unplugging aborts the pending notification request, which ends the thread.
        let _ = self.target.unplug();
        if let Some(t) = self.notifications.take() {
            let _ = t.join();
        }
    }
}
