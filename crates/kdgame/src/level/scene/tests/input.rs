//! Тесты сцены: курсор и клавиши.

use super::*;

/// HiDPI: логический холст — «физика ÷ целый масштаб». Числа замера владельца: окно
/// `2560×1600` на retina (фактор 2) обязано раскладывать HUD в `1280×800`, а фактор-1
/// поверхность `1600×1200` обязана остаться собой — 2K-монитор владельца не должен увидеть
/// ни одного нового пикселя. Нечётная физика округляется вниз, ноль не порождается.
#[test]
fn ui_canvas_divides_the_physical_frame_by_the_whole_scale() {
    assert_eq!(GameScene::ui_canvas((2560, 1600), 2), (1280, 800));
    assert_eq!(GameScene::ui_canvas((1600, 1200), 1), (1600, 1200));
    assert_eq!(GameScene::ui_canvas((1280, 720), 1), (1280, 720));
    // Нечётная физика: целочисленное деление, без паники и без нуля.
    assert_eq!(GameScene::ui_canvas((2559, 1599), 2), (1279, 799));
    // Масштаб 0/не-число не делит на ноль — зажим на 1.
    assert_eq!(GameScene::ui_canvas((1600, 1200), 0), (1600, 1200));
}

/// HiDPI: дробный фактор ОС превращается в ЦЕЛЫЙ множитель интерфейса округлением
/// (`1.5 → 2`), `1.0` не меняется, мусор (`NaN`/`0`) даёт безопасную единицу.
#[test]
fn whole_ui_scale_rounds_the_os_factor_to_a_whole_number() {
    use skin_ui::scene::GpuFrame;
    assert_eq!(GpuFrame::whole_ui_scale(1.0), 1);
    assert_eq!(GpuFrame::whole_ui_scale(1.5), 2);
    assert_eq!(GpuFrame::whole_ui_scale(2.0), 2);
    assert_eq!(GpuFrame::whole_ui_scale(0.0), 1);
    assert_eq!(GpuFrame::whole_ui_scale(f32::NAN), 1);
}

/// **Замер владельца: имя под курсором.** «Рисуется для любого персонажа, с которым можно
/// хоть как-то повзаимодействовать» — и это семь менеджеров из тринадцати
/// ([`CursorManager::writes_target_name`]).
///
/// Ведётся настоящим путём кадра: указатель ставится в спроецированную точку тела, кадр
/// собирается [`GameScene::interface_overlay`], а проверяется то, что в нём действительно
/// появились буквы ЗЕЛЁНОГО цвета рядом с курсором.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_name_of_the_body_under_the_cursor_is_drawn_beside_it() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.frame_size = (800, 600);
    let selected = scene.selected.expect("вход на карту выделяет бойца");
    // Не сам выделенный: наведение на СЕБЯ оригинал отдаёт `NullCursorMgr`
    // (`0x5733AE`: одинаковые `sub_59C750` -> менеджер не меняется), и имени там нет.
    let view_projection = scene.camera.view_projection_matrix(800.0 / 600.0);
    let target = scene
        .body_numbers()
        .filter(|index| *index != selected)
        .find_map(|index| {
            let placement = scene.body(index);
            if placement.display_name.is_empty() || placement.is_gone() {
                return None;
            }
            let point = Vec3::new(
                placement.position[0],
                placement.position[1],
                placement.position[2] + crate::level::banners::HEIGHT_METRES,
            );
            let (x, y) = crate::level::banners::project(&view_projection, point, 800, 600)?;
            Some((index, x, y))
        });
    let Some((target, x, y)) = target else {
        eprintln!("skip: на первом кадре h_house в кадре нет чужого тела");
        return;
    };

    scene.cursor_screen = Some((x, y));
    scene.cursor_pick_dirty = true;
    let frame = scene.interface_overlay(800, 600);
    let Some(Pick::Body { id, .. }) = scene.cursor_pick else {
        eprintln!("skip: луч не попал в тело {target} на ({x}, {y})");
        return;
    };
    let name = scene.body(id as usize).display_name.clone();
    assert!(
        scene.cursor_manager.writes_target_name(),
        "менеджер {:?} над телом обязан писать имя",
        scene.cursor_manager
    );
    assert_eq!(
        scene.cursor_hint_lines()[0],
        Some((name.clone(), crate::logic::cursors::HINT_TEXT)),
        "первая строка подсказки -- отображаемое имя цели, зелёным"
    );

    // ...и она ДЕЙСТВИТЕЛЬНО в кадре: буквы того самого цвета, на смещении `text_xy_1` своей
    // строки `Cursors.txt`, а не где придётся.
    use crate::level::ui;
    let green = ui::text_color(crate::logic::cursors::HINT_TEXT);
    let (dx, dy) = scene
        .cursor_table
        .for_kind(scene.cursor_kind())
        .expect("строка таблицы")
        .text_offsets[0];
    let (want_x, want_y) = (x as i32 + dx, y as i32 + dy);
    let glyphs: Vec<&ui::UiQuad> = frame
        .quads
        .iter()
        .filter(|quad| quad.blend == ui::UiBlend::Glyph && quad.color == green)
        .collect();
    assert!(
        !glyphs.is_empty(),
        "имени в кадре нет вовсе (менеджер {:?}, имя {name:?})",
        scene.cursor_manager
    );
    assert!(
        glyphs
            .iter()
            .any(|quad| (quad.dst[0] - want_x).abs() <= 4 && (quad.dst[1] - want_y).abs() <= 4),
        "буквы стоят не на смещении text_xy_1 ({want_x}, {want_y}): {:?}",
        glyphs
            .iter()
            .map(|q| (q.dst[0], q.dst[1]))
            .collect::<Vec<_>>()
    );
}

