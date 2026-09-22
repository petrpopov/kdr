//! M7.8: what a body actually CARRIES at runtime -- an owning mirror of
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

use serde::{Deserialize, Serialize};

use super::death::{Group, Inventory};
use super::inventory::ItemInstance;
use super::items::{
    AmmoInfo, ArmorInfo, EquipmentInfo, GrenadeInfo, ItemKind, ItemTables, WeaponInfo,
};
use super::loadout::Loadout;
use super::slots;
use super::things::InfoCategory;

/// ⭐ Класс предмета — `*(ThingInfo + 0x14)`, геттер `sub_4FB390` (`0x4FB390`:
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
/// ⭐ KDR-147 P9 волна 2: serde — предмет едет в сейве как имя записи + состояние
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

    /// ⭐ Класс этого предмета — то, что вернул бы `sub_4FB390` для его `ThingInfo`.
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

/// ⭐ ≙ `sub_52D0E0(вещь, 3)` — «эту вещь можно ДЕРЖАТЬ В РУКАХ», предикат, который решает, что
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
/// ⭐ 2026-08-14: the weapon is named by SLOT instead of being looked for in the hands. Step 1 of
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
/// ⭐ 2026-08-14: `weapon_slot` is the ACTIVE item's slot ([`can_reload`]'s own note), not a hands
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

