//! KDR-147 P9: сейв/лоад — критерий приёмки P1 из проекта сейвов
//! (`docs/superpowers/specs/2026-09-20-saves-design.md` §6).
//!
//! Волна 1: квест-часть — `runtime::reset` + `campaign::reset` + пересборка реестра
//! обычным путём из тех же источников. Состав — §1.3/§2.1: Trigger.fired, Counter.value,
//! Cond-узлы, Quest (6 полей), Task (3 поля + watched eliminate + condition_owned),
//! пул новостей с прочтённостью, QuestLog/дневник со штампом, зеркала мира, кампания
//! (кусок `logic_spawner` + отношения); кошелёк, справочник и реестр карт — раунд-трипом
//! через файл.
//!
//! Волна 2: ПОЛНЫЙ МИР на реальной карте (`h_house`) — тела ([`SaveBody`]-раскладка
//! реестра), Kills, память дверей, генератор, кольцо ходов, отряд (вербовка, приёмка 3),
//! прилавок, камера, пол; гейт «мир осел» на [`GameScene::snapshot`]; загрузка —
//! [`GameScene::load_saved_debug_with_progress`] (синглтоны до постройки, перезапись
//! поверх свежей сборки — §2.3/§5). UI-слоты, F5/F9, `-load` — волна 3 (§7 плана).

use kdgame::logic::alignment::Relation;
use kdgame::logic::campaign::{self, Campaign};
use kdgame::logic::handbook::{self, Handbook};
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::saves::{PolSaveError, SavePol};
use kdgame::logic::pol::task::TaskKind;
use kdgame::logic::pol::world::NoWorld;
use kdgame::logic::saves::{
    self, SaveAlignment, SaveData, SaveError, SaveHandbook, SaveLevels, SavePurse, SaveSlot,
};
use kdgame::logic::table::Table;
use kdgame::shell::Assets;
use std::path::{Path, PathBuf};

/// Seconds per frame — больше игрового, чтобы мгновенные акты гарантированно доиграли.
const DT: f32 = 0.5;

/// Кампания-проба: покрывает поимённые (counters, triggers) и поиндексные (conditions,
/// quests, tasks) куски сейва, новости, дневник и eliminate-наблюдаемые.
const PROBE: &str = "\
counter nturns;
counter salary;
counter wiped;
quest moru_job = task: talk(moru); end_task: talk(moru); holder: moru;.
strigger start_game = context(h_house,0) & hero(husky) : inc(nturns) | addrec(one_manual_q, one_manual_h, one_manual_e);
strigger news_flash = on_talk(samlee) : add_news(news_01_rt) | add(salary, 250);
strigger wipe = on_talk(bartolomiu) & completed(eliminate(guards,h_house)) : inc(wiped);
strigger onemore = on_talk(moru) : inc(nturns);";

/// Мини-`news.txt` в shipped-формате (ASCII-канал — CP1251 совпадает с ASCII), то, что
/// тест подкладывает вместо таблицы из игрового каталога
/// ([`PolRuntime::debug_set_news_table`]).
const NEWS: &str = "sys_name\tepisode\tphase\tchannel\timage\r\n\
                    news_01_rt\t0\t0.1.2.3\tRT16\tnews_01_rt\r\n";

/// Офлайн-ассеты: кампания ставится `install`-ом из источников, лоад их не читает.
fn assets() -> Assets {
    Assets::new(PathBuf::from("kdr-parity-saves-offline"))
}

fn probe_runtime() -> PolRuntime {
    let mut runtime =
        PolRuntime::from_sources(vec![("probe.act".to_owned(), PROBE.as_bytes().to_vec())]);
    runtime.debug_set_news_table(Table::parse("news.txt", NEWS.as_bytes()).expect("parse"));
    runtime
}

/// Прокачать живой рантайм текущего потока. Кампания уже установлена `install`-ом,
/// поэтому `with` не пойдёт за настоящей — ассеты в этом тесте не читаются никогда.
fn drive(body: impl FnOnce(&mut PolRuntime)) {
    let assets = assets();
    runtime::with(&assets, body);
}

/// Догнать очередь актов до покоя — мир «осел», можно снимать сейв (гейт §4 проекта).
fn settle() {
    drive(|runtime| {
        for _ in 0..200 {
            runtime.tick(DT, &mut NoWorld);
            if runtime.queue().is_empty() {
                return;
            }
        }
        panic!("акт-очередь не опустела за 200 кадров");
    });
}

