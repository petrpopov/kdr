//! Реестр знаний игрока: три архива, вкладка `database` журнала
//! (`docs/audit/m8/recon-database-sheet.md`, `recon/annotations/kdgame-journal.jsonl`).
//!
//! # Три архива, один формат узла
//!
//! `{ДИЗ 0x56E5C0}` узел 24 байта `{STL::string sys_name +0, int type_mask +0xC, int flags +0x10,
//! node* next +0x14}`; архивы: силы `0x70F5C4`, вещи `0x70F5C8`, сущности `0x70F5CC`. `Add` ищет по
//! `(type_mask, sys_name)`: **дубль = no-op**, новый узел — ПЕРЕД головой, итератор идёт от свежих
//! к старым. Бит 0 `flags` = «непрочитано», гасится показом (`sub_590DB0` и три брата: `*(_DWORD
//! *)(result + 16) &= ~1u`). Наполняется только `info(<вид>, <имя>)` из `item_sets.txt`:
//! `give(database_XX)` через `ThingsGiver` (`sub_632800/30/A20`, цель — боец) или применением
//! предмета игроком (`HandbookAcceptor`, `sub_5610B0/90/170`). Имя/описание/группу спрашивают у
//! фабрики при показе (`people/tech/forces/...` + `locale2`): [`HandbookCatalog`].
//!
//! # Маски видов: таблица переходов `0x53D664`
//!
//! Второй токен `info(...)` (`{ДИЗ}` pe_disasm): вещи `weapon`=1, `ammo`=2, `grenade`=4,
//! `implant`=8, `armor`=16, `medikit`=32, `key`=128, `camera`=256, `shield`=512, `scanner`=1024;
//! сущности `human`=256, `vehicle`=512, `trader`=1024; силы 0 (`sub_4ED350` = `xor eax,eax; ret`).
//!
//! # Четыре юнита вкладки
//!
//! `JournalDetail::{EquipmentUnit1, VehiclesUnit1, ForcesUnit1, HumansUnit1}`: фильтр итератора
//! (слот 9: `sub_58DA70`→0, `sub_58DAA0`→0x100, `sub_58DAD0`→0x200, `sub_58DA20`→1855 или маска
//! темы) и темы (слот 7): силы две (`jf_private`/ `jf_goverment`, `type` forces.txt), техника две
//! (`jf_tech`/`jf_robot`, `type` tech.txt), снаряжение пять (маска вида; «снаряжение» = 1832 =
//! implant|medikit|camera|shield|scanner), у людей каждая запись сама тема (`sub_595800`).

use crate::data::locale2::Locale2;
use crate::data::str_res::StringTable;
use crate::data::tables::load_logic_table;
use crate::logic::items::{DamageType, ItemTables};
use crate::logic::people::{PeopleTables, TechKind};
use crate::logic::things::InfoCategory;
use std::collections::BTreeMap;

/// Бит 0 флагов узла: «непрочитано». `{ДИЗ 0x590E14}`: `and dword ptr [eax + 0x10], 0xfffffffe`: гасится показом записи; ставится при добавлении (вызывающие передают 1).
pub const UNREAD: u32 = 1;

/// Маски вида вещи: `{ДИЗ 0x53D3F0}`, слот 4 акцептора. Те же биты, что [`crate::logic::slots::kind`] (`ThingInfo + 0x14`).
pub mod thing_mask {
    use crate::logic::slots::kind;

    pub const WEAPON: u32 = kind::FIREARM as u32;
    pub const AMMO: u32 = kind::AMMO as u32;
    pub const GRENADE: u32 = kind::GRENADE as u32;
    pub const IMPLANT: u32 = kind::IMPLANT as u32;
    pub const ARMOR: u32 = kind::ARMOR as u32;
    pub const MEDIKIT: u32 = kind::MEDIKIT as u32;
    pub const KEY: u32 = kind::KEY as u32;
    pub const CAMERA: u32 = kind::CAMERA as u32;
    pub const SHIELD: u32 = kind::SHIELD as u32;
    pub const SCANNER: u32 = kind::SCANNER as u32;
}

/// Маски вида сущности: `{ДИЗ 0x53D3F0}`, слот 3 акцептора. Те же биты, что виды реестра сущностей.
pub mod entity_mask {
    use crate::logic::registry;

    pub const HUMAN: u32 = registry::KIND_PEOPLE;
    pub const VEHICLE: u32 = registry::KIND_VEHICLE;
    pub const TRADER: u32 = registry::KIND_TRADER;
}

/// Фильтр вкладки `outfit` (`[КОРПУС sub_58DA20]`): константа при пустой теме: всё, ЧЕГО ПАРСЕР `info(...)` ВООБЩЕ МОЖЕТ НАПИСАТЬ в архив вещей, кроме `key` (128): 1855 = weapon|ammo|grenade|implant|armor|medikit|camera|shield|scanner.
pub const OUTFIT_FILTER: u32 = thing_mask::WEAPON
    | thing_mask::AMMO
    | thing_mask::GRENADE
    | thing_mask::IMPLANT
    | thing_mask::ARMOR
    | thing_mask::MEDIKIT
    | thing_mask::CAMERA
    | thing_mask::SHIELD
    | thing_mask::SCANNER;

