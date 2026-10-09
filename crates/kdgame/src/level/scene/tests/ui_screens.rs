//! Тесты сцены: экраны, оверлей, HUD, сообщения.

use super::*;

/// Клик новым оружием по занятым рукам СВАПИТ их (`sub_5B1CF0`): mag31 с курсора встаёт в руки, прежнее оружие (гриффон у спавна) едет на курсор.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn clicking_a_weapon_onto_the_occupied_hands_swaps_the_two() {
    let mut scene = real_level("china_town");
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
    assert!(scene.inventory.held.is_some(), "mag31 на курсоре");

    let hands_group = |scene: &GameScene| {
        scene
            .inventory_layout()
            .expect("раскладка")
            .groups
            .iter()
            .position(|group| group.def.name == "S_HANDS")
            .expect("S_HANDS в раскладке")
    };
    // Клик по ЗАНЯТЫМ рукам (спавн дал гриффон) — своп.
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
            .inventory
            .held
            .as_ref()
            .is_some_and(|held| held.icon.contains("griffon")),
        "своп: вытесненный гриффон на курсоре, а не отказ: {:?}",
        scene.inventory.held.as_ref().map(|held| held.icon.clone())
    );
}

/// Собранный [`UiFrame`] уровня кончается квадом курсора, левый верхний угол которого лежит ровно в позиции мыши (снимок `examples/hud` мышь не двигает и курсора не видит).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_cursor_picture_is_the_last_quad_of_the_interface_frame() {
    let mut scene = real_h_house();
    assert!(
        !scene.cursor.table.is_empty(),
        "Scripts/Interface/Cursors.txt must be read at level load"
    );
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((123.0, 234.0));
    let frame = scene.interface_overlay(800, 600);
    let quad = frame.quads.last().expect("the frame is not empty");
    let key = frame.textures[quad.texture].key.as_str();
    assert!(
        key.starts_with(crate::logic::cursors::PICTURE_PREFIX),
        "the LAST quad must be the cursor, got {key}"
    );
    // Горячая точка не вычитается (`cursor_draw`): угол картинки = позиция мыши.
    assert_eq!((quad.dst[0], quad.dst[1]), (123, 234));
    assert!(quad.dst[2] > quad.dst[0] && quad.dst[3] > quad.dst[1]);
    // Картинка загрузилась: заглушка промаха была бы 1x1.
    let image = &frame.textures[quad.texture].image;
    assert!(
        image.width > 1 && image.height > 1,
        "{key} did not load: {}x{}",
        image.width,
        image.height
    );
}

/// `Tab` УДЕРЖИВАЕТСЯ (`sub_547CC0(1, состояние)`); пока он держится, `sub_401950` зовёт слот 21 каждой сущности — подпись над головой цветом своей фракции.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn holding_tab_puts_a_faction_coloured_name_over_each_visible_body() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    scene.input.frame_size = (800, 600);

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
    assert!(
        scene.input.pressed.tab,
        "клавиша защёлкнута как УДЕРЖИВАЕМАЯ"
    );

    let banners = scene.banner_overlays(800, 600);
    assert!(
        !banners.is_empty(),
        "на первом кадре h_house в кадре обязан быть хотя бы свой боец"
    );

    // Зрения в отборе НЕТ: подписывается всё нарисованное в кадре, а незамеченный враг сам не рисуется ([`Self::fog_hides_body`]) и подписи не имеет. Ожидаемый список считается заново, независимо от метода: «на карте, не мёртв, с именем, проецируется, не в тумане».
    let view_projection = scene.rig.camera.view_projection_matrix(800.0 / 600.0);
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
    // Свои — зелёные, первая ветка: побеждает любую таблицу отношений.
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

    // Подписи попадают в кадр: букв больше, чем без `Tab`.
    let lit = scene.interface_overlay(800, 600);
    assert!(
        lit.counts().1 > quiet.counts().1,
        "в кадре с `Tab` глифов должно стать больше: {:?} против {:?}",
        lit.counts(),
        quiet.counts()
    );

    // Отпускание гасит всё: флаг удерживаемый, не переключатель.
    scene.on_event(key_event(KeyCode::Tab, false), &mut ctx);
    assert!(!scene.input.pressed.tab);
    assert!(scene.banner_overlays(800, 600).is_empty());
}