fn talk(who: &str) {
    drive(|runtime| {
        runtime.talk(who, &mut |_item| false);
    });
    settle();
}

fn quest_state(name: &str) -> Option<QuestState> {
    runtime::peek(|runtime| runtime.registry().quest_state(name)).flatten()
}

fn counter(name: &str) -> Option<i32> {
    runtime::peek(|runtime| runtime.counter(name)).flatten()
}

/// Живое eliminate-наблюдаемое — список и есть счётчик задачи (⭐ TD-Q05b, `+60`).
fn watched_eliminate() -> Vec<String> {
    runtime::peek(|runtime| {
        runtime
            .registry()
            .task_nodes()
            .iter()
            .find(|node| matches!(node.kind, TaskKind::Eliminate { .. }))
            .map(|node| node.watched().to_vec())
    })
    .flatten()
    .unwrap_or_default()
}
/// Отметки `fired` одноразовых триггеров поимённо — то, что сейв восстанавливает.
fn fired_marks(names: &[&str]) -> Vec<(String, bool)> {
    runtime::peek(|runtime| {
        names
            .iter()
            .copied()
            .filter_map(|name| {
                runtime
                    .registry()
                    .trigger_by_name(name)
                    .map(|id| (name.to_owned(), runtime.registry().trigger(id).fired))
            })
            .collect()
    })
    .expect("probe runtime installed")
}

/// Живая кампания из шапки теста: уровень объявлен, одноразовые сработали, квест закрыт,
/// eliminate опустел, новость в пуле и прочитана, дневник со штампом, кампания пофазена.
fn live_campaign() {
    runtime::reset();
    campaign::reset();
    runtime::install(probe_runtime());

    drive(|runtime| {
        // Вход на уровень: start_game (поимённый одноразовый) + eliminate-задача на своём.
        runtime.enter_level("h_house", 0, &["husky".to_owned()]);
    });
    settle();
    drive(|runtime| {
        // eliminate: тело группы спавнится и уничтожается — 1→0 из непустого завершает.
        runtime.eliminate_spawn("guard_a", "guards");
        runtime.eliminate_destroy("guard_a");
    });
    // Разговоры: новость, квест (два разговора, как у parity_new_game_reset), зачистка.
    talk("samlee");
    talk("moru");
    talk("moru");
    talk("bartolomiu");
    drive(|runtime| {
        // Прочитанность (⭐ TD-J03) — тоже живое состояние.
        runtime.news_mark_shown(0);
        runtime.journal_mark_shown(1, 2);
    });
    // Кампания: фаза, отношение, запрет уровня, ожидаемый вход.
    campaign::with(|campaign| {
        campaign.set_phase(2);
        campaign.push_alignment("guards", "player", Relation::Enemy);
        campaign.set_level_enabled("freezone", false);
        campaign.change_level("china_town", Some("h_house"));
    });
}

