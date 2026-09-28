//! Minimal 3D helpers for the audio engine: the original's volume curve (float
//! control → amplitude, ⭐ verified from muffle.dll), distance attenuation
//! (DirectSound3D inverse rolloff, factor 5.0, frozen at max — ⭐ verified, see
//! `../recon/RECON-VOLUME-UNITS.md`) and azimuth→pan (behavioral — see
//! KNOWN_DIVERGENCES.md №2).

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const UP: Vec3 = Vec3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Vec3 { x, y, z }
    }
    pub fn dot(a: Vec3, b: Vec3) -> f32 {
        a.x * b.x + a.y * b.y + a.z * b.z
    }
    pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
        Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    }
    pub fn length(self) -> f32 {
        Vec3::dot(self, self).sqrt()
    }
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l > 0.0 {
            Vec3::new(self.x / l, self.y / l, self.z / l)
        } else {
            Vec3::ZERO
        }
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub position: Vec3,
    pub front: Vec3,
}

impl Default for Listener {
    fn default() -> Self {
        Listener {
            position: Vec3::ZERO,
            front: Vec3::new(0.0, 0.0, 1.0),
        }
    }
}

/// The original's control-float → amplitude law, exact (⭐ verified 2026-09-28,
/// `recon/RECON-VOLUME-UNITS.md`). muffle.dll multiplies ALL volume controls
/// (master × group × mute × local) as floats, then converts the TOTAL once per
/// DirectSound buffer to centidB [`ДИЗ` sub_10019330 @0x10019330]:
///
/// ```text
/// v <= 0.05  → DSBVOLUME_MIN (-10000) → amplitude 10^-5   (0 lands here)
/// v >= 1.0   → DSBVOLUME_MAX (0 dB)   → amplitude 1.0     (ceiling, no boost)
/// else       → trunc(ln(v) * 1000) centidB → amplitude 10^(dB/2000) = v^1.1513
/// ```
///
/// NOTE it is a NATURAL log ×1000, not the standard 20·log10 slider (a halving
/// is −6.93 dB, not −6.02). Apply to the PRODUCT of the controls, once per voice
/// — curving each factor separately diverges at the boundaries (e.g. base 2.0 ×
/// master 0.6 = 1.2 must clamp to full scale, not 1.0 × curve(0.6)).
#[must_use]
pub fn ds_volume_curve(v: f32) -> f32 {
    if v <= 0.05 {
        1.0e-5 // 10^(-10000/2000): DSBVOLUME_MIN, effectively silence
    } else if v >= 1.0 {
        1.0
    } else {
        10.0f32.powf((1000.0 * v.ln()).trunc() / 2000.0)
    }
}

/// DS3D rolloff factor the original set ONCE on the listener at Kernel init
/// [ДИЗ 0x100154CD: `SetRolloffFactor(5.0f = 0x40A00000, DS3D_IMMEDIATE)`];
/// the distance factor was never set (default 1.0 — world units are meters).
/// ⭐ `recon/RECON-VOLUME-UNITS.md` §2.
pub const DS3D_ROLLOFF_FACTOR: f32 = 5.0;

/// `distance min max` rolloff — DirectSound3D's inverse model, exactly as the
/// original configured it (⭐ verified 2026-09-28, `recon/RECON-VOLUME-UNITS.md`):
///
/// ```text
/// d <= min : 1.0
/// else     : min / (min + 5.0·(d − min))     — with d clamped to max
/// ```
///
/// The buffers were created WITHOUT `DSBCAPS_MUTE3DATMAXDISTANCE` [ДИЗ
/// 0x1000E0C2..0x1000E0F5], so per the DirectSound docs the volume beyond `max`
/// STOPS decreasing (freezes at the max-distance level) instead of reaching
/// zero. Degenerate `max < min` (the shipped `distance 15.0 9.0`) therefore
/// NEVER attenuates: the clamped distance is always ≤ min.
pub fn distance_atten(d: f32, min: f32, max: f32) -> f32 {
    let d_eff = if d > max { max } else { d };
    if d_eff <= min {
        1.0
    } else {
        min / (min + DS3D_ROLLOFF_FACTOR * (d_eff - min))
    }
}

/// Pan in [-1,1] (right positive): projection of the direction-to-source onto
/// the listener's right vector (`cross(UP, front)`).
pub fn pan_of(l: &Listener, pos: Vec3) -> f32 {
    let to = (pos - l.position).normalized();
    if to == Vec3::ZERO {
        return 0.0;
    }
    let right = Vec3::cross(Vec3::UP, l.front).normalized();
    Vec3::dot(to, right).clamp(-1.0, 1.0)
}

