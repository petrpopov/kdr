//! Headless real-data gate for pathfinding: `logic::path` layered on `logic::hex`/`logic::grid`.
//! This is the M5 roadmap gate itself: "путь между двумя проходимыми гексами находится на каждой
//! карте".

mod common;
use crate::common::shipped_corpus;
use kdgame::logic::grid::EDGES;
use kdgame::logic::hex::{self, SealedGrid};
use kdgame::logic::path::PassField;
use shipped_corpus::{grids, SHIPPED_GRIDS};

/// Picks a representative, non-trivial starting hex for one map's gate run.
///
/// The FIRST non-solid hex in file order (this test's original choice) is a bad default: on six
/// of the 31 shipped maps it lands inside a tiny disconnected pocket (`Freezone` reaches only 21
/// of 4270 hexes from it, `final` 161 of 8118, `service` 166 of 4340, `spaceport`/`spaceport_temp`
/// 202 of 6486, `factory` 349 of 5795) — the gate would then only ever exercise a closet-sized
/// area, not the level. This instead prefers the `player` spawn zone
/// ([`kdgame::logic::grid::Grid::regions`], the same lookup `spawn_runtime` already uses) when a
/// map has one, and otherwise falls back to the largest weakly-connected non-solid component (an
/// UNDIRECTED grouping — an edge counts as connecting two hexes if EITHER side reports it
/// passable — good enough to find a big, representative playable area; not a substitute for the
/// real, directed [`PassField`] the gate itself runs afterward).
fn representative_start(sealed: &SealedGrid) -> usize {
    if let Some(player_zone) = sealed.regions().get("player") {
        if let Some(&first) = player_zone.iter().min() {
            return first;
        }
    }

    let mut component = vec![usize::MAX; sealed.hexes.len()];
    let mut sizes: Vec<usize> = Vec::new();
    for start in 0..sealed.hexes.len() {
        if component[start] != usize::MAX || hex::hex_is_solid(&sealed.hexes[start]) {
            continue;
        }
        let id = sizes.len();
        component[start] = id;
        let mut stack = vec![start];
        let mut size = 0usize;
        while let Some(p) = stack.pop() {
            size += 1;
            let (x, y) = sealed.coords(p).expect("index in bounds");
            for dir in 0..EDGES {
                let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                    continue;
                };
                let Some(q) = sealed.index(nx, ny) else {
                    continue;
                };
                if component[q] != usize::MAX {
                    continue;
                }
                let forward = hex::edge_passable(&sealed.hexes[p], dir);
                let backward = hex::edge_passable(&sealed.hexes[q], hex::opposite(dir));
                if forward || backward {
                    component[q] = id;
                    stack.push(q);
                }
            }
        }
        sizes.push(size);
    }
    let (best_id, _) = sizes
        .iter()
        .enumerate()
        .max_by_key(|&(_, &size)| size)
        .expect("every shipped grid has at least one non-solid hex");
    (0..sealed.hexes.len())
        .find(|&index| component[index] == best_id)
        .expect("the winning component has at least one member")
}

/// Every consecutive pair of `path` is a genuine grid neighbour (always true by construction of
/// [`PassField::path_to`] — see its own doc — checked here as a corpus-wide confirmation, not a
/// hope), and returns how many of those steps cross an edge [`hex::edge_passable`] would reject.
///
/// That count is NOT asserted to be zero — `logic::path`'s own module doc explains why, with the
/// `bar.grid` example this corpus run reproduces: `path_to` never checks passability during
/// descent (matching the original), so a same-tier hex reached via an entirely unrelated route can
/// still win the tie-break over the genuine, connected predecessor. Asserting zero here would be
/// asserting something false about a faithfully-reproduced original algorithm — the exact totals
/// are pinned as golden numbers in [`GOLDEN`] instead, so a regression is still caught.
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

