use super::*;

const INVENTORY_SLOTS: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_GROUND\t410\t430\t27\t13\t0\t1\t1\tpictures/interface/InventoryScreen/ground_s.tga\t411\t430\tto_right\t0\t\t\t\r\n\
S_BACKPACK\t420\t309\t29\t10\t0\t0\t0\tpictures/interface/InventoryScreen/backpack_s.tga\t420\t308\t\t1\t0,0,21,6\t\t\r\n\
S_HANDS\t430\t220\t16\t4\t1\t1\t0\tpictures/interface/InventoryScreen/hands_s.tga\t431\t220\t\t0\t\t\t\r\n";

fn slots() -> SlotTable {
    SlotTable::parse("InventorySlots.txt", INVENTORY_SLOTS).expect("таблица слотов")
}

/// Деньги занимают авторский бокс 4×2 ячейки (moneycase.tga ровно 40×20, ячейка = 10 px): иначе
/// окно-хранилище банкомата рисуется пустым.
#[test]
fn money_has_the_authored_shelf_footprint() {
    let tables = ItemTables::default();
    assert_eq!(
        footprint(&Carried::Money(Some(1000)), &tables),
        Some((4, 2)),
        "money(1000) обязана стоять на полке окна, а не уходить в overflow"
    );
}

/// Ключ получает бокс СВОЕЙ строки `equipment.txt`: {ДАН} он разный (picklock 2×6, passkey 2×2 —
/// как в шипнутой таблице), одной константой на класс не задать. Имени без строки бокс не
/// выдумывается — как у любого предмета, которого таблица не знает.
#[test]
fn key_footprint_is_its_own_equipment_row() {
    use crate::logic::items::EquipmentInfo;

    let mut tables = ItemTables::default();
    let mut picklock = EquipmentInfo::default();
    picklock.common.sys_name = "picklock".to_owned();
    picklock.common.item_width = 2;
    picklock.common.item_height = 6;
    tables.equipment.insert("picklock".to_owned(), picklock);
    let mut passkey = EquipmentInfo::default();
    passkey.common.sys_name = "passkey".to_owned();
    passkey.common.item_width = 2;
    passkey.common.item_height = 2;
    tables.equipment.insert("passkey".to_owned(), passkey);

    assert_eq!(
        footprint(&Carried::Key("picklock".to_owned()), &tables),
        Some((2, 6)),
        "футпринт ключа -- item_width×item_height его строки equipment.txt"
    );
    assert_eq!(
        footprint(&Carried::Key("passkey".to_owned()), &tables),
        Some((2, 2)),
        "другой ключ -- другой бокс: одной константой класс не покрыть"
    );
    assert_eq!(
        footprint(&Carried::Key("нет такого".to_owned()), &tables),
        None,
        "имени без строки таблицы бокс не выдумывается"
    );
}

#[test]
fn the_sixteen_columns_read_as_the_shipped_slots() {
    let table = slots();
    assert_eq!(table.len(), 3);
    let ground = table.get("S_GROUND").expect("S_GROUND");
    assert_eq!((ground.x, ground.y), (410, 430));
    assert_eq!((ground.width, ground.height), (27, 13));
    assert_eq!(ground.capacity, Capacity::Unlimited);
    assert_eq!(ground.expansion, Some(Expansion::ToRight));
    assert_eq!(ground.region(), [410, 430, 680, 560]);
}

/// `left_align` попадает в поле ИНВЕРТИРОВАННЫМ, а `always_busy` -- это СЧЁТЧИК.
#[test]
fn left_align_is_inverted_and_always_busy_is_a_count() {
    let table = slots();
    let ground = table.get("S_GROUND").expect("S_GROUND");
    let backpack = table.get("S_BACKPACK").expect("S_BACKPACK");
    assert!(!ground.left_align, "в файле 1 -> поле false");
    assert!(backpack.left_align, "в файле 0 -> поле true");
    assert!(ground.always_busy.is_empty());
    assert_eq!(
        backpack.always_busy,
        vec![CellRect {
            x0: 0,
            y0: 0,
            x1: 21,
            y1: 6
        }]
    );
}

