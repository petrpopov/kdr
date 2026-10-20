//! Курсор над ИМЕНОВАННЫМ ОБЪЕКТОМ: закрытая дверь обязана давать курсор «использовать».
//!
//! Из-за этого `CursorTarget::Named` не производился НИКЕМ, цепочка `sub_56ED30` не доходила до
//! ветки «использовать», и дверь открывалась только с зажатым `Alt`.
//! Причина одна: у оригинала трасса различает попадание в геометрию (вид 2) и в именованный объект
//! (вид 4), а луч порта всегда отвечал «геометрия».
//!
//! Тест идёт настоящим кадровым путём: `GameScene::debug_cursor_over_pick` — это
//! `refresh_cursor_manager`, то есть `sub_570DA0`, а не вторая копия решения.

use crate::common::game_dir;
use kdgame::core::config::YOLO_CLOSE_OPEN_DOORS_KEY;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::cursor_manager::CursorManager;
use kdgame::logic::cursors::CursorKind;
use kdgame::logic::doors::Doors;
use std::rc::Rc;

/// Кадр, каким его видит цепочка курсора: размер окна нужен ей только для гейта «указатель над
/// панелью», и `h_house` при этих числах панелью не закрыт в интересующих нас точках.
const FRAME: (i32, i32) = (1024, 768);

/// Приёмка V2. `Door05` — та самая дверь, что разрезает `h_house` пополам
/// (`tests/logic_grid.rs`: 2168 достижимых клеток против 84, пока она закрыта).
#[test]
fn the_cursor_over_a_closed_door_offers_use() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some(sealed) = scene.debug_sealed_grid().cloned() else {
        return;
    };
    let doors = Doors::from_grid(&sealed);
    let cells = doors.cells().cells("door05");
    assert!(
        !cells.is_empty(),
        "`door05` обязана быть в дверном реестре `.grid` -- иначе тест меряет опечатку"
    );
    let Some(door_hex) = cells.iter().find_map(|&(x, y)| sealed.index(x, y)) else {
        panic!("клетка двери обязана лежать на сетке");
    };

    scene.debug_set_cursor_hex(Some(door_hex));
    let (manager, kind) = scene.debug_cursor_over_pick(FRAME.0, FRAME.1);
    assert_eq!(
        manager,
        CursorManager::Use,
        "клетка закрытой двери обязана выбрать менеджер «использовать» -- \
         `sub_5735DF`: sub_5239C0(name) ? 4 : 1"
    );
    assert_eq!(
        kind,
        Some(CursorKind::CanUse),
        "и нарисовать курсор «использовать», а не «идти»"
    );
}

/// Обратная половина того же: обычная клетка пола обязана остаться «идти». Без неё первый тест
/// прошёл бы и у порта, который отвечает «использовать» вообще на всё.
#[test]
fn the_cursor_over_plain_ground_still_offers_move() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some(sealed) = scene.debug_sealed_grid().cloned() else {
        return;
    };
    let doors = Doors::from_grid(&sealed);
    // Клетка, на которой стоит живое тело расстановки, но НЕ дверная: под курсором пол.
    let Some(ground_hex) = scene
        .bodies()
        .map(|(_, placement)| placement.hex)
        .find(|&hex| {
            sealed
                .coords(hex)
                .is_some_and(|(x, y)| doors.object_on_cell(x, y).is_none())
        })
    else {
        return;
    };

    scene.debug_set_cursor_hex(Some(ground_hex));
    let (manager, kind) = scene.debug_cursor_over_pick(FRAME.0, FRAME.1);
    assert_eq!(
        manager,
        CursorManager::Move,
        "`sub_573598`: гекс без имени -- это ход, а не использование"
    );
    assert_eq!(kind, Some(CursorKind::CanMove));
}

