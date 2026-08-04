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
//! * **`sub_449660`** -- the SINGLE setter of `Person+0x170`. It stores `fmod(angle, 2pi)` and hands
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

use glam::Vec2;
use std::f32::consts::FRAC_PI_2;

/// Degrees per clock-face hour on `sub_54A140`'s dial -- see [`facing_degrees_from_clock_hour`].
const CLOCK_HOUR_DEGREES: f32 = 30.0;

/// The clock dial's own offset, in hours: `sub_54A140` converts hour `h` as `-(h + 6) * 30`
/// degrees, i.e. six hours (180 degrees) past the raw hour, negated.
const CLOCK_HOUR_OFFSET: f32 = 6.0;

/// The stored facing (module doc) of a body heading along `delta` -- `atan2(dx, -dy)`, which is
/// `atan2(dy, dx) + pi/2`, exactly what `sub_44F260` computes off two spline samples.
///
/// `delta` is a world-space XY step (its length is irrelevant, only its direction). A zero `delta`
/// yields `0.0` (`f32::atan2(0.0, -0.0)` is `pi`, actually -- so callers with a possibly-degenerate
/// delta must check for it themselves and keep their previous facing; [`crate::logic::movement`]'s
/// own `heading_towards` is the one caller that needs to and does).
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

/// A spawn table's `direction` clock-face hour turned into a stored facing, in DEGREES --
/// `sub_54A140`, which converts the number at TOKENIZE time:
///
/// ```c
/// v4 = C; if (C > 12) v4 = C % 12; if (v4 == 0) v4 = 12;
/// *out = -((30 * (v4 + 6)) * 3.1415927 * 0.0055555557);   // 0.0055555557 == 1/180
/// ```
///
/// so `facing_degrees = -(h + 6) * 30`. Checked against the module doc's invariant, this is a
/// perfectly ordinary clock face read in WORLD space: hour 12 stores `180` and therefore looks
/// along `+Y`; hour 3 stores `90` and looks along `+X`; hour 6 looks along `-Y`; hour 9 along
/// `-X`. Twelve o'clock is `+Y` and the hand sweeps clockwise.
///
/// **This is not `h * 30`**, which is what this port used until
/// `docs/bugs/2026-08-04-walking-sideways.md`: the two differ by `60h + 180`, a mirroring that
/// agrees with the original only at `h == 3` and `h == 9`.
///
/// One deliberate difference in WHERE the normalization happens: the original normalizes each
/// hour as it tokenizes it, before `sub_54B1D0` builds arcs and rolls inside one, while this port
/// keeps raw hours all the way through [`crate::logic::spawn_runtime::resolve_direction`] and
/// converts here, after the roll. Because the mapping is affine in `h`, interpolating hours and
/// then converting is identical to converting and then interpolating; the ONLY observable gap
/// would be an arc endpoint outside `1..=12`, and every one of the 1377 `direction` endpoints in
/// the 31 shipped `Scripts/Spawn/*.txt` files is inside it (measured). The `> 12` / `== 0`
/// normalization is reproduced anyway, so a modded table cannot walk off into an unmapped angle.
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
    /// endpoint is `1..=12`) -- this pins the modded-table path.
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

    /// `heading_of` is the scalar half of [`forward`] -- pinned separately so a consumer using the
    /// angle rather than the vector cannot drift away from it.
    #[test]
    fn heading_of_is_the_angle_forward_points_along() {
        for degrees in [-180.0f32, -37.0, 0.0, 15.0, 90.0, 271.0] {
            let facing = degrees.to_radians();
            let direction = forward(facing);
            assert!(
                same_angle(heading_of(facing), direction.y.atan2(direction.x)),
                "heading_of and forward disagree at {degrees} deg"
            );
        }
    }
}
