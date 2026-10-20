//! `logic_entities` — реестр тел (`sub_517970`): 256 слотов, на тело класс (`HumanEntity`,
//! `VehicleEntity`, `TraderEntity`) и его дерево объектов. Раскладки сняты с писателей оригинала
//! (`sub_5174D0` тело, `sub_517B20` человек, `sub_518A20` машина, `sub_5182F0` торговец,
//! `sub_517720` общие стратегии, `sub_5171xx`/`sub_582xxx` стратегии), каждая сверена с пятью
//! настоящими сейвами строгим разбором до конца куска.
//!
//! Ссылки между объектами — номера сущностей (`sub_59C750`).

use super::super::SaveError;
use super::fields::{format_error, Fields};
use super::things::{self, Thing};

/// Класс тела.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyClass {
    Human,
    Vehicle,
    Trader,
}

/// Метка тела и её привязка к наблюдателям (`Human/Vehicle/EntityMarker`, база `sub_5ACD10`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    pub class: String,
    pub words: [u32; 2],
    /// Пять байт `+24..+28`: `+24` — «нарисован для стороны игрока» ({ДИЗ sub_5ACC60}).
    pub flags: [u8; 5],
    pub target: u32,
}

/// Стратегия звука человека (`HumanSoundStrategy`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    pub target: u32,
    /// Множество номеров озвучки, которые тело уже говорило.
    pub said: Vec<u32>,
    pub tail: [u32; 8],
}

/// Общая часть контекста (`sub_517720` + движение).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseContext {
    pub profile: u32,
    pub marker: Option<Marker>,
    pub spectator: Option<(String, u32, Option<u32>)>,
    pub death: Option<String>,
    pub sound: Option<(String, Option<Sound>)>,
    /// Метка строки расстановки (`SpawnEntry::label`).
    pub label: String,
    /// Регион (`SpawnEntry::zone`).
    pub zone: String,
    pub byte48: u8,
    pub id52: u32,
    /// Стратегия движения: класс и два слова.
    pub movement: Option<(String, [u32; 2])>,
}

/// Контекст человека (`HumanContext`, `sub_517B20`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HumanContext {
    /// Блок A (`sub_518620`): действующие характеристики, 28 слов в порядке записи
    /// `[0], [18..26], [1..17], профиль` — см. [`HumanContext::a`].
    pub block_a: [u32; 28],
    /// Блок B (`sub_518140`): максимумы, 10 слов: здоровье, мудрость, мораль, точность, сила,
    /// реакция, механика, ловкость, зрение (float), профиль.
    pub block_b: [u32; 10],
    pub base: BaseContext,
    pub profile_id: u32,
    pub extra_id: u32,
    /// Инвентарь: номер ячейки и предмет.
    pub inventory: Vec<(u32, Thing)>,
    pub selected: u32,
    /// Очереди восстановления (`+28`..): 21 слово.
    pub queue84: [u32; 21],
    pub queue60: [u32; 15],
    pub tail_a: [u32; 5],
    pub tail_b: [u32; 5],
    /// Паника (`UsualPanicSelector`): два слова.
    pub panic: Option<[u32; 2]>,
    pub word22: u32,
    /// Быстрый доступ (`UsualFastAccessStrategy`): номер тела и номер ячейки.
    pub fast_access: Option<(u32, u32)>,
    pub word18: u32,
}

impl HumanContext {
    /// Слово блока A по индексу `A[k]` оригинала (в файле порядок другой).
    #[must_use]
    pub fn a(&self, k: usize) -> u32 {
        match k {
            0 => self.block_a[0],
            1..=17 => self.block_a[9 + k],
            18..=26 => self.block_a[k - 17],
            _ => self.block_a[27],
        }
    }
}

/// Контекст машины (`VehicleContext`, `sub_518A20`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VehicleContext {
    pub base: BaseContext,
    pub tech_id: u32,
    /// Слова `+60`, `+64`, `+68`; `+68` — остаток патронов (`sub_518A20`).
    pub words: [u32; 3],
    /// Экипаж (`UsualCrewStrategy`): счётчик и номер тела.
    pub crew: Option<(u32, u32)>,
}

