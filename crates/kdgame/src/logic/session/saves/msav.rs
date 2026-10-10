//! Импорт сейвов оригинала `.sav` (архив `MSAV`, `docs/saves-original-format.md` §2, сверено с
//! настоящими сейвами 1.64 под wine — `tests/fixtures/msav/`).
//!
//! # Контейнер
//! Заголовок 36 байт: `"MSAV\0"` + 3 байта мусора, версия (`u32`, у 1.64 — 22), число кусков,
//! смещение оглавления, резерв `0`, затем `1`, `64` (≥ 0x0B) и ещё одно слово. Тела кусков —
//! `[u32 длина][байты]` с байта 36. Оглавление в конце: на кусок `имя\0` + `u32` смещение тела.
//!
//! # Что переводится в модель порта (этап «простые куски»)
//! * `description` — имя слота;
//! * `Lvdta` — первое слово: имя уровня;
//! * `logic_money` — `i32` сумма;
//! * `logic_levels` — `u32` число, имена, байт «есть непоказанное»;
//! * `logic_spawner` — эпизод, фаза, уровень, с которого пришли, восемь выходов, запреты;
//! * `logic_objects_mgr` — имена наборов дверей и байт «открыто» на имя.
//!
//! Остальные куски (тела по классам, отряд, скриптовая кампания, журнал, объекты показа) читаются
//! как сырые байты и перечисляются в [`ImportReport::skipped`]. Пока модель неполна, загрузить
//! такой сейв в игру нельзя: [`import`] отказывает, [`import_partial`] отдаёт то, что понято.

use super::{
    SaveCampaign, SaveData, SaveEnemyDetector, SaveError, SaveLevels, SaveOrigin, SavePurse,
};
use crate::logic::levels::SLOTS;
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
}

fn format_error(message: impl Into<String>) -> SaveError {
    SaveError::Format(message.into())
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

/// Читатель полей куска: слова и строки с нулём (CP1251), как пишут сериализаторы оригинала.
struct Fields<'a> {
    bytes: &'a [u8],
    at: usize,
    chunk: &'static str,
}

impl<'a> Fields<'a> {
    fn new(bytes: &'a [u8], chunk: &'static str) -> Self {
        Self {
            bytes,
            at: 0,
            chunk,
        }
    }

    fn u32(&mut self) -> Result<u32, SaveError> {
        let value = read_u32(self.bytes, self.at)
            .map_err(|_| format_error(format!("{}: обрыв на {:#x}", self.chunk, self.at)))?;
        self.at += 4;
        Ok(value)
    }

    fn i32(&mut self) -> Result<i32, SaveError> {
        self.u32().map(|value| value as i32)
    }

    fn u8(&mut self) -> Result<u8, SaveError> {
        let value = *self
            .bytes
            .get(self.at)
            .ok_or_else(|| format_error(format!("{}: обрыв на {:#x}", self.chunk, self.at)))?;
        self.at += 1;
        Ok(value)
    }

    fn string(&mut self) -> Result<String, SaveError> {
        let rest = self
            .bytes
            .get(self.at..)
            .ok_or_else(|| format_error(format!("{}: обрыв на {:#x}", self.chunk, self.at)))?;
        let len = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| format_error(format!("{}: строка без нуля", self.chunk)))?;
        let text = decode_cp1251(&rest[..len]);
        self.at += len + 1;
        Ok(text)
    }
}

/// Что импорт понял и что оставил.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Версия `MSAV`.
    pub version: u32,
    /// Куски, переведённые в модель.
    pub imported: Vec<String>,
    /// Куски, оставленные как есть: имя и длина.
    pub skipped: Vec<(String, usize)>,
    /// Память карт (`logic_level_data` — образ `levels.dat`): блоки по картам, имена кусков каждого.
    pub level_memory_blocks: Vec<Vec<String>>,
}

/// Куски, которые [`import_partial`] переводит в модель.
pub const IMPORTED_CHUNKS: [&str; 6] = [
    "description",
    "Lvdta",
    "logic_money",
    "logic_levels",
    "logic_spawner",
    "logic_objects_mgr",
];

