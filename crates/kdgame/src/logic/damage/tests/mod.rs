use super::*;
use crate::logic::items::ItemCommon;
use crate::logic::table::Table;

fn item_common(sys_name: &str) -> ItemCommon {
    ItemCommon {
        sys_name: sys_name.to_owned(),
        name: String::new(),
        basic_cost: 0,
        item_model: String::new(),
        item_shader: String::new(),
        item_width: 0,
        item_height: 0,
        description: String::new(),
    }
}

/// Every damage-carrying column of a weapon row, and NOTHING else the shot reads.
fn weapon_row(
    basic_damage: i32,
    basic_damage_type: DamageType,
    additional_damage: i32,
    additional_damage_type: DamageType,
) -> WeaponInfo {
    WeaponInfo {
        common: item_common("test_weapon"),
        weight: 0.0,
        min_rank: 0,
        hold_type: String::new(),
        strength: 0,
        wisdom: 0,
        caliber: 0.0,
        qty_in_aim_shot: 1,
        qty_in_auto_shot: 1,
        mp_to_shot: 0,
        mp_to_reload: 0,
        basic_damage,
        additional_damage,
        basic_damage_type,
        additional_damage_type,
        range: 0,
        basic_quality: 0,
        basic_accuracy_percent: 0,
        shot_sound: String::new(),
        autoshot_sound: String::new(),
        ammo_load_sound: String::new(),
        hold_model: String::new(),
        flash_effect_name: String::new(),
        barrel: None,
        shell: None,
        max_scatter: 0,
    }
}

fn ammo_row(
    basic_damage: i32,
    basic_damage_type: DamageType,
    additional_damage: i32,
    additional_damage_type: DamageType,
) -> AmmoInfo {
    AmmoInfo {
        common: item_common("test_ammo"),
        caliber: 0.0,
        shells_effect: String::new(),
        basic_damage,
        additional_damage,
        basic_damage_type,
        additional_damage_type,
        range: 0,
        falloff_level: 0,
        damage_falloff: 0,
        basic_quality: 0,
        damage_radius: 0.0,
        trace_effect: String::new(),
        hit_effect: String::new(),
    }
}

/// No armour, no distance -- the block runs on the raw table numbers.
fn block(slots: [DamageSlot; 3], resistances: Resistances) -> BlockOutcome {
    apply_block(slots, None, HitZone::Body, false, 0.0, 0.0, resistances)
}

/// The three slots, each from its own pair of columns -- `sub_5BA9C0`. Every number and type is
/// distinct, so a mutation that swaps two slots or reads the wrong column fails.
#[test]
fn a_shot_builds_three_slots_and_only_the_base_one_is_a_sum() {
    let w = weapon_row(6, DamageType::Energy, 10, DamageType::Shock);
    let a = ammo_row(15, DamageType::Strike, 20, DamageType::Flame);
    let slots = shot_slots(&w, Some(&a));

    assert_eq!(
        slots[0],
        DamageSlot {
            amount: 21,
            damage_type: DamageType::Strike
        }
    );
    assert_eq!(
        slots[1],
        DamageSlot {
            amount: 10,
            damage_type: DamageType::Shock
        }
    );
    assert_eq!(
        slots[2],
        DamageSlot {
            amount: 20,
            damage_type: DamageType::Flame
        }
    );
    // The rejected reading, and the one that had this port dealing no damage at all: the base
    // slot's type is the CARTRIDGE's, never the weapon's.
    assert_ne!(slots[0].damage_type, w.basic_damage_type);
}

/// A weapon whose own `basic_damage_type` is `none` -- 22 of the 49 shipped rows, `k16` among
/// them -- still deals its cartridge's damage. This is the exact defect the three slots fixed.
#[test]
fn a_weapon_typed_none_still_deals_its_cartridges_damage() {
    let w = weapon_row(0, DamageType::None, 0, DamageType::None);
    let a = ammo_row(15, DamageType::Strike, 0, DamageType::None);
    let slots = shot_slots(&w, Some(&a));
    assert!(!slots[0].is_skipped(), "the base slot must survive");

    let out = block(slots, Resistances::default());
    assert_eq!(out.health_lost, 15);
    assert_eq!(out.total, 15);
    assert_ne!(out.health_lost, 0, "the whole point of the fix");
}

