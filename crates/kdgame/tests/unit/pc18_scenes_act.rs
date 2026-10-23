//! Ручной файл сцен доремастера 1.8 `kdrport_update/pc18/Scripts/acts/pc18_scenes.act` (этап 7
//! `multi-game.md`): разбирается без пропусков, собирается в реестр без висячих ссылок и объявляет
//! для каждого класса сцены `game.exe` (фабрика `sub_5B25E0`) проверку `pc18_guard_<класс>` и тело
//! `pc18_scene_<класс>` — имена, на которые ссылаются триггеры переводчика (`pc18_sscenes.act`).
use kdgame::logic::pol::ast::{ActExpr, ActVerbKind, Decl};
use kdgame::logic::pol::parse;
use kdgame::logic::pol::runtime::PolRuntime;
use std::path::PathBuf;

/// Классы сцен по фабрике `sub_5B25E0` — ровно те, что называют таблицы `sscenes/episode0..3.txt`
/// 1.8 (`Episode1::Scene2/3/5` в таблицах нет — мёртвый код, не переносятся).
const CLASSES: &[&str] = &[
    "e1_scene1",
    "e1_scene4",
    "e1_scene6",
    "e1_scene7",
    "e1_finalvideo",
    "e2_scene1",
    "e2_scene2",
    "e2_scene3",
    "e2_finalvideo",
    "e3_scene1",
    "e3_scene2",
    "e3_scene3",
    "e3_scene4",
    "e3_finalvideo",
    "e4_scene1",
];

fn scenes_file() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../kdrport_update/pc18/Scripts/acts/pc18_scenes.act");
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn every_scene_class_has_its_guard_and_its_act_and_nothing_dangles() {
    let runtime = PolRuntime::from_sources(vec![("pc18_scenes.act".to_owned(), scenes_file())]);
    let stats = runtime.stats();
    assert_eq!(stats.declarations_skipped, 0, "{stats:?}");
    assert_eq!(stats.unresolved, 0, "{:?}", runtime.registry().unresolved());
    assert_eq!(stats.duplicates, 0, "{stats:?}");
    for class in CLASSES {
        assert!(
            runtime
                .registry()
                .condition_by_name(&format!("pc18_guard_{class}"))
                .is_some(),
            "нет pc18_guard_{class}"
        );
        assert!(
            runtime
                .registry()
                .act_by_name(&format!("pc18_scene_{class}"))
                .is_some(),
            "нет pc18_scene_{class}"
        );
    }
}

/// Именованное условие с неизменным телом (`condition g = 1;`, `alive(x)`, `hero(x)`) истинно с
/// самого начала: его узел-алиас заведён раньше тела, и один проход начального счёта оставлял его
/// ложным навсегда — триггер `… & g` не срабатывал никогда (так молчали сцены 1.8).
#[test]
fn a_named_condition_with_a_constant_body_is_true_from_the_start() {
    let source = "condition g = 1;\r\n\
        condition h = alive(chill);\r\n\
        trigger t = g & h & on_talk(troy) : wait(0).\r\n";
    let mut runtime =
        PolRuntime::from_sources(vec![("a.act".to_owned(), source.as_bytes().to_vec())]);
    let g = runtime.registry().condition_by_name("g").unwrap();
    let h = runtime.registry().condition_by_name("h").unwrap();
    assert!(runtime.registry().cond_internal(g));
    assert!(runtime.registry().cond_internal(h));
    let mut carried = |_: &str| false;
    runtime.talk("troy", &mut carried);
    assert!(
        runtime.fired().iter().any(|name| name == "t"),
        "{:?}",
        runtime.fired()
    );
}

/// Глаголы порта для сцен 1.8 (`kdr_face`, `kdr_place`, `kdr_surround`, `kdr_runto`) разбираются
/// как глаголы; без приставки слово остаётся именем.
#[test]
fn the_port_scene_verbs_parse_as_verbs() {
    let script =
        parse(b"x = kdr_face(a,b) & kdr_place(a,54,34) & kdr_surround(a,b) & kdr_runto(a,b) & kdr_vanish(a,heroes);");
    assert!(script.skipped.is_empty(), "{:?}", script.skipped);
    assert_eq!(
        verbs_of(&script),
        [
            ActVerbKind::KdrFace,
            ActVerbKind::KdrPlace,
            ActVerbKind::KdrSurround,
            ActVerbKind::KdrRunTo,
            ActVerbKind::KdrVanish,
        ]
    );
    // Без приставки слово остаётся ссылкой на акт, а не глаголом.
    assert!(verbs_of(&parse(b"x = face & place;")).is_empty());
}

/// Глаголы именованных актов скрипта в порядке записи.
fn verbs_of(script: &kdgame::logic::pol::Script) -> Vec<ActVerbKind> {
    fn walk(expr: &ActExpr, out: &mut Vec<ActVerbKind>) {
        match expr {
            ActExpr::Parallel(left, right) | ActExpr::Sequential(left, right) => {
                walk(left, out);
                walk(right, out);
            }
            ActExpr::Verb(verb) => out.push(verb.kind),
            ActExpr::Ref(_) => {}
        }
    }
    let mut out = Vec::new();
    for decl in &script.decls {
        if let Decl::Act(def) = decl {
            walk(&def.action, &mut out);
        }
    }
    out
}

