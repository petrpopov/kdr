//! Урон оружия в очки HP тела: конвейер `sub_584D60`, по слоту за раз, через `sub_584750` и
//! `sub_5844B0`.
//!
//! # Порядок важен (с усечением в конце не коммутируют)
//!
//! 1. **броня** по зоне, умноженная на множитель сзади при выстреле со спины (`sub_537790`,
//!    `sub_584750` зовёт дважды, множители перемножаются);
//! 2. **затухание по дистанции**: `amount - distance * coefficient / 10.0` (`sub_527130`; `10.0f`
//!    по `0x703F0C`);
//! 3. произведение **зажимается в `[0, 1e10]`** внутри `sub_584750`;
//! 4. затем `sub_5844B0` применяет **сопротивление** лишь к трём из семи типов урона: по сумме, уже
//!    сниженной бронёй и дальностью.
//!
//! # Сопротивление — процент, усекается и НЕ зажимается
//!
//! `adj = (int)trunc(amount * (1.0f - resist * 0.01f))` (`1.0f` `0x68210C`, `0.01f` `0x6822EC`,
//! `cvttss2si`). Отсутствие зажима ДОСТИЖИМО: геттеры оригинала суммируют ДВА поля (база и бонус
//! снаряжения), импланты (`antishocker` +45 shock, `thermoregulator` +45 flame, `electric_implant`
//! +90 electric) выводят сумму выше `100` у 23 тел на shock, 22 на flame и 33 на electric; `motty`
//! — `190` electric, множитель `-0.90`, и ток ЛЕЧИТ его. [`resisted`] воспроизводит, не зажимает.
//! Сторона имплантов не проведена: модуль берёт готовую сумму.
//!
//! # Выстрел несёт ТРИ слота урона
//!
//! [`shot_slots`] строит, [`apply_block`] запускает: `weapon.basic + ammo.basic` с типом ПАТРОНА
//! идёт в пул HP без сопротивления, `weapon.additional` и `ammo.additional` идут через [`route`] со
//! своими типами. В бегущую сумму (порог разрыва и реакция на удар) попадают только физические
//! виды.
//!
//! # Чего модуль не делает
//!
//! `shock` (2) идёт в один пул без модели, `electric` (4) в два; [`DamageOutcome`] говорит это
//! явно, а не кладёт в здоровье (выдумал бы урон).
//!
//! # Колонка брони по зоне
//!
//! `sub_537790` переключает код зоны на `+0x74`, `+0x6C`, `+0x78`, `+0x70`; нумерация —
//! [`crate::logic::hit_zone`] (`1` голова, `2` тело, `3` руки, `4` ноги): бросок `sub_584AF0` даёт коды
//! `1, 3, 4, 2` по росту `0x584AF0..0x584B53`, `sub_53E580` заполняет поля в порядке файла `body
//! -> legs -> hands -> head` (`+108, +112, +120, +116`, [`crate::logic::hit_zone::zone_code`]).
//!
//! # Броня защищает от ОДНОГО типа урона
//!
//! `sub_537790` сравнивает колонку `type` брони с типом слота и возвращает `0.0` при различии
//! [`0x537793 mov ecx,[ecx+0x10]` / `0x537796 mov eax,[ecx+0x68]` / `0x537799 cmp eax,[ebp+8]` /
//! `0x53779C je` / `0x53779E fldz` / `ret 0xC`]. `0.0` НЕ аннулирует попадание: `sub_584750`
//! начинает множитель с `1.0` [`0x584802 movss xmm0,[0x68210C]` (по `0x68210C` `00 00 80 3F`); слот
//! `0x584812`] и перезаписывает только ненулевым [`0x58485B ucomiss xmm0,[0x682C0C]` (по `0x682C0C`
//! `00 00 00 00` = `0.0f`), `lahf` / `test ah,0x44` / `0x584866 jnp` МИМО записи; вторая броня —
//! охрана `0x5848C7`, умножает]. Броня не того вида оставляет ПОЛНЫЙ урон. Охрана проверяет
//! ПРОИЗВЕДЕНИЕ: строка с колонкой ровно `0.0` пропускает удар так же (в данных минимум `0.2`
//! {замер}); [`amount_after_armour_and_range`] воспроизводит. В `armors.txt` 13 строк: 9 `strike`,
//! 4 `energy`, ни одной `shock`/`electric`/`explosive`/`flame` {замер: `iconv -f cp1251 -t utf-8
//! armors.txt | awk -F'\t' 'NR>1&&NF>3{print $4}' | sort | uniq -c`}: эти четыре вида проходят
//! любой костюм, `energy` против пуль не делает ничего.
//!
//! # `explosion_damage_base`: порог, рвущий тело
//!
//! Не урон взрыва: `sub_584D60` суммирует снятое слотами и сравнивает (`0x584E74..0x584E9B`):
//!
//! ```text
//! total >= total * explosion_damage_factor + explosion_damage_base   ->   entity |= 0x200000
//! ```
//!
//! `explosion_damage_base` — ключ `unit_inv.txt` (глобал `0x703F54`, `70`, как `.data`-дефолт
//! `70.0f`); `explosion_damage_factor` — глобал `0x70FC44`, в файле строки НЕТ, `.bss` = 0: правило
//! — плоское `total >= 70` ([`EXPLOSION_DAMAGE_FACTOR`]). По биту `0x200000` ветвится
//! [`crate::logic::death::corpse_fate`]: потерявшее 70+ очков за ОДНО событие тело РАЗОРВАНО и снимается
//! `sub_546430` со сцены, без трупа и добычи ([`tears_the_body_apart`]).
//!
//! # Реакция на удар
//!
//! После сравнения живому телу пушится состояние в `info->vtable[6]`: `cmp total, 40 / mov ecx, 4 /
//! cmov g, 7`: **больше 40** — `7`, иначе `4` ([`hit_reaction`]). Смерть пушит `3` через тот же
//! слот (`sub_582180`); что каждый код рисует, не прочитано.

