//! Что тело на самом деле НОСИТ в рантайме: владеющее зеркало [`crate::logic::inventory::ItemInstance`].
//!
//! [`crate::logic::loadout::equip`] разворачивает семь колонок имён строки спавна в `Inventory<ItemInstance<'a>>`, где каждый вариант ЗАИМСТВУЕТ запись из
//! [`crate::logic::items::ItemTables`]: для разового разбора верно, для живой игры нет (сцена должна владеть и таблицами, и телами, а заимствование
//! из соседнего поля той же структуры в Rust не выразить). Поэтому носимый предмет хранит `sys_name`, и держатель при нужде ищет запись заново;
//! имена — ключи самих таблиц, поиск точен и не уплывает. Цена — один поиск в карте на использование.

use crate::logic::death::{Group, Inventory};
use crate::logic::inventory::ItemInstance;
use crate::logic::items::{
    AmmoInfo, ArmorInfo, EquipmentInfo, GrenadeInfo, ItemKind, ItemTables, WeaponInfo,
};
use crate::logic::loadout::Loadout;
use crate::logic::slots;
use crate::logic::things::InfoCategory;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Класс предмета: `*(ThingInfo + 0x14)`, геттер `sub_4FB390` (`0x4FB390`: `mov eax,[ecx+0x14];
/// ret`), и МАСКИ.
///
/// Класс однобитный, битов одиннадцать, сняты с конструкторов `*Info` (`push <imm>` перед `call
/// 0x535240`, третий аргумент в `[edi+0x14]`); полнота: в `.rdata` ровно одиннадцать имён
/// (`0x691CA4..0x691D28`), фабрика `sub_536820` — `switch` по ним с `CasusImprovisus` в `default`.
/// Все одиннадцать битов определены в [`slots::kind`], здесь только имена классов. ОТСТУПЛЕНИЕ: [`slots::kind_of`] отвечает для КЛЮЧА и энциклопедии `Handheld` (`256`);
/// здесь ключ — бит `128`, в руки не идёт.
pub mod class {
    use super::slots::kind;

    /// `WeaponInfo` (`0x535320`): оружие.
    pub const WEAPON: i32 = kind::FIREARM;
    /// `AmmoInfo` (`0x534820`): патроны.
    pub const AMMO: i32 = kind::AMMO;
    /// `GrenadeInfo` (`0x534B20`): граната.
    pub const GRENADE: i32 = kind::GRENADE;
    /// `ImplantInfo` (`0x534C20`): имплант.
    pub const IMPLANT: i32 = kind::IMPLANT;
    /// `ArmorInfo` (`0x534980`): броня, шлем и корпус одним битом.
    pub const ARMOR: i32 = kind::ARMOR;
    /// `MedikitInfo` (`0x5369AE: push 0x20`): аптечка.
    pub const MEDIKIT: i32 = kind::MEDIKIT;
    /// `MoneyInfo` (`0x534EE0`): деньги.
    pub const MONEY: i32 = kind::MONEY;
    /// `KeyInfo` (`0x534D60: push 0x80`): ключ. В переборе быстрого доступа не участвует и в руки не берётся: ключ ищет отдельный автоматический проход
    /// `sub_566F50` (`sub_520630(боец, it, 8, 128)`, строки `gf_need_key` / `gf_key_used`), у порта его нет.
    pub const KEY: i32 = kind::KEY;
    /// `CameraInfo` (`0x534A40: push 0x100`): камера.
    pub const CAMERA: i32 = kind::CAMERA;
    /// `ShieldInfo` (`0x535160: push 0x200`): щит.
    pub const SHIELD: i32 = kind::SHIELD;
    /// `ScannerInfo` (`0x535070: push 0x400`): сканер/прибор с выключателем.
    pub const SCANNER: i32 = kind::SCANNER;

    /// «Любой класс», маска `0x7FF`, с которой спрашивают активный предмет HUD-иконка (`sub_5736C0`: `0x5736CB push 0x7ff`), описание предмета и звук «достал предмет».
    pub const ANY: i32 = super::slots::TYPE_MASK_ALL;

    /// «Метательное» `4|256|512`, маска `772` `ThingThrowManager` (`sub_5AE600`) и второй ступени `AttackCursorMgr` (`sub_571250`).
    pub const THROWN: i32 = GRENADE | CAMERA | SHIELD;

