//! HiDPI: интерфейс раскладывается в ЛОГИЧЕСКИХ пикселях «физика ÷ целый масштаб», клики приходят
//! физическими.
//!
//! Тест идёт по образцу `logic_journal_screen.rs` (тот же журнал как подопытный экран) и через
//! настоящие швы: раскладка — `debug_screen_widget_rect` (та же `layout_in_game_screens`, что у
//! отрисовки), клик — настоящие `UiEvent::CursorPosition` (ФИЗИЧЕСКИЕ координаты окна) +
//! `UiEvent::MouseButton` через `on_event`, то есть весь делитель физика→логика стоит на пути.

use crate::common::game_dir;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent, UiMouseButton};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

/// Логический холст ретины: физика `2560×1600` при масштабе `2`.
const LOGICAL: (i32, i32) = (1280, 800);
/// Физическая поверхность retina-окна и её ЦЕЛЫЙ масштаб.
const PHYSICAL: (u32, u32) = (2560, 1600);
const SCALE: u32 = 2;
/// Журнал в авторских пикселях — центр обязан совпасть с фактор-1 раскладкой `LOGICAL`.
const JOURNAL: (i32, i32) = (713, 574);

fn load_scaled(width: u32, height: u32, ui_scale: u32) -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
    crate::common::install_start_game_records_only(&Assets::new(game_dir()));
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        "h_house",
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("h_house loads headless");
    scene.debug_set_frame_size_scaled(width, height, ui_scale);
    // Стартовые триггеры карты (`__sys.act`) выполняются кадрами, как всякий акт.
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

fn on_event(scene: &mut GameScene, event: UiEvent) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(event, &mut scene_ctx);
}

fn press_key(scene: &mut GameScene, code: KeyCode) {
    for state in [UiElementState::Pressed, UiElementState::Released] {
        on_event(
            scene,
            UiEvent::Key {
                code,
                state,
                repeat: false,
            },
        );
    }
}

/// Клик физическими координатами окна: `CursorPosition` приходит физическим (как его шлёт
/// `skin_ui::window::route_cursor`), кнопка — событием, точку берёт из [`GameScene`]'s
/// собственного курсора. Масштаб `k = PHYSICAL / LOGICAL`.
fn click_physical(scene: &mut GameScene, logical: (i32, i32)) {
    let k = f64::from(SCALE);
    on_event(
        scene,
        UiEvent::CursorPosition {
            physical: (f64::from(logical.0) * k, f64::from(logical.1) * k),
        },
    );
    for state in [UiElementState::Pressed, UiElementState::Released] {
        on_event(
            scene,
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            },
        );
    }
}

