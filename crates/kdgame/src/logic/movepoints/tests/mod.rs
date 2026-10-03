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
        movepoints_for_shipment: 0,
        movepoints_for_landing: 0,
        // M6 addition (`unit_inv.rs`): the 21 combat-math fields `mp_per_hex`/`turn_start_mp`
        // never read -- shipped values only, present here so this fixture keeps compiling.
        accuracy_common_factor: 1.0,
        accuracy_unit_factor: 1.2,
        accuracy_ammo_factor: 1.0,
        accuracy_distance_factor: 1.0,
        accuracy_distance_power: 1.1,
        accuracy_weapon_value: 1.01,
        accuracy_weapon_factor: 100.0,
        accuracy_sit_factor: 0.25,
        snapshot_accuracy_factor: 2.0,
        autoshot_accuracy_factor: 2.5,
        accuracy_fall_factor: 1.0,
        accuracy_min_scatter: 0.3,
        accuracy_max_scatter: 0.6,
        grenade_max_bounce: 1,
        grenade_throw_factor1: 7.0,
        grenade_throw_factor2: 0.07,
        grenade_throw_factor3: 10.0,
        grenade_throw_factor4: 10.0,
        grenade_accuracy_factor: 90.0,
        grenade_distance_factor: 3.3,
        explosion_damage_base: 70.0,
        damage_fall_off_factor: 10.0,
        blood: 1.0,
    }
}

// mp_per_hex -- the task brief's own worked examples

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

/// A SYNTHETIC (non-shipped) `UnitInv`, deliberately chosen (see
/// `derive_a_crouch_run_order_divergence` below for the in-repo search that finds triples like
/// this one from scratch) so that crouch-first-then-run and run-first-then-crouch land on
/// OPPOSITE sides of an integer boundary in `f32` -- something the real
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
        movepoints_for_shipment: 0,
        movepoints_for_landing: 0,
        // M6 addition (`unit_inv.rs`): the 21 combat-math fields `mp_per_hex` never reads --
        // shipped values only, present here so this fixture keeps compiling.
        accuracy_common_factor: 1.0,
        accuracy_unit_factor: 1.2,
        accuracy_ammo_factor: 1.0,
        accuracy_distance_factor: 1.0,
        accuracy_distance_power: 1.1,
        accuracy_weapon_value: 1.01,
        accuracy_weapon_factor: 100.0,
        accuracy_sit_factor: 0.25,
        snapshot_accuracy_factor: 2.0,
        autoshot_accuracy_factor: 2.5,
        accuracy_fall_factor: 1.0,
        accuracy_min_scatter: 0.3,
        accuracy_max_scatter: 0.6,
        grenade_max_bounce: 1,
        grenade_throw_factor1: 7.0,
        grenade_throw_factor2: 0.07,
        grenade_throw_factor3: 10.0,
        grenade_throw_factor4: 10.0,
        grenade_accuracy_factor: 90.0,
        grenade_distance_factor: 3.3,
        explosion_damage_base: 70.0,
        damage_fall_off_factor: 10.0,
        blood: 1.0,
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

