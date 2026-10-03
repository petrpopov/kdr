use super::*;
use crate::model::skel::{Bone, PositionKey, RotationKey, Skel, Track};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

// walking_speed

fn root_motion_clip(duration: f32, displacement: Vec3) -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track {
            rotation: vec![],
            position: vec![
                PositionKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                PositionKey {
                    time: duration,
                    x: displacement.x,
                    y: displacement.y,
                    z: displacement.z,
                },
            ],
        },
        bones: vec![Bone {
            name: "Bip01".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![PositionKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                }],
            },
        }],
    };
    Clip::from_skel(skel)
}

#[test]
fn walking_speed_matches_the_root_displacement_over_real_elapsed_time() {
    // duration=4.0 (clip's own time domain), displacement=(0,10,0), anispeed=2.0 -> real
    // elapsed seconds = 4.0 / 2.0 = 2.0, speed = 10.0 / 2.0 = 5.0.
    let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
    let speed = walking_speed(&clip, 2.0);
    assert!((speed - 5.0).abs() < 1.0e-5, "speed={speed}");
}

#[test]
fn walking_speed_scales_linearly_with_anispeed() {
    let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
    let slow = walking_speed(&clip, 1.0);
    let fast = walking_speed(&clip, 4.0);
    assert!((fast - slow * 4.0).abs() < 1.0e-4, "{slow} vs {fast}");
}

#[test]
fn walking_speed_is_zero_for_a_non_positive_anispeed_or_duration() {
    let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
    assert_eq!(walking_speed(&clip, 0.0), 0.0);
    assert_eq!(walking_speed(&clip, -1.0), 0.0);
    let zero_duration = root_motion_clip(0.0, Vec3::new(0.0, 10.0, 0.0));
    assert_eq!(walking_speed(&zero_duration, 2.0), 0.0);
}

// Spline

#[test]
fn control_points_are_midpoints_for_every_hex_but_the_last_which_is_exact() {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let centers = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(2.0, 0.0, 0.0),
    ];
    let spline = Spline::build(start, &centers);
    let points = spline.control_points();
    // start, mid(start,c0), mid(c0,c1), mid(c1,c2), exact c2 -- 5 entries for 3 hexes.
    assert_eq!(points.len(), 5);
    assert_eq!(points[0], start);
    assert_eq!(points[1], midpoint(start, centers[0]));
    assert_eq!(points[2], midpoint(centers[0], centers[1]));
    assert_eq!(points[3], midpoint(centers[1], centers[2]));
    assert_eq!(
        points[4], centers[2],
        "the last control point is EXACT, not a midpoint"
    );
    // Mutation coverage: a mutation that used the exact centre for every hex (not just the
    // last) would make points[1]/points[2]/points[3] equal centers[0]/[1]/[2] instead.
    assert_ne!(points[1], centers[0]);
    assert_ne!(points[2], centers[1]);
    assert_ne!(points[3], centers[2]);
}

#[test]
fn a_single_hex_path_has_exactly_three_control_points() {
    let start = Vec3::new(0.0, -1.0, 0.0);
    let centers = [Vec3::new(0.0, 0.0, 0.0)];
    let spline = Spline::build(start, &centers);
    assert_eq!(spline.control_points().len(), 3);
    assert_eq!(spline.control_points()[0], start);
    assert_eq!(spline.control_points()[2], centers[0]);
}

/// The test a naive "polyline through hex centres" implementation fails: on an L-shaped path,
/// the interior hex's own exact centre is never within a real margin of anything the spline
/// samples. A naive implementation would put a sample EXACTLY on top of it (the sharp corner a
/// polyline-through-centres necessarily has).
#[test]
fn the_spline_never_passes_through_an_interior_hexs_own_centre() {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let corner = Vec3::new(0.0, 0.0, 0.0);
    let centers = [corner, Vec3::new(0.0, 1.0, 0.0)];
    let spline = Spline::build(start, &centers);
    let mut closest = f32::MAX;
    let mut s = 0.0;
    while s <= spline.length() {
        closest = closest.min(spline.sample(s).distance(corner));
        s += 0.01;
    }
    assert!(
        closest > 0.1,
        "the spline came within {closest} of the interior hex's own centre -- expected a \
             corner-cut margin, not a polyline vertex sitting on top of it"
    );
}

