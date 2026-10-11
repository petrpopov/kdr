//! «Помощник» доремастера (B3a) — приёмка НА НАСТОЯЩЕЙ КАРТЕ: h_house с настоящей кампанией, настоящие кадры, клавиши и мышь через `on_event`. Ни один тест не зовёт автоматы напрямую для проверки пути: события приходят оттуда, где их шлёт игра (загрузка уровня, горячая клавиша журнала, F1).

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::helper;
use kdgame::logic::pol::runtime;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent, UiMouseButton};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// Новая игра на `h_house` с настоящей кампанией (`LoadRequest` без `Incoming` — вход новой игры).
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
    // Без запущенной оболочки подсказки молчат; этим проверкам нужны настоящие окна.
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
    send(
        scene,
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        },
    );
    send(
        scene,
        UiEvent::Key {
            code,
            state: UiElementState::Released,
            repeat: false,
        },
    );
}

/// Клик по центру виджета окна: курсор, нажатие, дребезг на пиксель, отпускание.
fn click(scene: &mut GameScene, widget: &str) {
    let rect = scene
        .helper_widget_rect(widget, 800, 600)
        .unwrap_or_else(|| panic!("виджета {widget} в окне нет"));
    let (x, y) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    for (px, py, state) in [
        (x, y, None),
        (x, y, Some(UiElementState::Pressed)),
        (x + 1, y, None),
        (x, y, None),
        (x, y, Some(UiElementState::Released)),
    ] {
        send(
            scene,
            UiEvent::CursorPosition {
                physical: (f64::from(px), f64::from(py)),
            },
        );
        if let Some(state) = state {
            send(
                scene,
                UiEvent::MouseButton {
                    button: UiMouseButton::Left,
                    state,
                },
            );
        }
    }
}

fn window_name(scene: &GameScene) -> Option<&'static str> {
    scene.helper_window_view().map(|view| view.name)
}

/// Новая игра: сразу окно `new_game` (строка `helper.txt` для KDR), картинка `help_0`, обе галки как у оригинала — первая снята, вторая стоит; Enter закрывает, повторно окно не лезет.
#[test]
fn a_new_game_opens_the_new_game_hint_and_enter_closes_it_for_good() {
    let mut scene = new_game("h_house");
    frames(&mut scene, 3);
    let view = scene.helper_window_view().expect("окно подсказки открыто");
    assert_eq!(view.name, "new_game");
    assert_eq!(
        view.image.as_deref(),
        Some("Pictures/Interface/HelperScreen/Images/help_0.tga")
    );
    assert!(
        view.content.starts_with("Общее введение"),
        "{}",
        view.content
    );
    assert!(
        view.content.contains("Власть Закона"),
        "текст KDR, не доремастера: {}",
        view.content
    );
    assert!(!view.this_message, "первая галка при первом показе снята");
    assert!(view.helper, "вторая галка стоит");
    key(&mut scene, KeyCode::Enter);
    assert_eq!(window_name(&scene), None, "Enter закрыл окно");
    frames(&mut scene, 200);
    assert_ne!(
        window_name(&scene),
        Some("new_game"),
        "закрытое окно не возвращается"
    );
}

/// Пока окно открыто, оно ест ввод: клавиша мира не доходит, ОК закрывает отпусканием над той же кнопкой, а отпускание мимо — нет.
#[test]
fn the_window_eats_input_and_the_ok_button_closes_it_on_release_over_ok() {
    let mut scene = new_game("h_house");
    frames(&mut scene, 3);
    assert_eq!(window_name(&scene), Some("new_game"));
    // `J` под окном не открывает журнал (иначе за `new_game` пришёл бы `journal_menu`).
    key(&mut scene, KeyCode::KeyJ);
    frames(&mut scene, 3);
    assert_eq!(window_name(&scene), Some("new_game"));
    assert_eq!(scene.helper_queue_len(), 0, "журнал не открывался");
    // Нажали на ok, ушли и отпустили мимо: окно живо.
    let ok = scene.helper_widget_rect("ok", 800, 600).expect("ok");
    let (x, y) = ((ok[0] + ok[2]) / 2, (ok[1] + ok[3]) / 2);
    for (px, py) in [(x, y), (x + 200, y - 100)] {
        send(
            &mut scene,
            UiEvent::CursorPosition {
                physical: (f64::from(px), f64::from(py)),
            },
        );
        if (px, py) == (x, y) {
            send(
                &mut scene,
                UiEvent::MouseButton {
                    button: UiMouseButton::Left,
                    state: UiElementState::Pressed,
                },
            );
        }
    }
    send(
        &mut scene,
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state: UiElementState::Released,
        },
    );
    assert_eq!(
        window_name(&scene),
        Some("new_game"),
        "мимо ok не закрылось"
    );
    click(&mut scene, "ok");
    assert_eq!(window_name(&scene), None, "ok закрыл");
}

