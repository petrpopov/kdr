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

// п.13-хвост аудита — отказная картинка ходового курсора (CT_CANNOTMOVE).

/// `sub_563700` пишет код `9` (`CT_CANNOTMOVE`) в снимок курсора ПЕРВЫМ делом — ветки
/// приёма перекрывают его кодом `8`. Порт повторяет ровно эту грань: над клеткой без
/// единого проходимого ребра (рамка карты, запечатанный контейнер) ходовой курсор —
/// «нельзя»; над открытой — «можно».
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

/// **L3б** (живой прогон 2026-08-19, находка 5): уход фокуса окна снимает `Shift`.
///
/// Владелец выходит из запертого указателя через `Cmd`+`Tab`; отпускание уходит в чужое окно и
/// до сцены не доходит вовсе. Здесь чистился только [`PressedKeys`], а
/// [`crate::logic::cursor_manager::HeldKeys`] оставался как был — каждый следующий клик по
/// карте становился `Rotate` (`[ДИЗ]` `sub_56DCB0`), и в лог падало «поворот курсором ещё не
/// подключён» на каждый клик.
///
/// Тест сторожит ОБА массива: мутант, чистящий один из них, его не переживёт.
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

/// Портовая добавка: `Cmd` (Super) — второй физический источник `use_`
/// (`HeldKeys::logo`). Оба входа обязаны работать: и ребро клавиши
/// (`KeyCode::SuperLeft`/`SuperRight`), и полный стейт платформы
/// (`UiEvent::Modifiers { logo }`), который один не протухает при возврате фокуса.
/// Владелец привык к `Cmd`+клику из Wine-запусков оригинала (мак-драйвер Wine
/// доставляет `Cmd` как `VK_MENU`); родной модификатор оригинала — Alt (`sub_56DCE0`).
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
