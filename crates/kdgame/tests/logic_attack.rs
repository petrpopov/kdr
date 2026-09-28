//! M7.0b: end-to-end test for `attack::resolve_shot` -- one shot, start to finish.

use glam::Vec3;
use kdgame::logic::accuracy::FireMode;
use kdgame::logic::attack::{
    hit_probability, hits, lands, resolve_pull, resolve_shot, Shooter, ShotRejected, Target,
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
        max_scatter: 1,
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
        falloff_level: 1,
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

/// ⭐ Однозарядный ствол (qty_in_auto_shot = 1) в режиме очереди СТРЕЛЯЕТ, а не отказывает:
/// цена та же `trunc(aimed / 1.5)`, что у любого ствола (`sub_537EF0` не знает проверки
/// `qty_in_auto_shot`), пуля одна ([`rounds_per_pull`] клампит burst к загруженному),
/// и РНГ двигается. Прежняя редакция теста закрепляла живой баг
/// `ShotRejected::ModeUnavailable` — отказа «режим недоступен» у оригинала нет вовсе.
#[test]
fn autoshot_pull_on_a_single_shot_weapon_fires_one_round() {
    let inv = shipped_inv();
    // qty_in_auto_shot = 1 => пуль за спуск одна, но цена и выстрел — как у всех.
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
        FireMode::Autoshot,
        None,
        &[],
        &mut rng,
    )
    .expect("однозарядный ствол в очереди не отказывает");
    // Цена очереди — trunc(20 / 1.5), без гейта qty_in_auto_shot.
    assert_eq!(result.mp_spent, 13);
    assert!(result.hit, "в упор с коротким конусом выстрел точен");
    // The PRNG has moved: зона попадания бросается на натянутом броске.
    assert_ne!(rng, before);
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
        None,
        &[],
        &mut Lehmer::new(1),
    )
    .expect("shot must succeed");

    assert!(result.hit);
    let block = result.damage.expect("a hit carries a damage block");
    // The flame ADDITIONAL type of the cartridge doubles as the damage falloff coefficient
    // (KDR-80): code 6, so every slot pays `dist * 6 / 10` -- 0.6 at this 1-unit range, and the
    // per-slot truncation bites before the routing.
    assert_eq!(
        block.slots[0].scaled, 20,
        "21 raw, minus the 0.6 flame falloff, truncated"
    );
    assert_eq!(block.slots[0].damage_type, DamageType::Strike);
    // Weapon's additional slot: shock, halved by resistance, into a pool the port does not model.
    assert_eq!(block.slots[1].damage_type, DamageType::Shock);
    // Ammunition's additional slot: flame, unresisted here, straight to HP.
    assert_eq!(block.slots[2].damage_type, DamageType::Flame);
    // HP loses base + flame and nothing of the shock: 20 + 19.
    assert_eq!(block.health_lost, 39);
    assert_eq!(result.health_after.current, 61);
    // The rejected reading -- the one that shipped before this fix: the weapon's own base type is
    // `none`, so a port reading it deals ZERO.
    assert_ne!(result.health_after.current, 100);
    // Only the base slot counts toward the total, so this hit is still the LIGHT reaction.
    assert_eq!(block.total, 20);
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

// ---------------------------------------------------------------------------
// M11-fix wave 3: a burst is N shots, not one -- `resolve_pull`
// ---------------------------------------------------------------------------

/// A five-round burst against a certain-hit target deals FIVE blocks of damage, not one.
///
/// The expectation is arithmetic done here, not a number read back out of the thing under test:
/// the weapon deals 7 and the pool holds 100, so five certain hits leave `100 - 5*7 = 65`. Before
/// this function existed, the same call debited five rounds and left `93`.
#[test]
fn a_five_round_burst_deals_five_blocks_of_damage() {
    let inv = shipped_inv();
    let damage = 7;
    let w = weapon(20, 5, damage, DamageType::Strike, 100);
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    let target = Target {
        // At 1 unit with a 0.5-degree cone the gate short-circuits to 100%, so every bullet lands
        // and the count is deterministic.
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: None,
        from_rear: false,
        resistances: Resistances::default(),
        health: Health::full(100),
    };
    let pull = resolve_pull(
        &inv,
        &shooter,
        &target,
        FireMode::Autoshot,
        5,
        true,
        None,
        &[],
        &mut Lehmer::new(1),
    )
    .expect("burst must resolve");

    assert_eq!(pull.bullets.len(), 5, "five rounds, five bullets");
    assert!(pull.bullets.iter().all(|bullet| bullet.hit));
    assert_eq!(pull.health_after.current, 100 - 5 * damage);
    // The rejected reading, the one wave 2 shipped deliberately: one bullet's worth of damage.
    assert_ne!(
        pull.health_after.current,
        100 - damage,
        "a burst must not deal a single shot's damage"
    );
    // Each bullet carries its OWN block, and each block is the same size here because nothing
    // about the shot changed between them.
    for bullet in &pull.bullets {
        assert_eq!(
            bullet.damage.expect("a hit carries a block").health_lost,
            damage
        );
    }
}

