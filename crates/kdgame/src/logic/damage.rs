//! M6.5: turning a weapon's damage number into points off a body's HP -- the pipeline
//! `sub_584D60` runs, one slot at a time, through `sub_584750` and then `sub_5844B0`.
//!
//! # The order matters, and it is proven
//!
//! Three things scale a damage figure before it reaches the pool, and they do NOT commute with the
//! truncation at the end, so the order is part of the behaviour:
//!
//! 1. **Armour**, by hit zone, times a rear multiplier when the shot came from behind
//!    (`sub_537790`, called twice by `sub_584750` and multiplied together).
//! 2. **Distance falloff**: `amount - distance * coefficient / 10.0` (`sub_527130`; the `10.0f`
//!    verified at VA `0x703F0C`, bytes `00 00 20 41`).
//! 3. The product is **clamped into `[0, 1e10]`** -- still inside `sub_584750`.
//! 4. Only then does `sub_5844B0` apply **resistance**, and only for three of the seven damage
//!    types.
//!
//! Resistance therefore bites on an amount armour and range have already reduced, never on the raw
//! table figure.
//!
//! # Resistance is a percentage, truncated, and NOT clamped
//!
//! `adj = (int)trunc(amount * (1.0f - resist * 0.01f))` -- both constants read from the raw PE
//! (`1.0f` at VA `0x68210C`, `0.01f` at VA `0x6822EC`), and the truncation is `cvttss2si`, toward
//! zero rather than a round or a floor. There is no clamp on the multiplier or on the result.
//!
//! That missing clamp is REACHABLE, which is the interesting part. `people.txt`'s own resistance
//! columns top out at `100`, but the original's resistance getters sum TWO fields -- the base and an
//! equipment bonus -- and `equipment.txt` ships implants that add to exactly the three resisted
//! flavours (`antishocker` +45 shock, `thermoregulator` +45 flame, `electric_implant` +90 electric).
//! Measured across the 166 shipped rows, one implant pushes the total past `100` for 23 bodies on
//! shock, 22 on flame and 33 on electric; at the extreme, `motty` reaches `190` electric, a
//! multiplier of `-0.90`, so an electric hit HEALS that body for nine tenths of what was dealt.
//! [`resisted`] reproduces this rather than clamping it away -- the port's standing rule is to
//! behave like the original, not to fix it. The implant side itself is not wired yet (M6.8); this
//! module takes the already-summed resistance as its input.
//!
//! # What this module deliberately does not do
//!
//! Two of the seven damage types do not reach HP at all: `shock` (2) goes to one pool this port does
//! not model, `electric` (4) to two more. [`DamageOutcome`] says so explicitly instead of quietly
//! routing them into health, which would invent damage the original never deals there.
//!
//! The zone-to-column mapping is by NAME, not by the original's numbering. `sub_537790` switches a
//! zone code onto four armour fields (`+0x74`, `+0x6C`, `+0x78`, `+0x70`) and `armors.txt` has
//! exactly four zone columns, but which code selects which column was never recovered -- so this
//! module names its zones after the columns and leaves the numeric correspondence to whoever wires
//! the original's own zone codes. Self-consistent as long as the caller picks the zone by meaning.
//!
//! # What `explosion_damage_base` really is: the threshold that tears a body apart
//!
//! It is NOT the damage an explosion deals. `sub_584D60` sums what all three damage slots actually
//! took off the body and then runs one comparison, disassembled at `0x584E74..0x584E9B`:
//!
//! ```text
//! total >= total * explosion_damage_factor + explosion_damage_base   ->   entity |= 0x200000
//! ```
//!
//! `explosion_damage_base` is the `unit_inv.txt` key (global `0x703F54`, shipped `70`, and `70.0f`
//! is also its compiled-in `.data` default). `explosion_damage_factor` is a SECOND key at global
//! `0x70FC44` that the shipped file **never has a row for**; the global lives in `.bss`, so it is
//! zero at runtime and the rule reduces to a flat `total >= 70` ([`EXPLOSION_DAMAGE_FACTOR`]).
//!
//! And `0x200000` is exactly the bit [`super::death::corpse_fate`] branches on. So the two halves
//! join up: **a body that loses 70 or more points in ONE damage event is blown apart** -- when it
//! then dies, `sub_546430` unregisters it from the scene instead of leaving a corpse, so there is no
//! body and no loot on the ground. That closes what the death path recorded as UNRESOLVED ("what
//! selects the bit"). [`tears_the_body_apart`] is the comparison.
//!
//! # The hit reaction, and what state `3` is one of
//!
//! Straight after the same comparison, a body that is still alive gets a state pushed at
//! `info->vtable[6]`: `cmp total, 40 / mov ecx, 4 / cmov g, 7`, so **over 40** points plays `7` and
//! anything less plays `4` ([`hit_reaction`]). Death pushes `3` through the same slot
//! (`sub_582180`), which is how we know `3` belongs to this family of state codes rather than being
//! a flag -- what each code renders is still unread.

