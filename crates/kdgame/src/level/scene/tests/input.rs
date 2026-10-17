//! Тесты сцены: курсор и клавиши.

use super::*;

/// HiDPI: логический холст = «физика ÷ целый масштаб». Окно `2560×1600` на retina (фактор 2) раскладывает HUD в `1280×800`, фактор-1 поверхность `1600×1200` остаётся собой (2K-монитор не видит ни одного нового пикселя). Нечётная физика округляется вниз, ноль не порождается.
#[test]
fn ui_canvas_divides_the_physical_frame_by_the_whole_scale() {
    assert_eq!(GameScene::ui_canvas((2560, 1600), 2), (1280, 800));
    assert_eq!(GameScene::ui_canvas((1600, 1200), 1), (1600, 1200));
    assert_eq!(GameScene::ui_canvas((1280, 720), 1), (1280, 720));
    // Нечётная физика: целочисленное деление, без паники и нуля.
    assert_eq!(GameScene::ui_canvas((2559, 1599), 2), (1279, 799));
    // Масштаб 0/не-число не делит на ноль — зажим на 1.
    assert_eq!(GameScene::ui_canvas((1600, 1200), 0), (1600, 1200));
}

/// HiDPI: дробный фактор ОС даёт ЦЕЛЫЙ множитель интерфейса округлением (`1.5 → 2`), `1.0` не меняется, мусор (`NaN`/`0`) — безопасную единицу.
#[test]
fn whole_ui_scale_rounds_the_os_factor_to_a_whole_number() {
    use skin_ui::scene::GpuFrame;
    assert_eq!(GpuFrame::whole_ui_scale(1.0), 1);
    assert_eq!(GpuFrame::whole_ui_scale(1.5), 2);
    assert_eq!(GpuFrame::whole_ui_scale(2.0), 2);
    assert_eq!(GpuFrame::whole_ui_scale(0.0), 1);
    assert_eq!(GpuFrame::whole_ui_scale(f32::NAN), 1);
}

/// Имя под курсором рисуется для любого персонажа, с которым можно хоть как-то взаимодействовать, — семь менеджеров из тринадцати ([`CursorManager::writes_target_name`]). Настоящий путь кадра: указатель в спроецированной точке тела, кадр собирает [`GameScene::interface_overlay`], в нём появляются буквы ЗЕЛЁНОГО цвета рядом с курсором.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_name_of_the_body_under_the_cursor_is_drawn_beside_it() {
    let mut scene = real_h_house();
    scene.input.frame_size = (800, 600);
    let selected = scene.world.selected.expect("вход на карту выделяет бойца");
    // Не сам выделенный: наведение на СЕБЯ оригинал отдаёт `NullCursorMgr` (`0x5733AE`: одинаковые `sub_59C750` → менеджер не меняется), имени там нет.
    let view_projection = scene.rig.camera.view_projection_matrix(800.0 / 600.0);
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

    scene.input.cursor_screen = Some((x, y));
    scene.cursor.pick_dirty = true;
    let frame = scene.interface_overlay(800, 600);
    let Some(Pick::Body { id, .. }) = scene.cursor.pick else {
        eprintln!("skip: луч не попал в тело {target} на ({x}, {y})");
        return;
    };
    let name = scene.body(id as usize).display_name.clone();
    assert!(
        scene.cursor.manager.writes_target_name(),
        "менеджер {:?} над телом обязан писать имя",
        scene.cursor.manager
    );
    assert_eq!(
        scene.cursor_hint_lines()[0],
        Some((name.clone(), crate::logic::cursors::HINT_TEXT)),
        "первая строка подсказки -- отображаемое имя цели, зелёным"
    );

    // Буквы того же цвета на смещении `text_xy_1` своей строки `Cursors.txt`, а не где придётся.
    use crate::level::ui;
    let green = ui::text_color(crate::logic::cursors::HINT_TEXT);
    let (dx, dy) = scene
        .cursor
        .table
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
        scene.cursor.manager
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

/// Наведение на враждебное тело само даёт `AttackCursorMgr`: ветка hostile (`sub_5767A0∘sub_576080`, отношение ПАРЫ) в `sub_573360` стоит раньше сторон, а Ctrl (`sub_56D9D0`) лишь принудительно ведёт прицел по не-врагу. `Cursors.txt` рисует для менеджера `canattackcursor` (kind 10 → строка 3), имя цели пишет `sub_56F360`.
/// Разговор с врагом — зажать Alt (adviser слот 1, `sub_56DCE0`): модификаторы проверяются ДО классификации цели (`0x5733DE..0x57348E`), поэтому Alt над врагом даёт разговорный `Use`; отдельной клавиши-переключателя нет (`recon/annotations/kdgame-kdr129.jsonl`, заметка `sub_56A420`).
/// Мутация: подавать `hostile` как «`side == TargetSide::Enemy`» ([`GameScene::cursor_target`]) — `squad::side_of` Enemy не даёт никогда, менеджер остаётся `Use`, первая половина краснеет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hostile_body_under_the_cursor_draws_the_attack_cursor_without_ctrl() {
    let mut scene = real_h_house();
    let player = scene
        .squad_body_indices()
        .next()
        .expect("h_house supplies exactly one player-team body");
    assert!(scene.debug_select(player), "the player body is selectable");
    // {ДАН} h_house сажает контролёров (`phase 0.1.2`), чей subteam `police` стоит в строке `player` таблицы alignment.txt: враждебность есть БЕЗ скриптовых поправок.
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
    scene.input.held_keys.alt = true;
    let (manager, kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Use, "Alt над врагом — разговор");
    assert_eq!(kind, Some(crate::logic::cursors::CursorKind::CanUse));
    scene.input.held_keys.alt = false;

    // Над СОБОЙ курсор гаснет (результат 0).
    scene.debug_set_cursor_body(Some(player));
    let (manager, _) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Null, "наведение на себя — Null");
}

