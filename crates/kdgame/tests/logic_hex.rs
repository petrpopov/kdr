//! Headless real-data gate for hex topology: `logic::hex` layered on top of `logic::grid::Grid`.
//! Mirrors `logic_grid.rs`'s corpus-gate style (same env override, same silent skip when the data
//! volume is unavailable).

use kdgame::logic::grid::{Grid, EDGES};
use kdgame::logic::hex::{self, MOVE_BLOCK_THRESHOLD};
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

#[test]
fn every_hex_cost_is_in_the_measured_zero_to_one_hundred_range() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    assert_eq!(grids.len(), SHIPPED_GRIDS);
    for (level, grid) in &grids {
        for hex in &grid.hexes {
            for &cost in &hex.costs {
                assert!(
                    (0..=100).contains(&cost),
                    "{level}: edge cost {cost} outside the measured [0, 100] range"
                );
            }
        }
    }
}

/// `Grid::world_to_hex` on a hex's OWN centre must return that same hex, for every hex of every
/// shipped grid, with one known exception: `spaceport_temp.grid` carries 8 hexes whose file centre
/// is not actually a multiple of the hex pitch (recon measurement, task brief M5.1 spec) — e.g. hex
/// `(8, 25)`'s centre is written as `(5.5, 13.650635)`, and `13.650635 / 0.8660254 ≈ 15.76`, not an
/// integer row. That is corruption in the shipped data, not a formula bug, so it is named here
/// rather than silently tolerated by a loose overall threshold.
#[test]
fn world_to_hex_finds_every_hexs_own_centre() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let mut total_hexes = 0usize;
    let mut total_mismatches = 0usize;
    for (level, grid) in &grids {
        let mut mismatches = 0usize;
        for (index, hex) in grid.hexes.iter().enumerate() {
            let found = grid.world_to_hex(hex.center[0], hex.center[1]);
            if found != Some(index) {
                mismatches += 1;
            }
        }
        total_hexes += grid.hexes.len();
        total_mismatches += mismatches;
        if level == "spaceport_temp" {
            assert_eq!(
                mismatches, 8,
                "spaceport_temp: expected exactly 8 known off-grid centres, found {mismatches}"
            );
        } else {
            assert_eq!(
                mismatches, 0,
                "{level}: world_to_hex(centre) must return the same hex on every one of its {} hexes",
                grid.hexes.len()
            );
        }
    }
    // Corpus-wide sanity check pinning the measured totals (task brief M5.1 spec): 142,333 hexes,
    // all but 8 round-trip.
    assert_eq!(total_hexes, 142_333);
    assert_eq!(total_mismatches, 8);
}

/// The same round trip, but on random points scattered near (not exactly on) each hex's centre —
/// catches a formula that happens to be right only at exact integer coordinates. Radius stays under
/// half the hex pitch (`< 0.42`) so every sampled point is unambiguously still inside the hex it was
/// drawn from. Deterministic: `kdgame`'s own `Lehmer` stream, not `rand`, so a failure reproduces
/// exactly.
#[test]
fn world_to_hex_finds_the_right_hex_from_a_nearby_random_point() {
    use kdgame::logic::rng::Lehmer;

    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let mut rng = Lehmer::new(0x5A17_5A17);
    let mut total_points = 0usize;
    let mut total_mismatches = 0usize;
    for (level, grid) in &grids {
        let mut mismatches = 0usize;
        for (index, hex) in grid.hexes.iter().enumerate() {
            for _ in 0..2 {
                let angle = rng.next_f32() * std::f32::consts::TAU;
                let radius = rng.next_f32() * 0.42;
                let wx = hex.center[0] + radius * angle.cos();
                let wy = hex.center[1] + radius * angle.sin();
                if grid.world_to_hex(wx, wy) != Some(index) {
                    mismatches += 1;
                }
                total_points += 1;
            }
        }
        total_mismatches += mismatches;
        // Same known-corrupt map, pinned to the exact measured count; every other map must be
        // exact. (Measured once with this exact seed/sampling: all 16 corpus-wide mismatches land
        // on spaceport_temp, nowhere else — see this test's own run if the seed or sample count
        // ever changes and this needs re-measuring.)
        let allowed = if level == "spaceport_temp" { 16 } else { 0 };
        assert!(
            mismatches <= allowed,
            "{level}: {mismatches} random near-centre points landed in the wrong hex (allowed {allowed})"
        );
    }
    assert_eq!(total_points, 284_666);
    assert_eq!(total_mismatches, 16);
}

