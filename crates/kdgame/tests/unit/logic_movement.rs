//! B corpus gate: on several real shipped maps, pick a real placed body, route it to a real,
//! genuinely reachable far hex, and run `logic::movement`'s own [`MovingBody`] to completion
//! through `GameScene`'s real click-to-move path (`GameScene::debug_start_move`/
//! `debug_advance_movement` -- the SAME code `CursorManager::Move` drives, not a re-implementation
//! of it). Mirrors `logic_movepoints.rs`'s own style: `KDR_GAME_DIR` override, silent skip when the
//! corpus is not mounted.
//!
//! CPU-only throughout -- `GameScene::load_from_bytes` never touches a GPU (`level/scene.rs`'s own
//! doc), and neither does anything `logic::movement`/`logic::path` do.

use crate::common::{corpus_available, game_dir, maps_dir};
use kdgame::level::scene::GameScene;
use kdgame::logic::alignment::Relation;
use kdgame::logic::doors::{write_edges, Doors};
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::movement::{step_turn, walking_speed};
use kdgame::logic::movepoints::{self, Gait, Stance as MoveStance};
use kdgame::logic::path::PassField;
use kdgame::logic::spawn::Section;
use kdgame::logic::turn::side_of_team;
use kdgame::model::pose::{Clip, DEFAULT_ANISPEED};
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::clip_logical_path;
use kdgame::model::species::{Action, Species, Stance, WeaponClass};
use kdgame::shell::Assets;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Duration;

fn load(level: &str) -> Option<GameScene> {
    let base = game_dir();
    let maps = maps_dir();
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).ok()?;
    let assets = Rc::new(Assets::new(base));
    // Живая игра сеет генератор расстановки часами, как движок
    // (`kdgame::logic::rng`), то есть каждый запуск ставит тела иначе. Проверке, которая ведёт
    // бойца по КОНКРЕТНОЙ карте, нужна одна и та же раскладка — закрепляем её по имени уровня.
    kdgame::logic::rng::pin_seed(Some(level_seed(level)));
    GameScene::load_from_bytes(assets, level, &bytes).ok()
}

/// Стабильное зерно на имя уровня — FNV-1a, как и прежний `level_population_seed` сцены. Число
/// значения не имеет, важно только, что оно одно и то же от прогона к прогону.
fn level_seed(level: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in level.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Runs one map's own walk-to-completion: selects the first `team == player` `Section::People`
/// body with both a movement snapshot and a measured walk speed, routes it to the farthest hex
/// [`PassField::path_to`] can actually reach from its own hex, drives the walk through
/// `GameScene`'s real click-to-move path, and reports the numbers. `None` when this particular map
/// has no such body at all (some maps place no player-team person, or none with a resolvable Walk
/// clip) -- not a failure, just nothing this map can exercise.
fn run_one_map(level: &str) -> Option<(String, usize, u32, i32)> {
    let mut scene = load(level)?;
    // Обзор нейтрален (см. `neutralize_enemy_review`) — маршрут обязан доиграться,
    // а не оборваться на вскрывшемся патруле.
    neutralize_enemy_review(&mut scene);
    let grid = scene.debug_grid()?.clone();
    let sealed = scene.debug_sealed_grid()?.clone();

    let (start_index, start_hex) = scene
        .bodies()
        .find(|(_, placement)| {
            // Not restricted to `team == PLAYER_TEAM`: `set_possess_any(true)` below already lets
            // any body be selected, and most of the shipped maps place no player-team person at
            // all when loaded WITHOUT an incoming squad (`GameScene::squad`'s own doc) -- this
            // test wants to exercise the movement MECHANIC on whichever body a given map actually
            // offers one for, not specifically a player-controlled one.
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, placement)| (index, placement.hex))?;

    // The farthest hex this body's own field can reach -- a real, genuinely reachable target
    // (unlike an arbitrary other body's hex, which might sit behind a wall/door this map's data
    // seals off). Computed on `GameScene::debug_sealed_grid`, i.e. the very table the scene's own
    // `start_move_to_cursor` reads, and NOT on a fresh `SealedGrid::seal(debug_grid())` -- see
    // `the_target_a_test_picks_must_come_from_the_scenes_own_grid_not_a_re_seal` for the 2168-vs-46
    // measurement that says why those two grids are not the same grid.
    //
    // С ЗАНЯТОСТЬЮ, как поле самого мовера (`start_move_to_cursor` строит волну через
    // `walker_occupancy`). На густонаселённой карте (`bar`, 37 тел) голое поле зовёт дальше всего
    // гекс, чей ЕДИНСТВЕННЫ подход занят стоящим телом, и стартер честно отказывает («unreachable»)
    // -- ассерт-хелпер ниже называет это дефектом мовера, которым он не является. Пешеходу
    // (`rings == 0`) достаточно центров чужих гексов; свой гекс ходок себя не блокирует.
    let occupied: BTreeSet<usize> = scene
        .bodies()
        .map(|(_, placement)| placement.hex)
        .filter(|&hex| hex != start_hex)
        .collect();
    let field = PassField::compute(&sealed, start_hex, |hex| {
        occupied.contains(&hex).then_some(hex as u32)
    });
    let target_hex = (0..grid.hexes.len())
        .filter_map(|index| field.distance(index).map(|distance| (distance, index)))
        .max_by_key(|&(distance, index)| (distance, index))
        .map(|(_, index)| index)?;
    if target_hex == start_hex {
        return None;
    }

    scene.set_possess_any(true);
    assert!(
        scene.debug_select_by_hex(start_hex),
        "{level}: selecting the body this test just found on hex {start_hex} must succeed"
    );
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    // Bounded iteration count: a real walk across even the largest shipped map finishes in well
    // under this many 1/30s ticks (a few real seconds of simulated time at any plausible speed).
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(
        !scene.is_moving(),
        "{level}: body #{start_index} never finished walking within {ticks} ticks"
    );

    let final_placement = scene.body(start_index);
    let expected_center = grid.hexes[final_placement.hex].center;
    let distance = (final_placement.position[0] - expected_center[0]).powi(2)
        + (final_placement.position[1] - expected_center[1]).powi(2)
        + (final_placement.position[2] - expected_center[2]).powi(2);
    assert!(
        distance.sqrt() < 1.0e-3,
        "{level}: the body must end EXACTLY on its final hex's own centre, off by {}",
        distance.sqrt()
    );

    let mp_per_hex = final_placement.movement.as_ref().unwrap().mp_per_hex;
    Some((level.to_owned(), ticks, target_hex as u32, mp_per_hex))
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn several_real_maps_walk_a_squad_member_to_completion_with_no_panics() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let maps = ["h_house", "science", "bar", "police_dept", "radar"];
    let mut exercised = 0usize;
    for level in maps {
        match run_one_map(level) {
            Some((level, ticks, target_hex, mp_per_hex)) => {
                exercised += 1;
                eprintln!(
                    "{level}: walked to hex {target_hex} in {ticks} ticks ({:.2}s simulated), \
                     mp_per_hex={mp_per_hex}",
                    ticks as f32 / 30.0
                );
            }
            None => {
                eprintln!("{level}: nothing to exercise on this map (no eligible body, or start == target)");
            }
        }
    }
    assert!(
        exercised >= 3,
        "expected at least 3 of {} maps to exercise a real walk, got {exercised}",
        maps.len()
    );
}

/// Corpus gate, the live MP balance on REAL data: a real body on a real map, sent along a real
/// route longer than it can afford, must stop after exactly `floor(MP / price)` hexes and keep
/// `MP mod price` in its own `PopulationPlacement::current_mp` -- the remainder the original leaves
/// for a turn or a `use` (`sub_5BBA40`'s own consequence (2)).
///
/// Combat mode is PINNED on (`debug_pin_combat_mode`): on most shipped maps loaded headless the
/// player's side sees no enemy at all, and `sub_518DF0`'s own gate would then correctly deduct
/// nothing -- which is a different behaviour, covered by its own test below.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_real_body_spends_its_live_mp_hex_by_hex_and_keeps_the_remainder() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let maps = ["h_house", "science", "bar", "police_dept", "radar"];
    let mut exercised = 0usize;
    for level in maps {
        let Some(mut scene) = load(level) else {
            continue;
        };
        scene.debug_pin_combat_mode(Some(true));
        let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_route(&scene) else {
            eprintln!("{level}: no eligible body/route");
            continue;
        };
        let placement = scene.body(index);
        let price = placement.movement.as_ref().unwrap().mp_per_hex;
        let start_mp = placement
            .current_mp
            .expect("a body with a movement snapshot always carries a live balance");
        assert_eq!(
            start_mp,
            placement.movement.as_ref().unwrap().turn_start_mp,
            "{level}: a freshly loaded body starts its turn on a full turn's worth"
        );
        let overloaded = placement.movement.as_ref().unwrap().overloaded;
        let affordable = kdgame::logic::movepoints::hex_budget(start_mp, price, overloaded);
        if affordable == 0 || route_hexes == 0 {
            eprintln!(
                "{level}: body #{index} cannot afford a single hex ({start_mp} MP / {price})"
            );
            continue;
        }

        scene.set_possess_any(true);
        assert!(scene.debug_select_by_hex(start_hex));
        scene.debug_set_cursor_hex(Some(target_hex));
        scene.debug_start_move();
        assert_started_moving(&scene, level, start_hex, target_hex);
        let tick = Duration::from_secs_f32(1.0 / 30.0);
        let mut ticks = 0usize;
        while scene.is_moving() && ticks < 100_000 {
            scene.debug_advance_movement(tick);
            ticks += 1;
        }
        assert!(!scene.is_moving(), "{level}: the walk must finish");

        let remaining = scene
            .body(index)
            .current_mp
            .expect("the live balance must survive the walk");
        let walked = u32::try_from((start_mp - remaining) / price).unwrap();
        let expected_hexes = affordable.min(route_hexes);
        eprintln!(
            "{level}: body #{index} {start_mp} MP at {price} MP/hex over a {route_hexes}-hex route: \
             walked {walked}, {remaining} MP left"
        );
        assert_eq!(
            walked, expected_hexes,
            "{level}: a body must walk exactly floor(MP / price) hexes of a route it cannot afford"
        );
        if route_hexes >= affordable {
            assert_eq!(
                remaining,
                start_mp % price,
                "{level}: the leftover MP mod price must NOT be burned"
            );
        }
        exercised += 1;
    }
    assert!(
        exercised >= 3,
        "expected at least 3 maps to exercise a real MP spend, got {exercised}"
    );
}

/// The other side of `sub_518DF0`'s gate on real data: out of combat NOTHING is deducted, so the
/// same body walks the WHOLE route (however long) and ends the walk on the balance it started with.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn out_of_combat_a_real_body_walks_the_whole_route_without_spending_a_point() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(false));
    let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let placement = scene.body(index);
    let price = placement.movement.as_ref().unwrap().mp_per_hex;
    let start_mp = placement.current_mp.unwrap();
    assert!(
        route_hexes
            > kdgame::logic::movepoints::hex_budget(
                start_mp,
                price,
                placement.movement.as_ref().unwrap().overloaded,
            ),
        "{level}: this test is only meaningful on a route the body could NOT afford in combat \
         ({route_hexes} hexes, {start_mp} MP at {price}/hex)"
    );

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(!scene.is_moving());
    assert_eq!(
        scene.body(index).current_mp,
        Some(start_mp),
        "out of combat sub_518DF0 deducts nothing at all"
    );
    assert_eq!(
        scene.body(index).hex,
        target_hex,
        "out of combat StepLimitDrv never refuses, so the whole route is walked"
    );
}

