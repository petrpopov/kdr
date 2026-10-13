//! «Помощник» на НАСТОЯЩЕЙ КАРТЕ ремастера: у `kdgame.exe` 1.64 его нет (менеджера и куска сейва `logic_helper` в образе нет, см. `docs/spec-b3a-helper.md`), поэтому новая игра, журнал и F1 не открывают ни одного окна даже с включённым показом. Сам помощник КДР 1.8 проверяют автоматы (`logic::helper`) и сценарий `crates/harness/scenarios/pc18/pc18_helper.kdr` (`crates/harness/tests/other_games.rs`).

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::helper;
use kdgame::logic::pol::runtime;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// Новая игра на `level` с настоящей кампанией (`LoadRequest` без `Incoming` — вход новой игры).
fn new_game(level: &str) -> GameScene {
    open(level, false)
}

/// То же без сценариев кампании: вступительная катсцена `h_house` держит очередь актов, а пока она непуста, клавиши игры мертвы (`game_form_held_by_script`); проверкам ввода нужна тихая карта.
fn quiet_new_game(level: &str) -> GameScene {
    open(level, true)
}

fn open(level: &str, quiet: bool) -> GameScene {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    helper::reset_for_tests();
    // Показ включён, как в запущенной игре: молчание — от движка ремастера, а не от выключенного показа.
    helper::force_for_tests(true);
    let assets = Rc::new(Assets::new(base));
    runtime::install(if quiet {
        runtime::PolRuntime::from_sources(Vec::new())
    } else {
        runtime::PolRuntime::load(&assets)
    });
    let mut scene = GameScene::load(assets, level).expect("уровень грузится");
    scene.debug_set_frame_size(800, 600);
    scene
}

fn send(scene: &mut GameScene, event: UiEvent) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(event, &mut ctx);
}

fn frames(scene: &mut GameScene, count: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..count {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

fn key(scene: &mut GameScene, code: KeyCode) {
    for state in [UiElementState::Pressed, UiElementState::Released] {
        send(
            scene,
            UiEvent::Key {
                code,
                state,
                repeat: false,
            },
        );
    }
}

fn window_name(scene: &GameScene) -> Option<&'static str> {
    scene.helper_window_view().map(|view| view.name)
}

/// Новая игра ремастера с настоящей кампанией: ни `new_game`, ни подсказки игровой формы — окна нет, хотя `helper.txt` и форма в паках лежат.
#[test]
fn a_remaster_new_game_opens_no_hint() {
    let mut scene = new_game("h_house");
    frames(&mut scene, 30);
    assert_eq!(window_name(&scene), None);
    assert_eq!(scene.helper_queue_len(), 0);
    assert_eq!(helper::saved(), None, "помощников не построено");
}

/// Вход на `china_town` (подсказка `china_town_load` у 1.8) на ремастере тоже молчит.
#[test]
fn entering_china_town_opens_no_hint_on_the_remaster() {
    let mut scene = new_game("china_town");
    frames(&mut scene, 10);
    assert_eq!(window_name(&scene), None);
}

/// Журнал по `J` и F1 на ремастере молчат: подписчиков нет, повторять нечего.
#[test]
fn the_journal_and_f1_open_no_hint_on_the_remaster() {
    let mut scene = quiet_new_game("h_house");
    frames(&mut scene, 3);
    key(&mut scene, KeyCode::KeyJ);
    frames(&mut scene, 3);
    assert_eq!(window_name(&scene), None);
    key(&mut scene, KeyCode::F1);
    frames(&mut scene, 3);
    assert_eq!(window_name(&scene), None);
    key(&mut scene, KeyCode::Escape);
    frames(&mut scene, 3);
    key(&mut scene, KeyCode::F1);
    frames(&mut scene, 3);
    assert_eq!(window_name(&scene), None);
}

/// Снимок ремастера куска помощника не несёт (у `kdgame` его нет), а загрузка снимка с куском (старый сейв порта) помощников не строит.
#[test]
fn the_remaster_save_carries_no_helper_piece() {
    let mut scene = new_game("h_house");
    frames(&mut scene, 3);
    let saved = scene.snapshot().expect("снимок");
    assert_eq!(saved.helper, None);
    let mut with_piece = saved.clone();
    with_piece.helper = Some(helper::SaveHelper {
        global: false,
        helpers: Vec::new(),
    });
    scene.apply_loaded(&with_piece);
    frames(&mut scene, 3);
    assert_eq!(helper::saved(), None);
    assert_eq!(window_name(&scene), None);
}
