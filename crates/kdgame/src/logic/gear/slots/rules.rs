//! Правила слотов: вид предмета, требования мудрости/силы, цена в ОД, отказ и `can_take`.

use super::*;

/// Тип предмета так, как его знает ПОРТ: шесть доказанных битов плюс «одно из четырёх».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Firearm,
    Ammo,
    Grenade,
    Implant,
    Armor,
    Money,
    /// `32` / `256` / `512` / `1024`: какой именно, разведка не доказала, и ни один предикат модуля
    /// их не различает.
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

/// Тип предмета порта — какой бит вернул бы `sub_4FB390` (`0x4FB390`: `mov eax,[ecx+0x14]; ret`).
/// Он читает поле, заполняемое фабрикой предметов оригинала; у порта предмет — [`Carried`], поэтому
/// соответствие строится по варианту.
/// Читатель поля `[ecx+0x14]` — `sub_4FB390`.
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
/// У порта поле `+0x68` — колонка `armors.txt::type`: `energy` = шлем, `strike` = корпус
/// (обоснование данными, а не парсером — модульный док).
#[must_use]
pub fn armor_is_helmet(armor_type: &str) -> bool {
    armor_type.trim() == "energy"
}

/// `sub_53BC40` (`0x53BC40`: `cmp [ecx+0x64], 6; sete al`) — скафандр ли эта броня.
/// У порта поле `+0x64` — колонка `armors.txt::suit`; та же проверка уже в
/// [`super::movepoints::wears_scuba`](crate::logic::motion::movepoints::wears_scuba).
#[must_use]
pub fn armor_is_scuba(suit: &str) -> bool {
    suit.trim() == "scuba"
}

// Тип против группы

/// `sub_52D0E0` (`0x52D0E0`) — можно ли положить предмет этого типа в эту группу хранилища. Таблица
/// переходов `0x52D16C`, девять входов (группы 0..8); больше 8 отсекает `cmp edx, 8; ja`. Деньги
/// (`kind == 64`) отвергаются ДО таблицы: им нет места нигде.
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

/// `sub_52E620` (`0x52E620`) — надеваемый ли это слот, то есть проверять ли силу и интеллект.
/// Таблица переходов `0x52E6A4`, шесть входов (`group - 1`, группы 1..6); группы 4 и 5 ведут в
/// общий `return 0`. Для групп 1, 2, 3 и 6 множества типов совпадают с [`group_accepts_kind`]
/// БУКВАЛЬНО (те же адреса веток), так что отличие лишь в том, что для «карманов» (4, 5, 7) и
/// остального он `false`.
#[must_use]
pub fn group_is_worn(kind_bits: i32, group: usize, helmet: bool) -> bool {
    match group {
        1 | 2 | 3 | 6 => group_accepts_kind(kind_bits, group, helmet),
        _ => false,
    }
}

// Требования предмета

/// Три геттера требуемого ИНТЕЛЛЕКТА по типу предмета, как выбирает `sub_52CC90`.
/// Разные подклассы `ThingInfo` кладут по одному смещению разные величины — поэтому `sub_53BB60` в
/// [`merge_stacks`] означает ёмкость стопки, а здесь требуемый интеллект; значения приходят уже
/// разложенными по геттерам.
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
/// Переключатель прочитан дизассемблером (`0x52CCA8`: `cmp eax,0x20; jg; je`, затем цепочка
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

/// `sub_52CC20` (`0x52CC20`), первая половина — сколько силы требует предмет этого типа: `1 →
/// firearm`, `4 → grenade`, `16 → armor`, остальное `0` (`0x52CC38`: `dec eax; je`, `sub eax,3;
/// je`, `sub eax,0xC; jne`).
#[must_use]
pub fn strength_need(kind_bits: i32, getters: StrengthGetters) -> i32 {
    match kind_bits {
        kind::FIREARM => getters.firearm,
        kind::GRENADE => getters.grenade,
        kind::ARMOR => getters.armor,
        _ => 0,
    }
}

