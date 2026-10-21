//! Трасса ЛИНИИ ОГНЯ и ПУЛИ: статика без объектов плюс объектный проход по живым матрицам.

use crate::level::scene::*;
use crate::logic::world_trace::{Hit, RayCast};

/// Какие объекты пропускает объектный проход — маска запроса оригинала против флагов объекта.
/// {ДИЗ 0x433C54..0x433C7A} (`sub_433BC0`, тот же код у `sub_433960` `0x4339F4..0x433A17`): флаги объекта `ghost` → `0x0A`, `transparent` → `|= 0x81`; объект пропускается, если его флаги не ноль И пересекаются с маской запроса. Ключи `ghost yes`/`transparent yes` пишет `sub_42B440` (биты 0 и 1 слова флагов) {ПСК}.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::level::scene) enum ObjectMask {
    /// Курсор (`GameScene::update_cursor_pick`): {ДИЗ 0x520999..0x5209CA} `sub_5208F0` переводит маску трассера курсора `0x67` в маску объектов: бит `0x40` даёт `8` (бит `0x01` — `4` лишь при условии, `0x10`/`0x80` сняты) ⇒ пропускаются `ghost` (`0x0A & 8`), а `transparent` (`0x81`) луч ловит. {ДАН} `plaza_1` ВЗ: конусы света прожекторов `object04` (`ghost yes`, материал `volum_light`) висят над торцом моста — без пропуска курсор упирался в них: ни тело, ни гекс под конусом не выбирались, Ctrl-выстрел и бросок гранаты целились в точку на конусе.
    Cursor,
    /// Линия огня: {ДИЗ 0x5B958A} `sub_5B9540` кладёт в запрос `0x82` — пропускаются и `ghost` (`0x0A & 0x82`), и `transparent` (`0x81 & 0x82`): стекло, помеченное прозрачным, выстрел не запрещает.
    LineOfFire,
    /// Пуля и граната: {ДИЗ 0x5209AF..0x5209CA} `sub_5208F0` с битом `0x80` записи даёт маску `2` — пропускаются только `ghost`; прозрачное стекло пулю ловит.
    Projectile,
}

/// Составная трасса выстрела. {ДИЗ sub_5BDB10 → sub_5B9540 → sub_521180} линия огня идёт тем же запросом, что и видимость: статичное октодерево уровня (объектов, в том числе створок дверей, в нём нет, {ДИЗ sub_427D40}) и объектный проход по ЖИВОЙ матрице детали. Порт раньше трассировал выстрел по [`LevelData::world_trace`], где створки лежат статично в проёме, — открытая дверь резала линию огня так же, как закрытая. Лежит в полях сцены, не в `&GameScene`: выстрелу нужен `&mut self.world.rng` одновременно.
/// Тот же состав у трассы пули ({ДИЗ sub_5208F0}: октодерево `vt+56`, затем объектный проход `sub_433960`) — со своей маской ([`ObjectMask::Projectile`]).
pub(in crate::level::scene) struct FireTrace<'a> {
    statics: &'a WorldTrace,
    parts: &'a [AnimatedPart],
    door_traces: &'a [Box<[WorldTrace]>],
    doors: &'a doors::Doors,
    objects: &'a objects::LevelObjects,
    mask: ObjectMask,
    clock_seconds: f32,
}

impl<'a> FireTrace<'a> {
    /// Проход курсора (`GameScene::update_cursor_pick`, [`ObjectMask::Cursor`]).
    pub(in crate::level::scene) fn new(
        level: &'a LevelData,
        objects: &'a WorldObjects,
        clock_seconds: f32,
    ) -> Self {
        Self::with_mask(level, objects, clock_seconds, ObjectMask::Cursor)
    }

    /// Линия огня ([`ObjectMask::LineOfFire`]).
    pub(in crate::level::scene) fn for_shot(
        level: &'a LevelData,
        objects: &'a WorldObjects,
        clock_seconds: f32,
    ) -> Self {
        Self::with_mask(level, objects, clock_seconds, ObjectMask::LineOfFire)
    }