/// У рюкзака навсегда занят прямоугольник `0,0,21,6`: свободна Г-образная зона в 164 ячейки
/// из 290.
#[test]
fn the_backpack_keeps_its_l_shaped_free_area() {
    let backpack = slots().get("S_BACKPACK").expect("S_BACKPACK").grid();
    let free = (0..backpack.width())
        .flat_map(|x| (0..backpack.height()).map(move |y| (x, y)))
        .filter(|&(x, y)| backpack.cell(x, y) == Some(CELL_FREE))
        .count();
    assert_eq!(free, 29 * 10 - 21 * 6);
    assert_eq!(free, 164);
    assert!(!backpack.cell_is_open(0, 0), "угол занят навсегда");
    assert!(backpack.cell_is_open(22, 0));
}

#[test]
fn a_pixel_maps_to_a_cell_by_truncation_towards_zero() {
    assert_eq!(Grid::pixel_to_cell(415, 435, 410, 430, (0, 0)), (0, 0));
    assert_eq!(Grid::pixel_to_cell(425, 449, 410, 430, (0, 0)), (1, 1));
    // Слева от сетки -- ноль, а не -1: деление в C усекает К НУЛЮ.
    assert_eq!(Grid::pixel_to_cell(405, 425, 410, 430, (0, 0)), (0, 0));
    assert_eq!(Grid::pixel_to_cell(399, 419, 410, 430, (0, 0)), (-1, -1));
    // Абсолютное смещение виджета вычитается вместе с началом региона.
    assert_eq!(Grid::pixel_to_cell(430, 450, 410, 430, (10, 10)), (1, 1));
}

#[test]
fn money_goes_nowhere_and_a_helmet_only_to_the_head() {
    for group in 0..=8 {
        assert!(!group_accepts_kind(kind::MONEY, group, false));
    }
    assert!(group_accepts_kind(kind::ARMOR, 1, true));
    assert!(!group_accepts_kind(kind::ARMOR, 1, false));
    assert!(group_accepts_kind(kind::ARMOR, 2, false));
    assert!(!group_accepts_kind(kind::ARMOR, 2, true));
    assert!(group_accepts_kind(kind::IMPLANT, 6, false));
    assert!(!group_accepts_kind(kind::FIREARM, 6, false));
    for &hand in &kind::HANDS_SET {
        assert!(group_accepts_kind(hand, 3, false), "kind {hand} в руки");
    }
    assert!(!group_accepts_kind(kind::AMMO, 3, false));
    // Карманы берут что угодно, кроме денег.
    for group in [4, 5, 7] {
        assert!(group_accepts_kind(kind::AMMO, group, false));
        assert!(group_accepts_kind(kind::ARMOR, group, true));
    }
    // Псевдогруппа 8 и резерв 0 не берут ничего.
    assert!(!group_accepts_kind(kind::AMMO, 0, false));
    assert!(!group_accepts_kind(kind::AMMO, 8, false));
}

/// `sub_52E620` -- тот же предикат, урезанный до групп 1, 2, 3, 6.
#[test]
fn only_the_four_worn_groups_check_requirements() {
    for kind_bits in [kind::FIREARM, kind::AMMO, kind::ARMOR, kind::IMPLANT] {
        for group in 0..=8 {
            let worn = group_is_worn(kind_bits, group, true);
            let accepts = group_accepts_kind(kind_bits, group, true);
            if matches!(group, 1 | 2 | 3 | 6) {
                assert_eq!(worn, accepts, "kind {kind_bits}, группа {group}");
            } else {
                assert!(!worn, "kind {kind_bits}, группа {group}");
            }
        }
    }
}

#[test]
fn the_pickup_price_is_at_least_one_move_point() {
    let free = EquipCosts::default();
    // Ничего не весящий предмет с земли стоит 1: ноль поднимается до единицы.
    assert_eq!(
        mp_cost(Source::Ground, 7, kind::AMMO, 0.0, free, false, 1.0),
        1
    );
    // Вес округляется ВВЕРХ.
    assert_eq!(
        mp_cost(Source::Ground, 7, kind::AMMO, 0.1, free, false, 1.0),
        1
    );
    assert_eq!(
        mp_cost(Source::Ground, 7, kind::AMMO, 5.0, free, false, 1.0),
        5
    );
    assert_eq!(
        mp_cost(Source::Ground, 7, kind::AMMO, 5.1, free, false, 1.0),
        6
    );
    // Множитель — `pick_up_mps_per_kg` из `unit_inv.txt`: 5.1 кг по 2 очка = ceil(10.2).
    assert_eq!(
        mp_cost(Source::Ground, 7, kind::AMMO, 5.1, free, false, 2.0),
        11
    );
    assert_eq!(
        mp_cost(Source::Ground, 7, kind::AMMO, 28.0, free, false, 1.0),
        28
    );
    // Не с земли вес не считается вовсе.
    assert_eq!(
        mp_cost(Source::Held, 7, kind::AMMO, 28.0, free, false, 1.0),
        0
    );
    // `extra` -- ровно +2, и он применяется ПОСЛЕ веса.
    assert_eq!(
        mp_cost(Source::Ground, 7, kind::AMMO, 5.0, free, true, 1.0),
        7
    );
}

