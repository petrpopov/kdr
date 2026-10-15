//! Тесты сцены: ai_behaviour_a.

use super::*;

/// Проход ④: техника отряда СЧИТАЕТСЯ, решает `sub_517340` — `{ДИЗ 0x5668B7}` `(0x200, 4, 0x3B0000)`, `{ДИЗ 0x566920: call 0x517340}`. Порт исключал технику ссылкой на «нерасшифрованный предикат»; он разобран ([`crate::logic::hack::is_tech`]), и машина отряда не на стыке теперь запирает отряд, как у оригинала. Краснеет на прежней реализации (`!placement.is_vehicle`), где машина в накопитель не входила вовсе.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_party_vehicle_off_the_crossing_closes_the_exit_and_a_robot_does_not() {
    let mut scene = real_h_house();
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    };
    assert_ne!(mask, 0);
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    assert_ne!(scene.body(vehicle).hex, hex, "машина стоит не на стыке");
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);

    // `patrol_drone` — `robot`, проход ④ его не берёт: выход открыт.
    assert!(!scene.body(vehicle).is_tech);
    assert!(
        scene.party_exit().is_some(),
        "робот отряда запер выход: предикат sub_517340 читается наоборот"
    );

    // «Техника» берёт, и её нулевая маска гасит накопитель.
    scene.body_mut(vehicle).is_tech = true;
    assert!(
        scene
            .party_joint_masks()
            .iter()
            .any(|&(number, _, _)| number == vehicle),
        "техника отряда не попала в проход ④"
    );
    assert_eq!(
        scene.party_exit(),
        None,
        "машина отряда, стоящая вне стыка, выход не закрыла"
    );
}

/// Обратная сторона: пассажира нет — сообщение всё равно показывают, а кода `0x33` нет. РОБОТ (`sub_517300`) этой ветки не получает вовсе. Про робота проверка «краснеет» не заявляет: `sub_517300` и `sub_517340` читают одно поле `прототип+0x34` (`== 1` против `== 0`) и исключают друг друга по построению, изменить поведение снятием первого невозможно — это записанный факт, а не доказательство.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_empty_vehicle_still_names_gf_no_driver_and_a_robot_never_does() {
    let mut scene = real_h_house();
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    scene.debug_pin_combat_mode(Some(false));
    scene.world.selected = Some(vehicle);
    scene.cursor.manager = CursorManager::Move;
    scene.cursor.pick_dirty = false;
    // `%s` — имя машины (`{ДИЗ 0x56BCB4..0x56BCD6}`).
    let name = {
        let placement = scene.body(vehicle);
        if placement.display_name.trim().is_empty() {
            placement.sys_name.clone()
        } else {
            placement.display_name.clone()
        }
    };
    let want =
        crate::data::str_res::format1(scene.level.strings.get(carrier::NO_DRIVER_KEY), &name);

    // `patrol_drone` как есть — РОБОТ: `{ДИЗ 0x56BB83}` отсекает его первым.
    assert!(scene.body(vehicle).is_robot && !scene.body(vehicle).is_tech);
    let before = scene.messages.lines.len();
    scene.handle_tactical_click();
    assert!(
        !scene.messages.lines[before..].contains(&want),
        "робот сказал «нет водителя»: предикат sub_517300 не спрошен"
    );

    // «Техника» без экипажа говорит и оповещения не шлёт.
    scene.body_mut(vehicle).is_tech = true;
    scene.body_mut(vehicle).is_robot = false;
    let _ = scene.debug_drain_bus_log();
    let before = scene.messages.lines.len();
    scene.handle_tactical_click();
    assert!(scene.messages.lines[before..].contains(&want));
    assert!(
        !scene
            .debug_drain_bus_log()
            .into_iter()
            .any(|entry| entry.code == EntityEvent::ENTRY_FAILED.raw()),
        "код 0x33 ушёл, хотя в машине никого нет"
    );
}

/// Полное истребление строки возвращает «гарантированный хвост»: на заводской сложности `floor(2 * 0.5) = 1`, `max(2 - 2, 1) = 1`. Это не баг порта, а буква `sub_50D980` (`[ДИЗ 0x50DA4C: movss xmm2, [0x68210C]]` — константы frac): не «чинить».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn killing_both_street_traders_still_returns_the_guaranteed_tail_of_one() {
    let Some((mut china, traders)) = kdr44_reach_china_town() else {
        return;
    };
    for trader in traders {
        china.debug_kill_body(trader, None);
    }
    let china_again = kdr44_round_trip(china);
    assert_eq!(
        kdr44_count(&china_again, "street_trader"),
        1,
        "alive = 0, но floor_n = 1: хвост возвращает одного"
    );
}

