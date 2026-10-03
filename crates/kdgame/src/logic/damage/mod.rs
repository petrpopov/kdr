//! Превращение урона оружия в очки HP тела: конвейер `sub_584D60`, по слоту за раз, через `sub_584750` и затем `sub_5844B0`.
//!
//! # Порядок важен
//!
//! Три вещи масштабируют урон до пула, и с усечением в конце они не коммутируют:
//!
//! 1. **броня** по зоне попадания, умноженная на множитель сзади, если стреляли со спины (`sub_537790`, зовётся дважды `sub_584750`, множители перемножаются);
//! 2. **затухание по дистанции**: `amount - distance * coefficient / 10.0` (`sub_527130`; `10.0f` по VA `0x703F0C`, байты `00 00 20 41`);
//! 3. произведение **зажимается в `[0, 1e10]`**, всё ещё внутри `sub_584750`;
//! 4. только затем `sub_5844B0` применяет **сопротивление**, и лишь к трём из семи типов урона.
//!
//! Сопротивление кусается по сумме, уже сниженной бронёй и дальностью, а не по сырой цифре таблицы.
//!
//! # Сопротивление — процент, усекается и НЕ зажимается
//!
//! `adj = (int)trunc(amount * (1.0f - resist * 0.01f))`: обе константы из PE (`1.0f` по VA `0x68210C`, `0.01f` по VA `0x6822EC`), усечение `cvttss2si`, к нулю. Зажима нет ни у множителя, ни у результата.
//! Отсутствие зажима ДОСТИЖИМО: колонки сопротивления `people.txt` доходят до `100`, но геттеры оригинала суммируют ДВА поля (базу и бонус снаряжения), и в `equipment.txt` есть импланты, добавляющие ровно к трём
//! сопротивляемым видам (`antishocker` +45 shock, `thermoregulator` +45 flame, `electric_implant` +90 electric). По 166 строкам один имплант выводит сумму выше `100` у 23 тел на shock, 22 на flame и 33 на electric; `motty`
//! доходит до `190` electric, множитель `-0.90`, и удар током ЛЕЧИТ это тело на девять десятых нанесённого. [`resisted`] воспроизводит это, а не зажимает (порт ведёт себя как оригинал, не чинит его).
//! Сторона имплантов не проведена, модуль берёт уже сложенное сопротивление.
//!
//! # Выстрел несёт ТРИ слота урона, применяются неодинаково
//!
//! [`shot_slots`] строит, [`apply_block`] запускает. Коротко: `weapon.basic + ammo.basic` с типом ПАТРОНА идёт прямо в пул HP без сопротивления, а `weapon.additional` и `ammo.additional` каждый идёт через [`route`] со своим типом.
//! Только физические виды попадают в бегущую сумму, решающую порог разрыва и реакцию на удар.
//!
//! # Чего модуль не делает
//!
//! Два из семи типов до HP не доходят: `shock` (2) идёт в один пул, который порт не моделирует, `electric` (4) в ещё два; [`DamageOutcome`] говорит об этом явно, а не молча кладёт их в здоровье (это выдумало бы урон, которого там нет).
//!
//! # Какую колонку брони читает зона
//!
//! `sub_537790` переключает код зоны на четыре поля брони (`+0x74`, `+0x6C`, `+0x78`, `+0x70`), в `armors.txt` ровно четыре колонки зон. Модуль называет зоны по колонкам, а нумерация — в [`super::hit_zone`]
//! (`1` голова, `2` тело, `3` руки, `4` ноги): бросок зоны `sub_584AF0` выдаёт коды в порядке `1, 3, 4, 2` по росту броска [дизассемблер, `0x584AF0..0x584B53`], а загрузчик `armors.txt` `sub_53E580` заполняет поля записи в порядке файла
//! `body -> legs -> hands -> head`, то есть `+108, +112, +120, +116`, что совпадает с шапкой ([`super::hit_zone::zone_code`]).
//!
//! # Броня защищает от ОДНОГО типа урона и ни от какого другого
//!
//! До зоны `sub_537790` сравнивает колонку `type` строки брони с типом масштабируемого слота и возвращает `0.0`, когда они различаются [дизассемблер, `0x537793` `mov ecx,[ecx+0x10]` / `0x537796` `mov eax,[ecx+0x68]` /
//! `0x537799` `cmp eax,[ebp+8]` / `0x53779C` `je` / `0x53779E` `fldz` / `ret 0xC`]. Этот `0.0` НЕ аннулирует попадание: `sub_584750` начинает бегущий множитель с `1.0` [дизассемблер, `0x584802` `movss xmm0,[0x68210C]`, по `0x68210C`
//! `00 00 80 3F` = `1.0f`; в слот множителя по `0x584812`] и перезаписывает его, только когда возвращённое ненулевое [дизассемблер, `0x58485B` `ucomiss xmm0,[0x682C0C]` (по `0x682C0C` `00 00 00 00` = `0.0f`), затем `lahf` / `test ah,0x44` /
//! `0x584866` `jnp` МИМО записи; вторая броня повторяет охрану по `0x5848C7` и умножает вместо присваивания]. Броня не того вида оставляет слот на ПОЛНОМ уроне: выстрел идёт как по голому телу.
//!
//! Охрана проверяет ВОЗВРАЩЁННОЕ ПРОИЗВЕДЕНИЕ, не сравнение типов: строка брони с колонкой зоны (или `rear_amplify`) ровно `0.0` пропускается так же и пропускает весь удар. В данных такой нет (минимум в пяти колонках `0.2` [замер]),
//! но оверлей данных мог бы, и [`amount_after_armour_and_range`] воспроизводит, а не вводит особый случай.
//! В `armors.txt` 13 строк: 9 `type=strike`, 4 `energy`, и ни одной `shock`, `electric`, `explosive` или `flame` [замер: `iconv -f cp1251 -t utf-8 armors.txt | awk -F'\t' 'NR>1&&NF>3{print $4}' | sort | uniq -c`]. Каждое очко этих четырёх видов проходит
//! любой костюм без ослабления, а `energy`-костюм против пуль не делает ничего.
//!
//! # `explosion_damage_base`: порог, рвущий тело
//!
//! Это не урон взрыва. `sub_584D60` суммирует снятое тремя слотами и сравнивает (`0x584E74..0x584E9B`):
//!
//! ```text
//! total >= total * explosion_damage_factor + explosion_damage_base   ->   entity |= 0x200000
//! ```
//!
//! `explosion_damage_base` — ключ `unit_inv.txt` (глобал `0x703F54`, `70`, как и встроенный `.data`-дефолт `70.0f`). `explosion_damage_factor` — ВТОРОЙ ключ, глобал `0x70FC44`, в файле у которого строки НЕТ; глобал в `.bss`, в рантайме ноль,
//! правило сводится к плоскому `total >= 70` ([`EXPLOSION_DAMAGE_FACTOR`]). `0x200000` — тот бит, по которому ветвится [`super::death::corpse_fate`]: тело, потерявшее 70 и больше очков за ОДНО событие урона, РАЗОРВАНО; погибая, оно
//! снимается `sub_546430` со сцены, и ни тела, ни добычи на земле ([`tears_the_body_apart`]).
//!
//! # Реакция на удар, и чьё семейство состояние `3`
//!
//! Сразу после того же сравнения живому телу пушится состояние в `info->vtable[6]`: `cmp total, 40 / mov ecx, 4 / cmov g, 7`: **больше 40** играет `7`, меньше `4` ([`hit_reaction`]). Смерть пушит `3` через тот же слот (`sub_582180`),
//! так что `3` — из этого семейства кодов состояний; что каждый код рисует, не прочитано.

