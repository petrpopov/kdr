use super::*;
use crate::logic::items::{DamageType, ItemCommon};

/// The display `name` is deliberately DIFFERENT from `sys_name`: every test that checks which
/// of the two ends up in a `Carried` would pass on an implementation that copied the wrong one
/// if the helper made them equal.
fn common(sys_name: &str) -> ItemCommon {
    ItemCommon {
        sys_name: sys_name.to_owned(),
        name: format!("display of {sys_name}"),
        basic_cost: 0,
        item_model: String::new(),
        item_shader: String::new(),
        item_width: 0,
        item_height: 0,
        description: String::new(),
    }
}

fn weapon_info(sys_name: &str, basic_damage: i32) -> WeaponInfo {
    WeaponInfo {
        common: common(sys_name),
        weight: 0.0,
        min_rank: 0,
        hold_type: String::new(),
        strength: 0,
        wisdom: 0,
        caliber: 0.0,
        qty_in_aim_shot: 0,
        qty_in_auto_shot: 0,
        mp_to_shot: 0,
        mp_to_reload: 0,
        basic_damage,
        additional_damage: 0,
        basic_damage_type: DamageType::None,
        additional_damage_type: DamageType::None,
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

fn ammo_info(sys_name: &str) -> AmmoInfo {
    AmmoInfo {
        common: common(sys_name),
        caliber: 0.0,
        shells_effect: String::new(),
        basic_damage: 0,
        additional_damage: 0,
        basic_damage_type: DamageType::None,
        additional_damage_type: DamageType::None,
        range: 0,
        falloff_level: 0,
        damage_falloff: 0,
        basic_quality: 0,
        damage_radius: 0.0,
        trace_effect: String::new(),
        hit_effect: String::new(),
    }
}

fn armor_info(sys_name: &str) -> ArmorInfo {
    ArmorInfo {
        common: common(sys_name),
        weight: 0.0,
        min_rank: 0,
        armor_type: String::new(),
        strength: 0,
        slots: 0,
        body: 0.0,
        legs: 0.0,
        hands: 0.0,
        head: 0.0,
        rear_amplify: 0.0,
        mp_to_activate: 0,
        suit: String::new(),
    }
}

fn equipment_info(sys_name: &str) -> EquipmentInfo {
    EquipmentInfo {
        common: common(sys_name),
        weight: 0.0,
        min_rank: 0,
        equipment_type: String::new(),
        hold_type: String::new(),
        wisdom: None,
        status: String::new(),
        mp_to_activate: None,
        basic_effect: None,
        charge: None,
        range: None,
        basic_effect_type: String::new(),
        hold_model: String::new(),
        effects_visuals: String::new(),
    }
}

fn grenade_info(sys_name: &str) -> GrenadeInfo {
    GrenadeInfo {
        common: common(sys_name),
        weight: 0.0,
        min_rank: 0,
        strength: 0,
        wisdom: 0,
        mp_to_activate: 0,
        range: 0,
        basic_damage: 0,
        additional_damage: 0,
        basic_damage_type: DamageType::None,
        additional_damage_type: DamageType::None,
        hold_model: String::new(),
        trace_effect: String::new(),
        hit_effect: String::new(),
    }
}

#[test]
fn all_ten_variants_map_to_their_own_carried_variant() {
    let weapon = weapon_info("ak74", 15);
    let ammo = ammo_info("nato_556");
    let armor = armor_info("kevlar_vest");
    let implant = equipment_info("neural_link");
    let cam = equipment_info("optical_cam");
    let shield = equipment_info("energy_shield");
    let scanner = equipment_info("bio_scanner");
    let grenade = grenade_info("frag_grenade");

    assert_eq!(
        Carried::from_instance(&ItemInstance::Key("old_key".to_owned())),
        Carried::Key("old_key".to_owned())
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Money(Some(500))),
        Carried::Money(Some(500))
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Implant(&implant)),
        Carried::Implant("neural_link".to_owned())
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Camera(&cam)),
        Carried::Camera("optical_cam".to_owned())
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Shield(&shield)),
        Carried::Shield("energy_shield".to_owned())
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Weapon {
            weapon: &weapon,
            ammo: Some(&ammo),
            rounds: Some(30),
        }),
        Carried::Weapon {
            weapon: "ak74".to_owned(),
            ammo: Some("nato_556".to_owned()),
            rounds: Some(30),
        }
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Ammo {
            ammo: &ammo,
            count: Some(60),
        }),
        Carried::Ammo {
            ammo: "nato_556".to_owned(),
            count: Some(60),
        }
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Armor(&armor)),
        Carried::Armor("kevlar_vest".to_owned())
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Scanner(&scanner)),
        Carried::Scanner("bio_scanner".to_owned())
    );
    assert_eq!(
        Carried::from_instance(&ItemInstance::Grenade(&grenade)),
        Carried::Grenade("frag_grenade".to_owned())
    );
}

#[test]
fn sys_name_comes_from_sys_name_not_from_name() {
    let mut info = equipment_info("stealth_implant");
    info.common.name = "Stealth Implant Display".to_owned();
    let carried = Carried::from_instance(&ItemInstance::Implant(&info));
    assert_eq!(carried.sys_name(), Some("stealth_implant"));
    assert_ne!(
        carried.sys_name(),
        Some("Stealth Implant Display"),
        "must pick sys_name, not name"
    );
}

#[test]
fn sys_name_is_none_for_key_and_money() {
    let key = Carried::Key("cell_key".to_owned());
    assert!(key.sys_name().is_none(), "Key has no table-backed name");
    let money = Carried::Money(Some(100));
    assert!(money.sys_name().is_none(), "Money has no table-backed name");
}

