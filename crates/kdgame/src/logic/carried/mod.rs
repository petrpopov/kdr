//! What a body actually CARRIES at runtime -- an owning mirror of
//! [`super::inventory::ItemInstance`].
//!
//! [`super::loadout::equip`] resolves a spawn row's seven name columns into
//! `Inventory<ItemInstance<'a>>`, and every variant of that type BORROWS its record out of
//! [`super::items::ItemTables`]. That is right for a one-shot resolve and wrong for a live game:
//! the scene has to own the tables AND the bodies, and a body holding a borrow into a sibling
//! field of the same struct cannot be expressed in Rust at all.
//!
//! So a carried item keeps the item's `sys_name` instead of a reference, and the holder looks the
//! record back up when it needs one. The names are the tables' own keys, so the lookup is exact
//! and cannot drift.
//!
//! This costs one map lookup per use and buys the ability to keep an inventory alive for the whole
//! level -- which is what every combat consumer needs.

use super::death::{Group, Inventory};
use super::inventory::ItemInstance;
use super::items::{
    AmmoInfo, ArmorInfo, EquipmentInfo, GrenadeInfo, ItemKind, ItemTables, WeaponInfo,
};
use super::loadout::Loadout;
use super::slots;
use super::things::InfoCategory;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Класс предмета — `*(ThingInfo + 0x14)`, геттер `sub_4FB390` (`0x4FB390`:
/// `mov eax,[ecx+0x14]; ret`), и МАСКИ, которыми его спрашивают.
///
/// Класс однобитный, битов ровно одиннадцать, и все одиннадцать сняты дизассемблером с
/// конструкторов `*Info` (`push <imm>` перед `call 0x535240`, который пишет третий аргумент в
/// `[edi+0x14]`) — `docs/audit/recon-fast-access-mask.md` §2. Независимое подтверждение полноты:
/// в `.rdata` подряд лежат ровно одиннадцать имён вещей (`0x691CA4..0x691D28`), а фабрика
/// `sub_536820` — `switch` ровно по этим одиннадцати значениям с `CasusImprovisus` в `default`.
///
/// Шесть битов уже жили в [`slots::kind`] и берутся оттуда, чтобы источник истины остался один;
/// пять (`32`, `128`, `256`, `512`, `1024`) закрыты только этой разведкой — до неё порт складывал
/// четыре из них в один [`slots::Kind::Handheld`] = `256` «представитель», а ключа не знал вовсе.
///
/// ⚠️ [`slots::kind_of`] по-прежнему отвечает `Handheld` (`256`) для КЛЮЧА и для записи
/// энциклопедии; здесь ключ — свой бит `128`, и в руки он не идёт. Расхождение двух отображений
/// названо в `oracle/KNOWN_DIVERGENCES.md`, секция `## F5`.
pub mod class {
    use super::slots::kind;

    /// `WeaponInfo` (`0x535320`) — оружие.
    pub const WEAPON: i32 = kind::FIREARM;
    /// `AmmoInfo` (`0x534820`) — патроны.
    pub const AMMO: i32 = kind::AMMO;
    /// `GrenadeInfo` (`0x534B20`) — граната.
    pub const GRENADE: i32 = kind::GRENADE;
    /// `ImplantInfo` (`0x534C20`) — имплант.
    pub const IMPLANT: i32 = kind::IMPLANT;
    /// `ArmorInfo` (`0x534980`) — броня, шлем и корпус одним битом.
    pub const ARMOR: i32 = kind::ARMOR;
    /// `MedikitInfo` (`0x5369AE: push 0x20`) — аптечка.
    pub const MEDIKIT: i32 = 32;
    /// `MoneyInfo` (`0x534EE0`) — деньги.
    pub const MONEY: i32 = kind::MONEY;
    /// `KeyInfo` (`0x534D60: push 0x80`) — ключ.
    ///
    /// В переборе быстрого доступа НЕ участвует и в руки не берётся: ключ ищет отдельный
    /// автоматический проход `sub_566F50` (`sub_520630(боец, it, 8, 128)`, строки `gf_need_key` /
    /// `gf_key_used`). Порт этого прохода не имеет — см. `KNOWN_DIVERGENCES.md` `## F5`.
    pub const KEY: i32 = 128;
    /// `CameraInfo` (`0x534A40: push 0x100`) — камера.
    pub const CAMERA: i32 = 256;
    /// `ShieldInfo` (`0x535160: push 0x200`) — щит.
    pub const SHIELD: i32 = 512;
    /// `ScannerInfo` (`0x535070: push 0x400`) — сканер/прибор с выключателем.
    pub const SCANNER: i32 = 1024;

    /// «Любой класс» — маска `0x7FF`, с которой спрашивают активный предмет HUD-иконка
    /// (`sub_5736C0`: `0x5736CB push 0x7ff`), описание предмета и звук «достал предмет».
    pub const ANY: i32 = super::slots::TYPE_MASK_ALL;

    /// «Метательное» — `4|256|512`, маска `772` `ThingThrowManager` (`sub_5AE600`) и второй
    /// ступени `AttackCursorMgr` (`sub_571250`).
    pub const THROWN: i32 = GRENADE | CAMERA | SHIELD;

    /// Не класс: у предмета, которого в оригинале не существует, класса нет.
    ///
    /// Единственный такой вариант порта — [`super::Carried::Info`], запись энциклопедии: в
    /// оригинале это не `Thing` и `ThingInfo` у неё нет, поэтому ни одна маска её не пропускает
    /// (`type & mask` от нуля — всегда `0`).
    pub const NONE: i32 = 0;
}

/// One item a body carries, owning its identity instead of borrowing its record.
///
/// Mirrors [`ItemInstance`] variant for variant; where that holds `&'a XInfo`, this holds the
/// record's own `sys_name`.
/// Serde — предмет едет в сейве как имя записи + состояние
/// (обойма/заряд/количество), проект `2026-09-20-saves-design.md` §2.3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Carried {
    Key(String),
    Money(Option<i32>),
    Implant(String),
    Camera(String),
    Shield(String),
    Weapon {
        weapon: String,
        ammo: Option<String>,
        rounds: Option<i32>,
    },
    Ammo {
        ammo: String,
        count: Option<i32>,
    },
    Armor(String),
    Scanner(String),
    Grenade(String),
    /// `medikit(name, charge)` -- an equipment record plus how much of it is left.
    Medikit {
        equipment: String,
        charge: Option<i32>,
    },
    /// `info(category, key)` -- an encyclopedia record. No table in `Scripts/Logic/` backs the
    /// key, so it stays a pair of raw values here exactly as it does in [`ItemInstance`].
    Info {
        category: InfoCategory,
        key: String,
    },
}

