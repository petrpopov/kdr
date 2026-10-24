//! Пропуск пересборки холста меню ([`Scene::render_if_changed`]): после любых событий и тиков показанный холст побайтно равен принудительной полной пересборке — пропуск не теряет изменений.

use super::*;

/// Шаг сверки: то, что показал бы драйвер (последний `Some`, иначе сохранённый), равно полной пересборке. Возвращает, пересобрал ли шаг холст.
fn check(
    menu: &mut MenuScene,
    shown: &mut Option<Canvas>,
    ctx: &mut SceneCtx,
    label: &str,
) -> bool {
    let rebuilt = match menu.render_if_changed(ctx) {
        Some(canvas) => {
            *shown = Some(canvas);
            true
        }
        None => false,
    };
    let shown_canvas = shown.as_ref().expect("первый кадр обязан быть собран");
    let forced = menu.render(ctx);
    assert!(
        shown_canvas.px == forced.px,
        "пропуск потерял изменение: {label}"
    );
    rebuilt
}

/// Сетка наведений поверх всего холста, затем по центру каждой кнопки: движение, нажатие, уход с кнопки и отпускание вне её (действие не срабатывает).
fn sweep(menu: &mut MenuScene, shown: &mut Option<Canvas>, held: &TestCtx, label: &str) {
    let mut ctx = held.ctx();
    for y in (10..600).step_by(55) {
        for x in (10..800).step_by(55) {
            menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
            check(
                menu,
                shown,
                &mut ctx,
                &format!("{label}: наведение {x},{y}"),
            );
        }
    }
    let centres: Vec<(i32, i32)> = menu
        .buttons()
        .iter()
        .map(|(_, r)| ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2))
        .collect();
    for (x, y) in centres {
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        check(menu, shown, &mut ctx, &format!("{label}: кнопка {x},{y}"));
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        check(menu, shown, &mut ctx, &format!("{label}: нажатие {x},{y}"));
        menu.on_event(UiEvent::MouseMove { x: 799, y: 599 }, &mut ctx);
        check(menu, shown, &mut ctx, &format!("{label}: уход {x},{y}"));
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        check(
            menu,
            shown,
            &mut ctx,
            &format!("{label}: отпускание {x},{y}"),
        );
    }
    for (name, event) in [
        ("текст", UiEvent::Text("abc".into())),
        ("клавиша", press(KeyCode::ArrowDown)),
        ("потеря фокуса", UiEvent::Focused(false)),
        ("указатель вне окна", UiEvent::PointerInside(false)),
    ] {
        menu.on_event(event, &mut ctx);
        check(menu, shown, &mut ctx, &format!("{label}: {name}"));
    }
}

/// Тики логики (~100/с) вперемешку со сверкой; возвращает число пересборок.
fn ticks(menu: &mut MenuScene, shown: &mut Option<Canvas>, held: &TestCtx, n: usize) -> usize {
    let mut ctx = held.ctx();
    let mut rebuilt = 0;
    for i in 0..n {
        menu.tick(Duration::from_millis(10), &mut ctx);
        if check(menu, shown, &mut ctx, &format!("тик {i}")) {
            rebuilt += 1;
        }
    }
    rebuilt
}

#[test]
fn the_first_render_is_always_a_rebuild_and_a_still_menu_is_skipped() {
    let _audio = crate::test_support::audio_singleton();
    let mut menu = menu_with_one_options_button();
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    assert!(menu.render_if_changed(&mut ctx).is_some());
    assert!(
        menu.render_if_changed(&mut ctx).is_none(),
        "ничего не менялось"
    );
    menu.tick(Duration::from_millis(10), &mut ctx);
    assert!(
        menu.render_if_changed(&mut ctx).is_none(),
        "тик без видимых изменений"
    );
    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    assert!(
        menu.render_if_changed(&mut ctx).is_some(),
        "событие грязнит холст"
    );
    menu.set_always_rebuild(true);
    assert!(menu.render_if_changed(&mut ctx).is_some());
    assert!(
        menu.render_if_changed(&mut ctx).is_some(),
        "принудительный режим не пропускает"
    );
}

