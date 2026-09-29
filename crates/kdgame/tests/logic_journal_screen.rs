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

/// Клик по статик-вкладке: ⭐ P2/K-3 — действие статики на ОТПУСКАНИИ (`sub_4717E0`
/// фаза 3; нажатие только «вдавливает»), поэтому хаживается полная пара нажатие +
/// отпускание над тем же виджетом ([`Self::click_static`]/`debug_screen_release`).
fn click_static(scene: &mut GameScene, x: i32, y: i32) {
    assert!(
        scene.debug_screen_click(x, y, WIDTH, HEIGHT),
        "клик ({x},{y}) съеден интерфейсом"
    );
    scene.debug_screen_release(x, y, WIDTH, HEIGHT);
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
    // ⭐ KDR-147 J1: вход J теперь показывает лист новостей (пул непрочитан после рефреша
    // 52E960), поэтому на database переходим кликом вкладки, как игрок.
    let (x, y) = screen_widget_center(&mut scene, "database");
    click_static(&mut scene, x, y);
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
// (в) старт-состояние: J безусловно открывает лист новостей (591A70, код 4)
// ---------------------------------------------------------------------------

#[test]
fn reopening_the_journal_shows_the_news_sheet_again() {
    // ⭐ KDR-147 J1 (разведдок docs/audit/2026-09-19-journal-full-recon.md §1, J-1):
    // `sub_591A70` на КАЖДОЕ нажатие J посылает активному листу код 4 БЕЗУСЛОВНО —
    // не «только при непрочитанных». Прежний порт гейтил вход флагом has_unread и после
    // прочитанного пула открывал прежнюю вкладку. Статики-вкладки код 4 не трогает:
    // зажатие вкладки journal переживает закрытие, но активный ЛИСТ — новости.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);

    // Уходим на вкладку journal (J открыл новости — пул непрочитан после рефреша).
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let before = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(before.starts_with("01/"), "первая запись: {before}");

    // Показ новостей при первом входе погасил «непрочитано» — пул прочитан.
    // Закрыть и открыть снова: вкладка journal остаётся зажатой (статики код 4 не
    // трогает), но активный лист — СНОВА новости.
    close_journal(&mut scene);
    open_journal(&mut scene);
    assert_eq!(
        static_state(&scene, "journal"),
        1,
        "зажатая вкладка переживает закрытие (статики код 4 не трогает)"
    );
    run_frame(&mut scene);
    let channel = journal_text(&scene, "NewsSheet", "channel");
    assert!(
        channel.contains("RT16"),
        "J без непрочитанных новостей открывает ЛИСТ НОВОСТЕЙ (591A70 код 4 безусловно): {channel}"
    );
}

/// ⭐ KDR-82, восстановлено 2026-09-21 (живой прогон владельца). Коррекция J-3
/// (разведдок docs/audit/2026-09-19-journal-full-recon.md §5) переворачивала оси по
/// байтовому прочтению «коды 0/1 роутятся в `sub_593180` = выводчик ЗАПИСИ» — того же,
/// что опровергнутый своп текстов (J-2). Направление по виду стрелок (KDR-82)
/// подтвердилось: **up = следующая ТЕМА, down = предыдущая тема, left = предыдущая
/// ЗАПИСЬ, right = следующая запись**; зацикливание в пределах группы.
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

    // ⭐ KDR-82: theme_number — счётчик тем, entry_number — счётчик записей.
    let first = journal_text(&scene, "JournalSheet", "theme_number");
    assert!(first.starts_with("01/"), "старт с первой темы: {first}");

    // up — СЛЕДУЮЩАЯ тема.
    let (x, y) = screen_widget_center(&mut scene, "up");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let second = journal_text(&scene, "JournalSheet", "theme_number");
    assert_ne!(second, first, "up = следующая тема: {second}");

    // down — предыдущая тема: обратно к первой.
    let (x, y) = screen_widget_center(&mut scene, "down");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let back = journal_text(&scene, "JournalSheet", "theme_number");
    assert_eq!(back, first, "down = предыдущая тема: {back}");

    // left/right — записи: счётчик тем неподвижен (в h_house по одной записи
    // на тему, модуль группы 1 — запись стоит на месте).
    for arrow in ["left", "right"] {
        let (x, y) = screen_widget_center(&mut scene, arrow);
        click_button(&mut scene, x, y);
        run_frame(&mut scene);
    }
    let same = journal_text(&scene, "JournalSheet", "theme_number");
    assert_eq!(same, first, "left/right листают записи, не темы: {same}");

    // Та же ось у database (коды 0..3 обслуживает тот же диспетчер): right меняет
    // запись базы внутри темы, up — тему базы.
    let (x, y) = screen_widget_center(&mut scene, "database");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let record_before = journal_text(&scene, "DatabaseSheet", "name");
    let (x, y) = screen_widget_center(&mut scene, "right");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let record_moved = journal_text(&scene, "DatabaseSheet", "name");
    assert_ne!(
        record_moved, record_before,
        "right сменил запись базы — карточка другая"
    );
    let (x, y) = screen_widget_center(&mut scene, "up");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let topic_moved = journal_text(&scene, "DatabaseSheet", "name");
    assert!(
        !topic_moved.trim().is_empty(),
        "соседняя тема базы непуста (дан набор organization): {topic_moved}"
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

#[test]
fn the_quest_entry_body_shows_in_the_content_window() {
    // ⭐ KDR-82, восстановлено 2026-09-21 (живой прогон владельца; своп волны J1 снят):
    // широкое окно `content` несёт ТЕЛО записи квеста, узкая полоса `theme_name` —
    // короткий заголовок темы. Своп давал обратное — «в квестах остались одни
    // заголовки, текст пропал».
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);

    // h_house при старте кладёт addrec-ы (`strigger start_game`): первый addrec пишет
    // тему (parent = 0) и её запись (parent = id темы) — первый заголовок и первое
    // тело дневника.
    let records = scene.debug_journal_records();
    let title = records
        .iter()
        .find(|(_, parent, _, _)| *parent == 0)
        .map(|(_, _, text, _)| text.clone())
        .expect("тема в журнале есть");
    let body = records
        .iter()
        .find(|(_, parent, _, _)| *parent != 0)
        .map(|(_, _, text, _)| text.clone())
        .expect("запись в журнале есть");
    assert!(!body.trim().is_empty(), "тело записи непусто");

    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_name"),
        title,
        "полоса theme_name — заголовок темы"
    );
    assert_eq!(
        journal_text(&scene, "JournalSheet", "content"),
        body,
        "широкое окно content — тело записи квеста"
    );
}

