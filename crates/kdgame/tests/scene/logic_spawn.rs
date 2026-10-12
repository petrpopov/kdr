//! Headless real-data gate for `Scripts/Spawn/*.txt` + `ai.txt`: every shipped spawn table parses,
//! and every cross-reference it carries (character, zone, label, item set) resolves — end to end,
//! against the SAME independently-loaded tables the other `logic` corpus gates already trust
//! (`logic_grid.rs`'s `Grid`, `logic_items.rs`'s `ItemSets`), never through `logic::people`, which
//! which this gate must not depend on.

use crate::common::game_dir;
use crate::common::shipped_corpus;
use crate::common::spawn_raw::{self, RawSection, RawSpawnShape};
use kdgame::data::tables::load_logic_table;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::logic::grid::Grid;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::spawn::{load_spawn_table, AiTable, ItemCell, Section, SpawnEntry};
use std::collections::{BTreeMap, BTreeSet};

/// Счёт записей прямо по тексту таблиц ([`spawn_raw`]), независимо от читателя порта: с ним, а
/// не с зашитыми итогами одной версии игры, сверяются корпусные тесты ниже.
fn raw_shape(assets: &Assets) -> RawSpawnShape {
    spawn_raw::count_levels(&shipped_levels(assets), |level| {
        assets
            .asset_bytes(&format!("scripts/spawn/{level}.txt"))
            .unwrap_or_else(|error| panic!("{level}: spawn table must be readable: {error}"))
    })
}

/// Файлы `Scripts/Spawn/*.txt` поставки, кроме `ai.txt`.
fn shipped_spawn_files(assets: &Assets) -> Vec<String> {
    let spawn_dir = assets.base.join("Data_unpacked/kdr_scripts/Scripts/Spawn");
    shipped_corpus::shipped_stems(&spawn_dir, "txt")
        .into_iter()
        .filter(|stem| !stem.eq_ignore_ascii_case("ai"))
        .collect()
}

fn assets() -> Option<Assets> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

/// Every level name a `Scripts/Spawn/<name>.txt` ships for, read straight off the `Models`
/// directory (one `.grid` per spawn table) rather than off
/// `levels.txt`, so this list does not depend on that table's own 27-row surplus of dead-campaign
/// entries.
fn shipped_levels(assets: &Assets) -> Vec<String> {
    let models = assets.base.join("Data_unpacked/kdr_maps/Models");
    // Через `shipped_corpus`: голое перечисление каталога считает `h_sandbox.grid` (песочница
    // разработчика — она остаётся на месте) и AppleDouble-двойники macOS `._*.grid` частью
    // ПОСТАВКИ, и списки таблиц и гридов разъезжаются при неизменной поставке.
    shipped_corpus::shipped_stems(&models, "grid")
}

fn spawn_tables(assets: &Assets) -> Vec<(String, kdgame::logic::spawn::SpawnTable)> {
    shipped_levels(assets)
        .into_iter()
        .map(|level| {
            let table = load_spawn_table(assets, &level)
                .unwrap_or_else(|error| panic!("{level}: Spawn table must parse: {error}"));
            (level, table)
        })
        .collect()
}

fn grid_for(assets: &Assets, level: &str) -> Grid {
    let bytes = assets
        .grid_bytes(level)
        .unwrap_or_else(|error| panic!("{level}.grid must be readable: {error}"));
    Grid::parse(level, &bytes).unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"))
}

/// Every reference an [`ItemCell`] carries, `none` branches excluded — the same set
/// [`ItemCell::resolve`] would ever hand a caller.
fn item_cell_references(cell: &ItemCell) -> Vec<&str> {
    match cell {
        ItemCell::Empty => Vec::new(),
        ItemCell::Fixed(name) => vec![name.as_str()],
        ItemCell::All(names) => names.iter().map(String::as_str).collect(),
        ItemCell::Choice(options) => options
            .iter()
            .filter_map(|option| option.as_deref())
            .collect(),
    }
}