/// Alt-Tab с зажатой кнопкой поверх обоих оверлеев: ничего не остаётся нажатым, а отпускание, пришедшее с фокусом, ничего не делает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn losing_the_focus_cancels_a_press_on_both_overlays() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.input.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    // 1. Диалог настроек.
    scene.on_event(at(BACK_BUTTON.0, BACK_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    assert!(scene.shell.options.as_ref().expect("up").any_button_held());
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    assert!(!scene.input.mouse.left);
    assert!(
        !scene.shell.options.as_ref().expect("up").any_button_held(),
        "the button must leave its pressed picture"
    );
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(
        scene.shell.options.is_some(),
        "a press cancelled by Alt-Tab must not close the menu"
    );

    // 2. Вопрос: его нажатие — имя виджета, а не горячая точка.
    scene.on_event(at(EXIT_BUTTON.0, EXIT_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(scene.questions.menu.is_some(), "`exit` asks first");
    scene.on_event(at(YES_BUTTON.0, YES_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    let command = scene.on_event(mouse_event(false), &mut ctx);
    assert!(
        !matches!(command, SceneCmd::Switch(_)),
        "a «да» cancelled by Alt-Tab must not tear the level down"
    );
    assert_eq!(scene.level.name, "h_house");
}

/// Добавка порта: `Cmd` (Super) — второй физический источник `use_` (`HeldKeys::logo`). Работают оба входа: ребро клавиши (`KeyCode::SuperLeft`/`SuperRight`) и полный стейт платформы (`UiEvent::Modifiers { logo }`), который один не протухает при возврате фокуса. Владелец привык к `Cmd`+клику из Wine-запусков оригинала (мак-драйвер Wine доставляет `Cmd` как `VK_MENU`); родной модификатор оригинала — Alt (`sub_56DCE0`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cmd_holds_the_use_manager_like_alt_through_both_sources() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    // Ребро клавиши: платформа лифта ПРОХОДИМА ([`Self::cursor_target`]: `walkable: true` для лифта) — без модификатора над тем же гексом Move, а юз держится Alt/`Cmd`. Тест держит ДОГОВОР `Cmd`-как-`Alt`, а не прежний курсор лифта.
    scene.debug_set_cursor_hex(scene.debug_lift_placement_hex("lift1"));
    let (manager, _) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(
        manager,
        CursorManager::Move,
        "платформа лифта проходима: без модификатора — Move (клик заходит на платформу)"
    );
    scene.input.held_keys.logo = true;
    let (manager, kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Use, "Cmd держит Use, как Alt");
    assert_eq!(kind, Some(crate::logic::cursors::CursorKind::CanUse));
    scene.input.held_keys.logo = false;

    // Живое ребро из события: SuperLeft защёлкивается и снимается.
    scene.on_event(key_event(KeyCode::SuperLeft, true), &mut ctx);
    assert!(scene.input.held_keys.logo, "`SuperLeft` down latches");
    scene.on_event(key_event(KeyCode::SuperLeft, false), &mut ctx);
    assert!(!scene.input.held_keys.logo);

    // Полный стейт платформы перебивает защёлку — тот же контракт, что у Alt.
    scene.on_event(
        UiEvent::Modifiers {
            shift: false,
            ctrl: false,
            alt: false,
            logo: true,
        },
        &mut ctx,
    );
    assert!(
        scene.input.held_keys.logo,
        "полный стейт платформы тоже пишет logo"
    );
    scene.on_event(
        UiEvent::Modifiers {
            shift: false,
            ctrl: false,
            alt: false,
            logo: false,
        },
        &mut ctx,
    );
    assert!(!scene.input.held_keys.logo);
}

/// Неразрешимое имя `-give` не роняет загрузку и не трогает чужого оружия: диагностика (`load_population`, тот же stderr, что у выбора/ходов) и поведение как без `-give`. Сравнивается ВСЯ последовательность `held_kind` с обычной загрузкой, не только счёт, чтобы ошибка, перетасовавшая кто что держит, тоже провалила тест.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn give_with_an_unknown_name_changes_nothing_and_does_not_panic() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    // Обе загрузки получают ОДНУ раскладку: живая игра сеет генератор часами (`crate::logic::rng`), без закрепления второй заход расставил бы тела иначе, и сравнение сравнивало бы две разные карты.
    let held_kinds = |assets: Rc<Assets>, give: Option<&str>| -> Vec<Option<usize>> {
        pin_level_rng("h_house");
        let scene = GameScene::load_debug(
            assets,
            "h_house",
            &DebugOptions {
                give: give.map(str::to_owned),
                ..DebugOptions::default()
            },
            &SystemConfig::default(),
        )
        .expect("h_house must load even with an unresolvable -give name");
        scene
            .prepared()
            .characters
            .iter()
            .map(|character| character.held_kind)
            .collect()
    };

    let before = held_kinds(Rc::new(Assets::new(base.clone())), None);
    let after = held_kinds(
        Rc::new(Assets::new(base)),
        Some("this_sys_name_does_not_exist_in_any_item_table"),
    );
    assert_eq!(
        before, after,
        "an unresolvable -give name must leave every body's own weapon exactly as it was"
    );
}

/// Регрессия `specops` на настоящем уровне. `AiSide::comparator_for` отвечал `None` для `patrol`/`patroltech`, потому что первая проводка отдала патрульному предикату наивный диск `MP / mp_per_hex`, и `specops` `h_house` уходили на двадцать гексов от боя. Проверяются две половины того, что это закрыло, на шипнутых данных: (1) резерв реально кусает — радиус ходьбы малая доля бюджета дальности оверлея того же тела; (2) маршрут патрульного компаратора лежит внутри радиуса, так что ни одно тело не уйдёт из боя этим путём, как бы предикат ни оценивал клетки. [`Self::an_enemy_turn_shoots_the_player`](fn@an_enemy_turn_shoots_the_player) — другая половина того же оракула: падает, как только патрульное тело переставляется вместо стрельбы.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_patrolling_body_is_held_near_the_fight_by_its_own_reserve() {
    let scene = real_h_house();
    let patrols: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| {
            matches!(
                placement.behaviour,
                ai_table::Behaviour::Patrol | ai_table::Behaviour::PatrolTech
            ) && placement.movement.is_some()
        })
        .map(|(index, _)| index)
        .collect();
    assert!(
        !patrols.is_empty(),
        "h_house places `patrol` rows -- this test is pointless without them"
    );
    let target = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places a player body");

    let mut routed = 0;
    for body in patrols {
        let radius = scene.ai_walk_radius(body);
        let budget = i32::try_from(scene.body_budget_hexes(body)).unwrap_or(i32::MAX);
        let placement = scene.body(body);
        let mp = placement.current_mp.unwrap_or(0);
        let per_hex = placement
            .movement
            .as_ref()
            .expect("filtered on `movement.is_some()`")
            .mp_per_hex;
        let unit_inv = scene
            .level
            .unit_inv
            .expect("a real level loads unit_inv.txt");
        // ФИКСИРОВАННАЯ половина резерва, которую не вернёт ни одна ступень режима огня: полный разворот плюс смена позы. `8 + 7` на шипнутом файле, вычисляется, а не пишется, чтобы утверждение не менялось при оверлее данных.
        let fixed = ai_node::angle_mp(std::f32::consts::TAU, unit_inv.turn_threshold_radians())
            + unit_inv.mps_for_pose_change;
        assert_eq!(fixed, 15, "the shipped unit_inv.txt reserves 8 + 7");
        assert!(
            radius >= 0 && radius <= (mp - fixed) / per_hex,
            "body #{body}: radius {radius} did not pay the fixed reserve \
                 (mp {mp}, per hex {per_hex}, reserve {fixed})"
        );
        assert!(
            radius < budget,
            "body #{body}: radius {radius} against a move-range budget of {budget}"
        );

        if let Some(path) =
            scene.ai_reposition_route(body, target, ai_node::HexComparatorKind::Patrol)
        {
            routed += 1;
            // Путь по гексам может вилять, но не выйдет за диск, из которого взяты кандидаты: победитель — клетка `candidate_disc(current, radius)`, ограничена радиусом чебышёвским смещением от старта.
            let sealed = scene
                .world
                .sealed_grid
                .as_ref()
                .expect("h_house has a grid");
            let start = sealed
                .coords(scene.body(body).hex)
                .expect("the body stands on a real cell");
            let end = sealed
                .coords(*path.last().expect("a non-empty route"))
                .expect("the winner is a real cell");
            let dx = i64::try_from(end.0).unwrap_or(0) - i64::try_from(start.0).unwrap_or(0);
            let dy = i64::try_from(end.1).unwrap_or(0) - i64::try_from(start.1).unwrap_or(0);
            assert!(
                dx.abs() <= i64::from(radius) && dy.abs() <= i64::from(radius),
                "body #{body} left its own disc: ({dx}, {dy}) against radius {radius}"
            );
        }
    }
    assert!(
        routed > 0,
        "no patrol body chose a cell at all -- the wiring would be untested"
    );
}

/// Враждебный `patrol` В радиусе оружия от увиденной цели ХОДИТ на своём ходу. Весь отчёт владельца по `h_house`: пять врагов, каждый строка `patrol` (loris `ss_p`, три controller `p_p`, дрон `sst_p`), все видят отряд и никто не делает шага — только строки TURNED и SHOOT. Ответ движка — `sub_59FD00`, у него нет гейта «в радиусе» (три места дизассемблера — в юнит-тесте `logic::ai_turn::tests::a_patrol_body_that_already_covers_the_target_repicks_its_cell_every_turn`); здесь то же утверждение через НАСТОЯЩУЮ сцену: сетка, оружие, зрение, ход врага отыгран кольцом.
/// Стенд: свежая загрузка `h_house` паркует пять controller в 21+ юнитах, поэтому один ставится в паре гексов от игрока (заведомо в радиусе его оружия) и проверяется СОБСТВЕННАЯ ходьба тела (`walk_start` с его номером, гекс действительно меняется) до конца хода стороны.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_in_range_patrol_enemy_walks_during_its_own_turn() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let player = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places a player body");
    let enemy = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && !placement.is_vehicle
                && placement.movement.is_some()
                && matches!(
                    placement.behaviour,
                    ai_table::Behaviour::Patrol | ai_table::Behaviour::PatrolTech
                )
        })
        .map(|(number, _)| number)
        .expect("h_house seats patrol-row controllers at load");

    // Настоящая клетка в двух-трёх гексах от игрока: внутри радиуса любого дальнобойного и достижима, переставляться есть куда.
    let sealed = scene.world.sealed_grid.clone().expect("h_house has a grid");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(&sealed, scene.body(player).hex, occupant_lookup(&occupancy));
    let near = (0..sealed.hexes.len())
        .filter(|&hex| hex != scene.body(enemy).hex)
        .find(|&hex| {
            field
                .distance(hex)
                .is_some_and(|distance| (2..=3).contains(&distance))
        })
        .expect("a walkable cell two hexes off the player exists on h_house");
    assert!(scene.debug_teleport_body(enemy, near), "the cell is real");
    let before = scene.body(enemy).hex;
    assert_eq!(before, near);

    scene.world.combat.current = true;
    scene.debug_drain_trace();
    scene.debug_end_turn();
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    let mut frames = 0;
    while scene.current_turn_side() != Some(turn::Side::Player) {
        scene.tick(frame, &mut ctx);
        frames += 1;
        assert!(
            frames < 12000,
            "the ring never came back to the player: stuck on {:?}",
            scene.current_turn_side()
        );
    }

    let walked = scene
        .debug_drain_trace()
        .iter()
        .any(|event| event.kind == "walk_start" && event.actor == Some(enemy));
    assert!(
        walked,
        "an in-range patrol enemy must re-pick its firing cell and walk \
             (sub_59FD00 has no in-range gate)"
    );
    assert_ne!(
        scene.body(enemy).hex,
        before,
        "the walk must have moved the body off its teleported cell"
    );
}

