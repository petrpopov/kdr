//! Тесты меню: ресурсы экранов, клики, звуки виджетов, загрузка, выход, клавиши.

use super::*;

#[test]
fn assets_resolve_screens_films_and_clips() {
    let base = std::path::PathBuf::from("/game");
    let assets = Assets::new(base.clone());

    assert_eq!(
        assets.screen_file("MainMenu"),
        base.join("scripts/interface/MainMenu.txt")
    );
    // Файлов нет — пути к самим `.bik` (их и откроет `video::ClipSource`).
    assert_eq!(assets.film("pub_logo"), base.join("Video/pub_logo.bik"));
    assert_eq!(
        assets.clip("binks-kdr/rain.bik"),
        base.join("binks-kdr/rain.bik")
    );
}

#[test]
fn assets_resolve_pack_root_and_windows_case_insensitively() {
    let root = std::env::temp_dir().join(format!(
        "kdr-assets-{}-{}",
        std::process::id(),
        std::thread::current()
            .name()
            .unwrap_or("asset-test")
            .replace("::", "-") // `:` в имени каталога запрещён на Windows
    ));
    // Оригинал сначала ищет файл по рабочему каталогу: кладём арт с другим регистром под написание, которым пользуются собственные пути движка.
    let actual_dir = root.join("Pictures/Interface");
    std::fs::create_dir_all(&actual_dir).unwrap();
    let actual = actual_dir.join("Button.tga");
    std::fs::write(&actual, b"test").unwrap();

    let assets = Assets::new(root.clone());
    let resolved = assets.asset("pictures/interface/button.tga");
    assert_eq!(
        std::fs::read(&resolved).unwrap(),
        b"test",
        "original VFS paths are Windows-case-insensitive and rooted at the working directory"
    );

    std::fs::remove_dir_all(root).unwrap();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn real_main_menu_button_resolves_across_pack_overlays() {
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        return;
    }
    let assets = Assets::new(base);
    assert!(
        assets
            .asset("pictures/interface/MainMenu/game.tga")
            .is_file(),
        "button art lives in kdr_pictures/datavz, not kdr_scripts"
    );
}

#[test]
fn menu_scene_exit_asks_first_and_a_leaf_form_returns_to_main_menu() {
    let _audio = crate::test_support::audio_singleton();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());

    // (4799F0→47A9C0): выхода по клику больше нет. Без дерева данных вопрос построить нечем, и кнопка ничего не делает: Quit достижим только согласием с настоящим вопросом (tests/parity_menu_exit.rs).
    assert!(matches!(menu.act(MenuAction::Exit), SceneCmd::Redraw));
    assert!(!menu.exit_question_pending());
    assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
    assert_eq!(menu.active, "OptionsMenu");
    assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
    assert_eq!(menu.active, "MainMenu");
}

#[test]
fn main_menu_game_button_opens_game_menu_instead_of_starting_a_level() {
    let _audio = crate::test_support::audio_singleton();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    assert!(matches!(menu.act(MenuAction::Game), SceneCmd::Redraw));
    assert_eq!(menu.active, "GameMenu");
}

#[test]
fn new_game_load_error_switches_to_canvas_diagnostic() {
    let _audio = crate::test_support::audio_singleton();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    // `new` живёт на GameMenu, а не на MainMenu.
    let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
    assert!(matches!(
        menu.act(MenuAction::NewGame),
        SceneCmd::Switch(SceneNode::Canvas(_))
    ));
}

/// Новая игра начинается с пустого списка допущенных героев, что бы ни набрала прошлая партия
/// этого же запуска. {ДИЗ} кнопка `new` (`0x47A276 call 0x5C28F0`) → `sub_5C2970` →
/// `0x5C2998 call 0x5CA090` / `0x5C299F call 0x5CAC80`, а `sub_5CAC80` кончается
/// `0x5CACA3 lea ecx, [edi + 0x8c]` / `jmp 0x4B6350` — очисткой таблицы `+0x8C`.
#[test]
fn new_game_empties_the_hero_roster_of_the_previous_game() {
    let _audio = crate::test_support::audio_singleton();
    crate::logic::squad::roster::reset();
    crate::logic::squad::roster::with(|roster| {
        roster.allow("jerom");
        roster.allow("dinara");
    });
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
    let _ = menu.act(MenuAction::NewGame);
    assert!(
        crate::logic::squad::roster::peek(crate::logic::squad::HeroRoster::is_empty),
        "новая игра обязана начинаться с пустого списка допущенных"
    );
}

/// Нечитаемый экран больше не молчит: если `.txt` экрана не читается или не разбирается, остаётся заметка с именем экрана и файла. Иначе на чужом дереве данных отказ неотличим от пустого меню.
#[test]
fn an_unreadable_screen_leaves_a_diagnostic_note() {
    let _audio = crate::test_support::audio_singleton();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent-kdr-volna1".into()));
    let menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    assert!(
        !menu.screen_notes().is_empty(),
        "форма поверх пустого корня обязана оставить диагностическую заметку"
    );
    let note = &menu.screen_notes()[0];
    assert!(
        note.contains("MainMenu.txt"),
        "заметка называет файл: {note}"
    );
    assert!(
        note.contains("не читается") || note.contains("не парсится"),
        "заметка называет причину: {note}"
    );
}

