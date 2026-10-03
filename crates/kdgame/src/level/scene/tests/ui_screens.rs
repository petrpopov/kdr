//! Тесты сцены: экраны, оверлей, HUD, сообщения.

use super::*;

/// Приёмка владельца: «нельзя заменить одно оружие на другое кликом».
/// Клик новым оружием по занятым рукам обязан СВАПИТЬ их (`sub_5B1CF0`): у спавна руки
/// заняты (гриффон), mag31 с курсора встаёт в руки, гриффон едет на курсор. Старый порт вёл
/// дроп по точке "угол предмета", попадал в чужую группу-слот и отвечал
/// «не влезает: aui_unsuitable_pack».
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn clicking_a_weapon_onto_the_occupied_hands_swaps_the_two() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 75);
    scene.open_screen(crate::logic::screens::GameScreenState::None);
    assert!(scene.debug_give_set("mag31_normal"), "mag31 выдан в рюкзак");
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);

    // mag31 с полки рюкзака на курсор.
    let [l, t, r, b] = scene
        .inventory_layout()
        .expect("раскладка")
        .groups
        .iter()
        .find(|group| group.def.name == "S_BACKPACK")
        .expect("рюкзак")
        .items
        .iter()
        .find(|item| item.icon.contains("mag31"))
        .expect("mag31 на полке")
        .rect;
    scene.click_inventory_slot((l + r) / 2, (t + b) / 2);
    assert!(scene.held_item.is_some(), "mag31 на курсоре");

    let hands_group = |scene: &GameScene| {
        scene
            .inventory_layout()
            .expect("раскладка")
            .groups
            .iter()
            .position(|group| group.def.name == "S_HANDS")
            .expect("S_HANDS в раскладке")
    };
    // Клик по ЗАНЯТЫМ рукам (спавн дал бойцу гриффон) -- своп.
    let hg = hands_group(&scene);
    assert_eq!(
        scene.inventory_layout().unwrap().groups[hg].items.len(),
        1,
        "в руках оружие спавна"
    );
    let [l, t, r, b] = scene.inventory_layout().unwrap().groups[hg].items[0].rect;
    scene.click_inventory_slot((l + r) / 2, (t + b) / 2);

    let layout = scene.inventory_layout().expect("раскладка");
    let hg = hands_group(&scene);
    let hands = &layout.groups[hg];
    assert_eq!(hands.items.len(), 1, "в руках по-прежнему одно оружие");
    assert!(
        hands.items[0].icon.contains("mag31"),
        "новое оружие встало в руки: {:?}",
        hands.items[0].icon
    );
    assert!(
        scene
            .held_item
            .as_ref()
            .is_some_and(|held| held.icon.contains("griffon")),
        "своп: вытесненный гриффон на курсоре, а не отказ: {:?}",
        scene.held_item.as_ref().map(|held| held.icon.clone())
    );
}

/// Блок B, самое сильное доказательство, доступное без живого запуска: собрать настоящий
/// [`UiFrame`] уровня и убедиться, что ПОСЛЕДНИЙ квад кадра — картинка курсора, лежащая левым
/// верхним углом ровно в позиции мыши.
///
/// Снимком `examples/hud` это не проверяется: тот пример мышь не двигает, и курсора в кадре
/// нет вовсе.
#[test]
fn the_cursor_picture_is_the_last_quad_of_the_interface_frame() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert!(
        !scene.cursor_table.is_empty(),
        "Scripts/Interface/Cursors.txt must be read at level load"
    );
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((123.0, 234.0));
    let frame = scene.interface_overlay(800, 600);
    let quad = frame.quads.last().expect("the frame is not empty");
    let key = frame.textures[quad.texture].key.as_str();
    assert!(
        key.starts_with(crate::logic::cursors::PICTURE_PREFIX),
        "the LAST quad must be the cursor, got {key}"
    );
    // ⛔ Горячая точка не вычитается (`cursor_draw`'s own doc): угол картинки = позиция мыши.
    assert_eq!((quad.dst[0], quad.dst[1]), (123, 234));
    assert!(quad.dst[2] > quad.dst[0] && quad.dst[3] > quad.dst[1]);
    // И картинка ДЕЙСТВИТЕЛЬНО загрузилась -- заглушка промаха была бы 1x1.
    let image = &frame.textures[quad.texture].image;
    assert!(
        image.width > 1 && image.height > 1,
        "{key} did not load: {}x{}",
        image.width,
        image.height
    );
}

/// **Замер владельца: подсветка по `Tab` и цвет по фракции.**
///
/// `Tab` УДЕРЖИВАЕТСЯ (`sub_547CC0(1, состояние)`), и пока он держится, `sub_401950` зовёт
/// слот 21 каждой сущности — подпись над головой цветом своей фракции. Тест ведёт клавишу
/// событием, как и положено вводу, и проверяет кадр целиком.
#[test]
fn holding_tab_puts_a_faction_coloured_name_over_each_visible_body() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    scene.frame_size = (800, 600);

    let quiet = scene.interface_overlay(800, 600);
    assert!(
        scene.banner_overlays(800, 600).is_empty(),
        "без `Tab` подписей нет вовсе"
    );

    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(key_event(KeyCode::Tab, true), &mut ctx);
    assert!(scene.pressed.tab, "клавиша защёлкнута как УДЕРЖИВАЕМАЯ");

    let banners = scene.banner_overlays(800, 600);
    assert!(
        !banners.is_empty(),
        "на первом кадре h_house в кадре обязан быть хотя бы свой боец"
    );

    // ⛔ **Зрения в отборе НЕТ**, и это главное утверждение теста: подписывается всё, что
    // нарисовано в кадре. п.32 (туман войны) добавил к «нарисовано» ровно одно новое
    // условие: незамеченный враг САМ не рисуется ([`Self::fog_hides_body`]), и подписи над
    // ним тоже нет. Ожидаемый список считается здесь заново, независимо от отбора самого
    // метода: «на карте, не мёртв, с именем, проецируется — и не в тумане».
    let view_projection = scene.camera.view_projection_matrix(800.0 / 600.0);
    let expected: Vec<String> = scene
        .bodies()
        .filter(|(index, placement)| {
            !placement.is_gone()
                && !placement.display_name.is_empty()
                && !scene.fog_hides_body(*index)
        })
        .filter(|(_, placement)| {
            crate::level::banners::project(
                &view_projection,
                Vec3::new(
                    placement.position[0],
                    placement.position[1],
                    placement.position[2] + crate::level::banners::HEIGHT_METRES,
                ),
                800,
                600,
            )
            .is_some()
        })
        .map(|(_, placement)| placement.display_name.clone())
        .collect();
    assert_eq!(
        banners.iter().map(|b| b.0.clone()).collect::<Vec<_>>(),
        expected,
        "подписи обязаны совпасть с «всё, что НАРИСОВАНО в кадре» (туман — часть «нарисовано», п.32)"
    );
    for (name, colour, _, _) in &banners {
        assert!(!name.is_empty(), "пустое имя оригинал не рисует вовсе");
        assert!(
            [
                crate::level::banners::OWN,
                crate::level::banners::HOSTILE,
                crate::level::banners::OTHER,
            ]
            .contains(colour),
            "цвет {colour:#08x} не из трёх веток `sub_547EE0`"
        );
    }
    // Свои -- зелёные, и это ПЕРВАЯ ветка: она побеждает любую таблицу отношений.
    let own_names: Vec<&str> = scene
        .bodies()
        .filter(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && !placement.display_name.is_empty()
        })
        .map(|(_, placement)| placement.display_name.as_str())
        .collect();
    for (name, colour, _, _) in &banners {
        if own_names.contains(&name.as_str()) {
            assert_eq!(
                *colour,
                crate::level::banners::OWN,
                "свой {name} -- зелёный"
            );
        }
    }

    // И подписи ДЕЙСТВИТЕЛЬНО попадают в кадр -- букв стало больше, чем без `Tab`.
    let lit = scene.interface_overlay(800, 600);
    assert!(
        lit.counts().1 > quiet.counts().1,
        "в кадре с `Tab` глифов должно стать больше: {:?} против {:?}",
        lit.counts(),
        quiet.counts()
    );

    // Отпускание гасит всё -- флаг именно удерживаемый, а не переключатель.
    scene.on_event(key_event(KeyCode::Tab, false), &mut ctx);
    assert!(!scene.pressed.tab);
    assert!(scene.banner_overlays(800, 600).is_empty());
}

/// Блок B: курсор рисуется и поверх занавеса скрытого движения — тот забирает кадр у мира и
/// Блок B: курсор рисуется и поверх занавеса скрытого движения — тот забирает кадр у мира и
/// у HUD, но не у мыши.
#[test]
fn the_cursor_survives_the_hidden_movement_curtain() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((10.0, 20.0));
    scene.forms.enter_hm(
        crate::logic::hidden_movement_screen::SIDE_ENEMY,
        &mut scene.screens,
    );
    assert!(
        scene.forms.curtain_up(scene.screens),
        "the curtain has to be actually up for this test to test anything"
    );
    let frame = scene.interface_overlay(800, 600);
    let quad = frame.quads.last().expect("the frame is not empty");
    assert!(frame.textures[quad.texture]
        .key
        .starts_with(crate::logic::cursors::PICTURE_PREFIX));
}

