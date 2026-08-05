//! M6.6: throwing a grenade -- how far a body can throw it, how wide the throw scatters, and how
//! likely it is to land where it was aimed.
//!
//! Three functions in the original, each one line of arithmetic over `Scripts/pol/unit_inv.txt`
//! constants that [`UnitInv`] already carries:
//!
//! | original     | this module                | what it answers                    |
//! |--------------|----------------------------|------------------------------------|
//! | `sub_5273C0` | [`scatter_radius`]         | how far off the aim point it lands |
//! | `sub_527310` | [`throw_accuracy_percent`] | the hit chance, `0..=100`          |
//! | `sub_527CC0` | [`max_throw_distance`]     | the longest throw this body has    |
//!
//! # The scatter radius, and the one comment in this file that turned out honest
//!
//! ```text
//! r = (GTF1 - (dexterity - GTF3) * GTF2) * distance / GTF4
//! r = clamp(r, 0, 1e10)
//! ```
//!
//! That is the shipped comment's own formula, term for term (`r = (GTF1 − GTF2·(ловкость −
//! GTF3))·дист/GTF4`), and this time the comment is RIGHT -- disassembled at
//! `0x5273C0..0x527432`, where `GTF1..4` are the globals `0x703F28`, `0x703F2C`, `0x703F30`,
//! `0x703F34` the `unit_inv.txt` loader writes. Shipped values: `7 / 0.07 / 10 / 10`. At the
//! shipped numbers a dexterity ABOVE `110` would make the bracket negative -- the clamp's lower
//! arm -- and no shipped body comes near that, so the clamp is dead in practice and modelled only
//! because the original has it.
//!
//! # The accuracy comment is NOT honest, and this is the second lie in this file
//!
//! The shipped comment says `точность броска гранаты равна GAF / dist`. `sub_527310` divides `GAF`
//! by the **scatter radius**, not by the distance:
//!
//! ```text
//! accuracy = clamp(trunc(ceil(GAF / r)), 0, 100)      // r is scatter_radius, not distance
//! ```
//!
//! Both are proportional to `1/distance`, so the comment is right in SHAPE, which is exactly why it
//! is easy to believe -- but it drops the dexterity term and the `GTF4` scaling entirely. At the
//! shipped constants the real accuracy is `GAF * GTF4 / ((GTF1 - (dex - GTF3) * GTF2) * dist)`,
//! i.e. `900 / ((7 - 0.07*(dex - 10)) * dist)`, so a dexterous thrower is MORE accurate at the same
//! range -- something the comment's formula cannot express at all.
//! [`the_accuracy_comment_disagrees_with_the_code`] computes both and fails if they ever agree.
//!
//! This is the same trap `super::accuracy`'s module doc documents for the shooting formula: two of
//! the formulas written into `unit_inv.txt` by the original developers do not match the code that
//! reads them. Treat every remaining comment in that file as a lead, not as a fact.
//!
//! ## Rounding, and the divide-by-zero the original walks into
//!
//! `ceil` is a real `ceil` (an IAT call to the CRT at `0x6812B8`, on a `double`), so accuracy
//! rounds UP; the `int` conversion afterwards is `cvttss2si`, truncation toward zero, which on an
//! already-integral value changes nothing. The clamp is `test eax,eax / jns` for the floor and
//! `cmp eax,100 / cmovg` for the ceiling.
//!
//! A scatter radius of exactly zero -- which the clamp's lower arm produces from any non-positive
//! bracket, and which `distance == 0` produces directly -- makes `GAF / r` infinite. `cvttss2si` of
//! an infinity is the x86 "integer indefinite" value `0x80000000`, which is NEGATIVE, so the floor
//! clamp catches it and the answer is **`0`, not `100`**. A perfectly-placed throw scores zero.
//! That is the original's arithmetic, not a hole in this port ([`a_zero_radius_scores_zero`]), and
//! it is reachable in play by aiming at the hex you are standing on.
//!
//! # The maximum throw
//!
//! ```text
//! max_distance = strength / GDF          // GDF = grenade_distance_factor = 3.3
//! ```
//!
//! Unclamped, and matching its comment. Strength here is the original's `sub_516760`, which is
//! `pool[+11] + pool[+21]` -- a base plus a modifier -- while the dexterity the scatter reads
//! (`sub_581860`) is the bare `pool[+13]` with no modifier at all. This module takes both as plain
//! numbers, the way [`super::accuracy`] takes the shooter's stats, so which pool word feeds them is
//! the caller's problem and not a fact this module can get wrong.
//!
//! # What this module does NOT do
//!
//! No trajectory. `grenade_max_bounce` ([`UnitInv::grenade_max_bounce`], shipped `1`) is consumed by
//! `sub_40DA40`, the parabola-and-bounce builder behind `TracerParabolaModel` -- a geometry routine
//! about where the projectile visibly travels, not about the outcome. Nothing here decides WHETHER a
//! throw hits either: [`throw_accuracy_percent`] is the percentage, and the roll against it belongs
//! to whichever caller owns the RNG stream.
//!
//! No damage. `grenades.txt` carries `basic_dmg`/`additional_dmg` and their types (note the
//! abbreviated column names -- they are not `basic_damage`), which go through the ordinary
//! [`super::damage`] pipeline. The blast RADIUS is a different matter: `grenades.txt` has no
//! `damage_radius` column at all, and what stands in for it is UNRESOLVED -- see recon note
//! `0x584D60`.