/// (замер владельца 2026-09-07: «курсор на врагах не рисуется как для
/// выстрела — приходилось жать Ctrl»): наведение на враждебное тело само даёт
/// `AttackCursorMgr` — ветка hostile (`sub_5767A0∘sub_576080`, отношение ПАРЫ) в
/// `sub_573360` стоит раньше сторон, а Ctrl (`sub_56D9D0`) лишь принудительно ведёт прицел
/// по не-врагу. `Cursors.txt` рисует для этого менеджера `canattackcursor` (kind 10 →
/// строка 3), и имя цели пишет `sub_56F360`.
///
/// Разговор с врагом — **зажать Alt** (adviser слот 1, `sub_56DCE0`): модификаторы
/// проверяются ДО классификации цели (`0x5733DE..0x57348E`), поэтому Alt над врагом даёт
/// разговорный `Use`. Отдельной клавиши-переключателя у оригинала нет
/// (`recon/annotations/kdgame-kdr129.jsonl`, заметка `sub_56A420`).
///
/// ⛔ **Мутация:** подавать `hostile` как «`side == TargetSide::Enemy`» (прежняя проводка
/// [`GameScene::cursor_target`]) — `squad::side_of` никогда не даёт `Enemy`, менеджер
/// остаётся `Use`, и первая половина краснеет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hostile_body_under_the_cursor_draws_the_attack_cursor_without_ctrl() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let player = scene
        .squad_body_indices()
        .next()
        .expect("h_house supplies exactly one player-team body");
    assert!(scene.debug_select(player), "the player body is selectable");
    // [ДАН] h_house сажает контролёров (`phase 0.1.2`), чей subteam `police` стоит в строке
    // `player` таблицы alignment.txt — враждебность есть БЕЗ скриптовых поправок.
    let hostile = scene
        .body_numbers()
        .find(|&number| number != player && scene.debug_hostile_between(player, number))
        .expect("h_house seats a body hostile to the player");

    scene.debug_set_cursor_body(Some(hostile));
    let (manager, kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(
        manager,
        CursorManager::Attack,
        "над врагом боевой курсор без всякого Ctrl"
    );
    assert_eq!(
        kind,
        Some(crate::logic::cursors::CursorKind::CanAttack),
        "и картинка — canattackcursor, а не обычная"
    );

    // Зажатый Alt возвращает разговорный курсор: модификатор сильнее классификации.
    scene.held_keys.alt = true;
    let (manager, kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Use, "Alt над врагом — разговор");
    assert_eq!(kind, Some(crate::logic::cursors::CursorKind::CanUse));
    scene.held_keys.alt = false;

    // ...а над СОБОЙ курсор гаснет (результат остаётся 0), как и прежде.
    scene.debug_set_cursor_body(Some(player));
    let (manager, _) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Null, "наведение на себя — Null");
}

/// CRITICAL FIX regression: picking must work at the scene's OWN starting camera pose
/// (`Camera::from_bounds`), not only after flying close enough by hand -- see
/// [`crate::logic::pick::MISS_DISTANCE`]'s own doc for the exact arithmetic this pins (an
/// earlier revision reused that `50.0` literal as the trace's own search cutoff too, and
/// `h_house`'s default camera framing already sits well past it). Drives
/// [`GameScene::update_cursor_pick`] directly (not through [`GameScene::on_event`]'s
/// `CursorPosition` handler) since the point under test is the pick's own math against a real
/// level and a real default camera, not the event plumbing -- that plumbing has its own
/// coverage in [`the_number_row_only_selects_squad_members_with_or_without_shift`] and
/// [`escape_clears_selection_before_releasing_the_mouse_or_leaving_the_level`] below.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn picking_straight_ahead_from_the_scenes_default_camera_does_not_miss() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // The exact arithmetic `pick::MISS_DISTANCE`'s own doc cites -- printed here (not asserted
    // on directly; the corpus can shift) so a report reproducing this fix has the real numbers
    // for THIS build, not just the doc's own worked example. `Camera::from_bounds`'s own
    // formula puts the camera `2.2 * bounds_radius` from the bounds centre; `far_plane` (now
    // the trace's own search cutoff, `update_cursor_pick`'s own doc) is
    // `max(bounds_radius * 4, 600)`.
    eprintln!(
        "h_house: bounds_radius={:.3} camera_distance_from_bounds_centre={:.3} \
             far_plane={:.3} (pick::MISS_DISTANCE={})",
        scene.camera().bounds_radius(),
        scene.camera().bounds_radius() * 2.2,
        scene.camera().far_plane(),
        pick::MISS_DISTANCE,
    );
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((400.0, 300.0));
    scene.tactical_cursor = true;
    scene.update_cursor_pick();
    let pick = scene
        .cursor_pick
        .expect("update_cursor_pick must have computed something");
    assert!(
        !matches!(pick, Pick::Miss { .. }),
        "picking straight ahead from h_house's own starting camera must not miss: {pick:?}"
    );
}