/// Портрет невыделенного бойца обязан быть СЕРЫМ.
///
/// Замер владельца на живом оригинале: у невыделенного бойца аватарка в стопке отряда
/// чёрно-белая, у выделенного — цветная. Механизм — [ДИЗ] `sub_4682A0` (развилка `0x4683FB`):
/// не обесцвечивание на лету, а ДРУГОЙ ФАЙЛ, `X_gray.tga` вместо `X.tga`.
///
/// Тест ведёт снятие выделения СОБЫТИЕМ (`Esc`), а не вызовом `Self::deselect`: урок раунда 7 —
/// дважды подряд полный `--lib` прошёл правку зелёным, потому что покрыта была формула и не
/// покрыт путь до неё.
///
/// ⛔ И отдельно проверяется, что картинка серого состояния ЗАГРУЖЕНА. Без этого правка выбора
/// состояния дала бы не серый портрет, а пустое место: до раунда 9 `load_portraits` знал два
/// состояния из трёх.
#[test]
fn an_unselected_squad_portrait_goes_grey_and_its_picture_is_loaded() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor_hex = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    assert!(scene.debug_select_by_hex(anchor_hex));

    let selected_rows = scene.hud_state().monitors;
    assert!(
        !selected_rows.is_empty(),
        "h_house must put at least one body in the squad stack"
    );
    let row = &selected_rows[0];
    assert!(row.selected, "the anchor body is the selected one");
    assert_eq!(
        row.portrait,
        crate::level::hud::PortraitState::Normal,
        "a SELECTED live body shows the colour portrait (state 1, no suffix)"
    );

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.selected(), None, "Esc clears the selection");

    let cleared_rows = scene.hud_state().monitors;
    let row = &cleared_rows[0];
    assert!(!row.selected);
    assert_eq!(
        row.portrait,
        crate::level::hud::PortraitState::Gray,
        "with nobody selected every live portrait is grey -- `Deselector` (`sub_571F50`) \
             writes state 0 and nothing writes 1 back"
    );

    // The grey picture must actually be in the resources, or the portrait would vanish rather
    // than desaturate.
    let grey =
        crate::level::hud::portrait_path(&row.sys_name, crate::level::hud::PortraitState::Gray);
    assert!(grey.ends_with("_gray.tga"), "path template check: {grey}");
    assert!(
        scene.ui_resources.picture(&grey).is_some(),
        "the `_gray` portrait must be loaded at level load, like the other two states: {grey}"
    );
}

/// `sub_4657B0` код 5 → `sub_56E1A0` ветка `0x70DA60` → `sub_550410` (`DescDlg`): НАЖАТАЯ
/// над `weapon_icon` правая кнопка показывает описание предмета в руке.
#[test]
fn a_right_button_pressed_over_the_weapon_icon_opens_the_description_screen() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Боец с непустыми руками — иначе `weapon_icon` невидим и хит-тест его не отдаёт.
    let armed = scene
        .hud_state()
        .monitors
        .iter()
        .map(|row| row.body)
        .find(|body| {
            scene.select(*body);
            scene
                .hud_state()
                .selected
                .as_ref()
                .and_then(|selected| selected.weapon_icon.clone())
                .is_some()
        })
        .expect("h_house: хотя бы один боец с оружием в руках");
    scene.select(armed);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    lay_out_hud_for_clicks(&mut scene);
    let (x, y) = find_widget_point(
        scene.hud.as_ref().expect("h_house builds a HUD"),
        "weapon_icon",
    )
    .expect("weapon_icon must be visible when armed");
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((x as f32, y as f32));
    scene.on_event(right_mouse_event(true), &mut ctx);

    assert_eq!(
        scene.screens.current(),
        crate::logic::screens::GameScreenState::Description,
        "ПКМ по weapon_icon = описание предмета (sub_56E1A0 -> DescDlg)"
    );
}

/// ⛔ Замок против «додумки»: ПКМ окно реплики НЕ закрывает. Правка аудита §D п.22: доказательств
/// нет (`sub_477230` — CreditsMenu; у `DialogScreen` слот 37 = `sub_45F6F0`, мышь там только
/// ЛКМ-дописывание). Закрытие остаётся за `back` и четырьмя клавишами [`crate::logic::say`].
#[test]
fn a_right_click_does_not_close_the_say_window() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    let speaker = scene.hud_state().monitors[0].sys_name.clone();
    assert!(!speaker.is_empty(), "monitor rows carry a sys_name");
    assert!(scene.say_show(&speaker, "people.hacker_1"));
    assert!(scene.say_window_open());

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((400.0, 300.0));
    scene.on_event(right_mouse_event(true), &mut ctx);
    scene.on_event(right_mouse_event(false), &mut ctx);
    assert!(
        scene.say_window_open(),
        "ПКМ окно реплики не закрывает -- в оригинале для этого окна такого читателя нет"
    );
    // А Esc закрывает — проверка, что замок не сломал само окно.
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(!scene.say_window_open());
}

/// Подпись и пик: над скрытым нет ни имени (подпись подписывает нарисованное), ни
/// наведения курсора; увидели — есть оба.
#[test]
fn a_hidden_hostile_has_no_banner_and_no_cursor_pick_until_seen() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();

    let target = hostiles_of(&scene)
        .into_iter()
        .find(|index| unseen_by_squad(&scene, *index))
        .unwrap_or_else(|| {
            let (index, faction) = scene
                .bodies()
                .find(|(index, placement)| {
                    !scene.is_hostile_to_player(*index)
                        && placement.team != squad::PLAYER_TEAM
                        && unseen_by_squad(&scene, *index)
                })
                .map(|(index, placement)| (index, placement.team.clone()))
                .expect("нечем мерить туман");
            scene.debug_set_relation(
                alignment::PLAYER_FACTION,
                &faction,
                alignment::Relation::Enemy,
            );
            index
        });
    let name = scene.body(target).display_name.clone();
    assert!(!name.is_empty(), "у цели обязано быть имя для подписи");

    // Подписи: Tab зажат, тело в тумане — имени нет. Шрифт подписи догружает рендер
    // (`render`'s own lazy `ensure_font`); тесту он нужен раньше — тем же швом.
    scene.ensure_font(crate::level::banners::FONT);
    scene.pressed.tab = true;
    let banners_before: Vec<String> = scene
        .banner_overlays_inner(800, 600, true)
        .into_iter()
        .map(|(_, name, _, _, _)| name)
        .collect();
    assert!(
        !banners_before.contains(&name),
        "над скрытым врагом нет подписи"
    );

    // Пик: цель ставится ВПЛОТНУЮ к отряду (туман ещё держит — наблюдения не было), а БОЕЦ
    // уводится в сторону, чтобы его силуэт не стоял на луче: камера привязана к виду, не к
    // телу, и не двигается. Оба замера — один и тот же луч в одну и ту же геометрию;
    // разница между ними ТОЛЬКО туман.
    let anchor_body = scene
        .bodies()
        .find(|(_, placement)| placement.hex == anchor)
        .map(|(index, _)| index)
        .expect("anchor hex names a body");
    let anchor_hex = scene.body(anchor_body).hex;
    assert!(scene.debug_teleport_body_beside(target, anchor_body));
    assert!(scene.fog_hides_body(target), "наблюдения ещё не было");
    let far_hex = scene.body(target).hex; // стартовая точка цели — «далеко» для бойца
    assert!(scene.debug_teleport_body(anchor_body, far_hex));
    let aim = {
        let placement = scene.body(target);
        let point = Vec3::new(
            placement.position[0],
            placement.position[1],
            placement.position[2] + 0.95,
        );
        let view_projection = scene.camera.view_projection_matrix(800.0 / 600.0);
        crate::level::banners::project(&view_projection, point, 800, 600)
            .expect("цель обязана проецироваться в кадр")
    };
    let aim_at_target = |scene: &mut GameScene| {
        scene.frame_size = (800, 600);
        scene.cursor_screen = Some(aim);
        scene.update_cursor_pick();
        scene.cursor_pick.as_ref().is_some_and(|pick| {
            matches!(pick, crate::logic::pick::Pick::Body { id, .. } if *id as usize == target)
        })
    };
    assert!(
        !aim_at_target(&mut scene),
        "скрытое тело не попадает под курсор"
    );

    // Вернуть бойца (отряд снова видит цель), кадр зрения, и увести бойца тем же телепортом —
    // геометрия замера восстанавливается точно, меняется только память «уже видели».
    assert!(scene.debug_teleport_body(anchor_body, anchor_hex));
    scene.debug_observe_squad_sight();
    assert!(!scene.fog_hides_body(target));
    assert!(scene.debug_teleport_body(anchor_body, far_hex));
    assert!(
        aim_at_target(&mut scene),
        "увиденное тело ловится курсором тем же лучом в ту же геометрию"
    );

    let banners_after: Vec<String> = scene
        .banner_overlays_inner(800, 600, true)
        .into_iter()
        .map(|(_, name, _, _, _)| name)
        .collect();
    assert!(
        banners_after.contains(&name),
        "увиденный получает подпись (есть {banners_after:?}, ждали {name:?})"
    );
}

/// `M` (DIK `0x32`) opens the menu, and a second `M` while it is up does nothing at all —
/// in the original because `sub_56A420` is not being ticked, here because the overlay swallows
/// every key but `Esc`.
#[test]
fn the_m_key_opens_the_ingame_menu_and_a_second_m_cannot_reach_the_level() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    assert!(scene.options.is_none());
    let opened = scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(matches!(opened, SceneCmd::Redraw));
    assert!(scene.options.is_some(), "`M` opens the in-game menu");
    // ⛔ NOT an in-game screen: `Options` is not in `IN_GAME_SCREENS`, and the table renderer
    // must not be asked to draw a sheet over this port's own overlay.
    assert_eq!(scene.screens.current_name(), None);

    // A second `M` is swallowed by the overlay: `SceneCmd::Continue`, and the menu is the same
    // object (its staged values survive).
    let again = scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(
        matches!(again, SceneCmd::Continue),
        "the level's input manager is not running while the overlay is up"
    );
    assert!(scene.options.is_some());

    // ...and so is a gameplay key that would otherwise do something loud.
    let roofs_before = scene.floor_visibility;
    let home = scene.on_event(key_event(KeyCode::Home, true), &mut ctx);
    assert!(matches!(home, SceneCmd::Continue));
    assert_eq!(
        scene.floor_visibility, roofs_before,
        "`Home` must not toggle the roofs while the menu is up"
    );
}