    /// Не класс: у предмета, которого в оригинале нет, класса нет. Единственный такой вариант порта — [`super::Carried::Info`] (запись энциклопедии, не `Thing`):
    /// ни одна маска её не пропускает.
    pub const NONE: i32 = 0;
}

/// Один носимый предмет, владеющий своей личностью вместо заимствования записи; вариант в вариант повторяет [`ItemInstance`], вместо `&'a XInfo` хранит `sys_name`.
/// Serde: предмет едет в сейве как имя записи плюс состояние (обойма/заряд/количество).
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
    /// `medikit(name, charge)`: запись снаряжения и сколько в ней осталось.
    Medikit {
        equipment: String,
        charge: Option<i32>,
    },
    /// `info(category, key)`: запись энциклопедии. Таблицы под ключ в `Scripts/Logic/` нет, остаётся парой сырых значений, как в [`ItemInstance`].
    Info {
        category: InfoCategory,
        key: String,
    },
}

impl Carried {
    /// Владеющая копия разобранного предмета.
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

    /// Собрать предмет из одного `sys_name` и ТАБЛИЦЫ, где имя нашлось (путь к [`Carried`] без
    /// `item_sets.txt`-скрипта).
    ///
    /// ОТСТУПЛЕНИЕ: отладочный шов порта (флаг `-give`, `crate::level::scene::load_population`,
    /// [`ItemKind`] из [`crate::logic::hold::resolve`]); у движка вид называет сам вызов скрипта
    /// (`weapon(...)`, `grenade(...)`, `medikit(...)`, [`Carried::from_instance`]).
    /// [`ItemKind::Equipment`] кроет пять вариантов, делится колонкой `type`; на данных совпадает с
    /// `item_sets.txt` (22 вызова), кроме двух `medic`-рядов (`metabolism_accelerator`,
    /// `auto_medikit`, они же `implant(...)`): отдаёт аптечкой, для отладки безвредно. `None`,
    /// когда таблица имени не несёт и для 28 рядов `type = -`. Оружие ПУСТОЕ (`weapons.txt` не
    /// называет боеприпас, патрон по `caliber`, [`crate::logic::items::WeaponInfo`]).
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
                    crate::logic::implants::AMPLIFIER => Some(Carried::Implant(name())),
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

    /// Предмет по КЛАССУ ([`class`], однобитная маска) и `sys_name` — как прототип строит фабрика
    /// `sub_536820(класс, запись)`: `{ДИЗ}` `switch` по классу, `1` → `WeaponInfo` (`sub_535320`),
    /// `2` → `AmmoInfo`, `4` → `GrenadeInfo`, `8` → `ImplantInfo`, `16` → `ArmorInfo`,
    /// `32` → `MedikitInfo` (`0x5369C1 mov [esi], 0x691AA4`), `128` → `KeyInfo`, `256`/`512`/`1024` →
    /// камера/щит/сканер. Так прототип получает журнал (`sub_5939F0` → `sub_536820`), а его
    /// карточка (`sub_591F40`) зовёт слот 1 класса. Класс, которого нет у таблицы имени (`64` —
    /// деньги, у них записи нет), или имя вне таблицы своего класса — `None`.
    #[must_use]
    pub fn from_class(class_bit: i32, sys_name: &str, tables: &ItemTables) -> Option<Carried> {
        let name = || sys_name.to_owned();
        let equipment = || tables.equipment.get(sys_name);
        match class_bit {
            class::WEAPON => Self::from_kind(sys_name, ItemKind::Weapon, tables),
            class::AMMO => Self::from_kind(sys_name, ItemKind::Ammo, tables),
            class::GRENADE => Self::from_kind(sys_name, ItemKind::Grenade, tables),
            class::ARMOR => Self::from_kind(sys_name, ItemKind::Armor, tables),
            class::IMPLANT => equipment().map(|_| Carried::Implant(name())),
            class::MEDIKIT => equipment().map(|record| Carried::Medikit {
                equipment: name(),
                charge: record.charge,
            }),
            class::KEY => equipment().map(|_| Carried::Key(name())),
            class::CAMERA => equipment().map(|_| Carried::Camera(name())),
            class::SHIELD => equipment().map(|_| Carried::Shield(name())),
            class::SCANNER => equipment().map(|_| Carried::Scanner(name())),
            _ => None,
        }
    }

