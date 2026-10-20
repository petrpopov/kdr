//! `logic_scr_scenes` — вся скриптовая кампания (`QuestServer`): `SSceneMgrImp::vt[3]` →
//! `sub_5561D0` → `sub_555FE0` → `sub_5C2A50` (`docs/saves-original-format.md` §3.2).
//!
//! Поток самоописывающийся: узлы лежат ПО ИМЕНИ (имя узла собирается из имени объявления и пути
//! по дереву условий: `husky_revenge:start:0`, `job_join_call:condition:right:left`), у каждого
//! тип и длина тела — читатель оригинала сам пропускает неизвестное (`sub_5CAE80`).

use super::super::SaveError;
use super::fields::{format_error, Fields};

/// Тип узла: число, которое возвращает слот 3 класса (`PoL::*`), снято дизассемблером.
pub mod kind {
    pub const QUEST: u32 = 0;
    pub const BRING_TASK: u32 = 1;
    pub const ELIMINATE_TASK: u32 = 2;
    pub const KILL_TASK: u32 = 3;
    pub const STUB_TASK: u32 = 4;
    pub const TALK_TASK: u32 = 5;
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const TASK_LIST: u32 = 6;
    pub const ALIVE_CONDITION: u32 = 7;
    pub const AND_CONDITION: u32 = 8;
    pub const COMPARE_CONDITION: u32 = 9;
    pub const CONTEXT_CONDITION: u32 = 10;
    pub const EPISODE_CONDITION: u32 = 11;
    pub const HERO_CONDITION: u32 = 12;
    pub const OR_CONDITION: u32 = 13;
    pub const QUEST_CONDITION: u32 = 14;
    pub const TASK_CONDITION: u32 = 15;
    pub const LEAVE_LEVEL_SIGNAL: u32 = 16;
    pub const ON_USE_SIGNAL: u32 = 17;
    pub const ON_TASK_DB_SIGNAL: u32 = 18;
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const BRING_SIGNAL: u32 = 19;
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const REF_COUNTER: u32 = 20;
    pub const COUNTER: u32 = 21;
    pub const TRIGGER: u32 = 22;
}

/// Узел кампании: имя, тип, тело.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node<'a> {
    pub name: String,
    pub kind: u32,
    pub payload: &'a [u8],
}

impl Node<'_> {
    /// Тело как слова `u32` (`None`, если длина не кратна четырём).
    #[must_use]
    pub fn words(&self) -> Option<Vec<u32>> {
        if !self.payload.len().is_multiple_of(4) {
            return None;
        }
        Some(
            self.payload
                .chunks_exact(4)
                .map(|raw| u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
                .collect(),
        )
    }

    /// Условие или сигнал: четыре слова в теле (`sub_62F7C0`): `0`, `internal`, `enabled`, `state`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn is_condition_like(&self) -> bool {
        (kind::ALIVE_CONDITION..=kind::BRING_SIGNAL).contains(&self.kind)
    }
}

/// Запись журнала квестов: ключ `quest_hacker_1q` → темы и записи дневника.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestKey {
    pub key: String,
    pub theme_id: i32,
    pub entry_id: i32,
    /// Заголовок темы и текст записи — дубль того, что лежит в дневнике.
    pub header: String,
    pub entry: String,
}

/// Одна запись «имя → число» из трёх счётчиков `TaskDatabase` (`sub_5D0A80`).
pub type Counted = Vec<(String, u32)>;

/// Кампания целиком.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Campaign<'a> {
    pub keys: Vec<QuestKey>,
    /// Три счётчика `TaskDatabase`: смерти по имени, вторая группа событий, употребление объектов.
    pub groups: [Counted; 3],
    /// Список допущенных героев (`add_hero`/`remove_hero`): имя и число (`sub_5CAE80`).
    pub roster: Vec<(String, i32)>,
    pub nodes: Vec<Node<'a>>,
    /// Хвост (версия ≥ 0x16): записи `PoL::Persistent`, тела не разбираются.
    pub tail_count: u32,
    pub tail_bytes: &'a [u8],
}

/// Разобрать кусок `logic_scr_scenes`.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode(bytes: &[u8]) -> Result<Campaign<'_>, SaveError> {
    let mut fields = Fields::new(bytes, "logic_scr_scenes");
    let count = fields.u32()? as usize;
    let mut keys = Vec::with_capacity(count);
    for _ in 0..count {
        keys.push(QuestKey {
            key: fields.string()?,
            theme_id: fields.i32()?,
            entry_id: fields.i32()?,
            header: fields.string()?,
            entry: fields.string()?,
        });
    }
    let mut groups: [Counted; 3] = Default::default();
    for group in &mut groups {
        let count = fields.u32()? as usize;
        for _ in 0..count {
            group.push((fields.string()?, fields.u32()?));
        }
    }
    let marker = fields.u32()?;
    if marker < 0xFFFF_FFFE {
        return Err(format_error(format!(
            "logic_scr_scenes: метка {marker:#x}, ожидалась версия потока с минус двойки"
        )));
    }
    let count = fields.u32()? as usize;
    let mut roster = Vec::with_capacity(count);
    for _ in 0..count {
        roster.push((fields.string()?, fields.i32()?));
    }
    let count = fields.u32()? as usize;
    let mut nodes = Vec::with_capacity(count);
    for _ in 0..count {
        let name = fields.string()?;
        let kind = fields.u32()?;
        let size = fields.u32()? as usize;
        let payload = fields.take(size)?;
        nodes.push(Node {
            name,
            kind,
            payload,
        });
    }
    let tail_count = fields.u32()?;
    let tail_bytes = fields.take(fields.left())?;
    Ok(Campaign {
        keys,
        groups,
        roster,
        nodes,
        tail_count,
        tail_bytes,
    })
}

/// Ящик квестового склада `PoL::StoreBox2` (хвост потока, `sub_5C4080`): ключ `<карта>:<имя>`,
/// объём и предметы. Предмет лежит вложенным куском: длина и «класс + предмет».
#[derive(Debug, Clone, PartialEq)]
pub struct Stash {
    pub key: String,
    /// `+16`: вещественное число (50.0, 30.0 …) — объём ящика.
    pub volume: f32,
    /// `+20`.
    pub word: u32,
    pub items: Vec<super::things::Thing>,
}

/// Разобрать хвост кампании.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_stashes(campaign: &Campaign<'_>) -> Result<Vec<Stash>, SaveError> {
    let mut fields = Fields::new(campaign.tail_bytes, "logic_scr_scenes/хвост");
    let mut stashes = Vec::with_capacity(campaign.tail_count as usize);
    for _ in 0..campaign.tail_count {
        let key = fields.string()?;
        let volume = fields.f32()?;
        let word = fields.u32()?;
        let count = fields.u32()? as usize;
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            let length = fields.u32()? as usize;
            let blob = fields.take(length)?;
            let mut inner = Fields::new(blob, "logic_scr_scenes/предмет");
            items.push(super::things::read_classed(&mut inner)?);
            inner.finish()?;
        }
        stashes.push(Stash {
            key,
            volume,
            word,
            items,
        });
    }
    fields.finish()?;
    Ok(stashes)
}
