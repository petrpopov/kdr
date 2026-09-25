use glam::{Vec3, Vec4};
use kdgame::core::config::SystemConfig;
use kdgame::level::camera::{engine_matrix3_to_glam, Camera, CameraInput, CameraPose};
use kdgame::logic::camera_focus;
use vis::algebra::Matrix3;
use vis_mesh::geometry::Obb3;

const EPSILON: f32 = 1e-5;

fn assert_vec3_close(actual: Vec3, expected: Vec3) {
    assert!(
        actual.abs_diff_eq(expected, EPSILON),
        "expected {expected:?}, got {actual:?}"
    );
}

fn bounds() -> Obb3 {
    Obb3::aabb([10.0, -5.0, 2.0], [3.0, 4.0, 5.0])
}

/// The direction `GameScene::focus_direction_for` would hand `Camera::focus_on` on a level with
/// nothing to block the view -- `sub_4939E0`'s search with every candidate unobstructed. Spelled out
/// here rather than hidden in `Camera`, because the search deliberately does not live in the camera.
fn focus_direction(camera: &Camera, target: Vec3) -> Vec3 {
    camera_focus::choose_focus_direction(camera.position(), target, |_| None)
}

#[test]
fn bounds_framed_initial_camera_puts_center_and_every_corner_in_the_viewport() {
    let bounds = bounds();
    let camera = Camera::from_bounds(&bounds);
    let view_projection = camera.view_projection_matrix(16.0 / 9.0);

    for point in bounds.corners().into_iter().chain([bounds.center]) {
        let clip = view_projection * Vec3::from_array(point).extend(1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(
            (-1.0..=1.0).contains(&ndc.x)
                && (-1.0..=1.0).contains(&ndc.y)
                && (0.0..=1.0).contains(&ndc.z),
            "point {point:?} maps outside the viewport: clip={clip:?}, ndc={ndc:?}"
        );
    }
}

#[test]
fn initial_camera_is_elevated_and_obliquely_aimed_at_the_bounds_center() {
    let bounds = bounds();
    let camera = Camera::from_bounds(&bounds);
    let center = Vec3::from_array(bounds.center);
    let target_direction = (center - camera.position()).normalize();

    assert!(
        camera.position().z > center.z,
        "camera must start above the level"
    );
    assert!(
        camera.forward().dot(target_direction) > 0.999,
        "initial forward vector must aim at bounds center"
    );
    assert!(
        camera.forward().z < 0.0,
        "initial view must be pitched downward"
    );
}

#[test]
fn explicit_pose_camera_keeps_a_test_view_independent_of_startup_framing() {
    let pose = CameraPose {
        position: Vec3::new(0.0, 0.0, 0.0),
        yaw_radians: 0.0,
        pitch_radians: 0.0,
    };
    let mut camera = Camera::from_pose(&bounds(), pose);

    assert_eq!(camera.pose(), pose);
    assert_vec3_close(camera.forward(), Vec3::Y);
    camera.look(0.5, -0.2);
    camera.reset();
    assert_eq!(camera.pose(), pose);
}

/// The vertical field is the original's 60° (`[esi+0x38] = 0x3F860A92 = pi/3`) on any frame at
/// least as wide as 4:3, and widening the frame only ever shows MORE at the sides.
#[test]
fn projection_has_a_stable_60_degree_vertical_fov_and_zero_to_one_depth() {
    let camera = Camera::from_bounds(&bounds());
    let four_three = camera.projection_matrix(Camera::ORIGINAL_ASPECT_RATIO);
    let wide = camera.projection_matrix(16.0 / 9.0);
    let vertical_fov = 2.0 * (1.0 / wide.y_axis.y).atan();
    let near_clip = wide * Vec4::new(0.0, 0.0, -camera.near_plane(), 1.0);
    let far_clip = wide * Vec4::new(0.0, 0.0, -camera.far_plane(), 1.0);

    assert!((vertical_fov - 60.0_f32.to_radians()).abs() < EPSILON);
    assert!((wide.y_axis.y - four_three.y_axis.y).abs() < EPSILON);
    assert!(
        wide.x_axis.x < four_three.x_axis.x,
        "a wider frame must show more at the sides, not squash what a 4:3 one showed"
    );
    assert!((near_clip.z / near_clip.w).abs() < EPSILON);
    assert!((far_clip.z / far_clip.w - 1.0).abs() < EPSILON);
}

/// ⭐ The 4:3 floor. The original hardwires its horizontal scale to `cot(fov/2) * 0.75`
/// (`0x4B107D mov dword ptr [esi + 0x3c], 0x3f400000`), i.e. it always shows a 4:3 field. This port
/// derives the field from the frame so widescreen works at all -- but on a frame NARROWER than 4:3
/// that derivation would start cropping the sides the original showed, so below 4:3 the horizontal
/// field is held and the vertical one opens instead.
#[test]
fn a_frame_narrower_than_four_three_keeps_the_originals_horizontal_field() {
    let camera = Camera::from_bounds(&bounds());
    let four_three = camera.projection_matrix(Camera::ORIGINAL_ASPECT_RATIO);

    for aspect in [1.0_f32, 3.0 / 4.0, 9.0 / 16.0] {
        let narrow = camera.projection_matrix(aspect);
        assert!(
            (narrow.x_axis.x - four_three.x_axis.x).abs() < EPSILON,
            "aspect {aspect} changed the horizontal field: {} vs {}",
            narrow.x_axis.x,
            four_three.x_axis.x
        );
        assert!(
            narrow.y_axis.y < four_three.y_axis.y,
            "aspect {aspect} should have opened the vertical field, not kept it"
        );
    }

    // And the horizontal field it holds is the original's own: 2*atan(tan(30°) * 4/3) = 75.2°.
    let horizontal_fov = 2.0 * (1.0 / four_three.x_axis.x).atan();
    assert!(
        (horizontal_fov.to_degrees() - 75.178_24).abs() < 1e-3,
        "held {}° instead of the original's 75.18°",
        horizontal_fov.to_degrees()
    );
}

#[test]
fn wasd_and_qe_movement_scale_with_delta_time_and_speed() {
    let mut camera = Camera::from_bounds(&Obb3::aabb([0.0; 3], [1.0; 3]));
    camera.set_speed(8.0);
    let start = camera.position();

    camera.update(
        CameraInput {
            forward: true,
            right: true,
            up: true,
            ..CameraInput::default()
        },
        0.5,
    );

    let expected = start + Vec3::new(1.0, 1.0, 1.0).normalize() * 4.0;
    assert_vec3_close(camera.position(), expected);
}

#[test]
fn pitch_is_strictly_clamped_inside_vertical_ninety_degrees() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.look(0.0, 100.0);
    assert!(camera.pitch_radians() < core::f32::consts::FRAC_PI_2);
    camera.look(0.0, -200.0);
    assert!(camera.pitch_radians() > -core::f32::consts::FRAC_PI_2);
}

#[test]
fn wheel_adjusts_speed_logarithmically_and_obeys_explicit_limits() {
    let mut camera = Camera::from_bounds(&bounds());
    let initial = camera.speed();

    camera.adjust_speed_from_wheel(1.0);
    assert!((camera.speed() - initial * 2.0).abs() < EPSILON);
    camera.adjust_speed_from_wheel(10_000.0);
    assert_eq!(camera.speed(), Camera::MAX_SPEED);
    camera.adjust_speed_from_wheel(-20_000.0);
    assert_eq!(camera.speed(), Camera::MIN_SPEED);
}

