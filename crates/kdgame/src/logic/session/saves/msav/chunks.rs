//! Простые куски `MSAV`: раскладки сняты с писателей оригинала и сверены с пятью настоящими
//! сейвами (`docs/saves-original-format.md` §3). Разборы чистые — без каталога игры.

use super::super::SaveError;
use super::fields::Fields;
use crate::logic::handbook::Node;
use crate::logic::levels::SLOTS;
use crate::logic::pol::journal::Record;

/// `description` — имя слота, набранное игроком.
///
/// # Errors
/// Раскладка не сошлась.
pub fn description(bytes: &[u8]) -> Result<String, SaveError> {
    let mut fields = Fields::new(bytes, "description");
    let text = fields.string()?;
    fields.finish()?;
    Ok(text)
}

/// `Lvdta` — первое слово: имя уровня; остальное — объекты уровня ([`super::level_objects`]).
///
/// # Errors
/// Раскладка не сошлась.
pub fn level_name(bytes: &[u8]) -> Result<String, SaveError> {
    Fields::new(bytes, "Lvdta").string()
}

/// `logic_money` — `i32` сумма и больше ничего (`sub_52BAD0`).
///
/// # Errors
/// Раскладка не сошлась.
pub fn money(bytes: &[u8]) -> Result<i32, SaveError> {
    let mut fields = Fields::new(bytes, "logic_money");
    let amount = fields.i32()?;
    fields.finish()?;
    Ok(amount)
}

/// `logic_levels` — посещённые карты и байт «есть непоказанное» (`sub_52D780`).
///
/// # Errors
/// Раскладка не сошлась.
pub fn levels(bytes: &[u8]) -> Result<(Vec<String>, bool), SaveError> {
    let mut fields = Fields::new(bytes, "logic_levels");
    let count = fields.u32()? as usize;
    let visited = (0..count)
        .map(|_| fields.string())
        .collect::<Result<Vec<_>, _>>()?;
    let dirty = fields.flag()?;
    fields.finish()?;
    Ok((visited, dirty))
}

/// Кусок `logic_spawner` (`sub_54AE70`): кампания без отношений фракций.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spawner {
    pub episode: i32,
    pub phase: i32,
    /// Уровень, с которого пришли (`unk_70FD8C`); пусто — нет.
    pub pending_entry: String,
    pub exits: [String; SLOTS],
    pub difficulty: i32,
    pub blocked: Vec<String>,
}

/// # Errors
/// Раскладка не сошлась.
pub fn spawner(bytes: &[u8]) -> Result<Spawner, SaveError> {
    let mut fields = Fields::new(bytes, "logic_spawner");
    let episode = fields.i32()?;
    let phase = fields.i32()?;
    let pending_entry = fields.string()?;
    let mut exits: [String; SLOTS] = std::array::from_fn(|_| String::new());
    for exit in &mut exits {
        *exit = fields.string()?;
    }
    let difficulty = fields.i32()?;
    let count = fields.u32()? as usize;
    let blocked = (0..count)
        .map(|_| fields.string())
        .collect::<Result<Vec<_>, _>>()?;
    fields.finish()?;
    Ok(Spawner {
        episode,
        phase,
        pending_entry,
        exits,
        difficulty,
        blocked,
    })
}

/// Дерево имён: `u32` число и имена (`sub_52F870`, `std::set<std::string>`).
///
/// # Errors
/// Раскладка не сошлась.
pub fn name_set(bytes: &[u8], chunk: &'static str) -> Result<Vec<String>, SaveError> {
    let mut fields = Fields::new(bytes, chunk);
    let names = read_name_set(&mut fields)?;
    fields.finish()?;
    Ok(names)
}

fn read_name_set(fields: &mut Fields<'_>) -> Result<Vec<String>, SaveError> {
    let count = fields.u32()? as usize;
    (0..count).map(|_| fields.string()).collect()
}

/// Кусок `logic_objects_mgr` / `level_objects_data` (`sub_57A810`): два дерева имён — первое с
/// байтом «фаза > 0.5» на каждое имя (употреблённое, открытое), второе только имена (разрушенное).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectsMgr {
    /// Дерево 1 `dword_710EE8`: имя и байт «открыто».
    pub used: Vec<(String, u8)>,
    /// Дерево 2: имена разрушенных объектов.
    pub destroyed: Vec<String>,
}

/// # Errors
/// Раскладка не сошлась.
pub fn objects_mgr(bytes: &[u8], chunk: &'static str) -> Result<ObjectsMgr, SaveError> {
    let mut fields = Fields::new(bytes, chunk);
    let names = read_name_set(&mut fields)?;
    let destroyed = read_name_set(&mut fields)?;
    let used = names
        .into_iter()
        .map(|name| fields.u8().map(|open| (name, open)))
        .collect::<Result<Vec<_>, _>>()?;
    fields.finish()?;
    Ok(ObjectsMgr { used, destroyed })
}

/// Запись `RespawnerDeadList` (48 байт в памяти): счётчик убитых рядовых строки расстановки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadRecord {
    /// `+0x28`.
    pub counter: u32,
    /// `+0x2c`.
    pub generation: u32,
    /// `people` — `sys_id` строки.
    pub people: String,
    pub zone: String,
    pub label: String,
    /// `+0`: 256 люди, 512 техника, 1024 торговцы.
    pub kind: u32,
}

