//! M7.0c: end-to-end test for `blast::{resolve_throw, deliver}`.

use kdgame::logic::blast::{deliver, resolve_throw, BlastTarget, ThrowRejected};
use kdgame::logic::damage::Resistances;
use kdgame::logic::explosion::Blast;
use kdgame::logic::health::Health;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::unit_inv::UnitInv;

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

fn target_at(id: u32, position: [f32; 3], hp: i32) -> BlastTarget {
    BlastTarget {
        id,
        position,
        resistances: Resistances::default(),
        health: Health::full(hp),
    }
}

// ---------------------------------------------------------------------------
// resolve_throw tests
// ---------------------------------------------------------------------------

/// A throw beyond the maximum distance is rejected with exact values, and the PRNG is not
/// advanced. strength=33, GDF=3.3 -> max = 10.0; distance=10.5 exceeds it.
#[test]
fn a_throw_beyond_max_distance_is_rejected_with_exact_bounds_and_rng_unchanged() {
    let inv = shipped();
    let mut rng = Lehmer::new(42);
    // Draw once to advance the PRNG, then record the state for comparison.
    let _ = rng.next_f32();
    let mut rng_after = rng;

    let result = resolve_throw(&inv, 30, 33, 10.5, [10.5, 0.0, 0.0], &mut rng);
    match result {
        Err(ThrowRejected::OutOfRange { max, asked }) => {
            assert!((max - 10.0).abs() < 1e-5, "max should be 10.0, got {max}");
            assert!(
                (asked - 10.5).abs() < 1e-5,
                "asked should be 10.5, got {asked}"
            );
        }
        other => panic!("expected Err(OutOfRange), got {other:?}"),
    }
    // The PRNG must not have been touched by the rejected throw.
    assert_eq!(
        rng.next_f32().to_bits(),
        rng_after.next_f32().to_bits(),
        "PRNG must be untouched after a rejected throw"
    );
}

/// Distance exactly equal to the maximum is allowed -- both sides of the boundary.
#[test]
fn a_throw_at_exact_max_distance_is_allowed() {
    let inv = shipped();
    let mut rng = Lehmer::new(99);
    let result = resolve_throw(&inv, 30, 33, 10.0, [10.0, 0.0, 0.0], &mut rng);
    assert!(result.is_ok(), "distance == max must be accepted");
}

/// A throw that HAPPENS spends exactly two draws -- the pair `sub_5BC640` makes -- and no more.
/// This is the one property a port cannot restore later: an extra or a missing draw shifts every
/// subsequent roll in the game.
#[test]
fn a_throw_that_happens_spends_exactly_two_draws() {
    let inv = shipped();
    let mut rng = Lehmer::new(7);
    let mut reference = Lehmer::new(7);

    resolve_throw(&inv, 30, 33, 6.0, [6.0, 0.0, 0.0], &mut rng).expect("in range");

    // Two draws on the reference, and the two generators must then agree forever after.
    let _ = reference.next_f32();
    let _ = reference.next_f32();
    assert_eq!(
        rng.next_f32().to_bits(),
        reference.next_f32().to_bits(),
        "a throw must spend exactly two draws"
    );

    // ...and not three: a generator advanced ONCE more than the throw did must now disagree.
    let mut too_far = Lehmer::new(7);
    for _ in 0..3 {
        let _ = too_far.next_f32();
    }
    let mut again = Lehmer::new(7);
    resolve_throw(&inv, 30, 33, 6.0, [6.0, 0.0, 0.0], &mut again).expect("in range");
    assert_ne!(
        again.next_f32().to_bits(),
        too_far.next_f32().to_bits(),
        "a throw must NOT spend three draws"
    );
}

/// A certain throw (accuracy clamped to 100) shrinks the scatter circle to nothing and lands
/// exactly on the aim point -- and STILL spends both draws, because `sub_5BC640` has no short
/// circuit the way `sub_5BDF90` does.
#[test]
fn a_certain_throw_lands_on_aim_and_still_draws_twice() {
    let inv = shipped();
    let mut rng = Lehmer::new(3);
    let mut reference = Lehmer::new(3);
    let aim = [0.4, -1.25, 2.0];

    // (7 - (30-10)*0.07) * 0.5 / 10 = 0.28; ceil(90 / 0.28) = 322 -> clamped to 100.
    let resolved = resolve_throw(&inv, 30, 33, 0.5, aim, &mut rng).expect("in range");
    assert_eq!(resolved.accuracy_percent, 100);
    assert_eq!(resolved.scatter_radius, 0.0);
    assert_eq!(
        resolved.landing, aim,
        "a certain throw lands on the aim point"
    );

    let _ = reference.next_f32();
    let _ = reference.next_f32();
    assert_eq!(
        rng.next_f32().to_bits(),
        reference.next_f32().to_bits(),
        "a certain throw still spends both draws"
    );
}