/// Полный [`SaveData`] волны 1: живая кампания + PoL из синглтонов; кошелёк, справочник
/// и реестр карт — напрямую (их владелец — сцена, снимок со сцены — волна 2; формат файла
/// раунд-трипит их уже сейчас).
fn full_save_data() -> SaveData {
    let mut data = saves::capture().expect("live campaign");
    data.purse = Some(SavePurse {
        amount: 777,
        enabled: true,
    });
    data.handbook = Some(SaveHandbook {
        forces: vec![handbook::Node {
            sys_name: "sindikat".to_owned(),
            type_mask: 0,
            flags: handbook::UNREAD,
        }],
        things: vec![
            handbook::Node {
                sys_name: "ak74".to_owned(),
                type_mask: handbook::thing_mask::WEAPON,
                flags: handbook::UNREAD,
            },
            handbook::Node {
                sys_name: "medikit".to_owned(),
                type_mask: handbook::thing_mask::MEDIKIT,
                flags: 0,
            },
        ],
        entities: vec![],
    });
    data.levels_visited = Some(SaveLevels {
        visited: vec!["h_house".to_owned()],
        navigation_dirty: true,
    });
    data
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("kdr-parity-saves");
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

// ---------------------------------------------------------------------------
// критерий P1 волны 1: сохранить → сброс → загрузить → ВСЁ состояние равно
// ---------------------------------------------------------------------------

#[test]
fn campaign_state_survives_save_load_reset() {
    live_campaign();

    // -- снять и записать в temp-файл --------------------------------------
    let data = full_save_data();
    let pol_before: SavePol = data.pol.clone().expect("pol chunk saved");
    let campaign_before = data.campaign.clone().expect("campaign chunk saved");
    let path = temp_dir().join("save0.kdr");
    saves::save_to_file(&path, &data).expect("write");

    // -- «новый процесс»: снести оба синглтона ------------------------------
    runtime::reset();
    campaign::reset();
    assert_eq!(counter("nturns"), None, "после сброса кампании нет");
    assert_eq!(quest_state("moru_job"), None);

    // -- загрузка: пересборка реестра обычным путём + перезапись (решение (а)) --
    runtime::install(probe_runtime());
    let loaded = saves::load_from_file(&path).expect("read back");
    saves::apply(&loaded, &assets()).expect("pol chunks match the rebuilt registry");

    // Шапка выжила (уровень в шапке — зеркало current_level кампании; волна 2 возьмёт
    // его со сцены, у probe-кампании без таблицы уровней он пуст).
    assert_eq!(loaded.header, data.header, "шапка не тронута раунд-трипом");
    assert_eq!(loaded.header.magic, *b"KDRSAVE");

    // Куски, которых у волны 1 ещё нет, читаются из файла как были (типы волны 2).
    assert_eq!(
        loaded.purse,
        Some(SavePurse {
            amount: 777,
            enabled: true
        })
    );
    assert_eq!(
        loaded.handbook.as_ref().expect("handbook").things.len(),
        2,
        "справочник: раунд-трип порядка головы-списка"
    );
    assert_eq!(
        loaded.levels_visited,
        Some(SaveLevels {
            visited: vec!["h_house".to_owned()],
            navigation_dirty: true,
        })
    );

    // ⭐ ГЛАВНОЕ: снимок живого рантайма после лоада равен снимку ДО сохранения —
    // поимённые счётчики/триггеры, поиндексные условия/квесты/задачи (включая пустой
    // watched eliminate), дневник со штампом, новости с прочтённостью, зеркала, talks.
    let pol_after = runtime::peek(PolRuntime::snapshot).expect("restored");
    assert_eq!(pol_after, pol_before, "всё живое состояние PoL равно");

    // Кампания — тоже поимённо.
    assert_eq!(
        campaign::peek(Campaign::saved),
        Some(campaign_before),
        "кусок logic_spawner + отношения равны"
    );

    // Точечные чтения того же состояния — как их увидит игрок.
    assert_eq!(
        counter("nturns"),
        Some(2),
        "старт-сцена + первый разговор с moru (одноразовый onemore)"
    );
    assert_eq!(
        counter("salary"),
        Some(250),
        "акт add(salary, 250) разговором с samlee"
    );
    assert_eq!(counter("wiped"), Some(1), "eliminate 1→0 закрыл условие");
    assert_eq!(
        quest_state("moru_job"),
        Some(QuestState::Completed),
        "квест закрыт двумя разговорами до сейва"
    );
    assert_eq!(
        watched_eliminate(),
        Vec::<String>::new(),
        "watched eliminate: 1→0 из непустого — счётчик живёт списком"
    );
    assert_eq!(runtime::peek(|runtime| runtime.news().len()), Some(1));
    assert_eq!(
        runtime::peek(|runtime| runtime.news().items()[0].shown),
        Some(true),
        "прочтённость новости пережила сейв"
    );
    assert_eq!(
        runtime::peek(|runtime| runtime.journal().len()),
        Some(1),
        "дневник: ключ addrec на месте"
    );
    assert_eq!(
        runtime::peek(|runtime| runtime.journal_stamp()),
        Some(2),
        "штамп dword_710F24: один addrec = два Add"
    );

    std::fs::remove_file(&path).ok();
}

// ---------------------------------------------------------------------------
// тест-приёмка 2 проекта: strigger не переигрывается
// ---------------------------------------------------------------------------

#[test]
fn a_fired_one_shot_stays_fired_and_is_not_replayed() {
    live_campaign();
    assert_eq!(
        counter("nturns"),
        Some(2),
        "старт-сцена + один разговор (предусловие)"
    );

    let data = saves::capture().expect("live campaign");
    let path = temp_dir().join("strigger.kdr");
    saves::save_to_file(&path, &data).expect("write");

    runtime::reset();
    campaign::reset();
    runtime::install(probe_runtime());
    let loaded = saves::load_from_file(&path).expect("read back");
    saves::apply(&loaded, &assets()).expect("apply");

    // `fired` восстановлен: одноразовые триггеры остались сработавшими.
    let marks = fired_marks(&["start_game", "news_flash", "wipe", "onemore"]);
    assert!(
        marks.iter().all(|(_, fired)| *fired),
        "все четыре одноразовых должны остаться сработавшими: {marks:?}"
    );

    // Тот же ход ПОСЛЕ лоада: старт-триггер и onemore молчат, addrec не дублируется —
    // «сцена не проигрывается второй раз» (В3 recon-revisit-phase-and-one-shot-triggers).
    drive(|runtime| {
        runtime.enter_level("h_house", 0, &["husky".to_owned()]);
    });
    settle();
    talk("moru");
    talk("moru");
    assert_eq!(
        counter("nturns"),
        Some(2),
        "strigger из сейва не переигрался: ни старт-сцена, ни разговоры не повторились"
    );
    assert_eq!(
        runtime::peek(|runtime| runtime.journal().len()),
        Some(1),
        "addrec не исполнился второй раз: дубликата в дневнике нет"
    );

    std::fs::remove_file(&path).ok();
}

// ---------------------------------------------------------------------------
// тест-приёмка 5 проекта: чужой файл — отказ, без паники
// ---------------------------------------------------------------------------

#[test]
fn a_wrong_version_file_is_refused_without_panicking() {
    live_campaign();
    let dir = temp_dir();

    // Сейв с чужой версией формата — гейт версии, ≙ `Wrong save version` (sub_427870).
    let mut data = full_save_data();
    data.header.format_version = 999;
    let path = dir.join("future.kdr");
    saves::save_to_file(&path, &data).expect("write");
    match saves::load_from_file(&path) {
        Err(SaveError::WrongVersion { found }) => assert_eq!(found, 999),
        other => panic!("ожидался гейт версии, получено: {other:?}"),
    }
    std::fs::remove_file(&path).ok();

    // Мусор вместо сейва — тоже отказ, без паники.
    let junk = dir.join("junk.kdr");
    std::fs::write(&junk, b"not a save at all").expect("write junk");
    assert!(matches!(
        saves::load_from_file(&junk),
        Err(SaveError::Format(_) | SaveError::BadMagic)
    ));
    std::fs::remove_file(&junk).ok();

    // Пустой слот: отказ без паники, ≙ гейт пустого имени `sub_47E850`.
    assert!(matches!(
        saves::load_from_file(dir.join("missing.kdr")),
        Err(SaveError::Io(_))
    ));
}

// ---------------------------------------------------------------------------
// сейв от другой кампании не смешивается с пересобранным реестром
// ---------------------------------------------------------------------------

#[test]
fn a_save_of_another_campaign_is_refused_by_index_lengths() {
    live_campaign();
    let data = saves::capture().expect("live campaign");

    // Свежая кампания с ДРУГИМ набором объявлений: поиндексные куски не сойдутся.
    runtime::reset();
    campaign::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "other.act".to_owned(),
        b"counter other;".to_vec(),
    )]));
    let error = saves::apply(&data, &assets()).expect_err("длины не сходятся");
    assert_eq!(
        error,
        PolSaveError::Conditions {
            saved: data.pol.as_ref().expect("pol").conditions.len(),
            registry: 0,
        },
        "первым расходится поиндексный кусок условий"
    );
}

