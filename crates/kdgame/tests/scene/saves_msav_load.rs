//! Сейвы ремастера (`.sav`, фикстуры `tests/fixtures/msav/`, середина настоящей игры) проходят
//! весь путь владельца: `.sav` -> наш JSON -> загрузка уровня из сейва (`GameScene::open`) ->
//! значимое состояние на месте (отряд, вещи, опыт, деньги, карты, двери, журнал, трупы).

use crate::common::game_dir;
use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{
    import_original_save, load_save_file, GameScene, LevelSource, LoadRequest,
};
use kdgame::logic::saves::{self, SaveData};
use std::path::PathBuf;
use std::rc::Rc;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/msav")
        .join(name)
}

pub(crate) fn assets() -> Rc<Assets> {
    Rc::new(Assets::new(game_dir()))
}

/// Снести всё, что переживает сцену внутри процесса: «новый запуск игры».
fn fresh_process() {
    kdgame::logic::pol::runtime::reset();
    kdgame::logic::campaign::reset();
    kdgame::logic::kills::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
    kdgame::logic::destroyed_memory::reset_for_tests();
    kdgame::logic::hero_records::reset();
    kdgame::logic::squad::roster::reset();
}

/// `.sav` -> перевод -> JSON на диске -> чтение JSON: ровно то, что делает конвертер.
fn convert_to_json(name: &str, bytes: &[u8], assets: &Assets) -> (SaveData, SaveData) {
    let imported = import_original_save(bytes, assets).expect("перевод").data;
    let path = std::env::temp_dir().join(format!(
        "kdr-msav-{}-{}.json",
        std::process::id(),
        name.replace('.', "-")
    ));
    saves::save_to_file(&path, &imported).expect("JSON пишется");
    let again = saves::load_from_file(&path).expect("JSON читается");
    let _ = std::fs::remove_file(&path);
    (imported, again)
}

pub(crate) fn open(assets: &Rc<Assets>, data: &SaveData) -> GameScene {
    fresh_process();
    GameScene::open(
        Rc::clone(assets),
        LoadRequest::new(LevelSource::Save(data))
            .config(&SystemConfig::default())
            .progress(&mut |_tick| {}),
    )
    .expect("сейв открывается")
}

