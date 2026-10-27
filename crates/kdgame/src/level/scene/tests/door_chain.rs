//! Тесты сцены: YOLO «Открывать двери по пути» (`port.yolo.open_doors_on_way`) — ящик за закрытыми дверями h_house.
//!
//! `texbox01` стоит в комнате за `door2` (замок: `usekey=picklock`, `usewisdom=60`); от стартовой клетки героя (тело 3, гекс 1476) обычный подход до него не достаёт.

use super::*;
use crate::core::config::YOLO_OPEN_DOORS_ON_WAY_KEY;

const TARGET: &str = "texbox01";
const LOCKED_DOOR: &str = "door2";

/// h_house без вступительной сцены, герой (тело 3) выделен, мудрость `wisdom`, ключей нет.
fn h_house_hero(wisdom: i32) -> (GameScene, usize) {
    crate::logic::door_memory::reset_for_tests();
    crate::logic::container_shelves::reset_for_tests();
    let mut scene = real_h_house();
    quiet_after_load();
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    neutralize_player_hostiles(&mut scene);
    let hero = 3;
    assert_eq!(scene.body(hero).team, "player", "тело 3 h_house — герой");
    assert!(scene.debug_select(hero));
    assert!(scene.debug_set_wisdom(hero, wisdom));
    let keys: Vec<usize> = scene
        .body(hero)
        .inventory
        .iter_items()
        .filter(|(_, item)| matches!(item, carried::Carried::Key(_)))
        .map(|(slot, _)| slot)
        .collect();
    for slot in keys {
        scene.body_mut(hero).inventory.take(slot);
    }
    assert_eq!(
        scene.object_use_goal(scene.body(hero).hex, TARGET),
        None,
        "без дверей {TARGET} недостижим"
    );
    (scene, hero)
}

/// Клетка у `chest01` в комнате за `door4`: отсюда к ящикам `door05` и `door2` идут через две закрытые двери.
const INSIDE_DOOR4_ROOM: usize = 1714;

fn move_into_door4_room(scene: &mut GameScene, hero: usize) {
    assert!(scene.debug_teleport_body(hero, INSIDE_DOOR4_ROOM));
    assert_eq!(
        scene.object_use_goal(INSIDE_DOOR4_ROOM, "chest01"),
        Some(INSIDE_DOOR4_ROOM),
        "гекс {INSIDE_DOOR4_ROOM} — у chest01"
    );
    assert!(!door_open(scene, "door4"));
}

/// Кадры игры, пока цепочка и подходы не кончатся и ввод не освободится.
fn run_until_settled(scene: &mut GameScene) {
    let mut ctx = crate::testkit::ctx();
    let frame = Duration::from_millis(16);
    for _ in 0..20_000 {
        if scene.approaches.object.is_none()
            && scene.approaches.door_chain.is_none()
            && !scene.player_input_locked()
        {
            return;
        }
        scene.tick(frame, &mut ctx);
    }
    panic!("цепочка дверей не закончилась за 20000 кадров");
}

fn door_open(scene: &GameScene, name: &str) -> bool {
    scene.objects.doors.is_passed_through(name)
}

fn opened_box(scene: &GameScene) -> Option<String> {
    scene
        .inventory
        .storebox
        .as_ref()
        .map(|state| state.name.clone())
}

/// С галкой: герой сам открывает каждую закрытую дверь на пути (замок `door2` — мудростью выше 60) и открывает ящик.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn with_the_option_the_hero_opens_every_door_on_the_way_and_then_the_box() {
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, Some(true));
    let (mut scene, hero) = h_house_hero(200);
    assert!(!door_open(&scene, LOCKED_DOOR));
    assert!(scene.debug_click_object(TARGET));
    run_until_settled(&mut scene);
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, None);

    assert!(
        door_open(&scene, LOCKED_DOOR),
        "{LOCKED_DOOR} открыт по пути"
    );
    assert_eq!(
        opened_box(&scene).as_deref(),
        Some(TARGET),
        "ящик открылся окном"
    );
    let hex = scene.body(hero).hex;
    assert!(
        scene.object_use_goal(hex, TARGET) == Some(hex),
        "герой стоит у ящика"
    );
}

