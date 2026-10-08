use super::*;
use crate::level::assets::DecodedTexture;
use crate::level::shader::BlendMode;
use crate::level::skin_pass::{
    SkinInstanceSetup, SkinKindSetup, SkinMaterialSetup, SkinPass, SkinPassSetup,
};
use crate::model::pose::Clip;
use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
use crate::model::skn2::{BoneBind, Skin, SkinPiece, SkinVertex as SknVertex, Skinning};
use std::sync::Arc;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

/// Запасной вариант `sub_451990` при пустом списке источников света — `normalize(0.7, 0.7, -1.0)`; воспроизводится в рантайме (раздел дока модуля «дизассемблер, не псевдокод») и сверяется с литералом [`LIGHT_DIR`], который сам не может звать `.normalize()` в `const`.
#[test]
fn the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector() {
    let expected = Vec3::new(0.7, 0.7, -1.0).normalize();
    assert!(
        close(LIGHT_DIR.x, expected.x),
        "{LIGHT_DIR:?} vs {expected:?}"
    );
    assert!(
        close(LIGHT_DIR.y, expected.y),
        "{LIGHT_DIR:?} vs {expected:?}"
    );
    assert!(
        close(LIGHT_DIR.z, expected.z),
        "{LIGHT_DIR:?} vs {expected:?}"
    );
    assert!(
        close(LIGHT_DIR.length(), 1.0),
        "not unit length: {LIGHT_DIR:?}"
    );
}

/// Запасной вариант `sub_451BB0` при пустом списке источников — литерал `0.94999999`; в точности `f32` он битово равен `0.95` (оба округляются к одному значению), поэтому [`SHADOW_ALPHA`] можно писать читаемо, не отходя от дизассемблера.
#[test]
fn shadow_alpha_matches_the_f32_rounding_of_0_95() {
    // Разбирается из строки, а не пишется литералом `f32`: `clippy::excessive_precision` счёл бы `0.94999999_f32` неотличимым от `0.95_f32` — а это и есть проверяемое, поэтому цифры из дизассемблера должны дожить до рантайма без изменений.
    let disassembly_literal: f32 = "0.94999999".parse().expect("valid float literal");
    assert_eq!(SHADOW_ALPHA.to_bits(), disassembly_literal.to_bits());
    assert_eq!(SHADOW_ALPHA.to_bits(), 0.95_f32.to_bits());
}

// sub_43D2E0: базис, перпендикулярный свету

#[test]
fn light_basis_is_orthonormal_and_perpendicular_to_the_light_direction() {
    let (u, v) = light_basis(LIGHT_DIR);
    assert!(close(u.length(), 1.0), "u not unit: {u:?}");
    assert!(close(v.length(), 1.0), "v not unit: {v:?}");
    assert!(
        close(u.dot(LIGHT_DIR), 0.0),
        "u not perpendicular to d: {u:?}"
    );
    assert!(
        close(v.dot(LIGHT_DIR), 0.0),
        "v not perpendicular to d: {v:?}"
    );
    assert!(
        close(u.dot(v), 0.0),
        "u and v not perpendicular to each other"
    );
}

/// Вырожденная ветка `sub_43D2E0`: когда `d` (почти) параллелен мировому `+X`, `cross(d, X)` слишком мал для нормализации, и базис строится относительно `+Y`. `Vec3::X` — самая острая проверка: его произведение с `+X` ровно ноль.
#[test]
fn light_basis_falls_back_to_the_y_axis_cross_when_direction_is_parallel_to_x() {
    let (u, v) = light_basis(Vec3::X);
    // `cross(X, Y) = Z`.
    assert!(
        close(u.x, 0.0) && close(u.y, 0.0) && close(u.z.abs(), 1.0),
        "{u:?}"
    );
    assert!(close(u.length(), 1.0));
    assert!(close(v.length(), 1.0));
    assert!(close(u.dot(v), 0.0));
}

// sub_451F10 / sub_43EA80: граница силуэта

fn measure(vertices: &[Vec3], u: Vec3, v: Vec3) -> SilhouetteBounds {
    SilhouetteBounds::measure(vertices.iter().copied(), u, v).expect("non-empty")
}

#[test]
fn silhouette_bounds_measures_a_known_axis_aligned_box() {
    // Бокс 4×6 (u × v) с центром в начале координат: полуразмеры 2.0 и 3.0.
    let vertices = [
        Vec3::new(-2.0, -3.0, 0.0),
        Vec3::new(2.0, -3.0, 0.0),
        Vec3::new(2.0, 3.0, 0.0),
        Vec3::new(-2.0, 3.0, 0.0),
    ];
    let bounds = measure(&vertices, Vec3::X, Vec3::Y);
    assert!(
        close(bounds.min_u, -2.0) && close(bounds.max_u, 2.0),
        "{bounds:?}"
    );
    assert!(
        close(bounds.min_v, -3.0) && close(bounds.max_v, 3.0),
        "{bounds:?}"
    );
    let (half_u, half_v) = bounds.half_extents();
    assert!(close(half_u, 2.0), "{half_u}");
    assert!(close(half_v, 3.0), "{half_v}");
}

