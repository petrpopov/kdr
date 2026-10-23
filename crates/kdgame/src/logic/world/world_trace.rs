//! Читаемый (без записи) BVH по треугольникам: «во что попадает прямая через твёрдую геометрию
//! уровня» — ОДИН примитив для трёх несвязанных вызывающих, потому что ОРИГИНАЛ отвечает на все три
//! ОДНОЙ трассой: `ShotTracer` в `kdgame.exe` (`sub_4993C0`/`sub_521180`/`sub_5208F0`) трассирует
//! треугольники `general/basis` с маской битов, выбирающей, на каких категориях геометрии
//! останавливается луч. Биты маски не восстановлены (баг прицела, CLAUDE.md), но три места вызова
//! известны:
//! - выцветание гало по перекрытию камера→гало (`level::halo_pass`, маска `23`,
//!   `recon/HALO-EFFECTS.md`);
//! - выбор курсором точки мира (`logic::pick::pick_ray_world`, `sub_570DA0`, маска `103 = 0x67`);
//! - проверка линии видимости (`logic::vision::body_visible`, `sub_581D80`/`sub_581CA0`). **Живёт в
//!   `logic`, а не в `level`** (где его впервые построил проход гало): примитив нужен из слоя
//!   ЛОГИКИ, а `logic` не должен зависеть от `level` (`level::scene` импортирует
//!   `logic::pick`/`logic::vision`); `level::gpu`/`level::halo_pass` импортируют его ОТСЮДА. Два
//!   РАЗНЫХ набора треугольников боевых вызывающих строятся из одного типа в
//!   `level::gpu::gameplay_trace_geometry` и `level::gpu::occlusion_geometry` (общий экземпляр не
//!   нужен: исключение этажа проходом гало не должно утечь в геймплейную трассу). Минимален: любое
//!   попадание ([`WorldTrace::occluded`]) для вопроса да/нет, ближайшее ([`WorldTrace::cast`]) для
//!   точки поверхности; данных поверхности/материала нет.

/// Размер листа: деление ниже него стоит дороже обхода, чем экономит пересечений.
const MAX_LEAF_TRIANGLES: usize = 8;
/// Защита от патологического разбиения, которое ничего не разделяет.
const MAX_DEPTH: usize = 32;

#[derive(Clone, Copy, Debug)]
struct Aabb {
    min: [f32; 3],
    max: [f32; 3],
}

impl Aabb {
    const EMPTY: Self = Self {
        min: [f32::INFINITY; 3],
        max: [f32::NEG_INFINITY; 3],
    };

    fn add_point(&mut self, point: [f32; 3]) {
        for ((min, max), component) in self.min.iter_mut().zip(&mut self.max).zip(point) {
            *min = min.min(component);
            *max = max.max(component);
        }
    }

    fn longest_axis(&self) -> usize {
        let extents = [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ];
        if extents[0] >= extents[1] && extents[0] >= extents[2] {
            0
        } else if extents[1] >= extents[2] {
            1
        } else {
            2
        }
    }

