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
    use super::super::{mp_per_hex, Gait};
    use super::{MovementStance, Stance};
    use crate::testkit::shipped_unit_inv as shipped;

    /// Стойка анимации доходит до цены гекса: присед — по цене приседа, акваланг и обе стоячие — по цене стоя.
    #[test]
    fn each_animation_stance_is_billed_as_its_movement_stance() {
        let inv = shipped();
        let cost = |stance: MovementStance| mp_per_hex(75, stance, Gait::Walk, &inv);
        let standing = cost(MovementStance::SimpleStand);
        let crouching = cost(MovementStance::Crouch);
        assert_ne!(standing, crouching, "у данных присед дороже");
        assert_eq!(cost(Stance::Sit.into()), crouching);
        assert_eq!(cost(Stance::Suit.into()), standing);
        assert_eq!(cost(Stance::SimpleStand.into()), standing);
        assert_eq!(cost(Stance::GuardStand.into()), standing);
        // Обратно присед становится сидячей стойкой анимации.
        assert_eq!(Stance::from(MovementStance::Crouch), Stance::Sit);
    }
}
