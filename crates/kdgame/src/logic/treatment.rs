//! M6.7: healing, and the stat penalty that healing repairs -- `sub_52E540` (the one heal path) and
//! `sub_526B50` (the penalty engine both healing and damage drive).
//!
//! # One routine wounds the stats and repairs them
//!
//! The project has carried "stats fall from wounds and are restored ONLY by treatment" as a bare
//! fact for a long time. The mechanism is now recovered, and it is a single function used from both
//! sides.
//!
//! A body keeps FIVE penalty slots at `pool+23..+27` (`sub_51FAA0` writes `this+j+23`,
//! `sub_515D60` reads it) -- five slots, five stats. `sub_526B50(pool, delta)` is the only thing
//! that moves them:
//!
//! * when the body is at FULL health, all five are reset to zero in one pass, whatever they held;
//! * otherwise each slot takes `delta / 5`, integer division, with a minimum magnitude of one in the
//!   direction of the sign, and `sub_51FAA0` floors every slot at zero.
//!
//! Damage calls it with a POSITIVE delta (`sub_530710`'s periodic-damage step) and healing with the
//! NEGATIVE of the health actually restored (`sub_52E540`), so wounds raise the penalty and healing
//! lowers it. Reaching full health wipes it entirely rather than grinding it down.
//!
//! [`StatPenalties`] is that engine. This crate does not yet subtract the penalty from anything --
//! no consumer of a live stat exists outside [`super::accuracy`], which takes its numbers from the
//! caller -- so the penalty is modelled and tested here, ready to be read, rather than wired into
//! stats that nothing yet recomputes.
//!
//! # The heal amount is a budget, not a dose count
//!
//! `applied = min(effect_value, remaining_charge)`, the charge is debited by exactly that, and the
//! result goes through the SAME [`super::health::Health::apply_delta`] clamp damage uses. Nothing
//! inside `sub_52E540` scales the amount -- not the healer's `mechanics`, not a distance, not the
//! patient's own stats.
//!
//! So `charge` is a pool of healing POINTS. The shipped `standart_medikit` has `basic_effect 6` and
//! `charge 24`: four full applications of six, not twenty-four uses. `advanced_medikit` is `15`/`45`
//! (three), `medic_toolkit` `25`/`100` (four).
//!
//! # What is NOT settled
//!
//! Where the effect value itself comes from before `sub_52E540` reads it (`*(payload+25)`) was not
//! traced, so whether a skill shapes it upstream is unknown -- this module takes it as given.
//!
//! # Regeneration exists, but only out of an implant
//!
//! Health never rises on its own -- the start-of-turn pass `sub_530710` only ever takes health
//! AWAY through its periodic-damage step. The one way a body heals without someone spending a
//! medikit on it is by WEARING an always-on medic: `equipment.txt`'s `metabolism_accelerator`
//! (+6) and `auto_medikit` (+9), both `equipment_type = medic`, `status = always`,
//! `basic_effect_type = health`. Their effect type is what the implant writer `sub_516CD0`
//! files under `A[19]` -- the accumulated REGENERATION channel, not a max-HP bonus.
//!
//! **The tick is no longer UNRESOLVED (KDR-147 wave 4):** the end of the start-of-turn
//! handler itself feeds `A[19]` through the single HP writer `sub_5142C0` and, when anything
//! actually landed, plays the SAME `sub_529C10` message+`hit_medikit` pair a medikit does and
//! drives the penalty through `sub_526B50(-actual)` (contract §1.2,
//! `docs/audit/2026-09-11-recon-contracts.md`; `[ДИЗ 0x530933..0x53098D]`). So a worn
//! `always` medic heals once per own turn start through the ordinary clamp, a whole body
//! heals nothing and stays silent, and the dose never burns out. The scene side lives in
//! `GameScene::begin_side_turn` (the "step 7" comment); this module deliberately keeps
//! offering no tick of its own: a caller decides when to heal.
//!
//! `sub_5B4490`/`sub_5B85B0` remain a DIFFERENT mechanism -- treatment with a chosen item /
//! the AI's self-treatment -- and must not stand in for the implant tick.

use serde::{Deserialize, Serialize};

use super::health::Health;

