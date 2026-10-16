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
        assert_eq!(scene.body(spider).footprint_rings, 1, "паук — `small`, семь клеток");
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
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_spider_shot_from_behind_does_not_stand_idle() {
    install_triggerless_campaign();
    let mut scene = real_h_house()
        .arrive_at_named_level("cityhall", None)
        .expect("cityhall поставляется");
    install_triggerless_campaign();
    let spider = spiders(&scene)[0];
    let player = scene
        .bodies()
        .find(|(_, p)| turn::side_of_team(&p.team) == Some(turn::Side::Player) && !p.is_vehicle)
        .map(|(i, _)| i)
        .expect("отряд на карте");
    let at = scene.body(spider).position;
    let planar = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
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
    assert_eq!(scene.ai_target_for(spider), None, "стрелок за спиной, вне конуса");
    let impact = scene.body(spider).position;
    scene.note_shot_landed(player, impact, Some(spider));
    scene.world.combat.current = true;
    let ammo_before = scene.debug_machine_ammo(spider);
    let hex_before = scene.body(spider).hex;

    play_one_enemy_round(&mut scene);

    let moved = scene.body(spider).hex != hex_before;
    let fired = scene.debug_machine_ammo(spider) != ammo_before;
    assert!(
        moved || fired,
        "паук, в которого попали со спины, ни шагнул, ни выстрелил"
    );
}

/// Отыграть ход стороны ИИ кольцом: игрок сдаёт ход, сцена тикает, пока ход не вернётся к игроку.
fn play_one_enemy_round(scene: &mut GameScene) {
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
        frames += 1;
        assert!(frames < 20000, "кольцо не вернулось к игроку");
    }
}
