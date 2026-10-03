//! Тесты сцены: реестр тел, отряд, настройки.

use super::*;

/// **Переход не лечит бойца и не отбирает у него добытое** — тело переезжает ТО ЖЕ.
///
/// ≙ `sub_5107C0`: `UsualLevelEnter` сущностей не конструирует, он переставляет уже
/// существующие, поэтому терять при переезде нечего по устройству. С `R8` это и у порта
/// устройство: реестр живёт весь запуск ([`super::entities`]), тело переезжает в своём слоте,
/// груз не нужен.
///
/// ⛔ **Замер владельца 2026-08-29** и разбор кода: когда-то везли только состав отряда, а
/// тело собиралось заново по `people.txt` — каждый переход возвращал полное здоровье и
/// выбрасывал всё подобранное. Потом тела возили клонами (`Incoming::carried_bodies`), с
/// `R8` груз упразднён вместе с полем.
///
/// Проверено МУТАЦИЕЙ (`R8`): убрать сдачу реестра держателю
/// (`stow_entities_for_arrival`) — прибытие получает пустой реестр, тела собираются заново,
/// обе половины краснеют (здоровье возвращается к полному, добытая вещь исчезает).
#[test]
fn a_wound_and_a_picked_up_thing_survive_the_crossing() {
    let Some(mut from) = real_h_house() else {
        return;
    };
    let fighter = from
        .squad_body_indices()
        .next()
        .expect("h_house ships exactly one player-team body");
    // Ранение и добыча -- ровно то, что прежде терялось.
    let full = from
        .body(fighter)
        .health
        .as_ref()
        .map(|health| health.max)
        .expect("a person carries a health pool");
    let wounded = full / 2;
    if let Some(health) = from.body_mut(fighter).health.as_mut() {
        health.current = wounded;
    }
    let loot_before = from.body(fighter).inventory.iter_items().count();
    from.body_mut(fighter)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            crate::logic::carried::Carried::Armor("kevlar".to_owned()),
        )
        .expect("рюкзак растёт, места хватает всегда");
    assert_eq!(
        from.body(fighter).inventory.iter_items().count(),
        loot_before + 1,
        "добыча действительно легла в рюкзак"
    );

    let incoming = Incoming {
        squad: from.carried_squad(),
        landing_point: Some(3),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    // `R8`: тело переезжает само — реестр сдаётся держателю и берётся новой картой в
    // аренду; ранение и добыча при этом никуда не пишутся, они живут в записи.
    from.stow_entities_for_arrival();
    let next = GameScene::load_arriving(
        from.assets.clone(),
        "china_town",
        incoming,
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load");

    let arrived = next
        .squad_body_indices()
        .next()
        .expect("боец обязан приехать");
    assert_eq!(
        next.body(arrived)
            .health
            .as_ref()
            .map(|health| health.current),
        Some(wounded),
        "переход не лечит: здоровье приезжает таким, каким было"
    );
    assert_eq!(
        next.body(arrived).inventory.iter_items().count(),
        loot_before + 1,
        "подобранное на прошлой карте приезжает вместе с бойцом"
    );
    // ...а место всё-таки НОВОЕ -- иначе тело приехало бы на клетку прошлой карты.
    let grid = next
        .grid
        .as_ref()
        .expect("china_town.grid must have loaded");
    let landing_hexes = CrossingPoints::from_grid(grid).hexes(3).to_vec();
    assert!(
        landing_hexes.contains(&next.body(arrived).hex),
        "боец стоит на площадке точки входа этой карты, а не там, где стоял на прошлой"
    );
}

const MODE2_CANCEL_BUTTON: (i32, i32) = (164 + 311, 90 + 397);

/// ≙ `PoL::LooseGameAct` (`0x6332F0`): флаг «игра кончена»
/// (`*(sub_5C3960()+18) = 1`), HUD спрятан и открыто модальное окно опций В РЕЖИМЕ 2
/// (`Screens::show(7)` + `setMode(2)`: видны только `ok`/`cancel`, вкладок нет, панель
/// `SaveLoad`). Тик под флагом не двигает ни часы, ни кольцо — ветка флага `sub_46B900`
/// (`0x46bb21: test al,al; jne 0x46bb2c`) кадр уровня не зовёт вовсе.
#[test]
fn the_loose_game_raises_the_flag_opens_mode_2_and_freezes_the_level() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    use crate::shell::options_screen::OptionsMode;
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    scene.set_clock_seconds(0.0);

    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    assert_eq!(
        scene.debug_game_ended(),
        Some(false),
        "флаг «игра кончена» поднят поражением"
    );
    assert!(
        scene.options.is_some(),
        "поражение открывает модальное окно опций"
    );
    assert_eq!(
        scene.debug_options_mode(),
        Some(OptionsMode::LoadOnly),
        "и это режим 2 -- «загрузись или уходи»"
    );

    // Ввод в уровень мёртв: Enter (сдача хода) под окном не доходит до мира -- как у
    // оригинала, где под модальным экраном менеджер ввода уровня не тикается.
    scene.autoturn = true;
    let frozen_turns = scene.turn_counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    for _ in 0..4 {
        assert!(matches!(scene.tick(frame, &mut ctx), SceneCmd::Redraw));
    }
    assert_eq!(scene.clock_seconds, 0.0, "часы под флагом стоят");
    assert_eq!(
        scene.turn_counter, frozen_turns,
        "кольцо ходов под флагом стоит"
    );
}

/// `cancel` режима 2: окно закрывается, а уровень остаётся замершим -- флаг
/// «игра кончена» никуда не уходит, часы и кольцо стоят, `M`/`Esc` меню снова не открывают.
/// ⚠️ Это то место, где наивный порт «окно закрылось -- играем дальше» расходится с
/// оригиналом: `sub_46B900` читает флаг КАЖДЫЙ кадр независимо от окна.
#[test]
fn the_mode_2_cancel_closes_the_window_and_the_level_stays_frozen() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    scene.set_clock_seconds(0.0);
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);

    let command = click_interface(
        &mut scene,
        &mut ctx,
        MODE2_CANCEL_BUTTON.0,
        MODE2_CANCEL_BUTTON.1,
    );
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.options.is_none(), "`cancel` режима 2 закрывает окно");
    assert_eq!(
        scene.debug_game_ended(),
        Some(false),
        "флаг при закрытии окна НЕ снимается"
    );

    // Уровень замер: ни часы, ни кольцо.
    scene.autoturn = true;
    let frozen_turns = scene.turn_counter;
    for _ in 0..4 {
        scene.tick(frame, &mut ctx);
    }
    assert_eq!(scene.clock_seconds, 0.0);
    assert_eq!(scene.turn_counter, frozen_turns);

    // И ввод мёртв по-настоящему: `M` не открывает меню, `Esc` не уводит с уровня.
    scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(
        scene.options.is_none(),
        "после поражения меню не открывается"
    );
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.options.is_none());
    assert_eq!(scene.debug_game_ended(), Some(false));
}

/// ≙ `PoL::WinGameAct`, такт 2 (`0x630BCB` флаг + `sub_47B240(…, off_6F28AC)`):
/// победа поднимает тот же флаг и уводит на `CreditsMenu` -- тоже отложенной сменой сцены,
/// потому что зовётся изнутри тика очереди актов.
#[test]
fn the_win_game_raises_the_flag_and_defers_a_switch_to_the_credits_menu() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, true);
    assert_eq!(
        scene.debug_game_ended(),
        Some(true),
        "флаг «игра кончена» поднят победой"
    );
    assert!(
        scene.options.is_none(),
        "победа не открывает окно поражения -- она уходит на экран титров"
    );
    assert_eq!(
        scene.debug_pending_menu(),
        Some("CreditsMenu"),
        "`off_6F28AC` = `CreditsMenu` (recon-menu-graph)"
    );
    let command = scene.tick(Duration::from_millis(16), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(_)),
        "победа обязана сменить сцену в хвосте тика"
    );
}

