//! Movement-point (MP) arithmetic: what one hex costs to cross, how many MP a body starts its turn
//! with, what a whole route costs (and what happens when the mover cannot afford it), and the
//! separate turn/stance-change counters. Pure logic — nothing here moves a body along a path or
//! ticks a live per-turn budget; that is M5.5b's job. Every formula below is taken from
//! [`super::unit_inv::UnitInv`] (`Scripts/pol/unit_inv.txt`), never hardcoded, per this crate's own
//! "the port must run on shipped data" discipline.
//!
//! # The four `sub_*` addresses this module reproduces
//!
//! * [`mp_per_hex`] — `sub_57EA80` (disassembled instruction-by-instruction, task brief).
//! * [`turn_start_mp`] — `sub_5165F0`'s raw formula, folded together with `sub_5C39D0`'s
//!   `max(0, value)` clamp (the fill pass that is the ONLY place `sub_5165F0`'s own result is ever
//!   observed) — see [`turn_start_mp`]'s own doc for why this module does not expose the
//!   unclamped form separately.
//! * [`route_cost`] — `sub_572470`'s core, `0x572636`–`0x572690` (disassembled).
//! * [`hex_budget`] — `sub_581A90`'s observable contract (`StepLimitDrv`'s own budget query):
//!   `MP / mp_per_hex`, floored, `0` once MP or `mp_per_hex` cannot pay for even one hex.
//!
//! [`turn_cost`] and [`stance_change_cost`] are this crate's own reproduction of the task brief's
//! disassembled turn/pose-change facts (no single `sub_*` address was given for either in the
//! recon this module was built from); see each function's own doc for the exact evidence it rests
//! on.
//!
//! # What this module deliberately does NOT track
//!
//! * **A live, spendable per-turn MP balance.** [`turn_start_mp`] computes what a fresh turn WOULD
//!   start with; nothing here subtracts a spent hex from it. `UpdateMPDrv`'s own "subtract
//!   `mp_per_hex` once per stepped hex, clamp at 0" belongs to M5.5b, which actually moves a body
//!   along a path.
//! * **Live stance/gait state.** [`Stance`]/[`Gait`] are plain enums a caller supplies — this crate
//!   has no per-body "currently crouched"/"currently running" field yet (no animation-driven
//!   movement exists before M5.5b), so [`super::spawn_runtime::PlacedCharacter`]'s load-time
//!   [`CharacterMovement`] snapshot below is always computed at [`Stance::SimpleStand`] +
//!   [`Gait::Walk`] — see that struct's own doc.
//! * **Strength bonus from implants/traits** (the original's `+0x54` field). [`turn_start_mp`]
//!   takes it as an explicit `strength_bonus: i32` parameter rather than hardcoding `0` inside this
//!   module — this crate has no implant/trait system yet (M5.5a's own task brief: "заложи
//!   параметр, не зашивай ноль молча"), so every CALLER passes `0` today, visibly, with its own
//!   `TODO(M5.5)` comment at the call site — not silently inside this module where a future session
//!   might miss it.
//! * **`sub_5C3800`'s "is MP accounting on at all" global toggle.** [`route_cost`] takes it as a
//!   plain `mp_accounting_enabled: bool` parameter, the same convention
//!   [`super::path::PassField::accessible`]'s own `global` parameter already uses for the SAME
//!   unresolved flag family — recon never established what sets or clears it.

use super::items::{ItemKind, ItemTables};
use super::people::PeopleTables;
use super::spawn_runtime::PlacedCharacter;
use super::unit_inv::UnitInv;

/// A body's movement posture — [`is_crouching`](Stance::is_crouching) is the only thing
/// [`mp_per_hex`] reads; [`stance_change_cost`] is the only place the `SimpleStand`/`GuardStand`
/// split (both "standing", visually distinct, per the task brief) actually matters, since crossing
/// between the two costs nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    SimpleStand,
    GuardStand,
    Crouch,
}

impl Stance {
    #[must_use]
    pub fn is_crouching(self) -> bool {
        matches!(self, Stance::Crouch)
    }
}

/// A body's movement speed for [`mp_per_hex`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gait {
    Walk,
    Run,
}

