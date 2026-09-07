//! Headless real-data gate for `logic::vision`: a visibility matrix over a handful of shipped
//! levels, plus the M5.6 task's own "measure the price of the hex-grid LOS approximation" request
//! (`logic::vision`'s own module doc, "The world ray trace" section). Mirrors
//! `logic_movepoints.rs`'s style (same env override, same silent skip when the data volume is
//! unavailable, same shared-`Occupancy` two-pass population shape).

use kdgame::level::scene::GameScene;
use kdgame::logic::facing;
use kdgame::logic::grid::Grid;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy, PlacedCharacter};
use kdgame::logic::vision::{self, Spectator};
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn assets() -> Option<Assets> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

/// A handful of levels, not the full 31-map corpus: this is a spot-measurement of the LOS
/// approximation's own cost (task's own "на нескольких картах" instruction), not a pinned-shape
/// gate like `logic_movepoints.rs`'s corpus test. Chosen for a mix of open (`bar`) and
/// interior/corridor-heavy (`h_house`, `police_dept`, `radar`) layouts -- the interior maps are
/// exactly where a hex-edge approximation is expected to diverge most from a naive "no walls
/// anywhere" baseline.
const SAMPLE_LEVELS: [&str; 4] = ["h_house", "police_dept", "radar", "bar"];

/// Deterministic per-level seed, same construction `tests/logic_movepoints.rs` already uses.
fn level_seed(level: &str) -> u32 {
    level.bytes().fold(0x9E37_79B9u32, |accumulator, byte| {
        accumulator.wrapping_mul(31).wrapping_add(u32::from(byte))
    })
}

/// Thin wrapper over [`vision::spectator_for`] -- takes `PlacedCharacter::facing_degrees` (already
/// a STORED facing in degrees: the clock-hour conversion happens inside the `direction` tokenizer,
/// `logic::spawn_runtime`'s module doc) straight into radians, exactly as `level::scene`'s own
/// spawn path does, before handing off to the real, already-tested production function.
///
/// It used to open-code `hour * 360/12` here, and then to call
/// `facing::facing_degrees_from_clock_hour` a second time on an already-converted value -- both are
/// the same class of defect, a second copy of a convention, which is what
/// `docs/bugs/2026-08-04-walking-sideways.md` was caused by.
fn spectator_for(body: &PlacedCharacter, people: &PeopleTables) -> Option<Spectator> {
    let eye_xy = [body.position[0], body.position[1]];
    vision::spectator_for(
        body.section,
        &body.person,
        people,
        eye_xy,
        body.facing_degrees.to_radians(),
    )
}