/// P1-19, straight from a live run: the player ordered a walk, the body had covered about five
/// hexes with the clip still playing, and a SECOND click **teleported it back to where the first
/// order had started**, walked the route again, and charged for it again -- every click, forever,
/// because it never arrived.
///
/// Both halves came from one missing gate. `start_move_to_cursor` read `placement.hex`, which is
/// only committed when a walk ENDS, so a mid-walk order routed from the stale start hex and
/// replaced the mover.
///
/// **The original never reads player input at all while an ordered activity is in flight.**
/// `sub_569F30` (`GameFormImp::tick`, slot 2 of vtable `0x693868`) gates the entire input branch on
/// it. Proved by the disassembler, not by Hex-Rays:
///
/// ```text
/// 0x56a0fc  cmp dword ptr [edi+0x10], 0   ; "an order is in flight"
/// 0x56a100  je  0x56a123                  ; ONLY the zero branch reaches UsualInputManager
/// 0x56a102  cmp dword ptr [edi+0x18], 1   ; otherwise: pick a cursor shape, or tick the activity,
/// 0x56a110  jmp 0x56a3da                  ; and jump past every reader of input
/// ```
///
/// Of the three shapes a second order could take -- **ignored**, **interrupting**, **queued** --
/// the engine does the first. There is no order queue in the image and no interrupt path.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_second_order_mid_walk_is_ignored_and_the_body_keeps_its_first_route() {
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: no corpus");
        return;
    };
    let Some((index, start_hex, target_hex, _route_hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };

    // A second, DIFFERENT reachable target for the interrupting click -- taken from the scene's own
    // sealed grid, never from a fresh re-seal (see `assert_started_moving`'s own warning).
    let second_target = {
        let sealed = scene
            .debug_sealed_grid()
            .expect("a loaded scene has a grid");
        let field = PassField::compute(sealed, start_hex, |_| None);
        (0..sealed.hexes.len())
            .find(|&hex| hex != start_hex && hex != target_hex && field.distance(hex).is_some())
            .expect("h_house has more than two reachable hexes")
    };

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    // Walk a few frames, so the body is genuinely mid-route when the second order arrives.
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    for _ in 0..10 {
        scene.debug_advance_movement(tick);
    }
    assert!(
        scene.is_moving(),
        "{level}: the route must still be playing, or this test proves nothing"
    );
    let mp_mid_walk = scene.body(index).current_mp;

    // The interrupting click.
    scene.debug_set_cursor_hex(Some(second_target));
    scene.debug_start_move();

    // THE assertion of this test. A restart re-prices the route, so if the second order had
    // replaced the mover the balance would have moved on this very line -- that is exactly the
    // "points keep draining on every click" the live run showed.
    assert_eq!(
        scene.body(index).current_mp,
        mp_mid_walk,
        "{level}: the refused order must not be priced"
    );
    assert!(
        scene.is_moving(),
        "{level}: the FIRST route must still be playing -- the engine ignores the second order, it \
         does not cancel the first (`sub_569F30` has no interrupt path)"
    );

    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let finished_at = scene.body(index).hex;
    assert_ne!(
        finished_at, second_target,
        "{level}: landing on the SECOND click's target would mean it replaced the mover"
    );
    assert_ne!(
        finished_at, start_hex,
        "{level}: landing back on the start hex would mean the walk restarted -- the live symptom"
    );
    // Not `== target_hex`: in combat `StepLimitDrv` stops the body when the points run out, so a
    // 90-hex route on 94 MP at 4/hex ends 23 hexes in. That is correct, and asserting arrival would
    // make this test about the budget instead of about the input gate.
}

/// An order given DURING A COMPUTER SIDE'S TURN never reaches the body.
///
/// The second gate of the same function the test above is about. `sub_569F30`'s whole body sits
/// inside `if (a2 != nullptr)` (`0x569F5D`: `mov ebx,[ebp+8]; test ebx,ebx; je epilogue`), and the
/// turn ring `sub_557150` hands that out-parameter only to the side whose turn it is
/// (`0x5571B0`..`0x5571DF`) -- so during an enemy turn the player's form is not ticked at all.
///
/// Deliberately arranged so NOTHING is playing when the order arrives: the P1-17 half of the gate
/// is open, and the only thing that can refuse the order is the turn-side half.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_order_given_during_the_enemy_turn_never_reaches_the_body() {
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: no corpus");
        return;
    };
    let Some((index, start_hex, target_hex, _route_hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));

    // Hand the turn over. `debug_end_turn` is the `KeyN` seam, so this itself proves the player
    // side held the turn up to here.
    scene.debug_end_turn();
    assert_ne!(
        scene.current_turn_side(),
        Some(kdgame::logic::turn::Side::Player),
        "{level}: the ring must have moved off the player for this test to mean anything"
    );
    assert!(
        !scene.is_moving(),
        "{level}: nothing may be playing, or this would retest the P1-17 half"
    );

    let mp_before = scene.body(index).current_mp;
    let hex_before = scene.body(index).hex;

    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();

    assert!(
        !scene.is_moving(),
        "{level}: a click during a computer side's turn must not start a walk"
    );
    assert_eq!(
        scene.body(index).current_mp,
        mp_before,
        "{level}: the refused order must not be priced"
    );
    assert_eq!(
        scene.body(index).hex,
        hex_before,
        "{level}: the body must not have moved"
    );
}

/// `sub_51FCC0` on real data: the start of a side's turn ASSIGNS a fresh turn's worth of MP -- it
/// does not add to what the body had left. Two full turn cycles in a row must leave the same number,
/// and a body that spent MP walking must be back at exactly its `turn_start_mp`, never above it.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_start_of_a_turn_assigns_a_fresh_turns_worth_and_never_accumulates() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    // Pinned ON so the player's own turn actually passes (`sub_557150`: out of combat it does not)
    // and so the walk below really does spend points.
    scene.debug_pin_combat_mode(Some(true));
    // Обзор нейтрален (`neutralize_enemy_review`) — после расширенного реестра
    // запечатки ходок идёт мимо запечатанной мебели, и вскрытый на маршруте патруль сбил бы
    // арифметику списаний; этот тест про пополнение очков, не про обзор.
    neutralize_enemy_review(&mut scene);
    // Ходок — со стороны ВРАГА. Самый длинный маршрут карты после расширения реестра
    // у мирного тела (`gaper`, team `civilian`), а кольцо ходов в этом каркасе живёт кадрами:
    // между `debug_end_turn` тест не тикает, сторона Civilian приходит только после того, как
    // доиграет ход ИИ (патруль дрона играет кадрами) — цикл из восьми end_turn до неё не доходит
    // (проверено прогоном: `first_restore = None`). Сторона врага — в одном end_turn от хода
    // игрока, до игры ИИ дело не доходит. Пополнение очков на СВОЁЙ стороне от команды ходока
    // не зависит — `sub_5205F0(..., side)` идёт по всем телам.
    let Some((index, start_hex, target_hex, _)) =
        body_with_the_longest_route(&scene, |placement| {
            placement.movement.is_some()
                && placement.walk_speed.is_some()
                && side_of_team(&placement.team) == Some(kdgame::logic::turn::Side::Enemy)
        })
    else {
        eprintln!("skip: {level} has no eligible enemy body/route");
        return;
    };
    let placement = scene.body(index);
    let fresh_turn_mp = placement.movement.as_ref().unwrap().turn_start_mp;
    let Some(side) = side_of_team(&placement.team) else {
        eprintln!("skip: this body's team joins no registered side");
        return;
    };

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let spent_down = scene.body(index).current_mp.unwrap();
    assert!(
        spent_down < fresh_turn_mp,
        "{level}: the walk must actually have spent MP ({spent_down} of {fresh_turn_mp})"
    );

    // Round 1: pass turns until this body's own side starts again.
    let mut first_restore = None;
    for _ in 0..8 {
        scene.debug_end_turn();
        if scene.current_turn_side() == Some(side) {
            first_restore = scene.body(index).current_mp;
            break;
        }
    }
    assert_eq!(
        first_restore,
        Some(fresh_turn_mp),
        "{level}: the start of a turn restores exactly one turn's worth"
    );

    // Round 2: a whole further cycle, with NOTHING spent in between -- an implementation that added
    // instead of assigning would show 2x here.
    let mut second_restore = None;
    for _ in 0..8 {
        scene.debug_end_turn();
        if scene.current_turn_side() == Some(side) {
            second_restore = scene.body(index).current_mp;
            break;
        }
    }
    assert_eq!(
        second_restore,
        Some(fresh_turn_mp),
        "{level}: a second turn must not stack another turn's worth on top"
    );
}

/// Corpus measurement: combat mode (`sub_5C3800`, `GameScene::combat_mode`) is DERIVED, not
/// hardcoded -- some shipped maps enter IN combat and some do not.
///
/// ⛔ **Rewritten 2026-08-16 (P1 К1), and the old version was the finding.** It used to assert
/// «no player-side body placed ⇒ combat mode cannot be on», on the reading that the flag answers
/// "does the player's side SEE an enemy". That reading was this port's invention: `sub_5C38F0`
/// walks the whole entity table with a pure TYPE filter and asks `sub_576A80` (faction relations
/// out of `alignment.txt`), with no visibility term at all --
/// `docs/audit/recon-combat-mode-k1-k3.md` §2. `science` places zero player-side bodies and nine
/// enemy-side ones, and the original enters it in combat exactly as this port now does.
///
/// The per-level truth is checked exhaustively against gold tables in `tests/oracle_combat_mode.rs`;
/// what stays here is only the property this suite cares about — the flag is not a constant.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn combat_mode_is_derived_not_assumed() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    // `command` is one of the three shipped maps whose whole population is neutral to `player`
    // (`oracle/gold/combat_mode_at_load.tsv`); the rest carry hostiles.
    let maps = [
        "h_house",
        "science",
        "bar",
        "police_dept",
        "radar",
        "command",
    ];
    let mut checked = 0usize;
    let mut saw_combat = false;
    let mut saw_peace = false;
    for level in maps {
        let Some(scene) = load(level) else {
            continue;
        };
        let mut player = 0usize;
        let mut enemy = 0usize;
        for (_, placement) in scene.bodies() {
            match side_of_team(&placement.team) {
                Some(kdgame::logic::turn::Side::Player) => player += 1,
                Some(kdgame::logic::turn::Side::Enemy) => enemy += 1,
                _ => {}
            }
        }
        eprintln!(
            "{level}: {player} player-side / {enemy} enemy-side bodies -> combat_mode={}",
            scene.combat_mode()
        );
        saw_combat |= scene.combat_mode();
        saw_peace |= !scene.combat_mode();
        checked += 1;
    }
    assert!(
        checked >= 3,
        "expected at least 3 maps to load, got {checked}"
    );
    assert!(
        saw_combat,
        "no map reported combat mode ON -- the flag is stuck at `false`"
    );
    assert!(
        saw_peace,
        "every map reported combat mode ON -- the flag is stuck at `true`, and `command` is the \
         map that proves it should not be"
    );
}

/// A SECOND move in the same turn starts from what the first one left, not from a fresh
/// turn's worth -- the whole point of a live balance. A body that walked its points down to less
/// than one hex's price cannot be sent walking again until its side's turn comes round.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_second_move_in_the_same_turn_starts_from_what_the_first_one_left() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, _)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let price = scene.body(index).movement.as_ref().unwrap().mp_per_hex;

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let left = scene.body(index).current_mp.unwrap();
    assert!(
        left < price,
        "{level}: the first walk must have spent the balance down below one hex's price \
         ({left} left, {price} per hex) for this test to mean anything"
    );
    let landed_on = scene.body(index).hex;
    assert_ne!(landed_on, start_hex, "{level}: the body must have moved");

    // Second order, same turn, back the way it came -- a route it demonstrably could walk.
    scene.debug_set_cursor_hex(Some(start_hex));
    scene.debug_start_move();
    assert!(
        !scene.is_moving(),
        "{level}: with {left} MP left and {price} MP per hex, a second move in the SAME turn must \
         be refused -- reading the turn-start snapshot here would let the body walk twice"
    );
    assert_eq!(
        scene.body(index).hex,
        landed_on,
        "{level}: the refused order must not have moved the body"
    );
}

