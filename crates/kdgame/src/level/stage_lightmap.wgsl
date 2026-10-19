// An ordinary `$lightmap` stage of a general M2.5 multipass draw (design doc §3): samples the
// level's baked lightmap atlas through the SECOND UV set (`lm_uv`) and blends normally against
// whatever an earlier stage of the same draw already wrote -- via the hardware blender
// (`blendfunc dst_color src_color`), not the single-shader `base * light * 2` fold `lightmap.wgsl`
// performs for M2.1's dominant two-stage pattern. Two separate stages drawn this way (an opaque
// base stage, blend REPLACE, followed by this stage, blend DST_COLOR/SRC_COLOR) reproduce the
// exact same `2 * base * light` result algebraically: `result = light*base(dst) + base(dst)*light
// (src) = 2*base*light`, matching the fold's arithmetic without folding the two stages into one
// draw call.
//
// Colour stays gamma-encoded end to end (design doc's blending-space decision): both the atlas
// texture and this pass's render target are non-sRGB, so the sampled value is already exactly what
// the hardware blender needs -- no gamma<->linear round trip, unlike `lightmap.wgsl` before this
// milestone (which needed one only because it did the multiply inside a single shader on
// then-sRGB textures/target).

struct CameraUniform {
    view_projection: mat4x4<f32>,
};

struct DrawUniform {
    model: mat4x4<f32>,
    // Layout parity only: a `$lightmap` stage always reads the second UV set (`sub_4B4BC0`).
    uv_select: f32,
    reserved: f32,
    // Fragment discards when `alpha <= alpha_ref`; `-1.0` disables the test (design doc §3).
    alpha_ref: f32,
    // Unused by this shader; present so the Rust `DrawUniform` layout matches every other level
    // shader's (`base_texture.wgsl`/`lightmap.wgsl`).
    lightmap_enable: f32,
    // Present only to keep the Rust `DrawUniform` layout shared with every other level shader.
    // `$lightmap` stages use their atlas UVs verbatim: the engine sets no texture matrix for them
    // (`sub_4B4BC0`: TEXTURETRANSFORMFLAGS = 0 for texture type 3).
    tex_transform: mat4x4<f32>,
    color_multiplier: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
// Bindings 0/1 (the stage's own base texture) are declared by the OTHER shader modules this bind
// group is shared with (`base_texture.wgsl`/`lightmap.wgsl`); this shader only ever samples the
// atlas at 2/3, which is present in every texture's bind group whenever the level is lightmapped
// (the only condition under which a pipeline using this shader is ever built).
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
    @location(0) lm_uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);
    // Match the folded `lightmap.wgsl` path: atlas UVs are never material-scaled/transformed.
    output.lm_uv = input.lm_uv;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var sampled = textureSample(lightmap_texture, lightmap_sampler, input.lm_uv);
    sampled = sampled * draw.color_multiplier;
    if (sampled.a <= draw.alpha_ref) {
        discard;
    }
    return sampled;
}
