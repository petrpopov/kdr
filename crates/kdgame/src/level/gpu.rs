//! CPU draw preparation and the deliberately small base-texture wgpu renderer.
//!
//! File UVs already use a top-left origin, matching both the decoded texture row order and the GPU
//! convention, so neither [`GpuVertex`] preparation nor the WGSL flips V. See `prepare_draw` for
//! the corpus measurement behind that.

use super::assets::DecodedTexture;
use super::camera::{engine_matrix3_to_glam, Camera};
use super::shader::{BlendFactor, BlendMode, CullMode, MaterialState};
use crate::shell::assets::normalize_logical;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use skin_ui::scene::GpuFrame;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use vis_mesh::geometry::Obb3;
use vis_mesh::RenderPiece;
use wgpu::util::DeviceExt;

const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 7.0 / 255.0,
    g: 11.0 / 255.0,
    b: 19.0 / 255.0,
    a: 1.0,
};

/// Interleaved geometry accepted by the opaque base-texture pipeline.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// The lightmap UV set. Zeroed when the source piece carries none.
    pub lm_uv: [f32; 2],
}

/// Which floor a draw's geometry belongs to (M2.4).
///
/// `general/basis` tags every face with a floor index in its `+12` field (see `basis.rs`'s
/// `BasisFace::flags`; real range `{1, 2}` across all 32 shipped maps). Placed static objects and
/// shared-mesh instances carry no such tag at all -- the original loads them from a separate
/// per-floor `object` subtree it never reads a floor number back out of for drawing purposes --
/// so they get `Unassigned` here rather than a silent default floor, and always render regardless
/// of [`FloorVisibility`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Floor {
    /// A `general/basis` face's raw `+12` value, verbatim. Not a closed `{1, 2}` enum: modded data
    /// could ship a different value, and it still gets its own bucket and its own toggle-eligible
    /// draw rather than being folded into an existing floor.
    Numbered(u32),
    /// No floor tag (placed objects, shared-mesh instances, and the `transient/floors` fallback
    /// path taken when a level has no `general/basis` section at all).
    Unassigned,
}

/// Runtime floor visibility (M2.4 scope item 2): which [`Floor::Numbered`] draws
/// [`GpuLevel::render`] submits this frame. [`Floor::Unassigned`] draws always render. Cycled by a
/// key binding in the level scene (`crates/kdgame/src/level/scene.rs`); the port does not
/// reproduce the original's zoom-gated roof reveal (product decision,
/// `docs/superpowers/plans/2026-07-28-kdgame-m2.4-floors-and-roofs.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FloorVisibility {
    /// Every floor renders. Default.
    #[default]
    All,
    /// Only the lowest-numbered floor tag present in the level renders, plus every
    /// [`Floor::Unassigned`] draw -- the original's "roof off" ground-floor reveal.
    GroundOnly,
}

/// CPU-only draw packet. `texture` indexes [`PreparedLevel::textures`].
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedDraw {
    pub name: String,
    pub vertices: Vec<GpuVertex>,
    pub indices: Vec<u16>,
    pub texture: usize,
    /// Engine row-matrix transformed numerically into glam's column-matrix array.
    pub model: [f32; 16],
    pub uv_scale: [f32; 2],
    /// The selected material's blend/cull/alpha-test/depth/surface-flag state (M2.2), consumed by
    /// [`GpuLevel`] to key its pipeline cache and derive per-draw uniforms.
    pub state: MaterialState,
    /// Mean of the piece's local-space (pre-`model`) vertex positions, computed once here.
    /// [`GpuLevel::render`] transforms it by `model` every frame to sort the transparent bucket
    /// back-to-front against the current camera position (design doc §6/Task B6).
    pub centroid: [f32; 3],
    /// Which floor this draw belongs to (M2.4), consumed by [`GpuLevel::render`] to filter draws
    /// by [`FloorVisibility`].
    pub floor: Floor,
}

