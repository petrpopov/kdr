//! Что добавляет к статам тела надетое снаряжение: ВТОРОЕ слагаемое каждого сопротивления и стата, которые читает оригинал.
//!
//! # Почему это боевая математика, а не украшение инвентаря
//!
//! Оригинал никогда не читает голое число `people.txt`, когда ему нужно сопротивление. Три геттера складывают ДВА поля (`sub_5166E0` = `*(this+15) + *(this+23)` для shock, `sub_516480` = `*(this+16) + *(this+24)` для flame, `sub_516410` = `*(this+17) + *(this+25)` для electric; все три дизассемблированы).
//! Первое слагаемое — база таблицы, второе — бонус снаряжения. Без него теряется не просто бонус, меняется ФОРМА входа формулы урона: у [`super::damage::resisted`] зажима нет, и за `100` множитель уходит в минус, а урон становится лечением.
//!
//! Измерено на поставляемых таблицах: достижимо одним предметом. В `equipment.txt` три импланта, чей `basic_effect_type` называет ровно три сопротивляемых вида урона:
//!
//! | предмет | эффект | значение |
//! |---|---|---|
//! | `antishocker` | `shock` | +45 |
//! | `thermoregulator` | `flame` | +45 |
//! | `electric_implant` | `electric` | +90 |
//!
//! База сопротивления упирается в `100` на всех 166 строках `people.txt`, так что один имплант выводит сумму за `100` у 23 тел на shock, 22 на flame и 33 на electric; `motty` достигает `190` electric. Сколько их вмещает комплект — колонка `slots` в `armors.txt`, `0..6` по 13 поставляемым бронякам.
//!
//! # Что доказано и что выведено
//!
//! **Доказано (дизассемблер):** геттеры складывают два поля и какая пара полей к какому виду.
//!
//! **Доказано (данные):** словарь ниже: каждое написание `equipment_type` и `basic_effect_type` и каждое поставляемое значение эффекта, подсчитанные прямо по 50 строкам `equipment.txt`.
//!
//! **Выведено, и помечено так:** что `status == "always"` — ворота, решающие, какие надетые предметы вносят вклад. Чтение идёт от трёх написаний самой колонки (`always`, `on/off`, `one-time`), а не от восстановленного кода: разведка писателя поля бонуса не нашла.
//! Это единственное чтение, которое поддерживает словарь (`on/off`-сканеру нужно состояние активации, которого порт не моделирует, а `one-time`-аптечка расходуется, а не надевается), но сессия, нашедшая писателя, должна его проверить. Решение живёт в одном месте: [`Bonuses::from_worn`].
//!
//! # Откуда список надетого
//!
//! Что надето, модуль не решает: [`super::things`] уже читает это из скриптов предметов, где имплант — вложенный `implant(name)` внутри `armor(...)` ([`super::things::ThingSpec::Implant`]), а колонка `slots` брони ограничивает, сколько влезет. Получив этот список, разрешённый против [`super::items::ItemTables`], модуль превращает его в числа.

use super::items::EquipmentInfo;

/// **≙ переключатель `sub_516CD0`** (`0x516CD0`): живой канал `A` персонажа (`H[19]`, действующие параметры), в который пишет тип эффекта импланта. Соответствие «написание `equipment.txt::basic_effect_type` → тип → канал» снято дизассемблированием писателя (`0x51706B..0x51709E`, байтовые смещения `68,48,4C,54,58,50,5C,60,64` hex) и контрактом §1:
/// 0 = `A.float[26]` зрение, 1 = `A[18]` интеллект, 2 = `A[19]` регенерация, 3 = `A[21]` сила, 4 = `A[22]` реакция, 5 = `A[20]` точность, 6/7/8 = `A[23..25]` сопротивления shock/flame/electric.
///
/// ⚠️ `health` — это РЕГЕНЕРАЦИЯ (HP/ход), не «бонус к максимуму HP»: `A[19]` читает конец обработчика начала хода тела `sub_530710` (контракт §1.2). Прежнее чтение «health-строки носятся и лечат автоматически» (док [`super::treatment`]) получило тик именно здесь.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectChannel {
    /// type 0: `A.float[26]` (зрение, единственный float-канал).
    Sight,
    /// type 1: `A[18]` (интеллект; второе слагаемое `sub_516C50`).
    Wisdom,
    /// type 2: `A[19]` (регенерация, HP/ход; тик в конце `sub_530710`).
    Regeneration,
    /// type 3: `A[21]` (сила; уведомления 0x1A, затем 0x37).
    Strength,
    /// type 4: `A[22]` (реакция; уведомление 0x10).
    Reaction,
    /// type 5: `A[20]` (точность; уведомление 0xF).
    Accuracy,
    /// type 6: `A[23]` (сопротивление shock; отдельной рассылки в свиче нет).
    Shock,
    /// type 7: `A[24]` (сопротивление flame).
    Flame,
    /// type 8: `A[25]` (сопротивление electric).
    Electric,
}

