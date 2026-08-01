//! The GPU side of a placed, animated character (M4.5): one indexed vertex buffer per `.SKIN`
//! piece, rebuilt every frame from a sampled [`Pose`], one pipeline per piece's own material.
//!
//! Structurally this is [`super::particle_pass`] again -- the simulation (here, clip sampling and
//! skinning: [`crate::model::pose`] and [`crate::model::skin_mesh`]) knows nothing about wgpu, and
//! this module only turns its output into a buffer -- but with two differences forced by the data:
//!
//! * **Several materials, several *pieces*, not several *systems* sharing few materials.** A
//!   `.SKIN` piece IS its own material (`crate::model::skin_mesh`'s module doc): `hacker_base` has
//!   6 pieces (`hacker_body_shad`, `hacker_eye_shad`, `hacker_glass_shad`, `hacker_head_shad`,
//!   `hacker_legs_shad`, `hacker_mask_shad`), each with its own texture and its own resolved
//!   `blendfunc`/`alphaFunc` (`Shaders.sys/units.shader`). So this module keeps one [`PieceGroup`]
//!   per mesh piece rather than deduplicating by material name the way [`super::particle_pass`]
//!   does for its five shipped systems.
//! * **Indexed geometry.** A `.SKIN` piece ships a real triangle-index list
//!   (`crate::model::skin_mesh::MeshPiece::indices`), unlike a particle quad's six unindexed
//!   vertices -- so each [`PieceGroup`] carries its own `wgpu::Buffer` index buffer (uploaded once,
//!   the geometry topology never changes) alongside its per-frame vertex buffer.
//!
//! # Only the base stage draws
//!
//! `Shaders.sys/units.shader`'s character materials mostly ship a `map` base stage plus a
//! `$lightmap` stage (the level's own two-stage fold); `hacker_glass_shad` additionally carries a
//! `tcGen reflection` stage for its glass panel. This milestone draws ONLY the resolved base stage
//! (`ShaderDef::base_material`/`material_state`, exactly like `scene.rs`'s legacy single-stage
//! level path) for every piece:
//!
//! * `$lightmap` is skipped outright -- a character has no lightmap UV set at all (it is never
//!   read from a `.SKIN`), and modulating it against the LEVEL's atlas (the only lightmap this
//!   port has) would tint it by whatever texel happens to sit under the character's placement
//!   point, not by any light actually falling on it.
//! * `tcGen reflection` is not modeled here either -- see `oracle/KNOWN_DIVERGENCES.md`.
//!
//! # No lighting, no vertex color
//!
//! `crate::model::skin_mesh`'s own module doc: `sub_4567C0` never touches a normal (there is no
//! normal field anywhere below a skinned mesh) and every vertex color is `0xFFFFFFFF`. So
//! [`SkinVertex`] carries no color attribute at all, and `skin.wgsl`'s fragment shader is a bare
//! texture sample -- there is nothing to multiply it by.
//!
//! # Winding / culling
//!
//! Every pipeline here uses `cull_mode: None` (M4.5 scope): the port has not yet established a
//! measured front-face convention for skinned character geometry the way `winding.rs` did for
//! level geometry, and drawing both winding orders is the same "ignore cull for object-like
//! geometry" call the D3D7 render-state recon already made for placed level objects. See
//! `oracle/KNOWN_DIVERGENCES.md`.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::model::pose::{Clip, DEFAULT_ANISPEED};
use crate::model::skin_mesh::{BoneBinding, DeformedMesh, SkinMesh};

use super::assets::DecodedTexture;

/// One vertex of a skinned character's deformed mesh. Position is already in world space
/// ([`SkinPass::update`] adds the character's placement offset); there is no color attribute (see
/// the module doc's "No lighting, no vertex color" section).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SkinVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
}

/// Matches `skin.wgsl`'s `MaterialUniform`: `x` is the alpha-test threshold, the rest is padding
/// to the 16-byte uniform minimum (same convention as `particles.wgsl`'s own `MaterialUniform`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct MaterialUniform {
    alpha_ref: [f32; 4],
}

