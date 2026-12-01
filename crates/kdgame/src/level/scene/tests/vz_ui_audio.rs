//! Задача 3 плана ВЗ: справка по характеристике, подпись боеприпаса техники и звук
//! успешной перезарядки — на живом пути ввода и на настоящих данных.

use super::*;
use crate::data::locale2::Locale2;
use crate::logic::screens::GameScreenState;

/// Центр виджета экрана в координатах устройства: [`GameScene::debug_screen_widget_rect`] уже
/// прибавляет начало листа, а `Screen::hit_test`/ПКМ-проверка ждут именно эти координаты.
fn screen_widget_center(scene: &mut GameScene, screen: &str, widget: &str) -> (i32, i32) {
    let [left, top, right, bottom] = scene
        .debug_screen_widget_rect(screen, widget, 800, 600)
        .unwrap_or_else(|| panic!("{screen}/{widget} есть в таблице"));
    ((left + right) / 2, (top + bottom) / 2)
}

fn locale2(scene: &GameScene) -> Locale2 {
    Locale2::load(&scene.level.assets).expect("locale2.txt эффективных данных")
}

/// ПКМ, УДЕРЖИВАЕМАЯ на названии характеристики, показывает `traits_desc.<имя>.desc` из
/// `locale2.txt` в существующем окне описания (`sub_58A620` → `sub_58A6B0` → `sub_550390`);
/// отпускание возвращает лист персонажа. Проверены все восемь названий, включая `wisdom`, чья
/// строка называется `intelligence`.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn right_button_on_a_trait_name_shows_the_locale2_description_and_release_returns() {
    let mut scene = real_h_house();
    quiet_after_load();
    scene.input.frame_size = (800, 600);
    let anchor = scene.squad_anchor_hex().expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor), "лист персонажа кого-то показывает");
    scene.open_screen(GameScreenState::Inventory);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Inventory);

    let expected = locale2(&scene);
    let mut ctx = crate::testkit::ctx();
    for (widget, sys_name) in HERO_TRAIT_PLACES {
        let (x, y) = screen_widget_center(&mut scene, "InventoryScreen", widget);
        scene.input.cursor_screen = Some((x as f32, y as f32));
        scene.on_event(right_mouse_event(true), &mut ctx);
        scene.sync_in_game_screens();
        assert_eq!(
            scene.ui.screens.current(),
            GameScreenState::Description,
            "{widget}: ПКМ на названии характеристики открывает окно описания"
        );
        assert!(
            scene.ui.description_item.is_none(),
            "{widget}: описанию характеристики карточка предмета не подставляется"
        );
        let text = expected.field("traits_desc", sys_name, "desc").to_owned();
        assert!(!text.is_empty(), "traits_desc.{sys_name}.desc непуст в данных");
        assert_eq!(
            scene.debug_screen_widget_text("DescriptionScreen", "text"),
            Some(text),
            "{widget}: текст ровно traits_desc.{sys_name}.desc из locale2.txt"
        );
        assert_eq!(
            scene.debug_screen_widget_text("DescriptionScreen", "name"),
            Some(String::new()),
            "{widget}: подписи, которой нет в данных, окно не выдумывает"
        );

        // Отпускание возвращает ЛИСТ, а не сбрасывает экраны в HUD.
        scene.on_event(right_mouse_event(false), &mut ctx);
        assert_eq!(
            scene.ui.screens.current(),
            GameScreenState::Inventory,
            "{widget}: отпускание закрывает только описание"
        );
        assert!(
            scene.ui.description_trait.is_none(),
            "{widget}: текст характеристики не переживает окно"
        );
    }
}

