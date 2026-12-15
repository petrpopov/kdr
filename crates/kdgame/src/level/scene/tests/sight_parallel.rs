//! Пакетная видимость: параллельный расчёт лучей даёт тот же ответ, что последовательный и прежний ленивый ([`GameScene::visible_targets`]); замер времени (`KDR_SIGHT_BENCH=1`).

use super::*;
use crate::level::scene::tactical::SightMode;
use std::time::Instant;

/// Карты для сверки: сток «Власти Закона» (`KDR_STOCK_DIR`) и ремастер (`KDR_GAME_DIR`/`KDR_REMASTER_DIR`); чего нет — пропускается.
const STOCK_LEVELS: &[&str] = &["to_mars01", "m_ship", "pd_5floor"];
const GAME_LEVELS: &[&str] = &["china_town", "h_house", "plaza_1"];

fn load_available() -> Vec<(&'static str, GameScene)> {
    let mut out = Vec::new();
    for (installation, base, levels) in [
        ("ВЗ", crate::testkit::stock_dir(), STOCK_LEVELS),
        (
            "КДР",
            crate::testkit::try_game_dir().or_else(kdr_test_paths::game_dir),
            GAME_LEVELS,
        ),
    ] {
        let Some(base) = base.filter(|p| p.is_dir()) else {
            crate::testkit::skip::no_data(format!("{installation}: {levels:?}"));
            continue;
        };
        let assets = Rc::new(crate::data::vfs::Assets::new(base));
        let files = assets.logical_names_under("maps");
        for &name in levels {
            let path = format!("maps/{name}.mllev");
            if files.binary_search(&path).is_err() {
                crate::testkit::skip::no_data(format!("{installation}: {path}"));
                continue;
            }
            let scene = GameScene::load(Rc::clone(&assets), name).unwrap_or_else(|e| {
                panic!("{installation}: {path} присутствует, но не загружается: {e}")
            });
            out.push((name, scene));
        }
    }
    out
}

/// Все тела карты как наблюдатели.
fn all_observers(scene: &GameScene) -> Vec<usize> {
    scene.bodies().map(|(index, _)| index).collect()
}

/// Эталон до пакетирования: два образца живого тела, дверные детали в текущей позе
/// читаются заново на КАЖДЫЙ открытый статикой луч, без sight_doors и снимка.
fn reference_targets(
    scene: &GameScene,
    i: usize,
    keep: impl Fn(usize) -> bool,
) -> Option<Vec<usize>> {
    use crate::logic::vision;
    let who = scene.sight_observer(i)?;
    Some(
        scene
            .bodies()
            .filter(|(j, _)| i != *j && keep(*j))
            .filter_map(|(j, p)| {
                let pose = scene.live_pose(j).expect("цель из реестра");
                let crouched = p.stance.is_crouching();
                let seen = if who.scanner_xray && p.section != Section::Vehicles {
                    vision::body_in_cone(&who.spectator, pose.position, crouched)
                } else {
                    vision::body_visible_occluders(
                        &who.spectator,
                        who.observer_eye,
                        pose.position,
                        crouched,
                        who.grid,
                        who.from_hex,
                        pose.hex,
                        Some(scene.vision_world_trace()),
                        &mut |from, to| scene.door_vision_occluded(from, to),
                    )
                };
                seen.then_some(j)
            })
            .collect(),
    )
}

#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn parallel_sight_matches_sequential_and_lazy() {
    let levels = load_available();
    assert!(
        !levels.is_empty(),
        "ни одной карты из {STOCK_LEVELS:?} / {GAME_LEVELS:?}"
    );
    let mut pairs_seen = 0usize;
    for (name, scene) in &levels {
        let observers = all_observers(scene);
        for hostile_only in [false, true] {
            let keep = |observer: usize, other: usize| {
                !hostile_only || scene.hostile_between(observer, other)
            };
            let reference: Vec<_> = observers
                .iter()
                .map(|&i| reference_targets(scene, i, |j| keep(i, j)))
                .collect();
            let lazy: Vec<Option<Vec<usize>>> = observers
                .iter()
                .map(|&observer| {
                    scene
                        .visible_targets(observer, |other| keep(observer, other))
                        .map(Iterator::collect)
                })
                .collect();
            assert_eq!(lazy, reference, "{name}: lazy, hostile_only={hostile_only}");
            for mode in [SightMode::Sequential, SightMode::Parallel, SightMode::Auto] {
                let batch = scene.visible_bodies_batch(&observers, keep, mode);
                assert_eq!(
                    batch, lazy,
                    "{name}: режим {mode:?}, hostile_only={hostile_only}"
                );
            }
            pairs_seen += lazy.iter().flatten().map(Vec::len).sum::<usize>();
        }
    }
    assert!(pairs_seen > 0, "ни одной видимой пары: сверка пустая");
    eprintln!("сверено видимых пар: {pairs_seen}, карт: {}", levels.len());
}

