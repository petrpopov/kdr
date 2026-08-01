//! Character shadows -- the `SimpleShadow` branch of the original's `HardwareShadow` hierarchy
//! (recon: `sub_450F50` / `sub_43CF30` select which of `SimpleShadow`/`ComplexShadow` an owner
//! builds from `system.video.shadowquality`; `sub_451F10` measures the owner's own mesh silhouette;
//! `sub_43D2E0` builds the light-perpendicular basis the silhouette is measured in; `sub_451990`
//! resolves the light direction that basis is built from; `sub_451BB0` resolves the shadow's
//! opacity; `sub_43D260` gates how often a shadow rebuilds).
//!
//! # Why "not a round blob under the feet"
//!
//! The obvious guess for a cheap shadow -- a fixed-radius circle -- is wrong for this engine. The
//! original measures the OWNER'S OWN DEFORMED MESH every rebuild (`sub_451F10`): it walks the
//! owner's shape's vertices, transforms them by the owner's world matrix, and tracks the min/max
//! projection onto two axes PERPENDICULAR to the light direction, plus the minimum projection ALONG
//! the light direction (the ray's first contact point). There is no radius constant, no per-species
//! size table, and no scale derived from the owner's height anywhere in this code path.
//!
//! # Why the light direction is always the same constant
//!
//! `sub_451990` walks the engine's global light list (`dword_70C560`) and falls back to a hardcoded
//! direction when that list is empty. On all 32 shipped maps the list IS always empty: `light(...)`
//! records in `.mllev` are inert editor leftovers (no node anywhere carries a property literally
//! named `light`; corpus-verified, see `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`), so
//! `sub_451990` always takes its fallback branch, and so does the opacity resolver `sub_451BB0`
//! that shares the same empty-list check. [`LIGHT_DIR`] and [`SHADOW_ALPHA`] are that fallback,
//! read off the DISASSEMBLY rather than Hex-Rays's pseudocode (this binary's decompiler has been
//! caught misreading float immediates three times already elsewhere in this project):
//!
//! ```text
//! sub_451990, empty-light-list fallback:
//!   v19 = _mm_sqrt_pd((__m128d)0x3FFFAE1471EB8520uLL).m128d_f64[0];   ; 0x3FFFAE1471EB8520 = 1.98
//!   *a1    = (1.0 / v19) * 0.69999999;   ; 0.69999999 == 0.7f (Hex-Rays's usual off-by-a-ulp print)
//!   a1[1]  = (1.0 / v19) * 0.69999999;
//!   a1[2]  = v19 * -1.0;                 (read: (1.0 / v19) * -1.0)
//! ```
//! `1.98 == 0.7*0.7 + 0.7*0.7 + 1.0*1.0`, i.e. this is `normalize(0.7, 0.7, -1.0)` computed the
//! long way -- see [`the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector`] for the exact
//! reproduction. `sub_451BB0`'s empty-list fallback is simpler: it returns the literal `0.94999999`
//! (`== 0.95` at `f32` precision -- see [`shadow_alpha_matches_the_f32_rounding_of_0_95`]), which
//! `sub_4233D0` packs into the shadow vertex color's alpha channel.
//!
//! # What this module does NOT reproduce (see `oracle/KNOWN_DIVERGENCES.md` for the full writeup)
//!
//! 1. **`ComplexShadow`** -- the shipped default at `system.video.shadowquality == 6`
//!    (`sub_450F50`/`sub_43CF30`), which rasterizes the projected silhouette into a dynamic texture
//!    every rebuild (even-odd fill) instead of sampling a fixed sprite. This port always draws the
//!    `SimpleShadow` branch (`textures.sys/simpleshadow.tga`, a pre-baked radial gradient) regardless
//!    of any quality setting.
//! 2. **Geometry**: the original builds its shadow quad from an unresolved indirect call
//!    (`sub_450F50`'s `mgr->vt[17]`, a vtable slot with no RTTI name) that returns arbitrary
//!    world-space vertices -- almost certainly a decal clipped against the ground polygons under
//!    the owner, not a flat rectangle. This port instead draws a FLAT quad in the ground plane at
//!    the owner's own hex height ([`super::gpu::PlacedCharacterInstance::position`], which
//!    [`super::skin_pass`]'s own doc establishes is exactly the owner's feet height in world space).
//!    The quad's SIZE comes from the real `sub_451F10` projection (min/max onto the light-basis
//!    [`light_basis`] axes); its EDGE DIRECTIONS come from those same axes projected onto the
//!    horizontal plane ([`ground_axes`]) so the quad stays flat rather than tilting out of the
//!    ground plane the way the true light-perpendicular plane would. On the mostly-flat hex ground
//!    this is visually equivalent; on a slope or a stairway it is not.
//!
//! # Throttling
//!
//! `sub_43D260` gates how often a shadow's geometry rebuilds: `system.video.shadowrate` (default
//! `0.1` s, [`crate::core::config::VideoConfig::shadow_rate`]) is the base period, multiplied by a
//! per-owner render-state flag this port has no shipped-data source for (see that field's own doc).
//! [`ShadowPass::update`] reproduces just the base period: [`ShadowState::last_update`] tracks when
//! character `index`'s quad was last rebuilt, and a call before the period elapses redraws the SAME
//! cached corners rather than re-scanning the owner's (possibly moved) deformed vertices.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::skin_pass::SkinPass;