/// Review fix #1 (Escape ordering): a selection is cleared by the FIRST `Escape`, without
/// switching the scene or touching `Self::captured`; only a SECOND `Escape` (nothing left to
/// clear) opens the menu -- the task brief's own "sticky modes first, selection second" order,
/// which this port's own lack of any other sticky mode collapses into "selection first"
/// (`Self::deselect`'s own doc).
///
/// B3 rewrote the last rung. It used to switch the scene to `MainMenu` outright, which is
/// this port's own invention: the original's `Esc` cascade ENDS in `sub_56B350`, the in-game
/// menu, and leaving the level is `exit` plus its yes/no question. So the second `Escape` now
/// opens the menu and stays on the level, and a THIRD closes it again.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn escape_clears_selection_before_releasing_the_mouse_or_opening_the_ingame_menu() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor_hex = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    assert!(scene.debug_select_by_hex(anchor_hex));
    assert!(scene.selected().is_some());

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let first = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(
        matches!(first, SceneCmd::Redraw),
        "the first Escape must only redraw, not switch scenes"
    );
    assert_eq!(
        scene.selected(),
        None,
        "the first Escape must clear the selection"
    );
    assert_eq!(
        scene.level_name, "h_house",
        "the first Escape must not have left the level"
    );
    assert!(
        scene.options.is_none(),
        "the first Escape must NOT have opened the menu -- the selection came first"
    );

    let second = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(
        matches!(second, SceneCmd::Redraw),
        "with nothing left to clear, a second Escape opens the menu -- it does not leave"
    );
    assert!(!matches!(second, SceneCmd::Switch(_)));
    assert!(scene.options.is_some(), "the second Escape opens the menu");
    assert_eq!(scene.level_name, "h_house");

    // ...and the third closes it again (`sub_54F770`: the overlay's whole per-frame tick is
    // "is Esc down -> controller->slot1()").
    let third = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(matches!(third, SceneCmd::Redraw));
    assert!(scene.options.is_none());
}

// п.13-хвост аудита — отказная картинка ходового курсора (CT_CANNOTMOVE).

/// `sub_563700` пишет код `9` (`CT_CANNOTMOVE`) в снимок курсора ПЕРВЫМ делом — ветки
/// приёма перекрывают его кодом `8`. Порт повторяет ровно эту грань: над клеткой без
/// единого проходимого ребра (рамка карты, запечатанный контейнер) ходовой курсор —
/// «нельзя»; над открытой — «можно».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_move_cursor_shows_cannotmove_over_a_sealed_hex_and_canmove_over_an_open_one() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));

    let grid = scene.grid.as_ref().expect("h_house builds a grid");
    let sealed_hex = (0..grid.hexes.len())
        .find(|&hex| {
            grid.hexes[hex]
                .costs
                .iter()
                .all(|&cost| cost >= crate::logic::hex::MOVE_BLOCK_THRESHOLD)
        })
        .expect("рамка карты несёт запечатанные клетки");
    let open_hex = (0..grid.hexes.len())
        .find(|&hex| {
            grid.hexes[hex]
                .costs
                .iter()
                .any(|&cost| cost < crate::logic::hex::MOVE_BLOCK_THRESHOLD)
        })
        .expect("на карте есть открытые клетки");

    scene.debug_set_cursor_hex(Some(sealed_hex));
    let _ = scene.refresh_cursor_manager(800, 600);
    assert!(
        matches!(scene.cursor_manager, cursor_manager::CursorManager::Move),
        "предусловие: курсор над гексом без сущности держит ходовой менеджер"
    );
    assert_eq!(
        scene.cursor_kind(),
        crate::logic::cursors::CursorKind::CannotMove,
        "запечатанная клетка — «нельзя» (sub_563700 пишет код 9 до веток приёма)"
    );

    scene.debug_set_cursor_hex(Some(open_hex));
    let _ = scene.refresh_cursor_manager(800, 600);
    assert_eq!(
        scene.cursor_kind(),
        crate::logic::cursors::CursorKind::CanMove,
        "открытая клетка — «можно» (код 8 ветки приёма)"
    );
}

/// Review fix #3 (`KeyT` + captured mouse deadlock): entering tactical mode while the
/// mouse is captured must release it immediately, not leave `cursor_mode()` reporting
/// `Captured` until the player finds `Escape`.
///
/// ⚠️ Rewritten 2026-08-11: free-look is no longer the default, so this test has to ASK for
/// it before it can test the way back out of it. What it guards is unchanged.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// **L3б** (живой прогон 2026-08-19, находка 5): уход фокуса окна снимает `Shift`.
///
/// Владелец выходит из запертого указателя через `Cmd`+`Tab`; отпускание уходит в чужое окно и
/// до сцены не доходит вовсе. Здесь чистился только [`PressedKeys`], а
/// [`crate::logic::cursor_manager::HeldKeys`] оставался как был — каждый следующий клик по
/// карте становился `Rotate` (`[ДИЗ]` `sub_56DCB0`), и в лог падало «поворот курсором ещё не
/// подключён» на каждый клик.
///
/// Тест сторожит ОБА массива: мутант, чистящий один из них, его не переживёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn losing_the_window_focus_clears_the_held_modifiers_too() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::ControlLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::AltLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyH, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyG, true), &mut ctx);
    assert!(scene.held_keys.shift, "`Shift` down latches");
    assert!(scene.held_keys.ctrl && scene.held_keys.alt);
    assert!(scene.held_keys.hack && scene.held_keys.swap);
    assert!(scene.pressed.shift);

    // Отпускания НЕТ — окно просто потеряло фокус, как при `Cmd`+`Tab`.
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    assert!(
        !scene.held_keys.shift,
        "залипший `Shift` превращает каждый клик по карте в поворот курсором"
    );
    assert!(!scene.held_keys.ctrl && !scene.held_keys.alt);
    assert!(!scene.held_keys.hack && !scene.held_keys.swap);
    assert!(!scene.pressed.shift, "и второй массив порта тоже");
    assert_eq!(
        scene.held_keys,
        crate::logic::cursor_manager::HeldKeys::default(),
        "снимаются ВСЕ пять, а не только те, что перечислены выше"
    );
}

