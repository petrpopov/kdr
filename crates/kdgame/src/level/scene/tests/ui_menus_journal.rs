//! Тесты сцены: внутриигровое меню, журнал, клики по экранам.

use super::*;

/// Выдвижная лента, три ступени `GameScreen::MessageWindow`: конструктор `sub_463200` оставляет окно утопленным (`f24 = f22`), первый пост `sub_56E350` поднимает его на пол-окна (7 строк), правый столбик и `Num ±` ходят полушагами с клампами (`sub_464BA0`/`sub_4647A0`), стрелки самого листа крутят текст ПОСТРОЧНО (`sub_465BD0`: `+220`, шаг 1). Новая строка прижимает читателя к свежим (`sub_464590`: `+220` с кодом 3): после катсцены строка «Синдикат - Игрок - враги» вытеснялась из окна, стрелки листают её обратно.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_message_pane_draws_out_walks_two_steps_and_scrolls_by_line() {
    let mut scene = real_level("h_sandbox");
    scene.debug_clear_messages();
    use crate::level::hud::HudAction;
    let window = |scene: &GameScene| -> Vec<String> { scene.debug_message_window().to_vec() };

    // Утопленная лента показывает ничего; первый пост поднимает её на пол-окна.
    assert_eq!(scene.debug_message_extent(), "hidden");
    assert!(window(&scene).is_empty());
    for i in 0..20 {
        scene.post_message(format!("строка {i}"));
    }
    assert_eq!(scene.debug_message_extent(), "half");
    // Полёт `sub_467620`: 132 px / 144.96 px/s ≈ 0.91 c. Кадр прогона — 50 мс (7.248 px/кадр): первый кадр — начало пути (лист почти утоплен), после 19 кадров — полная пол-лента.
    assert_eq!(scene.debug_message_extent_px(), 0, "лёт ещё не начался");
    kdr112_run_frames(&mut scene, 1);
    assert!(
        (1..132).contains(&scene.debug_message_extent_px()),
        "первый шаг полёта, а не мгновенная ступень"
    );
    kdr112_run_frames(&mut scene, 18);
    assert_eq!(scene.debug_message_extent_px(), 132, "пол-окна доплыло");
    assert_eq!(
        window(&scene),
        (13..20).map(|i| format!("строка {i}")).collect::<Vec<_>>(),
        "пол-окна = 7 строк, прижато к свежим"
    );

    // Верхняя зона правого столбика / `Num +`: полшага к развёрнутому — все 16 строк.
    scene.run_hud_action(HudAction::ExpandMessages);
    assert_eq!(scene.debug_message_extent(), "open");
    assert_eq!(
        window(&scene),
        (4..20).map(|i| format!("строка {i}")).collect::<Vec<_>>()
    );
    scene.run_hud_action(HudAction::ExpandMessages);
    assert_eq!(
        scene.debug_message_extent(),
        "open",
        "кламп f21: выше развёрнутого ступени нет"
    );

    // Нижняя зона / `Num −`: полшага вниз — снова пол-окна, ещё полшага — утоплена.
    scene.run_hud_action(HudAction::CollapseMessages);
    assert_eq!(scene.debug_message_extent(), "half");
    assert_eq!(
        window(&scene),
        (13..20).map(|i| format!("строка {i}")).collect::<Vec<_>>()
    );
    scene.run_hud_action(HudAction::CollapseMessages);
    assert_eq!(scene.debug_message_extent(), "hidden");
    assert!(window(&scene).is_empty(), "утопленная лента пуста");
    scene.run_hud_action(HudAction::CollapseMessages);
    assert_eq!(
        scene.debug_message_extent(),
        "hidden",
        "кламп f22: ниже утопленного ступени нет"
    );

    // Обратно вверх из утопленной — снова рабочая пол-лента.
    scene.run_hud_action(HudAction::ExpandMessages);
    assert_eq!(scene.debug_message_extent(), "half");

    // Построчный скролл: 20 − 7 = 13 строк до самых старых, кламп за потолком.
    for _ in 0..13 {
        scene.run_hud_action(HudAction::ScrollMessagesUp);
    }
    assert_eq!(
        window(&scene),
        (0..7).map(|i| format!("строка {i}")).collect::<Vec<_>>()
    );
    scene.run_hud_action(HudAction::ScrollMessagesUp);
    assert_eq!(
        window(&scene).first().map(String::as_str),
        Some("строка 0"),
        "кламп: за самые старые не уйти"
    );

    // Новая строка ПРИЖИМАЕТ читателя к свежим (`sub_464590`), откуда бы он ни листал.
    scene.post_message("строка 20");
    assert_eq!(
        window(&scene).last().map(String::as_str),
        Some("строка 20"),
        "scroll сброшен — окно на самых свежих"
    );
    // Вниз — снова по строке, до упора в свежие.
    for _ in 0..10 {
        scene.run_hud_action(HudAction::ScrollMessagesDown);
    }
    assert_eq!(
        window(&scene),
        (14..21).map(|i| format!("строка {i}")).collect::<Vec<_>>(),
        "кламп: ниже свежих не уйти"
    );
}

/// Точка, где HUD отвечает `HudHit::Monitor(panel)` — тот же «сначала разложи, потом скан», что у [`Self::find_widget_point`].
fn find_monitor_point(hud: &crate::level::hud::Hud, panel: usize) -> Option<(i32, i32)> {
    let mut point = None;
    'scan: for y in (0..600).step_by(4) {
        for x in (0..800).step_by(4) {
            if matches!(hud.hit_test(x, y), Some(crate::level::hud::HudHit::Monitor(index)) if index == panel)
            {
                point = Some((x, y));
                break 'scan;
            }
        }
    }
    point
}

/// `sub_4654D0` код 2 (отпускание ПКМ, `0x70DA64`) → `sub_56E0A0` case 2 → `sub_550850`: отпущенная над ПАНЕЛЬЮ БОЙЦА правая кнопка открывает инвентарь ЭТОГО бойца. Выделение порт меняет сам (инвентарь порта привязан к выделенному), см. [`GameScene::handle_hud_right_click`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_right_button_released_over_a_squad_panel_opens_that_fighters_inventory() {
    let mut scene = real_h_house();
    quiet_after_load();
    let rows = scene.hud_state().monitors;
    assert!(
        !rows.is_empty(),
        "h_house must put a body in the squad stack"
    );
    let target = rows[0].body;
    // Выделение снято Esc-каскадом: панель обязана открыть инвентарь ИМЕННО своего бойца, а не того, кто был выделен до клика (его просто нет).
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.selected(), None, "Esc clears the selection");

    lay_out_hud_for_clicks(&mut scene);
    let (x, y) = find_monitor_point(scene.ui.hud.as_ref().expect("h_house builds a HUD"), 0)
        .expect("panel 0 must be hit-testable at 800x600");
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((x as f32, y as f32));
    scene.on_event(right_mouse_event(true), &mut ctx);
    scene.on_event(right_mouse_event(false), &mut ctx);

    assert_eq!(
        scene.selected(),
        Some(target),
        "ПКМ по панели выделяет бойца этой панели"
    );
    assert_eq!(
        scene.ui.screens.current(),
        crate::logic::screens::GameScreenState::Inventory,
        "и открывает его инвентарь (sub_56E0A0 case 2 -> sub_550850)"
    );
}