#[test]
fn weapon_carries_loaded_ammo_and_rounds() {
    let carried = Carried::Weapon {
        weapon: "rifle".to_owned(),
        ammo: Some("ap_rounds".to_owned()),
        rounds: Some(7),
    };
    assert_eq!(carried.sys_name(), Some("rifle"));
    match &carried {
        Carried::Weapon { ammo, rounds, .. } => {
            assert_eq!(*ammo, Some("ap_rounds".to_owned()));
            assert_eq!(*rounds, Some(7));
        }
        _ => unreachable!(),
    }

    let empty = Carried::Weapon {
        weapon: "rifle".to_owned(),
        ammo: None,
        rounds: None,
    };
    match &empty {
        Carried::Weapon { ammo, rounds, .. } => {
            assert_eq!(*ammo, None);
            assert_eq!(*rounds, None);
        }
        _ => unreachable!(),
    }
}

#[test]
fn weapon_lookup_finds_record_in_table_and_returns_none_for_missing_name() {
    let mut tables = ItemTables::default();
    let w = weapon_info("du", 42);
    tables.weapons.insert("du".to_owned(), w);

    let carried = Carried::Weapon {
        weapon: "du".to_owned(),
        ammo: None,
        rounds: None,
    };
    let found = carried.weapon(&tables);
    assert!(found.is_some());
    assert_eq!(found.unwrap().basic_damage, 42);

    let missing = Carried::Weapon {
        weapon: "no_such_gun".to_owned(),
        ammo: None,
        rounds: None,
    };
    assert!(missing.weapon(&tables).is_none());
}

#[test]
fn weapon_lookup_rejects_non_weapon_variants_even_if_name_matches() {
    let mut tables = ItemTables::default();
    let w = weapon_info("shared_name", 10);
    tables.weapons.insert("shared_name".to_owned(), w);

    let armor = Carried::Armor("shared_name".to_owned());
    assert!(
        armor.weapon(&tables).is_none(),
        "Armor variant must not resolve through weapons table"
    );

    let grenade = Carried::Grenade("shared_name".to_owned());
    assert!(
        grenade.weapon(&tables).is_none(),
        "Grenade variant must not resolve through weapons table"
    );
}

#[test]
fn ammo_lookup_works_for_weapon_with_ammo_and_for_ammo_item() {
    let mut tables = ItemTables::default();
    let a = ammo_info("small_battery");
    tables.ammunition.insert("small_battery".to_owned(), a);

    let weapon_with = Carried::Weapon {
        weapon: "pistol".to_owned(),
        ammo: Some("small_battery".to_owned()),
        rounds: Some(12),
    };
    assert!(weapon_with.ammo(&tables).is_some());

    let weapon_without = Carried::Weapon {
        weapon: "pistol".to_owned(),
        ammo: None,
        rounds: None,
    };
    assert!(weapon_without.ammo(&tables).is_none());

    let ammo_item = Carried::Ammo {
        ammo: "small_battery".to_owned(),
        count: Some(30),
    };
    assert!(ammo_item.ammo(&tables).is_some());
}

#[test]
fn equipment_lookup_works_for_all_four_variants() {
    let mut tables = ItemTables::default();
    let eq = equipment_info("scope");
    tables.equipment.insert("scope".to_owned(), eq);

    assert!(Carried::Implant("scope".to_owned())
        .equipment(&tables)
        .is_some());
    assert!(Carried::Camera("scope".to_owned())
        .equipment(&tables)
        .is_some());
    assert!(Carried::Shield("scope".to_owned())
        .equipment(&tables)
        .is_some());
    assert!(Carried::Scanner("scope".to_owned())
        .equipment(&tables)
        .is_some());
    assert!(
        Carried::Weapon {
            weapon: "scope".to_owned(),
            ammo: None,
            rounds: None,
        }
        .equipment(&tables)
        .is_none(),
        "Weapon variant must not resolve through equipment table"
    );
}

#[test]
fn carry_preserves_slot_indices_exactly() {
    let mut tables = ItemTables::default();
    let w = weapon_info("du", 0);
    let a = ammo_info("bullet");
    let arm = armor_info("vest");
    tables.weapons.insert("du".to_owned(), w);
    tables.ammunition.insert("bullet".to_owned(), a);
    tables.armors.insert("vest".to_owned(), arm);

    let mut inv = Inventory::new();
    let wi = ItemInstance::Weapon {
        weapon: tables.weapons.get("du").unwrap(),
        ammo: Some(tables.ammunition.get("bullet").unwrap()),
        rounds: Some(30),
    };
    let ai = ItemInstance::Ammo {
        ammo: tables.ammunition.get("bullet").unwrap(),
        count: Some(60),
    };
    let ar = ItemInstance::Armor(tables.armors.get("vest").unwrap());

    inv.place(3, wi);
    inv.place(9, ai);
    inv.place(20, ar);

    let loadout = Loadout {
        inventory: inv,
        unresolved: Vec::new(),
        unknown_names: Vec::new(),
        overflow: Vec::new(),
    };
    let carried = carry(&loadout);

    assert_eq!(carried.slot_count(), loadout.inventory.slot_count());
    assert_eq!(
        carried.slot(3),
        Some(&Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("bullet".to_owned()),
            rounds: Some(30),
        })
    );
    assert_eq!(
        carried.slot(9),
        Some(&Carried::Ammo {
            ammo: "bullet".to_owned(),
            count: Some(60),
        })
    );
    assert_eq!(carried.slot(20), Some(&Carried::Armor("vest".to_owned())));
    assert!(carried.slot(0).is_none());
    assert!(carried.slot(4).is_none());
    assert!(carried.slot(19).is_none());
    assert!(carried.slot(21).is_none());
}

#[test]
fn weapon_in_hands_takes_first_weapon_from_hands_group() {
    let mut tables = ItemTables::default();
    let hands_weapon = weapon_info("du", 42);
    let backpack_weapon = weapon_info("mag31", 99);
    tables.weapons.insert("du".to_owned(), hands_weapon);
    tables.weapons.insert("mag31".to_owned(), backpack_weapon);

    let mut inv = Inventory::new();
    inv.insert(
        Group::Hands,
        Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: None,
            rounds: None,
        },
    )
    .expect("hands not full");
    inv.insert(
        Group::Backpack,
        Carried::Weapon {
            weapon: "mag31".to_owned(),
            ammo: None,
            rounds: None,
        },
    )
    .expect("backpack not full");

    let result = weapon_in_hands(&inv, &tables);
    assert!(result.is_some());
    let w = result.unwrap();
    assert_eq!(w.basic_damage, 42);

    assert_ne!(w.basic_damage, 99, "must not return the backpack weapon");
}