/// Написание колонки `equipment.txt::basic_effect_type` → канал [`EffectChannel`].
///
/// `None` для прочтений вне девяти контрактовых (`none`/`-`/пустое и выдуманные): у `sub_516CD0` нет ветки по умолчанию, незнакомый тип до писателя не доходит.
#[must_use]
pub fn effect_channel(basic_effect_type: &str) -> Option<EffectChannel> {
    match basic_effect_type.trim() {
        "sight" => Some(EffectChannel::Sight),
        "wisdom" => Some(EffectChannel::Wisdom),
        "health" => Some(EffectChannel::Regeneration),
        "strength" => Some(EffectChannel::Strength),
        "reaction" => Some(EffectChannel::Reaction),
        "accuracy" => Some(EffectChannel::Accuracy),
        "shock" => Some(EffectChannel::Shock),
        "flame" => Some(EffectChannel::Flame),
        "electric" => Some(EffectChannel::Electric),
        _ => None,
    }
}

/// Написание `status`, делающее эффект предмета постоянным, пока он надет. Почему эти ворота выведены из словаря данных, см. док модуля.
pub const ALWAYS: &str = "always";

/// `equipment_type` собственно импланта. Не единственный тип, что может нести эффект `always`: две строки `medic` (`metabolism_accelerator`, `auto_medikit`) тоже `always`, поэтому [`Bonuses::from_worn`] ворота ставит по `status`, а не по этому.
pub const AMPLIFIER: &str = "amplifier";

/// Всё, что может добавить надетый предмет, по `basic_effect_type`. Написания — собственные таблицы, список исчерпывает поставляемый корпус: `health`, `sight`, `strength`, `reaction`, `wisdom`, `accuracy`, `shock`, `flame`, `electric`, плюс `none`/`-` для 32 строк без эффекта вовсе.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bonuses {
    pub health: i32,
    pub sight: i32,
    pub strength: i32,
    pub reaction: i32,
    pub wisdom: i32,
    pub accuracy: i32,
    pub shock: i32,
    pub flame: i32,
    pub electric: i32,
    /// Написания эффектов вне поставляемых девяти: оставлены, а не выброшены, чтобы оверлей данных, выдумавший новое, диагностировался, а не терялся молча; та же конвенция «диагностируй, не выбрасывай», что у [`super::unit_inv::UnitInvLoad::unrecognized`].
    pub unrecognized: Vec<String>,
}

