use super::*;
use crate::core::config::testing::ScratchConfigDir;
use crate::core::config::Setting;
use crate::level::assets::LevelAssets;
use std::path::PathBuf;

mod saveload;

/// Стенд с шипнутыми данными, как у соседних тестов `shell::scenes`: чисто пропускается, когда проприетарное дерево не смонтировано, но битое дерево молча не проходит.
fn open_mode(mode: OptionsMode, config: &SystemConfig) -> Option<OptionsScreenView> {
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: {} is not mounted", base.display());
        return None;
    }
    Some(
        OptionsScreenView::open(&Assets::new(base), mode, config)
            .expect("the shipped OptionsScreen.txt must build a dialog"),
    )
}

fn button(view: &OptionsScreenView, name: &str) -> Rect {
    view.buttons
        .iter()
        .find(|button| button.name == name)
        .unwrap_or_else(|| panic!("no `{name}` button"))
        .hotspot
        .rect
}

fn control(view: &OptionsScreenView, rec: usize) -> Rect {
    view.controls
        .iter()
        .find(|control| control.rec == rec)
        .unwrap_or_else(|| panic!("no control for record {rec}"))
        .rect
}

/// Нажатие и отпускание в одной точке — один целый клик.
fn click(
    view: &mut OptionsScreenView,
    x: i32,
    y: i32,
    config: &mut SystemConfig,
) -> OptionsOutcome {
    view.on_mouse_move(x, y, false, &*config);
    view.on_mouse_down(x, y, config);
    view.on_mouse_up(x, y, config)
}

fn centre(rect: Rect) -> (i32, i32) {
    ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2)
}

/// Десять кнопок и ровно 25 контролов, записи `0..25` без пропусков и повторов.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_tables_build_ten_buttons_and_all_twenty_five_controls() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let mut names: Vec<&str> = view.buttons.iter().map(|button| button.name).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["audio", "back", "camera", "cancel", "exit", "load", "ok", "save", "system", "video",]
    );
    assert_eq!(view.buttons.len(), 10);

    assert_eq!(view.controls.len(), 25);
    let mut recs: Vec<usize> = view.controls.iter().map(|control| control.rec).collect();
    recs.sort_unstable();
    assert_eq!(recs, (0..25).collect::<Vec<usize>>());

    // Легче всего перепутать: `System/path` — запись 3, `System/hexgrid` — запись 4, а не наоборот.
    assert_eq!(SETTINGS[3].widget, "path");
    assert_eq!(SETTINGS[4].widget, "hexgrid");
    assert_ne!(control(&view, 3), control(&view, 4));
    // `path` стоит НИЖЕ `hexgrid` на шипнутой странице (139 против 91) — это закрепляет пару.
    assert_eq!(control(&view, 4).t, 91 + view.offset.1);
    assert_eq!(control(&view, 3).t, 139 + view.offset.1);
}

/// Звуки кнопок диалога опций. Шипнутый `OptionsScreen.txt` несёт ТОЛЬКО колонку `button_sound_pushed`: наведение и отпускание молчат (слоты selected/normal пусты, у оригинала NULL-слоты), нажатие играет именованный блок — данные, не умолчание кода (ветки A/B/C — `shell::scenes`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn widget_sounds_of_the_dialog_follow_the_pushed_column() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let mut view = view;
    let mut config = config;

    // `cancel`: hover — тишина, нажатие — блок, отпускание — тишина.
    let (x, y) = centre(button(&view, "cancel"));
    view.on_mouse_move(x, y, false, &config);
    assert!(
        view.widget_sounds.played_log().is_empty(),
        "hover без колонки selected — тишина"
    );
    view.on_mouse_down(x, y, &mut config);
    assert_eq!(view.widget_sounds.played_log(), ["options_button_cancel"]);
    view.on_mouse_up(x, y, &mut config);
    assert_eq!(
        view.widget_sounds.played_log(),
        ["options_button_cancel"],
        "release без колонки normal — тишина"
    );

    // Вкладка `audio` — свой блок `options_top_button` на нажатии.
    let (x, y) = centre(button(&view, "audio"));
    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    assert_eq!(
        view.widget_sounds.played_log(),
        ["options_button_cancel", "options_top_button"]
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_dialog_is_centred_and_its_ok_button_lands_where_the_table_plus_the_offset_says() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // (800 - 471) / 2 = 164, (600 - 420) / 2 = 90 — считается в `open`, не зашито.
    assert_eq!(view.offset, (164, 90));
    assert_eq!(button(&view, "ok"), Rect::new(282, 468, 373, 506));
    assert_eq!(button(&view, "ok").l, 118 + 164);
    assert_eq!(button(&view, "ok").r, 209 + 164);
    // Ползунок гаммы — тот, который тянут все числовые тесты ниже.
    assert_eq!(control(&view, 7), Rect::new(436, 421, 566, 435));
    assert_eq!(control(&view, 7).w(), 130);
}

