//! Проекция декали на геометрию уровня: следы пуль и взрывов, кровь, пятна света, простая тень.
//!
//! # Что делает оригинал
//!
//! `sub_424360` (`0x424360`) = `sub_423E90` (подготовка) + `sub_4259D0` (обход). Зовёт её `sub_41DFB0` (слот `+64` уровня), а тот — `sub_41DA60` при создании метки (только при `game.marks_on_walls`, байт уровня `+2269`) и `sub_414F30` при перепроекции. Вход: центр `c`, радиус `R` (колонка `Radius`), цвет метки, выходной буфер вершин метки.
//!
//! ```text
//! {ДИЗ sub_423E90}  шесть плоскостей осевого куба [c − 1.1·R, c + 1.1·R]; внутри — n·p + w ≤ 0
//!                   (нормали x−, x+, y−, y+, z−, z+); затем радиус возвращается к R (· 0.90909088)
//! {ДИЗ sub_4259D0}  sub_426130(3072) — резерв выходного буфера на 3072 вершины по 44 байта (вектор растёт сам:
//!                   это ПОЛ ёмкости, а не предел); обход октодерева уровня sub_4231D0/sub_4258E0 — узлы, чья
//!                   сфера пересекает область, отдают многоугольники (sub_425860) без проверки флагов граней
//! {ДИЗ sub_424780}  по каждому треугольнику (индексы a2[0..3] в векторе вершин уровня, шаг 44 байта):
//!                   - отброс: любое ребро² < 0.001 или |(v0−v1)×(v2−v1)|² < 0.001;
//!                   - n = (v0−v1)×(v2−v1) нормированная; d = (c − v0)·n; нужно |d| < R;
//!                   - f = 1 − |d|/R; цвет вершины = байты цвета метки · f, альфа = f·255;
//!                   - вершины сдвигаются на n·0.005 (против z-борьбы);
//!                   - многоугольник отсекается шестью плоскостями (sub_4261F0, Сазерленд–Ходжман) и режется веером
//!                     (out0, out[i], out[i+1]);
//!                   - UV — плоская проекция по плоскости ЭТОГО треугольника: s = √(R² − d²); t1 = нормированное
//!                     n × (0.1, 0.124314, 0.1) · 0.5/s; t2 = нормированное n × t1 · 0.5/s; центр проекции
//!                     P0 = c − n·d; uv = (t1·p + 0.5 − t1·P0, t2·p + 0.5 − t2·P0)
//! ```
//!
//! Яркость: у `splash`, `constmark` и у `dmark`/`blood` при `game.dynamic_lights` каждый кадр `sub_414F30` перекрашивает ВСЕ вершины в цвет метки (`+8`), так что `f` на экране переживает только у `dmark`/`blood` БЕЗ `game.dynamic_lights` ([`DecalTriangle::fade`]).
//!
//! # Отступления порта
//!
//! * {ОТСТ} Сдвиг на 0.005 идёт в сторону ЦЕНТРА декали (знак `d`), а не всегда вдоль `n`: порядок вершин в подготовленной геометрии порта не обязан совпадать с оригинальным (его правит голосование о лицевой стороне, `level::winding`), и «вдоль `n`» мог бы утопить след под поверхность.
//! * {ОТСТ} Треугольники, у которых `n ∥ (0.1, 0.124314, 0.1)`, пропускаются (у оригинала деление на ноль).
//! * {ОТСТ} Не больше [`MAX_TRIANGLES`] треугольников на декаль: у оригинала предела нет (вектор растёт), порту нужен предел под пул спрайтов.
//! * {ВЫВ} Выборка идёт по осевому ящику (точный отбор делает отсечение), а не по сфере узлов октодерева: даёт тот же набор треугольников там, где отсечение что-то оставляет.

/// Предел треугольников на одну декаль (защита пула спрайтов; у оригинала предела нет).
pub const MAX_TRIANGLES: usize = 2048;

/// Резерв вершин буфера оригинала (`sub_426130(3072)`): пол ёмкости, не предел.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const ORIGINAL_VERTEX_RESERVE: usize = 3072;

/// Куб отсечения шире радиуса: `R · 1.1` (`sub_423E90`).
const BOX_SCALE: f32 = 1.1;
/// Сдвиг вершин от поверхности (`0.0049999999`).
const LIFT: f32 = 0.005;
/// Порог вырождения ребра² и |векторного произведения|².
const DEGENERATE: f32 = 0.001;
/// Фиксированная ось, от которой строится первая касательная UV (`0.1, 0.124314, 0.1`).
const TANGENT_AXIS: [f32; 3] = [0.1, 0.124_314, 0.1];

