//! Предметы: каталог названий из данных игры и правки списков предметов в дереве JSON.
//!
//! Названия берутся из пяти таблиц `Scripts/Logic/` (`weapons`, `ammunition`, `armors`,
//! `equipment`, `grenades`) теми же читателями, что у игры. Если данных игры нет, каталог пуст и
//! название вводится вручную.
use kdgame::data::Assets;
use kdgame::logic::items::ItemTables;
use serde_json::{json, Value};
use std::path::Path;

/// Таблица предметов.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Weapons,
    Ammunition,
    Armors,
    Equipment,
    Grenades,
}

impl Table {
    pub const ALL: [Table; 5] = [
        Table::Weapons,
        Table::Ammunition,
        Table::Armors,
        Table::Equipment,
        Table::Grenades,
    ];

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Table::Weapons => "Оружие",
            Table::Ammunition => "Патроны",
            Table::Armors => "Броня",
            Table::Equipment => "Снаряжение (аптечки, импланты, щиты…)",
            Table::Grenades => "Гранаты",
        }
    }
}

/// Одна запись каталога.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Название в таблице (`sys_name`): его пишет сейв.
    pub name: String,
    /// Название для показа (из текстов игры); может быть пустым.
    pub title: String,
    /// Только у снаряжения: колонка `type` (`medic`, `scaner`, `shield`…).
    pub kind: String,
    /// Только у снаряжения: колонка `status` (`always` — постоянное действие, значит имплант).
    pub status: String,
    /// Только у снаряжения: заряд по таблице.
    pub charge: Option<i32>,
}

/// Названия предметов из данных игры.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub weapons: Vec<Entry>,
    pub ammunition: Vec<Entry>,
    pub armors: Vec<Entry>,
    pub equipment: Vec<Entry>,
    pub grenades: Vec<Entry>,
}

impl Catalog {
    /// Записи таблицы.
    #[must_use]
    pub fn entries(&self, table: Table) -> &[Entry] {
        match table {
            Table::Weapons => &self.weapons,
            Table::Ammunition => &self.ammunition,
            Table::Armors => &self.armors,
            Table::Equipment => &self.equipment,
            Table::Grenades => &self.grenades,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        Table::ALL
            .iter()
            .all(|table| self.entries(*table).is_empty())
    }

    /// Прочитать таблицы из данных игры под `game_root`.
    ///
    /// Мод не учитывается нарочно: так не берётся замок реестра настроек (каталог читается и в
    /// окне настроек, и из фоновой нити).
    ///
    /// # Errors
    /// Текст по-русски, если таблицы не читаются.
    pub fn load(game_root: &Path) -> Result<Self, String> {
        let assets = Assets::with_mod(game_root.to_path_buf(), "");
        let tables = ItemTables::load(&assets)
            .map_err(|error| format!("таблицы предметов не читаются: {error}"))?;
        fn plain<T>(
            map: &std::collections::BTreeMap<String, T>,
            common: impl Fn(&T) -> &kdgame::logic::items::ItemCommon,
        ) -> Vec<Entry> {
            map.iter()
                .map(|(name, row)| Entry {
                    name: name.clone(),
                    title: common(row).name.clone(),
                    kind: String::new(),
                    status: String::new(),
                    charge: None,
                })
                .collect()
        }
        let equipment = tables
            .equipment
            .iter()
            .map(|(name, row)| Entry {
                name: name.clone(),
                title: row.common.name.clone(),
                kind: row.equipment_type.clone(),
                status: row.status.clone(),
                charge: row.charge,
            })
            .collect();
        Ok(Self {
            weapons: plain(&tables.weapons, |row| &row.common),
            ammunition: plain(&tables.ammunition, |row| &row.common),
            armors: plain(&tables.armors, |row| &row.common),
            equipment,
            grenades: plain(&tables.grenades, |row| &row.common),
        })
    }
}

/// Предмет в виде, в каком его пишет сейв (`Carried`).
///
/// * `count` — сколько патронов (только для патронов);
/// * для снаряжения вид предмета выбирают колонки `type` и `status` ([`equipment_variant`]).
#[must_use]
pub fn make_item(table: Table, entry: &Entry, count: i32) -> Value {
    let name = entry.name.as_str();
    match table {
        Table::Weapons => json!({"Weapon": {"weapon": name, "ammo": null, "rounds": null}}),
        Table::Ammunition => json!({"Ammo": {"ammo": name, "count": count}}),
        Table::Armors => json!({"Armor": name}),
        Table::Grenades => json!({"Grenade": name}),
        Table::Equipment => match equipment_variant(&entry.kind, &entry.status) {
            "Medikit" => json!({"Medikit": {"equipment": name, "charge": entry.charge}}),
            variant => json!({ variant: name }),
        },
    }
}

/// Какой вариант предмета соответствует колонкам `type` и `status` снаряжения (по поставочной
/// таблице): усилители и «вечные» медицинские вещи (`status = always`, например ускоритель
/// метаболизма) — импланты; аптечки с разовым действием — аптечки; сканеры, камеры и щиты — свои
/// варианты; строки без типа (ключи, пропуска, кейсы) — ключи.
#[must_use]
pub fn equipment_variant(kind: &str, status: &str) -> &'static str {
    match kind {
        "amplifier" => "Implant",
        "medic" if status == "always" => "Implant",
        "medic" => "Medikit",
        "scaner" => "Scanner",
        "camera" => "Camera",
        "shield" => "Shield",
        _ => "Key",
    }
}