use super::unit_inv::UnitInv;

/// The upper arm of the clamp both `sub_5273C0` and `sub_527310` apply to the scatter radius --
/// `1e10`, read from VA `0x683360` and also present as the immediate `0x501502F9` the early-out
/// returns.
pub const RADIUS_CEILING: f32 = 1.0e10;

/// The accuracy clamp's upper arm: `cmp eax, 100 / cmovg`.
pub const ACCURACY_MAX: i32 = 100;

/// `sub_5273C0`: how far from the aim point a thrown grenade may land.
///
/// `dexterity` is the thrower's stat as an integer (the original converts it with `cvtdq2ps` before
/// the arithmetic, so it enters the formula exactly); `distance` is to the aim point, in world
/// units. Clamped into `0..=`[`RADIUS_CEILING`] -- see the module doc for why the lower arm is
/// unreachable at the shipped constants.
#[must_use]
pub fn scatter_radius(inv: &UnitInv, dexterity: i32, distance: f32) -> f32 {
    let radius = (inv.grenade_throw_factor1
        - (dexterity as f32 - inv.grenade_throw_factor3) * inv.grenade_throw_factor2)
        * distance
        / inv.grenade_throw_factor4;
    if radius < 0.0 {
        return 0.0;
    }
    if radius > RADIUS_CEILING {
        return RADIUS_CEILING;
    }
    radius
}

/// `sub_527310`: the chance a throw lands where it was aimed, as a whole percentage in
/// `0..=`[`ACCURACY_MAX`].
///
/// `GAF` divided by the SCATTER RADIUS, not by the distance -- the shipped comment is wrong, see the
/// module doc. Rounds UP, then clamps. A zero radius answers `0`, which is the original's own
/// arithmetic and deliberately reproduced.
#[must_use]
pub fn throw_accuracy_percent(inv: &UnitInv, dexterity: i32, distance: f32) -> i32 {
    let radius = scatter_radius(inv, dexterity, distance);
    let raw = (inv.grenade_accuracy_factor / radius).ceil();
    // `cvttss2si` of a non-finite value is `0x80000000`, i.e. `i32::MIN` -- negative, so the floor
    // clamp below turns it into zero. Rust's own `as` cast saturates instead, which would answer
    // `i32::MAX` for the same input and clamp to 100: the opposite outcome. The explicit non-finite
    // branch is what keeps this on the original's side of that difference.
    let truncated = if raw.is_finite() {
        raw as i32
    } else {
        i32::MIN
    };
    truncated.clamp(0, ACCURACY_MAX)
}

