//! Polygon → pixel mask (window shape) + hit-testing.

/// Even-odd point-in-polygon (ray cast). `pts` = closed polygon vertices (last→first implied).
pub fn point_in_polygon(pts: &[(i32, i32)], x: i32, y: i32) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (pts[i].0 as f64, pts[i].1 as f64);
        let (xj, yj) = (pts[j].0 as f64, pts[j].1 as f64);
        let (px, py) = (x as f64, y as f64);
        let intersect = ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Bounding box (w,h) of a polygon assuming min corner at origin (profile regions start at 0).
pub fn bbox(pts: &[(i32, i32)]) -> (u32, u32) {
    let maxx = pts.iter().map(|p| p.0).max().unwrap_or(0);
    let maxy = pts.iter().map(|p| p.1).max().unwrap_or(0);
    ((maxx.max(0) + 1) as u32, (maxy.max(0) + 1) as u32)
}

pub struct Mask {
    pub w: u32,
    pub h: u32,
    pub bits: Vec<bool>,
}

impl Mask {
    /// Rasterize a polygon into a w×h boolean mask (true = inside).
    pub fn from_polygon(pts: &[(i32, i32)], w: u32, h: u32) -> Self {
        let mut bits = vec![false; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                if point_in_polygon(pts, x as i32, y as i32) {
                    bits[(y * w + x) as usize] = true;
                }
            }
        }
        Self { w, h, bits }
    }
    #[inline]
    pub fn contains(&self, x: u32, y: u32) -> bool {
        x < self.w && y < self.h && self.bits[(y * self.w + x) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SQUARE: &[(i32, i32)] = &[(0, 0), (10, 0), (10, 10), (0, 10)];
    #[test]
    fn inside_and_outside() {
        assert!(point_in_polygon(SQUARE, 5, 5));
        assert!(!point_in_polygon(SQUARE, 50, 50));
    }
    #[test]
    fn bbox_from_max() {
        assert_eq!(bbox(SQUARE), (11, 11));
    }
    #[test]
    fn mask_fills_interior() {
        let m = Mask::from_polygon(SQUARE, 11, 11);
        assert!(m.contains(5, 5));
        assert!(!m.contains(10, 10) || m.contains(1, 1)); // corner boundary is impl-defined; interior true
        assert!(m.contains(1, 1));
    }
}