/// ≙ `sub_510260` (`0x510260`: `call 0x5c2060; test al,al; jne 0x5c2750` —
/// непустая очередь актов тикает СКРИПТ вместо кадра логики хода `dword_70F5B0->vt[3]`):
/// пока сцена кампании играет, кольцо ходов стоит, а после опустошения очереди — снова тикает.
///
/// Счётчик ходов с `autoturn` растёт КАЖДЫЙ кадр работающего кольца (вне боя ход игрока
/// возвращается сам, и каждый возврат — новый `TurnEvent::Started`), поэтому он и есть
/// измеритель. h_house сразу после загрузки держит очередь: вступительные акты
/// (`context(h_house,0) & hero(player)`) идут ~26 с, так что 120 кадров «занято» — с запасом.
#[test]
fn a_busy_campaign_queue_holds_the_turn_ring_and_releases_it_when_the_scene_ends() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    // Реплики сцены ждут игрока (`PoL::SayAct` держит очередь) — подбадриваем тем же
    // приёмом, что и в проверке меню выше.
    let idle_ticks = |scene: &mut GameScene, ctx: &mut SceneCtx<'_>| {
        for _ in 0..60 {
            scene.tick(frame, ctx);
            if scene.say_line().is_some() {
                scene.on_event(key_event(KeyCode::Space, true), ctx);
            }
        }
    };

    let busy =
        crate::logic::pol::runtime::peek(|campaign| !campaign.queue().is_empty()).unwrap_or(false);
    assert!(
        busy,
        "у h_house сразу после загрузки играет вступительная сцена"
    );
    scene.autoturn = true;
    let frozen = scene.turn_counter;
    idle_ticks(&mut scene, &mut ctx);
    assert_eq!(
        scene.turn_counter, frozen,
        "непустая очередь актов обязана держать кольцо ходов (sub_510260)"
    );

    // ...и это НЕ вечная заморозка: очередь доиграла — кольцо снова тикает. Ждём опустошения
    // тем же циклом, каким проверка меню ждёт тишины (граница 4000 кадров — замер той
    // проверки: вступительная сцена h_house укладывается в ~1610).
    for _ in 0..4000 {
        scene.tick(frame, &mut ctx);
        if scene.say_line().is_some() {
            scene.on_event(key_event(KeyCode::Space, true), &mut ctx);
        }
        let quiet = crate::logic::pol::runtime::peek(|campaign| campaign.queue().is_empty())
            .unwrap_or(true);
        if quiet {
            break;
        }
    }
    assert!(
        crate::logic::pol::runtime::peek(|campaign| campaign.queue().is_empty()).unwrap_or(true),
        "вступительная сцена h_house не доиграла за 4000 кадров -- замер уехал"
    );
    let released = scene.turn_counter;
    idle_ticks(&mut scene, &mut ctx);
    assert!(
        scene.turn_counter > released,
        "после опустошения очереди кольцо ходов обязано тикать снова"
    );
}

/// F5, requirement 4: `I` (DIK `0x17`, `sub_56B270` -> `sub_550850`) is still -- and now
/// solely -- the way into the inventory.
#[test]
fn key_i_is_the_only_key_that_opens_the_inventory() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert!(
        scene.in_game_screens.contains_key("InventoryScreen"),
        "InventoryScreen.txt must load, or `open_screen` refuses and this measures nothing"
    );
    let _body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::Inventory);
}

/// **Замер владельца 2026-08-20: «экран инвентаря пустой — нет портрета ни у кого, подпись
/// `Hero Name`, характеристики `0/0`».**
///
/// Идёт настоящим путём: клавиша `I` открывает лист, [`GameScene::interface_overlay`] собирает
/// кадр (внутри него и `sync_in_game_screens`, и отрисовка портрета). Проверяются обе половины
/// `sub_46E0B0`: подпись `hero_name` = ОТОБРАЖАЕМОЕ имя (`sub_52B5B0`, поле `+16`) и картинка
/// `Pictures/Interface/Portraits/<sys_name>_big.tga` (`+4` плюс два указателя `0x6F25F8` /
/// `0x6F25FC`), — плюс левая колонка `sub_46D580`.
#[test]
fn the_hero_sheet_shows_a_portrait_a_name_and_real_traits() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::Inventory);

    let expected_name = scene.body(body).display_name.clone();
    let expected_portrait = crate::level::hud::hero_portrait_path(&scene.body(body).sys_name);
    let expected_traits = hero_trait_values(scene.body(body));
    assert!(
        !expected_name.is_empty(),
        "у выбранного тела должно быть отображаемое имя, иначе тест ничего не меряет"
    );
    assert!(
        expected_traits.iter().any(Option::is_some),
        "у выбранного тела должны быть характеристики, иначе тест ничего не меряет"
    );

    scene.frame_size = (800, 600);
    let frame = scene.interface_overlay(800, 600);

    // Картинка портрета ДЕЙСТВИТЕЛЬНО в кадре и действительно загрузилась: заглушка промаха
    // была бы 1x1, и именно она стояла бы здесь, не догрузи `load_portraits` большой портрет.
    let portrait = frame
        .quads
        .iter()
        .find(|quad| frame.textures[quad.texture].key == expected_portrait)
        .expect("большой портрет обязан попасть в кадр листа персонажа");
    let image = &frame.textures[portrait.texture].image;
    assert!(
        image.width > 1 && image.height > 1,
        "{expected_portrait} не загрузился: {}x{}",
        image.width,
        image.height
    );

    let screen = &scene.in_game_screens["InventoryScreen"];
    let widget_text = |name: &str| -> String {
        match &screen.widget(name).expect("виджет объявлен в таблице").body {
            crate::logic::interface::Body::Text(style) => style.text.clone(),
            other => panic!("{name} ожидался текстом, а он {other:?}"),
        }
    };
    assert_eq!(widget_text("hero_name"), expected_name);
    assert_ne!(
        widget_text("hero_name"),
        "Hero Name",
        "«подпись Hero Name» -- сам дефект: плейсхолдер таблицы так и остался на экране"
    );
    for (widget, expected) in HERO_TRAIT_WIDGETS.iter().zip(expected_traits) {
        if let Some(expected) = expected {
            assert_eq!(
                widget_text(widget),
                expected.to_string(),
                "виджет {widget} листа персонажа"
            );
        }
    }
    // Сопротивления идут форматом `%0.2d%%`, а вес -- `%0.2d/%0.2d`.
    assert_eq!(
        widget_text("shock_res"),
        format!("{}%", printf_0_2d(scene.body(body).resistances.shock))
    );
    assert!(
        widget_text("weight").contains('/') && widget_text("weight") != "00/00",
        "вес обязан прийти из снаряжения, а не остаться плейсхолдером: {}",
        widget_text("weight")
    );
}

/// F5, requirement 6 ≙ `sub_56EFF0` under `sub_56DE20`'s gate: `[`/`]` move the cursor over
/// the OCCUPIED slots of group `8`, skip the empty one, wrap around -- and do nothing at all
/// while the flag is down.
#[test]
fn the_bracket_keys_walk_the_quick_access_ring_and_only_while_the_flag_is_up() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    // The gate, first: with the flag down neither key may touch the cursor.
    scene.body_mut(body).fast_access_slot = Some(22);
    scene.on_event(key_event(KeyCode::BracketRight, true), &mut ctx);
    scene.on_event(key_event(KeyCode::BracketLeft, true), &mut ctx);
    assert_eq!(
        scene.body(body).fast_access_slot,
        Some(22),
        "`sub_56DE20` runs cases 1 and 2 only under `*(storage + 72) == 1`"
    );

    // Flag up: `]` walks forward through `GAPPY_RING` = [24, 26, 27] -- the grenade, the medikit
    // and the shield -- skipping the empty slot 23, skipping the WEAPON IN THE HANDS, and
    // wrapping past the last one back onto the first.
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(GAPPY_RING[0]);
    for expected in [26, 27, 24, 26] {
        scene.on_event(key_event(KeyCode::BracketRight, true), &mut ctx);
        assert_eq!(scene.body(body).fast_access_slot, Some(expected));
    }
    // `[` walks the other way, through the same ring, wrap included.
    for expected in [24, 27, 26, 24] {
        scene.on_event(key_event(KeyCode::BracketLeft, true), &mut ctx);
        assert_eq!(scene.body(body).fast_access_slot, Some(expected));
    }
    // [ВЫВОД ПОРТА] a cursor pointing nowhere enters the ring from the end the press came from.
    scene.body_mut(body).fast_access_slot = None;
    scene.on_event(key_event(KeyCode::BracketLeft, true), &mut ctx);
    assert_eq!(scene.body(body).fast_access_slot, Some(27));
    scene.body_mut(body).fast_access_slot = None;
    scene.on_event(key_event(KeyCode::BracketRight, true), &mut ctx);
    assert_eq!(scene.body(body).fast_access_slot, Some(24));

    // ...and the walk is visible to the player: the panel's `weapon_icon`/`ammo_desc`
    // redraw is the game channel (`sub_466B30` out of `WeaponSelector::visit`), which
    // [`Self::hud_state`] carries.
    // ⚠️ Прежняя строка «активный предмет: …» была порт-прибавкой
    // (`sub_56EFF0` не печатает ничего) и ушла из ленты в stderr ([`Self::tech_note`]) —
    // тест обновлён на это поведение: лента строку больше НЕ содержит.
    assert!(
        !scene
            .messages
            .iter()
            .any(|line| line.starts_with("активный предмет: ")),
        "«активный предмет: …» — техническая диагностика, в ленту не попадает (TD-L01), \
             got {:?}",
        scene.messages.last()
    );
}

/// F5, requirement 7 (the scene half): the flag the panel reads is the BODY's own live one,
/// not the `false` this port hard-coded while nothing could set it.
#[test]
fn the_hud_state_carries_the_selected_bodys_own_quick_access_flag() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let panel_flag = |scene: &GameScene| {
        scene
            .hud_state()
            .selected
            .expect("a body is selected")
            .fast_access
    };
    assert!(!panel_flag(&scene), "the body starts on its hands");
    scene.body_mut(body).fast_access = true;
    assert!(panel_flag(&scene), "and the panel follows the body");
}

