//! Что тело на самом деле НОСИТ в рантайме: владеющее зеркало [`super::inventory::ItemInstance`].
//!
//! [`super::loadout::equip`] разворачивает семь колонок имён строки спавна в `Inventory<ItemInstance<'a>>`, где каждый вариант ЗАИМСТВУЕТ запись из
//! [`super::items::ItemTables`]: для разового разбора верно, для живой игры нет (сцена должна владеть и таблицами, и телами, а заимствование
//! из соседнего поля той же структуры в Rust не выразить). Поэтому носимый предмет хранит `sys_name`, и держатель при нужде ищет запись заново;
//! имена — ключи самих таблиц, поиск точен и не уплывает. Цена — один поиск в карте на использование.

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

/// Класс предмета: `*(ThingInfo + 0x14)`, геттер `sub_4FB390` (`0x4FB390`: `mov eax,[ecx+0x14]; ret`), и МАСКИ, которыми его спрашивают.
///
/// Класс однобитный, битов одиннадцать, все сняты дизассемблером с конструкторов `*Info` (`push <imm>` перед `call 0x535240`, пишущим третий аргумент в
/// `[edi+0x14]`). Полнота подтверждена независимо: в `.rdata` подряд ровно одиннадцать имён вещей (`0x691CA4..0x691D28`), а фабрика `sub_536820` — `switch`
/// по этим одиннадцати значениям с `CasusImprovisus` в `default`.
///
/// Шесть битов живут в [`slots::kind`] и берутся оттуда (источник истины один); пять (`32`, `128`, `256`, `512`, `1024`) закрыты только этой разведкой.
/// ОТСТУПЛЕНИЕ: [`slots::kind_of`] для КЛЮЧА и записи энциклопедии отвечает `Handheld` (`256`); здесь ключ — свой бит `128`, и в руки он не идёт.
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
    pub const MEDIKIT: i32 = 32;
    /// `MoneyInfo` (`0x534EE0`): деньги.
    pub const MONEY: i32 = kind::MONEY;
    /// `KeyInfo` (`0x534D60: push 0x80`): ключ. В переборе быстрого доступа не участвует и в руки не берётся: ключ ищет отдельный автоматический проход
    /// `sub_566F50` (`sub_520630(боец, it, 8, 128)`, строки `gf_need_key` / `gf_key_used`), у порта его нет.
    pub const KEY: i32 = 128;
    /// `CameraInfo` (`0x534A40: push 0x100`): камера.
    pub const CAMERA: i32 = 256;
    /// `ShieldInfo` (`0x535160: push 0x200`): щит.
    pub const SHIELD: i32 = 512;
    /// `ScannerInfo` (`0x535070: push 0x400`): сканер/прибор с выключателем.
    pub const SCANNER: i32 = 1024;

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

    /// Собрать предмет из одного `sys_name` и ТАБЛИЦЫ, где имя нашлось (путь к [`Carried`], когда `item_sets.txt`-скрипта не было).
    ///
    /// ОТСТУПЛЕНИЕ: отладочный шов порта, у оригинала его нет. Движок всегда приходит к предмету через вызов скрипта (`weapon(...)`, `grenade(...)`,
    /// `medikit(...)`), и вызов сам называет вид, поэтому [`Carried::from_instance`] ничего не выводит. Единственный вызывающий — флаг `-give`
    /// (`crate::level::scene::load_population`) с одним именем и [`ItemKind`] из [`super::hold::resolve`], вид выводится из таблицы.
    ///
    /// [`ItemKind::Equipment`] кроет пять вариантов сразу (отдельных колонок в `equipment.txt` нет) и делится колонкой `type`. На данных игры это один-в-один с
    /// вызовами `item_sets.txt` (все 22 вызова `implant`/`camera`/`shield`/`scanner`/`medikit`), кроме двух `medic`-рядов (`metabolism_accelerator`,
    /// `auto_medikit`), которые там заданы ещё и как `implant(...)`: шов отдаёт их аптечкой, для отладочного флага безвредно. `None`, когда таблица имени не
    /// несёт, и для 28 рядов `type = -` (ключи, кейсы, блокнот, квестовый кристалл).
    ///
    /// Оружие выдаётся ПУСТЫМ (`ammo`/`rounds` = `None`): `weapons.txt` не называет боеприпас, патрон подбирается по `caliber` ([`super::items::WeaponInfo`]).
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
    /// таблиц и на `fiery_grenade` отвечает `Ammo` ([`super::hold::resolve`]), а вариант знает точно (его поставил вызов скрипта). Нужно всякому, кому нужны
    /// `hold_model`/`hold_type`: [`super::hold::resolve_as`] требует таблицу. `None` для [`Carried::Money`], [`Carried::Info`] и [`Carried::Key`].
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
/// Белый список группы 3 — шесть сравнений подряд по `0x52D12D` [ДИЗ]: `{1 оружие, 4 граната, 32 аптечка, 256 камера, 512 щит, 1024 сканер}`; деньги (`64`)
/// отсекаются до таблицы переходов для любой группы. Патроны, импланты, броня, деньги и ключи в перебор не попадают; сама маска шага курсора `2047` пропускает всё.
/// Предикат взят у [`slots::group_accepts_kind`] (тот же `sub_52D0E0`); `helmet` для группы 3 не читается.
#[must_use]
pub fn fits_in_hands(item: &Carried) -> bool {
    slots::group_accepts_kind(item.class_bit(), Group::Hands.code(), false)
}

