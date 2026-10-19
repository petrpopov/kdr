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

/// Новый имплант, брошенный поверх установленного при включённой галке «извлечение имплантов», спрашивает «удалить имплант?» так же, как клик по установленному. Раньше обмен молча уничтожал старый: владелец промахнулся вторым терморегулятором БиКа по первому и потерял его без вопроса. «Нет» — оба на месте (новый на курсоре), «да» — старый извлечён со штрафом, новый лёг в его гнездо.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_implant_dropped_on_an_installed_one_asks_before_destroying_it() {
    use crate::logic::death::Group;
    let mut scene = real_h_house();
    quiet_after_load();
    crate::core::yolo::set_thread_override(Some(true));
    crate::core::yolo_gear::set_implant_extraction_override(Some(true));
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
    let held = || crate::logic::slot_drag::Held {
        item: carried::Carried::Implant("ir_filter".into()),
        from_group: group,
        from_slot: usize::MAX,
        footprint: (1, 1),
        icon: String::new(),
        grab: (0, 0),
    };

    // «Нет»: ничего не уничтожено, новый имплант остался на курсоре.
    scene.inventory.held = Some(held());
    scene.click_inventory_slot(at.0, at.1);
    assert!(scene.questions.implant.is_some(), "обмен спрашивает");
    assert!(
        scene.inventory.held.is_some(),
        "пока вопрос висит, имплант на курсоре"
    );
    let _ = scene.pump_implant_question(&key_event(KeyCode::KeyN, true));
    assert!(scene.questions.implant.is_none());
    assert!(
        scene.inventory.held.is_some(),
        "«нет» — новый остался на курсоре"
    );
    assert!(
        matches!(
            scene.body(body).inventory.slot(slot),
            Some(carried::Carried::Implant(_))
        ),
        "«нет» — установленный на месте"
    );
    assert!(
        scene.body(body).implant_fades.is_empty(),
        "«нет» — штрафа нет"
    );

    // «Да»: старый извлечён со штрафом, новый лёг в гнездо, курсор пуст.
    scene.click_inventory_slot(at.0, at.1);
    assert!(scene.questions.implant.is_some());
    let _ = scene.pump_implant_question(&key_event(KeyCode::KeyY, true));
    assert!(
        scene.inventory.held.is_none(),
        "«да» — новый имплант ушёл с курсора"
    );
    assert!(
        matches!(
            scene.body(body).inventory.slot(slot),
            Some(carried::Carried::Implant(_))
        ),
        "«да» — в гнезде новый имплант"
    );
    crate::core::yolo_gear::set_implant_extraction_override(None);
    crate::core::yolo::set_thread_override(None);
}
