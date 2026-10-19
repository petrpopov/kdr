// Проход двух текстур: стадия материала на первой текстурной стадии устройства и слой, который
// движок складывает с ней на вторую (`sub_4B36B0` -> `sub_4B4980`), одним draw-вызовом.
//
// {ДИЗ sub_4B4980} Вторая стадия: COLOROP по `blendFunc` слоя (ADD / MODULATE2X /
// BLENDTEXTUREALPHA / MODULATE), COLORARG1 = TEXTURE, COLORARG2 = CURRENT, ALPHAOP = MODULATE
// (аргументы альфы — умолчания устройства TEXTURE/CURRENT). Первая стадия (`sub_4B4CF0`): цвет и
// альфа — тексель (с оттенком `rgbGen`/`alphaGen wave`, `color_multiplier`). Проверка альфы и
// смешивание с кадром — состояния первой стадии (`sub_4B36B0`), поэтому `alpha_ref` и blend конвейера
// берутся у неё, а проверяется ИТОГОВАЯ альфа пары.
//
// Цвет — сырые гамма-байты, как во всех шейдерах уровня (`lightmap.wgsl`).

struct CameraUniform {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    debug_base_override: f32,
};

struct DrawUniform {
    model: mat4x4<f32>,
    // Набор UV первой стадии: 1.0 — второй, пересчитанный `second_uv`.
    uv_select: f32,
    reserved: f32,
    alpha_ref: f32,
    lightmap_enable: f32,
    tex_transform: mat4x4<f32>,
    color_multiplier: vec4<f32>,
    second_uv: vec4<f32>,
    // Цепочка `tcMod` слоя второй стадии.
    layer_transform: mat4x4<f32>,
    // Пересчёт второго набора UV для слоя-текстуры.
    layer_uv: vec4<f32>,
    // x: операция (0 ADD, 1 MODULATE2X, 2 BLENDTEXTUREALPHA, 3 MODULATE);
    // y: UV слоя (0 первый набор, 1 второй через `layer_uv`, 2 атлас — второй набор как есть).
    layer_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;
@group(1) @binding(2) var layer_texture: texture_2d<f32>;
@group(1) @binding(3) var layer_sampler: sampler;
@group(2) @binding(0) var<uniform> draw: DrawUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) lm_uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) layer_uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);
    let base_second = input.lm_uv * draw.second_uv.xy + draw.second_uv.zw;
    let base_uv = select(input.uv, base_second, draw.uv_select > 0.5);
    output.uv = (draw.tex_transform * vec4<f32>(base_uv, 0.0, 1.0)).xy;
    let layer_from = draw.layer_params.y;
    if (layer_from > 1.5) {
        // Атлас: `TEXCOORDINDEX = 1`, матрицы нет (`sub_4B4BC0`, тип 3).
        output.layer_uv = input.lm_uv;
    } else {
        let layer_second = input.lm_uv * draw.layer_uv.xy + draw.layer_uv.zw;
        let layer_uv = select(input.uv, layer_second, layer_from > 0.5);
        output.layer_uv = (draw.layer_transform * vec4<f32>(layer_uv, 0.0, 1.0)).xy;
    }
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var base = textureSample(base_texture, base_sampler, input.uv) * draw.color_multiplier;
    let layer = textureSample(layer_texture, layer_sampler, input.layer_uv);
    if (camera.debug_base_override >= 0.0) {
        base = vec4<f32>(vec3<f32>(camera.debug_base_override), base.a);
    }
    let op = draw.layer_params.x;
    var rgb: vec3<f32>;
    if (op < 0.5) {
        rgb = base.rgb + layer.rgb;
    } else if (op < 1.5) {
        rgb = base.rgb * layer.rgb * 2.0;
    } else if (op < 2.5) {
        rgb = mix(base.rgb, layer.rgb, layer.a);
    } else {
        rgb = base.rgb * layer.rgb;
    }
    let alpha = base.a * layer.a;
    if (alpha <= draw.alpha_ref) {
        discard;
    }
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
}
