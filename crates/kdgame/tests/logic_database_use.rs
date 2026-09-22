//! Волна 4: трак `database=` терминалов (DatabaseSpec потребляется) и трак ключей
//! `usekey` → `give(<имя_ключа>)` (troy_key/back_key).
//!
//! * Терминал `EmergencyBox_01` freezone: `database wisdom(50), items(database_01),
//!   experience(50)`, `use uo_console` — порог гейта теперь читается ИЗ database-спеки
//!   (тот же байт `+0xb0`, что у storage), а вскрытие раскладывает записи `info(...)`
//!   набора в реестр знаний, даёт `experience(N)` и держится одноразовым.
//! * `AHCargoDoor` cityhall (`usekey=troy_key`) и `bordelbackdoor` redhot
//!   (`usekey=back_key`): ключ из `item_sets.txt` (`key(troy_key)`), выдаваемый
//!   `give(...)`, открывает дверь, тратится, а без него мудростью не отпирается
//!   (KEY_ONLY_WISDOM=150 / authored 100).

mod shipped_corpus;

use kdgame::level::document::LevelDocument;
use kdgame::level::scene::GameScene;
use kdgame::logic::objects::LevelObjects;
use kdgame::logic::registry::TEAM_PLAYER_SQUAD;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn assets() -> Option<Rc<Assets>> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Rc::new(Assets::new(base)))
}

/// Хекс, на котором боец СТОИТ для вскрытия: соседняя не-сплошная клетка клетки имени в
/// реестре ([`kdgame::logic::doors::Doors::object_on_cell`], что в сцене). Ребро В объекT
/// заперт самим объектом (он закрыт) — боец стоит рядом и вскрывает через край.
fn adjacent_walkable_hex(scene: &GameScene, object: &str) -> Option<usize> {
    use kdgame::logic::hex::hex_is_solid;
    let sealed = scene.debug_sealed_grid()?;
    let grid = &*sealed;
    let doors = scene.debug_door_cells(object)?;
    for &(x, y) in &doors {
        for direction in 0..6 {
            let Some((nx, ny)) = kdgame::logic::hex::neighbour(x, y, direction) else {
                continue;
            };
            let Some(index) = grid.index(nx, ny) else {
                continue;
            };
            if !hex_is_solid(&grid.hexes[index]) {
                return Some(index);
            }
        }
    }
    None
}

/// Т1 (данные): database-спеки корпуса парсятся, и порог терминала — это wisdom(N)
/// его database (а не 0): EmergencyBox_01/02 freezone = 50.
#[test]
fn database_terminals_carry_their_authored_thresholds_and_sets() {
    let Some(assets) = assets() else { return };
    let maps = assets.base.join("Data_unpacked/kdr_maps/Maps");
    let mut found = 0usize;
    for path in shipped_corpus::shipped_files(&maps, "mllev") {
        let level = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let bytes = std::fs::read(&path).expect("read level");
        let document = LevelDocument::parse(&level, &bytes).expect("parse level");
        for object in LevelObjects::from_document(&document).iter() {
            let Some(database) = object.database.as_ref() else {
                continue;
            };
            found += 1;
            assert!(
                !database.items.is_empty(),
                "{level}: {} носит database без items(...)",
                object.name
            );
            if database.wisdom != 0 {
                assert_eq!(
                    object.use_wisdom, database.wisdom,
                    "{level}: {}: порог терминала — wisdom(N) его database",
                    object.name
                );
            }
        }
    }
    assert_eq!(found, 41, "database-размещений в корпусе (замер волны 4)");
}

