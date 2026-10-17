//! Импорт сейвов оригинала `.sav` (архив `MSAV`, `docs/saves-original-format.md` §2, сверено с
//! настоящими сейвами 1.64 под wine — `tests/fixtures/msav/`).
//!
//! # Контейнер
//! Заголовок 36 байт: `"MSAV\0"` + 3 байта мусора, версия (`u32`, у 1.64 — 22), число кусков,
//! смещение оглавления, резерв `0`, затем `1`, `64` (≥ 0x0B) и ещё одно слово. Тела кусков —
//! `[u32 длина][байты]` с байта 36. Оглавление в конце: на кусок `имя\0` + `u32` смещение тела.
//!
//! # Устройство импорта
//! Разбор каждого куска чистый и строгий ([`fields::Fields::finish`]): кусок обязан кончиться
//! ровно там, где кончается раскладка. Сборку модели порта ([`SaveData`]) ведёт [`import`]: ему
//! нужен каталог игры, потому что часть состояния оригинал держит только именами (тексты новостей,
//! строки таблиц людей, узлы скриптов), а порт — готовыми записями.
//!
//! Что не переведено и почему — [`ImportReport::skipped`] и `docs/saves-original-format.md` §9.

pub mod alignment;
pub mod chunks;
pub mod display;
pub mod entities;
pub mod fields;
pub mod logic_frame;
pub mod players;
pub mod scripts;
pub mod things;

use super::{
    SaveAlignment, SaveCampaign, SaveData, SaveEnemyDetector, SaveError, SaveHandbook, SaveLevels,
    SaveOrigin, SavePurse,
};
use crate::data::Assets;
use crate::logic::destroyed_memory::Memory as DestroyedMemory;
use crate::logic::door_memory::Memory as DoorMemory;
use crate::logic::kills::Kills;
use crate::logic::pol::runtime::PolRuntime;
use fields::format_error;
use mll_core::text::decode_cp1251;

/// Подпись архива `MSAV` (`"MSAV\0"`, `[ДАН 0x6899C8]`).
pub const MSAV_MAGIC: [u8; 5] = *b"MSAV\0";

/// Размер заголовка архива (`[ДИЗ 0x490EF8..0x490F6F]`, сверено с файлами).
pub const MSAV_HEADER_LEN: usize = 36;

/// Похож ли файл на `.sav` оригинала.
#[must_use]
pub fn looks_like_msav(bytes: &[u8]) -> bool {
    bytes.starts_with(&MSAV_MAGIC)
}

/// Имя слота и уровень сейва — всё, что нужно строке списка слотов (без полного перевода).
///
/// # Errors
/// [`SaveError::BadMagic`]/[`SaveError::Format`] — контейнер или оба куска не разбираются.
pub fn peek(bytes: &[u8]) -> Result<(String, String), SaveError> {
    let archive = parse(bytes)?;
    Ok((
        chunks::description(archive.required("description")?)?,
        chunks::level_name(archive.required("Lvdta")?)?,
    ))
}

/// Один кусок архива: имя из оглавления, смещение тела и сами байты (без поля длины).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsavChunk<'a> {
    pub name: String,
    pub offset: usize,
    pub data: &'a [u8],
}

/// Разобранный архив `MSAV`: версия и куски в порядке оглавления.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsavArchive<'a> {
    pub version: u32,
    pub chunks: Vec<MsavChunk<'a>>,
}

impl<'a> MsavArchive<'a> {
    /// Байты куска по имени.
    #[must_use]
    pub fn chunk(&self, name: &str) -> Option<&'a [u8]> {
        self.chunks
            .iter()
            .find(|chunk| chunk.name == name)
            .map(|chunk| chunk.data)
    }

    /// Кусок, без которого сейв не сейв.
    fn required(&self, name: &str) -> Result<&'a [u8], SaveError> {
        self.chunk(name)
            .ok_or_else(|| format_error(format!("в сейве нет куска {name}")))
    }
}