    /// Трасса пули и полёта гранаты ([`ObjectMask::Projectile`]).
    pub(in crate::level::scene) fn for_projectile(
        level: &'a LevelData,
        objects: &'a WorldObjects,
        clock_seconds: f32,
    ) -> Self {
        Self::with_mask(level, objects, clock_seconds, ObjectMask::Projectile)
    }

    fn with_mask(
        level: &'a LevelData,
        objects: &'a WorldObjects,
        clock_seconds: f32,
        mask: ObjectMask,
    ) -> Self {
        Self {
            statics: &level.fire_world_trace,
            parts: &objects.anim_parts,
            door_traces: &level.door_vision,
            doors: &objects.doors,
            objects: &objects.level,
            mask,
            clock_seconds,
        }
    }

    /// Пропускает ли объектный проход деталь `part`.
    /// Разрушенный объект пропускается всегда, кроме прохода курсора: {ПСК sub_427D40} трасса объекта начинается с `if (*(this+2216) && *(*(this+2216)+400)) return 0` — байт `+400` и есть флаг разрушения ([`crate::logic::objects::LevelObjects::is_destroyed`]); порт же держит грани объекта в слепке загрузки, и без этой проверки разрушенный блок продолжал ловить ракеты невидимым (cityhall, `big_block_12`, 2026-10-16).
    fn skips(&self, part: &AnimatedPart) -> bool {
        let Some(object) = self.objects.get(part.placement) else {
            return false;
        };
        if self.mask == ObjectMask::Cursor {
            return object.ghost;
        }
        self.objects.is_destroyed(&object.name)
            || object.ghost
            || (self.mask == ObjectMask::LineOfFire && object.transparent)
    }
}

impl RayCast for FireTrace<'_> {
    fn has_no_geometry(&self) -> bool {
        self.statics.is_empty() && self.door_traces.iter().all(|traces| traces.is_empty())
    }

    fn cast_ray(&self, origin: [f32; 3], direction: [f32; 3], max_distance: f32) -> Option<Hit> {
        let mut best = self.statics.cast(origin, direction, max_distance);
        let origin_world = glam::Vec3::from(origin);
        let direction_world = glam::Vec3::from(direction);
        for (part, traces) in self.parts.iter().zip(self.door_traces.iter()) {
            if self.skips(part) {
                continue;
            }
            let phase = match self.doors.get(&part.name) {
                Some(door) if door.forced => continue,
                Some(door) => door.phase_at(self.clock_seconds),
                None => 0.0,
            };
            let sampled = part.tracks.sample_matrix(phase * part.tracks.duration());
            for (trace, (_, local)) in traces.iter().zip(&part.draws) {
                let world = engine_matrix3_to_glam(mat_mul(&sampled, local));
                let inverse = world.inverse();
                let local_origin = inverse.transform_point3(origin_world);
                let local_direction = inverse.transform_vector3(direction_world);
                // Параметр луча в единицах `direction` вызывающего сохраняется при ЛЮБОЙ аффинной матрице: направление переводится как вектор, не нормируется.
                let Some(hit) = trace.cast(
                    local_origin.to_array(),
                    local_direction.to_array(),
                    max_distance,
                ) else {
                    continue;
                };
                if best.is_none_or(|known| hit.distance < known.distance) {
                    let point = origin_world + direction_world * hit.distance;
                    // Нормаль считается в сыром кадре меша: в мир — обратной транспонированной (аффинная матрица створки).
                    let normal = inverse
                        .transpose()
                        .transform_vector3(glam::Vec3::from(hit.normal))
                        .normalize_or_zero();
                    best = Some(Hit {
                        point: point.to_array(),
                        normal: normal.to_array(),
                        ..hit
                    });
                }
            }
        }
        best
    }
}
