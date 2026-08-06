//! M7.0b: end-to-end test for `attack::resolve_shot` -- one shot, start to finish.

use glam::Vec3;
use kdgame::logic::accuracy::FireMode;
use kdgame::logic::attack::{hits, resolve_shot, Shooter, ShotRejected, Target, ROLL_SIDES};
use kdgame::logic::damage::{HitZone, Resistances};
use kdgame::logic::health::Health;
use kdgame::logic::items::{DamageType, ItemCommon, WeaponInfo};
use kdgame::logic::pick::BodyCandidate;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::shot::LineOfFire;
use kdgame::logic::unit_inv::UnitInv;

fn common(sys_name: &str) -> ItemCommon {
    ItemCommon {
        sys_name: sys_name.to_owned(),
        name: String::new(),
        basic_cost: 0,
        item_model: String::new(),
        item_shader: String::new(),
        item_width: 0,
        item_height: 0,
        description: String::new(),
    }
}

fn weapon(
    mp_to_shot: i32,
    qty_in_auto_shot: i32,
    basic_damage: i32,
    basic_damage_type: DamageType,
    basic_accuracy_percent: i32,
) -> WeaponInfo {
    WeaponInfo {
        common: common("test_weapon"),
        weight: 0.0,
        min_rank: 0,
        hold_type: "rifle".to_owned(),
        strength: 0,
        wisdom: 0,
        caliber: 0.0,
        qty_in_aim_shot: 1,
        qty_in_auto_shot,
        mp_to_shot,
        mp_to_reload: 0,
        basic_damage,
        additional_damage: 0,
        basic_damage_type,
        additional_damage_type: DamageType::None,
        range: 100,
        basic_quality: 0,
        basic_accuracy_percent,
        shot_sound: String::new(),
        autoshot_sound: String::new(),
        ammo_load_sound: String::new(),
        hold_model: String::new(),
        flash_effect_name: String::new(),
        barrel: None,
        shell: None,
        max_scatter: 0,
    }
}

fn shipped_inv() -> UnitInv {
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
    }
}

