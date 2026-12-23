//! Configuration (TOML).
//!
//! The defaults are the verified behaviour; the product works without any configuration file.
//! An invalid file never prevents the driver from running: [`Config::load_or_default`] logs the
//! problem and falls back to defaults.

use crate::remap::{self, Button, ButtonTable};
use crate::stick::{DeadzoneMode, StickParams, DEFAULT_DEADZONE, RAW_CENTER};
use crate::trigger::{TriggerProfile, TriggerProfileName};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub sticks: Sticks,
    pub triggers: Triggers,
    pub buttons: Buttons,
    pub rumble: Rumble,
    pub experimental: Experimental,
    pub windows: WindowsOptions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    /// error | warn | info | debug | trace
    pub log_level: String,
    /// Log decoded reports (rate limited) – for troubleshooting.
    pub diagnostic: bool,
    /// Hide / grab / seize the physical controller while it is being remapped.
    pub hide_physical: bool,
    /// Additional NVIDIA product IDs to claim (unvalidated; see docs/controller-protocol.md).
    pub extra_product_ids: Vec<u16>,
    /// Start in paused state (remapping off, physical controller untouched).
    pub start_paused: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sticks {
    /// Deadzone in raw units (0–20000). Verified default: 1800.
    pub deadzone: u16,
    /// Separate right-stick deadzone; `None` = same as `deadzone`.
    pub right_deadzone: Option<u16>,
    pub deadzone_mode: DeadzoneMode,
    /// Ramp output from the deadzone edge (true) or hard cut-off (false).
    pub rescale: bool,
    /// Opt-in automatic centre calibration at connect time.
    pub auto_center: bool,
    /// Verified mapping inverts both Y axes for Xbox output. Change only for special needs.
    pub invert_left_y: bool,
    pub invert_right_y: bool,
    /// 1.0 = linear; above 1 finer near the centre, below 1 faster. Full deflection stays full.
    pub curve: f64,
    /// The left stick acts as the right one and the other way round.
    pub swap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TriggerSource {
    /// Bytes 5–8: verified on the user's hardware (default).
    #[default]
    #[serde(rename = "bytes-5-8")]
    Bytes5To8,
    /// Bytes 19–22: the location SDL's open-source driver reads (fallback for testing).
    #[serde(rename = "bytes-19-22")]
    Bytes19To22,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Triggers {
    pub profile: TriggerProfileName,
    /// Used by the `custom` profile.
    pub deadzone: u16,
    pub full_scale: u16,
    pub curve: f64,
    pub source: TriggerSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Buttons {
    /// Also map the NVIDIA logo button (byte 17, bit 0) to Guide. The verified mapping uses
    /// the Home button (bit 2) for Guide; this is an additional, opt-in source.
    pub nvidia_button_as_guide: bool,
    /// Buttons that press and release themselves while held; see [`remap`].
    pub turbo: Vec<Button>,
    /// Presses per second.
    pub turbo_rate: f64,
    /// While this button is held, `layer` applies.
    pub layer_button: Option<Button>,
    /// button = what it acts as.
    pub remap: ButtonTable,
    pub layer: ButtonTable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rumble {
    /// Forward game rumble to the SHIELD controller. Protocol cross-checked against SDL and
    /// the Linux kernel driver but not yet hardware-verified by this project: opt-in.
    pub enabled: bool,
    /// 0.0–1.0 multiplier.
    pub strength: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Experimental {
    /// Periodically query battery / charger state (status output only).
    pub battery_query: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowsOptions {
    /// Restart the controller's device node the first time it is hidden, so applications that
    /// already had it open lose their handle (HidHide only blocks *new* opens).
    pub restart_device_on_first_hide: bool,
    /// Enable HidHide cloaking even if it is off and other applications have entries in its
    /// device list (this also activates their entries). Off by default to preserve their setup.
    pub force_enable_hidhide: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            log_level: "info".into(),
            diagnostic: false,
            hide_physical: true,
            extra_product_ids: Vec::new(),
            start_paused: false,
        }
    }
}

impl Default for Sticks {
    fn default() -> Self {
        Sticks {
            deadzone: DEFAULT_DEADZONE,
            right_deadzone: None,
            deadzone_mode: DeadzoneMode::Axial,
            rescale: true,
            auto_center: false,
            invert_left_y: true,
            invert_right_y: true,
            curve: 1.0,
            swap: false,
        }
    }
}

impl Default for Triggers {
    fn default() -> Self {
        Triggers {
            profile: TriggerProfileName::Linear,
            deadzone: TriggerProfile::LINEAR.deadzone,
            full_scale: TriggerProfile::LINEAR.full_scale,
            curve: 1.0,
            source: TriggerSource::Bytes5To8,
        }
    }
}

impl Default for Buttons {
    fn default() -> Self {
        Buttons {
            nvidia_button_as_guide: false,
            turbo: Vec::new(),
            turbo_rate: 10.0,
            layer_button: None,
            remap: ButtonTable::new(),
            layer: ButtonTable::new(),
        }
    }
}

impl Default for Rumble {
    fn default() -> Self {
        Rumble { enabled: false, strength: 1.0 }
    }
}

impl Default for WindowsOptions {
    fn default() -> Self {
        WindowsOptions { restart_device_on_first_hide: true, force_enable_hidhide: false }
    }
}

impl Config {
    /// Parses and validates TOML text.
    pub fn from_toml(text: &str) -> Result<Config, String> {
        let cfg: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Loads `path`; a missing file yields defaults, an invalid file yields defaults plus the
    /// error message so the caller can log it.
    pub fn load_or_default(path: &Path) -> (Config, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => match Config::from_toml(&text) {
                Ok(c) => (c, None),
                Err(e) => (Config::default(), Some(format!("{}: {e}", path.display()))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Config::default(), None),
            Err(e) => (Config::default(), Some(format!("{}: {e}", path.display()))),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.general.log_level.as_str(), "error" | "warn" | "info" | "debug" | "trace") {
            return Err(format!("general.log_level '{}' is invalid", self.general.log_level));
        }
        if self.sticks.deadzone > 20000 || self.sticks.right_deadzone.unwrap_or(0) > 20000 {
            return Err("sticks.deadzone must be between 0 and 20000".into());
        }
        if !(0.1..=10.0).contains(&self.sticks.curve) {
            return Err("sticks.curve must be between 0.1 and 10".into());
        }
        remap::validate(&self.buttons)?;
        self.trigger_profile()?;
        if !(0.0..=1.0).contains(&self.rumble.strength) || !self.rumble.strength.is_finite() {
            return Err("rumble.strength must be between 0.0 and 1.0".into());
        }
        Ok(())
    }

    /// The effective trigger profile.
    pub fn trigger_profile(&self) -> Result<TriggerProfile, String> {
        match self.triggers.profile {
            TriggerProfileName::Linear => Ok(TriggerProfile::LINEAR),
            TriggerProfileName::LegacyV4 => Ok(TriggerProfile::LEGACY_V4),
            TriggerProfileName::Custom => {
                TriggerProfile::custom(self.triggers.deadzone, self.triggers.full_scale, self.triggers.curve)
            }
        }
    }

    pub fn left_stick(&self) -> StickParams {
        StickParams {
            deadzone: self.sticks.deadzone,
            mode: self.sticks.deadzone_mode,
            rescale: self.sticks.rescale,
            center_x: RAW_CENTER,
            center_y: RAW_CENTER,
            invert_y: self.sticks.invert_left_y,
            curve: self.sticks.curve,
        }
    }

    pub fn right_stick(&self) -> StickParams {
        StickParams {
            deadzone: self.sticks.right_deadzone.unwrap_or(self.sticks.deadzone),
            invert_y: self.sticks.invert_right_y,
            ..self.left_stick()
        }
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}

/// The commented default configuration shipped by the installers.
pub const DEFAULT_CONFIG_TOML: &str = r#"# NvidiaShieldControllerRemap configuration
#
# The defaults below are the verified mapping. You do not need to edit this file.
# After editing, run `nvidiashieldcontrollerremap reload` (or restart the service).

[general]
log_level = "info"          # error | warn | info | debug | trace
diagnostic = false          # log decoded reports (rate limited) for troubleshooting
hide_physical = true        # hide/grab the physical SHIELD controller while remapping
extra_product_ids = []      # unvalidated NVIDIA PIDs to try, e.g. [0x7213]; see docs
start_paused = false

[sticks]
deadzone = 1800             # raw units (0-20000)
# right_deadzone = 1800     # optional separate right-stick deadzone
deadzone_mode = "axial"     # axial | radial
rescale = true              # ramp from deadzone edge (true) or hard cut-off (false)
auto_center = false         # opt-in automatic centre calibration
invert_left_y = true        # verified mapping; do not change unless you know why
invert_right_y = true
curve = 1.0                 # 1.0 linear, >1 finer aim near the centre, <1 faster
swap = false                # swap the left and right stick

[triggers]
profile = "linear"          # linear (full range, default) | legacy-v4 | custom
deadzone = 250              # custom profile only
full_scale = 65535          # custom profile only
curve = 1.0                 # custom profile only: 1.0 linear, <1 more sensitive, >1 less
source = "bytes-5-8"        # bytes-5-8 (verified) | bytes-19-22 (SDL layout, testing only)

[buttons]
nvidia_button_as_guide = false   # Home is Guide; optionally also use the NVIDIA logo button
turbo = []                       # buttons that repeat while held, e.g. ["a", "rt"]
turbo_rate = 10.0                # presses per second (1-20)
# layer_button = "nvidia"        # hold this button to use the table [buttons.layer]

# Make buttons act as other buttons. Names: a b x y lb rb lt rt back start l3 r3 up down left
# right home nvidia. "none" switches a button off.
[buttons.remap]
# a = "b"
# b = "a"
# nvidia = "back"

# Used while layer_button is held. Buttons that are not listed work as usual.
[buttons.layer]
# a = "up"

[rumble]
enabled = false             # experimental: forward game rumble to the controller
strength = 1.0              # 0.0 - 1.0

[experimental]
battery_query = false       # query battery/charger state for `nvidiashieldcontrollerremap status`

[windows]
restart_device_on_first_hide = true
force_enable_hidhide = false
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_default_file_equals_builtin_defaults() {
        let parsed = Config::from_toml(DEFAULT_CONFIG_TOML).expect("shipped config must parse");
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn empty_file_is_default() {
        assert_eq!(Config::from_toml("").unwrap(), Config::default());
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(Config::from_toml("[sticks]\ndeadzon = 3\n").is_err());
    }

    #[test]
    fn invalid_values_are_rejected() {
        assert!(Config::from_toml("[general]\nlog_level='loud'\n").is_err());
        assert!(Config::from_toml("[triggers]\nprofile='custom'\ndeadzone=9000\nfull_scale=100\n").is_err());
        assert!(Config::from_toml("[rumble]\nstrength=2.0\n").is_err());
    }

    #[test]
    fn profiles() {
        let c = Config::from_toml("[triggers]\nprofile='legacy-v4'\n").unwrap();
        assert_eq!(c.trigger_profile().unwrap(), TriggerProfile::LEGACY_V4);
        let c = Config::from_toml("[triggers]\nprofile='custom'\ndeadzone=0\nfull_scale=60000\ncurve=0.8\n").unwrap();
        let p = c.trigger_profile().unwrap();
        assert_eq!((p.deadzone, p.full_scale), (0, 60000));
    }

    #[test]
    fn hex_product_ids_parse() {
        let c = Config::from_toml("[general]\nextra_product_ids=[0x7213]\n").unwrap();
        assert_eq!(c.general.extra_product_ids, vec![0x7213]);
    }

    #[test]
    fn load_missing_and_invalid_files() {
        let dir = std::env::temp_dir().join(format!("sax-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (c, err) = Config::load_or_default(&dir.join("missing.toml"));
        assert_eq!(c, Config::default());
        assert!(err.is_none());
        let bad = dir.join("bad.toml");
        std::fs::write(&bad, "this is not toml = = =").unwrap();
        let (c, err) = Config::load_or_default(&bad);
        assert_eq!(c, Config::default());
        assert!(err.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
