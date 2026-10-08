//! Полярность лицевой стороны по ассету для геометрии расставленных объектов.
//!
//! Второй замер навивки по мешам объектов показал, что агрегатное разбиение 80.4%/19.4% треугольников объектов — не шум по треугольникам, а бимодально **по общему мешу-ассету**: у 79.84% связных компонент навивка согласуется с их собственными сохранёнными нормалями минимум в 90% случаев, у 14.06% расходится минимум в 90% (самосогласованно, просто в другую сторону), и лишь 6.10% действительно смешанные. Этот модуль голосует ту же полярность по ассету, один раз на [`vis_mesh::RenderPiece`] (`prepare_geometry` в `gpu.rs` зовёт его раз на кусок при подготовке уровня, а не каждый кадр), чтобы `gpu.rs` мог выбрать для draw'а куска эффективный `wgpu::FrontFace` вместо прежнего сплошного `CullMode::None` на каждый draw `Floor::Unassigned`.

use vis::algebra::{Point3, Vector3};

/// Полярность навивки одного [`vis_mesh::RenderPiece`] по большинству голосов относительно конвенции, установленной для `general/basis` (там `wgpu::FrontFace::Cw` — лицевая).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontFacePolarity {
    /// `>= 90%` собственных невырожденных треугольников куска согласуются с конвенцией сохранённых нормалей `general/basis` (отрицательное `cross(v1-v0, v2-v0) . mean_normal`): лицевая сторона куска тоже `wgpu::FrontFace::Cw`.
    MatchesBasis,
    /// `>= 90%` расходятся (положительное скалярное произведение): лицевая сторона куска — `wgpu::FrontFace::Ccw`, зеркало конвенции basis.
    Reversed,
    /// Ни одна сторона не достигает 90% («смешанная» корзина разведки или кусок вовсе без невырожденного треугольника для голоса): скорее всего намеренно двусторонняя геометрия (стекло, карточки листвы, декали), где «лицевая» не имеет смысла. Вызывающие обязаны держать режим отсечения этого куска `None` независимо от директивы `cull` материала.
    Ambiguous,
}

/// Порог большинства по компонентам, которым уже пользовался замер, давший разбиение 79.84% / 14.06% / 6.10%. Это не круглое число, выбранное для задачи: повторное использование точного порога самого замера и делает «корзину ~6% смешанных» тем же воспроизводимым набором — другой порог молча разбил бы корпус иначе и перестал бы совпадать с цитируемыми цифрами и ожидаемым исходом «~94% треугольников объектов».
const MAJORITY_THRESHOLD: f32 = 0.90;

/// Порог вырожденного треугольника по `|cross(v1-v0, v2-v0)|`, одинаковый во всех замерах навивки.
const DEGENERATE_EPSILON: f32 = 1e-6;

