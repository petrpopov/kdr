//! Фракции-движок: «убийство игрока ссорит с фракцией НАВСЕГДА» — полный движковый сценарий.
//!
//! Контракт (переснят 2026-09-23, дока `docs/audit/recon-faction-relations-model.md`):
//! слот 1 `EnemyDetector` `sub_575330` (синглтон `dword_710E5C`, ctor `sub_573B50` подписан
//! кодом `3` шины менеджера) резолвит обе стороны смерти в ИМЕНА ФРАКЦИЙ — слот 3 контекста
//! подкоманды (`label → ai.txt → subteam`): Лор и рядовой боевик несут одно «syndicate»,
//! Тору-торговец — «trade_coalition». Пара имя↔имя уходит писателю `sub_577900 → sub_577840`
//! — ТОМУ ЖЕ конвейеру, что и скриптовый акт `alignment()`: ПОСТОЯННАЯ запись в таблицу
//! `alignment.txt` (переживает уровни и сейвы через `campaign::push_alignment`), строка
//! ленты «{X} - {Y} - враги» (`PrintForceRelationChange sub_510CB0`), `0x23`, событие 9.
//! Гейт «фактической смены»: убийство уже враждебной фракции молчит.
//!
//! Рантайм-контейнеры [`kdgame::logic::alignment::RuntimeEnemies`] (`this+68`/`this+80`,
//! чистильщик `sub_575CD0`) остаются для без-контекстных сущностей и как сейв-кусок
//! `logic_enemy_detector` — их инлайн-покрытие в `logic::alignment::tests`, стирка и
//! сейв-цикл — в тестах ниже.

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene, ProgressTick};
use kdgame::logic::alignment::KillSide;
use kdgame::logic::alignment::Relation;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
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
        .unwrap_or_else(|| panic!("СТЕНД: на карте стоит {sys_name}"))
}

/// Тело стороны игрока на уровнях, где игрок не шипнут: сюжетный герой (`tomas` на
/// freezone, `moru` на china_town) вербуется швом `debug_set_body_team` — той же
/// операцией слова, которой вербует оригинал ([`GameScene::debug_set_body_team`]).
fn player_side_body(scene: &mut GameScene, sys_name: &str) -> usize {
    let number = body_by_sys_name(scene, sys_name);
    assert!(
        scene.debug_set_body_team(number, kdgame::logic::registry::TEAM_PLAYER_SQUAD),
        "СТЕНД: {sys_name} на карте, вербовка прошла"
    );
    number
}

fn tape_has_line(scene: &GameScene, needle_a: &str, needle_b: &str) -> bool {
    scene
        .debug_messages()
        .iter()
        .any(|line| line.ends_with("враги") && line.contains(needle_a) && line.contains(needle_b))
}