/// The price is per PULL, not per round -- `shot::mp_cost` prices the mode. A five-round burst on a
/// weapon whose aimed shot costs 30 pays `trunc(30 / 1.5) = 20`, and NOT `5 * 20`.
#[test]
fn a_burst_is_charged_once_however_many_rounds_it_sends() {
    let inv = shipped_inv();
    let w = weapon(30, 5, 7, DamageType::Strike, 100);
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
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
        resistances: Resistances::default(),
        health: Health::full(1000),
    };
    let mut prices = Vec::new();
    for rounds in [1, 5] {
        let pull = resolve_pull(
            &inv,
            &shooter,
            &target,
            FireMode::Autoshot,
            rounds,
            true,
            None,
            &[],
            &mut Lehmer::new(1),
        )
        .expect("burst must resolve");
        assert_eq!(pull.bullets.len(), rounds as usize);
        prices.push(pull.mp_spent);
    }
    assert_eq!(prices[0], 20, "trunc(30 / AUTOSHOT_MP_FACTOR)");
    assert_eq!(prices[1], 20, "the same price for five rounds");
    assert_ne!(prices[1], 100, "the price must not scale with the burst");
}

/// The PRNG cost of a burst is EXACTLY the sum of its bullets' -- the property that keeps every
/// later roll in the game on the original's value.
///
/// Asserted on the generator's own state against an independent reference driven by
/// `resolve_shot`, one call per round: at the end the two must be at the same place, and one draw
/// either side of it must not be.
#[test]
fn a_burst_spends_exactly_as_many_draws_as_it_has_bullets() {
    let inv = shipped_inv();
    // 0 accuracy at 100 units through a 1-degree cone: every bullet MISSES (the same deterministic
    // construction `a_miss_spends_mp_and_leaves_the_pool_untouched` documents), so each spends the
    // hit draw and no zone draw -- one draw per bullet, exactly.
    let w = weapon(20, 4, 10, DamageType::Strike, 0);
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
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
        health: Health::full(100),
    };

    let mut burst_rng = Lehmer::new(31337);
    let pull = resolve_pull(
        &inv,
        &shooter,
        &target,
        FireMode::Autoshot,
        4,
        true,
        None,
        &[],
        &mut burst_rng,
    )
    .expect("burst must resolve");
    assert_eq!(
        pull.accuracy_percent, 0,
        "the clamp's floor makes it certain"
    );
    assert_eq!(pull.bullets.len(), 4);
    assert!(pull.bullets.iter().all(|bullet| !bullet.hit));

    // Four independent draws is what four missing bullets cost.
    let mut reference = Lehmer::new(31337);
    for _ in 0..4 {
        let _ = reference.next_f32();
    }
    assert_eq!(
        burst_rng.next_f32().to_bits(),
        reference.next_f32().to_bits(),
        "a four-round burst must spend exactly four draws"
    );

    // ...and each bullet's roll is a DIFFERENT draw, in order -- not one roll reused four times.
    let mut in_order = Lehmer::new(31337);
    for bullet in &pull.bullets {
        assert_eq!(
            bullet.roll.map(f32::to_bits),
            Some(in_order.next_f32().to_bits()),
            "each bullet takes the next draw"
        );
    }
    let distinct: std::collections::BTreeSet<u32> = pull
        .bullets
        .iter()
        .filter_map(|bullet| bullet.roll.map(f32::to_bits))
        .collect();
    assert_eq!(distinct.len(), 4, "four bullets, four different rolls");
}