/// Свой курсор игры не рисуется на ходу компьютера — ни под поднятым занавесом, ни при опущенном (мир виден), и возвращается с началом хода игрока: `Screens::show(8)` гасит флаг `+0x300` у `ic_MouseCursor` (`sub_47B860(0)`, {ДИЗ 0x4817DE}), `sub_47AB80` рисует картинку только при нём ({ДИЗ 0x47AD91..0x47AD9B}), `show(0)` в `enter_game` его возвращает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mouse_cursor_is_not_drawn_during_the_computer_turn() {
    let mut scene = real_h_house();
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((10.0, 20.0));
    let cursor_textures = |scene: &mut GameScene| {
        let frame = scene.interface_overlay(800, 600);
        frame
            .textures
            .iter()
            .filter(|texture| {
                texture
                    .key
                    .starts_with(crate::logic::cursors::PICTURE_PREFIX)
            })
            .count()
    };
    assert!(
        cursor_textures(&mut scene) > 0,
        "на ходу игрока курсор рисуется"
    );

    scene.ui.forms.enter_hm(
        crate::logic::hidden_movement_screen::SIDE_ENEMY,
        &mut scene.ui.screens,
    );
    assert!(scene.ui.forms.curtain_up(scene.ui.screens));
    assert_eq!(
        cursor_textures(&mut scene),
        0,
        "под поднятым занавесом курсора нет"
    );

    // Камера взяла тело: занавес опущен, мир виден, но экран хода компьютера всё ещё активен.
    scene.ui.forms.set_camera_take(true);
    scene.ui.forms.pump(0.0, &mut scene.ui.screens);
    assert!(
        !scene.ui.forms.curtain_up(scene.ui.screens),
        "занавес опущен"
    );
    assert_eq!(
        cursor_textures(&mut scene),
        0,
        "при опущенном занавесе курсора тоже нет"
    );

    scene.ui.forms.enter_game(&mut scene.ui.screens);
    assert!(
        cursor_textures(&mut scene) > 0,
        "ход вернулся игроку: курсор снова есть"
    );
}

/// Портрет невыделенного бойца СЕРЫЙ: {ДИЗ} `sub_4682A0` (развилка `0x4683FB`) берёт не обесцвечивание, а ДРУГОЙ ФАЙЛ, `X_gray.tga` вместо `X.tga`. Снятие выделения идёт событием (`Esc`), а не вызовом `Self::deselect`, и проверяется, что серая картинка ЗАГРУЖЕНА (иначе вместо серого портрета было бы пустое место).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unselected_squad_portrait_goes_grey_and_its_picture_is_loaded() {
    let mut scene = real_h_house();
    quiet_after_load();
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

    // Серая картинка должна быть в ресурсах, иначе портрет исчез бы, а не посерел.
    let grey =
        crate::level::hud::portrait_path(&row.sys_name, crate::level::hud::PortraitState::Gray);
    assert!(grey.ends_with("_gray.tga"), "path template check: {grey}");
    assert!(
        scene.ui.resources.picture(&grey).is_some(),
        "the `_gray` portrait must be loaded at level load, like the other two states: {grey}"
    );
}

/// `sub_4657B0` код 5 → `sub_56E1A0` ветка `0x70DA60` → `sub_550410` (`DescDlg`): НАЖАТАЯ над `weapon_icon` правая кнопка показывает описание предмета в руке.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_right_button_pressed_over_the_weapon_icon_opens_the_description_screen() {
    let mut scene = real_h_house();
    // Боец с непустыми руками: иначе `weapon_icon` невидим и хит-тест его не отдаёт.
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
        scene.ui.hud.as_ref().expect("h_house builds a HUD"),
        "weapon_icon",
    )
    .expect("weapon_icon must be visible when armed");
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((x as f32, y as f32));
    scene.on_event(right_mouse_event(true), &mut ctx);

    assert_eq!(
        scene.ui.screens.current(),
        crate::logic::screens::GameScreenState::Description,
        "ПКМ по weapon_icon = описание предмета (sub_56E1A0 -> DescDlg)"
    );
}

/// ПКМ окно реплики НЕ закрывает: доказательств нет (`sub_477230` — CreditsMenu; у `DialogScreen` слот 37 = `sub_45F6F0`, мышь там только ЛКМ-дописывание). Закрывают `back` и четыре клавиши [`crate::logic::say`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_right_click_does_not_close_the_say_window() {
    let mut scene = real_h_house();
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
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((400.0, 300.0));
    scene.on_event(right_mouse_event(true), &mut ctx);
    scene.on_event(right_mouse_event(false), &mut ctx);
    assert!(
        scene.say_window_open(),
        "ПКМ окно реплики не закрывает -- в оригинале для этого окна такого читателя нет"
    );
    // Esc закрывает: замок не сломал само окно.
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(!scene.say_window_open());
}

/// Над скрытым нет ни подписи имени, ни наведения курсора; увидели — есть оба.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hidden_hostile_has_no_banner_and_no_cursor_pick_until_seen() {
    let mut scene = real_h_house();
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

    // Tab зажат, тело в тумане — имени нет. Шрифт подписи рендер догружает лениво (`ensure_font`); тесту нужен раньше.
    scene.ensure_font(crate::level::banners::FONT);
    scene.input.pressed.tab = true;
    let banners_before: Vec<String> = scene
        .banner_overlays_inner(800, 600, true)
        .into_iter()
        .map(|(_, name, _, _, _)| name)
        .collect();
    assert!(
        !banners_before.contains(&name),
        "над скрытым врагом нет подписи"
    );

    // Цель ставится ВПЛОТНУЮ к отряду (туман ещё держит), БОЕЦ уводится в сторону, чтобы силуэт не стоял на луче (камера привязана к виду, не к телу). Два замера идут по одному лучу в ту же геометрию: разница ТОЛЬКО туман.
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
        let view_projection = scene.rig.camera.view_projection_matrix(800.0 / 600.0);
        crate::level::banners::project(&view_projection, point, 800, 600)
            .expect("цель обязана проецироваться в кадр")
    };
    let aim_at_target = |scene: &mut GameScene| {
        scene.input.frame_size = (800, 600);
        scene.input.cursor_screen = Some(aim);
        scene.update_cursor_pick();
        scene.cursor.pick.as_ref().is_some_and(|pick| {
            matches!(pick, crate::logic::pick::Pick::Body { id, .. } if *id as usize == target)
        })
    };
    assert!(
        !aim_at_target(&mut scene),
        "скрытое тело не попадает под курсор"
    );

    // Бойца вернуть (отряд снова видит цель), кадр зрения, увести тем же телепортом: геометрия замера прежняя, меняется только память «уже видели».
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

