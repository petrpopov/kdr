//! Корпусный гейт ДВИЖКА СЛОТОВ (M8, блок 3) на ШИПНУТЫХ данных.
//!
//! Арифметику держит `oracle_m8_slots.rs` (золотые таблицы, снятые ИСПОЛНЕНИЕМ байтов
//! `kdgame.exe`). Здесь — то, что синтетика не ловит: форма шипнутых
//! `Scripts/interface/InventorySlots.txt` и `TradeSlots.txt`, соответствие их строк фабрике
//! стратегий, и три вывода из ДАННЫХ, на которых стоит порт
//! (`armors.txt::type` = шлем, `armors.txt::suit` = скафандр, восемь ключей отказа в
//! `str_res.txt`).

use kdgame::logic::items::ItemTables;
use kdgame::logic::slots::{
    self, Capacity, CellRect, Expansion, SlotTable, INVENTORY_SLOT_BINDINGS, TRADE_SLOT_BINDINGS,
};
use kdgame::logic::str_res::StringTable;
use kdgame::logic::tables::load_logic_table;
use kdgame::shell::Assets;
use std::collections::BTreeSet;
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn assets() -> Option<Assets> {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR));
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

/// 16 колонок, в порядке файла. Первая озаглавлена по-русски («название слота») в CP1251,
/// поэтому её имя здесь и не проверяется по строке — оно читается по номеру.
const COLUMNS: [&str; 15] = [
    "x",
    "y",
    "width",
    "height",
    "one_item",
    "left_align",
    "unlimited",
    "selected_image",
    "si_x",
    "si_y",
    "expansion_mode",
    "always_busy",
    "region0",
    "region2",
    "region3",
];

#[test]
fn both_shipped_slot_tables_have_the_same_sixteen_columns() {
    let Some(assets) = assets() else { return };
    for name in ["InventorySlots", "TradeSlots"] {
        let table = kdgame::logic::tables::load_table_file(&assets.screen_file(name), name)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(table.columns().len(), 16, "{name}: колонок");
        for column in COLUMNS {
            assert!(
                table.column_index(column).is_some(),
                "{name}: нет колонки {column}"
            );
        }
    }
}

/// Строки обеих шипнутых таблиц — ровно те, которым конструкторы экранов раздают стратегии
/// (`sub_5892F0` и `sub_586EA0`), и в ТОМ ЖЕ порядке: вектор `DragDropManager+32`
/// индексируется номером строки данных, так что перестановка строк сломала бы всё.
#[test]
fn every_shipped_row_is_the_row_the_screen_constructor_expects() {
    let Some(assets) = assets() else { return };
    for (name, bindings) in [
        ("InventorySlots", &INVENTORY_SLOT_BINDINGS[..]),
        ("TradeSlots", &TRADE_SLOT_BINDINGS[..]),
    ] {
        let table =
            SlotTable::load(&assets, name).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(table.len(), bindings.len(), "{name}: строк данных");
        for (slot, (expected, id, _decorator)) in table.slots.iter().zip(bindings) {
            assert_eq!(&slot.name, expected, "{name}: порядок строк");
            assert!(
                slots::strategy_for_id(*id).is_some(),
                "{name}/{expected}: фабрика не знает id {id}"
            );
        }
    }
}

/// Экраны инвентаря и торговли авторены под **800×600**, и это видно по данным, а не только по
/// коду: `S_GROUND` доходит до `(680, 560)`, `S_BACKPACK` — до `(710, 409)`. В 640×480 не влезло
/// бы ни то, ни другое, а значит и размер ячейки в 10 пикселей подтверждается файлом.
#[test]
fn every_shipped_slot_fits_800x600_and_would_not_fit_640x480() {
    let Some(assets) = assets() else { return };
    let mut reaches_past_640 = false;
    let mut reaches_past_480 = false;
    for name in ["InventorySlots", "TradeSlots"] {
        let table =
            SlotTable::load(&assets, name).unwrap_or_else(|error| panic!("{name}: {error}"));
        for slot in &table.slots {
            let [left, top, right, bottom] = slot.region();
            assert!(left >= 0 && top >= 0, "{name}/{}", slot.name);
            assert!(
                right <= 800 && bottom <= 600,
                "{name}/{}: {right}×{bottom}",
                slot.name
            );
            reaches_past_640 |= right > 640;
            reaches_past_480 |= bottom > 480;
        }
    }
    assert!(
        reaches_past_640 && reaches_past_480,
        "640×480 исключено данными"
    );
}

