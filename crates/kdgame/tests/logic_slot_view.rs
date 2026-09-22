//! M8/B3-1: the screen half of the slots engine — [`slot_view`].
//!
//! Split the way `tests/logic_slots.rs` and `tests/screen_content.rs` already are: the exact-value
//! and boundary cases here are SYNTHETIC (a hand-written `InventorySlots`-shaped table, exactly like
//! `slots.rs`'s own embedded fixture), so they run with no game data at all; the two corpus-shaped
//! cases (`icon_path` against the shipped `amc4`, and every shipped item's icon resolving through
//! [`Assets`]) skip when `KDR_GAME_DIR` is not mounted.

use kdgame::logic::carried::Carried;
use kdgame::logic::death::{Group, Inventory, FIXED_SLOTS};
use kdgame::logic::items::{
    AmmoInfo, ArmorInfo, DamageType, EquipmentInfo, GrenadeInfo, ItemCommon, ItemTables, WeaponInfo,
};
use kdgame::logic::slot_view::{self, CellMemory, SlotHit, SlotLayout};
use kdgame::logic::slots::{Decorator, Placed, SlotTable};
use kdgame::shell::Assets;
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

// -------------------------------------------------------------------------------------------
// A hand-written `InventorySlots.txt`-shaped table -- same 16 columns and CP1251 header cell as
// `slots.rs`'s own embedded fixture, extended with the rows THIS module's tests need.
// -------------------------------------------------------------------------------------------

const SLOT_FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_BACKPACK\t420\t309\t29\t10\t0\t0\t0\tpictures/interface/InventoryScreen/backpack_s.tga\t420\t308\t\t1\t0,0,21,6\t\t\r\n\
S_HEAD\t100\t100\t2\t1\t0\t1\t0\tpictures/interface/InventoryScreen/head_s.tga\t100\t100\t\t0\t\t\t\r\n\
S_ONE_ITEM\t200\t200\t1\t1\t1\t1\t0\t\t200\t200\t\t0\t\t\t\r\n\
S_ORDER\t300\t300\t1\t1\t0\t1\t0\t\t300\t300\t\t0\t\t\t\r\n\
S_GROUND_SMALL\t0\t0\t27\t1\t0\t1\t1\t\t0\t0\tto_right\t0\t\t\t\r\n\
S_MEM\t400\t400\t3\t1\t0\t1\t0\t\t400\t400\t\t0\t\t\t\r\n\
S_MEM_B\t500\t400\t3\t1\t0\t1\t0\t\t500\t400\t\t0\t\t\t\r\n";

fn fixture() -> SlotTable {
    SlotTable::parse("InventorySlots.txt", SLOT_FIXTURE).expect("fixture table")
}

// -------------------------------------------------------------------------------------------
// Minimal hand-built item records -- only `common` (`item_width`/`item_height`/`item_shader`)
// matters to any test here; every other column is a harmless default/zero.
// -------------------------------------------------------------------------------------------

fn common(width: i32, height: i32) -> ItemCommon {
    ItemCommon {
        sys_name: String::new(),
        name: String::new(),
        basic_cost: 0,
        item_model: String::new(),
        item_shader: String::new(),
        item_width: width,
        item_height: height,
        description: String::new(),
    }
}

fn weapon_1x1() -> WeaponInfo {
    WeaponInfo {
        common: common(1, 1),
        ..WeaponInfo::default()
    }
}

fn weapon_2x1() -> WeaponInfo {
    WeaponInfo {
        common: common(2, 1),
        ..WeaponInfo::default()
    }
}

