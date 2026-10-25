//! Пакетная видимость: параллельный расчёт лучей даёт тот же ответ, что последовательный и прежний ленивый ([`GameScene::visible_targets`]); замер времени (`KDR_SIGHT_BENCH=1`).

use super::*;
use crate::level::scene::tactical::SightMode;
use std::time::Instant;

/// Карты для сверки: сток «Власти Закона» (`KDR_STOCK_DIR`) и ремастер (`KDR_GAME_DIR`/`KDR_REMASTER_DIR`); чего нет — пропускается.
const STOCK_LEVELS: &[&str] = &["to_mars01", "m_ship", "pd_5floor"];
const GAME_LEVELS: &[&str] = &["h_house", "plaza_1"];

fn load_available() -> Vec<(&'static str, GameScene)> {
    let mut out = Vec::new();
    if let Some(base) = crate::testkit::stock_dir().filter(|base| base.is_dir()) {
        let assets = Rc::new(crate::data::vfs::Assets::new(base));
        for name in STOCK_LEVELS {
            if let Ok(scene) = GameScene::load(Rc::clone(&assets), name) {
                out.push((*name, scene));
            }
        }
    }
    if crate::testkit::try_game_dir().is_some() {
        for name in GAME_LEVELS {
            if let Ok(scene) = GameScene::load(crate::testkit::assets(), name) {
                out.push((*name, scene));
            }
        }
    }
    out
}

/// Все тела карты как наблюдатели.
fn all_observers(scene: &GameScene) -> Vec<usize> {
    scene.bodies().map(|(index, _)| index).collect()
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
            // Прежний путь: ленивый итератор по одному наблюдателю.
            let lazy: Vec<Option<Vec<usize>>> = observers
                .iter()
                .map(|&observer| {
                    scene
                        .visible_targets(observer, |other| keep(observer, other))
                        .map(Iterator::collect)
                })
                .collect();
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