/// Три шва `CivilianNode`, остававшиеся на умолчаниях: `AiWorld::civilian_set_gait`, `civilian_has_weapon`, `civilian_reload` определены, зовутся узлом каждый кадр и здесь НЕ переопределены, так что в живом уровне раненый гражданский не бежал и не перезаряжался. Четвёртая правка делает третью достижимой: `civilian_loaded_weapon` отвечал на тот же вопрос, что `civilian_has_weapon`, и ветка узла «вооружён, но пуст → перезарядить» была недостижима для любого тела. Проверка идёт через трейт, а не inherent-методы: дефект был в отсутствующем TRAIT-impl при наличии inherent-методов.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_civilian_with_an_empty_magazine_reloads_and_can_be_told_to_run() {
    let mut scene = real_h_house();
    let armed = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && carried::armed_slot(&placement.inventory, &scene.level.item_tables)
                    .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
        })
        .map(|(number, _)| number)
        .expect("h_house places bodies with loaded weapons");

    assert!(AiWorld::civilian_has_weapon(&scene, armed));
    assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

    // Магазин пуст: два вопроса теперь РАЗЛИЧАЮТСЯ — в этом и смысл.
    let slot = carried::armed_slot(&scene.body(armed).inventory, &scene.level.item_tables)
        .expect("just checked")
        .0;
    // Измерено на данных: НИ У ОДНОГО тела `h_house` нет запасной коробки своего калибра, поэтому половине перезарядки её нужно дать — иначе `sub_566AD0` отказывает, и шов проверялся бы только через «нет». Поиск выше писался с требованием коробки и не нашёл ничего на всём уровне.
    let ammo_name = match scene.body(armed).inventory.slot(slot) {
        Some(carried::Carried::Weapon {
            ammo: Some(name), ..
        }) => name.clone(),
        _ => panic!("an armed body's hand slot holds a loaded weapon"),
    };
    scene
        .body_mut(armed)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Ammo {
                ammo: ammo_name,
                count: Some(30),
            },
        )
        .expect("the backpack grows rather than filling up");
    assert!(carried::set_rounds(
        &mut scene.body_mut(armed).inventory,
        slot,
        0
    ));
    assert!(AiWorld::civilian_has_weapon(&scene, armed));
    assert!(
        !AiWorld::civilian_loaded_weapon(&scene, armed),
        "an empty magazine must read as UNLOADED, or the reload arm is unreachable"
    );

    // Шов перезарядки действительно перезаряжает — через `GameScene::reload_body`.
    assert!(AiWorld::civilian_reload(&mut scene, armed));
    assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

    // Шов походки — `GameScene::set_gait`, пишет поле, которое читает ходок.
    AiWorld::civilian_set_gait(&mut scene, armed, movepoints::Gait::Run);
    assert_eq!(
        scene.body(armed).gait,
        if scene.body(armed).can_run {
            movepoints::Gait::Run
        } else {
            movepoints::Gait::Walk
        },
        "the seam must go through `set_gait`, veto and all -- not write the field raw"
    );
}

