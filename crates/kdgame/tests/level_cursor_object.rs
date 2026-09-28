//! V2 — курсор над ИМЕНОВАННЫМ ОБЪЕКТОМ: закрытая дверь обязана давать курсор «использовать».
//!
//! Живой замер владельца 2026-08-20: «двери не открыть, даже курсор не меняется».
//! Причина была одна: у оригинала трасса различает попадание в геометрию (вид 2) и в именованный
//! объект (вид 4), а луч порта всегда отвечал «геометрия». Из-за этого `CursorTarget::Named` не
//! производился НИКЕМ, цепочка `sub_56ED30` не доходила до ветки «использовать», и дверь
//! открывалась только с зажатым `Alt`.
//!
//! Тест идёт настоящим кадровым путём: `GameScene::debug_cursor_over_pick` — это
//! `refresh_cursor_manager`, то есть `sub_570DA0`, а не вторая копия решения.

use kdgame::level::scene::GameScene;
use kdgame::logic::cursor_manager::CursorManager;
use kdgame::logic::cursors::CursorKind;
use kdgame::logic::doors::Doors;
use kdgame::shell::Assets;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn game_dir() -> PathBuf {
    PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    )
}

fn corpus_available(base: &Path) -> bool {
    base.join("Data_unpacked").is_dir() || base.join("Data").is_dir()
}

/// Кадр, каким его видит цепочка курсора: размер окна нужен ей только для гейта «указатель над
/// панелью», и `h_house` при этих числах панелью не закрыт в интересующих нас точках.
const FRAME: (i32, i32) = (1024, 768);

/// ⭐⭐ Приёмка V2. `Door05` — та самая дверь, что разрезает `h_house` пополам
/// (`tests/logic_grid.rs`: 2168 достижимых клеток против 84, пока она закрыта).
#[test]
fn the_cursor_over_a_closed_door_offers_use() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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
    if !corpus_available(&base) {
        return;
    }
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

/// ⭐⭐ **§A1 аудита 2026-09-28 (правка 28.09)**: открытый ЗАРЕГИСТРИРОВАННЫЙ объект продолжает
/// предлагать менеджер «использовать», и это оригинал, а не удобство.
///
/// У оригинала `sub_436BC0` (`(+32 & 4) && IsClosed()`) гейтит только ПОДПИСЬ курсора: её
/// единственный читатель `sub_522080` → строитель подписи `sub_567540`. Сам же тест
/// `UseCursorMgr` (`sub_5663A0`) принимает ЛЮБОЕ имя, которое найдено в реестре именованных
/// объектов (`sub_578040`) — тем же реестром, которым клик `sub_56FE80` находит объект, чтобы
/// его употребить (`vt+16` = toggle), — поэтому ОТКРЫТАЯ дверь остаётся под курсором
/// «использовать» (без подписи), и повторный клик её закрывает.
///
/// Прежнее чтение («открытая дверь = пол») опровергнуто живыми зондами: курсор над ОТКРЫТЫМ
/// контейнером умирал до «земли», клик = ходьба сквозь сейф, повторное открытие недостижимо.
/// Проходимость открытого проёма живёт в РЁБРАХ сетки (`sub_4370F0` переписывает их при
/// toggle), а не в курсоре — это проверяет вторая половина теста.
#[test]
fn an_open_registered_object_keeps_the_use_cursor_and_the_open_passage_stays_walkable() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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
    scene.debug_set_cursor_hex(Some(door_hex));
    assert_eq!(
        scene.debug_cursor_over_pick(FRAME.0, FRAME.1).0,
        CursorManager::Use,
        "открытый зарегистрированный объект остаётся под курсором «использовать»: \
         sub_5663A0 принимает имя из реестра sub_578040, IsClosed гейтит только подпись"
    );
    // И та же открытость держит ПРОЁМ проходимым: ребро клетки двери в соседа, который
    // существует на сетке, открыто (`Entity::Toggle` уже переписал рёбра). Клик ПО клетке
    // двери — юз (см. следующий тест), но путь ЧЕРЕЗ проём строится по рёбрам, и они свободны.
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

/// ⭐⭐ §A1, замыкающая триада: повторный клик по ОТКРЫТОЙ двери её ЗАКРЫВАЕТ. Клик
/// (`sub_567E20` → `Entity::Toggle sub_4370F0`) не гейтится ни одним конъюнктом
/// `sub_436BC0` — ровно поэтому дверь можно закрыть обратно.
#[test]
fn a_repeat_click_on_an_open_door_shuts_it() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

    // Повторный клик -- по-прежнему менеджер «использовать» (§A1), и он ЗАКРЫВАЕТ.
    scene.debug_set_cursor_hex(Some(door_hex));
    assert_eq!(
        scene.debug_cursor_over_pick(FRAME.0, FRAME.1).0,
        CursorManager::Use,
        "курсор над открытой дверью -- всё ещё «использовать»"
    );
    assert!(scene.debug_use_at_cursor(), "повторный клик употреблён");
    let (open, _) = scene.debug_door_state("door05").expect("дверь в реестре");
    assert!(!open, "повторный клик закрывает дверь (Entity::Toggle)");
}

/// ⭐⭐ §A1, контейнерная половина триады: открытый контейнер остаётся «использовать», и
/// повторный клик открывает окно ОСТАТКА полки (`sub_5729A0` tail -- тракт
/// «container reopened» уже существовал, но был недостижим: курсор умирал до «земли»).
#[test]
fn a_repeat_click_on_an_open_container_reopens_the_shelf_window() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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
            .is_some_and(|(open, _)| open),
        "вскрытый сундук открыт"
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

    // §A1: курсор над ОТКРЫТЫМ контейнером -- «использовать», а не «идти».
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