/// Linear balance gains (center = unity on both, like DirectSound balance).
pub fn pan_gains(pan: f32) -> (f32, f32) {
    ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Golden points of the original's law, computed by hand from
    /// trunc(1000·ln(v)) → 10^(dB/2000) (see recon/RECON-VOLUME-UNITS.md):
    /// ln(.06)/1000 → -2813; ln(.25) → -1386; ln(.4) → -916; ln(.5) → -693;
    /// ln(.75) → -287.
    #[test]
    fn ds_volume_curve_matches_the_original_conversion() {
        assert_eq!(ds_volume_curve(0.0), 1.0e-5, "0 -> DSBVOLUME_MIN");
        assert_eq!(ds_volume_curve(0.05), 1.0e-5, "0.05 boundary -> MIN");
        assert!((ds_volume_curve(0.06) - 10f64.powf(-2813.0 / 2000.0) as f32).abs() < 1e-6);
        assert!((ds_volume_curve(0.25) - 10f64.powf(-1386.0 / 2000.0) as f32).abs() < 1e-6);
        assert!((ds_volume_curve(0.4) - 10f64.powf(-916.0 / 2000.0) as f32).abs() < 1e-6);
        assert!((ds_volume_curve(0.5) - 10f64.powf(-693.0 / 2000.0) as f32).abs() < 1e-6);
        assert!((ds_volume_curve(0.75) - 10f64.powf(-287.0 / 2000.0) as f32).abs() < 1e-6);
        assert_eq!(ds_volume_curve(1.0), 1.0, "1.0 -> 0 dB");
        assert_eq!(ds_volume_curve(2.0), 1.0, ">=1 clamps: no boost");
    }

    /// The curve is sub-linear in the middle (log law): a mid slider must be
    /// QUIETER than the linear multiplier — the audit's §A8/§H.8 complaint.
    #[test]
    fn ds_volume_curve_is_logarithmic_not_linear() {
        assert!(ds_volume_curve(0.5) < 0.5);
        assert!(ds_volume_curve(0.5) > 0.4);
        // but never drops to true zero above the 0.05 floor
        assert!(ds_volume_curve(0.06) > 0.0);
    }

    #[test]
    fn atten_endpoints_and_midpoint() {
        // inverse model, rolloff factor 5.0 (recon/RECON-VOLUME-UNITS.md)
        assert_eq!(distance_atten(0.0, 20.0, 100.0), 1.0);
        assert_eq!(distance_atten(20.0, 20.0, 100.0), 1.0);
        // beyond max the volume FREEZES at the max-distance level (no
        // MUTE3DATMAXDISTANCE flag in the original): 20/(20+5*80) = 1/21
        let frozen = 20.0f32 / (20.0 + 5.0 * 80.0);
        assert!((distance_atten(100.0, 20.0, 100.0) - frozen).abs() < 1e-6);
        assert!((distance_atten(500.0, 20.0, 100.0) - frozen).abs() < 1e-6);
        // mid: 20/(20+5*40) = 1/11 — much quieter than the old linear 0.5
        let mid = 20.0f32 / (20.0 + 5.0 * 40.0);
        assert!((distance_atten(60.0, 20.0, 100.0) - mid).abs() < 1e-6);
        // the audit §A8 speech case: `distance 20.0 100.0`, listener at ~40
        assert!((distance_atten(40.0, 20.0, 100.0) - 20.0f32 / 120.0).abs() < 1e-6);
    }

    /// The shipped `distance 15.0 9.0` (gamelevel.seng): max < min clamps the
    /// distance to 9 ≤ min ⇒ NEVER attenuates (the old port cut it to zero).
    #[test]
    fn atten_degenerate_range_never_attenuates() {
        assert_eq!(distance_atten(9.0, 15.0, 9.0), 1.0);
        assert_eq!(distance_atten(15.0, 15.0, 9.0), 1.0);
        assert_eq!(distance_atten(15.1, 15.0, 9.0), 1.0);
        assert_eq!(distance_atten(100.0, 15.0, 9.0), 1.0);
    }

    /// Monotone non-increasing and never silent (the floor is the frozen
    /// max-distance level, not zero).
    #[test]
    fn atten_is_monotone_and_never_zero() {
        let mut prev = 2.0;
        for i in 0..=200 {
            let d = i as f32;
            let a = distance_atten(d, 20.0, 100.0);
            assert!(a <= prev + 1e-6, "not monotone at {d}");
            assert!(a > 0.0, "attenuation reached zero at {d}");
            prev = a;
        }
    }

    #[test]
    fn pan_center_right_left() {
        let l = Listener::default(); // at origin facing +Z; right = +X
        assert_eq!(pan_of(&l, Vec3::new(0.0, 0.0, 5.0)), 0.0);
        assert!((pan_of(&l, Vec3::new(5.0, 0.0, 0.0)) - 1.0).abs() < 1e-6);
        assert!((pan_of(&l, Vec3::new(-5.0, 0.0, 0.0)) + 1.0).abs() < 1e-6);
        assert_eq!(pan_of(&l, l.position), 0.0); // source at the listener
    }

    #[test]
    fn pan_gains_balance() {
        assert_eq!(pan_gains(0.0), (1.0, 1.0));
        assert_eq!(pan_gains(1.0), (0.0, 1.0));
        assert_eq!(pan_gains(-1.0), (1.0, 0.0));
        let (l, r) = pan_gains(0.5);
        assert!((l - 0.5).abs() < 1e-6 && r == 1.0);
    }
}
