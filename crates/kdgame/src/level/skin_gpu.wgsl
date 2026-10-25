// Тело со скиннингом на видеокарте. Те же камера, материал и фрагментный шейдер, что у `skin.wgsl`;
// отличие одно: вершина приходит НЕдеформированной (до пяти влияний: смещение в пространстве кости +
// вес + номер кости меша, `skin_pass/gpu_skin.rs`), а деформацию и перенос в мир делает вершинный
// шейдер по матрицам кадра. Математика ровно `SkinMesh::deform` + `Instance::deform_world`:
// `позиция = Σ вес · (матрица_кости · смещение)` в том же порядке накопления, затем мировая матрица.

struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

struct MaterialUniform {
    alpha_ref: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var skin_texture: texture_2d<f32>;
@group(1) @binding(1) var skin_sampler: sampler;
@group(1) @binding(2) var<uniform> material: MaterialUniform;
// Данные кадра одним буфером: на тело подряд три строки мировой матрицы (3x4: строка `i` — `x', y', z'`
// через `dot(строка, (p, 1))`) и по три строки матрицы на кость меша. Начало тела — `instance_index`
// (его задаёт `first_instance` вызова рисования), единица измерения — `vec4`.
@group(2) @binding(0) var<storage, read> frame: array<vec4<f32>>;

struct VertexInput {
    @builtin(instance_index) body: u32,
    @location(0) uv: vec2<f32>,
    // Номера костей влияний 0..3.
    @location(1) bones_a: vec4<u32>,
    // Номер кости влияния 4 и число влияний.
    @location(2) bones_b: vec2<u32>,
    // `xyz` — смещение в пространстве кости, `w` — вес.
    @location(3) influence0: vec4<f32>,
    @location(4) influence1: vec4<f32>,
    @location(5) influence2: vec4<f32>,
    @location(6) influence3: vec4<f32>,
    @location(7) influence4: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn apply_rows(base: u32, point: vec3<f32>) -> vec3<f32> {
    let p = vec4<f32>(point, 1.0);
    return vec3<f32>(dot(frame[base], p), dot(frame[base + 1u], p), dot(frame[base + 2u], p));
}

fn influence_at(body: u32, bone: u32, influence: vec4<f32>) -> vec3<f32> {
    return apply_rows(body + 3u + 3u * bone, influence.xyz) * influence.w;
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let count = input.bones_b.y;
    var position = vec3<f32>(0.0);
    if (count > 0u) {
        position += influence_at(input.body, input.bones_a.x, input.influence0);
    }
    if (count > 1u) {
        position += influence_at(input.body, input.bones_a.y, input.influence1);
    }
    if (count > 2u) {
        position += influence_at(input.body, input.bones_a.z, input.influence2);
    }
    if (count > 3u) {
        position += influence_at(input.body, input.bones_a.w, input.influence3);
    }
    if (count > 4u) {
        position += influence_at(input.body, input.bones_b.x, input.influence4);
    }
    let world = apply_rows(input.body, position);
    out.clip_position = camera.view_projection * vec4<f32>(world, 1.0);
    out.uv = input.uv;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Гамма-пространство, как у всех конвейеров этого рендера (см. `skin.wgsl`).
    let texel = textureSample(skin_texture, skin_sampler, input.uv);
    if (texel.a <= material.alpha_ref.x) {
        discard;
    }
    return texel;
}