/// ⛔ **The defect the 2026-08-15 recon closed: the port drew a route under the cursor and the
/// engine never does.** Moving the mouse across the level must light NOTHING in layer 0
/// (`docs/audit/recon-path-preview.md` §1: the layer is filled from `0x5C01F8`/`0x5C032D` and
/// switched on from `0x5C0208`/`0x5C033D`, all four inside `PathShowDrv`, and that class is
/// constructed only by `sub_5AD870` under `test bl,0x10` — a factory that always ends in
/// `MoveActivity::ctor`).
///
/// The second half is what makes this test discriminating rather than vacuous: with the port's
/// own `-path-preview` option on, the SAME mouse moves do fill the layer, and it ends on the
/// hex under the cursor. So the empty answer above is the option being off, not the picking
/// being broken.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn moving_the_mouse_over_the_level_lights_no_route_and_the_option_brings_it_back() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    assert!(
        !scene.path_preview,
        "off is the default, and the default is what matches the original"
    );

    for ((x, y), expected_hex) in H_HOUSE_HEX_POINTS {
        move_mouse(&mut scene, &mut ctx, x, y);
        assert_eq!(
            scene.cursor_target_hex(),
            Some(expected_hex),
            "({x},{y}) must still trace onto hex {expected_hex} -- if the camera or the trace \
                 moved, this test stopped hovering anything and proves nothing"
        );
        assert!(
            scene.grid_overlay_layers().path.is_empty(),
            "hovering hex {expected_hex} must light no route: the engine has no hover preview \
                 at all"
        );
    }

    scene.set_path_preview(true);
    let grid = scene.grid.clone().expect("h_house ships a grid");
    for ((x, y), expected_hex) in H_HOUSE_HEX_POINTS {
        move_mouse(&mut scene, &mut ctx, x, y);
        let path = scene.grid_overlay_layers().path;
        let last = path
            .last()
            .copied()
            .unwrap_or_else(|| panic!("-path-preview must fill layer 0 over hex {expected_hex}"));
        assert_eq!(
            grid.world_to_hex(last[0], last[1]),
            Some(expected_hex),
            "-path-preview must end the route on the hovered hex"
        );
    }
}

/// `PathShowDrv::ctor` (`0x5C0190`) reached the way the game reaches it: a left click on a
/// hex, with the mouse moving between the press and the release.
///
/// ⚠️ The jitter is not decoration. A click test with no movement between the two button edges
/// is a gesture no hand can make, and this project has already shipped 1876 green tests over a
/// build in which not one button worked, for exactly that reason.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_move_order_clicked_with_the_mouse_lights_the_grey_route() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    // Out of combat the whole route is walked, so the layer's length is the route's own length
    // and nothing is truncated by a move budget (`MovingBody::affordable_hexes`).
    scene.debug_pin_combat_mode(Some(false));
    let ((x, y), target_hex) = H_HOUSE_HEX_POINTS[0];

    move_mouse(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.cursor_target_hex(), Some(target_hex));
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "before the order there is no route"
    );

    scene.on_event(mouse_event(true), &mut ctx);
    move_mouse(&mut scene, &mut ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), &mut ctx);

    assert!(
        scene.is_moving(),
        "a left click on a reachable hex is `CursorManager::Move` -- the order must have built \
             a mover"
    );
    let path = scene.grid_overlay_layers().path;
    assert_eq!(
        path.len(),
        scene.moving_route_hexes().len(),
        "layer 0 is the walk's own remaining route, hex for hex"
    );
    assert!(
        !path.is_empty(),
        "the order lights the route (sub_5478C0(0, path) @ 0x5C01F8)"
    );
    let grid = scene.grid.clone().expect("h_house ships a grid");
    let last = path.last().copied().expect("checked non-empty");
    assert_eq!(
        grid.world_to_hex(last[0], last[1]),
        Some(target_hex),
        "and it ends on the hex that was clicked"
    );
}

/// Значок врага ставится по ТАБЛИЦЕ ОТНОШЕНИЙ, а не по колонке `team`.
///
/// ≙ `sub_56C300` → `sub_576130(entity) == 1`, то есть тот же `EnemyDetector`, что и у
/// боевого режима ([`GameScene::is_hostile_to_player`] ≙ `sub_576A80`).
///
/// ⛔ **Замер владельца 2026-08-29**: `Ctrl`+цифра возила камеру к Джобу и к другим НЕ врагам.
/// Причина в данных: в `Scripts/Spawn/china_town.txt` у `job` стоит `team="enemy"`, а строка
/// `player` в `Scripts/Logic/alignment.txt` перечисляет врагами только
/// `police mercenaries army s_service crusader` — ни `syndicate`, ни `trade_coalition`, ни
/// пустой фракции Джоба там нет.
///
/// Мутация: вернуть в `icon_frame` фильтр `side_of_team == Enemy` — проверка краснеет.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_enemy_icon_list_asks_the_alignment_table_not_the_team_column() {
    let Some(scene) = real_level("china_town") else {
        return;
    };
    // Данные игры: у Джоба `team="enemy"`, фракции нет вовсе.
    let job = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "job")
        .map(|(index, _)| index)
        .expect("china_town ships `job`");
    assert_eq!(
        turn::side_of_team(&scene.body(job).team),
        Some(turn::Side::Enemy),
        "именно поэтому прежний критерий его и брал"
    );
    assert!(
        !scene.is_hostile_to_player(job),
        "но врагом игрока Джоб не является -- значка над ним быть не должно"
    );
    // ...и то же самое для боевиков синдиката, которых прежний критерий тоже брал.
    let syndicate = scene
        .bodies()
        .find(|(_, placement)| placement.subteam == "syndicate")
        .map(|(index, _)| index)
        .expect("china_town ships syndicate bodies");
    assert!(
        !scene.is_hostile_to_player(syndicate),
        "`player` в alignment.txt перечисляет врагами police/mercenaries/army/s_service/\
             crusader -- синдиката там нет"
    );
    assert_eq!(
        scene.debug_alignment_relation(alignment::PLAYER_FACTION, "police"),
        alignment::Relation::Enemy,
        "а полиция -- враг, и вот её значки показывать надо"
    );
}

