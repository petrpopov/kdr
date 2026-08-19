//! M5.5b: a body's physical walk along an already-found hex path (`PassField::path_to`'s own
//! output) -- the mover the ctor at `sub_44E1C0` sets up, ticked by `sub_4501A0`, whose spline is
//! built by `sub_4504F0`. Pure logic: nothing here touches a GPU resource, an [`Assets`] handle, or
//! wgpu -- `crate::level::scene::GameScene` is the only intended caller, and it is expected to feed
//! this module a [`crate::model::pose::Clip`] it already resolved and a hex-index path
//! [`crate::logic::path::PassField::path_to`] already found; nothing here loads either from disk.
//!
//! [`Assets`]: crate::shell::Assets
//!
//! # Root-motion speed (`sub_44E1C0`)
//!
//! **There is no walking-speed constant in any shipped data table.** The original derives it from
//! the walk clip itself: how far the ROOT bone (`crate::model::pose::Clip::root_offset`, position
//! only -- root rotation is read nowhere in the decompiled image, `model::pose`'s own doc) moves
//! between the clip's first and last sample, divided by how long that takes in REAL elapsed
//! seconds:
//!
//! ```text
//! speed = |root(clip.endTime) - root(clip.startTime)| / (endTime - startTime)
//! endTime = startTime + clipLength / anispeed
//! ```
//!
//! [`walking_speed`] computes exactly this using [`Clip::root_offset`]/[`Clip::duration`] directly
//! -- `Clip::sample`'s own time domain already matches `duration()`'s (`model::pose`'s own doc: both
//! are "already-`anispeed`-scaled clip time"), so `root_offset(0.0)` and `root_offset(duration())`
//! are the clip's own start/end root positions with no extra scaling needed, and only the
//! denominator (real elapsed seconds = `duration() / anispeed`) needs `anispeed` at all. Since a
//! clip's root motion is a straight-line displacement over its own length (measured across the
//! shipped `*_walk_*`/`*_wk_*` corpus while writing this module: every sampled root track is
//! monotonic along one dominant axis, never a loop that returns near its start), one clip is enough
//! to characterize a whole walk cycle's speed; this crate has no "average across every clip in the
//! pool" mechanism, and the original's own formula only ever looks at ONE clip too (the one the
//! mover is constructed against).
//!
//! **M5.8: this is measured per GAIT, not once per body.** There is no run-speed constant either --
//! running is faster purely because the `Run` row's clip carries the root further per second than the
//! `Walk` row's does (`human.txt`/`Pistol`: `p_st_walk` `2.70 u/s` against `p_st_run` `5.14 u/s` at
//! the shipped `anispeed = 1.5`). `crate::level::scene` therefore measures BOTH rows at load
//! (`PopulationPlacement::walk_speed`/`run_speed`) and hands [`MovingBody::start`] the one belonging
//! to the clip the body will actually be playing, which [`action_for`] picks from its live gait. A
//! port that measured only `Walk` and applied a multiplier would be stating a number the data never
//! does.
//!
//! # The spline (`sub_4504F0`) -- corner-cutting, not a polyline through hex centers
//!
//! **`sub_4504F0` is Hex-Rays pseudocode only, not disassembled** -- unlike [`crate::logic::path`]'s
//! `sub_55A720`, nobody has walked this function's actual x86 instructions. The task brief's own
//! recon (not re-verified here) gives the control points:
//!
//! 1. the body's current world position;
//! 2. for hex `i` of the path (`i` from `0`), the MIDPOINT between hex `i-1`'s centre and hex `i`'s
//!    (for `i == 0`, between the starting position and hex `0`'s centre);
//! 3. the EXACT centre of the last hex.
//!
//! So a straight run of hexes never has the body's feet pass through an interior hex's own centre --
//! the path visibly "cuts the corner" at every hex but the last, where it lands exactly. This is
//! reproduced by [`Spline::build`], and [`crate::logic::hex::hex_to_world`] combined with a real
//! [`crate::logic::path::PassField::path_to`] route is what a caller feeds it.
//!
//! **What this port does NOT know, and does not invent**: the exact curve basis connecting the
//! control points once tabulated. The recon brief only establishes the control points and that the
//! result is "tabulated into `(t, x, y, z)` samples" -- not whether the original curve is a
//! Catmull-Rom spline, a cardinal spline with some tension, or something else. Rather than guess a
//! specific basis this port cannot verify against the disassembly, [`Spline`] connects the control
//! points with straight segments (piecewise-linear), reparametrized by arc length. This satisfies
//! every OBSERVABLE property the brief actually states (passes exactly through every control point,
//! including the two that matter most -- the start position and the final exact hex centre; never
//! touches an interior hex's own centre; monotonic arc length) without asserting a specific smooth
//! basis this port cannot check. See `oracle/KNOWN_DIVERGENCES.md`'s M5.5b entry.
//!
//! # The tick (`sub_4501A0`) -- this port's own node-crossing design
//!
//! The task brief describes the original's tick as: advance the spline PARAMETER `s` (arc length,
//! not time) by `speed * dt`, walking it forward in `0.1`-unit steps, mapping each sampled `(x, y)`
//! back to a hex via [`crate::logic::hex::world_to_hex_coords`] to detect which node of the path was
//! just crossed, snapping onto that hex's exact centre and paying its cost each time one is crossed.
//!
//! This module does not re-derive "which hex is this sample over" from world coordinates at tick
//! time -- since the spline was built FROM the very same path, exactly where each hex is "reached"
//! is already known EXACTLY, as an arc-length milestone, at spline-build time
//! ([`Spline::milestones`]): the midpoint control point for every hex but the last, the exact-centre
//! point for the last. [`MovingBody::advance`] walks `s` forward by the tick's whole
//! `speed * dt`, crossing as many milestones as that distance covers (never truncated to one hex per
//! tick, matching the brief's "берётся максимум продвижения" -- take the maximum progress), snapping
//! the reported position onto that hex's exact centre for the instant a milestone is crossed and
//! falling back to the tabulated spline's own (generally off-centre) interpolated position between
//! crossings. This is behaviourally equivalent to the brief's `0.1`-step design for any speed that
//! does not skip an entire hex within one such step (true of every measured shipped speed against
//! every shipped `mp_per_hex`), while being exact rather than approximate about exactly where each
//! node is crossed. See `oracle/KNOWN_DIVERGENCES.md`'s M5.5b entry.
//!
//! # Movement points: a LIVE balance, gated once and then deducted on entering every hex
//!
//! The route is built WHOLE -- [`MovingBody::start`] never truncates the caller's path to what the
//! body can afford. What the original DOES have is a single gate in front of the FIRST step, and
//! then a per-step deduct-then-ask chain. Both are reproduced.
//!
//! ## The first-step gate (`sub_5BB8B0` = `MoveActivity::step`, DISASSEMBLED)
//!
//! `MoveActivity`'s vtable (`0x697E8C`) slot 1 opens with a block guarded by a one-shot flag at
//! `+0x25`, so it runs exactly once per activity, before the mover is ever started:
//!
//! ```text
//! 005bb8b6  cmp byte [edi+0x25], 0    ; "first step" flag -- already stepped? skip the block
//! 005bb8c3  mov byte [edi+0x25], 0    ; so this runs EXACTLY ONCE
//! 005bb8c7  call 0x55d000             ; detach the body from the hex it stands on
//! 005bb8cc  mov ecx, [edi+0x0C]       ; head of the Drv chain
//! 005bb8db  call [eax+8]              ; head->slot2(activity, 1) -- an "am I ALLOWED to" QUERY,
//!                                     ;   slot 2, NOT slot 3: nothing is deducted here
//! 005bb8e0  jne 0x5bb90c              ; allowed -> start the mover
//! 005bb8ea  call 0x55cd10             ; REFUSED: re-attach the body to the hex it is standing on
//! ```
//!
//! `StepLimitDrv::slot2` is `sub_5C03E0`: it runs its visitor (`sub_5C0440`) and then tests
//! `[this+0x14]`, refusing with reason `6` when it is `0`. The constructor (`sub_5C03A0`) sets that
//! field to `1`; the visitor only ever CLEARS it, and only when the move strategy's own slot 3 --
//! [`crate::logic::movepoints::hex_budget`]'s `sub_581A90` for a human -- returned `0`. So a body
//! whose budget is `0` (too few MP for one hex, or overloaded) is re-attached to its own hex and
//! **does not move at all**: `MP = 2` at `price = 4` walks ZERO hexes, not one "free" one.
//!
//! [`MovingBody::start`] returning `None` is exactly this gate, and it is deliberately NOT
//! conditioned on combat mode: neither `sub_581A90` nor `sub_5C03E0` consults `sub_5C3800` at all
//! (only the DEDUCTION, `sub_518DF0`, does), so out of combat the original refuses an unaffordable
//! move just the same -- it simply never takes anything off the balance once the move is under way.
//!
//! ## The per-step chain (`sub_5BBA40`, Hex-Rays pseudocode only)
//!
//! Once the mover is running, `MovementController`'s per-step chain runs, per hex entered, in
//! exactly this order:
//!
//! ```text
//! v3 = head->slot3(activity, mode);   // the step happened: UpdateMPDrv DEDUCTS the price
//! if (v3 == 0) return false;          // the mover stops ON THE HEX IT IS STANDING ON
//! v6 = head->slot2(activity, v3);     // StepLimitDrv: sub_581A90 == 0 (MP / price) -> refuse
//! return v6 != 0;
//! ```
//!
//! [`MovingBody::advance`] reproduces exactly that at every milestone it crosses: deduct
//! ([`crate::logic::movepoints::spend_mp`], `sub_518DF0`'s clamp-at-zero and combat gate), THEN ask
//! ([`crate::logic::movepoints::hex_budget`], `sub_581A90`'s `MP / price`) whether another hex is
//! affordable, stopping on the hex just entered when it is not. Two consequences the truncating
//! design this replaced could not express:
//!
//! * **The leftover `MP mod price` is not burned.** A body with `14` MP at `4` MP/hex stops after 3
//!   hexes holding `2` MP -- enough for a turn (`movepoints::turn_cost`) or a `use`, which is exactly
//!   what the original leaves it for.
//! * **Out of combat nothing is deducted at all** (`sub_518DF0`'s own `sub_5C3800` gate), so
//!   `StepLimitDrv` never refuses and the WHOLE route is walked -- `mp_accounting_enabled == false`.
//!   Note this is the DEDUCTION's gate only: the first-step gate above still applies out of combat,
//!   because `sub_581A90` has no combat gate of its own.
//!
//! The number of hexes actually walked is therefore `min(floor(MP / price), route length)` in
//! combat, and the whole route out of it. (An earlier revision of this line said "exactly
//! `floor(MP / price)`", which is only the case for a route the body cannot afford whole -- the
//! common case is a short route it pays for with points to spare.)
//!
//! The price itself is a SNAPSHOT: `sub_5AD870` writes `mp_per_hex` into `UpdateMPDrv+12` once, when
//! the chain is built, so a stance/gait change mid-route cannot reprice a route already under way.
//! [`MovingBody`] keeps it as a plain field for the same reason. Any FUTURE MP source (a turn, a
//! `use`) is one [`crate::logic::movepoints::spend_mp`] call against the same live balance, not new
//! arithmetic -- see that function's own doc.
//!
//! # Turning before the first step (`sub_443A50`/`sub_4492B0`, disassembled)
//!
//! [`MovingBody::start`] computes the heading of the FIRST spline segment (start position toward the
//! first hex's own midpoint control point) and, unless the body is already facing within
//! [`TURN_SNAP_RADIANS`] of it, begins in [`Progress::Turning`] rather than [`Progress::Walking`] --
//! the body turns in place, at [`TURN_RATE_RADIANS_PER_SEC`] (measured off the PE image, `240 deg/s`,
//! not from Hex-Rays), snapping instantly once within [`TURN_SNAP_RADIANS`] (`5 deg`), before ever
//! stepping. [`step_turn`] is this same primitive, exposed on its own so a caller/test can drive it
//! without a whole [`MovingBody`].
//!
//! Facing WHILE walking is not turn-rate-limited at all -- it is read directly off the spline's own
//! local tangent (`sub_44F260`: `atan2` between the sample half a unit of arc length back and the
//! current sample; at `s == 0` the body's already-turned heading is kept, since sampling half a
//! unit *behind* the start would run off the spline's own domain) -- see [`MovingBody::facing`]'s
//! own doc.
//!
//! # What a `facing` in this module MEANS
//!
//! Every angle this module reads or writes -- [`MovingBody::start`]'s `facing` argument,
//! [`MovingBody::facing`]'s own result, both of [`step_turn`]'s angles -- is in the single stored
//! convention [`crate::logic::facing`] defines and proves: `heading + pi/2`, so `0` looks along
//! `-Y` and `pi/2` along `+X`, exactly what `sub_449660` keeps in `Person+0x170` and what
//! `RotZ(facing)` (this port's own `skin_pass`/`attachment` transform) expects. This module does
//! not convert to or from that convention anywhere except through [`facing::facing_from_heading`];
//! a consumer that needs a DIRECTION out of one of these angles calls [`facing::forward`].