/// Шипнутые значения строка в строку — то, что заметит любую потерю колонки, инверсию
/// `left_align` или прочтение `always_busy` как флага.
#[test]
fn the_shipped_geometry_is_what_the_recon_measured() {
    let Some(assets) = assets() else { return };
    let inventory = SlotTable::load(&assets, "InventorySlots").expect("InventorySlots");
    let expected: [(&str, i32, i32, i32, i32, Capacity, bool); 8] = [
        ("S_GROUND", 410, 430, 27, 13, Capacity::Unlimited, false),
        ("S_BACKPACK", 420, 309, 29, 10, Capacity::Normal, true),
        ("S_KNEE_LEFT", 430, 265, 4, 4, Capacity::Normal, false),
        ("S_KNEE_RIGHT", 500, 265, 4, 4, Capacity::Normal, false),
        ("S_HANDS", 430, 220, 16, 4, Capacity::OneItem, false),
        ("S_BODY", 450, 122, 6, 7, Capacity::OneItem, false),
        ("S_IMPLANT", 405, 120, 2, 16, Capacity::Normal, false),
        ("S_HEAD", 462, 91, 4, 3, Capacity::OneItem, false),
    ];
    for (name, x, y, width, height, capacity, left_align) in expected {
        let slot = inventory.get(name).unwrap_or_else(|| panic!("нет {name}"));
        assert_eq!((slot.x, slot.y), (x, y), "{name}: начало");
        assert_eq!((slot.width, slot.height), (width, height), "{name}: ячеек");
        assert_eq!(slot.capacity, capacity, "{name}: режим");
        assert_eq!(
            slot.left_align, left_align,
            "{name}: left_align ИНВЕРТИРОВАН"
        );
    }
    // Единственный слот с прямоугольником «занято навсегда» -- рюкзак, и он один.
    let with_rects: Vec<&str> = inventory
        .slots
        .iter()
        .filter(|slot| !slot.always_busy.is_empty())
        .map(|slot| slot.name.as_str())
        .collect();
    assert_eq!(with_rects, vec!["S_BACKPACK"]);
    assert_eq!(
        inventory.get("S_BACKPACK").expect("S_BACKPACK").always_busy,
        vec![CellRect {
            x0: 0,
            y0: 0,
            x1: 21,
            y1: 6
        }]
    );
    // Направление роста задано только у двух «бесконечных» слотов.
    assert_eq!(
        inventory.get("S_GROUND").expect("S_GROUND").expansion,
        Some(Expansion::ToRight)
    );
    assert_eq!(inventory.get("S_HANDS").expect("S_HANDS").expansion, None);
    let trade = SlotTable::load(&assets, "TradeSlots").expect("TradeSlots");
    let counter = trade.get("S_TRADE").expect("S_TRADE");
    assert_eq!(counter.capacity, Capacity::Unlimited);
    assert_eq!(counter.expansion, Some(Expansion::ToDown));
    assert_eq!(counter.region(), [111, 245, 331, 385]);
}

/// Кроме первой строки прилавка, обе шипнутые таблицы совпадают ячейка в ячейку — если однажды
/// разойдутся, у порта появится два разных инвентаря, а он об этом не узнает.
#[test]
fn the_trade_table_is_the_inventory_table_with_a_counter_on_top() {
    let Some(assets) = assets() else { return };
    let inventory = SlotTable::load(&assets, "InventorySlots").expect("InventorySlots");
    let trade = SlotTable::load(&assets, "TradeSlots").expect("TradeSlots");
    assert_eq!(trade.len(), inventory.len() + 1);
    for (shop, own) in trade.slots.iter().skip(1).zip(&inventory.slots) {
        assert_eq!(shop, own, "строка {} разошлась", own.name);
    }
}

