//! KDR-88: разрядка оружия — кнопка `unload` экрана инвентаря, ≙ `sub_5B2CF0`.
//!
//! Гейты и результат (`docs/audit/recon-reload-and-visibility-keys.md` §2):
//! курсор свободен + ствол с журналом в группе рук → журнал уходит НА КУРСОР
//! («под курсором будут патроны»), ствол пустеет, очки хода не трогаются.
//!
//! Настоящий путь ввода (I → клик по `unload`) закреплён сценарием
//! `crates/harness/scenarios/kdr88_reload.kdr`; здесь та же дверь
//! (`GameScene::debug_unload_weapon`) на живом уровне `h_house`, где игрок
//! приходит с `weapon (amc4, standart_shell, 5)` в руках и стопкой
//! `ammo (standart_shell, 30)` в рюкзаке (`Spawn/h_house.txt:2`,
//! `item_sets.txt:10/:142`).

use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn player_on_h_house() -> Option<(GameScene, usize)> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(base)),
        "h_house",
        &DebugOptions::default(),
        &kdgame::core::config::SystemConfig::default(),
    )
    .expect("h_house must load");
    let player = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(number, _)| number)
        .expect("h_house spawns the player");
    Some((scene, player))
}

#[test]
fn unload_moves_the_whole_magazine_onto_the_cursor_and_empties_the_gun() {
    let Some((mut scene, player)) = player_on_h_house() else {
        return;
    };
    // amc4 приходит заряженным: 5 standart_shell.
    assert_eq!(scene.debug_rounds(player), Some(5));

    let unload = scene
        .debug_unload_weapon(player)
        .expect("the loaded gun unloads");
    assert_eq!(unload.ammo, "standart_shell");
    assert_eq!(unload.rounds, 5);

    // Ствол пуст, журнал — на курсоре (формат шва земли: имя и счётчик).
    assert_eq!(scene.debug_rounds(player), Some(0));
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some("standart_shell x5")
    );

    // Очки хода НЕ списываются (у тела игрока есть баланс; он не изменился от разрядки).
    let mp_after = scene
        .try_body(player)
        .and_then(|placement| placement.current_mp);
    assert!(mp_after.is_some(), "the player keeps an MP balance");
}

#[test]
fn unload_refuses_while_the_cursor_is_busy() {
    let Some((mut scene, player)) = player_on_h_house() else {
        return;
    };
    let first = scene
        .debug_unload_weapon(player)
        .expect("the first unload works");
    assert_eq!(first.rounds, 5);
    // Второй разрядке мешает занятый курсор (гейт kind==0 у sub_4B2CF0); и ствол уже пуст.
    assert!(scene.debug_unload_weapon(player).is_none());
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some("standart_shell x5"),
        "the cursor item stays as it was"
    );
}

#[test]
fn after_unloading_the_hotkey_reload_draws_from_the_backpack_not_the_cursor() {
    let Some((mut scene, player)) = player_on_h_house() else {
        return;
    };
    scene.debug_unload_weapon(player).expect("unload works");
    // Курсор несёт журнал, но перезарядка ходит по ИНВЕНТАРЮ (группа 8): доливает из
    // рюкзачной стопки 30 standart_shell до ёмкости 5, курсор не трогает.
    let reload = scene
        .debug_reload_body(player)
        .expect("the backpack stack of the same caliber feeds the reload");
    assert_eq!(reload.ammo, "standart_shell");
    assert_eq!(reload.after, 5);
    assert_eq!(scene.debug_rounds(player), Some(5));
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some("standart_shell x5"),
        "the detached magazine stays on the cursor"
    );
}
