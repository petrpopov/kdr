//! Раздача конечных клеток группе бойцов вокруг точки (YOLO «группа отряда»).
//!
//! {ВЫВ решение порта} У оригинала игрок водит одно тело; групповой приказ — добавка порта. Клетки
//! ранжируются по расстоянию ПО ПУТИ от точки (волна [`PassField`] из точки), не по прямой:
//! соседняя клетка за стеной уходит в конец списка. Занятые чужими клетки не выдаются; клетки
//! самих членов группы вызывающий считает свободными.

use crate::logic::path::PassField;

/// Свободные клетки, достижимые волной `field` (пущенной ИЗ точки приказа), по возрастанию
/// расстояния от точки; при равенстве — по номеру клетки. Точка первая, если не занята.
/// `occupied(hex)` — занята ли клетка чужим телом.
#[must_use]
pub fn ranked_cells(field: &PassField, occupied: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut cells: Vec<(u32, usize)> = field
        .reachable(u32::MAX)
        .filter(|&hex| !occupied(hex))
        .filter_map(|hex| field.distance(hex).map(|hops| (hops, hex)))
        .collect();
    cells.sort_unstable();
    cells.into_iter().map(|(_, hex)| hex).collect()
}

/// Сколько клеток кучки вокруг точки на каждого бойца, кроме взявшего точку, перебирает
/// [`assign_group_cells`]: первые по [`ranked_cells`], до которых дойдёт хоть кто-то из них, и
/// ещё первые столько же доступных КАЖДОМУ.
pub const CANDIDATES_PER_MEMBER: usize = 3;

/// Больше бойцов (без взявшего точку) точный перебор не берёт (он растёт как 2^N): такая группа
/// бывает только у большого отряда YOLO (до [`crate::logic::units::squad::YOLO_SQUAD_MAX`] бойцов),
/// ей раздача жадная — [`nearest_pair_assignment`].
const EXACT_MEMBERS: usize = 12;

