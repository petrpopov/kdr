//! Headless real-data gate for `Models/*.grid`: all 31 shipped tactical grids parse, and the
//! invariants the reader relies on hold on real data rather than on synthetic fixtures.

mod shipped_corpus;

use kdgame::logic::grid::Grid;
use shipped_corpus::{grids, models_dir, retain_shipped_levels, shipped_stems, SHIPPED_GRIDS};
use std::collections::BTreeSet;

#[test]
fn every_shipped_grid_parses_with_a_full_hex_field() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    assert_eq!(grids.len(), SHIPPED_GRIDS);
    for (level, grid) in &grids {
        assert_eq!(
            grid.hexes.len(),
            grid.width * grid.height,
            "{level}: hex count must match the Size header"
        );
        assert!(grid.width > 0 && grid.height > 0, "{level}: empty grid");
        assert_eq!(
            grid.hex_size, 1.0,
            "{level}: every shipped grid has pitch 1"
        );
    }
}

#[test]
fn every_hex_property_index_resolves_to_a_block() {
    let grids = grids();
    for (level, grid) in &grids {
        for (at, hex) in grid.hexes.iter().enumerate() {
            if let Some(index) = hex.property {
                assert!(
                    index < grid.properties.len(),
                    "{level}: hex {at} points at property {index} of {}",
                    grid.properties.len()
                );
            }
        }
    }
}

#[test]
fn spawn_zones_exist_and_are_addressed_by_name() {
    // The zone column of `Scripts/Spawn/<level>.txt` is a name; without these the spawn tables
    // have nothing to resolve against.
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let mut without_zones: Vec<&str> = Vec::new();
    for (level, grid) in &grids {
        if grid.regions().is_empty() {
            without_zones.push(level);
        }
    }
    // Every shipped grid names at least one zone — including the `*_temp` stubs, whose single
    // property block still carries one.
    assert!(
        without_zones.is_empty(),
        "grids without a single named zone: {without_zones:?}"
    );
    let h_house = grids
        .iter()
        .find(|(level, _)| level == "h_house")
        .map(|(_, grid)| grid)
        .expect("h_house.grid ships");
    let regions = h_house.regions();
    assert!(regions.contains_key("player"), "h_house has a player zone");
    assert!(
        regions.contains_key("bartolomiu"),
        "h_house has bartolomiu's zone, which its spawn table addresses"
    );
}

#[test]
fn maneuver_objects_name_mllev_placements() {
    // `ManObjName` is how a hex knows which door blocks it: the value equals the `Name` property
    // of an object placement in the level's `.mllev`, compared case-insensitively because the
    // original lower-cases the grid side on read (`sub_532750`).
    //
    // 168 of the corpus's 2162 references (7.8%) name an object that is NOT on the map at all —
    // whole families of them (`redhot` alone loses 17 `strlamp_*` and 12 `object*`). Those names
    // appear nowhere in the shipped data except the `.grid` itself, so this is a level-editing
    // leftover: the grid was baked against an older version of the map. It is harmless, because
    // passability is already baked into the hex costs and only the *dynamic* part of a hex needs
    // the object. The exact totals are asserted so that a reader regression — dropping the
    // lower-casing, say, which alone doubles the dead count to 302 — fails here instead of
    // silently unhooking doors.
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let maps = models_dir().parent().expect("maps root").join("Maps");
    let (mut references, mut dead, mut checked) = (0usize, 0usize, 0usize);
    for (level, grid) in &grids {
        let path = maps.join(format!("{level}.mllev"));
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let document = kdgame::level::document::LevelDocument::parse(level, &bytes)
            .unwrap_or_else(|error| panic!("{level}.mllev must parse: {error}"));
        let names: BTreeSet<String> = document
            .object_placements
            .iter()
            .filter_map(|placement| placement.name().map(str::to_ascii_lowercase))
            .collect();
        let referenced: BTreeSet<String> = grid
            .properties
            .iter()
            .map(|property| property.maneuver_object_name.clone())
            .filter(|name| !name.is_empty())
            .collect();
        references += referenced.len();
        dead += referenced.difference(&names).count();
        checked += 1;
    }
    assert_eq!(checked, SHIPPED_GRIDS);
    assert_eq!((references, dead), (2162, 168));
}

#[test]
fn doors_are_marked_by_dynamic_maneuverability_on_the_maneuver_object() {
    // A door is a maneuver object whose passability changes, and the shipped grids flag that with
    // the FIRST `DynamicManeuverability` — the one the file writes between `HeightObjName` and
    // `ManObjName`, which `Grid` calls `height_dynamic_maneuverability` after its file position.
    // M10 measured which of the two carries it (`h_house`'s `Door4`/`Door05` blocks read
    // `DynamicManeuverability:1` there and `:0` after `ManObjName`); the field this test reads has
    // always been the right one, only the comment named the wrong slot. If this ever reads 0
    // everywhere, the two same-named fields have been collapsed and the port lost doors.
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let dynamic: usize = grids
        .iter()
        .map(|(_, grid)| {
            grid.properties
                .iter()
                .filter(|property| {
                    property.height_dynamic_maneuverability != 0
                        && !property.maneuver_object_name.is_empty()
                })
                .count()
        })
        .sum();
    assert!(
        dynamic > 100,
        "expected hundreds of dynamic maneuver objects corpus-wide, found {dynamic}"
    );
}

