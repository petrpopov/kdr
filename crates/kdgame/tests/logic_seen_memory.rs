//! KDR-92: память «врага уже видели» — повторный маршрут мимо ТОГО ЖЕ врага не прерывается.
//!
//! Устройство снято с оригинала ([ДИЗ],
//! `docs/audit/2026-09-05-kdr92-seen-memory.md`, спека
//! `docs/superpowers/specs/2026-09-05-kdr92-seen-enemy-memory.md`): гейт `OpponentViewDrv`
//! (`sub_5C0F20`) отказывает, пока его сет непуст, а наполняется он vismap-нотификациями
//! (`sub_5C0FF0`) — память «видели хоть раз» живёт ВЫШЕ, в матрице видимости
//! (`sub_554EF0`): ключ цели вставляется при первой видимости и не удаляется до смены
//! уровня ([ДИЗ 0x555740] чистка обновляет ячейки, ключи не трогает), список замеченных
//! врагов восстанавливается из ВСЕХ ключей матрицы ([ДИЗ sub_55DD70]), а `ReactionDrv`
//! (`sub_5BFA80`) предзаполняет «уже известных» перебором строки матрицы.
//!
//! Симптом владельца (`n.log:554-555, 593-594`, h_house): ход прервался на враге #5,
//! боец ушёл за угол и вернулся — ход прервался ЗАНОВО на того же врага. В оригинале
//! второй остановки нет.
//!
//! Тесты гоняют НАСТОЯЩИЙ путь игрока (`debug_select` → `debug_set_cursor_hex` →
//! `debug_start_move` → `debug_advance_movement`), как сосед `logic_walk_interrupt.rs`;
//! молча пропускаются без корпуса.
//!
//! Схема на china_town: ходок `street_trader` (в отряде, команда 4) стоит на 4938;
//! маршрут до самого дальнего гекса 3536 идёт коридором, чей гекс 4191 имеет свободного
//! соседа 4284 В СТОРОНЕ ОТ маршрута — враг, поставленный туда, не перекрывает маршрут,
//! и оба прохода идут одним и тем же путём мимо него.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::alignment::Relation;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::path::PassField;
use kdgame::shell::Assets;

const TICK: Duration = Duration::from_millis(1000 / 30);

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";

/// Коридор маршрута 4938 -> 3536: оба прохода идут через него, сосед 4284 — в стороне.
const MID_HEX: usize = 4191;
/// Свободный сосед [`MID_HEX`], не лежащий на маршруте: враг там виден в упор (расстояние
/// 1 < внутреннего радиуса 3.0), но маршрут не перекрывает.
const ENEMY_HEX: usize = 4284;
/// Старт обоих маршрутов.
const START_HEX: usize = 4938;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn maps_dir() -> PathBuf {
    std::env::var_os("KDR_MAPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
}

fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {:?} but it does not look like a game install",
            base
        );
    }
    false
}

fn load_china_town() -> GameScene {
    // Тот же посев, что у соседей: расстановка повторяется событие в событие.
    kdgame::logic::rng::pin_seed(Some(4242));
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        "china_town",
        &options,
        &SystemConfig::default(),
    )
    .expect("china_town loads headless");
    scene.debug_set_frame_size(1280, 720);
    scene
}

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("china_town places {sys_name}"))
}

fn farthest_reachable(scene: &GameScene, start: usize) -> usize {
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("china_town has a grid");
    let field = PassField::compute(sealed, start, |_| None);
    (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max()
        .map(|(_, hex)| hex)
        .expect("a non-empty grid has a reachable hex")
}

fn walk_until_stopped(scene: &mut GameScene) {
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 20_000 {
        scene.debug_advance_movement(TICK);
        ticks += 1;
    }
    assert!(!scene.is_moving(), "the walk must stop within {ticks} ticks");
}

/// Подготовить сцену и СДЕЛАТЬ первый ход: маршрут 4938 -> самый дальний гекс, враг
/// (`controller`) ставится на 4284 и полиция становится враждебной, пока ходок идёт.
/// Возвращает целевой гекс. Ход ДОЛЖЕН прерваться на виде нового врага — это поведение
/// KDR-83, на котором KDR-92 строится.
///
/// `extra_police`: остальные тела подкоманды `police` (на china_town это `controller_n`,
/// `controller_w` и патрульные дроны) снимаются со сцены ДО прерывания: враждебность
/// ставится ВСЕЙ подкоманде сразу (`debug_set_relation("player","police",…)`, [ДАН
/// alignment.txt]), а радиус зрения торговца — 20 при конусе 120° ([ДАН people.txt]), и
/// без этого второй маршрут ловит взглядом СВЕЖЕГО полицейского где-то дальше коридора.
/// KDR-92 спрашивает про «ТОГО ЖЕ врага» — прочие полицейские обязаны не мешать.
fn first_walk_interrupts(scene: &mut GameScene, extra_police: &[&str]) -> usize {
    let walker = body_by_name(scene, "street_trader");
    let enemy = body_by_name(scene, "controller");
    scene.debug_set_relation("player", "police", Relation::Neutral);
    for name in extra_police {
        let number = body_by_name(scene, name);
        scene.debug_kill_body(number, None);
    }
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(scene.debug_teleport_body(walker, START_HEX));
    scene.debug_set_current_mp(walker, 200);
    let target = farthest_reachable(scene, START_HEX);

    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk must start");

    // Враг — в стороне от маршрута, рядом с его серединой: ставится ПОСЛЕ старта, как у
    // KDR-83, и враждебность включается на ходу (тот же шов, что скриптовый alignment).
    let route = scene.debug_active_route();
    assert!(
        route.iter().any(|&hex| hex == MID_HEX),
        "the route must pass the corridor hex {MID_HEX}, got {route:?}"
    );
    assert!(scene.debug_teleport_body(enemy, ENEMY_HEX));
    scene.debug_set_relation("player", "police", Relation::Enemy);

    walk_until_stopped(scene);

    let final_hex = scene.body(walker).hex;
    assert_ne!(
        final_hex, target,
        "the first walk must be INTERRUPTED by the newly seen enemy (KDR-83), not complete"
    );
    let trace = scene.debug_drain_trace();
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "enemy_spotted" && event.actor == Some(walker)),
        "the first walk must record enemy_spotted: {trace:?}"
    );
    target
}