use glam::Vec3;

use super::facing;
use super::movepoints::{self, Gait};
use crate::model::pose::Clip;
use crate::model::species::{Action, Species, Stance, WeaponClass};

/// `sub_443A50`'s in-place turn rate, `240 deg/s` in radians -- read directly off the PE image
/// (module doc), not Hex-Rays.
pub const TURN_RATE_RADIANS_PER_SEC: f32 = 4.188_79;

/// `sub_443A50`'s instant-snap threshold, `5 deg` in radians -- below this the turn completes
/// immediately rather than taking one more (vanishingly small) step.
pub const TURN_SNAP_RADIANS: f32 = 0.087_266_5;

/// `sub_4501A0`'s own tick granularity (module doc's "the tick" section) -- kept here only as a
/// documented fact of the ORIGINAL's design; this port's own [`MovingBody::advance`] does not walk
/// in fixed steps of this size (see the module doc for why an exact arc-length milestone crossing
/// is used instead).
pub const ORIGINAL_TICK_STEP: f32 = 0.1;

/// `sub_44E1C0`'s root-motion speed formula (module doc): how fast a body travels while playing
/// `clip`, in world units per REAL elapsed second, at playback multiplier `anispeed`
/// ([`crate::model::pose::DEFAULT_ANISPEED`] is the shipped default, `1.5`).
///
/// `anispeed` enters the RESULT once, in the denominator -- but not because the numerator ignores
/// it. `sub_44E1C0`'s own shape, disassembled: `sub_455920` samples the root track at
/// `(t - startTime) * anispeed` (`0x455933 mulss xmm0, [0x6f1eac]` -- it DOES multiply), and it is
/// asked for `t = endTime`, which `sub_4566E0` had already written as
/// `startTime + clipLength / anispeed` (`0x456734 divss`). The two cancel: the sample lands on
/// exactly `clipLength`, so the numerator comes out as the clip's whole root displacement whatever
/// `anispeed` is. The denominator `endTime - startTime = clipLength / anispeed` is real seconds
/// (`0x44e3c3 subss`, `0x44e3ca divss`). So the multiplier appears three times and survives once --
/// worth stating precisely, because "the numerator does not depend on `anispeed`" is a conclusion,
/// not the mechanism, and reading it as the mechanism is how a future session ends up "fixing" the
/// sampler. The mover's tick (`sub_4501A0`) does not touch `anispeed` at all. Measured on
/// shipped data: `p_st_walk` (human/Pistol) moves its root `2.46045` u over a clip length of
/// `1.366667`, so `2.70 u/s` at the shipped default -- one hex step takes a little over a third of
/// a second (`tests/logic_movement.rs` pins exactly this).
///
/// `0.0` when `anispeed` or the clip's own [`Clip::duration`] is not positive -- both defensive: no
/// shipped clip has a zero/negative duration, and no shipped `anispeed` is not positive either, but
/// this must not divide by zero on a hand-built or modded clip.
#[must_use]
pub fn walking_speed(clip: &Clip, anispeed: f32) -> f32 {
    if anispeed <= 0.0 || clip.duration() <= 0.0 {
        return 0.0;
    }
    let start = clip.root_offset(0.0);
    let end = clip.root_offset(clip.duration());
    let real_seconds = clip.duration() / anispeed;
    (end - start).length() / real_seconds
}

/// The corner-cutting curve [`walking_speed`]'s sibling half of a walk builds against -- see the
/// module doc's "the spline" section for exactly what this is (piecewise-linear through the
/// documented control points, reparametrized by arc length) and is NOT (a specific smooth spline
/// basis this port cannot verify).
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    /// Control points in path order: `[start, hex[0]'s midpoint, hex[1]'s midpoint, ..., hex[N-1]'s
    /// midpoint, hex[N-1]'s EXACT centre]` -- `N + 2` entries for an `N`-hex path (module doc's
    /// numbered list).
    points: Vec<Vec3>,
    /// Cumulative arc length at each of `points`, same length as `points`, `lengths[0] == 0.0`,
    /// strictly increasing (a control point coinciding exactly with its predecessor, not observed on
    /// any shipped path but not assumed impossible, simply contributes a zero-length segment rather
    /// than a strict increase there -- [`Self::sample`]'s own zero-span guard handles that).
    lengths: Vec<f32>,
    /// One entry per hex of the path this spline was built from: the arc length at which that hex
    /// counts as "reached" (module doc's "the tick" section) -- `lengths[i + 1]` for every hex but
    /// the last, `*lengths.last()` for the last (the same value as [`Self::length`], since the final
    /// control point IS that hex's own exact centre).
    milestones: Vec<f32>,
}

impl Spline {
    /// Builds the spline for a body currently at `start`, walking the `hex_centers` path -- see the
    /// module doc's "the spline" section for the exact control-point construction.
    ///
    /// # Panics
    ///
    /// Panics if `hex_centers` is empty -- a caller with an empty path has nothing to build a spline
    /// from at all; [`MovingBody::start`] is the one place in this crate that constructs one, and it
    /// never reaches this call with an empty path (module doc's "movement-point budget" section: an
    /// empty path there means "no movement at all", handled before a [`Spline`] is ever built).
    #[must_use]
    pub fn build(start: Vec3, hex_centers: &[Vec3]) -> Self {
        assert!(
            !hex_centers.is_empty(),
            "Spline::build needs at least one hex to build a path from"
        );
        let mut points = Vec::with_capacity(hex_centers.len() + 2);
        points.push(start);
        let mut previous = start;
        for &center in hex_centers {
            points.push(midpoint(previous, center));
            previous = center;
        }
        points.push(*hex_centers.last().expect("checked non-empty above"));

        let mut lengths = Vec::with_capacity(points.len());
        lengths.push(0.0);
        for pair in points.windows(2) {
            let step = pair[0].distance(pair[1]);
            lengths.push(lengths.last().copied().unwrap_or(0.0) + step);
        }

        let total = *lengths
            .last()
            .expect("at least 3 points, so at least 3 lengths");
        let hex_count = hex_centers.len();
        let milestones = (0..hex_count)
            .map(|index| {
                if index + 1 == hex_count {
                    total
                } else {
                    lengths[index + 1]
                }
            })
            .collect();

        Spline {
            points,
            lengths,
            milestones,
        }
    }

    /// The control points this spline was built from -- exposed for tests (and any future caller)
    /// that want to inspect the exact geometry, not just sampled points along it.
    #[must_use]
    pub fn control_points(&self) -> &[Vec3] {
        &self.points
    }

    /// Total arc length of the whole spline -- `sample(length())` is the last control point (the
    /// final hex's exact centre).
    #[must_use]
    pub fn length(&self) -> f32 {
        *self.lengths.last().unwrap_or(&0.0)
    }

    /// One entry per hex this spline was built from, ascending, `milestones()[i]` the arc length at
    /// which hex `i` of the path counts as reached -- module doc's "the tick" section.
    #[must_use]
    pub fn milestones(&self) -> &[f32] {
        &self.milestones
    }

