//! M7.8: what a body actually CARRIES at runtime -- an owning mirror of
//! [`super::inventory::ItemInstance`].
//!
//! [`super::loadout::equip`] resolves a spawn row's seven name columns into
//! `Inventory<ItemInstance<'a>>`, and every variant of that type BORROWS its record out of
//! [`super::items::ItemTables`]. That is right for a one-shot resolve and wrong for a live game:
//! the scene has to own the tables AND the bodies, and a body holding a borrow into a sibling
//! field of the same struct cannot be expressed in Rust at all.
//!
//! So a carried item keeps the item's `sys_name` instead of a reference, and the holder looks the
//! record back up when it needs one. The names are the tables' own keys, so the lookup is exact
//! and cannot drift.
//!
//! This costs one map lookup per use and buys the ability to keep an inventory alive for the whole
//! level -- which is what every combat consumer needs.

use super::death::{Group, Inventory};
use super::inventory::ItemInstance;
use super::items::{AmmoInfo, ArmorInfo, EquipmentInfo, GrenadeInfo, ItemTables, WeaponInfo};
use super::loadout::Loadout;
use super::things::InfoCategory;

/// One item a body carries, owning its identity instead of borrowing its record.
///
/// Mirrors [`ItemInstance`] variant for variant; where that holds `&'a XInfo`, this holds the
/// record's own `sys_name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Carried {
    Key(String),
    Money(Option<i32>),
    Implant(String),
    Camera(String),
    Shield(String),
    Weapon {
        weapon: String,
        ammo: Option<String>,
        rounds: Option<i32>,
    },
    Ammo {
        ammo: String,
        count: Option<i32>,
    },
    Armor(String),
    Scanner(String),
    Grenade(String),
    /// `medikit(name, charge)` -- an equipment record plus how much of it is left.
    Medikit {
        equipment: String,
        charge: Option<i32>,
    },
    /// `info(category, key)` -- an encyclopedia record. No table in `Scripts/Logic/` backs the
    /// key, so it stays a pair of raw values here exactly as it does in [`ItemInstance`].
    Info {
        category: InfoCategory,
        key: String,
    },
}

impl Carried {
    /// Take an owning copy of a resolved item.
    #[must_use]
    pub fn from_instance(instance: &ItemInstance<'_>) -> Carried {
        match instance {
            ItemInstance::Key(name) => Carried::Key(name.clone()),
            ItemInstance::Money(amount) => Carried::Money(*amount),
            ItemInstance::Implant(info) => Carried::Implant(info.common.sys_name.clone()),
            ItemInstance::Camera(info) => Carried::Camera(info.common.sys_name.clone()),
            ItemInstance::Shield(info) => Carried::Shield(info.common.sys_name.clone()),
            ItemInstance::Weapon {
                weapon,
                ammo,
                rounds,
            } => Carried::Weapon {
                weapon: weapon.common.sys_name.clone(),
                ammo: ammo.map(|a| a.common.sys_name.clone()),
                rounds: *rounds,
            },
            ItemInstance::Ammo { ammo, count } => Carried::Ammo {
                ammo: ammo.common.sys_name.clone(),
                count: *count,
            },
            ItemInstance::Armor(info) => Carried::Armor(info.common.sys_name.clone()),
            ItemInstance::Scanner(info) => Carried::Scanner(info.common.sys_name.clone()),
            ItemInstance::Grenade(info) => Carried::Grenade(info.common.sys_name.clone()),
            ItemInstance::Medikit { equipment, charge } => Carried::Medikit {
                equipment: equipment.common.sys_name.clone(),
                charge: *charge,
            },
            ItemInstance::Info { category, key } => Carried::Info {
                category: *category,
                key: key.clone(),
            },
        }
    }

    /// The `sys_name` this item is known by, or `None` for the two variants no table backs
    /// ([`Carried::Key`] carries a name that is NOT a table key, and [`Carried::Money`] has none).
    #[must_use]
    pub fn sys_name(&self) -> Option<&str> {
        match self {
            Carried::Key(_) | Carried::Money(_) | Carried::Info { .. } => None,
            Carried::Implant(s)
            | Carried::Camera(s)
            | Carried::Shield(s)
            | Carried::Armor(s)
            | Carried::Scanner(s)
            | Carried::Grenade(s) => Some(s.as_str()),
            Carried::Weapon { weapon, .. } => Some(weapon.as_str()),
            Carried::Ammo { ammo, .. } => Some(ammo.as_str()),
            Carried::Medikit { equipment, .. } => Some(equipment.as_str()),
        }
    }

