//! Тесты сцены: взрыв по живым телам — объём тела и строка ленты «Повреждение».

use super::*;

/// Живое тело с пулом ОЗ (жертва) и другое такое же («метатель»).
fn blast_victim_and_thrower(scene: &mut GameScene) -> (usize, usize) {
    let living: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.health.is_some())
        .map(|(number, _)| number)
        .collect();
    let victim = *living.first().expect("на карте есть живое тело");
    let thrower = *living.get(1).expect("на карте есть второе живое тело");
    scene.body_mut(victim).health = Some(crate::logic::health::Health::full(500));
    (victim, thrower)
}

/// Взрыв меряет расстояние до ОБЪЁМА тела, не до точки ног (`sub_401760`, `0x4017F0..0x401887`): тело в 4.3 от точки при радиусе 4 достаёт краем объёма (радиус 0.5) и получает остаток затухания, а не ноль.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_blast_reaches_a_body_by_its_volume_not_by_its_feet() {
    let mut scene = real_level("h_sandbox");
    let (victim, thrower) = blast_victim_and_thrower(&mut scene);
    let feet = scene.body(victim).position;
    let before = scene.body(victim).health.map_or(0, |health| health.current);
    scene.debug_detonate_blast(
        thrower,
        [feet[0] + 4.3, feet[1], feet[2] + 0.5],
        4.0,
        [(1, 100.0), (0, 0.0), (0, 0.0)],
    );
    let after = scene.body(victim).health.map_or(0, |health| health.current);
    assert!(
        after < before,
        "край объёма тела внутри радиуса: ноги в 4.3, объём в 3.8 ({before} -> {after})"
    );
}

/// Урон взрывом попадает в ленту строкой «Имя: Повреждение N(вид)», как у пули (`sub_5299B0`): виды по записям, одинаковые сложены, нули отсеяны.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn blast_damage_is_announced_in_the_feed_like_a_bullets() {
    let mut scene = real_level("h_sandbox");
    let (victim, thrower) = blast_victim_and_thrower(&mut scene);
    let feet = scene.body(victim).position;
    let placement = scene.body(victim);
    let name = if placement.display_name.trim().is_empty() {
        placement.sys_name.clone()
    } else {
        placement.display_name.clone()
    };
    let strike = scene.level.strings.get("dt_st").to_owned();
    let want = crate::data::str_res::format2(
        scene.level.strings.get("aiu_entity_damaged"),
        &name,
        &format!(" 30({strike})"),
    );
    scene.debug_clear_messages();
    // Вплотную: затухания нет, запись доходит целиком.
    scene.debug_detonate_blast(
        thrower,
        [feet[0], feet[1], feet[2] + 0.5],
        4.0,
        [(1, 30.0), (0, 0.0), (0, 0.0)],
    );
    assert!(
        scene.debug_messages().contains(&want),
        "в ленте нет «{want}»: {:?}",
        scene.debug_messages()
    );
}

/// Шоковая граната (`police_shock_grenade`: `0 none` + `15 shock`) — не «ничего»: ОЗ целы, очки хода жертвы падают на 15, в ленте «Имя: Повреждение 15(ш)» (визитор `sub_584D60` → `sub_5844B0` case 2, как у шоковой пули). Живой лог владельца: `hp 32 -> 32`, лента пуста.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shock_grenade_stuns_and_is_announced() {
    let mut scene = real_level("h_sandbox");
    let (victim, thrower) = blast_victim_and_thrower(&mut scene);
    scene.debug_pin_combat_mode(Some(true));
    scene.world.combat.current = true;
    scene.body_mut(victim).current_mp = Some(60);
    scene.body_mut(victim).resistances.shock = 0;
    let feet = scene.body(victim).position;
    let placement = scene.body(victim);
    let name = if placement.display_name.trim().is_empty() {
        placement.sys_name.clone()
    } else {
        placement.display_name.clone()
    };
    let shock = scene.level.strings.get("dt_sh").to_owned();
    let want = crate::data::str_res::format2(
        scene.level.strings.get("aiu_entity_damaged"),
        &name,
        &format!(" 15({shock})"),
    );
    let hp_before = scene.body(victim).health.map_or(0, |health| health.current);
    scene.debug_clear_messages();
    scene.debug_detonate_blast(
        thrower,
        [feet[0], feet[1], feet[2] + 0.5],
        5.0,
        [(0, 0.0), (2, 15.0), (0, 0.0)],
    );
    assert_eq!(
        scene.body(victim).health.map_or(0, |health| health.current),
        hp_before,
        "шок ОЗ не трогает"
    );
    assert!(
        scene.body(victim).current_mp.is_some_and(|mp| mp < 60),
        "шок снимает очки хода: {:?}",
        scene.body(victim).current_mp
    );
    assert!(
        scene.debug_messages().contains(&want),
        "в ленте нет «{want}»: {:?}",
        scene.debug_messages()
    );
}
