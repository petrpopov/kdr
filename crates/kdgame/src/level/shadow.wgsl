// Character shadow quads. Every corner, UV and colour is computed on the CPU
// (`level/shadow_pass.rs`) and arrives here as a finished world-space vertex, so this shader only
// projects it, samples that body's OWN rasterized silhouette (`ComplexShadow`: one array layer per
// placed body, RGB zero and the outline entirely in the alpha channel), and applies the material's
// own `alphafunc gt0` (`Shaders.sys/shaders.shader`'s `person_complex_shadow`).

// Must match `gpu.rs`'s `CameraUniform` layout exactly, spelled the way `halo.wgsl`/`particles.wgsl`
// spell it: the trailing Rust-side padding is left out, because declaring it as a `vec3<f32>` here
// would push WGSL's own alignment rules to a 160-byte struct against the 144-byte buffer the CPU
// writes.
struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var shadow_texture: texture_2d_array<f32>;
@group(1) @binding(1) var shadow_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    // Which body's silhouette layer this quad samples -- the same value on all six of its
    // vertices, so it is carried flat rather than interpolated.
    @location(3) layer: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) layer: u32,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    out.uv = input.uv;
    out.color = input.color;
    out.layer = input.layer;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Gamma space throughout, like every other pipeline in this renderer: the original is a D3D7
    // fixed-function device blending 8-bit gamma bytes, and the material's `blendfunc blend`
    // (SrcAlpha / InvSrcAlpha) happens in the hardware blender afterwards.
    let texel = textureSample(shadow_texture, shadow_sampler, input.uv, i32(input.layer));
    let color = vec4<f32>(texel.rgb * input.color.rgb, texel.a * input.color.a);
    // `alphafunc gt0`: discard fully-transparent fragments (everything outside the silhouette --
    // most of the quad) rather than let them blend as a no-op; cheaper, and matches the shipped
    // material's own directive exactly (`level/shadow_pass.rs`'s module doc). The vertex alpha is a
    // fixed `SHADOW_ALPHA` (0.95) baked in on the CPU, so this only ever discards where the
    // TEXTURE'S alpha is zero.
    if (color.a <= 0.0) {
        discard;
    }
    return color;
}
