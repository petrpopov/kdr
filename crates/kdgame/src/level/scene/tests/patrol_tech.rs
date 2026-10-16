//! Паук `patroltech` на настоящей cityhall. Жалоба владельца 2026-10-16 (лог 2026-10-15 23-55-22): пауки не сходили с места весь бой, а паук, в которого Динара стреляла с 3.5 клетки, ни разу не ответил.

use super::*;

fn spiders(scene: &GameScene) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(_, p)| p.sys_name == "cyber_spider" && p.health.is_some())
        .map(|(i, _)| i)
        .collect()
}

/// Волна оригинала пропускает клетки, занятые САМИМ ходящим ({ДИЗ sub_55AC80}: `occupant != *(this+1)`); паук (`small`) занимает семь клеток, и волна, считавшая шесть боковых занятыми, не выпускала его из центра: «мне некуда ходить» на каждом ходу.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_spider_finds_a_patrol_point_outside_its_own_footprint() {
    install_triggerless_campaign();
    let mut scene = real_level("cityhall");
    scene.world.combat.current = true;
    let spiders = spiders(&scene);
    assert!(!spiders.is_empty(), "на cityhall есть пауки");
    for spider in spiders {
        assert_eq!(
            scene.body(spider).footprint_rings,
            1,
            "паук — `small`, семь клеток"
        );
        let point = scene
            .ai_patrol_draw(spider)
            .unwrap_or_else(|| panic!("паук #{spider}: нет ни одной достижимой клетки"));
        assert!(
            scene.ai_patrol_path(spider, point).is_some(),
            "паук #{spider}: маршрут к точке {point}"
        );
    }
}

/// Стрелок за спиной паука в четырёх клетках, вне его конуса 60°: «в меня стреляли - будем преследовать» ({ПСК sub_5A9A70}). Прежде паук за весь ход не делал ничего — ни шага, ни поворота, ни выстрела.
/// Погоня идёт к случайной достижимой клетке диска радиуса 3 вокруг клетки стрелка ([`ai_node::PURSUIT_SCATTER_SHOT_AT`]); случайная нога патруля туда не обязана, поэтому прогон на нескольких зёрнах генератора: прогулка, случайно севшая рядом, не пройдёт все.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_spider_shot_from_behind_closes_in_on_the_shooter() {
    for seed in 1..=4 {
        let (close, fired) = spider_shot_from_behind(seed);
        assert!(
            fired || close <= 3.6,
            "зерно {seed}: паук, в которого попали со спины, не пошёл к стрелку ({close:.1} от него) и не выстрелил"
        );
    }
}

/// Один ход врагов после попадания в паука со спины: (плоское расстояние паука до стрелка, стрелял ли паук).
fn spider_shot_from_behind(seed: u32) -> (f32, bool) {
    install_triggerless_campaign();
    let mut scene = real_h_house()
        .arrive_at_named_level("cityhall", None)
        .expect("cityhall поставляется");
    install_triggerless_campaign();
    scene.world.rng = crate::logic::rng::Lehmer::new(seed);
    let spider = spiders(&scene)[0];
    let player = scene
        .bodies()
        .find(|(_, p)| turn::side_of_team(&p.team) == Some(turn::Side::Player) && !p.is_vehicle)
        .map(|(i, _)| i)
        .expect("отряд на карте");
    let at = scene.body(spider).position;
    let occupancy = scene.occupancy_by_hex();
    let hex = scene
        .world
        .grid
        .as_ref()
        .expect("сетка")
        .hexes
        .iter()
        .enumerate()
        .filter(|(i, h)| (3.5..=4.5).contains(&planar(h.center, at)) && occupancy[*i].is_none())
        .map(|(i, _)| i)
        .next()
        .expect("свободная клетка в четырёх от паука");
    assert!(scene.debug_teleport_body(player, hex));
    // Цель не должна умереть от остальных врагов раньше, чем дойдёт очередь паука.
    scene.body_mut(player).health = Some(crate::logic::health::Health {
        current: 99_999,
        max: 99_999,
    });
    let toward = scene
        .ai_facing_to_hex(spider, hex)
        .expect("курс на клетку")
        .to_degrees();
    scene.body_mut(spider).facing_degrees = toward + 180.0;
    assert_eq!(
        scene.ai_target_for(spider),
        None,
        "стрелок за спиной, вне конуса"
    );
    let impact = scene.body(spider).position;
    scene.note_shot_landed(player, impact, Some(spider));
    scene.world.combat.current = true;
    let ammo_before = scene.debug_machine_ammo(spider);

    // Ближе всего за ход: после погони (точка у стрелка) машина, не увидевшая его, сдаёт погоню в патруль и тем же ходом может уйти дальше ({ПСК sub_5AA330}: «никого не догналa - будем патрулировать»).
    let shooter_at = scene.body(player).position;
    let mut closest = planar(scene.body(spider).position, shooter_at);
    play_one_enemy_round_watching(&mut scene, |scene| {
        if let Some(body) = scene.try_body(spider) {
            closest = closest.min(planar(body.position, shooter_at));
        }
    });
    (closest, scene.debug_machine_ammo(spider) != ammo_before)
}

