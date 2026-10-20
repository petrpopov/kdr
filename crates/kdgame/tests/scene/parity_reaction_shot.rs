//! Реакционный выстрел `ReactionDrv` (`sub_5BFE50`, активность `0x17087`) — вторая половина реакции
//! на нового врага: `{ДИЗ} 0x5BFFE1 push 0x17087`, `0x5BFFFC call 0x5AE2E0`; драйвер, встроенный
//! битом `0x200` в цепочку декораторов движения ({ДИЗ `sub_5AD870`}, ctor `sub_5BFA80`), держит
//! очередь номеров тел (`std::set`, {СЕГ sub_5BFA80}) и ест кадры, пока очередь не опустеет:
//! `MarkerObserver` (`sub_5C0100`) кормит очередь — тело, впервые ставшее видимым ходоку, проходит
//! вопрос готовности `sub_528110` (враждебно `sub_5767A0`, оружие в руках `sub_516A10(H, 1)`, ролл
//! `(реактор − ходок) / dword_703F18 > rand`, `react_prb_factor = 25.0`, {ДАН парсер
//! `sub_531020`}); готовое — в очередь, неготовое — в «уже известные». Кадр очереди (`sub_5BFE50`):
//! активность выстрела играет → съеден; очередь пуста → кадр ходьбе; иначе pop начала множества
//! (меньший номер), развалившиеся пропускаются, у вооружённого ShootActivity `sub_5AE2E0(реактор,
//! время, 0x17087, цель = ходок)` — выстрел В ХОДОКА. Карта — `china_town`, ходок `street_trader`
//! (как `logic_walk_interrupt`), реакторы — вооружённые `controller`/`controller_n` (`[ДАН
//! china_town.txt]`: `mac15c_normal eagle6_normal`, метка `p_p` → подкоманда `police`, враг
//! `player`).

use crate::common::game_dir;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::alignment::Relation;
use kdgame::logic::carried;
use kdgame::logic::grid::EDGES;
use kdgame::logic::hex::{neighbour, SealedGrid};
use kdgame::logic::items::ItemTables;
use kdgame::logic::path::PassField;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::shoot_activity::ShootTarget;

const TICK: Duration = Duration::from_millis(1000 / 30);

fn load() -> Option<GameScene> {
    let base = game_dir();
    runtime::install(PolRuntime::from_sources(Vec::new()));
    kdgame::logic::campaign::reset();
    kdgame::logic::squad::roster::reset();
    // Посев фиксированный: расстановка и кубики повторяются из прогона в прогон.
    kdgame::logic::rng::pin_seed(Some(0x0b3d_1470));
    let assets = Rc::new(Assets::new(base));
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    Some(
        GameScene::load_debug(assets, "china_town", &options, &SystemConfig::default())
            .expect("china_town loads headless"),
    )
}

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("china_town places {sys_name}"))
}

fn tables() -> Rc<ItemTables> {
    Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"))
}

/// Сколько патронов в оружии в руках тела (`carried::armed_slot` ≙ `sub_516A10(H, 1)`).
fn rounds_now(scene: &GameScene, body: usize, tables: &ItemTables) -> Option<i32> {
    let placement = scene.body(body);
    carried::armed_slot(&placement.inventory, tables).and_then(|(_, rounds)| rounds)
}