/// Какой из трёх архивов.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Силы (организации): `0x70F5C4`, маска вида всегда 0.
    Forces,
    /// Вещи: `0x70F5C8`.
    Things,
    /// Сущности (люди/техника/торговцы): `0x70F5CC`.
    Entities,
}

/// Узел архива: 24 байта оригинала без указателя `next` (порядок держит `Vec`). `Serialize`/`Deserialize`: справочник идёт в сейв узлами как есть (куски 15–17 `logic_force/thing/entity_handbook`), ПОРЯДОК вектора значим: `nodes[0]` — свежайшая запись.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Node {
    /// `sys_name` записи: ключ в таблицах и в `locale2`, имя файла-баннера.
    pub sys_name: String,
    /// Маска вида (для сил всегда 0).
    pub type_mask: u32,
    /// Флаги; бит 0 — [`UNREAD`].
    pub flags: u32,
}

impl Node {
    /// Запись прочитана? Бит 0 снят.
    #[must_use]
    #[cfg(test)]
    pub fn is_read(&self) -> bool {
        self.flags & UNREAD == 0
    }
}

/// ≙ один односвязный список оригинала. [`Archive::add`] кладёт в голову, поэтому `nodes[0]` — самая свежая запись: тот же порядок, что даёт итератор оригинала (`sub_5960E0` идёт от головы).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Archive {
    nodes: Vec<Node>,
}

impl Archive {
    /// Пустой архив.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn new() -> Archive {
        Archive::default()
    }

    /// ≙ `sub_56E5C0` (и `sub_518ED0`/`sub_56E490` для вещей/сущностей): найти по `(type_mask, sys_name)`; нашлось: **ничего не делать** (`0x56e607 jne 0x56e65b`), иначе новый узел в голову, флаги из аргумента (писатели передают 1). Возвращает, появилась ли запись (удобство порта: оригинал ничего не возвращает).
    pub fn add(&mut self, sys_name: &str, type_mask: u32, flags: u32) -> bool {
        if self.find(type_mask, sys_name).is_some() {
            return false;
        }
        self.nodes.insert(
            0,
            Node {
                sys_name: sys_name.to_owned(),
                type_mask,
                flags,
            },
        );
        true
    }

    /// ≙ `sub_5694C0`: обход по `next`, сравнение `node+0x0C == type` и строки `node+0`.
    #[must_use]
    pub fn find(&self, type_mask: u32, sys_name: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .find(|node| node.type_mask == type_mask && node.sys_name == sys_name)
    }

    /// ≙ хвост `sub_590DB0`/`sub_590CD0`/`sub_590D40`/`sub_590E20`: нашлась: сбросить бит 0. Возвращает, была ли запись непрочитана.
    pub fn mark_read(&mut self, type_mask: u32, sys_name: &str) -> bool {
        let Some(node) = self
            .nodes
            .iter_mut()
            .find(|node| node.type_mask == type_mask && node.sys_name == sys_name)
        else {
            return false;
        };
        let was = node.flags & UNREAD != 0;
        node.flags &= !UNREAD;
        was
    }

    /// ≙ `sub_596090`/`sub_5960E0`: итератор с фильтрами-масками; нулевая маска — «фильтр выключен» (`test edx,edx; je`), отбор — побитовое пересечение, не равенство.
    pub fn iter(&self, type_mask: u32, flag_mask: u32) -> impl DoubleEndedIterator<Item = &Node> {
        self.nodes
            .iter()
            .filter(move |node| type_mask == 0 || node.type_mask & type_mask != 0)
            .filter(move |node| flag_mask == 0 || node.flags & flag_mask != 0)
    }

    /// Сколько записей в архиве.
    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Пуст ли архив.
    #[must_use]
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// ≙ `sub_50FD40` (новая игра): снести всё.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn clear(&mut self) {
        self.nodes.clear();
    }

    /// Узлы в порядке головы-списка: `nodes[0]` свежайшая запись, тот же порядок, в котором сейв их хранит и итератор оригинала читает.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Перезаписать архив из сейва ЦЕЛИКОМ, в сохранённом порядке (не через `add`: дублей в сейве нет по контракту `add`, а порядок головы-списка — часть состояния, как у `sub_50E750` лоада).
    pub fn restore(&mut self, nodes: Vec<Node>) {
        self.nodes = nodes;
    }
}

/// Реестр целиком: три архива ≙ три глобала `0x70F5C4/C8/CC`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handbook {
    forces: Archive,
    things: Archive,
    entities: Archive,
}

impl Handbook {
    /// Пустой реестр: состояние новой игры (`sub_50E530`/`sub_510110` сносят все три).
    #[must_use]
    pub fn new() -> Handbook {
        Handbook::default()
    }

    /// Архив по стороне.
    #[must_use]
    pub fn archive(&self, side: Side) -> &Archive {
        match side {
            Side::Forces => &self.forces,
            Side::Things => &self.things,
            Side::Entities => &self.entities,
        }
    }