fn planar(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Отыграть ход стороны ИИ кольцом: игрок сдаёт ход, сцена тикает, пока ход не вернётся к игроку; `watch` смотрит сцену после каждого кадра.
fn play_one_enemy_round_watching(scene: &mut GameScene, mut watch: impl FnMut(&GameScene)) {
    scene.debug_end_turn();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    let mut frames = 0;
    while scene.current_turn_side() != Some(turn::Side::Player) {
        scene.tick(frame, &mut ctx);
        watch(scene);
        frames += 1;
        assert!(frames < 20000, "кольцо не вернулось к игроку");
    }
}

/// Танк `rocket_tank_police` (`patroltech`, `large`) на cityhall фазы 3 ({ДАН Spawn/cityhall.txt, ai.txt `pt_p patroltech police`}). Жалоба владельца 2026-10-16: в бою танк после выстрела подъезжал к цели.
/// У оригинала цель в дальности держит машину на своей клетке (компаратор WalkingTech), а отказ фабрики `sub_5B7360` на втором выстреле (ОД 70 − 45 = 25 < 45) ставит фазу `3` {ДИЗ 0x5A9876 → 0x5A9926}: выстрел и ни одной клетки пути.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_rocket_tank_with_a_target_in_range_fires_and_stays_put() {
    install_triggerless_campaign();
    let mut h_house = real_h_house();
    crate::logic::campaign::with(|campaign| campaign.set_phase(3));
    let mut scene = h_house
        .arrive_at_named_level("cityhall", None)
        .expect("cityhall поставляется");
    install_triggerless_campaign();
    let tank = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "rocket_tank_police" && p.health.is_some())
        .map(|(i, _)| i)
        .expect("на cityhall фазы 3 стоит ракетный танк");
    let player = scene
        .bodies()
        .find(|(_, p)| turn::side_of_team(&p.team) == Some(turn::Side::Player) && !p.is_vehicle)
        .map(|(i, _)| i)
        .expect("отряд на карте");
    // Цель в ~10 от танка, в его конусе и на чистой линии: перебор свободных клеток, пока танк её не увидит.
    let at = scene.body(tank).position;
    let occupancy = scene.occupancy_by_hex();
    let candidates: Vec<usize> = scene
        .world
        .grid
        .as_ref()
        .expect("сетка")
        .hexes
        .iter()
        .enumerate()
        .filter(|(i, h)| (9.0..=11.0).contains(&planar(h.center, at)) && occupancy[*i].is_none())
        .map(|(i, _)| i)
        .collect();
    // Курс танка не трогаем: он хранится не только в `facing_degrees`, и подправленный здесь не доходит до зрения стороны в начале хода.
    let seen = candidates.into_iter().find(|&hex| {
        scene.debug_teleport_body(player, hex) && scene.ai_target_for(tank) == Some(player)
    });
    assert!(seen.is_some(), "нет клетки в ~10, которую танк видит");
    scene.body_mut(player).health = Some(crate::logic::health::Health {
        current: 99_999,
        max: 99_999,
    });
    scene.world.combat.current = true;
    let start = scene.body(tank).position;
    let ammo_before = scene.debug_machine_ammo(tank);

    let mut drift = 0.0f32;
    play_one_enemy_round_watching(&mut scene, |scene| {
        if let Some(body) = scene.try_body(tank) {
            drift = drift.max(planar(body.position, start));
        }
    });

    assert_ne!(
        scene.debug_machine_ammo(tank),
        ammo_before,
        "танк выстрелил по видимой цели"
    );
    assert!(
        drift < 0.01,
        "танк сдвинулся на {drift:.2}: после выстрела машина сдаёт ход, а не подъезжает"
    );
}