/// Дальнейший достижимый гекс от `start` — цель максимальной длины (как в
/// `logic_walk_interrupt`: ни один реактор не стоит у самого маршрута).
fn farthest_reachable(scene: &GameScene, start: usize) -> usize {
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("china_town has a grid");
    let field = PassField::compute(sealed, start, |_| None);
    (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max()
        .map(|(_, hex)| hex)
        .expect("a non-empty grid has a reachable hex")
}

/// Первая свободная клетка-сосед `hex`: на расстоянии 1 гекса (< внутреннего радиуса
/// 3.0, конус не спрашивается) живой глаз ходока видит её жильца, а с самой клетки
/// линия огня в ходока не пересекает ЧУЖИХ тел — соседи гекса ходока не стоят в
/// створе друг друга.
fn free_neighbor_of(scene: &GameScene, hex: usize) -> usize {
    let grid = scene.debug_grid().expect("china_town has a grid");
    let (x, y) = grid.coords(hex).expect("hex in grid");
    for dir in 0..EDGES {
        let Some((nx, ny)) = neighbour(x, y, dir) else {
            continue;
        };
        let Some(candidate) = grid.index(nx, ny) else {
            continue;
        };
        if scene.debug_occupant_of_hex(candidate).is_none() {
            return candidate;
        }
    }
    panic!("у клетки {hex} нет свободного соседа");
}

/// Доиграть ходьбу и очередь реакции до конца, попутно записывая каждую
/// активность выстрела парой `(стрелок, цель)` в порядке появления.
fn run_until_settled(scene: &mut GameScene) -> Vec<(usize, usize)> {
    let mut shots: Vec<(usize, usize)> = Vec::new();
    let mut ticks = 0usize;
    while (scene.is_moving() || scene.debug_walk_reaction().is_some()) && ticks < 20_000 {
        scene.debug_advance_movement(TICK);
        if let (Some(shooter), Some(ShootTarget::Body(target))) =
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
        ticks += 1;
    }
    assert!(
        ticks < 20_000,
        "ходьба и очередь реакции должны закончиться, а не крутиться вечно"
    );
    shots
}

/// Общая расстановка: ходок-игрок (в команде 4) с маршрутом на дальний гекс; реактор
/// телепортируется на СЛЕДУЮЩИЙ гекс маршрута ПОСЛЕ старта (как в `logic_walk_interrupt`),
/// враждебность полиции включается на лету. Возвращает `(ходок, реактор, гекс_обнаружения)`.
fn setup_walk_with_reactor(scene: &mut GameScene, walker_name: &str) -> (usize, usize, usize) {
    let walker = body_by_name(scene, walker_name);
    let reactor = body_by_name(scene, "controller");
    // Медленная реакция ходока: ролл `(99 − 1)/25 = 3.92 > rand` проходит всегда.
    scene.body_mut(walker).reaction = Some(1);
    scene.body_mut(reactor).reaction = Some(99);
    // Выстрел реактора достоверный и возможный: точность в потолок, очки в запас.
    scene.body_mut(reactor).accuracy = Some(999.0);
    scene.debug_set_current_mp(reactor, 500);
    assert!(
        scene.debug_set_body_team(walker, 4),
        "ходок переводится в команду игрока"
    );
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 200);

    let target = farthest_reachable(scene, 4938);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk must start");

    let route = scene.debug_active_route();
    assert!(
        route.len() >= 3,
        "маршрут до дальнего гекса должен иметь хотя бы 3 клетки, got {route:?}"
    );
    // Реактор — на СЛЕДУЮЩЕМ гексе маршрута, ПОСЛЕ старта: вошедши на route[0],
    // ходок увидит его в упор (внутренний радиус 3.0, конус не спрашивается).
    assert!(scene.debug_teleport_body(reactor, route[1]));
    scene.debug_set_relation("player", "police", Relation::Enemy);
    (walker, reactor, route[0])
}

/// Записать ОРУЖИЮ В РУКАХ тела пустой магазин — тот же слот, который читает
/// фабрика выстрела (`carried::armed_slot` ≙ `sub_516A10`), ответ — был ли патрон.
fn drain_armed_clip(scene: &mut GameScene, body: usize, tables: &ItemTables) -> i32 {
    let placement = scene.body_mut(body);
    let (slot, was) = carried::armed_slot(&placement.inventory, tables)
        .expect("у реактора в руках заряженное оружие");
    assert!(carried::set_rounds(&mut placement.inventory, slot, 0));
    was.expect("магазин был заряжен перед разрядкой")
}

