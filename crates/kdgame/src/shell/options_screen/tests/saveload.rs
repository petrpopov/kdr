//! Панель сейвов: поведение, снятое с оригинала (`OptionsScreen::SaveLoad`, стратегии записи/загрузки, поле `Edit`, двойной щелчок `CMouse`). Первая половина — чистая логика без данных игры, вторая — живой диалог на шипнутых таблицах (`--features scene`).

use super::*;
use std::time::{Duration, Instant, SystemTime};

const QUICK: &str = "Быстрое сохранение";

/// Восемь строк листа `slot` 66,87,396,114 с шагом 32 (`sub_47D1A0`).
fn rects() -> Vec<Rect> {
    (0..8)
        .map(|i| Rect::new(66, 87 + 32 * i, 396, 114 + 32 * i))
        .collect()
}

fn panel(strategy: SaveLoadStrategy) -> SaveLoadPanel {
    SaveLoadPanel::new(strategy, rects(), (362, 288), QUICK.to_owned(), 330)
}

/// Строки каталога: `names[i]` — имя занятого слота, `None` — пустой.
fn rows(names: [Option<&str>; 8]) -> Vec<SlotRow> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| SlotRow {
            slot: SAVE_SLOTS[index],
            occupied: name.is_some(),
            readable: name.is_some(),
            caption: name.unwrap_or_default().to_owned(),
            stamp: if name.is_some() {
                String::from("12:00 01/01/26")
            } else {
                String::new()
            },
            modified: name
                .is_some()
                .then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 + index as u64)),
        })
        .collect()
}

/// Центр строки `index`.
fn row_point(index: i32) -> (i32, i32) {
    (200, 100 + 32 * index)
}

/// Набор без ограничения по ширине.
fn type_text(panel: &mut SaveLoadPanel, text: &str) {
    for symbol in text.chars() {
        panel.type_char(symbol, |_| None);
    }
}

fn edit_text(panel: &SaveLoadPanel) -> Option<(String, usize)> {
    panel
        .edit
        .as_ref()
        .map(|edit| (edit.text.iter().collect(), edit.caret))
}

// -- двойной щелчок (`CMouse`, `sub_4AD130`) -------------------------------------------------

#[test]
fn a_second_press_inside_the_system_interval_and_two_pixels_is_a_double_click() {
    let t0 = Instant::now();
    let mut clicks = DoubleClick::default();
    assert!(!clicks.press(t0, 100, 100), "первое нажатие — одиночное");
    assert!(
        clicks.press(t0 + Duration::from_millis(499), 102, 98),
        "499 мс и сдвиг 2px — двойной"
    );
}

#[test]
fn a_press_at_the_interval_edge_or_three_pixels_away_is_single() {
    let t0 = Instant::now();
    let mut clicks = DoubleClick::default();
    clicks.press(t0, 100, 100);
    assert!(
        !clicks.press(t0 + DOUBLE_CLICK_TIME, 100, 100),
        "ровно GetDoubleClickTime — уже не двойной (строгое `<`)"
    );
    let mut clicks = DoubleClick::default();
    clicks.press(t0, 100, 100);
    assert!(
        !clicks.press(t0 + Duration::from_millis(100), 103, 100),
        "3px — не двойной"
    );
}

#[test]
fn a_third_fast_press_after_a_double_click_is_single_again() {
    let t0 = Instant::now();
    let mut clicks = DoubleClick::default();
    clicks.press(t0, 10, 10);
    assert!(clicks.press(t0 + Duration::from_millis(100), 10, 10));
    assert!(
        !clicks.press(t0 + Duration::from_millis(200), 10, 10),
        "флаг `+108` погашен двойным — третий одиночный"
    );
    assert!(
        clicks.press(t0 + Duration::from_millis(300), 10, 10),
        "четвёртый снова двойной"
    );
}

// -- строки и стратегия (`sub_47DEA0`, `sub_4809B0`) -----------------------------------------

#[test]
fn the_top_row_is_selected_when_the_panel_opens() {
    assert_eq!(panel(SaveLoadStrategy::Load).selected, 0);
    assert_eq!(panel(SaveLoadStrategy::Save).selected, 0);
}