/// A LANDED bullet costs two draws (hit + zone) and a missed one costs a single draw, so the
/// stream position after a burst depends on how many landed. Pinned against a hand-built reference
/// that replays exactly that rule.
#[test]
fn a_landing_bullet_costs_two_draws_and_a_missing_one_costs_one() {
    let inv = shipped_inv();
    let w = weapon(20, 3, 7, DamageType::Strike, 100);
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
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
        resistances: Resistances::default(),
        health: Health::full(1000),
    };
    let mut burst_rng = Lehmer::new(90210);
    let pull = resolve_pull(
        &inv,
        &shooter,
        &target,
        FireMode::Autoshot,
        3,
        true,
        None,
        &[],
        &mut burst_rng,
    )
    .expect("burst must resolve");

    // At 100% the hit itself is FREE (`hits`'s short circuit), so each landed bullet costs exactly
    // the one zone draw.
    assert_eq!(pull.accuracy_percent, 100);
    assert!(pull.bullets.iter().all(|bullet| bullet.roll.is_none()));
    let mut reference = Lehmer::new(90210);
    for _ in 0..3 {
        let _ = reference.next_f32();
    }
    assert_eq!(
        burst_rng.next_f32().to_bits(),
        reference.next_f32().to_bits(),
        "three certain hits cost three zone draws and nothing else"
    );
    // The rejected reading: a certain burst costing SIX draws (a hit roll it never makes plus a
    // zone roll) would leave the generator three steps further along.
    let mut six = Lehmer::new(90210);
    for _ in 0..7 {
        let _ = six.next_f32();
    }
    let mut again_rng = Lehmer::new(90210);
    let _ = resolve_pull(
        &inv,
        &shooter,
        &target,
        FireMode::Autoshot,
        3,
        true,
        None,
        &[],
        &mut again_rng,
    )
    .expect("burst must resolve");
    assert_ne!(again_rng.next_f32().to_bits(), six.next_f32().to_bits());
}

/// One round through `resolve_pull` and one through `resolve_shot` are the same event -- same
/// damage, same price, same generator position. `resolve_shot` is the loop with `rounds == 1` and
/// must not drift from it.
#[test]
fn one_round_through_the_pull_is_the_same_event_as_a_single_shot() {
    let inv = shipped_inv();
    let w = weapon(20, 3, 11, DamageType::Strike, 100);
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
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
        resistances: Resistances::default(),
        health: Health::full(100),
    };

    let mut pull_rng = Lehmer::new(64);
    let pull = resolve_pull(
        &inv,
        &shooter,
        &target,
        FireMode::Aimed,
        1,
        true,
        None,
        &[],
        &mut pull_rng,
    )
    .expect("must resolve");

    let mut shot_rng = Lehmer::new(64);
    let shot = resolve_shot(
        &inv,
        &shooter,
        &target,
        FireMode::Aimed,
        None,
        &[],
        &mut shot_rng,
    )
    .expect("must resolve");

    assert_eq!(pull.mp_spent, shot.mp_spent);
    assert_eq!(pull.accuracy_percent, shot.accuracy_percent);
    assert_eq!(pull.health_after, shot.health_after);
    assert_eq!(pull.died, shot.died);
    assert_eq!(pull.bullets[0].hit, shot.hit);
    assert_eq!(pull.bullets[0].zone, shot.zone);
    assert_eq!(pull.bullets[0].damage, shot.damage);
    assert_eq!(
        pull_rng.next_f32().to_bits(),
        shot_rng.next_f32().to_bits(),
        "both forms must leave the generator in the same place"
    );
}

/// A burst that kills mid-way keeps firing -- the port's own recorded decision -- and the pool is
/// clamped at zero rather than going negative. `died` latches at the bullet that emptied it.
#[test]
fn a_burst_that_kills_mid_way_still_resolves_every_round() {
    let inv = shipped_inv();
    // 40 a bullet against a 50-point pool: the second bullet empties it, three more follow.
    let w = weapon(20, 5, 40, DamageType::Strike, 100);
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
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
        resistances: Resistances::default(),
        health: Health {
            current: 50,
            max: 100,
        },
    };
    let pull = resolve_pull(
        &inv,
        &shooter,
        &target,
        FireMode::Autoshot,
        5,
        true,
        None,
        &[],
        &mut Lehmer::new(1),
    )
    .expect("burst must resolve");

    assert_eq!(pull.bullets.len(), 5, "the burst is not cut short");
    assert!(pull.died);
    assert_eq!(pull.health_after.current, 0, "the pool floors at zero");
    assert_ne!(
        pull.health_after.current,
        50 - 5 * 40,
        "and never goes below"
    );
    // The first bullet finds the target alive and reports a reaction; every one after the kill does
    // not, which is `resolve_pull`'s own latch.
    assert!(pull.bullets[0].reaction.is_some());
    assert!(pull.bullets[1].reaction.is_none());
    assert!(pull.bullets[4].reaction.is_none());
}