/// The two things the PLAYER sees must both price against the LIVE balance, not the
/// turn-start snapshot -- the highlighted move range (`sub_530530`/`sub_581A90`) and the cursor's
/// own route price/shortfall (`sub_572470`). Both are read AFTER the walk, which is also when the
/// original rebuilds the range (`GameScene::grid_overlay_layers`'s own "when `front` is rebuilt"
/// section: `sub_5C1E80` fires as the activity queue drains, not per hex entered). Driven through
/// `GameScene`'s real public seams, on a real map.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_move_range_and_the_cursor_price_both_read_the_live_balance() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, _)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let movement = scene.body(index).movement.clone().unwrap();
    let fresh_turn_mp = movement.turn_start_mp;

    scene.set_possess_any(true);
    // ⚠️ `layers.path` below is the hop count this test prices, and layer 0 no longer
    // previews the cursor's route by default -- it belongs to the WALKING body now
    // (`GameScene::grid_overlay_layers`'s own `path` section). The hover preview is the port's own
    // `-path-preview` option, and switching it on here is what keeps this test reading a route to
    // the cursor's hex. Nothing else about the test changed.
    scene.set_path_preview(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    let front_before = scene.grid_overlay_layers().front.len();

    scene.debug_start_move();
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let live_mp = scene.body(index).current_mp.unwrap();
    assert!(
        live_mp < fresh_turn_mp,
        "{level}: the walk must have spent MP for this test to mean anything"
    );

    // Re-aim at the same far hex from wherever the body ended up, and read both numbers back.
    scene.debug_set_cursor_hex(Some(target_hex));
    let layers = scene.grid_overlay_layers();
    let front_after = layers.front.len();
    // ⚠️ Число шагов берётся у САМОЙ сцены, а не из длины слоя `path`. Слой 0 принадлежит идущему
    // телу, и сразу после ходьбы там лежит ПРОЙДЕННЫЙ маршрут, а не маршрут от новой клетки до
    // курсора — на этом проверка и краснела (`GameScene::debug_cursor_route_hexes`).
    let hops = scene
        .debug_cursor_route_hexes()
        .expect("a route to the cursor");
    let cost = scene.cursor_route_cost().expect("a priced route");
    eprintln!(
        "{level}: after walking, {live_mp} of {fresh_turn_mp} MP left; move-range border \
         {front_before} -> {front_after} hexes; a {hops}-hex route prices at {cost}"
    );
    assert!(
        front_after < front_before,
        "{level}: the highlighted move range must SHRINK as the body spends its points \
         ({front_before} -> {front_after})"
    );
    let priced_live = kdgame::logic::movepoints::route_cost(
        hops,
        movement.mp_per_hex,
        live_mp,
        true,
        movement.overloaded,
    );
    let priced_from_the_stale_snapshot = kdgame::logic::movepoints::route_cost(
        hops,
        movement.mp_per_hex,
        fresh_turn_mp,
        true,
        movement.overloaded,
    );
    assert_eq!(
        cost, priced_live,
        "{level}: the cursor price must be computed against the live balance"
    );
    assert_ne!(
        priced_live, priced_from_the_stale_snapshot,
        "{level}: this test only discriminates while the two readings actually differ"
    );
}

/// 's actual point, tested where it actually happens: **MID-walk**. Every other MP test in this
/// file reads the balance after `while scene.is_moving()` has already ended, which a port that only
/// wrote the balance home on ARRIVAL would pass just as happily -- and one revision of
/// `GameScene::advance_active_movement` did exactly that. This samples
/// `PopulationPlacement::current_mp` on every tick and requires it to come down in real steps while
/// the body is still walking, ending on the same number the post-walk tests check.
///
/// The zone is deliberately NOT asserted to shrink mid-walk: the original does not rebuild the
/// move-range highlight per hex entered at all (`GameScene::grid_overlay_layers`'s own "when
/// `front` is rebuilt" section -- `sub_5C1E80` fires when the activity queue DRAINS). What the
/// original updates live is the number, which the HUD is subscribed to through `sub_518DF0`'s own
/// `0x0A` event.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_live_balance_comes_down_hex_by_hex_while_the_body_is_still_walking() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "radar";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let price = scene.body(index).movement.as_ref().unwrap().mp_per_hex;
    let start_mp = scene.body(index).current_mp.unwrap();

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    // Every DISTINCT value the balance took while the body was still moving, in order. The read
    // happens strictly before `is_moving()` can go false for this tick's sample, so nothing here
    // can be an after-arrival reading.
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut samples: Vec<i32> = vec![start_mp];
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
        if !scene.is_moving() {
            break;
        }
        let mp = scene.body(index).current_mp.unwrap();
        if *samples.last().unwrap() != mp {
            samples.push(mp);
        }
    }
    assert!(!scene.is_moving(), "{level}: the walk must finish");
    let final_mp = scene.body(index).current_mp.unwrap();
    eprintln!(
        "{level}: body #{index} over a {route_hexes}-hex route at {price} MP/hex: {} distinct \
         mid-walk balances {:?}.. -> {final_mp} (started on {start_mp})",
        samples.len(),
        &samples[..samples.len().min(6)]
    );

    assert!(
        samples.len() >= 3,
        "{level}: the balance must be written home WHILE walking, not once on arrival -- only {} \
         distinct value(s) were ever visible mid-walk {samples:?}",
        samples.len()
    );
    for pair in samples.windows(2) {
        assert_eq!(
            pair[0] - pair[1],
            price,
            "{level}: each step must take exactly one hex's price off the balance, not a \
             part-payment or a lump sum ({samples:?})"
        );
    }
    assert!(
        *samples.last().unwrap() >= final_mp,
        "{level}: the last mid-walk reading must already be at (or above) the final one -- the \
         balance may not jump down after the walk ends ({:?} -> {final_mp})",
        samples.last()
    );
}

/// **L4** (живой прогон 2026-08-19, находка 6): кольцо выделения ЕДЕТ С БОЙЦОМ.
///
/// Оно рисовалось от [`PopulationPlacement::position`], а та дописывается только по концу ходьбы,
/// — кольцо оставалось на клетке, с которой боец ушёл, и прыгало к нему в конце. У оригинала
/// такого разделения нет: сущность и есть ходок.
///
/// ⚠️ Зона хода при этом стоять ОБЯЗАНА — это отдельное, уже закреплённое поведение
/// (`the_move_range_zone_is_not_rebuilt_while_the_body_is_still_walking` прямо под этим тестом).
/// Тест сторожит и это, чтобы правка кольца не утащила за собой оверлей.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_selection_ring_travels_with_the_walking_body() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "radar";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, _hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));

    let ring_origin = |scene: &GameScene| -> Option<[f32; 3]> {
        scene
            .debug_selection_ring_sprites()
            .first()
            .and_then(|(_, sprites)| sprites.first())
            .map(|sprite| sprite.position)
    };
    let Some(at_rest) = ring_origin(&scene) else {
        eprintln!("skip: {level} has no `small_selection` effect in 3DEffects.txt");
        return;
    };
    let standing = scene.body(index).position;
    assert!(
        (at_rest[0] - standing[0]).abs() < 2.0 && (at_rest[1] - standing[1]).abs() < 2.0,
        "{level}: кольцо стоящего бойца обязано быть под ним: {at_rest:?} против {standing:?}"
    );

    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    let mut moved_away = false;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
        if !scene.is_moving() {
            break;
        }
        let (Some(ring), Some(body)) =
            (ring_origin(&scene), scene.debug_body_world_position(index))
        else {
            continue;
        };
        // Сравниваются СМЕЩЕНИЯ, а не абсолютные точки: спрайт живёт на своём месте внутри
        // системы частиц (у первого это `+0.5` по x и по z от центра). Часы теста не идут, то
        // есть рисунок кольца заморожен, и всё, что может двигаться, — его центр.
        let ring_shift = [ring[0] - at_rest[0], ring[1] - at_rest[1]];
        let body_shift = [body[0] - standing[0], body[1] - standing[1]];
        assert!(
            (ring_shift[0] - body_shift[0]).abs() < 1e-3
                && (ring_shift[1] - body_shift[1]).abs() < 1e-3,
            "{level}: такт {ticks}: кольцо сместилось на {ring_shift:?}, а фигура на {body_shift:?}"
        );
        if body_shift[0].hypot(body_shift[1]) > 3.0 {
            moved_away = true;
        }
    }
    assert!(!scene.is_moving(), "{level}: ходьба обязана закончиться");
    assert!(
        moved_away,
        "{level}: фигура ни разу не отошла от старта дальше трёх единиц -- тест выше ничего не \
         доказал"
    );
}

/// The OTHER half of the test above, and the one that actually pins the M5.7-followup behaviour
/// change: while the number comes down hex by hex, **the drawn move-range zone does not move at
/// all**. Overlay layer `1` is published from exactly two places in the whole image -- `sub_527060`
/// (selection, `Switch2Run`/`Switch2Sit`/`Switch2Stand`) and `sub_5C1E80` (only from `sub_5C27D0`,
/// only on the branch that has just unlinked a FINISHED activity and found the list empty) -- so
/// nothing rebuilds it per hex entered (`GameScene::grid_overlay_layers`'s own "when `front` is
/// rebuilt" section, which carries the measured slot table behind "exactly two").
///
/// **Why this test and not a call counter:** the cache
/// (`GameScene::anchored_overlay`) is keyed on the ANCHOR HEX, and a body's own
/// `PopulationPlacement::hex` is not written until it arrives -- so "was `PassField::compute`
/// called again" and "did the zone change" are the same question here only because the BUDGET fell
/// meanwhile. That is what makes the mutation "treat the cache as always stale" observable: it
/// re-runs `border()` against a shrinking `hex_budget` every tick, and the `front` layer visibly
/// shrinks with it. A version of this port that rebuilt on every hex would fail on the byte
/// comparison below, and one that never rebuilt at all would fail the after-arrival assertion.
///
/// This does NOT say the cache is insensitive to everything else: `GameScene::set_gait` and
/// `set_stance` drop it outright (`invalidate_move_range`, the original's `0x15` subscription), and
/// `tests/logic_stance.rs`'s `crouching_shrinks_the_highlighted_move_range` pins exactly that on
/// the same drawn `front` border. The claim here is narrower, and the two do not collide -- **a
/// falling BALANCE, on its own, does not republish the layer.**
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_move_range_zone_is_not_rebuilt_while_the_body_is_still_walking() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "radar";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    // The zone as published for the body STANDING STILL, before a single step is taken.
    let zone_at_rest = scene.grid_overlay_layers().front;
    assert!(
        !zone_at_rest.is_empty(),
        "{level}: this test needs a body with a real, bounded move range to watch"
    );
    let start_mp = scene.body(index).current_mp.unwrap();

    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    let mut mp_readings: BTreeSet<i32> = BTreeSet::new();
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
        if !scene.is_moving() {
            break;
        }
        mp_readings.insert(scene.body(index).current_mp.unwrap());
        // Read the overlay the way the render loop does, on every tick, mid-walk.
        let zone_now = scene.grid_overlay_layers().front;
        assert_eq!(
            zone_now,
            zone_at_rest,
            "{level}: tick {ticks}: the move-range zone was republished mid-walk -- it changed \
             from {} hexes to {} hexes while the body was still on its route",
            zone_at_rest.len(),
            zone_now.len()
        );
    }
    assert!(!scene.is_moving(), "{level}: the walk must finish");

    // The zone only counts as "held still" if the thing it is drawn FROM actually moved meanwhile:
    // the live balance must have fallen through several distinct values during the loop above, or
    // the assertion inside it proved nothing.
    let final_mp = scene.body(index).current_mp.unwrap();
    assert!(
        mp_readings.len() >= 3,
        "{level}: the balance must have fallen through several values mid-walk for this test to \
         discriminate, saw {mp_readings:?}"
    );
    assert!(final_mp < start_mp, "{level}: the walk must have cost MP");

    // ...and once the activity queue drains (`sub_5C1E80`), it IS republished -- from the hex the
    // body actually ended on, against the balance it actually has left. Without this the test
    // above would also pass on a port that never drew a move range at all.
    scene.debug_set_cursor_hex(Some(target_hex));
    let zone_after = scene.grid_overlay_layers().front;
    eprintln!(
        "{level}: body #{index} over a {route_hexes}-hex route: zone held at {} hexes across \
         {ticks} ticks and {} distinct balances ({start_mp} -> {final_mp} MP), then rebuilt to {} \
         hexes on arrival",
        zone_at_rest.len(),
        mp_readings.len(),
        zone_after.len()
    );
    assert_ne!(
        zone_after, zone_at_rest,
        "{level}: the zone must be rebuilt once the walk is over -- it is only held still WHILE \
         the activity is running"
    );
}