/// F5, requirement 1 + 2 + 3: `B` flips `storage+72` on the SELECTED body and opens NO
/// screen -- the direct refutation of what this port did until F5, where `B` shared the
/// inventory key's arm.
#[test]
fn key_b_flips_the_active_item_source_and_opens_no_screen() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let neighbour = scene
        .body_numbers()
        .find(|index| *index != body)
        .expect("h_house places more than one body");
    scene.body_mut(neighbour).fast_access = false;

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    assert!(!scene.body(body).fast_access, "starts down");
    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    // ⛔ The whole point: the original's `B` calls none of `sub_550850`/`sub_550960`/
    // `sub_550AC0`, so nothing may be on screen afterwards.
    assert_ne!(
        scene.screens.current(),
        GameScreenState::Inventory,
        "`B` used to open `InventoryScreen` here -- `sub_56B780` opens nothing at all"
    );
    assert_eq!(scene.screens.current(), GameScreenState::None);
    assert!(scene.body(body).fast_access, "false -> true");
    assert!(
        !scene.body(neighbour).fast_access,
        "`sub_538050` reaches the SELECTED body's storage and no other"
    );

    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    assert!(
        !scene.body(body).fast_access,
        "true -> false: `sub_51FC00(!value)`"
    );
    assert_eq!(scene.screens.current(), GameScreenState::None);

    // Requirement 3: with nothing selected the key is inert, not a panic.
    scene.deselect();
    let before: Vec<bool> = scene
        .bodies()
        .map(|(_, placement)| placement.fast_access)
        .collect();
    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    let after: Vec<bool> = scene
        .bodies()
        .map(|(_, placement)| placement.fast_access)
        .collect();
    assert_eq!(before, after, "no selection, no storage to flip");
    assert_eq!(scene.screens.current(), GameScreenState::None);
}

/// **The owner's own bug report, 2026-08-14: «перебор быстрого доступа показывает патроны».**
///
/// ≙ the third condition of the cursor step `sub_5830C0` — `sub_527F80(2, body, thing, 3, 0, 0)`
/// → `sub_52D0E0(thing, 3)`, the six-way whitelist `{1, 4, 32, 256, 512, 1024}`. The mask the
/// strategy carries is `2047` and would let a cartridge through
/// so a port that only reproduced the mask fails
/// this test.
///
/// Three classes are pinned separately, because "everything but ammunition" would pass a test
/// that only looked at cartridges: the CARTRIDGES (`2`), the KEY (`128`, which the original
/// finds through `sub_566F50` instead) and the worn HELMET (`16`).
#[test]
fn the_quick_access_ring_skips_ammunition_keys_and_armour() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.body_mut(body).fast_access = true;

    // Two full laps in each direction: every stop the ring has must be seen, and nothing else.
    let mut seen: Vec<usize> = Vec::new();
    for key in [KeyCode::BracketRight, KeyCode::BracketLeft] {
        for _ in 0..2 * GAPPY_OCCUPIED.len() {
            scene.on_event(key_event(key, true), &mut ctx);
            if let Some(slot) = scene.body(body).fast_access_slot {
                if !seen.contains(&slot) {
                    seen.push(slot);
                }
            }
        }
    }
    seen.sort_unstable();
    assert_eq!(
        seen, GAPPY_RING,
        "the ring is the hand-holdable slots alone"
    );
    for skipped in [22, 25, 1] {
        assert!(
            !seen.contains(&skipped),
            "slot {skipped} is not hand-holdable and must never be a stop of the ring"
        );
    }
    assert!(
        !seen.contains(&3),
        "slot 3 IS hand-holdable and IS inside group 8 -- it is out because the cursor step's \
             fourth condition throws away the item already in the hands (`0x5831D2`)"
    );
    assert_ne!(
        seen,
        GAPPY_OCCUPIED.to_vec(),
        "walking every occupied slot of group 8 is exactly the defect being fixed"
    );

    // ...and the owner's own configuration, spelled out: a backpack holding CARTRIDGES and one
    // grenade. Both keys must land on the grenade and stay there.
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(24);
    storage.place(
        22,
        carried::Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(10),
        },
    );
    storage.place(23, carried::Carried::Grenade("handy_grenade".to_owned()));
    scene.body_mut(body).inventory = storage;
    scene.body_mut(body).fast_access_slot = None;
    for key in [KeyCode::BracketRight, KeyCode::BracketLeft] {
        for _ in 0..3 {
            scene.on_event(key_event(key, true), &mut ctx);
            assert_eq!(
                scene.body(body).fast_access_slot,
                Some(23),
                "the grenade is the only stop; the cartridges are not one"
            );
            assert_ne!(
                scene.body(body).fast_access_slot,
                Some(22),
                "«перебор показывает патроны» -- the defect this asserts is gone"
            );
        }
    }
}

/// Review fix #3 (`KeyT` + captured mouse deadlock): entering tactical mode while the
/// mouse is captured must release it immediately, not leave `cursor_mode()` reporting
/// `Captured` until the player finds `Escape`.
///
/// ⚠️ Rewritten 2026-08-11: free-look is no longer the default, so this test has to ASK for
/// it before it can test the way back out of it. What it guards is unchanged.
#[test]
fn key_t_releases_a_captured_mouse_when_entering_tactical_mode() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // `-freelook`: without it the mouse cannot be captured at all and there is nothing to
    // release. See `GameScene::free_look_enabled`.
    scene.free_look_enabled = true;
    scene.tactical_cursor = false;
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Pressed,
        },
        &mut ctx,
    );
    assert!(scene.captured, "a click under -freelook grabs the camera");
    assert_eq!(scene.cursor_mode(), CursorMode::Captured);
    scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx);
    // ⚠️ Переписано 2026-08-15: утверждение теперь про ФЛАГ свободного взгляда, а не про
    // `cursor_mode()`. С собственным курсором порта тактический режим ТОЖЕ отвечает
    // `Captured` (`Self::cursor_mode`'s own doc: замок указателя — это то, чем порт
    // заменяет `SetCursorPos` оригинала), поэтому режим больше не отличает «свободный взгляд
    // держит камеру» от «уровень запер указатель под собственный курсор». Дефект, который
    // тест сторожит, — именно первое: `KeyT` обязан вернуть мышь игроку.
    assert!(
        !scene.captured,
        "KeyT must release a captured mouse when entering tactical mode"
    );
    assert!(scene.tactical_cursor);
}

/// 2026-08-11, the live defect this default change fixes: with `-freelook` NOT given, a
/// left click must never grab the camera. The old default did, and a player's first click
/// span the view instead of selecting a soldier.
#[test]
fn without_freelook_a_click_never_grabs_the_camera() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    assert!(
        scene.tactical_cursor,
        "a fresh scene starts on the tactical cursor"
    );
    assert!(!scene.free_look_enabled);
    for button in [UiMouseButton::Left, UiMouseButton::Right] {
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Pressed,
            },
            &mut ctx,
        );
        // ⚠️ См. соседний тест: проверяется ФЛАГ свободного взгляда. `cursor_mode()` с
        // 2026-08-15 отвечает `Captured` и на тактическом уровне — там заперт указатель под
        // собственный курсор порта, а не отдана камера.
        assert!(
            !scene.captured,
            "{button:?} must not capture the mouse without -freelook"
        );
    }
    // And `T` is inert, rather than silently handing the player a mode the original has not
    // got and this build did not ask for.
    scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx);
    assert!(
        scene.tactical_cursor,
        "T must not leave the tactical cursor"
    );
}

