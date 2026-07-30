//! The GPU side of halo sprites: one dynamic vertex buffer, one pipeline, one draw call.
//!
//! Deliberately separate from `gpu.rs` rather than folded into its per-material machinery. Halos
//! are the only geometry in this renderer that is **rebuilt every frame** — their quads face the
//! camera and their size and colour follow camera distance and an occlusion fade
//! (`recon/HALO-EFFECTS.md`) — and `gpu.rs`'s draw packets are immutable snapshots uploaded once
//! at create time. Keeping the dynamic case in its own module leaves that invariant intact.
//!
//! All the maths lives in [`super::halo`], which knows nothing about wgpu; this module only moves
//! its output into a buffer.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::halo::{quad_corners, HaloInstance, HaloVisibility, QUAD_UVS};
use super::occlusion::OcclusionGeometry;

/// Vertices per halo: two triangles, unindexed, exactly as the original builds them.
const VERTICES_PER_HALO: usize = 6;

/// One vertex of a halo quad. Position is already in world space.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HaloVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Everything needed to draw one level's halos.
pub struct HaloPass {
    pipeline: wgpu::RenderPipeline,
    texture_bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    /// CPU-side staging, reused across frames so a frame allocates nothing.
    vertices: Vec<HaloVertex>,
    instances: Vec<HaloInstance>,
    visibility: Vec<HaloVisibility>,
    /// The level's solid geometry, for the camera->halo occlusion test.
    geometry: OcclusionGeometry,
    /// How many vertices the last [`Self::update`] produced; a fully faded-out level draws none.
    live_vertices: usize,
}

/// The GPU-side settings a [`HaloPass`] is built with, grouped so the constructor takes the
/// level's own data (instances and occluders) as its only loose arguments.
pub struct HaloPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// The sprite texture, already decoded to RGBA8.
    pub texture: &'a DecodedTexture,
    /// From the material's own `blendfunc`; see [`HaloPass::create`].
    pub blend: Option<wgpu::BlendState>,
}

impl HaloPass {
    /// Builds the pass for a level's halos.
    ///
    /// `blend` comes from the `halo` material's own `blendfunc` rather than being hardcoded to
    /// additive: the material is shipped data, and if it ever says something else the port follows
    /// it. Depth is tested but never written — an additive sprite that wrote depth would punch a
    /// hole in everything drawn after it.
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: HaloPassSetup<'_>,
        instances: Vec<HaloInstance>,
        geometry: OcclusionGeometry,
    ) -> Self {
        let HaloPassSetup {
            camera_layout,
            color_format,
            depth_format,
            texture,
            blend,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("halo shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("halo.wgsl").into()),
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("halo texture layout"),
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
            label: Some("halo sprite"),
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
        // `clampmap`, not `map`: the sprite is a radial gradient and repeating it would wrap the
        // opposite edge into the quad's corners.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("halo sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("halo texture"),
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
            label: Some("halo pipeline layout"),
            bind_group_layouts: &[camera_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("halo pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HaloVertex>() as wgpu::BufferAddress,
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
                // A camera-facing quad has no meaningful winding to cull by.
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
        let capacity = instances.len() * VERTICES_PER_HALO;
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("halo vertices"),
            contents: bytemuck::cast_slice(&vec![HaloVertex::default(); capacity.max(1)]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let visibility = vec![HaloVisibility::new(); instances.len()];
        Self {
            pipeline,
            texture_bind_group,
            vertex,
            vertices: Vec::with_capacity(capacity),
            instances,
            visibility,
            geometry,
            live_vertices: 0,
        }
    }

    /// How many halos this level placed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// How many halos contributed to the last [`Self::update`] — i.e. were neither occluded nor
    /// fully faded out. Diagnostic: this is what tells a test that the occlusion trace has not
    /// silently extinguished the whole level.
    #[must_use]
    pub fn visible_count(&self) -> usize {
        self.live_vertices / VERTICES_PER_HALO
    }

    /// Triangles in the occlusion hierarchy, for load-summary reporting.
    #[must_use]
    pub fn occluder_triangles(&self) -> usize {
        self.geometry.triangle_count()
    }

    /// Rebuilds every halo quad for the current camera and uploads them.
    ///
    /// A halo is traced against the level's solid geometry only when its own throttle is due
    /// ([`HaloVisibility::wants_trace`], 5 Hz in the original), which is what keeps a level's
    /// several hundred halos down to a handful of traces per frame.
    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        camera_position: Vec3,
        camera_right: Vec3,
        camera_up: Vec3,
        now: f32,
    ) {
        self.vertices.clear();
        for (index, instance) in self.instances.iter().enumerate() {
            let visibility = &mut self.visibility[index];
            let _ = index;
            if visibility.wants_trace(now) {
                let reachable = !self
                    .geometry
                    .occluded(camera_position.into(), instance.position);
                visibility.observe(now, reachable);
            }
            let brightness = visibility.brightness(now);
            if brightness <= 0.0 {
                continue;
            }
            let offset = Vec3::from(instance.position) - camera_position;
            let sample = instance.response.evaluate(offset.length());
            let corners = quad_corners(
                instance.position,
                camera_right.into(),
                camera_up.into(),
                sample.size,
            );
            let tint = sample.color_factor * brightness;
            let color = [
                instance.color[0] * tint,
                instance.color[1] * tint,
                instance.color[2] * tint,
                1.0,
            ];
            for (corner, uv) in corners.into_iter().zip(QUAD_UVS) {
                self.vertices.push(HaloVertex {
                    position: corner,
                    uv,
                    color,
                });
            }
        }
        self.live_vertices = self.vertices.len();
        if self.live_vertices > 0 {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
        }
    }

    /// Draws whatever the last [`Self::update`] produced. Nothing is drawn when every halo is
    /// occluded or the level placed none.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.live_vertices == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(1, &self.texture_bind_group, &[]);
        let bytes = (self.live_vertices * std::mem::size_of::<HaloVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        pass.draw(0..self.live_vertices as u32, 0..1);
    }
}