/// `sub_4654D0` → `sub_56E0A0`: одинарный ЛКМ по панели бойца (код 1) только выделяет, двойной (`0x70DA78`, код 3) ведёт камеру к нему (`sub_52B850`, `0.2f`). Клики — с дрожанием мыши между нажатием и отпусканием.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_on_a_squad_panel_brings_the_camera_to_that_fighter() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    lay_out_hud_for_clicks(&mut scene);
    let (x, y) = find_monitor_point(scene.ui.hud.as_ref().expect("h_house builds a HUD"), 0)
        .expect("panel 0 must be hit-testable at 800x600");

    let press_release = |scene: &mut GameScene, ctx: &mut SceneCtx<'_>| {
        move_mouse(scene, ctx, x, y);
        scene.on_event(mouse_event(true), ctx);
        move_mouse(scene, ctx, x + 1, y + 1);
        scene.on_event(mouse_event(false), ctx);
        move_mouse(scene, ctx, x, y);
    };
    press_release(&mut scene, &mut ctx);
    assert!(
        !scene.camera().is_flying(),
        "одинарный клик по панели только выделяет: камера на месте (код 1)"
    );
    press_release(&mut scene, &mut ctx);
    assert!(
        scene.camera().is_flying(),
        "двойной клик по панели ведёт камеру к бойцу (код 3, sub_52B850)"
    );
}

/// Зажатая клавиша камеры при открытии меню не залипает. Оверлей съедает оба ребра каждой клавиши (`Self::pump_ingame_menu`), поэтому ребро `Released` клавиши, уже зажатой к моменту `M`, не доходило до `PressedKeys::set`, а [`GameScene::drive_camera_input`] идёт ВЫШЕ паузы в [`GpuScene::tick`]: камера ехала, пока меню открыто, и после закрытия — до повторного нажатия и отпускания той же клавиши. [`GameScene::open_ingame_menu`] теперь сбрасывает зажатое — то, что оригинал получает даром от живого `byte_70DC88` DirectInput. Меряются обе стороны: та же последовательность без меню камеру действительно двигает, так что зелёный тест не может означать «камера не движется вовсе».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_camera_key_released_under_the_open_menu_does_not_stay_stuck() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    // Ровно по центру: краевой скролл — второй, независимый способ движения камеры (`camera_input::camera_commands` шаг 3), и мерить нужно не его.
    scene.input.cursor_screen = Some((400.0, 300.0));
    let frame = Duration::from_millis(16);

    // Открывающее движение камеры (`squad_introduced`) — ПОЛЁТ (`Cameraman::MoveTo`, 0.2 с), на один кадр не садится. Кроме него вид двигает `first_scene_act` из `__sys.act:45` на `h_house` (кампания открывается на этой карте): два `camfocus` по 0.5 с и `camfollow` на ~2.5 с скриптового времени. «Покой» значит «очередь актов пуста И ничего не в воздухе», а не «прошло 40 кадров» (фиксированное число кадров сделало бы тест гонкой с кампанией).
    // Граница 4000 кадров ИЗМЕРЕНА: когда `run`/`runz` стали ходить телами, вступительная сцена успокаивается за 1610 кадров (16 мс, ~26 с скриптового времени: три пробега плюс `wait(1) + wait(1) + wait(3)`); 1200 обрезало её посреди ходьбы. Граница конечна нарочно: так «сцена зависла» становится провалом, а не зависанием.
    // Сцена ГОВОРИТ, и каждая реплика ждёт игрока (`PoL::SayAct` не возвращается из `update`, пока открыто окно): цикл подтверждает нажатие, иначе упёрся бы в первую же реплику — что и доказывает, что окно работает.
    for _ in 0..4000 {
        scene.tick(frame, &mut ctx);
        if scene.say_line().is_some() {
            scene.on_event(key_event(KeyCode::Space, true), &mut ctx);
        }
        let quiet = crate::logic::pol::runtime::peek(|campaign| campaign.queue().is_empty())
            .unwrap_or(true);
        if quiet && !scene.rig.camera.is_flying() {
            break;
        }
    }
    assert!(
        crate::logic::pol::runtime::peek(|campaign| campaign.queue().is_empty()).unwrap_or(true),
        "the opening scene never finished -- the measurement below would race it"
    );
    let idle = scene.rig.camera.pose();
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.rig.camera.pose(),
        idle,
        "an idle level must not move its own camera -- otherwise nothing below measures keys"
    );

    // Сторона один: без меню клавиша двигает камеру, отпускание останавливает.
    scene.on_event(key_event(KeyCode::ArrowUp, true), &mut ctx);
    scene.tick(frame, &mut ctx);
    let driven = scene.rig.camera.pose();
    assert_ne!(driven, idle, "`ArrowUp` must pan the camera");
    scene.on_event(key_event(KeyCode::ArrowUp, false), &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.rig.camera.pose(),
        driven,
        "the release must stop the pan"
    );

    // Сторона два: та же клавиша, зажатая через открытие меню.
    scene.on_event(key_event(KeyCode::ArrowUp, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(scene.shell.options.is_some(), "`M` opens the menu");
    let under_menu = scene.rig.camera.pose();
    scene.tick(frame, &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.rig.camera.pose(),
        under_menu,
        "the camera must not drive while the menu is up"
    );

    // Отпускание попадает на оверлей и съедается — это и оставляло клавишу залипшей. Затем `Esc` закрывает меню, и уровень снова живой.
    scene.on_event(key_event(KeyCode::ArrowUp, false), &mut ctx);
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.shell.options.is_none(), "`Esc` closes the menu");
    let after_close = scene.rig.camera.pose();
    scene.tick(frame, &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.rig.camera.pose(),
        after_close,
        "...and must not drive after it closes either"
    );
    // Уровень не просто заморожен: новое нажатие работает.
    scene.on_event(key_event(KeyCode::ArrowUp, true), &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_ne!(
        scene.rig.camera.pose(),
        after_close,
        "a key pressed after the menu closed must still drive the camera"
    );
}

/// Пауза на двух независимых счётчиках и с обеих сторон: [`World::clock_seconds`] ≙ `dword_70D960` (накопитель, по которому сэмплируются все анимации, эффекты и ореолы) и [`TurnState::counter`] (растёт на каждый `TurnEvent::Started`, то есть на каждый отданный кольцом ход). С `autoturn` ход игрока возвращается каждый кадр, бегущий уровень гоняет ходы со скоростью тика, а на паузе не может вовсе — это и есть `*out = 0` у `FormMgr::pump`, «ход не завершён».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_open_menu_freezes_the_clock_and_the_turn_ring_but_not_the_frame() {
    // Пауза меню меряется на пустой очереди: иначе после закрытия меню гейт хода держал бы кольцо до конца вступительной сцены ([`install_triggerless_campaign`]).
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.set_clock_seconds(0.0);
    // Открывается ДО включения `autoturn` нарочно: `autoturn` отдаёт ход игрока компьютерной стороне, а компьютерный ход поднимает занавес скрытого движения, над которым `open_ingame_menu` не открывается вовсе.
    scene.open_ingame_menu();
    assert!(scene.shell.options.is_some());
    scene.turn.autoturn = true;
    let frozen_turns = scene.turn.counter;

    // Пауза: ни один счётчик не движется, сколько бы кадров ни прошло, а сцена всё равно просит перерисовку — мир вокруг рамки 471×420 продолжает рендериться.
    for _ in 0..4 {
        assert!(matches!(
            scene.tick(Duration::from_millis(250), &mut ctx),
            SceneCmd::Redraw
        ));
    }
    assert_eq!(scene.world.clock_seconds, 0.0);
    assert_ne!(
        scene.world.clock_seconds, 1.0,
        "four 250 ms frames went nowhere"
    );
    assert_eq!(scene.turn.counter, frozen_turns);

    // Закрытие запускает оба снова ровно с того места, где они стояли.
    scene.close_ingame_menu();
    assert!(matches!(
        scene.tick(Duration::from_millis(250), &mut ctx),
        SceneCmd::Redraw
    ));
    // Часы идут кадрами по 250 мс; `>=` оставлен с запасом на любые дополнительные кадры хода ИИ.
    assert!(scene.world.clock_seconds >= 0.25);
    assert!(
        scene.turn.counter > frozen_turns,
        "a running level with `autoturn` hands the turn on every frame"
    );
}

