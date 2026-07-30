// Halo sprites. The quad corners, size and colour are all computed on the CPU
// (`level/halo.rs`) and arrive here as finished world-space vertices, so this shader only
// projects them and samples the sprite texture.
//
// The colour attribute is what the original's `rgbGen vertex` reads: `sub_4E8650` writes one
// packed D3DCOLOR into all six vertices of the quad, already scaled by distance and by the
// occlusion fade.

// Must match `gpu.rs`'s `CameraUniform` layout exactly, and is spelled the same way
// `base_texture.wgsl` spells it: the trailing Rust-side padding is left out, because declaring it
// as a `vec3<f32>` here would push WGSL's own alignment rules to a 160-byte struct against the
// 144-byte buffer the CPU writes.
struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var halo_texture: texture_2d<f32>;
@group(1) @binding(1) var halo_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    out.uv = input.uv;
    out.color = input.color;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Gamma space throughout, like every other pipeline in this renderer: the original is a D3D7
    // fixed-function device blending 8-bit gamma bytes, and `blendfunc add` happens in the
    // hardware blender afterwards.
    let texel = textureSample(halo_texture, halo_sampler, input.uv);
    return vec4<f32>(texel.rgb * input.color.rgb, texel.a * input.color.a);
}