/// `ok` и `back` — ОДИН прямоугольник; режим решает, до какой из кнопок дойдёт клик.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shared_rectangle_belongs_to_ok_in_mode_zero_and_to_back_in_mode_one() {
    // Тест жмёт `ok`, а `ok` пишет файл ([`ScratchConfigDir`]).
    let _scratch = ScratchConfigDir::new("shared-rect");
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    assert_eq!(button(&view, "ok"), button(&view, "back"));
    assert_eq!(button(&view, "cancel"), button(&view, "exit"));

    // Режим 0: клик — `ok`, применяет и закрывает.
    let mut config = SystemConfig::default();
    let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
    let (x, y) = centre(button(&view, "ok"));
    view.on_mouse_down(x, y, &mut config);
    view.set_value(0, 0.0, &config); // stage something so `ok` has work to do
    assert_eq!(
        view.on_mouse_up(x, y, &mut config),
        OptionsOutcome::Close,
        "in mode 0 the lower-left button is `ok`"
    );
    assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));

    // Режим 1 НА СТРАНИЦЕ ПОДСКАЗКИ: тот же пиксель — `back`, закрывает БЕЗ применения.
    let mut config = SystemConfig::default();
    let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
    assert_eq!(view.active, Panel::Tip, "mode 1 opens on the tip page");
    view.set_value(0, 0.0, &config);
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(
        config.get_str("game.marks_on_walls"),
        None,
        "`back` is controller->slot1() alone -- it never runs Apply"
    );

    // Полосы сохранения/загрузки мертвы в режиме 0 и живы в режиме 1.
    assert!(!button_visible(OptionsMode::Options, Panel::Video, "save"));
    assert!(!button_visible(OptionsMode::Options, Panel::Video, "load"));
    assert!(button_visible(OptionsMode::InGame, Panel::Tip, "save"));
    assert!(button_visible(OptionsMode::InGame, Panel::Tip, "load"));
    // Режим 2 прячет вкладки и оставляет ok/cancel.
    assert!(!button_visible(
        OptionsMode::LoadOnly,
        Panel::SaveLoad,
        "video"
    ));
    assert!(button_visible(OptionsMode::LoadOnly, Panel::SaveLoad, "ok"));
    assert!(button_visible(OptionsMode::Options, Panel::Video, "video"));
}

/// Набор кнопок режима 1 НА СТРАНИЦЕ ПОДСКАЗКИ — кликом, а не вопросом [`button_visible`]: отвечают `back` и `exit`, `save`/`load` открывают панель слотов, а пара `ok`/`cancel` с теми же прямоугольниками недостижима, пока открыта страница подсказки ([`the_ingame_bottom_pair_follows_the_panel`]). Прежний тест утверждал, что пара недостижима в режиме 1 ВООБЩЕ, из-за чего изменение настроек во внутриигровом меню нельзя было применить.
///
/// [`the_ingame_bottom_pair_follows_the_panel`]: tests::the_ingame_bottom_pair_follows_the_panel
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_the_ingame_mode_the_four_level_buttons_are_live_and_ok_cancel_are_not() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };
    // `back` — диалог завершён, ничего не применено.
    let (x, y) = centre(button(&view, "back"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);

    // `exit` — хозяина просят поднять вопрос. НЕ `Close`: он молча превратил бы «выйти из игры» в «вернуться на уровень».
    let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
    let (x, y) = centre(button(&view, "exit"));
    assert_eq!(
        click(&mut view, x, y, &mut config),
        OptionsOutcome::ConfirmExit
    );
    assert_ne!(
        click(&mut view, x, y, &mut config),
        OptionsOutcome::Close,
        "`exit` must never close the dialog on its own"
    );

    // `save` и `load` на экране (режим 1 их показывает), каждая ОТКРЫВАЕТ панель слотов в своей стратегии (≙ `setStrategy(1)`/`(2)`); хозяин перечитывает строки слотов по возвращённому `SaveLoadOpened`. `ok` без выбора отказывает на панели (≙ `sub_47E850`, «пустое имя → отказ»).
    for (name, strategy) in [
        ("save", SaveLoadStrategy::Save),
        ("load", SaveLoadStrategy::Load),
    ] {
        let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
        assert!(button_visible(OptionsMode::InGame, view.active, name));
        let (x, y) = centre(button(&view, name));
        assert_eq!(
            click(&mut view, x, y, &mut config),
            OptionsOutcome::SaveLoadOpened,
            "{name}"
        );
        assert_eq!(
            view.active,
            Panel::SaveLoad,
            "{name}: панель сейвов открыта"
        );
        assert_eq!(view.save_load.strategy, strategy, "{name}");
        // При открытии выбрана верхняя строка ({ДИЗ} `sub_47D1A0`: `+156 = 0`). Запись: быстрая строка подписана `os_quicksave` — `ok` пишет в неё; загрузка: пустая быстрая строка — дефисы, `ok` молча отказывает (`sub_47E850`), сообщения нет.
        let (x, y) = centre(button(&view, "ok"));
        let expected = match strategy {
            SaveLoadStrategy::Save => OptionsOutcome::SaveSlot(SaveSlot::Zero),
            SaveLoadStrategy::Load => OptionsOutcome::Redraw,
        };
        assert_eq!(click(&mut view, x, y, &mut config), expected, "{name}");
        assert_eq!(view.saveload_error(), None, "{name}");
    }

    // Обратная сторона: пока открыта страница подсказки, `ok` и `cancel` делят прямоугольники с `back`/`exit` и проигрывают — клик в прямоугольник `cancel` попадал в `exit`, а клик в `ok` после правки записи не применял ничего.
    assert_eq!(view.active, Panel::Tip);
    view.set_value(0, 0.0, &config);
    let mut config = SystemConfig::default();
    let (x, y) = centre(button(&view, "ok"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(
        config.get_str("game.marks_on_walls"),
        None,
        "that rectangle is `back` on the tip page, and `back` never runs Apply"
    );
    assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "ok"));
    assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "cancel"));
}

