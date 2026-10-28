//! Меню в HD: холст с множителем 4, вывод нецелым множителем, мышь в логических координатах, прежний вид без HD.
//! HD-слой синтетический ([`crate::testkit::hd_overlay::HdOverlay`]: картинки настоящей игры, увеличенные «ближайшим»), поэтому тесты не зависят от того, доложил ли владелец настоящие файлы; без игры — пропуск.

use super::*;
use crate::testkit::hd_overlay::HdOverlay;
use skin_ui::window::{canvas_viewport_scaled, route_canvas_cursor_scaled, surface_to_logical};

fn open_on(assets: Assets, form: &str) -> MenuScene {
    MenuScene::open(Rc::new(assets), form, SystemConfig::default())
}

fn overlay_for(game: &std::path::Path, forms: &[&str]) -> HdOverlay {
    let plain = Assets::with_mod(game.to_path_buf(), "");
    let overlay = HdOverlay::new("menu-test");
    for form in forms {
        overlay.add_screen(&plain, form);
    }
    assert!(overlay.written() > 0, "у формы есть картинки");
    overlay
}

/// С HD-слоем и включённой опцией главное меню строит холст 3200×2400 с множителем 4.
#[test]
fn the_main_menu_builds_a_four_times_canvas_from_an_hd_layer() {
    let Some(game) = crate::testkit::skip::game_dir() else {
        return;
    };
    let _hd = crate::shell::force_hd_art(true);
    let overlay = overlay_for(&game, &["MainMenu"]);
    let mut menu = open_on(overlay.assets(&game), "MainMenu");
    let tester = TestCtx::new();
    let frame = menu.render(&mut tester.ctx());
    assert_eq!((frame.w, frame.h, frame.scale), (3200, 2400, 4));
    assert_eq!((frame.logical_w(), frame.logical_h()), (800, 600));
    let opaque = frame.px.iter().filter(|p| *p >> 24 == 0xFF).count();
    assert!(opaque > 7_000_000, "фон на весь холст: {opaque}");
}

/// Опция выключена при лежащем слое — кадр ровно прежний: 800×600, множитель 1, пиксели те же, что без слоя (случай «файлов нет» — в `shell::hd_picture_tests`).
#[test]
fn with_the_option_off_the_menu_frame_is_the_old_one() {
    let Some(game) = crate::testkit::skip::game_dir() else {
        return;
    };
    let tester = TestCtx::new();
    let overlay = overlay_for(&game, &["MainMenu"]);
    let reference = {
        let _plain = crate::shell::force_hd_art(false);
        let mut menu = open_on(Assets::with_mod(game.clone(), ""), "MainMenu");
        menu.render(&mut tester.ctx())
    };
    assert_eq!((reference.w, reference.h, reference.scale), (800, 600, 1));
    // Опция выключена при лежащем слое.
    let off = {
        let _plain = crate::shell::force_hd_art(false);
        let mut menu = open_on(overlay.assets(&game), "MainMenu");
        menu.render(&mut tester.ctx())
    };
    assert_eq!((off.w, off.h, off.scale), (800, 600, 1));
    assert!(
        off.px == reference.px,
        "выключенная опция не меняет ни пикселя"
    );
}

/// Наведение на кнопку меняет пиксели только в её прямоугольнике; второй кадр без событий не пересобирается; кэш нижнего слоя не портит кадр (тот же результат, что при принудительной пересборке).
#[test]
fn hovering_a_button_changes_only_its_rectangle_and_the_cached_base_is_exact() {
    let Some(game) = crate::testkit::skip::game_dir() else {
        return;
    };
    let _hd = crate::shell::force_hd_art(true);
    let overlay = overlay_for(&game, &["MainMenu"]);
    let mut menu = open_on(overlay.assets(&game), "MainMenu");
    let tester = TestCtx::new();
    let before = menu
        .render_if_changed(&mut tester.ctx())
        .expect("первый кадр");
    assert!(
        menu.render_if_changed(&mut tester.ctx()).is_none(),
        "ничего не менялось"
    );
    let buttons = menu.buttons();
    let (_, rect) = buttons
        .iter()
        .find(|(name, _)| name == "game")
        .cloned()
        .expect("кнопка game");
    let (x, y) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    menu.on_event(UiEvent::MouseMove { x, y }, &mut tester.ctx());
    let after = menu
        .render_if_changed(&mut tester.ctx())
        .expect("кадр изменился");
    let scale = 4;
    let mut changed = 0usize;
    for py in 0..after.h {
        for px in 0..after.w {
            if after.get(px, py) != before.get(px, py) {
                changed += 1;
                let (lx, ly) = ((px / scale) as i32, (py / scale) as i32);
                // Картинка кнопки может быть крупнее её прямоугольника (рамка): допуск в 32 логических пикселя вправо и вниз.
                assert!(
                    lx >= rect[0] && lx < rect[2] + 32 && ly >= rect[1] && ly < rect[3] + 32,
                    "изменился пиксель ({lx}, {ly}) вне кнопки {rect:?}"
                );
            }
        }
    }
    assert!(changed > 0, "подсветка кнопки видна");
    // Сверка с пересборкой «с нуля»: кэш нижнего слоя сброшен.
    menu.base = None;
    let rebuilt = menu.render(&mut tester.ctx());
    assert!(rebuilt.px == after.px, "кэш нижнего слоя даёт тот же кадр");
}

