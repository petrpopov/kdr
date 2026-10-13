//! Бег снижает точность, долг восстанавливается началом хода. `DecAccuracyDrv` (`sub_5C05B0`)
//! создаётся `sub_5AD870` при человеке, бите слова `0x800` и беге (`GraphHuman+44 == 1`); слот 2
//! (`sub_5C0700`) считает ВХОДЫ В ГЕКСЫ (не метры, не секунды), слот 1 (`sub_5C0720`) на завершении
//! (`a3 == 0`) снимает `d = min(trunc((счётчик-1)*accuracy_fall_factor), эффективная_точность)`
//! через писателя канала `sub_518C80` и кладёт `d` в ДОЛГ `H[68]` (`sub_514120`). §2.2 — шаг 2
//! начала хода `sub_530710`: точность += `H[65] + min(лимит, H[68])`, долг гаснет восстановленной
//! частью (`H[65]` — голова очереди электрического урона, у порта пуста; трёхшаговые очереди здесь
//! не моделируются). {ДАН} PE: `accuracy_fall_factor` @0x703EF0 = 1.0f (тот же ключ
//! `unit_inv.txt`), лимит @0x703EF4 = 20. Штраф живёт в КАНАЛЕ, который читают и выстрел
//! (`unit_accuracy` = [`PopulationPlacement::effective_accuracy`]), и лист ([`hero_trait_values`])
//! — дельта меряется через `effective_accuracy`. Настоящее движение игрока (`debug_select` →
//! `debug_set_cursor_hex` → `debug_start_move` → `debug_advance_movement`; бег — публичный
//! `set_gait`, тот же `sub_545F70`) на реальной china_town.

use crate::common::game_dir;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::alignment::Relation;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::movepoints::Gait;
use kdgame::logic::path::PassField;
use kdgame::logic::turn::Side;

const TICK: Duration = Duration::from_millis(1000 / 30);

/// Шипнутый `Scripts/pol/unit_inv.txt`: `accuracy_fall_factor = 1` — тот же авторский
/// мускул, что PE-глобал `0x703EF0` = 1.0f. Если таблица когда-нибудь сменится, эта
/// арифметика обязана зашататься вместе с ней, а не молча притворяться зелёной.
const FALL_FACTOR: f32 = 1.0;

/// PE-глобал `0x703EF4` — лимит восстановления за ход (контракт §2.1/§2.2).
const RECOVERY_LIMIT: i32 = 20;

/// people.txt, строка `street_trader`: база канала точности.
const TRADER_ACCURACY: i32 = 60;

fn load_china_town() -> GameScene {
    // Тот же посев и те же опции, что у соседа logic_walk_interrupt: расстановка
    // повторяется, possess_any позволяет выбрать тело вне отряда.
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

/// Дальнейший достижимый гекс от `start` — цель максимальной длины.
fn farthest_reachable(scene: &GameScene, start: usize) -> usize {
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("china_town has a grid");
    let field = PassField::compute(sealed, start, |_| None);
    (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max()
        .map(|(_, hex)| hex)
        .expect("a non-empty grid has a reachable hex")
}

/// Сосед `start` на расстоянии ровно 1 — маршрут из одного входа.
fn neighbor_hex(scene: &GameScene, start: usize) -> usize {
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("china_town has a grid");
    let field = PassField::compute(sealed, start, |_| None);
    (0..sealed.hexes.len())
        .find(|&hex| field.distance(hex) == Some(1))
        .expect("a routable hex has a neighbor")
}

/// Ходок: уличный торговец — ЧЕЛОВЕК (`people.txt`: accuracy = 60, dexterity = 100),
/// как у соседа команда игрока, угол 4938, ОЗ с запасом; полиция нейтральна ВСЁ
/// тестовое время (ни прерываний по замеченному врагу, ни выстрелов по ходоку).
fn prepare_runner(scene: &mut GameScene) -> usize {
    let walker = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "street_trader")
        .map(|(number, _)| number)
        .expect("china_town places street_trader");
    scene.debug_set_relation("player", "police", Relation::Neutral);
    assert!(scene.debug_set_body_team(walker, 4));
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 5000);
    // Бой включён ради кольца хода (вне боя ход игрока не сдаётся — см. logic_turn_start);
    // ОЗ с запасом на каждый забег, списываются они только в бою.
    scene.debug_pin_combat_mode(Some(true));
    assert_eq!(
        scene.body(walker).run_accuracy_debt,
        0,
        "свежее тело без долга"
    );
    assert_eq!(
        scene.body(walker).effective_accuracy(),
        TRADER_ACCURACY as f32,
        "стартовый канал street_trader: база people.txt без бонусов и долга"
    );
    walker
}