/// Курсор над ЗНАЧКОМ — это курсор над интерфейсом, а не над картой.
///
/// ⛔ **Замер владельца 2026-08-29**: «движок как будто не видит клика по цифрам — активный
/// боец просто бежит в тот гекс, который примерно под цифрой». Так и было:
/// [`GameScene::cursor_over_ui`] спрашивала только [`GameScene::hud`], а раскладку значков
/// знает [`GameScene::icon_frame`], — значит менеджер курсора выбирался ходовой и клик уходил
/// приказом идти. У оригинала раскола нет: значки — обычные дети `GameScreen`, и
/// `Widget::HitTest` (слот 8) находит их наравне с кнопками.
///
/// Мутация: убрать из `cursor_over_ui` опрос значков — проверка краснеет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_on_an_icon_is_a_click_on_the_interface_not_on_the_map() {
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
    assert!(scene.debug_hack(robot), "нужен хотя бы один значок техники");

    let (width, height) = (1280, 720);
    let frame = scene.icon_frame(width, height);
    let icon = frame
        .vehicles
        .first()
        .expect("взломанная машина обязана дать значок")
        .clone();
    // Точка внутри значка -- ровно та, по которой владелец кликал.
    let (x, y) = (icon.x + 2, icon.y + 2);
    scene.cursor_screen = Some((x as f32, y as f32));
    assert!(
        scene.cursor_over_ui(width, height),
        "значок обязан считаться интерфейсом, иначе клик по нему уходит приказом идти"
    );
    // ...а точка заведомо вне обеих панелей и вне значков -- по-прежнему карта.
    scene.cursor_screen = Some(((width / 2) as f32, (height / 2) as f32));
    assert!(
        !scene.cursor_over_ui(width, height),
        "середина экрана -- это карта, иначе ходить стало бы нечем"
    );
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
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// ≙ `sub_465730` + `sub_56E060`: двойной клик по значку техники -- камера;
/// выделение к этому моменту уже стоит (первый клик пары дал код 2). Наблюдаемый итог
/// двойного клика -- «выделено И камера», как и помнит владелец.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// Окно двойного клика конечно ≙ `GetDoubleClickTime()` (ctor `sub_4ACF00` →
/// CMouse+0x68): второй клик ЗА ПРЕДЕЛАМИ окна -- это два одинарных, и значок врага на них
/// не отвечает вовсе.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// КУРСОР (красный ДО): над банкоматом без единого модификатора порт обязан предлагать
/// «можно использовать» — `Use`-менеджер, ≙ `[ДИЗ 0x5663A0]`: объект под курсором
/// (`vtable+8`) спрашивается ПЕРВЫМ. Дефект порта: `usable_object_on_hex` читала только
/// реестр проходимости `.grid`, а `BMachine` там не упомянут (спека KDR-76 §2.3), — курсор
/// давал `Move`, и ЛКМ по банкомату шёл ходьбой: до «использования» игрок в окне не
/// добирался вовсе.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn hovering_the_atm_offers_use_without_any_modifier() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    let _hacker = a_player_hacker_at_the_atm(&mut scene, 75);
    scene.debug_set_frame_size(1280, 720);
    let atm_hex = scene
        .object_hex("bmachine")
        .expect("BMachine на china_town");
    scene.debug_set_cursor_hex(Some(atm_hex));

    let (manager, kind) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Use,
        "над банкоматом без модификаторов курсор обязан предлагать использование"
    );
    assert_eq!(
        kind,
        Some(CursorKind::CanUse),
        "`Use`-менеджер пишет картинку «можно использовать» (`sub_561280`-семья)"
    );
}