/// Строки `sscenes/episode0.txt` так, как их пишет переводчик (`convert_pc18/scenes.rs`): все
/// одноразовые; условие эпизода/фазы — заглушкой.
const E0_ROWS: &str = "condition pc18_e0_ph0123 = 1;\r\n\
    strigger pc18_ss_e0_0 = context(h_house) & on_talk(bartolomiu) & pc18_e0_ph0123 & pc18_guard_e1_scene1 : pc18_scene_e1_scene1.\r\n\
    strigger pc18_ss_e0_3 = on_dead(lor) & context(freezone) & pc18_e0_ph0123 & pc18_guard_e1_scene7 : pc18_scene_e1_scene7.\r\n\
    strigger pc18_ss_e0_4 = context(freezone) & pc18_e0_ph0123 & pc18_guard_e1_scene7 : pc18_scene_e1_scene7.\r\n";

fn e0_runtime() -> PolRuntime {
    PolRuntime::from_sources(vec![
        ("pc18_scenes.act".to_owned(), scenes_file()),
        ("pc18_sscenes.act".to_owned(), E0_ROWS.as_bytes().to_vec()),
    ])
}

fn settle(runtime: &mut PolRuntime) {
    let mut world = kdgame::logic::pol::world::NoWorld;
    for _ in 0..400 {
        runtime.tick(0.5, &mut world);
    }
}

fn times_fired(runtime: &PolRuntime, name: &str) -> usize {
    runtime
        .fired()
        .iter()
        .filter(|fired| fired.as_str() == name)
        .count()
}

/// Замечание владельца 5: смерть lor во freezone делает истинными ОБЕ строки сцены 7 (7a «смерть
/// lor», 7b «вход во freezone» — у порта состояние, а не событие загрузки) в одном кадре; сцена
/// обязана сыграть один раз (у game.exe строки приходят разными событиями).
#[test]
fn e1_scene7_plays_once_when_both_of_its_rows_fire_in_one_frame() {
    let mut runtime = e0_runtime();
    runtime.enter_level("freezone", 0, &["player".to_owned()]);
    settle(&mut runtime);
    assert_eq!(
        runtime.counter("pc18_e1_scene7_done"),
        Some(0),
        "lor жив — сцены нет"
    );
    runtime.body_died("lor", true, [0.0; 3]);
    settle(&mut runtime);
    let fired = runtime.fired().to_vec();
    assert_eq!(times_fired(&runtime, "pc18_e1_scene7_run"), 1, "{fired:?}");
    assert_eq!(runtime.counter("pc18_e1_scene7_done"), Some(1));
    // Повторный вход во freezone сцену не возвращает.
    runtime.enter_level("china_town", 0, &["player".to_owned()]);
    settle(&mut runtime);
    runtime.enter_level("freezone", 0, &["player".to_owned()]);
    settle(&mut runtime);
    let fired = runtime.fired().to_vec();
    assert_eq!(times_fired(&runtime, "pc18_e1_scene7_run"), 1, "{fired:?}");
}

/// Ролики `FinalVideo` и проводы эпизода переводчика ждут `episode(N)`. Эпизод кампании
/// приходит на вход в уровень (`enter_level_in_episode`); раньше его писали только сейв и импорт
/// `.sav`, и `episode(1)` в живой игре был ложен всегда — `e2_1.bik` не играл (замечание
/// владельца «ни один ролик не показался»).
#[test]
fn the_episode_one_finalvideo_row_fires_on_entering_lift_in_episode_one() {
    let rows = "strigger pc18_ss_e0_1 = context(lift) & episode(1) & pc18_guard_e1_finalvideo : pc18_scene_e1_finalvideo.\r\n";
    let mut runtime = PolRuntime::from_sources(vec![
        ("pc18_scenes.act".to_owned(), scenes_file()),
        ("pc18_sscenes.act".to_owned(), rows.as_bytes().to_vec()),
    ]);
    let party = ["player".to_owned()];
    runtime.enter_level_in_episode("lift", Some(0), 0, &party);
    settle(&mut runtime);
    assert_eq!(
        times_fired(&runtime, "pc18_ss_e0_1"),
        0,
        "эпизод 0 — ролика нет"
    );
    runtime.enter_level_in_episode("cityhall", Some(0), 0, &party);
    settle(&mut runtime);
    runtime.enter_level_in_episode("lift", Some(1), 0, &party);
    settle(&mut runtime);
    let fired = runtime.fired().to_vec();
    assert_eq!(times_fired(&runtime, "pc18_ss_e0_1"), 1, "{fired:?}");
    assert_eq!(runtime.registry().episode(), 1);
}

/// Замечание владельца 2: сцена `Episode1::Scene1` («разговор с bartolomiu») — только на первом
/// разговоре: сыгранная сцена вычёркивает строку таблицы (`sub_5B3990` → `sub_5B2410`).
#[test]
fn e1_scene1_plays_on_the_first_talk_only() {
    let mut runtime = e0_runtime();
    runtime.enter_level("h_house", 0, &["player".to_owned()]);
    settle(&mut runtime);
    let mut carried = |_: &str| false;
    runtime.talk("bartolomiu", &mut carried);
    settle(&mut runtime);
    let fired = runtime.fired().to_vec();
    assert_eq!(times_fired(&runtime, "pc18_e1_scene1_run"), 1, "{fired:?}");
    runtime.talk("bartolomiu", &mut carried);
    settle(&mut runtime);
    let fired = runtime.fired().to_vec();
    assert_eq!(times_fired(&runtime, "pc18_e1_scene1_run"), 1, "{fired:?}");
}