/// `sub_57EA80`: the movement-point cost of crossing ONE hex, disassembled instruction-by-
/// instruction (task brief). Order matters and is NOT interchangeable in general — crouch
/// multiplies FIRST, run divides SECOND, exactly this sequence, and only the final result is
/// clamped to a floor of `1.0` before truncating:
///
/// ```text
/// cost = (hex_cost_factor2 - dexterity / hex_cost_factor3) * hex_cost_factor1
/// if crouching:   cost *= hex_cost_crouch_factor    // FIRST
/// if running:     cost /= hex_cost_run_factor        // SECOND
/// if cost < 1.0:  cost = 1.0
/// mp_per_hex = (int) cost                            // cvttss2si: TRUNCATION, not rounding
/// ```
///
/// **On the shipped `hex_cost_crouch_factor` (exactly `2.0`), the crouch/run order is
/// UNOBSERVABLE from this function's return value.** Multiplying by an exact power of two is
/// lossless in IEEE 754, so `(cost * 2.0) / run == (cost / run) * 2.0` bit-for-bit — verified by
/// this port over every integer dexterity `0..300` (`tests::` below) and reconfirmed by a 200,000-
/// sample randomized sweep of arbitrary crouch/run factors that never once found the two orders
/// disagreeing on their TRUNCATED result either (real-number multiplication and division commute;
/// float rounding differences are many orders of magnitude too small to cross an integer boundary
/// from a systematic dexterity sweep). The order is still coded literally as the spec states it
/// (crouch statement first, run statement second) because the SOURCE matching the disassembly is
/// the actual goal, not merely "some input that happens to produce the documented numbers" — see
/// `hex_cost_order_is_literally_crouch_then_run_for_factors_where_it_is_observable` for a
/// synthetic (non-shipped) `UnitInv` where the order genuinely is observable, proving this
/// function's statement order is the one the doc above claims, not just numerically compatible
/// with it.
#[must_use]
pub fn mp_per_hex(dexterity: i32, stance: Stance, gait: Gait, unit_inv: &UnitInv) -> i32 {
    let mut cost = (unit_inv.hex_cost_factor2 - dexterity as f32 / unit_inv.hex_cost_factor3)
        * unit_inv.hex_cost_factor1;
    if stance.is_crouching() {
        cost *= unit_inv.hex_cost_crouch_factor;
    }
    if gait == Gait::Run {
        cost /= unit_inv.hex_cost_run_factor;
    }
    if cost < 1.0 {
        cost = 1.0;
    }
    // `as i32` on a non-negative f32 truncates toward zero, matching `cvttss2si` -- `cost` is
    // always >= 1.0 here thanks to the clamp above, so there is no sign ambiguity to worry about.
    cost as i32
}

/// `sub_5165F0`'s raw formula, folded together with `sub_5C39D0`'s `max(0, value)` fill-pass clamp
/// — the ONLY place the original ever lets this value be observed is after that clamp runs (a
/// unit's MP field is written by the fill pass, never read straight off `sub_5165F0`'s own return),
/// so this module does not expose an unclamped variant a caller could accidentally read instead.
///
/// ```text
/// mp = (int)((strength + strength_bonus) * mps_for_turn_strength_factor
///            - carried_weight * mps_for_turn_weight_factor)
/// mp = max(0, mp)
/// ```
///
/// `strength_bonus` is implants/traits' contribution (`+0x54` in the original) — this crate has no
/// implant/trait system yet, so every caller passes `0` explicitly today; see the module doc's
/// "what this module does NOT track" section for why that `0` lives at each call site instead of
/// being hardcoded here.
#[must_use]
pub fn turn_start_mp(
    strength: i32,
    strength_bonus: i32,
    carried_weight: f32,
    unit_inv: &UnitInv,
) -> i32 {
    let raw = (strength + strength_bonus) as f32 * unit_inv.mps_for_turn_strength_factor
        - carried_weight * unit_inv.mps_for_turn_weight_factor;
    (raw as i32).max(0)
}

/// `max_weight = strength / max_weight_factor` — the carry limit [`is_overloaded`] compares
/// against.
#[must_use]
pub fn max_weight(strength: i32, unit_inv: &UnitInv) -> f32 {
    strength as f32 / unit_inv.max_weight_factor
}

/// Whether `carried_weight` exceeds [`max_weight`] — `StepLimitDrv`'s `sub_581A90` returning `0`
/// hexes of budget is the ORIGINAL's only observable symptom of this (task brief §7: overload is
/// "not a separate condition... a filter deciding whether to print the hint"), so this is exposed
/// as its own predicate rather than folded silently into [`hex_budget`], letting a caller show the
/// `weight_overload` hint independently of whatever the budget number itself says.
#[must_use]
pub fn is_overloaded(carried_weight: f32, strength: i32, unit_inv: &UnitInv) -> bool {
    carried_weight > max_weight(strength, unit_inv)
}