/// With no cartridge the base slot keeps the weapon's amount but has no type, so it is skipped.
#[test]
fn without_a_cartridge_the_base_slot_has_no_type_and_deals_nothing() {
    let w = weapon_row(30, DamageType::Strike, 0, DamageType::None);
    let slots = shot_slots(&w, None);
    assert_eq!(
        slots[0].amount, 30,
        "the weapon's own number is still there"
    );
    assert_eq!(slots[0].damage_type, DamageType::None);
    assert!(slots[0].is_skipped());
    assert_eq!(block(slots, Resistances::default()).health_lost, 0);
}

/// The skip test is `amount != 0 && type != 0`, both halves, and `Unknown` counts as type zero
/// because the original's parser clamps anything unlisted to `0`.
#[test]
fn a_slot_is_skipped_on_a_zero_amount_or_a_zero_type() {
    assert!(DamageSlot {
        amount: 0,
        damage_type: DamageType::Strike
    }
    .is_skipped());
    assert!(DamageSlot {
        amount: 5,
        damage_type: DamageType::None
    }
    .is_skipped());
    assert!(DamageSlot {
        amount: 5,
        damage_type: DamageType::Unknown
    }
    .is_skipped());
    assert!(!DamageSlot {
        amount: 5,
        damage_type: DamageType::Strike
    }
    .is_skipped());
    // Negative amounts are not zero, so they are NOT skipped -- `sub_584750` cannot produce one
    // (it clamps at zero), but the test pins the comparison as `!= 0` rather than `<= 0`.
    assert!(!DamageSlot {
        amount: -5,
        damage_type: DamageType::Strike
    }
    .is_skipped());
}

