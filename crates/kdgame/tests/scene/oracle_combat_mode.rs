//! Оракл боевого режима: `sub_5C38F0` / `sub_576A80` против золотых таблиц.
//!
//! Три вопроса, каждый на своей таблице:
//!
//! 1. `combat_hostile_faction.tsv` — какая фракция `alignment.txt` враждебна `player`;
//! 3. `combat_mode_at_load.tsv` — включён ли боевой режим на входе в уровень.
//!
//! ⛔ Числа править нельзя. Если порт с ними разошёлся — разошёлся порт.

use crate::common::{game_dir, gold};
use kdgame::level::scene::GameScene;
use kdgame::logic::alignment::{Alignment, PLAYER_FACTION};
use kdgame::logic::tables::load_logic_table;
use kdgame::logic::turn::{side_of_team, Side};
use kdgame::shell::Assets;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

fn alignment_of(base: &Path) -> Alignment {
    let assets = Assets::new(base.to_path_buf());
    let bytes =
        std::fs::read(assets.asset("Scripts/Logic/alignment.txt")).expect("шипнутый alignment.txt");
    Alignment::parse(&bytes).expect("alignment.txt разбирается")
}

/// Тот же предикат, что `GameScene::is_hostile_to_player`, но снаружи сцены: он приватен, а
/// таблица расстановок ставит вопрос именно в терминах колонок `team`/`subteam`.
fn hostile(alignment: &Alignment, team: &str, subteam: &str) -> bool {
    match side_of_team(team) {
        Some(Side::Enemy | Side::Civilian) => alignment.is_enemy(PLAYER_FACTION, subteam),
        _ => false,
    }
}

/// Первая строка `alignment.txt` — `player`, и на этом держится вся находка про счётчик id.
///
/// [ДИЗ] `0x576360` пишет `mov dword ptr [ecx+0x40], 1` перед загрузчиком, то есть id выдаются С
/// ЕДИНИЦЫ. Если бы они шли с нуля, `player` получил бы `0`, и охрана `pid == 0` внутри
/// `sub_576A80` погасила бы боевой режим НАВСЕГДА.
#[test]
fn player_is_the_first_row_of_the_shipped_alignment_table() {
    let base = game_dir();
    let assets = Assets::new(base.clone());
    let table = load_logic_table(&assets, "alignment").expect("разбор alignment.txt");
    let first = table.rows().next().expect("хотя бы одна строка");
    assert_eq!(
        first.get("subteam"),
        Some(PLAYER_FACTION),
        "первой строкой alignment.txt обязан быть player"
    );
}

/// Таблица 1: враждебность ФРАКЦИИ.
#[test]
fn every_faction_matches_the_gold_hostility() {
    let base = game_dir();
    let alignment = alignment_of(&base);

    let rows = gold("combat_hostile_faction.tsv");
    assert_eq!(rows.len(), 16, "14 фракций поставки плюс два чужих имени");
    let mut hostile_count = 0;
    for row in &rows {
        let (subteam, expected) = (row[0].as_str(), row[2] == "1");
        let actual = alignment.is_enemy(PLAYER_FACTION, subteam);
        assert_eq!(actual, expected, "фракция {subteam}");
        if expected {
            hostile_count += 1;
        }
    }
    assert_eq!(
        hostile_count, 5,
        "у player ровно пять врагов: police mercenaries army s_service crusader"
    );
}

/// ⛔ Страховка от «симметризации»: отношение читается ТОЛЬКО из строки спрашивающего.
///
/// [ДИЗ] `0x576BA0..0x576BE5` берёт `enemies[pid]` ровно один раз и ищет в нём чужой id — обратного
/// взгляда там нет.
#[test]
fn the_lookup_is_one_way_and_the_shipped_table_proves_it() {
    let base = game_dir();
    let alignment = alignment_of(&base);
    for (subject, object) in [("samlee", "bar_guard"), ("army", "syndicate")] {
        assert!(
            alignment.is_enemy(subject, object),
            "{subject} называет {object} врагом"
        );
        assert!(
            !alignment.is_enemy(object, subject),
            "а {object} его — нет, и симметризовать это нельзя"
        );
    }
    // И то же самое ровно там, где его читает боевой режим: у `player` в списке нет ни
    // `syndicate`, ни `new_order`, хотя обе фракции в поставке многочисленны и «выглядят
    // враждебно» -- именно они и составляют половину расхождения из §2.4.
    assert!(!alignment.is_enemy(PLAYER_FACTION, "syndicate"));
    assert!(!alignment.is_enemy(PLAYER_FACTION, "new_order"));
}

