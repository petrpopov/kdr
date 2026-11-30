//! {РЕШ YOLO «Отряд больше шести»} Дорисовка точек перехода: у оригинала участок выхода в `.grid` — от 6 гексов ([`super::transitions`]), а выйти можно, только когда КАЖДЫЙ боец стоит на гексе с общим битом `Joint` ({ДИЗ} `sub_566740`, [`super::transitions::shared_joint_mask`]).
//! Участки короче большого отряда достраиваются соседними проходимыми гексами,
//! в том числе для уже набранного отряда при выключенной опции вербовки.
//!
//! Правило выбора гекса (ничего из этого у оригинала нет, это решение порта):
//! * сосед гекса участка с `Joint == 0` (чужой участок не затрагиваем);
//! * не «сплошной» ([`hex_is_solid`]), из кандидата можно шагнуть в участок
//!   по живым рёбрам сетки (закрытая дверь или стена не подходят);
//! * предпочтение: двустороннее ребро, те же объекты и высота, затем без
//!   `RegionName`, ближе к середине участка, меньший индекс. Спуск или смена
//!   имени объекта больше не останавливают дорисовку, если проход открыт.

use super::grid::{Grid, HexProperty};
use super::hex::{edge_passable, hex_is_solid, opposite};
use super::transitions::CrossingPoints;
use std::collections::{BTreeSet, VecDeque};

/// Наибольшая разница высот центров соседних гексов, при которой новый гекс ещё «тот же этаж».
pub const MAX_STEP_Z: f32 = 0.5;

/// Итог по одному участку выхода.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Widened {
    pub slot: u8,
    pub before: usize,
    pub after: usize,
}

/// Достраивает каждый участок выхода `grid`, где гексов меньше `target`, до `target` (или до сколько нашлось соседей). Возвращает строки только для участков, которые изменились или не удалось достроить.
#[cfg(any(test, feature = "internals"))]
pub fn widen_crossings(grid: &mut Grid, target: usize) -> Vec<Widened> {
    widen_crossings_around(grid, target, |_| true)
}

/// Не считать местом для сборов стену или клетку, занятую кем-то вне отряда.
pub(crate) fn widen_crossings_around(
    grid: &mut Grid,
    target: usize,
    available: impl Fn(usize) -> bool,
) -> Vec<Widened> {
    struct Zone {
        slot: u8,
        before: usize,
        cells: Vec<usize>,
        usable: usize,
        stuck: bool,
    }
    let points = CrossingPoints::from_grid(grid);
    let mut rows: Vec<_> = points
        .numbers()
        .map(|slot| {
            let cells = points.hexes(slot).to_vec();
            let usable = cells
                .iter()
                .filter(|&&at| available(at) && !hex_is_solid(&grid.hexes[at]))
                .count();
            Zone {
                slot,
                before: cells.len(),
                cells,
                usable,
                stuck: false,
            }
        })
        .collect();
    // По кругу по одному гексу на участок: соседние участки делят свободные клетки поровну, а не первый съедает всё.
    loop {
        let mut progressed = false;
        for zone in &mut rows {
            if zone.stuck || zone.usable >= target {
                continue;
            }
            let pick = best_neighbour(grid, &zone.cells, &available)
                .or_else(|| beyond_other_crossings(grid, &zone.cells, &available));
            match pick {
                Some(pick) => {
                    add_joint(grid, pick, 1u32 << (zone.slot - 1));
                    zone.cells.push(pick);
                    zone.usable += 1;
                    progressed = true;
                }
                None => zone.stuck = true,
            }
        }
        if !progressed {
            break;
        }
    }
    rows.into_iter()
        .filter(|zone| zone.before < target || zone.cells.len() > zone.before)
        .map(|zone| Widened {
            slot: zone.slot,
            before: zone.before,
            after: zone.cells.len(),
        })
        .collect()
}

