//! Значки замеченных врагов — список-СОСТОЯНИЕ, не пересборка кадра.
//!
//! Устройство снято с оригинала ({ДИЗ}): гейт
//! список значков на форме
//! (+148) живёт событиями — дописывание в конец при первом появлении цели (`sub_56C300`),
//! удаление узла при смерти/исчезновении (`sub_466260`) или потере враждебности
//! (`sub_5738A0`). Значок горит, пока ячейка командной строки `PlayerTeamSpectator`
//! (`sub_585720`) равна 1: «тело нарисовано (байт стороны 4 маркера) И ход игрока». На ходу
//! игрока байт снимается только пересчётом, поэтому потеря ЛОС значок не гасит; конец хода
//! игрока (`sub_585A10`, событие `{4,1}`) обнуляет флаг хода и гасит ВСЕ значки.

use crate::common::game_dir;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::alignment::Relation;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::path::PassField;

const TICK: Duration = Duration::from_millis(1000 / 30);

/// Коридор маршрута 4938 -> 3536: враг ставится на соседний свободный гекс.
const MID_HEX: usize = 4191;
/// Свободный сосед [`MID_HEX`], не лежащий на маршруте.
const ENEMY_HEX: usize = 4284;
/// Старт маршрута.
const START_HEX: usize = 4938;
/// «Домой» — заведомо дальше радиуса зрения 20 ({ДАН people.txt}) от коридора.
const HOME_HEX: usize = 475;

fn load_china_town() -> GameScene {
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
    assert!(
        !scene.is_moving(),
        "the walk must stop within {ticks} ticks"
    );
}

fn enemy_bodies(frame: &kdgame::level::enemy_icons::IconFrame) -> Vec<usize> {
    frame.enemies.iter().map(|icon| icon.body).collect()
}

/// Подготовить сцену и СДЕЛАТЬ ход с прерыванием: маршрут 4938 -> дальний гекс, враг
/// (`controller`) на 4284, полиция враждебна — ход останавливается на виде нового врага
/// враг считается замеченным. Прочие полицейские (`controller_n`, `controller_w`)
/// снимаются до старта: враждебность ставится ВСЕЙ подкоманде ({ДАН alignment.txt}),
/// и лишние взгляды ломают детерминизм («на ком именно прервалось»).
fn spot_enemy_by_walk(scene: &mut GameScene) -> (usize, usize) {
    let walker = body_by_name(scene, "street_trader");
    let enemy = body_by_name(scene, "controller");
    scene.debug_set_relation("player", "police", Relation::Neutral);
    for name in ["controller_n", "controller_w"] {
        scene.debug_kill_body(body_by_name(scene, name), None);
    }
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(scene.debug_teleport_body(walker, START_HEX));
    scene.debug_set_current_mp(walker, 200);
    let target = farthest_reachable(scene, START_HEX);

    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk must start");

    let route = scene.debug_active_route();
    assert!(
        route.contains(&MID_HEX),
        "the route must pass the corridor hex {MID_HEX}, got {route:?}"
    );
    assert!(scene.debug_teleport_body(enemy, ENEMY_HEX));
    scene.debug_set_relation("player", "police", Relation::Enemy);

    walk_until_stopped(scene);

    assert_ne!(
        scene.body(walker).hex,
        target,
        "the walk must be INTERRUPTED by the newly seen enemy (KDR-83)"
    );
    (walker, enemy)
}

