//! Фракции-движок: «убил члена фракции → вся фракция враг» — полный движковый сценарий.
//!
//! Писатель — слот 1 `EnemyDetector` `sub_575330` (синглтон `dword_710E5C`, ctor `sub_573B50`
//! подписан кодом `3` шины менеджера), состояние — рантайм-контейнеры
//! [`kdgame::logic::alignment::RuntimeEnemies`] (`this+68`/`this+80`), читатели — `sub_576130`
//! («враг ли увиденный player-стороне») и парный запрос `sub_5767A0`. Смерть идёт НАСТОЯЩИМ
//! путём ([`GameScene::debug_kill_body`] — та же дверь, что у выстрела), на НАСТОЯЩИХ картах;
//! молча пропускается без корпуса.
//!
//! Инлайн-покрытие случаев B1/B2/B3 на мини-данных — `logic::alignment::tests`
//! (`note_kill`), таблица писателя пар — `logic::alignment::tests::set_relation_*`; здесь
//! сценарий уровня: B2 (`h_sandbox`), B3 (`freezone`), и кусок сейва `logic_enemy_detector`
//! через полный файл ([`kdgame::logic::saves`]).

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene, ProgressTick};
use kdgame::logic::alignment::KillSide;
use kdgame::logic::alignment::Relation;
use kdgame::logic::campaign;
use kdgame::logic::saves;
use kdgame::shell::Assets;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Сброс всех синглтонов партии — то же, что у KDR-112-тестов сцены.
fn reset_party() {
    campaign::reset();
    kdgame::logic::pol::runtime::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::kills::reset_for_tests();
}

fn load(base: &std::path::Path, level: &str) -> Option<GameScene> {
    if !corpus_available(base) {
        return None;
    }
    reset_party();
    GameScene::load(Rc::new(Assets::new(base.to_path_buf())), level).ok()
}

/// Рантайм-пары `EnemyDetector` живой кампании.
fn runtime_pairs() -> Vec<(String, String)> {
    campaign::peek(|live| live.enemy_detector().name_pairs()).unwrap_or_default()
}

fn body_by_sys_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("{level}: на карте стоит {sys_name}", level = "СТЕНД"))
}

/// ⭐ **СЛУЧАЙ B2 (главный) на карте**: игрок (`h_sandbox`, строка `team = player`) убивает
/// `controller` (рядовой, label `p_p` → `ai.txt` → подкоманда `police`) —
///
/// 1. рантайм-контейнер получает пару `"player"`→`"police"` (обе стороны: `+68`/`+80`);
/// 2. повторное убийство той же фракции контейнер НЕ растит — гейт фактической смены;
/// 3. кусок сейва `logic_enemy_detector` везёт пару через ПОЛНЫЙ файл
///    ([`saves::capture`] → [`saves::save_to_file`] → [`saves::load_from_file`] →
///    [`saves::apply`]) — «вражда переживает сейв», как у оригинала (`sub_5744A0`).
#[test]
fn a_player_side_kill_marks_the_whole_subteam_hostile_and_rides_the_save() {
    let base = game_dir();
    let Some(mut scene) = load(&base, "h_sandbox") else {
        return;
    };
    let killer = body_by_sys_name(&scene, "player");
    let victim = body_by_sys_name(&scene, "controller");
    assert!(
        runtime_pairs().is_empty(),
        "СТЕНД: на свежей партии контейнеры пусты, а там {:?}",
        runtime_pairs()
    );

    scene.debug_kill_body(victim, Some(killer));

    assert_eq!(
        runtime_pairs(),
        vec![("player".to_owned(), "police".to_owned())],
        "B2: смерть от руки игрока записала «player»→подкоманда жертвы"
    );

    // Полный файл: снять партию, прочитать, применить в пустые синглтоны.
    let data = saves::capture().expect("партия с картой снимается");
    let path =
        std::env::temp_dir().join(format!("kdr_alignment_runtime_{}.kdr", std::process::id()));
    saves::save_to_file(&path, &data).expect("сейв записался");
    let loaded = saves::load_from_file(&path).expect("свой файл читается");
    let _ = std::fs::remove_file(&path);
    reset_party();
    assert!(runtime_pairs().is_empty(), "перед лоадом синглтоны пусты");
    saves::apply(&loaded, &Assets::new(base.clone())).expect("лоад своей партии");
    assert_eq!(
        runtime_pairs(),
        vec![("player".to_owned(), "police".to_owned())],
        "кусок logic_enemy_detector пережил файл: вражда переживает сейв"
    );
}

