//! Тесты сцены: единый «активный предмет» (`sub_516A10`) у лечения, описания, ПКМ и иконки HUD.

use super::*;
use crate::logic::screens::GameScreenState;

/// Боец h_house с «дырявым» рюкзаком: в руках `du`, на слоте 26 аптечка (заряд 3); быстрый доступ поднят и стоит на аптечке.
fn body_with_the_kit_selected(scene: &mut GameScene) -> usize {
    let body = a_body_with_a_gappy_storage(scene);
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(26);
    body
}

/// `sub_56C230`/`sub_573360`: лечит АКТИВНАЯ аптечка (`sub_516A10(info, 32)`), а не только лежащая в руках. До правки аптечка под курсором быстрого доступа не считалась.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_medikit_chosen_in_quick_access_treats_and_turns_ctrl_into_the_treatment_cursor() {
    let mut scene = real_h_house();
    let body = body_with_the_kit_selected(&mut scene);

    assert!(
        matches!(
            scene.treatment_verdict(body),
            TreatmentVerdict::Dose { slot: 26, .. }
        ),
        "аптечка под курсором быстрого доступа — активный предмет, лечение доступно"
    );
    assert!(
        scene
            .cursor_selection()
            .expect("боец выделен")
            .holds_treatment_item,
        "Ctrl с активной аптечкой даёт курсор лечения"
    );

    // Флаг опущен: активны руки (оружие), аптечка в рюкзаке не лечит.
    scene.body_mut(body).fast_access = false;
    assert!(matches!(
        scene.treatment_verdict(body),
        TreatmentVerdict::NoMedikit
    ));
    assert!(!scene.cursor_selection().unwrap().holds_treatment_item);
}

/// Лечение целиком: аптечка выбрана в быстром доступе, раненый пациент выздоравливает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_quick_access_medikit_heals_the_wounded_patient() {
    let mut scene = real_h_house();
    let body = body_with_the_kit_selected(&mut scene);
    let mut health = scene.body(body).health.expect("у бойца есть здоровье");
    health.current = (health.max - 5).max(1);
    scene.body_mut(body).health = Some(health);
    let before = health.current;
    let done = scene.treat(body, body);
    assert!(done.is_some(), "аптечка из быстрого доступа лечит");
    assert!(scene.body(body).health.unwrap().current > before);
}

fn point_over_the_weapon_icon(scene: &mut GameScene) -> (i32, i32) {
    lay_out_hud_for_clicks(scene);
    find_widget_point(
        scene.ui.hud.as_ref().expect("h_house builds a HUD"),
        "weapon_icon",
    )
    .expect("weapon_icon виден: у активного предмета есть иконка")
}

fn at(x: i32, y: i32) -> UiEvent {
    UiEvent::CursorPosition {
        physical: (f64::from(x), f64::from(y)),
    }
}

/// ПКМ и ЛКМ по иконке описывают АКТИВНЫЙ предмет (`sub_56E1A0` → `sub_516A10(inv, 2047)`), а не оружие в руках; с дрожью мыши между нажатием и отпусканием.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hud_icon_describes_the_active_item_not_the_weapon_in_the_hands() {
    for button_is_right in [true, false] {
        let mut scene = real_h_house();
        let body = body_with_the_kit_selected(&mut scene);
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = silent_ctx(&sound, &text);
        scene.input.frame_size = (800, 600);
        scene.rig.tactical_cursor = true;
        let (x, y) = point_over_the_weapon_icon(&mut scene);
        let (down, up) = if button_is_right {
            (right_mouse_event(true), right_mouse_event(false))
        } else {
            (mouse_event(true), mouse_event(false))
        };
        scene.on_event(at(x, y), &mut ctx);
        scene.on_event(down, &mut ctx);
        scene.on_event(at(x + 1, y), &mut ctx);
        scene.on_event(up, &mut ctx);

        assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
        assert!(
            matches!(
                scene.ui.description_item,
                Some(carried::Carried::Medikit { .. })
            ),
            "карточка — аптечки, выбранной в быстром доступе (тело {body})"
        );
    }
}

/// ПКМ в открытом инвентаре (режим 4 `SESlotView`, `0x4859EE`) показывает описание предмета под курсором; раньше правая кнопка глоталась целиком при любом открытом экране.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_right_click_in_the_open_inventory_describes_the_item_under_the_cursor() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;
    scene.open_screen(GameScreenState::Inventory);
    scene.layout_in_game_screens(800, 600);
    let (ox, oy) = scene
        .ui
        .in_game_screens
        .get("InventoryScreen")
        .expect("лист инвентаря загружен")
        .origin();
    let [l, t, r, b] = scene
        .inventory_layout()
        .expect("раскладка")
        .groups
        .iter()
        .flat_map(|group| group.items.iter())
        .find(|item| item.icon.contains("medikit"))
        .expect("аптечка видна в раскладке")
        .rect;
    let (x, y) = ((l + r) / 2 + ox, (t + b) / 2 + oy);
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(right_mouse_event(true), &mut ctx);
    scene.on_event(at(x + 1, y), &mut ctx);
    scene.on_event(right_mouse_event(false), &mut ctx);

    assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
    assert_eq!(
        scene.ui.description_item,
        scene.body(body).inventory.slot(26).cloned(),
        "карточка — предмета под курсором"
    );
}

/// Листание быстрого доступа меняет АКТИВНЫЙ предмет (его модель и иконку), но не двигает предметы между руками и рюкзаком: `sub_56EFF0` трогает только курсор.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cycling_quick_access_never_moves_the_item_out_of_the_hands() {
    let mut scene = real_h_house();
    let body = body_with_the_kit_selected(&mut scene);
    let hands_before = scene.body(body).inventory.slot(3).cloned();
    assert!(scene.cycle_fast_access(true));
    assert_eq!(scene.body(body).inventory.slot(3).cloned(), hands_before);
    assert_ne!(
        scene.active_item_slot(body, carried::class::ANY),
        Some(3),
        "активным стал выбранный в кольце предмет"
    );
}