#[test]
fn arc_length_is_monotonic_and_sample_reaches_both_ends_exactly() {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let centers = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(3.0, 1.0, 0.0),
    ];
    let spline = Spline::build(start, &centers);
    assert_eq!(spline.sample(0.0), start);
    assert_eq!(spline.sample(spline.length()), *centers.last().unwrap());

    let mut previous_distance_from_start = -1.0f32;
    let mut s = 0.0;
    while s <= spline.length() {
        let distance = spline.sample(s).distance(start);
        // Not strictly increasing point-to-point (a curve can fold back briefly on a sharp
        // corner) but the CUMULATIVE progress along the path (arc length itself) is what this
        // pins -- `s` increasing is definitionally monotonic by construction; this instead
        // checks the weaker, still-meaningful fact that later samples are never closer to the
        // very start than the immediately preceding one on this specific (outbound, never
        // doubling back near the origin) fixture.
        assert!(distance >= previous_distance_from_start - 1.0e-4);
        previous_distance_from_start = distance;
        s += 0.05;
    }
}

#[test]
fn sample_clamps_outside_the_zero_to_length_range() {
    let spline = Spline::build(Vec3::ZERO, &[Vec3::new(1.0, 0.0, 0.0)]);
    assert_eq!(spline.sample(-5.0), spline.sample(0.0));
    assert_eq!(
        spline.sample(spline.length() + 5.0),
        spline.sample(spline.length())
    );
}

// step_turn

/// Mutation coverage: comparing against a LITERAL (`24 deg` in radians), not
/// `TURN_RATE_RADIANS_PER_SEC * 0.1` -- computing the expected value from the very constant
/// under test would make this tautological (any mutation to the constant would shift both
/// sides together, always agreeing), exactly the trap `logic::idle`'s own tests already avoid
/// for the same reason (that module's `stay_to_lazy_roll_matches_...` test doc has the fuller
/// explanation). `240 deg/s * 0.1s = 24 deg`.
#[test]
fn step_turn_moves_at_exactly_the_measured_rate() {
    let (heading, reached) = step_turn(0.0, PI, 0.1, 1.0);
    assert!(!reached);
    let expected_24_degrees = 24.0_f32.to_radians();
    assert!((heading - expected_24_degrees).abs() < 1.0e-4, "{heading}");
}

/// Same literal-not-constant discipline as the test above: `240 deg/s * 0.1s * anispeed 2.0 =
/// 48 deg`.
#[test]
fn step_turn_scales_with_anispeed() {
    let (heading, _) = step_turn(0.0, PI, 0.1, 2.0);
    let expected_48_degrees = 48.0_f32.to_radians();
    assert!((heading - expected_48_degrees).abs() < 1.0e-4, "{heading}");
}

#[test]
fn step_turn_snaps_instantly_under_five_degrees() {
    let target = 0.04; // ~2.3 deg, well under the 5 deg snap threshold
    let (heading, reached) = step_turn(0.0, target, 0.001, 1.0);
    assert!(reached);
    assert_eq!(heading, normalize_angle(target));
}

#[test]
fn step_turn_does_not_snap_at_exactly_six_degrees() {
    let target = 6.0_f32.to_radians();
    let (_, reached) = step_turn(0.0, target, 0.001, 1.0);
    assert!(!reached, "6 degrees is outside the 5 degree snap threshold");
}