/// Одна настоящая пробежка до `target`; возвращает построенный маршрут — его длина и есть
/// число реальных входов в гексы (счётчик слота 2 драйвера).
fn run_to(scene: &mut GameScene, walker: usize, target: usize) -> Vec<usize> {
    assert!(scene.debug_select(walker));
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    assert!(scene.is_moving(), "the walk must start");
    let route = scene.debug_active_route();
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 20_000 {
        scene.debug_advance_movement(TICK);
        ticks += 1;
    }
    assert!(
        !scene.is_moving(),
        "the walk must finish within {ticks} ticks"
    );
    assert_eq!(
        scene.body(walker).hex,
        target,
        "walk covered the WHOLE route, so entered hexes == route.len()"
    );
    route
}

/// `d = min(trunc((счётчик-1)*factor), эффективная_точность)` — буквально слот 1.
fn expected_fall(entered_hexes: usize, effective: i32) -> i32 {
    let raw = ((entered_hexes.max(1) - 1) as f32 * FALL_FACTOR).trunc() as i32;
    raw.min(effective).max(0)
}

/// Приёмка 1: настоящая пробежка gait Run на несколько гексов роняет канал точности ровно
/// на `trunc((входы-1)*factor)`; входы сверены с длиной настоящего маршрута (дошёл до
/// конца — вошёл в каждый гекс маршрута), и та же величина осела в долге H[68].
#[test]
fn a_completed_run_falls_by_trunc_of_entered_hexes_minus_one() {
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);

    let target = farthest_reachable(&scene, 4938);
    assert_eq!(
        scene.set_gait(walker, Gait::Run).expect("gait change").gait,
        Gait::Run,
        "режим бега включён тем же sub_545F70, каким его включает кнопка"
    );
    let route = run_to(&mut scene, walker, target);

    let entered = route.len();
    assert!(entered >= 2, "маршрут честной длины, got {entered}");
    let fall = expected_fall(entered, TRADER_ACCURACY);
    let after = scene.body(walker).effective_accuracy() as i32;
    let debt = scene.body(walker).run_accuracy_debt;
    eprintln!("AUDIT_RUN entered={entered} fall={fall} after={after} debt={debt}");
    assert_eq!(
        after,
        TRADER_ACCURACY - fall,
        "канал A[10] упал ровно на d слота 1 (sub_5C0720)"
    );
    assert_eq!(
        debt, fall,
        "и тот же d лёг в долг H[68] (sub_514120), пока ход не пришёл"
    );
    let trace = scene.debug_drain_trace();
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "run_accuracy_fall" && event.actor == Some(walker)),
        "слот 1 драйвера оставил след на завершении движения: {trace:?}"
    );
}

/// Приёмка 1, нижняя граница: пробег ОДНОГО гекса (`счётчик-1 = 0`) штрафа не даёт —
/// это счётчик вызовов драйвера, а не сам факт бега.
#[test]
fn a_single_hex_run_costs_nothing() {
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);
    scene.set_gait(walker, Gait::Run);

    let target = neighbor_hex(&scene, 4938);
    let route = run_to(&mut scene, walker, target);

    assert_eq!(route.len(), 1, "маршрут ровно в один вход, got {route:?}");
    assert_eq!(
        scene.body(walker).effective_accuracy(),
        TRADER_ACCURACY as f32,
        "d = min(trunc((1-1)*factor), точность) = 0"
    );
    assert_eq!(scene.body(walker).run_accuracy_debt, 0);
}