/// `PathShowDrv`'s whole life, on a real map and through the real mover: layer `0` (`path_grid`)
/// is DARK before the order, lights the moment the order builds the activity, loses exactly one hex
/// per hex crossed, and goes dark again when the walk ends.
///
/// The three addresses this reproduces (`docs/audit/recon-path-preview.md`, all `[ДИЗ]`):
///
/// ```text
/// 0x5C0190  PathShowDrv::ctor  -> sub_5478C0(0, path) @ 0x5C01F8 ; sub_547BB0(0, 1) @ 0x5C0208
/// 0x5C0300  slot 2, "a step"   -> this[12] -= 8 ; refill @ 0x5C032D ; sub_547BB0(0, 1) @ 0x5C033D
/// 0x5C0230  dtor / 0x5C0360    -> sub_547BB0(0, 0) @ 0x5C0271 / 0x5C0379
/// ```
///
/// ⚠️ **Driven by the real walk, not by poking a field.** `debug_start_move`/`debug_advance_movement`
/// are the same code `CursorManager::Move` runs (this file's own module doc), and the layer is read
/// through `grid_overlay_layers` exactly as the render loop reads it. The assertion that the
/// remaining route is always a SUFFIX of the ordered one is what pins WHICH end shrinks: the
/// original drops the element nearest the body (`this[12] -= 8` on a target→unit vector), and a
/// port that dropped the far end instead would still pass a bare length check.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_walking_route_lights_at_the_order_shortens_per_hex_and_goes_dark_at_the_end() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "radar";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    // ⛔ The hover preview is the port's own option and it is OFF: a body standing still with the
    // cursor parked on a far hex lights nothing at all. This is the half the engine never had.
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "{level}: aiming the cursor at hex {target_hex} must light no route before the order"
    );

    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    // `PathShowDrv::ctor`: the WHOLE ordered route, not the affordable part of it -- the original
    // hands the decorator the route the order carried and lets `StepLimitDrv` stop the body early.
    let ordered = scene.grid_overlay_layers().path;
    assert_eq!(
        ordered.len(),
        route_hexes as usize,
        "{level}: the order must light every hex of the {route_hexes}-hex route it was given"
    );

    let tick = Duration::from_secs_f32(1.0 / 60.0);
    let mut ticks = 0usize;
    let mut lengths: BTreeSet<usize> = BTreeSet::new();
    let mut previous = ordered.len();
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
        if !scene.is_moving() {
            break;
        }
        let now = scene.grid_overlay_layers().path;
        assert_eq!(
            now.as_slice(),
            &ordered[ordered.len() - now.len()..],
            "{level}: tick {ticks}: the lit hexes must be the TAIL of the ordered route -- the hex \
             nearest the body is the one that goes out"
        );
        assert!(
            now.len() <= previous,
            "{level}: tick {ticks}: the route grew back, {previous} -> {}",
            now.len()
        );
        assert!(
            previous - now.len() <= 1,
            "{level}: tick {ticks}: {} hexes went out at once at 1/60s -- the layer is refilled per \
             STEP (sub_5C0300), not in lumps",
            previous - now.len()
        );
        previous = now.len();
        lengths.insert(now.len());
    }
    assert!(!scene.is_moving(), "{level}: the walk must finish");

    eprintln!(
        "{level}: body #{index} over a {route_hexes}-hex route: layer 0 went {ordered_len} -> {} \
         hexes across {ticks} ticks ({} distinct lengths), then dark",
        previous,
        lengths.len(),
        ordered_len = ordered.len(),
    );
    assert!(
        lengths.len() >= 3,
        "{level}: the route must have shortened through several lengths mid-walk for this test to \
         discriminate, saw {lengths:?}"
    );
    // `sub_547BB0(0, 0)` -- the walk is over, and the layer is dark whatever the cursor is doing.
    scene.debug_set_cursor_hex(Some(target_hex));
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "{level}: the route must go dark when the activity ends (PathShowDrv dtor @ 0x5C0271)"
    );
}

/// 's price SNAPSHOT (`sub_5AD870` writes `mp_per_hex` into `UpdateMPDrv+12` once, when the Drv
/// chain is built), tested against something that can actually change it: `GameScene::set_gait`,
/// live since M5.8, reprices a body's hex on the spot (`sub_583730`). Flipping the gait halfway
/// through a walk must leave the route already under way on its ORIGINAL price and take effect on
/// the NEXT one.
///
/// The unit-level version of this assertion (`logic::movement`'s own
/// `the_per_hex_price_is_a_snapshot_the_mover_owns_for_the_whole_route`) can only ever compare a
/// field to itself, because nothing at that level is able to write it.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_gait_change_halfway_through_a_walk_does_not_reprice_the_route_under_way() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, _, _)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    if !scene.body(index).can_run {
        eprintln!("skip: {level}'s first routable body may not run, so nothing can reprice it");
        return;
    }
    let walking_price = scene.body(index).movement.as_ref().unwrap().mp_per_hex;
    // A route this body can afford OUTRIGHT, with plenty left over -- the point of this test is the
    // SECOND route, so the first one must not drain the balance the way the farthest reachable hex
    // does (26 of 70 hexes at 4 MP/hex is exactly all 104 of `loris`'s points).
    let Some(target_hex) = hex_at_distance(&scene, start_hex, 6) else {
        eprintln!("skip: {level} has no hex exactly 6 hops from body #{index}");
        return;
    };

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);
    assert_eq!(
        scene.debug_active_route_price(),
        Some(walking_price),
        "{level}: the route was built at the walking price"
    );

    // Halfway: tick until the balance has actually moved at least twice, so the gait flip lands
    // mid-route rather than before the first hex or after the last.
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let start_mp = scene.body(index).current_mp.unwrap();
    let mut ticks = 0usize;
    while scene.is_moving()
        && ticks < 100_000
        && start_mp - scene.body(index).current_mp.unwrap() < 2 * walking_price
    {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(
        scene.is_moving(),
        "{level}: the route must still be under way for this test to mean anything"
    );
    let mp_at_the_flip = scene.body(index).current_mp.unwrap();

    let change = scene.set_gait(index, Gait::Run).expect("a real body index");
    assert!(change.changed && !change.vetoed, "{level}: walk -> run");
    let running_price = scene.body(index).movement.as_ref().unwrap().mp_per_hex;
    assert!(
        running_price != walking_price,
        "{level}: running must actually cost a different number ({walking_price}), or this test \
         discriminates nothing"
    );
    assert_eq!(
        scene.debug_active_route_price(),
        Some(walking_price),
        "{level}: `sub_5AD870`'s snapshot -- the route under way keeps the price it was BUILT with, \
         even though the body's own snapshot now reads {running_price}"
    );

    // ...and the rest of the walk is still billed at the old price.
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(!scene.is_moving(), "{level}: the walk must finish");
    let spent_after_the_flip = mp_at_the_flip - scene.body(index).current_mp.unwrap();
    eprintln!(
        "{level}: body #{index} flipped walk({walking_price}) -> run({running_price}) mid-route; \
         {spent_after_the_flip} MP spent after the flip"
    );
    assert_eq!(
        spent_after_the_flip % walking_price,
        0,
        "{level}: every remaining hex must still have been billed at the OLD price \
         ({spent_after_the_flip} is not a multiple of {walking_price})"
    );

    // The NEXT route, however, is built at the new price.
    let landed_on = scene.body(index).hex;
    let next_target = hex_at_distance(&scene, landed_on, 3).expect("another reachable hex");
    scene.debug_set_cursor_hex(Some(next_target));
    scene.debug_start_move();
    assert_started_moving(&scene, level, landed_on, next_target);
    assert_eq!(
        scene.debug_active_route_price(),
        Some(running_price),
        "{level}: the NEXT route snapshots the price the body carries NOW"
    );
}

/// `sub_581A90`'s FIRST test, on the one shipped body that actually trips it: `police_dept`'s
/// `bik14` carries `20.4` against a `15.2` limit (`tests/logic_movepoints.rs` names it as the only
/// overloaded body among all 735 placed `Section::People` bodies on all 31 maps). An overloaded
/// body's whole move budget is `0` regardless of how many movement points it is holding, so
/// `sub_5BB8B0`'s first-step gate re-attaches it to its own hex and it does not move at all.
///
/// A pre-review revision of this port ignored overload entirely: `movepoints::hex_budget` merely
/// DOCUMENTED that its caller would pass `mp = 0` for such a body, and no caller did, so `bik14`
/// walked like everybody else.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_one_overloaded_shipped_body_cannot_be_walked_at_all() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "police_dept";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, start_hex)) = first_body(&scene, |placement| {
        placement.sys_name == "bik14"
            && placement
                .movement
                .as_ref()
                .is_some_and(|movement| movement.overloaded)
            && placement.walk_speed.is_some()
    }) else {
        eprintln!("skip: {level} did not place an overloaded bik14 this run");
        return;
    };
    let movement = scene.body(index).movement.clone().expect("checked above");
    let mp = scene.body(index).current_mp.unwrap();
    eprintln!(
        "{level}: bik14 #{index} carries {:.1} of a {:.1} limit, holding {mp} MP at {} MP/hex",
        movement.carried_weight, movement.max_weight, movement.mp_per_hex
    );
    assert!(
        mp >= movement.mp_per_hex,
        "{level}: this body must be holding enough MP for a hex, or overload is not what refuses it"
    );
    assert_eq!(
        movepoints::hex_budget(mp, movement.mp_per_hex, movement.overloaded),
        0,
        "{level}: sub_581A90 returns 0 for an overloaded body"
    );

    let Some(target_hex) = hex_at_distance(&scene, start_hex, 3) else {
        eprintln!("skip: {level} has no hex 3 hops from bik14");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(
        !scene.is_moving(),
        "{level}: an overloaded body must not take a single step"
    );
    assert_eq!(
        scene.body(index).hex,
        start_hex,
        "{level}: and must not have been moved by the refused order"
    );

    // Out of combat too -- `sub_581A90`/`sub_5C03E0` have no `sub_5C3800` gate, unlike the
    // deduction (`sub_518DF0`).
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_start_move();
    assert!(
        !scene.is_moving(),
        "{level}: the overload refusal has no combat term"
    );
}

/// Some hex exactly `hops` wave-search steps from `from` (lowest index among them, for a stable
/// answer) -- a route of a KNOWN, affordable length, unlike `pick_a_long_route`'s deliberately
/// unaffordable farthest hex.
fn hex_at_distance(scene: &GameScene, from: usize, hops: u32) -> Option<usize> {
    let sealed = scene.debug_sealed_grid()?;
    let field = PassField::compute(sealed, from, |_| None);
    (0..sealed.hexes.len()).find(|&hex| field.distance(hex) == Some(hops))
}

/// The body matching `predicate` whose own `PassField` reaches FARTHEST, plus that farthest hex and
/// the hop count -- `(index, start_hex, target_hex, hops)`. Ties break on the lower body index, so
/// the answer is deterministic.
///
/// **Deliberately not "the first matching body".** It used to be, and that was safe only while the
/// port left the level's doors standing open. Since `c8a016e` wires `Doors::seal_all` (`sub_436100`'s
/// tail) the shipped maps really are partitioned by shut doors, and `h_house`'s first eligible body
/// -- `loris`, hex `2567` -- is inside a room with exactly one door, from which it reaches 46 of the
/// map's 4389 hexes and no hex farther than 10 hops. Every test here that wants "a long route",
/// "a route this body cannot afford" or "running widens the range" needs a body with somewhere to
/// GO, and picking by index no longer delivers one. Scan for it instead of assuming.
///
/// Поле считается С ЗАНЯТОСТЬЮ -- чужие тела блокируют свои гексы, как у самого
/// мовера (`start_move_to_cursor` строит волну через `walker_occupancy`). Голое поле звало дальше
/// всего ЗАНЯТЫЙ гекс (на `h_house` маршрут контроллера упирался в гекс `gaper`'а), и стартер
/// честно отказывал («unreachable»), хотя ассерт-хелпер называл это дефектом мовера. Свой гекс
/// ходок себя не блокирует.
fn body_with_the_longest_route(
    scene: &GameScene,
    predicate: impl Fn(&kdgame::level::scene::PopulationPlacement) -> bool,
) -> Option<(usize, usize, usize, u32)> {
    let sealed = scene.debug_sealed_grid()?;
    let occupied: BTreeSet<usize> = scene.bodies().map(|(_, placement)| placement.hex).collect();
    scene
        .bodies()
        .filter(|(_, placement)| placement.section == Section::People && predicate(placement))
        .filter_map(|(index, placement)| {
            let start_hex = placement.hex;
            let field = PassField::compute(sealed, start_hex, |hex| {
                (occupied.contains(&hex) && hex != start_hex).then_some(hex as u32)
            });
            let (hops, target_hex) = (0..sealed.hexes.len())
                .filter(|&hex| hex != start_hex)
                .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
                .max_by_key(|&(distance, hex)| (distance, hex))?;
            Some((hops, index, start_hex, target_hex))
        })
        .max_by_key(|&(hops, index, _, _)| (hops, std::cmp::Reverse(index)))
        .map(|(hops, index, start_hex, target_hex)| (index, start_hex, target_hex, hops))
}

/// Shared setup for the MP tests above: a body with both a movement snapshot and a walk speed that
/// has the longest route on the map, plus the farthest hex its own `PassField` reaches and how many
/// hops that is.
fn pick_a_long_route(scene: &GameScene) -> Option<(usize, usize, usize, u32)> {
    body_with_the_longest_route(scene, |placement| {
        placement.movement.is_some() && placement.walk_speed.is_some()
    })
}