/// Предмет, которого нет в таблицах: деньги.
#[must_use]
pub fn money_item(amount: i32) -> Value {
    json!({"Money": amount})
}

/// Предмет, которого нет в таблицах: ключ по названию.
#[must_use]
pub fn key_item(name: &str) -> Value {
    json!({"Key": name})
}

/// Группа ячеек склада тела.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Head,
    Body,
    Hands,
    KneeLeft,
    KneeRight,
    Implants,
    Backpack,
}

impl Group {
    pub const ALL: [Group; 7] = [
        Group::Head,
        Group::Body,
        Group::Hands,
        Group::KneeLeft,
        Group::KneeRight,
        Group::Implants,
        Group::Backpack,
    ];

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Group::Head => "Голова",
            Group::Body => "Тело",
            Group::Hands => "Руки (оружие)",
            Group::KneeLeft => "Левое колено",
            Group::KneeRight => "Правое колено",
            Group::Implants => "Импланты",
            Group::Backpack => "Рюкзак",
        }
    }

    /// Имя группы в записях героев (`hero_records`).
    #[must_use]
    pub fn record_name(self) -> Option<&'static str> {
        match self {
            Group::Head => Some("Head"),
            Group::Body => Some("Body"),
            Group::Hands => Some("Hands"),
            Group::KneeLeft => Some("KneeLeft"),
            Group::KneeRight => Some("KneeRight"),
            Group::Implants => None,
            Group::Backpack => Some("Backpack"),
        }
    }

    /// Границы группы в ячейках склада (`GROUP_STARTS` игры): `[от, до)`; у рюкзака `до` — без предела.
    #[must_use]
    pub fn cells(self) -> (usize, Option<usize>) {
        use kdgame::logic::death::GROUP_STARTS;
        match self {
            Group::Head => (GROUP_STARTS[1], Some(GROUP_STARTS[2])),
            Group::Body => (GROUP_STARTS[2], Some(GROUP_STARTS[3])),
            Group::Hands => (GROUP_STARTS[3], Some(GROUP_STARTS[4])),
            Group::KneeLeft => (GROUP_STARTS[4], Some(GROUP_STARTS[5])),
            Group::KneeRight => (GROUP_STARTS[5], Some(GROUP_STARTS[6])),
            Group::Implants => (GROUP_STARTS[6], Some(GROUP_STARTS[7])),
            Group::Backpack => (GROUP_STARTS[7], None),
        }
    }

    /// Группа, которой принадлежит ячейка склада (0 — служебная, предметов в ней нет).
    #[must_use]
    pub fn of_cell(cell: usize) -> Option<Group> {
        Group::ALL.into_iter().find(|group| {
            let (from, to) = group.cells();
            cell >= from && to.is_none_or(|to| cell < to)
        })
    }
}

