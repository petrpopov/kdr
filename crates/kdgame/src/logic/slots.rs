//! M8 блок 3: инвентарь как ДВИЖОК СЛОТОВ — сетка ячеек, шесть стратегий, предикат приёма и
//! слипание стопок.
//!
//! Модель ХРАНЕНИЯ у порта уже есть целиком ([`super::death::Inventory`] + [`super::death::Group`],
//! то есть `sub_520630`/`sub_516F50`/`sub_51F670`). Здесь — всё остальное, чего не было ни в каком
//! виде: 10×10-пиксельная решётка занятости ([`Grid`]), разбор `InventorySlots.txt`/`TradeSlots.txt`
//! ([`SlotDef`]), фабрика стратегий ([`strategy_for_id`]), главный предикат приёма
//! ([`can_take`], `sub_527F80`) с восемью кодами отказа, цена подъёма в очках хода
//! ([`mp_cost`], `sub_5275C0`) и слипание стопок боеприпасов ([`merge_stacks`], `sub_5B2F50`).
//!
//! # Что здесь ДОКАЗАНО дизассемблером, а не прочитано в псевдокоде
//!
//! Разведка `docs/audit/m8/recon-slots-engine.md` дала карту; каждая формула ниже перепроверена
//! `tools/pe_disasm.py`, и три её утверждения при этом поправлены (см. «Поправки к разведке»).
//!
//! * **Ячейка = 10 пикселей.** `sub_4860E0` (`0x486129`: `lea eax,[ebx+ebx*4]; lea eax,[esi+eax*2]`)
//!   — это умножение на 10 и ничто другое. Регион виджета = `(x, y, x + 10w, y + 10h)`, поля
//!   объекта: `+4 = x`, `+8 = y`, `+0xC = width` (в ЯЧЕЙКАХ), `+0x10 = height`.
//! * **Пиксель → ячейка делится с ТРУНКАЦИЕЙ К НУЛЮ**, не с округлением вниз: `sub_485EE0`
//!   (`0x485F21`) — классическая пара `imul 0x66666667; sar edx,2; shr ecx,31; add ecx,edx`,
//!   то есть знаковое `/ 10` языка C. Отрицательная координата даёт ячейку `0`, а не `-1`.
//! * **Тип против группы** (`sub_52D0E0`) — не цепочка `if`, а таблица переходов по `0x52D16C` на
//!   девять входов; `kind == 64` (деньги) отвергается ДО неё, `group > 8` — тоже. См.
//!   [`group_accepts_kind`].
//! * **`sub_52E620` — это тот же предикат, урезанный до групп 1, 2, 3, 6** (таблица переходов
//!   `0x52E6A4`, шесть входов, группы 4/5 ведут в общий `return 0`). Разведка называла его
//!   «надеваемый ли слот», и это верно, но полезнее знать, что множества типов у него и у
//!   `sub_52D0E0` для этих четырёх групп совпадают БУКВАЛЬНО, адрес в адрес.
//! * **Требования** (`sub_52CC90`/`sub_52CC20`) — переключатели по типу, каждый геттер прочитан:
//!   `sub_53BB60 = [info+0x78]`, `sub_537F40 = [info+0x6C]`, `sub_4714D0 = [info+0x68]`,
//!   `sub_4607D0 = [info+0x84]`, `sub_537B50 = [info+0x7C]`, `sub_537F70 = [info+0x80]`.
//!   Сравнение — `setge`, то есть `стат >= нужно`, а стат берётся как `sub_516C50` =
//!   `[stats+0x48] + [stats+0x20]` (база + бонус) и `sub_516760` = `[stats+0x54] + [stats+0x2C]`.
//! * **Цена** (`sub_5275C0`) — три ветки «надеть» плюс вес с земли; `0x703F1C = 0x3F800000`,
//!   прочитано из PE, в шипнутом `unit_inv.txt` ключа `pick_up_mps_per_kg` нет.
//! * **Слипание** (`sub_5B2F50`) — частичное слияние ВОЗВРАЩАЕТ 0, уже изменив оба предмета
//!   (`0x5B3033`: `sub_544DC0(dst, cap)`, потом `sub_544DC0(src, count(src) - free)`, потом
//!   `xor al,al`). Порт обязан воспроизвести возврат, а не «починить» его.
//!
//! # Поправки к разведке (проверено дизассемблером, разведка неверна)
//!
//! 1. **`sub_527F80` пропускает проверку MP при `a1 == 2`, а НЕ при `group != 2`.** `0x527FBA`:
//!    `cmp dword ptr [ebp+8], 2` — это первый аргумент, «откуда предмет», а не группа. Разведка
//!    §4.1 шаг 2 написала «Если `group != 2`»; §4.2 при этом сама же упоминает ветку `a1 == 2`.
//!    В порте это [`Source::SkipMovePoints`].
//! 2. **`sub_52D030` во второй ветке — та же самая проверка калибров с ПЕРЕСТАВЛЕННЫМИ
//!    аргументами.** `sub_528780` (`0x528780..0x5287E0`) байт в байт повторяет первую половину
//!    `sub_52D030`. То есть предикат симметричен: «a и b — совместимая пара патрон/ствол в любом
//!    порядке». Разведка оставила `sub_528780` неопознанным вызовом.
//! 3. **Коды отказа 7 и 8 не просто «не выдаются» — в `sub_527F80` от них остался мёртвый
//!    хвост.** `0x528061..0x5280A0` открывает итератор по группе 2, читает `sub_53BC40` и
//!    `sub_514BA0` и ВЫБРАСЫВАЕТ результаты, после чего `0x5280A1` считает ровно то же заново.
//!    Это остаток вырезанной ветки, а не рабочий код; порт его не воспроизводит (он ничего не
//!    меняет), но знать о нём стоит: искать источник кодов 7/8 надо не здесь.
//!
//! Подтверждено как есть: `BodySlotStrategy` получает `SlotId = 8`, а не 2 (`0x5B09DF`:
//! `mov [eax+0xC], 8` / `mov [eax+0x10], 2`) — [`strategy_for_id`] это повторяет, а не чинит.
//!
//! # Как ЭТОТ порт узнаёт шлем, скафандр и тип предмета
//!
//! Оригинал читает три поля `ThingInfo`, которых у порта нет, потому что порт хранит не объекты
//! движка, а строки шипнутых таблиц ([`super::carried::Carried`] + [`super::items::ItemTables`]).
//! Соответствия ниже — **вывод из ДАННЫХ**, и он проверяем:
//!
//! * `sub_53BBD0` (`[info+0x68] == 3`, «шлем») ⇒ `armors.txt::type == "energy"`. Все четыре
//!   `energy`-брони шипнутой таблицы имеют `item_width × item_height = 4×3` — ровно размер слота
//!   `S_HEAD` (`4×3` ячейки), и ни одна `strike`-броня туда не влезает (все `6×6`/`6×7`, ровно
//!   размер `S_BODY` `6×7`). Двух слотов, в которые броня может лечь, ровно два, и деление данных
//!   по ним однозначно. См. [`armor_is_helmet`].
//! * `sub_53BC40` (`[info+0x64] == 6`, «скафандр») ⇒ `armors.txt::suit == "scuba"`. У порта эта
//!   же проверка уже живёт в [`super::movepoints::wears_scuba`] с M5.9.
//! * `sub_514BA0` (`[person+0x6E]`) ⇒ `people.txt::can_use_scuba`
//!   ([`super::people::PersonInfo::can_use_scuba`]).
//!
//! # Биты типа: шесть доказаны, четыре — нет, и это НЕ мешает
//!
//! Доказаны `1` огнестрел, `2` патроны, `4` граната, `8` имплант, `16` броня, `64` деньги.
//! Не доказаны `32`, `256`, `512`, `1024`. **Для [`group_accepts_kind`] это безразлично**: все
//! четыре неизвестных бита лежат в одном и том же множестве группы `Hands` и ни в одном другом,
//! так что ответ предиката одинаков для любого из них. Расходятся они только в геттере
//! требуемого интеллекта (`{32, 1024} → sub_4714D0`, `{256, 512} → sub_537F40`), но и там
//! расхождение схлопывается на уровне ДАННЫХ порта: `sub_4714D0` живёт в регионе `WeaponInfo`, а
//! `sub_537F40` — в общем `ThingInfo`/`EquipmentInfo`, и снаряжение порта резолвится в
//! `equipment.txt` в обоих случаях. [`Kind::Handheld`] именно это и обозначает.

use super::carried::Carried;
use super::death::Group;
use super::items::ItemTables;
use super::table::{Row, Table, TableError};
use super::tables::{load_table_file, LogicError};
use crate::shell::Assets;

/// Сторона ячейки сетки в пикселях — `sub_4860E0` (`0x486129`) и `sub_485EE0` (`0x485F21`).
pub const CELL_PIXELS: i32 = 10;

/// `pick_up_mps_per_kg`, `dword_703F1C`. Значение образа — `0x3F800000`, прочитано из PE; в
/// шипнутом `Scripts/pol/unit_inv.txt` ключа нет вовсе, так что дефолт и есть рабочее значение
/// (`sub_531020` перезаписал бы его только при наличии строки).
pub const PICK_UP_MPS_PER_KG: f32 = 1.0;

/// Маска «все типы», которую передают все служебные обходы инвентаря (`2047` = 11 бит).
pub const TYPE_MASK_ALL: i32 = 2047;

/// Свободная ячейка сетки.
pub const CELL_FREE: i32 = 0;

/// Ячейка, занятая ПРЕДМЕТОМ. Значение, которое пишет туда `sub_484100`, не прочитано; от него
/// требуется единственное — отличаться и от [`CELL_FREE`], и от [`CELL_ALWAYS_BUSY`], потому что
/// единственный читатель (`sub_485470`) сравнивает ячейку только с двойкой.
pub const CELL_TAKEN: i32 = 1;

/// Ячейка, занятая НАВСЕГДА — колонки `region0..region3` строки таблицы слотов, `sub_486080`
/// с пятым аргументом `2`.
pub const CELL_ALWAYS_BUSY: i32 = 2;

// ---------------------------------------------------------------------------------------------
// Тип предмета
// ---------------------------------------------------------------------------------------------

/// Битовая маска типа предмета — `*(ThingInfo + 0x14)`, геттер `sub_4FB390`.
pub mod kind {
    /// Огнестрельное оружие. Доказан `sub_52D030`: патрон это `2`, ствол — `1`.
    pub const FIREARM: i32 = 1;
    /// Боеприпас. Доказан `sub_5B2F50` (слипаются только стопки типа `2`).
    pub const AMMO: i32 = 2;
    /// Граната. Доказан `sub_516A10(storage, 4)`.
    pub const GRENADE: i32 = 4;
    /// Имплант. Доказан `sub_52D0E0` группа 6 и `sub_516F50`.
    pub const IMPLANT: i32 = 8;
    /// Броня — шлем или корпус, их различает [`super::armor_is_helmet`].
    pub const ARMOR: i32 = 16;
    /// Деньги. `sub_52D0E0` отвергает их ДО таблицы переходов: их нельзя положить никуда.
    pub const MONEY: i32 = 64;