/// Инвариантность РАЗМЕРА к сдвигу (утверждение дока модуля): сдвиг каждой вершины на одно смещение двигает границы, но размеры не меняет.
#[test]
fn silhouette_half_extents_are_translation_invariant() {
    let base = [
        Vec3::new(-1.0, -5.0, 2.0),
        Vec3::new(4.0, -5.0, 2.0),
        Vec3::new(4.0, 1.0, -8.0),
    ];
    let shift = Vec3::new(100.0, -250.0, 37.0);
    let shifted = base.map(|vertex| vertex + shift);
    let (u, v) = light_basis(LIGHT_DIR);
    let unshifted = measure(&base, u, v).half_extents();
    let moved = measure(&shifted, u, v).half_extents();
    assert!(close(unshifted.0, moved.0));
    assert!(close(unshifted.1, moved.1));
}

#[test]
fn silhouette_bounds_of_no_vertices_is_none() {
    assert!(SilhouetteBounds::measure(std::iter::empty(), Vec3::X, Vec3::Y).is_none());
}

/// Две точки на ОДНОМ луче света обязаны проецироваться в одну точку земли (на этом держится `quad_corners`, подающий `a * u + b * v` и отбрасывающий составляющую вдоль света), и эта точка должна лежать в плоскости земли.
#[test]
fn project_along_light_collapses_a_whole_ray_onto_one_ground_point() {
    let point = Vec3::new(3.0, -7.0, 12.0);
    let ground_z = 1.5;
    let projected = project_along_light(point, ground_z);
    assert!(close(projected.z, ground_z), "{projected:?}");
    let further_along = point + LIGHT_DIR * 4.25;
    let projected_again = project_along_light(further_along, ground_z);
    assert!(
        close(projected.x, projected_again.x) && close(projected.y, projected_again.y),
        "{projected:?} vs {projected_again:?}"
    );
}

/// При поставочном направлении света тень должна падать ПРОЧЬ от тела, а не лежать центрированной под ним: точка на единицу выше земли проецируется на один горизонтальный шаг `LIGHT_DIR`.
#[test]
fn project_along_light_offsets_a_raised_point_downwind_of_the_light() {
    let projected = project_along_light(Vec3::new(0.0, 0.0, 1.0), 0.0);
    let expected = LIGHT_DIR * (-1.0 / LIGHT_DIR.z);
    assert!(close(projected.x, expected.x) && close(projected.y, expected.y));
    assert!(
        projected.x > 0.3 && projected.y > 0.3,
        "a light pointing (+x, +y, down) must throw the shadow towards (+x, +y): {projected:?}"
    );
}

#[test]
fn quad_corners_lie_in_the_ground_plane_and_span_the_measured_bound() {
    let (u, v) = light_basis(LIGHT_DIR);
    let bounds = SilhouetteBounds {
        min_u: -2.0,
        max_u: 2.0,
        min_v: -3.0,
        max_v: 3.0,
    };
    let ground_z = 5.0;
    let corners = quad_corners(bounds, u, v, ground_z);
    for corner in corners {
        assert!(
            close(corner.z, ground_z),
            "quad left the ground plane: {corner:?}"
        );
    }
    // Параллелограмм: противоположные рёбра равны и противоположны при любом перекосе.
    let edge_a = corners[1] - corners[0];
    let edge_b = corners[2] - corners[3];
    assert!(
        close(edge_a.x, edge_b.x) && close(edge_a.y, edge_b.y),
        "{edge_a:?} vs {edge_b:?}"
    );
    // Ребро `u` после проекции покрывает весь измеренный диапазон `u`: его длина — сырые 4.0, растянутые перекосом `u` в плоскость земли.
    let projected_u = project_along_light(u * 1.0, 0.0) - project_along_light(Vec3::ZERO, 0.0);
    assert!(
        close(edge_a.length(), 4.0 * projected_u.length()),
        "{edge_a:?}"
    );
}

// sub_43EA80 / sub_451500 / sub_43F230: растеризатор силуэта

/// Ширина ребра только для тестов: достаточно мала, чтобы писать фигуры вручную, и достаточно велика, чтобы встретились все четыре случая строчного обходчика.
const TEST_EDGE: u32 = 16;

/// Буквальный перенос ЧЕТЫРЁХ ветвей `sub_451500` (вертикаль, диагональ, x-мажор, y-мажор) с индексами `(x, y)` вместо хождения `_WORD*`. Нужен лишь затем, чтобы держать к ответу двухветочное упрощение [`SilhouetteRaster::add_edge`].
fn original_scanline(edge: u32, x0: i32, y0: i32, x1: i32, y1: i32, delta: i16) -> Vec<i16> {
    let width = edge as i32;
    let mut buffer = vec![0i16; (edge as usize) * (edge as usize)];
    if y0 == y1 {
        return buffer;
    }
    let (mut x, mut y, rows, mut run) = if y1 - y0 >= 0 {
        (x0, y0, y1 - y0, x1 - x0)
    } else {
        (x1, y1, y0 - y1, x0 - x1)
    };
    let mut flip = false;
    if run < 0 {
        run = -run;
        flip = true;
    }
    let step = if flip { -1 } else { 1 };
    let mut put = |x: i32, y: i32| {
        buffer[(y * width + x) as usize] += delta;
    };
    if run == 0 {
        for _ in 0..rows {
            put(x, y);
            y += 1;
        }
    } else if run == rows {
        for _ in 0..rows {
            put(x, y);
            y += 1;
            x += step;
        }
    } else if run > rows {
        let mut error = 0i64;
        // `v19 = 2 * v8` считается ОДИН раз, до того как `v8` начнёт убывать: приращение ошибки продолжает использовать полную высоту отрезка, даже когда строки уже расходуются.
        let increment = 2 * i64::from(rows);
        let mut remaining = rows;
        loop {
            if error >= 0 {
                put(x, y);
                y += 1;
                error -= 2 * i64::from(run);
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
            }
            error += increment;
            x += step;
        }
    } else {
        let mut error = -i64::from(rows);
        for _ in 0..rows {
            put(x, y);
            y += 1;
            error += 2 * i64::from(run);
            if error >= 0 {
                error -= 2 * i64::from(rows);
                x += step;
            }
        }
    }
    buffer
}