/// `back` (`+120`) — это `controller->slot1()` и ничего больше: уровень возвращается без изменений.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_back_button_closes_the_menu_and_returns_to_the_level() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    assert!(scene.shell.options.is_some());

    let command = click_interface(&mut scene, &mut ctx, BACK_BUTTON.0, BACK_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(!matches!(command, SceneCmd::Switch(_)));
    assert!(scene.shell.options.is_none(), "`back` closes the menu");
    assert_eq!(scene.level.name, "h_house", "and stays on the level");
}

/// Тот же `back`, но как ведёт РУКА: курсор двигается между нажатием и отпусканием. [`click_interface`] выше ставит `cursor_screen` и шлёт два ребра кнопки без промежутка — жест, которого игрок сделать не может: реальная мышь всегда шлёт `CursorPosition` пару раз, пока кнопка зажата. Этот путь отдавал диалогу зашитое «кнопка поднята» (`OptionsScreenView::on_mouse_move(x, y)`), оно роняло нажатую кнопку в `Hover`, а `Hotspot::on_release` срабатывает только из `Pressed`: в шипнутой сборке в меню нельзя было кликнуть НИЧЕГО, а все тесты оставались зелёными.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ingame_menu_back_button_survives_a_pixel_of_tremor() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.input.frame_size = (800, 600);
    let (x, y) = BACK_BUTTON;
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    assert!(
        scene.input.mouse.left,
        "the press has to be latched before the overlay is fed"
    );
    assert!(
        scene
            .shell
            .options
            .as_ref()
            .expect("the menu is up")
            .any_button_held(),
        "the press reached the dialog"
    );
    // Дрожь: один физический пиксель, кнопка зажата.
    scene.on_event(at(x + 1, y), &mut ctx);
    assert!(
        scene
            .shell
            .options
            .as_ref()
            .expect("the menu is up")
            .any_button_held(),
        "a move with the button HELD must not un-press it"
    );
    let command = scene.on_event(mouse_event(false), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(!matches!(command, SceneCmd::Switch(_)));
    assert!(
        scene.shell.options.is_none(),
        "`back` closes the menu after a tremor"
    );
    assert_eq!(scene.level.name, "h_house", "and stays on the level");
}

/// `M` → тянем слайдер → `back` → `M` снова показывает слайдер ТАМ, ГДЕ ЕГО ПОТЯНУЛИ: `sub_465160` строит дочерний диалог один раз («создать, если нужно»), `back` — `controller->slot1()`, который ставит `active := false` и ничего больше (ни `Apply`, ни `Revert`, `dirtyNew` остаётся). Порт ронял весь объект при закрытии, и каждая неприменённая правка, открытая вкладка и выбранный совет дня умирали вместе с ним.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ingame_settings_dialog_is_built_once_and_parked_not_rebuilt() {
    let mut scene = real_h_house();
    scene.open_ingame_menu();
    // `marks` (запись 0) — чекбокс на вкладке, на которой диалог открывается; переключаем без `ok`.
    let rect = scene
        .shell
        .options
        .as_ref()
        .expect("the menu is up")
        .control_rect(0)
        .expect("the `marks` checkbox");
    let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
    {
        let mut config = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let view = scene.shell.options.as_mut().expect("the menu is up");
        view.on_mouse_move(x, y, false, &config);
        view.on_mouse_down(x, y, &mut config);
        view.on_mouse_up(x, y, &mut config);
    }
    let staged = scene
        .shell
        .options
        .as_ref()
        .expect("the menu is up")
        .staged_value(0);

    scene.close_ingame_menu();
    assert!(scene.shell.options.is_none(), "the dialog is down...");
    assert!(scene.shell.parked_options.is_some(), "...but not destroyed");

    scene.open_ingame_menu();
    assert_eq!(
        scene
            .shell
            .options
            .as_ref()
            .expect("the menu is up again")
            .staged_value(0),
        staged,
        "⛔ the staged edit survives `back`: a rebuilt dialog would read the registry again"
    );
    assert!(
        scene.shell.parked_options.is_none(),
        "the parked object was taken, not cloned -- there is exactly ONE dialog"
    );
}