/// Строка взлома называет актёра и робота ОТОБРАЖАЕМЫМИ именами ({ПСК sub_567AD0}: `sub_52B5B0` от обоих), а не кодами расстановки (`player`, `advert_bot`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hack_line_names_both_bodies_by_their_shown_names() {
    let mut scene = real_h_house();
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");
    let expected = crate::data::str_res::format2(
        scene.level.strings.get("gf_hack_succeed"),
        &scene.shown_body_name(hacker),
        &scene.shown_body_name(robot),
    );
    assert_ne!(
        scene.shown_body_name(hacker),
        scene.body(hacker).sys_name,
        "стенд: имя бойца и его код различаются"
    );
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(expected.as_str())
    );
}

/// Клавиша `H` взводит режим, следующий клик проходит гейты `sub_562040` и бросок `sub_56FBF0`, а взятый робот остаётся игроку НАВСЕГДА. `h_house` несёт три робота (два `patrol_drone`, один `cyber_spider`) против тела игрока `wisdom 70`, цепочка идёт на настоящих числах `tech.txt`/`people.txt`. Мудрость актёра поднята только для броска: при шипнутом `70 vs 60` шанс ровно `0.5`, исход — монетка по зерну уровня, и тест на половине запусков ничего бы не говорил.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn arming_hack_mode_and_clicking_a_robot_takes_it_for_the_player_forever() {
    let mut scene = real_h_house();
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows -- see Scripts/Spawn/h_house.txt");
    };
    // Вне боя `sub_5C3800` пропускает гейт 5 И заставляет `AccessibilityCalcer` игнорировать бюджет хода: игрок взламывает в таком состоянии до перестрелки.
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);

    // `H` — привязка ОРИГИНАЛА (`locale.txt`), бит липкий.
    assert!(!scene.debug_hack_mode());
    scene.toggle_hack_mode();
    assert!(scene.debug_hack_mode(), "sub_56B700 raised the bit");

    // Менеджер курсора, который разрешит клик, — `3 Hack` по всей цепи: с выделением, без, над телом или над пустым.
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
    // Верный успех: `(500 - intelligence) * 2 + 30` далеко за 100, `sub_527440` идёт веткой `1.0f`, провалить мог бы только draw `1.0`.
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
        scene.world.selected,
        Some(robot),
        "sub_56B0E0 makes the hacked robot the selected unit"
    );
    assert!(
        scene.debug_messages().len() > messages_before,
        "`gf_hack_succeed` must reach the message pane, not just the log"
    );

    // Необратимо и видно: робот теперь на стороне актёра, гейт 3 (`gf_can_not_hack_teammate`, «Уже взломан.») отказывает второй попытке.
    scene.select(hacker);
    assert!(!scene.debug_hack(robot), "a teammate cannot be hacked");
    assert_eq!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "and nothing took it back"
    );
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.level.strings.get("gf_can_not_hack_teammate")),
    );
}