/// Приёмка 1: движение игрока в поле зрения готового врага — ходьба стоит,
/// враг произвёл выстрел (активность, патроны, HP), исходное движение завершено.
#[test]
fn reaction_shot_interrupts_the_players_walk() {
    let Some(mut scene) = load() else {
        return;
    };
    let tables = tables();
    scene.debug_pin_combat_mode(Some(true));

    let (walker, reactor, detection_hex) = setup_walk_with_reactor(&mut scene, "troll");
    let rounds_before = rounds_now(&scene, reactor, &tables);
    let hp_before = scene.body(walker).health.map(|health| health.current);

    let shots = run_until_settled(&mut scene);

    // Ходьба остановлена НА ГЕКСЕ ОБНАРУЖЕНИЯ — маршрут не доигран.
    assert_eq!(
        scene.body(walker).hex,
        detection_hex,
        "ходок стоит на гексе обнаружения, а не в конце маршрута"
    );
    assert!(!scene.is_moving(), "движение приостановлено/завершено");
    // …и завершено КОРРЕКТНО: активность закрыта штатным финишем.
    let trace = scene.debug_drain_trace();
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "walk_end" && event.actor == Some(walker)),
        "прерванная ходьба обязана закончиться walk_end: {trace:?}"
    );

    // Реактор произвёл выстрел В ХОДОКА: активность `0x17087` с той парой.
    assert_eq!(
        shots,
        vec![(reactor, walker)],
        "ровно один реакционный выстрел: реактор → ходок, {shots:?}"
    );
    // Патроны потрачены — на попадании и промахе одинаково (`sub_5BA800`).
    let rounds_after = rounds_now(&scene, reactor, &tables);
    assert!(
        rounds_after < rounds_before,
        "реакционный выстрел расходует патроны: {rounds_before:?} -> {rounds_after:?}"
    );
    // HP ходока упал: точность реактора в потолку, попадание достоверно.
    let hp_after = scene.body(walker).health.map(|health| health.current);
    assert!(
        hp_after < hp_before,
        "пуля реактора достаёт ходока: {hp_before:?} -> {hp_after:?}"
    );
    // Очередь опустела — декоратор больше не ест кадры (`sub_5BFE50` → 0).
    assert!(
        scene.debug_walk_reaction().is_none(),
        "очередь реакции пуста после discharge"
    );
}

/// Приёмка 2: негодный реактор не стреляет. Два подслучая чтения `sub_528110`: оружие без патронов
/// — готовность формально есть (в руках ПРЕДМЕТ, `sub_516A10`), но активность выстрела не создаётся
/// (`fire_between` отвечает aiu_no_ammo); ролл реакции проигран — очередь не открывается вовсе.
/// В обоих подслучаях ходок цел и невредим.
#[test]
fn an_empty_gun_and_a_lost_roll_do_not_react() {
    let Some(mut scene) = load() else {
        return;
    };
    scene.debug_pin_combat_mode(Some(true));

    // -- подслучай А: магазин пуст. Оружие в руках есть, выстрела нет.
    let tables = tables();
    let (walker, reactor, detection_hex) = setup_walk_with_reactor(&mut scene, "troll");
    let walker_hp = scene.body(walker).health.map(|health| health.current);
    let was = drain_armed_clip(&mut scene, reactor, &tables);
    assert!(was > 0, "магазин был заряжен перед разрядкой, was={was}");

    let shots = run_until_settled(&mut scene);

    assert_eq!(scene.body(walker).hex, detection_hex);
    assert!(
        shots.is_empty(),
        "с пустым магазином выстрела нет: {shots:?}"
    );
    assert_eq!(
        scene.body(walker).health.map(|health| health.current),
        walker_hp,
        "ходок невредим"
    );
    assert!(scene.debug_walk_reaction().is_none());

    // -- подслучай Б: ролл проигран детерминированно. Реактор МЕДЛЕННЕЕ ходока:
    //    `(1 − 99)/25 < 0` не бывает больше rand при любом посеве.
    let mut scene = load().expect("второй прогон на том же посеве");
    scene.debug_pin_combat_mode(Some(true));
    let walker = body_by_name(&scene, "street_trader");
    let reactor = body_by_name(&scene, "controller");
    scene.body_mut(walker).reaction = Some(99);
    scene.body_mut(reactor).reaction = Some(1);
    scene.body_mut(reactor).accuracy = Some(999.0);
    scene.debug_set_current_mp(reactor, 500);
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 200);
    let target = farthest_reachable(&scene, 4938);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    let route = scene.debug_active_route();
    assert!(scene.debug_teleport_body(reactor, route[1]));
    scene.debug_set_relation("player", "police", Relation::Enemy);

    let shots = run_until_settled(&mut scene);

    assert!(shots.is_empty(), "проигравший ролл не стреляет: {shots:?}");
    assert!(
        scene.debug_walk_reaction().is_none(),
        "очередь реакции не открывается вовсе"
    );
}