/// The visibility matrix over a handful of maps: no panics, and every directed pair this module
/// can evaluate at all gets a consistent, symmetric-where-expected answer -- plus the LOS-cost
/// measurement the M5.6 task report cites.
///
/// **This measures the GRID-ONLY FALLBACK's own cost** ([`vision::body_visible`] called with
/// `world_trace: None`, module doc's own fallback branch) -- the production path since the M5.6
/// followup is the real [`crate::logic::world_trace::WorldTrace`] trace instead; see
/// `real_trace_vs_grid_fallback_divergence_across_a_few_shipped_maps` below for how many actual
/// answers differ between the two. This test's own number stays meaningful as documentation of
/// what the FALLBACK alone still costs on the (rare, but real) level with no walkable geometry.
///
/// **What "cost" means here**: among directed pairs that pass [`Spectator::point_in_cone`] for at
/// least one of the target's [`vision::sample_points`] (i.e. would be visible under a "no walls
/// anywhere" baseline), how many does [`vision::grid_line_of_sight`] additionally block? That
/// count, over the total number of in-cone pairs, is the fraction of "the wall check actually
/// changed the answer" -- the concrete price this port's own hex-edge approximation pays (or
/// saves) relative to doing no occlusion test at all.
#[test]
fn visibility_matrix_and_los_cost_across_a_few_shipped_maps() {
    let Some(assets) = assets() else { return };
    let people = PeopleTables::load(&assets).expect("people.txt must parse");

    let mut any_ran = false;
    for level in SAMPLE_LEVELS {
        let Ok(table) = load_spawn_table(&assets, level) else {
            eprintln!("skip {level}: no spawn table");
            continue;
        };
        let Ok(grid_bytes) = assets.grid_bytes(level) else {
            eprintln!("skip {level}: no .grid");
            continue;
        };
        let grid =
            Grid::parse(level, &grid_bytes).unwrap_or_else(|error| panic!("{level}.grid: {error}"));
        let sealed = SealedGrid::seal(grid.clone());

        let mut rng = Lehmer::new(level_seed(level));
        let mut occupied = Occupancy::new(grid.hexes.len());
        let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
        let phase0 = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);
        let bodies: Vec<PlacedCharacter> = initial
            .placed
            .into_iter()
            .chain(phase0.placed)
            .filter(|body| body.section == Section::People || body.section == Section::Vehicles)
            .collect();

        // Capped so a densely populated map does not turn an O(n^2) matrix into a slow test --
        // this is a spot-measurement, not an exhaustive gate (module doc above).
        let sample: Vec<&PlacedCharacter> = bodies.iter().take(80).collect();
        any_ran = true;

        let mut directed_pairs = 0u64;
        let mut visible_pairs = 0u64;
        let mut in_cone_pairs = 0u64;
        let mut los_blocked_of_in_cone = 0u64;

        for &observer in &sample {
            let Some(spectator) = spectator_for(observer, &people) else {
                continue;
            };
            for &target in &sample {
                if std::ptr::eq(observer, target) {
                    continue;
                }
                directed_pairs += 1;
                let in_cone = vision::sample_points(target.position, false)
                    .into_iter()
                    .any(|point| spectator.point_in_cone([point[0], point[1]]));
                if in_cone {
                    in_cone_pairs += 1;
                }
                let observer_eye = [
                    observer.position[0],
                    observer.position[1],
                    vision::eye_height(observer.position[2], false),
                ];
                let visible = vision::body_visible(
                    &spectator,
                    observer_eye,
                    target.position,
                    false,
                    &sealed,
                    observer.hex,
                    target.hex,
                    None, // this test measures the GRID-fallback's own cost, deliberately
                );
                if visible {
                    visible_pairs += 1;
                }
                if in_cone && !visible {
                    los_blocked_of_in_cone += 1;
                }
            }
        }

        let cost_percent = if in_cone_pairs > 0 {
            100.0 * los_blocked_of_in_cone as f64 / in_cone_pairs as f64
        } else {
            0.0
        };
        eprintln!(
            "kdr vision corpus {level}: {} bodies sampled, {directed_pairs} directed pairs, \
             {in_cone_pairs} in-cone (naive-visible), {visible_pairs} actually visible \
             (grid LOS applied), {los_blocked_of_in_cone} blocked purely by grid LOS \
             ({cost_percent:.1}% of in-cone pairs)",
            sample.len()
        );

        // Visibility must be internally consistent: an actually-visible pair is always also
        // in-cone (grid LOS can only ever RESTRICT the naive answer, never grant visibility the
        // cone test itself refused) -- `visible_pairs <= in_cone_pairs` is the cheap invariant
        // this loop's own numbers must satisfy without needing to re-walk every pair a second
        // time.
        assert!(
            visible_pairs <= in_cone_pairs,
            "{level}: grid LOS must never make a body visible the cone test itself refused"
        );
    }
    assert!(any_ran, "no sample level's data was available to measure");
}