/// Полиция целится во взломанного дрона НАПРЯМУЮ: вопрос цели ИИ идёт предикатом `sub_5767A0` (ключ стороны: `4` → литерал `"player"`, `2` → подкоманда), а не сравнением подкоманд. {ДАН} `alignment.txt`: `police` перечисляет `player` во врагах, поэтому после взлома (сторона 2→4, ключ `player`) бывшие свои видят дрон целью сами, без группового зрения (`sub_5B4AC0`) — как в журнале владельца: hp 16→4→0 от полиции. Краснеет на предикате по подкомандам: дрон с нестёртым/стёртым `subteam` там «своя» (`is_enemy("police", "police")` ложь), цель ИИ не назначается никогда; групповое зрение в [`GameScene::ai_target_for`] не входит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn police_aim_at_the_hacked_drone_directly_not_only_through_the_group_answer() {
    let mut scene = real_h_house();
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    // Наблюдатель — другое тело полиции с подкомандой (второй дрон), не сама цель.
    let observer = scene
        .bodies()
        .find(|(number, placement)| {
            *number != robot
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.subteam == "police"
        })
        .map(|(number, _)| number)
        .expect("h_house ставит нескольких роботов pt_p -> police [ДАН]");
    // Видимость строим сами, как в проверке группового зрения: юнит в сторону от цели, глубоко внутри внутреннего радиуса обзора, где конус и стены не спрашиваются.
    let here = scene.body(robot).position;
    scene.body_mut(observer).position = [here[0] + 1.0, here[1], here[2]];
    assert_ne!(
        scene.ai_target_for(observer),
        Some(robot),
        "до взлома дрон для полиции -- своя подкоманда, цели быть не должно"
    );

    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");
    assert!(
        scene.hostile_between(observer, robot),
        "police -> player -- враги по alignment.txt [ДАН]; это и есть sub_5767A0"
    );
    assert_eq!(
        scene.ai_target_for(observer),
        Some(robot),
        "цель ИИ обязана прийти от предиката sub_5767A0 напрямую, а не от группы"
    );
}

/// Один взлом — ровно одна панель техники (раньше взяли ОДНОГО робота, а зажглись ТРОЕ: `icon_frame` набирал список без команды, `is_vehicle && is_robot && !dead`). У оригинала `HackVehicleMgr` пополняет только `sub_570D30`, только по событию `3` (`ChangeTeam`, `sub_5287F0`), и там `cmp eax, 4` / `jne` @ `0x570D8B` — команда РОВНО `player`. Проверено на шипнутой карте: `h_house` ставит нескольких живых роботов, до взлома панелей нет вовсе, после — одна, того самого тела, с жёлтой рамкой (взломанный робот становится выделенным, `sub_56B0E0`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn only_robots_on_the_player_side_get_a_hack_panel() {
    let mut scene = real_h_house();
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    // Роботов на карте БОЛЬШЕ одного, иначе «показал троих» этим тестом не поймать.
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

    // До взлома все чужие ⇒ ряд техники ПУСТ; старый предикат дал бы `live_robots`.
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
    // Подсветка — «это текущее выделенное тело», а не «взломан»: `sub_56B0E0` сделал взломанного робота выделенным, рамка горит.
    assert_eq!(scene.world.selected, Some(robot));
    assert!(vehicles[0].selected);
    assert_eq!(
        vehicles[0].picture,
        crate::level::enemy_icons::HACK_PICTURES[1]
    );

    // Выделить другого — панель остаётся, рамка гаснет: так «выделен» отличается от «взломан» (список не меняется, меняется кадр иконки).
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

/// {ДИЗ} `HumanIcons::sub_570C70` спрашивает у сущности слот 5 (`AsHuman`) и выходит на `0x570CA5`, если тот вернул NULL: ЛЕВЫЕ панели отряда техники не видят вовсе, проверка команды до них не доходит (у `VehicleEntity` слот 5 — `0x4ED350 = xor eax,eax; ret`). Дефект: взломанный робот получал СВОЮ верхнюю панель и одновременно занимал строку в стопке отряда — с пустой аватаркой, потому что портрет взять неоткуда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hacked_robot_takes_a_top_panel_but_never_a_squad_row() {
    let mut scene = real_h_house();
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

    // Верхняя панель ему полагается…
    assert_eq!(scene.icon_frame(1024, 768).vehicles.len(), 1);

    // …а строка в отряде нет: ни одной новой и ни одной без имени.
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

/// Далёкого робота хакер СНАЧАЛА ОБХОДИТ НОГАМИ, и только дойдя — взламывает. ≙ `sub_56AE20` состояние `2`: слот 4 (`sub_56DA70`) видит, что цель не вплотную, слот 1 (`sub_5683A0`) строит `MoveActivity` до клетки из таблицы поля проходимости, по её концу `sub_570460` доводит действие ([`crate::logic::hack::needs_approach`]). Замер владельца: «хакер не подбегает к роботу, стоит на месте, очки тратятся только на взлом» — порт отказывал в подходе по неверному чтению таблицы `dword_70FFD0`. Мутация: если `hack_body_inner` вернёт прежний отказ вместо `start_hack_approach`, первый же `assert` краснеет (робот чужой, ходьбы нет).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_far_robot_is_walked_up_to_before_the_roll() {
    let mut scene = real_h_house();
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    // У оригинала подход прерывается на первом НОВОМ враге в поле зрения (гейт `OpponentViewDrv`/`ReactionDrv`), а полиция h_house (`controller_w_n`, метка `p_p` → подкоманда `police`) открывается по дороге. Само прерывание меряют `logic_walk_interrupt.rs` и сценарий `kdr83_walk_interrupt.kdr`; здесь проверяется механика подхода, поэтому полиция на время нейтральна, и ходьба доходит.
    scene.debug_set_relation(
        alignment::PLAYER_FACTION,
        "police",
        alignment::Relation::Neutral,
    );
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    scene.body_mut(hacker).current_mp = Some(1_000);

    let start_hex = scene.body(hacker).hex;
    let goal = scene
        .blocker_toward(start_hex, robot)
        .expect("волна обязана достать робота")
        .from;
    assert_ne!(
        start_hex, goal,
        "проверка про ДАЛЁКУЮ цель: боец не должен уже стоять вплотную"
    );

    // Клик по роботу: взлома ещё нет, есть приказ идти.
    assert!(scene.debug_hack(robot), "клик съеден -- строится подход");
    assert_ne!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "бросок делается ПОСЛЕ прибытия, а не в момент приказа"
    );
    assert_eq!(
        scene.debug_pending_hack(),
        Some((hacker, robot)),
        "подход отложил именно этот взлом"
    );

    // Ноги действительно идут: кадры крутятся, пока держится ходьба.
    let tick = Duration::from_millis(16);
    for _ in 0..4_000 {
        if scene.debug_pending_hack().is_none() {
            break;
        }
        scene.debug_advance_movement(tick);
    }
    assert_eq!(
        scene.body(hacker).hex,
        goal,
        "боец дошёл до клетки, записанной волной рядом с роботом"
    );
    assert_eq!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "по прибытии сработал слот 6 -- робот перешёл к игроку"
    );
    // Очки хода здесь НЕ проверяются: проверка идёт ВНЕ боя, а вне боя `sub_518DF0` не списывает ничего (`crate::logic::movepoints::spend_mp`) — ни за дорогу, ни за попытку. Цену попытки меряет `a_hack_costs_ten_move_points_in_combat_whether_it_works_or_not`.
}

