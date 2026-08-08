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
//! damage::shot_slots + apply_block -- what the hit is worth, three slots of it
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
use super::damage::{self, BlockOutcome, HitReaction, HitZone, Resistances};
use super::health::Health;
use super::hit_zone;
use super::items::{AmmoInfo, ArmorInfo, WeaponInfo};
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
    /// The cartridge loaded into that weapon. It is NOT optional in spirit -- the base damage slot
    /// takes its TYPE from here, so a shot without one deals no base damage at all
    /// ([`damage::shot_slots`]).
    pub ammo: Option<&'a AmmoInfo>,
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
    /// What the hit was worth, all three damage slots of it. `None` on a miss.
    pub damage: Option<BlockOutcome>,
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

/// What ONE bullet of a trigger pull did. The per-pull facts (`mp_spent`, `distance`,
/// `accuracy_percent`) are not repeated here -- they live on [`PullResolved`], because the original
/// computes them once per pull and every bullet of the burst reuses them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BulletResolved {
    /// This bullet's OWN roll, or `None` when the shot was certain and the original never drew --
    /// [`hits`]'s own doc.
    pub roll: Option<f32>,
    pub hit: bool,
    /// Rolled by [`super::hit_zone::roll_zone`] on a hit, `None` on a miss.
    pub zone: Option<HitZone>,
    /// This bullet's OWN damage block. `None` on a miss.
    pub damage: Option<BlockOutcome>,
    /// `None` on a miss, or once the target is down.
    pub reaction: Option<HitReaction>,
}

/// What one TRIGGER PULL did -- one entry per bullet the pull sent.
#[derive(Debug, Clone, PartialEq)]
pub struct PullResolved {
    /// Charged ONCE for the pull, whatever the burst length -- `shot::mp_cost`, which prices the
    /// MODE and not the round.
    pub mp_spent: i32,
    pub distance: f32,
    /// The `accuracy::shot_accuracy` result, as whole percentage points. One value for the whole
    /// pull: the original computes the probability once (into the shoot manager's `+0x58`) and
    /// every `sub_5BA800` compares against that same word.
    pub accuracy_percent: i32,
    /// One entry per bullet, in the order they left the barrel.
    pub bullets: Vec<BulletResolved>,
    /// The target's HP pool after ALL the bullets.
    pub health_after: Health,
    /// Whether the pool ran out at any point during the pull.
    pub died: bool,
}

/// Resolve one BULLET from start to finish -- the single-round form of [`resolve_pull`], kept
/// because most callers (and every test that pins one roll) want exactly one shot.
///
/// See the module doc for the full pipeline.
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
    let pull = resolve_pull(
        inv,
        shooter,
        target,
        mode,
        1,
        accuracy_falloff,
        damage_falloff,
        cone_angle_degrees,
        world_trace,
        bystanders,
        rng,
    )?;
    // `rounds == 1` always produces exactly one entry -- see `resolve_pull`'s loop.
    let bullet = pull.bullets[0];
    Ok(ShotResolved {
        mp_spent: pull.mp_spent,
        distance: pull.distance,
        accuracy_percent: pull.accuracy_percent,
        roll: bullet.roll,
        hit: bullet.hit,
        zone: bullet.zone,
        damage: bullet.damage,
        health_after: pull.health_after,
        reaction: bullet.reaction,
        died: pull.died,
    })
}