#[test]
fn wearing_something_costs_its_own_price_and_the_weight_on_top() {
    let costs = EquipCosts {
        wear_armor: 40,
        take_in_hands: 3,
        implant: 12,
    };
    assert_eq!(
        mp_cost(Source::Held, 2, kind::ARMOR, 14.0, costs, false, 1.0),
        40
    );
    assert_eq!(
        mp_cost(Source::Ground, 2, kind::ARMOR, 14.0, costs, false, 1.0),
        54
    );
    assert_eq!(
        mp_cost(Source::Held, 6, kind::IMPLANT, 0.0, costs, false, 1.0),
        12
    );
    assert_eq!(mp_cost(Source::Held, 3, 1024, 0.0, costs, false, 1.0), 3);
    // Пара (группа, тип) должна совпасть ЦЕЛИКОМ.
    assert_eq!(
        mp_cost(Source::Held, 3, kind::FIREARM, 0.0, costs, false, 1.0),
        0
    );
    assert_eq!(
        mp_cost(Source::Held, 7, kind::ARMOR, 0.0, costs, false, 1.0),
        0
    );
}

fn taker() -> Taker {
    Taker {
        move_points: 100,
        wisdom: 50,
        strength: 50,
        can_use_scuba: true,
        pick_up_mps_per_kg: crate::logic::unit_inv::UnitInvExtra::IMAGE.pick_up_mps_per_kg,
    }
}

#[test]
fn the_refusal_codes_come_in_the_originals_order() {
    let mut item = ItemFacts {
        kind: kind::ARMOR,
        ..ItemFacts::default()
    };
    // 3: тип не подходит слоту -- проверяется ПЕРВЫМ.
    assert_eq!(
        can_take(Source::Ground, &taker(), &item, 6, false, true),
        Refusal::UnsuitablePack
    );
    // 6: очков хода не хватает -- и только В БОЮ.
    item.weight = 200.0;
    let poor = Taker {
        move_points: 1,
        ..taker()
    };
    assert_eq!(
        can_take(Source::Ground, &poor, &item, 7, false, true),
        Refusal::NoMovePoints
    );
    assert_eq!(
        can_take(Source::Ground, &poor, &item, 7, false, false),
        Refusal::None,
        "вне боя очки хода не проверяются вовсе"
    );
    // ...а `Source::SkipMovePoints` не проверяет их даже в бою.
    assert_eq!(
        can_take(Source::SkipMovePoints, &poor, &item, 7, false, true),
        Refusal::None
    );
    // 5: силы не хватает (кармана это не касается -- он не «надеваемый»).
    item.weight = 0.0;
    item.strength.armor = 120;
    assert_eq!(
        can_take(Source::Ground, &taker(), &item, 2, false, true),
        Refusal::NoStrength
    );
    assert_eq!(
        can_take(Source::Ground, &taker(), &item, 7, false, true),
        Refusal::None
    );
    // 1: скафандр -- последним, и только для группы 2.
    item.strength.armor = 0;
    item.scuba = true;
    let landlubber = Taker {
        can_use_scuba: false,
        ..taker()
    };
    assert_eq!(
        can_take(Source::Ground, &landlubber, &item, 2, false, true),
        Refusal::Scuba
    );
    assert_eq!(
        can_take(Source::Ground, &landlubber, &item, 7, false, true),
        Refusal::None
    );
}

/// 4 идёт РАНЬШЕ 5: интеллект проверяется до силы.
#[test]
fn wisdom_is_checked_before_strength() {
    let item = ItemFacts {
        kind: kind::FIREARM,
        wisdom: WisdomGetters {
            common: 90,
            ..WisdomGetters::default()
        },
        strength: StrengthGetters {
            firearm: 90,
            ..StrengthGetters::default()
        },
        ..ItemFacts::default()
    };
    assert_eq!(
        can_take(Source::Held, &taker(), &item, 3, false, true),
        Refusal::NoWisdom
    );
}

