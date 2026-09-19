//! TD-H03 (KDR-147, волна 6): геометрия БЕЛОГО КОНТУРА зон видимости — перенос слота 22
//! сущности `sub_443FA0` (`0x443FA0`, 1271 байт) + клавишно-кнопочный гейт `sub_56A420`.
//!
//! # Что строит оригинал (разбор `sub_443FA0`, псевдокод корпуса
//! `~/.cache/kdr-recon/kdgame/code/00443FA0_sub_443FA0.c`)
//!
//! Гейты слота (на теле): нарисована (`+585`), в кадре (`+584`), не труп (строка матрицы
//! клипов `+344 != 128`, то есть не `Death`), оба радиуса не ноль, плюс глобальный
//! `byte_70BC94` («уровень рисуется»). Дальше — 36 вершин, stride 44 байта:
//!
//! | вершины | угол | радиус | что это |
//! |---|---|---|---|
//! | 0..16 (17 шт.) | `курс − fov/2 + fov·(i/16)` | байт +36 | дуга ЗРЕНИЯ через весь FOV |
//! | 17 | `курс + fov/2` | байт +32 | радиальный скачок к внутреннему радиусу |
//! | 18..34 (17 шт.) | `курс + fov/2 + (2π−fov)·(j/16)` | байт +32 | дуга сзади, замыкает контур |
//! | 35 | `курс − fov/2 + 2π` | байт +36 | совпадает с вершиной 0 — контур замкнут |
//!
//! (⚠️ заметка `recon-voice-on-weapon-and-highlight.md` §3.4 читает поля наоборот
//! («углы +32/+36, радиус +40») — псевдокод опровергает: `*(this+10)` умножается на 0.5
//! и ПРИБАВЛЯЕТСЯ к курсу, то есть это ПОЛНЫЙ FOV в радианах, а `*(this+8)`/`*(this+9)`
//! умножаются на векторы направления, то есть это радиусы.) Фигура — «замочная
//! скважина»: граница зоны предиката зрения `sub_5800B0` — дуга на радиусе данных через
//! конус + дуга `inner_radius` сзади, внутри которой конус не проверяется. Обе дистанции
//! в контуре ЕСТЬ; на глаз это «белые линии (конусы)» (`kdr95-grid-vs-visibility-zones.md`).
//!
//! Материал фигуры — строка `"purewhite"` (`shaders.sys/shaders.shader`: `map
//! textures.sys/white.tga`, без `blendfunc` — непрозрачный белый).
//!
//! # Куда встраивает
//!
//! Грубая геометрия (этот модуль) — чистая математика без GPU; заливка на GPU — тем же
//! тактическим слоем меток ([`super::grid_pass`], пятый слот `purewhite`): каждый отрезок
//! контура становится тонким квадом на [`super::grid_pass::ZLIFT`] над полом. Ширина
//! линии — ВЫБОР ПОРТА (`CONTOUR_WIDTH`): примитив отрисовки оригинала (`sub_496860`)
//! по корпусу не восстанавливается, у D3D-линий ширины в мировых единицах нет вовсе.

use crate::logic::facing;

/// Сколько шагов на каждую из двух дуг: `sub_443FA0` идёт с шагом `0.0625` (`1/16`),
/// то есть 17 вершин на дугу (`i = 0..17`). Полный контур — 17 + 1 + 17 + 1 = 36 вершин.
pub const ARC_STEPS: usize = 16;

/// Полная длина контура: две дуги по `ARC_STEPS + 1` вершин плюс два радиальных
/// перехода — байт-в-байт размер буфера `sub_414AE0(v40, 36)`.
pub const CONTOUR_POINTS: usize = 2 * (ARC_STEPS + 1) + 2;

/// Один контур зоны видимости: «замочная скважина» из [`CONTOUR_POINTS`] вершин вокруг
/// живой позиции тела. `body` — номер тела в сцене (адресат, для тестов и отладки).
#[derive(Clone, Debug, PartialEq)]
pub struct ConeContour {
    pub body: usize,
    /// Живая позиция тела (`sub_443FA0` берёт её слотом 3 сущности) в мировых координатах.
    pub origin: [f32; 3],
    /// Вершины контура, уже поднятые над полом на [`super::grid_pass::ZLIFT`].
    pub points: Vec<[f32; 3]>,
}

