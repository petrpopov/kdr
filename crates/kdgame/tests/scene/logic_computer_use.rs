//! Компьютеры и терминалы: кликабелен каждый, кого оригинал числит в бюро.
//!
//! Оригинал: `sub_5225B0` обходит все объекты уровня и по флагам `database` (0x10) / `storage` (0x8)
//! заводит записи бюро; `sub_567540` при провале проверки `use` ищет имя в бюро и отвечает «можно».
//! Поэтому `use` для клика не обязателен: `cityhall` `WorkPlace_01/02` несут только `database`.

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::cursor_manager::CursorManager;
use kdgame::logic::objects::LevelObjects;
use kdgame::logic::registry::TEAM_PLAYER_SQUAD;
use std::rc::Rc;

const FRAME: (i32, i32) = (1024, 768);

/// Соседняя не-сплошная клетка у клетки имени в реестре дверей.
fn adjacent_walkable_hex(scene: &GameScene, object: &str) -> Option<usize> {
    use kdgame::logic::hex::{hex_is_solid, neighbour};
    let sealed = scene.debug_sealed_grid()?;
    for &(x, y) in &scene.debug_door_cells(object)? {
        for direction in 0..6 {
            let Some((nx, ny)) = neighbour(x, y, direction) else {
                continue;
            };
            let Some(index) = sealed.index(nx, ny) else {
                continue;
            };
            if !hex_is_solid(&sealed.hexes[index]) {
                return Some(index);
            }
        }
    }
    None
}

fn scene_with_hero(level: &str) -> Option<GameScene> {
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, level).ok()?;
    let hero = match level {
        // `cityhall` без фазы: боец — строка `chill`, поставленная рядом с дверью (как в `logic_database_use`).
        "cityhall" => {
            let hex = adjacent_walkable_hex(&scene, "ahcargodoor")?;
            scene.debug_spawn_at("chill", hex)
        }
        _ => *scene.debug_body_numbers().first()?,
    };
    assert_ne!(hero, 0);
    assert!(scene.debug_set_body_team(hero, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(hero));
    scene.debug_set_wisdom(hero, 99);
    Some(scene)
}

fn cursor_over(scene: &mut GameScene, name: &str) -> CursorManager {
    assert!(scene.debug_set_cursor_named(name), "{name} есть на карте");
    scene.debug_cursor_over_pick(FRAME.0, FRAME.1).0
}

/// Терминалы `cityhall` с одним `database` (без `use`) дают курсор «использовать» и принимают клик.
#[test]
fn a_database_terminal_without_use_is_clickable() {
    let Some(mut scene) = scene_with_hero("cityhall") else {
        return;
    };
    for name in ["workplace_03", "workplace_01", "workplace_02"] {
        assert_eq!(
            cursor_over(&mut scene, name),
            CursorManager::Use,
            "{name}: курсор над терминалом бюро — «использовать»"
        );
    }
    assert!(
        scene.debug_use_object("workplace_01"),
        "клик по терминалу без `use` принят (подход к нему)"
    );
}

/// `freezone`: оба терминала с данными кликабельны полным путём; третий ящик (`EmergencyBox_03`)
/// в данных не несёт ни `use`, ни `database`/`storage` — бюро его не знает.
#[test]
fn freezone_terminals_follow_their_data() {
    let Some(mut scene) = scene_with_hero("freezone") else {
        return;
    };
    assert_eq!(
        cursor_over(&mut scene, "emergencybox_01"),
        CursorManager::Use
    );
    assert_eq!(
        cursor_over(&mut scene, "emergencybox_02"),
        CursorManager::Use
    );

    let assets = Rc::new(Assets::new(game_dir()));
    let path = assets
        .base
        .join("Data_unpacked/kdr_maps/Maps/freezone.mllev");
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let document =
        kdgame::data::level::document::LevelDocument::parse("freezone", &bytes).expect("parse");
    let objects = LevelObjects::from_document(&document);
    let third = objects.by_name("emergencybox_03").next().expect("03");
    assert!(
        third.use_label.is_none() && third.database.is_none() && third.storage.is_none(),
        "данные 03 пусты: оригинал его не числит используемым"
    );
}

/// Все объекты корпуса с `database` или `storage` используемы, как бы ни был задан `use`.
#[test]
fn every_bureau_object_in_the_corpus_is_usable() {
    let base = game_dir();
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let mut seen = 0usize;
    for path in crate::common::shipped_corpus::shipped_files(&maps, "mllev") {
        let level = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let document =
            kdgame::data::level::document::LevelDocument::parse(&level, &bytes).expect("parse");
        for object in LevelObjects::from_document(&document).iter() {
            if object.database.is_some() || object.storage.is_some() {
                seen += 1;
                assert!(object.is_usable(), "{level}: {} не используем", object.name);
            }
        }
    }
    assert!(seen > 0 || !maps.is_dir());
}
