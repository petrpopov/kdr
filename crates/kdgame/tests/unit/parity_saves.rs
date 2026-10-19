//! сейв/лоад — критерий приёмки.
//!
//! квест-часть — `runtime::reset` + `campaign::reset` + пересборка реестра
//! обычным путём из тех же источников. Состав — §1.3/§2.1: Trigger.fired, Counter.value,
//! Cond-узлы, Quest (6 полей), Task (3 поля + watched eliminate + condition_owned),
//! пул новостей с прочтённостью, QuestLog/дневник со штампом, зеркала мира, кампания
//! (кусок `logic_spawner` + отношения); кошелёк, справочник и реестр карт — раунд-трипом
//! через файл.
//!
//! UI-слоты, F5/F9, `-load`.

use kdgame::data::table::Table;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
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

/// Разговор через живую кампанию СЦЕНЫ — обёртка для `mod ui` (та же работа, что
/// `talk_to` в `mod world`, на уровне файла).
fn world_talk(assets: &Assets, scene: &mut GameScene, who: &str) {
    runtime::with(assets, |rt| {
        rt.talk(who, &mut |_item| false);
    });
    for _ in 0..200 {
        scene.debug_pump_campaign(std::time::Duration::from_millis(50));
        if runtime::peek(|rt| rt.queue().is_empty()) == Some(true) {
            return;
        }
    }
    panic!("акт-очередь не опустела за 200 кадров");
}

fn quest_state(name: &str) -> Option<QuestState> {
    runtime::peek(|runtime| runtime.registry().quest_state(name)).flatten()
}

fn counter(name: &str) -> Option<i32> {
    runtime::peek(|runtime| runtime.counter(name)).flatten()
}

