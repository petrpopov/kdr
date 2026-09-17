//! TD-M04: «новая игра» сбрасывает живые состояния сценария БЕЗ перезапуска процесса.
//! Снято с 47A1F0(new) → 5C28F0/5C2970/5CAC80 (slot 6 persistent-объектов) → 5CBCF0
//! (дневник) → 5D06B0 (TaskDatabase) → 50E530(0) (кошелёк/отношения); НЕ запись запуска
//! оригинала. Аудит: docs/audit/2026-09-12-top-down-parity.md §8 TD-M04; KDR-147 волна 2.
//!
//! Контракт: нажатие `new` в GameMenu сбрасывает счётчики/квесты/одноразовые триггеры
//! кампании; обычный переход карты то же состояние НЕ трогает.

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::shell::{scenes::MenuScene, Assets};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, Scene, SceneCmd, SceneCtx, SceneNode, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{path::PathBuf, rc::Rc, time::Duration};

const PROBE: &str = "counter c; \
                     strigger t = on_talk(npc) : inc(c); \
                     quest q = task: talk(npc); end_task: talk(npc); holder: npc;.";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn assets() -> Rc<Assets> {
    Rc::new(Assets::new(game_dir()))
}

fn probe_runtime() -> PolRuntime {
    PolRuntime::from_sources(vec![("probe.act".to_owned(), PROBE.as_bytes().to_vec())])
}

/// Прокрутить разговор с `npc` через настоящий вход кампании и докрутить акт-очередь
/// до применения эффектов (как это делает кадр сцены).
fn talk_to_npc(assets: &Assets, scene: &mut GameScene) {
    runtime::with(assets, |campaign| {
        campaign.talk("npc", &mut |_item| false);
    });
    scene.debug_pump_campaign(std::time::Duration::from_millis(50));
}

fn cross_to_china_town(scene: &mut GameScene) {
    ScriptWorld::request_level(scene, "china_town");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..20 {
        if let SceneCmd::Switch(SceneNode::Gpu(_)) = scene.tick(Duration::from_millis(16), &mut ctx)
        {
            return;
        }
    }
    panic!("переход на china_town не завершился");
}

fn click(menu: &mut MenuScene, name: &str, ctx: &mut SceneCtx) -> SceneCmd {
    let (_, [l, t, r, b]) = menu
        .buttons()
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("кнопка {name} должна существовать"));
    menu.on_event(
        UiEvent::MouseMove {
            x: (l + r) / 2,
            y: (t + b) / 2,
        },
        ctx,
    );
    menu.on_event(UiEvent::MouseDown, ctx);
    menu.on_event(UiEvent::MouseUp, ctx)
}

#[test]
fn new_game_resets_live_campaign_state_without_a_process_restart() {
    let assets = assets();
    runtime::install(probe_runtime());
    let mut scene = GameScene::load(assets.clone(), "h_house").expect("реальный h_house");

    // Живое состояние: одноразовый триггер сработал, квест закрыт разговором.
    talk_to_npc(&assets, &mut scene);
    talk_to_npc(&assets, &mut scene);
    assert_eq!(
        runtime::peek(|campaign| campaign.counter("c")),
        Some(Some(1)),
        "одноразовый триггер сработал ровно один раз (предусловие)"
    );
    assert_eq!(
        runtime::peek(|campaign| campaign.registry().quest_state("q")),
        Some(Some(QuestState::Completed)),
        "квест закрыт разговором: task и end_task в одном разговоре (предусловие)"
    );

    // Переход карты состояние НЕ сбрасывает (⭐ T6/T7: кампания живёт через Incoming).
    cross_to_china_town(&mut scene);
    assert_eq!(
        runtime::peek(|campaign| campaign.counter("c")),
        Some(Some(1)),
        "переход карты — не новая игра: счётчик жив"
    );
    assert_eq!(
        runtime::peek(|campaign| campaign.registry().quest_state("q")),
        Some(Some(QuestState::Completed)),
        "и квест тоже"
    );

    // Новая игра из меню — сброс ЖИВЫХ состояний (5CAC80/5CBCF0/5D06B0/50E530).
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut menu = MenuScene::open(assets.clone(), "GameMenu", SystemConfig::default());
    let cmd = click(&mut menu, "new", &mut ctx);
    assert!(
        matches!(cmd, SceneCmd::Switch(_)),
        "new уходит на загрузку стартовой карты (предусловие)"
    );
    assert_eq!(
        runtime::peek(|campaign| campaign.counter("c")),
        None,
        "47A1F0(new): живые объекты сценария сброшены без перезапуска процесса"
    );
    assert_eq!(
        runtime::peek(|campaign| campaign.registry().quest_state("q")),
        None,
        "загруженная заново кампания — исходные квесты, а не прошлая сессия"
    );
}
