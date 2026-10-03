//! Headless real-data gate for hex topology: `logic::hex` layered on top of `logic::grid::Grid`.
//! Mirrors `logic_grid.rs`'s corpus-gate style (same env override, same silent skip when the data
//! volume is unavailable).

use crate::common::shipped_corpus;
use kdgame::logic::grid::EDGES;
use kdgame::logic::hex::{self, SealedGrid, MOVE_BLOCK_THRESHOLD};
use kdgame::logic::rng::Lehmer;
use shipped_corpus::{grids, SHIPPED_GRIDS};

/// The one map whose SHIPPED DATA carries off-grid hex centres (module docs of `logic::hex` and this
/// file's own tests spell out the specific example) — every "known exception" count below is scoped
/// to this map by name, not hidden in a loose overall threshold.
const CORRUPT_MAP: &str = "spaceport_temp";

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
/// shipped grid, with one known exception: [`CORRUPT_MAP`] carries 8 hexes whose file centre is not
/// actually a multiple of the hex pitch — e.g. hex `(8, 25)`'s centre is written as `(5.5,
/// 13.650635)`, and `13.650635 / 0.8660254 ≈ 15.76`, not an integer row.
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
        if level == CORRUPT_MAP {
            assert_eq!(
                mismatches, 8,
                "{CORRUPT_MAP}: expected exactly 8 known off-grid centres, found {mismatches}"
            );
        } else {
            assert_eq!(
                mismatches, 0,
                "{level}: world_to_hex(centre) must return the same hex on every one of its {} hexes",
                grid.hexes.len()
            );
        }
    }
    // Corpus-wide sanity check pinning the measured totals: 142,333 hexes, all but 8 round-trip.
    assert_eq!(total_hexes, 142_333);
    assert_eq!(total_mismatches, 8);
}

/// The other direction of the same round trip: [`hex::hex_to_world`] on a hex's own `(x, y)` (its
/// grid coordinates, not its file centre) must reproduce that centre, for every hex of every
/// shipped grid bar the same 8 known-corrupt ones on [`CORRUPT_MAP`].
/// Это проверка, которая реально пришпиливает [`hex::HEX_STEP_Y`] и сдвиг нечётных рядов `+0.5` к
/// 142,333 НАСТОЯЩИМ центрам: юнит-тесты строят фикстуры из `hex_to_world`, и неверная константа
/// проходит их, соглашаясь с собой. Сравнение с малым epsilon: порядок умножения `y * step` даёт
/// расхождения в несколько ULP; epsilon лежит глубоко на плато (число несовпадений одинаково от
/// `1e-5` до `5e-2`).
#[test]
fn hex_to_world_matches_every_shipped_centre() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    const EPSILON: f32 = 1e-3;
    let mut total_hexes = 0usize;
    let mut total_mismatches = 0usize;
    for (level, grid) in &grids {
        let mut mismatches = 0usize;
        for (index, hex) in grid.hexes.iter().enumerate() {
            let (x, y) = grid.coords(index).expect("index in bounds");
            let computed = hex::hex_to_world(x, y, hex.center[2]);
            let dx = (computed[0] - hex.center[0]).abs();
            let dy = (computed[1] - hex.center[1]).abs();
            if dx.max(dy) > EPSILON {
                mismatches += 1;
            }
        }
        total_hexes += grid.hexes.len();
        total_mismatches += mismatches;
        if level == CORRUPT_MAP {
            assert_eq!(
                mismatches, 8,
                "{CORRUPT_MAP}: expected exactly 8 known off-grid centres, found {mismatches}"
            );
        } else {
            assert_eq!(
                mismatches,
                0,
                "{level}: hex_to_world(x, y) must reproduce every one of its {} shipped centres",
                grid.hexes.len()
            );
        }
    }
    assert_eq!(total_hexes, 142_333);
    assert_eq!(total_mismatches, 8);
}

/// The same round trip as [`world_to_hex_finds_every_hexs_own_centre`], but on random points
/// scattered near (not exactly on) each hex's centre — catches a formula that happens to be right
/// only at exact integer coordinates.
/// Выборка равномерна по ПЛОЩАДИ диска (`radius = MAX_RADIUS * sqrt(u)`), чтобы точки у края гекса,
/// где важны диагональные ветки `world_to_hex_coords`, не недосэмплировались; `MAX_RADIUS` меньше
/// половины шага. Детерминированно: `Lehmer`, не `rand`.
#[test]
fn world_to_hex_finds_the_right_hex_from_a_nearby_random_point() {
    const MAX_RADIUS: f32 = 0.42;
    // Loose upper bound, not an exact pin: exact equality here would make this test brittle to any
    // change in `Lehmer` or in the sampling shape, for no benefit -- the map name and total point
    // count below are what actually pin the scenario. Currently measures exactly 16.
    const MAX_ALLOWED_ON_CORRUPT_MAP: usize = 16;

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
                let radius = MAX_RADIUS * rng.next_f32().sqrt();
                let wx = hex.center[0] + radius * angle.cos();
                let wy = hex.center[1] + radius * angle.sin();
                if grid.world_to_hex(wx, wy) != Some(index) {
                    mismatches += 1;
                }
                total_points += 1;
            }
        }
        total_mismatches += mismatches;
        let allowed = if level == CORRUPT_MAP {
            MAX_ALLOWED_ON_CORRUPT_MAP
        } else {
            0
        };
        assert!(
            mismatches <= allowed,
            "{level}: {mismatches} random near-centre points landed in the wrong hex (allowed {allowed})"
        );
    }
    assert_eq!(total_points, 284_666);
    assert!(
        total_mismatches <= MAX_ALLOWED_ON_CORRUPT_MAP,
        "every mismatch must be on {CORRUPT_MAP}; found {total_mismatches} corpus-wide"
    );
}

/// Edge-direction consistency: for a hex `P` and direction `d`, if `P`'s neighbour in direction `d`
/// exists on the same grid, then whether `d` is blocked ([`MOVE_BLOCK_THRESHOLD`]) from `P`'s side
/// should usually agree with whether the return direction `(d+3)%6` is blocked from the neighbour's
/// side.
#[test]
fn edge_direction_consistency_after_sealing_matches_the_corpus_measurement_per_map() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let sealed: Vec<(String, SealedGrid)> = grids
        .into_iter()
        .map(|(level, grid)| (level, SealedGrid::seal(grid)))
        .collect();

    let blocked = |cost: i32| cost >= MOVE_BLOCK_THRESHOLD;
    let mut worst = 1.0f64;
    let mut total_checked = 0u64;
    let mut total_agree = 0u64;
    for (level, grid) in &sealed {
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
        // Integer comparison rather than a float cast: `ratio >= 0.97` becomes `agree*100 >=
        // checked*97`, exact and free of `clippy::cast_precision_loss`.
        let passes = agree * 100 >= checked * 97;
        worst = worst.min(agree as f64 / checked as f64);
        total_checked += checked;
        total_agree += agree;
        assert!(
            passes,
            "{level}: only {agree}/{checked} edges agree with their neighbour's return edge after \
             sealing -- the direction table is almost certainly broken"
        );
    }
    assert_eq!(total_checked, 837_640);
    assert!(
        total_agree * 1000 >= total_checked * 997,
        "corpus-wide post-seal consistency dropped below the measured ~0.998083"
    );
    eprintln!("edge_direction_consistency (sealed): worst per-map ratio {worst:.6}");
}