/// Reproduces, IN THIS REPO (not an external, unreproducible script), the search that finds
/// bit patterns like the ones hardcoded in the previous test: for random `(crouch, run)` factor
/// pairs, solve for a `base` cost landing near an exact integer multiple, then perturb it by a
/// few `f32` ULPs and check whether crouch-then-run and run-first-then-crouch round to
/// different integers there. `#[ignore]`d because it is a slow, unindexed local search not
/// meant to run on every `cargo test`; run explicitly with `cargo test -p kdgame --lib
/// derive_a_crouch_run_order_divergence -- --ignored --nocapture` to watch it find one (or
/// several) from scratch and print the winning bit patterns.
#[test]
#[ignore = "slow illustrative derivation, not a regression gate -- see its own doc"]
fn derive_a_crouch_run_order_divergence() {
    use super::super::rng::Lehmer;
    let mut rng = Lehmer::new(1);
    let mut found: Option<(f32, f32, f32, i32, i32)> = None;
    'search: for _ in 0..20_000 {
        let crouch = 1.01 + rng.next_f32() * 4.0;
        let run = 1.01 + rng.next_f32() * 4.0;
        for n in 1i64..50 {
            #[allow(clippy::cast_precision_loss)] // `n` is always < 50, exact in `f64`.
            let n_f64 = n as f64;
            let base_center = (n_f64 * f64::from(run) / f64::from(crouch)) as f32;
            let bits = i64::from(base_center.to_bits());
            for delta in -4..=4i64 {
                let candidate_bits = u32::try_from(bits + delta).unwrap_or(0);
                let candidate = f32::from_bits(candidate_bits);
                let crouch_then_run = {
                    let mut cost = candidate * crouch;
                    cost /= run;
                    cost as i32
                };
                let run_then_crouch = {
                    let mut cost = candidate / run;
                    cost *= crouch;
                    cost as i32
                };
                if crouch_then_run != run_then_crouch {
                    found = Some((candidate, crouch, run, crouch_then_run, run_then_crouch));
                    break 'search;
                }
            }
        }
    }
    let (base, crouch, run, a, b) =
        found.expect("a divergent triple must exist somewhere in this search space");
    eprintln!(
        "derived divergence: base={base} (bits {:#010x}) crouch={crouch} (bits {:#010x}) \
             run={run} (bits {:#010x}) crouch-then-run={a} run-then-crouch={b}",
        base.to_bits(),
        crouch.to_bits(),
        run.to_bits(),
    );
    assert_ne!(a, b);
}

// turn_start_mp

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

// M9: vehicles -- `sub_57F2C0` / `sub_581B00`

/// `4 - dexterity / 25`, INTEGER division, clamped at ONE. The shipped `tech.txt` dexterities
/// (`40`, `60`, `70`) are pinned by hand, and both sides of the clamp are exercised.
#[test]
fn a_vehicle_pays_four_minus_dexterity_over_twenty_five_per_hex() {
    assert_eq!(vehicle_mp_per_hex(0), 4);
    // Integer division truncates: `24 / 25 == 0`, so a whole band of dexterities pays `4`.
    assert_eq!(vehicle_mp_per_hex(24), 4);
    assert_eq!(vehicle_mp_per_hex(25), 3);
    // cyber_spider
    assert_eq!(vehicle_mp_per_hex(40), 3);
    // patrol_drone, guard_drone, guard_bot
    assert_eq!(vehicle_mp_per_hex(60), 2);
    // gem
    assert_eq!(vehicle_mp_per_hex(70), 2);
    // The clamp is at ONE, not zero: without it a dexterity of 100 would divide by zero in
    // `hex_budget` (or hand out an infinite range).
    assert_eq!(vehicle_mp_per_hex(100), 1);
    assert_eq!(vehicle_mp_per_hex(1000), 1);
    assert_ne!(vehicle_mp_per_hex(100), 0);
}

/// A vehicle's move points come from the table, and none of the human terms apply.
#[test]
fn a_vehicle_takes_its_move_points_from_the_table_and_is_never_overloaded() {
    use crate::logic::people::TechInfo;

    let mut people = PeopleTables::default();
    people.tech.insert(
        "patrol_drone".to_owned(),
        TechInfo {
            sys_name: "patrol_drone".to_owned(),
            movepoints: 40,
            dexterity: 60,
            ..TechInfo::default()
        },
    );

    let movement = vehicle_movement("patrol_drone", &people).expect("a tech row");
    assert_eq!(movement.turn_start_mp, 40, "straight out of `movepoints`");
    assert_eq!(movement.mp_per_hex, 2);
    assert!(!movement.overloaded, "a vehicle carries nothing");
    assert_eq!(movement.carried_weight, 0.0);
    // 40 MP at 2 per hex is twenty hexes -- the number `sub_581B00` computes.
    assert_eq!(
        hex_budget(movement.turn_start_mp, movement.mp_per_hex, false),
        20
    );

    // A `people.txt` name must NOT resolve here, or the two paths would fight over a body.
    assert!(vehicle_movement("player", &people).is_none());
}

