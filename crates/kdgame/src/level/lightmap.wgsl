// Base texture x baked lightmap, the engine's 2x overbright multiply -- M2.1's folded fast path
// (design doc §3): the D3D7 two-stage `MODULATE2X` multitexture fold (`sub_4B4980`) collapses this
// exact base+lightmap pair into ONE draw, which is what this single shader reproduces.
//
// The shipped shaders pair an opaque base stage (`blendFunc ONE ZERO`) with a `map $lightmap`
// stage at `blendFunc DST_COLOR SRC_COLOR`. That resolves to base*light + light*base = 2*(base*light)
// -- NOT Quake's plain GL_DST_COLOR/GL_ZERO.
//
// The multiply happens in GAMMA space, not linear. The original is a fixed-function DirectDraw
// blend over 8-bit gamma-encoded framebuffer values; sRGB textures did not exist on that hardware.
// The distinction is not cosmetic: with a 2x overbright, a lightmap texel of 0.5 is meant to be
// NEUTRAL (0.5 * 2 = 1.0), which only holds in gamma space. Multiplying the linearized samples
// instead turns mid-grey into roughly 0.33 and crushes every level into near-black.
//
// Both textures upload as plain `Rgba8Unorm` (not sRGB) and the level's main pass renders into a
// non-sRGB intermediate target (design doc's blending-space decision, `gpu.rs`'s
// `LEVEL_COLOR_FORMAT`), so every sample here is already the raw gamma-encoded byte value and every
// store is too -- no gamma<->linear round trip is needed at all (M2.1 needed one only because it
// ran on then-sRGB textures/target; M2.5 moved the whole level render path off sRGB instead).
//
// File UVs already use a top-left origin, matching both the decoded texture's row order and the GPU
// convention (see `gpu.rs`'s module doc comment for the corpus measurement behind that), so this
// shader deliberately performs no flip. Only the base UV goes through the stage's `tcMod` chain
// (`tex_transform`): the engine never applies a texture matrix to a `$lightmap` stage
// (`sub_4B4BC0`: TEXTURETRANSFORMFLAGS = 0 for texture type 3).

struct CameraUniform {
    view_projection: mat4x4<f32>,
    // Declared only to reach the field after it; this pipeline derives no UVs from view space.
    view: mat4x4<f32>,
    // `KDR_DEBUG_LIGHTMAP_ONLY` (`gpu.rs`'s `LightmapDebug`): when non-negative, replaces the base
    // texture with that flat grey, leaving `grey * light * 2` -- the lightmap term alone. Under
    // `Overbright` (1.0) that is `2 * light`; under `Raw` (0.5, the overbright's neutral point) it
    // is the atlas texel verbatim. `-1.0` = off.
    debug_base_override: f32,
};

struct DrawUniform {
    model: mat4x4<f32>,
    // Unused here (the base stage always reads the first UV set); layout parity.
    uv_select: f32,
    reserved: f32,
    // Fragment discards when `alpha <= alpha_ref`; `-1.0` disables the test (M2.2 design doc §3).
    alpha_ref: f32,
    // `1.0` multiplies in the sampled lightmap texel as before; `0.0` substitutes the neutral
    // GAMMA-space value 0.5 instead, which this shader's `base * light * 2` formula reproduces as
    // exactly `base` -- a `nolightmap` material without a second pipeline permutation (§4).
    lightmap_enable: f32,
    // The base stage's `tcMod` chain (only `scale` ever reaches this pipeline).
    tex_transform: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;
@group(1) @binding(2) var lightmap_texture: texture_2d<f32>;
@group(1) @binding(3) var lightmap_sampler: sampler;
@group(2) @binding(0) var<uniform> draw: DrawUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) lm_uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) lm_uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);
    output.uv = (draw.tex_transform * vec4<f32>(input.uv, 0.0, 1.0)).xy;
    output.lm_uv = input.lm_uv;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var base = textureSample(base_texture, base_sampler, input.uv);
    if (base.a <= draw.alpha_ref) {
        discard;
    }
    // Diagnostic override applies AFTER the alpha test so cut-out materials keep their silhouette.
    if (camera.debug_base_override >= 0.0) {
        base = vec4<f32>(vec3<f32>(camera.debug_base_override), base.a);
    }
    let sampled_light = textureSample(lightmap_texture, lightmap_sampler, input.lm_uv);
    // Mixed in GAMMA space (both textures are raw gamma bytes already): 0.5 there is exactly the
    // neutral overbright value, which is what makes a `nolightmap` material
    // (draw.lightmap_enable == 0.0) reproduce `base` exactly below.
    let light = mix(vec3<f32>(0.5), sampled_light.rgb, draw.lightmap_enable);
    let blended = base.rgb * light * 2.0;
    // Clamping is implicit in the 8-bit render target, but be explicit so the value is defined.
    let clamped = clamp(blended, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(clamped, base.a);
}
