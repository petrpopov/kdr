//! Turning a [`ThingScript`] into concrete items, and filling a level's containers/terminals
//! with them.
//!
//! This is the last link in the chain the other `logic` modules already built:
//!
//! ```text
//! LevelObject.storage/database (params.rs)
//!     -> items(<name>)                    -- a reference into item_sets.txt
//!         -> ItemSet.script (item_sets.rs) -- a parsed ThingScript (things.rs)
//!             -> one ItemInstance per call -- resolved against ItemTables (items.rs)
//! ```
//!
//! Resolution reads the table the *call itself* names, not [`ItemTables::kind_of`]: a script says
//! `grenade(fiery_grenade)` or `ammo(fiery_grenade)`, and each of those already knows which of the
//! two tables `fiery_grenade` lives in for that call. Measured over the whole `item_sets.txt`
//! corpus (278 non-key/money/info calls), resolving this way has exactly two misses —
//! `weapon(henric_specialist)` and `weapon(hustav44)`, the same authoring slips
//! [`super::item_sets`] and the item-table gate already document — and zero misses on any other
//! call, including every `weapon(name, ammo, …)` ammo argument.
//!
//! `implant`/`camera`/`shield`/`scanner`/`medikit` all resolve into `equipment.txt`: the table has
//! no separate columns for them, only a shared `equipment_type` field, so there is nothing for a
//! reader here to invent by splitting it further.
//!
//! **No randomness.** Every quantity a script can carry (`money(N)`, `ammo(name, N)`,
//! `weapon(name, ammo, N)`, `medikit(name, N)`) is a literal integer in the shipped
//! `item_sets.txt`, `storage=` and `database=` text — measured by scanning every content column
//! and every shipped `storage=`/`database=` property for a numeric range (`\d+\s*-\s*\d+`) or a
//! probability/`rand`/`chance` keyword; none appear. [`ThingScript`] itself has no syntax for a
//! range or a percentage. There is therefore no seed to thread through this module: instantiation
//! is a pure function of the script and the tables.

use super::item_sets::ItemSets;
use super::items::{AmmoInfo, ArmorInfo, EquipmentInfo, GrenadeInfo, ItemTables, WeaponInfo};
use super::objects::LevelObject;
use super::things::{InfoCategory, ThingScript, ThingSpec};
use std::collections::BTreeMap;