#[test]
fn weapon_in_hands_returns_none_for_empty_hands_non_weapon_and_unknown_name() {
    let tables = ItemTables::default();

    let empty_inv = Inventory::new();
    assert!(
        weapon_in_hands(&empty_inv, &tables).is_none(),
        "empty hands yield None"
    );

    let mut armor_inv = Inventory::new();
    armor_inv
        .insert(Group::Hands, Carried::Armor("vest".to_owned()))
        .expect("hands not full");
    assert!(
        weapon_in_hands(&armor_inv, &tables).is_none(),
        "non-weapon in hands yields None"
    );

    let mut unknown_inv = Inventory::new();
    unknown_inv
        .insert(
            Group::Hands,
            Carried::Weapon {
                weapon: "no_such_gun".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("hands not full");
    assert!(
        weapon_in_hands(&unknown_inv, &tables).is_none(),
        "weapon name absent from table yields None"
    );
}
/// The two variants the first revision of this module did not carry at all -- it closed them
/// with `unreachable!()`, which is a panic in live code on an item `equip` really does produce.
#[test]
fn a_medikit_and_an_info_record_are_carried_like_everything_else() {
    let kit = equipment_info("first_aid");
    let instance = ItemInstance::Medikit {
        equipment: &kit,
        charge: Some(3),
    };
    let carried = Carried::from_instance(&instance);
    assert_eq!(
        carried,
        Carried::Medikit {
            equipment: "first_aid".to_owned(),
            charge: Some(3),
        }
    );
    assert_eq!(carried.sys_name(), Some("first_aid"));

    // A medikit resolves through the SAME equipment table implants and scanners use.
    let mut tables = ItemTables::default();
    tables.equipment.insert("first_aid".to_owned(), kit);
    assert!(carried.equipment(&tables).is_some());
    assert!(carried.weapon(&tables).is_none());

    let info = ItemInstance::Info {
        category: InfoCategory::Human,
        key: "who_is_who".to_owned(),
    };
    let carried = Carried::from_instance(&info);
    assert_eq!(
        carried,
        Carried::Info {
            category: InfoCategory::Human,
            key: "who_is_who".to_owned(),
        }
    );
    // No table backs an encyclopedia key -- it has no `sys_name` at all.
    assert_eq!(carried.sys_name(), None);
}

/// The reload names its weapon by SLOT, so the gun the quick-access cursor is
/// on reloads even when it is in the BACKPACK — `sub_566AD0` opens with
/// `sub_516A10(storage, 1)`, the active item, not with a scan of the hands.
#[test]
fn a_weapon_outside_the_hands_reloads_through_its_own_slot() {
    let tables = reload_tables();
    let mut inventory = Inventory::new();
    let gun_slot = inventory
        .insert(
            Group::Backpack,
            Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: Some("standart_shell".to_owned()),
                rounds: Some(2),
            },
        )
        .expect("the backpack grows");
    let box_slot = inventory
        .insert(
            Group::Backpack,
            Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(30),
            },
        )
        .expect("the backpack grows");
    assert_ne!(gun_slot, 3, "the fixture's gun is NOT in the hands");

    assert!(can_reload(&inventory, &tables, gun_slot));
    assert!(
        !can_reload(&inventory, &tables, 3),
        "and the empty hands are still refused -- the slot is the argument, not a hint"
    );
    let done = reload(&mut inventory, &tables, gun_slot).expect("a compatible box beside it");
    assert_eq!(done.weapon_slot, gun_slot);
    assert_eq!((done.before, done.after), (2, 5));
    assert_eq!(done.drawn_from, vec![(box_slot, 3)]);
    assert_eq!(reload(&mut inventory, &tables, 3), None, "nothing in hand");
}

/// The eleven classes, each pinned to its EXACT value.
///
/// Not "distinct" and not "a power of two": the numbers themselves, because a mask is a
/// bitwise AND and a permuted table would still be one-to-one. The bits are the disassembled
/// `push <imm>` of each `*Info` constructor.
#[test]
fn every_carried_variant_reports_its_own_class_bit() {
    let cases: [(Carried, i32); 12] = [
        (
            Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: None,
                rounds: None,
            },
            1,
        ),
        (
            Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(1),
            },
            2,
        ),
        (Carried::Grenade("handy_grenade".to_owned()), 4),
        (Carried::Implant("link".to_owned()), 8),
        (Carried::Armor("base".to_owned()), 16),
        (
            Carried::Medikit {
                equipment: "standart_medikit".to_owned(),
                charge: None,
            },
            32,
        ),
        (Carried::Money(Some(10)), 64),
        (Carried::Key("old_key".to_owned()), 128),
        (Carried::Camera("handycam".to_owned()), 256),
        (Carried::Shield("standart_shield".to_owned()), 512),
        (Carried::Scanner("termoscanner".to_owned()), 1024),
        // The twelfth variant is the port's own: an encyclopedia record is not a `Thing` in the
        // original and has no `ThingInfo`, so it has no class and no mask can find it.
        (
            Carried::Info {
                category: InfoCategory::Human,
                key: "who".to_owned(),
            },
            0,
        ),
    ];
    let mut union = 0;
    for (item, bit) in &cases {
        assert_eq!(item.class_bit(), *bit, "{item:?}");
        assert!(item.matches_class(*bit) == (*bit != 0));
        assert!(
            item.matches_class(class::ANY) == (*bit != 0),
            "`2047` passes every real class and nothing else"
        );
        union |= *bit;
    }
    assert_eq!(union, class::ANY, "the eleven bits ARE 2047");
    assert_eq!(class::THROWN, 772, "4 | 256 | 512");

    // The two masks the shot path lives on, both ways round.
    let gun = &cases[0].0;
    let kit = &cases[5].0;
    assert!(gun.matches_class(class::WEAPON));
    assert!(!gun.matches_class(class::MEDIKIT));
    assert!(kit.matches_class(class::MEDIKIT));
    assert!(!kit.matches_class(class::WEAPON));
    // A grenade is thrown, a camera and a shield are thrown too -- and a scanner is not.
    assert!(cases[2].0.matches_class(class::THROWN));
    assert!(cases[8].0.matches_class(class::THROWN));
    assert!(cases[9].0.matches_class(class::THROWN));
    assert!(!cases[10].0.matches_class(class::THROWN));
}