#[test]
fn step_turn_picks_the_shorter_arc_both_directions() {
    // Target ahead (positive direction): heading increases.
    let (ahead, _) = step_turn(0.0, FRAC_PI_2, 0.01, 1.0);
    assert!(ahead > 0.0 && ahead < FRAC_PI_2);
    // Target behind (negative direction, the short way): heading decreases (wrapping to near
    // TAU, i.e. just under a full turn, not increasing toward +pi/2 the long way).
    let (behind, _) = step_turn(0.0, -FRAC_PI_2, 0.01, 1.0);
    let expected_short_step = -TURN_RATE_RADIANS_PER_SEC * 0.01;
    assert!(
        (behind - normalize_angle(expected_short_step)).abs() < 1.0e-4,
        "expected the short way (negative direction), got {behind}"
    );
}

#[test]
fn step_turn_wraps_the_short_way_across_the_zero_boundary() {
    // current near 2*pi (just under a full turn), target near 0 -- the short way is FORWARD
    // (increasing, wrapping past TAU back to near 0), not backward across the whole circle.
    let current = TAU - 0.05;
    let target = 0.05;
    let (heading, _) = step_turn(current, target, 0.001, 1.0);
    // The step must move toward target the SHORT way: the new heading, measured as a signed
    // delta from `current`, must be positive and small (not a huge negative jump).
    let delta = signed_delta(current, heading);
    assert!(
        delta > 0.0,
        "expected a forward (short-way) step, got delta {delta}"
    );
    assert!(delta < 0.01, "step too large for one 0.001s tick: {delta}");
}

#[test]
fn step_turn_reached_reports_target_exactly_not_a_clamped_approach() {
    let (heading, reached) = step_turn(0.0, 0.03, 10.0, 1.0);
    assert!(reached);
    assert_eq!(heading, normalize_angle(0.03));
}

// MovingBody -- progression, budget, snapping

/// A 5-hex straight line, one world unit apart, starting one unit before hex 0 -- every
/// midpoint control point lands on a clean half-integer, and pre-aligning `facing` to the
/// spline's own first-segment heading skips the turning phase entirely, so these tests can
/// reason about walking progress in isolation.
fn straight_line_centers() -> (Vec3, [Vec3; 5]) {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let centers = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(2.0, 0.0, 0.0),
        Vec3::new(3.0, 0.0, 0.0),
        Vec3::new(4.0, 0.0, 0.0),
    ];
    (start, centers)
}

fn start_pre_aligned(
    start: Vec3,
    centers: &[Vec3],
    mp: i32,
    mp_per_hex: i32,
    speed: f32,
) -> MovingBody {
    start_pre_aligned_with_accounting(start, centers, mp, mp_per_hex, speed, true)
}

fn start_pre_aligned_with_accounting(
    start: Vec3,
    centers: &[Vec3],
    mp: i32,
    mp_per_hex: i32,
    speed: f32,
    mp_accounting_enabled: bool,
) -> MovingBody {
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    // Every centre lies along +X from `start`, so the first segment's own heading is `+X` --
    // which is a STORED facing of `pi/2`, not `0` (`crate::logic::facing`'s invariant: stored
    // is heading plus a quarter turn). Start already facing that, so these tests never enter
    // the turning phase.
    MovingBody::start(
        start,
        FRAC_PI_2,
        &path,
        center_of,
        mp,
        mp_per_hex,
        false, // not overloaded -- `overloaded_starts_no_walk_at_all` covers the other case
        mp_accounting_enabled,
        true, // the order carries a limiter -- `a_scripted_walk_*` covers the other case
        speed,
        1.0,
    )
    .expect("valid inputs")
}

/// Runs a body to a standstill (arrival, or the live balance running out) under a huge `dt`.
fn walk_to_a_stop(body: &mut MovingBody) {
    for _ in 0..100 {
        if body.is_arrived() {
            return;
        }
        body.advance(0.5);
    }
    panic!("the walk never finished");
}

#[test]
fn a_pre_aligned_body_starts_walking_immediately_not_turning() {
    let (start, centers) = straight_line_centers();
    let body = start_pre_aligned(start, &centers, 100, 4, 2.0);
    assert_eq!(body.progress(), Progress::Walking);
}