/// One concrete item or encyclopedia record a script produced, with its table record resolved.
///
/// Mirrors [`ThingSpec`] one-for-one, except a call's `name` has become the `&ItemTables` record
/// it named — a consumer never needs to look the name up again, and can't accidentally look it up
/// in the wrong table (see the module docs on `fiery_grenade`).
#[derive(Debug, Clone, PartialEq)]
pub enum ItemInstance<'a> {
    /// `key(name)` — a door key or pass. No table backs a key: [`ItemTables`] has none, and the
    /// item-table gate (`every_item_an_item_set_hands_out_resolves_to_a_typed_record`) excludes
    /// keys from resolution for the same reason. The name is everything there is.
    Key(String),
    /// `money(amount)` / bare `money()`.
    Money(Option<i32>),
    Implant(&'a EquipmentInfo),
    Camera(&'a EquipmentInfo),
    Shield(&'a EquipmentInfo),
    /// `weapon(name)`, optionally pre-loaded with an ammo record and a round count.
    Weapon {
        weapon: &'a WeaponInfo,
        /// `None` when the script gave no ammo argument, or (a path no shipped script takes) when
        /// the name given does not resolve — see [`UnresolvedItem`].
        ammo: Option<&'a AmmoInfo>,
        rounds: Option<i32>,
    },
    Ammo {
        ammo: &'a AmmoInfo,
        count: Option<i32>,
    },
    Armor(&'a ArmorInfo),
    Scanner(&'a EquipmentInfo),
    Grenade(&'a GrenadeInfo),
    Medikit {
        equipment: &'a EquipmentInfo,
        charge: Option<i32>,
    },
    /// `info(category, key)` — an encyclopedia record, not a carried item. No table in
    /// `Scripts/Logic/` backs the key (it is not one of the 18 [`super::tables::LOGIC_TABLES`]),
    /// so it passes through unresolved by design, not by omission.
    Info {
        category: InfoCategory,
        key: String,
    },
}

/// A script call that named an item no table carries.
///
/// The shipped corpus has exactly two, both in `weapon(...)` calls: `henric_specialist` and
/// `hustav44` (see [`super::item_sets`]'s module docs). Kept rather than dropped, the same
/// discipline [`super::item_sets::ItemSetDiagnostic`] applies one link up the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedItem {
    /// The `sys_name` no table entry matches.
    pub name: String,
    /// Which call named it: `"weapon"`, `"ammo"`, `"grenade"`, `"armor"`, `"implant"`,
    /// `"camera"`, `"shield"`, `"scanner"` or `"medikit"` — the language's own keywords, so a
    /// diagnostic reads like the script it came from.
    pub call: &'static str,
}

/// What one [`ThingScript`] produced: the items that resolved, and the calls that did not.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Instantiated<'a> {
    pub items: Vec<ItemInstance<'a>>,
    pub unresolved: Vec<UnresolvedItem>,
}

/// Interpret a parsed script into concrete items.
///
/// An unresolved call is skipped rather than aborting the rest of the script — the same "keep
/// going" discipline `ThingScript::parse`'s caller ([`ItemSets::from_table`]) already applies one
/// level up, and for the same reason: one bad reference should not hide the item next to it.
#[must_use]
pub fn instantiate<'a>(script: &ThingScript, tables: &'a ItemTables) -> Instantiated<'a> {
    let mut items = Vec::new();
    let mut unresolved = Vec::new();
    for spec in &script.items {
        match spec {
            ThingSpec::Key(name) => items.push(ItemInstance::Key(name.clone())),
            ThingSpec::Money(amount) => items.push(ItemInstance::Money(*amount)),
            ThingSpec::Implant(name) => {
                if let Some(equipment) =
                    resolve(&tables.equipment, name, "implant", &mut unresolved)
                {
                    items.push(ItemInstance::Implant(equipment));
                }
            }
            ThingSpec::Camera(name) => {
                if let Some(equipment) = resolve(&tables.equipment, name, "camera", &mut unresolved)
                {
                    items.push(ItemInstance::Camera(equipment));
                }
            }
            ThingSpec::Shield(name) => {
                if let Some(equipment) = resolve(&tables.equipment, name, "shield", &mut unresolved)
                {
                    items.push(ItemInstance::Shield(equipment));
                }
            }
            ThingSpec::Scanner(name) => {
                if let Some(equipment) =
                    resolve(&tables.equipment, name, "scanner", &mut unresolved)
                {
                    items.push(ItemInstance::Scanner(equipment));
                }
            }
            ThingSpec::Medikit { name, charge } => {
                if let Some(equipment) =
                    resolve(&tables.equipment, name, "medikit", &mut unresolved)
                {
                    // ⭐ KDR-120: вызов без числа (`medikit(advanced_medikit)` в `set_backpack`)
                    // садит аптечку ПОЛНОЙ — зарядом записи. [ДИЗ] сам парсер `sub_53D7B0`
                    // передаёт приёмнику 0 при отсутствии числа, и «полная» аптечка на скрине
                    // владельца — это ёмкость `charge`-колонки, которой недостающее число
                    // восполняется; явное число (`medikit(advanced_medikit, 500)`) остаётся как
                    // есть. `ammo(...)` в шипнутых скриптах всегда с числом — ей фолбэк не нужен.
                    items.push(ItemInstance::Medikit {
                        equipment,
                        charge: charge.or(equipment.charge),
                    });
                }
            }
            ThingSpec::Grenade(name) => {
                if let Some(grenade) = resolve(&tables.grenades, name, "grenade", &mut unresolved) {
                    items.push(ItemInstance::Grenade(grenade));
                }
            }
            ThingSpec::Armor(name) => {
                if let Some(armor) = resolve(&tables.armors, name, "armor", &mut unresolved) {
                    items.push(ItemInstance::Armor(armor));
                }
            }
            ThingSpec::Ammo { name, count } => {
                if let Some(ammo) = resolve(&tables.ammunition, name, "ammo", &mut unresolved) {
                    items.push(ItemInstance::Ammo {
                        ammo,
                        count: *count,
                    });
                }
            }
            ThingSpec::Weapon { name, ammo, rounds } => {
                if let Some(weapon) = resolve(&tables.weapons, name, "weapon", &mut unresolved) {
                    // The ammo argument is a second, independent reference: a weapon that exists
                    // with unloadable ammo should still be handed out empty, not disappear along
                    // with the ammo name. No shipped script exercises this (measured: zero misses
                    // on every weapon's ammo argument), so this arm is defensive, not fitted data.
                    let resolved_ammo = ammo.as_ref().and_then(|name| {
                        resolve(&tables.ammunition, name, "ammo", &mut unresolved)
                    });
                    items.push(ItemInstance::Weapon {
                        weapon,
                        ammo: resolved_ammo,
                        rounds: *rounds,
                    });
                }
            }
            ThingSpec::Info { category, key } => items.push(ItemInstance::Info {
                category: *category,
                key: key.clone(),
            }),
        }
    }
    Instantiated { items, unresolved }
}

fn resolve<'a, T>(
    table: &'a BTreeMap<String, T>,
    name: &str,
    call: &'static str,
    unresolved: &mut Vec<UnresolvedItem>,
) -> Option<&'a T> {
    let found = table.get(name);
    if found.is_none() {
        unresolved.push(UnresolvedItem {
            name: name.to_owned(),
            call,
        });
    }
    found
}