/// 2026-08-14 ≙ `sub_52D0E0` case 3: six classes fit in the hands and five do not.
///
/// The five refusals are the whole point -- they are what keeps cartridges, keys, armour,
/// implants and money out of the quick-access ring.
#[test]
fn only_six_classes_fit_in_the_hands() {
    let fits = [
        Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: None,
            rounds: None,
        },
        Carried::Grenade("handy_grenade".to_owned()),
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: None,
        },
        Carried::Camera("handycam".to_owned()),
        Carried::Shield("standart_shield".to_owned()),
        Carried::Scanner("termoscanner".to_owned()),
    ];
    for item in &fits {
        assert!(
            fits_in_hands(item),
            "{item:?} is in the whitelist of group 3"
        );
    }
    let refused = [
        Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(1),
        },
        Carried::Implant("link".to_owned()),
        Carried::Armor("base".to_owned()),
        Carried::Money(Some(10)),
        Carried::Key("old_key".to_owned()),
        Carried::Info {
            category: InfoCategory::Human,
            key: "who".to_owned(),
        },
    ];
    for item in &refused {
        assert!(
            !fits_in_hands(item),
            "{item:?} must never be a stop of the quick-access ring"
        );
    }
    assert_eq!(fits.len(), 6, "the whitelist is exactly six long");
}

/// [`armed_slot`] must report the SLOT, not just "there is a weapon": the number is what
/// [`spend_rounds`] writes through. `Group::Hands` is slot 3 alone
/// ([`super::super::death::GROUP_STARTS`]), so the expected value is exact.
#[test]
fn the_armed_slot_is_the_hands_slot_and_carries_its_magazine() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("du".to_owned(), weapon_info("du", 0));

    let mut inv = Inventory::new();
    inv.insert(
        Group::Hands,
        Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: None,
            rounds: Some(12),
        },
    )
    .expect("hands not full");
    assert_eq!(armed_slot(&inv, &tables), Some((3, Some(12))));

    // A weapon the table no longer carries is not a weapon here, exactly as
    // `weapon_in_hands_with_ammo` already rules.
    let mut orphan = Inventory::new();
    orphan
        .insert(
            Group::Hands,
            Carried::Weapon {
                weapon: "deleted_row".to_owned(),
                ammo: None,
                rounds: Some(12),
            },
        )
        .expect("hands not full");
    assert_eq!(armed_slot(&orphan, &tables), None);
}

/// `AmmoDec`'s write, on both sides of the floor `sub_51FA60` imposes: an ordinary debit
/// subtracts exactly, and an over-debit lands on zero rather than going negative.
#[test]
fn spending_rounds_subtracts_exactly_and_floors_at_zero() {
    let mut inv = Inventory::new();
    inv.place(
        3,
        Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("bullet".to_owned()),
            rounds: Some(7),
        },
    );
    assert_eq!(spend_rounds(&mut inv, 3, 1), Some(6));
    assert_eq!(spend_rounds(&mut inv, 3, 5), Some(1));
    assert_eq!(spend_rounds(&mut inv, 3, 4), Some(0));
    assert_ne!(
        inv.slot(3),
        Some(&Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("bullet".to_owned()),
            rounds: Some(-3),
        }),
        "an over-debit must floor, not underflow"
    );
    // The cartridge NAME survives an empty magazine: this port does not model
    // `sub_53BCF0(weapon, 0)`, the original's destruction of the spent magazine object.
    assert_eq!(
        inv.slot(3),
        Some(&Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("bullet".to_owned()),
            rounds: Some(0),
        })
    );
}

/// An untracked magazine and a non-weapon slot are both refused, and neither is written.
#[test]
fn spending_rounds_refuses_an_untracked_magazine_and_a_non_weapon() {
    let mut inv = Inventory::new();
    inv.place(
        3,
        Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: None,
            rounds: None,
        },
    );
    inv.place(2, Carried::Armor("vest".to_owned()));
    assert_eq!(spend_rounds(&mut inv, 3, 1), None);
    assert_eq!(
        inv.slot(3),
        Some(&Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: None,
            rounds: None,
        })
    );
    assert_eq!(spend_rounds(&mut inv, 2, 1), None);
    assert_eq!(inv.slot(2), Some(&Carried::Armor("vest".to_owned())));
    assert_eq!(spend_rounds(&mut inv, 999, 1), None);
}

// Reload -- `sub_566AD0` (the predicate) and `sub_568A90` (the action).
//
// The fixtures are the SHIPPED numbers, so every expected value below comes from
// `Scripts/Logic/*.txt` rather than from this port: `du` is a 0.4 pistol whose magazine holds
// 5 (`basic_quality`), `standart_shell` is a 0.4 cartridge that stacks 30 to the box, and
// `standart_police_shell` is the 0.6 cartridge no 0.4 weapon can take.

fn gun(sys_name: &str, caliber: f32, capacity: i32, mp_to_reload: i32) -> WeaponInfo {
    let mut weapon = weapon_info(sys_name, 0);
    weapon.caliber = caliber;
    weapon.basic_quality = capacity;
    weapon.mp_to_reload = mp_to_reload;
    weapon
}

fn cartridge(sys_name: &str, caliber: f32, stack_cap: i32) -> AmmoInfo {
    let mut ammo = ammo_info(sys_name);
    ammo.caliber = caliber;
    ammo.basic_quality = stack_cap;
    ammo
}

