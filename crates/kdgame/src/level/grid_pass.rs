//! The GPU side of the tactical hex overlay: four blended, textured layers drawn straight onto the
//! level's own geometry -- the route (`path_grid`), the current move's zone-of-reach edge
//! (`front_grid`), the level's crossing points (`joint_grid`), and a landing-zone layer this port
//! does not populate yet (`land_grid`, transport, out of scope for M5.3).
//!
//! # There is no `PathShowDrv` here on purpose
//!
//! Recon found that `PathShowDrv` (the class the task brief started from) draws NOTHING -- it is
//! an input/mode driver that pushes a `vector<pair<int,int>>` of grid coordinates into a global
//! singleton (`sub_5478C0` sets one layer's cell list, `sub_547BB0` toggles a layer on/off). The
//! actual rasterizer is a SEPARATE object (ctor `sub_585BB0`, 0x1FFC bytes) holding four 2028-byte
//! layers, each with its own shader name and a UV scale (always `1.0`, [`UV_SCALE`]). This module
//! is that object's GPU-side reconstruction, not `PathShowDrv`'s.
//!
//! # Geometry (`sub_585DE0`, `sub_586160`) -- disassembled, not Hex-Rays-only
//!
//! One hex becomes six vertices at
//!
//! ```text
//! c_k = centre + (R * -sin(theta_k), R * cos(theta_k), ZLIFT),  theta_k = k * pi/3,  k = 0..6
//! ```
//!
//! ([`R`] = `1/sqrt(3)`, the literal at `.data 0x7079C8`; [`ZLIFT`] = `0.1`, the literal at
//! `0x682D40` -- a hand-tuned polygon offset standing in for a real depth bias, not a scale of
//! anything else in the file). This is a POINTY-TOP hex: at `theta=0` the corner sits at
//! `centre + (0, R, ZLIFT)` (straight `+Y`, matching odd-r's own "row step is `+Y`" convention in
//! `crate::logic::hex`), giving the polygon a `1.0`-wide `X` extent and a `2*R = 1.154701`-tall `Y`
//! extent -- exactly [`crate::logic::hex::HEX_STEP_Y`] doubled, which is the right shape for hexes
//! that tile without gaps along the grid's own row spacing.
//!
//! Twelve indices per hex (`D3DPT_TRIANGLELIST`, four triangles fanned from corner 1):
//! `(1,5,0) (1,4,5) (1,3,4) (1,2,3)` -- see [`FAN`]. **Winding is not pinned by recon** (the
//! shipped `.shader` stanzas for all four materials carry no `cull` directive at all), so this
//! port draws with face culling off rather than guessing a side; see [`super::gpu`]'s pipeline
//! setup in this module's [`GridLayer::create`].
//!
//! Vertices are **deduplicated between adjacent hexes** (`sub_5860B0`'s hash table) -- but recon
//! did not recover that hash key's own precision, and this port's own measurement found that
//! computing `theta_k` per-hex (rather than once into a shared six-entry table and adding a
//! centre) leaves genuinely-shared corners a few ULPs apart (e.g. hex `(0,0,0)`'s corner 5 and its
//! east neighbour `(1,0,0)`'s corner 1, which are the SAME physical point, land `0.5000000596` vs
//! `0.4999999404` -- measured directly, not estimated). An exact-bits `HashMap` key therefore
//! never merges them at all, so [`build_hex_layer`] keys on each component ROUNDED to `1e-5` world
//! units instead ([`quantize`]) -- three orders of magnitude tighter than this port's own hex
//! pitch, so nothing but genuine floating-point noise from computing the same corner two different
//! ways ever collapses together. Two hexes at different heights still diverge at their shared
//! edge on a slope, unaffected by this: every one of a hex's six corners gets the SAME z as that
//! one hex's own centre (the corner formula above), and a real slope's z gap is orders of
//! magnitude past `1e-5` too -- "only merges on genuine floor, diverges on a step" still holds.
//!
//! UV (`sub_586160`, both constants disassembled, not inferred): `uv = (x * s, y * s * 1.1547005 *
//! 0.5)`, where `x, y` are the VERTEX's OWN world position (a planar projection, not the hex
//! centre broadcast to all six corners -- otherwise the fill/contour pattern in
//! `path_grid.tga`/etc. would not line up with the hex it is drawn on) and `s` is [`UV_SCALE`]
//! (`1.0`). At `s=1` this is `uv.y = y / sqrt(3)`, which is why the texture tiles across the WHOLE
//! level rather than once per hex -- a `readyeffects/special/*.tga` tile spans one column and two
//! rows of the grid. The sampler must therefore address with `Repeat`, not the `ClampToEdge` every
//! sprite pass in this renderer otherwise uses (halos/particles are single quads, not a tiled
//! decal).
//!
//! # Draw order (`sub_585D60`) and what this module does NOT draw
//!
//! Per frame the original draws `joint -> path -> land -> front`, front only when a still-unread
//! global flag (`sub_5C3800`) is set -- [`DRAW_ORDER`] fixes the first three; this port always
//! draws `front` too; a caller that wants the original's gating can withhold [`GridOverlayLayers::front`]
//! itself. **There is no "hex is unreachable" marker anywhere in the data or the disassembly**: an
//! unreachable hex simply never makes it into a layer's cell list, so this module has nothing to
//! draw for one -- do not invent a red highlight.
//!
//! Colour is texture-only: none of the four materials carries `rgbGen`/`alphaGen vertex`
//! (`Shaders.sys/effects.shader:1607-1640`), and the original's own vertex write leaves the
//! diffuse slot (`+24` of its 44-byte vertex) untouched stack garbage -- so [`HexVertex`] carries
//! no colour attribute at all, unlike [`super::particle_pass::ParticleVertex`], where the colour
//! genuinely is read back by the shipped materials.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use super::assets::DecodedTexture;