fn grenade_1x1() -> GrenadeInfo {
    GrenadeInfo {
        common: common(1, 1),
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

#[allow(dead_code)]
fn ammo_1x1() -> AmmoInfo {
    AmmoInfo {
        common: common(1, 1),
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

#[allow(dead_code)]
fn armor_1x1() -> ArmorInfo {
    ArmorInfo {
        common: common(1, 1),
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

#[allow(dead_code)]
fn equipment_1x1() -> EquipmentInfo {
    EquipmentInfo {
        common: common(1, 1),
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

// -------------------------------------------------------------------------------------------
// Exact-value geometry -- no game data needed at all.
// -------------------------------------------------------------------------------------------

/// The rect formula itself: `4×3` in cell `(2, 1)` of a slot whose own pixel origin is
/// `(420, 309)` (`S_BACKPACK`'s shipped `x, y`) lands at exactly `[440, 319, 480, 349]`.
#[test]
fn item_rect_matches_the_authored_formula_exactly() {
    let rect = slot_view::item_rect((420, 309), Placed { x: 2, y: 1 }, (4, 3));
    assert_eq!(rect, [440, 319, 480, 349]);
}

/// Hit-test: a pixel exactly on a CELL boundary belongs to the cell to its right; one pixel to
/// its left still belongs to the cell before it. `S_HEAD` here is `100,100` to `120,110`, two
/// cells wide, boundary at `x = 110`.
#[test]
fn hit_test_attributes_the_cell_boundary_pixel_to_the_cell_on_its_right() {
    let table = fixture();
    let inventory: Inventory<Carried> = Inventory::new();
    let tables = ItemTables::default();
    let layout = SlotLayout::build(&table, &[("S_HEAD", 1, None)], &inventory, &[], &tables);

    assert_eq!(
        layout.hit(109, 105),
        Some(SlotHit::Cell {
            group: 0,
            cell: (0, 0),
            open: true
        }),
        "один пиксель левее границы -- ещё ячейка 0"
    );
    assert_eq!(
        layout.hit(110, 105),
        Some(SlotHit::Cell {
            group: 0,
            cell: (1, 0),
            open: true
        }),
        "ровно на границе -- уже ячейка 1"
    );
    // Вне прямоугольника группы -- совсем нет попадания.
    assert_eq!(layout.hit(99, 105), None);
    assert_eq!(
        layout.hit(120, 105),
        None,
        "правая граница региона исключена"
    );
}

/// `always_busy` of a rucksack-shaped grid (`0,0,21,6` over a `29×10` slot, same numbers as the
/// shipped `S_BACKPACK`): the corner cell is closed forever, the cell just past the rectangle is
/// open.
#[test]
fn always_busy_cell_is_closed_and_its_neighbour_is_open() {
    let table = fixture();
    let inventory: Inventory<Carried> = Inventory::new();
    let tables = ItemTables::default();
    let layout = SlotLayout::build(&table, &[("S_BACKPACK", 9, None)], &inventory, &[], &tables);

    // Origin (420, 309); cell (20, 5) is the corner of the `always_busy` rect, still inside it.
    assert_eq!(
        layout.hit(420 + 205, 309 + 55),
        Some(SlotHit::Cell {
            group: 0,
            cell: (20, 5),
            open: false
        })
    );
    // Cell (21, 5) is one column past the rect -- open.
    assert_eq!(
        layout.hit(420 + 215, 309 + 55),
        Some(SlotHit::Cell {
            group: 0,
            cell: (21, 5),
            open: true
        })
    );
}

/// `Capacity::OneItem`: the screen slot only ever holds one item, so a second one -- even from a
/// group ([`Group::Backpack`]) whose own `Inventory` range is not limited to one slot at all --
/// goes to `overflow`.
#[test]
fn one_item_capacity_overflows_the_second_item() {
    let table = fixture();
    let mut inventory: Inventory<Carried> = Inventory::new();
    let first = inventory
        .insert(Group::Backpack, Carried::Grenade("g1".to_owned()))
        .expect("first insert");
    let second = inventory
        .insert(Group::Backpack, Carried::Grenade("g2".to_owned()))
        .expect("second insert");
    assert_eq!(
        first, FIXED_SLOTS,
        "первая вставка растит рюкзак с самого начала"
    );
    assert_eq!(second, FIXED_SLOTS + 1);

    let mut tables = ItemTables::default();
    tables.grenades.insert("g1".to_owned(), grenade_1x1());
    tables.grenades.insert("g2".to_owned(), grenade_1x1());

    let layout = SlotLayout::build(&table, &[("S_ONE_ITEM", 9, None)], &inventory, &[], &tables);
    let group = &layout.groups[0];
    assert_eq!(group.items.len(), 1, "второй предмет не влезает");
    assert_eq!(group.items[0].inventory_slot, first);
    assert_eq!(group.overflow, vec![second]);
}

/// `Capacity::Unlimited` + `to_right`: a `27`-wide, one-tall grid fits exactly 27 `1×1` items;
/// the 28th does not fit anywhere in it, so the grid grows a column and the 28th lands there.
#[test]
fn unlimited_to_right_grows_on_the_twenty_eighth_item() {
    let table = fixture();
    let inventory: Inventory<Carried> = Inventory::new();
    let mut tables = ItemTables::default();
    tables.weapons.insert("g".to_owned(), weapon_1x1());
    let ground: Vec<Carried> = (0..28)
        .map(|_| Carried::Weapon {
            weapon: "g".to_owned(),
            ammo: None,
            rounds: None,
        })
        .collect();

    let layout = SlotLayout::build(
        &table,
        &[("S_GROUND_SMALL", 6, None)],
        &inventory,
        &ground,
        &tables,
    );
    let group = &layout.groups[0];
    assert_eq!(group.items.len(), 28, "все 28 легли, никто не потерян");
    assert!(group.overflow.is_empty());
    assert_eq!(group.grid.width(), 28, "сетка выросла на один столбец");
    assert_eq!(
        group.items[27].cell,
        Placed { x: 27, y: 0 },
        "28-й предмет лёг в НОВЫЙ, только что выросший столбец"
    );
}

/// `sub_5B2190`'s four passes: a backpack holding a grenade (inserted FIRST, so it is earlier in
/// `Inventory` order) and a firearm (inserted SECOND) offers the FIREARM to the grid first --
/// checked by which one wins the single contested cell, not by list order.
#[test]
fn firearms_are_offered_to_the_grid_before_grenades() {
    let table = fixture();
    let mut inventory: Inventory<Carried> = Inventory::new();
    let grenade_slot = inventory
        .insert(Group::Backpack, Carried::Grenade("g".to_owned()))
        .expect("grenade inserted first");
    let firearm_slot = inventory
        .insert(
            Group::Backpack,
            Carried::Weapon {
                weapon: "w".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("firearm inserted second");
    assert!(
        grenade_slot < firearm_slot,
        "в `Inventory` граната действительно раньше ствола"
    );

    let mut tables = ItemTables::default();
    tables.grenades.insert("g".to_owned(), grenade_1x1());
    tables.weapons.insert("w".to_owned(), weapon_1x1());

    let layout = SlotLayout::build(&table, &[("S_ORDER", 9, None)], &inventory, &[], &tables);
    let group = &layout.groups[0];
    assert_eq!(
        group.items.len(),
        1,
        "сетка на одну ячейку -- второй предмет обязан переполниться"
    );
    assert_eq!(
        group.items[0].inventory_slot, firearm_slot,
        "ствол занял единственную ячейку, а не граната"
    );
    assert_eq!(group.overflow, vec![grenade_slot]);
}

// -------------------------------------------------------------------------------------------
// ⭐ Блок A -- память ячеек: раскладка переживает кадр.
//
// Сетка везде `S_MEM` -- `3×1`, `left_align = 1` (обычный first-fit слева направо), стратегия `9`
// (`Group::Backpack`). Ожидаемые ячейки посчитаны РУКАМИ по этой геометрии, а не снятием с
// проверяемого кода.
// -------------------------------------------------------------------------------------------

const MEM_BINDINGS: &[(&str, u8, Option<Decorator>)] = &[("S_MEM", 9, None)];

/// `(слот инвентаря, ячейка)` для каждой группы раскладки, в её собственном порядке `items`.
fn cells(layout: &SlotLayout, group: usize) -> Vec<(usize, Placed)> {
    layout.groups[group]
        .items
        .iter()
        .map(|item| (item.inventory_slot, item.cell))
        .collect()
}

/// Ствол `1×1`, граната `1×1`, броня `1×1` в рюкзаке -- три предмета на сетку `3×1`.
fn three_items() -> (ItemTables, Inventory<Carried>, usize, usize, usize) {
    let mut tables = ItemTables::default();
    tables.weapons.insert("w".to_owned(), weapon_1x1());
    tables.grenades.insert("g".to_owned(), grenade_1x1());
    tables.armors.insert("a".to_owned(), armor_1x1());
    let mut inventory: Inventory<Carried> = Inventory::new();
    let weapon = inventory
        .insert(
            Group::Backpack,
            Carried::Weapon {
                weapon: "w".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("ствол вставлен");
    let grenade = inventory
        .insert(Group::Backpack, Carried::Grenade("g".to_owned()))
        .expect("граната вставлена");
    let armor = inventory
        .insert(Group::Backpack, Carried::Armor("a".to_owned()))
        .expect("броня вставлена");
    (tables, inventory, weapon, grenade, armor)
}

/// ⭐ ГЛАВНЫЙ тест блока: два ПОДРЯД вызова [`SlotLayout::build_with_memory`] с одной и той же
/// непустой памятью дают одни и те же ячейки -- то, чего не делал `interface_overlay` до этого
/// блока, пересобирая раскладку first-fit'ом каждый кадр.
///
/// Ожидаемые значения выписаны точными, а не проверкой «одинаковые»: сравнение двух вызовов между
/// собой прошло бы и на коде, который каждый раз ошибается ОДИНАКОВО.
#[test]
fn two_builds_with_the_same_memory_land_every_item_in_the_same_cell() {
    let table = fixture();
    let (tables, inventory, weapon, grenade, armor) = three_items();

    // Без памяти: ведро 0 (ствол), ведро 1 (граната), ведро 3 (броня) -- слева направо.
    let plain = SlotLayout::build(&table, MEM_BINDINGS, &inventory, &[], &tables);
    assert_eq!(
        cells(&plain, 0),
        vec![
            (weapon, Placed { x: 0, y: 0 }),
            (grenade, Placed { x: 1, y: 0 }),
            (armor, Placed { x: 2, y: 0 }),
        ]
    );

    // Игрок поменял местами гранату и броню -- ровно это и запомнил бы объект вида оригинала.
    let mut memory = CellMemory::new();
    memory.remember(0, weapon, Placed { x: 0, y: 0 });
    memory.remember(0, grenade, Placed { x: 2, y: 0 });
    memory.remember(0, armor, Placed { x: 1, y: 0 });

    let first =
        SlotLayout::build_with_memory(&table, MEM_BINDINGS, &inventory, &[], &tables, &memory);
    let second =
        SlotLayout::build_with_memory(&table, MEM_BINDINGS, &inventory, &[], &tables, &memory);
    let expected = vec![
        (weapon, Placed { x: 0, y: 0 }),
        (grenade, Placed { x: 2, y: 0 }),
        (armor, Placed { x: 1, y: 0 }),
    ];
    assert_eq!(cells(&first, 0), expected, "первый кадр");
    assert_eq!(cells(&second, 0), expected, "второй кадр -- те же ячейки");
    assert_ne!(
        cells(&plain, 0),
        expected,
        "отвергнутая гипотеза: «память ничего не меняет, first-fit и так даёт то же самое»"
    );
}

/// Вторая половина того же: когда СОСТАВ группы меняется (ствол ушёл на курсор), first-fit сдвигает
/// соседей, а память -- нет. `assert_ne!` фиксирует именно расхождение, а не только совпадение.
#[test]
fn taking_an_item_out_shifts_the_others_without_memory_but_not_with_it() {
    let table = fixture();
    let (tables, mut inventory, weapon, grenade, armor) = three_items();

    let mut memory = CellMemory::new();
    memory.remember(0, weapon, Placed { x: 0, y: 0 });
    memory.remember(0, grenade, Placed { x: 2, y: 0 });
    memory.remember(0, armor, Placed { x: 1, y: 0 });

    inventory.take(weapon).expect("ствол взят на курсор");
    memory.forget(0, weapon);

    let plain = SlotLayout::build(&table, MEM_BINDINGS, &inventory, &[], &tables);
    assert_eq!(
        cells(&plain, 0),
        vec![
            (grenade, Placed { x: 0, y: 0 }),
            (armor, Placed { x: 1, y: 0 }),
        ],
        "first-fit подтянул гранату в освободившуюся нулевую ячейку"
    );

    let kept =
        SlotLayout::build_with_memory(&table, MEM_BINDINGS, &inventory, &[], &tables, &memory);
    assert_eq!(
        cells(&kept, 0),
        vec![
            (grenade, Placed { x: 2, y: 0 }),
            (armor, Placed { x: 1, y: 0 }),
        ],
        "с памятью граната осталась там, куда её положил игрок"
    );
    assert_ne!(
        cells(&plain, 0),
        cells(&kept, 0),
        "отвергнутая гипотеза: смена состава двигает предметы одинаково с памятью и без неё"
    );
}

/// Проход памяти идёт ПЕРВЫМ: предмет без памяти не отбирает ячейку у того, кому она обещана, даже
/// если [`slot_view`]'s own `order_for_grid` предлагает его раньше.
///
/// Сетка `3×1`, ствол (ведро 0, предлагается ПЕРВЫМ) без памяти, граната (ведро 1) с памятью на
/// `(0, 0)`. Если проходы поменять местами, ствол занял бы `(0, 0)`, а граната уехала бы на `(1,0)`.
#[test]
fn a_remembered_cell_is_claimed_before_first_fit_hands_it_to_a_sibling() {
    let table = fixture();
    let (tables, inventory, weapon, grenade, armor) = three_items();
    let mut memory = CellMemory::new();
    memory.remember(0, grenade, Placed { x: 0, y: 0 });

    let layout =
        SlotLayout::build_with_memory(&table, MEM_BINDINGS, &inventory, &[], &tables, &memory);
    assert_eq!(
        cells(&layout, 0),
        vec![
            (weapon, Placed { x: 1, y: 0 }),
            (grenade, Placed { x: 0, y: 0 }),
            (armor, Placed { x: 2, y: 0 }),
        ]
    );
    assert_ne!(
        cells(&layout, 0)[0].1,
        Placed { x: 0, y: 0 },
        "отвергнутая гипотеза: first-fit отработал раньше памяти и ствол занял нулевую ячейку"
    );
}

/// Обе стороны границы «предмет влезает в запомненную ячейку»: `2×1` в сетке `3×1` влезает с `x = 1`
/// (ячейки 1 и 2) и НЕ влезает с `x = 2` (ячейки 2 и 3, третьей в сетке нет) -- во втором случае
/// предмет идёт обычным first-fit'ом, а память не чистится.
#[test]
fn a_remembered_cell_is_honoured_only_while_the_footprint_still_fits() {
    let table = fixture();
    let mut tables = ItemTables::default();
    tables.weapons.insert("w2".to_owned(), weapon_2x1());
    let mut inventory: Inventory<Carried> = Inventory::new();
    let slot = inventory
        .insert(
            Group::Backpack,
            Carried::Weapon {
                weapon: "w2".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("ствол вставлен");

    let mut fits = CellMemory::new();
    fits.remember(0, slot, Placed { x: 1, y: 0 });
    let inside =
        SlotLayout::build_with_memory(&table, MEM_BINDINGS, &inventory, &[], &tables, &fits);
    assert_eq!(cells(&inside, 0), vec![(slot, Placed { x: 1, y: 0 })]);

    let mut past_the_edge = CellMemory::new();
    past_the_edge.remember(0, slot, Placed { x: 2, y: 0 });
    let outside = SlotLayout::build_with_memory(
        &table,
        MEM_BINDINGS,
        &inventory,
        &[],
        &tables,
        &past_the_edge,
    );
    assert_eq!(
        cells(&outside, 0),
        vec![(slot, Placed { x: 0, y: 0 })],
        "не влез -- обычный first-fit, а не отказ и не потеря предмета"
    );
    assert_eq!(
        past_the_edge.cell(0, slot),
        Some(Placed { x: 2, y: 0 }),
        "память НЕ чистится тем, что ячейка не подошла -- её перезапишет следующий сброс"
    );
}

/// Ключ памяти -- ПАРА `(группа, слот)`, а не слот: две группы, обе привязанные к одному и тому же
/// `Group::Backpack` (значит, с одинаковыми номерами слотов), делят память только по своему индексу.
#[test]
fn memory_is_keyed_by_the_group_slot_pair_not_by_the_slot_alone() {
    let table = fixture();
    let (tables, inventory, weapon, grenade, armor) = three_items();
    let bindings: &[(&str, u8, Option<Decorator>)] = &[("S_MEM", 9, None), ("S_MEM_B", 9, None)];

    let mut memory = CellMemory::new();
    memory.remember(0, grenade, Placed { x: 2, y: 0 });

    let layout = SlotLayout::build_with_memory(&table, bindings, &inventory, &[], &tables, &memory);
    assert_eq!(
        cells(&layout, 0),
        vec![
            (weapon, Placed { x: 0, y: 0 }),
            (grenade, Placed { x: 2, y: 0 }),
            (armor, Placed { x: 1, y: 0 }),
        ],
        "группа 0 -- по памяти"
    );
    assert_eq!(
        cells(&layout, 1),
        vec![
            (weapon, Placed { x: 0, y: 0 }),
            (grenade, Placed { x: 1, y: 0 }),
            (armor, Placed { x: 2, y: 0 }),
        ],
        "группа 1 -- чистый first-fit, запись группы 0 к ней не относится"
    );
    assert_ne!(
        cells(&layout, 0),
        cells(&layout, 1),
        "отвергнутая гипотеза: память ключуется одним лишь номером слота"
    );
}

/// [`CellMemory::clear`] -- `SlotStrategy::Fill`: после него сборка с памятью В ТОЧНОСТИ равна
/// сборке без неё, до последнего поля [`SlotLayout`].
#[test]
fn clearing_the_memory_restores_the_plain_first_fit_layout() {
    let table = fixture();
    let (tables, inventory, weapon, grenade, armor) = three_items();
    let mut memory = CellMemory::new();
    memory.remember(0, weapon, Placed { x: 2, y: 0 });
    memory.remember(0, grenade, Placed { x: 0, y: 0 });
    memory.remember(0, armor, Placed { x: 1, y: 0 });
    assert!(!memory.is_empty());

    let moved =
        SlotLayout::build_with_memory(&table, MEM_BINDINGS, &inventory, &[], &tables, &memory);
    memory.clear();
    assert!(memory.is_empty());
    let refilled =
        SlotLayout::build_with_memory(&table, MEM_BINDINGS, &inventory, &[], &tables, &memory);
    let plain = SlotLayout::build(&table, MEM_BINDINGS, &inventory, &[], &tables);

    assert_eq!(
        refilled, plain,
        "`Fill` возвращает ровно первичную раскладку"
    );
    assert_eq!(
        cells(&refilled, 0),
        vec![
            (weapon, Placed { x: 0, y: 0 }),
            (grenade, Placed { x: 1, y: 0 }),
            (armor, Placed { x: 2, y: 0 }),
        ]
    );
    assert_ne!(
        cells(&moved, 0),
        cells(&refilled, 0),
        "отвергнутая гипотеза: ручное выравнивание переживает открытие экрана"
    );
}

/// [`CellMemory::rebased`] -- портовая сантехника склейки `TradeScreen`: сдвиг номеров групп вниз с
/// отбрасыванием всего, что лежит левее сдвига.
#[test]
fn rebased_shifts_group_numbers_down_and_drops_everything_below_the_offset() {
    let mut memory = CellMemory::new();
    memory.remember(0, 7, Placed { x: 1, y: 1 });
    memory.remember(1, 7, Placed { x: 2, y: 2 });
    memory.remember(3, 9, Placed { x: 3, y: 3 });

    let rebased = memory.rebased(1);
    assert_eq!(rebased.cell(0, 7), Some(Placed { x: 2, y: 2 }));
    assert_eq!(rebased.cell(2, 9), Some(Placed { x: 3, y: 3 }));
    assert_eq!(rebased.cell(1, 7), None);
    assert_ne!(
        rebased.cell(0, 7),
        Some(Placed { x: 1, y: 1 }),
        "отвергнутая гипотеза: запись группы 0 просто уцелела под своим номером"
    );
    assert_eq!(
        memory.cell(0, 7),
        Some(Placed { x: 1, y: 1 }),
        "исходная память не тронута -- метод отдаёт копию"
    );
}

// -------------------------------------------------------------------------------------------
// Corpus-shaped -- needs the shipped item tables and pictures, skips without `KDR_GAME_DIR`.
// -------------------------------------------------------------------------------------------

/// The one example the old (wrong) `hud.rs` doc quoted: `amc4`'s `item_shader` is
/// `weapons/amcmk4`, and that is what its icon path names -- not `weapons/maca`
/// (`item_model`, the column the old doc named).
#[test]
fn amc4_icon_path_uses_item_shader_not_item_model() {
    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("таблицы предметов");
    let item = Carried::Weapon {
        weapon: "amc4".to_owned(),
        ammo: None,
        rounds: None,
    };
    assert_eq!(
        slot_view::icon_path(&item, &tables),
        Some("pictures/interface/inventory/weapons/amcmk4.tga".to_owned())
    );
}

/// Every shipped item's `icon_path` resolves through [`Assets`] except exactly one --
/// `armors::base`, whose `item_shader` (`inventory.base`) names a `.tga` the overlay never
/// shipped. Pinned as an explicit exception list so a regression back to `item_model` (which
/// resolves for only 45 of the 182 shipped items) fails LOUD rather than merely losing icons.
#[test]
fn every_shipped_item_icon_resolves_through_assets_except_armors_base() {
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
    assert_eq!(items.len(), 182, "шипнутых предметов всего");

    let unresolved: Vec<String> = items
        .iter()
        .filter_map(|item| {
            let path = slot_view::icon_path(item, &tables)
                .unwrap_or_else(|| panic!("{item:?}: icon_path вернул None"));
            (assets.asset_bytes(&path).is_err()).then(|| format!("{item:?}"))
        })
        .collect();
    assert_eq!(
        unresolved,
        vec!["Armor(\"base\")".to_owned()],
        "отвергнутая гипотеза `item_model` резолвит только 45/182 -- этот список должен остаться \
         РОВНО одним исключением, иначе кто-то вернул icon_path к старой колонке"
    );
}

/// ⭐ Приёмка ЧИСЛАМИ на шипнутом теле, а не на кадре: боец `player` песочницы `h_sandbox`
/// несёт четыре заполненных колонки спавна, и все шесть предметов, в которые они разворачиваются,
/// обязаны лечь в свои сетки с точными прямоугольниками.
///
/// Ожидаемые значения посчитаны РУКАМИ по шипнутым таблицам, а не сняты с этого же кода:
///
/// | колонка | набор `item_sets.txt` | предметы | `item_width × item_height` |
/// |---|---|---|---|
/// | `hands` | `amc4_normal` = `weapon (amc4,standart_shell,5)` | `amc4` | `4×3` |
/// | `implants` | `database` = `implant (database)` | `database` | `2×2` |
/// | `backpack` | `add_04_normal` = три `ammo (…)` | `standart_shell`, `electric_shell`, `advanced_shell` | `2×2` каждый |
/// | `knee_left` | `standart_medikit` = `medikit (…)` | `standart_medikit` | `2×3` |
///
/// Геометрия — `(x + 10·cx, y + 10·cy, …)` от углов шипнутого `InventorySlots.txt`. Рюкзак
/// набивается СПРАВА (единственный слот с `left_align`), поэтому три пачки уходят в столбец 27
/// и спускаются по нему — это и есть проверка того, что опровергнутая реконструкция не вернулась.
#[test]
fn the_shipped_sandbox_player_lays_his_whole_loadout_out() {
    let Some(assets) = assets() else { return };
    let Ok(mut tables) = ItemTables::load(&assets) else {
        eprintln!("skip: item tables unavailable");
        return;
    };
    tables.localize(&kdgame::logic::locale2::Locale2::load(&assets).unwrap_or_default());
    let Ok(sets) = kdgame::logic::item_sets::ItemSets::load(&assets) else {
        eprintln!("skip: item_sets.txt unavailable");
        return;
    };
    let Ok(table) = SlotTable::load(&assets, "InventorySlots") else {
        eprintln!("skip: InventorySlots.txt unavailable");
        return;
    };

    let body = kdgame::logic::spawn_runtime::PlacedCharacter {
        person: "player".to_owned(),
        section: kdgame::logic::spawn::Section::People,
        hex: 0,
        position: [0.0; 3],
        facing_degrees: 0.0,
        team: "player".to_owned(),
        label: "some_label".to_owned(),
        zone: String::new(),
        record: 0,
        items: vec![
            ("hands", vec!["amc4_normal".to_owned()]),
            ("implants", vec!["database".to_owned()]),
            ("backpack", vec!["add_04_normal".to_owned()]),
            ("body", Vec::new()),
            ("head", Vec::new()),
            ("knee_left", vec!["standart_medikit".to_owned()]),
            ("knee_right", Vec::new()),
        ],
    };
    let loadout = kdgame::logic::loadout::equip(&sets, &tables, &body);
    assert!(
        loadout.unknown_names.is_empty(),
        "шипнутые имена обязаны резолвиться: {:?}",
        loadout.unknown_names
    );

    let layout = SlotLayout::build(
        &table,
        &kdgame::logic::slots::INVENTORY_SLOT_BINDINGS,
        &kdgame::logic::carried::carry(&loadout),
        &[],
        &tables,
    );

    let group = |name: &str| {
        layout
            .groups
            .iter()
            .find(|view| view.def.name == name)
            .unwrap_or_else(|| panic!("нет группы {name}"))
    };

    let hands = group("S_HANDS");
    assert_eq!(hands.items.len(), 1, "ствол в руках");
    assert_eq!(hands.items[0].footprint, (4, 3));
    // ⭐ sub_485260 (ветка one_item): бокс 40x30 центрируется в «руках» 160x40 —
    // (160-40)/2=60, (40-30)/2=5 от угла группы; прежний пин лево-верхнего угла был дефектом
    // (живой баг владельца: маленький пистолет сидел смещённо в слоте).
    assert_eq!(hands.items[0].rect, [490, 225, 530, 255]);
    assert_eq!(
        hands.items[0].icon,
        "pictures/interface/inventory/weapons/amcmk4.tga"
    );

    let implant = group("S_IMPLANT");
    assert_eq!(implant.items.len(), 1, "имплант `database`");
    assert_eq!(implant.items[0].rect, [405, 120, 425, 140]);
    assert_eq!(
        implant.items[0].icon,
        "pictures/interface/inventory/equipment/database.tga"
    );

    let knee = group("S_KNEE_LEFT");
    assert_eq!(knee.items.len(), 1, "аптечка на левом колене");
    assert_eq!(knee.items[0].footprint, (2, 3));
    // Колено — Normal-группа (one_item=0 в InventorySlots.txt): плоская формула
    // SetPos(10·cell) от угла, БЕЗ центрирования (sub_485260 ветка else).
    assert_eq!(knee.items[0].rect, [430, 265, 450, 295]);

    let backpack = group("S_BACKPACK");
    assert_eq!(backpack.items.len(), 3, "три пачки патронов");
    assert!(backpack.grid.fills_from_right());
    assert_eq!(
        backpack
            .items
            .iter()
            .map(|item| item.cell)
            .collect::<Vec<_>>(),
        vec![
            Placed { x: 27, y: 0 },
            Placed { x: 27, y: 2 },
            Placed { x: 27, y: 4 }
        ],
        "набивка идёт по САМОМУ ПРАВОМУ столбцу сверху вниз"
    );
    assert_eq!(backpack.items[0].rect, [690, 309, 710, 329]);
    assert_ne!(
        backpack.items[0].cell,
        Placed { x: 0, y: 6 },
        "левый нижний угол -- это ответ опровергнутой реконструкции"
    );

    // Ничего не потеряно молча: всё, что не легло, видно в overflow, и здесь его нет.
    let dropped: usize = layout.groups.iter().map(|view| view.overflow.len()).sum();
    let placed: usize = layout.groups.iter().map(|view| view.items.len()).sum();
    assert_eq!((placed, dropped), (6, 0));
}

// -------------------------------------------------------------------------------------------
// ⭐ KDR-120: `count_label` ≙ `sub_52C1F0` (`0x52C1F0`) — цифра на иконке предмета в инвентаре.
//
// [ДИЗ] `SEItemView::ctor sub_4834C0` создаёт у вида предмета ДОЧЕРНИЙ `Text`-виджет `"text"`
// (поле `+0x70`): шрифт `"oskar"`, цвет `56576`, прямоугольник — нижние 20 пикселей иконки,
// `align = 3` = `BOTTOM|RIGHT`. Текст ему пишет `DragDropManager` слотом 5 (`sub_5B2E70` ->
// `sub_4863E0` -> `Text::vt[41]`) строкой, которую построил `sub_52C1F0`: switch по классу
// предмета (`sub_4FB390` = `Info+0x14`), печать `<< count` — только классы 1/2/32/64.
// -------------------------------------------------------------------------------------------

fn kdr120_tables() -> ItemTables {
    let mut tables = ItemTables::default();
    tables.weapons.insert("w".to_owned(), weapon_1x1());
    tables.ammunition.insert("mp".to_owned(), ammo_1x1());
    tables.equipment.insert("med".to_owned(), equipment_1x1());
    tables
}

#[test]
fn count_label_marks_ammo_medikit_and_money_unconditionally() {
    // Классы 2/32/64 печатаются БЕЗУСЛОВНО — switch оригинала не спрашивает, ноль ли число.
    assert_eq!(
        slot_view::count_label(&Carried::Ammo {
            ammo: "mp".to_owned(),
            count: Some(31),
        }),
        "31"
    );
    assert_eq!(
        slot_view::count_label(&Carried::Ammo {
            ammo: "mp".to_owned(),
            count: Some(0),
        }),
        "0",
        "пустая обойма всё равно подписана нулём — как `<< [thing+0x18]` без проверки"
    );
    assert_eq!(
        slot_view::count_label(&Carried::Ammo {
            ammo: "mp".to_owned(),
            count: None,
        }),
        "0",
        "нет колонки — это ноль родного поля, а не отсутствие подписи"
    );
    assert_eq!(
        slot_view::count_label(&Carried::Medikit {
            equipment: "med".to_owned(),
            charge: Some(6),
        }),
        "6"
    );
    assert_eq!(slot_view::count_label(&Carried::Money(Some(198))), "198");
    assert_eq!(slot_view::count_label(&Carried::Money(None)), "0");
}

#[test]
fn count_label_shows_the_loaded_rounds_of_a_weapon_only_when_a_magazine_is_on() {
    // Класс 1 — ЕДИНСТВЕННЫЙ условный: печать идёт, только если `thing+0x18` != 0 (обойма
    // надета) И у обоймы самой `[обойма+0x18]` != 0 (патроны есть); цифра — этот второй счёт.
    assert_eq!(
        slot_view::count_label(&Carried::Weapon {
            weapon: "w".to_owned(),
            ammo: Some("mp".to_owned()),
            rounds: Some(12),
        }),
        "12"
    );
    assert_eq!(
        slot_view::count_label(&Carried::Weapon {
            weapon: "w".to_owned(),
            ammo: Some("mp".to_owned()),
            rounds: Some(0),
        }),
        "",
        "надетая ПУСТАЯ обойма не подписывается"
    );
    assert_eq!(
        slot_view::count_label(&Carried::Weapon {
            weapon: "w".to_owned(),
            ammo: None,
            rounds: Some(12),
        }),
        "",
        "без надетой обоймы `thing+0x18` == 0 — ветка case 1 молчит"
    );
    assert_eq!(
        slot_view::count_label(&Carried::Weapon {
            weapon: "w".to_owned(),
            ammo: None,
            rounds: None,
        }),
        ""
    );
}

#[test]
fn count_label_is_empty_for_every_class_the_original_does_not_switch_on() {
    // Граната (4), имплант (8), броня (16), ключ (128), камера (256), щит (512), сканер (1024) —
    // default-ветка `sub_52C1F0`: строка пуста, виджет остаётся без текста и ничего не рисует.
    let tables = kdr120_tables();
    tables.armors.get("a");
    let _ = &tables;
    assert_eq!(
        slot_view::count_label(&Carried::Grenade("g".to_owned())),
        ""
    );
    assert_eq!(slot_view::count_label(&Carried::Armor("a".to_owned())), "");
    assert_eq!(
        slot_view::count_label(&Carried::Implant("i".to_owned())),
        ""
    );
    assert_eq!(slot_view::count_label(&Carried::Key("k".to_owned())), "");
    assert_eq!(slot_view::count_label(&Carried::Camera("c".to_owned())), "");
    assert_eq!(slot_view::count_label(&Carried::Shield("s".to_owned())), "");
    assert_eq!(
        slot_view::count_label(&Carried::Scanner("n".to_owned())),
        ""
    );
}

#[test]
fn build_carries_the_count_label_of_every_placed_item() {
    // Раскладка считает подпись из того же `Carried`, из которого взяла footprint и иконку, —
    // цифра обновляется сама при каждой пересборке (у оригинала её пересчитывает слот 5
    // `DragDropManager`, у порта кадр зовёт `SlotLayout::build` заново).
    let table = fixture();
    let mut tables = kdr120_tables();
    tables.armors.insert("a".to_owned(), armor_1x1());
    let mut inventory: Inventory<Carried> = Inventory::new();
    inventory
        .insert(
            Group::Backpack,
            Carried::Weapon {
                weapon: "w".to_owned(),
                ammo: Some("mp".to_owned()),
                rounds: Some(7),
            },
        )
        .expect("ствол вставлен");
    inventory
        .insert(
            Group::Backpack,
            Carried::Ammo {
                ammo: "mp".to_owned(),
                count: Some(31),
            },
        )
        .expect("обойма вставлена");
    inventory
        .insert(Group::Backpack, Carried::Armor("a".to_owned()))
        .expect("броня вставлена");

    let layout = SlotLayout::build(&table, &[("S_MEM", 9, None)], &inventory, &[], &tables);
    let labels: Vec<&str> = layout.groups[0]
        .items
        .iter()
        .map(|item| item.count.as_str())
        .collect();
    assert_eq!(
        labels,
        vec!["7", "31", ""],
        "ствол с обоймой, обойма, броня"
    );
}

/// ⭐ sub_485260, ветка one_item (`+44 == 1`): бокс предмета ЦЕНТРИРУЕТСЯ в
/// прямоугольнике слота — SetPos((W − 10·w)/2, (H − 10·h)/2). Живой баг владельца:
/// маленький пистолет 5×3 в «руках» 16×4 сидел в левом верхнем углу (55 px влево).
#[test]
fn a_one_item_slot_centers_the_footprint_box_in_the_group_rect() {
    use kdgame::logic::slot_view::one_item_rect;
    // «Руки» 16×4 клетки = 160×40 px; пистолет 5×3 = 50×30.
    assert_eq!(
        one_item_rect([430, 220, 590, 260], (5, 3)),
        [485, 225, 535, 255]
    );
    // Винтовка 15×4 = 150×40 — почти впритык, сдвиг 5×0 (потому крупное оружие выглядел норм).
    assert_eq!(
        one_item_rect([430, 220, 590, 260], (15, 4)),
        [435, 220, 585, 260]
    );
    // Числовой пример: бокс 20×30 в слоте 40×40 — если бы слот был one_item.
    assert_eq!(
        one_item_rect([430, 265, 470, 305], (2, 3)),
        [440, 270, 460, 300]
    );
    // Нечётный зазор усекается к нулю, как `idiv` оригинала: (159−50)/2 = 54.
    assert_eq!(one_item_rect([0, 0, 159, 41], (5, 3)), [54, 5, 104, 35]);
}
