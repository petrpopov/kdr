//! CPU draw preparation and the deliberately small base-texture wgpu renderer.
//!
//! File UVs already use a top-left origin, matching both the decoded texture row order and the GPU
//! convention, so neither [`GpuVertex`] preparation nor the WGSL flips V. See `prepare_draw` for
//! the corpus measurement behind that.

use super::assets::DecodedTexture;
use super::camera::{engine_matrix3_to_glam, Camera};
use super::shader::MaterialState;
use crate::shell::assets::normalize_logical;
use bytemuck::{Pod, Zeroable};
use skin_ui::scene::GpuFrame;
use std::collections::BTreeMap;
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
    /// The selected material's blend/cull/alpha-test/depth/surface-flag state (M2.2). Not yet
    /// consumed by the single fixed pipeline this file builds; carried through so the M2.2 GPU
    /// milestone can key a pipeline cache on it without another pass over `scene.rs`.
    pub state: MaterialState,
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
        I: IntoIterator<Item = (RenderPiece, S, DecodedTexture, [f32; 2], MaterialState)>,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        for (piece, key, texture, uv_scale, state) in pieces {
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
            draws.push(prepare_draw(piece, texture_index, uv_scale, state)?);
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
    padding: [f32; 2],
}

struct GpuDraw {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    indices: u32,
    _uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    texture: usize,
}
struct GpuTexture {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}
struct Depth {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// Observable IDs used by the hermetic recreation smoke test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuStats {
    pub buffers_generation: u64,
    pub textures_generation: u64,
    pub depth_generation: u64,
    pub pipeline_generation: u64,
}

/// Device-owned resources for one immutable [`PreparedLevel`].
pub struct GpuLevel {
    format: wgpu::TextureFormat,
    depth_size: (u32, u32),
    depth: Depth,
    pipeline: wgpu::RenderPipeline,
    /// Whether `pipeline` is the multiply variant; recreating on a format change must preserve it.
    lightmapped: bool,
    _lightmap: Option<wgpu::Texture>,
    layouts: Layouts,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    draws: Vec<GpuDraw>,
    textures: Vec<GpuTexture>,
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
        let pipeline = create_pipeline(frame.device, frame.format, &layouts, lightmapped);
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
            .map(|draw| create_draw(frame.device, draw, &layouts.draw, &limits))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            format: frame.format,
            depth_size: (frame.width, frame.height),
            depth,
            pipeline,
            lightmapped,
            _lightmap: lightmap_texture,
            layouts,
            camera_buffer,
            camera_bind_group,
            draws,
            textures,
            prepared_draws: Arc::clone(&prepared.draws),
            prepared_textures: Arc::clone(&prepared.textures),
            prepared_texture_keys: Arc::clone(&prepared.texture_keys),
            prepared_bounds: prepared.bounds,
            stats: GpuStats {
                buffers_generation: 1,
                textures_generation: 1,
                depth_generation: 1,
                pipeline_generation: 1,
            },
        })
    }

    pub fn render(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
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
            self.pipeline =
                create_pipeline(frame.device, frame.format, &self.layouts, self.lightmapped);
            // The cached layouts are reused, so every existing bind group stays compatible.
            self.format = frame.format;
            self.stats.pipeline_generation = self.stats.pipeline_generation.saturating_add(1);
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        for draw in &self.draws {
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
        let draw = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level draw layout"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX)],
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
            padding: [0.0; 2],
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
fn create_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    layouts: &Layouts,
    lightmapped: bool,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("level base texture"),
        source: wgpu::ShaderSource::Wgsl(if lightmapped {
            include_str!("lightmap.wgsl").into()
        } else {
            include_str!("base_texture.wgsl").into()
        }),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("level base texture"),
        bind_group_layouts: &[&layouts.camera, &layouts.texture, &layouts.draw],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("level base texture"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}