    /// Slab-тест против отрезка `origin + t * direction`, `t` в `0..=1`. **Защищает реальный
    /// вырожденный случай, найденный тестами крейта**: набор треугольников ПЛОСКИЙ по оси
    /// (стена/пол двумерны, AABB нулевой ширины по оси) с лучом, чей `direction` строго нулевой по
    /// ТОЙ ЖЕ оси (вертикальный пик или горизонтальная линия видимости — обычные входы
    /// [`crate::logic::pick::pick_ray_world`]/ [`crate::logic::vision::body_visible`]), даёт
    /// бесконечный `inverse`. Если `origin` лежит ровно на `min` этой оси (основание стены на той
    /// же Z, откуда идёт луч у пола), наивное `(min - start) * inverse` считает `0.0 *
    /// f32::INFINITY` = `NaN`, все сравнения с `NaN` `false`, и пересечение молча отбрасывается
    /// (`tests::a_flat_aabb_touched_by_an_axis_aligned_ray_at_its_own_origin_is_not_missed`).
    /// Бесконечный `inverse` — «ось вырождена»: если `origin` в `[min, max]`, ось ничего не
    /// ограничивает; если вне — луч слоя по этой оси не достигнет.
    fn intersects_segment(&self, origin: [f32; 3], inv_direction: [f32; 3]) -> bool {
        let mut enter = 0.0f32;
        let mut exit = 1.0f32;
        for (((min, max), start), inverse) in self
            .min
            .iter()
            .zip(&self.max)
            .zip(origin)
            .zip(inv_direction)
        {
            if !inverse.is_finite() {
                if start < *min || start > *max {
                    return false;
                }
                continue;
            }
            let near = (min - start) * inverse;
            let far = (max - start) * inverse;
            let (near, far) = if near <= far {
                (near, far)
            } else {
                (far, near)
            };
            enter = enter.max(near);
            exit = exit.min(far);
            if enter > exit {
                return false;
            }
        }
        true
    }
}

/// Стек обхода дерева без выделения на луч: первые 64 записи лежат в массиве (глубина дерева — десятки), остальное уходит в `Vec` и снимается первым, порядок LIFO сохранён.
struct NodeStack {
    inline: [usize; 64],
    len: usize,
    spill: Vec<usize>,
}

impl NodeStack {
    /// Стек с одним корнем `0`.
    fn with_root() -> Self {
        Self {
            inline: [0; 64],
            len: 1,
            spill: Vec::new(),
        }
    }

    fn push(&mut self, node: usize) {
        if self.len < self.inline.len() {
            self.inline[self.len] = node;
            self.len += 1;
        } else {
            self.spill.push(node);
        }
    }

    fn pop(&mut self) -> Option<usize> {
        if let Some(node) = self.spill.pop() {
            return Some(node);
        }
        self.len = self.len.checked_sub(1)?;
        Some(self.inline[self.len])
    }
}

#[derive(Clone, Copy, Debug)]
enum Node {
    Leaf {
        bounds: Aabb,
        start: usize,
        len: usize,
    },
    Split {
        bounds: Aabb,
        right: usize,
    },
}

/// Один результат [`WorldTrace::cast`]: ближайшая поверхность, до которой дошёл луч.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Параметр луча в единицах `direction` ВЫЗЫВАЮЩЕГО (как у
    /// `logic::pick::ray_vs_vertical_cylinder`): `direction` не обязан быть нормирован, `origin +
    /// direction * distance == point`.
    pub distance: f32,
    /// Точка мира, до которой дошёл луч.
    pub point: [f32; 3],
    /// Единичная нормаль треугольника попадания (`cross(e1, e2)` нормализованный, двусторонний —
    /// как сама трасса).
    /// Нужна отскоку параболы гранаты (`sub_40DA40` читает нормаль попадания из шаг-рейкаста
    /// `sub_40DF10`); остальные потребители [`WorldTrace::cast`] поле не читают.
    pub normal: [f32; 3],
}

/// Всё, что умеет отвечать на запрос «до чего дошёл луч»: статичная [`WorldTrace`] или составная трасса сцены (статика плюс живые створки дверей — линия огня {ДИЗ sub_521180}). Нужен выстрелам, чтобы открытая дверь не была стеной.
pub trait RayCast {
    /// `true`, когда геометрии нет вовсе ([`WorldTrace::is_empty`]) — вызывающий считает трассу отсутствующей.
    fn has_no_geometry(&self) -> bool;
    /// Как [`WorldTrace::cast`].
    fn cast_ray(&self, origin: [f32; 3], direction: [f32; 3], max_distance: f32) -> Option<Hit>;
}

impl RayCast for WorldTrace {
    fn has_no_geometry(&self) -> bool {
        self.is_empty()
    }
    fn cast_ray(&self, origin: [f32; 3], direction: [f32; 3], max_distance: f32) -> Option<Hit> {
        self.cast(origin, direction, max_distance)
    }
}