/// ВОРОТА ЭТОЙ ПРАВКИ. Замер на работающем оригинале: во внутриигровом меню нижняя пара следует за ПАНЕЛЬЮ. На странице подсказки это `НАЗАД`/`ВЫХОД`; клик по любой из четырёх вкладок превращает те же два прямоугольника в `ОК`/`ОТМЕНА`, и `ОК` там реально пишет настройки. Раньше порт держал `back`/`exit` на весь режим 1, и чекбокс скрытого хода, изменённый посреди уровня, не применялся никаким кликом — это нашёл живой прогон. Путь клика проходит целиком (вкладка, чекбокс, `ok`), а не через [`button_visible`]: дефект был в том, до чего доходит КЛИК.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ingame_bottom_pair_follows_the_panel() {
    // `ok` пишет файл ([`ScratchConfigDir`]).
    let _scratch = ScratchConfigDir::new("ingame-pair");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };

    // Страница подсказки: пара уровня, не пара настроек.
    assert!(button_visible(OptionsMode::InGame, Panel::Tip, "back"));
    assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "ok"));

    // Клик по вкладке `camera` — пара меняется на каждой из четырёх вкладок.
    let (tab_x, tab_y) = centre(button(&view, "camera"));
    click(&mut view, tab_x, tab_y, &mut config);
    assert_eq!(view.active, Panel::Camera);
    for panel in [Panel::Video, Panel::Audio, Panel::System, Panel::Camera] {
        assert!(
            button_visible(OptionsMode::InGame, panel, "ok"),
            "{panel:?}: a settings tab shows ok/cancel"
        );
        assert!(
            !button_visible(OptionsMode::InGame, panel, "back"),
            "{panel:?}: ...and hides back/exit"
        );
    }

    // Снять «показывать ходы врага» (rec 15) и нажать `ok` — ключ обязан дойти до конфига.
    const ENEMY_MOVE_REC: usize = 15;
    let (check_x, check_y) = centre(control(&view, ENEMY_MOVE_REC));
    click(&mut view, check_x, check_y, &mut config);
    assert_eq!(view.values[ENEMY_MOVE_REC], 0.0, "the box is now unchecked");

    let (ok_x, ok_y) = centre(button(&view, "ok"));
    assert_eq!(
        click(&mut view, ok_x, ok_y, &mut config),
        OptionsOutcome::Redraw,
        "mode 1's `ok` applies and drops back to the tip page -- it does not close"
    );
    assert_eq!(
        config.get_str("game.hidden_movement.enemy_related.move"),
        Some("0"),
        "⛔ THE DEFECT: `ok` on a tab of the in-game menu must reach the settings"
    );
    // ...применив, режим 1 возвращается на страницу подсказки, пара меняется обратно.
    assert_eq!(view.active, Panel::Tip);
    assert!(button_visible(OptionsMode::InGame, view.active, "back"));
}

/// Режим 1 открывается на `TipOfTheDay`: это настоящий лист с настоящей шипнутой подсказкой — РИСУЕТ его `crate::level::scene`, а содержимое решается здесь.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ingame_mode_opens_on_a_tip_panel_carrying_the_first_shipped_hint() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };
    assert_eq!(view.active, Panel::Tip);
    let tip = view.tip.as_ref().expect("TipOfTheDay.txt must load");
    let crate::logic::interface::Body::Text(style) =
        &tip.widget("tip").expect("the `tip` widget").body
    else {
        panic!("`tip` must be a text widget");
    };
    assert_eq!(style.font, "mila_s");
    assert_eq!(style.color, 65280);
    // {ВЫВОД ПОРТА} ПЕРВАЯ подсказка (`TIP_INDEX`).
    assert_eq!(TIP_INDEX, 0);
    assert!(style.text.starts_with("Если ваш персонаж"));
    assert_ne!(
        style.text, "tip of the day",
        "the authored placeholder must have been overwritten"
    );
    // Коробка подсказки `65,78,407,366`, а НЕ лист страницы `55,78,417,366`.
    assert_eq!(tip.sheet.bounds(), (55, 78, 417, 366));
    // ...и каждая гарнитура панели предлагается хозяину, который предзагружает.
    assert!(view.assets().fonts.contains("mila_s"));
}

/// Клик по прямоугольнику `save` в режиме 0 не достигает ничего: кнопка скрыта.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hidden_button_is_not_clickable() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (x, y) = centre(button(&view, "save"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Idle);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_a_checkbox_flips_the_drawn_state_but_reaches_the_registry_only_on_ok() {
    let _scratch = ScratchConfigDir::new("checkbox");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // `marks` (rec 0) стартует ВКЛЮЧЁННЫМ: `sub_4908A0` регистрирует game.marks_on_walls как 1.
    assert_eq!(view.values[0], 1.0);
    let (x, y) = centre(control(&view, 0));
    assert_eq!(
        view.on_mouse_down(x, y, &mut config),
        OptionsOutcome::Redraw
    );
    assert_eq!(view.values[0], 0.0, "the drawn state flipped");
    assert!(view.wrapper.is_dirty(0));
    // Запись 0 НЕ из пяти немедленных, конфиг пока не знает.
    assert_eq!(config.get_str("game.marks_on_walls"), None);

    // Отпускание не должно перевернуть обратно.
    view.on_mouse_up(x, y, &mut config);
    assert_eq!(view.values[0], 0.0);
    assert_eq!(config.get_str("game.marks_on_walls"), None);

    // Пишет `ok`.
    let (ok_x, ok_y) = centre(button(&view, "ok"));
    assert_eq!(
        click(&mut view, ok_x, ok_y, &mut config),
        OptionsOutcome::Close
    );
    assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));
}