fn item_cells(entry: &SpawnEntry) -> [&ItemCell; 7] {
    [
        &entry.hands,
        &entry.implants,
        &entry.backpack,
        &entry.body,
        &entry.head,
        &entry.knee_left,
        &entry.knee_right,
    ]
}

#[test]
fn every_shipped_spawn_table_parses_with_the_measured_section_shape() {
    let Some(assets) = assets() else { return };
    let tables = spawn_tables(&assets);
    assert_eq!(tables.len(), shipped_spawn_files(&assets).len());

    let (mut people, mut vehicles, mut traders) = (0usize, 0usize, 0usize);
    for (_, table) in &tables {
        for entry in &table.entries {
            match entry.section {
                Section::People => people += 1,
                Section::Vehicles => vehicles += 1,
                Section::Traders => traders += 1,
            }
        }
    }
    // Сверка с независимым счётом по тексту: читатель не теряет и не придумывает записей.
    let raw = raw_shape(&assets);
    assert_eq!(
        (people, vehicles, traders),
        (
            raw.count(RawSection::People),
            raw.count(RawSection::Vehicles),
            raw.count(RawSection::Traders)
        )
    );
    assert!(
        people > 0 && vehicles > 0 && traders > 0,
        "все три раздела в поставке есть"
    );
}

/// Что реально содержит шипнутая колонка `direction` (замер, не предположение) — доказательство для
/// `logic::spawn_runtime::resolve_direction` («ни одна шипнутая таблица не доходит до sentinel
/// пустой ячейки») и `logic::facing::facing_degrees_from_clock_hour` («ни одному шипнутому концу не
/// нужны гарды `> 12` / `== 0`»). **Ноль из 725 записей оставляют `direction` пустым**: «пустой»
/// шестой столбец в `grep` — строки-заполнители в хвосте файла (в `service.txt` 18), которые
/// `logic::table::Table` отбрасывает до `SpawnEntry`; тест считает ЗАПИСИ. Sentinel не мёртв:
/// `logic::squad::land` идёт этой веткой для каждого перевозимого бойца и обязан давать готовый
/// хранимый курс (`0.0`, вдоль `-Y`), не сырой час.
#[test]
fn every_shipped_direction_cell_is_a_nonempty_clock_face_inside_one_to_twelve() {
    let Some(assets) = assets() else { return };
    let tables = spawn_tables(&assets);
    assert_eq!(tables.len(), shipped_spawn_files(&assets).len());

    let mut entries = 0usize;
    let mut empty_cells: Vec<String> = Vec::new();
    let mut endpoints = 0usize;
    for (level, table) in &tables {
        for entry in &table.entries {
            entries += 1;
            let cell = entry.direction.trim();
            if cell.is_empty() {
                empty_cells.push(format!("{level} record {}", entry.record));
                continue;
            }
            for group in cell.split(',') {
                for token in group
                    .split(|character: char| !(character.is_ascii_digit() || character == '.'))
                    .filter(|token| !token.is_empty())
                {
                    let hour: f32 = token.parse().unwrap_or_else(|_| {
                        panic!("{level} record {}: {token:?} is not a number", entry.record)
                    });
                    assert!(
                        (1.0..=12.0).contains(&hour),
                        "{level} record {}: clock hour {hour} outside 1..=12 -- the `> 12` / \
                         `== 0` guards would now be load-bearing on shipped data",
                        entry.record
                    );
                    endpoints += 1;
                }
            }
        }
    }
    assert_eq!(
        entries,
        raw_shape(&assets).total(),
        "the corpus's own entry count"
    );
    assert!(
        empty_cells.is_empty(),
        "no shipped entry may leave `direction` empty, found {}: {empty_cells:?}",
        empty_cells.len()
    );
    assert!(
        endpoints >= entries,
        "у каждой записи хотя бы один конец циферблата: {endpoints} на {entries} записей"
    );
}

