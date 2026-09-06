//! Inline `KeyAnimation` of a `.mllev` object placement: the two keyframe tracks that
//! move a door leaf, and the sampling the original performs over them.
//!
//! Wire format ([ДАН], confirmed byte-exactly on the shipped `.mllev` tails; see the
//! 2026-09-05 addendum in `docs/audit/recon-door-animation.md`):
//!
//! ```text
//! u32 nTrans;   nTrans × { f32 t; f32 x, y, z; }      // TransKey, 16 bytes
//! u32 nAngles;  nAngles × { f32 t; f32 w, x, y, z; }  // AngleKey,  20 bytes
//! ```
//!
//! The reader lives where the record is parsed ([`super::document`]); this module owns the
//! RESULT and the sampling, each function cited to the original:
//!
//! * [`KeyTracks::duration`] ≙ `DynObject::AnimDuration` (`sub_4369A0`): the LATER of the
//!   two tracks' last key times;
//! * [`KeyTracks::sample_translation`] ≙ `sub_440100` (disassembled end to end): binary
//!   search for the first key with `t > time`; before the first key answers the first key,
//!   past the last answers the last, between two keys a plain LINEAR lerp
//!   (`out = prev·(1−s) + next·s`, `s = (time−t0)/(t1−t0)`; the `1.0` comes from
//!   `0x68210C` = 1.0f). No splines anywhere;
//! * [`KeyTracks::sample_rotation`] ≙ `sub_440010` + `sub_4B0B70`: the same edge clamping,
//!   and between keys a quaternion SLERP over (w, x, y, z) — shortest arc (a negative dot
//!   negates the second quaternion), and when `1 − dot ≤ 0.001` ([ДАН `0x682CE4`] =
//!   0.001f) plain weights `(1−s, s)` with NO renormalization; otherwise
//!   `ω = acos(dot)`, weights `sin((1−s)·ω)/sin(ω)` and `sin(s·ω)/sin(ω)`;
//! * [`KeyTracks::sample_matrix`] ≙ `sub_4282E0`: a 4×4 whose rotation block is written
//!   from the sampled quaternion by `sub_4B0EA0` — exactly
//!   `m[0]=1−2(y²+z²), m[1]=2xy−2wz, m[2]=2xz+2wy, m[4]=2xy+2wz, m[5]=1−2(x²+z²),
//!   m[6]=2yz−2wx, m[8]=2xz−2wy, m[9]=2yz+2wx, m[10]=1−2(x²+y²)` — and whose translation
//!   is the sampled position at elements `12..14`. **These bits are the transpose of
//!   `vis_mesh::quat_to_matrix`** (which writes `m[1]=2xy+2wz`): the DynObject path and the
//!   skinned-mesh path do NOT share the convention, and this module reproduces the
//!   DynObject one. The time handed to the samplers is `phase × duration`
//!   ([ДИЗ `0x428090`: `mulss xmm0, xmm1` before `call 0x4282E0`], and the per-frame
//!   caller `sub_427EE0` samples `((u·Δ + phase) · duration)`).
//!
//! Note the matrix is the part's FULL matrix: the original overwrites the placement's
//! record matrix with the sampled one at build time ([ДИЗ `0x43290E`: `call 0x428090`
//! right after the record matrix is copied into `DynObject+2380`]), so the keys are in the
//! same (world) space as the record matrix — there is no second composition anywhere on
//! this path.

use vis::algebra::Matrix3;

/// One translation key: time, then position. 16 bytes on the wire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransKey {
    pub t: f32,
    pub pos: [f32; 3],
}

/// One rotation key: time, then the quaternion as stored (`w` FIRST — the same in-memory
/// order `KeyAnimation`'s own text dump prints last, `sub_440FE0`). 20 bytes on the wire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AngleKey {
    pub t: f32,
    /// `(w, x, y, z)`.
    pub rot: [f32; 4],
}