/// **The M5.6-followup's own headline measurement**: how many directed visibility answers change
/// once [`vision::body_visible`] traces the level's REAL `general/basis` geometry
/// ([`kdgame::logic::world_trace::WorldTrace`], via [`GameScene::world_trace`]) instead of falling
/// back to the hex-edge grid walk ([`vision::grid_line_of_sight`]) -- the concrete number
/// `oracle/KNOWN_DIVERGENCES.md`'s M5.6 entry reports as the price the OLD approximation was
/// paying. Same levels, same deterministic population, same sample cap as
/// `visibility_matrix_and_los_cost_across_a_few_shipped_maps` above, so the two are directly
/// comparable -- this one additionally loads a real [`GameScene`] per level purely to obtain its
/// [`GameScene::world_trace`] (population itself still comes from the SAME direct
/// `populate_into`/`Lehmer` construction the other test uses, not `GameScene`'s own population, so
/// both tests trace the identical set of bodies).
#[test]
fn real_trace_vs_grid_fallback_divergence_across_a_few_shipped_maps() {
    let Some(assets) = assets() else { return };
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let assets_rc = Rc::new(assets);

    let mut any_ran = false;
    for level in SAMPLE_LEVELS {
        let Ok(table) = load_spawn_table(&assets_rc, level) else {
            eprintln!("skip {level}: no spawn table");
            continue;
        };
        let Ok(grid_bytes) = assets_rc.grid_bytes(level) else {
            eprintln!("skip {level}: no .grid");
            continue;
        };
        let grid =
            Grid::parse(level, &grid_bytes).unwrap_or_else(|error| panic!("{level}.grid: {error}"));
        let sealed = SealedGrid::seal(grid.clone());

        // A real GameScene, purely to get at the SAME WorldTrace `GameScene::update_cursor_pick`/
        // `GameScene::visible_bodies` use in a live session -- its own population is discarded
        // (`populate_into` below rebuilds an identical, independently-seeded one, matching the
        // sibling test's own methodology).
        let Ok(scene) = GameScene::load(Rc::clone(&assets_rc), level) else {
            eprintln!("skip {level}: GameScene::load failed");
            continue;
        };
        let world_trace = scene.world_trace();

        let mut rng = Lehmer::new(level_seed(level));
        let mut occupied = Occupancy::new(grid.hexes.len());
        let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
        let phase0 = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);
        let bodies: Vec<PlacedCharacter> = initial
            .placed
            .into_iter()
            .chain(phase0.placed)
            .filter(|body| body.section == Section::People || body.section == Section::Vehicles)
            .collect();
        let sample: Vec<&PlacedCharacter> = bodies.iter().take(80).collect();
        any_ran = true;

        let mut in_cone_pairs = 0u64;
        let mut visible_grid_only = 0u64;
        let mut visible_real_trace = 0u64;
        let mut answer_changed = 0u64;
        let mut newly_visible = 0u64; // real trace sees it, grid fallback did not
        let mut newly_blocked = 0u64; // grid fallback saw it, real trace does not
        let mut real_trace_time = std::time::Duration::ZERO;
        let mut real_trace_calls = 0u64;

        // The FULL matrix timing the task report asks for: every directed, in-range pair this
        // sample produces, real trace only (the production path) -- `matrix_start` brackets the
        // whole nested loop below, `real_trace_time`/`real_trace_calls` isolate just the
        // `body_visible(..., Some(world_trace))` calls inside it for a clean per-call average.
        let matrix_start = Instant::now();
        for &observer in &sample {
            let Some(spectator) = spectator_for(observer, &people) else {
                continue;
            };
            let observer_eye = [
                observer.position[0],
                observer.position[1],
                vision::eye_height(observer.position[2], false),
            ];
            for &target in &sample {
                if std::ptr::eq(observer, target) {
                    continue;
                }
                let in_cone = vision::sample_points(target.position, false)
                    .into_iter()
                    .any(|point| spectator.point_in_cone([point[0], point[1]]));
                if !in_cone {
                    continue;
                }
                in_cone_pairs += 1;
                let grid_only = vision::body_visible(
                    &spectator,
                    observer_eye,
                    target.position,
                    false,
                    &sealed,
                    observer.hex,
                    target.hex,
                    None,
                );
                let real_trace_start = Instant::now();
                let real_trace = vision::body_visible(
                    &spectator,
                    observer_eye,
                    target.position,
                    false,
                    &sealed,
                    observer.hex,
                    target.hex,
                    Some(world_trace),
                );
                real_trace_time += real_trace_start.elapsed();
                real_trace_calls += 1;
                if grid_only {
                    visible_grid_only += 1;
                }
                if real_trace {
                    visible_real_trace += 1;
                }
                if grid_only != real_trace {
                    answer_changed += 1;
                    if real_trace {
                        newly_visible += 1;
                    } else {
                        newly_blocked += 1;
                    }
                }
            }
        }
        let matrix_elapsed = matrix_start.elapsed();

        let changed_percent = if in_cone_pairs > 0 {
            100.0 * answer_changed as f64 / in_cone_pairs as f64
        } else {
            0.0
        };
        let avg_real_trace_ns = if real_trace_calls > 0 {
            real_trace_time.as_nanos() as f64 / real_trace_calls as f64
        } else {
            0.0
        };
        eprintln!(
            "kdr vision real-trace {level}: {} bodies sampled, {} trace triangles, \
             {in_cone_pairs} in-cone pairs, grid_fallback_visible={visible_grid_only} \
             real_trace_visible={visible_real_trace} answer_changed={answer_changed} \
             ({changed_percent:.1}% of in-cone pairs) newly_visible={newly_visible} \
             newly_blocked={newly_blocked} | timing: full_matrix={matrix_elapsed:?} \
             avg_body_visible_real_trace={avg_real_trace_ns:.0}ns over {real_trace_calls} calls",
            sample.len(),
            world_trace.triangle_count(),
        );
    }
    assert!(any_ran, "no sample level's data was available to measure");
}