/// **The owner's second defect report, 2026-08-14: «по `B` не меняется иконка предмета в
/// руках».**
///
/// ≙ `GameFormDetail::WeaponSelector::visit` (`sub_5736C0`), which asks
/// `sub_516A10(inv, 0x7FF)` and branches on the item's CLASS: the weapon arm (`sub_56F860`)
/// draws the icon, the cartridge line and the three fire-mode buttons; the grenade/medikit arms
/// (`sub_56F640`/`sub_56F750`) draw the icon alone.
///
/// Both sides of the border, and every field the two arms differ in.
#[test]
fn the_panel_shows_the_active_item_not_the_item_in_the_hands() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let panel = |scene: &GameScene| {
        scene
            .hud_state()
            .selected
            .expect("a body is selected -- the fixture selected it")
    };

    // Flag down: the weapon in the hands, with its cartridge and its prices.
    let hands = panel(&scene);
    let gun_icon = hands
        .weapon_icon
        .clone()
        .expect("`du` names an item_shader");
    assert!(hands.active_is_weapon);
    assert!(
        hands.shot_costs.iter().any(Option::is_some),
        "a weapon prices at least one mode"
    );
    assert!(
        !hands.ammo_text.is_empty(),
        "the cartridge line is the weapon arm's own"
    );
    assert!(
        hands.can_reload,
        "5 of `du`'s magazine and a box of the same calibre in the pack"
    );

    // Flag up, cursor on the GRENADE (slot 24): a different icon, no cartridge line, no prices,
    // and nothing to reload.
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(24);
    let thrown = panel(&scene);
    let grenade_icon = thrown
        .weapon_icon
        .clone()
        .expect("`granate` names an item_shader too");
    assert_ne!(
        grenade_icon, gun_icon,
        "the panel used to keep showing the gun -- that IS the reported defect"
    );
    assert!(
        !thrown.active_is_weapon,
        "class 4 takes `sub_56F640`, not `sub_56F860`"
    );
    assert_eq!(
        thrown.shot_costs,
        [None, None, None],
        "a grenade prices no fire mode, so all three buttons go grey"
    );
    assert_eq!(
        thrown.ammo_text, "",
        "only the weapon arm names a cartridge"
    );
    assert!(
        !thrown.can_reload,
        "`sub_566AD0` opens with `sub_516A10(inv, 1)` and a grenade is not it"
    );

    // ...and back onto the gun, by moving the cursor rather than by dropping the flag: the
    // panel follows the CURSOR, not the flag.
    scene.body_mut(body).fast_access_slot = Some(3);
    let back = panel(&scene);
    assert_eq!(back.weapon_icon.as_deref(), Some(gun_icon.as_str()));
    assert!(back.active_is_weapon);
}

/// **L3б, вторая попытка** (живой прогон 2026-08-19: «после перехода на `china_town`
/// по-прежнему нельзя ходить»).
///
/// Чистки по потере фокуса не хватило: отпускание `Shift`а теряется и там, где события фокуса
/// не приходят вовсе (системная комбинация, окно поверх, переключение раскладки). У оригинала
/// такого класса дефектов нет ПО УСТРОЙСТВУ — `sub_56A420` каждый кадр читает живой массив
/// DirectInput, а не собирает его из рёбер. Аналог этого массива у порта —
/// [`UiEvent::Modifiers`], и он обязан ПЕРЕБИВАТЬ защёлку.
///
/// Тест меряет то, из-за чего владелец не мог ходить: после сообщения платформы «`Shift` не
/// нажат» клик по карте обязан выбирать менеджер ХОДЬБЫ, а не поворота.
#[test]
fn the_platforms_own_modifier_state_beats_a_stuck_latch() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

    // Нажатие пришло, отпускание потерялось — ровно то состояние, в котором оказывался владелец.
    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(scene.held_keys.shift);
    assert!(
        crate::logic::cursor_manager::adviser(scene.held_keys, scene.sticky_modes()).rotate,
        "залипший `Shift` — это и есть `Rotate`: `sub_56DCB0` не смотрит больше ни на что"
    );

    // Платформа сообщает ПОЛНОЕ состояние: ничего не нажато.
    scene.on_event(
        UiEvent::Modifiers {
            shift: false,
            ctrl: false,
            alt: false,
            logo: false,
        },
        &mut ctx,
    );
    assert!(
        !scene.held_keys.shift,
        "состояние платформы обязано перебивать защёлку — иначе клик по карте так и останется поворотом"
    );
    assert!(!scene.pressed.shift, "и второй массив порта тоже");
    assert!(!crate::logic::cursor_manager::adviser(scene.held_keys, scene.sticky_modes()).rotate);

    // ...и обратная сторона: платформа говорит «зажат» — флаг встаёт, даже если ребра не было.
    scene.on_event(
        UiEvent::Modifiers {
            shift: true,
            ctrl: true,
            alt: false,
            logo: true,
        },
        &mut ctx,
    );
    assert!(scene.held_keys.shift && scene.held_keys.ctrl && !scene.held_keys.alt);
    assert!(scene.pressed.shift);
}

/// ≙ `sub_465730` (код 2 → контроллер 1) → `sub_56E060` ветка 1 = `sub_56B0E0`:
/// одинарный клик по значку техники ВЫДЕЛЯЕТ машину, камеру не трогает -- камера только у
/// кода 3 (двойной клик).
///
/// 🔴 Красная ДО правки: порт выделял И вёл камеру одним кликом.
#[test]
fn a_single_click_on_a_vehicle_icon_selects_it_without_moving_the_camera() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "нужен значок техники");
    scene.select(hacker);

    // Клик идёт через `Self::frame_size` -- она должна совпасть с раскладкой,
    // по которой вычислен курсор.
    scene.frame_size = (1280, 720);
    let (width, height) = (1280, 720);
    let frame = scene.icon_frame(width, height);
    let icon = frame
        .vehicles
        .iter()
        .find(|icon| icon.body == robot)
        .cloned()
        .expect("взломанная машина обязана дать значок");
    scene.cursor_screen = Some(((icon.x + 2) as f32, (icon.y + 2) as f32));
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Pressed,
        },
        &mut ctx,
    );
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Released,
        },
        &mut ctx,
    );
    assert_eq!(
        scene.selected(),
        Some(robot),
        "одинарный клик по значку техники выделяет машину"
    );
    assert!(
        !scene.camera().is_flying(),
        "одинарный клик по значку техники камеру НЕ ведёт -- камера только у кода 8"
    );
}

/// ≙ `sub_465730` + `sub_56E060`: двойной клик по значку техники -- камера;
/// выделение к этому моменту уже стоит (первый клик пары дал код 2). Наблюдаемый итог
/// двойного клика -- «выделено И камера», как и помнит владелец.
#[test]
fn a_double_click_on_a_vehicle_icon_selects_and_then_brings_the_camera() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "нужен значок техники");
    scene.select(hacker);

    // Клик идёт через `Self::frame_size` -- она должна совпасть с раскладкой,
    // по которой вычислен курсор.
    scene.frame_size = (1280, 720);
    let (width, height) = (1280, 720);
    let frame = scene.icon_frame(width, height);
    let icon = frame
        .vehicles
        .iter()
        .find(|icon| icon.body == robot)
        .cloned()
        .expect("взломанная машина обязана дать значок");
    scene.cursor_screen = Some(((icon.x + 2) as f32, (icon.y + 2) as f32));
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    // Первый клик пары -- выделение, камеры нет.
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Pressed,
        },
        &mut ctx,
    );
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Released,
        },
        &mut ctx,
    );
    assert_eq!(
        scene.selected(),
        Some(robot),
        "первый клик пары выделяет машину"
    );
    // Второй клик -- двойной: полёт камеры к машине.
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Pressed,
        },
        &mut ctx,
    );
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Released,
        },
        &mut ctx,
    );
    let destination = scene
        .camera()
        .flight_destination()
        .expect("второй клик пары обязан запустить полёт камеры к машине")
        .position;
    // Глаз на FOCUS_DISTANCE от точки наведения -- тот же расчёт, что и у врага выше.
    let aimed = glam::Vec3::from_array(crate::logic::camera_take::EntityTake::focus_point(
        scene.body(robot).position,
    ));
    let gap = destination.distance(aimed);
    assert!(
        (gap - crate::level::camera::Camera::FOCUS_DISTANCE).abs() < 0.5,
        "камера обязана навестись на машину: глаз в {destination:?}, точка наведения              {aimed:?}, между ними {gap}"
    );
}

/// `Alt`+цифра выделяет ВЗЛОМАННУЮ ТЕХНИКУ, `Ctrl`+цифра выделения не трогает вовсе.
///
/// ≙ `sub_56A420` (`[ДИЗ]` в [`GameScene::digit_icon_key`]): `Alt` идёт в список
/// `GameScreen+152` (`GameScreen::HackVehicleMgr::Icon`) и выделяет, `Ctrl` — в список
/// `GameScreen+148` и только ведёт камеру.
///
/// ⛔ Обе половины краснеют на наивной реализации, и это проверено МУТАЦИЕЙ: если убрать
/// разбор модификаторов и оставить прежнее «любая цифра выделяет бойца отряда», первая
/// половина выделит человека вместо машины, а вторая уведёт выделение с машины на человека.
#[test]
fn alt_digit_takes_the_hacked_vehicle_and_ctrl_digit_leaves_the_selection_alone() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows -- see Scripts/Spawn/h_house.txt");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    // `sub_56B0E0(target, 0)` уже сделал робота выделенным; вернуть выделение человеку, иначе
    // ни одна из двух половин ничего не измерит.
    scene.select(hacker);
    assert_eq!(scene.selected(), Some(hacker));

    scene.on_event(
        UiEvent::Modifiers {
            shift: false,
            ctrl: false,
            alt: true,
            logo: false,
        },
        &mut ctx,
    );
    scene.on_event(key_event(KeyCode::Digit1, true), &mut ctx);
    assert_eq!(
        scene.selected(),
        Some(robot),
        "`Alt`+`1` берёт ПЕРВУЮ взломанную машину, а не бойца отряда"
    );

    scene.on_event(
        UiEvent::Modifiers {
            shift: false,
            ctrl: true,
            alt: false,
            logo: false,
        },
        &mut ctx,
    );
    scene.on_event(key_event(KeyCode::Digit1, true), &mut ctx);
    assert_eq!(
        scene.selected(),
        Some(robot),
        "`Ctrl`+`1` — камера к замеченному врагу; выделение остаётся на машине"
    );
}