/// Клетка каждому из `members` бойцов. `ring(клетка)` — расстояние клетки от точки по пути (как в
/// [`ranked_cells`]); `cost(боец, клетка)` — длина его пути до клетки в клетках, `None` — не
/// дойдёт. {ВЫВ решение порта}, чтобы пути группы не перекрещивались:
/// * точка (первая из `ranked`, до которой дойдёт хоть кто-то) — тому, чей путь до неё короче;
///   при равенстве — первому по порядку;
/// * остальным — клетки окна: первые [`CANDIDATES_PER_MEMBER`] × (их число) клеток `ranked` после
///   точки, до которых дойдёт хоть кто-то из них, плюс первые [`CANDIDATES_PER_MEMBER`] доступные
///   каждому (боец с узкой доступностью — габарит, своя занятость — иначе мог не найти в окне ни
///   одной своей). Раздача точная, лучшая по порядку признаков:
///   1. как можно больше получивших клетку;
///   2. наименьшая сумма `ring` — кучка плотная: ближнее к точке кольцо занято раньше дальнего
///      (иначе в коридоре шириной в клетку бойцы вставали бы, не дойдя, с дырами до точки);
///   3. наименьшая СУММА длин путей — это и есть «без перекрёстков»: если два пути
///      пересекаются, обмен клетками даёт сумму не больше;
///   4. наименьшая сумма квадратов длин: при равных суммах — ровные пути (в коридоре любая
///      раздача даёт одну сумму, а без обгона — меньшие квадраты);
///   5. ранние по порядку бойцы получают более ранние по `ranked` клетки.
/// * оставшийся и после этого без клетки (несколько бойцов делят одни и те же клетки окна)
///   добирает по порядку бойцов первую ещё не выданную доступную ему клетку из всего `ranked`.
///
/// `None` — клетки не хватило (или ни до одной не дойти), боец стоит.
#[must_use]
pub fn assign_group_cells(
    ranked: &[usize],
    members: usize,
    ring: impl Fn(usize) -> u32,
    mut cost: impl FnMut(usize, usize) -> Option<u32>,
) -> Vec<Option<usize>> {
    let mut cells = vec![None; members];
    // Точка — ближайшему.
    let Some((point_rank, owner)) = ranked.iter().enumerate().find_map(|(rank, &hex)| {
        (0..members)
            .filter_map(|member| cost(member, hex).map(|hops| (hops, member)))
            .min()
            .map(|(_, member)| (rank, member))
    }) else {
        return cells;
    };
    cells[owner] = Some(ranked[point_rank]);
    let rest: Vec<usize> = (0..members).filter(|&member| member != owner).collect();
    if rest.is_empty() {
        return cells;
    }
    let after_point = &ranked[point_rank + 1..];
    let mut window: std::collections::HashSet<usize> = after_point
        .iter()
        .copied()
        .filter(|&hex| rest.iter().any(|&member| cost(member, hex).is_some()))
        .take(CANDIDATES_PER_MEMBER * rest.len())
        .collect();
    for &member in &rest {
        window.extend(
            after_point
                .iter()
                .copied()
                .filter(|&hex| cost(member, hex).is_some())
                .take(CANDIDATES_PER_MEMBER),
        );
    }
    // Кандидаты — порядком `ranked`.
    let candidates: Vec<usize> = after_point
        .iter()
        .copied()
        .filter(|hex| window.contains(hex))
        .collect();
    // Таблица цен: строка — боец из `rest`, столбец — кандидат.
    let table: Vec<Vec<Option<u32>>> = rest
        .iter()
        .map(|&member| candidates.iter().map(|&hex| cost(member, hex)).collect())
        .collect();
    let rings: Vec<u32> = candidates.iter().map(|&hex| ring(hex)).collect();
    let picks = if rest.len() <= EXACT_MEMBERS {
        cheapest_assignment(&table, &rings)
    } else {
        nearest_pair_assignment(&table)
    };
    for (&member, pick) in rest.iter().zip(picks) {
        cells[member] = pick.map(|column| candidates[column]);
    }
    // Добор: оставшемуся без клетки — первая не выданная доступная ему из всего списка.
    for &member in &rest {
        if cells[member].is_some() {
            continue;
        }
        let spare = after_point
            .iter()
            .copied()
            .find(|&hex| !cells.contains(&Some(hex)) && cost(member, hex).is_some());
        cells[member] = spare;
    }
    cells
}

/// Точная раздача по таблице цен `table[боец][кандидат]` (`None` — не дойдёт) и кольцам кандидатов
/// `rings`: перебор по кандидатам, состояние — множество уже получивших клетку бойцов. Лучшее —
/// больше получивших, затем меньше сумма колец, сумма цен, сумма квадратов цен, затем
/// лексикографически меньший список номеров кандидатов по порядку бойцов (у не получившего —
/// «после всех»). Ответ — номер кандидата каждому бойцу.
fn cheapest_assignment(table: &[Vec<Option<u32>>], rings: &[u32]) -> Vec<Option<usize>> {
    /// Номер кандидата у не получившего клетку: больше любого настоящего.
    const NONE: usize = usize::MAX;
    let rows = table.len();
    assert!(
        rows <= EXACT_MEMBERS,
        "точный перебор — не больше {EXACT_MEMBERS} бойцов"
    );
    let columns = table.first().map_or(0, Vec::len);
    // Состояние на маску: (сумма колец, сумма цен, сумма квадратов, номер кандидата каждому бойцу —
    // массив на предел, копируется без выделения памяти).
    type State = (u64, u64, u64, [usize; EXACT_MEMBERS]);
    let mut best: Vec<Option<State>> = vec![None; 1 << rows];
    best[0] = Some((0, 0, 0, [NONE; EXACT_MEMBERS]));
    let better = |new: &State, old: &Option<State>| old.as_ref().is_none_or(|old| new < old);
    for column in 0..columns {
        let mut next = best.clone();
        for (mask, state) in best.iter().enumerate() {
            let Some((ring_sum, sum, squares, picks)) = state else {
                continue;
            };
            for (row, costs) in table.iter().enumerate() {
                if mask & (1 << row) != 0 {
                    continue;
                }
                let Some(hops) = costs[column] else { continue };
                let mut picks = *picks;
                picks[row] = column;
                let hops = u64::from(hops);
                let candidate = (
                    ring_sum + u64::from(rings[column]),
                    sum + hops,
                    squares + hops * hops,
                    picks,
                );
                let slot = mask | (1 << row);
                if better(&candidate, &next[slot]) {
                    next[slot] = Some(candidate);
                }
            }
        }
        best = next;
    }
    let (_, _, _, picks) = best
        .into_iter()
        .enumerate()
        .filter_map(|(mask, state)| state.map(|state| (mask.count_ones(), state)))
        // Больше получивших; при равенстве — меньшая (сумма, список).
        .min_by(|(count_a, a), (count_b, b)| count_b.cmp(count_a).then_with(|| a.cmp(b)))
        .map(|(_, state)| state)
        .unwrap_or((0, 0, 0, [NONE; EXACT_MEMBERS]));
    picks[..rows]
        .iter()
        .map(|&column| (column != NONE).then_some(column))
        .collect()
}

