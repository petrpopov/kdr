//! Трасса ЛИНИИ ОГНЯ: статика без створок плюс живые двери.

use crate::level::scene::*;
use crate::logic::world_trace::{Hit, RayCast};

/// Составная трасса выстрела. {ДИЗ sub_5BDB10 → sub_5B9540 → sub_521180} линия огня идёт тем же запросом, что и видимость: статичное октодерево уровня (створок дверей в нём нет, {ДИЗ sub_427D40}) и объектный проход по ЖИВОЙ матрице створки. Порт раньше трассировал выстрел по [`LevelData::world_trace`], где створки лежат статично в проёме, — открытая дверь резала линию огня так же, как закрытая. Лежит в полях сцены, не в `&GameScene`: выстрелу нужен `&mut self.world.rng` одновременно.
pub(in crate::level::scene) struct FireTrace<'a> {
    statics: &'a WorldTrace,
    parts: &'a [AnimatedPart],
    door_traces: &'a [Box<[WorldTrace]>],
    doors: &'a doors::Doors,
    clock_seconds: f32,
}

impl<'a> FireTrace<'a> {
    pub(in crate::level::scene) fn new(
        level: &'a LevelData,
        objects: &'a WorldObjects,
        clock_seconds: f32,
    ) -> Self {
        Self {
            statics: &level.fire_world_trace,
            parts: &objects.anim_parts,
            door_traces: &level.door_vision,
            doors: &objects.doors,
            clock_seconds,
        }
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
