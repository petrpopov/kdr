//! M6.4: how likely a shot is to land -- `sub_527930`, the original's shot-accuracy calculation.
//!
//! # The function this reproduces was mis-filed until 2026-08-05
//!
//! `sub_527930` was on record in this project as "one of the seven readers of the stance field",
//! surveyed when stances were done. It is in fact the WHOLE accuracy calculation; the stance read
//! is one of its modifier branches (recon note `0x527930`). Every constant it uses comes from
//! `Scripts/pol/unit_inv.txt` and is already typed on [`UnitInv`].
//!
//! # The data comment and the code DISAGREE -- this follows the code
//!
//! `unit_inv.txt`'s own third column documents the formula, and this port very nearly took it at
//! face value. It is wrong, in one bracket:
//!
//! ```text
//! comment:  ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP) * (AWV - weapon_accuracy/AWF)
//! code:     ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP  *  (AWV - weapon_accuracy/AWF))
//! ```
//!
//! Read the registers (`0x527BB4`..`0x527BD1`): `xmm0` becomes `AAF*fall_off*(dist*ADF)^ADP`, then
//! `xmm0 *= (AWV - weapon_accuracy/AWF)`, and only THEN is `xmm1` reloaded from `[ebp+0x10]` -- which
//! holds `AUF*unit_accuracy`, stored back at `0x527B89` -- and the product subtracted from it, before
//! a single `ACF` multiply. Nothing multiplies the bracket a second time.
//!
//! The difference is not cosmetic. At the shipped `basic_accuracy` of `70` the weapon term is
//! `1.01 - 0.70 = 0.31`, so the comment's reading would scale the SHOOTER'S OWN accuracy down to
//! under a third as well. What the code means instead is that a more accurate weapon **damps the
//! range penalty** -- it never touches the marksman's own contribution.
//!
//! # Hex-Rays lied here too (the fifth time on this binary)
//!
//! The decompiler prints the power call as `powf(a2, v32[0])`, attributing the exponent to a reused
//! stack slot. The disassembly loads it straight from the `accuracy_distance_power` global one
//! instruction before the call. A port written from the pseudocode would have raised distance to
//! whatever junk that slot held, and the error would have been invisible -- wrong accuracy at every
//! range, with no crash to point at it.
//!
//! # What this module does NOT reproduce
//!
//! `accuracy_min_scatter`/`accuracy_max_scatter` gate the whole calculation in the original: they
//! are NOT percentages but DISTANCE thresholds compared against a cone radius, and around them sits
//! a block of geometry (`0x527939`..`0x527B40`) this port has not read instruction by instruction.
//! The reading recon offered -- return `100` outright inside the inner radius, interpolate toward
//! `100` between the two, use the raw formula beyond the outer one -- is plausible and matches where
//! the constants are loaded, but "plausible" is exactly the standard this project keeps getting
//! burned by, and the same recon round's headline claim about the formula turned out to be wrong.
//!
//! So [`shot_accuracy_percent`] is the formula and its two modifiers, which ARE verified line by
//! line, and the cone gate is left for a session that reads that block. A caller wiring up real
//! shooting needs to know it is missing; hiding it behind a guess would be worse.

use super::unit_inv::UnitInv;

/// Which of the three fire modes a shot is taken in -- `sub_516640` returns exactly `0`/`1`/`2` and
/// `sub_527930` branches on it (recon note `0x527930`). The names are the original's own
/// (`Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireMode {
    /// `0` -- aimed fire. The ONLY mode with no accuracy divisor at all.
    Aimed,
    /// `1` -- divided by `snapshot_accuracy_factor`.
    Snapshot,
    /// `2` -- divided by `autoshot_accuracy_factor`.
    Autoshot,
}

impl FireMode {
    /// The code `sub_516640` returns for this mode.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            FireMode::Aimed => 0,
            FireMode::Snapshot => 1,
            FireMode::Autoshot => 2,
        }
    }
}

