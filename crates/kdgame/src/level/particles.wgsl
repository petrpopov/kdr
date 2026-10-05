// Particle sprites. Every quad corner, colour and UV is computed on the CPU
// (`level/particles.rs` for the simulation, `level/particle_pass.rs` for the billboard) and
// arrives here as a finished world-space vertex, so this shader only projects it and samples the
// material's texture.
//
// The colour attribute is real here, unlike in level geometry: all four particle classes write one
// packed D3DCOLOR into all six vertices of the quad (recon `0x4D7860`, `0x4D6690`, `0x4D6240`,
// `0x4D5F40`), and their materials declare `rgbGen vertex` / `alphaGen vertex` to read it back.

// Must match `gpu.rs`'s `CameraUniform` layout exactly, spelled the way `halo.wgsl` and
// `base_texture.wgsl` spell it: the trailing Rust-side padding is left out, because declaring it as
// a `vec3<f32>` here would push WGSL's alignment rules to a 160-byte struct against the 144-byte
// buffer the CPU writes.
struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

// Mirrors `MaterialUniform` in `particle_pass.rs`.
struct MaterialUniform {
    // `x` is `alphaFunc`'s threshold, in the same form `base_texture.wgsl` uses: discard when
    // `alpha <= alpha_ref`, `-1.0` disables the test.
    alpha_ref: vec4<f32>,
    // `x`: the stage has `rgbGen vertex`, `y`: it has `alphaGen vertex`. Without them the original
    // sets COLOROP/ALPHAOP = SELECTARG1 (texture only) and ignores the vertex colour ({ПСК sub_4B4CF0}).
    vertex_flags: vec4<f32>,
    // Constant factors from `rgbGen wave` / `alphaGen wave`; ones otherwise.
    color_multiplier: vec4<f32>,
    // `tcMod` chain.
    tex_transform: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var particle_texture: texture_2d<f32>;
@group(1) @binding(1) var particle_sampler: sampler;
@group(1) @binding(2) var<uniform> material: MaterialUniform;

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
    // fixed-function device blending 8-bit gamma bytes, and the material's `blendfunc` happens in
    // the hardware blender afterwards.
    let uv = (material.tex_transform * vec4<f32>(input.uv, 0.0, 1.0)).xy;
    let texel = textureSample(particle_texture, particle_sampler, uv);
    let vertex_rgb = mix(vec3<f32>(1.0), input.color.rgb, material.vertex_flags.x);
    let vertex_alpha = mix(1.0, input.color.a, material.vertex_flags.y);
    let color = vec4<f32>(
        texel.rgb * vertex_rgb * material.color_multiplier.rgb,
        texel.a * vertex_alpha * material.color_multiplier.a,
    );
    if (color.a <= material.alpha_ref.x) {
        discard;
    }
    return color;
}