/// Выбор тела работает на СТАРТОВОЙ позе камеры сцены (`Camera::from_bounds`), а не только после подлёта вручную: арифметика — в доке [`crate::logic::pick::MISS_DISTANCE`] (литерал `50.0` служил и отсечкой поиска трассы, а стартовая рамка `h_house` лежит далеко за ним). Тест зовёт [`GameScene::update_cursor_pick`] напрямую: проверяется математика выбора на настоящем уровне и камере, а обвязка событий покрыта в [`the_number_row_only_selects_squad_members_with_or_without_shift`] и [`escape_clears_selection_before_releasing_the_mouse_or_leaving_the_level`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn picking_straight_ahead_from_the_scenes_default_camera_does_not_miss() {
    let mut scene = real_h_house();
    // Арифметика из дока `pick::MISS_DISTANCE`: печатается, не проверяется (корпус может сдвинуться) — чтобы отчёт имел числа ЭТОЙ сборки. `Camera::from_bounds` ставит камеру на `2.2 * bounds_radius` от центра рамки; `far_plane` (отсечка поиска трассы, см. `update_cursor_pick`) = `max(bounds_radius * 4, 600)`.
    eprintln!(
        "h_house: bounds_radius={:.3} camera_distance_from_bounds_centre={:.3} \
             far_plane={:.3} (pick::MISS_DISTANCE={})",
        scene.camera().bounds_radius(),
        scene.camera().bounds_radius() * 2.2,
        scene.camera().far_plane(),
        pick::MISS_DISTANCE,
    );
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((400.0, 300.0));
    scene.rig.tactical_cursor = true;
    scene.update_cursor_pick();
    let pick = scene
        .cursor
        .pick
        .expect("update_cursor_pick must have computed something");
    assert!(
        !matches!(pick, Pick::Miss { .. }),
        "picking straight ahead from h_house's own starting camera must not miss: {pick:?}"
    );
}

/// Первый `Escape` снимает выделение, не меняя сцену и не трогая `Self::captured`; только ВТОРОЙ (снимать нечего) открывает меню; ТРЕТИЙ закрывает его. Порядок «залипшие режимы, потом выделение» у порта сводится к «выделение первым» ([`Self::deselect`]). Каскад `Esc` у оригинала КОНЧАЕТСЯ в `sub_56B350` — внутриигровом меню; выход с уровня — `exit` плюс вопрос да/нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn escape_clears_selection_before_releasing_the_mouse_or_opening_the_ingame_menu() {
    let mut scene = real_h_house();
    quiet_after_load();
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
        scene.level.name, "h_house",
        "the first Escape must not have left the level"
    );
    assert!(
        scene.shell.options.is_none(),
        "the first Escape must NOT have opened the menu -- the selection came first"
    );

    let second = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(
        matches!(second, SceneCmd::Redraw),
        "with nothing left to clear, a second Escape opens the menu -- it does not leave"
    );
    assert!(!matches!(second, SceneCmd::Switch(_)));
    assert!(
        scene.shell.options.is_some(),
        "the second Escape opens the menu"
    );
    assert_eq!(scene.level.name, "h_house");

    // Третий закрывает снова (`sub_54F770`: весь покадровый тик оверлея — «Esc нажат → controller->slot1()»).
    let third = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(matches!(third, SceneCmd::Redraw));
    assert!(scene.shell.options.is_none());
}

// Отказная картинка ходового курсора (CT_CANNOTMOVE).

/// `sub_563700` пишет код `9` (`CT_CANNOTMOVE`) в снимок курсора ПЕРВЫМ делом, ветки приёма перекрывают его кодом `8`. Над клеткой без единого проходимого ребра (рамка карты, запечатанный контейнер) ходовой курсор — «нельзя», над открытой — «можно».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_move_cursor_shows_cannotmove_over_a_sealed_hex_and_canmove_over_an_open_one() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));

    let grid = scene.world.grid.as_ref().expect("h_house builds a grid");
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
        matches!(scene.cursor.manager, cursor_manager::CursorManager::Move),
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

/// Вход в тактический режим при захваченной мыши сразу отпускает её, а не оставляет `cursor_mode()` в `Captured`, пока игрок не найдёт `Escape` (`KeyT` + взаимная блокировка захвата мыши).
/// ⚠️ Свободный взгляд больше не по умолчанию, поэтому тест сам его включает, чтобы проверить обратный выход; что он охраняет — не изменилось.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_t_releases_a_captured_mouse_when_entering_tactical_mode() {
    let mut scene = real_h_house();
    quiet_after_load();
    // `-freelook`: без него мышь захватить нельзя и отпускать нечего (см. `GameScene::free_look_enabled`).
    scene.rig.free_look_enabled = true;
    scene.rig.tactical_cursor = false;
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
    assert!(
        scene.input.captured,
        "a click under -freelook grabs the camera"
    );
    assert_eq!(scene.cursor_mode(), CursorMode::Captured);
    scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx);
    // Утверждение про ФЛАГ свободного взгляда, а не про `cursor_mode()`: с собственным курсором порта тактический режим тоже отвечает `Captured` (замок указателя заменяет `SetCursorPos` оригинала, [`Self::cursor_mode`]), так что режим не отличает «свободный взгляд держит камеру» от «уровень запер указатель под свой курсор». Тест сторожит первое: `KeyT` обязан вернуть мышь игроку.
    assert!(
        !scene.input.captured,
        "KeyT must release a captured mouse when entering tactical mode"
    );
    assert!(scene.rig.tactical_cursor);
}

/// Без `-freelook` левый клик не должен захватывать камеру (иначе первый клик игрока вертел вид вместо выбора бойца).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_freelook_a_click_never_grabs_the_camera() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    assert!(
        scene.rig.tactical_cursor,
        "a fresh scene starts on the tactical cursor"
    );
    assert!(!scene.rig.free_look_enabled);
    for button in [UiMouseButton::Left, UiMouseButton::Right] {
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Pressed,
            },
            &mut ctx,
        );
        // Проверяется ФЛАГ свободного взгляда: `cursor_mode()` на тактическом уровне отвечает `Captured` (заперт указатель под курсор порта, камера не отдана).
        assert!(
            !scene.input.captured,
            "{button:?} must not capture the mouse without -freelook"
        );
    }
    // `T` инертна, а не молча отдаёт игроку режим, которого нет в оригинале.
    scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx);
    assert!(
        scene.rig.tactical_cursor,
        "T must not leave the tactical cursor"
    );
}