    /// Архив по стороне, на запись.
    pub fn archive_mut(&mut self, side: Side) -> &mut Archive {
        match side {
            Side::Forces => &mut self.forces,
            Side::Things => &mut self.things,
            Side::Entities => &mut self.entities,
        }
    }

    /// ≙ акцепторы `ThingsGiver`/`HandbookAcceptor`: положить запись `info(...)` в свой архив; дубль по `(type_mask, sys_name)` — no-op (архив сам решает). Возвращает, появилась ли запись: писатель оригинала дёргает `sub_57CBF0` (`++dword_710F24`) только на настоящем добавлении, и «В журнал добавлена запись» обязан честно молчать на повторе.
    pub fn add_info(&mut self, side: Side, sys_name: &str, type_mask: u32) -> bool {
        self.archive_mut(side).add(sys_name, type_mask, UNREAD)
    }

    /// Сбросить «непрочитано» у одной записи.
    pub fn mark_read(&mut self, side: Side, type_mask: u32, sys_name: &str) -> bool {
        self.archive_mut(side).mark_read(type_mask, sys_name)
    }

    /// ≙ `sub_50FD40` ×3: новая игра.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn clear(&mut self) {
        self.forces.clear();
        self.things.clear();
        self.entities.clear();
    }

    /// Снять справочник в сериализуемый снимок: куски `logic_force/thing/entity_handbook` (`sub_50E750`), порядок узлов каждого архива сохраняется (`nodes[0]` — свежайшая запись).
    #[must_use]
    pub fn saved(&self) -> crate::logic::saves::SaveHandbook {
        crate::logic::saves::SaveHandbook {
            forces: self.forces.nodes().to_vec(),
            things: self.things.nodes().to_vec(),
            entities: self.entities.nodes().to_vec(),
        }
    }

    /// Перезаписать три архива из сейва, в сохранённом порядке.
    pub fn apply_saved(&mut self, saved: &crate::logic::saves::SaveHandbook) {
        self.forces.restore(saved.forces.clone());
        self.things.restore(saved.things.clone());
        self.entities.restore(saved.entities.clone());
    }
}

/// Архив + маска для вида `info(...)`: ≙ таблица переходов `0x53D664` ([`Side`] — какой слот акцептора: `organization`→слот 2, `human/trader/vehicle`→слот 3, остальное→слот 4).
#[must_use]
pub fn info_slot(category: InfoCategory) -> (Side, u32) {
    match category {
        InfoCategory::Key => (Side::Things, thing_mask::KEY),
        InfoCategory::Implant => (Side::Things, thing_mask::IMPLANT),
        InfoCategory::Camera => (Side::Things, thing_mask::CAMERA),
        InfoCategory::Shield => (Side::Things, thing_mask::SHIELD),
        InfoCategory::Weapon => (Side::Things, thing_mask::WEAPON),
        InfoCategory::Ammo => (Side::Things, thing_mask::AMMO),
        InfoCategory::Armor => (Side::Things, thing_mask::ARMOR),
        InfoCategory::Scanner => (Side::Things, thing_mask::SCANNER),
        InfoCategory::Grenade => (Side::Things, thing_mask::GRENADE),
        InfoCategory::Medikit => (Side::Things, thing_mask::MEDIKIT),
        InfoCategory::Human => (Side::Entities, entity_mask::HUMAN),
        InfoCategory::Trader => (Side::Entities, entity_mask::TRADER),
        InfoCategory::Vehicle => (Side::Entities, entity_mask::VEHICLE),
        InfoCategory::Organization => (Side::Forces, 0),
    }
}

/// Как записи юнита раскладываются по темам ([`Unit`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grouping {
    /// Ключ темы — маска вида: запись попадает в тему пересечением `type_mask & key` (вкладка `outfit`; «снаряжение» = 1832 = пять битов).
    ByMask,
    /// Ключ темы — числовое поле таблицы (`type` forces.txt/tech.txt, снятое каталогом).
    ByField,
    /// Тем нет: каждая запись сама тема (вкладка `people`, `sub_595800`).
    PerRecord,
}

/// Одна тема юнита: ключ сопоставления и `str_res`-ключ заголовка.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Topic {
    pub key: u32,
    pub title_key: &'static str,
}

/// Юнит вкладки `database` ≙ `JournalDetail::*Unit1`: фильтр итератора (слот 9), темы (слот 7), каталог баннеров (`sub_45C260`).
#[derive(Debug, Clone, Copy)]
pub struct Unit {
    /// Имя кнопки-подвкладки на листе `DatabaseSheet`.
    pub widget: &'static str,
    /// Чей архив.
    pub side: Side,
    /// Маска итератора юнита: `sub_58DA20` (1855), `sub_58DAD0` (0x200), `sub_58DA70` (0), `sub_58DAA0` (0x100).
    pub filter: u32,
    pub grouping: Grouping,
    /// Темы в порядке их построения слотом 7.
    pub topics: &'static [Topic],
    /// Каталог баннеров (`sub_45C260`), к которому приписывается `<sys_name>.tga`.
    pub banner_dir: &'static str,
}

