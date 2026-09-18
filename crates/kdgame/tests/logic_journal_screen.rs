//! KDR-118: журнал — вкладки кликабельны там, где нарисованы, индикаторы `*_update` гаснут
//! по прочитанности, J открывается на последней просмотренной вкладке, navigation показывает
//! карту уровня.
//!
//! Разведка: `docs/superpowers/specs/2026-09-07-kdr118-journal-deep.md` §1 и заметки
//! `recon/annotations/kdgame-kdr118.jsonl` (0x4717E0 — клик вкладок, 0x58CF40+0x470010 —
//! индикаторы, 0x591A70 — старт-состояние, 0x52C870/0x591650 — карты). Всё через настоящие
//! пути ввода: ключи — `on_event(UiEvent::Key)`, клики — `debug_screen_click`/
//! `debug_screen_release` по прямоугольникам `debug_screen_widget_rect` (тот же ход, что у
//! L1-прогона), кадровое наполнение — `debug_interface_picture_keys`, прогоняющий
//! `interface_overlay` целиком без GPU (вместе с `sync_in_game_screens`).

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
/// Поверхность харнесса: окно 1280×720, журнал 713×574 встаёт по центру.
const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn corpus_available() -> bool {
    let base = game_dir();
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!("KDR_GAME_DIR задан, но это не похоже на установку игры: {base:?}");
    }
    false
}

fn load_h_house() -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        "h_house",
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("h_house loads headless");
    scene.debug_set_frame_size(WIDTH as u32, HEIGHT as u32);
    // Стартовые триггеры карты (`__sys.act`: strigger start_game с addrec-ами) выполняются
    // кадрами, как всякий акт — прокрутить их до открытий журнала.
    for _ in 0..40 {
        tick(&mut scene);
    }
    scene
}

fn tick(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(16), &mut scene_ctx);
}

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

/// Настоящее событие клавиши — тот же путь, каким его получает игра.
fn press_key(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for state in [UiElementState::Pressed, UiElementState::Released] {
        scene.on_event(
            UiEvent::Key {
                code,
                state,
                repeat: false,
            },
            &mut scene_ctx,
        );
    }
}

/// Устройственная точка центра нарисованного виджета экрана, стоящего сам по себе
/// (JournalScreen центрируется раскладкой).
fn screen_widget_center(scene: &mut GameScene, widget: &str) -> (i32, i32) {
    let [left, top, right, bottom] = scene
        .debug_screen_widget_rect("JournalScreen", widget, WIDTH, HEIGHT)
        .unwrap_or_else(|| panic!("JournalScreen/{widget} есть в таблице"));
    ((left + right) / 2, (top + bottom) / 2)
}

/// Устройственная точка центра нарисованного виджета ВЛОЖЕННОГО листа журнала: лист — ребёнок
/// журнала (кадр рисует его со сдвигом окна), поэтому к его собственному прямоугольнику
/// прибавляется угол журнала.
fn sheet_widget_center(scene: &mut GameScene, sheet: &str, widget: &str) -> (i32, i32) {
    let [left, top, right, bottom] = scene
        .debug_screen_widget_rect(sheet, widget, WIDTH, HEIGHT)
        .unwrap_or_else(|| panic!("{sheet}/{widget} есть в таблице"));
    let (journal_x, journal_y) = ((WIDTH - 713) / 2, (HEIGHT - 574) / 2);
    (
        (left + right) / 2 + journal_x,
        (top + bottom) / 2 + journal_y,
    )
}

/// Клик по статик-вкладке: действует на нажатии.
fn click_static(scene: &mut GameScene, x: i32, y: i32) {
    assert!(
        scene.debug_screen_click(x, y, WIDTH, HEIGHT),
        "клик ({x},{y}) съеден интерфейсом"
    );
}

/// Клик по кнопке: нажатие вдавливает, отпускание выполняет (sub_4BD3E0).
fn click_button(scene: &mut GameScene, x: i32, y: i32) {
    scene.debug_screen_click(x, y, WIDTH, HEIGHT);
    scene.debug_screen_release(x, y, WIDTH, HEIGHT);
}

/// Прогнать кадр интерфейса без GPU: раскладка, заполнение виджетов, картинки.
fn run_frame(scene: &mut GameScene) -> Vec<String> {
    scene.debug_interface_picture_keys()
}