/// `du` + its two shipped cartridges, plus a 0.6 one it cannot take.
fn reload_tables() -> ItemTables {
    let mut tables = ItemTables::default();
    tables.weapons.insert("du".to_owned(), gun("du", 0.4, 5, 1));
    tables
        .weapons
        .insert("mark8".to_owned(), gun("mark8", 1.1, 100, 8));
    tables.ammunition.insert(
        "standart_shell".to_owned(),
        cartridge("standart_shell", 0.4, 30),
    );
    tables.ammunition.insert(
        "advanced_shell".to_owned(),
        cartridge("advanced_shell", 0.4, 30),
    );
    tables.ammunition.insert(
        "standart_police_shell".to_owned(),
        cartridge("standart_police_shell", 0.6, 64),
    );
    tables
}

fn armed(weapon: &str, ammo: Option<&str>, rounds: Option<i32>) -> Inventory<Carried> {
    let mut inventory = Inventory::new();
    inventory.place(
        3,
        Carried::Weapon {
            weapon: weapon.to_owned(),
            ammo: ammo.map(str::to_owned),
            rounds,
        },
    );
    inventory
}

/// A box of ammunition in the backpack. `Inventory::new` hands out exactly [`FIXED_SLOTS`]
/// slots and the backpack starts at the first index past them, so the pack has to GROW --
/// `place` would silently refuse. `slot` is asserted rather than passed, so a reader of the
/// expectations below can see which index each box got.
fn stack(inventory: &mut Inventory<Carried>, slot: usize, ammo: &str, count: i32) {
    let landed = inventory
        .insert(
            Group::Backpack,
            Carried::Ammo {
                ammo: ammo.to_owned(),
                count: Some(count),
            },
        )
        .expect("the backpack grows rather than filling up");
    assert_eq!(landed, slot, "backpack slots are handed out in order");
}

fn magazine(inventory: &Inventory<Carried>) -> (Option<String>, Option<i32>) {
    match inventory.slot(3) {
        Some(Carried::Weapon { ammo, rounds, .. }) => (ammo.clone(), *rounds),
        _ => (None, None),
    }
}

/// The whole point of `sub_568A90`: it fills to the CAPACITY, taking only what it needs, and
/// it does not move "a magazine".
///
/// `du` holds 5; the gun has 2 left and a box of 30 in the backpack. The original takes 3.
/// The rejected readings are pinned by name: "the whole stack moves in" (30 in the gun) and
/// "a fresh magazine replaces the old one" (5 in the gun, 30 still in the box).
#[test]
fn a_reload_fills_to_the_capacity_and_takes_only_what_it_needs() {
    let tables = reload_tables();
    let mut inventory = armed("du", Some("standart_shell"), Some(2));
    stack(&mut inventory, 22, "standart_shell", 30);

    assert!(can_reload(&inventory, &tables, 3));
    let done = reload(&mut inventory, &tables, 3).expect("a compatible box is in the backpack");
    assert_eq!((done.weapon_slot, done.before, done.after), (3, 2, 5));
    assert_eq!(done.ammo, "standart_shell");
    assert_eq!(done.drawn_from, vec![(22, 3)]);
    assert!(done.emptied.is_empty());
    assert_eq!(
        magazine(&inventory),
        (Some("standart_shell".to_owned()), Some(5))
    );
    assert_eq!(
        inventory.slot(22),
        Some(&Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(27),
        })
    );

    assert_ne!(
        magazine(&inventory).1,
        Some(30),
        "the rejected reading: the whole stack is moved into the gun"
    );
    assert_ne!(
        done.drawn_from,
        vec![(22, 5)],
        "the rejected reading: a full magazine's worth is taken however much is already loaded"
    );
    // And the reload is now refused, because the magazine has reached the capacity.
    assert!(!can_reload(&inventory, &tables, 3));
}

/// The loop, on both sides of "one stack is enough".
///
/// A `mark8` holds 100. With three 1.1 boxes of 30 it drains the first two whole and takes 40
/// of the third, in slot order, and stops there -- a single pass, four stacks touched, one of
/// which is only partly drained. With only two boxes it drains both and stops short.
#[test]
fn one_press_drains_several_stacks_and_stops_at_the_capacity() {
    let mut tables = reload_tables();
    tables.ammunition.insert(
        "small_battery".to_owned(),
        cartridge("small_battery", 1.1, 100),
    );

    let mut inventory = armed("mark8", Some("small_battery"), Some(0));
    stack(&mut inventory, 22, "small_battery", 30);
    stack(&mut inventory, 23, "small_battery", 30);
    stack(&mut inventory, 24, "small_battery", 60);
    let done = reload(&mut inventory, &tables, 3).expect("three compatible boxes");
    assert_eq!(done.after, 100);
    assert_eq!(done.drawn_from, vec![(22, 30), (23, 30), (24, 40)]);
    assert_eq!(done.emptied, vec![22, 23]);
    assert!(inventory.slot(22).is_none(), "an emptied stack is removed");
    assert!(inventory.slot(23).is_none());
    assert_eq!(
        inventory.slot(24),
        Some(&Carried::Ammo {
            ammo: "small_battery".to_owned(),
            count: Some(20),
        }),
        "a partly drained stack stays with what is left"
    );
    assert_ne!(
        done.drawn_from.len(),
        1,
        "the rejected reading: one press draws from one stack only"
    );

    // The other side: not enough in the inventory to fill it, so the pass ends with the
    // magazine SHORT and every stack gone.
    let mut short = armed("mark8", Some("small_battery"), Some(0));
    stack(&mut short, 22, "small_battery", 30);
    stack(&mut short, 23, "small_battery", 30);
    let done = reload(&mut short, &tables, 3).expect("two compatible boxes");
    assert_eq!(done.after, 60);
    assert_eq!(done.emptied, vec![22, 23]);
    assert!(short.slot(22).is_none() && short.slot(23).is_none());
    // ... and with nothing left to draw from, the button goes dead even though the gun is not
    // full: `sub_566AD0`'s walk finds no compatible stack.
    assert!(!can_reload(&short, &tables, 3));
    assert_eq!(reload(&mut short, &tables, 3), None);
}

