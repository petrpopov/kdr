//! M7.0b: ONE shot, end to end -- from "may this body fire at all" to "the target's HP pool after".
//!
//! Every step of the arithmetic already existed and is NOT re-implemented here. This module is the
//! ORDER those steps run in, and the branch points between them:
//!
//! ```text
//! shot::mp_cost        -- can this weapon fire in this mode, and what does it cost?
//! shot::line_of_fire   -- does anything stand in the way?
//! accuracy::shot_accuracy -- what are the odds, after the cone gate?
//! rng::Lehmer          -- the draw
//! damage::amount_after_armour_and_range / route -- what the hit is worth
//! health::Health::apply_delta -- where it lands
//! ```
//!
//! Deliberately free of `level::scene`: the inputs are small owned/borrowed structs, so the whole
//! path is testable without a level, a GPU or a running game -- the same discipline
//! [`super::pick`] applies to [`super::pick::BodyCandidate`].
//!
//! ⚠️ **This module decides nothing about WHO fires at WHOM.** Target choice belongs to the AI
//! (M7.2) and to the player's cursor; this is the resolver both of them call.

use super::accuracy::{self, FireMode, ShotInputs};
use super::damage::{self, DamageOutcome, HitReaction, HitZone, Resistances};
use super::health::Health;
use super::items::{ArmorInfo, WeaponInfo};
use super::pick::BodyCandidate;
use super::rng::Lehmer;
use super::shot::{self, LineOfFire};
use super::unit_inv::UnitInv;
use super::world_trace::WorldTrace;
use glam::Vec3;

/// Who is shooting. Everything the formula reads off the shooter.
pub struct Shooter<'a> {
    pub muzzle: Vec3,
    pub weapon: &'a WeaponInfo,
    /// The `accuracy` column of the shooter's `people.txt` row.
    pub unit_accuracy: f32,
    pub sitting: bool,
    /// Living move points. The module does NOT debit them -- it only checks; the caller debits
    /// via `ShotResolved::mp_spent`.
    pub current_mp: i32,
}

/// Who is being shot at.
pub struct Target<'a> {
    pub aim: Vec3,
    pub armor: Option<&'a ArmorInfo>,
    pub zone: HitZone,
    pub from_rear: bool,
    pub resistances: Resistances,
    /// Cloned by value; the modified pool is returned in `ShotResolved::health_after`.
    pub health: Health,
}

/// Why the shot did not happen. NONE of the branches spend MP or touch the PRNG.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShotRejected {
    /// `shot::mp_cost` returned `None` -- this mode is unavailable for this weapon.
    ModeUnavailable,
    NotEnoughMovePoints {
        needed: i32,
        have: i32,
    },
    /// Line of fire blocked; the trace outcome is attached as-is.
    Blocked(LineOfFire),
}

/// What happened. A miss is also a result, not an error: MP was spent on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotResolved {
    pub mp_spent: i32,
    pub distance: f32,
    /// The `accuracy::shot_accuracy` result, as whole percentage points.
    pub accuracy_percent: i32,
    /// The PRNG roll that was compared against the percentage.
    pub roll: u32,
    pub hit: bool,
    /// `None` on a miss.
    pub outcome: Option<DamageOutcome>,
    /// The target's HP pool after the shot. On a miss this equals the input pool.
    pub health_after: Health,
    /// `None` on a miss or if the target died.
    pub reaction: Option<HitReaction>,
    pub died: bool,
}

/// How many faces the hit die has. `next_below` yields `0..ROLL_SIDES`, so a percentage of `100`
/// beats every face and a percentage of `0` beats none.
pub const ROLL_SIDES: u32 = 100;

/// Does a roll of `roll` against `accuracy_percent` land a hit?
///
/// ⚠️ **PORT ASSUMPTION, not recovered behaviour.** [`accuracy::shot_accuracy`] reproduces
/// `sub_527930` and is checked against the original by the emulator oracle; what the original then
/// COMPARES that percentage against is not in the recon corpus. This port draws one uniform value
/// in `0..100` and hits on strictly-less-than, which makes `0` never hit and `100` always hit --
/// the two endpoints any replacement must also satisfy.
///
/// A negative percentage is a real output of the formula at long range (see
/// [`accuracy::shot_accuracy_percent`]'s "no clamping" note) and simply never hits. It is folded
/// to "no hit" HERE rather than cast, because `-1i32 as u32` is `u32::MAX` and would hit ALWAYS --
/// the exact inversion of what the number means.
///
/// Split out of [`resolve_shot`] so this one decision can be tested at its exact boundaries
/// without driving the accuracy formula to a chosen value -- which its cone gate makes impossible
/// for precisely the interesting endpoints.
#[must_use]
pub const fn hits(accuracy_percent: i32, roll: u32) -> bool {
    accuracy_percent > 0 && roll < accuracy_percent as u32
}