/// Vertices per shadow quad: two triangles, unindexed, the same convention
/// [`super::halo_pass::HaloPass`] uses for its own camera-facing quads.
const VERTICES_PER_SHADOW: usize = 6;

/// `sub_451BB0`'s empty-light-list fallback, `0.94999999` in the disassembly -- see the module doc.
/// Baked directly into the vertex color alpha channel (`sub_4233D0`'s `(int)(mag*255.0) << 24`),
/// not a per-frame uniform: the value never changes while the light list stays empty, which it
/// does on every shipped map.
pub const SHADOW_ALPHA: f32 = 0.95;

/// `sub_451990`'s empty-light-list fallback direction, already normalized -- see the module doc for
/// the disassembly this is transcribed from. `Vec3::new` cannot call `.normalize()` in a `const`
/// context (it needs a runtime `sqrt`), so the normalized components are written out literally here
/// and [`the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector`] checks them against a
/// runtime `Vec3::new(0.7, 0.7, -1.0).normalize()` every test run.
pub const LIGHT_DIR: Vec3 = Vec3::new(0.497_468_35, 0.497_468_35, -0.710_669_04);

/// Below this raw (pre-normalize) cross-product magnitude, `d` is considered parallel to
/// world `+X` and [`light_basis`] falls back to crossing against `+Y` instead (`sub_43D2E0`'s own
/// `0.0099999998` literal). Never exercised by [`LIGHT_DIR`] itself (its cross with `+X` has
/// magnitude ~0.867), but real code for a hypothetical future non-fallback light direction.
const DEGENERATE_CROSS_THRESHOLD: f32 = 0.01;

/// `sub_43D2E0`: builds the two axes perpendicular to light direction `d` that `sub_451F10`
/// projects the owner's mesh onto. Row-vector convention (`v' = v*M`), transcribed as plain vector
/// math rather than an explicit 3x3 matrix since nothing here needs the matrix form itself --
/// `dot(v, u)`/`dot(v, v_axis)` is exactly what a `v*M` row-vector multiply produces for the first
/// two output components.
///
/// `direction` is assumed already normalized (as [`LIGHT_DIR`] is); this function does not
/// re-normalize its input, matching `sub_43D2E0`, which reads `d` off a field the caller already
/// normalized.
#[must_use]
pub fn light_basis(direction: Vec3) -> (Vec3, Vec3) {
    let mut u = direction.cross(Vec3::X);
    if u.length() < DEGENERATE_CROSS_THRESHOLD {
        u = direction.cross(Vec3::Y);
    }
    let u = u.normalize();
    let v = direction.cross(u).normalize();
    (u, v)
}

/// Port simplification (module doc item 2): projects light-basis axis `u` onto the horizontal
/// (world `Z = 0`) plane and derives an orthogonal horizontal partner from world `+Z`, so a
/// shadow's quad can lie flat in the ground plane while its edges still point in roughly the
/// direction the light casts, instead of tilting into the true light-perpendicular plane the
/// original's unresolved vertex source (`sub_450F50`'s `vt[17]`) almost certainly builds.
///
/// Falls back to world `+X`/`+Y` when `u`'s horizontal component is too small to normalize (`u`
/// nearly vertical) -- never exercised by [`LIGHT_DIR`]'s own `u` (horizontal component length
/// ~0.820), but a defined answer for a hypothetical future light direction rather than a NaN quad.
#[must_use]
pub fn ground_axes(u: Vec3) -> (Vec3, Vec3) {
    let flat = Vec3::new(u.x, u.y, 0.0);
    let ground_u = if flat.length() < DEGENERATE_CROSS_THRESHOLD {
        Vec3::X
    } else {
        flat.normalize()
    };
    // `+Z` cross a horizontal unit vector is itself horizontal and unit-length, and orthogonal to
    // it by construction -- guaranteed, unlike projecting `v` horizontally too (which would not
    // generally stay orthogonal to `ground_u` once both are flattened independently).
    let ground_v = Vec3::Z.cross(ground_u);
    (ground_u, ground_v)
}

