//! YOLO «статистика игры» на НАСТОЯЩЕЙ карте (`h_sandbox`: `player` стороны игрока и `controller`
//! стороны enemy): убийство отрядом попадает в счёт партии, смерть без убийцы — нет; счёт едет в
//! сейве порта, сейв без куска даёт нули; клавиша F12 при включённой галке показывает блок справа.
//! Числа не зашиты: подкоманда и имя жертвы берутся с самой карты.

use crate::common::game_dir;
use kdgame::core::config::YOLO_GAME_STATS_KEY;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::game_stats;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use winit::keyboard::KeyCode;

/// `h_sandbox` есть не в каждой версии данных (в 2.05 карты нет) — тогда тест пропускается.
fn h_sandbox() -> Option<GameScene> {
    kdgame::logic::campaign::reset();
    kdgame::logic::pol::runtime::reset();
    kdgame::logic::squad::roster::reset();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "h_sandbox").ok()?;
    scene.debug_set_frame_size(1280, 720);
    Some(scene)
}

fn first_of_team(scene: &GameScene, team: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.team == team)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на h_sandbox нет тела стороны {team}"))
}

fn press(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for state in [UiElementState::Pressed, UiElementState::Released] {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.on_event(
            UiEvent::Key {
                code,
                state,
                repeat: false,
            },
            &mut ctx,
        );
    }
}

#[test]
fn a_squad_kill_is_counted_saved_and_shown() {
    let Some(mut scene) = h_sandbox() else {
        eprintln!("skip: в этих данных нет карты h_sandbox");
        return;
    };
    // Новая игра (вход без `Incoming`) обнулила счёт.
    assert_eq!(game_stats::snapshot(), game_stats::GameStats::default());

    let killer = first_of_team(&scene, "player");
    let victim = first_of_team(&scene, "enemy");
    let (subteam, sys_name) = scene
        .bodies()
        .find(|(number, _)| *number == victim)
        .map(|(_, placement)| (placement.subteam.clone(), placement.sys_name.clone()))
        .expect("жертва на карте");
    assert!(!subteam.is_empty(), "у врага h_sandbox есть подкоманда");

    scene.debug_kill_body(victim, Some(killer));
    let stats = game_stats::snapshot();
    assert_eq!(stats.kills, 1);
    assert_eq!(stats.value(&format!("faction:{subteam}")), Some(1));
    assert_eq!(stats.value(&format!("who:{sys_name}")), Some(1));
    assert_eq!(stats.humans, 1);

    // Смерть без убийцы (скриптовый `die`) и смерть своего — не в счёт.
    let civilian = scene
        .bodies()
        .find(|(_, placement)| placement.team == "civilian")
        .map(|(number, _)| number);
    if let Some(civilian) = civilian {
        scene.debug_kill_body(civilian, None);
    }
    assert_eq!(
        game_stats::snapshot().kills,
        1,
        "смерть без убийцы не считается"
    );

    // Сейв порта несёт счёт; JSON туда и обратно; применение ставит его на место.
    let data = scene.snapshot().expect("сейв снимается");
    assert_eq!(data.game_stats.as_ref(), Some(&stats));
    let json = serde_json::to_string(&data).expect("сейв пишется");
    let mut back: kdgame::logic::saves::SaveData =
        serde_json::from_str(&json).expect("сейв читается");
    assert_eq!(back.game_stats.as_ref(), Some(&stats));
    game_stats::reset_for_new_game();
    kdgame::logic::saves::apply(&back, &Assets::new(game_dir())).expect("сейв применяется");
    assert_eq!(game_stats::snapshot(), stats, "счёт восстановлен из сейва");
    // Старый сейв порта (куска нет) — нули, а не счёт прежней партии.
    back.game_stats = None;
    let old_json = serde_json::to_string(&back).expect("сейв пишется");
    assert!(!old_json.contains("game_stats"), "пустой кусок не пишется");
    let old: kdgame::logic::saves::SaveData = serde_json::from_str(&old_json).expect("читается");
    kdgame::logic::saves::apply(&old, &Assets::new(game_dir())).expect("сейв применяется");
    assert_eq!(game_stats::snapshot(), game_stats::GameStats::default());
    kdgame::logic::saves::apply(&data, &Assets::new(game_dir())).expect("сейв применяется");

    // Блок справа: без галки клавиша мертва, с галкой F12 показывает счёт.
    kdgame::core::yolo::set_thread_flag(YOLO_GAME_STATS_KEY, Some(false));
    press(&mut scene, KeyCode::KeyP);
    assert!(scene.debug_stats_overlay_lines().is_empty());
    kdgame::core::yolo::set_thread_flag(YOLO_GAME_STATS_KEY, Some(true));
    press(&mut scene, KeyCode::KeyP);
    let lines = scene.debug_stats_overlay_lines();
    assert!(
        lines.iter().any(|line| line == "Убито отрядом: 1"),
        "{lines:?}"
    );
    press(&mut scene, KeyCode::KeyP);
    assert!(
        scene.debug_stats_overlay_lines().is_empty(),
        "вторая F12 прячет блок"
    );
    kdgame::core::yolo::set_thread_flag(YOLO_GAME_STATS_KEY, None);
    game_stats::reset_for_new_game();
}