/// Положить предмет в первую свободную ячейку группы склада (как игра: полный рюкзак растёт).
///
/// # Errors
/// Текст по-русски, если в группе нет свободной ячейки.
pub fn add_to_slots(slots: &mut Vec<Value>, group: Group, item: Value) -> Result<usize, String> {
    let (from, to) = group.cells();
    let end = to.unwrap_or(slots.len()).min(slots.len());
    if let Some(free) = (from..end).find(|cell| slots[*cell].is_null()) {
        slots[free] = item;
        return Ok(free);
    }
    if group == Group::Backpack {
        while slots.len() < from {
            slots.push(Value::Null);
        }
        slots.push(item);
        return Ok(slots.len() - 1);
    }
    Err(format!(
        "в группе «{}» нет свободных ячеек: освободите одну",
        group.title()
    ))
}

/// Убрать предмет: ячейка становится пустой (номера соседних не сдвигаются).
///
/// # Errors
/// Текст по-русски, если такой ячейки нет.
pub fn clear_slot(slots: &mut [Value], cell: usize) -> Result<Value, String> {
    slots
        .get_mut(cell)
        .map(std::mem::take)
        .ok_or_else(|| format!("ячейки {cell} нет"))
}

/// Добавить вещь в список записи героя: пара «группа, предмет» (`hero_records[].items`) или
/// просто предмет (`hero_records[].implants`).
///
/// # Errors
/// Текст по-русски, если группа в записях героев не хранится.
pub fn add_to_record(
    list: &mut Vec<Value>,
    group: Group,
    item: Value,
    implants: bool,
) -> Result<(), String> {
    if implants {
        list.push(item);
        return Ok(());
    }
    let name = group
        .record_name()
        .ok_or_else(|| "импланты в записи героя лежат отдельным списком «implants»".to_owned())?;
    list.push(json!([name, item]));
    Ok(())
}

/// Убрать вещь из списка записи героя по номеру.
///
/// # Errors
/// Текст по-русски, если такого номера нет.
pub fn remove_from_record(list: &mut Vec<Value>, index: usize) -> Result<Value, String> {
    if index < list.len() {
        Ok(list.remove(index))
    } else {
        Err(format!("вещи с номером {index} нет"))
    }
}

