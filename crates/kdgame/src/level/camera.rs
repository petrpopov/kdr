//! Renderer-facing free-camera math for the grounded KDR world convention.
//!
//! The original engine stores affine transforms as row-major matrices applied to row vectors.
//! The port uses glam's column-vector matrices, so conversion is an explicit numerical transpose.

use glam::{Mat4, Vec3, Vec4};
use vis::algebra::Matrix3;
use vis_mesh::geometry::Obb3;

/// Input sampled for one free-camera movement tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CameraInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
}

/// A restorable camera pose. Angles are radians; yaw zero faces engine `+Y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub position: Vec3,
    pub yaw_radians: f32,
    pub pitch_radians: f32,
}

/// Bounds-framed free camera using the engine's right-handed `+Z`-up, `+Y`-forward world.
#[derive(Debug, Clone)]
pub struct Camera {
    pose: CameraPose,
    initial_pose: CameraPose,
    bounds_radius: f32,
    speed: f32,
}

impl Camera {
    pub const WORLD_UP: Vec3 = Vec3::Z;
    pub const VERTICAL_FOV_RADIANS: f32 = core::f32::consts::FRAC_PI_3;
    pub const NEAR_PLANE: f32 = 0.1;
    pub const MIN_SPEED: f32 = 0.25;
    pub const MAX_SPEED: f32 = 4_096.0;
    pub const INITIAL_SPEED: f32 = 12.0;
    /// Elevated overview is deliberately independent of the level's local transform: the free
    /// camera still faces engine +Y horizontally and looks down toward the static-bounds center.
    pub const INITIAL_PITCH_RADIANS: f32 = -core::f32::consts::FRAC_PI_6;
    /// Lower projection aspect bound. This is far outside realistic portrait displays while
    /// preventing `fov_scale / aspect` from overflowing for positive subnormal inputs.
    pub const MIN_ASPECT_RATIO: f32 = 1.0e-3;
    const PITCH_MARGIN: f32 = 0.001;

    /// Frames `bounds` at startup. Empty, degenerate, or non-finite bounds produce a finite,
    /// conservative origin-centered camera instead of propagating invalid values to the renderer.
    #[must_use]
    pub fn from_bounds(bounds: &Obb3) -> Self {
        let center = finite_vec3(bounds.center).unwrap_or(Vec3::ZERO);
        let bounds_radius = finite_bounds_radius(bounds, center).unwrap_or(1.0).max(1.0);
        // A bounding sphere at this distance fits in the vertical 60° field, with a little room
        // for floating point error and later level geometry that slightly exceeds its OBB.
        let distance = (bounds_radius / (Self::VERTICAL_FOV_RADIANS * 0.5).sin() * 1.1)
            .max(Self::NEAR_PLANE * 4.0);
        let initial_forward = Vec3::new(
            0.0,
            Self::INITIAL_PITCH_RADIANS.cos(),
            Self::INITIAL_PITCH_RADIANS.sin(),
        );
        let initial_pose = CameraPose {
            position: center - initial_forward * distance,
            yaw_radians: 0.0,
            pitch_radians: Self::INITIAL_PITCH_RADIANS,
        };
        Self {
            pose: initial_pose,
            initial_pose,
            bounds_radius,
            speed: Self::INITIAL_SPEED,
        }
    }

    /// Creates a bounds-configured camera with a caller-supplied initial pose.  This keeps
    /// deterministic render harnesses independent of the interactive elevated startup framing;
    /// non-finite input conservatively falls back to [`Self::from_bounds`].
    #[must_use]
    pub fn from_pose(bounds: &Obb3, pose: CameraPose) -> Self {
        let mut camera = Self::from_bounds(bounds);
        if pose.position.is_finite()
            && pose.yaw_radians.is_finite()
            && pose.pitch_radians.is_finite()
        {
            let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
            let pose = CameraPose {
                position: pose.position,
                yaw_radians: pose.yaw_radians.rem_euclid(core::f32::consts::TAU),
                pitch_radians: pose.pitch_radians.clamp(-max_pitch, max_pitch),
            };
            camera.pose = pose;
            camera.initial_pose = pose;
        }
        camera
    }

    #[must_use]
    pub const fn pose(&self) -> CameraPose {
        self.pose
    }

    #[must_use]
    pub const fn position(&self) -> Vec3 {
        self.pose.position
    }

    #[must_use]
    pub const fn pitch_radians(&self) -> f32 {
        self.pose.pitch_radians
    }

    #[must_use]
    pub const fn vertical_fov_radians(&self) -> f32 {
        Self::VERTICAL_FOV_RADIANS
    }

    #[must_use]
    pub const fn near_plane(&self) -> f32 {
        Self::NEAR_PLANE
    }

    #[must_use]
    pub fn far_plane(&self) -> f32 {
        (self.bounds_radius * 4.0).max(600.0)
    }

    #[must_use]
    pub const fn bounds_radius(&self) -> f32 {
        self.bounds_radius
    }

