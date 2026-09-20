//! KDR-147 P9 волна 1: сейв/лоад кампании — критерий приёмки P1 из проекта сейвов
//! (`docs/superpowers/specs/2026-09-20-saves-design.md` §6) в объёме волны 1: квест-часть,
//! без мира (сцена — волна 2; «новый процесс» здесь = `runtime::reset` + `campaign::reset`
//! + пересборка реестра обычным путём из тех же источников — те же швы, что у тестов
//! волн 2–3).
//!
//! Состав защищаемого состояния — §1.3/§2.1 проекта: Trigger.fired, Counter.value,
//! Cond-узлы, Quest (6 полей), Task (3 поля + watched eliminate + condition_owned),
//! пул новостей с прочтённостью, QuestLog/дневник со штампом, зеркала мира, кампания
//! (кусок `logic_spawner` + отношения); кошелёк, справочник и реестр карт — раунд-трипом
//! через файл (их владелец — сцена, снимок со сцены — волна 2).
//!
//! Что здесь НЕ тестировалось и чем закрывается: тела/экипаж/двери/RNG/кольцо ходов —
//! волна 2; UI-слоты, F5/F9, `-load` — волна 3 (§7 плана).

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