#[test]
fn advancing_by_dt_moves_speed_times_dt_of_arc_length_before_the_first_milestone() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 2.0);
    // First milestone (hex 0's own midpoint control point) sits 1.0 arc-length unit ahead
    // (start=-1, midpoint(start,c0)=-0.5, so 0.5 in) -- well past 0.1*2.0=0.2, so this tick
    // does not cross it.
    body.advance(0.1);
    let moved = body.position().distance(start);
    assert!((moved - 0.2).abs() < 1.0e-4, "moved={moved}");
    assert_eq!(body.hexes_traveled(), 0);
}

#[test]
fn nodes_are_crossed_in_order_and_snapped_to_the_exact_hex_centre() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 4.0);
    // Speed 4.0, dt 1.0 -> 4.0 arc-length units in one tick, comfortably covering the first
    // couple of milestones (module doc: "берётся максимум продвижения").
    body.advance(1.0);
    assert!(body.hexes_traveled() >= 1);
    // Whatever hex was most recently crossed this tick, the reported position for that first
    // crossing (well before this whole 4.0-unit tick completes past it) must have been exactly
    // that hex's own centre at the instant of crossing -- checked here by re-running with a
    // tick sized to land EXACTLY on the first milestone.
    let mut precise = start_pre_aligned(start, &centers, 100, 4, 4.0);
    // First milestone is at arc length 1.0 (start=-1 -> mid(start,c0)=-0.5 -> that's the
    // MILESTONE for hex 0? No: milestone for hex 0 is the control point *for* hex 0, i.e.
    // mid(c0, c1) is hex 1's own milestone. Hex 0's milestone is control point index 1,
    // mid(start, c0) = -0.5, arc length from start (-1.0) to -0.5 is 0.5.
    let first_milestone = 0.5;
    precise.advance(first_milestone / 4.0);
    assert_eq!(precise.hexes_traveled(), 1);
    assert_eq!(
        precise.position(),
        centers[0],
        "must snap to the EXACT centre, not the midpoint"
    );
}

#[test]
fn the_live_balance_runs_out_mid_route_and_the_body_stops_there_with_the_remainder_intact() {
    // mp=14, mp_per_hex=4: the body enters hex 1 (mp 10), hex 2 (mp 6), hex 3 (mp 2) and is then
    // refused by StepLimitDrv (`2 / 4 == 0`) -- 3 of the 5 hexes, with `14 mod 4 == 2` MP LEFT
    // OVER (`sub_5BBA40`'s own consequence (2): the remainder does not burn, it stays available
    // for a turn or a `use`).
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 14, 4, 100.0);
    assert_eq!(
        body.path().len(),
        5,
        "the route is built WHOLE -- the original never truncates it up front (sub_5BBA40)"
    );

    walk_to_a_stop(&mut body);
    assert_eq!(body.hexes_traveled(), 3);
    assert_eq!(
        body.position(),
        centers[2],
        "must stop on the 3rd hex, not the 5th"
    );
    assert_eq!(body.mp_spent(), 12);
    assert_eq!(
        body.mp_remaining(),
        2,
        "`MP mod price` must survive the walk, not be zeroed out by it"
    );
}

/// The `sub_5BBA40` order -- deduct for the hex just entered, THEN ask `StepLimitDrv` whether
/// another one is affordable. With a balance that is an exact multiple of the price, an
/// implementation that asked one step too early (or too late) lands on 2 or 4 hexes; only the
/// original's own order gives exactly `mp / price`.
#[test]
fn a_balance_that_is_an_exact_multiple_of_the_price_buys_exactly_that_many_hexes() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 12, 4, 100.0);
    walk_to_a_stop(&mut body);
    assert_eq!(body.hexes_traveled(), 3, "12 / 4 == 3, not 2 and not 4");
    assert_eq!(body.position(), centers[2]);
    assert_eq!(body.mp_remaining(), 0);
}

