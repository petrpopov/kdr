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

/// ⭐ п.12-хвост (а) аудита (§A4): «в дверных проёмах детект может опаздывать/теряться» —
/// ход через ОТКРЫТУЮ дверь мимо стоящего за ней врага. Оригинал: `UpdateVisMapDrv`
/// (флаги 7, обе строки) обновляет строку ходока в матрице видимости на каждом вопросе
/// цепочки ([ДИЗ sub_5C0C30]), значение ячейки считается по ЖИВОЙ геометрии (створка
/// двери в текущей фазе — тот же vis-запрос, чью вторую стадию у порта несёт
/// `door_vision_occluded`), смена ячейки 0→1 стреляет маркером ([ДИЗ sub_5853B0]),
/// `OpponentViewDrv`/`ReactionDrv` отказывают ([ДИЗ sub_5C0F20]/[ДИЗ sub_5BFE10]) — и
/// ход останавливается на текущем гексе.
///
/// Зонд сначала ИЩЕТ дверь с доказуемой сменой видимости: пара гексов (перед/за), из
/// которой закрытая створка прячет врага, а вскрытая (`ForceOpen` ≙ `sub_4368E0`,
/// тот же тракт, что `destruct(depot01a)`) — открывает. Затем: ходок идёт маршрутом
/// ЧЕРЕЗ проём мимо врага — ход обязан прерваться замечанием (`enemy_spotted`), враг —
/// получить значок в кадре.
#[test]
fn walking_through_an_open_door_past_an_enemy_still_detects_it() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = load_china_town();

    // `street_trader`: короткое зрение — старт за пределами видимости находится рядом
    // с проёмом; гибель от выстрела (1 ОЗ) — часть сценария, как у
    // `parity_reaction_shot::reaction_shot_interrupts_the_players_walk`.
    let walker = body_by_name(&scene, "street_trader");
    let enemy = body_by_name(&scene, "controller");
    scene.debug_set_relation("player", "police", Relation::Enemy);
    assert!(scene.debug_set_body_team(walker, 4));

    // Зона поиска: гексы-соседи клеток каждой двери (по 2 гекса от створки в каждую
    // сторону) — пара (перед, за) ищется проверкой видимости ДО/ПОСЛЕ вскрытия.
    let doors = scene.debug_door_names();
    eprintln!(
        "door probe: {} door(s) on china_town: {doors:?}",
        doors.len()
    );
    let mut found: Option<(String, usize, usize)> = None;
    let mut reloads = 0usize;
    'doors: for name in &doors {
        let Some(cells) = scene.debug_door_cells(name) else {
            continue;
        };
        let (open, _) = scene
            .debug_door_state(name)
            .unwrap_or_else(|| panic!("door {name} is in the registry"));
        if open {
            continue; // стартовое состояние — закрытая створка
        }
        let door_hexes: std::collections::BTreeSet<(usize, usize)> =
            cells.iter().copied().collect();
        // Соседи клеток двери вне её самой — индексы снимаются с сетки одним блоком,
        // чтобы borrow `debug_grid` не жил через мутации сцены ниже.
        let ring: Vec<usize> = {
            let grid = scene.debug_grid().expect("china_town has a grid");
            let mut ring: Vec<(usize, usize)> = Vec::new();
            for &(x, y) in &cells {
                for dir in 0..kdgame::logic::grid::EDGES {
                    let Some((nx, ny)) = kdgame::logic::hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    if !door_hexes.contains(&(nx, ny)) {
                        ring.push((nx, ny));
                    }
                }
            }
            ring.sort_unstable();
            ring.dedup();
            ring.into_iter()
                .filter_map(|(x, y)| grid.index(x, y))
                .collect()
        };
        for &front_hex in &ring {
            if !scene.debug_teleport_body(walker, front_hex) {
                continue;
            }
            for &back_hex in &ring {
                if back_hex == front_hex {
                    continue;
                }
                if !scene.debug_teleport_body(enemy, back_hex) {
                    continue;
                }
                // Закрытая створка прячет, вскрытая — открывает: только такая дверь
                // доказуемо стоит МЕЖДУ парой (двери не в створе — видимость не меняется).
                let hidden_while_closed = !scene.debug_visible_bodies(walker).contains(&enemy);
                if !hidden_while_closed {
                    continue;
                }
                let opened = scene.debug_force_door_open(name);
                let shown_when_open = scene.debug_visible_bodies(walker).contains(&enemy);
                eprintln!(
                    "door probe: {name} front {front_hex} back {back_hex}: \
                     hidden={hidden_while_closed} opened={opened} shown={shown_when_open}"
                );
                if opened && shown_when_open {
                    found = Some((name.clone(), front_hex, back_hex));
                    break 'doors;
                }
                // Состояние для следующей пары: свежая сцена (вскрытие необратимо).
                // Бюджет: зонд не должен превращаться в серию полных загрузок карты.
                reloads += 1;
                assert!(
                    reloads < 4,
                    "door probe budget exhausted -- no flip pair found in {reloads} reloads"
                );
                scene = load_china_town();
                scene.debug_set_relation("player", "police", Relation::Enemy);
                assert!(scene.debug_set_body_team(walker, 4));
                break; // дверь вскрыта — пары на ней больше не проверить
            }
        }
    }
    let Some((name, front_hex, back_hex)) = found else {
        panic!(
            "no door on china_town hides an enemy that an open leaf reveals -- \
             the doorway scenario is unprovable on this corpus"
        );
    };

    // Сцена могла перезагрузиться в поиске: расставляемся заново на найденной паре.
    let fresh = scene
        .debug_door_state(&name)
        .map_or(false, |(open, _)| open);
    if !fresh {
        assert!(scene.debug_force_door_open(&name), "the found door reopens");
    }
    assert!(scene.debug_teleport_body(enemy, back_hex));

    // Старт — ЗА пределами видимости врага (предзаполнение «виден на старте» не даст
    // прерывания НИКОГДА — и у оригинала: [ДИЗ sub_5BFA80] сет известных сеется ячейками
    // со значением 1). Берем соседа `front` СО СТОРОНЫ, ПРОТИВОПОЛОЖНОЙ клетке двери:
    // маршрут пойдёт ПРЯМО ЧЕРЕЗ проём (front → клетка двери → за ней), а враг станет
    // виден лишь у самой створки (1 гекс от клетки двери = 2.0 < внутреннего радиуса
    // 3.0 — конус не спрашивается). Если и оттуда враг виден — отступаем ещё на гекс.
    let door_hex = {
        let grid = scene.debug_grid().expect("china_town has a grid");
        let (dcell_x, dcell_y) = scene
            .debug_door_cells(&name)
            .expect("door cells stay")
            .first()
            .copied()
            .expect("non-empty");
        let (fx, fy) = grid.coords(front_hex).expect("front hex in grid");
        let (dx, dy) = (dcell_x as f32, dcell_y as f32);
        let mut best_dir = 0usize;
        let mut best_dist = f32::MIN;
        for dir in 0..kdgame::logic::grid::EDGES {
            let Some((nx, ny)) = kdgame::logic::hex::neighbour(fx, fy, dir) else {
                continue;
            };
            let dist = ((nx as f32 - dx).powi(2) + (ny as f32 - dy).powi(2)).sqrt();
            if dist > best_dist {
                best_dist = dist;
                best_dir = dir;
            }
        }
        kdgame::logic::hex::neighbour(fx, fy, best_dir)
            .and_then(|(nx, ny)| grid.index(nx, ny))
            .expect("a start hex away from the door")
    };
    let mut start = door_hex;
    for _ in 0..4 {
        assert!(scene.debug_teleport_body(walker, start));
        if !scene.debug_visible_bodies(walker).contains(&enemy) {
            break;
        }
        let next = {
            let grid = scene.debug_grid().expect("china_town has a grid");
            let (sx, sy) = grid.coords(start).expect("start hex in grid");
            let (fx, fy) = grid.coords(front_hex).expect("front hex in grid");
            let mut best = None;
            let mut best_dist = f32::MIN;
            for dir in 0..kdgame::logic::grid::EDGES {
                let Some((nx, ny)) = kdgame::logic::hex::neighbour(sx, sy, dir) else {
                    continue;
                };
                let dist =
                    ((nx as f32 - fx as f32).powi(2) + (ny as f32 - fy as f32).powi(2)).sqrt();
                if dist > best_dist {
                    best_dist = dist;
                    best = grid.index(nx, ny);
                }
            }
            best.expect("a farther hex exists")
        };
        start = next;
    }
    assert!(
        !scene.debug_visible_bodies(walker).contains(&enemy),
        "the start must be out of the enemy's sight (a start-visible enemy never interrupts, \
         by the original's own prefill)"
    );

    // Цель — свободный сосед врага ЗА дверью: маршрут обязан пройти клетку двери мимо него.
    let target = {
        let grid = scene.debug_grid().expect("china_town has a grid");
        let (bx, by) = grid.coords(back_hex).expect("back hex in grid");
        let mut target = None;
        for dir in 0..kdgame::logic::grid::EDGES {
            let Some((nx, ny)) = kdgame::logic::hex::neighbour(bx, by, dir) else {
                continue;
            };
            let Some(hex) = grid.index(nx, ny) else {
                continue;
            };
            if hex != front_hex && scene.debug_occupant_of_hex(hex).is_none() {
                target = Some(hex);
                break;
            }
        }
        target.expect("a free neighbour behind the enemy")
    };
    scene.debug_set_current_mp(walker, 400);
    // Реакция: тот же вопрос готовности, что у `parity_reaction_shot` — ролл
    // `(99 − 1)/25` проходит всегда, точность в потолок, очки в запас (в бою
    // готовность спрашивает ОЗ — п.12 аудита, [ДИЗ 0x5281C9..0x5281D8]).
    scene.body_mut(walker).reaction = Some(1);
    scene.body_mut(enemy).reaction = Some(99);
    scene.body_mut(enemy).accuracy = Some(999.0);
    scene.debug_set_current_mp(enemy, 500);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk through the doorway must start");
    let route = scene.debug_active_route();
    eprintln!(
        "doorway walk: door {name:?} front {front_hex} back {back_hex} start {start} \
         target {target} route {route:?}"
    );

    let ticks = walk_until_stopped(&mut scene);
    let final_hex = scene.body(walker).hex;
    // Ход закрыт замечанием — очередь реакции доигрывает поверх закрытой ходьбы
    // (тот же насос `debug_advance_movement`, что у `parity_reaction_shot`).
    let mut shots: Vec<(usize, usize)> = Vec::new();
    let mut settle = 0usize;
    while scene.debug_walk_reaction().is_some() && settle < 20_000 {
        scene.debug_advance_movement(TICK);
        if let (Some(shooter), Some(kdgame::logic::shoot_activity::ShootTarget::Body(target))) =
            (scene.debug_shot_shooter(), scene.debug_shot_target())
        {
            let pair = (shooter, target);
            if shots.last() != Some(&pair) {
                shots.push(pair);
            }
        }
        if scene.debug_shot_playing() {
            scene.debug_finish_shot();
        }
        settle += 1;
    }
    let trace = scene.debug_drain_trace();
    eprintln!(
        "doorway walk: stopped at {final_hex} after {ticks}+{settle} ticks, shots {shots:?}; \
         events: {:?}",
        trace
            .iter()
            .filter(|event| event.kind == "enemy_spotted" || event.kind == "walk_end")
            .take(6)
            .collect::<Vec<_>>()
    );

    assert!(
        trace
            .iter()
            .any(|event| event.kind == "enemy_spotted" && event.actor == Some(walker)),
        "the enemy behind the open door must be spotted on the way through: {trace:?}"
    );
    assert_ne!(
        final_hex, target,
        "the walk must stop before the hex behind the enemy"
    );
    assert!(
        shots
            .iter()
            .any(|&(shooter, target)| shooter == enemy && target == walker),
        "the ready reactor behind the door must take his reaction shot at the walker: {shots:?}"
    );
    let frame = scene.debug_icon_frame(1280, 720);
    assert!(
        frame.enemies.iter().any(|icon| icon.body == enemy),
        "the enemy behind the door must have his icon after the stop: {:?}",
        frame.enemies
    );
}