/// Повтор клавиши ОС (`KeyT`/`KeyP`/`Tab`) НЕ переключает заново — только первое (не-repeat) нажатие.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn os_key_repeat_does_not_re_toggle_the_new_m54_bindings() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    // `T` переключает только при `free_look_enabled`; стартуем со стороны свободного взгляда, иначе защиту от повтора не проверить.
    scene.rig.free_look_enabled = true;
    scene.rig.tactical_cursor = false;
    let repeat_t = UiEvent::Key {
        code: KeyCode::KeyT,
        state: UiElementState::Pressed,
        repeat: true,
    };
    assert!(!scene.rig.tactical_cursor);
    scene.on_event(repeat_t.clone(), &mut ctx); // a REPEAT event with nothing pressed before it yet
    assert!(
        !scene.rig.tactical_cursor,
        "a repeat event must not toggle tactical_cursor on its own"
    );
    scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx); // real, non-repeat press
    assert!(scene.rig.tactical_cursor);
    scene.on_event(repeat_t, &mut ctx); // OS auto-repeat while still held
    assert!(
        scene.rig.tactical_cursor,
        "a repeat event must not toggle tactical_cursor back off"
    );
}

/// Уход фокуса окна снимает `Shift`. Владелец выходит из запертого указателя через `Cmd`+`Tab`, отпускание уходит в чужое окно и до сцены не доходит. Чистился только [`PressedKeys`], а [`crate::logic::cursor_manager::HeldKeys`] оставался, и каждый следующий клик по карте становился `Rotate` (`{ДИЗ}` `sub_56DCB0`). Тест сторожит ОБА массива: мутант, чистящий один, не переживёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn losing_the_window_focus_clears_the_held_modifiers_too() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::ControlLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::AltLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyH, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyG, true), &mut ctx);
    assert!(scene.input.held_keys.shift, "`Shift` down latches");
    assert!(scene.input.held_keys.ctrl && scene.input.held_keys.alt);
    assert!(scene.input.held_keys.hack && scene.input.held_keys.swap);
    assert!(scene.input.pressed.shift);

    // Отпускания НЕТ — окно потеряло фокус, как при `Cmd`+`Tab`.
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    assert!(
        !scene.input.held_keys.shift,
        "залипший `Shift` превращает каждый клик по карте в поворот курсором"
    );
    assert!(!scene.input.held_keys.ctrl && !scene.input.held_keys.alt);
    assert!(!scene.input.held_keys.hack && !scene.input.held_keys.swap);
    assert!(!scene.input.pressed.shift, "и второй массив порта тоже");
    assert_eq!(
        scene.input.held_keys,
        crate::logic::cursor_manager::HeldKeys::default(),
        "снимаются ВСЕ пять, а не только те, что перечислены выше"
    );
}

/// Порт рисовал маршрут под курсором, а движок — никогда: движение мыши по уровню не зажигает НИЧЕГО в слое 0. Слой заполняется из `0x5C01F8`/`0x5C032D` и включается из `0x5C0208`/`0x5C033D`, все четыре внутри `PathShowDrv`, а этот класс строит только `sub_5AD870` под `test bl,0x10` (фабрика, всегда кончающаяся `MoveActivity::ctor`).
/// Вторая половина делает тест различающим: с собственной опцией порта `-path-preview` те же движения мыши слой заполняют и он кончается на гексе под курсором — значит пустой ответ выше есть выключенная опция, а не сломанный выбор.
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
        !scene.overlay.path_preview,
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
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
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

/// `PathShowDrv::ctor` (`0x5C0190`) достигается как в игре: левый клик по гексу с движением мыши между нажатием и отпусканием. Дрожь не украшение: клик без движения между рёбрами кнопки — жест, которого рука не сделает; на таком тесте проект уже выпустил 1876 зелёных тестов при сборке, где не работала ни одна кнопка.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_move_order_clicked_with_the_mouse_lights_the_grey_route() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    // Вне боя маршрут идёт целиком: длина слоя = длине маршрута, бюджет ходов не режет (`MovingBody::affordable_hexes`).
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
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
    let last = path.last().copied().expect("checked non-empty");
    assert_eq!(
        grid.world_to_hex(last[0], last[1]),
        Some(target_hex),
        "and it ends on the hex that was clicked"
    );
}

/// Значок врага ставится по ТАБЛИЦЕ ОТНОШЕНИЙ, а не по колонке `team`: ≙ `sub_56C300` → `sub_576130(entity) == 1`, тот же `EnemyDetector`, что у боевого режима ([`GameScene::is_hostile_to_player`] ≙ `sub_576A80`). `Ctrl`+цифра возила камеру к Джобу и другим НЕ врагам: в `Scripts/Spawn/china_town.txt` у `job` `team="enemy"`, а строка `player` в `Scripts/Logic/alignment.txt` перечисляет врагами только `police mercenaries army s_service crusader` — ни `syndicate`, ни `trade_coalition`, ни пустой фракции Джоба.
/// Мутация: вернуть в `icon_frame` фильтр `side_of_team == Enemy` — краснеет.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_enemy_icon_list_asks_the_alignment_table_not_the_team_column() {
    let scene = real_level("china_town");
    // У Джоба `team="enemy"`, фракции нет вовсе.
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
    // То же для боевиков синдиката, которых прежний критерий брал.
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

/// Курсор над ЗНАЧКОМ — курсор над интерфейсом, а не картой. [`GameScene::cursor_over_ui`] спрашивала только [`UiRoot::hud`], а раскладку значков знает [`GameScene::icon_frame`]: менеджер выбирался ходовой и клик уходил приказом идти в гекс «под цифрой». У оригинала раскола нет: значки — дети `GameScreen`, `Widget::HitTest` (слот 8) находит их наравне с кнопками. Мутация: убрать из `cursor_over_ui` опрос значков — краснеет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_on_an_icon_is_a_click_on_the_interface_not_on_the_map() {
    let mut scene = real_h_house();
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
    // Точка внутри значка.
    let (x, y) = (icon.x + 2, icon.y + 2);
    scene.input.cursor_screen = Some((x as f32, y as f32));
    assert!(
        scene.cursor_over_ui(width, height),
        "значок обязан считаться интерфейсом, иначе клик по нему уходит приказом идти"
    );
    // Точка вне обеих панелей и значков — по-прежнему карта.
    scene.input.cursor_screen = Some(((width / 2) as f32, (height / 2) as f32));
    assert!(
        !scene.cursor_over_ui(width, height),
        "середина экрана -- это карта, иначе ходить стало бы нечем"
    );
}