/// Приёмка 2: начало хода тела восстанавливает канал ровно на min(20, долг) — НЕ больше,
/// пока долг выше лимита; долг уменьшается ровно на восстановленную часть.
#[test]
fn the_turn_start_recovers_at_most_the_limit_and_debt_carries_the_rest() {
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);
    scene.set_gait(walker, Gait::Run);

    // Накопить долг ВЫШЕ лимита: пробежки без сдачи хода, между ними ОЗ обновляется швом.
    let mut debt_before = 0;
    for _ in 0..4 {
        scene.debug_set_current_mp(walker, 5000);
        let target = farthest_reachable(&scene, scene.body(walker).hex);
        run_to(&mut scene, walker, target);
        debt_before = scene.body(walker).run_accuracy_debt;
        if debt_before > RECOVERY_LIMIT {
            break;
        }
    }
    let low = scene.body(walker).effective_accuracy();
    assert!(
        debt_before > RECOVERY_LIMIT,
        "china_town должна дать маршрут длиннее лимита, debt={debt_before}"
    );

    assert!(
        cycle_to_player(&mut scene, 6000),
        "кольцо хода вернулось к игроку"
    );
    assert!(!scene.is_gone(walker), "ходок дожил до своего хода");
    let recovered = scene.body(walker).effective_accuracy() - low;
    let debt_after = scene.body(walker).run_accuracy_debt;
    eprintln!(
        "AUDIT_RECOVER debt_before={debt_before} recovered={recovered} debt_after={debt_after}"
    );
    assert_eq!(
        recovered as i32, RECOVERY_LIMIT,
        "шаг 2 §2.2: точность += min(лимит 20, H[68]) и НЕ больше"
    );
    assert_eq!(
        debt_after,
        debt_before - RECOVERY_LIMIT,
        "долг уменьшен ровно на восстановленную часть — остаток ПЕРЕХОДИТ"
    );
    let trace = scene.debug_drain_trace();
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "turn_accuracy_recover" && event.target == Some(walker)),
        "шаг 2 оставляет след в трассе начала хода: {trace:?}"
    );
}

/// Приёмка 3: несколько пробежек без ходов КОПЯТ долг; последующее восстановление
/// занимает несколько ходов ровно по ≤20 за ход, пока долг не иссякнет, и канал каждый
/// ход равен «база − текущий долг».
#[test]
fn several_runs_accumulate_the_debt_and_recovery_takes_several_turns() {
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);
    scene.set_gait(walker, Gait::Run);

    // Две пробежки подряд, обе до самого дальнего достижимого гекса. Второй штраф
    // зажат текущим (уже ослабленным) каналом — как и в оригинале.
    let mut effective = TRADER_ACCURACY;
    let mut falls: Vec<i32> = Vec::new();
    for _ in 0..2 {
        scene.debug_set_current_mp(walker, 5000);
        let target = farthest_reachable(&scene, scene.body(walker).hex);
        let route = run_to(&mut scene, walker, target);
        let fall = expected_fall(route.len(), effective);
        falls.push(fall);
        effective -= fall;
    }
    let accumulated = scene.body(walker).run_accuracy_debt;
    let dropped = scene.body(walker).effective_accuracy();
    eprintln!("AUDIT_ACCUM falls={falls:?} accumulated={accumulated} dropped={dropped}");
    assert_eq!(
        accumulated,
        falls.iter().sum::<i32>(),
        "две пробежки — долги сложились (sub_514120 суммирует)"
    );
    assert_eq!(
        dropped as i32,
        TRADER_ACCURACY - accumulated,
        "канал просел ровно на суммарный долг"
    );

    // Ход за ходом: каждый снимает ≤20, остаток переходит.
    let mut debt = accumulated;
    let mut accuracy = dropped as i32;
    let mut turns = 0;
    while debt > 0 {
        assert!(
            cycle_to_player(&mut scene, 6000),
            "кольцо хода вернулось к игроку (ход {turns})"
        );
        assert!(!scene.is_gone(walker), "ходок дожил до хода {turns}");
        let recovered = scene.body(walker).effective_accuracy() as i32 - accuracy;
        assert!(
            (1..=RECOVERY_LIMIT).contains(&recovered),
            "ход снимает ровно ≤20 (восстановлено {recovered} на ходу {turns})"
        );
        debt = scene.body(walker).run_accuracy_debt;
        accuracy = scene.body(walker).effective_accuracy() as i32;
        assert_eq!(accuracy, TRADER_ACCURACY - debt, "канал = база − долг");
        turns += 1;
        assert!(turns <= 4, "долг {accumulated} обязан иссякнуть за ≤4 хода");
    }
    assert_eq!(
        scene.body(walker).effective_accuracy(),
        TRADER_ACCURACY as f32,
        "после полного восстановления канал вернулся к базе"
    );
}

