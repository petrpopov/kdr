//! Headless real-data gate for `kdgame::logic::spawn_runtime`: every one of the 31 shipped
//! `Scripts/Spawn/<level>.txt` tables, run through [`populate`] against its own `.grid` and the
//! shared `people.txt`/`tech.txt` tables at the level-load phase (`phase == -1`), places a
//! deterministic, reproducible set of bodies with no spurious [`SpawnProblem`]s.
//!
//! Mirrors `tests/logic_spawn.rs`'s own `game_dir`/level-listing conventions so both gates agree on
//! which 31 levels ship, and `tests/model_skin_mesh.rs`'s `KDR_GAME_DIR` contract: unset AND no
//! default install found is a quiet skip, set-but-wrong is a hard panic (never a silently vanishing
//! test suite).

mod shipped_corpus;

use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{difficulty_respawner_adjust, populate, Difficulty};
use kdgame::shell::Assets;
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// See `tests/model_skin_mesh.rs::game_dir` for why `KDR_GAME_DIR` set-but-missing is a panic
/// rather than a skip, and unset-and-no-default is the only quiet skip.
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

/// Every level a `Scripts/Spawn/<name>.txt` ships for, read off `Models/*.grid` -- the same
/// approach `tests/logic_spawn.rs::shipped_levels` uses, so this file's level list can never drift
/// from that gate's without both failing.
fn shipped_levels(assets: &Assets) -> Vec<String> {
    let models = assets.base.join("Data_unpacked/kdr_maps/Models");
    // Через `shipped_corpus`: голое перечисление каталога считает `h_sandbox.grid` (песочница
    // разработчика — она остаётся на месте) и AppleDouble-двойники macOS `._*.grid` частью
    // ПОСТАВКИ, и золотые 31 таблица/31 грид разъезжаются при неизменной поставке.
    shipped_corpus::shipped_stems(&models, "grid")
}

const SHIPPED_SPAWN_TABLES: usize = 31;

