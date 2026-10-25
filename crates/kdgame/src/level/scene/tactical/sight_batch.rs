//! Пакетный расчёт видимости: пары «наблюдатель — цель» отбираются на главном потоке (фильтр `keep`, конус, живые позы), а лучи по замороженному снимку мира считаются параллельно, когда их много. Результат тот же, что у последовательного [`GameScene::visible_targets`]: порядок тел и порядок целей сохранены, лучи ничего не меняют и случайных чисел не тянут.

use super::vision::LivePose;
use crate::level::scene::*;
use rayon::prelude::*;
use std::rc::Rc;

/// Сколько лучей-кандидатов должно набраться, чтобы раздача по потокам окупилась.
pub(in crate::level::scene) const PARALLEL_MIN_JOBS: usize = 24;

/// Как считать лучи пакета. Вне тестов зовётся только `Auto`: остальные режимы — страховка и сверка.
#[cfg_attr(not(test), expect(dead_code, reason = "режимы сверки зовут тесты"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum SightMode {
    /// Параллельно от [`PARALLEL_MIN_JOBS`] лучей, иначе последовательно.
    Auto,
    /// Всегда последовательно (страховка: сверка с параллельным ответом).
    Sequential,
    /// Всегда через снимок и пул потоков, сколько бы лучей ни было (для тестов).
    Parallel,
}

/// Наблюдатель запроса видимости: всё, что берётся один раз на вызов ([`GameScene::sight_observer`]).
pub(in crate::level::scene) struct SightObserver<'a> {
    pub(in crate::level::scene) grid: &'a SealedGrid,
    pub(in crate::level::scene) spectator: vision::Spectator,
    pub(in crate::level::scene) observer_eye: [f32; 3],
    pub(in crate::level::scene) from_hex: usize,
    pub(in crate::level::scene) scanner_xray: bool,
}

/// Луч-кандидат: точки цели, уже прошедшие конус (остальные на ответ не влияют: у `body_visible_occluders` конус стоит ПЕРВЫМ в `&&`).
struct SightJob {
    eye: [f32; 3],
    points: [Option<[f32; 3]>; 2],
}

/// Судьба пары до расчёта лучей.
enum Slot {
    /// Решено на главном потоке (сканер, запасной обход по сетке, цель вне конуса).
    Decided(bool),
    /// Номер в списке лучей.
    Job(usize),
}

/// Замороженные двери: створки с позами в живой фазе. Ссылки на матрицы живут в `holders`, которые не покидают главный поток.
struct DoorSnapshot<'a> {
    parts: Vec<(&'a [WorldTrace], &'a [doors::PartPose])>,
}

impl DoorSnapshot<'_> {
    /// То же, что [`GameScene::door_vision_occluded`], но без обращений к сцене.
    fn occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        for (traces, poses) in &self.parts {
            for (trace, &(_, inverse)) in traces.iter().zip(poses.iter()) {
                let local_from = inverse.transform_point3(glam::Vec3::from(from));
                let local_to = inverse.transform_point3(glam::Vec3::from(to));
                if trace.occluded(local_from.to_array(), local_to.to_array()) {
                    return true;
                }
            }
        }
        false
    }
}

