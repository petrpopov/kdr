//! Тесты сцены: двери — ввод на время движения, один объект на дверь, выбитая дверь, курсор над проёмом, память по карте.

use super::*;
use crate::logic::pol::world::ScriptWorld;

/// Гекс клетки двери в запечатанной сетке.
fn hex_of(scene: &GameScene, cell: (usize, usize)) -> usize {
    scene
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cell.0, cell.1))
        .expect("клетка двери на сетке")
}

/// Рёбра клетки двери в запечатанной сетке: все ли открыты.
fn cell_is_open(scene: &GameScene, cell: (usize, usize)) -> bool {
    let grid = scene.world.sealed_grid.as_ref().expect("сетка");
    grid.hex(cell.0, cell.1).is_some_and(|hex| {
        hex.costs
            .iter()
            .all(|&cost| cost < hex::MOVE_BLOCK_THRESHOLD)
    })
}

/// h_house с выбранным телом рядом с `door05`, курсор на гексе двери.
fn h_house_beside_door05() -> (GameScene, (usize, usize)) {
    crate::logic::door_memory::reset_for_tests();
    let mut scene = real_h_house();
    scene.set_possess_any(true);
    assert!(
        select_a_body_with_wisdom(&mut scene) > 0,
        "нужно тело с мудростью"
    );
    let cells = scene.objects.doors.cells().cells("door05").to_vec();
    assert!(!cells.is_empty(), "h_house называет door05 на сетке");
    let actor = scene.world.selected.expect("выделено тело");
    assert!(scene.debug_teleport_body(actor, a_hex_beside(&scene, &cells)));
    let hex = hex_of(&scene, cells[0]);
    scene.debug_set_cursor_hex(Some(hex));
    (scene, cells[0])
}

/// Створка едет — ввод заперт и повторное использование ничего не переключает; кончилась — ввод свободен, а открытую дверь рукой уже не закрывают.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_door_in_motion_holds_the_input_and_ignores_a_second_use() {
    let (mut scene, cell) = h_house_beside_door05();
    let start = scene.world.clock_seconds;
    assert!(
        scene.debug_use_at_cursor(),
        "первое использование состоялось"
    );
    assert_eq!(
        scene.objects.doors.get("door05").map(|door| door.open),
        Some(true)
    );
    assert!(cell_is_open(&scene, cell));
    assert!(scene.door_use_in_flight(), "UseActivity двери держит ввод");
    assert!(scene.player_input_locked());

    // Клик посреди движения: ни закрытия, ни расхождения логики и картинки.
    scene.set_clock_seconds(start + 0.5);
    assert!(!scene.debug_use_at_cursor(), "ввод заперт");
    assert_eq!(
        scene.objects.doors.get("door05").map(|door| door.open),
        Some(true),
        "дверь осталась открытой"
    );
    assert!(cell_is_open(&scene, cell));

    // Створка доехала: ввод свободен.
    let until = scene
        .objects
        .doors
        .get("door05")
        .map(|door| door.moving_until)
        .expect("door05");
    scene.set_clock_seconds(until + 0.01);
    assert!(!scene.door_use_in_flight());
}