#[test]
fn empty_quick_rows_show_dashes_and_empty_regular_rows_show_nothing_in_load() {
    let mut panel = panel(SaveLoadStrategy::Load);
    panel.fill(rows([
        None,
        Some("q"),
        None,
        Some("база"),
        None,
        None,
        None,
        None,
    ]));
    panel.set_strategy(SaveLoadStrategy::Load);
    assert_eq!(panel.names[0], EMPTY_QUICK_ROW);
    assert_eq!(panel.names[1], "q");
    assert_eq!(panel.names[2], "");
    assert_eq!(panel.names[3], "база");
}

#[test]
fn the_save_strategy_labels_both_quick_rows_even_when_occupied() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.fill(rows([
        Some("старое"),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    ]));
    panel.set_strategy(SaveLoadStrategy::Save);
    assert_eq!(panel.names[0], QUICK);
    assert_eq!(panel.names[1], QUICK);
}

#[test]
fn the_newest_save_is_marked_and_a_tie_goes_to_the_lower_row() {
    let mut panel = panel(SaveLoadStrategy::Load);
    let mut list = rows([
        Some("a"),
        None,
        Some("b"),
        Some("c"),
        None,
        None,
        None,
        None,
    ]);
    assert_eq!(
        {
            panel.fill(list.clone());
            panel.newest
        },
        Some(3)
    );
    list[2].modified = list[3].modified;
    panel.fill(list);
    assert_eq!(
        panel.newest,
        Some(2),
        "равенство — меньший номер (строгое `>`)"
    );
}

// -- мышь (`sub_47FC90` → стратегия) ---------------------------------------------------------

#[test]
fn a_press_selects_any_row_even_an_empty_one() {
    let mut panel = panel(SaveLoadStrategy::Load);
    let (x, y) = row_point(5);
    assert_eq!(panel.on_press(x, y, false), PanelEffect::Redraw);
    assert_eq!(panel.selected, 5);
    // Мимо строк — выбор прежний.
    panel.on_press(70, 360, false);
    assert_eq!(panel.selected, 5);
}

#[test]
fn a_double_click_loads_the_row_under_the_cursor() {
    let mut panel = panel(SaveLoadStrategy::Load);
    let (x, y) = row_point(4);
    panel.on_press(x, y, false);
    assert_eq!(panel.on_press(x, y, true), PanelEffect::Execute);
    assert_eq!(panel.selected, 4);
}

#[test]
fn a_double_click_in_save_opens_the_name_field_on_a_regular_row_only() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.fill(rows([
        None,
        None,
        Some("база"),
        None,
        None,
        None,
        None,
        None,
    ]));
    panel.set_strategy(SaveLoadStrategy::Save);
    let (x, y) = row_point(2);
    assert_eq!(panel.on_press(x, y, true), PanelEffect::Redraw);
    assert_eq!(
        edit_text(&panel),
        Some((String::from("база"), 0)),
        "каретка в начале"
    );
    // Быстрая строка правки не открывает и двойным щелчком не пишет.
    let mut panel = self::panel(SaveLoadStrategy::Save);
    let (x, y) = row_point(1);
    assert_eq!(panel.on_press(x, y, true), PanelEffect::Redraw);
    assert_eq!(panel.edit, None);
}

#[test]
fn a_single_press_closes_the_name_field_and_drops_the_typed_text() {
    let mut panel = panel(SaveLoadStrategy::Save);
    let (x, y) = row_point(3);
    panel.on_press(x, y, true);
    type_text(&mut panel, "abc");
    let (x, y) = row_point(6);
    panel.on_press(x, y, false);
    assert_eq!(panel.edit, None);
    assert_eq!(panel.names[3], "", "набранное не записано");
    assert_eq!(panel.selected, 6);
}

// -- клавиши (`sub_47FC00`, `Edit` `sub_460BE0`) ---------------------------------------------

#[test]
fn arrows_move_the_selection_and_stop_at_both_ends() {
    let mut panel = panel(SaveLoadStrategy::Load);
    assert_eq!(panel.on_key_release(KeyCode::ArrowUp), PanelEffect::None);
    assert_eq!(panel.selected, 0);
    for expected in 1..8 {
        assert_eq!(
            panel.on_key_release(KeyCode::ArrowDown),
            PanelEffect::Redraw
        );
        assert_eq!(panel.selected, expected);
    }
    assert_eq!(panel.on_key_release(KeyCode::ArrowDown), PanelEffect::None);
    assert_eq!(panel.selected, 7, "без заворота");
    assert_eq!(panel.on_key_release(KeyCode::ArrowUp), PanelEffect::Redraw);
    assert_eq!(panel.selected, 6);
}