impl Carried {
    /// Take an owning copy of a resolved item.
    #[must_use]
    pub fn from_instance(instance: &ItemInstance<'_>) -> Carried {
        match instance {
            ItemInstance::Key(name) => Carried::Key(name.clone()),
            ItemInstance::Money(amount) => Carried::Money(*amount),
            ItemInstance::Implant(info) => Carried::Implant(info.common.sys_name.clone()),
            ItemInstance::Camera(info) => Carried::Camera(info.common.sys_name.clone()),
            ItemInstance::Shield(info) => Carried::Shield(info.common.sys_name.clone()),
            ItemInstance::Weapon {
                weapon,
                ammo,
                rounds,
            } => Carried::Weapon {
                weapon: weapon.common.sys_name.clone(),
                ammo: ammo.map(|a| a.common.sys_name.clone()),
                rounds: *rounds,
            },
            ItemInstance::Ammo { ammo, count } => Carried::Ammo {
                ammo: ammo.common.sys_name.clone(),
                count: *count,
            },
            ItemInstance::Armor(info) => Carried::Armor(info.common.sys_name.clone()),
            ItemInstance::Scanner(info) => Carried::Scanner(info.common.sys_name.clone()),
            ItemInstance::Grenade(info) => Carried::Grenade(info.common.sys_name.clone()),
            ItemInstance::Medikit { equipment, charge } => Carried::Medikit {
                equipment: equipment.common.sys_name.clone(),
                charge: *charge,
            },
            ItemInstance::Info { category, key } => Carried::Info {
                category: *category,
                key: key.clone(),
            },
        }
    }

    /// Собрать предмет из одного `sys_name` и ТАБЛИЦЫ, в которой это имя нашлось — путь к
    /// [`Carried`] для случая, когда никакого `item_sets.txt`-скрипта не было.
    ///
    /// ⚠️ **Порт-онли отладочный шов, оригинала у него нет и не может быть.** Движок всегда
    /// приходит к предмету через вызов скрипта (`weapon(...)`, `grenade(...)`, `medikit(...)`),
    /// и этот вызов САМ называет вид — поэтому [`Carried::from_instance`] ничего не выводит, а
    /// просто копирует вариант. Здесь вызова нет: единственный вызывающий — отладочный флаг
    /// `-give` (`crate::level::scene::load_population`), у которого на руках только имя и
    /// [`ItemKind`] из [`super::hold::resolve`]. Так что вид выводится из таблицы, и это
    /// допущение порта, а не воспроизведение чего-либо.
    ///
    /// [`ItemKind::Equipment`] — единственная таблица, кроющая сразу пять вариантов
    /// ([`super::inventory`]'s own module doc: отдельных колонок под них в `equipment.txt` нет),
    /// и разделяется здесь колонкой `type`. На поставленных данных это соответствие
    /// один-в-один с вызовами `item_sets.txt` (измерено по всем 22 вызовам
    /// `implant`/`camera`/`shield`/`scanner`/`medikit`: `amplifier` → `implant(...)`, а
    /// `camera`/`shield`/`scaner`/`medic` → одноимённые вызовы), с одной известной
    /// неоднозначностью: два `medic`-ряда (`metabolism_accelerator`, `auto_medikit`) шипятся ещё
    /// и как `implant(...)` — их этот шов отдаёт аптечкой, что для отладочного флага безвредно.
    ///
    /// `None` — когда названная таблица имени не несёт, и для 28 `equipment.txt`-рядов с
    /// `type = -` (ключи, кейсы, блокнот, квестовый кристалл): ни одному варианту [`Carried`]
    /// они не соответствуют, и выдумывать им вид этот шов не станет.
    ///
    /// ⚠️ Оружие выдаётся ПУСТЫМ: `ammo`/`rounds` остаются `None`. `weapons.txt` не называет
    /// боеприпас вовсе — патрон подбирается по `caliber` (см. [`super::items::WeaponInfo`]), и
    /// такой подбор был бы отдельным допущением. Флаг даёт ствол, а не заряженный ствол.
    #[must_use]
    pub fn from_kind(sys_name: &str, kind: ItemKind, tables: &ItemTables) -> Option<Carried> {
        match kind {
            ItemKind::Weapon => tables
                .weapons
                .contains_key(sys_name)
                .then(|| Carried::Weapon {
                    weapon: sys_name.to_owned(),
                    ammo: None,
                    rounds: None,
                }),
            ItemKind::Grenade => tables
                .grenades
                .contains_key(sys_name)
                .then(|| Carried::Grenade(sys_name.to_owned())),
            ItemKind::Armor => tables
                .armors
                .contains_key(sys_name)
                .then(|| Carried::Armor(sys_name.to_owned())),
            ItemKind::Ammo => tables
                .ammunition
                .contains_key(sys_name)
                .then(|| Carried::Ammo {
                    ammo: sys_name.to_owned(),
                    count: None,
                }),
            ItemKind::Equipment => {
                let record = tables.equipment.get(sys_name)?;
                let name = || sys_name.to_owned();
                match record.equipment_type.as_str() {
                    super::implants::AMPLIFIER => Some(Carried::Implant(name())),
                    "camera" => Some(Carried::Camera(name())),
                    "shield" => Some(Carried::Shield(name())),
                    "scaner" => Some(Carried::Scanner(name())),
                    "medic" => Some(Carried::Medikit {
                        equipment: name(),
                        charge: record.charge,
                    }),
                    _ => None,
                }
            }
        }
    }

