//! Тесты сцены: контейнеры — полка каждого свой, окно вместо створки, допуск по действующей мудрости.

use super::*;

/// Гекс рядом с объектом, откуда подход состоится сразу: соседняя клетка следа, до которой достаёт волна.
fn a_hex_beside(scene: &GameScene, name: &str) -> usize {
    let cells = scene.debug_door_cells(name).expect("объект в реестре");
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    for &(x, y) in &cells {
        for direction in 0..6 {
            let Some((nx, ny)) = crate::logic::hex::neighbour(x, y, direction) else {
                continue;
            };
            let Some(hex) = sealed.index(nx, ny) else {
                continue;
            };
            if cells.contains(&(nx, ny)) {
                continue;
            }
            if scene.object_use_goal(hex, name) == Some(hex) {
                return hex;
            }
        }
    }
    panic!("у {name} нет достижимой соседней клетки");
}

/// Игрок-боец с мудростью `wisdom` рядом с объектом, выделенный.
fn a_player_beside(scene: &mut GameScene, name: &str, wisdom: i32) -> usize {
    let hex = a_hex_beside(scene, name);
    let actor = scene.debug_spawn_at("stormtrooper_2", hex);
    assert_ne!(actor, 0, "актёр заспавнился");
    assert!(scene.debug_set_body_team(actor, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(actor));
    assert!(scene.debug_set_wisdom(actor, wisdom));
    actor
}

/// Клик по объекту с любого места: подход, затем вскрытие по прибытии.
fn click_and_arrive(scene: &mut GameScene, name: &str) {
    assert!(scene.debug_click_object(name));
    run_out_pending_object_use(scene);
}

fn china_town_for_containers() -> GameScene {
    crate::logic::container_shelves::reset_for_tests();
    crate::logic::door_memory::reset_for_tests();
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    neutralize_player_hostiles(&mut scene);
    scene
}

fn close_the_window(scene: &mut GameScene) {
    scene.debug_open_screen(crate::logic::screens::GameScreenState::None);
}

/// Шкаф А, шкаф Б, снова А: у каждого своя полка. Окно А с его содержимым и с остатком после взятого, а не окно Б и не пустое (один слот на всю игру затирался, повторное вскрытие А молчало).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn each_container_keeps_its_own_shelf_across_other_openings() {
    let mut scene = china_town_for_containers();
    let actor = a_player_beside(&mut scene, "case_21", 200);

    click_and_arrive(&mut scene, "case_21");
    let first_a = scene.debug_storebox_items();
    assert!(!first_a.is_empty(), "case_21 хранит набор grenade_4");
    // Из А взяли первое: остаток обязан пережить вскрытие Б.
    assert!(
        scene.debug_click_ground_item(""),
        "щелчок по первому предмету полки"
    );
    let rest_a = scene.debug_storebox_items();
    assert_eq!(rest_a.len(), first_a.len() - 1, "полка отдала один предмет");
    close_the_window(&mut scene);

    let hex_b = a_hex_beside(&scene, "case_23");
    assert!(scene.debug_teleport_body(actor, hex_b));
    click_and_arrive(&mut scene, "case_23");
    let items_b = scene.debug_storebox_items();
    assert!(!items_b.is_empty(), "case_23 хранит набор grenade_3");
    assert_ne!(items_b, rest_a, "окно Б показывает полку Б");
    close_the_window(&mut scene);

    let hex_a = a_hex_beside(&scene, "case_21");
    assert!(scene.debug_teleport_body(actor, hex_a));
    click_and_arrive(&mut scene, "case_21");
    assert_eq!(
        scene.debug_storebox_items(),
        rest_a,
        "снова А — окно А с остатком А"
    );
}

/// Контейнер открывается окном, а не створкой: ни OPEN/SHUT, ни прохода сквозь него — след остаётся запечатанным до и после вскрытия, сколько бы раз ни кликали.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_container_is_never_walked_through_after_it_is_opened() {
    let mut scene = china_town_for_containers();
    let actor = a_player_beside(&mut scene, "case_21", 200);
    let cells = scene.debug_door_cells("case_21").expect("след шкафа");
    let start = scene.try_body(actor).expect("боец").hex;

    for round in 0..3 {
        click_and_arrive(&mut scene, "case_21");
        close_the_window(&mut scene);
        assert_eq!(
            scene.debug_door_state("case_21"),
            Some((false, false)),
            "заход {round}: створка не двигалась"
        );
        let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
        let occupancy = scene.occupancy_by_hex();
        let field = PassField::compute(sealed, start, occupant_lookup(&occupancy));
        for &(x, y) in &cells {
            let hex = sealed.index(x, y).expect("клетка следа");
            assert_eq!(
                field.distance(hex),
                None,
                "заход {round}: сквозь шкаф ({x},{y}) пройти нельзя"
            );
        }
    }
}

