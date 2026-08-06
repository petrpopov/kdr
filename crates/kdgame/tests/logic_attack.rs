//! M7.0b: end-to-end test for `attack::resolve_shot` -- one shot, start to finish.

use glam::Vec3;
use kdgame::logic::accuracy::FireMode;
use kdgame::logic::attack::{
    hit_probability, hits, lands, resolve_shot, Shooter, ShotRejected, Target,
};
use kdgame::logic::damage::Resistances;
use kdgame::logic::health::Health;
use kdgame::logic::items::{AmmoInfo, DamageType, ItemCommon, WeaponInfo};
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

/// The base damage slot of a shot is `weapon.basic + ammo.basic` and takes its TYPE from the
/// cartridge, so every test that expects damage has to load one. This one carries NO damage of its
/// own, which keeps the existing expectations below reading as "the weapon's own number"; the sum
/// and the type are pinned by their own tests.
const PLAIN_AMMO_DAMAGE: i32 = 0;

fn ammo(basic_damage: i32, basic_damage_type: DamageType) -> AmmoInfo {
    AmmoInfo {
        common: common("test_ammo"),
        caliber: 0.0,
        shells_effect: String::new(),
        basic_damage,
        additional_damage: 0,
        basic_damage_type,
        additional_damage_type: DamageType::None,
        range: 100,
        falloff_level: 0,
        damage_falloff: 0,
        basic_quality: 0,
        damage_radius: 0.0,
        trace_effect: String::new(),
        hit_effect: String::new(),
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
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    let mut rng = Lehmer::new(42);
    let before = rng;
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    let target = Target {
        aim: Vec3::new(10.0, 0.0, 0.0),
        armor: None,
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
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    // Aimed costs exactly 30.
    let shooter_ok = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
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
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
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
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    let health_before = Health::full(100);
    let target = Target {
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: None,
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
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };

    // --- Lethal: pool at exactly 50, damage 50 => dead.
    let target_lethal = Target {
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: None,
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

/// `sub_52E700`: the percentage becomes a probability by one `mulss` with `0x3C23D70A`.
///
/// Expected bit patterns computed OUTSIDE this crate (CPython `struct`, single precision) so the
/// assertion cannot agree with the port by sharing its arithmetic -- and `100 -> exactly 1.0f` is
/// the value the short circuit in `hits` depends on.
#[test]
fn a_percentage_becomes_a_probability_by_one_single_precision_multiply() {
    for (percent, expected_bits) in [
        (0_i32, 0x0000_0000_u32),
        (1, 0x3c23_d70a),
        (50, 0x3f00_0000),
        (99, 0x3f7d_70a3),
        (100, 0x3f80_0000),
        (-1, 0xbc23_d70a),
    ] {
        assert_eq!(
            hit_probability(percent).to_bits(),
            expected_bits,
            "percent {percent} must map to {expected_bits:#010x}"
        );
    }
    assert_eq!(
        hit_probability(100),
        1.0,
        "the short circuit needs exactly 1"
    );
}

/// The hit comparison at every boundary it has -- `comiss`/`jb` at `0x5BE01C`, recon note
/// `0x5BDF90`.
///
/// Driven directly rather than through the accuracy formula: the formula's cone gate short-circuits
/// to 100 whenever the scatter radius is small, so the endpoints that matter here are simply not
/// reachable by choosing distances and weapons. Expected values are read off the recovered
/// instruction, not produced by calling the code under test.
#[test]
fn the_shot_lands_unless_the_probability_is_strictly_below_the_roll() {
    // The boundary itself, both sides. Equality LANDS -- `jb` only takes the miss on strictly less.
    assert!(lands(0.5, 0.5), "an exactly equal roll must land");
    assert!(!lands(0.5, 0.500_000_1), "a roll above must miss");
    assert!(lands(0.5, 0.499_999_9), "a roll below must land");
    // The rejected hypothesis, explicitly: the comparison is NOT strict. Under `>`, an equal roll
    // would miss.
    assert_ne!(
        lands(0.5, 0.5),
        0.5_f32 > 0.5_f32,
        "the recovered comparison must disagree with the strict one at equality"
    );
    // Both ends of the generator's own closed range (`Lehmer::next_f32`), at both ends of the
    // percentage. 0% hits ONLY on a roll of exactly 0.0 -- an angle the earlier `0..100` integer
    // form could not express at all.
    assert!(lands(hit_probability(0), 0.0), "0% still takes a 0.0 roll");
    assert!(
        !lands(hit_probability(0), 0.000_000_1),
        "0% takes nothing else"
    );
    assert!(lands(hit_probability(100), 1.0), "100% takes the top roll");
    // A negative percentage cannot reach here from the clamped formula, and must never hit if it
    // somehow does.
    assert!(!lands(hit_probability(-1), 0.0), "negative must never land");
    assert!(
        !lands(hit_probability(i32::MIN), 0.0),
        "the most negative accuracy must never land"
    );
}

/// A certain shot does NOT draw -- the `ucomiss`/`jnp` short circuit at `0x5BE002`.
///
/// This is the part that desynchronises a whole battle if it is wrong, so it is asserted on the
/// generator's own state rather than on the returned flag: two generators start identical, one is
/// asked to resolve a 100% shot, and their NEXT draws must still agree.
#[test]
fn a_certain_shot_leaves_the_generator_untouched() {
    let mut used = Lehmer::new(12345);
    let mut untouched = Lehmer::new(12345);
    let (hit, roll) = hits(100, &mut used);
    assert!(hit, "100% must hit");
    assert_eq!(roll, None, "a certain shot must report no roll at all");
    assert_eq!(
        used.next_f32().to_bits(),
        untouched.next_f32().to_bits(),
        "the certain shot must not have advanced the generator"
    );

    // 99% is the other side of that boundary: it DOES draw, and the generator moves on.
    let mut drawn = Lehmer::new(12345);
    let mut reference = Lehmer::new(12345);
    let (_, roll) = hits(99, &mut drawn);
    let expected = reference.next_f32();
    assert_eq!(
        roll.map(f32::to_bits),
        Some(expected.to_bits()),
        "99% must consume exactly the generator's next draw"
    );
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
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    let health_before = Health {
        current: 73,
        max: 100,
    };
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
        unit_accuracy: 0.0,
        sitting: false,
        current_mp: 100,
    };
    let target = Target {
        aim: Vec3::new(100.0, 0.0, 0.0),
        armor: None,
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
    assert_eq!(result.damage, None);
    assert_eq!(result.reaction, None);
    assert!(!result.died);
    // The rejected hypothesis: a miss does not shave even a single point off the pool.
    assert_ne!(result.health_after.current, health_before.current - 1);
}

/// M7: the three damage slots, end to end through a real shot.
///
/// The weapon here is typed `none` on its own base column -- 22 of the 49 shipped rows are, `k16`
/// among them -- and it still wounds, because the base slot is typed by the CARTRIDGE. That is the
/// exact defect a live run caught after the arithmetic tests and the emulator oracle both passed:
/// every formula was right and the input to one of them came from the wrong column.
#[test]
fn a_shot_applies_all_three_damage_slots_with_the_ammo_typing_the_base_one() {
    let inv = shipped_inv();
    let mut w = weapon(20, 3, 6, DamageType::None, 70);
    w.additional_damage = 10;
    w.additional_damage_type = DamageType::Shock;
    let mut a = ammo(15, DamageType::Strike);
    a.additional_damage = 20;
    a.additional_damage_type = DamageType::Flame;

    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    let target = Target {
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: None,
        from_rear: false,
        // A shock resistance that must bite on slot 2 and touch nothing else.
        resistances: Resistances {
            shock: 50,
            electric: 0,
            flame: 0,
        },
        health: Health::full(100),
    };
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
    let block = result.damage.expect("a hit carries a damage block");
    // Base slot: 6 + 15, typed by the ammunition.
    assert_eq!(block.slots[0].scaled, 21);
    assert_eq!(block.slots[0].damage_type, DamageType::Strike);
    // Weapon's additional slot: shock, halved by resistance, into a pool the port does not model.
    assert_eq!(block.slots[1].damage_type, DamageType::Shock);
    // Ammunition's additional slot: flame, unresisted here, straight to HP.
    assert_eq!(block.slots[2].damage_type, DamageType::Flame);
    // HP loses base + flame and nothing of the shock.
    assert_eq!(block.health_lost, 41);
    assert_eq!(result.health_after.current, 59);
    // The rejected reading -- the one that shipped before this fix: the weapon's own base type is
    // `none`, so a port reading it deals ZERO.
    assert_ne!(result.health_after.current, 100);
    // Only the base slot counts toward the total, so this 41-point hit is still the LIGHT reaction.
    assert_eq!(block.total, 21);
    assert_eq!(
        result.reaction,
        Some(kdgame::logic::damage::HitReaction::Light)
    );
}

/// A hit that takes nothing off the pool still reports a reaction: the original pushes a state for
/// every surviving target off the block total, not off one slot's outcome.
#[test]
fn a_hit_that_deals_nothing_still_reports_the_light_reaction() {
    let inv = shipped_inv();
    let w = weapon(20, 3, 10, DamageType::Strike, 70);
    // No cartridge at all: the base slot has no type and every slot is skipped.
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: None,
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    let target = Target {
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: None,
        from_rear: false,
        resistances: Resistances::default(),
        health: Health::full(100),
    };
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
    let block = result.damage.expect("a hit carries a damage block");
    assert_eq!(block.health_lost, 0);
    assert_eq!(block.total, 0);
    assert_eq!(result.health_after.current, 100);
    assert!(!result.died);
    assert_eq!(
        result.reaction,
        Some(kdgame::logic::damage::HitReaction::Light)
    );
    assert_ne!(result.reaction, None, "only death silences the reaction");
}