    /// `sys_name` предмета, или `None` для двух вариантов без таблицы ([`Carried::Key`] несёт имя, не ключ таблицы; у [`Carried::Money`] имени нет).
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

    /// Отображаемое имя предмета для экрана и ленты ({ПСК sub_52B5B0}, `prototype+40`). Ключ ищется в таблице снаряжения по своему имени (`picklock`), деньги и записи энциклопедии имени не несут. Нет записи — пустая строка, как у оригинала.
    #[must_use]
    pub fn shown_name<'a>(&'a self, tables: &'a ItemTables) -> &'a str {
        match self {
            Carried::Key(name) => tables.display_name(name),
            Carried::Money(_) | Carried::Info { .. } => "",
            other => other
                .sys_name()
                .map_or("", |sys_name| tables.display_name(sys_name)),
        }
    }

    /// Запись оружия, которое называет предмет (`None` для не оружия и имени, которого нет в таблице).
    #[must_use]
    pub fn weapon<'a>(&self, tables: &'a ItemTables) -> Option<&'a WeaponInfo> {
        match self {
            Carried::Weapon { weapon, .. } => tables.weapons.get(weapon.as_str()),
            _ => None,
        }
    }

    /// Запись боеприпасов, заряженных в оружие или названных этим патроном.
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

    /// Запись брони предмета.
    #[must_use]
    pub fn armor<'a>(&self, tables: &'a ItemTables) -> Option<&'a ArmorInfo> {
        match self {
            Carried::Armor(name) => tables.armors.get(name.as_str()),
            _ => None,
        }
    }

    /// Запись гранаты предмета.
    #[must_use]
    pub fn grenade<'a>(&self, tables: &'a ItemTables) -> Option<&'a GrenadeInfo> {
        match self {
            Carried::Grenade(name) => tables.grenades.get(name.as_str()),
            _ => None,
        }
    }

    /// Запись снаряжения предмета (импланты, камеры, щиты, сканеры в одной таблице).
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

    /// Таблица, откуда пришёл предмет: обратная сторона [`Carried::from_kind`]. Вид берётся из ВАРИАНТА, не из имени: `ItemTables::kind_of` угадывает по порядку
    /// таблиц и на `fiery_grenade` отвечает `Ammo` ([`crate::logic::hold::resolve`]), а вариант знает точно (его поставил вызов скрипта). Нужно всякому, кому нужны
    /// `hold_model`/`hold_type`: [`crate::logic::hold::resolve_as`] требует таблицу. `None` для [`Carried::Money`], [`Carried::Info`] и [`Carried::Key`].
    #[must_use]
    pub const fn table(&self) -> Option<ItemKind> {
        match self {
            Carried::Weapon { .. } => Some(ItemKind::Weapon),
            Carried::Grenade(_) => Some(ItemKind::Grenade),
            Carried::Armor(_) => Some(ItemKind::Armor),
            Carried::Ammo { .. } => Some(ItemKind::Ammo),
            // Пять вариантов на одну таблицу: колонок под них в `equipment.txt` нет.
            Carried::Implant(_)
            | Carried::Camera(_)
            | Carried::Shield(_)
            | Carried::Scanner(_)
            | Carried::Medikit { .. } => Some(ItemKind::Equipment),
            Carried::Key(_) | Carried::Money(_) | Carried::Info { .. } => None,
        }
    }

    /// Класс предмета: то, что вернул бы `sub_4FB390` для его `ThingInfo`. Отображение прямое: варианты порта и подклассы `*Info` — один список (одиннадцать
    /// классов [`class`]) плюс [`Carried::Info`], которого в оригинале нет ([`class::NONE`]).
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

    /// ≙ последние две инструкции `sub_516A10`: `test [ebp+8], eax` / `je`: проходит ли класс предмета через маску. Ноль ([`Carried::Info`]) не проходит
    /// никакую, включая [`class::ANY`].
    #[must_use]
    pub const fn matches_class(&self, mask: i32) -> bool {
        self.class_bit() & mask != 0
    }
}

