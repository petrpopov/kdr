//! {РЕШ YOLO «Отряд больше шести»} Дорисовка точек перехода: у оригинала участок выхода в `.grid` — от 6 гексов ([`super::transitions`]), а выйти можно, только когда КАЖДЫЙ боец стоит на гексе с общим битом `Joint` ({ДИЗ} `sub_566740`, [`super::transitions::shared_joint_mask`]).
//! Отряд больше шести на шестигексовый участок не встанет, поэтому при включённой опции участки короче отряда достраиваются соседними свободными проходимыми гексами. Оригинальные гексы не трогаются, к ним только ДОБАВЛЯЮТСЯ новые; без опции функция не вызывается.
//!
//! Правило выбора гекса (ничего из этого у оригинала нет, это решение порта):
//! * сосед гекса участка с `Joint == 0` (чужой участок не затрагиваем);
//! * не «сплошной» ([`hex_is_solid`]) и с теми же `ManObjName`/`HeightObjName`, что у примыкающего гекса участка (чужая дверь или подъёмник на участке выхода были бы ловушкой);
//! * ребро между ним и гексом участка проходимо В ОБЕ стороны ([`edge_passable`]);
//! * высота центра отличается от гекса участка не больше чем на [`MAX_STEP_Z`] (не на другой этаж);
//! * предпочтение: без `RegionName` (зона спавна), затем ближе к середине участка, затем меньший индекс (детерминизм).

use super::grid::{Grid, HexProperty};
use super::hex::{edge_passable, hex_is_solid, opposite};
use super::transitions::CrossingPoints;
use std::collections::BTreeSet;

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
pub fn widen_crossings(grid: &mut Grid, target: usize) -> Vec<Widened> {
    let slots: Vec<u8> = CrossingPoints::from_grid(grid).numbers().collect();
    let mut rows: Vec<(u8, usize, Vec<usize>, bool)> = slots
        .iter()
        .map(|&slot| {
            let zone = CrossingPoints::from_grid(grid).hexes(slot).to_vec();
            (slot, zone.len(), zone, false)
        })
        .collect();
    // По кругу по одному гексу на участок: соседние участки делят свободные клетки поровну, а не первый съедает всё.
    loop {
        let mut progressed = false;
        for (slot, _, zone, stuck) in &mut rows {
            if *stuck || zone.len() >= target {
                continue;
            }
            match best_neighbour(grid, zone) {
                Some(pick) => {
                    add_joint(grid, pick, 1u32 << (*slot - 1));
                    zone.push(pick);
                    progressed = true;
                }
                None => *stuck = true,
            }
        }
        if !progressed {
            break;
        }
    }
    rows.into_iter()
        .filter(|(_, before, zone, _)| *before < target)
        .map(|(slot, before, zone, _)| Widened {
            slot,
            before,
            after: zone.len(),
        })
        .collect()
}

fn best_neighbour(grid: &Grid, zone: &[usize]) -> Option<usize> {
    let in_zone: BTreeSet<usize> = zone.iter().copied().collect();
    let middle = {
        let n = zone.len().max(1) as f32;
        let sum = zone.iter().fold([0.0f32; 2], |acc, &at| {
            let c = grid.hexes[at].center;
            [acc[0] + c[0], acc[1] + c[1]]
        });
        [sum[0] / n, sum[1] / n]
    };
    let mut best: Option<((bool, u32, usize), usize)> = None;
    for &z in zone {
        let Some((x, y)) = grid.coords(z) else {
            continue;
        };
        for dir in 0..6 {
            let Some(n) = grid.neighbour(x, y, dir) else {
                continue;
            };
            if in_zone.contains(&n) {
                continue;
            }
            let hex = &grid.hexes[n];
            let property = grid.property_of(hex);
            // Имя объекта у кандидата допустимо только то же, что у гекса участка, к которому он примыкает (на `reactor` весь пол помечен `boil_02`): чужая дверь/подъёмник — нет.
            let zone_property = grid.property_of(&grid.hexes[z]);
            let name_of = |p: Option<&HexProperty>| {
                p.map(|p| (p.maneuver_object_name.clone(), p.height_object_name.clone()))
                    .unwrap_or_default()
            };
            if property.is_some_and(|p| p.joint != 0) || name_of(property) != name_of(zone_property)
            {
                continue;
            }
            if hex_is_solid(hex)
                || !edge_passable(&grid.hexes[z], dir)
                || !edge_passable(hex, opposite(dir))
                || (hex.center[2] - grid.hexes[z].center[2]).abs() > MAX_STEP_Z
            {
                continue;
            }
            let has_region = property.is_some_and(|p| !p.region_name.is_empty());
            let dx = hex.center[0] - middle[0];
            let dy = hex.center[1] - middle[1];
            // Расстояние в сотых долях: ключ целый, сравнение без float.
            let distance = ((dx * dx + dy * dy) * 100.0) as u32;
            let key = (has_region, distance, n);
            if best.as_ref().is_none_or(|(k, _)| key < *k) {
                best = Some((key, n));
            }
        }
    }
    best.map(|(_, n)| n)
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
