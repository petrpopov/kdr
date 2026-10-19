struct CameraUniform {
    view_projection: mat4x4<f32>,
    // Declared only to reach the field after it; this pipeline derives no UVs from view space.
    view: mat4x4<f32>,
    // `KDR_DEBUG_LIGHTMAP_ONLY` (`gpu.rs`'s `LightmapDebug`): when non-negative, replaces this
    // stage's sampled RGB with that flat grey so only the lightmap term survives. `-1.0` = off.
    debug_base_override: f32,
};

struct DrawUniform {
    model: mat4x4<f32>,
    // 1.0: the stage reads the vertex's SECOND UV set, remapped by `second_uv` back to the level
    // file's own coordinates -- a map layer the 1.64 engine folds onto texture stage 1, where
    // `D3DTSS_TEXCOORDINDEX` = the stage number (`sub_4B4A90` @ 0x4B4AAC). 0.0: the first set.
    uv_select: f32,
    reserved: f32,
    // Fragment discards when `alpha <= alpha_ref`; `-1.0` disables the test (M2.2 design doc §3).
    alpha_ref: f32,
    // Unused by this non-lightmapped pipeline; present so the Rust `DrawUniform` layout matches
    // `lightmap.wgsl`'s.
    lightmap_enable: f32,
    // The stage's whole `tcMod` chain (`scale`/`rotate`/`scroll` in file order), composed on the
    // CPU (`tex_transform_matrix`, `sub_4B3C80`); the identity matrix for a stage with no tcMod.
    tex_transform: mat4x4<f32>,
    // M2.6: `rgbGen`/`alphaGen wave`'s per-draw grayscale-plus-alpha tint (recon
    // `ANIMATION-AND-COLOR.md` Q1); `vec4(1.0)` (a no-op multiply) for a stage with no wave
    // `rgbGen`/`alphaGen`.
    color_multiplier: vec4<f32>,
    // (scale.u, scale.v, offset.u, offset.v): second UV set -> level-file coordinates.
    second_uv: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;
@group(2) @binding(0) var<uniform> draw: DrawUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // GpuVertex always carries the second (lightmap) UV set; read only when `uv_select` says so.
    @location(2) lm_uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    // Column-vector glam form: the model acts first, then the camera projection.
    output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);
    let second = input.lm_uv * draw.second_uv.xy + draw.second_uv.zw;
    let uv = select(input.uv, second, draw.uv_select > 0.5);
    output.uv = (draw.tex_transform * vec4<f32>(uv, 0.0, 1.0)).xy;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var sampled = textureSample(base_texture, base_sampler, input.uv);
    // M2.6 (recon Q1): AMBIENT-tint equivalent -- multiplies in AFTER the sample, so the alpha
    // test below sees the final (post-`alphaGen wave`) alpha, matching the fixed-function
    // pipeline's own ALPHAOP-then-ALPHATESTENABLE order.
    sampled = sampled * draw.color_multiplier;
    if (sampled.a <= draw.alpha_ref) {
        discard;
    }
    // Diagnostic override applies AFTER the alpha test so cut-out materials keep their silhouette.
    if (camera.debug_base_override >= 0.0) {
        return vec4<f32>(vec3<f32>(camera.debug_base_override), sampled.a);
    }
    return sampled;
}