/// Контекст торговца (`TraderContext`, `sub_5182F0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraderContext {
    pub profile: u32,
    pub marker: Option<Marker>,
    pub spectator: Option<(String, u32, Option<u32>)>,
    pub death: Option<String>,
    pub sound: Option<String>,
    pub label: String,
    pub zone: String,
    pub word15: u32,
    pub profile_id: u32,
    /// Прилавок.
    pub stock: Vec<Thing>,
}

/// Контекст тела.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Context {
    Human(Box<HumanContext>),
    Vehicle(VehicleContext),
    Trader(TraderContext),
}

/// Объект показа тела (`GraphHuman`/`GraphVehicle`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    pub class: String,
    /// Номер ячейки склада показа `CPOOL`.
    pub cell: u32,
    pub body: u32,
    pub byte8: u8,
    pub states: [u32; 4],
    /// Только у человека: `+48`, `+44`, `+52` (`+44` — походка, `+48` — стойка).
    pub human: Option<[u32; 3]>,
}

/// Тело реестра.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    /// Номер слота (`+4` записи).
    pub number: u32,
    pub class: BodyClass,
    /// Слово вида (`+8`): младший байт — сторона (2 враг, 4 игрок, 8 мирный, 1 создан).
    pub word: u32,
    /// Имя записи таблицы людей/техники/торговцев.
    pub name: String,
    /// Вид записи: 256 люди, 512 техника, 1024 торговцы.
    pub kind: u32,
    /// Подкоманда `CommonAIContext`.
    pub ai_subteam: Option<String>,
    pub context: Option<Context>,
    pub graph: Option<Graph>,
}

fn read_marker(fields: &mut Fields<'_>, class: String) -> Result<Marker, SaveError> {
    // До версии 6 база метки (`sub_5ACD10`) не читает ничего: слова и флаги остаются нулями.
    let (words, flags) = if fields.version() >= 6 {
        let words = [fields.u32()?, fields.u32()?];
        let mut flags = [0_u8; 5];
        flags.copy_from_slice(fields.take(5)?);
        (words, flags)
    } else {
        ([0; 2], [0_u8; 5])
    };
    Ok(Marker {
        class,
        words,
        flags,
        target: fields.u32()?,
    })
}

fn read_sound(fields: &mut Fields<'_>) -> Result<Sound, SaveError> {
    let target = fields.u32()?;
    let mut said = Vec::new();
    loop {
        let value = fields.u32()?;
        if value == 0 {
            break;
        }
        said.push(value);
    }
    let mut tail = [0_u32; 8];
    for slot in &mut tail {
        *slot = fields.u32()?;
    }
    Ok(Sound { target, said, tail })
}

/// Общая часть всех контекстов (`sub_517720`): профиль, четыре стратегии, две строки.
#[allow(clippy::type_complexity)]
fn read_strategies(
    fields: &mut Fields<'_>,
    with_sound_body: bool,
) -> Result<
    (
        u32,
        Option<Marker>,
        Option<(String, u32, Option<u32>)>,
        Option<String>,
        Option<(String, Option<Sound>)>,
        String,
        String,
    ),
    SaveError,
> {
    let profile = fields.u32()?;
    let marker = if fields.flag()? {
        let class = fields.string()?;
        Some(read_marker(fields, class)?)
    } else {
        None
    };
    let spectator = if fields.flag()? {
        let class = fields.string()?;
        let target = fields.u32()?;
        let extra = if class == "VehicleSpectator" {
            Some(fields.u32()?)
        } else {
            None
        };
        Some((class, target, extra))
    } else {
        None
    };
    let death = if fields.flag()? {
        Some(fields.string()?)
    } else {
        None
    };
    let sound = if fields.flag()? {
        let class = fields.string()?;
        let body = if with_sound_body && class == "HumanSoundStrategy" {
            Some(read_sound(fields)?)
        } else {
            None
        };
        Some((class, body))
    } else {
        None
    };
    let label = fields.string()?;
    let zone = fields.string()?;
    Ok((profile, marker, spectator, death, sound, label, zone))
}