/// How many penalty slots a body has -- `sub_526B50` loops exactly five times, and five is also the
/// number of stats a wound is understood to touch.
pub const PENALTY_SLOTS: usize = 5;

/// The five stat penalties a wounded body carries, at `pool+23..+27` in the original.
///
/// Every slot is floored at zero (`sub_51FAA0`'s own `if (a3 < 0) a3 = 0`), so a penalty never
/// becomes a bonus however much healing is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StatPenalties {
    slots: [i32; PENALTY_SLOTS],
}

impl StatPenalties {
    #[must_use]
    pub const fn slots(&self) -> &[i32; PENALTY_SLOTS] {
        &self.slots
    }

    /// `sub_526B50(pool, delta)`.
    ///
    /// `delta` follows the ORIGINAL's sign convention, which is the opposite of the health delta it
    /// is derived from: damage passes the points lost as a POSITIVE number and healing passes the
    /// NEGATIVE of the points restored. [`Self::after_health_change`] is the friendlier wrapper.
    ///
    /// `at_full_health` short-circuits everything: the original resets all five slots the moment
    /// current equals max, without looking at `delta` at all.
    pub fn apply(&mut self, delta: i32, at_full_health: bool) {
        if at_full_health {
            self.slots = [0; PENALTY_SLOTS];
            return;
        }
        if delta == 0 {
            return;
        }
        // Integer division, then the original's own "never round a non-zero delta away to nothing"
        // guard: a delta smaller than five still moves every slot by one.
        let mut step = delta / PENALTY_SLOTS as i32;
        if step == 0 {
            step = if delta > 0 { 1 } else { -1 };
        }
        for slot in &mut self.slots {
            *slot = (*slot + step).max(0);
        }
    }

    /// [`Self::apply`] driven by a health change instead of the original's inverted delta:
    /// `health_delta` is negative for damage and positive for healing, matching
    /// [`Health::apply_delta`], and this flips the sign the way `sub_52E540` does before calling
    /// `sub_526B50`.
    pub fn after_health_change(&mut self, health_delta: i32, health: Health) {
        self.apply(-health_delta, health.current == health.max);
    }
}

/// What one application of a medikit did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Treatment {
    /// Points the medikit spent -- `min(effect, charge)`, BEFORE the health clamp. This is what the
    /// charge is debited by.
    pub spent: i32,
    /// Points the body actually gained, after [`Health::apply_delta`]'s clamp at `max`. Can be less
    /// than `spent` when the patient was nearly whole, and that difference is real: the original
    /// debits the charge by `spent` but drives the stat penalty by this.
    pub restored: i32,
    /// What is left in the medikit afterwards.
    pub remaining_charge: i32,
}