/// `sub_518DF0`'s combat gate, carried through the mover: out of combat NOTHING is deducted, so
/// `StepLimitDrv`'s `MP / price` never falls to zero and the WHOLE route is walked.
#[test]
fn out_of_combat_the_whole_route_is_walked_and_not_one_point_is_spent() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned_with_accounting(start, &centers, 14, 4, 100.0, false);
    walk_to_a_stop(&mut body);
    assert_eq!(
        body.hexes_traveled(),
        5,
        "out of combat the affordability question is never asked at all"
    );
    assert_eq!(body.position(), centers[4]);
    assert_eq!(body.mp_remaining(), 14, "the balance must be untouched");
}

/// [`MovingBody::affordable_hexes`]'s out-of-combat branch, which a review read as unreachable
/// by value. It is not: out of combat the mover walks the whole route however small the
/// balance, so the number a caller REPORTS has to be the whole remainder -- `hex_budget` alone
/// would under-report it. `14` MP at `4` MP/hex divides to `3`, and this body walks all `5`.
#[test]
fn affordable_hexes_is_the_whole_route_out_of_combat_however_small_the_balance() {
    let (start, centers) = straight_line_centers();
    let mut out_of_combat = start_pre_aligned_with_accounting(start, &centers, 14, 4, 100.0, false);
    assert_eq!(
        movepoints::hex_budget(14, 4, false),
        3,
        "the arithmetic this branch deliberately does NOT report out of combat"
    );
    assert_eq!(out_of_combat.affordable_hexes(), 5);
    // ...and the walk it predicts is the walk that actually happens.
    walk_to_a_stop(&mut out_of_combat);
    assert_eq!(out_of_combat.hexes_traveled(), 5);
    assert_eq!(
        out_of_combat.affordable_hexes(),
        0,
        "nothing left of the route"
    );

    // The same body IN combat is the case `hex_budget` answers, and the two must differ here
    // or this test would pass on a mover that ignored the mode entirely.
    let in_combat = start_pre_aligned(start, &centers, 14, 4, 100.0);
    assert_eq!(in_combat.affordable_hexes(), 3);
}

/// Every hex of a route is billed at the ONE price the mover was constructed with (`sub_5AD870`
/// writes `mp_per_hex` into `UpdateMPDrv+12` once, when the Drv chain is built).
///
/// **This test cannot prove the SNAPSHOT half on its own**, and does not pretend to: nothing at
/// this level is able to write `mp_per_hex` after construction, so asserting it still reads `4`
/// afterwards would only be comparing a constant to itself. The real test for that lives in
/// `tests/logic_movement.rs`
/// (`a_gait_change_halfway_through_a_walk_does_not_reprice_the_route_under_way`), where
/// `GameScene::set_gait` -- live since M5.8 -- genuinely reprices the body mid-route.
#[test]
fn every_hex_of_a_route_is_billed_at_the_price_the_mover_was_built_with() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 100.0);
    assert_eq!(body.mp_per_hex(), 4);
    walk_to_a_stop(&mut body);
    assert_eq!(body.hexes_traveled(), 5);
    assert_eq!(
        body.mp_remaining(),
        100 - 5 * 4,
        "every one of the 5 hexes was billed at the SAME price"
    );
}

#[test]
fn mp_spent_is_proportional_to_hexes_traveled_not_a_flat_one_time_charge() {
    // Mutation coverage for "MP charged once instead of per hex": if `mp_spent` degenerated to
    // a flat `mp_per_hex` regardless of `hexes_traveled`, this would see 4, not 8, after 2
    // hexes.
    let (start, centers) = straight_line_centers();
    // A slow speed and small dt so each tick crosses at most one ~1-unit-spaced milestone --
    // otherwise a single large tick could jump straight past 2 hexes to more.
    let mut body = start_pre_aligned(start, &centers, 100, 4, 4.0);
    for _ in 0..1000 {
        if body.hexes_traveled() >= 2 {
            break;
        }
        body.advance(0.01);
    }
    assert_eq!(body.hexes_traveled(), 2);
    assert_eq!(body.mp_spent(), 8);
}