/// Луч в створку ОТКРЫТОЙ двери: цепочка выбирает `UseCursorMgr` (kind 4 → `sub_5239C0` ложно → 1),
/// но его проверка `sub_5663A0` отказывает: ветка имени принимает только при `sub_567540` = 1, а тот
/// берёт подпись `sub_522080` → `sub_436BC0` (`(+32 & 4) && IsClosed()`), ложную у открытой двери, и
/// в бюро (`sub_578040`) двери нет {ДИЗ}. Вида проверка не пишет — над створкой стрелка; щелчок ничего
/// не делает. Проходимость открытого проёма — в РЁБРАХ сетки (`sub_4370F0` переписывает при toggle),
/// не в курсоре (вторая половина теста).
#[test]
fn an_open_door_leaf_keeps_the_use_cursor_and_its_doorway_is_a_walk() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some(sealed) = scene.debug_sealed_grid().cloned() else {
        return;
    };
    let doors = Doors::from_grid(&sealed);
    let Some(door_hex) = doors
        .cells()
        .cells("door05")
        .iter()
        .find_map(|&(x, y)| sealed.index(x, y))
    else {
        return;
    };

    scene.debug_set_cursor_hex(Some(door_hex));
    assert_eq!(
        scene.debug_cursor_over_pick(FRAME.0, FRAME.1).0,
        CursorManager::Use,
        "пока закрыта -- «использовать»"
    );

    assert!(
        scene.debug_open_object("door05"),
        "дверь обязана открыться -- это тот же `Doors::toggle`, что и по щелчку"
    );
    // Оригинал выбирает по мешу: луч сквозь проём (гекс двери) попадает в пол — «идти»; луч в саму створку называет объект — выбран Use, но его проверка отказывает (стрелка).
    scene.debug_set_cursor_hex(Some(door_hex));
    assert_eq!(
        scene.debug_cursor_over_pick(FRAME.0, FRAME.1).0,
        CursorManager::Move,
        "гекс проёма открытой двери — ходьба, не «использовать»"
    );
    assert!(scene.debug_set_cursor_named("door05"));
    assert_eq!(
        scene.debug_cursor_over_pick(FRAME.0, FRAME.1).0,
        CursorManager::Use,
        "над створкой открытой двери выбран Use"
    );
    assert!(scene.debug_set_cursor_named("door05"));
    assert_eq!(
        scene.debug_drawn_cursor_kind(FRAME.0, FRAME.1),
        CursorKind::Normal,
        "его проверка отказывает: над открытой створкой стрелка, как у оригинала"
    );
    // И та же открытость держит ПРОЁМ проходимым: ребро клетки двери в соседа, который существует
    // на сетке, открыто (`Entity::Toggle` уже переписал рёбра).
    let (x, y) = sealed.coords(door_hex).expect("клетка двери на сетке");
    let open_edge = (0..6).any(|dir| {
        kdgame::logic::hex::neighbour(x, y, dir)
            .and_then(|(nx, ny)| sealed.index(nx, ny))
            .is_some_and(|_| {
                scene.debug_sealed_grid().unwrap().hexes[door_hex].costs[dir]
                    == kdgame::logic::doors::OPEN_COST
            })
    });
    assert!(
        open_edge,
        "ребра открытой двери обязаны быть свободными -- ходьба через проём не ломается"
    );
}

/// Повторный щелчок по створке ОТКРЫТОЙ двери: у оригинала ничего не делает (Use-проверка
/// `sub_5663A0` → `sub_567540` отказывает, `sub_436BC0` требует `IsClosed()`); с галкой YOLO
/// `port.yolo.close_open_doors` — закрывает (`Entity::Toggle`).
#[test]
fn a_repeat_click_on_an_open_door_shuts_it_only_with_the_option() {
    for option in [false, true] {
        kdgame::core::yolo::set_thread_flag(YOLO_CLOSE_OPEN_DOORS_KEY, Some(option));
        repeat_click_on_open_door05(option);
    }
    kdgame::core::yolo::set_thread_flag(YOLO_CLOSE_OPEN_DOORS_KEY, None);
}

