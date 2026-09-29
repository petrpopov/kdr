//! п.2-бис (директива 29.09, «ходьбы параллельны»): СКРИПТОВЫЕ ходьбы — ПЕР-ТЕЛЬНЫЕ.
//!
//! История вопроса. Симптом владельца: в катсцене moru_win у leave-ходьбы `script move
//! finished on hex 305` — гекс СТАРТА, Мору визуально остался на месте. Корень (п.2,
//! коммит ee104068): у порта был ОДИН слот движения, второй скриптовый заказ молча
//! ЗАТИРАЛ первый. Лечение п.2 — очередь пошагового доигрывания — закрыло потерю, но
//! разошлось с оригиналом таймингом: ходьбы шли СУММОЙ (moru_win 3265 тиков против 3002
//! у оригинала), Мору и Томас не могли идти одновременно.
//!
//! Recon п.2-бис (корпус, всё [ДИЗ]): мувер живёт НА СУЩНОСТИ — `RealEntity::slot8`
//! `sub_449ED0` (`if (this[+596] == 0) { delete this[+44]; this[+44] = new mover }`),
//! тикает его `Person::update` (`sub_44AF50`) КАЖДОГО тела отдельно; скриптовый акт
//! держит свою цепочку в `+64` (`sub_633810`: `sub_5AD870(entity, path, 0x80020)`);
//! мультиселект игрока собирает `PoL::MultiMoveActivity` (`sub_5ADBC0` → тик
//! `sub_5BD7A0` — по слоту 1 КАЖДОЙ под-активности); `[ДАН]` `_helen.act:23` ходит
//! шестью `runz` в `|`-группе разом. ⇒ ходьбы двух тел СОСУЩЕСТВУЮТ.
//!
//! Порт приведён к оригиналу: слот движения ПЕР-ТЕЛЬНЫЙ (`active_movements`, не более
//! одного на тело), насос кадра итерирует все живые ходьбы. Очередь п.2 удалена — её
//! работу выполняет сама параллельность. Этот тест проверяет настоящим трактом
//! [`ScriptWorld::script_move`] (тот же, каким идут `runz`/`walkz`/`walk`):
//! (а) оба заказа принимаются; (б) обе ходьбы идут ОДНОВРЕМЕННО (два живых ходока в
//! один кадр, оба тела сместились со старта до финиша первого); (в) обе доезжают.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::path::PassField;
use kdgame::logic::pol::world::{MoveGait, MoveTarget, ScriptWorld};
use kdgame::shell::Assets;

const TICK: Duration = Duration::from_millis(1000 / 30);

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available() -> bool {
    let base = game_dir();
    let there = base
        .join("Data_unpacked/kdr_maps/Maps/h_house.mllev")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR points at {base:?}, which holds no h_house"
    );
    there
}

fn load_h_house() -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
    GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        "h_house",
        &DebugOptions {
            possess_any: true,
            ..DebugOptions::default()
        },
        &SystemConfig::default(),
    )
    .expect("h_house loads headless")
}

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("h_house places {sys_name}"))
}