/// M9: a vehicle's weapon is its `tech.txt` row. Pinned on the three shipped shapes, because
/// each one breaks a different single-column test.
#[test]
fn a_vehicle_is_armed_by_its_table_row_not_by_an_inventory() {
    use crate::logic::items::DamageType;
    use crate::logic::people::{TechDamage, TechInfo};

    let row = |basic: i32, additional: i32, range: f32| TechInfo {
        basic_damage: TechDamage {
            amount: basic,
            damage_type: DamageType::Strike,
        },
        additional_damage: TechDamage {
            amount: additional,
            damage_type: DamageType::Shock,
        },
        range,
        ..TechInfo::default()
    };

    // `patrol_drone`: NO basic damage, 41 shock in the ADDITIONAL column, range 5.5. A test
    // that only read `basic_damage` would call this drone unarmed.
    assert!(row(0, 41, 5.5).is_armed());
    // `cyber_spider`: 12 strike at range 26.
    assert!(row(12, 0, 26.0).is_armed());
    // `armored_vechicle`: zeroes everywhere -- genuinely unarmed, and its `ai.txt` row says
    // `fixedtech`, so standing still is the engine's intent, not a port failure.
    assert!(!row(0, 0, 0.0).is_armed());
    // Range without a gun, and a gun without range, are both unarmed: neither column alone
    // decides it.
    assert!(!row(0, 0, 26.0).is_armed());
    assert!(!row(12, 0, 0.0).is_armed());
}

// max_weight / is_overloaded

#[test]
fn max_weight_divides_strength_by_the_factor() {
    assert_eq!(max_weight(40, 0, &shipped()), 16.0);
}

/// `sub_516B20` sums `[+0x54] + [+0x2C]` before dividing, exactly as `sub_5165F0` does for
/// turn-start MP. The port summed only one of them until the emulator oracle caught it, so a
/// strength implant SHRANK nothing and the body was called overloaded on weight it could
/// actually carry. The `assert_ne!` pins the rejected reading: dropping the bonus.
#[test]
fn the_strength_bonus_raises_the_carry_limit_exactly_like_it_raises_turn_mp() {
    let inv = shipped();
    assert_eq!(max_weight(40, 10, &inv), 20.0);
    assert_ne!(
        max_weight(40, 10, &inv),
        max_weight(40, 0, &inv),
        "the bonus term must reach the limit, not be dropped"
    );
    // and the consequence the oracle actually measured: no false overload.
    assert!(!is_overloaded(18.0, 40, 10, &inv));
    assert!(
        is_overloaded(18.0, 40, 0, &inv),
        "without the bonus the same weight WOULD read as overloaded"
    );
}

#[test]
fn overload_is_a_strict_greater_than_not_greater_or_equal() {
    let inv = shipped();
    assert!(
        !is_overloaded(16.0, 40, 0, &inv),
        "exactly at the limit is not overloaded"
    );
    assert!(is_overloaded(16.01, 40, 0, &inv));
}

// hex_budget

#[test]
fn hex_budget_floors_rather_than_rounds() {
    assert_eq!(hex_budget(59, 12, false), 4); // 59/12 = 4.91...
}

#[test]
fn hex_budget_is_zero_at_zero_mp() {
    assert_eq!(hex_budget(0, 12, false), 0);
}

#[test]
fn hex_budget_is_zero_when_mp_per_hex_is_non_positive() {
    // Defensive: a real mp_per_hex is always >= 1, but this must not divide by zero/panic.
    assert_eq!(hex_budget(50, 0, false), 0);
}