/// Виджет-ролик без файла тоже оставляет заметку с путём клипа — тот же канал, что у `play_film` с неоткрывшимся роликом.
#[test]
fn a_missing_video_widget_clip_leaves_a_diagnostic_note() {
    let _audio = crate::test_support::audio_singleton();
    let root = std::env::temp_dir().join(format!(
        "kdr-note-screen-{}-{}",
        std::process::id(),
        std::thread::current()
            .name()
            .unwrap_or("note-test")
            .replace("::", "-") // `:` в имени каталога запрещён на Windows
    ));
    let screens = root.join("Scripts/interface");
    std::fs::create_dir_all(&screens).unwrap();
    std::fs::write(
        screens.join("NoteScreen.txt"),
        "name\ttype\tregion\timage\r\n\
             \t\t0,0,800,600\t\r\n\
             rain\twidget\t172,120,626,553\tbinks-kdr/rain.bik\r\n",
    )
    .unwrap();

    let assets = std::rc::Rc::new(Assets::new(root.clone()));
    let menu = MenuScene::open(assets, "NoteScreen", SystemConfig::default());
    let note = menu
        .screen_notes()
        .iter()
        .find(|note| note.contains("binks-kdr/rain.bik"))
        .expect("нет заметки о нечитаемом клипе виджета");
    assert!(note.contains("rain"), "заметка называет виджет: {note}");

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_two_button_tables_are_not_mixed() {
    assert_eq!(action_for("MainMenu", "new"), None);
    assert_eq!(action_for("GameMenu", "game"), None);
    assert_eq!(action_for("MainMenu", "game"), Some(MenuAction::Game));
    assert_eq!(action_for("GameMenu", "new"), Some(MenuAction::NewGame));
}

/// Два мёртвых кода `sub_47A1F0` всё равно остаются КНОПКАМИ: отображение их в `None` превратило бы их в статичные картинки без подсветки и звука клика.
#[test]
fn inert_game_menu_buttons_stay_buttons() {
    assert_eq!(
        action_for("GameMenu", "multiplayer"),
        Some(MenuAction::Multiplayer)
    );
    assert_eq!(
        action_for("GameMenu", "training"),
        Some(MenuAction::Training)
    );
    assert_eq!(action_for("GameMenu", "load"), Some(MenuAction::Load));
    assert_eq!(action_for("GameMenu", "back"), Some(MenuAction::Back));
}

/// На `OptionsMenu` нет ни одной кнопки, а общий откат на остальных подформах по-прежнему делает кнопку из `exit`/`back`. Обе стороны одного правила.
#[test]
fn no_widget_of_the_options_menu_is_a_button_any_more() {
    let _audio = crate::test_support::audio_singleton();
    for name in ["exit", "back", "game", "options", "cinematics", "credits"] {
        assert_eq!(action_for("OptionsMenu", name), None, "{name}");
    }
    assert_eq!(action_for("VideoMenu", "exit"), Some(MenuAction::Back));
    assert_eq!(action_for("CreditsMenu", "back"), Some(MenuAction::Back));
}

/// Весь жест целиком: нажатие, дрожь на ОДИН пиксель, отпускание — действие всё равно срабатывает (форма переключается).
#[test]
fn a_click_fires_after_the_hand_trembles_one_pixel_between_press_and_release() {
    let mut menu = menu_with_one_options_button();
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    assert_eq!(menu.hotspots[0].state, skin_ui::widget::HotspotState::Hover);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    assert!(menu.mouse_down, "the press has to be latched somewhere");
    assert_eq!(
        menu.hotspots[0].state,
        skin_ui::widget::HotspotState::Pressed
    );

    // Дрожь: именно это событие раньше отжимало кнопку.
    menu.on_event(UiEvent::MouseMove { x: 151, y: 120 }, &mut ctx);
    assert_eq!(
        menu.hotspots[0].state,
        skin_ui::widget::HotspotState::Pressed,
        "a move with the button HELD must not release it"
    );

    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(menu.active, "OptionsMenu", "the action fired");
    assert!(!menu.mouse_down);
}

/// Обратная сторона правила, из-за которой починка не может просто игнорировать движение: нажатие, ушедшее С кнопки и отпущенное там, не вызывает НИЧЕГО. Так ведёт себя кнопка оригинала, порт обязан сохранить.
#[test]
fn a_press_that_leaves_the_button_and_is_released_outside_fires_nothing() {
    let mut menu = menu_with_one_options_button();
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: 600, y: 500 }, &mut ctx);
    assert_eq!(
        menu.hotspots[0].state,
        skin_ui::widget::HotspotState::Normal,
        "off the rectangle the button is not pressed and not even lit"
    );
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(
        menu.active, "MainMenu",
        "a release outside the button must not act"
    );

    // ...а возврат ДО отпускания снова взводит её, как у `SkinnedWindow`.
    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: 600, y: 500 }, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(menu.active, "OptionsMenu", "re-armed, the release fires");
}

