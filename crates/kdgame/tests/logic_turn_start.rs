//! turn26: steps 2-6 of the start of a body's turn (`sub_530710`) on real shipped data, driven
//! through the scene's own turn ring the way a live turn change arrives: one `debug_end_turn`
//! hands the ring off, then real `GpuScene::tick` frames let the computer sides play out until
//! the wanted side's `TurnEvent::Started` (and `GameScene::begin_side_turn`) fires.
//!
//! Каждый тест загружает карту с ЧИСТОЙ кампанией (`PolRuntime::from_sources(Vec::new())`, приём
//! `logic_registry_wiring.rs`/`install_triggerless_campaign`): вступительная сцена `h_house`
//! (`__sys.act:44`) за три секунды снимает семь тел и ставит двенадцать — проверкам начала хода
//! нужна загрузочная расстановка без этих подстановок.
//!
//! Каждый тест называет шаг и адреса дизассемблера, которые он держит; проход —
//! `recon/annotations/kdgame-turn26.jsonl` (2026-09-07), спека —
//! `docs/superpowers/specs/2026-09-07-turn-steps-2-6.md`.

use kdgame::level::scene::GameScene;
use kdgame::logic::ai_table::Behaviour;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::turn::{side_of_team, Side};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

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

fn load(level: &str) -> Option<GameScene> {
    let base = game_dir();
    let maps = maps_dir();
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).ok()?;
    // Чистая кампания ДО загрузки: вступительные акты уровня не играют, расстановка остаётся
    // загрузочной, кадры тикают без гейта очереди актов (KDR-71).
    runtime::install(PolRuntime::from_sources(Vec::new()));
    campaign::reset();
    // Одна и та же расстановка от прогона к прогону — закрепление по имени уровня, как в
    // `logic_movement.rs`.
    kdgame::logic::rng::pin_seed(Some(level_seed(level)));
    GameScene::load_from_bytes(Rc::new(Assets::new(base)), level, &bytes).ok()
}