/// `sub_581A90` tests carried weight against `max_weight` BEFORE it divides anything, and
/// returns `0` when it loses -- an overloaded body's move budget is zero however much MP it is
/// holding, which is what stops it walking at all (`sub_5BB8B0`'s first-step gate,
/// `super::super::movement::MovingBody::start`).
#[test]
fn hex_budget_is_zero_for_an_overloaded_body_however_much_mp_it_has() {
    assert_eq!(
        hex_budget(999, 1, false),
        999,
        "the same body, not overloaded, has a huge budget"
    );
    assert_eq!(hex_budget(999, 1, true), 0);
}

// spend_mp -- `sub_518DF0`

#[test]
fn spend_mp_subtracts_the_price_from_the_live_balance() {
    assert_eq!(spend_mp(14, 4, true), 10);
}

#[test]
fn spend_mp_clamps_at_zero_rather_than_going_negative() {
    // `sub_518DF0`: `v5 = 0; if (delta + *(this+3) > 0) v5 = delta + *(this+3);`
    assert_eq!(spend_mp(2, 4, true), 0);
}

#[test]
fn spend_mp_is_a_no_op_out_of_combat() {
    // `sub_518DF0`'s `if (sub_5C3800() != 0) return;` -- out of combat NOTHING is deducted, and
    // the balance is handed back untouched rather than clamped/zeroed.
    assert_eq!(spend_mp(14, 4, false), 14);
    assert_eq!(spend_mp(2, 4, false), 2);
}

#[test]
fn spend_mp_takes_any_cost_not_just_a_per_hex_one() {
    // The single deduction seam every future MP source plugs into (this function's own doc):
    // a 45-degree turn (`turn_cost`) and a `use` both go through the SAME call.
    let after_turn = spend_mp(
        14,
        turn_cost(0.0, std::f32::consts::FRAC_PI_4, &shipped()) as i32,
        true,
    );
    assert_eq!(after_turn, 13, "one 45-degree turn costs exactly 1 MP");
    assert_eq!(spend_mp(after_turn, 3, true), 10, "a `use` costs 3 MP");
}

// route_cost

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

// turn_cost -- derived from the formula, NOT copied from unverified example numbers (see the
// M5.5a task report for the numeric mismatch this caught in the task brief's own examples)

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

// stance_change_cost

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

// set_stance / can_crouch -- `sub_545FC0` with its `sub_527F40` pre-check

#[test]
fn crouching_from_standing_bills_exactly_mps_for_pose_change() {
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(100),
        true,
        &shipped(),
    );
    assert_eq!(
        change,
        StanceChange {
            stance: Stance::Crouch,
            changed: true,
            cost: 7,
            refused: None,
        }
    );
}

#[test]
fn standing_up_from_a_crouch_bills_the_same_seven_mp() {
    let change = set_stance(
        Stance::Crouch,
        Stance::SimpleStand,
        Some(100),
        true,
        &shipped(),
    );
    assert_eq!(change.stance, Stance::SimpleStand);
    assert!(change.changed);
    assert_eq!(change.cost, 7);
}

#[test]
fn asking_for_the_stance_a_body_is_already_in_is_free_and_is_not_a_change() {
    let change = set_stance(Stance::Crouch, Stance::Crouch, Some(100), true, &shipped());
    assert_eq!(
        change,
        StanceChange {
            stance: Stance::Crouch,
            changed: false,
            cost: 0,
            // NOT a refusal: the body is already crouching, which is what was asked for.
            refused: None,
        }
    );
}

#[test]
fn crossing_between_the_two_standing_sub_modes_changes_the_field_but_costs_nothing() {
    let change = set_stance(
        Stance::SimpleStand,
        Stance::GuardStand,
        // Deliberately BELOW `mps_for_pose_change`: a free change must never meet the
        // `sub_527F40` gate at all.
        Some(0),
        true,
        &shipped(),
    );
    assert_eq!(change.stance, Stance::GuardStand);
    assert!(change.changed);
    assert_eq!(change.cost, 0);
    assert_eq!(change.refused, None);
}