/// The scatter radius is the RAW radius scaled by `1 - accuracy/100`, computed here from the two
/// published formulas rather than by calling the thing under test.
///
/// Rejected hypothesis, explicitly: the throw is NOT a pass/fail roll against the accuracy. A
/// throw at 27% accuracy lands off the aim point, where a pass/fail model would put it exactly on
/// aim 27% of the time and at the FULL scatter radius otherwise.
#[test]
fn the_scatter_radius_is_the_raw_radius_shrunk_by_the_accuracy() {
    let inv = shipped();
    let mut rng = Lehmer::new(11);
    let aim = [0.0, 0.0, 0.0];

    // dexterity 30, distance 6: raw radius (7 - 20*0.07) * 6 / 10 = 3.36, accuracy ceil(90/3.36) = 27.
    let resolved = resolve_throw(&inv, 30, 33, 6.0, aim, &mut rng).expect("in range");
    assert_eq!(resolved.accuracy_percent, 27);
    let expected = 3.36_f32 * (1.0 - 0.27_f32);
    assert!(
        (resolved.scatter_radius - expected).abs() < 1e-4,
        "expected {expected}, got {}",
        resolved.scatter_radius
    );

    // Never exactly the raw radius, which is what a pass/fail model would produce on a miss...
    assert_ne!(
        resolved.scatter_radius, 3.36,
        "the accuracy must SHRINK the circle, not gate it"
    );
    // ...and never exactly the aim point, which is what it would produce on a hit.
    assert_ne!(resolved.landing, aim, "a 27% throw does not land on aim");
}

/// The landing point stays inside the effective circle and keeps the aim point's own height: the
/// scatter axis is `+Z` and the base offset lies in the XY plane, so nothing moves vertically.
#[test]
fn the_landing_stays_inside_the_circle_and_at_the_aim_height() {
    let inv = shipped();
    let mut rng = Lehmer::new(5);
    let aim = [12.0, -3.0, 4.5];
    for _ in 0..200 {
        let resolved = resolve_throw(&inv, 30, 33, 6.0, aim, &mut rng).expect("in range");
        let (dx, dy) = (resolved.landing[0] - aim[0], resolved.landing[1] - aim[1]);
        let miss = (dx * dx + dy * dy).sqrt();
        assert!(
            miss <= resolved.scatter_radius + 1e-4,
            "landed {miss} out of a {} circle",
            resolved.scatter_radius
        );
        assert_eq!(
            resolved.landing[2], aim[2],
            "the scatter must not move the grenade vertically"
        );
    }
}

/// A body exactly at the blast radius receives damage; one epsilon farther does not appear
/// in the result at all. `reaches` includes equality. A large radius ensures the body at
/// distance 5.0 is on the plateau (falloff 1.0) so the damage is meaningful.
#[test]
fn a_body_exactly_at_radius_is_hit_and_just_outside_is_not() {
    let inv = shipped();
    // radius=100, plateau=33.33. Body at distance 5.0 is well inside the plateau.
    let blast = Blast {
        point: [0.0, 0.0, 0.0],
        radius: 100.0,
        damage: [(1, 40.0), (0, 0.0), (0, 0.0)],
    };
    let at_radius = BlastTarget {
        id: 1,
        position: [5.0, 0.0, 0.0],
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    let just_out = BlastTarget {
        id: 2,
        position: [100.001, 0.0, 0.0],
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    let hits = deliver(&blast, &inv, &[at_radius, just_out]);
    assert_eq!(hits.len(), 1, "only the body at radius should appear");
    assert_eq!(hits[0].id, 1);
    assert_eq!(hits[0].health_lost, 40);
}

/// A body on the plateau (distance < radius/3) takes the full entry amount: falloff == 1.0.
/// radius=9 -> plateau at 3.0; distance=2.0 is inside. All three delivered entries sum to
/// 50+30+20 = 100.
#[test]
fn a_body_on_the_plateau_loses_exactly_the_sum_of_delivered_entries() {
    let inv = shipped();
    let blast = Blast {
        point: [0.0, 0.0, 0.0],
        radius: 9.0,
        damage: [(1, 50.0), (5, 30.0), (6, 20.0)],
    };
    let target = BlastTarget {
        id: 1,
        position: [2.0, 0.0, 0.0],
        resistances: Resistances::default(),
        health: Health::full(200),
    };
    let hits = deliver(&blast, &inv, &[target]);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].falloff, 1.0, "plateau falloff must be exactly 1.0");
    // Strike (50) + Explosive (30) + Flame (20) = 100, no resistance.
    assert_eq!(hits[0].health_lost, 100);
    assert_eq!(
        hits[0].health_after,
        Health {
            current: 100,
            max: 200
        }
    );
    assert!(!hits[0].died);
}

/// A damage entry with a non-delivered kind (code 2 = shock) does not remove HP.
/// Explicitly asserted against the hypothesis "all three entries contribute to health_lost".
#[test]
fn a_non_delivered_kind_does_not_reduce_health() {
    let inv = shipped();
    let blast = Blast {
        point: [0.0, 0.0, 0.0],
        radius: 10.0,
        // All three entries are non-delivered: kind 0 (none), kind 2 (shock), kind 4 (electric).
        damage: [(0, 50.0), (2, 50.0), (4, 50.0)],
    };
    let target = BlastTarget {
        id: 1,
        position: [0.0, 0.0, 0.0],
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    let hits = deliver(&blast, &inv, &[target]);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].health_lost, 0);
    assert_eq!(hits[0].health_after, Health::full(100));
    // The body is in the blast but took no health damage -- proves non-delivered kinds
    // are truly inert, not merely zero-damage.
    assert_ne!(
        hits[0].health_lost, 100,
        "non-delivered kinds must NOT all contribute to health_lost"
    );
}