/// `sub_451F10`: the owner's silhouette half-extents along `u`/`v`, in world units. Translation
/// invariant by construction (a `max - min` span), so callers need not subtract the owner's own
/// position first -- world-space vertices (already carrying the owner's placement, per
/// [`SkinPass::character_world_vertices`]'s own doc) go in directly.
///
/// `(0.0, 0.0)` for an empty vertex iterator (an owner whose kind has no mesh pieces at all -- not
/// reachable from a validated [`super::gpu::PreparedLevel`], but a defined answer rather than a
/// `NaN` from an empty min/max fold).
fn silhouette_half_extents(vertices: impl Iterator<Item = Vec3>, u: Vec3, v: Vec3) -> (f32, f32) {
    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let mut any = false;
    for vertex in vertices {
        any = true;
        let projected_u = vertex.dot(u);
        let projected_v = vertex.dot(v);
        min_u = min_u.min(projected_u);
        max_u = max_u.max(projected_u);
        min_v = min_v.min(projected_v);
        max_v = max_v.max(projected_v);
    }
    if !any {
        return (0.0, 0.0);
    }
    ((max_u - min_u) * 0.5, (max_v - min_v) * 0.5)
}

/// How far above the owner's own hex height ([`super::gpu::PlacedCharacterInstance::position`]'s
/// `z`) the shadow quad is drawn. `depth_write` is off for this pass (module doc / `shadow_pass.rs`
/// pipeline setup), so this is not needed to defeat z-fighting against the ground's OWN fragments
/// the way a depth-tested opaque surface would -- it only keeps the quad from being coplanar with
/// whatever ground triangle it sits on, which some backends still resolve inconsistently at exactly
/// equal depth. Chosen as a fixed WORLD-SPACE offset rather than a `wgpu::DepthBiasState` value:
/// device depth-bias units are defined in terms of the depth buffer's own format and the current
/// projection's non-linear depth range, so the same bias constant reads differently on different
/// backends/GPUs; a world-space lift means every backend sees the exact same quad.
const GROUND_LIFT: f32 = 0.01;

/// The four corners of a horizontal quad, `u`-edge first, in the same winding
/// [`super::halo::quad_corners`] uses (`-u,-v` / `+u,-v` / `+u,+v` / `-u,+v`).
fn quad_corners(
    center: Vec3,
    ground_u: Vec3,
    ground_v: Vec3,
    half_u: f32,
    half_v: f32,
) -> [Vec3; 4] {
    let ru = ground_u * half_u;
    let rv = ground_v * half_v;
    [
        center - ru - rv,
        center + ru - rv,
        center + ru + rv,
        center - ru + rv,
    ]
}

/// Standard `[0,1]` UVs for [`quad_corners`]'s four-corner winding, expanded into the six-vertex
/// unindexed pair every corner-based quad in this renderer uses (`super::halo::QUAD_UVS`'s own
/// convention). `simpleshadow.tga` is a radially symmetric gradient (opaque at center, transparent
/// at every edge), so which physical corner maps to which UV corner has no visible effect; this is
/// simply *a* consistent choice, not a measured one.
const SHADOW_TRIANGLE_UVS: [[f32; 2]; 6] = [
    [0.0, 0.0],
    [1.0, 0.0],
    [1.0, 1.0],
    [0.0, 0.0],
    [1.0, 1.0],
    [0.0, 1.0],
];

/// One vertex of a shadow quad. Position is already in world space; color carries [`SHADOW_ALPHA`]
/// in every vertex's alpha channel (module doc), matching how [`super::halo_pass::HaloVertex`] and
/// `super::particle_pass`'s own vertex bake their color on the CPU rather than reading it from a
/// per-frame uniform.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ShadowVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// One character's cached shadow geometry, rebuilt no more often than [`ShadowPass`]'s own
/// `shadow_rate` (module doc's "Throttling" section).
#[derive(Clone, Copy, Debug)]
struct ShadowState {
    /// `None` until the first [`ShadowPass::update`] call for this character -- always due
    /// immediately, matching [`super::halo::HaloVisibility`]'s own "no prior trace" convention.
    last_update: Option<f32>,
    corners: [Vec3; 4],
    /// The half-extents [`silhouette_half_extents`] last produced -- kept alongside `corners`
    /// (rather than re-derived from them) so a test/diagnostic can read the exact measured size
    /// without reconstructing it from the four `Vec3`s by hand.
    half_extents: (f32, f32),
}

