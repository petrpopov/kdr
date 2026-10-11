//! Тесты сцены: YOLO «извлечение имплантов» (E9) — обездвиживание только в пошаговом режиме.

use super::*;

/// Вне боя извлечение не обездвиживает: ходов нет, и флаг держал бы бойца на месте навсегда (жалоба владельца 2026-10-11).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn outside_combat_an_extraction_does_not_freeze_the_body() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = squad_body(&scene);
    scene.debug_pin_combat_mode(Some(false));
    scene.apply_implant_extraction(body, None);
    assert!(!scene.body(body).implant_shock, "вне боя флага нет");
    assert!(!scene.implant_immobilized(body));
}

/// В бою боец обездвижен до своего следующего хода; кончился бой раньше — флаг больше не держит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_the_body_is_frozen_until_combat_ends() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = squad_body(&scene);
    scene.debug_pin_combat_mode(Some(true));
    scene.apply_implant_extraction(body, None);
    assert!(scene.implant_immobilized(body), "в бою обездвижен");
    if let Some(mp) = scene.body(body).current_mp {
        assert_eq!(mp, 0, "очки хода обнулены");
    }
    scene.debug_pin_combat_mode(Some(false));
    assert!(!scene.implant_immobilized(body), "бой кончился — ходит");
}