/// Г-образная свободная зона рюкзака: `29×10` ячеек минус навсегда занятые `21×6` = 164.
#[test]
fn the_shipped_backpack_leaves_exactly_164_free_cells() {
    let Some(assets) = assets() else { return };
    let backpack = SlotTable::load(&assets, "InventorySlots")
        .expect("InventorySlots")
        .get("S_BACKPACK")
        .expect("S_BACKPACK")
        .grid();
    let free = (0..backpack.width())
        .flat_map(|x| (0..backpack.height()).map(move |y| (x, y)))
        .filter(|&(x, y)| backpack.cell(x, y) == Some(slots::CELL_FREE))
        .count();
    assert_eq!(free, 164);
    assert!(
        !backpack.cell_is_open(20, 5),
        "верхний левый прямоугольник закрыт"
    );
    assert!(backpack.cell_is_open(20, 6));
    assert!(backpack.cell_is_open(21, 5));
}

/// ⭐ Вывод из ДАННЫХ, на котором стоит [`slots::armor_is_helmet`]: шипнутая броня делится на
/// две группы ровно по колонке `type`, и деление совпадает с размерами двух слотов, в которые
/// броню вообще можно положить.
///
/// `S_HEAD` — `4×3` ячейки, `S_BODY` — `6×7`. Все `energy`-брони имеют `item_width×item_height`
/// ровно `4×3`, все `strike` — `6×6` или `6×7`. Никакая `strike` не влезает в голову и никакая
/// `energy` не заполняет корпус, так что другого прочтения `sub_53BBD0` данные не допускают.
#[test]
fn the_shipped_armours_split_into_helmets_and_bodies_by_their_footprint() {
    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("таблицы предметов");
    let slots_table = SlotTable::load(&assets, "InventorySlots").expect("InventorySlots");
    let head = slots_table.get("S_HEAD").expect("S_HEAD");
    let body = slots_table.get("S_BODY").expect("S_BODY");
    assert_eq!((head.width, head.height), (4, 3));
    assert_eq!((body.width, body.height), (6, 7));

    let mut helmets = 0;
    let mut bodies = 0;
    for (name, armor) in &tables.armors {
        let footprint = (armor.common.item_width, armor.common.item_height);
        if slots::armor_is_helmet(&armor.armor_type) {
            helmets += 1;
            assert_eq!(
                footprint,
                (head.width, head.height),
                "{name}: шлем в голову"
            );
        } else {
            bodies += 1;
            assert!(
                footprint.0 <= body.width && footprint.1 <= body.height,
                "{name}: корпусная броня {footprint:?} в слот {}×{}",
                body.width,
                body.height
            );
            assert!(
                footprint != (head.width, head.height),
                "{name}: корпусная броня не должна совпадать со шлемом по размеру"
            );
        }
    }
    assert!(
        helmets > 0 && bodies > 0,
        "{helmets} шлемов, {bodies} корпусных"
    );
    assert_eq!(helmets + bodies, tables.armors.len());
}

/// ⭐ Второй вывод из данных: скафандр ровно один, и это `mars_dril_m2` — та самая броня, из-за
/// которой существует отказ `aui_can_not_use_scuba`.
#[test]
fn exactly_one_shipped_armour_is_a_spacesuit() {
    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("таблицы предметов");
    let scuba: Vec<&str> = tables
        .armors
        .iter()
        .filter(|(_, armor)| slots::armor_is_scuba(&armor.suit))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(scuba, vec!["mars_dril_m2"]);
}

/// Все восемь ключей отказа обязаны существовать в шипнутом `str_res.txt`, включая авторскую
/// опечатку `aiu_pack_is_full`. Ключ, которого там нет, показал бы игроку пустую строку.
#[test]
fn every_refusal_key_exists_in_the_shipped_string_table() {
    let Some(assets) = assets() else { return };
    let table = load_logic_table(&assets, "str_res").expect("str_res.txt");
    let strings = StringTable::from_table(&table);
    for code in 1..=8 {
        let refusal = slots::Refusal::from_code(code).expect("код отказа");
        let key = slots::refusal_message(refusal).expect("ключ");
        assert!(
            !strings.get(key).is_empty(),
            "код {code}: ключ {key} отсутствует в str_res.txt"
        );
    }
    // Опечатка -- авторская: `aui_pack_is_full` в файле НЕТ, есть `aiu_`.
    assert!(!strings.get("aiu_pack_is_full").is_empty());
    assert!(strings.get("aui_pack_is_full").is_empty());
}

