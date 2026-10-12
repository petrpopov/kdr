//! Переводчик 1.8 на настоящих данных (`/Volumes/T7/Games/ParadiseCracked_1.8.0`; нет каталога —
//! пропуск): перевод проходит, акты разбираются языком порта без отброшенных объявлений, ссылки
//! разрешаются (кроме заданий, которых нет в самих данных 1.8), ключи `say` есть в `locale.txt`,
//! имена людей — в `locale2.txt`. Числа не зашиты: всё сверяется с входными таблицами.
use kdgame::data::convert_pc18::{self, CONVERTED_DIR_NAME};
use kdgame::data::locale::Locale;
use kdgame::data::locale2::Locale2;
use kdgame::data::Assets;
use kdgame::logic::pol::registry::RefKind;
use kdgame::logic::pol::runtime::PolRuntime;
use std::path::{Path, PathBuf};

const PC18_DIR: &str = "/Volumes/T7/Games/ParadiseCracked_1.8.0";

fn install() -> Option<PathBuf> {
    let root = PathBuf::from(PC18_DIR);
    if root.is_dir() {
        Some(root)
    } else {
        eprintln!("нет {PC18_DIR} — пропуск");
        None
    }
}

/// `.act` слоя перевода + НАСТОЯЩИЙ ручной `pc18_scenes.act` (`kdrport_update/pc18/`, этап 7):
/// каждый класс, на который ссылаются триггеры запуска сцен, объявлен в нём проверкой и телом.
fn act_sources(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let acts = dir.join("Scripts/acts");
    let mut sources: Vec<(String, Vec<u8>)> = std::fs::read_dir(&acts)
        .expect("Scripts/acts перевода")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| crate::common::shipped_corpus::is_data_file(path, "act"))
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect();
    sources.sort();
    let sscenes = sources
        .iter()
        .find(|(name, _)| name == "pc18_sscenes.act")
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .expect("pc18_sscenes.act");
    let mut classes: Vec<String> = sscenes
        .split(": pc18_scene_")
        .skip(1)
        .filter_map(|tail| tail.split('.').next().map(str::to_owned))
        .collect();
    classes.sort();
    classes.dedup();
    let scenes = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../kdrport_update/pc18/Scripts/acts/pc18_scenes.act"),
    )
    .expect("ручной pc18_scenes.act");
    let text = String::from_utf8_lossy(&scenes).into_owned();
    for class in &classes {
        assert!(
            text.contains(&format!("condition pc18_guard_{class} ="))
                && text.contains(&format!("pc18_scene_{class} =")),
            "класс {class} не объявлен в pc18_scenes.act"
        );
    }
    sources.push(("pc18_scenes.act".to_owned(), scenes));
    sources.sort();
    sources
}

#[test]
fn the_real_tables_convert_parse_and_resolve() {
    let Some(root) = install() else { return };
    let assets = Assets::with_mod(root.clone(), "");
    let converted = assets.converted().expect("1.8 переводится");
    let dir = &converted.dir;
    assert!(dir.join(convert_pc18::STAMP_FILE).is_file());

    let runtime = PolRuntime::from_sources(act_sources(dir));
    assert_eq!(
        runtime.stats().declarations_skipped,
        0,
        "отброшенные объявления"
    );
    let registry = runtime.registry();
    let other: Vec<String> = registry
        .unresolved()
        .iter()
        .filter(|r| r.kind != RefKind::Quest)
        .map(|r| format!("{} -> {}", r.owner, r.name))
        .collect();
    assert!(other.is_empty(), "неразрешённые ссылки: {other:?}");
    // Ссылки на задания: неразрешённое допустимо, только если такого задания нет в данных 1.8.
    for missing in registry
        .unresolved()
        .iter()
        .filter(|r| r.kind == RefKind::Quest)
    {
        assert!(
            registry.quest_by_name(&missing.name).is_none(),
            "{} объявлено, но не разрешилось",
            missing.name
        );
        eprintln!(
            "задание {} (из {}) в данных 1.8 нет",
            missing.name, missing.owner
        );
    }

    // Каждая строка таблиц заданий с System Name даёт задание.
    let mut rows = 0;
    for file_no in 1..=4 {
        let bytes = assets
            .read_bytes(&format!("scripts/quests/quests_{file_no}.txt"))
            .expect("таблица заданий");
        let records = kdgame::data::table::split_records("q", &bytes).unwrap();
        let at = records[0].iter().position(|c| c == "System Name").unwrap();
        rows += records[1..]
            .iter()
            .filter(|r| r.get(at).is_some_and(|c| !c.trim().is_empty()))
            .count();
    }
    assert_eq!(registry.quest_count(), rows);

    // Ключи `say` — в переведённом `locale.txt` (через VFS — слой подключён).
    let locale = Locale::load(&assets).expect("locale.txt");
    for (name, bytes) in act_sources(dir) {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        for tail in text.split("say(").skip(1) {
            let args = tail.split(')').next().unwrap();
            if let Some((_, key)) = args.split_once(',') {
                assert!(locale.get(key.trim()).is_some(), "{name}: нет ключа {key}");
            }
        }
    }
    assert!(
        locale
            .get("start_game_start")
            .is_some_and(|p| !p.text.is_empty()),
        "реплика выдачи start_game"
    );

    // Имена людей 1.8 — из колонки `name` в `locale2.txt`.
    let overlay = Locale2::load(&assets).expect("locale2.txt");
    let people = assets.read_bytes("scripts/logic/people.txt").unwrap();
    let records = kdgame::data::table::split_records("people", &people).unwrap();
    let sys = records[0].iter().position(|c| c == "sys_name").unwrap();
    let name = records[0].iter().position(|c| c == "name").unwrap();
    for record in &records[1..] {
        let (Some(key), Some(text)) = (record.get(sys), record.get(name)) else {
            continue;
        };
        if key.trim().is_empty() || text.trim().is_empty() {
            continue;
        }
        assert_eq!(overlay.field("people", key.trim(), "name"), text, "{key}");
    }
}

/// Повторный старт с теми же данными не переводит заново: метка совпала.
#[test]
fn a_second_start_reuses_the_stamp() {
    let Some(root) = install() else { return };
    let first = Assets::with_mod(root.clone(), "");
    let second = Assets::with_mod(root.clone(), "");
    let (a, b) = (first.converted().unwrap(), second.converted().unwrap());
    assert_eq!(a.stamp, b.stamp);
    assert!(!b.fresh, "второй раз перевода нет");
    assert_eq!(a.dir, root.join(CONVERTED_DIR_NAME));
}

/// КДР и ВЗ переводчик не трогает.
#[test]
fn other_installs_have_no_converted_layer() {
    for dir in [
        "/Volumes/T7/Games/ParadiseCrackedRemaster",
        "/Volumes/T7/Games/PowerOfLawMissions",
    ] {
        let root = PathBuf::from(dir);
        if !root.is_dir() {
            continue;
        }
        let assets = Assets::with_mod(root.clone(), "");
        assert!(assets.converted().is_none(), "{dir}");
        assert!(!root.join(CONVERTED_DIR_NAME).exists(), "{dir}");
    }
}
