//! Тесты сцены: шок, электричество, строка «Повреждение», клипы стрельбы техники.

use super::*;
use crate::logic::damage::{self, DamageSlot, HitZone, Resistances};
use crate::logic::items::DamageType;

fn slot(amount: i32, damage_type: DamageType) -> DamageSlot {
    DamageSlot {
        amount,
        damage_type,
    }
}

/// Пуля с готовым блоком урона: тот же путь, которым пули приходят к телу (`apply_bullet_damage`).
fn bullet_with(slots: [DamageSlot; 3], resistances: Resistances) -> attack::BulletResolved {
    attack::BulletResolved {
        roll: None,
        accuracy_percent: 100,
        distance: 1.0,
        hit: true,
        zone: Some(HitZone::Body),
        damage: Some(damage::apply_block(
            slots,
            None,
            HitZone::Body,
            false,
            0.0,
            0.0,
            resistances,
        )),
        reaction: None,
    }
}

/// Тело `people` с очками хода и точностью: мишень для шока.
fn a_body_with_move_points(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.current_mp.is_some()
                && placement.movement.is_some()
                && placement.accuracy.is_some()
                && placement.health.is_some()
        })
        .map(|(index, _)| index)
        .expect("a level body with move points")
}

/// 5/23: шок не трогает HP, но снимает очки хода цели в бою и кладёт перенос штрафа на следующий ход.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_shock_hit_takes_move_points_and_carries_a_penalty() {
    let mut scene = real_h_house();
    let target = a_body_with_move_points(&scene);
    scene.world.combat.current = true;
    scene.body_mut(target).resistances = Resistances::default();
    scene.body_mut(target).current_mp = Some(40);
    scene.body_mut(target).mp_correction = 0;
    let health = scene.body(target).health.expect("health");

    let bullet = bullet_with(
        [
            slot(0, DamageType::None),
            slot(30, DamageType::Shock),
            slot(0, DamageType::None),
        ],
        Resistances::default(),
    );
    let (after, died) = scene.apply_bullet_damage(target, health, &bullet);

    assert_eq!(after.current, health.current, "shock never reaches HP");
    assert!(!died);
    assert_eq!(
        scene.body(target).current_mp,
        Some(10),
        "40 - 30 move points"
    );
    assert_eq!(
        scene.body(target).mp_correction,
        30,
        "the whole carried penalty is taken off the next turn's refill"
    );
    // Остаток переносится на два следующих хода: 2/3 и 1/3.
    assert_eq!(scene.body(target).stun.mp_tail, [20, 10]);
}

/// Вне боя очки не списываются (`sub_518DF0` за боевым сторожем), перенос штрафа копится всё равно.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_shock_outside_combat_keeps_the_balance_but_still_carries() {
    let mut scene = real_h_house();
    let target = a_body_with_move_points(&scene);
    scene.world.combat.current = false;
    scene.body_mut(target).resistances = Resistances::default();
    scene.body_mut(target).current_mp = Some(40);
    scene.body_mut(target).mp_correction = 0;
    let health = scene.body(target).health.expect("health");
    let bullet = bullet_with(
        [
            slot(0, DamageType::None),
            slot(9, DamageType::Shock),
            slot(0, DamageType::None),
        ],
        Resistances::default(),
    );
    scene.apply_bullet_damage(target, health, &bullet);
    assert_eq!(scene.body(target).current_mp, Some(40));
    assert_eq!(scene.body(target).mp_correction, 9);
}

/// 5/23: электричество снимает канал точности цели, HP не трогает.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn an_electric_hit_drains_accuracy_not_health() {
    let mut scene = real_h_house();
    let target = a_body_with_move_points(&scene);
    scene.world.combat.current = true;
    scene.body_mut(target).resistances = Resistances::default();
    scene.body_mut(target).accuracy = Some(60.0);
    scene.body_mut(target).accuracy_bonus = 0;
    scene.body_mut(target).run_accuracy_debt = 0;
    scene.body_mut(target).stun = Default::default();
    let health = scene.body(target).health.expect("health");
    let bullet = bullet_with(
        [
            slot(0, DamageType::None),
            slot(25, DamageType::Electric),
            slot(0, DamageType::None),
        ],
        Resistances::default(),
    );
    let (after, _) = scene.apply_bullet_damage(target, health, &bullet);
    assert_eq!(after.current, health.current);
    assert_eq!(scene.body(target).effective_accuracy(), 35.0);
}

/// 36: строка `aiu_entity_damaged` — для любого тела, цифры по слотам с коротким названием вида, одинаковые виды складываются.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_hit_posts_the_damage_line_with_every_kind() {
    let mut scene = real_h_house();
    let target = a_body_with_move_points(&scene);
    scene.world.combat.current = true;
    scene.body_mut(target).resistances = Resistances::default();
    let name = {
        let placement = scene.body(target);
        if placement.display_name.trim().is_empty() {
            placement.sys_name.clone()
        } else {
            placement.display_name.clone()
        }
    };
    let health = scene.body(target).health.expect("health");
    let bullet = bullet_with(
        [
            slot(5, DamageType::Strike),
            slot(20, DamageType::Shock),
            slot(0, DamageType::None),
        ],
        Resistances::default(),
    );
    let before = scene.debug_messages().len();
    scene.apply_bullet_damage(target, health, &bullet);
    let lines = &scene.debug_messages()[before..];
    let short = |key: &str| scene.level.strings.get(key).to_owned();
    let list = format!(" 5({}) 20({})", short("dt_st"), short("dt_sh"));
    let want =
        crate::data::str_res::format2(scene.level.strings.get("aiu_entity_damaged"), &name, &list);
    assert!(lines.contains(&want), "expected {want:?} among {lines:?}");
}

