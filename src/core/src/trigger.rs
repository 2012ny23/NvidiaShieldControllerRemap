//! Analog trigger processing.
//!
//! Raw trigger values are **unsigned** 16-bit little-endian (0 = released, 65535 = fully
//! depressed on the tested hardware). The processing pipeline is:
//!
//! ```text
//! t = clamp((raw - deadzone) / (full_scale - deadzone), 0, 1)   // linear, saturating
//! t = t ^ curve                                                  // optional response curve
//! u8  = round(t * 255)         (XInput / ViGEm / evdev 0..255)
//! u16 = round(t * 65535)       (full-resolution output for backends that use it)
//! ```
//!
//! All arithmetic is done in `f64` on the full 16-bit input and quantised exactly once at the
//! end, so no analog resolution is lost before the output stage. Every stage is monotonic
//! non-decreasing, hence increasing physical pressure can never decrease the output, and a
//! fully depressed trigger (65535) always produces the maximum output.
//!
//! Profiles:
//! * `linear` (default) – calibrated to the observed physical range: deadzone 250,
//!   full scale 65535, curve 1.0.
//! * `legacy-v4` – the parameters of the earlier Python implementation (deadzone 250,
//!   full-scale 8000, curve 0.65). Preserved for users who liked its feel; note that it
//!   saturates at ~12 % of physical travel.
//! * `custom` – user supplied deadzone / full_scale / curve.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TriggerProfileName {
    #[default]
    Linear,
    LegacyV4,
    Custom,
}

/// Parameters of a trigger response.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerProfile {
    /// Raw values at or below this are reported as fully released.
    pub deadzone: u16,
    /// Raw value at which the output saturates.
    pub full_scale: u16,
    /// Response-curve exponent: 1.0 = linear, < 1 = more sensitive early, > 1 = less.
    pub curve: f64,
}

impl TriggerProfile {
    /// Calibrated full-range linear profile (default).
    pub const LINEAR: TriggerProfile = TriggerProfile { deadzone: 250, full_scale: 65535, curve: 1.0 };
    /// The earlier implementation's parameters (early saturation at 8000 raw units).
    pub const LEGACY_V4: TriggerProfile = TriggerProfile { deadzone: 250, full_scale: 8000, curve: 0.65 };

    /// Validates and normalises user-supplied parameters.
    pub fn custom(deadzone: u16, full_scale: u16, curve: f64) -> Result<TriggerProfile, String> {
        if full_scale <= deadzone {
            return Err(format!("trigger full_scale ({full_scale}) must be greater than deadzone ({deadzone})"));
        }
        if !curve.is_finite() || !(0.1..=10.0).contains(&curve) {
            return Err(format!("trigger curve ({curve}) must be between 0.1 and 10"));
        }
        Ok(TriggerProfile { deadzone, full_scale, curve })
    }

    /// Normalised output 0.0…1.0.
    #[inline]
    pub fn normalized(&self, raw: u16) -> f64 {
        if raw <= self.deadzone {
            return 0.0;
        }
        let span = (self.full_scale as f64 - self.deadzone as f64).max(1.0);
        let t = ((raw as f64 - self.deadzone as f64) / span).clamp(0.0, 1.0);
        if (self.curve - 1.0).abs() < f64::EPSILON {
            t
        } else {
            t.powf(self.curve)
        }
    }

    /// Returns `(u8_value, u16_value)`.
    #[inline]
    pub fn apply(&self, raw: u16) -> (u8, u16) {
        let t = self.normalized(raw);
        ((t * 255.0).round() as u8, (t * 65535.0).round() as u16)
    }
}

/// Converts a value that was (incorrectly) decoded as a *signed* 16-bit integer back to its
/// unsigned magnitude – the fix for the original "full trigger reads as −1" bug. Kept as an
/// explicit, tested helper so legacy captures expressed in signed units can be replayed.
#[inline]
pub fn signed_to_unsigned(raw: i32) -> u16 {
    if raw >= 0 {
        raw.min(65535) as u16
    } else {
        (raw + 65536).clamp(0, 65535) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn released_is_zero_and_full_is_max() {
        for p in [TriggerProfile::LINEAR, TriggerProfile::LEGACY_V4] {
            assert_eq!(p.apply(0), (0, 0));
            assert_eq!(p.apply(p.deadzone), (0, 0));
            assert_eq!(p.apply(65535), (255, 65535));
        }
    }

    #[test]
    fn full_travel_is_monotonic_for_every_raw_value() {
        for p in [
            TriggerProfile::LINEAR,
            TriggerProfile::LEGACY_V4,
            TriggerProfile::custom(0, 65535, 2.2).unwrap(),
            TriggerProfile::custom(1000, 40000, 0.4).unwrap(),
        ] {
            let mut prev = (0u8, 0u16);
            for raw in 0u32..=65535 {
                let v = p.apply(raw as u16);
                assert!(v.0 >= prev.0 && v.1 >= prev.1, "{p:?} not monotonic at raw={raw}");
                prev = v;
            }
            assert_eq!(prev, (255, 65535), "{p:?} must end at maximum");
        }
    }

    #[test]
    fn signed_wraparound_boundary_32767_32768() {
        let p = TriggerProfile::LINEAR;
        let below = p.apply(32767);
        let above = p.apply(32768);
        assert!(above.1 > below.1, "crossing the signed boundary must keep increasing");
        assert!(below.0 >= 127 && above.0 <= 128);
        // Legacy signed decoding helpers.
        assert_eq!(signed_to_unsigned(32767), 32767);
        assert_eq!(signed_to_unsigned(-32768), 32768);
        assert_eq!(signed_to_unsigned(-1), 65535);
        assert_eq!(signed_to_unsigned(0), 0);
    }

    #[test]
    fn partial_press_is_partial() {
        let (b, w) = TriggerProfile::LINEAR.apply(32768);
        assert!((120..=135).contains(&b), "{b}");
        assert!((30000..=35000).contains(&w), "{w}");
    }

    #[test]
    fn legacy_profile_saturates_early() {
        assert_eq!(TriggerProfile::LEGACY_V4.apply(8000).0, 255);
        assert_eq!(TriggerProfile::LEGACY_V4.apply(20000).0, 255);
        assert!(TriggerProfile::LINEAR.apply(8000).0 < 40);
    }

    #[test]
    fn custom_validation() {
        assert!(TriggerProfile::custom(500, 400, 1.0).is_err());
        assert!(TriggerProfile::custom(0, 65535, 0.0).is_err());
        assert!(TriggerProfile::custom(0, 65535, f64::NAN).is_err());
        assert!(TriggerProfile::custom(0, 65535, 1.0).is_ok());
    }
}