/// GPU-independent level data, safe to prepare before a device exists.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedLevel {
    /// Immutable draw packets. `Arc::make_mut` creates a new identity which invalidates an existing
    /// [`GpuLevel`] rather than allowing it to render stale buffers.
    pub draws: Arc<[PreparedDraw]>,
    /// Immutable decoded textures retained for lazy GPU creation.
    pub textures: Arc<[DecodedTexture]>,
    pub bounds: Obb3,
    /// Normalized texture identities parallel to `textures`; used for deterministic deduplication.
    pub texture_keys: Arc<[String]>,
    /// The level's baked lightmap atlas. `None` selects the base-only pipeline, which is byte
    /// identical to M2: a map with no atlas, a disabled `system.video.lightmaps`, or geometry with
    /// no second UV set all land here.
    pub lightmap: Option<Arc<DecodedTexture>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    InvalidIndexCount {
        piece: String,
        count: usize,
    },
    IndexOutOfRange {
        piece: String,
        index: u16,
        vertices: usize,
    },
    IndexCountTooLarge {
        piece: String,
        count: usize,
    },
    NonFiniteVertex {
        piece: String,
        vertex: usize,
    },
    NonFiniteTransform {
        piece: String,
    },
    NonFiniteUvScale {
        piece: String,
    },
    NonFiniteBounds,
    InvalidTexture {
        key: String,
        width: u32,
        height: u32,
        rgba_len: usize,
    },
    TextureReference {
        draw: String,
        texture: usize,
        textures: usize,
    },
    ResourceMismatch,
    /// A draw's cache key has no entry in [`GpuLevel::pipelines`] at render time. The invariant
    /// this guards ("a pipeline was built for every draw's key at create/format-change time") holds
    /// for every path in this module today; this is a defensive error rather than a panic because
    /// the crate is data-path panic-free.
    MissingPipeline {
        draw: String,
    },
    ZeroTargetSize,
    ArithmeticOverflow {
        resource: &'static str,
    },
    LimitExceeded {
        resource: &'static str,
        value: u64,
        limit: u64,
    },
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIndexCount { piece, count } => {
                write!(f, "piece {piece:?} has non-triangle index count {count}")
            }
            Self::IndexOutOfRange {
                piece,
                index,
                vertices,
            } => write!(
                f,
                "piece {piece:?} index {index} exceeds {vertices} vertices"
            ),
            Self::IndexCountTooLarge { piece, count } => write!(
                f,
                "piece {piece:?} has {count} indices, exceeding GPU range"
            ),
            Self::NonFiniteVertex { piece, vertex } => {
                write!(f, "piece {piece:?} vertex {vertex} is non-finite")
            }
            Self::NonFiniteTransform { piece } => {
                write!(f, "piece {piece:?} has a non-finite transform")
            }
            Self::NonFiniteUvScale { piece } => {
                write!(f, "piece {piece:?} has a non-finite UV scale")
            }
            Self::NonFiniteBounds => write!(f, "level bounds contain a non-finite component"),
            Self::InvalidTexture {
                key,
                width,
                height,
                rgba_len,
            } => write!(
                f,
                "texture {key:?} has invalid RGBA8 dimensions {width}x{height} ({rgba_len} bytes)"
            ),
            Self::TextureReference {
                draw,
                texture,
                textures,
            } => write!(
                f,
                "draw {draw:?} references texture {texture}, only {textures} available"
            ),
            Self::ResourceMismatch => write!(
                f,
                "prepared level differs from the GPU resources created for it"
            ),
            Self::MissingPipeline { draw } => write!(
                f,
                "draw {draw:?} has no cached pipeline for its render-state key"
            ),
            Self::ZeroTargetSize => write!(f, "cannot render into a zero-sized target"),
            Self::ArithmeticOverflow { resource } => {
                write!(f, "{resource} size arithmetic overflow")
            }
            Self::LimitExceeded {
                resource,
                value,
                limit,
            } => write!(f, "{resource} value {value} exceeds device limit {limit}"),
        }
    }
}
impl std::error::Error for GpuError {}

impl PreparedLevel {
    /// Converts renderer-neutral pieces to packets and deduplicates textures by normalized key.
    pub fn from_pieces<I, S>(pieces: I, bounds: Obb3) -> Result<Self, GpuError>
    where
        I: IntoIterator<
            Item = (
                RenderPiece,
                S,
                DecodedTexture,
                [f32; 2],
                MaterialState,
                Floor,
            ),
        >,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        for (piece, key, texture, uv_scale, state, floor) in pieces {
            let key = normalize_logical(key.as_ref());
            validate_texture(&key, &texture)?;
            let texture_index = if let Some(index) = texture_indices.get(&key) {
                *index
            } else {
                let index = textures.len();
                texture_indices.insert(key.clone(), index);
                texture_keys.push(key);
                textures.push(texture);
                index
            };
            draws.push(prepare_draw(piece, texture_index, uv_scale, state, floor)?);
        }
        let prepared = Self {
            draws: Arc::from(draws),
            textures: Arc::from(textures),
            bounds,
            texture_keys: Arc::from(texture_keys),
            lightmap: None,
        };
        prepared.validate()?;
        Ok(prepared)
    }

    /// Attach the level's baked lightmap atlas, selecting the multiply pipeline.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if the atlas buffer and its dimensions disagree.
    pub fn with_lightmap(mut self, atlas: DecodedTexture) -> Result<Self, GpuError> {
        validate_texture("__kdr_lightmap__", &atlas)?;
        self.lightmap = Some(Arc::new(atlas));
        Ok(self)
    }

    /// Validates externally assembled public packets before creating GPU resources.
    pub fn validate(&self) -> Result<(), GpuError> {
        if !self
            .bounds
            .axes
            .iter()
            .chain(self.bounds.half.iter())
            .chain(self.bounds.center.iter())
            .all(|value| value.is_finite())
        {
            return Err(GpuError::NonFiniteBounds);
        }
        if self.textures.len() != self.texture_keys.len() {
            return Err(GpuError::ResourceMismatch);
        }
        for (key, texture) in self.texture_keys.iter().zip(self.textures.iter()) {
            validate_texture(key, texture)?;
        }
        for draw in self.draws.iter() {
            if !draw.indices.len().is_multiple_of(3) {
                return Err(GpuError::InvalidIndexCount {
                    piece: draw.name.clone(),
                    count: draw.indices.len(),
                });
            }
            if draw.indices.len() > u32::MAX as usize {
                return Err(GpuError::IndexCountTooLarge {
                    piece: draw.name.clone(),
                    count: draw.indices.len(),
                });
            }
            if draw.texture >= self.textures.len() {
                return Err(GpuError::TextureReference {
                    draw: draw.name.clone(),
                    texture: draw.texture,
                    textures: self.textures.len(),
                });
            }
            if !draw.model.iter().all(|value| value.is_finite()) {
                return Err(GpuError::NonFiniteTransform {
                    piece: draw.name.clone(),
                });
            }
            if !draw.uv_scale.iter().all(|value| value.is_finite()) {
                return Err(GpuError::NonFiniteUvScale {
                    piece: draw.name.clone(),
                });
            }
            for (vertex, value) in draw.vertices.iter().enumerate() {
                if !value
                    .position
                    .iter()
                    .chain(value.uv.iter())
                    .chain(value.lm_uv.iter())
                    .all(|value| value.is_finite())
                {
                    return Err(GpuError::NonFiniteVertex {
                        piece: draw.name.clone(),
                        vertex,
                    });
                }
            }
            if let Some(index) = draw
                .indices
                .iter()
                .copied()
                .find(|index| usize::from(*index) >= draw.vertices.len())
            {
                return Err(GpuError::IndexOutOfRange {
                    piece: draw.name.clone(),
                    index,
                    vertices: draw.vertices.len(),
                });
            }
        }
        Ok(())
    }
}