/// Открытая дверь: курсор над гексом проёма «идти»; луч в саму створку — у оригинала Use-проверка отказывает ({ДИЗ `sub_5663A0` → `sub_567540` → `sub_436BC0`}): стрелка, щелчок ничего не делает и ОД не тратит. С галкой YOLO «закрывать открытые двери щелчком» — «использовать», и щелчок закрывает.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn an_open_door_is_a_walk_through_the_doorway_and_its_leaf_is_shut_only_with_the_option() {
    use crate::core::config::YOLO_CLOSE_OPEN_DOORS_KEY;
    use crate::logic::cursors::CursorKind;
    for option in [false, true] {
        set_test_flag(YOLO_CLOSE_OPEN_DOORS_KEY, Some(option));
        let (mut scene, cell) = h_house_beside_door05();
        let actor = scene.world.selected.expect("выделено тело");
        scene.debug_pin_combat_mode(Some(true));
        scene.body_mut(actor).current_mp = Some(100);
        assert!(
            matches!(scene.cursor_target(), CursorTarget::Named { .. }),
            "закрытая дверь предлагает use"
        );
        assert!(scene.debug_use_at_cursor());
        let until = scene
            .objects
            .doors
            .get("door05")
            .map(|door| door.moving_until)
            .expect("door05");
        scene.set_clock_seconds(until + 0.01);
        let hex = hex_of(&scene, cell);
        scene.debug_set_cursor_hex(Some(hex));
        assert!(
            matches!(scene.cursor_target(), CursorTarget::Hex),
            "гекс проёма открытой двери: курсор ходьбы (галка {option})"
        );
        assert!(
            !scene.debug_use_at_cursor(),
            "через проём створку не закрывают (галка {option})"
        );
        assert!(cell_is_open(&scene, cell), "проём остался проходимым");

        // Луч в створку.
        assert!(scene.debug_set_cursor_named("door05"));
        assert!(matches!(scene.cursor_target(), CursorTarget::Named { .. }));
        let mp_before = scene.body(actor).current_mp;
        let kind = scene.debug_drawn_cursor_kind(1280, 720);
        assert!(scene.debug_set_cursor_named("door05"));
        let used = scene.debug_use_at_cursor();
        let open = scene.objects.doors.get("door05").map(|door| door.open);
        let mp_after = scene.body(actor).current_mp;
        eprintln!("MEASURE галка {option}: курсор {kind:?}, ОД {mp_before:?} -> {mp_after:?}");
        if option {
            assert_eq!(
                kind,
                CursorKind::CanUse,
                "с галкой над створкой «использовать»"
            );
            assert!(used, "с галкой щелчок употреблён");
            assert_eq!(open, Some(false), "с галкой щелчок по створке закрыл дверь");
        } else {
            assert_eq!(
                kind,
                CursorKind::Normal,
                "без галки над открытой створкой стрелка, как у оригинала"
            );
            assert!(
                !used,
                "без галки щелчок по открытой створке ничего не делает"
            );
            assert_eq!(open, Some(true), "без галки дверь осталась открытой");
            assert!(cell_is_open(&scene, cell), "проём остался проходимым");
            assert_eq!(mp_after, mp_before, "без галки ОД не тратятся");
            assert!(
                !scene.door_use_in_flight(),
                "без галки использование не начато"
            );
            assert!(scene.movement.active.is_empty(), "без галки подхода нет");
        }
    }
    set_test_flag(YOLO_CLOSE_OPEN_DOORS_KEY, None);
}

/// Выбор мышью идёт по мешу в ТЕКУЩЕЙ позе: вертикальные лучи над рамкой двери пересекают створку закрытой, а у открытой часть лучей проходит насквозь — рамка закрытой позы не перехватывает клики за проёмом.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_pick_follows_the_leaf_of_an_open_door() {
    let (mut scene, _) = h_house_beside_door05();
    let (low, high) = scene
        .objects
        .level
        .by_name("door05")
        .find_map(|object| object.box_aabb())
        .expect("у door05 есть рамка");
    let hits = |scene: &GameScene| -> usize {
        let mut count = 0;
        for xi in 0..24 {
            for yi in 0..24 {
                let x = low[0] - 1.0 + (high[0] - low[0] + 2.0) * xi as f32 / 23.0;
                let y = low[1] - 1.0 + (high[1] - low[1] + 2.0) * yi as f32 / 23.0;
                if scene.door_mesh_crossed("door05", [x, y, high[2] + 3.0], [x, y, low[2] - 3.0]) {
                    count += 1;
                }
            }
        }
        count
    };
    let shut = hits(&scene);
    assert!(shut > 0, "закрытая створка ловит лучи");
    assert!(scene.debug_use_at_cursor());
    let until = scene
        .objects
        .doors
        .get("door05")
        .map(|door| door.moving_until)
        .expect("door05");
    scene.set_clock_seconds(until + 0.01);
    let open = hits(&scene);
    assert!(open > 0, "открытая створка всё ещё есть в мире");
    let swept = {
        let mut differs = false;
        for xi in 0..24 {
            for yi in 0..24 {
                let x = low[0] - 1.0 + (high[0] - low[0] + 2.0) * xi as f32 / 23.0;
                let y = low[1] - 1.0 + (high[1] - low[1] + 2.0) * yi as f32 / 23.0;
                let a = [x, y, high[2] + 3.0];
                let b = [x, y, low[2] - 3.0];
                scene.set_clock_seconds(0.0);
                let before = scene.door_mesh_crossed("door05", a, b);
                scene.set_clock_seconds(until + 0.01);
                if before != scene.door_mesh_crossed("door05", a, b) {
                    differs = true;
                }
            }
        }
        differs
    };
    assert!(swept, "створка уехала: набор пересекаемых лучей другой");
}