#[test]
fn a_second_route_past_the_same_enemy_walks_to_the_end() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = load_china_town();
    let walker = body_by_name(&scene, "street_trader");
    let target = first_walk_interrupts(&mut scene, &["controller_n", "controller_w"]);

    // НОВЫЙ маршрут к той же цели. Как в логе владельца (n.log): после первой остановки
    // враг остался ПОЗАДИ, вне поля зрения нового маршрута; он открывается ПО ХОДУ.
    // Уводим врага домой (х=5 — далеко за радиусом зрения 20, [ДАН people.txt]),
    // стартуем — и возвращаем его к коридору уже ПОСЛЕ старта, пока ходок идёт: снапшот
    // на старте его НЕ содержит, повторное обнаружение происходит среди маршрута.
    let enemy = body_by_name(&scene, "controller");
    assert!(scene.debug_teleport_body(enemy, 475));
    scene.debug_set_current_mp(walker, 200);
    assert!(scene.debug_teleport_body(walker, START_HEX));
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the second walk must start");
    assert!(scene.debug_teleport_body(enemy, ENEMY_HEX));

    walk_until_stopped(&mut scene);

    let final_hex = scene.body(walker).hex;
    assert_eq!(
        final_hex, target,
        "an already-seen enemy must NOT interrupt the new route: the walk must cover the \
         whole route"
    );
    let trace = scene.debug_drain_trace();
    assert!(
        !trace
            .iter()
            .any(|event| event.kind == "enemy_spotted" && event.actor == Some(walker)),
        "no second enemy_spotted for the SAME enemy: {trace:?}"
    );
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "walk_end" && event.actor == Some(walker)),
        "the completed walk must end with walk_end: {trace:?}"
    );
}

#[test]
fn a_different_enemy_still_stops_the_walk() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = load_china_town();
    let walker = body_by_name(&scene, "street_trader");
    let seen_enemy = body_by_name(&scene, "controller");
    let fresh_enemy = body_by_name(&scene, "controller_n");
    // `controller_w` не участвует вовсе (см. доку first_walk_interrupts).
    let target = first_walk_interrupts(&mut scene, &["controller_w"]);

    // Увести виденного врага со сцены: память — не «враг всё ещё тут», а «этого видели».
    scene.debug_kill_body(seen_enemy, None);

    // Новый маршрут; ПОКА он идёт, у коридора появляется ДРУГОЙ враг — его отряд ещё
    // не видел, остановка обязана случиться: память про конкретных врагов, не «больше
    // не останавливаться».
    scene.debug_set_current_mp(walker, 200);
    assert!(scene.debug_teleport_body(walker, START_HEX));
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the second walk must start");
    assert!(scene.debug_teleport_body(fresh_enemy, ENEMY_HEX));

    walk_until_stopped(&mut scene);

    let final_hex = scene.body(walker).hex;
    assert_ne!(
        final_hex, target,
        "a DIFFERENT, never-seen enemy must still interrupt the walk"
    );
    let trace = scene.debug_drain_trace();
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "enemy_spotted"
                && event.actor == Some(walker)
                && event.target == Some(fresh_enemy)),
        "the interruption must be on the fresh enemy: {trace:?}"
    );
}

#[test]
fn seen_memory_does_not_survive_a_level_reload() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    // Сцена 1: ходок увидел врага (память записана).
    let mut scene = load_china_town();
    let _ = first_walk_interrupts(&mut scene, &["controller_n", "controller_w"]);
    drop(scene);

    // Свежая загрузка уровня — как у оригинала сброс матрицы видимости при смене карты
    // ([ДИЗ sub_50E610]: sub_555550 зовётся из новой игры и загрузки сейва): тот же
    // манёвр обязан СНОВА прерваться на том же враге.
    let mut scene = load_china_town();
    let walker = body_by_name(&scene, "street_trader");
    let target = first_walk_interrupts(&mut scene, &["controller_n", "controller_w"]);
    assert_ne!(
        scene.body(walker).hex, target,
        "after a level reload the same enemy must be spotted as new again"
    );
}
