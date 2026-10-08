//! Тесты сцены: прокрутка текстбоксов (журнал).

use super::*;
use crate::logic::interface::Body;
use crate::logic::screens::GameScreenState;
use crate::logic::text_scroll::{self, Arrow};

/// Целый клик человеческой рукой: движение к точке, нажатие, дрожание на пиксель, отпускание. Клик без движения между гранями недоступен человеку.
pub(super) fn hand_click(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    scene.input.frame_size = (800, 600);
    move_mouse(scene, ctx, x, y);
    scene.on_event(mouse_event(true), ctx);
    move_mouse(scene, ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), ctx);
    move_mouse(scene, ctx, x, y);
}

pub(super) fn long_text() -> String {
    (0..80)
        .map(|index| format!("строка номер {index} длинной записи"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn scroll_offset(scene: &GameScene, screen: &str, widget: &str) -> i32 {
    match &scene
        .ui
        .in_game_screens
        .get(screen)
        .and_then(|sheet| sheet.widget(widget))
        .expect("виджет есть")
        .body
    {
        Body::TextBox(text_box) => text_box.scroll_offset,
        other => panic!("{widget} не текстбокс: {other:?}"),
    }
}

/// Скролл-текстбокс листа: высота строки его гарнитуры и сколько текста прячется ниже рамки.
fn line_and_overflow(scene: &mut GameScene, screen: &str, widget: &str) -> (i32, i32) {
    let (face, text, align, width, height, scroll) = match scene
        .ui
        .in_game_screens
        .get(screen)
        .and_then(|sheet| sheet.widget(widget))
        .map(|widget| (&widget.body, widget.region.clone()))
    {
        Some((Body::TextBox(text_box), region)) => (
            text_box.style.font.clone(),
            text_box.style.text.clone(),
            text_box.style.align,
            region.width(),
            region.height(),
            text_box.scroll.clone(),
        ),
        _ => panic!("{widget} не текстбокс"),
    };
    scene.ensure_font(&face);
    let font = scene
        .ui
        .resources
        .font(&face)
        .expect("гарнитура грузится")
        .clone();
    let content =
        text_scroll::content_height(&font.font, &text, align, width, height, scroll.as_ref());
    (
        font.font.line_height as i32,
        text_scroll::overflow(content, height),
    )
}

/// Журнал на вкладке записей с длинным текстом в `content`; возвращает контекст-костяк.
fn journal_with_a_long_entry() -> GameScene {
    let mut scene = real_h_house();
    scene.input.frame_size = (800, 600);
    scene.open_screen(GameScreenState::Journal);
    scene.ui.screen_page = 1;
    scene.layout_in_game_screens(800, 600);
    let sheet = scene
        .ui
        .in_game_screens
        .get_mut("JournalSheet")
        .expect("лист дневника");
    set_widget_text(sheet, "content", long_text());
    scene
}

/// Центр рамки текстбокса `JournalSheet.content` на холсте.
fn journal_content_rect(scene: &GameScene) -> [i32; 4] {
    scene
        .scrollable_boxes()
        .into_iter()
        .find(|found| found.screen == "JournalSheet" && found.widget == "content")
        .expect("текстбокс записи прокручивается (scrollrequire = 1)")
        .rect
}

/// `{ДИЗ}` `sub_4879E0`: колесо над текстбоксом журнала листает ЕГО текст на `высота строки × 3` за щелчок и не уходит дальше конца и начала.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_wheel_scrolls_a_long_journal_entry_and_stops_at_both_ends() {
    let mut scene = journal_with_a_long_entry();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let [left, top, right, bottom] = journal_content_rect(&scene);
    move_mouse(&mut scene, &mut ctx, (left + right) / 2, (top + bottom) / 2);
    let (line, hidden) = line_and_overflow(&mut scene, "JournalSheet", "content");
    assert!(hidden > 0, "запись не помещается в рамку: нечего листать");

    // Колесо «на себя» (отрицательное) — вниз по тексту: щелчок = три строки.
    scene.on_event(UiEvent::Wheel(UiWheelDelta::Lines(0.0, -1.0)), &mut ctx);
    assert_eq!(
        scroll_offset(&scene, "JournalSheet", "content"),
        -3 * line,
        "щелчок колеса сдвигает на три строки"
    );
    scene.on_event(UiEvent::Wheel(UiWheelDelta::Lines(0.0, 1.0)), &mut ctx);
    assert_eq!(scroll_offset(&scene, "JournalSheet", "content"), 0);
    scene.on_event(UiEvent::Wheel(UiWheelDelta::Lines(0.0, 1.0)), &mut ctx);
    assert_eq!(
        scroll_offset(&scene, "JournalSheet", "content"),
        0,
        "выше начала не уйти"
    );
    for _ in 0..400 {
        scene.on_event(UiEvent::Wheel(UiWheelDelta::Lines(0.0, -1.0)), &mut ctx);
    }
    assert_eq!(
        scroll_offset(&scene, "JournalSheet", "content"),
        -hidden,
        "ниже конца текста не уйти"
    );
}

/// `{ДИЗ}` `sub_487920`: стрелка `down` справа внизу рамки листает на строку за нажатие и повторяет шаг, пока кнопка удержана; `up` возвращает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_scroll_arrows_step_by_a_line_and_repeat_while_held() {
    let mut scene = journal_with_a_long_entry();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let rect = journal_content_rect(&scene);
    let scroll = match &scene.ui.in_game_screens["JournalSheet"]
        .widget("content")
        .expect("content")
        .body
    {
        Body::TextBox(text_box) => text_box.scroll.clone().expect("полоса прокрутки"),
        _ => panic!("content — текстбокс"),
    };
    let (line, _) = line_and_overflow(&mut scene, "JournalSheet", "content");
    let down = text_scroll::arrow_rect(Arrow::Down, rect[2] - rect[0], rect[3] - rect[1], &scroll);
    let (down_x, down_y) = (
        rect[0] + (down[0] + down[2]) / 2,
        rect[1] + (down[1] + down[3]) / 2,
    );

    // Нажатие на `down` — шаг на строку; кнопка ещё удержана.
    scene.input.frame_size = (800, 600);
    move_mouse(&mut scene, &mut ctx, down_x, down_y);
    scene.on_event(mouse_event(true), &mut ctx);
    move_mouse(&mut scene, &mut ctx, down_x, down_y + 1);
    assert_eq!(scroll_offset(&scene, "JournalSheet", "content"), -line);
    // Удержание: кадр короче 0.09 с шага не даёт, длиннее — даёт.
    scene.tick(Duration::from_millis(50), &mut ctx);
    assert_eq!(scroll_offset(&scene, "JournalSheet", "content"), -line);
    scene.tick(Duration::from_millis(60), &mut ctx);
    assert_eq!(
        scroll_offset(&scene, "JournalSheet", "content"),
        -2 * line,
        "удержанная стрелка повторяет шаг"
    );
    // Отпускание снимает повтор.
    scene.on_event(mouse_event(false), &mut ctx);
    scene.tick(Duration::from_millis(200), &mut ctx);
    assert_eq!(scroll_offset(&scene, "JournalSheet", "content"), -2 * line);

    // `up` возвращает на строку.
    let up = text_scroll::arrow_rect(Arrow::Up, rect[2] - rect[0], rect[3] - rect[1], &scroll);
    let (up_x, up_y) = (rect[0] + (up[0] + up[2]) / 2, rect[1] + (up[1] + up[3]) / 2);
    hand_click(&mut scene, &mut ctx, up_x, up_y);
    assert_eq!(scroll_offset(&scene, "JournalSheet", "content"), -line);
}

/// Окно реплики: `content` (`scrollrequire = 0`, режим `console`) листается стрелками `up`/`down` и колесом через обработчик окна `sub_45E930` (см. шапку `textbox_scroll.rs`); других прокручиваемых текстбоксов у окна нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_dialog_window_scrolls_only_its_content_box() {
    let mut scene = real_h_house();
    scene.ui.screens.show(GameScreenState::Dialog);
    let boxes = scene.scrollable_boxes();
    assert!(
        boxes
            .iter()
            .all(|found| found.screen == "DialogScreen" && found.widget == "content"),
        "у окна реплики прокручивается только `content`: {boxes:?}"
    );
}