/// M10: the OTHER `DynamicManeuverability` — the one after `ManObjName` — is `0` in every property
/// block of every shipped grid. `sub_532750` sorts a hex into one of two door registries on
/// exactly that field (`+16 != 0 && +32 == 0` versus `+16 != 0 && +32 != 0`), so the second
/// registry is empty on shipped data and a port needs only the first.
///
/// Pinned because it is the half of the pair that is easy to reach for by name and always answers
/// "no doors anywhere".
#[test]
fn the_maneuver_side_dynamic_maneuverability_is_zero_across_the_whole_corpus() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let nonzero: Vec<String> = grids
        .iter()
        .flat_map(|(level, grid)| {
            grid.properties
                .iter()
                .filter(|property| property.maneuver_dynamic_maneuverability != 0)
                .map(move |property| {
                    format!(
                        "{level}: {} = {}",
                        property.maneuver_object_name, property.maneuver_dynamic_maneuverability
                    )
                })
        })
        .collect();
    assert!(
        nonzero.is_empty(),
        "the ManObjName-side DynamicManeuverability is supposed to be 0 everywhere: {nonzero:?}"
    );
}

/// M10: **a closed door is not blocked by the `.grid`'s own edge costs.** 434 of the corpus's 1117
/// door hexes are fully passable in all six directions, so whatever shuts a door does it at
/// runtime, from the name→hexes registry `sub_532750` builds — not from the file this port reads.
///
/// This is the measurement behind the `r4` live run's "the special forces walked through a closed
/// door": the port applies the shipped costs faithfully and the shipped costs let them through.
/// Recon note `0x532750` has what is and is not recovered of the runtime half. Pinned so that a
/// future session that implements door state can see, in one number, what it is expected to
/// change — and so nobody re-diagnoses this as a passability-reading bug again.
#[test]
fn a_third_of_all_door_hexes_are_fully_passable_by_edge_cost_alone() {
    use kdgame::logic::hex::MOVE_BLOCK_THRESHOLD;
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let (mut door_hexes, mut fully_passable) = (0usize, 0usize);
    for (_, grid) in &grids {
        for hex in &grid.hexes {
            let Some(property) = grid.property_of(hex) else {
                continue;
            };
            if !property.maneuver_object_name.contains("door") {
                continue;
            }
            door_hexes += 1;
            if hex.costs.iter().all(|&cost| cost < MOVE_BLOCK_THRESHOLD) {
                fully_passable += 1;
            }
        }
    }
    assert_eq!(
        (door_hexes, fully_passable),
        (1117, 434),
        "the shipped corpus's door-hex passability changed"
    );
}

/// P2-17, the other half of the test above: the shipped grids are not the last word on a door's
/// edges. `sub_436100`'s tail runs `sub_437170` with the SHUT flag over every door's cells the
/// moment the level's entities are built, so what the pathfinder sees is the file's costs
/// overwritten by `Doors::seal_all`. Corpus-wide, the registry the original's own rule
/// (`prop+16 != 0 && prop+32 == 0`) selects holds 1797 doors over 7251 hexes; 6398 of those hexes
/// are fully passable as authored, and none of them is once the pass has run.
///
/// The numbers are pinned so a regression in either half is visible as a number rather than as an
/// AI walking through a door two milestones later.
#[test]
fn every_door_on_every_shipped_grid_is_shut_by_the_post_load_pass() {
    use kdgame::logic::doors::Doors;
    use kdgame::logic::hex::{SealedGrid, MOVE_BLOCK_THRESHOLD};
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let (mut doors_total, mut cells_total, mut passable_raw, mut passable_sealed) = (0, 0, 0, 0);
    let mut lifts: BTreeSet<String> = BTreeSet::new();
    let mut lifts_in_registry: Vec<String> = Vec::new();
    let mut lifts_named_as_objects: BTreeSet<String> = BTreeSet::new();
    for (level, grid) in &grids {
        let doors = Doors::from_grid(grid);
        doors_total += doors.len();
        let cells: Vec<(usize, usize)> = doors
            .cells()
            .names()
            .flat_map(|name| doors.cells().cells(name).to_vec())
            .collect();
        cells_total += cells.len();
        passable_raw += cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().all(|&c| c < MOVE_BLOCK_THRESHOLD))
            })
            .count();

        // Exactly the runtime order: parse -> `SealedGrid::seal` -> `seal_all` -> anything that
        // asks about passability.
        let mut sealed = SealedGrid::seal(grid.clone());
        doors.seal_all(sealed.door_edges_mut());
        for &(x, y) in &cells {
            let hex = sealed.hex(x, y).expect("a registered door hex exists");
            passable_sealed += hex
                .costs
                .iter()
                .filter(|&&c| c < MOVE_BLOCK_THRESHOLD)
                .count();
            // Both ends: no neighbour can step INTO the door hex either.
            for dir in 0..kdgame::logic::grid::EDGES {
                let Some(neighbour) = sealed.neighbour(x, y, dir) else {
                    continue;
                };
                assert!(
                    sealed.hexes[neighbour].costs[kdgame::logic::hex::opposite(dir)]
                        >= MOVE_BLOCK_THRESHOLD,
                    "{level}: hex {x},{y} is still enterable from direction {dir}"
                );
            }
        }

        // A lift names an object in `ManObjName` just like a door does, and is kept out of the
        // registry only by the maneuverability flag.
        let map_lifts: BTreeSet<String> = grid
            .properties
            .iter()
            .filter(|property| property.dynamic_height && !property.height_object_name.is_empty())
            .map(|property| property.height_object_name.clone())
            .collect();
        for lift in &map_lifts {
            if grid
                .properties
                .iter()
                .any(|property| &property.maneuver_object_name == lift)
            {
                lifts_named_as_objects.insert(lift.clone());
            }
            if doors.cells().names().any(|name| name == lift) {
                lifts_in_registry.push(format!("{level}: {lift}"));
            }
        }
        lifts.extend(map_lifts);
    }
    assert_eq!(
        (doors_total, cells_total, passable_raw, passable_sealed),
        (1797, 7251, 6398, 0),
        "door registry / authored passability / passability after the post-load pass"
    );
    // Not vacuous: those four lift names really are written as `ManObjName` somewhere, so the
    // unfiltered "any named object is a door" rule this replaced really did swallow them.
    assert_eq!(
        lifts.iter().map(String::as_str).collect::<Vec<_>>(),
        ["lift", "lift1", "police_lift", "radarlift"]
    );
    assert_eq!(lifts_named_as_objects, lifts);
    assert!(
        lifts_in_registry.is_empty(),
        "lifts must not be doors: {lifts_in_registry:?}"
    );
}