/// Resolve one shot from start to finish. See the module doc for the full pipeline.
#[allow(clippy::too_many_arguments)]
pub fn resolve_shot(
    inv: &UnitInv,
    shooter: &Shooter,
    target: &Target,
    mode: FireMode,
    // The `fall_off` term of the accuracy formula. The caller must supply this deliberately --
    // its source is unresolved (see `accuracy::ShotInputs::falloff`).
    accuracy_falloff: f32,
    // Damage falloff coefficient (not the same as the accuracy one above).
    damage_falloff: f32,
    cone_angle_degrees: f32,
    world_trace: Option<&WorldTrace>,
    // Bodies on the line, EXCLUDING the shooter and the target -- `shot::line_of_fire` requires this.
    bystanders: &[BodyCandidate],
    rng: &mut Lehmer,
) -> Result<ShotResolved, ShotRejected> {
    // Step 1: can this weapon fire in this mode?
    let needed = shot::mp_cost(shooter.weapon, mode).ok_or(ShotRejected::ModeUnavailable)?;

    // Step 2: enough move points?
    if needed > shooter.current_mp {
        return Err(ShotRejected::NotEnoughMovePoints {
            needed,
            have: shooter.current_mp,
        });
    }

    // Step 3: line of fire.
    let lof = shot::line_of_fire(shooter.muzzle, target.aim, world_trace, bystanders);
    let distance = match &lof {
        LineOfFire::Clear { distance } => *distance,
        other => return Err(ShotRejected::Blocked(*other)),
    };

    // Step 4: accuracy.
    let weapon_accuracy = shooter.weapon.basic_accuracy_percent as f32;
    let inputs = ShotInputs {
        unit_accuracy: shooter.unit_accuracy,
        weapon_accuracy,
        falloff: accuracy_falloff,
        distance,
        sitting: shooter.sitting,
        mode,
    };
    let accuracy_percent = accuracy::shot_accuracy(inv, inputs, cone_angle_degrees);

    // Step 5: the roll.
    // PORT ASSUMPTION: the original's comparison target is unrecovered by recon; `next_below(100)`
    let roll = rng.next_below(ROLL_SIDES);
    let hit = hits(accuracy_percent, roll);

    // Step 6: miss -- return immediately with MP spent and no damage.
    if !hit {
        return Ok(ShotResolved {
            mp_spent: needed,
            distance,
            accuracy_percent,
            roll,
            hit: false,
            outcome: None,
            health_after: target.health,
            reaction: None,
            died: false,
        });
    }

    // Step 7: hit.
    // 7a: base damage. The weapon's `additional_damage` / `additional_damage_type` are NOT applied
    // here -- how the original combines two damage components is unrecovered by recon, and
    // summing them "by meaning" would invent a number the original never produces.
    let base = shooter.weapon.basic_damage as f32;

    // 7b: armour and range.
    let after_armour = damage::amount_after_armour_and_range(
        base,
        target.armor,
        target.zone,
        target.from_rear,
        distance,
        damage_falloff,
    );

    // 7c: resistance routing.
    let outcome = damage::route(
        after_armour,
        shooter.weapon.basic_damage_type,
        target.resistances,
    );

    // 7d: apply the outcome to the pool.
    let mut health_after = target.health;
    match &outcome {
        DamageOutcome::Health(points) => {
            health_after.apply_delta(-points);
        }
        // UnmodelledPool / Nothing: the HP pool is NOT touched -- the original routes these
        // to pools this port does not model, or does nothing at all.
        DamageOutcome::UnmodelledPool { .. } | DamageOutcome::Nothing => {}
    }

    // 7e: death check.
    let died = health_after.is_dead();

    // 7f: hit reaction.
    let reaction = match &outcome {
        DamageOutcome::Health(points) => {
            if died {
                None
            } else {
                Some(damage::hit_reaction(*points))
            }
        }
        // No reaction for unmodelled or nothing.
        DamageOutcome::UnmodelledPool { .. } | DamageOutcome::Nothing => None,
    };

    Ok(ShotResolved {
        mp_spent: needed,
        distance,
        accuracy_percent,
        roll,
        hit: true,
        outcome: Some(outcome),
        health_after,
        reaction,
        died,
    })
}
