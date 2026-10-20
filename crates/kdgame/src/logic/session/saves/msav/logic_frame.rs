//! Кусок `game_logic` (`sub_50E9C0`): имя класса логики и записи героев (`sub_57B220`, версия
//! ≥ 0x10), а также `Lvdta` — состояние объектов уровня (`sub_420940`, `sub_4337D0`).

use super::super::SaveError;
use super::fields::Fields;
use super::things::{self, Thing};

/// Запись героя, ушедшего с карты (`sub_57C640`).
#[derive(Debug, Clone, PartialEq)]
pub struct HeroEntry {
    pub name: String,
    /// Импланты по имени.
    pub implants: Vec<String>,
    /// Блок B: здоровье, мудрость, мораль, точность, сила, реакция, механика, ловкость.
    pub stats: [i32; 8],
    pub experience: i32,
    /// Дальность зрения (float).
    pub sight: f32,
    pub level: i32,
    pub free_points: i32,
    /// Предметы: номер группы оригинала (1 голова, 2 тело, 3 руки, 4/5 колени, 7 рюкзак) и предмет.
    pub items: Vec<(u32, Thing)>,
    /// Слово `+84` узла карты = `+68` записи: ЗВАНИЕ героя (`sub_57C640` кладёт туда
    /// `sub_5166A0(тело)`, `sub_511DF0` возвращает его в блок A; `docs/power-of-law-ranks.md`).
    pub word84: u32,
}

/// Разобрать `game_logic`: класс логики и записи героев.
///
/// # Errors
/// Раскладка не сошлась.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn decode_heroes(bytes: &[u8]) -> Result<(String, Vec<HeroEntry>), SaveError> {
    decode_heroes_versioned(bytes, super::fields::CURRENT_VERSION)
}

/// То же для архива версии `version`: записи героев есть с версии 0x10 (`sub_50E9C0`).
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_heroes_versioned(
    bytes: &[u8],
    version: u32,
) -> Result<(String, Vec<HeroEntry>), SaveError> {
    let mut fields = Fields::new(bytes, "game_logic").with_version(version);
    let class = fields.string()?;
    if version < 0x10 {
        fields.finish()?;
        return Ok((class, Vec::new()));
    }
    let count = fields.u32()? as usize;
    let mut heroes = Vec::with_capacity(count);
    for _ in 0..count {
        let name = fields.string()?;
        let implants_count = fields.u32()? as usize;
        let implants = (0..implants_count)
            .map(|_| fields.string())
            .collect::<Result<Vec<_>, _>>()?;
        let mut stats = [0_i32; 8];
        for slot in &mut stats {
            *slot = fields.i32()?;
        }
        let experience = fields.i32()?;
        let sight = fields.f32()?;
        let level = fields.i32()?;
        let free_points = fields.i32()?;
        let items_count = fields.u32()? as usize;
        let mut items = Vec::with_capacity(items_count);
        for _ in 0..items_count {
            let group = fields.u32()?;
            let length = fields.u32()? as usize;
            let blob = fields.take(length)?;
            let mut inner = Fields::new(blob, "game_logic/предмет");
            items.push((group, things::read_classed(&mut inner)?));
            inner.finish()?;
        }
        let word84 = fields.u32()?;
        heroes.push(HeroEntry {
            name,
            implants,
            stats,
            experience,
            sight,
            level,
            free_points,
            items,
            word84,
        });
    }
    fields.finish()?;
    Ok((class, heroes))
}

/// Состояние одного динамического объекта уровня (`sub_436F60`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelObject {
    pub name: String,
    /// Четыре байта: есть ли компоненты (`+392`, `+392` по флагу `0x20`, `+396`, `+388`).
    pub flags: [u8; 4],
    /// Слово компонента `+388` (когда флаг есть).
    pub component: Option<u32>,
    /// Байт `+400`: разрушен / форсированно открыт.
    pub destroyed: bool,
}

/// Состояние уровня из куска `Lvdta`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelState {
    pub level: String,
    /// Байт видимости крыш (`byte_70C048`).
    pub roofs: u8,
    pub objects: Vec<LevelObject>,
    /// Части уровня (двери, стёкла): 17 байт на запись, смысл не разобран.
    pub parts: usize,
}

/// Разобрать `Lvdta`.
///
/// # Errors
/// Раскладка не сошлась.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn decode_level(bytes: &[u8]) -> Result<LevelState, SaveError> {
    decode_level_versioned(bytes, super::fields::CURRENT_VERSION)
}

/// То же для архива версии `version`. У версии 4 и ниже кусок хранит не состояния объектов, а
/// их описание целиком (`sub_432D20`, читатель старого вида), флагов «разрушен» в нём нет:
/// возвращается только имя уровня, а разрушенное берётся из `logic_objects_mgr`.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_level_versioned(bytes: &[u8], version: u32) -> Result<LevelState, SaveError> {
    let mut fields = Fields::new(bytes, "Lvdta").with_version(version);
    let level = fields.string()?;
    if version <= super::fields::GAME_2002_VERSION {
        return Ok(LevelState {
            level,
            roofs: 0,
            objects: Vec::new(),
            parts: 0,
        });
    }
    let roofs = fields.u8()?;
    let _versions = (fields.u32()?, fields.u32()?);
    let _gamedata = fields.string()?;
    let count = fields.u32()? as usize;
    let names = (0..count)
        .map(|_| fields.string())
        .collect::<Result<Vec<_>, _>>()?;
    let mut objects = Vec::with_capacity(count);
    for name in names {
        let _versions = (fields.u32()?, fields.u32()?);
        let mut flags = [0_u8; 4];
        flags.copy_from_slice(fields.take(4)?);
        let component = if flags[3] != 0 {
            Some(fields.u32()?)
        } else {
            None
        };
        let destroyed = fields.flag()?;
        objects.push(LevelObject {
            name,
            flags,
            component,
            destroyed,
        });
    }
    let parts = fields.u32()? as usize;
    fields.take(parts * 17)?;
    fields.finish()?;
    Ok(LevelState {
        level,
        roofs,
        objects,
        parts,
    })
}