/// Треугольники одного уровня в иерархии ограничивающих объёмов.
#[derive(Debug, Default)]
pub struct WorldTrace {
    triangles: Vec<[[f32; 3]; 3]>,
    nodes: Vec<Node>,
}

impl WorldTrace {
    /// Строит иерархию. Треугольники с нечисловой вершиной отбрасываются, чтобы не отравлять каждый
    /// ящик, в который попадут.
    #[must_use]
    pub fn build(triangles: Vec<[[f32; 3]; 3]>) -> Self {
        let mut triangles: Vec<[[f32; 3]; 3]> = triangles
            .into_iter()
            .filter(|triangle| {
                triangle
                    .iter()
                    .flatten()
                    .all(|component| component.is_finite())
            })
            .collect();
        if triangles.is_empty() {
            return Self::default();
        }
        let mut nodes = Vec::new();
        let count = triangles.len();
        build_node(&mut triangles, &mut nodes, 0, count, 0);
        Self { triangles, nodes }
    }

    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// `true`, когда у трассы нет треугольников — сигнал «геометрия недоступна», который каждый
    /// вызывающий ([`crate::logic::pick::pick_ray_world`], [`crate::logic::vision::body_visible`])
    /// проверяет, прежде чем доверять трассе вместо грубого запасного пути (марш по карте высот /
    /// обход рёбер гексов): уровень с пустым `general/basis` не должен молча отвечать «ничто не
    /// перекрыто».
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Стоит ли какой-нибудь треугольник СТРОГО между `from` и `to`.
    /// Концы исключены относительным эпсилоном, чтобы гало, лежащее на поверхности (так их ставят
    /// авторы), эта поверхность не перекрывала. То же исключение делает безопасным [`crate::logic::vision::body_visible`]: наблюдатель или цель, стоящие ногами почти НА полу,
    /// никогда не получают этот пол как «между».
    #[must_use]
    pub fn occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let direction = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let length_squared =
            direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
        if !length_squared.is_finite() || length_squared <= f32::EPSILON {
            return false;
        }
        // Нулевая компонента даёт бесконечный обратный, который slab-тест обрабатывает: сравнения
        // остаются определёнными для луча, параллельного слою.
        let inv_direction = [1.0 / direction[0], 1.0 / direction[1], 1.0 / direction[2]];
        // Исключает оба конца. 1e-3 отрезка — меньше миллиметра на важных метровых дистанциях и всё
        // же освобождает поверхность, на которой стоит гало.
        let epsilon = 1e-3;
        let mut stack = NodeStack::with_root();
        while let Some(index) = stack.pop() {
            match self.nodes[index] {
                Node::Leaf { bounds, start, len } => {
                    if !bounds.intersects_segment(from, inv_direction) {
                        continue;
                    }
                    for triangle in &self.triangles[start..start + len] {
                        if let Some(t) = intersect(from, direction, triangle) {
                            if t > epsilon && t < 1.0 - epsilon {
                                return true;
                            }
                        }
                    }
                }
                Node::Split { bounds, right } => {
                    if bounds.intersects_segment(from, inv_direction) {
                        stack.push(index + 1);
                        stack.push(right);
                    }
                }
            }
        }
        false
    }

    /// Все треугольники, чей габарит пересекает осевой ящик `[min, max]` (в порядке обхода дерева). Выборка геометрии для проекции декалей ({ДИЗ sub_424360}: обход октодерева уровня `sub_4231D0`/`sub_4258E0` отбирает куски, пересекающие область декали): точный отбор по ящику делает сама проекция (отсечение многоугольника шестью плоскостями).
    pub fn triangles_in_box(&self, min: [f32; 3], max: [f32; 3], out: &mut Vec<[[f32; 3]; 3]>) {
        if self.nodes.is_empty() {
            return;
        }
        let overlaps = |bounds: &Aabb| {
            (0..3).all(|axis| bounds.min[axis] <= max[axis] && bounds.max[axis] >= min[axis])
        };
        let mut stack = NodeStack::with_root();
        while let Some(index) = stack.pop() {
            match self.nodes[index] {
                Node::Leaf { bounds, start, len } => {
                    if !overlaps(&bounds) {
                        continue;
                    }
                    for triangle in &self.triangles[start..start + len] {
                        let triangle_overlaps = (0..3).all(|axis| {
                            let low = triangle[0][axis]
                                .min(triangle[1][axis])
                                .min(triangle[2][axis]);
                            let high = triangle[0][axis]
                                .max(triangle[1][axis])
                                .max(triangle[2][axis]);
                            low <= max[axis] && high >= min[axis]
                        });
                        if triangle_overlaps {
                            out.push(*triangle);
                        }
                    }
                }
                Node::Split { bounds, right } => {
                    if overlaps(&bounds) {
                        stack.push(index + 1);
                        stack.push(right);
                    }
                }
            }
        }
    }

    /// БЛИЖАЙШИЙ треугольник, до которого доходит `origin + direction * t` (`t` в `(0,
    /// max_distance]`), или `None`. В отличие от [`Self::occluded`] (стоп на ПЕРВОМ найденном),
    /// «какая поверхность под курсором» ([`crate::logic::pick::pick_ray_world`]) требует БЛИЖАЙШУЮ:
    /// обход BVH — пространственное разбиение, не порядок по расстоянию. `direction` не обязан быть
    /// нормирован; `distance` — в его единицах ([`crate::logic::pick::ray_vs_vertical_cylinder`]).
    /// Малое АБСОЛЮТНОЕ эпсилон (не доля `max_distance`, как у [`Self::occluded`]) не даёт лучу,
    /// чьё начало лежит на поверхности, тут же снова попасть в неё при `t ~= 0`; дальнего
    /// исключения нет: гало намеренно врезано в свою поверхность, а курсору нужна истинно ближайшая
    /// до `max_distance`.
    #[must_use]
    pub fn cast(&self, origin: [f32; 3], direction: [f32; 3], max_distance: f32) -> Option<Hit> {
        if self.nodes.is_empty() || !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        let scaled = [
            direction[0] * max_distance,
            direction[1] * max_distance,
            direction[2] * max_distance,
        ];
        let length_squared = scaled[0] * scaled[0] + scaled[1] * scaled[1] + scaled[2] * scaled[2];
        if !length_squared.is_finite() || length_squared <= f32::EPSILON {
            return None;
        }
        let inv_direction = [1.0 / scaled[0], 1.0 / scaled[1], 1.0 / scaled[2]];
        // Абсолютное, а не доля длины отрезка, как у `occluded`: здесь `max_distance` — ПРЕДЕЛ
        // ПОИСКА (часто вся дальняя плоскость уровня), а не длина специально построенного отрезка,
        // и доля дала бы огромную мёртвую зону у начала.
        const NEAR_EPSILON: f32 = 1e-5;
        // `best` несёт треугольник с собой, чтобы попадание вернулось с нормалью.
        let mut best: Option<(f32, [[f32; 3]; 3])> = None;
        let mut stack = NodeStack::with_root();
        while let Some(index) = stack.pop() {
            match self.nodes[index] {
                Node::Leaf { bounds, start, len } => {
                    if !bounds.intersects_segment(origin, inv_direction) {
                        continue;
                    }
                    for triangle in &self.triangles[start..start + len] {
                        if let Some(t) = intersect(origin, scaled, triangle) {
                            if t > NEAR_EPSILON
                                && t <= 1.0
                                && best.as_ref().is_none_or(|(closest, _)| t < *closest)
                            {
                                best = Some((t, *triangle));
                            }
                        }
                    }
                }
                Node::Split { bounds, right } => {
                    if bounds.intersects_segment(origin, inv_direction) {
                        stack.push(index + 1);
                        stack.push(right);
                    }
                }
            }
        }
        best.map(|(t, triangle)| {
            let edge1 = sub(triangle[1], triangle[0]);
            let edge2 = sub(triangle[2], triangle[0]);
            let normal = normalized(cross(edge1, edge2));
            Hit {
                distance: t * max_distance,
                point: [
                    origin[0] + scaled[0] * t,
                    origin[1] + scaled[1] * t,
                    origin[2] + scaled[2] * t,
                ],
                normal,
            }
        })
    }
}

