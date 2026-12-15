//! Пакетный расчёт видимости: пары «наблюдатель — цель» отбираются на главном потоке (фильтр `keep`, конус, живые позы), а лучи по замороженному снимку мира считаются параллельно, когда их много. Результат тот же, что у последовательного [`GameScene::visible_targets`]: порядок тел и порядок целей сохранены, лучи ничего не меняют и случайных чисел не тянут.

use super::vision::LivePose;
use crate::level::scene::*;
use rayon::prelude::*;
use std::rc::Rc;

#[cfg(test)]
thread_local! {
    pub(in crate::level::scene) static SIGHT_TIMING: std::cell::Cell<Option<(usize, std::time::Duration, std::time::Duration)>> = const { std::cell::Cell::new(None) };
}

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
pub(super) struct DoorSnapshot<'a, P> {
    parts: Vec<(&'a [WorldTrace], P)>,
}

impl<P: AsRef<[doors::PartPose]>> DoorSnapshot<'_, P> {
    /// То же, что [`GameScene::door_vision_occluded`], но без обращений к сцене.
    pub(super) fn occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        for (traces, poses) in &self.parts {
            for (trace, &(_, inverse)) in traces.iter().zip(poses.as_ref()) {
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
        #[cfg(test)]
        let began = SIGHT_TIMING.get().map(|_| std::time::Instant::now());
        // Место в обходе плотно даже при дырках в номерах реестра. Один наблюдатель
        // не повторяет ни одной цели, ему не нужен временный массив.
        let mut target_poses = Vec::new();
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
            for (slot, (other_index, target)) in self.bodies().enumerate() {
                if other_index == index || !keep(index, other_index) {
                    continue;
                }
                // ЖИВАЯ поза цели: идущая цель видна там, где она сейчас.
                let read_pose = || {
                    let pose = self.live_pose(other_index).unwrap_or(LivePose {
                        position: target.position,
                        hex: target.hex,
                        facing_degrees: target.facing_degrees,
                    });
                    (pose, target.stance.is_crouching())
                };
                let (target_pose, crouching) = if observers.len() == 1 {
                    read_pose()
                } else {
                    if slot >= target_poses.len() {
                        target_poses.resize(slot + 1, None);
                    }
                    *target_poses[slot].get_or_insert_with(read_pose)
                };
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
        #[cfg(test)]
        let prepared = began.map(|_| std::time::Instant::now());
        let seen = self.trace_sight_jobs(&jobs, parallel);
        #[cfg(test)]
        if let (Some(began), Some(prepared)) = (began, prepared) {
            SIGHT_TIMING.set(Some((jobs.len(), prepared - began, prepared.elapsed())));
        }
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

    /// Владельцы поз остаются в запросе на главном потоке, даже если его лучи считает Rayon.
    pub(super) fn sight_doors(&self) -> DoorSnapshot<'_, Rc<[doors::PartPose]>> {
        DoorSnapshot {
            parts: self
                .level
                .door_vision
                .iter()
                .zip(self.objects.anim_parts.iter())
                .enumerate()
                .filter_map(|(index, (traces, _))| {
                    let poses = part_poses(
                        &self.objects.doors,
                        &self.objects.anim_parts,
                        index,
                        self.world.clock_seconds,
                    )?;
                    Some((traces.as_ref(), poses))
                })
                .collect(),
        }
    }

    #[cfg(test)]
    pub(in crate::level::scene) fn test_trace_sight_rays(
        &self,
        rays: &[([f32; 3], [f32; 3])],
        parallel: bool,
    ) -> Vec<bool> {
        let jobs: Vec<_> = rays
            .iter()
            .map(|&(eye, point)| SightJob {
                eye,
                points: [Some(point), None],
            })
            .collect();
        self.trace_sight_jobs(&jobs, parallel)
    }

    fn trace_sight_jobs(&self, jobs: &[SightJob], parallel: bool) -> Vec<bool> {
        let trace = &self.level.vision_world_trace;
        let mut holders = None;
        let mut seen = Vec::with_capacity(jobs.len());
        // Не готовить позы для пустого пакета или если вся видимость отсечена статикой.
        // Считаем префикс лишь раз; по первому открытому лучу снимок готов и для потоков.
        for job in jobs {
            seen.push(job.points.iter().flatten().any(|&point| {
                !trace.occluded(job.eye, point)
                    && !holders
                        .get_or_insert_with(|| self.sight_doors())
                        .occluded(job.eye, point)
            }));
            if parallel && holders.is_some() {
                break;
            }
        }
        let start = seen.len();
        if start < jobs.len() {
            let holders = holders
                .as_ref()
                .expect("параллельный хвост следует за открытым лучом");
            let snapshot = DoorSnapshot {
                parts: holders
                    .parts
                    .iter()
                    .map(|(trace, poses)| (*trace, poses.as_ref()))
                    .collect(),
            };
            seen.resize(jobs.len(), false);
            seen[start..]
                .par_iter_mut()
                .zip(&jobs[start..])
                .with_min_len(4)
                .for_each(|(seen, job)| {
                    *seen = job.points.iter().flatten().any(|&point| {
                        !trace.occluded(job.eye, point) && !snapshot.occluded(job.eye, point)
                    });
                });
        }
        seen
    }
}