// Одинарный клик против двойного. Словарь снят с `sub_4BBF40` (Static слот 33, писатель поля `+0x50`) и потребителей `sub_4654A0`/`sub_465730`/`sub_4657B0`.

/// Значок врага над полицейским вплотную к выбранному бойцу — общая заготовка кликовых проверок.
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
    // «В упор» готовым швом: метр по X внутри внутреннего радиуса обзора, видимость не зависит ни от конуса взгляда, ни от стен соседнего гекса.
    assert!(
        scene.debug_teleport_body_beside(police, hacker),
        "полицейского обязаны поставить вплотную"
    );
    // Клик идёт через `Self::frame_size`: она должна совпасть с раскладкой, по которой вычислен курсор.
    scene.input.frame_size = (1280, 720);
    let (width, height) = (1280, 720);
    let frame = scene.icon_frame(width, height);
    let icon = frame
        .enemies
        .iter()
        .find(|icon| icon.body == police)
        .cloned()
        .expect("полицейский вплотную к бойцу обязан дать значок врага");
    scene.input.cursor_screen = Some(((icon.x + 2) as f32, (icon.y + 2) as f32));
    icon
}

/// ≙ `sub_4654A0` (`[ДИЗ 0x4654a6: cmp dword ptr [eax+0x50], 8]`): значок врага отвечает ТОЛЬКО на код 8 — двойной клик ЛКМ. Одинарный (код 2, фронт нажатия) съедается интерфейсом, камера и выделение не трогаются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_single_click_on_an_enemy_icon_leaves_the_camera_alone() {
    let mut scene = real_h_house();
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

/// ≙ `sub_4654A0` → `sub_56E030`: двойной клик по значку врага — плавный полёт камеры к нему. Пара по правилам CMouse (`sub_4AD130` case 12): в окне времени и допуске 2 px, детект на ВТОРОМ нажатии. Если реализация перестанет различать двойной клик, обе половины дадут «камеры нет», и тест покраснеет вместе с соседним.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_on_an_enemy_icon_brings_the_camera_to_it() {
    let mut scene = real_h_house();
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
    // Пункт назначения — ГЛАЗ камеры: ровно на FOCUS_DISTANCE от точки наведения ([`Camera::focus_on`]: `position = target - direction * FOCUS_DISTANCE`). Полёт не тикаем: значок врага у правой кромки, краевой скролл первого кадра унесёт камеру.
    let aimed = glam::Vec3::from_array(crate::logic::camera_take::EntityTake::focus_point(
        scene.body(police).position,
    ));
    let gap = destination.distance(aimed);
    assert!(
        (gap - crate::level::camera::Camera::FOCUS_DISTANCE).abs() < 0.5,
        "камера обязана навестись на врага: глаз в {destination:?}, точка наведения {aimed:?},              между ними {gap}"
    );
}

/// ≙ `sub_465730` + `sub_56E060`: двойной клик по значку техники — камера; выделение уже стоит (первый клик пары дал код 2). Итог — «выделено И камера».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_on_a_vehicle_icon_selects_and_then_brings_the_camera() {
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
    // Первый клик пары — выделение, камеры нет.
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
    // Второй клик — двойной: полёт камеры к машине.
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
    // Глаз на FOCUS_DISTANCE от точки наведения — тот же расчёт, что у врага выше.
    let aimed = glam::Vec3::from_array(crate::logic::camera_take::EntityTake::focus_point(
        scene.body(robot).position,
    ));
    let gap = destination.distance(aimed);
    assert!(
        (gap - crate::level::camera::Camera::FOCUS_DISTANCE).abs() < 0.5,
        "камера обязана навестись на машину: глаз в {destination:?}, точка наведения              {aimed:?}, между ними {gap}"
    );
}

/// Окно двойного клика конечно ≙ `GetDoubleClickTime()` (ctor `sub_4ACF00` → CMouse+0x68): второй клик ЗА окном — два одинарных, значок врага на них не отвечает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn two_clicks_far_apart_in_time_are_not_a_double_click() {
    let mut scene = real_h_house();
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

/// Над банкоматом без модификаторов курсор — `Use` («можно использовать»), ≙ `{ДИЗ 0x5663A0}`: объект под курсором (`vtable+8`) спрашивается ПЕРВЫМ. `usable_object_on_hex` читала только реестр проходимости `.grid`, а `BMachine` там не упомянут: курсор давал `Move`, и ЛКМ по банкомату шёл ходьбой.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn hovering_the_atm_offers_use_without_any_modifier() {
    let mut scene = real_level("china_town");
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

/// Мышь в виде от бойца ДОХОДИТ до стратегии ([`GameScene::drive_camera_input`] раньше выходил сразу, режим `2` был смотровым). Настоящий уровень, тело с `view_bone`, путь ввода. Проверяются: гейт кнопок (только правая), точная величина шага (`camera_speed * пиксели / сторона экрана`, БЕЗ `dt`) и нетронутая орбита.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mouse_turns_the_person_camera_and_only_with_the_right_button() {
    let mut scene = real_h_house();
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team == squad::PLAYER_TEAM && !scene.body(body).view_bone.is_empty()
    }) else {
        eprintln!("skip: h_house offered no player body with a view_bone");
        return;
    };
    assert!(scene.debug_select(body));
    scene.debug_toggle_person_camera();
    assert_eq!(scene.debug_person_camera_body(), Some(body));
    scene.input.frame_size = (800, 600);
    let orbit_before = scene.rig.camera.orbit_distance();

    // Ни одна кнопка не зажата: дельта СЪЕДЕНА, углы не тронуты.
    scene.input.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    assert_eq!(scene.rig.camera.person_yaw(), 0.0);
    assert_eq!(scene.rig.camera.person_pitch(), 0.0);
    assert_eq!(
        scene.input.cursor_delta,
        (0.0, 0.0),
        "дельта съедена в любом случае"
    );

    // Правая ВМЕСТЕ с левой — тоже отказ ({ДИЗ} `0x40320E`/`0x403218`).
    scene.input.mouse = MouseButtons {
        left: true,
        right: true,
        middle: false,
    };
    scene.input.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    assert_eq!(scene.rig.camera.person_yaw(), 0.0);

    // Только правая: шаг ровно `speed * px / сторона`.
    scene.input.mouse = MouseButtons {
        left: false,
        right: true,
        middle: false,
    };
    scene.input.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    let speed = scene.rig.camera.camera_speed();
    assert!(
        (scene.rig.camera.person_yaw() - speed * 40.0 / 800.0).abs() < 1e-6,
        "{}",
        scene.rig.camera.person_yaw()
    );
    assert!(
        (scene.rig.camera.person_pitch() - speed * 30.0 / 600.0).abs() < 1e-6,
        "{}",
        scene.rig.camera.person_pitch()
    );
    // От `dt` не зависит: тот же шаг при вчетверо большем кадре.
    let yaw_after_one = scene.rig.camera.person_yaw();
    scene.input.cursor_delta = (40.0, 0.0);
    scene.drive_camera_input(0.064);
    assert!(
        (scene.rig.camera.person_yaw() - 2.0 * yaw_after_one).abs() < 1e-6,
        "{}",
        scene.rig.camera.person_yaw()
    );
    // Орбиты у режима `2` нет — её никто не трогал.
    assert_eq!(scene.rig.camera.orbit_distance(), orbit_before);
}