#[test]
fn enter_loads_and_both_enters_count() {
    for key in [KeyCode::Enter, KeyCode::NumpadEnter] {
        let mut panel = panel(SaveLoadStrategy::Load);
        assert_eq!(panel.on_key_release(key), PanelEffect::Execute);
    }
}

#[test]
fn enter_on_a_quick_row_saves_at_once_and_on_a_regular_row_opens_the_name_field() {
    let mut panel = panel(SaveLoadStrategy::Save);
    assert_eq!(panel.on_key_release(KeyCode::Enter), PanelEffect::Execute);
    assert_eq!(panel.prepare_execute().as_deref(), Some(QUICK));
    panel.on_key_release(KeyCode::ArrowDown);
    panel.on_key_release(KeyCode::ArrowDown);
    assert_eq!(panel.on_key_release(KeyCode::Enter), PanelEffect::Redraw);
    assert_eq!(edit_text(&panel), Some((String::new(), 0)));
}

#[test]
fn typed_name_then_enter_saves_with_that_name() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.selected = 4;
    panel.on_key_release(KeyCode::Enter);
    type_text(&mut panel, "Мой сейв");
    assert_eq!(panel.on_key_release(KeyCode::Enter), PanelEffect::Execute);
    assert_eq!(panel.edit, None, "поле отдало текст и спряталось");
    assert_eq!(panel.prepare_execute().as_deref(), Some("Мой сейв"));
}

#[test]
fn enter_with_an_empty_name_does_nothing_and_a_second_enter_stays_silent() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.selected = 2;
    panel.on_key_release(KeyCode::Enter);
    assert_eq!(panel.on_key_release(KeyCode::Enter), PanelEffect::Redraw);
    assert_eq!(panel.edit, None);
    assert_eq!(
        panel.on_key_release(KeyCode::Enter),
        PanelEffect::None,
        "флаг стратегии остался поднят (`sub_47F4D0` его не сбрасывает)"
    );
    // Стрелка сбрасывает флаг — `Enter` снова открывает правку.
    panel.on_key_release(KeyCode::ArrowDown);
    assert_eq!(panel.on_key_release(KeyCode::Enter), PanelEffect::Redraw);
    assert!(panel.edit.is_some());
}

#[test]
fn an_arrow_while_editing_closes_the_field_without_writing() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.selected = 3;
    panel.on_key_release(KeyCode::Enter);
    type_text(&mut panel, "xyz");
    assert_eq!(panel.on_key_release(KeyCode::ArrowUp), PanelEffect::Redraw);
    assert_eq!(panel.edit, None);
    assert_eq!(panel.names[3], "");
    assert_eq!(panel.selected, 2);
}

#[test]
fn typing_overwrites_from_the_caret_and_appends_at_the_end() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.fill(rows([
        None,
        None,
        None,
        Some("abcdef"),
        None,
        None,
        None,
        None,
    ]));
    panel.set_strategy(SaveLoadStrategy::Save);
    panel.selected = 3;
    panel.on_key_release(KeyCode::Enter);
    type_text(&mut panel, "XY");
    assert_eq!(
        edit_text(&panel),
        Some((String::from("XYcdef"), 2)),
        "`edit_insertmode 0`: замена, не вставка"
    );
    panel.on_key_release(KeyCode::End);
    type_text(&mut panel, "!");
    assert_eq!(edit_text(&panel), Some((String::from("XYcdef!"), 7)));
}

