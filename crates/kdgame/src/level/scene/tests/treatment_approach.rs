//! Тесты сцены: лечение другого бойца — сначала подход к пациенту, потом лечение (`TreatmentManager`, `sub_56AE20`).

use super::*;

/// Лекарь h_house с аптечкой (заряд 24, эффект 6) под курсором быстрого доступа.
fn healer_with_a_full_kit(scene: &mut GameScene) -> usize {
    let healer = a_body_with_a_gappy_storage(scene);
    scene.body_mut(healer).fast_access = true;
    scene.body_mut(healer).fast_access_slot = Some(26);
    carried::set_medikit_charge(&mut scene.body_mut(healer).inventory, 26, 24);
    scene.body_mut(healer).current_mp = Some(1_000);
    healer
}

/// Раненый пациент, до которого волна лекаря считает ровно `hops` шагов: готовое тело уровня (не лекарь) переставляется в подходящую клетку; `None`, если рядом такой не нашлось.
fn wounded_patient_at(scene: &mut GameScene, healer: usize, hops: u32) -> Option<usize> {
    let from = scene.body(healer).hex;
    let patient = scene
        .body_numbers()
        .find(|number| *number != healer && scene.body(*number).health.is_some())?;
    // По возрастанию номерного расстояния: гекс-сосед лежит в соседней строке, то есть в одной-двух ширинах карты.
    let mut candidates: Vec<usize> = (from.saturating_sub(1_500)..from + 1_500)
        .filter(|hex| *hex != from)
        .collect();
    candidates.sort_by_key(|hex| hex.abs_diff(from));
    for hex in candidates {
        if !scene.debug_teleport_body(patient, hex) {
            continue;
        }
        let cost = scene.blocker_toward(from, patient).map(|entry| entry.cost);
        if cost == Some(hops) {
            let mut health = scene.body(patient).health?;
            health.current = (health.max / 2).max(1);
            scene.body_mut(patient).health = Some(health);
            return Some(patient);
        }
    }
    None
}

fn calm(scene: &mut GameScene) {
    scene.debug_pin_combat_mode(Some(false));
    // Полиция h_house открывается по дороге и обрывает подход; механика подхода — предмет проверки, не она.
    scene.debug_set_relation(
        alignment::PLAYER_FACTION,
        "police",
        alignment::Relation::Neutral,
    );
}

/// Боец в трёх гексах: лечение НЕ мгновенное — сначала ходьба до соседней клетки, потом ОЗ растут. `sub_56DA70` (не вплотную) → `sub_5683A0` (ходьба) → `sub_568050` (`sub_52E540`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_patient_three_hexes_away_is_walked_up_to_before_the_treatment() {
    let mut scene = real_h_house();
    calm(&mut scene);
    let healer = healer_with_a_full_kit(&mut scene);
    let patient = wounded_patient_at(&mut scene, healer, 3).expect("рядом есть клетка в 3 шага");
    let before = scene.body(patient).health.unwrap().current;
    let start = scene.body(healer).hex;

    assert!(scene.treat_order(healer, patient), "клик съеден");
    assert_eq!(
        scene.body(patient).health.unwrap().current,
        before,
        "в момент клика лечения ещё нет: идёт подход"
    );
    assert!(
        scene.approaches.treatment.is_some(),
        "лечение ждёт прибытия"
    );

    let tick = Duration::from_millis(16);
    for _ in 0..4_000 {
        if scene.approaches.treatment.is_none() {
            break;
        }
        scene.debug_advance_movement(tick);
    }
    assert_ne!(scene.body(healer).hex, start, "лекарь дошёл до пациента");
    assert!(
        scene.body(patient).health.unwrap().current > before,
        "по прибытии слот 2 вылечил пациента"
    );
}

/// Пациент вплотную лечится сразу, без ходьбы (`cost == 1`, слот 4 отвечает «подход не нужен»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_adjacent_patient_is_treated_at_once() {
    let mut scene = real_h_house();
    calm(&mut scene);
    let healer = healer_with_a_full_kit(&mut scene);
    let patient = wounded_patient_at(&mut scene, healer, 1).expect("рядом есть соседняя клетка");
    let before = scene.body(patient).health.unwrap().current;
    assert!(scene.treat_order(healer, patient));
    assert!(scene.approaches.treatment.is_none(), "ходьбы нет");
    assert!(scene.body(patient).health.unwrap().current > before);
}

/// Недостижимая цель: в бою с одним очком хода дальний пациент вне досягаемости — отказ `gf_out_of_rng`, ни ходьбы, ни лечения, ни траты заряда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unreachable_patient_is_refused_with_out_of_range() {
    let mut scene = real_h_house();
    let healer = healer_with_a_full_kit(&mut scene);
    let patient = wounded_patient_at(&mut scene, healer, 6).expect("рядом есть клетка в 6 шагов");
    scene.debug_pin_combat_mode(Some(true));
    scene.body_mut(healer).current_mp = Some(1);
    let before = scene.body(patient).health.unwrap().current;
    let start = scene.body(healer).hex;

    assert!(!scene.treat_order(healer, patient));
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.level.strings.get("gf_out_of_rng"))
    );
    assert!(scene.approaches.treatment.is_none());
    assert_eq!(scene.body(healer).hex, start);
    assert_eq!(scene.body(patient).health.unwrap().current, before);
}

/// Целого не лечат: `aiu_not_ill` с именем пациента, заряд цел.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_healthy_patient_is_refused_with_not_ill() {
    let mut scene = real_h_house();
    calm(&mut scene);
    let healer = healer_with_a_full_kit(&mut scene);
    let patient = wounded_patient_at(&mut scene, healer, 1).expect("рядом есть соседняя клетка");
    let mut health = scene.body(patient).health.unwrap();
    health.current = health.max;
    scene.body_mut(patient).health = Some(health);
    assert!(!scene.treat_order(healer, patient));
    let name = {
        let body = scene.body(patient);
        if body.display_name.trim().is_empty() {
            body.sys_name.clone()
        } else {
            body.display_name.clone()
        }
    };
    assert_eq!(
        scene.debug_messages().last().cloned(),
        Some(str_res::format1(
            scene.level.strings.get("aiu_not_ill"),
            &name
        ))
    );
}