/// ГЕЙТ КРАЕВОГО СКРОЛЛА: у оригинала курсор ПРИЛИПАЕТ к краю, и уровень едет всегда. Пороги верные: `x < 2.0` — {ДИЗ} константа `0x682300`, `x > W - 3` — {ДИЗ} `sub eax, 3` на `0x403094`. Расхождение было в источнике позиции: у порта не было своего курсора, он брал ОС-указатель, который за кромкой перестаёт слать события, и позиция замирала ВНУТРИ кадра (пока позиции не было вовсе, `drive_camera_input` подставлял середину экрана).
/// Тест ходит ТЕМ ЖЕ путём, что игра: замок указателя живёт только на время жеста камеры (на macOS отвязанный указатель шлёт только `*MouseDragged`, свободное `MouseMoved` — нет), вне жеста позицию кладёт ОС (`UiEvent::CursorPosition`).
/// ОТСТУПЛЕНИЕ: насыщения на `-1` в этом режиме нет: ОС останавливает указатель на `0` / `W - 1`; полоса (`0 < 2.0` слева, `W - 1 > W - 3` справа) на пиксель уже, чем у оригинала. Арифметику зажима покрывают золотые таблицы (`tests/oracle_cursor.rs`, 44 625 точек).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn dragging_the_mouse_past_the_edge_saturates_the_cursor_and_keeps_scrolling() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.input.mouse_sensitivity = 1.7;

    // Середина кадра заведомо вне полосы: тест не пройдёт «просто так».
    let os_cursor = |x: f64, y: f64| UiEvent::CursorPosition { physical: (x, y) };
    scene.on_event(os_cursor(400.0, 300.0), &mut ctx);
    assert_eq!(scene.input.cursor_screen, Some((400.0, 300.0)));

    // Игрок доводит указатель до левой кромки окна; дальше ОС не пустит — это крайнее значение, которое порт увидит.
    scene.on_event(os_cursor(0.0, 300.0), &mut ctx);
    assert_eq!(scene.input.cursor_screen, Some((0.0, 300.0)));
    let edge = scene.input.cursor_screen.expect("позиция от ОС").0;
    assert!(
        edge < crate::logic::camera_input::edge_scroll_near_margin(scene.input.frame_size.0 as f32),
        "кромка окна {edge} обязана лежать ВНУТРИ полосы -- иначе скролл не поймать"
    );

    // И теперь — то, ради чего всё: камера тянет уровень КАЖДЫЙ кадр, пока курсор упёрт.
    // Дельта устройства при этом уже вычерпана (её съел предыдущий кадр), так что двигать
    // ничего не нужно: работает одна лишь позиция.
    scene.input.cursor_delta = (0.0, 0.0);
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
    assert_eq!(scene.input.cursor_screen, Some((799.0, 300.0)));
    let edge = scene.input.cursor_screen.expect("позиция от ОС").0;
    assert!(
        edge > scene.input.frame_size.0 as f32
            - crate::logic::camera_input::edge_scroll_far_margin(scene.input.frame_size.0 as f32),
        "правая кромка {edge} обязана лежать внутри полосы"
    );
    scene.input.cursor_delta = (0.0, 0.0);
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
#[ignore = "прибор: свип точек для гейта орбиты, гоняется руками"]
fn sweep_orbit_click_point() {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for y in (60..=560).step_by(40) {
        for x in (60..=740).step_by(40) {
            let mut scene = real_h_house();
            let mut ctx = silent_ctx(&sound, &text);
            scene.input.frame_size = (800, 600);
            scene.input.mouse_sensitivity = 1.0;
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
            let Some(walk) = scene.movement.active.first() else {
                continue;
            };
            if walk.body.path().last().copied() == Some(now) {
                println!("годная точка ({x},{y}): было {before:?}, стало {now}");
            }
        }
    }
}

/// ГЕЙТ ХОДЬБЫ: игрок крутит камеру правой кнопкой, отпускает и кликает по гексу, НЕ двинув мышь. Приказ обязан уйти в гекс, который под курсором ВИДЕН сейчас, а не в доорбитный: иначе пикинг смотрел в замороженную точку, попадал в собственное тело игрока и печатал «поворот курсором ещё не подключён» (ходьба ломалась целиком). Собственный курсор порта этого сам не ломает (он не замораживается), но делает будущую заморозку возможной — поэтому гейт здесь.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_after_an_orbit_walks_to_the_hex_under_the_cursor_now() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    // Чувствительность `1.0`: счётчик читается пикселем, видно, куда уезжает курсор (множитель проверяет соседний тест).
    scene.input.mouse_sensitivity = 1.0;
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    assert!(scene.debug_select_by_hex(anchor));

    // Курсор ставится туда, где он стоит НАД гексом, настоящим событием окна. Во время орбиты курсор стоит, а гекс под ним меняется оттого, что едет камера, — `assert_ne!` ниже сторожит именно это.
    // Точка названа явно: позицию курсора в порте задаёт `CursorPosition`, а центр экрана с камерой захода смотрит В САМОГО бойца — гекса под ним нет. Точка снята тем же свипом, что `H_HOUSE_HEX_POINTS` ([`sweep_orbit_click_point`]), и пересчитывается вместе с ним при смене генератора расстановки: нужны точки, дающие ходибельный гекс И до, И после орбиты, и гекс при этом МЕНЯЕТСЯ (иначе `assert_ne!` сторожил бы пустоту). Сейчас `(380,220)` даёт `1787` до орбиты и `1862` после (расстановка тремя проходами в порядке оригинала: техника, люди, торговцы; боец `player` на `1476`).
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

    // Дальше мышь НЕ двигается. Гекс под курсором берётся ЗАНОВО тем же кадровым вызовом, что в [`Self::render`] (`sub_570DA0`: выбор менеджера кадровый, клик лишь потребитель).
    scene.refresh_cursor_manager(800, 600);
    let now = scene
        .cursor_target_hex()
        .expect("после орбиты курсор обязан стоять над гексом");
    assert_ne!(
        Some(now),
        before,
        "орбита обязана сменить гекс под неподвижным курсором -- иначе тест ничего не сторожит"
    );

    // Приказ выдаётся на НАЖАТИИ, отпускание идёт после дрожания на пиксель: клик без движения между нажатием и отпусканием недоступен человеку, и такие тесты пропускали «не нажимается ни одна кнопка».
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(UiEvent::RelativeMouseMotion { delta: (1.0, 0.0) }, &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);

    let walk = scene
        .movement
        .active
        .first()
        .expect("клик по гексу обязан отправить бойца идти");
    assert_eq!(
        walk.body.path().last().copied(),
        Some(now),
        "приказ обязан уйти в гекс, который под курсором ВИДЕН сейчас, а не в доорбитный"
    );
}