/// `sub_52CC90` целиком — хватает ли интеллекта (`setge`, то есть `>=`).
#[must_use]
pub fn meets_wisdom(wisdom: i32, kind_bits: i32, getters: WisdomGetters) -> bool {
    wisdom >= wisdom_need(kind_bits, getters)
}

/// `sub_52CC20` целиком — хватает ли силы.
#[must_use]
pub fn meets_strength(strength: i32, kind_bits: i32, getters: StrengthGetters) -> bool {
    strength >= strength_need(kind_bits, getters)
}

// Цена в очках хода

/// Три «цены надевания», каждая со своим геттером: `sub_5275C0` выбирает ОДНУ по паре (группа,
/// тип), присваиванием, а не сложением.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EquipCosts {
    /// `sub_537B50` = `[info+0x7C]` — надеть броню (группа 2, тип 16); у порта `armors.txt::mp_to_activate`.
    pub wear_armor: i32,
    /// `sub_4714C0` = `[info+0x64]` — взять в руки «оружие 1024» (группа 3, тип 1024).
    pub take_in_hands: i32,
    /// `sub_516430` = `[info+0x70]` — вживить имплант (группа 6, тип 8); у порта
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
    /// `2` — проверку очков хода пропустить (`0x527FBA`: `cmp [ebp+8], 2; je`).
    /// В drag&drop не встречается: так зовут только пути ИИ `sub_582F50`, `sub_5830C0`,
    /// `sub_599EA0`.
    SkipMovePoints = 2,
}

/// `sub_5275C0` (`0x5275C0`) — сколько очков хода стоит операция.
///
/// ```text
/// cost = 0
/// if group == 2 && kind == 16   : cost = costs.wear_armor      // 0x5275DC
/// if group == 3 && kind == 1024 : cost = costs.take_in_hands   // 0x5275F0
/// if group == 6 && kind == 8    : cost = costs.implant         // 0x527607
/// if source == Ground:                                         // 0x527616 cmp [ebp+8], 0
///     add   = (int)ceilf(weight * pick_up_mps_per_kg)          // 0x52762D mulss [0x703F1C]
///     cost += add != 0 ? add : 1                               // 0x527659 mov eax,1 / cmovne
/// return extra ? cost + 2 : cost                               // 0x527669 lea eax,[esi+2]
/// ```
///
/// Две ловушки (обе сработали при разведке): вес возвращается через x87 (`0x527623 call eax` +
/// `0x527625 fstp dword ptr [ebp+0x10]`), а множитель — SSE-константа `movss xmm0, [0x703F1C]`,
/// `fld` в теле нет. Округление: `ceil` в ДВОЙНОЙ точности (`cvtps2pd` → `call [0x6812B8]` →
/// `cvtpd2ps`), обратно в целое — `cvttss2si` (трункация одинарного значения). Ноль превращается в
/// единицу: минимальная цена подъёма 1.
///
/// `pick_up_mps_per_kg` — глобал `dword_703F1C`, который пишет читатель `unit_inv.txt`
/// ([`crate::logic::unit_inv::UnitInvExtra::pick_up_mps_per_kg`], образ 1.0).
#[must_use]
pub fn mp_cost(
    source: Source,
    group: usize,
    kind_bits: i32,
    weight: f32,
    costs: EquipCosts,
    extra: bool,
    pick_up_mps_per_kg: f32,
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
        let scaled = f64::from(weight * pick_up_mps_per_kg).ceil() as f32;
        let add = truncate_to_i32(scaled);
        cost = cost.wrapping_add(if add != 0 { add } else { 1 });
    }
    if extra {
        cost.wrapping_add(2)
    } else {
        cost
    }
}

/// `cvttss2si`: трункация к нулю, а НЕ насыщающее приведение Rust.
/// Всё, что не влезает в `i32` (включая `NaN` и бесконечности), даёт «целую неопределённость»
/// `0x80000000`; насыщающий `as` вернул бы `i32::MAX` — другую функцию (та же поправка в
/// `super::trade`).
pub(super) fn truncate_to_i32(value: f32) -> i32 {
    // Диапазон полуоткрытый: `2^31` уже не представимо, `-2^31` ещё представимо.
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

// Главный предикат приёма

/// Код отказа, который `sub_527F80` кладёт в пятый аргумент.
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
    /// `7` — `sub_527F80` не выдаёт; `BodySlotStrategy` его глотает.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    CannonSpacesuit = 7,
    /// `8` — то же.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    SpacesuitCannon = 8,
}

