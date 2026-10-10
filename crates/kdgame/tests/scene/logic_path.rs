//! Headless real-data gate for pathfinding: `logic::path` layered on `logic::hex`/`logic::grid`.

use crate::common::shipped_corpus;
use kdgame::logic::grid::EDGES;
use kdgame::logic::hex::{self, SealedGrid};
use kdgame::logic::path::PassField;
use shipped_corpus::{grids, SHIPPED_GRIDS};

/// Репрезентативный стартовый гекс для прогона одной карты. ПЕРВЫЙ непроходимый гекс в порядке
/// файла — плохой выбор: на шести из 31 карт он в крошечном кармане (`Freezone`: 21 из 4270 гексов,
/// `final` 161 из 8118, `service` 166 из 4340, `spaceport` 202 из 6486, `factory` 349 из 5795),
/// проверка гоняла бы кладовку. Берётся зона `player` ([`kdgame::logic::grid::Grid::regions`]),
/// иначе крупнейшая слабо связная проходимая компонента (НЕнаправленная группировка; направленный
/// [`PassField`] не заменяет).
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

/// Каждая пара соседних гексов `path` — настоящие соседи грида (по построению
/// [`PassField::path_to`]; корпусное подтверждение), возвращает число шагов через ребро, которое
/// [`hex::edge_passable`] отвергло бы. Счёт НЕ утверждается нулевым (док `logic::path`, пример
/// `bar.grid`): `path_to` не проверяет проходимость при спуске, как оригинал, и гекс того же яруса
/// по чужому маршруту может выиграть tie-break; ноль был бы ложью про верно воспроизведённый
/// алгоритм, точные числа — в [`GOLDEN`].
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
/// impassable_steps)`.
/// Measured against the disassembly-faithful `PassField::path_to` (an over-cautious design would
/// give `path_len` one hex longer per differing path). Sorted by level name; the test looks each
/// map up by name rather than assuming file order.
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

/// The gate: on every shipped map, a path between two passable hexes is found, and it is
/// a real connected walk.
/// Target is the farthest hex the flood reaches; ties go to the LAST maximal element (`max_by_key`
/// semantics). Both are picked deterministically from the data, not by hand per map; numbers pinned
/// in [`GOLDEN`] so a regression is caught rather than merely printed.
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

/// Число поворотов маршрута (смена направления шага) и число шагов через запечатанное ребро.
fn turns_and_walls(level: &str, grid: &SealedGrid, start: usize, path: &[usize]) -> (usize, usize) {
    let mut previous = start;
    let mut last_dir = None;
    let (mut turns, mut walls) = (0, 0);
    for &step in path {
        let (px, py) = grid.coords(previous).expect("in bounds");
        let dir = (0..EDGES)
            .find(|&d| grid.neighbour(px, py, d) == Some(step))
            .unwrap_or_else(|| panic!("{level}: {step} is not a neighbour of {previous}"));
        if !hex::edge_passable(&grid.hexes[previous], dir) {
            walls += 1;
        }
        if last_dir.is_some_and(|l| l != dir) {
            turns += 1;
        }
        last_dir = Some(dir);
        previous = step;
    }
    (turns, walls)
}

/// YOLO-поиск пути на всех настоящих картах: A* и «меньше поворотов» находят путь там, где его находит
/// оригинал, той же длины, что волна (`dist[target]`: тот же расход очков хода), по проходимым рёбрам;
/// «оригинал» равен прежнему `path_to`; «меньше поворотов» не хуже A* по числу поворотов.
#[test]
fn alternative_pathfinding_matches_the_wave_cost_on_every_shipped_map() {
    use kdgame::logic::path::PathAlgo;
    let grids = grids();
    let (mut pairs, mut original_shorter) = (0usize, 0usize);
    let (mut turns_original, mut turns_astar, mut turns_straight) = (0usize, 0usize, 0usize);
    for (level, grid) in grids {
        let sealed = SealedGrid::seal(grid);
        let start = representative_start(&sealed);
        let field = PassField::compute_original(&sealed, start, |_| None);
        let reached: Vec<usize> = field.reachable(u32::MAX).collect();
        let step = (reached.len() / 40).max(1);
        for &target in reached.iter().step_by(step) {
            let dist = field.distance(target).expect("reached");
            let original = field.path_to(&sealed, target);
            assert_eq!(
                original,
                field
                    .clone()
                    .with_algo(PathAlgo::Original)
                    .path_to(&sealed, target),
                "{level}: Original must be identical"
            );
            let original = original.expect("original finds a path where the wave reaches");
            let astar = field
                .path_with(PathAlgo::AStar, &sealed, target)
                .unwrap_or_else(|| panic!("{level}: A* lost the path to {target}"));
            let straight = field
                .path_with(PathAlgo::Straight, &sealed, target)
                .unwrap_or_else(|| panic!("{level}: Straight lost the path to {target}"));
            for (name, path) in [("A*", &astar), ("Straight", &straight)] {
                assert_eq!(
                    path.len() as u32,
                    dist,
                    "{level}: {name} to {target} is not wave-length"
                );
                if dist > 0 {
                    assert_eq!(path.last().copied(), Some(target));
                }
                let (_, walls) = turns_and_walls(&level, &sealed, start, path);
                assert_eq!(walls, 0, "{level}: {name} crosses a wall");
            }
            let (t_o, _) = turns_and_walls(&level, &sealed, start, &original);
            let (t_a, _) = turns_and_walls(&level, &sealed, start, &astar);
            let (t_s, _) = turns_and_walls(&level, &sealed, start, &straight);
            assert!(
                t_s <= t_a,
                "{level}: Straight turned more than A* ({t_s} > {t_a})"
            );
            assert!(
                original.len() as u32 <= dist,
                "{level}: original longer than the wave"
            );
            if (original.len() as u32) < dist {
                original_shorter += 1;
            }
            pairs += 1;
            turns_original += t_o;
            turns_astar += t_a;
            turns_straight += t_s;
        }
    }
    eprintln!(
        "pathfinding: {pairs} pairs; turns total original {turns_original}, A* {turns_astar}, \
         straight {turns_straight}; original shorter through a wall in {original_shorter}"
    );
    assert!(turns_straight <= turns_original);
}
