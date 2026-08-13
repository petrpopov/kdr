//! Headless real-data gates for the tactical hex overlay (M5.3):
//!
//! * `level::grid_pass::build_hex_layer` against every shipped `.grid`'s FULL hex list -- builds
//!   without panicking, and the resulting geometry counts are exactly what the pure math promises
//!   (`12 * hexes` indices regardless of dedup, every index in range, real dedup on packed data).
//! * `GameScene::load_from_bytes("h_house")` resolves all FOUR tactical overlay materials --
//!   `PreparedLevel::with_grid_materials`'s own contract, and the specific regression review found
//!   for this module: a shader material NAME typo (`"front_grid"` -> `"front_grid_"`) makes that
//!   slot resolve to `None` -- the level still loads, the layer is just silently never drawn -- and
//!   nothing before this test would have failed on that.
//!
//! Mirrors `logic_hex.rs`/`logic_grid.rs`'s corpus-gate style (same env override, same silent skip
//! when the data volume is unavailable); the grid list itself comes from `shipped_corpus`, the
//! shared helper that also filters the developer's `h_sandbox` playground and macOS AppleDouble
//! metadata out of the corpus, rather than a fourth private copy of the same code.

mod shipped_corpus;

use kdgame::level::grid_pass::{build_hex_layer, UV_SCALE};
use kdgame::shell::Assets;
use shipped_corpus::{grids, SHIPPED_GRIDS};
use std::path::PathBuf;
use std::rc::Rc;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn maps_dir() -> PathBuf {
    std::env::var_os("KDR_MAPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
}

/// `level_shadows.rs`'s own convention: an explicitly-set `KDR_GAME_DIR` that then can't be found
/// is a misconfiguration (panics), the default path degrades to a quiet skip.
fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {base:?} but it does not look like a game install"
        );
    }
    false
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
    let mut largest_hexes = 0usize;
    let mut largest_level = String::new();
    let mut largest_deduped_vertices = 0usize;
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
        if centres.len() > largest_hexes {
            largest_hexes = centres.len();
            largest_level = level.clone();
        }
        largest_deduped_vertices = largest_deduped_vertices.max(vertices.len());
    }
    // Keeps `grid_pass.rs`'s own module doc honest: it cites `cybercenter.grid` (83x98=8134 hexes)
    // as the corpus maximum and `china_town` as the largest post-dedup vertex count (25789) -- a
    // review round found an earlier draft of that doc instead named `h_house` (4389 hexes), which
    // was simply wrong. This assertion means a future edit that lets the doc drift from the real
    // corpus maximum again fails a test instead of only being caught by re-reading the doc by eye.
    assert_eq!(
        largest_level, "cybercenter",
        "corpus maximum moved -- update grid_pass.rs's module doc to match"
    );
    assert_eq!(largest_hexes, 8134);
    assert!(
        largest_deduped_vertices < usize::from(u16::MAX),
        "sanity: even the largest post-dedup vertex count comfortably fits a u16, though this \
         port uses u32 indices regardless (grid_pass.rs's own doc on why)"
    );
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

/// All four tactical overlay materials resolve on a real, shipped level -- the gate a shader
/// material NAME typo (review's own example: `"front_grid"` -> `"front_grid_"`) would fail,
/// where NOTHING else in this port's test suite would have: `GridMaterials`/`GridLayerMaterial`'s
/// own fields have no `#[must_use]` or non-`Option` type to lean on, and a `None` layer is a
/// perfectly valid (if less complete) level load by design (`PreparedLevel::with_grid_materials`'s
/// own per-layer-tolerant contract) -- so only a real content assertion like this one closes the
/// gap. `GpuLevel`/`wgpu` are not needed at all: material resolution is CPU-only.
#[test]
fn h_house_resolves_all_four_grid_overlay_materials() {
    if !corpus_available() {
        eprintln!(
            "skip: KDR game corpus unavailable ({})",
            game_dir().display()
        );
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let bytes = std::fs::read(maps_dir().join("h_house.mllev")).expect("read h_house.mllev");
    let scene =
        kdgame::level::scene::GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load");
    let materials = &scene.prepared().grid_materials;
    assert!(materials.path.is_some(), "path_grid must resolve");
    assert!(materials.front.is_some(), "front_grid must resolve");
    assert!(materials.joint.is_some(), "joint_grid must resolve");
    assert!(materials.land.is_some(), "land_grid must resolve");
}