/// Дальняя достижимая клетка от `start` — цель на десятки гексов, чтобы ходьба заняла
/// много кадров и наложение второго заказа было гарантированным.
fn farthest_reachable(scene: &GameScene, start: usize) -> usize {
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("h_house has a grid");
    let field = PassField::compute(sealed, start, |_| None);
    (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max()
        .map(|(_, hex)| hex)
        .expect("a non-empty grid has a reachable hex")
}

/// ⭐ Приёмка п.2-бис: два скриптовых заказа ходьбы, наложенные во времени, идут
/// ПАРАЛЛЕЛЬНО — как `runz(moru,…)` и `runz(tomas,…)` в moru_win у оригинала (3002
/// тика, а не сумма). На порте с одним слотом (до п.2) первый затирался и оставался на
/// гексе старта; с очередью п.2 оба доезжали, но ПОШАГОВО — второй ходок не существовал,
/// пока первый не дошёл. Здесь: второй ходок ЖИВ и ДВИЖЕТСЯ в тех же кадрах, что и
/// первый.
#[test]
fn two_overlapping_script_walks_run_in_parallel_and_both_arrive() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = load_h_house();
    let first = body_by_name(&scene, "bartolomiu");
    let second = body_by_name(&scene, "controller");

    let (target1, target2) = {
        let grid = scene.debug_grid().expect("h_house has a grid");
        let t1 = farthest_reachable(&scene, scene.body(first).hex);
        let t2 = farthest_reachable(&scene, scene.body(second).hex);
        let c1 = grid.coords(t1).expect("target 1 in grid");
        let c2 = grid.coords(t2).expect("target 2 in grid");
        (c1, c2)
    };
    let start1 = scene.body(first).position;
    let start2 = scene.body(second).position;

    // Первый заказ — тем же трактом, каким идёт глагол `walk`.
    let handle1 = scene.script_move(
        "bartolomiu",
        MoveTarget::Cell {
            x: target1.0 as i32,
            y: target1.1 as i32,
        },
        MoveGait::Walk,
    );
    let handle1 = handle1.expect("bartolomiu starts walking");
    assert!(
        scene.script_move_running(handle1.body),
        "the first walk runs"
    );
    // Несколько кадров — ходьба заведомо в середине маршрута.
    for _ in 0..6 {
        scene.debug_advance_movement(TICK);
    }
    assert!(
        scene.script_move_running(handle1.body),
        "the first walk is still mid-route when the second order arrives"
    );

    // Второй заказ ПОВЕРХ идущего — как `runz(tomas,…)` поверх `runz(moru,…)` в moru_win.
    // ⭐ ПАРАЛЛЕЛЬНОСТЬ: заказ принимается НЕ в очередь, а во ВТОРОЙ живой слот — в тот
    // же кадр, ничем не ожидая первого. До п.2-бис тут была очередь (лог «queued behind
    // walker»), до п.2 — молчаливое затирание.
    let handle2 = scene.script_move(
        "controller",
        MoveTarget::Cell {
            x: target2.0 as i32,
            y: target2.1 as i32,
        },
        MoveGait::Walk,
    );
    let handle2 = handle2.expect("controller's order is taken, not dropped");
    assert!(
        scene.script_move_running(handle1.body) && scene.script_move_running(handle2.body),
        "both walks are live in the SAME frame -- per-body movement slots"
    );

    // Кадры ПЕРЕСЕКАЮТСЯ: оба ходока живы в один кадр, и оба тела СМЕСТИЛИСЬ со старта
    // (`active_movement_transforms` отвечает живыми позами ВСЕХ ходоков — один ходок в
    // старом порте означал бы одну запись).
    for _ in 0..6 {
        scene.debug_advance_movement(TICK);
    }
    let walkers = scene.active_movement_transforms();
    assert!(
        scene.script_move_running(handle1.body) && scene.script_move_running(handle2.body),
        "after overlapping frames both walks are STILL running together"
    );
    assert_eq!(
        walkers.len(),
        2,
        "two live walkers in one frame is the parallelism itself (got {walkers:?})"
    );
    let indices: std::collections::BTreeSet<usize> =
        walkers.iter().map(|(index, _, _)| *index).collect();
    assert!(
        indices.contains(&first) && indices.contains(&second),
        "{indices:?}"
    );
    let moved1 = walkers
        .iter()
        .find(|(index, _, _)| *index == first)
        .is_some_and(|(_, position, _)| {
            (position[0] - start1[0]).abs() > 0.01 || (position[1] - start1[1]).abs() > 0.01
        });
    let moved2 = walkers
        .iter()
        .find(|(index, _, _)| *index == second)
        .is_some_and(|(_, position, _)| {
            (position[0] - start2[0]).abs() > 0.01 || (position[1] - start2[1]).abs() > 0.01
        });
    assert!(
        moved1 && moved2,
        "BOTH bodies must have left their start spots while both walks overlap (walkers \
         {walkers:?}, starts {start1:?}/{start2:?})"
    );

    // Доиграть ОБЕ ходьбы — параллельно, т.е. за МАКСИМУМ длительностей, не за сумму.
    let mut ticks = 0usize;
    while (scene.script_move_running(handle1.body) || scene.script_move_running(handle2.body))
        && ticks < 40_000
    {
        scene.debug_advance_movement(TICK);
        ticks += 1;
    }
    assert!(
        ticks < 40_000,
        "both script walks must finish, not spin forever"
    );

    let final1 = scene.body(first).hex;
    let final2 = scene.body(second).hex;
    let grid = scene.debug_grid().expect("h_house has a grid");
    let want1 = grid.index(target1.0, target1.1).expect("target 1 in grid");
    let want2 = grid.index(target2.0, target2.1).expect("target 2 in grid");
    assert_eq!(
        final1, want1,
        "the FIRST walker must arrive: затёртая ходьба = «остался на месте» (п.2)"
    );
    assert_eq!(final2, want2, "the SECOND walker must arrive too");
}