/// 36 для техники: дрон теряет HP, и лента получает строку с его именем.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_hit_posts_the_damage_line_too() {
    let mut scene = real_level("china_town");
    let drone = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "patrol_drone" && placement.health.is_some())
        .map(|(index, _)| index)
        .expect("china_town has patrol drones");
    let name = {
        let placement = scene.body(drone);
        if placement.display_name.trim().is_empty() {
            placement.sys_name.clone()
        } else {
            placement.display_name.clone()
        }
    };
    let health = scene.body(drone).health.expect("health");
    let bullet = bullet_with(
        [
            slot(3, DamageType::Strike),
            slot(0, DamageType::None),
            slot(0, DamageType::None),
        ],
        Resistances::default(),
    );
    let before = scene.debug_messages().len();
    scene.apply_bullet_damage(drone, health, &bullet);
    let lines = &scene.debug_messages()[before..];
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with(&format!("{name}: "))),
        "{lines:?}"
    );
}

/// 34/51: ячейки техники живут в слепке загрузки, и длина клипа выстрела у дрона больше нуля. Иначе очередь выстрела (поднять ствол, отдача, возврат) проигрывалась за один кадр.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_drone_has_a_shoot_clip_with_a_length() {
    let scene = real_level("china_town");
    let drone = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "patrol_drone")
        .map(|(index, _)| index)
        .expect("china_town has patrol drones");
    assert!(
        scene.debug_action_clip_count(drone, Action::Shoot) > 0,
        "vehicle.txt `drone` names drone_shoot"
    );
    assert!(scene.debug_action_clip_count(drone, Action::ShootRecoil) > 0);
    assert!(scene.anim_seconds(drone, Action::Shoot) > 0.0);
    assert!(scene.anim_seconds(drone, Action::ShootRecoil) > 0.0);
}

/// Перенос штрафа шока живёт три хода: 30, затем 20, затем 10 очков снимается с залитого баланса, потом ноль (`sub_5147A0` + `sub_51FED0`).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_carried_shock_penalty_is_taken_off_three_refills() {
    let mut scene = real_h_house();
    let target = a_body_with_move_points(&scene);
    scene.world.combat.current = true;
    scene.body_mut(target).resistances = Resistances::default();
    scene.body_mut(target).mp_correction = 0;
    scene.body_mut(target).stun = Default::default();
    let health = scene.body(target).health.expect("health");
    let bullet = bullet_with(
        [
            slot(0, DamageType::None),
            slot(30, DamageType::Shock),
            slot(0, DamageType::None),
        ],
        Resistances::default(),
    );
    scene.apply_bullet_damage(target, health, &bullet);
    let side = turn::side_of_team(&scene.body(target).team).expect("body has a side");
    let refill = scene
        .body(target)
        .movement
        .as_ref()
        .expect("movement")
        .turn_start_mp;

    let mut seen = Vec::new();
    for _ in 0..4 {
        scene.begin_side_turn(side);
        seen.push(scene.body(target).current_mp.expect("mp"));
    }
    let expect: Vec<i32> = [30, 20, 10, 0]
        .iter()
        .map(|penalty| (refill - penalty).max(0))
        .collect();
    assert_eq!(seen, expect);
}

/// Электричество возвращается по третям: после трёх ходов канал точности снова полный.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn drained_accuracy_comes_back_over_the_following_turns() {
    let mut scene = real_h_house();
    let target = a_body_with_move_points(&scene);
    scene.world.combat.current = true;
    scene.body_mut(target).resistances = Resistances::default();
    scene.body_mut(target).accuracy = Some(60.0);
    scene.body_mut(target).accuracy_bonus = 0;
    scene.body_mut(target).run_accuracy_debt = 0;
    scene.body_mut(target).stun = Default::default();
    let health = scene.body(target).health.expect("health");
    let bullet = bullet_with(
        [
            slot(0, DamageType::None),
            slot(24, DamageType::Electric),
            slot(0, DamageType::None),
        ],
        Resistances::default(),
    );
    scene.apply_bullet_damage(target, health, &bullet);
    assert_eq!(scene.body(target).effective_accuracy(), 36.0);
    let side = turn::side_of_team(&scene.body(target).team).expect("body has a side");

    let mut seen = Vec::new();
    for _ in 0..5 {
        scene.begin_side_turn(side);
        seen.push(scene.body(target).effective_accuracy() as i32);
    }
    assert_eq!(seen, vec![36, 44, 52, 60, 60]);
}