/// Галка «Показывать это сообщение» оставляет подсказку на будущее: событие «новая игра» повторилось — окно снова; без галки — тишина. Снятая «Показывать помощника» глушит все подсказки сразу.
#[test]
fn the_two_checkboxes_decide_what_comes_back() {
    let mut scene = new_game("h_house");
    frames(&mut scene, 3);
    click(&mut scene, "show_this_message");
    assert!(scene.helper_window_view().expect("окно").this_message);
    click(&mut scene, "ok");
    helper::event(&helper::HelperEvent::NewGame);
    frames(&mut scene, 3);
    let view = scene
        .helper_window_view()
        .expect("галка оставила подсказку");
    assert_eq!(view.name, "new_game");
    assert!(view.this_message, "галка запомнена");
    // Вторая галка: гасим помощника целиком.
    click(&mut scene, "show_helper");
    assert!(!scene.helper_window_view().expect("окно").helper);
    click(&mut scene, "ok");
    helper::event(&helper::HelperEvent::NewGame);
    helper::event(&helper::HelperEvent::NewQuest);
    frames(&mut scene, 5);
    assert_eq!(window_name(&scene), None, "помощник выключен");
}

/// Журнал по `J`: подсказка `journal_menu` один раз; F1 внутри журнала повторяет её, F1 на игровом экране молчит.
#[test]
fn opening_the_journal_shows_its_hint_and_f1_repeats_it_only_inside() {
    let mut scene = quiet_new_game("h_house");
    frames(&mut scene, 3);
    key(&mut scene, KeyCode::Enter); // закрыть `new_game`
    assert_eq!(window_name(&scene), None);
    key(&mut scene, KeyCode::KeyJ);
    frames(&mut scene, 3);
    assert_eq!(
        window_name(&scene),
        Some("journal_menu"),
        "журнал открыл свою подсказку"
    );
    key(&mut scene, KeyCode::Enter);
    frames(&mut scene, 20);
    assert_eq!(window_name(&scene), None, "без галки она не повторяется");
    key(&mut scene, KeyCode::F1);
    frames(&mut scene, 2);
    assert_eq!(
        window_name(&scene),
        Some("journal_menu"),
        "F1 в журнале повторяет подсказку"
    );
    key(&mut scene, KeyCode::Enter);
    // Выходим на игровой экран: F1 там молчит.
    key(&mut scene, KeyCode::Escape);
    frames(&mut scene, 3);
    key(&mut scene, KeyCode::F1);
    frames(&mut scene, 3);
    assert_eq!(
        window_name(&scene),
        None,
        "вне формы F1 ничего не повторяет"
    );
}

/// Состояние едет в сейве порта: снятый «Показывать помощника» и закрытая подсказка переживают снимок → JSON → загрузку на свежей сцене.
#[test]
fn the_hint_state_survives_a_save_and_an_old_save_without_it_loads() {
    let mut scene = new_game("h_house");
    frames(&mut scene, 3);
    click(&mut scene, "show_helper");
    click(&mut scene, "ok");
    let saved = scene.snapshot().expect("снимок");
    let piece = saved.helper.clone().expect("кусок помощника в снимке");
    assert!(!piece.global);
    let json = kdgame::logic::saves::to_json(&saved).expect("запись");
    let loaded = kdgame::logic::saves::from_bytes(&json).expect("чтение");
    // Свежая сцена, как после запуска игры: помощники построены заново и включены.
    let mut fresh = new_game("h_house");
    fresh.apply_loaded(&loaded);
    assert_eq!(helper::saved(), Some(piece));
    // Сейв без куска (до «Помощника»): подсказки строятся заново, общий байт сохраняется.
    let mut old = loaded.clone();
    old.helper = None;
    fresh.apply_loaded(&old);
    let rebuilt = helper::saved().expect("помощники есть");
    assert!(rebuilt.helpers.iter().all(|entry| entry.flags == 3));
}

/// Вход на `china_town` после новой игры: к окну `new_game` добавляется `china_town_load` (очередь по одному, второе после закрытия первого).
#[test]
fn entering_china_town_queues_its_hint_after_the_new_game_one() {
    let mut scene = new_game("china_town");
    frames(&mut scene, 3);
    assert_eq!(window_name(&scene), Some("new_game"));
    assert_eq!(scene.helper_queue_len(), 1, "china_town_load ждёт");
    key(&mut scene, KeyCode::Enter);
    frames(&mut scene, 2);
    assert_eq!(window_name(&scene), Some("china_town_load"));
}

/// С `kdrport_update/` из репозитория (картинки Помощника) окно открывается, и его картинка и кнопка ОК читаются через VFS; без этого каталога (все тесты выше) окно открывается без картинки, игра не падает.
#[test]
fn with_kdr_update_present_the_window_picture_resolves() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    helper::reset_for_tests();
    helper::force_for_tests(true);
    let update = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kdrport_update");
    let assets = Rc::new(Assets::with_update_dirs(base, "", &[update]));
    runtime::install(runtime::PolRuntime::load(&assets));
    let mut scene = GameScene::load(assets.clone(), "h_house").expect("уровень");
    scene.debug_set_frame_size(800, 600);
    frames(&mut scene, 3);
    let view = scene.helper_window_view().expect("окно");
    let image = view.image.expect("картинка названа");
    let bytes = assets
        .read_bytes(&image)
        .expect("картинка читается через VFS");
    assert!(bytes.len() > 18);
    assert!(assets
        .read_bytes("Pictures/Interface/HelperScreen/help_ok_n.tga")
        .is_some());
}