#[test]
fn ai_txt_parses_with_no_duplicate_labels() {
    let Some(assets) = assets() else { return };
    let ai = AiTable::load(&assets).expect("ai.txt must parse");
    let bytes = assets
        .asset_bytes("scripts/spawn/ai.txt")
        .expect("ai.txt must be readable");
    assert_eq!(
        ai.len(),
        spawn_raw::ai_rows(&bytes),
        "метка на каждую строку ai.txt"
    );
    assert!(ai.get("p_p").is_some());
    assert!(
        ai.get("randomNPC").is_none(),
        "randomNPC is a `type` value, not a `label`"
    );
}

#[test]
fn every_spawn_table_has_a_matching_shipped_level_and_grid() {
    let Some(assets) = assets() else { return };
    // СВОЙ обход каталога `Scripts/Spawn`, независимо от `shipped_levels`: файл спавна без пары
    // `.grid` (и наоборот) проявился бы расхождением, а не молча не обходился; общий только фильтр
    // «шипнутый корпус» — без него попадают `Spawn/h_sandbox.txt` и AppleDouble-двойники.
    let spawn_files = shipped_spawn_files(&assets);
    assert!(!spawn_files.is_empty(), "таблицы спавна в поставке есть");

    let grids = shipped_levels(&assets);
    // Оба списка приводятся к нижнему регистру И ПЕРЕСОРТИРУЮТСЯ после (не до): два шипнутых грида
    // (`Cityhall`, `Freezone`) расходятся регистром с написанием таблицы спавна (правило регистра
    // из `levels.rs`/`logic_grid.rs`), а сортировка исходного списка поставила бы заглавные перед
    // всеми строчными (ASCII `'C'` < `'a'`) и молча переставила бы только эти две записи.
    let lower_sorted = |names: &[String]| -> Vec<String> {
        let mut lowered: Vec<String> = names.iter().map(|name| name.to_ascii_lowercase()).collect();
        lowered.sort();
        lowered
    };
    assert_eq!(lower_sorted(&spawn_files), lower_sorted(&grids));
}

#[test]
fn every_people_section_name_exists_in_people_txt_and_nowhere_else() {
    let Some(assets) = assets() else { return };
    let people_names: BTreeSet<String> = load_logic_table(&assets, "people")
        .expect("people.txt")
        .rows()
        .filter_map(|row| row.get("sys_name").map(str::to_owned))
        .collect();
    let tech_names: BTreeSet<String> = load_logic_table(&assets, "tech")
        .expect("tech.txt")
        .rows()
        .filter_map(|row| row.get("sys_name").map(str::to_owned))
        .collect();

    let mut missing: Vec<String> = Vec::new();
    let mut only_via_tech: Vec<String> = Vec::new();
    for (level, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            if entry.section != Section::People {
                continue;
            }
            if people_names.contains(&entry.people) {
                continue;
            }
            if tech_names.contains(&entry.people) {
                only_via_tech.push(format!("{level}: {}", entry.people));
            } else {
                missing.push(format!("{level}: {}", entry.people));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "unresolved people-section names: {missing:?}"
    );
    // Measured fact: the "or tech.txt" fallback
    // is never actually exercised — every people-section name is in `people.txt` on its own.
    assert!(
        only_via_tech.is_empty(),
        "people-section names resolved only via tech.txt (should be none): {only_via_tech:?}"
    );
}

#[test]
fn every_vehicles_section_name_exists_in_tech_txt() {
    let Some(assets) = assets() else { return };
    let tech_names: BTreeSet<String> = load_logic_table(&assets, "tech")
        .expect("tech.txt")
        .rows()
        .filter_map(|row| row.get("sys_name").map(str::to_owned))
        .collect();

    let mut missing: Vec<String> = Vec::new();
    let mut checked = 0usize;
    for (level, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            if entry.section != Section::Vehicles {
                continue;
            }
            checked += 1;
            if !tech_names.contains(&entry.people) {
                missing.push(format!("{level}: {}", entry.people));
            }
        }
    }
    assert_eq!(checked, raw_shape(&assets).count(RawSection::Vehicles));
    assert!(missing.is_empty(), "unresolved vehicle names: {missing:?}");
}