fn read_u32(bytes: &[u8], at: usize) -> Result<u32, SaveError> {
    bytes
        .get(at..at + 4)
        .and_then(|raw| raw.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or_else(|| format_error(format!("MSAV: обрыв на слове {at:#x}")))
}

/// Разобрать контейнер: заголовок, оглавление, тела кусков.
///
/// # Errors
/// [`SaveError::BadMagic`] — не `MSAV`; [`SaveError::Format`] — оглавление или кусок за концом файла.
pub fn parse(bytes: &[u8]) -> Result<MsavArchive<'_>, SaveError> {
    if !looks_like_msav(bytes) || bytes.len() < MSAV_HEADER_LEN {
        return Err(SaveError::BadMagic);
    }
    let version = read_u32(bytes, 8)?;
    let count = read_u32(bytes, 12)? as usize;
    let toc = read_u32(bytes, 16)? as usize;
    // В оглавлении на кусок не меньше пяти байт (имя с нулём и смещение): больше кусков, чем
    // файл вмещает, — битый заголовок, а не повод просить память.
    if count > bytes.len() / 5 {
        return Err(format_error(format!(
            "MSAV: число кусков {count} не по размеру файла"
        )));
    }
    let mut chunks = Vec::with_capacity(count);
    let mut at = toc;
    for _ in 0..count {
        let end = bytes
            .get(at..)
            .and_then(|rest| rest.iter().position(|&byte| byte == 0))
            .map(|len| at + len)
            .ok_or_else(|| format_error(format!("MSAV: имя куска за концом файла ({at:#x})")))?;
        let name = decode_cp1251(&bytes[at..end]);
        let offset = read_u32(bytes, end + 1)? as usize;
        at = end + 5;
        let len = read_u32(bytes, offset)? as usize;
        let data = bytes
            .get(offset + 4..offset + 4 + len)
            .ok_or_else(|| format_error(format!("MSAV: кусок {name} за концом файла")))?;
        chunks.push(MsavChunk { name, offset, data });
    }
    Ok(MsavArchive { version, chunks })
}

/// Что импорт понял и что оставил.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Версия `MSAV`.
    pub version: u32,
    /// Куски, переведённые в модель.
    pub imported: Vec<String>,
    /// Куски, оставленные как есть: имя, длина и причина.
    pub skipped: Vec<(String, usize, &'static str)>,
    /// Блоки образа `levels.dat`: названы картой / всего.
    pub level_blocks: (usize, usize),
    /// Замечания по ходу: что подставлено вместо отсутствующего, что не сошлось.
    pub notes: Vec<String>,
}

impl ImportReport {
    fn done(&mut self, chunk: &str) {
        self.imported.push(chunk.to_owned());
    }
}

/// Куски, которые оригинал пишет, а порту не нужны, и почему.
const NOT_NEEDED: [(&str, &str); 15] = [
    (
        "logic_quests",
        "сервер заданий игры 2002 года: имена заданий (syndicate_03, quest_hacker_01_00) не совпадают с заданиями скриптов ремастера, пары нет",
    ),
    (
        "logic_helper",
        "подсказки-помощники игры 2002 года: в ремастере такого механизма нет",
    ),
    (
        "logic_first_phrase",
        "кто из героев уже сказал первую реплику (игра 2002 года); в ремастере такого списка нет",
    ),
    (
        "uc_leveldescs",
        "порт не выдаёт уникальных имён вида основа:номер",
    ),
    ("uc_objectdescs", "то же: производная от uc_leveldescs"),
    ("logic_menus", "состояние окон; порт открывает их заново"),
    ("logic_forms_game", "состояние форм интерфейса"),
    ("logic_forms_hidden_movement", "состояние форм интерфейса"),
    ("logic_forms_inventory", "состояние форм интерфейса"),
    ("logic_forms_journal", "состояние форм интерфейса"),
    ("logic_forms_panic", "состояние форм интерфейса"),
    ("logic_forms_shop", "состояние форм интерфейса"),
    ("logic_music_changer", "пик музыки опасности пересоздаётся"),
    (
        "level_vehicles_dead_list",
        "список убитых машин: у порта его нет",
    ),
    (
        "LVLSPOTS",
        "живые эффекты (пятна, дым) — у порта эффекты не едут в сейве",
    ),
];

/// Перевести `.sav` оригинала в модель порта.
///
/// # Errors
/// [`SaveError::BadMagic`]/[`SaveError::Format`] — контейнер или кусок не разбираются.
pub fn import(bytes: &[u8], assets: &Assets) -> Result<(SaveData, ImportReport), SaveError> {
    let archive = parse(bytes)?;
    let mut report = ImportReport {
        version: archive.version,
        ..ImportReport::default()
    };
    let mut data = SaveData::empty_body();
    data.header.origin = Some(SaveOrigin::Msav {
        version: archive.version,
    });
    import_world(&archive, &mut data, &mut report)?;
    import_logic(&archive, assets, &mut data, &mut report)?;
    finish_report(&archive, &mut report);
    Ok((data, report))
}

