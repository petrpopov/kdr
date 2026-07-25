use glam::{Vec3, Vec4};
use kdgame::level::camera::{engine_matrix3_to_glam, Camera, CameraInput, CameraPose};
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

#[test]
fn projection_has_a_stable_60_degree_vertical_fov_and_zero_to_one_depth() {
    let camera = Camera::from_bounds(&bounds());
    let wide = camera.projection_matrix(16.0 / 9.0);
    let tall = camera.projection_matrix(9.0 / 16.0);
    let vertical_fov = 2.0 * (1.0 / wide.y_axis.y).atan();
    let near_clip = wide * Vec4::new(0.0, 0.0, -camera.near_plane(), 1.0);
    let far_clip = wide * Vec4::new(0.0, 0.0, -camera.far_plane(), 1.0);

    assert!((vertical_fov - 60.0_f32.to_radians()).abs() < EPSILON);
    assert!((wide.y_axis.y - tall.y_axis.y).abs() < EPSILON);
    assert_ne!(wide.x_axis.x, tall.x_axis.x);
    assert!((near_clip.z / near_clip.w).abs() < EPSILON);
    assert!((far_clip.z / far_clip.w - 1.0).abs() < EPSILON);
}

#[test]
fn far_plane_is_maximum_of_600_and_four_times_bounds_radius() {
    let small = Camera::from_bounds(&Obb3::aabb([0.0; 3], [1.0; 3]));
    let large = Camera::from_bounds(&Obb3::aabb([0.0; 3], [200.0; 3]));

    assert_eq!(small.far_plane(), 600.0);
    assert!((large.far_plane() - large.bounds_radius() * 4.0).abs() < EPSILON);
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