/// Symmetry check: two spectators with IDENTICAL parameters (same radius/angle/facing, mirrored
/// positions) must agree on whether they see each other -- not a general fact about arbitrary
/// facing directions (a narrow cone easily sees forward but not backward), but true whenever both
/// observers face directly at one another, which this test constructs explicitly rather than
/// relying on real corpus data to happen to produce such a pair.
#[test]
fn two_spectators_facing_each_other_agree_on_mutual_visibility() {
    let Some(assets) = assets() else { return };
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let Some(person) = people.people.get("player") else {
        eprintln!("skip: people.txt has no 'player' row");
        return;
    };

    // A 5x1 open corridor -- far enough inside the grid that `grid_line_of_sight`'s own hex-line
    // walk cannot dip off the edge (`vision`'s own module doc on `hex_line`'s negative-coordinate
    // behaviour near column 0).
    let grid = Grid {
        level: "fixture".to_owned(),
        width: 5,
        height: 1,
        hex_size: 1.0,
        hexes: (0..5)
            .map(|x| kdgame::logic::grid::Hex {
                center: [x as f32, 0.0, 0.0],
                costs: [0; kdgame::logic::grid::EDGES],
                property: None,
            })
            .collect(),
        properties: Vec::new(),
    };
    let sealed = SealedGrid::seal(grid);

    let a_position = [0.0, 0.0, 0.0];
    let b_position = [3.0, 0.0, 0.0];
    // Stored facings (`logic::facing`'s invariant), built the same way a walking body's is: `a`
    // looks along `+X` (straight at `b`), `b` looks back along `-X`.
    let a_facing = facing::facing_from_heading(glam::Vec2::new(1.0, 0.0));
    let b_facing = facing::facing_from_heading(glam::Vec2::new(-1.0, 0.0));

    let spectator_a = Spectator::for_person(
        [a_position[0], a_position[1]],
        a_facing,
        person.sight_radius as f32,
        person.sight_angle as f32,
    );
    let spectator_b = Spectator::for_person(
        [b_position[0], b_position[1]],
        b_facing,
        person.sight_radius as f32,
        person.sight_angle as f32,
    );

    let a_sees_b = vision::body_visible(
        &spectator_a,
        a_position,
        b_position,
        false,
        &sealed,
        0,
        3,
        None,
    );
    let b_sees_a = vision::body_visible(
        &spectator_b,
        b_position,
        a_position,
        false,
        &sealed,
        3,
        0,
        None,
    );
    assert_eq!(
        a_sees_b, b_sees_a,
        "two identically-sighted bodies facing directly at each other must agree"
    );
    assert!(
        a_sees_b,
        "an open corridor, in range, facing each other, must be mutually visible"
    );
}

