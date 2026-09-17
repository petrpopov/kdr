//! TD-Q01: изоляция bring-задач — одна выдача предмета завершает ТОЛЬКО свой акт.
//! Снято с 629330 (обработчик меняет поля СВОЕГО this); НЕ запись запуска оригинала.
//! Аудит: docs/audit/2026-09-12-top-down-parity.md §4 TD-Q01 (воспроизведено в игре
//! 13.09: обе задачи Completed после одного изъятия); проба-источник:
//! docs/audit/probes/2026-09-13-bring-isolation.rs (перенесена дословно, KDR-147 волна 3).
//! Diagnostic probe of TD-Q01. Synthetic script on real h_house; NOT an original capture.
//! Helpers adapted from crates/kdgame/tests/logic_pol_bring.rs at 913cb62.
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    base.join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file()
}

/// Уровень `h_house` с подставленной кампанией и `-possess-any`. `None`, когда файлов игры нет.
fn level(source: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        panic!("required corpus unavailable");
    }
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "n5.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    let assets = Rc::new(Assets::new(base));
    let options = kdgame::level::scene::DebugOptions {
        possess_any: true,
        sandbox: true,
        ..kdgame::level::scene::DebugOptions::default()
    };
    GameScene::load_debug(
        assets,
        "h_house",
        &options,
        &kdgame::core::config::SystemConfig::default(),
    )
    .ok()
}

/// Тело с этим `sys_name` и ближайшее к нему тело игрока — пара «кто к кому идёт».
fn pair(scene: &GameScene, target_sys: &str) -> Option<(usize, usize)> {
    let target = scene
        .bodies()
        .find(|(_, body)| body.sys_name == target_sys)
        .map(|(number, _)| number)?;
    let target_hex = scene.body(target).hex;
    let walker = scene
        .bodies()
        .filter(|(index, body)| {
            *index != target
                && body.section == kdgame::logic::spawn::Section::People
                && !body.is_gone()
        })
        .min_by_key(|(_, body)| body.hex.abs_diff(target_hex))
        .map(|(index, _)| index)?;
    Some((walker, target))
}

/// Довести подход до конца, крутя И движение, И кампанию: вопрос выдачи поднимается кадрами.
fn walk_and_pump(scene: &mut GameScene) {
    for _ in 0..4000 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        if !scene.is_moving() {
            break;
        }
    }
    for _ in 0..20 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

/// Настоящий кадр уровня: очередь, применение эффектов, выдачи.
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

/// Нажать клавишу настоящим событием ввода.
fn press(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
}

fn quest_state(name: &str) -> Option<QuestState> {
    runtime::peek(|campaign| campaign.registry().quest_state(name)).flatten()
}

/// Сколько `name` в инвентарях отряда.
fn carried_count(scene: &GameScene, name: &str) -> usize {
    scene
        .bodies()
        .flat_map(|(_, body)| body.inventory.iter_items().map(|(_, thing)| thing))
        .filter(|thing| thing.sys_name() == Some(name))
        .count()
}

/// Закрыть случайную болтовню получателя, если та выпала: `rand()` общий с библиотекой
/// ([`GameScene::play_random_phrase`]'s own doc), поэтому реплика — жребий, а не данность.
fn dismiss_chatter(scene: &mut GameScene) {
    press(scene, KeyCode::Space);
    frames(scene, 2);
}

/// Один разговор с получателем: подход + прокачка.
fn talk_to(scene: &mut GameScene, target: usize) {
    assert!(scene.debug_use_body(target), "подход обязан начаться");
    walk_and_pump(scene);
}

#[test]
fn one_item_does_not_complete_two_bring_tasks() {
    let source = "counter bring_started=0; strigger hand_out = on_talk(bartolomiu) & bring_started=0 : inc(bring_started) & give(k52_normal); quest first = depends_on: bring_started=1; task: bring(k52_normal,bartolomiu); end_task: talk(bartolomiu); holder: bartolomiu;. quest second = depends_on: bring_started=1; task: bring(k52_normal,bartolomiu); end_task: talk(bartolomiu); holder: bartolomiu;.";
    let mut scene = level(source).expect("real level");
    let (walker, target) = pair(&scene, "bartolomiu").expect("real NPC");
    assert!(scene.debug_select(walker));
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert_eq!(
        carried_count(&scene, "k52"),
        1,
        "exactly one item before giving"
    );
    assert_eq!(quest_state("first"), Some(QuestState::Started));
    assert_eq!(quest_state("second"), Some(QuestState::Started));
    talk_to(&mut scene, target);
    dismiss_chatter(&mut scene);
    frames(&mut scene, 4);
    assert!(scene.debug_bring_question_pending(), "real give question");
    press(&mut scene, KeyCode::KeyY);
    frames(&mut scene, 8);
    let states = [quest_state("first"), quest_state("second")];
    eprintln!(
        "AUDIT_BRING states={states:?} items={} pending={}",
        carried_count(&scene, "k52"),
        scene.debug_bring_question_pending()
    );
    assert_eq!(carried_count(&scene, "k52"), 0);
    assert_eq!(
        states
            .iter()
            .filter(|s| **s == Some(QuestState::Started))
            .count(),
        1,
        "one of the two independent tasks must still need its own item"
    );
}