/// One `.SKIN` piece's material, already reduced to GPU terms by the caller -- this module never
/// has to know how `blendfunc`/`alphaFunc` are spelled in a `.shader` file.
pub struct SkinMaterialSetup<'a> {
    /// Only used to label the GPU objects, so a validation message names the piece a human can
    /// look up in `Shaders.sys/units.shader`.
    pub name: &'a str,
    /// The piece's base-stage texture, already decoded to RGBA8.
    pub texture: &'a DecodedTexture,
    /// From the material's own `blendfunc`, resolved through the same `blend_state` helper the
    /// level's stage pipelines and the particle/halo passes use.
    pub blend: Option<wgpu::BlendState>,
    /// `alphaFunc`'s threshold in "keep when `alpha > threshold`" form.
    pub alpha_test: Option<f32>,
}

/// The GPU-side settings a [`SkinPass`] is built with.
pub struct SkinPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
}

/// Everything needed to draw one `.SKIN` piece: its own pipeline/material bind group, its static
/// index buffer, and its per-frame vertex buffer plus the CPU staging [`Vec`] that fills it (reused
/// across frames, matching [`super::particle_pass::MaterialGroup`]'s "a frame allocates nothing"
/// convention).
struct PieceGroup {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    index_count: u32,
    vertex_count: usize,
    vertices: Vec<SkinVertex>,
}

/// Everything needed to draw one placed, animated character.
pub struct SkinPass {
    mesh: Arc<SkinMesh>,
    clip: Arc<Clip>,
    /// Resolved once at [`Self::create`] time: a [`BoneBinding`] only depends on bone NAMES, which
    /// are fixed for the whole lifetime of one [`Clip`] (`crate::model::skin_mesh`'s own doc), so
    /// there is no need to re-resolve it every frame the same clip keeps playing.
    binding: BoneBinding,
    /// Reused every frame ([`crate::model::skin_mesh::DeformedMesh`]'s own doc: allocates nothing).
    deformed: DeformedMesh,
    /// World-space placement, added to every deformed vertex position in [`Self::update`].
    position: Vec3,
    /// One entry per `mesh.pieces()` entry, same order.
    groups: Vec<PieceGroup>,
}

impl SkinPass {
    /// Builds the pass for one placed character.
    ///
    /// Depth is tested AND written: unlike halos/particles this is ordinary opaque geometry (see
    /// the module doc), so later opaque draws must be occluded by it and it must be occluded by
    /// them, in whichever order the level main pass submits them.
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: SkinPassSetup<'_>,
        mesh: Arc<SkinMesh>,
        clip: Arc<Clip>,
        materials: &[SkinMaterialSetup<'_>],
        position: [f32; 3],
    ) -> Self {
        let SkinPassSetup {
            camera_layout,
            color_format,
            depth_format,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("skin shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("skin.wgsl").into()),
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("skin material layout"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        // Repeat addressing, matching the level's own base-texture convention
        // (`base_texture.wgsl`'s sampler): a `.SKIN` piece samples its whole own texture, not a
        // shared atlas patch, so there is no cross-patch bleed risk that would call for clamping
        // (unlike the particle/halo sprite atlases, which clamp for exactly that reason).
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("skin sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("skin pipeline layout"),
            bind_group_layouts: &[camera_layout, &material_layout],
            push_constant_ranges: &[],
        });

        // `time_seconds = 0.0`: only bone NAMES matter for a binding (see `Self::binding`'s doc),
        // so any pose sampled from this clip resolves the identical binding.
        let initial_pose = clip.sample(0.0);
        let binding = mesh.bind_to(&initial_pose);
        let deformed = DeformedMesh::for_mesh(&mesh);

        let groups = mesh
            .pieces()
            .iter()
            .zip(materials)
            .map(|(piece, material)| {
                PieceGroup::create(
                    device,
                    queue,
                    &shader,
                    &pipeline_layout,
                    &material_layout,
                    &sampler,
                    piece.indices.clone(),
                    piece.uvs.len(),
                    PieceGroupSetup {
                        material,
                        color_format,
                        depth_format,
                    },
                )
            })
            .collect();

        Self {
            mesh,
            clip,
            binding,
            deformed,
            position: Vec3::from(position),
            groups,
        }
    }

    /// How many `.SKIN` pieces this character has.
    #[must_use]
    pub fn piece_count(&self) -> usize {
        self.groups.len()
    }

    /// Total vertex count across every piece -- diagnostic, mirrors
    /// [`super::halo_pass::HaloPass::visible_count`]'s role of telling a test the pass is actually
    /// producing geometry.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.groups.iter().map(|group| group.vertex_count).sum()
    }

    /// Samples the clip at the current animation time, re-deforms the mesh, and uploads the
    /// result.
    ///
    /// `clock_seconds * `[`DEFAULT_ANISPEED`] is the same already-scaled time domain
    /// [`Clip::sample`] expects (`crate::model::pose`'s own "Playback speed" doc section).
    ///
    /// TODO(M4.5): looping the single clip on its own duration is a stand-in for the original's
    /// upper layer, which re-picks a random clip from the same stance/weapon-class/action cell
    /// every time one finishes (`sub_44A000`, `rand() % count`) rather than replaying the same one
    /// -- see `crate::level::scene::load_character`'s doc comment.
    pub fn update(&mut self, queue: &wgpu::Queue, clock_seconds: f32) {
        let duration = self.clip.duration();
        let raw_time = clock_seconds * DEFAULT_ANISPEED;
        // `rem_euclid`, not `%`: `raw_time` is never negative in practice (`clock_seconds` only
        // ever increases), but this keeps a NaN-free non-negative result even if a caller pins a
        // negative clock for a test.
        let time = if duration > 0.0 {
            raw_time.rem_euclid(duration)
        } else {
            0.0
        };
        let pose = self.clip.sample(time);
        self.mesh.deform(&pose, &self.binding, &mut self.deformed);
        for (piece_index, group) in self.groups.iter_mut().enumerate() {
            let positions = self.deformed.piece(piece_index);
            let uvs = &self.mesh.pieces()[piece_index].uvs;
            group.vertices.clear();
            for (position, uv) in positions.iter().zip(uvs) {
                group.vertices.push(SkinVertex {
                    position: (self.position + *position).to_array(),
                    uv: *uv,
                });
            }
            queue.write_buffer(&group.vertex, 0, bytemuck::cast_slice(&group.vertices));
        }
    }

    /// Draws every piece, one indexed draw call each.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        for group in &self.groups {
            pass.set_pipeline(&group.pipeline);
            pass.set_bind_group(0, camera_bind_group, &[]);
            pass.set_bind_group(1, &group.bind_group, &[]);
            pass.set_vertex_buffer(0, group.vertex.slice(..));
            pass.set_index_buffer(group.index.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..group.index_count, 0, 0..1);
        }
    }
}