fn prepare_draw(
    piece: RenderPiece,
    texture: usize,
    uv_scale: [f32; 2],
    state: MaterialState,
    floor: Floor,
) -> Result<PreparedDraw, GpuError> {
    if !piece.indices.len().is_multiple_of(3) {
        return Err(GpuError::InvalidIndexCount {
            piece: piece.name,
            count: piece.indices.len(),
        });
    }
    if piece.indices.len() > u32::MAX as usize {
        return Err(GpuError::IndexCountTooLarge {
            piece: piece.name,
            count: piece.indices.len(),
        });
    }
    if !uv_scale.iter().all(|value| value.is_finite()) {
        return Err(GpuError::NonFiniteUvScale { piece: piece.name });
    }
    let model = engine_matrix3_to_glam(piece.world).to_cols_array();
    if !model.iter().all(|value| value.is_finite()) {
        return Err(GpuError::NonFiniteTransform { piece: piece.name });
    }
    // Local-space centroid (mean vertex position), before `model` is applied. A piece with no
    // vertices has none to average, so it falls back to the origin -- and unlike a non-empty piece
    // with a bad index, this does NOT get rejected below: zero indices trivially satisfies both the
    // multiple-of-3 check and the index-in-range check (there is nothing to be out of range), so an
    // empty piece reaches a real (degenerate, zero-index) draw with an origin centroid. Harmless in
    // practice -- an empty piece draws nothing -- but the fallback is reachable, not just defensive.
    let centroid = if piece.positions.is_empty() {
        [0.0, 0.0, 0.0]
    } else {
        let mut sum = [0.0_f32; 3];
        for position in &piece.positions {
            for (axis, value) in position.0.iter().enumerate() {
                sum[axis] += *value;
            }
        }
        let count = piece.positions.len() as f32;
        [sum[0] / count, sum[1] / count, sum[2] / count]
    };
    let mut vertices = Vec::with_capacity(piece.positions.len());
    for (vertex, position) in piece.positions.iter().enumerate() {
        let position = position.0;
        // Missing/short TexCoord2 channels fall back to a zeroed UV so untextured static geometry
        // still renders (the material's base/checkerboard texel) instead of aborting the whole
        // level. Extra UVs beyond the vertex count are ignored. File V origin is flipped once here.
        // File V origin is TOP-left, matching the decoded texture's row order, so V passes through
        // unchanged. Measured on the shipped corpus: for near-vertical faces the vertex higher in
        // the world carries the SMALLER V on 5135 of 5215 h_house faces (4362/4496 cityhall,
        // 7068/8065 china_town). Both UV sets come out of the same 44-byte vertex record and agree.
        //
        // M2 flipped V here and looked right only because it also rendered the world mirrored on Z
        // (the quaternion component-order bug); the two errors cancelled. Fixing the world
        // orientation left this flip uncompensated and turned every sign upside down.
        //
        // A piece with no UV falls back to zeros so untextured geometry still renders.
        let uv = piece
            .tex_coords
            .get(vertex)
            .map(|uv| uv.0)
            .unwrap_or([0.0, 0.0]);
        let lm_uv = piece
            .lightmap_uv
            .get(vertex)
            .map(|uv| uv.0)
            .unwrap_or([0.0, 0.0]);
        if !position
            .iter()
            .chain(uv.iter())
            .chain(lm_uv.iter())
            .all(|value| value.is_finite())
        {
            return Err(GpuError::NonFiniteVertex {
                piece: piece.name,
                vertex,
            });
        }
        vertices.push(GpuVertex {
            position,
            uv,
            lm_uv,
        });
    }
    if let Some(index) = piece
        .indices
        .iter()
        .copied()
        .find(|index| usize::from(*index) >= vertices.len())
    {
        return Err(GpuError::IndexOutOfRange {
            piece: piece.name,
            index,
            vertices: vertices.len(),
        });
    }
    Ok(PreparedDraw {
        name: piece.name,
        vertices,
        indices: piece.indices,
        texture,
        model,
        uv_scale,
        state,
        centroid,
        floor,
    })
}

fn validate_texture(key: &str, texture: &DecodedTexture) -> Result<(), GpuError> {
    let expected = usize::try_from(u64::from(texture.width) * u64::from(texture.height))
        .ok()
        .and_then(|pixels| pixels.checked_mul(4));
    if texture.width == 0 || texture.height == 0 || expected != Some(texture.rgba.len()) {
        return Err(GpuError::InvalidTexture {
            key: key.to_owned(),
            width: texture.width,
            height: texture.height,
            rgba_len: texture.rgba.len(),
        });
    }
    Ok(())
}