/// Во время орбиты курсор СТОИТ, а камера едет ≙ `CMouse+0x64`. {ДИЗ} `0x402E4A` пишет байт «правая или средняя кнопка зажата», опрос `0x4AD1D8 jne` тогда перескакивает блок зажима позиции — позиция не обновляется. Накопитель камеры (`CMouse+0x18`, `0x4AD1BF`) пишется ДО этого `jne` и копится дальше: замри он вместе с позицией, орбита не вращалась бы вовсе.
/// Тест ведёт обе кнопки СОБЫТИЯМИ; соседний `a_click_after_an_orbit_walks_to_the_hex_under_the_cursor_now` сторожит вторую половину: заморозка не увела пикинг от нарисованного.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_cursor_stands_still_while_a_camera_button_is_held_but_the_camera_still_turns() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.input.mouse_sensitivity = 1.0;

    // Свободной мышью курсор ездит, иначе тест не отличил бы заморозку от неподвижности. Вне жеста камеры указатель СВОБОДЕН, позицию кладёт ОС.
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (430.0, 320.0),
        },
        &mut ctx,
    );
    let free = scene.input.cursor_screen.expect("позицию положила ОС");
    assert_eq!(free, (430.0, 320.0));

    for button in [UiMouseButton::Right, UiMouseButton::Middle] {
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Pressed,
            },
            &mut ctx,
        );
        let held_at = scene.input.cursor_screen.expect("позиция на месте");
        scene.input.cursor_delta = (0.0, 0.0);
        for _ in 0..5 {
            scene.on_event(
                UiEvent::RelativeMouseMotion {
                    delta: (25.0, 15.0),
                },
                &mut ctx,
            );
        }
        assert_eq!(
            scene.input.cursor_screen,
            Some(held_at),
            "при зажатой кнопке камеры позиция курсора обязана СТОЯТЬ ({button:?})"
        );
        assert!(
            scene.input.cursor_delta.0 > 0.0 && scene.input.cursor_delta.1 > 0.0,
            "накопитель камеры обязан копиться и во время заморозки ({button:?}): {:?}",
            scene.input.cursor_delta
        );
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Released,
            },
            &mut ctx,
        );
    }

    // Кнопка отпущена: указатель свободен, позиция снова от ОС. Замок `Locked` оставляет системный указатель ТАМ, где застал, поэтому первая позиция после жеста — из окрестности замороженной точки, а не из середины экрана (варпа в центр при захвате нет, `skin_ui::SceneRuntime::apply_cursor`).
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (440.0, 320.0),
        },
        &mut ctx,
    );
    let after = scene.input.cursor_screen.expect("позиция на месте");
    assert_ne!(after, free, "после отпускания курсор обязан снова ехать");
}

/// Целый клик человеческой рукой: нажатие, дрожание мыши на пиксель, отпускание. Клик без движения между гранями недоступен человеку, и такие тесты пропускали «не нажимается ни одна кнопка».
fn jittery_click(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    move_mouse(scene, ctx, x, y);
    scene.on_event(mouse_event(true), ctx);
    move_mouse(scene, ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), ctx);
    // Мышь возвращается на место, как у руки между двумя кликами пары.
    move_mouse(scene, ctx, x, y);
}

/// Ходовой курсор над гексом несёт цену пути ≙ `MoveCursorMgr::test` (`sub_563700`/`sub_572470`): число прыжков волны × очков за гекс, зелёным; вне боя цена целиком. Число обязано совпасть с тем, что потом платит ходьба.
/// Мутация: убрать ветку `Move` из `cursor_hint_lines` — краснеет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_move_cursor_shows_the_route_price_over_a_hex() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_pin_combat_mode(Some(false));
    let ((x, y), target_hex) = H_HOUSE_HEX_POINTS[0];
    move_mouse(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.cursor_target_hex(), Some(target_hex));
    assert_eq!(scene.cursor.manager, CursorManager::Move);

    let selected = scene.world.selected.expect("вход на карту выделяет бойца");
    let per_hex = scene
        .body(selected)
        .movement
        .as_ref()
        .expect("боец ходит")
        .mp_per_hex;
    let shown = scene.cursor_hint_lines()[0]
        .clone()
        .expect("над достижимым гексом цена обязана быть показана");
    assert_eq!(shown.1, crate::logic::cursors::HINT_TEXT, "цена зелёная");

    // Эталон — сама ходьба: длина маршрута, который ЭТОТ клик построит, × цена гекса.
    jittery_click(&mut scene, &mut ctx, x, y);
    let route = scene
        .movement
        .active
        .first()
        .expect("клик отправил бойца идти")
        .body
        .path()
        .len();
    assert_eq!(
        shown.0,
        (route as i32 * per_hex).to_string(),
        "цена на курсоре = гексы маршрута × МП за гекс"
    );
}