/// Same, restricted to the PLAYER's own side -- the two P1 move-point tests at the bottom of this
/// file reproduce a live run in which the player ran his own body, and `pick_a_long_route`'s
/// map-wide winner on `h_house` is an enemy `specops` with a different `people.txt` row (`94` MP,
/// already running) whose numbers would say nothing about what the player saw.
fn pick_a_long_player_route(scene: &GameScene) -> Option<(usize, usize, usize, u32)> {
    body_with_the_longest_route(scene, |placement| {
        placement.movement.is_some()
            && placement.walk_speed.is_some()
            && side_of_team(&placement.team) == Some(kdgame::logic::turn::Side::Player)
    })
}

/// Обходная мебель волны 4 вскрывает дрона на старом маршруте — для MP-теста обзор
/// нейтрален. Маршруты на `h_house` после расширенного реестра запечатки (`ab2e557e`) идут мимо
/// запечатанных баков/коробок, и на пути ходока вскрывается патруль (`walk interrupted at hex
/// 1016: new enemy spotted`), а эти тесты про арифметику очков хода и прогулку, не про обзор.
/// Перед стартом движения враждебность ВСЕХ вражеских тел карты гасится тем же швом, что и у
/// фракционных тестов (`debug_set_relation` ≙ скриптовый `alignment`): по одному вызову на
/// каждую непустую подкоманду расстановки, против игрока, в Neutral — писатель пишет ОБА
/// направления ([`GameScene::set_alignment`]), так что ни ходок не увидит врага, ни враг ходока.
fn neutralize_enemy_review(scene: &mut GameScene) {
    let subteams: BTreeSet<String> = scene
        .bodies()
        .map(|(_, placement)| placement.subteam.clone())
        .filter(|subteam| !subteam.is_empty() && subteam != "player")
        .collect();
    for subteam in subteams {
        scene.debug_set_relation(&subteam, "player", Relation::Neutral);
    }
}

/// `debug_start_move` declining to move is the most misleading failure this file can produce: a bare
/// `assert!(scene.is_moving())` reports "the body did not walk" and leaves the reader to guess
/// between a broken mover, a body that may not walk, and a route that has no path at all. All 11 of
/// this file's `c8a016e` failures were the third case, and none of them said so.
///
/// So: on failure, ask the scene's OWN grid whether the target is even reachable, and say which
/// passage-blocking object (`logic::doors`) is sitting on the route's far end if it is not.
fn assert_started_moving(scene: &GameScene, level: &str, start_hex: usize, target_hex: usize) {
    if scene.is_moving() {
        return;
    }
    let sealed = scene
        .debug_sealed_grid()
        .expect("a scene that got this far has a grid");
    let field = PassField::compute(sealed, start_hex, |_| None);
    assert!(
        field.distance(target_hex).is_some(),
        "{level}: hex {target_hex} is UNREACHABLE from hex {start_hex} in the scene's own sealed \
         grid, so `debug_start_move` was right to refuse -- the test picked an impossible target. \
         Only {} of {} hexes are reachable from there at all; {} objects seal {} cells after load \
         (`Doors::seal_all`). Pick the target from `GameScene::debug_sealed_grid`, never from a \
         fresh `SealedGrid::seal(debug_grid())`.",
        (0..sealed.hexes.len())
            .filter(|&hex| field.distance(hex).is_some())
            .count(),
        sealed.hexes.len(),
        Doors::from_grid(sealed).len(),
        Doors::from_grid(sealed)
            .cells()
            .names()
            .map(|name| Doors::from_grid(sealed).cells().cells(name).len())
            .sum::<usize>(),
    );
    panic!(
        "{level}: hex {target_hex} IS reachable from hex {start_hex} in the scene's own grid, yet \
         the body refused to start -- this is a mover defect, not a blocked route"
    );
}

/// The regression sentinel for `c8a016e`, and the reason no test in this file may re-derive a
/// [`SealedGrid`] from [`GameScene::debug_grid`].
///
/// The load path is parse -> `SealedGrid::seal` -> `Doors::seal_all` (`sub_436100`'s tail, which
/// shuts every registered object's cells). `SealedGrid::seal(debug_grid().clone())` reproduces the
/// first two steps and stops, so it is a grid with every door in the level standing open. Between
/// `59039fa` and `c8a016e` that made no difference, because the third step did not exist yet; the
/// moment it landed, this file's helpers started picking targets on the far side of shut doors and
/// eleven tests failed on a bare `assert!(scene.is_moving())`.
///
/// The measurement below is the whole story: body #1 stands on hex `2975`, and hex `2791` is
/// ordinary floor 38 hops away, on the far side of the single hex `door05` occupies. It is not
/// itself sealed -- nothing about it is reachable while that door is shut, and the port shutting it
/// is correct (`0x43623B`-`0x43626F` calls `sub_437170` with flag `0`, and `0x437242`-`0x43724B`
/// makes flag `0` mean cost `100`).
///
/// ⚠️ **Числа пересняты 2026-08-21.** Прежние (`START` `2567`, цель `2062`, 46 досягаемых клеток)
/// снимались до того, как расстановку стал вести генератор движка: тело №1 садилось в другую
/// клетку зоны `player`, и с неё карта выглядела иначе. Смысл проверки не менялся.
///
/// ⚠️ **Числа пересняты 2026-09-23 -- после widening + под текущую рассадку.** Прежний старт
/// `1631` снят, когда рассадка шла людьми вперёд и тело №1 было человеком `player` в зоне
/// `player`; с `U3` рассадка идёт техникой первой, и тело №1 -- первый патрульный
/// дрон в зоне `patroldrone`. Расширенный реестр запечатки (`ab2e557e`) добавил в сцену запечатку
/// нефлагированной мебели, поэтому досяжимое из комнаты старта в сцене сузилось (1785 -> 1734;
/// после 4-хвоста -- двойные имена больше не admittятся своим следом -- 1747);
/// спавн-гексы зон это не трогает -- блоки с непустым `RegionName` расширенный допуск не admittит
/// (люди важнее декоративной мебели; у оригинала widening нет вовсе). Смысл проверки не менялся.
///
/// This test fails if `seal_all` is ever dropped from the load path again, and it fails loudly
/// rather than as a movement test that mysteriously stopped moving.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_target_a_test_picks_must_come_from_the_scenes_own_grid_not_a_re_seal() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let raw = scene.debug_grid().expect("h_house has a grid").clone();
    let scene_grid = scene.debug_sealed_grid().expect("h_house has a grid");
    // What a test would get by re-sealing the raw file itself: the level with every door open.
    let doors_open = SealedGrid::seal(raw.clone());

    // ⚠️ **Числа пересняты 2026-09-23 -- после widening + под текущую рассадку.** Прежний старт
    // `1631` снят 2026-08-21, когда рассадка шла людьми вперёд и тело №1 было человеком `player`
    // в зоне `player`. С тех пор рассадка пошла тремя проходами в порядке оригинала (техника
    // первой, `U3` 2026-08-22) -- тело №1 теперь первый патрульный дрон на гексе `2975` зоны
    // `patroldrone`, -- а реестр запечатки расширен нефлагированной мебелью (`ab2e557e`):
    // досяжимое из комнаты старта в СЦЕНЕ сузилось (1785 -> 1734), с открытыми дверями не
    // изменилось; 4-хвост (двойные имена — с флагированной частью на карте — своим следом
    // больше не admittятся, они рвали живые проходы) вернул часть следа: 1785 -> 1747.
    // Спавн-гексы зон расстановка не теряет: блоки с непустым `RegionName` расширенным допуском
    // не admittятся вовсе (`DoorCells::from_grid_admitting`, условие 3), люди важнее декоративной
    // мебели; у оригинала widening нет вовсе.
    //
    // ⚠️ **Числа пересняты 2026-09-29 -- после бага владельца #7 (`45d7fc6b`, 2026-09-24).**
    // Расширенный допуск перестал запечатывать имена РАЗМЕЩЕНИЙ-дверей: нефлагированный
    // дверной проём — открытый проём, который оригинал не запечатывает НИКОГДА (реестр
    // `sub_532750` берёт только флаг [ДИЗ], клетки этих дверей файл оставляет открытыми
    // [ДАН]; правка подтверждена живым прогоном владельца — «нельзя зайти в дом»). Для
    // этого старта это открыло вход жилого дома `edoor`: досягаемость сцены 1747 -> 1763,
    // ровно +16 гексов (дифф множеств снят 2026-09-29: 1871/1873/1875/1948..1953/2026..2030/
    // 2103/2105 — клетки проёма 1949/1952/2026 [фигурируют в run.log бага №7] и вестибюль
    // за ними). Проверка причинности: временное отключение исключения (`from_grid_admitting_
    // excluding` с пустым множеством) возвращает ровно 1747. Цель `2791` остаётся за
    // ЗАКРЫТОЙ флагированной `door05` — смысл проверки (сетку сцены нельзя пересобрать
    // re-seal'ом) не менялся.
    const START: usize = 2975;
    const OLD_TARGET: usize = 2791;
    assert_eq!(
        scene.body(1).hex,
        START,
        "body #1 still stands where this measurement was taken"
    );

    let count = |grid: &SealedGrid| {
        let field = PassField::compute(grid, START, |_| None);
        (
            (0..grid.hexes.len())
                .filter(|&hex| field.distance(hex).is_some())
                .count(),
            field.distance(OLD_TARGET),
        )
    };
    assert_eq!(
        count(&doors_open),
        (2168, Some(38)),
        "with the doors open (the re-seal a test must NOT use) the target is 38 hops away"
    );
    assert_eq!(
        count(scene_grid),
        (1763, None),
        "the scene's own grid has the doors shut, and the target is on the other side of one \
         (doorway placements like `edoor` stay open -- bug 7, 45d7fc6b)"
    );

    // The cut is ONE doorway, not the furniture and not a ring of overlapping footprints: sealing
    // `door05` alone already takes the target away, and it is a single hex of doorway.
    let doors = Doors::from_grid(scene_grid);
    let mut only_door05 = SealedGrid::seal(raw.clone());
    write_edges(
        only_door05.door_edges_mut(),
        doors.cells().cells("door05"),
        false,
    );
    assert_eq!(doors.cells().cells("door05").len(), 1, "one hex of doorway");
    assert_eq!(count(&only_door05), (2083, None));

    // ...and the old target is not a sealed cell itself. It is plain floor behind a shut door, so
    // "unreachable" here is the engine's answer, not a footprint the port invented.
    let sealed_cells: BTreeSet<usize> = doors
        .cells()
        .names()
        .flat_map(|name| doors.cells().cells(name).to_vec())
        .filter_map(|(x, y)| raw.index(x, y))
        .collect();
    assert_eq!(
        (doors.len(), sealed_cells.len()),
        (69, 223),
        "no cell is claimed by two objects, so no footprints stack into a wall"
    );
    assert!(!sealed_cells.contains(&OLD_TARGET));
    assert!(!sealed_cells.contains(&START));
}

/// C corpus measurement: over several real shipped maps, how many `Section::People` placements
/// resolve a non-empty `Walk` clip pool (`PopulationPlacement::walk_speed.is_some()` -- itself
/// derived from `IdlePools::walk` being non-empty, `level/scene.rs`'s own `load_population` doc) vs
/// how many do not, broken down by `sys_name` -- a body with `walk_speed == None` can never actually
/// be sent walking (`GameScene::start_move_to_cursor` refuses it), so this is the direct headcount
/// for "how much of the shipped cast can even play a Walk animation at all" the task asked for,
/// reported with real numbers rather than a silent fallback either way.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn walk_pool_coverage_across_several_real_maps_is_measured_not_assumed() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let maps = ["h_house", "science", "bar", "police_dept", "radar"];
    let mut total_people = 0usize;
    let mut with_walk_pool = 0usize;
    let mut without_walk_pool: BTreeMap<String, usize> = BTreeMap::new();
    for level in maps {
        let Some(scene) = load(level) else {
            eprintln!("{level}: failed to load, skipping");
            continue;
        };
        for (_, placement) in scene.bodies() {
            if placement.section != Section::People {
                continue;
            }
            total_people += 1;
            if placement.walk_speed.is_some() {
                with_walk_pool += 1;
            } else {
                *without_walk_pool
                    .entry(placement.sys_name.clone())
                    .or_default() += 1;
            }
        }
    }
    eprintln!(
        "walk pool coverage across {} maps: {with_walk_pool}/{total_people} Section::People \
         placements resolved a non-empty Walk clip pool",
        maps.len()
    );
    if !without_walk_pool.is_empty() {
        eprintln!("sys_names with NO Walk pool (cannot be sent walking): {without_walk_pool:?}");
    }
    assert!(
        total_people > 0,
        "expected at least one Section::People placement across {:?}",
        maps
    );
    assert!(
        with_walk_pool > 0,
        "expected at least one body across {:?} to resolve a non-empty Walk pool -- if this ever \
         fires, every species on these maps lost its Walk cell, which is a real finding, not a \
         silent fallback",
        maps
    );
}

