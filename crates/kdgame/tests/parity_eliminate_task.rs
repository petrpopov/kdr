//! TD-Q05b+TD-F03: EliminateTask как событийный автомат. Снято с 62C070/62CBF0/
//! 62CC60/62CD50/62CEA0 и словаря TaskDatabase (спавн-3/деструкция-14/уровень);
//! НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-12-top-down-parity.md §4 TD-Q05, §8 TD-Q05a/TD-F03;
//! KDR-147 волна 3.
//!
//! Контракт: eliminate(группа, уровень) наблюдает живые тела группы на СВОЁМ
//! уровне; пока живы — notcompleted; последний убитый (1→0 из непустого) —
//! completed. Это блокер финала `we_wiiiiin` (context(final) &
//! completed(eliminate(s_service,final))).

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::quest::QuestState;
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

fn level(source: String) -> GameScene {
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "probe.act".to_owned(),
        source.into_bytes(),
    )]));
    GameScene::load(Rc::new(Assets::new(game_dir())), "h_house").expect("реальный h_house")
}

fn talk(scene: &mut GameScene, who: &str) {
    let assets = Assets::new(game_dir());
    runtime::with(&assets, |campaign| {
        campaign.talk(who, &mut |_item| false);
    });
    // Акт-очередь шагает кадрами кампании: нескольких прокачек хватает на inc.
    for _ in 0..10 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

fn settle(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..60 {
        scene.tick(Duration::from_millis(50), &mut ctx);
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

fn quest_state(name: &str) -> Option<QuestState> {
    runtime::peek(|campaign| campaign.registry().quest_state(name)).flatten()
}

fn counter(name: &str) -> Option<i32> {
    runtime::peek(|campaign| campaign.counter(name)).flatten()
}

/// Живые тела НЕигрока первой непустой группы карты — (имя, группа, номер).
fn squad_of_some_group(scene: &GameScene) -> (String, String, Vec<usize>) {
    let mut groups: Vec<(String, String, usize)> = scene
        .bodies()
        .filter(|(_, placement)| {
            !placement.subteam.trim().is_empty()
                && !placement.subteam.eq_ignore_ascii_case("none")
                && placement.team != kdgame::logic::squad::PLAYER_TEAM
                && !placement.is_gone()
        })
        .map(|(index, placement)| (placement.subteam.clone(), placement.sys_name.clone(), index))
        .collect();
    groups.sort();
    let (group, _, _) = groups.first().expect("на h_house есть группы").clone();
    let members: Vec<usize> = groups
        .iter()
        .filter(|(g, _, _)| *g == group)
        .map(|(_, _, index)| *index)
        .collect();
    (group.clone(), format!("{group}"), members)
}

#[test]
fn eliminate_condition_completes_when_the_last_group_member_dies() {
    let (group, _, members) = {
        // сцена нужна только чтобы узнать состав групп
        let probe = level("counter c;".to_owned());
        let (g, _, m) = squad_of_some_group(&probe);
        (g, String::new(), m)
    };
    let source = format!(
        "counter c; counter fired=0; strigger t = on_talk(bartolomiu) & completed(eliminate({group},h_house)) : inc(fired);"
    );
    let mut scene = level(source);
    assert!(!members.is_empty(), "группа {group} непуста (предусловие)");

    // Пока группа жива — условие ложно.
    talk(&mut scene, "bartolomiu");
    assert_eq!(counter("fired"), Some(0), "notcompleted: группа жива");

    // Убиваем ВСЮ группу настоящей смертью — 1→0 завершает eliminate.
    for index in members {
        scene.debug_kill_body(index, None);
        settle(&mut scene);
    }
    talk(&mut scene, "bartolomiu");
    assert_eq!(
        counter("fired"),
        Some(1),
        "completed(eliminate({group})): последний убитый замкнул задачу (62CC60)"
    );
}

#[test]
fn eliminate_quest_task_completes_on_wiping_the_group() {
    let (group, _name, members) = {
        let probe = level("counter c;".to_owned());
        squad_of_some_group(&probe)
    };
    let source = format!(
        "quest q = task: eliminate({group},h_house); end_task: talk(bartolomiu); holder: bartolomiu;."
    );
    let mut scene = level(source);
    assert_eq!(quest_state("q"), Some(QuestState::Started));

    for index in &members {
        scene.debug_kill_body(*index, None);
        settle(&mut scene);
    }
    assert_eq!(
        quest_state("q"),
        Some(QuestState::TaskDone),
        "зачистка группы завершает eliminate-задачу квеста"
    );
    // Хвост квеста (end_task) жив: разговор закрывает его окончательно.
    talk(&mut scene, "bartolomiu");
    assert_eq!(quest_state("q"), Some(QuestState::Completed));
}