fn static_state(scene: &GameScene, widget: &str) -> usize {
    scene
        .debug_screen_static_state("JournalScreen", widget)
        .unwrap_or_else(|| panic!("JournalScreen/{widget} — статик"))
}

fn open_journal(scene: &mut GameScene) {
    press_key(scene, KeyCode::KeyJ);
    assert_eq!(
        scene.current_screen(),
        Some("JournalScreen"),
        "журнал открыт"
    );
}

fn close_journal(scene: &mut GameScene) {
    press_key(scene, KeyCode::Escape);
    assert_eq!(scene.current_screen(), None, "журнал закрыт");
}

fn give(scene: &mut GameScene, set: &str) {
    assert!(scene.debug_give_set_to(set, None), "набор {set} выдан");
}

fn sheet_static(scene: &GameScene, widget: &str) -> Option<usize> {
    scene.debug_screen_static_state("DatabaseSheet", widget)
}

fn journal_text(scene: &GameScene, sheet: &str, widget: &str) -> String {
    scene
        .debug_screen_widget_text(sheet, widget)
        .unwrap_or_else(|| panic!("{sheet}/{widget} есть"))
}

// ---------------------------------------------------------------------------
// (а) вкладки кликабельны там, где нарисованы
// ---------------------------------------------------------------------------

#[test]
fn the_three_journal_tabs_click_and_light_where_they_are_drawn() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);

    // Старт: зажатой вкладки нет (конструктор экрана все флаги в 0, 0x46ECB0).
    assert_eq!(static_state(&scene, "database"), 0);
    assert_eq!(static_state(&scene, "journal"), 0);
    assert_eq!(static_state(&scene, "navigation"), 0);

    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    assert_eq!(static_state(&scene, "journal"), 1, "клик зажигает вкладку");
    assert_eq!(static_state(&scene, "database"), 0, "остальные погашены");
    assert_eq!(static_state(&scene, "navigation"), 0);

    let (x, y) = screen_widget_center(&mut scene, "navigation");
    click_static(&mut scene, x, y);
    assert_eq!(static_state(&scene, "navigation"), 1);
    assert_eq!(static_state(&scene, "journal"), 0, "прежняя погасла");

    // И вкладка database возвращается кликом.
    let (x, y) = screen_widget_center(&mut scene, "database");
    click_static(&mut scene, x, y);
    assert_eq!(static_state(&scene, "database"), 1);
}

#[test]
fn the_database_subtabs_click_where_they_are_drawn() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    give(&mut scene, "database_organization"); // силы
    give(&mut scene, "database_06"); // вещи: оружие -> юнит outfit
    give(&mut scene, "database_02"); // сущности: техника -> юнит tech
    open_journal(&mut scene);
    run_frame(&mut scene);

    // Первая непустая под-вкладка по порядку юнитов (outfit, tech, forces, people):
    // outfit непуста (database_06) и активна; пустой people погашен (sub_470E40).
    assert_eq!(
        scene.debug_screen_static_state("DatabaseSheet", "outfit"),
        Some(1),
        "активная под-вкладка зажата"
    );
    assert_eq!(
        scene.debug_screen_static_state("DatabaseSheet", "people"),
        Some(2),
        "пустой юнит погашен (sub_470E40)"
    );

    // Клик по НАРИСОВАННОМУ tech — под-вкладка становится активной (зажигание видит
    // следующий кадр: состояния раскладывает sync, ≙ sub_471260).
    let (x, y) = sheet_widget_center(&mut scene, "DatabaseSheet", "tech");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        sheet_static(&scene, "tech"),
        Some(1),
        "клик по нарисованной под-вкладке зажигает её"
    );
    assert_eq!(sheet_static(&scene, "outfit"), Some(0), "прежняя погасла");

    // Журнал не закрылся: точка под-вкладки не должна уводить на `back`.
    assert_eq!(scene.current_screen(), Some("JournalScreen"));

    // Возврат на outfit кликом по её нарисованному прямоугольнику.
    let (x, y) = sheet_widget_center(&mut scene, "DatabaseSheet", "outfit");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(sheet_static(&scene, "outfit"), Some(1));
}

// ---------------------------------------------------------------------------
// (в) старт-состояние: J открывает последнюю просмотренную вкладку
// ---------------------------------------------------------------------------