/// Каждый шипнутый предмет обязан складываться в [`slots::ItemFacts`] и в размер иконки —
/// иначе предикат приёма спросит у него то, чего порт не знает.
#[test]
fn every_shipped_item_resolves_into_facts_and_a_footprint() {
    use kdgame::logic::carried::Carried;
    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("таблицы предметов");
    let mut items: Vec<Carried> = Vec::new();
    items.extend(tables.weapons.keys().map(|name| Carried::Weapon {
        weapon: name.clone(),
        ammo: None,
        rounds: None,
    }));
    items.extend(tables.ammunition.keys().map(|name| Carried::Ammo {
        ammo: name.clone(),
        count: None,
    }));
    items.extend(
        tables
            .armors
            .keys()
            .map(|name| Carried::Armor(name.clone())),
    );
    items.extend(
        tables
            .grenades
            .keys()
            .map(|name| Carried::Grenade(name.clone())),
    );
    items.extend(
        tables
            .equipment
            .keys()
            .map(|name| Carried::Implant(name.clone())),
    );
    assert!(
        items.len() > 150,
        "шипнутых предметов всего {}",
        items.len()
    );

    let ground = SlotTable::load(&assets, "InventorySlots")
        .expect("InventorySlots")
        .get("S_GROUND")
        .expect("S_GROUND")
        .grid();
    for item in &items {
        let facts = slots::facts_for(item, &tables)
            .unwrap_or_else(|| panic!("{item:?}: не собрались факты"));
        assert!(facts.weight >= 0.0, "{item:?}: отрицательный вес");
        let (width, height) = slots::footprint(item, &tables)
            .unwrap_or_else(|| panic!("{item:?}: нет размера иконки"));
        assert!(width > 0 && height > 0, "{item:?}: размер {width}×{height}");
        assert!(
            width <= ground.width() && height <= ground.height(),
            "{item:?}: {width}×{height} не влезает даже на землю"
        );
    }

    // Ключ и деньги записи в таблицах не называют вовсе -- у них нулевые требования, а не
    // «неизвестно»; а вот выдуманное имя обязано дать `None`.
    assert!(slots::facts_for(&Carried::Key("pass".into()), &tables).is_some());
    assert!(slots::facts_for(&Carried::Money(Some(10)), &tables).is_some());
    assert!(slots::facts_for(&Carried::Armor("нет такой брони".into()), &tables).is_none());
}

/// Каждый шипнутый предмет обязан ложиться хотя бы в ОДИН слот-контейнер, иначе он был бы
/// недостижим для игрока.
#[test]
fn every_shipped_item_fits_at_least_one_container() {
    use kdgame::logic::carried::Carried;
    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("таблицы предметов");
    let inventory = SlotTable::load(&assets, "InventorySlots").expect("InventorySlots");
    let containers: Vec<&str> = vec!["S_BACKPACK", "S_KNEE_LEFT", "S_KNEE_RIGHT", "S_GROUND"];
    let mut only_ground = BTreeSet::new();
    for name in tables.weapons.keys() {
        let item = Carried::Weapon {
            weapon: name.clone(),
            ammo: None,
            rounds: None,
        };
        let (width, height) = slots::footprint(&item, &tables).expect("размер");
        let fits: Vec<&str> = containers
            .iter()
            .copied()
            .filter(|slot| {
                let mut grid = inventory.get(slot).expect(slot).grid();
                grid.place(width, height).is_some()
            })
            .collect();
        assert!(
            !fits.is_empty(),
            "{name}: {width}×{height} никуда не влезает"
        );
        if fits == vec!["S_GROUND"] {
            only_ground.insert(name.clone());
        }
    }
    assert!(
        only_ground.is_empty(),
        "оружие, которое нельзя унести: {only_ground:?}"
    );
}