/// Review fix #3 (`!repeat` guards): an OS key-repeat event for `KeyT`/`KeyP`/`Tab` must
/// NOT re-toggle/re-cycle -- only the first (non-repeat) press does.
#[test]
fn os_key_repeat_does_not_re_toggle_the_new_m54_bindings() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    // `T` only toggles when free-look was asked for; start from the free-look side so the
    // repeat guard is testable at all (2026-08-11 default change).
    scene.free_look_enabled = true;
    scene.tactical_cursor = false;
    let repeat_t = UiEvent::Key {
        code: KeyCode::KeyT,
        state: UiElementState::Pressed,
        repeat: true,
    };
    assert!(!scene.tactical_cursor);
    scene.on_event(repeat_t.clone(), &mut ctx); // a REPEAT event with nothing pressed before it yet
    assert!(
        !scene.tactical_cursor,
        "a repeat event must not toggle tactical_cursor on its own"
    );
    scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx); // real, non-repeat press
    assert!(scene.tactical_cursor);
    scene.on_event(repeat_t, &mut ctx); // OS auto-repeat while still held
    assert!(
        scene.tactical_cursor,
        "a repeat event must not toggle tactical_cursor back off"
    );
}

/// Review fix #4: [`GameScene::debug_select_by_hex`] must go through the SAME
/// [`crate::logic::squad::can_select`] gate a real tactical click does -- not just the pure
/// predicate `tests/logic_squad.rs` already covers, but the actual scene-level call path.
#[test]
fn debug_select_by_hex_is_gated_by_possess_any_end_to_end() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let non_player_hex = scene
        .bodies()
        .find(|(_, placement)| placement.team != squad::PLAYER_TEAM)
        .map(|(_, placement)| placement.hex)
        .expect("h_house places at least one non-player body");

    // A level now enters with its first squad member selected (`Self::select_on_level_entry`),
    // so this asserts the REFUSAL left that selection alone rather than that nothing is
    // selected at all.
    let on_entry = scene.selected();
    assert!(on_entry.is_some(), "a level enters with a squad member up");
    assert!(
        !scene.debug_select_by_hex(non_player_hex),
        "a non-player body must not be selectable without possess_any"
    );
    assert_eq!(scene.selected(), on_entry);

    scene.set_possess_any(true);
    assert!(
        scene.debug_select_by_hex(non_player_hex),
        "the SAME body must become selectable once possess_any is on"
    );
    assert!(scene.selected().is_some());
}

// Одинарный клик против двойного. Словарь снят с `sub_4BBF40` (Static слот 33,
// писатель поля `+0x50`) и потребителей `sub_4654A0`/`sub_465730`/`sub_4657B0`; спека --
// `docs/superpowers/specs/2026-09-04-kdr68-icon-click-single-vs-double.md`.

/// Значок врага над полицейским, стоящим вплотную к выбранному бойцу, -- общая заготовка
/// кликовых проверок KDR-68.
fn an_enemy_icon_with_a_cursor_over_it(scene: &mut GameScene) -> crate::level::enemy_icons::Icon {
    let Some((hacker, _robot)) = a_hacker_and_a_robot(scene) else {
        panic!("h_house ships a player-side body with movement");
    };
    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    let police = scene
        .bodies()
        .find(|(_, placement)| {
            placement.subteam == "police" && !placement.is_robot && !placement.is_vehicle
        })
        .map(|(index, _)| index)
        .expect("h_house ships policeman rows (Scripts/Spawn/h_house.txt)");
    // «В упор» готовым швом: метр по X -- внутри внутреннего радиуса обзора, так что
    // видимость не зависит ни от конуса взгляда, ни от стен соседнего гекса.
    assert!(
        scene.debug_teleport_body_beside(police, hacker),
        "полицейского обязаны поставить вплотную"
    );
    // Клик идёт через `Self::frame_size` -- она должна совпасть с раскладкой,
    // по которой вычислен курсор.
    scene.frame_size = (1280, 720);
    let (width, height) = (1280, 720);
    let frame = scene.icon_frame(width, height);
    let icon = frame
        .enemies
        .iter()
        .find(|icon| icon.body == police)
        .cloned()
        .expect("полицейский вплотную к бойцу обязан дать значок врага");
    scene.cursor_screen = Some(((icon.x + 2) as f32, (icon.y + 2) as f32));
    icon
}

/// ≙ `sub_4654A0` (`[ДИЗ 0x4654a6: cmp dword ptr [eax+0x50], 8]`): значок врага
/// отвечает ТОЛЬКО на код 8 -- двойной клик ЛКМ. Одинарный клик (код 2, фронт нажатия)
/// значок врага игнорирует целиком: клик съедается интерфейсом, но ни камера, ни выделение
/// не трогаются.
///
/// 🔴 Красная ДО правки: порт вёл камеру уже на одинарный клик.
#[test]
fn a_single_click_on_an_enemy_icon_leaves_the_camera_alone() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let _icon = an_enemy_icon_with_a_cursor_over_it(&mut scene);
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
    assert!(
        !scene.camera().is_flying(),
        "одинарный клик по значку врага камеру не ведёт -- `sub_4654A0` отвечает только на код 8"
    );
}

/// ≙ `sub_4654A0` → `sub_56E030`: двойной клик по значку врага -- плавный полёт
/// камеры к врагу. Пара по правилам CMouse (`sub_4AD130` case 12): в пределах окна времени
/// и допуска 2 px, детект на ВТОРОМ нажатии.
///
/// ⛔ Мутационный гейт: если реализация вообще перестанет различать двойной клик, обе
/// половины дадут «камеры нет» -- и эта проверка покраснеет вместе с соседней.
#[test]
fn a_double_click_on_an_enemy_icon_brings_the_camera_to_it() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let icon = an_enemy_icon_with_a_cursor_over_it(&mut scene);
    let police = icon.body;
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for _ in 0..2 {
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
    }
    let destination = scene
        .camera()
        .flight_destination()
        .expect("двойной клик по значку врага обязан запустить полёт камеры")
        .position;
    // Пункт назначения -- ГЛАЗ камеры: он обязан стоять ровно на FOCUS_DISTANCE от точки
    // наведения ([`Camera::focus_on`]: `position = target - direction * FOCUS_DISTANCE`).
    // Тикать полёт нельзя: значок врага висит у правой кромки, краевой скролл первого же
    // кадра унесёт камеру и сравнение развалится.
    let aimed = glam::Vec3::from_array(crate::logic::camera_take::EntityTake::focus_point(
        scene.body(police).position,
    ));
    let gap = destination.distance(aimed);
    assert!(
        (gap - crate::level::camera::Camera::FOCUS_DISTANCE).abs() < 0.5,
        "камера обязана навестись на врага: глаз в {destination:?}, точка наведения {aimed:?},              между ними {gap}"
    );
}