use super::items::{ArmorInfo, DamageType};
use super::unit_inv::UnitInv;

/// Where a shot landed. Named after `armors.txt`'s own four columns rather than the original's
/// numeric zone codes -- see the module doc's last paragraph for why the numbering is not claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    Body,
    Legs,
    Hands,
    Head,
}

impl HitZone {
    /// This zone's multiplier off an armour row. Below `1.0` protects; above `1.0` makes the hit
    /// worse, which the shipped rows do use (a head column of `1.5` is common).
    #[must_use]
    pub fn multiplier(self, armor: &ArmorInfo) -> f32 {
        match self {
            HitZone::Body => armor.body,
            HitZone::Legs => armor.legs,
            HitZone::Hands => armor.hands,
            HitZone::Head => armor.head,
        }
    }
}

/// Step 1: armour. `zone multiplier * rear_amplify when from behind` -- `sub_537790`'s own switch
/// plus its conditional `+0x84` multiply.
#[must_use]
pub fn armour_multiplier(armor: &ArmorInfo, zone: HitZone, from_rear: bool) -> f32 {
    let zoned = zone.multiplier(armor);
    if from_rear {
        zoned * armor.rear_amplify
    } else {
        zoned
    }
}

/// The divisor in the falloff term, `sub_527130`'s own `10.0f` (VA `0x703F0C`, bytes
/// `00 00 20 41`).
pub const FALLOFF_DIVISOR: f32 = 10.0;

/// Step 2: distance falloff, `amount - distance * coefficient / 10.0`.
///
/// `coefficient` is a PARAMETER because its source is unresolved: `ammunition.txt` carries both
/// `falloff_level` and `damage_falloff`, and recon did not follow the constructor that fills
/// `sub_584750`'s `this+52` to say which of the two lands there. Guessing would put the wrong column
/// into every ranged damage figure in the game with nothing to notice it.
#[must_use]
pub fn after_falloff(amount: f32, distance: f32, coefficient: f32) -> f32 {
    amount - distance * coefficient / FALLOFF_DIVISOR
}

/// The upper end of `sub_584750`'s own clamp. The lower end is zero.
pub const AMOUNT_CEILING: f32 = 1e10;

/// Steps 1-3 together, in the original's order, ending at its `[0, 1e10]` clamp.
#[must_use]
pub fn amount_after_armour_and_range(
    base_damage: f32,
    armor: Option<&ArmorInfo>,
    zone: HitZone,
    from_rear: bool,
    distance: f32,
    falloff_coefficient: f32,
) -> f32 {
    let armoured = match armor {
        Some(armor) => base_damage * armour_multiplier(armor, zone, from_rear),
        // An unarmoured body is the multiplier's identity, not a special case in the original
        // either -- it simply has no armour row to read.
        None => base_damage,
    };
    after_falloff(armoured, distance, falloff_coefficient).clamp(0.0, AMOUNT_CEILING)
}

/// Step 4: resistance. `trunc(amount * (1 - resist/100))`, unclamped -- see the module doc.
///
/// `resistance` is the ALREADY SUMMED value (the `people.txt` base plus any equipment bonus), the
/// way the original's own getters return it.
#[must_use]
pub fn resisted(amount: f32, resistance: i32) -> i32 {
    (amount * (1.0 - resistance as f32 * 0.01)).trunc() as i32
}

/// A body's three resistance columns, already summed with whatever equipment adds (M6.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Resistances {
    pub shock: i32,
    pub electric: i32,
    pub flame: i32,
}

