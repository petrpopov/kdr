//! Предметы оригинала (`ArmorThing`, `WeaponThing`, `AmmoThing` …) в сейве и их перевод в
//! [`Carried`] порта.
//!
//! Раскладка (`sub_53BDB0`, база всех предметов): три слова (`+8`, `+12`, `+4`), имя записи
//! таблицы, метка `0xFFFF0001` (версия 1), вид предмета (`ThingInfo+20`: маска вида — 1 оружие,
//! 2 патроны, 16 броня …), байт «есть ссылка» и слово ссылки. Хвост по классу: патроны, аптечки и
//! деньги несут слово количества (`sub_53BD60`); оружие — байт «заряжено» и вложенный
//! `AmmoThing` (`sub_53C330`); остальные классы хвоста не имеют.

use super::super::SaveError;
use super::fields::{format_error, Fields};
use crate::logic::carried::Carried;

/// Метка версии 1 предмета (`-65535`).
const THING_MARKER: u32 = 0xFFFF_0001;

/// Один предмет сейва.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    /// Класс: `AmmoThing`, `WeaponThing` …
    pub class: String,
    /// Три слова базы (`+8`, `+12`, `+4`); смысл не снят, во всех сейвах — идентификатор в третьем.
    pub words: [u32; 3],
    /// Имя записи таблицы предметов (`sys_name`).
    pub name: String,
    /// Маска вида (`ThingInfo+20`).
    pub kind: u32,
    /// Слово ссылки (номер хозяина), если есть.
    pub holder: Option<u32>,
    /// Количество у патронов, аптечек и денег.
    pub quantity: Option<u32>,
    /// Заряженные патроны у оружия.
    pub loaded: Option<Box<Thing>>,
}

/// Классы предметов, которые умеем читать.
#[must_use]
pub fn is_thing_class(class: &str) -> bool {
    matches!(
        class,
        "AmmoThing"
            | "MedikitThing"
            | "MoneyThing"
            | "WeaponThing"
            | "ImplantThing"
            | "ArmorThing"
            | "KeyThing"
            | "GrenadeThing"
            | "ShieldThing"
            | "CameraThing"
            | "ScannerThing"
    )
}

/// Прочитать предмет известного класса.
///
/// # Errors
/// Неизвестный класс или раскладка не сошлась.
pub fn read(fields: &mut Fields<'_>, class: &str) -> Result<Thing, SaveError> {
    if !is_thing_class(class) {
        return Err(format_error(format!("предмет неизвестного класса {class}")));
    }
    let words = [fields.u32()?, fields.u32()?, fields.u32()?];
    let name = fields.string()?;
    let marker = fields.u32()?;
    if marker != THING_MARKER {
        return Err(format_error(format!(
            "предмет {name}: метка {marker:#x}, ожидалась {THING_MARKER:#x}"
        )));
    }
    let kind = fields.u32()?;
    let holder = if fields.flag()? {
        Some(fields.u32()?)
    } else {
        None
    };
    let mut thing = Thing {
        class: class.to_owned(),
        words,
        name,
        kind,
        holder,
        quantity: None,
        loaded: None,
    };
    match class {
        "AmmoThing" | "MedikitThing" | "MoneyThing" => thing.quantity = Some(fields.u32()?),
        "WeaponThing" if fields.flag()? => {
            let inner = fields.string()?;
            thing.loaded = Some(Box::new(read(fields, &inner)?));
        }
        _ => {}
    }
    Ok(thing)
}

/// Прочитать «класс + предмет» подряд.
///
/// # Errors
/// Раскладка не сошлась.
pub fn read_classed(fields: &mut Fields<'_>) -> Result<Thing, SaveError> {
    let class = fields.string()?;
    read(fields, &class)
}

impl Thing {
    /// Перевод в предмет порта. `None` — класс, которого у порта нет.
    #[must_use]
    pub fn to_carried(&self) -> Option<Carried> {
        let count = self.quantity.map(|value| value as i32);
        Some(match self.class.as_str() {
            "AmmoThing" => Carried::Ammo {
                ammo: self.name.clone(),
                count,
            },
            "MedikitThing" => Carried::Medikit {
                equipment: self.name.clone(),
                charge: count,
            },
            "MoneyThing" => Carried::Money(count),
            "WeaponThing" => Carried::Weapon {
                weapon: self.name.clone(),
                ammo: self.loaded.as_ref().map(|inner| inner.name.clone()),
                rounds: self
                    .loaded
                    .as_ref()
                    .and_then(|inner| inner.quantity)
                    .map(|n| n as i32),
            },
            "ImplantThing" => Carried::Implant(self.name.clone()),
            "ArmorThing" => Carried::Armor(self.name.clone()),
            "KeyThing" => Carried::Key(self.name.clone()),
            "GrenadeThing" => Carried::Grenade(self.name.clone()),
            "ShieldThing" => Carried::Shield(self.name.clone()),
            "CameraThing" => Carried::Camera(self.name.clone()),
            "ScannerThing" => Carried::Scanner(self.name.clone()),
            _ => return None,
        })
    }
}