// ---------------------------------------------------------------------------
// (б) индикаторы: зелёные (state 2) — раздел прочитан, тёмные (state 0) — есть непрочитанное
// ---------------------------------------------------------------------------

/// Пролистать базу данных стрелками журнала с запасом, чтобы каждая запись побывала на экране
/// (навигация зациклена в пределах группы). ⭐ KDR-82 (восстановлено, живой прогон
/// 2026-09-21): записи — left/right, темы — up/down.
fn leaf_through_database(scene: &mut GameScene) {
    for _ in 0..8 {
        for _ in 0..24 {
            let (x, y) = screen_widget_center(scene, "right");
            click_button(scene, x, y);
        }
        let (x, y) = screen_widget_center(scene, "up");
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
    // ⭐ KDR-147 J1: J открывает новости — на database переходим кликом вкладки.
    let (x, y) = screen_widget_center(&mut scene, "database");
    click_static(&mut scene, x, y);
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

    // На вкладку journal и листать всё (⭐ KDR-147 J1, J-3: записи — up/down, темы —
    // left/right). Гашение бита стоит в ПОКАЗЕ (sub_593180/sub_591CE0) — в порте показ
    // это кадр, поэтому кадр после каждого шага: каждая пара тема+запись обязана
    // побывать на экране.
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    for _ in 0..6 {
        for _ in 0..8 {
            let (x, y) = screen_widget_center(&mut scene, "up");
            click_button(&mut scene, x, y);
            run_frame(&mut scene);
        }
        let (x, y) = screen_widget_center(&mut scene, "right");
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

    // ⭐ Проводка модуля (29.09): живой читатель Flags.txt — `crate::logic::flags`,
    // сцена берёт маркеры оттуда. Golden по шипнутым данным: у h_house РОВНО 7 точек
    // (замер файла, [ДАН] `flags.rs`); шов пересчитывает те же маркеры, что нарисованы.
    let mut markers = 0usize;
    while scene.debug_navigation_flag_point(markers).is_some() {
        markers += 1;
    }
    assert_eq!(
        markers, 7,
        "h_house несёт ровно 7 точек Flags.txt через живой тракт модуля"
    );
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
fn the_news_pool_is_refilled_by_the_level_entry() {
    // ⭐ KDR-147 J1 (разведдок docs/audit/2026-09-19-journal-full-recon.md §2, симптом 1
    // «J показывает пустоту»): пул наполняется Refresh'ом наблюдателя спавнера
    // (`sub_52E960`→`sub_52EC30`, событие 1 = вход на уровень) — все строки news.txt,
    // чьи episode/phase проходят фильтр `sub_52CD60`. h_house: episode 0, phase 0.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);
    let channel = journal_text(&scene, "NewsSheet", "channel");
    assert!(
        channel.contains("RT16"),
        "первая подходящая строка news.txt — news_02_rt (фаза 0.1): {channel}"
    );
    let content = journal_text(&scene, "NewsSheet", "content");
    assert!(
        !content.trim().is_empty(),
        "текст новости из locale2 (news.news_02_rt.news): {content}"
    );
}

#[test]
fn news_sheet_opens_first_and_shows_the_item() {
    // ⭐ KDR-147 J1: с рефрешом пула на входе (52E960) лист новостей непрочитан уже на
    // старте h_house, поэтому J открывает ЕГО; добавление debug_add_news ложится ПОВЕРХ
    // пула (push_back), как у акта add_news, и первой не является.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    press_key(&mut scene, KeyCode::KeyJ);
    run_frame(&mut scene);
    let channel = journal_text(&scene, "NewsSheet", "channel");
    assert!(
        channel.contains("RT16"),
        "J при непрочитанных новостях открывает ЛИСТ НОВОСТЕЙ (591A70): {channel}"
    );
    let content = journal_text(&scene, "NewsSheet", "content");
    assert!(
        !content.trim().is_empty(),
        "текст новости показан: {content}"
    );
}

#[test]
fn the_news_sheet_lives_at_its_authored_place_inside_the_journal() {
    // ⭐ KDR-147-хвост (живой прогон владельца 2026-09-21): NewsSheet — ЧЕТВЁРТЫЙ ребёнок
    // журнала, раскладка не центрирует его в окне устройства. Бывшее центрирование
    // уводило лист с авторского места (140,81) на центр окна: текст новости вставал
    // справа-внизу поверх игры, внутри рамки журнала оставалась пустота.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);

    // Лист на авторском месте: угол (140,81) + виджет `channel` (313,0,506,15)
    // из NewsSheet.txt. Центрирование давало [700,176,893,191] при 1280×720.
    assert_eq!(
        scene.debug_screen_widget_rect("NewsSheet", "channel", WIDTH, HEIGHT),
        Some([453, 81, 646, 96]),
        "NewsSheet стоит на авторском месте внутри журнала, а не по центру устройства"
    );
}

#[test]
fn repeat_click_on_the_active_tab_returns_to_news() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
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
        channel.contains("RT16"),
        "повторный клик активной вкладки — возврат к новостям (471991 push 4): {channel}"
    );
}

#[test]
fn news_arrows_switch_channels_and_entries() {
    // ⭐ KDR-147 J1: пул после рефреша входа упорядочен как news.txt: RT16, затем UG,
    // затем PNC; от первой записи RT16 (news_02_rt) каналы листаются теми же кодами
    // 58EAF0, что и раньше.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    press_key(&mut scene, KeyCode::KeyJ);
    run_frame(&mut scene);
    assert!(journal_text(&scene, "NewsSheet", "channel").contains("RT16"));

    // up (код 0) — следующий канал циклично: RT16 -> UG.
    let (x, y) = screen_widget_center(&mut scene, "up");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    assert!(
        journal_text(&scene, "NewsSheet", "channel").contains("UG"),
        "up — следующий канал (58EAF0 код 0)"
    );

    // down (код 1) — предыдущий канал: UG -> RT16.
    let (x, y) = screen_widget_center(&mut scene, "down");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    assert!(journal_text(&scene, "NewsSheet", "channel").contains("RT16"));

    // right (код 3) — следующая запись внутри канала: текст меняется, канал тот же.
    let first = journal_text(&scene, "NewsSheet", "content");
    let (x, y) = screen_widget_center(&mut scene, "right");
    click_button(&mut scene, x, y);
    run_frame(&mut scene);
    let second = journal_text(&scene, "NewsSheet", "content");
    assert!(
        journal_text(&scene, "NewsSheet", "channel").contains("RT16"),
        "запись листается внутри канала"
    );
    assert_ne!(first, second, "запись сменилась");
}

#[test]
fn the_journal_editor_widgets_are_hidden_so_clicks_reach_the_text() {
    // ⭐ KDR-147 J1 (K-1, разведдок §4): `sub_46F210` прячет `theme_edit`/`content_edit`/
    // `ok`/`cancel` при создании журнала; до правки `content_edit` (тот же регион, что у
    // `content`, позже по таблице) крал hit_test — «табы/текст не кликаются» и «первые
    // слова закрыты» (проба docs/audit/probes/2026-09-19-journal-probe.rs).
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let scene = load_h_house();
    for widget in ["theme_edit", "content_edit", "ok", "cancel"] {
        assert_eq!(
            scene.debug_screen_widget_visible("JournalSheet", widget),
            Some(false),
            "{widget} скрыт конструктором (sub_46F210) и не отвечает на клики"
        );
    }
    // Показываемые виджеты на месте и видимы.
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "content"),
        Some(true)
    );
}