/// Порядок юнитов — порядок кнопок на листе (`sub_470370` перебирает `this+112` шагом 8, тот же порядок, что строки `DatabaseSheet.txt`).
pub const UNITS: [Unit; 4] = [
    // Слот 7 `sub_5952E0`: jf_armor(16), jf_weapons(1), jf_ammunition(2), jf_grenades(4), jf_equipment(1832). Ключ 16 подписан строкой `jf_armor` = «Тип брони:» (подписью стата), а НЕ `jf_armours` = «Броня»: родная особенность данных, воспроизводится.
    Unit {
        widget: "outfit",
        side: Side::Things,
        filter: OUTFIT_FILTER,
        grouping: Grouping::ByMask,
        topics: &[
            Topic {
                key: 16,
                title_key: "jf_armor",
            },
            Topic {
                key: 1,
                title_key: "jf_weapons",
            },
            Topic {
                key: 2,
                title_key: "jf_ammunition",
            },
            Topic {
                key: 4,
                title_key: "jf_grenades",
            },
            Topic {
                key: 1832,
                title_key: "jf_equipment",
            },
        ],
        banner_dir: "pictures/interface/inventory/",
    },
    // Слот 7 `sub_5959F0`: jf_tech(0), jf_robot(1): `type` tech.txt: tech/robot.
    Unit {
        widget: "tech",
        side: Side::Entities,
        filter: entity_mask::VEHICLE,
        grouping: Grouping::ByField,
        topics: &[
            Topic {
                key: 0,
                title_key: "jf_tech",
            },
            Topic {
                key: 1,
                title_key: "jf_robot",
            },
        ],
        banner_dir: "pictures/interface/Banners/Tech/",
    },
    // Слот 7 `sub_595670`: jf_private(0), jf_goverment(1): `type` forces.txt.
    Unit {
        widget: "forces",
        side: Side::Forces,
        filter: 0,
        grouping: Grouping::ByField,
        topics: &[
            Topic {
                key: 0,
                title_key: "jf_private",
            },
            Topic {
                key: 1,
                title_key: "jf_goverment",
            },
        ],
        banner_dir: "pictures/interface/Banners/Forces/",
    },
    // Слот 7 `sub_595800`: строк-групп нет, каждая запись сама тема.
    Unit {
        widget: "people",
        side: Side::Entities,
        filter: entity_mask::HUMAN,
        grouping: Grouping::PerRecord,
        topics: &[],
        banner_dir: "pictures/interface/Banners/People/",
    },
];

/// Строка таблицы `forces.txt` + оверлей `locale2`: то, чем фабрика `ForceInfo` (`sub_514DF0`/`sub_518FB0`) кормит карточку.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ForceEntry {
    /// `locale2`-имя (`forces.<sys>.name`).
    pub name: String,
    /// `locale2`-описание (`forces.<sys>.description`).
    pub description: String,
    /// `type` forces.txt: `private` = 0, `goverment` = 1: ключ темы юнита сил.
    pub group: u32,
}

/// Данные для карточек: таблицы оригинала, из которых фабрики строят `Info`-объекты. Архив узла имени/описания НЕ хранит (их спрашивают у фабрики при показе); та же граница здесь: [`Handbook`] хранит `sys_name`, [`HandbookCatalog`] отвечает на вопросы о нём.
#[derive(Debug, Clone, Default)]
pub struct HandbookCatalog {
    locale2: Locale2,
    people: PeopleTables,
    forces: BTreeMap<String, ForceEntry>,
}

impl HandbookCatalog {
    /// Прочитать `people.txt`/`tech.txt` (`PeopleTables`), `forces.txt` и оверлей `locale2`. # Errors: таблица не читается или не парсится; экран тогда показывает только `sys_name`.
    pub fn load(assets: &crate::data::Assets) -> Result<Self, crate::data::tables::LogicError> {
        let locale2 = Locale2::load_or_empty(assets);
        let people = PeopleTables::load(assets)?;
        let mut forces = BTreeMap::new();
        let table = load_logic_table(assets, "forces")?;
        for row in table.rows() {
            let Some(sys_name) = row.get("sys_name").map(str::trim) else {
                continue;
            };
            if sys_name.is_empty() {
                continue;
            }
            let group = match row.get("type").unwrap_or_default().trim() {
                "goverment" => 1,
                // `private` и любое другое написание: тема «Частные», ключ 0.
                _ => 0,
            };
            forces.insert(
                sys_name.to_owned(),
                ForceEntry {
                    name: locale2.field_owned("forces", sys_name, "name"),
                    description: locale2.field_owned("forces", sys_name, "description"),
                    group,
                },
            );
        }
        Ok(Self {
            locale2,
            people,
            forces,
        })
    }

