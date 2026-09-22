//! M8/B3-2: «клик взял -> клик положил» -- [`slot_drag`], доказано разведкой
//! `docs/audit/m8/recon-drag-begin.md`/`docs/audit/m8/recon-drop-tail.md` (обе дизассемблером).
//!
//! Точными значениями, а не свойствами -- образцы стиля `tests/logic_slot_view.rs` и
//! `tests/logic_slots.rs`: синтетическая `InventorySlots`-таблица (те же 16 колонок), ручные
//! записи `weapons`/`ammunition`/`armors`/`grenades`/`equipment` там, где предмету нужна запись
//! таблицы -- никакого `KDR_GAME_DIR` эти тесты не требуют.

use kdgame::logic::carried::Carried;
use kdgame::logic::death::{Group, Inventory};
use kdgame::logic::items::{
    AmmoInfo, ArmorInfo, DamageType, EquipmentInfo, GrenadeInfo, ItemCommon, ItemTables,
};
use kdgame::logic::slot_drag::{drop_into, take, DropOutcome, Held, LoadRefusal, TakeOutcome};
use kdgame::logic::slot_view::{SlotGroupView, SlotItem, SlotLayout};
use kdgame::logic::slots::{self, EquipCosts, Placed, Refusal, SlotTable, Source, Taker};

const SLOT_FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_BAG\t0\t0\t3\t3\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n\
S_KNEE\t100\t0\t1\t1\t0\t1\t0\t\t100\t0\t\t0\t\t\t\r\n\
S_BAG2\t300\t0\t2\t1\t0\t1\t0\t\t300\t0\t\t0\t\t\t\r\n";

fn table() -> SlotTable {
    SlotTable::parse("InventorySlots.txt", SLOT_FIXTURE).expect("fixture table")
}

fn common(w: i32, h: i32) -> ItemCommon {
    ItemCommon {
        item_width: w,
        item_height: h,
        ..ItemCommon::default()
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

fn ammo_with_cap(cap: i32) -> AmmoInfo {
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
        basic_quality: cap,
        damage_radius: 0.0,
        trace_effect: String::new(),
        hit_effect: String::new(),
    }
}

fn armor(mp_to_activate: i32, armor_type: &str) -> ArmorInfo {
    ArmorInfo {
        common: common(1, 1),
        weight: 2.0,
        min_rank: 0,
        armor_type: armor_type.to_owned(),
        strength: 0,
        slots: 0,
        body: 1.0,
        legs: 1.0,
        hands: 1.0,
        head: 1.0,
        rear_amplify: 1.0,
        mp_to_activate,
        suit: "norm".to_owned(),
    }
}

fn equipment_implant(mp_to_activate: i32) -> EquipmentInfo {
    EquipmentInfo {
        common: common(1, 1),
        weight: 0.0,
        min_rank: 0,
        equipment_type: String::new(),
        hold_type: String::new(),
        wisdom: None,
        status: String::new(),
        mp_to_activate: Some(mp_to_activate),
        basic_effect: None,
        charge: None,
        range: None,
        basic_effect_type: String::new(),
        hold_model: String::new(),
        effects_visuals: String::new(),
    }
}

fn taker_ok() -> Taker {
    Taker {
        move_points: 100,
        wisdom: 100,
        strength: 100,
        can_use_scuba: true,
    }
}

/// Взятие вынимает предмет из группы немедленно -- `iter_group` его уже не видит после `take`.
#[test]
fn take_removes_the_item_from_its_group_immediately() {
    let table = table();
    let mut inventory: Inventory<Carried> = Inventory::new();
    let mut tables = ItemTables::default();
    tables.grenades.insert("g".to_owned(), grenade_1x1());
    inventory
        .insert(Group::Backpack, Carried::Grenade("g".to_owned()))
        .expect("inserted");

    let layout = SlotLayout::build(&table, &[("S_BAG", 9, None)], &inventory, &[], &tables);
    let item = &layout.groups[0].items[0];
    let cursor = (item.rect[0] + 1, item.rect[1] + 1);
    let hit = layout.hit(cursor.0, cursor.1).expect("hits the item");

    let outcome = take(&layout, hit, &mut inventory, cursor);
    assert!(matches!(outcome, TakeOutcome::Took(_)));
    assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);
}

