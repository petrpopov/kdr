//! Тесты редактора сейвов: чтение, правка, запись и обратное чтение теми же загрузчиками, что у игры.
//! Основа — маленький сейв `tests/fixtures/save_small.json` (срез настоящего сейва порта: два бойца
//! отряда, три записи героев); настоящие сейвы владельца из `<KDR_GAME_DIR>/saves` проходят те же
//! проверки, если каталог есть.
use super::sections::{self, Section};
use super::{backup_path, check, hints, items, list_saves, SaveDoc};
use kdgame::logic::saves;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FIXTURE: &str = include_str!("../../tests/fixtures/save_small.json");

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kdr-save-editor-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("saves")).unwrap();
    dir
}

fn fixture_in(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join("saves").join(name);
    std::fs::write(&path, FIXTURE).unwrap();
    path
}

fn fixture_root() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}

fn real_saves() -> Vec<PathBuf> {
    // Не задан `KDR_GAME_DIR` — пустой путь: сейвов в нём нет, проверка на них пропускается.
    let root = kdr_test_paths::var(kdr_test_paths::GAME_DIR).unwrap_or_default();
    list_saves(&root)
}

#[test]
fn the_fixture_is_a_save_the_game_reads() {
    let data = check(&fixture_root(), Path::new("")).expect("игра читает срез");
    assert_eq!(data["squad"]["members"].as_array().unwrap().len(), 2);
    assert_eq!(data["hero_records"].as_array().unwrap().len(), 3);
}