#[test]
fn caret_keys_and_both_erasers_work_inside_the_name() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.selected = 2;
    panel.on_key_release(KeyCode::Enter);
    type_text(&mut panel, "abcd");
    panel.on_key_release(KeyCode::ArrowLeft);
    panel.on_key_release(KeyCode::ArrowLeft);
    assert_eq!(edit_text(&panel), Some((String::from("abcd"), 2)));
    panel.on_key_release(KeyCode::Backspace);
    assert_eq!(edit_text(&panel), Some((String::from("acd"), 1)));
    panel.on_key_release(KeyCode::Delete);
    assert_eq!(edit_text(&panel), Some((String::from("ad"), 1)));
    panel.on_key_release(KeyCode::Home);
    assert_eq!(edit_text(&panel), Some((String::from("ad"), 0)));
    panel.on_key_release(KeyCode::Backspace);
    assert_eq!(
        edit_text(&panel),
        Some((String::from("ad"), 0)),
        "в начале забой молчит"
    );
    panel.on_key_release(KeyCode::ArrowRight);
    panel.on_key_release(KeyCode::ArrowRight);
    panel.on_key_release(KeyCode::ArrowRight);
    assert_eq!(
        edit_text(&panel),
        Some((String::from("ad"), 2)),
        "дальше конца нет"
    );
    panel.on_key_release(KeyCode::Delete);
    assert_eq!(
        edit_text(&panel),
        Some((String::from("ad"), 2)),
        "в конце Delete молчит"
    );
}

#[test]
fn the_name_stops_at_eighteen_characters_and_at_the_field_width() {
    let mut panel = panel(SaveLoadStrategy::Save);
    panel.selected = 2;
    panel.on_key_release(KeyCode::Enter);
    type_text(&mut panel, "abcdefghijklmnopqrstuvwxyz");
    assert_eq!(
        edit_text(&panel).map(|(text, caret)| (text.chars().count(), caret)),
        Some((18, 18))
    );
    // Ширина: знак по 20px, каретка 20px, поле 330 — влезает 15 знаков (15·20 + 20 = 320 < 330, 16·20 + 20 = 340).
    let mut panel = self::panel(SaveLoadStrategy::Save);
    panel.selected = 2;
    panel.on_key_release(KeyCode::Enter);
    for _ in 0..18 {
        panel.type_char('W', |line| Some(20 * line.chars().count() as i32));
    }
    assert_eq!(edit_text(&panel).map(|(text, _)| text.len()), Some(15));
}

#[test]
fn execute_refuses_an_empty_name_and_an_untouched_quick_row() {
    let mut panel = panel(SaveLoadStrategy::Load);
    assert_eq!(panel.prepare_execute(), None, "дефисы быстрой строки");
    panel.selected = 5;
    assert_eq!(panel.prepare_execute(), None, "пустая строка");
}

// -- живой диалог на шипнутых таблицах -------------------------------------------------------

/// Клик с дрожью руки: нажатие, сдвиг на пиксель с зажатой кнопкой, отпускание.
fn jitter_click(
    view: &mut OptionsScreenView,
    x: i32,
    y: i32,
    at: Instant,
    config: &mut SystemConfig,
) -> OptionsOutcome {
    view.on_mouse_move(x, y, false, &*config);
    let down = view.on_mouse_down_at(x, y, config, at);
    view.on_mouse_move(x + 1, y, true, &*config);
    let up = view.on_mouse_up(x + 1, y, config);
    if up == OptionsOutcome::Idle {
        down
    } else {
        up
    }
}

fn release(view: &mut OptionsScreenView, code: KeyCode) -> OptionsOutcome {
    view.on_key(code, UiElementState::Pressed);
    view.on_key(code, UiElementState::Released)
}

fn load_only(config: &SystemConfig) -> Option<OptionsScreenView> {
    let mut view = open_mode(OptionsMode::LoadOnly, config)?;
    view.refresh_save_slots(rows([
        Some("быстрый"),
        None,
        Some("база"),
        None,
        Some("склад"),
        None,
        None,
        None,
    ]));
    Some(view)
}