/// Сброс в свободную ячейку кладёт предмет в неё и списывает РОВНО `slots::mp_cost(...)` очков --
/// число сверено отдельным вызовом, а не константой из головы.
#[test]
fn dropping_into_a_free_cell_spends_exactly_mp_cost() {
    let table = table();
    let mut inventory: Inventory<Carried> = Inventory::new();
    let mut tables = ItemTables::default();
    tables
        .equipment
        .insert("amp".to_owned(), equipment_implant(9));
    let layout = SlotLayout::build(&table, &[("S_KNEE", 8, None)], &inventory, &[], &tables);
    let held = Held {
        item: Carried::Implant("amp".to_owned()),
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let outcome = drop_into(
        &layout,
        &held,
        (105, 5),
        &mut inventory,
        &tables,
        &taker_ok(),
        false,
    );
    let expected = slots::mp_cost(
        Source::Held,
        Group::Implants.code(),
        slots::kind::IMPLANT,
        0.0,
        EquipCosts {
            implant: 9,
            ..EquipCosts::default()
        },
        false,
    );
    match outcome {
        DropOutcome::Placed { slot, mp_spent, .. } => {
            assert_eq!(mp_spent, expected);
            assert_eq!(
                inventory.slot(slot),
                Some(&Carried::Implant("amp".to_owned()))
            );
        }
        other => panic!("ожидали Placed, получили {other:?}"),
    }
}

/// Порядок: списание видит уже переложенный предмет -- цена считается от группы НАЗНАЧЕНИЯ, а не
/// источника. Один и тот же бронежилет стоит `0` в карман (группы 4/5/7 не проверяют пары) и
/// `costs.wear_armor` в `S_BODY` (группа 2, тип 16).
#[test]
fn the_cost_is_priced_off_the_destination_group_after_the_insert() {
    let table = table();
    let mut tables = ItemTables::default();
    tables.armors.insert("vest".to_owned(), armor(6, "strike"));
    let held = Held {
        item: Carried::Armor("vest".to_owned()),
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };

    let mut knee_inventory: Inventory<Carried> = Inventory::new();
    let knee_layout = SlotLayout::build(
        &table,
        &[("S_KNEE", 4, None)],
        &knee_inventory,
        &[],
        &tables,
    );
    let knee_outcome = drop_into(
        &knee_layout,
        &held,
        (105, 5),
        &mut knee_inventory,
        &tables,
        &taker_ok(),
        false,
    );
    assert!(
        matches!(knee_outcome, DropOutcome::Placed { mp_spent: 0, .. }),
        "карман не проверяет пару (группа, тип): {knee_outcome:?}"
    );

    let mut body_inventory: Inventory<Carried> = Inventory::new();
    // Тот же ряд `S_KNEE`, но `id 2` -- стратегия `S_BODY` (группа `Body`, код 2).
    let body_layout = SlotLayout::build(
        &table,
        &[("S_KNEE", 2, None)],
        &body_inventory,
        &[],
        &tables,
    );
    let body_outcome = drop_into(
        &body_layout,
        &held,
        (105, 5),
        &mut body_inventory,
        &tables,
        &taker_ok(),
        false,
    );
    match body_outcome {
        DropOutcome::Placed { mp_spent, .. } => assert_eq!(mp_spent, 6),
        other => panic!("ожидали Placed, получили {other:?}"),
    }
}

/// Деньги: `take` над `Carried::Money(Some(n))` даёт `TakeOutcome::Money(n)` и НЕ занимает
/// курсор -- отвергнутая гипотеза закреплена `assert_ne!` против явного гипотетического `Took`.
#[test]
fn taking_money_gives_an_amount_and_never_a_held_item() {
    let mut inventory: Inventory<Carried> = Inventory::new();
    let slot = inventory
        .insert(Group::Backpack, Carried::Money(Some(75)))
        .expect("inserted");
    // `slots::footprint` не резолвит деньги вовсе (module doc: они не называют запись ни в одной
    // таблице), поэтому раскладка собрана вручную -- ровно то, что `SlotLayout::build` дало бы,
    // умей оно класть деньги в сетку.
    let layout = SlotLayout {
        groups: vec![SlotGroupView {
            def: table().slots[0].clone(),
            strategy: slots::strategy_for_id(9).expect("id 9"),
            grid: table().slots[0].grid(),
            items: vec![SlotItem {
                group: 0,
                inventory_slot: slot,
                cell: Placed { x: 0, y: 0 },
                footprint: (2, 2),
                rect: [0, 0, 20, 20],
                icon: "money.tga".to_owned(),
                count: String::new(),
            }],
            overflow: Vec::new(),
        }],
    };
    let hit = layout.hit(5, 5).expect("hits the money");
    let outcome = take(&layout, hit, &mut inventory, (5, 5));
    assert_eq!(outcome, TakeOutcome::Money(75));
    assert_ne!(
        outcome,
        TakeOutcome::Took(Held {
            item: Carried::Money(Some(75)),
            from_group: 0,
            from_slot: slot,
            footprint: (2, 2),
            icon: "money.tga".to_owned(),
            grab: (5, 5),
        }),
        "отвергнутая гипотеза: деньги на курсоре"
    );
    assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);
}

/// Отказ (`can_take` вернул не `None`) оставляет предмет на курсоре -- `drop_into` не отдаёт его
/// назад через инвентарь, вызывающий просто держит ту же локальную `held`; исходная группа
/// (опустевшая при взятии) остаётся пустой -- ровно то поведение, которое выглядит как баг.
#[test]
fn a_refused_drop_keeps_the_item_on_the_cursor_and_the_origin_stays_empty() {
    let table = table();
    let mut inventory: Inventory<Carried> = Inventory::new();
    let mut tables = ItemTables::default();
    tables.grenades.insert("g".to_owned(), grenade_1x1());
    inventory
        .insert(Group::Backpack, Carried::Grenade("g".to_owned()))
        .expect("inserted");

    let layout = SlotLayout::build(&table, &[("S_BAG", 9, None)], &inventory, &[], &tables);
    let item = &layout.groups[0].items[0];
    let cursor = (item.rect[0] + 1, item.rect[1] + 1);
    let hit = layout.hit(cursor.0, cursor.1).expect("hits the item");
    let held = match take(&layout, hit, &mut inventory, cursor) {
        TakeOutcome::Took(held) => held,
        other => panic!("ожидали Took, получили {other:?}"),
    };
    assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);

    // `S_KNEE` привязан здесь к `id 1` -- `S_HEAD` (принимает только шлем, kind 16), а держим
    // гранату (kind 4): `UnsuitablePack`.
    let head_layout = SlotLayout::build(&table, &[("S_KNEE", 1, None)], &inventory, &[], &tables);
    let outcome = drop_into(
        &head_layout,
        &held,
        (105, 5),
        &mut inventory,
        &tables,
        &taker_ok(),
        true,
    );
    assert_eq!(outcome, DropOutcome::Refused(Refusal::UnsuitablePack));
    assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);
}