/// ⭐ п.12-хвост (а), вторая половина: створка открывается УЖЕ ПОСЛЕ старта ходьбы —
/// между вопросами гейта. Каденция оригинала: строка ходока в матрице пересчитывается
/// на каждом вопросе цепочки ([ДИЗ `sub_5C0C30`, флаги 7 — обе строки, ставятся обеими
/// фабриками `sub_5AD870`/`sub_5ADBC0` в каждое незаскриптованное слово]), вопрос
/// цепочки — на СТАРТЕ активности и ПОСЛЕ каждого ВОШЕДШЕГО гекса ([ДИЗ `sub_5BB8B0`/
/// `sub_5BBA40`, корпус-аннотация `sub_5C0440`]); маркер стреляет при СМЕНЕ значения
/// ячейки ([ДИЗ `sub_5853B0`]), значение считается по живой геометрии (створка в текущей
/// фазе). Порт спрашивает видимость тем же порядком — на каждом вошедшем гексе, с живой
/// створкой (`door_vision_occluded`). Сценарий: ходок идёт к проёму при ЗАКРЫТОЙ
/// створке (враг спрятан), створку вскрывают на середине первого гекса — вошедши в
/// следующий гекс, ходок обязан увидеть врага и прерваться.
#[test]
fn a_door_opening_midwalk_is_re_read_on_the_next_entered_hex() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    // Зонд — та же пара (дверь, перед, за), что в соседнем тесте: первая дверь корпуса
    // (adver_cylinder_01) даёт смену видимости детерминированно; поиск оставлен на
    // случай другого корпуса.
    let mut scene = load_china_town();
    let walker = body_by_name(&scene, "street_trader");
    let enemy = body_by_name(&scene, "controller");
    scene.debug_set_relation("player", "police", Relation::Enemy);
    assert!(scene.debug_set_body_team(walker, 4));

    let mut found: Option<(String, usize, usize)> = None;
    let mut reloads = 0usize;
    'doors: for name in scene.debug_door_names() {
        let Some(cells) = scene.debug_door_cells(&name) else {
            continue;
        };
        if scene.debug_door_state(&name).map_or(true, |(open, _)| open) {
            continue;
        }
        let door_hexes: std::collections::BTreeSet<(usize, usize)> =
            cells.iter().copied().collect();
        let ring: Vec<usize> = {
            let grid = scene.debug_grid().expect("china_town has a grid");
            let mut ring: Vec<(usize, usize)> = Vec::new();
            for &(x, y) in &cells {
                for dir in 0..kdgame::logic::grid::EDGES {
                    let Some((nx, ny)) = kdgame::logic::hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    if !door_hexes.contains(&(nx, ny)) {
                        ring.push((nx, ny));
                    }
                }
            }
            ring.sort_unstable();
            ring.dedup();
            ring.into_iter()
                .filter_map(|(x, y)| grid.index(x, y))
                .collect()
        };
        for &front_hex in &ring {
            if !scene.debug_teleport_body(walker, front_hex) {
                continue;
            }
            for &back_hex in &ring {
                if back_hex == front_hex {
                    continue;
                }
                if !scene.debug_teleport_body(enemy, back_hex) {
                    continue;
                }
                if scene.debug_visible_bodies(walker).contains(&enemy) {
                    continue;
                }
                let opened = scene.debug_force_door_open(&name);
                let shown_when_open = scene.debug_visible_bodies(walker).contains(&enemy);
                eprintln!(
                    "door probe: {name} front {front_hex} back {back_hex}: opened={opened} \
                     shown={shown_when_open}"
                );
                if opened && shown_when_open {
                    found = Some((name.clone(), front_hex, back_hex));
                    break 'doors;
                }
                reloads += 1;
                assert!(
                    reloads < 4,
                    "door probe budget exhausted -- no flip pair found in {reloads} reloads"
                );
                scene = load_china_town();
                scene.debug_set_relation("player", "police", Relation::Enemy);
                assert!(scene.debug_set_body_team(walker, 4));
                break;
            }
        }
    }
    let Some((name, front_hex, back_hex)) = found else {
        panic!("no door on china_town hides an enemy that an open leaf reveals");
    };

    // Старт выбирается В НАЙДЕННОЙ СЦЕНЕ (створка вскрыта): отход от front до гекса,
    // откуда врага НЕ ВИДНО при ОТКРЫТОЙ створке. Невидимый при открытой — тем более
    // невидим при закрытой (створка лишь ДОБАВЛЯЕТ заслон), а вскрытие по ходу снова
    // сделает его видимым вблизи проёма — ровно проверяемый момент.
    let mut start = front_hex;
    for _ in 0..6 {
        assert!(scene.debug_teleport_body(walker, start));
        if !scene.debug_visible_bodies(walker).contains(&enemy) {
            break;
        }
        let next = {
            let grid = scene.debug_grid().expect("china_town has a grid");
            let (sx, sy) = grid.coords(start).expect("start hex in grid");
            let (fx, fy) = grid.coords(front_hex).expect("front hex in grid");
            let mut best = None;
            let mut best_dist = f32::MIN;
            for dir in 0..kdgame::logic::grid::EDGES {
                let Some((nx, ny)) = kdgame::logic::hex::neighbour(sx, sy, dir) else {
                    continue;
                };
                let dist =
                    ((nx as f32 - fx as f32).powi(2) + (ny as f32 - fy as f32).powi(2)).sqrt();
                if dist > best_dist {
                    best_dist = dist;
                    best = grid.index(nx, ny);
                }
            }
            best.expect("a farther hex exists")
        };
        start = next;
    }
    assert!(
        !scene.debug_visible_bodies(walker).contains(&enemy),
        "the start (chosen against the OPEN leaf) must keep the enemy out of sight"
    );

    // Свежая сцена: створка ЗАКРЫТА на старте ходьбы (вскрытие в найденной сцене
    // необратимо — forced-дверь из зрения не возвращается).
    let mut scene = load_china_town();
    scene.debug_set_relation("player", "police", Relation::Enemy);
    let walker = body_by_name(&scene, "street_trader");
    let enemy = body_by_name(&scene, "controller");
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(
        !scene.debug_door_state(&name).is_some_and(|(open, _)| open),
        "the fresh scene must start with the leaf closed"
    );
    assert!(scene.debug_teleport_body(enemy, back_hex));
    assert!(scene.debug_teleport_body(walker, start));
    assert!(
        !scene.debug_visible_bodies(walker).contains(&enemy),
        "the enemy must stay hidden from the start while the leaf is closed"
    );
    scene.debug_set_current_mp(walker, 400);
    scene.body_mut(walker).reaction = Some(1);
    scene.body_mut(enemy).reaction = Some(99);
    scene.body_mut(enemy).accuracy = Some(999.0);
    scene.debug_set_current_mp(enemy, 500);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(front_hex));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk toward the doorway must start");

    // Середина первого гекса: три кадра насоса — створку вскрывают «на ходу».
    for _ in 0..3 {
        scene.debug_advance_movement(TICK);
    }
    assert!(
        scene.is_moving(),
        "the walker must still be mid-hex when the leaf is forced open"
    );
    assert!(
        scene.debug_force_door_open(&name),
        "the leaf must open mid-walk"
    );

    let mut ticks = 3usize;
    while scene.is_moving() && ticks < 20_000 {
        scene.debug_advance_movement(TICK);
        ticks += 1;
    }
    assert!(
        !scene.is_moving(),
        "the walk must stop within {ticks} ticks"
    );
    let trace = scene.debug_drain_trace();
    eprintln!(
        "midwalk door: {name:?} front {front_hex} back {back_hex} start {start}; stopped at {} \
         after {ticks} ticks; events: {:?}",
        scene.body(walker).hex,
        trace
            .iter()
            .filter(|event| event.kind == "enemy_spotted" || event.kind == "walk_end")
            .take(4)
            .collect::<Vec<_>>()
    );
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "enemy_spotted" && event.actor == Some(walker)),
        "the enemy revealed by the mid-walk leaf opening must be spotted at the next entered \
         hex: {trace:?}"
    );
    let frame = scene.debug_icon_frame(1280, 720);
    assert!(
        frame.enemies.iter().any(|icon| icon.body == enemy),
        "the revealed enemy must have his icon after the stop: {:?}",
        frame.enemies
    );
}