/// `sub_585DE0`'s own literal (`.data @ 0x7079C8`) -- `1/sqrt(3)`, the hex's corner radius.
pub const R: f32 = 0.577_350_3;

/// `sub_585DE0`'s own literal (`.data @ 0x682D40`) -- the hand-tuned lift above the floor that
/// stands in for a real depth bias.
pub const ZLIFT: f32 = 0.1;

/// `sub_586160`'s own literal -- `2/sqrt(3)`, halved below into the actual `uv.y` multiplier.
const UV_Y_CONST: f32 = 1.154_700_5;

/// The UV scale every one of the four layers uses (`sub_585BB0`'s per-layer struct always
/// initializes it to `1.0`; nothing in `Shaders.sys/effects.shader`'s four grid stanzas overrides
/// it with a `tcmod scale`), so this port hardcodes it rather than threading a value nothing ever
/// changes through every call site.
pub const UV_SCALE: f32 = 1.0;

/// The fan `sub_585DE0` writes, as LOCAL corner indices into [`hex_corners`]'s own output --
/// `(1,5,0) (1,4,5) (1,3,4) (1,2,3)`, four triangles sharing corner `1`.
const FAN: [[usize; 3]; 4] = [[1, 5, 0], [1, 4, 5], [1, 3, 4], [1, 2, 3]];

/// One vertex of the hex overlay. Position is already in world space; `normal` is the constant
/// `(0, 0, 1)` the original writes (there is no lighting on this geometry, but the slot exists in
/// the shipped 44-byte vertex and this port keeps it for fidelity's sake, same as
/// [`super::particle_pass::ParticleVertex`] keeps fields a shader could in principle ignore).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HexVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// The six corners of the hex centred at `centre`, in `sub_585DE0`'s own order (`c_k`, `k=0..6`,
/// `theta_k = k * pi/3`) -- see the module doc for the full derivation.
#[must_use]
pub fn hex_corners(centre: [f32; 3]) -> [[f32; 3]; 6] {
    let mut corners = [[0.0f32; 3]; 6];
    for (k, corner) in corners.iter_mut().enumerate() {
        let theta = (k as f32) * std::f32::consts::FRAC_PI_3;
        let (sin_t, cos_t) = theta.sin_cos();
        *corner = [
            centre[0] - R * sin_t,
            centre[1] + R * cos_t,
            centre[2] + ZLIFT,
        ];
    }
    corners
}