/// Приёмка 4: включённый режим бега БЕЗ движения точность не трогает — штраф живёт на
/// завершении движения, а не на кнопке (переключение gait туда-обратно — тоже не штраф).
#[test]
fn run_mode_without_movement_leaves_the_channel_alone() {
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);
    let before = scene.body(walker).effective_accuracy();

    // «Кнопка бега»: тот же sub_545F70, что и в игре.
    assert_eq!(
        scene.set_gait(walker, Gait::Run).expect("gait").gait,
        Gait::Run
    );
    // Тело стоит; кадры идут (движения нет — advance-шов ничего не делает).
    for _ in 0..60 {
        scene.debug_advance_movement(TICK);
    }
    // Переключить туда-обратно — тоже ничего.
    scene.set_gait(walker, Gait::Walk);
    scene.set_gait(walker, Gait::Run);

    assert_eq!(
        scene.body(walker).effective_accuracy(),
        before,
        "включённый бег без завершённого движения штрафа не даёт"
    );
    assert_eq!(scene.body(walker).run_accuracy_debt, 0, "долг не завёлся");
    let trace = scene.debug_drain_trace();
    assert!(
        !trace.iter().any(|event| event.kind == "run_accuracy_fall"),
        "слот 1 не срабатывает без движения: {trace:?}"
    );
}

/// Приёмка 5: тот же дальний маршрут ШАГРОМ (gait Walk) точность не трогает — декоратор
/// заводится только при режиме бега (`GraphHuman+44 == 1`).
#[test]
fn walking_the_same_route_costs_no_accuracy() {
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);
    scene.set_gait(walker, Gait::Walk);
    assert_eq!(scene.body(walker).gait, Gait::Walk, "шагом");

    let target = farthest_reachable(&scene, 4938);
    let route = run_to(&mut scene, walker, target);
    assert!(
        route.len() >= 2,
        "маршрут честной длины, got {}",
        route.len()
    );

    assert_eq!(
        scene.body(walker).effective_accuracy(),
        TRADER_ACCURACY as f32,
        "ходьба штрафа не даёт вовсе"
    );
    assert_eq!(scene.body(walker).run_accuracy_debt, 0);
    let trace = scene.debug_drain_trace();
    assert!(
        !trace
            .iter()
            .any(|event| event.kind == "run_accuracy_fall" && event.actor == Some(walker)),
        "драйвер не заводится на шаги: {trace:?}"
    );
}

/// Вне боя пробежка точность не трогает: писатель канала `sub_518C80` пишет только в бою
/// (`{ПСК 0x518C80}`: `sub_5C3800() == 0`, `sub_5C3800` — «боя нет»). Замечание владельца на 1.8:
/// порт копил долг и вне боя, а вне боя ход не сдаётся и долг не возвращался — после нескольких
/// пробежек по мирной карте лист показывал точность 0, выстрел шёл с нулевой точностью.
#[test]
fn running_outside_combat_costs_no_accuracy() {
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);
    scene.debug_pin_combat_mode(Some(false));
    assert!(!scene.combat_mode(), "бой выключен");
    scene.set_gait(walker, Gait::Run);
    assert_eq!(scene.body(walker).gait, Gait::Run, "бегом");

    // Две дальние пробежки туда и обратно: в бою каждая съела бы всю точность.
    let target = farthest_reachable(&scene, 4938);
    let route = run_to(&mut scene, walker, target);
    assert!(
        expected_fall(route.len(), TRADER_ACCURACY) > 0,
        "в бою этот маршрут штрафовал бы, got {} входов",
        route.len()
    );
    scene.debug_set_current_mp(walker, 5000);
    run_to(&mut scene, walker, 4938);

    assert_eq!(
        scene.body(walker).run_accuracy_debt,
        0,
        "долг вне боя не завёлся"
    );
    assert_eq!(
        scene.body(walker).effective_accuracy(),
        TRADER_ACCURACY as f32,
        "канал выстрела не тронут"
    );
    assert_eq!(
        kdgame::level::scene::hero_trait_values(scene.body(walker))[3],
        Some(TRADER_ACCURACY),
        "лист персонажа показывает полную точность"
    );
}