/// ≙ `sub_52D0E0(вещь, 3)`: «эту вещь можно ДЕРЖАТЬ В РУКАХ», предикат перебора быстрого доступа.
///
/// Белый список группы 3 — шесть сравнений подряд по `0x52D12D` {ДИЗ}: `{1 оружие, 4 граната, 32 аптечка, 256 камера, 512 щит, 1024 сканер}`; деньги (`64`)
/// отсекаются до таблицы переходов для любой группы. Патроны, импланты, броня, деньги и ключи в перебор не попадают; сама маска шага курсора `2047` пропускает всё.
/// Предикат взят у [`slots::group_accepts_kind`] (тот же `sub_52D0E0`); `helmet` для группы 3 не читается.
#[must_use]
pub fn fits_in_hands(item: &Carried) -> bool {
    slots::group_accepts_kind(item.class_bit(), Group::Hands.code(), false)
}

/// Владеющая копия инвентаря всего разобранного снаряжения слот в слот; позиции сохраняются (оружие остаётся в слоте, куда его положил `equip`).
///
/// Без [`Inventory::grow_to`] функция теряла ВЕСЬ рюкзак: [`Inventory::new`] даёт ровно [`crate::logic::death::FIXED_SLOTS`] = 22 слота, рюкзак с 22-го растёт
/// [`Inventory::insert`], а [`Inventory::place`] за вектором возвращает предмет, и возврат игнорировался (на бойце `player` песочницы колонка `backpack` — три пачки патронов).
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

/// Оружие, которое тело держит: первый предмет в [`Group::Hands`], называющий запись оружия; `None` при пустых руках, не оружии или имени, которого в таблице нет.
///
/// Это не ствол, из которого стреляет курсор: он берётся от АКТИВНОГО предмета ([`crate::level::scene::GameScene::body_weapon`], маска оружия); они совпадают
/// лишь при опущенном флаге быстрого доступа. Боевой путь эту функцию спрашивать не должен.
#[must_use]
#[cfg(test)]
pub fn weapon_in_hands<'a>(
    inventory: &Inventory<Carried>,
    tables: &'a ItemTables,
) -> Option<&'a WeaponInfo> {
    weapon_in_hands_with_ammo(inventory, tables).map(|(weapon, _ammo)| weapon)
}

/// Оружие в руках И заряженный в него патрон. Нужны оба: базовый урон выстрела `weapon.basic_damage + ammo.basic_damage`, а ТИП берётся от патрона
/// ([`crate::logic::damage::shot_slots`]). Патрон `None`, если у оружия нет имени патрона или строки в `ammunition.txt` больше нет (истина в таблице).
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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

/// СЛОТ, из которого стреляет тело, и сколько патронов в нём заряжено: слот нужен, чтобы записать обойму назад ([`spend_rounds`]), а заимствование таблиц через
/// мутацию не удержать. Какой предмет считается — как у `weapon_in_hands`; боевые пути берут слот АКТИВНОГО предмета, а эта осталась вопросом «что физически в руках» для тестов и рук ИИ.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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

/// `ShootManagerDetails::AmmoDec` (`sub_5BA990`): счётчик обоймы = `current - count`. Пол оригинальный: сеттер `sub_51FA60` это
/// `v5 = 0; if (a2 > 0) v5 = a2; *(this + 17) = v5;`, перерасход оставляет ноль. Возврат: остаток, `None` для слота без оружия или оружия без счётчика ([`crate::logic::shot::rounds_per_pull`]).
pub fn spend_rounds(inventory: &mut Inventory<Carried>, slot: usize, count: i32) -> Option<i32> {
    let item = inventory.slot_mut(slot)?;
    let Carried::Weapon { ammo, rounds, .. } = item else {
        return None;
    };
    let loaded = (*rounds)?;
    let left = (loaded - count).max(0);
    *rounds = Some(left);
    // Опустевший журнал уничтожается и ствол остаётся «без журнала» ({ПСК sub_5BA920}: `sub_53BCF0(оружие, 0)` при нуле); счёт `Some(0)` отличает его от неведомого.
    if left == 0 {
        *ammo = None;
    }
    Some(left)
}