/// Alt-Tab посреди клика: `MouseUp` не придёт, поэтому флаг и нажатую картинку надо сбросить здесь, иначе кнопка залипнет до конца сеанса.
#[test]
fn losing_the_focus_with_the_button_held_leaves_nothing_pressed() {
    let mut menu = menu_with_one_options_button();
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    assert_eq!(
        menu.hotspots[0].state,
        skin_ui::widget::HotspotState::Pressed
    );

    menu.on_event(UiEvent::Focused(false), &mut ctx);
    assert!(
        !menu.mouse_down,
        "the held flag must not survive an Alt-Tab"
    );
    assert_ne!(
        menu.hotspots[0].state,
        skin_ui::widget::HotspotState::Pressed,
        "the button must leave its pressed picture"
    );
    assert_eq!(menu.hotspots[0].state, skin_ui::widget::HotspotState::Hover);

    // Отпускание, вернувшееся вместе с фокусом, уже не относится ни к какому нажатию.
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(
        menu.active, "MainMenu",
        "a press cancelled by Alt-Tab must not act"
    );
}

/// Ключ `port.sound.hover_fallback`: кнопка без своего звука наведения (так в `OptionsScreen.txt`: есть только `button_sound_pushed`) при включённом ключе играет блок журнала; кнопка с данными (`MainMenu.txt`) играет свой всегда; выключенный ключ и отключённая кнопка молчат. Ключ читается из настоящего `system.cfg` с умолчанием «выключено».
#[test]
fn hover_fallback_plays_the_journal_block_only_for_buttons_without_their_own() {
    use HotspotState::{Disabled, Hover, Normal};
    let options_button = WidgetSounds {
        pushed: "options_top_button".into(),
        ..WidgetSounds::default()
    };
    let main_menu_button = WidgetSounds {
        normal: "mainmenu_button_normal".into(),
        selected: "mainmenu_button_selected".into(),
        pushed: "mainmenu_button_pushed".into(),
    };
    assert!(
        !SystemConfig::parse("").flag(crate::core::config::HOVER_SOUNDS_KEY),
        "умолчание — как в оригинале"
    );
    assert!(SystemConfig::parse("port.sound.hover_fallback \"1\"\r\n")
        .flag(crate::core::config::HOVER_SOUNDS_KEY));
    // Выключено: окно настроек молчит.
    assert!(widget_mouse_sounds_with(&options_button, Normal, true, false, false).is_empty());
    // Включено: вход курсора играет блок журнала, повторное движение внутри — нет, уход молчит.
    assert_eq!(
        widget_mouse_sounds_with(&options_button, Normal, true, false, true),
        vec!["journal_button_selected"]
    );
    assert!(widget_mouse_sounds_with(&options_button, Hover, true, false, true).is_empty());
    assert!(widget_mouse_sounds_with(&options_button, Hover, false, false, true).is_empty());
    // Нажатие по-прежнему играет свой блок из данных, после наведения.
    assert_eq!(
        widget_mouse_sounds_with(&options_button, Normal, true, true, true),
        vec!["journal_button_selected", "options_top_button"]
    );
    // Данные главнее запасного блока.
    assert_eq!(
        widget_mouse_sounds_with(&main_menu_button, Normal, true, false, true),
        vec!["mainmenu_button_selected"]
    );
    // Отключённая кнопка молчит.
    assert!(widget_mouse_sounds_with(&options_button, Disabled, true, true, true).is_empty());
}