/// Окно двойного клика конечно ≙ `GetDoubleClickTime()` (ctor `sub_4ACF00` →
/// CMouse+0x68): второй клик ЗА ПРЕДЕЛАМИ окна -- это два одинарных, и значок врага на них
/// не отвечает вовсе.
#[test]
fn two_clicks_far_apart_in_time_are_not_a_double_click() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let _icon = an_enemy_icon_with_a_cursor_over_it(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for elapsed in [0.0_f32, 1.0] {
        scene.set_clock_seconds(elapsed);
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
    }
    assert!(
        !scene.camera().is_flying(),
        "секунда между кликами -- не двойной клик; камера стоит"
    );
}

/// M11-fix, audit `docs/audit/m6-combat.md` F1: the equipment summand of a resistance actually
/// reaches a live body.
///
/// Every number asserted here is read off the SHIPPED TABLES by hand, not produced by the code
/// under test. `science` at phase 0 spawns `oilrill`
/// (`Scripts/Spawn/science.txt`: `oilrill ... (+ antishocker thermoregulator thermoregulator
/// thermoregulator metabolism_accelerator ir_filter)` in the `implants` column), whose
/// `people.txt` row reads `flame_res 10  electric_res 50  shock_res 25`, and whose implants are
/// priced by `equipment.txt` at `antishocker shock 45` and `thermoregulator flame 45`:
///
/// | axis | base | worn | expected |
/// |---|---|---|---|
/// | shock | 25 | one `antishocker`, `+45` | `70` |
/// | flame | 10 | three `thermoregulator`s, `+135` | `145` |
/// | electric | 50 | nothing of that flavour | `50` |
///
/// The three axes are asserted separately and only two of them move, so a port that added the
/// bonus to the wrong field, or to all three, fails on the electric row. `145` is also past
/// `100`, i.e. past the point where `damage::resisted` (which deliberately has no clamp) turns
/// a flame hit into healing -- the behaviour `implants`'s module doc exists for, previously
/// unreachable in a running game.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты science), выведен из дефолтных прогонов; запускать явно --ignored"]
fn worn_implants_are_added_to_the_base_resistances_a_live_body_fights_with() {
    let Some(scene) = real_level("science") else {
        return;
    };
    let (_, body) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "oilrill")
        .expect("`science` spawns `oilrill` at phase 0 -- Scripts/Spawn/science.txt");
    assert_eq!(
        body.resistances.shock, 70,
        "shock: people.txt 25 + one antishocker 45"
    );
    assert_eq!(
        body.resistances.flame, 145,
        "flame: people.txt 10 + three thermoregulators, 45 each"
    );
    assert_eq!(
        body.resistances.electric, 50,
        "electric: people.txt 50 and NOTHING worn of that flavour -- a bonus landing here \
             would mean the effect type is being ignored"
    );
}

/// The same level's own two controls for the test above, both read off the shipped tables:
///
/// * `chingiz` -- `implants` cell `-`, `people.txt` row `shock 80  electric 20  flame 80`. A
///   body wearing nothing must read its row EXACTLY, so a bonus added unconditionally (or a
///   base silently replaced by the bonus) is caught here, on three different non-zero numbers.
/// * `police` -- `implants` cell `(+ strength_amplifier accuracy_implant ir_filter
///   metabolism_accelerator)`, all four of them `status always` in `equipment.txt` but none of
///   a RESISTED flavour (`strength`, `accuracy`, `sight`, `health`), against a `people.txt` row
///   of all zeroes. This is the effect-type routing gate: an implementation that summed every
///   worn `always` effect into the resistances would give this body `+7` sight and `+6` health
///   worth of resistance and fail.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты science), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_body_wearing_nothing_of_a_resisted_flavour_keeps_exactly_its_table_resistances() {
    let Some(scene) = real_level("science") else {
        return;
    };
    let triple = |name: &str| {
        let (_, body) = scene
            .bodies()
            .find(|(_, placement)| placement.sys_name == name)
            .unwrap_or_else(|| panic!("`science` spawns `{name}` -- Scripts/Spawn/science.txt"));
        (
            body.resistances.shock,
            body.resistances.electric,
            body.resistances.flame,
        )
    };
    assert_eq!(
        triple("chingiz"),
        (80, 20, 80),
        "chingiz wears nothing: its people.txt row must arrive untouched"
    );
    assert_eq!(
        triple("police"),
        (0, 0, 0),
        "police wears four `always` implants, none of a resisted flavour"
    );
}

/// M11-fix, audit `docs/audit/m4-characters.md` F6: a vehicle's own `hit_effect` survives the
/// `tech.txt` -> [`crate::logic::items::WeaponInfo`] synthesis that cannot carry it.
///
/// `science` spawns `cyber_spider_small` at phase 0, and its `tech.txt` row's `hit_effect` cell
/// reads `hit_shock_explosion` (read off the shipped table, not off the port). The person
/// control matters as much: a `people.txt` body must carry NOTHING here, because its hit effect
/// is authored on the cartridge and looked up live -- a port that filled this field for
/// everybody would give every human shot a vehicle's explosion.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты science), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_vehicles_own_hit_effect_survives_into_the_running_scene() {
    let Some(scene) = real_level("science") else {
        return;
    };
    let (_, spider) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "cyber_spider_small")
        .expect("`science` spawns `cyber_spider_small` at phase 0");
    assert_eq!(spider.tech_hit_effect, "hit_shock_explosion");
    let (_, person) = scene
        .bodies()
        .find(|(_, placement)| !placement.is_vehicle)
        .expect("`science` spawns people too");
    assert!(
        person.tech_hit_effect.is_empty(),
        "{} is a person and must carry no tech-row hit effect, got {:?}",
        person.sys_name,
        person.tech_hit_effect
    );
}

/// The class a body gets is decided by shipped data and reaches the AI through `sense`. Held
/// against the bodies on the SAME level that are not assault, so a `sense` that answered `true`
/// for everybody would fail here.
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

/// ...and the level the ALARMIST half is checked on: `cityhall` carries three `alarm` rows and
/// `china_town` none.
const ALARMIST_LEVEL: &str = "cityhall";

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

/// интеграционная: рекламный бот ИДЁТ К МИРНОМУ ЧЕЛОВЕКУ. Один a_bot,
/// один видимый человек рядом (прочие тела далеко): машина `sub_59A520` обязана взять его
/// целью (маска вида `5B4CB0`, D6) и ПРОЙТИ кадры сближения — позиция бота меняется.
/// Техника/враг фильтром отсекаются (D6: `a_bot_chases_any_visible_human_and_never_a_vehicle`).
#[test]
fn an_advertising_bot_walks_after_a_peaceful_human() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let bot = bots_of(&scene)
        .into_iter()
        .find(|&bot| {
            matches!(
                scene.body(bot).behaviour,
                ai_table::Behaviour::AdvertisingBot
            )
        })
        .expect("china_town seats advertising bots");
    // Одинокий человек вплотную к боту: соседние клетки заняты только ими двумя.
    let passerby = scene
        .body_numbers()
        .find(|&n| {
            n != bot
                && scene.body(n).health.is_some()
                && scene
                    .entities
                    .entry(n)
                    .map(|e| e.word().kind() == registry::KIND_PEOPLE)
                    .unwrap_or(false)
        })
        .expect("china_town seats a peaceful human");
    scene.debug_teleport_body_beside(passerby, bot);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    scene.debug_pin_combat_mode(Some(true));
    // Каждый кандидат фильтра — ЧЕЛОВЕК (маска вида `sub_5B4CB0`); техника/враг-не-человек
    // в списке не появляется, кому бы ни была враждебна подкоманда бота.
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(targets.contains(&passerby), "видимый человек — кандидат");
    assert!(
        targets.iter().all(|&t| {
            scene
                .entities
                .entry(t)
                .map(|e| e.word().kind() == registry::KIND_PEOPLE)
                .unwrap_or(false)
        }),
        "в кандидатах только люди: {targets:?}"
    );
    let before = scene.body(bot).position;
    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Civilian.code()).expect("a side code fits"));
    let mut walked = false;
    'turns: for _ in 0..3 {
        scene.body_mut(bot).current_mp = Some(500);
        side.begin_turn();
        let mut frames = 0;
        loop {
            let ticked = AiWorld::in_combat(&scene)
                .then(|| side.tick(&mut scene))
                .expect("the gate was just forced open");
            scene.tick(frame, &mut ctx);
            frames += 1;
            if scene.body(bot).position != before {
                walked = true;
                break 'turns;
            }
            if ticked.done {
                break;
            }
            assert!(frames < 24000, "the side never played out");
        }
    }
    assert!(
        walked,
        "рекламный бот не двинулся к мирному человеку за три хода — машина `sub_59A520` \
             не связана с фильтром `sub_5B4CB0`"
    );
}