/// ⭐ M8 (camera block): `sub_4C63D0`'s corridor, read out of the PE — `[0x684A08] = 7.0` and
/// `[0x68A790] = 40.0`. Zooming past either end must SATURATE, never overshoot, and the eye must
/// never travel farther than the corridor is wide.
#[test]
fn zoom_saturates_at_the_originals_seven_and_forty() {
    let mut camera = Camera::from_bounds(&bounds());
    let start = camera.position();
    let start_distance = camera.orbit_distance();

    camera.zoom(1_000.0);
    assert_eq!(camera.orbit_distance(), Camera::MIN_ORBIT_DISTANCE);
    camera.zoom(1_000.0);
    assert_eq!(camera.orbit_distance(), Camera::MIN_ORBIT_DISTANCE);
    let closest = camera.position();
    assert!(
        (closest.distance(start) - (start_distance - Camera::MIN_ORBIT_DISTANCE)).abs() < 1e-3,
        "the eye travelled {} closing a {start_distance}-unit gap to 7",
        closest.distance(start)
    );

    camera.zoom(-1_000.0);
    assert_eq!(camera.orbit_distance(), Camera::MAX_ORBIT_DISTANCE);
    // Saturation is a clamp on the DISTANCE, so the eye's total travel is exactly the corridor's
    // width -- a second `zoom` past the end must add nothing at all.
    assert!(
        (camera.position().distance(closest)
            - (Camera::MAX_ORBIT_DISTANCE - Camera::MIN_ORBIT_DISTANCE))
            .abs()
            < 1e-3,
        "the eye travelled {} for a 33-unit corridor",
        camera.position().distance(closest)
    );
    assert_eq!(Camera::MIN_ORBIT_DISTANCE, 7.0);
    assert_eq!(Camera::MAX_ORBIT_DISTANCE, 40.0);
}

/// The zoom moves the eye ALONG the view ray and changes nothing else: `sub_4C63D0` recomputes
/// `eye = pivot − dir*dist` with `dir` untouched, so the pivot and the heading must both survive.
#[test]
fn zoom_moves_the_eye_along_the_view_ray_and_keeps_the_pivot() {
    let mut camera = Camera::from_bounds(&bounds());
    let pose = camera.pose();
    let pivot = camera.pivot();
    let forward = camera.forward();
    let before = camera.orbit_distance();

    camera.zoom(5.0);

    assert_eq!(camera.pose().yaw_radians, pose.yaw_radians);
    assert_eq!(camera.pose().pitch_radians, pose.pitch_radians);
    assert!(
        camera.pivot().distance(pivot) < 1e-3,
        "pivot must not drift"
    );
    assert_vec3_close(camera.position(), pose.position + forward * 5.0);
    assert!((camera.orbit_distance() - (before - 5.0)).abs() < EPSILON);
}

/// The wheel is the zoom (`sub_402CF0`'s `dword_70DA50` path), and a positive notch zooms IN.
#[test]
fn wheel_notches_zoom_in_by_the_documented_step() {
    let mut camera = Camera::from_bounds(&bounds());
    let before = camera.orbit_distance();

    camera.zoom_from_wheel(1.0);

    assert!((before - camera.orbit_distance() - Camera::ZOOM_PER_WHEEL_NOTCH).abs() < EPSILON);
}

/// ⭐ The 2026-08-11 live-run defect itself: focusing must leave the soldier ELEVEN units away
/// (`sub_494300`'s `point − dir*11.0`) and centred in the view -- not 2.2 units away with `yaw`
/// reset, which is what the old `Camera::from_bounds`-around-one-point did.
#[test]
fn focus_puts_the_target_eleven_units_ahead_and_dead_centre() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.look(1.1, 0.0);
    let target = Vec3::new(-17.0, 42.0, 3.5);
    let direction = focus_direction(&camera, target);

    camera.focus_on_now(target, direction);

    assert!((camera.position().distance(target) - 11.0).abs() < 1e-4);
    assert!(
        camera
            .forward()
            .dot((target - camera.position()).normalize())
            > 0.9999,
        "the target must sit dead centre"
    );
    assert!((camera.orbit_distance() - Camera::FOCUS_DISTANCE).abs() < EPSILON);
    assert!(
        (Camera::MIN_ORBIT_DISTANCE..=Camera::MAX_ORBIT_DISTANCE)
            .contains(&camera.position().distance(target)),
        "the focus distance must sit inside the zoom corridor"
    );
}

/// ⭐ Live-run defect A3 «это какой-то тупой зум, он угол не изменил»: a focus lands at EXACTLY 45°
/// of downward tilt, whatever the camera was doing beforehand. `sub_4939E0` builds its candidate ray
/// from the single PE constant at `0x689A30` = `(double)(float)(pi/4)`, so the tilt is not a
/// carried-over value and not a clamp -- it is that number.
#[test]
fn every_focus_lands_at_exactly_forty_five_degrees_down() {
    let mut camera = Camera::from_bounds(&bounds());

    for look_pitch in [1.0_f32, -3.0, 0.0, 0.4] {
        camera.look(0.0, look_pitch);
        let direction = focus_direction(&camera, Vec3::ZERO);
        camera.focus_on_now(Vec3::ZERO, direction);
        assert!(
            (-camera.pitch_radians().to_degrees() - 45.0).abs() < 1e-3,
            "after look({look_pitch}) the focus tilted {}°, not 45°",
            -camera.pitch_radians().to_degrees()
        );
        assert!((camera.pitch_radians() - Camera::FOCUS_PITCH_RADIANS).abs() < EPSILON);
    }
}

/// And 45° is inside `sub_4C5E40`'s orbit corridor, so the focus never fights the clamp: 35°
/// (`[0x6F3B34] = 0.6108652`) to 89.9° (`[0x6F3B38] = 1.5690510`) of downward tilt.
#[test]
fn the_focus_tilt_sits_inside_the_orbit_corridor() {
    let mut camera = Camera::from_bounds(&bounds());
    // Measured off a focused camera rather than compared between two constants, so this stays a
    // real assertion about behaviour instead of a compile-time tautology.
    camera.look(0.0, 1.2);
    let direction = focus_direction(&camera, Vec3::ZERO);
    camera.focus_on_now(Vec3::ZERO, direction);
    assert!(
        (Camera::MIN_ORBIT_PITCH_RADIANS..=Camera::MAX_ORBIT_PITCH_RADIANS)
            .contains(&camera.pitch_radians()),
        "a focus tilted to {} rad, outside the orbit corridor",
        camera.pitch_radians()
    );

    camera.look(0.0, 1.0); // well above the horizon
    camera.clamp_pitch_to_orbit_corridor();
    assert!((-camera.pitch_radians().to_degrees() - 35.0).abs() < 1e-3);

    camera.look(0.0, -3.0); // straight down and beyond
    camera.clamp_pitch_to_orbit_corridor();
    assert!((-camera.pitch_radians().to_degrees() - 89.9).abs() < 0.05);

    // ...and the free-look debug mode is NOT clamped: it is a mode the original has no equivalent
    // of, so the original's limits do not apply to it.
    camera.look(0.0, 1.5);
    assert!(camera.pitch_radians() > Camera::MAX_ORBIT_PITCH_RADIANS);
}

#[test]
fn zoom_and_focus_reject_nonfinite_input_without_moving() {
    let mut camera = Camera::from_bounds(&bounds());
    let before = camera.pose();

    camera.zoom(f32::NAN);
    camera.zoom_from_wheel(f32::INFINITY);
    camera.focus_on_now(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::Y);
    camera.focus_on_now(Vec3::ZERO, Vec3::new(f32::NAN, 0.0, 0.0));
    camera.focus_on_now(Vec3::ZERO, Vec3::ZERO);

    assert_eq!(camera.pose(), before);
    assert!(camera.orbit_distance().is_finite());
}

#[test]
fn reset_restores_the_zoom_along_with_the_pose() {
    let mut camera = Camera::from_bounds(&bounds());
    let distance = camera.orbit_distance();

    camera.zoom(9.0);
    camera.reset();

    assert_eq!(camera.orbit_distance(), distance);
}

#[test]
fn reset_restores_the_exact_initial_pose() {
    let mut camera = Camera::from_bounds(&bounds());
    let initial = camera.pose();
    camera.look(0.4, -0.3);
    camera.update(
        CameraInput {
            forward: true,
            ..CameraInput::default()
        },
        1.0,
    );

    camera.reset();
    assert_eq!(camera.pose(), initial);
}