/// ⭐ The blocker itself, in numbers: `h_house` is unwalkable until somebody opens `Door05`.
///
/// The load order the scene runs is parse → [`SealedGrid::seal`] →
/// [`kdgame::logic::doors::Doors::seal_all`] (`sub_436100`'s tail). Measured here from hex `2567`
/// — a real `h_house` body's own hex, the one `GameScene::debug_sealed_grid`'s doc and
/// `tests/logic_stance.rs` both quote:
///
/// | grid | reachable | what it means |
/// |---|---|---|
/// | file + `seal_solid_hexes` | **2168** | what `tests/logic_path.rs` pins for this map |
/// | + `seal_all` | **46** | every registered object shut, nothing able to open one |
/// | ONLY `door05` shut | **84** | that one placement, on ONE cell, is worth **2084** hexes |
/// | `seal_all` + `toggle("door05")` | **1834** | the use command gives **1788** of them back |
///
/// The last two rows are two different questions and both are worth pinning: `door05` cuts the map
/// in half by itself (2168 → 84), and opening it out of the fully-shut state does NOT restore the
/// whole 2122, because 334 hexes sit behind other shut objects — which the same command opens, one
/// at a time. That is the port's answer to "why is the level a closet", and its regression guard.
///
/// `Doors::toggle` (`Entity::Toggle`, `sub_4370F0`) is what the player's own use command reaches
/// (`docs/audit/recon-doors-open.md`), and it must give the map back and then take it away again:
/// unlike `force_open` it has no once-only latch, so opening and shutting are the same call twice.
#[test]
fn a_used_door_gives_h_house_its_map_back() {
    use kdgame::logic::doors::{write_edges, Doors};
    use kdgame::logic::hex::SealedGrid;
    use kdgame::logic::path::PassField;

    let path = models_dir().join("h_house.grid");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("skip: {} unavailable", path.display());
        return;
    };
    let load = || {
        let grid = Grid::parse("h_house", &bytes).expect("h_house.grid parses");
        assert_eq!(grid.hexes.len(), 4389);
        SealedGrid::seal(grid)
    };
    // The hex a real `h_house` body stands on (see this test's own doc), not an arbitrary index.
    let start = 2567usize;
    let reachable = |sealed: &SealedGrid| {
        PassField::compute(sealed, start, |_| None)
            .reachable(u32::MAX)
            .count()
    };

    let mut sealed = load();
    let mut doors = Doors::from_grid(&sealed);
    assert_eq!(
        reachable(&sealed),
        2168,
        "the FILE's own costs: what the map looks like before any entity is built"
    );

    // `door05` on its own, with nothing else shut -- this is the whole blocker in one line.
    {
        let mut alone = load();
        let cells = doors.cells().cells("door05").to_vec();
        assert_eq!(cells.len(), 1, "one cell, and it halves the map");
        write_edges(alone.door_edges_mut(), &cells, false);
        assert_eq!(
            (reachable(&alone), 2168 - reachable(&alone)),
            (84, 2084),
            "ONE placement on ONE cell cuts 2084 hexes off this map"
        );
    }

    // `sub_436100`'s tail -- every registered passage-blocking object shuts its own cells.
    doors.seal_all(sealed.door_edges_mut());
    let shut = reachable(&sealed);
    assert_eq!(
        shut, 46,
        "with every door shut and no way to open one, h_house is a closet"
    );

    // ...and the player uses `Door05`. `Entity::Toggle` -> `DoorProperty::Toggle` -> `sub_4370A0`
    // -> `sub_437170`, the same six edges `seal_all` just wrote.
    assert!(
        doors.is_usable("Door05", Some("uo_wooddoor")),
        "Door05 is in the registry, and its .mllev carries `use uo_wooddoor`"
    );
    assert_eq!(
        doors.toggle("Door05", sealed.door_edges_mut(), 0.0),
        Some(true),
        "the object is registered, so the toggle lands"
    );
    let opened = reachable(&sealed);
    assert_eq!(
        (opened, opened - shut),
        (1834, 1788),
        "one use command hands the map back; the 334 hexes still missing are behind OTHER shut \
         objects, which the same command opens one at a time"
    );

    // The difference from `force_open` that has to survive: no latch, and it closes again.
    assert_eq!(
        doors.toggle("door05", sealed.door_edges_mut(), 0.0),
        Some(false)
    );
    assert_eq!(
        reachable(&sealed),
        shut,
        "shutting it again puts the map back exactly where the post-load pass left it"
    );
    assert_eq!(
        doors.toggle("DOOR05", sealed.door_edges_mut(), 0.0),
        Some(true)
    );
    assert_eq!(reachable(&sealed), opened, "and it opens a second time");
    assert_eq!(
        doors.get("door05").map(|door| door.forced),
        Some(false),
        "`sub_4370F0` never touches the persistent `+400` flag"
    );
}

