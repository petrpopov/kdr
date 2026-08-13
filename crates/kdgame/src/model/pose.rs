//! Samples a `.SKEL` animation clip ([`crate::model::skel::Skel`]) into a skeleton pose.
//!
//! A `.SKEL` is a clip, not a skeleton: every track (root + one per bone) already stores its
//! bone's transform in model (absolute) space, and the engine never accumulates a parent
//! transform while sampling one (`sub_455510` walks the bone list flat, calling
//! `KeyAnimation::getTranslation`/`getRotation` per bone with no matrix chaining at all). This
//! module mirrors that: there is deliberately no bone hierarchy or bind pose anywhere below.
//!
//! # Quaternion component order
//!
//! [`crate::model::skel::RotationKey`] keeps the on-disk field order (`x, y, z, w`) by design —
//! see that type's doc. `kdgame.exe`'s `sub_440200` reorders every loaded array from that on-disk
//! order to `(w, x, y, z)` immediately after reading it. Reproducing that is NOT a byte shuffle:
//! [`glam::Quat::from_xyzw`] already takes its arguments as `(x, y, z, w)` regardless of the
//! engine's in-memory layout, so passing the disk fields straight through
//! (`Quat::from_xyzw(key.x, key.y, key.z, key.w)`) lands on exactly the same quaternion the engine
//! ends up holding. The only failure mode worth guarding against is swapping which field is `w`.
//!
//! # Keyframe sampling (`sub_440100`/`sub_440010` + `sub_4B0B70`)
//!
//! Both position and rotation use a manual `upper_bound` over ascending key times, then:
//! - position: LERP between the straddling keys.
//! - rotation: SLERP (`sub_4B0B70`) — shortest-arc sign flip when the dot product is negative,
//!   then either a genuine SLERP or, when the two keys are within `1e-3` of parallel (division by
//!   `sin(omega)` would blow up), a componentwise LERP fallback that is **not** renormalized
//!   afterward. The original never renormalizes there, and "fixing" that would silently produce
//!   different poses than the original for near-identical consecutive keys — which is common,
//!   since many tracks hold long runs of nearly-static keys.
//!
//! Both samplers clamp to the first/last key outside their time range; there is no looping. A
//! track with zero keys of a kind (not observed in the shipped corpus, but not assumed either;
//! see [`crate::model::skel`]'s corpus notes) samples to identity rotation / zero position rather
//! than panicking.
//!
//! Rotation and position keys are counted and sampled **independently** per track — 4.9% of the
//! shipped corpus's tracks have different rotation and position key counts (see
//! [`crate::model::skel`]'s doc), so nothing here assumes they line up index-for-index.
//!
//! # Root motion
//!
//! The unnamed root track is **not** a 25th bone. `sub_455920` (root sampling) reads only its
//! *position* — root rotation is read nowhere in the decompiled image — so [`Pose`] never
//! includes it; callers who want root motion call [`Clip::root_offset`] separately.
//!
//! # Playback speed (`game.anispeed`)
//!
//! Game time is multiplied by a global speed multiplier ([`DEFAULT_ANISPEED`], `1.5` — read as
//! instruction bytes out of `sub_4908A0`'s config-default list, NOT the overwritten `2.0`
//! initializer in `.data`; see that constant's own doc) before it reaches [`Clip::sample`] — the
//! settings slider maps its own `0.0..=1.0` range to that multiplier via `x*4.5+0.5`, i.e.
//! `0.5..=5.0`. **This module does not do that multiplication**: `sample`'s `time_seconds`
//! argument is already-scaled clip time, matching the `sub_440100`/`sub_440010` call site, which
//! never sees raw wall-clock time either. [`Clip::duration`] is the raw maximum key time across
//! every track (root included), i.e. it is in the *same* time domain as `sample`'s argument —
//! converting it to real elapsed seconds (for UI or scheduling) means dividing by whatever
//! `anispeed` is actually in effect, the same division `sub_455510`'s blend-duration cap applies
//! (see below).
//!
//! # Blending (`sub_455510` + `sub_4566E0`)
//!
//! Switching clips does not cross-fade two *playing* clips — it freezes the outgoing clip's pose
//! at the instant of the switch and blends that snapshot into the new clip's freshly sampled pose:
//! `weight = elapsed / blend_duration`, where `weight` is the **new** pose's weight (rotation:
//! SLERP; position: LERP, both via the same [`sub_4B0B70`]-derived primitive keyframe sampling
//! uses — the original does not appear to have a second interpolation routine, and reusing one
//! avoids inventing new numerics for the untested claim that it differs).
//! `blend_duration = min(requested, 0.9 * clip_length)` — [`Clip::blend_duration`] computes this
//! cap ([`BLEND_DURATION_CAP_FRACTION`] is the `0.9`); a typical requested duration is `0.5`s, and
//! character initialization requests `0`s (an instant cut). [`Pose::blend_from`] takes the weight
//! of `self` (the new pose) as its second argument — get the argument order backwards and the
//! character visibly snaps toward the *old* animation instead of easing into the new one.
//!
//! Bones present in the new pose but absent from the frozen previous one (case-insensitive name
//! match — the shipped corpus has stray capitalization) blend at full new-pose weight: there is no
//! previous data to blend *from*, so falling back to the new pose is the only defined answer.
//!
//! # Bone matrix convention — DO NOT "fix" this
//!
//! `sub_4B0EA0` assembles a bone's 3×3 rotation **in column-vector convention**
//! (quaternion `(w, x, y, z)`):
//!
//! ```text
//! row0 = [1-2(y²+z²),  2xy-2wz,     2xz+2wy   ]
//! row1 = [2xy+2wz,     1-2(x²+z²),  2yz-2wx   ]
//! row2 = [2xz-2wy,     2yz+2wx,     1-2(x²+y²)]
//! ```
//!
//! but its consumer, `sub_4567C0`, applies it to a point as a **row vector**:
//! `out[c] = Σ_r point[r] * row_r[c] + translation[c]`. The net, measured effect is that the
//! *transpose* of the naive quaternion-to-matrix rotation gets applied — equivalently, a point is
//! rotated by the bone's quaternion **conjugate**, not the quaternion itself. This was checked
//! numerically against `hacker_base.SKIN` (mean triangle edge length 0.0269, max 0.16 with the
//! row-vector/transpose reading; 0.0315/0.51 — visibly torn apart — with the naive column-vector
//! reading). It is not a bug to correct: the future skinning consumer has to reproduce this exact
//! arithmetic to skin shipped meshes correctly.
//!
//! [`BonePose::matrix`] stores this pre-transposed for `glam`: `glam::Mat4 * Vec4` multiplies as a
//! *column* vector, so placing the engine's row-vector rows directly as `glam` matrix *columns*
//! (the same numeric-transpose idiom [`crate::level::camera::engine_matrix3_to_glam`] uses for an
//! identical row-vector/column-vector mismatch) makes `matrix * point.extend(1.0)` compute exactly
//! `Σ_r point[r] * row_r[c] + translation[c]` with no further work. [`BonePose::transform_point`]
//! is the explicit, literal form of that formula for callers who would rather not reason about
//! `glam`'s multiplication convention at every call site.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};