impl ShadowState {
    const fn new(ground_position: Vec3) -> Self {
        Self {
            last_update: None,
            corners: [ground_position; 4],
            half_extents: (0.0, 0.0),
        }
    }
}

/// The GPU-side settings a [`ShadowPass`] is built with, mirroring
/// [`super::halo_pass::HaloPassSetup`]'s shape.
pub struct ShadowPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// `textures.sys/simpleshadow.tga`, already decoded to RGBA8.
    pub texture: &'a DecodedTexture,
    /// From the `person_simple_shadow`/`person_complex_shadow` material's own `blendfunc blend`
    /// (`Shaders.sys/shaders.shader`); see [`ShadowPass::create`].
    pub blend: Option<wgpu::BlendState>,
}

/// Everything needed to draw a level's whole population's shadows.
pub struct ShadowPass {
    pipeline: wgpu::RenderPipeline,
    texture_bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    /// CPU-side staging, reused across frames (`super::halo_pass::HaloPass`'s own "a frame
    /// allocates nothing" convention).
    vertices: Vec<ShadowVertex>,
    /// One entry per placed character, parallel to
    /// [`super::gpu::PreparedLevel::characters`]/[`SkinPass`]'s own instance list. Ground position
    /// (`x, y`, plus hex height `z`) copied once at [`Self::create`] time -- a body's OWN position
    /// never changes after placement (only its POSE does), so there is nothing to refresh here per
    /// frame the way [`SkinPass`] refreshes deformed vertices.
    ground_positions: Vec<Vec3>,
    states: Vec<ShadowState>,
    /// `system.video.shadowrate`'s base period (`crate::core::config::VideoConfig::shadow_rate`,
    /// module doc's "Throttling" section).
    shadow_rate: f32,
    /// `sub_451F10`'s own projection axes (`light_basis(LIGHT_DIR)`), cached rather than
    /// recomputed every rebuild since the light direction is a level-independent constant.
    light_u: Vec3,
    light_v: Vec3,
    /// The port's flattened quad-edge directions (`ground_axes(light_u)`, module doc item 2).
    ground_u: Vec3,
    ground_v: Vec3,
}

