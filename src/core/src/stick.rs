//! Analog stick normalisation.
//!
//! Raw stick values are unsigned 16-bit, centre 32768, range ≈ 0–65535. Output is a signed
//! 16-bit XInput value. The vertical axes are inverted for Xbox output (verified mapping): a
//! raw value **below** the centre means *up* and becomes a **positive** XInput Y.
//!
//! Deadzone (default 1800 raw units, configurable):
//! * `axial`  – applied to each axis independently (default; matches the per-axis raw-unit
//!   deadzone of the earlier implementation).
//! * `radial` – applied to the stick's vector magnitude (no "plus-shaped" snapping).
//!
//! With `rescale = true` (default) the output ramps from 0 at the deadzone edge to full scale
//! at the physical end-stop, so there is no jump at the deadzone edge and full deflection still
//! reaches ±32767/−32768. With `rescale = false` there is no ramp: values outside the deadzone
//! keep their size (hard cut-off).
//!
//! Each half of an axis is scaled by its own extent (centre→0 and centre→65535 differ by one
//! unit), so both full deflections reach the exact XInput limits and the centre maps to 0.

use serde::{Deserialize, Serialize};

/// Nominal raw centre.
pub const RAW_CENTER: u16 = 32768;
/// Default deadzone in raw units (from the verified implementation).
pub const DEFAULT_DEADZONE: u16 = 1800;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DeadzoneMode {
    #[default]
    Axial,
    Radial,
}

/// Per-stick processing parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickParams {
    pub deadzone: u16,
    pub mode: DeadzoneMode,
    pub rescale: bool,
    /// Raw centre for X and Y (normally 32768; auto-centre calibration may adjust it).
    pub center_x: u16,
    pub center_y: u16,
    /// Invert Y for Xbox output (verified: true).
    pub invert_y: bool,
    /// Exponent for the deflection: 1.0 = linear.
    pub curve: f64,
}

impl Default for StickParams {
    fn default() -> Self {
        StickParams {
            deadzone: DEFAULT_DEADZONE,
            mode: DeadzoneMode::Axial,
            rescale: true,
            center_x: RAW_CENTER,
            center_y: RAW_CENTER,
            invert_y: true,
            curve: 1.0,
        }
    }
}

/// Signed displacement from the centre plus the extents of the positive and negative halves,
/// already oriented for output (positive = right / up).
#[derive(Debug, Clone, Copy)]
struct Oriented {
    d: i32,
    pos_extent: i32,
    neg_extent: i32,
}

#[inline]
fn orient(raw: u16, center: u16, invert: bool) -> Oriented {
    let raw = raw as i32;
    let c = center as i32;
    if invert {
        // Below the centre (towards 0) is positive output.
        Oriented { d: c - raw, pos_extent: c.max(1), neg_extent: (65535 - c).max(1) }
    } else {
        Oriented { d: raw - c, pos_extent: (65535 - c).max(1), neg_extent: c.max(1) }
    }
}

#[inline]
fn to_i16_scaled(fraction: f64, positive: bool) -> i16 {
    let f = fraction.clamp(0.0, 1.0);
    if positive {
        (f * 32767.0).round() as i16
    } else {
        -((f * 32768.0).round() as i32) as i16
    }
}

fn axial(o: Oriented, dz: i32, rescale: bool) -> i16 {
    let mag = o.d.abs();
    if mag <= dz {
        return 0;
    }
    let positive = o.d > 0;
    let extent = if positive { o.pos_extent } else { o.neg_extent };
    if rescale {
        let span = (extent - dz).max(1);
        to_i16_scaled((mag - dz) as f64 / span as f64, positive)
    } else {
        to_i16_scaled(mag as f64 / extent as f64, positive)
    }
}