#[test]
fn every_shipped_level_populates_at_load_phase_with_no_problems() {
    let Some(base) = game_dir() else {
        eprintln!("skip: no KDR_GAME_DIR set and no default game dir found -- see game_dir()");
        return;
    };
    let assets = Assets::new(base);
    let people = PeopleTables::load(&assets).expect("people.txt/tech.txt must load");
    let levels = shipped_levels(&assets);
    assert_eq!(levels.len(), SHIPPED_SPAWN_TABLES);

    let mut total_placed = 0usize;
    let mut total_wanted = 0u32;
    let mut total_after_difficulty = 0u32;
    let mut total_entries = 0usize;
    let mut phase_minus_one_entries = 0usize;
    let mut placed_by_section: std::collections::BTreeMap<&str, usize> =
        std::collections::BTreeMap::new();
    let mut all_problems: Vec<String> = Vec::new();

    for level in &levels {
        let table = load_spawn_table(&assets, level)
            .unwrap_or_else(|error| panic!("{level}: spawn table must parse: {error}"));
        let grid_bytes = assets
            .grid_bytes(level)
            .unwrap_or_else(|error| panic!("{level}.grid must be readable: {error}"));
        let grid = Grid::parse(level, &grid_bytes)
            .unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"));

        total_entries += table.entries.len();
        phase_minus_one_entries += table
            .entries
            .iter()
            .filter(|entry| entry.phase.is_empty())
            .count();
        total_wanted += table
            .entries
            .iter()
            .filter(|entry| entry.phase.is_empty())
            .map(|entry| entry.quantity)
            .sum::<u32>();
        // What `populate` will actually try to seat: `sub_50D980` scales every record's column by
        // the difficulty first, and `populate` runs at `game.type`'s own default of 2 ("Сложная",
        // `Difficulty::Hard`) -- so the shipped corpus asks for FEWER bodies than its `quantity`
        // columns add up to. See `logic::spawn_runtime::difficulty_respawner_adjust`.
        total_after_difficulty += table
            .entries
            .iter()
            .filter(|entry| entry.phase.is_empty())
            .map(|entry| difficulty_respawner_adjust(Difficulty::Hard, 0, entry.quantity))
            .sum::<u32>();

        // Seeded from the level name's own bytes so the run is reproducible across test
        // invocations without every level sharing the literal same seed value.
        let seed = level.bytes().fold(0x9E37_79B9u32, |accumulator, byte| {
            accumulator.wrapping_mul(31).wrapping_add(u32::from(byte))
        });
        let mut rng = Lehmer::new(seed);
        let population = populate(&table, &grid, &people, -1, &mut rng);

        for body in &population.placed {
            let key = match body.section {
                Section::People => "people",
                Section::Vehicles => "vehicles",
                Section::Traders => "traders",
            };
            *placed_by_section.entry(key).or_insert(0) += 1;
        }
        total_placed += population.placed.len();
        for problem in &population.problems {
            all_problems.push(format!("{level}: {problem}"));
        }
    }

    eprintln!(
        "spawn_runtime corpus (phase -1): {levels_len} levels, {total_entries} total entries, \
         {phase_minus_one_entries} entries with an empty phase list, {total_wanted} bodies \
         requested by them ({total_after_difficulty} after the difficulty rule), {total_placed} \
         actually placed, by section {placed_by_section:?}",
        levels_len = levels.len(),
    );
    if !all_problems.is_empty() {
        eprintln!(
            "first few spawn problems: {:?}",
            &all_problems[..all_problems.len().min(10)]
        );
    }

    // `UnknownZone`/`UnknownPerson` would mean this reader's zone/identity resolution disagrees
    // with `tests/logic_spawn.rs`'s own corpus gate (every zone/people/tech/label reference in the
    // whole corpus is already proven valid there) -- genuinely unexpected, so any of those two
    // kinds still fail the test outright.
    let unexpected: Vec<&String> = all_problems
        .iter()
        .filter(|problem| !problem.contains("placed 0 of 1 requested"))
        .collect();
    assert!(
        unexpected.is_empty(),
        "unexpected (non-NoSpace-single-seat) spawn problems at phase -1: {unexpected:?}"
    );

    assert_eq!(
        total_entries, 725,
        "matches logic_spawn.rs's own corpus total"
    );
    // Measured by this test (see the eprintln above): of the 725 shipped rows, 94 leave `phase`
    // blank (matching `tests/logic_spawn.rs`'s own count of empty-phase rows) and so are the only
    // ones `phase == -1` ever accepts.
    assert_eq!(phase_minus_one_entries, 94);
    assert_eq!(total_wanted, 118);
    // ...of which the difficulty rule (`sub_50D980`, at `game.type`'s default of 2) asks for 117:
    // the ceiling means every `quantity 1` row -- almost all of the empty-phase corpus -- survives
    // untouched, and exactly one row loses a body at this phase. The gap is much wider once the
    // campaign phases are included (`tests/logic_movepoints.rs` counts 735 -> 711 over both
    // passes), because the multi-body rows live there.
    assert_eq!(total_after_difficulty, 117);
    // 4 of the 117 adjusted bodies do not fit: three single-hex "which one of several alternate
    // NPCs stands here" zones each carry more empty-phase entries than they have hexes --
    // `prison`'s `driver` zone (`jerom`/`tony`/`job`, one hex, one seat: only the first placed,
    // the other two lose), `Cityhall`'s `chill` zone (`chill`/`bodyguard`, one hex) and `bar`'s
    // `jack_run` zone (`jack`/`young_people`, one hex). Each loser is a genuine, reproducible
    // `NoSpace { wanted: 1, placed: 0 }` -- a real shipped-data fact (more candidate occupants than
    // seats), not a port bug, and not silenced by `dont.spawn.if.no_space` (blank on all of them).
    //
    // ⭐ Пятая жалоба заведена задачей `U3` 2026-08-22, когда расстановка пошла тремя проходами в
    // порядке ОРИГИНАЛА — техника, люди, торговцы (`spawn_runtime::SECTION_ORDER`, `sub_549BC0`).
    // Это `china_town`, запись 40, зона `china_train2`: её делят три `stormtrooper_*` (секция
    // людей) и один `cyber_spider_2` (секция техники), все с пустой фазой. Проверка «клетка
    // свободна» у техники смотрит ВЕСЬ след (`sub_54E3B0` передаёт слоту 8 код размера из
    // `tech.txt`, см. `spawn_runtime::draw_free_hex`), и теперь паук занимает зону ПЕРВЫМ —
    // третьему бойцу места не остаётся. Флага `dont.spawn.if.no_space` на этой строке нет, потому
    // жалоба и видна.
    //
    // ⭐ Зеркально к ней ушла потеря БЕЗ жалобы, которая стояла здесь раньше: на `h_house` зону
    // `cyberspider` делят три `specops` и два `armored_vechicle` (у обеих строк
    // `dont.spawn.if.no_space = yes`). Пока люди шли первыми, они дробили зону и второму автобусу
    // 19 свободных клеток не оставалось; теперь автобусы садятся оба, а три `specops` всё равно
    // помещаются. Отсюда сдвиг по секциям `{people: 82, vehicles: 30}` -> `{people: 81,
    // vehicles: 31}` при том же итоге 112.
    //
    // ⚠️ В ЖИВОЙ игре ни того, ни другого нет: строки с пустой фазой уровень не сажает вовсе, их
    // ставит сцена по одной (`spawnz`). Этот проход — искусственный «посадить всё скриптовое
    // разом», и он ровно для того и нужен, чтобы такие пересечения зон были видны.
    assert_eq!(total_placed, 112);
    assert_eq!(
        all_problems.len(),
        5,
        "четыре односеатных зоны выше плюс `china_town`/`china_train2`, ни больше ни меньше"
    );
}

