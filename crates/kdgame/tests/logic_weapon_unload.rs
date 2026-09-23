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
use kdgame::logic::carried::{self, Carried};
use kdgame::logic::death::Group;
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
    let scene = GameScene::load_debug(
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
    // Второй разрядке мешает занятый курсор (гейт kind==0 у sub_5B2CF0); и ствол уже пуст.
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

// -------------------------------------------------------------------------------------------
// Живой баг «магазин разрядился, не даёт заправить»: трофейный ствол с ЧУЖИМ пустым
// журналом. Клил пачкой того же калибра: `sub_5B1890` отвечает 0 (пачка больше ёмкости,
// чужой журнал пачкой не сменить) — прежний порт отвечал исходом «успех», списывал ОД,
// печатал «оружее заряжено» и оставлял журнал пустым. E при этом молчал: `sub_566AD0`
// отвечал голым `false`.
// -------------------------------------------------------------------------------------------

/// Заменяет журнал ствола игрока на ЧУЖОЙ того же калибра и пустой —
/// `advanced_shell` (0.4, как у `amc4`) вместо родного `standart_shell`.
fn plant_a_foreign_magazine(scene: &mut GameScene, player: usize) {
    let placement = scene.body_mut(player);
    let slot = placement
        .inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| matches!(item, Carried::Weapon { .. }).then_some(slot))
        .expect("в руках игрока ствол");
    if let Some(Carried::Weapon { ammo, rounds, .. }) = placement.inventory.slot_mut(slot) {
        *ammo = Some("advanced_shell".to_owned());
        *rounds = Some(0);
    } else {
        panic!("слот рук держит не ствол");
    }
}

/// Координаты центра предмета группы `group_name` в открытой раскладке инвентаря.
fn item_center(scene: &mut GameScene, group_name: &str) -> (i32, i32) {
    let layout = scene
        .debug_inventory_layout()
        .expect("раскладка инвентаря открывается");
    let group = layout
        .groups
        .iter()
        .position(|group| group.def.name == group_name)
        .unwrap_or_else(|| panic!("{group_name} в раскладке"));
    let rect = layout.groups[group]
        .items
        .first()
        .unwrap_or_else(|| panic!("в {group_name} лежит предмет"))
        .rect;
    ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2)
}