    /// Отображаемое имя записи: `locale2`-имя таблицы вида, для вещей колонка имени [`ItemTables`] (уже локализована при загрузке), без всякой строки — `sys_name`.
    #[must_use]
    pub fn display_name(&self, side: Side, sys_name: &str, things: &ItemTables) -> String {
        match side {
            Side::Forces => self
                .forces
                .get(sys_name)
                .map_or_else(|| sys_name.to_owned(), |entry| entry.name.clone()),
            Side::Entities => {
                if let Some(person) = self.people.people.get(sys_name) {
                    person.name.clone()
                } else if let Some(tech) = self.people.tech.get(sys_name) {
                    tech.name.clone()
                } else {
                    sys_name.to_owned()
                }
            }
            Side::Things => things
                .weapons
                .get(sys_name)
                .map(|info| info.common.name.clone())
                .or_else(|| {
                    things
                        .ammunition
                        .get(sys_name)
                        .map(|i| i.common.name.clone())
                })
                .or_else(|| things.armors.get(sys_name).map(|i| i.common.name.clone()))
                .or_else(|| things.grenades.get(sys_name).map(|i| i.common.name.clone()))
                .or_else(|| {
                    things
                        .equipment
                        .get(sys_name)
                        .map(|i| i.common.name.clone())
                })
                .unwrap_or_else(|| sys_name.to_owned()),
        }
    }

    /// Описание записи: текст карточки (`Info+28`), для вещей колонка описания таблиц.
    #[must_use]
    pub fn description(&self, side: Side, sys_name: &str, things: &ItemTables) -> String {
        match side {
            Side::Forces => self
                .forces
                .get(sys_name)
                .map_or_else(String::new, |entry| entry.description.clone()),
            Side::Entities => {
                if self.people.people.contains_key(sys_name) {
                    self.locale2.field_owned("people", sys_name, "description")
                } else if self.people.tech.contains_key(sys_name) {
                    self.locale2.field_owned("tech", sys_name, "description")
                } else {
                    String::new()
                }
            }
            Side::Things => things
                .weapons
                .get(sys_name)
                .map(|info| info.common.description.clone())
                .or_else(|| {
                    things
                        .ammunition
                        .get(sys_name)
                        .map(|i| i.common.description.clone())
                })
                .or_else(|| {
                    things
                        .armors
                        .get(sys_name)
                        .map(|i| i.common.description.clone())
                })
                .or_else(|| {
                    things
                        .grenades
                        .get(sys_name)
                        .map(|i| i.common.description.clone())
                })
                .or_else(|| {
                    things
                        .equipment
                        .get(sys_name)
                        .map(|i| i.common.description.clone())
                })
                .unwrap_or_default(),
        }
    }

    /// Имя картинки карточки — то, что `sub_472150` приписывает к каталогу юнита (`sub_45C260`) и `.tga`.
    /// У вещей это НЕ `sys_name`: `{ДИЗ}` `sub_591F40` кладёт в первый указатель карточки `c_str(info + 0x40)` (`0x591F89 call 0x537FC0`, `0x537FC0: lea eax, [ecx+0x40]`), а `+0x40` прототипа вещи — колонка `item_shader` (`{ПСК sub_53DE10}`, `v1 + 16`), вида `weapons/wolf2`. Вещи без строки в таблицах — пустое имя.
    /// У сил, людей и техники — `sys_name` (`{ДАН}` все ключи `info()` этих видов находят баннер `<каталог><sys_name>.tga`, recon-database-sheet §3.2).
    #[must_use]
    pub fn picture_stem(side: Side, sys_name: &str, things: &ItemTables) -> String {
        match side {
            Side::Things => things
                .common(sys_name)
                .map(|common| common.item_shader.trim().to_owned())
                .unwrap_or_default(),
            Side::Forces | Side::Entities => sys_name.to_owned(),
        }
    }

    /// Ключ темы (`Grouping::ByField`) для записи: `type` forces.txt/tech.txt; у остальных группировок ответа нет, `None`.
    #[must_use]
    pub fn group(&self, side: Side, sys_name: &str) -> Option<u32> {
        match side {
            Side::Forces => self.forces.get(sys_name).map(|entry| entry.group),
            Side::Entities => self.people.tech.get(sys_name).map(|tech| match tech.kind {
                TechKind::Robot => 1,
                // `tech` и неизвестное написание: тема «Техника» (ключ 0).
                _ => 0,
            }),
            Side::Things => None,
        }
    }

    /// Двухколоночная карточка: пары «ключ подписи в `str_res` → значение» для `people` и `tech`; у сил карточка без статов, пустой список (`sub_592060` кладёт в `left`/`right` пустую строку `byte_6820FC`). Вещам здесь тоже пусто, но не потому, что колонок нет: их строит слот 1 класса прототипа (`sub_591F40`), это [`crate::logic::item_card::item_card`], который зовёт карточка журнала. Порядок — порядок ostream'а оригинала (`sub_592140` люди, `sub_5926E0` техника); урон техники печатается «<число> (<тип>)», литералы `" ("`/`")"` там же.
    #[must_use]
    pub fn stat_rows(&self, side: Side, sys_name: &str) -> Vec<(&'static str, String)> {
        match side {
            Side::Entities => {
                if let Some(person) = self.people.people.get(sys_name) {
                    vec![
                        ("jf_wisdom", person.wisdom.to_string()),
                        ("jf_health", person.health.to_string()),
                        ("jf_accuracy", person.accuracy.to_string()),
                        ("jf_dexterity", person.dexterity.to_string()),
                        ("jf_strength", person.strength.to_string()),
                        ("jf_exp4kill", person.experience.to_string()),
                    ]
                } else if let Some(tech) = self.people.tech.get(sys_name) {
                    let damage = |damage: &crate::logic::people::TechDamage| {
                        format!(
                            "{} ({})",
                            damage.amount,
                            damage_type_text(damage.damage_type)
                        )
                    };
                    vec![
                        ("jf_drive", tech.drive.to_string()),
                        ("jf_armor", damage_type_text(tech.armor).to_owned()),
                        ("jf_wisdom", tech.intelligence.to_string()),
                        ("jf_health", tech.health.to_string()),
                        ("jf_accuracy", tech.accuracy.to_string()),
                        ("jf_capacity", tech.capacity.to_string()),
                        ("jf_dexterity", tech.dexterity.to_string()),
                        ("jf_mps", tech.movepoints.to_string()),
                        ("tp_bdmg", damage(&tech.basic_damage)),
                        ("tp_admg", damage(&tech.additional_damage)),
                        ("jf_exp4kill", tech.experience_for_kill.to_string()),
                        ("jf_exp4hack", tech.experience_for_hack.to_string()),
                    ]
                } else {
                    Vec::new()
                }
            }
            Side::Forces | Side::Things => Vec::new(),
        }
    }
}