#[test]
fn every_traders_section_name_is_a_trader_column_of_traders_txt() {
    let Some(assets) = assets() else { return };
    // traders.txt транспонирован: имена свойств идут вниз по первой колонке, одна ЗАПИСЬ
    // разобранной таблицы — один торговец, поэтому его личность — `row.get("sys_name")` (как
    // доктест `parse_transposed` в `logic::table`), НЕ `columns()[1..]` (это 165 ИМЁН свойств — от
    // `sys_name` до последнего торгуемого предмета: 164 записи, не 15 — отсюда соблазнительное, но
    // неверное чтение).
    let traders = kdgame::data::table::Table::parse_transposed(
        "traders.txt",
        &std::fs::read(assets.asset("Scripts/Logic/traders.txt")).expect("read traders.txt"),
    )
    .expect("traders.txt must parse");
    let trader_names: BTreeSet<&str> = traders
        .rows()
        .filter_map(|row| row.get("sys_name"))
        .collect();
    // Столько торговцев, сколько колонок у транспонированной таблицы после колонки имён свойств.
    let header_traders = String::from_utf8_lossy(
        &std::fs::read(assets.asset("Scripts/Logic/traders.txt")).expect("read traders.txt"),
    )
    .lines()
    .next()
    .map_or(0, |line| {
        line.split('\t')
            .skip(1)
            .filter(|cell| !cell.trim().is_empty())
            .count()
    });
    assert_eq!(trader_names.len(), header_traders);

    let mut missing: Vec<String> = Vec::new();
    let mut checked = 0usize;
    for (level, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            if entry.section != Section::Traders {
                continue;
            }
            checked += 1;
            if !trader_names.contains(entry.people.as_str()) {
                missing.push(format!("{level}: {}", entry.people));
            }
        }
    }
    assert_eq!(checked, raw_shape(&assets).count(RawSection::Traders));
    assert!(missing.is_empty(), "unresolved trader names: {missing:?}");
}

#[test]
fn every_zone_is_a_grid_region_on_the_same_level() {
    let Some(assets) = assets() else { return };
    let mut missing: Vec<String> = Vec::new();
    let mut checked = 0usize;
    for (level, table) in spawn_tables(&assets) {
        let grid = grid_for(&assets, &level);
        let regions: BTreeSet<&str> = grid.regions().into_keys().collect();
        for entry in &table.entries {
            checked += 1;
            if !regions.contains(entry.zone.as_str()) {
                missing.push(format!("{level}: zone {}", entry.zone));
            }
        }
    }
    assert_eq!(checked, raw_shape(&assets).total());
    assert!(
        missing.is_empty(),
        "spawn zones with no matching region: {missing:?}"
    );
}

#[test]
fn every_label_exists_in_ai_txt() {
    let Some(assets) = assets() else { return };
    let ai = AiTable::load(&assets).expect("ai.txt");
    let mut missing: Vec<String> = Vec::new();
    let mut checked = 0usize;
    for (level, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            checked += 1;
            if ai.get(&entry.label).is_none() {
                missing.push(format!("{level}: label {}", entry.label));
            }
        }
    }
    assert_eq!(checked, raw_shape(&assets).total());
    assert!(missing.is_empty(), "labels with no ai.txt row: {missing:?}");
}