fn row_centre(view: &mut OptionsScreenView, index: usize) -> (i32, i32) {
    let [l, t, r, b] = view.slot_row_rect(index, 800, 600).expect("строка");
    ((l + r) / 2, (t + b) / 2)
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_jittered_click_selects_a_row_and_a_real_double_click_loads_it() {
    let mut config = SystemConfig::default();
    let Some(mut view) = load_only(&config) else {
        return;
    };
    let (x, y) = row_centre(&mut view, 4);
    let t0 = Instant::now();
    assert_eq!(
        jitter_click(&mut view, x, y, t0, &mut config),
        OptionsOutcome::Redraw
    );
    assert_eq!(view.selected_save_row(), 4);
    assert_eq!(
        jitter_click(
            &mut view,
            x,
            y,
            t0 + Duration::from_millis(300),
            &mut config
        ),
        OptionsOutcome::LoadSlot(SaveSlot::Four),
        "двойной щелчок в пределах 500 мс грузит"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn two_slow_clicks_only_select() {
    let mut config = SystemConfig::default();
    let Some(mut view) = load_only(&config) else {
        return;
    };
    let (x, y) = row_centre(&mut view, 2);
    let t0 = Instant::now();
    jitter_click(&mut view, x, y, t0, &mut config);
    assert_eq!(
        jitter_click(
            &mut view,
            x,
            y,
            t0 + Duration::from_millis(600),
            &mut config
        ),
        OptionsOutcome::Redraw,
        "600 мс — два одиночных"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn keys_act_on_release_only() {
    let config = SystemConfig::default();
    let Some(mut view) = load_only(&config) else {
        return;
    };
    assert_eq!(
        view.on_key(KeyCode::ArrowDown, UiElementState::Pressed),
        OptionsOutcome::Idle
    );
    assert_eq!(view.selected_save_row(), 0, "нажатие не двигает");
    assert_eq!(
        release(&mut view, KeyCode::ArrowDown),
        OptionsOutcome::Redraw
    );
    assert_eq!(
        release(&mut view, KeyCode::ArrowDown),
        OptionsOutcome::Redraw
    );
    assert_eq!(view.selected_save_row(), 2);
    assert_eq!(
        release(&mut view, KeyCode::Enter),
        OptionsOutcome::LoadSlot(SaveSlot::Two)
    );
    // Пустая быстрая строка: Enter молчит.
    release(&mut view, KeyCode::ArrowUp);
    release(&mut view, KeyCode::ArrowUp);
    release(&mut view, KeyCode::ArrowDown);
    assert_eq!(view.selected_save_row(), 1);
    assert!(
        !matches!(
            release(&mut view, KeyCode::Enter),
            OptionsOutcome::LoadSlot(_)
        ),
        "пустая быстрая строка не грузится"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ok_takes_the_typed_name_and_another_button_drops_it() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };
    let t0 = Instant::now();
    let (x, y) = centre(button(&view, "save"));
    jitter_click(&mut view, x, y, t0, &mut config);
    view.refresh_save_slots(rows([None; 8]));
    release(&mut view, KeyCode::ArrowDown);
    release(&mut view, KeyCode::ArrowDown);
    release(&mut view, KeyCode::Enter);
    assert!(view.type_save_name("Сейв 1"));
    assert_eq!(view.save_edit(), Some((String::from("Сейв 1"), 6)));
    let (x, y) = centre(button(&view, "ok"));
    assert_eq!(
        jitter_click(&mut view, x, y, t0 + Duration::from_secs(1), &mut config),
        OptionsOutcome::SaveSlot(SaveSlot::Two)
    );
    assert_eq!(view.save_name(), Some("Сейв 1"));

    // Кнопка `load` прячет поле без записи.
    release(&mut view, KeyCode::ArrowDown);
    release(&mut view, KeyCode::Enter);
    view.type_save_name("zzz");
    let (x, y) = centre(button(&view, "load"));
    jitter_click(&mut view, x, y, t0 + Duration::from_secs(2), &mut config);
    assert_eq!(view.save_edit(), None);
    assert_eq!(view.save_row_name(3), Some(""));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn selection_happens_on_press_and_other_panels_ignore_keys() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };
    // На странице подсказки панель сейвов клавиатуру не получает.
    assert_eq!(release(&mut view, KeyCode::ArrowDown), OptionsOutcome::Idle);
    let Some(mut view) = load_only(&config) else {
        return;
    };
    let (x, y) = row_centre(&mut view, 6);
    // Выбор — на НАЖАТИИ ({ДИЗ} счётчик нажатий `+20`), уход курсора до отпускания его не отменяет.
    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down_at(x, y, &mut config, Instant::now());
    view.on_mouse_move(x, y + 200, true, &config);
    view.on_mouse_up(x, y + 200, &mut config);
    assert_eq!(view.selected_save_row(), 6);
}