/// Levels whose `.mllev` ships, i.e. the ones a transition can actually reach.
///
/// Идёт через `shipped_corpus`: перечисление каталога иначе подхватило бы `h_sandbox.mllev`
/// песочницы и AppleDouble-двойники macOS, и золотые числа корпуса ниже разъехались бы.
fn shipped_levels() -> Vec<String> {
    let maps = models_dir().parent().expect("maps root").join("Maps");
    shipped_stems(&maps, "mllev")
}

fn level_table() -> Option<kdgame::logic::levels::LevelTable> {
    let base = models_dir().parent()?.parent()?.parent()?.to_path_buf();
    if !base.is_dir() {
        return None;
    }
    let mut table =
        kdgame::logic::levels::LevelTable::load(&kdgame::shell::Assets::new(base)).ok()?;
    retain_shipped_levels(&mut table);
    Some(table)
}

#[test]
fn joint_bits_are_the_crossing_point_numbers_the_level_table_declares() {
    // The claim: `Joint` is a slot number as a bitmask, and a grid carries exactly the slots its
    // `levels.txt` row occupies — `exit_N` and `entry_N` together, gaps included.
    use kdgame::logic::transitions::CrossingPoints;

    let grids = grids();
    let Some(table) = level_table() else { return };
    if grids.is_empty() {
        return;
    }
    let mut mismatches: Vec<String> = Vec::new();
    for (level, grid) in &grids {
        let Some(row) = table.get(level) else {
            continue;
        };
        let declared: BTreeSet<u8> = row
            .exits
            .iter()
            .zip(row.entries.iter())
            .enumerate()
            .filter(|(_, (exit, entry))| exit.is_some() || entry.is_some())
            .map(|(index, _)| index as u8 + 1)
            .collect();
        let present: BTreeSet<u8> = CrossingPoints::from_grid(grid).numbers().collect();
        if declared != present {
            mismatches.push(format!("{level}: table {declared:?} vs grid {present:?}"));
        }
    }
    // `hall` is the sole exception, and not a real one: its grid IS `hall_temp`'s (same 47×52
    // field), so it carries that level's five points while its own row occupies four.
    assert_eq!(
        mismatches,
        ["hall: table {1, 3, 4, 5} vs grid {1, 2, 3, 4, 5}"]
    );
}

#[test]
fn every_shipped_transition_lands_the_party_on_real_hexes() {
    // End to end: for each A → B the party has somewhere to appear, and that patch is big enough
    // for a full six-character party.
    use kdgame::logic::transitions::{arrival, CrossingPoints};

    let grids = grids();
    let Some(table) = level_table() else { return };
    if grids.is_empty() {
        return;
    }
    let points: std::collections::BTreeMap<&str, CrossingPoints> = grids
        .iter()
        .map(|(level, grid)| (level.as_str(), CrossingPoints::from_grid(grid)))
        .collect();
    let shipped = shipped_levels();

    let (mut crossings, mut with_arrival, mut two_way, mut too_small) = (0, 0, 0, Vec::new());
    let mut without_arrival: Vec<String> = Vec::new();
    for source in &shipped {
        let Some(row) = table.get(source) else {
            continue;
        };
        for destination in row.exits.iter().flatten() {
            if !shipped.iter().any(|name| name == destination) {
                continue;
            }
            crossings += 1;
            let Some(crossing) = arrival(&table, destination, source) else {
                without_arrival.push(format!("{source} -> {destination}"));
                continue;
            };
            with_arrival += 1;
            if crossing.leads_back {
                two_way += 1;
            }
            // Grid file names differ in case from the map names for two levels.
            let Some((_, patch)) = points
                .iter()
                .find(|(level, _)| level.eq_ignore_ascii_case(destination))
            else {
                continue;
            };
            let hexes = patch.hexes(crossing.point).len();
            if hexes < 6 {
                too_small.push(format!(
                    "{source} -> {destination} point {}: {hexes} hexes",
                    crossing.point
                ));
            }
        }
    }
    assert_eq!((crossings, with_arrival, two_way), (87, 80, 70));
    // The ones without an arrival point are all exits OUT of the `*_temp` stub levels, whose
    // destinations never name them back.
    without_arrival.sort();
    assert_eq!(
        without_arrival,
        [
            "hall_temp -> club_out",
            "hall_temp -> crossroad",
            "hall_temp -> cybercenter",
            "lift_temp -> bar",
            "lift_temp -> gigamarket",
            "lift_temp -> science",
            "spaceport_temp -> crossroad",
        ]
    );
    // Every landing patch fits a full party; the smallest in the corpus is exactly six hexes.
    assert!(
        too_small.is_empty(),
        "landing patches too small: {too_small:?}"
    );
}

