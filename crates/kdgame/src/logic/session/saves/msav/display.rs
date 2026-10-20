//! Склад объектов показа `CPOOL` (`sub_401A00`; `Person::vt[28]` = `sub_4463A0`,
//! `Vehicle::vt[28]` = `sub_446980`), предметы на полу `items` (`sub_401BB0`) и склад предметов
//! логики `logic_depot` (`sub_53BFF0`).
//!
//! Место, поворот и облик тела живут здесь, а не в записи реестра: запись тела хранит только
//! номер ячейки (`GraphHuman+4`). Ячейка без хозяина — труп.

use super::super::SaveError;
use super::fields::{format_error, Fields};
use super::things::{self, Thing};

/// Человек в складе показа.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonCell {
    /// Первая строка (`+52`): файл сценария походок (`scripts/species/armyuser.txt`).
    pub species: String,
    /// Вторая строка (`+64`).
    pub name: String,
    /// Шесть строк частей облика (`+156`).
    pub parts: [String; 6],
    pub position: [f32; 3],
    /// Поворот, радианы (`this[92]`).
    pub heading: f32,
    /// Маска движения (`this[86]`): бит = номер движения, смерть = `0x80`.
    pub motion_mask: u32,
    /// Номер предмета в руке (`this[85]`).
    pub hand_item: u32,
    /// Облик предмета в руке (`+6164`).
    pub hand_skin: String,
    pub word84: u32,
    pub bytes: [u8; 2],
    pub words8: [u32; 3],
    pub bytes32: [u8; 4],
    /// Строки навесок.
    pub attachments: Vec<String>,
}

/// Машина в складе показа.
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleCell {
    pub skin: String,
    pub position: [f32; 3],
    /// Поворот, радианы (`+368`).
    pub heading: f32,
    pub motion_mask: u32,
    pub sounds: [String; 6],
    pub bytes: [u8; 2],
    pub words: [u32; 3],
    pub bytes32: [u8; 4],
    pub attachments: Vec<String>,
}

/// Ячейка склада.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Hole,
    Person(Box<PersonCell>),
    Vehicle(Box<VehicleCell>),
}

fn read_strings<const N: usize>(fields: &mut Fields<'_>) -> Result<[String; N], SaveError> {
    let mut out: [String; N] = std::array::from_fn(|_| String::new());
    for slot in &mut out {
        *slot = fields.string()?;
    }
    Ok(out)
}

/// Навески (строки облика) в ячейке: у игры 2002 года счётчика нет, у машин — с версии 9
/// (`sub_446980`: `версия >= 9`).
fn read_attachments(fields: &mut Fields<'_>, since: u32) -> Result<Vec<String>, SaveError> {
    if fields.version() < since {
        return Ok(Vec::new());
    }
    let count = fields.u32()? as usize;
    (0..count).map(|_| fields.string()).collect()
}

fn read_person(fields: &mut Fields<'_>) -> Result<PersonCell, SaveError> {
    let species = fields.string()?;
    let name = fields.string()?;
    let parts = read_strings::<6>(fields)?;
    let position = fields.vec3()?;
    let heading = fields.f32()?;
    let motion_mask = fields.u32()?;
    let hand_item = fields.u32()?;
    let hand_skin = fields.string()?;
    let word84 = fields.u32()?;
    let bytes = [fields.u8()?, fields.u8()?];
    let words8 = [fields.u32()?, fields.u32()?, fields.u32()?];
    let mut bytes32 = [0_u8; 4];
    bytes32.copy_from_slice(fields.take(4)?);
    // Игра 2002 года (`sub_5C4840`) счётчика навесок не пишет.
    let attachments = read_attachments(fields, super::fields::GAME_2002_VERSION + 1)?;
    Ok(PersonCell {
        species,
        name,
        parts,
        position,
        heading,
        motion_mask,
        hand_item,
        hand_skin,
        word84,
        bytes,
        words8,
        bytes32,
        attachments,
    })
}

fn read_vehicle(fields: &mut Fields<'_>) -> Result<VehicleCell, SaveError> {
    let skin = fields.string()?;
    let position = fields.vec3()?;
    let heading = fields.f32()?;
    let motion_mask = fields.u32()?;
    // Игра 2002 года (`sub_5C4CB0`) пишет пять строк звуков, ремастер — шесть.
    let sounds = if fields.version() > super::fields::GAME_2002_VERSION {
        read_strings::<6>(fields)?
    } else {
        let five = read_strings::<5>(fields)?;
        let [a, b, c, d, e] = five;
        [a, b, c, d, e, String::new()]
    };
    let bytes = [fields.u8()?, fields.u8()?];
    let words = [fields.u32()?, fields.u32()?, fields.u32()?];
    let mut bytes32 = [0_u8; 4];
    bytes32.copy_from_slice(fields.take(4)?);
    let attachments = read_attachments(fields, 9)?;
    Ok(VehicleCell {
        skin,
        position,
        heading,
        motion_mask,
        sounds,
        bytes,
        words,
        bytes32,
        attachments,
    })
}