/// What a `storage=`/`database=` property's `items(...)` reference resolved to.
#[derive(Debug, Clone, PartialEq)]
pub enum ContainerContents<'a> {
    /// `items(<name>)` named a set that parsed; here is what interpreting it produced.
    Filled(Instantiated<'a>),
    /// No `items(...)` at all. 27 shipped `storage=`/`database=` properties are like this corpus
    /// wide (empty containers written as `weight(100)` alone, and shipped typos such as
    /// `itemg(...)` that never match the `items` key — see [`super::params`]); this is not an
    /// error, it is the property's own value.
    Empty,
    /// `items(<name>)` names a set absent from `item_sets.txt` altogether. No shipped container or
    /// terminal does this (measured corpus-wide); kept as a distinct outcome from
    /// [`ContainerContents::UnparsedSet`] so a future data change reports *which* kind of miss it
    /// is.
    UnknownSet(String),
    /// `items(<name>)` names a set that exists but is one of the two the original itself cannot
    /// parse (`set_body`, `set_knee_left` — see [`super::item_sets`]). No shipped container or
    /// terminal references either (measured corpus-wide); both belong only to the player's
    /// starting kit.
    UnparsedSet(String),
}

/// Resolve one `items(<name>)` reference, the shared tail of both `storage=` and `database=`.
#[must_use]
pub fn fill<'a>(
    items_name: &str,
    sets: &ItemSets,
    tables: &'a ItemTables,
) -> ContainerContents<'a> {
    if items_name.is_empty() {
        return ContainerContents::Empty;
    }
    if let Some(set) = sets.get(items_name) {
        return ContainerContents::Filled(instantiate(&set.script, tables));
    }
    if sets.diagnostics().iter().any(|d| d.name == items_name) {
        return ContainerContents::UnparsedSet(items_name.to_owned());
    }
    ContainerContents::UnknownSet(items_name.to_owned())
}