/// ⭐ **ГЛАВНЫЙ СЛУЧАЙ на карте**: игрок убивает РЯДОВОГО фракции (freezone `soldier_b`,
/// label `s_a` → `ai.txt` → `syndicate`; сам `syndicate` на старте нейтрален игроку) —
///
/// 1. постоянная запись: `syndicate ↔ player` Enemy в ЖИВОЙ таблице (обе стороны),
///    рантайм-контейнер при этом ПУСТ — вражда живёт не в обидах;
/// 2. строка ленты «Синдикат - Игрок - враги» — конвейер писателя, как у акта;
/// 3. вражда переживает сейв-цикл (capture → файл → apply) — кусок alignment-оверрайдов
///    кампании;
/// 4. повторное убийство того же Синдиката (`soldier`) молчит — гейт фактической смены.
#[test]
fn a_player_kill_of_a_faction_soldier_enemies_the_whole_faction_forever() {
    let base = game_dir();
    let Some(mut scene) = load(&base, "freezone") else {
        return;
    };
    let killer = player_side_body(&mut scene, "tomas");
    let soldier_b = scene
        .bodies()
        .find(|(_, placement)| {
            placement.sys_name == "soldier_b"
                && kdgame::logic::turn::side_of_team(&placement.team)
                    == Some(kdgame::logic::turn::Side::Enemy)
        })
        .map(|(number, _)| number)
        .expect("СТЕНД: на freezone стоят боевики soldier_b (label s_a → syndicate)");
    assert_eq!(
        scene.debug_relation("syndicate", "player"),
        Relation::Neutral,
        "СТЕНД: syndicate нейтрален игроку с alignment.txt"
    );

    scene.debug_kill_body(soldier_b, Some(killer));

    assert_eq!(
        scene.debug_relation("syndicate", "player"),
        Relation::Enemy,
        "убийство рядового: вся фракция — враг, ПОСТОЯННО"
    );
    assert_eq!(
        scene.debug_relation("player", "syndicate"),
        Relation::Enemy,
        "писатель вызван дважды — обратное направление тоже"
    );
    assert!(
        runtime_pairs().is_empty(),
        "вражда НЕ в рантайм-обидах (стирались бы сменой карты), а там {:?}",
        runtime_pairs()
    );
    assert!(
        tape_has_line(&scene, "Синдикат", "Игрок"),
        "строка ленты «Синдикат - Игрок - враги» не напечатана: {:?}",
        scene.debug_messages()
    );

    // Сейв-цикл: вражда переживает файл — кусок alignment-оверрайдов кампании.
    let data = saves::capture().expect("партия с картой снимается");
    let path =
        std::env::temp_dir().join(format!("kdr_alignment_runtime_{}.kdr", std::process::id()));
    saves::save_to_file(&path, &data).expect("сейв записался");
    let loaded = saves::load_from_file(&path).expect("свой файл читается");
    let _ = std::fs::remove_file(&path);
    reset_party();
    assert!(runtime_pairs().is_empty(), "перед лоадом синглтоны пусты");
    saves::apply(&loaded, &Assets::new(base.clone())).expect("лоад своей партии");
    let after = campaign::peek(|live| {
        live.alignment_overrides().iter().any(|(a, b, r)| {
            (a.as_str() == "syndicate" && b.as_str() == "player"
                || a.as_str() == "player" && b.as_str() == "syndicate")
                && *r == Relation::Enemy
        })
    })
    .unwrap_or(false);
    assert!(after, "вражда syndicate↔player пережила сейв-файл");

    // Повторное убийство того же Синдиката молчит: гейт фактической смены. Считаем только
    // строки-отношения — смерть несёт и другие сообщения ленты (опыт, счётчики).
    let relation_lines = |scene: &GameScene| -> usize {
        scene
            .debug_messages()
            .iter()
            .filter(|line| line.ends_with("враги") && line.contains("Синдикат"))
            .count()
    };
    let lines_before = relation_lines(&scene);
    let soldier = scene
        .bodies()
        .find(|(_, placement)| {
            placement.sys_name == "soldier"
                && kdgame::logic::turn::side_of_team(&placement.team)
                    == Some(kdgame::logic::turn::Side::Enemy)
        })
        .map(|(number, _)| number)
        .expect("СТЕНД: на freezone стоит и soldier");
    scene.debug_kill_body(soldier, Some(killer));
    assert_eq!(
        relation_lines(&scene),
        lines_before,
        "уже враждебная фракция: новой строки-отношения нет"
    );
}

/// ⭐ **ГЕРОЙ — то же имя фракции**: игрок убивает `lor` (antihero, label `s_a` →
/// `syndicate`) — результат тот же, что у рядового: Синдикат враг навсегда. Раньше
/// (ошибка резолва `Named(sys_name)`) это молчало: «lor» нет в `alignment.txt`.
#[test]
fn a_player_kill_of_lor_enemies_the_syndicate_not_just_bar_guard() {
    let base = game_dir();
    let Some(mut scene) = load(&base, "freezone") else {
        return;
    };
    let killer = player_side_body(&mut scene, "tomas");
    let lor = body_by_sys_name(&scene, "lor");
    assert_eq!(
        scene.debug_relation("syndicate", "player"),
        Relation::Neutral
    );

    scene.debug_kill_body(lor, Some(killer));

    assert_eq!(
        scene.debug_relation("syndicate", "player"),
        Relation::Enemy,
        "имя жертвы — «syndicate» (слот 3 контекста), а не «lor»: писатель резолвится"
    );
    assert!(
        tape_has_line(&scene, "Синдикат", "Игрок"),
        "«Синдикат - Игрок - враги» в ленте: {:?}",
        scene.debug_messages()
    );
}

