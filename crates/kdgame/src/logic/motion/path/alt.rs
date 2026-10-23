//! Альтернативные маршруты {ОТСТ решение владельца}: YOLO-опция `port.yolo.pathfinding`. У оригинала маршрут один — спуск по волне
//! ([`PassField::path_to`]); здесь два других способа выбрать путь, и ни один не меняет ни волну, ни бюджет хода.
//!
//! * [`PathAlgo::AStar`] — настоящий A*: шаг стоит 1 (как волна оригинала), эвристика — расстояние между гексами раскладки odd-r.
//! * [`PathAlgo::Straight`] — среди кратчайших по числу гексов путей берёт тот, где меньше всего поворотов («прямой»).
//!
//! {ВЫВ} Оба ходят по тому же графу, что волна `sub_55A080`: шаг из гекса `p` по `dir` разрешён, когда ребро проходимо
//! ([`hex::edge_passable`] на УХОДЯЩЕМ гексе) и соседу волна дала расстояние (`dist != -1`: занятые гексы расстояния не получают, `start` — 0).
//! Поэтому длина любого найденного пути ровно `dist[target]` — столько же очков хода, сколько у оригинала. Оригинальный спуск иногда
//! (доли процента пар на реальных картах) короче: он может шагнуть через запечатанное ребро; альтернативы через стену не ходят никогда.
use super::PassField;
use crate::logic::grid::EDGES;
use crate::logic::hex::{self, SealedGrid};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Как выбирать маршрут по готовому волновому полю.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PathAlgo {
    /// Спуск по волне, как у оригинала (`sub_55A720`).
    #[default]
    Original,
    /// A* с эвристикой по гексам.
    AStar,
    /// Кратчайший по гексам путь с наименьшим числом поворотов.
    Straight,
}

impl PathAlgo {
    /// Номер значения Choice-опции (`0` — оригинал); неизвестное — оригинал.
    #[must_use]
    pub fn from_index(index: i64) -> Self {
        match index {
            1 => PathAlgo::AStar,
            2 => PathAlgo::Straight,
            _ => PathAlgo::Original,
        }
    }

    /// Выбор из настроек: действует только при включённом YOLO и своей галке-выборе (иначе оригинал).
    ///
    /// ⛔ Берёт замок реестра конфига: не звать из кода, который его уже держит.
    #[must_use]
    pub fn configured() -> Self {
        if !crate::core::yolo::enabled() {
            return PathAlgo::Original;
        }
        Self::from_index(crate::core::config::registry_int(
            crate::core::config::PATHFINDING_KEY,
        ))
    }
}

/// Расстояние между гексами в шагах для odd-r смещений (раскладка [`hex::neighbour`]): точное на пустой карте, поэтому нижняя оценка.
fn hex_distance(a: (usize, usize), b: (usize, usize)) -> u32 {
    let cube = |(x, y): (usize, usize)| {
        let (x, y) = (x as i64, y as i64);
        (x - (y - (y & 1)) / 2, y)
    };
    let (aq, ar) = cube(a);
    let (bq, br) = cube(b);
    let (dq, dr) = (aq - bq, ar - br);
    ((dq.abs() + dr.abs() + (dq + dr).abs()) / 2) as u32
}