/// Processes one stick. Returns `(x, y)` in XInput convention (Y up = positive).
pub fn process(raw_x: u16, raw_y: u16, p: &StickParams) -> (i16, i16) {
    let (x, y) = without_curve(raw_x, raw_y, p);
    if p.curve == 1.0 || (x, y) == (0, 0) {
        return (x, y);
    }
    // By the stick's distance from the centre, so that its direction stays the same.
    let norm = |v: i16| v as f64 / if v >= 0 { 32767.0 } else { 32768.0 };
    let (nx, ny) = (norm(x), norm(y));
    let scale = nx.hypot(ny).min(1.0).powf(p.curve - 1.0);
    (to_i16_scaled((nx * scale).abs(), x >= 0), to_i16_scaled((ny * scale).abs(), y >= 0))
}

fn without_curve(raw_x: u16, raw_y: u16, p: &StickParams) -> (i16, i16) {
    let ox = orient(raw_x, p.center_x, false);
    let oy = orient(raw_y, p.center_y, p.invert_y);
    let dz = p.deadzone as i32;
    match p.mode {
        DeadzoneMode::Axial => (axial(ox, dz, p.rescale), axial(oy, dz, p.rescale)),
        DeadzoneMode::Radial => {
            // Normalise each half by its own extent so the unit circle reaches the end-stops.
            let nx = ox.d as f64 / if ox.d >= 0 { ox.pos_extent } else { ox.neg_extent } as f64;
            let ny = oy.d as f64 / if oy.d >= 0 { oy.pos_extent } else { oy.neg_extent } as f64;
            let mag = (nx * nx + ny * ny).sqrt();
            let dzn = dz as f64 / 32768.0;
            if mag <= dzn {
                return (0, 0);
            }
            let scale = if p.rescale { ((mag - dzn) / (1.0 - dzn).max(1e-9)).min(1.0) / mag } else { 1.0 };
            let fx = nx * scale;
            let fy = ny * scale;
            (to_i16_scaled(fx.abs(), fx >= 0.0), to_i16_scaled(fy.abs(), fy >= 0.0))
        }
    }
}

/// Opt-in automatic centre calibration.
///
/// Collects samples while the stick is plausibly at rest (within ±`window` of the nominal
/// centre and motionless: all samples within ±`stillness` of the first) and then fixes the centre to the median of those samples,
/// clamped to ±`max_offset` of nominal. Disabled by default (`sticks.auto_center = false`).
#[derive(Debug, Clone)]
pub struct CenterCalibrator {
    samples: Vec<u16>,
    needed: usize,
    window: u16,
    stillness: u16,
    max_offset: u16,
    result: Option<u16>,
}

impl CenterCalibrator {
    pub fn new() -> Self {
        CenterCalibrator {
            samples: Vec::with_capacity(32),
            needed: 32,
            window: 6000,
            stillness: 400,
            max_offset: 3000,
            result: None,
        }
    }

    /// Feeds one raw sample; returns the calibrated centre once available.
    pub fn feed(&mut self, raw: u16) -> Option<u16> {
        if self.result.is_some() {
            return self.result;
        }
        let near = (raw as i32 - RAW_CENTER as i32).unsigned_abs() <= self.window as u32;
        // Compared with the first sample, not the previous one: a slow push is not rest.
        if self.samples.first().is_some_and(|first| first.abs_diff(raw) > self.stillness) {
            self.samples.clear();
        }
        if near {
            self.samples.push(raw);
        } else {
            self.samples.clear();
        }
        if self.samples.len() >= self.needed {
            let mut s = self.samples.clone();
            s.sort_unstable();
            let median = s[s.len() / 2] as i32;
            let lo = RAW_CENTER as i32 - self.max_offset as i32;
            let hi = RAW_CENTER as i32 + self.max_offset as i32;
            self.result = Some(median.clamp(lo, hi) as u16);
        }
        self.result
    }

    pub fn result(&self) -> Option<u16> {
        self.result
    }
}