/// **KDR-107 acceptance**: the owner's h_house report -- "хакер видит врагов из-за здания;
/// Лорис стреляла из здания". Positions are the `selected body` entries of that very run
/// (`nnn.log`, the second h_house load): the player entered the ambush house through
/// `door05` and stood at hex 2027 (26.5, 21.7, z 0.455); the street west of the house at
/// (20.0, 21.7, z 0.1) is behind the house's west wall, straight across it.
///
/// The test asks the production composition SINCE the KDR-107 fix:
/// [`GameScene::vision_world_trace`] (the trace `GameScene::visible_targets` feeds
/// `vision::body_visible`) at the corrected eye height [`vision::eye_height`]
/// ([ДИЗ sub_581870]: `z + 1.8` standing). It MUST answer "not visible" through the building.
///
/// **History**: at the red commit this same pair, asked through the then-production
/// composition (`GameScene::world_trace` at the old `z + 3.8` eye), answered VISIBLE --
/// measured, not assumed (a pair matrix probe over this very scene agreed). Two causes, both
/// fixed: the gameplay trace's halo/cursor mask rule excludes floor>1 ("roof cap") and
/// transparent/nonsolid faces, which on `h_house` removed every wall face above ~2 world
/// units; and the eye height stacked `sub_581870`'s two mutually-exclusive arms into
/// `z + 3.8`. The vision trace's own rule is [ДИЗ sub_425B50]/[ДИЗ sub_581CA0]: mask `1`
/// ignores only bit-0 faces, so the walls stay in.
#[test]
fn kdr107_a_sight_line_through_the_h_house_building_is_blocked() {
    let Some(assets) = assets() else { return };
    let assets = Rc::new(assets);
    let Ok(scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        eprintln!("skip h_house: GameScene::load failed");
        return;
    };
    let Ok(grid_bytes) = assets.grid_bytes("h_house") else {
        eprintln!("skip h_house: no .grid");
        return;
    };
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");
    let sealed = SealedGrid::seal(grid);

    // A 360-degree spectator of the same shape both log bodies have (people.txt humans):
    // the CONE is not what this test measures -- the wall between the two is.
    let observer_xy = [26.5, 21.7];
    let observer_z = 0.455_f32;
    let spectator = Spectator::for_person(observer_xy, 0.0, 20.0, 360.0);
    let observer_eye = [
        observer_xy[0],
        observer_xy[1],
        vision::eye_height(observer_z, false),
    ];

    // Straight west across the house body, same y, street-level enemy on the far side.
    let target_position = [20.0, 21.7, 0.1];
    let from = sealed
        .index(26, 21)
        .unwrap_or_else(|| panic!("hex (26,21) must exist on h_house"));
    let to = sealed
        .index(19, 21)
        .unwrap_or_else(|| panic!("hex (19,21) must exist on h_house"));

    // The PRODUCTION composition since the KDR-107 fix AND the door followup: the vision
    // query's own trace PLUS the live doors. The straight west line from this hex leaves the
    // house through the door05 doorway, so the static trace alone (doors now excluded from
    // it, [ДИЗ sub_427D40]: the original's octree carries no doors) no longer answers this
    // question by itself -- the closed door leaf must.
    let visible = vision::body_visible_occluders(
        &spectator,
        observer_eye,
        target_position,
        false,
        &sealed,
        from,
        to,
        Some(scene.vision_world_trace()),
        &mut |from_point, to_point| scene.door_vision_occluded(from_point, to_point),
    );
    assert!(
        !visible,
        "an enemy on the street straight behind the house's west wall must not be \
         visible from inside it (owner's KDR-107 report); the vision trace carries the \
         house walls the gameplay trace drops, and the closed door leaf covers the doorway"
    );
}