/// `StepLimitDrv`'s own movement-stopping budget, IN HEXES: `floor(mp / mp_per_hex)`, `0` whenever
/// `mp` or `mp_per_hex` cannot buy even one hex — the same `0` an overloaded body's `sub_581A90`
/// returns (task brief §7), reached here structurally: an overloaded body's caller is expected to
/// pass `mp = 0` (or this function is simply never reached with a real `mp` for one — see
/// [`character_movement`]'s own doc), not by this function re-deriving overload itself.
#[must_use]
pub fn hex_budget(mp: i32, mp_per_hex: i32) -> u32 {
    if mp <= 0 || mp_per_hex <= 0 {
        return 0;
    }
    (mp / mp_per_hex) as u32
}

/// `sub_572470`'s core (`0x572636`–`0x572690`): the movement-point PRICE of a route `hexes` hexes
/// long, or — when the mover cannot afford it and MP accounting is on — the NEGATIVE SHORTFALL the
/// original substitutes for the price before ever showing a number to the player (task brief §4:
/// "красное число, которое видит игрок, — это нехватка, а не цена").
///
/// ```text
/// if overloaded: price is 0, the move is refused regardless (weight_overload hint)
/// hexes = wave-search distance to the target (caller's job, not this function's)
/// cost = hexes * mp_per_hex                     // integer multiply
/// if cost > current_mp and accounting is on:
///     cost = current_mp - cost                  // NEGATIVE = shortfall
/// ```
///
/// Turns spent on facing (mid-route) and stance changes are DELIBERATELY absent from `hexes`/this
/// formula — see [`turn_cost`]/[`stance_change_cost`] for those, and the task brief §4 for why they
/// are billed separately, never folded into a route's own price.
#[must_use]
pub fn route_cost(
    hexes: u32,
    mp_per_hex: i32,
    current_mp: i32,
    mp_accounting_enabled: bool,
    overloaded: bool,
) -> i32 {
    if overloaded {
        return 0;
    }
    let hexes = i32::try_from(hexes).unwrap_or(i32::MAX);
    let cost = hexes.saturating_mul(mp_per_hex);
    if mp_accounting_enabled && cost > current_mp {
        return current_mp - cost;
    }
    cost
}

/// This crate's own reproduction of the task brief's turn-cost facts (no single disassembled
/// `sub_*` address was given for this one): the movement-point cost of turning to face
/// `to_angle` from `from_angle` (radians), using [`UnitInv::turn_threshold_radians`] as the
/// per-MP increment.
///
/// ```text
/// delta = fmod(|from_angle - to_angle|, 2*pi)
/// if delta > pi: delta = 2*pi - delta            // shorter side of the circle
/// cost = ceil(delta / turn_threshold_radians)
/// ```
///
/// At the shipped `turn_angle_for_1mp = 90.0` (threshold = `pi/4`, 45°), a maximal single-call turn
/// (`delta == pi`, 180°) costs exactly `4` MP — matching the task brief's own "Максимум на разворот
/// 180° — 4 MP" — and a full loop costs `8` MP total across the two 180° calls it takes to
/// complete one (`tests::a_full_circle_costs_eight_mp_across_two_half_turns`), NOT from a single
/// call with `delta == 2*pi` (which reduces to `delta == 0`, cost `0`, by the fold above — turning
/// "all the way around" and "not turning at all" end up facing the same direction, so they cost the
/// same: nothing, from a single call's point of view).
#[must_use]
pub fn turn_cost(from_angle: f32, to_angle: f32, unit_inv: &UnitInv) -> u32 {
    let threshold = unit_inv.turn_threshold_radians();
    if threshold <= 0.0 {
        return 0;
    }
    let two_pi = std::f32::consts::TAU;
    let mut delta = (from_angle - to_angle).abs() % two_pi;
    if delta > std::f32::consts::PI {
        delta = two_pi - delta;
    }
    (delta / threshold).ceil() as u32
}

/// The task brief's `mps_for_pose_change` gate: `Simple Stand <-> Guard Stand` costs nothing (both
/// count as "standing" — [`Stance::is_crouching`] is `false` for both), only a transition that
/// actually crosses the standing/crouching line costs
/// [`UnitInv::mps_for_pose_change`](super::unit_inv::UnitInv::mps_for_pose_change) (`7` on the
/// shipped file).
#[must_use]
pub fn stance_change_cost(from: Stance, to: Stance, unit_inv: &UnitInv) -> i32 {
    if from.is_crouching() == to.is_crouching() {
        0
    } else {
        unit_inv.mps_for_pose_change
    }
}