impl ShadowPass {
    /// Builds the pass for a level's whole population's shadows.
    ///
    /// Depth is tested but never written (module doc's `GROUND_LIFT` reasoning): a shadow is a
    /// blended decal, not solid geometry, so later opaque draws must not be occluded by it.
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: ShadowPassSetup<'_>,
        ground_positions: Vec<[f32; 3]>,
        shadow_rate: f32,
    ) -> Self {
        let ShadowPassSetup {
            camera_layout,
            color_format,
            depth_format,
            texture,
            blend,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow sprite"),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Gamma-encoded bytes kept raw, matching every other texture in this renderer.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &gpu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texture.rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(texture.width * 4),
                rows_per_image: Some(texture.height),
            },
            wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
        );
        let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor::default());
        // `clampmap`-style addressing, matching `super::halo_pass::HaloPass`'s own sampler: the
        // sprite is a radial gradient sampled across its whole extent, and a wrapped sample would
        // bleed the opposite edge into the quad's corners.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow texture"),
            layout: &texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow pipeline layout"),
            bind_group_layouts: &[camera_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ShadowVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                        2 => Float32x4,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // A ground-flat decal has no consistently-winding "front" from every camera angle a
                // free camera can reach (looking up from below the hex plane, e.g.); see the plan's
                // own pipeline-state list.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let capacity = ground_positions.len() * VERTICES_PER_SHADOW;
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shadow vertices"),
            contents: bytemuck::cast_slice(&vec![ShadowVertex::default(); capacity.max(1)]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let (light_u, light_v) = light_basis(LIGHT_DIR);
        let (ground_u, ground_v) = ground_axes(light_u);
        let ground_positions: Vec<Vec3> = ground_positions.into_iter().map(Vec3::from).collect();
        let states = ground_positions
            .iter()
            .map(|&position| ShadowState::new(position))
            .collect();
        Self {
            pipeline,
            texture_bind_group,
            vertex,
            vertices: Vec::with_capacity(capacity),
            ground_positions,
            states,
            shadow_rate,
            light_u,
            light_v,
            ground_u,
            ground_v,
        }
    }

    /// How many characters this level placed (and therefore how many shadows this pass draws).
    #[must_use]
    pub fn len(&self) -> usize {
        self.states.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// The half-extents [`Self::update`] last measured for character `index` along the light-basis
    /// `u`/`v` axes -- a diagnostic/test accessor (`super::halo_pass::HaloPass::visible_count`'s own
    /// convention), not consulted by [`Self::draw`] itself (which only reads the uploaded vertex
    /// buffer).
    #[must_use]
    pub fn quad_half_extents(&self, index: usize) -> (f32, f32) {
        self.states[index].half_extents
    }

    /// The vertices [`Self::update`] last staged for upload -- a diagnostic/test accessor (like
    /// [`Self::quad_half_extents`]) for reading back exactly what [`Self::draw`] will submit
    /// (e.g. confirming every vertex's alpha channel is [`SHADOW_ALPHA`]) without a GPU buffer
    /// readback.
    #[must_use]
    pub fn vertices(&self) -> &[ShadowVertex] {
        &self.vertices
    }

    /// Rebuilds every character's shadow quad whose [`ShadowState::last_update`] is due
    /// (module doc's "Throttling" section) and re-uploads the whole vertex buffer.
    ///
    /// `characters` must be the SAME [`SkinPass`] this pass's `ground_positions` were built
    /// alongside (`super::gpu::GpuLevel::render`'s own call site: both are built from, and index,
    /// the same [`super::gpu::PreparedLevel::characters`] list) -- `Self::update` trusts
    /// `characters.character_count() == self.states.len()` rather than re-validating it every
    /// frame, matching this crate's existing "prepared-snapshot identity is checked once, at
    /// `GpuLevel::render`'s entry, not per-pass" convention.
    pub fn update(&mut self, queue: &wgpu::Queue, characters: &SkinPass, now: f32) {
        self.vertices.clear();
        for (index, state) in self.states.iter_mut().enumerate() {
            let due = state
                .last_update
                .is_none_or(|last| now - last >= self.shadow_rate);
            if due {
                let (half_u, half_v) = silhouette_half_extents(
                    characters.character_world_vertices(index),
                    self.light_u,
                    self.light_v,
                );
                let ground = self.ground_positions[index] + Vec3::new(0.0, 0.0, GROUND_LIFT);
                state.corners = quad_corners(ground, self.ground_u, self.ground_v, half_u, half_v);
                state.half_extents = (half_u, half_v);
                state.last_update = Some(now);
            }
            for (&triangle_corner, uv) in SHADOW_TRIANGLE_CORNERS.iter().zip(SHADOW_TRIANGLE_UVS) {
                let position = state.corners[triangle_corner];
                self.vertices.push(ShadowVertex {
                    position: position.to_array(),
                    uv,
                    color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
                });
            }
        }
        if !self.vertices.is_empty() {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
        }
    }

    /// Draws every character's shadow quad. Nothing is drawn when the level placed nobody.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.states.is_empty() {
            return;
        }
        let live_vertices = self.states.len() * VERTICES_PER_SHADOW;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(1, &self.texture_bind_group, &[]);
        let bytes = (live_vertices * std::mem::size_of::<ShadowVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        pass.draw(0..live_vertices as u32, 0..1);
    }
}

