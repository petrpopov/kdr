//! Кого можно взять в команду — чистая функция сейва. Фикстура `fixtures/saves/early_roster_without_jerom.json`
//! — сейв владельца (save4, 16.10, `china_town`): шапка, кампания, скрипты и список допущенных из
//! сейва как есть. Квесты `jerom_join` и `add_jerom` в нём закрыты, а список, записанный ранней
//! сборкой, Джерома не несёт: на `redhot` Джером только болтал (`jerom_talk`).

use crate::common::game_dir;
use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::saves::{self, SaveData};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

fn fixture() -> SaveData {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/saves/early_roster_without_jerom.json");
    saves::load_from_file(path).expect("фикстура читается")
}

fn fresh_process() {
    kdgame::logic::pol::runtime::reset();
    kdgame::logic::campaign::reset();
    kdgame::logic::kills::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
    kdgame::logic::destroyed_memory::reset_for_tests();
    kdgame::logic::hero_records::reset();
    kdgame::logic::squad::roster::reset();
}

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

fn redhot(assets: &Rc<Assets>) -> GameScene {
    let options = DebugOptions {
        possess_any: true,
        sandbox: true,
        ..DebugOptions::default()
    };
    GameScene::load_debug(
        Rc::clone(assets),
        "redhot",
        &options,
        &SystemConfig::default(),
    )
    .expect("redhot грузится")
}

/// Подвести бойца отряда к Джерому, заговорить и отвечать «нет» на вопрос о вербовке. Отвечает,
/// что было показано: `recruit` — вопрос «Взять %s в команду?», `say` — реплика.
fn talk_to_jerom(scene: &mut GameScene) -> Vec<String> {
    let jerom = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "jerom")
        .map(|(number, _)| number)
        .expect("Джером на redhot");
    let walker = scene
        .bodies()
        .find(|(number, body)| {
            *number != jerom
                && body.section == kdgame::logic::spawn::Section::People
                && body.movement.is_some()
                && body.team == "player"
        })
        .or_else(|| {
            scene.bodies().find(|(number, body)| {
                *number != jerom
                    && body.section == kdgame::logic::spawn::Section::People
                    && body.movement.is_some()
            })
        })
        .map(|(number, _)| number)
        .expect("есть кому идти");
    assert!(scene.debug_select(walker));
    assert!(scene.debug_teleport_body_beside(walker, jerom));
    // Сцены входа на карту полной кампании должны отыграть: пока очередь актов не пуста, разговор
    // молчит целиком (`sub_5D04B0`), и проверять было бы нечего.
    for _ in 0..4000 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        if scene.debug_say_line().is_some() {
            press(scene, KeyCode::Space);
        } else if scene.debug_recruit_question().is_some() {
            press(scene, KeyCode::KeyN);
        } else if !scene.script_leads_the_game() && !scene.is_moving() {
            break;
        }
    }
    assert!(
        !scene.script_leads_the_game(),
        "сцены входа на redhot не отыграли"
    );
    let mut seen = Vec::new();
    assert!(scene.debug_use_body(jerom), "подход к Джерому начался");
    for _ in 0..4000 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        if let Some(who) = scene.debug_recruit_question() {
            seen.push(format!("recruit:{who}"));
            press(scene, KeyCode::KeyN);
            continue;
        }
        if let Some(line) = scene.debug_say_line() {
            seen.push(format!("say:{line}"));
            press(scene, KeyCode::Space);
            continue;
        }
        if !scene.script_leads_the_game() && !scene.is_moving() {
            break;
        }
    }
    seen
}

/// Сейв владельца: после загрузки Джером допущен, на `redhot` разговор с ним предлагает взять его в
/// команду, и так же — после второго захода на карту.
#[test]
fn the_owners_early_save_offers_jerome_on_redhot_and_keeps_offering_after_reentry() {
    let base = game_dir();
    if !base.exists() {
        eprintln!("skip: нет каталога игры");
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let save = fixture();
    // Предусловие: это именно сейв ранней сборки, и записанный список Джерома не несёт — загрузка
    // «как записано» дала бы только болтовню.
    assert_eq!(save.hero_roster_rev, None);
    assert!(save
        .hero_roster
        .as_ref()
        .is_some_and(|roster| roster.iter().all(|(name, _)| name != "jerom")));

    fresh_process();
    // Прошлая партия этого же запуска набрала своих — в загруженный сейв это не протекает.
    kdgame::logic::squad::roster::with(|roster| {
        roster.allow("big_bob");
    });
    saves::apply(&save, &assets).expect("сейв ложится на кампанию");
    assert_eq!(
        kdgame::logic::pol::runtime::peek(|runtime| runtime.registry().quest_state("add_jerom"))
            .flatten(),
        Some(QuestState::Completed)
    );
    let admitted = |name: &str| kdgame::logic::squad::roster::peek(|roster| roster.allows(name));
    assert!(admitted("jerom"), "закрытый add_jerom допускает Джерома");
    assert!(!admitted("big_bob"), "из прошлой партии ничего не осталось");
    let roster_after_load = kdgame::logic::squad::roster::peek(|roster| roster.saved());

    let mut scene = redhot(&assets);
    let first = talk_to_jerom(&mut scene);
    assert!(
        first.iter().any(|seen| seen == "recruit:jerom"),
        "Джером обязан предложить себя в команду: {first:?}"
    );

    // Уйти с карты и вернуться: список от этого не меняется, предложение повторяется.
    drop(scene);
    let mut again = redhot(&assets);
    assert_eq!(
        kdgame::logic::squad::roster::peek(|roster| roster.saved()),
        roster_after_load,
        "вход на карту список не трогает"
    );
    let second = talk_to_jerom(&mut again);
    assert!(
        second.iter().any(|seen| seen == "recruit:jerom"),
        "после повторного захода предложение то же: {second:?}"
    );
    fresh_process();
}

/// Новая игра (вход на карту без `Incoming`) начинается без записей героев прошлой партии. {ДИЗ}
/// разбор игры `sub_510110` чистит хранилище (`sub_57C460` → `sub_57C070`); его зовёт конструктор
/// главного меню `sub_477860` (`0x4778C2 call 0x510110`; внутри `0x510243 call 0x57C460`), через которое идёт любая новая игра.
#[test]
fn a_new_game_starts_without_the_hero_records_of_the_previous_one() {
    let base = game_dir();
    if !base.exists() {
        eprintln!("skip: нет каталога игры");
        return;
    }
    fresh_process();
    let assets = Rc::new(Assets::new(base));
    // Прошлая партия оставила запись ушедшего героя.
    kdgame::logic::hero_records::replace_all(&[(
        "job".to_owned(),
        kdgame::logic::hero_records::HeroRecord {
            implants: Vec::new(),
            items: Vec::new(),
            levelup: Default::default(),
            health_max: None,
            experience: None,
            rank: Some(4),
        },
    )]);
    let _scene = GameScene::load(Rc::clone(&assets), "h_house").expect("h_house грузится");
    assert!(
        kdgame::logic::hero_records::all().is_empty(),
        "новая игра унаследовала записи: {:?}",
        kdgame::logic::hero_records::all()
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    );
    fresh_process();
}