/// What a damage figure does once its type is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageOutcome {
    /// Points to take off the body's HP pool. Negative means the resistance exceeded `100` and the
    /// hit HEALS -- reachable with an implant, see the module doc.
    Health(i32),
    /// `shock` (code 2) and `electric` (code 4) land in pools this port does not model at all
    /// (`pool+3`, and `pool+10`/`pool+13` respectively). Reported rather than silently folded into
    /// health.
    UnmodelledPool {
        damage_type: DamageType,
        amount: i32,
    },
    /// `none` (code 0), or a spelling the original's own table does not list.
    Nothing,
}

/// Routes an already-scaled amount by damage type, applying resistance to exactly the three
/// flavours the original resists -- `sub_5844B0`'s switch.
#[must_use]
pub fn route(amount: f32, damage_type: DamageType, resistances: Resistances) -> DamageOutcome {
    match damage_type {
        // 1, 3, 5 share one branch that never reads a resistance.
        DamageType::Strike | DamageType::Energy | DamageType::Explosive => {
            DamageOutcome::Health(amount.trunc() as i32)
        }
        // 6: HP, but resisted.
        DamageType::Flame => DamageOutcome::Health(resisted(amount, resistances.flame)),
        // 2 and 4: resisted too, but into pools this port has no model for.
        DamageType::Shock => DamageOutcome::UnmodelledPool {
            damage_type: DamageType::Shock,
            amount: resisted(amount, resistances.shock),
        },
        DamageType::Electric => DamageOutcome::UnmodelledPool {
            damage_type: DamageType::Electric,
            amount: resisted(amount, resistances.electric),
        },
        DamageType::None | DamageType::Unknown => DamageOutcome::Nothing,
    }
}

/// `explosion_damage_factor`, the second term of the tear-apart rule (module doc).
///
/// Zero, and not a guess: the key exists in `sub_531020`'s reader chain and writes global
/// `0x70FC44`, but `Scripts/pol/unit_inv.txt` ships no row for it, the global sits in `.bss` (so the
/// image has no initialiser to read), and `sub_584D60` is its only other toucher. Nothing can put
/// anything else there. It is a named constant rather than an inlined `0.0` so that the rule below
/// still reads as the original's two-term comparison.
pub const EXPLOSION_DAMAGE_FACTOR: f32 = 0.0;

/// The state `info->vtable[6]` is pushed after a body takes damage and survives.
///
/// The numbers are the original's own; what each one renders was not read. [`super::death`]'s
/// `CorpseState` is `3` through the same slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitReaction {
    /// `4` -- up to and including 40 points.
    Light,
    /// `7` -- more than 40 points.
    Heavy,
}

impl HitReaction {
    /// The number the original pushes.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            HitReaction::Light => 4,
            HitReaction::Heavy => 7,
        }
    }
}

/// `cmp total, 40 / cmovg`: strictly MORE than 40 points is the heavy reaction (module doc).
#[must_use]
pub const fn hit_reaction(total_damage: i32) -> HitReaction {
    if total_damage > 40 {
        HitReaction::Heavy
    } else {
        HitReaction::Light
    }
}

/// Whether one damage event blows the body apart, setting `0x200000` -- the general two-term rule,
/// `total >= total * factor + base` (module doc).
///
/// Both terms are taken explicitly because only ONE of them is ever supplied by data: see
/// [`tears_the_body_apart`], which is the call a caller normally wants.
#[must_use]
pub fn tears_the_body_apart_with(total_damage: i32, base: f32, factor: f32) -> bool {
    // `cvtdq2ps` first, then one `mulss` and one `addss`, then `comiss` -- all single precision,
    // reproduced in the same order and width.
    let total = total_damage as f32;
    total >= total * factor + base
}

