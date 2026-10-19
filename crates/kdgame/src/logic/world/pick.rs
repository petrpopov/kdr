//! Выбор под курсором: во что попадает единственный луч тактического курсора. `sub_570DA0` каждый
//! кадр перестраивает `CursorDeviceImp` и, если курсор не над интерфейсом, разворачивает мышь в луч
//! мира (`sub_494840`, [`crate::level::camera::Camera::cursor_ray`]) и трассирует его тем же
//! `ShotTracer`, что и линию огня (`sub_4993C0`/`sub_5208F0`), но с маской `103 = 0x67`. Исходов
//! пять; порт воспроизводит: ТЕЛО (kind 3, гекс не считается), СТАТИЧЕСКУЮ ГЕОМЕТРИЮ (kind 2, гекс
//! по `(x, y)` точки попадания, `z` игнорируется), ИМЕНОВАННЫЙ ОБЪЕКТ ([`Pick::Named`], kind 4, луч
//! против AABB [`ObjectCandidate`] — как у пули) и «мимо» (kind 1, `point = origin + dir *
//! `[`MISS_DISTANCE`]). Точечные спрайты (kind 5) вне области.
//!
//! # Тела: треугольники позы, цилиндр — запасной
//!
//! Тело ловит луч треугольниками своей текущей позы ([`BodyCandidate::mesh`], путь `RealEntity::trace`
//! {ДИЗ 0x44A9C0}: у маски курсора `0x67` бит `8` снят, ящика нет). Когда позы нет (безоконный
//! прогон, тело не нарисовано), остаётся цилиндр [`BODY_PICK_RADIUS`]/[`BODY_PICK_HEIGHT`]; радиус
//! округлён от замера (худший силуэт idle-клипов `0.435`).
//!
//! # Геометрия уровня: два пути
//!
//! [`pick_ray_world`] трассирует [`crate::logic::world_trace::WorldTrace`] (BVH по `general/basis`)
//! и берёт гекс по `(x, y)` точки попадания. [`pick_ray`] — прежний ([`ground_hit`], марш по карте
//! высот) для вызывающих, у которых есть только [`crate::logic::grid::Grid`]; [`geometry_hit`] тоже
//! падает на марш, если трассы нет или она пуста («геометрия недоступна» — реальный случай:
//! `general/basis` не загрузился). Карта высот не знает про стены, только про пол гекса под
//! вертикальным столбцом, поэтому клик по закрытому интерьеру решает настоящая трасса
//! (`tests/logic_pick.rs`).
//!
//! # Приоритет: ближайшее попадание, а не «тело всегда выигрывает»
//!
//! У оригинала (`sub_570DA0`) ОДИН луч и взаимоисключающие исходы — побеждает поверхность, до
//! которой луч дошёл первой. [`pick_ray`] сравнивает дистанции: тело перед полом выигрывает само, а
//! безусловное предпочтение тела сломалось бы, когда тело ЗА ближайшим гексом
//! (`a_body_far_off_axis_does_not_shadow_a_genuinely_nearer_hex`).
//!
//! [`world_to_hex_coords`]: crate::logic::hex::world_to_hex_coords

use crate::logic::grid::Grid;
use crate::logic::world_trace::RayCast;
use glam::Vec3;

/// Литерал `sub_570DA0` для kind 1 (дизассемблирован): при промахе точка = `origin + dir * 50`, а
/// не пустое значение. ⚠️ Это НЕ предел поиска трассы: раньше `50.0` ограничивала и поиск, и порт
/// на камере по умолчанию ([`crate::level::camera::Camera::from_bounds`] — `2.2 * bounds_radius`, у
/// `h_house` уже за `50`) не выбирал ничего. Предел — параметр `max_distance` у [`pick_ray`]
/// (вызывающий даёт `Camera::far_plane()`). Отступление: у оригинала камера низко над землёй и не
/// расходится с литералом.
pub const MISS_DISTANCE: f32 = 50.0;

/// Шаг марша [`ground_hit`] в мировых единицах: десятая доля шага гекса не перешагивает пол на
/// реальных сетках и достаточно дёшева даже при `max_distance` в несколько [`MISS_DISTANCE`].
pub const GROUND_TRACE_STEP: f32 = 0.1;

/// Радиус цилиндра тела: округление вверх от замера `0.435` (худший силуэт idle-клипа).
pub const BODY_PICK_RADIUS: f32 = 0.5;

/// Высота цилиндра тела от [`BodyCandidate::base`] (ноги, как у
/// [`crate::level::gpu::PlacedCharacterInstance::position`]). Не измерено — щедрая оценка роста,
/// чтобы клик по силуэту не уходил над головой. Присевшее тело оставляет тот же цилиндр: перебор
/// семи читателей флага позы оригинала (`*(sub_5164E0(x) + 48) == 1`, заметка `0x527930`) показал,
/// что объём попадания позу не читает. Открыто другое: оригинал трассирует ПОЗИРОВАННУЮ сетку, где
/// присевший ниже `1.9`, и цилиндр перекрывает его с запасом.
pub const BODY_PICK_HEIGHT: f32 = 1.9;

/// Высота объёма попадания ТРУПА над его опорной точкой: тело лежит, толщина человека на полу порядка полуметра. {ВЫВ} не измерено у позированного меша мёртвого — оценка, заменить замером.
pub const LYING_PICK_HEIGHT: f32 = 0.5;

/// Радиус объёма попадания трупа: лежащая фигура занимает ~1.7 м в длину, центр — опорная точка; радиус щедрый, чтобы клик по самому телу не уходил мимо. {ВЫВ} оценка.
pub const LYING_PICK_RADIUS: f32 = 0.8;

/// Один кандидат-ИМЕНОВАННЫЙ ОБЪЕКТ (kind 4 из `sub_570DA0`). Оригинал трассирует меш размещённого
/// объекта; порт — тот же осевой [`crate::logic::objects::LevelObject::box_aabb`], что у пули,
/// поэтому фронт терминала или ниша банкомата ловят курсор любым пикселем. Намеренно id и два угла,
/// а не ссылка на богатый тип: модуль не зависит от `level::scene` (как [`BodyCandidate`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectCandidate {
    /// Идентификатор вызывающего — индекс размещения в `LevelObjects`/`LevelDocument::object_placements`.
    pub id: u32,
    /// Нижний угол AABB.
    pub low: [f32; 3],
    /// Верхний угол AABB.
    pub high: [f32; 3],
    /// Параметр луча до ближайшего треугольника СЕТКИ объекта, когда вызывающий её трассировал: тогда ящик не используется вовсе. {ДИЗ sub_570DA0} оригинал ловит именованный объект по мешу; ящик `box_size` — запасной путь (у `Box127` карты `pd_5floor_ua` он 33×26 м и накрывал весь зал).
    pub mesh_distance: Option<f32>,
}

