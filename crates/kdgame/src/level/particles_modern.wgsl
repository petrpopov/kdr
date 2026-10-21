// YOLO «современные взрывы» (`port.yolo.modern_explosions`): тот же спрайт, что `particles.wgsl`,
// но рисуется в отдельный буфер эффектов и гаснет у пересечения с геометрией («мягкие частицы»):
// глубина сцены читается из буфера глубины уровня, который проход держит только на чтение.
// Выключенная галка этот шейдер не строит вовсе.

struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

struct MaterialUniform {
    alpha_ref: vec4<f32>,
    vertex_flags: vec4<f32>,
    color_multiplier: vec4<f32>,
    tex_transform: mat4x4<f32>,
};

// `x` — ближняя плоскость, `y` — дальняя, `z` — толщина мягкого края в метрах.
struct SoftUniform {
    planes: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var particle_texture: texture_2d<f32>;
@group(1) @binding(1) var particle_sampler: sampler;
@group(1) @binding(2) var<uniform> material: MaterialUniform;
@group(2) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(1) var<uniform> soft: SoftUniform;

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

// Глубина wgpu `0..1` перспективы `perspective_rh` -> расстояние вдоль взгляда.
fn linear_depth(ndc: f32) -> f32 {
    let near = soft.planes.x;
    let far = soft.planes.y;
    return near * far / (far - ndc * (far - near));
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let uv = (material.tex_transform * vec4<f32>(input.uv, 0.0, 1.0)).xy;
    let texel = textureSample(particle_texture, particle_sampler, uv);
    let vertex_rgb = mix(vec3<f32>(1.0), input.color.rgb, material.vertex_flags.x);
    let vertex_alpha = mix(1.0, input.color.a, material.vertex_flags.y);
    var color = vec4<f32>(
        texel.rgb * vertex_rgb * material.color_multiplier.rgb,
        texel.a * vertex_alpha * material.color_multiplier.a,
    );
    if (color.a <= material.alpha_ref.x) {
        discard;
    }
    let scene = textureLoad(scene_depth, vec2<i32>(input.clip_position.xy), 0);
    let gap = linear_depth(scene) - linear_depth(input.clip_position.z);
    let fade = clamp(gap / soft.planes.z, 0.0, 1.0);
    return color * fade;
}