/// `sub_586160`'s UV for one already-lifted corner: a planar projection of the corner's OWN world
/// `(x, y)`, not the hex centre's -- see the module doc for why that matters.
#[must_use]
pub fn hex_uv(corner: [f32; 3], uv_scale: f32) -> [f32; 2] {
    [
        corner[0] * uv_scale,
        corner[1] * uv_scale * UV_Y_CONST * 0.5,
    ]
}

/// Quantizes one position component to `1e-5` world units for [`build_hex_layer`]'s dedup key --
/// see the module doc for why this is rounded rather than an exact `f32` bit-match.
#[must_use]
fn quantize(value: f32) -> i64 {
    (f64::from(value) * 100_000.0).round() as i64
}

/// Builds one layer's deduplicated vertex/index buffers from a list of hex centres, exactly as
/// `sub_585DE0`/`sub_5860B0` build one of the original's four 2028-byte layers. Pure CPU geometry
/// -- no wgpu handle anywhere in the signature -- so this is the seam the module's own tests probe
/// without a GPU device.
///
/// Two centres whose corners fall within [`quantize`]'s `1e-5`-unit tolerance of each other share
/// that corner (the module doc's own measurement of why an exact-bits match does not); centres
/// from a real, distinct pair of grid coordinates are always at least this port's `1.0`-unit hex
/// pitch apart, so in practice this dedup only ever fires between geometrically ADJACENT hexes
/// sharing an edge or corner, never between unrelated ones.
///
/// `indices` stays inside `u16` for every shipped map (the largest, `h_house`, tops out at 4389
/// hexes -- `26334` corners before dedup, comfortably under `65536`); a caller feeding this a
/// pathological input past that bound gets a `debug_assert!` rather than silently wrapped indices.
#[must_use]
pub fn build_hex_layer(centres: &[[f32; 3]], uv_scale: f32) -> (Vec<HexVertex>, Vec<u16>) {
    let mut vertices: Vec<HexVertex> = Vec::with_capacity(centres.len() * 2);
    let mut indices: Vec<u16> = Vec::with_capacity(centres.len() * 12);
    let mut seen: HashMap<[i64; 3], u16> = HashMap::with_capacity(centres.len() * 2);
    for &centre in centres {
        let corners = hex_corners(centre);
        let mut local = [0u16; 6];
        for (k, corner) in corners.iter().enumerate() {
            let key = [
                quantize(corner[0]),
                quantize(corner[1]),
                quantize(corner[2]),
            ];
            let index = *seen.entry(key).or_insert_with(|| {
                debug_assert!(
                    vertices.len() <= usize::from(u16::MAX),
                    "grid overlay layer exceeds u16 index space"
                );
                let vertex = HexVertex {
                    position: *corner,
                    normal: [0.0, 0.0, 1.0],
                    uv: hex_uv(*corner, uv_scale),
                };
                let next = vertices.len() as u16;
                vertices.push(vertex);
                next
            });
            local[k] = index;
        }
        for triangle in FAN {
            for corner in triangle {
                indices.push(local[corner]);
            }
        }
    }
    (vertices, indices)
}

