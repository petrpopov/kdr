//! The GPU side of the interface: one pipeline, one dynamic vertex buffer, one draw call per run
//! of quads that share a texture.
//!
//! **This is the pass that puts the widget engine on the screen.** All of its arithmetic lives in
//! [`super::ui`], which knows nothing about wgpu — this module only turns clipped blits into quads
//! and keeps the texture cache. The split is the one [`super::halo`]/[`super::halo_pass`] already
//! established.
//!
//! # Draw order is not negotiable and is therefore never sorted
//!
//! The original walks a `Widget`'s children from the HEAD of a doubly linked list, so the LAST row
//! of `Scripts/interface/<Screen>.txt` lies on top ("raise", slot 5 `sub_4BA6F0`, is a move to the
//! TAIL). Batching by texture would reorder that. Instead the quad list is walked in order and a
//! new draw begins whenever the texture changes — a HUD costs a handful of draws, and a paragraph
//! of any length costs exactly one because its glyphs all share their face's atlas.
//!
//! ⚠️ Deliberately **`FilterMode::Nearest`**. The original blits `RECT` to `RECT` at 1:1, the
//! fonts are bitmaps (`smallest.mlf` is 11 pixels tall), and the colour key in `ui.wgsl` needs a
//! texel to arrive bit-exact.

use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::ui::{UiBlend, UiFrame};

/// Vertices per quad: two triangles, unindexed, like every other quad in this renderer.
const VERTICES_PER_QUAD: usize = 6;

/// ⭐ TD-V02: префикс ключей, которые [`UiPass::set_frame`] перезаливает КАЖДЫЙ кадр вместо
/// кеша «один раз навсегда». Единственный потребитель — кадр сюжетного ролика, который
/// [`GameScene`](super::scene::GameScene) кладёт в интерфейсный слой, пока фильм играет
/// поверх уровня: контент у него свой каждый кадр, а слот в кеше — один и тот же.
pub const EPHEMERAL_KEY_PREFIX: &str = "kdr:ephemeral:";

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct UiVertex {
    /// Absolute device pixels, y down.
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
    /// [`UiBlend`] as its discriminant.
    blend: u32,
    /// Padding to a 16-byte multiple, so the stride needs no implicit rounding.
    _pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Viewport {
    scale: [f32; 4],
}

/// One contiguous span of quads sharing a texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    slot: usize,
    first_vertex: u32,
    vertices: u32,
}

/// Everything needed to draw the interface over a finished frame.
pub struct UiPass {
    pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    viewport_bind_group: wgpu::BindGroup,
    /// Texture bind groups, indexed by slot; `slots` maps a frame's key onto one.
    bind_groups: Vec<wgpu::BindGroup>,
    slots: HashMap<String, usize>,
    vertex: wgpu::Buffer,
    capacity: usize,
    vertices: Vec<UiVertex>,
    runs: Vec<Run>,
    pictures: usize,
    glyphs: usize,
    viewport: (u32, u32),
    /// ⭐ Whether the colour attachment this pass was built for encodes sRGB on write.
    ///
    /// **Measured defect, 2026-08-11.** The pass uploaded every interface picture as
    /// [`wgpu::TextureFormat::Rgba8Unorm`] — "gamma-encoded bytes kept raw" — while
    /// `GameScene::render` hands it `frame.format`, which is the SURFACE format and is sRGB. The
    /// bytes were therefore declared linear, sampled unchanged, and encoded a second time on the
    /// way out. Same pixels of `GameScreen/metal.tga` under `weapon_icon`, before the fix:
    ///
    /// | source byte | on screen | `1.055·c^(1/2.4) − 0.055` of the source |
    /// |---|---|---|
    /// | `(26,11,18)` | `(88,59,75)` | `(90,60,76)` |
    /// | `(99,41,70)` | `(168,112,144)` | `(167,111,143)` |
    ///
    /// The fix is one round trip, not a shader tweak: declare the textures
    /// [`wgpu::TextureFormat::Rgba8UnormSrgb`] so the sampler DECODES them, and let the sRGB target
    /// re-encode. The colour key survives it exactly — cyan is `0x00`/`0xFF` per channel and both
    /// end points of the transfer curve are fixed (`0 → 0.0`, `255 → 1.0`).
    ///
    /// The per-quad colour needs the same treatment for the opposite reason: a glyph writes
    /// `text_color` straight out, so it has to arrive linear to come back as the byte the table
    /// authored. `ui.wgsl` does that under this flag.
    ///
    /// `false` for a linear attachment (an offscreen capture in `Rgba8Unorm`), where the original
    /// pipeline's "bytes straight through" is already what happens.
    srgb_target: bool,
}