/// Гранатная половина гейта годности позиции `sub_5B6130`: граната в руках мерит позицию
/// дальностью броска (`dist <= max(strength/3.3 - 1, 1)`), а не дальностью ствола.
#[test]
fn a_grenade_in_hands_measures_position_by_throw_reach() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Граната — в руки вместо ствола: гейт обязан пойти по классу 4 (`sub_4FB390 == 4`).
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(assault).inventory.slot_count())
        .start;
    scene
        .body_mut(assault)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(assault).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(assault), &other)
    };
    // Бросок силой 42 -> `42/3.3 - 1.0 = 11.7`: изнутри позиция годна, издалека — нет.
    assert!(
        suitable(&scene, 5.2),
        "внутри дальности броска позиция годна"
    );
    assert!(
        !suitable(&scene, 30.0),
        "за дальностью броска позиция негодна — гранатомётчик переходит ближе"
    );
}

/// хвост: ствольные половины K2/K3 гейта `sub_5B6130`. Заряженный ствол
/// (`amc4` + `standart_shell`: damage_falloff = 0 → K2 молчит, как у движка на
/// поставленных данных) мерит позицию ТОЧНОСТЬЮ (`sub_527930` против `ai[+420]` = 70):
/// вблизи конус мал и шанс ≥ 70 — годна; издалека формула дальности давит шанс — негодна.
/// Прежняя «половина дальности» с `range = 0` у amc4 отвечала бы «никогда не годна».
#[test]
fn a_loaded_gun_measures_position_by_accuracy() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(assault).inventory.slot_count())
        .start;
    scene.body_mut(assault).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(30),
        },
    );
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(assault).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(assault), &other)
    };
    // unit = 50 у h_house-полиции; поднимем канал точности до 80 (бонус +30):
    // максимум формулы 1.2*80 = 96 > 70 — порог K3 достижим вблизи.
    scene.body_mut(assault).accuracy_bonus += 30;
    assert!(suitable(&scene, 2.0), "вблизи конус мал — позиция годна");
    assert!(
        !suitable(&scene, 60.0),
        "издалека шанс попадания ниже ai_min_accuracy — негодна"
    );
}

/// (d): K3-гейт `sub_5B6130` на ЖИВЫХ данных не выбивает гвардию из «стоит и
/// стреляет». Реальная строка people.txt (`police`; accuracy 60 в базовой таблице, 50 в
/// kdr-оверлее — [ДАН]) с настоящим стволом и патроном (`penta6` +
/// `standart_police_shell`, [ДАН] weapons.txt/ammunition.txt: max_scatter 10°,
/// falloff_level 7) проходит порог 70 (`ai[+420]`, [ДИЗ 0x005195D9
/// `mov dword ptr [ebx+0x1a4], 0x46]`) на боевой дистанции: зона смешения конуса держит
/// шанс ~92 на двух юнитах и ~79 на 2.5. Дальше формула дальности честно валит шанс ниже
/// 70 — гейт отвечает «подойди», и это его контракт (тот же ответ даёт движок на тех же
/// данных), а не строгость порта: ослаблять нечего.
#[test]
fn a_real_guard_row_passes_the_accuracy_threshold_at_combat_range() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (guard, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Строка людей не трогается (accuracy 60 живой `police`), в руки — живой ствол
    // h_house-полиции с живым патроном; поведение значения не имеет: вопрос задает
    // `ai_position_suitable`, а не класс узла.
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(guard).inventory.slot_count())
        .start;
    scene.body_mut(guard).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "penta6".to_owned(),
            ammo: Some("standart_police_shell".to_owned()),
            rounds: Some(30),
        },
    );
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(guard).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(guard), &other)
    };
    assert!(
        suitable(&scene, 2.0),
        "гвардия people.txt (accuracy 50 в kdr-оверлее) на дистанции 2 проходит порог 70 -- \
             K3 не должен выгонять её с поста"
    );
    assert!(
        suitable(&scene, 2.5),
        "зона смешения конуса держит шанс выше 70 и на 2.5 юнитах"
    );
    assert!(
        !suitable(&scene, 60.0),
        "за зоной конуса формула дальности валит шанс ниже ai_min_accuracy -- \
             гейт отвечает «подойди»"
    );
}

/// хвост: «пустой магазин → 0» (`sub_538050(в_руках) == 0 → return false`) —
/// ствол в руках без патронного ряда делает позицию негодной на любой дистанции.
#[test]
fn an_empty_magazine_makes_the_position_unsuitable() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // seat_assault_grenadier сажает ствол с rounds, но без патронного ряда — ровно
    // «нет cartridge» у движка.
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(assault).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(assault), &other)
    };
    assert!(
        !suitable(&scene, 2.0),
        "пустой магазин: return false независимо от дистанции"
    );
}