/// Обратная сторона правила: нажатие, УВЕДЁННОЕ с `back` и отпущенное в другом месте, ничего не закрывает — «мышь ушла с кнопки» не должна становиться кликом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_press_dragged_off_the_back_button_closes_nothing() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.input.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };
    scene.on_event(at(BACK_BUTTON.0, BACK_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    // Собственный левый верхний угол диалога: внутри рамки, ни на одной кнопке.
    scene.on_event(at(170, 96), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    let menu_state = if scene.shell.options.is_some() {
        "open"
    } else {
        "closed"
    };
    assert_ne!(
        menu_state, "closed",
        "a release off the button must not act"
    );
}

/// Вопрос, достигнутый через уровень, с той же дрожью: «нет» всё ещё отвечает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_exit_question_answers_no_after_a_pixel_of_tremor() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.input.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    let command = click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.questions.menu.is_some());

    scene.on_event(at(NO_BUTTON.0, NO_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(at(NO_BUTTON.0 + 1, NO_BUTTON.1), &mut ctx);
    let command = scene.on_event(mouse_event(false), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(
        scene.questions.menu.is_none(),
        "«нет» dismisses the question"
    );
    assert!(scene.shell.options.is_some(), "...and leaves the menu open");
    assert_eq!(scene.level.name, "h_house");
}

/// `exit` (`+116`) спрашивает сначала. Три отдельные проверки: вопрос появляется, `no` возвращает игрока в меню с целым уровнем, `yes` уходит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_exit_button_asks_before_it_leaves_the_level() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();

    // 1. `exit` поднимает вопрос и оставляет всё остальное на месте.
    let command = click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(
        scene.questions.menu.is_some(),
        "`exit` asks mm_exitfromgame"
    );
    assert!(
        scene.shell.options.is_some(),
        "the menu is still underneath"
    );
    assert_eq!(scene.level.name, "h_house");

    // 2. `no` снимает вопрос и возвращает мышь меню.
    let command = click_interface(&mut scene, &mut ctx, NO_BUTTON.0, NO_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(
        scene.questions.menu.is_none(),
        "`no` dismisses the question"
    );
    assert!(scene.shell.options.is_some(), "...and leaves the menu open");
    assert_eq!(scene.level.name, "h_house", "the level was not left");

    // 3. `yes` — единственное, что уходит с уровня вовсе.
    click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(scene.questions.menu.is_some());
    let command = click_interface(&mut scene, &mut ctx, YES_BUTTON.0, YES_BUTTON.1);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Canvas(_))),
        "`yes` ≙ OptionsScreen+160 := 1 -> GameScreen slot 12 -> tear the level down"
    );
    assert!(scene.shell.options.is_none());
    assert!(scene.questions.menu.is_none());
}

/// Второе место подъёма того же вопроса — подтверждение выхода из игры — слушает `Y`/`N` так же, как переход на уровень. {ДИЗ} `sub_477370`, слот 37 vtable `0x687C24`: `Y` (DIK `0x15`) пишет `+0x60 = 1`, `N` (DIK `0x31`) — `+0x60 = 0`, и лишь затем форма просит закрыться (`0x4773A7 cmp [esi+0x60], -1`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_menu_question_answers_to_y_and_n() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();

    // 1. `N`: вопрос снят, меню осталось, уровень цел.
    click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(
        scene.questions.menu.is_some(),
        "`exit` asks mm_exitfromgame"
    );
    // Тот же сторож, что у вопроса о переходе: два `cmp byte ptr` — две клавиши. `Esc` здесь особенно важен: без вопроса он ЗАКРЫВАЕТ меню, а под вопросом не должен делать ничего.
    for code in [
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Space,
        KeyCode::KeyL,
    ] {
        let command = scene.on_event(key_event(code, true), &mut ctx);
        assert!(
            matches!(command, SceneCmd::Continue),
            "{code:?} must be swallowed"
        );
        assert!(scene.questions.menu.is_some(), "{code:?} must not answer");
        assert!(
            scene.shell.options.is_some(),
            "{code:?} must not close the menu"
        );
    }
    let command = scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.questions.menu.is_none(), "`N` ≙ `+0x60 := 0`");
    assert!(scene.shell.options.is_some(), "...и меню осталось открытым");
    assert_eq!(scene.level.name, "h_house");

    // 2. `Y` — то же, что клик по `yes`: `OptionsScreen+160 := 1`, уровень снесён.
    click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(scene.questions.menu.is_some());
    let command = scene.on_event(key_event(KeyCode::KeyY, true), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Canvas(_))),
        "`Y` ≙ `+0x60 := 1` -> GameScreen slot 12 -> tear the level down"
    );
    assert!(scene.shell.options.is_none());
    assert!(scene.questions.menu.is_none());
}

/// ≙ `sub_466610(gameScreen, 8, 1)` при открытии и `(…, 8, 0)` при закрытии. Индекс 8 — [`crate::level::hud::MENU_BUTTON`], и [`crate::level::hud::BUTTONS`]`[8]` действительно пара `menu`/`menu_hot`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_huds_menu_button_lights_while_the_menu_is_open() {
    let mut scene = real_h_house();
    assert_eq!(
        crate::level::hud::BUTTONS[crate::level::hud::MENU_BUTTON].0,
        "menu"
    );
    let lit = |scene: &GameScene| {
        scene
            .ui
            .hud
            .as_ref()
            .expect("h_house loads a HUD")
            .toggle(crate::level::hud::MENU_BUTTON)
    };
    assert_eq!(lit(&scene), 0);

    scene.open_ingame_menu();
    assert_eq!(lit(&scene), 1, "the menu button lights on open");
    // Переживает целый кадр `Hud::sync`, чей путь снятия выделения гасит переключатель 8.
    let _ = scene.interface_overlay(800, 600);
    assert_eq!(lit(&scene), 1, "`sync` must not put the light out");

    scene.close_ingame_menu();
    assert_eq!(lit(&scene), 0, "and goes out on close");
    let _ = scene.interface_overlay(800, 600);
    assert_eq!(lit(&scene), 0);
}

/// Панель `TipOfTheDay`: режим 1 открывается на ней, текст берётся из шипнутого `Tips.txt` и реально попадает в кадр глиф-квадами внутри её региона.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_tip_panel_draws_a_shipped_hint_inside_its_own_region() {
    let mut scene = real_h_house();
    scene.open_ingame_menu();
    let frame = scene.interface_overlay(800, 600);

    // Виджет `tip` в `TipOfTheDay.txt` — `65,78,407,366`; с `(164, 90)` диалога это `229,168 .. 571,456`.
    let region = [229, 168, 571, 456];
    let glyphs: Vec<&crate::level::ui::UiQuad> = frame
        .quads
        .iter()
        .filter(|quad| quad.blend == crate::level::ui::UiBlend::Glyph)
        .filter(|quad| {
            quad.dst[0] >= region[0]
                && quad.dst[1] >= region[1]
                && quad.dst[2] <= region[2]
                && quad.dst[3] <= region[3]
        })
        .collect();
    assert!(
        glyphs.len() > 100,
        "the first shipped tip is 219 characters -- got {} glyph quads in the tip box",
        glyphs.len()
    );
    // Число выше заодно доказывает, что `mila_s` вообще загружен: гарнитуры, которой нет в `UiResources`, `UiBuilder::styled_text` записывает в `missing` и НИЧЕГО не рисует, так что незагруженный шрифт виден как ноль глифов, а не как странный текст. Зелёный: `65280` → `(0, 1, 0)`.
    assert_eq!(glyphs[0].color, [0.0, 1.0, 0.0, 1.0]);
    // Текст — первая запись шипнутого файла, а не заглушка.
    let tips = crate::logic::tips::Tips::load(&scene.level.assets).expect("Tips.txt");
    assert_eq!(tips.len(), 22);
    assert!(tips
        .get(0)
        .expect("22 tips")
        .starts_with("Если ваш персонаж"));
    assert_ne!(tips.get(0), Some("tip of the day"));

    // Другая сторона: при закрытом меню на кадре нет ничего от диалога.
    scene.close_ingame_menu();
    let bare = scene.interface_overlay(800, 600);
    let in_box = bare
        .quads
        .iter()
        .filter(|quad| quad.blend == crate::level::ui::UiBlend::Glyph)
        .filter(|quad| {
            quad.dst[0] >= region[0]
                && quad.dst[1] >= region[1]
                && quad.dst[2] <= region[2]
                && quad.dst[3] <= region[3]
        })
        .count();
    assert_eq!(in_box, 0, "nothing of the dialog survives closing it");
}

/// То же окно у ВТОРОГО модального слоя — внутриигрового меню ([`GameScene::pump_ingame_menu`]): один дефект, два входа; без этого теста починка одного выглядела бы достаточной.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shift_release_under_the_ingame_menu_does_not_stick() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    // `M` (DIK `0x32`): меню поверх уровня.
    scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(scene.shell.options.is_some(), "`M` opens the in-game menu");

    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(
        scene.input.pressed.shift,
        "a press under the menu latches too -- the device array does not care about forms"
    );
    scene.on_event(key_event(KeyCode::ShiftLeft, false), &mut ctx);
    assert!(!scene.input.pressed.shift, "...and so does the release");
    assert!(!scene.input.held_keys.shift);
}

// Журнал по кнопке J.