/// ⭐ **ТОРГОВЕЦ + ВЫКУП (сценарий владельца, china_town)**: игрок убивает `toru`
/// (`Section::Traders`, сторона `8`, label `tc_f` → `trade_coalition`) — Коалиция враг;
/// акт-эквивалент выкупа (`alignment(trade_coalition,player,neutral)` ≙ `samlee___5a`)
/// снимает вражду обратно. Раньше торговцы отсекались по секции — «отношения не менялись».
#[test]
fn killing_toru_the_trader_enemies_the_coalition_and_the_buyback_neutralises_it() {
    let base = game_dir();
    let Some(mut scene) = load(&base, "china_town") else {
        return;
    };
    let killer = player_side_body(&mut scene, "moru");
    let toru = body_by_sys_name(&scene, "toru");
    assert_eq!(
        scene.debug_relation("trade_coalition", "player"),
        Relation::Neutral,
        "СТЕНД: коалиция нейтральна игроку с alignment.txt"
    );

    scene.debug_kill_body(toru, Some(killer));

    assert_eq!(
        scene.debug_relation("trade_coalition", "player"),
        Relation::Enemy,
        "торговец — полноценная сторона: смерть Тору ссорит с Коалицией"
    );
    assert!(
        tape_has_line(&scene, "Торговая коалиция", "Игрок"),
        "строка ленты о Коалиции: {:?}",
        scene.debug_messages()
    );

    // Выкуп ≙ samlee___5a on success: alignment(trade_coalition,player,neutral).
    scene.debug_set_relation("trade_coalition", "player", Relation::Neutral);
    assert_eq!(
        scene.debug_relation("trade_coalition", "player"),
        Relation::Neutral,
        "выкуп снял ПОСТОЯННУЮ вражду — квест снова играбелен"
    );
}

/// ⭐ **Уже враждебная фракция молчит** (h_sandbox `controller`, label `p_p` → `police`;
/// `police` — враг игроку прямо из `alignment.txt`): гейт фактической смены — ни записи,
/// ни строки ленты, ни рантайм-пары. Это же — форма для «полицию убивал много раз».
#[test]
fn a_kill_of_an_already_hostile_faction_is_silent() {
    let base = game_dir();
    let Some(mut scene) = load(&base, "h_sandbox") else {
        return;
    };
    let killer = body_by_sys_name(&scene, "player");
    let controller = body_by_sys_name(&scene, "controller");
    assert_eq!(
        scene.debug_relation("police", "player"),
        Relation::Enemy,
        "СТЕНД: полиция — враг игроку с самого alignment.txt"
    );

    scene.debug_kill_body(controller, Some(killer));

    assert!(
        runtime_pairs().is_empty(),
        "повторная вражда не пишется никуда: {:?}",
        runtime_pairs()
    );
    assert!(
        !tape_has_line(&scene, "Полиция", "Игрок"),
        "гейт фактической смены: строки нет: {:?}",
        scene.debug_messages()
    );
}

