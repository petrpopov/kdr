//! Headless real-data gate for `Models/*.grid`: all 31 shipped tactical grids parse, and the
//! invariants the reader relies on hold on real data rather than on synthetic fixtures.

use kdgame::logic::grid::Grid;
use std::collections::BTreeSet;
use std::path::PathBuf;

const DEFAULT_MODELS: &str =
    "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Models";

/// 31 grids ship for 32 maps: `suburbia_night` has a `.mllev` but no `.grid`, matching its
/// absence from `levels.txt`.
const SHIPPED_GRIDS: usize = 31;

fn models_dir() -> PathBuf {
    std::env::var_os("KDR_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MODELS))
}

fn grids() -> Vec<(String, Grid)> {
    let directory = models_dir();
    if !directory.is_dir() {
        eprintln!(
            "skip: KDR grid corpus unavailable ({})",
            directory.display()
        );
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("read models dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("grid"))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let level = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_owned();
            let bytes = std::fs::read(&path).expect("read grid");
            let grid = Grid::parse(&level, &bytes)
                .unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"));
            (level, grid)
        })
        .collect()
}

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
    // A door is a maneuver object whose passability changes; the shipped grids flag that with the
    // second `DynamicManeuverability`. If this ever reads 0 everywhere, the two same-named fields
    // have been collapsed and the port lost doors.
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
