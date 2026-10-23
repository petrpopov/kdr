//! [`ThingScript`] → конкретные предметы и наполнение ими контейнеров и терминалов уровня.
//!
//! ```text
//! LevelObject.storage/database (params.rs)
//!     -> items(<name>)                    -- a reference into item_sets.txt
//!         -> ItemSet.script (item_sets.rs) -- a parsed ThingScript (things.rs)
//!             -> one ItemInstance per call -- resolved against ItemTables (items.rs)
//! ```
//!
//! Разрешение читает таблицу, которую называет *сам вызов* (не [`ItemTables::kind_of`]):
//! `grenade(fiery_grenade)` и `ammo(fiery_grenade)` знают свою таблицу. По `item_sets.txt` (278
//! вызовов кроме key/money/info) ровно два промаха: `weapon(henric_specialist)` и
//! `weapon(hustav44)` — ошибки авторства ([`crate::logic::item_sets`]). `implant`/`camera`/
//! `shield`/`scanner`/`medikit` разрешаются в `equipment.txt` (отдельных колонок нет, только
//! `equipment_type`).
//!
//! **Случайности нет**: каждое количество (`money(N)`, `ammo(name, N)`, `weapon(name, ammo, N)`,
//! `medikit(name, N)`) — литеральное целое (скан колонок содержимого, `storage=`/`database=` на
//! `\d+\s*-\s*\d+`, вероятность/`rand`/`chance`: ничего); у [`ThingScript`] нет синтаксиса
//! диапазона и процента. Зерно не нужно: инстанцирование — чистая функция.

use crate::logic::item_sets::ItemSets;
use crate::logic::items::{
    AmmoInfo, ArmorInfo, EquipmentInfo, GrenadeInfo, ItemTables, WeaponInfo,
};
use crate::logic::objects::LevelObject;
use crate::logic::things::{InfoCategory, ThingScript, ThingSpec};
use std::collections::BTreeMap;