    /// The `sys_name` this item is known by, or `None` for the two variants no table backs
    /// ([`Carried::Key`] carries a name that is NOT a table key, and [`Carried::Money`] has none).
    #[must_use]
    pub fn sys_name(&self) -> Option<&str> {
        match self {
            Carried::Key(_) | Carried::Money(_) | Carried::Info { .. } => None,
            Carried::Implant(s)
            | Carried::Camera(s)
            | Carried::Shield(s)
            | Carried::Armor(s)
            | Carried::Scanner(s)
            | Carried::Grenade(s) => Some(s.as_str()),
            Carried::Weapon { weapon, .. } => Some(weapon.as_str()),
            Carried::Ammo { ammo, .. } => Some(ammo.as_str()),
            Carried::Medikit { equipment, .. } => Some(equipment.as_str()),
        }
    }

    /// The weapon record this item names, looked back up in `tables`. `None` for anything that is
    /// not a weapon, and for a name the weapons table does not carry.
    #[must_use]
    pub fn weapon<'a>(&self, tables: &'a ItemTables) -> Option<&'a WeaponInfo> {
        match self {
            Carried::Weapon { weapon, .. } => tables.weapons.get(weapon.as_str()),
            _ => None,
        }
    }

    /// The ammunition record loaded into this weapon, or named by this ammo item.
    #[must_use]
    pub fn ammo<'a>(&self, tables: &'a ItemTables) -> Option<&'a AmmoInfo> {
        match self {
            Carried::Weapon {
                ammo: Some(name), ..
            } => tables.ammunition.get(name.as_str()),
            Carried::Ammo { ammo, .. } => tables.ammunition.get(ammo.as_str()),
            _ => None,
        }
    }

    /// The armour record this item names.
    #[must_use]
    pub fn armor<'a>(&self, tables: &'a ItemTables) -> Option<&'a ArmorInfo> {
        match self {
            Carried::Armor(name) => tables.armors.get(name.as_str()),
            _ => None,
        }
    }

    /// The grenade record this item names.
    #[must_use]
    pub fn grenade<'a>(&self, tables: &'a ItemTables) -> Option<&'a GrenadeInfo> {
        match self {
            Carried::Grenade(name) => tables.grenades.get(name.as_str()),
            _ => None,
        }
    }

    /// The equipment record this item names -- implants, cameras, shields and scanners all live in
    /// the same table.
    #[must_use]
    pub fn equipment<'a>(&self, tables: &'a ItemTables) -> Option<&'a EquipmentInfo> {
        match self {
            Carried::Implant(name)
            | Carried::Camera(name)
            | Carried::Shield(name)
            | Carried::Scanner(name)
            | Carried::Medikit {
                equipment: name, ..
            } => tables.equipment.get(name.as_str()),
            _ => None,
        }
    }

    /// Таблица, из которой этот предмет пришёл, — обратная сторона [`Carried::from_kind`].
    ///
    /// Вид берётся из ВАРИАНТА, а не из имени: `ItemTables::kind_of` угадывает по порядку таблиц и
    /// на `fiery_grenade` отвечает `Ammo` (см. [`super::hold::resolve`]), а вариант знает точно,
    /// потому что его поставил вызов скрипта `item_sets.txt`. Нужно всякому, кто хочет от
    /// предмета `hold_model`/`hold_type`: [`super::hold::resolve_as`] требует таблицу и ничего не
    /// угадывает.
    ///
    /// `None` — для двух вариантов, за которыми таблицы нет вовсе ([`Carried::Money`],
    /// [`Carried::Info`]) и для [`Carried::Key`], чьё имя ключом таблицы не является
    /// ([`Carried::sys_name`] на нём тоже `None`).
    #[must_use]
    pub const fn table(&self) -> Option<ItemKind> {
        match self {
            Carried::Weapon { .. } => Some(ItemKind::Weapon),
            Carried::Grenade(_) => Some(ItemKind::Grenade),
            Carried::Armor(_) => Some(ItemKind::Armor),
            Carried::Ammo { .. } => Some(ItemKind::Ammo),
            // Пять вариантов на одну таблицу — колонок под них в `equipment.txt` нет
            // ([`super::inventory`]'s own module doc).
            Carried::Implant(_)
            | Carried::Camera(_)
            | Carried::Shield(_)
            | Carried::Scanner(_)
            | Carried::Medikit { .. } => Some(ItemKind::Equipment),
            Carried::Key(_) | Carried::Money(_) | Carried::Info { .. } => None,
        }
    }

    /// Класс этого предмета — то, что вернул бы `sub_4FB390` для его `ThingInfo`.
    ///
    /// Соответствие «вариант [`Carried`] → бит» прямое, потому что варианты порта и подклассы
    /// `*Info` оригинала — один и тот же список: одиннадцать классов [`class`] против
    /// одиннадцати вариантов плюс двенадцатый, [`Carried::Info`], которого в оригинале нет
    /// ([`class::NONE`]).
    #[must_use]
    pub const fn class_bit(&self) -> i32 {
        match self {
            Carried::Weapon { .. } => class::WEAPON,
            Carried::Ammo { .. } => class::AMMO,
            Carried::Grenade(_) => class::GRENADE,
            Carried::Implant(_) => class::IMPLANT,
            Carried::Armor(_) => class::ARMOR,
            Carried::Medikit { .. } => class::MEDIKIT,
            Carried::Money(_) => class::MONEY,
            Carried::Key(_) => class::KEY,
            Carried::Camera(_) => class::CAMERA,
            Carried::Shield(_) => class::SHIELD,
            Carried::Scanner(_) => class::SCANNER,
            Carried::Info { .. } => class::NONE,
        }
    }

    /// ≙ `sub_516A10`'s own last two instructions: `test [ebp+8], eax` / `je` — проходит ли класс
    /// этого предмета через маску.
    ///
    /// Ноль (`Carried::Info`) не проходит ни через одну маску, включая [`class::ANY`], — так же,
    /// как в оригинале не прошёл бы предмет с нулевым `+0x14`.
    #[must_use]
    pub const fn matches_class(&self, mask: i32) -> bool {
        self.class_bit() & mask != 0
    }
}

