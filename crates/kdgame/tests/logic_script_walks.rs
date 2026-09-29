//! п.12-хвост/«Мору остался на месте» (отчёт батча №4): скриптовые ходьбы и один слот
//! движения.
//!
//! Симптом владельца: в катсцене moru_win у leave-ходьбы `script move finished on hex
//! 305` — гекс СТАРТА, Мору визуально остался на месте. Трейс живого прогона
//! (`diag/moru_win_probe.kdr`, HEAD 29.09) показывает корень: `runz(moru,moru_leave)`
//! стартует, СЛЕДУЮЩИМ кадром стартует `runz(tomas,…)` — и у порта ЕСТЬ только один
//! слот [`GameScene`]-движения (`active_movement`), второй заказ молча ЗАТИРАЕТ первый:
//! ходьба Мору гибнет без единого шага, его акт видит «не идёт», логирует гекс старта,
//! тело стоит на месте. У оригинала каждый `PoL::MovePersonAct` держит СВОЮ активность
//! (`+64`, `sub_633AB0` спрашивает только её) — параллельные скриптовые ходьбы сосуществуют.
//!
//! Порт чинится ОЧЕРЕДЬЮ: скриптовый заказ (`MASK_MOVE_SCRIPT`), пришедший при занятом
//! слоте, встаёт в очередь и стартует, когда слот освобождается (пошагово, не параллельно
//! — расхождение таймингов задокументировано у реализации). Ни одна ходьба не теряется,
//! каждое тело доходит до своей цели — что и проверяет этот тест настоящим трактом
//! [`ScriptWorld::script_move`] (тот же, каким идут `runz`/`walkz`/`walk`).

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

/// ⭐ Приёмка: два скриптовых заказа ходьбы, наложенные во времени (второй — пока первый
/// ещё идёт), ОБА доигрывают до своих целей. На незалеченном порте первый затирается
/// вторым и остаётся на гексе старта — ровно симптом «Мору остался на месте».
#[test]
fn two_overlapping_script_walks_both_arrive() {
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
        scene.script_move_running(handle1.body) || scene.script_move_running(handle2.body),
        "at least one walk is in flight after both orders"
    );

    // Доиграть ОБЕ ходьбы (у порта один слот: очередь разматывает их по очереди).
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
