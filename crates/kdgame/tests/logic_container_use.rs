//! KDR-76: взлом вещей хакером — банкоматы (`uo_old_bank`/`uo_automat`), сейфы (`uo_safe`)
//! и прочие контейнеры (`use` + `storage` объекты `.mllev`).
//!
//! Разведка: `docs/superpowers/specs/2026-09-04-kdr76-hackable-containers-atm-safe.md`.
//! Устройство оригинала, на котором стоят оба теста:
//!
//! * порог взлома объекта — то поле записи, куда `ReadVars` (`0x42B440`) пишет ключ
//!   `usewisdom`, а парсер `storage` (`sub_42ADC0`, `[ДИЗ 0x42AE80] mov [edi+0xb0], eax`)
//!   — свой `wisdom(N)`; гейт `sub_566F50` (порт — [`kdgame::logic::doors::use_permission`])
//!   сравнивает с ним мудрость бойца;
//! * успех на контейнере отдаёт содержимое (`storage items(<набор>)` через
//!   `item_sets.txt`, окно ≙ `sub_5729A0`) и `experience(N)` опыта актёру.
//!
//! T1 стоит на данных всего корпуса, T2 — на живой china_town: банкомат `BMachine`
//! (wisdom(60), money1000, experience(100)) — первый банкомат кампании.

mod shipped_corpus;

use kdgame::level::document::LevelDocument;
use kdgame::level::scene::GameScene;
use kdgame::logic::hex::world_to_hex_coords;
use kdgame::logic::objects::LevelObjects;
use kdgame::logic::registry::TEAM_PLAYER_SQUAD;
use kdgame::shell::Assets;
use std::collections::BTreeMap;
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

fn documents(assets: &Assets) -> Vec<(String, LevelDocument)> {
    let maps = assets.base.join("Data_unpacked/kdr_maps/Maps");
    shipped_corpus::shipped_files(&maps, "mllev")
        .into_iter()
        .map(|path| {
            let level = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_owned();
            let bytes = std::fs::read(&path).expect("read level");
            let document = LevelDocument::parse(&level, &bytes).expect("parse level");
            (level, document)
        })
        .collect()
}

/// Хекс объекта по его мировой позиции — расчёт, независимый от сцены. Индекс НАСТОЯЩИЙ
/// (X-MAJOR, `x*height+y` — [`kdgame::logic::grid::Grid::index`]), потому что шов
/// `debug_set_cursor_hex` кладёт его прямо в пик курсора.
fn placement_hex(placement: &kdgame::level::document::ObjectPlacement) -> usize {
    let (gx, gy) = world_to_hex_coords(placement.world.0[12], placement.world.0[13]);
    let grid = shipped_corpus::grids()
        .into_iter()
        .find(|(name, _)| name == "china_town")
        .map(|(_, grid)| grid)
        .expect("china_town.grid разбирается");
    let (gx, gy) = (
        usize::try_from(gx).unwrap_or(0),
        usize::try_from(gy).unwrap_or(0),
    );
    grid.index(gx, gy).expect("гекс банкомата в сетке")
}

fn named_placement<'a>(
    document: &'a LevelDocument,
    name: &str,
) -> Option<&'a kdgame::level::document::ObjectPlacement> {
    document.object_placements.iter().find(|placement| {
        placement.properties.iter().any(|(key, value)| {
            key.eq_ignore_ascii_case("Name") && value.eq_ignore_ascii_case(name)
        })
    })
}

/// Сворачивание мировой позиции в ключ клетки — та же формула `world_to_hex_coords`,
/// которой подъём с земли ([`GameScene::pick_up_from_ground`]) сравнивает «та же клетка».
fn hex_of(position: [f32; 3]) -> usize {
    let (gx, gy) = world_to_hex_coords(position[0], position[1]);
    usize::try_from(i64::from(gy) * 10_000 + i64::from(gx)).unwrap_or(usize::MAX)
}

