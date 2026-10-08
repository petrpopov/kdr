//! Проекция ТЕНИ персонажа на геометрию уровня: пятно `SimpleShadow` и силуэт `ComplexShadow`.
//!
//! # Что делает оригинал
//!
//! Тень сама не умеет класть себя на землю: `sub_450F50` зовёт слот `+68` менеджера, а он — `vt[17]` уровня = `sub_41E010` → `sub_4242F0` (`0x4242F0`, под критической секцией). Это НЕ проектор декалей `sub_424360` (см. [`super::decal`]): у теней свой.
//!
//! ```text
//! {ДИЗ sub_4233D0}  контекст проекции из описания тени:
//!                   p0 = положение владельца; f = (p0·d)·d — его составляющая вдоль света;
//!                   прямоугольник габарита [min_u, max_u] × [min_v, max_v] в базисе света (sub_43D2E0: u, v, d —
//!                   тройка единичных взаимно перпендикулярных осей, d — направление света, sub_451F10 меряет габарит);
//!                   четыре угла основания f + a·u + b·v; четыре угла верха = основание + d·10.0 (0x41200000);
//!                   шесть плоскостей призмы (по три нормированных ребра на грань); 1/(max_u−min_u), 1/(max_v−min_v)
//!                   альфа вершин = sub_451BB0(p0) · 255 — ОДНА на всю тень
//! {ДИЗ sub_423130}  обход октодерева уровня: узлы, чья сфера пересекает призму (sub_425D70), отдают многоугольники (sub_425220)
//! {ДИЗ sub_425220}  по каждому многоугольнику один раз за проход (метка 'уже видел'): если все три вершины лежат ЗА одной
//!                   плоскостью (n·p + w > 0), он пропускается; иначе sub_4261F0 отсекает его шестью плоскостями и режет веером;
//!                   вершина выходит со сдвигом −d·0.01 (к источнику света); UV = ((p − угол0)·u / ширина, 1 − (p − угол0)·v / высота);
//!                   цвет — альфа тени
//! ```
//!
//! Нормали и обхода лицевых сторон в `sub_425220` нет: в тень попадают все многоугольники, пересекающие призму.
//!
//! Призма в базисе света (`a = p·u`, `b = p·v`, `c = p·d`) — ОСЕВОЙ ящик: `a ∈ [min_u, max_u]`, `b ∈ [min_v, max_v]`, `c ∈ [c0, c0 + 10]`, где `c0 = p0·d`. Поэтому отсечение здесь делается в этих координатах, а позиции возвращаются в мир.
//!
//! # Отступления порта
//!
//! * {ОТСТ} Не больше [`MAX_TRIANGLES`] треугольников на тень: у оригинала предела нет (вектор растёт), порту нужен предел под буфер вершин прохода.
//! * {ВЫВ} Выборка идёт по осевому ящику мира, охватывающему призму ([`Prism::query_box`]); точный отбор делает отсечение, как у [`super::decal`].
//! * {ОТСТ} UV отображаются на ЦЕНТРЫ крайних текселей силуэта (так порт делал и плоский квад: `sub_43EA80` кладёт габарит на индексы `0..edge−1`), а не на `0..1` оригинала.

/// Предел треугольников одной тени (у оригинала предела нет).
pub const MAX_TRIANGLES: usize = 512;

/// Длина призмы вдоль света (`0x41200000`).
pub const PRISM_DEPTH: f32 = 10.0;

/// Сдвиг вершин к источнику света (`0.0099999998`).
pub const LIFT: f32 = 0.01;

/// Один треугольник тени: мировые позиции и UV по габариту тени (`0..1`, V уже перевёрнут как у оригинала: `1 − …`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowTriangle {
    pub vertices: [[f32; 3]; 3],
    pub uv: [[f32; 2]; 3],
}