/// The skip test runs AFTER armour and falloff, not on the table number: a slot scaled down to
/// zero is skipped even though its column says 10.
#[test]
fn a_slot_scaled_to_zero_by_range_is_skipped() {
    let slots = [
        DamageSlot {
            amount: 10,
            damage_type: DamageType::Strike,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    // 10 - 200 * 10 / 10 = -190, clamped to 0.
    let out = apply_block(
        slots,
        None,
        HitZone::Body,
        false,
        200.0,
        10.0,
        Resistances::default(),
    );
    assert_eq!(out.slots[0].scaled, 0);
    assert_eq!(out.slots[0].outcome, DamageOutcome::Nothing);
    assert_eq!(out.health_lost, 0);
    assert_eq!(out.total, 0);
}

/// Only the physical flavours reach the block total -- `sub_5844B0` returns zero for the other
/// three even when they do damage. Exhaustive, so a mutation that adds one more flavour fails.
#[test]
fn only_strike_energy_and_explosive_reach_the_block_total() {
    for flavour in [
        DamageType::Strike,
        DamageType::Energy,
        DamageType::Explosive,
    ] {
        assert!(contributes_to_total(flavour), "{flavour:?} must count");
    }
    for flavour in [
        DamageType::Shock,
        DamageType::Electric,
        DamageType::Flame,
        DamageType::None,
        DamageType::Unknown,
    ] {
        assert!(!contributes_to_total(flavour), "{flavour:?} must not count");
    }
}

/// The asymmetry that is the whole point of `apply_block`: the SAME flame amount is unresisted
/// in slot 1 and resisted in slot 3, and slot 1's points reach the total while slot 3's do not.
#[test]
fn the_base_slot_bypasses_resistance_while_the_additional_slots_do_not() {
    let resistances = Resistances {
        flame: 50,
        ..Default::default()
    };
    let in_base = [
        DamageSlot {
            amount: 100,
            damage_type: DamageType::Flame,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    let base = block(in_base, resistances);
    assert_eq!(base.health_lost, 100, "slot 1 is never resisted");
    assert_eq!(base.total, 100, "slot 1 counts whatever its type");

    let in_third = [
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 100,
            damage_type: DamageType::Flame,
        },
    ];
    let third = block(in_third, resistances);
    assert_eq!(third.health_lost, 50, "slot 3 is resisted");
    assert_eq!(third.total, 0, "flame never reaches the total");
    // The rejected symmetric reading: the two slots must NOT agree.
    assert_ne!(base.health_lost, third.health_lost);
    assert_ne!(base.total, third.total);
}

/// A whole realistic block: `mag31` with a shock cartridge -- strike base, shock from the
/// weapon, flame from the ammunition. Every pool is hit differently and the total counts only
/// the base.
#[test]
fn a_three_flavour_block_splits_between_the_pools() {
    let w = weapon_row(6, DamageType::None, 10, DamageType::Shock);
    let a = ammo_row(15, DamageType::Strike, 20, DamageType::Flame);
    let resistances = Resistances {
        shock: 50,
        electric: 0,
        flame: 25,
    };
    let out = block(shot_slots(&w, Some(&a)), resistances);

    // Slot 1: 6 + 15 = 21 strike, straight off the pool.
    assert_eq!(out.slots[0].outcome, DamageOutcome::Health(21));
    assert_eq!(out.slots[0].counted, 21);
    // Slot 2: 10 shock at 50 resistance goes to a pool this port does not model.
    assert_eq!(
        out.slots[1].outcome,
        DamageOutcome::UnmodelledPool {
            damage_type: DamageType::Shock,
            amount: 5
        }
    );
    assert_eq!(out.slots[1].counted, 0);
    // Slot 3: 20 flame at 25 resistance reaches HP.
    assert_eq!(out.slots[2].outcome, DamageOutcome::Health(15));
    assert_eq!(out.slots[2].counted, 0);

    // HP loses the base plus the flame, and nothing of the shock.
    assert_eq!(out.health_lost, 36);
    assert_ne!(out.health_lost, 41, "the shock must not reach HP");
    // The total is the base alone -- so this 36-point hit plays the LIGHT reaction.
    assert_eq!(out.total, 21);
    assert_eq!(hit_reaction(out.total), HitReaction::Light);
}

/// Two physical slots DO add up in the total, which is what makes the tear-apart threshold
/// reachable at all from a single shot.
#[test]
fn physical_slots_add_up_in_the_total() {
    let slots = [
        DamageSlot {
            amount: 40,
            damage_type: DamageType::Strike,
        },
        DamageSlot {
            amount: 35,
            damage_type: DamageType::Energy,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    let out = block(slots, Resistances::default());
    assert_eq!(out.total, 75);
    assert_eq!(out.health_lost, 75);
    assert_eq!(hit_reaction(out.total), HitReaction::Heavy);
}

/// A `type=strike` suit -- the flavour 9 of the 13 shipped rows spell.
fn armor(body: f32, legs: f32, hands: f32, head: f32, rear_amplify: f32) -> ArmorInfo {
    armor_typed("strike", body, legs, hands, head, rear_amplify)
}

fn armor_typed(
    armor_type: &str,
    body: f32,
    legs: f32,
    hands: f32,
    head: f32,
    rear_amplify: f32,
) -> ArmorInfo {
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
        armor_type: armor_type.to_owned(),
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

/// `rear_amplify` multiplies the zone value, and only when the shot came from behind. On a
/// slot the armour IS for, so the type gate is out of the way.
#[test]
fn a_shot_from_behind_multiplies_by_rear_amplify() {
    let a = armor(1.0, 0.9, 0.8, 1.5, 2.0);
    assert_eq!(
        armour_multiplier(&a, HitZone::Body, false, DamageType::Strike),
        1.0
    );
    assert_eq!(
        armour_multiplier(&a, HitZone::Body, true, DamageType::Strike),
        2.0
    );
    assert_eq!(
        armour_multiplier(&a, HitZone::Hands, true, DamageType::Strike),
        1.6
    );
}

// The type gate (`sub_537790`'s first `cmp`) and what `sub_584750` does with its zero.

/// The shipped `armors.txt`, read straight off disk -- the same "skip when the corpus is not
/// mounted" convention `logic/movement.rs`'s species tests use. The point of reading the real
/// file is that the expected numbers then come from the game's own data rather than from this
/// module's idea of it.
fn shipped_armors() -> Option<Table> {
    let base = crate::test_support::paths::game_dir();
    let bytes = crate::shell::Assets::new(base).read_bytes("scripts/logic/armors.txt")?;
    Some(Table::parse("armors.txt", &bytes).expect("armors.txt must parse"))
}

/// One row of the real table, in this module's own shape. Only the columns the damage step
/// reads are carried over; everything else is left at the fixture's neutral values.
fn shipped_row(table: &Table, sys_name: &str) -> ArmorInfo {
    let row = table
        .rows()
        .find(|row| {
            row.required("sys_name")
                .is_ok_and(|name| name.trim() == sys_name)
        })
        .unwrap_or_else(|| panic!("armors.txt must ship a `{sys_name}` row"));
    let column = |name: &str| {
        row.f32(name)
            .unwrap_or_else(|_| panic!("{sys_name}.{name}"))
    };
    armor_typed(
        row.required("type").expect("type").trim(),
        column("body"),
        column("legs"),
        column("hands"),
        column("head"),
        column("rear_amplify"),
    )
}

/// The required real-data case: `nohomoto_sunset` is an `energy` suit, and against a `strike`
/// slot `sub_537790` returns exactly `0.0` -- not its `body` column, not `1.0`.
///
/// Both sides of the boundary are pinned off the SAME row, so the only difference between the
/// two assertions is the slot's flavour.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_energy_suit_returns_exactly_zero_against_a_strike_slot() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let sunset = shipped_row(&table, "nohomoto_sunset");
    assert_eq!(sunset.armor_type, "energy", "the row's own type cell");
    assert_eq!(sunset.body, 0.2, "the row's own body column");

    let mismatched = armour_multiplier(&sunset, HitZone::Body, false, DamageType::Strike);
    let matched = armour_multiplier(&sunset, HitZone::Body, false, DamageType::Energy);
    assert_eq!(mismatched, 0.0, "wrong flavour -- `fldz`");
    assert_eq!(matched, 0.2, "right flavour -- the body column");
    // The rejected reading, and the one this port shipped until now: the zone column applies
    // whatever the slot's flavour is.
    assert_ne!(mismatched, matched);
    assert_ne!(mismatched, 0.2);
}

/// And the consequence, which is the opposite of what a `0.0` multiplier looks like: the slot
/// takes FULL damage, because `sub_584750` keeps its `1.0` when the call returns zero.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_energy_suit_leaves_a_strike_slot_at_full_damage() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let sunset = shipped_row(&table, "nohomoto_sunset");

    let through = amount_after_armour_and_range(
        100.0,
        DamageType::Strike,
        Some(&sunset),
        HitZone::Body,
        false,
        0.0,
        0.0,
    );
    assert_eq!(through, 100.0, "wrong-flavour armour scales by 1.0");
    // The two readings this must NOT be: `0.0` (taking the multiplier literally) and `20.0`
    // (applying the column regardless of type).
    assert_ne!(through, 0.0);
    assert_ne!(through, 20.0);

    let energy = amount_after_armour_and_range(
        100.0,
        DamageType::Energy,
        Some(&sunset),
        HitZone::Body,
        false,
        0.0,
        0.0,
    );
    assert_eq!(energy, 20.0, "the flavour it IS for is cut to a fifth");
}

/// The practical weight of the finding, measured on the shipped table rather than argued: NO
/// row spells any of the other four flavours, so a `shock`, `electric`, `explosive` or `flame`
/// slot meets nothing in the game that reduces it.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn no_shipped_row_protects_against_anything_but_strike_or_energy() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    assert_eq!(table.len(), 13, "the shipped row count");

    let mut strike = 0;
    let mut energy = 0;
    for row in table.rows() {
        let sys_name = row
            .required("sys_name")
            .expect("sys_name")
            .trim()
            .to_owned();
        let suit = shipped_row(&table, &sys_name);
        match suit.armor_type.as_str() {
            "strike" => strike += 1,
            "energy" => energy += 1,
            other => panic!("unexpected armour type `{other}` on `{sys_name}`"),
        }
        for flavour in [
            DamageType::Shock,
            DamageType::Electric,
            DamageType::Explosive,
            DamageType::Flame,
        ] {
            for zone in [HitZone::Head, HitZone::Body, HitZone::Hands, HitZone::Legs] {
                assert_eq!(
                    armour_multiplier(&suit, zone, true, flavour),
                    0.0,
                    "`{sys_name}` must not protect against {flavour:?} on {zone:?}"
                );
            }
        }
    }
    assert_eq!((strike, energy), (9, 4), "the shipped flavour split");
}

/// The gate is checked BEFORE the zone switch and before `rear_amplify`, so a mismatch is zero
/// on every zone and from either side -- `rear_amplify` cannot revive it.
#[test]
fn the_type_gate_runs_ahead_of_the_zone_and_of_rear_amplify() {
    let energy_suit = armor_typed("energy", 0.5, 0.6, 0.7, 0.8, 3.0);
    for zone in [HitZone::Head, HitZone::Body, HitZone::Hands, HitZone::Legs] {
        for from_rear in [false, true] {
            assert_eq!(
                armour_multiplier(&energy_suit, zone, from_rear, DamageType::Strike),
                0.0,
                "{zone:?} from_rear={from_rear}"
            );
        }
    }
    // The same suit on its own flavour still reads its columns and still amplifies from
    // behind, so the zero above is the type gate and not a broken lookup.
    assert_eq!(
        armour_multiplier(&energy_suit, HitZone::Head, true, DamageType::Energy),
        2.4
    );
}

/// `sub_584750` guards on the RETURNED PRODUCT, not on the type comparison: an armour row whose
/// column is literally `0.0` is discarded the same way and lets the whole hit through. No
/// shipped row can reach this (the smallest number in those columns is `0.2`), but a data
/// overlay could, and the guard is reproduced rather than reasoned away.
#[test]
fn a_zero_column_is_discarded_exactly_like_a_wrong_flavour() {
    let perfect = armor(0.0, 1.0, 1.0, 1.0, 1.0);
    assert_eq!(
        armour_multiplier(&perfect, HitZone::Body, false, DamageType::Strike),
        0.0
    );
    let through = amount_after_armour_and_range(
        100.0,
        DamageType::Strike,
        Some(&perfect),
        HitZone::Body,
        false,
        0.0,
        0.0,
    );
    assert_eq!(through, 100.0, "a 0.0 factor never multiplies");
    assert_ne!(through, 0.0, "the reading that would make the suit perfect");
    // A `rear_amplify` of zero does the same thing to a row that otherwise protects.
    let no_rear = armor(0.5, 0.5, 0.5, 0.5, 0.0);
    assert_eq!(
        armour_multiplier(&no_rear, HitZone::Body, true, DamageType::Strike),
        0.0
    );
    assert_eq!(
        armour_multiplier(&no_rear, HitZone::Body, false, DamageType::Strike),
        0.5
    );
}

/// Both loaders fold an unlisted spelling onto `none`'s `0`, so an armour typed with a word the
/// original's ladder does not list protects against a `none` slot and nothing else.
#[test]
fn an_unlisted_armour_spelling_compares_equal_to_none() {
    let odd = armor_typed("plasma", 0.5, 0.5, 0.5, 0.5, 1.0);
    assert_eq!(
        armour_multiplier(&odd, HitZone::Body, false, DamageType::None),
        0.5
    );
    assert_eq!(
        armour_multiplier(&odd, HitZone::Body, false, DamageType::Unknown),
        0.5
    );
    assert_eq!(
        armour_multiplier(&odd, HitZone::Body, false, DamageType::Strike),
        0.0
    );
    // And a `none` suit is the same thing spelled the listed way.
    let none = armor_typed("none", 0.5, 0.5, 0.5, 0.5, 1.0);
    assert_eq!(
        armour_multiplier(&none, HitZone::Body, false, DamageType::Unknown),
        0.5
    );
}

/// The whole point, at block level: ONE shot, one suit, three slots of different flavours, and
/// only the slot the suit is for gets cut. Every number here is exact, and the pre-fix numbers
/// are pinned as the rejected reading.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_energy_suit_cuts_only_the_energy_slot_of_a_three_slot_shot() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let sunset = shipped_row(&table, "nohomoto_sunset");
    let slots = [
        DamageSlot {
            amount: 100,
            damage_type: DamageType::Energy,
        },
        DamageSlot {
            amount: 50,
            damage_type: DamageType::Strike,
        },
        DamageSlot {
            amount: 30,
            damage_type: DamageType::Flame,
        },
    ];
    let out = apply_block(
        slots,
        Some(&sunset),
        HitZone::Body,
        false,
        0.0,
        0.0,
        Resistances::default(),
    );

    assert_eq!(out.slots[0].scaled, 20, "energy meets the 0.2 body column");
    assert_eq!(
        out.slots[1].scaled, 50,
        "strike passes an energy suit whole"
    );
    assert_eq!(out.slots[2].scaled, 30, "so does flame");
    assert_eq!(out.health_lost, 100);
    assert_eq!(out.total, 70, "energy + strike; flame never counts");
    assert!(tears_the_body_apart(out.total, &shipped()));
    // What the port produced while armour ignored the slot's type: every slot scaled by 0.2.
    assert_ne!(out.health_lost, 36);
    assert_ne!(out.total, 30);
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
    let out = amount_after_armour_and_range(
        10.0,
        DamageType::Strike,
        None,
        HitZone::Body,
        false,
        1000.0,
        5.0,
    );
    assert_eq!(out, 0.0);
}

/// Order check: armour scales the base BEFORE falloff subtracts, so halving the armour changes
/// the result by less than the full falloff term would suggest if the order were reversed.
#[test]
fn armour_scales_before_falloff_subtracts() {
    let half = armor(0.5, 0.5, 0.5, 0.5, 1.0);
    let got = amount_after_armour_and_range(
        100.0,
        DamageType::Strike,
        Some(&half),
        HitZone::Body,
        false,
        20.0,
        5.0,
    );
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

/// The bare-body fallback is `armors.txt`'s `base` line, field for field
/// (`[ДАН]`: strike 1.0/0.9/0.8/1.5, rear 2.0). A port that "simplifies" it to no armour
/// at all erases the original's bare-head penalty.
#[test]
fn the_bare_body_row_is_the_shipped_base_line() {
    let bare = bare_body_armor();
    assert_eq!(bare.armor_type, "strike");
    assert_eq!(
        (bare.body, bare.legs, bare.hands, bare.head),
        (1.0, 0.9, 0.8, 1.5)
    );
    assert_eq!(bare.rear_amplify, 2.0);
}

/// The fallback in action: a bare body takes HALF AGAIN a strike in the head, and double
/// from behind -- the original's `sub_584750` `base` substitution, which is what makes the
/// owner's «убивает с первого раза в любую броню» headshots real.
#[test]
fn a_bare_body_takes_amplified_damage_in_the_head_and_from_behind() {
    let bare = bare_body_armor();
    let empty = || DamageSlot {
        amount: 0,
        damage_type: DamageType::None,
    };
    let slots = [
        DamageSlot {
            amount: 10,
            damage_type: DamageType::Strike,
        },
        empty(),
        empty(),
    ];

    let front = apply_block(
        slots,
        Some(&bare),
        HitZone::Head,
        false,
        0.0,
        0.0,
        Resistances::default(),
    );
    assert_eq!(front.health_lost, 15, "10 * 1.5 in a bare head");
    assert_eq!(front.slots[0].base, 10, "the raw figure stays visible");

    let rear = apply_block(
        slots,
        Some(&bare),
        HitZone::Head,
        true,
        0.0,
        0.0,
        Resistances::default(),
    );
    assert_eq!(rear.health_lost, 30, "10 * 1.5 * 2.0 from behind");
}