/// The four layers' hex CENTRES for one frame -- world-space, already resolved from grid indices
/// by the caller (`crate::level::scene::GameScene::grid_overlay_layers`), so this module never has
/// to know what a `Grid`/hex index is. Field order matches the original's own slot numbers
/// (`game.mark_path`=0, `game.mark_wave_front`=1, `game.mark_exit_zone`=2, `game.mark_lands`=3);
/// see [`DRAW_ORDER`] for the separate DRAW order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridOverlayLayers {
    /// Slot 0, `path_grid`: the current route.
    pub path: Vec<[f32; 3]>,
    /// Slot 1, `front_grid`: this move's zone-of-reach edge (`PassField::border`, not the whole
    /// zone -- see `crate::logic::path`'s own doc for why `border` is what `mark_wave_front`
    /// draws).
    pub front: Vec<[f32; 3]>,
    /// Slot 2, `joint_grid`: the level's crossing points.
    pub joint: Vec<[f32; 3]>,
    /// Slot 3, `land_grid`: always empty in this port -- transport/landing zones are out of scope
    /// for M5.3 (see the module doc).
    pub land: Vec<[f32; 3]>,
}

/// One resolved layer material, reduced to what [`GridPass`] needs -- the sprite pass equivalent
/// of [`super::gpu::HaloMaterial`].
pub struct GridLayerSetup<'a> {
    /// Only used to label GPU objects.
    pub name: &'a str,
    pub texture: &'a DecodedTexture,
    /// From the material's own `blendfunc` (`blendfunc blend` on all four shipped materials),
    /// resolved through the same `blend_state` every other pass in this renderer uses.
    pub blend: Option<wgpu::BlendState>,
}

/// The GPU-side settings [`GridPass`] is built with -- one optional setup per slot, `None` when
/// that layer's material did not resolve (missing shader definition, missing/undecodable texture);
/// see [`super::gpu::PreparedLevel::grid_materials`] for how a level's four materials get here.
pub struct GridPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// Indexed by slot, matching [`GridOverlayLayers`]'s own field order: `[path, front, joint,
    /// land]`.
    pub layers: [Option<GridLayerSetup<'a>>; 4],
}

/// Slot indices, named for readability at call sites instead of bare `0..4`.
pub const SLOT_PATH: usize = 0;
pub const SLOT_FRONT: usize = 1;
pub const SLOT_JOINT: usize = 2;
pub const SLOT_LAND: usize = 3;

/// `sub_585D60`'s own per-frame draw order: `joint -> path -> land -> front`. This port draws
/// `front` unconditionally rather than reproducing the still-unresolved `sub_5C3800` gate (see the
/// module doc) -- a caller that wants it hidden simply hands [`GridOverlayLayers::front`] an empty
/// list.
pub const DRAW_ORDER: [usize; 4] = [SLOT_JOINT, SLOT_PATH, SLOT_LAND, SLOT_FRONT];

/// One layer's whole GPU state: its own pipeline (blend state can differ per material, even though
/// every shipped one happens to be `blendfunc blend`), texture/sampler bind group, and a
/// vertex/index buffer pair that GROWS on [`Self::update`] rather than being fixed at creation --
/// unlike [`super::particle_pass::ParticlePass`] (whose particle counts are known and fixed the
/// moment a level loads), a layer's hex COUNT depends on live gameplay state (a move budget, a
/// squad member's position) this module cannot see at `GridPass::create` time.
struct GridLayer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    vertex_capacity: usize,
    live_vertices: u32,
    index: wgpu::Buffer,
    index_capacity: usize,
    live_indices: u32,
}