/// ⭐ **NPC убил NPC**: наёмник (`m_p` → `mercenaries`) убивает Лора (`s_a` →
/// `syndicate`) — имя↔имя, ПОСТОЯННАЯ вражда фракций `syndicate ↔ mercenaries`
/// + строка ленты. Раньше это писало рантайм-пару «lor→mercenaries», которой ни один
/// рядовой не спросил бы.
#[test]
fn a_subteam_kill_of_a_named_hero_enemies_the_two_factions() {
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
        scene.debug_relation("syndicate", "mercenaries"),
        Relation::Neutral
    );

    scene.debug_kill_body(lor, Some(mercenary));

    assert_eq!(
        scene.debug_relation("syndicate", "mercenaries"),
        Relation::Enemy,
        "обе стороны — имена фракций: вражда пары навсегда"
    );
    assert_eq!(
        scene.debug_relation("mercenaries", "syndicate"),
        Relation::Enemy
    );
    assert!(
        runtime_pairs().is_empty(),
        "постоянная таблица, не рантайм-обиды: {:?}",
        runtime_pairs()
    );
    assert!(
        tape_has_line(&scene, "Синдикат", "Мутанты"),
        "«Синдикат - Мутанты - враги» в ленте: {:?}",
        scene.debug_messages()
    );
}

/// ⭐ **Стирка обид + реплей оверрайдов** (сценарий владельца 2026-09-22 в новой рамке):
/// рантайм-обиды теперь приносит только сейв-кусок `logic_enemy_detector` (оригинал его
/// пишет/читает, `sub_5744A0`); засев напрямую — как лоад сейва.
///
/// 1. Обида `player`→`mercenaries` стоит; нейтрал-акт (`samlee___3` ≙
///    `alignment(mercenaries,player,neutral)`) в ПРЕДЕЛАХ уровня её НЕ стирает —
///    чистильщик `sub_575CD0` живёт только на спавнер-событиях, писатель `sub_577D30`
///    его не зовёт.
/// 2. Построение `sewer` — событие 4 спавнера — обиды стёрло; статика снята
///    переигранным оверрайдом акта. Без стёрки `talk(motty)` неиграбелен — Мотти стоит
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

/// ⭐ Сейв ↔ построение: лоад уровня из файла НЕ теряет рантайм-обиды. Порядок порта —
/// куски ДО построения ([`saves::apply`]), а построение уровня — событие 4 спавнера,
/// стирающее контейнеры; хвост лоада ([`GameScene::load_saved_debug_with_progress`] →
/// [`campaign::Campaign::apply_saved_enemy_detector`]) возвращает кусок
/// `logic_enemy_detector` поверх стёрки — как `sub_5744A0` (Load) у оригинала, который
/// идёт ПОСЛЕ построения и побеждает его. Обида засеивается напрямую: после переснятия
/// контракта фракционные убийства пишут статическую таблицу, а этот кусок у порта
/// наполняет только сейв.
#[test]
fn a_full_level_load_from_a_save_keeps_the_grudges() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    reset_party();
    let assets = Rc::new(Assets::new(base));
    let Some(scene) = GameScene::load(Rc::clone(&assets), "h_sandbox").ok() else {
        return;
    };
    drop(scene);
    campaign::with(|live| {
        live.enemy_detector_mut()
            .note_kill(&KillSide::Subteam("police".to_owned()), &KillSide::Player);
    });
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