/// Ни один сеттер не пишет реестр настроек — даже у пяти ⚡ записей. В их списках вызываемого (`logic::options`) читатель реестра плюс вызов движка и ни одного `sub_48FC80`/`sub_48FFC0`: «немедленность» — про ДВИЖОК (`sub_4ACDA0` и родня), у порта аналога нет. Перетаскивание ничего не меняет вне экрана, фиксирует `ok`. Остаётся асимметрия пяти и остальных двадцати — РЕЗЕРВНАЯ КОПИЯ, видимая через `cancel`: сеттер гаммы её берёт, `voices` — нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_drag_only_stages_and_only_the_immediate_records_take_a_backup() {
    let _scratch = ScratchConfigDir::new("drag-stages");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // Гамма, rec 7, одна из пяти ⚡ записей.
    let rect = control(&view, 7);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    assert_eq!(view.values[7], 1.0, "the widget moved");
    assert_eq!(
        config.get_str("system.video.gamma"),
        None,
        "sub_480740 reads the registry for its backup and pokes sub_4ACDA0 -- it never writes"
    );
    assert_eq!(config.float("system.video.gamma"), 0.8, "still the default");

    // `voices`, rec 8, страница Audio — не из пяти.
    view.active = Panel::Audio;
    let rect = control(&view, 8);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    // 129/130 = 0.99230766, шаг громкости 0.01 вниз даёт 0.98999995: ползунок громкости не достигает 1.0 с последнего пикселя, в отличие от более грубой сетки гаммы 0.025.
    assert_eq!(view.values[8], 0.98999995, "the widget moved");
    assert_ne!(view.values[8], 1.0);
    assert_eq!(config.get_str("game.sound.voicesvol"), None);

    // `ok` — единственное, что фиксирует любую из них.
    let (x, y) = centre(button(&view, "ok"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(config.float("system.video.gamma"), 3.0);
    assert_eq!(config.int("game.sound.voicesvol"), 98);

    // ...и обратная сторона на свежем экране: `cancel` после тех же двух перетаскиваний пишет гамму НАЗАД (сеттер оставил копию) и не трогает `voices` (не оставил).
    let mut config = SystemConfig::default();
    let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
    let rect = control(&view, 7);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    view.active = Panel::Audio;
    let rect = control(&view, 8);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    let (x, y) = centre(button(&view, "cancel"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(
        config.get_str("system.video.gamma"),
        Some("0.8000001"),
        "Revert fed rec 7's backup through the applier, which DOES write"
    );
    assert_eq!(
        config.get_str("game.sound.voicesvol"),
        None,
        "rec 8 never set dirtyOld, so Revert had nothing to undo for it"
    );
}

/// Тестируемая формула — выдумка порта ([`OptionsScreenView::pixel_to_value`]); числа закрепляют, что она считает, а не что измерено у оригинала.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_pixel_to_value_map_hits_both_ends_and_quantizes_in_between() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let index = view
        .controls
        .iter()
        .position(|control| control.rec == 7)
        .expect("gamma");
    let rect = control(&view, 7);
    assert_eq!((rect.l, rect.r), (436, 566));

    // Левый край: 0/130 -> 0.0, применитель гаммы превращает в 0.0.
    assert_eq!(view.pixel_to_value(index, rect.l), 0.0);
    // Правый край (последний пиксель ВНУТРИ прямоугольника): 129/130 = 0.99230766, шаг 0.025 округляет ВВЕРХ до ровно 1.0.
    assert_eq!(view.pixel_to_value(index, rect.r - 1), 1.0);
    assert_ne!(view.pixel_to_value(index, rect.r - 1), 0.99230766);
    // Пиксель вне сетки: 64/130 = 0.4923077 привязывается к 0.5 — квантайзер работает.
    assert_eq!(view.pixel_to_value(index, rect.l + 64), 0.5);
    assert_ne!(view.pixel_to_value(index, rect.l + 64), 0.4923077);
    assert_eq!(view.pixel_to_value(index, rect.l + 65), 0.5);
    // Вне прямоугольника кламп держит оба конца.
    assert_eq!(view.pixel_to_value(index, rect.l - 50), 0.0);
    assert_eq!(view.pixel_to_value(index, rect.r + 50), 1.0);

    // ...и 0.5 на ползунке гаммы применитель превращает в 1.5 (`0x409FC0`: p * 3.0). Применитель пока не ЗАПУЩЕН (только `ok`/`cancel`), поэтому конверсия спрашивается напрямую, а не из реестра.
    view.on_mouse_down(rect.l + 64, rect.t + 1, &mut config);
    assert_eq!(options::to_config(7, view.values[7]), Setting::Float(1.5));
    assert_eq!(config.get_str("system.video.gamma"), None);
    // Пиксель правее прямоугольника — вообще не попадание.
    assert!(view.hit_control(rect.r, rect.t + 1).is_none());
}

/// `trunc`, не `round`: дизассемблер читает число пикселей рукоятки как `0x4BDA1E mulss xmm0,[edi+0x40]; cvttss2si` — усечение к нулю, и единственное место диалога, где эта инструкция воспроизведена. Закреплены оба пути рисования: хосты считают то же число по-разному. Значение выбрано, чтобы правила РАСХОДИЛИСЬ: пиксель 10 из 130 на сетке гаммы `0.025` — `0.075`, `130 * 0.075 = 9.75` — девять колонок усечением, десять округлением; значение на целом пикселе пропустило бы округление.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_slider_fill_truncates_the_column_count_it_never_rounds_it() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let rect = control(&view, 7);
    assert_eq!(rect.w(), 130, "every slider's region is 130 px wide");
    view.on_mouse_down(rect.l + 10, rect.t + 1, &mut config);
    view.on_mouse_up(rect.l + 10, rect.t + 1, &mut config);
    assert_eq!(view.values[7], 0.075);
    assert_eq!(rect.w() as f32 * view.values[7], 9.75, "the awkward number");

    // 1. Растровый путь (`draw_control` -> `blit_clipped`), в закрашенных колонках. Замер идёт против НЕПРОЗРАЧНОЙ подмены `progress.tga`: у настоящей полосы левый конец скруглён, две из первых девяти колонок прозрачны, счёт закрашенного мерил бы КАРТИНКУ, а не правило обрезки; тестируемая геометрия (сколько колонок `draw_control` отдаёт blit) одна.
    let index = view
        .controls
        .iter()
        .position(|control| control.rec == 7)
        .expect("gamma");
    let mut bar = Canvas::new(131, 15);
    bar.px.fill(0xFFFF_FFFF);
    view.controls[index].art = ControlArt::Slider { bar: Some(bar) };
    let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
    view.draw_control(&mut canvas, &view.controls[index]);
    let painted = (0..rect.w())
        .filter(|dx| (rect.t..rect.b).any(|y| canvas.get((rect.l + dx) as u32, y as u32) != 0))
        .count() as i32;
    assert_eq!(
        painted, 9,
        "trunc(130 * 0.075) = 9 columns; rounding would have painted 10"
    );
    assert_ne!(painted, 10);

    // 2. Квадовый путь (`render_ui`): заливка — суженный CLIP-прямоугольник, а не цикл по колонкам, поэтому число меряется на выданном квада.
    let assets = Assets::new(crate::test_support::paths::game_dir());
    let mut resources = crate::level::ui::UiResources::default();
    for logical in view.assets().pictures {
        if let Ok(image) = assets.texture_rgba(&logical) {
            resources.insert_picture(&logical, image);
        }
    }
    let mut builder = crate::level::ui::UiBuilder::new(&resources);
    view.render_ui(&mut builder, [0, 0, SCREEN_WIDTH, SCREEN_HEIGHT]);
    let frame = builder.finish();
    let track = view.controls[index]
        .logicals
        .first()
        .expect("the bar's logical path");
    assert!(track.ends_with("progress.tga"), "{track}");
    let texture = frame
        .textures
        .iter()
        .position(|texture| &texture.key == track)
        .expect("the bar's texture must be in the frame");
    // Десять ползунков делят эту картинку, гамма находится по своему углу.
    let quad = frame
        .quads
        .iter()
        .find(|quad| quad.texture == texture && quad.dst[0] == rect.l && quad.dst[1] == rect.t)
        .expect("the gamma bar must have been emitted");
    assert_eq!(
        quad.dst[2] - quad.dst[0],
        9,
        "the clip rectangle carries the same truncated width"
    );
    assert_ne!(quad.dst[2] - quad.dst[0], 10);
}

/// `ok` — это `sub_4811A0`, и его последний акт — `sub_48F120(1)`: ВЕСЬ реестр уходит в ФАЙЛ, каждый зарегистрированный ключ, без проверки «менялся ли»; остальные тесты модуля останавливаются на реестре в памяти и не видят `ok`, который не дошёл до диска. [`ScratchConfigDir`] перенаправляет запись в каталог теста.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ok_writes_the_whole_registry_to_the_settings_file() {
    let scratch = ScratchConfigDir::new("options-ok");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    assert!(scratch.saved().is_none(), "nothing has been written yet");

    // `marks` (rec 0) зарегистрирован как 1; кликаем выключить.
    let (x, y) = centre(control(&view, 0));
    view.on_mouse_down(x, y, &mut config);
    view.on_mouse_up(x, y, &mut config);
    assert_eq!(view.values[0], 0.0);
    assert!(
        scratch.saved().is_none(),
        "staging a widget must not touch the file -- only `ok` writes"
    );

    let (ok_x, ok_y) = centre(button(&view, "ok"));
    assert_eq!(
        click(&mut view, ok_x, ok_y, &mut config),
        OptionsOutcome::Close
    );

    let text = scratch.saved().expect("`ok` must have written system.cfg");
    assert!(
        text.contains("game.marks_on_walls \"0\""),
        "the edited key must be in the file:\n{text}"
    );
    // ...и записан ВЕСЬ реестр, а не только тронутый игроком ключ.
    let lines = text.split("\r\n").filter(|line| !line.is_empty()).count();
    assert_eq!(
        lines,
        crate::core::config::DEFAULTS.len() + crate::core::config::PORT_DEFAULTS.len(),
        "sub_48F120 walks every registered key"
    );
    let reloaded = SystemConfig::load();
    assert_eq!(reloaded.int("game.marks_on_walls"), 0);
    assert_eq!(
        reloaded.int("system.video.lightmaps"),
        1,
        "an untouched key was written at its registered default"
    );
}