#[test]
fn a_synthetic_menu_never_loses_a_change() {
    let _audio = crate::test_support::audio_singleton();
    let mut menu = menu_with_one_options_button();
    let held = TestCtx::new();
    let mut shown = None;
    check(&mut menu, &mut shown, &mut held.ctx(), "первый кадр");
    sweep(&mut menu, &mut shown, &held, "синтетическое меню");
    ticks(&mut menu, &mut shown, &held, 50);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_real_main_menu_never_loses_a_change_and_skips_between_video_frames() {
    let _audio = crate::test_support::audio_singleton();
    let held = TestCtx::new();
    let mut menu = MenuScene::open(
        crate::testkit::scene::assets(),
        "MainMenu",
        SystemConfig::default(),
    );
    let mut shown = None;
    check(&mut menu, &mut shown, &mut held.ctx(), "первый кадр");
    let rebuilt = ticks(&mut menu, &mut shown, &held, 300);
    if !menu.videos.is_empty() {
        assert!(rebuilt > 0, "кадры видео обязаны пересобирать холст");
        assert!(
            rebuilt < 300,
            "тики без нового кадра должны пропускаться ({rebuilt}/300)"
        );
    }
    sweep(&mut menu, &mut shown, &held, "главное меню");
    ticks(&mut menu, &mut shown, &held, 100);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_real_options_screens_never_lose_a_change() {
    let _audio = crate::test_support::audio_singleton();
    let held = TestCtx::new();
    for form in ["OptionsMenu", "VideoMenu", "GameMenu", "CreditsMenu"] {
        let mut menu = MenuScene::open(
            crate::testkit::scene::assets(),
            form,
            SystemConfig::default(),
        );
        let mut shown = None;
        check(&mut menu, &mut shown, &mut held.ctx(), "первый кадр");
        ticks(&mut menu, &mut shown, &held, 60);
        sweep(&mut menu, &mut shown, &held, form);
        // Вкладки диалога настроек — нажатие и отпускание ВНУТРИ кнопки (значения настроек не трогаем).
        if form == "OptionsMenu" {
            for tab in ["audio", "gameplay", "system", "video"] {
                let Some(rect) = menu.options.as_ref().and_then(|o| o.button_rect(tab)) else {
                    continue;
                };
                let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
                let mut ctx = held.ctx();
                for event in [
                    UiEvent::MouseMove { x, y },
                    UiEvent::MouseDown,
                    UiEvent::MouseMove { x: x + 1, y },
                    UiEvent::MouseUp,
                ] {
                    menu.on_event(event, &mut ctx);
                    check(&mut menu, &mut shown, &mut ctx, &format!("вкладка {tab}"));
                }
                ticks(&mut menu, &mut shown, &held, 20);
            }
        }
    }
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_real_saveload_window_never_loses_a_change() {
    let _audio = crate::test_support::audio_singleton();
    let held = TestCtx::new();
    let saves = std::env::temp_dir().join(format!("kdgame-dirty-skip-{}", std::process::id()));
    std::fs::create_dir_all(&saves).unwrap();
    let mut menu = MenuScene::open(
        crate::testkit::scene::assets(),
        "GameMenu",
        SystemConfig::default(),
    );
    menu.set_saves_dir(saves.clone());
    let mut shown = None;
    check(&mut menu, &mut shown, &mut held.ctx(), "первый кадр");
    menu.act(MenuAction::Load);
    assert!(menu.saveload.is_some(), "окно сейвов открыто");
    check(&mut menu, &mut shown, &mut held.ctx(), "окно открыто");
    ticks(&mut menu, &mut shown, &held, 60);
    sweep(&mut menu, &mut shown, &held, "окно сейвов");
    // Строка-слот: выбор нажатием, стрелки.
    if let Some(r) = menu.save_slot_rect(0) {
        let (x, y) = ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2);
        let mut ctx = held.ctx();
        for event in [
            UiEvent::MouseMove { x, y },
            UiEvent::MouseDown,
            UiEvent::MouseUp,
            UiEvent::Key {
                code: KeyCode::ArrowDown,
                state: UiElementState::Released,
                repeat: false,
            },
        ] {
            menu.on_event(event, &mut ctx);
            check(&mut menu, &mut shown, &mut ctx, "строка слота");
        }
    }
    ticks(&mut menu, &mut shown, &held, 20);
    let _ = std::fs::remove_dir_all(saves);
}