    /// The weapon record this item names, looked back up in `tables`. `None` for anything that is
    /// not a weapon, and for a name the weapons table does not carry.
    #[must_use]
    pub fn weapon<'a>(&self, tables: &'a ItemTables) -> Option<&'a WeaponInfo> {
        match self {
            Carried::Weapon { weapon, .. } => tables.weapons.get(weapon.as_str()),
            _ => None,
        }
    }

    /// The ammunition record loaded into this weapon, or named by this ammo item.
    #[must_use]
    pub fn ammo<'a>(&self, tables: &'a ItemTables) -> Option<&'a AmmoInfo> {
        match self {
            Carried::Weapon {
                ammo: Some(name), ..
            } => tables.ammunition.get(name.as_str()),
            Carried::Ammo { ammo, .. } => tables.ammunition.get(ammo.as_str()),
            _ => None,
        }
    }

    /// The armour record this item names.
    #[must_use]
    pub fn armor<'a>(&self, tables: &'a ItemTables) -> Option<&'a ArmorInfo> {
        match self {
            Carried::Armor(name) => tables.armors.get(name.as_str()),
            _ => None,
        }
    }

    /// The grenade record this item names.
    #[must_use]
    pub fn grenade<'a>(&self, tables: &'a ItemTables) -> Option<&'a GrenadeInfo> {
        match self {
            Carried::Grenade(name) => tables.grenades.get(name.as_str()),
            _ => None,
        }
    }

    /// The equipment record this item names -- implants, cameras, shields and scanners all live in
    /// the same table.
    #[must_use]
    pub fn equipment<'a>(&self, tables: &'a ItemTables) -> Option<&'a EquipmentInfo> {
        match self {
            Carried::Implant(name)
            | Carried::Camera(name)
            | Carried::Shield(name)
            | Carried::Scanner(name)
            | Carried::Medikit {
                equipment: name, ..
            } => tables.equipment.get(name.as_str()),
            _ => None,
        }
    }
}

/// Take an owning copy of a whole resolved loadout's inventory, slot for slot.
///
/// Slot positions are preserved exactly: a body's weapon stays in the slot `equip` put it in.
#[must_use]
pub fn carry(loadout: &Loadout<'_>) -> Inventory<Carried> {
    let mut result = Inventory::new();
    for i in 0..loadout.inventory.slot_count() {
        if let Some(item) = loadout.inventory.slot(i) {
            result.place(i, Carried::from_instance(item));
        }
    }
    result
}

/// The weapon a body is holding: the first item in [`Group::Hands`] that names a weapon record.
///
/// `None` when the hands are empty, hold something that is not a weapon, or hold a weapon whose
/// name the table no longer carries.
#[must_use]
pub fn weapon_in_hands<'a>(
    inventory: &Inventory<Carried>,
    tables: &'a ItemTables,
) -> Option<&'a WeaponInfo> {
    weapon_in_hands_with_ammo(inventory, tables).map(|(weapon, _ammo)| weapon)
}

/// The weapon a body is holding AND the cartridge loaded into it.
///
/// Both halves are needed to fire: the base damage slot of a shot is
/// `weapon.basic_damage + ammo.basic_damage` and takes its TYPE from the cartridge
/// ([`super::damage::shot_slots`]), so a caller that resolves only the weapon deals no base damage
/// at all.
///
/// The ammunition is `None` when the weapon carries no cartridge name, or carries one
/// `ammunition.txt` no longer has a row for -- the same "the table is the truth" rule the rest of
/// this module follows.
#[must_use]
pub fn weapon_in_hands_with_ammo<'a>(
    inventory: &Inventory<Carried>,
    tables: &'a ItemTables,
) -> Option<(&'a WeaponInfo, Option<&'a AmmoInfo>)> {
    for (_slot, item) in inventory.iter_group(Group::Hands) {
        if let Some(weapon) = item.weapon(tables) {
            return Some((weapon, item.ammo(tables)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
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
}