/// Больше лучей в неизменяемом запросе не должно означать больше поисков дверей.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn sight_door_lookups_bounded_by_parts() {
    let mut verified = 0;
    for (name, scene) in load_available() {
        let observers = all_observers(&scene);
        let parts = scene.objects.anim_parts.len();
        if parts == 0 {
            continue;
        }
        for mode in [SightMode::Sequential, SightMode::Parallel] {
            crate::logic::doors::GET_CALLS.set(0);
            let seen = scene.visible_bodies_batch(&observers, |_, _| true, mode);
            let calls = crate::logic::doors::GET_CALLS.get();
            if calls > 0 && seen.iter().flatten().map(Vec::len).sum::<usize>() > 1 {
                verified += 1;
            }
            assert!(
                calls <= parts,
                "{name}/{mode:?}: {calls} поисков на {parts} деталей"
            );
        }
        for observer in observers {
            crate::logic::doors::GET_CALLS.set(0);
            let _count = scene
                .visible_targets(observer, |_| true)
                .map(Iterator::count);
            let calls = crate::logic::doors::GET_CALLS.get();
            assert!(
                calls <= parts,
                "наблюдатель {observer}: {calls} поисков на {parts} деталей"
            );
        }
    }
    assert!(verified > 0, "ни одной непустой проверки");
}

/// Одна общая цель восьми запросов в одном пакете: позы наблюдателей плюс ОДНА поза цели.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn sight_target_pose_once_after_keep() {
    use crate::level::scene::tactical::LIVE_POSE_CALLS;
    let scene = load_available()
        .into_iter()
        .map(|(_, scene)| scene)
        .find(|scene| {
            scene.bodies().count() > 1
                && scene
                    .bodies()
                    .any(|(i, _)| scene.sight_observer(i).is_some())
        })
        .expect("нужны наблюдатель и цель");
    let observer = scene
        .bodies()
        .map(|(i, _)| i)
        .find(|&i| scene.sight_observer(i).is_some())
        .unwrap();
    let target = scene
        .bodies()
        .map(|(i, _)| i)
        .find(|&i| i != observer)
        .unwrap();
    for keep in [false, true] {
        LIVE_POSE_CALLS.set(0);
        let batch = scene.visible_bodies_batch(
            &[observer; 8],
            |_, i| keep && i == target,
            SightMode::Sequential,
        );
        assert!(batch.iter().all(Option::is_some));
        assert_eq!(LIVE_POSE_CALLS.get(), 8 + usize::from(keep), "keep={keep}");
    }
}

/// Два последовательных запроса на движущейся сцене не могут делить старый снимок.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn sight_order_matches_during_walk_and_door_change() {
    let mut scene = real_h_house();
    let walker = start_a_long_watched_walk(&mut scene).expect("достижимый маршрут");
    let observers = all_observers(&scene);
    let door = scene
        .objects
        .anim_parts
        .iter()
        .find(|p| scene.objects.doors.get(&p.name).is_some_and(|d| !d.forced))
        .expect("анимированная дверь")
        .name
        .clone();
    for change in [false, true] {
        if change {
            scene.debug_advance_movement(std::time::Duration::from_millis(100));
            assert!(scene.movement.active.iter().any(|a| a.index == walker));
            assert!(scene
                .objects
                .doors
                .force_open(&door, scene.world.grid.as_mut().unwrap()));
        }
        let lazy: Vec<_> = observers
            .iter()
            .map(|&i| {
                scene
                    .visible_targets(i, |_| true)
                    .map(Iterator::collect::<Vec<_>>)
            })
            .collect();
        let reference: Vec<_> = observers
            .iter()
            .map(|&i| reference_targets(&scene, i, |_| true))
            .collect();
        assert_eq!(lazy, reference);
        for mode in [SightMode::Sequential, SightMode::Parallel] {
            assert_eq!(
                scene.visible_bodies_batch(&observers, |_, _| true, mode),
                lazy
            );
        }
    }
}