/// Отображение переходов на слоты звука {ДИЗ 0x4BD3E0/0x4BD5F0} на чистой функции.
#[test]
fn widget_sound_mapping_follows_the_original_branches() {
    use HotspotState::{Disabled, Hover, Normal, Pressed};
    let sounds = WidgetSounds {
        normal: "b_normal".into(),
        pushed: "b_pushed".into(),
        selected: "b_selected".into(),
    };
    // Ветка A: вход курсора из Normal — selected, кнопка мыши ни при чём.
    assert_eq!(
        widget_mouse_sounds(&sounds, Normal, true, false),
        vec!["b_selected"]
    );
    // Вход с ЗАЖАТОЙ кнопкой — обе ветки подряд: selected, затем pushed.
    assert_eq!(
        widget_mouse_sounds(&sounds, Normal, true, true),
        vec!["b_selected", "b_pushed"]
    );
    // Ветка B: нажатие из Hover — pushed.
    assert_eq!(
        widget_mouse_sounds(&sounds, Hover, true, true),
        vec!["b_pushed"]
    );
    // Дрожь между press и release (Pressed → Pressed) — молчит.
    assert_eq!(
        widget_mouse_sounds(&sounds, Pressed, true, true),
        Vec::<&str>::new()
    );
    // Задержался на кнопке без нажатия — молчит.
    assert_eq!(
        widget_mouse_sounds(&sounds, Hover, true, false),
        Vec::<&str>::new()
    );
    // Уход из Selected — молча; уход из Pushed — normal {ДИЗ 0x4BD5F0}.
    assert_eq!(
        widget_mouse_sounds(&sounds, Hover, false, false),
        Vec::<&str>::new()
    );
    assert_eq!(
        widget_mouse_sounds(&sounds, Pressed, false, true),
        vec!["b_normal"]
    );
    // Disabled молчит раньше всех веток (`this[93] != 0`).
    assert_eq!(
        widget_mouse_sounds(&sounds, Disabled, true, true),
        Vec::<&str>::new()
    );
    // Ветка C: клик — normal; отпускание мимо — молчит.
    assert_eq!(widget_release_sound(&sounds, true), Some("b_normal"));
    assert_eq!(widget_release_sound(&sounds, false), None);
    // Пустая колонка — слот NULL у оригинала, тишина у порта.
    let silent = WidgetSounds {
        pushed: "b_pushed".into(),
        ..WidgetSounds::default()
    };
    assert_eq!(
        widget_mouse_sounds(&silent, Normal, true, false),
        Vec::<&str>::new()
    );
    assert_eq!(widget_release_sound(&silent, true), None);
}

/// Кнопка с колонками OptionsScreen (только pushed): наведение молчит, нажатие звучит.
#[test]
fn a_pushed_only_button_sounds_on_press_and_stays_silent_on_hover() {
    let sounds = WidgetSounds {
        pushed: "options_button_ok".into(),
        ..WidgetSounds::default()
    };
    use HotspotState::{Hover, Normal, Pressed};
    assert_eq!(
        widget_mouse_sounds(&sounds, Normal, true, false),
        Vec::<&str>::new()
    );
    assert_eq!(
        widget_mouse_sounds(&sounds, Hover, true, true),
        vec!["options_button_ok"]
    );
    assert_eq!(widget_release_sound(&sounds, true), None);
    let _ = Pressed;
}

/// Меню с одной озвученной кнопкой: полный клик играет selected → pushed → normal в порядке оригинала, и журнал виден БЕЗ звуковой системы (шов, как `ui_log`).
#[test]
fn a_full_click_plays_selected_pushed_normal_in_order() {
    let mut menu = menu_with_one_options_button();
    menu.hotspot_sounds.push(WidgetSounds {
        normal: "mainmenu_button_normal".into(),
        pushed: "mainmenu_button_pushed".into(),
        selected: "mainmenu_button_selected".into(),
    });
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    // Дрожь руки между нажатием и отпусканием обязательна.
    menu.on_event(UiEvent::MouseMove { x: 151, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);

    assert_eq!(
        menu.widget_sounds.played_log(),
        [
            "mainmenu_button_selected",
            "mainmenu_button_pushed",
            "mainmenu_button_normal"
        ],
        "hover → selected, press → pushed, release → normal [ДИЗ 0x4BD3E0 A/B/C]"
    );
}

/// Кнопка без звуковых колонок (`HotspotSounds::default()`) молчит: пустые слоты — данные, а не умолчание кода.
#[test]
fn a_default_hotspot_stays_silent() {
    let mut menu = menu_with_one_options_button();
    menu.hotspot_sounds.push(WidgetSounds::default());
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: 151, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert!(menu.widget_sounds.played_log().is_empty());
}

/// Уход с нажатой кнопки играет normal {ДИЗ 0x4BD5F0}, а возврат с ещё зажатой кнопкой — снова selected и pushed (ветка A кнопку мыши не проверяет).
#[test]
fn leaving_pressed_plays_normal_and_dragging_back_in_replays_both() {
    let mut menu = menu_with_one_options_button();
    menu.hotspot_sounds.push(WidgetSounds {
        normal: "n".into(),
        pushed: "p".into(),
        selected: "s".into(),
    });
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx); // s
    menu.on_event(UiEvent::MouseDown, &mut ctx); // p
    menu.on_event(UiEvent::MouseMove { x: 600, y: 500 }, &mut ctx); // уход из Pushed → n
    assert_eq!(menu.widget_sounds.played_log(), ["s", "p", "n"]);
    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx); // вход с кнопкой → s, p
    assert_eq!(menu.widget_sounds.played_log(), ["s", "p", "n", "s", "p"]);
    // Отпускание после возврата срабатывает (повторный взвод) и играет normal.
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(
        menu.widget_sounds.played_log(),
        ["s", "p", "n", "s", "p", "n"]
    );
}

/// Плеер без звуковой системы (безголовый прогон): play не падает, имя попадает в журнал, пустое имя игнорируется. Отсутствующий wav внутри muffle — промах в логе и `None`, паники нет по построению.
#[test]
fn widget_sound_player_survives_headless_play() {
    let mut player = WidgetSoundPlayer::default();
    player.play("mainmenu_button_normal");
    player.play("");
    assert_eq!(player.played_log(), ["mainmenu_button_normal"]);
}