/// T1 (данные, весь корпус): у контейнера «use + storage wisdom(N) без usewisdom»
/// порог взлома — N, а не 0. На неперенесённой половине все такие объекты читают 0,
/// то есть «открывается молча кем угодно», — тест красный.
#[test]
fn a_containers_hack_threshold_is_the_wisdom_its_storage_authors() {
    let Some(assets) = assets() else { return };
    let mut thresholds: BTreeMap<i32, usize> = BTreeMap::new();
    let mut containers = 0usize;
    let mut wrong: Vec<String> = Vec::new();
    for (level, document) in documents(&assets) {
        for object in LevelObjects::from_document(&document).iter() {
            let Some(storage) = object.storage.as_ref() else {
                continue;
            };
            if storage.items.is_empty() {
                continue;
            }
            containers += 1;
            if storage.wisdom > 0 && object.use_wisdom != storage.wisdom {
                wrong.push(format!(
                    "{level}: {} storage wisdom({}) but use_wisdom={}",
                    object.name, storage.wisdom, object.use_wisdom
                ));
            }
            // Распределение считается по АВТОРСКИМ порогам (storage), а не по
            // use_wisdom: иначе тест ничего не мерил бы до переноса.
            *thresholds.entry(storage.wisdom).or_default() += 1;
        }
    }
    assert_eq!(
        containers, 124,
        "контейнеров с непустым items() на 32 шипнутых картах"
    );
    assert!(
        wrong.is_empty(),
        "{} контейнеров читают порог не из storage wisdom (KDR-76 (а)): {wrong:#?}",
        wrong.len()
    );
    // Распределение АВТОРСКИХ порогов (storage wisdom) по корпусу — золотые числа
    // замера 2026-09-04 (см. спеку §2.1): 76 контейнеров с порогом, 48 без.
    let authored: BTreeMap<i32, usize> = BTreeMap::from([
        (20, 27),
        (30, 2),
        (50, 9),
        (60, 7),
        (65, 1),
        (80, 26),
        (100, 2),
        (120, 2),
    ]);
    let real: BTreeMap<i32, usize> = thresholds
        .iter()
        .filter(|(key, _)| **key > 0)
        .map(|(key, value)| (*key, *value))
        .collect();
    assert_eq!(real, authored, "распределение порогов взлома контейнеров");
}

/// T1b (данные, первая половина кампании): конкретные банкомат и сейф china_town.
#[test]
fn china_towns_bmachine_and_safe_carry_their_authored_thresholds() {
    let Some(assets) = assets() else { return };
    let mut found = Vec::new();
    for (level, document) in documents(&assets) {
        if level != "china_town" {
            continue;
        }
        for object in LevelObjects::from_document(&document).iter() {
            if object.name.eq_ignore_ascii_case("bmachine") {
                assert_eq!(
                    object.use_wisdom, 60,
                    "банкомат BMachine: wisdom(60) в storage"
                );
                let storage = object.storage.as_ref().expect("bmachine несёт storage");
                assert_eq!(storage.items, "money1000");
                assert_eq!(storage.experience, 100);
                found.push("bmachine");
            }
            if object.name.eq_ignore_ascii_case("safe_06") {
                assert_eq!(object.use_wisdom, 20, "сейф Safe_06: wisdom(20) в storage");
                found.push("safe_06");
            }
        }
    }
    found.sort_unstable();
    assert_eq!(found, ["bmachine", "safe_06"], "оба объекта на месте");
}