/// Своп: клик по занятой ячейке с непустым курсором меняет предметы местами -- вытесненный
/// садится на курсор, а перетаскиваемый занимает ровно тот слот, который тот освободил.
#[test]
fn dropping_onto_an_occupied_cell_that_fits_swaps_the_two_items() {
    let table = table();
    let mut tables = ItemTables::default();
    tables.grenades.insert("a".to_owned(), grenade_1x1());
    tables.grenades.insert("b".to_owned(), grenade_1x1());
    let mut inventory: Inventory<Carried> = Inventory::new();
    let occupant_slot = inventory
        .insert(Group::KneeLeft, Carried::Grenade("b".to_owned()))
        .expect("inserted");

    let layout = SlotLayout::build(&table, &[("S_KNEE", 4, None)], &inventory, &[], &tables);
    let held = Held {
        item: Carried::Grenade("a".to_owned()),
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let outcome = drop_into(
        &layout,
        &held,
        (105, 5),
        &mut inventory,
        &tables,
        &taker_ok(),
        false,
    );
    match outcome {
        DropOutcome::Swapped { evicted, .. } => {
            assert_eq!(evicted.item, Carried::Grenade("b".to_owned()));
            assert_eq!(evicted.from_slot, occupant_slot);
        }
        other => panic!("ожидали Swapped, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(occupant_slot),
        Some(&Carried::Grenade("a".to_owned()))
    );
}

/// Частичное слияние стопок: оба предмета изменены, а возврат оригинала -- «не слиплось»
/// (`merge.consumed == false`), что видно по `DropOutcome::Merged`, а не по `Placed`.
#[test]
fn a_partial_merge_changes_both_stacks_and_reports_not_consumed() {
    let table = table();
    let mut tables = ItemTables::default();
    tables.ammunition.insert("x".to_owned(), ammo_with_cap(30));
    let mut inventory: Inventory<Carried> = Inventory::new();
    let dest_slot = inventory
        .insert(
            Group::KneeLeft,
            Carried::Ammo {
                ammo: "x".to_owned(),
                count: Some(20),
            },
        )
        .expect("inserted");

    let layout = SlotLayout::build(&table, &[("S_KNEE", 4, None)], &inventory, &[], &tables);
    let held = Held {
        item: Carried::Ammo {
            ammo: "x".to_owned(),
            count: Some(25),
        },
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let outcome = drop_into(
        &layout,
        &held,
        (105, 5),
        &mut inventory,
        &tables,
        &taker_ok(),
        false,
    );
    match outcome {
        DropOutcome::Merged {
            into_slot, merge, ..
        } => {
            assert_eq!(into_slot, dest_slot);
            assert!(
                !merge.consumed,
                "оригинал возвращает 0 при частичном слиянии"
            );
            assert!(merge.changed);
            assert_eq!((merge.source, merge.dest), (15, 30));
        }
        other => panic!("ожидали Merged, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(dest_slot),
        Some(&Carried::Ammo {
            ammo: "x".to_owned(),
            count: Some(30)
        })
    );
}

/// Желаемая ячейка считается от угла предмета на курсоре, а не от позиции курсора. ⚠️ KDR-121,
/// правка смысла (реестр №11 -- причина красноты изменена): прежняя редакция выводила из grab'
/// РАЗНЫЕ ГРУППЫ, и это было дефектное чтение -- `[ДИЗ sub_485680]` кладёт дроп в сетку ПОД
/// МЫШЬЮ (`sub_5B26F0` берёт стратегию `[grid+80]`) при любом grab; grab задаёт ЯЧЕЙКУ в этой
/// сетке (`0x485708..0x485740` + `sub_485EE0`). Здесь: одна широкая сетка, мышь в (0,0);
/// grab (2,0) даёт ячейку (0,0), grab (12,0) -- угол (-1,0) вне сетки, спираль возвращает
/// ближайшую свободную (0,0); группа и слот -- одни и те же.
#[test]
fn the_drop_target_is_the_items_corner_not_the_raw_cursor() {
    const FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_WIDE\t510\t0\t4\t4\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n";
    let table = SlotTable::parse("InventorySlots.txt", FIXTURE).expect("fixture");
    let inventory: Inventory<Carried> = Inventory::new();
    let tables = ItemTables::default();
    let layout = SlotLayout::build(&table, &[("S_WIDE", 4, None)], &inventory, &[], &tables);
    let held = Held {
        item: Carried::Key("id_card".to_owned()),
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let cursor = (512, 5); // ячейка мыши (0,0) сетки S_WIDE.

    let mut exact = inventory.clone();
    let tight = drop_into(
        &layout,
        &Held {
            grab: (2, 0), // угол = (510, 5) = ячейка (0,0).
            ..held.clone()
        },
        cursor,
        &mut exact,
        &tables,
        &taker_ok(),
        false,
    );

    let mut spilled = inventory.clone();
    let far = drop_into(
        &layout,
        &Held {
            grab: (12, 0), // угол = (500, 5) = ячейка (-1,0) -- вне сетки.
            ..held
        },
        cursor,
        &mut spilled,
        &tables,
        &taker_ok(),
        false,
    );

    match (tight, far) {
        (
            DropOutcome::Placed {
                slot: tight_slot,
                cell: tight_cell,
                ..
            },
            DropOutcome::Placed {
                slot: far_slot,
                cell: far_cell,
                ..
            },
        ) => {
            let knee_left = Group::KneeLeft.range(inventory.slot_count()).start;
            assert_eq!(tight_slot, knee_left, "группа -- та, где мышь");
            assert_eq!(far_slot, knee_left, "и при вылезшем угле -- та же группа");
            assert_eq!(tight_cell, Placed { x: 0, y: 0 }, "точный угол");
            assert_eq!(
                far_cell,
                Placed { x: 0, y: 0 },
                "спираль с вне-сеточного угла вернулась в ближайшую свободную"
            );
        }
        other => panic!("ожидали два Placed, получили {other:?}"),
    }
}

/// `Source` при сбросе -- `Ground` ровно когда предмет ВЗЯТ из группы со `SlotId == 6` (земля),
/// и `Held` иначе; курсор при сбросе никогда не пуст, так что вся проверка `sub_527F80`'s own
/// `from_not_ground` сводится к сравнению `SlotId`. Видно по цене: та же гренада (вес `5.0`)
/// стоит на карман `0` очков, если взята НЕ с земли, и добавляет вес, если взята С неё.
#[test]
fn the_source_reflects_where_the_item_was_taken_from_not_where_it_lands() {
    const FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_GROUND\t200\t0\t1\t1\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n\
S_KNEE\t100\t0\t1\t1\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n";
    let table = SlotTable::parse("InventorySlots.txt", FIXTURE).expect("fixture");
    let mut tables = ItemTables::default();
    let mut heavy = grenade_1x1();
    heavy.weight = 5.0;
    tables.grenades.insert("g".to_owned(), heavy);
    let held_item = Carried::Grenade("g".to_owned());

    // `from_group: 0` -- индекс `S_GROUND` в этой же раскладке, `strategy_for_id(6).slot_id == 6`.
    let mut from_ground_inventory: Inventory<Carried> = Inventory::new();
    let layout = SlotLayout::build(
        &table,
        &[("S_GROUND", 6, None), ("S_KNEE", 4, None)],
        &from_ground_inventory,
        &[],
        &tables,
    );
    let from_ground = Held {
        item: held_item.clone(),
        from_group: 0,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let ground_outcome = drop_into(
        &layout,
        &from_ground,
        (105, 5),
        &mut from_ground_inventory,
        &tables,
        &taker_ok(),
        false,
    );

    // `from_group: 1` -- индекс `S_KNEE` в ТОЙ ЖЕ раскладке, `SlotId == 4` -- не земля.
    let mut from_hands_inventory: Inventory<Carried> = Inventory::new();
    let from_hands = Held {
        from_group: 1,
        ..from_ground.clone()
    };
    let held_outcome = drop_into(
        &layout,
        &from_hands,
        (105, 5),
        &mut from_hands_inventory,
        &tables,
        &taker_ok(),
        false,
    );

    match (held_outcome, ground_outcome) {
        (
            DropOutcome::Placed {
                mp_spent: held_cost,
                ..
            },
            DropOutcome::Placed {
                mp_spent: ground_cost,
                ..
            },
        ) => {
            assert_eq!(held_cost, 0, "не с земли -- веса в цене нет");
            assert_eq!(
                ground_cost, 5,
                "с земли -- цена включает вес (ceil(5.0) = 5)"
            );
        }
        other => panic!("ожидали два Placed, получили {other:?}"),
    }
}

/// ⚠️ KDR-121, правка смысла (реестр №11 -- причина красноты изменена): прежняя редакция
/// закрепляла «не влез в кликнутую клетку -- отказ, даже если место в группе есть» по
/// recon-drop-tail §5.2, но тело `sub_486600` (прочитано 2026-09-07) -- СПИРАЛЬНЫЙ поиск
/// свободного прямоугольника вокруг желаемой ячейки. Теперь: клик в `(1, 0)` сетки `2×1`
/// предметом `2×1` ложит его на ближайшее свободное `(0, 0)`; а предмет, не влезающий ВОВСЕ
/// (`3×1` в сетку `2×1`), отказывает -- и это единственный отказ свободной цели.
#[test]
fn a_footprint_that_misses_the_clicked_cell_lands_at_the_nearest_free_spot_or_refuses() {
    let table = table();
    let inventory: Inventory<Carried> = Inventory::new();
    let mut tables = ItemTables::default();
    let mut wide = grenade_1x1();
    wide.common.item_width = 2;
    tables.grenades.insert("wide".to_owned(), wide);
    let mut too_wide = grenade_1x1();
    too_wide.common.item_width = 3;
    tables.grenades.insert("too_wide".to_owned(), too_wide);
    // `S_BAG2` -- сетка `2×1`. Клетка `(1, 0)` -- последний столбец: `2×1` туда не помещается
    // (`1 + 2 > 2`), спираль обязана найти `(0, 0)`; `3×1` не помещается нигде -- отказ.
    let layout = SlotLayout::build(&table, &[("S_BAG2", 4, None)], &inventory, &[], &tables);
    let held = Held {
        item: Carried::Key("wide".to_owned()),
        from_group: 99,
        from_slot: 0,
        footprint: (2, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let mut into = inventory.clone();
    let cursor = (300 + 15, 5); // клетка (1, 0) -- второй столбец `S_BAG2` (x=300).
    let outcome = drop_into(
        &layout,
        &held,
        cursor,
        &mut into,
        &tables,
        &taker_ok(),
        false,
    );
    match outcome {
        DropOutcome::Placed { cell, .. } => {
            assert_eq!(
                cell,
                Placed { x: 0, y: 0 },
                "спираль нашла единственное место"
            );
        }
        other => panic!("ожидали Placed на (0,0), получили {other:?}"),
    }
    assert!(into.iter_group(Group::KneeLeft).next().is_some());

    // Не влезающий ВОВСЕ футпринт -- отказ, предмет остаётся на курсоре.
    let none_fits = Held {
        item: Carried::Key("too_wide".to_owned()),
        footprint: (3, 1),
        ..held
    };
    let mut into2 = inventory.clone();
    let refused = drop_into(
        &layout,
        &none_fits,
        cursor,
        &mut into2,
        &tables,
        &taker_ok(),
        false,
    );
    assert_eq!(refused, DropOutcome::Refused(Refusal::PackIsFull));
    assert!(into2.iter_group(Group::KneeLeft).next().is_none());
}

/// `docs/audit/m8/recon-drop-tail.md` §5.5: `sub_5B1CF0` -- ЕДИНСТВЕННЫЙ гейт занятой цели.
/// Когда своп геометрически не влезает, оригинал отказывает целиком -- он не пробует пристроить
/// перетаскиваемый предмет в другую клетку той же группы, даже если формально там есть место.
#[test]
fn a_swap_that_does_not_fit_is_refused_instead_of_landing_elsewhere() {
    let table = table();
    let mut tables = ItemTables::default();
    tables.grenades.insert("filler".to_owned(), grenade_1x1());
    tables.grenades.insert("b".to_owned(), grenade_1x1());
    tables.grenades.insert("g".to_owned(), grenade_1x1());
    let mut inventory: Inventory<Carried> = Inventory::new();
    // `S_BAG2` -- сетка `2×1`. `filler` первым занимает `(0, 0)`, `b` вторым -- `(1, 0)`.
    inventory
        .insert(Group::KneeLeft, Carried::Grenade("filler".to_owned()))
        .expect("inserted");
    let occupant_slot = inventory
        .insert(Group::KneeLeft, Carried::Grenade("b".to_owned()))
        .expect("inserted");

    let layout = SlotLayout::build(&table, &[("S_BAG2", 4, None)], &inventory, &[], &tables);
    // `b` обязана лечь в клетку `(1, 0)` -- иначе сам тест уже неверен.
    let occupant_view = layout.groups[0]
        .items
        .iter()
        .find(|item| item.inventory_slot == occupant_slot)
        .expect("b placed");
    assert_eq!(occupant_view.cell, Placed { x: 1, y: 0 });

    let held = Held {
        // `2×1` не влезает в клетку `(1, 0)` даже освобождённую -- `1 + 2 > 2` вылезает за край.
        footprint: (2, 1),
        item: Carried::Grenade("g".to_owned()),
        from_group: 99,
        from_slot: 0,
        icon: String::new(),
        grab: (0, 0),
    };
    let cursor = (300 + 15, 5); // клетка `(1, 0)`, где лежит `b`.
    let outcome = drop_into(
        &layout,
        &held,
        cursor,
        &mut inventory,
        &tables,
        &taker_ok(),
        false,
    );
    assert_eq!(outcome, DropOutcome::Refused(Refusal::PackIsFull));
    // `b` осталась на месте -- своп не начал вытеснять её, увидев, что вставить всё равно некуда.
    assert_eq!(
        inventory.slot(occupant_slot),
        Some(&Carried::Grenade("b".to_owned()))
    );
}

/// ⛔ `ImplantSlotStrategy::Take` (`sub_5B1020`) — установленный имплант НЕ вынимается никогда,
/// и притом молча: возврат `Take` на месте вызова выбрасывается (`0x48584C`), а
/// `UsualSoundDecorator` при нуле перепрыгивает звук (`0x5B10C9`). Первые семь инструкций
/// совпадают с общим `sub_5B0FB0` байт в байт, а в ветке «не деньги» вместо вынимания стоит
/// `0x5B1048: pop edi; xor al,al; ret 4`. Разбор — `docs/audit/m8/recon-implant-take.md`.
///
/// Дефект нашёл живой тест 2026-08-13: до этой правки имплант вынимался свободно.
#[test]
fn an_installed_implant_can_never_be_taken_out() {
    let table = table();
    let mut tables = ItemTables::default();
    tables
        .equipment
        .insert("amp".to_owned(), equipment_implant(9));
    let mut inventory: Inventory<Carried> = Inventory::new();
    let slot = inventory
        .insert(Group::Implants, Carried::Implant("amp".to_owned()))
        .expect("гнездо импланта свободно");

    let layout = SlotLayout::build(&table, &[("S_KNEE", 8, None)], &inventory, &[], &tables);
    let group = &layout.groups[0];
    assert_eq!(
        group.strategy.kind,
        slots::StrategyKind::Implant,
        "фикстура обязана давать именно стратегию имплантов"
    );
    assert_eq!(group.items.len(), 1, "имплант разложен и виден");

    let hit = kdgame::logic::slot_view::SlotHit::Item { group: 0, item: 0 };
    let outcome = take(&layout, hit, &mut inventory, (105, 5));

    assert_eq!(outcome, TakeOutcome::Nothing, "оригинал отвечает нулём");
    // И, что важнее возврата: предмет ОСТАЛСЯ на месте. Общий `sub_5B0FB0` к этому моменту уже
    // снял бы его со склада (`sub_51F670`) -- отвергнутая гипотеза закрепляется явно.
    assert_eq!(
        inventory.slot(slot),
        Some(&Carried::Implant("amp".to_owned())),
        "имплант не должен был покинуть гнездо"
    );
    assert_ne!(inventory.slot(slot), None);
}

// =============================================================================================
// KDR-88: сброс ПАТРОНОВ (курсор) на СТВОЛ в слоте рук — HandsSlotStrategy слот 7
// (`sub_5B1300` -> `sub_5B1890`, docs/audit/recon-reload-and-visibility-keys.md §4).
// Общий путь (слипание/своп) исполняется только когда пара «патрон+ствол» не сложилась
// (`sub_5B1300` уходит в `sub_5B1530`).
// =============================================================================================

use kdgame::logic::items::WeaponInfo;

fn weapon_common(name: &str) -> ItemCommon {
    ItemCommon {
        sys_name: name.to_owned(),
        item_width: 1,
        item_height: 1,
        ..ItemCommon::default()
    }
}

/// `caliber 0.4`, ёмкость `capacity` (basic_quality), цена загрузки `reload` (mp2reload).
fn hands_weapon(capacity: i32, reload: i32) -> WeaponInfo {
    WeaponInfo {
        common: weapon_common("gun"),
        weight: 0.0,
        min_rank: 0,
        hold_type: "pistol".to_owned(),
        strength: 0,
        wisdom: 0,
        caliber: 0.4,
        qty_in_aim_shot: 1,
        qty_in_auto_shot: 1,
        mp_to_shot: 12,
        mp_to_reload: reload,
        basic_damage: 0,
        additional_damage: 0,
        basic_damage_type: DamageType::None,
        additional_damage_type: DamageType::None,
        range: 10,
        basic_quality: capacity,
        basic_accuracy_percent: 70,
        shot_sound: String::new(),
        autoshot_sound: String::new(),
        ammo_load_sound: String::new(),
        hold_model: String::new(),
        flash_effect_name: String::new(),
        barrel: None,
        shell: None,
        max_scatter: 15,
    }
}

fn ammo_row(name: &str, caliber: f32, cap: i32) -> AmmoInfo {
    let mut row = ammo_with_cap(cap);
    row.common.sys_name = name.to_owned();
    row.caliber = caliber;
    row
}

/// Ствол в слоте рук (стратегия id 3 = Hands) с журналом `loaded: (имя, счётчик)`.
fn hands_scene(
    tables: &ItemTables,
    loaded: Option<(&str, i32)>,
) -> (SlotTable, Inventory<Carried>, SlotLayout) {
    let table = table();
    let mut inventory: Inventory<Carried> = Inventory::new();
    let (ammo, rounds) = loaded.map_or((None, None), |(name, count)| {
        (Some(name.to_owned()), Some(count))
    });
    inventory
        .insert(
            Group::Hands,
            Carried::Weapon {
                weapon: "gun".to_owned(),
                ammo,
                rounds,
            },
        )
        .expect("gun in hands");
    let layout = SlotLayout::build(&table, &[("S_KNEE", 3, None)], &inventory, &[], tables);
    (table, inventory, layout)
}

fn ammo_held(name: &str, count: i32) -> Held {
    Held {
        item: Carried::Ammo {
            ammo: name.to_owned(),
            count: Some(count),
        },
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    }
}

/// Журнал и стопка одного патрона: стопка доливается до ёмкости, всё влезло — курсор пуст.
#[test]
fn hands_load_of_the_same_cartridge_empties_the_cursor_when_it_fits() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, Some(("p", 2)));
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");

    let outcome = drop_into(
        &layout,
        &ammo_held("p", 3),
        (105, 5),
        &mut inventory,
        &tables,
        &Taker {
            move_points: 10,
            ..taker_ok()
        },
        true,
    );
    match outcome {
        DropOutcome::WeaponLoad {
            mp_spent,
            cursor: None,
            ..
        } => assert_eq!(mp_spent, 2, "цена — mp2reload оружия"),
        other => panic!("ожидали WeaponLoad, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: Some(5),
        }),
        "2 + 3 = ёмкость"
    );
}

/// Тот же патрон, не влезло: журнал добит до ёмкости, ОСТАТОК остаётся на курсоре.
#[test]
fn hands_load_of_the_same_cartridge_keeps_the_overflow_on_the_cursor() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, Some(("p", 4)));
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");

    let outcome = drop_into(
        &layout,
        &ammo_held("p", 3),
        (105, 5),
        &mut inventory,
        &tables,
        &Taker {
            move_points: 10,
            ..taker_ok()
        },
        true,
    );
    match outcome {
        DropOutcome::WeaponLoad {
            mp_spent,
            cursor: Some(Carried::Ammo { ammo, count }),
            ..
        } => {
            assert_eq!(mp_spent, 2);
            assert_eq!(ammo, "p");
            assert_eq!(count, Some(2), "4 + 3 - 5 (ёмкость) = 2 на курсоре");
        }
        other => panic!("ожидали WeaponLoad с остатком, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: Some(5),
        }),
    );
}

/// Другой патрон того же калибра: стопка целиком становится журналом, СТАРЫЙ журнал
/// выходит на курсор.
#[test]
fn hands_load_of_a_different_cartridge_swaps_the_magazines_through_the_cursor() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    tables
        .ammunition
        .insert("q".to_owned(), ammo_row("q", 0.4, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, Some(("p", 4)));
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");

    let outcome = drop_into(
        &layout,
        &ammo_held("q", 3),
        (105, 5),
        &mut inventory,
        &tables,
        &Taker {
            move_points: 10,
            ..taker_ok()
        },
        true,
    );
    match outcome {
        DropOutcome::WeaponLoad {
            cursor:
                Some(Carried::Ammo {
                    ammo: displaced,
                    count: displaced_count,
                }),
            ..
        } => {
            assert_eq!(displaced, "p", "старый журнал — на курсор");
            assert_eq!(displaced_count, Some(4));
        }
        other => panic!("ожидали WeaponLoad со старым журналом, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("q".to_owned()),
            rounds: Some(3),
        }),
        "стопка q легла в журнал целиком",
    );
}

/// Другой патрон, стопка БОЛЬШЕ ёмкости: отказ отдельным исходом (`sub_5B1890` отвечает 0,
/// предмет остаётся на курсоре). Квирк оригинала: `sub_5B1300` дебетирует ОД ДО
/// `sub_5B1890`, поэтому на ЭТОТ отказ очки всё равно уходят — порт возвращает их в
/// `mp_spent` и при отказе. Живой баг «оружее заряжено» при пустом журнале сидел в том,
/// что отказ маскировался под успех.
#[test]
fn hands_load_refuses_an_oversized_clip_of_a_different_cartridge() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    tables
        .ammunition
        .insert("q".to_owned(), ammo_row("q", 0.4, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, Some(("p", 4)));
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");

    let outcome = drop_into(
        &layout,
        &ammo_held("q", 6),
        (105, 5),
        &mut inventory,
        &tables,
        &Taker {
            move_points: 10,
            ..taker_ok()
        },
        true,
    );
    match outcome {
        DropOutcome::WeaponLoadRefused {
            mp_spent,
            reason:
                LoadRefusal::ForeignMagazine {
                    loaded: loaded_ammo,
                },
        } => {
            assert_eq!(mp_spent, 2, "квирк: ОД списаны ДО отказа sub_5B1890");
            assert_eq!(
                loaded_ammo, "p",
                "причина называет ЧУЖОЙ патрон, лежащий в журнале"
            );
        }
        other => panic!("ожидали WeaponLoadRefused (квирк с дебетом), получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: Some(4),
        }),
        "журнал не тронут",
    );
    // «Пачка остаётся на курсоре» — контракт вызывающего: drop_into её не трогал,
    // и инвентарь не знает про курсор вовсе.
}