/// ПУТЬ ЦЕЛИКОМ, каким идёт игрок: навёл на «Новая» → нажал → рука дрогнула → отпустил → получил сцену загрузки → её тик прокрутил НАСТОЯЩУЮ загрузку уровня, показав заглушку, восемь фаз и «Старт уровня», и уступил место готовой GPU-сцене.
///
/// Не «позвали `with_progress` напрямую»: при такой проверке всё было зелёным, а игра грузила уровень молча — покрыта была формула, а не ПУТЬ ДО НЕЁ.
///
/// Дрожь между `MouseDown` и `MouseUp` обязательна: клик без движения проверяет то, чего человек сделать не может.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_new_hands_the_load_to_a_screen_that_presents_every_phase() {
    let _audio = crate::test_support::audio_singleton();
    // Замок нужен для ЗАПИСИ, а не для чтения: `new` проходит через `mark_watched("episode1.bik")` и взводит бит 3 процессного реестра. Без замка бит доезжал до соседей, сверяющих `game.movies` точным значением.
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
    let new = menu
        .hotspots
        .iter()
        .find(|hotspot| hotspot.action == MenuAction::NewGame)
        .expect("GameMenu.txt объявляет кнопку `new`")
        .rect;
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    let (x, y) = ((new.l + new.r) / 2, (new.t + new.b) / 2);

    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
    let SceneCmd::Switch(SceneNode::Canvas(mut loading)) =
        menu.on_event(UiEvent::MouseUp, &mut ctx)
    else {
        panic!("«Новая» обязана переключить на холст-сцену загрузки, а не грузить на месте");
    };
    // Между «Новой» и загрузкой стоит ролик `episode1.bik` (`MenuScene::entry_film` ≙ `sub_477A90`). Пропускает его ТОЛЬКО Space (цикл `sub_46BCE0` мышь не читает): `FilmScene::advance` отдаёт `Switch` на отложенную цель. Без файла ролика первым уже стоит держатель загрузки, и этот шаг — `Continue`, то есть ничего.
    if let SceneCmd::Switch(SceneNode::Canvas(next)) = loading.on_event(
        UiEvent::Key {
            code: winit::keyboard::KeyCode::Space,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    ) {
        loading = next;
    }

    // ...и до первого тика она показывает заглушку, а не пустоту.
    let stand_by = loading.render(&mut ctx);
    assert_eq!((stand_by.w, stand_by.h), (800, 600));
    assert_eq!(stand_by.get(0, 0), 0xFF00_0000);

    // Первый тик держателя — прогревочный: только просит перерисовку, чтобы заглушка ушла на экран штатным путём до того, как загрузка заблокирует цикл (`LoadingPhase::Warmup`).
    let mut recorder = Recorder { frames: Vec::new() };
    let tick = |scene: &mut Box<dyn Scene>, recorder: &mut Recorder| {
        let mut live = SceneCtx {
            sound: &held.sound,
            text: &held.text,
            present: Some(recorder),
        };
        scene.tick(Duration::from_millis(16), &mut live)
    };
    assert!(
        matches!(tick(&mut loading, &mut recorder), SceneCmd::Redraw),
        "прогревочный тик ничего не грузит и ничего не презентует сам"
    );
    assert!(recorder.frames.is_empty());
    let cmd = tick(&mut loading, &mut recorder);
    assert!(
        matches!(cmd, SceneCmd::Switch(SceneNode::Gpu(_))),
        "тик сцены загрузки обязан отдать готовый уровень"
    );

    // Заглушка + эмиссии ОБЕИХ половин + «Старт уровня». Первая половина — девять эмиссий: восемь
    // фаз перед шагами (`enter_load_stage`) и `progress(Cache, 1.0)` в конце (полоса на 0.5);
    // лайтмапы в `SystemConfig::default()` включены (`sub_4908A0`: `system.video.lightmaps 1`), с
    // `lightmaps 0` кадр был бы на один меньше. Вторая: Begin, PlayersReady, PrepareSpawn, по тику
    // на тело (число из таблицы `h_house`, не пиннится), InitEntities, Done: не меньше 1 + 9 + 6 +
    // 1.
    assert_eq!(
        recorder.frames[0].corner, 0xFF00_0000,
        "первым идёт чёрный кадр заглушки"
    );
    let stand_by_print = recorder.frames[0];
    assert!(
        recorder.frames[1..]
            .iter()
            .all(|frame| *frame != stand_by_print),
        "каждый кадр загрузки обязан отличаться от заглушки"
    );
    let distinct: std::collections::BTreeSet<u64> = recorder.frames[1..]
        .iter()
        .map(|frame| frame.fingerprint)
        .collect();
    // РОВНО ОДНА эмиссия вправе не менять кадр — шов половин `Begin` (`show(0.0, "")`: полоса остаётся на 0.5 — конце диапазона кэша, текст не трогается; у оригинала `sub_550260` при пустой строке текст тоже не трогает). Остальные обязаны менять кадр полосой, строкой статуса или обеими.
    assert_eq!(
        distinct.len() + 1,
        recorder.frames.len() - 1,
        "кроме шва Begin, каждая эмиссия обязана менять кадр"
    );
    assert_eq!(
        recorder.frames.len(),
        distinct.len() + 2,
        "никаких повторных презентаций между эмиссиями быть не должно"
    );
}

