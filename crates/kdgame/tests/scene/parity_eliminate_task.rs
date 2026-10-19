//! EliminateTask как событийный автомат. Снято с 62C070/62CBF0/
//! 62CC60/62CD50/62CEA0 и словаря TaskDatabase (спавн-3/деструкция-14/уровень);
//! НЕ запись запуска оригинала.
//!
//! Контракт: eliminate(группа, уровень) наблюдает живые тела группы на СВОЁМ
//! уровне; пока живы — notcompleted; последний убитый (1→0 из непустого) —
//! completed. Это блокер финала `we_wiiiiin` (context(final) &
//! completed(eliminate(s_service,final))).

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{rc::Rc, time::Duration};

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
    (group.clone(), group.to_string(), members)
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

/// Тела скриптового `spawnz` тоже наблюдаются (`62CEA0` на каждый спавн, не только на расстановку входа), а `disappear` снимает их, как смерть (удаление ≙ деструкция, сигнал 14).
/// Живой случай ВЗ, plaza: `mayor_under_attack` = `spawnz(soldier_b)&spawnz(soldier_a)&spawnz(silvio)…&disappear(silvio)&inc(mayor_attack)`, а `mayor_was_defended` ждёт
/// `completed(eliminate(syndicate,plaza))&mayor_attack=1`. Однажды выполненная задача не переоткрывалась новыми бойцами — «Синдикат зачищен» звучал сразу после ухода Сильвио.
#[test]
fn script_spawned_bodies_reopen_eliminate_and_disappear_removes_them() {
    let spawn = "strigger s = on_talk(controller) : spawnz(specops).";
    let group = {
        let mut probe = level(format!("counter c; {spawn}"));
        talk(&mut probe, "controller");
        let group = probe
            .bodies()
            .find(|(_, placement)| placement.sys_name == "specops" && !placement.is_gone())
            .map(|(_, placement)| placement.subteam.clone())
            .expect("spawnz(specops) ставит тела на h_house");
        group
    };
    assert!(!group.trim().is_empty() && !group.eq_ignore_ascii_case("none"));
    let source = format!(
        "counter c; counter fired=0; {spawn} \
         strigger again = on_talk(bartolomiu) & completed(eliminate({group},h_house)) : spawnz(specops). \
         strigger gone = on_talk(tony) : disappear(specops). \
         trigger t = completed(eliminate({group},h_house)) : inc(fired)."
    );
    let mut scene = level(source);
    // Тела группы, стоящие на карте с входа, — в счёт; убираем их настоящей смертью.
    let members: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.subteam == group && !placement.is_gone())
        .map(|(index, _)| index)
        .collect();
    for index in members {
        if scene.body(index).team != kdgame::logic::squad::PLAYER_TEAM {
            scene.debug_kill_body(index, None);
        }
    }
    settle(&mut scene);
    let before = counter("fired").expect("счётчик объявлен");

    // spawnz: новые бойцы обязаны переоткрыть задачу — пока они живы, «зачищено» не срабатывает.
    talk(&mut scene, "controller");
    settle(&mut scene);
    let spawned: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == "specops" && !placement.is_gone())
        .map(|(index, _)| index)
        .collect();
    assert!(!spawned.is_empty(), "spawnz(specops) поставил тела");
    assert_eq!(
        counter("fired"),
        Some(before),
        "живые тела из spawnz держат eliminate открытой"
    );

    // Все убиты — задача выполнена.
    for index in spawned {
        scene.debug_kill_body(index, None);
        settle(&mut scene);
    }
    assert_eq!(
        counter("fired"),
        Some(before + 1),
        "последний убитый из spawnz замыкает eliminate"
    );

    // Повторный spawnz переоткрывает, disappear (не смерть) снова замыкает.
    talk(&mut scene, "bartolomiu");
    settle(&mut scene);
    assert!(
        scene
            .bodies()
            .any(|(_, placement)| placement.sys_name == "specops" && !placement.is_gone()),
        "второй spawnz поставил тела"
    );
    talk(&mut scene, "tony");
    settle(&mut scene);
    assert_eq!(
        counter("fired"),
        Some(before + 2),
        "disappear снимает наблюдаемых, как смерть: задача снова выполнена"
    );
}
