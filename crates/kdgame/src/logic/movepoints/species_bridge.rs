//! Мост между видом стойки анимационного автомата (`model::species::Stance`) и узким перечислением стойки формулы очков движения (`movepoints::Stance`).
use super::Stance as MovementStance;
use crate::model::species::Stance;

/// Мост к [`crate::logic::movepoints::Stance`] — ОТДЕЛЬНОМУ, более узкому перечислению (три варианта) для единственного бита, который читает формула [`crate::logic::movepoints::mp_per_hex`]: пригнуто ли тело. Не объединены: этот тип — ключ АНИМАЦИОННОГО автомата (блок выбора клипа на вариант, включая `Suit`, у которого в формуле присядки/бега `unit_inv.txt` пары нет), и `logic::movepoints` не должен зависеть от системы видов/клипов; поэтому преобразования лежат отдельным файлом в `logic::movepoints` (слой `logic` выше `model`, обратная зависимость модели от `logic` дала бы цикл).
///
/// Без потерь в обе стороны: `SimpleStand`<->`SimpleStand`, `GuardStand`<->`GuardStand`, `Sit`<->`Crouch`; `Suit` (акваланг) эквивалента в стоимости движения не имеет и считается как стоя — формула `mp_per_hex` читает только бит присядки. Обратное направление `Suit` не порождает.
impl From<Stance> for MovementStance {
    fn from(stance: Stance) -> Self {
        match stance {
            Stance::SimpleStand => Self::SimpleStand,
            Stance::GuardStand => Self::GuardStand,
            Stance::Sit => Self::Crouch,
            Stance::Suit => Self::SimpleStand,
        }
    }
}

/// Обратное к [`From<Stance> for MovementStance`] (почему типы раздельны — там).
impl From<MovementStance> for Stance {
    fn from(stance: MovementStance) -> Self {
        match stance {
            MovementStance::SimpleStand => Self::SimpleStand,
            MovementStance::GuardStand => Self::GuardStand,
            MovementStance::Crouch => Self::Sit,
        }
    }
}

#[cfg(test)]
mod stance_bridge_tests {
    use super::{MovementStance, Stance};

    #[test]
    fn simple_and_guard_stand_round_trip_both_ways() {
        for stance in [Stance::SimpleStand, Stance::GuardStand] {
            let bridged: MovementStance = stance.into();
            let back: Stance = bridged.into();
            assert_eq!(back, stance);
        }
    }

    #[test]
    fn sit_maps_to_crouch_and_back() {
        let bridged: MovementStance = Stance::Sit.into();
        assert_eq!(bridged, MovementStance::Crouch);
        let back: Stance = bridged.into();
        assert_eq!(back, Stance::Sit);
    }

    #[test]
    fn suit_is_billed_as_standing_since_movepoints_has_no_scuba_concept() {
        let bridged: MovementStance = Stance::Suit.into();
        assert_eq!(bridged, MovementStance::SimpleStand);
    }
}