/// Performs every device-limit and checked-size check before GPU resource creation/upload.
/// It is public so tests and future callers can reject invalid data without a GPU device.
pub fn validate_gpu_requirements(
    prepared: &PreparedLevel,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    prepared.validate()?;
    validate_target_limits(width, height, limits)?;
    require_minimum("bind groups", u64::from(limits.max_bind_groups), 3)?;
    require_minimum(
        "bindings per bind group",
        u64::from(limits.max_bindings_per_bind_group),
        if prepared.lightmap.is_some() { 4 } else { 2 },
    )?;
    require_minimum(
        "non-sampler bindings",
        u64::from(limits.max_non_sampler_bindings),
        3,
    )?;
    let maps = if prepared.lightmap.is_some() { 2 } else { 1 };
    require_minimum(
        "sampled textures per shader stage",
        u64::from(limits.max_sampled_textures_per_shader_stage),
        maps,
    )?;
    require_minimum(
        "samplers per shader stage",
        u64::from(limits.max_samplers_per_shader_stage),
        maps,
    )?;
    require_minimum(
        "uniform buffers per shader stage",
        u64::from(limits.max_uniform_buffers_per_shader_stage),
        2,
    )?;
    require_minimum("vertex buffers", u64::from(limits.max_vertex_buffers), 1)?;
    require_minimum(
        "vertex attributes",
        u64::from(limits.max_vertex_attributes),
        3,
    )?;
    require_minimum(
        "vertex buffer array stride",
        u64::from(limits.max_vertex_buffer_array_stride),
        size_of::<GpuVertex>() as u64,
    )?;
    require_minimum(
        "inter-stage shader components",
        u64::from(limits.max_inter_stage_shader_components),
        if prepared.lightmap.is_some() { 4 } else { 2 },
    )?;
    require_minimum(
        "color attachments",
        u64::from(limits.max_color_attachments),
        1,
    )?;
    require_minimum(
        "color attachment bytes per sample",
        u64::from(limits.max_color_attachment_bytes_per_sample),
        4,
    )?;
    validate_uniform_buffer_limit("camera uniform", size_of::<CameraUniform>() as u64, limits)?;
    validate_uniform_buffer_limit("draw uniform", size_of::<DrawUniform>() as u64, limits)?;
    for (key, texture) in prepared.texture_keys.iter().zip(prepared.textures.iter()) {
        validate_texture_for_limits(key, texture, limits)?;
    }
    for draw in prepared.draws.iter() {
        validate_draw_for_limits(draw, limits)?;
    }
    Ok(())
}

fn validate_target_limits(width: u32, height: u32, limits: &wgpu::Limits) -> Result<(), GpuError> {
    if width == 0 || height == 0 {
        return Err(GpuError::ZeroTargetSize);
    }
    require_limit(
        "target/depth texture width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "target/depth texture height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )
}

fn require_limit(resource: &'static str, value: u64, limit: u64) -> Result<(), GpuError> {
    if value > limit {
        Err(GpuError::LimitExceeded {
            resource,
            value,
            limit,
        })
    } else {
        Ok(())
    }
}

fn require_minimum(resource: &'static str, available: u64, required: u64) -> Result<(), GpuError> {
    if available < required {
        Err(GpuError::LimitExceeded {
            resource,
            value: required,
            limit: available,
        })
    } else {
        Ok(())
    }
}

fn checked_bytes(resource: &'static str, count: usize, stride: usize) -> Result<u64, GpuError> {
    let count = u64::try_from(count).map_err(|_| GpuError::ArithmeticOverflow { resource })?;
    let stride = u64::try_from(stride).map_err(|_| GpuError::ArithmeticOverflow { resource })?;
    count
        .checked_mul(stride)
        .ok_or(GpuError::ArithmeticOverflow { resource })
}

/// Checked RGBA8 upload stride, exposed for allocation-free validation of hostile dimensions.
pub fn rgba8_bytes_per_row(width: u32) -> Result<u32, GpuError> {
    width.checked_mul(4).ok_or(GpuError::ArithmeticOverflow {
        resource: "RGBA bytes per row",
    })
}

/// Exact allocation size of wgpu 22's `create_buffer_init`: zero remains zero; nonzero contents
/// are rounded up to `COPY_BUFFER_ALIGNMENT` and therefore allocate at least four bytes.
pub fn buffer_init_allocation_size(raw_bytes: u64) -> Result<u64, GpuError> {
    if raw_bytes == 0 {
        return Ok(0);
    }
    let alignment = wgpu::COPY_BUFFER_ALIGNMENT;
    let mask = alignment - 1;
    let aligned = raw_bytes
        .checked_add(mask)
        .ok_or(GpuError::ArithmeticOverflow {
            resource: "buffer initialization allocation",
        })?
        & !mask;
    Ok(aligned.max(alignment))
}

fn validate_buffer_init_limit(
    resource: &'static str,
    raw_bytes: u64,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    let allocated = buffer_init_allocation_size(raw_bytes)?;
    require_limit(resource, allocated, limits.max_buffer_size)
}

fn validate_uniform_buffer_limit(
    resource: &'static str,
    raw_bytes: u64,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    let allocated = buffer_init_allocation_size(raw_bytes)?;
    require_limit(resource, allocated, limits.max_buffer_size)?;
    require_limit(
        resource,
        allocated,
        u64::from(limits.max_uniform_buffer_binding_size),
    )
}