/// Призма проекции тени ({ДИЗ sub_4233D0}): ось света `d`, два перпендикуляра `u`, `v`, габарит владельца в них и начало отсчёта вдоль света.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prism {
    u: [f32; 3],
    v: [f32; 3],
    d: [f32; 3],
    min_u: f32,
    max_u: f32,
    min_v: f32,
    max_v: f32,
    /// `p0·d` — где призма начинается вдоль света.
    start: f32,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Prism {
    /// `u`, `v`, `d` — ось света и её перпендикуляры ([`crate::level::shadow_pass::light_basis`]); `(min_u, max_u, min_v, max_v)` — габарит владельца в них; `origin` — положение владельца (`p0`). `None` для вырожденного габарита (нулевая ширина или высота: `1/0` оригинала даёт бесконечные UV, рисовать нечего).
    #[must_use]
    pub fn new(
        u: [f32; 3],
        v: [f32; 3],
        d: [f32; 3],
        bounds: (f32, f32, f32, f32),
        origin: [f32; 3],
    ) -> Option<Self> {
        let (min_u, max_u, min_v, max_v) = bounds;
        let finite = [min_u, max_u, min_v, max_v].iter().all(|x| x.is_finite());
        if !finite || max_u - min_u <= 1e-6 || max_v - min_v <= 1e-6 {
            return None;
        }
        Some(Self {
            u,
            v,
            d,
            min_u,
            max_u,
            min_v,
            max_v,
            start: dot(origin, d),
        })
    }

    fn world(&self, a: f32, b: f32, c: f32) -> [f32; 3] {
        [
            self.u[0] * a + self.v[0] * b + self.d[0] * c,
            self.u[1] * a + self.v[1] * b + self.d[1] * c,
            self.u[2] * a + self.v[2] * b + self.d[2] * c,
        ]
    }

    /// Ящик мира `(min, max)`, охватывающий восемь углов призмы: выборка кандидатов.
    #[must_use]
    pub fn query_box(&self) -> ([f32; 3], [f32; 3]) {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for a in [self.min_u, self.max_u] {
            for b in [self.min_v, self.max_v] {
                for c in [self.start, self.start + PRISM_DEPTH] {
                    let corner = self.world(a, b, c);
                    for axis in 0..3 {
                        low[axis] = low[axis].min(corner[axis]);
                        high[axis] = high[axis].max(corner[axis]);
                    }
                }
            }
        }
        (low, high)
    }

    /// Мировая точка -> `(a, b, c)` в базисе света.
    fn local(&self, point: [f32; 3]) -> [f32; 3] {
        [dot(point, self.u), dot(point, self.v), dot(point, self.d)]
    }

    /// Отсекает многоугольник (в координатах `(a, b, c)`) шестью плоскостями ящика, по очереди ({ДИЗ sub_4261F0}: внутри — на плоскости и ближе).
    fn clip(&self, polygon: Vec<[f32; 3]>) -> Vec<[f32; 3]> {
        let low = [self.min_u, self.min_v, self.start];
        let high = [self.max_u, self.max_v, self.start + PRISM_DEPTH];
        let mut current = polygon;
        for axis in 0..3 {
            for (sign, bound) in [(-1.0f32, low[axis]), (1.0, high[axis])] {
                if current.len() < 3 {
                    return Vec::new();
                }
                // ≤ 0 — внутри.
                let signed = |p: [f32; 3]| sign * (p[axis] - bound);
                let mut next = Vec::with_capacity(current.len() + 2);
                let mut previous = *current.last().unwrap_or(&current[0]);
                let mut previous_inside = signed(previous) <= 0.0;
                for &point in &current {
                    let inside = signed(point) <= 0.0;
                    if inside != previous_inside {
                        let (from, to) = (signed(previous), signed(point));
                        let t = if (from - to).abs() > 1e-9 {
                            from / (from - to)
                        } else {
                            0.0
                        };
                        next.push([
                            previous[0] + (point[0] - previous[0]) * t,
                            previous[1] + (point[1] - previous[1]) * t,
                            previous[2] + (point[2] - previous[2]) * t,
                        ]);
                    }
                    if inside {
                        next.push(point);
                    }
                    previous = point;
                    previous_inside = inside;
                }
                current = next;
            }
        }
        current
    }

    /// Проекция тени на `triangles` (мировые треугольники, кандидатов отбирает [`Self::query_box`]). Порядок — порядок исходных треугольников и веера отсечения; не больше [`MAX_TRIANGLES`].
    #[must_use]
    pub fn project(&self, triangles: &[[[f32; 3]; 3]]) -> Vec<ShadowTriangle> {
        let mut out = Vec::new();
        let width = self.max_u - self.min_u;
        let height = self.max_v - self.min_v;
        for triangle in triangles {
            if out.len() >= MAX_TRIANGLES {
                break;
            }
            let local = triangle.map(|corner| self.local(corner));
            // Все три вершины за одной плоскостью — многоугольник пропускается ({ДИЗ sub_425220}); отсечение дало бы то же, это только быстрый путь.
            let low = [self.min_u, self.min_v, self.start];
            let high = [self.max_u, self.max_v, self.start + PRISM_DEPTH];
            if (0..3).any(|axis| {
                local.iter().all(|p| p[axis] < low[axis])
                    || local.iter().all(|p| p[axis] > high[axis])
            }) {
                continue;
            }
            let polygon = self.clip(local.to_vec());
            if polygon.len() < 3 {
                continue;
            }
            let vertex = |p: [f32; 3]| -> ([f32; 3], [f32; 2]) {
                let world = self.world(p[0], p[1], p[2] - LIFT);
                let uv = [
                    (p[0] - self.min_u) / width,
                    1.0 - (p[1] - self.min_v) / height,
                ];
                (world, uv)
            };
            for pair in 1..polygon.len() - 1 {
                if out.len() >= MAX_TRIANGLES {
                    break;
                }
                let corners = [
                    vertex(polygon[0]),
                    vertex(polygon[pair]),
                    vertex(polygon[pair + 1]),
                ];
                out.push(ShadowTriangle {
                    vertices: corners.map(|c| c.0),
                    uv: corners.map(|c| c.1),
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Свет вертикально вниз: u = +x, v = +y, d = −z; габарит 2×2 вокруг начала.
    fn prism() -> Prism {
        // c = p·d = −z. Владелец стоит в z = 0 ⇒ призма идёт c ∈ [0, 10] — то есть от z = 0 вниз до z = −10.
        Prism::new(
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -1.0],
            (-1.0, 1.0, -1.0, 1.0),
            [0.0, 0.0, 0.0],
        )
        .unwrap_or_else(|| unreachable!())
    }

    fn floor(z: f32) -> [[f32; 3]; 3] {
        [[-10.0, -10.0, z], [10.0, -10.0, z], [10.0, 10.0, z]]
    }

    fn area(triangles: &[ShadowTriangle]) -> f32 {
        triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.vertices;
                let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let cross = [
                    ab[1] * ac[2] - ab[2] * ac[1],
                    ab[2] * ac[0] - ab[0] * ac[2],
                    ab[0] * ac[1] - ab[1] * ac[0],
                ];
                0.5 * (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt()
            })
            .sum()
    }

    #[test]
    fn a_floor_under_the_owner_is_cut_to_the_footprint() {
        // Этот пол накрывает [−10,10]² только в нижнем левом треугольнике: диагональ y = x; квадрат 2×2 вокруг начала делится ею пополам.
        let shadow = prism().project(&[floor(-1.0)]);
        assert!(!shadow.is_empty());
        let a = area(&shadow);
        assert!((a - 2.0).abs() < 1e-3, "area {a}");
        for vertex in shadow.iter().flat_map(|t| t.vertices) {
            assert!(vertex[0] >= -1.0 - 1e-4 && vertex[0] <= 1.0 + 1e-4);
            assert!(vertex[1] >= -1.0 - 1e-4 && vertex[1] <= 1.0 + 1e-4);
            // Пол на z = −1 плюс сдвиг к свету (вверх) на 0.01.
            assert!((vertex[2] - (-1.0 + LIFT)).abs() < 1e-4, "z {}", vertex[2]);
        }
    }

    #[test]
    fn the_uv_runs_zero_to_one_across_the_footprint_with_v_flipped() {
        let shadow = prism().project(&[[
            [-10.0, -10.0, -1.0],
            [10.0, -10.0, -1.0],
            [-10.0, 10.0, -1.0],
        ]]);
        for t in &shadow {
            for (vertex, uv) in t.vertices.iter().zip(t.uv) {
                assert!((uv[0] - (vertex[0] + 1.0) / 2.0).abs() < 1e-3);
                assert!((uv[1] - (1.0 - (vertex[1] + 1.0) / 2.0)).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn a_floor_above_the_owners_plane_or_deeper_than_the_prism_casts_nothing() {
        // Выше плоскости владельца (c < 0) и глубже десяти единиц вдоль света.
        assert!(prism().project(&[floor(1.0)]).is_empty());
        assert!(prism().project(&[floor(-11.0)]).is_empty());
        // Ровно на границе плоскости владельца — внутри.
        assert!(!prism().project(&[floor(0.0)]).is_empty());
    }

    #[test]
    fn a_step_gets_the_floor_the_riser_and_the_tread() {
        // Пол z = −2 слева (x < 0), ступень вверх до z = −1 справа; подступенок на x = 0.
        let low_floor = [[-5.0, -5.0, -2.0], [0.0, -5.0, -2.0], [0.0, 5.0, -2.0]];
        let riser = [[0.0, -5.0, -2.0], [0.0, -5.0, -1.0], [0.0, 5.0, -1.0]];
        let tread = [[0.0, -5.0, -1.0], [5.0, -5.0, -1.0], [5.0, 5.0, -1.0]];
        let shadow = prism().project(&[low_floor, riser, tread]);
        let heights: Vec<f32> = shadow
            .iter()
            .flat_map(|t| t.vertices)
            .map(|v| v[2])
            .collect();
        assert!(
            heights.iter().any(|z| (z - (-2.0 + LIFT)).abs() < 1e-3),
            "{heights:?}"
        );
        assert!(
            heights.iter().any(|z| (z - (-1.0 + LIFT)).abs() < 1e-3),
            "{heights:?}"
        );
    }

    #[test]
    fn the_query_box_encloses_the_prism() {
        let (low, high) = prism().query_box();
        assert_eq!(low, [-1.0, -1.0, -10.0]);
        assert_eq!(high, [1.0, 1.0, 0.0]);
    }

    #[test]
    fn a_degenerate_footprint_has_no_prism() {
        let flat = Prism::new(
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -1.0],
            (0.0, 0.0, -1.0, 1.0),
            [0.0; 3],
        );
        assert!(flat.is_none());
    }

    #[test]
    fn at_most_the_cap_is_returned() {
        let many: Vec<[[f32; 3]; 3]> = (0..2000).map(|_| floor(-1.0)).collect();
        assert_eq!(prism().project(&many).len(), MAX_TRIANGLES);
    }
}