/// ПУТЬ ЦЕЛИКОМ на ШИПНУТОМ листе: клик «Новая» в `GameMenu` играет ровно три блока `interface.seng` — selected, pushed, normal — в порядке веток A/B/C `sub_4BD3E0`. Колонки читает тот же загрузчик листов; звуки едут параллельным списком [`MenuScene::hotspot_sounds`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_new_on_the_shipped_sheet_plays_all_three_blocks() {
    let _audio = crate::test_support::audio_singleton();
    // Замок нужен для ЗАПИСИ: `MouseUp` по «Новой» проходит через `mark_watched("episode1.bik")` и взводит бит 3 процессного реестра — без замка он доезжает до соседей, сверяющих `game.movies` точным значением.
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
    assert_eq!(
        menu.hotspot_sounds.len(),
        menu.hotspots.len(),
        "параллельный список звуков строится в ногу с хотспотами"
    );
    let new = menu
        .hotspots
        .iter()
        .find(|hotspot| hotspot.action == MenuAction::NewGame)
        .expect("GameMenu.txt объявляет кнопку `new`")
        .rect;
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    let (x, y) = ((new.l + new.r) / 2, (new.t + new.b) / 2);

    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
    let _ = menu.on_event(UiEvent::MouseUp, &mut ctx);

    assert_eq!(
        menu.widget_sounds.played_log(),
        [
            "mainmenu_button_selected",
            "mainmenu_button_pushed",
            "mainmenu_button_normal"
        ]
    );
}

/// Прогрев, загрузка, тишина — ровно в этом порядке и по одному разу.
///
/// Третий тик обязан молчать: драйвер мог применить `Switch` не мгновенно, и повторный заход был бы не «лишним кадром», а вторым разбором карты.
#[test]
fn the_loading_scene_warms_up_once_and_loads_exactly_once() {
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut loading = crate::shell::loading_screen::LoadingScene::new(
        assets,
        "h_house",
        DebugOptions::default(),
        SystemConfig::default(),
    );
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    assert!(matches!(
        loading.tick(Duration::from_millis(16), &mut ctx),
        SceneCmd::Redraw
    ));
    assert!(matches!(
        loading.tick(Duration::from_millis(16), &mut ctx),
        SceneCmd::Switch(_)
    ));
    assert!(matches!(
        loading.tick(Duration::from_millis(16), &mut ctx),
        SceneCmd::Continue
    ));
}

/// Тот же жест на ШИПНУТОМ `MainMenu`, на настоящем прямоугольнике `exit`: именно этот клик владелец сделал руками и увидел, что ничего не происходит. Теперь он поднимает вопрос `mm_quit` (4799F0→47A9C0), и процесс завершает только согласие — Y.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_exit_button_quits_after_a_pixel_of_tremor_and_a_yes() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: the game data tree is not mounted");
        return;
    }
    let assets = std::rc::Rc::new(Assets::new(base));
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    let exit = menu
        .hotspots
        .iter()
        .find(|hotspot| hotspot.action == MenuAction::Exit)
        .expect("MainMenu.txt declares an `exit` button")
        .rect;
    // Числа самой таблицы, чтобы уехавшая кнопка ловилась здесь, а не молча промахивалась.
    assert_eq!(exit, Rect::new(643, 541, 761, 573));
    let (x, y) = ((exit.l + exit.r) / 2, (exit.t + exit.b) / 2);

    let held = TestCtx::new();
    let mut ctx = held.ctx();
    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
    assert!(matches!(
        menu.on_event(UiEvent::MouseUp, &mut ctx),
        SceneCmd::Redraw
    ));
    assert!(
        menu.exit_question_pending(),
        "клик exit поднял вопрос mm_quit, а не завершил процесс"
    );
    assert!(matches!(
        menu.on_event(
            UiEvent::Key {
                code: KeyCode::KeyY,
                state: UiElementState::Pressed,
                repeat: false
            },
            &mut ctx
        ),
        SceneCmd::Quit
    ));
}

/// Диалог настроек, достигнутый через меню: у дочерней формы та же проводка, и та же дрожь убивала её `ok`/`cancel` и каждую вкладку.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_options_dialog_on_the_menu_switches_tabs_after_a_tremor() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: the game data tree is not mounted");
        return;
    }
    let assets = std::rc::Rc::new(Assets::new(base));
    let mut menu = MenuScene::open(assets, "OptionsMenu", SystemConfig::default());
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    // `audio` — `156,24,233,49` в `OptionsScreen.txt` плюс собственный сдвиг диалога (164, 90).
    let audio = menu
        .options
        .as_ref()
        .expect("OptionsMenu carries the dialog")
        .button_rect("audio")
        .expect("the shipped table declares an `audio` tab");
    assert_eq!(audio, Rect::new(320, 114, 397, 139));
    let (x, y) = ((audio.l + audio.r) / 2, (audio.t + audio.b) / 2);
    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(
        menu.options.as_ref().expect("the dialog is up").panel(),
        crate::shell::options_screen::Panel::Audio,
        "the tab must open through the scene, tremor and all"
    );
}