    /// Один из четырёх НЕ доказанных битов, занимающих слот рук наравне с `1` и `4`.
    ///
    /// `32`, `256`, `512`, `1024` ведут себя одинаково везде, кроме геттера требуемого
    /// интеллекта; см. модульную документацию, раздел про биты типа. Порт берёт `256` как
    /// представителя — не потому, что это верный бит, а потому что предикаты, которые его
    /// читают, не различают эти четыре значения.
    pub const HANDHELD: i32 = 256;

    /// Множество типов, которое принимает группа `Hands` — `0x52D12D`, шесть сравнений подряд.
    pub const HANDS_SET: [i32; 6] = [FIREARM, 256, GRENADE, 32, 1024, 512];
}

/// Тип предмета так, как его знает ПОРТ: шесть доказанных битов плюс «одно из четырёх».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Firearm,
    Ammo,
    Grenade,
    Implant,
    Armor,
    Money,
    /// `32` / `256` / `512` / `1024` — какой именно, разведка не доказала, и ни один предикат
    /// этого модуля их не различает.
    Handheld,
}

impl Kind {
    /// Битовая маска, которую вернул бы `sub_4FB390`.
    #[must_use]
    pub const fn bits(self) -> i32 {
        match self {
            Kind::Firearm => kind::FIREARM,
            Kind::Ammo => kind::AMMO,
            Kind::Grenade => kind::GRENADE,
            Kind::Implant => kind::IMPLANT,
            Kind::Armor => kind::ARMOR,
            Kind::Money => kind::MONEY,
            Kind::Handheld => kind::HANDHELD,
        }
    }
}

/// Тип предмета порта — какой бит `sub_4FB390` вернул бы для него.
///
/// `sub_4FB390` (`0x4FB390`: `mov eax,[ecx+0x14]; ret`) читает поле, которое заполняет фабрика
/// предметов оригинала; у порта предмет — это [`Carried`], поэтому соответствие строится по
/// варианту.
#[must_use]
pub fn kind_of(item: &Carried) -> Kind {
    match item {
        Carried::Weapon { .. } => Kind::Firearm,
        Carried::Ammo { .. } => Kind::Ammo,
        Carried::Grenade(_) => Kind::Grenade,
        Carried::Implant(_) => Kind::Implant,
        Carried::Armor(_) => Kind::Armor,
        Carried::Money(_) => Kind::Money,
        // Камера, щит, сканер, медикит, ключ и запись энциклопедии — «одно из четырёх».
        Carried::Camera(_)
        | Carried::Shield(_)
        | Carried::Scanner(_)
        | Carried::Medikit { .. }
        | Carried::Key(_)
        | Carried::Info { .. } => Kind::Handheld,
    }
}

/// `sub_53BBD0` (`0x53BBD0`: `cmp [ecx+0x68], 3; sete al`) — шлем ли эта броня.
///
/// У порта поле `+0x68` — это колонка `armors.txt::type`; `energy` = шлем, `strike` = корпус.
/// Обоснование — данными, а не парсером: см. модульную документацию.
#[must_use]
pub fn armor_is_helmet(armor_type: &str) -> bool {
    armor_type.trim() == "energy"
}

/// `sub_53BC40` (`0x53BC40`: `cmp [ecx+0x64], 6; sete al`) — скафандр ли эта броня.
///
/// У порта поле `+0x64` — это колонка `armors.txt::suit`; та же проверка уже живёт в
/// [`super::movepoints::wears_scuba`] с M5.9.
#[must_use]
pub fn armor_is_scuba(suit: &str) -> bool {
    suit.trim() == "scuba"
}

// ---------------------------------------------------------------------------------------------
// Тип против группы
// ---------------------------------------------------------------------------------------------

/// `sub_52D0E0` (`0x52D0E0`) — можно ли положить предмет этого типа в эту группу хранилища.
///
/// Таблица переходов по `0x52D16C`, девять входов (группы 0..8); всё, что больше 8, отсекает
/// `cmp edx, 8; ja`. Деньги (`kind == 64`) отвергаются ДО таблицы: их нельзя положить никуда.
///
/// | группа | правило |
/// |---|---|
/// | 0 `Reserved`, 8 `Everything` | всегда `false` |
/// | 1 `Head` | `kind == 16 && helmet` |
/// | 2 `Body` | `kind == 16 && !helmet` |
/// | 3 `Hands` | `kind ∈ {1, 4, 32, 256, 512, 1024}` |
/// | 4 `KneeLeft`, 5 `KneeRight`, 7 `Backpack` | всегда `true` |
/// | 6 `Implants` | `kind == 8` |
#[must_use]
pub fn group_accepts_kind(kind_bits: i32, group: usize, helmet: bool) -> bool {
    if kind_bits == kind::MONEY {
        return false;
    }
    match group {
        1 => kind_bits == kind::ARMOR && helmet,
        2 => kind_bits == kind::ARMOR && !helmet,
        3 => kind::HANDS_SET.contains(&kind_bits),
        4 | 5 | 7 => true,
        6 => kind_bits == kind::IMPLANT,
        _ => false,
    }
}

/// `sub_52E620` (`0x52E620`) — надеваемый ли это слот, то есть надо ли проверять силу и интеллект.
///
/// Таблица переходов по `0x52E6A4`, шесть входов (`group - 1`, то есть группы 1..6); группы 4 и 5
/// ведут в общий `return 0`. Для групп 1, 2, 3 и 6 множества типов совпадают с
/// [`group_accepts_kind`] БУКВАЛЬНО — те же адреса веток, — так что предикат отличается ровно
/// тем, что для «карманов» (4, 5, 7) и для всего остального он `false`.
#[must_use]
pub fn group_is_worn(kind_bits: i32, group: usize, helmet: bool) -> bool {
    match group {
        1 | 2 | 3 | 6 => group_accepts_kind(kind_bits, group, helmet),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Требования предмета
// ---------------------------------------------------------------------------------------------

/// Три геттера требуемого ИНТЕЛЛЕКТА, как их выбирает `sub_52CC90` по типу предмета.
///
/// Разные подклассы `ThingInfo` кладут по одному и тому же смещению разные величины — та самая
/// ловушка, из-за которой `sub_53BB60` в [`merge_stacks`] означает ёмкость стопки, а здесь
/// требуемый интеллект. Поэтому значения приходят снаружи уже разложенными по геттерам.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WisdomGetters {
    /// `sub_53BB60` = `[info+0x78]` — типы `1` (огнестрел) и `4` (граната).
    pub common: i32,
    /// `sub_537F40` = `[info+0x6C]` — типы `8`, `256`, `512`.
    pub equipment: i32,
    /// `sub_4714D0` = `[info+0x68]` — типы `32` и `1024`.
    pub weapon: i32,
}

/// Три геттера требуемой СИЛЫ, как их выбирает `sub_52CC20` по типу предмета.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StrengthGetters {
    /// `sub_4607D0` = `[info+0x84]` — тип `1`.
    pub firearm: i32,
    /// `sub_537B50` = `[info+0x7C]` — тип `4`.
    pub grenade: i32,
    /// `sub_537F70` = `[info+0x80]` — тип `16`.
    pub armor: i32,
}

/// `sub_52CC90` (`0x52CC90`), первая половина — сколько интеллекта требует предмет этого типа.
///
/// Переключатель прочитан дизассемблером (`0x52CCA8`: `cmp eax,0x20; jg; je`, дальше цепочка
/// `dec`/`sub`): `1, 4 → common`, `8, 256, 512 → equipment`, `32, 1024 → weapon`, остальное `0`.
#[must_use]
pub fn wisdom_need(kind_bits: i32, getters: WisdomGetters) -> i32 {
    match kind_bits {
        kind::FIREARM | kind::GRENADE => getters.common,
        kind::IMPLANT | 256 | 512 => getters.equipment,
        32 | 1024 => getters.weapon,
        _ => 0,
    }
}

/// `sub_52CC20` (`0x52CC20`), первая половина — сколько силы требует предмет этого типа.
///
/// `1 → firearm`, `4 → grenade`, `16 → armor`, остальное `0` (`0x52CC38`: `dec eax; je`,
/// `sub eax,3; je`, `sub eax,0xC; jne`).
#[must_use]
pub fn strength_need(kind_bits: i32, getters: StrengthGetters) -> i32 {
    match kind_bits {
        kind::FIREARM => getters.firearm,
        kind::GRENADE => getters.grenade,
        kind::ARMOR => getters.armor,
        _ => 0,
    }
}

/// `sub_52CC90` целиком — хватает ли интеллекта. Сравнение `setge`, то есть `>=`.
#[must_use]
pub fn meets_wisdom(wisdom: i32, kind_bits: i32, getters: WisdomGetters) -> bool {
    wisdom >= wisdom_need(kind_bits, getters)
}

/// `sub_52CC20` целиком — хватает ли силы.
#[must_use]
pub fn meets_strength(strength: i32, kind_bits: i32, getters: StrengthGetters) -> bool {
    strength >= strength_need(kind_bits, getters)
}

// ---------------------------------------------------------------------------------------------
// Цена в очках хода
// ---------------------------------------------------------------------------------------------

/// Три «цены надевания», каждая со своим геттером — `sub_5275C0` выбирает ОДНУ по паре
/// (группа, тип), и это присваивание, а не сложение.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EquipCosts {
    /// `sub_537B50` = `[info+0x7C]` — надеть броню (группа 2, тип 16). У порта это
    /// `armors.txt::mp_to_activate`.
    pub wear_armor: i32,
    /// `sub_4714C0` = `[info+0x64]` — взять в руки «оружие 1024» (группа 3, тип 1024).
    pub take_in_hands: i32,
    /// `sub_516430` = `[info+0x70]` — вживить имплант (группа 6, тип 8). У порта это
    /// `equipment.txt::mp_to_activate`.
    pub implant: i32,
}

/// Откуда берут предмет — первый аргумент `sub_527F80`/`sub_5275C0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `0` — предмет лежит НА ЗЕМЛЕ. Только в этом случае в цену входит вес.
    Ground = 0,
    /// Не с земли: вызывающий считает это как `held == 0 || SlotIdOf(held) != 6`.
    Held = 1,
    /// `2` — проверку очков хода пропустить целиком (`0x527FBA`: `cmp [ebp+8], 2; je`).
    /// В drag&drop не встречается: так зовут только пути ИИ `sub_582F50`, `sub_5830C0`,
    /// `sub_599EA0`.
    SkipMovePoints = 2,
}