// =============================================================================================
// ⭐ Волна 4: РАСШИРЕННЫЙ допуск реестра проходимости.
//
// Вердикт диза `sub_532750` (кэш `~/.cache/kdr-recon/kdgame/code/00532750_sub_532750.c`,
// SHA-256 копии = шипнутому exe): `+16`/`+32` записи свойств — сами байты двух
// `DynamicManeuverability` (`istream >>` + `v != 0`), имя — строка `+20`; реестр A admittит
// только `+16 != 0 && +32 == 0`. НЕфлагированные `ManObjName`-блоки размещённой мебели
// (GarbageSack01, CartonBox_08-след, TechBox_04/WoodBox_07 Freezone) у оригинала не
// admittятся никуда, и файл оставляет их проходимыми — «сквозь помойные баки», «Лорис
// сквозь коробки». Данные — дыра, не движок: сцена строит реестр расширенным допуском
// [`DoorCells::from_grid_admitting`] (имя в расстановках + не лифт + след ≤ 16 гексов),
// оригинальное правило живёт в [`Doors::from_grid`] и гейтится тестом выше (1797/7251).
// =============================================================================================

/// Кладезь имён расстановок уровня — то, что сцена передаёт расширенному допуску.
fn placed_names(level: &str) -> std::collections::BTreeSet<String> {
    use kdgame::level::document::LevelDocument;
    let base = std::path::PathBuf::from(
        std::env::var_os("KDR_GAME_DIR")
            .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
    );
    let path = base.join(format!("Data_unpacked/kdr_maps/Maps/{level}.mllev"));
    let Ok(bytes) = std::fs::read(&path) else {
        return std::collections::BTreeSet::new();
    };
    let Ok(document) = LevelDocument::parse(level, &bytes) else {
        return std::collections::BTreeSet::new();
    };
    document
        .object_placements
        .iter()
        .filter_map(|placement| placement.name())
        .map(|name| name.trim().to_ascii_lowercase())
        .collect()
}

/// ⭐ Баг владельца #7 (2026-09-24): имена РАЗМЕЩЕНИЙ-ДВЕРЕЙ уровня — то, что сцена
/// ПЕРЕДАЁТ расширенному допуску как исключение ([`kdgame::logic::doors::Doors::
/// from_grid_admitting_excluding`]). Предикат — [`kdgame::logic::objects::LevelObject::
/// is_door`]: дверной `use`-тип или «door» в мешe/имени.
fn door_placement_names(level: &str) -> std::collections::BTreeSet<String> {
    use kdgame::level::document::LevelDocument;
    use kdgame::logic::objects::LevelObject;
    let base = std::path::PathBuf::from(
        std::env::var_os("KDR_GAME_DIR")
            .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
    );
    let path = base.join(format!("Data_unpacked/kdr_maps/Maps/{level}.mllev"));
    let Ok(bytes) = std::fs::read(&path) else {
        return std::collections::BTreeSet::new();
    };
    let Ok(document) = LevelDocument::parse(level, &bytes) else {
        return std::collections::BTreeSet::new();
    };
    document
        .object_placements
        .iter()
        .map(LevelObject::from_placement)
        .filter(|object| object.is_door() && !object.name.is_empty())
        .map(|object| object.name)
        .collect()
}