/// `M` (DIK `0x32`) открывает меню, второе `M` при открытом меню не делает ничего: в оригинале `sub_56A420` не тикает, у порта оверлей съедает все клавиши, кроме `Esc`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_m_key_opens_the_ingame_menu_and_a_second_m_cannot_reach_the_level() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    assert!(scene.shell.options.is_none());
    let opened = scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(matches!(opened, SceneCmd::Redraw));
    assert!(scene.shell.options.is_some(), "`M` opens the in-game menu");
    // Меню — не внутриигровой экран: `Options` нет в `IN_GAME_SCREENS`, табличный рендерер не должен рисовать лист поверх оверлея порта.
    assert_eq!(scene.ui.screens.current_name(), None);

    // Второе `M` съедено оверлеем (`SceneCmd::Continue`), меню то же (выставленные значения целы).
    let again = scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(
        matches!(again, SceneCmd::Continue),
        "the level's input manager is not running while the overlay is up"
    );
    assert!(scene.shell.options.is_some());

    // Съедена и игровая клавиша, которая иначе что-то сделала бы.
    let roofs_before = scene.world.floor_visibility;
    let home = scene.on_event(key_event(KeyCode::Home, true), &mut ctx);
    assert!(matches!(home, SceneCmd::Continue));
    assert_eq!(
        scene.world.floor_visibility, roofs_before,
        "`Home` must not toggle the roofs while the menu is up"
    );
}

/// ≙ `sub_510260` (`0x510260`: `call 0x5c2060; test al,al; jne 0x5c2750`): непустая очередь актов тикает СКРИПТ вместо кадра логики хода `dword_70F5B0->vt[3]` — пока играет сцена кампании, кольцо ходов стоит, после опустошения очереди снова тикает.
/// Измеритель — счётчик ходов с `autoturn`: растёт каждый кадр работающего кольца (вне боя ход игрока возвращается сам, каждый возврат — новый `TurnEvent::Started`). h_house после загрузки держит очередь вступительных актов (`context(h_house,0) & hero(player)`, ~26 с), 120 кадров «занято» — с запасом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_busy_campaign_queue_holds_the_turn_ring_and_releases_it_when_the_scene_ends() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    // Реплики сцены ждут игрока (`PoL::SayAct` держит очередь) — подбадриваем приёмом проверки меню выше.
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
    scene.turn.autoturn = true;
    let frozen = scene.turn.counter;
    idle_ticks(&mut scene, &mut ctx);
    assert_eq!(
        scene.turn.counter, frozen,
        "непустая очередь актов обязана держать кольцо ходов (sub_510260)"
    );

    // Не вечная заморозка: очередь доиграла — кольцо снова тикает. Ждём тем же циклом, что проверка меню (граница 4000 кадров; вступительная сцена h_house укладывается в ~1610).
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
    let released = scene.turn.counter;
    idle_ticks(&mut scene, &mut ctx);
    assert!(
        scene.turn.counter > released,
        "после опустошения очереди кольцо ходов обязано тикать снова"
    );
}

/// `I` (DIK `0x17`, `sub_56B270` -> `sub_550850`) — единственный вход в инвентарь.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_i_is_the_only_key_that_opens_the_inventory() {
    use crate::logic::screens::GameScreenState;
    let mut scene = real_h_house();
    quiet_after_load();
    assert!(
        scene.ui.in_game_screens.contains_key("InventoryScreen"),
        "InventoryScreen.txt must load, or `open_screen` refuses and this measures nothing"
    );
    let _body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Inventory);
}

/// Экран инвентаря не пуст: идёт настоящим путём (клавиша `I`, [`GameScene::interface_overlay`]) и проверяет обе половины `sub_46E0B0`: подпись `hero_name` = ОТОБРАЖАЕМОЕ имя (`sub_52B5B0`, поле `+16`) и картинку `Pictures/Interface/Portraits/<sys_name>_big.tga` (`+4` плюс два указателя `0x6F25F8` / `0x6F25FC`), плюс левую колонку `sub_46D580`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hero_sheet_shows_a_portrait_a_name_and_real_traits() {
    use crate::logic::screens::GameScreenState;
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Inventory);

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

    scene.input.frame_size = (800, 600);
    let frame = scene.interface_overlay(800, 600);

    // Картинка портрета в кадре и загружена: заглушка промаха была бы 1x1 — она стояла бы здесь, не догрузи `load_portraits` большой портрет.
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

    let screen = &scene.ui.in_game_screens["InventoryScreen"];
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
    // Сопротивления — формат `%0.2d%%`, вес — `%0.2d/%0.2d`.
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