#[test]
fn grounded_engine_axes_are_z_up_y_forward_and_right_handed() {
    let mut camera = Camera::from_bounds(&Obb3::aabb([0.0; 3], [1.0; 3]));
    camera.look(0.0, -camera.pitch_radians());

    assert_vec3_close(Camera::WORLD_UP, Vec3::Z);
    assert_vec3_close(camera.forward(), Vec3::Y);
    assert_vec3_close(camera.right(), Vec3::X);
    assert_vec3_close(Vec3::X.cross(Vec3::Y), Vec3::Z);
}

#[test]
fn engine_row_vector_matrix_is_numerically_transposed_for_glam() {
    let engine = Matrix3([
        1.0, 0.0, 0.0, 0.0, // row 0
        0.0, 1.0, 0.0, 0.0, // row 1
        0.0, 0.0, 1.0, 0.0, // row 2
        10.0, 20.0, 30.0, 1.0, // row 3: engine translation
    ]);

    let glam = engine_matrix3_to_glam(engine);
    assert_eq!(
        glam * Vec4::new(1.0, 2.0, 3.0, 1.0),
        Vec4::new(11.0, 22.0, 33.0, 1.0)
    );
}

#[test]
fn nonfinite_inputs_and_tiny_aspect_fall_back_to_finite_camera_state() {
    let mut camera = Camera::from_bounds(&Obb3::aabb(
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        [f32::NAN, 0.0, f32::INFINITY],
    ));
    let start = camera.position();

    camera.update(CameraInput::default(), f32::NAN);
    camera.adjust_speed_from_wheel(f32::NAN);

    let tiny_aspect = camera.projection_matrix(1.0e-40);
    let minimum_aspect = camera.projection_matrix(Camera::MIN_ASPECT_RATIO);

    assert!(camera.position().is_finite());
    for invalid_aspect in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            camera.projection_matrix(invalid_aspect).is_finite(),
            "aspect {invalid_aspect:?} must produce a finite projection"
        );
    }
    assert!(tiny_aspect.is_finite());
    assert_eq!(tiny_aspect, minimum_aspect);
    assert_eq!(camera.position(), start);
}

// ---------------------------------------------------------------------------------------------
// ⭐ M8 camera block, second pass: the flight (A2), the level clamp (A4) and the orbit pivot (A5).
// ---------------------------------------------------------------------------------------------

/// A2 «слишком быстро -- в ориге это плавно». A focus with a duration must NOT arrive on the frame
/// it was ordered: it flies.
///
/// ⭐ And it flies for `0.2 + 0.1` seconds, not `0.2`. The `seconds` argument is the destination
/// KEYFRAME's time on the original's track, whose clock starts at `-0.1`
/// (`0x4C6A29 mov dword ptr [edi+0x104], 0xbdcccccd`) with the departure pose keyed there too -- so
/// the trip is a third longer than its nominal duration. This is the 2026-08-12 live-run complaint
/// «скорость зума (Space) всё ещё слишком высока», and the port was flying 50% too fast.
#[test]
fn a_focus_with_a_duration_flies_instead_of_teleporting() {
    let mut camera = Camera::from_bounds(&bounds());
    let start = camera.position();
    let target = Vec3::new(-17.0, 42.0, 3.5);
    let direction = focus_direction(&camera, target);

    camera.focus_on(target, direction, Camera::LOOK_AT_SECONDS);
    assert!(camera.is_flying());
    assert_eq!(
        camera.position(),
        start,
        "the focus must not have arrived yet"
    );

    let trip = Camera::LOOK_AT_SECONDS + Camera::FLIGHT_START_KEY_SECONDS;
    assert!(
        (trip - 0.3).abs() < 1e-6,
        "a LookAt trip is 0.3 s, not {trip}"
    );

    camera.advance_flight(trip * 0.5);
    let midway = camera.position();
    assert!(camera.is_flying(), "half a flight is still a flight");
    assert!(
        midway.distance(start) > 0.01 && midway.distance(target) > 11.0,
        "half way through, the camera should be between {start} and its destination, not at {midway}"
    );

    // Still flying at the NOMINAL duration -- the exact thing that was wrong before.
    assert!(
        camera.advance_flight(Camera::LOOK_AT_SECONDS - trip * 0.5),
        "the flight ended at 0.2 s; it must run to 0.3"
    );

    assert!(!camera.advance_flight(Camera::FLIGHT_START_KEY_SECONDS + 1e-4));
    assert!(!camera.is_flying());
    assert!((camera.position().distance(target) - Camera::FOCUS_DISTANCE).abs() < 1e-3);
    assert!((-camera.pitch_radians().to_degrees() - 45.0).abs() < 1e-3);
}

/// The flight durations are the original's, read at their call sites and kept together.
///
/// ⭐ Блок E: a third constant, `Camera::FOLLOW_SECONDS = 0.5`, was asserted here until
/// 2026-08-13. It was wrong (a recon report had `PoL::CamFollowAct` and `PoL::CameraFocusAct`
/// swapped — the follow's own body `sub_631EA0` loads `0x3E4CCCCD` = `0.2`) AND it had no callers,
/// so it was deleted rather than corrected. The follow's real period lives on the thing that
/// actually drives it.
#[test]
fn the_three_flight_durations_are_the_originals() {
    assert_eq!(Camera::LOOK_AT_SECONDS, 0.2);
    assert_eq!(Camera::PERSON_CAMERA_EXIT_SECONDS, 1.0);
    assert_eq!(
        kdgame::logic::camera_take::EntityTake::PERIOD_SECONDS,
        Camera::LOOK_AT_SECONDS,
        "period == tween length is what makes the follow continuous rather than steppy"
    );
}

/// ⭐ Блок E, the question the plan demanded be ANSWERED rather than assumed: does re-issuing a
/// `LookAt` every 0.2 s make the camera ride continuously, or does it stutter?
///
/// It rides. [`Camera::fly_to`] keys the flight's start at `self.pose` — the pose the camera has
/// RIGHT NOW, mid-flight and interpolated — so a replacement flight continues from where the old
/// one had got to instead of snapping back to where the old one began. Nothing extra was needed in
/// this port to reproduce the original's "every `LookAt` clears the queue" (`sub_523EA0`).
#[test]
fn a_reissued_focus_continues_from_where_the_camera_currently_is() {
    let mut camera = Camera::from_bounds(&bounds());
    let first = Vec3::new(0.0, 0.0, 0.0);
    camera.focus_on(
        first,
        focus_direction(&camera, first),
        Camera::LOOK_AT_SECONDS,
    );
    camera.advance_flight(0.1);
    let mid_flight = camera.position();
    assert!(camera.is_flying());

    // The body walked a metre; the take re-issues before the old flight has landed.
    let second = Vec3::new(1.0, 0.0, 0.0);
    camera.focus_on(
        second,
        focus_direction(&camera, second),
        Camera::LOOK_AT_SECONDS,
    );
    camera.advance_flight(1e-4);
    assert!(
        camera.position().distance(mid_flight) < 0.05,
        "the replacement flight jumped: {:?} -> {:?}",
        mid_flight,
        camera.position()
    );

    // ...and it converges on the NEW target, not the old one.
    for _ in 0..40 {
        camera.advance_flight(0.02);
    }
    assert!(!camera.is_flying());
    assert!((camera.position().distance(second) - Camera::FOCUS_DISTANCE).abs() < 1e-3);
}

/// A player who grabs the camera mid-flight keeps it. The original clears the cameraman's queue on
/// every new `LookAt` (`sub_523EA0`); this port additionally treats manual control as a cancel,
/// because a camera that snapped back a frame after `WASDQE` would be unusable.
#[test]
fn manual_control_cancels_a_flight_in_progress() {
    let target = Vec3::new(-17.0, 42.0, 3.5);

    for (name, grab) in [
        (
            "look",
            &(|c: &mut Camera| c.look(0.3, 0.0)) as &dyn Fn(&mut Camera),
        ),
        ("zoom", &|c: &mut Camera| c.zoom(1.0)),
        ("wasd", &|c: &mut Camera| {
            c.update(
                CameraInput {
                    forward: true,
                    ..CameraInput::default()
                },
                0.016,
            )
        }),
    ] {
        let mut camera = Camera::from_bounds(&bounds());
        let direction = focus_direction(&camera, target);
        camera.focus_on(target, direction, Camera::LOOK_AT_SECONDS);
        assert!(camera.is_flying(), "{name}: nothing to cancel");

        grab(&mut camera);
        assert!(!camera.is_flying(), "{name} did not cancel the flight");

        let held = camera.position();
        camera.advance_flight(1.0);
        assert_eq!(
            camera.position(),
            held,
            "{name}: the flight moved the camera after cancelling"
        );
    }
}