/// Корпусные числа РАСШИРЕННОГО реестра (золотые числа замера волны 4):
/// суммарные `doors.len()` по уровням и суммарные клетки. Расширенный допуск
/// добавляет нефлагированные следы размещённой мебели; кисти (мусорный дефолт-блок
/// `msglass_8` h_house на 4051 гекс) отсечены потолком 16, двери-проёмы — исключением
/// бага 7 (живая сцена передаёт [`door_placement_names`]).
#[test]
fn the_widened_registry_adopts_the_placed_furniture_footprints() {
    use kdgame::logic::doors::{Doors, WIDENED_MAX_CELLS};
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    assert_eq!(WIDENED_MAX_CELLS, 16);
    let (mut doors_total, mut cells_total) = (0usize, 0usize);
    let mut msglass_8_cells = 0usize;
    for (level, grid) in &grids {
        let placed = placed_names(level);
        if placed.is_empty() {
            continue;
        }
        let doors = Doors::from_grid_admitting_excluding(grid, &door_placement_names(level));
        doors_total += doors.len();
        for name in doors.cells().names() {
            let cells = doors.cells().cells(name).len();
            cells_total += cells;
            if name == "msglass_8" {
                msglass_8_cells += cells;
            }
        }
    }
    // Мусорный дефолт-блок h_house/h_sandbox (ManObjName:MSGlass_8 на 4051 гекс, из них
    // 1855 — проходимый пол комнат) НЕ должен войти в реестр ни целиком, ни частично.
    assert_eq!(
        msglass_8_cells, 0,
        "кисть msglass_8 не мебель: её след не admittится"
    );
    assert_eq!(
        (doors_total, cells_total),
        (2055, 8481),
        "волна 4-хвост + баг 7: расширенный реестр = оригинальные 1797/7251 плюс следы \
         ТОЛЬКО чистых имён (двойные имена — с флагированной частью на той же карте — \
         своим нефлагированным следом рвали живые проходы: weaponcase_07/09 china_town \
         под спавном kdr83, garbcontainersmall04 h_house у площади Бартоломиу; замер \
         2026-09-22) МИНУС дверные проёмы (5 имён / 16 клеток на 4 картах корпуса: edoor \
         h_house, door01/doorlast command, door_08 suburbia, door_device03 sewer — баг \
         владельца #7, 2026-09-24; вне корпуса то же правило снимает edoor песочницы \
         h_sandbox). Имена не сдвинулись против 4-хвоста: двойное имя остаётся \
         в реестре флагированными клетками"
    );
}

/// Приёмка волны 4 (h_house): мусорный бак `GarbageSack01` и след `CartonBox_08` —
/// ЗАПЕЧАТАНЫ после загрузочного прохода, хотя в файле их рёбра проходимы. Гексы сняты
/// python-парсом файла: GarbageSack01 — единственный гекс (29,14); CartonBox_08 несёт
/// флагированный блок (в реестре и до волны) и нефлагированный след из двух гексов.
#[test]
fn h_house_garbage_sack_and_carton_footprints_are_sealed() {
    use kdgame::logic::doors::Doors;
    use kdgame::logic::hex::{SealedGrid, MOVE_BLOCK_THRESHOLD};
    let base = std::path::PathBuf::from(
        std::env::var_os("KDR_GAME_DIR")
            .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
    );
    let Ok(bytes) = std::fs::read(base.join("Data_unpacked/kdr_maps/Models/h_house.grid")) else {
        eprintln!("skip: h_house.grid unavailable");
        return;
    };
    let grid = Grid::parse("h_house", &bytes).expect("h_house.grid parses");
    let mut doors = Doors::from_grid_admitting_excluding(&grid, &door_placement_names("h_house"));
    // В расширенном реестре бак на месте (чистое имя — расширение его берёт); в
    // оригинальном (from_grid) бак отсутствует вовсе — это и была дыра.
    assert!(doors.cells().cells("garbagesack01").len() == 1);
    // CartonBox_08 — ДВОЙНОЕ имя (флагированный блок 4 гекса + нефлагированный след
    // (34,21)/(34,22)): след выбыл по правилу двойных имён волны 4-хвост (след двойного
    // имени запечатывал живой проход, см. corpus-числа выше), в реестре остаётся
    // флагированное тело — оно в реестре и до волны, запечатано им же.
    assert!(doors.cells().cells("cartonbox_08").len() >= 4);
    let plain = Doors::from_grid(&grid);
    assert!(
        plain.cells().cells("garbagesack01").is_empty(),
        "оригинальный допуск бак НЕ admittит — расхождение волны 4"
    );

    let mut sealed = SealedGrid::seal(grid.clone());
    doors.seal_all(sealed.door_edges_mut());
    let sealed_solid = |x: usize, y: usize| {
        let hex = sealed.hex(x, y).expect("гекс на карте");
        hex.costs.iter().all(|&cost| cost >= MOVE_BLOCK_THRESHOLD)
    };
    assert!(
        sealed_solid(29, 14),
        "гекс (29,14) GarbageSack01 непроходим"
    );
    for &(x, y) in doors.cells().cells("cartonbox_08") {
        assert!(
            sealed_solid(x, y),
            "гекс ({x},{y}) CartonBox_08 непроходим (след+флаг)"
        );
    }
    // Разрушение освобождает: force_open — тот же хвост, что зовёт destroy_object.
    assert!(doors.force_open("garbagesack01", sealed.door_edges_mut()));
    let hex = sealed.hex(29, 14).expect("гекс на карте");
    assert!(
        hex.costs.iter().all(|&cost| cost < MOVE_BLOCK_THRESHOLD),
        "разрушенный бак не держит гекс"
    );
}