/// Пересчитать список «не переведено» по тому, что уже отмечено переведённым. Зовётся в конце
/// перевода (и логическим слоем, и сборщиком тел сцены): отметки второго ложатся позже первого.
pub fn finish_report(archive: &MsavArchive<'_>, report: &mut ImportReport) {
    report.skipped.clear();
    for chunk in &archive.chunks {
        if report
            .imported
            .iter()
            .any(|name| name.starts_with(&chunk.name))
        {
            continue;
        }
        let reason = NOT_NEEDED
            .iter()
            .find(|(name, _)| *name == chunk.name)
            .map_or_else(
                || {
                    if chunk.name == "logic_scr_scenes" && archive.version <= fields::GAME_2002_VERSION
                    {
                        "сцены игры 2002 года (UsualSceneFactory): другой механизм, чем у скриптов ремастера, пары нет"
                    } else if chunk.name == "Lvdta" && archive.version <= fields::GAME_2002_VERSION {
                        "описание объектов карты в старом виде (без флагов «разрушен»); разрушенное берётся из logic_objects_mgr"
                    } else {
                        "ещё не переведён"
                    }
                },
                |(_, reason)| *reason,
            );
        report
            .skipped
            .push((chunk.name.clone(), chunk.data.len(), reason));
    }
}

/// Половина «мир»: имя слота, уровень.
fn import_world(
    archive: &MsavArchive<'_>,
    data: &mut SaveData,
    report: &mut ImportReport,
) -> Result<(), SaveError> {
    data.header.description = chunks::description(archive.required("description")?)?;
    report.done("description");
    data.header.level = chunks::level_name(archive.required("Lvdta")?)?;
    Ok(())
}

/// Половина «логика»: простые куски.
fn import_logic(
    archive: &MsavArchive<'_>,
    assets: &Assets,
    data: &mut SaveData,
    report: &mut ImportReport,
) -> Result<(), SaveError> {
    let level = data.header.level.clone();
    data.purse = Some(SavePurse {
        amount: chunks::money(archive.required("logic_money")?)?,
        // Переключателя «деньги считаются» в куске нет — у KDR деньги включены.
        enabled: true,
    });
    report.done("logic_money");
    let (visited, navigation_dirty) = chunks::levels(archive.required("logic_levels")?)?;
    data.levels_visited = Some(SaveLevels {
        visited,
        navigation_dirty,
    });
    report.done("logic_levels");

    let spawner = chunks::spawner(archive.required("logic_spawner")?)?;
    data.header.episode = spawner.episode;
    data.header.phase = spawner.phase;
    data.campaign = Some(SaveCampaign {
        episode: spawner.episode,
        phase: spawner.phase,
        current_level: level.clone(),
        exits: spawner.exits,
        blocked: spawner.blocked,
        pending_entry: (!spawner.pending_entry.is_empty()).then_some(spawner.pending_entry),
        difficulty: Some(spawner.difficulty),
        alignment_overrides: Vec::<SaveAlignment>::new(),
        enemy_detector: SaveEnemyDetector::default(),
        // `.sav` kdgame куска `logic_first_phrase` не несёт (механизм только у `game.exe` 1.8).
        first_phrase: Default::default(),
    });
    report.done("logic_spawner");

    // Отношения фракций: из числового графа оригинала — переопределения поверх `alignment.txt`.
    let detector = chunks::enemy_detector(archive.required("logic_enemy_detector")?)?;
    match std::fs::read(assets.asset("Scripts/Logic/alignment.txt"))
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            crate::logic::alignment::Alignment::parse(&bytes).map_err(|error| error.to_string())
        }) {
        Ok(base) => {
            let converted = alignment::convert(&detector, &base);
            if let Some(campaign) = data.campaign.as_mut() {
                campaign.alignment_overrides = converted.overrides;
                campaign.enemy_detector = converted.runtime;
            }
            report.notes.extend(converted.notes);
        }
        Err(error) => report.notes.push(format!(
            "alignment.txt не прочитан ({error}): отношения фракций не переведены"
        )),
    }
    report.done("logic_enemy_detector");

    // Справочник: три архива (силы появились с версии 4).
    let handbook = SaveHandbook {
        forces: match archive.chunk("logic_force_handbook") {
            Some(bytes) => chunks::handbook(bytes, "logic_force_handbook")?,
            None => Vec::new(),
        },
        things: chunks::handbook(
            archive.required("logic_thing_handbook")?,
            "logic_thing_handbook",
        )?,
        entities: chunks::handbook(
            archive.required("logic_entity_handbook")?,
            "logic_entity_handbook",
        )?,
    };
    data.handbook = Some(handbook);
    for name in [
        "logic_force_handbook",
        "logic_thing_handbook",
        "logic_entity_handbook",
    ] {
        report.done(name);
    }

    import_memory(archive, &level, data, report)?;
    import_scripts(archive, assets, data, report)
}

