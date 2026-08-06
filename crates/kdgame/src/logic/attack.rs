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
use super::hit_zone;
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
    /// The PRNG roll the probability was compared against, or `None` when the shot was certain and
    /// the original never drew one at all -- [`hits`]'s own doc.
    pub roll: Option<f32>,
    pub hit: bool,
    /// Where the shot landed -- rolled by [`super::hit_zone::roll_zone`] on a hit, `None` on a
    /// miss, because the original only reaches its zone roll once a hit is established.
    pub zone: Option<HitZone>,
    /// `None` on a miss.
    pub outcome: Option<DamageOutcome>,
    /// The target's HP pool after the shot. On a miss this equals the input pool.
    pub health_after: Health,
    /// `None` on a miss or if the target died.
    pub reaction: Option<HitReaction>,
    pub died: bool,
}

/// `sub_52E700`: the integer percentage the accuracy formula returns, turned into the probability
/// the shot decision actually compares -- `percent * 0.01f`, one `cvtdq2ps` then one `mulss` by the
/// single-precision constant `[0x6822EC]` = `0x3C23D70A` (recon note `0x5BDF90`, proved with the
/// disassembler). `100` maps to exactly `1.0f`, which is what makes the short circuit in
/// [`hits`] reachable at all.
#[must_use]
pub fn hit_probability(accuracy_percent: i32) -> f32 {
    accuracy_percent as f32 * 0.01_f32
}

/// Does this shot land? Draws the roll itself, because **whether a roll happens at all is part of
/// the recovered behaviour**.
///
/// Recovered from `sub_5BDF90` at `0x5BDFFD..0x5BE028` (recon note `0x5BDF90`, disassembler-grade):
///
/// ```text
/// movss   xmm0, [esi+0x58]     ; p = percent * 0.01f
/// ucomiss xmm0, 1.0f
/// jnp     hit                  ; p == 1.0f -> HIT, and the PRNG is NOT touched
/// call    sub_510BE0           ; roll, the FLOAT generator, range [0, 1] closed
/// comiss  xmm0, roll
/// jb      miss                 ; p <  roll -> MISS
/// hit:                         ; p >= roll -> HIT
/// ```
///
/// Three things here were wrong in this port's earlier assumption, and each is now proved rather
/// than guessed: the roll is a FLOAT in `[0, 1]` (both ends included -- [`Lehmer::next_f32`]'s own
/// doc), not an integer in `0..100`; the comparison is `p >= roll`, so it is NOT strict and the
/// probability is the left operand; and at `100` the original short-circuits WITHOUT drawing, so a
/// port that draws unconditionally desynchronises the whole PRNG stream from that shot on. The
/// returned `Option` is `None` for exactly that short circuit.
///
/// A negative percentage cannot reach here from [`accuracy::shot_accuracy`] (it clamps to
/// `[0, 100]`, which the emulator oracle checks), and if one ever did it would simply never hit:
/// `p` is then negative and every roll is `>= 0.0`.
///
/// A LANDED shot then spends a SECOND draw on the hit zone (`sub_584AF0`); [`resolve_shot`] makes
/// it, so the two-draw-per-hit / one-draw-per-miss shape of the original's generator stream is
/// reproduced as a whole.
///
/// Split out of [`resolve_shot`] so this one decision can be tested at its exact boundaries without
/// driving the accuracy formula to a chosen value -- which its cone gate makes impossible for
/// precisely the interesting endpoints.
pub fn hits(accuracy_percent: i32, rng: &mut Lehmer) -> (bool, Option<f32>) {
    let probability = hit_probability(accuracy_percent);
    if probability == 1.0 {
        // `ucomiss`/`jnp`: the original leaves the generator alone on a certain hit.
        return (true, None);
    }
    let roll = rng.next_f32();
    (lands(probability, roll), Some(roll))
}

/// The comparison itself, `comiss`/`jb`: the shot lands unless the probability is STRICTLY below the
/// roll. Split out of [`hits`] so the boundary can be tested at exact values -- [`hits`] draws its
/// own roll, so nothing else can pin one down.
#[must_use]
pub fn lands(probability: f32, roll: f32) -> bool {
    probability >= roll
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

    // Step 5: the roll -- `sub_5BDF90`, and it may not happen at all (see `hits`).
    let (hit, roll) = hits(accuracy_percent, rng);

    // Step 6: miss -- return immediately with MP spent and no damage.
    if !hit {
        return Ok(ShotResolved {
            mp_spent: needed,
            distance,
            accuracy_percent,
            roll,
            hit: false,
            zone: None,
            outcome: None,
            health_after: target.health,
            reaction: None,
            died: false,
        });
    }

    // Step 7: hit.
    // 7a-: WHERE it landed. The zone is a second, independent draw (`sub_584AF0`) and it happens
    // only once a hit is established -- so a miss must never consume it, or the generator parts
    // company with the original's from the next shot on.
    let zone = hit_zone::roll_zone(rng);

    // 7a: base damage. The weapon's `additional_damage` / `additional_damage_type` are NOT applied
    // here -- how the original combines two damage components is unrecovered by recon, and
    // summing them "by meaning" would invent a number the original never produces.
    let base = shooter.weapon.basic_damage as f32;

    // 7b: armour and range.
    let after_armour = damage::amount_after_armour_and_range(
        base,
        target.armor,
        zone,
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
        zone: Some(zone),
        outcome: Some(outcome),
        health_after,
        reaction,
        died,
    })
}