/// A flight takes the SHORT way round: two headings a hair either side of zero must not spin the
/// camera almost all the way around the level on the way between them.
#[test]
fn a_flight_turns_the_short_way_round() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.look(0.05, 0.0);
    let destination = CameraPose {
        position: camera.position(),
        yaw_radians: std::f32::consts::TAU - 0.05,
        pitch_radians: camera.pitch_radians(),
    };

    camera.fly_to(destination, 1.0);
    camera.advance_flight(0.5);

    let yaw = camera.pose().yaw_radians;
    assert!(
        !(0.01..=std::f32::consts::TAU - 0.01).contains(&yaw),
        "half way from 0.05 to tau-0.05 the camera should be near zero, not at {yaw}"
    );
}

/// A duration of zero (or a negative/NaN one) arrives at once -- what the capture harnesses use.
#[test]
fn a_zero_second_flight_arrives_immediately() {
    let target = Vec3::new(-17.0, 42.0, 3.5);
    for seconds in [0.0_f32, -1.0, f32::NAN] {
        let mut camera = Camera::from_bounds(&bounds());
        let direction = focus_direction(&camera, target);
        camera.focus_on(target, direction, seconds);
        assert!(
            !camera.is_flying(),
            "seconds={seconds} left a flight running"
        );
        assert!((camera.position().distance(target) - Camera::FOCUS_DISTANCE).abs() < 1e-3);
    }
}

/// A4 «чёрная пустота»: the original bounds the point FIFTEEN units ahead of the eye, not the eye
/// (`sub_4C5C40`). A camera inside the box but AIMED out of it must therefore still be pushed.
#[test]
fn the_level_clamp_bounds_the_point_ahead_of_the_eye_not_the_eye() {
    let mut camera = Camera::from_bounds(&bounds());
    // Face +Y, level, standing just inside the northern edge: the eye is legal, the view is not.
    camera.fly_to(
        CameraPose {
            position: Vec3::new(0.0, 9.0, 5.0),
            yaw_radians: 0.0,
            pitch_radians: 0.0,
        },
        0.0,
    );

    assert!(
        camera.clamp_to_level(-10.0, -10.0, 10.0, 10.0),
        "an eye aimed off the map was not pushed"
    );
    let probe = camera.position() + camera.forward() * Camera::LEVEL_CLAMP_PROBE_DISTANCE;
    assert!(
        probe.y <= 10.0 + EPSILON,
        "the probe stayed off the map at y={}",
        probe.y
    );
    assert!(
        camera.position().y < 9.0,
        "the camera should have been pushed back, not forward"
    );
    assert_eq!(Camera::LEVEL_CLAMP_PROBE_DISTANCE, 15.0);
}

#[test]
fn the_level_clamp_leaves_a_camera_looking_well_inside_the_map_alone() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.fly_to(
        CameraPose {
            position: Vec3::new(0.0, 0.0, 5.0),
            yaw_radians: 0.0,
            pitch_radians: -1.2,
        },
        0.0,
    );
    let before = camera.pose();

    assert!(!camera.clamp_to_level(-500.0, -500.0, 500.0, 500.0));
    assert_eq!(camera.pose(), before);
    // A malformed box is ignored rather than teleporting the camera into a corner.
    assert!(!camera.clamp_to_level(10.0, 10.0, -10.0, -10.0));
    assert!(!camera.clamp_to_level(f32::NAN, 0.0, 1.0, 1.0));
    assert_eq!(camera.pose(), before);
}

/// A5 «зумом одним к бойцу не подойти»: re-aiming the orbit moves the PIVOT, not the eye, and the
/// zoom then walks toward whatever the view is actually on.
#[test]
fn re_aiming_the_orbit_moves_the_pivot_without_moving_the_eye() {
    let mut camera = Camera::from_bounds(&bounds());
    let eye = camera.position();

    camera.aim_orbit_at(12.5);

    assert_eq!(camera.position(), eye, "re-aiming must not move the camera");
    assert!((camera.orbit_distance() - 12.5).abs() < EPSILON);
    assert!(
        (camera.pivot().distance(eye) - 12.5).abs() < 1e-3,
        "the pivot should now sit 12.5 ahead, at {}",
        camera.pivot()
    );

    // Clamped to the original's own zoom corridor, and non-finite input is ignored.
    camera.aim_orbit_at(1000.0);
    assert_eq!(camera.orbit_distance(), Camera::MAX_ORBIT_DISTANCE);
    camera.aim_orbit_at(0.0);
    assert_eq!(camera.orbit_distance(), Camera::MIN_ORBIT_DISTANCE);
    camera.aim_orbit_at(f32::NAN);
    assert_eq!(camera.orbit_distance(), Camera::MIN_ORBIT_DISTANCE);
}

/// The two halves of A5 together: aim the orbit at the thing in the middle of the view, then zoom,
/// and the eye ends up nearer to THAT point -- which is what "walk up to the soldier with the
/// wheel alone" means.
#[test]
fn zooming_after_re_aiming_closes_on_the_pivot() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.aim_orbit_at(30.0);
    let pivot = camera.pivot();
    let before = camera.position().distance(pivot);

    camera.zoom_from_wheel(4.0);

    let after = camera.position().distance(pivot);
    assert!(
        after < before,
        "the wheel moved the eye from {before} to {after}, not closer"
    );
    assert!((after - (before - 4.0 * Camera::ZOOM_PER_WHEEL_NOTCH)).abs() < 1e-3);
}

/// ⭐ `sub_4C5A90`: panning slides along the ground however steeply the camera is tilted, because
/// the original forces the Z of both basis vectors to zero before using them.
#[test]
fn panning_never_changes_height_however_steep_the_tilt_is() {
    for pitch in [-0.2_f32, -0.7, -1.5] {
        let mut camera = Camera::from_bounds(&bounds());
        camera.fly_to(
            CameraPose {
                position: Vec3::new(0.0, 0.0, 20.0),
                yaw_radians: 0.9,
                pitch_radians: pitch,
            },
            0.0,
        );
        camera.pan(3.0, 5.0, 0.0);
        assert!(
            (camera.position().z - 20.0).abs() < 1e-4,
            "pitch {pitch} panned the camera to z={}",
            camera.position().z
        );
    }
}

/// `sub_4C5A90`'s third component is not a pan at all -- it is handed to `sub_4C63D0`.
#[test]
fn a_pan_routes_its_third_component_to_the_zoom() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.aim_orbit_at(20.0);
    let eye = camera.position();

    camera.pan(0.0, 0.0, 5.0);

    assert!((camera.orbit_distance() - 15.0).abs() < 1e-4);
    assert!(
        camera.position() != eye,
        "a zoom moves the eye along the view ray"
    );
}

/// ⭐ `sub_4C6180`: the orbit turns the camera AROUND the pivot, so what it is looking at stays put.
#[test]
fn the_orbit_keeps_its_pivot_and_its_distance() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.aim_orbit_at(15.0);
    let pivot = camera.pivot();

    camera.orbit_yaw(0.7);

    assert!(
        camera.pivot().distance(pivot) < 1e-3,
        "the orbit moved its own pivot from {pivot} to {}",
        camera.pivot()
    );
    assert!((camera.orbit_distance() - 15.0).abs() < 1e-4);
    assert!(
        camera.position().distance(pivot) > 14.9,
        "the eye must still be a full orbit distance away"
    );
}