/// Один треугольник декали в мировых координатах.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecalTriangle {
    pub vertices: [[f32; 3]; 3],
    pub uv: [[f32; 2]; 3],
    /// `1 − |d|/R` плоскости исходного треугольника: яркость вершин при создании ({ДИЗ sub_424780}).
    pub fade: f32,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length_squared(a: [f32; 3]) -> f32 {
    dot(a, a)
}

fn scaled(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn normalized(a: [f32; 3]) -> Option<[f32; 3]> {
    let length = length_squared(a).sqrt();
    (length > 1e-6 && length.is_finite()).then(|| scaled(a, 1.0 / length))
}

/// Ящик выборки геометрии для декали: `(min, max)`, тот же куб, что у отсечения.
#[must_use]
pub fn query_box(center: [f32; 3], radius: f32) -> ([f32; 3], [f32; 3]) {
    let half = radius * BOX_SCALE;
    (
        [center[0] - half, center[1] - half, center[2] - half],
        [center[0] + half, center[1] + half, center[2] + half],
    )
}

/// Отсекает многоугольник осевым ящиком `[c − half, c + half]` по очереди шестью плоскостями (`sub_4261F0`: внутри — на плоскости и ближе).
fn clip_to_box(polygon: Vec<[f32; 3]>, center: [f32; 3], half: f32) -> Vec<[f32; 3]> {
    let mut current = polygon;
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            if current.len() < 3 {
                return Vec::new();
            }
            // Расстояние до плоскости: ≤ 0 — внутри.
            let signed = |p: [f32; 3]| sign * (p[axis] - center[axis]) - half;
            let mut next = Vec::with_capacity(current.len() + 2);
            let mut previous = *current.last().unwrap_or(&current[0]);
            let mut previous_inside = signed(previous) <= 0.0;
            for &point in &current {
                let inside = signed(point) <= 0.0;
                if inside != previous_inside {
                    let along = sub(point, previous);
                    let denominator = sign * along[axis];
                    let crossing = if denominator.abs() >= 1e-5 {
                        let t = -signed(previous) / denominator;
                        [
                            previous[0] + along[0] * t,
                            previous[1] + along[1] * t,
                            previous[2] + along[2] * t,
                        ]
                    } else {
                        previous
                    };
                    next.push(crossing);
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

/// Проекция декали с центром `center` и радиусом `radius` на `triangles` (мировые треугольники, кандидаты выбирает [`query_box`]). Порядок результата — порядок исходных треугольников и веера отсечения.
#[must_use]
pub fn project(triangles: &[[[f32; 3]; 3]], center: [f32; 3], radius: f32) -> Vec<DecalTriangle> {
    let mut out = Vec::new();
    if !(radius.is_finite() && radius > 0.0) {
        return out;
    }
    let half = radius * BOX_SCALE;
    for triangle in triangles {
        if out.len() >= MAX_TRIANGLES {
            break;
        }
        let [v0, v1, v2] = *triangle;
        if length_squared(sub(v0, v1)) < DEGENERATE
            || length_squared(sub(v1, v2)) < DEGENERATE
            || length_squared(sub(v0, v2)) < DEGENERATE
        {
            continue;
        }
        let area = cross(sub(v0, v1), sub(v2, v1));
        if length_squared(area) < DEGENERATE {
            continue;
        }
        let Some(normal) = normalized(area) else {
            continue;
        };
        let distance = dot(sub(center, v0), normal);
        if distance.abs() >= radius {
            continue;
        }
        let fade = 1.0 - distance.abs() / radius;
        let span = (radius * radius - distance * distance).sqrt();
        if span < 1e-4 {
            continue;
        }
        let inverse = 0.5 / span;
        let Some(first) = normalized(cross(normal, TANGENT_AXIS)) else {
            continue;
        };
        let Some(second) = normalized(cross(normal, first)) else {
            continue;
        };
        let (t1, t2) = (scaled(first, inverse), scaled(second, inverse));
        let foot = sub(center, scaled(normal, distance));
        let (u0, w0) = (0.5 - dot(t1, foot), 0.5 - dot(t2, foot));
        // Сдвиг к стороне центра (см. {ОТСТ} в доке модуля).
        let lift = scaled(normal, LIFT * if distance >= 0.0 { 1.0 } else { -1.0 });
        let lifted = [0, 1, 2].map(|index| {
            let p = triangle[index];
            [p[0] + lift[0], p[1] + lift[1], p[2] + lift[2]]
        });
        let polygon = clip_to_box(lifted.to_vec(), center, half);
        if polygon.len() < 3 {
            continue;
        }
        let uv_of = |p: [f32; 3]| [dot(t1, p) + u0, dot(t2, p) + w0];
        for pair in 1..polygon.len() - 1 {
            if out.len() >= MAX_TRIANGLES {
                break;
            }
            let vertices = [polygon[0], polygon[pair], polygon[pair + 1]];
            out.push(DecalTriangle {
                vertices,
                uv: vertices.map(uv_of),
                fade,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Большой пол z = 0, обход по часовой сверху (нормаль `(v0−v1)×(v2−v1)` вверх).
    fn floor() -> [[f32; 3]; 3] {
        [[-10.0, -10.0, 0.0], [10.0, -10.0, 0.0], [10.0, 10.0, 0.0]]
    }

    fn lowest_z(triangles: &[DecalTriangle]) -> f32 {
        triangles
            .iter()
            .flat_map(|t| t.vertices)
            .map(|v| v[2])
            .fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn a_flat_floor_gets_a_clipped_patch_the_size_of_the_box() {
        let patch = project(&[floor()], [2.0, -1.0, 0.1], 1.0);
        assert!(!patch.is_empty());
        for vertex in patch.iter().flat_map(|t| t.vertices) {
            // Куб отсечения [c − 1.1·R, c + 1.1·R] по x и y.
            assert!(vertex[0] >= 2.0 - 1.1 - 1e-4 && vertex[0] <= 2.0 + 1.1 + 1e-4);
            assert!(vertex[1] >= -1.0 - 1.1 - 1e-4 && vertex[1] <= -1.0 + 1.1 + 1e-4);
            // След лежит над полом на сдвиг 0.005.
            assert!((vertex[2] - LIFT).abs() < 1e-5, "z = {}", vertex[2]);
        }
        // Площадь = куб 2.2 × 2.2 (пол его накрывает, если угол не мешает).
        let area: f32 = patch
            .iter()
            .map(|t| {
                0.5 * length_squared(cross(
                    sub(t.vertices[1], t.vertices[0]),
                    sub(t.vertices[2], t.vertices[0]),
                ))
                .sqrt()
            })
            .sum();
        assert!(area > 2.0 && area <= 2.2 * 2.2 + 1e-3, "area {area}");
    }

    #[test]
    fn the_centre_of_the_decal_maps_to_the_middle_of_the_texture() {
        let center = [1.0, -2.0, 0.3];
        let patch = project(&[floor()], center, 0.8);
        // Точка проекции центра на пол — (1, −2, 0): её UV = (0.5, 0.5) в любом из треугольников, куда она попадает.
        let foot = [1.0, -2.0, 0.0];
        let hit = patch
            .iter()
            .find(|t| {
                // Барицентрическая проверка по x, y.
                let [a, b, c] = t.vertices;
                let sign = |p: [f32; 3], q: [f32; 3], r: [f32; 3]| {
                    (p[0] - r[0]) * (q[1] - r[1]) - (q[0] - r[0]) * (p[1] - r[1])
                };
                let d1 = sign(foot, a, b);
                let d2 = sign(foot, b, c);
                let d3 = sign(foot, c, a);
                !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
            })
            .expect("центр проекции лежит в одном из треугольников");
        let [a, b, c] = hit.vertices;
        let barycentric = |p: [f32; 3]| {
            let v0 = sub(b, a);
            let v1 = sub(c, a);
            let v2 = sub(p, a);
            let d00 = dot(v0, v0);
            let d01 = dot(v0, v1);
            let d11 = dot(v1, v1);
            let d20 = dot(v2, v0);
            let d21 = dot(v2, v1);
            let denom = d00 * d11 - d01 * d01;
            let v = (d11 * d20 - d01 * d21) / denom;
            let w = (d00 * d21 - d01 * d20) / denom;
            (1.0 - v - w, v, w)
        };
        let (wa, wb, wc) = barycentric([1.0, -2.0, LIFT]);
        let u = wa * hit.uv[0][0] + wb * hit.uv[1][0] + wc * hit.uv[2][0];
        let v = wa * hit.uv[0][1] + wb * hit.uv[1][1] + wc * hit.uv[2][1];
        assert!(
            (u - 0.5).abs() < 1e-3 && (v - 0.5).abs() < 1e-3,
            "uv ({u}, {v})"
        );
    }

    #[test]
    fn a_tilted_slope_gets_the_decal_laid_on_it_not_on_the_flat_ground() {
        // Склон 45°: z = x.
        let slope = [[-5.0, -5.0, -5.0], [5.0, -5.0, 5.0], [5.0, 5.0, 5.0]];
        let center = [0.0, 0.0, 0.2];
        let patch = project(&[slope], center, 1.0);
        assert!(!patch.is_empty());
        for vertex in patch.iter().flat_map(|t| t.vertices) {
            // Вершина лежит на склоне (z ≈ x), а не на плоскости z = 0.
            assert!((vertex[2] - vertex[0]).abs() < 0.02, "{vertex:?}");
        }
        assert!(patch
            .iter()
            .flat_map(|t| t.vertices)
            .any(|v| v[2].abs() > 0.3));
    }

    #[test]
    fn a_step_gets_both_the_tread_and_the_riser() {
        // Ступень: пол z = 0 при x < 0, подступенок x = 0 (0 ≤ z ≤ 0.4), проступь z = 0.4 при x > 0.
        let low = [[-5.0, -5.0, 0.0], [0.0, -5.0, 0.0], [0.0, 5.0, 0.0]];
        let riser = [[0.0, -5.0, 0.0], [0.0, -5.0, 0.4], [0.0, 5.0, 0.4]];
        let tread = [[0.0, -5.0, 0.4], [5.0, -5.0, 0.4], [5.0, 5.0, 0.4]];
        let patch = project(&[low, riser, tread], [0.2, 0.0, 0.2], 0.8);
        let heights: Vec<f32> = patch
            .iter()
            .flat_map(|t| t.vertices)
            .map(|v| v[2])
            .collect();
        assert!(heights.iter().any(|z| *z < 0.05), "пол ступени без следа");
        assert!(heights.iter().any(|z| *z > 0.35), "проступь без следа");
        assert!(patch.len() >= 3);
    }

    #[test]
    fn a_surface_farther_than_the_radius_gets_nothing() {
        assert!(project(&[floor()], [0.0, 0.0, 1.5], 1.0).is_empty());
        assert!(project(&[floor()], [0.0, 0.0, 1.0], 1.0).is_empty());
    }

    #[test]
    fn a_triangle_outside_the_box_gets_nothing() {
        let far = [[50.0, 50.0, 0.0], [60.0, 50.0, 0.0], [60.0, 60.0, 0.0]];
        assert!(project(&[far], [0.0, 0.0, 0.1], 1.0).is_empty());
    }

    #[test]
    fn fade_falls_with_the_distance_to_the_plane() {
        let near = project(&[floor()], [0.0, 0.0, 0.1], 1.0);
        let far = project(&[floor()], [0.0, 0.0, 0.8], 1.0);
        assert!((near[0].fade - 0.9).abs() < 1e-4);
        assert!((far[0].fade - 0.2).abs() < 1e-4);
    }

    #[test]
    fn the_lift_goes_toward_the_centre_whatever_the_winding() {
        let flipped = [floor()[0], floor()[2], floor()[1]];
        let above = project(&[floor()], [0.0, 0.0, 0.2], 1.0);
        let above_flipped = project(&[flipped], [0.0, 0.0, 0.2], 1.0);
        assert!(lowest_z(&above) > 0.0 && lowest_z(&above_flipped) > 0.0);
        let below = project(&[floor()], [0.0, 0.0, -0.2], 1.0);
        assert!(below.iter().flat_map(|t| t.vertices).all(|v| v[2] < 0.0));
    }

    #[test]
    fn degenerate_triangles_are_skipped() {
        let sliver = [[0.0, 0.0, 0.0], [0.01, 0.0, 0.0], [0.0, 0.01, 0.0]];
        assert!(project(&[sliver], [0.0, 0.0, 0.1], 1.0).is_empty());
        assert!(project(&[floor()], [0.0, 0.0, 0.1], 0.0).is_empty());
        assert!(project(&[floor()], [0.0, 0.0, 0.1], f32::NAN).is_empty());
    }

    #[test]
    fn the_triangle_count_is_capped() {
        let many = vec![floor(); MAX_TRIANGLES * 2];
        assert_eq!(project(&many, [0.0, 0.0, 0.1], 1.0).len(), MAX_TRIANGLES);
    }
}
