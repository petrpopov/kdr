//! YOLO-автосейвы ([`crate::level::scene::ui::Autosave`]): конец хода пишет `save0`, отложенный автосейв смены карты — `save1`, без галки ничего.

use super::*;
use crate::core::config::{YOLO_AUTOSAVE_LEVEL_KEY, YOLO_AUTOSAVE_TURN_KEY};
use crate::logic::saves::{load_from_file, slot_path, SaveSlot};

fn scene_with_saves(tag: &str) -> (GameScene, std::path::PathBuf) {
    let mut scene = real_h_house();
    install_triggerless_campaign();
    let dir = std::env::temp_dir().join(format!("kdr-autosave-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    scene.debug_set_saves_dir(dir.clone());
    (scene, dir)
}

fn description(dir: &std::path::Path, slot: SaveSlot) -> String {
    load_from_file(slot_path(dir, slot))
        .expect("сейв читается")
        .header
        .description
}

/// Подпись штатного шаблона до поля времени: её автосейв пишет как есть.
fn template_prefix(template: &str) -> &str {
    template.split_once("HH").map_or(template, |(prefix, _)| prefix)
}

fn done(dir: &std::path::Path) {
    set_test_flag(YOLO_AUTOSAVE_TURN_KEY, None);
    set_test_flag(YOLO_AUTOSAVE_LEVEL_KEY, None);
    let _ = std::fs::remove_dir_all(dir);
}

/// С галкой конец хода сначала пишет `save0` с подписью по шаблону; `save1` не трогается.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ending_the_turn_autosaves_into_save0() {
    let (mut scene, dir) = scene_with_saves("turn");
    set_test_flag(YOLO_AUTOSAVE_TURN_KEY, Some(true));
    scene.request_end_turn();
    assert!(
        description(&dir, SaveSlot::Zero).starts_with(template_prefix(
            crate::core::config::AUTOSAVE_TURN_NAME_DEFAULT
        )),
        "подпись по шаблону по умолчанию"
    );
    assert!(
        !slot_path(&dir, SaveSlot::One).exists(),
        "save1 не трогается"
    );
    done(&dir);
}

/// Без галки конец хода ничего не пишет — как в оригинале.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_the_flag_ending_the_turn_writes_nothing() {
    let (mut scene, dir) = scene_with_saves("off");
    set_test_flag(YOLO_AUTOSAVE_TURN_KEY, Some(false));
    scene.request_end_turn();
    assert!(!slot_path(&dir, SaveSlot::Zero).exists());
    done(&dir);
}

/// Переход по скрипту: автосейв ждёт, пока игрок снова может действовать, и пишет `save1` один раз.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_pending_level_autosave_waits_for_the_player_and_writes_save1_once() {
    let (mut scene, dir) = scene_with_saves("level");
    set_test_flag(YOLO_AUTOSAVE_LEVEL_KEY, Some(true));
    scene.shell.autosave_on_quiet = true;
    scene.world.talk_hold = true;
    scene.pump_pending_autosave();
    assert!(
        !slot_path(&dir, SaveSlot::One).exists(),
        "пока ввод заперт, сейва нет"
    );
    scene.world.talk_hold = false;
    scene.pump_pending_autosave();
    assert!(
        description(&dir, SaveSlot::One).starts_with(template_prefix(
            crate::core::config::AUTOSAVE_LEVEL_NAME_DEFAULT
        ))
    );
    assert!(!scene.shell.autosave_on_quiet, "второй раз не пишется");
    done(&dir);
}