/// Whether one damage event blows the body apart, at the shipped constants: `total >= 70`.
///
/// Reads `explosion_damage_base` off the table and pairs it with [`EXPLOSION_DAMAGE_FACTOR`], which
/// no table can override. When this answers `true` the body carries [`super::death::VANISH_BIT`],
/// and dying with that bit set leaves no corpse and drops nothing.
#[must_use]
pub fn tears_the_body_apart(total_damage: i32, inv: &UnitInv) -> bool {
    tears_the_body_apart_with(
        total_damage,
        inv.explosion_damage_base,
        EXPLOSION_DAMAGE_FACTOR,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::ItemCommon;

    fn armor(body: f32, legs: f32, hands: f32, head: f32, rear_amplify: f32) -> ArmorInfo {
        ArmorInfo {
            common: ItemCommon {
                sys_name: "test".to_owned(),
                name: "Test".to_owned(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            weight: 0.0,
            min_rank: 0,
            armor_type: "strike".to_owned(),
            strength: 0,
            slots: 0,
            body,
            legs,
            hands,
            head,
            rear_amplify,
            mp_to_activate: 0,
            suit: "norm".to_owned(),
        }
    }

    /// The four zones read four different columns -- a mutation that collapses two of them onto one
    /// field is caught here.
    #[test]
    fn each_zone_reads_its_own_column() {
        let a = armor(1.0, 0.9, 0.8, 1.5, 2.0);
        assert_eq!(HitZone::Body.multiplier(&a), 1.0);
        assert_eq!(HitZone::Legs.multiplier(&a), 0.9);
        assert_eq!(HitZone::Hands.multiplier(&a), 0.8);
        assert_eq!(HitZone::Head.multiplier(&a), 1.5);
    }

    /// `rear_amplify` multiplies the zone value, and only when the shot came from behind.
    #[test]
    fn a_shot_from_behind_multiplies_by_rear_amplify() {
        let a = armor(1.0, 0.9, 0.8, 1.5, 2.0);
        assert_eq!(armour_multiplier(&a, HitZone::Body, false), 1.0);
        assert_eq!(armour_multiplier(&a, HitZone::Body, true), 2.0);
        assert_eq!(armour_multiplier(&a, HitZone::Hands, true), 1.6);
    }

    /// Falloff subtracts a TENTH of `distance * coefficient`, not the whole product.
    #[test]
    fn falloff_divides_the_distance_term_by_ten() {
        assert_eq!(after_falloff(100.0, 20.0, 5.0), 90.0);
        assert_eq!(after_falloff(100.0, 0.0, 5.0), 100.0);
    }

    /// The clamp floor is zero: a shot far enough out does no damage, it does not heal.
    #[test]
    fn a_shot_beyond_its_range_clamps_to_zero_rather_than_going_negative() {
        let out = amount_after_armour_and_range(10.0, None, HitZone::Body, false, 1000.0, 5.0);
        assert_eq!(out, 0.0);
    }

    /// Order check: armour scales the base BEFORE falloff subtracts, so halving the armour changes
    /// the result by less than the full falloff term would suggest if the order were reversed.
    #[test]
    fn armour_scales_before_falloff_subtracts() {
        let half = armor(0.5, 0.5, 0.5, 0.5, 1.0);
        let got =
            amount_after_armour_and_range(100.0, Some(&half), HitZone::Body, false, 20.0, 5.0);
        // Correct order: 100*0.5 = 50, then 50 - 20*5/10 = 40.
        assert_eq!(got, 40.0);
        // The reversed order would be (100 - 10) * 0.5 = 45, which this must NOT produce.
        assert!((got - 45.0).abs() > 1.0);
    }

    /// Resistance is a percentage, truncated toward zero.
    #[test]
    fn resistance_is_a_percentage_truncated_toward_zero() {
        assert_eq!(resisted(100.0, 0), 100);
        assert_eq!(resisted(100.0, 25), 75);
        assert_eq!(resisted(100.0, 100), 0);
        // 33% off 10 is 6.7, which truncates to 6 rather than rounding to 7.
        assert_eq!(resisted(10.0, 33), 6);
    }

    /// The unclamped case the module doc is about: a resistance past 100 turns damage into healing.
    /// Pinned so a future "surely this should be clamped" edit has to argue with a test.
    #[test]
    fn a_resistance_past_one_hundred_heals_instead_of_hurting() {
        // motty's shipped electric_res of 100 plus electric_implant's +90.
        assert_eq!(resisted(50.0, 190), -45);
    }

    /// Physical flavours never read a resistance at all -- they share the original's single
    /// unresisted branch.
    #[test]
    fn strike_energy_and_explosive_ignore_every_resistance() {
        let all_resistant = Resistances {
            shock: 90,
            electric: 90,
            flame: 90,
        };
        for flavour in [
            DamageType::Strike,
            DamageType::Energy,
            DamageType::Explosive,
        ] {
            assert_eq!(
                route(60.0, flavour, all_resistant),
                DamageOutcome::Health(60),
                "{flavour:?} must be unresisted"
            );
        }
    }

    /// Flame is the only resisted flavour that reaches HP.
    #[test]
    fn flame_reaches_health_but_is_resisted() {
        let r = Resistances {
            flame: 40,
            ..Default::default()
        };
        assert_eq!(
            route(100.0, DamageType::Flame, r),
            DamageOutcome::Health(60)
        );
    }

    /// Shock and electric are reported as unmodelled rather than folded into health -- the port has
    /// no pool for either.
    #[test]
    fn shock_and_electric_are_reported_as_unmodelled_not_applied_to_health() {
        let r = Resistances {
            shock: 50,
            electric: 20,
            flame: 0,
        };
        assert_eq!(
            route(100.0, DamageType::Shock, r),
            DamageOutcome::UnmodelledPool {
                damage_type: DamageType::Shock,
                amount: 50
            }
        );
        assert_eq!(
            route(100.0, DamageType::Electric, r),
            DamageOutcome::UnmodelledPool {
                damage_type: DamageType::Electric,
                amount: 80
            }
        );
    }

    /// `none` and an unlisted spelling do nothing at all.
    #[test]
    fn none_and_unknown_do_nothing() {
        let r = Resistances::default();
        assert_eq!(route(100.0, DamageType::None, r), DamageOutcome::Nothing);
        assert_eq!(route(100.0, DamageType::Unknown, r), DamageOutcome::Nothing);
    }

    /// The shipped constants, matching `unit_inv.rs`'s own value for `explosion_damage_base` (the
    /// file is pinned by the real-data gate in `tests/logic_movepoints.rs`). Only the one field
    /// matters here; the rest are the shipped numbers so nothing reads as arbitrary.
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

    /// The unshipped second term is zero, so the whole rule is a flat `total >= 70`. Pinned as a
    /// value, because the whole reading of `explosion_damage_base` rests on it.
    #[test]
    fn the_unshipped_factor_is_zero() {
        assert_eq!(EXPLOSION_DAMAGE_FACTOR, 0.0);
    }

    /// The threshold at the shipped constants, on both sides and exactly on it -- the comparison is
    /// `>=`, so 70 itself tears the body apart.
    #[test]
    fn seventy_points_in_one_event_tears_the_body_apart() {
        let inv = shipped();
        assert!(!tears_the_body_apart(69, &inv));
        assert!(tears_the_body_apart(70, &inv));
        assert!(tears_the_body_apart(200, &inv));
        assert!(!tears_the_body_apart(0, &inv));
    }

    /// Damage that HEALS (the over-100 resistance case above) is a negative total, and a negative
    /// total is nowhere near the threshold.
    #[test]
    fn a_healing_event_never_tears_the_body_apart() {
        let inv = shipped();
        assert!(!tears_the_body_apart(-90, &inv));
    }

    /// The general two-term rule, exercised with a factor the shipped data cannot supply: at
    /// `factor = 0.5` the threshold doubles, because `total >= total/2 + base` is `total >= 2*base`.
    #[test]
    fn a_nonzero_factor_moves_the_threshold() {
        assert!(!tears_the_body_apart_with(139, 70.0, 0.5));
        assert!(tears_the_body_apart_with(140, 70.0, 0.5));
        // A factor at or above one makes the rule unsatisfiable for positive damage -- the original
        // has no guard against that either.
        assert!(!tears_the_body_apart_with(1_000_000, 70.0, 1.0));
    }

    /// The reaction split, on both sides of the `cmovg` and exactly on it: 40 is still light.
    #[test]
    fn over_forty_points_plays_the_heavy_reaction() {
        assert_eq!(hit_reaction(1), HitReaction::Light);
        assert_eq!(hit_reaction(40), HitReaction::Light);
        assert_eq!(hit_reaction(41), HitReaction::Heavy);
        assert_eq!(hit_reaction(1000), HitReaction::Heavy);
    }

    /// The codes the original pushes, and the fact that they differ from death's own `3`.
    #[test]
    fn the_reaction_codes_are_the_originals() {
        assert_eq!(HitReaction::Light.code(), 4);
        assert_eq!(HitReaction::Heavy.code(), 7);
        assert_ne!(HitReaction::Light.code(), 3);
        assert_ne!(HitReaction::Heavy.code(), 3);
    }
}