impl GridLayer {
    #[allow(clippy::too_many_arguments)]
    fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        texture_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        setup: &GridLayerSetup<'_>,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let texture = setup.texture;
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("grid layer {}", setup.name)),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("grid layer bindings {}", setup.name)),
            layout: texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&format!("grid layer pipeline {}", setup.name)),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HexVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x2,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: setup.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // Recon could not pin a winding for this geometry (module doc): none of the four
                // `.shader` stanzas carries a `cull` directive, so this port draws both sides
                // rather than guess and risk backface-culling half of every hex.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                // Tested but never written, like every other blended decal in this renderer
                // (halos/particles/shadows): the `ZLIFT` offset is the original's OWN substitute
                // for a depth bias, not something this port adds on top.
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grid layer vertices"),
            size: std::mem::size_of::<HexVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let index = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grid layer indices"),
            size: std::mem::size_of::<u16>() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            bind_group,
            vertex,
            vertex_capacity: 1,
            live_vertices: 0,
            index,
            index_capacity: 1,
            live_indices: 0,
        }
    }

    /// Rebuilds this layer's geometry from `centres` and uploads it, growing the vertex/index
    /// buffers first when the new content no longer fits.
    fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, centres: &[[f32; 3]]) {
        let (vertices, indices) = build_hex_layer(centres, UV_SCALE);
        if vertices.len() > self.vertex_capacity {
            self.vertex_capacity = vertices.len();
            self.vertex = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grid layer vertices"),
                size: (self.vertex_capacity * std::mem::size_of::<HexVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if indices.len() > self.index_capacity {
            self.index_capacity = indices.len();
            self.index = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grid layer indices"),
                size: (self.index_capacity * std::mem::size_of::<u16>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        self.live_vertices = vertices.len() as u32;
        self.live_indices = indices.len() as u32;
        if !vertices.is_empty() {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&vertices));
        }
        if !indices.is_empty() {
            queue.write_buffer(&self.index, 0, bytemuck::cast_slice(&indices));
        }
    }

    fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.live_indices == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(1, &self.bind_group, &[]);
        let vertex_bytes =
            (self.live_vertices as usize * std::mem::size_of::<HexVertex>()) as wgpu::BufferAddress;
        let index_bytes =
            (self.live_indices as usize * std::mem::size_of::<u16>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..vertex_bytes));
        pass.set_index_buffer(self.index.slice(..index_bytes), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..self.live_indices, 0, 0..1);
    }
}

/// The whole tactical hex overlay for one level: up to four [`GridLayer`]s, one per slot whose
/// material resolved.
pub struct GridPass {
    layers: [Option<GridLayer>; 4],
}