/// Один конкретный предмет или запись энциклопедии, что дал скрипт, с разрешённой записью таблицы.
///
/// Зеркалит [`ThingSpec`] один в один, кроме `name` вызова, ставшего записью `&ItemTables`, которую он назвал: потребителю не нужно искать имя снова, и он не найдёт его случайно не в той таблице (док модуля про `fiery_grenade`).
#[derive(Debug, Clone, PartialEq)]
pub enum ItemInstance<'a> {
    /// `key(name)`: дверной ключ или пропуск. Таблицы для ключа нет: у [`ItemTables`] её нет, а проверка таблиц предметов (`every_item_an_item_set_hands_out_resolves_to_a_typed_record`) исключает ключи из разрешения по той же причине. Имя — всё, что есть.
    Key(String),
    /// `money(amount)` / голое `money()`.
    Money(Option<i32>),
    Implant(&'a EquipmentInfo),
    Camera(&'a EquipmentInfo),
    Shield(&'a EquipmentInfo),
    /// `weapon(name)`, при желании заряженное записью патрона и числом патронов.
    Weapon {
        weapon: &'a WeaponInfo,
        /// `None`, когда скрипт не дал аргумента патрона или (путь, которым не идёт ни один поставляемый скрипт) названное имя не разрешается ([`UnresolvedItem`]).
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
    /// `info(category, key)`: запись энциклопедии, не носимый предмет. Таблица в `Scripts/Logic/` ключ не подкрепляет (это не одна из 18 [`crate::data::tables::LOGIC_TABLES`]), поэтому он идёт нерезолвленным по замыслу, а не по недосмотру.
    Info {
        category: InfoCategory,
        key: String,
    },
}

/// Вызов скрипта, назвавший предмет, которого нет ни в одной таблице.
///
/// В поставляемом корпусе ровно два, оба в `weapon(...)`: `henric_specialist` и `hustav44` (док [`crate::logic::item_sets`]). Оставлены, а не выброшены: та же дисциплина, что [`crate::logic::item_sets::ItemSetDiagnostic`] применяет звеном выше.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedItem {
    /// `sys_name`, которому не соответствует ни одна запись таблицы.
    pub name: String,
    /// Каким вызовом назван: `"weapon"`, `"ammo"`, `"grenade"`, `"armor"`, `"implant"`, `"camera"`, `"shield"`, `"scanner"` или `"medikit"`: собственные ключевые слова языка, чтобы диагностика читалась как породивший её скрипт.
    pub call: &'static str,
}

/// Что дал один [`ThingScript`]: предметы, что разрешились, и вызовы, что нет.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Instantiated<'a> {
    pub items: Vec<ItemInstance<'a>>,
    pub unresolved: Vec<UnresolvedItem>,
}

/// Интерпретировать разобранный скрипт в конкретные предметы.
///
/// Неразрешённый вызов пропускается, а не обрывает остаток скрипта: та же дисциплина «идти дальше», что применяет вызывающий `ThingScript::parse` ([`ItemSets::from_table`]) звеном выше, и по той же причине: одна плохая ссылка не должна прятать соседний предмет.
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
                    // Вызов без числа (`medikit(advanced_medikit)` в `set_backpack`) садит аптечку ПОЛНОЙ: зарядом записи. {ДИЗ} сам парсер `sub_53D7B0` передаёт приёмнику 0 при отсутствии числа, а «полная» аптечка на скрине владельца — ёмкость колонки `charge`, которой недостающее число восполняется;
                    // явное число (`medikit(advanced_medikit, 500)`) остаётся как есть. `ammo(...)` в поставляемых скриптах всегда с числом, ей фолбэк не нужен.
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
                    // Аргумент патрона — вторая независимая ссылка: оружие, которое есть, с незагружаемым патроном, должно выдаться пустым, а не исчезнуть вместе с именем патрона. Ни один поставляемый скрипт этого не делает (ноль промахов по каждому аргументу патрона), так что ветка защитная, не подогнана под данные.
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

/// Во что разрешилась ссылка `items(...)` свойства `storage=`/`database=`.
#[derive(Debug, Clone, PartialEq)]
pub enum ContainerContents<'a> {
    /// `items(<name>)` назвал набор, который разобрался; вот что дала его интерпретация.
    Filled(Instantiated<'a>),
    /// Вовсе нет `items(...)`. Таких 27 поставляемых свойств `storage=`/`database=` по всему корпусу (пустые контейнеры одним `weight(100)` и поставляемые опечатки вроде `itemg(...)`, не совпадающие с ключом `items`, [`crate::logic::params`]); не ошибка, а собственное значение свойства.
    Empty,
    /// `items(<name>)` называет набор, которого в `item_sets.txt` нет вовсе. Ни один поставляемый контейнер или терминал так не делает (проверено по корпусу); отдельный исход от [`ContainerContents::UnparsedSet`], чтобы будущее изменение данных сообщило, *какой* именно промах.
    UnknownSet(String),
    /// `items(<name>)` называет набор, который есть, но один из двух, которые сам оригинал разобрать не может (`set_body`, `set_knee_left`, [`crate::logic::item_sets`]). Ни один поставляемый контейнер или терминал их не называет (корпус); оба принадлежат только стартовому набору игрока.
    UnparsedSet(String),
}

/// Разрешить одну ссылку `items(<name>)`: общий хвост `storage=` и `database=`.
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

/// Разрешить содержимое размещённого объекта, `storage=` или `database=`, что есть.
///
/// `None`, когда нет ни одного. Поставляемый корпус не ставит оба на один объект (все 32 карты), так что `storage` пробуется первым лишь как тай-брейк, который ничью не разбивает.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
        // Граната И патрон под одним именем, как поставляемый `fiery_grenade`: правило назначенной таблицы упражняется фикстурой, а не только верой, что корпус не изменится.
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
        // Вторая запись аптечки с НЕнулевой `charge`, как у поставляемого `advanced_medikit` (45), чтобы падёж «число в вызове не задано» был виден.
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
        // `fiery_grenade` лежит в обеих таблицах; `ItemTables::kind_of` назвал бы его Ammo (порядок таблиц: weapon, ammo, armor, equipment, grenade), но вызов `grenade(...)` обязан разрешиться в запись ГРАНАТЫ, а `ammo(...)` в запись ПАТРОНА.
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

    /// `medikit(...)` БЕЗ числа даёт полный заряд записи, С числом ровно это число.
    ///
    /// В `item_sets.txt` рядом живут оба написания: `set_backpack`/`set_medic` дают `medikit(advanced_medikit, 500) medikit(advanced_medikit)`. {ДИЗ} парсер `sub_53D7B0` при отсутствии числа передаёт приёмнику 0, но в оригинале аптечка из второй записи садится в инвентарь ПОЛНОЙ (скрин владельца 07.09):
    /// недостающее число восполняется колонкой `charge` (у поставляемого `advanced_medikit` 45, тот же пул, который тратит [`super::treatment::treat`]), а явное остаётся как есть (500).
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
        // Поставляемая форма ошибки авторства henric_specialist/hustav44: оружия с таким именем нет, весь вызов не даёт ничего, кроме записанной диагностики.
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
        // Ни один поставляемый скрипт сюда не попадает (аргумент патрона каждого оружия разрешается по всему корпусу), но само оружие известно, и исчезать вместе с плохой ссылкой на патрон оно не должно.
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
        let sets_table = crate::data::table::Table::parse(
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
        let sets_table = crate::data::table::Table::parse(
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

        // Оба свойства сразу: читается `storage`, `database` с неизвестным набором не спрашивается.
        let with_both = LevelObject::from_placement(&placement(&[
            ("storage", "items(set_medic)"),
            ("database", "items(no_such_set)"),
        ]));
        assert!(matches!(
            fill_object(&with_both, &sets, &tables),
            Some(ContainerContents::Filled(_))
        ));
    }

    fn placement(properties: &[(&str, &str)]) -> crate::data::level::document::ObjectPlacement {
        crate::data::level::document::ObjectPlacement {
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
