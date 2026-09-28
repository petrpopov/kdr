//! M7.0b: ONE shot, end to end -- from "may this body fire at all" to "the target's HP pool after".
//!
//! Every step of the arithmetic already existed and is NOT re-implemented here. This module is the
//! ORDER those steps run in, and the branch points between them:
//!
//! ```text
//! shot::mp_cost        -- what does this mode cost? (answers for ANY weapon;
//!                         burst AVAILABILITY is the button's own gate, shot::burst_available)
//! shot::line_of_fire   -- what stands in the way? (KDR-113: geometry no longer refuses the pull)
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

/// The accuracy-falloff slot for a shot WITHOUT a cartridge. The original cannot reach this case
/// (`sub_528330` refuses an empty magazine before any formula runs), so the neutral value only
/// keeps the formula meaningful; the data-driven value is [`accuracy_falloff`].
pub const NO_AMMO_ACCURACY_FALLOFF: f32 = 1.0;

/// The accuracy-falloff slot of the shot formula, read from the CARTRIDGE --
/// `sub_527930`'s `sub_537B50(sub_5164E0(sub_538050(weapon)))` chain: `sub_538050` is the loaded
/// magazine, `sub_5164E0` its info record, and `sub_537B50` reads `info+0x7C`, which the
/// `ammunition.txt` loader (`sub_53DE10`, `0x53E195 lea eax,[esi+0x7c]`) fills from the
/// `falloff_level` column. Shipped cartridges sit at 1..7 (mortar shells 18), so the value
/// scales the whole range penalty.
#[must_use]
pub fn accuracy_falloff(ammo: Option<&AmmoInfo>) -> f32 {
    ammo.map_or(NO_AMMO_ACCURACY_FALLOFF, |ammo| ammo.falloff_level as f32)
}

/// The damage-falloff coefficient of the shot formula. In the original it is the ammunition's
/// additional-damage TYPE code travelling as a float: the pair `sub_537780(info) = info+0x6C` is
/// `(ammo.additional_damage, ammo.additional_type)` (loader `sub_53DE10`:
/// `0x53E0C8 lea eax,[esi+0x6c]`, type via `sub_52FB70` at `+0x70`), `sub_5BA9C0` parks it at
/// manager+52, the bullet record and `sub_521550`'s descriptor carry it unchanged, `sub_584980`
/// copies it into the damager, and `sub_584750` multiplies the distance by it (`sub_527130`:
/// `amount − dist·coef/10`). A `none` cartridge therefore has NO range falloff at all, while
/// `flame` (6) sheds 0.6 points per unit.
#[must_use]
pub fn damage_falloff(ammo: Option<&AmmoInfo>) -> f32 {
    ammo.map_or(0.0, |ammo| {
        ammo.additional_damage_type.code().unwrap_or(0) as f32
    })
}

/// The cone angle the accuracy gate prices the shot at -- the weapon's own `max_scatter` column:
/// `sub_527930` reads it straight out of `WeaponInfo+0x98` (`0x527985 movss xmm0,[eax+0x98]`,
/// then `×π/180` and `tanf`), and the loader (`sub_5401D0`) fills `+0x98` from `max_scatter`
/// (default `10.0f`). Shipped values span 5..20 degrees.
#[must_use]
pub fn cone_angle_degrees(weapon: &WeaponInfo) -> f32 {
    weapon.max_scatter as f32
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
    /// The probability this bullet was rolled against, in whole percent -- the shoot manager's
    /// `+0x58` in the original: `sub_5BA9C0` computes it once per pull and every `sub_5BA800`
    /// compares against that same word, so the value travels with the bullet instead of being
    /// re-derived at arrival.
    pub accuracy_percent: i32,
    /// The distance this bullet was resolved at (the `line_of_fire` length). The original keeps it
    /// too: the damager's falloff (`sub_584750`'s vector at `+68..76`) is built from the same
    /// muzzle-to-target span, and `apply_bullet_arrival` wants it for the trace log.
    pub distance: f32,
    pub hit: bool,
    /// Rolled by [`super::hit_zone::roll_zone`] on a hit, `None` on a miss.
    pub zone: Option<HitZone>,
    /// This bullet's OWN damage block. `None` on a miss.
    pub damage: Option<BlockOutcome>,
    /// `None` on a miss, or once the target is down.
    pub reaction: Option<HitReaction>,
}