impl GridPass {
    pub fn create(device: &wgpu::Device, queue: &wgpu::Queue, setup: GridPassSetup<'_>) -> Self {
        let GridPassSetup {
            camera_layout,
            color_format,
            depth_format,
            layers,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("grid overlay shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("grid.wgsl").into()),
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grid overlay texture layout"),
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
        // `Repeat`, not `ClampToEdge`: the UV is a world-space planar projection that tiles the
        // decal across the whole level (module doc) -- every other sprite pass in this renderer
        // clamps because it draws a single, self-contained quad instead.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grid overlay sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grid overlay pipeline layout"),
            bind_group_layouts: &[camera_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let built = layers.map(|slot| {
            slot.as_ref().map(|setup| {
                GridLayer::create(
                    device,
                    queue,
                    &shader,
                    &pipeline_layout,
                    &texture_layout,
                    &sampler,
                    setup,
                    color_format,
                    depth_format,
                )
            })
        });
        Self { layers: built }
    }

    /// Rebuilds and uploads whichever layers have a live material, from this frame's
    /// [`GridOverlayLayers`]. A slot whose material never resolved is a permanent no-op: there is
    /// nothing to draw it with.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layers: &GridOverlayLayers,
    ) {
        let centres: [&[[f32; 3]]; 4] = [&layers.path, &layers.front, &layers.joint, &layers.land];
        for (slot, layer) in self.layers.iter_mut().enumerate() {
            if let Some(layer) = layer.as_mut() {
                layer.update(device, queue, centres[slot]);
            }
        }
    }

    /// Draws whatever the last [`Self::update`] produced, in `sub_585D60`'s own [`DRAW_ORDER`].
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        for &slot in &DRAW_ORDER {
            if let Some(layer) = self.layers[slot].as_ref() {
                layer.draw(pass, camera_bind_group);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------------------------
    // hex_corners
    // -----------------------------------------------------------------------------------------

    #[test]
    fn six_corners_sit_at_the_disassembled_formula() {
        let centre = [10.0, 20.0, 3.0];
        let corners = hex_corners(centre);
        assert_eq!(corners.len(), 6);
        for (k, corner) in corners.iter().enumerate() {
            let theta = (k as f32) * std::f32::consts::FRAC_PI_3;
            let expected = [
                centre[0] - R * theta.sin(),
                centre[1] + R * theta.cos(),
                centre[2] + ZLIFT,
            ];
            assert_eq!(*corner, expected, "corner {k}");
        }
        // theta=0 is straight +Y (pointy-top): corner 0 is the "north" tip.
        assert!((corners[0][0] - centre[0]).abs() < 1e-6);
        assert!(corners[0][1] > centre[1]);
        // theta=pi (corner 3) is straight -Y: the "south" tip.
        assert!((corners[3][0] - centre[0]).abs() < 1e-6);
        assert!(corners[3][1] < centre[1]);
    }

    /// Pins the disassembled `R`/`ZLIFT` LITERALS directly (`0.5773503`, `0.1`), deliberately not
    /// going through the [`R`]/[`ZLIFT`] constants the way the test above does -- a mutation that
    /// changes either constant's VALUE would leave that test trivially "passing" (it recomputes
    /// its own expectation from the same, now-mutated, constant), so this test exists specifically
    /// to catch that class of mutation.
    #[test]
    fn corner_zero_matches_the_disassembled_literals_exactly() {
        let corner0 = hex_corners([0.0, 0.0, 0.0])[0];
        assert!((corner0[0] - 0.0).abs() < 1e-6);
        assert!(
            (corner0[1] - 0.577_350_3).abs() < 1e-6,
            "R literal, got {}",
            corner0[1]
        );
        assert!(
            (corner0[2] - 0.1).abs() < 1e-6,
            "ZLIFT literal, got {}",
            corner0[2]
        );
    }

    #[test]
    fn every_corner_is_lifted_by_zlift_above_its_own_centre() {
        let centre = [0.0, 0.0, 5.0];
        for corner in hex_corners(centre) {
            // Literal `0.1`, not `ZLIFT` -- see `corner_zero_matches_the_disassembled_literals_exactly`'s
            // own doc for why a mutation-catching test must not recompute its expectation from the
            // same constant the production code was mutated to have.
            assert!((corner[2] - (centre[2] + 0.1)).abs() < 1e-6);
        }
    }

    #[test]
    fn the_hex_is_one_wide_and_two_r_tall() {
        let corners = hex_corners([0.0, 0.0, 0.0]);
        let min_x = corners.iter().map(|c| c[0]).fold(f32::MAX, f32::min);
        let max_x = corners.iter().map(|c| c[0]).fold(f32::MIN, f32::max);
        let min_y = corners.iter().map(|c| c[1]).fold(f32::MAX, f32::min);
        let max_y = corners.iter().map(|c| c[1]).fold(f32::MIN, f32::max);
        assert!(
            (max_x - min_x - 1.0).abs() < 1e-5,
            "width {}",
            max_x - min_x
        );
        assert!(
            (max_y - min_y - 2.0 * R).abs() < 1e-5,
            "height {}",
            max_y - min_y
        );
    }

    // -----------------------------------------------------------------------------------------
    // hex_uv
    // -----------------------------------------------------------------------------------------

    #[test]
    fn uv_at_unit_scale_is_x_and_y_over_sqrt_three() {
        let corner = [3.0, 6.0, 0.1];
        let uv = hex_uv(corner, 1.0);
        assert!((uv[0] - 3.0).abs() < 1e-6);
        assert!(
            (uv[1] - 6.0 / 3.0f32.sqrt()).abs() < 1e-5,
            "uv.y = {}",
            uv[1]
        );
    }

    #[test]
    fn uv_scales_linearly_with_the_layer_scale() {
        let corner = [3.0, 6.0, 0.1];
        let unit = hex_uv(corner, 1.0);
        let doubled = hex_uv(corner, 2.0);
        assert!((doubled[0] - unit[0] * 2.0).abs() < 1e-5);
        assert!((doubled[1] - unit[1] * 2.0).abs() < 1e-5);
    }

    // -----------------------------------------------------------------------------------------
    // build_hex_layer
    // -----------------------------------------------------------------------------------------

    #[test]
    fn an_empty_hex_list_builds_empty_buffers() {
        let (vertices, indices) = build_hex_layer(&[], UV_SCALE);
        assert!(vertices.is_empty());
        assert!(indices.is_empty());
    }

    #[test]
    fn one_hex_is_six_vertices_and_the_fan_in_original_order() {
        let (vertices, indices) = build_hex_layer(&[[0.0, 0.0, 0.0]], UV_SCALE);
        assert_eq!(vertices.len(), 6);
        assert_eq!(indices.len(), 12);
        // A hardcoded literal, deliberately NOT derived from the [`FAN`] constant under test (the
        // same reasoning as `corner_zero_matches_the_disassembled_literals_exactly`): reading the
        // expectation back off `FAN` itself would make a mutation to `FAN`'s own order invisible,
        // since the "expected" value would silently mutate right along with it.
        assert_eq!(
            indices,
            vec![1u16, 5, 0, 1, 4, 5, 1, 3, 4, 1, 2, 3],
            "sub_585DE0's own fan order: (1,5,0) (1,4,5) (1,3,4) (1,2,3)"
        );
        // Every corner really is a genuine neighbour of hex_corners's own output -- pin the
        // vertex positions against it directly rather than trusting the count alone.
        let corners = hex_corners([0.0, 0.0, 0.0]);
        for (k, vertex) in vertices.iter().enumerate() {
            assert_eq!(vertex.position, corners[k]);
            assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn two_adjacent_hexes_share_exactly_two_vertices() {
        // Two flat-same-z hexes one column step apart on an odd/even row pair really do touch
        // along one edge on this layout (`crate::logic::hex`'s odd-r offset): centre (0,0,0) and
        // its direction-0 neighbour (1,0,0) sit exactly `1.0` apart on X, matching the hex's own
        // `1.0`-wide extent measured above, so they share their east/west edge.
        let (vertices, indices) = build_hex_layer(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], UV_SCALE);
        assert_eq!(
            vertices.len(),
            10,
            "6 + 6 - 2 shared corners on the touching edge"
        );
        assert_eq!(indices.len(), 24, "12 indices per hex regardless of dedup");
        // Every index must be in range of the deduplicated vertex list.
        assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));
    }

    #[test]
    fn two_hexes_at_different_heights_do_not_dedup_at_all() {
        // The module doc's "relief is not conformed" case: same XY neighbour pair as above, but a
        // different Z on the second hex, so even a corner that WOULD coincide in XY diverges.
        let (vertices, _) = build_hex_layer(&[[0.0, 0.0, 0.0], [1.0, 0.0, 1.0]], UV_SCALE);
        assert_eq!(vertices.len(), 12, "no shared z means no shared corner");
    }

    #[test]
    fn a_repeated_identical_centre_dedupes_down_to_one_hexs_worth_of_vertices() {
        let (vertices, indices) = build_hex_layer(&[[5.0, 5.0, 0.0], [5.0, 5.0, 0.0]], UV_SCALE);
        assert_eq!(vertices.len(), 6);
        assert_eq!(indices.len(), 24);
    }

    #[test]
    fn uv_written_into_the_vertex_matches_hex_uv_for_that_corner() {
        let (vertices, _) = build_hex_layer(&[[2.0, -3.0, 0.0]], 1.0);
        for vertex in &vertices {
            assert_eq!(vertex.uv, hex_uv(vertex.position, 1.0));
        }
    }

    #[test]
    fn the_vertex_layout_is_tightly_packed() {
        assert_eq!(std::mem::size_of::<HexVertex>(), 8 * 4);
    }

    #[test]
    fn draw_order_puts_joint_first_and_front_last_matching_sub_585d60() {
        assert_eq!(DRAW_ORDER, [SLOT_JOINT, SLOT_PATH, SLOT_LAND, SLOT_FRONT]);
    }
}