/// Блок F-c: мышь в виде от бойца ДОХОДИТ до стратегии — до этого блока
/// [`GameScene::drive_camera_input`] выходил из функции сразу, и режим `2` был смотровым.
///
/// Настоящий уровень, настоящее тело с `view_bone`, настоящий путь ввода. Проверяются три
/// вещи разом: гейт кнопок (только правая), точная величина шага (`camera_speed * пиксели /
/// сторона экрана`, БЕЗ `dt`) и то, что орбита при этом не тронута.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mouse_turns_the_person_camera_and_only_with_the_right_button() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team == squad::PLAYER_TEAM && !scene.body(body).view_bone.is_empty()
    }) else {
        eprintln!("skip: h_house offered no player body with a view_bone");
        return;
    };
    assert!(scene.debug_select(body));
    scene.debug_toggle_person_camera();
    assert_eq!(scene.debug_person_camera_body(), Some(body));
    scene.frame_size = (800, 600);
    let orbit_before = scene.camera.orbit_distance();

    // Ни одна кнопка не зажата -- дельта СЪЕДЕНА, но углы не тронуты.
    scene.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    assert_eq!(scene.camera.person_yaw(), 0.0);
    assert_eq!(scene.camera.person_pitch(), 0.0);
    assert_eq!(
        scene.cursor_delta,
        (0.0, 0.0),
        "дельта съедена в любом случае"
    );

    // Правая ВМЕСТЕ с левой -- тоже отказ ([ДИЗ] `0x40320E`/`0x403218`).
    scene.held_mouse_buttons = (true, true, false);
    scene.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    assert_eq!(scene.camera.person_yaw(), 0.0);

    // Только правая -- работает, и величина шага ровно `speed * px / сторона`.
    scene.held_mouse_buttons = (false, true, false);
    scene.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    let speed = scene.camera.camera_speed();
    assert!(
        (scene.camera.person_yaw() - speed * 40.0 / 800.0).abs() < 1e-6,
        "{}",
        scene.camera.person_yaw()
    );
    assert!(
        (scene.camera.person_pitch() - speed * 30.0 / 600.0).abs() < 1e-6,
        "{}",
        scene.camera.person_pitch()
    );
    // И это НЕ зависит от `dt`: тот же шаг при вчетверо большем кадре.
    let yaw_after_one = scene.camera.person_yaw();
    scene.cursor_delta = (40.0, 0.0);
    scene.drive_camera_input(0.064);
    assert!(
        (scene.camera.person_yaw() - 2.0 * yaw_after_one).abs() < 1e-6,
        "{}",
        scene.camera.person_yaw()
    );
    // Орбиты у режима `2` нет вовсе -- её никто не трогал.
    assert_eq!(scene.camera.orbit_distance(), orbit_before);
}

/// **ГЕЙТ КРАЕВОГО СКРОЛЛА.** Жалоба живого прогона: доводишь курсор до края — камера
/// почти никогда не начинает тянуть уровень; в оригинале курсор ПРИЛИПАЕТ и уровень едет
/// всегда.
///
/// Пороги были ВЕРНЫЕ (`docs/audit/recon-edge-scroll.md`: `x < 2.0` — [ДИЗ] константа
/// `0x682300`, `x > W - 3` — [ДИЗ] `sub eax, 3` на `0x403094`). Расхождение — в источнике
/// позиции: у порта не было собственного курсора, он брал ОС-указатель, а тот за кромкой окна
/// перестаёт слать события, и позиция замирала ВНУТРИ кадра. Хуже: пока позиции не было
/// вовсе, `drive_camera_input` каждый кадр подставлял середину экрана.
///
/// ⛔ **Переписан 2026-08-15 по второму живому прогону, а не подогнан.** Прежняя редакция
/// гоняла позицию относительными счётчиками — так порт и работал, пока указатель был заперт всё
/// время уровня. Владелец на это ответил «свободного курсора теперь нет, он приклеен к центру»:
/// на macOS отвязанный указатель шлёт только `*MouseDragged`, а свободное `MouseMoved` — нет.
/// Теперь замок живёт лишь на время жеста камеры, а вне жеста позицию кладёт ОС
/// (`UiEvent::CursorPosition`), и тест ходит ТЕМ ЖЕ путём, что игра.
///
/// ⚠️ Насыщения на `-1` в этом режиме не бывает: ОС не выпускает указатель за окно и
/// останавливает его на `0` / `W - 1`. Полоса от этого не пропадает — `0 < 2.0` слева и
/// `W - 1 > W - 3` справа, — но становится на пиксель уже, чем у оригинала. Записано в
/// `KNOWN_DIVERGENCES.md`; сама арифметика зажима покрыта золотыми таблицами
/// (`tests/oracle_cursor.rs`, 44 625 точек), а не этим тестом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn dragging_the_mouse_past_the_edge_saturates_the_cursor_and_keeps_scrolling() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.mouse_sensitivity = 1.7;

    // Середина кадра — заведомо вне полосы: тест не может пройти «просто так».
    let os_cursor = |x: f64, y: f64| UiEvent::CursorPosition { physical: (x, y) };
    scene.on_event(os_cursor(400.0, 300.0), &mut ctx);
    assert_eq!(scene.cursor_screen, Some((400.0, 300.0)));

    // Игрок доводит указатель до левой кромки окна. Дальше ОС его не пустит — это и есть
    // крайнее значение, которое порт когда-либо увидит.
    scene.on_event(os_cursor(0.0, 300.0), &mut ctx);
    assert_eq!(scene.cursor_screen, Some((0.0, 300.0)));
    let edge = scene.cursor_screen.expect("позиция от ОС").0;
    assert!(
        edge < crate::logic::camera_input::edge_scroll_near_margin(scene.frame_size.0 as f32),
        "кромка окна {edge} обязана лежать ВНУТРИ полосы -- иначе скролл не поймать"
    );

    // И теперь — то, ради чего всё: камера тянет уровень КАЖДЫЙ кадр, пока курсор упёрт.
    // Дельта устройства при этом уже вычерпана (её съел предыдущий кадр), так что двигать
    // ничего не нужно: работает одна лишь позиция.
    scene.cursor_delta = (0.0, 0.0);
    let mut previous = scene.camera().position();
    for frame in 0..4 {
        scene.tick(Duration::from_millis(16), &mut ctx);
        let now = scene.camera().position();
        assert!(
            (now[0] - previous[0]).abs() > 1e-4 || (now[1] - previous[1]).abs() > 1e-4,
            "кадр {frame}: краевой скролл обязан двигать камеру, а она стоит на {now:?}"
        );
        previous = now;
    }

    // Симметрично: правая кромка окна -- последний пиксель, `W - 1`.
    scene.on_event(os_cursor(799.0, 300.0), &mut ctx);
    assert_eq!(scene.cursor_screen, Some((799.0, 300.0)));
    let edge = scene.cursor_screen.expect("позиция от ОС").0;
    assert!(
        edge > scene.frame_size.0 as f32
            - crate::logic::camera_input::edge_scroll_far_margin(scene.frame_size.0 as f32),
        "правая кромка {edge} обязана лежать внутри полосы"
    );
    scene.cursor_delta = (0.0, 0.0);
    let mut previous = scene.camera().position();
    for frame in 0..4 {
        scene.tick(Duration::from_millis(16), &mut ctx);
        let now = scene.camera().position();
        assert!(
            (now[0] - previous[0]).abs() > 1e-4 || (now[1] - previous[1]).abs() > 1e-4,
            "кадр {frame}: у правой кромки скролл обязан двигать камеру, а она стоит на {now:?}"
        );
        previous = now;
    }
}