/// ⭐ KDR-28 ≙ хвост трейса первой пули: пуля, чей подобранный `sub_5BDF90`-кандидат упёрся
/// лучом в тело, попадает в него БЕЗ броска точности — исход пишет сам трейс
/// (`sub_5BA080`'s switch по `rec+80`), а не `hits`. Зона (шаг 7a) и урон (7b–7e) — обычные,
/// по ЗАДЕТОМУ: его броня, его сопротивления, дистанция его цилиндра. `roll = None` — броска
/// не было, в трейсе прилёта это читается как «certain».
#[must_use]
pub fn resolve_certain_hit(
    shooter: &Shooter,
    target: &Target,
    accuracy_percent: i32,
    distance: f32,
    rng: &mut Lehmer,
) -> BulletResolved {
    let zone = hit_zone::roll_zone(rng);
    let block = damage::apply_block(
        damage::shot_slots(shooter.weapon, shooter.ammo),
        target.armor,
        zone,
        target.from_rear,
        distance,
        damage_falloff(shooter.ammo),
        target.resistances,
    );
    let total = block.total;
    let mut health_after = target.health;
    health_after.apply_delta(-block.health_lost);
    let died = health_after.is_dead();
    BulletResolved {
        roll: None,
        accuracy_percent,
        distance,
        hit: true,
        zone: Some(zone),
        damage: Some(block),
        reaction: (!died).then(|| damage::hit_reaction(total)),
    }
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
    /// ⭐ KDR-113: что шаг «линия огня» нашёл на отрезке «дуло → прицел». `Clear` — чисто;
    /// `BlockedByGeometry` — СТЕНА, которая больше НЕ отказывает выстрелу (у оригинала
    /// предпроверки чистой линии перед фабрикой нет, стену разбирает полёт пули), а едет с
    /// очередью как её исход: каждая пуля такой очереди — пуля в стену (`hit == false`,
    /// бросков не тратит). `BlockedByBody` по-прежнему отказывает всей очереди — правило
    /// «сквозь кого можно стрелять» не перенесено (долг `R6`), и чужое не-враждебное тело на
    /// линии отказывает там же, где отказывал прежний гейт.
    pub line: LineOfFire,
}