/// ≙ `sub_52D0E0(вещь, 3)` — «эту вещь можно ДЕРЖАТЬ В РУКАХ», предикат, который решает, что
/// участвует в переборе быстрого доступа.
///
/// Белый список группы 3 — шесть сравнений подряд по `0x52D12D` [ДИЗ]:
/// `{1 оружие, 4 граната, 32 аптечка, 256 камера, 512 щит, 1024 сканер}`; деньги (`64`) отсекаются
/// ещё до таблицы переходов, для любой группы. ⇒ **патроны, импланты, броня, деньги и ключи в
/// перебор быстрого доступа не попадают**, и это, а не маска, отвечает на жалобу владельца:
/// сама маска шага курсора равна `2047` и пропускает всё (`docs/audit/recon-fast-access-mask.md`
/// §3).
///
/// Предикат не переписан здесь заново, а взят у [`slots::group_accepts_kind`] — того же
/// `sub_52D0E0`, разобранного блоком слотов M8. Аргумент `helmet` для группы 3 не читается.
#[must_use]
pub fn fits_in_hands(item: &Carried) -> bool {
    slots::group_accepts_kind(item.class_bit(), Group::Hands.code(), false)
}

/// Take an owning copy of a whole resolved loadout's inventory, slot for slot.
///
/// Slot positions are preserved exactly: a body's weapon stays in the slot `equip` put it in.
///
/// ⛔ **Правка 2026-08-12: без [`Inventory::grow_to`] эта функция теряла ВЕСЬ рюкзак.**
/// [`Inventory::new`] отдаёт ровно [`super::death::FIXED_SLOTS`] = 22 слота, а рюкзак начинается
/// с 22-го и растёт [`Inventory::insert`]'ом; [`Inventory::place`] за пределами вектора честно
/// возвращает предмет обратно, и этот возврат здесь игнорировался. Дефект был невидим, пока
/// содержимое рюкзака негде было показать: до M8/B3-1 ни один экран его не рисовал. Поймано
/// приёмкой на шипнутом бойце `player` песочницы (`tests/logic_slot_view.rs`), у которого колонка
/// `backpack` разворачивается в три пачки патронов.
#[must_use]
pub fn carry(loadout: &Loadout<'_>) -> Inventory<Carried> {
    let mut result = Inventory::new();
    result.grow_to(loadout.inventory.slot_count());
    for i in 0..loadout.inventory.slot_count() {
        if let Some(item) = loadout.inventory.slot(i) {
            result.place(i, Carried::from_instance(item));
        }
    }
    result
}

/// The weapon a body is holding: the first item in [`Group::Hands`] that names a weapon record.
///
/// `None` when the hands are empty, hold something that is not a weapon, or hold a weapon whose
/// name the table no longer carries.
///
/// ⛔ **This is not the gun the trigger fires** — that is the ACTIVE item, resolved by
/// [`crate::level::scene::GameScene::body_weapon`] with the weapon class mask. The two agree only
/// while the quick-access flag is down. Nothing on the combat path may ask this function.
#[must_use]
pub fn weapon_in_hands<'a>(
    inventory: &Inventory<Carried>,
    tables: &'a ItemTables,
) -> Option<&'a WeaponInfo> {
    weapon_in_hands_with_ammo(inventory, tables).map(|(weapon, _ammo)| weapon)
}

/// The weapon a body is holding AND the cartridge loaded into it.
///
/// Both halves are needed to fire: the base damage slot of a shot is
/// `weapon.basic_damage + ammo.basic_damage` and takes its TYPE from the cartridge
/// ([`super::damage::shot_slots`]), so a caller that resolves only the weapon deals no base damage
/// at all.
///
/// The ammunition is `None` when the weapon carries no cartridge name, or carries one
/// `ammunition.txt` no longer has a row for -- the same "the table is the truth" rule the rest of
/// this module follows.
#[must_use]
pub fn weapon_in_hands_with_ammo<'a>(
    inventory: &Inventory<Carried>,
    tables: &'a ItemTables,
) -> Option<(&'a WeaponInfo, Option<&'a AmmoInfo>)> {
    for (_slot, item) in inventory.iter_group(Group::Hands) {
        if let Some(weapon) = item.weapon(tables) {
            return Some((weapon, item.ammo(tables)));
        }
    }
    None
}

/// The SLOT the weapon a body fires with sits in, and how many rounds are loaded into it.
///
/// The slot is what a caller needs to write the magazine back down ([`spend_rounds`]);
/// [`weapon_in_hands_with_ammo`] hands over the records instead, and a borrow of the tables cannot
/// be held across the mutation. Same rule for which item counts: the first [`Group::Hands`] slot
/// whose name the weapons table still carries.
///
/// ⛔ Same warning as [`weapon_in_hands`]: the firing paths resolve the ACTIVE item's slot
/// instead ([`crate::level::scene::GameScene::body_weapon`]), and this stayed behind as the "what
/// is physically in the hands" question the tests and the AI's own hand checks ask.
#[must_use]
pub fn armed_slot(
    inventory: &Inventory<Carried>,
    tables: &ItemTables,
) -> Option<(usize, Option<i32>)> {
    for (slot, item) in inventory.iter_group(Group::Hands) {
        if item.weapon(tables).is_some() {
            let rounds = match item {
                Carried::Weapon { rounds, .. } => *rounds,
                _ => None,
            };
            return Some((slot, rounds));
        }
    }
    None
}