/// `sub_4C5E40` clamps the RESULT, so pushing against an end stops rather than banking a debt that
/// unwinds on the way back.
#[test]
fn the_orbit_tilt_stops_at_the_corridor_rather_than_banking_a_debt() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.orbit_pitch(10.0); // hard against the 89.9 degree end
    assert!((camera.pitch_radians() - Camera::MIN_ORBIT_PITCH_RADIANS).abs() < 1e-5);

    // One small step back must move immediately -- not spend itself paying off an overshoot.
    camera.orbit_pitch(-0.1);
    assert!(
        (camera.pitch_radians() - (Camera::MIN_ORBIT_PITCH_RADIANS + 0.1)).abs() < 1e-4,
        "got {}",
        camera.pitch_radians()
    );

    camera.orbit_pitch(-10.0);
    assert!((camera.pitch_radians() - Camera::MAX_ORBIT_PITCH_RADIANS).abs() < 1e-5);
}

/// `sub_4C6000`/`sub_4C62D0`: with `Shift` the camera turns ON THE SPOT -- the eye does not move.
#[test]
fn turning_on_the_spot_leaves_the_eye_where_it_is() {
    let mut camera = Camera::from_bounds(&bounds());
    let eye = camera.position();

    camera.yaw_in_place(0.5);
    camera.pitch_in_place(0.2);

    assert_eq!(camera.position(), eye);
    assert!((camera.pose().yaw_radians - 0.5).abs() < 1e-5);
}

/// `game.camera_speed` is its own number, not the `-freelook` fly rate — and it takes TWO steps to
/// reach its live value, which is the point of this test.
///
/// ⛔ Rewritten by A3 (2026-08-13). This test used to assert `1.0` as the camera's final speed and
/// call it "the original's". `1.0` is only the STATIC INITIALIZER: the four bytes at `0x6F1008` and
/// `0x6F1004`. `sub_402CF0` @ `0x402CF0` — the camera scroll/rotate routine the level tick calls
/// every frame — overwrites both of them with the config value the first time it runs, behind a
/// one-shot latch that is never re-armed:
///
/// ```text
/// 0x402CF6  cmp byte ptr [0x6F11BA], 0   ; .data init = 1
/// 0x402CFD  je  0x402D29                 ; already read -> skip
/// 0x402CFF  push 0x68226C                ; "game.camera_speed"
/// 0x402D04  call 0x48F3F0                ; the FLOAT reader (sub_48F550 is the int one)
/// 0x402D09  fstp dword ptr [0x6F1008]
/// 0x402D1A  movss dword ptr [0x6F1004], xmm0
/// 0x402D22  mov byte ptr [0x6F11BA], 0
/// ```
///
/// A `system.cfg` that omits the key does NOT leave the initializer standing: the read resolves to
/// `sub_4908A0`'s registered default, `1.5`. So both facts are pinned here — the constructor's
/// `1.0`, and the `1.5` a stock install actually steers at once the config is applied, which is
/// what `GameScene`'s load path does with `SystemConfig::float("game.camera_speed")`.
#[test]
fn camera_speed_starts_at_the_static_initializer_and_the_config_overwrites_it() {
    let mut camera = Camera::from_bounds(&bounds());
    assert_eq!(
        camera.camera_speed(),
        Camera::CAMERA_SPEED_DEFAULT,
        "the constructor gives the .data initializer at 0x6F1008, which is 1.0"
    );
    assert_eq!(camera.camera_speed(), 1.0);

    // What `GameScene` does at load: the registry read on top of the constructor's value. An empty
    // config is what a fresh install with no `system.cfg` yet resolves to, and the registered
    // default is what `sub_48F3F0` hands back for it.
    let stock = SystemConfig::parse("");
    camera.set_camera_speed(stock.float("game.camera_speed"));
    assert_eq!(
        camera.camera_speed(),
        1.5,
        "sub_402CF0 overwrites the initializer with the registered default on the first level tick"
    );

    // ...and a file that DOES carry the key wins over the registry, the same overlay rule every
    // other setting follows.
    let mut from_file = Camera::from_bounds(&bounds());
    from_file.set_camera_speed(
        SystemConfig::parse("game.camera_speed \"0.75\"\r\n").float("game.camera_speed"),
    );
    assert!((from_file.camera_speed() - 0.75).abs() < EPSILON);

    let mut camera = Camera::from_bounds(&bounds());
    assert_eq!(camera.speed(), Camera::INITIAL_SPEED);

    camera.adjust_camera_speed_from_wheel(1.0);
    assert!((camera.camera_speed() - 2.0).abs() < EPSILON);
    assert_eq!(
        camera.speed(),
        Camera::INITIAL_SPEED,
        "the fly rate is a different control"
    );

    camera.set_camera_speed(1e9);
    assert_eq!(camera.camera_speed(), Camera::MAX_CAMERA_SPEED);
    camera.set_camera_speed(f32::NAN);
    assert_eq!(camera.camera_speed(), Camera::MAX_CAMERA_SPEED);
}

/// ⭐ M8 (A): the view-from-a-soldier mode is a MODE — while it is on, the bone owns the pose and
/// nothing else may write it.
#[test]
fn the_person_camera_is_a_mode_that_locks_out_every_other_pose_writer() {
    let bounds = bounds();
    let mut camera = Camera::from_bounds(&bounds);
    let before = camera.pose();
    assert_eq!(camera.attached_body(), None);

    camera.attach_to_person(3);
    assert_eq!(camera.attached_body(), Some(3));
    // Nothing has handed it a bone yet, so the pose has not moved at all.
    assert_eq!(camera.pose().position, before.position);

    // `fly_to` is refused outright -- a focus started while inside a head would fight the bone.
    camera.fly_to(
        CameraPose {
            position: Vec3::new(100.0, 100.0, 100.0),
            yaw_radians: 1.0,
            pitch_radians: 0.0,
        },
        0.2,
    );
    assert_eq!(camera.pose().position, before.position);
    assert!(!camera.advance_flight(1.0), "no flight was ever started");

    // A bone at (7, 8, 9) looking down engine +Y with no tilt puts the eye ON the bone.
    let bone = glam::Mat4::from_translation(Vec3::new(7.0, 8.0, 9.0));
    camera.set_person_pose(bone);
    assert_vec3_close(camera.position(), Vec3::new(7.0, 8.0, 9.0));
    assert!(
        (camera.pose().yaw_radians - 0.0).abs() < EPSILON,
        "identity basis faces +Y, which is yaw 0: {}",
        camera.pose().yaw_radians
    );
    assert!(
        camera.pose().pitch_radians.abs() < EPSILON,
        "and is level: {}",
        camera.pose().pitch_radians
    );
}

/// The axis: the bone's local `+Y` is what the eye looks along, and the pitch comes off the same
/// vector. Both sides of the sign, so a mutant flipping one cannot survive.
#[test]
fn the_eye_looks_along_the_bones_own_forward_axis() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.attach_to_person(0);

    // A quarter turn about +Z takes local +Y to world −X, and `yaw = atan2(x, y)` calls that 270
    // degrees — the pose's yaw runs CLOCKWISE seen from above, which is the convention
    // `CameraPose` ("yaw zero faces engine +Y") already implies and `focus_on` already uses. It
    // wraps into `[0, TAU)` rather than answering −90.
    let quarter = glam::Mat4::from_rotation_z(core::f32::consts::FRAC_PI_2);
    camera.set_person_pose(quarter);
    assert!(
        (camera.pose().yaw_radians - 3.0 * core::f32::consts::FRAC_PI_2).abs() < 1e-4,
        "{}",
        camera.pose().yaw_radians
    );
    assert!(camera.pose().pitch_radians.abs() < 1e-4);

    // ...and the other way round: local +Y becomes world +X, yaw = +90 degrees.
    let back = glam::Mat4::from_rotation_z(-core::f32::consts::FRAC_PI_2);
    camera.set_person_pose(back);
    assert!(
        (camera.pose().yaw_radians - core::f32::consts::FRAC_PI_2).abs() < 1e-4,
        "{}",
        camera.pose().yaw_radians
    );

    // A POSITIVE rotation about +X takes local +Y toward +Z, so it is nose-UP and the pitch is
    // positive -- the port's own sign convention (`Camera::INITIAL_PITCH_RADIANS` is negative and
    // looks DOWN).
    let up = glam::Mat4::from_rotation_x(core::f32::consts::FRAC_PI_6);
    camera.set_person_pose(up);
    assert!(
        (camera.pose().pitch_radians - core::f32::consts::FRAC_PI_6).abs() < 1e-4,
        "{}",
        camera.pose().pitch_radians
    );
    // ...and the other side of the same boundary, which is the assertion a mutant negating the
    // pitch dies on.
    let down = glam::Mat4::from_rotation_x(-core::f32::consts::FRAC_PI_6);
    camera.set_person_pose(down);
    assert!(
        (camera.pose().pitch_radians + core::f32::consts::FRAC_PI_6).abs() < 1e-4,
        "{}",
        camera.pose().pitch_radians
    );
}

