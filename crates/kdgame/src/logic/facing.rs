//! The ONE place this port defines what a body's `facing` scalar means. Every other module that
//! turns a facing into a direction (or a direction into a facing) goes through the three functions
//! below -- nobody writes `atan2`/`cos`/`sin` against a facing by hand, and nobody "compensates"
//! for a mismatch locally.
//!
//! # The invariant (disassembled, not inferred)
//!
//! `Person+0x170` (float, radians) does **not** hold the direction a body is looking. It holds that
//! direction rotated by `+pi/2` (counter-clockwise):
//!
//! ```text
//! stored  = atan2(dy, dx) + pi/2   ==  atan2(dx, -dy)
//! forward = (cos(stored - pi/2), sin(stored - pi/2))
//! world matrix = RotZ(stored)
//! ```
//!
//! Equivalently: the model's own local `-Y` axis points forward and its local `+X` axis points to
//! the body's LEFT, and `stored` is the world angle of that local `+X` axis.
//!
//! What proves each half of that:
//!
//! * **`sub_449660`** -- the only routine in the original that COMPUTES a value for
//!   `Person+0x170`. Two others touch the field and neither can introduce a convention: the reset
//!   `sub_436830` writes a literal `0` into `+368` alongside its other field clears, and the copy
//!   constructor `sub_442200` copies `*(a2 + 368)` verbatim along with every other member. Only
//!   `sub_449660` turns an angle into what the field holds. It stores `fmod(angle, 2pi)` and hands
//!   the very same scalar to `sub_4B6840`, which builds `m11=cos(a) m12=sin(a) m21=-sin(a)
//!   m22=cos(a)` -- a PURE `RotZ(stored)`, with no `+-pi/2`, no axis swap and no stray minus. That
//!   matrix goes straight to `SetTransform(D3DTRANSFORMSTATE_WORLD)` (`sub_443EA0` ->
//!   `sub_491D30`). So the renderer consumes `stored` raw: `RotZ(stored)`, which is what
//!   [`crate::model::attachment::object_world`] and [`crate::level::skin_pass`] already do.
//! * **`sub_44F260`** -- what gets WRITTEN while walking a spline. It samples the spline at `s-0.5`
//!   and at `s`, computes `dx`/`dy`, then **negates `dy`** (`xorps xmm4, [0x682330]`, four `-0.0`)
//!   and calls `atan2(y = dx, x = -dy)`, i.e. `atan2(dy, dx) + pi/2`. Read off the instructions at
//!   `0x44F433..0x44F44C`; the argument order of `__libm_sse2_atan2` was confirmed independently on
//!   `powf`. The same `atan2(dx, -dy)` shape appears in `sub_443C20` (steering while walking),
//!   `sub_4506D0` and `sub_527760` ("angle between facing and a vector").
//! * **`sub_5800B0`** -- the visibility cone. It builds its forward vector as
//!   `(cos(stored - pi/2), sin(stored - pi/2))`, i.e. it UNDOES the `+pi/2` before comparing
//!   against a world-space delta. [`forward`] is exactly that.
//! * **`sub_54A140`** -- the spawn-table `direction` tokenizer, see
//!   [`facing_degrees_from_clock_hour`].
//!
//! # "No direction in the data" is the stored facing `0.0`, and that is a real direction
//!
//! `sub_54B1D0`, the arc roller `sub_54A140` feeds, answers a `direction` cell that tokenized to
//! no arc at all with a literal `if (*this == v6) return 0.0;` -- and by then the conversion has
//! ALREADY happened, per token, upstream. `sub_436830` writes the same `0` when it resets a body.
//! So "this body has no direction data" is stored `0.0` radians, i.e. a body **looking along
//! `-Y`**; it is not an unset marker that anything downstream may reinterpret.
//!
//! This is why the clock-hour conversion below belongs at PARSE time and not after the roll: a raw
//! hour of `0` would meet [`facing_degrees_from_clock_hour`]'s own `hour == 0 -> 12` guard, come
//! out as twelve o'clock, and point the body along `+Y` -- exactly 180 degrees wrong, for every
//! carried squad member on every level transition. See
//! [`crate::logic::spawn_runtime::resolve_direction`] and [`crate::logic::squad::land`].
//!
//! In-place turning (`sub_4492B0`'s snap under 5 degrees, `sub_443A50`'s `4.18879 rad/s`
//! interpolation) works entirely in this SAME stored convention and writes through `sub_449660`
//! like everything else -- there is no second convention anywhere in the original, and there must
//! not be one here.
//!
//! # Why this module exists at all
//!
//! Before it did, the convention was stated in three places and disagreed with itself: the spawn
//! path stored `hour * 30` degrees, the movement path stored a bare `atan2(dy, dx)`, and
//! `logic::vision` dropped `sub_5800B0`'s `-pi/2` on purpose to line its cone up with a body that
//! was itself rotated wrongly. The visible result was a body that walked sideways
//! (`docs/bugs/2026-08-04-walking-sideways.md`). A per-consumer compensation is what let that
//! survive to a play-test, so: **the conversion lives here, and only here.**