/// Both tracks of one placement, verbatim.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyTracks {
    pub trans: Vec<TransKey>,
    pub angles: Vec<AngleKey>,
}

impl KeyTracks {
    /// ≙ `sub_4369A0` (`[ДИЗ]`: the time is read from the last ELEMENT of each vector, not
    /// a max over the track — keys are authored in time order): the later of the two
    /// tracks' last key times, `0.0` when empty.
    #[must_use]
    pub fn duration(&self) -> f32 {
        let trans = self.trans.last().map_or(0.0, |key| key.t);
        let angles = self.angles.last().map_or(0.0, |key| key.t);
        trans.max(angles)
    }

    /// ≙ `sub_440100`: linear interpolation over the translation track, clamped to the
    /// first/last key outside it.
    #[must_use]
    pub fn sample_translation(&self, time: f32) -> [f32; 3] {
        let Some(next) = self.trans.iter().find(|key| key.t > time) else {
            // Past the last key (or no keys at all): the original answers the LAST key --
            // reading `[end-12..end]`. An empty track has no last key; the zero answer is
            // this port's own for that case (the original reads unallocated memory there).
            return self
                .trans
                .last()
                .map_or([0.0; 3], |key| key.pos);
        };
        let Some(prev) = self.trans.iter().rev().find(|key| key.t <= time) else {
            // Before the first key: the first key's position (`0x440166` branch).
            return next.pos;
        };
        // `0x440185..0x4401F4`: s = (time - t0) / (t1 - t0), out = prev*(1-s) + next*s.
        let span = next.t - prev.t;
        let s = (time - prev.t) / span;
        [
            prev.pos[0] * (1.0 - s) + next.pos[0] * s,
            prev.pos[1] * (1.0 - s) + next.pos[1] * s,
            prev.pos[2] * (1.0 - s) + next.pos[2] * s,
        ]
    }

    /// ≙ `sub_440010` + `sub_4B0B70`: slerp over the rotation track, clamped to the
    /// first/last key outside it. Answers `(w, x, y, z)` exactly as stored.
    #[must_use]
    pub fn sample_rotation(&self, time: f32) -> [f32; 4] {
        let Some(next) = self.angles.iter().find(|key| key.t > time) else {
            return self.angles.last().map_or([1.0, 0.0, 0.0, 0.0], |key| key.rot);
        };
        let Some(prev) = self.angles.iter().rev().find(|key| key.t <= time) else {
            return next.rot;
        };
        let span = next.t - prev.t;
        let s = (time - prev.t) / span;
        slerp(prev.rot, next.rot, s)
    }

    /// ≙ `sub_4282E0`: the part's matrix at `time` — rotation from
    /// [`Self::sample_rotation`] (via `sub_4B0EA0`'s exact element formulas), translation
    /// from [`Self::sample_translation`].
    #[must_use]
    pub fn sample_matrix(&self, time: f32) -> Matrix3 {
        let [w, x, y, z] = self.sample_rotation(time);
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, xz, yz) = (x * y, x * z, y * z);
        let (wx, wy, wz) = (w * x, w * y, w * z);
        let pos = self.sample_translation(time);
        Matrix3([
            1.0 - 2.0 * (yy + zz),
            2.0 * (xy - wz),
            2.0 * (xz + wy),
            0.0,
            2.0 * (xy + wz),
            1.0 - 2.0 * (xx + zz),
            2.0 * (yz - wx),
            0.0,
            2.0 * (xz - wy),
            2.0 * (yz + wx),
            1.0 - 2.0 * (xx + yy),
            0.0,
            pos[0],
            pos[1],
            pos[2],
            1.0,
        ])
    }

    /// Whether both tracks are empty — such an object carries no clip at all
    /// (a static prop: `Bench_01`'s 44-byte tail).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.trans.is_empty() && self.angles.is_empty()
    }
}