use super::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
use super::unit_inv::UnitInv;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Куда попал выстрел. Названо по четырём колонкам `armors.txt`; числовые коды оригинала — [`super::hit_zone::zone_code`] (`1` голова, `2` тело, `3` руки, `4` ноги).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    Body,
    Legs,
    Hands,
    Head,
}

impl HitZone {
    /// Множитель зоны из строки брони. Ниже `1.0` защищает, выше `1.0` ухудшает попадание (в данных голова `1.5` обычна).
    #[must_use]
    pub fn multiplier(self, armor: &ArmorInfo) -> f32 {
        match self {
            HitZone::Body => armor.body,
            HitZone::Legs => armor.legs,
            HitZone::Hands => armor.hands,
            HitZone::Head => armor.head,
        }
    }
}

/// Число, которое реально сравнивает `cmp` в `sub_537790`: код, которым загружена каждая сторона, а не написание.
///
/// Ячейка `type` в `armors.txt` проходит `sub_52FB70`, чьё проваливание для написания вне его семивариантной лестницы — `0`, то же, что для `none` [декомпилятор, `sub_52FB70`: хвост `return sub_4048D0(a1, "explosive") ? 5 : 0`,
/// ветка `"none"` возвращает результат `compare`, `0` при совпадении; сравнения строк вне класса «Hex-Rays врёт про float», поэтому не передизассемблировано]. Тип слота урона зажимается в `0` так же его загрузчиком;
/// непредусмотренное написание с ЛЮБОЙ стороны читается как `none`, и [`DamageType::Unknown`] равен [`DamageType::None`] [вывод по двум загрузчикам].
fn type_code(damage_type: DamageType) -> i32 {
    damage_type.code().unwrap_or(0)
}