/// С галкой, две двери подряд: из комнаты `door4` к ящику за `door05` герой открывает обе по очереди, ждёт каждую створку и открывает ящик.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn with_the_option_the_hero_opens_two_doors_in_a_row() {
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, Some(true));
    let (mut scene, hero) = h_house_hero(200);
    move_into_door4_room(&mut scene, hero);
    assert!(!door_open(&scene, "door05"));
    assert_eq!(
        scene.object_use_goal(INSIDE_DOOR4_ROOM, "cartonbox_01"),
        None
    );
    assert!(scene.debug_click_object("cartonbox_01"));
    run_until_settled(&mut scene);
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, None);

    assert!(door_open(&scene, "door4"), "первая дверь открыта");
    assert!(door_open(&scene, "door05"), "вторая дверь открыта");
    assert_eq!(opened_box(&scene).as_deref(), Some("cartonbox_01"));
}

/// С галкой, но замок не по силам (мудрость 10, ключа нет): герой открывает то, что может (`door4`, без замка), доходит до `door2`, пробует её — отказ «нужен ключ» — и встаёт перед ней; ящик закрыт.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn with_the_option_the_hero_stops_at_the_first_door_he_cannot_open() {
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, Some(true));
    let (mut scene, hero) = h_house_hero(10);
    move_into_door4_room(&mut scene, hero);
    let start = scene.body(hero).hex;
    assert!(!scene.actor_can_open_door(hero, LOCKED_DOOR));
    assert!(scene.debug_click_object(TARGET));
    run_until_settled(&mut scene);
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, None);

    assert!(
        door_open(&scene, "door4"),
        "дверь без замка по пути открыта"
    );
    assert!(
        !door_open(&scene, LOCKED_DOOR),
        "{LOCKED_DOOR} остался закрытым"
    );
    assert_eq!(opened_box(&scene), None, "ящик не открыт");
    let hex = scene.body(hero).hex;
    assert_ne!(hex, start, "герой пошёл");
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let (x, y) = sealed.coords(hex).expect("гекс героя");
    let beside = (0..6).any(|direction| {
        hex::neighbour(x, y, direction).is_some_and(|cell| {
            scene
                .objects
                .doors
                .cells()
                .cells(LOCKED_DOOR)
                .contains(&cell)
        })
    });
    assert!(beside, "герой стоит вплотную к {LOCKED_DOOR}");
    let need_key = str_res::format1(
        scene.level.strings.get("gf_need_key"),
        &scene.body(hero).display_name,
    );
    assert!(
        scene.debug_messages().iter().any(|line| *line == need_key),
        "игрок видит обычный отказ замка: {:?}",
        scene.debug_messages()
    );
}

/// Без галки — как в оригинале: «Вне пределов досягаемости», герой стоит, двери закрыты.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn without_the_option_a_box_behind_a_closed_door_is_out_of_range() {
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, Some(false));
    let (mut scene, hero) = h_house_hero(200);
    let start = scene.body(hero).hex;
    assert!(scene.debug_click_object(TARGET));
    run_until_settled(&mut scene);
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, None);

    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.level.strings.get("gf_out_of_rng"))
    );
    assert_eq!(scene.body(hero).hex, start, "герой не пошёл");
    assert!(!door_open(&scene, LOCKED_DOOR));
    assert_eq!(opened_box(&scene), None);
}

/// В бою цепочка — та же ходьба: очков хода не хватило дойти до двери — боец встаёт, где кончились ОД, дверь не тронута, дальше цепочка не идёт.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn in_combat_the_chain_stops_where_the_move_points_run_out() {
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, Some(true));
    let (mut scene, hero) = h_house_hero(200);
    scene.debug_pin_combat_mode(Some(true));
    scene.body_mut(hero).current_mp = Some(20);
    let start = scene.body(hero).hex;
    assert!(scene.debug_click_object(TARGET));
    run_until_settled(&mut scene);
    set_test_flag(YOLO_OPEN_DOORS_ON_WAY_KEY, None);

    assert_ne!(
        scene.body(hero).hex,
        start,
        "герой прошёл, сколько хватило ОД"
    );
    assert!(!door_open(&scene, LOCKED_DOOR), "до двери не дошёл");
    assert!(scene.approaches.door_chain.is_none(), "цепочка снята");
    assert_eq!(opened_box(&scene), None);
}