/// Короткая подпись предмета для списка: `Weapon: penta6 (14 патр.)`.
#[must_use]
pub fn describe_item(item: &Value) -> String {
    let Some((variant, body)) = item.as_object().and_then(|map| map.iter().next()) else {
        return item.to_string();
    };
    let text = |v: &Value| v.as_str().map(str::to_owned);
    match body {
        Value::String(name) => format!("{variant}: {name}"),
        Value::Number(amount) => format!("{variant}: {amount}"),
        Value::Object(fields) => {
            let name = fields
                .get("weapon")
                .or_else(|| fields.get("ammo"))
                .or_else(|| fields.get("equipment"))
                .and_then(text)
                .unwrap_or_default();
            let tail = fields
                .get("rounds")
                .or_else(|| fields.get("count"))
                .or_else(|| fields.get("charge"))
                .filter(|v| !v.is_null())
                .map_or_else(String::new, |v| format!(" ({v})"));
            format!("{variant}: {name}{tail}")
        }
        _ => variant.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: &str, charge: Option<i32>) -> Entry {
        Entry {
            name: name.into(),
            title: String::new(),
            kind: kind.into(),
            status: String::new(),
            charge,
        }
    }

    #[test]
    fn items_take_the_shape_the_save_uses() {
        assert_eq!(
            make_item(Table::Weapons, &entry("penta6", "", None), 0),
            json!({"Weapon": {"weapon": "penta6", "ammo": null, "rounds": null}})
        );
        assert_eq!(
            make_item(Table::Ammunition, &entry("a", "", None), 30),
            json!({"Ammo": {"ammo": "a", "count": 30}})
        );
        assert_eq!(
            make_item(
                Table::Equipment,
                &entry("standart_medikit", "medic", Some(24)),
                0
            ),
            json!({"Medikit": {"equipment": "standart_medikit", "charge": 24}})
        );
        assert_eq!(
            make_item(Table::Equipment, &entry("shield1", "shield", None), 0),
            json!({"Shield": "shield1"})
        );
        assert_eq!(
            make_item(Table::Armors, &entry("x", "", None), 0),
            json!({"Armor": "x"})
        );
        assert_eq!(
            make_item(Table::Grenades, &entry("g", "", None), 0),
            json!({"Grenade": "g"})
        );
    }

    #[test]
    fn adding_goes_to_the_first_free_cell_of_the_group() {
        let mut slots = vec![Value::Null; 22];
        slots[3] = json!({"Armor": "a"});
        // Руки: одна ячейка и она занята.
        assert!(add_to_slots(&mut slots, Group::Hands, json!({"Armor": "b"})).is_err());
        assert_eq!(
            add_to_slots(&mut slots, Group::KneeLeft, json!({"Grenade": "g"})),
            Ok(4)
        );
        assert_eq!(
            add_to_slots(&mut slots, Group::KneeLeft, json!({"Grenade": "g"})),
            Ok(5)
        );
        assert_eq!(
            add_to_slots(&mut slots, Group::Backpack, json!({"Key": "k"})),
            Ok(22)
        );
        assert_eq!(slots.len(), 23);
        // Освободилась ячейка внутри рюкзака — берётся она, а не конец.
        slots.push(json!({"Key": "z"}));
        assert!(clear_slot(&mut slots, 22).is_ok());
        assert_eq!(
            add_to_slots(&mut slots, Group::Backpack, json!({"Key": "n"})),
            Ok(22)
        );
        assert_eq!(slots.len(), 24);
        assert!(clear_slot(&mut slots, 99).is_err());
    }

    #[test]
    fn a_backpack_grows_even_when_the_list_is_shorter_than_the_fixed_cells() {
        let mut slots = Vec::new();
        assert_eq!(
            add_to_slots(&mut slots, Group::Backpack, json!({"Key": "k"})),
            Ok(22)
        );
        assert_eq!(slots.len(), 23);
    }

    #[test]
    fn cells_map_back_to_groups() {
        assert_eq!(Group::of_cell(0), None);
        assert_eq!(Group::of_cell(3), Some(Group::Hands));
        assert_eq!(Group::of_cell(8), Some(Group::KneeRight));
        assert_eq!(Group::of_cell(12), Some(Group::Implants));
        assert_eq!(Group::of_cell(40), Some(Group::Backpack));
    }

    #[test]
    fn record_lists_hold_pairs_and_bare_implants() {
        let mut items = Vec::new();
        add_to_record(&mut items, Group::Backpack, money_item(300), false).unwrap();
        assert_eq!(items[0], json!(["Backpack", {"Money": 300}]));
        assert!(add_to_record(&mut items, Group::Implants, key_item("k"), false).is_err());
        let mut implants = Vec::new();
        add_to_record(
            &mut implants,
            Group::Implants,
            json!({"Implant": "db"}),
            true,
        )
        .unwrap();
        assert_eq!(implants[0], json!({"Implant": "db"}));
        assert!(remove_from_record(&mut items, 0).is_ok());
        assert!(remove_from_record(&mut items, 0).is_err());
    }

    #[test]
    fn items_are_described_in_one_line() {
        assert_eq!(
            describe_item(&json!({"Weapon": {"weapon": "penta6", "ammo": "s", "rounds": 14}})),
            "Weapon: penta6 (14)"
        );
        assert_eq!(describe_item(&json!({"Armor": "x"})), "Armor: x");
        assert_eq!(describe_item(&json!({"Money": 300})), "Money: 300");
    }

    fn game_root() -> std::path::PathBuf {
        std::env::var_os("KDR_GAME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")
            })
    }

    /// Каталог читает настоящие таблицы игры (если данные есть) и знает все виды снаряжения.
    #[test]
    fn the_catalog_reads_the_games_tables() {
        let root = game_root();
        if !root.join("Data").is_dir() {
            eprintln!("данных игры нет — проверка каталога пропущена");
            return;
        }
        let catalog = Catalog::load(&root).expect("таблицы читаются");
        assert!(catalog.weapons.iter().any(|e| e.name == "penta6"));
        assert!(catalog
            .ammunition
            .iter()
            .any(|e| e.name == "standart_police_shell"));
        assert!(!catalog.armors.is_empty() && !catalog.grenades.is_empty());
        let variant = |name: &str| {
            let e = catalog.equipment.iter().find(|e| e.name == name).unwrap();
            equipment_variant(&e.kind, &e.status)
        };
        assert_eq!(variant("standart_medikit"), "Medikit");
        assert_eq!(variant("metabolism_accelerator"), "Implant");
        assert_eq!(variant("database"), "Implant");
        assert_eq!(variant("standart_shield"), "Shield");
        assert_eq!(variant("handycam"), "Camera");
        assert_eq!(variant("termoscanner"), "Scanner");
        assert_eq!(variant("back_key"), "Key");
    }
}