/// Шаг 1: броня, `sub_537790`: сначала гейт типа, затем колонка зоны, затем `rear_amplify`. Ровно `0.0`, когда `type` строки брони не тип этого слота [дизассемблер, `0x537799` `cmp eax,[ebp+8]` / `0x53779C` `je` /
/// `0x53779E` `fldz` / `ret 0xC`]; ноль значит «броня не участвует», а не «урон не проходит» (док модуля, [`amount_after_armour_and_range`]).
#[must_use]
pub fn armour_multiplier(
    armor: &ArmorInfo,
    zone: HitZone,
    from_rear: bool,
    damage_type: DamageType,
) -> f32 {
    if type_code(DamageType::parse(&armor.armor_type)) != type_code(damage_type) {
        return 0.0;
    }
    let zoned = zone.multiplier(armor);
    if from_rear {
        zoned * armor.rear_amplify
    } else {
        zoned
    }
}

/// Делитель члена затухания: собственный `10.0f` `sub_527130` (VA `0x703F0C`, байты `00 00 20 41`).
pub const FALLOFF_DIVISOR: f32 = 10.0;

/// Шаг 2: затухание по дистанции, `amount - distance * coefficient / 10.0`.
///
/// Коэффициент — код ТИПА дополнительного урона патрона, едущий как float: `sub_5BA9C0` паркует пару (`sub_537780(info) = info+0x6C`) в manager+48/+52, запись пули и дескриптор `sub_521550` несут тип без изменений,
/// `sub_584980` копирует в damager, `sub_584750` подаёт сюда. Патрон `none` дальностного затухания не имеет вовсе; аксессор [`crate::logic::attack::damage_falloff`]. Колонка `damage_falloff` `ammunition.txt` загружается
/// таблицами, но в этот член НЕ попадает (второго писателя поля damager трассировка не нашла).
#[must_use]
pub fn after_falloff(amount: f32, distance: f32, coefficient: f32) -> f32 {
    amount - distance * coefficient / FALLOFF_DIVISOR
}

/// Верхний конец собственного зажима `sub_584750`; нижний — ноль.
pub const AMOUNT_CEILING: f32 = 1e10;

/// Шаги 1-3 вместе в порядке оригинала, до зажима `[0, 1e10]`. `damage_type` — тип этого слота, потому что не для него броня не применяется вовсе; слот, который броня не покрывает, масштабируется на `1.0`, а не `0.0`.
#[must_use]
pub fn amount_after_armour_and_range(
    base_damage: f32,
    damage_type: DamageType,
    armor: Option<&ArmorInfo>,
    zone: HitZone,
    from_rear: bool,
    distance: f32,
    falloff_coefficient: f32,
) -> f32 {
    let armoured = match armor {
        Some(armor) => {
            let factor = armour_multiplier(armor, zone, from_rear, damage_type);
            // Собственная охрана `sub_584750` на ВОЗВРАЩЁННОМ ЗНАЧЕНИИ, а не на сравнении типов: бегущий множитель начинается с `1.0`, нулевой возврат его не перезаписывает [дизассемблер, `0x58485B` `ucomiss` против `0.0f` по `0x682C0C`,
            // `0x584866` `jnp` мимо записи]. Броня не того вида оставляет слот нетронутым.
            if factor != 0.0 {
                base_damage * factor
            } else {
                base_damage
            }
        }
        // У оригинала голого случая нет: при пустом слоте `sub_584750` читает встроенную строку `base` (`sub_5349E0` в `dword_711028`, один раз); `base` в `armors.txt`: `type=strike`, колонки `1.0 / 0.9 / 0.8 / 1.5`, `rear_amplify 2.0`,
        // так что голое тело получает БОЛЬШЕ сырой цифры в голову и со спины. Вызывающий подставляет [`bare_body_armor`] для пустого слота; эта ветка остаётся для вызывающих с `None` намеренно (юнит-тесты) и значит «без масштаба».
        None => base_damage,
    };
    after_falloff(armoured, distance, falloff_coefficient).clamp(0.0, AMOUNT_CEILING)
}