// ----- кольцо хода (те же хелперы, что у logic_turn_start / parity_implants) -----

fn run_frames(scene: &mut GameScene, frames: usize) {
    use skin_ui::audio::SilentPlayer;
    use skin_ui::scene::{GpuScene, SceneCtx};
    use skin_ui::text::{TextRenderer, BUNDLED_FONT};
    // Разбор шрифта дорог (~60 мс); на кадр его не создаём, а держим один на поток.
    thread_local! {
        static TEXT: TextRenderer = TextRenderer::from_bytes(BUNDLED_FONT);
    }
    let sound = SilentPlayer;
    TEXT.with(|text| {
        for _ in 0..frames {
            let mut ctx = SceneCtx {
                sound: &sound,
                text,
                present: None,
            };
            scene.tick(Duration::from_millis(50), &mut ctx);
        }
    });
}

fn tick_until_side(scene: &mut GameScene, side: Side, max_frames: usize) -> bool {
    for _ in 0..max_frames {
        if scene.current_turn_side() == Some(side) {
            return true;
        }
        // Скриптовые цепочки карты (china_town встречает триггером `job_join_call` на втором ходу)
        // ждут клавиши и держат кольцо.
        scene.debug_dismiss_line();
        run_frames(scene, 1);
    }
    scene.current_turn_side() == Some(side)
}

/// Сдать ход и дождаться начала хода игрока: к моменту возврата `begin_side_turn(Player)`
/// уже отработал по всем телам игрока, включая шаг 2 (восстановление точности).
fn cycle_to_player(scene: &mut GameScene, max_frames: usize) -> bool {
    scene.debug_end_turn();
    tick_until_side(scene, Side::Player, max_frames)
}

/// YOLO `port.yolo.run_accuracy_penalty`: та же настоящая пробежка с ползунком `percent`; возвращает (входы маршрута, долг после пробежки, действующая точность).
fn run_with_penalty(percent: Option<i64>) -> (usize, i32, i32) {
    kdgame::logic::accuracy::set_thread_run_penalty(percent);
    let mut scene = load_china_town();
    let walker = prepare_runner(&mut scene);
    // Короткая пробежка (8 клеток): долгий маршрут через всю карту дольше и не нужен для проверки множителя.
    let target = {
        let sealed: &SealedGrid = scene.debug_sealed_grid().expect("china_town has a grid");
        let field = PassField::compute(sealed, 4938, |_| None);
        (0..sealed.hexes.len())
            .find(|&hex| field.distance(hex) == Some(8))
            .expect("a hex 8 steps away")
    };
    scene.set_gait(walker, Gait::Run);
    let route = run_to(&mut scene, walker, target);
    kdgame::logic::accuracy::set_thread_run_penalty(None);
    let placement = scene.body(walker);
    (
        route.len(),
        placement.run_accuracy_debt,
        placement.effective_accuracy() as i32,
    )
}

/// Ползунок штрафа за бег: 100 % — ровно как без него (формула `sub_5C0720`), 0 % — бег точность не сбивает, 200 % — вдвое (с потолком в действующую точность).
#[test]
fn the_yolo_run_penalty_slider_scales_the_real_run() {
    let (entered, debt_original, after_original) = run_with_penalty(None);
    assert!(entered >= 3, "маршрут честной длины, got {entered}");
    let fall = expected_fall(entered, TRADER_ACCURACY);
    assert!(fall > 0, "пробежка без множителя штрафует");
    assert_eq!(debt_original, fall);
    assert_eq!(after_original, TRADER_ACCURACY - fall);

    let (entered_100, debt_100, after_100) = run_with_penalty(Some(100));
    assert_eq!(entered_100, entered, "тот же маршрут");
    assert_eq!(
        (debt_100, after_100),
        (debt_original, after_original),
        "100 % — как в оригинале"
    );

    let (_, debt_0, after_0) = run_with_penalty(Some(0));
    assert_eq!(debt_0, 0, "0 % — бег не сбивает точность");
    assert_eq!(after_0, TRADER_ACCURACY);

    let (_, debt_200, after_200) = run_with_penalty(Some(200));
    let doubled = (2 * fall).min(TRADER_ACCURACY);
    assert_eq!(debt_200, doubled, "200 % — штраф вдвое");
    assert_eq!(after_200, TRADER_ACCURACY - doubled);
}