impl PassField {
    /// Соседи `p`, куда разрешён шаг (граф волны): `(dir, индекс соседа)`.
    fn steps<'a>(
        &'a self,
        grid: &'a SealedGrid,
        p: usize,
    ) -> impl Iterator<Item = (usize, usize)> + 'a {
        let (x, y) = grid.coords(p).expect("field index is in bounds");
        (0..EDGES).filter_map(move |dir| {
            if !hex::edge_passable(&grid.hexes[p], dir) {
                return None;
            }
            let (nx, ny) = hex::neighbour(x, y, dir)?;
            let q = grid.index(nx, ny)?;
            (self.dist[q] != -1).then_some((dir, q))
        })
    }

    /// Маршрут выбранным способом: тот же формат, что [`PassField::path_to`] (в порядке движения, `target` последним, без `start`;
    /// `Some(vec![])` — уже там; `None` — недостижимо). [`PathAlgo::Original`] — это и есть `path_to`.
    #[must_use]
    pub fn path_with(
        &self,
        algo: PathAlgo,
        grid: &SealedGrid,
        target: usize,
    ) -> Option<Vec<usize>> {
        match algo {
            PathAlgo::Original => self.descend(grid, target),
            PathAlgo::AStar => self.path_a_star(grid, target),
            PathAlgo::Straight => self.path_straight(grid, target),
        }
    }

    fn path_a_star(&self, grid: &SealedGrid, target: usize) -> Option<Vec<usize>> {
        assert_eq!(
            grid.hexes.len(),
            self.hex_count,
            "the grid must be the one the field was computed on"
        );
        if self.distance(target)? == 0 {
            return Some(Vec::new());
        }
        let goal = grid.coords(target)?;
        let mut g = vec![u32::MAX; self.dist.len()];
        let mut parent = vec![usize::MAX; self.dist.len()];
        let mut open = BinaryHeap::new();
        g[self.start] = 0;
        let h0 = hex_distance(grid.coords(self.start)?, goal);
        // (f, h, номер вставки, гекс): меньший f, при равенстве — ближе к цели; номер делает порядок определённым.
        let mut serial = 0usize;
        open.push(Reverse((h0, h0, serial, self.start)));
        while let Some(Reverse((_, _, _, p))) = open.pop() {
            if p == target {
                break;
            }
            let ng = g[p] + 1;
            for (_, q) in self.steps(grid, p) {
                if ng < g[q] {
                    g[q] = ng;
                    parent[q] = p;
                    let h = hex_distance(grid.coords(q)?, goal);
                    serial += 1;
                    open.push(Reverse((ng + h, h, serial, q)));
                }
            }
        }
        self.unwind(&parent, target)
    }

    fn path_straight(&self, grid: &SealedGrid, target: usize) -> Option<Vec<usize>> {
        assert_eq!(
            grid.hexes.len(),
            self.hex_count,
            "the grid must be the one the field was computed on"
        );
        let total = self.distance(target)?;
        if total == 0 {
            return Some(Vec::new());
        }
        // Состояние — (гекс, направление прихода); стоимость — (шаги, повороты). Шаги идут строго по слоям волны
        // (`dist[q] == dist[p] + 1`): иначе путь не кратчайший.
        let mut best = vec![(u32::MAX, u32::MAX); self.dist.len() * EDGES];
        let mut parent = vec![usize::MAX; self.dist.len() * EDGES];
        let mut heap = BinaryHeap::new();
        // Первый шаг от `start` поворотом не считается.
        for (dir, q) in self.steps(grid, self.start) {
            if self.dist[q] == 1 {
                let s = q * EDGES + dir;
                best[s] = (1, 0);
                heap.push(Reverse((1u32, 0u32, s)));
            }
        }
        let mut end = None;
        while let Some(Reverse((steps, turns, s))) = heap.pop() {
            if best[s] != (steps, turns) {
                continue;
            }
            let (p, in_dir) = (s / EDGES, s % EDGES);
            if p == target {
                end = Some(s);
                break;
            }
            for (dir, q) in self.steps(grid, p) {
                if self.dist[q] != self.dist[p] + 1 {
                    continue;
                }
                let cost = (steps + 1, turns + u32::from(dir != in_dir));
                let t = q * EDGES + dir;
                if cost < best[t] {
                    best[t] = cost;
                    parent[t] = s;
                    heap.push(Reverse((cost.0, cost.1, t)));
                }
            }
        }
        let mut s = end?;
        let mut out = Vec::new();
        loop {
            out.push(s / EDGES);
            s = parent[s];
            if s == usize::MAX {
                break;
            }
        }
        out.reverse();
        debug_assert_eq!(out.len() as u32, total);
        Some(out)
    }

    /// Разворот цепочки родителей от `target` до `start` в порядок движения.
    fn unwind(&self, parent: &[usize], target: usize) -> Option<Vec<usize>> {
        let mut out = Vec::new();
        let mut at = target;
        while at != self.start {
            out.push(at);
            at = parent[at];
            if at == usize::MAX {
                return None;
            }
        }
        out.reverse();
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex};

    fn open_grid(width: usize, height: usize) -> SealedGrid {
        let mut hexes = Vec::new();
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

    fn turns(grid: &SealedGrid, start: usize, path: &[usize]) -> usize {
        let (mut prev, mut last, mut n) = (start, None, 0);
        for &s in path {
            let (x, y) = grid.coords(prev).unwrap();
            let dir = (0..EDGES)
                .find(|&d| grid.neighbour(x, y, d) == Some(s))
                .unwrap();
            if last.is_some_and(|l| l != dir) {
                n += 1;
            }
            last = Some(dir);
            prev = s;
        }
        n
    }

    #[test]
    fn an_unknown_option_index_falls_back_to_the_original() {
        assert_eq!(PathAlgo::from_index(0), PathAlgo::Original);
        assert_eq!(PathAlgo::from_index(-1), PathAlgo::Original);
        assert_eq!(PathAlgo::from_index(1), PathAlgo::AStar);
        assert_eq!(PathAlgo::from_index(2), PathAlgo::Straight);
        assert_eq!(PathAlgo::from_index(9), PathAlgo::Original);
    }

    #[test]
    fn the_heuristic_is_exact_on_an_open_field() {
        let grid = open_grid(12, 12);
        let field = PassField::compute_original(&grid, grid.index(0, 0).unwrap(), |_| None);
        for index in 0..grid.hexes.len() {
            let here = grid.coords(index).unwrap();
            assert_eq!(hex_distance((0, 0), here), field.distance(index).unwrap());
        }
    }

    #[test]
    fn alternatives_walk_the_wave_length_and_straight_turns_least() {
        let grid = open_grid(14, 14);
        let start = grid.index(1, 1).unwrap();
        let target = grid.index(11, 9).unwrap();
        let field = PassField::compute_original(&grid, start, |_| None);
        let dist = field.distance(target).unwrap() as usize;
        let a_star = field.path_with(PathAlgo::AStar, &grid, target).unwrap();
        let straight = field.path_with(PathAlgo::Straight, &grid, target).unwrap();
        assert_eq!(a_star.len(), dist);
        assert_eq!(straight.len(), dist);
        assert_eq!(a_star.last(), Some(&target));
        assert!(turns(&grid, start, &straight) <= turns(&grid, start, &a_star));
        // На пустом поле хватает одного поворота.
        assert!(turns(&grid, start, &straight) <= 1);
        assert_eq!(
            field.path_with(PathAlgo::Straight, &grid, start),
            Some(vec![])
        );
    }

    #[test]
    fn an_unreachable_target_is_none_for_every_algorithm() {
        let grid = open_grid(6, 6);
        let start = grid.index(0, 0).unwrap();
        let blocked = grid.index(3, 3).unwrap();
        let field =
            PassField::compute_original(&grid, start, |index| (index == blocked).then_some(7));
        for algo in [PathAlgo::Original, PathAlgo::AStar, PathAlgo::Straight] {
            assert_eq!(field.path_with(algo, &grid, blocked), None);
        }
    }
}