/// В бою цена больше остатка очков показывается КРАСНОЙ нехваткой `остаток − цена` ({ДИЗ 0x572690}), а не ценой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_move_cursor_shows_a_red_shortfall_when_the_price_exceeds_the_balance() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_pin_combat_mode(Some(true));
    let selected = scene.world.selected.expect("вход на карту выделяет бойца");
    let per_hex = scene
        .body(selected)
        .movement
        .as_ref()
        .expect("боец ходит")
        .mp_per_hex;
    scene
        .try_body_mut(selected)
        .expect("боец на карте")
        .current_mp = Some(per_hex);
    let ((x, y), _) = H_HOUSE_HEX_POINTS[0];
    move_mouse(&mut scene, &mut ctx, x, y);
    let (text, colour) = scene.cursor_hint_lines()[0]
        .clone()
        .expect("нехватка обязана быть показана");
    let value: i32 = text.parse().expect("число");
    assert!(value < 0, "нехватка отрицательна: {text}");
    assert_eq!(colour, crate::logic::cursors::HINT_REFUSAL);
}

/// YOLO «вне боя без цены хода» (`port.yolo.peace_hide_move_cost`): с галкой вне боя строки цены нет, в бою есть; без галки цена есть в обоих режимах, как у оригинала.
/// Мутация: убрать проверку боевого режима в `move_price_line` — краснеет ветка «в бою с галкой».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_peace_hide_move_cost_option_hides_the_price_only_out_of_combat() {
    use crate::core::config::YOLO_PEACE_HIDE_MOVE_COST_KEY;
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let ((x, y), target_hex) = H_HOUSE_HEX_POINTS[0];
    move_mouse(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.cursor_target_hex(), Some(target_hex));
    assert_eq!(scene.cursor.manager, CursorManager::Move);
    for (option, combat, shown) in [
        (false, false, true),
        (false, true, true),
        (true, false, false),
        (true, true, true),
    ] {
        set_test_flag(YOLO_PEACE_HIDE_MOVE_COST_KEY, Some(option));
        scene.debug_pin_combat_mode(Some(combat));
        assert_eq!(
            scene.cursor_hint_lines()[0].is_some(),
            shown,
            "галка {option}, бой {combat}"
        );
    }
    set_test_flag(YOLO_PEACE_HIDE_MOVE_COST_KEY, None);
}

/// Двойной клик по гексу ≙ `ActivityInputManager` (`sub_569E80` → режим `2` → `sub_4507D0`/`sub_450130`): второй клик пары, пришедший ВО ВРЕМЯ ходьбы, доигрывает путь за кадр. Одиночный клик (контроль) ходьбу не ускоряет и закрывает мгновенный режим насовсем.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_during_a_walk_finishes_it_at_once() {
    let ((x, y), target_hex) = H_HOUSE_HEX_POINTS[0];
    for double in [false, true] {
        let Some(mut scene) = h_house_with_a_mouse() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = silent_ctx(&sound, &text);
        scene.debug_pin_combat_mode(Some(false));
        let selected = scene.world.selected.expect("вход на карту выделяет бойца");

        jittery_click(&mut scene, &mut ctx, x, y);
        assert!(scene.is_moving(), "первый клик отправил бойца идти");
        let route = scene.movement.active[0].body.path().len();
        assert!(route > 2, "маршрут слишком короткий для замера: {route}");
        scene.tick(Duration::from_millis(16), &mut ctx);
        assert!(scene.is_moving(), "за кадр такой путь не проходится");

        // Пара: второй клик в пределах окна и допуска. Контроль — второй клик ДАЛЕКО (другая точка): не пара.
        if double {
            jittery_click(&mut scene, &mut ctx, x, y);
        } else {
            jittery_click(&mut scene, &mut ctx, x + 40, y + 40);
        }
        scene.tick(Duration::from_millis(16), &mut ctx);
        if double {
            assert!(
                !scene.is_moving(),
                "двойной клик во время ходьбы обязан доиграть её за кадр"
            );
            assert_eq!(scene.body(selected).hex, target_hex, "и боец стоит на цели");
        } else {
            assert!(
                scene.is_moving(),
                "одиночный клик ходьбу не ускоряет (ввод во время активности игнорируется)"
            );
        }
    }
}

/// Подпись имени по `Tab` едет с бегущим телом, а не стоит на клетке старта: `placement.position` дописывается только по прибытии.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_tab_name_label_follows_a_walking_body() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_pin_combat_mode(Some(false));
    let selected = scene.world.selected.expect("вход на карту выделяет бойца");
    scene.ensure_font(crate::level::banners::FONT);
    scene.input.pressed.tab = true;
    let label_of = |scene: &GameScene| {
        scene
            .banner_overlays_inner(800, 600, true)
            .into_iter()
            .find(|(index, ..)| *index == selected)
            .map(|(_, _, _, x, y)| (x, y))
    };
    let before = label_of(&scene).expect("подпись бойца в кадре до хода");
    let ((x, y), _) = H_HOUSE_HEX_POINTS[0];
    jittery_click(&mut scene, &mut ctx, x, y);
    assert!(scene.is_moving());
    for _ in 0..30 {
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
    assert!(scene.is_moving(), "боец ещё в пути");
    let during = label_of(&scene);
    assert_ne!(
        during,
        Some(before),
        "подпись обязана ехать с телом, а не стоять на клетке старта"
    );
}

/// Точка экрана 800×600, где луч мыши (настоящее событие движения) попадает в тело `target`: проекция груди, затем спираль по соседним пикселям. `None` — тела в кадре нет.
fn a_screen_point_on_body(
    scene: &mut GameScene,
    ctx: &mut SceneCtx<'_>,
    target: usize,
) -> Option<(i32, i32)> {
    let view_projection = scene.rig.camera.view_projection_matrix(800.0 / 600.0);
    let position = scene.body(target).position;
    let chest = Vec3::new(position[0], position[1], position[2] + 1.0);
    let (cx, cy) = crate::level::banners::project(&view_projection, chest, 800, 600)?;
    let (cx, cy) = (cx as i32, cy as i32);
    for radius in 0..12 {
        for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1)] {
            let (x, y) = (cx + dx * radius * 3, cy + dy * radius * 3);
            move_mouse(scene, ctx, x, y);
            if matches!(scene.cursor.pick, Some(Pick::Body { id, .. }) if id as usize == target) {
                return Some((x, y));
            }
        }
    }
    None
}