/// Текст типа повреждения, как его печатает карточка техники: слово таблицы. Для [`DamageType::Unknown`] пусто (написания нет ни в одной колонке данных).
fn damage_type_text(kind: DamageType) -> &'static str {
    match kind {
        DamageType::None => "none",
        DamageType::Strike => "strike",
        DamageType::Shock => "shock",
        DamageType::Energy => "energy",
        DamageType::Electric => "electric",
        DamageType::Explosive => "explosive",
        DamageType::Flame => "flame",
        DamageType::Unknown => "",
    }
}

/// Что показывает вкладка `database` для одного юнита: снимок для экрана из архива + каталога. Темы без записей не попадают (`sub_5937B0` = «тема пуста»: навигация её перескакивает), у `people` каждая запись — тема с одной записью.
pub struct UnitView {
    /// Заголовок темы (`str_res` уже применён) и её записи.
    pub topics: Vec<(String, Vec<Node>)>,
}

/// Собрать [`UnitView`]. `unit` — юнит из [`UNITS`], `handbook` — реестр, `catalog` — таблицы, `things` — таблицы предметов (имена/описания вещей), `strings` — `str_res` для заголовков тем.
#[must_use]
pub fn unit_view(
    unit: &Unit,
    handbook: &Handbook,
    catalog: &HandbookCatalog,
    things: &ItemTables,
    strings: &StringTable,
) -> UnitView {
    let archive = handbook.archive(unit.side);
    match unit.grouping {
        Grouping::PerRecord => UnitView {
            topics: archive
                .iter(unit.filter, 0)
                .map(|node| {
                    (
                        catalog.display_name(unit.side, &node.sys_name, things),
                        vec![node.clone()],
                    )
                })
                .collect(),
        },
        Grouping::ByMask => {
            let mut topics = Vec::new();
            for topic in unit.topics {
                let records: Vec<Node> = archive
                    .iter(unit.filter, 0)
                    .filter(|node| node.type_mask & topic.key != 0)
                    .cloned()
                    .collect();
                if !records.is_empty() {
                    topics.push((strings.get(topic.title_key).to_owned(), records));
                }
            }
            UnitView { topics }
        }
        Grouping::ByField => {
            let mut topics = Vec::new();
            for topic in unit.topics {
                let records: Vec<Node> = archive
                    .iter(unit.filter, 0)
                    .filter(|node| catalog.group(unit.side, &node.sys_name) == Some(topic.key))
                    .cloned()
                    .collect();
                if !records.is_empty() {
                    topics.push((strings.get(topic.title_key).to_owned(), records));
                }
            }
            UnitView { topics }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `add` кладёт в ГОЛОВУ: итератор идёт от свежих к старым (push-front оригинала).
    #[test]
    fn fresh_records_come_first() {
        let mut archive = Archive::new();
        assert!(archive.add("old", 0, UNREAD));
        assert!(archive.add("new", 0, UNREAD));
        let names: Vec<&str> = archive
            .iter(0, 0)
            .map(|node| node.sys_name.as_str())
            .collect();
        assert_eq!(names, ["new", "old"]);
    }

    /// Дубль по (type_mask, sys_name): no-op, ни новой записи, ни перетасовки порядка.
    #[test]
    fn a_duplicate_is_a_no_op() {
        let mut archive = Archive::new();
        archive.add("first", 1, UNREAD);
        archive.add("second", 2, UNREAD);
        assert!(!archive.add("first", 1, UNREAD));
        assert_eq!(archive.len(), 2);
        let names: Vec<&str> = archive
            .iter(0, 0)
            .map(|node| node.sys_name.as_str())
            .collect();
        assert_eq!(names, ["second", "first"], "дубль не перетасовывает список");
    }

    /// Один `sys_name` под РАЗНЫМИ масками: разные записи (поиск ведёт пару).
    #[test]
    fn the_same_name_under_different_masks_is_two_records() {
        let mut archive = Archive::new();
        assert!(archive.add("twin", thing_mask::WEAPON, UNREAD));
        assert!(archive.add("twin", thing_mask::AMMO, UNREAD));
        assert_eq!(archive.len(), 2);
        assert!(archive.find(thing_mask::WEAPON, "twin").is_some());
        assert!(archive.find(thing_mask::AMMO, "twin").is_some());
        assert!(archive.find(thing_mask::ARMOR, "twin").is_none());
    }

    /// Итератор фильтрует пересечением масок; 0 = фильтр выключен (`sub_596090`).
    #[test]
    fn the_iterator_filters_by_bit_masks_and_zero_disables_the_filter() {
        let mut archive = Archive::new();
        archive.add("gun", thing_mask::WEAPON, UNREAD);
        archive.add("rounds", thing_mask::AMMO, UNREAD);
        archive.add("vest", thing_mask::ARMOR, 0); // «прочитано»

        let names: Vec<&str> = archive
            .iter(thing_mask::WEAPON | thing_mask::AMMO, 0)
            .map(|node| node.sys_name.as_str())
            .collect();
        assert_eq!(names, ["rounds", "gun"], "фильтр маски режет броню");

        let unread: Vec<&str> = archive
            .iter(0, UNREAD)
            .map(|n| n.sys_name.as_str())
            .collect();
        assert_eq!(unread, ["rounds", "gun"], "фильтр флагов режет прочитанное");

        let all: Vec<&str> = archive.iter(0, 0).map(|n| n.sys_name.as_str()).collect();
        assert_eq!(all.len(), 3, "нулевые маски не фильтруют");
    }

    /// `mark_read` гасит бит 0 и отвечает, была ли запись непрочитана; чужой `sys_name` — false.
    #[test]
    fn mark_read_clears_bit_zero_and_reports_the_previous_state() {
        let mut archive = Archive::new();
        archive.add("a", 0, UNREAD);
        assert!(archive.mark_read(0, "a"), "свежая запись непрочитана");
        assert!(
            !archive.mark_read(0, "a"),
            "повторный показ — уже прочитана"
        );
        assert_eq!(archive.iter(0, UNREAD).count(), 0);
        assert!(!archive.mark_read(0, "нет такой"), "промах — не паника");
    }

    /// `info_slot`: вид -> (архив, маска): таблица `0x53D664` перечислением, не диапазоном.
    #[test]
    fn info_slots_match_the_original_jump_table() {
        use InfoCategory::*;
        assert_eq!(info_slot(Organization), (Side::Forces, 0));
        assert_eq!(info_slot(Human), (Side::Entities, 256));
        assert_eq!(info_slot(Vehicle), (Side::Entities, 512));
        assert_eq!(info_slot(Trader), (Side::Entities, 1024));
        assert_eq!(info_slot(Weapon), (Side::Things, 1));
        assert_eq!(info_slot(Ammo), (Side::Things, 2));
        assert_eq!(info_slot(Grenade), (Side::Things, 4));
        assert_eq!(info_slot(Implant), (Side::Things, 8));
        assert_eq!(info_slot(Armor), (Side::Things, 16));
        assert_eq!(info_slot(Medikit), (Side::Things, 32));
        assert_eq!(info_slot(Key), (Side::Things, 128));
        assert_eq!(info_slot(Camera), (Side::Things, 256));
        assert_eq!(info_slot(Shield), (Side::Things, 512));
        assert_eq!(info_slot(Scanner), (Side::Things, 1024));
    }

    /// Фильтры четырёх юнитов и их архивы (слот 9 каждого юнита): что юнит вообще показывает.
    /// Снаряжение — все вещи, кроме ключей; техника — только машины; люди — только люди; силы —
    /// весь свой архив.
    #[test]
    fn every_unit_lists_only_the_records_its_filter_admits() {
        let mut handbook = Handbook::new();
        for (name, mask) in [
            ("gun", thing_mask::WEAPON),
            ("rounds", thing_mask::AMMO),
            ("grenade", thing_mask::GRENADE),
            ("implant", thing_mask::IMPLANT),
            ("vest", thing_mask::ARMOR),
            ("medikit", thing_mask::MEDIKIT),
            ("key", thing_mask::KEY),
            ("camera", thing_mask::CAMERA),
            ("shield", thing_mask::SHIELD),
            ("scanner", thing_mask::SCANNER),
        ] {
            handbook.add_info(Side::Things, name, mask);
        }
        handbook.add_info(Side::Entities, "loris", entity_mask::HUMAN);
        handbook.add_info(Side::Entities, "drone", entity_mask::VEHICLE);
        handbook.add_info(Side::Entities, "samlee", entity_mask::TRADER);
        handbook.add_info(Side::Forces, "syndicate", 0);
        handbook.add_info(Side::Forces, "police", 0);

        let listed = |widget: &str| -> Vec<String> {
            let unit = UNITS
                .iter()
                .find(|unit| unit.widget == widget)
                .unwrap_or_else(|| panic!("нет юнита {widget}"));
            let mut names: Vec<String> = handbook
                .archive(unit.side)
                .iter(unit.filter, 0)
                .map(|node| node.sys_name.clone())
                .collect();
            names.sort_unstable();
            names
        };
        assert_eq!(
            listed("outfit"),
            [
                "camera", "grenade", "gun", "implant", "medikit", "rounds", "scanner", "shield",
                "vest"
            ],
            "sub_58DA20: всё, кроме ключа"
        );
        assert_eq!(listed("tech"), ["drone"], "sub_58DAD0: только техника");
        assert_eq!(listed("people"), ["loris"], "sub_58DAA0: только люди");
        assert_eq!(
            listed("forces"),
            ["police", "syndicate"],
            "sub_58DA70: без фильтра"
        );
    }

    /// Темы юнитов (слот 7): состав, ключи и ПОРЯДОК (виден игроку как порядок листания).
    #[test]
    fn unit_topics_match_the_original_slot_seven_builders() {
        let unit = |widget: &str| {
            UNITS
                .iter()
                .find(|unit| unit.widget == widget)
                .unwrap_or_else(|| panic!("нет юнита {widget}"))
        };
        let keys = |widget: &str| -> Vec<(u32, &'static str)> {
            unit(widget)
                .topics
                .iter()
                .map(|topic| (topic.key, topic.title_key))
                .collect()
        };
        assert_eq!(
            keys("outfit"),
            [
                (16, "jf_armor"),
                (1, "jf_weapons"),
                (2, "jf_ammunition"),
                (4, "jf_grenades"),
                (1832, "jf_equipment"),
            ],
            "sub_5952E0; 1832 = implant|medikit|camera|shield|scanner; НЕ jf_armours"
        );
        assert_eq!(
            keys("tech"),
            [(0, "jf_tech"), (1, "jf_robot")],
            "sub_5959F0"
        );
        assert_eq!(
            keys("forces"),
            [(0, "jf_private"), (1, "jf_goverment")],
            "sub_595670"
        );
        assert!(
            unit("people").topics.is_empty(),
            "sub_595800: записи сами темы"
        );
    }

    /// `add_info` рапортует только о настоящем добавлении (писатель оригинала дёргает счётчик изменений только на настоящем Add).
    #[test]
    fn add_info_reports_only_real_additions() {
        let mut handbook = Handbook::new();
        assert!(handbook.add_info(Side::Forces, "syndicate", 0));
        assert!(!handbook.add_info(Side::Forces, "syndicate", 0));
        assert_eq!(handbook.archive(Side::Forces).len(), 1);
    }

    /// `clear` ≙ новая игра: все три архива пусты.
    #[test]
    fn clear_empties_all_three_archives() {
        let mut handbook = Handbook::new();
        handbook.add_info(Side::Forces, "syndicate", 0);
        handbook.add_info(Side::Things, "k16", thing_mask::WEAPON);
        handbook.add_info(Side::Entities, "loris", entity_mask::HUMAN);
        handbook.clear();
        assert!(handbook.archive(Side::Forces).is_empty());
        assert!(handbook.archive(Side::Things).is_empty());
        assert!(handbook.archive(Side::Entities).is_empty());
    }

    /// `unit_view`: раскладка по темам. ByMask: пересечение (броня и «снаряжение»-куча не пересекаются), пустые темы пропадают, порядок тем — порядок слота 7.
    #[test]
    fn unit_view_groups_by_mask_and_drops_empty_topics() {
        let mut handbook = Handbook::new();
        handbook.add_info(Side::Things, "k16", thing_mask::WEAPON);
        handbook.add_info(Side::Things, "kevlar", thing_mask::ARMOR);
        let catalog = HandbookCatalog::default();
        let things = ItemTables::default();
        let strings = StringTable::default();
        let outfit = UNITS
            .iter()
            .find(|unit| unit.widget == "outfit")
            .expect("outfit");

        let view = unit_view(outfit, &handbook, &catalog, &things, &strings);
        assert_eq!(
            view.topics.len(),
            2,
            "пустые темы (амуниция/гранаты/снаряжение) пропали"
        );
        assert_eq!(view.topics[0].1.len(), 1, "kevlar -> тема jf_armor (16)");
        assert_eq!(
            view.topics[1].1[0].sys_name, "k16",
            "k16 -> тема jf_weapons (1)"
        );
    }

    /// `unit_view`, PerRecord: каждая запись сама тема, заголовок = имя из каталога.
    #[test]
    fn unit_view_makes_every_people_record_its_own_topic() {
        let mut handbook = Handbook::new();
        handbook.add_info(Side::Entities, "loris", entity_mask::HUMAN);
        handbook.add_info(Side::Entities, "guard", entity_mask::HUMAN);
        // Техника (512) фильтром людей (256) отрезается.
        handbook.add_info(Side::Entities, "patrol_drone", entity_mask::VEHICLE);
        let catalog = HandbookCatalog::default();
        let things = ItemTables::default();
        let strings = StringTable::default();
        let people = UNITS
            .iter()
            .find(|unit| unit.widget == "people")
            .expect("people");

        let view = unit_view(people, &handbook, &catalog, &things, &strings);
        assert_eq!(view.topics.len(), 2, "техника не проходит фильтр юнита");
        assert_eq!(view.topics[0].0, "guard", "свежая запись — первая тема");
        assert_eq!(view.topics[0].1.len(), 1, "у темы-записи ровно одна запись");
    }
}