    /// The spline's position at arc length `s`, clamped to `[0, length()]`. Piecewise-linear
    /// interpolation between whichever two control points straddle `s`.
    #[must_use]
    pub fn sample(&self, s: f32) -> Vec3 {
        let s = s.clamp(0.0, self.length());
        // `partition_point`: first index whose length is `> s`; the segment straddling `s` starts
        // one index before that (matches `crate::model::pose`'s own `straddle` helper, duplicated
        // here rather than shared since that one lives in a different module's private scope and
        // this one has no key-frame time semantics to reuse).
        let next = self.lengths.partition_point(|&length| length <= s).max(1);
        let next = next.min(self.points.len() - 1);
        let prev = next - 1;
        let span = self.lengths[next] - self.lengths[prev];
        let t = if span > 0.0 {
            (s - self.lengths[prev]) / span
        } else {
            0.0
        };
        self.points[prev].lerp(self.points[next], t)
    }
}

fn midpoint(a: Vec3, b: Vec3) -> Vec3 {
    (a + b) * 0.5
}

fn normalize_angle(angle: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut a = angle % two_pi;
    if a < 0.0 {
        a += two_pi;
    }
    a
}

/// Signed shortest angular distance from `from` to `to`, in `(-pi, pi]` -- positive means "turn
/// increasing" (counter-clockwise about `+Z`, matching `atan2`'s own convention), negative the other
/// way. Used by [`step_turn`] to pick the shorter arc.
fn signed_delta(from: f32, to: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut delta = (to - from) % two_pi;
    if delta > std::f32::consts::PI {
        delta -= two_pi;
    }
    if delta < -std::f32::consts::PI {
        delta += two_pi;
    }
    delta
}

/// `sub_443A50`: one tick of an in-place turn from `current` toward `target` (both radians), at
/// [`TURN_RATE_RADIANS_PER_SEC`] scaled by `anispeed` -- module doc's "turning before the first
/// step" section. Returns `(new_heading, reached)`; `reached` is `true` exactly when the shorter arc
/// to `target` was already within [`TURN_SNAP_RADIANS`], in which case `new_heading` is `target`
/// itself (an instant snap, not one more small step) rather than a further-clamped approach.
#[must_use]
pub fn step_turn(current: f32, target: f32, dt: f32, anispeed: f32) -> (f32, bool) {
    let delta = signed_delta(current, target);
    if delta.abs() <= TURN_SNAP_RADIANS {
        return (normalize_angle(target), true);
    }
    let max_step = TURN_RATE_RADIANS_PER_SEC * dt.max(0.0) * anispeed.max(0.0);
    let step = delta.clamp(-max_step, max_step);
    (normalize_angle(current + step), false)
}

/// The stored facing ([`crate::logic::facing`]'s own invariant) of a body stepping along `delta`,
/// or `fallback` when `delta` has no XY direction to read at all (a purely vertical step, or a
/// degenerate zero one -- `atan2` would answer some arbitrary axis angle for those rather than
/// "unchanged", which is what a body that did not move horizontally must keep).
///
/// The conversion itself is NOT open-coded here: it is `facing::facing_from_heading`, the single
/// place this port defines what a facing scalar means (`sub_44F260`'s own `atan2(dx, -dy)`).
fn heading_towards(delta: Vec3, fallback: f32) -> f32 {
    if delta.x.abs() < 1.0e-6 && delta.y.abs() < 1.0e-6 {
        fallback
    } else {
        facing::facing_from_heading(delta.truncate())
    }
}

/// What [`MovingBody::advance`] is doing right now -- also this crate's own selection key for which
/// `species::Action` a mover's body should be playing, via [`action_for`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Turning in place before the first step (module doc).
    Turning,
    /// Walking (or running -- [`action_for`]'s own `Gait` split) the spline.
    Walking,
    /// The move is over: either the destination was reached, or the affordable budget ran out.
    Arrived,
}

/// One body's live walk along an already-truncated, already-splined hex path -- `sub_44E1C0`'s
/// mover object, `sub_4501A0`'s own tick reproduced by [`Self::advance`]. See the module doc for the
/// design this implements and what it deliberately simplifies from the (partly Hex-Rays-only)
/// original.
#[derive(Debug, Clone, PartialEq)]
pub struct MovingBody {
    spline: Spline,
    /// The WHOLE route this body was sent along, in movement order, one entry per
    /// [`Spline::milestones`] entry -- never truncated to what the body can afford (module doc's
    /// "movement points" section: the original does not truncate either). A body that runs out of
    /// MP stops part-way along this, with [`Self::hexes_traveled`] short of `path.len()`.
    path: Vec<usize>,
    /// Exact world-space centre of each hex in `path`, parallel to it -- what a crossed node snaps
    /// onto (module doc's "the tick" section).
    hex_centers: Vec<Vec3>,
    /// Index into `path`/`hex_centers`/[`Spline::milestones`] of the NEXT node not yet crossed.
    cursor: usize,
    /// Current arc-length position along `spline`.
    s: f32,
    /// The body's current world position -- NOT always `spline.sample(s)` (module doc's "the tick"
    /// section: a just-crossed node's position is the hex's own exact centre for that instant, which
    /// generally differs from the spline's own interior control point there).
    position: Vec3,
    /// Current facing, radians, in the ONE convention this port has
    /// ([`crate::logic::facing`]'s own module doc, `sub_449660`'s stored `Person+0x170`): the
    /// heading rotated by `+pi/2`, so `0` looks along `-Y` and `pi/2` looks along `+X`. Use
    /// [`facing::forward`] to get the direction out of it -- never `cos`/`sin` of it directly.
    facing: f32,
    /// The heading [`Self::advance`]'s [`Progress::Turning`] phase is turning toward -- the first
    /// spline segment's own direction (module doc).
    turn_target: f32,
    /// World units per real second -- [`walking_speed`]'s own output, already `anispeed`-scaled by
    /// construction (it divides by real seconds, module doc).
    speed: f32,
    anispeed: f32,
    turning: bool,
    arrived: bool,
    /// The route's own per-hex price -- a SNAPSHOT (`sub_5AD870` writes it into `UpdateMPDrv+12`
    /// once, when the chain is built), never re-read mid-walk. Module doc.
    mp_per_hex: i32,
    /// This body's LIVE movement-point balance, ticked down on entering every hex
    /// ([`crate::logic::movepoints::spend_mp`]) -- the mover's own working copy of what the caller
    /// keeps per body (`crate::level::scene::PopulationPlacement::current_mp`), read back through
    /// [`Self::mp_remaining`] so the caller can write it home as the walk proceeds.
    mp: i32,
    /// `sub_5C3800`'s combat mode (inverted -- see [`crate::logic::movepoints::spend_mp`]): `false`
    /// means no deduction happens at all and [`Self::advance`] never refuses another hex.
    mp_accounting_enabled: bool,
    /// Whether this body is carrying more than [`crate::logic::movepoints::max_weight`] --
    /// `sub_581A90`'s own first test, which makes its whole budget `0` regardless of MP
    /// ([`crate::logic::movepoints::hex_budget`]). Carried here rather than folded into `mp` at the
    /// call site so BOTH the first-step gate and the per-step re-ask see it, exactly as the original
    /// re-runs the same strategy method for both.
    overloaded: bool,
    /// ⭐ D1: whether this order carries a movement-point LIMITER at all
    /// ([`crate::logic::activity::DRV_MOVE_POINT_LIMITERS`]) — `false` switches off both the
    /// first-step gate in [`Self::start`] and the per-step re-ask in [`Self::advance`].
    ///
    /// `true` for every order this port issued before task D1 (the player's `0x8FBB` carries
    /// `StepLimitDrv`, every AI word carries `MPLimitDrv`); `false` only for a SCRIPTED walk, whose
    /// `0x80020` carries neither. That is the one thing the mask decides here, and it is a bit read
    /// off `sub_5AD870` with a disassembler, not a policy.
    mp_limited: bool,
    hexes_traveled: u32,
}