/// T2 (поведение, живая china_town): хакер у банкомата — гейт по wisdom(60), содержимое
/// money1000 НА ПОЛКЕ ОКНА (KDR-86: пол ничего не получает), опыт +100; вторая попытка
/// ничего не добавляет; мудрость ровно 60 (порог не достигнут) — отказ и пусто.
#[test]
fn hacking_china_towns_bmachine_yields_its_contents_once() {
    let Some(assets) = assets() else { return };
    let path = game_dir().join("Data_unpacked/kdr_maps/Maps/china_town.mllev");
    let bytes = std::fs::read(&path).expect("china_town.mllev читается");
    let document = LevelDocument::parse("china_town", &bytes).expect("china_town разбирается");
    let atm_placement = named_placement(&document, "BMachine").expect("BMachine на карте");
    let atm_grid_hex = placement_hex(atm_placement);
    let mut scene = GameScene::load(assets, "china_town").expect("china_town грузится");

    // Актёр: тело с текущей карты, переведённое в отряд игрока, -- те же швы, что у
    // сценариев харнесса (spawn/team/select/wisdom). `stormtrooper_2` -- единственные
    // ЛЮДИ china_town с пустой фазой, которых умеет ставить spawnz (spawnz ставит только
    // строки без фазы; homeless-строки карты все с фазой -- потому не годятся).
    //
    // ⭐ KDR-85: боец встаёт на уличную клетку 2651 ВПЛОТНУЮ к банкомату, а не на его
    // гекс: 2744 заперт со всех шести рёбер («киоск», замер в
    // docs/audit/2026-09-05-kdr85-kdr86-container-approach-storebox.md), и подход
    // из кармана невозможен.
    const ATM_ADJACENT_HEX: usize = 2651;
    let hacker = scene.debug_spawn_at("stormtrooper_2", ATM_ADJACENT_HEX);
    assert_ne!(hacker, 0, "актёр заспавнился");
    assert!(scene.debug_set_body_team(hacker, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(hacker), "свой боец выбирается");
    let before = scene.debug_body_experience(hacker);
    assert!(before.is_some(), "у человека есть опыт");

    // Отказ при недостаточной мудрости: 60 == порог, нужно СТРОГО больше (sub_566F50).
    scene.debug_set_wisdom(hacker, 60);
    scene.debug_set_cursor_hex(Some(atm_grid_hex));
    let shelf_money = |scene: &GameScene| {
        scene
            .debug_storebox_items()
            .iter()
            .filter(|description| description.as_str() == "money(1000)")
            .count()
    };
    assert_eq!(shelf_money(&scene), 0, "до взлома полка пуста");
    assert!(
        !scene.debug_use_at_cursor(),
        "мудрость 60 против порога 60 -- гейт отказывает (sub_566F50)"
    );
    assert_eq!(shelf_money(&scene), 0, "отказ не открывает хранилище");
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "отказ ничего не высыпает"
    );

    // Успех: мудрость строго больше порога.
    let experience_before = scene
        .debug_body_experience(hacker)
        .expect("у человека есть опыт")
        .exp;
    scene.debug_set_wisdom(hacker, 61);
    scene.debug_set_cursor_hex(Some(atm_grid_hex));
    assert!(
        scene.debug_use_at_cursor(),
        "мудрость 61 против порога 60 -- вскрыто"
    );

    // Содержимое: money1000 лежит НА ПОЛКЕ ОКНА (KDR-86), пол пуст.
    assert_eq!(shelf_money(&scene), 1, "money1000 на полке окна-хранилища");
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "пол ничего не получает -- окно заменяет высыпание"
    );

    // Опыт: storage experience(100) -- актёру.
    let experience_after = scene
        .debug_body_experience(hacker)
        .expect("у человека есть опыт")
        .exp;
    assert_eq!(
        experience_after - experience_before,
        100,
        "storage experience(100) начислен актёру"
    );

    // Вторая попытка: гейт проходит (already used), окно показывает остаток, дублей нет.
    scene.debug_set_cursor_hex(Some(atm_grid_hex));
    assert!(scene.debug_use_at_cursor());
    assert_eq!(shelf_money(&scene), 1, "повторный взлом не дублирует");
    assert!(scene.debug_ground_descriptions().is_empty());
}