fn best_neighbour(grid: &Grid, zone: &[usize], available: impl Fn(usize) -> bool) -> Option<usize> {
    let in_zone: BTreeSet<usize> = zone.iter().copied().collect();
    let middle = {
        let n = zone.len().max(1) as f32;
        let sum = zone.iter().fold([0.0f32; 2], |acc, &at| {
            let c = grid.hexes[at].center;
            [acc[0] + c[0], acc[1] + c[1]]
        });
        [sum[0] / n, sum[1] / n]
    };
    let mut best = None;
    for &z in zone {
        let Some((x, y)) = grid.coords(z) else {
            continue;
        };
        for dir in 0..6 {
            let Some(n) = grid.neighbour(x, y, dir) else {
                continue;
            };
            if in_zone.contains(&n) || !available(n) {
                continue;
            }
            let hex = &grid.hexes[n];
            let property = grid.property_of(hex);
            let zone_property = grid.property_of(&grid.hexes[z]);
            fn name_of(p: Option<&HexProperty>) -> (&str, &str) {
                p.map(|p| {
                    (
                        p.maneuver_object_name.as_str(),
                        p.height_object_name.as_str(),
                    )
                })
                .unwrap_or_default()
            }
            if property.is_some_and(|p| p.joint != 0) {
                continue;
            }
            // Проверяем направление к выходу, а не от него: односторонний спуск допустим.
            if hex_is_solid(hex) || !edge_passable(hex, opposite(dir)) {
                continue;
            }
            let one_way = !edge_passable(&grid.hexes[z], dir);
            let mixed_surface = name_of(property) != name_of(zone_property)
                || (hex.center[2] - grid.hexes[z].center[2]).abs() > MAX_STEP_Z;
            let has_region = property.is_some_and(|p| !p.region_name.is_empty());
            let dx = hex.center[0] - middle[0];
            let dy = hex.center[1] - middle[1];
            // Расстояние в сотых долях: ключ целый, сравнение без float.
            let distance = ((dx * dx + dy * dy) * 100.0) as u32;
            let key = (one_way, mixed_surface, has_region, distance, n);
            if best.as_ref().is_none_or(|(k, _)| key < *k) {
                best = Some((key, n));
            }
        }
    }
    best.map(|(_, n)| n)
}

/// Два близких выхода могут делить коридор. Если соседние клетки уже взял
/// другой выход, разрешаем пройти по ним к следующей свободной клетке, не
/// меняя их назначение. Иначе первый выход отрезает второй собственной разметкой.
fn beyond_other_crossings(
    grid: &Grid,
    zone: &[usize],
    available: impl Fn(usize) -> bool,
) -> Option<usize> {
    let mut seen: BTreeSet<_> = zone.iter().copied().collect();
    let mut queue: VecDeque<_> = zone.iter().copied().collect();
    while let Some(at) = queue.pop_front() {
        let (x, y) = grid.coords(at)?;
        for dir in 0..6 {
            let Some(next) = grid.neighbour(x, y, dir) else {
                continue;
            };
            let cell = &grid.hexes[next];
            if !available(next)
                || hex_is_solid(cell)
                || !edge_passable(cell, opposite(dir))
                || !seen.insert(next)
            {
                continue;
            }
            if grid.property_of(cell).is_none_or(|p| p.joint == 0) {
                return Some(next);
            }
            queue.push_back(next);
        }
    }
    None
}

/// Повторить биты переходов в сырой сетке, не перенося в неё живые рёбра дверей.
pub(crate) fn mirror_crossing_joints(source: &Grid, target: &mut Grid) {
    for (at, hex) in source.hexes.iter().enumerate() {
        let joint = source.property_of(hex).map_or(0, |property| property.joint);
        if joint != 0 && at < target.hexes.len() {
            let previous = target.property_of(&target.hexes[at]).map_or(0, |p| p.joint);
            if joint & !previous != 0 {
                add_joint(target, at, joint);
            }
        }
    }
}

