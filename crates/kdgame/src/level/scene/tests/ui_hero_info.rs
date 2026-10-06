//! Тесты сцены: биография героя (кнопка `info` листа персонажа).

use super::ui_textbox_scroll::{hand_click, long_text, scroll_offset};
use super::*;
use crate::logic::interface::Body;
use crate::logic::screens::GameScreenState;

/// Центр виджета листа в пикселях холста.
fn widget_center(scene: &mut GameScene, screen: &str, widget: &str) -> (i32, i32) {
    scene.layout_in_game_screens(800, 600);
    let sheet = scene.ui.in_game_screens.get(screen).expect("лист загружен");
    let (origin_x, origin_y) = sheet.origin();
    let (left, top, right, bottom) = sheet.widget(widget).expect("виджет есть").region.bounds();
    (origin_x + (left + right) / 2, origin_y + (top + bottom) / 2)
}

/// `{ДИЗ}` `sub_550760`: кнопка `info` листа персонажа открывает биографию выделенного героя; текст — его описание, закрывают `ok` и четыре клавиши, под ней остаётся лист персонажа.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_info_button_opens_the_hero_biography_and_ok_returns_to_the_inventory() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let hero = scene.world.selected.expect("вход на карту выделяет бойца");
    scene.body_mut(hero).description = "Биография героя.".to_owned();
    scene.open_screen(GameScreenState::Inventory);

    let (x, y) = widget_center(&mut scene, "InventoryScreen", "info");
    hand_click(&mut scene, &mut ctx, x, y);
    assert_eq!(
        scene.ui.screens.current(),
        GameScreenState::HeroInfo,
        "кнопка info открывает экран биографии"
    );
    scene.sync_in_game_screens();
    let Body::TextBox(content) = &scene.ui.in_game_screens["HeroInfoScreen"]
        .widget("content")
        .expect("content")
        .body
    else {
        panic!("content — текстбокс");
    };
    assert_eq!(content.style.text, "Биография героя.");

    // `ok` закрывает биографию, лист персонажа возвращается.
    let (x, y) = widget_center(&mut scene, "HeroInfoScreen", "ok");
    hand_click(&mut scene, &mut ctx, x, y);
    assert_eq!(
        scene.ui.screens.current(),
        GameScreenState::Inventory,
        "под биографией остался лист персонажа (sub_45E4C0 возвращает видимость братьям)"
    );
}

/// `{ДИЗ}` `sub_45F9A0`: биографию закрывают Esc, Enter, Space и NumEnter, и под ней остаётся лист персонажа.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn four_keys_close_the_biography_back_to_the_inventory() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for key in [
        KeyCode::Escape,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::NumpadEnter,
    ] {
        scene.open_screen(GameScreenState::Inventory);
        let (x, y) = widget_center(&mut scene, "InventoryScreen", "info");
        hand_click(&mut scene, &mut ctx, x, y);
        assert_eq!(scene.ui.screens.current(), GameScreenState::HeroInfo);
        scene.on_event(key_event(key, true), &mut ctx);
        assert_eq!(
            scene.ui.screens.current(),
            GameScreenState::Inventory,
            "{key:?} закрывает биографию, не лист персонажа под ней"
        );
    }
}

/// Колесо листает и биографию героя (`HeroInfoScreen.content`, `scrollrequire = 1`), а новый текст начинается сверху.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_biography_scrolls_with_the_wheel_and_a_new_text_starts_on_top() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let hero = scene.world.selected.expect("вход на карту выделяет бойца");
    scene.body_mut(hero).description = long_text();
    scene.open_screen(GameScreenState::Inventory);
    let (x, y) = widget_center(&mut scene, "InventoryScreen", "info");
    hand_click(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.ui.screens.current(), GameScreenState::HeroInfo);
    scene.sync_in_game_screens();

    let (x, y) = widget_center(&mut scene, "HeroInfoScreen", "content");
    move_mouse(&mut scene, &mut ctx, x, y);
    scene.on_event(UiEvent::Wheel(UiWheelDelta::Lines(0.0, -1.0)), &mut ctx);
    assert!(
        scroll_offset(&scene, "HeroInfoScreen", "content") < 0,
        "колесо листает биографию"
    );
    // Другой текст — с начала.
    let screen = scene
        .ui
        .in_game_screens
        .get_mut("HeroInfoScreen")
        .expect("лист");
    set_widget_text(screen, "content", "Другая биография.".to_owned());
    assert_eq!(scroll_offset(&scene, "HeroInfoScreen", "content"), 0);
}
