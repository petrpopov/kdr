//! M6.8: what a body's worn equipment adds to its stats -- the SECOND summand of every resistance
//! and stat the original reads.
//!
//! # Why this is combat maths, not inventory decoration
//!
//! The original never reads a bare `people.txt` number when it wants a resistance. Its three
//! resistance getters each add TWO fields together (`sub_5166E0` = `*(this+15) + *(this+23)` for
//! shock, `sub_516480` = `*(this+16) + *(this+24)` for flame, `sub_516410` = `*(this+17) +
//! *(this+25)` for electric -- all three disassembled). The first summand is the table base; the
//! second is an equipment bonus. Leaving it out does not merely lose a bonus, it changes the SHAPE
//! of the damage formula's input, because [`super::damage::resisted`] has no clamp: past `100` the
//! multiplier goes negative and damage becomes healing.
//!
//! Measured on the shipped tables, that is reachable with a single item. `equipment.txt` carries
//! three implants whose `basic_effect_type` names exactly the three resisted damage flavours:
//!
//! | item | effect | value |
//! |---|---|---|
//! | `antishocker` | `shock` | +45 |
//! | `thermoregulator` | `flame` | +45 |
//! | `electric_implant` | `electric` | +90 |
//!
//! Base resistances top out at `100` across all 166 `people.txt` rows, so one implant pushes the
//! total past `100` for 23 bodies on shock, 22 on flame and 33 on electric; `motty` reaches `190`
//! electric. How many an outfit can hold is `armors.txt`'s `slots` column -- `0..6` across the 13
//! shipped armours.
//!
//! # What is proven and what is inferred
//!
//! **Proven (disassembly):** that the getters sum two fields, and which field pairs with which
//! flavour.
//!
//! **Proven (data):** the vocabulary below -- every `equipment_type` and `basic_effect_type`
//! spelling, and every shipped effect value, counted directly off `equipment.txt`'s 50 rows.
//!
//! **Inferred, and flagged as such:** that `status == "always"` is the gate deciding which worn
//! items contribute. That reading comes from the column's own three spellings (`always`, `on/off`,
//! `one-time`) rather than from recovered code -- recon never located the writer of the bonus field.
//! It is the only reading the vocabulary supports (an `on/off` scanner needs an activation state
//! this port does not model, and a `one-time` medikit is consumed rather than worn), but a session
//! that finds the writer should check it. [`Bonuses::from_worn`] is the single place that decision
//! lives.
//!
//! # Where the worn list comes from
//!
//! This module does not decide what a body is wearing -- [`super::things`] already reads that from
//! the item scripts, where an implant is a nested `implant(name)` inside an `armor(...)` spec
//! ([`super::things::ThingSpec::Implant`]), and the armour's own `slots` column bounds how many fit.
//! Given that list resolved against [`super::items::ItemTables`], this module turns it into numbers.

use super::items::EquipmentInfo;

/// ⭐ **KDR-147 (волна 4) ≙ переключатель `sub_516CD0`** (`0x516CD0`) — живой канал `A`
/// персонажа (`H[19]`, действующие параметры), в который пишет тип эффекта импланта.
/// Соответствие «spellинг `equipment.txt::basic_effect_type` → тип → канал» снято
/// дизассемблированием писателя (`0x51706B..0x51709E`, байтовые смещения
/// `68,48,4C,54,58,50,5C,60,64` hex) и контрактом §1
/// (docs/audit/2026-09-11-recon-contracts.md): 0 = `A.float[26]` зрение, 1 = `A[18]`
/// интеллект, 2 = `A[19]` регенерация, 3 = `A[21]` сила, 4 = `A[22]` реакция, 5 = `A[20]`
/// точность, 6/7/8 = `A[23..25]` сопротивления shock/flame/electric.
///
/// ⚠️ `health` — это РЕГЕНЕРАЦИЯ (HP/ход), не «бонус к максимуму HP»: `A[19]` читает конец
/// обработчика начала хода тела `sub_530710` (контракт §1.2). Прежнее чтение «health-строки
/// носятся и лечат автоматически» ([`super::treatment`]'s own doc) получило тик именно здесь.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectChannel {
    /// type 0 — `A.float[26]` (зрение, единственный float-канал).
    Sight,
    /// type 1 — `A[18]` (интеллект; второе слагаемое `sub_516C50`).
    Wisdom,
    /// type 2 — `A[19]` (регенерация, HP/ход; тик — конец `sub_530710`).
    Regeneration,
    /// type 3 — `A[21]` (сила; уведомления 0x1A, затем 0x37).
    Strength,
    /// type 4 — `A[22]` (реакция; уведомление 0x10).
    Reaction,
    /// type 5 — `A[20]` (точность; уведомление 0xF).
    Accuracy,
    /// type 6 — `A[23]` (сопротивление shock; отдельной рассылки в свиче нет).
    Shock,
    /// type 7 — `A[24]` (сопротивление flame).
    Flame,
    /// type 8 — `A[25]` (сопротивление electric).
    Electric,
}

/// Spellинг колонки `equipment.txt::basic_effect_type` → канал [`EffectChannel`].
///
/// `None` для прочтений вне девяти контрактовых (`none`/`-`/пустое и выдуманные): у
/// `sub_516CD0` нет ветки по умолчанию — незнакомый тип до писателя не доходит.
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