/// Владеющая копия инвентаря всего разобранного снаряжения слот в слот; позиции сохраняются (оружие остаётся в слоте, куда его положил `equip`).
///
/// Без [`Inventory::grow_to`] функция теряла ВЕСЬ рюкзак: [`Inventory::new`] даёт ровно [`super::death::FIXED_SLOTS`] = 22 слота, рюкзак с 22-го растёт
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
pub fn weapon_in_hands<'a>(
    inventory: &Inventory<Carried>,
    tables: &'a ItemTables,
) -> Option<&'a WeaponInfo> {
    weapon_in_hands_with_ammo(inventory, tables).map(|(weapon, _ammo)| weapon)
}

/// Оружие в руках И заряженный в него патрон. Нужны оба: базовый урон выстрела `weapon.basic_damage + ammo.basic_damage`, а ТИП берётся от патрона
/// ([`super::damage::shot_slots`]). Патрон `None`, если у оружия нет имени патрона или строки в `ammunition.txt` больше нет (истина в таблице).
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

/// СЛОТ, из которого стреляет тело, и сколько патронов в нём заряжено: слот нужен, чтобы записать обойму назад ([`spend_rounds`]), а заимствование таблиц через
/// мутацию не удержать. Какой предмет считается — как у [`weapon_in_hands`]; боевые пути берут слот АКТИВНОГО предмета, а эта осталась вопросом «что физически в руках» для тестов и рук ИИ.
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

/// `ShootManagerDetails::AmmoDec` (`sub_5BA990`): счётчик обоймы = `current - count`. Пол оригинальный: сеттер `sub_51FA60` это
/// `v5 = 0; if (a2 > 0) v5 = a2; *(this + 17) = v5;`, перерасход оставляет ноль. Возврат: остаток, `None` для слота без оружия или оружия без счётчика ([`super::shot::rounds_per_pull`]).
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

/// Загрузить обойму напрямую, без правил ([`spend_rounds`], [`reload`]): нужно тесту и восстановлению из сейва; в игре этого нет, загрузчик оригинала `sub_568A90` воспроизведён [`reload`].
/// `false` для слота не с оружием.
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