impl Refusal {
    /// Код отказа обратно в значение — для дифф-оракла и чтения чужих данных.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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

/// `sub_52BD10` (`0x52BD10`) — код отказа в ключ `Scripts/Logic/str_res.txt`. Таблица переходов
/// `0x52C080`, восемь входов (`reason - 1`); вне `1..=8` ничего не пишет. Указатели строк из
/// образа: `0x690F90`, `0x690FA4`, `0x690FB4`, `0x690FC4`, `0x690FD4`, `0x690FEC`, `0x691004`,
/// `0x69101C`. ⚠️ Опечатка `aiu_pack_is_full` (а не `aui_`) — авторская, в образе именно так; порт
/// повторяет, потому что ключ ищется в `str_res.txt` буквально.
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

/// Тот, кто берёт предмет: поля, которые `sub_527F80` спрашивает у персонажа, плюс коэффициент цены подъёма.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Taker {
    /// `sub_5B23E0(sub_516680(sub_538050(who)))` — текущие очки хода.
    pub move_points: i32,
    /// `sub_516C50` = `[stats+0x48] + [stats+0x20]` — интеллект, база плюс бонус.
    pub wisdom: i32,
    /// `sub_516760` = `[stats+0x54] + [stats+0x2C]` — сила, база плюс бонус.
    pub strength: i32,
    /// `sub_514BA0` = `[person+0x6E]` ⇒ `people.txt::can_use_scuba`.
    pub can_use_scuba: bool,
    /// Очков хода за килограмм поднятого с земли — не свойство персонажа, а глобал `dword_703F1C`
    /// из `unit_inv.txt` ([`crate::logic::unit_inv::UnitInvExtra::pick_up_mps_per_kg`]); едет
    /// здесь, потому что его читает цена ([`mp_cost`]) внутри того же предиката.
    pub pick_up_mps_per_kg: f32,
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

/// `sub_527F80` (`0x527F80`) — главный предикат приёма предмета в группу хранилища. Порядок
/// проверок — порядок инструкций, у каждой свой код отказа:
/// 1. `sub_52D0E0(item, group) == 0` → [`Refusal::UnsuitablePack`] (`0x527FA1`).
/// 2. Если `source != SkipMovePoints`: `mp < mp_cost(...)` И `sub_5C3800() == 0` →
///    [`Refusal::NoMovePoints`] (`0x527FF9`). `sub_5C3800` (`0x5C3800`: `mov ecx,[0x7112EC]; cmp
///    byte [ecx+0x10], 0; sete al`) — ИНВЕРТИРОВАННЫЙ боевой режим порта, как у
///    [`super::carried::reload_affordable`](crate::logic::gear::carried::reload_affordable): **вне боя очки хода не проверяются вовсе**.
/// 3. Если `sub_52E620(item, group)` (надеваемый слот): `sub_52CC90` → [`Refusal::NoWisdom`]
///    (`0x52802E`), затем `sub_52CC20` → [`Refusal::NoStrength`] (`0x528052`).
/// 4. Скафандр: `group == 2 && kind == 16 && sub_53BC40 && !sub_514BA0` → [`Refusal::Scuba`]
///    (`0x5280E2`).
/// 5. Иначе [`Refusal::None`]. `extra` (шестой аргумент, `+2` очка хода) в drag&drop всегда `0`:
///    `sub_5B0720` и `sub_5B06C0` передают литеральный ноль (`0x5B0730` / `0x5B06D0`). ⚠️ Мёртвый
///    хвост `0x528061..0x5280A0` (итератор по группе 2 и два геттера с выброшенными результатами)
///    не воспроизводится (модульный док).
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
        let cost = mp_cost(
            source,
            group,
            item.kind,
            item.weight,
            item.equip,
            extra,
            taker.pick_up_mps_per_kg,
        );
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