/// Весь путь сейва оригинала: `.sav` -> JSON -> `GameScene::open` -> то же состояние (карта,
/// деньги, тела, отряд и его вещи, двери, трупы, убитые герои). Общий для сейвов ремастера и
/// игры 2002 года.
pub(crate) fn check_original_save(name: &str, bytes: &[u8], assets: &Rc<Assets>) -> GameScene {
    let (imported, json) = convert_to_json(name, bytes, assets);
    assert_eq!(json, imported, "{name}: JSON не теряет ни одного куска");
    let scene = open(assets, &json);
    let snapshot = scene.snapshot().expect("сейв снимается");
    assert_eq!(
        snapshot.header.level, imported.header.level,
        "{name}: карта"
    );
    assert_eq!(
        scene.debug_money(),
        imported.purse.as_ref().map_or(0, |purse| purse.amount),
        "{name}: деньги"
    );
    let bodies = imported.entities.as_ref().expect("тела");
    assert!(!bodies.is_empty(), "{name}: тела есть");
    let on_map: Vec<usize> = scene.debug_body_numbers();
    for body in bodies {
        assert!(
            on_map.contains(&body.number),
            "{name}: тело #{} на карте",
            body.number
        );
        assert_eq!(
            scene.debug_body_sys_name(body.number).as_deref(),
            Some(body.placement.sys_name.as_str()),
            "{name}: тело #{} то же",
            body.number
        );
    }
    let squad: Vec<&str> = imported
        .squad
        .as_ref()
        .expect("отряд")
        .members
        .iter()
        .map(|member| member.person.as_str())
        .collect();
    assert!(!squad.is_empty(), "{name}: отряд не пуст");
    let snap_squad: Vec<&str> = snapshot
        .squad
        .as_ref()
        .expect("отряд в снимке")
        .members
        .iter()
        .map(|member| member.person.as_str())
        .collect();
    assert_eq!(snap_squad, squad, "{name}: отряд после загрузки");
    let items = |data: &SaveData| {
        data.squad.as_ref().map(|squad| {
            squad
                .members
                .iter()
                .map(|member| member.items.clone())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(items(&snapshot), items(&imported), "{name}: вещи отряда");
    // Открытые двери: все записанные на месте. Вход на карту восстанавливает разрушенную дверь
    // или окно вместе с «употреблён», поэтому снимок может добавить только разрушенные объекты.
    let before = imported.door_phases.clone().unwrap_or_default();
    let after = snapshot.door_phases.clone().unwrap_or_default();
    let level = imported.header.level.to_lowercase();
    let destroyed_here = |door: &str| {
        imported.destroyed.as_ref().is_some_and(|memory| {
            memory
                .destroyed
                .get(&level)
                .is_some_and(|names| names.contains(&door.to_lowercase()))
        })
    };
    for phase in &before {
        assert!(after.contains(phase), "{name}: дверь {phase:?} потеряна");
    }
    // Употреблённый, но закрытый объект (байт «открыто» = 0) порт после загрузки показывает с
    // фазой 1: закрытость он не помнит. Такой объект в сейве `used` помечен.
    let used_here = |door: &str| {
        imported.doors.as_ref().is_some_and(|doors| {
            doors
                .used
                .contains(&format!("{level}:{}", door.to_lowercase()))
        })
    };
    for phase in after.iter().filter(|phase| !before.contains(phase)) {
        assert!(
            destroyed_here(&phase.0) || used_here(&phase.0),
            "{name}: лишняя открытая дверь {phase:?}, не разрушенная и не употреблённая"
        );
    }
    assert_eq!(
        snapshot.corpses.as_ref().map_or(0, Vec::len),
        imported.corpses.as_ref().map_or(0, Vec::len),
        "{name}: трупы"
    );
    assert_eq!(
        snapshot
            .kills
            .as_ref()
            .map(|kills| kills.dead_heroes.clone()),
        imported
            .kills
            .as_ref()
            .map(|kills| kills.dead_heroes.clone()),
        "{name}: убитые герои"
    );
    // Журнал и новости: то, что записал перевод, после загрузки уровня на месте.
    let journal = |data: &SaveData| data.pol.as_ref().map(|pol| pol.journal.clone());
    assert_eq!(journal(&snapshot), journal(&imported), "{name}: журнал");
    let news = |data: &SaveData| data.pol.as_ref().map(|pol| pol.news.clone());
    assert_eq!(news(&snapshot), news(&imported), "{name}: новости");
    scene
}

#[test]
fn both_original_saves_become_json_and_load_into_a_scene_with_their_state() {
    let assets = assets();
    for name in [
        "save2.sav",
        "save3.sav",
        "save4.sav",
        "save5.sav",
        "save6.sav",
    ] {
        let bytes = std::fs::read(fixture_path(name)).expect("фикстура");
        check_original_save(name, &bytes, &assets);
    }
}

#[test]
fn an_original_sav_in_the_saves_folder_loads_as_a_slot_like_json() {
    let assets = assets();
    let dir = std::env::temp_dir().join(format!("kdr-msav-slot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("каталог");
    std::fs::copy(fixture_path("save6.sav"), dir.join("save3.sav")).expect("копия");
    let slot = saves::SaveSlot::Three;
    let path = saves::slot_read_path(&dir, slot);
    assert_eq!(path, dir.join("save3.sav"), "нет JSON — берётся .sav");
    assert!(saves::slot_occupied(&dir, slot));
    let rows = saves::slot_rows(&dir, &assets);
    let row = rows
        .iter()
        .find(|row| row.slot == slot)
        .expect("строка слота");
    assert!(
        row.occupied && row.readable,
        "слот читается: {}",
        row.caption
    );
    assert_eq!(row.caption, "5", "имя слота из файла оригинала");
    let data = load_save_file(&path, &assets).expect(".sav читается как слот");
    assert_eq!(data.header.level, "h_house");
    saves::save_to_file(saves::slot_path(&dir, slot), &data).expect("JSON пишется");
    assert_eq!(saves::slot_read_path(&dir, slot), dir.join("save3.json"));
    let _ = std::fs::remove_dir_all(&dir);
}