/// ≙ `sub_4B0B70`: slerp of two `(w, x, y, z)` quaternions. Shortest arc (a negative dot
/// negates `next`); `1 − dot ≤ 0.001` ([ДАН `0x682CE4`]) falls back to plain weights
/// without renormalization; otherwise the trigonometric weights.
#[must_use]
fn slerp(prev: [f32; 4], mut next: [f32; 4], s: f32) -> [f32; 4] {
    let dot: f32 = prev.iter().zip(next).map(|(a, b)| a * b).sum();
    if dot < 0.0 {
        for slot in &mut next {
            *slot = -*slot;
        }
    }
    let (weight_prev, weight_next) = if 1.0 - dot.abs().min(1.0) <= 0.001 {
        // `0x4B0C50`: v12 = s, v11 stays 1 - s -- linear weights, no normalization.
        (1.0 - s, s)
    } else {
        let omega = dot.abs().min(1.0).acos();
        let inverse_sin = 1.0 / omega.sin();
        (((1.0 - s) * omega).sin() * inverse_sin, (s * omega).sin() * inverse_sin)
    };
    [
        prev[0] * weight_prev + next[0] * weight_next,
        prev[1] * weight_prev + next[1] * weight_next,
        prev[2] * weight_prev + next[2] * weight_next,
        prev[3] * weight_prev + next[3] * weight_next,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sub_440100`'s middle branch, by hand: two keys, sample halfway.
    #[test]
    fn translation_interpolates_linearly_between_keys() {
        let tracks = KeyTracks {
            trans: vec![
                TransKey {
                    t: 0.0,
                    pos: [1.0, 2.0, 3.0],
                },
                TransKey {
                    t: 2.0,
                    pos: [5.0, 4.0, 3.0],
                },
            ],
            angles: vec![],
        };
        assert_eq!(tracks.sample_translation(0.0), [1.0, 2.0, 3.0]);
        assert_eq!(tracks.sample_translation(1.0), [3.0, 3.0, 3.0]);
        assert_eq!(tracks.sample_translation(2.0), [5.0, 4.0, 3.0]);
        // Outside the range both answers clamp to the edge keys.
        assert_eq!(tracks.sample_translation(-5.0), [1.0, 2.0, 3.0]);
        assert_eq!(tracks.sample_translation(9.0), [5.0, 4.0, 3.0]);
    }

    /// `sub_440100` never extrapolates: the sampled position can only be between the two
    /// neighbouring keys (or at one).
    #[test]
    fn translation_stays_between_the_bracketing_keys() {
        let low = [0.5_f32, 1.0, 1.5];
        let high = [3.0_f32, 2.0, 1.0];
        let tracks = KeyTracks {
            trans: vec![
                TransKey {
                    t: 0.0,
                    pos: [0.0; 3],
                },
                TransKey {
                    t: 1.0,
                    pos: low,
                },
                TransKey {
                    t: 3.0,
                    pos: high,
                },
            ],
            angles: vec![],
        };
        let pos = tracks.sample_translation(2.0);
        for axis in 0..3 {
            assert!(pos[axis] >= low[axis].min(high[axis]) - 1e-5);
            assert!(pos[axis] <= low[axis].max(high[axis]));
        }
    }

    /// `sub_4B0B70`'s near-identical branch: two EQUAL quaternions answer themselves, not
    /// a divided-by-zero sin.
    #[test]
    fn rotation_of_identical_keys_is_the_key_itself() {
        let quat = [0.5_f32, 0.5, 0.5, 0.5];
        let tracks = KeyTracks {
            trans: vec![],
            angles: vec![
                AngleKey { t: 0.0, rot: quat },
                AngleKey { t: 1.0, rot: quat },
            ],
        };
        let [w, x, y, z] = tracks.sample_rotation(0.5);
        assert!((w - 0.5).abs() < 1e-5 && (x - 0.5).abs() < 1e-5);
        assert!((y - 0.5).abs() < 1e-5 && (z - 0.5).abs() < 1e-5);
    }

    /// `sub_4B0B70`'s shortest-arc rule: a negative dot negates the second quaternion, so
    /// slerping `q` towards `-q` answers `q` at every parameter instead of spinning the
    /// long way round to the same orientation.
    #[test]
    fn rotation_takes_the_short_arc_to_the_negated_quaternion() {
        let quat = [0.70710678_f32, 0.0, 0.0, 0.70710678];
        let negated = quat.map(|value| -value);
        let tracks = KeyTracks {
            trans: vec![],
            angles: vec![
                AngleKey { t: 0.0, rot: quat },
                AngleKey {
                    t: 1.0,
                    rot: negated,
                },
            ],
        };
        for &t in &[0.25_f32, 0.5, 0.75] {
            let [w, x, y, z] = tracks.sample_rotation(t);
            assert!(
                w > 0.0 && z > 0.0 && x.abs() < 1e-4 && y.abs() < 1e-4,
                "t={t}: [{w} {x} {y} {z}] must stay on the short arc"
            );
        }
    }

    /// A quarter-turn about Z written through `sub_4B0EA0`'s exact formulas must come out
    /// as that turn at the ends of the track and stay unit somewhere between.
    #[test]
    fn matrix_rotation_block_matches_the_quaternion() {
        // (w, x, y, z) = (cos45, 0, 0, sin45): a +90-degree turn about Z. The DynObject
        // matrix convention is the original's `sub_4B0EA0` one -- the transpose of
        // `vis_mesh::quat_to_matrix` -- so the (1,0) direction maps to (0,-1,0) for the
        // ROW-vector transform the port's pipeline applies.
        let (c, s) = (0.5_f32.sqrt(), 0.5_f32.sqrt());
        let tracks = KeyTracks {
            trans: vec![TransKey {
                t: 0.0,
                pos: [7.0, 8.0, 9.0],
            }],
            angles: vec![
                AngleKey {
                    t: 0.0,
                    rot: [1.0, 0.0, 0.0, 0.0],
                },
                AngleKey {
                    t: 1.0,
                    rot: [c, 0.0, 0.0, s],
                },
            ],
        };
        let start = tracks.sample_matrix(0.0);
        assert_eq!(start.0[12..15], [7.0, 8.0, 9.0], "translation from the track");
        assert_eq!(start.0[3], 0.0, "affine last column, top");
        assert_eq!(start.0[15], 1.0, "affine last column, bottom");
        let mid = tracks.sample_matrix(0.5);
        let [w, _, _, z] = tracks.sample_rotation(0.5);
        // Half-way slerp: 45 degrees about Z. `sub_4B0EA0`'s signs: m[1]=2xy-2wz (negative
        // here), m[4]=2xy+2wz (positive).
        let expected_c = (w * w - z * z).abs();
        let expected_s = (2.0 * w * z).abs();
        assert!((mid.0[0] - expected_c).abs() < 1e-4, "m[0] {}", mid.0[0]);
        assert!((mid.0[1] + expected_s).abs() < 1e-4, "m[1] {}", mid.0[1]);
        assert!((mid.0[4] - expected_s).abs() < 1e-4, "m[4] {}", mid.0[4]);
    }

    /// ≙ `sub_4369A0`: duration is the later of the two last key times.
    #[test]
    fn duration_is_the_later_of_the_two_tracks() {
        let tracks = KeyTracks {
            trans: vec![
                TransKey {
                    t: 0.0,
                    pos: [0.0; 3],
                },
                TransKey {
                    t: 100.0 / 30.0,
                    pos: [1.0; 3],
                },
            ],
            angles: vec![
                AngleKey {
                    t: 0.0,
                    rot: [1.0, 0.0, 0.0, 0.0],
                },
                AngleKey {
                    t: 2.0,
                    rot: [1.0, 0.0, 0.0, 0.0],
                },
            ],
        };
        assert_eq!(tracks.duration(), 100.0 / 30.0);
        assert!(KeyTracks::default().duration() == 0.0);
        assert!(KeyTracks::default().is_empty());
    }
}
