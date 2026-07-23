//! Minimal 3D helpers for the audio engine: distance attenuation (the "muffle"
//! effect = `distance min max` rolloff) and azimuth->pan. Curves are BEHAVIORAL
//! (we do not byte-match DS3D's inverse rolloff) — see KNOWN_DIVERGENCES.md.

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

/// `distance min max` rolloff: 1.0 at d<=min, 0.0 at d>=max, linear between.
/// Degenerate ranges (max<=min, e.g. the shipped `distance 15.0 9.0`) become a
/// step at `min`.
pub fn distance_atten(d: f32, min: f32, max: f32) -> f32 {
    if d <= min {
        1.0
    } else if max <= min || d >= max {
        0.0
    } else {
        1.0 - (d - min) / (max - min)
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

    #[test]
    fn atten_endpoints_and_midpoint() {
        assert_eq!(distance_atten(0.0, 20.0, 100.0), 1.0);
        assert_eq!(distance_atten(20.0, 20.0, 100.0), 1.0);
        assert_eq!(distance_atten(100.0, 20.0, 100.0), 0.0);
        assert_eq!(distance_atten(500.0, 20.0, 100.0), 0.0);
        assert!((distance_atten(60.0, 20.0, 100.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn atten_degenerate_range_is_a_step() {
        // shipped corpus: `distance 15.0 9.0`
        assert_eq!(distance_atten(9.0, 15.0, 9.0), 1.0);
        assert_eq!(distance_atten(15.0, 15.0, 9.0), 1.0);
        assert_eq!(distance_atten(15.1, 15.0, 9.0), 0.0);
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