use glam::{Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;

/// Degrees per clock-face hour on `sub_54A140`'s dial -- see [`facing_degrees_from_clock_hour`].
const CLOCK_HOUR_DEGREES: f32 = 30.0;

/// The clock dial's own offset, in hours: `sub_54A140` converts hour `h` as `-(h + 6) * 30`
/// degrees, i.e. six hours (180 degrees) past the raw hour, negated.
const CLOCK_HOUR_OFFSET: f32 = 6.0;

/// The stored facing (module doc) of a body heading along `delta` -- `atan2(dx, -dy)`, which is
/// `atan2(dy, dx) + pi/2`, exactly what `sub_44F260` computes off two spline samples.
///
/// `delta` is a world-space XY step: only its direction matters, its length is ignored.
///
/// **A zero `delta` is not answerable and this function does not pretend otherwise.** `Vec2::ZERO`
/// gives `atan2(0.0, -0.0)`, which is `pi` (measured, not reasoned about) -- a body pointing along
/// `+X`, which is meaningless rather than merely arbitrary, and `Vec2::new(0.0, -0.0)` would give
/// `0.0` instead. So the contract is: **a caller that can produce a degenerate delta must test for
/// it BEFORE calling and keep the body's previous facing.** That is not a suggestion this module
/// can enforce, so there is exactly one caller that can hit the case and it does exactly that --
/// [`crate::logic::movement::MovingBody`]'s own `heading_towards`, which returns the current facing
/// unchanged when the step is shorter than its epsilon.
#[must_use]
pub fn facing_from_heading(delta: Vec2) -> f32 {
    delta.x.atan2(-delta.y)
}

/// The world-space direction a body with this stored `facing` is looking -- `sub_5800B0`'s own
/// `(cos(facing - pi/2), sin(facing - pi/2))`, the exact inverse of [`facing_from_heading`].
#[must_use]
pub fn forward(facing: f32) -> Vec2 {
    let heading = heading_of(facing);
    Vec2::new(heading.cos(), heading.sin())
}

/// The ordinary `atan2` heading (`0` = `+X`, growing toward `+Y`) a stored `facing` corresponds to
/// -- `facing - pi/2`. Not normalized into any particular range: every consumer feeds it to
/// `cos`/`sin`, which do not care.
#[must_use]
pub fn heading_of(facing: f32) -> f32 {
    facing - FRAC_PI_2
}

/// Was this shot fired at the target's BACK -- the `from_rear` flag
/// [`super::damage::armour_multiplier`] multiplies `rear_amplify` by.
///
/// **Proved by disassembler.** The flag is not computed at the damage site: `sub_584D60`
/// (`EntityDamagerImpDetails::EntityDamagerImp`) asks its damage DRIVER for it through a vtable
/// slot (`v10 = (*(*(this+52) + 8))(driver, target)`), hands the byte down to `sub_584750`, which
/// passes it to `sub_537790` as the argument that routine reads as `LOBYTE(a4) != 0`. That slot is
/// `EntityDamagerImpDetails::UsualHumanDriver`'s vtable `0x694B30` slot 2 = `sub_584B90`, whose
/// 117 bytes disassemble (`tools/pe_disasm.py <kdgame.exe> 0x584B90 0x584C05`) to:
///
/// ```text
/// call 0x5164e0 / call 0x5466c0   ; f = the TARGET's own stored facing
/// fstp  [ebp+8]
/// addss xmm0, [0x689a2c]          ; f += 1.5707963  (pi/2, bytes da 0f c9 3f)
/// call 0x63fcda -> [ebp-4]        ; cosf(f + pi/2)   (callgraph.tsv: __libm_sse2_cosf)
/// call 0x63fce0 -> xmm0           ; sinf(f + pi/2)   (callgraph.tsv: __libm_sse2_sinf)
/// mulss xmm1, [esi+0x0C] * sinf
/// mulss xmm0, [esi+0x08] * cosf
/// addss xmm1, xmm0
/// movss xmm0, [esi+0x10] / mulss xmm0, xmm0   ; + v.z * v.z   -- squared, not scaled
/// addss xmm1, xmm0
/// xorps xmm0, xmm0 / comiss xmm0, xmm1 / seta al              ; return 0.0 > sum
/// ```
///
/// `cos(f + pi/2)`/`sin(f + pi/2)` is exactly `-`[`forward`]`(f)` (the module doc's invariant:
/// [`forward`] is `cos/sin` of `f - pi/2`), so the sum is `-dot(v.xy, forward(f)) + v.z^2` and the
/// predicate is
///
/// ```text
/// from_rear  <=>  dot(v.xy, forward(f)) > v.z * v.z
/// ```
///
/// The `v.z^2` term is the original's own, reproduced rather than dropped: it makes a steep shot
/// need to come from further behind than a level one, and it is what a "clean" 90-degree half-plane
/// test would silently lose. With a level shot (`v.z == 0`) it degenerates to the plain half-plane
/// `dot > 0`, which is why the quirk is invisible on flat ground.
///
/// ⚠️ **What is NOT proved: what `v` is.** It is the three floats at `driver+8`, and the driver's
/// constructor was not recovered (`recon_query grep 694B30` finds no writer; the vtable is written
/// by a thunk or by data). Two readings of it are this port's own:
/// * **Direction, not position.** `v` must point SHOOTER -> TARGET: the predicate fires when `v`
///   agrees with where the target LOOKS, and a shot travelling the same way the target faces is the
///   one that hits its back. The opposite reading (target -> shooter) would apply `rear_amplify` to
///   face-on shots, which is absurd rather than merely unproven.
/// * **Unit length.** The `v.z^2` term only has a scale-free meaning against a normalized `v`; on
///   an unnormalized world-space delta (tens of units) it would swamp the dot product and no shot
///   would ever be rear. So callers pass a normalized direction. If a session finds the writer of
///   `driver+8` and it stores something else, THIS is the assumption to fix -- the predicate itself
///   above is instruction-level and stands.
///
/// A zero `shot_direction` answers `false` (`0.0 > 0.0` is false), which is the same "a degenerate
/// delta is not a direction" contract [`facing_from_heading`] states.
#[must_use]
pub fn is_from_rear(target_facing: f32, shot_direction: Vec3) -> bool {
    let forward = forward(target_facing);
    shot_direction.truncate().dot(forward) > shot_direction.z * shot_direction.z
}

/// A spawn table's `direction` clock-face hour turned into a stored facing, in DEGREES --
/// `sub_54A140`, which converts the number at TOKENIZE time:
///
/// ```c
/// v4 = C; if (C > 12) v4 = C % 12; if (v4 == 0) v4 = 12;
/// *out = -((30 * (v4 + 6)) * 3.1415927 * 0.0055555557);   // 0.0055555557 == 1/180
/// ```
///
/// so `facing_degrees = -(h + 6) * 30`, returned RAW and unwrapped: hour 1 gives `-210`, hour 3
/// gives `-270`, hour 12 gives `-540`. Nothing here folds those into `0..360`, and nothing needs
/// to -- every consumer ends up handing the angle to `cos`/`sin` (or to `RotZ`), which do not care,
/// the original does not wrap it here either (`sub_449660`'s `fmod` happens later, at the setter),
/// and the unwrapped value is what a test can pin the literal arithmetic against.
///
/// Read modulo a full turn it is a perfectly ordinary clock face in WORLD space: `-540 == 180`
/// looks along `+Y` (12 o'clock), `-270 == 90` along `+X` (3 o'clock), hour 6 along `-Y`, hour 9
/// along `-X`. Twelve o'clock is `+Y` and the hand sweeps clockwise.
///
/// The original works in RADIANS here (it multiplies by `pi / 180` on the spot); this returns
/// DEGREES, the unit every `facing_degrees` field downstream of it already carries.
///
/// **This is not `h * 30`**, which is what this port used until
/// `docs/bugs/2026-08-04-walking-sideways.md`: the two differ by `60h + 180`, a mirroring that
/// agrees with the original only at `h == 3` and `h == 9`.
///
/// # Where this is called from matters as much as what it computes
///
/// The original converts each number as `sub_54A140` TOKENIZES it, before `sub_54B1D0` assembles
/// arcs and rolls inside one — so by the time any "no direction in the data" branch can be taken,
/// the value is already a stored angle (module doc's own sentinel section). This port does the
/// same: [`crate::logic::spawn_runtime::parse_direction_arcs`] calls this function on every
/// endpoint it reads, and the arc roll, the empty-cell sentinel and
/// [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`] are all in stored degrees from
/// there on. **Nothing may call this function on a value that already went through it.**
///
/// It was briefly done the other way round (raw hours all the way down, converted at the three
/// `level::scene` spawn sites after the roll). Affine or not, that put the `hour == 0 -> 12` guard
/// BELOW the empty-cell sentinel — which is itself a `0` — and read "no data" as twelve o'clock,
/// 180 degrees wrong on every carried squad member. Converting per endpoint instead costs nothing:
/// the mapping is affine in `h`, so rolling inside a converted arc yields the identical angle off
/// an identical RNG stream (pinned by `spawn_runtime`'s own
/// `converting_before_the_roll_matches_converting_after_it`).
///
/// The `> 12` / `== 0` guards below are the original's own, in its own order, applied per endpoint
/// exactly as it applies them. No shipped table needs them: all 1377 `direction` endpoints in the
/// 31 shipped `Scripts/Spawn/*.txt` files are inside `1..=12`, and none of the 725 data rows
/// leaves the cell empty either (both measured, and gated by `tests/logic_spawn.rs`'s
/// `every_shipped_direction_cell_is_a_nonempty_clock_face_inside_one_to_twelve`). They exist so a
/// modded table cannot walk off into an unmapped angle.
#[must_use]
pub fn facing_degrees_from_clock_hour(hour: f32) -> f32 {
    let mut hour = hour;
    if hour > 12.0 {
        hour %= 12.0;
    }
    if hour == 0.0 {
        hour = 12.0;
    }
    -(hour + CLOCK_HOUR_OFFSET) * CLOCK_HOUR_DEGREES
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{PI, TAU};

    /// `a` and `b` name the same direction on the circle.
    fn same_angle(a: f32, b: f32) -> bool {
        let mut delta = (a - b) % TAU;
        if delta > PI {
            delta -= TAU;
        }
        if delta < -PI {
            delta += TAU;
        }
        delta.abs() < 1.0e-4
    }

    fn assert_forward(facing_degrees: f32, expected: Vec2, what: &str) {
        let got = forward(facing_degrees.to_radians());
        assert!(
            (got - expected).length() < 1.0e-5,
            "{what}: stored facing {facing_degrees} deg must look along {expected:?}, got {got:?}"
        );
    }

    /// The clock face itself, straight off `sub_54A140` read through the module doc's invariant:
    /// 12 o'clock is `+Y` and the hand sweeps CLOCKWISE. Mutating the formula to the port's old
    /// `hour * 30` breaks 12 and 6 (it agrees only at 3 and 9, which is exactly why the defect
    /// survived so long -- so all four quarters are pinned here, not just one).
    #[test]
    fn the_clock_dial_puts_twelve_at_plus_y_and_sweeps_clockwise() {
        assert_forward(
            facing_degrees_from_clock_hour(12.0),
            Vec2::new(0.0, 1.0),
            "12 o'clock",
        );
        assert_forward(
            facing_degrees_from_clock_hour(3.0),
            Vec2::new(1.0, 0.0),
            "3 o'clock",
        );
        assert_forward(
            facing_degrees_from_clock_hour(6.0),
            Vec2::new(0.0, -1.0),
            "6 o'clock",
        );
        assert_forward(
            facing_degrees_from_clock_hour(9.0),
            Vec2::new(-1.0, 0.0),
            "9 o'clock",
        );
    }

    /// The literal arithmetic of `sub_54A140`, independent of the geometric reading above: a
    /// mutation that flipped the sign, or dropped the `+6`, would still be caught here even if
    /// somebody "fixed" [`forward`] to match it.
    #[test]
    fn clock_hour_is_minus_hour_plus_six_times_thirty_degrees() {
        assert!((facing_degrees_from_clock_hour(1.0) - -210.0).abs() < 1.0e-4);
        assert!((facing_degrees_from_clock_hour(12.0) - -540.0).abs() < 1.0e-4);
        assert!(
            (facing_degrees_from_clock_hour(3.0) - -270.0).abs() < 1.0e-4,
            "3 o'clock is -270 deg == +90 deg, the one place the old `hour * 30` agreed"
        );
    }

    /// `sub_54A140`'s own two guards, in its own order. Not exercised by any shipped table (every
    /// one of the 1377 endpoints is `1..=12`, and no shipped row leaves the cell empty either --
    /// `tests/logic_spawn.rs` gates both) -- this pins the modded-table path.
    ///
    /// Note what the `0 -> 12` guard means for a caller: hour `0` is NOT a way to say "no
    /// direction". "No direction" is the stored facing `0.0` and never reaches this function at
    /// all — see the module doc's own sentinel section.
    #[test]
    fn hours_above_twelve_wrap_and_zero_reads_as_twelve() {
        assert!(
            (facing_degrees_from_clock_hour(0.0) - facing_degrees_from_clock_hour(12.0)).abs()
                < 1.0e-4
        );
        assert!(
            (facing_degrees_from_clock_hour(15.0) - facing_degrees_from_clock_hour(3.0)).abs()
                < 1.0e-4
        );
        assert!(
            (facing_degrees_from_clock_hour(24.0) - facing_degrees_from_clock_hour(12.0)).abs()
                < 1.0e-4,
            "24 wraps to 0, which then reads as 12"
        );
    }

    /// The invariant itself: stored is heading + 90 degrees, so a body walking along `+X` stores
    /// `pi/2`. Catches the pre-fix `delta.y.atan2(delta.x)` (which stored `0` here).
    #[test]
    fn a_step_along_plus_x_stores_ninety_degrees() {
        let stored = facing_from_heading(Vec2::new(1.0, 0.0));
        assert!(
            same_angle(stored, FRAC_PI_2),
            "walking +X must store pi/2, got {stored}"
        );
        assert_forward(stored.to_degrees(), Vec2::new(1.0, 0.0), "walking +X");
    }

    /// The other three quarters, so a mutation to the SIGN of the shift (`-pi/2` for `+pi/2`,
    /// which agrees at neither) cannot slip through on a single sample.
    #[test]
    fn every_axis_step_stores_its_heading_plus_ninety_degrees() {
        for (delta, heading_degrees) in [
            (Vec2::new(1.0, 0.0), 0.0f32),
            (Vec2::new(0.0, 1.0), 90.0),
            (Vec2::new(-1.0, 0.0), 180.0),
            (Vec2::new(0.0, -1.0), 270.0),
        ] {
            let stored = facing_from_heading(delta);
            assert!(
                same_angle(stored, (heading_degrees + 90.0).to_radians()),
                "step {delta:?} (heading {heading_degrees} deg) must store {} deg, got {} deg",
                heading_degrees + 90.0,
                stored.to_degrees()
            );
        }
    }

    /// [`forward`] and [`facing_from_heading`] are exact inverses -- the property that makes it
    /// safe for a consumer to reach for either without thinking about which way the `pi/2` goes.
    #[test]
    fn forward_and_facing_from_heading_round_trip() {
        let mut degrees = -720.0f32;
        while degrees <= 720.0 {
            let facing = degrees.to_radians();
            let round_tripped = facing_from_heading(forward(facing));
            assert!(
                same_angle(facing, round_tripped),
                "{degrees} deg round-tripped to {} deg",
                round_tripped.to_degrees()
            );
            degrees += 7.5;
        }
    }

    /// `heading_of` is the scalar half of [`forward`], pinned against LITERAL headings rather than
    /// against [`forward`] itself.
    ///
    /// It used to be checked as `same_angle(heading_of(f), forward(f).y.atan2(forward(f).x))`,
    /// which is a tautology: [`forward`] is *defined* as `(cos, sin)` of `heading_of`, so the two
    /// sides come from one expression and agree no matter what that expression is. Mutating
    /// `heading_of` to `facing + FRAC_PI_2` left that version green. These literals do not: a
    /// stored facing of `0` looks along `-Y`, whose heading is `-90` degrees, and a sign flip
    /// lands on `+90` instead.
    #[test]
    fn heading_of_is_a_quarter_turn_behind_the_stored_facing() {
        for (facing_degrees, heading_degrees) in [
            (0.0f32, -90.0f32),
            (90.0, 0.0),
            (180.0, 90.0),
            (270.0, 180.0),
            (-540.0, 90.0),
            (-210.0, -300.0),
        ] {
            let facing = facing_degrees.to_radians();
            assert!(
                same_angle(heading_of(facing), heading_degrees.to_radians()),
                "stored {facing_degrees} deg must have heading {heading_degrees} deg, got {} deg",
                heading_of(facing).to_degrees()
            );
            // ... and `forward` really is `(cos, sin)` of that literal heading, so the two halves
            // of the convention cannot drift apart without one of these two assertions firing.
            let expected = Vec2::new(
                heading_degrees.to_radians().cos(),
                heading_degrees.to_radians().sin(),
            );
            assert!(
                (forward(facing) - expected).length() < 1.0e-5,
                "stored {facing_degrees} deg must look along {expected:?}, got {:?}",
                forward(facing)
            );
        }
    }

    /// The "no direction in the data" sentinel, at the level of this module's own contract: the
    /// stored facing `0.0` looks along `-Y`, and is a genuine direction rather than an unset
    /// marker. `crate::logic::spawn_runtime` and `crate::logic::squad` both depend on this exact
    /// value; the module doc's sentinel section says why.
    #[test]
    fn the_stored_zero_facing_looks_along_minus_y() {
        assert_forward(0.0, Vec2::new(0.0, -1.0), "the no-data sentinel");
        assert!(
            (facing_degrees_from_clock_hour(0.0) - 0.0).abs() > 1.0,
            "a raw clock hour of 0 is NOT the sentinel -- it reads as twelve o'clock ({}), which \
             is exactly the 180-degree confusion this module exists to prevent",
            facing_degrees_from_clock_hour(0.0)
        );
    }

    /// [`is_from_rear`] on the sentinel facing, whose forward is `-Y` (pinned by the test above,
    /// independently of this one). A shot travelling along `-Y` catches that body from behind; the
    /// same shot travelling along `+Y` walks into its face.
    ///
    /// Both signs are asserted because a mutation that dropped the `- pi/2` (or added it twice)
    /// flips exactly one of them, and a test that only checked "rear is true somewhere" would pass
    /// on a predicate that called EVERY direction rear.
    #[test]
    fn a_shot_travelling_the_way_the_target_looks_is_from_behind_it() {
        assert!(
            is_from_rear(0.0, Vec3::new(0.0, -1.0, 0.0)),
            "the sentinel body looks along -Y, so a shot flying along -Y hits its back"
        );
        assert!(
            !is_from_rear(0.0, Vec3::new(0.0, 1.0, 0.0)),
            "the same body shot from in front, flying along +Y"
        );
        // Twelve o'clock looks along +Y (`the_clock_dial_...` pins that separately), so the whole
        // pair swaps -- this catches a predicate that ignored `target_facing` altogether.
        let noon = facing_degrees_from_clock_hour(12.0).to_radians();
        assert!(is_from_rear(noon, Vec3::new(0.0, 1.0, 0.0)));
        assert!(!is_from_rear(noon, Vec3::new(0.0, -1.0, 0.0)));
    }

    /// `sub_584B90`'s own boundary: the comparison is `dot > z*z`, STRICTLY, so a shot exactly on
    /// the line is NOT from the rear. Values chosen to be exact in binary floating point, so the
    /// tie is a real tie rather than a rounding accident.
    #[test]
    fn the_rear_test_is_strict_and_a_perpendicular_shot_is_not_rear() {
        // Perpendicular to the sentinel's -Y forward: dot == 0, z == 0, so `0 > 0` is false.
        assert!(!is_from_rear(0.0, Vec3::new(1.0, 0.0, 0.0)));
        // dot == 0.25 exactly, z*z == 0.25 exactly -- the tie.
        assert!(!is_from_rear(0.0, Vec3::new(0.0, -0.25, 0.5)));
        // One step past it on the same z.
        assert!(is_from_rear(0.0, Vec3::new(0.0, -0.26, 0.5)));
    }

    /// The `+ v.z * v.z` term of `sub_584B90`, isolated: two UNIT directions that are both behind
    /// the target horizontally, differing only in how steep they are. The shallow one is rear, the
    /// steep one is not -- a port that dropped the term (a plain `dot > 0` half-plane) would call
    /// both of them rear and fail the second assertion.
    #[test]
    fn a_steep_enough_shot_stops_counting_as_rear_even_from_directly_behind() {
        let shallow = Vec3::new(0.0, -0.8, 0.6); // dot 0.8 > z*z 0.36
        let steep = Vec3::new(0.0, -0.6, 0.8); // dot 0.6 < z*z 0.64
        assert!(
            (shallow.length() - 1.0).abs() < 1.0e-6,
            "must be a unit direction"
        );
        assert!(
            (steep.length() - 1.0).abs() < 1.0e-6,
            "must be a unit direction"
        );
        assert!(is_from_rear(0.0, shallow));
        assert!(
            !is_from_rear(0.0, steep),
            "the z^2 term outweighs the dot product here -- this is the original's own quirk, not \
             a rounding artefact"
        );
    }
}