/// ⭐ п.12-хвост (б) аудита (§A4, гипотеза про Стрима): вражда Стрима на штурме
/// `command` включается ТОЛЬКО квестовым актом — провальные ветки `_syndicate.act`
/// (`alignment(player,syndicate,enemy)` у syndicate_6/8/9a failure/failons и strigger
/// `kill_deny`). База ([ДАН] `alignment.txt`): enemies синдиката = `police
/// trade_coalition`, враги игрока = `police mercenaries army s_service crusader` —
/// пары player↔syndicate в базе НЕТ. `command.txt` ставит `stream` (label `s_f` →
/// `ai.txt` → subteam `syndicate`) со словом `enemy` — это СТОРОНА ХОДА, не вражда:
/// hostility решает граф ([ДИЗ sub_5767A0]), не байт команды.
///
/// Тракт до «EnemyDetector» порта: (1) чистый прогон — Стрим НЕ враг: нейтральность
/// честная, данными (гипотеза аудита «акты не проведены → нет боя» — ПОВЕДЕНИЕ
/// ОРИГИНАЛА, не баг порта); (2) акт дословной строкой провальной ветки на ЖИВОЙ карте
/// command переворачивает отношение и доводит его до ПАРНОГО вопроса тел
/// (`debug_hostile_between` ≙ `sub_5767A0`); (3) свежая загрузка command реплеит
/// оверрайд журнала кампании поверх свежего `alignment.txt` — вражда переживает
/// перезаход (постоянная таблица `+40`/`+52` менеджера у порта — это `Alignment` +
/// журнал `campaign.alignment_overrides`, рантайм-обиды `+68/+80/+92` —
/// `RuntimeEnemies`; «1 из 4 карт» аудита и значит, что четвёртый контейнер не держится —
/// но на шипнутых данных эта ветка почти мертва, recon-faction-relations §2).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты command ×3 ≈ 17 с), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_command_assault_stream_turns_enemy_through_the_syndicate_act() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    reset_party();
    let assets = Rc::new(Assets::new(base));

    // (1) Чистый прогон: шипнутая кампания, на command НЕТ ни одного триггера
    // ([ДАН] grep context(command) по acts — пусто), отношение стартовое.
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "command") else {
        return;
    };
    let stream = body_by_sys_name(&scene, "stream");
    assert_eq!(
        scene.body(stream).subteam,
        "syndicate",
        "СТЕНД: label s_f → ai.txt → syndicate ([ДАН] command.txt/ai.txt)"
    );
    let watcher = player_side_body(&mut scene, "husky");
    assert_eq!(
        scene.debug_relation("player", "syndicate"),
        Relation::Neutral,
        "чистый прогон: базовый alignment.txt пару не врагует"
    );
    assert!(
        !scene.debug_hostile_between(watcher, stream),
        "чистый прогон: Стрим на штурме НЕ враг игроку — пока акт не проведён, боя нет \
         и у оригинала"
    );

    // (2) Акт провальной ветки — дословно syndicate_6 failure. Context-триггер
    // вооружается на РЕБРЕ входа в карту (установка кампании ПОСЛЕ загрузки опоздала бы
    // к краю — проверено прогоном), поэтому сброс и установка ДО загрузки штурма.
    drop(scene);
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "s6.act".to_owned(),
        b"strigger s6_failed = context(command,0) : \
          alignment(player,syndicate,enemy) & alignment(player,bar_guard,enemy).\n"
            .to_vec(),
    )]));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "command") else {
        return;
    };
    // Контекстный край обрабатывается кадрами насоса кампании (как run_frames у C4).
    for _ in 0..20 {
        scene.debug_pump_campaign(std::time::Duration::from_millis(1000 / 30));
    }
    let stream = body_by_sys_name(&scene, "stream");
    let watcher = player_side_body(&mut scene, "husky");
    assert_eq!(
        scene.debug_relation("player", "syndicate"),
        Relation::Enemy,
        "акт провальной ветки перевернул отношение на карте штурма"
    );
    assert!(
        scene.debug_hostile_between(watcher, stream),
        "вражда дошла до парного вопроса тел: Стрим враг бойцу игрока (реакция/бой возможны)"
    );
    assert!(
        tape_has_line(&scene, "Синдикат", "Игрок"),
        "лента отношений несёт строку вражды: {:?}",
        scene.debug_messages()
    );

    // (3) Перезаход: свежая таблица + реплей журнала кампании.
    drop(scene);
    let Ok(mut next) = GameScene::load(Rc::clone(&assets), "command") else {
        return;
    };
    let stream = body_by_sys_name(&next, "stream");
    let watcher = player_side_body(&mut next, "husky");
    assert_eq!(
        next.debug_relation("player", "syndicate"),
        Relation::Enemy,
        "оверрайд реплеен поверх свежего alignment.txt перезахода"
    );
    assert!(
        next.debug_hostile_between(watcher, stream),
        "после перезахода Стрим всё ещё враг"
    );
}