impl MovingBody {
    /// Starts a walk from `position`/`facing` along the WHOLE of `path` (a hex-index route already
    /// found by [`crate::logic::path::PassField::path_to`], in movement order, never including the
    /// body's own starting hex -- that function's own doc). The route is NOT cut down to what `mp`
    /// can pay for: [`Self::advance`] deducts `mp_per_hex` on entering each hex and stops the moment
    /// the balance can no longer buy another one, exactly as `sub_5BBA40` does (module doc's
    /// "movement points" section). `hex_center(hex)` resolves a path entry's exact world centre (in
    /// practice [`crate::logic::grid::Grid::hexes`]`[hex].center`).
    ///
    /// `mp` is the body's LIVE balance at the moment the move is ordered (not its turn-start
    /// snapshot), `mp_per_hex` the route's own price snapshot, `overloaded` whether it is carrying
    /// more than it can ([`crate::logic::movepoints::is_overloaded`]), and `mp_accounting_enabled`
    /// `sub_5C3800`'s combat mode ([`crate::logic::movepoints::spend_mp`]'s own doc).
    ///
    /// `None` -- no walk begins at all -- when `path` is empty (nothing to walk), `speed`/`anispeed`
    /// is not positive ([`walking_speed`] returning `0.0` for a body with no usable root motion, or a
    /// non-positive `anispeed`, both defensive: no shipped body reaches either case), or the body's
    /// budget cannot buy a single hex
    /// ([`crate::logic::movepoints::hex_budget`]`(mp, mp_per_hex, overloaded) == 0`).
    ///
    /// **That last refusal is the ORIGINAL's own first-step gate, reproduced** -- `sub_5BB8B0`'s
    /// one-shot block asks `head->slot2` (`StepLimitDrv::sub_5C03E0` -> `sub_581A90`) BEFORE any
    /// deduction and, on `0`, calls `sub_55CD10` to re-attach the body to the hex it is standing on
    /// (module doc's "the first-step gate", disassembled). A body that cannot afford one hex, or is
    /// overloaded, therefore walks ZERO hexes rather than one "free" one.
    ///
    /// **It is deliberately not conditioned on `mp_accounting_enabled`**: `sub_581A90` and
    /// `sub_5C03E0` have no `sub_5C3800` gate at all -- only the deduction does -- so the original
    /// refuses an unaffordable move out of combat too.
    ///
    /// **This is observable on FOUR shipped bodies, not one** (measured over all 735
    /// `Section::People` bodies the 31 shipped maps place, both spawn passes --
    /// `tests/logic_movepoints.rs`'s `the_bodies_the_first_step_gate_refuses_in_both_modes` names
    /// every one of them and is the only reason this paragraph can be trusted):
    ///
    /// ```text
    /// cybercenter/mortimer    turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// police_dept/bik14       turn_start_mp=34  mp_per_hex=7   overloaded=TRUE
    /// prison/speaker          turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// reactor/roby_soul       turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// ```
    ///
    /// ⭐ **Task D1: `mp_limited` switches that gate — and the per-step re-ask — off entirely.**
    /// Both are `StepLimitDrv`/`MPLimitDrv` behaviour, and both are DECORATORS the order's own flag
    /// word decides ([`crate::logic::activity::DRV_MOVE_POINT_LIMITERS`], each constant carrying the
    /// `test bl, N` that gates it). Every order this port issued before D1 carries one of the two,
    /// so nothing about the player's or the AI's walk changed; a SCRIPTED walk (`0x80020`) carries
    /// neither, so it is never refused, never stops short, and — since it also lacks
    /// [`crate::logic::activity::DRV_UPDATE_MP`] — never pays. A cutscene therefore runs the same
    /// whether the body it moves has any points left or not, which is what
    /// `docs/audit/recon-script-04-acts.md` §Q5 describes and what the campaign needs of it.
    ///
    /// A previous revision of this doc claimed the un-gating "changes nothing on shipped data,
    /// since ... every body starts its turn on a full
    /// [`crate::logic::movepoints::turn_start_mp`]". That reasoning was wrong: a full turn's worth
    /// can itself be `0` (`sub_5165F0`'s `max(0, strength * 1.5 - weight * 1.1)` bottoms out for
    /// three shipped story bodies), and `0` MP buys no hex at any price. Those three used to walk
    /// their whole route out of combat and now do not move in either mode -- which is what the
    /// original does too, since `sub_581A90` answers `MP / price` with no combat term to skip it.
    /// Overload is only ONE of the two roads onto that list.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        position: Vec3,
        facing: f32,
        path: &[usize],
        hex_center: impl Fn(usize) -> [f32; 3],
        mp: i32,
        mp_per_hex: i32,
        overloaded: bool,
        mp_accounting_enabled: bool,
        mp_limited: bool,
        speed: f32,
        anispeed: f32,
    ) -> Option<Self> {
        if path.is_empty() || speed <= 0.0 || anispeed <= 0.0 {
            return None;
        }
        if mp_limited && movepoints::hex_budget(mp, mp_per_hex, overloaded) == 0 {
            return None;
        }
        let hex_centers: Vec<Vec3> = path
            .iter()
            .map(|&hex| Vec3::from_array(hex_center(hex)))
            .collect();
        let spline = Spline::build(position, &hex_centers);
        let turn_target = heading_towards(spline.control_points()[1] - position, facing);
        let already_facing = signed_delta(facing, turn_target).abs() <= TURN_SNAP_RADIANS;

        Some(MovingBody {
            spline,
            path: path.to_vec(),
            hex_centers,
            cursor: 0,
            s: 0.0,
            position,
            facing: if already_facing { turn_target } else { facing },
            turn_target,
            speed,
            anispeed,
            turning: !already_facing,
            arrived: false,
            mp_per_hex,
            mp,
            mp_accounting_enabled,
            overloaded,
            mp_limited,
            hexes_traveled: 0,
        })
    }

    /// Advances this walk by `dt` real seconds -- one call per game tick. A no-op returning the
    /// current [`Self::progress`] when `dt` is not positive, or the walk has already
    /// [`Progress::Arrived`].
    pub fn advance(&mut self, dt: f32) -> Progress {
        if dt <= 0.0 || self.arrived {
            return self.progress();
        }
        if self.turning {
            let (heading, reached) = step_turn(self.facing, self.turn_target, dt, self.anispeed);
            self.facing = heading;
            if reached {
                self.turning = false;
            }
            return self.progress();
        }

        let mut remaining = self.speed * dt;
        let mut snapped_center: Option<Vec3> = None;
        while remaining > 0.0 {
            let Some(&milestone) = self.spline.milestones().get(self.cursor) else {
                break;
            };
            let to_milestone = (milestone - self.s).max(0.0);
            if to_milestone <= remaining {
                self.s = milestone;
                remaining -= to_milestone;
                snapped_center = Some(self.hex_centers[self.cursor]);
                self.hexes_traveled += 1;
                self.cursor += 1;
                // `sub_5BBA40`'s own order (module doc): the hex was entered, so UpdateMPDrv bills
                // for it FIRST...
                self.mp =
                    movepoints::spend_mp(self.mp, self.mp_per_hex, self.mp_accounting_enabled);
                if self.cursor == self.path.len() {
                    self.arrived = true;
                    break;
                }
                // ...and only then StepLimitDrv is asked whether another one is affordable. It is
                // asked in EVERY mode, exactly as `sub_5C03E0`/`sub_581A90` are (neither consults
                // `sub_5C3800`); out of combat the answer simply never changes, because `spend_mp`'s
                // own gate deducted nothing and the balance that passed `Self::start`'s gate is
                // still there. ⭐ D1: unless the order carries no limiter at all, in which case
                // there is nobody in the chain to ask (`Self::mp_limited`).
                if self.mp_limited
                    && movepoints::hex_budget(self.mp, self.mp_per_hex, self.overloaded) == 0
                {
                    self.arrived = true;
                    break;
                }
            } else {
                self.s += remaining;
                remaining = 0.0;
                snapped_center = None;
            }
        }
        self.position = snapped_center.unwrap_or_else(|| self.spline.sample(self.s));
        self.facing = self.facing_from_spline();
        self.progress()
    }

    /// Facing while walking (module doc's own closing section): `atan2` between the spline sample
    /// half a unit of arc length behind the current position and the current sample itself; at
    /// `s <= 0.0` (the very first tick after turning completes) the already-turned heading is kept
    /// instead, since there is nothing half a unit BEHIND the very start of the spline to read a
    /// tangent from.
    fn facing_from_spline(&self) -> f32 {
        if self.s <= 0.0 {
            return self.facing;
        }
        let behind = self.spline.sample((self.s - 0.5).max(0.0));
        let here = self.spline.sample(self.s);
        heading_towards(here - behind, self.facing)
    }

    #[must_use]
    pub fn progress(&self) -> Progress {
        if self.arrived {
            Progress::Arrived
        } else if self.turning {
            Progress::Turning
        } else {
            Progress::Walking
        }
    }

    #[must_use]
    pub fn position(&self) -> Vec3 {
        self.position
    }

    #[must_use]
    pub fn facing(&self) -> f32 {
        self.facing
    }

    #[must_use]
    pub fn is_arrived(&self) -> bool {
        self.arrived
    }

    /// How many hexes of `path` have actually been crossed so far -- `0` until the first milestone
    /// is reached, `path().len()` once [`Self::is_arrived`].
    #[must_use]
    pub fn hexes_traveled(&self) -> u32 {
        self.hexes_traveled
    }

    /// What [`Self::hexes_traveled`] hexes PRICED at, `hexes_traveled * mp_per_hex` -- the running
    /// bill, recomputed from the live counter rather than accumulated separately. In combat this is
    /// exactly how far [`Self::mp_remaining`] has fallen from the balance [`Self::start`] was given
    /// (unless the balance hit `sub_518DF0`'s zero clamp on the final hex, where the bill exceeds
    /// what there was left to pay); OUT of combat nothing was actually deducted at all, and this is
    /// only what the walk WOULD have cost.
    #[must_use]
    pub fn mp_spent(&self) -> i32 {
        i32::try_from(self.hexes_traveled).unwrap_or(i32::MAX) * self.mp_per_hex
    }

    /// This mover's LIVE movement-point balance -- what is left after every hex entered so far, the
    /// number the caller writes home to its own per-body field
    /// (`crate::level::scene::PopulationPlacement::current_mp`). Never negative
    /// (`sub_518DF0`'s clamp), and after a walk that ran out of MP it holds the `MP mod price`
    /// remainder the original leaves for a turn or a `use` (module doc).
    #[must_use]
    pub fn mp_remaining(&self) -> i32 {
        self.mp
    }

    /// The route's own per-hex price SNAPSHOT (`sub_5AD870`, module doc) -- fixed for this walk, so
    /// a stance/gait change mid-route cannot reprice it.
    #[must_use]
    pub fn mp_per_hex(&self) -> i32 {
        self.mp_per_hex
    }

    /// How many more hexes of [`Self::path`] this mover will actually walk: `StepLimitDrv`'s own
    /// budget ([`crate::logic::movepoints::hex_budget`]) capped by what is left of the route, and
    /// simply the whole remainder out of combat, where nothing is ever deducted. Exists so a caller
    /// that wants to REPORT "this walk will get N of M hexes" reads it off the mover that already
    /// decided, instead of re-running the same arithmetic beside it and risking the two disagreeing.
    ///
    /// **The `!mp_accounting_enabled` branch is not redundant, and it does not contradict
    /// [`Self::advance`]'s "the budget is asked in EVERY mode".** Those are two different
    /// questions. `advance` asks a PER-HEX one ("can one more be paid for") whose answer out of
    /// combat never changes, because [`crate::logic::movepoints::spend_mp`] deducted nothing and
    /// [`Self::start`]'s gate already established it is not `0`. This method asks a WHOLE-ROUTE one
    /// ("how many of these will be walked"), and out of combat the answer is all of them however
    /// small the balance is. Dropping the branch would not make the two agree -- it would make this
    /// method under-report by exactly `route length - MP / price`, which on a real map is most of
    /// the route: `radar`'s own `agent` holds `119` MP at `2` MP/hex and `hex_budget` answers `59`
    /// for it, while out of combat it walks every hex it was sent along
    /// (`tests/logic_movement.rs`'s
    /// `out_of_combat_a_real_body_walks_the_whole_route_without_spending_a_point` is that same
    /// behaviour on a real map). Pinned at unit level by
    /// `affordable_hexes_is_the_whole_route_out_of_combat_however_small_the_balance`.
    #[must_use]
    pub fn affordable_hexes(&self) -> u32 {
        let remaining =
            u32::try_from(self.path.len().saturating_sub(self.cursor)).unwrap_or(u32::MAX);
        if !self.mp_accounting_enabled {
            return remaining;
        }
        movepoints::hex_budget(self.mp, self.mp_per_hex, self.overloaded).min(remaining)
    }

    /// The WHOLE route this body was sent along (module doc: the original never truncates it to
    /// what the mover can afford) -- a body that ran out of MP stops with [`Self::hexes_traveled`]
    /// short of this length, so the LAST entry is not necessarily where it ended up.
    #[must_use]
    pub fn path(&self) -> &[usize] {
        &self.path
    }

    /// Where this body actually ENDED UP: the last hex of [`Self::path`] it was able to pay for, or
    /// `None` if it never crossed a single milestone. Distinct from `path().last()` now that a walk
    /// can stop part-way -- a caller writing the body's own hex back
    /// (`crate::level::scene::GameScene::advance_active_movement`) must use this, not the route's
    /// nominal destination.
    #[must_use]
    pub fn reached_hex(&self) -> Option<usize> {
        self.hexes_traveled
            .checked_sub(1)
            .and_then(|last| usize::try_from(last).ok())
            .and_then(|last| self.path.get(last).copied())
    }
}