use super::skel::{PositionKey, RotationKey, Skel, Track};

/// `game.anispeed`'s shipped default: the multiplier on animation playback time, on walking speed
/// ([`crate::logic::movement::walking_speed`]) and on the in-place turn rate
/// ([`crate::logic::movement::step_turn`]) alike — the one number that sets the whole game's tempo.
///
/// **Proved by instruction bytes, not by Hex-Rays.** `sub_4908A0` is the engine's list of
/// compile-time config defaults, and the entry for this key is at `0x4909d4`:
/// `C7 04 24 00 00 C0 3F` (`mov dword [esp], 3FC00000h` = `1.5f`) immediately followed by
/// `push offset "game.anispeed"` (the string at `0x682790`) and the call to
/// `sub_48FFC0(key, default)`. The shipped `system.cfg` (47 bytes: `system.video.gamma` and
/// `system.video.windowed`, nothing else) carries no `game.anispeed`, so a clean install runs at
/// exactly this value. The settings slider (`gameplay.anispeed.track`, `sub_409D70`) clamps its own
/// position to `[0,1]` and maps it to `x*4.5 + 0.5`, i.e. the reachable in-game range is
/// `0.5..=5.0` with `1.5` sitting at slider position `(1.5 - 0.5) * 0.222222 ≈ 0.222` (`sub_47FED0`
/// is that inverse).
///
/// ⚠️ **The `2.0` (`0x40000000`) in `.data` at `0x6F1EAC` is NOT this value — do not "correct" this
/// constant back to it.** That word is a static initializer which `Person`'s ctor (`sub_441F00`)
/// overwrites before anything reads it: `*(float *)&dword_70C378 = cfg_get_float("game.anispeed");
/// dword_6F1EAC = dword_70C378;` — the two globals are two copies of ONE value, not two separate
/// parameters. This port originally read that initializer as the live default and consequently ran
/// every body 33% too fast (3.60 u/s instead of 2.70 u/s for `p_st_walk`), which is the play-test
/// defect `docs/bugs/2026-08-04-walk-speed-too-fast.md` records.
///
/// ⭐ **A3, 2026-08-13: this is now the FALLBACK, not the live value.** The old note here said the
/// key was deliberately left compile-time because wiring it "would have to reach every consumer at
/// once (`level::skin_pass`'s per-instance playback clock included) or the legs would stop matching
/// the travel". That is exactly what was then done: `crate::level::scene::GameScene::anispeed`
/// reads the key once at level load and feeds BOTH halves — the logic
/// (`crate::logic::movement::walking_speed`/`step_turn`, `GameScene::anim_seconds`) and the
/// renderer (`crate::level::skin_pass::SkinPass::set_anispeed`, via
/// `crate::level::gpu::GpuLevel::set_anispeed`). This constant remains as the value a consumer with
/// no config in hand gets: `crate::core::config`'s registry default for the key, and therefore what
/// a stock install (no `game.anispeed` in `system.cfg`) actually runs at, which is why every test
/// pinned to it still measures the shipped behaviour.
pub const DEFAULT_ANISPEED: f32 = 1.5;

/// `sub_4566E0`'s blend-duration cap, as a fraction of the *new* clip's length: see
/// [`Clip::blend_duration`].
pub const BLEND_DURATION_CAP_FRACTION: f32 = 0.9;

/// One bone's sampled transform: translation, rotation, and the bone matrix built from them in
/// the row-vector/transpose convention the module doc's "Bone matrix convention" section pins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BonePose {
    pub position: Vec3,
    pub rotation: Quat,
    matrix: Mat4,
}

impl BonePose {
    fn new(position: Vec3, rotation: Quat) -> Self {
        Self {
            position,
            rotation,
            matrix: bone_matrix(position, rotation),
        }
    }

    /// The bone matrix, already in the convention a skinning consumer must multiply by (see the
    /// module doc). Exposed directly for callers uploading a per-bone matrix palette rather than
    /// transforming points one at a time.
    #[must_use]
    pub const fn matrix(&self) -> Mat4 {
        self.matrix
    }