#[test]
fn listing_shows_json_saves_only() {
    let dir = scratch("list");
    fixture_in(&dir, "save1.json");
    fixture_in(&dir, "save0.json");
    std::fs::write(dir.join("saves/save0.json.bak"), "x").unwrap();
    std::fs::write(dir.join("saves/save2.sav"), "x").unwrap();
    std::fs::write(dir.join("saves/._save0.json"), "x").unwrap();
    let names: Vec<String> = list_saves(&dir)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["save0.json", "save1.json"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// Правки четырёх секций доходят до сейва и читаются игрой: характеристики сверх обычных пределов,
/// выходы, предметы, деньги.
#[test]
fn edits_survive_write_and_are_read_back_by_the_games_loader() {
    let dir = scratch("edit");
    let path = fixture_in(&dir, "save0.json");
    let original_bytes = std::fs::read(&path).unwrap();
    let before = saves::load_from_file(&path).unwrap();
    let mut doc = SaveDoc::open(&path).unwrap();
    assert!(!doc.dirty());

    let mut view = sections::extract(Section::Characters, &doc.root);
    view["squad"][0]["placement"]["strength"] = json!(999);
    view["squad"][0]["placement"]["levelup"][4] = json!(120);
    view["squad"][0]["placement"]["health"]["max"] = json!(500);
    view["squad"][0]["placement"]["health"]["current"] = json!(500);
    view["squad"][0]["placement"]["experience"]["level"] = json!(9);
    view["squad"][0]["placement"]["current_mp"] = json!(200);
    view["hero_records"][0]["health_max"] = json!(77);
    sections::apply(Section::Characters, &mut doc.root, &view).unwrap();

    let mut view = sections::extract(Section::Locations, &doc.root);
    view["campaign"]["exits"][3] = json!("sewer");
    view["campaign"]["blocked"] = json!(["cityhall"]);
    view["levels_visited"]["visited"] = json!(["h_house", "sewer"]);
    sections::apply(Section::Locations, &mut doc.root, &view).unwrap();

    let mut view = sections::extract(Section::Money, &doc.root);
    view["purse"]["amount"] = json!(999_999);
    sections::apply(Section::Money, &mut doc.root, &view).unwrap();

    let mut view = sections::extract(Section::Items, &doc.root);
    let slots = view["squad"][0]["slots"].as_array_mut().unwrap();
    let cell = items::add_to_slots(
        slots,
        items::Group::Backpack,
        items::make_item(
            items::Table::Ammunition,
            &items::Entry {
                name: "standart_police_shell".into(),
                title: String::new(),
                kind: String::new(),
                status: String::new(),
                charge: None,
            },
            77,
        ),
    )
    .unwrap();
    let records = view["hero_records"][0]["items"].as_array_mut().unwrap();
    items::add_to_record(
        records,
        items::Group::Backpack,
        items::money_item(4242),
        false,
    )
    .unwrap();
    sections::apply(Section::Items, &mut doc.root, &view).unwrap();
    assert!(doc.dirty());

    let report = doc.save().expect("запись");
    assert!(!doc.dirty());
    assert_eq!(report.backup, backup_path(&path));
    assert_eq!(std::fs::read(&report.backup).unwrap(), original_bytes);

    let after = saves::load_from_file(&path).expect("игра читает записанное");
    assert_eq!(after.purse.unwrap().amount, 999_999);
    let campaign = after.campaign.unwrap();
    assert_eq!(campaign.exits[3], "sewer");
    assert_eq!(campaign.blocked, ["cityhall"]);
    assert_eq!(after.levels_visited.unwrap().visited, ["h_house", "sewer"]);
    let body_number = after.squad.as_ref().unwrap().members[0].body.unwrap();
    let body = after
        .entities
        .as_ref()
        .unwrap()
        .iter()
        .find(|body| body.number == body_number)
        .unwrap();
    assert_eq!(body.placement.strength, Some(999));
    assert_eq!(body.placement.levelup[4], 120);
    assert_eq!(body.placement.health.unwrap().max, 500);
    assert_eq!(body.placement.experience.unwrap().level, 9);
    assert_eq!(body.placement.current_mp, Some(200));
    assert!(body.placement.inventory.slot(cell).is_some());
    let records = after.hero_records.unwrap();
    assert_eq!(records[0].1.health_max, Some(77));
    assert!(matches!(
        records[0].1.items.last().unwrap().1,
        kdgame::logic::carried::Carried::Money(Some(4242))
    ));
    assert_eq!(
        records[0].1.items.len(),
        before.hero_records.as_ref().unwrap()[0].1.items.len() + 1
    );
    // Остальное не тронуто: тела других бойцов и записи героев совпадают с прежними.
    assert_eq!(records[1], before.hero_records.as_ref().unwrap()[1]);
    assert_eq!(after.header.level, before.header.level);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn saving_without_changes_gives_the_same_model() {
    let dir = scratch("noop");
    let path = fixture_in(&dir, "save0.json");
    let before = saves::load_from_file(&path).unwrap();
    let mut doc = SaveDoc::open(&path).unwrap();
    doc.save().unwrap();
    let after = saves::load_from_file(&path).unwrap();
    assert_eq!(
        saves::to_json(&before).unwrap(),
        saves::to_json(&after).unwrap()
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// Негодное не пишется, файл на диске остаётся прежним, копия не создаётся.
#[test]
fn what_the_game_would_refuse_or_drop_is_not_written() {
    let dir = scratch("refuse");
    let path = fixture_in(&dir, "save0.json");
    let original = std::fs::read(&path).unwrap();
    let broken: [fn(&mut Value); 4] = [
        |root| root["purse"]["amount"] = json!("много"),
        |root| root["header"]["format_version"] = json!(10),
        |root| root["header"]["lost_key"] = json!(1),
        |root| root["campaign"]["exits"] = json!("sewer"),
    ];
    for (index, edit) in broken.iter().enumerate() {
        let mut doc = SaveDoc::open(&path).unwrap();
        edit(&mut doc.root);
        assert!(doc.save().is_err(), "правка {index} должна быть отвергнута");
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert!(!backup_path(&path).exists());
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_is_not_a_port_save_does_not_open() {
    let dir = scratch("alien");
    let path = dir.join("saves").join("x.json");
    std::fs::write(&path, "{ not json").unwrap();
    assert!(SaveDoc::open(&path).unwrap_err().contains("JSON"));
    std::fs::write(&path, r#"{"header": {"format": "other"}}"#).unwrap();
    assert!(SaveDoc::open(&path).is_err());
    assert!(SaveDoc::open(&dir.join("saves").join("none.json")).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn revert_returns_the_tree_to_the_file() {
    let dir = scratch("revert");
    let path = fixture_in(&dir, "save0.json");
    let mut doc = SaveDoc::open(&path).unwrap();
    doc.root["purse"]["amount"] = json!(1);
    assert!(doc.dirty());
    doc.revert();
    assert!(!doc.dirty());
    let _ = std::fs::remove_dir_all(dir);
}

/// У каждого места каждой секции есть подсказка (кроме «сырого JSON», где описаны только верхние ключи).
#[test]
fn every_field_of_every_form_section_has_a_hint() {
    fn walk(value: &Value, pointer: &str, missing: &mut Vec<String>) {
        match value {
            Value::Object(map) if !map.is_empty() => {
                for (key, inner) in map {
                    walk(inner, &format!("{pointer}/{key}"), missing);
                }
            }
            Value::Array(list) if !list.is_empty() => {
                for (index, inner) in list.iter().enumerate() {
                    walk(inner, &format!("{pointer}/{index}"), missing);
                }
            }
            _ => {
                if hints::describe(pointer).is_none() {
                    missing.push(hints::normalize(pointer));
                }
            }
        }
    }
    let mut roots = vec![fixture_root()];
    for path in real_saves().into_iter().take(3) {
        if let Ok(doc) = SaveDoc::open(&path) {
            roots.push(doc.root);
        }
    }
    for root in roots {
        for section in [
            Section::Characters,
            Section::Locations,
            Section::Items,
            Section::Money,
        ] {
            let mut missing = Vec::new();
            walk(&sections::extract(section, &root), "", &mut missing);
            missing.sort();
            missing.dedup();
            assert!(
                missing.is_empty(),
                "{}: нет подсказок: {missing:?}",
                section.title()
            );
        }
    }
}

/// Настоящие сейвы владельца: каждый открывается, правится во всех секциях, пишется на копию и
/// читается обратно; сам каталог игры не трогается.
#[test]
fn every_real_save_of_the_owner_survives_an_edit_round_trip() {
    let files = real_saves();
    if files.is_empty() {
        eprintln!("настоящих сейвов (<KDR_GAME_DIR>/saves/*.json) нет — проверка на них пропущена");
        return;
    }
    let dir = scratch("real");
    for source in files {
        let name = source.file_name().unwrap().to_string_lossy().into_owned();
        let path = dir.join("saves").join(&name);
        std::fs::copy(&source, &path).unwrap();
        let mut doc =
            SaveDoc::open(&path).unwrap_or_else(|error| panic!("{name}: не открывается: {error}"));
        let before = saves::load_from_file(&path).unwrap();

        let mut view = sections::extract(Section::Characters, &doc.root);
        if view.pointer("/squad/0/placement/strength").is_some() {
            view["squad"][0]["placement"]["strength"] = json!(999);
        }
        sections::apply(Section::Characters, &mut doc.root, &view).unwrap();
        let mut view = sections::extract(Section::Money, &doc.root);
        if view.pointer("/purse/amount").is_some() {
            view["purse"]["amount"] = json!(123_456);
        }
        sections::apply(Section::Money, &mut doc.root, &view).unwrap();
        let mut view = sections::extract(Section::Locations, &doc.root);
        if view.pointer("/campaign/exits/7").is_some() {
            view["campaign"]["exits"][7] = json!("sewer");
        }
        sections::apply(Section::Locations, &mut doc.root, &view).unwrap();
        // Предметы и сырой JSON: без правок слов принимаются как есть.
        let view = sections::extract(Section::Items, &doc.root);
        assert_eq!(
            sections::apply(Section::Items, &mut doc.root, &view),
            Ok(0),
            "{name}"
        );
        let view = sections::extract(Section::Raw, &doc.root);
        assert_eq!(
            sections::apply(Section::Raw, &mut doc.root, &view),
            Ok(0),
            "{name}"
        );

        doc.save()
            .unwrap_or_else(|error| panic!("{name}: не записывается: {error}"));
        let after = saves::load_from_file(&path).unwrap();
        if before.purse.is_some() {
            assert_eq!(after.purse.unwrap().amount, 123_456, "{name}");
        }
        // Всё, кроме правленого, прежнее: сверка через JSON с вычеркнутыми правками.
        let mut left: Value = serde_json::from_slice(&saves::to_json(&before).unwrap()).unwrap();
        let mut right: Value = serde_json::from_slice(&saves::to_json(&after).unwrap()).unwrap();
        for tree in [&mut left, &mut right] {
            tree["purse"] = Value::Null;
            tree["campaign"]["exits"] = Value::Null;
            tree["entities"] = Value::Null;
        }
        assert_eq!(left, right, "{name}: правки задели чужое");
    }
    let _ = std::fs::remove_dir_all(dir);
}

// ---- конвертер .sav -> JSON ----

fn msav_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../kdgame/tests/fixtures/msav")
        .join(name)
}

/// Папка игры (`KDR_GAME_DIR`); не задана — пустой путь (данных нет, проверка пропускается).
fn real_game_root() -> PathBuf {
    kdr_test_paths::var(kdr_test_paths::GAME_DIR).unwrap_or_default()
}

#[test]
fn slots_of_the_original_take_the_slots_of_the_port() {
    use super::convert::target_for;
    let dir = Path::new("/g/saves");
    assert_eq!(target_for(&dir.join("save2.sav")), dir.join("save2.json"));
    assert_eq!(
        target_for(&dir.join("os_quicksave.sav")),
        dir.join("quicksave.json")
    );
    assert_eq!(target_for(&dir.join("my_run.sav")), dir.join("my_run.json"));
}

#[test]
fn only_original_saves_are_listed_for_conversion() {
    let dir = scratch("convert-list");
    let saves_dir = dir.join("saves");
    for name in [
        "save1.sav",
        "save0.SAV",
        "._save2.sav",
        "save3.json",
        "save4.json.bak",
    ] {
        std::fs::write(saves_dir.join(name), b"x").unwrap();
    }
    let listed: Vec<String> = super::convert::list_originals(&dir)
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(listed, ["save0.SAV", "save1.sav"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_foreign_file_is_refused_with_a_plain_message_and_nothing_is_written() {
    let dir = scratch("convert-foreign");
    let source = dir.join("saves").join("save5.sav");
    std::fs::write(&source, b"not a save at all").unwrap();
    let error = super::convert::convert(&dir, &source).unwrap_err();
    assert!(error.contains("не сейв оригинала"), "{error}");
    assert!(!dir.join("saves").join("save5.json").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn converting_a_real_original_save_writes_json_the_game_reads_and_keeps_a_backup() {
    let game = real_game_root();
    if !game.join("Data_unpacked").is_dir() && !game.join("Data").is_dir() {
        eprintln!("данных игры нет — проверка на настоящем .sav пропущена");
        return;
    }
    let dir = scratch("convert-real");
    let source = dir.join("saves").join("save3.sav");
    std::fs::copy(msav_fixture("save6.sav"), &source).unwrap();
    let target = super::convert::target_for(&source);
    assert_eq!(target, dir.join("saves").join("save3.json"));

    let first = super::convert::convert_into(&game, &source, &target).expect("перевод");
    assert_eq!(first.backup, None, "прежнего JSON не было");
    assert_eq!(
        (first.level.as_str(), first.description.as_str()),
        ("h_house", "5")
    );
    assert!(
        first.imported >= 25,
        "переведено кусков: {}",
        first.imported
    );
    let data = saves::load_from_file(&target).expect("игра читает JSON");
    assert_eq!(data.header.level, "h_house");
    assert!(data
        .entities
        .as_ref()
        .is_some_and(|bodies| !bodies.is_empty()));
    assert!(data
        .squad
        .as_ref()
        .is_some_and(|squad| !squad.members.is_empty()));
    // Редактор открывает перевод как любой сейв порта.
    SaveDoc::open(&target).expect("редактор открывает перевод");

    // Второй раз: прежний JSON уходит в копию, содержимое прежнее.
    let before = std::fs::read(&target).unwrap();
    let second = super::convert::convert_into(&game, &source, &target).expect("повтор");
    assert_eq!(second.backup, Some(backup_path(&target)));
    assert_eq!(std::fs::read(backup_path(&target)).unwrap(), before);
    let _ = std::fs::remove_dir_all(dir);
}

/// Личные сейвы игры 2002 года (MSAV версии 4, 41 кусок) лежат вне репозитория: каталог берётся
/// из `KDR_EXTRA_SAVES_DIR` (по умолчанию `/tmp/kdr-saves-user/Saves`), нет файлов — проверка
/// пропускается.
#[test]
fn converting_saves_of_the_2002_game_writes_json_the_game_and_editor_read() {
    let game = real_game_root();
    if !game.join("Data_unpacked").is_dir() && !game.join("Data").is_dir() {
        eprintln!("данных игры нет — проверка пропущена");
        return;
    }
    let extra = std::env::var_os("KDR_EXTRA_SAVES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/kdr-saves-user/Saves"));
    let dir = scratch("convert-2002");
    let mut converted = 0;
    for index in 0..8 {
        let original = extra.join(format!("save{index}.sav"));
        if !original.is_file() {
            continue;
        }
        let source = dir.join("saves").join(format!("save{index}.sav"));
        std::fs::copy(&original, &source).unwrap();
        let target = super::convert::target_for(&source);
        let report = super::convert::convert_into(&game, &source, &target)
            .unwrap_or_else(|error| panic!("save{index}: {error}"));
        assert!(
            report.imported >= 20,
            "save{index}: переведено кусков {}",
            report.imported
        );
        let data = saves::load_from_file(&target).expect("игра читает JSON");
        assert_eq!(data.header.level, report.level);
        assert!(
            data.entities
                .as_ref()
                .is_some_and(|bodies| !bodies.is_empty()),
            "save{index}: тела есть"
        );
        SaveDoc::open(&target).expect("редактор открывает перевод");
        converted += 1;
    }
    if converted == 0 {
        eprintln!(
            "сейвов игры 2002 года в {} нет — проверка пропущена",
            extra.display()
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Зеркала констант игры в окне (движок в окно не собирается) совпадают с оригиналами.
#[test]
fn mirrored_game_constants_agree() {
    assert_eq!(
        super::items::GROUP_STARTS,
        kdgame::logic::death::GROUP_STARTS
    );
    for stem in ["save0", "save7", "os_quicksave", "quicksave", "my_save"] {
        let source = Path::new("/x/saves").join(format!("{stem}.sav"));
        let expected = saves::slot_by_name(stem)
            .map_or_else(|| format!("{stem}.json"), |slot| slot.file_name());
        assert_eq!(
            super::convert::target_for(&source),
            source.with_file_name(expected)
        );
    }
}
