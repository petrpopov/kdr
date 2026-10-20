//! Уровень и ввод для тестов: загрузка настоящей карты, контекст сцены без звука, события клавиш
//! и мыши, прогон кадров, поиск тел.

use crate::core::config::SystemConfig;
use crate::data::Assets;
use crate::level::scene::{DebugOptions, GameScene};
use crate::logic::hex::SealedGrid;
use crate::logic::path::PassField;
use crate::logic::pol::runtime::{self, PolRuntime};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCmd, SceneCtx, UiElementState, UiEvent, UiMouseButton};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// Шаг кадра большинства сценарных тестов (20 кадров в секунду).
pub const DT: Duration = Duration::from_millis(50);

/// Встроенный шрифт — один на процесс (разбор TTF не повторяется в каждом тесте).
pub fn text() -> &'static TextRenderer {
    static TEXT: OnceLock<TextRenderer> = OnceLock::new();
    TEXT.get_or_init(|| TextRenderer::from_bytes(BUNDLED_FONT))
}

/// Контекст сцены без звука и без вывода кадра — тот, которым тесты гонят `tick`/`on_event`.
pub fn ctx() -> SceneCtx<'static> {
    SceneCtx {
        sound: &SilentPlayer,
        text: text(),
        present: None,
    }
}

/// `Assets` установки игры ([`super::paths::game_dir`]: без игры — паника).
pub fn assets() -> Rc<Assets> {
    Rc::new(Assets::new(super::paths::game_dir()))
}

/// То же, что [`assets`], без `Rc` — для таблиц, которым сцена не нужна.
pub fn assets_plain() -> Assets {
    Assets::new(super::paths::game_dir())
}

/// Настоящий уровень поставки. Не загрузился — ПАДЕНИЕ с текстом ошибки, а не тихий пропуск.
pub fn load_level(name: &str) -> GameScene {
    GameScene::load(assets(), name)
        .unwrap_or_else(|error| panic!("уровень {name} не загрузился: {error}"))
}

/// `china_town` в отладочной загрузке: посев 4242 (раскладка повторяется событие в событие),
/// `possess_any` (выбрать можно любое тело), настройки по умолчанию, а не пользовательский
/// конфиг, кадр 1280×720.
pub fn load_china_town() -> GameScene {
    crate::logic::rng::pin_seed(Some(4242));
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    let mut scene =
        GameScene::load_debug(assets(), "china_town", &options, &SystemConfig::default())
            .expect("china_town loads headless");
    scene.debug_set_frame_size(1280, 720);
    scene
}

/// Самый дальний (по волне без учёта занятости) достижимый гекс от `start` — цель максимальной
/// длины.
pub fn farthest_reachable(scene: &GameScene, start: usize) -> usize {
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("у уровня есть сетка");
    let field = PassField::compute(sealed, start, |_| None);
    (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max()
        .map(|(_, hex)| hex)
        .expect("a non-empty grid has a reachable hex")
}

/// Кампания без триггеров: очередь актов пуста, форма игрока принимает ввод сразу
/// (`sub_510260`). Ставить ПОСЛЕ загрузки уровня — тела и вещи остаются от загрузки.
pub fn quiet_after_load() {
    runtime::install(PolRuntime::from_sources(Vec::new()));
}

/// Кампания из одного триггера поставки — `strigger start_game` (`Scripts/acts/__sys.act`) без
/// хвоста `& first_scene_act`: журнал наполняется тремя `addrec`, а вступительная катсцена, под
/// которой клавиши не доходят до формы игрока, не начинается. Строка берётся из файла, а не
/// переписывается. Ставить ДО загрузки уровня.
pub fn install_start_game_records_only(assets: &Assets) {
    let text = std::fs::read(assets.asset("Scripts/acts/__sys.act"))
        .expect("Scripts/acts/__sys.act must be readable");
    let text = String::from_utf8_lossy(&text);
    let line = text
        .lines()
        .find(|line| line.starts_with("strigger start_game"))
        .expect("__sys.act must declare `strigger start_game`");
    let records = line
        .strip_suffix(" & first_scene_act.")
        .expect("start_game must end with `& first_scene_act.`");
    let mut runtime = PolRuntime::from_sources(vec![(
        "start_game.act".to_owned(),
        format!("{records}.\n").into_bytes(),
    )]);
    runtime.load_data(assets);
    runtime::install(runtime);
}

/// Кампания из одного исходника `.act` (имя файла `name`) — без данных поставки.
pub fn install_campaign(name: &str, source: &str) {
    runtime::install(PolRuntime::from_sources(vec![(
        name.to_owned(),
        source.as_bytes().to_vec(),
    )]));
}

/// Один кадр сцены длиной `dt`.
pub fn tick(scene: &mut GameScene, dt: Duration) -> SceneCmd {
    scene.tick(dt, &mut ctx())
}

/// `frames` кадров по [`DT`].
pub fn run_frames(scene: &mut GameScene, frames: usize) {
    run_frames_dt(scene, frames, DT);
}

/// `frames` кадров по `dt`.
pub fn run_frames_dt(scene: &mut GameScene, frames: usize, dt: Duration) {
    for _ in 0..frames {
        scene.tick(dt, &mut ctx());
    }
}

/// Событие сцене через [`ctx`].
pub fn send(scene: &mut GameScene, event: UiEvent) -> SceneCmd {
    scene.on_event(event, &mut ctx())
}

/// Событие клавиши: нажатие (`pressed`) или отпускание, без автоповтора.
pub fn key_event(code: KeyCode, pressed: bool) -> UiEvent {
    UiEvent::Key {
        code,
        state: if pressed {
            UiElementState::Pressed
        } else {
            UiElementState::Released
        },
        repeat: false,
    }
}

/// Событие кнопки мыши.
pub fn button_event(button: UiMouseButton, pressed: bool) -> UiEvent {
    UiEvent::MouseButton {
        button,
        state: if pressed {
            UiElementState::Pressed
        } else {
            UiElementState::Released
        },
    }
}

/// Событие левой кнопки мыши.
pub fn mouse_event(pressed: bool) -> UiEvent {
    button_event(UiMouseButton::Left, pressed)
}

/// Событие правой кнопки мыши.
pub fn right_mouse_event(pressed: bool) -> UiEvent {
    button_event(UiMouseButton::Right, pressed)
}

/// Полное нажатие клавиши: нажатие и отпускание (клавиши формы игрока действуют по отпусканию).
pub fn press_key(scene: &mut GameScene, code: KeyCode) {
    send(scene, key_event(code, true));
    send(scene, key_event(code, false));
}

/// Только нажатие клавиши (без отпускания).
pub fn key_down(scene: &mut GameScene, code: KeyCode) -> SceneCmd {
    send(scene, key_event(code, true))
}

/// Только отпускание клавиши.
pub fn key_up(scene: &mut GameScene, code: KeyCode) -> SceneCmd {
    send(scene, key_event(code, false))
}

/// Номер тела по системному имени (`sys_name` расстановки). Нет такого тела — падение.
pub fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на уровне нет тела {sys_name}"))
}