/// Гейт 6 (`0x562769`, `jge`) отказывает роботу умнее хакера и говорит об этом на экране, а не только в логе.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_robot_brighter_than_the_hacker_refuses_with_the_shipped_line() {
    let mut scene = real_h_house();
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
        Some(scene.level.strings.get("gf_no_wisdom_4_hack")),
    );
    assert_ne!(scene.body(robot).team, squad::PLAYER_TEAM);

    // ОДНОГО очка бонуса импланта хватает: гейт `jge`, а `sub_516C50` прибавляет носимый бонус. Обе половины одной строки.
    scene.body_mut(hacker).wisdom_bonus = 1;
    // Бросок — дело зерна уровня; утверждается, что ГЕЙТ больше не отказывает.
    stand_next_to(&mut scene, hacker, robot);
    let _rolled = scene.debug_hack(robot);
    assert_ne!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.level.strings.get("gf_no_wisdom_4_hack")),
        "the refusal must be gone"
    );
}

/// Тело `type = tech` (машина, ворота) не взламывается вовсе — `sub_517300`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_vehicle_that_is_not_a_robot_is_refused_outright() {
    let mut scene = real_h_house();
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
        Some(scene.level.strings.get("gf_no_ent_4_hack")),
    );
}

/// [`GameScene::visible_targets`] трассирует по ЖИВОЙ стойке тел на обоих концах луча. Тест не предполагает, что присед меняет ответ конкретной пары: он ИЩЕТ в шипнутых уровнях пару, у которой ответ `vision::body_visible` различается между стоячим и приседшим флагом, и лишь затем проверяет, что сцена согласна с приседшим. Ожидание берётся из `logic::vision` (независимый источник), а не из проверяемого кода, и тест не пройти вхолостую: если такой пары нет нигде, он падает. Стойка пишется прямо в размещение, а не через [`GameScene::set_stance`]: у того свои гейты MP и водолаза, а проверяется чтение видимости.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn visibility_is_traced_at_the_live_stance_of_both_bodies() {
    const LEVELS: [&str; 3] = ["h_house", "prison", "science"];
    let mut checked_target_side = false;
    let mut checked_observer_side = false;
    for level in LEVELS {
        let mut scene = real_level(level);
        // Чью видимость меняет присед ЦЕЛИ и чью — НАБЛЮДАТЕЛЯ.
        let (target_pair, observer_pair) = {
            let Some(grid) = scene.world.sealed_grid.as_ref() else {
                continue;
            };
            let trace = Some(&scene.level.world_trace);
            let mut target_pair = None;
            let mut observer_pair = None;
            for observer_index in scene.body_numbers() {
                let Some(spectator) = scene.spectator_of(observer_index) else {
                    continue;
                };
                let observer = scene.body(observer_index);
                let eye = |crouching: bool| {
                    [
                        observer.position[0],
                        observer.position[1],
                        vision::eye_height(observer.position[2], crouching),
                    ]
                };
                for (target_index, target) in scene.bodies() {
                    if target_index == observer_index {
                        continue;
                    }
                    let seen = |observer_crouching: bool, target_crouching: bool| {
                        vision::body_visible(
                            &spectator,
                            eye(observer_crouching),
                            target.position,
                            target_crouching,
                            grid,
                            observer.hex,
                            target.hex,
                            trace,
                        )
                    };
                    if target_pair.is_none() && seen(false, false) != seen(false, true) {
                        target_pair = Some((observer_index, target_index, seen(false, true)));
                    }
                    if observer_pair.is_none() && seen(false, false) != seen(true, false) {
                        observer_pair = Some((observer_index, target_index, seen(true, false)));
                    }
                }
            }
            (target_pair, observer_pair)
        };

        if let Some((observer_index, target_index, expected)) = target_pair {
            if !checked_target_side {
                scene.body_mut(target_index).stance = movepoints::Stance::Crouch;
                let visible = scene
                    .visible_bodies(observer_index)
                    .expect("the observer resolved a spectator during the search above");
                assert_eq!(
                    visible.contains(&target_index),
                    expected,
                    "{level}: body {target_index} crouched, so the scene must answer the way \
                         `vision::body_visible` answers for a crouching TARGET"
                );
                scene.body_mut(target_index).stance = movepoints::Stance::SimpleStand;
                checked_target_side = true;
            }
        }
        if let Some((observer_index, target_index, expected)) = observer_pair {
            if !checked_observer_side {
                scene.body_mut(observer_index).stance = movepoints::Stance::Crouch;
                let visible = scene
                    .visible_bodies(observer_index)
                    .expect("the observer resolved a spectator during the search above");
                assert_eq!(
                    visible.contains(&target_index),
                    expected,
                    "{level}: body {observer_index} crouched, so the scene must trace from \
                         the CROUCHED eye height"
                );
                checked_observer_side = true;
            }
        }
        if checked_target_side && checked_observer_side {
            break;
        }
    }
    assert!(
        checked_target_side,
        "no shipped pair in {LEVELS:?} changes visibility when the TARGET crouches -- the \
             test proved nothing and must not pass"
    );
    assert!(
        checked_observer_side,
        "no shipped pair in {LEVELS:?} changes visibility when the OBSERVER crouches -- the \
             test proved nothing and must not pass"
    );
}