/// Everything `sub_527930` reads that is NOT one of the `unit_inv.txt` constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotInputs {
    /// The shooter's own `accuracy` stat, straight off its `people.txt` row.
    pub unit_accuracy: f32,
    /// The weapon's `basic_accuracy`, in the units the table authors it in: `70%` is `70.0`, NOT
    /// `0.7`. The division by 100 is the formula's own `AWF` term and happens exactly once, inside
    /// [`shot_accuracy_percent`] -- see the module doc.
    pub weapon_accuracy: f32,
    /// The `fall_off` term of the formula, at `[ebp-0xC]` in the original.
    ///
    /// **Its source is UNRESOLVED.** Recon confirmed how it is USED (it multiplies `AAF` and the
    /// distance power) but not which table column or runtime value feeds it -- `ammunition.txt`'s
    /// `falloff_level`/`damage_falloff` are damage-side columns, and `unit_inv.txt`'s own
    /// `accuracy_fall_factor` is documented against a different formula (accuracy lost while
    /// running). A caller must supply it deliberately rather than assume.
    pub falloff: f32,
    /// Distance from shooter to aim point, in world units.
    pub distance: f32,
    /// Whether the shooter is sitting -- the original tests the stance field `+0x30` for `1`
    /// (`sub_5164E0`), the same field this crate's stance handling already models.
    pub sitting: bool,
    pub mode: FireMode,
}

/// `sub_527930`'s accuracy, as a percentage, BEFORE the unreproduced cone gate (module doc).
///
/// Returns the raw `f32`; the original truncates toward zero into an `int` at the very end of the
/// function, which is [`percent_as_int`]'s job -- kept separate so a caller that wants to keep
/// interpolating does not have to round-trip through the truncation the original only applies once.
///
/// No clamping. The original clamps nowhere in this path, and a formula that can go negative at long
/// range is the original's own behaviour, not an oversight to paper over here.
#[must_use]
pub fn shot_accuracy_percent(inv: &UnitInv, inputs: ShotInputs) -> f32 {
    // ================================================================================
    //  READ THIS BEFORE "FIXING" THE BRACKETS BELOW.
    //
    //  Two formulas exist for this calculation and they are NOT the same. One is
    //  written in the shipped data, by the original developers, in the third column of
    //  `Scripts/pol/unit_inv.txt` next to `accuracy_distance_factor`:
    //
    //      WRONG (the data comment):
    //          accuracy = ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP)
    //                         * (AWV - weapon_accuracy/AWF)
    //                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ multiplies EVERYTHING
    //
    //      RIGHT (what `sub_527930` actually executes):
    //          accuracy = ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP
    //                                                 * (AWV - weapon_accuracy/AWF))
    //                                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    //                                                 multiplies ONLY the range penalty
    //
    //  The weapon term sits INSIDE the subtraction, not outside the bracket. Proof, from
    //  `python3 tools/pe_disasm.py <kdgame.exe> 0x527B76 0x527C08`:
    //
    //      0x527B7C  movss xmm0, [0x703ED0]     ; AUF
    //      0x527B84  mulss xmm0, [ebp-0x18]     ; AUF * unit_accuracy
    //      0x527B89  movss [ebp+0x10], xmm0     ; ...parked on the stack, untouched for now
    //      0x527B93  call  0x6402EA             ; xmm0 = powf(dist*ADF, ADP)
    //      0x527B9D  divss xmm2, [0x703EE0]     ; xmm2 = weapon_accuracy / AWF
    //      0x527BA5  movss xmm1, [0x703ED4]     ; AAF
    //      0x527BAD  mulss xmm1, [ebp-0x0C]     ; AAF * fall_off
    //      0x527BB4  mulss xmm0, xmm1           ; penalty = AAF*fall_off*(dist*ADF)^ADP
    //      0x527BB8  movss xmm1, [0x703EDC]     ; AWV
    //      0x527BC0  subss xmm1, xmm2           ; AWV - weapon_accuracy/AWF
    //      0x527BC4  mulss xmm0, xmm1           ; penalty *= weapon term   <-- INSIDE
    //      0x527BC8  movss xmm1, [ebp+0x10]     ; only NOW reload AUF*unit_accuracy
    //      0x527BCD  subss xmm1, xmm0           ; AUF*unit_accuracy - penalty
    //      0x527BD1  mulss xmm1, [0x703ECC]     ; * ACF  <-- the ONLY remaining multiply
    //
    //  Nothing multiplies the bracket a second time; the function goes straight on to the
    //  stance branch after `0x527BD1`.
    //
    //  WHY IT MATTERS. At the shipped `basic_accuracy` of 70% the weapon term is
    //  `1.01 - 0.70 = 0.31`. Under the comment's reading that 0.31 would also scale the
    //  shooter's own `AUF * unit_accuracy` -- a marksman with accuracy 50 would contribute
    //  60 * 0.31 = 18.6 instead of 60. Every shot in the game would be roughly a third as
    //  likely to land, at every range, with nothing to point at.
    //
    //  WHAT THE CODE MEANS. The weapon's accuracy does not scale the shooter at all; it
    //  DAMPS THE RANGE PENALTY. A better weapon loses less to distance, and a hypothetical
    //  weapon at `basic_accuracy = 101` (`AWV*AWF`) would zero the term and make distance
    //  free. That is a coherent design; the comment's version is not.
    //
    //  `tests::the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter`
    //  computes BOTH readings and fails if they ever agree, so a future session that
    //  "restores" the documented formula has to argue with a red test rather than a
    //  comment.
    // ================================================================================
    let ranged = (inputs.distance * inv.accuracy_distance_factor).powf(inv.accuracy_distance_power);
    let weapon_term =
        inv.accuracy_weapon_value - inputs.weapon_accuracy / inv.accuracy_weapon_factor;
    let penalty = inv.accuracy_ammo_factor * inputs.falloff * ranged * weapon_term;

    let base =
        inv.accuracy_common_factor * (inv.accuracy_unit_factor * inputs.unit_accuracy - penalty);

    let seated = if inputs.sitting {
        // `accuracy *= (ASF + 1.0)` -- `0x527BE9`..`0x527BF9`. At the shipped `0.25` this is the
        // x1.25 the project already had from the data side.
        base * (inv.accuracy_sit_factor + 1.0)
    } else {
        base
    };

    match inputs.mode {
        FireMode::Aimed => seated,
        FireMode::Snapshot => seated / inv.snapshot_accuracy_factor,
        FireMode::Autoshot => seated / inv.autoshot_accuracy_factor,
    }
}