/// Приёмка 3: несколько готовых реакторов — стреляют в ПОРЯДКЕ МНОЖЕСТВА
/// (возрастание номера тела — порядок `std::set`), по одному за кадр; а реактор,
/// проигравший ролл, из очереди выпадает.
#[test]
fn several_reactors_fire_in_set_order_and_the_slow_one_sits_out() {
    let Some(mut scene) = load() else {
        return;
    };
    let tables = tables();
    scene.debug_pin_combat_mode(Some(true));

    // Ходок-тролль (38 HP): переживёт выстрел первого реактора, чтобы очередь
    // дошла до второго.
    let walker = body_by_name(&scene, "troll");
    let fast = body_by_name(&scene, "controller");
    let slow = body_by_name(&scene, "controller_n");
    scene.body_mut(walker).reaction = Some(1);
    // fast: 99 → ролл проходит всегда; slow: 1 → `(1 − 1)/25 = 0 > rand` — никогда.
    scene.body_mut(fast).reaction = Some(99);
    scene.body_mut(slow).reaction = Some(1);
    for reactor in [fast, slow] {
        scene.body_mut(reactor).accuracy = Some(999.0);
        scene.debug_set_current_mp(reactor, 500);
    }
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 200);
    let target = farthest_reachable(&scene, 4938);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();

    // Оба реактора — в упор от гекса обнаружения: fast на следующем гексе маршрута,
    // slow на свободном соседе гекса (не в створе fast'а).
    let route = scene.debug_active_route();
    assert!(scene.debug_teleport_body(fast, route[1]));
    assert!(scene.debug_teleport_body(slow, free_neighbor_of(&scene, route[0])));
    scene.debug_set_relation("player", "police", Relation::Enemy);
    let slow_rounds_before = rounds_now(&scene, slow, &tables);

    let shots = run_until_settled(&mut scene);

    // Быстрый в очереди, медленный — в «уже известные»: магазин медляка цел.
    assert_eq!(shots.len(), 1, "стреляет только прошедший ролл: {shots:?}");
    assert_eq!(shots[0], (fast, walker));
    assert_eq!(
        rounds_now(&scene, slow, &tables),
        slow_rounds_before,
        "медляк не стрелял вовсе"
    );

    // Теперь оба проходят ролл — очередь стреляет ПО ПОРЯДКУ номеров тел.
    // Ходок снова тролль: две пули (~9 HP каждая) его не убивают.
    let mut scene = load().expect("второй прогон на том же посеве");
    scene.debug_pin_combat_mode(Some(true));
    let walker = body_by_name(&scene, "troll");
    let first = body_by_name(&scene, "controller");
    let second = body_by_name(&scene, "controller_n");
    scene.body_mut(walker).reaction = Some(1);
    for reactor in [first, second] {
        scene.body_mut(reactor).reaction = Some(99);
        scene.body_mut(reactor).accuracy = Some(999.0);
        scene.debug_set_current_mp(reactor, 500);
    }
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 200);
    let target = farthest_reachable(&scene, 4938);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    let route = scene.debug_active_route();
    assert!(scene.debug_teleport_body(first, route[1]));
    assert!(scene.debug_teleport_body(second, free_neighbor_of(&scene, route[0])));
    scene.debug_set_relation("player", "police", Relation::Enemy);

    let shots = run_until_settled(&mut scene);

    let (lesser, greater) = if first < second {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(
        shots,
        vec![(lesser, walker), (greater, walker)],
        "два готовых реактора стреляют по возрастанию номера тела (порядок std::set): {shots:?}"
    );
}

