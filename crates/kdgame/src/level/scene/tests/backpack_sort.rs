//! Тесты сцены: раскладка рюкзака — места предметов при открытом экране и YOLO-укладка (автосортировка, покупка в рюкзак, клавиша уплотнения).

use super::*;
use crate::core::config::{YOLO_AUTO_SORT_KEY, YOLO_BUY_TO_BACKPACK_KEY, YOLO_SORT_HOTKEY_KEY};
use crate::logic::death::Group;
use crate::logic::screens::GameScreenState;

const SHELL: &str = "standart_police_shell";

fn first_person(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди")
}

fn shells(count: i32) -> carried::Carried {
    carried::Carried::Ammo {
        ammo: SHELL.to_owned(),
        count: Some(count),
    }
}

fn backpack(scene: &GameScene, body: usize) -> Vec<carried::Carried> {
    scene
        .body(body)
        .inventory
        .iter_group(Group::Backpack)
        .map(|(_, item)| item.clone())
        .collect()
}

fn clear_backpack(scene: &mut GameScene, body: usize) {
    scene.body_mut(body).inventory.drain_group(Group::Backpack);
}

/// Рамки предметов рюкзака в раскладке открытого инвентаря: `(слот, ячейка)`.
fn backpack_cells(scene: &GameScene) -> Vec<(usize, crate::logic::slots::Placed)> {
    let layout = scene.inventory_layout().expect("раскладка");
    let view = layout
        .groups
        .iter()
        .find(|view| view.strategy.group == Some(Group::Backpack))
        .expect("рюкзак в раскладке");
    view.items
        .iter()
        .map(|item| (item.inventory_slot, item.cell))
        .collect()
}

/// Броня выше узкой полосы рюкзака (больше 4 клеток) и не шире его правой части.
fn a_tall_armor(scene: &GameScene) -> carried::Carried {
    let name = scene
        .level
        .item_tables
        .armors
        .iter()
        .find(|(_, info)| {
            (5..=10).contains(&info.common.item_height) && info.common.item_width <= 8
        })
        .map(|(name, _)| name.clone())
        .expect("в armors.txt есть высокая броня");
    carried::Carried::Armor(name)
}

/// Рюкзак, в котором обычная раскладка не находит места высокой броне, а укладка находит: пачки патронов, набитые по порядку, съедают правую широкую часть.
fn backpack_without_room_for(scene: &mut GameScene, body: usize, tall: &carried::Carried) {
    let def = scene
        .inventory
        .slot_table
        .as_ref()
        .and_then(|table| table.get("S_BACKPACK"))
        .cloned()
        .expect("S_BACKPACK");
    clear_backpack(scene, body);
    for _ in 0..80 {
        scene
            .body_mut(body)
            .inventory
            .insert(Group::Backpack, shells(1))
            .expect("рюкзак растёт");
        let mut items = backpack(scene, body);
        items.push(tall.clone());
        let natural: Vec<usize> = (0..items.len()).collect();
        let tables = &scene.level.item_tables;
        if !crate::logic::backpack_pack::lays_out_in_order(&def, &items, &natural, tables) {
            assert!(
                crate::logic::backpack_pack::pack_order(&def, &items, tables).is_some(),
                "место под броню находится только перекладкой"
            );
            return;
        }
    }
    panic!("не удалось набить рюкзак так, чтобы броне не хватало места без перекладки");
}

/// Взятый из рюкзака предмет не сдвигает соседей: каждый остаётся в своей клетке, как объект вида оригинала, пока экран открыт.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn taking_one_item_leaves_the_others_where_they_lie() {
    let mut scene = real_level("china_town");
    let hero = first_person(&scene);
    scene.world.selected = Some(hero);
    clear_backpack(&mut scene, hero);
    for _ in 0..6 {
        scene
            .body_mut(hero)
            .inventory
            .insert(Group::Backpack, shells(1))
            .expect("рюкзак");
    }
    scene.open_screen(GameScreenState::Inventory);
    let before = backpack_cells(&scene);
    let (taken_slot, taken_cell) = before[0];
    let layout = scene.inventory_layout().expect("раскладка");
    let view = layout
        .groups
        .iter()
        .find(|view| view.strategy.group == Some(Group::Backpack))
        .expect("рюкзак");
    let [left, top, right, bottom] = view.items[0].rect;
    assert_eq!(view.items[0].cell, taken_cell);
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(scene.inventory.held.is_some(), "предмет на курсоре");
    let after = backpack_cells(&scene);
    let expected: Vec<_> = before
        .into_iter()
        .filter(|(slot, _)| *slot != taken_slot)
        .collect();
    assert_eq!(after, expected, "соседи не переехали");
}