/// Шаг 4: сопротивление, `trunc(amount * (1 - resist/100))`, без зажима. `resistance` — УЖЕ СЛОЖЕННОЕ значение (база `people.txt` плюс бонус снаряжения), как возвращают геттеры оригинала.
#[must_use]
pub fn resisted(amount: f32, resistance: i32) -> i32 {
    (amount * (1.0 - resistance as f32 * 0.01)).trunc() as i32
}

/// Три колонки сопротивления тела, уже сложенные с тем, что добавляет снаряжение.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Resistances {
    pub shock: i32,
    pub electric: i32,
    pub flame: i32,
}

/// Что делает цифра урона, когда известен её тип.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageOutcome {
    /// Очки, снимаемые с пула HP. Отрицательное — сопротивление выше `100`, удар ЛЕЧИТ (достижимо с имплантом).
    Health(i32),
    /// `shock` (код 2) и `electric` (код 4) падают в пулы, которых порт не моделирует (`pool+3` и `pool+10`/`pool+13`); сообщается, а не молча сворачивается в здоровье.
    UnmodelledPool {
        damage_type: DamageType,
        amount: i32,
    },
    /// `none` (код 0) или написание, которого таблица оригинала не знает.
    Nothing,
}

/// Раскладывает уже масштабированную сумму по типу урона, применяя сопротивление ровно к трём видам, которые оригинал сопротивляет: переключатель `sub_5844B0`.
#[must_use]
pub fn route(amount: f32, damage_type: DamageType, resistances: Resistances) -> DamageOutcome {
    match damage_type {
        // 1, 3, 5 — одна ветка, сопротивление не читает.
        DamageType::Strike | DamageType::Energy | DamageType::Explosive => {
            DamageOutcome::Health(amount.trunc() as i32)
        }
        // 6: HP, но с сопротивлением.
        DamageType::Flame => DamageOutcome::Health(resisted(amount, resistances.flame)),
        // 2 и 4: тоже с сопротивлением, но в пулы без модели порта.
        DamageType::Shock => DamageOutcome::UnmodelledPool {
            damage_type: DamageType::Shock,
            amount: resisted(amount, resistances.shock),
        },
        DamageType::Electric => DamageOutcome::UnmodelledPool {
            damage_type: DamageType::Electric,
            amount: resisted(amount, resistances.electric),
        },
        DamageType::None | DamageType::Unknown => DamageOutcome::Nothing,
    }
}

/// Одна пара `(amount, type)` блока урона. `sub_5BA9C0` строит ТРИ на выстрел, `sub_584D60` потребляет их подряд.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageSlot {
    pub amount: i32,
    pub damage_type: DamageType,
}

impl DamageSlot {
    /// Слот, который оригинал пропускает целиком: `if (amount != 0 && type != 0)` охраняет каждый из трёх, проверяется ПОСЛЕ масштабирования `sub_584750`. `type != 0` — числовой код, зажим парсера (`sub_523950`, `0..6`, остальное в `0`)
    /// делает [`DamageType::Unknown`] тем же случаем, что [`DamageType::None`].
    #[must_use]
    pub const fn is_skipped(&self) -> bool {
        self.amount == 0 || matches!(self.damage_type, DamageType::None | DamageType::Unknown)
    }
}