/// Реальный луч в полотно door05; коротким отрезком вокруг точки пересечения
/// исключаем пол/потолок, которые иначе закрыли бы вертикальный луч статикой.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn forcing_a_real_leaf_changes_the_same_ray_in_reference_and_batch() {
    let mut scene = real_h_house();
    let (low, high) = scene
        .objects
        .level
        .by_name("door05")
        .find_map(|o| o.box_aabb())
        .unwrap();
    let rays: Vec<_> = (0..24)
        .flat_map(|x| (0..24).map(move |y| (x, y)))
        .filter_map(|(x, y)| {
            let x = low[0] - 1.0 + (high[0] - low[0] + 2.0) * x as f32 / 23.0;
            let y = low[1] - 1.0 + (high[1] - low[1] + 2.0) * y as f32 / 23.0;
            let top = high[2] + 3.0;
            let d = scene.door_mesh_distance(
                "door05",
                [x, y, top],
                [0., 0., -1.],
                top - low[2] + 3.,
            )?;
            let ray = ([x, y, top - d + 0.03], [x, y, top - d - 0.03]);
            (!scene.vision_world_trace().occluded(ray.0, ray.1)
                && scene.door_vision_occluded(ray.0, ray.1))
            .then_some(ray)
        })
        .collect();
    assert!(
        rays.len() > 1,
        "нет проверяемых открытых статикой лучей сквозь door05"
    );
    for forced in [false, true] {
        if forced {
            assert!(scene
                .objects
                .doors
                .force_open("door05", scene.world.grid.as_mut().unwrap()));
        }
        let visible: Vec<_> = rays
            .iter()
            .map(|&(a, b)| !scene.door_vision_occluded(a, b))
            .collect();
        assert_eq!(
            visible.iter().any(|&v| v),
            forced,
            "выбитая дверь должна открыть хотя бы один ранее закрытый луч"
        );
        for parallel in [false, true] {
            assert_eq!(scene.test_trace_sight_rays(&rays, parallel), visible);
        }
    }
}

/// Разделяем отбор и трассу; один и тот же бюджет лучей набираем разным числом наблюдателей.
#[test]
#[ignore = "замер: KDR_SIGHT_BENCH=1, --ignored --nocapture"]
fn sight_batch_timing() {
    use crate::level::scene::tactical::SIGHT_TIMING;
    if std::env::var_os("KDR_SIGHT_BENCH").is_none() {
        return;
    }
    let levels = load_available();
    assert!(!levels.is_empty());
    eprintln!("sight-bench: {} карт", levels.len());
    for (name, scene) in levels {
        for fanout in [1, 4] {
            let targets: std::collections::BTreeMap<_, _> = scene
                .bodies()
                .filter_map(|(i, _)| {
                    let who = scene.sight_observer(i)?;
                    if who.scanner_xray || scene.vision_world_trace().is_empty() {
                        return None;
                    }
                    let targets: Vec<_> = scene
                        .bodies()
                        .filter(|(j, p)| {
                            i != *j
                                && crate::logic::vision::body_in_cone(
                                    &who.spectator,
                                    scene.live_pose(*j).unwrap().position,
                                    p.stance.is_crouching(),
                                )
                        })
                        .take(fanout)
                        .map(|(j, _)| j)
                        .collect();
                    (targets.len() == fanout).then_some((i, targets))
                })
                .collect();
            if targets.is_empty() {
                continue;
            }
            for n in [1, 8, 16, 24, 48, 96] {
                if n % fanout != 0 {
                    continue;
                }
                let observers: Vec<_> = targets.keys().copied().cycle().take(n / fanout).collect();
                for mode in [SightMode::Sequential, SightMode::Parallel] {
                    let mut samples = Vec::new();
                    for _ in 0..9 {
                        SIGHT_TIMING.set(Some(Default::default()));
                        let _ = std::hint::black_box(scene.visible_bodies_batch(
                            &observers,
                            |i, j| targets[&i].contains(&j),
                            mode,
                        ));
                        let (jobs, prep, trace) = SIGHT_TIMING.take().unwrap();
                        assert_eq!(jobs, n);
                        samples.push((prep.as_micros(), trace.as_micros()));
                    }
                    let mut prep: Vec<_> = samples.iter().map(|s| s.0).collect();
                    let mut trace: Vec<_> = samples.iter().map(|s| s.1).collect();
                    prep.sort_unstable();
                    trace.sort_unstable();
                    eprintln!(
                        "sight-bench {name} jobs={n} observers={} {mode:?} prep_us={} trace_us={}",
                        observers.len(),
                        prep[4],
                        trace[4]
                    );
                }
            }
        }
    }
}