/// Цена выстрела оружием В РУКАХ тела в ЕГО текущем режиме (`sub_537EF0` ≙
/// `kdgame::logic::shot::mp_cost`) — то, о чём спрашивает готовность `sub_528110`.
fn armed_mp_cost(scene: &GameScene, body: usize, tables: &ItemTables) -> i32 {
    let placement = scene.body(body);
    for (_slot, item) in placement
        .inventory
        .iter_group(kdgame::logic::death::Group::Hands)
    {
        if let Some(weapon) = item.weapon(tables) {
            // Поставки `snapshot_mps_factor`/`autoshot_mps_factor` не задают — значения образа.
            return kdgame::logic::shot::mp_cost(
                weapon,
                placement.fire_mode,
                &kdgame::logic::unit_inv::UnitInvExtra::IMAGE,
            );
        }
    }
    panic!("у тела #{body} нет оружия в руках");
}

/// {ДИЗ 0x5281C9..0x5281D8} `cmp eax(ОЗ), esi(цена режима); jge готов; call sub_5C3800; test al,al;
/// jnz готов` — НЕ ГОТОВ ровно когда `ОЗ < цены && sub_5C3800()==0` (бой); {ДИЗ 0x5C3800..0x5C380E}
/// `sub_5C3800` = «врагов НЕТ» (`setz` от байта `+16`, который пишет `sub_5C38F0` «есть враги»).
#[test]
fn a_combat_reactor_without_points_for_the_shot_never_opens_the_queue() {
    let Some(mut scene) = load() else {
        return;
    };
    let tables = tables();
    scene.debug_pin_combat_mode(Some(true));

    let (walker, reactor, detection_hex) = setup_walk_with_reactor(&mut scene, "troll");
    let cost = armed_mp_cost(&scene, reactor, &tables);
    scene.debug_set_current_mp(reactor, cost - 1);

    // Кадры вручную: наблюдаем, открывалась ли очередь ХОТЬ раз (сгоревшая очередь тоже
    // опустевает к концу — конечного `debug_walk_reaction()==None` мало).
    let mut queue_ever_open = false;
    let mut shots: Vec<(usize, usize)> = Vec::new();
    let mut ticks = 0usize;
    while (scene.is_moving() || scene.debug_walk_reaction().is_some()) && ticks < 20_000 {
        scene.debug_advance_movement(TICK);
        if scene.debug_walk_reaction().is_some() {
            queue_ever_open = true;
        }
        if let (Some(shooter), Some(ShootTarget::Body(target))) =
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
        ticks += 1;
    }

    assert!(
        !queue_ever_open,
        "в бою реактор без ОЗ не проходит готовность (sub_528110) — очередь не открывается"
    );
    assert!(shots.is_empty(), "выстрела нет: {shots:?}");
    assert!(
        scene.debug_walk_reaction().is_none(),
        "очереди нет и в конце прогонки"
    );
    assert_eq!(
        scene.body(walker).hex,
        detection_hex,
        "ходьба прервана обнаружением врага (KDR-83), но обстрела не случилось"
    );
}

/// п.12, зеркальная сторона: в бою РОВНО достаточных ОЗ хватает — выстрел происходит
/// (симптом «очередь сгорает молча») и биллит ОЗ до нуля (`sub_518DF0` с боевым гейтом).
#[test]
fn a_combat_reactor_with_exactly_enough_points_fires_and_pays() {
    let Some(mut scene) = load() else {
        return;
    };
    let tables = tables();
    scene.debug_pin_combat_mode(Some(true));

    let (walker, reactor, _detection_hex) = setup_walk_with_reactor(&mut scene, "troll");
    let cost = armed_mp_cost(&scene, reactor, &tables);
    scene.debug_set_current_mp(reactor, cost);

    let shots = run_until_settled(&mut scene);
    assert_eq!(
        shots,
        vec![(reactor, walker)],
        "ровно достаточных ОЗ хватает: реакционный выстрел происходит, {shots:?}"
    );
    assert_eq!(
        scene.body(reactor).current_mp,
        Some(0),
        "в бою выстрел списывает ОЗ до нуля (sub_518DF0)"
    );
}