fn validate_texture_for_limits(
    key: &str,
    texture: &DecodedTexture,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    validate_texture(key, texture)?;
    require_limit(
        "texture width",
        u64::from(texture.width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "texture height",
        u64::from(texture.height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let _ = rgba8_bytes_per_row(texture.width)?;
    Ok(())
}

fn validate_draw_for_limits(draw: &PreparedDraw, limits: &wgpu::Limits) -> Result<(), GpuError> {
    let vertex_bytes = checked_bytes("vertex buffer", draw.vertices.len(), size_of::<GpuVertex>())?;
    let index_bytes = checked_bytes("index buffer", draw.indices.len(), size_of::<u16>())?;
    validate_buffer_init_limit("vertex buffer", vertex_bytes, limits)?;
    validate_buffer_init_limit("index buffer", index_bytes, limits)?;
    Ok(())
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_projection: [f32; 16],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniform {
    model: [f32; 16],
    uv_scale: [f32; 2],
    /// Fragment discards when `alpha <= alpha_ref`; `-1.0` disables the test (design doc §3).
    alpha_ref: f32,
    /// `1.0` multiplies in the sampled lightmap texel as before; `0.0` substitutes the neutral
    /// gamma-space value `0.5` instead, which the lightmap shader's `base * light * 2` formula
    /// reproduces as exactly `base` (design doc §4 -- a `nolightmap` material without a second
    /// pipeline permutation). Ignored by the non-lightmapped pipeline.
    lightmap_enable: f32,
}

struct GpuDraw {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    indices: u32,
    _uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    texture: usize,
    /// Precomputed once from the draw's [`MaterialState`] (Task B5); looked up in
    /// [`GpuLevel::pipelines`] every frame instead of recomputed.
    pipeline_key: PipelineKey,
    /// Whether this draw belongs in the back-to-front transparent pass rather than the
    /// material-grouped opaque pass (Task B6): a real alpha blend, or `surfaceparam trans`.
    transparent: bool,
    /// Which floor this draw belongs to (M2.4), filtered against [`FloorVisibility`] every frame.
    floor: Floor,
}
struct GpuTexture {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}
struct Depth {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// The subset of [`MaterialState`] that actually changes the `wgpu::RenderPipeline` (Task B5).
/// `alpha_test` is a per-draw uniform, not a pipeline permutation (design doc §3); `trans` and
/// `nonsolid` never reach the GPU. Folds [`BlendMode::ModulateOpaqueFallback`] into
/// [`PipelineBlend::Opaque`] since M2.2 draws it opaque (design doc §2's deliberate exception).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PipelineKey {
    blend: PipelineBlend,
    cull: CullMode,
    depth_write: bool,
    depth_equal: bool,
    /// The level-wide lightmap-atlas toggle that already selected between `base_texture.wgsl` and
    /// `lightmap.wgsl` pre-M2.2 (`Layouts::new`'s `lightmapped` flag); constant for one [`GpuLevel`]
    /// but kept in the key per the design doc so the cache stays correct if that ever changes.
    lightmapped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum PipelineBlend {
    Opaque,
    Blend {
        source: BlendFactor,
        destination: BlendFactor,
    },
}

fn pipeline_blend(mode: BlendMode) -> PipelineBlend {
    match mode {
        BlendMode::Opaque | BlendMode::ModulateOpaqueFallback { .. } => PipelineBlend::Opaque,
        BlendMode::Blend {
            source,
            destination,
        } => PipelineBlend::Blend {
            source,
            destination,
        },
    }
}

fn pipeline_key_for(state: &MaterialState, floor: Floor, lightmapped: bool) -> PipelineKey {
    PipelineKey {
        blend: pipeline_blend(state.blend),
        cull: effective_cull(state.cull, floor),
        depth_write: state.depth_write,
        depth_equal: state.depth_equal,
        lightmapped,
    }
}

/// `SHADER-RENDER-STATE.md`'s winding-convention corpus measurement (M2.2 A1) covers only
/// `general/basis` triangles -- [`Floor::Numbered`] draws -- and settles `front_face: Cw` there,
/// decisively (98.46% one-sided). The same measurement re-run over placed-object geometry
/// ([`Floor::Unassigned`]: static object instances and shared-mesh placements, per [`Floor`]'s own
/// doc comment) comes out 80.4% / 19.4%, short of the plan's 90/10 gate. Grouping those triangles by
/// the sign of their placement's model-matrix determinant (mirrored vs. not, see the recon doc's
/// "Object geometry" section for the measurement) does not rescue it either: mirrored placements are
/// a negligible sliver of all object triangles, and the *unmirrored* group alone still reproduces
/// almost the same 82/18 split -- so there is no single winding, per-mirror or otherwise, this port
/// can honestly apply to object geometry yet. Forcing `Cw` there would render roughly 1 in 5 object
/// triangles (crates, furniture, foliage) inside-out. The honest, conservative choice: honor a
/// material's `cull back`/`cull front` only on the geometry the measurement actually covers, and
/// leave every [`Floor::Unassigned`] draw two-sided regardless of what its material says, until a
/// later milestone re-measures winding per-mesh instead of per-corpus.
fn effective_cull(cull: CullMode, floor: Floor) -> CullMode {
    match floor {
        Floor::Numbered(_) => cull,
        Floor::Unassigned => CullMode::None,
    }
}

/// Task B6: the transparent (back-to-front) bucket is a real alpha blend or an explicit
/// `surfaceparam trans`; [`BlendMode::ModulateOpaqueFallback`] renders opaque this milestone and
/// stays in the material-grouped opaque bucket.
fn is_transparent(state: &MaterialState) -> bool {
    matches!(state.blend, BlendMode::Blend { .. }) || state.trans
}

fn wgpu_blend_factor(factor: BlendFactor) -> wgpu::BlendFactor {
    match factor {
        BlendFactor::One => wgpu::BlendFactor::One,
        BlendFactor::Zero => wgpu::BlendFactor::Zero,
        BlendFactor::SrcColor => wgpu::BlendFactor::Src,
        BlendFactor::InvSrcColor => wgpu::BlendFactor::OneMinusSrc,
        BlendFactor::SrcAlpha => wgpu::BlendFactor::SrcAlpha,
        BlendFactor::InvSrcAlpha => wgpu::BlendFactor::OneMinusSrcAlpha,
        BlendFactor::DstColor => wgpu::BlendFactor::Dst,
        BlendFactor::InvDstColor => wgpu::BlendFactor::OneMinusDst,
    }
}

/// Observable IDs used by the hermetic recreation smoke test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuStats {
    pub buffers_generation: u64,
    pub textures_generation: u64,
    pub depth_generation: u64,
    /// Counts whole-cache invalidations (surface format changes), not individual pipelines --
    /// mirrors the pre-M2.2 single-slot semantics this stat had before the cache existed.
    pub pipeline_generation: u64,
    /// Distinct `(blend, cull, depth_write, depth_compare, lightmapped)` permutations currently
    /// built for this level (Task B5). Recon `SHADER-RENDER-STATE.md` predicts well under a dozen.
    pub live_pipelines: u64,
}

/// Device-owned resources for one immutable [`PreparedLevel`].
pub struct GpuLevel {
    format: wgpu::TextureFormat,
    depth_size: (u32, u32),
    depth: Depth,
    /// One compiled module for the level's whole lifetime; every pipeline permutation reuses it.
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    /// Keyed by the per-draw render state (Task B5); rebuilt wholesale on a format change exactly
    /// like the pre-M2.2 single-slot cache did.
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// Whether the level has a lightmap atlas; recreating on a format change must preserve it.
    lightmapped: bool,
    _lightmap: Option<wgpu::Texture>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    draws: Vec<GpuDraw>,
    textures: Vec<GpuTexture>,
    /// The lowest [`Floor::Numbered`] value present in the level, if any (M2.4). This is what
    /// [`FloorVisibility::GroundOnly`] keeps: precomputed once here rather than every frame,
    /// because the draw set (and therefore the floor tags) never changes for a live [`GpuLevel`].
    ground_floor: Option<u32>,
    stats: GpuStats,
    prepared_draws: Arc<[PreparedDraw]>,
    prepared_textures: Arc<[DecodedTexture]>,
    prepared_texture_keys: Arc<[String]>,
    prepared_bounds: Obb3,
}

impl GpuLevel {
    pub fn create(frame: &GpuFrame<'_>, prepared: &PreparedLevel) -> Result<Self, GpuError> {
        let limits = frame.device.limits();
        validate_gpu_requirements(prepared, frame.width, frame.height, &limits)?;
        let lightmapped = prepared.lightmap.is_some();
        let layouts = Layouts::new(frame.device, lightmapped);
        let shader = create_shader_module(frame.device, lightmapped);
        let pipeline_layout = create_pipeline_layout(frame.device, &layouts);
        let keys: Vec<PipelineKey> = prepared
            .draws
            .iter()
            .map(|draw| pipeline_key_for(&draw.state, draw.floor, lightmapped))
            .collect();
        let pipelines = build_pipelines(
            frame.device,
            frame.format,
            &shader,
            &pipeline_layout,
            keys.iter().copied(),
        );
        let depth = create_depth(frame.device, frame.width, frame.height, &limits)?;
        let sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level repeat sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        // The atlas is one packed sheet of per-surface patches, so it must clamp rather than
        // repeat (a wrapped sample would bleed in an unrelated patch) and filter linearly, since
        // its texels are far larger on screen than a base texture's.
        let lightmap_sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level lightmap sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let lightmap_texture = prepared
            .lightmap
            .as_ref()
            .map(|atlas| create_plain_texture(frame.device, frame.queue, atlas, &limits))
            .transpose()?;
        let lightmap_view = lightmap_texture
            .as_ref()
            .map(|texture| texture.create_view(&Default::default()));
        let lightmap_binding = lightmap_view.as_ref().map(|view| LightmapBinding {
            view,
            sampler: &lightmap_sampler,
        });
        let textures = prepared
            .textures
            .iter()
            .map(|texture| {
                create_texture(
                    frame.device,
                    frame.queue,
                    texture,
                    &sampler,
                    &layouts.texture,
                    &limits,
                    lightmap_binding.as_ref(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let camera_buffer = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("level camera"),
                contents: bytemuck::bytes_of(&CameraUniform::zeroed()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let camera_bind_group = frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("level camera"),
            layout: &layouts.camera,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let draws = prepared
            .draws
            .iter()
            .map(|draw| create_draw(frame.device, draw, &layouts.draw, &limits, lightmapped))
            .collect::<Result<Vec<_>, _>>()?;
        let live_pipelines = pipelines.len() as u64;
        let ground_floor = prepared
            .draws
            .iter()
            .filter_map(|draw| match draw.floor {
                Floor::Numbered(number) => Some(number),
                Floor::Unassigned => None,
            })
            .min();
        Ok(Self {
            format: frame.format,
            depth_size: (frame.width, frame.height),
            depth,
            shader,
            pipeline_layout,
            pipelines,
            lightmapped,
            _lightmap: lightmap_texture,
            camera_buffer,
            camera_bind_group,
            draws,
            textures,
            ground_floor,
            prepared_draws: Arc::clone(&prepared.draws),
            prepared_textures: Arc::clone(&prepared.textures),
            prepared_texture_keys: Arc::clone(&prepared.texture_keys),
            prepared_bounds: prepared.bounds,
            stats: GpuStats {
                buffers_generation: 1,
                textures_generation: 1,
                depth_generation: 1,
                pipeline_generation: 1,
                live_pipelines,
            },
        })
    }

    pub fn render(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
    ) -> Result<(), GpuError> {
        let limits = frame.device.limits();
        // Per-frame identity is collision-free and O(1): immutable Arc snapshots must be the same
        // allocations, and bounds is a small exact value. Full packet validation is create-time.
        validate_target_limits(frame.width, frame.height, &limits)?;
        if !Arc::ptr_eq(&self.prepared_draws, &prepared.draws)
            || !Arc::ptr_eq(&self.prepared_textures, &prepared.textures)
            || !Arc::ptr_eq(&self.prepared_texture_keys, &prepared.texture_keys)
            || self.prepared_bounds != prepared.bounds
            || self.lightmapped != prepared.lightmap.is_some()
        {
            return Err(GpuError::ResourceMismatch);
        }
        if self.depth_size != (frame.width, frame.height) {
            self.depth = create_depth(frame.device, frame.width, frame.height, &limits)?;
            self.depth_size = (frame.width, frame.height);
            self.stats.depth_generation = self.stats.depth_generation.saturating_add(1);
        }
        if self.format != frame.format {
            // Every pipeline permutation is keyed off the surface format, so a format change
            // invalidates the whole cache at once, exactly like the pre-M2.2 single-slot cache did.
            // The cached layouts/shader/pipeline_layout are reused, so every existing bind group
            // stays compatible.
            let keys: Vec<PipelineKey> = self.draws.iter().map(|draw| draw.pipeline_key).collect();
            self.pipelines = build_pipelines(
                frame.device,
                frame.format,
                &self.shader,
                &self.pipeline_layout,
                keys.into_iter(),
            );
            self.format = frame.format;
            self.stats.pipeline_generation = self.stats.pipeline_generation.saturating_add(1);
            self.stats.live_pipelines = self.pipelines.len() as u64;
        }
        let aspect = frame.width as f32 / frame.height as f32;
        frame.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform {
                view_projection: camera.view_projection_matrix(aspect).to_cols_array(),
            }),
        );
        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("level base-texture pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: frame.color,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(CLEAR_COLOR),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        // Task B6: opaque draws first in the existing material-grouped order, then the
        // transparent bucket sorted back-to-front by distance from the camera to the draw's
        // world-space centroid, recomputed every frame since the camera moves. M2.4 filters both
        // buckets by `floors` first.
        for index in self.draw_order(prepared, camera, floors) {
            let draw = &self.draws[index];
            // Invariant: a pipeline was built for every draw's key at create/format-change time
            // (`build_pipelines` is always fed `self.draws.iter().map(|draw| draw.pipeline_key)` or
            // its `PreparedLevel`-derived equivalent). Holds today; returned as a [`GpuError`]
            // rather than a panic/`expect` because this crate stays panic-free on data paths.
            let Some(pipeline) = self.pipelines.get(&draw.pipeline_key) else {
                return Err(GpuError::MissingPipeline {
                    draw: prepared.draws[index].name.clone(),
                });
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &self.textures[draw.texture].bind_group, &[]);
            pass.set_bind_group(2, &draw.bind_group, &[]);
            pass.set_vertex_buffer(0, draw.vertex.slice(..));
            pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..draw.indices, 0, 0..1);
        }
        Ok(())
    }
    #[must_use]
    pub const fn stats(&self) -> GpuStats {
        self.stats
    }

    /// Opaque draw indices in their existing material-grouped order, followed by the transparent
    /// bucket's indices sorted farthest-from-camera first (Task B6), after filtering both buckets
    /// by `floors` (M2.4). `prepared.draws` is guaranteed index-parallel to `self.draws` by the
    /// `Arc::ptr_eq` identity check earlier in `render`.
    fn draw_order(
        &self,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
    ) -> Vec<usize> {
        let mut opaque = Vec::with_capacity(self.draws.len());
        let mut transparent: Vec<(usize, f32)> = Vec::new();
        let camera_position = camera.position();
        for (index, draw) in self.draws.iter().enumerate() {
            if !self.floor_visible(draw.floor, floors) {
                continue;
            }
            if draw.transparent {
                let model = Mat4::from_cols_array(&prepared.draws[index].model);
                let centroid = Vec3::from_array(prepared.draws[index].centroid);
                let world_centroid = model.transform_point3(centroid);
                transparent.push((index, world_centroid.distance_squared(camera_position)));
            } else {
                opaque.push(index);
            }
        }
        // Farthest first: every distance is a squared Euclidean norm of finite, validated
        // coordinates, so it is never NaN and `total_cmp` is exact and total here.
        transparent.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        opaque.extend(transparent.into_iter().map(|(index, _)| index));
        opaque
    }

    /// [`Floor::Unassigned`] always renders. [`FloorVisibility::GroundOnly`] keeps only the
    /// level's lowest [`Floor::Numbered`] value (`self.ground_floor`) -- the original's "roof off"
    /// state -- and hides every other numbered floor. A level with no numbered floor at all (the
    /// `transient/floors` fallback path) has `ground_floor == None`, so `GroundOnly` degrades to
    /// showing nothing numbered rather than picking an arbitrary one.
    fn floor_visible(&self, floor: Floor, floors: FloorVisibility) -> bool {
        match (floors, floor) {
            (FloorVisibility::All, _) | (_, Floor::Unassigned) => true,
            (FloorVisibility::GroundOnly, Floor::Numbered(number)) => {
                Some(number) == self.ground_floor
            }
        }
    }
}

struct Layouts {
    camera: wgpu::BindGroupLayout,
    texture: wgpu::BindGroupLayout,
    draw: wgpu::BindGroupLayout,
}
impl Layouts {
    /// `lightmapped` adds the atlas texture + sampler to the per-base-texture group, so the
    /// multiply shader reaches both maps without a fourth bind group.
    fn new(device: &wgpu::Device, lightmapped: bool) -> Self {
        let camera = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level camera layout"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX)],
        });
        let mut texture_entries = vec![texture_entry(0), sampler_entry(1)];
        if lightmapped {
            texture_entries.push(texture_entry(2));
            texture_entries.push(sampler_entry(3));
        }
        let texture = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level texture layout"),
            entries: &texture_entries,
        });
        // M2.2: the fragment shader now also reads `draw.alpha_ref`/`draw.lightmap_enable`.
        let draw = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level draw layout"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        Self {
            camera,
            texture,
            draw,
        }
    }
}
fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}
fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// The atlas view + sampler appended to every base-texture bind group when lightmaps are active.
struct LightmapBinding<'a> {
    view: &'a wgpu::TextureView,
    sampler: &'a wgpu::Sampler,
}