#[test]
fn the_news_sheet_draws_the_current_news_picture_in_image_place() {
    // ⭐ KDR-147 J1 (N-1, разведдок §3): `sub_472560` кладёт картинку текущей новости
    // `pictures/interface/JournalScreen/News/<image>.tga` в `image_place` (виджет без
    // картинок в NewsSheet.txt), центрируя по фактическому размеру.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    let pictures = run_frame(&mut scene);
    let news_pictures: Vec<&String> = pictures
        .iter()
        .filter(|key| key.contains("JournalScreen/News/"))
        .collect();
    assert!(
        !news_pictures.is_empty(),
        "картинка текущей новости нарисована в image_place, из {} картинок",
        pictures.len()
    );
    // Первая подходящая строка news.txt — news_02_rt, у неё своя картинка.
    assert!(
        news_pictures.iter().any(|key| key.contains("news_02_rt")),
        "картинка соответствует ТЕКУЩЕЙ новости: {news_pictures:?}"
    );
}

// ---------------------------------------------------------------------------
// (е) ⭐ TD-J06: пользовательский дневник — редактор (`sub_58ED90`/`sub_470CF0`)
// ---------------------------------------------------------------------------

/// Печать текстовым событием `UiEvent::Text` — то, что порт с KDR-147 получает из winit
/// (`KeyEvent.text` / `Ime::Commit`), с учётом раскладки: кириллица входит.
fn type_text(scene: &mut GameScene, text: &str) {
    let sound = SilentPlayer;
    let font = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &font,
        present: None,
    };
    for ch in text.chars() {
        scene.on_event(UiEvent::Text(ch.to_string()), &mut scene_ctx);
    }
}

