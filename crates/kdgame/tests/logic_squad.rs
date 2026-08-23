//! Real-corpus gate for `logic::squad` -- the party-transfer piece of M4: does a squad land WHOLE
//! and UNDUPLICATED on a destination's crossing patch, across every shipped transition
//! (`tests/logic_transitions.rs`'s own 87-transition corpus, reused here by the same technique).
//!
//! ⭐ **С `U5` `squad::land` берёт генератор** и разыгрывает им клетку и угол каждому приехавшему
//! бойцу (`[ДИЗ 0x51096F…0x5109F6]`, разбор — в её собственном доке). Поэтому «повторяемо» здесь
//! значит «при том же входе И той же позе генератора», и гейт проверяет это прямо: два вызова с
//! одинаково заведённым [`Lehmer`] обязаны дать одинаковый ответ.

use kdgame::logic::grid::Grid;
use kdgame::logic::levels::LevelTable;
use kdgame::logic::movepoints::{Gait, Stance};
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, SpawnTable};
use kdgame::logic::spawn_runtime::{populate, populate_into, Occupancy};
use kdgame::logic::squad::{self, Squad, SquadMember};
use kdgame::logic::transitions::{arrival, CrossingPoints};
use kdgame::shell::Assets;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// `None` only means "genuinely no install configured or found" (no `KDR_GAME_DIR` and no default
/// path either). `KDR_GAME_DIR` set to a path that does not exist is a misconfiguration, not "no
/// install", and panics instead -- matching `tests/model_skin_mesh.rs::game_dir`'s own contract and
/// rationale exactly.
fn game_dir() -> Option<PathBuf> {
    match std::env::var_os("KDR_GAME_DIR") {
        Some(value) => {
            let path = PathBuf::from(&value);
            assert!(
                path.is_dir(),
                "KDR_GAME_DIR={} does not exist or is not a directory -- point it at a real \
                 ParadiseCrackedRemaster install, or unset it to fall back to the default \
                 ({DEFAULT_GAME_DIR})",
                path.display()
            );
            Some(path)
        }
        None => {
            let default = PathBuf::from(DEFAULT_GAME_DIR);
            default.is_dir().then_some(default)
        }
    }
}

/// The stem of every shipped `.mllev` -- identical technique to
/// `tests/logic_transitions.rs::shipped_map_names`, duplicated locally rather than shared because
/// neither file exposes the other as a library helper.
fn shipped_map_names(base: &std::path::Path) -> Vec<String> {
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let Ok(entries) = std::fs::read_dir(&maps) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mllev"))
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    names.sort();
    names
}

fn assets_and_table() -> Option<(Assets, LevelTable, Vec<String>)> {
    let base = game_dir()?;
    let shipped = shipped_map_names(&base);
    let assets = Assets::new(base);
    let table = LevelTable::load(&assets).expect("levels.txt must parse");
    if shipped.is_empty() {
        eprintln!("skip: KDR maps corpus unavailable");
        return None;
    }
    Some((assets, table, shipped))
}

/// Генератор с известными состояниями обоих потоков: `squad::land` с `U5` разыгрывает клетку и
/// угол, и повторяемость держится ровно на том, что его заводят в одну и ту же позу.
fn stream() -> Lehmer {
    Lehmer::with_states(20_140, 9_001)
}

fn synthetic_squad(size: usize) -> Squad {
    Squad {
        members: (0..size)
            .map(|index| SquadMember {
                person: format!("member_{index}"),
                label: "lbl".to_owned(),
                items: Vec::new(),
                // Поза свежего тела (`sub_545720`: шаг / стоя) -- этот корпусный гейт про РАЗДАЧУ
                // гексов, а поза едет отдельным путём (`Squad::adopt_poses`, `logic::squad`'s own
                // unit tests и `level::scene`'s пара тестов про переход).
                gait: Gait::Walk,
                stance: Stance::SimpleStand,
                // Номер тела раздаёт загрузка карты (`bind_squad_bodies`); этот отряд ни на
                // какой карте не стоит.
                body: None,
            })
            .collect(),
    }
}