impl UiPass {
    /// Builds the pipeline. No textures yet — they arrive with the first [`Self::set_frame`] and
    /// are cached by key from then on, exactly as `SurfaceMgr` caches a loaded `.tga` by file name
    /// (`sub_4BCAF0`).
    pub fn create(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> UiPass {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()),
        });
        let viewport_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui viewport layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // FRAGMENT too: the sRGB flag in `scale.z` is read by the fragment stage
                // (`UiPass::srgb_target`).
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui viewport"),
            contents: bytemuck::bytes_of(&Viewport {
                scale: [1.0, 1.0, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let viewport_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui viewport"),
            layout: &viewport_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            // See the module doc: a 1:1 blit and an exact colour key both need this.
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui pipeline layout"),
            bind_group_layouts: &[&viewport_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x2,
                        2 => Float32x4,
                        3 => Uint32,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            // No depth: this runs after the level has been blitted to the frame.
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let srgb_target = color_format.is_srgb();
        let capacity = 512 * VERTICES_PER_QUAD;
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui vertices"),
            contents: bytemuck::cast_slice(&vec![UiVertex::default(); capacity]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        UiPass {
            pipeline,
            texture_layout,
            sampler,
            uniform,
            viewport_bind_group,
            bind_groups: Vec::new(),
            slots: HashMap::new(),
            vertex,
            capacity,
            vertices: Vec::with_capacity(capacity),
            runs: Vec::new(),
            pictures: 0,
            glyphs: 0,
            viewport: (0, 0),
            srgb_target,
        }
    }

    /// Whether this pass decodes its textures on sample — see [`UiPass::srgb_target`].
    #[must_use]
    pub fn is_srgb_target(&self) -> bool {
        self.srgb_target
    }

    /// How many picture quads the last [`Self::set_frame`] produced.
    #[must_use]
    pub fn pictures_drawn(&self) -> usize {
        self.pictures
    }

    /// How many glyph quads it produced. Diagnostic: this is what tells a test that a string
    /// really became geometry rather than being dropped by a missing font.
    #[must_use]
    pub fn glyphs_drawn(&self) -> usize {
        self.glyphs
    }

    /// Both together.
    #[must_use]
    pub fn quads_drawn(&self) -> usize {
        self.pictures + self.glyphs
    }

    /// How many distinct textures the cache holds. A HUD needs a couple of dozen and they are
    /// uploaded once for the life of the pass.
    #[must_use]
    pub fn textures_cached(&self) -> usize {
        self.bind_groups.len()
    }

    /// Uploads whatever textures the frame introduces and rebuilds every quad.
    ///
    /// `width`/`height` are the framebuffer's (PHYSICAL pixels), and — together with the ortho
    /// projection built from them below — they are the WHOLE coordinate system of the pass.
    ///
    /// ⭐ HiDPI: `ui_scale` (a WHOLE factor, `skin_ui::scene::GpuFrame::whole_ui_scale`) is the
    /// one knob of the whole story. The widget engine (`super::ui`, the HUD, the in-game screens)
    /// lays out in LOGICAL pixels — `frame.width / ui_scale × frame.height / ui_scale` — because
    /// a 640×480 HUD dropped into a 2560×1600 retina framebuffer 1:1 is the "HUD is incredibly
    /// small" defect the owner measured. Every quad destination is multiplied back by `ui_scale`
    /// HERE, the single seam between the two spaces, so the layout the scene computed lands on
    /// exactly `ui_scale`× larger physical pixels while the ortho stays physical. A whole factor
    /// keeps the multiply exact (integer × integer), so shipped pixel art is never resampled
    /// unevenly — the same reasoning `skin_ui::window::letterbox` snaps its scale with.
    /// `ui_scale == 1` multiplies by `1.0`, which is the identity: byte-for-byte today's quads.
    ///
    /// ⭐ TD-V02: ключи с префиксом [`EPHEMERAL_KEY_PREFIX`] — кадр фильма — НЕ кешируются:
    /// каждый такой ключ перезаливается заново в свой же слот. Обычный кеш «загрузил один
    /// раз навсегда» держал бы первый кадр ролика до конца показа; эфемерный ключ и держит
    /// размер кеша постоянным, и каждый кадр доезжает до GPU.
    pub fn set_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &UiFrame,
        width: u32,
        height: u32,
        ui_scale: u32,
    ) {
        // Frame-local texture index -> cache slot.
        let mut mapping: Vec<usize> = Vec::with_capacity(frame.textures.len());
        for texture in &frame.textures {
            let ephemeral = texture.key.starts_with(EPHEMERAL_KEY_PREFIX);
            let slot = match self.slots.get(&texture.key) {
                Some(slot) if !ephemeral => *slot,
                Some(slot) => {
                    self.bind_groups[*slot] = upload(
                        device,
                        queue,
                        &self.texture_layout,
                        &self.sampler,
                        &texture.key,
                        &texture.image,
                        self.srgb_target,
                    );
                    *slot
                }
                None => {
                    let slot = self.bind_groups.len();
                    let bind_group = upload(
                        device,
                        queue,
                        &self.texture_layout,
                        &self.sampler,
                        &texture.key,
                        &texture.image,
                        self.srgb_target,
                    );
                    self.bind_groups.push(bind_group);
                    self.slots.insert(texture.key.clone(), slot);
                    slot
                }
            };
            mapping.push(slot);
        }

        self.vertices.clear();
        self.runs.clear();
        self.pictures = 0;
        self.glyphs = 0;
        for quad in &frame.quads {
            let Some(&slot) = mapping.get(quad.texture) else {
                continue;
            };
            let Some(texture) = frame.textures.get(quad.texture) else {
                continue;
            };
            let (atlas_width, atlas_height) = (
                texture.image.width.max(1) as f32,
                texture.image.height.max(1) as f32,
            );
            // ⭐ HiDPI: logical layout pixels → physical framebuffer pixels. See this method's
            // doc; `k == 1.0` makes the multiply the identity, so scale-1 hosts are untouched.
            let k = ui_scale.max(1) as f32;
            let (x0, y0) = (quad.dst[0] as f32 * k, quad.dst[1] as f32 * k);
            let (x1, y1) = (quad.dst[2] as f32 * k, quad.dst[3] as f32 * k);
            let u0 = quad.src[0] as f32 / atlas_width;
            let v0 = quad.src[1] as f32 / atlas_height;
            let u1 = quad.src[2] as f32 / atlas_width;
            let v1 = quad.src[3] as f32 / atlas_height;
            let blend = quad.blend as u32;
            match quad.blend {
                UiBlend::Picture => self.pictures += 1,
                UiBlend::Glyph => self.glyphs += 1,
            }
            let first_vertex = self.vertices.len() as u32;
            match self.runs.last_mut() {
                Some(run) if run.slot == slot => run.vertices += VERTICES_PER_QUAD as u32,
                _ => self.runs.push(Run {
                    slot,
                    first_vertex,
                    vertices: VERTICES_PER_QUAD as u32,
                }),
            }
            for (position, uv) in [
                ([x0, y0], [u0, v0]),
                ([x1, y0], [u1, v0]),
                ([x0, y1], [u0, v1]),
                ([x1, y0], [u1, v0]),
                ([x1, y1], [u1, v1]),
                ([x0, y1], [u0, v1]),
            ] {
                self.vertices.push(UiVertex {
                    position,
                    uv,
                    color: quad.color,
                    blend,
                    _pad: [0; 3],
                });
            }
        }

        if self.vertices.len() > self.capacity {
            self.capacity = self.vertices.len().next_power_of_two();
            self.vertex = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ui vertices"),
                size: (self.capacity * std::mem::size_of::<UiVertex>()) as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // The bind groups do not hold the vertex buffer, so replacing it needs no rebuild.
        }
        if !self.vertices.is_empty() {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
        }
        if self.viewport != (width, height) {
            self.viewport = (width, height);
            queue.write_buffer(
                &self.uniform,
                0,
                bytemuck::bytes_of(&Viewport {
                    scale: [
                        1.0 / width.max(1) as f32,
                        1.0 / height.max(1) as f32,
                        // z carries the sRGB flag -- see `UiPass::srgb_target`.
                        f32::from(u8::from(self.srgb_target)),
                        0.0,
                    ],
                }),
            );
        }
    }

    /// Draws whatever the last [`Self::set_frame`] produced, into a pass that already holds the
    /// finished frame.
    pub fn draw<'pass>(&'pass self, pass: &mut wgpu::RenderPass<'pass>) {
        if self.vertices.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.viewport_bind_group, &[]);
        let bytes = (self.vertices.len() * std::mem::size_of::<UiVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        for run in &self.runs {
            let Some(bind_group) = self.bind_groups.get(run.slot) else {
                continue;
            };
            pass.set_bind_group(1, bind_group, &[]);
            pass.draw(run.first_vertex..run.first_vertex + run.vertices, 0..1);
        }
    }
}

/// One texture into the cache. A free function rather than a method so the caller can push the
/// result straight into [`UiPass::bind_groups`] without holding `&self` across the `&mut`.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    key: &str,
    image: &DecodedTexture,
    srgb_target: bool,
) -> wgpu::BindGroup {
    let size = wgpu::Extent3d {
        width: image.width.max(1),
        height: image.height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(key),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // ⭐ The interface's bytes are ALREADY gamma-encoded (they came out of a `.tga` authored
        // for a DirectDraw surface that never heard of sRGB), so against an sRGB attachment they
        // must be DECODED on sample and re-encoded on write -- a round trip that returns the
        // original byte. Declaring them linear here was a measured double encode; see
        // `UiPass::srgb_target` for the numbers. Against a linear attachment nothing must happen
        // to them at all, which is what `Rgba8Unorm` does.
        //
        // Alpha is exempt from the transfer function in BOTH formats, so a `.mlf` glyph atlas --
        // whose byte is coverage, not colour, and which is read through `.a` alone -- is
        // unaffected either way.
        format: if srgb_target {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if !image.rgba.is_empty() {
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(image.width.max(1) * 4),
                rows_per_image: Some(image.height.max(1)),
            },
            size,
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(key),
        layout,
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
    })
}
