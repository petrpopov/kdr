//! Конвейеры wgpu: шейдерные модули, варианты, гамма-рампа и вывод на экран.

use super::*;

pub(super) fn create_shader_module(device: &wgpu::Device, file_name: &str) -> wgpu::ShaderModule {
    let source = match file_name {
        "base_texture.wgsl" => include_str!("../base_texture.wgsl"),
        "lightmap.wgsl" => include_str!("../lightmap.wgsl"),
        "stage_lightmap.wgsl" => include_str!("../stage_lightmap.wgsl"),
        "reflection.wgsl" => include_str!("../reflection.wgsl"),
        other => unreachable!("no such level shader module: {other}"),
    };
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(file_name),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

pub(super) fn create_pipeline_layout(
    device: &wgpu::Device,
    layouts: &Layouts,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("level base texture"),
        bind_group_layouts: &[&layouts.camera, &layouts.texture, &layouts.draw],
        push_constant_ranges: &[],
    })
}

/// The compiled modules a [`PipelineKey::shader`] can select (M2.5 §1-§3, §5).
pub(super) struct Shaders<'a> {
    pub(super) texture: &'a wgpu::ShaderModule,
    pub(super) folded_lightmap: Option<&'a wgpu::ShaderModule>,
    pub(super) stage_lightmap: Option<&'a wgpu::ShaderModule>,
    /// Compiled unconditionally (unlike the two above): a `tcGen reflection` material is not
    /// gated on the level having a lightmap atlas.
    pub(super) reflection: &'a wgpu::ShaderModule,
}

/// Builds one pipeline per distinct key in `keys`, deduplicating (Task B5). Called once at
/// [`GpuLevel::create`] -- unlike pre-M2.5, main pipelines never need rebuilding afterward, since
/// their target format ([`LEVEL_COLOR_FORMAT`]) is constant (design doc's blending-space decision).
pub(super) fn build_pipelines(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    shaders: &Shaders<'_>,
    keys: impl IntoIterator<Item = PipelineKey>,
) -> HashMap<PipelineKey, wgpu::RenderPipeline> {
    let mut pipelines = HashMap::new();
    for key in keys {
        pipelines
            .entry(key)
            .or_insert_with(|| create_pipeline_variant(device, shaders, pipeline_layout, key));
    }
    pipelines
}