#[test]
fn populate_is_deterministic_for_a_fixed_seed_on_a_real_level() {
    let Some(base) = game_dir() else {
        eprintln!("skip: no KDR_GAME_DIR set and no default game dir found -- see game_dir()");
        return;
    };
    let assets = Assets::new(base);
    let people = PeopleTables::load(&assets).expect("people.txt/tech.txt must load");
    let level = "h_house";
    let table = load_spawn_table(&assets, level).expect("h_house spawn table");
    let grid_bytes = assets.grid_bytes(level).expect("h_house.grid readable");
    let grid = Grid::parse(level, &grid_bytes).expect("h_house.grid parses");

    let mut rng_a = Lehmer::new(4242);
    let population_a = populate(&table, &grid, &people, -1, &mut rng_a);
    let mut rng_b = Lehmer::new(4242);
    let population_b = populate(&table, &grid, &people, -1, &mut rng_b);

    assert_eq!(population_a, population_b);
    assert!(
        !population_a.placed.is_empty(),
        "h_house must place at least one body at phase -1"
    );
}

#[test]
fn a_later_campaign_phase_places_a_different_and_typically_larger_population() {
    let Some(base) = game_dir() else {
        eprintln!("skip: no KDR_GAME_DIR set and no default game dir found -- see game_dir()");
        return;
    };
    let assets = Assets::new(base);
    let people = PeopleTables::load(&assets).expect("people.txt/tech.txt must load");
    let level = "h_house";
    let table = load_spawn_table(&assets, level).expect("h_house spawn table");
    let grid_bytes = assets.grid_bytes(level).expect("h_house.grid readable");
    let grid = Grid::parse(level, &grid_bytes).expect("h_house.grid parses");

    let mut rng_load = Lehmer::new(1);
    let at_load = populate(&table, &grid, &people, -1, &mut rng_load);
    let mut rng_phase0 = Lehmer::new(1);
    let at_phase_0 = populate(&table, &grid, &people, 0, &mut rng_phase0);

    // Not a strict inequality on every shipped level in general (a level could have no
    // empty-phase entries at all, or a phase-0 entry list smaller than the load-time one) -- but
    // for `h_house` specifically the load-time set and the phase-0 set are known (from the spawn
    // table's own text) to differ, which is the property this test actually needs: phase really
    // does change which entries qualify, this is not a no-op parameter.
    assert_ne!(
        at_load.placed.len(),
        at_phase_0.placed.len(),
        "phase -1 and phase 0 must not resolve to the identical entry set on h_house"
    );
}