/// `sub_5BB8B0`'s first-step gate: `head->slot2` is asked BEFORE anything is deducted, and a
/// `0` answer re-attaches the body to the hex it is standing on -- so a body that cannot afford
/// one hex walks ZERO hexes, never one "free" one. The gate has no combat term of its own
/// (`sub_581A90`/`sub_5C03E0` never call `sub_5C3800`), so it applies in both modes.
#[test]
fn a_balance_that_cannot_pay_for_a_single_hex_starts_no_walk_at_all() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 0, 4, false, true, true, 2.0, 1.0)
            .is_none(),
        "no MP at all"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 2, 4, false, true, true, 2.0, 1.0)
            .is_none(),
        "2 MP does not buy a 4 MP hex"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 2, 4, false, false, true, 2.0, 1.0)
            .is_none(),
        "and the gate has no combat term: sub_581A90 refuses out of combat just the same"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 4, 4, false, true, true, 2.0, 1.0)
            .is_some(),
        "exactly one hex's worth is enough to set off"
    );
}

/// The other half of `sub_581A90`: `carried_weight > max_weight` makes the budget `0` before MP
/// is even divided, so the same first-step gate refuses an overloaded body outright -- with a
/// balance that would otherwise buy the whole route many times over.
#[test]
fn an_overloaded_body_starts_no_walk_at_all_however_much_mp_it_holds() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, true, true, 2.0, 1.0)
            .is_none(),
        "1000 MP at 4 MP/hex, but overloaded"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, false, true, 2.0, 1.0)
            .is_none(),
        "and out of combat too -- sub_581A90 has no combat gate"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, false, true, true, 2.0, 1.0)
            .is_some(),
        "the SAME body, not overloaded, walks"
    );
}

/// **Task D1: an order with no movement-point limiter in its chain is refused by nobody.**
///
/// `PoL::MovePersonAct::start` (`0x633810`) hands `sub_5AD870` the word `0x80020`, which carries
/// neither `StepLimitDrv` (`0x8`) nor `MPLimitDrv` (`0x4`) nor `UpdateMPDrv` (`0x1`) — see
/// [`crate::logic::activity::DRV_MOVE_POINT_LIMITERS`] for the `test bl, N` behind each. So a
/// cutscene walks a body with no points left, an overloaded body, and a whole route none of them
/// could pay for, taking nothing off the balance on the way.
///
/// Both refusal cases of the two tests above are re-run here with the limiter off, which is the
/// only difference between them.
#[test]
fn a_scripted_walk_carries_no_limiter_and_is_refused_by_nothing() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 0, 4, false, false, false, 2.0, 1.0)
            .is_some(),
        "0 MP: the first-step gate is StepLimitDrv, and the script's word has none"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, false, false, 2.0, 1.0)
            .is_some(),
        "overloaded: the same gate, the same absent decorator"
    );

    // ...and the WHOLE route is walked, with the balance untouched, on a route the body could
    // never afford: 4 MP at 4 MP/hex buys exactly one hex under the player's own word.
    let mut body = MovingBody::start(
        start, 0.0, &path, center_of, 4, 4, false, false, false, 2.0, 1.0,
    )
    .expect("a scripted walk starts");
    for _ in 0..2000 {
        if body.is_arrived() {
            break;
        }
        body.advance(0.05);
    }
    assert!(body.is_arrived(), "the scripted walk must reach its end");
    assert_eq!(
        body.hexes_traveled() as usize,
        path.len(),
        "no limiter means no stopping short"
    );
    assert_eq!(
        body.mp_remaining(),
        4,
        "and no UpdateMPDrv means nothing was ever taken off"
    );
}