/// Живое eliminate-наблюдаемое — список и есть счётчик задачи (`+60`).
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
        runtime.eliminate_spawn("guard_a", 7, "guards");
        runtime.eliminate_destroy("guard_a", 7);
    });
    // Разговоры: новость, квест (два разговора, как у parity_new_game_reset), зачистка.
    talk("samlee");
    talk("moru");
    talk("moru");
    talk("bartolomiu");
    drive(|runtime| {
        // Прочитанность — тоже живое состояние.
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

/// Полный [`SaveData`] живая кампания + PoL из синглтонов; кошелёк, справочник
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

// критерий сохранить → сброс → загрузить → ВСЁ состояние равно

/// Регрессия краша живой игры (убийство Стрим: `dead_stream` → акт `phase` → refresh новостей): акт
/// зовёт `refresh_news_if_loaded` ИЗНУТРИ исполняемых актов, пока `runtime::with` держит
/// `borrow_mut` — прямой вызов падал «RefCell already borrowed».
#[test]
fn a_refresh_requested_inside_with_defers_instead_of_panicking() {
    runtime::reset();
    runtime::install(probe_runtime());
    drive(|runtime| {
        // До фикса именно здесь паниковал «RefCell already borrowed» (runtime.rs:1459).
        kdgame::logic::pol::runtime::refresh_news_if_loaded();
        assert_eq!(
            runtime.debug_news_len(),
            0,
            "внутри `with` пул ещё не тронут: refresh отложен, а не исполнен рекурсивно"
        );
    });
    // Хвост `with` исполнил отложенный refresh: кампания в (episode 0, phase 0),
    // единственная строка mini-`news.txt` подходит под оба фильтра.
    assert_eq!(
        runtime::peek(|runtime| runtime.debug_news_len()),
        Some(1),
        "отложенный refresh должен исполниться на выходе из `with`"
    );
    runtime::reset();
}

#[test]
fn campaign_state_survives_save_load_reset() {
    live_campaign();

    // -- снять и записать в temp-файл --------------------------------------
    let data = full_save_data();
    let pol_before: SavePol = data.pol.clone().expect("pol chunk saved");
    let campaign_before = data.campaign.clone().expect("campaign chunk saved");
    let path = temp_dir().join("save0.json");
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
    assert_eq!(loaded.header.format, saves::SAVE_FORMAT);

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

    // ГЛАВНОЕ: снимок живого рантайма после лоада равен снимку ДО сохранения —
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

// тест-приёмка 2 проекта: strigger не переигрывается

#[test]
fn a_fired_one_shot_stays_fired_and_is_not_replayed() {
    live_campaign();
    assert_eq!(
        counter("nturns"),
        Some(2),
        "старт-сцена + один разговор (предусловие)"
    );

    let data = saves::capture().expect("live campaign");
    let path = temp_dir().join("strigger.json");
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

// тест-приёмка 5 проекта: чужой файл — отказ, без паники

#[test]
fn a_wrong_version_file_is_refused_without_panicking() {
    live_campaign();
    let dir = temp_dir();

    // Сейв с чужой версией формата — гейт версии, ≙ `Wrong save version` (sub_427870).
    let mut data = full_save_data();
    data.header.format_version = 999;
    let path = dir.join("future.json");
    saves::save_to_file(&path, &data).expect("write");
    match saves::load_from_file(&path) {
        Err(SaveError::WrongVersion { found }) => assert_eq!(found, 999),
        other => panic!("ожидался гейт версии, получено: {other:?}"),
    }
    std::fs::remove_file(&path).ok();

    // Мусор вместо сейва — тоже отказ, без паники.
    let junk = dir.join("junk.json");
    std::fs::write(&junk, b"not a save at all").expect("write junk");
    assert!(matches!(
        saves::load_from_file(&junk),
        Err(SaveError::Format(_) | SaveError::BadMagic)
    ));
    std::fs::remove_file(&junk).ok();

    // Пустой слот: отказ без паники, ≙ гейт пустого имени `sub_47E850`.
    assert!(matches!(
        saves::load_from_file(dir.join("missing.json")),
        Err(SaveError::Io(_))
    ));
}

// сейв от другой кампании не смешивается с пересобранным реестром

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

// слоты и владельцы-сцена как типы (снимок со сцены)

#[test]
fn slot_names_inherit_the_original_strings() {
    // `sub_47DEA0`: регулярных слотов ВОСЕМЬ — save0…save7, плюс
    // быстрый `os_quicksave` мимо списка (F5/F9).
    assert_eq!(SaveSlot::Zero.original_name(), "save0");
    assert_eq!(SaveSlot::One.original_name(), "save1");
    for (index, slot) in [
        SaveSlot::Two,
        SaveSlot::Three,
        SaveSlot::Four,
        SaveSlot::Five,
        SaveSlot::Six,
        SaveSlot::Seven,
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(slot.original_name(), format!("save{}", index + 2));
        assert_eq!(slot.file_name(), format!("save{}.json", index + 2));
    }
    assert_eq!(SaveSlot::Quick.original_name(), "os_quicksave");
    assert_eq!(SaveSlot::Quick.file_name(), "quicksave.json");
    // Список панели — восемь регулярных строк по порядку, быстрого в нём нет.
    assert_eq!(saves::SAVE_SLOTS.len(), 8);
    assert_eq!(saves::SAVE_SLOTS[0], SaveSlot::Zero);
    assert_eq!(saves::SAVE_SLOTS[7], SaveSlot::Seven);
    assert!(!saves::SAVE_SLOTS.contains(&SaveSlot::Quick));
    let path = saves::slot_path(Path::new("/game/saves"), SaveSlot::One);
    assert_eq!(path, PathBuf::from("/game/saves/save1.json"));
    // `-load` понимает все имена, включая новый диапазон.
    assert_eq!(saves::slot_by_name("save7"), Some(SaveSlot::Seven));
    assert_eq!(saves::slot_by_name("save2"), Some(SaveSlot::Two));
    assert_eq!(saves::slot_by_name("os_quicksave"), Some(SaveSlot::Quick));
}

/// Хвосты `-load <незнакомое>` обязано называть введённое имя и перечислять
/// слоты, а не ссылаться на устаревший milestone.
#[test]
fn the_unknown_slot_message_names_the_slot_and_the_known_ones() {
    let message = saves::unknown_slot_message("save9");
    assert!(message.contains("save9"), "имя введённого слота: {message}");
    assert!(
        message.contains("save0"),
        "нижняя граница слотов: {message}"
    );
    assert!(
        message.contains("save7"),
        "верхняя граница слотов: {message}"
    );
    assert!(
        message.contains("os_quicksave"),
        "быстрый слот тоже в списке: {message}"
    );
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

// Полный мир — реальные ассеты, обычный вход + перезапись

mod world {
    use super::{probe_runtime, temp_dir};
    use kdgame::core::config::SystemConfig;
    use kdgame::data::Assets;
    use kdgame::level::scene::entities;
    use kdgame::level::scene::{
        DebugOptions, GameScene, LevelSource, LoadRequest, PickUp, ProgressTick,
    };
    use kdgame::logic::campaign::{self};
    use kdgame::logic::carried::Carried;
    use kdgame::logic::door_memory;
    use kdgame::logic::doors::Doors;
    use kdgame::logic::kills;
    use kdgame::logic::pol::quest::QuestState;
    use kdgame::logic::pol::runtime::{self};
    use kdgame::logic::pol::world::ScriptWorld;
    use kdgame::logic::saves::{self, SaveData, SaveSlot};
    use kdgame::logic::squad::{self};
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    /// Реальные ассеты игры — как у parity_campaign_state/parity_new_game_reset.
    fn real_assets() -> Rc<Assets> {
        Rc::new(Assets::new(crate::common::game_dir()))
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
        GameScene::open(
            Rc::clone(assets),
            LoadRequest::new(LevelSource::Save(data))
                .debug(&DebugOptions::default())
                .config(&SystemConfig::default())
                .progress(&mut |_tick: ProgressTick| {}),
        )
        .expect("лоад из сейва — обычный вход + перезапись")
    }

    /// Щиты, брошенные камеры и горящая земля едут в сейве (`logic_shield_pool`, `logic_camera_pool`, `logic_risk_area`) и встают в свежей сцене с теми же ходами, радиусом и командой; новая запись версии формата читается, старая — нет.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn pools_of_shields_cameras_and_fire_survive_save_load_into_a_fresh_scene() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);
        scene.debug_place_shield([10.0, 10.0, 1.0], 3, 2.0, "spc_shield");
        scene.debug_place_camera([5.0, 5.0, 1.0], 7, 4.0, "spc_camera", "player");
        let soldier = scene.debug_snapshot().selected.expect("вход выделил бойца");
        let centre = scene
            .debug_body_world_position(soldier)
            .expect("у бойца есть позиция");
        assert!(scene.debug_ignite_ground(centre, 4.0, 10.0) > 0);
        settle_scene(&mut scene);

        let before = scene.snapshot().expect("мир осел");
        assert_eq!(before.shields.as_ref().map(Vec::len), Some(1));
        assert_eq!(before.thrown_cameras.as_ref().map(Vec::len), Some(1));
        assert!(before.ground_fires.as_ref().is_some_and(|f| !f.is_empty()));
        let path = temp_dir().join("pools.json");
        saves::save_to_file(&path, &before).expect("write");

        reset_process();
        runtime::install(probe_runtime());
        let loaded_file = saves::load_from_file(&path).expect("read back");
        let loaded = load_saved(&assets, &loaded_file);
        let after = loaded.snapshot().expect("осел");
        assert_eq!(after.shields, before.shields, "щиты равны");
        assert_eq!(after.thrown_cameras, before.thrown_cameras, "камеры равны");
        assert_eq!(after.ground_fires, before.ground_fires, "огонь равен");
        assert_eq!(loaded.debug_shields().len(), 1, "щит стоит в свежей сцене");

        // Сейв прошлой версии формата не читается (решение владельца: старые не нужны).
        let mut old = before.clone();
        old.header.format_version = saves::SAVE_FORMAT_VERSION - 1;
        let old_path = temp_dir().join("pools-old.json");
        saves::save_to_file(&old_path, &old).expect("write old");
        assert!(matches!(
            saves::load_from_file(&old_path),
            Err(saves::SaveError::WrongVersion { .. })
        ));
    }

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn p1_full_world_survives_save_load_into_a_fresh_scene() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);

        // -- мутируем мир ровно по списку -----------------------------------
        // квест: два разговора с moru закрывают probe-квест moru_job
        // (те же два разговора, что в parity_new_game_reset).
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
        // открыть дверь клик-трактом (только он пишет память кампании): боец ИДЁТ к двери, вскрытие
        // — по прибытии.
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
                if door_memory::was_used("door05") {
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
            door_memory::was_used("door05"),
            "клик-открытие дошло до памяти употреблений"
        );
        // Створка доехала: пока она едет, ввод заперт (UseActivity), подбор не пройдёт.
        scene.set_clock_seconds(scene.clock_seconds() + 30.0);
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
        let path = temp_dir().join("p1-world.json");
        saves::save_to_file(&path, &before).expect("write");

        // -- «новый процесс» и загрузка из файла --------------------------------
        reset_process();
        runtime::install(probe_runtime());
        let loaded_file = saves::load_from_file(&path).expect("read back");
        let loaded = load_saved(&assets, &loaded_file);
        let after = loaded.snapshot().expect("мир осел и после лоада");

        // КРИТЕРИЙ: полное состояние мира равно — тела (раскладка реестра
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
        let path = temp_dir().join("recruit.json");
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

    /// {ПСК sub_465200} тракт квиксейва не содержит НИ ОДНОЙ проверки (ни очереди актов, ни ролика,
    /// ни ходьбы); мир в момент записи не тикает — экран модален (`FormMgr::pump` не зовёт кадровую
    /// `GameForm`, у порта заморозка в `tick` при открытом меню). Гейт «мир осел» — ПОРТОВОЕ
    /// ИЗОБРЕТЕНИЕ; теперь снимок берётся всегда, непустая очередь едет в файл куском `pol`.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_snapshot_is_taken_while_the_act_queue_is_alive() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);

        // Очередь актов непуста — разговор поднят, акты ещё не доиграли.
        runtime::with(&assets, |rt| {
            rt.talk("moru", &mut |_item| false);
        });
        let alive = runtime::peek(|rt| !rt.queue().is_empty());
        assert_eq!(alive, Some(true), "предусловие: очередь актов жива");

        let data = scene
            .snapshot()
            .expect("оригинал пишет без проверок (sub_465200)");
        let path = temp_dir().join("alive-queue.json");
        saves::save_to_file(&path, &data).expect("write");
        let back = saves::load_from_file(&path).expect("read back");
        assert_eq!(back.pol, data.pol, "живая очередь едет в файл куском pol");
        std::fs::remove_file(&path).ok();

        // И мир осел — снимок по-прежнему берётся (прежняя правая половина теста).
        settle_scene(&mut scene);
        let _ = scene.snapshot().expect("после покоя снимок берётся тоже");
    }

    /// Фазы дверей переживают save→load. {ПСК corpus} кусок `logic_objects_mgr` оригинала —
    /// имена DynObject-наборов + байт на имя (фаза > 0.5 при записи, `sub_522C10`); при чтении
    /// `sub_57A810` → `sub_524280` ставит фазу (`SetOpen sub_4367F0`).
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn door_openness_survives_save_load() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);

        // Открыть дверь скриптовым трактом (тот же `Doors::set_open`, что у клика).
        assert!(
            scene.debug_open_object("door05"),
            "дверь обязана открыться до сейва"
        );
        let before = scene.snapshot().expect("снимок без гейта (§A2)");
        assert_eq!(
            before.door_phases.as_deref(),
            Some(&[("door05".to_owned(), 1u8)][..]),
            "кусок door_phases несёт открытую дверь байтом фазы"
        );

        // Новый процесс + лоад: дверь ОТКРЫТА, рёбра свободны.
        reset_process();
        runtime::install(probe_runtime());
        let loaded = load_saved(&assets, &before);
        assert_eq!(
            loaded.debug_door_state("door05").map(|(open, _)| open),
            Some(true),
            "открытость двери пережила лоад (sub_524280 → SetOpen)"
        );
        let sealed = loaded.debug_sealed_grid().expect("сетка жива").clone();
        let registry = Doors::from_grid(&sealed);
        let cells = registry.cells().cells("door05");
        let Some(&(x, y)) = cells.first() else {
            panic!("клетки двери door05 на сетке");
        };
        let door_hex = sealed.index(x, y).expect("индекс клетки двери");
        let open_edge = (0..6).any(|dir| {
            kdgame::logic::hex::neighbour(x, y, dir)
                .and_then(|(nx, ny)| sealed.index(nx, ny))
                .is_some_and(|_| {
                    sealed.hexes[door_hex].costs[dir] == kdgame::logic::doors::OPEN_COST
                })
        });
        assert!(
            open_edge,
            "рёбра открытой двери свободны и после лоада — проём проходим"
        );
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
        door_memory::record_used("door05");
        door_memory::record_used("atm01");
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
        let path = temp_dir().join("world-chunks.json");
        saves::save_to_file(&path, &data).expect("write");

        let loaded = saves::load_from_file(&path).expect("read back");
        let kills_loaded = loaded.kills.expect("kills chunk");
        assert!(kills_loaded.dead_traders.contains("samlee"));
        assert!(kills_loaded.dead_heroes.contains("job"));
        let doors_loaded = loaded.doors.expect("doors chunk");
        assert!(
            doors_loaded.used.contains("door05") && doors_loaded.used.contains("atm01"),
            "память употреблений пережила файл: {:?}",
            doors_loaded.used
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

    /// Слоты сейва: quicksave — тот же путь файлов (приёмка 4 §6 — механика файлов; клавиши F5/F9).
    #[test]
    fn quicksave_slot_path_is_the_original_name() {
        assert_eq!(
            saves::slot_path(Path::new("/game/saves"), SaveSlot::Quick),
            PathBuf::from("/game/saves/quicksave.json")
        );
    }

    /// «Слово записи раунд-трип»: сейв → лоад в свежий процесс → повторный сейв даёт
    /// БАЙТ-ИДЕНТИЧНЫЙ файл. Канонизируются два производных поля: момент записи в шапке (снимается
    /// часовыми, не миром) и слова записи тел (вид пересчитывает вход на уровень, лоад несёт только
    /// сторону); остальное — тела, кампания, RNG, двери, пол — совпадает побайтно: формат стабилен,
    /// «сейв не течёт».
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_save_load_save_round_trip_is_byte_identical_modulo_the_header_time() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);
        // Немного живой истории, чтобы файл не был пустышкой.
        super::world_talk(&assets, &mut scene, "moru");
        settle_scene(&mut scene);

        let dir = temp_dir().join("roundtrip");
        std::fs::create_dir_all(&dir).expect("roundtrip dir");
        let path_a = dir.join("roundtrip-a.json");
        let first = scene.snapshot().expect("мир осел");
        saves::save_to_file(&path_a, &first).expect("write a");

        // Лоад в свежем процессе (новая сцена через штатный тракт лоада)…
        let loaded_file = saves::load_from_file(&path_a).expect("read a");
        reset_process();
        runtime::install(probe_runtime());
        let reloaded = load_saved(&assets, &loaded_file);
        // …и повторный сейв из загруженного мира.
        let second = reloaded.snapshot().expect("и после лоада осел");
        let path_b = dir.join("roundtrip-b.json");
        saves::save_to_file(&path_b, &second).expect("write b");

        // Канонизация: обнуляем время записи и СЛОВА ЗАПИСИ тел, остальное — байт-в-байт. Время
        // снимается часовыми; слово записи производное (при лоаде перезаписывается только сторона
        // `set_team`, вид пересчитывает вход на уровень — записанное отступление).
        let canonical = |path: &Path| -> Vec<u8> {
            let mut data = saves::load_from_file(path).expect("canonical read");
            data.header.unix_time = 0;
            if let Some(entities) = &mut data.entities {
                for body in entities.iter_mut() {
                    body.word = 0;
                }
            }
            saves::to_json(&data).expect("canonical serialize")
        };
        let (bytes_a, bytes_b) = (canonical(&path_a), canonical(&path_b));
        // Побайтово, и с диагнозом: где именно разошлось.
        let first_diff = bytes_a
            .iter()
            .zip(bytes_b.iter())
            .position(|(x, y)| x != y)
            .unwrap_or(bytes_a.len().min(bytes_b.len()));
        assert_eq!(
            bytes_a.len(),
            bytes_b.len(),
            "длина файла уехала (a = {}, b = {})",
            bytes_a.len(),
            bytes_b.len()
        );
        assert_eq!(
            bytes_a, bytes_b,
            "сейв→лоад→сейв обязан дать байт-идентичный файл; первый расход в байте {first_diff}"
        );
        // Шапка без времени — тоже та же (уровень/эпизод/фаза не уехали).
        let (a, b) = (
            saves::load_from_file(&path_a).expect("read a"),
            saves::load_from_file(&path_b).expect("read b"),
        );
        assert_eq!(a.header.format, b.header.format);
        assert_eq!(a.header.level, b.header.level);
        assert_eq!(a.header.episode, b.header.episode);
        assert_eq!(a.header.phase, b.header.phase);
        // Но тела (без производного слова) — равны послесловно, включая номера.
        assert_eq!(
            a.entities.as_ref().map(|entity| entity.len()),
            b.entities.as_ref().map(|entity| entity.len())
        );
        for (ba, bb) in a
            .entities
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .zip(b.entities.as_deref().unwrap_or(&[]))
        {
            assert_eq!(ba.number, bb.number);
            assert_eq!(ba.placement, bb.placement, "тело {}", ba.number);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// UI — игрок сохраняет/загружает КЛИКАМИ и КЛАВИШАМИ

/// (1) сейв слота A из окна игры → мутация мира → Load из
/// GameMenu → мир равен снимку; (2) битый файл/чужая версия → сообщение, меню живо; (3) F5 в
/// неосевшем мире → отказ с сообщением; (4) F9 без квиксейва → сообщение.
mod ui {
    use super::{full_save_data, probe_runtime, temp_dir};
    use kdgame::core::boot::{next_menu, MenuAction, Transition};
    use kdgame::core::config::SystemConfig;
    use kdgame::data::Assets;
    use kdgame::level::scene::{DebugOptions, GameScene};
    use kdgame::logic::campaign;
    use kdgame::logic::carried::Carried;
    use kdgame::logic::pol::runtime;
    use kdgame::logic::saves::{self, SaveData};
    use kdgame::shell::app::deferred_load_node_from;
    use kdgame::shell::scenes::MenuScene;
    use skin_ui::audio::SoundPlayer;
    use skin_ui::scene::{
        GpuScene, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent, UiMouseButton,
    };
    use skin_ui::text::{TextRenderer, BUNDLED_FONT};
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::Duration;
    use winit::keyboard::KeyCode;

    /// Реальные ассеты игры — как в `mod world`.
    fn real_assets() -> Rc<Assets> {
        Rc::new(Assets::new(crate::common::game_dir()))
    }

    fn reset_process() {
        runtime::reset();
        campaign::reset();
        kdgame::logic::kills::reset_for_tests();
        kdgame::logic::door_memory::reset_for_tests();
        kdgame::level::scene::entities::reset_for_tests();
        kdgame::logic::squad::roster::reset();
    }

    fn usual_entry(assets: &Rc<Assets>) -> GameScene {
        runtime::install(probe_runtime());
        GameScene::load(Rc::clone(assets), "h_house").expect("реальный h_house")
    }

    fn settle_scene(scene: &mut GameScene) {
        for _ in 0..200 {
            scene.debug_pump_campaign(Duration::from_millis(50));
            if runtime::peek(|rt| rt.queue().is_empty()) == Some(true) {
                return;
            }
        }
        panic!("акт-очередь не опустела за 200 кадров");
    }

    struct SilentPlayer;

    impl SoundPlayer for SilentPlayer {
        fn play_oneshot(&self, _path: &Path) {}
    }

    /// Затычка звука + рендерер текста — пара на тест, под `SceneCtx` по ссылкам.
    fn ctx_parts() -> (SilentPlayer, TextRenderer) {
        (SilentPlayer, TextRenderer::from_bytes(BUNDLED_FONT))
    }

    /// Кликом интерфейса, как живой игрок: позиция курсора + оба края кнопки.
    /// Тот же ход, что у `click_interface` юнит-тестов сцены, но через ПУБЛИЧНЫЙ ввод
    /// (кадр 800×600 — масштаб курсора единичный, физические пиксели = логические).
    fn click(scene: &mut GameScene, x: i32, y: i32, ctx: &mut SceneCtx) -> SceneCmd {
        scene.on_event(
            UiEvent::CursorPosition {
                physical: (x as f64, y as f64),
            },
            ctx,
        );
        scene.on_event(
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state: UiElementState::Pressed,
            },
            ctx,
        );
        scene.on_event(
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state: UiElementState::Released,
            },
            ctx,
        )
    }

    fn key(scene: &mut GameScene, code: KeyCode, ctx: &mut SceneCtx) -> SceneCmd {
        scene.on_event(
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            },
            ctx,
        )
    }

    /// Центр живой кнопки открытого окна опций, в пикселях кадра 800×600.
    fn button(scene: &mut GameScene, name: &str) -> (i32, i32) {
        let [l, t, r, b] = scene
            .debug_interface_widget_rect(name, 800, 600)
            .unwrap_or_else(|| panic!("кнопка {name} должна быть видима"));
        ((l + r) / 2, (t + b) / 2)
    }

    /// Центр строки слота на панели SaveLoad, в пикселях кадра 800×600.
    fn slot_row(scene: &mut GameScene, index: usize) -> (i32, i32) {
        let [l, t, r, b] = scene
            .debug_save_slot_rect(index, 800, 600)
            .unwrap_or_else(|| panic!("строка слота {index} должна быть на панели"));
        ((l + r) / 2, (t + b) / 2)
    }

    /// Сейв в БЫСТРУЮ строку (0/1) КЛИКАМИ: меню в игре → `save` → строка → `ok`. Быстрая строка подписана `os_quicksave` и правки не открывает ({ДИЗ} `sub_4809B0(1)`, `sub_47F760`); запись закрывает меню (`sub_47FA60`).
    fn ui_save_into_slot(scene: &mut GameScene, ctx: &mut SceneCtx, slot: usize) {
        assert!(slot < 2, "помощник пишет только в быструю строку");
        let _ = key(scene, KeyCode::KeyM, ctx);
        let (x, y) = button(scene, "save");
        click(scene, x, y, ctx);
        let (x, y) = slot_row(scene, slot);
        click(scene, x, y, ctx);
        let (x, y) = button(scene, "ok");
        click(scene, x, y, ctx);
    }

    /// Временный КАТАЛОГ СЕЙВОВ конкретного теста — то, что вызывающие передают как `saves_dir`
    /// ([`saves::slot_path`]).
    fn saves_dir(tag: &str) -> PathBuf {
        let dir = temp_dir().join(format!("ui-{tag}-{}", std::process::id()));
        let dir = dir.join("saves");
        std::fs::create_dir_all(&dir).expect("saves dir");
        dir
    }

    /// Файл слота внутри каталога сейвов теста.
    fn slot_file(dir: &Path, file: &str) -> PathBuf {
        dir.join(file)
    }

    /// Увести mtime файла на сутки в прошлое — детерминированный вход выбора слота
    /// ротации ([`saves::quick_save_target`]: старший по mtime файл и есть цель).
    fn age_file(path: &Path) {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("открыть слот для правки mtime");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
        file.set_times(std::fs::FileTimes::new().set_modified(old))
            .expect("mtime слота уведён в прошлое");
    }

    /// Мутация мира ПОСЛЕ сейва: убить чужое тело и потратить ОД бойцу — мир уехал
    /// от снимка, и лоад обязан вернуть ровно снимок.
    fn mutate_after_save(scene: &mut GameScene) {
        let snapshot = scene.debug_snapshot();
        let victim = snapshot
            .bodies
            .iter()
            .find(|body| !body.is_gone && body.team != "player" && body.hp.is_some())
            .map(|body| body.number)
            .expect("есть чужое живое тело");
        scene.debug_kill_body(victim, None);
        let soldier = snapshot.selected.expect("боец выделен");
        scene.debug_set_current_mp(soldier, 1);
        settle_scene(scene);
    }

    /// Один тик сцены-enum — [`SceneNode`] сам тик не диспатчит.
    fn tick_node(node: &mut SceneNode, ctx: &mut SceneCtx) -> SceneCmd {
        match node {
            SceneNode::Canvas(scene) => scene.tick(Duration::from_millis(16), ctx),
            SceneNode::Gpu(scene) => scene.tick(Duration::from_millis(16), ctx),
        }
    }

    /// Мир, который вернули клики/клавиши: из `Switch(LoadingScene)` прокруткой тиков
    /// до GPU-сцены уровня и снапшотом её мира.
    fn loaded_world(command: SceneCmd, ctx: &mut SceneCtx) -> SaveData {
        let mut current = match command {
            SceneCmd::Switch(node) => node,
            _other => panic!("ожидалась смена сцены, а не другой исход"),
        };
        // LoadingScene: первый тик — кадр заглушки, второй — сама загрузка (Switch).
        for _ in 0..3 {
            if let SceneCmd::Switch(next) = tick_node(&mut current, ctx) {
                current = next;
            }
        }
        let SceneNode::Gpu(mut gpu) = current else {
            panic!("лоад обязан привести к GPU-сцене уровня");
        };
        let scene = gpu
            .as_any_mut()
            .downcast_mut::<GameScene>()
            .expect("GPU-сцена — это GameScene");
        scene.snapshot().expect("загруженный мир осел и снимается")
    }

    /// Раскладка тел БЕЗ слова записи: бит тревоги пересчитывается входом на уровень
    /// (§2.6 «производное»), поэтому критерий сверяет СОДЕРЖИМОЕ мира —
    /// номера слотов и логическое состояние тел целиком.
    fn body_content(
        data: &SaveData,
    ) -> Vec<(usize, kdgame::logic::placement::PopulationPlacement)> {
        data.entities
            .as_deref()
            .expect("раскладка тел в сейве")
            .iter()
            .map(|body| (body.number, body.placement.clone()))
            .collect()
    }

    fn click_menu(menu: &mut MenuScene, name: &str, ctx: &mut SceneCtx) -> SceneCmd {
        let (_, [l, t, r, b]) = menu
            .buttons()
            .into_iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("кнопка {name} должна существовать"));
        click_menu_at(menu, (l + r) / 2, (t + b) / 2, ctx)
    }

    fn click_menu_at(menu: &mut MenuScene, x: i32, y: i32, ctx: &mut SceneCtx) -> SceneCmd {
        menu.on_event(UiEvent::MouseMove { x, y }, ctx);
        menu.on_event(UiEvent::MouseDown, ctx);
        menu.on_event(UiEvent::MouseUp, ctx)
    }

    fn menu_slot_row(menu: &mut MenuScene, index: usize) -> (i32, i32) {
        let [l, t, r, b] = menu
            .save_slot_rect(index)
            .unwrap_or_else(|| panic!("строка слота {index} должна быть на экране"));
        ((l + r) / 2, (t + b) / 2)
    }

    fn menu_button(menu: &mut MenuScene, name: &str) -> (i32, i32) {
        let [l, t, r, b] = menu
            .saveload_button_rect(name)
            .unwrap_or_else(|| panic!("кнопка {name} должна быть видима на экране загрузки"));
        ((l + r) / 2, (t + b) / 2)
    }

    // -- приёмка 1: сейв из окна игры → Load из GameMenu → мир равен снимку --------

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn loading_from_the_game_menu_restores_the_saved_world() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        // Мутируем мир до сейва: квест двумя разговорами, деньги, убитое тело,
        // патроны с пола, потраченные ОД.
        super::world_talk(&assets, &mut scene, "moru");
        super::world_talk(&assets, &mut scene, "moru");
        let snapshot = scene.debug_snapshot();
        let victim = snapshot
            .bodies
            .iter()
            .find(|body| !body.is_gone && body.team != "player" && body.hp.is_some())
            .map(|body| body.number)
            .expect("есть чужое живое тело");
        scene.debug_kill_body(victim, None);
        let soldier = snapshot.selected.expect("вход сам выделил бойца");
        kdgame::logic::pol::world::ScriptWorld::give_money(&mut scene, 4321);
        let at = scene.debug_body_world_position(soldier).expect("позиция");
        scene.debug_add_world_drop(
            Carried::Ammo {
                ammo: "standart_police_shell".to_owned(),
                count: Some(5),
            },
            at,
        );
        scene.debug_set_current_mp(soldier, 7);
        settle_scene(&mut scene);

        // Сейв в слот save0 КЛИКАМИ из окна игры.
        let dir = saves_dir("load-menu");
        scene.debug_set_saves_dir(dir.clone());
        let before = scene.snapshot().expect("мир осел");
        ui_save_into_slot(&mut scene, &mut ctx, 0);
        let path = slot_file(&dir, "save0.json");
        assert!(path.is_file(), "клик-сейв обязан записать save0.json");
        // «Игра сохранена.» — в ленту (паритет mm_gamesaved, отступление порта).
        let saved_line = scene.debug_str_res("mm_gamesaved");
        assert!(
            !saved_line.is_empty() && scene.debug_messages().contains(&saved_line),
            "после клик-сейва лента обязана нести «{saved_line}»; лента: {:?}",
            scene.debug_messages()
        );

        // Мир уехал от снимка.
        mutate_after_save(&mut scene);
        let drifted = scene.snapshot().expect("осел");
        assert_ne!(
            drifted.entities, before.entities,
            "предусловие: после мутации раскладка другая"
        );

        // Load из ГЛАВНОГО меню: MainMenu → game → load → строка → ok.
        reset_process();
        runtime::install(probe_runtime());
        let mut menu = MenuScene::open(assets.clone(), "MainMenu", SystemConfig::default());
        menu.set_saves_dir(dir.clone());
        let _ = click_menu(&mut menu, "game", &mut ctx);
        assert_eq!(menu.active_form(), "GameMenu");
        let command = click_menu(&mut menu, "load", &mut ctx);
        assert!(
            matches!(command, SceneCmd::Redraw),
            "load обязан открыть экран списка слотов"
        );
        let (x, y) = menu_slot_row(&mut menu, 0);
        let _ = click_menu_at(&mut menu, x, y, &mut ctx);
        let (x, y) = menu_button(&mut menu, "ok");
        let command = click_menu_at(&mut menu, x, y, &mut ctx);
        let loaded = loaded_world(command, &mut ctx);

        // КРИТЕРИЙ через UI: загруженный мир равен снимку на момент сейва.
        assert_eq!(
            body_content(&loaded),
            body_content(&before),
            "тела равны послесловарно (содержимое, без пересчитанного слова записи)"
        );
        assert_eq!(loaded.kills, before.kills, "убитые равны");
        assert_eq!(loaded.doors, before.doors, "двери равны");
        assert_eq!(loaded.purse, before.purse, "кошелек равен");
        assert_eq!(loaded.pol, before.pol, "кампания равна");
        assert_eq!(loaded.squad, before.squad, "отряд равен");
        assert_eq!(
            loaded.header.level, before.header.level,
            "уровень шапки — тот же"
        );
        // И убитое тело не воскресло.
        assert!(
            !loaded
                .entities
                .as_deref()
                .expect("раскладка в сейве")
                .iter()
                .any(|body| body.number == victim),
            "убитое тело не переиграно свежей расстановкой"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -- быстрые строки 0/1 в четырёх входах окна сейвов ------------------------------

    /// Клик рукой по окну игры: движение к точке, нажатие, дрожь на пиксель, отпускание.
    fn jitter_click(scene: &mut GameScene, x: i32, y: i32, ctx: &mut SceneCtx) {
        let at = |x: i32, y: i32| UiEvent::CursorPosition {
            physical: (x as f64, y as f64),
        };
        let edge = |state| UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state,
        };
        scene.on_event(at(x, y), ctx);
        scene.on_event(edge(UiElementState::Pressed), ctx);
        scene.on_event(at(x + 1, y), ctx);
        scene.on_event(edge(UiElementState::Released), ctx);
    }

    fn game_rows(scene: &GameScene) -> Vec<String> {
        (0..3)
            .map(|index| scene.debug_save_row_name(index).expect("панель сейвов"))
            .collect()
    }

    /// Строки 0/1 окна сейвов во всех четырёх входах. Оригинал различает ЗАПИСЬ и ЗАГРУЗКУ, а не главное меню и игру: {ДИЗ} `sub_4809B0(1)` (стратегия записи, vtable `0x6889E4`) безусловно пишет в имена строк 0/1 `str_res os_quicksave` («Быстрое сохранение»), даже занятых; `sub_4809B0(2)` (загрузка, `0x6889FC`) оставляет имена из файлов (`sub_47DEA0`) и ставит дефисы только строке без файла. Загрузка из главного меню (`sub_475660` → `setMode(2)`), загрузка в игре (кнопка `load`), окно конца игры (`sub_54FBC0(…, 1)` → `setMode(2)`) — стратегия 2, имена; запись в игре (кнопка `save`) — стратегия 1, «Быстрое сохранение».
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn quick_rows_show_save_names_when_loading_and_the_quicksave_label_when_saving() {
        let assets = real_assets();
        reset_process();
        let mut scene = usual_entry(&assets);
        settle_scene(&mut scene);
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        let dir = saves_dir("quick-rows");
        for (file, name) in [
            ("save0.json", "Первый"),
            ("save1.json", "Второй"),
            ("save2.json", "Третий"),
        ] {
            let mut data = scene.snapshot().expect("мир осел");
            data.header.description = name.to_owned();
            saves::save_to_file(slot_file(&dir, file), &data).expect("сейв записан");
        }
        let names = vec![
            String::from("Первый"),
            String::from("Второй"),
            String::from("Третий"),
        ];
        let quick = scene.debug_str_res("os_quicksave").trim().to_owned();
        assert!(!quick.is_empty(), "предусловие: подпись os_quicksave есть");
        scene.debug_set_saves_dir(dir.clone());

        // Игра → загрузка.
        let _ = key(&mut scene, KeyCode::KeyM, &mut ctx);
        let (x, y) = button(&mut scene, "load");
        jitter_click(&mut scene, x, y, &mut ctx);
        assert_eq!(game_rows(&scene), names, "игра → загрузка: имена сейвов");

        // Игра → запись.
        let (x, y) = button(&mut scene, "save");
        jitter_click(&mut scene, x, y, &mut ctx);
        assert_eq!(
            game_rows(&scene),
            vec![quick.clone(), quick.clone(), names[2].clone()],
            "игра → запись: две быстрые строки подписаны «Быстрое сохранение» (sub_4809B0(1))"
        );

        // Снова загрузка: порт перечитывает строки — имена возвращаются.
        let (x, y) = button(&mut scene, "load");
        jitter_click(&mut scene, x, y, &mut ctx);
        assert_eq!(game_rows(&scene), names, "запись → загрузка: снова имена");
        let _ = key(&mut scene, KeyCode::Escape, &mut ctx);
        assert!(
            scene.debug_options_mode().is_none(),
            "Esc закрыл меню игрока"
        );

        // Окно конца игры (режим 2).
        kdgame::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
        assert!(
            scene.debug_options_mode().is_some(),
            "окно конца игры поднято"
        );
        assert_eq!(game_rows(&scene), names, "конец игры: имена сейвов");

        // Главное меню → загрузка.
        let mut menu = MenuScene::open(assets.clone(), "GameMenu", SystemConfig::default());
        menu.set_saves_dir(dir.clone());
        let _ = click_menu(&mut menu, "load", &mut ctx);
        let menu_rows: Vec<String> = (0..3)
            .map(|index| menu.saveload_row_name(index).expect("экран списка"))
            .collect();
        assert_eq!(
            menu_rows, names,
            "главное меню → загрузка: те же имена, что игра → загрузка"
        );
        let _ = std::fs::remove_dir_all(dir.parent().expect("каталог теста"));
    }

    // -- приёмка 2: битый файл/чужая версия → сообщение, меню живо -----------------

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_broken_or_foreign_slot_is_refused_with_a_message_and_everything_survives() {
        let assets = real_assets();
        reset_process();
        runtime::install(probe_runtime());
        campaign::with(|_live| {});
        let dir = saves_dir("broken");
        let mut data = full_save_data();
        data.header.format_version = 999;

        // Экран загрузки с БИТЫМ save0 и ЧУЖОЙ ВЕРСИЕЙ save1.
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        let mut menu = MenuScene::open(assets.clone(), "GameMenu", SystemConfig::default());
        menu.set_saves_dir(dir.clone());
        std::fs::write(slot_file(&dir, "save0.json"), b"not a save at all").expect("junk");
        saves::save_to_file(slot_file(&dir, "save1.json"), &data).expect("wrong version file");
        let _ = click_menu(&mut menu, "load", &mut ctx);

        // save0: мусор — сообщение, смены сцены нет, меню живо.
        let (x, y) = menu_slot_row(&mut menu, 0);
        let _ = click_menu_at(&mut menu, x, y, &mut ctx);
        let (x, y) = menu_button(&mut menu, "ok");
        let command = click_menu_at(&mut menu, x, y, &mut ctx);
        assert!(!matches!(command, SceneCmd::Switch(_) | SceneCmd::Quit));
        let error = menu
            .saveload_error()
            .expect("отказ обязан оставить сообщение на экране загрузки");
        assert!(
            error.contains("not a KDR save"),
            "битый файл назван своим отказом: {error}"
        );

        // save1: чужая версия — «Wrong save version»-класс, процесс жив.
        let (x, y) = menu_slot_row(&mut menu, 1);
        let _ = click_menu_at(&mut menu, x, y, &mut ctx);
        let (x, y) = menu_button(&mut menu, "ok");
        let command = click_menu_at(&mut menu, x, y, &mut ctx);
        assert!(!matches!(command, SceneCmd::Switch(_) | SceneCmd::Quit));
        let error = menu.saveload_error().expect("сообщение о версии");
        assert!(
            error.contains("wrong save version 999"),
            "чужая версия названа своим отказом: {error}"
        );
        // Меню продолжает отвечать: cancel возвращает в GameMenu.
        let (x, y) = menu_button(&mut menu, "cancel");
        let _ = click_menu_at(&mut menu, x, y, &mut ctx);
        assert_eq!(menu.active_form(), "GameMenu", "отказ вернул в GameMenu");

        // И F9 с битым квиксейвом в игре: сообщение в ленту, процесс жив.
        std::fs::write(slot_file(&dir, "quicksave.json"), b"junk").expect("junk quick");
        let mut scene = usual_entry(&assets);
        scene.debug_set_saves_dir(dir.clone());
        let command = key(&mut scene, KeyCode::F9, &mut ctx);
        assert!(!matches!(command, SceneCmd::Switch(_)));
        assert!(
            scene
                .debug_messages()
                .iter()
                .any(|line| line.contains("Загрузка")),
            "F9 с битым файлом обязан сообщить в ленту: {:?}",
            scene.debug_messages()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -- экран загрузки главного меню: клавиши и двойной щелчок (`SaveLoad` по оригиналу) ----

    fn menu_key(
        menu: &mut MenuScene,
        code: KeyCode,
        pressed: bool,
        ctx: &mut SceneCtx,
    ) -> SceneCmd {
        menu.on_event(
            UiEvent::Key {
                code,
                state: if pressed {
                    UiElementState::Pressed
                } else {
                    UiElementState::Released
                },
                repeat: false,
            },
            ctx,
        )
    }

    /// Клик с дрожью руки: нажатие, сдвиг на пиксель, отпускание.
    fn jitter_click_menu(menu: &mut MenuScene, x: i32, y: i32, ctx: &mut SceneCtx) -> SceneCmd {
        menu.on_event(UiEvent::MouseMove { x, y }, ctx);
        let down = menu.on_event(UiEvent::MouseDown, ctx);
        menu.on_event(UiEvent::MouseMove { x: x + 1, y }, ctx);
        let up = menu.on_event(UiEvent::MouseUp, ctx);
        if matches!(down, SceneCmd::Switch(_)) {
            down
        } else {
            up
        }
    }

    /// Стрелки и `Enter` действуют по ОТПУСКАНИЮ ({ДИЗ} `sub_47FC00`, массив `0x70DB88`), `Esc` экран не закрывает ({ДИЗ} ни `LoadingMenu`, ни `OptionsScreen` его не читают).
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_loading_screen_answers_arrows_and_enter_and_ignores_escape() {
        let assets = real_assets();
        reset_process();
        runtime::install(probe_runtime());
        campaign::with(|_live| {});
        let dir = saves_dir("menu-keys");
        let mut data = full_save_data();
        // Имя строки — описание сейва; пустое имя оригинал не грузит (`sub_47E850`).
        data.header.description = String::from("сейв 2");
        saves::save_to_file(slot_file(&dir, "save2.json"), &data).expect("save2");
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        let mut menu = MenuScene::open(assets.clone(), "GameMenu", SystemConfig::default());
        menu.set_saves_dir(dir.clone());
        let _ = click_menu(&mut menu, "load", &mut ctx);

        let _ = menu_key(&mut menu, KeyCode::Escape, true, &mut ctx);
        let _ = menu_key(&mut menu, KeyCode::Escape, false, &mut ctx);
        assert!(
            menu.save_slot_rect(0).is_some(),
            "`Esc` экран загрузки не закрывает"
        );
        for _ in 0..2 {
            let _ = menu_key(&mut menu, KeyCode::ArrowDown, true, &mut ctx);
            let _ = menu_key(&mut menu, KeyCode::ArrowDown, false, &mut ctx);
        }
        let pressed = menu_key(&mut menu, KeyCode::Enter, true, &mut ctx);
        assert!(
            !matches!(pressed, SceneCmd::Switch(_)),
            "нажатие `Enter` ещё ничего не делает"
        );
        let released = menu_key(&mut menu, KeyCode::Enter, false, &mut ctx);
        assert!(
            matches!(released, SceneCmd::Switch(_)),
            "отпускание `Enter` грузит выбранную строку save2; отказ: {:?}",
            menu.saveload_error()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Двойной щелчок по строке грузит её ({ДИЗ} `sub_47FC90` → `LoadStrategy::vt[2]` = `sub_47F6C0`); два щелчка с паузой дольше `GetDoubleClickTime` (500 мс) только выбирают.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_double_click_on_a_row_of_the_loading_screen_loads_it() {
        let assets = real_assets();
        reset_process();
        runtime::install(probe_runtime());
        campaign::with(|_live| {});
        let dir = saves_dir("menu-double");
        let mut data = full_save_data();
        // Имя строки — описание сейва; пустое имя оригинал не грузит (`sub_47E850`).
        data.header.description = String::from("сейв 3");
        saves::save_to_file(slot_file(&dir, "save3.json"), &data).expect("save3");
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        let mut menu = MenuScene::open(assets.clone(), "GameMenu", SystemConfig::default());
        menu.set_saves_dir(dir.clone());
        let _ = click_menu(&mut menu, "load", &mut ctx);
        let (x, y) = menu_slot_row(&mut menu, 3);

        let first = jitter_click_menu(&mut menu, x, y, &mut ctx);
        assert!(!matches!(first, SceneCmd::Switch(_)));
        std::thread::sleep(Duration::from_millis(600));
        let slow = jitter_click_menu(&mut menu, x, y, &mut ctx);
        assert!(
            !matches!(slow, SceneCmd::Switch(_)),
            "600 мс между щелчками — не двойной"
        );
        let fast = jitter_click_menu(&mut menu, x, y, &mut ctx);
        assert!(
            matches!(fast, SceneCmd::Switch(_)),
            "второй щелчок сразу за первым — двойной, грузит save3"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -- F5 без гейта, ротация save0↔save1, F9 ----

    /// У оригинала квиксейв НИЧЕГО не проверяет и РОТИРУЕТСЯ между `save0` и `save1` — {ПСК
    /// sub_465200}: слот для записи = более старый из двух по mtime файла (`sub_4649F0`; обеих
    /// пустых — `save0`), подпись `os_quicksave`; быстрого слота-файла у оригинала НЕТ.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn f5_writes_without_gates_rotates_save0_save1_and_f9_loads_the_newer() {
        let assets = real_assets();
        reset_process();
        let dir = saves_dir("quick");
        let mut scene = usual_entry(&assets);
        scene.debug_set_saves_dir(dir.clone());
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        let save0 = slot_file(&dir, "save0.json");
        let save1 = slot_file(&dir, "save1.json");
        let quick = slot_file(&dir, "quicksave.json");

        // Приёмка 3: у самого квиксейва ноль проверок (`sub_465200`) — но клавиша доходит до
        // него только из `UsualInputManager`, а тот не тикает, пока очередь актов непуста
        // (`sub_510260`, {ДИЗ 0x510260}): F5 посреди доигрывающего разговора у оригинала
        // невозможен. Поэтому разговор поднимается и ДОИГРЫВАЕТ, след его — в куске `pol`.
        runtime::with(&assets, |rt| {
            rt.talk("moru", &mut |_item| false);
        });
        settle_scene(&mut scene);
        let soldier = scene.debug_snapshot().selected.expect("боец");
        scene.debug_set_current_mp(soldier, 9);
        let command = key(&mut scene, KeyCode::F5, &mut ctx);
        assert!(
            !matches!(command, SceneCmd::Switch(_)),
            "F5 не меняет сцену"
        );
        assert!(save0.exists(), "первый F5 пишет более старый слот -- save0");
        assert!(
            !quick.exists(),
            "быстрого слота-файла у ротации нет (как у оригинала)"
        );
        let first: SaveData = saves::load_from_file(&save0).expect("save0 читается");
        assert!(
            first.pol.as_ref().is_some_and(|pol| pol.talks >= 1),
            "сейв из живого разговора несёт его след (счётчик разговоров куска pol)"
        );
        let saved_line = scene.debug_str_res("mm_gamesaved");
        assert!(
            scene.debug_messages().contains(&saved_line),
            "после F5 лента обязана нести «{saved_line}»; лента: {:?}",
            scene.debug_messages()
        );

        // Ротация: после записи save0 «свежее». Уводим его mtime в прошлое детерминированно
        // (файловое время — единственный вход выбора слота), второй F5 обязан писать save1.
        age_file(&save0);
        scene.debug_set_current_mp(soldier, 4);
        settle_scene(&mut scene);
        let _ = key(&mut scene, KeyCode::F5, &mut ctx);
        assert!(save1.exists(), "второй F5 пишет более старый слот -- save1");
        let second: SaveData = saves::load_from_file(&save1).expect("save1 читается");

        // Мир уехал → F9 читает более СВЕЖИЙ из пары (save1: mp=4, не save0: mp=9).
        scene.debug_set_current_mp(soldier, 2);
        settle_scene(&mut scene);
        let command = key(&mut scene, KeyCode::F9, &mut ctx);
        let loaded = loaded_world(command, &mut ctx);
        let reloaded_mp = loaded
            .entities
            .as_deref()
            .expect("раскладка после F9")
            .iter()
            .find(|body| body.number == soldier)
            .and_then(|body| body.placement.current_mp);
        assert_eq!(
            reloaded_mp,
            Some(4),
            "F9 взял более свежий слот (save1, mp=4), а не старый (save0, mp=9)"
        );
        assert_eq!(loaded.purse, second.purse, "и кошелек тоже");

        // Приёмка 4: F9 без пары файлов — сообщение, процесс жив, сцены не сменилось.
        let empty = saves_dir("quick-empty");
        let mut scene = usual_entry(&assets);
        scene.debug_set_saves_dir(empty.clone());
        settle_scene(&mut scene);
        let command = key(&mut scene, KeyCode::F9, &mut ctx);
        assert!(
            !matches!(command, SceneCmd::Switch(_)),
            "F9 без файла не меняет сцену"
        );
        assert!(
            scene
                .debug_messages()
                .iter()
                .any(|line| line.contains("Загрузка")),
            "F9 без файла обязан сообщить в ленту: {:?}",
            scene.debug_messages()
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    // -- вопрос перезаписи занятого слота (mm_resaving) -----------------------------

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn saving_over_an_occupied_slot_asks_and_only_yes_writes() {
        let assets = real_assets();
        reset_process();
        let dir = saves_dir("resave");
        let mut scene = usual_entry(&assets);
        scene.debug_set_saves_dir(dir.clone());
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        ui_save_into_slot(&mut scene, &mut ctx, 0);
        let path = slot_file(&dir, "save0.json");
        let first: SaveData = saves::load_from_file(&path).expect("первый сейв");

        // Мир уехал, игрок снова жмет «сохранить» в ЗАНЯТЫЙ слот — вопрос `mm_resaving`.
        mutate_after_save(&mut scene);
        let _ = key(&mut scene, KeyCode::KeyM, &mut ctx);
        let (x, y) = button(&mut scene, "save");
        let _ = click(&mut scene, x, y, &mut ctx);
        let (x, y) = slot_row(&mut scene, 0);
        let _ = click(&mut scene, x, y, &mut ctx);
        let (x, y) = button(&mut scene, "ok");
        let _ = click(&mut scene, x, y, &mut ctx);
        assert!(
            scene.debug_save_question_pending(),
            "перезапись занятого слота обязана спросить «Перезаписать игру?»"
        );

        // «Нет» (клавиатура, слот 37): вопрос закрыт, файл НЕ перезаписан.
        let _ = key(&mut scene, KeyCode::KeyN, &mut ctx);
        assert!(!scene.debug_save_question_pending());
        let after_no = saves::load_from_file(&path).expect("файл на месте");
        assert_eq!(
            after_no.entities, first.entities,
            "отказ от перезаписи не трогает файл"
        );

        // Повтор → «да» (Y): файл перезаписан текущим миром.
        let (x, y) = button(&mut scene, "ok");
        let _ = click(&mut scene, x, y, &mut ctx);
        let _ = key(&mut scene, KeyCode::KeyY, &mut ctx);
        assert!(!scene.debug_save_question_pending());
        let after_yes = saves::load_from_file(&path).expect("перезаписанный файл");
        let now = scene.snapshot().expect("мир осел");
        assert_eq!(
            after_yes.entities, now.entities,
            "согласие перезаписало файл текущим миром"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -- `-load` на старте (DeferredLoad путь) ---------------------------------------

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn dash_load_boots_into_the_saved_slot() {
        let assets = real_assets();
        reset_process();
        let dir = saves_dir("boot");
        let mut scene = usual_entry(&assets);
        settle_scene(&mut scene);
        let snapshot = scene.debug_snapshot();
        let soldier = snapshot.selected.expect("боец");
        scene.debug_set_current_mp(soldier, 6);
        settle_scene(&mut scene);
        let before = scene.snapshot().expect("осел");
        saves::save_to_file(slot_file(&dir, "save1.json"), &before).expect("write");

        reset_process();
        runtime::install(probe_runtime());
        let (sound, text) = ctx_parts();
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        let node = deferred_load_node_from(
            assets,
            "save1",
            &dir,
            &DebugOptions::default(),
            &SystemConfig::default(),
        );
        let loaded = loaded_world(SceneCmd::Switch(node), &mut ctx);
        assert_eq!(
            body_content(&loaded),
            body_content(&before),
            "-load вернул мир из слота (содержимое тел)"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -- граф меню: кнопка load больше не инертна ------------------------------------

    #[test]
    fn the_load_button_of_the_game_menu_opens_the_loading_screen() {
        assert_eq!(
            next_menu("GameMenu", MenuAction::Load),
            Transition::LoadMenu,
            "TD-M02: код 2 ведет на экран загрузки, а не в никуда"
        );
    }

    // -- `-load` с несуществующим слотом: внятная диагностика, не паника -------------

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn dash_load_with_a_missing_or_unknown_slot_stays_a_honest_message() {
        let assets = real_assets();
        reset_process();
        let dir = saves_dir("boot-miss");

        // Незнакомое имя: диагностика называет введённое имя и перечисляет слоты,
        // процесс остается живым канвасом (не паника, не зависание).
        let node = deferred_load_node_from(
            assets.clone(),
            "save9",
            &dir,
            &DebugOptions::default(),
            &SystemConfig::default(),
        );
        assert!(
            matches!(node, SceneNode::Canvas(_)),
            "незнакомый слот — диагностический канвас, не крах"
        );
        let message = saves::unknown_slot_message("save9");
        assert!(message.contains("save9"));
        assert!(message.contains("save7"), "список слотов назван: {message}");

        // Существующий слот с ОТСУТСТВУЮЩИМ файлом: отказ с текстом чтения — тоже канвас.
        let node = deferred_load_node_from(
            assets,
            "save3",
            &dir,
            &DebugOptions::default(),
            &SystemConfig::default(),
        );
        assert!(
            matches!(node, SceneNode::Canvas(_)),
            "нет файла — диагностический канвас с текстом ошибки"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Запись в ещё не созданный `saves` создаёт каталог; файл лежит в `<saves>/<слот>`, список слотов его
/// видит, загрузка находит; пустые слоты подписаны пустой строкой, как в оригинале.
#[test]
fn saving_creates_the_saves_dir_and_the_slot_list_and_load_find_the_file() {
    live_campaign();
    let root = std::env::temp_dir().join(format!("kdr-save-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let saves_dir = root.join("saves");
    let path = saves::slot_path(&saves_dir, SaveSlot::Three);
    assert_eq!(path, saves_dir.join("save3.json"));
    let mut data = full_save_data();
    data.header.description = String::from("Мой слот");
    saves::save_to_file(&path, &data).expect("запись создаёт каталог");
    assert!(root.join("saves").join("save3.json").is_file());
    assert!(!root.join("saves").join("saves").exists());

    let rows = saves::slot_rows(&saves_dir, &assets());
    for row in &rows {
        if row.slot == SaveSlot::Three {
            assert!(row.occupied && row.readable);
            // Левая колонка — имя слота, правая — время записи `HH:MM DD/MM/YY` (`sub_47DEA0`); номер слота в строке не пишется.
            assert_eq!(row.caption, "Мой слот");
            assert_eq!(row.stamp.len(), "15:02 05/10/26".len());
        } else {
            assert!(!row.occupied);
            assert_eq!(row.caption, "");
            assert_eq!(row.stamp, "");
        }
    }
    assert!(saves::load_from_file(&path).is_ok());
    let _ = std::fs::remove_dir_all(&root);
}

/// Время в правой колонке строки слота — формат `sub_47DEA0` (часы:минуты день/месяц/год).
#[test]
fn the_slot_stamp_follows_the_original_format() {
    assert_eq!(saves::format_stamp(0), "00:00 01/01/70");
    assert_eq!(saves::format_stamp(1_791_212_520), "15:02 05/10/26");
}

/// Сейв, записанный до того, как порт понимал событие 9 (переход к игроку): взломанный робот
/// остался в `eliminate` записью своего имени. При входе на уровень тело стороны игрока с этим
/// именем снимает непривязанную запись, а запись, которую уже привязало одноимённое тело-НЕигрок,
/// не трогает.
#[test]
fn a_body_that_joined_the_player_before_the_save_leaves_the_eliminate_on_entry() {
    runtime::reset();
    campaign::reset();
    runtime::install(probe_runtime());
    drive(|runtime| {
        runtime.enter_level("h_house", 0, &["husky".to_owned()]);
        runtime.eliminate_spawn("guard_a", 7, "guards");
        runtime.eliminate_spawn("guard_b", 8, "guards");
        runtime.eliminate_spawn("guard_b", 9, "guards");
    });
    assert_eq!(watched_eliminate(), ["guard_a", "guard_b", "guard_b"]);
    // Повторный вход (загрузка): номера отвязаны. Один guard_b по-прежнему враг, второй — у
    // игрока, guard_a — у игрока.
    drive(|runtime| {
        runtime.enter_level("h_house", 0, &["husky".to_owned()]);
        runtime.eliminate_spawn("guard_b", 9, "guards");
        runtime.eliminate_drop_joined("guard_b");
    });
    assert_eq!(
        watched_eliminate(),
        ["guard_a", "guard_b"],
        "снята только непривязанная запись guard_b"
    );
    drive(|runtime| {
        runtime.eliminate_drop_joined("guard_b");
        runtime.eliminate_drop_joined("guard_a");
    });
    assert_eq!(
        watched_eliminate(),
        ["guard_b"],
        "привязанный к живому врагу guard_b остаётся"
    );
}