/// Resolve one BULLET from start to finish -- the single-round form of [`resolve_pull`], kept
/// because most callers (and every test that pins one roll) want exactly one shot.
///
/// See the module doc for the full pipeline. The cone and both falloff terms are read from the
/// shooter's own weapon and cartridge ([`cone_angle_degrees`], [`accuracy_falloff`],
/// [`damage_falloff`]) -- the same fields off the same records the original's accuracy routine
/// reads, which is why they are not parameters here.
pub fn resolve_shot(
    inv: &UnitInv,
    shooter: &Shooter,
    target: &Target,
    mode: FireMode,
    world_trace: Option<&WorldTrace>,
    bystanders: &[BodyCandidate],
    rng: &mut Lehmer,
) -> Result<ShotResolved, ShotRejected> {
    let pull = resolve_pull(
        inv,
        shooter,
        target,
        mode,
        1,
        true,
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
/// multiple of the burst length), the line of fire, and the accuracy percentage -- together with
/// the three data-driven terms the formula reads ([`cone_angle_degrees`],
/// [`accuracy_falloff`], [`damage_falloff`]). The original keeps the probability in the shoot
/// manager's `+0x58` and every `sub_5BDF90` compares against that same word, so re-deriving it per
/// bullet would be this port's invention, not the original's.
///
/// Per bullet: the hit roll (`sub_5BDF90`), the zone roll on a hit (`sub_584AF0`) and the damage
/// block. **The generator therefore advances once per bullet that is not a certainty, plus once
/// more for every bullet that lands** -- exactly the shape [`hits`] documents for a single shot,
/// repeated. A port that drew once for a whole burst would leave the stream N-1 draws behind the
/// original's from that pull on. A bullet on a GEOMETRY-blocked line (KDR-113) draws nothing at
/// all: its outcome belongs to the trace, not to the accuracy roll.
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
    combat: bool,
    world_trace: Option<&WorldTrace>,
    bystanders: &[BodyCandidate],
    rng: &mut Lehmer,
) -> Result<PullResolved, ShotRejected> {
    // Step 1: the mode's price. ⭐ `sub_537EF0` отвечает ЛЮБОМУ стволу и в режиме очереди
    // тоже (без проверки `qty_in_auto_shot` — она живёт только на кнопке, `shot::burst_available`),
    // поэтому отказа «режим недоступен» здесь нет и быть не может: прежний
    // `ShotRejected::ModeUnavailable` был портовой лазейкой, через которую однозарядный
    // ствол, поставленный в очередь, отказывал выстрел целиком.
    let needed = shot::mp_cost(shooter.weapon, mode);

    // Step 2: enough move points? ⭐ **п.12 аудита 2026-09-28: гейт БОЕВОЙ.** Гейт фабрики
    // `sub_528330` отказывает кодом `3` (`gf_no_mps`) РОВНО когда `ОЗ < цены И идёт бой`
    // ([ПСК sub_528330]: допуск `mp >= sub_537EF0(режим) || sub_5C3800() != 0` → код 0; та
    // же пара сравнений — в готовности реакции `sub_528110`, [ДИЗ 0x5281C9..0x5281D8], и в
    // панельном `sub_568A90` → `aui_no_movepnts`). Вне боя выстрел ОЗ не спрашивает вовсе.
    // `combat` — боевая ветка вызывающего (`GameScene::combat_mode`, инверсия
    // `sub_5C3800`); `true` у `resolve_shot` сохраняет прежнее поведение его потребителей
    // (AI-ход стреляет только в бою).
    if combat && needed > shooter.current_mp {
        return Err(ShotRejected::NotEnoughMovePoints {
            needed,
            have: shooter.current_mp,
        });
    }

    // Step 3: the line of fire. ⭐ **KDR-113: геометрия БОЛЬШЕ НЕ ОТКАЗЫВАЕТ.** У оригинала
    // предпроверки чистой линии перед фабрикой нет вовсе: после ценовых гейтов `sub_5B71A0`
    // ставит очередь всегда, а «дойдёт ли пуля» решается ВНУТРИ полёта первой пули широким
    // лучом (`sub_5BA230` → `sub_5B9540`, `sub_51FFD0` с маской `0x3B0000`). Поэтому исход
    // шага едет с очередью в [`PullResolved::line`], и стену разбирает вызывающий (у порта —
    // полёт пули в `level::scene`): дистанция формулы остаётся ПОЛНОЙ дальностью «дуло →
    // прицел» — у движка вероятность считается до всякой трассы и про стену не знает.
    // Исключение — тело на линии: правило «сквозь кого можно стрелять» не перенесено (долг
    // `R6`), поэтому не-враждебное тело отказывает очереди здесь, как прежний гейт.
    let line = shot::line_of_fire(shooter.muzzle, target.aim, world_trace, bystanders);
    if let LineOfFire::BlockedByBody { .. } = line {
        return Err(ShotRejected::Blocked(line));
    }

    let distance = (target.aim - shooter.muzzle).length();
    // Пуля очереди на линии со стеной до цели не долетает: исход пишет трейс, и ни броска
    // точности (`sub_5BDF90` живёт в разбросе промаха — стене разброс не нужен), ни зоны,
    // ни урона у такой пули нет.
    let blocked_by_geometry = matches!(line, LineOfFire::BlockedByGeometry { .. });

    // Step 4: accuracy. Once for the pull -- see this function's own doc. The cone and the
    // accuracy falloff come off the weapon and the cartridge, exactly where `sub_527930` reads
    // them (`+0x98` and `ammo+0x7C`).
    let weapon_accuracy = shooter.weapon.basic_accuracy_percent as f32;
    let inputs = ShotInputs {
        unit_accuracy: shooter.unit_accuracy,
        weapon_accuracy,
        falloff: accuracy_falloff(shooter.ammo),
        distance,
        sitting: shooter.sitting,
        mode,
    };
    let accuracy_percent = accuracy::shot_accuracy(inv, inputs, cone_angle_degrees(shooter.weapon));

    let count = rounds.max(0);
    let mut bullets: Vec<BulletResolved> = Vec::with_capacity(count.max(0) as usize);
    let mut health_after = target.health;
    let mut died = false;
    // The damage-falloff coefficient is the cartridge's own additional-damage type code (see
    // [`damage_falloff`]); resolved once per pull like every other data term.
    let damage_falloff = damage_falloff(shooter.ammo);

    for _ in 0..count {
        // ⭐ KDR-113: пуля на геометрически блокированной линии умирает в стене ДО всяких
        // бросков — генератор не трогается (см. шаг 3), урона цели нет.
        if blocked_by_geometry {
            bullets.push(BulletResolved {
                roll: None,
                accuracy_percent,
                distance,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            });
            continue;
        }
        // Step 5: this bullet's roll -- `sub_5BDF90`, and it may not happen at all (see `hits`).
        let (hit, roll) = hits(accuracy_percent, rng);

        // Step 6: miss -- no zone draw, no damage. The zone roll happening ONLY on a hit is what
        // keeps the generator in step with the original's.
        if !hit {
            bullets.push(BulletResolved {
                roll,
                accuracy_percent,
                distance,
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
            accuracy_percent,
            distance,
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
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{DamageType, ItemCommon};

    /// ⭐ п.12 аудита 2026-09-28: MP-гейт БОЕВОЙ. [ПСК sub_528330] допуск фабрики —
    /// `ОЗ >= sub_537EF0(режим) || sub_5C3800() != 0` (вне боя): нехватка очков отказывает
    /// выстрел ТОЛЬКО в бою; вне боя выстрел не спрашивает ОЗ вовсе. Та же пара сравнений —
    /// готовность реакции `sub_528110` ([ДИЗ 0x5281C9..0x5281D8]).
    #[test]
    fn the_move_points_gate_refuses_only_in_combat() {
        let inv = crate::logic::unit_inv::UnitInv {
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
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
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
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        };
        let shooter = Shooter {
            muzzle: Vec3::ZERO,
            weapon: &weapon(14, 72),
            ammo: None,
            unit_accuracy: 50.0,
            sitting: false,
            current_mp: 0, // mp_to_shot = 10 (aimed): не хватает заведомо
        };
        let target = Target {
            aim: Vec3::new(10.0, 0.0, 0.0),
            armor: None,
            from_rear: false,
            resistances: Resistances::default(),
            health: Health::full(100),
        };
        let refused = resolve_pull(
            &inv,
            &shooter,
            &target,
            FireMode::Aimed,
            1,
            true,
            None,
            &[],
            &mut Lehmer::new(1),
        );
        assert!(
            matches!(
                refused,
                Err(ShotRejected::NotEnoughMovePoints {
                    needed: 10,
                    have: 0
                })
            ),
            "в бою нехватка ОЗ отказывает выстрел: {refused:?}"
        );
        let allowed = resolve_pull(
            &inv,
            &shooter,
            &target,
            FireMode::Aimed,
            1,
            false,
            None,
            &[],
            &mut Lehmer::new(1),
        );
        assert!(
            allowed.is_ok(),
            "вне боя гейт ОЗ не спрашивается (sub_5C3800()!=0): {allowed:?}"
        );
    }

    /// The data-driven terms of the shot formula, straight off the shooter's records.
    fn weapon(max_scatter: i32, basic_accuracy_percent: i32) -> WeaponInfo {
        WeaponInfo {
            common: ItemCommon {
                sys_name: "test_weapon".to_owned(),
                name: String::new(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            weight: 0.0,
            min_rank: 0,
            hold_type: "rifle".to_owned(),
            strength: 0,
            wisdom: 0,
            caliber: 0.4,
            qty_in_aim_shot: 1,
            qty_in_auto_shot: 1,
            mp_to_shot: 10,
            mp_to_reload: 2,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::Strike,
            additional_damage_type: DamageType::None,
            range: 100,
            basic_quality: 0,
            basic_accuracy_percent,
            shot_sound: String::new(),
            autoshot_sound: String::new(),
            ammo_load_sound: String::new(),
            hold_model: String::new(),
            flash_effect_name: String::new(),
            barrel: None,
            shell: None,
            max_scatter,
        }
    }

    fn cartridge(falloff_level: i32, additional: DamageType) -> AmmoInfo {
        AmmoInfo {
            common: ItemCommon {
                sys_name: "test_ammo".to_owned(),
                name: String::new(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            caliber: 0.4,
            shells_effect: String::new(),
            basic_damage: 10,
            additional_damage: 0,
            basic_damage_type: DamageType::Strike,
            additional_damage_type: additional,
            range: 20,
            falloff_level,
            damage_falloff: 0,
            basic_quality: 0,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    /// The falloff slots come off the CARTRIDGE, not off constants. `sub_527930` reads the
    /// accuracy one at `ammo+0x7C` (`sub_537B50`), the damage one is the additional TYPE code
    /// travelling to `sub_584750` -- the flame code is 6, shock 2, electric 4.
    #[test]
    fn the_falloff_terms_come_from_the_cartridge() {
        let flame = cartridge(7, DamageType::Flame);
        let shock = cartridge(2, DamageType::Shock);
        let electric = cartridge(18, DamageType::Electric);

        assert_eq!(accuracy_falloff(Some(&flame)), 7.0);
        assert_eq!(damage_falloff(Some(&flame)), 6.0);
        assert_eq!(accuracy_falloff(Some(&shock)), 2.0);
        assert_eq!(damage_falloff(Some(&shock)), 2.0);
        assert_eq!(accuracy_falloff(Some(&electric)), 18.0);
        assert_eq!(damage_falloff(Some(&electric)), 4.0);
        // `none` carries code 0: no damage falloff, and the plain accuracy term.
        let plain = cartridge(5, DamageType::None);
        assert_eq!(damage_falloff(Some(&plain)), 0.0);
        // The original cannot reach the no-cartridge case (`sub_528330` refuses first); the
        // neutral pair only keeps the formula meaningful.
        assert_eq!(accuracy_falloff(None), NO_AMMO_ACCURACY_FALLOFF);
        assert_eq!(damage_falloff(None), 0.0);
    }

    /// The cone is the weapon's own `max_scatter` column -- `sub_527930`'s `movss xmm0,
    /// [eax+0x98]` -- NOT a port constant. A shot whose weapon carries the shipped range of
    /// cones must not be priced as if the cone were one degree wide.
    #[test]
    fn the_resolver_prices_accuracy_with_the_weapons_own_cone_and_cartridge_falloff() {
        let inv = crate::logic::unit_inv::UnitInv {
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
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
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
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        };
        let distance = 10.0;

        // Same marksman, same range: a one-degree cone short-circuits to 100, the weapon's own
        // 14 degrees (the shipped `k16` value) put the target far outside the gate.
        let mut narrow = weapon(1, 72);
        narrow.max_scatter = 1;
        let wide = weapon(14, 72);
        let cartridge = cartridge(7, DamageType::None);

        fn make<'a>(weapon: &'a WeaponInfo, ammo: &'a AmmoInfo) -> Shooter<'a> {
            Shooter {
                muzzle: Vec3::ZERO,
                weapon,
                ammo: Some(ammo),
                unit_accuracy: 50.0,
                sitting: false,
                current_mp: 10_000,
            }
        }
        let target = Target {
            aim: Vec3::new(distance, 0.0, 0.0),
            armor: None,
            from_rear: false,
            resistances: Resistances::default(),
            health: Health::full(100),
        };

        let expected = |weapon: &WeaponInfo| {
            accuracy::shot_accuracy(
                &inv,
                ShotInputs {
                    unit_accuracy: 50.0,
                    weapon_accuracy: 72.0,
                    falloff: 7.0,
                    distance,
                    sitting: false,
                    mode: FireMode::Aimed,
                },
                cone_angle_degrees(weapon),
            )
        };

        let mut rng = Lehmer::new(7);
        let narrow_pull = resolve_pull(
            &inv,
            &make(&narrow, &cartridge),
            &target,
            FireMode::Aimed,
            1,
            true,
            None,
            &[],
            &mut rng,
        )
        .expect("the narrow shot resolves");
        let wide_pull = resolve_pull(
            &inv,
            &make(&wide, &cartridge),
            &target,
            FireMode::Aimed,
            1,
            true,
            None,
            &[],
            &mut rng,
        )
        .expect("the wide shot resolves");

        assert_eq!(narrow_pull.accuracy_percent, expected(&narrow));
        assert_eq!(wide_pull.accuracy_percent, expected(&wide));
        assert_eq!(narrow_pull.accuracy_percent, 100);
        assert!(
            wide_pull.accuracy_percent < 100,
            "the shipped 14-degree cone at 10 units must leave the gate, got {}",
            wide_pull.accuracy_percent
        );
    }
}