/// Клик по центру кнопки в ФИЗИЧЕСКИХ координатах окна 1388×993 при нецелом масштабе попадает в нужную кнопку; дрожь на пиксель между нажатием и отпусканием кнопку не отменяет.
#[test]
fn a_click_at_the_physical_centre_of_a_button_lands_on_it_at_a_fractional_scale() {
    let Some(game) = crate::testkit::skip::game_dir() else {
        return;
    };
    let _hd = crate::shell::force_hd_art(true);
    let overlay = overlay_for(&game, &["MainMenu", "GameMenu"]);
    let mut menu = open_on(overlay.assets(&game), "MainMenu");
    let tester = TestCtx::new();
    let frame = menu.render(&mut tester.ctx());
    let mode = skin_ui::scene::CanvasPresentation::Letterbox;
    let surface = (1388, 993);
    let viewport = canvas_viewport_scaled(mode, surface, (800, 600), frame.scale);
    assert!(
        viewport.height == 993 && viewport.width < 1388,
        "4:3 на всю высоту: {viewport:?}"
    );
    let buttons = menu.buttons();
    let (_, rect) = buttons
        .iter()
        .find(|(name, _)| name == "game")
        .cloned()
        .expect("кнопка game");
    // Центр кнопки в физических координатах окна.
    let physical = |lx: f64, ly: f64| {
        (
            f64::from(viewport.x) + lx * f64::from(viewport.width) / 800.0,
            f64::from(viewport.y) + ly * f64::from(viewport.height) / 600.0,
        )
    };
    let centre = physical(
        f64::from(rect[0] + rect[2]) / 2.0,
        f64::from(rect[1] + rect[3]) / 2.0,
    );
    let route = |point: (f64, f64)| {
        route_canvas_cursor_scaled(mode, surface, (800, 600), frame.scale, point)
            .expect("точка внутри холста")
    };
    let moved = route(centre);
    let UiEvent::MouseMove { x, y } = moved else {
        panic!("ожидалось движение мыши");
    };
    assert!(rect[0] <= x && x < rect[2] && rect[1] <= y && y < rect[3]);
    assert_eq!(
        surface_to_logical(viewport, centre),
        Some((x, y)),
        "тот же перевод, что у вывода"
    );
    // Нажатие, дрожь на физический пиксель, отпускание: форма меняется на GameMenu.
    menu.on_event(moved, &mut tester.ctx());
    menu.on_event(UiEvent::MouseDown, &mut tester.ctx());
    menu.on_event(route((centre.0 + 1.0, centre.1)), &mut tester.ctx());
    menu.on_event(UiEvent::MouseUp, &mut tester.ctx());
    assert_eq!(menu.active_form(), "GameMenu");
    // Клик по чёрному полю вне вьюпорта в холст не попадает.
    assert!(route_canvas_cursor_scaled(mode, surface, (800, 600), 4, (2.0, 500.0)).is_none());
}

/// Ролик поверх меню идёт на холсте с множителем 1 в родном размере: HD-слой его не касается.
#[test]
fn a_film_over_an_hd_menu_keeps_the_one_times_canvas() {
    let Some(game) = crate::testkit::skip::game_dir() else {
        return;
    };
    let _hd = crate::shell::force_hd_art(true);
    let overlay = overlay_for(&game, &["MainMenu"]);
    let mut menu = open_on(overlay.assets(&game), "MainMenu");
    menu.film = Some(FilmScene::overlay(vec![FilmClip::error_card(
        "x".to_owned(),
        "y",
        None,
    )]));
    let tester = TestCtx::new();
    let frame = menu.render(&mut tester.ctx());
    assert_eq!((frame.w, frame.h, frame.scale), (800, 600, 1));
}

/// На настоящих HD-файлах владельца (`kdrport_hd/`) главное меню строит холст 3200×2400; нет файлов у фона меню — пропуск.
#[test]
fn the_shipped_hd_layer_gives_a_four_times_main_menu() {
    let Some(game) = crate::testkit::skip::game_dir() else {
        return;
    };
    let assets = Assets::with_mod(game, "");
    let Some(screen) = crate::shell::load_screen(&assets, "MainMenu") else {
        panic!("MainMenu.txt не читается");
    };
    let Some(background) = screen.background.clone() else {
        panic!("у MainMenu нет фона");
    };
    if assets.hd_picture(&background).is_none() {
        crate::testkit::skip::no_data("kdrport_hd/ с HD-фоном главного меню");
        return;
    }
    let _hd = crate::shell::force_hd_art(true);
    let mut menu = MenuScene::open(Rc::new(assets), "MainMenu", SystemConfig::default());
    let tester = TestCtx::new();
    let frame = menu.render(&mut tester.ctx());
    assert_eq!((frame.w, frame.h, frame.scale), (3200, 2400, 4));
}