// ---------------------------------------------------------------------------
// слоты и владельцы-сцена как типы (снимок со сцены — волна 2)
// ---------------------------------------------------------------------------

#[test]
fn slot_names_inherit_the_original_strings() {
    assert_eq!(SaveSlot::Zero.original_name(), "save0");
    assert_eq!(SaveSlot::One.original_name(), "save1");
    assert_eq!(SaveSlot::Quick.original_name(), "os_quicksave");
    assert_eq!(SaveSlot::Quick.file_name(), "quicksave.kdr");
    let path = saves::slot_path(Path::new("/game"), SaveSlot::One);
    assert_eq!(path, PathBuf::from("/game/saves/save1.kdr"));
}

#[test]
fn purse_and_handbook_round_trip_through_their_snapshot_types() {
    // Кошелёк: «сырое» значение + переключатель, тихая перезапись.
    let mut purse = kdgame::logic::trade::Purse::new();
    purse.set(123);
    let saved = purse.saved();
    assert_eq!(
        saved,
        SavePurse {
            amount: 123,
            enabled: true
        }
    );

    let mut purse = kdgame::logic::trade::Purse::with_switch(5, false);
    purse.apply_saved(&saved);
    assert_eq!(
        purse.amount(),
        123,
        "после лоада деньги включены и равны 123"
    );

    // Справочник: архив целиком, в порядке головы-списка, с прочтённостью.
    let mut handbook = Handbook::new();
    assert!(
        handbook.add_info(handbook::Side::Things, "ak74", handbook::thing_mask::WEAPON),
        "первое добавление кладёт запись"
    );
    assert!(
        !handbook.add_info(handbook::Side::Things, "ak74", handbook::thing_mask::WEAPON),
        "дубль — no-op, как в оригинале"
    );
    let saved = handbook.saved();
    let mut restored = Handbook::new();
    restored.apply_saved(&saved);
    assert_eq!(restored, handbook, "справочник равен после перезаписи");
    assert_eq!(
        saved.things[0].sys_name, "ak74",
        "nodes[0] — свежайшая запись (порядок головы-списка)"
    );
}