/// Журнал с непрочитанным счётчиком: отказ `UntrackedMagazine`, тоже с квирком дебета.
#[test]
fn hands_load_refuses_a_magazine_without_a_tracked_count() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, None);
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");
    // Журнал есть (имя задано), счётчика нет: Carried::Weapon { ammo: Some, rounds: None }.
    if let Some(Carried::Weapon { ammo, rounds, .. }) = inventory.slot_mut(weapon_slot) {
        *ammo = Some("p".to_owned());
        *rounds = None;
    } else {
        panic!("gun slot holds the weapon");
    }

    let outcome = drop_into(
        &layout,
        &ammo_held("p", 3),
        (105, 5),
        &mut inventory,
        &tables,
        &Taker {
            move_points: 10,
            ..taker_ok()
        },
        true,
    );
    match outcome {
        DropOutcome::WeaponLoadRefused {
            mp_spent,
            reason: LoadRefusal::UntrackedMagazine,
        } => assert_eq!(mp_spent, 2, "тот же квирк дебета"),
        other => panic!("ожидали WeaponLoadRefused::UntrackedMagazine, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: None,
        }),
        "журнал не тронут",
    );
}

/// Пустой ствол, стопка больше ёмкости: в оружие ровно ёмкость, остаток — на курсоре
/// (фабрика `sub_537C20()[+32]` оригинала отрезает хвост).
#[test]
fn hands_load_into_an_empty_magazine_splits_an_oversized_stack() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, None);
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");

    let outcome = drop_into(
        &layout,
        &ammo_held("p", 8),
        (105, 5),
        &mut inventory,
        &tables,
        &Taker {
            move_points: 10,
            ..taker_ok()
        },
        true,
    );
    match outcome {
        DropOutcome::WeaponLoad {
            cursor: Some(Carried::Ammo { count, .. }),
            ..
        } => assert_eq!(count, Some(3), "8 - 5 на курсоре"),
        other => panic!("ожидали WeaponLoad с остатком, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: Some(5),
        }),
    );
}