#[test]
fn every_refusal_names_a_string_key() {
    for code in 1..=8 {
        let refusal = Refusal::from_code(code).expect("код отказа");
        assert!(refusal_message(refusal).is_some(), "код {code}");
    }
    assert_eq!(refusal_message(Refusal::None), None);
    assert_eq!(
        refusal_message(Refusal::PackIsFull),
        Some("aiu_pack_is_full"),
        "опечатка авторов повторена буквально"
    );
}

/// Броня получает `SlotId = 8`, как имплант, и это НЕ опечатка порта.
#[test]
fn the_body_strategy_keeps_the_originals_slot_id_of_eight() {
    let body = strategy_for_id(2).expect("id 2");
    assert_eq!(body.slot_id, 8);
    assert_eq!(body.group, Some(Group::Body));
    assert_eq!(body.group.map(Group::code), Some(2));
    assert_eq!(strategy_for_id(8).expect("id 8").slot_id, 8);
    assert_eq!(strategy_for_id(6).expect("id 6").slot_id, 6);
}

/// Поле `+16` каждой стратегии -- буквально код группы хранилища.
#[test]
fn every_strategy_names_a_storage_group_except_ground_and_market() {
    for id in 1..=9 {
        let def = strategy_for_id(id).expect("стратегия");
        match def.kind {
            StrategyKind::Ground | StrategyKind::Market => assert!(def.group.is_none()),
            _ => assert!(def.group.is_some(), "id {id}"),
        }
    }
    assert_eq!(strategy_for_id(10), None);
    assert_eq!(strategy_for_id(0), None);
}

#[test]
fn the_ground_and_the_counter_accept_anything() {
    for refusal in 1..=8 {
        let refusal = Refusal::from_code(refusal).expect("код");
        assert!(strategy_accepts(StrategyKind::Ground, refusal));
        assert!(strategy_accepts(StrategyKind::Market, refusal));
        // Броня глотает ровно 7 и 8.
        let swallowed = matches!(refusal, Refusal::CannonSpacesuit | Refusal::SpacesuitCannon);
        assert_eq!(strategy_accepts(StrategyKind::Body, refusal), swallowed);
        assert!(!strategy_accepts(StrategyKind::Human, refusal));
    }
}

#[test]
fn both_screens_bind_every_row_to_a_real_strategy() {
    for (name, id, _) in INVENTORY_SLOT_BINDINGS {
        assert!(strategy_for_id(id).is_some(), "{name}");
    }
    for (name, id, _) in TRADE_SLOT_BINDINGS {
        assert!(strategy_for_id(id).is_some(), "{name}");
    }
    // Декоратор ищется по имени слота, а не по номеру строки таблицы.
    let decorator = |bindings: &[(&str, u8, Option<Decorator>)], slot: &str| {
        bindings
            .iter()
            .find(|(name, _, _)| *name == slot)
            .unwrap_or_else(|| panic!("{slot} не привязан"))
            .2
    };
    // Руки на ОБОИХ экранах обёрнуты `UnloadingDecorator`.
    assert_eq!(
        decorator(&INVENTORY_SLOT_BINDINGS, "S_HANDS"),
        Some(Decorator::Unloading)
    );
    assert_eq!(
        decorator(&TRADE_SLOT_BINDINGS, "S_HANDS"),
        Some(Decorator::Unloading)
    );
    assert_eq!(
        decorator(&TRADE_SLOT_BINDINGS, "S_TRADE"),
        Some(Decorator::MarketSlot)
    );
}

#[test]
fn a_partial_merge_returns_zero_and_still_moves_the_rounds() {
    // Полное слияние: источник исчезает.
    let full = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 10, 5);
    assert!(full.consumed);
    assert_eq!((full.source, full.dest), (10, 15));
    // Частичное: возврат 0, но счётчики уже другие.
    let partial = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 25, 20);
    assert!(!partial.consumed, "оригинал возвращает 0");
    assert!(partial.changed, "и всё-таки предметы изменены");
    assert_eq!((partial.source, partial.dest), (15, 30));
    // Приёмник полон -- не трогаем ничего.
    let full_dest = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 5, 30);
    assert!(!full_dest.consumed && !full_dest.changed);
    // Ровно впритык -- это ещё полное слияние (`free >= count`).
    let exact = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 10, 20);
    assert!(exact.consumed);
    assert_eq!(exact.dest, 30);
}