/// Подпись патронов ВСТРОЕННОГО оружия техники — `tech.<имя>.ammo_info` из `locale2.txt`;
/// у техники без встроенного оружия подписи нет, у человека остаётся прежняя ветка активного
/// патрона. Подпись — ТИП, не остаток: строку остатка ведёт `machine_ammo_of`.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn built_in_weapon_tech_shows_its_ammo_info_and_humans_keep_the_old_branch() {
    let mut scene = real_h_house();
    quiet_after_load();
    let expected = locale2(&scene);

    let armed_tech = scene
        .bodies()
        .find(|(_, placement)| {
            placement.is_vehicle
                && placement.tech_weapon.is_some()
                && !expected
                    .field("tech", &placement.sys_name, "ammo_info")
                    .is_empty()
        })
        .map(|(index, placement)| (index, placement.sys_name.clone()))
        .expect("h_house ставит технику со встроенным оружием и ключом ammo_info");
    scene.select(armed_tech.0);
    let selected = scene.hud_state().selected.expect("выбранная техника");
    let text = expected
        .field("tech", &armed_tech.1, "ammo_info")
        .to_owned();
    assert_eq!(
        selected.ammo_text, text,
        "панель встроенного оружия показывает tech.<имя>.ammo_info"
    );

    // Техника БЕЗ встроенного оружия: подписи нет вовсе (не путать с пустым ключом).
    let unarmed_tech = scene
        .bodies()
        .find(|(_, placement)| placement.is_vehicle && placement.tech_weapon.is_none())
        .map(|(index, _)| index);
    if let Some(index) = unarmed_tech {
        scene.select(index);
        let selected = scene.hud_state().selected.expect("выбранная техника");
        assert_eq!(
            selected.ammo_text, "",
            "у техники без встроенного оружия типа боеприпаса нет"
        );
    }

    // Человек: прежняя ветка — имя активного патрона, не подпись техники.
    let human = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && carried::armed_slot(&placement.inventory, &scene.level.item_tables)
                    .is_some_and(|(slot, _)| {
                        matches!(
                            placement.inventory.slot(slot),
                            Some(carried::Carried::Weapon { ammo: Some(name), .. })
                                if !expected.field("ammunition", name, "name").is_empty()
                        )
                    })
        })
        .map(|(index, _)| index)
        .expect("h_house places armed humans with a named cartridge");
    scene.select(human);
    let selected = scene.hud_state().selected.expect("выбранный человек");
    let ammo = match scene
        .active_item_slot(human, carried::class::WEAPON)
        .and_then(|slot| scene.body(human).inventory.slot(slot))
    {
        Some(carried::Carried::Weapon { ammo: Some(name), .. }) => name.clone(),
        _ => panic!("у выбранного человека активное оружие с патроном"),
    };
    let human_text = expected.field("ammunition", &ammo, "name").to_owned();
    assert!(!human_text.is_empty(), "ammunition.{ammo}.name непуст в данных");
    assert_eq!(
        selected.ammo_text, human_text,
        "у человека строка патронов остаётся прежней (ammunition.<имя>.name)"
    );
}

/// Настоящий перенос патронов играет `weapons.txt:ammo_load_sound` РОВНО один раз; отказ и
/// пустое поле молчат. ОД и боезапас меняет только сама перезарядка, звук их не трогает.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_successful_reload_plays_ammo_load_sound_once_and_refusals_stay_silent() {
    let _audio = crate::testkit::audio_lock();
    let mut scene = real_h_house();
    quiet_after_load();
    let player = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(index, _)| index)
        .expect("h_house spawns the player");
    let weapon_name = match scene
        .active_item_slot(player, carried::class::WEAPON)
        .and_then(|slot| scene.body(player).inventory.slot(slot))
    {
        Some(carried::Carried::Weapon { weapon, .. }) => weapon.clone(),
        _ => panic!("в руках игрока оружие"),
    };
    let reload_sound = scene
        .level
        .item_tables
        .weapons
        .get(&weapon_name)
        .expect("строка оружия")
        .ammo_load_sound
        .clone();
    assert!(!reload_sound.is_empty(), "у оружия игрока есть звук перезарядки");
    let expected_variant = crate::logic::sound::variant_path(&reload_sound);
    let expected_log = format!("onetime/{expected_variant}");
    let cost = scene
        .level
        .item_tables
        .weapons
        .get(&weapon_name)
        .expect("строка оружия")
        .mp_to_reload;

    // Пустой магазин: журнал уходит на курсор, в рюкзаке остаётся стопка того же калибра.
    scene
        .debug_unload_weapon(player)
        .expect("заряженный ствол разряжается");
    let mp_before = scene.body(player).current_mp.expect("у игрока есть ОД");
    let requests_before = scene.audio.sound.emit_requests();
    let reload = scene
        .debug_reload_body(player)
        .expect("перезарядка из рюкзачной стопки состоялась");
    assert!(reload.after > reload.before, "перенос действительно был");
    assert_eq!(
        scene.audio.sound.emit_requests(),
        requests_before + 1,
        "успешная перезарядка звучит один раз"
    );
    assert_eq!(
        scene.audio.sound.emit_log().last().map(String::as_str),
        Some(expected_log.as_str()),
        "звук берётся из ammo_load_sound через variant_path"
    );
    assert_eq!(
        scene.body(player).current_mp,
        Some(mp_before - cost),
        "звук не меняет списание ОД"
    );

    // Тот же путь ШТАТНЫМ ВВОДОМ: клавиша E → `HudAction::Reload` → `reload_body`.
    let slot = carried::armed_slot(&scene.body(player).inventory, &scene.level.item_tables)
        .expect("ствол в руках")
        .0;
    assert!(carried::set_rounds(
        &mut scene.body_mut(player).inventory,
        slot,
        0
    ));
    scene.select(player);
    let requests_before = scene.audio.sound.emit_requests();
    crate::testkit::press_key(&mut scene, KeyCode::KeyE);
    assert_eq!(
        scene.audio.sound.emit_requests(),
        requests_before + 1,
        "E перезаряжает и звучит один раз"
    );

    // Пустое поле — тишина, хотя перезарядка успешна.
    if let Some(record) = scene.level.item_tables.weapons.get_mut(&weapon_name) {
        record.ammo_load_sound.clear();
    }
    let slot = carried::armed_slot(&scene.body(player).inventory, &scene.level.item_tables)
        .expect("ствол в руках")
        .0;
    assert!(carried::set_rounds(
        &mut scene.body_mut(player).inventory,
        slot,
        0
    ));
    let requests_before = scene.audio.sound.emit_requests();
    assert!(
        scene.debug_reload_body(player).is_some(),
        "перезарядка с пустым ammo_load_sound всё равно переносит патроны"
    );
    assert_eq!(
        scene.audio.sound.emit_requests(),
        requests_before,
        "пустое поле ammo_load_sound не звучит"
    );

    // Отказ по ОД в бою: ни переноса, ни звука.
    if let Some(record) = scene.level.item_tables.weapons.get_mut(&weapon_name) {
        record.ammo_load_sound = reload_sound.clone();
    }
    assert!(carried::set_rounds(
        &mut scene.body_mut(player).inventory,
        slot,
        0
    ));
    scene.debug_pin_combat_mode(Some(true));
    scene.body_mut(player).current_mp = Some(0);
    let requests_before = scene.audio.sound.emit_requests();
    assert!(
        scene.debug_reload_body(player).is_none(),
        "в бою без ОД перезарядка отказана"
    );
    assert_eq!(
        scene.audio.sound.emit_requests(),
        requests_before,
        "отказ не звучит"
    );
}

