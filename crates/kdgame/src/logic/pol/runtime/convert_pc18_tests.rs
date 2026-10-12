//! Вывод переводчика 1.8 (`data::convert_pc18`) на выдержках разбирается языком актов порта: ни
//! одного отброшенного объявления, ссылки разрешаются, ключи `say` есть в `locale.txt`.

use super::PolRuntime;
use crate::data::convert_pc18::{convert, Output};
use crate::data::locale::Locale;
use crate::logic::pol::lex::keyword;
use crate::logic::pol::registry::RefKind;

/// `.act` вывода + заглушка ручного `pc18_scenes.act` (тела сцен пишет этап 7): по условию и
/// акту на каждый класс, на который ссылаются триггеры запуска.
pub(crate) fn sources_with_scene_stub(output: &Output) -> Vec<(String, Vec<u8>)> {
    let mut sources: Vec<(String, Vec<u8>)> = output
        .files
        .iter()
        .filter(|(path, _)| path.ends_with(".act"))
        .map(|(path, bytes)| (path.rsplit('/').next().unwrap().to_owned(), bytes.clone()))
        .collect();
    let sscenes = sources
        .iter()
        .find(|(name, _)| name == "pc18_sscenes.act")
        .map(|(_, bytes)| mll_core::text::decode_cp1251(bytes))
        .unwrap_or_default();
    let mut classes: Vec<&str> = sscenes
        .split(": pc18_scene_")
        .skip(1)
        .filter_map(|tail| tail.split('.').next())
        .collect();
    classes.sort_unstable();
    classes.dedup();
    let stub: String = classes
        .iter()
        .map(|class| {
            format!("condition pc18_guard_{class} = 1;\r\npc18_scene_{class} = wait(0);\r\n")
        })
        .collect();
    sources.push(("pc18_scenes.act".to_owned(), stub.into_bytes()));
    sources
}

/// Ключи `say(<кто>,<ключ>)` в тексте актов.
pub(crate) fn say_keys(output: &Output) -> Vec<String> {
    let mut keys = Vec::new();
    for (path, bytes) in &output.files {
        if !path.ends_with(".act") {
            continue;
        }
        let text = mll_core::text::decode_cp1251(bytes);
        for tail in text.split("say(").skip(1) {
            if let Some(args) = tail.split(')').next() {
                if let Some((_, key)) = args.split_once(',') {
                    keys.push(key.trim().to_owned());
                }
            }
        }
    }
    keys
}

pub(crate) fn locale_of(output: &Output) -> Locale {
    let bytes = &output
        .files
        .iter()
        .find(|(path, _)| path == "Scripts/pol/locale.txt")
        .expect("locale.txt")
        .1;
    Locale::parse("locale.txt", bytes).expect("locale.txt разбирается")
}

fn sample() -> Output {
    let files = crate::data::convert_pc18::tests::sample_inputs();
    let read = |path: &str| files.get(path).cloned();
    convert(&read)
}

#[test]
fn the_converted_acts_parse_without_a_skip_and_resolve() {
    let output = sample();
    let runtime = PolRuntime::from_sources(sources_with_scene_stub(&output));
    assert_eq!(runtime.stats().declarations_skipped, 0);
    let unresolved: Vec<String> = runtime
        .registry()
        .unresolved()
        .iter()
        .filter(|r| r.kind != RefKind::Quest)
        .map(|r| format!("{} {}", r.owner, r.name))
        .collect();
    assert!(unresolved.is_empty(), "{unresolved:?}");
    for quest in [
        "start_game",
        "mainline_00",
        "job_join",
        "samlee_03",
        "q_1_06_quest",
    ] {
        assert!(runtime.registry().quest_by_name(quest).is_some(), "{quest}");
    }
}

#[test]
fn every_say_key_is_in_the_converted_locale() {
    let output = sample();
    let locale = locale_of(&output);
    let keys = say_keys(&output);
    assert!(!keys.is_empty());
    for key in keys {
        assert!(locale.get(&key).is_some(), "нет ключа {key}");
        assert!(keyword(&key).is_none(), "{key} — ключевое слово");
    }
}