/// Leaving the mode flies the free camera back to where it was, over the original's own
/// `sub_4942B0` duration.
#[test]
fn leaving_the_person_camera_flies_back_over_the_originals_own_second() {
    let mut camera = Camera::from_bounds(&bounds());
    let home = camera.pose();
    camera.attach_to_person(1);
    camera.set_person_pose(glam::Mat4::from_translation(Vec3::new(50.0, 50.0, 2.0)));
    assert_vec3_close(camera.position(), Vec3::new(50.0, 50.0, 2.0));

    camera.detach_from_person(home);
    assert_eq!(camera.attached_body(), None);
    // The trip is `PERSON_CAMERA_EXIT_SECONDS + FLIGHT_START_KEY_SECONDS` = 1.1 s, so it is still
    // in the air at 1.0 and landed at 1.1.
    assert!(camera.advance_flight(1.0), "still flying at 1.0 s");
    assert!(
        !camera.advance_flight(0.1001),
        "landed at 1.1 s, not before and not after"
    );
    assert_vec3_close(camera.position(), home.position);

    // ...and once detached, a bone matrix is ignored: the mode is off.
    camera.set_person_pose(glam::Mat4::from_translation(Vec3::new(-9.0, -9.0, -9.0)));
    assert_vec3_close(camera.position(), home.position);
}

/// ⭐ Блок F-c ≙ `sub_4B8410` (`0x4B8410`), поле `+0x10C`: наклон в режиме `2` зажат в **ровно
/// ±81.0°**, симметрично, и обе стороны рамки — иммедиаты образа.
#[test]
fn the_person_camera_tilt_stops_at_the_originals_eighty_one_degrees() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.attach_to_person(0);
    assert_eq!(camera.person_pitch(), 0.0, "конструктор стратегии -- ноль");

    // Значение обеих границ, прочитанное из PE, а не выведенное из градусов.
    assert!((Camera::PERSON_PITCH_LIMIT - 1.413_716_5).abs() < 1e-7);
    assert!(
        (Camera::PERSON_PITCH_LIMIT.to_degrees() - 81.0).abs() < 1e-4,
        "{}",
        Camera::PERSON_PITCH_LIMIT.to_degrees()
    );

    camera.add_person_pitch(0.5);
    assert!((camera.person_pitch() - 0.5).abs() < 1e-6);
    camera.add_person_pitch(0.5);
    assert!((camera.person_pitch() - 1.0).abs() < 1e-6, "накапливается");

    camera.add_person_pitch(10.0);
    assert_eq!(camera.person_pitch(), Camera::PERSON_PITCH_LIMIT);
    // ⭐ Долга рамка НЕ копит: следующий шаг вниз уходит от предела сразу, а не отрабатывает
    // накопленные десять радиан.
    camera.add_person_pitch(-0.25);
    assert!((camera.person_pitch() - (Camera::PERSON_PITCH_LIMIT - 0.25)).abs() < 1e-6);

    camera.add_person_pitch(-100.0);
    assert_eq!(camera.person_pitch(), -Camera::PERSON_PITCH_LIMIT);
    assert_ne!(
        camera.person_pitch(),
        Camera::MIN_ORBIT_PITCH_RADIANS,
        "рамка режима 2 -- НЕ коридор орбиты"
    );
}

/// ⭐ Блок F-c ≙ `sub_4B8460` (`0x4B8460`), поле `+0x110`: поворот пределов НЕ имеет, только
/// `fmod` на `float`-овом `2π`, расширенном до `double` — и `fmod` сохраняет знак делимого.
#[test]
fn the_person_camera_turn_is_a_full_circle_folded_by_the_originals_two_pi() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.attach_to_person(0);
    assert_eq!(camera.person_yaw(), 0.0);

    // ⭐ Константа образа, а НЕ `std::f64::consts::TAU`: она расширена из `float`.
    assert!(
        (Camera::PERSON_TWO_PI - 6.283_185_482_025_146_5).abs() < 1e-15,
        "{}",
        Camera::PERSON_TWO_PI
    );
    assert!(
        (Camera::PERSON_TWO_PI - std::f64::consts::TAU).abs() > 1e-9,
        "и она ОТЛИЧАЕТСЯ от точного 2π -- в этом весь смысл отдельной константы"
    );

    camera.add_person_yaw(1.0);
    assert!((camera.person_yaw() - 1.0).abs() < 1e-6);
    // Полный круг сворачивается почти в ноль -- «почти» ровно потому, что делитель не точный 2π.
    camera.add_person_yaw(Camera::PERSON_TWO_PI as f32 - 1.0);
    assert!(camera.person_yaw().abs() < 1e-3, "{}", camera.person_yaw());

    // ⚠️ Знак ДЕЛИМОГО сохраняется: диапазон поля (-2π, +2π), а не [0, 2π).
    camera.add_person_yaw(-1.0);
    assert!(
        camera.person_yaw() < 0.0,
        "отрицательный поворот обязан остаться отрицательным, а не свернуться в 5.28: {}",
        camera.person_yaw()
    );
    camera.add_person_yaw(-100.0);
    assert!(
        camera.person_yaw() > -(Camera::PERSON_TWO_PI as f32),
        "{}",
        camera.person_yaw()
    );
    assert!(camera.person_yaw() < 0.0);
}

/// ⭐ Блок F-c: накрученные мышью углы ЛОЖАТСЯ на позу, взятую с кости, и вход в режим их
/// обнуляет (`sub_4B7FE0` создаёт объект стратегии заново).
#[test]
fn the_person_camera_angles_ride_on_top_of_the_bone_and_reset_on_entry() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.attach_to_person(0);
    let level = glam::Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));

    camera.set_person_pose(level);
    assert!(camera.pose().yaw_radians.abs() < 1e-4);
    assert!(camera.pose().pitch_radians.abs() < 1e-4);

    // Мышь вправо -> камера вправо: yaw растёт (у этого порта он идёт по часовой сверху, то есть
    // вокруг -Z -- та же ось, что у `q_yaw` оригинала).
    camera.add_person_yaw(0.75);
    camera.add_person_pitch(-0.25);
    camera.set_person_pose(level);
    assert!(
        (camera.pose().yaw_radians - 0.75).abs() < 1e-4,
        "{}",
        camera.pose().yaw_radians
    );
    assert!(
        (camera.pose().pitch_radians + 0.25).abs() < 1e-4,
        "{}",
        camera.pose().pitch_radians
    );
    // Позиция глаза -- по-прежнему кость, углы её не двигают.
    assert_vec3_close(camera.position(), Vec3::new(1.0, 2.0, 3.0));

    // ...и она СКЛАДЫВАЕТСЯ с собственным поворотом кости, а не заменяет его.
    let quarter = glam::Mat4::from_rotation_z(-core::f32::consts::FRAC_PI_2);
    camera.set_person_pose(quarter);
    assert!(
        (camera.pose().yaw_radians - (core::f32::consts::FRAC_PI_2 + 0.75)).abs() < 1e-4,
        "{}",
        camera.pose().yaw_radians
    );

    // Повторный вход в режим -- ноль, а не наследство прошлого захода.
    camera.attach_to_person(1);
    assert_eq!(camera.person_yaw(), 0.0);
    assert_eq!(camera.person_pitch(), 0.0);
    camera.set_person_pose(level);
    assert!(camera.pose().yaw_radians.abs() < 1e-4);
}

// ---------------------------------------------------------------------------------------------
// L7: поза, с которой камера оригинала начинает существовать
// ---------------------------------------------------------------------------------------------