/// Смена бойца при открытом инвентаре раскладывает карманы нового бойца заново: места предметов прежнего к нему не переходят.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_hero_switch_under_the_open_inventory_forgets_the_old_places() {
    let mut scene = real_level("china_town");
    let people: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .take(2)
        .collect();
    let (first, second) = (people[0], people[1]);
    scene.world.selected = Some(first);
    scene.open_screen(GameScreenState::Inventory);
    scene
        .inventory
        .cells
        .remember(1, 22, crate::logic::slots::Placed { x: 3, y: 7 });
    scene.select(second);
    assert!(
        scene.inventory.cells.is_empty(),
        "память прежнего бойца сброшена"
    );
}

/// Z без места в рюкзаке отказывает «рюкзак полон» (раньше предмет ложился невидимым); с автосортировкой рюкзак укладывается заново и предмет поднимается.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_pickup_key_needs_room_and_auto_sort_makes_it() {
    for option in [false, true] {
        set_test_flag(YOLO_AUTO_SORT_KEY, Some(option));
        let mut scene = real_level("china_town");
        scene.debug_pin_combat_mode(Some(false));
        let hero = first_person(&scene);
        scene.world.selected = Some(hero);
        scene.ensure_inventory_slot_table();
        let tall = a_tall_armor(&scene);
        backpack_without_room_for(&mut scene, hero, &tall);
        let position = scene.body(hero).position;
        let before = scene.objects.drops.iter().count();
        scene.objects.drops.add(tall.clone(), position);
        let outcome = scene.pick_up_from_ground(hero);
        if option {
            assert!(matches!(outcome, PickUp::Taken { .. }), "{outcome:?}");
            assert!(backpack(&scene, hero).contains(&tall));
            assert!(scene.backpack_lays_out(hero), "раскладка вмещает всё");
            assert_eq!(scene.objects.drops.iter().count(), before);
        } else {
            assert!(
                matches!(
                    outcome,
                    PickUp::Refused {
                        refusal: crate::logic::slots::Refusal::PackIsFull,
                        ..
                    }
                ),
                "{outcome:?}"
            );
            assert!(!backpack(&scene, hero).contains(&tall), "в рюкзак не легло");
            assert_eq!(
                scene.objects.drops.iter().count(),
                before + 1,
                "осталось на земле"
            );
        }
    }
    set_test_flag(YOLO_AUTO_SORT_KEY, None);
}

/// С автосортировкой предмет с земли кладётся щелчком по узкой части рюкзака, куда сам не встаёт: рюкзак перекладывается. Без галки он остаётся на курсоре, как в оригинале.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_ground_item_dropped_on_the_narrow_strip_fits_by_repacking() {
    for option in [false, true] {
        set_test_flag(YOLO_AUTO_SORT_KEY, Some(option));
        let mut scene = real_level("china_town");
        scene.debug_pin_combat_mode(Some(false));
        let hero = first_person(&scene);
        scene.world.selected = Some(hero);
        scene.ensure_inventory_slot_table();
        let tall = a_tall_armor(&scene);
        backpack_without_room_for(&mut scene, hero, &tall);
        let position = scene.body(hero).position;
        scene.objects.drops.add(tall.clone(), position);
        scene.open_screen(GameScreenState::Inventory);
        let layout = scene.inventory_layout().expect("раскладка");
        let ground = layout
            .groups
            .iter()
            .find(|view| view.def.name == "S_GROUND")
            .expect("полка земли");
        let on_shelf = scene.ground_under(scene.body(hero));
        let lot = ground
            .items
            .iter()
            .find(|item| on_shelf.get(item.inventory_slot) == Some(&tall))
            .expect("броня на полке");
        let [left, top, right, bottom] = lot.rect;
        scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
        let held = scene.inventory.held.clone().expect("на курсоре");
        assert_eq!(held.item, tall, "на курсоре броня с земли");
        let backpack_view = layout
            .groups
            .iter()
            .find(|view| view.strategy.group == Some(Group::Backpack))
            .expect("рюкзак");
        let [bx, by, ..] = backpack_view.def.region();
        // Узкая полоса — левый нижний угол рюкзака.
        scene.click_inventory_slot(bx + 15, by + 75);
        if option {
            assert!(scene.inventory.held.is_none(), "броня легла");
            assert!(backpack(&scene, hero).contains(&tall));
            let after = scene.inventory_layout().expect("раскладка");
            assert!(
                after.groups.iter().all(|view| view.overflow.is_empty()),
                "невидимых предметов нет"
            );
        } else {
            assert_eq!(
                scene.inventory.held.as_ref().map(|held| &held.item),
                Some(&tall),
                "без галки — на курсоре"
            );
        }
    }
    set_test_flag(YOLO_AUTO_SORT_KEY, None);
}