fn create_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    decoded: &DecodedTexture,
    sampler: &wgpu::Sampler,
    layout: &wgpu::BindGroupLayout,
    limits: &wgpu::Limits,
    lightmap: Option<&LightmapBinding<'_>>,
) -> Result<GpuTexture, GpuError> {
    validate_texture_for_limits("GPU texture", decoded, limits)?;
    let bytes_per_row = rgba8_bytes_per_row(decoded.width)?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level RGBA8 texture"),
        size: wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(decoded.height),
        },
        wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&Default::default());
    let mut entries = vec![
        wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&view),
        },
        wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Sampler(sampler),
        },
    ];
    if let Some(lightmap) = lightmap {
        entries.push(wgpu::BindGroupEntry {
            binding: 2,
            resource: wgpu::BindingResource::TextureView(lightmap.view),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::Sampler(lightmap.sampler),
        });
    }
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level texture"),
        layout,
        entries: &entries,
    });
    Ok(GpuTexture {
        _texture: texture,
        bind_group,
    })
}
/// Upload a decoded texture with no bind group of its own; the atlas is referenced by every
/// base-texture bind group instead.
fn create_plain_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    decoded: &DecodedTexture,
    limits: &wgpu::Limits,
) -> Result<wgpu::Texture, GpuError> {
    validate_texture_for_limits("lightmap atlas", decoded, limits)?;
    let bytes_per_row = rgba8_bytes_per_row(decoded.width)?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level lightmap atlas"),
        size: wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(decoded.height),
        },
        wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
    );
    Ok(texture)
}

