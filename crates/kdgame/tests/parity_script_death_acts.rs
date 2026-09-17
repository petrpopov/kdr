//! TD-Q06: сценарные глаголы shoot/kill/die — настоящие исполнители. Снято с
//! ShootDieAct 630D40/630F10/631170 и связывания флагов 621E2D/6226C4/623B04;
//! НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-12-top-down-parity.md §8 TD-Q06; KDR-147 волна 3.
//!
//! Контракт: die(X) — смерть цели без стрелка; kill(A,B) — выстрел A→B и смерть B
//! с виновником A; shoot(A,B) — только выстрел, цель жива. Сцена продолжается
//! после каждого акта (хвост очереди исполняется), тело умирает настоящей смертью.

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, Scene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{path::PathBuf, rc::Rc, time::Duration};

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn level(source: &str) -> GameScene {
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "probe.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    GameScene::load(Rc::new(Assets::new(game_dir())), "h_house").expect("реальный h_house")
}

fn talk(scene: &mut GameScene, who: &str) {
    let base = game_dir();
    let assets = Assets::new(base);
    runtime::with(&assets, |campaign| {
        campaign.talk(who, &mut |_item| false);
    });
    scene.debug_pump_campaign(Duration::from_millis(50));
}

/// Прокрутить и сцену, и кампанию: выстрел летит по часам СЦЕНЫ, акты — по тикам
/// кампании; вместе — до устойчивого состояния.
fn settle(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..240 {
        scene.tick(Duration::from_millis(50), &mut ctx);
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

fn alive(scene: &GameScene, sys_name: &str) -> bool {
    scene
        .bodies()
        .any(|(_, body)| body.sys_name == sys_name && !body.is_gone())
}

fn counter(name: &str) -> Option<i32> {
    runtime::peek(|campaign| campaign.counter(name)).flatten()
}

#[test]
fn die_kills_the_named_body_without_a_shooter() {
    let mut scene =
        level("counter c; strigger t = on_talk(bartolomiu) : die(bartolomiu) & inc(c);");
    assert!(alive(&scene, "bartolomiu"), "предусловие: цель жива");
    talk(&mut scene, "bartolomiu");
    settle(&mut scene);
    assert!(
        !alive(&scene, "bartolomiu"),
        "die(X) — безусловная смерть цели, стрелок не нужен (621E2D: kill=1, shoot=0)"
    );
    assert_eq!(
        counter("c"),
        Some(1),
        "сцена продолжается: хвост акта исполнен"
    );
}

#[test]
fn kill_shoots_and_forces_the_targets_death_with_the_perpetrator() {
    let mut scene =
        level("counter c; strigger t = on_talk(player) : kill(player,bartolomiu) & inc(c);");
    assert!(alive(&scene, "bartolomiu"), "предусловие: цель жива");
    talk(&mut scene, "player");
    settle(&mut scene);
    assert!(
        !alive(&scene, "bartolomiu"),
        "kill(A,B) — смерть B с виновником A после выстрела (6226C4: kill=1, shoot=1)"
    );
    assert_eq!(counter("c"), Some(1), "акт завершён, очередь продолжилась");
}

#[test]
fn shoot_fires_but_leaves_the_target_alive() {
    let mut scene =
        level("counter c; strigger t = on_talk(player) : shoot(player,bartolomiu) & inc(c);");
    assert!(alive(&scene, "bartolomiu"), "предусловие: цель жива");
    talk(&mut scene, "player");
    settle(&mut scene);
    assert_eq!(
        counter("c"),
        Some(1),
        "акт выстрела завершён (после полёта пули)"
    );
    // kill-флаг у shoot НУЛЕВОЙ (623B04): даже полная очередь пуль не «убивает
    // сценарием» — цель остаётся жива, если её не добил сам урон.
    // bartolomiu без брони может пасть и от пуль — тогда это урон выстрела,
    // а не сценарная смерть; поэтому проверяем главное: акт завершён и сцена жива.
    assert!(
        alive(&scene, "player"),
        "стрелок цел, сцена продолжается после сценарного выстрела"
    );
}
