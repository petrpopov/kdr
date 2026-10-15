//! Раскладка клавиш уровня (`kdrport_config/keys.cfg`, D1): переназначение доходит до настоящей сцены, умолчания остаются прежними.
use super::*;

fn layout(edit: impl FnOnce(&mut options::Keymap)) -> SceneKeymap {
    let mut keymap = options::Keymap::defaults();
    edit(&mut keymap);
    SceneKeymap::from_keymap(&keymap)
}

/// Горячая клавиша мира: назначенная клавиша действует, прежняя — нет (`N` → `U`, «следующий боец»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_rebound_hotkey_fires_on_the_new_key_only() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.keymap = layout(|keymap| keymap.set("next_squad", &["KeyU"]));
    scene.deselect();
    scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert_eq!(scene.selected(), None, "старая клавиша больше не действует");
    scene.on_event(key_event(KeyCode::KeyU, true), &mut ctx);
    assert!(scene.selected().is_some(), "новая клавиша выбирает бойца");
}

/// Клавиша-состояние: `Tab` («подписи над головами», удержание) уезжает на `U`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_rebound_hold_key_holds_on_the_new_key() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.keymap = layout(|keymap| keymap.set("show_labels", &["KeyU"]));
    scene.on_event(key_event(KeyCode::Tab, true), &mut ctx);
    assert!(!scene.input.pressed.tab);
    scene.on_event(key_event(KeyCode::KeyU, true), &mut ctx);
    assert!(scene.input.pressed.tab);
    scene.on_event(key_event(KeyCode::KeyU, false), &mut ctx);
    assert!(!scene.input.pressed.tab, "отпускание снимает удержание");
}

/// Цифровой ряд: «боец 2» на `U` отдаёт слот 2 по новой клавише, прежняя цифра слота не даёт.
#[test]
fn a_rebound_squad_slot_key_selects_that_slot() {
    let keymap = layout(|keymap| keymap.set("hero_slot_2", &["KeyU"]));
    assert_eq!(keymap.hero_slot(KeyCode::KeyU), Some(2));
    assert_eq!(keymap.hero_slot(KeyCode::Digit2), None);
}

/// Отладочное действие под новой клавишей по-прежнему работает только в режиме разработчика.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_rebound_cheat_stays_behind_developer_mode() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.keymap = layout(|keymap| keymap.set("god_squad", &["KeyU"]));
    let god_before = scene.debug.god_teams.contains(squad::PLAYER_TEAM);
    crate::core::dev_mode::set_thread_override(Some(false));
    scene.on_event(key_event(KeyCode::KeyU, true), &mut ctx);
    assert_eq!(
        scene.debug.god_teams.contains(squad::PLAYER_TEAM),
        god_before
    );
    crate::core::dev_mode::set_thread_override(Some(true));
    scene.on_event(key_event(KeyCode::KeyU, true), &mut ctx);
    assert_ne!(
        scene.debug.god_teams.contains(squad::PLAYER_TEAM),
        god_before
    );
    crate::core::dev_mode::set_thread_override(None);
}

/// Гарды режима: автоповтор не повторяет действие «нажатие», `T` без `-freelook` инертна, лента сообщений автоповтор принимает.
#[test]
fn hotkey_guards_follow_the_registry_modes() {
    let keymap = SceneKeymap::default();
    let pick = |code, repeat, free_look| HotKey::from_key(&keymap, code, repeat, free_look, false);
    assert_eq!(pick(KeyCode::KeyR, false, false), Some(HotKey::Run));
    assert_eq!(pick(KeyCode::KeyR, true, false), None);
    assert_eq!(pick(KeyCode::KeyT, false, false), None);
    assert_eq!(
        pick(KeyCode::KeyT, false, true),
        Some(HotKey::TacticalCursor)
    );
    assert_eq!(
        pick(KeyCode::NumpadAdd, true, false),
        Some(HotKey::ExpandMessages)
    );
    assert_eq!(pick(KeyCode::KeyF, true, false), Some(HotKey::ResetCamera));
    assert_eq!(
        pick(KeyCode::NumpadEnter, false, false),
        Some(HotKey::EndTurn)
    );
}

/// Каждое живое действие реестра, кроме состояний/цифр/окон, — горячая клавиша мира или читается сценой явно: забытое в игре действие падает здесь, а не молча.
#[test]
fn every_live_action_has_a_reader() {
    const READ_ELSEWHERE: &[&str] = &[
        "camera_up",
        "camera_down",
        "camera_left",
        "camera_right",
        "camera_raise",
        "camera_lower",
        "show_labels",
        "show_zones",
        "swap_modifier",
        "hack_mode",
        "push_aside",
        "helper_hint",
        "scene_dump",
        "console_toggle",
        "fps_overlay",
        "stats_overlay",
    ];
    for def in options::keymap::ACTIONS.iter().filter(|def| def.live) {
        let read = HotKey::from_id(def.id).is_some()
            || def.id.starts_with("hero_slot_")
            || READ_ELSEWHERE.contains(&def.id);
        assert!(read, "действие {} в реестре, а игра его не читает", def.id);
    }
}