/// ≙ `sub_56EFF0` под гейтом `sub_56DE20`: `[`/`]` двигают курсор по ЗАНЯТЫМ слотам группы `8`, пропускают пустой, замыкают круг — и не делают ничего при опущенном флаге.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_bracket_keys_walk_the_quick_access_ring_and_only_while_the_flag_is_up() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    // Гейт первым: при опущенном флаге клавиши курсор не трогают.
    scene.body_mut(body).fast_access_slot = Some(22);
    scene.on_event(key_event(KeyCode::BracketRight, true), &mut ctx);
    scene.on_event(key_event(KeyCode::BracketLeft, true), &mut ctx);
    assert_eq!(
        scene.body(body).fast_access_slot,
        Some(22),
        "`sub_56DE20` runs cases 1 and 2 only under `*(storage + 72) == 1`"
    );

    // Флаг поднят: `]` идёт вперёд по `GAPPY_RING` = [24, 26, 27] — граната, аптечка, щит — пропуская пустой слот 23 и ОРУЖИЕ В РУКАХ, после последнего замыкается на первый.
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(GAPPY_RING[0]);
    for expected in [26, 27, 24, 26] {
        scene.on_event(key_event(KeyCode::BracketRight, true), &mut ctx);
        assert_eq!(scene.body(body).fast_access_slot, Some(expected));
    }
    // `[` идёт обратно по тому же кольцу, с замыканием.
    for expected in [24, 27, 26, 24] {
        scene.on_event(key_event(KeyCode::BracketLeft, true), &mut ctx);
        assert_eq!(scene.body(body).fast_access_slot, Some(expected));
    }
    // {ВЫВОД ПОРТА} курсор «в никуда» входит в кольцо с того конца, откуда пришло нажатие.
    scene.body_mut(body).fast_access_slot = None;
    scene.on_event(key_event(KeyCode::BracketLeft, true), &mut ctx);
    assert_eq!(scene.body(body).fast_access_slot, Some(27));
    scene.body_mut(body).fast_access_slot = None;
    scene.on_event(key_event(KeyCode::BracketRight, true), &mut ctx);
    assert_eq!(scene.body(body).fast_access_slot, Some(24));

    // Ход виден игроку: перерисовку `weapon_icon`/`ammo_desc` панели несёт игровой канал (`sub_466B30` из `WeaponSelector::visit`), его отдаёт [`Self::hud_state`]. Строки «активный предмет: …» в ленте больше нет: `sub_56EFF0` ничего не печатает, порт-добавка ушла в stderr ([`Self::tech_note`]).
    assert!(
        !scene
            .messages
            .lines
            .iter()
            .any(|line| line.starts_with("активный предмет: ")),
        "«активный предмет: …» — техническая диагностика, в ленту не попадает (TD-L01), \
             got {:?}",
        scene.messages.lines.last()
    );
}

/// Флаг панели читается из ЖИВОГО поля тела, а не зашитого `false`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hud_state_carries_the_selected_bodys_own_quick_access_flag() {
    let mut scene = real_h_house();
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

/// `B` меняет иконку предмета в руках: ≙ `GameFormDetail::WeaponSelector::visit` (`sub_5736C0`) спрашивает `sub_516A10(inv, 0x7FF)` и ветвится по КЛАССУ предмета: ветка оружия (`sub_56F860`) рисует иконку, строку патронов и три кнопки режима, ветки гранаты/аптечки (`sub_56F640`/`sub_56F750`) — одну иконку. Проверяются обе стороны границы и каждое поле, где ветки различаются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_panel_shows_the_active_item_not_the_item_in_the_hands() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let panel = |scene: &GameScene| {
        scene
            .hud_state()
            .selected
            .expect("a body is selected -- the fixture selected it")
    };

    // Флаг опущен: оружие в руках, с патроном и ценами.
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

    // Флаг поднят, курсор на ГРАНАТЕ (слот 24): другой значок, без строки патрона и цен, перезаряжать нечего.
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

    // Назад на пушку — перемещением курсора, а не сбросом флага: панель следует за КУРСОРОМ, не за флагом.
    scene.body_mut(body).fast_access_slot = Some(3);
    let back = panel(&scene);
    assert_eq!(back.weapon_icon.as_deref(), Some(gun_icon.as_str()));
    assert!(back.active_is_weapon);
}