/// Autoshot on a single-shot weapon returns `ModeUnavailable` and does not advance the PRNG.
#[test]
fn mode_unavailable_does_not_advance_rng() {
    let inv = shipped_inv();
    // qty_in_auto_shot = 1 => no autoshot.
    let w = weapon(20, 1, 10, DamageType::Strike, 70);
    let mut rng = Lehmer::new(42);
    let before = rng;
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    let target = Target {
        aim: Vec3::new(10.0, 0.0, 0.0),
        armor: None,
        zone: HitZone::Body,
        from_rear: false,
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    let result = resolve_shot(
        &inv,
        &shooter,
        &target,
        FireMode::Autoshot,
        1.0,
        0.0,
        5.0,
        None,
        &[],
        &mut rng,
    );
    assert_eq!(result, Err(ShotRejected::ModeUnavailable));
    // The PRNG must not have advanced.
    assert_eq!(rng, before);
}

/// Exactly enough MP allows the shot; one point fewer rejects with the right numbers.
#[test]
fn exactly_enough_mp_allows_the_shot_but_one_less_rejects() {
    let inv = shipped_inv();
    let w = weapon(30, 3, 10, DamageType::Strike, 100);
    // Aimed costs exactly 30.
    let shooter_ok = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 30,
    };
    let shooter_short = Shooter {
        current_mp: 29,
        ..shooter_ok
    };
    let target = Target {
        aim: Vec3::new(5.0, 0.0, 0.0),
        armor: None,
        zone: HitZone::Body,
        from_rear: false,
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    // Enough: the shot goes through (accuracy 100 => guaranteed hit at this short range).
    let result_ok = resolve_shot(
        &inv,
        &shooter_ok,
        &target,
        FireMode::Aimed,
        1.0,
        0.0,
        5.0,
        None,
        &[],
        &mut Lehmer::new(1),
    );
    assert!(result_ok.is_ok(), "shot with enough MP must succeed");

    // One short: rejected, with exact needed/have.
    let result_short = resolve_shot(
        &inv,
        &shooter_short,
        &target,
        FireMode::Aimed,
        1.0,
        0.0,
        5.0,
        None,
        &[],
        &mut Lehmer::new(1),
    );
    assert_eq!(
        result_short,
        Err(ShotRejected::NotEnoughMovePoints {
            needed: 30,
            have: 29
        })
    );
}

/// A blocked line of fire returns the trace outcome and spends no MP.
#[test]
fn blocked_line_of_fire_spends_no_mp() {
    let inv = shipped_inv();
    let w = weapon(20, 3, 10, DamageType::Strike, 70);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    // A bystander body at x=5 blocks the path to x=10.
    let bystander = BodyCandidate {
        id: 99,
        base: [5.0, 0.0, -0.5],
    };
    let target = Target {
        aim: Vec3::new(10.0, 0.0, 0.0),
        armor: None,
        zone: HitZone::Body,
        from_rear: false,
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    let mut rng = Lehmer::new(42);
    let result = resolve_shot(
        &inv,
        &shooter,
        &target,
        FireMode::Aimed,
        1.0,
        0.0,
        5.0,
        None,
        &[bystander],
        &mut rng,
    );
    match result {
        Err(ShotRejected::Blocked(lof)) => {
            assert!(!lof.is_clear());
            assert!(matches!(lof, LineOfFire::BlockedByBody { id: 99, .. }));
        }
        other => panic!("expected Blocked, got {other:?}"),
    }
    // MP must not have been spent.
    assert_eq!(shooter.current_mp, 100);
}

/// A hit without armour and damage_falloff=0 removes exactly basic_damage HP.
#[test]
fn a_hit_removes_exact_damage_without_armour() {
    let inv = shipped_inv();
    let damage = 42;
    let w = weapon(20, 3, damage, DamageType::Strike, 70);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    let health_before = Health::full(100);
    let target = Target {
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: None,
        zone: HitZone::Body,
        from_rear: false,
        resistances: Resistances::default(),
        health: health_before,
    };
    // Cone radius at distance 1.0, angle 0.5° is ~0.0087, below min_scatter => accuracy 100.
    let result = resolve_shot(
        &inv,
        &shooter,
        &target,
        FireMode::Aimed,
        1.0,
        0.0,
        0.5,
        None,
        &[],
        &mut Lehmer::new(1),
    )
    .expect("shot must succeed");
    assert!(result.hit);
    assert_eq!(result.health_after.current, 100 - damage);
    assert_eq!(result.health_after.max, 100);
}

/// A lethal hit sets died=true, reaction=None, health_after.current==0;
/// a non-lethal hit one HP short sets died=false, reaction=Some(..).
#[test]
fn lethal_hit_sets_died_and_no_reaction_while_near_lethal_does_not() {
    let inv = shipped_inv();
    let damage = 50;
    let w = weapon(20, 3, damage, DamageType::Strike, 70);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };

    // --- Lethal: pool at exactly 50, damage 50 => dead.
    let target_lethal = Target {
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: None,
        zone: HitZone::Body,
        from_rear: false,
        resistances: Resistances::default(),
        health: Health {
            current: 50,
            max: 100,
        },
    };
    let result_lethal = resolve_shot(
        &inv,
        &shooter,
        &target_lethal,
        FireMode::Aimed,
        1.0,
        0.0,
        0.5,
        None,
        &[],
        &mut Lehmer::new(1),
    )
    .expect("shot must succeed");
    assert!(result_lethal.hit);
    assert!(result_lethal.died);
    assert_eq!(result_lethal.health_after.current, 0);
    assert_eq!(result_lethal.reaction, None);

    // --- Non-lethal: pool at 51, damage 50 => 1 HP left, not dead.
    let target_alive = Target {
        health: Health {
            current: 51,
            max: 100,
        },
        ..target_lethal
    };
    let result_alive = resolve_shot(
        &inv,
        &shooter,
        &target_alive,
        FireMode::Aimed,
        1.0,
        0.0,
        0.5,
        None,
        &[],
        &mut Lehmer::new(1),
    )
    .expect("shot must succeed");
    assert!(result_alive.hit);
    assert!(!result_alive.died);
    assert_eq!(result_alive.health_after.current, 1);
    assert!(result_alive.reaction.is_some());
}

/// The hit decision at every boundary it has.
///
/// Driven directly rather than through the accuracy formula: the formula's cone gate short-circuits
/// to 100 whenever the scatter radius is small, so the endpoints that matter here are simply not
/// reachable by choosing distances and weapons. Expected values are read off the rule itself
/// ("strictly less than"), not produced by calling the code under test.
#[test]
fn the_hit_roll_is_strictly_below_the_percentage_at_every_boundary() {
    // Zero never hits, on the lowest face there is.
    assert!(!hits(0, 0), "0% must not hit even on face 0");
    // One hits on face 0 and nothing else -- both sides of that boundary.
    assert!(hits(1, 0), "1% must hit on face 0");
    assert!(!hits(1, 1), "1% must not hit on face 1");
    // The top of the die: 99% misses its own face, 100% takes it.
    assert!(!hits(99, 99), "99% must not hit on face 99");
    assert!(hits(100, 99), "100% must hit on the highest face");
    // A negative percentage is a real formula output and must behave like zero, NOT like u32::MAX.
    assert!(!hits(-1, 0), "negative accuracy must never hit");
    assert!(
        !hits(i32::MIN, 0),
        "the most negative accuracy must never hit"
    );
    // The rejected hypothesis: the comparison is NOT `<=`. Under `<=`, 1% would hit on face 1.
    assert_ne!(hits(1, 1), hits(1, 0), "`<` and `<=` must not agree here");
    // The die has exactly the faces the percentage is denominated in.
    assert_eq!(ROLL_SIDES, 100);
}

/// A miss spends the full MP cost and leaves the pool byte-identical.
///
/// The miss is DETERMINISTIC, not seed-hunted: at 100 units with a 1-degree cone the scatter radius
/// (1.75) is past `accuracy_max_scatter`, so the cone gate neither short-circuits nor interpolates
/// and the raw formula runs -- and at `unit_accuracy` 0 it is deeply negative, so the clamp reports
/// exactly 0. `hits` can then never return true, whatever the die shows.
///
/// ⚠️ Do NOT raise the cone angle here to "make it wider". `cone_radius(d, 90.0)` is NEGATIVE in
/// `f32` (the tangent overshoots near the pole), which drives the radius below
/// `accuracy_min_scatter` and short-circuits the gate to 100 -- a shot that then always HITS. That
/// is exactly how this test failed when it was first written.
#[test]
fn a_miss_spends_mp_and_leaves_the_pool_untouched() {
    let inv = shipped_inv();
    let w = weapon(20, 3, 10, DamageType::Strike, 0);
    let health_before = Health {
        current: 73,
        max: 100,
    };
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        unit_accuracy: 0.0,
        sitting: false,
        current_mp: 100,
    };
    let target = Target {
        aim: Vec3::new(100.0, 0.0, 0.0),
        armor: None,
        zone: HitZone::Body,
        from_rear: false,
        resistances: Resistances::default(),
        health: health_before,
    };
    let result = resolve_shot(
        &inv,
        &shooter,
        &target,
        FireMode::Aimed,
        1.0,
        0.0,
        1.0,
        None,
        &[],
        &mut Lehmer::new(1),
    )
    .expect("shot must resolve");

    // The clamp's own floor, not a range check: this is the number that makes the miss certain.
    assert_eq!(
        result.accuracy_percent, 0,
        "the clamp must report exactly zero"
    );
    assert!(!result.hit);
    // Aimed cost of this weapon, read off its own `mp_to_shot` -- a miss still pays in full.
    assert_eq!(result.mp_spent, 20);
    assert_eq!(result.health_after, health_before);
    assert_eq!(result.outcome, None);
    assert_eq!(result.reaction, None);
    assert!(!result.died);
    // The rejected hypothesis: a miss does not shave even a single point off the pool.
    assert_ne!(result.health_after.current, health_before.current - 1);
}