/// `cancel` обязан обе половины: `sub_4800C0` возвращает реестр, четыре ресинхронизации вкладок возвращают виджеты.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cancel_restores_the_registry_and_the_drawn_slider_position() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // Экран открыт на зарегистрированном умолчании, 0.8 -> позиция 0.26666668.
    assert_eq!(config.float("system.video.gamma"), 0.8);
    assert_eq!(view.values[7], 0.26666668);

    let rect = control(&view, 7);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    assert_eq!(view.values[7], 1.0);
    assert_eq!(
        config.get_str("system.video.gamma"),
        None,
        "the drag staged the value and nothing more"
    );

    let (x, y) = centre(button(&view, "cancel"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    // 0.8 * 0.33333334f хранится как копия, и `0.26666668 * 3.0f` возвращается 0.8000001, а не 0.8 — мягкая версия шипнутого бага громкости у гаммы; закреплено точно, «почти 0.8» его бы скрыло.
    assert_eq!(config.float("system.video.gamma"), 0.8000001);
    assert_ne!(config.float("system.video.gamma"), 3.0);
    // ...и ВТОРАЯ половина: нарисованная позиция вернулась за реестром, на один шаг f32 ВЫШЕ старта (0.2666667 против 0.26666668), потому что ресинхронизация читает сдвинувшееся 0.8000001 — тот же круг со стороны виджета.
    assert_eq!(view.values[7], 0.2666667);
    assert_ne!(view.values[7], 0.26666668);
    assert_ne!(
        view.values[7], 1.0,
        "the widget did not stay where it was dragged"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_a_tab_switches_the_page_and_moves_the_pushed_artwork_with_it() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let index_of = |view: &OptionsScreenView, name: &str| {
        view.buttons
            .iter()
            .position(|button| button.name == name)
            .expect("tab button")
    };
    let (video, audio) = (index_of(&view, "video"), index_of(&view, "audio"));

    assert_eq!(view.active, Panel::Video);
    assert_eq!(view.draw_state(video), HotspotState::Pressed);
    assert_ne!(view.draw_state(audio), HotspotState::Pressed);

    let (x, y) = centre(button(&view, "audio"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Redraw);
    assert_eq!(view.active, Panel::Audio);
    assert_eq!(view.draw_state(audio), HotspotState::Pressed);
    assert_ne!(
        view.draw_state(video),
        HotspotState::Pressed,
        "the old tab gave the pushed picture back"
    );
    // ...и контролы страницы Video мышью больше недоступны.
    let marks = centre(control(&view, 0));
    assert!(view.hit_control(marks.0, marks.1).is_none());
    // Контролы страницы Audio доступны.
    let voices = centre(control(&view, 8));
    assert!(view.hit_control(voices.0, voices.1).is_some());
}

/// P0: тот же клик по вкладке так, как его ведёт рука — с ДВИЖЕНИЕМ мыши при зажатой кнопке. `on_mouse_move` докладывал зашитое «кнопка отпущена», нажатая вкладка возвращалась в `Hover`, а `Hotspot::on_release` срабатывает только из `Pressed`: пиксель дрожи мёртвил каждую кнопку диалога в живой игре; [`click`] выше не двигается — поэтому и не видел.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_tab_switches_even_when_the_mouse_trembles_between_press_and_release() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let audio_index = view
        .buttons
        .iter()
        .position(|button| button.name == "audio")
        .expect("tab button");
    let (x, y) = centre(button(&view, "audio"));
    assert_eq!(view.active, Panel::Video);

    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    assert_eq!(
        view.buttons[audio_index].hotspot.state,
        HotspotState::Pressed
    );
    // Дрожь: один пиксель, кнопка по-прежнему зажата.
    view.on_mouse_move(x + 1, y, true, &config);
    assert_eq!(
        view.buttons[audio_index].hotspot.state,
        HotspotState::Pressed,
        "a move with the button HELD must not un-press it"
    );
    assert_eq!(
        view.on_mouse_up(x + 1, y, &mut config),
        OptionsOutcome::Redraw
    );
    assert_eq!(view.active, Panel::Audio);
}

/// Обратная сторона, из-за которой правка не может просто игнорировать движения: нажатие, утащенное С вкладки и отпущенное снаружи, ничего не переключает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_press_dragged_off_a_tab_and_released_outside_switches_nothing() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (x, y) = centre(button(&view, "audio"));
    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    // Вне кнопки целиком — в правом нижнем углу диалога виджета нет.
    let (off_x, off_y) = (view.offset.0 + 5, view.offset.1 + 5);
    assert!(view.button_rect("audio").expect("tab").contains(x, y));
    assert!(!view
        .button_rect("audio")
        .expect("tab")
        .contains(off_x, off_y));
    view.on_mouse_move(off_x, off_y, true, &config);
    // `Idle`, даже не перерисовка: уход с прямоугольника уже вернул подсветку, отпускание не меняет состояния.
    assert_eq!(
        view.on_mouse_up(off_x, off_y, &mut config),
        OptionsOutcome::Idle
    );
    assert_ne!(
        view.active,
        Panel::Audio,
        "a release outside the tab must not open it"
    );
    assert_eq!(view.active, Panel::Video);
}

/// Alt-Tab с зажатой кнопкой: фронт `Released` уйдёт другому окну, диалог должен сам сбросить нажатие, иначе кнопка навсегда нарисована нажатой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn losing_the_focus_leaves_no_button_pressed_and_no_drag_running() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (x, y) = centre(button(&view, "cancel"));
    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    assert!(view.any_button_held());

    view.on_focus_lost(x, y, &config);
    assert!(
        !view.any_button_held(),
        "the pressed picture must not survive an Alt-Tab"
    );
    assert_eq!(view.dragging, None);
    // ...и отпускание, вернувшееся с фокусом, не принадлежит больше никакому нажатию.
    view.on_mouse_up(x, y, &mut config);
    assert_ne!(
        view.active,
        Panel::Audio,
        "a cancelled press must not act on return"
    );

    // То же для ползунка: перетаскивание кончается, значение остаётся там, куда его поставило НАЖАТИЕ (`dragging` индексирует `controls`, не запись: гамма — запись 7, контрол 5).
    let rect = control(&view, 7);
    let gamma = view
        .controls
        .iter()
        .position(|control| control.rec == 7)
        .expect("the gamma slider");
    assert_eq!(gamma, 5);
    view.on_mouse_down(rect.l, rect.t + 1, &mut config);
    assert_eq!(view.dragging, Some(gamma));
    assert_eq!(view.values[7], 0.0);
    view.on_focus_lost(rect.r - 1, rect.t + 1, &config);
    assert_eq!(view.dragging, None);
    assert_eq!(
        view.values[7], 0.0,
        "the position the player never released on is not committed"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn render_paints_the_frame_inside_the_dialog_and_nothing_outside_it() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
    view.render(&mut canvas);

    // (164 + 471/2, 90 + 420/2) = (399, 300) — середина кадра.
    let inside = canvas.get(399, 300);
    let outside = canvas.get(10, 10);
    assert_eq!(outside, 0, "the canvas outside the dialog is untouched");
    assert_ne!(inside, outside, "the frame must have been drawn");
    assert_eq!(inside >> 24, 0xFF, "frame.tga is 24-bit, i.e. opaque");

    // Пиксель сразу правее правого края кадра нетронут, сразу внутри — нет: обе стороны границы диалога.
    assert_eq!(canvas.get((164 + 471) as u32, 300), 0);
    assert_ne!(canvas.get((164 + 470) as u32, 300), 0);
}

/// Колонка Canvas, которую сэмплирует физическая колонка экрана, с точной моделью презентации: полноэкранный треугольник `window.rs` покрывает letterbox-вьюпорт с `uv = 0..1`, сэмплер `FilterMode::Nearest`, поэтому тексель — `floor(uv * size)` в ЦЕНТРЕ пикселя экрана.
fn sampled_texel(viewport: skin_ui::window::Viewport, x: u32, y: u32) -> (u32, u32) {
    let u = (f64::from(x - viewport.x) + 0.5) / f64::from(viewport.width);
    let v = (f64::from(y - viewport.y) + 0.5) / f64::from(viewport.height);
    (
        (u * f64::from(viewport.logical_size.0)) as u32,
        (v * f64::from(viewport.logical_size.1)) as u32,
    )
}

/// `[(цвет, длина серии), …]` строки пикселей.
fn runs(row: &[u32]) -> Vec<(u32, usize)> {
    let mut out: Vec<(u32, usize)> = Vec::new();
    for &pixel in row {
        match out.last_mut() {
            Some((colour, len)) if *colour == pixel => *len += 1,
            _ => out.push((pixel, 1)),
        }
    }
    out
}

/// Чёрный разделитель полосы — единственный структурный цвет `progress.tga`. Сами полосы НЕ одноцветны (`ffaf1414` со светлой колонкой `ffe01717` на дальнем конце), у одной есть прозрачная колонка, сквозь которую виден лист, поэтому «полоса» — «всё между двумя разделителями», а не «серия одного цвета».
const SEPARATOR: u32 = 0xFF00_0000;

/// Ширины промежутков между разделителями и самих разделителей. Первые две и последняя колонки картинки прозрачны, поэтому первый и последний промежуток — лист, а не полосы; вызывающий их отбрасывает.
fn bars_and_separators(row: &[u32]) -> (Vec<usize>, Vec<usize>) {
    let classified: Vec<u32> = row
        .iter()
        .map(|pixel| u32::from(*pixel == SEPARATOR))
        .collect();
    let mut bars = Vec::new();
    let mut separators = Vec::new();
    for (is_separator, len) in runs(&classified) {
        if is_separator == 1 {
            separators.push(len);
        } else {
            bars.push(len);
        }
    }
    (bars, separators)
}

/// Дефект живого прогона: «полосы в настройках нарисованы неровно», замер на настоящем кадре. Арт неровен НАМЕРЕННО — в `progress.tga` 21 полоса `3,3,3,3,3,3,4,4,4,4,4,5,5,5,5,6,6,6,7,7,15` px с разделителями 1 px, это шипнутый масштаб, не баг. Багом было, что показ Canvas 800×600 с дробным масштабом перерезал узор: на прежних 1280×720 (×1.2) шесть первых полос 3 px выходили `3,3,4,4,4,3`, разделители — `1,2,1,1,1,1`. Тест меряет полосу ДВАЖДЫ — в Canvas и после nearest-пересэмплирования на экран — и требует, чтобы каждая серия на экране была ровно `k ×` серии Canvas; держится, лишь пока `letterbox` привязан к целому `k`, на вьюпорте ×1.2 падает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn on_screen_the_slider_bars_are_the_art_multiplied_by_a_whole_scale() {
    use skin_ui::window::letterbox;

    let config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // Гамма (rec 7), сдвинутая вправо до упора, чтобы горели все 21 полоса; пишется напрямую: измеряется РИСОВАНИЕ, а не правило перетаскивания тестов выше.
    view.values[7] = 1.0;
    let rect = control(&view, 7);
    let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
    view.render(&mut canvas);

    // Строка через середину полосы и она же, пересэмплированная на экран.
    let row = (rect.t + 7) as u32;
    let art: Vec<u32> = (rect.l..rect.r)
        .map(|x| canvas.get(x as u32, row))
        .collect();
    let presented = |viewport: skin_ui::window::Viewport| -> Vec<u32> {
        let screen_y = (viewport.y..viewport.y + viewport.height)
            .find(|y| sampled_texel(viewport, viewport.x, *y).1 == row)
            .expect("the bar's row must be on screen");
        (viewport.x..viewport.x + viewport.width)
            .map(|x| sampled_texel(viewport, x, screen_y))
            .filter(|(tx, _)| (rect.l..rect.r).contains(&(*tx as i32)))
            .map(|(tx, ty)| canvas.get(tx, ty))
            .collect()
    };

    // 1. Арт в Canvas: шипнутый масштаб, который порт менять не должен.
    let (art_bars, art_separators) = bars_and_separators(&art);
    assert_eq!(
        art_bars[1..art_bars.len() - 1],
        [3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 15],
        "the shipped progress.tga, unchanged by the port"
    );
    assert_eq!(art_separators, vec![1; 22], "every separator is 1 px");

    // 2. На экране, для окна по умолчанию и двух других: каждая серия ровно `k ×` серии Canvas, возможно лишь при ЦЕЛОМ масштабе презентации.
    for (surface, k) in [
        ((1600u32, 1200u32), 2usize),
        ((1280, 720), 1),
        ((3440, 1440), 2),
    ] {
        let viewport = letterbox(surface, (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32));
        assert_eq!(
            (viewport.width as usize, viewport.height as usize),
            (800 * k, 600 * k),
            "{surface:?} must present at ×{k}"
        );
        let screen = presented(viewport);
        let (bars, separators) = bars_and_separators(&screen);
        assert_eq!(
            bars[1..bars.len() - 1],
            [3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 15].map(|width| width * k),
            "{surface:?}: on screen every bar is exactly ×{k} of the art"
        );
        assert_eq!(
            separators,
            vec![k; 22],
            "{surface:?}: and so is every separator"
        );
        // Сильнейшая форма: строка экрана — строка арта с каждым пикселем, повторённым `k` раз; ни одна колонка не дублируется чаще соседней.
        let repeated: Vec<u32> = art
            .iter()
            .flat_map(|p| std::iter::repeat_n(*p, k))
            .collect();
        assert_eq!(screen, repeated, "{surface:?}");
    }

    // 3. Контр-замер, называющий дефект: на вьюпорте ×1.2 прежнего умолчания 1280×720 шесть полос по 3 px выходят `3,3,4,4,4,3`, разделители `1,2,1,1,1,1` — то, что сфотографировал владелец.
    let stretched = skin_ui::window::Viewport::with_logical(160, 0, 960, 720, (800, 600));
    let (bars, separators) = bars_and_separators(&presented(stretched));
    assert_eq!(
        bars[1..bars.len() - 1],
        [3, 3, 4, 4, 4, 3, 4, 4, 4, 4, 4, 6, 6, 6, 6, 8, 7, 7, 8, 9, 18],
        "the ×1.2 row, digit for digit as the measurement recorded it"
    );
    assert_eq!(
        separators,
        vec![1, 2, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1]
    );
    assert_ne!(
        separators,
        vec![1; 22],
        "a fractional scale cannot keep the separators equal -- that is the whole defect"
    );
}