/// Класс тела решают шипнутые данные, и он доходит до ИИ через `sense`. Сверка с телами ТОГО ЖЕ уровня, не assault, чтобы `sense`, отвечающий всем `true`, провалился.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shipped_assault_rows_reach_the_ai_as_the_assault_class() {
    let scene = real_level(ASSAULT_LEVEL);
    let mut assault = 0_usize;
    let mut other = 0_usize;
    for body in scene.body_numbers() {
        let is_assault_row = matches!(
            scene.body(body).behaviour,
            ai_table::Behaviour::Assault | ai_table::Behaviour::AssaultTech
        );
        assert_eq!(
            AiWorld::sense(&scene, body).assault,
            is_assault_row,
            "body {body} ({:?}) reached the AI as the wrong class",
            scene.body(body).behaviour
        );
        if is_assault_row {
            assault += 1;
        } else {
            other += 1;
        }
    }
    assert!(
        assault > 0,
        "{ASSAULT_LEVEL} must carry assault placements, or this test measures nothing"
    );
    assert!(
        other > 0,
        "...and non-assault ones, or the equality above is trivially satisfiable"
    );

    // На уровне, которым пользуется остальной файл, их нет — поэтому проверка переехала сюда.
    let h_house = real_h_house();
    assert!(
        h_house
            .body_numbers()
            .all(|body| !AiWorld::sense(&h_house, body).assault),
        "h_house has no assault row -- a `sense` that said otherwise would be inventing"
    );
}

/// Уровни, чей шипнутый `Spawn/*.txt` несёт строку `r_bot` (`grep -l r_bot` отвечает ровно этими семью; `ai.txt` — сама таблица поведений, не уровень). Больше одного, потому что значит первый, который ЗАГРУЖАЕТСЯ, и одна карта сделала бы тест заложником её собственных долгов загрузчика.
const REPAIR_BOT_LEVELS: &[&str] = &["factory", "service", "science", "radar", "sewer", "reactor"];

/// Ремонтный бот стреляет — на шипнутых данных. Раньше `bot_repair_shot` отвечал `false` для всех тел игры по прочтению «выстрелу нужна цель, а у `sub_5B71F0` её нет, которую порт мог бы дать». Байты говорят обратное: `sub_5B71F0` строит дескриптор цели из id СТРЕЛКА (`0x5b72f0 push esi`, `esi = [ebp+8]`), у выстрела действительно нет цели, и не хватало ТИПА ([`ShootTarget`]), а не подсистемы. Закреплено три вещи (каждая могла быть зелёной отдельно): (1) шов, который зовёт узел, возвращает `true` и оставляет выстрел идущим; (2) он просит те же клипы, что настоящий выстрел — `Shoot`, затем `ShootRecoil` на патрон (это всё, что видит игрок); (3) ничьё здоровье не двигается: точечный выстрел, тихо прошедший через конвейер тел, прошёл бы (1) и (2) и был бы подделкой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_repair_bot_really_fires_and_damages_nobody() {
    let mut found = None;
    for name in REPAIR_BOT_LEVELS {
        let scene = real_level(name);
        let repair_bot = scene
            .body_numbers()
            .find(|&body| matches!(scene.body(body).behaviour, ai_table::Behaviour::RepairBot));
        if let Some(body) = repair_bot {
            found = Some((scene, body, *name));
            break;
        }
    }
    let (mut scene, body, level) = found.expect(
        "one of the shipped r_bot levels must place a repair bot, or this test measures nothing",
    );
    // В строке `repair_bot` `tech.txt` есть `weapons/hcyber` и `24,energy`, поэтому `sub_4714D0` есть чем ответить. Строка без них была бы ответом ДАННЫХ, и сказать это лучше зелёного теста, который ничего не доказывает.
    assert!(
        GameScene::body_weapon(scene.body(body), &scene.level.item_tables).is_some(),
        "{level}: the repair bot's own tech row must carry a weapon"
    );
    let before: Vec<Option<i32>> = scene
        .bodies()
        .map(|(_, placement)| placement.health.map(|health| health.current))
        .collect();
    scene.body_mut(body).current_mp = Some(500);

    assert!(
        AiWorld::bot_repair_shot(&mut scene, body),
        "{level}: body {body} is an r_bot with a weapon -- `sub_5B71F0` must take the shot"
    );
    assert!(
        scene.debug_shot_playing(),
        "a point shot is an activity like any other and must outlive its factory"
    );
    let played = scene.debug_finish_shot();
    assert!(!scene.debug_shot_playing(), "...and must finish");

    assert!(
        played.iter().all(|&(index, _)| index == body),
        "the repair bot animates itself and nobody else: {played:?}"
    );
    let actions: Vec<Action> = played.iter().map(|&(_, action)| action).collect();
    assert_eq!(
        actions.first(),
        Some(&Action::Shoot),
        "anim code 12 first, exactly as at a body: {actions:?}"
    );
    assert!(
        actions.contains(&Action::ShootRecoil),
        "anim code 13 -- the shot itself, once per round: {actions:?}"
    );

    let after: Vec<Option<i32>> = scene
        .bodies()
        .map(|(_, placement)| placement.health.map(|health| health.current))
        .collect();
    assert_eq!(
        before, after,
        "{level}: a point shot has no target entity and must take nobody's health"
    );

    // Тело действительно доходит до ИИ классом, чей узел делает этот вызов; иначе тест доказывал бы шов, в который ничего не ведёт.
    assert_eq!(
        AiWorld::sense(&scene, body).civilian,
        Some(ai_turn::CivilianBehaviour::Bot {
            kind: ai_bot::BotKind::Repair
        }),
        "{level}: body {body} must reach `BotNode` as an r_bot"
    );
}