/// Resolve a placed object's `storage=`/`database=` contents, whichever it carries.
///
/// `None` when the object has neither property. The shipped corpus never sets both on the same
/// object (measured across all 32 maps), so `storage` is tried first purely as a tie-break that
/// never actually breaks a tie.
#[must_use]
pub fn fill_object<'a>(
    object: &LevelObject,
    sets: &ItemSets,
    tables: &'a ItemTables,
) -> Option<ContainerContents<'a>> {
    if let Some(storage) = &object.storage {
        return Some(fill(&storage.items, sets, tables));
    }
    if let Some(database) = &object.database {
        return Some(fill(&database.items, sets, tables));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{DamageType, ItemCommon};

    fn common(sys_name: &str) -> ItemCommon {
        ItemCommon {
            sys_name: sys_name.to_owned(),
            name: sys_name.to_owned(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        }
    }

    fn tables() -> ItemTables {
        let mut tables = ItemTables::default();
        tables.weapons.insert(
            "wolf2".to_owned(),
            WeaponInfo {
                common: common("wolf2"),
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
                basic_damage: 0,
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
            },
        );
        tables.ammunition.insert(
            "bursting_cannon_shell".to_owned(),
            AmmoInfo {
                common: common("bursting_cannon_shell"),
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
            },
        );
        // A grenade AND an ammunition record sharing a name, exactly like the shipped
        // `fiery_grenade`, so the designated-table rule is exercised by a fixture, not only by
        // trusting the corpus not to change.
        tables.grenades.insert(
            "fiery_grenade".to_owned(),
            GrenadeInfo {
                common: common("fiery_grenade"),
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
            },
        );
        tables.ammunition.insert(
            "fiery_grenade".to_owned(),
            AmmoInfo {
                common: common("fiery_grenade"),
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
            },
        );
        tables.equipment.insert(
            "medic_toolkit".to_owned(),
            EquipmentInfo {
                common: common("medic_toolkit"),
                weight: 0.0,
                min_rank: 0,
                equipment_type: "medic".to_owned(),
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
            },
        );
        // KDR-120: вторая медикитная запись — с НЕнулевой `charge`, как у шипнутого
        // `advanced_medikit` (45), чтобы падёж «число в вызове не задано» был виден.
        tables.equipment.insert(
            "advanced_medikit".to_owned(),
            EquipmentInfo {
                common: common("advanced_medikit"),
                weight: 0.0,
                min_rank: 0,
                equipment_type: "medic".to_owned(),
                hold_type: String::new(),
                wisdom: None,
                status: String::new(),
                mp_to_activate: None,
                basic_effect: None,
                charge: Some(45),
                range: None,
                basic_effect_type: String::new(),
                hold_model: String::new(),
                effects_visuals: String::new(),
            },
        );
        tables
    }

    #[test]
    fn a_weapon_call_resolves_its_name_and_its_ammo() {
        let tables = tables();
        let script = ThingScript::parse("weapon(wolf2, bursting_cannon_shell, 10000)").unwrap();
        let result = instantiate(&script, &tables);
        assert!(result.unresolved.is_empty());
        assert_eq!(
            result.items,
            [ItemInstance::Weapon {
                weapon: tables.weapons.get("wolf2").unwrap(),
                ammo: Some(tables.ammunition.get("bursting_cannon_shell").unwrap()),
                rounds: Some(10000),
            }]
        );
    }

    #[test]
    fn grenade_and_ammo_calls_read_the_table_the_call_named_not_the_first_match() {
        // fiery_grenade sits in both tables; ItemTables::kind_of would report it as Ammo (table
        // order: weapon, ammo, armor, equipment, grenade), but a `grenade(...)` call must resolve
        // to the GRENADE record and an `ammo(...)` call to the AMMO record.
        let tables = tables();
        let script = ThingScript::parse("grenade(fiery_grenade) ammo(fiery_grenade, 5)").unwrap();
        let result = instantiate(&script, &tables);
        assert!(result.unresolved.is_empty());
        assert_eq!(
            result.items,
            [
                ItemInstance::Grenade(tables.grenades.get("fiery_grenade").unwrap()),
                ItemInstance::Ammo {
                    ammo: tables.ammunition.get("fiery_grenade").unwrap(),
                    count: Some(5),
                },
            ]
        );
    }

    /// ⭐ KDR-120: вызов `medikit(...)` БЕЗ числа — полный заряд записи, С числом — ровно это
    /// число.
    ///
    /// В `item_sets.txt` рядом живут оба написания: `set_backpack`/`set_medic` дают
    /// `medikit(advanced_medikit, 500) medikit(advanced_medikit)`. [ДИЗ] парсер `sub_53D7B0`
    /// при отсутствии числа передаёт приёмнику 0, но в оригинале аптечка из второй записи
    /// садится в инвентарь ПОЛНОЙ (скрин владельца 07.09): недостающее число восполняется
    /// `charge`-колонкой записи (у шипнутого `advanced_medikit` это 45 — тот же пул, который
    /// [`super::treatment::treat`] тратит), а явное число остаётся как есть (500).
    #[test]
    fn a_medikit_call_without_a_number_falls_back_to_the_records_full_charge() {
        let tables = tables();
        let script =
            ThingScript::parse("medikit(advanced_medikit, 500) medikit(advanced_medikit)").unwrap();
        let result = instantiate(&script, &tables);
        assert!(result.unresolved.is_empty());
        let advanced = tables.equipment.get("advanced_medikit").unwrap();
        assert_eq!(
            result.items,
            [
                ItemInstance::Medikit {
                    equipment: advanced,
                    charge: Some(500),
                },
                ItemInstance::Medikit {
                    equipment: advanced,
                    charge: Some(45),
                },
            ]
        );
    }

    #[test]
    fn an_unresolvable_weapon_name_is_a_diagnostic_not_a_silent_drop() {
        // The shipped shape of the henric_specialist/hustav44 authoring slip: the weapon name does
        // not exist, so the whole call yields nothing but a recorded diagnostic.
        let tables = tables();
        let script = ThingScript::parse("weapon(henric_specialist, small_battery, 80)").unwrap();
        let result = instantiate(&script, &tables);
        assert!(result.items.is_empty());
        assert_eq!(
            result.unresolved,
            [UnresolvedItem {
                name: "henric_specialist".to_owned(),
                call: "weapon",
            }]
        );
    }

    #[test]
    fn an_unresolvable_weapon_ammo_still_yields_the_weapon_unloaded() {
        // No shipped script hits this path (every weapon's ammo argument resolves corpus-wide),
        // but the weapon itself is still known-good, so it must not disappear along with a bad
        // ammo reference.
        let tables = tables();
        let script = ThingScript::parse("weapon(wolf2, no_such_ammo, 5)").unwrap();
        let result = instantiate(&script, &tables);
        assert_eq!(
            result.items,
            [ItemInstance::Weapon {
                weapon: tables.weapons.get("wolf2").unwrap(),
                ammo: None,
                rounds: Some(5),
            }]
        );
        assert_eq!(
            result.unresolved,
            [UnresolvedItem {
                name: "no_such_ammo".to_owned(),
                call: "ammo",
            }]
        );
    }

    #[test]
    fn key_money_and_info_never_need_a_table() {
        let tables = tables();
        let script = ThingScript::parse("key(old_key) money(500) info(human, loris)").unwrap();
        let result = instantiate(&script, &tables);
        assert!(result.unresolved.is_empty());
        assert_eq!(
            result.items,
            [
                ItemInstance::Key("old_key".to_owned()),
                ItemInstance::Money(Some(500)),
                ItemInstance::Info {
                    category: InfoCategory::Human,
                    key: "loris".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn fill_reports_an_empty_property_as_empty_not_missing() {
        let tables = tables();
        let sets = ItemSets::default();
        assert_eq!(fill("", &sets, &tables), ContainerContents::Empty);
    }

    #[test]
    fn fill_distinguishes_an_unknown_set_from_an_unparsed_one() {
        let tables = tables();
        let sets_table = crate::logic::table::Table::parse(
            "item_sets.txt",
            b"sys_name\tcontent\tcaliber\tdescription\r\nset_knee_left\tequip(medic_toolkit)\t\t\r\n",
        )
        .unwrap();
        let sets = ItemSets::from_table(&sets_table);
        assert_eq!(
            fill("set_knee_left", &sets, &tables),
            ContainerContents::UnparsedSet("set_knee_left".to_owned())
        );
        assert_eq!(
            fill("no_such_set", &sets, &tables),
            ContainerContents::UnknownSet("no_such_set".to_owned())
        );
    }

    #[test]
    fn fill_object_reads_storage_before_database_and_neither_when_absent() {
        let tables = tables();
        let sets_table = crate::logic::table::Table::parse(
            "item_sets.txt",
            b"sys_name\tcontent\tcaliber\tdescription\r\nset_medic\tmedikit(medic_toolkit)\t\t\r\n",
        )
        .unwrap();
        let sets = ItemSets::from_table(&sets_table);

        let mut with_storage =
            LevelObject::from_placement(&placement(&[("storage", "items(set_medic),weight(90)")]));
        assert!(matches!(
            fill_object(&with_storage, &sets, &tables),
            Some(ContainerContents::Filled(_))
        ));

        with_storage.storage = None;
        assert_eq!(fill_object(&with_storage, &sets, &tables), None);

        let with_database =
            LevelObject::from_placement(&placement(&[("database", "items(set_medic)")]));
        assert!(matches!(
            fill_object(&with_database, &sets, &tables),
            Some(ContainerContents::Filled(_))
        ));
    }

    fn placement(properties: &[(&str, &str)]) -> crate::level::document::ObjectPlacement {
        crate::level::document::ObjectPlacement {
            path: "root/general/floors/floor1/object/Test".to_owned(),
            shared_mesh_index: 0,
            world: vis::algebra::Matrix3([
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ]),
            anim: Default::default(),
            properties: properties
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }
}