/// Другая половина привязки к целому масштабу: она двигает положение каждой кнопки на экране, и отображение физическое→Canvas обязано двигаться вместе, иначе диалог перестаёт принимать клики. Тест гонит настоящую цепь `letterbox` → `surface_to_logical` → собственный hit-test диалога от ФИЗИЧЕСКИХ пикселей окна, при ×1 (со смещением чёрных полос) и ×2 (без полос, два пикселя экрана на пиксель Canvas). Он ещё и двигает мышь на физический пиксель МЕЖДУ нажатием и отпусканием: тест клика без этого слеп — `Hotspot::on_mouse` пересчитывает состояние из `(inside, down)`, и движение «кнопка отпущена» молча роняет нажатие (так 1876 зелёных тестов пропустили, что в живой игре не работала ни одна кнопка).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_in_window_pixels_still_lands_on_ok_at_both_whole_scales() {
    use skin_ui::window::{letterbox, surface_to_logical};

    let _scratch = ScratchConfigDir::new("letterbox-hit");
    let mut config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (cx, cy) = centre(button(&view, "ok"));

    for (surface, k) in [((1280u32, 720u32), 1i32), ((1600, 1200), 2)] {
        let viewport = letterbox(surface, (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32));
        let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
        // Где физически центр `ok`, с чёрными полосами.
        let physical = (
            f64::from(viewport.x) + f64::from(cx * k) + 0.5,
            f64::from(viewport.y) + f64::from(cy * k) + 0.5,
        );
        let (x, y) = surface_to_logical(viewport, physical).expect("inside the canvas");
        assert_eq!(
            (x, y),
            (cx, cy),
            "{surface:?}: ×{k} maps back to `ok`'s centre"
        );

        view.on_mouse_move(x, y, false, &config);
        assert_eq!(
            view.on_mouse_down(x, y, &mut config),
            OptionsOutcome::Redraw,
            "{surface:?}: the press reached `ok` and asked for a repaint"
        );
        // Дрожь: один ФИЗИЧЕСКИЙ пиксель вправо через тот же вьюпорт, кнопка зажата.
        let (jx, jy) = surface_to_logical(viewport, (physical.0 + 1.0, physical.1))
            .expect("one pixel over is still inside `ok`");
        view.on_mouse_move(jx, jy, true, &config);
        view.set_value(0, 0.0, &config);
        assert_eq!(
            view.on_mouse_up(jx, jy, &mut config),
            OptionsOutcome::Close,
            "{surface:?}: the press must survive the jitter and fire `ok`"
        );
        assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));
        config = SystemConfig::default();

        // ...и точка в чёрной полосе не должна достигать диалога вообще.
        if viewport.x > 0 {
            assert_eq!(surface_to_logical(viewport, (0.0, physical.1)), None);
        }
        if viewport.y > 0 {
            assert_eq!(surface_to_logical(viewport, (physical.0, 0.0)), None);
        }
    }
}