/// Три слота урона ОДНОГО ВЫСТРЕЛА: `sub_5BA9C0`, разведка `0x5BA9C0`, дизассемблер `0x5BAA2C..0x5BAA92`:
///
/// ```text
/// slot 1: weapon.basic_damage + ammo.basic_damage, type = the AMMUNITION's basic type
/// slot 2: weapon.additional_damage,                type = the weapon's additional type
/// slot 3: ammo.additional_damage,                  type = the ammunition's additional type
/// ```
///
/// Сумма в слоте 1 — единственное сложение во всём блоке; два других — отдельные применения со своим типом, каждое со своим сопротивлением ([`apply_block`]).
///
/// `weapon.basic_damage_type` в выстреле не участвует: базовый слот получает тип от патрона. Чтение оттуда оставляло порт без урона у 22 из 49 строк оружия с колонкой `none`, в том числе `k16`: его `basic_damage` `0`, а весь урон от `standart_army_shell`.
/// Без патрона базовый слот сохраняет сумму оружия, но типа нет, и [`DamageSlot::is_skipped`] его отбрасывает; это чтение порта, не восстановленная ветка: оригинал достаёт запись патрона через `sub_516A10(weapon, 1)`, что та
/// возвращает для пустого оружия, не прослежено (в `item_sets.txt` оружия без патрона нет). Гранаты строит ДРУГОЙ построитель (`sub_5BABF0`, две пары, третий слот явно ноль).
#[must_use]
pub fn shot_slots(weapon: &WeaponInfo, ammo: Option<&AmmoInfo>) -> [DamageSlot; 3] {
    [
        DamageSlot {
            amount: weapon.basic_damage + ammo.map_or(0, |a| a.basic_damage),
            damage_type: ammo.map_or(DamageType::None, |a| a.basic_damage_type),
        },
        DamageSlot {
            amount: weapon.additional_damage,
            damage_type: weapon.additional_damage_type,
        },
        DamageSlot {
            amount: ammo.map_or(0, |a| a.additional_damage),
            damage_type: ammo.map_or(DamageType::None, |a| a.additional_damage_type),
        },
    ]
}

/// Доходят ли очки слота до бегущей суммы `sub_584D60`, которая решает порог разрыва и код реакции на удар и ничего больше. Это возврат `sub_5844B0`, а не «сколько нанесено»: физическая ветка возвращает сумму, а `shock`, `electric` и `flame`
/// все возвращают **ноль**, хотя flame только что снял очки с пула HP. Сожжённое на 90 тело не разорвано и получает лёгкую реакцию, а получившее 41 тяжёлую.
#[must_use]
pub const fn contributes_to_total(damage_type: DamageType) -> bool {
    matches!(
        damage_type,
        DamageType::Strike | DamageType::Energy | DamageType::Explosive
    )
}

/// Что один слот сделал с целью.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotOutcome {
    pub damage_type: DamageType,
    /// Сумма ДО брони, затухания и зажима: сырая цифра слота; нужна, чтобы лог показывал `before -> after`.
    pub base: i32,
    /// Сумма после брони, затухания и зажима `[0, 1e10]`, усечённая до целого, как `sub_584750` пишет её обратно в слот; `0` значит и «слот пропущен».
    pub scaled: i32,
    /// Куда пошли очки.
    pub outcome: DamageOutcome,
    /// Вклад слота в сумму блока ([`contributes_to_total`]).
    pub counted: i32,
}

/// Что целый трёхслотовый блок сделал с целью.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockOutcome {
    pub slots: [SlotOutcome; 3],
    /// Очки, снимаемые с пула HP, по слотам, которые до него доходят. Может быть отрицательным: сопротивление flame выше `100` лечит (док модуля).
    pub health_lost: i32,
    /// `v42` оригинала: то, чем кормятся [`tears_the_body_apart`] и [`hit_reaction`].
    pub total: i32,
}