/// Applies a medikit to a body: `sub_52E540`'s own order -- take `min(effect, charge)`, debit the
/// charge, add to health through the shared clamp, then measure what actually landed and let it
/// drive the stat penalty.
///
/// Returns `None` when there is nothing to do: a spent medikit (`charge <= 0`) or a
/// non-positive effect. The original's `sub_5142C0` would no-op on a zero delta anyway; reporting it
/// as "no treatment happened" is more useful to a caller than a `Treatment` full of zeroes.
#[must_use]
pub fn treat(
    health: &mut Health,
    penalties: &mut StatPenalties,
    effect: i32,
    charge: i32,
) -> Option<Treatment> {
    if charge <= 0 || effect <= 0 {
        return None;
    }
    let spent = effect.min(charge);
    let before = health.current;
    health.apply_delta(spent);
    let restored = health.current - before;
    penalties.after_health_change(restored, *health);
    Some(Treatment {
        spent,
        restored,
        remaining_charge: charge - spent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped `standart_medikit`: effect 6, charge 24. Four applications, not twenty-four.
    #[test]
    fn a_medikits_charge_is_a_pool_of_points_not_a_use_count() {
        let mut health = Health {
            current: 1,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        let mut charge = 24;
        let mut applications = 0;
        while let Some(done) = treat(&mut health, &mut penalties, 6, charge) {
            charge = done.remaining_charge;
            applications += 1;
        }
        assert_eq!(
            applications, 4,
            "24 points of charge at 6 a time is four uses"
        );
        assert_eq!(charge, 0);
        assert_eq!(health.current, 25);
    }

    /// The last application takes whatever the charge still holds, not the full effect.
    #[test]
    fn the_final_application_spends_only_what_is_left() {
        let mut health = Health {
            current: 0,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        let done = treat(&mut health, &mut penalties, 15, 4).expect("a partial charge still heals");
        assert_eq!(done.spent, 4);
        assert_eq!(done.restored, 4);
        assert_eq!(done.remaining_charge, 0);
    }

    /// A spent medikit does nothing at all, and says so.
    #[test]
    fn a_spent_medikit_treats_nobody() {
        let mut health = Health {
            current: 5,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        assert_eq!(treat(&mut health, &mut penalties, 6, 0), None);
        assert_eq!(health.current, 5);
    }

    /// Healing a nearly-whole body spends the full dose but restores only what fits -- the two
    /// numbers are deliberately separate.
    #[test]
    fn spent_and_restored_differ_when_the_patient_is_nearly_whole() {
        let mut health = Health {
            current: 98,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        let done = treat(&mut health, &mut penalties, 15, 45).expect("treats");
        assert_eq!(done.spent, 15, "the charge is debited by the full dose");
        assert_eq!(done.restored, 2, "but only two points fit");
        assert_eq!(done.remaining_charge, 30);
    }

    /// Damage raises every penalty slot by a fifth of the points lost.
    #[test]
    fn a_wound_raises_every_penalty_slot_by_a_fifth() {
        let mut penalties = StatPenalties::default();
        // 50 points of damage, so delta = +50 in the original's convention.
        penalties.apply(50, false);
        assert_eq!(penalties.slots(), &[10; PENALTY_SLOTS]);
    }

    /// A wound smaller than five still moves every slot -- the original's own "never round it away"
    /// guard.
    #[test]
    fn a_wound_smaller_than_five_still_moves_every_slot_by_one() {
        let mut penalties = StatPenalties::default();
        penalties.apply(2, false);
        assert_eq!(penalties.slots(), &[1; PENALTY_SLOTS]);
    }

    /// Slots are floored at zero: over-healing a lightly wounded body cannot turn a penalty into a
    /// bonus.
    #[test]
    fn healing_past_the_penalty_floors_at_zero_rather_than_going_negative() {
        let mut penalties = StatPenalties::default();
        penalties.apply(10, false); // every slot at 2
        penalties.apply(-500, false);
        assert_eq!(penalties.slots(), &[0; PENALTY_SLOTS]);
    }

    /// Reaching full health wipes the penalty in one pass, regardless of how deep it was -- the
    /// original checks `current == max` BEFORE looking at the delta at all.
    #[test]
    fn full_health_wipes_the_penalty_in_one_pass() {
        let mut penalties = StatPenalties::default();
        penalties.apply(500, false);
        assert_eq!(penalties.slots(), &[100; PENALTY_SLOTS]);
        // A single point of healing, but it completes the body.
        penalties.apply(-1, true);
        assert_eq!(penalties.slots(), &[0; PENALTY_SLOTS]);
    }

    /// The health-driven wrapper flips the sign: damage (a negative health delta) must RAISE the
    /// penalty, which is the confusion this wrapper exists to prevent.
    #[test]
    fn the_health_driven_wrapper_flips_the_sign() {
        let wounded = Health {
            current: 50,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        penalties.after_health_change(-50, wounded);
        assert_eq!(penalties.slots(), &[10; PENALTY_SLOTS]);

        penalties.after_health_change(25, wounded);
        assert_eq!(penalties.slots(), &[5; PENALTY_SLOTS]);
    }

    /// Treatment that completes a body clears the penalty through the same path.
    #[test]
    fn treatment_that_completes_a_body_clears_its_penalty() {
        let mut health = Health {
            current: 90,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        penalties.apply(100, false);
        assert_eq!(penalties.slots(), &[20; PENALTY_SLOTS]);

        treat(&mut health, &mut penalties, 25, 100).expect("treats");
        assert_eq!(health.current, 100);
        assert_eq!(penalties.slots(), &[0; PENALTY_SLOTS]);
    }
}