/// A shipped `a_bot`/`t_bot`/`r_bot`/`bus`/`alarmist` row must reach the AI as ITS OWN class.
///
/// This is the check the whole task turns on: before P1-14 every one of these came through as
/// `CivilianBehaviour::Still`, and no unit test of any machine could see it. Held against the
/// bodies on the SAME level that are none of the five, so a `sense` that answered the same
/// thing for everybody would fail here.
#[test]
fn shipped_bot_bus_and_alarmist_rows_reach_the_ai_as_their_own_classes() {
    let Some(scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let mut seen = std::collections::BTreeMap::<&'static str, usize>::new();
    for body in scene.body_numbers() {
        let row = scene.body(body).behaviour.clone();
        let expected = match row {
            ai_table::Behaviour::AdvertisingBot => Some(ai_turn::CivilianBehaviour::Bot {
                kind: ai_bot::BotKind::Advertising,
            }),
            ai_table::Behaviour::TradingBot => Some(ai_turn::CivilianBehaviour::Bot {
                kind: ai_bot::BotKind::Trading,
            }),
            ai_table::Behaviour::RepairBot => Some(ai_turn::CivilianBehaviour::Bot {
                kind: ai_bot::BotKind::Repair,
            }),
            ai_table::Behaviour::Bus(_) => Some(ai_turn::CivilianBehaviour::Bus),
            ai_table::Behaviour::Alarmist => Some(ai_turn::CivilianBehaviour::Alarmist),
            _ => None,
        };
        let got = AiWorld::sense(&scene, body).civilian;
        if let Some(expected) = expected {
            assert_eq!(got, Some(expected), "body {body} ({row:?})");
            let name = match expected {
                ai_turn::CivilianBehaviour::Bot { kind } => kind.log_prefix(),
                ai_turn::CivilianBehaviour::Bus => "bus",
                _ => "alarmist",
            };
            *seen.entry(name).or_default() += 1;
        } else {
            assert_ne!(
                got,
                Some(ai_turn::CivilianBehaviour::Alarmist),
                "body {body} ({row:?}) is not an alarmist row"
            );
            assert!(
                !matches!(got, Some(ai_turn::CivilianBehaviour::Bot { .. })),
                "body {body} ({row:?}) is not a bot row"
            );
        }
    }
    assert!(
        seen.get("|ABOT|").copied().unwrap_or(0) > 0
            && seen.get("|TBOT|").copied().unwrap_or(0) > 0,
        "{CIVIL_LEVEL} must carry these rows, or this test measures nothing: {seen:?}"
    );
    assert_eq!(
        seen.get("bus").copied().unwrap_or(0),
        0,
        "every `bus(...)` row in the corpus has an EMPTY phase cell -- a level load placing one \
             would mean the scripted-spawn selector leaked back into the loader: {seen:?}"
    );
}

/// `sub_59C6C0`'s only act, on a real body: the forced-shock byte, and what `panic.txt` makes
/// of it. An alarmist that reached `PanicState::Normal` would mean the write never landed.
#[test]
fn a_shipped_alarmist_forces_itself_into_shock() {
    let Some(mut scene) = real_level(ALARMIST_LEVEL) else {
        return;
    };
    let Some(body) = scene
        .body_numbers()
        .find(|&body| matches!(scene.body(body).behaviour, ai_table::Behaviour::Alarmist))
    else {
        panic!("{ALARMIST_LEVEL} must carry an alarmist row");
    };
    assert_eq!(
        scene.body(body).panic.state(),
        panic::PanicState::Normal,
        "nothing has forced it yet"
    );
    AiWorld::force_shock(&mut scene, body);
    assert_eq!(
        scene.body(body).panic.state(),
        panic::PanicState::Shock,
        "`sub_5834E0`'s first branch: the flag answers shock without a roll"
    );
    assert_eq!(
        AiWorld::sense(&scene, body).mood,
        ai_turn::Mood::Frozen,
        "...and the turn sees it"
    );
}

/// Оценка паники начала хода пишет СТРОКУ В ЛОГ и не трогает экраны.
///
/// `sub_550B40` строит «<имя> <сообщение>» по ключам `aiu_shock_panic` / `aiu_usual_panic` /
/// `aiu_berserk_panic` (`str_res.txt`: «%s в шоке» / «%s в панике» / «%s в ярости») и кладёт
/// её в ленту сообщений — никакого экрана этот путь не открывает, а в поставке КДР
/// `PanicScreen.txt` и вовсе отсутствует (слово владельца 2026-09-09: «просто в игровом
/// логе справа внизу пишется»). Оценку вызывает только начало хода узла (`sub_5AD060`);
/// прежняя портовая дверь «по попаданию» снята тем же решением.
#[test]
fn a_panic_evaluation_writes_the_log_line_and_never_a_screen() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert!(
        !scene.panic_table.is_empty(),
        "panic.txt must load, or every roll is a no-op"
    );
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team == squad::PLAYER_TEAM && scene.body(body).morale.is_some()
    }) else {
        panic!("h_house must carry a player body with morale");
    };
    // Обе половины теста ДЕТЕРМИНИРОВАНЫ шипнутой таблицей: строка `morale 0` не содержит
    // `normal` вовсе (100% поведение), строка `morale 60` — ровно `normal` (100%).
    scene.body_mut(body).morale = Some(0);
    let name = scene.body(body).display_name.clone();
    let state = AiWorld::refresh_panic(&mut scene, body)
        .expect("мораль и таблица есть — оценка обязана состояться");
    assert!(
        crate::logic::panic::PanicPlayer::has_behaviour(state),
        "строка `morale 0` шипнутой panic.txt не содержит `normal` вовсе, выпало {state:?}"
    );
    assert_eq!(
        scene.body(body).panic.state(),
        state,
        "оценка обязана лечь в селектор тела"
    );
    let key = match state {
        crate::logic::panic::PanicState::Shock => crate::logic::panic::LOG_KEY_SHOCK,
        crate::logic::panic::PanicState::Panic => crate::logic::panic::LOG_KEY_PANIC,
        crate::logic::panic::PanicState::Berserk => crate::logic::panic::LOG_KEY_BERSERK,
        crate::logic::panic::PanicState::Normal => unreachable!("has_behaviour отсеял"),
    };
    let want = crate::logic::str_res::format1(scene.strings.get(key), &name);
    assert!(
        scene.messages.contains(&want),
        "строка не дошла до ленты сообщений: {:?}",
        scene.messages
    );
    assert_eq!(
        scene.screens.current(),
        crate::logic::screens::GameScreenState::None,
        "экрана паники не существует — путь пишет только строку"
    );

    // Вторая сторона границы: `normal` поведения не имеет — сообщений не бывает вовсе.
    // Селектор сбрасывается руками: «липкость» паники иначе переиграла бы бросок.
    scene.body_mut(body).panic = crate::logic::panic::PanicSelector::new();
    scene.body_mut(body).morale = Some(60);
    let before = scene.messages.len();
    for _ in 0..20 {
        let state = AiWorld::refresh_panic(&mut scene, body).expect("оценка обязана идти");
        assert_eq!(state, crate::logic::panic::PanicState::Normal);
    }
    assert_eq!(
        scene.messages.len(),
        before,
        "`normal` не пишет строк в лог"
    );
    assert_eq!(
        scene.screens.current(),
        crate::logic::screens::GameScreenState::None
    );
}

/// Строка паники пишется и про ЧУЖОЕ тело — у `sub_550B40` гейта «своё/чужое»
/// нет, сообщение строится по имени бойца любой стороны. Экрана по-прежнему никакого.
#[test]
fn a_panicking_enemy_writes_the_log_line_too() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team != squad::PLAYER_TEAM && scene.body(body).morale.is_some()
    }) else {
        eprintln!("skip: h_house carries no non-player body with morale");
        return;
    };
    scene.body_mut(body).morale = Some(0);
    let name = scene.body(body).display_name.clone();
    let mut wrote = false;
    for _ in 0..1000 {
        let Some(_state) = AiWorld::refresh_panic(&mut scene, body) else {
            panic!("оценка обязана состояться");
        };
        wrote |= scene
            .messages
            .iter()
            .any(|line| line.contains(&name) && line.as_str() != name);
        assert_eq!(
            scene.screens.current(),
            crate::logic::screens::GameScreenState::None
        );
    }
    assert!(
        wrote,
        "за 1000 оценок чужое тело обязано было попасть в лог со строкой паники"
    );
}