/// The original's own final step: truncate TOWARD ZERO (`cvttss2si`), not round.
#[must_use]
pub fn percent_as_int(percent: f32) -> i32 {
    percent.trunc() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped constants, so a test reads like the real thing rather than like arbitrary
    /// numbers. Movement fields are irrelevant here and get the shipped values too.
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

    fn inputs() -> ShotInputs {
        ShotInputs {
            unit_accuracy: 50.0,
            weapon_accuracy: 70.0,
            falloff: 1.0,
            distance: 10.0,
            sitting: false,
            mode: FireMode::Aimed,
        }
    }

    /// THE regression this module exists to hold: the weapon term multiplies ONLY the range
    /// penalty, never the shooter's own contribution. Written as an explicit comparison against the
    /// data comment's reading, because that reading is what a future session reading `unit_inv.txt`
    /// will naturally reach for.
    #[test]
    fn the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter() {
        let inv = shipped();
        let got = shot_accuracy_percent(&inv, inputs());

        let ranged = 10.0_f32.powf(1.1);
        let weapon_term = 1.01 - 0.70;
        let as_code = 1.0 * (1.2 * 50.0 - 1.0 * 1.0 * ranged * weapon_term);
        let as_comment = 1.0 * (1.2 * 50.0 - 1.0 * 1.0 * ranged) * weapon_term;

        assert!(
            (got - as_code).abs() < 1e-3,
            "expected the code's reading {as_code}, got {got}"
        );
        assert!(
            (got - as_comment).abs() > 1.0,
            "the two readings must differ, or this test proves nothing (comment: {as_comment})"
        );
    }

    /// Distance is the only term the exponent touches, and accuracy falls as it grows.
    #[test]
    fn accuracy_falls_as_distance_grows() {
        let inv = shipped();
        let near = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 5.0,
                ..inputs()
            },
        );
        let far = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 25.0,
                ..inputs()
            },
        );
        assert!(near > far, "near {near} must beat far {far}");
    }

    /// A more accurate weapon loses LESS to distance -- the direct consequence of the bracket the
    /// module doc is about. With a perfectly accurate weapon (`weapon_accuracy = 101`) the term goes
    /// to zero and distance stops mattering at all.
    #[test]
    fn a_more_accurate_weapon_loses_less_to_distance() {
        let inv = shipped();
        let poor = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 20.0,
                ..inputs()
            },
        );
        let good = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 90.0,
                ..inputs()
            },
        );
        assert!(good > poor, "the better weapon {good} must beat {poor}");

        let perfect = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 101.0,
                distance: 100.0,
                ..inputs()
            },
        );
        assert!(
            (perfect - 1.2 * 50.0).abs() < 1e-3,
            "a weapon term of zero must erase the range penalty entirely, got {perfect}"
        );
    }

    /// Sitting is `x(1 + ASF)` = `x1.25` at the shipped constant.
    #[test]
    fn sitting_multiplies_by_one_and_a_quarter() {
        let inv = shipped();
        let standing = shot_accuracy_percent(&inv, inputs());
        let seated = shot_accuracy_percent(
            &inv,
            ShotInputs {
                sitting: true,
                ..inputs()
            },
        );
        assert!(
            (seated - standing * 1.25).abs() < 1e-3,
            "seated {seated} must be standing {standing} times 1.25"
        );
    }

    /// Aimed fire is undivided; the other two modes each get their own divisor, applied AFTER the
    /// stance bonus.
    #[test]
    fn only_aimed_fire_escapes_a_divisor() {
        let inv = shipped();
        let aimed = shot_accuracy_percent(&inv, inputs());
        let snap = shot_accuracy_percent(
            &inv,
            ShotInputs {
                mode: FireMode::Snapshot,
                ..inputs()
            },
        );
        let auto = shot_accuracy_percent(
            &inv,
            ShotInputs {
                mode: FireMode::Autoshot,
                ..inputs()
            },
        );

        assert!((snap - aimed / 2.0).abs() < 1e-3, "snapshot {snap}");
        assert!((auto - aimed / 2.5).abs() < 1e-3, "autoshot {auto}");
        assert!(auto < snap, "autoshot must be the worst of the three");
    }

    /// The stance bonus applies BEFORE the mode divisor -- the original's own order. Multiplication
    /// and division commute numerically, so this pins the ORDER only by pinning the combined value,
    /// which is what a reader of this test actually needs.
    #[test]
    fn the_stance_bonus_and_the_mode_divisor_compose() {
        let inv = shipped();
        let plain = shot_accuracy_percent(&inv, inputs());
        let both = shot_accuracy_percent(
            &inv,
            ShotInputs {
                sitting: true,
                mode: FireMode::Autoshot,
                ..inputs()
            },
        );
        assert!((both - plain * 1.25 / 2.5).abs() < 1e-3, "got {both}");
    }

    /// The fire-mode codes are the original's own `0`/`1`/`2`.
    #[test]
    fn fire_mode_codes_match_sub_516640() {
        assert_eq!(FireMode::Aimed.code(), 0);
        assert_eq!(FireMode::Snapshot.code(), 1);
        assert_eq!(FireMode::Autoshot.code(), 2);
    }

    /// `cvttss2si` truncates toward zero, which is NOT rounding and NOT flooring for negatives --
    /// and this formula CAN go negative at long range, so the distinction is reachable.
    #[test]
    fn the_final_step_truncates_toward_zero_rather_than_rounding() {
        assert_eq!(percent_as_int(87.9), 87);
        assert_eq!(percent_as_int(-3.9), -3);
        assert_eq!(percent_as_int(0.5), 0);
    }

    /// Long range really does drive this negative with no clamp -- pinned so a future "surely it
    /// should be clamped to 0" edit has to argue with a test.
    #[test]
    fn the_formula_is_left_unclamped_and_goes_negative_at_long_range() {
        let inv = shipped();
        let very_far = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 400.0,
                ..inputs()
            },
        );
        assert!(
            very_far < 0.0,
            "expected a negative percentage, got {very_far}"
        );
    }
}
