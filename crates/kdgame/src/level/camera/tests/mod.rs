use super::*;

fn posed_camera(position: Vec3, yaw_degrees: f32, pitch_degrees: f32) -> Camera {
    Camera::from_pose(
        &Obb3::empty(),
        CameraPose {
            position,
            yaw_radians: yaw_degrees.to_radians(),
            pitch_radians: pitch_degrees.to_radians(),
        },
    )
}

// Camera::up

#[test]
fn up_is_world_up_at_the_default_pose() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    assert!(camera.up().distance(Camera::WORLD_UP) < 1e-6);
}

#[test]
fn up_stays_orthogonal_to_forward_and_right_at_a_tilted_pose() {
    let camera = posed_camera(Vec3::ZERO, 37.0, -22.0);
    let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
    assert!(
        forward.dot(up).abs() < 1e-5,
        "forward.up = {}",
        forward.dot(up)
    );
    assert!(right.dot(up).abs() < 1e-5, "right.up = {}", right.dot(up));
    assert!((up.length() - 1.0).abs() < 1e-5);
}

// unproject_direction / Camera::cursor_ray -- M5.4's `sub_494840`

/// The screen CENTER must always unproject to exactly [`Camera::forward`]: at `u = v = 0.5`
/// both `ndcX` and `ndcY` are zero regardless of FOV or aspect, so the formula collapses to
/// `dir = forward` -- this is the M5.4 task brief's own headline requirement ("Центр экрана
/// даёт луч, совпадающий с camera.forward()"). Swept over several width/height pairs AND
/// several vertical FOVs (not just [`Camera::VERTICAL_FOV_RADIANS`]) -- a mutation that swaps
/// `proj_m00`/`proj_m11` is invisible at the CENTER pixel (both cancel out of an `ndcX = ndcY
/// = 0` ray) but the swap is still exercised structurally here: this test alone would not
/// catch that mutation, which is exactly why
/// [`m00_and_m11_are_not_interchangeable_off_center`] exists alongside it.
#[test]
fn screen_center_always_unprojects_to_forward() {
    let camera = posed_camera(Vec3::new(3.0, -5.0, 2.0), 40.0, -15.0);
    for (width, height) in [
        (800.0, 600.0),
        (1920.0, 1080.0),
        (1.0, 1.0),
        (640.0, 1200.0),
    ] {
        for fov_degrees in [30.0, 60.0, 90.0, 120.0] {
            let direction = unproject_direction(
                camera.forward(),
                camera.right(),
                camera.up(),
                (fov_degrees as f32).to_radians(),
                width / height,
                width / 2.0,
                height / 2.0,
                width,
                height,
            );
            assert!(
                direction.distance(camera.forward()) < 1e-4,
                "{width}x{height} @ {fov_degrees} deg: {direction:?} != {:?}",
                camera.forward()
            );
        }
    }
    // And through the Camera-bound convenience wrapper too, at its own fixed FOV.
    let via_camera = camera.cursor_ray(400.0, 300.0, 800.0, 600.0);
    assert!(via_camera.distance(camera.forward()) < 1e-4);
}

/// Opposite screen corners must unproject to directions that are mirror images of each other
/// through [`Camera::forward`] -- i.e. `(corner_a - forward)` and `(forward - corner_b)` point
/// the same way, up to the ray normalization's own nonlinearity. Checked the cheap way: the
/// two corner rays' deviations from center, projected onto `right`/`up`, are negatives of one
/// another (this holds exactly for the PRE-normalization direction; normalization only rescales
/// magnitude, so the sign relationship survives it as long as the un-normalized deviation is
/// nonzero, which a nonzero FOV guarantees).
#[test]
fn opposite_corners_deviate_symmetrically_from_center() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let (width, height) = (800.0_f32, 600.0_f32);
    let top_left = camera.cursor_ray(0.0, 0.0, width, height);
    let bottom_right = camera.cursor_ray(width, height, width, height);
    let deviation = |ray: Vec3| ray - camera.forward();
    let a = deviation(top_left);
    let b = deviation(bottom_right);
    // Not exactly `-b` after normalization (different pre-normalization magnitudes), but the
    // RIGHT/UP components must have opposite sign -- top-left leans left+up, bottom-right
    // leans right+down.
    assert!(a.dot(camera.right()) < 0.0, "top-left must lean left");
    assert!(a.dot(camera.up()) > 0.0, "top-left must lean up");
    assert!(b.dot(camera.right()) > 0.0, "bottom-right must lean right");
    assert!(b.dot(camera.up()) < 0.0, "bottom-right must lean down");
}