/// цель-«остров» — волна ни разу в неё не упёрлась ⇒ `bot_approach_cell` отвечает
/// `None`, и это гейт «к цели нельзя подойти» (`sub_55CC20`, строка `0x6956B0`), а не паника.
/// Остров честный для движка: закрытая дверь пишет в рёбра `100` тем же манером
/// (`sub_437170`, [`crate::logic::hex::SealedGrid::door_edges_mut`] — тот доступ и для этого).
#[test]
fn an_unreachable_target_yields_no_approach_cell() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let bot = bots_of(&scene)
        .first()
        .copied()
        .expect("{CIVIL_LEVEL} must carry bot rows");
    let target = scene
        .body_numbers()
        .find(|&other| other != bot)
        .expect("a second body");
    let target_hex = scene.body(target).hex;

    // Замуровать цель: её исходящие рёбра и все встречные — по 100.
    {
        let sealed = scene.sealed_grid.as_mut().expect("{CIVIL_LEVEL} grid");
        let grid = sealed.door_edges_mut();
        let (tx, ty) = grid.coords(target_hex).expect("hex of a placed body");
        grid.hexes[target_hex].costs = [100; crate::logic::grid::EDGES];
        for dir in 0..crate::logic::grid::EDGES {
            if let Some(neighbour) = grid.neighbour(tx, ty, dir) {
                grid.hexes[neighbour].costs[(dir + 3) % crate::logic::grid::EDGES] = 100;
            }
        }
    }

    assert_eq!(
        AiWorld::bot_approach_cell(&mut scene, bot, target),
        None,
        "волна до цели не дошла — подходной клетки нет"
    );
}

/// The trigger seam is one-shot: `take_pursuit_trigger` hands A CELL over and clears the flag,
/// so one shot cannot restart the same chase on every later turn.
///
/// хвост: ячейка больше не сама клетка триггера, а случайная достижимая из диска
/// (`sub_5B47D0`/`sub_5B54F0`/`sub_5B54A0`) — поэтому здесь закреплены свойство
/// одноразовости и принадлежность диску, а не конкретный номер клетки.
#[test]
fn a_pursuit_trigger_is_consumed_exactly_once() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    scene.body_mut(1).shot_at_from = Some(31);
    scene.body_mut(1).reported_enemy_at = Some(77);

    let first = AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt);
    assert!(first.is_some(), "the trigger owns a cell to hand over");
    assert_eq!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt),
        None,
        "the flag is cleared on the way out (`*(this+68) = 0`)"
    );
    // The other trigger is a DIFFERENT field and must survive the first one being taken.
    assert!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported).is_some()
    );
    assert_eq!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported),
        None
    );
}

/// хвост: рассыпка триггера — `sub_5A5230`/`sub_5A5000` идут не в клетку
/// стрелка/доклада, а в случайную ДОСТИЖИМУЮ клетку диска радиуса 3/1 вокруг неё
/// (`sub_5B47D0` → `sub_5B54F0` → `sub_5B54A0`). Закреплено: ответ всегда лежит в
/// диске своего радиуса вокруг клетки триггера, при обоих триггерах и на реальном
/// уровне; пустой/недостижимый диск деградирует к самой клетке (документированное
/// расхождение с `{0, 0}` оригинала).
#[test]
fn a_pursuit_trigger_scatters_over_its_disc_around_the_trigger_cell() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    let Some(sealed) = scene.sealed_grid.as_ref() else {
        return;
    };
    // Клетки 31 и 77 существуют на уровне и различны; вторая — подальше первой.
    let (Some((ax, ay)), Some((bx, by))) = (sealed.coords(31), sealed.coords(77)) else {
        panic!("the fixed trigger cells must resolve on the level grid");
    };
    drop(sealed);
    // Диск-тест — тот же предикат допуска `sub_5B47D0`, `(int)sqrt(d2) <= r`.
    let in_disc = |xy: Option<(usize, usize)>, cx: (usize, usize), radius: i32| {
        let Some((x, y)) = xy else {
            return false;
        };
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded"
        )]
        let (dx, dy) = (cx.0 as i32 - x as i32, cx.1 as i32 - y as i32);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own `(int)sqrtf(d2) <= r` admission test"
        )]
        let reach = ((dx * dx + dy * dy) as f32).sqrt() as i32;
        reach <= radius
    };

    for which in [
        ai_node::PursuitTrigger::ShotAt,
        ai_node::PursuitTrigger::Reported,
    ] {
        scene.body_mut(1).shot_at_from = Some(31);
        scene.body_mut(1).reported_enemy_at = Some(77);
        let (cell, radius, centre) = match which {
            ai_node::PursuitTrigger::ShotAt => (31, ai_node::PURSUIT_SCATTER_SHOT_AT, (ax, ay)),
            ai_node::PursuitTrigger::Reported => (77, ai_node::PURSUIT_SCATTER_REPORTED, (bx, by)),
        };
        let drawn = AiWorld::take_pursuit_trigger(&mut scene, 1, which)
            .unwrap_or_else(|| panic!("{which:?} must hand a cell over"));
        let xy = scene
            .sealed_grid
            .as_ref()
            .and_then(|sealed| sealed.coords(drawn));
        assert!(
            in_disc(xy, centre, radius),
            "{which:?}: drawn cell {drawn} escaped the radius-{radius} disc around {cell}"
        );
    }
}

/// хвост: assault-половина события 3 (`sub_5A4650`) — репортёр доклада умер,
/// его доклад снят целиком (`+48 = 0`): «сообщили» больше не открывает погоню.
/// Смерть живого НЕ репортёра и доклад без репортёра поле не трогают.
#[test]
fn a_dead_reporter_takes_his_report_back() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    scene.body_mut(1).reported_enemy_at = Some(31);
    scene.body_mut(1).reported_enemy_reporter = Some(2);
    scene.body_mut(2).reported_enemy_at = Some(77);
    scene.body_mut(2).reported_enemy_reporter = Some(3);

    // Репортёр тела 1 (тело 2) умирает — доклад тела 1 снят, доклад тела 2 (его принёс
    // живой 3) не тронут.
    scene.body_mut(2).health = Some(health::Health {
        current: 0,
        max: 100,
    });
    AiWorld::forget_dead_report(&mut scene, 1);
    assert_eq!(scene.body(1).reported_enemy_at, None, "`+48 = 0` у движка");
    assert_eq!(scene.body(1).reported_enemy_reporter, None);
    assert_eq!(scene.body(2).reported_enemy_at, Some(77));

    // Тело без доклада — вопрос безопасен.
    AiWorld::forget_dead_report(&mut scene, 2);
    assert_eq!(scene.body(2).reported_enemy_at, Some(77));
}

/// хвост: осанка штурмовика по ЗДОРОВЬЮ (`sub_5A5B10`, `[ДИЗ 0x5A627F]`) —
/// доля здоровья `sub_510BE0` против 0.6: сидящий здоровый встаёт, стоящий раненый
/// садится (по данным species — `can_crouch`; в скафандре не приседают). Ровно 0.6 —
/// уже здоров (`comiss` + `jbe` читаются как `>=`).
#[test]
fn the_assault_stance_follows_health() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    scene.body_mut(1).stance = movepoints::Stance::Crouch;
    scene.body_mut(1).health = Some(health::Health {
        current: 100,
        max: 100,
    });
    assert!(
        AiWorld::stance_by_health(&mut scene, 1),
        "здоровый сидящий встаёт (sub_5B6D80)"
    );
    assert_eq!(scene.body(1).stance, movepoints::Stance::SimpleStand);

    scene.body_mut(1).health = Some(health::Health {
        current: 59,
        max: 100,
    });
    let can_crouch = scene.body(1).can_crouch();
    let changed = AiWorld::stance_by_health(&mut scene, 1);
    if can_crouch {
        assert!(changed, "раненый стоящий садится (sub_5B6D30)");
        assert_eq!(scene.body(1).stance, movepoints::Stance::Crouch);
    } else {
        assert!(!changed, "виду присед недоступен — отказ цены");
    }

    // Ровно 0.6 — здоров: стоящее тело не меняется (`changed = false`).
    scene.body_mut(1).health = Some(health::Health {
        current: 60,
        max: 100,
    });
    if scene.body(1).stance == movepoints::Stance::SimpleStand {
        assert!(!AiWorld::stance_by_health(&mut scene, 1));
    }
}

