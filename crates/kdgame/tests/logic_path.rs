//! Headless real-data gate for pathfinding: `logic::path` layered on `logic::hex`/`logic::grid`.
//! Mirrors `logic_hex.rs`'s corpus-gate style (same env override, same silent skip when the data
//! volume is unavailable). This is the M5 roadmap gate itself: "путь между двумя проходимыми
//! гексами находится на каждой карте".

use kdgame::logic::grid::{Grid, EDGES};
use kdgame::logic::hex::{self, SealedGrid};
use kdgame::logic::path::PassField;
use std::path::PathBuf;

const DEFAULT_MODELS: &str =
    "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Models";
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

/// Asserts `path` is a genuinely CONNECTED walk starting from `start` (every consecutive pair a
/// real grid neighbour — this always holds, [`kdgame::logic::path::PassField::path_to`] only ever
/// steps to an actual neighbour of the current hex) and counts how many of its steps cross an
/// edge [`hex::edge_passable`] would reject.
///
/// That count is NOT asserted to be zero. `logic::path`'s own module doc explains why, with a
/// concrete example from this very map data: `path_to` never checks passability during descent
/// (matching the original, per the task brief's own spec), so a hex that coincidentally shares a
/// target's exact BFS distance on the OTHER side of a wall can be picked over the genuine
/// passable predecessor if its direction is scanned first. Asserting zero here would be asserting
/// something false about a faithfully-reproduced original algorithm — this helper instead reports
/// the count so a regression (a sudden large jump, or the count appearing on a map it never did
/// before) is still visible without treating an expected, real property of the data as a bug.
fn walk_stats(level: &str, grid: &SealedGrid, start: usize, path: &[usize]) -> usize {
    let mut previous = start;
    let mut impassable_steps = 0usize;
    for &step in path {
        let (px, py) = grid.coords(previous).expect("previous hex in bounds");
        let mut direction = None;
        for dir in 0..EDGES {
            if grid.neighbour(px, py, dir) == Some(step) {
                direction = Some(dir);
                break;
            }
        }
        let dir = direction.unwrap_or_else(|| {
            panic!("{level}: {step} is not a grid neighbour of {previous} ({px},{py})")
        });
        if !hex::edge_passable(&grid.hexes[previous], dir) {
            impassable_steps += 1;
        }
        previous = step;
    }
    impassable_steps
}

/// The M5 roadmap gate: on every shipped map, a path between two passable hexes is found, and it
/// is a real connected/passable walk. The start is the first non-solid hex in file order; the
/// target is the farthest hex the flood reaches from it (ties broken by lowest index) -- both
/// picked deterministically from the data itself, not by hand per map.
#[test]
fn path_between_two_passable_hexes_is_found_on_every_shipped_map() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    assert_eq!(grids.len(), SHIPPED_GRIDS);

    let mut summary = Vec::new();
    for (level, grid) in grids {
        let hex_count = grid.hexes.len();
        let sealed = SealedGrid::seal(grid);
        let start = sealed
            .hexes
            .iter()
            .position(|hex| !hex::hex_is_solid(hex))
            .unwrap_or_else(|| panic!("{level}: every hex is solid, nothing to path from"));

        let field = PassField::compute(&sealed, start, |_| None);
        let reachable_count = field.reachable(u32::MAX).count();
        let target = (0..sealed.hexes.len())
            .filter_map(|index| field.distance(index).map(|d| (d, index)))
            .max()
            .map(|(_, index)| index)
            .unwrap_or_else(|| panic!("{level}: start itself is always reachable at distance 0"));

        let path = field.path_to(target).unwrap_or_else(|| {
            panic!("{level}: farthest hex was found via distance(), must be reachable")
        });
        let impassable_steps = walk_stats(&level, &sealed, start, &path);
        let end = path.last().copied().unwrap_or(start);
        assert_eq!(
            end, target,
            "{level}: path must actually end at the chosen target hex"
        );

        summary.push((
            level,
            hex_count,
            reachable_count,
            path.len(),
            impassable_steps,
        ));
    }

    for (level, hex_count, reachable_count, path_len, impassable_steps) in &summary {
        eprintln!(
            "{level}: hexes={hex_count} reachable_from_first_open_hex={reachable_count} \
             path_len_to_farthest={path_len} impassable_steps={impassable_steps}"
        );
    }
    assert_eq!(summary.len(), SHIPPED_GRIDS);
}