/// Текст текстового виджета загруженного экрана — то, что [`Self::sync_in_game_screens`] положил в последний кадр.
fn screen_text(scene: &GameScene, screen: &str, widget: &str) -> String {
    use crate::logic::interface::Body;
    let body = &scene
        .ui
        .in_game_screens
        .get(screen)
        .unwrap_or_else(|| panic!("экран {screen} не загружен"))
        .widget(widget)
        .unwrap_or_else(|| panic!("виджет {screen}/{widget} не найден"))
        .body;
    match body {
        Body::Text(style) => style.text.clone(),
        Body::TextBox(box_) => box_.style.text.clone(),
        other => panic!("виджет {screen}/{widget} не текстовый: {other:?}"),
    }
}

/// Квестовый лог кампании и тексты его тем — то же чтение через `peek`, что делает экран.
fn quest_log_snapshot() -> (usize, Vec<(String, String)>) {
    crate::logic::pol::runtime::peek(|runtime| {
        let diary = runtime.journal().diary();
        let texts: Vec<(String, String)> = diary
            .themes()
            .map(|theme| {
                let entry = diary
                    .entries_of(theme.id)
                    .next()
                    .map_or(String::new(), |entry| entry.text.clone());
                (theme.text.clone(), entry)
            })
            .collect();
        (texts.len(), texts)
    })
    .unwrap_or((0, Vec::new()))
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_j_opens_the_journal_and_escape_returns_to_the_tactical_layer() {
    use crate::logic::screens::GameScreenState;
    let mut scene = real_h_house();
    quiet_after_load();
    assert!(
        scene.ui.in_game_screens.contains_key("JournalScreen"),
        "JournalScreen.txt must load, or `open_screen` refuses and this measures nothing"
    );
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Journal);

    // Закрытие кнопкой `power` — тот же `open_screen(None)` ([`Self::handle_screen_widget`]): `power` — «выход из журнала» у оригинала, общий список кнопок закрытия экранов.
    scene.handle_screen_widget("JournalScreen", "power");
    assert_eq!(scene.ui.screens.current(), GameScreenState::None);

    // Esc — первый шаг каскада отмен, закрытие открытого экрана.
    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Journal);
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::None);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_journal_tab_shows_the_quest_log_and_navigates_it() {
    use crate::logic::screens::GameScreenState;
    install_start_game_records_only();
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    // Прокачать кампанию: `strigger start_game` (`__sys.act`, контекст `h_house`) кладёт свои `addrec(...)` в журнал в первый же тик, по одному пумпу за кадр.
    let frame = Duration::from_millis(16);
    for _ in 0..60 {
        scene.tick(frame, &mut ctx);
    }
    let (theme_count, themes) = quest_log_snapshot();
    assert!(
        theme_count >= 2,
        "start_game обязан наполнить журнал (3 addrec в __sys.act), а в нём {theme_count}"
    );

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Journal);
    // Вкладка `journal`: клик по кнопке-вкладке, как у игрока (J сам открывает новости, `591A70`, поэтому вкладку выбирает клик).
    scene.handle_screen_widget("JournalScreen", "journal");
    scene.input.frame_size = (800, 600);
    let _frame = scene.interface_overlay(800, 600);

    // Заголовок ТЕМЫ — в полосу `theme_name`, ТЕЛО записи — в широкое окно `content`; счётчик тем — в `theme_number`, записей в теме — в `entry_number`.
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}")
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "entry_number"), "01/01");
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_name"),
        themes[0].0
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "content"), themes[0].1);

    // `up` — следующая ТЕМА, запись сбрасывается на первую (`sub_5910A0`).
    scene.handle_screen_widget("JournalScreen", "up");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("02/{theme_count:02}")
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "content"), themes[1].1);

    // `down` — назад; `left`/`right` на единственной записи темы стоят на месте (модуль группы 1: любое смещение по кругу — та же запись).
    scene.handle_screen_widget("JournalScreen", "down");
    scene.handle_screen_widget("JournalScreen", "left");
    scene.handle_screen_widget("JournalScreen", "right");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}")
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "entry_number"), "01/01");

    // Граница тем: up до конца и ещё раз — ЗАЦИКЛИВАНИЕ на первую (оригинал: seek к началу группы, `sub_58CD00`).
    for _ in 0..theme_count - 1 {
        scene.handle_screen_widget("JournalScreen", "up");
    }
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("{theme_count:02}/{theme_count:02}")
    );
    assert_eq!(
        screen_text(&scene, "JournalSheet", "content"),
        themes[theme_count - 1].1
    );
    scene.handle_screen_widget("JournalScreen", "up");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}"),
        "next за концом -- возврат на первую тему (цикл), не кламп"
    );

    // Выбор переживает закрытие и повторное открытие: поля сериализуются с листом у оригинала (`sub_58E3C0`), сброс `open_screen` их не трогает; J открывает ЛИСТ НОВОСТЕЙ (`591A70` код 4 безусловно), поэтому вкладку journal выбираем кликом снова.
    scene.handle_screen_widget("JournalScreen", "down");
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::None);
    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    scene.handle_screen_widget("JournalScreen", "journal");
    let _frame = scene.interface_overlay(800, 600);
    // После цикла стоим на ПЕРВОЙ теме; `down` перед началом — проход до КОНЦА группы (`sub_58CD80`): последняя тема.
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("{theme_count:02}/{theme_count:02}"),
        "prev перед началом -- последняя тема (цикл), не кламп"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_empty_journal_shows_the_originals_blank_placeholders() {
    // Пустой квестовый лог — кампания без триггеров (`install_triggerless_campaign`), `addrec`-ов нет: журнал показывает заглушки оригинала — пустые тексты и литерал `00/00` (хвост `sub_591CE0`).
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    assert_eq!(
        quest_log_snapshot().0,
        0,
        "журнал пуст по договорённости шва"
    );

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    scene.handle_screen_widget("JournalScreen", "journal");
    scene.input.frame_size = (800, 600);
    let _frame = scene.interface_overlay(800, 600);

    assert_eq!(screen_text(&scene, "JournalSheet", "theme_name"), "");
    assert_eq!(screen_text(&scene, "JournalSheet", "content"), "");
    assert_eq!(screen_text(&scene, "JournalSheet", "theme_number"), "00/00");
    assert_eq!(screen_text(&scene, "JournalSheet", "entry_number"), "00/00");
}

/// Конструктор `sub_46F210` прячет виджеты редактора (`theme_edit`/`content_edit`/`ok`/`cancel` — хвост 0046F210_sub:148-152, SetVisible(0) слотом 17), поэтому hit_test их НЕ отдаёт. Раньше `content_edit` (тот же регион, что `content`, позже по таблице) крал ВСЕ клики по тексту квеста; здесь тот же замер на загруженной сцене.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_editor_widgets_are_hidden_and_do_not_steal_clicks() {
    let scene = real_h_house();
    let sheet = scene
        .ui
        .in_game_screens
        .get("JournalSheet")
        .expect("JournalSheet загружен");
    for name in ["theme_edit", "content_edit", "ok", "cancel"] {
        let widget = sheet.widget(name).expect("виджет редактора в таблице");
        assert!(
            !widget.visible,
            "{name} скрыт конструктором (sub_46F210), а он visible"
        );
    }
    // Центр `content` (113,134,599,422) в АВТОРСКИХ координатах листа (`Screen::hit_test` вычитает origin сам): hit_test возвращает `content`, а не `content_edit`.
    let hit = sheet.hit_test(356, 278).expect("клик по тексту");
    assert_eq!(hit.name, "content", "клик берёт content, не content_edit");
    // И по полосе заголовка: `theme_name` (133,83,426,98), а не накрывающий её `theme_edit`.
    let hit = sheet.hit_test(279, 90).expect("клик по полосе");
    assert_eq!(
        hit.name, "theme_name",
        "клик берёт theme_name, не theme_edit"
    );
}