/// Загрузить обойму напрямую, без правил ([`spend_rounds`], [`reload`]): нужно тесту и восстановлению из сейва; в игре этого нет, загрузчик оригинала `sub_568A90` воспроизведён [`reload`].
/// `false` для слота не с оружием.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn set_rounds(inventory: &mut Inventory<Carried>, slot: usize, count: i32) -> bool {
    match inventory.slot_mut(slot) {
        Some(Carried::Weapon { rounds, .. }) => {
            *rounds = Some(count.max(0));
            true
        }
        _ => false,
    }
}

/// Что передвинуло одно нажатие перезарядки: отчёт [`reload`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reload {
    /// Слот рук, чьё оружие заряжено.
    pub weapon_slot: usize,
    /// Патрон, который теперь в обойме: бывший или, для оружия без обоймы, первой подходящей стопки.
    pub ammo: String,
    /// Счётчик обоймы до прохода; `0` и для оружия вовсе без обоймы (другое состояние, [`reload`]), отчёт сплющивает их: оба значат «патронов не было».
    pub before: i32,
    /// Счётчик обоймы после прохода.
    pub after: i32,
    /// `(слот инвентаря, взято патронов)` по каждой стопке в порядке слотов; больше одной записи — цикл оригинала подливает из нескольких стопок за одно действие.
    pub drawn_from: Vec<(usize, i32)>,
    /// Слоты, чья стопка кончилась и убрана из инвентаря (`sub_51F670`).
    pub emptied: Vec<usize>,
}

/// Все стопки патронов, которые оружие может принять, по порядку слотов: `sub_52D030`, фильтр
/// (`sub_52D030(a1, a2)`) обходов группы `8`/маски `2` обеих `sub_566AD0` и `sub_568A90`.
///
/// ```text
/// if (info(a1)[+0x14] == 2 && info(a2)[+0x14] == 1 && sub_537850(info(a1)) == sub_537860(info(a2)))
///     return true;
/// return sub_528780(a2, a1);          // the SAME body, with the two arguments swapped
/// ```
///
/// `sub_528780` (`return sub_528780(a2, a1)`) — тот же тест байт в байт: пара проверяется в обоих
/// порядках («fallback не разобран» — не второе правило, а зеркало). Геттеры `0x00537850: fld
/// [ecx+0x80]` и `0x00537860: fld [ecx+0x94]` — `caliber` из `ammunition.txt` и `weapons.txt`
/// ([`crate::logic::items::AmmoInfo::stack_cap`], [`crate::logic::items::WeaponInfo::magazine_capacity`]).
/// Совместимость — равенство калибров, float точно (`fld`/`fcompp`).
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

/// Чем именно `sub_566AD0` отказал слоту: каждая причина [`can_reload`] своим вариантом в его порядке вопросов. У оригинала отказ «E» молчит (вопрос лишь гасит кнопку),
/// порт называет причину в отладочном выводе `crate::level::scene::GameScene::reload_body` (живой баг: «трофейный ствол с чужим пустым журналом: E молчит»).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadBlocker {
    /// Вопрос 1 не пройден: слот пуст, не ствол, либо строки ствола нет в таблице.
    NotAWeapon,
    /// Вопрос 2: журнал полон, счётчик дошёл до ёмкости.
    MagazineFull,
    /// Вопрос 3 при ЧУЖОМ журнале: стопки нужного калибра есть, но журнал держит другой патрон, а `reload` чужой не меняет. `loaded` — что в журнале. Подсказка игроку: сначала разрядить.
    ForeignMagazine { loaded: String },
    /// Вопрос 3: ни одной стопки нужного калибра нет.
    NoStackOfCaliber,
    /// Решение порта ([`can_reload`], последний абзац): журнал без счётчика.
    UntrackedMagazine,
}

/// ENABLE-предикат `GameFormDetail::ReloadButtonSelector`, `sub_566AD0`, с названной причиной отказа: `None` — можно, `Some(blocker)` — что держит. [`can_reload`] — обёртка.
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
            // Пустой журнал не существует: оригинал уничтожает его на последнем патроне ({ПСК sub_5BA920}).
            (count > 0).then_some(name.as_str())
        }
        None => None,
    };
    // Вопрос 3 с различением: стопка нужного КАЛИБРА есть, но имя журнала не совпадает — `ForeignMagazine`; калибра нет вовсе — `NoStackOfCaliber`. У безжурнального ствола годится любая стопка калибра.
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

