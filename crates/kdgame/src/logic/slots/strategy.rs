//! Стратегии слотов: определения, привязки, приём предмета, слияние стопок.

use super::*;

// Стратегии и декораторы

/// Шесть КОНКРЕТНЫХ стратегий `DragDropManagerDetails::*` — не восемь, как считал роадмап.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrategyKind {
    /// `0x697A80`, объект `0x14` байт. Голова, колени, рюкзак.
    Human,
    /// `0x697B10`.
    Body,
    /// `0x697AAC`.
    Implant,
    /// `0x697AD8` + вторичная `0x697B04` (`EntityObserver` по смещению `+20`), объект `0x18`.
    Hands,
    /// `0x6979EC`, 9 слотов — слота `CanAccept` у неё НЕТ ВОВСЕ.
    Ground,
    /// `0x697B3C`, 9 слотов — тоже без `CanAccept`.
    Market,
}

impl StrategyKind {
    /// Есть ли у стратегии слот 9 (`CanAccept`). У земли и прилавка его нет: положить туда можно
    /// что угодно.
    #[must_use]
    pub const fn checks_acceptance(self) -> bool {
        !matches!(self, StrategyKind::Ground | StrategyKind::Market)
    }

    /// Слот 6 (`AutoPlace`, быстрый перенос): у земли и прилавка это `sub_43D2D0`, то есть
    /// `return 0`.
    #[must_use]
    pub const fn can_auto_place(self) -> bool {
        !matches!(self, StrategyKind::Ground | StrategyKind::Market)
    }
}

/// Пять декораторов — роадмап знал четыре и забыл `UnloadingDecorator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decorator {
    /// `0x6978E0` — прозрачный форвардер, все восемь слотов заполнены (не абстрактный).
    Plain,
    /// `0x6979A4` — два звука: `+8` при взятии, `+12` при укладке.
    UsualSound,
    /// `0x6979C8` — один звук `+8`, объект 12 байт.
    GroundSound,
    /// `0x694CF4` — торговля: подменяет слоты 0, 2, 3, 4, 5, 7 (цена, деньги, `ShopFormImp`).
    MarketSlot,
    /// `0x697904` — разрядить оружие при укладке. Отличается от [`Decorator::Plain`] ровно одним
    /// слотом (3: `sub_5B23C0` вместо `sub_5B23B0`) и реально висит на слоте рук на ОБОИХ экранах.
    Unloading,
}

/// Одна строка таблицы фабрики `sub_5B0980`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrategyDef {
    /// Аргумент фабрики, `1..=9`.
    pub id: u8,
    pub kind: StrategyKind,
    /// Поле `+12`, `SlotId()` (слот 1 стратегии).
    pub slot_id: i32,
    /// Поле `+16`, код группы хранилища — буквально [`Group::code`]. `None` у земли и прилавка:
    /// их объекты на 4 байта короче и такого поля не имеют.
    pub group: Option<Group>,
    /// Декоратор, который навешивает САМА фабрика.
    pub decorator: Decorator,
    /// Индексы записей звуковой таблицы `sub_67C780` (28 записей, шаг 20 байт от `0x705DB8`
    /// до `0x705FE8`, снято 2026-09-25): «взять» и «положить». У всех девяти стратегий пара
    /// полная — земля включительно (10,11).
    pub sounds: (i32, Option<i32>),
}