/// M8 block 8, wired end to end on a shipped map: the `H` key arms the mode, the next click
/// runs `sub_562040`'s gates and `sub_56FBF0`'s roll, and a taken robot is the player's
/// **forever**.
///
/// `h_house` ships three robots (two `patrol_drone`, one `cyber_spider`) against the player's
/// own `wisdom 70` body, so the whole chain runs against real `tech.txt`/`people.txt` numbers
/// rather than a fixture. The actor's wisdom is raised for the roll alone: at the shipped
/// `70 vs 60` the chance is exactly `0.5` and the outcome would be a coin flip on the level's
/// seed, which would make this test say nothing on half the runs.
#[test]
fn arming_hack_mode_and_clicking_a_robot_takes_it_for_the_player_forever() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows -- see Scripts/Spawn/h_house.txt");
    };
    // Out of combat `sub_5C3800` skips gate 5 AND makes `AccessibilityCalcer` ignore the move
    // budget, which is the state a player hacks in before the shooting starts.
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);

    // The `H` key is the ORIGINAL's binding (`locale.txt`), and the bit is sticky.
    assert!(!scene.debug_hack_mode());
    scene.toggle_hack_mode();
    assert!(scene.debug_hack_mode(), "sub_56B700 raised the bit");

    // The cursor manager the click will resolve is `3 Hack`, over the whole chain -- with a
    // selection, without one, over a body or over nothing.
    assert_eq!(
        cursor_manager::select_manager(
            false,
            scene.cursor_selection(),
            cursor_manager::adviser(cursor_manager::HeldKeys::default(), scene.sticky_modes()),
            scene.cursor_target(),
        ),
        CursorManager::Hack,
        "the sticky bit alone reaches Hack, with no key held"
    );

    let intelligence = scene.body(robot).intelligence;
    assert!(
        intelligence > 0,
        "a shipped robot row carries a real `intelligence`"
    );
    let reward = scene.body(robot).experience_for_hack;
    assert!(reward > 0, "a shipped robot row pays for being hacked");
    // A certain success: `(500 - intelligence) * 2 + 30` is far past 100, so `sub_527440`
    // takes its `1.0f` branch and only a `1.0` draw could still fail.
    scene.body_mut(hacker).wisdom = 500;
    let experience_before = scene
        .body(hacker)
        .experience
        .expect("a person carries an experience pool")
        .exp;
    let messages_before = scene.debug_messages().len();

    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");

    assert_eq!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "sub_5287F0(target, 4): the robot joins side 4"
    );
    assert_eq!(
        turn::side_of_team(&scene.body(robot).team),
        Some(turn::Side::Player)
    );
    assert_eq!(
        scene
            .body(hacker)
            .experience
            .map(|experience| experience.exp),
        Some(experience_before + reward),
        "the hacker is paid tech.txt::expirience_for_hack"
    );
    assert_eq!(
        scene.selected,
        Some(robot),
        "sub_56B0E0 makes the hacked robot the selected unit"
    );
    assert!(
        scene.debug_messages().len() > messages_before,
        "`gf_hack_succeed` must reach the message pane, not just the log"
    );

    // Irreversible, and visible as such: the robot is now on the actor's own side, so gate 3
    // (`gf_can_not_hack_teammate`, «Уже взломан.») refuses a second attempt.
    scene.select(hacker);
    assert!(!scene.debug_hack(robot), "a teammate cannot be hacked");
    assert_eq!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "and nothing took it back"
    );
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.strings.get("gf_can_not_hack_teammate")),
    );
}

/// **(а): взлом стирает бывшую подкоманду** — ≙ `[ДИЗ 0x528979]`
/// `sub_5287F0 → sub_51F9E0(e, 0)`: единственная дверь смены стороны уничтожает контекст
/// подкоманды (`sub_4FB390(e) == 0` после неё). Дрон `h_house` стоит с `label = pt_p` →
/// `ai.txt pt_p → subteam police` [ДАН], и после взлома имя `"police"` у него остаться не
/// должно: у оригинала писателя контекста, кроме данных расстановки, нет вовсе
/// (`[ПСК 0x5526E0:130..143]`), а дверь его стирает всегда.
///
/// Краснеет на наивной реализации «взлом правит только сторону»: первый assert после
/// `debug_hack` видит `"police"` вместо пустоты.
#[test]
fn a_hacked_drone_drops_its_old_subcommand_like_the_original() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    assert_eq!(
        scene.body(robot).subteam,
        "police",
        "[ДАН] ai.txt pt_p -> police: до взлома дрон в подкоманде полиции"
    );
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");

    assert_eq!(
        turn::side_of_team(&scene.body(robot).team),
        Some(turn::Side::Player),
        "взлом сменил сторону -- это уже проверено раньше, здесь опора теста"
    );
    assert!(
        scene.body(robot).subteam.is_empty(),
        "sub_51F9E0(e, 0) @ 0x528979 стёр контекст подкоманды, а в порту осталось {:?}",
        scene.body(robot).subteam,
    );
}

/// **(в): шов инвариантов молчит на шипнутой карте и на правильном взломе, но
/// краснеет на расщеплённом состоянии.** Первая половина — «наивная реализация» сама по себе:
/// дрон с нестертым `subteam` (`"police"` при стороне `4`) — это нарушение инварианта
/// «subteam согласован с ai.txt», и до фикса (а) вторая половина краснела бы на нём. Третьей
/// четвертью шов рвут законным расщеплением двух хозяев стороны (слово правится, строка
/// остаётся — класс R4a1b) и требуют, чтобы он КРИЧАЛ: шов, который не умеет краснеть, не
/// сторож.
#[test]
fn the_consistency_seam_is_quiet_on_a_shipped_map_and_loud_on_a_torn_state() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert!(
        scene.debug_consistency_violations().is_empty(),
        "на свежей h_house всё согласовано: {:?}",
        scene.debug_consistency_violations()
    );

    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");
    assert!(
        scene.debug_consistency_violations().is_empty(),
        "после взлома (дверь sub_5287F0) состояние обязано остаться согласованным: {:?}",
        scene.debug_consistency_violations()
    );

    // Расщепление: слово правится мимо строки (класс R4a1b). Шов обязан заметить.
    let victim = scene
        .bodies()
        .find(|(number, placement)| {
            *number != robot && placement.team == squad::PLAYER_TEAM && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("на h_house есть живое тело стороны игрока");
    scene.entities.set_team(victim, registry::TEAM_ENEMY);
    let violations = scene.debug_consistency_violations();
    assert!(
        violations.iter().any(|line| line.contains("сторона:")),
        "слово 2 при строке player обязано попасть в нарушения: {violations:?}"
    );
}

/// F4: **один взлом — ровно одна панель техники.** Живой лог показал обратное: игрок взял
/// ОДНОГО робота, а по верху экрана зажглись ТРОЕ, потому что `icon_frame` набирал список
/// вовсе без команды (`is_vehicle && is_robot && !dead`).
///
/// В оригинале список `HackVehicleMgr` пополняет только `sub_570D30`, только по событию `3`
/// (`ChangeTeam`, `sub_5287F0`), и внутри стоит `cmp eax, 4` / `jne` @ `0x570D8B` — команда
/// РОВНО `player`. Здесь это проверено на шипнутой карте: `h_house` ставит нескольких живых
/// роботов, и до взлома панелей быть не должно ВООБЩЕ, а после — ровно одна, того самого
/// тела, и с жёлтой рамкой (взломанный робот становится выделенным, `sub_56B0E0`).
#[test]
fn only_robots_on_the_player_side_get_a_hack_panel() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    // Ради самого дефекта: роботов на карте должно быть БОЛЬШЕ одного, иначе «показал троих»
    // этим тестом не поймать.
    let live_robots = scene
        .bodies()
        .filter(|(index, placement)| {
            placement.is_vehicle && placement.is_robot && !scene.is_dead(*index)
        })
        .count();
    assert!(
        live_robots > 1,
        "h_house ships three robots -- got {live_robots}"
    );

    // До взлома все они чужие ⇒ ряд техники ПУСТ. Старый предикат дал бы здесь `live_robots`.
    assert!(
        scene.icon_frame(1024, 768).vehicles.is_empty(),
        "ни один робот ещё не в команде игрока -- панелей быть не должно"
    );

    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");
    assert_eq!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "sub_5287F0(target, 4)"
    );

    let vehicles = scene.icon_frame(1024, 768).vehicles;
    assert_eq!(
        vehicles.len(),
        1,
        "один взлом = одна панель; получено {:?}",
        vehicles.iter().map(|icon| icon.body).collect::<Vec<_>>()
    );
    assert_eq!(vehicles[0].body, robot, "и это ровно взломанное тело");
    assert_eq!(vehicles[0].number, 1, "номер -- порядковый, с единицы");
    // Подсветка -- «это текущее выделенное тело», а не «взломан»: `sub_56B0E0` сделал
    // взломанного робота выделенным, значит рамка горит.
    assert_eq!(scene.selected, Some(robot));
    assert!(vehicles[0].selected);
    assert_eq!(
        vehicles[0].picture,
        crate::level::enemy_icons::HACK_PICTURES[1]
    );

    // ...а стоит выделить кого-то другого -- панель остаётся, рамка гаснет. Именно это
    // отличает «выделен» от «взломан»: список не меняется, кадр иконки меняется.
    scene.select(hacker);
    let vehicles = scene.icon_frame(1024, 768).vehicles;
    assert_eq!(
        vehicles.len(),
        1,
        "список ведётся командой, а не выделением"
    );
    assert!(!vehicles[0].selected);
    assert_eq!(
        vehicles[0].picture,
        crate::level::enemy_icons::HACK_PICTURES[0]
    );
}

/// [ДИЗ] `HumanIcons::sub_570C70` спрашивает у сущности слот 5 (`AsHuman`) и выходит на
/// `0x570CA5`, если тот вернул NULL — то есть ЛЕВЫЕ панели отряда не видят технику вовсе,
/// и проверка команды до неё даже не доходит. У `VehicleEntity` слот 5 — это
/// `0x4ED350 = xor eax,eax; ret`.
///
/// Дефект, который тест ловит (найден владельцем на живом запуске 2026-08-13): взломанный
/// робот получал СВОЮ верхнюю панель и одновременно занимал строку в стопке отряда — с пустой
/// аватаркой, потому что портрет ему взять неоткуда. Разбор:
#[test]
fn a_hacked_robot_takes_a_top_panel_but_never_a_squad_row() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };

    let rows_before = scene.hud_state().monitors.len();

    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");
    assert_eq!(scene.body(robot).team, squad::PLAYER_TEAM);

    // Верхняя панель ему полагается...
    assert_eq!(scene.icon_frame(1024, 768).vehicles.len(), 1);

    // ...а строка в отряде -- нет. Ни одной новой, и ни одной без имени.
    let monitors = scene.hud_state().monitors;
    assert_eq!(
        monitors.len(),
        rows_before,
        "взломанный робот не имеет права занимать строку отряда: слот 5 отдаёт NULL"
    );
    assert!(
        monitors.iter().all(|row| row.body != robot),
        "тело робота #{robot} оказалось в стопке отряда"
    );
    assert!(
        monitors.iter().all(|row| !row.sys_name.is_empty()),
        "пустое имя = пустая аватарка = та самая маскировка дефекта"
    );
}