/// Численная половина `sub_584D60`: целый блок урона против одного тела.
///
/// Слоты неодинаковы, асимметрия оригинала снята с тела `sub_584D60`:
///
/// * каждый слот сначала масштабируется [`amount_after_armour_and_range`] (`sub_584750`), и только ПОТОМ проверяется `amount != 0 && type != 0`;
/// * **слот 1 не доходит до `sub_5844B0`**: его очки идут из пула HP без сопротивления при любом типе, а сумма ПРИСВАИВАЕТСЯ бегущей сумме;
/// * слоты 2 и 3 идут через [`route`] (`sub_5844B0`) (сопротивление и три вида в пулы без модели) и ПРИБАВЛЯЮТ [`contributes_to_total`].
///
/// Базовый урон патрона не сопротивляется, а тот же вид в дополнительном слоте сопротивляется: выглядит багом оригинала, воспроизведено.
///
/// Не моделируются два гейта оригинала: `sub_584D60` применяет слот 1 только при бите `2` байта флагов damager, и `sub_5844B0` сразу возвращает ноль без того же бита; весь блок включён одним флагом, чей писатель не найден, порт считает его
/// взведённым. Следствие оригинала, которого здесь нет: при снятом бите слот 1 всё равно попадает в сумму, и тело может быть разорвано уроном, которого не получало.
///
/// Каждый слот бронируется СВОИМ типом: `sub_537790` возвращает `0.0`, если `type` строки брони не тип слота, а `sub_584750` читает это как «брони нет» (док модуля); один выстрел может быть срезан в слоте 1 и пройти нетронутым в 2 и 3
/// (нормальный случай: костюмы в данных только `strike` или `energy`). Голый случай — долг ВЫЗЫВАЮЩЕГО: сцена передаёт [`bare_body_armor`] (строка `base` из `armors.txt`) для цели без костюма, как подстановка в `sub_584750` у оригинала;
/// `None` здесь значит «без масштаба» (юнит-тесты).
pub fn apply_block(
    slots: [DamageSlot; 3],
    armor: Option<&ArmorInfo>,
    zone: HitZone,
    from_rear: bool,
    distance: f32,
    falloff_coefficient: f32,
    resistances: Resistances,
) -> BlockOutcome {
    // `sub_584750` идёт по всем трём слотам безусловно, записывая масштабированное целое обратно.
    let scaled = slots.map(|slot| DamageSlot {
        amount: amount_after_armour_and_range(
            slot.amount as f32,
            // Каждый слот несёт СВОЙ тип в шаг брони: там `sub_537790` решает, для него ли костюм.
            slot.damage_type,
            armor,
            zone,
            from_rear,
            distance,
            falloff_coefficient,
        )
        .trunc() as i32,
        damage_type: slot.damage_type,
    });

    // Слот 1: прямо в пул, без сопротивления, сумма присваивается, а не прибавляется.
    let (first, mut total) = if scaled[0].is_skipped() {
        (
            SlotOutcome {
                damage_type: scaled[0].damage_type,
                base: slots[0].amount,
                scaled: scaled[0].amount,
                outcome: DamageOutcome::Nothing,
                counted: 0,
            },
            0,
        )
    } else {
        (
            SlotOutcome {
                damage_type: scaled[0].damage_type,
                base: slots[0].amount,
                scaled: scaled[0].amount,
                outcome: DamageOutcome::Health(scaled[0].amount),
                counted: scaled[0].amount,
            },
            scaled[0].amount,
        )
    };

    let mut health_lost = match first.outcome {
        DamageOutcome::Health(points) => points,
        _ => 0,
    };
    let mut out = [first; 3];

    // Слоты 2 и 3: диспетчер типа, с сопротивлением.
    for index in 1..3 {
        let slot = scaled[index];
        if slot.is_skipped() {
            out[index] = SlotOutcome {
                damage_type: slot.damage_type,
                base: slots[index].amount,
                scaled: slot.amount,
                outcome: DamageOutcome::Nothing,
                counted: 0,
            };
            continue;
        }
        let outcome = route(slot.amount as f32, slot.damage_type, resistances);
        let counted = if contributes_to_total(slot.damage_type) {
            slot.amount
        } else {
            0
        };
        total += counted;
        if let DamageOutcome::Health(points) = outcome {
            health_lost += points;
        }
        out[index] = SlotOutcome {
            damage_type: slot.damage_type,
            base: slots[index].amount,
            scaled: slot.amount,
            outcome,
            counted,
        };
    }

    BlockOutcome {
        slots: out,
        health_lost,
        total,
    }
}