/// **KDR-107 control**: a street-level pair with nothing between it stays visible -- the
/// occlusion fix must never flip the OPEN answer. Both points are south of the ambush
/// house on open street (verified against the same trace the blocked pair asks).
#[test]
fn kdr107_an_open_street_pair_stays_visible() {
    let Some(assets) = assets() else { return };
    let assets = Rc::new(assets);
    let Ok(scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        eprintln!("skip h_house: GameScene::load failed");
        return;
    };
    let Ok(grid_bytes) = assets.grid_bytes("h_house") else {
        eprintln!("skip h_house: no .grid");
        return;
    };
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");
    let sealed = SealedGrid::seal(grid);

    let observer_xy = [29.0, 27.5];
    let spectator = Spectator::for_person(observer_xy, 0.0, 20.0, 360.0);
    let observer_eye = [
        observer_xy[0],
        observer_xy[1],
        vision::eye_height(0.1, false),
    ];
    let from = sealed
        .index(29, 27)
        .unwrap_or_else(|| panic!("hex (29,27) must exist on h_house"));
    let to = sealed
        .index(33, 27)
        .unwrap_or_else(|| panic!("hex (33,27) must exist on h_house"));

    let visible = vision::body_visible(
        &spectator,
        observer_eye,
        [33.0, 27.5, 0.0],
        false,
        &sealed,
        from,
        to,
        // The PRODUCTION path since the KDR-107 fix: the vision query's own trace.
        Some(scene.vision_world_trace()),
    );
    assert!(
        visible,
        "an open street pair with nothing between must stay visible"
    );
}