/// Режимы 1 и 2 выразимы, хотя их панели не рисуются: стартовая панель и набор кнопок — то, что говорит `sub_4807E0`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_options_mode_starts_on_the_panel_the_original_selects() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    assert_eq!(view.active, Panel::Video);
    assert_eq!(
        open_mode(OptionsMode::InGame, &config).unwrap().active,
        Panel::Tip
    );
    assert_eq!(
        open_mode(OptionsMode::LoadOnly, &config).unwrap().active,
        Panel::SaveLoad
    );
    // Панель без настроек не имеет вкладки: на ней нечего hit-test'ить и рисовать — правило «отсутствующая панель ничего не рисует».
    assert_eq!(Panel::Tip.tab(), None);
    assert_eq!(Panel::SaveLoad.tab(), None);
    assert_eq!(Panel::Video.tab(), Some(Tab::Video));
}

/// Вид над каталогом без данных игры отвечает `None`, а не паникует.
#[test]
fn a_missing_data_tree_yields_no_dialog() {
    let assets = Assets::new(PathBuf::from("/nonexistent-kdr-root"));
    assert!(
        OptionsScreenView::open(&assets, OptionsMode::Options, &SystemConfig::default()).is_none()
    );
}

/// Панель сейвов накрывает вкладки, которые лежат под её листом: у «Власти Закона» с `PoLmis` лист `SaveLoad.txt` (`9,23,364,324`) накрывает вкладки (`y 62..86`), и они не рисуются и не ловят щелчок, пока панель открыта; `сохранить`/`загрузить` и нижняя пара — вне листа и живы. У ремастера лист вкладок не задевает — вкладки на месте.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_save_panel_covers_the_tabs_under_its_sheet() {
    let config = SystemConfig::default();
    let check = |base: PathBuf, tabs_covered: bool| {
        let mut view =
            OptionsScreenView::open(&Assets::new(base), OptionsMode::InGame, &config).unwrap();
        view.active = Panel::SaveLoad;
        for tab in ["video", "audio", "system", "camera"] {
            assert_eq!(
                view.visible_button_rect(tab, SCREEN_WIDTH, SCREEN_HEIGHT)
                    .is_none(),
                tabs_covered,
                "{tab}"
            );
        }
        for name in ["save", "load", "ok", "cancel"] {
            assert!(
                view.visible_button_rect(name, SCREEN_WIDTH, SCREEN_HEIGHT)
                    .is_some(),
                "{name}"
            );
        }
        view.active = Panel::Video;
        assert!(view
            .visible_button_rect("video", SCREEN_WIDTH, SCREEN_HEIGHT)
            .is_some());
    };
    check(crate::test_support::paths::game_dir(), false);
    let Some(stock) = crate::testkit::paths::stock_dir() else {
        crate::testkit::skip::no_data("KDR_STOCK_DIR");
        return;
    };
    check(stock, true);
}