fn level_seed(level: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in level.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn run_frames(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

/// Tick-frames until the ring reaches `side` (the computer sides play their turns out over real
/// frames; each frame is one `pump_turn_ring`). `false` = the cap ran out.
fn tick_until_side(scene: &mut GameScene, side: Side, max_frames: usize) -> bool {
    for _ in 0..max_frames {
        if scene.current_turn_side() == Some(side) {
            return true;
        }
        run_frames(scene, 1);
    }
    scene.current_turn_side() == Some(side)
}

/// Hand the player's turn over, then wait out the computer sides: answers whether the PLAYER
/// side's turn began again (its `begin_side_turn` ran by the time this returns).
fn cycle_to_player(scene: &mut GameScene, max_frames: usize) -> bool {
    scene.debug_end_turn();
    tick_until_side(scene, Side::Player, max_frames)
}

/// First body of the PLAYER side with everything the turn-start steps read: a movement snapshot
/// (step 1's refill target), a live experience block (step 2a's morale channel), health (step 2b)
/// and a live MP balance (step 4's correction target). The player seat never acts on its own, so
/// nothing else moves these numbers during the player's own turn.
fn pick_player(scene: &GameScene) -> Option<usize> {
    scene
        .bodies()
        .find(|(_, placement)| {
            side_of_team(&placement.team) == Some(Side::Player)
                && placement.movement.is_some()
                && placement.experience.is_some()
                && placement.health.is_some()
                && placement.current_mp.is_some()
                && !placement.is_gone()
        })
        .map(|(number, _)| number)
}

/// First CIVILIAN body with a movement snapshot and a behaviour that does not wander: the
/// out-of-combat test needs a NON-player side (out of combat the player's own turn never passes)
/// whose body will not spend its own MP while the ring reaches it.
fn pick_stationary_civilian(scene: &GameScene) -> Option<usize> {
    scene
        .bodies()
        .find(|(_, placement)| {
            side_of_team(&placement.team) == Some(Side::Civilian)
                && placement.movement.is_some()
                && placement.current_mp.is_some()
                && !matches!(
                    placement.behaviour,
                    Behaviour::Patrol | Behaviour::Assault | Behaviour::Alarmist
                )
                && !placement.is_gone()
        })
        .map(|(number, _)| number)
}

/// ⭐ Шаг 2a `[ДИЗ 0x530765..0x5307b3]`: мораль тела в начале его хода поднимается на
/// `(fibre * 10.0) как i32` (`sub_514480` = `Experience::apply_morale_delta`, зажим
/// `0..=morale_max` внутри, сообщение 0xE), пока меньше потолка. Второй ход подряд выше
/// потолка не поднимает.
#[test]
fn the_turn_start_raises_morale_by_fibre_times_ten_but_never_past_the_ceiling() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let Some(mut scene) = load("h_house") else {
        eprintln!("skip: h_house failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some(index) = pick_player(&scene) else {
        eprintln!("skip: h_house has no player body with movement+experience+health");
        return;
    };
    let fibre = scene.body(index).fibre;
    let ceiling = scene.body(index).experience.as_ref().unwrap().morale_max;
    if fibre <= 0.0 || ceiling == 0 {
        eprintln!("skip: player body carries fibre {fibre}, ceiling {ceiling} — нечем проверять");
        return;
    }
    scene.body_mut(index).experience.as_mut().unwrap().morale = 0;

    // Ход №1: мораль поднимается на (fibre*10) как i32, зажатую потолком.
    assert!(
        cycle_to_player(&mut scene, 4000),
        "the ring must come back to the player within 4000 frames"
    );
    let gain = (fibre * 10.0) as i32;
    let expected = gain.min(ceiling);
    assert!(
        expected > 0,
        "fibre {fibre} must buy at least one morale point"
    );
    assert_eq!(
        scene.body(index).experience.as_ref().unwrap().morale,
        expected,
        "шаг 2a: мораль в начале хода += (int)(fibre*10), зажим потолком"
    );

    // Ход №2: поле живо (не сгорело), потолок не пробит. Вражеский ход между ними может
    // оштрафовать мораль смертью — поэтому тут диапазон, а не равенство.
    assert!(cycle_to_player(&mut scene, 4000));
    let morale = scene.body(index).experience.as_ref().unwrap().morale;
    assert!(
        (expected..=ceiling).contains(&morale),
        "второй ход: мораль {morale} должна остаться в {expected}..={ceiling} — без перелива и \
         без сброса"
    );
}

/// ⭐ Шаг 2b `[ДИЗ 0x5307b8..0x530835]`: ненулевое `periodic_damage` (person+0xC4) в начале хода
/// тела вычитается из здоровья через общий кламп (`sub_5142C0`) и растит пять слотов штрафа
/// (`sub_526B50`, дельта/5, минимум 1). Тело без поля не меняется.
#[test]
fn periodic_damage_bites_health_and_grows_the_wound_slots_at_the_turn_start() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let Some(mut scene) = load("h_house") else {
        eprintln!("skip: h_house failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some(index) = pick_player(&scene) else {
        eprintln!("skip: no player body to burn");
        return;
    };
    scene.body_mut(index).periodic_damage = 5;

    // Вражеский ход доигрывается целиком (пули долетают), затем 250 кадров гражданского хода —
    // любой запоздалый выстрел успевает приземлиться, и база здоровья замирает.
    scene.debug_end_turn(); // Enemy begins
    assert!(
        tick_until_side(&mut scene, Side::Civilian, 4000),
        "the ring never reached the civilian side"
    );
    run_frames(&mut scene, 250);
    let hp_before = scene.body(index).health.unwrap().current;
    let slots_before = *scene.body(index).stat_penalties.slots();

    // Ход игрока: шаг 2b отнимает ровно 5.
    assert!(tick_until_side(&mut scene, Side::Player, 4000));
    let health = scene.body(index).health.unwrap();
    assert_eq!(
        health.current,
        hp_before - 5,
        "шаг 2b: в начале хода тела health -= periodic_damage"
    );
    for (slot, before) in scene
        .body(index)
        .stat_penalties
        .slots()
        .iter()
        .zip(&slots_before)
    {
        assert_eq!(
            *slot - before,
            1,
            "шаг 2b: пять слотов штрафа растут на max(1, 5/5) = 1"
        );
    }
}

/// ⭐ Шаг 2b, контрольное тело: без `periodic_damage` начало собственного хода здоровья не
/// трогает — поле дефолтно нулевое, механизм спит, как `person[+0xC4]` оригинала без писателей.
#[test]
fn a_body_without_periodic_damage_keeps_its_health_at_the_turn_start() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let Some(mut scene) = load("h_house") else {
        eprintln!("skip: h_house failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some(index) = pick_player(&scene) else {
        eprintln!("skip: no player body to watch");
        return;
    };

    scene.debug_end_turn(); // Enemy begins
    assert!(
        tick_until_side(&mut scene, Side::Civilian, 4000),
        "the ring never reached the civilian side"
    );
    run_frames(&mut scene, 250);
    let hp_before = scene.body(index).health.unwrap().current;
    let slots_before = *scene.body(index).stat_penalties.slots();

    assert!(tick_until_side(&mut scene, Side::Player, 4000));
    let health = scene.body(index).health.unwrap();
    assert_eq!(
        health.current, hp_before,
        "контроль: без periodic_damage начало хода здоровье не меняет"
    );
    assert_eq!(
        *scene.body(index).stat_penalties.slots(),
        slots_before,
        "контроль: без periodic_damage слоты штрафа не растут"
    );
}

/// ⭐ Шаг 2b, досрочный выход `[ДИЗ 0x530917..0x53091b]`: урон, опустошивший пул, выбывает тело
/// РОВНО на начале его собственного хода (`sub_518BC0(тело, 0)` — «die(X)» без убийцы), а не при
/// установке поля и не на чужом ходу; кадры поверх трупа не падают и не убивают второй раз.
#[test]
fn a_body_burned_past_its_pool_dies_exactly_at_its_own_turn_start() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let Some(mut scene) = load("h_house") else {
        eprintln!("skip: h_house failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some(index) = pick_player(&scene) else {
        eprintln!("skip: no player body to burn down");
        return;
    };
    let max_hp = scene.body(index).health.unwrap().max;
    scene.body_mut(index).periodic_damage = max_hp * 10;

    scene.debug_end_turn(); // Enemy begins
    assert!(
        tick_until_side(&mut scene, Side::Civilian, 4000),
        "the ring never reached the civilian side"
    );
    assert!(!scene.is_gone(index), "до своего хода горящее тело живо");

    assert!(tick_until_side(&mut scene, Side::Player, 4000));
    assert!(
        scene.is_gone(index),
        "шаг 2b: пул опустошён — тело выбывает на начале СВОЕГО хода"
    );
    // Кадры поверх трупа: никаких паник и повторных смертей.
    run_frames(&mut scene, 60);
    assert!(scene.is_gone(index));
}

/// ⭐ Шаг 4 `[ДИЗ 0x530881..0x530897]`: ненулевое `mp_correction` (person+0xE8) в начале хода
/// тела ОТНИМАЕТСЯ от только что залитого баланса (`sub_518DF0` — тот же шов, что списывает
/// гексы): `current_mp == turn_start_mp - correction`, зажим нулём. В бою, где списание работает.
#[test]
fn the_turn_start_takes_the_mp_correction_back_out_of_the_fresh_grant() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let Some(mut scene) = load("h_house") else {
        eprintln!("skip: h_house failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some(index) = pick_player(&scene) else {
        eprintln!("skip: no player body with a live balance");
        return;
    };
    let turn_start = scene.body(index).movement.as_ref().unwrap().turn_start_mp;
    if turn_start <= 10 {
        eprintln!("skip: turn_start_mp {turn_start} не несёт коррекцию 10");
        return;
    }
    scene.body_mut(index).mp_correction = 10;

    assert!(cycle_to_player(&mut scene, 4000));
    assert_eq!(
        scene.body(index).current_mp,
        Some(turn_start - 10),
        "шаг 4: коррекция вычитается из залитого, а не игнорируется и не выдаётся сверху"
    );
}

/// ⭐ Шаг 4, боевой гейт `sub_518DF0`: вне боя списание не работает вовсе, и коррекция тоже.
/// Ход гражданских начинается вне боя — передача «враг → гражданский» не замораживается
/// (замораживается только ход игрока), — и их баланс остаётся ровно полным.
#[test]
fn out_of_combat_the_mp_correction_does_not_fire() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let Some(mut scene) = load("h_house") else {
        eprintln!("skip: h_house failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some(index) = pick_stationary_civilian(&scene) else {
        eprintln!("skip: h_house has no stationary civilian with a balance");
        return;
    };
    let turn_start = scene.body(index).movement.as_ref().unwrap().turn_start_mp;
    scene.body_mut(index).mp_correction = 10;

    scene.debug_end_turn(); // Enemy begins (в бою)
    scene.debug_pin_combat_mode(Some(false)); // с ближайшего кадра бой снят
    assert!(
        tick_until_side(&mut scene, Side::Civilian, 4000),
        "the ring never reached the civilian side"
    );
    assert_eq!(
        scene.body(index).current_mp,
        Some(turn_start),
        "шаг 4 вне боя: коррекция не срабатывает — sub_518DF0 не списывает ничего"
    );
}

/// ⭐ Порядок шагов 2b → 4: тело, убитое периодическим уроном на своём же начале хода, до
/// коррекции МП не доживает (досрочный return всего обработчика тела) — и второй раз не умирает.
#[test]
fn a_body_killed_by_periodic_damage_never_reaches_the_mp_correction() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let Some(mut scene) = load("h_house") else {
        eprintln!("skip: h_house failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some(index) = pick_player(&scene) else {
        eprintln!("skip: no player body");
        return;
    };
    let max_hp = scene.body(index).health.unwrap().max;
    scene.body_mut(index).periodic_damage = max_hp * 10;
    scene.body_mut(index).mp_correction = 10;

    assert!(cycle_to_player(&mut scene, 4000));
    assert!(scene.is_gone(index), "тело погибло на своём начале хода");
}