/// M8 block 8: `sub_567AD0` deducts its ten movement points on the COMMON tail of both
/// outcomes -- a failed hack is paid for exactly like a successful one.
///
/// In combat, because that is the only state `sub_518DF0` deducts anything in at all
/// (`crate::logic::movepoints::spend_mp`'s own doc).
#[test]
fn a_hack_costs_ten_move_points_in_combat_whether_it_works_or_not() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(true));
    scene.select(hacker);
    // Enough to buy the whole map, so gate 4's budget test cannot be what refuses.
    scene.body_mut(hacker).current_mp = Some(1_000);
    // The lowest chance the gate can leave: equal wisdom -> exactly 30 %. Whichever way the
    // level's own seed sends this roll, the price is the same.
    let intelligence = scene.body(robot).intelligence;
    scene.body_mut(hacker).wisdom = intelligence;
    scene.body_mut(hacker).wisdom_bonus = 0;

    stand_next_to(&mut scene, hacker, robot);
    let outcome = scene.debug_hack(robot);
    assert_eq!(
        scene.body(hacker).current_mp,
        Some(1_000 - hack::MP_COST),
        "ten points, {} (sub_518DF0(stats, -10))",
        if outcome { "won" } else { "lost" }
    );
    // ...and the loss really is a loss: nothing changed sides and nothing was paid.
    if !outcome {
        assert_ne!(scene.body(robot).team, squad::PLAYER_TEAM);
    }
}

/// M8 block 8: gate 6 (`0x562769`, `jge`) refuses a robot brighter than the hacker, and says
/// so on the screen rather than in the log alone.
#[test]
fn a_robot_brighter_than_the_hacker_refuses_with_the_shipped_line() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    let intelligence = scene.body(robot).intelligence;
    scene.body_mut(hacker).wisdom = intelligence - 1;
    scene.body_mut(hacker).wisdom_bonus = 0;
    assert!(!scene.debug_hack(robot));
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.strings.get("gf_no_wisdom_4_hack")),
    );
    assert_ne!(scene.body(robot).team, squad::PLAYER_TEAM);

    // ...and ONE point of implant bonus is enough to pass it, because the gate is `jge` and
    // `sub_516C50` adds the worn bonus in. Both halves of one line.
    scene.body_mut(hacker).wisdom_bonus = 1;
    // The roll itself is the level seed's business; what is asserted is that the GATE no
    // longer refuses.
    stand_next_to(&mut scene, hacker, robot);
    let _rolled = scene.debug_hack(robot);
    assert_ne!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.strings.get("gf_no_wisdom_4_hack")),
        "the refusal must be gone"
    );
}

/// M8 block 8: a `type = tech` body (a car, a gate) is not hackable at all -- `sub_517300`.
#[test]
fn a_vehicle_that_is_not_a_robot_is_refused_outright() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let hacker = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places the player");
    let Some(vehicle) = scene
        .bodies()
        .find(|(_, placement)| placement.is_vehicle && !placement.is_robot)
        .map(|(number, _)| number)
    else {
        return;
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    assert!(!scene.debug_hack(vehicle));
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.strings.get("gf_no_ent_4_hack")),
    );
}

/// **`R4b`, тест 2: вещи погибшего лежат НА ЗЕМЛЕ и достаются с земли, а не из трупа.**
///
/// То есть дому трупа склад не нужен, и он его не несёт: `sub_582180` опустошает склад ДО
/// развилки по биту `0x200000` (`[ДИЗ 0x5822C6..0x58238B]` против `0x582399`).
#[test]
fn the_dead_bodys_belongings_lie_on_the_ground_and_not_on_the_corpse() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let index = scene
        .bodies()
        .find(|(_, body)| {
            body.inventory
                .iter_group(crate::logic::death::Group::Everything)
                .count()
                > body
                    .inventory
                    .iter_group(crate::logic::death::Group::Implants)
                    .count()
        })
        .map(|(number, _)| number)
        .expect("h_house ставит тело, несущее не только импланты");
    // `R4c`: снимок размещения берётся ДО смерти — после неё записи нет, и «где лежит
    // выпавшее» спрашивают уже не у тела.
    let placement = scene.body(index).clone();

    scene.retire_dead_body(index, false, None);

    assert!(
        scene.try_body(index).is_none(),
        "у трупа не осталось ничего: ни склада, ни самой записи"
    );
    // Вещи лежат на земле под тем гексом, где тело упало, и достаются ОТТУДА — тем же
    // `ground_entries_under`, которым их берёт клик по слоту земли.
    let on_the_ground = scene.ground_entries_under(&placement);
    assert!(
        !on_the_ground.is_empty(),
        "выпавшее лежит на гексе, где тело упало"
    );
    let (entry, _) = on_the_ground[0].clone();
    assert!(
        scene.debug_world_drops().get(entry).is_some(),
        "и живёт оно в складе земли, а не в кармане трупа"
    );
    // Дом трупа склада не несёт вовсе: спрашивать его не у кого и незачем.
    let laid = scene.debug_corpse_display(index);
    assert_eq!(laid.len(), 1, "труп в доме есть");
}

/// Приёмка того же класса, что ключ ВИДЕН на полке рюкзака
/// НАРИСОВАННЫМ (иконка `equipment/picklock` в кадре листа) и КЛИКАЕТСЯ (встаёт на
/// курсор). Красный до правки: у [`crate::logic::Carried::Key`] не было ни футпринта
/// ([`crate::logic::slots::footprint`]), ни иконки ([`crate::logic::slot_view::icon_path`])
/// -- предмет уходил в overflow, картинки в кадре не было, кликать было нечего.
/// Ключ выдаётся швом `debug_give_set("picklock")` -- набору `picklock = key(picklock)`
/// из шипнутого `item_sets.txt` [ДАН].
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_key_shows_on_the_backpack_shelf_and_clicks_onto_the_cursor() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    assert!(
        scene.debug_give_set("picklock"),
        "ключ выдан швом give_set (набор picklock из item_sets.txt)"
    );
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Сначала кадр: таблица слотов грузится лениво, кадром интерфейса (то же делает рендер).
    let keys = scene.debug_interface_picture_keys();
    assert!(
        keys.iter().any(|key| key.contains("equipment/picklock")),
        "иконки ключа нет в нарисованном кадре листа: {keys:?}"
    );

    let layout = scene
        .inventory_layout()
        .expect("экран открыт -- раскладка строится");
    let backpack = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_BACKPACK")
        .expect("S_BACKPACK в раскладке инвентаря");
    let key = backpack
        .items
        .iter()
        .find(|item| item.icon.contains("picklock"))
        .expect("ключ стоит на полке рюкзака, а не в overflow");
    // [ДАН equipment.txt: picklock 2×6] × ячейка 10 px [ДИЗ 0x486129] = 20×60.
    assert_eq!(key.footprint, (2, 6), "бокс ключа -- его строка таблицы");
    assert_eq!(
        [key.rect[2] - key.rect[0], key.rect[3] - key.rect[1]],
        [20, 60],
        "прямоугольник полки -- бокс в пикселях"
    );

    // КЛИК по полке -- ключ на курсор, с полки исчезает (sub_5B0FB0-семья).
    let [left, top, right, bottom] = key.rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(scene.held_item.is_some(), "ключ встал на курсор");
    assert!(
        !scene
            .inventory_layout()
            .expect("экран открыт")
            .groups
            .iter()
            .any(|group| group
                .items
                .iter()
                .any(|item| item.icon.contains("picklock"))),
        "ключ с полки ушёл на курсор"
    );
}

/// СТРАЖ живого клика: клик по полке обязан работать СРАЗУ после открытия окна,
/// БЕЗ единого нарисованного кадра. У оригинала таблица слотов (`dword_7111F0`) -- одноразовая
/// загрузка (`[ДИЗ 0x589DE0 -> 0x5B1D80 -> 0x5B1DB0]`, флаг `dword_71120C & 1`), а форма
/// листа живёт с момента открытия (`[ДИЗ 0x550850` -> `sub_589A80` -> ctor `sub_5892F0]`);
/// что и загрузка сидит на жизни формы, а не на рисовании, -- ВЫВ (аннотация `0x589DE0`).
/// Порт строил таблицу только в кадровом сборщике интерфейса, и
/// клик, пришедший раньше первого кадра, умирал молча: `inventory_layout` отвечал `None`.
/// Красный ДО правки: клик по деньгам полки не зачисляет кошелёк.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_shelf_click_works_before_the_first_drawn_frame() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let _hacker = a_player_hacker_at_the_atm(&mut scene, 61);

    assert!(scene.debug_click_object("bmachine"));
    assert_eq!(scene.current_screen(), Some("InventoryScreen"));

    // СОЗНАТЕЛЬНО ни одного кадра интерфейса: ни `debug_interface_picture_keys`, ни
    // `screenshot` -- клик идёт по «ещё не нарисованному» окну, как у живого игрока,
    // чей клик успел прийти между открытием окна и отрисовкой.
    let _ = scene.debug_screen_click(656, 496, 1280, 720);
    assert_eq!(
        scene.debug_money(),
        1100,
        "клик по деньгам полки до первого кадра обязан пополнить кошелёк (sub_52C360)"
    );
}