/// `[ДИЗ] sub_4B0FD0`: глаз в начале координат, взгляд `(1/√2, 0, −1/√2)` — по `+X` и 45° вниз.
/// Углы порта проверяются ПОСЛЕДСТВИЕМ (куда смотрит камера), а не своими значениями: конвенция
/// `yaw/pitch` — порта, а вектор — оригинала.
#[test]
fn the_engine_start_pose_looks_along_plus_x_and_45_degrees_down() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.place_at(Camera::ENGINE_START_POSE);

    assert_vec3_close(camera.position(), Vec3::ZERO);
    let root_half = 1.0_f32 / 2.0_f32.sqrt();
    assert_vec3_close(camera.forward(), Vec3::new(root_half, 0.0, -root_half));
}

/// [`Camera::place_at`] двигает ТОЛЬКО текущую позу: сброс камеры (`F`, приём порта) обязан
/// возвращать обзорную рамку по габаритам, а не позу оригинала.
#[test]
fn placing_the_camera_does_not_move_where_reset_returns_it() {
    let bounds = bounds();
    let framed = Camera::from_bounds(&bounds);
    let mut camera = Camera::from_bounds(&bounds);
    camera.place_at(Camera::ENGINE_START_POSE);
    camera.reset();

    assert_vec3_close(camera.position(), framed.position());
    assert_vec3_close(camera.forward(), framed.forward());
}

/// Незавершённый перелёт отменяется — иначе он дотянул бы камеру до прежней цели поверх
/// поставленной позы.
#[test]
fn placing_the_camera_cancels_a_flight_in_progress() {
    let mut camera = Camera::from_bounds(&bounds());
    camera.focus_on(Vec3::new(10.0, -5.0, 2.0), Vec3::new(0.0, 1.0, 0.0), 1.0);
    assert!(camera.flight_destination().is_some(), "перелёт начат");

    camera.place_at(Camera::ENGINE_START_POSE);
    assert!(camera.flight_destination().is_none(), "и отменён");
    assert_vec3_close(camera.position(), Vec3::ZERO);
}

/// ⭐⭐ **L7, приёмка на настоящих картах: с какой стороны камера смотрит при заходе.**
///
/// Заход на уровень у оригинала — это `GameFormImp` слот 2 (`sub_569F30`), состояние `0`:
/// выделить бойца (`sub_56B0E0`) и навести на него камеру за `0.2 с` (`Cameraman` слот 2,
/// `0x3E4CCCCD`). Сторону выбирает поиск `sub_4939E0`, а он берёт азимут из `цель − глаз` —
/// значит всё решает то, ГДЕ камера стояла до наведения. У оригинала это
/// [`Camera::ENGINE_START_POSE`] (`[ДИЗ] sub_4B0FD0`: начало координат), у порта была рамка по
/// габаритам карты, и сторона получалась своя.
///
/// Проверяется наблюдаемое следствие: все шестнадцать кандидатов лежат на азимутах
/// `база + k·22.5°`, где `база = atan2(цель − глаз)`. При глазе в начале координат азимут
/// «из цели на камеру» обязан отличаться от азимута «из цели на начало координат» ровно на целое
/// число шагов. С прежней рамкой по габаритам база отсчитывалась от центра карты, и кратности не
/// было бы.
#[test]
fn a_level_is_entered_with_the_camera_on_the_side_the_engines_own_start_pose_implies() {
    let Some(maps) = corpus_maps() else {
        eprintln!("skip: KDR level corpus unavailable");
        return;
    };
    let assets = std::rc::Rc::new(kdgame::shell::Assets::new(corpus_game_dir()));
    let mut checked = 0_usize;
    for level in ["h_house", "cityhall", "china_town"] {
        let Ok(bytes) = std::fs::read(maps.join(format!("{level}.mllev"))) else {
            eprintln!("skip: {level} is not in the corpus");
            continue;
        };
        let Ok(scene) =
            kdgame::level::scene::GameScene::load_from_bytes(assets.clone(), level, &bytes)
        else {
            eprintln!("skip: {level} failed to load");
            continue;
        };
        let Some(index) = scene.selected() else {
            // Карта, на которую отряд только ПРИЕЗЖАЕТ (`china_town` на фазе 0), при прямой
            // загрузке никого своего не имеет — наводить не на кого, и это не отказ.
            eprintln!("skip: {level} at phase 0 has nobody of the player's own to select");
            continue;
        };
        let hero = Vec3::from_array(
            scene
                .debug_body_world_position(index)
                .expect("у выделенного тела есть место"),
        );
        let to_camera = scene.camera().position() - hero;
        let to_origin = -hero;
        let step = camera_focus::AZIMUTH_STEP_RADIANS;
        let delta = to_camera.y.atan2(to_camera.x) - to_origin.y.atan2(to_origin.x);
        let steps = (delta / step).round();
        let residue = (delta - steps * step).abs();
        assert!(
            residue < 1.0e-3,
            "{level}: камера встала на азимуте, который не отсчитан от начала координат: \
             остаток {residue} рад (шаг {step}, кандидат #{steps})"
        );
        checked += 1;
    }
    assert!(
        checked > 0,
        "ни одна карта корпуса не дошла до проверки -- тест был бы зелёным впустую"
    );
}

/// ⭐ L7-в: камера, наведённая на ТЕЛО, целится не в ноги, а на метр выше — `sub_530660`.
///
/// Проверяется по-настоящему боевым путём: карта корпуса, камера возвращается в позу захода
/// движка (`GameScene::debug_place_camera_at_engine_start`, `[ДИЗ] sub_4B0FD0`), затем нажимается
/// та же кнопка, что и `Space` (`debug_focus_camera_on_selected`). Глаз обязан оказаться ровно в
/// `цель − взгляд · 11`, где `цель` — место тела ПЛЮС метр:
///
/// ```text
/// [ДИЗ] 0x53067F  call 0x546990                 ; точка тела в [ebp-0xC]
/// [ДИЗ] 0x530684  movss xmm0, [ebp-4]           ; третья доля, z
/// [ДИЗ] 0x530689  addss xmm0, [0x68210C]        ; + 1.0
/// ```
///
/// ⛔ Метр стоит не ради высоты кадра: из этой же точки поиск `sub_4939E0` стреляет шестнадцатью
/// лучами просвета, и на `h_house` от ПОЛА десять из них упирались в двухметровые стены, а от
/// груди не упирается ни один. Сторону при заходе решает после этого вес совпадения, а не
/// сглаживание на хвосте — разбор в `docs/audit/recon-l7-scene-start-camera-side.md` §5в.
#[test]
fn focusing_on_a_body_aims_a_metre_above_it_not_at_its_feet() {
    let Some(maps) = corpus_maps() else {
        eprintln!("skip: KDR level corpus unavailable");
        return;
    };
    let assets = std::rc::Rc::new(kdgame::shell::Assets::new(corpus_game_dir()));
    let mut checked = 0_usize;
    for level in ["h_house", "china_town"] {
        let Ok(bytes) = std::fs::read(maps.join(format!("{level}.mllev"))) else {
            eprintln!("skip: {level} is not in the corpus");
            continue;
        };
        let Ok(mut scene) =
            kdgame::level::scene::GameScene::load_from_bytes(assets.clone(), level, &bytes)
        else {
            eprintln!("skip: {level} failed to load");
            continue;
        };
        let Some(index) = scene.selected() else {
            eprintln!("skip: {level} at phase 0 has nobody of the player's own to select");
            continue;
        };
        let feet = Vec3::from_array(
            scene
                .debug_body_world_position(index)
                .expect("у выделенного тела есть место"),
        );
        scene.debug_place_camera_at_engine_start();
        assert!(scene.debug_focus_camera_on_selected());
        let eye = scene.camera().position();
        // Взгляд восстанавливается из позы глаза: он ровно `Camera::FOCUS_DISTANCE` от цели.
        let aimed = eye + (scene.camera().forward().normalize() * Camera::FOCUS_DISTANCE);
        assert!(
            (aimed.z - (feet.z + 1.0)).abs() < 1.0e-3,
            "{level}: камера целится в z={} — это ни ноги ({}), ни ноги плюс метр ({})",
            aimed.z,
            feet.z,
            feet.z + 1.0
        );
        assert!(
            (aimed.truncate() - feet.truncate()).length() < 1.0e-3,
            "{level}: метр обязан прибавляться ТОЛЬКО к z, а цель уехала по горизонтали"
        );
        checked += 1;
    }
    assert!(
        checked > 0,
        "ни одна карта корпуса не дошла до проверки -- тест был бы зелёным впустую"
    );
}

