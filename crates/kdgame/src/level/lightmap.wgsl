// Base texture x baked lightmap, the engine's 2x overbright multiply.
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
// wgpu hands this shader linearized values because both maps are sRGB textures, so it converts
// them back to gamma, does the engine's arithmetic, and converts the result back to linear for the
// sRGB render target to re-encode.
//
// File UVs already use a top-left origin, matching both the decoded texture's row order and the GPU
// convention (see `gpu.rs`'s module doc comment for the corpus measurement behind that), so this
// shader deliberately performs no flip. Only the base UV is scaled by the material's uv_scale: the
// lightmap stage carries no tcMod/tcGen in any shipped shader.

struct CameraUniform {
    view_projection: mat4x4<f32>,
};

struct DrawUniform {
    model: mat4x4<f32>,
    uv_scale: vec2<f32>,
    // Fragment discards when `alpha <= alpha_ref`; `-1.0` disables the test (M2.2 design doc §3).
    alpha_ref: f32,
    // `1.0` multiplies in the sampled lightmap texel as before; `0.0` substitutes the neutral
    // GAMMA-space value 0.5 instead, which this shader's `base * light * 2` formula reproduces as
    // exactly `base` -- a `nolightmap` material without a second pipeline permutation (§4).
    lightmap_enable: f32,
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
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) lm_uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);
    output.uv = input.uv * draw.uv_scale;
    output.lm_uv = input.lm_uv;
    return output;
}

fn linear_to_gamma(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c < vec3<f32>(0.0031308);
    let low = c * 12.92;
    let high = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, cutoff);
}

fn gamma_to_linear(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c < vec3<f32>(0.04045);
    let low = c / 12.92;
    let high = pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, cutoff);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let base = textureSample(base_texture, base_sampler, input.uv);
    if (base.a <= draw.alpha_ref) {
        discard;
    }
    let sampled_light = textureSample(lightmap_texture, lightmap_sampler, input.lm_uv);
    // Mixed in GAMMA space: 0.5 there is exactly the neutral overbright value, which is what makes
    // a `nolightmap` material (draw.lightmap_enable == 0.0) reproduce `base` exactly below.
    let gamma_light = mix(vec3<f32>(0.5), linear_to_gamma(sampled_light.rgb), draw.lightmap_enable);
    let blended = linear_to_gamma(base.rgb) * gamma_light * 2.0;
    // Clamping is implicit in the 8-bit render target, but be explicit so the value is defined.
    let clamped = clamp(blended, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(gamma_to_linear(clamped), base.a);
}
