struct CameraUniform {
    view_projection: mat4x4<f32>,
};

struct DrawUniform {
    model: mat4x4<f32>,
    uv_scale: vec2<f32>,
    _padding: vec2<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;
@group(2) @binding(0) var<uniform> draw: DrawUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // GpuVertex always carries the second (lightmap) UV set; this base-only pipeline ignores it.
    @location(2) lm_uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    // Column-vector glam form: the model acts first, then the camera projection.
    output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);
    output.uv = input.uv * draw.uv_scale;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(base_texture, base_sampler, input.uv);
}
