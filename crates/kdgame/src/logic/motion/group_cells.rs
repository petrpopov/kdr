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

/// Клетка каждому из `members` бойцов по порядку: первому — первая из `ranked`, до которой он
/// дойдёт (`reachable(боец, клетка)`), каждому следующему — первая ещё не выданная, до которой
/// дойдёт ОН. `None` — свободной достижимой клетки не нашлось, боец стоит.
#[must_use]
pub fn assign_group_cells(
    ranked: &[usize],
    members: usize,
    mut reachable: impl FnMut(usize, usize) -> bool,
) -> Vec<Option<usize>> {
    let mut taken = std::collections::HashSet::new();
    (0..members)
        .map(|member| {
            let cell = ranked
                .iter()
                .copied()
                .find(|&hex| !taken.contains(&hex) && reachable(member, hex))?;
            taken.insert(cell);
            Some(cell)
        })
        .collect()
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

    #[test]
    fn a_free_target_goes_to_the_first_member_and_neighbours_to_the_rest() {
        let grid = SealedGrid::seal(open_grid(5, 5));
        let target = grid.index(2, 2).expect("центр");
        let field = PassField::compute_original(&grid, target, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        assert_eq!(ranked[0], target);
        let cells = assign_group_cells(&ranked, 3, |_, _| true);
        assert_eq!(cells[0], Some(target));
        for cell in &cells[1..] {
            assert_eq!(
                field.distance(cell.expect("клетка есть")),
                Some(1),
                "сосед точки"
            );
        }
        assert_ne!(cells[1], cells[2], "клетки разные");
    }

    #[test]
    fn an_occupied_target_is_never_handed_out() {
        let grid = SealedGrid::seal(open_grid(5, 5));
        let target = grid.index(2, 2).expect("центр");
        let field = PassField::compute_original(&grid, target, |_| None);
        let ranked = ranked_cells(&field, |hex| hex == target);
        assert!(!ranked.contains(&target));
        let cells = assign_group_cells(&ranked, 2, |_, _| true);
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

    #[test]
    fn a_member_gets_only_a_cell_he_can_reach() {
        let ranked = [10, 11, 12];
        // Второй боец до 11 не дойдёт.
        let cells = assign_group_cells(&ranked, 2, |member, hex| !(member == 1 && hex == 11));
        assert_eq!(cells, vec![Some(10), Some(12)]);
    }

    #[test]
    fn with_fewer_cells_than_members_the_rest_stay() {
        let cells = assign_group_cells(&[7], 3, |_, _| true);
        assert_eq!(cells, vec![Some(7), None, None]);
    }

    #[test]
    fn a_one_hex_corridor_lines_the_group_up_along_it() {
        let grid = SealedGrid::seal(open_grid(6, 1));
        let field = PassField::compute_original(&grid, 0, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        let cells = assign_group_cells(&ranked, 3, |_, _| true);
        assert_eq!(cells, vec![Some(0), Some(1), Some(2)]);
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