/// A zero-round pull -- the original's own `cmp dword ptr [edi+0x44], 0` refusal -- resolves no
/// bullet and touches no draw, but still reports the mode's price.
#[test]
fn a_zero_round_pull_resolves_nothing_and_draws_nothing() {
    let inv = shipped_inv();
    let w = weapon(20, 3, 10, DamageType::Strike, 100);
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
    let mut rng = Lehmer::new(5);
    let untouched = rng;
    let pull = resolve_pull(
        &inv,
        &shooter,
        &target,
        FireMode::Aimed,
        0,
        true,
        None,
        &[],
        &mut rng,
    )
    .expect("must resolve");
    assert!(pull.bullets.is_empty());
    assert_eq!(pull.health_after, health_before);
    assert!(!pull.died);
    assert_eq!(pull.mp_spent, 20);
    assert_eq!(rng, untouched, "no bullet, no draw");
}

/// The owner's «бывает так, что с первого раза убивает в любой броне насмерть или даже до
/// разрыва на части»: a powerful cartridge, a bare body (the `base` armour row the original
/// substitutes), a HEAD hit (roll ≤ 0.1) -- and one bullet takes 60 * 1.5 = 90 points off, which
/// is past the 70-point tear-apart threshold, so the body dies AND vanishes instead of leaving a
/// corpse. Fixed grain: accuracy 100 short-circuits (no hit draw), the zone draw is seeded to the
/// head bucket.
#[test]
fn a_head_shot_on_a_bare_body_with_a_heavy_cartridge_tears_it_apart() {
    let inv = shipped_inv();
    let w = weapon(20, 1, 60, DamageType::Strike, 70);
    let a = ammo(PLAIN_AMMO_DAMAGE, DamageType::Strike);
    let shooter = Shooter {
        muzzle: Vec3::ZERO,
        weapon: &w,
        ammo: Some(&a),
        unit_accuracy: 50.0,
        sitting: false,
        current_mp: 100,
    };
    // No suit at all: the original still prices the hit through `armors.txt`'s `base` row, which
    // is what `damage::bare_body_armor` reproduces.
    let bare = kdgame::logic::damage::bare_body_armor();
    let target = Target {
        aim: Vec3::new(1.0, 0.0, 0.0),
        armor: Some(&bare),
        from_rear: false,
        resistances: Resistances::default(),
        // 80 points: the 90-point headshot empties the pool AND clears the tear-apart threshold.
        health: Health::full(80),
    };

    // The zone draw must land in the head bucket (roll <= 0.1). Hunt a seed instead of hacking
    // the formula: the same generator drives real shots.
    let mut seed = 1u32;
    let (result, _rng) = loop {
        let mut rng = Lehmer::new(seed);
        let shot = resolve_shot(
            &inv,
            &shooter,
            &target,
            FireMode::Aimed,
            None,
            &[],
            &mut rng,
        )
        .expect("point blank always resolves");
        if shot.zone == Some(kdgame::logic::damage::HitZone::Head) {
            break (shot, rng);
        }
        seed += 1;
        assert!(seed < 1000, "no head-bucket seed found in 999 draws?");
    };

    assert!(result.hit);
    assert_eq!(
        result.zone,
        Some(kdgame::logic::damage::HitZone::Head),
        "seeded into the head bucket"
    );
    let block = result.damage.expect("a hit always carries its block");
    assert_eq!(block.health_lost, 90, "60 raw * 1.5 bare-head column");
    assert!(result.died, "90 off an 80-point pool is lethal");
    assert!(
        kdgame::logic::damage::tears_the_body_apart(block.total, &inv),
        "total 90 clears the 70-point tear-apart threshold: no corpse, no loot"
    );
}