/// Все стопки патронов, которые оружие может принять, по порядку слотов: `sub_52D030`, фильтр, через который идут обходы группы `8`/маски `2` обеих функций `sub_566AD0` и `sub_568A90`.
///
/// Доказано декомпилятором и дизассемблером. `sub_52D030(a1, a2)`:
///
/// ```text
/// if (info(a1)[+0x14] == 2 && info(a2)[+0x14] == 1 && sub_537850(info(a1)) == sub_537860(info(a2)))
///     return true;
/// return sub_528780(a2, a1);          // the SAME body, with the two arguments swapped
/// ```
///
/// `sub_528780` — тот же первый тест, написанный заново байт в байт: пара проверяется в обоих порядках, предикат симметричен (разведка оставляла «fallback `sub_528780` не разобран»: это не второе правило, а то же зеркально).
/// Геттеры: `0x00537850: fld [ecx+0x80]` и `0x00537860: fld [ecx+0x94]`: `caliber` записи `ammunition.txt` и `weapons.txt` (смещения парсеров, закреплены в
/// [`super::items::AmmoInfo::stack_cap`] и [`super::items::WeaponInfo::magazine_capacity`]). Совместимость — равенство калибров и ничего больше (ни «типа» патрона, ни белого списка).
/// Сравнение float точное, как у оригинала (`fld`/`fcompp`, без эпсилон); обе стороны парсятся из одних и тех же написаний с одним знаком (`0.4`, `1.1`, `2.0`, ...).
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
/// порт называет причину в отладочном выводе [`crate::level::scene::GameScene::reload_body`] (живой баг: «трофейный ствол с чужим пустым журналом: E молчит»).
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
            Some(name.as_str())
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

/// ENABLE-предикат `GameFormDetail::ReloadButtonSelector`, `sub_566AD0`: может ли тело перезарядиться сейчас (обёртка над [`reload_blocker`]).
///
/// Доказано декомпилятором, порядок вопросов оригинала:
///
/// 1. `sub_516A10(storage, 1)`: АКТИВНЫЙ предмет, если это оружие; ничего в руках — `false`.
/// 2. Если у оружия ЕСТЬ обойма и счётчик дошёл до [`super::items::WeaponInfo::magazine_capacity`] — `false`. Тестируется существование обоймы, не счёт:
///    опустошённая обойма существует (`AmmoDec` ставит ноль через `sub_51FA60` и ничего не уничтожает), расстрелянный ствол идёт дальше.
/// 3. Обход группы `8` с маской типов `2` (все боеприпасы, слот 1 до конца, [`Group::Everything`]) через [`compatible_stacks`]. Первая подходящая стопка отвечает
///    `true`, если обоймы нет; иначе `true`, только когда её `sys_name` равен имени заряженного патрона (строки сравниваются: `sub_537F80` = `lea eax,[ecx+8]`,
///    по длине и `char_traits::compare`, не по указателю).
/// 4. Ничего не подошло: `false`.
///
/// ОТСТУПЛЕНИЕ: оружие, чью обойму порт считать не может (`rounds == None` при `ammo == Some`, двухаргументное `weapon(name, ammo)` скрипта), отказывается и здесь, и в [`reload`]:
/// у оригинала число всегда есть, шаг 2 без него не спросить, а `0` дозарядил бы возможно полную, `capacity` отказал бы возможно пустой. В `item_sets.txt` так заданы не все: 89 из 92 вызовов
/// оружия дают три аргумента, остальные одно имя.
///
/// Оружие называется СЛОТОМ, а не ищется в руках: шаг 1 оригинала, `sub_516A10(storage, 1)`, — АКТИВНЫЙ предмет по классу оружия, который равен рукам, лишь пока флаг быстрого доступа опущен
/// ([`crate::level::scene::GameScene::active_item_slot`]). Слот с не оружием или оружием без строки в таблице отвечает `false`.
#[must_use]
pub fn can_reload(inventory: &Inventory<Carried>, tables: &ItemTables, slot: usize) -> bool {
    reload_blocker(inventory, tables, slot).is_none()
}