/// One row per shipped map: `(level, hexes, reachable_from_start, path_len_to_farthest,
/// impassable_steps)`. Measured directly from this test's own run against the disassembly-faithful
/// [`PassField::path_to`] (see `logic::path`'s module doc for why an earlier, over-cautious design
/// would have measured different `path_len` numbers here — one hex longer per differing path).
/// Sorted by level name; [`path_between_two_passable_hexes_is_found_on_every_shipped_map`] looks
/// each map up by name rather than assuming file order matches this table's order.
const GOLDEN: &[(&str, usize, usize, usize, usize)] = &[
    ("Cityhall", 4736, 3584, 123, 0),
    ("Freezone", 4270, 3354, 114, 0),
    ("bar", 2958, 2463, 86, 1),
    ("china_town", 7533, 5850, 130, 0),
    ("club_out", 7008, 4473, 101, 0),
    ("command", 1000, 540, 47, 0),
    ("crossroad", 4200, 2564, 68, 0),
    ("cybercenter", 8134, 6120, 195, 0),
    ("dock", 2867, 1592, 69, 0),
    ("energy", 1960, 702, 62, 0),
    ("factory", 5795, 1534, 150, 0),
    ("final", 8118, 4375, 92, 0),
    ("gigamarket", 7533, 6171, 122, 0),
    ("h_house", 4389, 2168, 72, 0),
    ("hall", 2444, 1317, 60, 0),
    ("hall_temp", 2444, 1317, 60, 0),
    ("lift", 1880, 1274, 61, 0),
    ("lift_temp", 1880, 1274, 61, 0),
    ("police_dept", 7533, 6346, 126, 0),
    ("prison", 4453, 2277, 116, 0),
    ("radar", 5700, 3034, 97, 0),
    ("reactor", 2444, 1204, 75, 0),
    ("redhot", 4270, 3032, 133, 0),
    ("science", 4392, 3524, 123, 0),
    ("service", 4340, 2487, 101, 0),
    ("sewer", 6724, 1244, 49, 0),
    ("spaceport", 6486, 2556, 70, 0),
    ("spaceport_temp", 6486, 2575, 70, 0),
    ("spacetrade", 1886, 1146, 68, 0),
    ("stone_park", 4200, 2897, 86, 0),
    ("suburbia", 4270, 3059, 86, 0),
];

/// The M5 roadmap gate: on every shipped map, a path between two passable hexes is found, and it
/// is a real connected walk. Start is [`representative_start`]; target is the farthest hex the
/// flood reaches from it, ties broken by [`Iterator::max_by_key`]'s own documented behaviour (the
/// LAST equally-maximal element wins, i.e. the highest index here, not the lowest) — both picked
/// deterministically from the data itself, not by hand per map. Numbers are pinned in [`GOLDEN`]
/// so a regression (in `representative_start`, in `PassField`, or in the shipped data itself) is
/// caught rather than
/// merely printed.
#[test]
fn path_between_two_passable_hexes_is_found_on_every_shipped_map() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    assert_eq!(grids.len(), SHIPPED_GRIDS);

    let mut total_impassable = 0usize;
    let mut checked = 0usize;
    for (level, grid) in grids {
        let hex_count = grid.hexes.len();
        let sealed = SealedGrid::seal(grid);
        let start = representative_start(&sealed);

        let field = PassField::compute(&sealed, start, |_| None);
        let reachable_count = field.reachable(u32::MAX).count();
        let (target, target_distance) = (0..sealed.hexes.len())
            .filter_map(|index| field.distance(index).map(|d| (index, d)))
            .max_by_key(|&(_, d)| d)
            .unwrap_or_else(|| panic!("{level}: start itself is always reachable at distance 0"));

        let path = field.path_to(&sealed, target).unwrap_or_else(|| {
            panic!("{level}: farthest hex was found via distance(), must be reachable")
        });
        assert_eq!(
            path.len() as u32,
            target_distance,
            "{level}: path length must equal the target's own recorded distance"
        );
        let impassable_steps = walk_stats(&level, &sealed, start, &path);
        let end = path.last().copied().unwrap_or(start);
        assert_eq!(
            end, target,
            "{level}: path must actually end at the chosen target hex"
        );

        let golden = GOLDEN
            .iter()
            .find(|&&(name, ..)| name == level)
            .unwrap_or_else(|| panic!("{level}: no GOLDEN row for this map -- add one"));
        assert_eq!(
            (
                level.as_str(),
                hex_count,
                reachable_count,
                path.len(),
                impassable_steps
            ),
            *golden,
            "{level}: corpus measurement drifted from the pinned GOLDEN row"
        );

        total_impassable += impassable_steps;
        checked += 1;
    }
    assert_eq!(checked, SHIPPED_GRIDS);
    assert_eq!(
        total_impassable, 1,
        "total impassable descent steps across the whole corpus drifted from the pinned total \
         (bar.grid's single confirmed finding, see logic::path's module doc)"
    );
}