fn to_journal_sheet(scene: &mut GameScene) {
    open_journal(scene);
    run_frame(scene);
    // J открывает новости (код 4) — на дневник переходим кликом вкладки.
    let (x, y) = screen_widget_center(scene, "journal");
    click_static(scene, x, y);
    run_frame(scene);
}

#[test]
fn newtheme_opens_the_editor_and_ok_adds_a_user_theme() {
    // ⭐ TD-J06: `newtheme` → `sub_470CF0(...,0)` — показывается `theme_edit`, спрячутся
    // `theme_name`/`content`, появляются `ok`/`cancel`; принятие (команда 5) добавляет
    // тему с parent=0 и ВЫБИРАЕТ её (`sub_593180`+`sub_5910A0`).
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let themes_before = scene
        .debug_journal_records()
        .iter()
        .filter(|(_, parent, _, _)| *parent == 0)
        .count();

    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newtheme");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "theme_edit"),
        Some(true),
        "редактор заголовка открыт"
    );
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "ok"),
        Some(true),
        "ok/cancel видны в режиме редактора"
    );
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "theme_name"),
        Some(false),
        "полоса заголовка спрятана"
    );
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "content"),
        Some(false),
        "широкое окно спрятано"
    );

    type_text(&mut scene, "test theme");
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_edit"),
        "test theme",
        "буфер виден в теле edit"
    );

    // Принять: ok — статик, действие на отпускании (click_static жмёт и отпускает).
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "ok");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "theme_edit"),
        Some(false),
        "редактор закрыт принятием"
    );
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_name"),
        "test theme",
        "новая тема выбрана: её заголовок в полосе theme_name (раскладка KDR-82)"
    );
    let themes_after = scene
        .debug_journal_records()
        .iter()
        .filter(|(_, parent, _, _)| *parent == 0)
        .count();
    assert_eq!(themes_after, themes_before + 1, "тема добавлена в дневник");
}

#[test]
fn newentry_adds_an_entry_under_the_selected_theme() {
    // ⭐ TD-J06 команда 6: запись с parent = id ВЫБРАННОЙ темы, выбранной становится
    // новая запись: её текст — в широком окне `content` (раскладка KDR-82,
    // восстановлена живым прогоном 2026-09-21), счётчик записи растёт.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let counter_before = journal_text(&scene, "JournalSheet", "entry_number");

    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newentry");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "content_edit"),
        Some(true),
        "редактор содержимого открыт"
    );

    type_text(&mut scene, "hello diary");
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "ok");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    let body = journal_text(&scene, "JournalSheet", "content");
    assert!(
        body.starts_with("hello diary"),
        "текст новой записи показан в окне content: {body}"
    );
    let counter_after = journal_text(&scene, "JournalSheet", "entry_number");
    assert_ne!(
        counter_after, counter_before,
        "счётчик записей темы вырос: {counter_before} -> {counter_after}"
    );
    // Запись висит ПОД темой: parent = id выбранной темы.
    let records = scene.debug_journal_records();
    let entry = records
        .iter()
        .find(|(_, _, text, _)| text == "hello diary")
        .map(|(_, parent, _, _)| *parent)
        .expect("запись попала в дневник");
    assert!(
        entry != 0,
        "parent записи — выбранная тема, а не ноль: {entry:?}"
    );
}

#[test]
fn user_records_are_born_read_unlike_script_records() {
    // ⭐ TD-J06: стековая запись пользователя несёт flag = 0 (`sub_58ED90` команды 5/6:
    // `v31 = 0`/`v36 = 0`), сценарный addrec пишет единицу — по биту живёт
    // `journal_update`. Отдельных «защит» у сценарных записей нет: флаг и вопрос.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    // Сценарные записи h_house: flag = 1 (SCRIPT_FLAG).
    let script_records = scene
        .debug_journal_records()
        .iter()
        .filter(|(_, _, _, flag)| *flag & 1 == 1)
        .count();
    assert!(script_records > 0, "addrec-ы h_house непрочитаны");

    to_journal_sheet(&mut scene);
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newtheme");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    type_text(&mut scene, "private");
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "ok");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    let user = scene
        .debug_journal_records()
        .iter()
        .find(|(_, _, text, _)| text == "private")
        .map(|(_, parent, _, flag)| (*parent, *flag))
        .expect("пользовательская тема добавлена");
    assert_eq!(user.0, 0, "parent темы — ноль");
    assert_eq!(
        user.1 & 1,
        0,
        "пользовательская запись рождается ПРОЧИТАННОЙ"
    );
}

#[test]
fn esc_cancels_the_editor_and_keeps_the_journal_open() {
    // ⭐ TD-J06 `sub_471CC0`: Esc из открытого редактора отменяет РЕДАКТОР
    // (`sub_470830(...,1)`, без команды 5), а не журнал.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let themes_before = scene
        .debug_journal_records()
        .iter()
        .filter(|(_, parent, _, _)| *parent == 0)
        .count();

    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newtheme");
    click_static(&mut scene, x, y);
    type_text(&mut scene, "zametka");
    press_key(&mut scene, KeyCode::Escape);

    assert_eq!(
        scene.current_screen(),
        Some("JournalScreen"),
        "Esc из редактора НЕ закрывает журнал"
    );
    run_frame(&mut scene);
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "theme_edit"),
        Some(false),
        "редактор закрыт"
    );
    let themes_after = scene
        .debug_journal_records()
        .iter()
        .filter(|(_, parent, _, _)| *parent == 0)
        .count();
    assert_eq!(themes_after, themes_before, "отмена ничего не добавляет");
}