/// Отпускание `Shift` теряется и там, где событий фокуса нет вовсе (системная комбинация, окно поверх, смена раскладки); оригинал от этого защищён устройством: `sub_56A420` каждый кадр читает живой массив DirectInput, а не собирает его из рёбер. Аналог у порта — [`UiEvent::Modifiers`], он обязан ПЕРЕБИВАТЬ защёлку. После сообщения платформы «`Shift` не нажат» клик по карте выбирает менеджер ХОДЬБЫ, а не поворота.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_platforms_own_modifier_state_beats_a_stuck_latch() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    // Нажатие пришло, отпускание потерялось.
    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(scene.input.held_keys.shift);
    assert!(
        crate::logic::cursor_manager::adviser(scene.input.held_keys, scene.sticky_modes()).rotate,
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
        !scene.input.held_keys.shift,
        "состояние платформы обязано перебивать защёлку — иначе клик по карте так и останется поворотом"
    );
    assert!(!scene.input.pressed.shift, "и второй массив порта тоже");
    assert!(
        !crate::logic::cursor_manager::adviser(scene.input.held_keys, scene.sticky_modes()).rotate
    );

    // Обратная сторона: платформа говорит «зажат» — флаг встаёт, даже без ребра.
    scene.on_event(
        UiEvent::Modifiers {
            shift: true,
            ctrl: true,
            alt: false,
            logo: true,
        },
        &mut ctx,
    );
    assert!(
        scene.input.held_keys.shift && scene.input.held_keys.ctrl && !scene.input.held_keys.alt
    );
    assert!(scene.input.pressed.shift);
}

/// ≙ `sub_465730` (код 2 → контроллер 1) → `sub_56E060` ветка 1 = `sub_56B0E0`: одинарный клик по значку техники ВЫДЕЛЯЕТ машину, камеру не трогает; камера — только код 3 (двойной клик).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_single_click_on_a_vehicle_icon_selects_it_without_moving_the_camera() {
    let mut scene = real_h_house();
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "нужен значок техники");
    scene.select(hacker);

    // Клик идёт через `Self::frame_size`: она должна совпасть с раскладкой, по которой вычислен курсор.
    scene.input.frame_size = (1280, 720);
    let (width, height) = (1280, 720);
    let frame = scene.icon_frame(width, height);
    let icon = frame
        .vehicles
        .iter()
        .find(|icon| icon.body == robot)
        .cloned()
        .expect("взломанная машина обязана дать значок");
    scene.input.cursor_screen = Some(((icon.x + 2) as f32, (icon.y + 2) as f32));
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

/// `Alt`+цифра выделяет ВЗЛОМАННУЮ ТЕХНИКУ, `Ctrl`+цифра выделения не трогает. ≙ `sub_56A420` (`{ДИЗ}` в [`GameScene::digit_icon_key`]): `Alt` идёт в список `GameScreen+152` (`GameScreen::HackVehicleMgr::Icon`) и выделяет, `Ctrl` — в список `GameScreen+148` и только ведёт камеру. Мутация проверена: без разбора модификаторов («любая цифра выделяет бойца») первая половина выделила бы человека вместо машины, вторая увела бы выделение с машины на человека.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn alt_digit_takes_the_hacked_vehicle_and_ctrl_digit_leaves_the_selection_alone() {
    let mut scene = real_h_house();
    quiet_after_load();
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
    // `sub_56B0E0(target, 0)` уже выделил робота; возвращаем выделение человеку, иначе обе половины ничего не измерят.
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

/// Взлом стирает бывшую подкоманду — ≙ `{ДИЗ 0x528979}` `sub_5287F0 → sub_51F9E0(e, 0)`: единственная дверь смены стороны уничтожает контекст подкоманды (`sub_4FB390(e) == 0`). Дрон `h_house` стоит с `label = pt_p` → `ai.txt pt_p → subteam police` {ДАН}, и после взлома имя `"police"` остаться не должно: писателя контекста, кроме данных расстановки, нет (`{ПСК 0x5526E0:130..143}`), дверь его стирает всегда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hacked_drone_drops_its_old_subcommand_like_the_original() {
    let mut scene = real_h_house();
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

/// Шов инвариантов молчит на шипнутой карте и правильном взломе, но кричит на расщеплённом состоянии: дрон с нестёртым `subteam` (`"police"` при стороне `4`) нарушает «subteam согласован с ai.txt»; затем шов рвут законным расщеплением двух хозяев стороны (слово правится, строка остаётся) и требуют, чтобы он закричал — шов, не умеющий краснеть, не сторож.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_consistency_seam_is_quiet_on_a_shipped_map_and_loud_on_a_torn_state() {
    let mut scene = real_h_house();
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

    // Расщепление: слово правится мимо строки. Шов обязан заметить.
    let victim = scene
        .bodies()
        .find(|(number, placement)| {
            *number != robot && placement.team == squad::PLAYER_TEAM && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("на h_house есть живое тело стороны игрока");
    scene.world.entities.set_team(victim, registry::TEAM_ENEMY);
    let violations = scene.debug_consistency_violations();
    assert!(
        violations.iter().any(|line| line.contains("сторона:")),
        "слово 2 при строке player обязано попасть в нарушения: {violations:?}"
    );
}

/// `sub_567AD0` списывает десять очков хода на ОБЩЕМ хвосте обоих исходов: неудачный взлом оплачивается как удачный. В бою, потому что только там `sub_518DF0` что-то списывает ([`crate::logic::movepoints::spend_mp`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hack_costs_ten_move_points_in_combat_whether_it_works_or_not() {
    let mut scene = real_h_house();
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(true));
    scene.select(hacker);
    // Хватит купить всю карту: бюджет гейта 4 отказать не может.
    scene.body_mut(hacker).current_mp = Some(1_000);
    // Низший шанс гейта: равная мудрость → ровно 30 %; как бы ни выпал бросок, цена одна.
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
    // Проигрыш — настоящий: сторона не сменилась, ничего не заплачено.
    if !outcome {
        assert_ne!(scene.body(robot).team, squad::PLAYER_TEAM);
    }
}