/// The "no magazine" branch, on both sides of `stack > capacity`.
///
/// `du` holds 5. A box of 30 is SPLIT: 5 into the gun, 25 left behind. A box of 3 is moved
/// WHOLE and leaves the inventory -- and the gun then holds 3, not 5, which is what "the stack
/// becomes the magazine" means.
#[test]
fn an_empty_weapon_splits_a_big_stack_and_swallows_a_small_one() {
    let tables = reload_tables();

    let mut big = armed("du", None, None);
    stack(&mut big, 22, "standart_shell", 30);
    let done = reload(&mut big, &tables, 3).expect("a compatible box");
    assert_eq!((done.before, done.after), (0, 5));
    assert_eq!(done.drawn_from, vec![(22, 5)]);
    assert!(done.emptied.is_empty(), "the stack was split, not consumed");
    assert_eq!(magazine(&big), (Some("standart_shell".to_owned()), Some(5)));
    assert_eq!(
        big.slot(22),
        Some(&Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(25),
        })
    );

    let mut small = armed("du", None, None);
    stack(&mut small, 22, "standart_shell", 3);
    let done = reload(&mut small, &tables, 3).expect("a compatible box");
    assert_eq!(done.after, 3);
    assert_eq!(done.emptied, vec![22]);
    assert!(small.slot(22).is_none());
    assert_eq!(
        magazine(&small),
        (Some("standart_shell".to_owned()), Some(3))
    );
    assert_ne!(
        magazine(&small).1,
        Some(5),
        "a stack smaller than the magazine does not top itself up out of nowhere"
    );

    // Exactly at the boundary: a stack the size of the magazine is the WHOLE-stack branch
    // (`count > capacity` is strict), so it leaves the inventory rather than being split.
    let mut exact = armed("du", None, None);
    stack(&mut exact, 22, "standart_shell", 5);
    let done = reload(&mut exact, &tables, 3).expect("a compatible box");
    assert_eq!(done.after, 5);
    assert_eq!(done.emptied, vec![22]);
    assert!(exact.slot(22).is_none());
}

/// A magazine of a DIFFERENT cartridge is skipped, never swapped -- and the pass goes on to
/// find the matching stack behind it.
#[test]
fn a_loaded_weapon_ignores_every_cartridge_but_its_own() {
    let tables = reload_tables();
    let mut inventory = armed("du", Some("advanced_shell"), Some(1));
    stack(&mut inventory, 22, "standart_shell", 30);
    stack(&mut inventory, 23, "advanced_shell", 30);

    let done = reload(&mut inventory, &tables, 3).expect("the matching box is in slot 23");
    assert_eq!(done.ammo, "advanced_shell");
    assert_eq!(done.drawn_from, vec![(23, 4)]);
    assert_eq!(
        magazine(&inventory),
        (Some("advanced_shell".to_owned()), Some(5))
    );
    assert_eq!(
        inventory.slot(22),
        Some(&Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(30),
        }),
        "the other cartridge is untouched"
    );
    assert_ne!(
        done.ammo, "standart_shell",
        "the rejected reading: the first compatible stack replaces the loaded magazine"
    );

    // With ONLY the other cartridge in the pack, the button is dead and nothing moves.
    let mut wrong = armed("du", Some("advanced_shell"), Some(1));
    stack(&mut wrong, 22, "standart_shell", 30);
    assert!(!can_reload(&wrong, &tables, 3));
    assert_eq!(reload(&mut wrong, &tables, 3), None);
    assert_eq!(
        magazine(&wrong),
        (Some("advanced_shell".to_owned()), Some(1)),
        "a refused reload writes nothing"
    );
}

/// `sub_52D030` is caliber equality: an EMPTY gun takes any cartridge of its caliber and no
/// cartridge of another one, however much of it is carried.
#[test]
fn compatibility_is_caliber_and_only_caliber() {
    let tables = reload_tables();

    let mut other_caliber = armed("du", None, None);
    stack(&mut other_caliber, 22, "standart_police_shell", 64);
    assert!(!can_reload(&other_caliber, &tables, 3));
    assert_eq!(reload(&mut other_caliber, &tables, 3), None);
    assert_eq!(magazine(&other_caliber), (None, None));

    // The same gun, the same box count, a cartridge of ITS caliber: now it loads.
    let mut right_caliber = armed("du", None, None);
    stack(&mut right_caliber, 22, "advanced_shell", 64);
    assert!(can_reload(&right_caliber, &tables, 3));
    assert_eq!(
        reload(&mut right_caliber, &tables, 3).map(|done| done.ammo),
        Some("advanced_shell".to_owned())
    );
}