/// ENABLE-предикат `GameFormDetail::ReloadButtonSelector`, `sub_566AD0`: может ли тело
/// перезарядиться (обёртка над [`reload_blocker`]). Порядок вопросов оригинала:
///
/// 1. `sub_516A10(storage, 1)`: АКТИВНЫЙ предмет, если оружие; пусто — `false`.
/// 2. Обойма ЕСТЬ и счётчик дошёл до [`crate::logic::items::WeaponInfo::magazine_capacity`] — `false`
///    (тестируется существование, не счёт: пустая обойма существует, `AmmoDec` ставит ноль через
///    `sub_51FA60`).
/// 3. Обход группы `8`, маска типов `2` (слот 1 до конца, [`Group::Everything`]) через
///    `compatible_stacks`: первая подходящая стопка — `true`, если обоймы нет; иначе только когда
///    её `sys_name` равен имени заряженного патрона (`sub_537F80` = `lea eax,[ecx+8]`, строки по
///    длине и `char_traits::compare`).
/// 4. Ничего — `false`.
///
/// ОТСТУПЛЕНИЕ: оружие с обоймой, которую порт не считает (`rounds == None` при `ammo == Some`,
/// двухаргументное `weapon(name, ammo)`), отказывается здесь и в [`reload`] (89 из 92 вызовов дают
/// три аргумента). Оружие называется СЛОТОМ ([`crate::level::scene::GameScene::active_item_slot`]):
/// `sub_516A10(storage, 1)` — активный по классу оружия, равный рукам, пока флаг быстрого доступа
/// опущен.
#[must_use]
pub fn can_reload(inventory: &Inventory<Carried>, tables: &ItemTables, slot: usize) -> bool {
    reload_blocker(inventory, tables, slot).is_none()
}

/// ДЕЙСТВИЕ перезарядки, `sub_568A90`: перенести патроны из инвентаря в оружие. Очки хода
/// ([`reload_affordable`] и безусловное списание после) — вызывающему.
///
/// Цикл `sub_568A90` по тому же обходу группы `8`/маски `2`, что [`can_reload`], для каждой
/// подходящей стопки:
///
/// * та же обойма (сравнение `sys_name`): `new = min(capacity, loaded + stack)`, разница из стопки;
///   пустая стопка убирается (`sub_51F670`, затем виртуальный `(this)(1)`), частичная остаётся;
/// * обойма ДРУГОГО патрона: стопка пропускается;
/// * БЕЗ обоймы: стопка больше ёмкости РАСЩЕПЛЯЕТСЯ (`sub_537C20()[+32]` делает свежий предмет
///   ровно на `capacity`, он — обойма), не больше — переносится ЦЕЛИКОМ.
///
/// После стопки цикл останавливается, когда обойма полна: одно нажатие может вычерпать несколько
/// стопок. Числа идут через `sub_544DC0` (зажим [`crate::logic::items::AmmoInfo::stack_cap`], на данных не
/// срабатывает). Обойма порта — пара `(name, count)` на [`Carried::Weapon`], «другой патрон» может
/// только пропускать; стопка без счёта пропускается (107 из 107 `ammo(...)` дают оба аргумента).
/// `None`: нет оружия в `weapon_slot` (АКТИВНЫЙ предмет, не скан рук), нет строки, нет счёта обоймы
/// или нечего брать.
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
        } => (
            weapon.clone(),
            // Журнал с нулём патронов не существует (см. `reload_blocker`).
            ammo.clone()
                .zip(*rounds)
                .filter(|(_name, count)| *count > 0),
        ),
        _ => return None,
    };
    // `Some(name)` без счёта — обойма без счёта, которую `can_reload` отклоняет; `zip` выше превратил бы её в `None` («обоймы нет вовсе») и перенёс целую стопку в возможно уже заряженный ствол.
    if magazine.is_none() {
        if let Some(Carried::Weapon {
            ammo: Some(_),
            rounds: None,
            ..
        }) = inventory.slot(weapon_slot)
        {
            return None;
        }
    }
    let record = tables.weapons.get(weapon_name.as_str())?;
    let capacity = record.magazine_capacity();
    let before = magazine.as_ref().map_or(0, |(_name, count)| *count);
    // Обход фиксируется ДО первой записи: безопасно, потому что убранный предмет оставляет слот пустым, а не сдвигает следующие (`Inventory::take`); итератор оригинала так же продвигается до касания элемента (`sub_513B40` раньше разыменования).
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
        // Собственная остановка оригинала внизу цикла: обойма, дошедшая до ёмкости, кончает проход; меньшая идёт к следующей стопке.
        if let Some((_name, count)) = &magazine {
            if *count != 0 && *count >= capacity {
                break;
            }
        }
    }

    // «Ничего не двинулось» даёт `None`, не пустой успех. У оригинала такого ответа нет, но `sub_568A90` входится только за `sub_566AD0`, исключившим нулевой перенос (обойма на ёмкости); вызывающий без предиката получит отчёт, на который можно реагировать.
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