/// `sub_5275C0` (`0x5275C0`) — сколько очков хода стоит эта операция.
///
/// ```text
/// cost = 0
/// if group == 2 && kind == 16   : cost = costs.wear_armor      // 0x5275DC
/// if group == 3 && kind == 1024 : cost = costs.take_in_hands   // 0x5275F0
/// if group == 6 && kind == 8    : cost = costs.implant         // 0x527607
/// if source == Ground:                                         // 0x527616 cmp [ebp+8], 0
///     add   = (int)ceilf(weight * PICK_UP_MPS_PER_KG)          // 0x52762D mulss [0x703F1C]
///     cost += add != 0 ? add : 1                               // 0x527659 mov eax,1 / cmovne
/// return extra ? cost + 2 : cost                               // 0x527669 lea eax,[esi+2]
/// ```
///
/// Две ловушки, обе сработали при разведке и обе проверены здесь: вес возвращается через x87
/// (`0x527623 call eax` + `0x527625 fstp dword ptr [ebp+0x10]`), а множитель — SSE-константа
/// `movss xmm0, [0x703F1C]`, никакого `fld` в теле нет.
///
/// Округление: `ceil` считается в ДВОЙНОЙ точности (`cvtps2pd` → `call [0x6812B8]` →
/// `cvtpd2ps`), а обратно в целое идёт `cvttss2si`, то есть трункация к нулю уже одинарного
/// значения. Ноль превращается в единицу — минимальная цена подъёма всегда 1.
#[must_use]
pub fn mp_cost(
    source: Source,
    group: usize,
    kind_bits: i32,
    weight: f32,
    costs: EquipCosts,
    extra: bool,
) -> i32 {
    let mut cost = 0;
    if group == 2 && kind_bits == kind::ARMOR {
        cost = costs.wear_armor;
    } else if group == 3 && kind_bits == 1024 {
        cost = costs.take_in_hands;
    } else if group == 6 && kind_bits == kind::IMPLANT {
        cost = costs.implant;
    }
    if source == Source::Ground {
        let scaled = f64::from(weight * PICK_UP_MPS_PER_KG).ceil() as f32;
        let add = truncate_to_i32(scaled);
        cost = cost.wrapping_add(if add != 0 { add } else { 1 });
    }
    if extra {
        cost.wrapping_add(2)
    } else {
        cost
    }
}

/// `cvttss2si`: трункация к нулю, а НЕ насыщающее приведение Rust'а.
///
/// Всё, что не влезает в `i32` (включая `NaN` и бесконечности), даёт «целую неопределённость»
/// `0x80000000`. Насыщающий `as` вернул бы `i32::MAX` — другую функцию; та же поправка уже
/// сделана в [`super::trade`].
fn truncate_to_i32(value: f32) -> i32 {
    // Диапазон именно полуоткрытый: `2^31` уже не представимо, `-2^31` ещё представимо.
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

// ---------------------------------------------------------------------------------------------
// Главный предикат приёма
// ---------------------------------------------------------------------------------------------

/// Код отказа, который `sub_527F80` кладёт в свой пятый аргумент.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// `0` — приём разрешён.
    None = 0,
    Scuba = 1,
    /// `2` — `sub_527F80` его НЕ выдаёт; источник не найден (разведка §6).
    PackIsFull = 2,
    UnsuitablePack = 3,
    NoWisdom = 4,
    NoStrength = 5,
    NoMovePoints = 6,
    /// `7` — не выдаётся `sub_527F80`; `BodySlotStrategy` его глотает.
    CannonSpacesuit = 7,
    /// `8` — то же самое.
    SpacesuitCannon = 8,
}

impl Refusal {
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Код отказа обратно в значение — для дифф-оракла и для чтения чужих данных.
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Refusal> {
        Some(match code {
            0 => Refusal::None,
            1 => Refusal::Scuba,
            2 => Refusal::PackIsFull,
            3 => Refusal::UnsuitablePack,
            4 => Refusal::NoWisdom,
            5 => Refusal::NoStrength,
            6 => Refusal::NoMovePoints,
            7 => Refusal::CannonSpacesuit,
            8 => Refusal::SpacesuitCannon,
            _ => return None,
        })
    }

    /// Разрешён ли приём.
    #[must_use]
    pub const fn allowed(self) -> bool {
        matches!(self, Refusal::None)
    }
}

/// `sub_52BD10` (`0x52BD10`) — код отказа в ключ `Scripts/Logic/str_res.txt`.
///
/// Таблица переходов по `0x52C080`, восемь входов (`reason - 1`); всё вне `1..=8` не пишет
/// ничего. Указатели строк прочитаны из образа: `0x690F90`, `0x690FA4`, `0x690FB4`, `0x690FC4`,
/// `0x690FD4`, `0x690FEC`, `0x691004`, `0x69101C`.
///
/// ⚠️ Опечатка `aiu_pack_is_full` (а не `aui_`) — авторская, в образе именно так; порт её
/// повторяет, потому что ключ ищется в шипнутом `str_res.txt` буквально.
#[must_use]
pub fn refusal_message(refusal: Refusal) -> Option<&'static str> {
    Some(match refusal {
        Refusal::None => return None,
        Refusal::Scuba => "aui_can_not_use_scuba",
        Refusal::PackIsFull => "aiu_pack_is_full",
        Refusal::UnsuitablePack => "aui_unsuitable_pack",
        Refusal::NoWisdom => "aui_no_wisdom",
        Refusal::NoStrength => "aui_no_strength",
        Refusal::NoMovePoints => "aui_no_movepnts",
        Refusal::CannonSpacesuit => "aui_cannon_spacesuit",
        Refusal::SpacesuitCannon => "aui_spacesuit_cannon",
    })
}

/// Тот, кто берёт предмет, — три поля, которые `sub_527F80` спрашивает у персонажа.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taker {
    /// `sub_5B23E0(sub_516680(sub_538050(who)))` — текущие очки хода.
    pub move_points: i32,
    /// `sub_516C50` = `[stats+0x48] + [stats+0x20]` — интеллект, база плюс бонус.
    pub wisdom: i32,
    /// `sub_516760` = `[stats+0x54] + [stats+0x2C]` — сила, база плюс бонус.
    pub strength: i32,
    /// `sub_514BA0` = `[person+0x6E]` ⇒ `people.txt::can_use_scuba`.
    pub can_use_scuba: bool,
}

/// Предмет так, как его видят геттеры `sub_527F80`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ItemFacts {
    /// `sub_4FB390` = `[info+0x14]`.
    pub kind: i32,
    /// `sub_53BBD0` — шлем (значимо только при `kind == 16`).
    pub helmet: bool,
    /// `sub_53BC40` — скафандр (значимо только при `kind == 16` и группе 2).
    pub scuba: bool,
    /// `Thing::vtable[5]` — вес в килограммах, возвращается через x87.
    pub weight: f32,
    pub wisdom: WisdomGetters,
    pub strength: StrengthGetters,
    pub equip: EquipCosts,
}

/// `sub_527F80` (`0x527F80`) — главный предикат приёма предмета в группу хранилища.
///
/// Порядок проверок — порядок инструкций, каждая со своим кодом отказа:
///
/// 1. `sub_52D0E0(item, group) == 0` → [`Refusal::UnsuitablePack`] (`0x527FA1`).
/// 2. Если `source != SkipMovePoints`: `mp < mp_cost(...)` И `sub_5C3800() == 0` →
///    [`Refusal::NoMovePoints`] (`0x527FF9`). `sub_5C3800` (`0x5C3800`:
///    `mov ecx,[0x7112EC]; cmp byte [ecx+0x10], 0; sete al`) — это ИНВЕРТИРОВАННЫЙ боевой режим
///    порта, та же полярность, что у [`super::carried::reload_affordable`]: **вне боя очки хода
///    не проверяются вовсе**.
/// 3. Если `sub_52E620(item, group)` (то есть слот надеваемый): `sub_52CC90` → [`Refusal::NoWisdom`]
///    (`0x52802E`), затем `sub_52CC20` → [`Refusal::NoStrength`] (`0x528052`).
/// 4. Скафандр: `group == 2 && kind == 16 && sub_53BC40 && !sub_514BA0` → [`Refusal::Scuba`]
///    (`0x5280E2`).
/// 5. Иначе [`Refusal::None`].
///
/// `extra` (шестой аргумент, `+2` очка хода) в drag&drop всегда `0`: и `sub_5B0720`, и
/// `sub_5B06C0` передают литеральный ноль (`0x5B0730` / `0x5B06D0`).
///
/// ⚠️ Мёртвый хвост `0x528061..0x5280A0` (итератор по группе 2 и два геттера, чьи результаты
/// выброшены) не воспроизводится: он ничего не меняет. См. модульную документацию.
#[must_use]
pub fn can_take(
    source: Source,
    taker: &Taker,
    item: &ItemFacts,
    group: usize,
    extra: bool,
    in_combat: bool,
) -> Refusal {
    if !group_accepts_kind(item.kind, group, item.helmet) {
        return Refusal::UnsuitablePack;
    }
    if source != Source::SkipMovePoints {
        let cost = mp_cost(source, group, item.kind, item.weight, item.equip, extra);
        if taker.move_points < cost && in_combat {
            return Refusal::NoMovePoints;
        }
    }
    if group_is_worn(item.kind, group, item.helmet) {
        if !meets_wisdom(taker.wisdom, item.kind, item.wisdom) {
            return Refusal::NoWisdom;
        }
        if !meets_strength(taker.strength, item.kind, item.strength) {
            return Refusal::NoStrength;
        }
    }
    if group == 2 && item.kind == kind::ARMOR && item.scuba && !taker.can_use_scuba {
        return Refusal::Scuba;
    }
    Refusal::None
}

// ---------------------------------------------------------------------------------------------
// Стратегии и декораторы
// ---------------------------------------------------------------------------------------------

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
            // Пара фабрики (10,11) по §2.6. ⭐ W1: сам GroundSoundDecorator cue-таблицей не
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

// ---------------------------------------------------------------------------------------------
// Слипание стопок и совместимость патрона со стволом
// ---------------------------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------------------------
// Сетка ячеек
// ---------------------------------------------------------------------------------------------

/// Куда растёт «бесконечная» сетка — колонка `expansion_mode`, поле `engine[10]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Expansion {
    /// `to_right` — `0`.
    #[default]
    ToRight,
    /// `to_down` — `1`.
    ToDown,
}

/// Режим вместимости слота — поле `engine[11]`. Колонка `unlimited` переопределяет `one_item`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Capacity {
    /// `0` — обычный слот: предметы кладутся в сетку.
    #[default]
    Normal,
    /// `1` — `one_item`: ровно один предмет, позиция всегда `(0, 0)`.
    OneItem,
    /// `2` — `unlimited`: сетка РАСТЁТ, когда предмет не влезает.
    Unlimited,
}

/// Прямоугольник ячеек `[x0, x1) × [y0, y1)`, как его пишут колонки `region0..region3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

/// Куда лёг предмет — ячейка левого верхнего угла.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub x: i32,
    pub y: i32,
}