#[test]
fn a_body_that_cannot_afford_seven_mp_does_not_change_stance_at_all() {
    for mp in 0..7 {
        let change = set_stance(
            Stance::SimpleStand,
            Stance::Crouch,
            Some(mp),
            true,
            &shipped(),
        );
        assert_eq!(
            change,
            StanceChange {
                // The stance STAYS -- `sub_545FC0` is never entered, unlike `set_gait`'s
                // refuse-by-substitution.
                stance: Stance::SimpleStand,
                changed: false,
                cost: 0,
                refused: Some(StanceRefusal::NotEnoughMovePoints),
            },
            "{mp} MP must not buy a 7-MP pose change"
        );
    }
    // Exactly `mps_for_pose_change` is enough: `sub_527F40` tests `mp >= 7`, not `mp > 7`.
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(7),
        true,
        &shipped(),
    );
    assert!(change.changed);
    assert_eq!(change.cost, 7);
}

/// ≙ sub_527f40.
#[test]
fn the_refusal_carries_the_originals_own_reason_code_three() {
    assert_eq!(
        StanceRefusal::NotEnoughMovePoints.reason_code(),
        Some(StanceRefusal::REASON_NOT_ENOUGH_MP)
    );
    assert_eq!(StanceRefusal::REASON_NOT_ENOUGH_MP, 3);
    // The scuba veto is the button's `enabled` state in the original, not a coded refusal.
    assert_eq!(StanceRefusal::SuitForbidsCrouching.reason_code(), None);
}

#[test]
fn a_scuba_suit_forbids_crouching_but_never_standing_up() {
    assert!(!can_crouch(true));
    assert!(can_crouch(false));
    let refused = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(100),
        false,
        &shipped(),
    );
    assert_eq!(
        refused,
        StanceChange {
            stance: Stance::SimpleStand,
            changed: false,
            cost: 0,
            refused: Some(StanceRefusal::SuitForbidsCrouching),
        }
    );
    // `canCrouch` gates the CROUCH direction only -- a suited body that somehow got crouched
    // (a script, a save) must still be able to stand back up.
    let allowed = set_stance(
        Stance::Crouch,
        Stance::SimpleStand,
        Some(100),
        false,
        &shipped(),
    );
    assert!(allowed.changed);
    assert_eq!(allowed.cost, 7);
}

#[test]
fn the_mp_gate_is_checked_before_the_scuba_veto() {
    // Both would refuse; the ORDER matters for which reason the caller reports. `sub_527F40`
    // runs in the BUTTON HANDLER, before `sub_545FC0` is entered at all, while `sub_514AF0`
    // sits inside `sub_545FC0`'s crouch branch -- so a suited body that is also too poor is
    // refused with code 3 (`aiu_no_mps`). An earlier revision of this file had the two the
    // other way round and asserted it.
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(0),
        false,
        &shipped(),
    );
    assert_eq!(change.refused, Some(StanceRefusal::NotEnoughMovePoints));
    // With the balance cleared, the suit is what refuses.
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(7),
        false,
        &shipped(),
    );
    assert_eq!(change.refused, Some(StanceRefusal::SuitForbidsCrouching));
}

#[test]
fn a_body_this_port_keeps_no_balance_for_is_not_gated() {
    // `None` is "no balance exists to compare against" (a vehicle, a trader), not "a balance
    // of zero" -- reading it as zero refused every such body while `set_gait` wrote its field.
    let change = set_stance(Stance::SimpleStand, Stance::Crouch, None, true, &shipped());
    assert!(change.changed);
    assert_eq!(change.stance, Stance::Crouch);
    // The price is still REPORTED; the caller has no field to deduct it from.
    assert_eq!(change.cost, 7);
    assert_eq!(change.refused, None);
}