/// Жадная раздача для группы больше [`EXACT_MEMBERS`]: раз за разом — самая короткая пара
/// «боец без клетки — невыданный кандидат» (при равенстве — ранний боец, затем ранний кандидат).
/// Не точная, но короткие пути разбираются первыми, и перекрёстков меньше, чем по порядку аватарок.
fn nearest_pair_assignment(table: &[Vec<Option<u32>>]) -> Vec<Option<usize>> {
    let mut picks = vec![None; table.len()];
    let mut taken = std::collections::HashSet::new();
    loop {
        let pair = table
            .iter()
            .enumerate()
            .filter(|&(row, _)| picks[row].is_none())
            .flat_map(|(row, costs)| {
                costs
                    .iter()
                    .enumerate()
                    .filter_map(move |(column, hops)| hops.map(|hops| (hops, row, column)))
            })
            .filter(|(_, _, column)| !taken.contains(column))
            .min();
        let Some((_, row, column)) = pair else {
            return picks;
        };
        picks[row] = Some(column);
        taken.insert(column);
    }
}

/// Куда на самом деле послать бойца, идущего по `path` (порядок движения, без клетки старта) с
/// запасом `reach` клеток: встанет он на последней клетке пути, до которой хватит запаса, — если
/// она занята (`taken`: чужая конечная, чужое место остановки, клетка стоящего), отступить по пути
/// назад до ближайшей свободной. `None` — свободной нет до самого старта (или запаса нет), боец
/// стоит. {ВЫВ решение порта}: отступивший получает путь не длиннее запаса и потому не попадает в
/// «недошедшие».
#[must_use]
pub fn retreat_target(
    path: &[usize],
    reach: usize,
    taken: impl Fn(usize) -> bool,
) -> Option<usize> {
    let stop = path.len().min(reach);
    path[..stop].iter().rev().copied().find(|&hex| !taken(hex))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex, EDGES};
    use crate::logic::hex::{self, SealedGrid};

    /// Открытая заплатка `width` x `height`, x-major, как `open_grid` в `path.rs`.
    fn open_grid(width: usize, height: usize) -> Grid {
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
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        }
    }

    /// Цена «по пути» каждого бойца: волна от его клетки по открытой сетке.
    fn path_costs(grid: &SealedGrid, starts: &[usize]) -> Vec<PassField> {
        starts
            .iter()
            .map(|&start| PassField::compute_original(grid, start, |_| None))
            .collect()
    }

    /// Кольцо клетки — её расстояние от точки.
    fn ring_of(field: &PassField) -> impl Fn(usize) -> u32 + '_ {
        |hex| field.distance(hex).unwrap_or(u32::MAX)
    }

    #[test]
    fn a_free_target_goes_to_the_nearest_member_and_neighbours_to_the_rest() {
        let grid = SealedGrid::seal(open_grid(9, 9));
        let target = grid.index(4, 4).expect("центр");
        let field = PassField::compute_original(&grid, target, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        assert_eq!(ranked[0], target);
        // Ближе всех к точке — второй.
        let starts = [
            grid.index(0, 4).expect("дальний"),
            grid.index(3, 4).expect("ближний"),
            grid.index(8, 4).expect("дальний справа"),
        ];
        let fields = path_costs(&grid, &starts);
        let cells = assign_group_cells(&ranked, 3, ring_of(&field), |member, hex| {
            fields[member].distance(hex)
        });
        assert_eq!(cells[1], Some(target), "точка — ближнему");
        for &member in &[0, 2] {
            assert_eq!(
                field.distance(cells[member].expect("клетка есть")),
                Some(1),
                "сосед точки"
            );
        }
        assert_ne!(cells[0], cells[2], "клетки разные");
    }

    /// Двое рядом (поперёк хода, мировая `Y`) идут к кучке впереди (по `+X`): точка — ближнему
    /// (нижнему), верхний встаёт со своей стороны — выше точки, пути не перекрещиваются. Раздача по
    /// порядку отдала бы точку первому (верхнему), а нижнему — клетку кольца с меньшим номером, выше
    /// точки: перекрёсток.
    #[test]
    fn two_members_side_by_side_keep_their_sides() {
        let grid = SealedGrid::seal(open_grid(12, 10));
        let target = grid.index(9, 4).expect("точка");
        let field = PassField::compute_original(&grid, target, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        let high = grid.index(1, 2).expect("верхний");
        let low = grid.index(1, 4).expect("нижний");
        let fields = path_costs(&grid, &[high, low]);
        let cells = assign_group_cells(&ranked, 2, ring_of(&field), |member, hex| {
            fields[member].distance(hex)
        });
        let world_y = |hex: usize| grid.hexes[hex].center[1];
        assert_eq!(cells[1], Some(target), "точка — нижнему, он ближе");
        let high_cell = cells[0].expect("верхнему клетка");
        assert!(
            world_y(high_cell) < world_y(target),
            "верхний встал со своей стороны: {:?}",
            grid.coords(high_cell)
        );
        // Проверка самой постановки: по порядку нижнему досталась бы клетка выше точки.
        let in_order = ranked
            .iter()
            .copied()
            .find(|&hex| hex != target)
            .expect("кольцо");
        assert!(
            world_y(in_order) < world_y(target),
            "постановка с перекрёстком"
        );
    }

    /// Сумма путей наименьшая, а не «каждому ближайшую по очереди».
    #[test]
    fn the_rest_get_the_cheapest_total() {
        // Точка 100 — бойцу 2 (ему 0). Бойцу 0 обе клетки по 1, бойцу 1 до 10 — 1, до 11 — 9.
        // По очереди боец 0 взял бы 10, боец 1 — 11 (сумма 10); точно — 11 и 10 (сумма 2).
        let ranked = [100, 10, 11];
        let table = |member: usize, hex: usize| match (member, hex) {
            (2, 100) => Some(0),
            (_, 100) => Some(5),
            (0, 10 | 11) => Some(1),
            (1, 10) => Some(1),
            (1, 11) => Some(9),
            _ => None,
        };
        let cells = assign_group_cells(&ranked, 3, |_| 0, table);
        assert_eq!(cells, vec![Some(11), Some(10), Some(100)]);
    }

    /// Равные цены: точка — первому по порядку, клетки — раньше по списку раньшему; повтор даёт то же.
    #[test]
    fn ties_go_by_member_order_then_cell_order() {
        let ranked = [5, 6, 7, 8];
        let cells = assign_group_cells(&ranked, 3, |_| 0, |_, _| Some(2));
        assert_eq!(cells, vec![Some(5), Some(6), Some(7)]);
        assert_eq!(cells, assign_group_cells(&ranked, 3, |_| 0, |_, _| Some(2)));
    }

    /// Не дойдёт до точки — точка другому; не дойдёт ни до одной — стоит.
    #[test]
    fn an_unreachable_cell_costs_infinity() {
        let ranked = [1, 2, 3];
        let cells = assign_group_cells(
            &ranked,
            3,
            |_| 0,
            |member, hex| match member {
                0 => (hex != 1).then_some(1),
                1 => Some(4),
                _ => None,
            },
        );
        assert_eq!(cells, vec![Some(2), Some(1), None]);
        // Ни один не дойдёт до точки: «точкой» становится первая клетка, до которой дойдёт хоть кто-то.
        let cells = assign_group_cells(&ranked, 2, |_| 0, |_, hex| (hex != 1).then_some(1));
        assert_eq!(cells, vec![Some(2), Some(3)]);
    }

    /// Кандидатов — по три на бойца: дальние клетки списка в раздачу не идут, даже если до них ближе.
    #[test]
    fn only_the_first_candidates_of_the_cluster_are_considered() {
        let ranked: Vec<usize> = (0..10).collect();
        // Точка 0 — бойцу 0; бойцу 1 кандидаты 1..=3, хотя клетка 9 ему дешевле всех.
        let cells = assign_group_cells(
            &ranked,
            2,
            |_| 0,
            |member, hex| {
                Some(match (member, hex) {
                    (0, _) => 0,
                    (1, 9) => 0,
                    (_, hex) => u32::try_from(10 - hex).expect("малое"),
                })
            },
        );
        assert_eq!(cells, vec![Some(0), Some(3)]);
    }

    #[test]
    fn an_occupied_target_is_never_handed_out() {
        let grid = SealedGrid::seal(open_grid(5, 5));
        let target = grid.index(2, 2).expect("центр");
        let field = PassField::compute_original(&grid, target, |_| None);
        let ranked = ranked_cells(&field, |hex| hex == target);
        assert!(!ranked.contains(&target));
        let cells = assign_group_cells(&ranked, 2, |_| 0, |_, _| Some(1));
        assert!(cells
            .iter()
            .all(|cell| cell.is_some_and(|hex| hex != target)));
    }

    #[test]
    fn a_neighbour_behind_a_wall_ranks_after_the_open_ring() {
        let mut raw = open_grid(5, 1);
        // Стена между клетками 2 и 3 по обоим рёбрам: до 3 только в обход — обхода в полосе 5x1 нет.
        let (two, three) = (2usize, 3usize);
        let sealed_probe = SealedGrid::seal(raw.clone());
        let (x2, y2) = sealed_probe.coords(two).expect("клетка 2");
        for dir in 0..EDGES {
            if sealed_probe.neighbour(x2, y2, dir) == Some(three) {
                raw.hexes[two].costs[dir] = 100;
                raw.hexes[three].costs[(dir + 3) % 6] = 100;
            }
        }
        let grid = SealedGrid::seal(raw);
        let field = PassField::compute_original(&grid, two, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        assert!(
            !ranked.contains(&three),
            "за стеной без обхода клетки нет вовсе"
        );
        assert_eq!(&ranked[..2], &[2, 1]);
    }

    /// Боец с узкой доступностью (габарит, своя занятость): его третья доступная клетка лежит за
    /// окном «3 × число бойцов» — окно её всё равно берёт (первые три доступные каждому).
    #[test]
    fn the_window_holds_each_members_first_reachable_cells() {
        let ranked: Vec<usize> = (0..=60).collect();
        // Точка 0 — только бойцу 0. Боец 1 доходит до 1..=20, бойцы 2 и 3 — только до 1, 2, а
        // боец 3 ещё до 50 (третья его клетка, за окном из девяти).
        let cells = assign_group_cells(
            &ranked,
            4,
            |_| 0,
            |member, hex| {
                let reach = match member {
                    0 => hex == 0,
                    1 => (1..=20).contains(&hex),
                    2 => hex == 1 || hex == 2,
                    _ => hex == 1 || hex == 2 || hex == 50,
                };
                reach.then_some(1)
            },
        );
        assert!(
            cells.iter().all(Option::is_some),
            "клетка каждому: {cells:?}"
        );
        assert_eq!(cells[3], Some(50), "третьему — его дальняя клетка");
    }

    /// Четверо делят три одни и те же клетки: точная раздача оставляет одного без клетки — тот
    /// добирает первую ещё не выданную доступную ему клетку из всего списка.
    #[test]
    fn a_member_left_without_a_cell_takes_the_next_free_one_from_the_whole_list() {
        let ranked: Vec<usize> = (0..=80).collect();
        let cells = assign_group_cells(
            &ranked,
            6,
            |_| 0,
            |member, hex| {
                let reach = match member {
                    0 => hex == 0,
                    1 => (1..=20).contains(&hex),
                    2 | 3 => (1..=3).contains(&hex),
                    4 => (1..=3).contains(&hex) || hex == 60,
                    _ => (1..=3).contains(&hex) || hex == 70,
                };
                reach.then_some(1)
            },
        );
        assert!(
            cells.iter().all(Option::is_some),
            "клетка каждому: {cells:?}"
        );
        let mut unique: Vec<usize> = cells.iter().flatten().copied().collect();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), cells.len(), "клетки разные: {cells:?}");
    }

    /// Сверх предела точного перебора (большой отряд) — жадно: первой разбирается самая короткая
    /// пара боец–клетка, а не первый по порядку.
    #[test]
    fn beyond_the_exact_limit_the_shortest_pair_goes_first() {
        let members = EXACT_MEMBERS + 3;
        let last = members - 1;
        let ranked: Vec<usize> = (0..200).collect();
        let cells = assign_group_cells(
            &ranked,
            members,
            |_| 0,
            |member, hex| match (member, hex) {
                (0, 0) => Some(0),
                (_, 0) | (0, _) => None,
                (m, 1) if m == last => Some(0),
                (1, 1) => Some(1),
                _ => Some(5),
            },
        );
        assert_eq!(
            cells[last],
            Some(1),
            "клетка 1 — тому, кому до неё ближе: {cells:?}"
        );
        assert!(cells.iter().all(Option::is_some));
    }

    #[test]
    fn a_member_gets_only_a_cell_he_can_reach() {
        let ranked = [10, 11, 12];
        // Второй боец до 11 не дойдёт.
        let cells = assign_group_cells(
            &ranked,
            2,
            |_| 0,
            |member, hex| (!(member == 1 && hex == 11)).then_some(1),
        );
        assert_eq!(cells, vec![Some(10), Some(12)]);
    }

    #[test]
    fn with_fewer_cells_than_members_the_rest_stay() {
        let cells = assign_group_cells(&[7], 3, |_| 0, |_, _| Some(1));
        assert_eq!(cells, vec![Some(7), None, None]);
    }

    #[test]
    fn a_one_hex_corridor_lines_the_group_up_along_it() {
        let grid = SealedGrid::seal(open_grid(12, 1));
        let field = PassField::compute_original(&grid, 0, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        // Бойцы стоят дальше по коридору: 11, 10, 9 — первый дальше всех.
        let fields = path_costs(&grid, &[11, 10, 9]);
        let cells = assign_group_cells(&ranked, 3, ring_of(&field), |member, hex| {
            fields[member].distance(hex)
        });
        assert_eq!(
            cells,
            vec![Some(2), Some(1), Some(0)],
            "цепочкой, без обгона"
        );
    }

    #[test]
    fn a_free_stop_is_kept() {
        assert_eq!(
            retreat_target(&[1, 2, 3, 4], 9, |_| false),
            Some(4),
            "весь путь"
        );
        assert_eq!(
            retreat_target(&[1, 2, 3, 4], 2, |_| false),
            Some(2),
            "до запаса"
        );
    }

    #[test]
    fn a_taken_stop_retreats_to_the_nearest_free_cell_behind() {
        assert_eq!(retreat_target(&[1, 2, 3, 4], 3, |hex| hex == 3), Some(2));
        assert_eq!(
            retreat_target(&[1, 2, 3, 4], 4, |hex| hex >= 3),
            Some(2),
            "две занятые подряд"
        );
    }

    #[test]
    fn with_no_free_cell_or_no_points_the_member_stays() {
        assert_eq!(retreat_target(&[1, 2], 2, |_| true), None);
        assert_eq!(retreat_target(&[1, 2], 0, |_| false), None);
        assert_eq!(retreat_target(&[], 5, |_| false), None);
    }
}