#[test]
fn only_ammunition_of_the_same_name_merges() {
    assert!(!merge_stacks(kind::AMMO, kind::AMMO, false, 30, 5, 5).changed);
    assert!(!merge_stacks(kind::FIREARM, kind::AMMO, true, 30, 5, 5).changed);
    assert!(!merge_stacks(kind::AMMO, kind::FIREARM, true, 30, 5, 5).changed);
}

/// Предикат совместимости СИММЕТРИЧЕН: `sub_528780` -- та же проверка наоборот.
#[test]
fn a_cartridge_fits_a_barrel_in_either_order() {
    assert!(ammo_fits_weapon(kind::AMMO, 1.1, kind::FIREARM, 1.1));
    assert!(ammo_fits_weapon(kind::FIREARM, 1.1, kind::AMMO, 1.1));
    assert!(!ammo_fits_weapon(kind::AMMO, 1.1, kind::FIREARM, 2.0));
    assert!(!ammo_fits_weapon(kind::AMMO, 1.1, kind::AMMO, 1.1));
    assert!(
        !ammo_fits_weapon(kind::AMMO, f32::NAN, kind::FIREARM, f32::NAN),
        "сравнение float'ов как есть: NaN не равен ничему"
    );
}

#[test]
fn an_unlimited_slot_grows_instead_of_refusing() {
    let mut grid = Grid::new(0, 0, 2, 1);
    grid.set_capacity(Capacity::Unlimited);
    grid.set_expansion(Expansion::ToRight);
    assert_eq!(grid.place(2, 1), Some(Placed { x: 0, y: 0 }));
    assert_eq!(grid.place(2, 1), Some(Placed { x: 2, y: 0 }));
    assert_eq!(grid.width(), 4, "сетка выросла на два столбца");
    let mut down = Grid::new(2, 1, 2, 1);
    down.set_capacity(Capacity::Unlimited);
    down.set_expansion(Expansion::ToDown);
    assert_eq!(down.place(2, 1), Some(Placed { x: 0, y: 0 }));
    assert_eq!(down.place(2, 1), Some(Placed { x: 0, y: 1 }));
    assert_eq!(down.height(), 2);
}

#[test]
fn a_one_item_slot_holds_exactly_one_thing() {
    let mut hands = slots().get("S_HANDS").expect("S_HANDS").grid();
    assert_eq!(hands.capacity_mode(), Capacity::OneItem);
    assert_eq!(hands.place(6, 2), Some(Placed { x: 0, y: 0 }));
    // Позиция всегда (0,0), но сетка НЕ помечена: второй предмет всё равно влезет, пока слот пуст.
    // Пометить — дело укладчика; важно, что позиция не считается.
    assert_eq!(hands.place(1, 1), Some(Placed { x: 0, y: 0 }));
    hands.fill_rect(
        CellRect {
            x0: 0,
            y0: 0,
            x1: 1,
            y1: 1,
        },
        CELL_TAKEN,
    );
    assert_eq!(hands.place(1, 1), None, "слот занят");
}

#[test]
fn a_normal_slot_refuses_what_does_not_fit() {
    let mut backpack = slots().get("S_BACKPACK").expect("S_BACKPACK").grid();
    assert_eq!(backpack.capacity_mode(), Capacity::Normal);
    // Рюкзак — ЕДИНСТВЕННЫЙ шипнутый слот с `left_align` (после инверсии `true`), то есть
    // `sub_485E00`: столбцы СПРАВА НАЛЕВО. Сетка 29×10, `21×6` в левом верхнем углу занято
    // навсегда, поэтому первый столбец скана (`x = 29 - 2 = 27`) свободен с самого верха.
    assert!(backpack.fills_from_right());
    assert_eq!(backpack.place(2, 2), Some(Placed { x: 27, y: 0 }));
    assert!(!backpack.fits(27, 0, 1, 1), "ячейка занята предметом");
    // Ничто шире всей сетки не влезает.
    assert_eq!(backpack.place(30, 1), None);
    // 8×6 не помещается под самый верх -- там уже лежит первый предмет, -- и съезжает вниз,
    // оставаясь в самом правом годном столбце.
    assert_eq!(backpack.place(8, 6), Some(Placed { x: 21, y: 2 }));
    assert_eq!(backpack.place(9, 6), None);
}