/// Перевести понятые куски `.sav` в модель порта. Тела, отряд, кампания скриптов и журнал пока не
/// переводятся — модель неполна, загрузить её в игру нельзя ([`import`]).
///
/// # Errors
/// [`SaveError::BadMagic`]/[`SaveError::Format`] — контейнер или понятый кусок не разбираются.
pub fn import_partial(bytes: &[u8]) -> Result<(SaveData, ImportReport), SaveError> {
    let archive = parse(bytes)?;
    let mut data = SaveData::empty_body();
    data.header.origin = Some(SaveOrigin::Msav {
        version: archive.version,
    });
    let mut report = ImportReport {
        version: archive.version,
        ..ImportReport::default()
    };
    if let Some(chunk) = archive.chunk("description") {
        data.header.description = Fields::new(chunk, "description").string()?;
    }
    if let Some(chunk) = archive.chunk("Lvdta") {
        // `sub_420940`: первым словом — имя уровня.
        data.header.level = Fields::new(chunk, "Lvdta").string()?;
    }
    if let Some(chunk) = archive.chunk("logic_money") {
        // `sub_52BAD0`: сумма; переключателя «деньги считаются» в куске нет — у KDR деньги включены.
        let amount = Fields::new(chunk, "logic_money").i32()?;
        data.purse = Some(SavePurse {
            amount,
            enabled: true,
        });
    }
    if let Some(chunk) = archive.chunk("logic_levels") {
        let mut fields = Fields::new(chunk, "logic_levels");
        let count = fields.u32()? as usize;
        let visited = (0..count)
            .map(|_| fields.string())
            .collect::<Result<Vec<_>, _>>()?;
        let navigation_dirty = fields.u8()? != 0;
        data.levels_visited = Some(SaveLevels {
            visited,
            navigation_dirty,
        });
    }
    if let Some(chunk) = archive.chunk("logic_spawner") {
        // `sub_54AE70`: эпизод, фаза, уровень, с которого пришли (`unk_70FD8C`), восемь ячеек
        // `exit_N` строки `levels.txt` текущего уровня, сложность (i32), число и имена запрещённых уровней.
        // Сверено с файлами: у сейва на `h_house` выходы ровно `china_town freezone redhot none×5`.
        let mut fields = Fields::new(chunk, "logic_spawner");
        let episode = fields.i32()?;
        let phase = fields.i32()?;
        let pending = fields.string()?;
        let mut exits: [String; SLOTS] = std::array::from_fn(|_| String::new());
        for exit in &mut exits {
            *exit = fields.string()?;
        }
        // `{ДИЗ 0x54AE70}`: между выходами и числом запретов — `dword_70FD70`, i32 сложности.
        let difficulty = fields.i32()?;
        let blocked_count = fields.u32()? as usize;
        let blocked = (0..blocked_count)
            .map(|_| fields.string())
            .collect::<Result<Vec<_>, _>>()?;
        data.header.episode = episode;
        data.header.phase = phase;
        data.campaign = Some(SaveCampaign {
            episode,
            phase,
            current_level: data.header.level.clone(),
            exits,
            blocked,
            pending_entry: (!pending.is_empty()).then_some(pending),
            difficulty: Some(difficulty),
            // Отношения и обиды фракций живут в `logic_enemy_detector` и кампании скриптов — пока не переводятся.
            alignment_overrides: Vec::new(),
            enemy_detector: SaveEnemyDetector::default(),
        });
    }
    if let Some(chunk) = archive.chunk("logic_objects_mgr") {
        // `sub_57A810`: `u32` число имён дерева 1, имена; затем слово (второе дерево, у всех
        // сейвов 0) и байт «фаза > 0.5» на каждое имя. [ВЫВ] раскладка хвоста снята с файлов
        // (3 имени → `00 00 00 00 01 01 00`), дизассемблером не сверена.
        let mut fields = Fields::new(chunk, "logic_objects_mgr");
        let count = fields.u32()? as usize;
        let names = (0..count)
            .map(|_| fields.string())
            .collect::<Result<Vec<_>, _>>()?;
        let _second_tree = fields.u32()?;
        let mut phases = Vec::new();
        for name in names {
            let open = fields.u8()?;
            if open != 0 {
                phases.push((name, 1));
            }
        }
        data.door_phases = Some(phases);
    }
    if let Some(chunk) = archive.chunk("logic_level_data") {
        report.level_memory_blocks = level_memory_blocks(chunk.get(4..).unwrap_or(&[]));
    }
    for chunk in &archive.chunks {
        if IMPORTED_CHUNKS.contains(&chunk.name.as_str()) {
            report.imported.push(chunk.name.clone());
        } else {
            report.skipped.push((chunk.name.clone(), chunk.data.len()));
        }
    }
    Ok((data, report))
}

/// Память карт (`levels.dat`, `sub_50E070`): файловая куча, на карту — маленький `MSAV` с четырьмя
/// кусками (`level_bureau_data`, `level_objects_data`, `level_vehicles_dead_list`,
/// `level_all_dead_list`). Блоки ищутся по подписи; имя карты блока лежит в каталоге кучи, раскладка
/// которого ещё не снята (`docs/saves-original-format.md` §3.3) — поэтому здесь только имена
/// кусков каждого блока.
#[must_use]
pub fn level_memory_blocks(image: &[u8]) -> Vec<Vec<String>> {
    let mut blocks = Vec::new();
    let mut at = 0;
    while let Some(found) = image.get(at..).and_then(|rest| {
        rest.windows(MSAV_MAGIC.len())
            .position(|window| window == MSAV_MAGIC)
    }) {
        let start = at + found;
        if let Ok(archive) = parse(&image[start..]) {
            blocks.push(
                archive
                    .chunks
                    .iter()
                    .map(|chunk| chunk.name.clone())
                    .collect(),
            );
        }
        at = start + MSAV_MAGIC.len();
    }
    blocks
}

/// Перевести `.sav` оригинала в модель порта для загрузки. Пока перевод неполон (нет тел, отряда,
/// кампании скриптов), загрузка отказывает с понятной причиной, а не строит карту заново с чужими
/// деньгами.
///
/// # Errors
/// [`SaveError::Format`] — перевод неполон или контейнер не разбирается.
pub fn import(bytes: &[u8]) -> Result<SaveData, SaveError> {
    let (_, report) = import_partial(bytes)?;
    Err(format_error(format!(
        "сейв оригинала (MSAV версии {}) читается пока частично: понято {} кусков из {}, \
         тела, отряд и кампания скриптов ещё не переводятся",
        report.version,
        report.imported.len(),
        report.imported.len() + report.skipped.len()
    )))
}