/// Строит контур слота 22 в порядке вершин оригинала (таблица в модуле).
///
/// * `facing_radians` — хранимый курс тела в конвенции [`crate::logic::facing`]
///   (`heading + π/2`); прямое направление даёт [`facing::forward`] — потребитель не
///   компенсирует конвенцию сам, это правило уже оплачено
///   `docs/bugs/2026-08-04-walking-sideways.md`;
/// * `sight_radius` — ДЕЙСТВУЮЩИЙ радиус зрения (`A[14] + A.float[26]`: столбец
///   `people.txt`/`tech.txt` плюс бонус канала Sight — имплант, писатель `sub_516CD0`);
/// * `inner_radius` — константа вида наблюдателя ([`crate::logic::vision::
///   PERSON_INNER_RADIUS`] = 3.0 человек / [`TECH_INNER_RADIUS`] = 1.5 техника);
/// * `fov_radians` — ПОЛНЫЙ угол конуса в радианах.
///
/// Как и у [`crate::logic::vision::Spectator::new`], радиус зрения стягивается вверх до
/// `inner_radius`, когда константа больше данных (`sub_5800B0`'s own caller) — иначе у
/// короткозоркого тела дуга зрения оказалась бы БЛИЖЕ замыкающей.
#[must_use]
pub fn cone_contour(
    body: usize,
    origin: [f32; 3],
    facing_radians: f32,
    sight_radius: f32,
    inner_radius: f32,
    fov_radians: f32,
) -> ConeContour {
    let radius = sight_radius.max(inner_radius);
    let half_fov = fov_radians * 0.5;
    let heading = facing::heading_of(facing_radians);
    // Угол вершины в мировом atan2-конвенции: прямой курс + свинг по дуге. Знак свинга
    // симметричен по FOV, так что сторона вращения на форму конуса не влияет.
    let angle_at = |t: f32| heading + t;
    let point_at = |angle: f32, r: f32| -> [f32; 3] {
        let (sin, cos) = angle.sin_cos();
        [
            origin[0] + r * cos,
            origin[1] + r * sin,
            origin[2] + super::grid_pass::ZLIFT,
        ]
    };

    let mut points = Vec::with_capacity(CONTOUR_POINTS);
    // 1. Дуга зрения (радиус данных) через весь FOV, 17 вершин.
    for step in 0..=ARC_STEPS {
        let angle = angle_at(-half_fov + fov_radians * (step as f32) / (ARC_STEPS as f32));
        points.push(point_at(angle, radius));
    }
    // 2. Радиальный переход к внутреннему радиусу на правой кромке конуса.
    points.push(point_at(angle_at(half_fov), inner_radius));
    // 3. Замыкающая дуга (внутренний радиус) вокруг спины, 17 вершин.
    for step in 0..=ARC_STEPS {
        let angle = angle_at(
            half_fov + (std::f32::consts::TAU - fov_radians) * (step as f32) / (ARC_STEPS as f32),
        );
        points.push(point_at(angle, inner_radius));
    }
    // 4. Радиальный возврат на радиус данных — совпадает с вершиной 0, контур замкнут.
    points.push(point_at(
        angle_at(half_fov + std::f32::consts::TAU - fov_radians),
        radius,
    ));

    debug_assert_eq!(points.len(), CONTOUR_POINTS);
    ConeContour {
        body,
        origin,
        points,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Форма контура: 36 вершин, замкнут, обе дистанции на местах, дуги на своих углах.
    #[test]
    fn the_loop_is_the_36_vertex_keyhole_of_443fa0() {
        let origin = [10.0, 20.0, 3.0];
        // Курс 0 (порт смотрит вдоль -Y по конвенции facing).
        let cone = cone_contour(7, origin, 0.0, 20.0, 3.0, 120f32.to_radians());

        assert_eq!(cone.points.len(), 36);
        let planar =
            |point: &[f32; 3]| -> (f32, f32) { (point[0] - origin[0], point[1] - origin[1]) };
        let distance = |point: &[f32; 3]| {
            let (dx, dy) = planar(point);
            (dx * dx + dy * dy).sqrt()
        };

        // Вершина 0 — левая кромка конуса на радиусе зрения; последняя — та же точка.
        assert!((distance(&cone.points[0]) - 20.0).abs() < 1e-4);
        assert!((distance(&cone.points[35]) - 20.0).abs() < 1e-4);
        // Замыкание: первая и последняя вершины совпадают в плане.
        let (first_x, first_y) = planar(&cone.points[0]);
        let (last_x, last_y) = planar(&cone.points[35]);
        assert!((first_x - last_x).abs() < 1e-4 && (first_y - last_y).abs() < 1e-4);

        // Вершина 17 — правая кромка, уже на внутреннем радиусе (радиальный переход).
        assert!((distance(&cone.points[16]) - 20.0).abs() < 1e-4);
        assert!((distance(&cone.points[17]) - 3.0).abs() < 1e-4);
        // Вся задняя дуга — на внутреннем радиусе.
        for point in &cone.points[17..35] {
            assert!((distance(point) - 3.0).abs() < 1e-4);
        }
        // Все вершины подняты над полом на ZLIFT.
        for point in &cone.points {
            assert!((point[2] - (origin[2] + super::super::grid_pass::ZLIFT)).abs() < 1e-6);
        }
    }

    /// FOV переносится ПОЛНЫМ углом: при 120° дальние вершины стоят на ±60° от курса.
    #[test]
    fn the_fov_is_the_full_angle() {
        let cone = cone_contour(0, [0.0, 0.0, 0.0], 0.0, 10.0, 3.0, 120f32.to_radians());
        // Курс 0 = направление -Y (heading -π/2). Вершина 0 при t=-60°: heading+(-60°).
        let heading = -std::f32::consts::FRAC_PI_2;
        let expected_angle = heading - 60f32.to_radians();
        let point = &cone.points[0];
        let measured = point[1].atan2(point[0]);
        // sin/cos периодичны — сравниваем через разность углов на единичной окружности.
        let delta = (measured - expected_angle + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        assert!(delta.abs() < 1e-4, "вершина 0 на кромке -60° от курса");
    }

    /// Короткозоркое тело: радиус стягивается вверх до внутреннего (правило
    /// `Spectator::new`), контур вырождается в окружность, но не выворачивается.
    #[test]
    fn a_radius_below_the_inner_constant_is_pulled_up() {
        let cone = cone_contour(0, [0.0, 0.0, 0.0], 0.0, 1.0, 3.0, 120f32.to_radians());
        for point in &cone.points {
            let distance = (point[0] * point[0] + point[1] * point[1]).sqrt();
            assert!((distance - 3.0).abs() < 1e-4);
        }
    }
}