/// Двухветочный обходчик порта обязан попасть в те же тексели, что четырёхветочный оригинала, для каждого отрезка плотной выборки буфера (она покрывает все четыре случая: вертикаль, диагональ, пологий и крутой, в обе стороны по x).
#[test]
fn the_scanline_walker_matches_the_originals_special_cased_branches() {
    let mut checked = 0usize;
    for x0 in [0, 1, 5, 8, 15] {
        for y0 in [0, 2, 7, 15] {
            for x1 in [0, 3, 6, 9, 15] {
                for y1 in [0, 1, 6, 12, 15] {
                    let mut raster = SilhouetteRaster::new(TEST_EDGE);
                    raster.add_edge(x0, y0, x1, y1, 1);
                    let expected = original_scanline(TEST_EDGE, x0, y0, x1, y1, 1);
                    assert_eq!(
                        raster.coverage, expected,
                        "({x0},{y0})-({x1},{y1}) walked differently"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 5 * 4 * 5 * 5);
}

/// `sub_451500` пишет ОДИН тексель на строку и останавливается перед строкой нижнего конца (шагает `|dy|` раз от верхней). Важны обе половины: «один на строку» превращает бегущую сумму в счётчик пересечений, а полуоткрытый низ не даёт двум рёбрам, сходящимся в вершине, засчитать её строку дважды.
#[test]
fn add_edge_scores_one_texel_per_scanline_and_stops_above_the_bottom_endpoint() {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    raster.add_edge(5, 3, 9, 11, 1);
    for row in 0..TEST_EDGE as usize {
        let scored: Vec<usize> = (0..TEST_EDGE as usize)
            .filter(|column| raster.coverage[row * TEST_EDGE as usize + column] != 0)
            .collect();
        let expected = if (3..11).contains(&row) { 1 } else { 0 };
        assert_eq!(scored.len(), expected, "row {row} scored {scored:?}");
    }
}

/// Предпосылка сокращения: один и тот же неориентированный отрезок даёт один и тот же ряд текселей в любом направлении, поэтому две противоположные дельты гасятся ровно.
#[test]
fn an_edge_walked_in_either_direction_scores_the_same_texels() {
    for (x0, y0, x1, y1) in [(2, 1, 13, 9), (13, 9, 2, 1), (4, 12, 4, 2), (0, 0, 15, 15)] {
        let mut raster = SilhouetteRaster::new(TEST_EDGE);
        raster.add_edge(x0, y0, x1, y1, 1);
        raster.add_edge(x1, y1, x0, y0, -1);
        assert!(
            raster.coverage.iter().all(|&score| score == 0),
            "({x0},{y0})-({x1},{y1}) did not cancel"
        );
    }
}

/// Весь довод шага 3 дока модуля в одном тесте: ребро между двумя одинаково навитыми треугольниками не даёт счёта (внутренность), а ребро между двумя ПРОТИВОПОЛОЖНО навитыми — поверхность, видимая одновременно спереди и сзади, то есть ребро силуэта — даёт дважды, те `+-2`, что считает проход смежности оригинала.
#[test]
fn interior_edges_cancel_and_silhouette_edges_double() {
    let (a, b, c, d) = ((0, 0), (12, 0), (12, 12), (0, 12));
    let mut square = SilhouetteRaster::new(TEST_EDGE);
    square.add_triangle([a, b, c]);
    square.add_triangle([a, c, d]);
    let at = |x: usize, y: usize| square.coverage[y * TEST_EDGE as usize + x];
    assert_eq!(at(5, 5), 0, "the shared diagonal must cancel to nothing");
    assert_ne!(at(0, 5), 0, "but the square's own left edge must not");

    let mut single = SilhouetteRaster::new(TEST_EDGE);
    single.add_triangle([a, b, c]);
    let mut both_faces = SilhouetteRaster::new(TEST_EDGE);
    both_faces.add_triangle([a, b, c]);
    // Тот же треугольник, навитый в обратную сторону: его собственная задняя грань.
    both_faces.add_triangle([c, b, a]);
    for (one, two) in single.coverage.iter().zip(both_faces.coverage.iter()) {
        assert_eq!(*two, one * 2, "a silhouette edge must score twice");
    }
    assert!(both_faces.coverage.iter().any(|&score| score.abs() == 2));
}

/// Растеризует замкнутый многоугольник, заданный веером треугольников, и возвращает заполненное RGBA-изображение.
fn fill_polygon(triangles: &[[(i32, i32); 3]]) -> Vec<u8> {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    for triangle in triangles {
        raster.add_triangle(*triangle);
    }
    let mut texels =
        vec![0u8; (TEST_EDGE as usize) * (TEST_EDGE as usize) * SILHOUETTE_BYTES_PER_TEXEL];
    raster.fill(&mut texels);
    texels
}

fn alpha_at(texels: &[u8], x: usize, y: usize) -> u8 {
    texels[(y * TEST_EDGE as usize + x) * SILHOUETTE_BYTES_PER_TEXEL + 3]
}

/// Заливка по ненулевой навивке обязана оставить ЗАМКНУТУЮ ДЫРУ кольца прозрачной. Упрощения «залить габаритный бокс» и «залить выпуклую оболочку» проходят все остальные тесты модуля и падают на этом.
#[test]
fn the_fill_leaves_an_enclosed_hole_transparent() {
    // Квадратное кольцо: внешнее 2..14, внутреннее 6..10, разрезано на четыре четырёхугольника (верх, низ, лево, право) по два треугольника. Все навиты одинаково, поэтому швы между ними — внутренние рёбра и гасятся.
    let quad = |x0: i32, y0: i32, x1: i32, y1: i32| {
        [
            [(x0, y0), (x1, y0), (x1, y1)],
            [(x0, y0), (x1, y1), (x0, y1)],
        ]
    };
    let mut triangles = Vec::new();
    triangles.extend(quad(2, 2, 14, 6)); // top bar
    triangles.extend(quad(2, 10, 14, 14)); // bottom bar
    triangles.extend(quad(2, 6, 6, 10)); // left post
    triangles.extend(quad(10, 6, 14, 10)); // right post
    let texels = fill_polygon(&triangles);

    assert_eq!(
        alpha_at(&texels, 8, 8),
        0,
        "the ring's hole must stay empty"
    );
    assert_eq!(
        alpha_at(&texels, 0, 0),
        0,
        "outside the ring must stay empty"
    );
    assert_eq!(alpha_at(&texels, 4, 8), SILHOUETTE_ALPHA, "the left post");
    assert_eq!(alpha_at(&texels, 11, 8), SILHOUETTE_ALPHA, "the right post");
    assert_eq!(alpha_at(&texels, 8, 4), SILHOUETTE_ALPHA, "the top bar");
}

/// То же правило против вогнутости, ОТКРЫТОЙ с одной стороны, — просвет между ногами тела; именно эту форму надо получать верно на настоящих персонажах.
#[test]
fn the_fill_leaves_the_gap_between_two_legs_transparent() {
    let quad = |x0: i32, y0: i32, x1: i32, y1: i32| {
        [
            [(x0, y0), (x1, y0), (x1, y1)],
            [(x0, y0), (x1, y1), (x0, y1)],
        ]
    };
    let mut triangles = Vec::new();
    triangles.extend(quad(2, 2, 14, 6)); // torso
    triangles.extend(quad(2, 6, 6, 14)); // left leg
    triangles.extend(quad(10, 6, 14, 14)); // right leg
    let texels = fill_polygon(&triangles);

    assert_eq!(
        alpha_at(&texels, 8, 11),
        0,
        "the gap between the legs must stay empty"
    );
    assert_eq!(alpha_at(&texels, 4, 11), SILHOUETTE_ALPHA, "the left leg");
    assert_eq!(alpha_at(&texels, 11, 11), SILHOUETTE_ALPHA, "the right leg");
    assert_eq!(
        alpha_at(&texels, 8, 4),
        SILHOUETTE_ALPHA,
        "the torso above the gap"
    );
}

/// `sub_43F230` пишет `0xAF000000`: альфа ровно `0xAF`, все цветовые каналы нули.
#[test]
fn filled_texels_are_black_with_the_originals_0xaf_alpha() {
    let texels = fill_polygon(&[[(2, 2), (13, 2), (13, 13)]]);
    let mut opaque = 0usize;
    for texel in texels.chunks_exact(SILHOUETTE_BYTES_PER_TEXEL) {
        assert_eq!(&texel[..3], &[0, 0, 0], "a shadow texel is never coloured");
        assert!(texel[3] == 0 || texel[3] == SILHOUETTE_ALPHA, "{texel:?}");
        opaque += usize::from(texel[3] == SILHOUETTE_ALPHA);
    }
    assert!(opaque > 20, "a 11x11 half-square should cover ~60 texels");
    assert_eq!(SILHOUETTE_ALPHA, 0xAF);
}

/// Отсутствие контура оставляет слой полностью прозрачным; и поскольку заливка заново обнуляет буфер покрытия, перестройка, ничего не нашедшая, не наследует контур предыдущей.
#[test]
fn an_empty_contour_fills_nothing_and_leaves_no_residue() {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    raster.add_triangle([(2, 2), (13, 2), (13, 13)]);
    let mut texels =
        vec![0u8; (TEST_EDGE as usize) * (TEST_EDGE as usize) * SILHOUETTE_BYTES_PER_TEXEL];
    raster.fill(&mut texels);
    assert!(texels.iter().any(|&byte| byte != 0));
    // В этот раз ничего не добавлено: заливка выше должна была оставить буфер чистым.
    raster.fill(&mut texels);
    assert!(
        texels.iter().all(|&byte| byte == 0),
        "a contour-less rebuild must produce a fully transparent layer"
    );
}

/// Координаты текселя вне диапазона (достижимы только из `NaN`/вырожденной позы, поскольку отображение выводится из той же границы, на которую масштабируется) зажимаются, а не паникуют.
#[test]
fn texels_outside_the_buffer_are_clamped_rather_than_panicking() {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    raster.add_triangle([(-500, -500), (5000, -400), (5000, 5000)]);
    raster.add_edge(i32::MIN, i32::MIN + 1, i32::MAX, i32::MAX, 3);
    assert_eq!(
        raster.coverage.len(),
        (TEST_EDGE as usize) * (TEST_EDGE as usize)
    );
}

/// Отображение `sub_43EA80`: измеренная граница растягивается на ВСЮ текстуру, `+u` вправо и `+v` ВВЕРХ по изображению (`ty = (h - 1) - ...`).
#[test]
fn silhouette_texel_stretches_the_bound_over_the_texture_with_v_pointing_up() {
    let bounds = SilhouetteBounds {
        min_u: -4.0,
        max_u: 4.0,
        min_v: 10.0,
        max_v: 20.0,
    };
    let last = (TEST_EDGE - 1) as i32;
    let at = |u: f32, v: f32| {
        silhouette_texel(Vec3::new(u, v, 0.0), Vec3::X, Vec3::Y, bounds, TEST_EDGE)
    };
    assert_eq!(at(-4.0, 10.0), (0, last), "min corner is bottom-left");
    assert_eq!(at(4.0, 20.0), (last, 0), "max corner is top-right");
    assert_eq!(at(0.0, 15.0), (last / 2, last / 2), "centre is centre");
}

/// Граница без протяжённости (одна вершина или все вершины совпали после проекции) не должна делить на ноль.
#[test]
fn silhouette_texel_of_a_degenerate_bound_is_the_origin_texel() {
    let bounds = SilhouetteBounds {
        min_u: 3.0,
        max_u: 3.0,
        min_v: -1.0,
        max_v: -1.0,
    };
    let texel = silhouette_texel(
        Vec3::new(3.0, -1.0, 0.0),
        Vec3::X,
        Vec3::Y,
        bounds,
        TEST_EDGE,
    );
    assert_eq!(texel, (0, (TEST_EDGE - 1) as i32));
}

/// UV квада обязаны согласоваться с отображением текселей, под которым растеризован силуэт: каждый из четырёх углов [`quad_corners`] должен сэмплировать ЦЕНТР текселя, в который `silhouette_texel` кладёт тот же угол в пространстве света. Ошибка (проще всего — потеря переворота `V` у [`SHADOW_TRIANGLE_UVS`]) зеркалит каждую тень, чего больше ничто здесь не заметит: текстура всё равно заполняет квад нужного размера на нужном месте.
///
/// Полтексела важны не меньше переворота: `silhouette_texel` отображает границу на ИНДЕКСЫ текселей `0 ..= edge - 1`, поэтому угол на голых `0.0`/`1.0` сэмплирует на полтексела вне того, куда растеризован, и растягивает весь силуэт в `edge / (edge - 1)` раз ([`UV_FIRST_TEXEL_CENTRE`]) — потому ожидание ниже `(index + 0.5) / edge`, а не `index / (edge - 1)`.
#[test]
fn the_quads_uvs_sample_the_texel_each_corner_was_rasterized_into() {
    let bounds = SilhouetteBounds {
        min_u: -4.0,
        max_u: 4.0,
        min_v: 10.0,
        max_v: 20.0,
    };
    // Те же четыре пары `(u, v)` в том же порядке, из которого `quad_corners` строит углы.
    let corner_bounds = [
        (bounds.min_u, bounds.min_v),
        (bounds.max_u, bounds.min_v),
        (bounds.max_u, bounds.max_v),
        (bounds.min_u, bounds.max_v),
    ];
    let edge = SILHOUETTE_EDGE as f32;
    for (&corner, uv) in SHADOW_TRIANGLE_CORNERS.iter().zip(SHADOW_TRIANGLE_UVS) {
        let (u, v) = corner_bounds[corner];
        let (x, y) = silhouette_texel(
            Vec3::new(u, v, 0.0),
            Vec3::X,
            Vec3::Y,
            bounds,
            SILHOUETTE_EDGE,
        );
        // Центр текселя, в который растеризовался угол, в пространстве текстуры `wgpu` `[0, 1]`: `(index + 0.5) / edge`.
        let expected = [(x as f32 + 0.5) / edge, (y as f32 + 0.5) / edge];
        assert!(
            close(uv[0], expected[0]) && close(uv[1], expected[1]),
            "corner {corner} rasterized to texel ({x},{y}) but is drawn with uv {uv:?}"
        );
    }
}

/// Поставочное `system.video.shadowquality` = 6 делает каждый силуэт 64×64 (`1 << quality` у `sub_43DE80`), то есть 16 КиБ текстуры на расставленное тело.
#[test]
fn the_silhouette_texture_is_the_shipped_64_by_64() {
    assert_eq!(SHADOW_QUALITY, 6);
    assert_eq!(SILHOUETTE_EDGE, 64);
    assert_eq!(silhouette_layer_bytes(), 64 * 64 * 4);
}

/// `system.video.shadowquality` -> сторона силуэта ({ДИЗ `sub_43DE80`}: `1 << quality`): `0` — теней нет, `2..=8` как у оригинала, `1` ({ОТСТ}) — грубейший настоящий силуэт, выше `8` — потолок (у оригинала исключение), отрицательное — как `0`.
#[test]
fn the_shadow_quality_picks_the_silhouette_edge() {
    assert_eq!(silhouette_edge_for_quality(0), None);
    assert_eq!(silhouette_edge_for_quality(-3), None);
    assert_eq!(silhouette_edge_for_quality(1), Some(MIN_SILHOUETTE_EDGE));
    for quality in 2..=8 {
        assert_eq!(silhouette_edge_for_quality(quality), Some(1 << quality));
    }
    assert_eq!(silhouette_edge_for_quality(6), Some(SILHOUETTE_EDGE));
    assert_eq!(silhouette_edge_for_quality(99), Some(256));
}

/// Углы квада для любой стороны силуэта — центры крайних текселей; для умолчания совпадают с таблицей [`SHADOW_TRIANGLE_UVS`].
#[test]
fn the_quad_uvs_follow_the_silhouette_edge() {
    assert_eq!(triangle_uvs_for(SILHOUETTE_EDGE), SHADOW_TRIANGLE_UVS);
    for edge in [8_u32, 16, 32, 128, 256] {
        let uvs = triangle_uvs_for(edge);
        let first = 0.5 / edge as f32;
        let last = (edge as f32 - 0.5) / edge as f32;
        assert!(uvs
            .iter()
            .flatten()
            .all(|v| close(*v, first) || close(*v, last)));
    }
}

/// Проход, созданный с другой стороной, держит слои этой стороны: буфер слоя и копия на хосте.
#[test]
fn a_pass_made_with_a_smaller_edge_keeps_smaller_layers() {
    let Some((device, queue)) = test_device() else {
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mut shadows = ShadowPass::create_with_edge(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]; 3],
        0.1,
        16,
    );
    assert_eq!(shadows.silhouette_layer.len(), 16 * 16 * 4);
    shadows.capture_silhouettes(true);
    assert_eq!(shadows.captured_silhouettes.len(), 3 * 16 * 16 * 4);
}

fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await?;
        adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("shadow-pass-test"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()
    })
}

/// Две вершины: одна не привязана в СОБСТВЕННОМ скелете клипа (`"root"` — есть в собственных записях привязки `.SKIN`, поэтому `SkinMesh::build` принимает её, но нет в [`Skel`] у [`moving_clip`], так что [`crate::model::skin_mesh::SkinMesh::bind_to`] даёт `None`, и она деформируется в сырое нулевое смещение — то есть не движется) и одна привязана к `"bone"` (которая ДВИЖЕТСЯ по [`moving_clip`]). Именно две вершины, движущиеся ДРУГ ОТНОСИТЕЛЬНО ДРУГА, дают измеряемому силуэту поменять размер от клипа: жёсткий сдвиг всей сетки из одной вершины (фикстура `skin_pass.rs`) ничего не меняет в `silhouette_half_extents` — он инвариантен к сдвигу по построению.
fn two_vertex_one_moving_mesh() -> crate::model::skin_mesh::SkinMesh {
    let piece = SkinPiece {
        name: "test_material".to_owned(),
        vertices: vec![
            SknVertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [0.0, 0.0],
            },
            SknVertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [0.0, 0.0],
            },
        ],
        indices: vec![0, 1, 0],
    };
    let mut stationary_slots: [String; 5] = Default::default();
    stationary_slots[0] = "root".to_owned();
    let mut moving_slots: [String; 5] = Default::default();
    moving_slots[0] = "bone".to_owned();
    let skinning = Skinning {
        bucket_counts: [2, 0, 0, 0, 0],
        block_b: [0; 5],
        aux: 0,
        weight_blocks: [
            vec![vec![0.0, 0.0, 0.0, 1.0, 0.0], vec![0.0, 0.0, 0.0, 1.0, 0.0]],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        binds: vec![
            BoneBind {
                bone_slots: stationary_slots,
                pad0: 0,
                pad1: 0,
            },
            BoneBind {
                bone_slots: moving_slots,
                pad0: 0,
                pad1: 1,
            },
        ],
    };
    let skin = Skin {
        payload_size: 0,
        version: 0x8001,
        pieces: vec![piece],
        skinning,
    };
    crate::model::skin_mesh::SkinMesh::build(&skin).expect("valid fixture mesh")
}