/// freezone: одна дверь под двумя именами (`griddoor` и `depot01a`) — одно состояние; выбитая скриптом, она не переключается, проходима, курсор над ней «идти», зелёная зона пересчитана.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_destroyed_door_is_one_object_that_cannot_be_toggled() {
    crate::logic::door_memory::reset_for_tests();
    crate::logic::destroyed_memory::reset_for_tests();
    let mut scene = real_level("freezone");
    let cell = (4, 26);
    assert_eq!(
        scene.objects.doors.cells().cells("depot01a"),
        &[cell],
        "алиас стоит на клетке решётки"
    );
    scene.set_possess_any(true);
    assert!(select_a_body_with_wisdom(&mut scene) > 0, "нужно тело");
    let _ = scene.grid_overlay_layers();
    assert!(scene.overlay.anchored.is_some(), "зелёная зона посчитана");

    ScriptWorld::destruct(&mut scene, "depot01a");

    for name in ["depot01a", "griddoor"] {
        let door = scene.objects.doors.get(name).expect(name);
        assert!(door.forced && door.open, "{name}: одно состояние на дверь");
    }
    assert!(cell_is_open(&scene, cell));
    assert!(
        scene.overlay.anchored.is_none(),
        "после разрушения зелёная зона пересчитывается"
    );
    let hex = hex_of(&scene, cell);
    scene.debug_set_cursor_hex(Some(hex));
    assert!(matches!(scene.cursor_target(), CursorTarget::Hex));
    // Прямой вызов использования (скрипт, `U`) тоже не переключает выбитую дверь.
    let now = scene.world.clock_seconds;
    assert!(!scene.objects.doors.moving("depot01a", now));
    let (landed, _) = scene.apply_object_use("depot01a", 0, hex);
    assert!(!landed, "выбитая дверь не используется");
    assert!(cell_is_open(&scene, cell), "проход остался открытым");
}

/// freezone: взрыв, достающий дверь, не оставляет створку нарисованной закрытой при открытых клетках.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_blasted_door_is_not_left_drawn_shut() {
    crate::logic::door_memory::reset_for_tests();
    // `door4` h_house несёт `hitpoints = 99`: только такую часть взрыв открывает ({ПСК sub_430BD0}); `bardoor01` freezone прочности не имеет и взрыву не поддаётся.
    let mut scene = real_h_house();
    scene.set_possess_any(true);
    assert!(select_a_body_with_wisdom(&mut scene) > 0, "нужно тело");
    let name = "door4";
    let cell = scene.objects.doors.cells().cells(name)[0];
    let draws: Vec<usize> = scene
        .objects
        .anim_parts
        .iter()
        .filter(|part| part.name == name)
        .flat_map(|part| part.draws.iter().map(|(index, _)| *index))
        .collect();
    assert!(!draws.is_empty(), "у двери есть деталь");
    assert!(draws
        .iter()
        .all(|&index| !scene.world.prepared.draws[index].indices.is_empty()));
    let point = {
        let grid = scene.world.sealed_grid.as_ref().expect("сетка");
        grid.hex(cell.0, cell.1).expect("клетка").center
    };
    let _ = scene.grid_overlay_layers();
    let blast = explosion::Blast {
        point,
        radius: 4.0,
        damage: [(1, 1000.0), (0, 0.0), (0, 0.0)],
    };
    scene.blow_doors_open(&blast);
    assert!(scene
        .objects
        .doors
        .get(name)
        .is_some_and(|door| door.forced));
    assert!(cell_is_open(&scene, cell));
    assert!(
        draws
            .iter()
            .all(|&index| scene.world.prepared.draws[index].indices.is_empty()),
        "выбитая створка снята с экрана"
    );
    assert!(scene.overlay.anchored.is_none(), "зелёная зона пересчитана");
}