fn read_base(fields: &mut Fields<'_>) -> Result<BaseContext, SaveError> {
    let (profile, marker, spectator, death, sound, label, zone) = read_strategies(fields, true)?;
    let byte48 = fields.u8()?;
    let id52 = fields.u32()?;
    let movement = if fields.flag()? {
        let class = fields.string()?;
        let words = match class.as_str() {
            "HumanMoveStrategy" | "VehicleMoveStrategy" => [fields.u32()?, fields.u32()?],
            other => {
                return Err(format_error(format!(
                    "стратегия движения {other} неизвестна"
                )));
            }
        };
        Some((class, words))
    } else {
        None
    };
    Ok(BaseContext {
        profile,
        marker,
        spectator,
        death,
        sound,
        label,
        zone,
        byte48,
        id52,
        movement,
    })
}

fn read_words<const N: usize>(fields: &mut Fields<'_>) -> Result<[u32; N], SaveError> {
    let mut out = [0_u32; N];
    for slot in &mut out {
        *slot = fields.u32()?;
    }
    Ok(out)
}

fn read_human(fields: &mut Fields<'_>) -> Result<HumanContext, SaveError> {
    let block_a = read_words::<28>(fields)?;
    let block_b = read_words::<10>(fields)?;
    let base = read_base(fields)?;
    let profile_id = fields.u32()?;
    let extra_id = fields.u32()?;
    let mut inventory = Vec::new();
    loop {
        let slot = fields.u32()?;
        if slot == u32::MAX {
            break;
        }
        inventory.push((slot, things::read_classed(fields)?));
    }
    let selected = fields.u32()?;
    // Очереди восстановления (`sub_517B20`, ветка чтения): с версии 14 — 84+60+20 байт, с 13 —
    // 84+48+16, раньше — три блока по 12 байт (девять слов), из которых оригинал выводит
    // остальное. Порту очереди не нужны: у старых версий остаются нулями.
    let version = fields.version();
    let mut queue84 = [0_u32; 21];
    let mut queue60 = [0_u32; 15];
    let mut tail_a = [0_u32; 5];
    if version >= 0xE {
        queue84 = read_words::<21>(fields)?;
        queue60 = read_words::<15>(fields)?;
        tail_a = read_words::<5>(fields)?;
    } else if version >= 0xD {
        queue84 = read_words::<21>(fields)?;
        let short = read_words::<12>(fields)?;
        queue60[..12].copy_from_slice(&short);
        let short = read_words::<4>(fields)?;
        tail_a[..4].copy_from_slice(&short);
    } else {
        let _legacy = read_words::<9>(fields)?;
    }
    let tail_b = read_words::<5>(fields)?;
    let panic = if fields.flag()? {
        let class = fields.string()?;
        if class != "UsualPanicSelector" {
            return Err(format_error(format!(
                "ожидался UsualPanicSelector, а не {class}"
            )));
        }
        Some(read_words::<2>(fields)?)
    } else {
        None
    };
    let word22 = fields.u32()?;
    let fast_access = if fields.flag()? {
        let class = fields.string()?;
        if class != "UsualFastAccessStrategy" {
            return Err(format_error(format!(
                "ожидался UsualFastAccessStrategy, а не {class}"
            )));
        }
        Some((fields.u32()?, fields.u32()?))
    } else {
        None
    };
    let word18 = fields.u32()?;
    Ok(HumanContext {
        block_a,
        block_b,
        base,
        profile_id,
        extra_id,
        inventory,
        selected,
        queue84,
        queue60,
        tail_a,
        tail_b,
        panic,
        word22,
        fast_access,
        word18,
    })
}

fn read_vehicle(fields: &mut Fields<'_>) -> Result<VehicleContext, SaveError> {
    let base = read_base(fields)?;
    let tech_id = fields.u32()?;
    let words = read_words::<3>(fields)?;
    let crew = if fields.flag()? {
        let class = fields.string()?;
        // `BusCrewStrategy` (автобус) пишет те же два слова (`sub_5826D0`).
        if class != "UsualCrewStrategy" && class != "BusCrewStrategy" {
            return Err(format_error(format!(
                "ожидался UsualCrewStrategy или BusCrewStrategy, а не {class}"
            )));
        }
        Some((fields.u32()?, fields.u32()?))
    } else {
        None
    };
    Ok(VehicleContext {
        base,
        tech_id,
        words,
        crew,
    })
}

