// Tactical hex overlay (M5.3): joint/path/land/front grid layers. All CPU-side geometry lives in
// `level/grid_pass.rs` (`build_hex_layer`, disassembled off `sub_585DE0`/`sub_586160`); this
// shader only projects the finished vertices and samples the layer's own texture.
//
// Colour is texture-only: none of the four shipped materials (`Shaders.sys/effects.shader`,
// `joint_grid`/`front_grid`/`path_grid`/`land_grid`) carries `rgbGen`/`alphaGen vertex`, so unlike
// `particles.wgsl` there is no vertex colour attribute at all here.

struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var layer_texture: texture_2d<f32>;
@group(1) @binding(1) var layer_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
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
    // Gamma space throughout, matching every other pipeline in this renderer: the original is a
    // D3D7 fixed-function device blending 8-bit gamma bytes, and `blendfunc blend` happens in the
    // hardware blender afterwards.
    return textureSample(layer_texture, layer_sampler, input.uv);
}