/// `ShootManagerDetails::AmmoDec` (`sub_5BA990`): set the magazine's count to `current - count`.
///
/// The floor is the ORIGINAL's, not a guard added here -- the setter `sub_51FA60` is
/// `v5 = 0; if (a2 > 0) v5 = a2; *(this + 17) = v5;`, so a debit larger than the magazine leaves
/// zero rather than a negative count. Returns what is left, or `None` for a slot that holds no
/// weapon or a weapon this port tracks no magazine for ([`super::shot::rounds_per_pull`]'s own doc
/// on that distinction) -- neither is written.
pub fn spend_rounds(inventory: &mut Inventory<Carried>, slot: usize, count: i32) -> Option<i32> {
    let item = inventory.slot_mut(slot)?;
    let Carried::Weapon { rounds, .. } = item else {
        return None;
    };
    let loaded = (*rounds)?;
    let left = (loaded - count).max(0);
    *rounds = Some(left);
    Some(left)
}

/// Load a magazine outright, rather than debiting one ([`spend_rounds`]) or reloading by the
/// original's own rule ([`reload`]).
///
/// This SETS a count with no rule at all, which is what a test or a save-file reconstruction needs
/// and what nothing in the game does: the original's own loader is `sub_568A90`, reproduced by
/// [`reload`]. Returns `false` for a slot holding anything but a weapon.
pub fn set_rounds(inventory: &mut Inventory<Carried>, slot: usize, count: i32) -> bool {
    match inventory.slot_mut(slot) {
        Some(Carried::Weapon { rounds, .. }) => {
            *rounds = Some(count.max(0));
            true
        }
        _ => false,
    }
}

/// What one press of the reload action moved -- [`reload`]'s report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reload {
    /// The hands slot whose weapon was loaded.
    pub weapon_slot: usize,
    /// The cartridge now in the magazine: the one that was already there, or -- for a weapon that
    /// held none -- the first compatible stack's.
    pub ammo: String,
    /// The magazine's count before the pass. `0` for a weapon that held no magazine at all, which
    /// is a DIFFERENT state (see [`reload`]'s doc) that this report flattens deliberately: nothing
    /// downstream needs to tell them apart, and both mean "no rounds were in the gun".
    pub before: i32,
    /// The magazine's count after the pass.
    pub after: i32,
    /// `(inventory slot, rounds taken)` for every stack the pass drew from, in slot order. More
    /// than one entry is the original's loop doing the thing a "swap in one magazine" reload
    /// cannot: topping up out of several stacks in a single action.
    pub drawn_from: Vec<(usize, i32)>,
    /// Slots whose stack ran out and was removed from the inventory outright (`sub_51F670`).
    pub emptied: Vec<usize>,
}

/// Every ammunition stack in `inventory` this weapon can take, in slot order -- `sub_52D030`, the
/// filter both `sub_566AD0` and `sub_568A90` run their group-`8`/mask-`2` walk through.
///
/// **Доказано декомпилятором и дизассемблером.** `sub_52D030(a1, a2)` is
///
/// ```text
/// if (info(a1)[+0x14] == 2 && info(a2)[+0x14] == 1 && sub_537850(info(a1)) == sub_537860(info(a2)))
///     return true;
/// return sub_528780(a2, a1);          // the SAME body, with the two arguments swapped
/// ```
///
/// and `sub_528780` is that first test written out again, byte for byte. So the pair is checked in
/// both orders and the predicate is symmetric -- which is what the recon report left open as
/// "fallback `sub_528780` not resolved": it is not a second rule, it is the first one mirrored.
///
/// The two getters are `0x00537850: fld [ecx+0x80]` and `0x00537860: fld [ecx+0x94]` -- the
/// `caliber` float of an `ammunition.txt` record and of a `weapons.txt` record respectively (the
/// offsets are the two parsers', pinned in [`super::items::AmmoInfo::stack_cap`]'s and
/// [`super::items::WeaponInfo::magazine_capacity`]'s docs). ⇒ **compatibility is caliber equality,
/// and nothing else** -- no ammunition "type" beyond the number, no per-weapon whitelist.
///
/// The comparison is an exact float compare because the original's is (`fld`/`fcompp` on the two
/// column values, no epsilon); both sides are parsed from the same one-decimal spellings
/// (`0.4`, `1.1`, `2.0`, ...), so the shipped tables match exactly.
fn compatible_stacks<'a>(
    inventory: &'a Inventory<Carried>,
    tables: &'a ItemTables,
    caliber: f32,
) -> impl Iterator<Item = (usize, &'a str, Option<i32>, &'a AmmoInfo)> {
    inventory
        .iter_group(Group::Everything)
        .filter_map(move |(slot, item)| match item {
            Carried::Ammo { ammo, count } => {
                let record = tables.ammunition.get(ammo.as_str())?;
                (record.caliber == caliber).then_some((slot, ammo.as_str(), *count, record))
            }
            _ => None,
        })
}

/// Чем именно `sub_566AD0` отказал слоту — каждая причина [`can_reload`] отдельным
/// вариантом, в его же порядке вопросов. Живёт ради сообщения: у оригинала отказ «E»
/// молчит (вопрос только гасит кнопку), порт называет причину в отладочном выводе
/// [`crate::level::scene::GameScene::reload_body`] — живой баг «трофейный ствол с чужим
/// пустым журналом: E молчит, и игрок не знает, что сначала нужна разрядка» сидел именно
/// в безымянном `false`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadBlocker {
    /// Вопрос 1 не пройден: слот пуст, держит не ствол, либо строки ствола нет в таблице.
    NotAWeapon,
    /// Вопрос 2: журнал полон — счётчик дошёл до ёмкости.
    MagazineFull,
    /// Вопрос 3 при ЧУЖОМ журнале: стопки нужного калибра есть, но журнал держит другой
    /// патрон, а `reload` чужой журналы не меняет. `loaded` — что лежит в журнале.
    /// Подсказка игроку: сначала разрядить (кнопка «Разрядить»), потом заряжать.
    ForeignMagazine { loaded: String },
    /// Вопрос 3 при пустом вопросе 3: ни одной стопки нужного калибра в инвентаре нет.
    NoStackOfCaliber,
    /// Порт-решение (см. [`can_reload`]'s last paragraph): журнал без счётчика.
    UntrackedMagazine,
}

