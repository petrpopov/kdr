//! KDR-83: ходьба прерывается, когда на пути открывается видимость на НОВОГО врага.
//!
//! Устройство снято с оригинала ([ДИЗ], спека
//! `docs/superpowers/specs/2026-09-05-kdr83-walk-interrupt-on-enemy-spot.md`): в цепочке Drv
//! каждого заказа на ходьбу (кроме скриптового `0x80020`) стоят `OpponentViewDrv` (бит `0x100`,
//! подписан на vismap отряда для команды 4) и `ReactionDrv` (бит `0x200`); гейт — слот 2 цепочки,
//! который `sub_5BBA40` спрашивает ПОСЛЕ каждого вступленного гекса. Отказ — тело встаёт на
//! текущем гексе, активность закрывается, маршрут брошен; при бите `0x8000` в панель уходит
//! сообщение `enemy_spotted` («`%s`: обнаружен враг!!!», `str_res.txt`).
//!
//! Тест гоняет НАСТОЯЩИЙ путь игрока (`debug_select` → `debug_set_cursor_hex` →
//! `debug_start_move` → `debug_advance_movement` — тот же `start_move_to_cursor`, что строит
//! клик) на реальной china_town и проверяет:
//!
//! 1. БЕЗ врага маршрут проходится целиком, `enemy_spotted` в трассе нет;
//! 2. появившийся по пути враг (мирный, ставший враждебным посреди маршрута — тот же шов
//!    `set_alignment`, что у скриптового `alignment`; полицейский `downpeople`) останавливает
//!    ходока на гексе обнаружения: `walk_end` раньше конца маршрута, событие `enemy_spotted`,
//!    сообщение в панели;
//! 3. значок врага зажигается тем же кадром — иконка врага есть в кадре значков сразу после
//!    остановки.
//!
//! CPU-only, как сосед `logic_headless_walk.rs`; молча пропускается без корпуса.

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
    // Тот же посев, что у сценария-соседа: расстановка повторяется событие в событие.
    kdgame::logic::rng::pin_seed(Some(4242));
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    // Снимок по умолчанию, а не пользовательский конфиг — как в logic_headless_walk.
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

/// Дальнейший достижимый гекс от `start` — цель максимальной длины, чтобы ни один враждебный
/// не стоял у самого маршрута, и сработал именно факт ПОЯВЛЕНИЯ врага по пути.
fn farthest_reachable(scene: &GameScene, start: usize) -> usize {
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("china_town has a grid");
    // ⭐ Волна 4: с ЗАНЯТОСТЬЮ, как поле самого мовера (`start_move_to_cursor` строит волну через
    // `walker_occupancy`) -- голое поле зовёт дальше всего гекс, чей единственный подход занят
    // стоящим телом, и стартер честно отказывает. Свой гекс ходок себя не блокирует.
    let occupied: std::collections::BTreeSet<usize> =
        scene.bodies().map(|(_, placement)| placement.hex).collect();
    let field = PassField::compute(sealed, start, |hex| {
        (occupied.contains(&hex) && hex != start).then_some(hex as u32)
    });
    (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max()
        .map(|(_, hex)| hex)
        .expect("a non-empty grid has a reachable hex")
}

fn walk_until_stopped(scene: &mut GameScene) -> usize {
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 20_000 {
        scene.debug_advance_movement(TICK);
        ticks += 1;
    }
    assert!(
        !scene.is_moving(),
        "the walk must stop within {ticks} ticks"
    );
    ticks
}

#[test]
fn without_a_new_enemy_the_route_is_walked_to_the_end() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = load_china_town();

    let walker = body_by_name(&scene, "street_trader");
    // Полиция нейтральна ВСЁ ТЕСТОВОЕ ВРЕМЯ: ни одного враждебного в кадре не появляется.
    scene.debug_set_relation("player", "police", Relation::Neutral);

    // Ходок — в отряде (команда 4): у оригинала OpponentViewDrv такого ходока подписан на
    // ОБЩУЮ vismap отряда (`sub_52BB60`), и гейт смотрит её пополнения.
    assert!(scene.debug_set_body_team(walker, 4));

    // Известно-свободный гекс соседнего теста KDR-70. ОД с запасом: иначе ходок встанет по
    // исчерпанию очков ( StepLimitDrv ), а не на конце маршрута.
    // ⚠️ Волна 4: прежний гекс `4938` расширенный реестр запечатки (`ab2e557e`) замуровал В
    // КАРМАН -- площадка сообщалась с картой сквозь нефлагированные коробки, и после легитимной
    // запечатки поле из `4938` достижим ровно один гекс (он сам). Соседний `4900` свободен и на
    // связи (5063 досяжимых гекса); ОД поднят вдвое -- дальний гекс отсюда 116 хопов.
    assert!(scene.debug_teleport_body(walker, 4900));
    scene.debug_set_current_mp(walker, 400);
    let target = farthest_reachable(&scene, 4900);

    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk must start");

    walk_until_stopped(&mut scene);

    let final_hex = scene.body(walker).hex;
    assert_eq!(
        final_hex, target,
        "with nobody hostile in sight the walk must cover the WHOLE route"
    );
    let trace = scene.debug_drain_trace();
    assert!(
        !trace
            .iter()
            .any(|event| event.kind == "enemy_spotted" && event.actor == Some(walker)),
        "nobody became hostile, so no enemy_spotted may appear: {trace:?}"
    );
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "walk_end" && event.actor == Some(walker)),
        "the completed walk must still end with walk_end: {trace:?}"
    );
}

