//! Тесты сцены: ai_behaviour_a.

use super::*;

/// **`N2.5`, проход ④: техника отряда СЧИТАЕТСЯ, и решает это `sub_517340`.**
///
/// `[ДИЗ 0x5668B7]` `(0x200, 4, 0x3B0000)`, `[ДИЗ 0x566920: call 0x517340]`. До задачи порт
/// исключал технику ссылкой на «нерасшифрованный предикат»; он разобран
/// ([`crate::logic::hack::is_tech`]), и машина отряда, стоящая не на стыке, теперь запирает
/// отряд — ровно как у оригинала.
///
/// ⛔ КРАСНЕЕТ на прежней реализации (`!placement.is_vehicle`), где машина отряда в накопитель
/// не входила вовсе.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_party_vehicle_off_the_crossing_closes_the_exit_and_a_robot_does_not() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    };
    assert_ne!(mask, 0);
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    assert_ne!(scene.body(vehicle).hex, hex, "машина стоит не на стыке");
    scene
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);

    // `patrol_drone` — это `robot`, и проход ④ его не берёт: выход открыт.
    assert!(!scene.body(vehicle).is_tech);
    assert!(
        scene.party_exit().is_some(),
        "робот отряда запер выход: предикат sub_517340 читается наоборот"
    );

    // А «техника» — берёт, и её нулевая маска гасит накопитель.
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

/// Обратная сторона: пассажира нет — сообщение всё равно показывают, а кода `0x33` нет.
/// И РОБОТ (`sub_517300`) этой ветки не получает вовсе.
///
/// ⚠️ Про робота проверка НЕ заявляет «краснеет»: `sub_517300` и `sub_517340` читают одно поле
/// `прототип+0x34` (`== 1` против `== 0`) и исключают друг друга по построению — снять первый
/// так, чтобы поведение изменилось, невозможно. Здесь он записан как факт, а не как
/// доказательство.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_empty_vehicle_still_names_gf_no_driver_and_a_robot_never_does() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    scene.debug_pin_combat_mode(Some(false));
    scene.selected = Some(vehicle);
    scene.cursor_manager = CursorManager::Move;
    scene.cursor_pick_dirty = false;
    let want = scene.strings.get(carrier::NO_DRIVER_KEY).to_owned();

    // `patrol_drone` как есть — РОБОТ: `[ДИЗ 0x56BB83]` отсекает его первым.
    assert!(scene.body(vehicle).is_robot && !scene.body(vehicle).is_tech);
    let before = scene.messages.len();
    scene.handle_tactical_click();
    assert!(
        !scene.messages[before..].contains(&want),
        "робот сказал «нет водителя»: предикат sub_517300 не спрошен"
    );

    // А «техника» без экипажа — говорит, и никакого оповещения при этом не шлёт.
    scene.body_mut(vehicle).is_tech = true;
    scene.body_mut(vehicle).is_robot = false;
    let _ = scene.debug_drain_bus_log();
    let before = scene.messages.len();
    scene.handle_tactical_click();
    assert!(scene.messages[before..].contains(&want));
    assert!(
        !scene
            .debug_drain_bus_log()
            .into_iter()
            .any(|entry| entry.code == EntityEvent::ENTRY_FAILED.raw()),
        "код 0x33 ушёл, хотя в машине никого нет"
    );
}

/// Полное истребление строки возвращает «гарантированный хвост»: на заводской сложности
/// `floor(2 * 0.5) = 1`, и `max(2 - 2, 1) = 1`. ⛔ Это НЕ баг порта, а буква `sub_50D980`
/// (`[ДИЗ 0x50DA4C: movss xmm2, [0x68210C]]` — константы frac): не «чинить».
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