/// Вещи погибшего лежат НА ЗЕМЛЕ и берутся с земли, а не из трупа: дому трупа склад не нужен, `sub_582180` опустошает склад ДО развилки по биту `0x200000` (`{ДИЗ 0x5822C6..0x58238B}` против `0x582399`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_dead_bodys_belongings_lie_on_the_ground_and_not_on_the_corpse() {
    let mut scene = real_h_house();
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
    // Снимок размещения берётся ДО смерти: после неё записи нет, и «где лежит выпавшее» у тела уже не спросить.
    let placement = scene.body(index).clone();

    scene.retire_dead_body(index, false, None);

    assert!(
        scene.try_body(index).is_none(),
        "у трупа не осталось ничего: ни склада, ни самой записи"
    );
    // Вещи лежат под гексом, где тело упало, и берутся ОТТУДА — тем же `ground_entries_under`, что клик по слоту земли.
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
    // Дом трупа склада не несёт: спрашивать не у кого.
    let laid = scene.debug_corpse_display(index);
    assert_eq!(laid.len(), 1, "труп в доме есть");
}

/// Ключ ВИДЕН на полке рюкзака (иконка `equipment/picklock` в кадре листа) и КЛИКАЕТСЯ (встаёт на курсор). У [`crate::logic::Carried::Key`] должны быть футпринт ([`crate::logic::slots::footprint`]) и иконка ([`crate::logic::slot_view::icon_path`]), иначе предмет уходил в overflow без картинки. Ключ выдаёт шов `debug_give_set("picklock")` — набор `picklock = key(picklock)` из шипнутого `item_sets.txt` {ДАН}.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_key_shows_on_the_backpack_shelf_and_clicks_onto_the_cursor() {
    let mut scene = real_level("china_town");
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
    // Сначала кадр: таблица слотов грузится лениво кадром интерфейса (так делает и рендер).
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
    // {ДАН equipment.txt: picklock 2×6} × ячейка 10 px {ДИЗ 0x486129} = 20×60.
    assert_eq!(key.footprint, (2, 6), "бокс ключа -- его строка таблицы");
    assert_eq!(
        [key.rect[2] - key.rect[0], key.rect[3] - key.rect[1]],
        [20, 60],
        "прямоугольник полки -- бокс в пикселях"
    );

    // КЛИК по полке: ключ на курсор, с полки исчезает (семья `sub_5B0FB0`).
    let [left, top, right, bottom] = key.rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(scene.inventory.held.is_some(), "ключ встал на курсор");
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

/// Клик по полке работает СРАЗУ после открытия окна, без единого нарисованного кадра. У оригинала таблица слотов (`dword_7111F0`) грузится один раз (`{ДИЗ 0x589DE0 -> 0x5B1D80 -> 0x5B1DB0}`, флаг `dword_71120C & 1`), а форма листа живёт с момента открытия (`{ДИЗ 0x550850` -> `sub_589A80` -> ctor `sub_5892F0}`); что загрузка сидит на жизни формы, а не на рисовании, — ВЫВ (аннотация `0x589DE0`). Порт строил таблицу только в кадровом сборщике, и клик раньше первого кадра умирал молча (`inventory_layout` отвечал `None`).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_shelf_click_works_before_the_first_drawn_frame() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let _hacker = a_player_hacker_at_the_atm(&mut scene, 61);

    assert!(scene.debug_click_object("bmachine"));
    assert_eq!(scene.current_screen(), Some("InventoryScreen"));

    // Намеренно ни одного кадра интерфейса: клик по «ещё не нарисованному» окну, как у игрока, чей клик пришёл между открытием и отрисовкой.
    let _ = scene.debug_screen_click(656, 496, 1280, 720);
    assert_eq!(
        scene.debug_money(),
        1100,
        "клик по деньгам полки до первого кадра обязан пополнить кошелёк (sub_52C360)"
    );
}

/// Выпавшие предметы РИСУЮТСЯ в 3D-мире: запись реестра дропа (`sub_53DD60`) рождает `ScatteredItem` — модель `Animations/skins/items/<item_model>.skin` на скелете `item.skel`, посаженную на «пол + 0.1» (`{ДИЗ 0x40F350}`); подъём (`sub_545B60` -> `sub_401720`) убирает модель из кадра. Шов — нарисованный слой: [`Self::debug_scattered_items`] строит тот же список, что уходит в рендер, поэтому проверка мерит кадр, а не реестр.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_kill_draws_scattered_models_and_a_pickup_takes_one_away() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    // Жертва и гекс те же, что у полки `S_GROUND`: 2652.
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
    // Патроны с трупа — СВОЯ модель: item_model `shells_new/standart_rifle_shell`.
    assert!(
        drawn
            .iter()
            .any(|item| item.kind.contains("standart_rifle_shell")),
        "модели патронов нет в кадре: {drawn:?}"
    );
    // Позиция модели = позиция записи дропа на «пол + 0.1» (`{ДИЗ 0x40F5B5..0x40F5CA}`); x/y — разброс ±0.45.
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

    // Подъём ОДНОГО предмета трактом игрока (клик по полке, `sub_5B0FB0`) — модель ушла.
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Сначала кадр: таблица слотов грузится лениво кадром интерфейса.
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
    assert!(
        scene.inventory.held.is_some(),
        "предмет с пола встал на курсор"
    );
    let after = scene.debug_scattered_items();
    assert_eq!(
        after.len(),
        drawn.len() - 1,
        "поднятый предмет обязан исчезнуть из кадра: было {drawn:?}, стало {after:?}"
    );
}