/// One `(shader, blend, cull, front_face, depth_write, depth_compare)` permutation of the level's
/// main pass (Task B5/M2.5 §1-§3, M2.7 item 1), always targeting the constant
/// [`LEVEL_COLOR_FORMAT`]. Recon `SHADER-RENDER-STATE.md`'s corpus measurement settles
/// `front_face: Cw` and the two-sided (`cull_mode: None`) default for `general/basis`; `key.cull`
/// and `key.front_face` arrive here already resolved per draw by [`effective_cull`]/
/// [`effective_front_face`] -- see their doc comments for how a `Floor::Unassigned` draw's own
/// [`FrontFacePolarity`] picks `key.front_face`, and how an ambiguous one still lands on
/// `CullMode::None` regardless of its material.
pub(super) fn create_pipeline_variant(
    device: &wgpu::Device,
    shaders: &Shaders<'_>,
    pipeline_layout: &wgpu::PipelineLayout,
    key: PipelineKey,
) -> wgpu::RenderPipeline {
    let shader = match key.shader {
        ShaderKind::Texture => shaders.texture,
        // `Layouts::new`/`shader_kind_for` guarantee these are only ever requested when the level
        // has an atlas, i.e. exactly when `GpuLevel::create` compiles them -- `expect` documents an
        // invariant, not a recoverable data-path condition.
        ShaderKind::FoldedLightmap => shaders
            .folded_lightmap
            .expect("folded-lightmap pipeline requested without a lightmapped level"),
        ShaderKind::StageLightmap => shaders
            .stage_lightmap
            .expect("stage-lightmap pipeline requested without a lightmapped level"),
        ShaderKind::Reflection => shaders.reflection,
    };
    let blend = blend_state(key.blend);
    let cull_mode = match key.cull {
        CullMode::None => None,
        CullMode::Back => Some(wgpu::Face::Back),
        CullMode::Front => Some(wgpu::Face::Front),
    };
    // Design doc §2: `LessEqual`, not `Less`. Multiple stages of one draw share identical
    // fragment depth (same triangle, same interpolated value); every stage after the first has
    // `ZWRITEENABLE` forced off but still depth-TESTS, so a plain `Less` compare would make it
    // impossible for any later stage to ever pass against the depth stage 0 just wrote.
    // Recon-confirmed, not merely a documented assumption: `recon/ANIMATION-AND-COLOR.md` Q5 reads
    // the shader compiler's own back end (`sub_4B2E00` @ `0x4b2e00`) setting the per-stage
    // `D3DRENDERSTATE_ZFUNC` field -- `v22 == 0` (depthFunc unspecified, the overwhelmingly common
    // case) takes `ZFUNC = 4 = D3DCMP_LESSEQUAL` directly, confirming `LessEqual` is the engine's own
    // default-when-unspecified value, not just a D3D7-device-default guess.
    let depth_compare = if key.depth_equal {
        wgpu::CompareFunction::Equal
    } else {
        wgpu::CompareFunction::LessEqual
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("level main pass"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32x3],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: LEVEL_COLOR_FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // Settled by corpus measurement, not lore: `SHADER-RENDER-STATE.md`'s "Winding
            // convention" section -- a `general/basis` triangle viewed from its own stored-normal
            // outward side is clockwise on screen in this port's actual camera/projection pipeline
            // 99.998% of the time, so `Cw` is front-facing for that geometry, and
            // `effective_front_face` always resolves `general/basis` (`Floor::Numbered`) draws to
            // exactly that. Since M2.7 item 1 this is no longer fixed for the whole render pass:
            // a placed-object (`Floor::Unassigned`) draw's `key.front_face` instead comes from its
            // own per-asset `FrontFacePolarity` vote (`effective_front_face`'s doc comment) -- the
            // recon doc's "Object-mesh winding — second measurement round" found the aggregate
            // 80.4%/19.4% split from `SHADER-RENDER-STATE.md`'s single-pass re-run is actually
            // bimodal per shared-mesh asset, so a per-draw choice is safe where one global value
            // was not.
            front_face: key.front_face,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: key.depth_write,
            depth_compare,
            stencil: Default::default(),
            // `zbias` (recon Q4) -- see `depth_bias_for`'s own doc comment for the mapping
            // decision.
            bias: depth_bias_for(key.zbias),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

/// Rust-side mirror of `present_blit.wgsl`'s `gamma_ramp` (kept for unit testing only -- the
/// shader is what actually runs on every frame). Recovered from raw disassembly of `sub_4ACDA0`
/// @ `0x4acda0` (Hex-Rays' SSE2 rendering of this function is unreliable, per recon
/// `LIGHTING-AND-GAMMA.md` Q2's own caveat): the original's per-entry formula is
/// `clamp(pow(i/255, 1/gamma_clamped) * 65535 - 1, 0, 65535)`, written identically into all three
/// (red/green/blue) 256-entry channel arrays of the `SetGammaRamp` LUT. This function evaluates
/// the same `pow(x, 1/gamma)` shape analytically over a normalized `[0,1]` value instead of
/// building a 256-entry 16-bit LUT (see the shader comment for why), and drops the recovered
/// `-1/65535` additive bias -- far below one 8-bit quantization step, and dropping it is what
/// makes `gamma == 1.0` an exact identity here (the original's own ramp, because of that bias,
/// is not quite).
#[cfg(test)]
pub(super) fn gamma_ramp(value: f32, gamma: f32) -> f32 {
    value.clamp(0.0, 1.0).powf(1.0 / gamma).clamp(0.0, 1.0)
}

/// The present/blit pass's own uniform (design doc's blending-space decision): whether the caller's
/// real `frame.format` is sRGB, and therefore needs the byte-preserving `gamma_to_linear`
/// pre-correction `present_blit.wgsl` applies before the hardware's automatic sRGB encode-on-store;
/// and `gamma`, the original's `system.video.gamma`-driven `SetGammaRamp` tone curve exponent
/// (recon `LIGHTING-AND-GAMMA.md` Q2, `sub_4ACDA0` @ `0x4acda0` -- see the shader's own file-level
/// comment for the recovered formula), already clamped by [`VideoConfig::gamma`].
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct BlitUniform {
    pub(super) apply_gamma_to_linear: f32,
    pub(super) gamma: f32,
    pub(super) _padding: [f32; 2],
}

pub(super) fn create_blit_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("level present blit"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

pub(super) fn create_blit_bind_group(
    device: &wgpu::Device,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform: &wgpu::Buffer,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level present blit"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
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
    })
}