#[test]
fn an_empty_path_starts_no_walk_at_all() {
    let center_of = |_hex: usize| [0.0; 3];
    assert!(MovingBody::start(
        Vec3::ZERO,
        0.0,
        &[],
        center_of,
        50,
        4,
        false,
        true,
        true,
        2.0,
        1.0
    )
    .is_none());
}

#[test]
fn a_body_not_already_facing_the_first_step_turns_before_walking() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    // A stored facing of `0` looks along `-Y` (`crate::logic::facing`), 90 deg away from the
    // `+X` direction the path actually goes -- so this body must turn before it walks.
    let mut body = MovingBody::start(
        start, 0.0, &path, center_of, 100, 4, false, true, true, 2.0, 1.0,
    )
    .expect("valid inputs");
    assert_eq!(body.progress(), Progress::Turning);
    assert_eq!(
        body.position(),
        start,
        "must not move at all while still turning"
    );
    // Advance long enough (many ticks) to finish the turn, then confirm it actually switches
    // to walking and starts moving.
    for _ in 0..1000 {
        if body.progress() == Progress::Walking {
            break;
        }
        body.advance(0.01);
    }
    assert_eq!(body.progress(), Progress::Walking);
    body.advance(0.1);
    assert!(body.position().distance(start) > 0.0);
}

// The facing convention (`crate::logic::facing`) as this module actually stores it

/// A body physically walking along `+X` must store `pi/2`, and [`facing::forward`] of what it
/// stores must point back along `+X` -- i.e. the angle this module hands to
/// `skin_pass`/`vision` is `sub_44F260`'s `atan2(dx, -dy)`, not a bare `atan2(dy, dx)`.
/// **This is the walking-sideways defect's own regression test**
/// (`docs/bugs/2026-08-04-walking-sideways.md`): before the fix this stored `0`, and the body
/// was drawn with `RotZ(0)` -- a quarter turn away from where its feet were going.
#[test]
fn a_walking_body_stores_its_heading_plus_a_quarter_turn() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 2.0);
    // Past `s == 0`, so the facing really comes from the spline tangent (`facing_from_spline`)
    // rather than being the pre-aligned starting value handed back unchanged.
    body.advance(0.3);
    assert_eq!(
        body.progress(),
        Progress::Walking,
        "sanity: actually moving"
    );
    assert!(
        signed_delta(body.facing(), FRAC_PI_2).abs() < 1.0e-4,
        "walking +X must store pi/2, got {}",
        body.facing()
    );
    let forward = facing::forward(body.facing());
    assert!(
        (forward - glam::Vec2::new(1.0, 0.0)).length() < 1.0e-4,
        "the stored facing must look back along the direction of travel, got {forward:?}"
    );
}

/// The same convention on the OTHER side of the module: the turn-before-walking target
/// [`MovingBody::start`] computes is in stored units too, so a body that starts out looking
/// `-Y` (stored `0`) and is sent along `+X` turns through exactly a quarter turn, not a half
/// one and not none at all.
#[test]
fn the_turn_target_is_in_stored_units_too() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    let mut body = MovingBody::start(
        start, 0.0, &path, center_of, 100, 4, false, true, true, 2.0, 1.0,
    )
    .expect("valid inputs");
    assert_eq!(body.progress(), Progress::Turning);
    for _ in 0..1000 {
        if body.progress() != Progress::Turning {
            break;
        }
        body.advance(0.01);
    }
    assert!(
        signed_delta(body.facing(), FRAC_PI_2).abs() < 1.0e-4,
        "after turning toward a +X route the stored facing must be pi/2, got {}",
        body.facing()
    );
}

// action_for

#[test]
fn action_for_matches_the_measured_table() {
    assert_eq!(action_for(Progress::Turning, Gait::Walk), Action::Turn);
    assert_eq!(action_for(Progress::Turning, Gait::Run), Action::Turn);
    assert_eq!(action_for(Progress::Walking, Gait::Walk), Action::Walk);
    assert_eq!(action_for(Progress::Walking, Gait::Run), Action::Run);
    assert_eq!(action_for(Progress::Arrived, Gait::Walk), Action::Stay);
    assert_eq!(action_for(Progress::Arrived, Gait::Run), Action::Stay);
}