fn create_draw(
    device: &wgpu::Device,
    draw: &PreparedDraw,
    layout: &wgpu::BindGroupLayout,
    limits: &wgpu::Limits,
    lightmapped: bool,
) -> Result<GpuDraw, GpuError> {
    validate_draw_for_limits(draw, limits)?;
    let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level vertices"),
        contents: bytemuck::cast_slice(&draw.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level indices"),
        contents: bytemuck::cast_slice(&draw.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level draw transform"),
        contents: bytemuck::bytes_of(&DrawUniform {
            model: draw.model,
            uv_scale: draw.uv_scale,
            // Design doc §3: no alphaFunc, or an unmodeled spelling, disables the discard.
            alpha_ref: draw.state.alpha_test.unwrap_or(-1.0),
            // Design doc §4: `nolightmap` feeds the neutral gamma-space value instead of adding a
            // second pipeline permutation. Ignored by the non-lightmapped pipeline's shader.
            lightmap_enable: if draw.state.lightmapped { 1.0 } else { 0.0 },
        }),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level draw transform"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }],
    });
    Ok(GpuDraw {
        vertex,
        index,
        indices: draw.indices.len() as u32,
        _uniform: uniform,
        bind_group,
        texture: draw.texture,
        pipeline_key: pipeline_key_for(&draw.state, draw.floor, lightmapped),
        transparent: is_transparent(&draw.state),
        floor: draw.floor,
    })
}
fn create_depth(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<Depth, GpuError> {
    require_limit(
        "depth texture width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "depth texture height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Ok(Depth {
        _texture: texture,
        view,
    })
}
fn create_shader_module(device: &wgpu::Device, lightmapped: bool) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("level base texture"),
        source: wgpu::ShaderSource::Wgsl(if lightmapped {
            include_str!("lightmap.wgsl").into()
        } else {
            include_str!("base_texture.wgsl").into()
        }),
    })
}