/// Свип под соседний гейт орбиты: точки, которые дают ХОДИБЕЛЬНЫЙ гекс и до орбиты, и после
/// неё, и при этом гекс МЕНЯЕТСЯ. Инструмент, не проверка — гоняется руками (`--ignored`).
#[test]
#[ignore]
fn sweep_orbit_click_point() {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for y in (60..=560).step_by(40) {
        for x in (60..=740).step_by(40) {
            let Some(mut scene) = real_h_house() else {
                return;
            };
            let mut ctx = silent_ctx(&sound, &text);
            scene.frame_size = (800, 600);
            scene.mouse_sensitivity = 1.0;
            let Some(anchor) = scene.squad_anchor_hex() else {
                return;
            };
            assert!(scene.debug_select_by_hex(anchor));
            scene.on_event(
                UiEvent::CursorPosition {
                    physical: (f64::from(x), f64::from(y)),
                },
                &mut ctx,
            );
            scene.refresh_cursor_manager(800, 600);
            let before = scene.cursor_target_hex();
            scene.on_event(
                UiEvent::MouseButton {
                    button: UiMouseButton::Right,
                    state: UiElementState::Pressed,
                },
                &mut ctx,
            );
            for _ in 0..4 {
                scene.on_event(
                    UiEvent::RelativeMouseMotion { delta: (50.0, 0.0) },
                    &mut ctx,
                );
                scene.tick(Duration::from_millis(16), &mut ctx);
            }
            scene.on_event(
                UiEvent::MouseButton {
                    button: UiMouseButton::Right,
                    state: UiElementState::Released,
                },
                &mut ctx,
            );
            scene.refresh_cursor_manager(800, 600);
            let Some(now) = scene.cursor_target_hex() else {
                continue;
            };
            if Some(now) == before {
                continue;
            }
            scene.on_event(mouse_event(true), &mut ctx);
            scene.on_event(UiEvent::RelativeMouseMotion { delta: (1.0, 0.0) }, &mut ctx);
            scene.on_event(mouse_event(false), &mut ctx);
            let Some(walk) = scene.active_movements.first() else {
                continue;
            };
            if walk.body.path().last().copied() == Some(now) {
                println!("годная точка ({x},{y}): было {before:?}, стало {now}");
            }
        }
    }
}