/// Т2 (поведение, живая freezone): wisdom 50 против порога 50 — отказ `gf_no_wisdom`;
/// wisdom 51 — записи database_01 в реестре знаний, +50 опыта, повтор не дублирует.
#[test]
fn emergencybox_files_database_records_once() {
    let Some(assets) = assets() else { return };
    let mut scene = GameScene::load(Rc::clone(&assets), "freezone").expect("freezone грузится");
    // freezone не имеет строк спавна без фазы — берём живого жителя карты и ставим его
    // на соседнюю с терминалом клетку (debug_spawn_at здесь молчит).
    let hex = {
        let Some(hex) = adjacent_walkable_hex(&scene, "emergencybox_01") else {
            panic!("у EmergencyBox_01 нет соседней не-сплошной клетки");
        };
        hex
    };
    let reader = *scene
        .debug_body_numbers()
        .first()
        .expect("на freezone есть живые тела");
    scene.debug_teleport_body(reader, hex);
    assert!(scene.debug_set_body_team(reader, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(reader), "свой боец выбирается");
    scene.debug_set_wisdom(reader, 50);

    let records = |scene: &GameScene| {
        scene
            .debug_handbook_records()
            .into_iter()
            .filter(|(_, sys_name, _)| {
                [
                    "controller",
                    "police",
                    "police_sniper",
                    "police_driver",
                    "stormtrooper",
                    "soldier",
                    "mercenaries",
                    "guard",
                    "bodyguard",
                ]
                .contains(&sys_name.as_str())
            })
            .count()
    };
    assert_eq!(records(&scene), 0, "до вскрытия реестр записей не имеет");

    // Порог не достигнут: wisdom 50 == 50 — гейт отказывает.
    assert!(
        !scene.debug_use_object("emergencybox_01"),
        "wisdom 50 против порога 50 — отказ (sub_566F50, gf_no_wisdom)"
    );
    assert_eq!(records(&scene), 0, "отказ не раскладывает записи");

    // Успех: wisdom строго больше порога.
    let before = scene
        .debug_body_experience(reader)
        .expect("у человека есть опыт")
        .exp;
    scene.debug_set_wisdom(reader, 51);
    assert!(
        scene.debug_use_object("emergencybox_01"),
        "wisdom 51 против порога 50 — терминал открыт"
    );
    assert_eq!(
        records(&scene),
        9,
        "database_01 несёт 9 info(human, ...) — все в реестре"
    );
    let after = scene
        .debug_body_experience(reader)
        .expect("у человека есть опыт")
        .exp;
    assert_eq!(
        after - before,
        50,
        "database experience(50) начислен актёру"
    );

    // Повтор: спека потреблена, ничего нового.
    let stamp = scene.debug_handbook_records();
    scene.debug_set_wisdom(reader, 51);
    assert!(scene.debug_use_object("emergencybox_01"));
    assert_eq!(records(&scene), 9, "повтор не дублирует записи");
    assert_eq!(scene.debug_handbook_records(), stamp, "реестр не изменился");
}

/// Т3 (troy_key, живой cityhall): ключ от Троя (`give(troy_key)` → `key(troy_key)` в
/// рюкзаке) открывает `AHCargoDoor` (usekey=troy_key) и ТРАТИТСЯ; без ключа дверь не
/// отпирается ни мудростью (KEY_ONLY_WISDOM=150), ни пустым карманом.
#[test]
fn troy_key_opens_ahcargodoor_and_is_spent() {
    let Some(assets) = assets() else { return };
    let mut scene = GameScene::load(Rc::clone(&assets), "cityhall").expect("cityhall грузится");
    let Some(hex) = adjacent_walkable_hex(&scene, "ahcargodoor") else {
        panic!("у AHCargoDoor нет достижимой соседней клетки");
    };
    let hero = scene.debug_spawn_at("chill", hex);
    assert_ne!(hero, 0, "актёр заспавнился (строка chill без фазы)");
    assert!(scene.debug_set_body_team(hero, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(hero));
    scene.debug_set_wisdom(hero, 10);

    // Без ключа: wisdom 10 против 150 — отказ.
    assert!(
        !scene.debug_use_object("ahcargodoor"),
        "без troy_key дверь не отпирается"
    );
    assert!(
        scene
            .debug_messages()
            .iter()
            .any(|line| line.contains("нужен") || line.contains("ключ")),
        "в ленте — gf_need_key/open_fail: {:#?}",
        scene.debug_messages().iter().last()
    );

    // Ключ от Троя (quest troy_brave on success): give(troy_key).
    assert!(
        scene.debug_give_set_to("troy_key", Some("chill")),
        "give(troy_key) кладёт ключ"
    );
    assert!(
        scene
            .debug_carried_keys(hero)
            .iter()
            .any(|(_, key)| key == "troy_key"),
        "ключ troy_key в инвентаре актёра"
    );

    assert!(
        scene.debug_use_object("ahcargodoor"),
        "с troy_key дверь открывается"
    );
    assert!(
        scene
            .debug_carried_keys(hero)
            .iter()
            .all(|(_, key)| key != "troy_key"),
        "ключ потрачен (sub_51F650 + удаляющий деструктор)"
    );
}

/// Т4 (back_key, живой redhot): тот же трак на другом конце корпуса — ключ открывает
/// `bordelbackdoor` (usekey=back_key) и тратится.
#[test]
fn back_key_opens_bordelbackdoor_and_is_spent() {
    let Some(assets) = assets() else { return };
    let mut scene = GameScene::load(Rc::clone(&assets), "redhot").expect("redhot грузится");
    let Some(hex) = adjacent_walkable_hex(&scene, "bordelbackdoor") else {
        panic!("у bordelbackdoor нет соседней не-сплошной клетки");
    };
    let hero = *scene
        .debug_body_numbers()
        .first()
        .expect("на redhot есть живые тела");
    scene.debug_teleport_body(hero, hex);
    assert!(scene.debug_set_body_team(hero, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(hero));
    assert!(
        !scene.debug_use_object("bordelbackdoor"),
        "без back_key дверь не отпирается"
    );
    let giver = scene
        .debug_body_sys_name(hero)
        .expect("у тела есть sys_name");
    assert!(
        scene.debug_give_set_to("back_key", Some(&giver)),
        "give(back_key) кладёт ключ телу {giver}"
    );
    assert!(
        scene.debug_use_object("bordelbackdoor"),
        "ключ открыл дверь"
    );
    assert!(scene.debug_carried_keys(hero).is_empty(), "ключ потрачен");
}