/// `level_all_dead_list` (`sub_579810`, запись `sub_579AB0`).
///
/// # Errors
/// Раскладка не сошлась.
pub fn dead_records(bytes: &[u8]) -> Result<Vec<DeadRecord>, SaveError> {
    let mut fields = Fields::new(bytes, "level_all_dead_list");
    let count = fields.u32()? as usize;
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        records.push(DeadRecord {
            counter: fields.u32()?,
            generation: fields.u32()?,
            people: fields.string()?,
            zone: fields.string()?,
            label: fields.string()?,
            kind: fields.u32()?,
        });
    }
    fields.finish()?;
    Ok(records)
}

/// Куски `logic_*_handbook` (`sub_50E750`): список от головы, на узел байт «есть», имя, флаги, маска вида.
///
/// # Errors
/// Раскладка не сошлась.
pub fn handbook(bytes: &[u8], chunk: &'static str) -> Result<Vec<Node>, SaveError> {
    let mut fields = Fields::new(bytes, chunk);
    let mut nodes = Vec::new();
    while fields.flag()? {
        let sys_name = fields.string()?;
        let flags = fields.u32()?;
        let type_mask = fields.u32()?;
        nodes.push(Node {
            sys_name,
            type_mask,
            flags,
        });
    }
    fields.finish()?;
    Ok(nodes)
}

/// `logic_news` — имена выданных новостей (`sub_52DC30`).
///
/// # Errors
/// Раскладка не сошлась.
pub fn news(bytes: &[u8]) -> Result<Vec<String>, SaveError> {
    name_set(bytes, "logic_news")
}

/// `logic_diary` — дневник (`sub_52D560`): счётчик id и записи `{id, parent, текст, флаг}`.
///
/// # Errors
/// Раскладка не сошлась.
pub fn diary(bytes: &[u8]) -> Result<(i32, Vec<Record>), SaveError> {
    let mut fields = Fields::new(bytes, "logic_diary");
    let last_id = fields.i32()?;
    let count = fields.u32()? as usize;
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        records.push(Record {
            id: fields.i32()?,
            parent: fields.i32()?,
            text: fields.string()?,
            flag: fields.i32()?,
        });
    }
    fields.finish()?;
    Ok((last_id, records))
}

/// Образ `levels.dat` внутри сейва (`logic_level_data`): файловая куча блоков карт
/// (`sub_5216C0`/`sub_521900`). Вид: `u32` смещение каталога, `u32` размер файла, затем с байта 8
/// блоки `[u32 длина вместе с полем][MSAV из четырёх кусков]`, в конце каталог
/// `[16 байт значения][имя\0]…[u32 0]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelImage<'a> {
    /// Блоки в порядке файла: смещение блока и тело `MSAV`.
    pub blocks: Vec<(usize, &'a [u8])>,
    /// Записи каталога, у которых имя разобралось и значение указывает на начало блока.
    pub named: Vec<(String, usize)>,
    /// Всего записей в каталоге (включая испорченные).
    pub catalog_entries: usize,
}

/// Разобрать образ.
///
/// Каталог оригинал пишет с ошибкой (`sub_524390`: на запись по 16 байт значения вместо четырёх,
/// `sub_524090` читает четыре): имена и значения после первой записи — мусор памяти, а то и
/// склейки строк. Привязаны к карте только записи, у которых имя — печатное слово, а значение —
/// смещение настоящего блока.
///
/// # Errors
/// Раскладка не сошлась.
pub fn level_image(chunk: &[u8]) -> Result<LevelImage<'_>, SaveError> {
    let mut fields = Fields::new(chunk, "logic_level_data");
    let length = fields.u32()? as usize;
    let image = fields.take(length)?;
    fields.finish()?;
    level_image_file(image)
}

/// То же для самого файла `levels.dat` (без длины перед образом).
///
/// # Errors
/// Раскладка не сошлась.
pub fn level_image_file(image: &[u8]) -> Result<LevelImage<'_>, SaveError> {
    let mut head = Fields::new(image, "levels.dat");
    let catalog = head.u32()? as usize;
    let total = head.u32()? as usize;
    if total != image.len() || catalog > total {
        return Err(super::fields::format_error(format!(
            "levels.dat: каталог {catalog:#x}, размер {total:#x}, образ {:#x}",
            image.len()
        )));
    }
    let mut blocks = Vec::new();
    let mut at = 8;
    while at < catalog {
        let size = image
            .get(at..at + 4)
            .and_then(|raw| raw.try_into().ok())
            .map(u32::from_le_bytes)
            .ok_or_else(|| super::fields::format_error("levels.dat: обрыв блока"))?
            as usize;
        if size < 4 || at + size > catalog {
            return Err(super::fields::format_error(format!(
                "levels.dat: блок на {at:#x} длиной {size:#x} не влезает до каталога {catalog:#x}"
            )));
        }
        blocks.push((at, &image[at + 4..at + size]));
        at += size;
    }
    // Каталог: [16 байт][имя\0] … [u32 0].
    let mut named = Vec::new();
    let mut entries = 0;
    let mut tail = Fields::new(&image[catalog..], "levels.dat/каталог");
    while tail.left() >= 17 {
        let value = tail.u32()? as usize;
        tail.take(12)?;
        let Ok(name) = tail.string() else { break };
        entries += 1;
        let printable =
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if printable && blocks.iter().any(|(offset, _)| *offset == value) {
            named.push((name, value));
        }
    }
    Ok(LevelImage {
        blocks,
        named,
        catalog_entries: entries,
    })
}