    /// Applies this bone's transform to a point given in the bone's local space, spelling out
    /// `sub_4567C0`'s literal row-vector formula (`out[c] = Σ_r local[r] * row_r[c] +
    /// position[c]`, with `row_r` from `sub_4B0EA0`'s quaternion assembly — see the module doc's
    /// "Bone matrix convention" section) instead of leaning on `glam`'s column-vector
    /// multiplication convention at the call site.
    ///
    /// For a **unit** `rotation` this happens to equal `rotation.conjugate() * local +
    /// position` — but `rotation` is not always unit: [`slerp`]'s near-parallel fallback
    /// deliberately returns an un-normalized quaternion (see the module doc), and that identity
    /// silently diverges from the formula above once it isn't (up to ~0.19 for a `rotation` of
    /// magnitude 0.97 measured while writing this). Don't substitute the identity for the formula.
    #[must_use]
    pub fn transform_point(&self, local: Vec3) -> Vec3 {
        self.matrix.transform_point3(local)
    }
}

/// Builds a bone matrix already in `glam`'s column-vector convention such that
/// `matrix * point.extend(1.0)` reproduces `sub_4567C0`'s row-vector arithmetic exactly. See the
/// module doc's "Bone matrix convention" section for the row formula this transcribes and why the
/// engine's rows become `glam` *columns* rather than `glam` rows.
fn bone_matrix(position: Vec3, rotation: Quat) -> Mat4 {
    // `Quat`'s SIMD backends store components behind a `Deref`, not as a plain named-field
    // struct, so this reads through it rather than pattern-matching `rotation` directly.
    let (x, y, z, w) = (rotation.x, rotation.y, rotation.z, rotation.w);
    let row0 = Vec3::new(
        1.0 - 2.0 * (y * y + z * z),
        2.0 * x * y - 2.0 * w * z,
        2.0 * x * z + 2.0 * w * y,
    );
    let row1 = Vec3::new(
        2.0 * x * y + 2.0 * w * z,
        1.0 - 2.0 * (x * x + z * z),
        2.0 * y * z - 2.0 * w * x,
    );
    let row2 = Vec3::new(
        2.0 * x * z - 2.0 * w * y,
        2.0 * y * z + 2.0 * w * x,
        1.0 - 2.0 * (x * x + y * y),
    );
    Mat4::from_cols(
        row0.extend(0.0),
        row1.extend(0.0),
        row2.extend(0.0),
        position.extend(1.0),
    )
}

/// A full skeleton pose: one [`BonePose`] per bone, in the owning [`Clip`]'s bone order. Never
/// includes the root track — see the module doc's "Root motion" section.
#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    /// Shared with the [`Clip`] that produced this pose (and with any [`Pose`] blended from it),
    /// so repeated sampling and blending doesn't re-clone every bone name every frame.
    names: Arc<[String]>,
    bones: Vec<BonePose>,
}

impl Pose {
    /// The bone at `index`, in the owning `Clip`'s bone order (same order as
    /// [`Clip::bone_names`]).
    ///
    /// # Panics
    ///
    /// Panics if `index >= ` the bone count, exactly like indexing a slice out of bounds.
    #[must_use]
    pub fn bone(&self, index: usize) -> &BonePose {
        &self.bones[index]
    }

    /// Finds a bone by name, case-insensitively — the shipped corpus has stray capitalization in
    /// otherwise-matching bone names across companion files.
    ///
    /// A clip's bone list is not guaranteed to have unique names: 21 of the 2461 shipped `.SKEL`
    /// files repeat a name (case-insensitively) across two bones, e.g. two `Bip01 Tail1` entries
    /// in `datavz/Animations/Anims/Vehicles/bb_*.SKEL`. This returns the index of the **first**
    /// matching bone in the clip's file order; a duplicate past the first is only reachable
    /// through its numeric [`Pose::bone`] index, never by name.
    #[must_use]
    pub fn index_of(&self, bone_name: &str) -> Option<usize> {
        self.names
            .iter()
            .position(|name| name.eq_ignore_ascii_case(bone_name))
    }

    /// Blends this pose (the "new" one) with a frozen `previous` snapshot, per the module doc's
    /// "Blending" section: `weight_of_self` is this pose's weight (rotation SLERP, position LERP).
    /// Bones this pose has that `previous` doesn't (by case-insensitive name) blend at full weight
    /// toward `self`, since there is no previous data to blend from.
    #[must_use]
    pub fn blend_from(&self, previous: &Pose, weight_of_self: f32) -> Pose {
        let bones = self
            .names
            .iter()
            .zip(&self.bones)
            .map(|(name, new_bone)| match previous.index_of(name) {
                Some(previous_index) => {
                    blend_bone_pose(previous.bone(previous_index), new_bone, weight_of_self)
                }
                None => *new_bone,
            })
            .collect();
        Pose {
            names: Arc::clone(&self.names),
            bones,
        }
    }
}

fn blend_bone_pose(previous: &BonePose, new: &BonePose, weight_of_new: f32) -> BonePose {
    let weight_of_previous = 1.0 - weight_of_new;
    let position = previous.position * weight_of_previous + new.position * weight_of_new;
    let rotation = slerp(previous.rotation, new.rotation, weight_of_new);
    BonePose::new(position, rotation)
}

/// One parsed `.SKEL` file, wrapped for sampling. See the module doc for what an animation clip
/// is (and, notably, is not: no hierarchy, no bind pose).
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    skel: Skel,
    /// Maximum last-key time across every track (root included) — see the module doc's "Playback
    /// speed" section for the time domain this is measured in.
    duration: f32,
    /// One name per entry in `skel.bones`, in the same order — shared into every [`Pose`] this
    /// clip samples so blending doesn't need to reach back into the `Clip`.
    names: Arc<[String]>,
}