// character_movement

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
        facing_degrees: 0.0,
        team: "player".to_owned(),
        label: String::new(),
        zone: String::new(),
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

/// Standard fixture item tables: a weapon (`du`, weight `0.4`), an armour piece (`light_armor`,
/// weight `2.5`) and an ammunition record (`du_shell`, no `weight` column at all -- matching
/// the real `ammunition.txt` shape).
fn fixture_items() -> ItemTables {
    use super::super::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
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
    items
}

/// Builds an [`ItemSets`] from literal `item_sets.txt` rows -- the shape a `Scripts/Spawn/`
/// equipment cell actually names (`character_movement`'s own doc): `du_set` a weapon preloaded
/// with ammo, `armor_set` an armour piece, `mixed_set` an ammo/key/money-only pile (nothing
/// weighable at all), `broken_set` a row the ORIGINAL itself cannot parse either (the real
/// shape of `set_body`/`set_knee_left`, `logic::item_sets`'s own module doc).
fn fixture_sets() -> ItemSets {
    let table = crate::logic::table::Table::parse(
        "item_sets.txt",
        "sys_name\tcontent\tcaliber\tdescription\r\n\
             du_set\tweapon(du, du_shell, 10)\t\t\r\n\
             armor_set\tarmor(light_armor)\t\t\r\n\
             mixed_set\tammo(du_shell, 20) key(old_key) money(500)\t\t\r\n\
             broken_set\tequip(medic_toolkit)\t\t\r\n"
            .as_bytes(),
    )
    .expect("parse");
    ItemSets::from_table(&table)
}

#[test]
fn character_movement_expands_equipment_cells_through_item_sets_not_bare_sys_names() {
    let mut people = PeopleTables::default();
    people
        .people
        .insert("hacker".to_owned(), person("hacker", 40, 75));
    let items = fixture_items();
    let sets = fixture_sets();

    // Every cell here is an `item_sets.txt` KEY (`du_set`, `armor_set`, `mixed_set`), matching
    // the real shape a `Scripts/Spawn/*.txt` equipment cell has -- NOT the raw `sys_name`s
    // (`du`, `light_armor`) the pre-fix version of this test (and this function) used.
    let body = placed(
        "hacker",
        vec![
            ("hands", vec!["du_set".to_owned()]),
            ("body", vec!["armor_set".to_owned()]),
            ("implants", vec!["mixed_set".to_owned()]),
        ],
    );

    let movement = character_movement(
        &body,
        &people,
        &items,
        &sets,
        &shipped(),
        Stance::SimpleStand,
        Gait::Walk,
        0,
    )
    .expect("hacker resolves against people.txt");

    // `du_set` expands to the WEAPON `du` (weight 0.4) plus its preloaded ammo (no weight);
    // `armor_set` expands to `light_armor` (weight 2.5); `mixed_set` is entirely unweighable.
    assert_eq!(movement.carried_weight, 0.4 + 2.5);
    assert_eq!(
        movement.unweighed_items,
        ["ammo(du_shell)", "key(old_key)", "money(500)"]
    );
    assert_eq!(movement.mp_per_hex, 4); // dexterity 75, walking upright
    assert_eq!(movement.dexterity, 75);
    assert_eq!(movement.strength, 40);
}

#[test]
fn character_movement_falls_back_to_a_bare_sys_name_when_the_cell_is_not_a_set_key() {
    // A hand-authored/modded cell naming a raw `weapons.txt` sys_name directly, not an
    // `item_sets.txt` key -- measured to be zero shipped equipment cells (`character_movement`'s
    // own doc), but this fallback path must still weigh it, not silently drop it.
    let mut people = PeopleTables::default();
    people
        .people
        .insert("hacker".to_owned(), person("hacker", 40, 75));
    let items = fixture_items();
    let sets = fixture_sets(); // does not carry a "du" row -- only "du_set" does.

    let body = placed("hacker", vec![("hands", vec!["du".to_owned()])]);
    let movement = character_movement(
        &body,
        &people,
        &items,
        &sets,
        &shipped(),
        Stance::SimpleStand,
        Gait::Walk,
        0,
    )
    .expect("hacker resolves against people.txt");

    assert_eq!(movement.carried_weight, 0.4);
    assert!(movement.unweighed_items.is_empty());
}