#[test]
fn alignment_codes_survive_the_snapshot() {
    // Код оригинала: нейтрально 0, враг 1, друг 2 — туда и обратно.
    let alignment = SaveAlignment {
        first: "guards".to_owned(),
        second: "player".to_owned(),
        relation: Relation::Enemy.code(),
    };
    assert_eq!(alignment.relation, 1);
    assert_eq!(
        Relation::from_code(alignment.relation),
        Some(Relation::Enemy)
    );
    assert_eq!(Relation::from_code(3), None, "чужой код не молчит");
}

// ---------------------------------------------------------------------------
// ⭐ KDR-147 P9 волна 2: полный мир — реальные ассеты, обычный вход + перезапись
// ---------------------------------------------------------------------------

mod world {
    use super::{probe_runtime, temp_dir};
    use kdgame::core::config::SystemConfig;
    use kdgame::level::entities;
    use kdgame::level::scene::{DebugOptions, GameScene, PickUp, ProgressTick};
    use kdgame::logic::campaign::{self};
    use kdgame::logic::carried::Carried;
    use kdgame::logic::door_memory;
    use kdgame::logic::kills;
    use kdgame::logic::pol::quest::QuestState;
    use kdgame::logic::pol::runtime::{self};
    use kdgame::logic::pol::world::ScriptWorld;
    use kdgame::logic::saves::{self, SaveData, SaveSlot};
    use kdgame::logic::squad::{self};
    use kdgame::shell::Assets;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    /// Реальные ассеты игры — как у parity_campaign_state/parity_new_game_reset.
    fn real_assets() -> Rc<Assets> {
        Rc::new(Assets::new(
            std::env::var_os("KDR_GAME_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")),
        ))
    }

    /// «Новый процесс»: все синглтоны запуска снесены — то же, что перезапуск у оригинала
    /// (§6 проекта: швы тестов волн 2–3).
    fn reset_process() {
        runtime::reset();
        campaign::reset();
        kills::reset_for_tests();
        door_memory::reset_for_tests();
        entities::reset_for_tests();
        squad::roster::reset();
    }

    /// Обычный вход на карту (плюс probe-кампания из шапки файла — квест и триггер).
    fn usual_entry(assets: &Rc<Assets>) -> GameScene {
        runtime::install(probe_runtime());
        GameScene::load(Rc::clone(assets), "h_house").expect("реальный h_house")
    }

    /// Догнать очередь актов сцены до покоя — мир «осел» (гейт §4).
    fn settle_scene(scene: &mut GameScene) {
        for _ in 0..200 {
            scene.debug_pump_campaign(std::time::Duration::from_millis(50));
            if runtime::peek(|rt| rt.queue().is_empty()) == Some(true) {
                return;
            }
        }
        panic!("акт-очередь не опустела за 200 кадров");
    }

    /// Разговор с `who` через живую кампанию сцены — probe-акты применяются кадром.
    fn talk_to(assets: &Assets, scene: &mut GameScene, who: &str) {
        runtime::with(assets, |rt| {
            rt.talk(who, &mut |_item| false);
        });
        settle_scene(scene);
    }

    /// Загрузка из сейва: тот же файл, те же опции — детерминированный второй прогон.
    fn load_saved(assets: &Rc<Assets>, data: &SaveData) -> GameScene {
        GameScene::load_saved_debug_with_progress(
            Rc::clone(assets),
            data,
            &DebugOptions::default(),
            &SystemConfig::default(),
            &mut |_tick: ProgressTick| {},
        )
        .expect("лоад из сейва — обычный вход + перезапись")
    }

    #[test]
    fn p1_full_world_survives_save_load_into_a_fresh_scene() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);

        // -- мутируем мир ровно по списку P1 -----------------------------------
        // квест: два разговора с moru закрывают probe-квест moru_job
        // (те же два разговора, что в parity_new_game_reset и в волне 1).
        talk_to(&assets, &mut scene, "moru");
        talk_to(&assets, &mut scene, "moru");
        assert_eq!(
            runtime::peek(|rt| rt.registry().quest_state("moru_job")),
            Some(Some(QuestState::Completed)),
            "квест закрыт до сейва (предусловие)"
        );
        // деньги в кошелёк (кусок logic_money).
        ScriptWorld::give_money(&mut scene, 1234);
        // убить чужое тело — запись уходит из реестра, счётчик и полка остаются.
        let snapshot = scene.debug_snapshot();
        let victim = snapshot
            .bodies
            .iter()
            .find(|body| !body.is_gone && body.team != "player" && body.hp.is_some())
            .map(|body| body.number)
            .expect("на h_house есть чужое живое тело");
        scene.debug_kill_body(victim, None);
        let soldier = snapshot.selected.expect("вход сам выделил бойца");
        // открыть дверь клик-трактом (только он пишет память кампании, KDR-132):
        // боец ИДЁТ к двери, вскрытие — по прибытии (KDR-85). Дорогу перебивают
        // замеченные враги (KDR-83) и нехватка ОД — как живой игрок, повторяем
        // приказ, пока память дверей не запишет открытие.
        scene.debug_set_current_mp(soldier, 1000);
        let mut opened = false;
        for _ in 0..20 {
            assert!(
                scene.debug_use_object("door05") || scene.debug_click_object("door05"),
                "дверь door05 на h_house обязана кликнуться"
            );
            for _ in 0..4000 {
                scene.debug_advance_movement(std::time::Duration::from_millis(50));
                scene.debug_pump_campaign(std::time::Duration::from_millis(50));
                if door_memory::level_snapshot("h_house")
                    .doors
                    .get("door05")
                    .copied()
                    == Some(true)
                {
                    opened = true;
                    break;
                }
                if scene.debug_active_route().is_empty() {
                    break;
                }
            }
            if opened {
                break;
            }
        }
        assert!(opened, "подход до двери не дошёл за отведённые кадры");
        assert!(
            door_memory::level_snapshot("h_house")
                .doors
                .get("door05")
                .copied()
                .unwrap_or(false),
            "клик-открытие дошло до памяти дверей"
        );
        // очки хода бойцу — живой баланс, а не формулы; хватает и на подбор.
        scene.debug_set_current_mp(soldier, 10);
        // предмет на пол у ног бойца → подобрать (дроп с рук = дырка в world_drops).
        let at = scene
            .debug_body_world_position(soldier)
            .expect("у бойца есть позиция");
        // патроны — в рюкзак; деньги полка не берёт (`UnsuitablePack`).
        scene.debug_add_world_drop(
            Carried::Ammo {
                ammo: "standart_police_shell".to_owned(),
                count: Some(7),
            },
            at,
        );
        assert!(
            matches!(
                scene.debug_pick_up_from_ground(soldier),
                PickUp::Taken { .. }
            ),
            "подбор у ног обязан удаться"
        );
        // и напоследок — заметно потраченный баланс для сверки после лоада.
        scene.debug_set_current_mp(soldier, 3);
        settle_scene(&mut scene);

        // -- снять и записать ---------------------------------------------------
        let before = scene.snapshot().expect("мир осел — гейт пропустил");
        assert_eq!(before.header.level, "h_house", "уровень шапки — со сцены");
        let path = temp_dir().join("p1-world.kdr");
        saves::save_to_file(&path, &before).expect("write");

        // -- «новый процесс» и загрузка из файла --------------------------------
        reset_process();
        runtime::install(probe_runtime());
        let loaded_file = saves::load_from_file(&path).expect("read back");
        let mut loaded = load_saved(&assets, &loaded_file);
        let after = loaded.snapshot().expect("мир осел и после лоада");

        // ⭐ КРИТЕРИЙ P1: полное состояние мира равно — тела (раскладка реестра
        // целиком: позиции/HP/ОД/инвентарь/стойки/трупы), убитые, двери, кошелёк,
        // справочник, реестр карт, прилавок, кольцо, отряд, пол.
        assert_eq!(
            after.entities, before.entities,
            "раскладка тел реестра равна послесловарно"
        );
        assert_eq!(after.kills, before.kills, "счётчики и поимённые веты равны");
        assert_eq!(after.doors, before.doors, "память дверей равна");
        assert_eq!(after.purse, before.purse, "кошелёк равен");
        assert_eq!(after.pol, before.pol, "живая кампания равна");
        assert_eq!(after.campaign, before.campaign, "кусок спавнера равен");
        assert_eq!(after.handbook, before.handbook, "справочник равен");
        assert_eq!(after.levels_visited, before.levels_visited);
        assert_eq!(after.squad, before.squad, "отряд равен");
        assert_eq!(after.ground, before.ground, "полка пола равна (с дырками)");
        assert_eq!(after.depot, before.depot);
        assert_eq!(
            after.turn_current, before.turn_current,
            "чья очередь — пережила лоад"
        );

        // убитое тело НЕ воскресло: его номера в живой раскладке нет.
        assert!(
            !after
                .entities
                .as_deref()
                .expect("живая раскладка в сейве")
                .iter()
                .any(|body| body.number == victim),
            "убитое тело не переиграно свежей расстановкой"
        );

        // живые чтения того же состояния — как их увидит игрок.
        assert_eq!(
            loaded
                .debug_snapshot()
                .bodies
                .iter()
                .find(|body| body.number == soldier)
                .map(|body| body.mp),
            Some(Some(3)),
            "потраченные очки хода пережили лоад"
        );
        assert_eq!(
            loaded.debug_door_state("door05").map(|(open, _)| open),
            Some(true),
            "дверь открыта после лоада (анимация на часах новой сцены не в счёт)"
        );
        assert_eq!(
            loaded.debug_money(),
            scene.debug_money(),
            "кошелёк на месте"
        );

        // RNG (отступление R-1): зерна поехали из сейва через Incoming — если бы кусок
        // не восстановился, сцена посеялась бы от часов и два лоада одного файла
        // разошлись бы почти наверняка.
        assert!(after.rng.is_some(), "кусок rng в сейве");
        let again = load_saved(&assets, &loaded_file);
        assert_eq!(
            again.snapshot().expect("осел").rng,
            after.rng,
            "продолжение генератора детерминировано сейвом"
        );
        assert_eq!(
            again.snapshot().expect("осел").entities,
            after.entities,
            "и вся раскладка второго лоада та же"
        );

        std::fs::remove_file(&path).ok();
    }

    /// Приёмка 3 проекта §6: номер сущности завербованного переживает сейв/лоад —
    /// отряд (кусок `logic_players` у порта) и тела едут вместе.
    #[test]
    fn a_recruited_body_number_survives_save_load() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);

        // Верботь первого доступного: ростер + штатный тракт add_hero.
        let snapshot = scene.debug_snapshot();
        let candidates: Vec<String> = snapshot
            .bodies
            .iter()
            .filter(|body| !body.is_gone && body.team != "player")
            .map(|body| body.sys_name.clone())
            .collect();
        let mut recruited = None;
        for name in &candidates {
            squad::roster::with(|roster| roster.allow(name));
            if ScriptWorld::squad_add(&mut scene, name) {
                recruited = Some(name.clone());
                break;
            }
        }
        let recruited = recruited.expect("на h_house должен найтись вербуемый");
        let number = scene
            .debug_snapshot()
            .bodies
            .iter()
            .find(|body| body.sys_name == recruited)
            .map(|body| body.number)
            .expect("вербовка держит тело в реестре");

        let before = scene.snapshot().expect("мир осел");
        let path = temp_dir().join("recruit.kdr");
        saves::save_to_file(&path, &before).expect("write");

        reset_process();
        runtime::install(probe_runtime());
        let loaded_file = saves::load_from_file(&path).expect("read back");
        let loaded = load_saved(&assets, &loaded_file);
        let after = loaded.snapshot().expect("осел");

        let member = after
            .squad
            .as_ref()
            .expect("отряд в сейве")
            .members
            .iter()
            .find(|member| member.person == recruited)
            .expect("завербованный пережил сейв/лоад");
        assert_eq!(
            member.body,
            Some(number),
            "номер сущности завербованного тот же"
        );
        assert!(
            after
                .entities
                .as_deref()
                .expect("живая раскладка в сейве")
                .iter()
                .any(|body| body.number == number && body.placement.sys_name == recruited),
            "и тело лежит в своём слоте"
        );
        assert_eq!(after.squad, before.squad);

        std::fs::remove_file(&path).ok();
    }

    /// Приёмка 6 проекта §6 (полволны — сам API-гейт, UI-отказ — волна 3):
    /// пока мир не осел, [`GameScene::snapshot`] недостижим.
    #[test]
    fn a_snapshot_is_refused_while_the_world_is_not_settled() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);
        use kdgame::logic::saves::SnapshotGate;

        // Очередь актов непуста — сохранение отказывает (решение (в) §4, первое условие):
        // разговор поднят, акты ещё не доиграли.
        runtime::with(&assets, |rt| {
            rt.talk("moru", &mut |_item| false);
        });
        let error = scene.snapshot().expect_err("очередь актов — гейт");
        assert_eq!(error, SnapshotGate::ScriptHoldsTheGame);

        // Мир осел — гейт пропускает.
        settle_scene(&mut scene);
        let _ = scene.snapshot().expect("после покоя гейт пропускает");
    }

    /// Куски мира как ТИПЫ: раунд-трип Kills/дверей/генератора/полки через файл,
    /// без сцены — владельцы этих кусков видны и так.
    #[test]
    fn world_chunks_round_trip_through_the_file() {
        reset_process();
        // кампания live — `capture` шапки без неё отказывает.
        runtime::install(probe_runtime());
        campaign::with(|_live| {});
        // убитые и память дверей — из живых синглтонов.
        kills::with(|kills| {
            kills.dead_traders.record_death("samlee");
            kills.dead_heroes.record_death("job");
        });
        door_memory::record_open("h_house", "door05", true);
        door_memory::record_used("h_house", "atm01");
        use kdgame::logic::rng::Lehmer;
        let mut rng = Lehmer::with_states(12345, 6789);
        let _ = rng.next_below(100);
        let (integer_state, real_state) = rng.states();

        let mut data = saves::capture().expect("live campaign");
        data.kills = Some(kills::with(|kills| kills.clone()));
        data.doors = Some(door_memory::with(|memory| memory.clone()));
        data.rng = Some(saves::SaveRng {
            integer_state,
            real_state,
        });
        data.turn_current = Some(2);
        let path = temp_dir().join("world-chunks.kdr");
        saves::save_to_file(&path, &data).expect("write");

        let loaded = saves::load_from_file(&path).expect("read back");
        let kills_loaded = loaded.kills.expect("kills chunk");
        assert!(kills_loaded.dead_traders.contains("samlee"));
        assert!(kills_loaded.dead_heroes.contains("job"));
        let doors_loaded = loaded.doors.expect("doors chunk");
        assert_eq!(
            doors_loaded
                .levels
                .get("h_house")
                .and_then(|level| level.doors.get("door05"))
                .copied(),
            Some(true),
            "память дверей пережила файл"
        );
        let rng_loaded = loaded.rng.expect("rng chunk");
        let mut restored = Lehmer::with_states(rng_loaded.integer_state, rng_loaded.real_state);
        let mut reference = Lehmer::with_states(integer_state, real_state);
        assert_eq!(
            restored.next_below(100),
            reference.next_below(100),
            "генератор продолжает тот же поток"
        );
        assert_eq!(
            restored.next_f32(),
            reference.next_f32(),
            "и вещественный поток тоже"
        );
        assert_eq!(loaded.turn_current, Some(2));
        std::fs::remove_file(&path).ok();
    }

    /// Слоты сейва: quicksave — тот же путь файлов (приёмка 4 §6 — механика файлов;
    /// клавиши F5/F9 — волна 3).
    #[test]
    fn quicksave_slot_path_is_the_original_name() {
        assert_eq!(
            saves::slot_path(Path::new("/game"), SaveSlot::Quick),
            PathBuf::from("/game/saves/quicksave.kdr")
        );
    }
}