/// Если машина уже стоит центром на выходе, пробуем зарезервировать весь
/// её след. Не отбираем авторские клетки другого выхода и не метим стену.
pub(crate) fn include_vehicle_footprints(
    grid: &mut Grid,
    vehicles: &[(usize, Vec<usize>)],
    available: impl Fn(usize) -> bool,
) -> bool {
    let mut changed = false;
    for (center, footprint) in vehicles {
        let mask_at = |at: usize| {
            grid.hexes
                .get(at)
                .and_then(|h| grid.property_of(h))
                .map_or(0, |property| property.joint)
        };
        let mask = mask_at(*center);
        for slot in super::transitions::slots_of_mask(mask) {
            let bit = 1u32 << (slot - 1);
            if footprint.iter().any(|&at| {
                mask_at(at) & bit == 0
                    && (!available(at)
                        || mask_at(at) != 0
                        || grid.hexes.get(at).is_none_or(hex_is_solid))
            }) {
                continue;
            }
            let mut connected: BTreeSet<_> = footprint
                .iter()
                .copied()
                .filter(|&at| mask_at(at) & bit != 0)
                .collect();
            let mut queue: VecDeque<_> = connected.iter().copied().collect();
            while let Some(cell) = queue.pop_front() {
                let Some((x, y)) = grid.coords(cell) else {
                    continue;
                };
                for dir in 0..6 {
                    let Some(at) = grid.neighbour(x, y, dir) else {
                        continue;
                    };
                    if footprint.contains(&at)
                        && edge_passable(&grid.hexes[at], opposite(dir))
                        && connected.insert(at)
                    {
                        queue.push_back(at);
                    }
                }
            }
            if connected.len() == footprint.len() {
                let added: Vec<_> = connected
                    .into_iter()
                    .filter(|&at| mask_at(at) == 0)
                    .collect();
                changed |= !added.is_empty();
                for at in added {
                    add_joint(grid, at, bit);
                }
                break;
            }
        }
    }
    changed
}