use crate::logic::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
use crate::logic::unit_inv::UnitInv;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Куда попал выстрел. Названо по четырём колонкам `armors.txt`; числовые коды оригинала — [`crate::logic::hit_zone::zone_code`] (`1` голова, `2` тело, `3` руки, `4` ноги).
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
/// непредусмотренное написание с ЛЮБОЙ стороны читается как `none`, и [`DamageType::Unknown`] равен [`DamageType::None`] {вывод по двум загрузчикам}.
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

/// Верхний конец собственного зажима `sub_584750` (`{ДИЗ 0x584950}` читает ту же ячейку `0x683360`); нижний — ноль.
pub const AMOUNT_CEILING: f32 = crate::core::consts::FLOAT_CEILING;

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
    /// `shock` (код 2): HP не трогает, `sub_5844B0` снимает очки хода (`pool+3`, `sub_518DF0`) и копит перенос штрафа на ближайшие ходы (`sub_514350` → `sub_5147A0`); цифра уже после сопротивления.
    Shock(i32),
    /// `electric` (код 4): HP не трогает, `sub_5844B0` снимает канал точности (`pool+10`, `sub_518C80`) и канал ловкости (`pool+13`, `sub_518CE0`), очередь возврата — `sub_514350`; цифра уже после сопротивления.
    Electric(i32),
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
        // 2 и 4: тоже с сопротивлением, но не в HP.
        DamageType::Shock => DamageOutcome::Shock(resisted(amount, resistances.shock)),
        DamageType::Electric => DamageOutcome::Electric(resisted(amount, resistances.electric)),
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

