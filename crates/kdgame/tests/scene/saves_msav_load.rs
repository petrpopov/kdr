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

fn assets() -> Rc<Assets> {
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
fn convert_to_json(name: &str, assets: &Assets) -> (SaveData, SaveData) {
    let bytes = std::fs::read(fixture_path(name)).expect("фикстура");
    let imported = import_original_save(&bytes, assets).expect("перевод").data;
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

fn open(assets: &Rc<Assets>, data: &SaveData) -> GameScene {
    fresh_process();
    GameScene::open(
        Rc::clone(assets),
        LoadRequest::new(LevelSource::Save(data))
            .config(&SystemConfig::default())
            .progress(&mut |_tick| {}),
    )
    .expect("сейв открывается")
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
        let (imported, json) = convert_to_json(name, &assets);
        assert_eq!(json, imported, "{name}: JSON не теряет ни одного куска");
        let scene = open(&assets, &json);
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
        assert_eq!(
            snapshot.door_phases.clone().unwrap_or_default(),
            imported.door_phases.clone().unwrap_or_default(),
            "{name}: открытые двери"
        );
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