#[test]
fn every_item_cell_reference_names_an_item_set_that_exists() {
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    // Existence, not parseability — the same distinction `logic_items.rs`'s own container gate
    // draws, because a container may still name one of the two records the original itself cannot
    // parse (`set_body`/`set_knee_left`).
    let mut known: BTreeSet<String> = sets.iter().map(|set| set.name.clone()).collect();
    known.extend(
        sets.diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.name.clone()),
    );

    let mut missing: Vec<String> = Vec::new();
    let (mut tilde_cells, mut plus_cells, mut fixed_cells) = (0usize, 0usize, 0usize);
    for (level, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            for cell in item_cells(entry) {
                match cell {
                    ItemCell::Choice(_) => tilde_cells += 1,
                    ItemCell::All(_) => plus_cells += 1,
                    ItemCell::Fixed(_) => fixed_cells += 1,
                    ItemCell::Empty => {}
                }
                for reference in item_cell_references(cell) {
                    if !known.contains(reference) {
                        missing.push(format!("{level}: {reference}"));
                    }
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "item cells naming no item set: {missing:?}"
    );
    // Оба оператора читаются ровно там, где они стоят в тексте.
    let raw = raw_shape(&assets);
    assert_eq!((tilde_cells, plus_cells), (raw.tilde_cells, raw.plus_cells));
    assert!(
        tilde_cells > 0 && plus_cells > 0,
        "оба оператора в поставке есть"
    );
    assert!(
        fixed_cells > 100,
        "expected plenty of bare item references, found {fixed_cells}"
    );
}

#[test]
fn choice_cells_resolve_deterministically_from_an_injected_index() {
    // Not a corpus measurement: proves `ItemCell::resolve` is a pure function of the cell and the
    // caller's `pick`, on real shipped `(~ …)` cells rather than only the synthetic ones in
    // `spawn.rs`'s own unit tests.
    let Some(assets) = assets() else { return };
    let mut choice_cell: Option<ItemCell> = None;
    'search: for (_, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            for cell in item_cells(entry) {
                if let ItemCell::Choice(options) = cell {
                    if options.len() > 1 {
                        choice_cell = Some(cell.clone());
                        break 'search;
                    }
                }
            }
        }
    }
    let cell = choice_cell.expect("the corpus has at least one multi-option (~ …) cell");
    let ItemCell::Choice(options) = &cell else {
        unreachable!()
    };
    // Always picking index 0 must always yield the first option's resolution, on every call.
    let first_a = cell.resolve(&mut |_| 0);
    let first_b = cell.resolve(&mut |_| 0);
    assert_eq!(first_a, first_b);
    let expected = match &options[0] {
        Some(name) => vec![name.clone()],
        None => Vec::new(),
    };
    assert_eq!(first_a, expected);
}

#[test]
fn phase_and_quantity_and_dont_spawn_read_within_their_measured_ranges() {
    let Some(assets) = assets() else { return };
    let (mut min_quantity, mut max_quantity) = (u32::MAX, 0u32);
    let mut empty_phase = 0usize;
    let mut dont_spawn = 0usize;
    let mut max_phase_component = 0u32;
    for (_, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            min_quantity = min_quantity.min(entry.quantity);
            max_quantity = max_quantity.max(entry.quantity);
            if entry.phase.is_empty() {
                empty_phase += 1;
            }
            max_phase_component =
                max_phase_component.max(entry.phase.iter().copied().max().unwrap_or(0));
            if entry.dont_spawn_if_no_space {
                dont_spawn += 1;
            }
        }
    }
    let raw = raw_shape(&assets);
    assert!(
        min_quantity >= 1,
        "количество записи не меньше 1, найдено {min_quantity}"
    );
    assert_eq!(max_quantity, raw.max_quantity);
    assert_eq!(empty_phase, raw.empty_phase);
    assert_eq!(dont_spawn, raw.dont_spawn);
    assert_eq!(
        max_phase_component, raw.max_phase,
        "highest campaign phase referenced"
    );
}

#[test]
fn team_is_populated_for_people_and_vehicles_and_always_blank_for_traders() {
    let Some(assets) = assets() else { return };
    let mut blank_team_by_section: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, table) in spawn_tables(&assets) {
        for entry in &table.entries {
            if entry.team.is_empty() {
                let key = match entry.section {
                    Section::People => "people",
                    Section::Vehicles => "vehicles",
                    Section::Traders => "traders",
                };
                *blank_team_by_section.entry(key).or_insert(0) += 1;
            }
        }
    }
    let mut counts: Vec<(&str, usize)> = blank_team_by_section.into_iter().collect();
    counts.sort();
    // Пустую команду оставляют только торговцы — все до одного.
    assert_eq!(
        counts,
        [("traders", raw_shape(&assets).count(RawSection::Traders))]
    );
}