impl GameScene {
    /// Видимые цели каждого наблюдателя из `observers` (в том же порядке; `None` — как у [`Self::sight_observer`]). `keep(наблюдатель, цель)` зовётся на главном потоке ДО лучей: кто читает кампанию/скрипты/настройки потока, остаётся здесь.
    #[must_use]
    pub(in crate::level::scene) fn visible_bodies_batch(
        &self,
        observers: &[usize],
        keep: impl Fn(usize, usize) -> bool,
        mode: SightMode,
    ) -> Vec<Option<Vec<usize>>> {
        let trace = &self.level.vision_world_trace;
        let use_trace = !trace.is_empty();
        let mut jobs: Vec<SightJob> = Vec::new();
        // На наблюдателя: цели в порядке обхода тел и судьба каждой.
        let mut plan: Vec<Option<Vec<(usize, Slot)>>> = Vec::with_capacity(observers.len());
        for &index in observers {
            let Some(who) = self.sight_observer(index) else {
                plan.push(None);
                continue;
            };
            let mut slots = Vec::new();
            for (other_index, target) in self.bodies() {
                if other_index == index || !keep(index, other_index) {
                    continue;
                }
                // ЖИВАЯ поза цели: идущая цель видна там, где она сейчас.
                let target_pose = self.live_pose(other_index).unwrap_or(LivePose {
                    position: target.position,
                    hex: target.hex,
                    facing_degrees: target.facing_degrees,
                });
                let crouching = target.stance.is_crouching();
                if who.scanner_xray && target.section != Section::Vehicles {
                    let seen =
                        vision::body_in_cone(&who.spectator, target_pose.position, crouching);
                    slots.push((other_index, Slot::Decided(seen)));
                    continue;
                }
                if !use_trace {
                    // Уровень без `general/basis`: запасной обход по рёбрам сетки, один раз на пару.
                    let seen = vision::body_visible_occluders(
                        &who.spectator,
                        who.observer_eye,
                        target_pose.position,
                        crouching,
                        who.grid,
                        who.from_hex,
                        target_pose.hex,
                        None,
                        &mut |_, _| false,
                    );
                    slots.push((other_index, Slot::Decided(seen)));
                    continue;
                }
                let points = vision::sample_points(target_pose.position, crouching).map(|point| {
                    who.spectator
                        .point_in_cone([point[0], point[1]])
                        .then_some(point)
                });
                if points.iter().all(Option::is_none) {
                    slots.push((other_index, Slot::Decided(false)));
                    continue;
                }
                slots.push((other_index, Slot::Job(jobs.len())));
                jobs.push(SightJob {
                    eye: who.observer_eye,
                    points,
                });
            }
            plan.push(Some(slots));
        }
        let parallel = match mode {
            SightMode::Sequential => false,
            SightMode::Parallel => true,
            SightMode::Auto => jobs.len() >= PARALLEL_MIN_JOBS,
        };
        let seen: Vec<bool> = if parallel && !jobs.is_empty() {
            self.trace_jobs_parallel(&jobs)
        } else {
            jobs.iter()
                .map(|job| {
                    job.points.iter().flatten().any(|&point| {
                        !trace.occluded(job.eye, point)
                            && !self.door_vision_occluded(job.eye, point)
                    })
                })
                .collect()
        };
        plan.into_iter()
            .map(|slots| {
                slots.map(|slots| {
                    slots
                        .into_iter()
                        .filter(|(_, slot)| match slot {
                            Slot::Decided(seen) => *seen,
                            Slot::Job(job) => seen[*job],
                        })
                        .map(|(other_index, _)| other_index)
                        .collect()
                })
            })
            .collect()
    }

    /// Лучи пакета по замороженному снимку: статичная трасса видимости и позы створок в живой фазе (считаются здесь, на главном потоке; в потоки уходят только ссылки на данные).
    fn trace_jobs_parallel(&self, jobs: &[SightJob]) -> Vec<bool> {
        let trace = &self.level.vision_world_trace;
        // Позы — `Rc` (кеш сцены), владеют ими локальные держатели; в потоки идут срезы.
        let holders: Vec<(usize, Rc<[doors::PartPose]>)> = (0..self.objects.anim_parts.len())
            .filter_map(|index| {
                part_poses(
                    &self.objects.doors,
                    &self.objects.anim_parts,
                    index,
                    self.world.clock_seconds,
                )
                .map(|poses| (index, poses))
            })
            .collect();
        let snapshot = DoorSnapshot {
            parts: holders
                .iter()
                .filter_map(|(index, poses)| {
                    Some((&**self.level.door_vision.get(*index)?, &**poses))
                })
                .collect(),
        };
        jobs.par_iter()
            .with_min_len(4)
            .map(|job| {
                job.points.iter().flatten().any(|&point| {
                    !trace.occluded(job.eye, point) && !snapshot.occluded(job.eye, point)
                })
            })
            .collect()
    }
}