/// `sub(a, b)` — общий с [`intersect`] и вычислением [`Hit::normal`].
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

/// Единичная копия `v`; нулевой вектор остаётся нулевым, а не превращается в нечисловое значение,
/// которое вызывающему пришлось бы перепроверять.
fn normalized(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > f32::EPSILON {
        [v[0] / length, v[1] / length, v[2] / length]
    } else {
        v
    }
}

fn build_node(
    triangles: &mut [[[f32; 3]; 3]],
    nodes: &mut Vec<Node>,
    start: usize,
    len: usize,
    depth: usize,
) -> usize {
    let mut bounds = Aabb::EMPTY;
    for triangle in &triangles[start..start + len] {
        for vertex in triangle {
            bounds.add_point(*vertex);
        }
    }
    let index = nodes.len();
    if len <= MAX_LEAF_TRIANGLES || depth >= MAX_DEPTH {
        nodes.push(Node::Leaf { bounds, start, len });
        return index;
    }
    let axis = bounds.longest_axis();
    let slice = &mut triangles[start..start + len];
    slice.sort_by(|a, b| {
        let centroid = |triangle: &[[f32; 3]; 3]| {
            (triangle[0][axis] + triangle[1][axis] + triangle[2][axis]) / 3.0
        };
        centroid(a)
            .partial_cmp(&centroid(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let half = len / 2;
    // Слот узла резервируется до рекурсии, чтобы левый потомок всегда лежал в `index + 1`.
    nodes.push(Node::Split { bounds, right: 0 });
    build_node(triangles, nodes, start, half, depth + 1);
    let right = build_node(triangles, nodes, start + half, len - half, depth + 1);
    nodes[index] = Node::Split { bounds, right };
    index
}

/// Möller–Trumbore: параметрическое расстояние вдоль `direction` (`t` в `0..=1` для попадания
/// внутри отрезка).
/// Двусторонний: стена перекрывает с любой грани.
fn intersect(origin: [f32; 3], direction: [f32; 3], triangle: &[[f32; 3]; 3]) -> Option<f32> {
    let edge1 = sub(triangle[1], triangle[0]);
    let edge2 = sub(triangle[2], triangle[0]);
    let pvec = cross(direction, edge2);
    let determinant = dot(edge1, pvec);
    if determinant.abs() < 1e-12 {
        return None;
    }
    let inv_determinant = 1.0 / determinant;
    let tvec = sub(origin, triangle[0]);
    let u = dot(tvec, pvec) * inv_determinant;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = cross(tvec, edge1);
    let v = dot(direction, qvec) * inv_determinant;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(dot(edge2, qvec) * inv_determinant)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Единичный квадрат в плоскости z = 0, x,y в 0..1.
    fn wall() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
            [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        ]
    }

    #[test]
    fn a_box_query_returns_only_the_triangles_it_overlaps() {
        let mut triangles = wall();
        triangles.push([[50.0, 50.0, 0.0], [51.0, 50.0, 0.0], [51.0, 51.0, 0.0]]);
        let geometry = WorldTrace::build(triangles);
        let mut found = Vec::new();
        geometry.triangles_in_box([0.2, 0.2, -0.1], [0.4, 0.4, 0.1], &mut found);
        assert_eq!(found.len(), 2, "оба треугольника стены, дальний нет");
        found.clear();
        geometry.triangles_in_box([49.0, 49.0, -1.0], [52.0, 52.0, 1.0], &mut found);
        assert_eq!(found.len(), 1);
        found.clear();
        geometry.triangles_in_box([5.0, 5.0, 5.0], [6.0, 6.0, 6.0], &mut found);
        assert!(found.is_empty());
    }

    #[test]
    fn a_segment_crossing_a_wall_is_occluded() {
        let geometry = WorldTrace::build(wall());
        assert!(geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 1.0]));
    }

    #[test]
    fn a_segment_that_stops_short_of_the_wall_is_not_occluded() {
        let geometry = WorldTrace::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, -0.1]));
    }

    #[test]
    fn a_segment_beside_the_wall_is_not_occluded() {
        let geometry = WorldTrace::build(wall());
        assert!(!geometry.occluded([5.0, 5.0, -1.0], [5.0, 5.0, 1.0]));
    }

    #[test]
    fn a_wall_occludes_from_either_side() {
        let geometry = WorldTrace::build(wall());
        assert!(geometry.occluded([0.5, 0.5, 1.0], [0.5, 0.5, -1.0]));
    }

    #[test]
    fn an_endpoint_lying_on_the_surface_is_not_occluded_by_it() {
        // Где авторы реально ставят гало: вплотную к лампе, которой они принадлежат.
        let geometry = WorldTrace::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 0.0]));
        assert!(!geometry.occluded([0.5, 0.5, 0.0], [0.5, 0.5, -1.0]));
    }

    #[test]
    fn empty_geometry_occludes_nothing() {
        let geometry = WorldTrace::build(Vec::new());
        assert!(geometry.is_empty());
        assert!(!geometry.occluded([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
    }

    #[test]
    fn a_degenerate_segment_is_not_occluded() {
        let geometry = WorldTrace::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, 0.5], [0.5, 0.5, 0.5]));
    }

    #[test]
    fn non_finite_triangles_are_dropped_rather_than_poisoning_the_hierarchy() {
        let mut triangles = wall();
        triangles.push([
            [f32::NAN, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [f32::INFINITY, 1.0, 0.0],
        ]);
        let geometry = WorldTrace::build(triangles);
        assert_eq!(geometry.triangle_count(), 2);
        // Уцелевшая стена по-прежнему работает — чего не было бы, расширь `NaN` ограничивающий ящик.
        assert!(geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 1.0]));
    }

    #[test]
    fn many_triangles_still_resolve_correctly_through_the_hierarchy() {
        // Достаточно для нескольких уровней разбиения, расположено так, что отрезок перекрывает ровно один.
        let mut triangles = Vec::new();
        for index in 0..200 {
            let x = index as f32 * 2.0;
            triangles.push([[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x + 1.0, 1.0, 0.0]]);
        }
        let geometry = WorldTrace::build(triangles);
        assert_eq!(geometry.triangle_count(), 200);
        // Через грань треугольника 100.
        assert!(geometry.occluded([200.7, 0.2, -1.0], [200.7, 0.2, 1.0]));
        // Через щель между двумя треугольниками.
        assert!(!geometry.occluded([201.5, 0.2, -1.0], [201.5, 0.2, 1.0]));
    }

    // cast — запрос ближайшего попадания, для настоящей трассы луча

    #[test]
    fn cast_reports_the_nearest_of_two_triangles_along_the_ray() {
        let mut triangles = wall(); // z = 0
                                    // Вторая стена дальше по +Z: луч обязан сообщить БЛИЖНЮЮ (z = 0), не эту.
        triangles.push([[0.0, 0.0, 5.0], [1.0, 0.0, 5.0], [1.0, 1.0, 5.0]]);
        triangles.push([[0.0, 0.0, 5.0], [1.0, 1.0, 5.0], [0.0, 1.0, 5.0]]);
        let geometry = WorldTrace::build(triangles);
        let hit = geometry
            .cast([0.5, 0.5, -10.0], [0.0, 0.0, 1.0], 100.0)
            .expect("must hit the nearer wall");
        assert!((hit.distance - 10.0).abs() < 1e-3, "{hit:?}");
        assert!((hit.point[2] - 0.0).abs() < 1e-3, "{hit:?}");
    }

    #[test]
    fn cast_beyond_max_distance_misses() {
        let geometry = WorldTrace::build(wall());
        assert_eq!(geometry.cast([0.5, 0.5, -10.0], [0.0, 0.0, 1.0], 5.0), None);
    }

    #[test]
    fn cast_beside_the_wall_misses() {
        let geometry = WorldTrace::build(wall());
        assert_eq!(
            geometry.cast([5.0, 5.0, -10.0], [0.0, 0.0, 1.0], 100.0),
            None
        );
    }

    #[test]
    fn cast_against_empty_geometry_is_none() {
        let geometry = WorldTrace::build(Vec::new());
        assert_eq!(geometry.cast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0), None);
    }

    #[test]
    fn cast_rejects_non_finite_or_non_positive_max_distance() {
        let geometry = WorldTrace::build(wall());
        for max_distance in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
            assert_eq!(
                geometry.cast([0.5, 0.5, -1.0], [0.0, 0.0, 1.0], max_distance),
                None,
                "max_distance={max_distance}"
            );
        }
    }

    /// Луч, начинающийся практически НА поверхности стены, не обязан тут же снова попасть в неё при
    /// `t ~= 0` — близкое эпсилон из дока [`WorldTrace::cast`].
    #[test]
    fn cast_from_a_point_on_the_surface_does_not_self_hit() {
        let geometry = WorldTrace::build(wall());
        assert_eq!(
            geometry.cast([0.5, 0.5, 0.0], [0.0, 0.0, 1.0], 10.0),
            None,
            "a ray starting exactly on the wall must not report that same surface at t~=0"
        );
    }

    // intersects_segment — вырожденный случай `0 * inf == NaN`, найденный реальным тестом зрения (док метода)

    /// Вертикальная стена на `x = 2`, `y` в `-1..=1`, `z` в `0..=5`: её AABB нулевой ширины по `x`
    /// (у всех вершин `x == 2`), как у любого набора стен/полов крейта (плоская поверхность).
    fn flat_wall_at_x_2() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[2.0, -1.0, 0.0], [2.0, 1.0, 0.0], [2.0, 1.0, 5.0]],
            [[2.0, -1.0, 0.0], [2.0, 1.0, 5.0], [2.0, -1.0, 5.0]],
        ]
    }

    /// Ровно вырожденный случай из дока [`Aabb::intersects_segment`]: горизонтальный луч
    /// (`direction.z == 0.0`, обычная линия видимости между телами на одной высоте) с `origin.z`
    /// ровно на основании стены (`z == 0.0`, `min.z` её AABB). Наивная формула считает `(0.0 - 0.0) * f32::INFINITY == f32::NAN` и молча пропустила бы настоящее попадание в центр;
    /// Möller–Trumbore по сырому треугольнику (в обход AABB) подтверждает, что луч пересекает стену
    /// при `t = 0.5`, так что `false` здесь — ложный промах, а не законный.
    #[test]
    fn a_flat_aabb_touched_by_an_axis_aligned_ray_at_its_own_origin_is_not_missed() {
        let geometry = WorldTrace::build(flat_wall_at_x_2());
        assert!(
            geometry.occluded([0.0, 0.0, 0.0], [4.0, 0.0, 0.0]),
            "a horizontal ray at z=0, the wall's own base, must still register a hit at x=2"
        );
    }

    /// Тот же вырожденный случай через [`WorldTrace::cast`], а не [`WorldTrace::occluded`]: оба
    /// запроса делят [`Aabb::intersects_segment`], и чинить обоих должна одна защита.
    #[test]
    fn cast_also_survives_the_flat_aabb_axis_aligned_degenerate_case() {
        let geometry = WorldTrace::build(flat_wall_at_x_2());
        let hit = geometry
            .cast([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 4.0)
            .expect("a horizontal ray at z=0 must still hit the wall's own base");
        assert!((hit.distance - 2.0).abs() < 1e-3, "{hit:?}");
    }
}
