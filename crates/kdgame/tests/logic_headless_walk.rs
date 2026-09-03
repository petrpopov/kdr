//! KDR-70: ходьба ЧЕЛОВЕКА в headless-прогоне через НАСТОЯЩИЙ путь игрока.
//!
//! Приёмка находки «мув человека замирает в headless»: тест загружает реальную
//! china_town, выделяет street_trader, закрывает стартовый диалог Esc-ом, наводит камеру
//! (Space) и делает Alt-клик по торговцу doshi тем же конвейером событий, что и живое
//! окно (`CursorPosition` → `Key Alt` → `MouseButton` через обработку `UiEvent` сцены), —
//! ровно то, что делает хост `kdr-harness`. Дальше сцена тикается фиксированными 16 мс
//! (как `Host::tick_frame`), и проверяется:
//!
//! 1. ходьба стартует (`walk_start` в трассе, `GameScene::is_moving`);
//! 2. мув ДВИГАЕТСЯ: живая поза мувера ([`GameScene::active_movement_transform`]) уходит
//!    от стартовой точки дальше чем на гекс, пока ходьба ещё не кончилась — это тот шов,
//!    которым рендер ставит ходока, и тот же ответ, что видит окно;
//! 3. ходьба ДОЕЗЖАЕТ: тело встаёт ровно в центр целевого гекса (маршрут 4938 → 4936,
//!    2 гекса до соседней свободной клетки doshi);
//! 4. ОД списаны по вступленным гексам (`current_mp` упал ровно на `2 * mp_per_hex`);
//! 5. трасса несёт `walk_end` того же актёра.
//!
//! CPU-only: `GameScene::load_node_debug` не трогает wgpu, ввод и тики — чистая логика.
//! Молча пропускается без корпуса (`KDR_GAME_DIR`/`KDR_MAPS`), как соседи по `tests/`.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{SceneCtx, SceneNode, UiElementState, UiEvent, UiMouseButton};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const TICK: Duration = Duration::from_millis(16);
/// Виртуальная поверхность кадра — та же, что у хоста harness.
const SURFACE: (u32, u32) = (1280, 720);

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn maps_dir() -> PathBuf {
    std::env::var_os("KDR_MAPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
}

fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {:?} but it does not look like a game install",
            base
        );
    }
    false
}

/// Один тик логики над узлом сцены — тот же вызов, что делает `Host::tick_frame`.
fn tick(node: &mut SceneNode, ctx: &mut SceneCtx) {
    let cmd = match node {
        SceneNode::Gpu(scene) => scene.tick(TICK, ctx),
        SceneNode::Canvas(scene) => scene.tick(TICK, ctx),
    };
    assert!(
        !matches!(cmd, skin_ui::scene::SceneCmd::Switch(_)),
        "смена сцены в тесте не моделируется — ход не должен уходить с уровня"
    );
}

fn send(node: &mut SceneNode, event: UiEvent, ctx: &mut SceneCtx) {
    let _ = match node {
        SceneNode::Gpu(scene) => scene.on_event(event, ctx),
        SceneNode::Canvas(scene) => scene.on_event(event, ctx),
    };
}

fn game_mut(node: &mut SceneNode) -> &mut GameScene {
    match node {
        SceneNode::Gpu(scene) => scene
            .as_any_mut()
            .downcast_mut::<GameScene>()
            .expect("game scene"),
        SceneNode::Canvas(_) => panic!("game scene expected"),
    }
}

/// Мировая точка → физические пиксели кадра, тот же анпроецирующий путь, что у
/// `Host::body_to_screen`.
fn project(game: &GameScene, position: [f32; 3]) -> (f64, f64) {
    let camera = game.camera();
    let aspect = SURFACE.0 as f32 / SURFACE.1 as f32;
    let clip = camera.view_projection_matrix(aspect)
        * glam::Vec4::new(position[0], position[1], position[2], 1.0);
    assert!(clip.w > 0.0, "точка за камерой — камера не сфокусировалась");
    let ndc = clip.truncate() / clip.w;
    let x = f64::from((ndc.x + 1.0) / 2.0) * f64::from(SURFACE.0);
    let y = f64::from((1.0 - ndc.y) / 2.0) * f64::from(SURFACE.1);
    (x, y)
}

