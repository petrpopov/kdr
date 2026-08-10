//! The GPU side of `.mlf` text: one atlas texture, one dynamic vertex buffer, one draw call.
//!
//! **This is the first thing this port has ever drawn over the 3-D frame.** Until now every
//! message the game produced went to `eprintln!`, and `scene.rs` said so in as many words: "this
//! port has no overlay over the 3D frame at all... adding a wgpu text pass is a RENDERER task".
//! This is that pass, and it is the reason milestone M8 can start at all.
//!
//! All the arithmetic lives in [`crate::model::font`], which knows nothing about wgpu — the pen,
//! the metrics and the atlas rectangles are the engine's own integers (`sub_4B9580`). This module
//! only turns placed glyphs into quads.
//!
//! # Virtual pixels
//!
//! The interface is authored for **800x600** (43 screens, `Scripts/interface/*.txt`) and the fonts
//! are bitmaps sized for it: `smallest.mlf` is 11 pixels tall and stops being legible if it is
//! resampled. So text is laid out in that virtual space and the whole thing is stretched onto
//! whatever the window is, which is what the original gets for free by running at 800x600
//! fullscreen. The stretch is non-uniform (no letterboxing): a widget authored at `x = 799` must
//! stay at the right edge, and the original has no other mode.
//!
//! ⚠️ Deliberately **`FilterMode::Nearest`**. A bitmap font resampled bilinearly turns to mush at
//! anything other than 1:1, and the original does a blit, not a filtered stretch.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::model::font::Font;

/// The interface's authored resolution — every `Scripts/interface/*.txt` coordinate is in this
/// space, and so is everything this pass is handed.
pub const VIRTUAL_WIDTH: f32 = 800.0;
/// See [`VIRTUAL_WIDTH`].
pub const VIRTUAL_HEIGHT: f32 = 600.0;

/// Vertices per glyph: two triangles, unindexed, like every other quad in this renderer.
const VERTICES_PER_GLYPH: usize = 6;

/// One line of text to draw, in virtual pixels from the top-left.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLine {
    pub text: String,
    pub x: i32,
    pub y: i32,
    /// Straight RGBA multiplier over the atlas's coverage. The font itself is white
    /// ([`crate::model::font`]'s module doc), so this is the only place a colour comes from.
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct TextVertex {
    /// Virtual pixels, y down.
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Viewport {
    scale: [f32; 4],
}

/// One loaded font, uploaded, plus whatever lines the last [`TextPass::set_lines`] asked for.
pub struct TextPass {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    vertex: wgpu::Buffer,
    /// How many vertices the buffer can hold before it has to grow.
    capacity: usize,
    vertices: Vec<TextVertex>,
    live_vertices: usize,
    font: Font,
}

impl TextPass {
    /// Uploads `font`'s atlas as a single-channel texture and builds the pipeline.
    ///
    /// `R8Unorm`, not RGBA: the file IS one byte per pixel (`model::font`'s corpus test proves the
    /// tail length), and expanding it four-fold on the CPU only to throw three channels away in
    /// the shader would be the port inventing a format the data does not have.
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        color_format: wgpu::TextureFormat,
        font: Font,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("text shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("text.wgsl").into()),
        });
        let size = wgpu::Extent3d {
            width: font.atlas_width,
            height: font.atlas_height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("font atlas"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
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
            &font.atlas,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(font.atlas_width),
                rows_per_image: Some(font.atlas_height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("font sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            // See the module doc: a bitmap font must not be filtered.
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("text viewport"),
            contents: bytemuck::bytes_of(&Viewport {
                scale: [1.0 / VIRTUAL_WIDTH, 1.0 / VIRTUAL_HEIGHT, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("text layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("text bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("text pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TextVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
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
            // No depth at all: this runs after the level has been blitted to the frame.
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let capacity = 256 * VERTICES_PER_GLYPH;
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("text vertices"),
            contents: bytemuck::cast_slice(&vec![TextVertex::default(); capacity]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            pipeline,
            bind_group,
            uniform,
            vertex,
            capacity,
            vertices: Vec::with_capacity(capacity),
            live_vertices: 0,
            font,
        }
    }

    /// The font this pass draws with — its line height is what a caller stacks lines by
    /// (`sub_4B9F50`: `y += *(this + 3)`).
    #[must_use]
    pub fn font(&self) -> &Font {
        &self.font
    }

    /// How many glyph quads the last [`Self::set_lines`] produced. Diagnostic: this is what tells
    /// a test that a line of text really did turn into geometry rather than being silently
    /// dropped by a missing glyph.
    #[must_use]
    pub fn glyph_count(&self) -> usize {
        self.live_vertices / VERTICES_PER_GLYPH
    }

    /// Rebuilds every quad and uploads them. Cheap enough to run unconditionally: a message pane
    /// is a few dozen glyphs.
    pub fn set_lines(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, lines: &[TextLine]) {
        self.vertices.clear();
        let (aw, ah) = (self.font.atlas_width as f32, self.font.atlas_height as f32);
        for line in lines {
            for placed in self.font.layout_line(&line.text, line.x, line.y) {
                let glyph = placed.glyph;
                let (x0, y0) = (placed.screen_x as f32, placed.screen_y as f32);
                let (x1, y1) = (x0 + glyph.width as f32, y0 + glyph.height as f32);
                let (u0, v0) = (glyph.x as f32 / aw, glyph.y as f32 / ah);
                let (u1, v1) = (
                    (glyph.x + glyph.width) as f32 / aw,
                    (glyph.y + glyph.height) as f32 / ah,
                );
                let corners = [
                    ([x0, y0], [u0, v0]),
                    ([x1, y0], [u1, v0]),
                    ([x0, y1], [u0, v1]),
                    ([x1, y0], [u1, v0]),
                    ([x1, y1], [u1, v1]),
                    ([x0, y1], [u0, v1]),
                ];
                for (position, uv) in corners {
                    self.vertices.push(TextVertex {
                        position,
                        uv,
                        color: line.color,
                    });
                }
            }
        }
        self.live_vertices = self.vertices.len();
        if self.live_vertices == 0 {
            return;
        }
        if self.live_vertices > self.capacity {
            self.capacity = self.live_vertices.next_power_of_two();
            self.vertex = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("text vertices"),
                size: (self.capacity * std::mem::size_of::<TextVertex>()) as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // The bind group does not hold the vertex buffer, so replacing it needs no rebuild.
        }
        queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
    }

    /// Draws whatever the last [`Self::set_lines`] produced, into a pass that already holds the
    /// finished frame. `width`/`height` are the framebuffer's, and are only used to keep the
    /// 800x600 virtual space mapped onto it.
    pub fn draw<'pass>(&'pass self, queue: &wgpu::Queue, pass: &mut wgpu::RenderPass<'pass>) {
        if self.live_vertices == 0 {
            return;
        }
        queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&Viewport {
                scale: [1.0 / VIRTUAL_WIDTH, 1.0 / VIRTUAL_HEIGHT, 0.0, 0.0],
            }),
        );
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        let bytes = (self.live_vertices * std::mem::size_of::<TextVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        pass.draw(0..self.live_vertices as u32, 0..1);
    }
}