/// AI-перезарядка идёт тем же `GameScene::reload_body` через `AiWorld::civilian_reload` —
/// звук слышен и у неё. Ветка `logic::ai_inv::top_up_magazine` (дозарядка при выборе ствола)
/// переносит патроны напрямую и остаётся тихой: у неё нет сцены и звуковой шины.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn ai_reload_through_civilian_reload_is_audible() {
    let _audio = crate::testkit::audio_lock();
    let mut scene = real_h_house();
    quiet_after_load();
    let body = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && placement.sys_name != "player"
                && carried::armed_slot(&placement.inventory, &scene.level.item_tables)
                    .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
        })
        .map(|(index, _)| index)
        .expect("h_house places armed non-player bodies");
    assert!(AiWorld::civilian_has_weapon(&scene, body));
    let slot = carried::armed_slot(&scene.body(body).inventory, &scene.level.item_tables)
        .expect("ствол в руках")
        .0;
    let ammo_name = match scene.body(body).inventory.slot(slot) {
        Some(carried::Carried::Weapon {
            ammo: Some(name), ..
        }) => name.clone(),
        _ => panic!("у вооружённого тела магазин назван"),
    };
    let weapon_name = match scene.body(body).inventory.slot(slot) {
        Some(carried::Carried::Weapon { weapon, .. }) => weapon.clone(),
        _ => unreachable!("armed slot holds a weapon"),
    };
    let reload_sound = scene
        .level
        .item_tables
        .weapons
        .get(&weapon_name)
        .expect("строка оружия")
        .ammo_load_sound
        .clone();
    assert!(!reload_sound.is_empty(), "у ствола AI есть звук перезарядки");
    scene
        .body_mut(body)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Ammo {
                ammo: ammo_name,
                count: Some(30),
            },
        )
        .expect("в рюкзак кладётся стопка");
    assert!(carried::set_rounds(
        &mut scene.body_mut(body).inventory,
        slot,
        0
    ));
    let requests_before = scene.audio.sound.emit_requests();
    assert!(
        AiWorld::civilian_reload(&mut scene, body),
        "AI-перезарядка состоялась"
    );
    assert_eq!(
        scene.audio.sound.emit_requests(),
        requests_before + 1,
        "AI-перезарядка звучит один раз, как у игрока"
    );
    let expected_log = format!(
        "onetime/{}",
        crate::logic::sound::variant_path(&reload_sound)
    );
    assert_eq!(
        scene.audio.sound.emit_log().last().map(String::as_str),
        Some(expected_log.as_str()),
        "звук AI — то же поле ammo_load_sound"
    );
}