/// `GameFormDetail::ReloadButtonSelector`'s ENABLE predicate, `sub_566AD0`, с названной
/// причиной отказа: `None` — перезарядка возможна, `Some(blocker)` — вот что её держит.
/// [`can_reload`] — обёртка над ней; порядок вопросов описан там же.
#[must_use]
pub fn reload_blocker(
    inventory: &Inventory<Carried>,
    tables: &ItemTables,
    slot: usize,
) -> Option<ReloadBlocker> {
    let Some(Carried::Weapon {
        weapon,
        ammo,
        rounds,
    }) = inventory.slot(slot)
    else {
        return Some(ReloadBlocker::NotAWeapon);
    };
    let Some(record) = tables.weapons.get(weapon.as_str()) else {
        return Some(ReloadBlocker::NotAWeapon);
    };
    let loaded = match ammo {
        Some(name) => {
            let Some(count) = *rounds else {
                return Some(ReloadBlocker::UntrackedMagazine); // port decision, see can_reload
            };
            if count >= record.magazine_capacity() {
                return Some(ReloadBlocker::MagazineFull);
            }
            Some(name.as_str())
        }
        None => None,
    };
    // Вопрос 3, с различением «чужой журнал» от «нечем»: стопка нужного КАЛИБРА есть,
    // но имени журнала не совпадает — это ForeignMagazine; калибра нет вовсе —
    // NoStackOfCaliber. У безжурнального ствола любая стопка калибра годится, поэтому
    // ForeignMagazine туда дойти не может.
    let mut any_of_caliber = false;
    for (_slot, name, _count, _record) in compatible_stacks(inventory, tables, record.caliber) {
        if loaded.is_none_or(|loaded| loaded == name) {
            return None;
        }
        any_of_caliber = true;
    }
    if any_of_caliber {
        Some(ReloadBlocker::ForeignMagazine {
            loaded: loaded.unwrap_or_default().to_owned(),
        })
    } else {
        Some(ReloadBlocker::NoStackOfCaliber)
    }
}

/// `GameFormDetail::ReloadButtonSelector`'s ENABLE predicate, `sub_566AD0`: may this body reload
/// right now? Обёртка над [`reload_blocker`], который называет причину отказа.
///
/// **Доказано декомпилятором**, in the order the original asks:
///
/// 1. `sub_516A10(storage, 1)` -- the ACTIVE item, if it is a weapon. Nothing held, `false`.
/// 2. If the weapon HAS a magazine and its count has reached
///    [`super::items::WeaponInfo::magazine_capacity`], `false`. Note it is the magazine's existence
///    that is tested, not its count: an emptied magazine still exists (`ShootManagerDetails::AmmoDec`
///    sets the count to zero through `sub_51FA60` and destroys nothing), so a gun fired dry takes
///    this branch with `0 >= capacity` false and goes on.
/// 3. Walk group `8` with type mask `2` -- every ammunition item, slot 1 to the end
///    ([`Group::Everything`]) -- through [`compatible_stacks`]. The first compatible stack answers
///    `true` **if the weapon holds no magazine**; otherwise it answers `true` only when its
///    `sys_name` equals the loaded cartridge's (the original compares the two strings, `sub_537F80`
///    = `lea eax,[ecx+8]`, by length and then `char_traits::compare` -- not by pointer, so two
///    separately-created stacks of the same cartridge do match).
/// 4. Nothing matched: `false`.
///
/// ⚠️ **Port decision, no fact behind it:** a weapon whose magazine this port tracks NO count for
/// (`rounds == None` beside `ammo == Some`, the two-argument `weapon(name, ammo)` spelling of an
/// item script) is refused here and by [`reload`]. The original always has a number; this port can
/// have none, and step 2 cannot be asked without one. Refusing is the only answer that invents
/// nothing -- treating the unknown as `0` would top up a magazine that may be full, and treating it
/// as `capacity` would refuse one that may be empty. No shipped `item_sets.txt` row spells a weapon
/// that way (89 of the 92 weapon calls give all three arguments, the rest give only the name).
///
/// The weapon is named by SLOT instead of being looked for in the hands. Step 1 of
/// the original is `sub_516A10(storage, 1)` — the ACTIVE item filtered by the weapon class, which
/// is the hands only while the quick-access flag is down
/// ([`crate::level::scene::GameScene::active_item_slot`]). A slot holding anything but a weapon, or
/// a weapon whose row the table no longer carries, answers `false` exactly as empty hands did.
#[must_use]
pub fn can_reload(inventory: &Inventory<Carried>, tables: &ItemTables, slot: usize) -> bool {
    reload_blocker(inventory, tables, slot).is_none()
}