/// `h_house.txt`'s own spawn table names exactly one `team == "player"` row (`Squad::form`'s own
/// module doc): the protagonist, `sys_name` `player`. Measured directly here, independently of
/// `level::scene`, so a change to `h_house.txt` or to `Squad::form`'s filter would show up as a
/// test failure rather than a silent behavior change.
#[test]
fn h_house_forms_a_one_member_squad_from_its_own_spawn_table() {
    let Some((assets, _table, _shipped)) = assets_and_table() else {
        return;
    };
    let grid_bytes = assets
        .grid_bytes("h_house")
        .expect("h_house.grid must ship");
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");
    let spawn = load_spawn_table(&assets, "h_house").expect("h_house spawn table must load");
    let people = PeopleTables::load(&assets).expect("people tables must load");

    let mut rng = Lehmer::new(0xC0FF_EE42);
    let initial = populate(&spawn, &grid, &people, -1, &mut rng);
    // `player`'s own row carries `phase	0` (a non-empty, single-valued list) -- phase 0 is exactly
    // what a fresh session with no `-phase` override resolves against
    // (`level::scene::load_population`'s own `phase.map_or(0, ..)` default).
    let phase0 = populate(&spawn, &grid, &people, 0, &mut rng);
    let all: Vec<_> = initial.placed.into_iter().chain(phase0.placed).collect();

    let squad = Squad::form(&all);
    assert_eq!(
        squad.len(),
        1,
        "h_house.txt names exactly one team==player row"
    );
    assert_eq!(squad.members[0].person, "player");
}

/// End to end on real data: the one-member h_house squad lands on exactly the hex `arrival` +
/// `CrossingPoints` independently say china_town's crossing point 3 is made of. Проверяется
/// ПРИНАДЛЕЖНОСТЬ участку, а не конкретная клетка: клетку внутри участка выбирает жребий
/// (`U5`, `[ДИЗ 0x51096F]`).
#[test]
fn the_h_house_squad_lands_on_china_towns_own_crossing_point_3() {
    let Some((assets, table, _shipped)) = assets_and_table() else {
        return;
    };
    let grid_bytes = assets
        .grid_bytes("china_town")
        .expect("china_town.grid must ship");
    let grid = Grid::parse("china_town", &grid_bytes).expect("china_town.grid must parse");

    let crossing = arrival(&table, "china_town", "h_house").expect("china_town declares an entry");
    assert_eq!(crossing.point, 3, "independently known from levels.txt");
    let landing_hexes = CrossingPoints::from_grid(&grid)
        .hexes(crossing.point)
        .to_vec();
    assert!(!landing_hexes.is_empty());

    let squad = synthetic_squad(1);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let placed = squad::land(&squad, &grid, &landing_hexes, &mut occupied, &mut stream());
    assert_eq!(placed.len(), 1, "the squad must not be lost");
    assert!(
        landing_hexes.contains(&placed[0].hex),
        "the squad member must land on china_town's own crossing-3 patch"
    );
}

/// A real-grid proof (not a synthetic fixture) that the avoidance actually engages: pre-claims
/// china_town's own crossing-3 first landing hex in the shared [`Occupancy`] -- exactly what
/// `level::scene::load_population` does when an ordinary spawn-table body already sits there --
/// and checks `land` skips it rather than handing it out anyway.
#[test]
fn a_squad_skips_a_real_landing_hex_already_claimed_by_an_ordinary_body() {
    let Some((assets, table, _shipped)) = assets_and_table() else {
        return;
    };
    let grid_bytes = assets
        .grid_bytes("china_town")
        .expect("china_town.grid must ship");
    let grid = Grid::parse("china_town", &grid_bytes).expect("china_town.grid must parse");

    let crossing = arrival(&table, "china_town", "h_house").expect("china_town declares an entry");
    let landing_hexes = CrossingPoints::from_grid(&grid)
        .hexes(crossing.point)
        .to_vec();
    assert!(
        landing_hexes.len() > 1,
        "need at least 2 hexes to prove real avoidance rather than only overflow"
    );

    let mut occupied = Occupancy::new(grid.hexes.len());
    occupied.claim(landing_hexes[0]);

    let squad = synthetic_squad(1);
    let landed = squad::land(&squad, &grid, &landing_hexes, &mut occupied, &mut stream());
    assert_eq!(landed.len(), 1, "the squad must not be lost");
    assert_ne!(
        landed[0].hex, landing_hexes[0],
        "the pre-claimed hex must be skipped, not handed out anyway"
    );
    assert!(
        landing_hexes.contains(&landed[0].hex),
        "must still land within the SAME crossing patch, just on a different hex of it"
    );
}