/// Один кандидат-тело: только id и позиция, без ссылки на тип `level::scene` (обратная зависимость
/// уже есть — `level::scene` импортирует `logic::pick`).
#[derive(Debug, Clone, PartialEq)]
pub struct BodyCandidate {
    /// Идентификатор вызывающего — индекс в его списке размещений.
    pub id: u32,
    /// Позиция НОГ в мире: цилиндр растёт только вверх ([`BODY_PICK_HEIGHT`]).
    pub base: [f32; 3],
    /// Труп: лежит, а не стоит — объём попадания плоский ([`LYING_PICK_RADIUS`], [`LYING_PICK_HEIGHT`]). Оригинал трассирует ПОЗИРОВАННЫЙ меш, а мёртвый лежит; стоячий цилиндр над трупом ловил курсор на соседних клетках с добычей и делал «активным» гекс рядом с ним.
    pub lying: bool,
    /// Габарит ПОЗИРОВАННОГО меша тела в мире (нижний и верхний углы), когда он известен: оригинал трассирует позированную сетку, а не цилиндр. `Some` без [`Self::mesh`] — луч идёт по этому ящику (труп под курсором: его габарит и есть лежащая фигура); с [`Self::mesh`] — только отсев, как мировой ящик `this+0x214` у `RealEntity::trace`; `None` и нет меша — нарисованного тела нет (headless, не рисовалось), остаётся цилиндр ([`LYING_PICK_RADIUS`]/[`LYING_PICK_HEIGHT`] — запасной вариант).
    pub posed: Option<([f32; 3], [f32; 3])>,
    /// Мировые треугольники ТЕКУЩЕЙ позы тела, когда они известны: луч ищет ближайший из них, как `RealEntity::trace` ({ДИЗ 0x44A9C0}, слот `+0x2C` `RealEntity`, вызван `sub_547DA0` из пули `sub_5208F0` и широкого луча `sub_51FFD0`) → `sub_4B29D0` (перебор треугольников деформированного скина, `sub_4AF770` — луч-треугольник с обеих сторон). Один путь у людей и машин: оба — `RealEntity`. `None` — позы нет, объём из [`Self::posed`] или цилиндра.
    pub mesh: Option<std::sync::Arc<[[Vec3; 3]]>>,
}

/// Что попало под луч — сокращённый вид пяти исходов `sub_570DA0`.
/// `distance` — параметр луча `t`, точку можно пересчитать.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick {
    /// Kind 3: ближайшим оказался цилиндр тела; гекс не считается, как у оригинала («гекс НЕ вычисляется»).
    Body {
        id: u32,
        point: [f32; 3],
        distance: f32,
    },
    /// Kind 2: ближайшей оказалась статическая геометрия, `(x, y)` попал на гекс `grid` — трассой
    /// ([`pick_ray_world`]) или маршем по карте высот ([`pick_ray`]).
    Hex {
        hex: usize,
        point: [f32; 3],
        distance: f32,
    },
    /// Kind 1: в пределах [`MISS_DISTANCE`] ничего — `point = origin + direction * MISS_DISTANCE`,
    /// как у оригинала.
    Miss { point: [f32; 3] },
    /// Kind 4: ближайшим оказался AABB именованного объекта; `id` — [`ObjectCandidate::id`].
    /// Гекс не считается (оригинал находит сущность по имени, порт — размещение по индексу).
    Named {
        id: u32,
        point: [f32; 3],
        distance: f32,
    },
}

impl Pick {
    /// Мировая точка выбора для любого исхода (слот `+116..124` у `sub_570DA0`, заполняется и при промахе).
    #[must_use]
    pub fn point(&self) -> [f32; 3] {
        match self {
            Pick::Body { point, .. }
            | Pick::Named { point, .. }
            | Pick::Hex { point, .. }
            | Pick::Miss { point } => *point,
        }
    }

    /// Гекс — только у [`Pick::Hex`]: гекс и сущность у оригинала взаимоисключающи.
    #[must_use]
    pub fn hex(&self) -> Option<usize> {
        match self {
            Pick::Hex { hex, .. } => Some(*hex),
            _ => None,
        }
    }

    /// Id тела — только у [`Pick::Body`].
    #[must_use]
    pub fn body(&self) -> Option<u32> {
        match self {
            Pick::Body { id, .. } => Some(*id),
            _ => None,
        }
    }

    /// Id именованного объекта — только у [`Pick::Named`].
    #[must_use]
    pub fn named(&self) -> Option<u32> {
        match self {
            Pick::Named { id, .. } => Some(*id),
            _ => None,
        }
    }
}

/// Трассирует `origin + direction * t` по `bodies` и карте высот `grid` и возвращает БЛИЖАЙШУЮ
/// поверхность (почему не «тело всегда» — модульный док). `direction` не обязан быть нормирован.
/// Прежняя точка входа без [`crate::logic::world_trace::WorldTrace`]: годится, когда есть только
/// [`Grid`]; общий код с [`pick_ray_world`] — `pick_ray_impl`, поэтому цилиндры и точка промаха
/// не разойдутся. `max_distance` — предел поиска, а не [`MISS_DISTANCE`] (иначе пик мёртв на камере
/// по умолчанию). `Pick::Miss` всегда `origin + direction * `[`MISS_DISTANCE`] (дизассемблированный
/// факт оригинала).
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn pick_ray(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    bodies: &[BodyCandidate],
    max_distance: f32,
) -> Pick {
    pick_ray_impl(origin, direction, grid, None, bodies, &[], max_distance)
}

/// [`pick_ray`], но геометрия уровня берётся настоящей трассой
/// ([`crate::logic::world_trace::WorldTrace::cast`]), если `world_trace` есть и не пуст: гекс по
/// `(x, y)`, `z` игнорируется (`sub_570DA0`, kind 2; [`crate::logic::hex::world_to_hex_coords`]). При
/// `None` или пустой трассе падает на [`ground_hit`]: «геометрия недоступна» не должна ни
/// паниковать, ни молча отвечать `Pick::Miss`. `objects` — кандидаты kind 4 (по осевому ящику);
/// побеждает БЛИЖАЙШИЙ из {тело, объект, пол}; `&[]` даёт прежнее поведение. Замер заменённого: у
/// старого марша `30.4%`/`50.2%`/`66.0%` гексов лежали за стеной, где реальная трасса остановилась
/// бы раньше (три интерьерных уровня).
#[must_use]
pub fn pick_ray_world(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    world_trace: Option<&dyn RayCast>,
    bodies: &[BodyCandidate],
    objects: &[ObjectCandidate],
    max_distance: f32,
) -> Pick {
    pick_ray_impl(
        origin,
        direction,
        grid,
        world_trace,
        bodies,
        objects,
        max_distance,
    )
}