/// Решётка занятости слота — `SlotsEngine`.
///
/// `sub_4860E0` (`0x4860E0`) держит `x` в `+4`, `y` в `+8`, ширину в ЯЧЕЙКАХ в `+0xC`, высоту в
/// `+0x10`, а саму решётку — вектором векторов (строки в `+20..24`, шаг 12 байт на строку),
/// ячейка `rows[y][x]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    /// `rows[y][x]`.
    cells: Vec<Vec<i32>>,
    capacity: Capacity,
    expansion: Expansion,
    /// `engine[12]` (`+0x30`), колонка `left_align` — направление first-fit, и БОЛЬШЕ ничего:
    /// отрисовку оно не трогает (`sub_484E00` — два читателя, оба про скан). Имя колонки —
    /// ловушка: истинный смысл поля «набивать от ПРАВОГО края», и таков ровно один шипнутый слот
    /// (`S_BACKPACK`). См. [`Grid::set_fill_from_right`].
    fill_from_right: bool,
}

impl Grid {
    /// `sub_4860E0` (`0x4860E0`) — создать сетку `width × height` ячеек с пиксельным началом
    /// `(x, y)`; все ячейки нулевые.
    #[must_use]
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Grid {
        let rows = height.max(0) as usize;
        let columns = width.max(0) as usize;
        Grid {
            x,
            y,
            width: width.max(0),
            height: height.max(0),
            cells: vec![vec![CELL_FREE; columns]; rows],
            capacity: Capacity::Normal,
            expansion: Expansion::ToRight,
            fill_from_right: false,
        }
    }

    /// Пиксельный регион виджета: `(x, y, x + 10w, y + 10h)` — `0x486129`.
    #[must_use]
    pub fn region(&self) -> [i32; 4] {
        [
            self.x,
            self.y,
            self.x + CELL_PIXELS * self.width,
            self.y + CELL_PIXELS * self.height,
        ]
    }

    #[must_use]
    pub const fn width(&self) -> i32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> i32 {
        self.height
    }

    #[must_use]
    pub const fn capacity_mode(&self) -> Capacity {
        self.capacity
    }

    #[must_use]
    pub const fn expansion(&self) -> Expansion {
        self.expansion
    }

    pub fn set_capacity(&mut self, capacity: Capacity) {
        self.capacity = capacity;
    }

    pub fn set_expansion(&mut self, expansion: Expansion) {
        self.expansion = expansion;
    }

    #[must_use]
    pub const fn fills_from_right(&self) -> bool {
        self.fill_from_right
    }

    /// `engine[12]`, колонка `left_align` уже В ИНВЕРТИРОВАННОМ виде — ровно то, что кладёт
    /// [`SlotDef::left_align`] (`0x484F52`: `neg eax; sbb eax,eax; inc eax`).
    pub fn set_fill_from_right(&mut self, from_right: bool) {
        self.fill_from_right = from_right;
    }

    /// Значение ячейки, или `None` за пределами сетки.
    #[must_use]
    pub fn cell(&self, x: i32, y: i32) -> Option<i32> {
        if x < 0 || y < 0 {
            return None;
        }
        self.cells
            .get(y as usize)
            .and_then(|row| row.get(x as usize))
            .copied()
    }

    /// `sub_486080` (`0x486080`) — залить `[x0, x1) × [y0, y1)` значением.
    ///
    /// Порядок циклов оригинала — внешний по `x`, внутренний по `y`; на результат он не влияет,
    /// но записан здесь, чтобы не пришлось выяснять это второй раз.
    pub fn fill_rect(&mut self, rect: CellRect, value: i32) {
        let mut x = rect.x0;
        while x < rect.x1 {
            let mut y = rect.y0;
            while y < rect.y1 {
                if x >= 0 && y >= 0 {
                    if let Some(cell) = self
                        .cells
                        .get_mut(y as usize)
                        .and_then(|row| row.get_mut(x as usize))
                    {
                        *cell = value;
                    }
                }
                y += 1;
            }
            x += 1;
        }
    }

    /// `sub_485EE0` (`0x485EE0`) — экранный пиксель в координаты ячейки.
    ///
    /// `cellX = (mx - region.left - abs.x) / 10`, `cellY = (my - region.top - abs.y) / 10`, и
    /// деление ЗНАКОВОЕ, с трункацией к нулю (`imul 0x66666667; sar edx,2; shr; add` —
    /// `0x485F21`). Функция НЕ проверяет границы: это делает [`Grid::cell_is_open`].
    #[must_use]
    pub fn pixel_to_cell(
        mouse_x: i32,
        mouse_y: i32,
        left: i32,
        top: i32,
        abs: (i32, i32),
    ) -> (i32, i32) {
        (
            (mouse_x - left - abs.0) / CELL_PIXELS,
            (mouse_y - top - abs.1) / CELL_PIXELS,
        )
    }

    /// `sub_485470` (`0x485470`) — точка внутри сетки И ячейка не «занята навсегда».
    ///
    /// `0 <= cx < cols && 0 <= cy < rows && rows[cy][cx] != 2` — сравнение идёт ТОЛЬКО с
    /// двойкой, поэтому ячейка, занятая предметом, считается открытой.
    #[must_use]
    pub fn cell_is_open(&self, x: i32, y: i32) -> bool {
        self.cell(x, y)
            .is_some_and(|value| value != CELL_ALWAYS_BUSY)
    }

    /// Свободен ли прямоугольник `w × h` ячеек с углом в `(x, y)` — все ячейки внутри сетки и
    /// равны [`CELL_FREE`].
    #[must_use]
    pub fn fits(&self, x: i32, y: i32, width: i32, height: i32) -> bool {
        if width <= 0 || height <= 0 {
            return false;
        }
        (0..height).all(|dy| (0..width).all(|dx| self.cell(x + dx, y + dy) == Some(CELL_FREE)))
    }

    /// `sub_484100` (`0x484100`) — уложить предмет `width × height` ячеек.
    ///
    /// Возвращает ячейку, в которую он лёг, и помечает её [`CELL_TAKEN`].
    ///
    /// Три режима, все три из колонок таблицы слотов:
    ///
    /// * [`Capacity::OneItem`] — сетка не используется вовсе, предмет всегда встаёт в `(0, 0)` и
    ///   только если слот пуст.
    /// * [`Capacity::Unlimited`] — если предмет не влез, сетка РАСТЁТ: [`Expansion::ToDown`]
    ///   добавляет строку, иначе столбец, и попытка повторяется.
    /// * [`Capacity::Normal`] — первое свободное место или отказ.
    ///
    /// ⚠️ **Прежняя реконструкция порядка скана ОПРОВЕРГНУТА 2026-08-12 дизассемблером**
    /// (`docs/audit/m8/recon-drop-tail.md`, §5). Порт выбирал направление по
    /// [`Grid::expansion`]; на самом деле:
    ///
    /// * порядок скана задаёт ОТДЕЛЬНОЕ поле `engine[12]` — колонка `left_align`
    ///   ([`Grid::fills_from_right`]), а `expansion_mode` (`engine[10]`) управляет ТОЛЬКО
    ///   направлением роста (`sub_484E00`, `0x484E00–0x484E42`);
    /// * обе ветки скана идут **по СТОЛБЦАМ** — `X` снаружи, `Y` внутри: `sub_4854F0`
    ///   (`0x4854F0–0x4855D8`, внешний `inc edi` по X) слева направо, `sub_485E00`
    ///   (`0x485E00–0x485ED9`, внешний `dec edi; jns`) справа налево. Обхода по строкам,
    ///   который порт делал при `to_down`, в движке нет ни в одной ветке;
    /// * растущая сетка растёт **один раз и сразу на весь размер предмета** (`+height` строк при
    ///   `to_down`, `+width` столбцов при `to_right`), после чего делается РОВНО ОДНА повторная
    ///   попытка. Порт растил по одной ячейке в цикле.
    ///
    /// Три режима, все три из колонок таблицы слотов:
    ///
    /// * [`Capacity::OneItem`] — сетка не используется вовсе, предмет всегда встаёт в `(0, 0)` и
    ///   только если слот пуст.
    /// * [`Capacity::Unlimited`] — одна попытка, рост, вторая попытка.
    /// * [`Capacity::Normal`] — первое свободное место или отказ.
    ///
    /// Не воспроизведено: `engine[13]` (`+0x34`) — при единице предмет всегда встаёт в `(0,0)`
    /// с успехом, но это поле **не приходит из таблицы слотов**, и кто его ставит, не прочитано
    /// (UNRESOLVED разведки). У порта источника для него нет, поэтому ветки нет.
    pub fn place(&mut self, width: i32, height: i32) -> Option<Placed> {
        match self.capacity {
            Capacity::OneItem => {
                if self.cells.iter().flatten().any(|&cell| cell != CELL_FREE) {
                    return None;
                }
                Some(Placed { x: 0, y: 0 })
            }
            Capacity::Normal => self.take_first_fit(width, height),
            Capacity::Unlimited => {
                if let Some(placed) = self.take_first_fit(width, height) {
                    return Some(placed);
                }
                self.grow(width, height);
                self.take_first_fit(width, height)
            }
        }
    }

    /// Рост «бесконечного» слота: `to_down` дописывает `height` СТРОК длиной со строку 0,
    /// `to_right` — `width` нулей в КАЖДУЮ строку. Один раз, на весь размер предмета.
    fn grow(&mut self, width: i32, height: i32) {
        match self.expansion {
            Expansion::ToDown => {
                let columns = self
                    .cells
                    .first()
                    .map_or(self.width.max(0) as usize, Vec::len);
                for _ in 0..height.max(0) {
                    self.cells.push(vec![CELL_FREE; columns]);
                    self.height += 1;
                }
            }
            Expansion::ToRight => {
                let added = width.max(0);
                if self.cells.is_empty() && added > 0 {
                    self.cells.push(Vec::new());
                    self.height = 1;
                }
                for row in &mut self.cells {
                    row.extend(std::iter::repeat_n(CELL_FREE, added as usize));
                }
                self.width += added;
            }
        }
    }