/// `sub_443880`'s clip-family selection extended to a moving body (M5.5b, `species::Action`'s own
/// row order): [`Progress::Turning`] plays `Action::Turn`, [`Progress::Walking`] plays `Action::Walk`
/// or `Action::Run` depending on `gait` (`Action::Run` is a GAIT flag, not a separate order --
/// `species.rs`'s own module doc), and [`Progress::Arrived`] hands back `Action::Stay` (the same
/// default idle action a body starts on) for whatever comes next.
///
/// Crouched movement is deliberately NOT a case here: which `species::Stance` block a caller reads
/// the resolved [`crate::model::species::Action`] from (`SimpleStand`/`GuardStand` vs `Sit`) is a
/// separate, orthogonal axis this crate's [`crate::model::species::Species::clips`] already takes as
/// its own `stance` parameter -- see that type's own module doc for why the shipped `Sit:` block's
/// `Run` cell already resolves to the identical crawl clip its own `Walk` cell does (a data fact,
/// not something this function needs to special-case: querying `Action::Run` against `Stance::Sit`
/// already returns "no faster than walking" for free).
#[must_use]
pub fn action_for(progress: Progress, gait: Gait) -> Action {
    match progress {
        Progress::Turning => Action::Turn,
        Progress::Walking => match gait {
            Gait::Walk => Action::Walk,
            Gait::Run => Action::Run,
        },
        Progress::Arrived => Action::Stay,
    }
}