/// The reload ACTION, `sub_568A90` -- move rounds out of the inventory and into the weapon.
///
/// This is the ammunition half only. The move-point half of the same function
/// ([`reload_affordable`], and the unconditional debit that follows it) is left to the caller,
/// which is where a body's point balance lives in this port.
///
/// # What one press moves -- not "a magazine", and not "one stack"
///
/// **Доказано декомпилятором** (`sub_568A90`, walked statement by statement). It loops over the
/// same group-`8`/mask-`2` walk [`can_reload`] previews, and for each compatible stack:
///
/// * **the weapon already holds a magazine of the SAME cartridge** (the `sys_name` compare, again
///   by string): `new = min(capacity, loaded + stack)`, the difference is taken out of the stack,
///   and a stack that hits zero is removed from the inventory (`sub_51F670`, then a virtual
///   `(this)(1)` -- a destroy) while a partly-drained one stays with what is left;
/// * **the weapon holds a magazine of a DIFFERENT cartridge**: the stack is skipped entirely. The
///   original does not swap magazines here; it goes on to the next stack;
/// * **the weapon holds NO magazine**: a stack larger than the capacity is SPLIT -- the factory
///   (`sub_537C20()[+32]`) makes a fresh item of the same cartridge holding exactly `capacity`, that
///   becomes the magazine, and the original stack keeps the rest; a stack at or below the capacity
///   is moved into the weapon WHOLE and leaves the inventory.
///
/// After each stack the loop stops if the magazine has reached the capacity, and otherwise goes on
/// to the next one. ⇒ **one press can drain several stacks**, and it fills to the capacity rather
/// than to "one magazine's worth". That is the hypothesis this module's test rejects explicitly.
///
/// Every count written goes through `sub_544DC0`, which clamps to
/// [`super::items::AmmoInfo::stack_cap`]; that clamp is reproduced and, on the shipped tables,
/// never binds (see its own doc).
///
/// # What is deliberately NOT modelled
///
/// * **The magazine is a pair of values here, not an object.** The original moves an item BETWEEN
///   the inventory and the weapon's slot, so a cartridge swapped out could in principle come back
///   as an inventory stack; this port stores `(name, count)` on the weapon
///   ([`Carried::Weapon`]), so the "different cartridge" branch can only skip, which is exactly
///   what the original does inside this function anyway.
/// * **A stack whose count this port does not track (`count == None`) is skipped**, on the same
///   ground [`can_reload`]'s last paragraph gives. No shipped `ammo(...)` call omits its count
///   (107 of 107 give both arguments).
///
/// Returns `None` when nothing moved: `weapon_slot` holds no weapon, holds a weapon whose row the
/// table no longer carries, holds an untracked magazine, or nothing compatible is there to draw
/// from.
///
/// `weapon_slot` is the ACTIVE item's slot ([`can_reload`]'s own note), not a hands
/// scan.
pub fn reload(
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    weapon_slot: usize,
) -> Option<Reload> {
    let (weapon_name, mut magazine) = match inventory.slot(weapon_slot)? {
        Carried::Weapon {
            weapon,
            ammo,
            rounds,
        } => (weapon.clone(), ammo.clone().zip(*rounds)),
        _ => return None,
    };
    // `Some(name)` with no count is the untracked magazine `can_reload` refuses; `zip` above turned
    // it into `None`, which would have been read as "no magazine at all" and would have moved a
    // whole stack into a gun that may already be loaded.
    if magazine.is_none() {
        if let Some(Carried::Weapon { ammo: Some(_), .. }) = inventory.slot(weapon_slot) {
            return None;
        }
    }
    let record = tables.weapons.get(weapon_name.as_str())?;
    let capacity = record.magazine_capacity();
    let before = magazine.as_ref().map_or(0, |(_name, count)| *count);
    // The walk is fixed BEFORE the first write, which is safe only because a removed item leaves
    // its slot empty rather than shifting the ones after it (`Inventory::take`) -- the original's
    // own iterator is likewise advanced past the current element before that element is touched
    // (`sub_513B40` runs before the deref of the saved iterator).
    let candidates: Vec<(usize, i32)> = compatible_stacks(inventory, tables, record.caliber)
        .filter_map(|(slot, _name, count, ammo)| count.map(|_| (slot, ammo.stack_cap())))
        .collect();

    let mut drawn_from: Vec<(usize, i32)> = Vec::new();
    let mut emptied: Vec<usize> = Vec::new();
    for (slot, stack_cap) in candidates {
        let Some(Carried::Ammo {
            ammo: name,
            count: Some(stack),
        }) = inventory.slot(slot)
        else {
            continue;
        };
        let (name, stack) = (name.clone(), *stack);
        match &magazine {
            Some((loaded, count)) => {
                if *loaded != name {
                    continue; // a different cartridge: skipped, never swapped
                }
                let current = *count;
                let after = capacity.min(current + stack).min(stack_cap);
                let moved = after - current;
                magazine = Some((name, after));
                let left = (stack - moved).min(stack_cap);
                if left == 0 {
                    inventory.take(slot);
                    emptied.push(slot);
                } else if let Some(Carried::Ammo { count, .. }) = inventory.slot_mut(slot) {
                    *count = Some(left);
                }
                drawn_from.push((slot, moved));
            }
            None => {
                if stack > capacity {
                    magazine = Some((name, capacity));
                    if let Some(Carried::Ammo { count, .. }) = inventory.slot_mut(slot) {
                        *count = Some(stack - capacity);
                    }
                    drawn_from.push((slot, capacity));
                } else {
                    magazine = Some((name, stack));
                    inventory.take(slot);
                    emptied.push(slot);
                    drawn_from.push((slot, stack));
                }
            }
        }
        // The original's own stop, at the bottom of its loop: a magazine that exists and has
        // reached the capacity ends the pass; anything short of it goes on to the next stack.
        if let Some((_name, count)) = &magazine {
            if *count != 0 && *count >= capacity {
                break;
            }
        }
    }

    // "Nothing moved" is reported as `None` rather than as an empty success. The original has no
    // such answer -- `sub_568A90` runs its loop, writes the same numbers back and returns -- but it
    // is only ever entered behind `sub_566AD0`, which has already ruled out the one case that
    // produces a zero move (a magazine at the capacity). A caller that skips the predicate gets a
    // report it can act on instead of a success that changed nothing.
    if drawn_from.iter().all(|(_slot, moved)| *moved == 0) {
        return None;
    }
    let (ammo, after) = magazine?;
    if let Some(Carried::Weapon {
        ammo: loaded,
        rounds,
        ..
    }) = inventory.slot_mut(weapon_slot)
    {
        *loaded = Some(ammo.clone());
        *rounds = Some(after);
    }
    Some(Reload {
        weapon_slot,
        ammo,
        before,
        after,
        drawn_from,
        emptied,
    })
}

