// A `tcGen reflection` stage of a general M2.5 multipass draw (design doc §5, Task 6; recon
// `MULTIPASS-AND-SKY.md` Q2, `sub_4B4A90`). The original's D3D7 fixed-function device sets
// `D3DTSS_TEXCOORDINDEX = D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR` (0x20000) and
// `D3DTSS_TEXTURETRANSFORMFLAGS = D3DTTFF_COUNT3`: the device auto-generates a 3-component
// reflection vector, in CAMERA (view) SPACE, from the interpolated vertex normal and the eye
// vector, and feeds it to the texture stage as (u, v, w). `COUNT3` performs no [0,1] remap -- the
// stage consumes the raw generated components and the sampler's own wrap/clamp mode does the rest.
// This shader reproduces that derivation directly, entirely in the vertex stage:
//
//   1. Transform the object-space vertex normal into view space via `camera.view * draw.model`'s
//      rotation part.
//   2. In view space the eye sits at the origin, so the vector from the eye to the vertex IS the
//      view-space position itself; normalize it for the incident vector `I`.
//   3. Reflect `I` about the view-space normal `N` (WGSL's built-in `reflect`, the same
//      `R = I - 2 * dot(N, I) * N` a D3D7 device computes).
//   4. Sample with `R.xy` as the texture coordinate -- unscaled and unremapped, exactly as
//      `D3DTTFF_COUNT3` + a 2D texture stage behaves.
//
// DOCUMENTED ASSUMPTIONS (recon pins the mechanism, not these specifics -- see
// `oracle/KNOWN_DIVERGENCES.md`'s M2.5 Chunk 2 entry):
// - The normal transform uses the plain 3x3 rotation/scale part of `view * model`, not its
//   inverse-transpose. Exact for every rigid placement (rotation + translation + uniform scale);
//   a non-uniform-scale placement would distort the reflected direction. Fixed-function T&L does
//   this transform in hardware, and no recon evidence pins its exact convention.
// - Which two of the three D3D-generated components a 2D stage samples (assumed u=R.x, v=R.y) and
//   their sign. Verified only by visual comparison against a shipped reflective material, not
//   recon-confirmed -- see the M2.5 Chunk 2 report for exactly what was compared.

struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    // `KDR_DEBUG_LIGHTMAP_ONLY` (`gpu.rs`'s `LightmapDebug`): when non-negative, replaces this
    // stage's sampled RGB with that flat grey. `gpu.rs` already skips every reflection stage that
    // is not the first stage of its draw under that diagnostic; this covers the one that is.
    debug_base_override: f32,
};

struct DrawUniform {
    model: mat4x4<f32>,
    // Unused by this shader: a reflection UV is generated, not read off the vertex.
    // Present so the Rust `DrawUniform` layout matches every other level shader's.
    uv_select: f32,
    // YOLO «современное стекло»: `> 0` — цвет отражения умножается на Френеля (усиление = значение);
    // `0.0` — как у оригинала, `fresnel` ниже равен ровно 1.0.
    reflection_fresnel: f32,
    // Fragment discards when `alpha <= alpha_ref` (design doc §3); `-1.0` disables the test.
    alpha_ref: f32,
    // Unused by this shader; present for the same layout-parity reason as `uv_select`.
    lightmap_enable: f32,
    // The stage's `tcMod` chain (see `base_texture.wgsl`), applied to the generated reflection
    // vector. 460 shipped reflection stages carry a `tcMod scale`.
    tex_transform: mat4x4<f32>,
    color_multiplier: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;
@group(2) @binding(0) var<uniform> draw: DrawUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // GpuVertex always carries the lightmap UV set; this pipeline ignores it -- `tcGen reflection`
    // and `$lightmap` never co-occur in one stage in the shipped corpus.
    @location(2) lm_uv: vec2<f32>,
    @location(3) normal: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) fresnel: f32,
};

// Avoids NaN from `normalize(vec3(0.0))`: `GpuVertex::normal`'s fallback and `position_view` are
// both effectively never zero on shipped data (see `gpu.rs`'s doc comments), but this keeps the
// shader itself panic/NaN-free regardless of what a modded asset might supply.
fn safe_normalize(v: vec3<f32>) -> vec3<f32> {
    let length_squared = dot(v, v);
    return select(vec3<f32>(0.0, 0.0, 1.0), v * inverseSqrt(length_squared), length_squared > 1e-12);
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    // Same expression, same evaluation order as every other level shader: `(VP * M) * v`, not
    // `VP * (M * v)`. The two round differently in the last bit of depth, and this stage is drawn
    // over the base pass with `LessEqual` -- a one-ulp mismatch made the reflection layer z-fight
    // its own surface and flicker on every slight camera move (cars, water). `@invariant` below
    // keeps the compiler from re-associating it per pipeline.
    output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);
    let world_position = draw.model * vec4<f32>(input.position, 1.0);

    let view_model = camera.view * draw.model;
    let normal_view = safe_normalize((view_model * vec4<f32>(input.normal, 0.0)).xyz);
    let position_view = (camera.view * world_position).xyz;
    // The eye is the view-space origin, so `position_view` IS the eye-to-vertex vector already.
    let incident = safe_normalize(position_view);
    let reflected = reflect(incident, normal_view);
    // D3D7 feeds the 3-component camera-space reflection vector into the texture matrix as
    // (x, y, z, 1), so the row-2 "translation" the engine writes (`a4[8]`, `a4[9]` in `sub_4B3C80`)
    // is multiplied by z, not by 1. That translation sits in glam's translation column here, hence
    // z goes into w. D3D camera space looks down +z; the port's right-handed view looks down -z.
    output.uv = (draw.tex_transform * vec4<f32>(reflected.x, reflected.y, 0.0, -reflected.z)).xy;
    // Приближение Шлика: у стекла в лоб отражение слабое, к краю (скользящий взгляд) растёт. Двустороннее: `abs`. Выключено — ровно 1.0.
    let facing = abs(dot(normal_view, incident));
    let schlick = 0.06 + 0.94 * pow(1.0 - clamp(facing, 0.0, 1.0), 4.0);
    output.fresnel = select(1.0, draw.reflection_fresnel * schlick, draw.reflection_fresnel > 0.0);
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var sampled = textureSample(base_texture, base_sampler, input.uv);
    sampled = sampled * draw.color_multiplier;
    sampled = vec4<f32>(sampled.rgb * input.fresnel, sampled.a);
    if (sampled.a <= draw.alpha_ref) {
        discard;
    }
    // Diagnostic override applies AFTER the alpha test so cut-out materials keep their silhouette.
    if (camera.debug_base_override >= 0.0) {
        return vec4<f32>(vec3<f32>(camera.debug_base_override), sampled.a);
    }
    return sampled;
}