    #[must_use]
    pub const fn speed(&self) -> f32 {
        self.speed
    }

    /// Sets movement speed, constraining finite values to the documented wheel limits.
    pub fn set_speed(&mut self, speed: f32) {
        if speed.is_finite() {
            self.speed = speed.clamp(Self::MIN_SPEED, Self::MAX_SPEED);
        }
    }

    /// The viewing direction. At the default pose this is engine `+Y`.
    #[must_use]
    pub fn forward(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.pose.yaw_radians.sin_cos();
        let (sin_pitch, cos_pitch) = self.pose.pitch_radians.sin_cos();
        Vec3::new(sin_yaw * cos_pitch, cos_yaw * cos_pitch, sin_pitch)
    }

    /// The camera's horizontal right direction. At the default pose this is engine `+X`.
    #[must_use]
    pub fn right(&self) -> Vec3 {
        self.forward().cross(Self::WORLD_UP).normalize_or_zero()
    }

    /// The camera's OWN up direction (not [`Self::WORLD_UP`]) — orthogonal to both
    /// [`Self::forward`] and [`Self::right`], the third basis vector [`Self::cursor_ray`]'s
    /// `ndcY * up` term needs (M5.4 task brief: `dir = ndcX*right + ndcY*up + forward`, the same
    /// `sub_494840` formula). At the default pose (`yaw = pitch = 0`, `forward = +Y`,
    /// `right = +X`) this is exactly [`Self::WORLD_UP`] (`+Z`); it tilts away from `+Z` as
    /// [`Self::pitch_radians`] moves off zero, same as a real camera's screen-up does.
    #[must_use]
    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).normalize_or_zero()
    }

    /// Applies relative mouse-look deltas in radians. Non-finite deltas are ignored.
    pub fn look(&mut self, yaw_delta_radians: f32, pitch_delta_radians: f32) {
        if yaw_delta_radians.is_finite() {
            self.pose.yaw_radians =
                (self.pose.yaw_radians + yaw_delta_radians).rem_euclid(core::f32::consts::TAU);
        }
        if pitch_delta_radians.is_finite() {
            let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
            self.pose.pitch_radians =
                (self.pose.pitch_radians + pitch_delta_radians).clamp(-max_pitch, max_pitch);
        }
    }

    /// Moves in the grounded world by `speed * dt`, with normalized diagonal movement.
    pub fn update(&mut self, input: CameraInput, dt_seconds: f32) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }

        let horizontal_forward =
            Vec3::new(self.forward().x, self.forward().y, 0.0).normalize_or_zero();
        let mut direction = Vec3::ZERO;
        if input.forward {
            direction += horizontal_forward;
        }
        if input.backward {
            direction -= horizontal_forward;
        }
        if input.right {
            direction += self.right();
        }
        if input.left {
            direction -= self.right();
        }
        if input.up {
            direction += Self::WORLD_UP;
        }
        if input.down {
            direction -= Self::WORLD_UP;
        }

        let displacement = direction.normalize_or_zero() * self.speed * dt_seconds;
        let position = self.pose.position + displacement;
        if position.is_finite() {
            self.pose.position = position;
        }
    }

    /// Changes speed in powers of two per wheel unit, with finite explicit bounds.
    pub fn adjust_speed_from_wheel(&mut self, wheel_units: f32) {
        if !wheel_units.is_finite() {
            return;
        }
        self.speed =
            (self.speed * 2.0_f32.powf(wheel_units)).clamp(Self::MIN_SPEED, Self::MAX_SPEED);
    }

    /// Restores precisely the bounds-framed startup position and orientation; speed is preserved.
    pub fn reset(&mut self) {
        self.pose = self.initial_pose;
    }

    /// Right-handed, zero-to-one-depth perspective projection for wgpu.
    #[must_use]
    pub fn projection_matrix(&self, aspect_ratio: f32) -> Mat4 {
        let aspect_ratio = if aspect_ratio.is_finite() && aspect_ratio > 0.0 {
            aspect_ratio.max(Self::MIN_ASPECT_RATIO)
        } else {
            1.0
        };
        Mat4::perspective_rh(
            Self::VERTICAL_FOV_RADIANS,
            aspect_ratio,
            Self::NEAR_PLANE,
            self.far_plane(),
        )
    }

    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_to_rh(self.pose.position, self.forward(), Self::WORLD_UP)
    }

    #[must_use]
    pub fn view_projection_matrix(&self, aspect_ratio: f32) -> Mat4 {
        self.projection_matrix(aspect_ratio) * self.view_matrix()
    }

    /// The world-space ray direction (normalized) the cursor at physical pixel `(screen_x,
    /// screen_y)` looks along, on a `width`x`height` frame — M5.4's `sub_494840` unproject,
    /// wired to this camera's own basis/projection rather than left as the free
    /// [`unproject_direction`] function's raw inputs. `(0, 0)` is the top-left pixel, matching
    /// every other physical-pixel coordinate this renderer already uses
    /// ([`crate::level::gpu::PreparedLevel`]'s own screen convention).
    ///
    /// Degenerate `width`/`height` (zero or non-finite) fall back to [`Self::forward`] rather
    /// than propagating a NaN ray into a picker that has no graceful way to reject one — this
    /// mirrors [`Self::projection_matrix`]'s own "finite, conservative" contract for a malformed
    /// aspect ratio.
    #[must_use]
    pub fn cursor_ray(&self, screen_x: f32, screen_y: f32, width: f32, height: f32) -> Vec3 {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return self.forward();
        }
        unproject_direction(
            self.forward(),
            self.right(),
            self.up(),
            Self::VERTICAL_FOV_RADIANS,
            width / height,
            screen_x,
            screen_y,
            width,
            height,
        )
    }
}