/// **KDR-107, двери**: открытая ПОСЛЕ загрузки дверь перестаёт резать луч.
///
/// [ДИЗ sub_427D40 @ 0x427D6A..0x427D7C]: в оригинале дверей в статичном октодереве нет —
/// их обходит резервный проход по объектам уровня, трассируя грани детали по ЖИВОЙ матрице
/// (`sub_427EE0` → `sub_4282E0` пишет `+595`/`+611` из фазы), и пропуская целиком объекты
/// с байтом принудительного открытия `+400 != 0`. Открытая створка уезжает из проёма, и луч
/// проходит геометрически.
///
/// Тест ищет на `h_house` пару гексов, чей отрезок «глаз → глаз» пересекает створку закрытой
/// двери (пока она закрыта, production-запрос `GameScene::vision_occluded` отвечает
/// «не видно»), открывает дверь тем же toggle, что и щелчок игрока
/// ([`GameScene::debug_open_object`]), доводит часы за пределы `клип + 0.2` и требует, чтобы
/// ТА ЖЕ пара стала видимой. До фикса второй ответ был «не видно» всегда: дверные грани
/// стояли в статичном трейсе в позе загрузки.
#[test]
fn kdr107_doors_an_opened_door_stops_blocking_sight() {
    let Some(assets) = assets() else { return };
    let assets = Rc::new(assets);
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        eprintln!("skip h_house: GameScene::load failed");
        return;
    };
    let Ok(grid_bytes) = assets.grid_bytes("h_house") else {
        eprintln!("skip h_house: no .grid");
        return;
    };
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");

    // Позиция створки: шов KDR-97 отдаёт мировую трансляцию детали (до toggle — позиция
    // размещения). Двери h_house: door05, door4, door2.
    let door = ["door05", "door4", "door2"]
        .into_iter()
        .find(|name| scene.debug_door_part(name).is_some())
        .unwrap_or_else(|| panic!("h_house обязан нести хотя бы одну дверь"));
    let (phase, leaf) = scene.debug_door_part(&door).expect("дверь найдена");
    assert_eq!(phase, 0.0, "на входе в уровень дверь закрыта (фаза 0)");

    // Скан пар: два гекса по разные стороны створки, отрезок между центрами проходит
    // ближе 0.7 к створке. Глаз — на высоте стоя (z + 1.8, [ДИЗ sub_581870]).
    let mut pair: Option<([f32; 3], [f32; 3])> = None;
    'search: for (a_index, a) in grid.hexes.iter().enumerate() {
        let offset_a = [a.center[0] - leaf[0], a.center[1] - leaf[1]];
        let distance_a = (offset_a[0] * offset_a[0] + offset_a[1] * offset_a[1]).sqrt();
        if !(0.6..3.5).contains(&distance_a) {
            continue;
        }
        for (b_index, b) in grid.hexes.iter().enumerate() {
            if b_index == a_index {
                continue;
            }
            let offset_b = [b.center[0] - leaf[0], b.center[1] - leaf[1]];
            let distance_b = (offset_b[0] * offset_b[0] + offset_b[1] * offset_b[1]).sqrt();
            if !(0.6..3.5).contains(&distance_b) {
                continue;
            }
            // По разные стороны створки (взаимная проекция на направление из створки).
            let dot = offset_a[0] * offset_b[0] + offset_a[1] * offset_b[1];
            if dot >= 0.0 {
                continue;
            }
            // Ближайшая точка отрезка a→b к створке — обязана быть рядом с ней.
            let segment = [b.center[0] - a.center[0], b.center[1] - a.center[1]];
            let length_squared = segment[0] * segment[0] + segment[1] * segment[1];
            if length_squared < f32::EPSILON {
                continue;
            }
            let t = (((leaf[0] - a.center[0]) * segment[0]
                + (leaf[1] - a.center[1]) * segment[1])
                / length_squared)
                .clamp(0.0, 1.0);
            let closest = [
                a.center[0] + segment[0] * t - leaf[0],
                a.center[1] + segment[1] * t - leaf[1],
            ];
            if closest[0] * closest[0] + closest[1] * closest[1] > 0.7 * 0.7 {
                continue;
            }
            let eye_a = [
                a.center[0],
                a.center[1],
                vision::eye_height(a.center[2], false),
            ];
            let eye_b = [
                b.center[0],
                b.center[1],
                vision::eye_height(b.center[2], false),
            ];
            pair = Some((eye_a, eye_b));
            break 'search;
        }
    }
    let (eye_a, eye_b) = pair.expect("дверь h_house обязана иметь гексы по обе стороны");

    // 1) Закрытая дверь режет луч живым (ещё не статичным) запросом.
    assert!(
        scene.vision_occluded(eye_a, eye_b),
        "закрытая створка {door} обязана блокировать луч сквозь проём"
    );

    // 2) Toggle тем же путём, что и щелчок игрока, часы — за пределы «клип + 0.2».
    assert!(
        scene.debug_open_object(&door),
        "дверь {door} обязана открыться toggle'ом"
    );
    scene.set_clock_seconds(10.0);
    let (phase, _) = scene.debug_door_part(&door).expect("дверь найдена");
    assert!(
        (phase - 1.0).abs() < 1e-3,
        "после клип+хвост фаза обязана стоять в 1.0, получено {phase}"
    );

    // 3) Та же пара: створка уехала из проёма — луч проходит.
    assert!(
        !scene.vision_occluded(eye_a, eye_b),
        "открытая дверь {door} обязана пропустить тот же луч \
         ([ДИЗ sub_427D40]: трасса деталей по живой матрице)"
    );
}