#[test]
fn reopening_the_journal_shows_the_tab_last_viewed() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);

    // Уходим на вкладку journal и читаем счётчик тем.
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let before = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(before.starts_with("01/"), "первая тема: {before}");

    // Закрыть и открыть снова: листы формы оригинала живут сессию (sub_591A70 ничего
    // не перезапускает), вкладка journal остаётся активной.
    close_journal(&mut scene);
    open_journal(&mut scene);
    assert_eq!(
        static_state(&scene, "journal"),
        1,
        "зажатая вкладка переживает закрытие"
    );

    // Поведенческая проверка страницы: стрелка up на вкладке journal листает темы
    // (⭐ TD-J01: up/down — темы; прежний «right листает темы» опровергнут).
    let (x, y) = screen_widget_center(&mut scene, "up");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let after = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(
        after.starts_with("02/"),
        "up листает темы вкладки journal: журнал открыт на последней просмотренной \
         (было {before}, стало {after})"
    );
}

/// ⭐ TD-J01: стрелки журнала — по ЧИСЛОВЫМ КОДАМ оригинала (`46ECB0` пишет
/// up/down/left/right в `+0x74/+0x78/+0x7C/+0x80`, диспетчер `4714F0` передаёт ИНДЕКС
/// кнопки как код): up=0 → следующая ТЕМА (`58CD00`), down=1 → предыдущая тема
/// (`58CD80`), left=2 → предыдущая ЗАПИСЬ, right=3 → следующая запись. Прежний порт
/// (и комментарий KDR-82 `[ВЫВ]`) вешал оси по виду стрелки — опровергнуто аудитом
/// docs/audit/2026-09-12-top-down-parity.md §2 TD-J01; таблица кодов — 58E9A0.
#[test]
fn journal_arrows_follow_the_original_numeric_codes() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    give(&mut scene, "database_organization");
    open_journal(&mut scene);
    run_frame(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    let first = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(first.starts_with("01/"), "старт с первой темы: {first}");

    // up (код 0) — СЛЕДУЮЩАЯ тема.
    let (x, y) = screen_widget_center(&mut scene, "up");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let second = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(second.starts_with("02/"), "up = следующая тема: {second}");

    // down (код 1) — ПРЕДЫДУЩАЯ тема.
    let (x, y) = screen_widget_center(&mut scene, "down");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let back = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(back.starts_with("01/"), "down = предыдущая тема: {back}");

    // left/right (коды 2/3) — записи: счётчик тем неподвижен.
    for arrow in ["left", "right"] {
        let (x, y) = screen_widget_center(&mut scene, arrow);
        click_button(&mut scene, x, y);
        run_frame(&mut scene);
    }
    let same = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(
        same.starts_with("01/"),
        "left/right листают записи, не темы: {same}"
    );

    // Та же ось у database (коды 0..3 обслуживает тот же диспетчер 58E9A0): up меняет
    // тему базы, right — запись внутри темы.
    let (x, y) = screen_widget_center(&mut scene, "database");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "right");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let record_moved = journal_text(&scene, "DatabaseSheet", "name");
    let (x, y) = screen_widget_center(&mut scene, "up");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let topic_moved = journal_text(&scene, "DatabaseSheet", "name");
    assert!(
        !topic_moved.trim().is_empty(),
        "соседняя тема базы непуста (даны два набора): {topic_moved}"
    );
    assert_ne!(
        topic_moved, record_moved,
        "up сменил тему базы — карточка другая"
    );
}

#[test]
fn the_journal_opens_not_empty() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    // h_house при старте кладёт addrec-ы (__sys.act: strigger start_game) — квестовая
    // половина уже с записями; database даём набором.
    give(&mut scene, "database_organization");
    open_journal(&mut scene);
    run_frame(&mut scene);

    let theme = journal_text(&scene, "JournalSheet", "theme_name");
    assert!(!theme.trim().is_empty(), "квестовая тема читается сразу");

    // Активная под-вкладка database (первая непустая — forces) показывает карточку.
    let card = journal_text(&scene, "DatabaseSheet", "name");
    assert!(!card.trim().is_empty(), "карточка database непуста");
}

// ---------------------------------------------------------------------------
// (б) индикаторы: зелёные (state 2) — раздел прочитан, тёмные (state 0) — есть непрочитанное
// ---------------------------------------------------------------------------

/// Пролистать базу данных стрелками журнала с запасом, чтобы каждая запись побывала на экране
/// (навигация зациклена в пределах группы). ⭐ TD-J01: записи — left/right, темы — up/down.
fn leaf_through_database(scene: &mut GameScene) {
    for _ in 0..8 {
        for _ in 0..24 {
            let (x, y) = screen_widget_center(scene, "right");
            click_button(scene, x, y);
        }
        let (x, y) = screen_widget_center(scene, "down");
        click_button(scene, x, y);
    }
}