    /// ⭐ KDR-121 ≙ `sub_486600` — уложить предмет ВОКРУГ желаемой ячейки: спиральный поиск
    /// первого свободного прямоугольника от `(x, y)` наружу.
    ///
    /// `[ДИЗ sub_486600]` (поправка к `recon-drop-tail` §5.2, тело прочитано 2026-09-07): два
    /// вложенных цикла с чередующимся знаком шага (`v18 += v21 * (2*(v21&1) - 1)`,
    /// `v20 += v23 * (…)`), старт от желаемой ячейки; кандидат проверяется границами, значением
    /// ячеек (`!= 2`, то есть `always_busy` исключены) и свободностью всего прямоугольника
    /// (`sub_484460`); ничего не нашлось — `0`. Рост сетки ([`Capacity::Unlimited`]) на ЭТОМ
    /// пути не происходит: рост живёт в скане [`Self::place`], а желаемая позиция прыгает мимо
    /// скана. [`Capacity::OneItem`] до спирали не доходит (своя ветка в `sub_484100`).
    ///
    /// Порядок обхода: кольца `ring = 0,1,2,…` от желаемой ячейки, внутри кольца — все `(dx,dy)`
    /// с `max(|dx|,|dy|) == ring`. Обход оригинала (`sub_486600`, ревью 2026-09-07) — не кольца
    /// Чебышёва, а чередующиеся раскрытия по осям с X-внешним порядком (старт зажат `min(x, W-x)`);
    /// множество кандидатов то же, порядок равных — другой, золотыми данными не закреплён —
    /// закреплён контракт «ближайшее свободное место вокруг желаемой». ⚠️ Ветка `Unlimited`
    /// (`engine[11]==2`) у оригинала игнорирует желаемую ячейку (первый подходящий по
    /// `left_align` + рост сетки); порт гонит её через эту спираль без роста — на шипнутых
    /// данных недостижимо (единственный unlimited — S_GROUND, выходит по `NoStorage`).
    pub fn place_near(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<Placed> {
        if width <= 0 || height <= 0 {
            return None;
        }
        for ring in 0..=(self.width + self.height).max(0) {
            for (dx, dy) in ring_offsets(ring) {
                let (cx, cy) = (x + dx, y + dy);
                if cx < 0 || cy < 0 {
                    continue;
                }
                let open = (0..height).all(|dy| {
                    (0..width).all(|dx| {
                        self.cell(cx + dx, cy + dy)
                            .is_some_and(|cell| cell != CELL_ALWAYS_BUSY)
                    })
                });
                if open && self.fits(cx, cy, width, height) {
                    self.fill_rect(
                        CellRect {
                            x0: cx,
                            y0: cy,
                            x1: cx + width,
                            y1: cy + height,
                        },
                        CELL_TAKEN,
                    );
                    return Some(Placed { x: cx, y: cy });
                }
            }
        }
        None
    }

    fn take_first_fit(&mut self, width: i32, height: i32) -> Option<Placed> {
        // `XN = W - w + 1`, `YN = H - h + 1`, оба зажаты нулём (`cmovle`), и обе функции скана
        // ходят по одному диапазону `[0, W-w]` -- зеркально друг другу.
        let last_x = self.width - width;
        let rows = self.height - height;
        let found = if self.fill_from_right {
            // `sub_485E00`: внешний цикл ВНИЗ по X, раннего выхода «предмет шире сетки» нет --
            // `cmovle` зажимает X в 0, и отказ приходит от проверки прямоугольника.
            (0..=last_x.max(0)).rev().find_map(|x| {
                (0..=rows)
                    .find(|&y| self.fits(x, y, width, height))
                    .map(|y| Placed { x, y })
            })
        } else {
            // `sub_4854F0`: `if XN <= 0: return 0`, затем внешний цикл ВВЕРХ по X.
            if last_x < 0 {
                return None;
            }
            (0..=last_x).find_map(|x| {
                (0..=rows)
                    .find(|&y| self.fits(x, y, width, height))
                    .map(|y| Placed { x, y })
            })
        }?;
        self.fill_rect(
            CellRect {
                x0: found.x,
                y0: found.y,
                x1: found.x + width,
                y1: found.y + height,
            },
            CELL_TAKEN,
        );
        Some(found)
    }
}

// ---------------------------------------------------------------------------------------------
// Таблицы слотов
// ---------------------------------------------------------------------------------------------

/// Одна строка `Scripts/interface/InventorySlots.txt` или `TradeSlots.txt` — 16 колонок.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotDef {
    /// Первая колонка озаглавлена по-русски («название слота»), поэтому читается по НОМЕРУ.
    pub name: String,
    pub x: i32,
    pub y: i32,
    /// В ЯЧЕЙКАХ, не в пикселях.
    pub width: i32,
    /// В ЯЧЕЙКАХ.
    pub height: i32,
    pub capacity: Capacity,
    /// ⚠️ Колонка `left_align` кладётся ИНВЕРТИРОВАННОЙ: `engine[12] = (atoi(cell) == 0)`.
    /// У всех шипнутых слотов, кроме `S_BACKPACK`, в файле стоит `1` — то есть поле `false`.
    ///
    /// ⚠️ **Имя колонки — ловушка.** Поле не влияет на выравнивание при отрисовке ничем: у
    /// `engine[12]` ровно два читателя, и оба в `sub_484E00` — это выбор НАПРАВЛЕНИЯ first-fit
    /// (`false` → слева направо `sub_4854F0`, `true` → справа налево `sub_485E00`), то есть
    /// истинный смысл «набивать от ПРАВОГО края». См. [`Grid::set_fill_from_right`].
    pub left_align: bool,
    pub selected_image: String,
    pub si_x: i32,
    pub si_y: i32,
    /// Колонка `expansion_mode`; пустая ячейка поля НЕ трогает, поэтому `None`.
    pub expansion: Option<Expansion>,
    /// Колонки `always_busy` (это СЧЁТЧИК, а не флаг) и следующие за ним `region*`.
    pub always_busy: Vec<CellRect>,
}

impl SlotDef {
    /// `sub_484E50` (`0x484E50`) — строка таблицы слотов в описание слота.
    ///
    /// Колонки по порядку: `<имя> x y width height one_item left_align unlimited
    /// selected_image si_x si_y expansion_mode always_busy region0 region2 region3`.
    /// Числовые читаются как `atoi`, то есть пустая ячейка — это `0`.
    ///
    /// # Errors
    /// Когда в таблице нет колонки с таким именем.
    pub fn from_row(row: &Row<'_>) -> Result<SlotDef, TableError> {
        let name = row.field(0).unwrap_or_default().trim().to_owned();
        let one_item = atoi(row.get("one_item")) != 0;
        let unlimited = atoi(row.get("unlimited")) != 0;
        let capacity = if unlimited {
            // `unlimited` пишется в то же поле ПОСЛЕ `one_item` и потому переопределяет его.
            Capacity::Unlimited
        } else if one_item {
            Capacity::OneItem
        } else {
            Capacity::Normal
        };
        let expansion = match row.get("expansion_mode").unwrap_or_default().trim() {
            "to_right" => Some(Expansion::ToRight),
            "to_down" => Some(Expansion::ToDown),
            _ => None,
        };
        let busy_count = atoi(row.get("always_busy")).max(0) as usize;
        let mut always_busy = Vec::with_capacity(busy_count);
        for column in ["region0", "region2", "region3"].iter().take(busy_count) {
            if let Some(rect) = parse_rect(row.get(column).unwrap_or_default()) {
                always_busy.push(rect);
            }
        }
        Ok(SlotDef {
            name,
            x: atoi(row.get("x")),
            y: atoi(row.get("y")),
            width: atoi(row.get("width")),
            height: atoi(row.get("height")),
            capacity,
            left_align: atoi(row.get("left_align")) == 0,
            selected_image: row
                .get("selected_image")
                .unwrap_or_default()
                .trim()
                .to_owned(),
            si_x: atoi(row.get("si_x")),
            si_y: atoi(row.get("si_y")),
            expansion,
            always_busy,
        })
    }

    /// Пиксельный регион слота — `(x, y, x + 10w, y + 10h)`.
    #[must_use]
    pub fn region(&self) -> [i32; 4] {
        [
            self.x,
            self.y,
            self.x + CELL_PIXELS * self.width,
            self.y + CELL_PIXELS * self.height,
        ]
    }

    /// Готовая решётка: размер, режим, направление роста и залитые «навсегда занятые»
    /// прямоугольники.
    #[must_use]
    pub fn grid(&self) -> Grid {
        let mut grid = Grid::new(self.x, self.y, self.width, self.height);
        grid.set_capacity(self.capacity);
        grid.set_fill_from_right(self.left_align);
        if let Some(expansion) = self.expansion {
            grid.set_expansion(expansion);
        }
        for rect in &self.always_busy {
            grid.fill_rect(*rect, CELL_ALWAYS_BUSY);
        }
        grid
    }
}

/// `InventorySlots.txt` / `TradeSlots.txt` целиком.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotTable {
    pub name: String,
    pub slots: Vec<SlotDef>,
}

impl SlotTable {
    /// Прочитать таблицу слотов через оверлеи ассетов.
    ///
    /// # Errors
    /// Ошибка чтения файла или разбора таблицы.
    pub fn load(assets: &Assets, name: &str) -> Result<SlotTable, LogicError> {
        let table = load_table_file(&assets.screen_file(name), name)?;
        Ok(SlotTable::from_table(name, &table)?)
    }