/// Выпавшие предметы РИСУЮТСЯ в 3D-мире. У оригинала запись реестра дропа
/// (`sub_53DD60`) тем же жестом рождает `ScatteredItem` -- модель `Animations/skins/
/// items/<item_model>.skin` на скелете `item.skel`, посаженную на «пол + 0.1»
/// (`[ДИЗ 0x40F350]`, разведка `docs/audit/2026-09-06-kdr100-scattered-items-render.md`);
/// подъём (`sub_545B60` -> `sub_401720`) модель из кадра убирает. До задачи порт держал
/// дроп только в реестре (полка листа), в 3D-мире моделей не было никогда.
///
/// Шов -- НАРИСОВАННЫЙ слой: [`Self::debug_scattered_items`] строит тот же список, который
/// уходит в рендер этим кадром, поэтому проверка мерит кадр, а не реестр.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_kill_draws_scattered_models_and_a_pickup_takes_one_away() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    // Жертва и гекс -- те же, что у полки `S_GROUND` (corpse_drops...): 2652.
    let victim = scene.debug_spawn_at("stormtrooper_2", 2652);
    assert_ne!(victim, 0, "жертва заспавнилась");
    scene.debug_kill_body(victim, Some(hacker));
    let dropped = scene.debug_ground_descriptions();
    assert!(
        !dropped.is_empty(),
        "с трупа ничего не выпало -- тест мерил бы пустоту"
    );

    // КАЖДОЙ записи реестра отвечает нарисованная модель.
    let drawn = scene.debug_scattered_items();
    assert_eq!(
        drawn.len(),
        dropped.len(),
        "выпало {}, а нарисовано {} -- порт не рисует выпавшие предметы: {drawn:?}",
        dropped.len(),
        drawn.len()
    );
    // Патроны с трупа стоят СВОЕЙ моделью: item_model `shells_new/standart_rifle_shell`.
    assert!(
        drawn
            .iter()
            .any(|item| item.kind.contains("standart_rifle_shell")),
        "модели патронов нет в кадре: {drawn:?}"
    );
    // Позиция модели -- позиция записи дропа, посаженная на «пол + 0.1»
    // (`[ДИЗ 0x40F5B5..0x40F5CA]`); x/y -- тот самый разброс ±0.45.
    let drops = scene.debug_world_drops();
    for item in &drawn {
        let laid = drops.iter().any(|(_, ground)| {
            (ground.position[0] - item.position[0]).abs() < 1e-4
                && (ground.position[1] - item.position[1]).abs() < 1e-4
                && (item.position[2] - (ground.position[2] + 0.1)).abs() < 1e-4
        });
        assert!(
            laid,
            "модель {item:?} не стоит ни на одной записи дропа (пол + 0.1)"
        );
    }

    // Подъём ОДНОГО предмета трактом игрока (клик по полке, `sub_5B0FB0`) -- модель ушла.
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Сначала кадр: таблица слотов грузится лениво, кадром интерфейса (то же делает рендер).
    let _ = scene.debug_interface_picture_keys();
    let layout = scene
        .inventory_layout()
        .expect("экран открыт -- раскладка строится");
    let ground = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке инвентаря");
    assert!(!ground.items.is_empty(), "полка пуста -- поднимать нечего");
    let [left, top, right, bottom] = ground.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(scene.held_item.is_some(), "предмет с пола встал на курсор");
    let after = scene.debug_scattered_items();
    assert_eq!(
        after.len(),
        drawn.len() - 1,
        "поднятый предмет обязан исчезнуть из кадра: было {drawn:?}, стало {after:?}"
    );
}

/// СТРАЖ половины дефекта: дроп с убитого ВИДЕН на полке `S_GROUND`, когда боец
/// стоит на гексе смерти, и поднимается КЛИКОМ по полке («клик взял», `sub_5B0FB0`). Порт не
/// рисует предметы в мире (долг рендера, n.log 654/676/698) -- лист персонажа здесь
/// единственные «глаза», поэтому полка обязана показывать ровно то, что лежит под ногами.
/// Сегодня зелёный: половину пола волна KDR-85/86 не ломала; тест держит её красной при
/// любой будущей правке полки.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn corpse_drops_show_on_the_shelf_and_a_click_lifts_one() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    // Жертва в соседнем гексе: тот же «киоск» банкомата, его 2652 -- уличная клетка.
    let victim = scene.debug_spawn_at("stormtrooper_2", 2652);
    assert_ne!(victim, 0, "жертва заспавнилась");
    scene.debug_kill_body(victim, Some(hacker));
    let dropped = scene.debug_ground_descriptions();
    assert_eq!(
        dropped.len(),
        8,
        "with трупа выпало 8 предметов: {dropped:?}"
    );

    // Игрок встаёт НА гекс трупа и открывает лист по I -- «пол под ногами» (UsualGround).
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Сначала кадр: таблица слотов грузится лениво, кадром интерфейса (то же делает рендер).
    let keys = scene.debug_interface_picture_keys();
    assert!(
        keys.iter().any(|key| key.contains("armors/storm")),
        "иконок брони с трупа нет в кадре листа: {keys:?}"
    );
    let layout = scene
        .inventory_layout()
        .expect("экран открыт -- раскладка строится");
    let ground = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке инвентаря");
    assert!(
        !ground.items.is_empty() && ground.items.len() <= dropped.len(),
        "полка показывает весь дроп в радиусе 2.0 от центра гекса (KDR-106):              полка {}, выпало {}; overflow {:?}",
        ground.items.len(),
        dropped.len(),
        ground.overflow
    );
    assert!(
        ground.overflow.is_empty(),
        "табличные предметы с пола не должны теряться: overflow {:?}",
        ground.overflow
    );

    // КЛИК по первому предмету полки -- предмет на курсор, с пола исчезает.
    let [left, top, right, bottom] = ground.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(scene.held_item.is_some(), "предмет с пола встал на курсор");
    assert_eq!(
        scene.debug_ground_descriptions().len(),
        dropped.len() - 1,
        "поднятый предмет исчез с пола"
    );
}

/// **КРАСНЫЙ до правки: лут на СОСЕДНЕМ гексе стоит на полке и поднимается.**
///
/// Полка пола оригинала -- радиус 2.0 мировых единицы от центра гекса владельца
/// (`sub_569660` пишет 0x40000000=2.0f и маску 0x7ff в `sub_545330`; предикт
/// `sub_53BC50`/`sub_546BE0`), а не «только свой гекс». Хакер спавнится на 2651 --
/// боковом соседе гекса смерти 2652 (центры ровно в 1.0 друг от друга, проверено по
/// `china_town.grid`: (28,47) и (28,48)); дроп рассыпается не далее ±0.45 от центра
/// 2652, то есть не далее ≈1.64 от бойца -- заведомо внутри 2.0. До правки фильтр
/// «свой гекс» оставлял полку пустой.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn loot_on_the_neighbor_hex_sits_on_the_shelf_and_a_click_lifts_it() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    // Хакер -- на 2651, СОСЕДНЕМ к будущему гексу смерти 2652. НЕ телепортируем.
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    let victim = scene.debug_spawn_at("stormtrooper_2", 2652);
    assert_ne!(victim, 0, "жертва заспавнилась");
    scene.debug_kill_body(victim, Some(hacker));
    let dropped = scene.debug_ground_descriptions();
    assert!(
        !dropped.is_empty(),
        "с трупа ничего не выпало -- нечего мерить"
    );

    // Соседство -- не на словах: дроп обязан лежать внутри радиуса 2.0 от бойца.
    let here = scene.body(hacker).position;
    let there = scene
        .debug_world_drops()
        .iter()
        .next()
        .map(|(_, ground)| ground.position)
        .expect("дроп на земле есть");
    let dx = there[0] - here[0];
    let dy = there[1] - here[1];
    assert!(
        dx * dx + dy * dy < 4.0,
        "дроп обязан лежать в радиусе 2.0 от бойца (соседний гекс), а лежит в {}",
        (dx * dx + dy * dy).sqrt()
    );

    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Сначала кадр: таблица слотов грузится лениво, кадром интерфейса (то же делает рендер).
    let _ = scene.debug_interface_picture_keys();
    let layout = scene
        .inventory_layout()
        .expect("экран открыт -- раскладка строится");
    let ground = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке инвентаря");
    assert_eq!(
        ground.items.len() + ground.overflow.len(),
        dropped.len(),
        "лут СОСЕДНЕГО гекса обязан стоять на полке целиком: полка {}, выпало {}, \
             overflow {:?}",
        ground.items.len(),
        dropped.len(),
        ground.overflow
    );

    // КЛИК по первому предмету полки -- предмет на курсор, запись ушла с земли.
    let [left, top, right, bottom] = ground.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(
        scene.held_item.is_some(),
        "предмет с соседнего гекса встал на курсор"
    );
    assert_eq!(
        scene.debug_ground_descriptions().len(),
        dropped.len() - 1,
        "поднятый с соседнего гекса предмет исчез с пола"
    );
}

/// **Граница радиуса: строго 2.0, без `sqrt` -- как `[ДИЗ 0x546C31]`
/// (`comiss xmm0, xmm1; seta`: `radius² > dx²+dy²`).**
///
/// Дроп в кольце 2 ПО ДИАГОНАЛИ (центры в √3 ≈ 1.73 -- два гекса, но внутри радиуса)
/// обязан стоять на полке; дроп ровно НА 2.0 (два гекса по прямой) -- обязан быть
/// отсеян строгим знаком. До правки не было видно ни того, ни другого (оба -- чужие
/// гексы для фильтра «свой гекс»).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_ground_shelf_radius_is_two_world_units_strict() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    let placement = scene.body(hacker).clone();
    let center = placement.position; // табличный центр гекса 2652 (debug_teleport_body)

    let shell = || crate::logic::carried::Carried::Ammo {
        ammo: "standart_rifle_shell".to_owned(),
        count: Some(20),
    };
    // center(29,47) - center(28,48) = (1.5, -0.866...): sqrt(1.5²+0.75) = sqrt(3) < 2.0.
    let diagonal = scene.debug_add_world_drop(
        shell(),
        [
            center[0] + 1.5,
            center[1] - crate::logic::hex::HEX_STEP_Y,
            center[2],
        ],
    );
    // center(30,48) - center(28,48) = (2.0, 0.0): ровно радиус -- НЕ проходит.
    let on_edge = scene.debug_add_world_drop(shell(), [center[0] + 2.0, center[1], center[2]]);

    let entries: Vec<usize> = scene
        .ground_entries_under(&placement)
        .into_iter()
        .map(|(entry, _)| entry)
        .collect();
    assert!(
        entries.contains(&diagonal),
        "дроп кольца 2 по диагонали (1.73 < 2.0) обязан быть на полке: {entries:?}"
    );
    assert!(
        !entries.contains(&on_edge),
        "дроп ровно на радиусе 2.0 отсеется строгим знаком (seta), а не поплывёт: {entries:?}"
    );
}