/// `sub_527CC0`: the longest distance this body can throw at all, `strength / GDF`. Unclamped.
#[must_use]
pub fn max_throw_distance(inv: &UnitInv, strength: i32) -> f32 {
    strength as f32 / inv.grenade_distance_factor
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped constants, spelled out the way [`super::super::accuracy`]'s own tests spell them
    /// -- the file itself is checked by the real-data gate in `tests/logic_movepoints.rs`, so these
    /// unit tests stay independent of the game directory.
    fn shipped() -> UnitInv {
        UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
        }
    }

    /// The radius, computed by hand off the shipped constants at a dexterity in the middle of the
    /// human range: `(7 - (30 - 10) * 0.07) * 6 / 10 = 3.36`.
    #[test]
    fn the_scatter_radius_matches_the_hand_computed_value() {
        let inv = shipped();
        let radius = scatter_radius(&inv, 30, 6.0);
        assert!((radius - 3.36).abs() < 1e-5, "expected 3.36, got {radius}");
    }

    /// The radius grows in proportion to the distance and shrinks as dexterity rises -- both terms
    /// pinned separately, so a mutation that drops either one is caught.
    #[test]
    fn the_radius_grows_with_distance_and_falls_with_dexterity() {
        let inv = shipped();
        let near = scatter_radius(&inv, 30, 3.0);
        let far = scatter_radius(&inv, 30, 6.0);
        assert!((far - near * 2.0).abs() < 1e-5, "{far} vs {near}");

        let clumsy = scatter_radius(&inv, 10, 6.0);
        let deft = scatter_radius(&inv, 60, 6.0);
        assert!(deft < clumsy, "{deft} should beat {clumsy}");
    }

    /// The lower clamp: a bracket that goes negative answers zero rather than a negative radius.
    /// Unreachable at the shipped constants (it needs dexterity past 110), so it is exercised on a
    /// deliberately doctored copy.
    #[test]
    fn a_negative_bracket_clamps_to_zero() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 200, 6.0), 0.0);
        // ...and stays zero rather than turning back positive further out.
        assert_eq!(scatter_radius(&inv, 200, 100.0), 0.0);
    }

    /// The upper clamp, at a distance no level is anywhere near.
    #[test]
    fn an_enormous_distance_clamps_to_the_ceiling() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 1e12), RADIUS_CEILING);
    }

    /// Zero distance is zero radius -- the aim point is where you stand.
    #[test]
    fn zero_distance_is_zero_radius() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 0.0), 0.0);
    }

    /// Accuracy off the hand-computed radius: `ceil(90 / 3.36) = ceil(26.79) = 27`.
    #[test]
    fn accuracy_is_the_factor_over_the_radius_rounded_up() {
        let inv = shipped();
        assert_eq!(throw_accuracy_percent(&inv, 30, 6.0), 27);
    }

    /// Rounding is UP, not to nearest and not truncating: at a radius that divides `90` into a value
    /// just past an integer the answer is the next integer up.
    #[test]
    fn accuracy_rounds_up_rather_than_truncating() {
        let inv = shipped();
        // (7 - (30-10)*0.07) * 5 / 10 = 2.8; 90 / 2.8 = 32.142..., which truncates to 32.
        let radius = scatter_radius(&inv, 30, 5.0);
        assert!((radius - 2.8).abs() < 1e-5, "{radius}");
        assert_eq!(throw_accuracy_percent(&inv, 30, 5.0), 33);
    }

    /// The upper clamp: a close throw would score far past 100 and is cut to 100.
    #[test]
    fn a_close_throw_clamps_at_a_hundred() {
        let inv = shipped();
        assert_eq!(throw_accuracy_percent(&inv, 30, 0.5), ACCURACY_MAX);
    }

    /// A zero radius divides by zero and the original's `cvttss2si` turns the infinity NEGATIVE, so
    /// the floor clamp answers zero. Reproduced deliberately -- see the module doc.
    #[test]
    fn a_zero_radius_scores_zero() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 0.0), 0.0);
        assert_eq!(throw_accuracy_percent(&inv, 30, 0.0), 0);
        // The same hole from the other side: a clamped-to-zero bracket.
        assert_eq!(throw_accuracy_percent(&inv, 200, 6.0), 0);
    }

    /// Accuracy falls off with range and rises with dexterity.
    #[test]
    fn accuracy_falls_with_range_and_rises_with_dexterity() {
        let inv = shipped();
        assert!(throw_accuracy_percent(&inv, 30, 8.0) < throw_accuracy_percent(&inv, 30, 4.0));
        assert!(throw_accuracy_percent(&inv, 60, 8.0) > throw_accuracy_percent(&inv, 10, 8.0));
    }

    /// The shipped comment's formula (`GAF / distance`) and the code's (`GAF / radius`) must NOT
    /// agree -- if a future edit ever makes them agree, the module doc's central claim is wrong and
    /// this test says so. See [`super::accuracy`]'s equivalent guard for the shooting formula.
    #[test]
    fn the_accuracy_comment_disagrees_with_the_code() {
        let inv = shipped();
        for dexterity in [10, 30, 60] {
            for distance in [2.0f32, 4.0, 6.0, 8.0] {
                let from_the_comment = (inv.grenade_accuracy_factor / distance).ceil() as i32;
                let from_the_code = throw_accuracy_percent(&inv, dexterity, distance);
                assert_ne!(
                    from_the_comment.clamp(0, ACCURACY_MAX),
                    from_the_code,
                    "dexterity {dexterity}, distance {distance}"
                );
            }
        }
    }

    /// The maximum throw, hand-computed: `30 / 3.3 = 9.09...`.
    #[test]
    fn the_max_throw_is_strength_over_the_distance_factor() {
        let inv = shipped();
        let reach = max_throw_distance(&inv, 30);
        assert!((reach - 30.0 / 3.3).abs() < 1e-5, "{reach}");
        assert!(max_throw_distance(&inv, 60) > reach);
        assert_eq!(max_throw_distance(&inv, 0), 0.0);
    }

    /// Every shipped grenade's own `range` column sits inside what an ordinary body can throw, so
    /// the two numbers are at least consistent -- a sanity check on the reading of `GDF`, not a
    /// claim about what `range` means (see the module doc).
    #[test]
    fn a_typical_body_can_out_throw_every_shipped_grenade_range() {
        let inv = shipped();
        let reach = max_throw_distance(&inv, 30);
        for range in [4.0f32, 5.0, 6.0, 7.0] {
            assert!(range <= reach, "range {range} beyond reach {reach}");
        }
    }
}