/// Гейт очков хода `sub_568A90`, отдельно: чтобы вызывающий с балансом тела мог спросить.
///
/// ```text
/// v53 = sub_5C3800();                      // "no enemy is visible" -- see GameScene::combat_mode
/// v4  = sub_5B23E0(sub_516680(v1));        // the unit's current move points
/// v6  = sub_537F50(sub_5164E0(v2));        // the weapon's price
/// if (v4 < v6 && v53 == 0) { ... "aui_no_movepnts" ...; return; }
/// sub_518DF0(sub_516680(v1), -v6);         // and the debit runs unconditionally
/// ```
///
/// Отказ требует ОБА: нехватку очков И бой. Вне боя перезарядка идёт при любом балансе, **но
/// списание всё равно идёт**. `str_res.txt`: `aui_no_movepnts` = «Не хватает ходов!». Цена —
/// `WeaponInfo+0xF4` (`0x00537F50: mov eax,[ecx+0xF4]; ret`, парсер `sub_5401D0`, колонка
/// `mp2reload`, подсказка `sub_53AFE0` `tp_mp2reload`, [`crate::logic::items::WeaponInfo::mp_to_reload`]).
/// Гипотеза: `sub_5C3800` = «врагов не видно» унаследовано, здесь не передизассемблировано (как
/// `GameScene::combat_mode`: `in_combat` = `sub_5C3800() == 0`).
#[must_use]
pub const fn reload_affordable(current_mp: i32, mp_to_reload: i32, in_combat: bool) -> bool {
    !(current_mp < mp_to_reload && in_combat)
}

/// «Есть ли граната в РУКАХ этого бойца»: слот `3`, и только. Функции оригинала за ним больше нет; бросок идёт через активный предмет с маской `772`
/// (`GameScene::throw_item_slot_of`, `ThingThrowManager`); остался узкий вопрос про [`Group::Hands`] для гейта `-give` и тестов броска. Рантайм его не зовёт,
/// новый потребитель в боевом пути вернул бы то же расхождение.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn grenade_slot(inventory: &Inventory<Carried>) -> Option<usize> {
    inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| matches!(item, Carried::Grenade(_)).then_some(slot))
}

/// Первая аптечка тела как `(слот, заряд)`, обход как у `sub_582180`: [`Group::Everything`], слот 1 до конца по порядку.
///
/// Гипотеза: Из какого кармана тянет оригинал, не установлено: `sub_5B4490` (всегда включённый путь импланта, [`crate::logic::treatment`]) берёт предмет из названного слота по маске типа, а как выбирает кнопка аптечки
/// интерфейса, не прослежено. Обход всех карманов по порядку слотов — выбор порта и единственный порядок, которым пользуется оригинал в этом модуле.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn medikit_slot(inventory: &Inventory<Carried>) -> Option<(usize, Option<i32>)> {
    inventory
        .iter_group(Group::Everything)
        .find_map(|(slot, item)| match item {
            Carried::Medikit { charge, .. } => Some((slot, *charge)),
            _ => None,
        })
}

/// Записать остаток заряда аптечки после [`crate::logic::treatment::treat`]; `false` для слота с чем-то другим, чтобы другой предмет не стал молча потраченной аптечкой.
pub fn set_medikit_charge(inventory: &mut Inventory<Carried>, slot: usize, charge: i32) -> bool {
    match inventory.slot_mut(slot) {
        Some(Carried::Medikit { charge: stored, .. }) => {
            *stored = Some(charge);
            true
        }
        _ => false,
    }
}