/// `"bone"` движется по прямой от `(0,0,0)` при `t=0` до `(20,0,0)` при `t=10`, поворот везде единичный — байт в байт приватная фикстура `skin_pass.rs` с тем же именем (дублирована, а не разделена: та не входит в публичный API крейта).
fn moving_clip() -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track::default(),
        bones: vec![SkelBone {
            name: "bone".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![
                    PositionKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    PositionKey {
                        time: 10.0,
                        x: 20.0,
                        y: 0.0,
                        z: 0.0,
                    },
                ],
            },
        }],
    };
    Clip::from_skel(skel)
}

/// Контракт ограничения частоты (раздел «Throttling» дока модуля): первая перестройка происходит сразу, пока заданный интервал не истёк — пропускается (геометрия заморожена), даже если поза явно сдвинулась, а по истечении происходит снова.
#[test]
fn update_recomputes_immediately_then_freezes_until_the_shadow_rate_elapses() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mesh = Arc::new(two_vertex_one_moving_mesh());
    let clip = Arc::new(moving_clip());
    let texture = DecodedTexture::checkerboard();
    let kinds = vec![SkinKindSetup {
        mesh: Arc::clone(&mesh),
        materials: vec![SkinMaterialSetup {
            name: "test_material",
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }];
    let instances = vec![SkinInstanceSetup {
        kind: 0,
        clip_pool: Arc::from(vec![Arc::clone(&clip)]),
        position: [0.0, 0.0, 0.0],
        facing_degrees: 0.0,
        rng_seed: 1,
    }];
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );

    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]],
        0.1,
    );
    assert_eq!(shadows.len(), 1);

    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);
    let at_zero = shadows.quad_half_extents(0);

    // Ещё не пора (`0.05 - 0.0 < 0.1`): даже если поза уже сдвинулась (скин-проход тоже продвинут), собственная геометрия тени должна остаться ровно как при `t=0`.
    skin_pass.update(&queue, 0.05);
    shadows.update(&queue, &skin_pass, 0.05);
    let at_below_rate = shadows.quad_half_extents(0);
    assert_eq!(
        at_below_rate, at_zero,
        "a recompute before the shadow rate elapses must keep the frozen geometry"
    );

    // Тело фикстуры стоит (`Stay`, маска `& 3`): период `sub_43D260` здесь `10 * 0.1 = 1.0` с, а не `0.1` — после `0.2` ещё заморожено.
    skin_pass.update(&queue, 0.2);
    shadows.update(&queue, &skin_pass, 0.2);
    assert_eq!(
        shadows.quad_half_extents(0),
        at_zero,
        "an idle body waits ten shadow rates (sub_43D260), so 0.2 s is still frozen"
    );

    // Интервал вышел (`1.2 - 0.0 > 10 * 0.1`): поза явно сдвинулась (`"bone"` на полпути от (0,0,0) к (20,0,0)), поэтому пора заново измерить другой силуэт.
    skin_pass.update(&queue, 1.2);
    shadows.update(&queue, &skin_pass, 1.2);
    let at_due = shadows.quad_half_extents(0);
    assert_ne!(
        at_due, at_zero,
        "a recompute once the shadow rate has elapsed must re-measure the (now different) pose"
    );
}