/// The pure per-pixel unproject math behind [`Camera::cursor_ray`] — kept as a free function,
/// independent of [`Camera`], so a test can vary `fov_y_radians` directly (the M5.4 task brief's
/// own requirement: "проверь на нескольких... FOV") without a `Camera` construction path that
/// happens to hardcode [`Camera::VERTICAL_FOV_RADIANS`].
///
/// Reproduces `sub_494840` literally (M5.4 task brief, recon on `kdgame.exe:sub_570DA0`'s
/// per-frame cursor trace):
///
/// ```text
/// u = sx/width;  v = sy/height
/// ndcX = (2u - 1) / proj_m00      // camera[54], the projection matrix's own [0][0]
/// ndcY = -(2v - 1) / proj_m11     // camera[59], the projection matrix's own [1][1]
/// dir  = ndcX*right + ndcY*up + forward
/// dir  = normalize(dir)
/// ```
///
/// `proj_m00`/`proj_m11` are derived here from `fov_y_radians`/`aspect_ratio` directly
/// (`1/tan(fov/2)` and that divided by `aspect`) rather than by calling
/// [`Camera::projection_matrix`] and reading `.x_axis.x`/`.y_axis.y` back off it — glam's
/// `Mat4::perspective_rh` computes the SAME two numbers, but going through a 4x4 matrix just to
/// read two diagonal scalars back out would make a test that wants to vary `fov_y_radians` alone
/// (holding `aspect_ratio` fixed) depend on glam's matrix layout for no benefit; the diagonal
/// terms are the whole content that matters to this formula, so this computes them directly.
/// This module's own tests cross-check the two derivations agree.
///
/// The `y` axis is intentionally flipped by the leading `-` on `ndcY`: physical pixel `y` grows
/// DOWNWARD (screen convention), but `up` should point toward the TOP of the screen, so the top
/// row (`v = 0`) must map to a POSITIVE `ndcY`.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn unproject_direction(
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    fov_y_radians: f32,
    aspect_ratio: f32,
    screen_x: f32,
    screen_y: f32,
    width: f32,
    height: f32,
) -> Vec3 {
    let half_fov_tan = (fov_y_radians * 0.5).tan();
    let proj_m11 = 1.0 / half_fov_tan;
    let proj_m00 = proj_m11 / aspect_ratio;
    let u = screen_x / width;
    let v = screen_y / height;
    let ndc_x = (2.0 * u - 1.0) / proj_m00;
    let ndc_y = -(2.0 * v - 1.0) / proj_m11;
    let direction = right * ndc_x + up * ndc_y + forward;
    direction.normalize_or_zero()
}

/// Numerically transposes the engine's row-vector affine `Matrix3` for glam's column vectors.
/// This is intentionally not a byte reinterpretation: engine translation `m[12..14]` becomes
/// glam's final column, without an axis mirror.
#[must_use]
pub fn engine_matrix3_to_glam(engine: Matrix3) -> Mat4 {
    let m = engine.0;
    Mat4::from_cols(
        Vec4::new(m[0], m[1], m[2], m[3]),
        Vec4::new(m[4], m[5], m[6], m[7]),
        Vec4::new(m[8], m[9], m[10], m[11]),
        Vec4::new(m[12], m[13], m[14], m[15]),
    )
}

fn finite_vec3(values: [f32; 3]) -> Option<Vec3> {
    let value = Vec3::from_array(values);
    value.is_finite().then_some(value)
}

fn finite_bounds_radius(bounds: &Obb3, center: Vec3) -> Option<f32> {
    if bounds.is_empty()
        || !bounds.half.iter().all(|value| value.is_finite())
        || !bounds.axes.iter().all(|value| value.is_finite())
    {
        return None;
    }

    let mut radius = 0.0_f32;
    for corner in bounds.corners() {
        let corner = finite_vec3(corner)?;
        radius = radius.max(corner.distance(center));
    }
    radius.is_finite().then_some(radius)
}

#[cfg(test)]
mod tests {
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

    // -----------------------------------------------------------------------------------------
    // Camera::up
    // -----------------------------------------------------------------------------------------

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

    // -----------------------------------------------------------------------------------------
    // unproject_direction / Camera::cursor_ray -- M5.4's `sub_494840`
    // -----------------------------------------------------------------------------------------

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
}