/// Перекладка внутри инвентаря рюкзак не сортирует даже с автосортировкой.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn moving_an_item_inside_the_inventory_does_not_sort() {
    set_test_flag(YOLO_AUTO_SORT_KEY, Some(true));
    let mut scene = real_level("china_town");
    scene.debug_pin_combat_mode(Some(false));
    let hero = first_person(&scene);
    scene.world.selected = Some(hero);
    clear_backpack(&mut scene, hero);
    for count in [3, 4] {
        scene
            .body_mut(hero)
            .inventory
            .insert(Group::Backpack, shells(count))
            .expect("рюкзак");
    }
    scene.open_screen(GameScreenState::Inventory);
    let layout = scene.inventory_layout().expect("раскладка");
    let view = layout
        .groups
        .iter()
        .find(|view| view.strategy.group == Some(Group::Backpack))
        .expect("рюкзак");
    let [left, top, right, bottom] = view.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(scene.inventory.held.is_some());
    assert!(
        scene.inventory.outside.is_none(),
        "из кармана — не «снаружи»"
    );
    // Положить обратно в ту же клетку.
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(scene.inventory.held.is_none());
    let mut counts: Vec<i32> = backpack(&scene, hero)
        .iter()
        .filter_map(|item| match item {
            carried::Carried::Ammo { count, .. } => *count,
            _ => None,
        })
        .collect();
    counts.sort_unstable();
    assert_eq!(counts, vec![3, 4], "пачки не склеены: сортировки не было");
    set_test_flag(YOLO_AUTO_SORT_KEY, None);
}

/// Ctrl/Cmd+S уплотняет инвентарь выбранного только при открытом инвентаре и с галкой: две неполные пачки склеиваются.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_sort_key_works_only_under_the_open_inventory() {
    let mut scene = real_level("china_town");
    let hero = first_person(&scene);
    scene.world.selected = Some(hero);
    let cap = scene
        .level
        .item_tables
        .ammunition
        .get(SHELL)
        .map(|info| info.stack_cap())
        .expect("патрон в таблице");
    assert!(cap >= 2);
    clear_backpack(&mut scene, hero);
    scene.body_mut(hero).inventory.drain_group(Group::KneeLeft);
    scene.body_mut(hero).inventory.drain_group(Group::KneeRight);
    for _ in 0..2 {
        scene
            .body_mut(hero)
            .inventory
            .insert(Group::Backpack, shells(1))
            .expect("рюкзак");
    }
    set_test_flag(YOLO_SORT_HOTKEY_KEY, Some(true));
    scene.sort_inventory_hotkey();
    assert_eq!(
        backpack(&scene, hero).len(),
        2,
        "инвентарь закрыт — клавиша инертна"
    );
    scene.open_screen(GameScreenState::Inventory);
    set_test_flag(YOLO_SORT_HOTKEY_KEY, Some(false));
    scene.sort_inventory_hotkey();
    assert_eq!(backpack(&scene, hero).len(), 2, "без галки — инертна");
    set_test_flag(YOLO_SORT_HOTKEY_KEY, Some(true));
    scene.sort_inventory_hotkey();
    let pockets_and_backpack: Vec<carried::Carried> =
        [Group::KneeLeft, Group::KneeRight, Group::Backpack]
            .into_iter()
            .flat_map(|group| scene.body(hero).inventory.iter_group(group))
            .map(|(_, item)| item.clone())
            .filter(|item| matches!(item, carried::Carried::Ammo { ammo, .. } if ammo == SHELL))
            .collect();
    assert_eq!(pockets_and_backpack, vec![shells(2)], "пачки склеены");
    assert!(
        backpack(&scene, hero).iter().all(|item| *item != shells(2)),
        "патроны уехали в карман"
    );
    set_test_flag(YOLO_SORT_HOTKEY_KEY, None);
}

/// С галкой покупка ложится в рюкзак покупателя, прилавок пуст.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn with_the_option_a_purchase_goes_into_the_backpack() {
    set_test_flag(YOLO_BUY_TO_BACKPACK_KEY, Some(true));
    let mut scene = real_level("china_town");
    let buyer = first_person(&scene);
    let doshi = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "doshi")
        .map(|(number, _)| number)
        .expect("doshi");
    scene.debug_open_trade_with(doshi);
    scene.world.selected = Some(buyer);
    scene.trade.purse.set(1_000_000);
    clear_backpack(&mut scene, buyer);
    scene.trade_buy();
    assert!(scene.trade.purse.amount() < 1_000_000, "покупка прошла");
    assert!(scene.trade.counter.is_empty(), "прилавок пуст");
    assert_eq!(backpack(&scene, buyer).len(), 1, "вещь в рюкзаке");
    set_test_flag(YOLO_BUY_TO_BACKPACK_KEY, None);
}