fn corpus_game_dir() -> std::path::PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_maps() -> Option<std::path::PathBuf> {
    let maps = std::env::var_os("KDR_MAPS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| corpus_game_dir().join("Data_unpacked/kdr_maps/Maps"));
    maps.is_dir().then_some(maps)
}

// ---------------------------------------------------------------------------------------------
// ⭐ W5b (спека `docs/superpowers/specs/2026-09-24-script-coverage-spec.md`, 5b):
// `Scripts/camera.txt` ≙ `sub_4B12D0` — три ключа клип-плоскостей в структуре `0x70E784`.
// ---------------------------------------------------------------------------------------------

use kdgame::level::camera::ClipPlanes;

/// Текст шипнутого `Scripts/camera.txt` (данные игры, 2026-09-25; разделитель — таб).
const SHIPPED_CAMERA_TXT: &str =
    "near-clip-plane-person\t0.1\nnear-clip-plane-free\t1.0\nfar-clip-plane\t600.0\n";

/// Дефолты — зашитые в `sub_4B12D0` слова: 0.1 / 1.0 / 420 (КДР-файл перекрывает far до 600).
#[test]
fn the_sub_4b12d0_defaults_are_0_1_1_0_and_420() {
    assert_eq!(ClipPlanes::DEFAULTS.near_person.to_bits(), 0x3DCCCCCD); // 0.1
    assert_eq!(ClipPlanes::DEFAULTS.near_free.to_bits(), 0x3F800000); // 1.0
    assert_eq!(ClipPlanes::DEFAULTS.far.to_bits(), 0x43D20000); // 420.0
}

/// Шипнутый файл парсится по КЛЮЧАМ (не по порядку!): 0.1 / 1.0 / 600.
#[test]
fn the_shipped_camera_txt_parses_to_0_1_1_0_600() {
    let parsed = ClipPlanes::parse(SHIPPED_CAMERA_TXT);
    assert_eq!(parsed.near_person, 0.1);
    assert_eq!(parsed.near_free, 1.0);
    assert_eq!(parsed.far, 600.0);
    // far ≠ дефолт: файл перекрывает 420 → 600 (у skybox-куба это 342.9 против 240.6).
    assert_eq!(ClipPlanes::DEFAULTS.far, 420.0);
}

/// Чужие ключи игнорируются, отсутствующие остаются дефолтами (`sub_4B12D0` матчит ровно три
/// имени; непрочитанное поле дефолт и остаётся).
#[test]
fn unknown_keys_are_ignored_and_missing_keys_keep_their_defaults() {
    let parsed = ClipPlanes::parse("some-other-key\t5.0\nfar-clip-plane\t300.0\n");
    assert_eq!(parsed.near_person, 0.1);
    assert_eq!(parsed.near_free, 1.0);
    assert_eq!(parsed.far, 300.0);
}

/// Повтор ключа: у `sub_4B12D0` цикл по парам перезаписывает поле — побеждает ПОСЛЕДНЕЕ.
#[test]
fn a_duplicate_key_takes_the_last_value() {
    let parsed = ClipPlanes::parse("far-clip-plane\t300.0\nfar-clip-plane\t500.0\n");
    assert_eq!(parsed.far, 500.0);
}

/// `far_plane()` — ИЗ ФАЙЛА (аксессор `sub_4B1770`), не из габаритов уровня: формула порта
/// `(bounds*4).max(600)` удалена. Дефолтная камера без файла даёт КОДОВЫЙ дефолт 420, и
/// габариты на него больше НЕ влияют.
#[test]
fn far_plane_comes_from_the_file_and_bounds_no_longer_grow_it() {
    let small = Camera::from_bounds(&Obb3::aabb([0.0; 3], [1.0; 3]));
    assert_eq!(
        small.far_plane(),
        420.0,
        "нет файла — кодовый дефолт sub_4B12D0"
    );

    let large = Camera::from_bounds(&Obb3::aabb([0.0; 3], [200.0; 3]));
    assert_eq!(
        large.far_plane(),
        420.0,
        "габариты уровня больше не растягивают far — у оригинала его растягивать нечему"
    );

    let mut shipped = Camera::from_bounds(&large_bounds());
    shipped.set_clip_planes(ClipPlanes::parse(SHIPPED_CAMERA_TXT));
    assert_eq!(shipped.far_plane(), 600.0);
    let mut doctored = Camera::from_bounds(&large_bounds());
    doctored.set_clip_planes(ClipPlanes::parse("far-clip-plane\t240.0\n"));
    assert_eq!(doctored.far_plane(), 240.0);
}

fn large_bounds() -> Obb3 {
    Obb3::aabb([0.0; 3], [200.0; 3])
}

/// Ветка near person/free ≙ стратегии оригинала: `[ДИЗ 0x4C54A0]` — конструктор
/// `FreeCameraStrategy` (его ставит конструктор камеры `sub_493670`, т.е. это ЖИВОЙ режим игры)
/// кладёт near-clip-plane-free; база `sub_4B1630 → sub_4B0FD0` и пайплайн `sub_497000` держат
/// near-clip-plane-person — режим «глаз» (`attached_body`) его и не меняет.
#[test]
fn near_plane_follows_the_strategy_person_vs_free() {
    let free = Camera::from_bounds(&bounds());
    assert_eq!(
        free.near_plane(),
        1.0,
        "free-стратегия — near-clip-plane-free"
    );

    let mut person = Camera::from_bounds(&bounds());
    person.attach_to_person(0);
    assert_eq!(
        person.near_plane(),
        0.1,
        "режим «глаз» — near-clip-plane-person"
    );

    // Файл правит ОБА значения, ветка остаётся за режимом.
    let mut doctored_free = Camera::from_bounds(&bounds());
    doctored_free.set_clip_planes(ClipPlanes::parse(
        "near-clip-plane-person\t0.2\nnear-clip-plane-free\t0.5\n",
    ));
    assert_eq!(doctored_free.near_plane(), 0.5);
    doctored_free.attach_to_person(1);
    assert_eq!(doctored_free.near_plane(), 0.2);
}

/// Парити-число спеки 5b: куб skybox `s = far/√3·0.99` (`sub_413E40`). Файл с far=300 сжимает
/// куб вдвое против шипнутых 600: 342.946… → 171.473…
#[test]
fn the_skybox_half_extent_is_far_over_sqrt3_times_0_99() {
    let shipped = kdgame::level::skybox::half_extent(600.0);
    assert!((shipped - 600.0 / 3.0_f32.sqrt() * 0.99).abs() < EPSILON);
    assert!((shipped - 342.946_42).abs() < 1.0e-3, "{shipped}");

    let shrunk = kdgame::level::skybox::half_extent(300.0);
    assert!((shrunk - 171.473_21).abs() < 1.0e-3, "{shrunk}");
    assert!(
        (shrunk - shipped * 0.5).abs() < EPSILON,
        "far=300 сжимает куб ровно вдвое"
    );
}

/// Корпус-гейт 5b: шипнутый `Scripts/camera.txt` несёт 0.1 / 1.0 / 600.
#[test]
fn the_shipped_camera_txt_carries_0_1_1_0_600() {
    let path = corpus_game_dir().join("Data_unpacked/kdr_scripts/Scripts/camera.txt");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("skip: KDR game corpus unavailable at {}", path.display());
        return;
    };
    let loaded = ClipPlanes::load(&kdgame::shell::Assets::new(corpus_game_dir()));
    assert_eq!(loaded.near_person, 0.1);
    assert_eq!(loaded.near_free, 1.0);
    assert_eq!(loaded.far, 600.0);
    let _ = bytes;
}