fn add_joint(grid: &mut Grid, at: usize, bit: u32) {
    let mut property = grid.hexes[at]
        .property
        .map_or_else(HexProperty::default, |index| grid.properties[index].clone());
    property.joint |= bit;
    let index = grid
        .properties
        .iter()
        .position(|existing| *existing == property)
        .unwrap_or_else(|| {
            grid.properties.push(property);
            grid.properties.len() - 1
        });
    grid.hexes[at].property = Some(index);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Сетка `width x height` из свободных гексов; `joints` — гексы `(x, y)` с битом 1.
    fn open_grid(width: usize, height: usize, joints: &[(usize, usize)]) -> Grid {
        let mut hexes = String::new();
        for x in 0..width {
            for y in 0..height {
                let marked = joints.contains(&(x, y));
                hexes.push_str(&format!(
                    "{{({x} {y} 0) (1 1 1 1 1 1) {}}}\r\n",
                    i32::from(marked)
                ));
            }
        }
        let block = |joint: u32| {
            format!(
                "---\r\nRegionName:\r\nJoint:{joint:#x}\r\nDynHeight:0\r\nHeightObjName:\r\n\
DynamicManeuverability:0\r\nManObjName:\r\nDynamicManeuverability:0\r\nPlaceInfo:0x0\r\n\
SideName:\r\nBirthFlags:0x0\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\n"
            )
        };
        let text = format!(
            "Size:{width} {height}\r\nHexSize:1.0\r\n{hexes}PropsNum=2\r\n{}{}",
            block(0),
            block(1)
        );
        Grid::parse("t", text.as_bytes()).expect("parse")
    }

    fn zone(grid: &Grid) -> Vec<usize> {
        CrossingPoints::from_grid(grid).hexes(1).to_vec()
    }

    #[test]
    fn a_short_zone_grows_to_the_target_and_keeps_its_own_hexes() {
        let joints = [(2, 2), (2, 3), (3, 2), (3, 3), (4, 2), (4, 3)];
        let mut grid = open_grid(8, 8, &joints);
        let before = zone(&grid);
        assert_eq!(before.len(), 6);
        let report = widen_crossings(&mut grid, 10);
        assert_eq!(
            report,
            vec![Widened {
                slot: 1,
                before: 6,
                after: 10
            }]
        );
        let after = zone(&grid);
        assert_eq!(after.len(), 10);
        assert!(
            before.iter().all(|hex| after.contains(hex)),
            "старые на месте"
        );
    }

    #[test]
    fn a_zone_that_is_long_enough_is_untouched() {
        let joints = [(2, 2), (2, 3), (3, 2), (3, 3), (4, 2), (4, 3)];
        let mut grid = open_grid(8, 8, &joints);
        let copy = grid.clone();
        assert!(widen_crossings(&mut grid, 6).is_empty());
        assert_eq!(grid, copy);
    }

    #[test]
    fn walls_are_not_taken() {
        // Колонка x=0 — гексы участка, колонка x=1 — стена (все рёбра 100), остальное свободно.
        let mut grid = open_grid(4, 3, &[(0, 0), (0, 1), (0, 2)]);
        for y in 0..3 {
            let at = grid.index(1, y).unwrap();
            grid.hexes[at].costs = [100; 6];
        }
        let report = widen_crossings(&mut grid, 6);
        assert_eq!(report[0].after, 3, "за стену не выходим: {report:?}");
    }

    #[test]
    fn a_live_approach_over_a_height_change_is_used_after_the_flat_cells() {
        let mut grid = open_grid(3, 1, &[(1, 0)]);
        grid.hexes[0].center[2] = 1.0;
        widen_crossings(&mut grid, 2);
        assert_eq!(zone(&grid), [1, 2]);
        widen_crossings(&mut grid, 3);
        assert_eq!(zone(&grid), [0, 1, 2]);
    }

    #[test]
    fn an_occupied_cell_does_not_use_up_a_squad_place() {
        let mut grid = open_grid(4, 1, &[(1, 0), (2, 0)]);
        widen_crossings_around(&mut grid, 2, |at| at != 1);
        assert_eq!(zone(&grid).len(), 3);
    }

    #[test]
    fn fitting_a_crewed_vehicle_reserves_the_whole_footprint_without_stealing_an_exit() {
        let mut grid = open_grid(4, 1, &[(1, 0)]);
        let car = [(1, vec![0, 1, 2])];
        let mut blocked = grid.clone();
        add_joint(&mut blocked, 2, 2);
        assert!(!include_vehicle_footprints(&mut blocked, &car, |_| true));
        assert_eq!(zone(&blocked), [1]);
        assert!(include_vehicle_footprints(&mut grid, &car, |_| true));
        assert_eq!(zone(&grid), [0, 1, 2]);
    }

    #[test]
    fn an_adjacent_crossing_does_not_cut_off_the_only_approach_corridor() {
        let mut grid = open_grid(6, 1, &[(0, 0)]);
        add_joint(&mut grid, 1, 2);
        widen_crossings(&mut grid, 3);
        let points = CrossingPoints::from_grid(&grid);
        assert_eq!(points.hexes(1), [0, 2, 4]);
        assert_eq!(points.hexes(2), [1, 3, 5]);
    }

    #[test]
    fn each_new_hex_touches_the_zone() {
        let mut grid = open_grid(6, 6, &[(2, 2)]);
        widen_crossings(&mut grid, 7);
        let cells = zone(&grid);
        assert_eq!(cells.len(), 7);
        for &cell in &cells {
            let (x, y) = grid.coords(cell).unwrap();
            assert!((0..6).any(|dir| grid
                .neighbour(x, y, dir)
                .is_some_and(|n| n != cell && cells.contains(&n))));
        }
    }
}