fn create_pipeline_layout(device: &wgpu::Device, layouts: &Layouts) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("level base texture"),
        bind_group_layouts: &[&layouts.camera, &layouts.texture, &layouts.draw],
        push_constant_ranges: &[],
    })
}

/// Builds one pipeline per distinct key in `keys`, deduplicating (Task B5). Called both at
/// [`GpuLevel::create`] and again, wholesale, whenever the surface format changes.
fn build_pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    keys: impl Iterator<Item = PipelineKey>,
) -> HashMap<PipelineKey, wgpu::RenderPipeline> {
    let mut pipelines = HashMap::new();
    for key in keys {
        pipelines.entry(key).or_insert_with(|| {
            create_pipeline_variant(device, format, shader, pipeline_layout, key)
        });
    }
    pipelines
}

/// One `(blend, cull, depth_write, depth_compare)` permutation of the level base-texture pipeline
/// (Task B5). Recon `SHADER-RENDER-STATE.md`'s corpus measurement settles `front_face: Cw` and the
/// two-sided (`cull_mode: None`) default; `key.cull`/`key.blend` only diverge from that default for
/// an explicit `cull back` or a real alpha blend on the geometry the measurement covers. `key.cull`
/// arrives here already resolved by [`effective_cull`], which forces `CullMode::None` for
/// [`Floor::Unassigned`] draws regardless of their material -- see its doc comment for why.
fn create_pipeline_variant(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    key: PipelineKey,
) -> wgpu::RenderPipeline {
    let blend = match key.blend {
        PipelineBlend::Opaque => Some(wgpu::BlendState::REPLACE),
        PipelineBlend::Blend {
            source,
            destination,
        } => {
            let component = wgpu::BlendComponent {
                src_factor: wgpu_blend_factor(source),
                dst_factor: wgpu_blend_factor(destination),
                operation: wgpu::BlendOperation::Add,
            };
            Some(wgpu::BlendState {
                color: component,
                alpha: component,
            })
        }
    };
    let cull_mode = match key.cull {
        CullMode::None => None,
        CullMode::Back => Some(wgpu::Face::Back),
        CullMode::Front => Some(wgpu::Face::Front),
    };
    let depth_compare = if key.depth_equal {
        wgpu::CompareFunction::Equal
    } else {
        wgpu::CompareFunction::Less
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("level base texture"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // Settled by corpus measurement, not lore: `SHADER-RENDER-STATE.md`'s "Winding
            // convention" section -- but that measurement covers only `general/basis` triangles
            // (98.46% one-sided there). A `general/basis` triangle viewed from its own stored-normal
            // outward side is clockwise on screen in this port's actual camera/projection pipeline
            // 99.998% of the time, so `Cw` is front-facing for that geometry. It is applied to every
            // draw's pipeline uniformly (there is only one `front_face` per render pass), but
            // `effective_cull` keeps it from doing anything to placed-object (`Floor::Unassigned`)
            // draws -- their material's `cull` is forced off before it ever reaches `key.cull` here,
            // since the same measurement re-run on that geometry misses the plan's 90/10 gate (see
            // `effective_cull`'s doc comment).
            front_face: wgpu::FrontFace::Cw,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: key.depth_write,
            depth_compare,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}