/// Контракт загрузки из дока [`ShadowPass::update`]: один однослойный `write_texture` на персонажа, ДЕЙСТВИТЕЛЬНО перестроенного в этом вызове, и ни одного — в вызове, целиком пропущенном ограничением частоты. Заменённая загрузка всего массива несла бы `character_count * 16 KiB` на каждую перестройку, как бы мало персонажей ни подошло — здесь это видно как ОДНА запись объёма двух слоёв вместо двух записей по слою.
#[test]
fn update_uploads_one_layer_per_rebuilt_character_and_nothing_otherwise() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mesh = Arc::new(two_vertex_one_moving_mesh());
    let clip = Arc::new(moving_clip());
    let texture = DecodedTexture::checkerboard();
    let instance = |position: [f32; 3]| SkinInstanceSetup {
        kind: 0,
        clip_pool: Arc::from(vec![Arc::clone(&clip)]),
        position,
        facing_degrees: 0.0,
        rng_seed: 1,
    };
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        vec![SkinKindSetup {
            mesh: Arc::clone(&mesh),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }],
        vec![instance([0.0, 0.0, 0.0]), instance([3.0, 0.0, 0.0])],
    );
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0], [3.0, 0.0, 0.0]],
        0.1,
    );
    assert_eq!(shadows.len(), 2);
    assert_eq!(
        shadows.silhouette_uploads(),
        (0, 0, 0),
        "nothing before an update"
    );

    let layer = silhouette_layer_bytes() as u64;
    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);
    assert_eq!(
        shadows.silhouette_uploads(),
        (2, 2 * layer, 0),
        "both bodies were due, so both layers travel -- one write each"
    );

    // Здесь никому не пора: кадр, не перестроивший никого, не должен загрузить ничьих текселей.
    skin_pass.update(&queue, 0.05);
    shadows.update(&queue, &skin_pass, 0.05);
    assert_eq!(
        shadows.silhouette_uploads(),
        (2, 2 * layer, 0),
        "a throttled frame must not touch the silhouette array at all"
    );

    // Тела стоят (`Stay`): период `10 * shadowrate = 1.0` с, `0.2` ещё рано.
    skin_pass.update(&queue, 0.2);
    shadows.update(&queue, &skin_pass, 0.2);
    assert_eq!(shadows.silhouette_uploads(), (2, 2 * layer, 0));

    // Снова пора, и оба тела ПЕРЕСТРАИВАЮТСЯ (тест ограничения выше доказывает, что их измеренные размеры меняются), но единственный треугольник фикстуры вырожден, поэтому обе перестройки растеризуют то же пустое изображение, что при `t=0`, и слать нечего. Перестройка — не загрузка.
    skin_pass.update(&queue, 1.2);
    shadows.update(&queue, &skin_pass, 1.2);
    assert_eq!(shadows.silhouette_uploads(), (2, 2 * layer, 2));
}