/// Скриптовая кампания, журнал, новости, список допущенных героев.
fn import_scripts(
    archive: &MsavArchive<'_>,
    assets: &Assets,
    data: &mut SaveData,
    report: &mut ImportReport,
) -> Result<(), SaveError> {
    let (last_id, records) = chunks::diary(archive.required("logic_diary")?)?;
    let news = chunks::news(archive.required("logic_news")?)?;
    // Бойцы отряда: люди стороны игрока (младший байт слова вида = 4).
    let squad: Vec<String> =
        entities::decode_versioned(archive.required("logic_entities")?, archive.version)?
            .into_iter()
            .filter(|body| body.class == entities::BodyClass::Human && body.word & 0xFF == 4)
            .map(|body| body.name)
            .collect();
    if archive.version <= fields::GAME_2002_VERSION {
        import_scripts_2002(
            archive,
            assets,
            data,
            report,
            (last_id, records),
            &news,
            squad,
        );
        return Ok(());
    }
    let campaign = scripts::decode(archive.required("logic_scr_scenes")?)?;
    data.hero_roster = Some(
        campaign
            .roster
            .iter()
            .map(|(name, count)| (name.clone(), *count))
            .collect(),
    );
    // Список оригинала читается как есть: `sub_5C2A50` чистит таблицу и пишет её из куска.
    data.hero_roster_rev = Some(super::HERO_ROSTER_REV);
    let mut runtime = PolRuntime::load(assets);
    match runtime.apply_original(&campaign) {
        Ok(applied) => {
            report.notes.push(format!(
                "кампания: счётчиков {}, триггеров {}, условий {}, квестов {}, задач {}; без пары в сейве {}, без пары в порте {} {:?}",
                applied.counters,
                applied.triggers,
                applied.conditions,
                applied.quests,
                applied.tasks,
                applied.fresh,
                applied.unmatched.len(),
                &applied.unmatched[..applied.unmatched.len().min(80)]
            ));
            runtime.apply_original_journal(last_id, records, &campaign);
            if let Err(error) = runtime.apply_original_news(&news) {
                report.notes.push(format!("новости не перенесены: {error}"));
            }
            let corpses = campaign.groups[0]
                .iter()
                .filter(|(_, count)| *count > 0)
                .map(|(name, _)| name.clone());
            runtime.apply_original_world(
                &data.header.level,
                data.header.phase,
                data.header.episode,
                corpses,
                squad,
            );
            data.pol = Some(runtime.snapshot());
            for name in ["logic_scr_scenes", "logic_diary", "logic_news"] {
                report.done(name);
            }
        }
        Err(reason) => report.notes.push(format!(
            "кампания скриптов не перенесена ({reason}); журнал и новости остаются как после новой игры"
        )),
    }
    Ok(())
}

/// Сейв игры 2002 года (`MSAV` версии 4): сценарное состояние (`logic_scr_scenes`, `logic_quests`,
/// `logic_helper`, `logic_first_phrase`) — другой механизм, чем у скриптов ремастера, и пары в
/// порте не имеет; переносятся журнал, новости и зеркала мира.
fn import_scripts_2002(
    archive: &MsavArchive<'_>,
    assets: &Assets,
    data: &mut SaveData,
    report: &mut ImportReport,
    diary: (i32, Vec<crate::logic::pol::journal::Record>),
    news: &[String],
    squad: Vec<String>,
) {
    let (last_id, records) = diary;
    let mut runtime = PolRuntime::load(assets);
    let empty = scripts::Campaign {
        keys: Vec::new(),
        groups: Default::default(),
        roster: Vec::new(),
        nodes: Vec::new(),
        tail_count: 0,
        tail_bytes: &[],
    };
    runtime.apply_original_journal(last_id, records, &empty);
    // Новости: берутся те, что есть в таблице порта; чужие имена (в сейве 2002 года первым
    // лежит заголовок таблицы `sys_name`) называются в замечании.
    let (known, unknown): (Vec<String>, Vec<String>) = news.iter().cloned().partition(|name| {
        runtime
            .apply_original_news(std::slice::from_ref(name))
            .is_ok()
    });
    if let Err(error) = runtime.apply_original_news(&known) {
        report.notes.push(format!("новости не перенесены: {error}"));
    }
    if !unknown.is_empty() {
        report.notes.push(format!(
            "новости без пары в таблице порта (не перенесены): {unknown:?}"
        ));
    }
    // Мёртвые по имени: герои из списка убитых героев сейва (у игры 2002 года куска с
    // кампанией, где оригинал держит этот список, нет).
    let dead = chunks::name_set(
        archive.chunk("level_heroes_dead_list").unwrap_or_default(),
        "level_heroes_dead_list",
    )
    .unwrap_or_default();
    runtime.apply_original_world(
        &data.header.level,
        data.header.phase,
        data.header.episode,
        dead,
        squad,
    );
    data.pol = Some(runtime.snapshot());
    for name in ["logic_diary", "logic_news"] {
        report.done(name);
    }
    report.notes.push(
        "сейв игры 2002 года (MSAV версии 4): сценарное состояние (logic_scr_scenes, logic_quests, logic_helper, logic_first_phrase) не перенесено, скрипты ремастера начинаются с начала; список допущенных героев не заполнен"
            .to_owned(),
    );
}