/// Не-хакер пробует — отказ, ничего не запоминается; затем хакер открывает тот же сейф и получает содержимое. Допуск считает ДЕЙСТВУЮЩУЮ мудрость (база + бонус снаряжения, `sub_516C50`): база 10 + бонус 15 открывает порог 20.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_non_hacker_is_refused_and_then_a_hacker_opens_the_same_container() {
    let mut scene = china_town_for_containers();
    let weak = a_player_beside(&mut scene, "safe_06", 10);

    click_and_arrive(&mut scene, "safe_06");
    assert!(
        scene.debug_storebox_items().is_empty(),
        "мудрости не хватает: окна нет"
    );
    assert!(
        !scene.objects.doors.was_used("safe_06"),
        "отказ ничего не запоминает"
    );
    assert!(!crate::logic::door_memory::was_used("safe_06"));
    assert!(!crate::logic::container_shelves::exists(
        &crate::logic::container_shelves::key("china_town", "safe_06")
    ));

    // Бонус снаряжения доводит действующую мудрость до порога (было: сравнивалась одна база).
    scene.body_mut(weak).wisdom_bonus = 15;
    click_and_arrive(&mut scene, "safe_06");
    assert!(
        !scene.debug_storebox_items().is_empty(),
        "10 + 15 > 20: сейф открыт действующей мудростью"
    );
    close_the_window(&mut scene);

    // Хакер открывает уже вскрытый сейф и видит ту же полку.
    let hacker = a_player_beside(&mut scene, "safe_06", 90);
    assert!(scene.debug_select(hacker));
    click_and_arrive(&mut scene, "safe_06");
    assert!(
        !scene.debug_storebox_items().is_empty(),
        "хакер видит полку сейфа"
    );
}

/// Бак с пустым `storage()` (h_house) — контейнер: окно открывается над пустой полкой, а створка не ездит.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_bin_with_an_empty_storage_opens_an_empty_window() {
    crate::logic::container_shelves::reset_for_tests();
    crate::logic::door_memory::reset_for_tests();
    let mut scene = real_level("h_house");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    neutralize_player_hostiles(&mut scene);
    install_triggerless_campaign();
    let (actor, _) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .expect("герой h_house");
    assert!(scene.debug_select(actor));
    assert!(scene.debug_set_wisdom(actor, 200));
    let hex = a_hex_beside(&scene, "garbcontainersmall04");
    assert!(scene.debug_teleport_body(actor, hex));

    click_and_arrive(&mut scene, "garbcontainersmall04");
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "окно бака открылось"
    );
    assert!(scene.debug_storebox_items().is_empty(), "полка пуста");
    assert_eq!(
        scene.debug_door_state("garbcontainersmall04"),
        Some((false, false)),
        "бак не переключается как дверь"
    );
}

/// Ящик в штабеле на plaza (ВЗ): в `.grid` клеток под своим именем нет, все шесть соседей клетки размещения заняты соседними ящиками. Оригинал берёт клетки в 2 м от габарита (третья ветка `sub_430560`), поэтому Кэти вплотную открывает его на месте; соседи одной клетки давали «Вне пределов досягаемости».
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_stacked_box_without_grid_cells_opens_from_a_hex_beside_its_box() {
    let Some(stock) =
        crate::testkit::skip::unless(crate::testkit::paths::stock_dir(), "KDR_STOCK_DIR не задан")
    else {
        return;
    };
    let scene = GameScene::load(Rc::new(Assets::new(stock)), "plaza").expect("plaza грузится");
    assert!(
        scene.debug_door_cells("container_252").is_none(),
        "в .grid клеток ящика нет"
    );
    // Гекс 321 — тот, где стояла Кэти: рядом с ящиком, подход пустой.
    assert_eq!(scene.object_use_goal(321, "container_252"), Some(321));
}