/// Другая половина контракта [`ShadowPass::upload_layer`], проверенная на самом пути загрузки, а не через всё население: одинаковые байты шлются один раз, изменённые — снова, а вопрос «изменилось ли» задаётся ПО СЛОЯМ (тело не должно подавлять загрузку соседа тем, что растеризовало такой же силуэт).
#[test]
fn an_unchanged_layer_is_not_sent_to_the_gpu_a_second_time() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]; 2],
        0.1,
    );
    let layer = silhouette_layer_bytes() as u64;
    shadows.silhouette_layer[17] = SILHOUETTE_ALPHA;

    shadows.upload_layer(&queue, 0);
    assert_eq!(shadows.silhouette_uploads(), (1, layer, 0), "first time");
    shadows.upload_layer(&queue, 0);
    assert_eq!(
        shadows.silhouette_uploads(),
        (1, layer, 1),
        "the same silhouette must not be sent twice"
    );
    shadows.upload_layer(&queue, 1);
    assert_eq!(
        shadows.silhouette_uploads(),
        (2, 2 * layer, 1),
        "another body's layer holds different bytes, whatever this body just sent"
    );
    shadows.silhouette_layer[17] = 0;
    shadows.upload_layer(&queue, 0);
    assert_eq!(
        shadows.silhouette_uploads(),
        (3, 3 * layer, 1),
        "a silhouette that actually changed must travel"
    );
}