/// Корневая форма клавиши глотает, как и любая форма, кроме `CreditsMenu`: их тик — пустой `sub_630B80` у `Dialog` {ДИЗ}.
#[test]
fn a_key_on_the_root_form_changes_nothing() {
    let _audio = crate::test_support::audio_singleton();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    let sound = skin_ui::audio::SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };

    assert!(matches!(
        menu.on_event(key_press(), &mut ctx),
        SceneCmd::Continue
    ));
    assert_eq!(menu.active, "MainMenu");
}

/// Обратная сторона той же охраны и единственная форма, которая реально читает клавиатуру: `sub_477230` (`CreditsMenu`, vtable `0x687A14`, слот 37) берёт ESCAPE, RETURN, NUMPAD ENTER и SPACE одинаково {ДИЗ `0x477242..0x47727D`}. В её таблице НЕТ кнопок, поэтому оригинал и дал ей четыре клавиши.
#[test]
fn the_four_credits_keys_return_to_the_main_menu() {
    let _audio = crate::test_support::audio_singleton();
    for code in [
        KeyCode::Escape,
        KeyCode::Enter,
        KeyCode::NumpadEnter,
        KeyCode::Space,
    ] {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        assert!(
            matches!(menu.on_event(press(code), &mut ctx), SceneCmd::Redraw),
            "{code:?} must end the credits"
        );
        assert_eq!(menu.active, "MainMenu", "{code:?}");
        // ...а дома та же клавиша должна снова перестать работать.
        assert!(matches!(
            menu.on_event(press(code), &mut ctx),
            SceneCmd::Continue
        ));
        assert_eq!(menu.active, "MainMenu");
    }
}

/// Дефект живого прогона: ЛЮБАЯ клавиша закрывала ЛЮБУЮ подформу, и нажатие `Cmd` или `Shift` выбрасывало игрока из настроек. Движок нигде не опрашивает «какую-нибудь клавишу» — каждый читатель `byte_70DB88` индексирует именованный код DIK {ДИЗ}, а тик `OptionsMenu` — `sub_630B80` у `Dialog` = `mov al,1 / ret`, так что здесь не работает даже ESCAPE.
#[test]
fn no_key_at_all_closes_the_settings_form() {
    let _audio = crate::test_support::audio_singleton();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "OptionsMenu", SystemConfig::default());
    let sound = skin_ui::audio::SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };

    for code in [
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
        KeyCode::ControlLeft,
        KeyCode::AltLeft,
        KeyCode::Tab,
        KeyCode::F1,
        KeyCode::KeyM,
        // Четыре клавиши, которые РАБОТАЮТ на титрах, — здесь работать не должны.
        KeyCode::Escape,
        KeyCode::Enter,
        KeyCode::NumpadEnter,
        KeyCode::Space,
    ] {
        assert!(
            matches!(menu.on_event(press(code), &mut ctx), SceneCmd::Continue),
            "{code:?} must do nothing on OptionsMenu"
        );
        assert_eq!(menu.active, "OptionsMenu", "{code:?}");
    }
}

/// Тот же замер на НАСТОЯЩИХ данных, где дочерний диалог существует: диалог настроек обязан пережить любой модификатор. Тик самого `OptionsScreen` — тот же пустой `sub_630B80` (vtable `0x688344`, слот 37) {ДИЗ}, так что клавиши до него не доходят — каскада «ESC сперва закрывает диалог, потом форму» воспроизводить не нужно.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn modifiers_leave_the_open_settings_dialog_alone() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: the game data tree is not mounted");
        return;
    }
    let assets = std::rc::Rc::new(Assets::new(base));
    let mut menu = MenuScene::open(assets, "OptionsMenu", SystemConfig::default());
    assert!(
        menu.options.is_some(),
        "the dialog must be up to begin with"
    );
    let sound = skin_ui::audio::SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };

    for code in [
        KeyCode::SuperLeft,
        KeyCode::ShiftLeft,
        KeyCode::ControlLeft,
        KeyCode::AltLeft,
        KeyCode::Escape,
    ] {
        assert!(
            matches!(menu.on_event(press(code), &mut ctx), SceneCmd::Continue),
            "{code:?}"
        );
        assert!(
            menu.options.is_some(),
            "{code:?} closed the settings dialog"
        );
        assert_eq!(menu.active, "OptionsMenu", "{code:?}");
    }
}