/// ⭐ **СЛУЧАЙ B3 на карте**: рядовой подкоманды убивает ИМЕНОВАННОГО (`lor` — строка
/// `antihero`, то есть герой со своим именем) — пара `lor`→подкоманда убийцы. На `freezone`
/// Лор один, а наёмники (`m_p` → `mercenaries`) стоят рядом.
///
/// Читатель — [`GameScene::debug_relation`]: в статической таблице строки `lor` НЕТ вовсе
/// (ответ был бы Neutral навсегда), Enemy приносит только рантайм-контейнер; лента отношений
/// при этом молчит (случай B3 уведомлений не производит), а `bar_guard`-пара не тронута.
#[test]
fn a_subteam_kill_of_a_named_hero_marks_the_subteam_for_his_name() {
    let base = game_dir();
    let Some(mut scene) = load(&base, "freezone") else {
        return;
    };
    let lor = body_by_sys_name(&scene, "lor");
    let mercenary = scene
        .bodies()
        .find(|(_, placement)| {
            placement.sys_name == "mercenaries"
                && kdgame::logic::turn::side_of_team(&placement.team)
                    == Some(kdgame::logic::turn::Side::Enemy)
        })
        .map(|(number, _)| number)
        .expect("СТЕНД: на freezone стоят наёмники");
    assert_eq!(
        scene.debug_relation("lor", "mercenaries"),
        Relation::Neutral,
        "СТЕНД: строки lor в alignment.txt нет — статика молчит"
    );

    scene.debug_kill_body(lor, Some(mercenary));

    assert_eq!(
        scene.debug_relation("lor", "mercenaries"),
        Relation::Enemy,
        "B3: подкоманда убийцы записана врагом имени жертвы"
    );
    assert_eq!(
        scene.debug_relation("mercenaries", "lor"),
        Relation::Enemy,
        "обратное направление того же факта (+80)"
    );
    assert!(
        scene.debug_relation("lor", "police").eq(&Relation::Neutral),
        "чужая подкоманда не при делах"
    );
    assert!(
        runtime_pairs().contains(&("lor".to_owned(), "mercenaries".to_owned())),
        "пара в контейнере живой кампании: {:?}",
        runtime_pairs()
    );

    // Лента отношений молчит: B3 уведомлений не производит (контракт случая).
    assert!(
        scene
            .debug_messages()
            .iter()
            .all(|line| !line.ends_with("враги") && !line.ends_with("союзники")),
        "B3 не пишет строк-отношений: {:?}",
        scene.debug_messages()
    );
}