/// `explosion_damage_factor`, второй член правила разрыва (док модуля). Ноль, не догадка: ключ есть в цепочке читателя `sub_531020` и пишет глобал `0x70FC44`, но `Scripts/pol/unit_inv.txt` строки для него нет, глобал в `.bss`
/// (инициализатора нет), а `sub_584D60` единственный другой, кто его трогает. Константа названа, чтобы правило читалось как двухчленное сравнение оригинала.
pub const EXPLOSION_DAMAGE_FACTOR: f32 = 0.0;

/// Состояние, которое `info->vtable[6]` получает, когда тело получило урон и выжило. Числа оригинала; что каждое рисует, не прочитано; `CorpseState` в [`super::death`] — `3` через тот же слот.
///
/// Код едет в [`attack::BulletResolved::reaction`] и читается `GameScene::apply_bullet_arrival`: `Light` заказывает жертве строку `Hurt`, `Heavy` — `Fall` (переводчик кодов `sub_545CF0`, `shoot_activity::anim_action`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitReaction {
    /// `4`: до 40 очков включительно.
    Light,
    /// `7`: больше 40 очков.
    Heavy,
}

impl HitReaction {
    /// Число, которое пушит оригинал.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            HitReaction::Light => 4,
            HitReaction::Heavy => 7,
        }
    }
}

/// `cmp total, 40 / cmovg`: строго БОЛЬШЕ 40 очков — тяжёлая реакция (док модуля).
#[must_use]
pub const fn hit_reaction(total_damage: i32) -> HitReaction {
    if total_damage > 40 {
        HitReaction::Heavy
    } else {
        HitReaction::Light
    }
}

/// Рвёт ли одно событие урона тело, ставя `0x200000`: общее двухчленное правило `total >= total * factor + base`. Оба члена явные, потому что данными задаётся только ОДИН: нужный обычно вызов — [`tears_the_body_apart`].
#[must_use]
pub fn tears_the_body_apart_with(total_damage: i32, base: f32, factor: f32) -> bool {
    // `cvtdq2ps`, затем один `mulss` и один `addss`, затем `comiss`: всё в одинарной точности, в том же порядке и ширине.
    let total = total_damage as f32;
    total >= total * factor + base
}

/// Рвёт ли событие урона тело на константах данных: `total >= 70`. Читает `explosion_damage_base` из таблицы и в паре с [`EXPLOSION_DAMAGE_FACTOR`], который таблица не переопределяет. Ответ `true` вешает на тело [`super::death::VANISH_BIT`], и при гибели с ним ни трупа, ни дропа.
#[must_use]
pub fn tears_the_body_apart(total_damage: i32, inv: &UnitInv) -> bool {
    tears_the_body_apart_with(
        total_damage,
        inv.explosion_damage_base,
        EXPLOSION_DAMAGE_FACTOR,
    )
}

/// Строка брони, которую оригинал подставляет цели БЕЗ костюма: собственная строка `base` из `armors.txt`.
///
/// `[ДИЗ 0x58475A..0x58476F]`: при первом запуске `sub_584750` охрана `dword_711040 & 1` грузит `dword_711028 ← sub_5349E0("base")` один раз, и поиск записи (`sub_520630`/`sub_520720`) откатывается к `dword_711028`, когда слот брони цели пуст.
/// Голого случая у оригинала нет: голое тело получает множители зон строки `base`.
///
/// `[ДАН armors.txt` `base`]`: `type=strike`, `body 1.0`, `legs 0.9`, `hands 0.8`, `head 1.5`, `rear_amplify 2.0`: голая голова получает ещё полтора, выстрел со спины удваивает. Это [ДАН]-копия строки из данных, а не поиск по таблице, чтобы оверлей без строки
/// `base` не ломал формулу: ленивая загрузка оригинала закрепляет строку навсегда.
#[must_use]
pub fn bare_body_armor() -> ArmorInfo {
    ArmorInfo {
        common: super::items::ItemCommon {
            sys_name: "base".to_owned(),
            name: String::new(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        },
        weight: 0.0,
        min_rank: 0,
        armor_type: "strike".to_owned(),
        strength: 0,
        slots: 0,
        body: 1.0,
        legs: 0.9,
        hands: 0.8,
        head: 1.5,
        rear_amplify: 2.0,
        mp_to_activate: 0,
        suit: String::new(),
    }
}