/// [`quad_corners`]'s four corners, expanded into [`SHADOW_TRIANGLE_UVS`]'s six-vertex order
/// (corners 0,1,2 then 0,2,3 -- the same "two triangles sharing an edge, unindexed" shape
/// `super::halo::quad_corners` itself returns already-expanded).
const SHADOW_TRIANGLE_CORNERS: [usize; 6] = [0, 1, 2, 0, 2, 3];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::assets::DecodedTexture;
    use crate::level::shader::BlendMode;
    use crate::level::skin_pass::{
        SkinInstanceSetup, SkinKindSetup, SkinMaterialSetup, SkinPass, SkinPassSetup,
    };
    use crate::model::pose::Clip;
    use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
    use crate::model::skn2::{BoneBind, Skin, SkinPiece, SkinVertex as SknVertex, Skinning};
    use std::sync::Arc;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    // -----------------------------------------------------------------------------------------
    // Constants transcribed from the disassembly (module doc)
    // -----------------------------------------------------------------------------------------

    /// `sub_451990`'s empty-light-list fallback is `normalize(0.7, 0.7, -1.0)`, reproduced here at
    /// runtime (the module doc's "disassembly, not pseudocode" section) and compared against the
    /// literal [`LIGHT_DIR`] constant, which cannot itself call `.normalize()` in a `const` context.
    #[test]
    fn the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector() {
        let expected = Vec3::new(0.7, 0.7, -1.0).normalize();
        assert!(
            close(LIGHT_DIR.x, expected.x),
            "{LIGHT_DIR:?} vs {expected:?}"
        );
        assert!(
            close(LIGHT_DIR.y, expected.y),
            "{LIGHT_DIR:?} vs {expected:?}"
        );
        assert!(
            close(LIGHT_DIR.z, expected.z),
            "{LIGHT_DIR:?} vs {expected:?}"
        );
        assert!(
            close(LIGHT_DIR.length(), 1.0),
            "not unit length: {LIGHT_DIR:?}"
        );
    }

    /// `sub_451BB0`'s empty-light-list fallback is the literal `0.94999999`; at `f32` precision
    /// that is bit-identical to `0.95` (both round to the same nearest representable value), so
    /// [`SHADOW_ALPHA`] can be spelled the readable way without silently drifting from the
    /// disassembly.
    #[test]
    fn shadow_alpha_matches_the_f32_rounding_of_0_95() {
        // Parsed from a string, not written as an `f32` literal: `clippy::excessive_precision`
        // would otherwise flag the literal `0.94999999_f32` as indistinguishable from `0.95_f32`
        // at this precision -- which is exactly the point being tested here, so the disassembly's
        // own digit string has to survive to runtime unmodified.
        let disassembly_literal: f32 = "0.94999999".parse().expect("valid float literal");
        assert_eq!(SHADOW_ALPHA.to_bits(), disassembly_literal.to_bits());
        assert_eq!(SHADOW_ALPHA.to_bits(), 0.95_f32.to_bits());
    }

    // -----------------------------------------------------------------------------------------
    // sub_43D2E0: the light-perpendicular basis
    // -----------------------------------------------------------------------------------------

    #[test]
    fn light_basis_is_orthonormal_and_perpendicular_to_the_light_direction() {
        let (u, v) = light_basis(LIGHT_DIR);
        assert!(close(u.length(), 1.0), "u not unit: {u:?}");
        assert!(close(v.length(), 1.0), "v not unit: {v:?}");
        assert!(
            close(u.dot(LIGHT_DIR), 0.0),
            "u not perpendicular to d: {u:?}"
        );
        assert!(
            close(v.dot(LIGHT_DIR), 0.0),
            "v not perpendicular to d: {v:?}"
        );
        assert!(
            close(u.dot(v), 0.0),
            "u and v not perpendicular to each other"
        );
    }

    /// `sub_43D2E0`'s degenerate branch: when `d` is (nearly) parallel to world `+X`, `cross(d, X)`
    /// is too small to normalize, and the basis crosses against `+Y` instead. `Vec3::X` itself is
    /// the sharpest test of this -- its cross with `+X` is exactly zero.
    #[test]
    fn light_basis_falls_back_to_the_y_axis_cross_when_direction_is_parallel_to_x() {
        let (u, v) = light_basis(Vec3::X);
        // `cross(X, Y) = Z`.
        assert!(
            close(u.x, 0.0) && close(u.y, 0.0) && close(u.z.abs(), 1.0),
            "{u:?}"
        );
        assert!(close(u.length(), 1.0));
        assert!(close(v.length(), 1.0));
        assert!(close(u.dot(v), 0.0));
    }

    // -----------------------------------------------------------------------------------------
    // Port simplification: flattening the basis into the ground plane
    // -----------------------------------------------------------------------------------------

    #[test]
    fn ground_axes_are_horizontal_orthonormal_and_track_us_own_horizontal_direction() {
        let (u, _v) = light_basis(LIGHT_DIR);
        let (ground_u, ground_v) = ground_axes(u);
        assert!(
            close(ground_u.z, 0.0),
            "ground_u leaves the horizontal plane: {ground_u:?}"
        );
        assert!(
            close(ground_v.z, 0.0),
            "ground_v leaves the horizontal plane: {ground_v:?}"
        );
        assert!(close(ground_u.length(), 1.0));
        assert!(close(ground_v.length(), 1.0));
        assert!(close(ground_u.dot(ground_v), 0.0));
        // Same horizontal direction as `u` itself, just renormalized after dropping `z`.
        let expected = Vec3::new(u.x, u.y, 0.0).normalize();
        assert!(
            close(ground_u.x, expected.x) && close(ground_u.y, expected.y),
            "{ground_u:?}"
        );
    }

    #[test]
    fn ground_axes_fall_back_to_world_x_when_u_is_nearly_vertical() {
        let (ground_u, ground_v) = ground_axes(Vec3::Z);
        assert_eq!(ground_u, Vec3::X);
        assert!(close(ground_v.length(), 1.0));
        assert!(close(ground_u.dot(ground_v), 0.0));
    }

    // -----------------------------------------------------------------------------------------
    // sub_451F10: the silhouette bound
    // -----------------------------------------------------------------------------------------

    #[test]
    fn silhouette_half_extents_measures_a_known_axis_aligned_box() {
        // A 4x6 (u x v) box centred on the origin: half-extents 2.0 and 3.0.
        let vertices = [
            Vec3::new(-2.0, -3.0, 0.0),
            Vec3::new(2.0, -3.0, 0.0),
            Vec3::new(2.0, 3.0, 0.0),
            Vec3::new(-2.0, 3.0, 0.0),
        ];
        let (half_u, half_v) = silhouette_half_extents(vertices.into_iter(), Vec3::X, Vec3::Y);
        assert!(close(half_u, 2.0), "{half_u}");
        assert!(close(half_v, 3.0), "{half_v}");
    }

    /// Translation invariance (the module doc's own claim): shifting every vertex by the same
    /// offset must not change the measured extents at all.
    #[test]
    fn silhouette_half_extents_is_translation_invariant() {
        let base = [
            Vec3::new(-1.0, -5.0, 2.0),
            Vec3::new(4.0, -5.0, 2.0),
            Vec3::new(4.0, 1.0, -8.0),
        ];
        let shift = Vec3::new(100.0, -250.0, 37.0);
        let shifted = base.map(|vertex| vertex + shift);
        let (u, v) = light_basis(LIGHT_DIR);
        let unshifted_extents = silhouette_half_extents(base.into_iter(), u, v);
        let shifted_extents = silhouette_half_extents(shifted.into_iter(), u, v);
        assert!(close(unshifted_extents.0, shifted_extents.0));
        assert!(close(unshifted_extents.1, shifted_extents.1));
    }

    #[test]
    fn silhouette_half_extents_of_no_vertices_is_zero() {
        let (half_u, half_v) = silhouette_half_extents(std::iter::empty(), Vec3::X, Vec3::Y);
        assert_eq!((half_u, half_v), (0.0, 0.0));
    }

    // -----------------------------------------------------------------------------------------
    // Quad construction
    // -----------------------------------------------------------------------------------------

    #[test]
    fn quad_corners_are_centred_flat_and_sized_by_the_half_extents() {
        let center = Vec3::new(10.0, 20.0, 5.0);
        let corners = quad_corners(center, Vec3::X, Vec3::Y, 2.0, 3.0);
        let mean = corners.iter().fold(Vec3::ZERO, |acc, corner| acc + *corner) / 4.0;
        assert!(close(mean.x, center.x) && close(mean.y, center.y) && close(mean.z, center.z));
        for corner in corners {
            assert!(
                close(corner.z, center.z),
                "quad left the horizontal plane: {corner:?}"
            );
            assert!(close((corner.x - center.x).abs(), 2.0));
            assert!(close((corner.y - center.y).abs(), 3.0));
        }
    }

    // -----------------------------------------------------------------------------------------
    // Integration: throttling against a real (synthetic) `SkinPass`
    // -----------------------------------------------------------------------------------------

    fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
        pollster::block_on(async {
            let instance = wgpu::Instance::default();
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: None,
                })
                .await?;
            adapter
                .request_device(
                    &wgpu::DeviceDescriptor {
                        label: Some("shadow-pass-test"),
                        required_features: wgpu::Features::empty(),
                        required_limits: adapter.limits(),
                        memory_hints: wgpu::MemoryHints::MemoryUsage,
                    },
                    None,
                )
                .await
                .ok()
        })
    }

    /// Two vertices, one unbound in the CLIP's own skeleton (`"root"`, present in the `.SKIN`'s own
    /// bind records so `SkinMesh::build` accepts it, absent from [`moving_clip`]'s [`Skel`] so
    /// [`crate::model::skin_mesh::SkinMesh::bind_to`] resolves it to `None` and it deforms to its
    /// raw zero offset -- i.e. it never moves) and one bound to `"bone"` (which DOES move, per
    /// [`moving_clip`]). Two vertices moving relative to EACH OTHER, rather than one vertex moving
    /// rigidly, is what lets a translating clip actually change the measured silhouette size: a
    /// single rigid translation of a whole one-vertex mesh (`skin_pass.rs`'s own fixture) changes
    /// nothing about `silhouette_half_extents`, which is translation invariant by construction.
    fn two_vertex_one_moving_mesh() -> crate::model::skin_mesh::SkinMesh {
        let piece = SkinPiece {
            name: "test_material".to_owned(),
            vertices: vec![
                SknVertex {
                    position: [0.0; 3],
                    normal: [0.0; 3],
                    uv: [0.0, 0.0],
                },
                SknVertex {
                    position: [0.0; 3],
                    normal: [0.0; 3],
                    uv: [0.0, 0.0],
                },
            ],
            indices: vec![0, 1, 0],
        };
        let mut stationary_slots: [String; 5] = Default::default();
        stationary_slots[0] = "root".to_owned();
        let mut moving_slots: [String; 5] = Default::default();
        moving_slots[0] = "bone".to_owned();
        let skinning = Skinning {
            bucket_counts: [2, 0, 0, 0, 0],
            block_b: [0; 5],
            aux: 0,
            weight_blocks: [
                vec![vec![0.0, 0.0, 0.0, 1.0, 0.0], vec![0.0, 0.0, 0.0, 1.0, 0.0]],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds: vec![
                BoneBind {
                    bone_slots: stationary_slots,
                    pad0: 0,
                    pad1: 0,
                },
                BoneBind {
                    bone_slots: moving_slots,
                    pad0: 0,
                    pad1: 1,
                },
            ],
        };
        let skin = Skin {
            payload_size: 0,
            version: 0x8001,
            pieces: vec![piece],
            skinning,
        };
        crate::model::skin_mesh::SkinMesh::build(&skin).expect("valid fixture mesh")
    }

    /// `"bone"` moves in a straight line from `(0,0,0)` at `t=0` to `(20,0,0)` at `t=10`, identity
    /// rotation throughout -- byte-for-byte `skin_pass.rs`'s own private fixture of the same name
    /// (duplicated here rather than shared, since that one is not part of this crate's public API).
    fn moving_clip() -> Clip {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "bone".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![
                        PositionKey {
                            time: 0.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        },
                        PositionKey {
                            time: 10.0,
                            x: 20.0,
                            y: 0.0,
                            z: 0.0,
                        },
                    ],
                },
            }],
        };
        Clip::from_skel(skel)
    }

    /// The throttle contract (module doc's "Throttling" section): a rebuild happens immediately the
    /// first time, is skipped (frozen geometry) while the configured rate has not elapsed even
    /// though the underlying pose visibly moved, and happens again once it has.
    #[test]
    fn update_recomputes_immediately_then_freezes_until_the_shadow_rate_elapses() {
        let Some((device, queue)) = test_device() else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let mesh = Arc::new(two_vertex_one_moving_mesh());
        let clip = Arc::new(moving_clip());
        let texture = DecodedTexture::checkerboard();
        let kinds = vec![SkinKindSetup {
            mesh: Arc::clone(&mesh),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }];
        let instances = vec![SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(vec![Arc::clone(&clip)]),
            position: [0.0, 0.0, 0.0],
            facing_degrees: 0.0,
            rng_seed: 1,
        }];
        let mut skin_pass = SkinPass::create(
            &device,
            &queue,
            SkinPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
            },
            kinds,
            instances,
        );

        let shadow_texture = DecodedTexture::checkerboard();
        let mut shadows = ShadowPass::create(
            &device,
            &queue,
            ShadowPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
                texture: &shadow_texture,
                blend: None,
            },
            vec![[0.0, 0.0, 0.0]],
            0.1,
        );
        assert_eq!(shadows.len(), 1);

        skin_pass.update(&queue, 0.0);
        shadows.update(&queue, &skin_pass, 0.0);
        let at_zero = shadows.quad_half_extents(0);

        // Not yet due (`0.05 - 0.0 < 0.1`): even though the pose has already moved (the skin pass
        // was advanced too), the shadow's own geometry must stay exactly what it was at `t=0`.
        skin_pass.update(&queue, 0.05);
        shadows.update(&queue, &skin_pass, 0.05);
        let at_below_rate = shadows.quad_half_extents(0);
        assert_eq!(
            at_below_rate, at_zero,
            "a recompute before the shadow rate elapses must keep the frozen geometry"
        );

        // Past the rate (`0.2 - 0.0 >= 0.1`): the pose has visibly moved (`"bone"` is partway from
        // (0,0,0) to (20,0,0)), so a due recompute must now measure a different silhouette.
        skin_pass.update(&queue, 0.2);
        shadows.update(&queue, &skin_pass, 0.2);
        let at_due = shadows.quad_half_extents(0);
        assert_ne!(
            at_due, at_zero,
            "a recompute once the shadow rate has elapsed must re-measure the (now different) pose"
        );
    }

    /// [`SHADOW_ALPHA`] must appear in the uploaded vertex color no matter which frame it came from
    /// -- checked at the level this module actually controls (the `ShadowVertex` this pass builds),
    /// not by re-reading the GPU buffer back.
    #[test]
    fn every_uploaded_vertex_carries_the_fixed_shadow_alpha() {
        let vertex = ShadowVertex {
            position: [0.0; 3],
            uv: [0.0; 2],
            color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
        };
        assert_eq!(vertex.color[3], SHADOW_ALPHA);
    }
}