fn tab_center(scene: &mut GameScene, widget: &str) -> (i32, i32) {
    let [left, top, right, bottom] = scene
        .debug_screen_widget_rect("JournalScreen", widget, LOGICAL.0, LOGICAL.1)
        .unwrap_or_else(|| panic!("JournalScreen/{widget} есть в таблице"));
    ((left + right) / 2, (top + bottom) / 2)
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

/// Раскладка журнала в ЛОГИЧЕСКИХ пикселях: при физике `2560×1600` и масштабе `2` окно
/// центрируется ровно там же, где при фактор-1 окне `1280×800` — «центр логического холста».
#[test]
fn retina_scale_two_centers_the_journal_in_logical_pixels() {
    let mut base = load_scaled(LOGICAL.0 as u32, LOGICAL.1 as u32, 1);
    open_journal(&mut base);
    let expected = base
        .debug_screen_widget_rect("JournalScreen", "journal", LOGICAL.0, LOGICAL.1)
        .expect("фактор-1 раскладка");

    let mut scene = load_scaled(PHYSICAL.0, PHYSICAL.1, SCALE);
    open_journal(&mut scene);
    let retina = scene
        .debug_screen_widget_rect("JournalScreen", "journal", LOGICAL.0, LOGICAL.1)
        .expect("retina-раскладка");

    assert_eq!(retina, expected, "масштаб не двигает логическую раскладку");
    // И содержательно: окно журнала 713×574 центрировано в логическом 1280×800
    // ([283, 113, 996, 687]), а вкладка стоит внутри него.
    let window = [
        (LOGICAL.0 - JOURNAL.0) / 2,
        (LOGICAL.1 - JOURNAL.1) / 2,
        (LOGICAL.0 - JOURNAL.0) / 2 + JOURNAL.0,
        (LOGICAL.1 - JOURNAL.1) / 2 + JOURNAL.1,
    ];
    let [left, top, right, bottom] = retina;
    assert!(
        left >= window[0] && top >= window[1] && right <= window[2] && bottom <= window[3],
        "вкладка {retina:?} обязана лежать внутри центрированного окна {window:?}"
    );
}

/// Клик в ФИЗИЧЕСКИХ координатах (`×2`) попадает в тот же виджет журнала, что и при масштабе 1:
/// делитель физика→логика стоит на настоящем пути ввода.
#[test]
fn a_physical_click_hits_the_widget_under_retina_scale() {
    let mut scene = load_scaled(PHYSICAL.0, PHYSICAL.1, SCALE);
    open_journal(&mut scene);
    assert_eq!(static_state(&scene, "journal"), 0, "вкладка не зажата");

    let (x, y) = tab_center(&mut scene, "journal");
    click_physical(&mut scene, (x, y));
    assert_eq!(
        static_state(&scene, "journal"),
        1,
        "клик физикой (×2) зажигает вкладку журнала"
    );
    assert_eq!(static_state(&scene, "database"), 0, "соседние погашены");
}

/// Содержимое интерфейсного слоя от масштаба не зависит: при одном логическом холсте — тот же
/// список картинок в том же порядке. Две оговорки: ПЕРВАЯ загрузка тянет катсцену стартовых
/// триггеров (глобальное состояние POL-runtime переживает `load_debug`) — только прогрев; ресайз
/// ОДНОЙ загрузки посередине переставляет строки новостной колонки при k=1 (свойство
/// `apply_anchors`), поэтому сравниваются две СВЕЖИЕ.
#[test]
fn the_interface_frame_draws_the_same_pictures_at_any_scale() {
    let _warmup = load_scaled(LOGICAL.0 as u32, LOGICAL.1 as u32, 1);
    let factor_one =
        load_scaled(LOGICAL.0 as u32, LOGICAL.1 as u32, 1).debug_interface_picture_keys();
    let retina = load_scaled(PHYSICAL.0, PHYSICAL.1, SCALE).debug_interface_picture_keys();
    // И на той же физике без масштаба (чистая инвариантность k при равном холсте была бы
    // тривиальной, этот вариант — «физика ÷ масштаб == логика» с обеих сторон).
    assert_eq!(retina, factor_one, "перечень картинок слоя одинаков");
    assert!(
        !retina.is_empty(),
        "журнал обязан нарисовать хотя бы одну картинку"
    );
}

/// Ключ порта `port.ui.scale` (режим «авто» по умолчанию): масштаб интерфейса уровня берётся не только у ОС, но и по размеру окна — 2K остаётся ×1 (вид, которым владелец доволен), 4K без масштаба ОС даёт ×2, ретина с масштабом ОС 2 — ×2. Живой путь: событие `ScaleFactorChanged` после `Resized`, как их шлёт драйвер окна.
#[test]
fn the_auto_ui_scale_follows_the_window_size_and_the_os_factor() {
    // Реестр процесса читает настоящий `kdrport_config/system.cfg`: пин умолчаний, чтобы ручная настройка владельца (`port.ui.scale`) не меняла тест.
    kdgame::core::config::init_registry(SystemConfig::default());
    let mut scene = load_scaled(1280, 800, 1);
    for (physical, os_factor, expected, what) in [
        ((2560, 1440), 1.0, 1, "2K без масштаба ОС"),
        ((3840, 2160), 1.0, 2, "4K без масштаба ОС"),
        ((2560, 1600), 2.0, 2, "ретина (масштаб ОС 2)"),
        ((1600, 1200), 1.0, 1, "окно порта по умолчанию"),
    ] {
        scene.debug_set_frame_size(physical.0, physical.1);
        on_event(
            &mut scene,
            UiEvent::ScaleFactorChanged {
                scale_factor: os_factor,
                physical_size: physical,
            },
        );
        assert_eq!(scene.debug_ui_scale(), expected, "{what}");
    }
}