/// Alt-Tab with the button held, over both overlays: nothing is left pressed, and the release
/// that arrives with the focus acts on nothing.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn losing_the_focus_cancels_a_press_on_both_overlays() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    // 1. The settings dialog.
    scene.on_event(at(BACK_BUTTON.0, BACK_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    assert!(scene.options.as_ref().expect("up").any_button_held());
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    assert!(!scene.held_mouse_buttons.0);
    assert!(
        !scene.options.as_ref().expect("up").any_button_held(),
        "the button must leave its pressed picture"
    );
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(
        scene.options.is_some(),
        "a press cancelled by Alt-Tab must not close the menu"
    );

    // 2. The question box, whose press is a widget NAME rather than a hotspot.
    scene.on_event(at(EXIT_BUTTON.0, EXIT_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(scene.question.is_some(), "`exit` asks first");
    scene.on_event(at(YES_BUTTON.0, YES_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    let command = scene.on_event(mouse_event(false), &mut ctx);
    assert!(
        !matches!(command, SceneCmd::Switch(_)),
        "a «да» cancelled by Alt-Tab must not tear the level down"
    );
    assert_eq!(scene.level_name, "h_house");
}

/// Портовая добавка: `Cmd` (Super) — второй физический источник `use_`
/// (`HeldKeys::logo`). Оба входа обязаны работать: и ребро клавиши
/// (`KeyCode::SuperLeft`/`SuperRight`), и полный стейт платформы
/// (`UiEvent::Modifiers { logo }`), который один не протухает при возврате фокуса.
/// Владелец привык к `Cmd`+клику из Wine-запусков оригинала (мак-драйвер Wine
/// доставляет `Cmd` как `VK_MENU`); родной модификатор оригинала — Alt (`sub_56DCE0`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cmd_holds_the_use_manager_like_alt_through_both_sources() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

    // Ребро клавиши: платформа лифта ПРОХОДИМА (живой баг «лифт уезжает сам», правка
    // 2026-09-23 в [`Self::cursor_target`]: `walkable: true` для лифта) — без
    // модификатора над тем же гексом Move, а юз держится Alt/`Cmd`. Прежняя посылка
    // «над use-объектом и без Alt — Use» — снятое поведение; тест держит ДОГОВОР
    // `Cmd`-как-`Alt`, а не старый курсор лифта.
    scene.debug_set_cursor_hex(scene.debug_lift_placement_hex("lift1"));
    let (manager, _) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(
        manager,
        CursorManager::Move,
        "платформа лифта проходима: без модификатора — Move (клик заходит на платформу)"
    );
    scene.held_keys.logo = true;
    let (manager, kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Use, "Cmd держит Use, как Alt");
    assert_eq!(kind, Some(crate::logic::cursors::CursorKind::CanUse));
    scene.held_keys.logo = false;

    // Живое ребро из события: SuperLeft защёлкивается и снимается.
    scene.on_event(key_event(KeyCode::SuperLeft, true), &mut ctx);
    assert!(scene.held_keys.logo, "`SuperLeft` down latches");
    scene.on_event(key_event(KeyCode::SuperLeft, false), &mut ctx);
    assert!(!scene.held_keys.logo);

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
        scene.held_keys.logo,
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
    assert!(!scene.held_keys.logo);
}

/// An unresolvable `-give` name must not panic the load, and must not touch anybody's
/// weapon either -- diagnosed (`load_population`'s own diagnostics set, printed to the same
/// stderr stream selection/turn diagnostics already use) and then treated exactly like no
/// `-give` at all. Compares the FULL `held_kind` sequence against a plain load rather than just
/// a count, so a bug that reshuffled which body holds what (rather than changing how many) would
/// still fail this.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn give_with_an_unknown_name_changes_nothing_and_does_not_panic() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    // Обе загрузки должны получить ОДНУ раскладку. Живая игра сеет генератор
    // часами (`crate::logic::rng`), значит без закрепления второй заход расставил бы тела
    // иначе, и сравнение «до и после» сравнивало бы две разные карты.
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

/// M12 (P1-17): the `specops` regression, on the real level that produced it.
///
/// `AiSide::comparator_for` used to answer `None` for `patrol`/`patroltech` because the first
/// attempt to wire them handed the patrol predicate the naive `MP / mp_per_hex` disc, and
/// `h_house`'s `specops` walked twenty hexes out of the fight. This asserts the two halves of
/// what closed it, on the shipped data rather than on a fixture:
///
/// 1. the reserve really bites -- the walking radius is a small fraction of the move-range
///    budget the same body's overlay would draw;
/// 2. the route the patrol comparator picks is inside that radius, so no body can walk out of
///    the fight through this path however the predicate rates the cells.
///
/// [`Self::an_enemy_turn_shoots_the_player`](fn@an_enemy_turn_shoots_the_player) is the other
/// half of the same oracle: it fails the moment a patrol body repositions instead of firing.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_patrolling_body_is_held_near_the_fight_by_its_own_reserve() {
    let Some(scene) = real_h_house() else {
        return;
    };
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
        let unit_inv = scene.unit_inv.expect("a real level loads unit_inv.txt");
        // The FIXED half of the reserve, which no fire-mode rung can hand back: a full sweep
        // plus a pose change. `8 + 7` on the shipped file, computed rather than spelled so the
        // assertion still means the same thing under a data overlay.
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
            // A hex path may wind, but it cannot leave the disc the candidates came from: the
            // winner is a cell of `candidate_disc(current, radius)`, so its Chebyshev offset
            // from the start is bounded by the radius.
            let sealed = scene.sealed_grid.as_ref().expect("h_house has a grid");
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

/// An enemy `patrol` body IN weapon range of a seen target walks on its turn.
///
/// The whole of the owner's `h_house` report: five enemy bodies, every one a `patrol` row
/// (`h_house.txt`: loris `ss_p`, three controllers `p_p`, the drone `sst_p`), all seeing the
/// squad and none taking a step -- only TURNED and SHOOT lines. The engine's answer is
/// `sub_59FD00`, which has no in-range gate (see the unit test
/// `logic::ai_turn::tests::a_patrol_body_that_already_covers_the_target_repicks_its_cell_every_turn`
/// for the three disassembler sites); this is the same claim through the REAL scene: real grid,
/// real weapons, real vision, the enemy's own turn played out by the ring.
///
/// Staged, because a fresh `h_house` load parks its five controllers 21+ units out: the test
/// puts one of them a couple of hexes off the player -- inside his weapon's range by a wide
/// margin -- and asserts the body's OWN walk (`walk_start` with its actor number, and the hex
/// really changing) before the side's turn is over.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_in_range_patrol_enemy_walks_during_its_own_turn() {
    install_triggerless_campaign();
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // A real cell two or three hexes off the player: inside any long arm's range, and
    // reachable, so the reposition route has something to cross.
    let sealed = scene.sealed_grid.clone().expect("h_house has a grid");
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

    scene.combat_mode = true;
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

/// M12 (P1-17), part C: the three `CivilianNode` seams `8708e88` left on their defaults.
///
/// `AiWorld::civilian_set_gait`, `civilian_has_weapon` and `civilian_reload` were defined,
/// called by the node every frame and NOT overridden here, so in a running level a shot
/// civilian neither ran nor reloaded. The fourth change is what makes the third reachable:
/// `civilian_loaded_weapon` used to answer the same question as `civilian_has_weapon`, so the
/// node's "armed but empty -> reload" arm could not be entered by any body at all.
///
/// Asserted through the trait, not through the inherent methods, because the defect was that
/// the TRAIT impl was missing while the inherent methods were all there.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_civilian_with_an_empty_magazine_reloads_and_can_be_told_to_run() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let armed = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && carried::armed_slot(&placement.inventory, &scene.item_tables)
                    .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
        })
        .map(|(number, _)| number)
        .expect("h_house places bodies with loaded weapons");

    assert!(AiWorld::civilian_has_weapon(&scene, armed));
    assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

    // Empty the magazine: the two questions must now DIFFER, which is the whole point.
    let slot = carried::armed_slot(&scene.body(armed).inventory, &scene.item_tables)
        .expect("just checked")
        .0;
    // ⚠️ **Доказано данными: NO shipped `h_house` body carries a spare box of its own
    // caliber**, so the reload half has to be given one -- otherwise `sub_566AD0` refuses and
    // the seam would be exercised only through its "no". Measured, not assumed: the search
    // above was first written to require one and found nothing on the whole level.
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

    // ...and the reload seam really reloads, through `GameScene::reload_body`.
    assert!(AiWorld::civilian_reload(&mut scene, armed));
    assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

    // The gait seam is `GameScene::set_gait`, so it writes the field the mover reads.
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

/// M8 block 8, wired end to end on a shipped map: the `H` key arms the mode, the next click
/// runs `sub_562040`'s gates and `sub_56FBF0`'s roll, and a taken robot is the player's
/// **forever**.
///
/// `h_house` ships three robots (two `patrol_drone`, one `cyber_spider`) against the player's
/// own `wisdom 70` body, so the whole chain runs against real `tech.txt`/`people.txt` numbers
/// rather than a fixture. The actor's wisdom is raised for the roll alone: at the shipped
/// `70 vs 60` the chance is exactly `0.5` and the outcome would be a coin flip on the level's
/// seed, which would make this test say nothing on half the runs.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// **(б): полиция целится во взломанного дрона НАПРЯМУЮ** — вопрос цели ИИ идёт
/// предикатом `sub_5767A0` (ключ стороны: `4` → литерал `"player"`, `2` → подкоманда), а не
/// сравнением подкоманд. `[ДАН]` `alignment.txt`: `police` перечисляет `player` во врагах,
/// поэтому после взлома (сторона 2→4, ключ `player`) бывшие свои видят дрон целью сами, без
/// группового зрения (`sub_5B4AC0`) — как в журнале владельца: hp 16→4→0 от полиции.
///
/// Краснеет на предикате по подкомандам: дрон с нестертым/стертым `subteam` там — «своя»
/// (`is_enemy("police", "police")` ложь), и цель ИИ не назначается никогда; групповое зрение
/// в [`GameScene::ai_target_for`] не входит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn police_aim_at_the_hacked_drone_directly_not_only_through_the_group_answer() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    // Наблюдатель -- другое тело полиции с подкомандой (второй дрон), не сама цель.
    let observer = scene
        .bodies()
        .find(|(number, placement)| {
            *number != robot
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.subteam == "police"
        })
        .map(|(number, _)| number)
        .expect("h_house ставит нескольких роботов pt_p -> police [ДАН]");
    // Видимость строим сами, как в проверке группового зрения: юнит в сторону от цели,
    // глубоко внутри внутреннего радиуса обзора, где конус и стены не спрашиваются.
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

/// F4: **один взлом — ровно одна панель техники.** Живой лог показал обратное: игрок взял
/// ОДНОГО робота, а по верху экрана зажглись ТРОЕ, потому что `icon_frame` набирал список
/// вовсе без команды (`is_vehicle && is_robot && !dead`).
///
/// В оригинале список `HackVehicleMgr` пополняет только `sub_570D30`, только по событию `3`
/// (`ChangeTeam`, `sub_5287F0`), и внутри стоит `cmp eax, 4` / `jne` @ `0x570D8B` — команда
/// РОВНО `player`. Здесь это проверено на шипнутой карте: `h_house` ставит нескольких живых
/// роботов, и до взлома панелей быть не должно ВООБЩЕ, а после — ровно одна, того самого
/// тела, и с жёлтой рамкой (взломанный робот становится выделенным, `sub_56B0E0`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// Далёкого робота хакер СНАЧАЛА ОБХОДИТ НОГАМИ, и только дойдя — взламывает.
///
/// ≙ `sub_56AE20` состояние `2`: слот 4 (`sub_56DA70`) видит, что цель не вплотную, слот 1
/// (`sub_5683A0`) строит `MoveActivity` до клетки из таблицы поля проходимости, и по её концу
/// `sub_570460` доводит действие. Разбор — [`crate::logic::hack::needs_approach`].
///
/// ⛔ **Замер владельца на живой игре 2026-08-29** и есть повод этой проверки: «хакер не
/// подбегает к роботу, стоит на месте, очки тратятся только на взлом». Порт отказывал в
/// подходе по неверному чтению таблицы `dword_70FFD0`.
///
/// Проверено МУТАЦИЕЙ: если `hack_body_inner` вернуть прежний отказ вместо
/// `start_hack_approach`, первый же `assert` краснеет — робот остаётся чужим и ходьбы нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_far_robot_is_walked_up_to_before_the_roll() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    // В оригинале подход ходока прерывается на первом же НОВОМ враге в поле
    // зрения (гейт `OpponentViewDrv`/`ReactionDrv`, спека KDR-83), а полиция h_house
    // (`controller_w_n`, метка `p_p` → подкоманда `police`) открывается по дороге. Само
    // прерывание меряют `logic_walk_interrupt.rs` и сценарий
    // `kdr83_walk_interrupt.kdr`; здесь проверяется механика подхода, поэтому полиция на
    // время проверки нейтральна и ходьба доходит.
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

    // ...и ноги действительно идут. Кадры крутятся, пока держится ходьба.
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
    // ⚠️ Очки хода здесь НЕ проверяются, и это не пропуск: проверка идёт ВНЕ боя, а вне боя
    // `sub_518DF0` не списывает ничего вовсе (`crate::logic::movepoints::spend_mp`) — ни за
    // дорогу, ни за попытку. Цену самой попытки меряет
    // `a_hack_costs_ten_move_points_in_combat_whether_it_works_or_not`.
}

/// M8 block 8: gate 6 (`0x562769`, `jge`) refuses a robot brighter than the hacker, and says
/// so on the screen rather than in the log alone.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// M11-fix, audit `docs/audit/m5-tactical.md` F2: [`GameScene::visible_targets`] traces at the
/// bodies' LIVE stance, on both ends of the ray.
///
/// The test does not assume that crouching changes any particular pair's answer -- it SEARCHES
/// the shipped levels for a pair whose answer `vision::body_visible` itself gives differs
/// between the standing and the crouching flag, and only then checks that the scene agrees with
/// the crouching one. That keeps the expectation coming from `logic::vision` (an independent
/// source that this file's change does not touch) rather than from the code under test, and it
/// makes the test impossible to satisfy vacuously: if no such pair exists anywhere in the list,
/// the test fails rather than passing quietly.
///
/// The stance is written directly into the placement rather than through
/// [`GameScene::set_stance`], on purpose: that setter has its own MP and scuba gates and
/// what is under test here is the visibility read, not the gate.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn visibility_is_traced_at_the_live_stance_of_both_bodies() {
    const LEVELS: [&str; 3] = ["h_house", "prison", "science"];
    let mut checked_target_side = false;
    let mut checked_observer_side = false;
    for level in LEVELS {
        let Some(mut scene) = real_level(level) else {
            return;
        };
        // Whose visibility does the TARGET's own crouch change, and whose the OBSERVER's?
        let (target_pair, observer_pair) = {
            let Some(grid) = scene.sealed_grid.as_ref() else {
                continue;
            };
            let trace = Some(&scene.world_trace);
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

/// The class a body gets is decided by shipped data and reaches the AI through `sense`. Held
/// against the bodies on the SAME level that are not assault, so a `sense` that answered `true`
/// for everybody would fail here.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shipped_assault_rows_reach_the_ai_as_the_assault_class() {
    let Some(scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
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

    // The level the rest of this file uses has none, which is why the check moved here.
    if let Some(h_house) = real_h_house() {
        assert!(
            h_house
                .body_numbers()
                .all(|body| !AiWorld::sense(&h_house, body).assault),
            "h_house has no assault row -- a `sense` that said otherwise would be inventing"
        );
    }
}

/// P1-18: the levels whose shipped `Spawn/*.txt` carries an `r_bot` row -- measured with
/// `grep -l r_bot`, which answers exactly these seven (`ai.txt` being the behaviour table
/// itself, not a level). More than one because the first that LOADS is the one that matters and
/// naming a single map would make this test hostage to that map's own loader debts.
const REPAIR_BOT_LEVELS: &[&str] = &["factory", "service", "science", "radar", "sewer", "reactor"];

/// **P1-18: the repair bot fires.** The acceptance criterion of this task, on shipped data.
///
/// Until this commit `bot_repair_shot` answered `false` for every body in the game, on the
/// reading that a shot needs a target and `sub_5B71F0` has none this port could supply. The
/// bytes say the opposite: `sub_5B71F0` builds its target descriptor from the SHOOTER's own
/// entity id (`0x5b72f0 push esi`, `esi = [ebp+8]`), so the pull genuinely has no target and the
/// missing piece was a TYPE ([`ShootTarget`]), not a subsystem.
///
/// Three things are pinned, and each one would have been green on its own before:
///
/// 1. the seam the node actually calls returns `true` and leaves a pull running;
/// 2. that pull asks for the same clips a real shot does -- `Shoot`, then `ShootRecoil` per
///    round -- which is the only thing a player can SEE of it;
/// 3. **nobody's health moves.** A point shot that quietly went through the body pipeline would
///    pass (1) and (2) and be a fabrication; this is the assertion that says it did not.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_repair_bot_really_fires_and_damages_nobody() {
    let mut found = None;
    for name in REPAIR_BOT_LEVELS {
        let Some(scene) = real_level(name) else {
            // No game directory at all -- the same silent skip every other real-data test takes.
            return;
        };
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
    // `tech.txt`'s `repair_bot` row carries `weapons/hcyber` and `24,energy`, so `sub_4714D0`
    // has something to answer with. A row that did not would be a DATA answer, and saying so
    // beats a green test that proves nothing.
    assert!(
        GameScene::body_weapon(scene.body(body), &scene.item_tables).is_some(),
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

    // ...and the body really does reach the AI as the class whose node makes that call. Without
    // this the test would prove a seam nothing routes to.
    assert_eq!(
        AiWorld::sense(&scene, body).civilian,
        Some(ai_turn::CivilianBehaviour::Bot {
            kind: ai_bot::BotKind::Repair
        }),
        "{level}: body {body} must reach `BotNode` as an r_bot"
    );
}

/// **P1-18, the wiring half: a repair bot fires ON ITS OWN, inside a real turn.**
///
/// The test above drives the seam by hand. This one never mentions it: it plays whole civilian
/// turns of the shipped `factory` through `ai_turn::AiSide` and `GameScene::tick`, exactly the
/// two calls the running game makes, and watches for a pull whose target is a POINT.
///
/// Two turns, because the machine needs them: an `r_bot` in `thinkSearching` draws a cell and
/// enters `thinkAttack` in the SAME tick (`sub_59B880` writes `*(this + 1) = 1` in the "дошел до
/// заданной точки" branch) but ends its turn there, so the first shot can only fall on the turn
/// after. That is the engine's own shape, not a delay this port added.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты factory), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_repair_bot_fires_at_a_point_inside_a_real_civilian_turn() {
    let Some(mut scene) = real_level("factory") else {
        return;
    };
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
    // `sub_5C3800` -- the same forced gate `a_real_civilian_turn_on_china_town_...` opens, and
    // for the same reason. PINNED rather than poked once per frame: since `refresh_combat_mode`
    // carries `sub_5C39D0`'s refill, a bare `scene.combat_mode = true` that `GameScene::tick`
    // re-derives away every frame is a combat FLIP every frame, and each flip assigns every
    // body a fresh turn's worth -- which would overwrite the `500` this test hands the bots
    // below on the very next frame.
    scene.debug_pin_combat_mode(Some(true));
    for _ in 0..2 {
        for &body in &bots {
            scene.body_mut(body).current_mp = Some(500);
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
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, witness) = seat_assault_grenadier(&mut scene);
    assert_ne!(assault, witness);
    // `sub_5B4310` в оригинале читает руки ПОСЛЕ `sub_5B7900` — гейт целиком, одной кнопкой.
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

/// Охота state `9` мирного (`sub_599EA0`, else) — безоружный мирный
/// подбирает лежащий рядом ствол СЕБЕ В РУКИ, без цены MP; предмет уходит с земли.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unarmed_civilian_takes_a_reachable_ground_weapon_into_the_hands() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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
    scene.world_drops.add(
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
        scene.world_drops.iter().all(|(_, ground)| !ground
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