/// Resolve one TRIGGER PULL -- `rounds` bullets, each with its own accuracy roll and its own
/// damage block, charged for ONCE.
///
/// # Why the loop is here and not at the call site
///
/// `sub_5BA800` is ONE shot event: it opens with `cmp dword ptr [edi+0x44], 0` (refuse when the
/// counter is empty), `0x5BA857 dec` spends one, and the whole hit/zone/damage chain follows. The
/// count in `+0x44` is `sub_537FF0`'s answer, which [`super::shot::rounds_per_pull`] reproduces, and
/// the shooting activity drives `sub_5BA800` that many times. So a burst is N INDEPENDENT shot
/// resolutions against the same aim, not one resolution with a multiplier -- and before this
/// function existed the port debited every round and resolved a single shot, which made a burst
/// deal a single shot's damage (`oracle/KNOWN_DIVERGENCES.md`, F4).
///
/// # What is per PULL and what is per BULLET
///
/// Per pull, computed once: the mode's move-point price (`shot::mp_cost` -- **the price is for the
/// PULL, not for the round**, which is why the burst divisor is smaller than the snap one and not a
/// multiple of the burst length), the line of fire, and the accuracy percentage. The original keeps
/// the probability in the shoot manager's `+0x58` and every `sub_5BDF90` compares against that same
/// word, so re-deriving it per bullet would be this port's invention, not the original's.
///
/// Per bullet: the hit roll (`sub_5BDF90`), the zone roll on a hit (`sub_584AF0`) and the damage
/// block. **The generator therefore advances once per bullet that is not a certainty, plus once
/// more for every bullet that lands** -- exactly the shape [`hits`] documents for a single shot,
/// repeated. A port that drew once for a whole burst would leave the stream N-1 draws behind the
/// original's from that pull on.
///
/// # The burst does not stop when the target falls
///
/// ⚠️ **PORT DECISION, no fact either way.** Nothing read in `sub_5BA800` tests the target's health
/// before firing, and the original's bullets are animation-driven events already in flight. So all
/// `rounds` are resolved; the pool is clamped at zero by [`Health::apply_delta`] and `died` latches
/// once it reaches it. The alternative (stop at death) would spend FEWER draws than bullets, which
/// is the one thing this function must not get wrong.
///
/// `rounds` is clamped to at least zero; a zero-round pull resolves no bullet at all (the
/// original's own `cmp [edi+0x44], 0` refusal) but still reports the price, and callers gate on
/// [`super::shot::has_rounds`] before ever reaching here.
#[allow(clippy::too_many_arguments)]
pub fn resolve_pull(
    inv: &UnitInv,
    shooter: &Shooter,
    target: &Target,
    mode: FireMode,
    rounds: i32,
    accuracy_falloff: f32,
    damage_falloff: f32,
    cone_angle_degrees: f32,
    world_trace: Option<&WorldTrace>,
    bystanders: &[BodyCandidate],
    rng: &mut Lehmer,
) -> Result<PullResolved, ShotRejected> {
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

    // Step 4: accuracy. Once for the pull -- see this function's own doc.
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

    let count = rounds.max(0);
    let mut bullets: Vec<BulletResolved> = Vec::with_capacity(count.max(0) as usize);
    let mut health_after = target.health;
    let mut died = false;

    for _ in 0..count {
        // Step 5: this bullet's roll -- `sub_5BDF90`, and it may not happen at all (see `hits`).
        let (hit, roll) = hits(accuracy_percent, rng);

        // Step 6: miss -- no zone draw, no damage. The zone roll happening ONLY on a hit is what
        // keeps the generator in step with the original's.
        if !hit {
            bullets.push(BulletResolved {
                roll,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            });
            continue;
        }

        // Step 7: hit.
        // 7a: WHERE it landed. The zone is a second, independent draw (`sub_584AF0`) and it happens
        // only once a hit is established -- so a miss must never consume it, or the generator parts
        // company with the original's from the next shot on.
        let zone = hit_zone::roll_zone(rng);

        // 7b: the damage block -- THREE slots, built from the weapon AND the cartridge, each scaled
        // by armour and range and then applied through its own type. `damage::apply_block`'s doc
        // carries the asymmetry between slot 1 and the other two. Rebuilt per bullet: this is the
        // half of the burst the port used to skip.
        let block = damage::apply_block(
            damage::shot_slots(shooter.weapon, shooter.ammo),
            target.armor,
            zone,
            target.from_rear,
            distance,
            damage_falloff,
            target.resistances,
        );

        // 7c: apply what reached the HP pool. Cumulative across the burst -- the second bullet hits
        // the pool the first one already lowered.
        health_after.apply_delta(-block.health_lost);

        // 7d: death check. Latches: a later bullet cannot un-kill the body.
        died |= health_after.is_dead();

        // 7e: hit reaction. The original pushes a state for EVERY surviving target, off the block
        // total rather than off one slot -- so a hit that took nothing off the pool still plays the
        // light reaction. Its own gate (bit `0x10` of the damager's flags) is not modelled; see
        // `damage::apply_block`.
        let reaction = if died {
            None
        } else {
            Some(damage::hit_reaction(block.total))
        };

        bullets.push(BulletResolved {
            roll,
            hit: true,
            zone: Some(zone),
            damage: Some(block),
            reaction,
        });
    }

    Ok(PullResolved {
        mp_spent: needed,
        distance,
        accuracy_percent,
        bullets,
        health_after,
        died,
    })
}