// Полный журнал: реестр знаний и вкладка database.

/// Состояние статика-кнопки (0 норма / 1 зажата / 2 погашена) — то, чем подсвечиваются под-вкладки DatabaseSheet (`sub_471260` = SetState 1 активной, 0 остальным; `sub_470E40` гасит пустую — SetState 2).
fn screen_static_state(scene: &GameScene, screen: &str, widget: &str) -> usize {
    use crate::logic::interface::Body;
    let body = &scene
        .ui
        .in_game_screens
        .get(screen)
        .unwrap_or_else(|| panic!("экран {screen} не загружен"))
        .widget(widget)
        .unwrap_or_else(|| panic!("виджет {screen}/{widget} не найден"))
        .body;
    match body {
        Body::Static(art) => art.state,
        other => panic!("виджет {screen}/{widget} не статик: {other:?}"),
    }
}

/// Сколько предметов несёт тело (все группы) — для проверки «info не трогает инвентарь».
fn item_count(scene: &GameScene, index: usize) -> usize {
    scene.body(index).inventory.iter_items().count()
}

/// `give(database_organization)` кладёт ДЕВЯТЬ организаций в реестр знаний (архив сил, `0x70F5C4`) и НИ ОДНОГО предмета в инвентарь: `info(...)` вещи не создаёт (`{ДИЗ 0x53C890 case 11 → 0x53D3F0}`). Повторный give — дубль, реестр не растёт (`sub_56E5C0`: `Find` найден → `jne` мимо вставки). Записи приходят непрочитанными (бит 0 флагов = 1), свежая — в голове списка.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn give_with_a_database_set_files_the_knowledge_registry() {
    let mut scene = real_h_house();
    let backpack_before = squad_body(&scene);
    let items_before = item_count(&scene, backpack_before);

    scene.give("database_organization", None);
    let forces = scene
        .database
        .handbook
        .archive(crate::logic::handbook::Side::Forces);
    assert_eq!(
        forces.len(),
        9,
        "database_organization = 9 info(organization, ...)"
    );
    let names: Vec<&str> = forces.iter(0, 0).map(|n| n.sys_name.as_str()).collect();
    assert_eq!(
        names,
        [
            "securityservice",
            "crusaders",
            "army",
            "red_eye",
            "wild_cat",
            "htpd",
            "trade_coalition",
            "freehunters",
            "syndicate",
        ],
        "push-FRONT: итератор идёт от свежих к старым"
    );
    assert!(
        forces.iter(0, 0).all(|node| !node.is_read()),
        "все записи непрочитаны (флаги = 1)"
    );

    scene.give("database_organization", None);
    assert_eq!(
        scene
            .database
            .handbook
            .archive(crate::logic::handbook::Side::Forces)
            .len(),
        9,
        "дубль = no-op: ни новых записей, ни перетасовки"
    );
    let items_after = item_count(&scene, backpack_before);
    assert_eq!(
        items_before, items_after,
        "info(...) не создаёт инвентарных предметов"
    );
}

/// Вкладка database по J: архив сил непуст → зажата под-вкладка forces (первая непустая юнит-вкладка, `sub_5913A0` при активации), карточка первой записи темы «Частные» — Бар «Красный глаз» (свежая в голове), показ гасит «непрочитано», стрелки листают темы (left/right) и записи (up/down) с зацикливанием, пустые под-вкладки погашены и на клик не отвечают.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_database_tab_lists_the_collected_records_and_navigates_them() {
    use crate::logic::screens::GameScreenState;
    let mut scene = real_h_house();
    quiet_after_load();
    scene.give("database_organization", None);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Journal);
    // J открывает лист НОВОСТЕЙ (`591A70` код 4 безусловно); database — кликом вкладки, как у игрока.
    scene.handle_screen_widget("JournalScreen", "database");
    scene.input.frame_size = (800, 600);
    let _frame = scene.interface_overlay(800, 600);
    // Первая НЕПУСТАЯ юнит-вкладка — forces (индекс 2); остальные погашены (state 2 = SetState от `sub_470E40` при disable), forces зажата (state 1 = `sub_471260`).
    assert_eq!(
        screen_static_state(&scene, "DatabaseSheet", "forces"),
        1,
        "активная под-вкладка зажата"
    );
    assert_eq!(
        screen_static_state(&scene, "DatabaseSheet", "outfit"),
        2,
        "пустой архив — кнопка погашена"
    );
    assert!(
        !scene
            .ui
            .in_game_screens
            .get("DatabaseSheet")
            .and_then(|sheet| sheet.widget("outfit"))
            .expect("outfit есть на листе")
            .enabled,
        "пустой архив — кнопка не отвечает"
    );
    assert!(
        scene
            .ui
            .in_game_screens
            .get("DatabaseSheet")
            .and_then(|sheet| sheet.widget("forces"))
            .expect("forces есть на листе")
            .enabled
    );

    // Карточка первой записи первой темы: Частные → свежая (red_eye).
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Бар \"Красный глаз\"",
        "имя из locale2 (forces.red_eye.name)"
    );
    assert!(
        screen_text(&scene, "DatabaseSheet", "text")
            .starts_with("Бар фактически контролируется Синдикатом"),
        "описание из locale2 (forces.red_eye.description)"
    );
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "left"),
        "",
        "у сил карточка без статов (sub_592060 кладёт пустые left/right)"
    );
    assert_eq!(screen_text(&scene, "DatabaseSheet", "section"), "");
    let banner = "pictures/interface/Banners/Forces/red_eye.tga";
    assert!(
        scene.ui.resources.picture(banner).is_some(),
        "баннер карточки подгружен: {banner}"
    );
    let forces = crate::logic::handbook::Side::Forces;
    assert!(
        scene
            .database
            .handbook
            .archive(forces)
            .find(0, "red_eye")
            .expect("red_eye в реестре")
            .is_read(),
        "показ записи гасит «непрочитано» (sub_590DB0)"
    );

    // `up` — следующая тема «Правительственные», первая запись СБС (свежая в теме).
    scene.handle_screen_widget("JournalScreen", "up");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Служба Безопасности Системы (СБС)",
        "имя из locale2 (forces.securityservice.name), не колонка forces.txt"
    );
    // `right` — следующая запись темы: crusaders (архивный порядок) — «Крестоносцы».
    scene.handle_screen_widget("JournalScreen", "right");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(screen_text(&scene, "DatabaseSheet", "name"), "Крестоносцы");
    // `left` — назад по записям темы, к СБС.
    scene.handle_screen_widget("JournalScreen", "left");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Служба Безопасности Системы (СБС)"
    );
    // `down` — назад к «Частным» (позиция записи сбрасывается на первую).
    scene.handle_screen_widget("JournalScreen", "down");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Бар \"Красный глаз\""
    );
    // Цикл: down перед первой темой — последняя.
    scene.handle_screen_widget("JournalScreen", "down");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Служба Безопасности Системы (СБС)"
    );
    // Пустая под-вкладка на клик не отвечает: активной остаётся forces.
    scene.handle_screen_widget("JournalScreen", "outfit");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_static_state(&scene, "DatabaseSheet", "forces"),
        1,
        "клик по погашенной под-вкладке не переключает"
    );
}