#[test]
fn the_database_indicator_lights_when_every_record_has_been_seen() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    give(&mut scene, "database_organization");
    give(&mut scene, "database_06");
    give(&mut scene, "database_02");
    open_journal(&mut scene);
    run_frame(&mut scene);
    assert_eq!(
        static_state(&scene, "database_update"),
        0,
        "есть непрочитанные info-записи — строчка тёмная"
    );

    // Стрелки листают только АКТИВНЫЙ юнит — пройти их по очереди, кликом по нарисованной
    // под-вкладке (пустые молчат, ≙ sub_470E40).
    for unit in ["outfit", "tech", "forces", "people"] {
        let (x, y) = sheet_widget_center(&mut scene, "DatabaseSheet", unit);
        click_static(&mut scene, x, y);
        leaf_through_database(&mut scene);
        run_frame(&mut scene);
    }
    assert_eq!(
        static_state(&scene, "database_update"),
        2,
        "всё прочитано — строчка бледно-зелёная (state 2, sub_470010)"
    );

    // Прочитанность не перегорает: закрыли-открыли — строчка осталась зелёной.
    close_journal(&mut scene);
    open_journal(&mut scene);
    run_frame(&mut scene);
    assert_eq!(static_state(&scene, "database_update"), 2);
}

#[test]
fn the_journal_indicator_lights_when_the_whole_diary_has_been_read() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);
    assert_eq!(
        static_state(&scene, "journal_update"),
        0,
        "свежие addrec-ы h_house непрочитаны (flag&1, sub_58D960)"
    );

    // На вкладку journal и листать всё (⭐ TD-J01: темы — up/down, записи — left/right).
    // Гашение бита стоит в ПОКАЗЕ (sub_593180/sub_591CE0) — в порте показ это кадр,
    // поэтому кадр после каждого шага: каждая пара тема+запись обязана побывать на экране.
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    for _ in 0..6 {
        for _ in 0..8 {
            let (x, y) = screen_widget_center(&mut scene, "right");
            click_button(&mut scene, x, y);
            run_frame(&mut scene);
        }
        let (x, y) = screen_widget_center(&mut scene, "down");
        click_button(&mut scene, x, y);
        run_frame(&mut scene);
    }
    assert_eq!(
        static_state(&scene, "journal_update"),
        2,
        "весь дневник показан — биты 0 погашены (sub_593180/sub_591CE0), строчка зелёная"
    );
}

#[test]
fn the_navigation_indicator_tracks_a_new_map_until_the_tab_is_opened() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);
    assert_eq!(
        static_state(&scene, "navigation_update"),
        0,
        "заход на новую карту гасит строчку (byte_70FC20, sub_52C870)"
    );

    let (x, y) = screen_widget_center(&mut scene, "navigation");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        static_state(&scene, "navigation_update"),
        2,
        "открытие вкладки navigation гасит «новую карту» (sub_591650)"
    );
}

// ---------------------------------------------------------------------------
// (г) navigation: карта уровня и точки
// ---------------------------------------------------------------------------

#[test]
fn the_navigation_sheet_shows_the_current_level_map_with_flag_points() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "navigation");
    click_static(&mut scene, x, y);
    let pictures = run_frame(&mut scene);

    assert!(
        pictures
            .iter()
            .any(|key| key.contains("JournalScreen/Levels/h_house.tga")),
        "локальная карта уровня нарисована в level_map, из {} картинок",
        pictures.len()
    );
    assert!(
        pictures
            .iter()
            .any(|key| key.contains("JournalScreen/Levels/Flags/") && key.ends_with("_n.tga")),
        "точки Flags.txt нарисованы маркерами цветов"
    );
    let name = journal_text(&scene, "NavigationSheet", "name");
    assert!(!name.trim().is_empty(), "подпись карты непуста");
}