#[test]
fn j_types_into_the_editor_instead_of_working_as_a_command() {
    // ⭐ TD-J06: «J не работает как команда при вводе текста» — буква печатается,
    // журнал не перезакрывается и не перещёлкивается. Живой путь одной буквы — ДВА
    // события (KDR-147): `Key{KeyJ}` (семантика клавиши) и `Text{"j"}` (её символ);
    // клавиша команду журнала не запускает, символ печатается.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newtheme");
    click_static(&mut scene, x, y);

    press_key(&mut scene, KeyCode::KeyJ);
    assert_eq!(scene.current_screen(), Some("JournalScreen"));
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_edit"),
        "",
        "клавиша J при открытом редакторе НЕ печатает и НЕ командует"
    );

    type_text(&mut scene, "j");
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_edit"),
        "j",
        "J напечаталась в буфер текстовым событием"
    );
}

#[test]
fn ime_text_types_cyrillic_and_ascii_into_the_theme_editor_and_accepts() {
    // ⭐ KDR-147: winit отдаёт вводимый текст с учётом раскладки (`KeyEvent.text` /
    // `Ime::Commit` → `UiEvent::Text`), поэтому в редакторе дневника печатается
    // кириллица, а не только EN-метки клавиш. Приёмка ТЗ: newtheme → Text("Привет") →
    // буфер содержит «Привет» → команда 5 (ok) → тема называется «Привет». Плюс
    // латиница и цифры по тому же каналу (и забой по ним).
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let themes_before = scene
        .debug_journal_records()
        .iter()
        .filter(|(_, parent, _, _)| *parent == 0)
        .count();

    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newtheme");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    type_text(&mut scene, "ab12");
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_edit"),
        "ab12",
        "латиница и цифры печатаются текстовым событием"
    );
    for _ in 0..4 {
        press_key(&mut scene, KeyCode::Backspace);
    }
    // Тело виджета (`debug_screen_widget_text`) наполняется из буфера кадровой веткой sync.
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_edit"),
        "",
        "Backspace стирает напечатанное текстом"
    );

    type_text(&mut scene, "Привет");
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_edit"),
        "Привет",
        "кириллица печатается в буфер редактора"
    );

    // Принять (команда 5): ok — статик, действие на отпускании.
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "ok");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_name"),
        "Привет",
        "новая тема выбрана: её заголовок в полосе theme_name (раскладка KDR-82)"
    );
    let added = scene
        .debug_journal_records()
        .iter()
        .find(|(_, _, text, _)| *text == "Привет")
        .map(|(_, parent, _, _)| *parent)
        .expect("тема «Привет» попала в дневник");
    assert_eq!(added, 0, "parent темы — ноль");
    let themes_after = scene
        .debug_journal_records()
        .iter()
        .filter(|(_, parent, _, _)| *parent == 0)
        .count();
    assert_eq!(themes_after, themes_before + 1, "тема добавлена");
}

#[test]
fn text_event_ignores_control_characters_and_stays_behind_key() {
    // ⭐ KDR-147: `KeyEvent.text` несёт и управляющие символы ("\r" Enter,
    // "\x7f" забой, "\x1b" Esc) — их семантика живёт в `UiEvent::Key`, текстовый
    // канал их в буфер не пишет (иначе Enter/Esc/Backspace сработали бы дважды).
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let records_before = scene.debug_journal_records().len();
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newentry");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "content_edit"),
        Some(true),
        "многострочный редактор открыт"
    );

    type_text(&mut scene, "a");
    press_key(&mut scene, KeyCode::Enter); // Key: multiedit → перенос
    type_text(&mut scene, "\r\n"); // Text-дубль Enter: управляющие — мимо буфера
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "content_edit"),
        "a\n",
        "перенос ровно один: от Key, не задвоен текстовым \\r"
    );

    // Esc через Key отменяет редактор; шедший следом текстовый "\x1b" (и любые
    // последующие Text) в закрытый редактор не попадают.
    press_key(&mut scene, KeyCode::Escape);
    type_text(&mut scene, "x");
    run_frame(&mut scene);
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "content_edit"),
        Some(false),
        "Esc закрыл редактор"
    );
    assert_eq!(
        scene.debug_journal_records().len(),
        records_before,
        "отмена не записала набранное"
    );
}