impl Clip {
    /// Wraps an already-parsed `.SKEL`, precomputing its duration and bone name list once.
    #[must_use]
    pub fn from_skel(skel: Skel) -> Self {
        let mut duration = track_max_time(&skel.root);
        for bone in &skel.bones {
            duration = duration.max(track_max_time(&bone.track));
        }
        let names = skel.bones.iter().map(|bone| bone.name.clone()).collect();
        Self {
            skel,
            duration,
            names,
        }
    }

    /// Maximum last-key time across every track (root included). Same time domain as
    /// [`Self::sample`]'s argument — see the module doc's "Playback speed" section for converting
    /// this to real elapsed seconds.
    #[must_use]
    pub const fn duration(&self) -> f32 {
        self.duration
    }

    /// Bone names in the clip's file order — the same order [`Pose::bone`] indexes by.
    pub fn bone_names(&self) -> impl Iterator<Item = &str> {
        self.skel.bones.iter().map(|bone| bone.name.as_str())
    }

    /// Samples every named bone's track at `time_seconds` (already `anispeed`-scaled — see the
    /// module doc). Does **not** include the root track; call [`Self::root_offset`] for that.
    #[must_use]
    pub fn sample(&self, time_seconds: f32) -> Pose {
        let bones = self
            .skel
            .bones
            .iter()
            .map(|bone| {
                let position = sample_position(&bone.track.position, time_seconds);
                let rotation = sample_rotation(&bone.track.rotation, time_seconds);
                BonePose::new(position, rotation)
            })
            .collect();
        Pose {
            names: Arc::clone(&self.names),
            bones,
        }
    }

    /// Caps a requested blend duration at `0.9 * self.duration()` (`sub_4566E0`, see the module
    /// doc's "Blending" section) — a caller asking to blend for longer than that is instead given
    /// as much of the new clip's length as it can spare. Returns `requested` unchanged whenever it
    /// is already at or under the cap, including the common `0.0` "instant cut" request.
    #[must_use]
    pub fn blend_duration(&self, requested: f32) -> f32 {
        requested.min(BLEND_DURATION_CAP_FRACTION * self.duration())
    }

    /// Samples only the root track's *position* at `time_seconds` — root motion, per the module
    /// doc's "Root motion" section. The root track's rotation is never read anywhere in the
    /// decompiled image, so there is deliberately no `root_rotation`.
    #[must_use]
    pub fn root_offset(&self, time_seconds: f32) -> Vec3 {
        sample_position(&self.skel.root.position, time_seconds)
    }
}

fn track_max_time(track: &Track) -> f32 {
    let rotation_max = track.rotation.last().map_or(0.0, |key| key.time);
    let position_max = track.position.last().map_or(0.0, |key| key.time);
    rotation_max.max(position_max)
}

fn vec3_from_disk(key: &PositionKey) -> Vec3 {
    Vec3::new(key.x, key.y, key.z)
}

fn quat_from_disk(key: &RotationKey) -> Quat {
    // See the module doc's "Quaternion component order" section: this is NOT a byte reorder, it
    // is passing the on-disk fields straight through `from_xyzw`'s own `(x, y, z, w)` parameter
    // order.
    Quat::from_xyzw(key.x, key.y, key.z, key.w)
}

/// Locates the two keys straddling an interior `time` and the fraction between them, for a
/// `keys` slice already known (by both callers, before they get here) to have at least two
/// entries with `first.time < time < last.time`.
///
/// The returned `span` (`keys[next].time - keys[prev].time`) is provably `> 0.0`, so callers don't
/// need a zero-span fallback: `next` is `partition_point`'s first index whose key time is `>
/// time` (by definition of the predicate `key.time <= time`), so `keys[next].time > time`; `prev =
/// next - 1` is the last index whose key time is `<= time`, so `keys[prev].time <= time`. If
/// `keys[prev].time` equalled `keys[next].time`, transitivity would force `keys[next].time <=
/// time`, contradicting `keys[next].time > time` — so `keys[next].time` is strictly greater than
/// `keys[prev].time`, regardless of whether some *other* pair of keys elsewhere in the track
/// shares a timestamp.
fn straddle<T>(keys: &[T], time: f32, time_of: impl Fn(&T) -> f32) -> (usize, usize, f32) {
    let next = keys.partition_point(|key| time_of(key) <= time);
    let prev = next - 1;
    let fraction = (time - time_of(&keys[prev])) / (time_of(&keys[next]) - time_of(&keys[prev]));
    (prev, next, fraction)
}

/// `sub_440100`/`KeyAnimation::getTranslation`: manual `upper_bound` + LERP, clamped at both ends,
/// no looping. An empty track (not observed in the shipped corpus, but not assumed) samples to
/// zero rather than panicking; a `NaN` `time` (also not observed, but reachable if a caller's own
/// `anispeed` math ever divides by zero upstream) clamps to the first key rather than underflowing
/// [`straddle`]'s index arithmetic — `NaN <= x` and `NaN >= x` are both `false`, so neither
/// end-of-track clamp below would otherwise catch it. `+-inf` don't need this: `+inf >= last.time`
/// and `-inf <= first.time` are both `true`, so the existing clamps already handle them correctly
/// (to the last and first key respectively).
fn sample_position(keys: &[PositionKey], time: f32) -> Vec3 {
    let Some(first) = keys.first() else {
        return Vec3::ZERO;
    };
    if keys.len() == 1 || time.is_nan() || time <= first.time {
        return vec3_from_disk(first);
    }
    let last = keys.last().expect("checked non-empty above");
    if time >= last.time {
        return vec3_from_disk(last);
    }

    let (prev, next, f) = straddle(keys, time, |key| key.time);
    vec3_from_disk(&keys[prev]) * (1.0 - f) + vec3_from_disk(&keys[next]) * f
}