/// Приёмка волны 4 (Freezone): коробочный штабель у каморки (TechBox_04/WoodBox_07 —
/// нефлагированные следы) запечатывается расширенным допуском, открывается кликом
/// (toggle), а `destruct(depot01a)` поднимает запечатку решётки ПО СЛЕДУ РАЗМЕЩЕНИЯ:
/// клетка решётки зовётся `griddoor`, именем размещения реестр не отвечает — и путь
/// Томаса (377 → 1477) стоял запертым (run.log:2786).
#[test]
fn freezone_box_stack_seals_and_the_depot01a_traced_grille_opens_tomass_way() {
    use kdgame::logic::doors::{write_edges, Doors};
    use kdgame::logic::hex::{SealedGrid, MOVE_BLOCK_THRESHOLD};
    use kdgame::logic::path::PassField;
    use kdgame::logic::registry::TEAM_PLAYER_SQUAD;

    let base = std::path::PathBuf::from(
        std::env::var_os("KDR_GAME_DIR")
            .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
    );
    let Ok(bytes) = std::fs::read(base.join("Data_unpacked/kdr_maps/Models/Freezone.grid")) else {
        eprintln!("skip: Freezone.grid unavailable");
        return;
    };
    let grid = Grid::parse("Freezone", &bytes).expect("Freezone.grid parses");
    let mut doors = Doors::from_grid_admitting_excluding(&grid, &door_placement_names("Freezone"));
    // Решётка — ФЛАГИРОВАННАЯ клетка `griddoor` (реестр и до волны); её ключ — griddoor,
    // а не depot01a: lookup по имени размещения пуст. Вторая половина решётки (3,26) —
    // нефлагированный след ТОГО ЖЕ двойного имени: по правилу волны 4-хвост она выбыла
    // из реестра (проходима, как у оригинала); замок пути Томаса это не отпирает —
    // его держит флагированная половина (4,26) вместе с лабиринтом (ассерты ниже).
    assert_eq!(doors.cells().cells("griddoor").len(), 1);
    assert!(doors.cells().cells("depot01a").is_empty());
    // Нефлагированные следы штабеля вошли расширенным допуском. woodbox_07 — чистое
    // имя (6 гексов); techbox_04/woodbox_04 — двойные: в реестре их флагированные
    // тела (4 и 10), нефлагированные юбки (8 и 9 гексов) выбыли по правилу двойных
    // имён волны 4-хвост — проходы живы, штабель держат флагированные тела.
    assert_eq!(
        doors.cells().cells("woodbox_07").len(),
        6,
        "блок 229 несёт регион tomas — вне расширения"
    );
    assert!(doors.cells().cells("techbox_04").len() >= 4);
    assert!(doors.cells().cells("woodbox_04").len() >= 10);

    let mut sealed = SealedGrid::seal(grid.clone());
    doors.seal_all(sealed.door_edges_mut());
    let start = 377usize; // Томас, (5,27)
    let exit = 1477usize; // (21,7), зона moru_leave
    let reachable = |sealed: &SealedGrid, from: usize| {
        PassField::compute(sealed, from, |_| None)
            .reachable(u32::MAX)
            .count()
    };
    assert!(
        !PassField::compute(&sealed, start, |_| None)
            .reachable(u32::MAX)
            .any(|hex| hex == exit),
        "решётка заперта: 1477 недостижима из 377 (run.log:2786)"
    );

    // Открытие штабеля (кликом, use_permission — в сцене) освобождает клетки ящиков:
    // коридор Томаса заперт КУЧЕЙ кликабельных коробок (cartonbox_01..06, depot01/depot_s,
    // simplebox01, techbox_*), игроки открывают их по ходу игры. Расширенный допуск
    // открывает весь след каждого имени, а не только флагированные клетки.
    for name in [
        "cartonbox_01",
        "cartonbox_04",
        "cartonbox_05",
        "cartonbox_06",
        "depot01",
        "depot_s",
        "simplebox01",
        "techbox_01",
        "techbox_02",
        "techbox_03",
        "techbox_04",
        "woodbox_02",
        "woodbox_04",
        "woodbox_07",
    ] {
        assert!(
            doors.toggle(name, sealed.door_edges_mut(), 0.0).is_some(),
            "{name} в реестре — открывается"
        );
    }
    // В расширенном мире следы коробок запечатаны и открываются ЦЕЛИКОМ — дорожка через
    // коробочный alley освобождается самим открытием штабеля (игрок делает это по ходу
    // игры, KDR-76/85 click-цепочкой), решётка уже не нужна.
    assert!(
        PassField::compute(&sealed, start, |_| None)
            .reachable(u32::MAX)
            .any(|hex| hex == exit),
        "после открытия коробочного штабеля волна от 377 достигает 1477"
    );

    // destruct(depot01a): сцена снимает запечатку ПО СЛЕДУ РАЗМЕЩЕНИЯ — AABB → гексы →
    // открытые рёбра (тот же write_edges, что и force_open).
    let documents_path = base.join("Data_unpacked/kdr_maps/Maps/freezone.mllev");
    let document = kdgame::level::document::LevelDocument::parse(
        "freezone",
        &std::fs::read(&documents_path).expect("freezone.mllev читается"),
    )
    .expect("freezone разбирается");
    let grille = document
        .object_placements
        .iter()
        .find(|placement| {
            placement
                .property("Name")
                .is_some_and(|name| name.eq_ignore_ascii_case("depot01a"))
        })
        .expect("depot01a на карте");
    let object = kdgame::logic::objects::LevelObject::from_placement(grille);
    let (low, high) = object.box_aabb().expect("у решётки есть box_size");
    let traced: Vec<(usize, usize)> = (0..sealed.width)
        .flat_map(|x| (0..sealed.height).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            const TRACE_SLACK: f32 = 0.5;
            let [cx, cy, _] = sealed.hex(x, y).expect("гекс на карте").center;
            cx >= low[0] - TRACE_SLACK
                && cx <= high[0] + TRACE_SLACK
                && cy >= low[1] - TRACE_SLACK
                && cy <= high[1] + TRACE_SLACK
        })
        .collect();
    assert!(
        traced.contains(&(4, 26)),
        "след AABB решётки накрывает её клетку (4,26): {traced:?}"
    );
    write_edges(sealed.door_edges_mut(), &traced, true);
    let wave = PassField::compute(&sealed, start, |_| None)
        .reachable(u32::MAX)
        .any(|hex| hex == exit);
    assert!(
        wave,
        "после destruct(depot01a) волна от 377 достигает 1477 — Томас выходит"
    );
    let _ = (reachable, MOVE_BLOCK_THRESHOLD, TEAM_PLAYER_SQUAD);
}