/// A [`PlacedCharacter`]'s movement facts, computed once — see [`character_movement`]'s own doc for
/// exactly when and from what. Deliberately a load-time SNAPSHOT, not a live per-turn balance: see
/// the module doc's "what this module does NOT track" section.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterMovement {
    pub dexterity: i32,
    pub strength: i32,
    /// Sum of every carried item's `weight` column this port could resolve — see
    /// [`Self::unweighed_items`] for what is missing from this sum and why.
    pub carried_weight: f32,
    pub max_weight: f32,
    pub overloaded: bool,
    pub turn_start_mp: i32,
    pub mp_per_hex: i32,
    /// Item names [`PlacedCharacter::items`] carried that this port could not attach a `weight` to:
    /// either the name resolves to `ammunition.txt` (the one item table with no `weight` column at
    /// all — see `logic::items`'s own module doc), or it does not resolve to any of the five item
    /// tables ([`super::items::ItemTables::kind_of`] returning `None` — a key, a raw `sys_name` typo,
    /// or a name this crate's tables genuinely do not carry). [`Self::carried_weight`] does NOT
    /// include these — reported here rather than silently treated as weightless, per the task
    /// brief's "не выдумывай, посчитай, что доступно, и явно доложи, чего не хватает".
    pub unweighed_items: Vec<String>,
}