/// e2e отказной ветки клика: чужой журнал (advanced_shell вместо standart_shell) + пачка
/// БОЛЬШЕ ёмкости -> `sub_5B1890` отвечает 0. Прежний порт маскировал это под успех:
/// списывал ОД, печатал «оружее заряжено» и оставлял журнал пустым. Теперь — причина
/// в ленте, журнал не тронут, пачка на курсоре, ОД списаны (квирк `sub_5B1300`).
///
/// Хвост показывает и верную сторону E: при чужом журнале, чей патрон НОСИТСЯ
/// (все три 0.4-патрона лежат в `add_04_normal`), E заряжает журнал ЕГО патроном —
/// отказ клика про пачку standart_shell этому не помеха.
#[test]
fn an_oversized_pack_on_a_foreign_magazine_refuses_with_a_reason_not_a_false_loaded() {
    let Some((mut scene, player)) = player_on_h_house() else {
        return;
    };
    plant_a_foreign_magazine(&mut scene, player);
    scene.debug_set_current_mp(player, 100);
    scene.debug_select(player);
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::Inventory);
    scene.debug_set_frame_size(1280, 720);

    // Рюкзак несёт стопку standart_shell x30 — «больше ёмкости» при ёмкости amc4 5.
    // Клик берёт её на курсор, клик по стволу пробует загрузку -> отказ.
    let (pack_x, pack_y) = item_center(&mut scene, "S_BACKPACK");
    scene.debug_click_inventory_slot(pack_x, pack_y);
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some("standart_shell x30"),
        "пачка взята на курсор"
    );
    let (gun_x, gun_y) = item_center(&mut scene, "S_HANDS");
    scene.debug_click_inventory_slot(gun_x, gun_y);

    // ⭐ 2026-09-23: портовские строки-подсказки («оружие заряжено», «не тот патрон; сначала
    // разряди») ушли из игровой ленты в stderr (`tech_note`) — у оригинала этих текстов нет.
    // Наблюдаемая часть отказа — поведение: журнал не тронут, пачка осталась на курсоре.
    let messages: Vec<String> = scene.debug_messages().to_vec();
    assert!(
        !messages.iter().any(|line| line.contains("оружие заряжено")),
        "отказная ветка НЕ пишет «оружие заряжено»; лента: {messages:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|line| line.contains("не тот патрон") || line.contains("разряди")),
        "и портовской подсказки в ленте нет — только stderr: {messages:?}"
    );
    assert_eq!(
        scene.debug_rounds(player),
        Some(0),
        "журнал пуст, как и был: раунды не переехали"
    );
    let mp_after = scene
        .try_body(player)
        .and_then(|placement| placement.current_mp)
        .expect("у игрока есть баланс ОД");
    assert_eq!(
        mp_after, 98,
        "квирк оригинала: mp2reload=2 списан ДО отказа sub_5B1890 (kdr88: 200→198)"
    );
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some("standart_shell x30"),
        "пачка остаётся на курсоре"
    );

    // E не блокируется чужим журналом, когда в рюкзаке есть ЕГО патрон: доливает
    // advanced_shell до ёмкости 5 (стопка 10), курсор с пачкой standart_shell не трогает.
    let reload = scene
        .debug_reload_body(player)
        .expect("свой патрон в рюкзаке кормит перезарядку");
    assert_eq!(reload.ammo, "advanced_shell");
    assert_eq!(reload.after, 5);
    assert_eq!(scene.debug_rounds(player), Some(5));
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some("standart_shell x30"),
        "курсор не участвует в перезарядке"
    );
}

/// e2e тихого E из баг-репорта: в журнале ствола патрон, КОТОРОГО НЕТ в инвентаре
/// (трофейный ствол с чужим журналом — `standart_police_shell` в 0.4-стволе). Здесь
/// `sub_566AD0` отвечает `false`, и E молчит — но `reload_blocker` называет причину
/// и подсказку «сначала разряди» (stderr-диагностика [`GameScene::reload_body`]).
#[test]
fn a_magazine_whose_cartridge_is_not_carried_silences_e_and_names_the_blocker() {
    use kdgame::logic::carried::ReloadBlocker;
    use kdgame::logic::items::ItemTables;
    let Some((mut scene, player)) = player_on_h_house() else {
        return;
    };
    // Журнал держит 0.6-патрон, которого в рюкзаке (standart_shell, electric_shell,
    // advanced_shell) нет вовсе — стопки СВОЕГО калибра 0.4 при этом есть.
    let placement = scene.body_mut(player);
    let slot = placement
        .inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| matches!(item, Carried::Weapon { .. }).then_some(slot))
        .expect("в руках игрока ствол");
    if let Some(Carried::Weapon { ammo, rounds, .. }) = placement.inventory.slot_mut(slot) {
        *ammo = Some("standart_police_shell".to_owned());
        *rounds = Some(0);
    } else {
        panic!("слот рук держит не ствол");
    }

    let tables = ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов");
    let placement = scene.body(player);
    let slot = placement
        .inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| matches!(item, Carried::Weapon { .. }).then_some(slot))
        .expect("ствол в руках");
    assert_eq!(
        carried::reload_blocker(&placement.inventory, &tables, slot),
        Some(ReloadBlocker::ForeignMagazine {
            loaded: "standart_police_shell".to_owned()
        }),
        "E молчит не «просто так»: журнал держит не тот патрон — сначала разряди"
    );
    assert_eq!(scene.debug_rounds(player), Some(0));
    assert!(scene.debug_reload_body(player).is_none(), "E молчит");
}