/// Где луч `origin + direction·t` (`direction` единичный) входит в объём тела: ближайший треугольник позы ([`BodyCandidate::mesh`]), иначе ящик позы ([`BodyCandidate::posed`]), иначе цилиндр — стоячий или лежачий. Один объём на курсор и на пулю: обе трассы оригинала идут по мешу сущности.
#[must_use]
pub fn body_ray_distance(body: &BodyCandidate, origin: Vec3, direction: Vec3) -> Option<f32> {
    if let Some(mesh) = &body.mesh {
        // {ДИЗ 0x44AA27} мировой ящик сущности отсекает луч до перебора треугольников.
        if let Some((low, high)) = body.posed {
            ray_vs_aabb(origin, direction, low, high)?;
        }
        return mesh
            .iter()
            .filter_map(|triangle| ray_vs_triangle(origin, direction, triangle))
            .min_by(f32::total_cmp);
    }
    match body.posed {
        Some((low, high)) => ray_vs_aabb(origin, direction, low, high),
        None => ray_vs_vertical_cylinder(
            origin,
            direction,
            Vec3::from_array(body.base),
            if body.lying {
                LYING_PICK_RADIUS
            } else {
                BODY_PICK_RADIUS
            },
            if body.lying {
                LYING_PICK_HEIGHT
            } else {
                BODY_PICK_HEIGHT
            },
        ),
    }
}