/// Таблица 2: каждая расстановка каждого шипнутого уровня.
///
/// Уровни и секции берутся из самой таблицы, значения — из шипнутых `Scripts/Spawn/*.txt` через
/// разборщики порта. Это и есть замер расхождения из §2.4 разбора: старое правило порта
/// (`team == "enemy"`) отличается от этого на 101 строке.
#[test]
fn every_shipped_placement_matches_the_gold_hostility() {
    let base = game_dir();
    let alignment = alignment_of(&base);

    let rows = gold("combat_hostile_placements.tsv");
    assert!(rows.len() > 100, "таблица не пуста: {} строк", rows.len());
    let mut hostile_rows = 0usize;
    let mut hostile_bodies = 0usize;
    for row in &rows {
        let (team, subteam, count, expected) = (
            row[2].as_str(),
            row[3].as_str(),
            row[4].parse::<usize>().expect("count"),
            row[5] == "1",
        );
        let team = if team == "-" { "" } else { team };
        let subteam = if subteam == "-" { "" } else { subteam };
        assert_eq!(
            hostile(&alignment, team, subteam),
            expected,
            "уровень {} секция {} team={team:?} subteam={subteam:?}",
            row[0],
            row[1]
        );
        if expected {
            hostile_rows += 1;
            hostile_bodies += count;
        }
    }
    assert!(
        hostile_rows > 0 && hostile_bodies > 0,
        "хоть где-то враги обязаны быть"
    );
}

/// К2: `sub_5C3AC0` — тихий ресинк.
///
/// ⚠️ **На входе в уровень обе версии дают одно и то же состояние**, и это записано честно: у
/// свежерасставленного тела очки и так полные, так что раздача `sub_5C39D0` там идемпотентна.
#[test]
fn the_silent_resync_stores_the_flag_without_handing_out_move_points() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base.clone()));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        panic!("h_house обязан грузиться");
    };
    // Тело — ЧЕЛОВЕК (`!is_vehicle`). С `M9` у техники есть свой снимок очков
    // (`movepoints::vehicle_movement`), но на смене боевого флага оригинал технике очков НЕ
    // раздаёт: слот +20 записи (`AsHuman`) у машины отвечает NULL, и обход `sub_5C39D0` пропускает
    // её (`[ДИЗ 0x5C3A22: call [eax+0x14]; 0x5C3A27: je 0x5C3A61]`); пул техники — отдельный,
    // `sub_51FD00`, и на флаг он не завязан.
    let body = scene
        .bodies()
        .find(|(_, placement)| {
            placement.current_mp.is_some() && !placement.is_vehicle && placement.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("хоть у одного человека есть баланс очков");
    let full = scene.body(body).current_mp.expect("баланс");
    assert!(full > 1, "полный ход обязан быть больше единицы: {full}");
    assert!(scene.combat_mode(), "h_house входится В БОЮ");

    // Разница между тихим и громким писателем видна ТОЛЬКО когда флаг реально меняется, поэтому
    // сцену сначала ставят во взведённое состояние сырым сеятелем.
    scene.debug_force_combat_flag(false);
    scene.debug_set_current_mp(body, 1);
    scene.resync_combat_mode_silently();
    assert!(scene.combat_mode(), "тихий ресинк флаг всё-таки ставит");
    assert_eq!(
        scene.body(body).current_mp,
        Some(1),
        "и при этом очков не раздаёт"
    );

    // А ГРОМКИЙ — раздаёт, на той же самой смене флага.
    scene.debug_force_combat_flag(false);
    scene.debug_pin_combat_mode(Some(true));
    assert_eq!(
        scene.body(body).current_mp,
        Some(full),
        "sub_5C3A80 на смене флага раздаёт полный ход"
    );
}

/// Таблица 3: боевой режим на входе в уровень, через НАСТОЯЩУЮ `GameScene::load`.
#[test]
fn combat_mode_at_level_entry_matches_the_gold_table() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base.clone()));
    let expected: BTreeMap<String, bool> = gold("combat_mode_at_load.tsv")
        .into_iter()
        .map(|row| (row[0].clone(), row[2] == "1"))
        .collect();
    assert_eq!(expected.len(), 31, "31 шипнутая расстановка");

    let mut checked = 0usize;
    let mut peaceful = 0usize;
    for (level, want) in &expected {
        let Ok(scene) = GameScene::load(Rc::clone(&assets), level) else {
            continue;
        };
        checked += 1;
        if !*want {
            peaceful += 1;
        }
        assert_eq!(
            scene.combat_mode(),
            *want,
            "{level}: боевой режим на входе. Тел: {}",
            scene.bodies().count()
        );
    }
    assert!(checked >= 20, "загрузилось всего {checked} уровней");
    assert!(
        peaceful >= 1,
        "хоть один уровень обязан входиться ВНЕ боя, иначе тест ничего не различает"
    );
}
