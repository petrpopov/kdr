// A placed character's skinned mesh (M4.5). Every vertex position arrives here already deformed
// and placed in world space (`level/skin_pass.rs`'s `SkinPass::update` samples the clip, skins the
// mesh via `crate::model::skin_mesh`, and adds the character's placement offset on the CPU), so
// this shader only projects it and samples the piece's own base-stage texture -- see
// `skin_pass.rs`'s module doc for why that is the ONLY stage this milestone draws, and why there is
// no lighting term at all (a skinned vertex carries no normal and always a flat white color).

// Must match `gpu.rs`'s `CameraUniform` layout exactly, spelled the way `particles.wgsl`/
// `halo.wgsl` spell it: the trailing Rust-side padding is left out, because declaring it as a
// `vec3<f32>` here would push WGSL's alignment rules past the buffer the CPU actually writes.
struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

// One `vec4` rather than a scalar plus padding, same reasoning as `particles.wgsl`'s own
// `MaterialUniform`: a uniform buffer binding is 16-byte aligned anyway.
struct MaterialUniform {
    // `x` is `alphaFunc`'s threshold: discard when `alpha <= alpha_ref`, `-1.0` disables the test.
    alpha_ref: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var skin_texture: texture_2d<f32>;
@group(1) @binding(1) var skin_sampler: sampler;
@group(1) @binding(2) var<uniform> material: MaterialUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    out.uv = input.uv;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Gamma space throughout, like every other pipeline in this renderer: the original is a D3D7
    // fixed-function device blending 8-bit gamma bytes.
    let texel = textureSample(skin_texture, skin_sampler, input.uv);
    if (texel.a <= material.alpha_ref.x) {
        discard;
    }
    return texel;
}