/// `sub_568A90`'s move-point gate, on its own so the caller that owns a body's balance can ask it.
///
/// **Доказано дизассемблером и декомпилятором.** The function opens with
///
/// ```text
/// v53 = sub_5C3800();                      // "no enemy is visible" -- see GameScene::combat_mode
/// v4  = sub_5B23E0(sub_516680(v1));        // the unit's current move points
/// v6  = sub_537F50(sub_5164E0(v2));        // the weapon's price
/// if (v4 < v6 && v53 == 0) { ... "aui_no_movepnts" ...; return; }
/// sub_518DF0(sub_516680(v1), -v6);         // and the debit runs unconditionally
/// ```
///
/// so the refusal needs BOTH terms: short of points AND in combat. Out of combat the check is
/// skipped and the reload happens whatever the balance is -- **but the debit below it still runs**,
/// which is why a caller must subtract the price on every success, not only on the paths that
/// checked it. `str_res.txt` spells the message `aui_no_movepnts` as «Не хватает ходов!».
///
/// The price is `WeaponInfo+0xF4` (`0x00537F50: mov eax,[ecx+0xF4]; ret`), which the parser
/// `sub_5401D0` fills from `weapons.txt`'s `mp2reload` column, and the tooltip `sub_53AFE0` prints
/// under the key `tp_mp2reload` = «О.Х. на перезарядку:». That is
/// [`super::items::WeaponInfo::mp_to_reload`].
///
/// ⚠️ The reading of `sub_5C3800` as "no enemy is visible" is inherited from the M5 finish
/// (`docs/history/2026-08-05-m5-finish.md`) and was NOT re-disassembled for this call site; it is
/// the same flag `GameScene::combat_mode` already carries, and `in_combat` here is its sense
/// (`true` = in combat = `sub_5C3800() == 0` = the check bites).
#[must_use]
pub const fn reload_affordable(current_mp: i32, mp_to_reload: i32, in_combat: bool) -> bool {
    !(current_mp < mp_to_reload && in_combat)
}

/// «Есть ли граната в РУКАХ этого бойца» — слот `3` и ничего больше.
///
/// ⛔ **Порт ничьей функции оригинала здесь больше нет, и citation'ов нет намеренно.** До
/// 2026-08-14 это был источник предмета для броска; теперь бросок идёт через активный предмет с
/// маской `772` (`GameScene::throw_item_slot_of`, оно же `ThingThrowManager`), и всё, что
/// осталось от этого предиката, — узкий вопрос про карман [`Group::Hands`], который задают гейт
/// `-give` и тесты броска. Рантайм его не зовёт; новый потребитель в боевом пути был бы
/// возвратом того самого расхождения (`oracle/KNOWN_DIVERGENCES.md`, `## F5`).
#[must_use]
pub fn grenade_slot(inventory: &Inventory<Carried>) -> Option<usize> {
    inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| matches!(item, Carried::Grenade(_)).then_some(slot))
}

/// The first medikit a body is carrying, as `(slot, charge)`, swept the way `sub_582180` sweeps a
/// storage: [`Group::Everything`], i.e. slot 1 to the end, in slot order.
///
/// ⚠️ **Which pocket the original reaches into is NOT recovered.** `sub_5B4490` (the always-on
/// implant path, [`super::treatment`]'s own module doc) pulls its item out of a named slot with a
/// type mask; nothing traced says how the interface's own medikit button chooses one. Sweeping
/// every pocket in slot order is this port's choice, and it is the only sweep order the original
/// uses anywhere in this module's evidence.
#[must_use]
pub fn medikit_slot(inventory: &Inventory<Carried>) -> Option<(usize, Option<i32>)> {
    inventory
        .iter_group(Group::Everything)
        .find_map(|(slot, item)| match item {
            Carried::Medikit { charge, .. } => Some((slot, *charge)),
            _ => None,
        })
}

/// Аудит §2.4:
/// `sub_516A10(info, 32)` — АКТИВНЫЙ предмет по маске 32, как `(slot, заряд)`.
///
/// Ветка быстрого доступа (`+72 == 1`, курсор `UsualFastAccessStrategy`) у порта не
/// моделируется ни для кого: сторона ИИ в неё не попадает по построению (флаг ставит только
/// игрок), а курсора быстрого доступа у порта нет — выдумывать его контроллер не нужно,
/// откат «курсор пуст -> слот рук» и ветка «не игрок -> слот рук» совпадают. Поэтому активный
/// предмет здесь — всегда слот РУК, и аптечка в кармане/рюкзаке активной НЕ является
/// (приёмка аудита: «активна не аптечка, хотя она лежит в рюкзаке — отказ»).
#[must_use]
pub fn active_medikit_slot(inventory: &Inventory<Carried>) -> Option<(usize, Option<i32>)> {
    inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| match item {
            Carried::Medikit { charge, .. } => Some((slot, *charge)),
            _ => None,
        })
}

/// ≙ `sub_516A10(info, 32)` — «в РУКЕ предмет класса 32», то есть аптечка.
///
/// Это НЕ то же самое, что [`medikit_slot`]: тот обходит весь инвентарь и отвечает на вопрос
/// «есть ли аптечка вообще» (кнопка лечения), а курсорная развилка
/// `10 Treatment : 7 Attack` (`0x5733ED`, безветочный `neg/sbb/and 3/add 7`) читает `info`
/// предмета, который уже выбран цепочкой `0x5733DE`, — то есть содержимое РУК.
///
/// ⛔ Правка 2026-08-13, дефект нашёл живой тест: здесь стоял `medikit_slot`, и боец с аптечкой
/// на колене отвечал «лечу» на `Ctrl`+клик, держа в руке пистолет.
///
/// ⚠️ Отображение «класс 32 == аптечка» — ДОПУЩЕНИЕ порта: бит 32 входит в четвёрку
/// недоказанных ([`super::slots`], раздел «Биты типа»). Правка чинит область поиска, не признак.
#[must_use]
pub fn holds_treatment_item(inventory: &Inventory<Carried>) -> bool {
    inventory
        .iter_group(Group::Hands)
        .any(|(_, item)| matches!(item, Carried::Medikit { .. }))
}

/// Write a medikit's remaining charge back after [`super::treatment::treat`] spent some of it.
///
/// Returns `false` for a slot that holds anything else, so a caller cannot silently turn another
/// item into a spent medikit.
pub fn set_medikit_charge(inventory: &mut Inventory<Carried>, slot: usize, charge: i32) -> bool {
    match inventory.slot_mut(slot) {
        Some(Carried::Medikit { charge: stored, .. }) => {
            *stored = Some(charge);
            true
        }
        _ => false,
    }
}
