//! Шаг машины в волне `sub_55A3D0`: предикат `sub_55AD30` по ПОЛОСЕ корпуса ([`hex::hull_strip`]).
//!
//! Каждая клетка полосы проходит проверку `sub_55C3F0` {ДИЗ 0x55C3F0..0x55C559}:
//! 1. клетка в пределах сетки (`cmp <0`/`cmp >= width/height` → отказ, 0x55C3FF..0x55C423);
//! 2. её ребро `dir` дешевле 80 (`cmp [edx+eax*4+14h], 50h; jge reject`, 0x55C443);
//! 3. сосед клетки по `dir` (`dword_703FB0`) пуст или занят самим ходоком (0x55C47D..0x55C48C); иначе
//!    жилец пишется в таблицу блокировщиков с клеткой ПОЛОСЫ (0x55C4A9..0x55C4E2) и шаг отвергается.
//!    Исключения «занят, но проходим» (байт `+2` калькулятора и хвост «давить врагов» 0x55C4E6..0x55C537)
//!    порт кладёт в замыкание `occupant` вызывающего (`GameScene::walker_occupancy` / `occupancy_for_mover`).
//!
//! `sub_55AD30` проверяет клетки по порядку цепочкой `&&` (0x55AD30), первая отказавшая обрывает проверку —
//! поэтому [`strip_step`] возвращает ПЕРВЫЙ отказ, и блокировщиком записывается только он.
use crate::logic::hex::{self, SealedGrid};

/// Исход одного шага машины.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StripStep {
    /// Все клетки полосы прошли проверку.
    Open,
    /// Клетка полосы вне сетки или её ребро `dir` — стена.
    Blocked,
    /// Сосед клетки полосы `at` занят телом `id`.
    Occupied { id: u32, at: usize },
}

/// Проверка шага `(x, y) →dir` машины с корпусом `rings` (`rings > 0`).
pub(super) fn strip_step(
    grid: &SealedGrid,
    x: usize,
    y: usize,
    dir: usize,
    rings: usize,
    start: usize,
    occupant: impl Fn(usize) -> Option<u32>,
) -> StripStep {
    let (cells, len) = hex::hull_strip_cells(x, y, dir, rings);
    for cell in cells.into_iter().take(len) {
        let Some((cx, cy)) = cell else {
            return StripStep::Blocked;
        };
        let Some(at) = grid.index(cx, cy) else {
            return StripStep::Blocked;
        };
        if !hex::edge_passable(&grid.hexes[at], dir) {
            return StripStep::Blocked;
        }
        // {ВЫВ} Сосед за краем сетки: оригинал читает таблицу клеток без проверки границы
        // (0x55C45A..0x55C47D); порт отвергает шаг, а не читает мусор.
        let Some(beyond) = grid.neighbour(cx, cy, dir) else {
            return StripStep::Blocked;
        };
        if beyond != start {
            if let Some(id) = occupant(beyond) {
                return StripStep::Occupied { id, at };
            }
        }
    }
    StripStep::Open
}

#[cfg(test)]
mod tests {
    use super::super::PassField;
    use super::*;
    use crate::logic::grid::{Grid, Hex, EDGES};

    fn open_grid(width: usize, height: usize) -> SealedGrid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: hex::hex_to_world(x, y, 0.0),
                    costs: [0; EDGES],
                    property: None,
                });
            }
        }
        SealedGrid::seal(Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        })
    }

    /// Сетка 13×13, ребро `dir` у одной клетки полосы крупного корпуса — стена (100).
    fn grid_with_strip_wall(centre: (usize, usize), dir: usize) -> (SealedGrid, usize) {
        let mut grid = open_grid(13, 13).into_inner();
        let strip = hex::hull_strip(centre.0, centre.1, dir, 2);
        let (wx, wy) = strip[0].expect("полоса в сетке");
        let wall = grid.index(wx, wy).expect("клетка полосы в сетке");
        grid.hexes[wall].costs[dir] = 100;
        (SealedGrid::seal(grid), wall)
    }

    #[test]
    fn a_large_hull_cannot_step_when_one_strip_cell_has_a_wall_in_the_step_direction() {
        let centre = (6, 6);
        let dir = 0;
        let (grid, _) = grid_with_strip_wall(centre, dir);
        let start = grid.index(centre.0, centre.1).unwrap();
        let target = grid.neighbour(centre.0, centre.1, dir).unwrap();
        assert_eq!(
            strip_step(&grid, centre.0, centre.1, dir, 2, start, |_| None),
            StripStep::Blocked
        );
        // Волна машины доходит до клетки впереди только в обход (длиннее одного шага).
        let hull = PassField::compute_original_hull(&grid, start, 2, |_| None);
        assert_ne!(hull.distance(target), Some(1));
        // Пешеход по тому же ребру центра шагает: ребро центра открыто.
        let walker = PassField::compute_original(&grid, start, |_| None);
        assert_eq!(walker.distance(target), Some(1));
    }

    #[test]
    fn the_strip_of_a_large_hull_is_five_cells_of_the_second_ring_and_a_small_one_three_neighbours()
    {
        for dir in 0..EDGES {
            let large = hex::hull_strip(6, 6, dir, 2);
            assert_eq!(large.len(), 5);
            let ring2 = hex::footprint(6, 6, 2);
            let ring1 = hex::footprint(6, 6, 1);
            for cell in &large {
                let cell = cell.unwrap();
                assert!(
                    ring2.contains(&cell) && !ring1.contains(&cell),
                    "{cell:?} вне второго кольца"
                );
            }
            let small = hex::hull_strip(6, 7, dir, 1);
            assert_eq!(small.len(), 3);
            assert_eq!(small[1], hex::neighbour(6, 7, dir));
        }
    }

    #[test]
    fn a_body_beyond_the_strip_blocks_the_hull_and_is_recorded_at_the_strip_cell() {
        let grid = open_grid(13, 13);
        let centre = (6, 6);
        let dir = 0;
        let start = grid.index(centre.0, centre.1).unwrap();
        let (sx, sy) = hex::hull_strip(centre.0, centre.1, dir, 2)[2].unwrap();
        let strip_cell = grid.index(sx, sy).unwrap();
        let body = grid.neighbour(sx, sy, dir).unwrap();
        let step = strip_step(&grid, centre.0, centre.1, dir, 2, start, |hex| {
            (hex == body).then_some(7)
        });
        assert_eq!(
            step,
            StripStep::Occupied {
                id: 7,
                at: strip_cell
            }
        );
        let field =
            PassField::compute_original_hull(&grid, start, 2, |hex| (hex == body).then_some(7));
        assert_eq!(
            field.blocker(7).map(|blocker| blocker.from),
            Some(strip_cell)
        );
    }

    #[test]
    fn a_hull_of_zero_rings_is_the_pedestrian_wave() {
        let (grid, _) = grid_with_strip_wall((6, 6), 0);
        let start = grid.index(6, 6).unwrap();
        let hull = PassField::compute_original_hull(&grid, start, 0, |_| None);
        let walker = PassField::compute_original(&grid, start, |_| None);
        assert_eq!(hull, walker);
    }
}
