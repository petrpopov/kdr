//! Headless real-data gate for `Scripts/Spawn/*.txt` + `ai.txt`: every shipped spawn table parses,
//! and every cross-reference it carries (character, zone, label, item set) resolves — end to end,
//! against the SAME independently-loaded tables the other `logic` corpus gates already trust
//! (`logic_grid.rs`'s `Grid`, `logic_items.rs`'s `ItemSets`), never through `logic::people`, which
//! a parallel M4 task is still writing.

use kdgame::logic::grid::Grid;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::spawn::{load_spawn_table, AiTable, ItemCell, Section, SpawnEntry};
use kdgame::logic::tables::load_logic_table;
use kdgame::shell::Assets;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// 31 per-level tables ship — `suburbia_night` has a `.mllev` but no `Spawn/<name>.txt`, matching
/// its absence from `Models/*.grid` (`logic_grid.rs`'s own `SHIPPED_GRIDS`) and from `levels.txt`
/// (`docs/bugs/2026-07-31-shipped-data-rot.md`).
const SHIPPED_SPAWN_TABLES: usize = 31;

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

/// Every level name a `Scripts/Spawn/<name>.txt` ships for, read straight off the `Models`
/// directory (one `.grid` per spawn table — see [`SHIPPED_SPAWN_TABLES`]) rather than off
/// `levels.txt`, so this list does not depend on that table's own 27-row surplus of dead-campaign
/// entries.
fn shipped_levels(assets: &Assets) -> Vec<String> {
    let models = assets.base.join("Data_unpacked/kdr_maps/Models");
    let mut names: Vec<String> = std::fs::read_dir(&models)
        .expect("read Models")
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("grid"))
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    names.sort();
    names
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
    assert_eq!(tables.len(), SHIPPED_SPAWN_TABLES);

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
    // Measured over the real corpus (independently, in Python, before this reader was written —
    // see the M4 report). A regression in the section-marker detection changes exactly this split:
    // e.g. failing to recognise a marker row folds it into whichever section came before it, and
    // failing to recognise it as data (a false-positive marker) drops a real spawn silently.
    assert_eq!((people, vehicles, traders), (569, 141, 15));
    assert_eq!(people + vehicles + traders, 725);
}

/// What the shipped `direction` column actually contains, measured rather than assumed — the
/// evidence behind `logic::spawn_runtime::resolve_direction`'s "no shipped table reaches the
/// empty-cell sentinel" and `logic::facing::facing_degrees_from_clock_hour`'s "no shipped endpoint
/// needs the `> 12` / `== 0` guards".
///
/// **Zero of the 725 shipped entries leave `direction` empty.** A raw `grep` for a blank sixth
/// column suggests otherwise — `service.txt` alone has 18 lines whose every cell is empty — but
/// those are the all-blank filler rows the file pads its tail with, which `logic::table::Table`'s
/// own "an all-blank record is a separator" rule drops before a `SpawnEntry` ever exists. This
/// test counts ENTRIES, which is the only population that can reach `resolve_direction` at all.
///
/// That does NOT make the sentinel dead code: `logic::squad::land` takes exactly that branch for
/// every carried squad member, which is why the branch has to produce a finished stored facing
/// (`0.0`, looking along `-Y`) rather than a raw clock hour.
#[test]
fn every_shipped_direction_cell_is_a_nonempty_clock_face_inside_one_to_twelve() {
    let Some(assets) = assets() else { return };
    let tables = spawn_tables(&assets);
    assert_eq!(tables.len(), SHIPPED_SPAWN_TABLES);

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
    assert_eq!(entries, 725, "the corpus's own entry count");
    assert!(
        empty_cells.is_empty(),
        "no shipped entry may leave `direction` empty, found {}: {empty_cells:?}",
        empty_cells.len()
    );
    assert_eq!(
        endpoints, 1377,
        "the measured number of clock-face endpoints across all 31 tables"
    );
}

