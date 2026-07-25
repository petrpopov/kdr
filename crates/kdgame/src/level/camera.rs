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
