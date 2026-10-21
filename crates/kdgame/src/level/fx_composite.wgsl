// YOLO «современные взрывы»: сборка буферов эффектов на кадр уровня.
// `fs_fire` — аддитивные слои (огонь, искры, вспышки), накопленные БЕЗ обрезки по каналам в
// `Rgba16Float`; яркость сжимается мягким коленом по максимальному каналу с сохранением оттенка,
// поэтому центр огня остаётся оранжевым, а не выгорает в белый. Слабые слои (ниже колена) не меняются.
// `fs_smoke` — дым: облако накоплено СУММОЙ спрайтов `Σ src` и прибавляется к кадру ОДИН раз как
// `CAP·(1 − exp(−GAIN·Σ/CAP))`. У оригинала каждый спрайт прибавляет `src·(1 − src)` (`inv_dst_color one`
// = `SRCBLEND INVSRCCOLOR`, имена движок путает); у дыма взрыва `src` около `0.45`, и `GAIN = 0.55`
// даёт одному спрайту почти то же, что у оригинала, а стопка из двадцати спрайтов (очередь из четырёх
// взрывов) упирается в серую дымку `CAP`, а не в белое.

@group(0) @binding(0) var fire_buffer: texture_2d<f32>;
@group(0) @binding(1) var smoke_buffer: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    // Один треугольник на весь кадр.
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    var out: VertexOutput;
    out.clip_position = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return out;
}

const KNEE: f32 = 0.55;
const SMOKE_GAIN: f32 = 0.55;
const SMOKE_CAP: f32 = 0.4;

@fragment
fn fs_fire(input: VertexOutput) -> @location(0) vec4<f32> {
    let fire = textureLoad(fire_buffer, vec2<i32>(input.clip_position.xy), 0).rgb;
    let peak = max(max(fire.r, fire.g), fire.b);
    if (peak <= KNEE) {
        return vec4<f32>(fire, 1.0);
    }
    let over = (peak - KNEE) / (1.0 - KNEE);
    let squeezed = KNEE + (1.0 - KNEE) * (1.0 - exp(-over));
    return vec4<f32>(fire * (squeezed / peak), 1.0);
}

@fragment
fn fs_smoke(input: VertexOutput) -> @location(0) vec4<f32> {
    let smoke = textureLoad(smoke_buffer, vec2<i32>(input.clip_position.xy), 0).rgb;
    let haze = SMOKE_CAP * (vec3<f32>(1.0) - exp(-SMOKE_GAIN * smoke / SMOKE_CAP));
    return vec4<f32>(haze, 1.0);
}