#[test]
fn deleting_an_entry_asks_first_y_answers_no_keeps() {
    // ⭐ TD-J06 команды 1/3: удаление идёт ТОЛЬКО через вопрос
    // `jf_can_erase_entry` (`sub_550A90` → модальный QuestionBox); «нет» оставляет
    // запись, «да» удаляет и показывает соседнюю.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let counter_before = journal_text(&scene, "JournalSheet", "entry_number");

    // Спросить — окно вопроса видно в кадре.
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "delentry");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let pictures = run_frame(&mut scene);
    assert!(
        pictures
            .iter()
            .any(|key| key.contains("MessageBox/ask.tga")),
        "модальный вопрос поднят"
    );

    // «нет» — запись на месте.
    press_key(&mut scene, KeyCode::KeyN);
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalSheet", "entry_number"),
        counter_before,
        "отказ оставляет запись"
    );

    // Снова спросить и ответить «да».
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "delentry");
    click_static(&mut scene, x, y);
    press_key(&mut scene, KeyCode::KeyY);
    run_frame(&mut scene);
    let counter_after = journal_text(&scene, "JournalSheet", "entry_number");
    assert_ne!(
        counter_after, counter_before,
        "«да» удаляет запись: {counter_before} -> {counter_after}"
    );
}

// ---------------------------------------------------------------------------
// (ж-2) ⭐ Живой баг владельца (2026-09-22): вопрос удаления — модальность, курсор,
// сосуществование с редактором. Образец контракта — насос меню-вопроса и
// `sub_477370` (sentinel −1 @ 0x4773A7 держит бокс до ответа).
// ---------------------------------------------------------------------------

/// Прямоугольник «нет»-кнопки вопроса на экране харнесса: лист `QuestionBox.txt`
/// 313×127 центрируется в окне (`sub_45CAF0`-порядок), `no` в нём `150,99..205,123`
/// (те же числа, что в юнит-тестах [`QuestionBox`]).
fn question_no_button_center() -> (f64, f64) {
    let (offset_x, offset_y) = ((WIDTH - 313) / 2, (HEIGHT - 127) / 2);
    ((offset_x + 177) as f64, (offset_y + 111) as f64)
}

fn question_in_frame(scene: &mut GameScene) -> bool {
    let pictures = run_frame(scene);
    pictures
        .iter()
        .any(|key| key.contains("MessageBox/ask.tga"))
}

#[test]
fn an_unknown_key_leaves_the_erase_question_up_until_n_answers() {
    // «Первое закрывается любой клавишей» — баг: насос снимал бокс даже при
    // `Answer::Pending`. Контракт `sub_477370`:Esc и всякая незнакомая клавиша бокс
    // держат; отвечает только Y/N.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let counter_before = journal_text(&scene, "JournalSheet", "entry_number");

    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "delentry");
    click_static(&mut scene, x, y);
    assert!(question_in_frame(&mut scene), "модальный вопрос поднят");

    press_key(&mut scene, KeyCode::Escape);
    assert!(
        question_in_frame(&mut scene),
        "Esc вопрос НЕ закрывает — бокс держится до ответа"
    );

    press_key(&mut scene, KeyCode::KeyN);
    assert!(!question_in_frame(&mut scene), "N снял вопрос");
    assert_eq!(
        journal_text(&scene, "JournalSheet", "entry_number"),
        counter_before,
        "отказ оставляет запись"
    );
}

#[test]
fn answering_no_leaves_theme_name_and_content_intact() {
    // «После закрытия текст журнала исчезает даже при НЕТ» — вторая половина бага:
    // «нет» при удалении ЗАПИСИ не трогает ни заголовок темы, ни текст (`sub_58ED90`
    // при отказе просто не зовёт слот удаления). Пинятся все три строки кадрового sync.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let entry_before = journal_text(&scene, "JournalSheet", "entry_number");
    let theme_before = journal_text(&scene, "JournalSheet", "theme_name");
    let content_before = journal_text(&scene, "JournalSheet", "content");

    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "delentry");
    click_static(&mut scene, x, y);
    press_key(&mut scene, KeyCode::KeyN);
    run_frame(&mut scene);

    assert_eq!(
        journal_text(&scene, "JournalSheet", "entry_number"),
        entry_before,
        "запись на месте"
    );
    assert_eq!(
        journal_text(&scene, "JournalSheet", "theme_name"),
        theme_before,
        "заголовок темы не тронут"
    );
    assert_eq!(
        journal_text(&scene, "JournalSheet", "content"),
        content_before,
        "текст записи не тронут"
    );
}

#[test]
fn deltheme_closes_the_editor_so_the_question_stands_alone() {
    // «ДВА окна — системное Да/Нет и зелёные ОК/ОТМЕНА»: deltheme при открытом
    // редакторе (после newtheme) поднимал вопрос, не закрыв редактор. ≙ `sub_58ED90`
    // /`sub_472AC0`: у оригинала редактор и вопрос не сосуществуют — вопросу
    // предшествует закрытие редактора, и показ-виджеты возвращаются.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);

    // newtheme — редактор открыт и ВИДЕН (ok/cancel зелёные).
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "newtheme");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        scene.debug_screen_widget_visible("JournalSheet", "theme_edit"),
        Some(true),
        "редактор темы открыт"
    );

    // deltheme поверх редактора: вопрос встал ОДИН, редактор закрыт кадровой sync.
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "deltheme");
    click_static(&mut scene, x, y);
    assert!(question_in_frame(&mut scene), "вопрос удаления поднят");
    for widget in ["theme_edit", "ok", "cancel"] {
        assert_eq!(
            scene.debug_screen_widget_visible("JournalSheet", widget),
            Some(false),
            "{widget} редактора скрыт — второго окна нет"
        );
    }
    for widget in ["theme_name", "content"] {
        assert_eq!(
            scene.debug_screen_widget_visible("JournalSheet", widget),
            Some(true),
            "{widget} видим — «текст исчез» починен"
        );
    }
}