/// The main gate: for every one of the corpus's 87 shipped-to-shipped transitions
/// (`tests/logic_transitions.rs`'s own measured total), landing squads of several sizes -- small
/// ones that fit inside the smallest shipped patch (6 hexes) and larger ones chosen specifically to
/// force the overflow path -- always gives every member its OWN hex and loses nobody, and does so
/// deterministically.
#[test]
fn every_shipped_transition_lands_every_squad_size_on_distinct_hexes_without_losing_anyone() {
    let Some((assets, table, shipped)) = assets_and_table() else {
        return;
    };
    let is_shipped = |name: &str| shipped.iter().any(|ship| ship.eq_ignore_ascii_case(name));
    let playable = table.playable(&shipped);

    // 1 and 3 are the real measured squad sizes this corpus ever forms (h_house: 1;
    // cybercenter/prison: 3, this module's own doc); 6 is exactly the smallest shipped patch; 9
    // forces every patch smaller than that into the overflow path.
    const SQUAD_SIZES: [usize; 4] = [1, 3, 6, 9];

    let mut transitions_checked = 0usize;
    let mut overflow_cases = 0usize;
    let mut grid_cache: std::collections::BTreeMap<String, Grid> =
        std::collections::BTreeMap::new();

    for source in &playable {
        for (index, destination_name) in source.exits.iter().enumerate() {
            let Some(destination_name) = destination_name else {
                continue;
            };
            if !is_shipped(destination_name) {
                // Measured elsewhere (`tests/logic_transitions.rs`) to never actually happen for a
                // playable source; skipped defensively rather than assumed away here too.
                continue;
            }
            let slot = index as u8 + 1;
            let _ = slot;

            let grid = grid_cache
                .entry(destination_name.clone())
                .or_insert_with(|| {
                    let bytes = assets.grid_bytes(destination_name).unwrap_or_else(|error| {
                        panic!("{destination_name}.grid must ship: {error}")
                    });
                    Grid::parse(destination_name, &bytes).unwrap_or_else(|error| {
                        panic!("{destination_name}.grid must parse: {error}")
                    })
                });

            let crossing = arrival(&table, destination_name, &source.name);
            let landing_hexes = crossing
                .map(|point| CrossingPoints::from_grid(grid).hexes(point.point).to_vec())
                .unwrap_or_default();

            transitions_checked += 1;
            for &size in &SQUAD_SIZES {
                if size > landing_hexes.len() {
                    overflow_cases += 1;
                }
                let squad = synthetic_squad(size);
                let first = squad::land(
                    &squad,
                    grid,
                    &landing_hexes,
                    &mut Occupancy::new(grid.hexes.len()),
                    &mut stream(),
                );
                assert_eq!(
                    first.len(),
                    size,
                    "{} <- {}: squad of {size} lost members (only {} landed)",
                    destination_name,
                    source.name,
                    first.len()
                );
                let hexes: BTreeSet<usize> = first.iter().map(|body| body.hex).collect();
                assert_eq!(
                    hexes.len(),
                    size,
                    "{} <- {}: squad of {size} did not get {size} DISTINCT hexes",
                    destination_name,
                    source.name
                );
                // A fresh `Occupancy` each call, matching the first, И такой же свежий генератор:
                // this checks `land` itself is deterministic for the SAME inputs, not that two
                // calls sharing one `Occupancy` agree (they would not -- the second would see the
                // first's hexes as claimed), и не что жребий повторяется сам по себе.
                let second = squad::land(
                    &squad,
                    grid,
                    &landing_hexes,
                    &mut Occupancy::new(grid.hexes.len()),
                    &mut stream(),
                );
                assert_eq!(
                    first, second,
                    "{} <- {}: land() must be deterministic for the same inputs",
                    destination_name, source.name
                );
            }
        }
    }

    assert_eq!(
        transitions_checked, 87,
        "measured corpus total (tests/logic_transitions.rs)"
    );
    assert!(
        overflow_cases > 0,
        "this gate must actually exercise the overflow path at least once"
    );
}