/// KDR-147/D6, аудит §2.4 (`docs/audit/2026-09-12-ai-inventory-finish.md`):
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{DamageType, ItemCommon};

    /// The display `name` is deliberately DIFFERENT from `sys_name`: every test that checks which
    /// of the two ends up in a `Carried` would pass on an implementation that copied the wrong one
    /// if the helper made them equal.
    fn common(sys_name: &str) -> ItemCommon {
        ItemCommon {
            sys_name: sys_name.to_owned(),
            name: format!("display of {sys_name}"),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        }
    }

    fn weapon_info(sys_name: &str, basic_damage: i32) -> WeaponInfo {
        WeaponInfo {
            common: common(sys_name),
            weight: 0.0,
            min_rank: 0,
            hold_type: String::new(),
            strength: 0,
            wisdom: 0,
            caliber: 0.0,
            qty_in_aim_shot: 0,
            qty_in_auto_shot: 0,
            mp_to_shot: 0,
            mp_to_reload: 0,
            basic_damage,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range: 0,
            basic_quality: 0,
            basic_accuracy_percent: 0,
            shot_sound: String::new(),
            autoshot_sound: String::new(),
            ammo_load_sound: String::new(),
            hold_model: String::new(),
            flash_effect_name: String::new(),
            barrel: None,
            shell: None,
            max_scatter: 0,
        }
    }

    fn ammo_info(sys_name: &str) -> AmmoInfo {
        AmmoInfo {
            common: common(sys_name),
            caliber: 0.0,
            shells_effect: String::new(),
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range: 0,
            falloff_level: 0,
            damage_falloff: 0,
            basic_quality: 0,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    fn armor_info(sys_name: &str) -> ArmorInfo {
        ArmorInfo {
            common: common(sys_name),
            weight: 0.0,
            min_rank: 0,
            armor_type: String::new(),
            strength: 0,
            slots: 0,
            body: 0.0,
            legs: 0.0,
            hands: 0.0,
            head: 0.0,
            rear_amplify: 0.0,
            mp_to_activate: 0,
            suit: String::new(),
        }
    }

    fn equipment_info(sys_name: &str) -> EquipmentInfo {
        EquipmentInfo {
            common: common(sys_name),
            weight: 0.0,
            min_rank: 0,
            equipment_type: String::new(),
            hold_type: String::new(),
            wisdom: None,
            status: String::new(),
            mp_to_activate: None,
            basic_effect: None,
            charge: None,
            range: None,
            basic_effect_type: String::new(),
            hold_model: String::new(),
            effects_visuals: String::new(),
        }
    }

    fn grenade_info(sys_name: &str) -> GrenadeInfo {
        GrenadeInfo {
            common: common(sys_name),
            weight: 0.0,
            min_rank: 0,
            strength: 0,
            wisdom: 0,
            mp_to_activate: 0,
            range: 0,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            hold_model: String::new(),
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    #[test]
    fn all_ten_variants_map_to_their_own_carried_variant() {
        let weapon = weapon_info("ak74", 15);
        let ammo = ammo_info("nato_556");
        let armor = armor_info("kevlar_vest");
        let implant = equipment_info("neural_link");
        let cam = equipment_info("optical_cam");
        let shield = equipment_info("energy_shield");
        let scanner = equipment_info("bio_scanner");
        let grenade = grenade_info("frag_grenade");

        assert_eq!(
            Carried::from_instance(&ItemInstance::Key("old_key".to_owned())),
            Carried::Key("old_key".to_owned())
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Money(Some(500))),
            Carried::Money(Some(500))
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Implant(&implant)),
            Carried::Implant("neural_link".to_owned())
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Camera(&cam)),
            Carried::Camera("optical_cam".to_owned())
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Shield(&shield)),
            Carried::Shield("energy_shield".to_owned())
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Weapon {
                weapon: &weapon,
                ammo: Some(&ammo),
                rounds: Some(30),
            }),
            Carried::Weapon {
                weapon: "ak74".to_owned(),
                ammo: Some("nato_556".to_owned()),
                rounds: Some(30),
            }
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Ammo {
                ammo: &ammo,
                count: Some(60),
            }),
            Carried::Ammo {
                ammo: "nato_556".to_owned(),
                count: Some(60),
            }
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Armor(&armor)),
            Carried::Armor("kevlar_vest".to_owned())
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Scanner(&scanner)),
            Carried::Scanner("bio_scanner".to_owned())
        );
        assert_eq!(
            Carried::from_instance(&ItemInstance::Grenade(&grenade)),
            Carried::Grenade("frag_grenade".to_owned())
        );
    }

    #[test]
    fn sys_name_comes_from_sys_name_not_from_name() {
        let mut info = equipment_info("stealth_implant");
        info.common.name = "Stealth Implant Display".to_owned();
        let carried = Carried::from_instance(&ItemInstance::Implant(&info));
        assert_eq!(carried.sys_name(), Some("stealth_implant"));
        assert_ne!(
            carried.sys_name(),
            Some("Stealth Implant Display"),
            "must pick sys_name, not name"
        );
    }

    #[test]
    fn sys_name_is_none_for_key_and_money() {
        let key = Carried::Key("cell_key".to_owned());
        assert!(key.sys_name().is_none(), "Key has no table-backed name");
        let money = Carried::Money(Some(100));
        assert!(money.sys_name().is_none(), "Money has no table-backed name");
    }

    #[test]
    fn weapon_carries_loaded_ammo_and_rounds() {
        let carried = Carried::Weapon {
            weapon: "rifle".to_owned(),
            ammo: Some("ap_rounds".to_owned()),
            rounds: Some(7),
        };
        assert_eq!(carried.sys_name(), Some("rifle"));
        match &carried {
            Carried::Weapon { ammo, rounds, .. } => {
                assert_eq!(*ammo, Some("ap_rounds".to_owned()));
                assert_eq!(*rounds, Some(7));
            }
            _ => unreachable!(),
        }

        let empty = Carried::Weapon {
            weapon: "rifle".to_owned(),
            ammo: None,
            rounds: None,
        };
        match &empty {
            Carried::Weapon { ammo, rounds, .. } => {
                assert_eq!(*ammo, None);
                assert_eq!(*rounds, None);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn weapon_lookup_finds_record_in_table_and_returns_none_for_missing_name() {
        let mut tables = ItemTables::default();
        let w = weapon_info("du", 42);
        tables.weapons.insert("du".to_owned(), w);

        let carried = Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: None,
            rounds: None,
        };
        let found = carried.weapon(&tables);
        assert!(found.is_some());
        assert_eq!(found.unwrap().basic_damage, 42);

        let missing = Carried::Weapon {
            weapon: "no_such_gun".to_owned(),
            ammo: None,
            rounds: None,
        };
        assert!(missing.weapon(&tables).is_none());
    }

    #[test]
    fn weapon_lookup_rejects_non_weapon_variants_even_if_name_matches() {
        let mut tables = ItemTables::default();
        let w = weapon_info("shared_name", 10);
        tables.weapons.insert("shared_name".to_owned(), w);

        let armor = Carried::Armor("shared_name".to_owned());
        assert!(
            armor.weapon(&tables).is_none(),
            "Armor variant must not resolve through weapons table"
        );

        let grenade = Carried::Grenade("shared_name".to_owned());
        assert!(
            grenade.weapon(&tables).is_none(),
            "Grenade variant must not resolve through weapons table"
        );
    }

    #[test]
    fn ammo_lookup_works_for_weapon_with_ammo_and_for_ammo_item() {
        let mut tables = ItemTables::default();
        let a = ammo_info("small_battery");
        tables.ammunition.insert("small_battery".to_owned(), a);

        let weapon_with = Carried::Weapon {
            weapon: "pistol".to_owned(),
            ammo: Some("small_battery".to_owned()),
            rounds: Some(12),
        };
        assert!(weapon_with.ammo(&tables).is_some());

        let weapon_without = Carried::Weapon {
            weapon: "pistol".to_owned(),
            ammo: None,
            rounds: None,
        };
        assert!(weapon_without.ammo(&tables).is_none());

        let ammo_item = Carried::Ammo {
            ammo: "small_battery".to_owned(),
            count: Some(30),
        };
        assert!(ammo_item.ammo(&tables).is_some());
    }

    #[test]
    fn equipment_lookup_works_for_all_four_variants() {
        let mut tables = ItemTables::default();
        let eq = equipment_info("scope");
        tables.equipment.insert("scope".to_owned(), eq);

        assert!(Carried::Implant("scope".to_owned())
            .equipment(&tables)
            .is_some());
        assert!(Carried::Camera("scope".to_owned())
            .equipment(&tables)
            .is_some());
        assert!(Carried::Shield("scope".to_owned())
            .equipment(&tables)
            .is_some());
        assert!(Carried::Scanner("scope".to_owned())
            .equipment(&tables)
            .is_some());
        assert!(
            Carried::Weapon {
                weapon: "scope".to_owned(),
                ammo: None,
                rounds: None,
            }
            .equipment(&tables)
            .is_none(),
            "Weapon variant must not resolve through equipment table"
        );
    }

    #[test]
    fn carry_preserves_slot_indices_exactly() {
        let mut tables = ItemTables::default();
        let w = weapon_info("du", 0);
        let a = ammo_info("bullet");
        let arm = armor_info("vest");
        tables.weapons.insert("du".to_owned(), w);
        tables.ammunition.insert("bullet".to_owned(), a);
        tables.armors.insert("vest".to_owned(), arm);

        let mut inv = Inventory::new();
        let wi = ItemInstance::Weapon {
            weapon: tables.weapons.get("du").unwrap(),
            ammo: Some(tables.ammunition.get("bullet").unwrap()),
            rounds: Some(30),
        };
        let ai = ItemInstance::Ammo {
            ammo: tables.ammunition.get("bullet").unwrap(),
            count: Some(60),
        };
        let ar = ItemInstance::Armor(tables.armors.get("vest").unwrap());

        inv.place(3, wi);
        inv.place(9, ai);
        inv.place(20, ar);

        let loadout = Loadout {
            inventory: inv,
            unresolved: Vec::new(),
            unknown_names: Vec::new(),
            overflow: Vec::new(),
        };
        let carried = carry(&loadout);

        assert_eq!(carried.slot_count(), loadout.inventory.slot_count());
        assert_eq!(
            carried.slot(3),
            Some(&Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: Some("bullet".to_owned()),
                rounds: Some(30),
            })
        );
        assert_eq!(
            carried.slot(9),
            Some(&Carried::Ammo {
                ammo: "bullet".to_owned(),
                count: Some(60),
            })
        );
        assert_eq!(carried.slot(20), Some(&Carried::Armor("vest".to_owned())));
        assert!(carried.slot(0).is_none());
        assert!(carried.slot(4).is_none());
        assert!(carried.slot(19).is_none());
        assert!(carried.slot(21).is_none());
    }

    #[test]
    fn weapon_in_hands_takes_first_weapon_from_hands_group() {
        let mut tables = ItemTables::default();
        let hands_weapon = weapon_info("du", 42);
        let backpack_weapon = weapon_info("mag31", 99);
        tables.weapons.insert("du".to_owned(), hands_weapon);
        tables.weapons.insert("mag31".to_owned(), backpack_weapon);

        let mut inv = Inventory::new();
        inv.insert(
            Group::Hands,
            Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("hands not full");
        inv.insert(
            Group::Backpack,
            Carried::Weapon {
                weapon: "mag31".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("backpack not full");

        let result = weapon_in_hands(&inv, &tables);
        assert!(result.is_some());
        let w = result.unwrap();
        assert_eq!(w.basic_damage, 42);

        assert_ne!(w.basic_damage, 99, "must not return the backpack weapon");
    }

    #[test]
    fn weapon_in_hands_returns_none_for_empty_hands_non_weapon_and_unknown_name() {
        let tables = ItemTables::default();

        let empty_inv = Inventory::new();
        assert!(
            weapon_in_hands(&empty_inv, &tables).is_none(),
            "empty hands yield None"
        );

        let mut armor_inv = Inventory::new();
        armor_inv
            .insert(Group::Hands, Carried::Armor("vest".to_owned()))
            .expect("hands not full");
        assert!(
            weapon_in_hands(&armor_inv, &tables).is_none(),
            "non-weapon in hands yields None"
        );

        let mut unknown_inv = Inventory::new();
        unknown_inv
            .insert(
                Group::Hands,
                Carried::Weapon {
                    weapon: "no_such_gun".to_owned(),
                    ammo: None,
                    rounds: None,
                },
            )
            .expect("hands not full");
        assert!(
            weapon_in_hands(&unknown_inv, &tables).is_none(),
            "weapon name absent from table yields None"
        );
    }
    /// The two variants the first revision of this module did not carry at all -- it closed them
    /// with `unreachable!()`, which is a panic in live code on an item `equip` really does produce.
    #[test]
    fn a_medikit_and_an_info_record_are_carried_like_everything_else() {
        let kit = equipment_info("first_aid");
        let instance = ItemInstance::Medikit {
            equipment: &kit,
            charge: Some(3),
        };
        let carried = Carried::from_instance(&instance);
        assert_eq!(
            carried,
            Carried::Medikit {
                equipment: "first_aid".to_owned(),
                charge: Some(3),
            }
        );
        assert_eq!(carried.sys_name(), Some("first_aid"));

        // A medikit resolves through the SAME equipment table implants and scanners use.
        let mut tables = ItemTables::default();
        tables.equipment.insert("first_aid".to_owned(), kit);
        assert!(carried.equipment(&tables).is_some());
        assert!(carried.weapon(&tables).is_none());

        let info = ItemInstance::Info {
            category: InfoCategory::Human,
            key: "who_is_who".to_owned(),
        };
        let carried = Carried::from_instance(&info);
        assert_eq!(
            carried,
            Carried::Info {
                category: InfoCategory::Human,
                key: "who_is_who".to_owned(),
            }
        );
        // No table backs an encyclopedia key -- it has no `sys_name` at all.
        assert_eq!(carried.sys_name(), None);
    }

    /// ⭐ 2026-08-14: the reload names its weapon by SLOT, so the gun the quick-access cursor is
    /// on reloads even when it is in the BACKPACK — `sub_566AD0` opens with
    /// `sub_516A10(storage, 1)`, the active item, not with a scan of the hands.
    #[test]
    fn a_weapon_outside_the_hands_reloads_through_its_own_slot() {
        let tables = reload_tables();
        let mut inventory = Inventory::new();
        let gun_slot = inventory
            .insert(
                Group::Backpack,
                Carried::Weapon {
                    weapon: "du".to_owned(),
                    ammo: Some("standart_shell".to_owned()),
                    rounds: Some(2),
                },
            )
            .expect("the backpack grows");
        let box_slot = inventory
            .insert(
                Group::Backpack,
                Carried::Ammo {
                    ammo: "standart_shell".to_owned(),
                    count: Some(30),
                },
            )
            .expect("the backpack grows");
        assert_ne!(gun_slot, 3, "the fixture's gun is NOT in the hands");

        assert!(can_reload(&inventory, &tables, gun_slot));
        assert!(
            !can_reload(&inventory, &tables, 3),
            "and the empty hands are still refused -- the slot is the argument, not a hint"
        );
        let done = reload(&mut inventory, &tables, gun_slot).expect("a compatible box beside it");
        assert_eq!(done.weapon_slot, gun_slot);
        assert_eq!((done.before, done.after), (2, 5));
        assert_eq!(done.drawn_from, vec![(box_slot, 3)]);
        assert_eq!(reload(&mut inventory, &tables, 3), None, "nothing in hand");
    }

    /// ⭐ 2026-08-14: the eleven classes, each pinned to its EXACT value.
    ///
    /// Not "distinct" and not "a power of two": the numbers themselves, because a mask is a
    /// bitwise AND and a permuted table would still be one-to-one. The bits are the disassembled
    /// `push <imm>` of each `*Info` constructor (`docs/audit/recon-fast-access-mask.md` §2).
    #[test]
    fn every_carried_variant_reports_its_own_class_bit() {
        let cases: [(Carried, i32); 12] = [
            (
                Carried::Weapon {
                    weapon: "du".to_owned(),
                    ammo: None,
                    rounds: None,
                },
                1,
            ),
            (
                Carried::Ammo {
                    ammo: "standart_shell".to_owned(),
                    count: Some(1),
                },
                2,
            ),
            (Carried::Grenade("handy_grenade".to_owned()), 4),
            (Carried::Implant("link".to_owned()), 8),
            (Carried::Armor("base".to_owned()), 16),
            (
                Carried::Medikit {
                    equipment: "standart_medikit".to_owned(),
                    charge: None,
                },
                32,
            ),
            (Carried::Money(Some(10)), 64),
            (Carried::Key("old_key".to_owned()), 128),
            (Carried::Camera("handycam".to_owned()), 256),
            (Carried::Shield("standart_shield".to_owned()), 512),
            (Carried::Scanner("termoscanner".to_owned()), 1024),
            // The twelfth variant is the port's own: an encyclopedia record is not a `Thing` in the
            // original and has no `ThingInfo`, so it has no class and no mask can find it.
            (
                Carried::Info {
                    category: InfoCategory::Human,
                    key: "who".to_owned(),
                },
                0,
            ),
        ];
        let mut union = 0;
        for (item, bit) in &cases {
            assert_eq!(item.class_bit(), *bit, "{item:?}");
            assert!(item.matches_class(*bit) == (*bit != 0));
            assert!(
                item.matches_class(class::ANY) == (*bit != 0),
                "`2047` passes every real class and nothing else"
            );
            union |= *bit;
        }
        assert_eq!(union, class::ANY, "the eleven bits ARE 2047");
        assert_eq!(class::THROWN, 772, "4 | 256 | 512");

        // The two masks the shot path lives on, both ways round.
        let gun = &cases[0].0;
        let kit = &cases[5].0;
        assert!(gun.matches_class(class::WEAPON));
        assert!(!gun.matches_class(class::MEDIKIT));
        assert!(kit.matches_class(class::MEDIKIT));
        assert!(!kit.matches_class(class::WEAPON));
        // A grenade is thrown, a camera and a shield are thrown too -- and a scanner is not.
        assert!(cases[2].0.matches_class(class::THROWN));
        assert!(cases[8].0.matches_class(class::THROWN));
        assert!(cases[9].0.matches_class(class::THROWN));
        assert!(!cases[10].0.matches_class(class::THROWN));
    }

    /// ⭐ 2026-08-14 ≙ `sub_52D0E0` case 3: six classes fit in the hands and five do not.
    ///
    /// The five refusals are the whole point -- they are what keeps cartridges, keys, armour,
    /// implants and money out of the quick-access ring.
    #[test]
    fn only_six_classes_fit_in_the_hands() {
        let fits = [
            Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: None,
                rounds: None,
            },
            Carried::Grenade("handy_grenade".to_owned()),
            Carried::Medikit {
                equipment: "standart_medikit".to_owned(),
                charge: None,
            },
            Carried::Camera("handycam".to_owned()),
            Carried::Shield("standart_shield".to_owned()),
            Carried::Scanner("termoscanner".to_owned()),
        ];
        for item in &fits {
            assert!(
                fits_in_hands(item),
                "{item:?} is in the whitelist of group 3"
            );
        }
        let refused = [
            Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(1),
            },
            Carried::Implant("link".to_owned()),
            Carried::Armor("base".to_owned()),
            Carried::Money(Some(10)),
            Carried::Key("old_key".to_owned()),
            Carried::Info {
                category: InfoCategory::Human,
                key: "who".to_owned(),
            },
        ];
        for item in &refused {
            assert!(
                !fits_in_hands(item),
                "{item:?} must never be a stop of the quick-access ring"
            );
        }
        assert_eq!(fits.len(), 6, "the whitelist is exactly six long");
    }

    /// [`armed_slot`] must report the SLOT, not just "there is a weapon": the number is what
    /// [`spend_rounds`] writes through. `Group::Hands` is slot 3 alone
    /// ([`super::super::death::GROUP_STARTS`]), so the expected value is exact.
    #[test]
    fn the_armed_slot_is_the_hands_slot_and_carries_its_magazine() {
        let mut tables = ItemTables::default();
        tables.weapons.insert("du".to_owned(), weapon_info("du", 0));

        let mut inv = Inventory::new();
        inv.insert(
            Group::Hands,
            Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: None,
                rounds: Some(12),
            },
        )
        .expect("hands not full");
        assert_eq!(armed_slot(&inv, &tables), Some((3, Some(12))));

        // A weapon the table no longer carries is not a weapon here, exactly as
        // `weapon_in_hands_with_ammo` already rules.
        let mut orphan = Inventory::new();
        orphan
            .insert(
                Group::Hands,
                Carried::Weapon {
                    weapon: "deleted_row".to_owned(),
                    ammo: None,
                    rounds: Some(12),
                },
            )
            .expect("hands not full");
        assert_eq!(armed_slot(&orphan, &tables), None);
    }

    /// `AmmoDec`'s write, on both sides of the floor `sub_51FA60` imposes: an ordinary debit
    /// subtracts exactly, and an over-debit lands on zero rather than going negative.
    #[test]
    fn spending_rounds_subtracts_exactly_and_floors_at_zero() {
        let mut inv = Inventory::new();
        inv.place(
            3,
            Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: Some("bullet".to_owned()),
                rounds: Some(7),
            },
        );
        assert_eq!(spend_rounds(&mut inv, 3, 1), Some(6));
        assert_eq!(spend_rounds(&mut inv, 3, 5), Some(1));
        assert_eq!(spend_rounds(&mut inv, 3, 4), Some(0));
        assert_ne!(
            inv.slot(3),
            Some(&Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: Some("bullet".to_owned()),
                rounds: Some(-3),
            }),
            "an over-debit must floor, not underflow"
        );
        // The cartridge NAME survives an empty magazine: this port does not model
        // `sub_53BCF0(weapon, 0)`, the original's destruction of the spent magazine object.
        assert_eq!(
            inv.slot(3),
            Some(&Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: Some("bullet".to_owned()),
                rounds: Some(0),
            })
        );
    }

    /// An untracked magazine and a non-weapon slot are both refused, and neither is written.
    #[test]
    fn spending_rounds_refuses_an_untracked_magazine_and_a_non_weapon() {
        let mut inv = Inventory::new();
        inv.place(
            3,
            Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: None,
                rounds: None,
            },
        );
        inv.place(2, Carried::Armor("vest".to_owned()));
        assert_eq!(spend_rounds(&mut inv, 3, 1), None);
        assert_eq!(
            inv.slot(3),
            Some(&Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: None,
                rounds: None,
            })
        );
        assert_eq!(spend_rounds(&mut inv, 2, 1), None);
        assert_eq!(inv.slot(2), Some(&Carried::Armor("vest".to_owned())));
        assert_eq!(spend_rounds(&mut inv, 999, 1), None);
    }

    // ---------------------------------------------------------------------------------------
    // Reload -- `sub_566AD0` (the predicate) and `sub_568A90` (the action).
    //
    // The fixtures are the SHIPPED numbers, so every expected value below comes from
    // `Scripts/Logic/*.txt` rather than from this port: `du` is a 0.4 pistol whose magazine holds
    // 5 (`basic_quality`), `standart_shell` is a 0.4 cartridge that stacks 30 to the box, and
    // `standart_police_shell` is the 0.6 cartridge no 0.4 weapon can take.
    // ---------------------------------------------------------------------------------------

    fn gun(sys_name: &str, caliber: f32, capacity: i32, mp_to_reload: i32) -> WeaponInfo {
        let mut weapon = weapon_info(sys_name, 0);
        weapon.caliber = caliber;
        weapon.basic_quality = capacity;
        weapon.mp_to_reload = mp_to_reload;
        weapon
    }

    fn cartridge(sys_name: &str, caliber: f32, stack_cap: i32) -> AmmoInfo {
        let mut ammo = ammo_info(sys_name);
        ammo.caliber = caliber;
        ammo.basic_quality = stack_cap;
        ammo
    }

    /// `du` + its two shipped cartridges, plus a 0.6 one it cannot take.
    fn reload_tables() -> ItemTables {
        let mut tables = ItemTables::default();
        tables.weapons.insert("du".to_owned(), gun("du", 0.4, 5, 1));
        tables
            .weapons
            .insert("mark8".to_owned(), gun("mark8", 1.1, 100, 8));
        tables.ammunition.insert(
            "standart_shell".to_owned(),
            cartridge("standart_shell", 0.4, 30),
        );
        tables.ammunition.insert(
            "advanced_shell".to_owned(),
            cartridge("advanced_shell", 0.4, 30),
        );
        tables.ammunition.insert(
            "standart_police_shell".to_owned(),
            cartridge("standart_police_shell", 0.6, 64),
        );
        tables
    }

    fn armed(weapon: &str, ammo: Option<&str>, rounds: Option<i32>) -> Inventory<Carried> {
        let mut inventory = Inventory::new();
        inventory.place(
            3,
            Carried::Weapon {
                weapon: weapon.to_owned(),
                ammo: ammo.map(str::to_owned),
                rounds,
            },
        );
        inventory
    }

    /// A box of ammunition in the backpack. `Inventory::new` hands out exactly [`FIXED_SLOTS`]
    /// slots and the backpack starts at the first index past them, so the pack has to GROW --
    /// `place` would silently refuse. `slot` is asserted rather than passed, so a reader of the
    /// expectations below can see which index each box got.
    fn stack(inventory: &mut Inventory<Carried>, slot: usize, ammo: &str, count: i32) {
        let landed = inventory
            .insert(
                Group::Backpack,
                Carried::Ammo {
                    ammo: ammo.to_owned(),
                    count: Some(count),
                },
            )
            .expect("the backpack grows rather than filling up");
        assert_eq!(landed, slot, "backpack slots are handed out in order");
    }

    fn magazine(inventory: &Inventory<Carried>) -> (Option<String>, Option<i32>) {
        match inventory.slot(3) {
            Some(Carried::Weapon { ammo, rounds, .. }) => (ammo.clone(), *rounds),
            _ => (None, None),
        }
    }

    /// The whole point of `sub_568A90`: it fills to the CAPACITY, taking only what it needs, and
    /// it does not move "a magazine".
    ///
    /// `du` holds 5; the gun has 2 left and a box of 30 in the backpack. The original takes 3.
    /// The rejected readings are pinned by name: "the whole stack moves in" (30 in the gun) and
    /// "a fresh magazine replaces the old one" (5 in the gun, 30 still in the box).
    #[test]
    fn a_reload_fills_to_the_capacity_and_takes_only_what_it_needs() {
        let tables = reload_tables();
        let mut inventory = armed("du", Some("standart_shell"), Some(2));
        stack(&mut inventory, 22, "standart_shell", 30);

        assert!(can_reload(&inventory, &tables, 3));
        let done = reload(&mut inventory, &tables, 3).expect("a compatible box is in the backpack");
        assert_eq!((done.weapon_slot, done.before, done.after), (3, 2, 5));
        assert_eq!(done.ammo, "standart_shell");
        assert_eq!(done.drawn_from, vec![(22, 3)]);
        assert!(done.emptied.is_empty());
        assert_eq!(
            magazine(&inventory),
            (Some("standart_shell".to_owned()), Some(5))
        );
        assert_eq!(
            inventory.slot(22),
            Some(&Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(27),
            })
        );

        assert_ne!(
            magazine(&inventory).1,
            Some(30),
            "the rejected reading: the whole stack is moved into the gun"
        );
        assert_ne!(
            done.drawn_from,
            vec![(22, 5)],
            "the rejected reading: a full magazine's worth is taken however much is already loaded"
        );
        // And the reload is now refused, because the magazine has reached the capacity.
        assert!(!can_reload(&inventory, &tables, 3));
    }

    /// The loop, on both sides of "one stack is enough".
    ///
    /// A `mark8` holds 100. With three 1.1 boxes of 30 it drains the first two whole and takes 40
    /// of the third, in slot order, and stops there -- a single pass, four stacks touched, one of
    /// which is only partly drained. With only two boxes it drains both and stops short.
    #[test]
    fn one_press_drains_several_stacks_and_stops_at_the_capacity() {
        let mut tables = reload_tables();
        tables.ammunition.insert(
            "small_battery".to_owned(),
            cartridge("small_battery", 1.1, 100),
        );

        let mut inventory = armed("mark8", Some("small_battery"), Some(0));
        stack(&mut inventory, 22, "small_battery", 30);
        stack(&mut inventory, 23, "small_battery", 30);
        stack(&mut inventory, 24, "small_battery", 60);
        let done = reload(&mut inventory, &tables, 3).expect("three compatible boxes");
        assert_eq!(done.after, 100);
        assert_eq!(done.drawn_from, vec![(22, 30), (23, 30), (24, 40)]);
        assert_eq!(done.emptied, vec![22, 23]);
        assert!(inventory.slot(22).is_none(), "an emptied stack is removed");
        assert!(inventory.slot(23).is_none());
        assert_eq!(
            inventory.slot(24),
            Some(&Carried::Ammo {
                ammo: "small_battery".to_owned(),
                count: Some(20),
            }),
            "a partly drained stack stays with what is left"
        );
        assert_ne!(
            done.drawn_from.len(),
            1,
            "the rejected reading: one press draws from one stack only"
        );

        // The other side: not enough in the inventory to fill it, so the pass ends with the
        // magazine SHORT and every stack gone.
        let mut short = armed("mark8", Some("small_battery"), Some(0));
        stack(&mut short, 22, "small_battery", 30);
        stack(&mut short, 23, "small_battery", 30);
        let done = reload(&mut short, &tables, 3).expect("two compatible boxes");
        assert_eq!(done.after, 60);
        assert_eq!(done.emptied, vec![22, 23]);
        assert!(short.slot(22).is_none() && short.slot(23).is_none());
        // ... and with nothing left to draw from, the button goes dead even though the gun is not
        // full: `sub_566AD0`'s walk finds no compatible stack.
        assert!(!can_reload(&short, &tables, 3));
        assert_eq!(reload(&mut short, &tables, 3), None);
    }

    /// The "no magazine" branch, on both sides of `stack > capacity`.
    ///
    /// `du` holds 5. A box of 30 is SPLIT: 5 into the gun, 25 left behind. A box of 3 is moved
    /// WHOLE and leaves the inventory -- and the gun then holds 3, not 5, which is what "the stack
    /// becomes the magazine" means.
    #[test]
    fn an_empty_weapon_splits_a_big_stack_and_swallows_a_small_one() {
        let tables = reload_tables();

        let mut big = armed("du", None, None);
        stack(&mut big, 22, "standart_shell", 30);
        let done = reload(&mut big, &tables, 3).expect("a compatible box");
        assert_eq!((done.before, done.after), (0, 5));
        assert_eq!(done.drawn_from, vec![(22, 5)]);
        assert!(done.emptied.is_empty(), "the stack was split, not consumed");
        assert_eq!(magazine(&big), (Some("standart_shell".to_owned()), Some(5)));
        assert_eq!(
            big.slot(22),
            Some(&Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(25),
            })
        );

        let mut small = armed("du", None, None);
        stack(&mut small, 22, "standart_shell", 3);
        let done = reload(&mut small, &tables, 3).expect("a compatible box");
        assert_eq!(done.after, 3);
        assert_eq!(done.emptied, vec![22]);
        assert!(small.slot(22).is_none());
        assert_eq!(
            magazine(&small),
            (Some("standart_shell".to_owned()), Some(3))
        );
        assert_ne!(
            magazine(&small).1,
            Some(5),
            "a stack smaller than the magazine does not top itself up out of nowhere"
        );

        // Exactly at the boundary: a stack the size of the magazine is the WHOLE-stack branch
        // (`count > capacity` is strict), so it leaves the inventory rather than being split.
        let mut exact = armed("du", None, None);
        stack(&mut exact, 22, "standart_shell", 5);
        let done = reload(&mut exact, &tables, 3).expect("a compatible box");
        assert_eq!(done.after, 5);
        assert_eq!(done.emptied, vec![22]);
        assert!(exact.slot(22).is_none());
    }

    /// A magazine of a DIFFERENT cartridge is skipped, never swapped -- and the pass goes on to
    /// find the matching stack behind it.
    #[test]
    fn a_loaded_weapon_ignores_every_cartridge_but_its_own() {
        let tables = reload_tables();
        let mut inventory = armed("du", Some("advanced_shell"), Some(1));
        stack(&mut inventory, 22, "standart_shell", 30);
        stack(&mut inventory, 23, "advanced_shell", 30);

        let done = reload(&mut inventory, &tables, 3).expect("the matching box is in slot 23");
        assert_eq!(done.ammo, "advanced_shell");
        assert_eq!(done.drawn_from, vec![(23, 4)]);
        assert_eq!(
            magazine(&inventory),
            (Some("advanced_shell".to_owned()), Some(5))
        );
        assert_eq!(
            inventory.slot(22),
            Some(&Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(30),
            }),
            "the other cartridge is untouched"
        );
        assert_ne!(
            done.ammo, "standart_shell",
            "the rejected reading: the first compatible stack replaces the loaded magazine"
        );

        // With ONLY the other cartridge in the pack, the button is dead and nothing moves.
        let mut wrong = armed("du", Some("advanced_shell"), Some(1));
        stack(&mut wrong, 22, "standart_shell", 30);
        assert!(!can_reload(&wrong, &tables, 3));
        assert_eq!(reload(&mut wrong, &tables, 3), None);
        assert_eq!(
            magazine(&wrong),
            (Some("advanced_shell".to_owned()), Some(1)),
            "a refused reload writes nothing"
        );
    }

    /// `sub_52D030` is caliber equality: an EMPTY gun takes any cartridge of its caliber and no
    /// cartridge of another one, however much of it is carried.
    #[test]
    fn compatibility_is_caliber_and_only_caliber() {
        let tables = reload_tables();

        let mut other_caliber = armed("du", None, None);
        stack(&mut other_caliber, 22, "standart_police_shell", 64);
        assert!(!can_reload(&other_caliber, &tables, 3));
        assert_eq!(reload(&mut other_caliber, &tables, 3), None);
        assert_eq!(magazine(&other_caliber), (None, None));

        // The same gun, the same box count, a cartridge of ITS caliber: now it loads.
        let mut right_caliber = armed("du", None, None);
        stack(&mut right_caliber, 22, "advanced_shell", 64);
        assert!(can_reload(&right_caliber, &tables, 3));
        assert_eq!(
            reload(&mut right_caliber, &tables, 3).map(|done| done.ammo),
            Some("advanced_shell".to_owned())
        );
    }

    /// `sub_566AD0`'s step 2, on both sides of its boundary, plus the two refusals that come
    /// before it.
    #[test]
    fn the_predicate_refuses_a_full_magazine_and_an_empty_pair_of_hands() {
        let tables = reload_tables();

        let mut one_short = armed("du", Some("standart_shell"), Some(4));
        stack(&mut one_short, 22, "standart_shell", 30);
        assert!(
            can_reload(&one_short, &tables, 3),
            "4 < 5: still reloadable"
        );

        let mut full = armed("du", Some("standart_shell"), Some(5));
        stack(&mut full, 22, "standart_shell", 30);
        assert!(!can_reload(&full, &tables, 3), "5 >= 5: refused");
        // The ACTION has no fullness check of its own -- `sub_568A90` would run its loop and write
        // the same numbers back -- so what is asserted here is the port's own "nothing moved"
        // report, and that the box is untouched by it.
        assert_eq!(reload(&mut full, &tables, 3), None);
        assert_eq!(
            full.slot(22),
            Some(&Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(30),
            })
        );

        // An emptied magazine still EXISTS in the original (`AmmoDec` destroys nothing), so a gun
        // fired dry is the ordinary top-up case and not the "no magazine" one.
        let mut dry = armed("du", Some("standart_shell"), Some(0));
        stack(&mut dry, 22, "standart_shell", 30);
        assert!(can_reload(&dry, &tables, 3));
        let done = reload(&mut dry, &tables, 3).expect("a compatible box");
        assert_eq!(done.drawn_from, vec![(22, 5)]);
        assert!(done.emptied.is_empty(), "the box was split, not consumed");

        // Nothing in the hands, and something in the hands that is not a weapon.
        let mut empty_hands = Inventory::new();
        stack(&mut empty_hands, 22, "standart_shell", 30);
        assert!(!can_reload(&empty_hands, &tables, 3));
        assert_eq!(reload(&mut empty_hands, &tables, 3), None);

        let mut armour_in_hand = Inventory::new();
        armour_in_hand.place(3, Carried::Armor("vest".to_owned()));
        stack(&mut armour_in_hand, 22, "standart_shell", 30);
        assert!(!can_reload(&armour_in_hand, &tables, 3));

        // A weapon whose row the table no longer carries is not a weapon here either -- the same
        // rule `armed_slot` already follows.
        let mut orphan = armed("deleted_row", Some("standart_shell"), Some(0));
        stack(&mut orphan, 22, "standart_shell", 30);
        assert!(!can_reload(&orphan, &tables, 3));
        assert_eq!(reload(&mut orphan, &tables, 3), None);
    }

    /// The port's own refusal, spelled out so a later change cannot quietly turn it into a guess:
    /// a magazine whose count this port does not track is not reloaded.
    #[test]
    fn an_untracked_magazine_is_refused_rather_than_assumed_empty_or_full() {
        let tables = reload_tables();
        let mut inventory = armed("du", Some("standart_shell"), None);
        stack(&mut inventory, 22, "standart_shell", 30);

        assert!(!can_reload(&inventory, &tables, 3));
        assert_eq!(reload(&mut inventory, &tables, 3), None);
        assert_eq!(
            magazine(&inventory),
            (Some("standart_shell".to_owned()), None),
            "nothing is written"
        );
        assert_eq!(
            inventory.slot(22),
            Some(&Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(30),
            })
        );

        // A weapon with no cartridge name at all IS the "no magazine" branch and does reload --
        // the two `None`s mean different things and must not be collapsed.
        let mut no_magazine = armed("du", None, None);
        stack(&mut no_magazine, 22, "standart_shell", 30);
        assert!(can_reload(&no_magazine, &tables, 3));
        assert!(reload(&mut no_magazine, &tables, 3).is_some());
    }

    /// ⭐ Живой баг «трофейный ствол с чужим пустым журналом»: `du` (0.4) с журналом
    /// `standart_police_shell` (0.6, пустой) и стопка 0.4 в рюкзаке. `can_reload` отвечал
    /// голым `false` — E молчал; `reload_blocker` называет ForeignMagazine и подсказку
    /// «сначала разряди». Разрядка развязывает узел: пустой журнал сменяется стопкой.
    #[test]
    fn a_foreign_magazine_is_named_as_its_own_blocker() {
        let tables = reload_tables();
        let mut inventory = armed("du", Some("standart_police_shell"), Some(0));
        stack(&mut inventory, 22, "standart_shell", 30);

        assert!(!can_reload(&inventory, &tables, 3));
        assert_eq!(
            reload_blocker(&inventory, &tables, 3),
            Some(ReloadBlocker::ForeignMagazine {
                loaded: "standart_police_shell".to_owned()
            })
        );
        assert_ne!(
            reload_blocker(&inventory, &tables, 3),
            Some(ReloadBlocker::NoStackOfCaliber),
            "стопки калибра ЕСТЬ — дело именно в чужом журнале"
        );
    }

    /// Остальные причины названы по одной, в порядке вопросов `sub_566AD0` — и
    /// «чужой журнал» не глотает «нечем зарядить».
    #[test]
    fn every_reload_blocker_answers_its_own_question() {
        let tables = reload_tables();

        // Вопрос 1: в руках не ствол.
        let mut armour = Inventory::new();
        armour.place(3, Carried::Armor("vest".to_owned()));
        assert_eq!(
            reload_blocker(&armour, &tables, 3),
            Some(ReloadBlocker::NotAWeapon)
        );

        // Вопрос 2: журнал полон.
        let mut full = armed("du", Some("standart_shell"), Some(5));
        stack(&mut full, 22, "standart_shell", 30);
        assert_eq!(
            reload_blocker(&full, &tables, 3),
            Some(ReloadBlocker::MagazineFull)
        );

        // Вопрос 3а: калибра в инвентаре нет вовсе.
        let mut nothing = armed("du", Some("standart_shell"), Some(1));
        stack(&mut nothing, 22, "standart_police_shell", 64);
        assert_eq!(
            reload_blocker(&nothing, &tables, 3),
            Some(ReloadBlocker::NoStackOfCaliber)
        );

        // Порт-решение: журнал без счётчика.
        let mut untracked = armed("du", Some("standart_shell"), None);
        stack(&mut untracked, 22, "standart_shell", 30);
        assert_eq!(
            reload_blocker(&untracked, &tables, 3),
            Some(ReloadBlocker::UntrackedMagazine)
        );

        // И `can_reload` — ровно отрицание `reload_blocker` (обёртка, не вторая копия).
        let mut good = armed("du", Some("standart_shell"), Some(1));
        stack(&mut good, 22, "standart_shell", 30);
        assert_eq!(reload_blocker(&good, &tables, 3), None);
        assert!(can_reload(&good, &tables, 3));
    }

    /// `sub_544DC0`'s clamp to the CARTRIDGE's own ceiling. Inert on the shipped tables (every
    /// caliber's cartridge stacks at least as high as its biggest magazine), so it is proved here
    /// on a row that makes it bite: a 100-round magazine and a cartridge that stacks 40.
    #[test]
    fn a_write_is_clamped_to_the_cartridges_own_stack_ceiling() {
        let mut tables = reload_tables();
        tables.ammunition.insert(
            "thin_battery".to_owned(),
            cartridge("thin_battery", 1.1, 40),
        );

        let mut inventory = armed("mark8", Some("thin_battery"), Some(30));
        stack(&mut inventory, 22, "thin_battery", 40);
        let done = reload(&mut inventory, &tables, 3).expect("a compatible box");
        // Without the clamp this would be min(100, 30 + 40) = 70.
        assert_eq!(done.after, 40);
        assert_ne!(done.after, 70, "the clamp is what makes this 40 and not 70");
        assert_eq!(done.drawn_from, vec![(22, 10)]);
        assert_eq!(
            inventory.slot(22),
            Some(&Carried::Ammo {
                ammo: "thin_battery".to_owned(),
                count: Some(30),
            })
        );
        // And on a shipped-shaped pairing (magazine 5, cartridge 30) the same code path is inert.
        let mut shipped = armed("du", Some("standart_shell"), Some(2));
        stack(&mut shipped, 22, "standart_shell", 30);
        assert_eq!(
            reload(&mut shipped, &tables, 3).map(|done| done.after),
            Some(5)
        );
    }

    /// `sub_568A90`'s move-point gate needs BOTH terms, and the out-of-combat bypass is real:
    /// three of the four combinations let the reload through.
    #[test]
    fn the_move_point_gate_bites_only_in_combat_and_only_when_short() {
        // In combat: one point short is refused, exactly the price is allowed.
        assert!(!reload_affordable(0, 1, true));
        assert!(reload_affordable(1, 1, true));
        assert!(reload_affordable(2, 1, true));
        // Out of combat the balance is not consulted at all.
        assert!(reload_affordable(0, 1, false));
        assert!(reload_affordable(-5, 8, false));
        // A free reload is affordable at zero even in combat, since the test is strict.
        assert!(reload_affordable(0, 0, true));
    }

    /// The medikit sweep runs in SLOT order over `Group::Everything`, so a kit in a knee pouch
    /// (slot 4) is found before one in the backpack (slot 22), and slot 0 is never swept.
    #[test]
    fn the_medikit_sweep_takes_the_lowest_slot_and_skips_slot_zero() {
        let mut inv = Inventory::new();
        inv.place(
            0,
            Carried::Medikit {
                equipment: "reserved_slot_kit".to_owned(),
                charge: Some(99),
            },
        );
        inv.place(
            22,
            Carried::Medikit {
                equipment: "backpack_kit".to_owned(),
                charge: Some(45),
            },
        );
        inv.place(
            4,
            Carried::Medikit {
                equipment: "knee_kit".to_owned(),
                charge: Some(24),
            },
        );
        assert_eq!(medikit_slot(&inv), Some((4, Some(24))));
        assert_ne!(
            medikit_slot(&inv),
            Some((0, Some(99))),
            "slot 0 is outside Group::Everything and must never be swept"
        );

        assert!(set_medikit_charge(&mut inv, 4, 18));
        assert_eq!(medikit_slot(&inv), Some((4, Some(18))));
        // A non-medikit slot is refused and left alone.
        inv.place(5, Carried::Armor("vest".to_owned()));
        assert!(!set_medikit_charge(&mut inv, 5, 0));
        assert_eq!(inv.slot(5), Some(&Carried::Armor("vest".to_owned())));
    }

    /// ⛔ Регресс-тест на дефект 2026-08-12: рюкзак живёт ЗА пределами 22 фиксированных слотов,
    /// и копия слот-в-слот обязана дорастить приёмник. Раньше [`carry`] молча терял всё, что
    /// лежало в рюкзаке, потому что игнорировал возврат [`Inventory::place`].
    #[test]
    fn carry_keeps_what_lies_past_the_fixed_slots() {
        let tables = ItemTables::default();
        let mut source: Inventory<ItemInstance<'_>> = Inventory::new();
        assert_eq!(source.slot_count(), crate::logic::death::FIXED_SLOTS);
        let slot = source
            .insert(Group::Backpack, ItemInstance::Key("pass".to_owned()))
            .expect("рюкзак растёт");
        assert_eq!(
            slot,
            crate::logic::death::FIXED_SLOTS,
            "лёг ЗА фиксированные"
        );
        let loadout = Loadout {
            inventory: source,
            unresolved: Vec::new(),
            unknown_names: Vec::new(),
            overflow: Vec::new(),
        };
        let carried = carry(&loadout);
        assert_eq!(carried.slot_count(), crate::logic::death::FIXED_SLOTS + 1);
        assert_eq!(carried.slot(slot), Some(&Carried::Key("pass".to_owned())));
        assert_eq!(carried.iter_group(Group::Backpack).count(), 1);
        let _ = &tables;
    }

    /// ⛔ Регресс-тест дефекта 2026-08-13: `Ctrl`+клик лечил вместо выстрела, потому что признак
    /// «в руке аптечка» искали по ВСЕМУ инвентарю. Боец песочницы носит `standart_medikit` на
    /// левом колене -- ровно этот случай.
    #[test]
    fn a_medikit_on_the_knee_is_not_a_medikit_in_hand() {
        let mut inv: Inventory<Carried> = Inventory::new();
        let medikit = Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(3),
        };
        inv.insert(Group::KneeLeft, medikit.clone())
            .expect("колено свободно");
        inv.insert(
            Group::Hands,
            Carried::Weapon {
                weapon: "amc4".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("руки свободны");

        assert!(!holds_treatment_item(&inv), "в руке ствол, а не аптечка");
        // Отвергнутая гипотеза: старый предикат на тех же данных отвечал «да».
        assert!(
            medikit_slot(&inv).is_some(),
            "medikit_slot по-прежнему видит аптечку -- он отвечает на ДРУГОЙ вопрос"
        );

        // А вот с аптечкой в руках -- да.
        let mut in_hand: Inventory<Carried> = Inventory::new();
        in_hand
            .insert(Group::Hands, medikit)
            .expect("руки свободны");
        assert!(holds_treatment_item(&in_hand));
    }
}