/// ⛔⛔ **ГЕЙТ ХОДЬБЫ.** Ровно тот сценарий, на котором 2026-08-15 сломалась ходьба целиком
/// (`c9f6571` -> откат `d739170`): игрок крутит камеру правой кнопкой, отпускает её и кликает
/// по гексу, НЕ двинув мышь. Приказ обязан уйти в гекс, который под курсором ВИДЕН сейчас, а
/// не в доорбитный — тогда пикинг смотрел в замороженную точку, попадал в собственное тело
/// игрока и печатал «поворот курсором ещё не подключён».
///
/// Собственный курсор порта сам по себе этого не ломает (он не замораживается), но именно он
/// делает будущую заморозку возможной — поэтому гейт стоит здесь, а не в той задаче.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_after_an_orbit_walks_to_the_hex_under_the_cursor_now() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    // Чувствительность `1.0` — чтобы счётчик читался пикселем и было видно, куда именно
    // уезжает курсор. Множитель проверяется соседним тестом, здесь он только шумел бы.
    scene.mouse_sensitivity = 1.0;
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    assert!(scene.debug_select_by_hex(anchor));

    // Ставим курсор туда, где он стоит НАД гексом настоящим событием окна.
    //
    // С тех пор как заморозка заведена, курсор во время орбиты СТОИТ, и гекс под
    // ним меняется потому, что едет камера, а не он. Утверждение `assert_ne!` ниже от этого
    // только окрепло: раньше гекс мог смениться из-за самого переезда курсора.
    //
    // L7: точка названа явно. Раньше здесь стоял относительный сдвиг
    // `(-100, 100)`, который курсор не двигал вовсе (позицию курсора в порту задаёт
    // `CursorPosition`), и тест на деле опирался на центр экрана. С камерой захода центр экрана
    // смотрит В САМОГО бойца, на которого камера и наведена, — гекса под ним нет, и тест падал
    // не по существу. Точка снята тем же свипом, что и `H_HOUSE_HEX_POINTS`, и переснята
    // 2026-08-20 (L7-в) вместе с ним: свип отбирал точки, которые дают ходибельный гекс И до
    // орбиты, И после неё, и при этом гекс МЕНЯЕТСЯ — без последнего условия `assert_ne!` ниже
    // сторожил бы пустоту.
    // Переснята 2026-08-21 вместе с `H_HOUSE_HEX_POINTS`: сменился генератор расстановки,
    // боец сел на другую клетку зоны `player`, и камера захода встала иначе. Свип, которым это
    // снимается, лежит рядом — [`sweep_orbit_click_point`].
    // И переснята 2026-08-22 (`U3`) по той же причине: расстановка пошла тремя проходами в
    // порядке оригинала (техника, люди, торговцы), техника тянет из общего потока первой, боец
    // `player` сел на `1476` вместо `1631`. Тем же свипом: `(380,220)` даёт гекс `1787` до
    // орбиты и `1862` после — оба ходибельные и РАЗНЫЕ, иначе `assert_ne!` ниже сторожил бы
    // пустоту.
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (380.0, 220.0),
        },
        &mut ctx,
    );
    scene.refresh_cursor_manager(800, 600);
    let before = scene.cursor_target_hex();

    // Орбита правой кнопкой: кнопка ЗАЖАТА, движение копится, кадр применяет его к камере.
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Right,
            state: UiElementState::Pressed,
        },
        &mut ctx,
    );
    for _ in 0..4 {
        scene.on_event(
            UiEvent::RelativeMouseMotion { delta: (50.0, 0.0) },
            &mut ctx,
        );
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Right,
            state: UiElementState::Released,
        },
        &mut ctx,
    );

    // ⛔ Дальше мышь НЕ двигается ни на счётчик. Гекс под курсором берётся ЗАНОВО, тем же
    // кадровым вызовом, что делает `Self::render` (`sub_570DA0`: выбор менеджера — кадровый,
    // клик лишь его потребитель).
    scene.refresh_cursor_manager(800, 600);
    let now = scene
        .cursor_target_hex()
        .expect("после орбиты курсор обязан стоять над гексом");
    assert_ne!(
        Some(now),
        before,
        "орбита обязана сменить гекс под неподвижным курсором -- иначе тест ничего не сторожит"
    );

    // Клик. Приказ выдаётся на НАЖАТИИ, а отпускание идёт после дрожания на пиксель: мышь,
    // не сдвинувшаяся между нажатием и отпусканием, -- жест, недоступный человеку, и такие
    // тесты уже пропустили в игру «не нажимается ни одна кнопка».
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(UiEvent::RelativeMouseMotion { delta: (1.0, 0.0) }, &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);

    let walk = scene
        .active_movements
        .first()
        .expect("клик по гексу обязан отправить бойца идти");
    assert_eq!(
        walk.body.path().last().copied(),
        Some(now),
        "приказ обязан уйти в гекс, который под курсором ВИДЕН сейчас, а не в доорбитный"
    );
}

/// Во время орбиты курсор СТОИТ, а камера едет ≙ `CMouse+0x64`.
///
/// [ДИЗ] `0x402E4A` пишет байт из «правая или средняя кнопка зажата», и опрос `0x4AD1D8 jne`
/// тогда перескакивает блок зажима позиции — то есть позиция не обновляется. Накопитель камеры
/// (`CMouse+0x18`, `0x4AD1BF`) пишется ДО этого `jne` и продолжает копиться: замри он вместе с
/// позицией — орбита перестала бы вращаться вовсе.
///
/// Тест ведёт обе кнопки СОБЫТИЯМИ и проверяет ровно эту пару утверждений. Соседний
/// `a_click_after_an_orbit_walks_to_the_hex_under_the_cursor_now` сторожит вторую половину:
/// что заморозка не увела пикинг от того, что нарисовано.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_cursor_stands_still_while_a_camera_button_is_held_but_the_camera_still_turns() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.mouse_sensitivity = 1.0;

    // Свободной мышью курсор ездит — иначе тест не отличал бы заморозку от неподвижности.
    // Вне жеста камеры указатель СВОБОДЕН, и позицию кладёт ОС: ходим тем же путём, что игра.
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (430.0, 320.0),
        },
        &mut ctx,
    );
    let free = scene.cursor_screen.expect("позицию положила ОС");
    assert_eq!(free, (430.0, 320.0));

    for button in [UiMouseButton::Right, UiMouseButton::Middle] {
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Pressed,
            },
            &mut ctx,
        );
        let held_at = scene.cursor_screen.expect("позиция на месте");
        scene.cursor_delta = (0.0, 0.0);
        for _ in 0..5 {
            scene.on_event(
                UiEvent::RelativeMouseMotion {
                    delta: (25.0, 15.0),
                },
                &mut ctx,
            );
        }
        assert_eq!(
            scene.cursor_screen,
            Some(held_at),
            "при зажатой кнопке камеры позиция курсора обязана СТОЯТЬ ({button:?})"
        );
        assert!(
            scene.cursor_delta.0 > 0.0 && scene.cursor_delta.1 > 0.0,
            "накопитель камеры обязан копиться и во время заморозки ({button:?}): {:?}",
            scene.cursor_delta
        );
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Released,
            },
            &mut ctx,
        );
    }

    // Кнопка отпущена — указатель снова свободен, и позиция снова приходит от ОС. Замок
    // `Locked` оставляет системный указатель ТАМ, где застал, поэтому первая же позиция после
    // жеста приходит из окрестности замороженной точки, а не из середины экрана: варпа в центр
    // при захвате больше нет (`skin_ui::SceneRuntime::apply_cursor`), и это часть той же правки.
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (440.0, 320.0),
        },
        &mut ctx,
    );
    let after = scene.cursor_screen.expect("позиция на месте");
    assert_ne!(after, free, "после отпускания курсор обязан снова ехать");
}