/// C end-to-end: driving a real walk through `GameScene`'s own public seams
/// (`debug_start_move`/`debug_advance_movement`, the same code `CursorManager::Move` uses) must
/// also flip [`GameScene::active_movement_action`] to `Action::Walk` while under way and
/// [`GameScene::take_stopped_movement_action`] to `Action::Stay` exactly once the walk ends --
/// the actual observable behaviour the task closes, not just the position/facing
/// `active_movement_transform` already covered before this milestone.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_real_walk_reports_action_walk_while_moving_and_action_stay_once_it_stops() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let sealed = scene
        .debug_sealed_grid()
        .expect("h_house has a grid")
        .clone();
    let Some((start_index, start_hex)) = scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: {level} has no eligible walking body");
        return;
    };
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..sealed.hexes.len())
        .filter_map(|index| field.distance(index).map(|distance| (distance, index)))
        .max_by_key(|&(distance, index)| (distance, index))
        .map(|(_, index)| index)
    else {
        eprintln!("skip: {level}'s field reaches no other hex");
        return;
    };
    if target_hex == start_hex {
        eprintln!("skip: farthest reachable hex is the body's own hex");
        return;
    }

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    // While under way, the walker's own action must resolve to Walk (Turning is also legal for the
    // very first tick or two, before the body finishes orienting toward its first step -- so this
    // polls a few ticks rather than asserting on tick 0 alone, matching `MovingBody::start`'s own
    // documented turn-before-walk phase).
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut saw_walk = false;
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        if let Some((index, action)) = scene.active_movement_action() {
            assert_eq!(index, start_index);
            assert!(
                matches!(action, Action::Walk | Action::Turn),
                "a body under `MovingBody`'s own progress must resolve to Walk or Turn, got \
                 {action:?}"
            );
            if action == Action::Walk {
                saw_walk = true;
            }
        }
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(
        !scene.is_moving(),
        "{level}: walk must finish within {ticks} ticks"
    );
    assert!(
        saw_walk,
        "{level}: the walk must spend at least one tick actually in Action::Walk, not just Turn"
    );

    let stopped = scene.take_stopped_movement_action();
    assert_eq!(
        stopped,
        Some((start_index, Action::Stay)),
        "the tick a walk finishes must queue exactly one Action::Stay request for the body that \
         was walking"
    );
    // Consumed: a second call must not repeat the same request.
    assert_eq!(scene.take_stopped_movement_action(), None);
}

/// The one absolute number in the whole walk chain, measured against the SHIPPED data rather than
/// against another of this port's own constants: how fast a `human` in `Simple Stand` with a
/// `Pistol` actually travels, in world units (= hex steps, the grid pitch is `1.0`) per real
/// second.
///
/// Every input is real: `Scripts/species/human.txt`'s own `Walk` cell resolves the clip name, the
/// shipped `.SKEL` supplies both the root displacement and the clip length, and
/// [`walking_speed`] is the port's own `sub_44E1C0` formula run at the shipped
/// [`DEFAULT_ANISPEED`]. Nothing here is a fixture.
///
/// The expected value comes from the ORIGINAL, twice over:
/// * `sub_4908A0`'s config-default list sets `game.anispeed` to `1.5` -- read as instruction bytes
///   at `0x4909d4` (`C7 04 24 00 00 C0 3F` = `mov dword [esp], 1.5f`, immediately before
///   `push offset "game.anispeed"`), not from Hex-Rays, and not from the `2.0` sitting in `.data`
///   at `0x6F1EAC`, which `Person`'s ctor (`sub_441F00`) overwrites with the config value before
///   anything reads it;
/// * `sub_44E1C0`'s formula applies that multiplier exactly ONCE, to the denominator.
///
/// So `2.46045 units / (1.366667 / 1.5) s = 2.70 u/s`. This test therefore fails on three distinct
/// regressions at once: a default that drifts back to `2.0` (3.60 u/s -- the play-test defect
/// `docs/bugs/2026-08-04-walk-speed-too-fast.md` reports), a `walking_speed` that applies
/// `anispeed` twice (4.05 u/s), and a species/clip lookup that silently resolves some other clip.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_human_pistol_walk_clip_travels_at_the_originals_speed() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let Ok(species_bytes) = assets.asset_bytes("scripts/species/human.txt") else {
        eprintln!("skip: scripts/species/human.txt unavailable");
        return;
    };
    let species = Species::parse("scripts/species/human.txt", &species_bytes)
        .expect("human.txt must parse as a species table");
    let references = species.clips(Stance::SimpleStand, WeaponClass::Pistol, Action::Walk);
    assert_eq!(
        references,
        ["p_st_walk"],
        "human's (Simple Stand, Pistol, Walk) cell names exactly this one shipped clip"
    );

    let logical = clip_logical_path(&references[0]);
    let clip_bytes = assets
        .asset_bytes(&logical)
        .expect("p_st_walk's .SKEL is shipped");
    let clip = Clip::from_skel(Skel::parse(&logical, &clip_bytes).expect("p_st_walk parses"));
    let displacement = (clip.root_offset(clip.duration()) - clip.root_offset(0.0)).length();
    let speed = walking_speed(&clip, DEFAULT_ANISPEED);
    eprintln!(
        "p_st_walk: root displacement {displacement:.5} u over a clip length of {:.6} \
         (clip time) => {speed:.4} u/s at anispeed {DEFAULT_ANISPEED}",
        clip.duration()
    );

    // 1% of the expected value. The measurement is fully deterministic (fixed shipped bytes, one
    // division), so the only slack needed is for f32 rounding -- the tolerance is this wide only
    // because the expected number itself is quoted to 3 digits from the recon note, not because
    // the measurement is noisy.
    const EXPECTED_UNITS_PER_SECOND: f32 = 2.70;
    assert!(
        (speed - EXPECTED_UNITS_PER_SECOND).abs() <= 0.01 * EXPECTED_UNITS_PER_SECOND,
        "p_st_walk must travel {EXPECTED_UNITS_PER_SECOND} u/s at the shipped anispeed \
         {DEFAULT_ANISPEED}, measured {speed}"
    );
}

/// The same shipped-data measurement for the OTHER weapon class a `human` walks in -- a
/// second, independent clip (`Freehands`, not `Pistol`), so the test above cannot be satisfied by
/// a lookup that returns one hardcoded clip for every cell.
///
/// No absolute expectation is asserted here (the original ships no walk-speed table to check it
/// against, and no recon measurement of this cell exists): what IS asserted is the relation the
/// formula guarantees -- both clips are measured at the same `anispeed`, so their speeds must
/// stand in exactly the ratio of their own root-displacement-per-clip-second, and neither may be
/// anywhere near the 3.6 u/s the 2.0 default produced.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_second_shipped_walk_clip_is_measured_too_and_is_nowhere_near_the_old_reading() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let Ok(species_bytes) = assets.asset_bytes("scripts/species/human.txt") else {
        eprintln!("skip: scripts/species/human.txt unavailable");
        return;
    };
    let species = Species::parse("scripts/species/human.txt", &species_bytes)
        .expect("human.txt must parse as a species table");

    let mut measured: Vec<(String, f32)> = Vec::new();
    for class in [WeaponClass::Freehands, WeaponClass::Pistol] {
        for reference in species.clips(Stance::SimpleStand, class, Action::Walk) {
            let logical = clip_logical_path(reference);
            let Ok(bytes) = assets.asset_bytes(&logical) else {
                continue;
            };
            let Ok(skel) = Skel::parse(&logical, &bytes) else {
                continue;
            };
            let clip = Clip::from_skel(skel);
            let speed = walking_speed(&clip, DEFAULT_ANISPEED);
            eprintln!(
                "{class:?}/{reference}: length {:.6} (clip time) => {speed:.4} u/s",
                clip.duration()
            );
            measured.push((reference.clone(), speed));
        }
    }
    assert!(
        measured.len() >= 2,
        "human must resolve a shipped Walk clip for both Freehands and Pistol, got {measured:?}"
    );
    let distinct: BTreeSet<&str> = measured.iter().map(|(name, _)| name.as_str()).collect();
    assert!(
        distinct.len() >= 2,
        "the two cells must not collapse onto one clip: {measured:?}"
    );
    for (name, speed) in &measured {
        assert!(
            (0.5..3.0).contains(speed),
            "{name}: a walking human travels well under the 3.6 u/s the 2.0 anispeed default \
             produced (and is not standing still), measured {speed}"
        );
    }
}

/// Turning in place is scaled by the same `anispeed` the walk is (`sub_443A50`:
/// `step = min(delta, 4.18879 * dt * anispeed)`), so the shipped default fixes the in-place turn
/// rate too: `240 deg/s * 1.5 = 360 deg/s`, i.e. a full circle per second, not the `480 deg/s` the
/// `2.0` reading implied. Written as a literal, like its siblings in `logic::movement`'s own unit
/// tests, so a change to [`DEFAULT_ANISPEED`] must be made deliberately here as well.
#[test]
fn an_in_place_turn_at_the_shipped_anispeed_is_one_full_circle_per_second() {
    let (heading, reached) = step_turn(0.0, std::f32::consts::PI, 0.1, DEFAULT_ANISPEED);
    assert!(!reached, "half a turn is not covered by a single 0.1s step");
    let expected_36_degrees = 36.0_f32.to_radians();
    assert!(
        (heading - expected_36_degrees).abs() < 1.0e-4,
        "0.1s of turning at the shipped anispeed must cover 36 deg (360 deg/s), got {} deg",
        heading.to_degrees()
    );
}

// The live gait (`sub_545F70`), its veto (`sub_514A70`) and everything downstream of both

/// Requirement 4: switching a real body to `Gait::Run` must reprice its hex to EXACTLY what
/// `movepoints::mp_per_hex` says at that gait -- `sub_583730`, which is `sub_57EA80`'s own formula
/// re-run with the new flag, against the shipped `unit_inv.txt` constants (`hex_cost_run_factor`
/// `1.31`). Driven through `GameScene::set_gait`, the same seam the `KeyB` binding uses.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn switching_a_real_body_to_run_reprices_its_hex_exactly_as_the_formula_says() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let inv = kdgame::logic::unit_inv::load(&Assets::new(game_dir()))
        .expect("unit_inv.txt must parse")
        .inv;
    let Some((index, _)) = first_body(&scene, |placement| {
        placement.can_run && placement.movement.is_some()
    }) else {
        eprintln!("skip: {level} has no body that may run");
        return;
    };

    let before = scene.body(index).movement.clone().expect("checked above");
    assert_eq!(
        scene.body(index).gait,
        Gait::Walk,
        "every body starts walking, exactly as the original defaults"
    );
    assert_eq!(
        before.mp_per_hex,
        movepoints::mp_per_hex(before.dexterity, MoveStance::SimpleStand, Gait::Walk, &inv)
    );

    let change = scene.set_gait(index, Gait::Run).expect("a real body index");
    assert_eq!(change.gait, Gait::Run);
    assert!(change.changed, "walk -> run is a change");
    assert!(!change.vetoed);

    let after = scene.body(index).movement.clone().expect("still there");
    let expected =
        movepoints::mp_per_hex(before.dexterity, MoveStance::SimpleStand, Gait::Run, &inv);
    eprintln!(
        "{level}: body #{index} sys_name={:?} dexterity={} -- walking {} MP/hex, running {} MP/hex",
        scene.body(index).sys_name,
        before.dexterity,
        before.mp_per_hex,
        after.mp_per_hex
    );
    assert_eq!(after.mp_per_hex, expected);
    assert!(
        after.mp_per_hex < before.mp_per_hex,
        "{level}: this body's price must actually drop ({} -> {}), or the test discriminates \
         nothing",
        before.mp_per_hex,
        after.mp_per_hex
    );
    // Nothing else on the snapshot depends on gait, and a gait change is free -- `sub_545F70`
    // touches no movement points at all (unlike the stance setter next to it, which bills 7).
    assert_eq!(after.turn_start_mp, before.turn_start_mp);
    assert_eq!(after.carried_weight, before.carried_weight);
    assert_eq!(
        scene.body(index).current_mp,
        Some(before.turn_start_mp),
        "a gait change is free: the live balance must be untouched"
    );
}