/// The task's own corpus requirement, run for real: across every one of the 87 shipped-to-shipped
/// transitions, landing a squad through the SAME [`Occupancy`] the destination's own ordinary
/// population (`crate::logic::spawn_runtime::populate_into`, both spawn passes) already built must
/// never put a squad member on a hex an ordinary NPC already occupies -- for every squad size this
/// corpus ever exercises, including the sizes that force the overflow path. The organic shipped
/// corpus never happens to manufacture this exact collision (measured: always zero here), so this
/// is a real-data regression net rather than proof the avoidance logic itself works -- that half is
/// `a_squad_skips_a_real_landing_hex_already_claimed_by_an_ordinary_body`'s job, which forces one.
///
/// ⚠️ **Порядок здесь — НЕ порядок загрузки уровня.** С 2026-08-22 (`U4`) загрузка сажает
/// приехавший отряд ПЕРВЫМ, а население — вокруг него (`[ДИЗ]` `sub_54DD60`: событие пересадки
/// отряда уходит на шину по `0x54E267`, расстановка зовётся только по `0x54E294`; разбор — в доке
/// `level::scene::load_population`). Эта проверка сознательно строит обратный порядок вручную:
/// она сторожит свойство самой [`squad::land`] — «не садиться на занятое», — а не путь загрузки.
#[test]
fn a_landing_squad_never_shares_a_hex_with_the_destinations_own_ordinary_population() {
    let Some((assets, table, shipped)) = assets_and_table() else {
        return;
    };
    let is_shipped = |name: &str| shipped.iter().any(|ship| ship.eq_ignore_ascii_case(name));
    let playable = table.playable(&shipped);
    let people = PeopleTables::load(&assets).expect("people tables must load");

    const SQUAD_SIZES: [usize; 4] = [1, 3, 6, 9];

    let mut transitions_checked = 0usize;
    let mut collisions: Vec<String> = Vec::new();
    let mut grid_cache: BTreeMap<String, Grid> = BTreeMap::new();
    let mut spawn_cache: BTreeMap<String, SpawnTable> = BTreeMap::new();

    for source in &playable {
        for destination_name in source.exits.iter().flatten() {
            if !is_shipped(destination_name) {
                continue;
            }
            let grid = grid_cache
                .entry(destination_name.clone())
                .or_insert_with(|| {
                    let bytes = assets.grid_bytes(destination_name).unwrap_or_else(|error| {
                        panic!("{destination_name}.grid must ship: {error}")
                    });
                    Grid::parse(destination_name, &bytes).unwrap_or_else(|error| {
                        panic!("{destination_name}.grid must parse: {error}")
                    })
                });
            let spawn_table = spawn_cache
                .entry(destination_name.clone())
                .or_insert_with(|| {
                    load_spawn_table(&assets, destination_name).unwrap_or_else(|error| {
                        panic!("{destination_name} spawn table must load: {error}")
                    })
                });

            let crossing = arrival(&table, destination_name, &source.name);
            let landing_hexes = crossing
                .map(|point| CrossingPoints::from_grid(grid).hexes(point.point).to_vec())
                .unwrap_or_default();

            transitions_checked += 1;
            for &size in &SQUAD_SIZES {
                let mut occupied = Occupancy::new(grid.hexes.len());
                let mut rng = Lehmer::new(0xC0FF_EE42);
                let initial =
                    populate_into(spawn_table, grid, &people, -1, &mut rng, &mut occupied);
                let this_phase =
                    populate_into(spawn_table, grid, &people, 0, &mut rng, &mut occupied);
                let ordinary_hexes: BTreeSet<usize> = initial
                    .placed
                    .iter()
                    .chain(this_phase.placed.iter())
                    .map(|body| body.hex)
                    .collect();

                let squad = synthetic_squad(size);
                let landed = squad::land(&squad, grid, &landing_hexes, &mut occupied, &mut rng);
                for body in &landed {
                    if ordinary_hexes.contains(&body.hex) {
                        collisions.push(format!(
                            "{destination_name} <- {}: squad(size={size}) hex {} collides with \
                             ordinary population",
                            source.name, body.hex
                        ));
                    }
                }
            }
        }
    }

    assert_eq!(
        transitions_checked, 87,
        "measured corpus total (tests/logic_transitions.rs)"
    );
    println!(
        "checked {transitions_checked} transitions x {} squad sizes; population/squad \
         collisions: {collisions:?}",
        SQUAD_SIZES.len()
    );
    assert!(
        collisions.is_empty(),
        "a landing squad must never sit on a hex the destination's own ordinary population \
         already claimed: {collisions:?}"
    );
}