fn repeat_click_on_open_door05(option: bool) {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some(sealed) = scene.debug_sealed_grid().cloned() else {
        return;
    };
    let doors = Doors::from_grid(&sealed);
    let cells = doors.cells().cells("door05");
    let Some(door_hex) = cells.iter().find_map(|&(x, y)| sealed.index(x, y)) else {
        return;
    };
    // Актёр -- ВПЛОТНУЮ к двери: цель подхода (`object_use_goal`) -- соседняя клетка, пустой
    // маршрут = вскрытие на месте (слот 2 срабатывает сразу, sub_567E20).
    let (dx, dy) = sealed.coords(door_hex).expect("клетка двери на сетке");
    let Some(actor_hex) = (0..6).find_map(|dir| {
        kdgame::logic::hex::neighbour(dx, dy, dir).and_then(|(nx, ny)| sealed.index(nx, ny))
    }) else {
        return;
    };
    let actor = scene.debug_spawn_at("loris", actor_hex);
    assert_ne!(actor, 0, "актёр заспавнился у двери");
    assert!(scene.debug_set_body_team(actor, kdgame::logic::registry::TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(actor), "свой боец выбирается");

    // Первый клик: дверь открывается (`use uo_wooddoor` -- без ключа и порога, Unlocked).
    scene.debug_set_cursor_hex(Some(door_hex));
    assert!(scene.debug_use_at_cursor(), "первый клик употреблён");
    let (open, _) = scene.debug_door_state("door05").expect("дверь в реестре");
    assert!(open, "первый клик открывает дверь");

    // Створка доехала (UseActivity держала ввод), повторный клик ПО СТВОРКЕ.
    scene.set_clock_seconds(scene.clock_seconds() + 30.0);
    assert!(scene.debug_set_cursor_named("door05"));
    assert_eq!(
        scene.debug_drawn_cursor_kind(FRAME.0, FRAME.1),
        if option {
            CursorKind::CanUse
        } else {
            CursorKind::Normal
        },
        "курсор над открытой створкой (галка {option})"
    );
    assert!(scene.debug_set_cursor_named("door05"));
    assert_eq!(
        scene.debug_use_at_cursor(),
        option,
        "повторный клик употреблён только с галкой"
    );
    let (open, _) = scene.debug_door_state("door05").expect("дверь в реестре");
    assert_eq!(
        open, !option,
        "с галкой повторный клик закрывает дверь (Entity::Toggle), без неё дверь открыта"
    );
}

/// Контейнерная половина триады: открытый контейнер остаётся «использовать», и
/// повторный клик открывает окно ОСТАТКА полки (`sub_5729A0` tail -- тракт
/// «container reopened» уже существовал, но был недостижим: курсор умирал до «земли»).
#[test]
fn a_repeat_click_on_an_open_container_reopens_the_shelf_window() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some(sealed) = scene.debug_sealed_grid().cloned() else {
        return;
    };
    // Зарегистрированный контейнер с полкой: `Chest02` (`use uo_chest`, `storage
    // items(handycam)`) -- имя есть и в `.grid` (реестр клеток), и в `.mllev` (полка).
    let doors = Doors::from_grid(&sealed);
    let cells = doors.cells().cells("chest02");
    assert!(
        !cells.is_empty(),
        "`chest02` обязан быть в дверном реестре `.grid` -- иначе тест меряет опечатку"
    );
    let Some(box_hex) = cells.iter().find_map(|&(x, y)| sealed.index(x, y)) else {
        panic!("клетка сундука обязана лежать на сетке");
    };
    let (bx, by) = sealed.coords(box_hex).expect("клетка сундука на сетке");
    let Some(actor_hex) = (0..6).find_map(|dir| {
        kdgame::logic::hex::neighbour(bx, by, dir).and_then(|(nx, ny)| sealed.index(nx, ny))
    }) else {
        return;
    };
    let actor = scene.debug_spawn_at("loris", actor_hex);
    assert_ne!(actor, 0, "актёр заспавнился у сундука");
    assert!(scene.debug_set_body_team(actor, kdgame::logic::registry::TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(actor), "свой боец выбирается");

    // Первый клик: сундук вскрывается, окно полки показывает камеру (набор handycam).
    scene.debug_set_cursor_hex(Some(box_hex));
    assert!(scene.debug_use_at_cursor(), "первый клик употреблён");
    assert!(
        scene
            .debug_door_state("chest02")
            .is_some_and(|(open, _)| !open),
        "сундук открывается окном, створка не переключается и проходимость не меняется"
    );
    assert_eq!(
        scene.debug_storebox_items().len(),
        1,
        "полка окна-хранилища несёт камеру (набор handycam)"
    );
    // Окно закрыли (уход с экрана гасит флаг полки) -- остаток живёт в состоянии сцены.
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::None);
    assert!(
        scene.debug_storebox_items().is_empty(),
        "закрытое окно полку не рисует"
    );

    // Курсор над вскрытым контейнером -- «использовать», а не «идти».
    scene.debug_set_cursor_hex(Some(box_hex));
    assert_eq!(
        scene.debug_cursor_over_pick(FRAME.0, FRAME.1).0,
        CursorManager::Use,
        "курсор над открытым контейнером обязан оставаться «использовать»"
    );
    // Повторный клик: окно ОСТАТКА (контент уже потреблён -- ни дублей, ни пустого пола).
    assert!(scene.debug_use_at_cursor(), "повторный клик употреблён");
    assert_eq!(
        scene.debug_storebox_items().len(),
        1,
        "окно остатка полки снова открыто (sub_5729A0 tail)"
    );
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "остаток не высыпается на пол"
    );
}