    /// То же над сырыми байтами CP1251 — для тестов и инструментов.
    ///
    /// # Errors
    /// Что отвергнет [`Table::parse`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<SlotTable, TableError> {
        SlotTable::from_table(name, &Table::parse(name, bytes)?)
    }

    fn from_table(name: &str, table: &Table) -> Result<SlotTable, TableError> {
        let mut slots = Vec::with_capacity(table.len());
        for row in table.rows() {
            slots.push(SlotDef::from_row(&row)?);
        }
        Ok(SlotTable {
            name: name.to_owned(),
            slots,
        })
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&SlotDef> {
        self.slots.iter().find(|slot| slot.name == name)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

/// Смещения одного кольца спирали [`Grid::place_near`]: все `(dx, dy)` с
/// `max(|dx|,|dy|) == ring`, начиная с `(ring, 0)` против часовой — порядок внутри кольца
/// Contract-wise не закреплён (см. [`Grid::place_near`]'s own doc).
fn ring_offsets(ring: i32) -> Vec<(i32, i32)> {
    if ring == 0 {
        return vec![(0, 0)];
    }
    let mut offsets = Vec::new();
    for dy in -ring..=ring {
        offsets.push((ring, dy));
    }
    for dx in (-ring + 1)..=ring {
        offsets.push((-dx, ring));
    }
    for dy in (-ring..=ring).rev() {
        offsets.push((-ring, dy));
    }
    for dx in (-ring..ring).rev() {
        offsets.push((dx, -ring));
    }
    offsets
}

/// `atoi` оригинала: пустая или нечисловая ячейка — это ноль, а не ошибка.
fn atoi(cell: Option<&str>) -> i32 {
    let text = cell.unwrap_or_default().trim();
    let digits: String = text
        .char_indices()
        .take_while(|&(index, ch)| ch.is_ascii_digit() || (index == 0 && (ch == '-' || ch == '+')))
        .map(|(_, ch)| ch)
        .collect();
    digits.parse().unwrap_or(0)
}

/// `sscanf("%d,%d,%d,%d")` над ячейкой `region*`.
fn parse_rect(cell: &str) -> Option<CellRect> {
    let mut parts = cell.trim().split(',');
    let mut next = || parts.next()?.trim().parse::<i32>().ok();
    Some(CellRect {
        x0: next()?,
        y0: next()?,
        x1: next()?,
        y1: next()?,
    })
}

// ---------------------------------------------------------------------------------------------
// Мост к предметам порта
// ---------------------------------------------------------------------------------------------

/// Собрать [`ItemFacts`] для предмета порта — то, что оригинал прочитал бы у его `ThingInfo`.
///
/// Возвращает `None`, когда предмет НАЗЫВАЕТ запись, которой в таблицах нет, — то есть когда
/// порт про этот предмет не знает ничего. Ключ и запись энциклопедии не называют записи в
/// принципе ([`Carried::Key`] — это уже сказано в [`super::inventory`]), поэтому у них все
/// геттеры нулевые и это не «неизвестно», а «требований нет»: в шипнутом `equipment.txt` у 28
/// строк-ключей колонка `wisdom` и вовсе прочерк. Деньгам запись тоже не нужна:
/// [`group_accepts_kind`] отвергает их до всего остального.
///
/// **Веса у боеприпасов нет**: `ammunition.txt` не имеет колонки `weight` вовсе (это уже
/// зафиксировано в [`super::items`]), поэтому вес стопки патронов здесь `0.0` — и цена её
/// подъёма с земли равна ровно одному очку хода, потому что `sub_5275C0` поднимает нулевую
/// добавку до единицы.
#[must_use]
pub fn facts_for(item: &Carried, tables: &ItemTables) -> Option<ItemFacts> {
    let kind_bits = kind_of(item).bits();
    let mut facts = ItemFacts {
        kind: kind_bits,
        ..ItemFacts::default()
    };
    match item {
        Carried::Weapon { .. } => {
            let weapon = item.weapon(tables)?;
            facts.weight = weapon.weight;
            facts.wisdom.common = weapon.wisdom;
            facts.strength.firearm = weapon.strength;
        }
        Carried::Ammo { .. } => {
            // Запись нужна только чтобы отличить известный патрон от выдуманного.
            item.ammo(tables)?;
        }
        Carried::Grenade(_) => {
            let grenade = item.grenade(tables)?;
            facts.weight = grenade.weight;
            facts.wisdom.common = grenade.wisdom;
            facts.strength.grenade = grenade.strength;
        }
        Carried::Armor(_) => {
            let armor = item.armor(tables)?;
            facts.weight = armor.weight;
            facts.helmet = armor_is_helmet(&armor.armor_type);
            facts.scuba = armor_is_scuba(&armor.suit);
            facts.strength.armor = armor.strength;
            facts.equip.wear_armor = armor.mp_to_activate;
        }
        Carried::Implant(_) => {
            let equipment = item.equipment(tables)?;
            facts.weight = equipment.weight;
            facts.wisdom.equipment = equipment.wisdom.unwrap_or(0);
            facts.equip.implant = equipment.mp_to_activate.unwrap_or(0);
        }
        Carried::Camera(_) | Carried::Shield(_) | Carried::Scanner(_) | Carried::Medikit { .. } => {
            let equipment = item.equipment(tables)?;
            facts.weight = equipment.weight;
            facts.wisdom.equipment = equipment.wisdom.unwrap_or(0);
        }
        Carried::Money(_) | Carried::Key(_) | Carried::Info { .. } => {}
    }
    Some(facts)
}

/// Сколько ячеек занимает предмет — `item_width × item_height` его строки таблицы.
///
/// Колонки есть у всех пяти таблиц предметов ([`super::items::ItemCommon`]), и это ровно та
/// пара, которую сетка слота резервирует под иконку.
#[must_use]
pub fn footprint(item: &Carried, tables: &ItemTables) -> Option<(i32, i32)> {
    // ⭐ KDR-93: деньги — полноценный тип оригинала (`kind == 64`, `sub_52D0E0` отвергает
    // их до таблицы переходов), они лежат в окнах-хранилищах (`storage items(money1000)`,
    // банкомат china_town) и обязаны занимать ячейку полки: вид предмета оригинала
    // (`SEItemView`, `sub_4834C0`) занимает свой бокс всегда — нет картинки, рисуется
    // `wrong_image.tga` [аннотация 0x4834C0]. Без футпринта раскладка уводила предмет
    // в overflow, и окно банкомата было пустым НАРИСОВАННО при полном состоянии.
    //
    // ⭐ (4, 2) — с ДАННЫХ, не с головы: ячейка = 10 px ([ДИЗ 0x486129]:
    // `lea eax,[ebx+ebx*4]; lea eax,[esi+eax*2]` — умножение на 10); родственная авторская
    // иконка `moneycase.tga` — РОВНО 40×20 px = 4×2 ячейки [ДАН, ресурсы КДР], сама
    // `money.tga` — 43×21 px: бокс 4×2 при 1:1-центровке `sub_4834C0` она перекрывает
    // на 3 px, что штатно. Пропорции — оригинальной эпохи, а не модовой перерисовки:
    // рядом в `kdr_pictures.pak` лежат `moneycase.tga.old` (2002) и `money.tga.old`
    // (2001) с ТЕМИ ЖЕ 40×20 и 43×21 [ДАН]; в стоковом Pictures.pak 1.64 иконки денег
    // нет вовсе (единственный «money» — текстура мебельной модели
    // `Textures/Power_of_Law/Furniture/MoneyCase.DDS`). ⚠️ ThingInfo денег в бинарнике
    // не прочитано (w/h недоказаны напрямую) — правило порта, поставленное на данные;
    // см. kdgame-kdr93.jsonl (unresolved по ThingInfo).
    if matches!(item, Carried::Money(_)) {
        return Some((4, 2));
    }
    // ⭐ KDR-101: ключ получает бокс СВОЕЙ строки `equipment.txt`. У оригинала запись ключа
    // -- `KeyInfo` (класс 128 [ДИЗ sub_534D60 @ 0x534D60: `push 0x80` в общий init
    // sub_535240, затем vtable 0x691ABC]), живёт в реестре записей по паре (класс, имя)
    // [ДИЗ sub_52B060 @ 0x52B060: `sub_4FB390` = `[rec+0x14]` + strcmp имени из `[rec+8]`].
    // Бокс полки -- пара ThingInfo+0x1C/+0x20 в ЯЧЕЙКАХ по 10 px: вид предмета (`SEItemView`,
    // sub_4834C0) строит бокс `10*w × 10*h` и центрирует картинку 1:1 [ДИЗ sub_4834C0 @
    // 0x4834C0: `(10*w - imgW)/2`; пара берётся из записи вещи [ДИЗ sub_5164E0 @ 0x5164E0:
    // `return *(this+4)` -- запись из вещи; sub_516330 @ 0x516330: `return this + 28`]].
    // Значения пары -- [ДАН] колонки `item_width`/`item_height` его же строки таблицы
    // (имена колонок в exe: 0x691F88/0x691F94, их читает инициализатор индексов колонок
    // sub_540CE0-семья): picklock 2×6, keylock/old_key/security_pass 3×2,
    // passkey/samlee_key/electronic_key_1 2×2 -- все 25 `key()` имён скриптов строки имеют.
    // ⚠️ Писателя пары +0x1C/+0x20 в ThingInfo корпусом не найдено (греп дизасма
    // 0x515000-0x5A0000 пуст) -- решение стоит на [ДАН]-колонках таблицы; см.
    // kdgame-kdr101.jsonl. Имени без строки отвечаем None -- бокс не выдумывается.
    if let Carried::Key(name) = item {
        return tables
            .equipment
            .get(name.as_str())
            .map(|row| (row.common.item_width, row.common.item_height));
    }
    let common = match (
        item.weapon(tables),
        item.ammo(tables),
        item.armor(tables),
        item.grenade(tables),
        item.equipment(tables),
    ) {
        (Some(weapon), ..) => &weapon.common,
        (_, Some(ammo), ..) => &ammo.common,
        (_, _, Some(armor), ..) => &armor.common,
        (_, _, _, Some(grenade), _) => &grenade.common,
        (_, _, _, _, Some(equipment)) => &equipment.common,
        _ => return None,
    };
    Some((common.item_width, common.item_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INVENTORY_SLOTS: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_GROUND\t410\t430\t27\t13\t0\t1\t1\tpictures/interface/InventoryScreen/ground_s.tga\t411\t430\tto_right\t0\t\t\t\r\n\
S_BACKPACK\t420\t309\t29\t10\t0\t0\t0\tpictures/interface/InventoryScreen/backpack_s.tga\t420\t308\t\t1\t0,0,21,6\t\t\r\n\
S_HANDS\t430\t220\t16\t4\t1\t1\t0\tpictures/interface/InventoryScreen/hands_s.tga\t431\t220\t\t0\t\t\t\r\n";

    fn slots() -> SlotTable {
        SlotTable::parse("InventorySlots.txt", INVENTORY_SLOTS).expect("таблица слотов")
    }

    /// ⭐ KDR-93: деньги занимают авторский бокс 4×2 ячейки (moneycase.tga ровно 40×20,
    /// ячейка = 10 px) -- без этого окно-хранилище банкомата пусто нарисованным.
    #[test]
    fn money_has_the_authored_shelf_footprint() {
        let tables = ItemTables::default();
        assert_eq!(
            footprint(&Carried::Money(Some(1000)), &tables),
            Some((4, 2)),
            "money(1000) обязана стоять на полке окна, а не уходить в overflow"
        );
    }

    /// ⭐ KDR-101: ключ получает бокс СВОЕЙ строки `equipment.txt`. [ДАН] у ключей он
    /// разный (picklock 2×6 против passkey 2×2 -- те же числа, что в шипнутой таблице),
    /// одной константой на весь класс его не поставить. Имени без строки бокс не
    /// выдумывается -- как у любого предмета, которого таблица не знает.
    #[test]
    fn key_footprint_is_its_own_equipment_row() {
        use crate::logic::items::EquipmentInfo;

        let mut tables = ItemTables::default();
        let mut picklock = EquipmentInfo::default();
        picklock.common.sys_name = "picklock".to_owned();
        picklock.common.item_width = 2;
        picklock.common.item_height = 6;
        tables.equipment.insert("picklock".to_owned(), picklock);
        let mut passkey = EquipmentInfo::default();
        passkey.common.sys_name = "passkey".to_owned();
        passkey.common.item_width = 2;
        passkey.common.item_height = 2;
        tables.equipment.insert("passkey".to_owned(), passkey);

        assert_eq!(
            footprint(&Carried::Key("picklock".to_owned()), &tables),
            Some((2, 6)),
            "футпринт ключа -- item_width×item_height его строки equipment.txt"
        );
        assert_eq!(
            footprint(&Carried::Key("passkey".to_owned()), &tables),
            Some((2, 2)),
            "другой ключ -- другой бокс: одной константой класс не покрыть"
        );
        assert_eq!(
            footprint(&Carried::Key("нет такого".to_owned()), &tables),
            None,
            "имени без строки таблицы бокс не выдумывается"
        );
    }

    #[test]
    fn the_sixteen_columns_read_as_the_shipped_slots() {
        let table = slots();
        assert_eq!(table.len(), 3);
        let ground = table.get("S_GROUND").expect("S_GROUND");
        assert_eq!((ground.x, ground.y), (410, 430));
        assert_eq!((ground.width, ground.height), (27, 13));
        assert_eq!(ground.capacity, Capacity::Unlimited);
        assert_eq!(ground.expansion, Some(Expansion::ToRight));
        assert_eq!(ground.region(), [410, 430, 680, 560]);
    }

    /// `left_align` попадает в поле ИНВЕРТИРОВАННЫМ, а `always_busy` -- это СЧЁТЧИК.
    #[test]
    fn left_align_is_inverted_and_always_busy_is_a_count() {
        let table = slots();
        let ground = table.get("S_GROUND").expect("S_GROUND");
        let backpack = table.get("S_BACKPACK").expect("S_BACKPACK");
        assert!(!ground.left_align, "в файле 1 -> поле false");
        assert!(backpack.left_align, "в файле 0 -> поле true");
        assert!(ground.always_busy.is_empty());
        assert_eq!(
            backpack.always_busy,
            vec![CellRect {
                x0: 0,
                y0: 0,
                x1: 21,
                y1: 6
            }]
        );
    }

    /// `unlimited` переопределяет `one_item`, а не наоборот.
    #[test]
    fn hands_is_one_item_and_ground_is_unlimited() {
        let table = slots();
        assert_eq!(
            table.get("S_HANDS").expect("S_HANDS").capacity,
            Capacity::OneItem
        );
        assert_eq!(
            table.get("S_GROUND").expect("S_GROUND").capacity,
            Capacity::Unlimited
        );
    }

    /// У рюкзака навсегда занят прямоугольник `0,0,21,6`: свободна Г-образная зона в 164 ячейки
    /// из 290.
    #[test]
    fn the_backpack_keeps_its_l_shaped_free_area() {
        let backpack = slots().get("S_BACKPACK").expect("S_BACKPACK").grid();
        let free = (0..backpack.width())
            .flat_map(|x| (0..backpack.height()).map(move |y| (x, y)))
            .filter(|&(x, y)| backpack.cell(x, y) == Some(CELL_FREE))
            .count();
        assert_eq!(free, 29 * 10 - 21 * 6);
        assert_eq!(free, 164);
        assert!(!backpack.cell_is_open(0, 0), "угол занят навсегда");
        assert!(backpack.cell_is_open(22, 0));
    }

    #[test]
    fn a_pixel_maps_to_a_cell_by_truncation_towards_zero() {
        assert_eq!(Grid::pixel_to_cell(415, 435, 410, 430, (0, 0)), (0, 0));
        assert_eq!(Grid::pixel_to_cell(425, 449, 410, 430, (0, 0)), (1, 1));
        // Слева от сетки -- ноль, а не -1: деление в C усекает К НУЛЮ.
        assert_eq!(Grid::pixel_to_cell(405, 425, 410, 430, (0, 0)), (0, 0));
        assert_eq!(Grid::pixel_to_cell(399, 419, 410, 430, (0, 0)), (-1, -1));
        // Абсолютное смещение виджета вычитается вместе с началом региона.
        assert_eq!(Grid::pixel_to_cell(430, 450, 410, 430, (10, 10)), (1, 1));
    }

    #[test]
    fn money_goes_nowhere_and_a_helmet_only_to_the_head() {
        for group in 0..=8 {
            assert!(!group_accepts_kind(kind::MONEY, group, false));
        }
        assert!(group_accepts_kind(kind::ARMOR, 1, true));
        assert!(!group_accepts_kind(kind::ARMOR, 1, false));
        assert!(group_accepts_kind(kind::ARMOR, 2, false));
        assert!(!group_accepts_kind(kind::ARMOR, 2, true));
        assert!(group_accepts_kind(kind::IMPLANT, 6, false));
        assert!(!group_accepts_kind(kind::FIREARM, 6, false));
        for &hand in &kind::HANDS_SET {
            assert!(group_accepts_kind(hand, 3, false), "kind {hand} в руки");
        }
        assert!(!group_accepts_kind(kind::AMMO, 3, false));
        // Карманы берут что угодно, кроме денег.
        for group in [4, 5, 7] {
            assert!(group_accepts_kind(kind::AMMO, group, false));
            assert!(group_accepts_kind(kind::ARMOR, group, true));
        }
        // Псевдогруппа 8 и резерв 0 не берут ничего.
        assert!(!group_accepts_kind(kind::AMMO, 0, false));
        assert!(!group_accepts_kind(kind::AMMO, 8, false));
    }

    /// `sub_52E620` -- тот же предикат, урезанный до групп 1, 2, 3, 6.
    #[test]
    fn only_the_four_worn_groups_check_requirements() {
        for kind_bits in [kind::FIREARM, kind::AMMO, kind::ARMOR, kind::IMPLANT] {
            for group in 0..=8 {
                let worn = group_is_worn(kind_bits, group, true);
                let accepts = group_accepts_kind(kind_bits, group, true);
                if matches!(group, 1 | 2 | 3 | 6) {
                    assert_eq!(worn, accepts, "kind {kind_bits}, группа {group}");
                } else {
                    assert!(!worn, "kind {kind_bits}, группа {group}");
                }
            }
        }
    }

    #[test]
    fn the_pickup_price_is_at_least_one_move_point() {
        let free = EquipCosts::default();
        // Ничего не весящий предмет с земли стоит 1: ноль поднимается до единицы.
        assert_eq!(mp_cost(Source::Ground, 7, kind::AMMO, 0.0, free, false), 1);
        // Вес округляется ВВЕРХ.
        assert_eq!(mp_cost(Source::Ground, 7, kind::AMMO, 0.1, free, false), 1);
        assert_eq!(mp_cost(Source::Ground, 7, kind::AMMO, 5.0, free, false), 5);
        assert_eq!(mp_cost(Source::Ground, 7, kind::AMMO, 5.1, free, false), 6);
        assert_eq!(
            mp_cost(Source::Ground, 7, kind::AMMO, 28.0, free, false),
            28
        );
        // Не с земли вес не считается вовсе.
        assert_eq!(mp_cost(Source::Held, 7, kind::AMMO, 28.0, free, false), 0);
        // `extra` -- ровно +2, и он применяется ПОСЛЕ веса.
        assert_eq!(mp_cost(Source::Ground, 7, kind::AMMO, 5.0, free, true), 7);
    }

    #[test]
    fn wearing_something_costs_its_own_price_and_the_weight_on_top() {
        let costs = EquipCosts {
            wear_armor: 40,
            take_in_hands: 3,
            implant: 12,
        };
        assert_eq!(
            mp_cost(Source::Held, 2, kind::ARMOR, 14.0, costs, false),
            40
        );
        assert_eq!(
            mp_cost(Source::Ground, 2, kind::ARMOR, 14.0, costs, false),
            54
        );
        assert_eq!(
            mp_cost(Source::Held, 6, kind::IMPLANT, 0.0, costs, false),
            12
        );
        assert_eq!(mp_cost(Source::Held, 3, 1024, 0.0, costs, false), 3);
        // Пара (группа, тип) должна совпасть ЦЕЛИКОМ.
        assert_eq!(
            mp_cost(Source::Held, 3, kind::FIREARM, 0.0, costs, false),
            0
        );
        assert_eq!(mp_cost(Source::Held, 7, kind::ARMOR, 0.0, costs, false), 0);
    }

    fn taker() -> Taker {
        Taker {
            move_points: 100,
            wisdom: 50,
            strength: 50,
            can_use_scuba: true,
        }
    }

    #[test]
    fn the_refusal_codes_come_in_the_originals_order() {
        let mut item = ItemFacts {
            kind: kind::ARMOR,
            ..ItemFacts::default()
        };
        // 3: тип не подходит слоту -- проверяется ПЕРВЫМ.
        assert_eq!(
            can_take(Source::Ground, &taker(), &item, 6, false, true),
            Refusal::UnsuitablePack
        );
        // 6: очков хода не хватает -- и только В БОЮ.
        item.weight = 200.0;
        let poor = Taker {
            move_points: 1,
            ..taker()
        };
        assert_eq!(
            can_take(Source::Ground, &poor, &item, 7, false, true),
            Refusal::NoMovePoints
        );
        assert_eq!(
            can_take(Source::Ground, &poor, &item, 7, false, false),
            Refusal::None,
            "вне боя очки хода не проверяются вовсе"
        );
        // ...а `Source::SkipMovePoints` не проверяет их даже в бою.
        assert_eq!(
            can_take(Source::SkipMovePoints, &poor, &item, 7, false, true),
            Refusal::None
        );
        // 5: силы не хватает (кармана это не касается -- он не «надеваемый»).
        item.weight = 0.0;
        item.strength.armor = 120;
        assert_eq!(
            can_take(Source::Ground, &taker(), &item, 2, false, true),
            Refusal::NoStrength
        );
        assert_eq!(
            can_take(Source::Ground, &taker(), &item, 7, false, true),
            Refusal::None
        );
        // 1: скафандр -- последним, и только для группы 2.
        item.strength.armor = 0;
        item.scuba = true;
        let landlubber = Taker {
            can_use_scuba: false,
            ..taker()
        };
        assert_eq!(
            can_take(Source::Ground, &landlubber, &item, 2, false, true),
            Refusal::Scuba
        );
        assert_eq!(
            can_take(Source::Ground, &landlubber, &item, 7, false, true),
            Refusal::None
        );
    }

    /// 4 идёт РАНЬШЕ 5: интеллект проверяется до силы.
    #[test]
    fn wisdom_is_checked_before_strength() {
        let item = ItemFacts {
            kind: kind::FIREARM,
            wisdom: WisdomGetters {
                common: 90,
                ..WisdomGetters::default()
            },
            strength: StrengthGetters {
                firearm: 90,
                ..StrengthGetters::default()
            },
            ..ItemFacts::default()
        };
        assert_eq!(
            can_take(Source::Held, &taker(), &item, 3, false, true),
            Refusal::NoWisdom
        );
    }

    #[test]
    fn every_refusal_names_a_string_key() {
        for code in 1..=8 {
            let refusal = Refusal::from_code(code).expect("код отказа");
            assert!(refusal_message(refusal).is_some(), "код {code}");
        }
        assert_eq!(refusal_message(Refusal::None), None);
        assert_eq!(
            refusal_message(Refusal::PackIsFull),
            Some("aiu_pack_is_full"),
            "опечатка авторов повторена буквально"
        );
    }

    /// Броня получает `SlotId = 8`, как имплант, и это НЕ опечатка порта.
    #[test]
    fn the_body_strategy_keeps_the_originals_slot_id_of_eight() {
        let body = strategy_for_id(2).expect("id 2");
        assert_eq!(body.slot_id, 8);
        assert_eq!(body.group, Some(Group::Body));
        assert_eq!(body.group.map(Group::code), Some(2));
        assert_eq!(strategy_for_id(8).expect("id 8").slot_id, 8);
        assert_eq!(strategy_for_id(6).expect("id 6").slot_id, 6);
    }

    /// Поле `+16` каждой стратегии -- буквально код группы хранилища.
    #[test]
    fn every_strategy_names_a_storage_group_except_ground_and_market() {
        for id in 1..=9 {
            let def = strategy_for_id(id).expect("стратегия");
            match def.kind {
                StrategyKind::Ground | StrategyKind::Market => assert!(def.group.is_none()),
                _ => assert!(def.group.is_some(), "id {id}"),
            }
        }
        assert_eq!(strategy_for_id(10), None);
        assert_eq!(strategy_for_id(0), None);
    }

    #[test]
    fn the_ground_and_the_counter_accept_anything() {
        for refusal in 1..=8 {
            let refusal = Refusal::from_code(refusal).expect("код");
            assert!(strategy_accepts(StrategyKind::Ground, refusal));
            assert!(strategy_accepts(StrategyKind::Market, refusal));
            // Броня глотает ровно 7 и 8.
            let swallowed = matches!(refusal, Refusal::CannonSpacesuit | Refusal::SpacesuitCannon);
            assert_eq!(strategy_accepts(StrategyKind::Body, refusal), swallowed);
            assert!(!strategy_accepts(StrategyKind::Human, refusal));
        }
    }

    #[test]
    fn both_screens_bind_every_row_to_a_real_strategy() {
        for (name, id, _) in INVENTORY_SLOT_BINDINGS {
            assert!(strategy_for_id(id).is_some(), "{name}");
        }
        for (name, id, _) in TRADE_SLOT_BINDINGS {
            assert!(strategy_for_id(id).is_some(), "{name}");
        }
        // Руки на ОБОИХ экранах обёрнуты `UnloadingDecorator`, которого роадмап не знал.
        assert_eq!(INVENTORY_SLOT_BINDINGS[4].2, Some(Decorator::Unloading));
        assert_eq!(TRADE_SLOT_BINDINGS[5].2, Some(Decorator::Unloading));
        assert_eq!(TRADE_SLOT_BINDINGS[0].2, Some(Decorator::MarketSlot));
    }

    #[test]
    fn a_partial_merge_returns_zero_and_still_moves_the_rounds() {
        // Полное слияние: источник исчезает.
        let full = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 10, 5);
        assert!(full.consumed);
        assert_eq!((full.source, full.dest), (10, 15));
        // Частичное: возврат 0, но счётчики уже другие.
        let partial = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 25, 20);
        assert!(!partial.consumed, "оригинал возвращает 0");
        assert!(partial.changed, "и всё-таки предметы изменены");
        assert_eq!((partial.source, partial.dest), (15, 30));
        // Приёмник полон -- не трогаем ничего.
        let full_dest = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 5, 30);
        assert!(!full_dest.consumed && !full_dest.changed);
        // Ровно впритык -- это ещё полное слияние (`free >= count`).
        let exact = merge_stacks(kind::AMMO, kind::AMMO, true, 30, 10, 20);
        assert!(exact.consumed);
        assert_eq!(exact.dest, 30);
    }

    #[test]
    fn only_ammunition_of_the_same_name_merges() {
        assert!(!merge_stacks(kind::AMMO, kind::AMMO, false, 30, 5, 5).changed);
        assert!(!merge_stacks(kind::FIREARM, kind::AMMO, true, 30, 5, 5).changed);
        assert!(!merge_stacks(kind::AMMO, kind::FIREARM, true, 30, 5, 5).changed);
    }

    /// Предикат совместимости СИММЕТРИЧЕН: `sub_528780` -- та же проверка наоборот.
    #[test]
    fn a_cartridge_fits_a_barrel_in_either_order() {
        assert!(ammo_fits_weapon(kind::AMMO, 1.1, kind::FIREARM, 1.1));
        assert!(ammo_fits_weapon(kind::FIREARM, 1.1, kind::AMMO, 1.1));
        assert!(!ammo_fits_weapon(kind::AMMO, 1.1, kind::FIREARM, 2.0));
        assert!(!ammo_fits_weapon(kind::AMMO, 1.1, kind::AMMO, 1.1));
        assert!(
            !ammo_fits_weapon(kind::AMMO, f32::NAN, kind::FIREARM, f32::NAN),
            "сравнение float'ов как есть: NaN не равен ничему"
        );
    }

    #[test]
    fn an_unlimited_slot_grows_instead_of_refusing() {
        let mut grid = Grid::new(0, 0, 2, 1);
        grid.set_capacity(Capacity::Unlimited);
        grid.set_expansion(Expansion::ToRight);
        assert_eq!(grid.place(2, 1), Some(Placed { x: 0, y: 0 }));
        assert_eq!(grid.place(2, 1), Some(Placed { x: 2, y: 0 }));
        assert_eq!(grid.width(), 4, "сетка выросла на два столбца");
        let mut down = Grid::new(2, 1, 2, 1);
        down.set_capacity(Capacity::Unlimited);
        down.set_expansion(Expansion::ToDown);
        assert_eq!(down.place(2, 1), Some(Placed { x: 0, y: 0 }));
        assert_eq!(down.place(2, 1), Some(Placed { x: 0, y: 1 }));
        assert_eq!(down.height(), 2);
    }

    #[test]
    fn a_one_item_slot_holds_exactly_one_thing() {
        let mut hands = slots().get("S_HANDS").expect("S_HANDS").grid();
        assert_eq!(hands.capacity_mode(), Capacity::OneItem);
        assert_eq!(hands.place(6, 2), Some(Placed { x: 0, y: 0 }));
        // Позиция всегда (0,0), но сетка при этом НЕ помечена -- второй предмет всё равно влезет,
        // пока слот пуст. Пометить его -- дело укладчика; здесь важно, что позиция не считается.
        assert_eq!(hands.place(1, 1), Some(Placed { x: 0, y: 0 }));
        hands.fill_rect(
            CellRect {
                x0: 0,
                y0: 0,
                x1: 1,
                y1: 1,
            },
            CELL_TAKEN,
        );
        assert_eq!(hands.place(1, 1), None, "слот занят");
    }

    #[test]
    fn a_normal_slot_refuses_what_does_not_fit() {
        let mut backpack = slots().get("S_BACKPACK").expect("S_BACKPACK").grid();
        assert_eq!(backpack.capacity_mode(), Capacity::Normal);
        // Рюкзак -- ЕДИНСТВЕННЫЙ шипнутый слот с `left_align` (после инверсии -- `true`), то есть
        // `sub_485E00`: столбцы СПРАВА НАЛЕВО. Сетка 29×10, `21×6` в левом верхнем углу занято
        // навсегда, поэтому первый же столбец скана (`x = 29 - 2 = 27`) свободен с самого верха.
        assert!(backpack.fills_from_right());
        assert_eq!(backpack.place(2, 2), Some(Placed { x: 27, y: 0 }));
        assert!(!backpack.fits(27, 0, 1, 1), "ячейка занята предметом");
        // Ничто шире всей сетки не влезает.
        assert_eq!(backpack.place(30, 1), None);
        // 8×6 не помещается под самый верх -- там уже лежит первый предмет, -- и съезжает вниз,
        // оставаясь в самом правом годном столбце.
        assert_eq!(backpack.place(8, 6), Some(Placed { x: 21, y: 2 }));
        assert_eq!(backpack.place(9, 6), None);
    }

    /// ⛔ Реконструкция, прожившая до 2026-08-12, ОПРОВЕРГНУТА дизассемблером
    /// (`docs/audit/m8/recon-drop-tail.md` §5): направление скана берётся из `left_align`
    /// (`engine[12]`), а не из `expansion_mode` (`engine[10]`), и обе ветки идут по столбцам.
    /// Тест держит обе стороны развилки, чтобы возврат к прежнему чтению уронил гейт.
    #[test]
    fn the_scan_direction_comes_from_left_align_and_not_from_expansion_mode() {
        let table = slots();
        let backpack_def = table.get("S_BACKPACK").expect("S_BACKPACK");
        let ground_def = table.get("S_GROUND").expect("S_GROUND");
        // Шипнутые данные: направление и рост разведены по РАЗНЫМ колонкам.
        assert!(backpack_def.left_align, "S_BACKPACK -- набивка справа");
        assert!(!ground_def.left_align, "S_GROUND -- набивка слева");
        assert_eq!(backpack_def.expansion, None);
        assert_eq!(ground_def.expansion, Some(Expansion::ToRight));

        // Одна и та же пустая сетка 29×10 без запретной зоны, отличается только направлением.
        let mut from_right = Grid::new(0, 0, 29, 10);
        from_right.set_fill_from_right(true);
        let mut from_left = Grid::new(0, 0, 29, 10);
        from_left.set_fill_from_right(false);
        assert_eq!(from_right.place(2, 2), Some(Placed { x: 27, y: 0 }));
        assert_eq!(from_left.place(2, 2), Some(Placed { x: 0, y: 0 }));
        assert_ne!(
            from_right.place(2, 2),
            from_left.place(2, 2),
            "если направление перестало зависеть от left_align -- реконструкция вернулась"
        );

        // А `expansion_mode` на порядок скана не влияет вовсе: две сетки с ОДИНАКОВЫМ
        // `left_align` и РАЗНЫМ ростом кладут предмет в одну и ту же ячейку.
        let mut to_right = Grid::new(0, 0, 29, 10);
        to_right.set_expansion(Expansion::ToRight);
        let mut to_down = Grid::new(0, 0, 29, 10);
        to_down.set_expansion(Expansion::ToDown);
        assert_eq!(to_right.place(3, 2), to_down.place(3, 2));
        // И обход именно ПО СТОЛБЦАМ: второй предмет уходит ВНИЗ того же столбца (`0,2`), а не
        // вправо в соседний (`3,0`), как было бы при построчном скане.
        assert_eq!(to_right.place(3, 2), Some(Placed { x: 0, y: 2 }));
        assert_ne!(
            to_down.place(3, 2),
            Some(Placed { x: 3, y: 0 }),
            "построчный обход -- это и есть опровергнутая реконструкция"
        );
    }

    /// Растущая сетка растёт ОДИН раз и сразу на весь размер предмета, после чего делает ровно
    /// одну повторную попытку (`sub_484100`, ветка `engine[11] == 2`).
    #[test]
    fn an_unlimited_slot_grows_once_by_the_whole_item() {
        let mut ground = Grid::new(0, 0, 2, 2);
        ground.set_capacity(Capacity::Unlimited);
        ground.set_expansion(Expansion::ToRight);
        // 2×2 занимает сетку целиком, роста не потребовалось.
        assert_eq!(ground.place(2, 2), Some(Placed { x: 0, y: 0 }));
        assert_eq!(ground.width(), 2);
        // Следующий предмет 3×2 не влезает -- сетка вырастает СРАЗУ на три столбца.
        assert_eq!(ground.place(3, 2), Some(Placed { x: 2, y: 0 }));
        assert_eq!(ground.width(), 5);
        assert_eq!(ground.height(), 2);

        let mut counter = Grid::new(0, 0, 2, 2);
        counter.set_capacity(Capacity::Unlimited);
        counter.set_expansion(Expansion::ToDown);
        assert_eq!(counter.place(2, 2), Some(Placed { x: 0, y: 0 }));
        assert_eq!(counter.place(2, 3), Some(Placed { x: 0, y: 2 }));
        assert_eq!(counter.height(), 5);
        assert_eq!(counter.width(), 2);

        // Рост ОДНОКРАТНЫЙ: предмет выше двух ростов подряд не пролезает.
        let mut narrow = Grid::new(0, 0, 1, 1);
        narrow.set_capacity(Capacity::Unlimited);
        narrow.set_expansion(Expansion::ToDown);
        assert_eq!(
            narrow.place(2, 1),
            None,
            "рост идёт вниз, ширина не меняется"
        );
    }
}
