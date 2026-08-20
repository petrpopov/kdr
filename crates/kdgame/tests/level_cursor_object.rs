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
        .population_placements()
        .iter()
        .map(|placement| placement.hex)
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

/// ⭐ Открытая дверь ПЕРЕСТАЁТ предлагаться курсору, и это оригинал, а не удобство:
/// `sub_436BC0` = `(+32 & 4) && IsClosed()`, единственный читатель — `sub_522080`, единственный
/// читатель того — строитель курсора `sub_567540`.
///
/// Заодно это и есть то, что оставляет открытый проём проходимым: иначе клетка открытой двери
/// навсегда отвечала бы «использовать» и по ней нельзя было бы пройти щелчком.
#[test]
fn an_open_door_is_no_longer_offered_to_the_cursor() {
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
        CursorManager::Move,
        "открытая дверь курсору больше не предлагается, и её клетка снова читается как пол"
    );
}