/// Три слота урона ОДНОГО ВЫСТРЕЛА: `sub_5BA9C0` (`0x5BA9C0`, `0x5BAA2C..0x5BAA92`):
///
/// ```text
/// slot 1: weapon.basic_damage + ammo.basic_damage, type = the AMMUNITION's basic type
/// slot 2: weapon.additional_damage,                type = the weapon's additional type
/// slot 3: ammo.additional_damage,                  type = the ammunition's additional type
/// ```
///
/// Сумма в слоте 1 — единственное сложение в блоке; слоты 2 и 3 — отдельные применения со своим
/// типом и сопротивлением ([`apply_block`]). `weapon.basic_damage_type` не участвует: тип базового
/// слота — патрона (чтение оттуда оставляло без урона 22 из 49 строк оружия с `none`, в том числе
/// `k16`: `basic_damage` `0`, весь урон от `standart_army_shell`). Без патрона (машина: её урон
/// лежит в самой строке `tech.txt` вместе с типом; холодное оружие) слот берёт тип собственной
/// ячейки оружия: иначе урон сводится к нулю {ВЫВ}. Гранаты строит `sub_5BABF0` (две пары, третий слот ноль).
#[must_use]
pub fn shot_slots(weapon: &WeaponInfo, ammo: Option<&AmmoInfo>) -> [DamageSlot; 3] {
    [
        DamageSlot {
            amount: weapon.basic_damage + ammo.map_or(0, |a| a.basic_damage),
            damage_type: ammo.map_or(weapon.basic_damage_type, |a| a.basic_damage_type),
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

/// Ключ короткого названия типа урона в `str_res.txt` {ПСК sub_529D10, ветка без флага «длинное»}: `уд`, `ш`, `эн`, `эл`, `ог`, `вз`.
#[must_use]
pub const fn short_name_key(damage_type: DamageType) -> &'static str {
    match damage_type {
        DamageType::Strike => "dt_st",
        DamageType::Shock => "dt_sh",
        DamageType::Energy => "dt_en",
        DamageType::Electric => "dt_el",
        DamageType::Flame => "dt_fl",
        DamageType::Explosive => "dt_ex",
        DamageType::None => "dt_n",
        DamageType::Unknown => "dt_unknown",
    }
}

impl BlockOutcome {
    /// Очки шока (слоты 2 и 3, после сопротивления): уходят в очки хода цели, не в HP.
    #[must_use]
    pub fn shock(&self) -> i32 {
        self.slots
            .iter()
            .map(|slot| match slot.outcome {
                DamageOutcome::Shock(amount) => amount,
                _ => 0,
            })
            .sum()
    }

    /// Очки электричества (слоты 2 и 3, после сопротивления): уходят в канал точности цели, не в HP.
    #[must_use]
    pub fn electric(&self) -> i32 {
        self.slots
            .iter()
            .map(|slot| match slot.outcome {
                DamageOutcome::Electric(amount) => amount,
                _ => 0,
            })
            .sum()
    }

    /// Список «цифра, тип» для строки ленты `aiu_entity_damaged` {ПСК sub_5852C0}: слот пишет свою пару, пары одного типа складываются, порядок по первому появлению.
    /// Цифра слота 1 — после брони без сопротивления, слотов 2 и 3 — то, что ушло в пул: физический вид без сопротивления, flame/shock/electric после сопротивления. Нули `sub_5299B0` при печати пропускает, здесь они отсеяны сразу.
    #[must_use]
    pub fn reported(&self) -> Vec<(i32, DamageType)> {
        let mut pairs: Vec<(i32, DamageType)> = Vec::new();
        for slot in &self.slots {
            let amount = match slot.outcome {
                DamageOutcome::Health(points) => points,
                DamageOutcome::Shock(amount) | DamageOutcome::Electric(amount) => amount,
                DamageOutcome::Nothing => continue,
            };
            if amount == 0 {
                continue;
            }
            match pairs.iter_mut().find(|(_, kind)| *kind == slot.damage_type) {
                Some((sum, _)) => *sum += amount,
                None => pairs.push((amount, slot.damage_type)),
            }
        }
        pairs
    }
}

/// Численная половина `sub_584D60`: целый блок урона против одного тела (асимметрия слотов снята с
/// тела `sub_584D60`).
///
/// Асимметрия слотов оригинала:
///
/// * каждый слот масштабируется [`amount_after_armour_and_range`] (`sub_584750`), и только ПОТОМ
///   `amount != 0 && type != 0`;
/// * **слот 1 не доходит до `sub_5844B0`**: очки идут из пула без сопротивления при любом типе,
///   сумма ПРИСВАИВАЕТСЯ бегущей сумме; слоты 2 и 3 идут через [`route`] (`sub_5844B0`) и
///   ПРИБАВЛЯЮТ ([`contributes_to_total`]). Базовый урон патрона не сопротивляется, тот же вид в
///   дополнительном — да: выглядит багом, воспроизведено;
/// * не моделируются два гейта: `sub_584D60` применяет слот 1 только при бите `2` флагов damager,
///   `sub_5844B0` без него возвращает ноль; писатель флага не найден, порт считает его взведённым
///   (при снятом бите слот 1 всё равно попал бы в сумму, и тело могло быть разорвано уроном,
///   которого не получало);
/// * каждый слот бронируется СВОИМ типом (`sub_537790` даёт `0.0` при чужом типе, `sub_584750`
///   читает «брони нет», см. док модуля): выстрел может быть срезан в слоте 1 и пройти нетронутым в
///   2 и 3. Голое тело (подстановка `sub_584750`) — долг ВЫЗЫВАЮЩЕГО ([`bare_body_armor`], строка
///   `base`); `None` — «без масштаба» (юнит-тесты).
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

/// Урон по ТЕХНИКЕ — слот 1 посетителя дамагера `sub_585100`, не человеческий `sub_584D60`. Дамагер обходит цель посетителем (`sub_584980`: `entity->vtable[4](entity, this+4)`), вторая vtable `EntityDamagerImp` (`0x694B68`): `[деструктор, sub_585100, sub_585070, sub_584D60]` — слот 1 техника, слот 2 торговец (урона нет), слот 3 человек (порядок слотов `EntityVisitor` тот же, что у курсорных посетителей `sub_573620`/`sub_573360`).
/// `sub_585100` берёт ТОЛЬКО первую пару записи (`this+4` количество, `this+8` вид; пропуск при нуле любого — ДО масштаба) и зовёт `sub_584680`: при бите `2` флагов ОЗ уменьшаются на затухание по дальности `sub_527130(дист, количество, коэф.)` в зажиме `[0, 1e10]` — без брони и зоны (`sub_584750` не зовётся), без сопротивлений, вид урона не читается; слоты 2 и 3 (`sub_5844B0`) у техники не применяются вовсе — ни шок по очкам хода, ни электричество по точности. Бросок зоны (`UsualHumanDriver`, `sub_584AF0`) живёт в человеческом посетителе: по технике его нет.
#[must_use]
pub fn apply_tech_block(
    slots: [DamageSlot; 3],
    distance: f32,
    falloff_coefficient: f32,
) -> BlockOutcome {
    let first = slots[0];
    let first = if first.is_skipped() {
        SlotOutcome {
            damage_type: first.damage_type,
            base: first.amount,
            scaled: 0,
            outcome: DamageOutcome::Nothing,
            counted: 0,
        }
    } else {
        let scaled = after_falloff(first.amount as f32, distance, falloff_coefficient)
            .clamp(0.0, AMOUNT_CEILING)
            .trunc() as i32;
        SlotOutcome {
            damage_type: first.damage_type,
            base: first.amount,
            scaled,
            outcome: DamageOutcome::Health(scaled),
            counted: scaled,
        }
    };
    let ignored = |slot: DamageSlot| SlotOutcome {
        damage_type: slot.damage_type,
        base: slot.amount,
        scaled: 0,
        outcome: DamageOutcome::Nothing,
        counted: 0,
    };
    let health_lost = match first.outcome {
        DamageOutcome::Health(points) => points,
        _ => 0,
    };
    BlockOutcome {
        slots: [first, ignored(slots[1]), ignored(slots[2])],
        health_lost,
        total: first.counted,
    }
}

/// `explosion_damage_factor`, второй член правила разрыва (док модуля). Ноль, не догадка: ключ есть в цепочке читателя `sub_531020` и пишет глобал `0x70FC44`, но `Scripts/pol/unit_inv.txt` строки для него нет, глобал в `.bss`
/// (инициализатора нет), а `sub_584D60` единственный другой, кто его трогает. Константа названа, чтобы правило читалось как двухчленное сравнение оригинала.
pub const EXPLOSION_DAMAGE_FACTOR: f32 = 0.0;

/// Состояние, которое `info->vtable[6]` получает, когда тело получило урон и выжило. Числа оригинала; что каждое рисует, не прочитано; `CorpseState` в [`crate::logic::death`] — `3` через тот же слот.
///
/// Код едет в [`attack::BulletResolved::reaction`](crate::logic::combat::attack::BulletResolved::reaction) и читается `GameScene::apply_bullet_arrival`: `Light` заказывает жертве строку `Hurt`, `Heavy` — `Fall` (переводчик кодов `sub_545CF0`, `shoot_activity::anim_action`).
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
    #[cfg(test)]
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

/// Рвёт ли событие урона тело на константах данных: `total >= 70`. Читает `explosion_damage_base` из таблицы и в паре с [`EXPLOSION_DAMAGE_FACTOR`], который таблица не переопределяет. Ответ `true` вешает на тело [`crate::logic::death::VANISH_BIT`], и при гибели с ним ни трупа, ни дропа.
#[must_use]
pub fn tears_the_body_apart(total_damage: i32, inv: &UnitInv) -> bool {
    tears_the_body_apart_with(
        total_damage,
        inv.explosion_damage_base,
        EXPLOSION_DAMAGE_FACTOR,
    )
}

/// Строка брони, которую оригинал подставляет цели БЕЗ костюма: строка `base` из `armors.txt`.
///
/// `{ДИЗ 0x58475A..0x58476F}`: при первом запуске `sub_584750` охрана `dword_711040 & 1` грузит
/// `dword_711028 ← sub_5349E0("base")` один раз, и поиск (`sub_520630`/`sub_520720`) откатывается к
/// `dword_711028` при пустом слоте брони. `{ДАН armors.txt` `base}`: `type=strike`, `body 1.0`,
/// `legs 0.9`, `hands 0.8`, `head 1.5`, `rear_amplify 2.0`. {ДАН}-копия строки, а не поиск по
/// таблице: оверлей без `base` не должен ломать формулу.
#[must_use]
pub fn bare_body_armor() -> ArmorInfo {
    ArmorInfo {
        common: crate::logic::items::ItemCommon {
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