/// The per-piece half of [`PieceGroup::create`]'s arguments, grouped so the constructor keeps a
/// readable signature (mirrors [`super::particle_pass`]'s own `MaterialGroupSetup`).
struct PieceGroupSetup<'a> {
    material: &'a SkinMaterialSetup<'a>,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
}

impl PieceGroup {
    #[allow(clippy::too_many_arguments)]
    fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        material_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        indices: Vec<u16>,
        vertex_count: usize,
        setup: PieceGroupSetup<'_>,
    ) -> Self {
        let PieceGroupSetup {
            material,
            color_format,
            depth_format,
        } = setup;
        let texture = material.texture;
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("skin piece {}", material.name)),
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
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("skin material {}", material.name)),
            contents: bytemuck::bytes_of(&MaterialUniform {
                // `-1.0` disables the test, the same convention `base_texture.wgsl`/`particles.wgsl`
                // use.
                alpha_ref: [material.alpha_test.unwrap_or(-1.0), 0.0, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("skin bindings {}", material.name)),
            layout: material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&format!("skin pipeline {}", material.name)),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SkinVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: material.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // M4.5 scope: see the module doc's "Winding / culling" section.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let index_count = indices.len() as u32;
        let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("skin indices {}", material.name)),
            contents: bytemuck::cast_slice(if indices.is_empty() {
                &[0u16]
            } else {
                &indices
            }),
            usage: wgpu::BufferUsages::INDEX,
        });
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("skin vertices {}", material.name)),
            contents: bytemuck::cast_slice(&vec![SkinVertex::default(); vertex_count.max(1)]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            pipeline,
            bind_group,
            vertex,
            index,
            index_count,
            vertex_count,
            vertices: Vec::with_capacity(vertex_count),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The vertex struct is what the pipeline's `array_stride` and `vertex_attr_array` claim it
    /// is; a padded or reordered struct would silently shear every triangle.
    #[test]
    fn the_vertex_layout_is_tightly_packed() {
        assert_eq!(std::mem::size_of::<SkinVertex>(), 5 * 4);
        assert_eq!(std::mem::size_of::<MaterialUniform>(), 16);
    }
}