#[test]
fn character_movement_diagnoses_an_unparsed_set_and_an_unknown_one() {
    let mut people = PeopleTables::default();
    people
        .people
        .insert("hacker".to_owned(), person("hacker", 40, 75));
    let items = fixture_items();
    let sets = fixture_sets();

    let body = placed(
        "hacker",
        vec![(
            "implants",
            vec!["broken_set".to_owned(), "does_not_exist".to_owned()],
        )],
    );
    let movement = character_movement(
        &body,
        &people,
        &items,
        &sets,
        &shipped(),
        Stance::SimpleStand,
        Gait::Walk,
        0,
    )
    .expect("hacker resolves against people.txt");

    assert_eq!(movement.carried_weight, 0.0);
    assert_eq!(
        movement.unweighed_items,
        ["unparsed_set(broken_set)", "unknown_set(does_not_exist)"]
    );
}

// can_run / set_gait / wears_scuba -- `sub_514A70` and `sub_545F70`

#[test]
fn a_body_with_a_run_clip_and_no_scuba_may_run() {
    assert!(can_run(false, WeaponClass::Pistol, 1));
}

#[test]
fn an_empty_run_cell_vetoes_running() {
    // The 10 shipped species with no `Run` row at all, and every `-` cell in one that has it.
    assert!(!can_run(false, WeaponClass::Pistol, 0));
}

#[test]
fn scuba_vetoes_running_even_with_a_run_clip_available() {
    // `sub_514A70`'s FIRST test, and the only one `canCrouch` (`sub_514AF0`) shares.
    assert!(!can_run(true, WeaponClass::Pistol, 3));
}

#[test]
fn autocannon_and_rocket_veto_running_even_where_the_clip_exists() {
    // `big_rat.txt`'s own `Simple Stand`/`Autocannon`/`Run` cell IS filled -- the class term is
    // the only thing that keeps this port agreeing with `sub_514A70` there (this function's own
    // doc). A mutation dropping the class term passes every other test in this module.
    assert!(!can_run(false, WeaponClass::Autocannon, 3));
    assert!(!can_run(false, WeaponClass::Rocket, 3));
    // ...and `Cannon` is NOT in that list: `sub_514A70` tests only 4 and 5.
    assert!(can_run(false, WeaponClass::Cannon, 3));
}

#[test]
fn requesting_run_when_it_is_vetoed_yields_a_walk_not_a_refusal() {
    // `sub_545F70`: `result = 2` and the field IS written -- the caller gets a walking body,
    // never an error.
    let change = set_gait(Gait::Walk, Gait::Run, false);
    assert_eq!(change.gait, Gait::Walk);
    assert!(!change.changed, "walking body asked to run stays walking");
    assert!(change.vetoed);
}

#[test]
fn a_veto_walks_a_body_that_was_already_running() {
    // The re-validation path (`sub_520290` runs this after an equipment change): whatever the
    // field held, `!canRun` forces `2`, and THAT is a real change.
    let change = set_gait(Gait::Run, Gait::Run, false);
    assert_eq!(change.gait, Gait::Walk);
    assert!(change.changed);
    assert!(change.vetoed);
}

#[test]
fn switching_to_run_is_a_change_switching_to_it_twice_is_not() {
    // `sub_545F70`'s `if (v4 && v3 != result)` -- only a REAL change broadcasts `0x17`.
    let first = set_gait(Gait::Walk, Gait::Run, true);
    assert_eq!(first.gait, Gait::Run);
    assert!(first.changed);
    assert!(!first.vetoed);

    let second = set_gait(first.gait, Gait::Run, true);
    assert_eq!(second.gait, Gait::Run);
    assert!(
        !second.changed,
        "asking for the gait a body is already in is not a change"
    );
    assert!(!second.vetoed);
}