fn read_trader(fields: &mut Fields<'_>) -> Result<TraderContext, SaveError> {
    let (profile, marker, spectator, death, sound, label, zone) = read_strategies(fields, false)?;
    let word15 = fields.u32()?;
    let profile_id = fields.u32()?;
    let mut stock = Vec::new();
    while fields.flag()? {
        stock.push(things::read_classed(fields)?);
    }
    Ok(TraderContext {
        profile,
        marker,
        spectator,
        death,
        sound: sound.map(|(class, _)| class),
        label,
        zone,
        word15,
        profile_id,
        stock,
    })
}

fn read_graph(fields: &mut Fields<'_>, class: String) -> Result<Graph, SaveError> {
    let human = class == "GraphHuman";
    let cell = fields.u32()?;
    let body = fields.u32()?;
    let byte8 = fields.u8()?;
    let states = read_words::<4>(fields)?;
    let human = if human {
        Some(read_words::<3>(fields)?)
    } else {
        None
    };
    Ok(Graph {
        class,
        cell,
        body,
        byte8,
        states,
        human,
    })
}

fn read_entity(
    fields: &mut Fields<'_>,
    number: u32,
    class: BodyClass,
) -> Result<Entity, SaveError> {
    let own = fields.u32()?;
    if own != number {
        return Err(format_error(format!(
            "тело {number}: в записи стоит номер {own}"
        )));
    }
    let word = fields.u32()?;
    let (name, kind) = if fields.flag()? {
        (fields.string()?, fields.u32()?)
    } else {
        (String::new(), 0)
    };
    let ai_subteam = if fields.flag()? {
        let class = fields.string()?;
        if class != "CommonAIContext" {
            return Err(format_error(format!(
                "ожидался CommonAIContext, а не {class}"
            )));
        }
        Some(fields.string()?)
    } else {
        None
    };
    let context = if fields.flag()? {
        let class = fields.string()?;
        Some(match class.as_str() {
            "HumanContext" => Context::Human(Box::new(read_human(fields)?)),
            "VehicleContext" => Context::Vehicle(read_vehicle(fields)?),
            "TraderContext" => Context::Trader(read_trader(fields)?),
            other => return Err(format_error(format!("контекст {other} неизвестен"))),
        })
    } else {
        None
    };
    let graph = if fields.flag()? {
        let class = fields.string()?;
        Some(read_graph(fields, class)?)
    } else {
        None
    };
    Ok(Entity {
        number,
        class,
        word,
        name,
        kind,
        ai_subteam,
        context,
        graph,
    })
}

/// Разобрать кусок.
///
/// # Errors
/// Раскладка не сошлась.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn decode(bytes: &[u8]) -> Result<Vec<Entity>, SaveError> {
    decode_versioned(bytes, super::fields::CURRENT_VERSION)
}

/// То же для архива версии `version` (читатели оригинала ветвятся по ней).
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_versioned(bytes: &[u8], version: u32) -> Result<Vec<Entity>, SaveError> {
    let mut fields = Fields::new(bytes, "logic_entities").with_version(version);
    let mut index = Vec::new();
    loop {
        let number = fields.u32()?;
        if number == 0 {
            break;
        }
        let class = match fields.string()?.as_str() {
            "HumanEntity" => BodyClass::Human,
            "VehicleEntity" => BodyClass::Vehicle,
            "TraderEntity" => BodyClass::Trader,
            other => return Err(format_error(format!("класс тела {other} неизвестен"))),
        };
        index.push((number, class));
    }
    let mut entities = Vec::with_capacity(index.len());
    for (number, class) in index {
        entities.push(read_entity(&mut fields, number, class)?);
    }
    fields.finish()?;
    Ok(entities)
}