/// **(переписано новой разведкой диза): ЛКМ по деньгам на земле НЕ
/// поднимает их.** Механики «клик по дропу — подобрать» в оригинале нет
/// (`sub_56C0F0` — `ObjectUseManager::set_target` для скриптовых объектов, не
/// подбор; курсор над дропом `Move` — `sub_567540`). Клик уходит в `Move`.
/// Красный до правки: прежний фикс KDR-117 брал деньги в радиусе 2.0 от
/// выделенного бойца (`take_ground_drop_at_cursor`) и клал их в кошелёк.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_click_on_dropped_money_leaves_it_on_the_ground() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);

    let hex = scene.body(hacker).hex;
    let center = scene.body(hacker).position;
    let entry =
        scene.debug_add_world_drop(crate::logic::carried::Carried::Money(Some(500)), center);
    // Тактический клик читает ввод только в ход игрока (P1-17): прокрутить кампанию до
    // своего хода -- тем же debug_pump_campaign, каким живут пол-тестов E2.
    for _ in 0..400 {
        if scene.player_side_has_the_turn() {
            break;
        }
        scene.debug_pump_campaign(std::time::Duration::from_millis(50));
    }
    assert!(
        scene.player_side_has_the_turn(),
        "кампания дошла до хода игрока"
    );
    let before = scene.debug_money();
    scene.debug_set_cursor_hex(Some(hex));
    // Кадровая цепь перед кликом -- то же, что делает рендер каждый кадр
    // ([`Self::refresh_cursor_manager`] живёт на кадре, `handle_tactical_click`
    // берёт менеджер, уже выбранный кадром).
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Move,
        "клик идёт тем менеджером, который выбрал кадр -- над дропом это Move"
    );
    scene.debug_tactical_click();

    assert_eq!(
        scene.debug_money(),
        before,
        "клик по дропу кошелёк не трогает: подбора с земли кликом в оригинале нет"
    );
    assert!(
        scene.debug_world_drops().get(entry).is_some(),
        "деньги так и лежат на земле"
    );
    assert!(scene.held_item.is_none(), "и на курсор не встают");
}

/// **(переписано новой разведкой диза): ЛКМ по ВЕЩИ на земле тоже ничего
/// не поднимает** — курсор `Move`, вещь лежит, курсора-предмета нет.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_click_on_a_dropped_item_leaves_it_on_the_ground() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);

    let hex = scene.body(hacker).hex;
    let center = scene.body(hacker).position;
    let entry = scene.debug_add_world_drop(
        crate::logic::carried::Carried::Ammo {
            ammo: "standart_rifle_shell".to_owned(),
            count: Some(20),
        },
        center,
    );
    // Тактический клик читает ввод только в ход игрока (P1-17) -- см. денежный тест.
    for _ in 0..400 {
        if scene.player_side_has_the_turn() {
            break;
        }
        scene.debug_pump_campaign(std::time::Duration::from_millis(50));
    }
    assert!(
        scene.player_side_has_the_turn(),
        "кампания дошла до хода игрока"
    );
    scene.debug_set_cursor_hex(Some(hex));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Move,
        "клик идёт тем менеджером, который выбрал кадр -- над дропом это Move"
    );
    scene.debug_tactical_click();

    assert!(
        scene.held_item.is_none(),
        "вещь с земли кликом не поднимается: механики подбора кликом нет"
    );
    assert!(
        scene.debug_world_drops().get(entry).is_some(),
        "поднятая запись -- а точнее НЕподнятая -- на месте"
    );
}

/// **Главная приёмка: клик по трупу открывает полку земли ВОКРУГ ТРУПА,
/// деньги из полки — в кошелёк.** Боец ставится на клетку трупа (подхода нет —
/// ходьба нулевой длины, слот 6 срабатывает сразу). Радиус полки мерится
/// контрольным дропом далеко от трупа: на полке у него места нет. Красный до
/// правки: клик по трупу не делал ничего — ни полки, ни кошелька.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_click_on_a_corpse_opens_its_ground_shelf_and_money_goes_to_the_purse() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    let (victim, victim_hex) = a_dead_victim_with_money_beside(&mut scene, 2652);

    // Контрольный дроп далеко от трупа: полка радиусом 2.0 вокруг ТРУПА его не
    // видит, какой бы радиус ни был у Z-полки бойца. Волна -- от ОТКРЫТОЙ клетки
    // 2652: от «киосковых» соседей волна не выходит вовсе.
    let far_hex = a_far_reachable_hex(&scene, 2652);
    let far_center = scene
        .sealed_grid
        .as_ref()
        .expect("china_town несёт сетку")
        .hexes[far_hex]
        .center;
    scene.debug_add_world_drop(
        crate::logic::carried::Carried::Money(Some(1000)),
        far_center,
    );

    // Боец встаёт на клетку трупа: подход нулевой длины, полка открывается самим
    // кликом (слот 1 вернул пустой маршрут -- слот 6 срабатывает сразу).
    assert!(scene.debug_teleport_body(hacker, victim_hex));
    for _ in 0..400 {
        if scene.player_side_has_the_turn() {
            break;
        }
        scene.debug_pump_campaign(std::time::Duration::from_millis(50));
    }
    assert!(
        scene.player_side_has_the_turn(),
        "кампания дошла до хода игрока"
    );

    let before = scene.debug_money();
    scene.debug_set_cursor_corpse(victim);
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Use,
        "клик идёт тем менеджером, который выбрал кадр"
    );
    scene.debug_tactical_click();

    let shelf = scene.debug_corpse_shelf_items();
    assert!(
        shelf.iter().any(|item| item == "money(500)"),
        "деньги жертвы (лут смерти ±0.45) на полке трупа: {shelf:?}"
    );
    assert!(
        !shelf.iter().any(|item| item == "money(1000)"),
        "далёкий контрольный дроп на полку трупа не попадает"
    );

    // КЛИК по деньгам полки -- в кошелёк отряда (sub_52C360), не на курсор.
    let layout = scene
        .inventory_layout()
        .expect("полка открыта -- раскладка строится");
    let ground = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке инвентаря");
    let money = ground
        .items
        .iter()
        .find(|item| item.icon.contains("equipment/money"))
        .expect("деньги стоят на полке трупа");
    let [left, top, right, bottom] = money.rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);

    assert_eq!(
        scene.debug_money(),
        before + 500,
        "деньги с полки трупа -- в кошелёк отряда (sub_52C360)"
    );
    assert!(
        !scene
            .debug_corpse_shelf_items()
            .iter()
            .any(|item| item == "money(500)"),
        "взятые деньги с полки ушли"
    );
    assert!(scene.held_item.is_none(), "деньги на курсоре не ходят");
}

/// **Дополнение ревью 08.09: ВЕЩЬ с полки трупа встаёт на курсор.**
/// Деньги платит в кошелёк соседний тест; здесь вещь лута смерти (броня
/// штурмовика) через тот же клик по слоту `S_GROUND` открытой полки трупа —
/// паритет с веткой ящика KDR-86.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_click_on_a_corpse_shelf_item_puts_it_on_the_cursor() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    let (victim, victim_hex) = a_dead_victim_with_money_beside(&mut scene, 2652);
    assert!(scene.debug_teleport_body(hacker, victim_hex));
    for _ in 0..400 {
        if scene.player_side_has_the_turn() {
            break;
        }
        scene.debug_pump_campaign(std::time::Duration::from_millis(50));
    }
    assert!(
        scene.player_side_has_the_turn(),
        "кампания дошла до хода игрока"
    );
    let before = scene.debug_money();
    scene.debug_set_cursor_corpse(victim);
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Use,
        "клик идёт тем менеджером, который выбрал кадр"
    );
    scene.debug_tactical_click();

    let layout = scene
        .inventory_layout()
        .expect("полка открыта -- раскладка строится");
    let ground = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке инвентаря");
    let shelf_before = scene.debug_corpse_shelf_items().len();
    let armor = ground
        .items
        .iter()
        .find(|item| item.icon.contains("armors/storm"))
        .expect("броня жертвы стоит на полке трупа");
    let [left, top, right, bottom] = armor.rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);

    let held = scene
        .held_item
        .as_ref()
        .expect("вещь с полки трупа встала на курсор");
    assert!(
        held.icon.contains("armors/storm"),
        "на курсоре броня жертвы: {}",
        held.icon
    );
    assert_eq!(scene.debug_money(), before, "кошелёк не тронут");
    assert_eq!(
        scene.debug_corpse_shelf_items().len(),
        shelf_before - 1,
        "взятая вещь с полки ушла"
    );
}

/// Глазная доводка 10.09: гейт боя у трупа СНЯТ (владелец: «в бою всё разрешено»).
/// В бою клик по трупу строит подход — отказа `gf_cant_trade` нет, полка откроется
/// по прибытии, как вне боя.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn using_a_corpse_in_combat_builds_the_approach() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(true));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    let (victim, _) = a_dead_victim_with_money_beside(&mut scene, 2652);
    for _ in 0..400 {
        if scene.player_side_has_the_turn() {
            break;
        }
        scene.debug_pump_campaign(std::time::Duration::from_millis(50));
    }
    assert!(
        scene.player_side_has_the_turn(),
        "кампания дошла до хода игрока"
    );

    scene.debug_set_cursor_corpse(victim);
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Use,
        "курсор тот же Use и в бою"
    );
    scene.debug_tactical_click();

    let refusal = scene.strings.get("gf_cant_trade");
    assert!(
        !scene.debug_messages().iter().any(|line| line == refusal),
        "труп не «отказывает торговать» -- строки быть не должно: {:?}",
        scene.debug_messages()
    );
    assert!(
        scene.debug_pending_corpse_use().is_some() || !scene.debug_corpse_shelf_items().is_empty(),
        "в бою клик по трупу строит подход (или открывает полку, если боец уже на месте)"
    );
}