/// Замеченный враг даёт значок, ПОКИНУВ поле зрения, значок НЕ теряет, и счёт только
/// растёт: третий, никогда не виденный враг вплотную добавляется. Честные гашения —
/// смерть и потеря враждебности — значок снимают; ВОЗВРАТ враждебности значок возвращает
/// и без повторной видимости (у добавления sub_56C300 слагаемого видимости нет).
#[test]
fn a_spotted_enemy_keeps_its_icon_out_of_sight_and_the_count_only_grows() {
    let mut scene = load_china_town();
    let (walker, enemy) = spot_enemy_by_walk(&mut scene);

    // 1. Замеченный и видимый враг — значок есть.
    let frame = scene.debug_icon_frame(1280, 720);
    assert_eq!(
        enemy_bodies(&frame),
        vec![enemy],
        "the spotted enemy must be the single icon right after the interrupt"
    );

    // 2. Враг ПОКИДАЕТ поле зрения (уведён «домой», жив и враждебен) на ходу игрока: байт
    //    маркера снимает только пересчёт `sub_5ACED0`, ячейка ({ДИЗ sub_585720}) остаётся 1 —
    //    тело нарисовано, значок держится до конца хода.
    assert!(scene.debug_teleport_body(enemy, HOME_HEX));
    scene.debug_observe_squad_sight();
    let frame = scene.debug_icon_frame(1280, 720);
    assert_eq!(
        enemy_bodies(&frame),
        vec![enemy],
        "losing sight must NOT drop the spotted enemy's icon (the owner's nn.log defect)"
    );

    // 3. ТРЕТИЙ враг (свежий, никогда не виденный) подходит вплотную — счёт растёт, прежний значок
    //    держит место. `cyber_spider_2` — единственный spawnz-способный на china_town враг: строка
    //    с ПУСТОЙ фазой ({ДАН china_town.txt}) и подкомандой `police` (секция ИИ `pt_a` → `police`,
    //    {ДАН ai.txt}); у контролёров фаза `0.1.2.3`, spawnz их не сажает.
    let third = scene.debug_spawn_at("cyber_spider_2", scene.body(walker).hex);
    assert!(
        scene.debug_teleport_body_beside(third, walker),
        "the fresh enemy must be placed next to the walker"
    );
    scene.debug_observe_squad_sight();
    let frame = scene.debug_icon_frame(1280, 720);
    assert_eq!(
        enemy_bodies(&frame),
        vec![enemy, third],
        "the count must GROW to two and keep the spotted order (the first icon stays #1)"
    );

    // 4. Честное гашение N1: смерть замеченного врага снимает его значок
    //    ({ДИЗ sub_5C6960/sub_582180} — ключи умершего снимаются с матрицы).
    scene.debug_kill_body(third, None);
    scene.debug_observe_squad_sight();
    let frame = scene.debug_icon_frame(1280, 720);
    assert_eq!(
        enemy_bodies(&frame),
        vec![enemy],
        "a dead spotted enemy must lose its icon"
    );

    // 5. Честное гашение N2: потеря враждебности снимает значок
    //    ({ДИЗ sub_5738A0}: sub_576130(entity) != 1 -> sub_56E6F0) — СОСТОЯНИЕМ списка
    //    (один проход наблюдателя), а не пересборкой кадра.
    scene.debug_set_relation("player", "police", Relation::Neutral);
    scene.debug_observe_squad_sight();
    let frame = scene.debug_icon_frame(1280, 720);
    assert!(
        enemy_bodies(&frame).is_empty(),
        "an enemy that stopped being hostile must lose its icon"
    );

    // 6. Враждебность вернулась, пока враг НЕ в поле зрения, но в том же ходу игрока — значок
    //    ВОЗВРАЩАЕТСЯ: обработчик отношений читает ячейку (`sub_554F60` в {ДИЗ sub_5738A0}), а она
    //    всё ещё 1 (тело нарисовано до конца хода).
    scene.debug_set_relation("player", "police", Relation::Enemy);
    scene.debug_observe_squad_sight();
    let frame = scene.debug_icon_frame(1280, 720);
    assert_eq!(
        enemy_bodies(&frame),
        vec![enemy],
        "hostility regained WITHOUT sight must bring the icon back (sub_5738A0 up -> sub_56C300)"
    );

    // 7. Конец хода игрока ({ДИЗ sub_585A10}: `{4,1}` → флаг `+0x14` = 0 и пересчёт строки) —
    //    ячейка 0 у всех, значков на чужом ходу нет.
    scene.debug_end_turn();
    assert_ne!(
        scene.current_turn_side(),
        Some(kdgame::logic::turn::Side::Player),
        "the turn must pass from the player (police are hostile, combat is on)"
    );
    scene.debug_observe_squad_sight();
    let frame = scene.debug_icon_frame(1280, 720);
    assert!(
        enemy_bodies(&frame).is_empty(),
        "no enemy icon may burn while another side has the turn, got {:?}",
        enemy_bodies(&frame)
    );

    // 8. Следующий ход игрока (`{4,0}`: флаг = 1, пересчёт строки) зажигает только нарисованных:
    //    враг, ушедший из обзора ещё на прошлом ходу, значка не получает — у оригинала значок без
    //    тела на экране не бывает (замер владельца на cityhall: Ctrl+цифра наводила на пустоту).
    let mut frames = 0usize;
    while scene.current_turn_side() != Some(kdgame::logic::turn::Side::Player) {
        assert!(
            frames < 30_000,
            "the computer sides must hand the turn back"
        );
        scene.debug_end_turn();
        scene.debug_advance_movement(TICK);
        frames += 1;
    }
    scene.debug_observe_squad_sight();
    let frame = scene.debug_icon_frame(1280, 720);
    for body in enemy_bodies(&frame) {
        assert!(
            !scene.debug_fog_hides_body(body),
            "enemy #{body} has an icon but is hidden by the fog"
        );
    }
    assert_eq!(
        enemy_bodies(&frame).contains(&enemy),
        !scene.debug_fog_hides_body(enemy),
        "the first enemy's icon must follow whether its body is drawn"
    );
}