/// The `status` spelling that makes an item's effect permanent while it is worn -- see the module
/// doc on why this gate is an inference from the data's own vocabulary.
pub const ALWAYS: &str = "always";

/// The `equipment_type` of an implant proper. Not the only type that can carry an `always` effect:
/// two `medic` rows (`metabolism_accelerator`, `auto_medikit`) are `always` too, which is why
/// [`Bonuses::from_worn`] gates on `status` rather than on this.
pub const AMPLIFIER: &str = "amplifier";

/// Everything a worn item can add, by `basic_effect_type`. The spellings are the table's own, and
/// this list is exhaustive over the shipped corpus: `health`, `sight`, `strength`, `reaction`,
/// `wisdom`, `accuracy`, `shock`, `flame`, `electric`, plus `none`/`-` for the 32 rows with no
/// effect at all.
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
    /// Effect spellings outside the shipped nine, kept rather than dropped so a data overlay that
    /// invents one is diagnosable instead of silently ignored -- the same "diagnose, don't drop"
    /// convention [`super::unit_inv::UnitInvLoad::unrecognized`] already sets.
    pub unrecognized: Vec<String>,
}

impl Bonuses {
    /// Sums the effects of everything worn whose `status` is [`ALWAYS`].
    ///
    /// Items with any other status contribute nothing: an `on/off` item needs an activation state
    /// this port does not model, and a `one-time` item is consumed rather than worn. A row with an
    /// effect type but no `basic_effect` value contributes nothing either -- `None` there means the
    /// cell was `-`, not that the effect is zero.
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
                // `none`/`-`/empty are the 32 rows that simply have no effect; they are not a
                // diagnostic.
                "none" | "-" | "" => {}
                other => bonuses.unrecognized.push(other.to_owned()),
            }
        }
        bonuses
    }

    /// The three resistances this body actually fights with: `people.txt` base plus what is worn,
    /// in the shape [`super::damage::route`] wants.
    ///
    /// No clamp, deliberately -- the original's getters are a bare addition, and the damage side's
    /// own missing clamp is what makes a total past `100` observable (module doc).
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

    /// The three shipped resistance implants, with their shipped values.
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

    /// Only `always` items count. An `on/off` scanner and a `one-time` medikit are worn or carried
    /// too, and neither may leak into the sums.
    #[test]
    fn only_always_items_contribute() {
        let worn = [
            item("standart_shield", "shield", "on/off", "none", 0),
            item("standart_medikit", "medic", "one-time", "health", 6),
            item("auto_medikit", "medic", ALWAYS, "health", 9),
        ];
        let bonuses = Bonuses::from_worn(&worn);
        // Only the always-on medic contributes; the one-time medikit's 6 must not appear.
        assert_eq!(bonuses.health, 9);
    }

    /// Two `always` items of the same flavour stack by addition.
    #[test]
    fn two_items_of_the_same_flavour_stack() {
        let worn = [
            item("ir_filter", AMPLIFIER, ALWAYS, "sight", 7),
            item("vision_amplifier", AMPLIFIER, ALWAYS, "sight", 11),
        ];
        assert_eq!(Bonuses::from_worn(&worn).sight, 18);
    }

    /// An effect spelling outside the shipped nine is diagnosed, not dropped.
    #[test]
    fn an_unknown_effect_spelling_is_diagnosed() {
        let worn = [item("mod", AMPLIFIER, ALWAYS, "telepathy", 5)];
        let bonuses = Bonuses::from_worn(&worn);
        assert_eq!(bonuses.unrecognized, ["telepathy"]);
        // ...and it contributes to nothing.
        assert_eq!(
            bonuses,
            Bonuses {
                unrecognized: vec!["telepathy".to_owned()],
                ..Default::default()
            }
        );
    }

    /// THE point of this module: with an implant on, a shipped body's electric resistance passes
    /// `100`, and an electric hit heals it. `motty` ships with `electric_res = 100`.
    #[test]
    fn an_implant_takes_a_shipped_body_past_full_immunity_and_the_hit_heals() {
        let worn = [item("electric_implant", AMPLIFIER, ALWAYS, "electric", 90)];
        let resistances = Bonuses::from_worn(&worn).resistances(0, 100, 0);
        assert_eq!(resistances.electric, 190);

        // 50 points of electric damage at a multiplier of (1 - 1.90) = -0.90.
        match route(50.0, DamageType::Electric, resistances) {
            DamageOutcome::UnmodelledPool { amount, .. } => assert_eq!(amount, -45),
            other => panic!("electric must route to an unmodelled pool, got {other:?}"),
        }
    }

    /// Without the implant the same body is exactly immune, not healed -- the boundary the missing
    /// clamp sits on.
    #[test]
    fn full_base_resistance_alone_is_exact_immunity() {
        let resistances = Bonuses::default().resistances(0, 100, 0);
        match route(50.0, DamageType::Electric, resistances) {
            DamageOutcome::UnmodelledPool { amount, .. } => assert_eq!(amount, 0),
            other => panic!("got {other:?}"),
        }
    }

    /// A row whose effect cell is `-` (parsed as `None`) contributes nothing, and is not mistaken
    /// for an authored zero.
    #[test]
    fn an_absent_effect_value_contributes_nothing() {
        let mut key = item("key", "-", ALWAYS, "health", 0);
        key.basic_effect = None;
        assert_eq!(Bonuses::from_worn(&[key]), Bonuses::default());
    }
}