/// The top row of physical pixels (`screen_y = 0`) must bias the ray toward `+up`, and the
/// bottom row toward `-up` -- pins the leading `-` sign on `ndcY` (screen `y` grows downward,
/// world `up` should not). A mutation that drops that sign (`ndcY = (2v-1)/proj_m11`) makes
/// the TOP of the screen look DOWN, which this test catches directly.
#[test]
fn top_of_screen_biases_up_not_down() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let (width, height) = (800.0_f32, 600.0_f32);
    let top = camera.cursor_ray(width / 2.0, 0.0, width, height);
    let bottom = camera.cursor_ray(width / 2.0, height, width, height);
    assert!(
        (top - camera.forward()).dot(camera.up()) > 0.0,
        "top must lean up"
    );
    assert!(
        (bottom - camera.forward()).dot(camera.up()) < 0.0,
        "bottom must lean down"
    );
}

/// `proj_m00` (x scale) and `proj_m11` (y scale) genuinely differ once the aspect ratio is not
/// 1:1 -- a mutation that swaps which one gates `ndcX` vs `ndcY` flips this comparison.
///
/// The comparison has to be made at the SAME FRACTIONAL offset from center in `u` and `v`
/// (e.g. `10%` of the frame's own width and `10%` of its own height), not the same PIXEL
/// count in each direction -- a same-pixel-count comparison is a trap: `ndcX`'s per-pixel step
/// is `(2/width)/proj_m00` and `ndcY`'s is `(2/height)/proj_m11`; substituting
/// `proj_m00 = proj_m11/aspect = proj_m11 * height/width` makes the `width`/`height` factors
/// cancel EXACTLY against `proj_m00`'s own aspect correction, so a same-pixel-count probe
/// measures IDENTICAL lean regardless of aspect (an earlier revision of this test used pixel
/// counts and could never fail, mutation or not -- this is precisely the aspect correction
/// doing its job: it makes screen pixels "square" in angle-space). At the same FRACTIONAL
/// offset `f`, `ndcX = 2f/proj_m00` and `ndcY = 2f/proj_m11` do NOT cancel, and on an 800x600
/// frame (`aspect = 4/3 > 1`, so `proj_m00 < proj_m11`) the SAME fractional step right of
/// center must lean the ray MORE than the same fractional step up does -- swapping
/// `proj_m00`/`proj_m11` in the formula inverts that inequality, which this test catches.
#[test]
fn m00_and_m11_are_not_interchangeable_off_center() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let (width, height) = (800.0_f32, 600.0_f32); // aspect 4/3, > 1
    let fraction = 0.1_f32;
    let center = camera.cursor_ray(width / 2.0, height / 2.0, width, height);
    let right_of_center =
        camera.cursor_ray(width / 2.0 + fraction * width, height / 2.0, width, height);
    let above_center =
        camera.cursor_ray(width / 2.0, height / 2.0 - fraction * height, width, height);
    let right_lean = (right_of_center - center).dot(camera.right());
    let up_lean = (above_center - center).dot(camera.up());
    assert!(right_lean > 0.0 && up_lean > 0.0);
    assert!(
        right_lean > up_lean,
        "a wider-than-tall frame must lean MORE per FRACTIONAL step horizontally than \
             vertically (proj_m00 < proj_m11 when aspect > 1): right_lean={right_lean} \
             up_lean={up_lean}"
    );
}

#[test]
fn cursor_ray_is_always_normalized() {
    let camera = posed_camera(Vec3::new(1.0, 2.0, 3.0), 71.0, 12.0);
    for (x, y) in [
        (0.0, 0.0),
        (800.0, 0.0),
        (0.0, 600.0),
        (800.0, 600.0),
        (400.0, 300.0),
    ] {
        let ray = camera.cursor_ray(x, y, 800.0, 600.0);
        assert!((ray.length() - 1.0).abs() < 1e-5, "({x},{y}) -> {ray:?}");
    }
}

#[test]
fn degenerate_frame_size_falls_back_to_forward_rather_than_nan() {
    let camera = posed_camera(Vec3::ZERO, 12.0, -5.0);
    for (w, h) in [
        (0.0, 600.0),
        (800.0, 0.0),
        (f32::NAN, 600.0),
        (800.0, f32::INFINITY),
    ] {
        let ray = camera.cursor_ray(400.0, 300.0, w, h);
        assert_eq!(ray, camera.forward());
    }
}