/// Картинка вещи во вкладке `outfit` — колонка `item_shader` её строки, не `sys_name`: `{ДИЗ}` `sub_591F40` кладёт в первый указатель карточки `c_str(info + 0x40)` (`0x591F89 call 0x537FC0` → `0x591F98 mov [ebp-0x20], eax`), `0x537FC0` = `lea eax, [ecx+0x40]`, а `+0x40` у прототипа вещи — `item_shader` (`{ПСК sub_53DE10}`: `v1 + 16` ← колонка `dword_704224` = `"item_shader"`). `{ДАН}` у «Волк 2» `item_shader = weapons/wolf2`, файл `Inventory/WEAPONS/WOLF2.TGA`; файла `inventory/wolf2.tga` нет — у порта картинки не было ни у одной вещи.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_outfit_card_shows_the_item_picture_named_by_item_shader() {
    use crate::logic::screens::GameScreenState;
    let mut scene = real_h_house();
    quiet_after_load();
    scene.database.handbook.add_info(
        crate::logic::handbook::Side::Things,
        "wolf2",
        crate::logic::handbook::thing_mask::WEAPON,
    );
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Journal);
    scene.handle_screen_widget("JournalScreen", "database");
    scene.input.frame_size = (800, 600);
    let frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Волк 2",
        "на карточке пулемёт"
    );

    let banner = "pictures/interface/inventory/weapons/wolf2.tga";
    assert_eq!(scene.database.banner.as_deref(), Some(banner));
    // Картинка в кадре и настоящая: незагруженную порт подменяет прозрачной 1×1.
    let drawn = frame.textures.iter().enumerate().any(|(index, texture)| {
        texture.key == banner
            && texture.image.width > 1
            && frame.quads.iter().any(|quad| quad.texture == index)
    });
    assert!(drawn, "картинка «Волк 2» нарисована на карточке: {banner}");
}

/// Колонки характеристик карточки вещи заполняет слот 1 класса прототипа: `{ДИЗ}` `sub_591F40` `0x591FC5 call [eax+4]` с парой строк `[ebp-0x38]`/`[ebp-0x2C]`, которые уходят в `left`/`right` (`0x591FC8..0x591FDD`). У аптечки (`MedikitInfo`, слот `sub_53A6A0`) подписи `tp_wisdom tp_weight tp_charge tp_dose tp_mp2act tp_cost`. `{ДАН}` `equipment.txt` `standart_medikit`: wisdom 12, weight 0.1, charge 24, basic_effect 6, mp_to_activate 6, basic_cost 30. Порт оставлял обе колонки пустыми.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_outfit_card_fills_the_stat_columns_from_the_item_class() {
    use crate::logic::screens::GameScreenState;
    let mut scene = real_h_house();
    quiet_after_load();
    scene.database.handbook.add_info(
        crate::logic::handbook::Side::Things,
        "standart_medikit",
        crate::logic::handbook::thing_mask::MEDIKIT,
    );
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Journal);
    scene.handle_screen_widget("JournalScreen", "database");
    scene.input.frame_size = (800, 600);
    let _frame = scene.interface_overlay(800, 600);
    let labels: Vec<String> = [
        "tp_wisdom",
        "tp_weight",
        "tp_charge",
        "tp_dose",
        "tp_mp2act",
        "tp_cost",
    ]
    .iter()
    .map(|key| scene.level.strings.get(key).to_owned())
    .collect();
    assert!(
        labels.iter().all(|label| !label.is_empty()),
        "подписи есть в str_res: {labels:?}"
    );
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "left"),
        labels.join("\n")
    );
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "right"),
        "12\n0.1\n24\n6\n6\n30"
    );
}

/// Стрелки работают на АКТИВНЫЙ лист: пока открыта вкладка database, они листают реестр знаний и НЕ двигают выбор квестового лога (порт раньше всегда слал их в квестовый лог — заметно сразу, вкладка database открывается первой).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_arrows_navigate_the_active_tab_only() {
    use crate::logic::screens::GameScreenState;
    install_start_game_records_only();
    let mut scene = real_h_house();
    // Квестовый лог наполняет триггер start_game (`__sys.act`), реестр — give.
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    for _ in 0..60 {
        scene.tick(frame, &mut ctx);
    }
    let (theme_count, _) = quest_log_snapshot();
    assert!(
        theme_count >= 2,
        "start_game обязан наполнить квестовый лог"
    );
    scene.give("database_organization", None);

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Journal);
    scene.input.frame_size = (800, 600);
    // J открывает НОВОСТИ, поэтому right/right уходят в news_navigate; вкладка database не выбрана — ни одна стрелка квестовый лог не двигала.
    scene.handle_screen_widget("JournalScreen", "right");
    scene.handle_screen_widget("JournalScreen", "right");
    let _frame = scene.interface_overlay(800, 600);
    scene.handle_screen_widget("JournalScreen", "journal");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}"),
        "листание новостей не двигало выбор квестового лога"
    );
    assert_eq!(
        screen_text(&scene, "JournalSheet", "entry_number"),
        "01/01",
        "первая запись первой темы (theme_number — счётчик тем, KDR-82)"
    );
}

/// Инвентарная половина не тронута: give с обычным набором (weapon/ammo) кладёт предметы в рюкзак и НЕ пишет ничего в реестр знаний.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_thing_give_writes_nothing_into_the_knowledge_registry() {
    let mut scene = real_h_house();
    scene.give("mac15c_normal", None);
    assert!(scene
        .database
        .handbook
        .archive(crate::logic::handbook::Side::Forces)
        .is_empty());
    assert!(scene
        .database
        .handbook
        .archive(crate::logic::handbook::Side::Things)
        .is_empty());
    assert!(scene
        .database
        .handbook
        .archive(crate::logic::handbook::Side::Entities)
        .is_empty());
}

/// ≙ `sub_569F30` → `sub_4667B0(2)`: значок `journal` HUD играет `binks-kdr/sign.bik`, пока что-то непрочитано, и пропадает, когда всё прочитано. Кадр ролика — отдельная картинка в нарисованном кадре (виджет сам рисует только `.tga`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hud_journal_sign_draws_sign_bik_frames_while_unread() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for _ in 0..60 {
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
    // Вступительная сцена скрывает HUD целиком — ей здесь делать нечего.
    scene.ui.scene_mode = crate::logic::script_scene::ScriptSceneMode::new();
    // Катсцена погасила строки HUD по именам; выход из неё вернул бы их — здесь возвращается значок.
    if let Some(widget) = scene
        .ui
        .hud
        .as_mut()
        .and_then(|hud| hud.screen.widget_mut("journal"))
    {
        widget.visible = true;
    }
    scene.input.frame_size = (800, 600);
    let is_sign = |key: &String| key.starts_with("binks-kdr/sign.bik/");
    let keys = scene.debug_interface_picture_keys();
    assert!(
        keys.iter().any(is_sign),
        "непрочитанное есть — кадр значка нарисован: {keys:?}"
    );
    // Анимация идёт: часы уровня уходят вперёд, кадр меняется.
    let first = keys.iter().find(|key| is_sign(key)).cloned();
    scene.set_clock_seconds(scene.clock_seconds() + 0.35);
    let later = scene
        .debug_interface_picture_keys()
        .into_iter()
        .find(is_sign);
    assert_ne!(first, later, "ролик играет, а не стоит на одном кадре");

    // Всё прочитано — значка нет.
    let ids: Vec<(i32, i32)> = crate::logic::pol::runtime::peek(|runtime| {
        runtime
            .journal()
            .diary()
            .records()
            .iter()
            .map(|record| (record.id, record.parent))
            .collect()
    })
    .unwrap_or_default();
    crate::logic::pol::runtime::with(&scene.level.assets, |campaign| {
        for (id, _) in &ids {
            campaign.journal_mark_shown(*id, *id);
        }
    });
    scene.navigation.dirty = false;
    let keys = scene.debug_interface_picture_keys();
    assert!(
        !keys.iter().any(is_sign),
        "ничего непрочитанного — значок погас: {keys:?}"
    );
}

