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

use super::items::{ArmorInfo, DamageType};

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
}