/// п.12, вторая половина предиката: ВНЕ боя ОЗ не спрашиваются вовсе. Реактор с НУЛЁМ
/// очков вне боя проходит готовность (`sub_5C3800()!=0` в {ДИЗ 0x5281D8}) и СТРЕЛЯЕТ;
/// списания нет (гейт самого `sub_518DF0`). Порт раньше отказывал и жёг очередь.
#[test]
fn an_out_of_combat_reactor_fires_without_asking_points_at_all() {
    let Some(mut scene) = load() else {
        return;
    };
    scene.debug_pin_combat_mode(Some(false));

    let (walker, reactor, _detection_hex) = setup_walk_with_reactor(&mut scene, "troll");
    scene.debug_set_current_mp(reactor, 0);

    let shots = run_until_settled(&mut scene);
    assert_eq!(
        shots,
        vec![(reactor, walker)],
        "вне боя готовность ОЗ не спрашивает — выстрел происходит, {shots:?}"
    );
    assert_eq!(
        scene.body(reactor).current_mp,
        Some(0),
        "вне боя списания ОЗ нет (боевой гейт sub_518DF0)"
    );
}

/// Приёмка 4: смерть ходока в перехвате — движение завершено корректно:
/// активность закрыта (walk_end), очередь реакции опала, ничего не висит.
#[test]
fn a_walker_killed_by_the_reaction_ends_the_walk() {
    let Some(mut scene) = load() else {
        return;
    };
    scene.debug_pin_combat_mode(Some(true));

    // street_trader — 1 HP: любая пуля реактора смертельна.
    let (walker, reactor, detection_hex) = setup_walk_with_reactor(&mut scene, "street_trader");

    let shots = run_until_settled(&mut scene);

    assert_eq!(
        shots,
        vec![(reactor, walker)],
        "перехват состоялся: {shots:?}"
    );
    assert!(
        scene.is_gone(walker),
        "ходок убит реакционным выстрелом (HP = 1)"
    );
    assert!(!scene.is_moving(), "движение завершено смертью ходока");
    // Тело после смерти из реестра снято (fate CorpseState) — где стоял, говорит
    // трасса: и обрыв ходьбы, и walk_end сделаны на гексе обнаружения.
    let trace = scene.debug_drain_trace();
    assert!(
        trace.iter().any(|event| {
            event.kind == "walk_end"
                && event.actor == Some(walker)
                && event.data.contains(&format!("hex={detection_hex}"))
        }),
        "ходок стоит на гексе обнаружения, а не в конце маршрута: {trace:?}"
    );
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "walk_end" && event.actor == Some(walker)),
        "ходьба закрыта штатным walk_end, а не брошена: {trace:?}"
    );
    assert!(
        scene.debug_walk_reaction().is_none(),
        "со смертью ходока очередь реакции уничтожена вместе с активностью"
    );
}

/// Враг, открывшийся кадровому наблюдению ПОСЛЕ смены двери, не «известен» слепку следующей ходьбы:
/// ячейки строки обновляет шаг, а не дверь ({ВЫВ} `sub_5BFA80`), поэтому первый шаг флипает ячейку
/// и реактор стреляет. Без правки кадровая память `ever_seen` делала его «известным» и реакции не было.
#[test]
fn an_enemy_revealed_by_a_door_reacts_on_the_next_walk() {
    let Some(mut scene) = load() else {
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let walker = body_by_name(&scene, "troll");
    let reactor = body_by_name(&scene, "controller");
    scene.body_mut(walker).reaction = Some(1);
    scene.body_mut(reactor).reaction = Some(99);
    scene.body_mut(reactor).accuracy = Some(999.0);
    scene.debug_set_current_mp(reactor, 500);
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 200);
    let beside = free_neighbor_of(&scene, 4938);
    assert!(scene.debug_teleport_body(reactor, beside));
    scene.debug_set_relation("player", "police", Relation::Enemy);

    // Дверь открыли, кадр наблюдения увидел врага.
    scene.debug_mark_door_changed();
    scene.debug_observe_squad_sight();

    let target = farthest_reachable(&scene, 4938);
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk must start");
    let shots = run_until_settled(&mut scene);
    assert_eq!(
        shots,
        vec![(reactor, walker)],
        "реактор открывает огонь на первом шаге после двери: {shots:?}"
    );
}