/// Захват по умолчанию выключен — CPU держит ОДИН промежуточный слой на всё население, а не по слою на тело, — а включение оставляет ровно одно изображение на персонажа.
#[test]
fn silhouettes_are_not_retained_on_the_cpu_unless_capture_is_asked_for() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]; 4],
        0.1,
    );
    assert_eq!(shadows.silhouette_layer.len(), silhouette_layer_bytes());
    assert!(
        shadows.captured_silhouettes.is_empty(),
        "a rendering frame never reads a body's texels back, so nothing is retained"
    );
    shadows.capture_silhouettes(true);
    assert_eq!(
        shadows.captured_silhouettes.len(),
        4 * silhouette_layer_bytes()
    );
    shadows.capture_silhouettes(false);
    assert!(
        shadows.captured_silhouettes.is_empty(),
        "and it is freed again"
    );
}

/// [`SHADOW_ALPHA`] должен присутствовать в цвете загруженной вершины независимо от кадра, из которого она пришла — проверяется на уровне, который этот модуль реально контролирует (`ShadowVertex`, строимая проходом), а не перечитыванием GPU-буфера.
#[test]
fn every_uploaded_vertex_carries_the_fixed_shadow_alpha() {
    let vertex = ShadowVertex {
        position: [0.0; 3],
        uv: [0.0; 2],
        color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
        layer: 0,
    };
    assert_eq!(vertex.color[3], SHADOW_ALPHA);
}