/// [`action_for`] extended one step further: the actual clip-NAME pool a moving body's rig should
/// be playing right now, read straight off its own `species/*.txt` (`crate::model::species::Species`)
/// -- `progress`/`gait` pick the ACTION ROW ([`action_for`]), `stance` picks which of the file's
/// four STANCE BLOCKS to read that row's `class` column from
/// ([`crate::model::species::Species::clips`]'s own positional lookup).
///
/// BOTH arguments are live per body since M5.9: `gait` is
/// `crate::level::scene::PopulationPlacement::gait` (M5.8) and `stance` is
/// `…::stance` (M5.9, the original's `GraphHuman+48`), so a crouched body really does play its
/// species' `Sit` block here.
///
/// **A previous revision of this doc claimed the `Sit` block's `Run` cell "resolves to the IDENTICAL
/// crawl clip its own `Walk` cell does on every species measured". That is false, and it was never
/// backed by a test.** Re-measured over all 34 stance-matrix `species/*.txt` (overlay
/// `kdr_scripts` above `datavz`), across the 8 weapon-class columns of the `Sit` block:
///
/// * **166 of 272 cells leave `Sit`/`Run` blank** — the common case by far;
/// * **100 name a clip DIFFERENT from the same column's `Sit`/`Walk`**, and almost all of those
///   name a STANDING run (`f_st_run`, `p_st_run`, `women_army/w_f_st_run`), i.e. a crouched body
///   asked to run would visibly stand up and sprint;
/// * **only 6 name the same clip as `Walk`** (`dwarf.txt`'s `Sit`/`Rifle` is one of them, and it
///   still is not the `Freehands` column the old doc cited).
///
/// This is exactly why the original makes crouch+run UNREACHABLE from the UI: `Switch2Sit` forces
/// a walk and `Switch2Run` forces standing (recon note `0x527930`). This port reproduces that
/// mutual exclusion in `crate::level::scene::GameScene::switch_to_sit`/`switch_to_run`, so the
/// `(Sit, Run)` cell is only reachable through the script-level `SetRun`, which does not exist
/// here. The function still takes both as real parameters — the data lookup itself is correct for
/// the combination, whether or not any UI can produce it.
///
/// Returns clip NAMES, not loaded [`Clip`]s -- this module (module doc: "Pure logic ... nothing
/// here loads either from disk") never touches an [`crate::shell::Assets`] handle; resolving a name
/// into a real [`Clip`] is `crate::level::scene::resolve_clip_pool`'s own job, exactly as it already
/// is for the `Stay`/`Lazy` pools this function's sibling cells share a reader with.
#[must_use]
pub fn walking_clip_pool(
    species: &Species,
    stance: Stance,
    class: WeaponClass,
    progress: Progress,
    gait: Gait,
) -> &[String] {
    species.clips(stance, class, action_for(progress, gait))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::skel::{Bone, PositionKey, RotationKey, Skel, Track};
    use std::f32::consts::{FRAC_PI_2, PI, TAU};

    // -----------------------------------------------------------------------------------------
    // walking_speed
    // -----------------------------------------------------------------------------------------

    fn root_motion_clip(duration: f32, displacement: Vec3) -> Clip {
        let skel = Skel {
            version: 0x8001,
            root: Track {
                rotation: vec![],
                position: vec![
                    PositionKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    PositionKey {
                        time: duration,
                        x: displacement.x,
                        y: displacement.y,
                        z: displacement.z,
                    },
                ],
            },
            bones: vec![Bone {
                name: "Bip01".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![PositionKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    }],
                },
            }],
        };
        Clip::from_skel(skel)
    }

    #[test]
    fn walking_speed_matches_the_root_displacement_over_real_elapsed_time() {
        // duration=4.0 (clip's own time domain), displacement=(0,10,0), anispeed=2.0 -> real
        // elapsed seconds = 4.0 / 2.0 = 2.0, speed = 10.0 / 2.0 = 5.0.
        let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
        let speed = walking_speed(&clip, 2.0);
        assert!((speed - 5.0).abs() < 1.0e-5, "speed={speed}");
    }

    #[test]
    fn walking_speed_scales_linearly_with_anispeed() {
        let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
        let slow = walking_speed(&clip, 1.0);
        let fast = walking_speed(&clip, 4.0);
        assert!((fast - slow * 4.0).abs() < 1.0e-4, "{slow} vs {fast}");
    }

    #[test]
    fn walking_speed_is_zero_for_a_non_positive_anispeed_or_duration() {
        let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
        assert_eq!(walking_speed(&clip, 0.0), 0.0);
        assert_eq!(walking_speed(&clip, -1.0), 0.0);
        let zero_duration = root_motion_clip(0.0, Vec3::new(0.0, 10.0, 0.0));
        assert_eq!(walking_speed(&zero_duration, 2.0), 0.0);
    }

    // -----------------------------------------------------------------------------------------
    // Spline
    // -----------------------------------------------------------------------------------------

    #[test]
    fn control_points_are_midpoints_for_every_hex_but_the_last_which_is_exact() {
        let start = Vec3::new(-1.0, 0.0, 0.0);
        let centers = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
        ];
        let spline = Spline::build(start, &centers);
        let points = spline.control_points();
        // start, mid(start,c0), mid(c0,c1), mid(c1,c2), exact c2 -- 5 entries for 3 hexes.
        assert_eq!(points.len(), 5);
        assert_eq!(points[0], start);
        assert_eq!(points[1], midpoint(start, centers[0]));
        assert_eq!(points[2], midpoint(centers[0], centers[1]));
        assert_eq!(points[3], midpoint(centers[1], centers[2]));
        assert_eq!(
            points[4], centers[2],
            "the last control point is EXACT, not a midpoint"
        );
        // Mutation coverage: a mutation that used the exact centre for every hex (not just the
        // last) would make points[1]/points[2]/points[3] equal centers[0]/[1]/[2] instead.
        assert_ne!(points[1], centers[0]);
        assert_ne!(points[2], centers[1]);
        assert_ne!(points[3], centers[2]);
    }

    #[test]
    fn a_single_hex_path_has_exactly_three_control_points() {
        let start = Vec3::new(0.0, -1.0, 0.0);
        let centers = [Vec3::new(0.0, 0.0, 0.0)];
        let spline = Spline::build(start, &centers);
        assert_eq!(spline.control_points().len(), 3);
        assert_eq!(spline.control_points()[0], start);
        assert_eq!(spline.control_points()[2], centers[0]);
    }

    /// The test a naive "polyline through hex centres" implementation fails: on an L-shaped path,
    /// the interior hex's own exact centre is never within a real margin of anything the spline
    /// samples. A naive implementation would put a sample EXACTLY on top of it (the sharp corner a
    /// polyline-through-centres necessarily has).
    #[test]
    fn the_spline_never_passes_through_an_interior_hexs_own_centre() {
        let start = Vec3::new(-1.0, 0.0, 0.0);
        let corner = Vec3::new(0.0, 0.0, 0.0);
        let centers = [corner, Vec3::new(0.0, 1.0, 0.0)];
        let spline = Spline::build(start, &centers);
        let mut closest = f32::MAX;
        let mut s = 0.0;
        while s <= spline.length() {
            closest = closest.min(spline.sample(s).distance(corner));
            s += 0.01;
        }
        assert!(
            closest > 0.1,
            "the spline came within {closest} of the interior hex's own centre -- expected a \
             corner-cut margin, not a polyline vertex sitting on top of it"
        );
    }

    #[test]
    fn arc_length_is_monotonic_and_sample_reaches_both_ends_exactly() {
        let start = Vec3::new(-1.0, 0.0, 0.0);
        let centers = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(3.0, 1.0, 0.0),
        ];
        let spline = Spline::build(start, &centers);
        assert_eq!(spline.sample(0.0), start);
        assert_eq!(spline.sample(spline.length()), *centers.last().unwrap());

        let mut previous_distance_from_start = -1.0f32;
        let mut s = 0.0;
        while s <= spline.length() {
            let distance = spline.sample(s).distance(start);
            // Not strictly increasing point-to-point (a curve can fold back briefly on a sharp
            // corner) but the CUMULATIVE progress along the path (arc length itself) is what this
            // pins -- `s` increasing is definitionally monotonic by construction; this instead
            // checks the weaker, still-meaningful fact that later samples are never closer to the
            // very start than the immediately preceding one on this specific (outbound, never
            // doubling back near the origin) fixture.
            assert!(distance >= previous_distance_from_start - 1.0e-4);
            previous_distance_from_start = distance;
            s += 0.05;
        }
    }

    #[test]
    fn sample_clamps_outside_the_zero_to_length_range() {
        let spline = Spline::build(Vec3::ZERO, &[Vec3::new(1.0, 0.0, 0.0)]);
        assert_eq!(spline.sample(-5.0), spline.sample(0.0));
        assert_eq!(
            spline.sample(spline.length() + 5.0),
            spline.sample(spline.length())
        );
    }

    // -----------------------------------------------------------------------------------------
    // step_turn
    // -----------------------------------------------------------------------------------------

    /// Mutation coverage: comparing against a LITERAL (`24 deg` in radians), not
    /// `TURN_RATE_RADIANS_PER_SEC * 0.1` -- computing the expected value from the very constant
    /// under test would make this tautological (any mutation to the constant would shift both
    /// sides together, always agreeing), exactly the trap `logic::idle`'s own tests already avoid
    /// for the same reason (that module's `stay_to_lazy_roll_matches_...` test doc has the fuller
    /// explanation). `240 deg/s * 0.1s = 24 deg`.
    #[test]
    fn step_turn_moves_at_exactly_the_measured_rate() {
        let (heading, reached) = step_turn(0.0, PI, 0.1, 1.0);
        assert!(!reached);
        let expected_24_degrees = 24.0_f32.to_radians();
        assert!((heading - expected_24_degrees).abs() < 1.0e-4, "{heading}");
    }

    /// Same literal-not-constant discipline as the test above: `240 deg/s * 0.1s * anispeed 2.0 =
    /// 48 deg`.
    #[test]
    fn step_turn_scales_with_anispeed() {
        let (heading, _) = step_turn(0.0, PI, 0.1, 2.0);
        let expected_48_degrees = 48.0_f32.to_radians();
        assert!((heading - expected_48_degrees).abs() < 1.0e-4, "{heading}");
    }

    #[test]
    fn step_turn_snaps_instantly_under_five_degrees() {
        let target = 0.04; // ~2.3 deg, well under the 5 deg snap threshold
        let (heading, reached) = step_turn(0.0, target, 0.001, 1.0);
        assert!(reached);
        assert_eq!(heading, normalize_angle(target));
    }

    #[test]
    fn step_turn_does_not_snap_at_exactly_six_degrees() {
        let target = 6.0_f32.to_radians();
        let (_, reached) = step_turn(0.0, target, 0.001, 1.0);
        assert!(!reached, "6 degrees is outside the 5 degree snap threshold");
    }

    #[test]
    fn step_turn_picks_the_shorter_arc_both_directions() {
        // Target ahead (positive direction): heading increases.
        let (ahead, _) = step_turn(0.0, FRAC_PI_2, 0.01, 1.0);
        assert!(ahead > 0.0 && ahead < FRAC_PI_2);
        // Target behind (negative direction, the short way): heading decreases (wrapping to near
        // TAU, i.e. just under a full turn, not increasing toward +pi/2 the long way).
        let (behind, _) = step_turn(0.0, -FRAC_PI_2, 0.01, 1.0);
        let expected_short_step = -TURN_RATE_RADIANS_PER_SEC * 0.01;
        assert!(
            (behind - normalize_angle(expected_short_step)).abs() < 1.0e-4,
            "expected the short way (negative direction), got {behind}"
        );
    }

    #[test]
    fn step_turn_wraps_the_short_way_across_the_zero_boundary() {
        // current near 2*pi (just under a full turn), target near 0 -- the short way is FORWARD
        // (increasing, wrapping past TAU back to near 0), not backward across the whole circle.
        let current = TAU - 0.05;
        let target = 0.05;
        let (heading, _) = step_turn(current, target, 0.001, 1.0);
        // The step must move toward target the SHORT way: the new heading, measured as a signed
        // delta from `current`, must be positive and small (not a huge negative jump).
        let delta = signed_delta(current, heading);
        assert!(
            delta > 0.0,
            "expected a forward (short-way) step, got delta {delta}"
        );
        assert!(delta < 0.01, "step too large for one 0.001s tick: {delta}");
    }

    #[test]
    fn step_turn_reached_reports_target_exactly_not_a_clamped_approach() {
        let (heading, reached) = step_turn(0.0, 0.03, 10.0, 1.0);
        assert!(reached);
        assert_eq!(heading, normalize_angle(0.03));
    }

    // -----------------------------------------------------------------------------------------
    // MovingBody -- progression, budget, snapping
    // -----------------------------------------------------------------------------------------

    /// A 5-hex straight line, one world unit apart, starting one unit before hex 0 -- every
    /// midpoint control point lands on a clean half-integer, and pre-aligning `facing` to the
    /// spline's own first-segment heading skips the turning phase entirely, so these tests can
    /// reason about walking progress in isolation.
    fn straight_line_centers() -> (Vec3, [Vec3; 5]) {
        let start = Vec3::new(-1.0, 0.0, 0.0);
        let centers = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        (start, centers)
    }

    fn start_pre_aligned(
        start: Vec3,
        centers: &[Vec3],
        mp: i32,
        mp_per_hex: i32,
        speed: f32,
    ) -> MovingBody {
        start_pre_aligned_with_accounting(start, centers, mp, mp_per_hex, speed, true)
    }

    fn start_pre_aligned_with_accounting(
        start: Vec3,
        centers: &[Vec3],
        mp: i32,
        mp_per_hex: i32,
        speed: f32,
        mp_accounting_enabled: bool,
    ) -> MovingBody {
        let path: Vec<usize> = (0..centers.len()).collect();
        let center_of = |hex: usize| centers[hex].to_array();
        // Every centre lies along +X from `start`, so the first segment's own heading is `+X` --
        // which is a STORED facing of `pi/2`, not `0` (`crate::logic::facing`'s invariant: stored
        // is heading plus a quarter turn). Start already facing that, so these tests never enter
        // the turning phase.
        MovingBody::start(
            start,
            FRAC_PI_2,
            &path,
            center_of,
            mp,
            mp_per_hex,
            false, // not overloaded -- `overloaded_starts_no_walk_at_all` covers the other case
            mp_accounting_enabled,
            true, // the order carries a limiter -- `a_scripted_walk_*` covers the other case
            speed,
            1.0,
        )
        .expect("valid inputs")
    }

    /// Runs a body to a standstill (arrival, or the live balance running out) under a huge `dt`.
    fn walk_to_a_stop(body: &mut MovingBody) {
        for _ in 0..100 {
            if body.is_arrived() {
                return;
            }
            body.advance(0.5);
        }
        panic!("the walk never finished");
    }

    #[test]
    fn a_pre_aligned_body_starts_walking_immediately_not_turning() {
        let (start, centers) = straight_line_centers();
        let body = start_pre_aligned(start, &centers, 100, 4, 2.0);
        assert_eq!(body.progress(), Progress::Walking);
    }

    #[test]
    fn advancing_by_dt_moves_speed_times_dt_of_arc_length_before_the_first_milestone() {
        let (start, centers) = straight_line_centers();
        let mut body = start_pre_aligned(start, &centers, 100, 4, 2.0);
        // First milestone (hex 0's own midpoint control point) sits 1.0 arc-length unit ahead
        // (start=-1, midpoint(start,c0)=-0.5, so 0.5 in) -- well past 0.1*2.0=0.2, so this tick
        // does not cross it.
        body.advance(0.1);
        let moved = body.position().distance(start);
        assert!((moved - 0.2).abs() < 1.0e-4, "moved={moved}");
        assert_eq!(body.hexes_traveled(), 0);
    }

    #[test]
    fn nodes_are_crossed_in_order_and_snapped_to_the_exact_hex_centre() {
        let (start, centers) = straight_line_centers();
        let mut body = start_pre_aligned(start, &centers, 100, 4, 4.0);
        // Speed 4.0, dt 1.0 -> 4.0 arc-length units in one tick, comfortably covering the first
        // couple of milestones (module doc: "берётся максимум продвижения").
        body.advance(1.0);
        assert!(body.hexes_traveled() >= 1);
        // Whatever hex was most recently crossed this tick, the reported position for that first
        // crossing (well before this whole 4.0-unit tick completes past it) must have been exactly
        // that hex's own centre at the instant of crossing -- checked here by re-running with a
        // tick sized to land EXACTLY on the first milestone.
        let mut precise = start_pre_aligned(start, &centers, 100, 4, 4.0);
        // First milestone is at arc length 1.0 (start=-1 -> mid(start,c0)=-0.5 -> that's the
        // MILESTONE for hex 0? No: milestone for hex 0 is the control point *for* hex 0, i.e.
        // mid(c0, c1) is hex 1's own milestone. Hex 0's milestone is control point index 1,
        // mid(start, c0) = -0.5, arc length from start (-1.0) to -0.5 is 0.5.
        let first_milestone = 0.5;
        precise.advance(first_milestone / 4.0);
        assert_eq!(precise.hexes_traveled(), 1);
        assert_eq!(
            precise.position(),
            centers[0],
            "must snap to the EXACT centre, not the midpoint"
        );
    }

    #[test]
    fn the_live_balance_runs_out_mid_route_and_the_body_stops_there_with_the_remainder_intact() {
        // mp=14, mp_per_hex=4: the body enters hex 1 (mp 10), hex 2 (mp 6), hex 3 (mp 2) and is then
        // refused by StepLimitDrv (`2 / 4 == 0`) -- 3 of the 5 hexes, with `14 mod 4 == 2` MP LEFT
        // OVER (`sub_5BBA40`'s own consequence (2): the remainder does not burn, it stays available
        // for a turn or a `use`).
        let (start, centers) = straight_line_centers();
        let mut body = start_pre_aligned(start, &centers, 14, 4, 100.0);
        assert_eq!(
            body.path().len(),
            5,
            "the route is built WHOLE -- the original never truncates it up front (sub_5BBA40)"
        );

        walk_to_a_stop(&mut body);
        assert_eq!(body.hexes_traveled(), 3);
        assert_eq!(
            body.position(),
            centers[2],
            "must stop on the 3rd hex, not the 5th"
        );
        assert_eq!(body.mp_spent(), 12);
        assert_eq!(
            body.mp_remaining(),
            2,
            "`MP mod price` must survive the walk, not be zeroed out by it"
        );
    }

    /// The `sub_5BBA40` order -- deduct for the hex just entered, THEN ask `StepLimitDrv` whether
    /// another one is affordable. With a balance that is an exact multiple of the price, an
    /// implementation that asked one step too early (or too late) lands on 2 or 4 hexes; only the
    /// original's own order gives exactly `mp / price`.
    #[test]
    fn a_balance_that_is_an_exact_multiple_of_the_price_buys_exactly_that_many_hexes() {
        let (start, centers) = straight_line_centers();
        let mut body = start_pre_aligned(start, &centers, 12, 4, 100.0);
        walk_to_a_stop(&mut body);
        assert_eq!(body.hexes_traveled(), 3, "12 / 4 == 3, not 2 and not 4");
        assert_eq!(body.position(), centers[2]);
        assert_eq!(body.mp_remaining(), 0);
    }

    /// `sub_518DF0`'s combat gate, carried through the mover: out of combat NOTHING is deducted, so
    /// `StepLimitDrv`'s `MP / price` never falls to zero and the WHOLE route is walked.
    #[test]
    fn out_of_combat_the_whole_route_is_walked_and_not_one_point_is_spent() {
        let (start, centers) = straight_line_centers();
        let mut body = start_pre_aligned_with_accounting(start, &centers, 14, 4, 100.0, false);
        walk_to_a_stop(&mut body);
        assert_eq!(
            body.hexes_traveled(),
            5,
            "out of combat the affordability question is never asked at all"
        );
        assert_eq!(body.position(), centers[4]);
        assert_eq!(body.mp_remaining(), 14, "the balance must be untouched");
    }

    /// [`MovingBody::affordable_hexes`]'s out-of-combat branch, which a review read as unreachable
    /// by value. It is not: out of combat the mover walks the whole route however small the
    /// balance, so the number a caller REPORTS has to be the whole remainder -- `hex_budget` alone
    /// would under-report it. `14` MP at `4` MP/hex divides to `3`, and this body walks all `5`.
    #[test]
    fn affordable_hexes_is_the_whole_route_out_of_combat_however_small_the_balance() {
        let (start, centers) = straight_line_centers();
        let mut out_of_combat =
            start_pre_aligned_with_accounting(start, &centers, 14, 4, 100.0, false);
        assert_eq!(
            movepoints::hex_budget(14, 4, false),
            3,
            "the arithmetic this branch deliberately does NOT report out of combat"
        );
        assert_eq!(out_of_combat.affordable_hexes(), 5);
        // ...and the walk it predicts is the walk that actually happens.
        walk_to_a_stop(&mut out_of_combat);
        assert_eq!(out_of_combat.hexes_traveled(), 5);
        assert_eq!(
            out_of_combat.affordable_hexes(),
            0,
            "nothing left of the route"
        );

        // The same body IN combat is the case `hex_budget` answers, and the two must differ here
        // or this test would pass on a mover that ignored the mode entirely.
        let in_combat = start_pre_aligned(start, &centers, 14, 4, 100.0);
        assert_eq!(in_combat.affordable_hexes(), 3);
    }

    /// Every hex of a route is billed at the ONE price the mover was constructed with (`sub_5AD870`
    /// writes `mp_per_hex` into `UpdateMPDrv+12` once, when the Drv chain is built).
    ///
    /// **This test cannot prove the SNAPSHOT half on its own**, and does not pretend to: nothing at
    /// this level is able to write `mp_per_hex` after construction, so asserting it still reads `4`
    /// afterwards would only be comparing a constant to itself. The real test for that lives in
    /// `tests/logic_movement.rs`
    /// (`a_gait_change_halfway_through_a_walk_does_not_reprice_the_route_under_way`), where
    /// `GameScene::set_gait` -- live since M5.8 -- genuinely reprices the body mid-route.
    #[test]
    fn every_hex_of_a_route_is_billed_at_the_price_the_mover_was_built_with() {
        let (start, centers) = straight_line_centers();
        let mut body = start_pre_aligned(start, &centers, 100, 4, 100.0);
        assert_eq!(body.mp_per_hex(), 4);
        walk_to_a_stop(&mut body);
        assert_eq!(body.hexes_traveled(), 5);
        assert_eq!(
            body.mp_remaining(),
            100 - 5 * 4,
            "every one of the 5 hexes was billed at the SAME price"
        );
    }

    #[test]
    fn mp_spent_is_proportional_to_hexes_traveled_not_a_flat_one_time_charge() {
        // Mutation coverage for "MP charged once instead of per hex": if `mp_spent` degenerated to
        // a flat `mp_per_hex` regardless of `hexes_traveled`, this would see 4, not 8, after 2
        // hexes.
        let (start, centers) = straight_line_centers();
        // A slow speed and small dt so each tick crosses at most one ~1-unit-spaced milestone --
        // otherwise a single large tick could jump straight past 2 hexes to more.
        let mut body = start_pre_aligned(start, &centers, 100, 4, 4.0);
        for _ in 0..1000 {
            if body.hexes_traveled() >= 2 {
                break;
            }
            body.advance(0.01);
        }
        assert_eq!(body.hexes_traveled(), 2);
        assert_eq!(body.mp_spent(), 8);
    }

    /// `sub_5BB8B0`'s first-step gate: `head->slot2` is asked BEFORE anything is deducted, and a
    /// `0` answer re-attaches the body to the hex it is standing on -- so a body that cannot afford
    /// one hex walks ZERO hexes, never one "free" one. The gate has no combat term of its own
    /// (`sub_581A90`/`sub_5C03E0` never call `sub_5C3800`), so it applies in both modes.
    #[test]
    fn a_balance_that_cannot_pay_for_a_single_hex_starts_no_walk_at_all() {
        let (start, centers) = straight_line_centers();
        let path: Vec<usize> = (0..centers.len()).collect();
        let center_of = |hex: usize| centers[hex].to_array();
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 0, 4, false, true, true, 2.0, 1.0)
                .is_none(),
            "no MP at all"
        );
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 2, 4, false, true, true, 2.0, 1.0)
                .is_none(),
            "2 MP does not buy a 4 MP hex"
        );
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 2, 4, false, false, true, 2.0, 1.0)
                .is_none(),
            "and the gate has no combat term: sub_581A90 refuses out of combat just the same"
        );
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 4, 4, false, true, true, 2.0, 1.0)
                .is_some(),
            "exactly one hex's worth is enough to set off"
        );
    }

    /// The other half of `sub_581A90`: `carried_weight > max_weight` makes the budget `0` before MP
    /// is even divided, so the same first-step gate refuses an overloaded body outright -- with a
    /// balance that would otherwise buy the whole route many times over.
    #[test]
    fn an_overloaded_body_starts_no_walk_at_all_however_much_mp_it_holds() {
        let (start, centers) = straight_line_centers();
        let path: Vec<usize> = (0..centers.len()).collect();
        let center_of = |hex: usize| centers[hex].to_array();
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, true, true, 2.0, 1.0)
                .is_none(),
            "1000 MP at 4 MP/hex, but overloaded"
        );
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, false, true, 2.0, 1.0)
                .is_none(),
            "and out of combat too -- sub_581A90 has no combat gate"
        );
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 1000, 4, false, true, true, 2.0, 1.0)
                .is_some(),
            "the SAME body, not overloaded, walks"
        );
    }

    /// ⭐ **Task D1: an order with no movement-point limiter in its chain is refused by nobody.**
    ///
    /// `PoL::MovePersonAct::start` (`0x633810`) hands `sub_5AD870` the word `0x80020`, which carries
    /// neither `StepLimitDrv` (`0x8`) nor `MPLimitDrv` (`0x4`) nor `UpdateMPDrv` (`0x1`) — see
    /// [`crate::logic::activity::DRV_MOVE_POINT_LIMITERS`] for the `test bl, N` behind each. So a
    /// cutscene walks a body with no points left, an overloaded body, and a whole route none of them
    /// could pay for, taking nothing off the balance on the way.
    ///
    /// Both refusal cases of the two tests above are re-run here with the limiter off, which is the
    /// only difference between them.
    #[test]
    fn a_scripted_walk_carries_no_limiter_and_is_refused_by_nothing() {
        let (start, centers) = straight_line_centers();
        let path: Vec<usize> = (0..centers.len()).collect();
        let center_of = |hex: usize| centers[hex].to_array();
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 0, 4, false, false, false, 2.0, 1.0)
                .is_some(),
            "0 MP: the first-step gate is StepLimitDrv, and the script's word has none"
        );
        assert!(
            MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, false, false, 2.0, 1.0)
                .is_some(),
            "overloaded: the same gate, the same absent decorator"
        );

        // ...and the WHOLE route is walked, with the balance untouched, on a route the body could
        // never afford: 4 MP at 4 MP/hex buys exactly one hex under the player's own word.
        let mut body = MovingBody::start(
            start, 0.0, &path, center_of, 4, 4, false, false, false, 2.0, 1.0,
        )
        .expect("a scripted walk starts");
        for _ in 0..2000 {
            if body.is_arrived() {
                break;
            }
            body.advance(0.05);
        }
        assert!(body.is_arrived(), "the scripted walk must reach its end");
        assert_eq!(
            body.hexes_traveled() as usize,
            path.len(),
            "no limiter means no stopping short"
        );
        assert_eq!(
            body.mp_remaining(),
            4,
            "and no UpdateMPDrv means nothing was ever taken off"
        );
    }

    #[test]
    fn an_empty_path_starts_no_walk_at_all() {
        let center_of = |_hex: usize| [0.0; 3];
        assert!(MovingBody::start(
            Vec3::ZERO,
            0.0,
            &[],
            center_of,
            50,
            4,
            false,
            true,
            true,
            2.0,
            1.0
        )
        .is_none());
    }

    #[test]
    fn a_body_not_already_facing_the_first_step_turns_before_walking() {
        let (start, centers) = straight_line_centers();
        let path: Vec<usize> = (0..centers.len()).collect();
        let center_of = |hex: usize| centers[hex].to_array();
        // A stored facing of `0` looks along `-Y` (`crate::logic::facing`), 90 deg away from the
        // `+X` direction the path actually goes -- so this body must turn before it walks.
        let mut body = MovingBody::start(
            start, 0.0, &path, center_of, 100, 4, false, true, true, 2.0, 1.0,
        )
        .expect("valid inputs");
        assert_eq!(body.progress(), Progress::Turning);
        assert_eq!(
            body.position(),
            start,
            "must not move at all while still turning"
        );
        // Advance long enough (many ticks) to finish the turn, then confirm it actually switches
        // to walking and starts moving.
        for _ in 0..1000 {
            if body.progress() == Progress::Walking {
                break;
            }
            body.advance(0.01);
        }
        assert_eq!(body.progress(), Progress::Walking);
        body.advance(0.1);
        assert!(body.position().distance(start) > 0.0);
    }

    // -----------------------------------------------------------------------------------------
    // The facing convention (`crate::logic::facing`) as this module actually stores it
    // -----------------------------------------------------------------------------------------

    /// A body physically walking along `+X` must store `pi/2`, and [`facing::forward`] of what it
    /// stores must point back along `+X` -- i.e. the angle this module hands to
    /// `skin_pass`/`vision` is `sub_44F260`'s `atan2(dx, -dy)`, not a bare `atan2(dy, dx)`.
    /// **This is the walking-sideways defect's own regression test**
    /// (`docs/bugs/2026-08-04-walking-sideways.md`): before the fix this stored `0`, and the body
    /// was drawn with `RotZ(0)` -- a quarter turn away from where its feet were going.
    #[test]
    fn a_walking_body_stores_its_heading_plus_a_quarter_turn() {
        let (start, centers) = straight_line_centers();
        let mut body = start_pre_aligned(start, &centers, 100, 4, 2.0);
        // Past `s == 0`, so the facing really comes from the spline tangent (`facing_from_spline`)
        // rather than being the pre-aligned starting value handed back unchanged.
        body.advance(0.3);
        assert_eq!(
            body.progress(),
            Progress::Walking,
            "sanity: actually moving"
        );
        assert!(
            signed_delta(body.facing(), FRAC_PI_2).abs() < 1.0e-4,
            "walking +X must store pi/2, got {}",
            body.facing()
        );
        let forward = facing::forward(body.facing());
        assert!(
            (forward - glam::Vec2::new(1.0, 0.0)).length() < 1.0e-4,
            "the stored facing must look back along the direction of travel, got {forward:?}"
        );
    }

    /// The same convention on the OTHER side of the module: the turn-before-walking target
    /// [`MovingBody::start`] computes is in stored units too, so a body that starts out looking
    /// `-Y` (stored `0`) and is sent along `+X` turns through exactly a quarter turn, not a half
    /// one and not none at all.
    #[test]
    fn the_turn_target_is_in_stored_units_too() {
        let (start, centers) = straight_line_centers();
        let path: Vec<usize> = (0..centers.len()).collect();
        let center_of = |hex: usize| centers[hex].to_array();
        let mut body = MovingBody::start(
            start, 0.0, &path, center_of, 100, 4, false, true, true, 2.0, 1.0,
        )
        .expect("valid inputs");
        assert_eq!(body.progress(), Progress::Turning);
        for _ in 0..1000 {
            if body.progress() != Progress::Turning {
                break;
            }
            body.advance(0.01);
        }
        assert!(
            signed_delta(body.facing(), FRAC_PI_2).abs() < 1.0e-4,
            "after turning toward a +X route the stored facing must be pi/2, got {}",
            body.facing()
        );
    }

    // -----------------------------------------------------------------------------------------
    // action_for
    // -----------------------------------------------------------------------------------------

    #[test]
    fn action_for_matches_the_measured_table() {
        assert_eq!(action_for(Progress::Turning, Gait::Walk), Action::Turn);
        assert_eq!(action_for(Progress::Turning, Gait::Run), Action::Turn);
        assert_eq!(action_for(Progress::Walking, Gait::Walk), Action::Walk);
        assert_eq!(action_for(Progress::Walking, Gait::Run), Action::Run);
        assert_eq!(action_for(Progress::Arrived, Gait::Walk), Action::Stay);
        assert_eq!(action_for(Progress::Arrived, Gait::Run), Action::Stay);
    }

    // -----------------------------------------------------------------------------------------
    // walking_clip_pool -- real `species/*.txt` data, same "skip when the corpus is not mounted"
    // convention `level/scene.rs`'s own real-corpus tests use (that module's `game_dir`/`real_level`
    // helpers), rather than hand-building a 4-block/15-row synthetic fixture just to exercise a
    // lookup `crate::model::species::Species::clips` itself already tests exhaustively.
    // -----------------------------------------------------------------------------------------

    fn load_dwarf_species() -> Option<Species> {
        let base = std::env::var_os("KDR_GAME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")
            });
        let path = base.join("Data_unpacked/kdr_scripts/Scripts/species/dwarf.txt");
        let bytes = std::fs::read(&path).ok()?;
        Some(Species::parse("dwarf", &bytes).expect("dwarf.txt must parse"))
    }

    /// `walking_clip_pool` is nothing but [`action_for`] plus [`Species::clips`] -- this pins that
    /// composition against `dwarf.txt`'s own real `Simple Stand:` rows (measured directly: `Walk` =
    /// `dwarf_f_st_walk`, `Turn` = `dwarf_f_st_turn`, `Stay` = the `dwarf_f_st_stay_*` pool),
    /// exactly the three [`Progress`] states a moving body's rig cycles through.
    #[test]
    fn walking_clip_pool_reads_walk_turn_and_stay_off_the_real_simple_stand_block() {
        let Some(species) = load_dwarf_species() else {
            eprintln!("skip: KDR game dir unavailable");
            return;
        };
        let class = WeaponClass::Freehands;
        let stance = Stance::SimpleStand;

        let walking = walking_clip_pool(&species, stance, class, Progress::Walking, Gait::Walk);
        assert_eq!(
            walking,
            species.clips(stance, class, Action::Walk),
            "Progress::Walking + Gait::Walk must read the Walk row"
        );
        assert_eq!(walking, ["dwarf_f_st_walk"]);

        let turning = walking_clip_pool(&species, stance, class, Progress::Turning, Gait::Walk);
        assert_eq!(
            turning,
            species.clips(stance, class, Action::Turn),
            "Progress::Turning must read the Turn row regardless of gait"
        );
        assert_eq!(turning, ["dwarf_f_st_turn"]);

        let arrived = walking_clip_pool(&species, stance, class, Progress::Arrived, Gait::Walk);
        assert_eq!(
            arrived,
            species.clips(stance, class, Action::Stay),
            "Progress::Arrived must read the Stay row"
        );
        assert!(!arrived.is_empty());
    }

    /// The shipped `Sit:` block's own crawl-only quirk (this function's own doc): `Run` and `Walk`
    /// must resolve to the SAME clip list once `stance` is [`Stance::Sit`] -- there is no separate
    /// "crouched run" clip in the data, only `dwarf_f_sit_walk` played either way. Also the mutation
    /// guard for "read `Stance::SimpleStand` no matter what `stance` argument was passed": the Sit
    /// pool must differ from the SimpleStand one measured above.
    #[test]
    fn walking_clip_pool_crouched_run_equals_crouched_walk_on_real_data() {
        let Some(species) = load_dwarf_species() else {
            eprintln!("skip: KDR game dir unavailable");
            return;
        };
        let class = WeaponClass::Freehands;

        let sit_walk =
            walking_clip_pool(&species, Stance::Sit, class, Progress::Walking, Gait::Walk);
        let sit_run = walking_clip_pool(&species, Stance::Sit, class, Progress::Walking, Gait::Run);
        assert_eq!(
            sit_walk, sit_run,
            "Sit's own Run cell must equal its Walk cell on the shipped data"
        );
        assert_eq!(sit_walk, ["dwarf_f_sit_walk"]);

        let stand_walk = walking_clip_pool(
            &species,
            Stance::SimpleStand,
            class,
            Progress::Walking,
            Gait::Walk,
        );
        assert_ne!(
            sit_walk, stand_walk,
            "a mutation that ignored `stance` and always read Simple Stand would make this pass \
             by accident"
        );
    }
}