/// Замер (профиль dev, числа сравнивать между собой): `KDR_SIGHT_BENCH=1 … -- --ignored --nocapture`.
#[test]
#[ignore = "замер: KDR_SIGHT_BENCH=1, --ignored --nocapture"]
fn sight_timing() {
    if std::env::var_os("KDR_SIGHT_BENCH").is_none() {
        return;
    }
    for (name, mut scene) in load_available() {
        let observers = all_observers(&scene);
        let t = Instant::now();
        let rounds = 5;
        for _ in 0..rounds {
            scene.observe_squad_sight();
        }
        let squad = t.elapsed() / rounds;
        let enemies: Vec<usize> = scene
            .bodies()
            .filter(|(_, p)| turn::side_of_team(&p.team) == Some(turn::Side::Enemy))
            .map(|(i, _)| i)
            .collect();
        let t = Instant::now();
        for &body in &enemies {
            let _ = scene.sense(body);
        }
        let sense = t.elapsed();
        let t = Instant::now();
        let _ = scene.visible_bodies_batch(&observers, |_, _| true, SightMode::Sequential);
        let all_seq = t.elapsed();
        let t = Instant::now();
        let _ = scene.visible_bodies_batch(&observers, |_, _| true, SightMode::Parallel);
        let all_par = t.elapsed();
        eprintln!(
            "{name}: тел {}, врагов {}; видимость отряда/кадр {squad:?}; sense всех врагов {sense:?}; все пары послед. {all_seq:?}, паралл. {all_par:?}",
            observers.len(),
            enemies.len()
        );
    }
}

/// Замер хода ИИ без сюжета (`-autoturn -notriggers`): кадры по 50 мс, суммарное и худшее время кадра.
#[test]
#[ignore = "замер: KDR_SIGHT_BENCH=1, --ignored --nocapture"]
fn ai_turn_timing() {
    if std::env::var_os("KDR_SIGHT_BENCH").is_none() {
        return;
    }
    let Some(base) = crate::testkit::stock_dir().filter(|base| base.is_dir()) else {
        return;
    };
    let assets = Rc::new(crate::data::vfs::Assets::new(base));
    // Шрифт тестового контекста разбирается при первом кадре процесса (~15 мс): к ходу ИИ не относится, в замер не идёт.
    let _ = crate::testkit::text();
    let only = std::env::var("KDR_BENCH_MAP").ok();
    for name in ["to_mars01", "m_ship"] {
        if only.as_deref().is_some_and(|only| only != name) {
            continue;
        }
        let Ok(mut scene) = GameScene::load(Rc::clone(&assets), name) else {
            continue;
        };
        crate::testkit::quiet_after_load();
        scene.turn.autoturn = true;
        let frames: usize = std::env::var("KDR_BENCH_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1500);
        let mut times = Vec::with_capacity(frames);
        let mut spikes: Vec<(std::time::Duration, usize)> = Vec::new();
        let start = Instant::now();
        for _ in 0..frames {
            let t = Instant::now();
            crate::testkit::tick(&mut scene, crate::testkit::DT);
            times.push(t.elapsed());
            spikes.push((t.elapsed(), times.len() - 1));
        }
        spikes.sort_unstable_by(|a, b| b.cmp(a));
        println!(
            "{name}: пики (время, кадр): {:?}",
            &spikes[..spikes.len().min(8)]
        );
        let total = start.elapsed();
        if let Ok(cache) = scene.world.wave_cache.lock() {
            println!(
                "{name}: кеш волн: попаданий {}, промахов {}",
                cache.hits, cache.misses
            );
        }
        let mean = total / u32::try_from(frames.max(1)).unwrap_or(1);
        times.sort_unstable();
        let worst = times.last().copied().unwrap_or_default();
        let p99 = times.get(frames * 99 / 100).copied().unwrap_or_default();
        println!(
            "{name}: {frames} кадров хода ИИ: всего {total:?}, средний {mean:?}, p99 {p99:?}, худший кадр {worst:?}"
        );
    }
}