/// `sub_566AD0`'s step 2, on both sides of its boundary, plus the two refusals that come
/// before it.
#[test]
fn the_predicate_refuses_a_full_magazine_and_an_empty_pair_of_hands() {
    let tables = reload_tables();

    let mut one_short = armed("du", Some("standart_shell"), Some(4));
    stack(&mut one_short, 22, "standart_shell", 30);
    assert!(
        can_reload(&one_short, &tables, 3),
        "4 < 5: still reloadable"
    );

    let mut full = armed("du", Some("standart_shell"), Some(5));
    stack(&mut full, 22, "standart_shell", 30);
    assert!(!can_reload(&full, &tables, 3), "5 >= 5: refused");
    // The ACTION has no fullness check of its own -- `sub_568A90` would run its loop and write
    // the same numbers back -- so what is asserted here is the port's own "nothing moved"
    // report, and that the box is untouched by it.
    assert_eq!(reload(&mut full, &tables, 3), None);
    assert_eq!(
        full.slot(22),
        Some(&Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(30),
        })
    );

    // An emptied magazine still EXISTS in the original (`AmmoDec` destroys nothing), so a gun
    // fired dry is the ordinary top-up case and not the "no magazine" one.
    let mut dry = armed("du", Some("standart_shell"), Some(0));
    stack(&mut dry, 22, "standart_shell", 30);
    assert!(can_reload(&dry, &tables, 3));
    let done = reload(&mut dry, &tables, 3).expect("a compatible box");
    assert_eq!(done.drawn_from, vec![(22, 5)]);
    assert!(done.emptied.is_empty(), "the box was split, not consumed");

    // Nothing in the hands, and something in the hands that is not a weapon.
    let mut empty_hands = Inventory::new();
    stack(&mut empty_hands, 22, "standart_shell", 30);
    assert!(!can_reload(&empty_hands, &tables, 3));
    assert_eq!(reload(&mut empty_hands, &tables, 3), None);

    let mut armour_in_hand = Inventory::new();
    armour_in_hand.place(3, Carried::Armor("vest".to_owned()));
    stack(&mut armour_in_hand, 22, "standart_shell", 30);
    assert!(!can_reload(&armour_in_hand, &tables, 3));

    // A weapon whose row the table no longer carries is not a weapon here either -- the same
    // rule `armed_slot` already follows.
    let mut orphan = armed("deleted_row", Some("standart_shell"), Some(0));
    stack(&mut orphan, 22, "standart_shell", 30);
    assert!(!can_reload(&orphan, &tables, 3));
    assert_eq!(reload(&mut orphan, &tables, 3), None);
}

/// The port's own refusal, spelled out so a later change cannot quietly turn it into a guess:
/// a magazine whose count this port does not track is not reloaded.
#[test]
fn an_untracked_magazine_is_refused_rather_than_assumed_empty_or_full() {
    let tables = reload_tables();
    let mut inventory = armed("du", Some("standart_shell"), None);
    stack(&mut inventory, 22, "standart_shell", 30);

    assert!(!can_reload(&inventory, &tables, 3));
    assert_eq!(reload(&mut inventory, &tables, 3), None);
    assert_eq!(
        magazine(&inventory),
        (Some("standart_shell".to_owned()), None),
        "nothing is written"
    );
    assert_eq!(
        inventory.slot(22),
        Some(&Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(30),
        })
    );

    // A weapon with no cartridge name at all IS the "no magazine" branch and does reload --
    // the two `None`s mean different things and must not be collapsed.
    let mut no_magazine = armed("du", None, None);
    stack(&mut no_magazine, 22, "standart_shell", 30);
    assert!(can_reload(&no_magazine, &tables, 3));
    assert!(reload(&mut no_magazine, &tables, 3).is_some());
}

/// Живой баг «трофейный ствол с чужим пустым журналом»: `du` (0.4) с журналом
/// `standart_police_shell` (0.6, пустой) и стопка 0.4 в рюкзаке. `can_reload` отвечал
/// голым `false` — E молчал; `reload_blocker` называет ForeignMagazine и подсказку
/// «сначала разряди». Разрядка развязывает узел: пустой журнал сменяется стопкой.
#[test]
fn a_foreign_magazine_is_named_as_its_own_blocker() {
    let tables = reload_tables();
    let mut inventory = armed("du", Some("standart_police_shell"), Some(0));
    stack(&mut inventory, 22, "standart_shell", 30);

    assert!(!can_reload(&inventory, &tables, 3));
    assert_eq!(
        reload_blocker(&inventory, &tables, 3),
        Some(ReloadBlocker::ForeignMagazine {
            loaded: "standart_police_shell".to_owned()
        })
    );
    assert_ne!(
        reload_blocker(&inventory, &tables, 3),
        Some(ReloadBlocker::NoStackOfCaliber),
        "стопки калибра ЕСТЬ — дело именно в чужом журнале"
    );
}

/// Остальные причины названы по одной, в порядке вопросов `sub_566AD0` — и
/// «чужой журнал» не глотает «нечем зарядить».
#[test]
fn every_reload_blocker_answers_its_own_question() {
    let tables = reload_tables();

    // Вопрос 1: в руках не ствол.
    let mut armour = Inventory::new();
    armour.place(3, Carried::Armor("vest".to_owned()));
    assert_eq!(
        reload_blocker(&armour, &tables, 3),
        Some(ReloadBlocker::NotAWeapon)
    );

    // Вопрос 2: журнал полон.
    let mut full = armed("du", Some("standart_shell"), Some(5));
    stack(&mut full, 22, "standart_shell", 30);
    assert_eq!(
        reload_blocker(&full, &tables, 3),
        Some(ReloadBlocker::MagazineFull)
    );

    // Вопрос 3а: калибра в инвентаре нет вовсе.
    let mut nothing = armed("du", Some("standart_shell"), Some(1));
    stack(&mut nothing, 22, "standart_police_shell", 64);
    assert_eq!(
        reload_blocker(&nothing, &tables, 3),
        Some(ReloadBlocker::NoStackOfCaliber)
    );

    // Порт-решение: журнал без счётчика.
    let mut untracked = armed("du", Some("standart_shell"), None);
    stack(&mut untracked, 22, "standart_shell", 30);
    assert_eq!(
        reload_blocker(&untracked, &tables, 3),
        Some(ReloadBlocker::UntrackedMagazine)
    );

    // И `can_reload` — ровно отрицание `reload_blocker` (обёртка, не вторая копия).
    let mut good = armed("du", Some("standart_shell"), Some(1));
    stack(&mut good, 22, "standart_shell", 30);
    assert_eq!(reload_blocker(&good, &tables, 3), None);
    assert!(can_reload(&good, &tables, 3));
}