/// Requirement 2/3: on real shipped maps, real bodies the veto refuses. Each of the three named
/// bodies trips a DIFFERENT term of `sub_514A70`, and every one of them must come back walking --
/// substituted, never refused (`sub_545F70` writes `2` and reports nothing).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_three_kinds_of_body_the_veto_refuses_all_stay_walking_on_real_maps() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    // (map, sys_name, why) -- found by scanning the shipped spawn tables, see
    // `tests/logic_movepoints.rs`'s own corpus verdict test for the full per-species breakdown.
    //
    // ⚠️ Четвёртое поле — «строку надо ПОСТАВИТЬ скриптом». У `bik14` в `police_dept.txt` ячейка
    // фазы ПУСТАЯ, а пустая фаза — селектор `spawnz` (`phase_matches` при `-1`), то есть загрузка
    // уровня такое тело не сажает никогда и искать его в `load()` было ошибкой самой проверки.
    // Ставим его тем же путём, каким его ставит игра, — слотом 12 `sub_54B490`.
    let cases = [
        (
            "crossroad",
            "spacemarine",
            "wears armor_5 = armor(mars_dril_m2), whose armors.txt `suit` cell reads `scuba`",
            false,
        ),
        (
            "police_dept",
            "bik14",
            "carries an autocannon (white_wolf) -- and its species big_rat.txt DOES have an \
             Autocannon Run clip, so only the class term refuses it",
            true,
        ),
        (
            "bar",
            "gaper_high_sit",
            "species bardrinker.txt has no Run clips at all",
            false,
        ),
    ];
    let mut exercised = 0usize;
    for (level, sys_name, why, scripted) in cases {
        let Some(mut scene) = load(level) else {
            eprintln!("{level}: failed to load, skipping");
            continue;
        };
        if scripted {
            use kdgame::logic::pol::world::ScriptWorld;
            let seated = scene.spawn_by_sys_id(sys_name);
            assert!(
                seated > 0,
                "{level}: spawnz({sys_name}) не посадил ни одного тела -- строка таблицы изменилась"
            );
        }
        let Some((index, hex)) = first_body(&scene, |placement| placement.sys_name == sys_name)
        else {
            panic!("{level}: no placed body called {sys_name:?} -- the spawn corpus changed shape");
        };
        assert!(
            !scene.body(index).can_run,
            "{level}/{sys_name} (#{index}, hex {hex}) must be refused: {why}"
        );
        let change = scene.set_gait(index, Gait::Run).expect("a real body index");
        assert_eq!(
            change.gait,
            Gait::Walk,
            "{level}/{sys_name}: the veto SUBSTITUTES a walk, it does not refuse the call"
        );
        assert!(change.vetoed, "{level}/{sys_name}: and says so");
        assert!(
            !change.changed,
            "{level}/{sys_name}: a body that was already walking did not change"
        );
        assert_eq!(scene.body(index).gait, Gait::Walk);
        // And the price is untouched -- nothing was repriced, because nothing changed.
        let movement = scene.body(index).movement.clone();
        if let Some(movement) = movement {
            let inv = kdgame::logic::unit_inv::load(&Assets::new(game_dir()))
                .expect("unit_inv.txt must parse")
                .inv;
            assert_eq!(
                movement.mp_per_hex,
                movepoints::mp_per_hex(
                    movement.dexterity,
                    MoveStance::SimpleStand,
                    Gait::Walk,
                    &inv
                ),
                "{level}/{sys_name}: a vetoed request must not reprice anything"
            );
        }
        eprintln!("{level}: body #{index} {sys_name:?} cannot run -- {why}");
        exercised += 1;
    }
    assert_eq!(
        exercised, 3,
        "all three named bodies must have been checked"
    );
}

/// Requirement 6: asking for the gait a body is already in is NOT a change -- `sub_545F70` only
/// broadcasts `0x17` on `v3 != result`, and this port hangs its overlay invalidation off exactly
/// that distinction.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn asking_for_the_gait_a_body_is_already_in_is_not_a_change() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_body(&scene, |placement| placement.can_run) else {
        eprintln!("skip: {level} has no body that may run");
        return;
    };
    assert!(!scene.set_gait(index, Gait::Walk).unwrap().changed);
    assert!(scene.set_gait(index, Gait::Run).unwrap().changed);
    assert!(!scene.set_gait(index, Gait::Run).unwrap().changed);
    assert!(scene.set_gait(index, Gait::Walk).unwrap().changed);
    assert_eq!(scene.body(index).gait, Gait::Walk);
}

/// Requirement 7: a body that starts running can reach FURTHER on the same movement points, and the
/// highlighted move range widens to match -- `sub_581A90`'s `MP / mp_per_hex` over the freshly
/// repriced hex, which is why `sub_583730` fires its `0x15` event at all. Measured two ways: the
/// budget in hexes (`GameScene::debug_move_budget_hexes`) and the number of grid hexes actually
/// within that budget.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_move_range_widens_the_moment_a_body_starts_running() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let sealed = scene
        .debug_sealed_grid()
        .expect("h_house has a grid")
        .clone();
    // The body with the most room to run, not merely the first one that MAY run: with the level's
    // doors shut (`Doors::seal_all`) `h_house`'s first runner is boxed into a 46-hex room that both
    // gaits' budgets already cover whole, so widening the budget would widen nothing measurable.
    let Some((index, start_hex, _, _)) = body_with_the_longest_route(&scene, |placement| {
        placement.can_run && placement.movement.is_some()
    }) else {
        eprintln!("skip: {level} has no body that may run");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));

    let field = PassField::compute(&sealed, start_hex, |_| None);
    let reachable_within = |budget: u32| {
        (0..sealed.hexes.len())
            .filter(|&hex| field.distance(hex).is_some_and(|hops| hops <= budget))
            .count()
    };

    let walking_budget = scene.debug_move_budget_hexes();
    let walking_hexes = reachable_within(walking_budget);
    // Force the overlay to be built once at this gait, so the cache the change has to invalidate
    // actually exists.
    let walking_border = scene.grid_overlay_layers().front.len();

    assert!(scene.set_gait(index, Gait::Run).unwrap().changed);
    let running_budget = scene.debug_move_budget_hexes();
    let running_hexes = reachable_within(running_budget);
    let running_border = scene.grid_overlay_layers().front.len();

    eprintln!(
        "{level}: body #{index} move range walking {walking_budget} hexes ({walking_hexes} hexes \
         reachable, border {walking_border}) -> running {running_budget} hexes ({running_hexes} \
         reachable, border {running_border})"
    );
    assert!(
        running_budget > walking_budget,
        "{level}: running must buy more hexes for the same MP ({walking_budget} -> \
         {running_budget})"
    );
    assert!(
        running_hexes > walking_hexes,
        "{level}: and more of the map must actually be in range ({walking_hexes} -> \
         {running_hexes})"
    );
    assert_ne!(
        running_border, walking_border,
        "{level}: the drawn move-range border must be rebuilt, not served from the cache the \
         previous gait filled"
    );
}

/// Requirement 5, half one: `PopulationPlacement::run_speed` on a real body must be the measurement
/// of that body's OWN `Run` clip, and must be faster than the `Walk` clip's -- there is no run
/// multiplier anywhere, the difference IS the two clips.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_real_bodys_run_speed_is_its_run_clips_speed_and_beats_its_walk_clips() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let level = "h_house";
    let Some(scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, _)) = first_body(&scene, |placement| {
        placement.can_run && placement.run_speed.is_some() && placement.walk_speed.is_some()
    }) else {
        eprintln!("skip: {level} has no runnable body with both speeds measured");
        return;
    };
    let placement = scene.body(index);
    let walk_speed = placement.walk_speed.expect("checked");
    let run_speed = placement.run_speed.expect("checked");
    eprintln!(
        "{level}: body #{index} sys_name={:?} walk {walk_speed:.4} u/s, run {run_speed:.4} u/s",
        placement.sys_name
    );
    assert!(
        run_speed > walk_speed,
        "{level}: running must be faster ({walk_speed} -> {run_speed})"
    );

    // ...and both must equal an INDEPENDENT measurement off the shipped clips this body's own
    // species/class cells name, resolved here from scratch rather than read back off the scene.
    let people = kdgame::logic::people::PeopleTables::load(&assets).expect("people.txt");
    let person = people
        .people
        .get(&placement.sys_name)
        .expect("a placed people.txt body");
    let species_bytes = assets
        .asset_bytes(&person.animations)
        .expect("this body's species file is shipped");
    let species =
        Species::parse(&person.animations, &species_bytes).expect("species file must parse");
    // The column the SCENE itself resolved for this body (`PopulationPlacement::weapon_class`),
    // not `Freehands` by assumption -- a body carrying a pistol reads a different row entirely.
    let class = placement
        .weapon_class
        .expect("a placed people.txt body has a resolved species column");

    for (action, expected) in [(Action::Walk, walk_speed), (Action::Run, run_speed)] {
        let references = species.clips(Stance::SimpleStand, class, action);
        assert!(
            !references.is_empty(),
            "{level}: this body's ({class:?}, {action:?}) cell must name a clip"
        );
        let logical = clip_logical_path(&references[0]);
        let bytes = assets.asset_bytes(&logical).expect("clip is shipped");
        let clip = Clip::from_skel(Skel::parse(&logical, &bytes).expect("clip parses"));
        let measured = walking_speed(&clip, DEFAULT_ANISPEED);
        eprintln!("  {action:?} -> {} = {measured:.4} u/s", references[0]);
        assert!(
            (measured - expected).abs() < 1.0e-3,
            "{level}: the scene's {action:?} speed ({expected}) must be the measurement of \
             {} ({measured})",
            references[0]
        );
    }
}

/// Requirement 5, half two: the absolute numbers, straight off the shipped `human`/`Pistol` cells --
/// the run-clip sibling of `the_shipped_human_pistol_walk_clip_travels_at_the_originals_speed`.
/// `p_st_run` is a DIFFERENT clip from `p_st_walk`, so a lookup that silently collapsed the `Run`
/// row onto the `Walk` row would report `2.70` here.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_human_pistol_run_clip_is_a_different_clip_and_a_faster_one() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let Ok(species_bytes) = assets.asset_bytes("scripts/species/human.txt") else {
        eprintln!("skip: scripts/species/human.txt unavailable");
        return;
    };
    let species = Species::parse("scripts/species/human.txt", &species_bytes)
        .expect("human.txt must parse as a species table");
    assert_eq!(
        species.clips(Stance::SimpleStand, WeaponClass::Pistol, Action::Walk),
        ["p_st_walk"]
    );
    assert_eq!(
        species.clips(Stance::SimpleStand, WeaponClass::Pistol, Action::Run),
        ["p_st_run"],
        "human's (Simple Stand, Pistol, Run) cell names its own, distinct shipped clip"
    );
    // ...and the data really does blank the two columns `sub_514A70` vetoes.
    for class in [WeaponClass::Autocannon, WeaponClass::Rocket] {
        assert!(
            !species
                .clips(Stance::SimpleStand, class, Action::Walk)
                .is_empty(),
            "human walks with a {class:?}"
        );
        assert!(
            species
                .clips(Stance::SimpleStand, class, Action::Run)
                .is_empty(),
            "...but human's {class:?} Run cell is blank -- the data reason `sub_514A70` exists"
        );
    }

    let logical = clip_logical_path("p_st_run");
    let bytes = assets
        .asset_bytes(&logical)
        .expect("p_st_run's .SKEL is shipped");
    let clip = Clip::from_skel(Skel::parse(&logical, &bytes).expect("p_st_run parses"));
    let speed = walking_speed(&clip, DEFAULT_ANISPEED);
    eprintln!(
        "p_st_run: length {:.6} (clip time) => {speed:.4} u/s at anispeed {DEFAULT_ANISPEED}",
        clip.duration()
    );
    // Measured by this test off the shipped bytes, not quoted from anywhere -- pinned so a change
    // to `DEFAULT_ANISPEED` or to `walking_speed` has to be made deliberately here too.
    const EXPECTED_UNITS_PER_SECOND: f32 = 5.14;
    assert!(
        (speed - EXPECTED_UNITS_PER_SECOND).abs() <= 0.01 * EXPECTED_UNITS_PER_SECOND,
        "p_st_run must travel {EXPECTED_UNITS_PER_SECOND} u/s at the shipped anispeed \
         {DEFAULT_ANISPEED}, measured {speed}"
    );
}