#[test]
fn switching_back_to_walk_is_a_change_and_is_never_vetoed() {
    let change = set_gait(Gait::Run, Gait::Walk, false);
    assert_eq!(change.gait, Gait::Walk);
    assert!(change.changed);
    assert!(
        !change.vetoed,
        "a veto is about REFUSING a run, and nothing refuses a walk"
    );
}

#[test]
fn walk_is_the_default_gait() {
    assert_eq!(Gait::default(), Gait::Walk);
}

/// A `body` slot naming an `item_sets.txt` row whose armour's `suit` column reads `scuba` --
/// the shape of the shipped `armor_5` = `armor (mars_dril_m2)` cell, whose armour's own `suit`
/// cell is `scuba`.
#[test]
fn wears_scuba_reads_the_suit_column_through_the_item_set_expansion() {
    let mut items = fixture_items();
    let scuba = {
        let mut armor = items.armors["light_armor"].clone();
        armor.common = common("space_armor");
        armor.suit = SCUBA_SUIT.to_owned();
        armor
    };
    items.armors.insert("space_armor".to_owned(), scuba);
    let sets = crate::logic::table::Table::parse(
        "item_sets.txt",
        "sys_name\tcontent\tcaliber\tdescription\r\n\
             armor_set\tarmor(light_armor)\t\t\r\n\
             scuba_set\tarmor(space_armor)\t\t\r\n"
            .as_bytes(),
    )
    .map(|table| ItemSets::from_table(&table))
    .expect("parse");

    let plain = placed("hacker", vec![("body", vec!["armor_set".to_owned()])]);
    assert!(!wears_scuba(&plain, &items, &sets));

    let diver = placed("hacker", vec![("body", vec!["scuba_set".to_owned()])]);
    assert!(wears_scuba(&diver, &items, &sets));

    // The SLOT matters: `sub_514A70` reads `slot[+8]`, the worn-armour slot, not the backpack.
    let carrying = placed("hacker", vec![("backpack", vec!["scuba_set".to_owned()])]);
    assert!(
        !wears_scuba(&carrying, &items, &sets),
        "a scuba suit in the backpack is not being worn"
    );
}

#[test]
fn wears_scuba_also_reads_a_bare_armors_txt_sys_name() {
    let mut items = fixture_items();
    let scuba = {
        let mut armor = items.armors["light_armor"].clone();
        armor.common = common("space_armor");
        armor.suit = SCUBA_SUIT.to_owned();
        armor
    };
    items.armors.insert("space_armor".to_owned(), scuba);
    let sets = ItemSets::default();
    let diver = placed("hacker", vec![("body", vec!["space_armor".to_owned()])]);
    assert!(wears_scuba(&diver, &items, &sets));
}

#[test]
fn running_reprices_a_hex_exactly_as_mp_per_hex_says_it_should() {
    // The one number a gait change is observable through: dexterity 75 walks at 4 MP/hex and
    // runs at 3 (`hex_cost_run_factor = 1.31`).
    let inv = shipped();
    let walking = mp_per_hex(75, Stance::SimpleStand, Gait::Walk, &inv);
    let running = mp_per_hex(75, Stance::SimpleStand, Gait::Run, &inv);
    assert_eq!((walking, running), (4, 3));
    assert!(running < walking);
}

#[test]
fn character_movement_is_none_for_a_person_name_absent_from_people_txt() {
    let people = PeopleTables::default();
    let items = ItemTables::default();
    let sets = ItemSets::default();
    let body = placed("nobody", Vec::new());
    assert_eq!(
        character_movement(
            &body,
            &people,
            &items,
            &sets,
            &shipped(),
            Stance::SimpleStand,
            Gait::Walk,
            0
        ),
        None
    );
}
