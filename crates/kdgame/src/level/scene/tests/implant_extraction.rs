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

/// Вне боя штраф вынутого импланта спадает по времени: ступень каждые [`crate::logic::implant_fade::PEACE_STEP_SECONDS`] игровых секунд (ходов вне боя может не быть, и штраф висел бы до следующего боя).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn outside_combat_the_penalty_fades_with_time() {
    use crate::logic::implants::EffectChannel;
    let mut scene = real_h_house();
    quiet_after_load();
    let body = squad_body(&scene);
    scene.debug_pin_combat_mode(Some(false));
    scene
        .body_mut(body)
        .implant_fades
        .push(crate::logic::implant_fade::ImplantFade {
            channel: EffectChannel::Strength,
            amount: 9,
            stage: 0,
        });
    let step = crate::logic::implant_fade::PEACE_STEP_SECONDS;
    scene.advance_implant_fades_in_peace(step * 0.5);
    assert_eq!(scene.body(body).implant_fades[0].stage, 0, "полшага — рано");
    scene.advance_implant_fades_in_peace(step * 0.6);
    assert_eq!(scene.body(body).implant_fades[0].stage, 1, "шаг набрался");
    for _ in 0..3 {
        scene.advance_implant_fades_in_peace(step);
    }
    assert!(
        scene.body(body).implant_fades.is_empty(),
        "через четыре шага штрафа нет"
    );

    // В бою время штраф не двигает — только ходы.
    scene
        .body_mut(body)
        .implant_fades
        .push(crate::logic::implant_fade::ImplantFade {
            channel: EffectChannel::Strength,
            amount: 9,
            stage: 0,
        });
    scene.debug_pin_combat_mode(Some(true));
    scene.advance_implant_fades_in_peace(step * 5.0);
    assert_eq!(scene.body(body).implant_fades[0].stage, 0);
}

/// Правила владельца 2026-10-19 для установленного импланта, с галкой «извлечение имплантов» и без:
/// имплант встаёт только в пустое гнездо — сброс на установленный не делает НИЧЕГО (ни обмена, ни
/// извлечения, ни вопроса), предмет остаётся на курсоре; левый клик пустым курсором без галки тоже
/// ничего не делает, с галкой — спрашивает «удалить имплант?». Раньше сброс поверх установленного
/// при галке молча уничтожал старый имплант: владелец промахнулся вторым терморегулятором БиКа.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_installed_implant_is_never_replaced_and_is_extracted_only_by_its_own_click() {
    use crate::logic::death::Group;
    let mut scene = real_h_house();
    quiet_after_load();
    crate::core::yolo::set_thread_override(Some(true));
    let body = scene.world.selected.expect("h_house стартует с бойцом");
    let slot = scene
        .body_mut(body)
        .inventory
        .insert(
            Group::Implants,
            carried::Carried::Implant("ir_filter".into()),
        )
        .expect("гнездо импланта свободно");
    scene.ensure_inventory_slot_table();
    let layout = scene.inventory_layout().expect("раскладка листа");
    let (group, rect) = layout
        .groups
        .iter()
        .enumerate()
        .find_map(|(index, view)| {
            view.items
                .iter()
                .find(|item| item.inventory_slot == slot)
                .map(|item| (index, item.rect))
        })
        .expect("установленный имплант виден на листе");
    let [left, top, right, bottom] = rect;
    let at = ((left + right) / 2, (top + bottom) / 2);
    let held = crate::logic::slot_drag::Held {
        item: carried::Carried::Implant("ir_filter".into()),
        from_group: group,
        from_slot: usize::MAX,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };
    let installed = |scene: &GameScene| {
        matches!(
            scene.body(body).inventory.slot(slot),
            Some(carried::Carried::Implant(_))
        )
    };

    for extraction in [false, true] {
        crate::core::yolo_gear::set_implant_extraction_override(Some(extraction));
        // Сброс другого импланта на установленный: ничего не происходит.
        scene.inventory.held = Some(held.clone());
        scene.click_inventory_slot(at.0, at.1);
        assert!(
            scene.questions.implant.is_none(),
            "галка {extraction}: вопроса нет"
        );
        assert_eq!(
            scene.inventory.held.as_ref(),
            Some(&held),
            "галка {extraction}: имплант на курсоре"
        );
        assert!(
            installed(&scene),
            "галка {extraction}: установленный на месте"
        );
        assert!(
            scene.body(body).implant_fades.is_empty(),
            "галка {extraction}: штрафа нет"
        );
        scene.inventory.held = None;
    }

    // Левый клик пустым курсором без галки: ничего.
    crate::core::yolo_gear::set_implant_extraction_override(Some(false));
    scene.click_inventory_slot(at.0, at.1);
    assert!(scene.questions.implant.is_none());
    assert!(scene.inventory.held.is_none());
    assert!(installed(&scene));

    // С галкой: вопрос; «нет» оставляет имплант.
    crate::core::yolo_gear::set_implant_extraction_override(Some(true));
    scene.click_inventory_slot(at.0, at.1);
    assert!(
        scene.questions.implant.is_some(),
        "клик по импланту с галкой спрашивает"
    );
    let _ = scene.pump_implant_question(&key_event(KeyCode::KeyN, true));
    assert!(scene.questions.implant.is_none());
    assert!(installed(&scene), "«нет» — имплант на месте");
    // «да» — вынут.
    scene.click_inventory_slot(at.0, at.1);
    let _ = scene.pump_implant_question(&key_event(KeyCode::KeyY, true));
    assert!(!installed(&scene), "«да» — гнездо пусто");
    assert!(
        scene.inventory.held.is_none(),
        "вынутый уничтожен, не на курсоре"
    );

    crate::core::yolo_gear::set_implant_extraction_override(None);
    crate::core::yolo::set_thread_override(None);
}