fn key(node: &mut SceneNode, ctx: &mut SceneCtx, code: KeyCode) {
    for state in [UiElementState::Pressed, UiElementState::Released] {
        send(
            node,
            UiEvent::Key {
                code,
                state,
                repeat: false,
            },
            ctx,
        );
    }
}

#[test]
fn the_humans_trader_approach_walks_to_completion_through_the_real_click_path_headless() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    // Тот же посев, что у сценария harness: расстановка повторяется событие в событие.
    kdgame::logic::rng::pin_seed(Some(4242));
    // Снимок по умолчанию, а не пользовательский конфиг: `game.anispeed` = 1.5,
    // как на машине без сохранённых настроек. `-possess-any`, без `-sandbox`:
    // боевой режим живёт как в живой игре, ОД списываются.
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    let node = GameScene::load_node_debug(
        Rc::new(Assets::new(game_dir())),
        "china_town",
        &options,
        // Снимок по умолчанию, а не пользовательский конфиг: `game.anispeed` = 1.5,
        // как на машине без сохранённых настроек.
        &SystemConfig::default(),
    );
    let mut node = match node {
        scene @ SceneNode::Gpu(_) => scene,
        SceneNode::Canvas(_) => panic!("china_town must load as a Gpu scene"),
    };
    game_mut(&mut node).debug_set_frame_size(SURFACE.0, SURFACE.1);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };

    // Ходок и цель — те же тела, что в находке KDR-70: человек с civilian-скоростями и
    // торговец doshi.
    let (walker, target) = {
        let game = game_mut(&mut node);
        let walker = game
            .bodies()
            .find(|(_, placement)| placement.sys_name == "street_trader")
            .map(|(number, _)| number)
            .expect("china_town places street_trader");
        let target = game
            .bodies()
            .find(|(_, placement)| placement.sys_name == "doshi")
            .map(|(number, _)| number)
            .expect("china_town places doshi");
        (walker, target)
    };

    // Свободный гекс в двух шагах от doshi: телепорт делает маршрут детерминированной
    // длины 2 — та же геометрия, что у сценария
    // crates/harness/scenarios/walk_to_trader.kdr.
    assert!(
        game_mut(&mut node).debug_teleport_body(walker, 4938),
        "hex 4938 is a fixed free hex of china_town's grid"
    );
    assert!(
        game_mut(&mut node).debug_select(walker),
        "possess-any select of street_trader must succeed"
    );

    // Стартовый скриптовый диалог: ждём DialogScreen и закрываем Esc-ом — как
    // `wait screen DialogScreen` + `press Escape` сценария. Без этого клики мира мертвы.
    let dialog_seen = (0..600).any(|_| {
        tick(&mut node, &mut ctx);
        game_mut(&mut node).current_screen() == Some("DialogScreen")
    });
    assert!(dialog_seen, "china_town's opening dialog must come up");
    key(&mut node, &mut ctx, KeyCode::Escape);
    tick(&mut node, &mut ctx);
    assert_eq!(
        game_mut(&mut node).current_screen(),
        None,
        "Escape closes the dialog back to the plain HUD"
    );

    // Фокус камеры на ходоке (Space), как в сценарии; ждём перелёт (0.5 с Camera::MoveTo).
    key(&mut node, &mut ctx, KeyCode::Space);
    for _ in 0..60 {
        tick(&mut node, &mut ctx);
    }

    // Alt-клик по doshi: навести курсор, зажать Alt, нажать и отпустить кнопку, отпустить
    // Alt — тот же батч событий, что шлёт `Host::click_body(.., alt=true)`.
    let target_point = {
        let game = game_mut(&mut node);
        project(game, game.body(target).position)
    };
    send(
        &mut node,
        UiEvent::CursorPosition {
            physical: target_point,
        },
        &mut ctx,
    );
    send(
        &mut node,
        UiEvent::Key {
            code: KeyCode::AltLeft,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
    for state in [UiElementState::Pressed, UiElementState::Released] {
        send(
            &mut node,
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            },
            &mut ctx,
        );
    }
    send(
        &mut node,
        UiEvent::Key {
            code: KeyCode::AltLeft,
            state: UiElementState::Released,
            repeat: false,
        },
        &mut ctx,
    );
    tick(&mut node, &mut ctx);

    let game = game_mut(&mut node);
    assert!(
        game.is_moving(),
        "the Alt-click on doshi must start the approach walk"
    );
    let start_position = game.body(walker).position;
    let start_hex = game.body(walker).hex;
    assert_eq!(start_hex, 4938, "the walk starts from the teleported hex");
    let start_mp = game.body(walker).current_mp.expect("civilian carries MP");
    let mp_per_hex = game
        .body(walker)
        .movement
        .as_ref()
        .expect("street_trader has a movement snapshot")
        .mp_per_hex;

    // Тикаем до прибытия; попутно проверяем, что мув РЕАЛЬНО едет: живая поза мувера
    // (тот же шов, которым рендер ставит ходока) обязана уйти от старта дальше гекса.
    let mut farthest = 0.0f32;
    let mut arrived_ticks = None;
    for tick_number in 0..1200u32 {
        tick(&mut node, &mut ctx);
        let game = game_mut(&mut node);
        if !game.is_moving() {
            arrived_ticks = Some(tick_number);
            break;
        }
        if let Some((index, position, _facing)) = game.active_movement_transform() {
            assert_eq!(index, walker, "the one mover is the walker");
            let distance =
                glam::Vec3::from_array(position).distance(glam::Vec3::from_array(start_position));
            farthest = farthest.max(distance);
        }
    }
    let arrived_ticks = arrived_ticks.expect("the 2-hex approach must finish within 1200 ticks");
    assert!(
        farthest > 1.2,
        "the mover must leave its start hex by most of a hex step before arriving, \
         got {farthest:.3} world units"
    );

    // Прибытие: ровно в центр целевого гекса, маршрут 4938 -> 4936 (2 гекса).
    let game = game_mut(&mut node);
    let final_hex = game.body(walker).hex;
    assert_eq!(
        final_hex, 4936,
        "the approach route ends on doshi's neighbor"
    );
    let expected = game.debug_grid().expect("china_town has a grid").hexes[final_hex].center;
    let final_position = game.body(walker).position;
    let off_center =
        glam::Vec3::from_array(final_position).distance(glam::Vec3::from_array(expected));
    assert!(
        off_center < 1.0e-3,
        "the body must end EXACTLY on the final hex's own centre, off by {off_center}"
    );

    // ОД: в бою каждый вступленный гекс списывает цену (2 гекса маршрута).
    let final_mp = game
        .body(walker)
        .current_mp
        .expect("the balance survives the walk");
    assert_eq!(
        final_mp,
        start_mp - 2 * mp_per_hex,
        "two entered hexes must cost exactly 2 * mp_per_hex ({start_mp} -> {final_mp})"
    );

    // Трасса: walk_start и walk_end одного актёра.
    let trace = game.debug_drain_trace();
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "walk_start" && event.actor == Some(walker)),
        "walk_start of the walker must be in the trace: {trace:?}"
    );
    assert!(
        trace
            .iter()
            .any(|event| event.kind == "walk_end" && event.actor == Some(walker)),
        "walk_end of the walker must be in the trace: {trace:?}"
    );
    eprintln!(
        "KDR-70: the human approach walked 4938 -> 4936 in {arrived_ticks} headless ticks \
         ({:.2}s simulated), mp {start_mp} -> {final_mp}, mover travelled {farthest:.2}u",
        arrived_ticks as f32 * 0.016
    );
}