/// Аптечка в руке, курсор над ВРАГОМ: менеджер — атака (`sub_573360`, враждебная ветка), но его `test` (`sub_561730` → посетитель человека `sub_571250`, ветка `push 0x7ff`) ОТКАЗЫВАЕТ: картинка `CT_CANNOTATTACK` (код 11), первая строка — красная `gf_not_for_attack` с именем аптечки, и клик не вызывает `sub_568EB0` (`sub_570DA0` обнуляет менеджер): ни кода `0x2A` (реплики «атакую»), ни выстрела. Контроль: тот же жест с оружием в руке даёт `CanAttack` и код `0x2A`.
/// Мышь настоящими событиями, клик с дрожанием. Мутация: убрать проверку [`GameScene::attack_item_refusal`] из клика — краснеет «реплика атаки»; из [`GameScene::cursor_kind`] — краснеет вид.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_medikit_in_hand_over_an_enemy_refuses_the_attack_cursor_and_says_nothing() {
    for armed_with_medikit in [false, true] {
        let Some(mut scene) = h_house_with_a_mouse() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = silent_ctx(&sound, &text);
        scene.debug_pin_combat_mode(Some(false));
        let player = scene.world.selected.expect("вход на карту выделяет бойца");
        let hostile = scene
            .body_numbers()
            .find(|&number| number != player && scene.debug_hostile_between(player, number))
            .expect("h_house сажает враждебное игроку тело");
        // Враг — на гекс рядом с бойцом (кольца 1–2), чтобы попасть в кадр стартовой камеры; берётся первый, где луч мыши ловит именно его, а не бойца перед ним.
        let player_hex = scene.body(player).hex;
        let candidates: Vec<usize> = {
            let grid = scene.world.grid.as_ref().expect("сетка");
            let (x, y) = grid.coords(player_hex).expect("гекс бойца");
            let ring1: Vec<(usize, usize)> = (0..6)
                .filter_map(|direction| hex::neighbour(x, y, direction))
                .collect();
            ring1
                .iter()
                .flat_map(|&(nx, ny)| {
                    std::iter::once((nx, ny))
                        .chain((0..6).filter_map(move |d| hex::neighbour(nx, ny, d)))
                })
                .filter_map(|(nx, ny)| grid.index(nx, ny))
                .filter(|&hex| hex != player_hex)
                .collect()
        };
        // Туман прячет от луча невидимых чужих: враг рядом — значит, замечен.
        scene.sighting.drawn_marks.insert(hostile);
        let mut point = None;
        for hex in candidates {
            assert!(scene.debug_teleport_body(hostile, hex));
            if let Some(found) = a_screen_point_on_body(&mut scene, &mut ctx, hostile) {
                point = Some(found);
                break;
            }
        }
        let (x, y) = point.expect("враг рядом с бойцом не попал под луч мыши ни на одном гексе");
        if armed_with_medikit {
            assert!(scene.debug_arm_medikit(player, "standart_medikit", None));
        } else {
            assert!(
                scene
                    .active_item_slot(player, crate::logic::carried::class::WEAPON)
                    .is_some(),
                "контроль: у бойца h_house в руке оружие"
            );
        }

        // Предмет в руке курсор не двигает: точка та же, кадр пересчитать.
        move_mouse(&mut scene, &mut ctx, x, y);
        assert_eq!(
            scene.cursor.manager,
            CursorManager::Attack,
            "над врагом менеджер атаки и с аптечкой (sub_573360)"
        );
        let hint = scene.cursor_hint_lines()[0].clone();
        if armed_with_medikit {
            assert_eq!(
                scene.cursor_kind(),
                crate::logic::cursors::CursorKind::CannotAttack,
                "с аптечкой курсор «атаковать нельзя» (код 11)"
            );
            let (line, colour) = hint.expect("строка отказа");
            assert_eq!(colour, crate::logic::cursors::HINT_REFUSAL);
            assert!(
                !line.contains("%s") && line != scene.body(hostile).display_name,
                "первая строка — отказ gf_not_for_attack с именем предмета, а не имя цели: {line:?}"
            );
        } else {
            assert_eq!(
                scene.cursor_kind(),
                crate::logic::cursors::CursorKind::CanAttack
            );
        }

        let _ = scene.debug_drain_bus_log();
        jittery_click(&mut scene, &mut ctx, x, y);
        let ordered = scene.debug_drain_bus_log().into_iter().any(|entry| {
            entry.bus == BusKind::Entity
                && entry.sender == Some(player)
                && entry.code == EntityEvent::ATTACK_ORDERED.raw()
        });
        assert_eq!(
            ordered, !armed_with_medikit,
            "armed_with_medikit={armed_with_medikit}: код 0x2A (реплика «атакую») — только с оружием"
        );
    }
}

/// `H` — удерживаемая клавиша взлома, не переключатель: у оригинала её читает только массив удержания (`byte_70DCAB`, `DIK_H 0x23`) в предикате `hack()` адвайзера, а липкий бит `4` взводит кнопка HUD (`sub_56DEE0`, команда `2` → `sub_56B700`). Обработчик клавиш `sub_56A420` бит только СНИМАЕТ — по `Esc`, раньше снятия выбора.
/// Краснеет на прежнем поведении: нажатие `H` взводило липкий бит, и курсор взлома оставался после отпускания.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hack_cursor_lasts_only_while_h_is_held_and_esc_drops_the_sticky_bit_first() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    let hero = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    assert!(scene.debug_select(hero));
    let hack_now = |scene: &GameScene| {
        crate::logic::cursor_manager::adviser(scene.input.held_keys, scene.sticky_modes()).hack
    };

    scene.on_event(key_event(KeyCode::KeyH, true), &mut ctx);
    assert!(hack_now(&scene), "зажатая `H` даёт курсор взлома");
    assert!(
        !scene.debug_hack_mode(),
        "липкий бит нажатие `H` не трогает"
    );
    scene.on_event(key_event(KeyCode::KeyH, false), &mut ctx);
    assert!(!hack_now(&scene), "отпустил `H` -- курсор взлома ушёл");

    // Липкий бит — кнопка HUD; `Esc` снимает его, выбор остаётся до следующего `Esc`.
    scene.toggle_hack_mode();
    assert!(hack_now(&scene));
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(!scene.debug_hack_mode(), "`Esc` снял липкий взлом");
    assert_eq!(
        scene.world.selected,
        Some(hero),
        "выбор снимает только следующий `Esc`"
    );
}