/// Дроп с убитого ВИДЕН на полке `S_GROUND`, когда боец стоит на гексе смерти, и поднимается КЛИКОМ («клик взял», `sub_5B0FB0`). Лист персонажа — единственные «глаза» дропа (в 3D-мире предметы рисует тест выше), поэтому полка обязана показывать ровно то, что лежит под ногами.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn corpse_drops_show_on_the_shelf_and_a_click_lifts_one() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    // Жертва в соседнем гексе: гекс банкомата — «киоск», 2652 — уличная клетка.
    let victim = scene.debug_spawn_at("stormtrooper_2", 2652);
    assert_ne!(victim, 0, "жертва заспавнилась");
    scene.debug_kill_body(victim, Some(hacker));
    let dropped = scene.debug_ground_descriptions();
    assert_eq!(
        dropped.len(),
        8,
        "with трупа выпало 8 предметов: {dropped:?}"
    );

    // Игрок встаёт НА гекс трупа и открывает лист по I — «пол под ногами» (UsualGround).
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Сначала кадр: таблица слотов грузится лениво кадром интерфейса.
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

    // КЛИК по первому предмету полки: предмет на курсор, с пола исчезает.
    let [left, top, right, bottom] = ground.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(
        scene.inventory.held.is_some(),
        "предмет с пола встал на курсор"
    );
    assert_eq!(
        scene.debug_ground_descriptions().len(),
        dropped.len() - 1,
        "поднятый предмет исчез с пола"
    );
}

/// Лут на СОСЕДНЕМ гексе стоит на полке и поднимается. Полка пола оригинала — радиус 2.0 мировых единицы от центра гекса владельца (`sub_569660` пишет 0x40000000=2.0f и маску 0x7ff в `sub_545330`; предикт `sub_53BC50`/`sub_546BE0`), а не «только свой гекс». Хакер на 2651 — боковом соседе гекса смерти 2652 (центры в 1.0, `china_town.grid`: (28,47) и (28,48)); дроп рассыпается не далее ±0.45 от центра 2652, то есть ≈1.64 от бойца — внутри 2.0.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn loot_on_the_neighbor_hex_sits_on_the_shelf_and_a_click_lifts_it() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    // Хакер на 2651, СОСЕДНЕМ к гексу смерти 2652. НЕ телепортируем.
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

    // Соседство проверяется: дроп лежит внутри радиуса 2.0 от бойца.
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
    // Сначала кадр: таблица слотов грузится лениво кадром интерфейса.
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

    // КЛИК по первому предмету полки: предмет на курсор, запись ушла с земли.
    let [left, top, right, bottom] = ground.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(
        scene.inventory.held.is_some(),
        "предмет с соседнего гекса встал на курсор"
    );
    assert_eq!(
        scene.debug_ground_descriptions().len(),
        dropped.len() - 1,
        "поднятый с соседнего гекса предмет исчез с пола"
    );
}

/// Граница радиуса — строго 2.0, без `sqrt`, как `{ДИЗ 0x546C31}` (`comiss xmm0, xmm1; seta`: `radius² > dx²+dy²`). Дроп в кольце 2 по ДИАГОНАЛИ (центры в √3 ≈ 1.73 — два гекса, но внутри радиуса) стоит на полке; дроп ровно НА 2.0 отсеивается строгим знаком.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_ground_shelf_radius_is_two_world_units_strict() {
    let mut scene = real_level("china_town");
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    let placement = scene.body(hacker).clone();
    let center = placement.position; // табличный центр гекса 2652 (debug_teleport_body)

    let shell = || crate::logic::carried::Carried::Ammo {
        ammo: "standart_rifle_shell".to_owned(),
        count: Some(20),
    };
    // center(29,47) − center(28,48) = (1.5, −0.866…): sqrt(1.5²+0.75) = sqrt(3) < 2.0.
    let diagonal = scene.debug_add_world_drop(
        shell(),
        [
            center[0] + 1.5,
            center[1] - crate::logic::hex::HEX_STEP_Y,
            center[2],
        ],
    );
    // center(30,48) − center(28,48) = (2.0, 0.0): ровно радиус — НЕ проходит.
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