/// Requirement 5: a body actually SENT on a route while running plays the species matrix's `Run`
/// row, not its `Walk` row -- `GameScene::active_movement_action` reading the walker's own live
/// gait (`sub_5476B0`'s mask `0x100` instead of `8`). Same walk this file already drives for
/// `Action::Walk`, one gait over.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_running_body_reports_action_run_not_action_walk() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let Some((index, start_hex, target_hex, _)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    if !scene.body(index).can_run {
        eprintln!("skip: {level}'s first routable body may not run");
        return;
    }
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    assert!(scene.set_gait(index, Gait::Run).unwrap().changed);
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(scene.is_moving(), "{level}: the body must start moving");

    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut saw_run = false;
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        if let Some((moving, action)) = scene.active_movement_action() {
            assert_eq!(moving, index);
            assert!(
                matches!(action, Action::Run | Action::Turn),
                "a RUNNING body must resolve to Run (or Turn while it orients), never Walk -- got \
                 {action:?}"
            );
            saw_run |= action == Action::Run;
        }
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(
        saw_run,
        "{level}: the run must spend at least one tick in Action::Run, not just Turn"
    );
    eprintln!("{level}: body #{index} ran to hex {target_hex} in {ticks} ticks");
}

/// The first placed body matching `predicate`, as `(index, hex)`.
fn first_body(
    scene: &GameScene,
    predicate: impl Fn(&kdgame::level::scene::PopulationPlacement) -> bool,
) -> Option<(usize, usize)> {
    scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People && predicate(placement))
        .map(|(index, placement)| (index, placement.hex))
}

/// Requirement 5, the observable half: the same body over the same route, walking and then running,
/// must actually take LESS TIME while running -- i.e. `start_move_to_cursor` really did hand
/// `MovingBody` the `Run` clip's own speed and not the `Walk` clip's. MP accounting is pinned OFF
/// for both runs, so the two routes are the same length in hexes and the only difference left is
/// the speed (`sub_518DF0`'s combat gate: out of combat nothing is deducted, so the whole route is
/// walked either way).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_same_route_takes_fewer_ticks_running_than_walking() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut result: Vec<(Gait, usize, usize)> = Vec::new();
    for gait in [Gait::Walk, Gait::Run] {
        let Some(mut scene) = load(level) else {
            eprintln!("skip: {level} failed to load");
            return;
        };
        // Out of combat: `spend_mp` is a no-op, so neither route is cut short by its own price and
        // the two walks cover exactly the same hexes.
        scene.debug_pin_combat_mode(Some(false));
        let Some((index, start_hex, target_hex, _)) = pick_a_long_route(&scene) else {
            eprintln!("skip: {level} has no eligible body/route");
            return;
        };
        if !scene.body(index).can_run {
            eprintln!("skip: {level}'s first routable body may not run");
            return;
        }
        scene.set_possess_any(true);
        assert!(scene.debug_select_by_hex(start_hex));
        scene.set_gait(index, gait).expect("a real body index");
        scene.debug_set_cursor_hex(Some(target_hex));
        scene.debug_start_move();
        assert!(scene.is_moving(), "{level}: the body must start moving");
        let mut ticks = 0usize;
        while scene.is_moving() && ticks < 100_000 {
            scene.debug_advance_movement(tick);
            ticks += 1;
        }
        let landed = scene.body(index).hex;
        assert_eq!(
            landed, target_hex,
            "{level}: out of combat the whole route is walked, {gait:?}"
        );
        result.push((gait, ticks, landed));
    }
    let (_, walking_ticks, _) = result[0];
    let (_, running_ticks, _) = result[1];
    eprintln!(
        "{level}: the same route took {walking_ticks} ticks walking and {running_ticks} running \
         ({:.2}s vs {:.2}s simulated)",
        walking_ticks as f32 / 30.0,
        running_ticks as f32 / 30.0
    );
    assert!(
        running_ticks < walking_ticks,
        "{level}: running the SAME route must take fewer ticks ({walking_ticks} vs \
         {running_ticks}) -- equal counts mean the mover was still handed the Walk clip's speed"
    );
}

/// P1 (живой прогон 2026-08-16): «включил бег и перебежал всю карту — очки действий не
/// списывались; после перехода включил бег, пробежал немного — очки тут же кончились».
///
/// Обе половины — одна причина, и она НЕ в цене бега. Цена честная: замер на `h_house` даёт
/// `4` MP за гекс шагом и `3` бегом при `59` MP на ходу, и в бою баланс падает ровно на `3` за
/// каждый пройденный гекс. Этот тест прибивает обе стороны границы: последний гекс, который боец
/// может оплатить (19-й, `59 = 19*3 + 2`), и первый, который оплатить не может — на `2` MP
/// `hex_budget` отвечает `0`, и `MovingBody::start` отказывает целиком.
///
/// Идёт СОБЫТИЯМИ через тот же путь, что и клик игрока (`debug_select_by_hex` ->
/// `debug_set_cursor_hex` -> `debug_start_move`), и сверяет баланс ТОЧНЫМ значением после каждого
/// гекса, а не «стало меньше».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn running_bills_the_exact_price_of_every_hex_and_refuses_the_first_one_it_cannot_pay() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    // Обзор нейтрален (см. `neutralize_enemy_review`) — трасса списаний ниже обязана
    // дойти до конца маршрута, а не оборваться на вскрывшемся патруле.
    neutralize_enemy_review(&mut scene);
    let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_player_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };

    // Бег включается ТЕМ ЖЕ вызовом, что и кнопка/клавиша игрока (`sub_545F70`).
    let change = scene
        .set_gait(index, Gait::Run)
        .expect("the picked body exists");
    assert_eq!(
        change.gait,
        Gait::Run,
        "{level}: this body must be able to run"
    );

    let placement = scene.body(index);
    let price = placement.movement.as_ref().unwrap().mp_per_hex;
    let start_mp = placement
        .current_mp
        .expect("a walkable body carries a balance");
    let overloaded = placement.movement.as_ref().unwrap().overloaded;
    let affordable = movepoints::hex_budget(start_mp, price, overloaded);
    assert!(
        route_hexes > affordable && affordable >= 2,
        "{level}: this test needs a route the runner cannot finish ({route_hexes} hexes, \
         {start_mp} MP at {price}/hex = {affordable} affordable)"
    );

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);

    // Баланс после КАЖДОГО списания, в порядке списаний.
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut trace = vec![start_mp];
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
        let mp = scene.body(index).current_mp.unwrap();
        if *trace.last().unwrap() != mp {
            trace.push(mp);
        }
    }
    assert!(!scene.is_moving(), "{level}: the run must finish");

    let expected: Vec<i32> = (0..=affordable)
        .map(|hexes| start_mp - price * hexes as i32)
        .collect();
    assert_eq!(
        trace, expected,
        "{level}: running must bill exactly {price} MP per hex entered, {affordable} times, and \
         stop -- got {trace:?}"
    );

    // Первый НЕоплатимый гекс: остаток не покупает даже одного, и заказ отклоняется целиком.
    let left = *trace.last().unwrap();
    assert_eq!(
        left,
        start_mp % price,
        "{level}: the remainder is not burned"
    );
    assert_eq!(
        movepoints::hex_budget(left, price, overloaded),
        0,
        "{level}: {left} MP must not buy a single {price} MP hex"
    );
    let stopped_hex = scene.body(index).hex;
    // ⛔ Пин обязателен: конец ходьбы уже пересчитал боевой режим по зрению, а вне боя отказа не
    // будет (`spend_mp` ничего не списывает, `hex_budget` маршрут не ограничивает) -- и вдобавок
    // сам переход флага теперь возвращает полный запас (`sub_5C39D0`), что и надо исключить здесь.
    scene.debug_pin_combat_mode(Some(true));
    scene.debug_set_current_mp(index, left);
    let next_hex =
        hex_at_distance(&scene, stopped_hex, 1).expect("the hex it stopped on has a neighbour");
    assert!(scene.debug_select_by_hex(stopped_hex));
    scene.debug_set_cursor_hex(Some(next_hex));
    scene.debug_start_move();
    assert!(
        !scene.is_moving(),
        "{level}: with {left} MP left the body must not start a {price} MP hex at all"
    );
    assert_eq!(
        scene.body(index).hex,
        stopped_hex,
        "{level}: a refused order must not move the body"
    );

    // Замер, прибитый числами шипнутых данных -- если он поедет, поедет и вся арифметика выше.
    eprintln!(
        "{level}: body #{index} ran {affordable} hexes of {route_hexes} at {price} MP/hex from \
         {start_mp} MP, {left} left"
    );
    assert_eq!((start_mp, price, affordable), (59, 3, 19));
}

/// P1, вторая половина того же живого прогона — и ТА ЖЕ причина: `sub_5C3A80` меняет боевой байт
/// не молча. Вход в бой зовёт `sub_5C39D0`, выход — `sub_5C3AE0`, и обе ветки присваивают каждому
/// телу полный запас хода (`sub_51FCC0(stats, sub_5165F0(person))`).
///
/// Порт этого не делал, и потому: вне боя `spend_mp` не списывает, ход у игрока не меняется, значит
/// пополнение очков хода не срабатывает НИ РАЗУ — боец выходил из боя с остатком (замер: `2` MP
/// из `59`), бегал с ним по всей карте и в следующем бою не мог сделать ни шага.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_change_of_the_combat_flag_hands_every_body_a_full_turns_worth_back() {
    if !corpus_available(&game_dir()) {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    // Обзор нейтрален (см. `neutralize_enemy_review`) — прогон ниже обязан дойти до
    // исчерпания очков, а не оборваться на вскрывшемся патруле.
    neutralize_enemy_review(&mut scene);
    let Some((index, start_hex, target_hex, _)) = pick_a_long_player_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    scene.set_gait(index, Gait::Run);
    let full = scene.body(index).movement.as_ref().unwrap().turn_start_mp;
    let price = scene.body(index).movement.as_ref().unwrap().mp_per_hex;

    // Тратим бегом всё, что можно, — как в живом прогоне.
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert_started_moving(&scene, level, start_hex, target_hex);
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let spent_down_to = scene.body(index).current_mp.unwrap();
    assert_eq!(
        (full, price, spent_down_to),
        (59, 3, 2),
        "{level}: measured shipped numbers -- 59 MP, 3 MP a running hex, 2 left over"
    );
    assert_eq!(
        movepoints::hex_budget(spent_down_to, price, false),
        0,
        "{level}: the leftovers must not buy a hex -- that is what the live run hit"
    );

    // Бой КОНЧИЛСЯ (`sub_5C3AE0`): всем возвращается полный запас.
    scene.debug_pin_combat_mode(Some(false));
    assert_eq!(
        scene.body(index).current_mp,
        Some(full),
        "{level}: leaving combat must hand the full turn's worth back (sub_5C3AE0)"
    );

    // ...и это НЕ «каждый кадр»: флаг, который не ИЗМЕНИЛСЯ, не пополняет ничего.
    scene.debug_set_current_mp(index, 5);
    scene.debug_pin_combat_mode(Some(false));
    assert_eq!(
        scene.body(index).current_mp,
        Some(5),
        "{level}: a flag that did not CHANGE refills nothing (`sub_5C3A80`'s own `!=`)"
    );

    // Бой НАЧАЛСЯ (`sub_5C39D0`): снова полный запас, у КАЖДОГО тела, не только у игрока.
    scene.debug_pin_combat_mode(Some(true));
    assert_eq!(
        scene.body(index).current_mp,
        Some(full),
        "{level}: entering combat must hand the full turn's worth back (sub_5C39D0)"
    );
    let short: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| {
            placement.current_mp.is_some_and(|mp| {
                placement
                    .movement
                    .as_ref()
                    .is_some_and(|movement| mp != movement.turn_start_mp)
            })
        })
        .map(|(index, _)| index)
        .collect();
    assert!(
        short.is_empty(),
        "{level}: `sub_5205F0(..., side=255)` walks EVERY body, so none may be left short: \
         {short:?}"
    );

    // И боец снова может бежать — ровно то, чего не мог игрок в живом прогоне.
    let stopped_hex = scene.body(index).hex;
    let next_hex = hex_at_distance(&scene, stopped_hex, 1).expect("a neighbour exists");
    assert!(scene.debug_select_by_hex(stopped_hex));
    scene.debug_set_cursor_hex(Some(next_hex));
    scene.debug_start_move();
    assert!(
        scene.is_moving(),
        "{level}: after the refill the body must be able to take a step again"
    );
}