/// Память партии: убитые, употреблённые и разрушенные объекты, открытые двери.
fn import_memory(
    archive: &MsavArchive<'_>,
    level: &str,
    data: &mut SaveData,
    report: &mut ImportReport,
) -> Result<(), SaveError> {
    let mut kills = Kills::new();
    for record in chunks::dead_records(archive.required("level_all_dead_list")?)? {
        kills.counters.push_imported(
            record.kind as i32,
            &record.people,
            &record.label,
            &record.zone,
            record.counter,
            record.generation as i32,
        );
    }
    kills.counters.adopt_generation();
    for name in chunks::name_set(
        archive.required("level_heroes_dead_list")?,
        "level_heroes_dead_list",
    )? {
        kills.dead_heroes.record_death(&name);
    }
    for name in chunks::name_set(
        archive.required("level_traders_dead_list")?,
        "level_traders_dead_list",
    )? {
        kills.dead_traders.record_death(&name);
    }
    data.kills = Some(kills);
    report.done("level_all_dead_list");
    report.done("level_heroes_dead_list");
    report.done("level_traders_dead_list");

    let live = chunks::objects_mgr(archive.required("logic_objects_mgr")?, "logic_objects_mgr")?;
    let mut doors = DoorMemory::new();
    let mut destroyed = DestroyedMemory::new();
    let mut phases = Vec::new();
    apply_objects(level, &live, &mut doors, &mut destroyed);
    for (name, open) in &live.used {
        if *open != 0 {
            phases.push((name.clone(), 1));
        }
    }
    report.done("logic_objects_mgr");

    // Образ levels.dat: блоки других карт. Привязать к карте можно только блок, у которого
    // каталог не испорчен (в оригинале он портится при первой же записи — см. `level_image`).
    let image = chunks::level_image(archive.required("logic_level_data")?)?;
    for (map, offset) in &image.named {
        let Some((_, bytes)) = image.blocks.iter().find(|(at, _)| at == offset) else {
            continue;
        };
        let block = parse(bytes)?;
        if let Some(objects) = block.chunk("level_objects_data") {
            let objects = chunks::objects_mgr(objects, "level_objects_data")?;
            apply_objects(map, &objects, &mut doors, &mut destroyed);
        }
    }
    report.level_blocks = (image.named.len(), image.blocks.len());
    report.done("logic_level_data");
    if image.named.len() < image.blocks.len() {
        report.notes.push(format!(
            "образ levels.dat: {} блоков, названы картой {} (каталог оригинала записывается с ошибкой)",
            image.blocks.len(),
            image.named.len()
        ));
    }
    data.doors = Some(doors);
    data.destroyed = Some(destroyed);
    data.door_phases = Some(phases);
    Ok(())
}

/// Положить содержимое двух деревьев `level_objects_data` карты `map` в память порта.
fn apply_objects(
    map: &str,
    objects: &chunks::ObjectsMgr,
    doors: &mut DoorMemory,
    destroyed: &mut DestroyedMemory,
) {
    for (name, _) in &objects.used {
        doors
            .used
            .insert(format!("{}:{}", map.to_lowercase(), name.to_lowercase()));
    }
    if !objects.destroyed.is_empty() {
        destroyed
            .destroyed
            .entry(map.to_lowercase())
            .or_default()
            .extend(objects.destroyed.iter().map(|name| name.to_lowercase()));
    }
}