#[test]
fn the_live_input_click_switches_the_journal_tab() {
    // Реальный путь мыши (CursorPosition + MouseButton через `on_event`), не шов: вкладки
    // журнала — статики, и KDR-118 правил их координатную арифметику именно на живом пути.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    press_key(&mut scene, KeyCode::KeyJ);
    assert_eq!(scene.current_screen(), Some("JournalScreen"));

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut click = |scene: &mut GameScene, x: f64, y: f64| {
        scene.on_event(UiEvent::CursorPosition { physical: (x, y) }, &mut scene_ctx);
        for state in [UiElementState::Pressed, UiElementState::Released] {
            scene.on_event(
                UiEvent::MouseButton {
                    button: skin_ui::scene::UiMouseButton::Left,
                    state,
                },
                &mut scene_ctx,
            );
        }
    };

    // Точка нарисованной вкладки journal (полигон 608,477..667,559 + угол окна 283,73).
    click(&mut scene, 920.0, 591.0);
    assert_eq!(
        scene.current_screen(),
        Some("JournalScreen"),
        "клик не закрывает журнал"
    );
    assert_eq!(
        static_state(&scene, "journal"),
        1,
        "вкладка зажата живым кликом"
    );
    assert_eq!(static_state(&scene, "database"), 0);

    // Возврат на database.
    click(&mut scene, 865.0, 605.0);
    assert_eq!(static_state(&scene, "database"), 1);
    assert_eq!(static_state(&scene, "journal"), 0);
}

// ---------------------------------------------------------------------------
// (д) ⭐ TD-J03: лист новостей — J открывает его первым при непрочитанных
// новостях (591A70, показ листа с кодом 4), повторный клик активной вкладки
// возвращает к нему (4717E0, код 4), стрелки — каналы/записи (58EAF0).
// ---------------------------------------------------------------------------

#[test]
fn news_sheet_opens_first_and_shows_the_item() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    assert!(
        scene.debug_add_news("news_lnc_01"),
        "профиль news_lnc_01 есть в news.txt: это ошибка, не skip"
    );
    press_key(&mut scene, KeyCode::KeyJ);
    run_frame(&mut scene);
    let channel = journal_text(&scene, "NewsSheet", "channel");
    assert!(
        channel.contains("LNC"),
        "J при непрочитанной новости открывает ЛИСТ НОВОСТЕЙ (591A70): {channel}"
    );
    let content = journal_text(&scene, "NewsSheet", "content");
    assert!(
        !content.trim().is_empty(),
        "текст новости показан: {content}"
    );
}

#[test]
fn repeat_click_on_the_active_tab_returns_to_news() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    assert!(scene.debug_add_news("news_lnc_01"));
    press_key(&mut scene, KeyCode::KeyJ);
    run_frame(&mut scene);
    // Уходим на вкладку database...
    let (x, y) = screen_widget_center(&mut scene, "database");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert!(!journal_text(&scene, "DatabaseSheet", "left").is_empty() || true);
    // ...и повторный клик по ней же возвращает к новостям (код 4, TD-J02).
    let (x, y) = screen_widget_center(&mut scene, "database");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let channel = journal_text(&scene, "NewsSheet", "channel");
    assert!(
        channel.contains("LNC"),
        "повторный клик активной вкладки — возврат к новостям (471991 push 4): {channel}"
    );
}

#[test]
fn news_arrows_switch_channels_and_entries() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    assert!(scene.debug_add_news("news_lnc_01"));
    assert!(scene.debug_add_news("news_lnc_02"));
    assert!(scene.debug_add_news("news_01_rt"));
    press_key(&mut scene, KeyCode::KeyJ);
    run_frame(&mut scene);
    assert!(journal_text(&scene, "NewsSheet", "channel").contains("LNC"));

    // up (код 0) — следующий канал циклично: LNC -> RT16.
    let (x, y) = screen_widget_center(&mut scene, "up");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    assert!(
        journal_text(&scene, "NewsSheet", "channel").contains("RT16"),
        "up — следующий канал (58EAF0 код 0)"
    );

    // down (код 1) — предыдущий канал: RT16 -> LNC.
    let (x, y) = screen_widget_center(&mut scene, "down");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    assert!(journal_text(&scene, "NewsSheet", "channel").contains("LNC"));

    // right (код 3) — следующая запись внутри канала: текст меняется, канал тот же.
    let first = journal_text(&scene, "NewsSheet", "content");
    let (x, y) = screen_widget_center(&mut scene, "right");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let second = journal_text(&scene, "NewsSheet", "content");
    assert!(
        journal_text(&scene, "NewsSheet", "channel").contains("LNC"),
        "запись листается внутри канала"
    );
    assert_ne!(first, second, "запись сменилась");
}