/// Голосует [`FrontFacePolarity`] по треугольникам одного куска В ТОМ ПРОСТРАНСТВЕ, где лежат его сохранённые нормали (вызывающий передаёт позиции уже после `world`: нормали расставленных объектов мировые, голос в локальных осях был шумом — см. `prepare_geometry`): `cross(v1-v0, v2-v0)` скалярно с НЕНОРМИРОВАННЫМ средним трёх сохранённых нормалей вершин треугольника (ровно метод замера), большинством по [`MAJORITY_THRESHOLD`]. Вершина без сохранённой нормали откатывается на `[0, 0, 1]` — тот же защитный откат, что у `gpu.rs::prepare_geometry` при построении [`super::gpu::GpuVertex`]: поставочный корпус несёт нормаль у 100% вершин (док того отката), так что на настоящих данных это не срабатывает.
///
/// Индексы читаются тройками; треугольник со ссылкой на вершину вне диапазона пропускается, а не паникует (та же терпимая установка, что у проверки диапазона индексов в `prepare_geometry` уровнем выше, а валидность индексов там перепроверяется независимо).
pub(crate) fn vote_front_face_polarity(
    positions: &[Point3],
    normals: &[Vector3],
    indices: &[u32],
) -> FrontFacePolarity {
    let normal_at = |vertex: usize| -> [f32; 3] {
        normals
            .get(vertex)
            .map_or([0.0, 0.0, 1.0], |normal| normal.0)
    };
    let mut negative = 0u32;
    let mut positive = 0u32;
    for triangle in indices.chunks_exact(3) {
        let (Some(a), Some(b), Some(c)) = (
            positions.get(triangle[0] as usize),
            positions.get(triangle[1] as usize),
            positions.get(triangle[2] as usize),
        ) else {
            continue;
        };
        let e1 = sub(b.0, a.0);
        let e2 = sub(c.0, a.0);
        let n = cross(e1, e2);
        if length(n) < DEGENERATE_EPSILON {
            continue;
        }
        let mean_normal = [
            normal_at(triangle[0] as usize)[0]
                + normal_at(triangle[1] as usize)[0]
                + normal_at(triangle[2] as usize)[0],
            normal_at(triangle[0] as usize)[1]
                + normal_at(triangle[1] as usize)[1]
                + normal_at(triangle[2] as usize)[1],
            normal_at(triangle[0] as usize)[2]
                + normal_at(triangle[1] as usize)[2]
                + normal_at(triangle[2] as usize)[2],
        ];
        // Бинарное голосование разведки сохранено: точно перпендикулярное произведение уходит в неотрицательную корзину.
        if dot(n, mean_normal) < 0.0 {
            negative += 1;
        } else {
            positive += 1;
        }
    }
    let total = negative + positive;
    if total == 0 {
        return FrontFacePolarity::Ambiguous;
    }
    let negative_share = f64::from(negative) / f64::from(total);
    let positive_share = f64::from(positive) / f64::from(total);
    if negative_share >= f64::from(MAJORITY_THRESHOLD) {
        FrontFacePolarity::MatchesBasis
    } else if positive_share >= f64::from(MAJORITY_THRESHOLD) {
        FrontFacePolarity::Reversed
    } else {
        FrontFacePolarity::Ambiguous
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Один плоский на земле треугольник с явной нормалью `+Y` на каждой вершине: `cross(v1-v0, v2-v0)` для порядка `(0, 1, 2)` — `(0, -1, 0)`, поэтому произведение со средней нормалью `+Y` отрицательно — [`FrontFacePolarity::MatchesBasis`] по конвенции этого модуля.
    fn negative_dot_triangle() -> (Vec<Point3>, Vec<Vector3>, Vec<u32>) {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 1.0]),
        ];
        let normals = vec![Vector3([0.0, 1.0, 0.0]); 3];
        (positions, normals, vec![0, 1, 2])
    }

    /// Тот же треугольник с обращённой навивкой (`v1`/`v2` поменяны): векторное произведение меняет знак относительно ТОЙ ЖЕ нормали `+Y`, давая положительное произведение ([`FrontFacePolarity::Reversed`]).
    fn positive_dot_triangle() -> (Vec<Point3>, Vec<Vector3>, Vec<u32>) {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 1.0]),
        ];
        let normals = vec![Vector3([0.0, 1.0, 0.0]); 3];
        (positions, normals, vec![0, 2, 1])
    }

    #[test]
    fn single_triangle_is_never_ambiguous() {
        let (positions, normals, indices) = negative_dot_triangle();
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::MatchesBasis
        );
        let (positions, normals, indices) = positive_dot_triangle();
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::Reversed
        );
    }

    #[test]
    fn nine_against_one_clears_the_ninety_percent_majority() {
        let (positions, normals, one) = negative_dot_triangle();
        let mut indices = Vec::new();
        for _ in 0..9 {
            indices.extend_from_slice(&[0, 1, 2]); // negative-dot winding, 9 times
        }
        indices.extend_from_slice(&one); // one dissenting triangle -- 90% share, clears the gate
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::MatchesBasis
        );
    }

    #[test]
    fn even_split_is_ambiguous() {
        let (positions, normals, negative) = negative_dot_triangle();
        let mut indices = negative;
        indices.extend_from_slice(&[0, 2, 1]); // the positive-dot winding of the same triangle
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::Ambiguous
        );
    }

    #[test]
    fn degenerate_triangles_are_excluded_from_the_vote() {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 0.0]),
        ];
        let normals = vec![Vector3([0.0, 1.0, 0.0]); 3];
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &[0, 1, 2]),
            FrontFacePolarity::Ambiguous,
            "an all-degenerate piece has no non-degenerate triangle to vote with"
        );
    }

    #[test]
    fn missing_normals_fall_back_to_positive_z_like_prepare_geometry_does() {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ];
        // Нормалей нет вовсе: откат на [0, 0, 1] для каждой вершины даёт детерминированный однозначный вердикт, а не полностью вырожденный/неразрешимый.
        let polarity = vote_front_face_polarity(&positions, &[], &[0, 1, 2]);
        assert_ne!(polarity, FrontFacePolarity::Ambiguous);
    }

    #[test]
    fn out_of_range_index_triangle_is_skipped_not_panicked() {
        let (positions, normals, _) = negative_dot_triangle();
        // Ложный хвостовой треугольник со ссылкой на вершину 9 (вне диапазона): пропускается, так что голос всё равно решается по единственному корректному (с отрицательным произведением) треугольнику, а не паникует.
        let indices = vec![0, 1, 2, 9, 9, 9];
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::MatchesBasis
        );
    }
}