/// Ремонтный бот стреляет САМ, внутри настоящего хода — проводка. Тест выше ведёт шов руками, этот шов не упоминает: гоняет целые мирные ходы `factory` через `ai_turn::AiSide` и `GameScene::tick` (два вызова, которые делает живая игра) и ждёт выстрел с целью-ТОЧКОЙ. Два хода, потому что так устроена машина: `r_bot` в `thinkSearching` вытягивает клетку и входит в `thinkAttack` в ТОМ ЖЕ тике (`sub_59B880` пишет `*(this + 1) = 1` в ветке «дошёл до заданной точки»), но на этом кончает ход, первый выстрел падает на следующий ход — форма движка, не задержка порта.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_repair_bot_fires_at_a_point_inside_a_real_civilian_turn() {
    let mut scene = real_level("factory");
    let bots: Vec<usize> = scene
        .body_numbers()
        .filter(|&body| matches!(scene.body(body).behaviour, ai_table::Behaviour::RepairBot))
        .collect();
    assert!(
        !bots.is_empty(),
        "`factory` must carry r_bot rows, or this test measures nothing"
    );
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Civilian.code()).expect("a side code fits"));
    let mut point_shots = 0_u32;
    // Выстрел машины идёт ровно столько, сколько играют её клипы `Shoot`/`Shoot Recoil` (около трёх секунд игры: `sub_5BBFA0` ставит срок длиной клипа), а бот стреляет, пока хватает очков. 500 очков — тридцать выстрелов на бота и тысячи кадров на ход; три выстрела доказывают то же.
    const BOT_TURN_MP: i32 = 45;
    // `sub_5C3800` — тот же форсируемый гейт, что открывает `a_real_civilian_turn_on_china_town_...`, по той же причине. ЗАКРЕПЛЁН, а не дёргается раз: `refresh_combat_mode` несёт пополнение `sub_5C39D0`, и голое `scene.world.combat.current = true`, которое `GameScene::tick` перевыводит каждый кадр, — боевой FLIP на каждом кадре, каждый flip выдаёт всем телам новый ход и затёр бы очки, выданные ботам ниже.
    scene.debug_pin_combat_mode(Some(true));
    for _ in 0..2 {
        for &body in &bots {
            scene.body_mut(body).current_mp = Some(BOT_TURN_MP);
        }
        side.begin_turn();
        let mut frames = 0;
        loop {
            let ticked = AiWorld::in_combat(&scene)
                .then(|| side.tick(&mut scene))
                .expect("the gate was just forced open");
            if matches!(scene.debug_shot_target(), Some(ShootTarget::Point(_))) {
                point_shots += 1;
            }
            scene.tick(frame, &mut ctx);
            frames += 1;
            if ticked.done {
                break;
            }
            assert!(frames < 24000, "the side never played out");
        }
    }
    assert!(
        point_shots > 0,
        "no r_bot of `factory` fired in two whole turns -- `sub_5B71F0` is not wired"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_assault_grenadier_hits_group_check_sees_the_cluster() {
    let mut scene = real_h_house();
    let (assault, victim, witness) = seat_assault_grenadier(&mut scene);
    assert_ne!(assault, witness);
    // `sub_5B4310` у оригинала читает руки ПОСЛЕ `sub_5B7900`: гейт целиком, одной кнопкой.
    assert!(
        scene.ai_arm_grenade(assault, victim),
        "двое вплотную — «граната зацепит ещё одного» обязано пропустить бросок"
    );
    assert!(
        scene
            .body(assault)
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .any(|(_, item)| matches!(item, carried::Carried::Grenade(_))),
        "на true граната обязана остаться в руках — следующий fire это бросок"
    );
}

/// Охота state `9` мирного (`sub_599EA0`, else): безоружный мирный подбирает лежащий рядом ствол СЕБЕ В РУКИ, без цены MP; предмет уходит с земли.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unarmed_civilian_takes_a_reachable_ground_weapon_into_the_hands() {
    let mut scene = real_h_house();
    let civ = scene
        .body_numbers()
        .find(|&n| {
            let p = scene.body(n);
            turn::side_of_team(&p.team) == Some(turn::Side::Civilian)
                && p.health.is_some()
                && p.inventory
                    .iter_items()
                    .all(|(_, item)| !item.matches_class(carried::class::WEAPON))
        })
        .expect("h_house seats an unarmed civilian");
    let at = scene.body(civ).position;
    scene.objects.drops.add(
        carried::Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: Some(30),
        },
        at,
    );
    assert!(
        scene.civilian_take_ground_weapon(civ),
        "ствол в 1.5 от мирного обязан быть взят"
    );
    assert!(
        scene
            .body(civ)
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .any(|(_, item)| item.matches_class(carried::class::WEAPON)),
        "ствол обязан оказаться в руках"
    );
    assert!(
        scene.objects.drops.iter().all(|(_, ground)| !ground
            .item
            .matches_class(carried::class::WEAPON)
            || {
                let dx = ground.position[0] - at[0];
                let dy = ground.position[1] - at[1];
                1.5 * 1.5 > dx * dx + dy * dy
            }),
        "взятый предмет обязан уйти с земли"
    );
}