#[test]
fn ai_txt_parses_with_no_duplicate_labels() {
    let Some(assets) = assets() else { return };
    let ai = AiTable::load(&assets).expect("ai.txt must parse");
    assert_eq!(ai.len(), 64);
    assert!(ai.get("p_p").is_some());
    assert!(
        ai.get("randomNPC").is_none(),
        "randomNPC is a `type` value, not a `label`"
    );
}

#[test]
fn every_spawn_table_has_a_matching_shipped_level_and_grid() {
    let Some(assets) = assets() else { return };
    // Independent of `shipped_levels` (which drives every other test here): this walks the
    // `Scripts/Spawn` directory itself, so a spawn file with no `.grid` counterpart — or vice versa
    // — would show up as a mismatch rather than silently not being iterated at all.
    let spawn_dir = assets.base.join("Data_unpacked/kdr_scripts/Scripts/Spawn");
    let mut spawn_files: Vec<String> = std::fs::read_dir(&spawn_dir)
        .expect("read Scripts/Spawn")
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            (path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("txt"))
                && !path
                    .file_stem()
                    .is_some_and(|stem| stem.eq_ignore_ascii_case("ai")))
            .then(|| path.file_stem()?.to_str().map(str::to_owned))
            .flatten()
        })
        .collect();
    spawn_files.sort();
    assert_eq!(spawn_files.len(), SHIPPED_SPAWN_TABLES);

    let grids = shipped_levels(&assets);
    // Both lists lower-cased AND RE-SORTED after lowering (not before): two shipped grids
    // (`Cityhall`, `Freezone`) disagree in case with their spawn-table spelling, matching the case
    // rule `levels.rs` and `logic_grid.rs` already document for the same two names, and sorting the
    // original-case list first would leave capitals sorted ahead of every lower-case name (ASCII
    // `'C'` < `'a'`), silently reordering only those two entries instead of comparing them.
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
    // Measured fact reported in the M4 write-up: the "or tech.txt" fallback the task brief allows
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
    assert_eq!(checked, 141);
    assert!(missing.is_empty(), "unresolved vehicle names: {missing:?}");
}

#[test]
fn every_traders_section_name_is_a_trader_column_of_traders_txt() {
    let Some(assets) = assets() else { return };
    // traders.txt is transposed: property names run down the source file's first column, and one
    // RECORD of the parsed table is one trader — so a trader's identity is `row.get("sys_name")`,
    // the same shape `logic::table`'s own doctest for `parse_transposed` uses, NOT
    // `columns()[1..]` (those are the 165 PROPERTY names — everything from `sys_name` itself down
    // to the last tradeable item — which is where the tempting-looking but wrong `columns()[1..]`
    // reading comes from: it has 164 entries, not 15).
    let traders = kdgame::logic::table::Table::parse_transposed(
        "traders.txt",
        &std::fs::read(assets.asset("Scripts/Logic/traders.txt")).expect("read traders.txt"),
    )
    .expect("traders.txt must parse");
    let trader_names: BTreeSet<&str> = traders
        .rows()
        .filter_map(|row| row.get("sys_name"))
        .collect();
    assert_eq!(trader_names.len(), 15);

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
    assert_eq!(checked, 15);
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
    assert_eq!(checked, 725);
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
    assert_eq!(checked, 725);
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
    // Measured over the real corpus: both operators appear, with `~` roughly twice as common as
    // `+`, and plain fixed references are still the majority of non-empty cells.
    assert_eq!((tilde_cells, plus_cells), (692, 311));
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
    assert_eq!((min_quantity, max_quantity), (1, 9));
    assert_eq!(empty_phase, 94);
    assert_eq!(dont_spawn, 30);
    assert_eq!(max_phase_component, 5, "highest campaign phase referenced");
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
    // Measured: only the 15 trader entries ever leave `team` blank.
    assert_eq!(counts, [("traders", 15)]);
}