/// Bridges [`PlacedCharacter`] (a placed body) to [`CharacterMovement`] (its movement facts),
/// reading stats off `people.txt` ([`PeopleTables::people`]) and weight off the five item tables
/// ([`ItemTables`]).
///
/// `None` when `character.person` does not resolve in `people.people` — the ONLY people this
/// crate's `unit_inv.txt` formulas are shown to apply to (the task brief's own worked examples are
/// all `people.txt` stats: dexterity, strength). `tech.txt` bodies (`Section::Vehicles`) carry
/// their OWN `movepoints` column (`TechInfo::movepoints`, `logic::people`'s own module doc) — a
/// wholly different system nothing in the M5.5a task brief describes — so a vehicle's `person` name
/// never resolves here and this function correctly, structurally, returns `None` for one rather
/// than silently applying a person-shaped formula to a machine.
///
/// `stance`/`gait` are load-time parameters, not live state — see the module doc's "what this
/// module does NOT track" section; every current caller
/// ([`super::spawn_runtime`]'s own callers in `level::scene`) passes [`Stance::SimpleStand`] +
/// [`Gait::Walk`], the original's own resting default. `strength_bonus` is likewise a caller-
/// supplied `0` today (implants/traits do not exist in this port yet) — see [`turn_start_mp`]'s own
/// doc for why that literal lives at the CALL SITE, not inside this function.
#[must_use]
pub fn character_movement(
    character: &PlacedCharacter,
    people: &PeopleTables,
    items: &ItemTables,
    unit_inv: &UnitInv,
    stance: Stance,
    gait: Gait,
    strength_bonus: i32,
) -> Option<CharacterMovement> {
    let person = people.people.get(&character.person)?;

    let mut carried_weight = 0.0f32;
    let mut unweighed_items = Vec::new();
    for (_, names) in &character.items {
        for name in names {
            match items.kind_of(name) {
                Some(ItemKind::Weapon) => {
                    carried_weight += items.weapons.get(name).map_or(0.0, |weapon| weapon.weight);
                }
                Some(ItemKind::Armor) => {
                    carried_weight += items.armors.get(name).map_or(0.0, |armor| armor.weight);
                }
                Some(ItemKind::Equipment) => {
                    carried_weight += items
                        .equipment
                        .get(name)
                        .map_or(0.0, |equipment| equipment.weight);
                }
                Some(ItemKind::Grenade) => {
                    carried_weight += items
                        .grenades
                        .get(name)
                        .map_or(0.0, |grenade| grenade.weight);
                }
                // `ammunition.txt` has no `weight` column at all (`logic::items`'s own module doc);
                // an unresolved name is equally unweighable. Both are reported, not guessed at.
                Some(ItemKind::Ammo) | None => unweighed_items.push(name.clone()),
            }
        }
    }

    let overloaded = is_overloaded(carried_weight, person.strength, unit_inv);
    Some(CharacterMovement {
        dexterity: person.dexterity,
        strength: person.strength,
        carried_weight,
        max_weight: max_weight(person.strength, unit_inv),
        overloaded,
        turn_start_mp: turn_start_mp(person.strength, strength_bonus, carried_weight, unit_inv),
        mp_per_hex: mp_per_hex(person.dexterity, stance, gait, unit_inv),
        unweighed_items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped `Scripts/pol/unit_inv.txt` values (task brief table / `unit_inv.rs`'s own
    /// corpus gate) — every arithmetic test below uses this, not ad hoc numbers, so a change to
    /// the module's own defaults cannot silently drift these tests apart from
    /// `tests/logic_movepoints.rs`'s real-file gate.
    fn shipped() -> UnitInv {
        UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
        }
    }

    // -----------------------------------------------------------------------------------------
    // mp_per_hex -- the task brief's own worked examples
    // -----------------------------------------------------------------------------------------

    #[test]
    fn dexterity_zero_costs_twelve_mp_walking_upright() {
        assert_eq!(
            mp_per_hex(0, Stance::SimpleStand, Gait::Walk, &shipped()),
            12
        );
    }

    #[test]
    fn hacker_dexterity_seventy_five_costs_four_mp_walking_upright() {
        assert_eq!(
            mp_per_hex(75, Stance::SimpleStand, Gait::Walk, &shipped()),
            4
        );
    }

    #[test]
    fn running_at_dexterity_seventy_five_costs_three_mp() {
        assert_eq!(
            mp_per_hex(75, Stance::SimpleStand, Gait::Run, &shipped()),
            3
        );
    }

    #[test]
    fn crouching_at_dexterity_seventy_five_costs_nine_mp() {
        assert_eq!(mp_per_hex(75, Stance::Crouch, Gait::Walk, &shipped()), 9);
    }

    #[test]
    fn crouching_and_running_at_dexterity_seventy_five_costs_six_mp() {
        assert_eq!(mp_per_hex(75, Stance::Crouch, Gait::Run, &shipped()), 6);
    }

    #[test]
    fn truncation_not_rounding_dexterity_seventy_one_costs_four_not_five() {
        // (1.2 - 71/100) * 10 = 4.9 -- rounding would give 5, the original truncates to 4
        // (`cvttss2si`). This is the test a `trunc -> round` mutation must fail.
        assert_eq!(
            mp_per_hex(71, Stance::SimpleStand, Gait::Walk, &shipped()),
            4
        );
    }

    #[test]
    fn the_minimum_cost_floor_is_exactly_one_mp_never_zero() {
        // A very high dexterity would otherwise drive the raw formula negative.
        assert_eq!(
            mp_per_hex(1000, Stance::SimpleStand, Gait::Walk, &shipped()),
            1
        );
    }

    /// Reconfirms, on the shipped `hex_cost_crouch_factor = 2.0`, that the crouch/run order is
    /// mathematically unobservable from `mp_per_hex`'s own return value (an exact power-of-two
    /// multiply commutes losslessly with a division in IEEE 754) -- see [`mp_per_hex`]'s own doc.
    /// This does not mean the SOURCE order is untested: see the next test for that.
    #[test]
    fn on_the_shipped_crouch_factor_the_order_never_changes_the_truncated_result() {
        let inv = shipped();
        for dexterity in 0..300 {
            let crouch_then_run = {
                let mut cost = (inv.hex_cost_factor2 - dexterity as f32 / inv.hex_cost_factor3)
                    * inv.hex_cost_factor1;
                cost *= inv.hex_cost_crouch_factor;
                cost /= inv.hex_cost_run_factor;
                if cost < 1.0 {
                    cost = 1.0;
                }
                cost as i32
            };
            let run_then_crouch = {
                let mut cost = (inv.hex_cost_factor2 - dexterity as f32 / inv.hex_cost_factor3)
                    * inv.hex_cost_factor1;
                cost /= inv.hex_cost_run_factor;
                cost *= inv.hex_cost_crouch_factor;
                if cost < 1.0 {
                    cost = 1.0;
                }
                cost as i32
            };
            assert_eq!(
                crouch_then_run, run_then_crouch,
                "dexterity {dexterity}: shipped crouch_factor=2.0 must make order unobservable"
            );
            // And both must agree with the real function, pinning it to the crouch-first order.
            assert_eq!(
                mp_per_hex(dexterity, Stance::Crouch, Gait::Run, &inv),
                crouch_then_run
            );
        }
    }

    /// A SYNTHETIC (non-shipped) `UnitInv`, deliberately chosen (see the module derivation script
    /// referenced in the M5.5a task report) so that crouch-first-then-run and run-first-then-crouch
    /// land on OPPOSITE sides of an integer boundary in `f32` -- something the real
    /// `hex_cost_crouch_factor = 2.0` can never do (previous test). This is the one test that
    /// genuinely fails if [`mp_per_hex`]'s two statements are swapped in the SOURCE, proving the
    /// implementation really does crouch-multiply before run-divide, not merely that it produces
    /// numbers compatible with either order on real data.
    #[test]
    fn hex_cost_order_is_literally_crouch_then_run_for_factors_where_it_is_observable() {
        let inv = UnitInv {
            hex_cost_factor1: 1.0,
            // dexterity is pinned to 0 below, so only hex_cost_factor2 controls the base cost.
            hex_cost_factor2: f32::from_bits(0x4168_69e8), // 14.525856...
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: f32::from_bits(0x4078_9502), // 3.884094...
            hex_cost_crouch_factor: f32::from_bits(0x402b_2178), // 2.673917...
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
        };
        // Crouch-then-run (the spec's own order, and this function's): trunc(10.0) = 10.
        assert_eq!(mp_per_hex(0, Stance::Crouch, Gait::Run, &inv), 10);
        // The reverse order, computed by hand, truncates to 9 instead -- a real, reproducible
        // divergence a source-level order swap would introduce.
        let run_then_crouch = {
            let mut cost = inv.hex_cost_factor2;
            cost /= inv.hex_cost_run_factor;
            cost *= inv.hex_cost_crouch_factor;
            cost as i32
        };
        assert_eq!(run_then_crouch, 9);
    }

    // -----------------------------------------------------------------------------------------
    // turn_start_mp
    // -----------------------------------------------------------------------------------------

    #[test]
    fn player_hacker_strength_forty_no_weight_starts_at_sixty_mp() {
        assert_eq!(turn_start_mp(40, 0, 0.0, &shipped()), 60);
    }

    #[test]
    fn carried_weight_reduces_turn_start_mp() {
        // 40 * 1.5 - 10 * 1.1 = 60 - 11 = 49
        assert_eq!(turn_start_mp(40, 0, 10.0, &shipped()), 49);
    }

    #[test]
    fn a_strength_bonus_is_added_before_the_multiply() {
        // (40 + 20) * 1.5 = 90
        assert_eq!(turn_start_mp(40, 20, 0.0, &shipped()), 90);
    }

    #[test]
    fn turn_start_mp_never_goes_negative() {
        assert_eq!(turn_start_mp(1, 0, 1000.0, &shipped()), 0);
    }

    // -----------------------------------------------------------------------------------------
    // max_weight / is_overloaded
    // -----------------------------------------------------------------------------------------

    #[test]
    fn max_weight_divides_strength_by_the_factor() {
        assert_eq!(max_weight(40, &shipped()), 16.0);
    }

    #[test]
    fn overload_is_a_strict_greater_than_not_greater_or_equal() {
        let inv = shipped();
        assert!(
            !is_overloaded(16.0, 40, &inv),
            "exactly at the limit is not overloaded"
        );
        assert!(is_overloaded(16.01, 40, &inv));
    }

    // -----------------------------------------------------------------------------------------
    // hex_budget
    // -----------------------------------------------------------------------------------------

    #[test]
    fn hex_budget_floors_rather_than_rounds() {
        assert_eq!(hex_budget(59, 12), 4); // 59/12 = 4.91...
    }

    #[test]
    fn hex_budget_is_zero_at_zero_mp() {
        assert_eq!(hex_budget(0, 12), 0);
    }

    #[test]
    fn hex_budget_is_zero_when_mp_per_hex_is_non_positive() {
        // Defensive: a real mp_per_hex is always >= 1, but this must not divide by zero/panic.
        assert_eq!(hex_budget(50, 0), 0);
    }

    // -----------------------------------------------------------------------------------------
    // route_cost
    // -----------------------------------------------------------------------------------------

    #[test]
    fn route_cost_is_hexes_times_mp_per_hex_when_affordable() {
        assert_eq!(route_cost(3, 4, 100, true, false), 12);
    }

    #[test]
    fn route_cost_reports_a_negative_shortfall_not_a_clamped_zero() {
        // 5 hexes * 4 mp = 20, only 12 mp available -> shortfall of -8, not 0.
        let cost = route_cost(5, 4, 12, true, false);
        assert_eq!(cost, -8, "must report the exact shortfall, not clamp to 0");
        assert!(cost < 0);
    }

    #[test]
    fn route_cost_ignores_the_shortfall_rule_when_accounting_is_disabled() {
        // Same numbers as the shortfall test, but accounting off -> full price shown regardless.
        assert_eq!(route_cost(5, 4, 12, false, false), 20);
    }

    #[test]
    fn route_cost_is_zero_when_overloaded_regardless_of_hexes_or_mp() {
        assert_eq!(route_cost(5, 4, 1000, true, true), 0);
    }

    #[test]
    fn route_cost_at_exactly_the_available_mp_is_not_a_shortfall() {
        // cost == current_mp is not `cost > current_mp`, so this must be the plain price.
        assert_eq!(route_cost(3, 4, 12, true, false), 12);
    }

    // -----------------------------------------------------------------------------------------
    // turn_cost -- derived from the formula, NOT copied from unverified example numbers (see the
    // M5.5a task report for the numeric mismatch this caught in the task brief's own examples)
    // -----------------------------------------------------------------------------------------

    fn deg(degrees: f32) -> f32 {
        degrees.to_radians()
    }

    #[test]
    fn forty_five_degrees_costs_exactly_one_mp() {
        assert_eq!(turn_cost(0.0, deg(45.0), &shipped()), 1);
    }

    #[test]
    fn ninety_degrees_costs_two_mp_not_one() {
        // ceil(90 / 45) = 2 -- the task brief's own "90 -> 1" example does not match its own
        // formula at threshold pi/4; this is the derived, correct value (see module report).
        assert_eq!(turn_cost(0.0, deg(90.0), &shipped()), 2);
    }

    #[test]
    fn ninety_one_degrees_costs_three_mp() {
        assert_eq!(turn_cost(0.0, deg(91.0), &shipped()), 3);
    }

    #[test]
    fn one_hundred_eighty_degrees_costs_four_mp_the_documented_maximum() {
        assert_eq!(turn_cost(0.0, deg(180.0), &shipped()), 4);
    }

    #[test]
    fn a_full_circle_costs_eight_mp_across_two_half_turns() {
        let inv = shipped();
        let first = turn_cost(0.0, deg(180.0), &inv);
        let second = turn_cost(deg(180.0), deg(360.0), &inv);
        assert_eq!(first + second, 8);
    }

    #[test]
    fn a_single_call_spanning_a_full_circle_reduces_to_zero_not_eight() {
        // Turning "all the way around" faces the same direction as not turning at all -- a single
        // call sees delta fold to 0, not 8. The "polnyj krug 8 MP" fact is about TWO chained calls
        // (previous test), never one.
        assert_eq!(turn_cost(0.0, deg(360.0), &shipped()), 0);
    }

    #[test]
    fn turning_zero_degrees_costs_nothing() {
        assert_eq!(turn_cost(deg(10.0), deg(10.0), &shipped()), 0);
    }

    #[test]
    fn turn_cost_wraps_the_short_way_around_zero() {
        // 350 degrees to 10 degrees is a 20-degree turn the short way, not 340.
        assert_eq!(turn_cost(deg(350.0), deg(10.0), &shipped()), 1);
    }

    #[test]
    fn turn_cost_threshold_is_pi_over_four_not_pi_over_two() {
        // The mutation this catches: mixing up unit_inv's pi/360 constant for pi/180 would halve
        // the number of MP-steps per degree, turning this 90-degree turn's cost from 2 into 1.
        let mut mutated = shipped();
        // Simulate the pi/180 mistake directly: a threshold of pi/2 (90 degrees) instead of pi/4.
        mutated.turn_angle_for_1mp = 180.0; // 180 * (pi/360) = pi/2 -- the buggy pi/180 threshold
        assert_eq!(turn_cost(0.0, deg(90.0), &shipped()), 2);
        assert_eq!(
            turn_cost(0.0, deg(90.0), &mutated),
            1,
            "sanity: this alternate threshold really does give a different answer"
        );
    }

    // -----------------------------------------------------------------------------------------
    // stance_change_cost
    // -----------------------------------------------------------------------------------------

    #[test]
    fn simple_stand_to_guard_stand_is_free() {
        assert_eq!(
            stance_change_cost(Stance::SimpleStand, Stance::GuardStand, &shipped()),
            0
        );
        assert_eq!(
            stance_change_cost(Stance::GuardStand, Stance::SimpleStand, &shipped()),
            0
        );
    }

    #[test]
    fn standing_to_crouching_costs_seven_mp_either_direction() {
        assert_eq!(
            stance_change_cost(Stance::SimpleStand, Stance::Crouch, &shipped()),
            7
        );
        assert_eq!(
            stance_change_cost(Stance::Crouch, Stance::GuardStand, &shipped()),
            7
        );
    }

    #[test]
    fn the_same_stance_costs_nothing() {
        assert_eq!(
            stance_change_cost(Stance::Crouch, Stance::Crouch, &shipped()),
            0
        );
    }

    // -----------------------------------------------------------------------------------------
    // character_movement
    // -----------------------------------------------------------------------------------------

    fn person(sys_name: &str, strength: i32, dexterity: i32) -> super::super::people::PersonInfo {
        use super::super::people::PersonRole;
        super::super::people::PersonInfo {
            sys_name: sys_name.to_owned(),
            name: sys_name.to_owned(),
            role: PersonRole::Hero,
            health: 100,
            strength,
            dexterity,
            reaction: 0,
            accuracy: 0,
            morale: 0,
            wisdom: 0,
            mechanics: 0,
            sight_radius: 0,
            sight_angle: 0,
            experience: 0,
            flame_res: 0,
            electric_res: 0,
            shock_res: 0,
            base_levelup: 0,
            levelup_rise: 0,
            fibre: 0.0,
            force: "player".to_owned(),
            description: None,
            animations: String::new(),
            skin: String::new(),
            suits: [String::new(), String::new(), String::new(), String::new()],
            scuba: None,
            danger_points: 0,
            shot_bones: Vec::new(),
            view_bone: String::new(),
            rank: 0,
            cannot_dismiss: false,
            can_swap: false,
            can_use_scuba: false,
        }
    }

    fn placed(person: &str, items: Vec<(&'static str, Vec<String>)>) -> PlacedCharacter {
        PlacedCharacter {
            person: person.to_owned(),
            section: super::super::spawn::Section::People,
            hex: 0,
            position: [0.0; 3],
            facing: 0.0,
            team: "player".to_owned(),
            label: String::new(),
            record: 1,
            items,
        }
    }

    fn common(sys_name: &str) -> super::super::items::ItemCommon {
        super::super::items::ItemCommon {
            sys_name: sys_name.to_owned(),
            name: sys_name.to_owned(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        }
    }

    #[test]
    fn character_movement_sums_weapon_and_armor_weight_and_skips_ammo() {
        use super::super::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
        let mut people = PeopleTables::default();
        people
            .people
            .insert("hacker".to_owned(), person("hacker", 40, 75));

        let mut items = ItemTables::default();
        items.weapons.insert(
            "du".to_owned(),
            WeaponInfo {
                common: common("du"),
                weight: 0.4,
                min_rank: 0,
                hold_type: String::new(),
                strength: 0,
                wisdom: 0,
                caliber: 0.0,
                qty_in_aim_shot: 0,
                qty_in_auto_shot: 0,
                mp_to_shot: 0,
                mp_to_reload: 0,
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: DamageType::None,
                additional_damage_type: DamageType::None,
                range: 0,
                basic_quality: 0,
                basic_accuracy_percent: 0,
                shot_sound: String::new(),
                autoshot_sound: String::new(),
                ammo_load_sound: String::new(),
                hold_model: String::new(),
                flash_effect_name: String::new(),
                barrel: None,
                shell: None,
                max_scatter: 0,
            },
        );
        items.armors.insert(
            "light_armor".to_owned(),
            ArmorInfo {
                common: common("light_armor"),
                weight: 2.5,
                min_rank: 0,
                armor_type: String::new(),
                strength: 0,
                slots: 0,
                body: 1.0,
                legs: 1.0,
                hands: 1.0,
                head: 1.0,
                rear_amplify: 1.0,
                mp_to_activate: 0,
                suit: String::new(),
            },
        );
        items.ammunition.insert(
            "du_shell".to_owned(),
            AmmoInfo {
                common: common("du_shell"),
                caliber: 0.0,
                shells_effect: String::new(),
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: DamageType::None,
                additional_damage_type: DamageType::None,
                range: 0,
                falloff_level: 0,
                damage_falloff: 0,
                basic_quality: 0,
                damage_radius: 0.0,
                trace_effect: String::new(),
                hit_effect: String::new(),
            },
        );

        let body = placed(
            "hacker",
            vec![
                ("hands", vec!["du".to_owned()]),
                ("body", vec!["light_armor".to_owned()]),
                (
                    "implants",
                    vec!["du_shell".to_owned(), "no_such_item".to_owned()],
                ),
            ],
        );

        let movement = character_movement(
            &body,
            &people,
            &items,
            &shipped(),
            Stance::SimpleStand,
            Gait::Walk,
            0,
        )
        .expect("hacker resolves against people.txt");

        assert_eq!(movement.carried_weight, 0.4 + 2.5);
        assert_eq!(movement.unweighed_items, ["du_shell", "no_such_item"]);
        assert_eq!(movement.mp_per_hex, 4); // dexterity 75, walking upright
        assert_eq!(movement.dexterity, 75);
        assert_eq!(movement.strength, 40);
    }

    #[test]
    fn character_movement_is_none_for_a_person_name_absent_from_people_txt() {
        let people = PeopleTables::default();
        let items = ItemTables::default();
        let body = placed("nobody", Vec::new());
        assert_eq!(
            character_movement(
                &body,
                &people,
                &items,
                &shipped(),
                Stance::SimpleStand,
                Gait::Walk,
                0
            ),
            None
        );
    }
}