/// Ключ открывает дверь и расходуется (`0x567213`); повторное использование уже открытой им двери ключа не просит.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_key_opens_a_door_and_is_spent() {
    crate::logic::door_memory::reset_for_tests();
    let mut scene = real_level("freezone");
    scene.set_possess_any(true);
    assert!(select_a_body_with_wisdom(&mut scene) > 0, "нужно тело");
    let actor = scene.world.selected.expect("выделено тело");
    let cells = scene.objects.doors.cells().cells("depot01").to_vec();
    let beside = a_hex_beside(&scene, &cells);
    assert!(scene.debug_teleport_body(actor, beside));
    assert!(scene.debug_set_wisdom(actor, 10));
    let has_key = |scene: &GameScene| {
        scene
            .try_body(actor)
            .expect("тело")
            .inventory
            .iter_items()
            .any(
                |(_, item)| matches!(item, carried::Carried::Key(key) if key == "electronic_key_1"),
            )
    };
    assert!(
        scene.debug_put_in_backpack(actor, carried::Carried::Key("electronic_key_1".to_owned()))
    );
    assert!(has_key(&scene));
    let hex = scene.object_hex("depot01").expect("depot01");
    let (landed, _) = scene.apply_object_use("depot01", actor, hex);
    assert!(landed, "ключ подошёл");
    assert!(!has_key(&scene), "ключ потрачен");
    assert!(scene
        .objects
        .doors
        .get("depot01")
        .is_some_and(|door| door.open));
}

/// Подпись курсора над дверью — `sub_567540` {ДИЗ}: у ЗАКРЫТОЙ двери — её `use` из `str_res` (`sub_522080` → `sub_5230E0`), у ОТКРЫТОЙ строки нет: `sub_436BC0` требует `IsClosed()` ([`crate::logic::doors::Doors::is_closed`]), а двери нет в бюро (`sub_578040`).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_cursor_names_a_closed_door_and_is_silent_over_an_open_one() {
    let (mut scene, cell) = h_house_beside_door05();
    scene.debug_set_frame_size(1280, 720);
    // Размер кадра помечает пик устаревшим — курсор на гекс двери ставится заново.
    let hex = hex_of(&scene, cell);
    scene.debug_set_cursor_hex(Some(hex));
    let label = scene
        .objects
        .level
        .by_name("door05")
        .find_map(|object| object.own_use_label().map(str::to_owned))
        .expect("у door05 своя строка use");
    let caption = scene.level.strings.get(&label).to_owned();
    assert!(!caption.is_empty(), "подпись {label} есть в str_res");
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Use, "над закрытой дверью Use");
    assert_eq!(
        scene.debug_cursor_hint_lines()[0],
        Some((caption, crate::logic::cursors::HINT_TEXT)),
        "закрытая дверь подписана"
    );

    assert!(scene.debug_use_at_cursor(), "дверь открыли");
    let until = scene
        .objects
        .doors
        .get("door05")
        .map(|door| door.moving_until)
        .expect("door05");
    scene.set_clock_seconds(until + 0.01);
    assert!(scene.debug_set_cursor_named("door05"));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Use,
        "луч в створку — выбран Use, его проверка отказывает"
    );
    assert_eq!(
        scene.debug_cursor_hint_lines()[0],
        None,
        "над открытой дверью подписи нет"
    );
}

/// Доводка движения — `sub_427EE0` {ДИЗ}: створка дошла до цели, и кадр мира переключает звук двери на конечный зацикленный слот (`sub_410060(3)` — осела открытой). Пока едет — конечного звука нет; поехала снова — снят.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_door_that_finishes_its_swing_switches_to_its_settled_sound() {
    let (mut scene, _) = h_house_beside_door05();
    let key = crate::logic::sound::object_loop_key("door05");
    assert!(scene.debug_use_at_cursor(), "дверь открыли");
    assert!(
        !scene.audio.sound.has_loop(key),
        "пока створка едет, конечного звука нет"
    );
    let door = scene.objects.doors.get("door05").expect("door05").clone();
    assert!(door.animating, "у door05 есть клип, движение заведено");
    let mut ctx = crate::testkit::ctx();
    let frame = std::time::Duration::from_millis(16);
    for _ in 0..2_000 {
        if scene.audio.sound.has_loop(key) {
            break;
        }
        scene.tick(frame, &mut ctx);
    }
    assert!(
        scene.audio.sound.has_loop(key),
        "кадр мира довёл створку и включил конечный слот"
    );
    assert!(!scene.objects.doors.get("door05").expect("door05").animating);
}