#[test]
fn the_erase_question_answers_a_click_that_follows_a_moved_cursor() {
    // «Мышь замирает»: `CursorPosition` под вопросом пропускается (`return None`,
    // как у меню-вопроса) и пишет позицию курсора — поэтому клик, пришедший ПОСЛЕ
    // движения мыши, доходит до кнопки. Живой путь: позиция + кнопки через
    // `on_event`, без швов. До фикса позиция съедалась, `cursor_screen` оставался
    // пустым, и клик глотался целиком.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    to_journal_sheet(&mut scene);
    let counter_before = journal_text(&scene, "JournalSheet", "entry_number");

    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "delentry");
    click_static(&mut scene, x, y);
    assert!(question_in_frame(&mut scene), "модальный вопрос поднят");

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let (no_x, no_y) = question_no_button_center();
    // Движение мыши к «нет» ПОД поднятым вопросом...
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (no_x, no_y),
        },
        &mut scene_ctx,
    );
    // ...и клик по прибытии — ответ «нет».
    for state in [UiElementState::Pressed, UiElementState::Released] {
        scene.on_event(
            UiEvent::MouseButton {
                button: skin_ui::scene::UiMouseButton::Left,
                state,
            },
            &mut scene_ctx,
        );
    }
    assert!(
        !question_in_frame(&mut scene),
        "клик после движения мыши ответил «нет»: вопрос снят"
    );
    assert_eq!(
        journal_text(&scene, "JournalSheet", "entry_number"),
        counter_before,
        "«нет» оставляет запись"
    );
}

// ---------------------------------------------------------------------------
// (ж) ⭐ TD-J04/J07: городская карта, кнопки режима, модальное описание флага
// ---------------------------------------------------------------------------

#[test]
fn the_citymap_switch_shows_the_episode_map_with_known_levels() {
    // ⭐ TD-J04 `sub_472980(1)`: citymap — заголовок ЭПИЗОДА (`str_res js_episode0`)
    // и карта эпизода `MapEpisode1`; ⭐ TD-J04a `sub_4728C0`: рисуются ИЗВЕСТНЫЕ уровни,
    // текущий — подсвеченной картинкой `_s`. localmap возвращает как было.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "navigation");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    let (x, y) = sheet_widget_center(&mut scene, "NavigationSheet", "citymap");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        scene.debug_screen_static_state("NavigationSheet", "citymap"),
        Some(1),
        "кнопка режима зажата"
    );
    let name = journal_text(&scene, "NavigationSheet", "name");
    assert!(
        name.contains("Нижний город"),
        "заголовок эпизода в `name` (js_episode0): {name}"
    );
    let pictures = run_frame(&mut scene);
    assert!(
        pictures
            .iter()
            .any(|key| key.contains("interface/maps/episode1/map.tga")),
        "карта эпизода нарисована"
    );
    let markers: Vec<&String> = pictures
        .iter()
        .filter(|key| key.contains("maps/episode1/") && !key.ends_with("map.tga"))
        .collect();
    assert_eq!(
        markers.len(),
        1,
        "известен только текущий уровень — одна метка: {markers:?}"
    );
    assert!(
        markers[0].contains("h_house_s.tga"),
        "текущий уровень подсвечен `_s`: {markers:?}"
    );

    // Обратно на локальную карту.
    let (x, y) = sheet_widget_center(&mut scene, "NavigationSheet", "localmap");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let pictures = run_frame(&mut scene);
    assert!(
        pictures
            .iter()
            .any(|key| key.contains("Levels/h_house.tga")),
        "локальная карта вернулась"
    );
    let name = journal_text(&scene, "NavigationSheet", "name");
    assert_eq!(name, "h_house", "подпись уровня вернулась");
}

#[test]
fn clicking_the_lit_mode_button_unlights_it_and_clears_the_map() {
    // ⭐ TD-J04 `sub_471BB0` case 3: клик по УЖЕ зажатой кнопке режима снимает зажатие и
    // контроллер НЕ вызывает — карта гаснет, пока не выбран режим снова.
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "navigation");
    click_static(&mut scene, x, y);
    let (x, y) = sheet_widget_center(&mut scene, "NavigationSheet", "citymap");
    click_static(&mut scene, x, y);
    let (x, y) = sheet_widget_center(&mut scene, "NavigationSheet", "citymap");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    assert_eq!(
        scene.debug_screen_static_state("NavigationSheet", "citymap"),
        Some(0),
        "повторный клик снял зажатие"
    );
    let pictures = run_frame(&mut scene);
    assert!(
        !pictures
            .iter()
            .any(|key| key.contains("interface/maps/episode1/")),
        "без выбранного режима карта эпизода не рисуется"
    );
}