/// `sub_440010`/`KeyAnimation::getRotation`: manual `upper_bound` + SLERP via [`slerp`], clamped
/// at both ends, no looping. An empty track samples to [`Quat::IDENTITY`] rather than panicking; a
/// `NaN` `time` clamps to the first key — see [`sample_position`]'s doc for why that clamp is
/// needed at all.
fn sample_rotation(keys: &[RotationKey], time: f32) -> Quat {
    let Some(first) = keys.first() else {
        return Quat::IDENTITY;
    };
    if keys.len() == 1 || time.is_nan() || time <= first.time {
        return quat_from_disk(first);
    }
    let last = keys.last().expect("checked non-empty above");
    if time >= last.time {
        return quat_from_disk(last);
    }

    let (prev, next, f) = straddle(keys, time, |key| key.time);
    slerp(quat_from_disk(&keys[prev]), quat_from_disk(&keys[next]), f)
}

/// `sub_4B0B70`: the SLERP primitive shared by keyframe rotation sampling and clip blending (see
/// the module doc's "Keyframe sampling" and "Blending" sections). `weight` is `q1`'s weight.
///
/// Three cases, in order:
/// 1. If the quaternions are more than a right angle apart (`dot < 0`), negate `q1` first so the
///    interpolation takes the shorter arc — `q` and `-q` represent the same rotation, and without
///    this a track that happens to flip sign between consecutive keys would visibly spin the long
///    way around instead of holding still.
/// 2. If they are within `1e-3` of parallel, `sin(omega)` in the true SLERP formula below is too
///    close to zero to divide by safely, so this falls back to a plain componentwise LERP —
///    **deliberately left un-normalized**, matching the original exactly (see the module doc).
/// 3. Otherwise, the textbook SLERP: weights `sin(omega*(1-t))/sin(omega)` and
///    `sin(omega*t)/sin(omega)`.
fn slerp(q0: Quat, q1: Quat, weight: f32) -> Quat {
    let mut q1 = q1;
    let mut dot = q0.dot(q1);
    if dot < 0.0 {
        q1 = -q1;
        dot = -dot;
    }
    if 1.0 - dot <= 0.001 {
        return q0 * (1.0 - weight) + q1 * weight;
    }
    let omega = dot.acos();
    let sin_omega = omega.sin();
    let w0 = (omega * (1.0 - weight)).sin() / sin_omega;
    let w1 = (omega * weight).sin() / sin_omega;
    q0 * w0 + q1 * w1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::skel::Bone;

    fn key_pos(time: f32, x: f32, y: f32, z: f32) -> PositionKey {
        PositionKey { time, x, y, z }
    }

    fn key_rot(time: f32, q: Quat) -> RotationKey {
        RotationKey {
            time,
            x: q.x,
            y: q.y,
            z: q.z,
            w: q.w,
        }
    }

    fn one_bone_skel(name: &str, track: Track) -> Skel {
        Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![Bone {
                name: name.to_owned(),
                track,
            }],
        }
    }

    // --- Quaternion component order --------------------------------------------------------

    #[test]
    fn rotation_key_fields_are_read_as_x_y_z_w_not_reordered() {
        // A 90 degree rotation about Z: (x=0, y=0, z=sin45, w=cos45). Misreading the disk fields
        // as if `w` were first (i.e. treating the stored order as `w, x, y, z`) would instead
        // build a 90 degree rotation about X, which moves a completely different test point.
        let half = std::f32::consts::FRAC_PI_4;
        let z_rotation = Quat::from_xyzw(0.0, 0.0, half.sin(), half.cos());
        let track = Track {
            rotation: vec![key_rot(0.0, z_rotation)],
            position: vec![],
        };
        let skel = one_bone_skel("bone", track);
        let clip = Clip::from_skel(skel);

        let pose = clip.sample(0.0);
        let rotated = pose.bone(0).rotation * Vec3::X;
        // A +90deg rotation about Z sends +X to +Y; the mis-parsed X-axis rotation would leave
        // +X unchanged instead.
        assert!(
            rotated.distance(Vec3::Y) < 1.0e-5,
            "expected +X rotated to +Y, got {rotated:?}"
        );
    }

    // --- Bone matrix convention --------------------------------------------------------------

    /// Independent transcription of `sub_4B0EA0`'s row formula (see the module doc's "Bone matrix
    /// convention" section), typed fresh here rather than calling the production `bone_matrix` —
    /// this is the oracle [`bone_matrix_applies_the_row_vector_formula_from_the_disassembly`]
    /// checks against, not the quaternion-conjugate identity (which only agrees with this for a
    /// *unit* quaternion; see [`BonePose::transform_point`]'s doc for why that identity isn't
    /// trustworthy as an oracle in general).
    fn disassembly_rows(q: Quat) -> (Vec3, Vec3, Vec3) {
        let (x, y, z, w) = (q.x, q.y, q.z, q.w);
        (
            Vec3::new(
                1.0 - 2.0 * (y * y + z * z),
                2.0 * x * y - 2.0 * w * z,
                2.0 * x * z + 2.0 * w * y,
            ),
            Vec3::new(
                2.0 * x * y + 2.0 * w * z,
                1.0 - 2.0 * (x * x + z * z),
                2.0 * y * z - 2.0 * w * x,
            ),
            Vec3::new(
                2.0 * x * z - 2.0 * w * y,
                2.0 * y * z + 2.0 * w * x,
                1.0 - 2.0 * (x * x + y * y),
            ),
        )
    }

    #[test]
    fn bone_matrix_applies_the_row_vector_formula_from_the_disassembly() {
        // A generic-axis rotation (not axis-aligned) and a point with three distinct nonzero
        // components: every one of `row0`/`row1`/`row2` contributes a distinguishable amount to
        // the result, so a row swap or a single flipped sign in any row changes the answer. (A
        // Z-axis rotation applied to `(1, 0, 0)`, tried first, only ever exercises `row0`.)
        let rotation = Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 1.1);
        let position = Vec3::new(1.0, 2.0, 3.0);
        let bone = BonePose::new(position, rotation);
        let local = Vec3::new(2.0, -3.0, 5.0);

        let (row0, row1, row2) = disassembly_rows(rotation);
        let expected = local.x * row0 + local.y * row1 + local.z * row2 + position;

        let got = bone.transform_point(local);
        assert!(
            got.distance(expected) < 1.0e-4,
            "expected the disassembled row-vector formula's result {expected:?}, got {got:?}"
        );

        // Sanity check that this fixture would actually catch the naive (non-transposed)
        // reading, so a passing assertion above means something.
        let wrong_naive = position + rotation * local;
        assert!(expected.distance(wrong_naive) > 0.5);
    }

    // --- Position sampling: clamp + LERP ------------------------------------------------------

    #[test]
    fn position_before_the_first_key_clamps_to_it() {
        let track = Track {
            rotation: vec![],
            position: vec![key_pos(1.0, 10.0, 0.0, 0.0), key_pos(2.0, 20.0, 0.0, 0.0)],
        };
        assert_eq!(
            sample_position(&track.position, -5.0),
            Vec3::new(10.0, 0.0, 0.0)
        );
    }

    #[test]
    fn position_after_the_last_key_clamps_to_it() {
        let track = Track {
            rotation: vec![],
            position: vec![key_pos(1.0, 10.0, 0.0, 0.0), key_pos(2.0, 20.0, 0.0, 0.0)],
        };
        assert_eq!(
            sample_position(&track.position, 50.0),
            Vec3::new(20.0, 0.0, 0.0)
        );
    }

    #[test]
    fn position_between_two_keys_lerps() {
        let keys = vec![key_pos(0.0, 0.0, 0.0, 0.0), key_pos(2.0, 10.0, 20.0, 30.0)];
        let got = sample_position(&keys, 0.5);
        assert_eq!(got, Vec3::new(2.5, 5.0, 7.5));
    }

    #[test]
    fn an_empty_position_track_samples_to_zero_without_panicking() {
        assert_eq!(sample_position(&[], 0.0), Vec3::ZERO);
    }

    #[test]
    fn a_nan_position_time_clamps_to_the_first_key_without_panicking() {
        // `NaN` fails *both* `time <= first.time` and `time >= last.time` (every `NaN`
        // comparison is `false`), so without an explicit guard it falls through to `straddle`
        // and underflows `next - 1` there, since `partition_point` returns `0` when nothing
        // satisfies its predicate. `+-inf` don't need the same guard: `+inf >= last.time` and
        // `-inf <= first.time` are both `true`, so the existing end clamps already catch them.
        let keys = vec![key_pos(1.0, 10.0, 0.0, 0.0), key_pos(2.0, 20.0, 0.0, 0.0)];
        assert_eq!(sample_position(&keys, f32::NAN), Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(
            sample_position(&keys, f32::NEG_INFINITY),
            Vec3::new(10.0, 0.0, 0.0)
        );
        assert_eq!(
            sample_position(&keys, f32::INFINITY),
            Vec3::new(20.0, 0.0, 0.0)
        );
    }

    // --- Rotation sampling: shortest-arc flip + SLERP + un-normalized fallback ----------------

    #[test]
    fn rotation_slerp_takes_the_shortest_arc_between_a_key_and_its_negation() {
        // `q` and `-q` represent the exact same rotation. Halfway between them should land back
        // on that same rotation (finite, not NaN) -- without the `dot < 0` flip this hits
        // `acos(-1)` and divides by `sin(pi) == 0`.
        let q = Quat::IDENTITY;
        let keys = vec![key_rot(0.0, q), key_rot(1.0, -q)];
        let got = sample_rotation(&keys, 0.5);
        assert!(got.is_finite(), "expected a finite quaternion, got {got:?}");
        let rotated = got * Vec3::X;
        assert!(
            rotated.distance(Vec3::X) < 1.0e-4,
            "expected the identity rotation, got {got:?} (rotates +X to {rotated:?})"
        );
    }

    #[test]
    fn rotation_near_parallel_keys_fall_back_to_un_normalized_lerp() {
        // Two on-purpose-not-unit-length "keys" close enough (dot > 1 - 1e-3) to hit the fallback
        // branch. The original never renormalizes there, so the componentwise-lerped result must
        // keep exactly that magnitude, not snap back to unit length.
        let q0 = Quat::from_xyzw(0.0, 0.0, 0.0, 1.0);
        let q1 = Quat::from_xyzw(0.0, 0.0, 0.0, 1.1);
        let got = slerp(q0, q1, 0.5);
        assert!(
            (got.length() - 1.05).abs() < 1.0e-5,
            "expected an un-normalized lerp of length 1.05, got length {}",
            got.length()
        );
    }

    #[test]
    fn slerp_threshold_switches_between_unnormalized_fallback_and_true_slerp() {
        // Unit quaternions' straight-line (fallback) LERP is a chord strictly inside the unit
        // sphere for any two *different* rotations, while the true trigonometric SLERP stays on
        // it analytically -- so the resulting length, not the weight formula, is what tells the
        // two branches apart at a `dot` this close to `1.0`.
        let identity = Quat::IDENTITY;

        // dot = cos(angle / 2); solving for `angle` places `dot` just inside the `1e-3` cutoff
        // (`1.0 - dot == 5e-4`).
        let inside = Quat::from_axis_angle(Vec3::Z, 2.0 * 0.9995_f32.acos());
        assert!(
            (identity.dot(inside) - 0.9995).abs() < 1.0e-4,
            "fixture drifted: dot = {}",
            identity.dot(inside)
        );
        let inside_result = slerp(identity, inside, 0.5);
        assert!(
            (inside_result.length() - 1.0).abs() > 5.0e-5,
            "expected the un-normalized fallback (measurably non-unit length), got length {}",
            inside_result.length()
        );

        // dot = 0.998, just outside the cutoff (`1.0 - dot == 2e-3`).
        let outside = Quat::from_axis_angle(Vec3::Z, 2.0 * 0.998_f32.acos());
        assert!(
            (identity.dot(outside) - 0.998).abs() < 1.0e-4,
            "fixture drifted: dot = {}",
            identity.dot(outside)
        );
        let outside_result = slerp(identity, outside, 0.5);
        assert!(
            (outside_result.length() - 1.0).abs() < 1.0e-5,
            "expected the true SLERP (unit length), got length {}",
            outside_result.length()
        );
    }

    #[test]
    fn rotation_between_two_keys_slerps() {
        let q0 = Quat::IDENTITY;
        let q1 = Quat::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_2);
        let keys = vec![key_rot(0.0, q0), key_rot(1.0, q1)];
        let got = sample_rotation(&keys, 0.5);
        let expected = Quat::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_4);
        assert!(
            got.angle_between(expected) < 1.0e-4,
            "expected the halfway rotation, got {got:?}"
        );
    }

    #[test]
    fn an_empty_rotation_track_samples_to_identity_without_panicking() {
        assert_eq!(sample_rotation(&[], 0.0), Quat::IDENTITY);
    }

    #[test]
    fn a_nan_rotation_time_clamps_to_the_first_key_without_panicking() {
        let q0 = Quat::from_axis_angle(Vec3::Z, 0.4);
        let q1 = Quat::from_axis_angle(Vec3::Z, 1.2);
        let keys = vec![key_rot(1.0, q0), key_rot(2.0, q1)];
        assert_eq!(sample_rotation(&keys, f32::NAN), q0);
    }

    // --- Independent rotation/position key counts --------------------------------------------

    #[test]
    fn rotation_and_position_sample_independently_when_key_counts_differ() {
        let track = Track {
            rotation: vec![key_rot(0.0, Quat::IDENTITY)],
            position: vec![key_pos(0.0, 0.0, 0.0, 0.0), key_pos(4.0, 8.0, 0.0, 0.0)],
        };
        let skel = one_bone_skel("bone", track);
        let clip = Clip::from_skel(skel);
        let pose = clip.sample(2.0);
        assert_eq!(pose.bone(0).position, Vec3::new(4.0, 0.0, 0.0));
        assert_eq!(pose.bone(0).rotation, Quat::IDENTITY);
    }

    // --- Duration ------------------------------------------------------------------------------

    #[test]
    fn duration_is_the_maximum_last_key_time_across_every_track() {
        // The root track deliberately carries the overall maximum here (20.0, well past the
        // bone's 9.0): if `Clip::from_skel` ever stopped folding the root track into the
        // maximum, this would still (wrongly) pass with a bones-only fixture, so the fixture is
        // shaped to make root inclusion load-bearing.
        let skel = Skel {
            version: 0x8001,
            root: Track {
                rotation: vec![],
                position: vec![key_pos(20.0, 0.0, 0.0, 0.0)],
            },
            bones: vec![Bone {
                name: "bone".to_owned(),
                track: Track {
                    rotation: vec![key_rot(9.0, Quat::IDENTITY)],
                    position: vec![key_pos(1.0, 0.0, 0.0, 0.0)],
                },
            }],
        };
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.duration(), 20.0);
    }

    // --- Blend duration cap ----------------------------------------------------------------

    #[test]
    fn blend_duration_returns_the_request_unchanged_when_already_under_the_cap() {
        let skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(10.0, Quat::IDENTITY)],
                position: vec![],
            },
        );
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.duration(), 10.0);
        // 0.5s is well under 0.9 * 10.0 == 9.0.
        assert_eq!(clip.blend_duration(0.5), 0.5);
        // The character-initialization "instant cut" case.
        assert_eq!(clip.blend_duration(0.0), 0.0);
    }

    #[test]
    fn blend_duration_caps_at_ninety_percent_of_the_clip_length() {
        let skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(10.0, Quat::IDENTITY)],
                position: vec![],
            },
        );
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.blend_duration(20.0), 9.0);
    }

    // --- Root motion is position-only ---------------------------------------------------------

    #[test]
    fn root_offset_samples_only_the_root_tracks_position() {
        let skel = Skel {
            version: 0x8001,
            root: Track {
                rotation: vec![key_rot(0.0, Quat::from_axis_angle(Vec3::Z, 1.0))],
                position: vec![key_pos(0.0, 1.0, 2.0, 3.0)],
            },
            bones: vec![],
        };
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.root_offset(0.0), Vec3::new(1.0, 2.0, 3.0));
        // The root track carries no bones of its own.
        assert_eq!(clip.bone_names().count(), 0);
    }

    #[test]
    fn the_root_track_never_becomes_an_extra_bone_in_the_sampled_pose() {
        // A root track with values that would be obviously wrong if it ever leaked into the
        // bone list, alongside one real named bone -- so a "root becomes bone N+1" mutation
        // changes both the bone count *and* what ends up at index 0.
        let skel = Skel {
            version: 0x8001,
            root: Track {
                rotation: vec![key_rot(0.0, Quat::from_axis_angle(Vec3::Z, 1.0))],
                position: vec![key_pos(0.0, 100.0, 200.0, 300.0)],
            },
            bones: vec![Bone {
                name: "only_named_bone".to_owned(),
                track: Track {
                    rotation: vec![key_rot(0.0, Quat::IDENTITY)],
                    position: vec![key_pos(0.0, 1.0, 2.0, 3.0)],
                },
            }],
        };
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.bone_names().count(), 1);
        let pose = clip.sample(0.0);
        assert_eq!(pose.bone(0).position, Vec3::new(1.0, 2.0, 3.0));
    }

    // --- Bone name lookup ------------------------------------------------------------------

    #[test]
    fn bone_names_are_looked_up_case_insensitively() {
        let skel = one_bone_skel("Bip01 Head", Track::default());
        let clip = Clip::from_skel(skel);
        let pose = clip.sample(0.0);
        assert_eq!(pose.index_of("bip01 head"), Some(0));
        assert_eq!(pose.index_of("BIP01 HEAD"), Some(0));
        assert_eq!(pose.index_of("nonexistent"), None);
    }

    #[test]
    fn index_of_a_duplicate_name_returns_the_first_matching_bone() {
        // 21 of the 2461 shipped `.SKEL` files repeat a bone name (case-insensitively) --
        // see `Pose::index_of`'s doc. `Skel` itself doesn't forbid it, so this builds one
        // directly rather than needing a real duplicate-name file on disk.
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![
                Bone {
                    name: "Bip01 Tail1".to_owned(),
                    track: Track::default(),
                },
                Bone {
                    name: "bip01 tail1".to_owned(),
                    track: Track::default(),
                },
            ],
        };
        let clip = Clip::from_skel(skel);
        let pose = clip.sample(0.0);
        assert_eq!(pose.index_of("BIP01 TAIL1"), Some(0));
    }

    // --- Blending ------------------------------------------------------------------------------

    #[test]
    fn blend_from_weights_self_as_the_new_pose() {
        let previous_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, Quat::IDENTITY)],
                position: vec![key_pos(0.0, 0.0, 0.0, 0.0)],
            },
        );
        let new_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, Quat::IDENTITY)],
                position: vec![key_pos(0.0, 10.0, 0.0, 0.0)],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_clip = Clip::from_skel(new_skel);
        let new_pose = new_clip.sample(0.0);

        let blended = new_pose.blend_from(&previous_pose, 0.25);
        assert!(
            (blended.bone(0).position.x - 2.5).abs() < 1.0e-5,
            "expected 25% toward the new pose, got {:?}",
            blended.bone(0).position
        );
    }

    #[test]
    fn blend_from_at_weight_one_is_exactly_the_new_pose() {
        let previous_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![],
                position: vec![key_pos(0.0, 99.0, 0.0, 0.0)],
            },
        );
        let new_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![],
                position: vec![key_pos(0.0, 10.0, 0.0, 0.0)],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_pose = Clip::from_skel(new_skel).sample(0.0);

        let blended = new_pose.blend_from(&previous_pose, 1.0);
        assert_eq!(blended.bone(0).position, new_pose.bone(0).position);
    }

    #[test]
    fn blend_from_uses_the_new_pose_fully_for_a_bone_the_previous_pose_lacks() {
        let previous_skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![],
        };
        let new_skel = one_bone_skel(
            "only_in_new",
            Track {
                rotation: vec![],
                position: vec![key_pos(0.0, 5.0, 0.0, 0.0)],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_pose = Clip::from_skel(new_skel).sample(0.0);

        let blended = new_pose.blend_from(&previous_pose, 0.0);
        assert_eq!(blended.bone(0).position, new_pose.bone(0).position);
    }

    #[test]
    fn blend_from_slerps_between_two_distinct_nontrivial_rotations() {
        // Two rotations about *different* axes, and a weight away from both `0.0`/`1.0`/`0.5`:
        // `Quat::IDENTITY` or an empty rotation track (used by every other blend test above)
        // would survive a swapped slerp argument order, a `weight`/`1.0 - weight` mixup, or
        // "just return the new rotation outright" -- this fixture doesn't.
        let q_previous = Quat::from_axis_angle(Vec3::Z, 0.2);
        let q_new = Quat::from_axis_angle(Vec3::Y, 1.3);
        let previous_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, q_previous)],
                position: vec![],
            },
        );
        let new_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, q_new)],
                position: vec![],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_pose = Clip::from_skel(new_skel).sample(0.0);

        let weight_of_new = 0.3;
        let blended = new_pose.blend_from(&previous_pose, weight_of_new);

        let expected = slerp(q_previous, q_new, weight_of_new);
        // The fixture must actually be asymmetric, or a swapped argument order would agree with
        // it by accident.
        let swapped_arguments = slerp(q_new, q_previous, weight_of_new);
        assert!(
            expected.angle_between(swapped_arguments) > 0.05,
            "fixture isn't discriminating: swapped-argument slerp agrees with the expected one"
        );

        assert!(
            blended.bone(0).rotation.angle_between(expected) < 1.0e-4,
            "expected slerp(previous, new, weight_of_new) == {expected:?}, got {:?}",
            blended.bone(0).rotation
        );
    }
}