/// Разобрать `CPOOL`.
///
/// # Errors
/// Раскладка не сошлась.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn decode_cells(bytes: &[u8]) -> Result<Vec<Cell>, SaveError> {
    decode_cells_versioned(bytes, super::fields::CURRENT_VERSION)
}

/// То же для архива версии `version`.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_cells_versioned(bytes: &[u8], version: u32) -> Result<Vec<Cell>, SaveError> {
    let mut fields = Fields::new(bytes, "CPOOL").with_version(version);
    let count = fields.u32()? as usize;
    let mut cells = Vec::with_capacity(count);
    for _ in 0..count {
        cells.push(match fields.u32()? {
            0 => Cell::Hole,
            1 => Cell::Person(Box::new(read_person(&mut fields)?)),
            2 => Cell::Vehicle(Box::new(read_vehicle(&mut fields)?)),
            other => {
                return Err(format_error(format!(
                    "CPOOL: тип ячейки {other} на {:#x}",
                    fields.position()
                )))
            }
        });
    }
    fields.finish()?;
    Ok(cells)
}

/// Ячейка `items`: место и показное имя предмета (`weapons/eagle6`).
#[derive(Debug, Clone, PartialEq)]
pub struct FloorCell {
    pub position: [f32; 3],
    /// Пусто — дырка.
    pub skin: String,
}

/// Разобрать `items`.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_floor(bytes: &[u8]) -> Result<Vec<FloorCell>, SaveError> {
    let mut fields = Fields::new(bytes, "items");
    let count = fields.u32()? as usize;
    let mut cells = Vec::with_capacity(count);
    for _ in 0..count {
        cells.push(FloorCell {
            position: fields.vec3()?,
            skin: fields.string()?,
        });
    }
    fields.finish()?;
    Ok(cells)
}

/// Ящик со своим содержимым (`StoreBox`, `sub_5B0050`): имя объекта уровня и предметы.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreBox {
    pub name: String,
    /// Ячейка и предмет; ячейка 0 не бывает (ноль — конец списка).
    pub items: Vec<(u32, Thing)>,
}

/// Разобрать `logic_bureau` / `level_bureau_data` (`sub_578240`): ящики карты.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_bureau(bytes: &[u8], chunk: &'static str) -> Result<Vec<StoreBox>, SaveError> {
    let mut fields = Fields::new(bytes, chunk);
    let mut boxes = Vec::new();
    while fields.flag()? {
        let class = fields.string()?;
        if class == "DataBox" {
            // Ящик с данными (`sub_5AFD50`): только имя, предметов нет.
            boxes.push(StoreBox {
                name: fields.string()?,
                items: Vec::new(),
            });
            continue;
        }
        if class != "StoreBox" {
            return Err(format_error(format!(
                "{chunk}: ящик класса {class} неизвестен"
            )));
        }
        let name = fields.string()?;
        let mut items = Vec::new();
        loop {
            let slot = fields.u32()?;
            if slot == 0 {
                break;
            }
            items.push((slot, things::read_classed(&mut fields)?));
        }
        boxes.push(StoreBox { name, items });
    }
    let _tail = fields.u8()?;
    fields.finish()?;
    Ok(boxes)
}

/// Предмет на земле в складе логики: ячейка, предмет и ссылка на ячейку `items`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub slot: u32,
    pub thing: Thing,
    pub graph_class: String,
    pub flag: u32,
    /// Номер ячейки в `items`.
    pub floor_cell: u32,
}

/// Разобрать `logic_depot`.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_depot(bytes: &[u8]) -> Result<Vec<Dropped>, SaveError> {
    let mut fields = Fields::new(bytes, "logic_depot");
    let mut out = Vec::new();
    loop {
        let slot = fields.u32()?;
        if slot == u32::MAX {
            break;
        }
        let thing = things::read_classed(&mut fields)?;
        out.push(Dropped {
            slot,
            thing,
            graph_class: fields.string()?,
            flag: fields.u32()?,
            floor_cell: fields.u32()?,
        });
    }
    fields.finish()?;
    Ok(out)
}