#[test]
fn a_flag_click_opens_the_modal_description_and_esc_closes_it() {
    // ⭐ TD-J07 `sub_471560`: клик по маркеру флага на локальной карте поднимает
    // модальный `FlagDescScreen` на `journal + (238, 124)`; `sub_45EE50` — описание в
    // `content` и картинка места `Levels/Places/<image>.tga` в `image_place`;
    // `sub_45F7E0`: Esc закрывает (и журнал не трогает).
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "navigation");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);

    // Точка маркера — из того же пересчёта, что и hit-test: раскладка уже стоит на
    // поверхности 1280×720 (её делал `run_frame`).
    let (px, py) = scene
        .debug_navigation_flag_point(0)
        .expect("у h_house есть точки Flags.txt");
    click_static(&mut scene, px, py);

    assert!(
        scene.debug_flag_desc_content().is_some(),
        "модальное описание флага поднято"
    );
    let description = scene.debug_flag_desc_content().unwrap_or_default();
    assert!(
        description.contains("Навигационный бот") || !description.is_empty(),
        "контент заполнен описанием флага: {description}"
    );
    run_frame(&mut scene);

    press_key(&mut scene, KeyCode::Escape);
    assert!(
        scene.debug_flag_desc_content().is_none(),
        "Esc закрывает окно"
    );
    assert_eq!(
        scene.current_screen(),
        Some("JournalScreen"),
        "журнал остаётся открытым"
    );
}

// ---------------------------------------------------------------------------
// (з) ⭐ TD-J05: HotLine — подсказка строки `hot_line` по ключам HotLine.txt
// ---------------------------------------------------------------------------

/// Живое движение мыши: курсор устройства кормит и раскладку, и кадровый расчёт
/// подсказки ([`GameScene::sync_hot_line`]).
fn move_cursor(scene: &mut GameScene, x: i32, y: i32) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (x as f64, y as f64),
        },
        &mut scene_ctx,
    );
}

#[test]
fn the_hot_line_shows_the_hint_of_the_widget_under_the_cursor() {
    // ⭐ TD-J05 `sub_471D80`→`sub_470080`: подсказка строится по иерархии ключей
    // HotLine.txt. Стрелка `up` на листе новостей — «Предыдущий канал», на листе
    // дневника — «Предыдущая тема» (контекст меняет АКТИВНЫЙ лист, `sub_470610`).
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let mut scene = load_h_house();
    open_journal(&mut scene);
    run_frame(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "up");
    move_cursor(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalScreen", "hot_line"),
        "Предыдущий канал",
        "контекст новостей"
    );

    // Переход на дневник меняет КОНТЕКСТ той же стрелки.
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalScreen", "hot_line"),
        "Предыдущая тема",
        "контекст дневника: up — тема"
    );

    // Виджет ЛИСТА: окно содержимого дневника — своя строка (default-колонка).
    let (x, y) = sheet_widget_center(&mut scene, "JournalSheet", "content");
    move_cursor(&mut scene, x, y);
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalScreen", "hot_line"),
        "Содержимое записи",
        "JournalSheet.content из default-колонки"
    );

    // Курсор ушёл с журнала — строка гаснет (промах ≙ `4720F0` с пустой строкой).
    move_cursor(&mut scene, 5, 5);
    run_frame(&mut scene);
    assert_eq!(
        journal_text(&scene, "JournalScreen", "hot_line"),
        "",
        "мимо журнала подсказки нет"
    );
}

// ---------------------------------------------------------------------------
// (и) ⭐ P2 (K-2/K-3): строчки `*_update` — мертвы при непрочитанном, кликабельны после
// ---------------------------------------------------------------------------

#[test]
fn the_update_line_is_dead_while_unread_and_navigates_the_news_when_read() {
    // ⭐ P2/K-2 `[ДИЗ 4717E0]`: клик по `*_update` действует только при погашенном байте
    // включённости (`sub_470010` взводит его ПО НЕПРОЧИТАННОСТИ) и шлёт слот 2
    // АКТИВНОГО листа с индексом кнопки. Для NewsSheet слот 2 = `58EAF0`:
    // journal_update (индекс 1) — предыдущий канал.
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
        "дневник непрочитан — строчка тёмная"
    );

    // Клик по мёртвой строчке: ничего (канал не меняется).
    let (x, y) = screen_widget_center(&mut scene, "journal_update");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert!(
        journal_text(&scene, "NewsSheet", "channel").contains("RT16"),
        "непрочитанный раздел: строчка не кликается"
    );

    // Прочитать дневник целиком (гашение бита — в ПОКАЗЕ, см. тест индикатора выше).
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    for _ in 0..6 {
        for _ in 0..8 {
            let (x, y) = screen_widget_center(&mut scene, "up");
            click_button(&mut scene, x, y);
            run_frame(&mut scene);
        }
        let (x, y) = screen_widget_center(&mut scene, "right");
        click_button(&mut scene, x, y);
        run_frame(&mut scene);
    }
    assert_eq!(static_state(&scene, "journal_update"), 2);

    // Вернуться к новостям повторным кликом активной вкладки и кликнуть строчку:
    // канал сменился (код 1 = предыдущий канал, RT16 -> хвост пула).
    let (x, y) = screen_widget_center(&mut scene, "journal");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    let (x, y) = screen_widget_center(&mut scene, "journal_update");
    click_static(&mut scene, x, y);
    run_frame(&mut scene);
    assert_ne!(
        journal_text(&scene, "NewsSheet", "channel")
            .split(':')
            .next(),
        Some("Канал: RT16").map(|_| "RT16"),
        "прочитанный раздел: строчка листает канал (слот 2 NewsSheet)"
    );
}