/// `sub_5B0980` (`0x5B0980`) — фабрика стратегий: `id` в стратегию, группу и звуки.
///
/// ⚠️ **`BodySlotStrategy` получает `SlotId = 8`, а не 2.** `0x5B09DF`:
/// `mov dword ptr [eax+0xC], 8` / `mov dword ptr [eax+0x10], 2` — это в образе, а не глюк
/// Hex-Rays, и порт обязан это повторить: совпадающий `SlotId` у брони и имплантов означает, что
/// `sub_5B2400` для предмета из брони вернёт «8», а от этого зависит ПЕРВЫЙ аргумент
/// [`can_take`] («предмет с земли?»). «Починить» его — значит разойтись с игрой.
#[must_use]
pub fn strategy_for_id(id: u8) -> Option<StrategyDef> {
    let def = match id {
        1 => StrategyDef {
            id,
            kind: StrategyKind::Human,
            slot_id: 1,
            group: Some(Group::Head),
            decorator: Decorator::UsualSound,
            sounds: (0, Some(1)),
        },
        2 => StrategyDef {
            id,
            kind: StrategyKind::Body,
            slot_id: 8, // НЕ 2 -- см. doc-комментарий
            group: Some(Group::Body),
            decorator: Decorator::UsualSound,
            sounds: (2, Some(3)),
        },
        3 => StrategyDef {
            id,
            kind: StrategyKind::Hands,
            slot_id: 3,
            group: Some(Group::Hands),
            decorator: Decorator::UsualSound,
            sounds: (4, Some(5)),
        },
        4 => StrategyDef {
            id,
            kind: StrategyKind::Human,
            slot_id: 4,
            group: Some(Group::KneeLeft),
            decorator: Decorator::UsualSound,
            sounds: (6, Some(7)),
        },
        5 => StrategyDef {
            id,
            kind: StrategyKind::Human,
            slot_id: 5,
            group: Some(Group::KneeRight),
            decorator: Decorator::UsualSound,
            sounds: (6, Some(7)),
        },
        6 => StrategyDef {
            id,
            kind: StrategyKind::Ground,
            slot_id: 6,
            group: None,
            decorator: Decorator::GroundSound,
            // Пара фабрики (10,11) по §2.6. W1: сам GroundSoundDecorator cue-таблицей не
            // играет (его слоты 5/7 sub_5B0F80/sub_5B12C0 зовут слот +16 ЧУЖОГО объекта из
            // поля +8, не sub_558BF0), пару потребляют сценовые обработчики земли —
            // logic_sounds.rs, док-комментарий модуля.
            sounds: (10, Some(11)),
        },
        7 => StrategyDef {
            id,
            kind: StrategyKind::Market,
            slot_id: 7,
            group: None,
            decorator: Decorator::UsualSound,
            sounds: (12, Some(13)),
        },
        8 => StrategyDef {
            id,
            kind: StrategyKind::Implant,
            slot_id: 8,
            group: Some(Group::Implants),
            decorator: Decorator::UsualSound,
            sounds: (14, Some(15)),
        },
        9 => StrategyDef {
            id,
            kind: StrategyKind::Human,
            slot_id: 9,
            group: Some(Group::Backpack),
            decorator: Decorator::UsualSound,
            sounds: (16, Some(17)),
        },
        _ => return None,
    };
    Some(def)
}

/// `sub_5892F0` (`InventoryFormImp3::ctor`), часть: строка `InventorySlots.txt` → `id` фабрики
/// и дополнительный декоратор, который вешает уже ЭКРАН, а не фабрика.
///
/// Индекс — номер строки ДАННЫХ (заголовок не считается), тот же, которым `sub_5B2690`
/// индексирует вектор стратегий `DragDropManager+32`.
pub const INVENTORY_SLOT_BINDINGS: [(&str, u8, Option<Decorator>); 8] = [
    ("S_GROUND", 6, None),
    ("S_BACKPACK", 9, None),
    ("S_KNEE_LEFT", 4, None),
    ("S_KNEE_RIGHT", 5, None),
    ("S_HANDS", 3, Some(Decorator::Unloading)),
    ("S_BODY", 2, None),
    ("S_IMPLANT", 8, None),
    ("S_HEAD", 1, None),
];

/// `sub_586EA0` (`ShopFormImp::ctor`), часть: то же для `TradeSlots.txt`. Всё сдвинуто на `+1`,
/// строка 0 — прилавок.
pub const TRADE_SLOT_BINDINGS: [(&str, u8, Option<Decorator>); 9] = [
    ("S_TRADE", 7, Some(Decorator::MarketSlot)),
    ("S_GROUND", 6, None),
    ("S_BACKPACK", 9, None),
    ("S_KNEE_LEFT", 4, None),
    ("S_KNEE_RIGHT", 5, None),
    ("S_HANDS", 3, Some(Decorator::Unloading)),
    ("S_BODY", 2, None),
    ("S_IMPLANT", 8, None),
    ("S_HEAD", 1, None),
];

/// Слот 9 стратегии: `sub_5B0720` (`CommonSlotStrategy::CanAccept`) и `sub_5B06C0`
/// (`BodySlotStrategy::CanAccept`) — что стратегия делает с кодом, который вернул [`can_take`].
///
/// Три разных поведения, все прочитаны дизассемблером:
///
/// * [`StrategyKind::Ground`] и [`StrategyKind::Market`] слота 9 **не имеют вовсе** — положить
///   туда можно что угодно, `can_take` даже не зовётся.
/// * [`StrategyKind::Body`] (`0x5B06EE`: `cmp eax,8; je` / `cmp eax,7; jne`) **глотает коды 7 и
///   8** — возвращает «можно» вместо отказа.
/// * Остальные (`sub_5B0720`) принимают только [`Refusal::None`].
#[must_use]
pub fn strategy_accepts(strategy: StrategyKind, refusal: Refusal) -> bool {
    match strategy {
        StrategyKind::Ground | StrategyKind::Market => true,
        StrategyKind::Body => matches!(
            refusal,
            Refusal::None | Refusal::CannonSpacesuit | Refusal::SpacesuitCannon
        ),
        _ => refusal.allowed(),
    }
}