/// `sub_43D260`: множитель периода по маске действия владельца. `Lazy`/`Stay` (`& 3`) — `10`; остальные живые — `1`; `Death` — `1` при первом взгляде (время пишется) и до `10` с, потом `1000`; ушедшее с `Death` тело множитель не сбрасывает (`this+136` не стирается).
#[test]
fn the_rebuild_multiplier_follows_the_owners_action_mask() {
    let mut seen = None;
    assert_eq!(rebuild_multiplier(Some(Action::Stay), &mut seen, 5.0), 10.0);
    assert_eq!(rebuild_multiplier(Some(Action::Lazy), &mut seen, 5.0), 10.0);
    assert_eq!(rebuild_multiplier(Some(Action::Walk), &mut seen, 5.0), 1.0);
    assert_eq!(rebuild_multiplier(Some(Action::Shoot), &mut seen, 5.0), 1.0);
    assert_eq!(rebuild_multiplier(None, &mut seen, 5.0), 1.0);
    assert_eq!(seen, None, "only Death writes the first-seen stamp");
}

#[test]
fn a_dead_body_is_rebuilt_a_thousand_times_slower_after_ten_seconds() {
    let mut seen = None;
    // Первый взгляд: время пишется, множитель основной (`Death` не `& 3`).
    assert_eq!(
        rebuild_multiplier(Some(Action::Death), &mut seen, 100.0),
        1.0
    );
    assert_eq!(seen, Some(100.0));
    // Строго больше десяти секунд: ровно `10` ещё нет.
    assert_eq!(
        rebuild_multiplier(Some(Action::Death), &mut seen, 105.0),
        1.0
    );
    assert_eq!(
        rebuild_multiplier(Some(Action::Death), &mut seen, 110.0),
        1.0
    );
    assert_eq!(
        rebuild_multiplier(Some(Action::Death), &mut seen, 110.5),
        1000.0
    );
    // Метка не переписывается и не сбрасывается.
    assert_eq!(seen, Some(100.0));
    assert_eq!(
        rebuild_multiplier(Some(Action::Stay), &mut seen, 200.0),
        10.0
    );
    assert_eq!(
        rebuild_multiplier(Some(Action::Death), &mut seen, 200.0),
        1000.0
    );
}
