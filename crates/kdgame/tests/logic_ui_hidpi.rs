//! ⭐ HiDPI (2026-09-22): интерфейс раскладывается в ЛОГИЧЕСКИХ пикселях «физика ÷ целый
//! масштаб», клики приходят физическими. Живой баг владельца: «на 2K-мониторе норм, на нативном
//! retina MacBook HUD и инвентарь невероятно мелкие» — UI-слой раньше ложился в физические
//! пиксели 1:1, и HUD 640×480 на факторе 2 выглядел вдвое меньше задуманного.
//!
//! Тест идёт по образцу `logic_journal_screen.rs` (тот же журнал как подопытный экран) и через
//! настоящие швы: раскладка — `debug_screen_widget_rect` (та же `layout_in_game_screens`, что у
//! отрисовки), клик — настоящие `UiEvent::CursorPosition` (ФИЗИЧЕСКИЕ координаты окна) +
//! `UiEvent::MouseButton` через `on_event`, то есть весь делитель физика→логика стоит на пути.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent, UiMouseButton};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
/// Логический холст ретины: физика `2560×1600` при масштабе `2`.
const LOGICAL: (i32, i32) = (1280, 800);
/// Физическая поверхность retina-окна и её ЦЕЛЫЙ масштаб.
const PHYSICAL: (u32, u32) = (2560, 1600);
const SCALE: u32 = 2;
/// Журнал в авторских пикселях — центр обязан совпасть с фактор-1 раскладкой `LOGICAL`.
const JOURNAL: (i32, i32) = (713, 574);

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

fn load_scaled(width: u32, height: u32, ui_scale: u32) -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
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
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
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
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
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
/// список картинок в том же порядке. Две оговорки прогонов (2026-09-22): ПЕРВАЯ в процессе
/// загрузка тянет катсцену стартовых триггеров (глобальное состояние POL-runtime переживает
/// `load_debug`), поэтому она здесь только прогревочная; ресайз ОДНОЙ загрузки посередине
/// переставляет строки новостной колонки и при k=1 (до-существующее свойство `apply_anchors`),
/// поэтому сравниваются две СВЕЖИЕ загрузки.
#[test]
fn the_interface_frame_draws_the_same_pictures_at_any_scale() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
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