/// `sub_544DC0`'s clamp to the CARTRIDGE's own ceiling. Inert on the shipped tables (every
/// caliber's cartridge stacks at least as high as its biggest magazine), so it is proved here
/// on a row that makes it bite: a 100-round magazine and a cartridge that stacks 40.
#[test]
fn a_write_is_clamped_to_the_cartridges_own_stack_ceiling() {
    let mut tables = reload_tables();
    tables.ammunition.insert(
        "thin_battery".to_owned(),
        cartridge("thin_battery", 1.1, 40),
    );

    let mut inventory = armed("mark8", Some("thin_battery"), Some(30));
    stack(&mut inventory, 22, "thin_battery", 40);
    let done = reload(&mut inventory, &tables, 3).expect("a compatible box");
    // Without the clamp this would be min(100, 30 + 40) = 70.
    assert_eq!(done.after, 40);
    assert_ne!(done.after, 70, "the clamp is what makes this 40 and not 70");
    assert_eq!(done.drawn_from, vec![(22, 10)]);
    assert_eq!(
        inventory.slot(22),
        Some(&Carried::Ammo {
            ammo: "thin_battery".to_owned(),
            count: Some(30),
        })
    );
    // And on a shipped-shaped pairing (magazine 5, cartridge 30) the same code path is inert.
    let mut shipped = armed("du", Some("standart_shell"), Some(2));
    stack(&mut shipped, 22, "standart_shell", 30);
    assert_eq!(
        reload(&mut shipped, &tables, 3).map(|done| done.after),
        Some(5)
    );
}

/// `sub_568A90`'s move-point gate needs BOTH terms, and the out-of-combat bypass is real:
/// three of the four combinations let the reload through.
#[test]
fn the_move_point_gate_bites_only_in_combat_and_only_when_short() {
    // In combat: one point short is refused, exactly the price is allowed.
    assert!(!reload_affordable(0, 1, true));
    assert!(reload_affordable(1, 1, true));
    assert!(reload_affordable(2, 1, true));
    // Out of combat the balance is not consulted at all.
    assert!(reload_affordable(0, 1, false));
    assert!(reload_affordable(-5, 8, false));
    // A free reload is affordable at zero even in combat, since the test is strict.
    assert!(reload_affordable(0, 0, true));
}

/// The medikit sweep runs in SLOT order over `Group::Everything`, so a kit in a knee pouch
/// (slot 4) is found before one in the backpack (slot 22), and slot 0 is never swept.
#[test]
fn the_medikit_sweep_takes_the_lowest_slot_and_skips_slot_zero() {
    let mut inv = Inventory::new();
    inv.place(
        0,
        Carried::Medikit {
            equipment: "reserved_slot_kit".to_owned(),
            charge: Some(99),
        },
    );
    inv.place(
        22,
        Carried::Medikit {
            equipment: "backpack_kit".to_owned(),
            charge: Some(45),
        },
    );
    inv.place(
        4,
        Carried::Medikit {
            equipment: "knee_kit".to_owned(),
            charge: Some(24),
        },
    );
    assert_eq!(medikit_slot(&inv), Some((4, Some(24))));
    assert_ne!(
        medikit_slot(&inv),
        Some((0, Some(99))),
        "slot 0 is outside Group::Everything and must never be swept"
    );

    assert!(set_medikit_charge(&mut inv, 4, 18));
    assert_eq!(medikit_slot(&inv), Some((4, Some(18))));
    // A non-medikit slot is refused and left alone.
    inv.place(5, Carried::Armor("vest".to_owned()));
    assert!(!set_medikit_charge(&mut inv, 5, 0));
    assert_eq!(inv.slot(5), Some(&Carried::Armor("vest".to_owned())));
}

/// ⛔ Регресс-тест на дефект 2026-08-12: рюкзак живёт ЗА пределами 22 фиксированных слотов,
/// и копия слот-в-слот обязана дорастить приёмник. Раньше [`carry`] молча терял всё, что
/// лежало в рюкзаке, потому что игнорировал возврат [`Inventory::place`].
#[test]
fn carry_keeps_what_lies_past_the_fixed_slots() {
    let tables = ItemTables::default();
    let mut source: Inventory<ItemInstance<'_>> = Inventory::new();
    assert_eq!(source.slot_count(), crate::logic::death::FIXED_SLOTS);
    let slot = source
        .insert(Group::Backpack, ItemInstance::Key("pass".to_owned()))
        .expect("рюкзак растёт");
    assert_eq!(
        slot,
        crate::logic::death::FIXED_SLOTS,
        "лёг ЗА фиксированные"
    );
    let loadout = Loadout {
        inventory: source,
        unresolved: Vec::new(),
        unknown_names: Vec::new(),
        overflow: Vec::new(),
    };
    let carried = carry(&loadout);
    assert_eq!(carried.slot_count(), crate::logic::death::FIXED_SLOTS + 1);
    assert_eq!(carried.slot(slot), Some(&Carried::Key("pass".to_owned())));
    assert_eq!(carried.iter_group(Group::Backpack).count(), 1);
    let _ = &tables;
}

/// ⛔ Регресс-тест дефекта 2026-08-13: `Ctrl`+клик лечил вместо выстрела, потому что признак
/// «в руке аптечка» искали по ВСЕМУ инвентарю. Боец песочницы носит `standart_medikit` на
/// левом колене -- ровно этот случай.
#[test]
fn a_medikit_on_the_knee_is_not_a_medikit_in_hand() {
    let mut inv: Inventory<Carried> = Inventory::new();
    let medikit = Carried::Medikit {
        equipment: "standart_medikit".to_owned(),
        charge: Some(3),
    };
    inv.insert(Group::KneeLeft, medikit.clone())
        .expect("колено свободно");
    inv.insert(
        Group::Hands,
        Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: None,
        },
    )
    .expect("руки свободны");

    assert!(!holds_treatment_item(&inv), "в руке ствол, а не аптечка");
    // Отвергнутая гипотеза: старый предикат на тех же данных отвечал «да».
    assert!(
        medikit_slot(&inv).is_some(),
        "medikit_slot по-прежнему видит аптечку -- он отвечает на ДРУГОЙ вопрос"
    );

    // А вот с аптечкой в руках -- да.
    let mut in_hand: Inventory<Carried> = Inventory::new();
    in_hand
        .insert(Group::Hands, medikit)
        .expect("руки свободны");
    assert!(holds_treatment_item(&in_hand));
}