/// ⭐ Баг владельца #7 (2026-09-24): дверные ПРОЁМЫ не запечатываются расширением.
/// Живые симптомы прогона run.log 2026-09-24: «нельзя зайти в жилой дом» h_house
/// (гексы 2026/1949/1952 недостижимы из 1954 — вход `edoor`, `use uo_maindoor`,
/// нефлагированный след из 3 клеток) и «нельзя пройти в левый коридор» штаб-квартиры
/// синдиката command (347/373/448 из 139 недостижимы — проём `door01`, декоративная
/// дверь без `use`, меш `comdoor1`). У оригинала оба проёма открыты ВСЕГДА: его
/// реестр (`sub_532750`) берёт только флаг, а у `edoor`/`door01` флага нет. Контраст —
/// правый/центральный коридоры command за ФЛАГИРОВАННЫМИ `door04`/`door14`: те
/// запечатаны до use, как в оригинале, и игрок их открыл.
#[test]
fn door_placements_stay_open_ways_not_walls() {
    use kdgame::logic::doors::Doors;
    use kdgame::logic::hex::SealedGrid;
    use kdgame::logic::path::PassField;

    let base = std::path::PathBuf::from(
        std::env::var_os("KDR_GAME_DIR")
            .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
    );
    // Тот же конвейер, что у сцены на загрузке: parse → seal_solid → реестр
    // (расширенный допуск МИНУС размещения-двери) → seal_all.
    let load = |level: &str| -> Option<(SealedGrid, Doors)> {
        let bytes =
            std::fs::read(base.join(format!("Data_unpacked/kdr_maps/Models/{level}.grid"))).ok()?;
        let grid = Grid::parse(level, &bytes).ok()?;
        let mut sealed = SealedGrid::seal(grid);
        let doors = Doors::from_grid_admitting_excluding(&sealed, &door_placement_names(level));
        doors.seal_all(sealed.door_edges_mut());
        Some((sealed, doors))
    };

    // h_house: игрок стоит на гексе 1954 у самого входа (живой прогон), дом за
    // проёмом edoor — гексы 2026/1949/1952 были «unreachable», теперь достижимы.
    let Some((h_house, doors)) = load("h_house") else {
        eprintln!("skip: h_house.grid unavailable");
        return;
    };
    let wave = PassField::compute(&h_house, 1954, |_| None);
    for target in [2026usize, 1949, 1952] {
        assert!(
            wave.distance(target).is_some(),
            "h_house: вход в жилой дом открыт — {target} достижим из 1954 (баг 7)"
        );
    }
    assert!(
        doors.cells().cells("edoor").is_empty(),
        "edoor — дверь-проём (uo_maindoor), не мебель: расширение её не берёт"
    );

    // command: левый коридор за проёмом door01 (клики живого прогона 347/373/448);
    // флагированные двери штаб-квартиры остаются в реестре и запечатаны.
    let Some((command, doors)) = load("command") else {
        eprintln!("skip: command.grid unavailable");
        return;
    };
    let wave = PassField::compute(&command, 139, |_| None);
    for target in [347usize, 373, 448] {
        assert!(
            wave.distance(target).is_some(),
            "command: левый коридор открыт — {target} достижим из 139 (баг 7)"
        );
    }
    assert!(doors.cells().cells("door01").is_empty());
    assert!(doors.cells().cells("doorlast").is_empty());
    for flagged in ["door04", "door14", "doorlux", "doorboss"] {
        assert!(
            !doors.cells().cells(flagged).is_empty(),
            "{flagged} — флагированная дверь: в реестре и запечатана, как в оригинале"
        );
    }
}