/// ЛКМ по деньгам на земле НЕ поднимает их: механики «клик по дропу — подобрать» в оригинале нет (`sub_56C0F0` — `ObjectUseManager::set_target` для скриптовых объектов, не подбор; курсор над дропом `Move` — `sub_567540`). Клик уходит в `Move`.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_click_on_dropped_money_leaves_it_on_the_ground() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);

    let hex = scene.body(hacker).hex;
    let center = scene.body(hacker).position;
    let entry =
        scene.debug_add_world_drop(crate::logic::carried::Carried::Money(Some(500)), center);
    // Тактический клик читает ввод только в ход игрока: прокручиваем кампанию до своего хода (`debug_pump_campaign`).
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
    // Кадровая цепь перед кликом, как у рендера каждый кадр: [`Self::refresh_cursor_manager`] живёт на кадре, `handle_tactical_click` берёт уже выбранный им менеджер.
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
    assert!(scene.inventory.held.is_none(), "и на курсор не встают");
}

/// ЛКМ по ВЕЩИ на земле тоже ничего не поднимает: курсор `Move`, вещь лежит, курсора-предмета нет.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_click_on_a_dropped_item_leaves_it_on_the_ground() {
    let mut scene = real_level("china_town");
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
    // Тактический клик читает ввод только в ход игрока — см. денежный тест.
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
        scene.inventory.held.is_none(),
        "вещь с земли кликом не поднимается: механики подбора кликом нет"
    );
    assert!(
        scene.debug_world_drops().get(entry).is_some(),
        "поднятая запись -- а точнее НЕподнятая -- на месте"
    );
}

/// Клик по трупу открывает полку земли ВОКРУГ ТРУПА, деньги из полки идут в кошелёк. Боец стоит на клетке трупа (ходьба нулевой длины, слот 6 срабатывает сразу). Радиус полки мерится контрольным дропом далеко от трупа: на полке ему места нет.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_click_on_a_corpse_opens_its_ground_shelf_and_money_goes_to_the_purse() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    let (victim, victim_hex) = a_dead_victim_with_money_beside(&mut scene, 2652);

    // Контрольный дроп далеко от трупа: полка радиусом 2.0 вокруг ТРУПА его не видит, каков бы ни был радиус Z-полки бойца. Волна — от ОТКРЫТОЙ клетки 2652: из «киосковых» соседей она не выходит.
    let far_hex = a_far_reachable_hex(&scene, 2652);
    let far_center = scene
        .world
        .sealed_grid
        .as_ref()
        .expect("china_town несёт сетку")
        .hexes[far_hex]
        .center;
    scene.debug_add_world_drop(
        crate::logic::carried::Carried::Money(Some(1000)),
        far_center,
    );

    // Боец на клетке трупа: подход нулевой длины, полка открывается самим кликом (слот 1 вернул пустой маршрут, слот 6 срабатывает сразу).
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

    // КЛИК по деньгам полки — в кошелёк отряда (`sub_52C360`), не на курсор.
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
    assert!(scene.inventory.held.is_none(), "деньги на курсоре не ходят");
}

/// ВЕЩЬ с полки трупа встаёт на курсор: вещь лута смерти (броня штурмовика) через тот же клик по слоту `S_GROUND` открытой полки — паритет с веткой ящика ([`Self::open_storebox_window`]).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_click_on_a_corpse_shelf_item_puts_it_on_the_cursor() {
    let mut scene = real_level("china_town");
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
        .inventory
        .held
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

/// В бою клик по трупу строит подход: отказа `gf_cant_trade` нет, полка откроется по прибытии, как вне боя (владелец: «в бою всё разрешено»).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn using_a_corpse_in_combat_builds_the_approach() {
    let mut scene = real_level("china_town");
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

    let refusal = scene.level.strings.get("gf_cant_trade");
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

/// Ход компьютера, камера показывает действие (занавес скрытого движения опущен, мир виден): HUD, иконки и лента скрыты полностью, как у оригинала (`GameScreen` рисует ровно одного активного ребёнка — `HiddenMovementScreen`, а он при опущенном занавесе невидим). На ходе игрока HUD виден.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_hud_is_hidden_while_the_camera_shows_a_computer_turn() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.open_screen(crate::logic::screens::GameScreenState::None);
    let player_turn = scene.interface_overlay(1280, 720);
    assert!(
        player_turn.quads.len() > 5,
        "на ходе игрока HUD нарисован ({} квадов)",
        player_turn.quads.len()
    );

    scene.debug_enter_hidden_movement(2);
    assert!(
        scene.hidden_movement_curtain_up(),
        "ход компьютера начался: занавес поднят"
    );
    // Камера берёт видимое действие: занавес опускается (`CameraDeviceImp` слот 3, `sub_54F3C0`), мир виден.
    scene.ui.forms.set_camera_take(true);
    scene.ui.forms.pump(1.0, &mut scene.ui.screens);
    assert!(
        !scene.hidden_movement_curtain_up(),
        "занавес опущен: мир виден, действие показывается камерой"
    );
    let computer_turn = scene.interface_overlay(1280, 720);
    assert!(
        computer_turn.quads.is_empty(),
        "под показом хода компьютера нет ни HUD, ни иконок, ни курсора ({} квадов)",
        computer_turn.quads.len()
    );

    scene.open_screen(crate::logic::screens::GameScreenState::None);
    assert!(scene.interface_overlay(1280, 720).quads.len() > 5);
}