/// Жалоба владельца 2026-10-16 (лог 18-05-07): ракетный танк въезжал между ограждениями cityhall (клетки 2637/2710/2781/2854), где его корпус в 19 клеток налезал на `big_block_03`/`strlamp_08`. У оригинала шаг машины проверяет ПОЛОСУ корпуса — ребро каждой клетки переднего края и соседа за ним (`sub_55AD30` → `sub_55C8F0` → `sub_55C3F0`, {ДИЗ 0x55C443 `cmp …, 50h; jge`}), поэтому корпус в сплошную клетку не въезжает вовсе.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_rocket_tank_wave_never_puts_its_hull_onto_a_solid_cell() {
    install_triggerless_campaign();
    let mut h_house = real_h_house();
    crate::logic::campaign::with(|campaign| campaign.set_phase(3));
    let mut scene = h_house
        .arrive_at_named_level("cityhall", None)
        .expect("cityhall поставляется");
    install_triggerless_campaign();
    let tank = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "rocket_tank_police" && p.health.is_some())
        .map(|(i, _)| i)
        .expect("на cityhall фазы 3 стоит ракетный танк");
    assert_eq!(
        scene.body(tank).footprint_rings,
        2,
        "танк large — 19 клеток"
    );
    // Клетка, с которой танк в логе поехал к ограждениям (44.0, 55.4).
    assert!(scene.debug_teleport_body(tank, 3320));
    let grid = scene.world.grid.clone().expect("сетка");
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_for_mover(tank);
    // Волна с живыми телами карты и та же волна по пустой карте (тела cityhall плотно обступают танк, пустая проверяет геометрию по всей улице).
    let crowded = scene.walker_pass_field(tank, sealed, 3320, &occupancy);
    let empty = crate::logic::path::PassField::compute_hull(sealed, 3320, 2, |_| None);
    for (name, field) in [("с телами", &crowded), ("пустая", &empty)] {
        for hex in [2710, 2781, 2854] {
            assert_eq!(
                field.distance(hex),
                None,
                "волна {name}: корпус танка на клетке {hex} налез бы на бетонный блок/фонарь"
            );
        }
        for hex in field.reachable(u32::MAX) {
            let (x, y) = grid.coords(hex).expect("клетка в сетке");
            for (cx, cy) in crate::logic::hex::footprint(x, y, 2) {
                let Some(cell) = grid.index(cx, cy) else {
                    continue;
                };
                assert!(
                    !crate::logic::hex::hex_is_solid(&sealed.hexes[cell]),
                    "волна {name} поставила центр танка на {hex}, а корпус накрыл сплошную клетку {cell}"
                );
            }
        }
    }
    let reached = empty.reachable(u32::MAX).count();
    assert!(
        reached > 100,
        "танк вообще ездит: {reached} клеток в пустой волне"
    );
}