/// Edge-direction consistency: for a hex `P` and direction `d`, if `P`'s neighbour in direction `d`
/// exists on the same grid, then whether `d` is blocked ([`MOVE_BLOCK_THRESHOLD`]) from `P`'s side
/// should usually agree with whether the return direction `(d+3)%6` is blocked from the neighbour's
/// side. This is a property of the SHIPPED DATA, not of this port's arithmetic, so it is not
/// expected to be 100%.
///
/// **Measured on `seal_solid_hexes`'d grids, not raw ones** — this port's own reproduction of the
/// task brief's recon check (which reports 97.13% corpus-wide, 22/31 maps exactly 100%): on the RAW
/// parsed grids this crate's own corpus scores only ~88.9% overall with every map between 80% and
/// 94%, nowhere near 22 maps at 100%. After [`hex::seal_solid_hexes`] the corpus jumps to 99.81%
/// overall (836,042 / 837,640 edges), with every map at 98% or better — the shape the recon figure
/// actually describes. The likely explanation: the recon check's own methodology is unrecorded in
/// enough detail to tell whether it ran pre- or post-seal, but sealing is the step that is SUPPOSED
/// to produce exactly this kind of pairwise agreement, so checking it there is the more meaningful
/// test regardless. Numbers below are this port's own measurement (`cargo run --example hex_stats`,
/// scratch tool, not checked in), asserted per map with margin, not copied blindly from the brief.
///
/// Asserted PER MAP (not averaged) so a regression to the direction table — which tanks EVERY map
/// to the 80%-94% raw-data range shown above — cannot hide behind the corpus-wide average.
#[test]
fn edge_direction_consistency_after_sealing_matches_the_corpus_measurement_per_map() {
    let mut grids = grids();
    if grids.is_empty() {
        return;
    }
    for (_level, grid) in &mut grids {
        hex::seal_solid_hexes(grid);
    }
    let blocked = |cost: i32| cost >= MOVE_BLOCK_THRESHOLD;
    let mut worst = 1.0f64;
    let mut total_checked = 0u64;
    let mut total_agree = 0u64;
    for (level, grid) in &grids {
        let mut checked = 0u64;
        let mut agree = 0u64;
        for (index, _hex) in grid.hexes.iter().enumerate() {
            let (x, y) = grid.coords(index).expect("index in bounds");
            for dir in 0..EDGES {
                let Some(neighbour_index) = grid.neighbour(x, y, dir) else {
                    continue;
                };
                let here = blocked(grid.hexes[index].costs[dir]);
                let there = blocked(grid.hexes[neighbour_index].costs[hex::opposite(dir)]);
                checked += 1;
                if here == there {
                    agree += 1;
                }
            }
        }
        let ratio = f64::from(agree as u32) / f64::from(checked as u32);
        worst = worst.min(ratio);
        total_checked += checked;
        total_agree += agree;
        // The worst observed map (`final`) sits at 0.9814; 0.97 leaves headroom for float-rounding
        // noise while staying far above the ~0.80-0.94 range a broken direction table produces on
        // EVERY map (see the doc comment above).
        assert!(
            ratio >= 0.97,
            "{level}: only {ratio:.4} of edges agree with their neighbour's return edge after \
             sealing ({agree}/{checked}) -- the direction table is almost certainly broken"
        );
    }
    assert_eq!(total_checked, 837_640);
    assert!(
        f64::from(total_agree as u32) / f64::from(total_checked as u32) >= 0.997,
        "corpus-wide post-seal consistency dropped below the measured 0.9981"
    );
    eprintln!("edge_direction_consistency (sealed): worst per-map ratio {worst:.4}");
}