impl Default for CenterCalibrator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> StickParams {
        StickParams::default()
    }

    #[test]
    fn centre_is_zero() {
        assert_eq!(process(32768, 32768, &p()), (0, 0));
    }

    #[test]
    fn full_deflection_reaches_limits() {
        // X: 0 = full left, 65535 = full right.
        assert_eq!(process(0, 32768, &p()).0, -32768);
        assert_eq!(process(65535, 32768, &p()).0, 32767);
        // Y inverted: raw 0 = up = +32767, raw 65535 = down = -32768.
        assert_eq!(process(32768, 0, &p()).1, 32767);
        assert_eq!(process(32768, 65535, &p()).1, -32768);
    }

    #[test]
    fn deadzone_edges() {
        let q = p();
        assert_eq!(process(32768 + 1800, 32768, &q).0, 0);
        assert_eq!(process(32768 - 1800, 32768, &q).0, 0);
        assert!(process(32768 + 1801, 32768, &q).0 > 0);
        assert!(process(32768 - 1801, 32768, &q).0 < 0);
        // Rescaled: just outside the deadzone is small, not a jump to 1801.
        assert!(process(32768 + 1801, 32768, &q).0 < 10);
    }

    #[test]
    fn hard_cutoff_passthrough() {
        let q = StickParams { rescale: false, ..p() };
        assert_eq!(process(32768 + 5000, 32768, &q).0, 5000);
        assert_eq!(process(32768, 32768 - 5000, &q).1, 5000);
    }

    #[test]
    fn monotonic_over_full_range() {
        let q = p();
        let mut prev = i32::MIN;
        for raw in (0u32..=65535).step_by(7) {
            let v = process(raw as u16, 32768, &q).0 as i32;
            assert!(v >= prev, "x not monotonic at {raw}");
            prev = v;
        }
        let mut prev = i32::MAX;
        for raw in (0u32..=65535).step_by(7) {
            let v = process(32768, raw as u16, &q).1 as i32;
            assert!(v <= prev, "inverted y not monotonic at {raw}");
            prev = v;
        }
    }

    #[test]
    fn y_not_inverted_when_disabled() {
        let q = StickParams { invert_y: false, ..p() };
        assert_eq!(process(32768, 0, &q).1, -32768);
        assert_eq!(process(32768, 65535, &q).1, 32767);
    }

    #[test]
    fn radial_deadzone() {
        let q = StickParams { mode: DeadzoneMode::Radial, ..p() };
        assert_eq!(process(32768 + 1000, 32768 + 1000, &q), (0, 0));
        let (x, y) = process(65535, 32768, &q);
        assert_eq!(x, 32767);
        assert_eq!(y, 0);
        // Diagonal stays within the unit circle.
        let (x, y) = process(65535, 0, &q);
        let m = ((x as f64).powi(2) + (y as f64).powi(2)).sqrt();
        assert!(m <= 32768.0 * 1.0001, "magnitude {m}");
    }

    #[test]
    fn calibrator() {
        let mut c = CenterCalibrator::new();
        for _ in 0..31 {
            assert_eq!(c.feed(33000), None);
        }
        assert_eq!(c.feed(33000), Some(33000));
        let mut c = CenterCalibrator::new();
        for _ in 0..40 {
            c.feed(60000); // far away: never calibrates
        }
        assert_eq!(c.result(), None);
    }

    #[test]
    fn curve_keeps_the_ends_and_the_direction() {
        for curve in [0.1, 0.5, 2.0, 10.0] {
            for mode in [DeadzoneMode::Axial, DeadzoneMode::Radial] {
                let q = StickParams { curve, mode, ..p() };
                for (x, y) in [(0, 32768), (65535, 32768), (32768, 0), (32768, 65535), (32768, 32768)] {
                    assert_eq!(process(x, y, &q), process(x, y, &StickParams { mode, ..p() }), "{curve} {x} {y}");
                }
            }
        }
        let (x, y) = process(44000, 27000, &p());
        let (cx, cy) = process(44000, 27000, &StickParams { curve: 2.0, ..p() });
        assert!(cx > 0 && cx < x && cy > 0 && cy < y);
        assert!((cx as f64 / cy as f64 - x as f64 / y as f64).abs() < 0.01);
        assert!(process(44000, 32768, &StickParams { curve: 0.5, ..p() }).0 > x);
    }
}