/// Оригинал опрашивает массив ФРОНТОВ («нажато с прошлого опроса»), поэтому удержание клавиши — одно действие, а не по кадру. Повтор от ОС надо отбрасывать.
#[test]
fn auto_repeat_never_fires_a_second_time() {
    let _audio = crate::test_support::audio_singleton();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
    let sound = skin_ui::audio::SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };

    assert!(matches!(
        menu.on_event(auto_repeat(KeyCode::Escape), &mut ctx),
        SceneCmd::Continue
    ));
    assert_eq!(
        menu.active, "CreditsMenu",
        "an auto-repeat is not a fresh press"
    );
    // Настоящее нажатие после этого работает, так что охрана фильтрует, а не защёлкивает.
    assert!(matches!(
        menu.on_event(press(KeyCode::Escape), &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(menu.active, "MainMenu");
}

/// Замер за тестом выше: с экрана титров мышью выйти нельзя.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_credits_screen_has_no_buttons_at_all() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        return;
    }
    let assets = std::rc::Rc::new(Assets::new(base));
    let credits = MenuScene::open(assets.clone(), "CreditsMenu", SystemConfig::default());
    assert_eq!(
        credits.hotspots.len(),
        0,
        "no way out of the credits by mouse"
    );
    // У соседа выход есть, так что ноль выше — свойство CreditsMenu, а не молчаливый отказ загрузчика на всех подформах.
    let video = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    assert_eq!(video.hotspots.len(), 1);
}

/// Ползунок яркости фона (`port.menu.blur_brightness`) доходит до способа вывода меню; без ключа — прежние 60; значение вне диапазона из рукотворного файла зажимается.
#[test]
fn the_blur_brightness_slider_reaches_the_menu_view() {
    use skin_ui::scene::CanvasPresentation as P;
    assert_eq!(
        menu_presentation(&SystemConfig::parse("port.menu.blur_brightness \"85\"\r\n")),
        P::BlurredBackdrop(85)
    );
    assert_eq!(
        menu_presentation(&SystemConfig::parse(
            "port.menu.blur_brightness \"90\"\r\nport.menu.native_size \"1\"\r\n"
        )),
        P::NativeBlurred(90)
    );
    assert_eq!(
        menu_presentation(&SystemConfig::parse("port.menu.blur_brightness \"0\"\r\n")),
        P::BlurredBackdrop(20)
    );
    assert_eq!(
        menu_presentation(&SystemConfig::parse(
            "port.menu.blur_brightness \"500\"\r\n"
        )),
        P::BlurredBackdrop(100)
    );
}

/// Вид меню читается из настоящего текста `system.cfg`: без ключей — как до C1 (размытые поля, целый множитель), `port.menu.native_size "1"` — родной размер 100% (мышь, вьюпорт и фон берут способ вывода отсюда же).
#[test]
fn the_menu_view_follows_the_port_keys_of_system_cfg() {
    use skin_ui::scene::CanvasPresentation as P;
    let default = menu_presentation(&SystemConfig::parse(""));
    assert_eq!(
        default,
        P::BlurredBackdrop(skin_ui::backdrop::DEFAULT_BRIGHTNESS_PERCENT),
        "умолчание не меняет картинку"
    );
    let native = menu_presentation(&SystemConfig::parse("port.menu.native_size \"1\"\r\n"));
    assert_eq!(
        native,
        P::NativeBlurred(skin_ui::backdrop::DEFAULT_BRIGHTNESS_PERCENT)
    );
    let native_black = menu_presentation(&SystemConfig::parse(
        "port.menu.native_size \"1\"\r\nport.menu.blur_background \"0\"\r\n",
    ));
    assert_eq!(native_black, P::Native);
    let old = menu_presentation(&SystemConfig::parse("port.menu.blur_background \"0\"\r\n"));
    assert_eq!(old, P::Letterbox);
    // Родной размер на окне 1600×1200 — холст 800×600 1:1 по центру, а не ×2 на всё окно.
    let viewport = skin_ui::window::canvas_viewport(native, (1600, 1200), (800, 600));
    assert_eq!(
        (viewport.x, viewport.y, viewport.width, viewport.height),
        (400, 300, 800, 600)
    );
}

/// Ссылка порта внизу главного меню: щелчок с дрожью открывает страницу проекта и не трогает форму; на другой форме ссылки нет.
#[test]
fn the_port_link_on_the_main_menu_opens_the_project_page() {
    let mut menu = menu_with_one_options_button();
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    let rect = super::port_link::rect(&held.text, menu.assets.game());
    let (x, y) = (rect.l + 3, rect.t + 4);
    let _ = crate::core::browser::take_opened();

    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(
        crate::core::browser::take_opened(),
        [options::links::GITHUB_URL]
    );
    assert_eq!(menu.active, "MainMenu");

    // Кнопка формы работает как прежде, а на `OptionsMenu` ссылки нет.
    menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: 151, y: 120 }, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(menu.active, "OptionsMenu");
    assert!(!menu.port_link_live());
    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert!(crate::core::browser::take_opened().is_empty());
}