/// ДЕЙСТВИЕ перезарядки, `sub_568A90`: перенести патроны из инвентаря в оружие. Только половина патронов; очки хода ([`reload_affordable`] и безусловное списание после)
/// остаются вызывающему, у которого баланс тела.
///
/// # Что передвигает одно нажатие (не «обойму» и не «стопку»)
///
/// Доказано декомпилятором (`sub_568A90`, по операторам). Цикл по тому же обходу группы `8`/маски `2`, что просматривает [`can_reload`], и для каждой подходящей стопки:
///
/// * оружие уже держит обойму ТОГО ЖЕ патрона (сравнение `sys_name` строками): `new = min(capacity, loaded + stack)`, разница берётся из стопки, стопка в ноль убирается
///   из инвентаря (`sub_51F670`, затем виртуальный `(this)(1)`: уничтожение), частично опустошённая остаётся с остатком;
/// * оружие держит обойму ДРУГОГО патрона: стопка пропускается целиком (обоймы не меняются), идёт следующая;
/// * оружие БЕЗ обоймы: стопка больше ёмкости РАСЩЕПЛЯЕТСЯ (фабрика `sub_537C20()[+32]` делает свежий предмет того же патрона ровно на `capacity`, он становится обоймой, в
///   исходной остаток); стопка не больше ёмкости переносится в оружие ЦЕЛИКОМ и уходит из инвентаря.
///
/// После каждой стопки цикл останавливается, если обойма дошла до ёмкости, иначе идёт дальше: одно нажатие может вычерпать несколько стопок и заполняет до ёмкости, а не «до одной обоймы».
/// Каждое записанное число идёт через `sub_544DC0`, зажимающий по [`super::items::AmmoInfo::stack_cap`]; зажим воспроизведён и на данных игры не срабатывает.
///
/// Намеренно не моделируется: обойма у порта пара значений, не объект (`(name, count)` на оружии, [`Carried::Weapon`]), так что ветка «другой патрон» может только пропускать, как и оригинал;
/// стопка без счёта (`count == None`) пропускается по тому же основанию, что у [`can_reload`] (107 из 107 вызовов `ammo(...)` дают оба аргумента).
///
/// `None`, когда ничего не двинулось: в `weapon_slot` нет оружия, оружие без строки, обойма без счёта или нечего брать. `weapon_slot` — слот АКТИВНОГО предмета, не скан рук.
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
    // `Some(name)` без счёта — обойма без счёта, которую `can_reload` отклоняет; `zip` выше превратил бы её в `None` («обоймы нет вовсе») и перенёс целую стопку в возможно уже заряженный ствол.
    if magazine.is_none() {
        if let Some(Carried::Weapon { ammo: Some(_), .. }) = inventory.slot(weapon_slot) {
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
/// Доказано дизассемблером и декомпилятором. Функция открывается:
///
/// ```text
/// v53 = sub_5C3800();                      // "no enemy is visible" -- see GameScene::combat_mode
/// v4  = sub_5B23E0(sub_516680(v1));        // the unit's current move points
/// v6  = sub_537F50(sub_5164E0(v2));        // the weapon's price
/// if (v4 < v6 && v53 == 0) { ... "aui_no_movepnts" ...; return; }
/// sub_518DF0(sub_516680(v1), -v6);         // and the debit runs unconditionally
/// ```
///
/// Отказ требует ОБА члена: нехватки очков И боя. Вне боя проверка пропускается и перезарядка идёт при любом балансе, **но списание ниже всё равно идёт**: вызывающий
/// вычитает цену при каждом успехе. `str_res.txt`: `aui_no_movepnts` = «Не хватает ходов!». Цена — `WeaponInfo+0xF4` (`0x00537F50: mov eax,[ecx+0xF4]; ret`), парсер
/// `sub_5401D0` берёт её из колонки `mp2reload`, подсказка `sub_53AFE0` печатает по ключу `tp_mp2reload` = «О.Х. на перезарядку:» ([`super::items::WeaponInfo::mp_to_reload`]).
///
/// Гипотеза: Чтение `sub_5C3800` как «врагов не видно» унаследовано и для этого места не передизассемблировано; это тот же флаг, что несёт `GameScene::combat_mode`
/// (`in_combat` = `sub_5C3800() == 0` = проверка кусается).
#[must_use]
pub const fn reload_affordable(current_mp: i32, mp_to_reload: i32, in_combat: bool) -> bool {
    !(current_mp < mp_to_reload && in_combat)
}

/// «Есть ли граната в РУКАХ этого бойца»: слот `3`, и только. Функции оригинала за ним больше нет; бросок идёт через активный предмет с маской `772`
/// (`GameScene::throw_item_slot_of`, `ThingThrowManager`); остался узкий вопрос про [`Group::Hands`] для гейта `-give` и тестов броска. Рантайм его не зовёт,
/// новый потребитель в боевом пути вернул бы то же расхождение.
#[must_use]
pub fn grenade_slot(inventory: &Inventory<Carried>) -> Option<usize> {
    inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| matches!(item, Carried::Grenade(_)).then_some(slot))
}

/// Первая аптечка тела как `(слот, заряд)`, обход как у `sub_582180`: [`Group::Everything`], слот 1 до конца по порядку.
///
/// Гипотеза: Из какого кармана тянет оригинал, не установлено: `sub_5B4490` (всегда включённый путь импланта, [`super::treatment`]) берёт предмет из названного слота по маске типа, а как выбирает кнопка аптечки
/// интерфейса, не прослежено. Обход всех карманов по порядку слотов — выбор порта и единственный порядок, которым пользуется оригинал в этом модуле.
#[must_use]
pub fn medikit_slot(inventory: &Inventory<Carried>) -> Option<(usize, Option<i32>)> {
    inventory
        .iter_group(Group::Everything)
        .find_map(|(slot, item)| match item {
            Carried::Medikit { charge, .. } => Some((slot, *charge)),
            _ => None,
        })
}

/// `sub_516A10(info, 32)`: АКТИВНЫЙ предмет по маске 32 как `(слот, заряд)`.
///
/// Ветка быстрого доступа (`+72 == 1`, курсор `UsualFastAccessStrategy`) у порта не моделируется ни для кого: сторона ИИ в неё не попадает (флаг ставит игрок), а курсора
/// быстрого доступа у порта нет; откат «курсор пуст -> слот рук» и ветка «не игрок -> слот рук» совпадают. Поэтому активный предмет здесь всегда слот РУК, аптечка в кармане/рюкзаке не активна.
#[must_use]
pub fn active_medikit_slot(inventory: &Inventory<Carried>) -> Option<(usize, Option<i32>)> {
    inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| match item {
            Carried::Medikit { charge, .. } => Some((slot, *charge)),
            _ => None,
        })
}