// Повторное открытие меню и курсор под ним (баги владельца 2026-10-09).

/// Кнопка `save` режима 1: регион `433,323,454,400` листа `OptionsScreen.txt` плюс смещение диалога `(164, 90)`.
const SAVE_BUTTON: (i32, i32) = (164 + 443, 90 + 361);

/// Клик рукой: движение к точке, нажатие, дрожь на пиксель, отпускание.
fn jitter_click(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    scene.input.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (f64::from(x), f64::from(y)),
    };
    scene.on_event(at(x, y), ctx);
    scene.on_event(mouse_event(true), ctx);
    scene.on_event(at(x + 1, y), ctx);
    scene.on_event(mouse_event(false), ctx);
}

fn tap(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, code: KeyCode) {
    scene.on_event(key_event(code, true), ctx);
    scene.on_event(key_event(code, false), ctx);
}

fn open_panel(scene: &GameScene) -> crate::shell::options_screen::Panel {
    scene.shell.options.as_ref().expect("меню открыто").panel()
}

/// Меню, закрытое на панели сейвов, открывается снова на подсказке с `НАЗАД`/`ВЫХОД` — и по `M`, и по `Esc`. {ДИЗ} `sub_56B350` (общий для `M`, `Esc` и кнопки HUD) → `sub_550AC0(mgr, 0)` → `sub_54FBC0`, хвост которого без условий зовёт `setMode(1)` (`0x54FD09`), а ветка режима 1 ставит открытой панель подсказки (`0x480918`). Порт парковал диалог вместе с открытой панелью, и `Esc` показывал сразу список сейвов.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_menu_always_reopens_on_the_tip_page_after_closing_on_the_save_panel() {
    use crate::shell::options_screen::Panel;
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    // `M` → `save` → `Esc` → `M`.
    tap(&mut scene, &mut ctx, KeyCode::KeyM);
    assert_eq!(
        open_panel(&scene),
        Panel::Tip,
        "первое открытие — подсказка"
    );
    jitter_click(&mut scene, &mut ctx, SAVE_BUTTON.0, SAVE_BUTTON.1);
    assert_eq!(
        open_panel(&scene),
        Panel::SaveLoad,
        "предусловие: кнопка `save` открыла панель сейвов"
    );
    tap(&mut scene, &mut ctx, KeyCode::Escape);
    assert!(scene.shell.options.is_none(), "`Esc` закрыл меню");
    tap(&mut scene, &mut ctx, KeyCode::KeyM);
    assert_eq!(
        open_panel(&scene),
        Panel::Tip,
        "⛔ `M` снова открывает подсказку, а не панель, на которой меню закрыли"
    );
    assert!(
        scene
            .shell
            .options
            .as_mut()
            .expect("меню открыто")
            .visible_button_rect("back", 800, 600)
            .is_some(),
        "на подсказке видна `НАЗАД`"
    );

    // Тот же путь через `Esc` (последняя ступень каскада — тот же `sub_56B350`).
    jitter_click(&mut scene, &mut ctx, SAVE_BUTTON.0, SAVE_BUTTON.1);
    assert_eq!(open_panel(&scene), Panel::SaveLoad);
    tap(&mut scene, &mut ctx, KeyCode::Escape);
    assert!(scene.shell.options.is_none());
    for _ in 0..4 {
        if scene.shell.options.is_some() {
            break;
        }
        tap(&mut scene, &mut ctx, KeyCode::Escape);
    }
    assert_eq!(
        open_panel(&scene),
        Panel::Tip,
        "⛔ `Esc` тоже открывает подсказку"
    );
}

/// Под открытым меню курсор карту не видит: стрелка, ни строки подсказки, цели под курсором нет (значит, нет и подсветки гекса/маршрута); после закрытия меню цель возвращается без движения мыши. {ДИЗ} первая строка `sub_56B350` — `sub_47B760(0, nullptr ×4)` (`0x56B373..0x56B37D`): состояние курсора `0` без подсказок; затем `OptionsDlg` становится формой `FormMgr`, и `sub_570DA0` (выбор менеджера курсора, вид, подсказки) не вызывается, пока меню поднято.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn under_the_open_menu_the_cursor_is_a_plain_arrow_that_sees_nothing_on_the_map() {
    use crate::logic::cursors::CursorKind;
    let mut scene = h_house_with_a_mouse().expect("h_house");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let ((x, y), hex) = H_HOUSE_HEX_POINTS[0];
    move_mouse(&mut scene, &mut ctx, x, y);
    assert_eq!(
        scene.cursor_target_hex(),
        Some(hex),
        "предусловие: без меню курсор видит гекс"
    );
    assert_ne!(
        scene.cursor_kind(),
        CursorKind::Normal,
        "предусловие: без меню курсор над гексом — ходовой"
    );

    tap(&mut scene, &mut ctx, KeyCode::KeyM);
    assert!(scene.shell.options.is_some(), "меню открыто");
    // Мышь чуть сдвинулась над тем же гексом; `move_mouse` гонит и кадровую цепочку курсора.
    move_mouse(&mut scene, &mut ctx, x + 1, y);
    scene.refresh_cursor_pick_if_dirty();
    assert_eq!(scene.cursor.pick, None, "⛔ под меню курсор не видит карту");
    assert_eq!(
        scene.cursor_kind(),
        CursorKind::Normal,
        "⛔ под меню курсор — стрелка"
    );
    assert!(
        scene.cursor_hint_lines().iter().all(Option::is_none),
        "⛔ под меню нет подсказок (цены хода)"
    );

    // Тело под курсором — тоже не цель.
    let squad = a_squad_body_of(&scene);
    let position = scene.body(squad).position;
    scene.center_camera_on_body_over(position, 0.0);
    scene.settle_camera();
    move_mouse(&mut scene, &mut ctx, 400, 300);
    scene.refresh_cursor_pick_if_dirty();
    assert_eq!(scene.cursor.pick, None, "⛔ под меню курсор не видит тела");
    assert_eq!(scene.cursor_kind(), CursorKind::Normal);

    tap(&mut scene, &mut ctx, KeyCode::Escape);
    assert!(scene.shell.options.is_none(), "меню закрыто");
    scene.refresh_cursor_pick_if_dirty();
    assert!(
        scene.cursor.pick.is_some(),
        "после закрытия цель возвращается без движения мыши"
    );
}