/// ⛔ Реконструкция, прожившая до дизассемблера, ОПРОВЕРГНУТА: направление скана берётся из
/// `left_align` (`engine[12]`), а не из `expansion_mode` (`engine[10]`), и обе ветки идут по
/// столбцам. Тест держит обе стороны развилки, чтобы возврат к прежнему чтению уронил проверку.
#[test]
fn the_scan_direction_comes_from_left_align_and_not_from_expansion_mode() {
    let table = slots();
    let backpack_def = table.get("S_BACKPACK").expect("S_BACKPACK");
    let ground_def = table.get("S_GROUND").expect("S_GROUND");
    // Шипнутые данные: направление и рост разведены по РАЗНЫМ колонкам.
    assert!(backpack_def.left_align, "S_BACKPACK -- набивка справа");
    assert!(!ground_def.left_align, "S_GROUND -- набивка слева");
    assert_eq!(backpack_def.expansion, None);
    assert_eq!(ground_def.expansion, Some(Expansion::ToRight));

    // Одна и та же пустая сетка 29×10 без запретной зоны, отличается только направлением.
    let mut from_right = Grid::new(0, 0, 29, 10);
    from_right.set_fill_from_right(true);
    let mut from_left = Grid::new(0, 0, 29, 10);
    from_left.set_fill_from_right(false);
    assert_eq!(from_right.place(2, 2), Some(Placed { x: 27, y: 0 }));
    assert_eq!(from_left.place(2, 2), Some(Placed { x: 0, y: 0 }));
    assert_ne!(
        from_right.place(2, 2),
        from_left.place(2, 2),
        "если направление перестало зависеть от left_align -- реконструкция вернулась"
    );

    // А `expansion_mode` на порядок скана не влияет вовсе: две сетки с ОДИНАКОВЫМ
    // `left_align` и РАЗНЫМ ростом кладут предмет в одну и ту же ячейку.
    let mut to_right = Grid::new(0, 0, 29, 10);
    to_right.set_expansion(Expansion::ToRight);
    let mut to_down = Grid::new(0, 0, 29, 10);
    to_down.set_expansion(Expansion::ToDown);
    assert_eq!(to_right.place(3, 2), to_down.place(3, 2));
    // И обход именно ПО СТОЛБЦАМ: второй предмет уходит ВНИЗ того же столбца (`0,2`), а не
    // вправо в соседний (`3,0`), как было бы при построчном скане.
    assert_eq!(to_right.place(3, 2), Some(Placed { x: 0, y: 2 }));
    assert_ne!(
        to_down.place(3, 2),
        Some(Placed { x: 3, y: 0 }),
        "построчный обход -- это и есть опровергнутая реконструкция"
    );
}

/// Растущая сетка растёт ОДИН раз и сразу на весь размер предмета, после чего делает ровно
/// одну повторную попытку (`sub_484100`, ветка `engine[11] == 2`).
#[test]
fn an_unlimited_slot_grows_once_by_the_whole_item() {
    let mut ground = Grid::new(0, 0, 2, 2);
    ground.set_capacity(Capacity::Unlimited);
    ground.set_expansion(Expansion::ToRight);
    // 2×2 занимает сетку целиком, роста не потребовалось.
    assert_eq!(ground.place(2, 2), Some(Placed { x: 0, y: 0 }));
    assert_eq!(ground.width(), 2);
    // Следующий предмет 3×2 не влезает -- сетка вырастает СРАЗУ на три столбца.
    assert_eq!(ground.place(3, 2), Some(Placed { x: 2, y: 0 }));
    assert_eq!(ground.width(), 5);
    assert_eq!(ground.height(), 2);

    let mut counter = Grid::new(0, 0, 2, 2);
    counter.set_capacity(Capacity::Unlimited);
    counter.set_expansion(Expansion::ToDown);
    assert_eq!(counter.place(2, 2), Some(Placed { x: 0, y: 0 }));
    assert_eq!(counter.place(2, 3), Some(Placed { x: 0, y: 2 }));
    assert_eq!(counter.height(), 5);
    assert_eq!(counter.width(), 2);

    // Рост ОДНОКРАТНЫЙ: предмет выше двух ростов подряд не пролезает.
    let mut narrow = Grid::new(0, 0, 1, 1);
    narrow.set_capacity(Capacity::Unlimited);
    narrow.set_expansion(Expansion::ToDown);
    assert_eq!(
        narrow.place(2, 1),
        None,
        "рост идёт вниз, ширина не меняется"
    );
}