/// ≙ `sub_516A10(info, 32)`: «в РУКЕ предмет класса 32», то есть аптечка.
///
/// Не то же, что [`medikit_slot`]: тот обходит весь инвентарь («есть ли аптечка вообще», кнопка лечения); курсорная развилка `10 Treatment : 7 Attack` (`0x5733ED`, безветочный
/// `neg/sbb/and 3/add 7`) читает `info` предмета, уже выбранного цепочкой `0x5733DE`, то есть руки. Здесь стоял `medikit_slot`, и боец с аптечкой на колене отвечал «лечу» на `Ctrl`+клик, держа пистолет.
///
/// Гипотеза: «класс 32 == аптечка» — допущение порта: бит 32 в четвёрке недоказанных ([`super::slots`], «Биты типа»).
#[must_use]
pub fn holds_treatment_item(inventory: &Inventory<Carried>) -> bool {
    inventory
        .iter_group(Group::Hands)
        .any(|(_, item)| matches!(item, Carried::Medikit { .. }))
}

/// Записать остаток заряда аптечки после [`super::treatment::treat`]; `false` для слота с чем-то другим, чтобы другой предмет не стал молча потраченной аптечкой.
pub fn set_medikit_charge(inventory: &mut Inventory<Carried>, slot: usize, charge: i32) -> bool {
    match inventory.slot_mut(slot) {
        Some(Carried::Medikit { charge: stored, .. }) => {
            *stored = Some(charge);
            true
        }
        _ => false,
    }
}