// Слипание стопок и совместимость патрона со стволом

/// Что стало со стопками после `sub_5B2F50`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Merge {
    /// **То, что вернул оригинал.** `true` — источник влез целиком и вызывающий его уничтожает;
    /// `false` — либо слияния не было, либо оно было ЧАСТИЧНЫМ. Отличить второе от первого можно
    /// по [`Merge::changed`].
    pub consumed: bool,
    /// Новый счётчик источника.
    pub source: i32,
    /// Новый счётчик приёмника.
    pub dest: i32,
    /// Изменился ли хоть один счётчик. Это НЕ то, что возвращает оригинал, — это то, чего
    /// вызывающему не хватает, чтобы не потерять частичное слияние.
    pub changed: bool,
}

/// `sub_5B2F50` (`0x5B2F50`) — слить стопку `source` в стопку `dest`.
///
/// ```text
/// if kind(src) != 2 || kind(dst) != 2 : return 0        // только боеприпасы
/// if name(src) != name(dst)           : return 0        // sub_403FE0 над sub_537F80
/// cap = sub_53BB60(srcInfo)                             // [info+0x78] -- ёмкость стопки
/// if count(dst) >= cap                : return 0
/// free = cap - count(dst)
/// if free >= count(src) : count(dst) += count(src); notify(dst);            return 1
/// else                  : count(dst)  = cap; count(src) -= free;
///                         notify(dst); notify(src);                        return 0
/// ```
///
/// ⚠️ **Возврат `0` при частичном слиянии не значит «ничего не произошло»**: оба предмета уже
/// изменены (`0x5B3033`), и вызывающий (`sub_5B1530`) уходит в ветку «положить остаток в сетку»
/// (`sub_5B0650`). Это ровно та ловушка, на которой легко ошибиться при портировании, поэтому
/// [`Merge::changed`] существует отдельно от [`Merge::consumed`].
///
/// ⚠️ `sub_53BB60` здесь — ЁМКОСТЬ стопки ([`super::items::AmmoInfo::stack_cap`]), а тот же адрес
/// в `sub_52CC90` — ТРЕБУЕМЫЙ ИНТЕЛЛЕКТ. Это одно смещение у разных подклассов `ThingInfo`.
#[must_use]
pub fn merge_stacks(
    source_kind: i32,
    dest_kind: i32,
    same_name: bool,
    cap: i32,
    source_count: i32,
    dest_count: i32,
) -> Merge {
    let unchanged = Merge {
        consumed: false,
        source: source_count,
        dest: dest_count,
        changed: false,
    };
    if source_kind != kind::AMMO || dest_kind != kind::AMMO || !same_name {
        return unchanged;
    }
    if dest_count >= cap {
        return unchanged;
    }
    let free = cap.wrapping_sub(dest_count);
    if free >= source_count {
        Merge {
            consumed: true,
            source: source_count,
            dest: dest_count.wrapping_add(source_count),
            changed: true,
        }
    } else {
        Merge {
            consumed: false,
            source: source_count.wrapping_sub(free),
            dest: cap,
            changed: true,
        }
    }
}

/// `sub_52D030` (`0x52D030`) — подходит ли один предмет другому как патрон стволу.
///
/// Предикат **симметричен**: первая половина проверяет `kind(a)==2 && kind(b)==1`, а вторая зовёт
/// `sub_528780(b, a)`, которая (`0x528780..0x5287E0`) байт в байт повторяет первую половину. То
/// есть «a и b — совместимая пара в ЛЮБОМ порядке».
///
/// Калибры сравниваются как есть: `ucomiss` + `lahf` + `test ah,0x44` + `jnp` — это ровно
/// `a == b` с плавающей семантикой (`NaN` не равен ничему), никакого эпсилона.
#[must_use]
pub fn ammo_fits_weapon(
    first_kind: i32,
    first_caliber: f32,
    second_kind: i32,
    second_caliber: f32,
) -> bool {
    let pair = |ammo_kind: i32, ammo: f32, gun_kind: i32, gun: f32| {
        ammo_kind == kind::AMMO && gun_kind == kind::FIREARM && ammo == gun
    };
    pair(first_kind, first_caliber, second_kind, second_caliber)
        || pair(second_kind, second_caliber, first_kind, first_caliber)
}
