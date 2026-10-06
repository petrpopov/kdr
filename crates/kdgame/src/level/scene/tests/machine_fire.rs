//! Тесты сцены: выстрел техники — трассер из строки `tech.txt`, шанс попадания машины, клипы.

use super::*;

/// Первая пара «машина — тело», на которой подсказка выстрела отвечает (линия открыта, ОД хватает): `(стрелок, цель, вероятность, дистанция)`.
fn priced_pair(scene: &mut GameScene, tech: &str) -> Option<(usize, usize, i32, f32)> {
    let machines: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| p.sys_name == tech && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    let targets: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| !p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    for &machine in &machines {
        scene.body_mut(machine).current_mp = Some(500);
        for &target in &targets {
            if let Ok(probe) = scene.price_shot(machine, target) {
                return Some((machine, target, probe.accuracy_percent, probe.distance));
            }
        }
    }
    None
}

/// 2: вероятность попадания машины — колонка `accuracy` её строки `tech.txt` ({ПСК sub_5B7360}: `sub_52E700(entity, sub_515D10(stats))`, `stats+80`), а не формула человека с конусом `0` оружия, дававшим 100% на любой дальности.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_hits_with_its_own_tech_accuracy_not_a_hundred_percent() {
    for (tech, level, expected) in [
        ("cyber_spider", "cityhall", 60),
        ("patrol_drone", "redhot", 80),
    ] {
        let mut scene = real_level(level);
        let (machine, _, percent, distance) = priced_pair(&mut scene, tech)
            .unwrap_or_else(|| panic!("{tech} на {level} видит хоть одну цель"));
        assert_eq!(
            percent, expected,
            "{tech} на {distance:.1} единицах: точность машины — колонка accuracy, не 100"
        );
        // Электричество снимает канал точности и у машины ({ПСК sub_526B50}).
        scene.body_mut(machine).stun.accuracy_loss = 15;
        let (_, _, drained, _) = priced_pair(&mut scene, tech).expect("пара осталась");
        assert_eq!(
            drained,
            expected - 15,
            "{tech}: канал точности машины тоже падает"
        );
    }
}

/// Точность машины не зависит от дальности: у оригинала её нет в формуле машины ({ПСК sub_5B7360}).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_accuracy_does_not_fall_with_distance() {
    let mut scene = real_level("cityhall");
    let machines: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| p.sys_name == "cyber_spider" && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    let targets: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| !p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    for &machine in &machines {
        scene.body_mut(machine).current_mp = Some(500);
        for &target in &targets {
            if let Ok(probe) = scene.price_shot(machine, target) {
                seen.insert(probe.accuracy_percent);
            }
        }
    }
    assert_eq!(seen.len(), 1, "у всех дальностей одна точность: {seen:?}");
    assert!(!seen.contains(&100), "машина не бьёт без промаха: {seen:?}");
}

/// 1: трассер машины — колонка `trace_effect` её строки `tech.txt` (`trace_lightning` у дрона, `trace_fat_orange` у паука); без неё выстрел техники шёл без видимого луча.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_shot_carries_the_tracer_of_its_tech_row() {
    for (tech, level, tracer) in [
        ("patrol_drone", "redhot", "trace_lightning"),
        ("cyber_spider", "cityhall", "trace_fat_orange"),
    ] {
        let mut scene = real_level(level);
        let (machine, target, _, _) = priced_pair(&mut scene, tech).expect("пара");
        assert!(scene.fire_between(machine, target), "{tech} начал выстрел");
        let queued = scene
            .inflight
            .shot
            .as_ref()
            .map(|shot| shot.trace_effect.clone())
            .expect("выстрел поставлен");
        assert_eq!(queued, tracer, "{tech}");
    }
}
