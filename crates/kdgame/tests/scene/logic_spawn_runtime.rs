//! Headless real-data gate for `kdgame::logic::spawn_runtime`: every one of the 31 shipped
//! `Scripts/Spawn/<level>.txt` tables, run through [`populate`] against its own `.grid` and the
//! shared `people.txt`/`tech.txt` tables at the level-load phase (`phase == -1`), places a
//! deterministic, reproducible set of bodies with no spurious [`SpawnProblem`]s.

use crate::common::require_game_dir;
use crate::common::shipped_corpus;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{difficulty_respawner_adjust, populate, Difficulty};
use std::path::PathBuf;

fn game_dir() -> Option<PathBuf> {
    Some(require_game_dir())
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
        // Что `populate` реально попытается посадить: `sub_50D980` сначала масштабирует колонку
        // каждой записи по сложности, `populate` идёт при умолчании `game.type` = 2 («Сложная»,
        // `Difficulty::Reality`), так что корпус просит МЕНЬШЕ тел, чем суммы `quantity`
        // (`logic::spawn_runtime::difficulty_respawner_adjust`).
        total_after_difficulty += table
            .entries
            .iter()
            .filter(|entry| entry.phase.is_empty())
            .map(|entry| difficulty_respawner_adjust(Difficulty::Reality, 0, entry.quantity))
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

    // `UnknownZone`/`UnknownPerson` значили бы, что разрешение зон/личностей здесь расходится с
    // корпусным гейтом `tests/logic_spawn.rs` (все ссылки корпуса там проверены) — по-настоящему
    // неожиданно, любое из двух роняет тест сразу.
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
    // untouched, and exactly one row loses a body at this phase.
    assert_eq!(total_after_difficulty, 117);
    // 4 из 117 скорректированных тел не помещаются: три одногексовые зоны «какой из нескольких
    // запасных NPC стоит здесь» несут больше записей пустой фазы, чем гексов — `prison` `driver`
    // (`jerom`/`tony`/`job`, один гекс: размещён первый, два проигрывают), `Cityhall` `chill`
    // (`chill`/`bodyguard`), `bar` `jack_run` (`jack`/`young_people`). Пятая жалоба — когда
    // расстановка пошла тремя проходами в порядке ОРИГИНАЛА (техника, люди, торговцы;
    // `spawn_runtime::SECTION_ORDER`, `sub_549BC0`): проверка «клетка свободна» у техники смотрит
    // ВЕСЬ след (`sub_54E3B0` передаёт слоту 8 код размера из `tech.txt`,
    // `spawn_runtime::draw_free_hex`), паук занимает зону ПЕРВЫМ; флага `dont.spawn.if.no_space` на
    // строке нет — жалоба видна. Зеркально на `h_house` зону `cyberspider` делят три `specops` и
    // два `armored_vechicle` (обе строки `no_space = yes`): автобусы садятся оба, три `specops`
    // помещаются, сдвиг `{people: 82, vehicles: 30}` → `{81, 31}` при итоге 112. ⚠️ В живой игре
    // строки пустой фазы уровень не сажает (по одной ставит `spawnz`): проход искусственный, чтобы
    // пересечения зон были видны.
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

    // Не строгое неравенство для любого уровня (бывает без записей пустой фазы), но для `h_house`
    // набор загрузки и набор фазы 0 известно различаются по тексту таблицы: фаза реально меняет,
    // какие записи подходят — параметр не no-op.
    assert_ne!(
        at_load.placed.len(),
        at_phase_0.placed.len(),
        "phase -1 and phase 0 must not resolve to the identical entry set on h_house"
    );
}

/// Зона `driver` на `prison` держит ОДНО тело за раз: Джером/Тони/Джоб делят её, и вторая ветка
/// штурма (`prison_*_act`) не находит места, если первая уже поставила своего водителя.
/// Поэтому сработавшие два триггера (ложный `hero(jerom)`) стоили Джобу места на карте.
#[test]
fn prison_driver_zone_seats_one_driver_alone_and_refuses_a_second() {
    use kdgame::logic::spawn_runtime::{spawn_by_sys_id, Occupancy};
    let Some(base) = game_dir() else {
        return;
    };
    let assets = Assets::new(base);
    let people = PeopleTables::load(&assets).expect("people.txt/tech.txt must load");
    let table = load_spawn_table(&assets, "prison").expect("prison spawn table");
    let grid_bytes = assets.grid_bytes("prison").expect("prison.grid");
    let grid = Grid::parse("prison", &grid_bytes).expect("prison.grid parses");
    let mut rng = Lehmer::new(1);
    let mut occupied = Occupancy::new(grid.hexes.len());

    let first = spawn_by_sys_id(&table, &grid, &people, "job", &mut rng, &mut occupied);
    assert_eq!(first.placed.len(), 1, "{:?}", first.problems);
    let second = spawn_by_sys_id(&table, &grid, &people, "jerom", &mut rng, &mut occupied);
    eprintln!("driver zone: second driver placed {}", second.placed.len());
    assert_eq!(second.placed.len(), 0, "{:?}", second.problems);
}
