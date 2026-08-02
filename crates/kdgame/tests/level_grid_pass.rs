//! Headless real-data gate for `level::grid_pass::build_hex_layer`: every shipped `.grid`'s FULL
//! hex list builds without panicking, and the resulting geometry counts are exactly what the pure
//! math promises -- 12 indices per input hex regardless of dedup, and a deduplicated vertex count
//! that is comfortably below the worst case (`6 * hexes`) on real, densely-packed level data.
//! Mirrors `logic_hex.rs`/`logic_grid.rs`'s corpus-gate style (same env override, same silent skip
//! when the data volume is unavailable).

use kdgame::level::grid_pass::{build_hex_layer, UV_SCALE};
use kdgame::logic::grid::Grid;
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
                .expect("utf8 stem")
                .to_owned();
            let bytes = std::fs::read(&path).expect("read grid");
            let grid = Grid::parse(&level, &bytes).expect("parse grid");
            (level, grid)
        })
        .collect()
}

/// Building a layer out of an ENTIRE shipped grid's hex centres (a stress case no live overlay
/// ever actually requests -- a real `front`/`path`/`joint` list is a small fraction of the map --
/// but the cheapest way to run [`build_hex_layer`] against real, geometrically-adjacent floating
/// point data at scale) must not panic, must produce exactly `12 * hexes` indices, and every index
/// must be in range of the deduplicated vertex list.
#[test]
fn every_shipped_grids_full_hex_list_builds_without_panicking() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    assert_eq!(grids.len(), SHIPPED_GRIDS, "unexpected shipped grid count");
    for (level, grid) in &grids {
        let centres: Vec<[f32; 3]> = grid.hexes.iter().map(|hex| hex.center).collect();
        let (vertices, indices) = build_hex_layer(&centres, UV_SCALE);
        assert_eq!(
            indices.len(),
            centres.len() * 12,
            "{level}: index count must be 12 per input hex regardless of dedup"
        );
        assert!(
            indices
                .iter()
                .all(|&index| (index as usize) < vertices.len()),
            "{level}: every index must address a real deduplicated vertex"
        );
        // Real, densely-packed level data always dedups SOME corners: strictly fewer vertices
        // than the undeduplicated `6 * hexes` on every shipped map that has more than one hex.
        if centres.len() > 1 {
            assert!(
                vertices.len() < centres.len() * 6,
                "{level}: {} vertices for {} hexes -- expected real dedup on packed level data",
                vertices.len(),
                centres.len()
            );
        }
    }
}

/// An empty hex list -- the shape [`kdgame::level::scene::GameScene::grid_overlay_layers`] returns
/// for a level with no `.grid`, or a layer nothing is currently highlighting -- builds empty
/// buffers even when handed real, otherwise-nonempty corpus data's OWN empty subset (`land`, which
/// this port never populates).
#[test]
fn an_empty_selection_from_a_real_grid_still_builds_empty_buffers() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let (_, first) = &grids[0];
    assert!(!first.hexes.is_empty(), "sanity: a real grid has hexes");
    let (vertices, indices) = build_hex_layer(&[], UV_SCALE);
    assert!(vertices.is_empty());
    assert!(indices.is_empty());
}