/// В бою не хватает ОД на `mp2reload`: отказ `aui_no_movepnts` (код 6, `sub_52BD10`
/// case 6) ДО всякого действия; вне боя проверка пропускается.
#[test]
fn hands_load_in_combat_refuses_without_move_points_and_skips_the_check_out_of_combat() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, Some(("p", 2)));
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");

    let poor = Taker {
        move_points: 1,
        ..taker_ok()
    };
    let refused = drop_into(
        &layout,
        &ammo_held("p", 3),
        (105, 5),
        &mut inventory,
        &tables,
        &poor,
        true,
    );
    assert!(
        matches!(refused, DropOutcome::Refused(Refusal::NoMovePoints)),
        "в бою без ОД — отказ: {refused:?}"
    );
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: Some(2),
        }),
        "отказ ничего не загрузил",
    );

    // Вне боя тот же баланс проходит, загрузка идёт.
    let loaded = drop_into(
        &layout,
        &ammo_held("p", 3),
        (105, 5),
        &mut inventory,
        &tables,
        &poor,
        false,
    );
    assert!(
        matches!(loaded, DropOutcome::WeaponLoad { .. }),
        "{loaded:?}"
    );
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: Some(5),
        }),
    );
}

/// Несовместимый калибр: ветка загрузки не срабатывает вовсе — общий путь
/// (`sub_5B1530`: своп/отказ), оружие не получает «чужой» патрон.
#[test]
fn hands_load_ignores_an_incompatible_caliber_and_falls_to_the_common_path() {
    let mut tables = ItemTables::default();
    tables.weapons.insert("gun".to_owned(), hands_weapon(5, 2));
    tables
        .ammunition
        .insert("p".to_owned(), ammo_row("p", 0.4, 30));
    tables
        .ammunition
        .insert("r".to_owned(), ammo_row("r", 9.9, 30));
    let (_table, mut inventory, layout) = hands_scene(&tables, Some(("p", 2)));
    let weapon_slot = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("gun slot");

    let outcome = drop_into(
        &layout,
        &ammo_held("r", 1),
        (105, 5),
        &mut inventory,
        &tables,
        &Taker {
            move_points: 10,
            ..taker_ok()
        },
        true,
    );
    assert!(
        !matches!(outcome, DropOutcome::WeaponLoad { .. }),
        "чужой калибр не загружается: {outcome:?}"
    );
    assert_eq!(
        inventory.slot(weapon_slot),
        Some(&Carried::Weapon {
            weapon: "gun".to_owned(),
            ammo: Some("p".to_owned()),
            rounds: Some(2),
        }),
    );
}