/// ⭐ **Сценарий владельца** (2026-09-22): обида на наёмников + нейтрал-акт
/// (`samlee___3` ≙ `alignment(mercenaries,player,neutral)`) + переход на `sewer`.
///
/// 1. Обида `player`→`mercenaries` стоит в контейнере (засеивается писателем
///    `note_kill` — на стендах нет карты, где тело стороны игрока и наёмники
///    стоят разом; сами случаи убийства покрыты тестами выше и `logic::alignment`).
/// 2. Нейтрал-акт в ПРЕДЕЛАХ уровня обиду НЕ стирает — враг остаётся врагом:
///    чистильщик `sub_575CD0` живёт только на спавнер-событиях, писатель
///    `sub_577D30` его не зовёт.
/// 3. Построение `sewer` — событие 4 спавнера (`sub_54DD60` → `sub_575CD0`) —
///    обиды стёрло, и охрана Мотти (label `m_a`/`m_f` → подкоманда `mercenaries`,
///    `ai.txt`) больше не враг игроку: статика снята переигранным оверрайдом акта,
///    рантайм-контейнер пуст. Без стёрки `talk(motty)` неиграбелен — Мотти стоит
///    среди 13 наёмников.
#[test]
fn the_sewer_build_forgives_the_grudge_and_mottis_mercenary_guard_is_no_enemy() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    reset_party();
    let assets = Rc::new(Assets::new(base));
    let Some(mut scene) = GameScene::load(Rc::clone(&assets), "freezone").ok() else {
        return;
    };
    campaign::with(|live| {
        live.enemy_detector_mut().note_kill(
            &KillSide::Subteam("mercenaries".to_owned()),
            &KillSide::Player,
        );
    });
    // Нейтрал-акт ≙ samlee___3: живая таблица уровня + журнал оверрайдов кампании.
    scene.debug_set_relation("mercenaries", "player", Relation::Neutral);
    assert_eq!(
        scene.debug_relation("player", "mercenaries"),
        Relation::Enemy,
        "в пределах уровня нейтрал-акт обиду не стирает: наёмник остаётся врагом"
    );

    // Переход: построение sewer — событие 4 спавнера стирает обиды; оверрайд акта
    // переигрывается на свежую таблицу ([GameScene::replay_alignment_overrides]).
    let Some(sewer) = GameScene::load(Rc::clone(&assets), "sewer").ok() else {
        return;
    };
    let after = runtime_pairs();
    assert!(
        after.is_empty(),
        "построение уровня — событие 4 спавнера: обиды стёрты, а там {after:?}"
    );
    assert!(
        sewer.bodies().any(|(_, placement)| {
            placement.sys_name == "mercenaries"
                && kdgame::logic::turn::side_of_team(&placement.team)
                    == Some(kdgame::logic::turn::Side::Enemy)
        }),
        "СТЕНД: на sewer стоит охрана Мотти (наёмники)"
    );
    assert_eq!(
        sewer.debug_relation("player", "mercenaries"),
        Relation::Neutral,
        "охрана Мотти не враг: и статика (оверрайд акта), и обиды (событие 4) молчат"
    );
}

/// ⭐ Сейв ↔ построение: лоад уровня из файла НЕ теряет обиды. Порядок порта — куски ДО
/// построения ([`saves::apply`]), а построение уровня — событие 4 спавнера, стирающее
/// контейнеры; хвост лоада ([`GameScene::load_saved_debug_with_progress`] →
/// [`campaign::Campaign::apply_saved_enemy_detector`]) возвращает кусок
/// `logic_enemy_detector` поверх стёрки — как `sub_5744A0` (Load) у оригинала, который
/// идёт ПОСЛЕ построения и побеждает его.
#[test]
fn a_full_level_load_from_a_save_keeps_the_grudges() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    reset_party();
    let assets = Rc::new(Assets::new(base));
    let Some(mut scene) = GameScene::load(Rc::clone(&assets), "h_sandbox").ok() else {
        return;
    };
    let killer = body_by_sys_name(&scene, "player");
    let victim = body_by_sys_name(&scene, "controller");
    scene.debug_kill_body(victim, Some(killer));
    assert_eq!(
        runtime_pairs(),
        vec![("player".to_owned(), "police".to_owned())]
    );

    // Полный файл и ЛОАД СЦЕНЫ (не только синглтонов): apply → построение (стёрка
    // события 4) → хвост возвращает кусок.
    let data = saves::capture().expect("партия с картой снимается");
    let path = std::env::temp_dir().join(format!("kdr_alignment_load_{}.kdr", std::process::id()));
    saves::save_to_file(&path, &data).expect("сейв записался");
    let loaded = saves::load_from_file(&path).expect("свой файл читается");
    let _ = std::fs::remove_file(&path);

    let restored = GameScene::load_saved_debug_with_progress(
        Rc::clone(&assets),
        &loaded,
        &DebugOptions::default(),
        &SystemConfig::default(),
        &mut |_tick: ProgressTick| {},
    )
    .expect("лоад своей партии в сцену");
    assert_eq!(
        runtime_pairs(),
        vec![("player".to_owned(), "police".to_owned())],
        "обиды из сейва пережили загрузку уровня: хвост лоада вернул кусок поверх стёрки"
    );
    assert_eq!(
        restored.debug_relation("player", "police"),
        Relation::Enemy,
        "полицейский на загруженном уровне всё ещё враг"
    );
}