// walking_clip_pool -- real `species/*.txt` data, same "skip when the corpus is not mounted"
// convention `level/scene.rs`'s own real-corpus tests use (that module's `game_dir`/`real_level`
// helpers), rather than hand-building a 4-block/15-row synthetic fixture just to exercise a
// lookup `crate::model::species::Species::clips` itself already tests exhaustively.

fn load_dwarf_species() -> Option<Species> {
    let base = crate::test_support::paths::game_dir();
    let bytes = crate::shell::Assets::new(base).read_bytes("scripts/species/dwarf.txt")?;
    Some(Species::parse("dwarf", &bytes).expect("dwarf.txt must parse"))
}

/// `walking_clip_pool` is nothing but [`action_for`] plus [`Species::clips`] -- this pins that
/// composition against `dwarf.txt`'s own real `Simple Stand:` rows (measured directly: `Walk` =
/// `dwarf_f_st_walk`, `Turn` = `dwarf_f_st_turn`, `Stay` = the `dwarf_f_st_stay_*` pool),
/// exactly the three [`Progress`] states a moving body's rig cycles through.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn walking_clip_pool_reads_walk_turn_and_stay_off_the_real_simple_stand_block() {
    let Some(species) = load_dwarf_species() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let class = WeaponClass::Freehands;
    let stance = Stance::SimpleStand;

    let walking = walking_clip_pool(&species, stance, class, Progress::Walking, Gait::Walk);
    assert_eq!(
        walking,
        species.clips(stance, class, Action::Walk),
        "Progress::Walking + Gait::Walk must read the Walk row"
    );
    assert_eq!(walking, ["dwarf_f_st_walk"]);

    let turning = walking_clip_pool(&species, stance, class, Progress::Turning, Gait::Walk);
    assert_eq!(
        turning,
        species.clips(stance, class, Action::Turn),
        "Progress::Turning must read the Turn row regardless of gait"
    );
    assert_eq!(turning, ["dwarf_f_st_turn"]);

    let arrived = walking_clip_pool(&species, stance, class, Progress::Arrived, Gait::Walk);
    assert_eq!(
        arrived,
        species.clips(stance, class, Action::Stay),
        "Progress::Arrived must read the Stay row"
    );
    assert!(!arrived.is_empty());
}

/// The shipped `Sit:` block's own crawl-only quirk (this function's own doc): `Run` and `Walk`
/// must resolve to the SAME clip list once `stance` is [`Stance::Sit`] -- there is no separate
/// "crouched run" clip in the data, only `dwarf_f_sit_walk` played either way. Also the mutation
/// guard for "read `Stance::SimpleStand` no matter what `stance` argument was passed": the Sit
/// pool must differ from the SimpleStand one measured above.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn walking_clip_pool_crouched_run_equals_crouched_walk_on_real_data() {
    let Some(species) = load_dwarf_species() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let class = WeaponClass::Freehands;

    let sit_walk = walking_clip_pool(&species, Stance::Sit, class, Progress::Walking, Gait::Walk);
    let sit_run = walking_clip_pool(&species, Stance::Sit, class, Progress::Walking, Gait::Run);
    assert_eq!(
        sit_walk, sit_run,
        "Sit's own Run cell must equal its Walk cell on the shipped data"
    );
    assert_eq!(sit_walk, ["dwarf_f_sit_walk"]);

    let stand_walk = walking_clip_pool(
        &species,
        Stance::SimpleStand,
        class,
        Progress::Walking,
        Gait::Walk,
    );
    assert_ne!(
        sit_walk, stand_walk,
        "a mutation that ignored `stance` and always read Simple Stand would make this pass \
             by accident"
    );
}