// -------------------------------------------------------------------------------------------
// ⭐ KDR-120 (приёмочные, по требованию владельца 08.09): «всё, что заряжается в другие
// предметы или лечит, — цифра ёмкости и слияние до предела; простые гранаты — по одной, без
// цифр». Слияние — `sub_5B2F50` из Drop `sub_5B1530`: пачка на пачку ТОГО ЖЕ патрона, предел —
// `basic_quality` записи (`AmmoInfo::stack_cap`). У ракетных зарядов предел МАЛЕНЬКИЙ
// (`standart_small_missile` = 3) — краевой случай для частичного слияния.
// -------------------------------------------------------------------------------------------

/// Две ракеты на пачку с двумя, ёмкость 3: влезает только одна — приёмник 3, курсор 1.
#[test]
fn kdr120_a_small_missile_pack_merges_up_to_its_tiny_cap_and_keeps_the_rest() {
    let table = table();
    let mut tables = ItemTables::default();
    tables.ammunition.insert("msl".to_owned(), ammo_with_cap(3));
    let mut inventory: Inventory<Carried> = Inventory::new();
    let dest_slot = inventory
        .insert(
            Group::KneeLeft,
            Carried::Ammo {
                ammo: "msl".to_owned(),
                count: Some(2),
            },
        )
        .expect("inserted");

    let layout = SlotLayout::build(&table, &[("S_KNEE", 4, None)], &inventory, &[], &tables);
    let held = Held {
        item: Carried::Ammo {
            ammo: "msl".to_owned(),
            count: Some(2),
        },
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let outcome = drop_into(
        &layout,
        &held,
        (105, 5),
        &mut inventory,
        &tables,
        &taker_ok(),
        false,
    );
    match outcome {
        DropOutcome::Merged { merge, .. } => {
            assert!(merge.changed && !merge.consumed, "{merge:?}");
            assert_eq!((merge.source, merge.dest), (1, 3));
        }
        other => panic!("ожидали Merged, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(dest_slot),
        Some(&Carried::Ammo {
            ammo: "msl".to_owned(),
            count: Some(3)
        })
    );
}

/// Разные патроны не смешиваются: пачка «r» на пачку «x» — не Merged, обычный путь
/// (своп). Слияние — только одноимённые (`sub_403FE0` над именами `sub_537F80`).
#[test]
fn kdr120_different_cartridges_never_merge() {
    let table = table();
    let mut tables = ItemTables::default();
    tables.ammunition.insert("x".to_owned(), ammo_with_cap(30));
    tables.ammunition.insert("r".to_owned(), ammo_with_cap(30));
    let mut inventory: Inventory<Carried> = Inventory::new();
    let dest_slot = inventory
        .insert(
            Group::KneeLeft,
            Carried::Ammo {
                ammo: "x".to_owned(),
                count: Some(10),
            },
        )
        .expect("inserted");

    let layout = SlotLayout::build(&table, &[("S_KNEE", 4, None)], &inventory, &[], &tables);
    let held = Held {
        item: Carried::Ammo {
            ammo: "r".to_owned(),
            count: Some(5),
        },
        from_group: 99,
        from_slot: 0,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let outcome = drop_into(
        &layout,
        &held,
        (105, 5),
        &mut inventory,
        &tables,
        &taker_ok(),
        false,
    );
    assert!(
        !matches!(outcome, DropOutcome::Merged { .. }),
        "разные патроны не сливаются: {outcome:?}"
    );
    // Не-слияние — это обычный путь `sub_5B1530`: СВОП (`sub_5B1CF0`), вытесненная пачка
    // «x» уходит на курсор, сброшенная «r» занимает её слот.
    match outcome {
        DropOutcome::Swapped { evicted, .. } => {
            assert_eq!(
                evicted.item,
                Carried::Ammo {
                    ammo: "x".to_owned(),
                    count: Some(10)
                },
                "вытеснена та самая пачка «x»"
            );
        }
        other => panic!("ожидали Swapped, получили {other:?}"),
    }
    assert_eq!(
        inventory.slot(dest_slot),
        Some(&Carried::Ammo {
            ammo: "r".to_owned(),
            count: Some(5)
        }),
        "в слоте — сброшенная «r», счётчики не смешаны"
    );
}