#[test]
fn a_new_enemy_on_the_way_stops_the_walk_at_the_hex_of_detection() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = load_china_town();

    let walker = body_by_name(&scene, "street_trader");
    // Враг — тело с меткой `p_p`: [ДАН ai.txt] p_p → подкоманда `police`, а `player` держит
    // `police` в списке врагов ([ДАН alignment.txt]) — то есть оно МОЖЕТ стать враждебным.
    // (`downpeople` не годится: его метка `c4` даёт подкоманду `none`.) Полиция нейтральна
    // на время расстановки: ни один враг не виден на старте.
    let enemy = body_by_name(&scene, "controller");
    scene.debug_set_relation("player", "police", Relation::Neutral);
    assert!(scene.debug_set_body_team(walker, 4));
    // ⚠️ Волна 4: `4938` замурован расширенным реестром запечатки в карман (см. соседний тест);
    // та же площадка, соседний свободный гекс `4900`.
    assert!(scene.debug_teleport_body(walker, 4900));
    scene.debug_set_current_mp(walker, 400);

    let target = farthest_reachable(&scene, 4900);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk must start");

    // Настоящий маршрут (с настоящей занятостью гексов) читается у сцены ПОСЛЕ старта.
    let route = scene.debug_active_route();
    assert!(
        route.len() >= 2,
        "the walk to the farthest hex must have a route of at least 2 hexes, got {route:?}"
    );
    let detection_hex = route[0];

    // Враг — на СЛЕДУЮЩЕМ гексе маршрута: войдя в detection_hex, ходок увидит его в упор
    // (расстояние 1 гекс < внутреннего радиуса 3.0, конус не спрашивается). Ставится он
    // ПОСЛЕ старта, чтобы маршрутизатор не обходил его клетку.
    assert!(scene.debug_teleport_body(enemy, route[1]));
    // …а враждебным он становится, пока ходок ещё идёт, — тот же шов, что у скриптового
    // `alignment`.
    scene.debug_set_relation("player", "police", Relation::Enemy);

    walk_until_stopped(&mut scene);

    let final_hex = scene.body(walker).hex;
    assert_eq!(
        final_hex, detection_hex,
        "the walk must stop at the hex where the new enemy was spotted, not at the route's end"
    );

    // Трасса: обнаружение + завершение активности, обе записи об одном ходоке. На ЦЕЛЬ события
    // не pinsуемся: врагов у оригинала может быть несколько, и сет их хранит по номерам —
    // первые встают тела с меньшими номерами (порядок `std::set`); остановка обязана случиться
    // в любом случае.
    let trace = scene.debug_drain_trace();
    assert!(
        trace.iter().any(|event| event.kind == "enemy_spotted"
            && event.actor == Some(walker)
            && event.target.is_some()),
        "a spotted enemy must be in the trace with the walker as actor: {trace:?}"
    );
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "walk_end" && event.actor == Some(walker)),
        "the interrupted activity must still end with walk_end: {trace:?}"
    );

    // Панель сообщений: [ДАН str_res.txt] `enemy_spotted` = "%s: обнаружен враг!!!", имя —
    // ходока. Бит 0x8000 слова игрока (`0x8FBB`) его зажигает ([ДИЗ sub_5C0FF0: режим 2]).
    let messages = scene.debug_messages();
    assert!(
        messages
            .last()
            .is_some_and(|line| line.contains("обнаружен враг")),
        "the message pane must carry the enemy_spotted line, last messages: {messages:?}"
    );

    // Значок врага — немедленно: иконка врага есть в кадре значков сразу после остановки
    // (у оригинала значок зажигается событийно vismap-обновлением, `sub_5738A0` → `sub_56C300`;
    // порт пересчитывает кадр значков каждый кадр — «немедленно» значит «тем же кадром»).
    let frame = scene.debug_icon_frame(1280, 720);
    assert!(
        frame.enemies.iter().any(|icon| icon.body == enemy),
        "the spotted enemy must have his icon in the very frame after the stop: {:?}",
        frame.enemies
    );
}