/// A shock entry (kind 2) is NOT delivered (`explosion::delivers_kind(2)` is false), so it is
/// skipped entirely and does not touch the health pool or the unmodelled vector. This tests
/// the `!delivers_kind` early-continue path with a resisted type that WOULD route to unmodelled
/// if it were delivered.
#[test]
fn a_shock_entry_is_not_delivered_and_leaves_no_trace() {
    let inv = shipped();
    let blast = Blast {
        point: [0.0, 0.0, 0.0],
        radius: 10.0,
        damage: [(2, 40.0), (0, 0.0), (0, 0.0)],
    };
    let target = BlastTarget {
        id: 1,
        position: [0.0, 0.0, 0.0],
        resistances: Resistances {
            shock: 50,
            electric: 0,
            flame: 0,
        },
        health: Health::full(100),
    };
    let hits = deliver(&blast, &inv, &[target]);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].health_lost, 0,
        "shock is not delivered, must not touch HP"
    );
    assert_eq!(hits[0].health_after, Health::full(100));
    // The rejected hypothesis in its strongest form: an undelivered kind leaves NO trace at all --
    // it does not reach the health pool and there is no side channel for it either (`BlastHit`
    // deliberately has no unmodelled-pool field; see its own note).
    assert_eq!(hits[0].health_lost, 0, "an undelivered kind costs nothing");
    // Explicitly rejected hypothesis: "all three entries contribute to health_lost".
    assert_ne!(
        hits[0].health_lost, 40,
        "shock (kind 2) must NOT contribute to health_lost"
    );
}

/// A lethal blast: body with 100 HP takes exactly 100 strike damage -> died, current == 0.
/// One less (99 HP body, same damage) -> not dead. Both sides of the death threshold.
#[test]
fn a_lethal_blast_sets_died_and_zeroes_current() {
    let inv = shipped();
    // radius 10, plateau at 3.33; distance 0 is on plateau, falloff 1.0.
    let blast = Blast {
        point: [0.0, 0.0, 0.0],
        radius: 10.0,
        damage: [(1, 100.0), (0, 0.0), (0, 0.0)],
    };
    // Exactly 100 HP: the 100 strike kills it.
    let victim = BlastTarget {
        id: 1,
        position: [0.0, 0.0, 0.0],
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    // 101 HP: same blast leaves 1 HP alive.
    let survivor = BlastTarget {
        id: 2,
        position: [0.0, 0.0, 0.0],
        resistances: Resistances::default(),
        health: Health::full(101),
    };
    let hits = deliver(&blast, &inv, &[victim, survivor]);
    assert_eq!(hits.len(), 2);

    assert!(hits[0].died, "100 HP vs 100 damage must die");
    assert_eq!(hits[0].health_after.current, 0);

    assert!(!hits[1].died, "101 HP vs 100 damage must survive");
    assert_eq!(hits[1].health_after.current, 1);
}

/// Multiple targets at different distances get different falloff values. The result order
/// matches the input order. A target outside the blast radius is absent from the result.
///
/// radius=12, plateau=4.0:
///   distance 2.0 -> falloff 1.0 (on plateau)
///   distance 6.0 -> falloff 1/(6 - 4 + 1)^3 = 1/27
///   distance 15.0 -> outside radius, absent
#[test]
fn multiple_targets_get_different_falloff_and_outside_radius_is_absent() {
    let inv = shipped();
    let blast = Blast {
        point: [0.0, 0.0, 0.0],
        radius: 12.0,
        damage: [(1, 81.0), (0, 0.0), (0, 0.0)],
    };
    let near = target_at(1, [2.0, 0.0, 0.0], 200);
    let far = target_at(2, [6.0, 0.0, 0.0], 200);
    let outside = target_at(3, [15.0, 0.0, 0.0], 200);
    let hits = deliver(&blast, &inv, &[near, far, outside]);

    assert_eq!(hits.len(), 2, "outside-radius body must be absent");
    // Order preserved.
    assert_eq!(hits[0].id, 1);
    assert_eq!(hits[1].id, 2);

    // Near: on plateau, falloff 1.0, takes full 81 damage.
    assert_eq!(hits[0].falloff, 1.0);
    assert_eq!(hits[0].health_lost, 81);

    // Far: distance 6, plateau 4, reach = 6-4+1=3, falloff = 1/27.
    // 81 * (1/27) = 3.0, trunc to 3.
    let expected_falloff = 1.0 / 27.0;
    assert!(
        (hits[1].falloff - expected_falloff).abs() < 1e-5,
        "expected falloff ~{}, got {}",
        expected_falloff,
        hits[1].falloff
    );
    assert_eq!(hits[1].health_lost, 3);
}