impl Bonuses {
    /// Суммирует эффекты всего надетого, чей `status` равен [`ALWAYS`].
    ///
    /// Предметы с другим статусом ничего не вносят: `on/off`-предмету нужно состояние активации, которого порт не моделирует, а `one-time` расходуется, а не надевается. Строка с типом эффекта, но без значения `basic_effect`, тоже не вносит: `None` там значит, что ячейка была `-`, а не что эффект нулевой.
    #[must_use]
    pub fn from_worn<'a>(worn: impl IntoIterator<Item = &'a EquipmentInfo>) -> Self {
        let mut bonuses = Bonuses::default();
        for item in worn {
            if item.status.trim() != ALWAYS {
                continue;
            }
            let Some(value) = item.basic_effect else {
                continue;
            };
            match item.basic_effect_type.trim() {
                "health" => bonuses.health += value,
                "sight" => bonuses.sight += value,
                "strength" => bonuses.strength += value,
                "reaction" => bonuses.reaction += value,
                "wisdom" => bonuses.wisdom += value,
                "accuracy" => bonuses.accuracy += value,
                "shock" => bonuses.shock += value,
                "flame" => bonuses.flame += value,
                "electric" => bonuses.electric += value,
                // `none`/`-`/пусто — 32 строки без эффекта; это не диагностика.
                "none" | "-" | "" => {}
                other => bonuses.unrecognized.push(other.to_owned()),
            }
        }
        bonuses
    }

    /// Три сопротивления, с которыми тело реально воюет: база `people.txt` плюс надетое, в форме, нужной [`super::damage::route`].
    ///
    /// Зажима нет намеренно: геттеры оригинала — голое сложение, а отсутствие зажима на стороне урона и делает видимой сумму за `100` (док модуля).
    #[must_use]
    pub fn resistances(
        &self,
        base_shock: i32,
        base_electric: i32,
        base_flame: i32,
    ) -> super::damage::Resistances {
        super::damage::Resistances {
            shock: base_shock + self.shock,
            electric: base_electric + self.electric,
            flame: base_flame + self.flame,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::damage::{route, DamageOutcome};
    use crate::logic::items::{DamageType, ItemCommon};

    fn item(
        sys_name: &str,
        kind: &str,
        status: &str,
        effect_type: &str,
        effect: i32,
    ) -> EquipmentInfo {
        EquipmentInfo {
            common: ItemCommon {
                sys_name: sys_name.to_owned(),
                name: sys_name.to_owned(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            weight: 0.0,
            min_rank: 0,
            equipment_type: kind.to_owned(),
            hold_type: String::new(),
            wisdom: None,
            status: status.to_owned(),
            mp_to_activate: None,
            basic_effect: Some(effect),
            charge: None,
            range: None,
            basic_effect_type: effect_type.to_owned(),
            hold_model: String::new(),
            effects_visuals: String::new(),
        }
    }

    /// Три поставляемых импланта сопротивления с поставляемыми значениями.
    #[test]
    fn the_three_resistance_implants_add_their_shipped_values() {
        let worn = [
            item("antishocker", AMPLIFIER, ALWAYS, "shock", 45),
            item("thermoregulator", AMPLIFIER, ALWAYS, "flame", 45),
            item("electric_implant", AMPLIFIER, ALWAYS, "electric", 90),
        ];
        let bonuses = Bonuses::from_worn(&worn);
        assert_eq!(bonuses.shock, 45);
        assert_eq!(bonuses.flame, 45);
        assert_eq!(bonuses.electric, 90);
        assert!(bonuses.unrecognized.is_empty());
    }

    /// Считается только `always`. Сканер `on/off` и аптечка `one-time` надеты или носимы тоже, и ни один не должен просочиться в суммы.
    #[test]
    fn only_always_items_contribute() {
        let worn = [
            item("standart_shield", "shield", "on/off", "none", 0),
            item("standart_medikit", "medic", "one-time", "health", 6),
            item("auto_medikit", "medic", ALWAYS, "health", 9),
        ];
        let bonuses = Bonuses::from_worn(&worn);
        // Вносит только always-медик; 6 из аптечки `one-time` появляться не должно.
        assert_eq!(bonuses.health, 9);
    }

    /// Два `always`-предмета одного вида складываются.
    #[test]
    fn two_items_of_the_same_flavour_stack() {
        let worn = [
            item("ir_filter", AMPLIFIER, ALWAYS, "sight", 7),
            item("vision_amplifier", AMPLIFIER, ALWAYS, "sight", 11),
        ];
        assert_eq!(Bonuses::from_worn(&worn).sight, 18);
    }

    /// Написание эффекта вне поставляемых девяти диагностируется, а не выбрасывается.
    #[test]
    fn an_unknown_effect_spelling_is_diagnosed() {
        let worn = [item("mod", AMPLIFIER, ALWAYS, "telepathy", 5)];
        let bonuses = Bonuses::from_worn(&worn);
        assert_eq!(bonuses.unrecognized, ["telepathy"]);
        // ...и ни во что не вносит.
        assert_eq!(
            bonuses,
            Bonuses {
                unrecognized: vec!["telepathy".to_owned()],
                ..Default::default()
            }
        );
    }

    /// ГЛАВНОЕ в модуле: с надетым имплантом electric-сопротивление поставляемого тела проходит `100`, и electric-попадание его лечит. `motty` идёт с `electric_res = 100`.
    #[test]
    fn an_implant_takes_a_shipped_body_past_full_immunity_and_the_hit_heals() {
        let worn = [item("electric_implant", AMPLIFIER, ALWAYS, "electric", 90)];
        let resistances = Bonuses::from_worn(&worn).resistances(0, 100, 0);
        assert_eq!(resistances.electric, 190);

        // 50 очков electric-урона при множителе (1 - 1.90) = -0.90.
        match route(50.0, DamageType::Electric, resistances) {
            DamageOutcome::UnmodelledPool { amount, .. } => assert_eq!(amount, -45),
            other => panic!("electric must route to an unmodelled pool, got {other:?}"),
        }
    }

    /// Без импланта то же тело ровно неуязвимо, а не лечится: граница, на которой стоит отсутствующий зажим.
    #[test]
    fn full_base_resistance_alone_is_exact_immunity() {
        let resistances = Bonuses::default().resistances(0, 100, 0);
        match route(50.0, DamageType::Electric, resistances) {
            DamageOutcome::UnmodelledPool { amount, .. } => assert_eq!(amount, 0),
            other => panic!("got {other:?}"),
        }
    }

    /// Строка, чья ячейка эффекта `-` (разбирается в `None`), ничего не вносит и не принимается за написанный ноль.
    #[test]
    fn an_absent_effect_value_contributes_nothing() {
        let mut key = item("key", "-", ALWAYS, "health", 0);
        key.basic_effect = None;
        assert_eq!(Bonuses::from_worn(&[key]), Bonuses::default());
    }
}
