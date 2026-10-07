//! Полоса полигона: прямой ряд гексов одной высоты, вдоль которого ставятся стрелок и цель.

use kdgame::logic::grid::Grid;

/// Ряд гексов по оси X с одинаковым `y` и высотой, без провалов: `hexes[0]` — место стрелка, `hexes[i]` — цель на `i` шагах.
#[derive(Debug, Clone)]
pub struct Lane {
    pub hexes: Vec<usize>,
    /// Шаг гекса по X между соседями ряда (в единицах мира).
    pub step: f32,
}

impl Lane {
    /// Гекс на расстоянии не больше `distance` единиц от стрелка, стоящего на `hexes[1]` (последний гекс, если полоса короче), и фактическое расстояние.
    #[must_use]
    pub fn hex_from_shooter(&self, distance: f32) -> (usize, f32) {
        let steps = ((distance / self.step).floor() as usize).clamp(1, self.hexes.len() - 2);
        (self.hexes[1 + steps], steps as f32 * self.step)
    }

    #[must_use]
    pub fn length(&self) -> f32 {
        (self.hexes.len() - 1) as f32 * self.step
    }
}

/// Самая длинная полоса сетки: соседи по X на одном `y`, высота в пределах `0.05`, все проходимы (ни одно ребро не стена).
#[must_use]
pub fn longest_lane(grid: &Grid) -> Option<Lane> {
    let mut by_row: std::collections::BTreeMap<i64, Vec<(f32, usize)>> = Default::default();
    for (index, hex) in grid.hexes.iter().enumerate() {
        // Цена ребра `0` — свободно, `>= 80` — стена ([`kdgame::logic::grid::Hex::costs`]): в полосу идут только гексы, свободные во все стороны (открытая площадка).
        if hex.costs.iter().any(|cost| *cost >= 50) {
            continue;
        }
        let key = (hex.center[1] * 100.0).round() as i64;
        by_row.entry(key).or_default().push((hex.center[0], index));
    }
    let mut best: Option<Lane> = None;
    for row in by_row.values_mut() {
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let step = row
            .windows(2)
            .map(|pair| pair[1].0 - pair[0].0)
            .filter(|gap| *gap > 0.01)
            .fold(f32::INFINITY, f32::min);
        if !step.is_finite() {
            continue;
        }
        let mut run: Vec<usize> = Vec::new();
        let mut last: Option<(f32, f32)> = None;
        for &(x, index) in row.iter() {
            let z = grid.hexes[index].center[2];
            let joins =
                last.is_some_and(|(lx, lz)| (x - lx - step).abs() < 0.05 && (z - lz).abs() < 0.05);
            if !joins {
                if best
                    .as_ref()
                    .is_none_or(|lane| run.len() > lane.hexes.len())
                    && run.len() > 1
                {
                    best = Some(Lane {
                        hexes: run.clone(),
                        step,
                    });
                }
                run.clear();
            }
            run.push(index);
            last = Some((x, z));
        }
        if best
            .as_ref()
            .is_none_or(|lane| run.len() > lane.hexes.len())
            && run.len() > 1
        {
            best = Some(Lane {
                hexes: run.clone(),
                step,
            });
        }
    }
    best
}