/// Тело [`pick_ray`]/[`pick_ray_world`]; обе точки входа остались публичными.
fn pick_ray_impl(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    world_trace: Option<&dyn RayCast>,
    bodies: &[BodyCandidate],
    objects: &[ObjectCandidate],
    max_distance: f32,
) -> Pick {
    let body_hit = bodies
        .iter()
        .filter_map(|body| {
            body_ray_distance(body, origin, direction)
                .filter(|&distance| (0.0..=max_distance).contains(&distance))
                .map(|distance| (body.id, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b));

    // Kind 4: ближайший AABB объекта в пределе поиска. Объект, чей ящик дальше пола, за которым он
    // стоит, пол не перекрывает.
    let object_hit = objects
        .iter()
        .filter_map(|object| {
            object
                .mesh_distance
                .or_else(|| ray_vs_aabb(origin, direction, object.low, object.high))
                .filter(|&distance| (0.0..=max_distance).contains(&distance))
                .map(|distance| (object.id, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .filter(|&(id, _)| {
            // AABB шире меша: прилавок/стойка «накрывают» стоящего за ними торговца, и надутая
            // коробка перебивала бы клик по телу. Человек, чьё основание внутри коробки,
            // специфичнее мебели — объект уступает.
            let Some((body_id, _)) = body_hit else {
                return true;
            };
            let Some(body) = bodies.iter().find(|candidate| candidate.id == body_id) else {
                return true;
            };
            let Some(object) = objects.iter().find(|candidate| candidate.id == id) else {
                return true;
            };
            // Попадание по сетке точное — уступать телу незачем.
            if object.mesh_distance.is_some() {
                return true;
            }
            !(object.low[0]..=object.high[0]).contains(&body.base[0])
                || !(object.low[1]..=object.high[1]).contains(&body.base[1])
                || !(object.low[2]..=object.high[2]).contains(&body.base[2])
        });

    let ground = match world_trace.filter(|trace| !trace.has_no_geometry()) {
        Some(trace) => geometry_hit(origin, direction, trace, grid, max_distance),
        None => ground_hit(origin, direction, grid, GROUND_TRACE_STEP, max_distance),
    };

    // Ближайший из трёх; при равенстве: тело < объект < пол.
    let candidates = body_hit
        .map(|(id, distance)| (0u8, id, distance))
        .into_iter()
        .chain(object_hit.map(|(id, distance)| (1u8, id, distance)))
        .chain(ground.map(|(distance, hex)| (2u8, hex as u32, distance)));
    let Some((kind, id, distance)) =
        candidates.min_by(|(kind_a, _, distance_a), (kind_b, _, distance_b)| {
            distance_a
                .total_cmp(distance_b)
                .then_with(|| kind_a.cmp(kind_b))
        })
    else {
        return Pick::Miss {
            point: (origin + direction * MISS_DISTANCE).to_array(),
        };
    };
    let point = (origin + direction * distance).to_array();
    match kind {
        0 => Pick::Body {
            id,
            point,
            distance,
        },
        1 => Pick::Named {
            id,
            point,
            distance,
        },
        _ => Pick::Hex {
            hex: id as usize,
            point,
            distance,
        },
    }
}

/// Ближайшее положительное пересечение луча с ящиком `low..high` (slab-тест по трём осям); начало
/// луча внутри ящика даёт `t = 0`.
/// `t` — в единицах `direction`.
#[must_use]
pub fn ray_vs_aabb(origin: Vec3, direction: Vec3, low: [f32; 3], high: [f32; 3]) -> Option<f32> {
    let (mut t_enter, mut t_exit) = (0.0_f32, f32::INFINITY);
    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        if d.abs() <= f32::EPSILON {
            // Параллельно паре плоскостей: внутри, только если начало луча уже внутри.
            if o < low[axis] || o > high[axis] {
                return None;
            }
            continue;
        }
        let mut t_near = (low[axis] - o) / d;
        let mut t_far = (high[axis] - o) / d;
        if t_near > t_far {
            std::mem::swap(&mut t_near, &mut t_far);
        }
        t_enter = t_enter.max(t_near);
        t_exit = t_exit.min(t_far);
        if t_enter > t_exit {
            return None;
        }
    }
    (t_exit >= 0.0).then_some(t_enter.max(0.0))
}

/// Луч-треугольник `sub_4AF770` ({ДИЗ 0x4AF770}): Мёллер–Трумбор без отсева задней стороны — определитель по модулю меньше `0.001` (луч вдоль плоскости) не пересекает, барицентрические `u, v` в `[0, 1]`, `u + v <= 1`. Вызывающий `sub_4B29D0` берёт только `t > 0`; `None` — нет пересечения впереди.
#[must_use]
pub fn ray_vs_triangle(origin: Vec3, direction: Vec3, triangle: &[Vec3; 3]) -> Option<f32> {
    let [a, b, c] = *triangle;
    let edge1 = b - a;
    let edge2 = c - a;
    let p = direction.cross(edge2);
    let det = edge1.dot(p);
    if det.abs() < 0.001 {
        return None;
    }
    let inv = 1.0 / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(edge1);
    let v = direction.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = edge2.dot(q) * inv;
    (t > 0.0).then_some(t)
}

/// Порог, на сколько точка попадания может возвышаться над полом своего гекса, чтобы считаться землёй.
/// Выше — НАВЕС (мост/этаж над улицей `lift`): его горизонтальная плита висит над ходовым гексом, и
/// клик по земле под ней обязан проходить НАСКВОЗЬ. Стены не страдают: их нормаль горизонтальна.
pub const OVERHANG_CLEARANCE: f32 = 1.0;

/// Настоящая трасса для [`pick_ray_world`]: ближайший треугольник `trace`
/// ([`crate::logic::world_trace::WorldTrace::cast`]) в гекс по `(x, y)` (`z` игнорируется, как у
/// [`ground_hit`]). `None` — ничего в `max_distance` ИЛИ точка вне `grid`: исход «попал, но гекса
/// нет», которого марш дать не может. Навес (нормаль почти вертикальна, `|n.z| >= 0.7`, выше
/// [`OVERHANG_CLEARANCE`] над полом гекса) пропускается — трасса ищет следующее пересечение: иначе
/// на `lift` вертикальный луч над гексом 605 встречал мост на `z≈5.87` и резолвился в чужой гекс —
/// клики по земле верхнего города умирали. Стены и обычные полы проходят без изменений (на
/// `china_town` гексы прежние).
#[must_use]
pub fn geometry_hit(
    origin: Vec3,
    direction: Vec3,
    trace: &dyn RayCast,
    grid: &Grid,
    max_distance: f32,
) -> Option<(f32, usize)> {
    // Проскок навесов: каждый следующий каст стартует сразу за предыдущим попаданием.
    let mut skip_from = 0.0_f32;
    loop {
        let hit = trace.cast_ray(
            (origin + direction * skip_from).to_array(),
            direction.to_array(),
            max_distance - skip_from,
        )?;
        let distance = skip_from + hit.distance;
        let point = origin + direction * distance;
        let hex = grid.world_to_hex(point[0], point[1]);
        let floor_z = hex
            .and_then(|hex| grid.hexes.get(hex))
            .map(|hex| hex.center[2]);
        let overhang = matches!(floor_z, Some(floor_z) if point[2] - floor_z > OVERHANG_CLEARANCE)
            && hit.normal[2].abs() >= 0.7;
        if !overhang {
            let hex = hex?;
            return Some((distance, hex));
        }
        skip_from = distance + 0.01;
        if skip_from >= max_distance {
            return None;
        }
    }
}

/// Ray-march `origin + direction * t` с шагом `step` до `max_distance`: первая точка, дошедшая до
/// пола гекса под своим `(x, y)`; `(distance, hex)` или `None` (луч не пересёк `grid` или всегда
/// выше полов). Запасной путь [`pick_ray_world`] без `WorldTrace`.
/// `t = 0` проверяется тоже: камера на уровне пола или ниже, смотрящая вверх, не должна
/// промахиваться на первом же сэмпле.
#[must_use]
pub fn ground_hit(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    step: f32,
    max_distance: f32,
) -> Option<(f32, usize)> {
    if !step.is_finite() || step <= 0.0 || !max_distance.is_finite() || max_distance < 0.0 {
        return None;
    }
    let mut t = 0.0_f32;
    while t <= max_distance {
        let p = origin + direction * t;
        if let Some(hex) = grid.world_to_hex(p.x, p.y) {
            let floor_z = grid.hexes[hex].center[2];
            if p.z <= floor_z {
                return Some((t, hex));
            }
        }
        t += step;
    }
    None
}

/// Ближайшее положительное пересечение луча с вертикальным цилиндром (`base.z..base.z + height`):
/// боковая стенка и обе крышки.
/// Крышки нужны, чтобы крутой луч сверху не проскакивал мимо боковой стенки. `t` — в единицах
/// `direction`.
#[must_use]
pub fn ray_vs_vertical_cylinder(
    origin: Vec3,
    direction: Vec3,
    base: Vec3,
    radius: f32,
    height: f32,
) -> Option<f32> {
    let mut best: Option<f32> = None;
    let mut consider = |t: f32| {
        if t >= 0.0 && best.is_none_or(|current| t < current) {
            best = Some(t);
        }
    };

    // Боковая стенка: бесконечный цилиндр по Z через `base.xy`, обрезанный по полосе Z.
    let ox = origin.x - base.x;
    let oy = origin.y - base.y;
    let (dx, dy) = (direction.x, direction.y);
    let a = dx * dx + dy * dy;
    if a > f32::EPSILON {
        let b = 2.0 * (ox * dx + oy * dy);
        let c = ox * ox + oy * oy - radius * radius;
        let discriminant = b * b - 4.0 * a * c;
        if discriminant >= 0.0 {
            let sqrt_d = discriminant.sqrt();
            for t in [(-b - sqrt_d) / (2.0 * a), (-b + sqrt_d) / (2.0 * a)] {
                if t >= 0.0 {
                    let z = origin.z + direction.z * t;
                    if z >= base.z && z <= base.z + height {
                        consider(t);
                    }
                }
            }
        }
    }

    // Крышки: пересечь луч с каждой плоскостью Z, принять, если точка в `radius` от оси.
    if direction.z.abs() > f32::EPSILON {
        for cap_z in [base.z, base.z + height] {
            let t = (cap_z - origin.z) / direction.z;
            if t >= 0.0 {
                let p = origin + direction * t;
                let (px, py) = (p.x - base.x, p.y - base.y);
                if px * px + py * py <= radius * radius {
                    consider(t);
                }
            }
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::Hex;

    fn hex_grid(width: usize, height: usize, z: impl Fn(usize, usize) -> f32) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: crate::logic::hex::hex_to_world(x, y, z(x, y)),
                    costs: [0; 6],
                    property: None,
                });
            }
        }
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        }
    }

    fn flat_grid(width: usize, height: usize, z: f32) -> Grid {
        hex_grid(width, height, |_, _| z)
    }

    /// Предел поиска, под который написаны синтетические тесты; отдельная константа, чтобы не
    /// путать с литералом промаха ([`MISS_DISTANCE`]).
    const TEST_MAX_DISTANCE: f32 = 50.0;

    // ground_hit

    #[test]
    fn straight_down_ray_hits_the_hex_directly_beneath_it() {
        let grid = flat_grid(6, 6, 0.0);
        let target = crate::logic::hex::hex_to_world(2, 2, 0.0);
        let origin = Vec3::new(target[0], target[1], 10.0);
        let (distance, hex) =
            ground_hit(origin, Vec3::new(0.0, 0.0, -1.0), &grid, 0.1, MISS_DISTANCE)
                .expect("ray must hit the floor");
        assert!((distance - 10.0).abs() < 0.15, "distance {distance}");
        assert_eq!(Some(hex), grid.index(2, 2));
    }

    #[test]
    fn a_ray_that_only_climbs_never_hits_the_ground() {
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(1.0, 1.0, 2.0);
        assert_eq!(
            ground_hit(origin, Vec3::new(0.0, 0.0, 1.0), &grid, 0.1, MISS_DISTANCE),
            None
        );
    }

    #[test]
    fn a_ray_pointed_off_the_grid_entirely_never_hits() {
        let grid = flat_grid(4, 4, 0.0);
        let origin = Vec3::new(-50.0, -50.0, 10.0);
        assert_eq!(
            ground_hit(origin, Vec3::new(0.0, 0.0, -1.0), &grid, 0.1, MISS_DISTANCE),
            None
        );
    }

    #[test]
    fn a_lying_corpse_is_flat_where_a_standing_body_is_tall() {
        // Луч идёт горизонтально на метр выше опорной точки: стоящего ловит, лежащего — нет (над трупом курсор не «использовать»).
        let grid = flat_grid(4, 4, 0.0);
        let origin = Vec3::new(0.0, -5.0, 1.0);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        let at = |lying| {
            [BodyCandidate {
                id: 1,
                base: [0.0, 0.0, 0.0],
                lying,
                posed: None,
                mesh: None,
            }]
        };
        let standing = pick_ray(origin, direction, &grid, &at(false), 20.0);
        let lying = pick_ray(origin, direction, &grid, &at(true), 20.0);
        assert!(matches!(standing, Pick::Body { id: 1, .. }), "{standing:?}");
        assert!(!matches!(lying, Pick::Body { .. }), "{lying:?}");
    }

    #[test]
    fn a_posed_corpse_is_hit_by_its_mesh_box_and_not_beside_it() {
        // Лежащий мёртвый: ящик позы 1.7 x 0.5 x 0.3 (вдоль x). Луч над ним и луч рядом с ним мимо, луч в него попадает.
        let grid = flat_grid(8, 8, 0.0);
        let body = [BodyCandidate {
            id: 7,
            base: [0.0, 0.0, 0.0],
            lying: true,
            posed: Some(([-0.85, -0.25, 0.0], [0.85, 0.25, 0.3])),
            mesh: None,
        }];
        let direction = Vec3::new(0.0, 1.0, 0.0);
        let into = pick_ray(Vec3::new(0.5, -5.0, 0.15), direction, &grid, &body, 20.0);
        assert!(matches!(into, Pick::Body { id: 7, .. }), "{into:?}");
        // Метр выше позы и в стороне от ящика (на гексе рядом с добычей) тело не ловится.
        let above = pick_ray(Vec3::new(0.5, -5.0, 1.0), direction, &grid, &body, 20.0);
        let beside = pick_ray(Vec3::new(1.2, -5.0, 0.15), direction, &grid, &body, 20.0);
        assert!(!matches!(above, Pick::Body { .. }), "{above:?}");
        assert!(!matches!(beside, Pick::Body { .. }), "{beside:?}");
    }

    // ray_vs_vertical_cylinder

    #[test]
    fn a_ray_straight_at_the_cylinders_side_hits_it() {
        let base = Vec3::new(5.0, 5.0, 0.0);
        let origin = Vec3::new(5.0, 0.0, 0.9);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        let distance = ray_vs_vertical_cylinder(origin, direction, base, BODY_PICK_RADIUS, 1.9)
            .expect("must hit the side wall");
        assert!(
            (distance - (5.0 - BODY_PICK_RADIUS)).abs() < 1e-4,
            "{distance}"
        );
    }

    #[test]
    fn a_downward_ray_hits_the_cylinders_top_cap() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(0.0, 0.0, 10.0);
        let direction = Vec3::new(0.0, 0.0, -1.0);
        let distance =
            ray_vs_vertical_cylinder(origin, direction, base, BODY_PICK_RADIUS, BODY_PICK_HEIGHT)
                .expect("must hit the top cap");
        assert!(
            (distance - (10.0 - BODY_PICK_HEIGHT)).abs() < 1e-4,
            "{distance}"
        );
    }

    #[test]
    fn a_ray_that_passes_wide_of_the_cylinder_misses() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(10.0, 0.0, 0.9);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        assert_eq!(
            ray_vs_vertical_cylinder(origin, direction, base, BODY_PICK_RADIUS, 1.9),
            None
        );
    }

    /// Луч строго по касательной к боковой стенке (`discriminant == 0`): граница «попал/мимо»;
    /// ловит правку `>= 0.0` на `> 0.0`.
    /// Расстояние от оси до прямой ровно `radius`.
    #[test]
    fn a_ray_exactly_tangent_to_the_side_wall_still_registers_a_hit() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(-5.0, 1.0, 0.5);
        let direction = Vec3::new(1.0, 0.0, 0.0);
        let distance = ray_vs_vertical_cylinder(origin, direction, base, 1.0, 2.0)
            .expect("a tangent ray must still register a hit, not a miss");
        assert!((distance - 5.0).abs() < 1e-4, "{distance}");
    }

    /// Начало луча внутри цилиндра: не паника и не мусор; возвращается точка ВЫХОДА (`t > 0`),
    /// горизонтальный луч от оси выходит при `t = radius`.
    #[test]
    fn a_ray_starting_inside_the_cylinder_reports_its_exit_point() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(0.0, 0.0, 1.0); // inside: radius 1, height 2, z=1 is mid-height
        let direction = Vec3::new(1.0, 0.0, 0.0);
        let distance = ray_vs_vertical_cylinder(origin, direction, base, 1.0, 2.0)
            .expect("must report the exit point, not None");
        assert!((distance - 1.0).abs() < 1e-4, "{distance}");
    }

    // ground_hit — нечисловые входы

    #[test]
    fn ground_hit_rejects_non_finite_or_non_positive_step_and_max_distance() {
        let grid = flat_grid(4, 4, 0.0);
        let origin = Vec3::new(1.0, 1.0, 10.0);
        let direction = Vec3::new(0.0, 0.0, -1.0);
        for (step, max_distance) in [
            (f32::NAN, TEST_MAX_DISTANCE),
            (0.0, TEST_MAX_DISTANCE),
            (-0.1, TEST_MAX_DISTANCE),
            (0.1, f32::NAN),
            (0.1, f32::INFINITY),
            (0.1, -1.0),
        ] {
            assert_eq!(
                ground_hit(origin, direction, &grid, step, max_distance),
                None,
                "step={step} max_distance={max_distance}"
            );
        }
    }

    // pick_ray — приоритет и промах

    #[test]
    fn a_body_standing_between_the_camera_and_the_floor_wins_over_the_hex_beneath_it() {
        let grid = flat_grid(6, 6, 0.0);
        let body_hex = grid.index(3, 3).unwrap();
        let base = Vec3::from_array(grid.hexes[body_hex].center);
        let origin = Vec3::new(base.x, base.y, 10.0);
        let bodies = [BodyCandidate {
            id: 7,
            base: base.to_array(),
            lying: false,
            posed: None,
            mesh: None,
        }];
        let pick = pick_ray(
            origin,
            Vec3::new(0.0, 0.0, -1.0),
            &grid,
            &bodies,
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.body(), Some(7), "{pick:?}");
        assert_eq!(
            pick.hex(),
            None,
            "hex must not be computed when a body is hit"
        );
    }

    /// Побеждает ближайшее, а не «тело всегда»: далёкое от луча тело проигрывает нечаянно более
    /// близкому гексу (ловит правку, убирающую `body_distance <= ground_distance`).
    #[test]
    fn a_body_far_off_axis_does_not_shadow_a_genuinely_nearer_hex() {
        let grid = flat_grid(20, 20, 0.0);
        let near_hex = grid.index(2, 2).unwrap();
        let near_center = Vec3::from_array(grid.hexes[near_hex].center);
        let origin = Vec3::new(near_center.x, near_center.y, 5.0);
        // Тело далеко по X, вне пути луча.
        let far_body_hex = grid.index(15, 15).unwrap();
        let bodies = [BodyCandidate {
            id: 99,
            base: grid.hexes[far_body_hex].center,
            lying: false,
            posed: None,
            mesh: None,
        }];
        let pick = pick_ray(
            origin,
            Vec3::new(0.0, 0.0, -1.0),
            &grid,
            &bodies,
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.hex(), Some(near_hex), "{pick:?}");
        assert_eq!(pick.body(), None);
    }

    #[test]
    fn a_ray_that_hits_nothing_reports_the_miss_distance_fallback_point() {
        let grid = flat_grid(4, 4, -1000.0); // push the floor far out of reach
        let origin = Vec3::new(1.0, 1.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, 0.0); // horizontal: never crosses the (distant) floor
        let pick = pick_ray(origin, direction, &grid, &[], TEST_MAX_DISTANCE);
        match pick {
            Pick::Miss { point } => {
                let expected = origin + direction * MISS_DISTANCE;
                assert!(
                    (Vec3::from_array(point) - expected).length() < 1e-4,
                    "{point:?} != {expected:?}"
                );
            }
            other => panic!("expected a miss, got {other:?}"),
        }
    }

    /// Регрессия: `MISS_DISTANCE` (точка промаха) и `max_distance` (предел поиска) независимы.
    /// Точка промаха остаётся `origin + direction * MISS_DISTANCE`, даже когда поиск ушёл намного
    /// дальше; склейка этих двух значений здесь упала бы.
    #[test]
    fn the_miss_point_stays_at_miss_distance_even_with_a_much_larger_search_cutoff() {
        let grid = flat_grid(4, 4, -1000.0); // push the floor far out of reach
        let origin = Vec3::new(1.0, 1.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, 0.0);
        let much_larger_cutoff = MISS_DISTANCE * 4.0;
        let pick = pick_ray(origin, direction, &grid, &[], much_larger_cutoff);
        match pick {
            Pick::Miss { point } => {
                let expected = origin + direction * MISS_DISTANCE;
                assert!(
                    (Vec3::from_array(point) - expected).length() < 1e-4,
                    "{point:?} != {expected:?} -- the miss point must not follow max_distance"
                );
            }
            other => panic!("expected a miss, got {other:?}"),
        }
    }

    #[test]
    fn pick_point_and_hex_and_body_accessors_agree_with_the_variant() {
        let grid = flat_grid(4, 4, 0.0);
        let hex = grid.index(1, 1).unwrap();
        let center = grid.hexes[hex].center;
        let pick = Pick::Hex {
            hex,
            point: center,
            distance: 3.0,
        };
        assert_eq!(pick.point(), center);
        assert_eq!(pick.hex(), Some(hex));
        assert_eq!(pick.body(), None);

        let pick = Pick::Body {
            id: 4,
            point: [1.0, 2.0, 3.0],
            distance: 1.0,
        };
        assert_eq!(pick.point(), [1.0, 2.0, 3.0]);
        assert_eq!(pick.hex(), None);
        assert_eq!(pick.body(), Some(4));

        let pick = Pick::Miss {
            point: [9.0, 8.0, 7.0],
        };
        assert_eq!(pick.point(), [9.0, 8.0, 7.0]);
        assert_eq!(pick.hex(), None);
        assert_eq!(pick.body(), None);
    }

    // pick_ray_world / geometry_hit — настоящая трасса вместо карты высот

    /// Вертикальная стена на `x = 2` (`y` в `-1..=1`, `z` в `0..=5`): достаточно высока и широка,
    /// чтобы пологий луч на строку `y = 0` не прошёл мимо.
    fn wall_at_x_2() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[2.0, -1.0, 0.0], [2.0, 1.0, 0.0], [2.0, 1.0, 5.0]],
            [[2.0, -1.0, 0.0], [2.0, 1.0, 5.0], [2.0, -1.0, 5.0]],
        ]
    }

    /// Главная правка: луч, идущий к гексу ЗА стеной, попадает в гекс самой стены.
    /// Без стены `origin = (-1, 0, 5)`, `direction = normalize(1, 0, -1)` достиг бы пола над гексом
    /// `(4, 0)`, но стена `x = 2` на `z = 2` стоит в пути (на реальных интерьерах `30-66%`
    /// попаданий).
    #[test]
    fn a_ray_toward_a_hex_behind_a_wall_lands_on_the_walls_own_hex_not_the_far_one() {
        let grid = flat_grid(6, 1, 0.0);
        let trace = crate::logic::world_trace::WorldTrace::build(wall_at_x_2());
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let pick = pick_ray_world(origin, direction, &grid, Some(&trace), &[], &[], 20.0);
        match pick {
            Pick::Hex { hex, point, .. } => {
                assert_eq!(hex, grid.index(2, 0).unwrap(), "point={point:?}");
                assert!(
                    (point[0] - 2.0).abs() < 1e-3,
                    "the reported point must sit ON the wall, not past it: {point:?}"
                );
            }
            other => panic!("expected a hex hit on the wall, got {other:?}"),
        }
    }

    /// Старый марш про стену не знает вовсе: все гексы на плоской сетке на `z = 0`, [`ground_hit`]
    /// проходит мимо `x = 2` и садится на `(4, 0)`.
    /// Это не ошибка марша, а то расхождение, ради которого есть [`pick_ray_world`]; тест нужен,
    /// чтобы «исправление» марша не сошлось с трассой по неверной причине.
    #[test]
    fn the_old_height_field_march_has_no_notion_of_the_wall_at_all() {
        let grid = flat_grid(6, 1, 0.0);
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let pick = pick_ray(origin, direction, &grid, &[], 20.0);
        match pick {
            Pick::Hex { hex, .. } => assert_eq!(hex, grid.index(4, 0).unwrap()),
            other => panic!("expected a hex hit on the far side, got {other:?}"),
        }
    }

    /// `world_trace: None` ведёт себя в точности как [`pick_ray`] ([`ground_hit`]): явная ветка
    /// «геометрия недоступна».
    #[test]
    fn pick_ray_world_without_a_trace_matches_plain_pick_ray_exactly() {
        let grid = flat_grid(6, 1, 0.0);
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let with_none = pick_ray_world(origin, direction, &grid, None, &[], &[], 20.0);
        let legacy = pick_ray(origin, direction, &grid, &[], 20.0);
        assert_eq!(with_none, legacy);
    }

    /// Тот же запасной путь и для явно ПУСТОЙ трассы (`general/basis` дал ноль треугольников), не
    /// только для `None`.
    #[test]
    fn pick_ray_world_with_an_empty_trace_also_falls_back() {
        let grid = flat_grid(6, 1, 0.0);
        let empty_trace = crate::logic::world_trace::WorldTrace::build(Vec::new());
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let with_empty =
            pick_ray_world(origin, direction, &grid, Some(&empty_trace), &[], &[], 20.0);
        let legacy = pick_ray(origin, direction, &grid, &[], 20.0);
        assert_eq!(with_empty, legacy);
    }

    /// Тело между камерой и стеной по-прежнему выигрывает по ближайшему попаданию — трасса не
    /// потеряла это правило.
    #[test]
    fn a_body_still_wins_over_a_nearer_real_wall_hit_when_it_is_closer() {
        let grid = flat_grid(6, 1, 0.0);
        let trace = crate::logic::world_trace::WorldTrace::build(wall_at_x_2());
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        // Попадание в стену при `t ~= 3*sqrt(2) ~= 4.24`; тело ставим заметно ближе, при `t ~= 1`.
        let body_point = origin + direction * 1.0;
        let bodies = [BodyCandidate {
            id: 3,
            base: (body_point - Vec3::new(0.0, 0.0, BODY_PICK_HEIGHT * 0.5)).to_array(),
            lying: false,
            posed: None,
            mesh: None,
        }];
        let pick = pick_ray_world(origin, direction, &grid, Some(&trace), &bodies, &[], 20.0);
        assert_eq!(pick.body(), Some(3), "{pick:?}");
    }

    // Kind 4 (именованные объекты) и проскок навесов

    /// AABB терминала у стены: фронт нависает над гексом `(12,3)`, камера смотрит на фронт, а не на
    /// пол под ним — kind 4 ловится любым пикселем фронта.
    fn console_object(id: u32) -> ObjectCandidate {
        ObjectCandidate {
            id,
            low: [11.6, 2.8, 0.0],
            high: [12.4, 3.4, 2.0],
            mesh_distance: None,
        }
    }

    #[test]
    fn a_ray_at_an_objects_front_face_reports_the_named_object() {
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(12.0, -4.0, 1.0);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[console_object(7)],
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.named(), Some(7), "{pick:?}");
        assert_eq!(pick.hex(), None, "kind 4 гекс не вычисляет");
        assert!(
            (pick.point()[1] - 2.8).abs() < 1e-4,
            "точка на фронте: {pick:?}"
        );
    }

    #[test]
    fn an_object_behind_the_camera_or_far_off_axis_does_not_shadow_the_ground() {
        let grid = flat_grid(6, 6, 0.0);
        // Наклонный вниз луч, пересекающий пол на `y = 0` (внутри 6x6).
        let origin = Vec3::new(3.0, -4.0, 1.0);
        let direction = Vec3::new(0.0, 1.0, -0.25);
        // Объект ЗА началом луча (луч в `+y`, коробка в `-y`) — не попадает.
        let behind = ObjectCandidate {
            id: 1,
            low: [2.6, -6.4, 0.0],
            high: [3.4, -5.8, 2.0],
            mesh_distance: None,
        };
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[behind],
            TEST_MAX_DISTANCE,
        );
        assert!(matches!(pick, Pick::Hex { .. }), "{pick:?}");

        // Коробка далеко в стороне (x 0..1 против луча на x = 3): пол побеждает.
        let far = ObjectCandidate {
            id: 2,
            low: [0.1, 5.6, 0.0],
            high: [0.9, 6.4, 2.0],
            mesh_distance: None,
        };
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[far],
            TEST_MAX_DISTANCE,
        );
        assert!(matches!(pick, Pick::Hex { .. }), "{pick:?}");
    }

    #[test]
    fn a_nearer_body_beats_a_named_object_and_both_beat_the_ground() {
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(12.0, -4.0, 1.0);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        // Тело ближе объекта: побеждает тело (kind 3).
        let bodies = [BodyCandidate {
            id: 3,
            base: [12.0, -2.0, 0.0],
            lying: false,
            posed: None,
            mesh: None,
        }];
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &bodies,
            &[console_object(7)],
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.body(), Some(3), "{pick:?}");

        // Без тела побеждает объект: фронт ближе пола за ним.
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[console_object(7)],
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.named(), Some(7), "{pick:?}");
    }

    #[test]
    fn ray_vs_aabb_covers_hit_miss_inside_and_parallel() {
        let low = [0.0, 0.0, 0.0];
        let high = [2.0, 2.0, 2.0];
        // Во фронт.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(1.0, -5.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            Some(5.0)
        );
        // Мимо.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(5.0, -5.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            None
        );
        // Изнутри — попадание при `t = 0`.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(1.0, 1.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            Some(0.0)
        );
        // Параллельно грани мимо коробки.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(5.0, 1.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            None
        );
        // Слегка наклонный луч, то же пересечение в своих единицах.
        let hit = ray_vs_aabb(
            Vec3::new(1.0, -5.0, 1.0),
            Vec3::new(0.0, 1.0, 0.1),
            low,
            high,
        )
        .expect("наклонный луч попадает");
        assert!((hit - 5.0).abs() < 0.1, "{hit}");
    }

    #[test]
    fn a_horizontal_hit_high_above_the_floor_is_skipped_as_an_overhang() {
        // Навес-мост: горизонтальная плита `z 5..6` над полом `z=0` (гекс `(2,2)` сетки 6x6).
        let deck = vec![
            [[0.0, 0.0, 6.0], [4.0, 4.0, 6.0], [4.0, 0.0, 6.0]],
            [[0.0, 0.0, 6.0], [0.0, 4.0, 6.0], [4.0, 4.0, 6.0]],
        ];
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(
            grid.hexes[grid.index(2, 2).unwrap()].center[0],
            grid.hexes[grid.index(2, 2).unwrap()].center[1],
            30.0,
        );
        let down = Vec3::new(0.0, 0.0, -1.0);
        // `geometry_hit` проскальзывает под плиту; на этом луче под ней пола нет — `None`, а не «плита».
        let deck_only = crate::logic::world_trace::WorldTrace::build(deck.clone());
        assert_eq!(geometry_hit(origin, down, &deck_only, &grid, 100.0), None);
        // ...а пол под плитой ловится.
        let floor = vec![
            [[-10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [10.0, -10.0, 0.0]],
            [[-10.0, -10.0, 0.0], [-10.0, 10.0, 0.0], [10.0, 10.0, 0.0]],
        ];
        let both = crate::logic::world_trace::WorldTrace::build(
            deck.into_iter()
                .chain(floor)
                .collect::<Vec<[[f32; 3]; 3]>>(),
        );
        let (distance, hex) =
            geometry_hit(origin, down, &both, &grid, 100.0).expect("пол под мостом ловится");
        assert_eq!(hex, grid.index(2, 2).unwrap());
        assert!((distance - 30.0).abs() < 0.1, "пол на z=0: {distance}");
    }

    /// `geometry_hit`: точка вне сетки (геометрия вне тактической зоны) — `None`, исход «попал, но
    /// гекса нет», которого марш дать не может.
    #[test]
    fn geometry_hit_is_none_when_the_hit_points_xy_falls_off_the_grid() {
        let grid = flat_grid(3, 3, 0.0);
        // Стена далеко за границами сетки 3x3.
        let far_wall = vec![
            [[50.0, -1.0, 0.0], [50.0, 1.0, 0.0], [50.0, 1.0, 5.0]],
            [[50.0, -1.0, 0.0], [50.0, 1.0, 5.0], [50.0, -1.0, 5.0]],
        ];
        let trace = crate::logic::world_trace::WorldTrace::build(far_wall);
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, 0.0);
        assert_eq!(geometry_hit(origin, direction, &trace, &grid, 100.0), None);
    }

    /// `sub_4AF770` — обе стороны треугольника: луч с лица и с изнанки находит одну дистанцию; мимо, вдоль плоскости и позади — нет.
    #[test]
    fn ray_vs_triangle_is_two_sided_and_forward_only() {
        let triangle = [
            Vec3::new(0.0, -1.0, -1.0),
            Vec3::new(0.0, 1.0, -1.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        let front = ray_vs_triangle(Vec3::new(-3.0, 0.0, 0.0), Vec3::X, &triangle);
        let back = ray_vs_triangle(Vec3::new(3.0, 0.0, 0.0), -Vec3::X, &triangle);
        assert!((front.unwrap() - 3.0).abs() < 1e-5, "{front:?}");
        assert!((back.unwrap() - 3.0).abs() < 1e-5, "{back:?}");
        assert_eq!(
            ray_vs_triangle(Vec3::new(-3.0, 2.0, 0.0), Vec3::X, &triangle),
            None
        );
        assert_eq!(
            ray_vs_triangle(Vec3::new(3.0, 0.0, 0.0), Vec3::X, &triangle),
            None
        );
        assert_eq!(
            ray_vs_triangle(Vec3::new(0.0, -3.0, 0.0), Vec3::Y, &triangle),
            None
        );
    }

    /// Тело с мешем позы ловит луч ТОЛЬКО треугольниками: луч в 0.3 от плоской фигуры проходит внутри старого цилиндра 0.5, но мимо меша.
    #[test]
    fn a_body_with_a_posed_mesh_is_hit_by_its_triangles_not_by_the_cylinder() {
        // Плоская «фигура» 0.4 шириной (по y) в плоскости x = 5, рост 1.8.
        let mesh: std::sync::Arc<[[Vec3; 3]]> = vec![
            [
                Vec3::new(5.0, -0.2, 0.0),
                Vec3::new(5.0, 0.2, 0.0),
                Vec3::new(5.0, 0.2, 1.8),
            ],
            [
                Vec3::new(5.0, -0.2, 0.0),
                Vec3::new(5.0, 0.2, 1.8),
                Vec3::new(5.0, -0.2, 1.8),
            ],
        ]
        .into();
        let body = BodyCandidate {
            id: 1,
            base: [5.0, 0.0, 0.0],
            lying: false,
            posed: Some(([5.0, -0.2, 0.0], [5.0, 0.2, 1.8])),
            mesh: Some(mesh),
        };
        let through = body_ray_distance(&body, Vec3::new(0.0, 0.0, 1.0), Vec3::X);
        assert!((through.unwrap() - 5.0).abs() < 1e-5, "{through:?}");
        let beside = Vec3::new(0.0, 0.3, 1.0);
        assert_eq!(body_ray_distance(&body, beside, Vec3::X), None);
        let cylinder = BodyCandidate {
            mesh: None,
            posed: None,
            ..body
        };
        assert!(
            body_ray_distance(&cylinder, beside, Vec3::X).is_some(),
            "контроль: цилиндр 0.5 этот луч ловил"
        );
    }
}
