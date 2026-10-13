//! Ручной файл сцен доремастера 1.8 `kdrport_update/pc18/Scripts/acts/pc18_scenes.act` (этап 7
//! `multi-game.md`): разбирается без пропусков, собирается в реестр без висячих ссылок и объявляет
//! для каждого класса сцены `game.exe` (фабрика `sub_5B25E0`) проверку `pc18_guard_<класс>` и тело
//! `pc18_scene_<класс>` — имена, на которые ссылаются триггеры переводчика (`pc18_sscenes.act`).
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
fn the_pc18_scene_file_parses_without_a_skipped_declaration() {
    let script = parse(&scenes_file());
    assert!(script.skipped.is_empty(), "{:?}", script.skipped);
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
        parse(b"x = kdr_face(a,b) & kdr_place(a,54,34) & kdr_surround(a,b) & kdr_runto(a,b);");
    assert!(script.skipped.is_empty(), "{:?}", script.skipped);
    let text = format!("{script:?}");
    for verb in ["KdrFace", "KdrPlace", "KdrSurround", "KdrRunTo"] {
        assert!(text.contains(verb), "{verb} не разобран: {text}");
    }
    let plain = format!("{:?}", parse(b"x = face & place;"));
    assert!(
        !plain.contains("KdrFace") && !plain.contains("KdrPlace"),
        "без приставки — имена: {plain}"
    );
}