/// One crossing bills exactly ONE point, however far past the threshold the tick swung --
/// `sub_5BCBC0` step 5 is an `if`, not a loop.
#[test]
fn one_threshold_crossing_bills_exactly_one_point() {
    let mut rotation = billing_fixture(4, true);
    // Two thresholds' worth of swing in a single tick.
    assert_eq!(rotation.bill(std::f32::consts::FRAC_PI_2, false), 1);
    assert_eq!(rotation.mp_reserve, 3);
    assert_eq!(
        rotation.billing_mark,
        std::f32::consts::FRAC_PI_2,
        "the mark moves to where the body actually is, not to mark + threshold"
    );
}

/// ...and the excess is not lost: the landing tick flushes the rest of the reserve, so even a
/// turn that completes in ONE coarse tick costs the full `turn_cost`.
///
/// This is the exact claim the previous audit session got backwards ("a big jump loses the
/// excess for free"), which is why it has a test of its own.
#[test]
fn a_single_coarse_tick_still_bills_the_whole_reserve() {
    let mut rotation = billing_fixture(4, true);
    assert_eq!(rotation.bill(std::f32::consts::PI, true), 4);
    assert_eq!(rotation.mp_reserve, 0);
}

/// A body that turns without a `unit_inv.txt` has no threshold to cross, and is billed nothing
/// rather than billed an invented price.
#[test]
fn a_rotation_without_a_threshold_is_free() {
    let mut rotation = billing_fixture(4, true);
    rotation.billing_threshold = 0.0;
    assert_eq!(rotation.bill(std::f32::consts::PI, true), 0);
}

#[test]
fn the_health_cheat_counts_only_living_squad_bodies_with_a_pool() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    assert_eq!(
        scene.debug_cheat_squad_health(CHEAT_HP),
        scene
            .body_numbers()
            .filter(|&number| {
                scene.try_body(number).is_some_and(|body| {
                    body.team == squad::PLAYER_TEAM
                        && !body.is_gone()
                        && body.health.is_some_and(|health| !health.is_dead())
                })
            })
            .count(),
        "задеты только живые бойцы отряда с пулом здоровья"
    );
}

#[test]
fn the_cheat_keys_are_dead_while_a_screen_is_open() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    let fighter = squad_body(&scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.debug_set_body_health(fighter, 3);
    let health_before = scene.body(fighter).health;
    let mp_before = scene.body(fighter).current_mp;

    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(
        scene.screens.current().screen_name(),
        Some("InventoryScreen"),
        "инвентарь открыт"
    );
    for code in [KeyCode::KeyQ, KeyCode::KeyA, KeyCode::KeyO, KeyCode::KeyD] {
        scene.on_event(key_event(code, true), &mut ctx);
    }
    assert!(
        scene.god_teams.is_empty(),
        "под открытым экраном Q не взводит бога"
    );
    assert_eq!(scene.body(fighter).health, health_before, "A не дошла");
    assert_eq!(scene.body(fighter).current_mp, mp_before, "O не дошла");

    // Первый Esc закрывает экран, и только после этого мир слышит читы.
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.screens.current().screen_name(), None);
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(scene.god_teams.contains(squad::PLAYER_TEAM));
}

#[test]
fn the_cheat_keys_are_dead_while_the_journal_is_open() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    let fighter = squad_body(&scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.debug_set_body_health(fighter, 3);
    let health_before = scene.body(fighter).health;
    let mp_before = scene.body(fighter).current_mp;

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(
        scene.screens.current().screen_name(),
        Some("JournalScreen"),
        "журнал открыт"
    );
    for code in [KeyCode::KeyQ, KeyCode::KeyA, KeyCode::KeyO, KeyCode::KeyD] {
        scene.on_event(key_event(code, true), &mut ctx);
    }
    assert!(scene.god_teams.is_empty(), "под журналом Q не взводит бога");
    assert_eq!(scene.body(fighter).health, health_before, "A не дошла");
    assert_eq!(scene.body(fighter).current_mp, mp_before, "O не дошла");

    // Esc закрывает журнал, и только после этого мир слышит читы.
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.screens.current().screen_name(), None);
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(scene.god_teams.contains(squad::PLAYER_TEAM));
}

/// Шаг 7, СПАВН-половина: «трамвай едет сам» — это ДАННЫЕ, не код:
/// `Scripts/acts/_bus_turn.act` на `on_start_turn` ведёт `bus_turn_counter`, и его
/// `spawnz(city_bus_02)`/`spawnz(city_bus_02_2)` ставят трамвай на первый ход игрока
/// Проверяется shipped-акт
/// целиком — рантайм живой, `PolRuntime::load`.
///
/// ⚠️ **Половина disappearance здесь НЕ проверяется и почему.** `disappear(city_bus_02)` на
/// `counter = 2` встаёт в хвост очереди актов ЗА вступительной сценой карты и в headless
/// прогоне не исполняется: очередь стоит на реплике `say(job, job_join_call_start)`, которая
/// без окна и ввода не завершается вовсе (24000 кадров — ноль продвижения). Это дефект
/// ДРУГОЙ подсистемы (исполнение `say`-очереди без ввода), он записан в
/// `KNOWN_DIVERGENCES.md` и чинится не этой задачей. Сам механизм `disappear` тел
/// проверен рядом (`a_disappearing_carrier_puts_its_passengers_back_on_the_map`).
#[test]
fn the_china_town_tram_act_spawns_the_buses_on_the_first_player_turn() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    let assets = Rc::new(Assets::new(base));
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::load(&assets));
    pin_level_rng("china_town");
    let mut scene =
        GameScene::load(Rc::clone(&assets), "china_town").expect("china_town must load");

    let trams = |scene: &GameScene| -> std::collections::BTreeSet<String> {
        scene
            .bodies()
            .filter(|(_, placement)| placement.sys_name.starts_with("city_bus"))
            .map(|(_, placement)| placement.sys_name.clone())
            .collect()
    };
    // Первый `on_start_turn` случился при загрузке; акты `spawnz` стоят в очереди —
    // прокачать её кадрами, прежде чем мерить мир.
    tick_china_town(&mut scene, 24);
    let before = trams(&scene);
    assert!(
        before.contains("city_bus_02") && before.contains("city_bus_02_2"),
        "первый on_start_turn обязан заспавнить пару трамваев: {before:?}"
    );

    // Пункт «в трамвай сесть не удалось»: скриптовый спавн у оригинала идёт БЕЗ
    // чтения колонки team — трамвай остаётся «ничьим» (байт 1), и маска курсора `0x0D`
    // (`[ДИЗ 0x573542]`) пускает к нему посадочный Shipment-курсор, хотя строка таблицы
    // несёт `team=enemy`.
    let tram = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "city_bus_02")
        .map(|(number, _)| number)
        .expect("трамвай на карте");
    assert_eq!(
        scene
            .entities
            .entry(tram)
            .map_or(0, |entry| entry.word().team()),
        registry::TEAM_CREATED,
        "скриптовая техника рождается «ничьей» — иначе маска 0x0D не пустит посадку"
    );
    // Селектор уже доказан своими тестами: `is_shipment` читает `placement.is_tech`
    // (`sub_517340`), сторона — только что проверена; пара {tech, 1} даёт Shipment.
    assert!(
        scene.body(tram).is_tech,
        "city_bus_02 — tech-строка (type=tech), без неё селектор не увидит машину"
    );
}
