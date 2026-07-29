// Final full-screen resolve from the level's own intermediate render target (design doc's
// blending-space decision) into the caller's real surface (`frame.color`/`frame.format`).
//
// The main pass renders into a fixed `Rgba8Unorm` (non-sRGB) target so every material/stage
// pipeline blends directly on gamma-encoded bytes, matching the original's 8-bit D3D7
// fixed-function device. `frame.format` is whatever the caller's surface actually is and may be
// an sRGB format (e.g. `Bgra8UnormSrgb`), which the hardware automatically gamma-ENCODES on store.
// Sampling the intermediate texture here returns its raw gamma-encoded bytes unchanged (it is not
// an sRGB view), so writing them straight through to an sRGB target would double-encode them.
//
// The fix: pre-decode with `gamma_to_linear` before returning, whenever the destination is sRGB.
// The hardware's automatic encode-on-store then exactly reverses that decode
// (`encode(decode(x)) == x`, the sRGB transfer function's own round-trip identity up to float
// precision), so the final stored byte is byte-identical to what the intermediate texture already
// held -- this blit changes no data, only compensates for the destination's own encode step. When
// `frame.format` is already non-sRGB, `apply_gamma_to_linear` is 0 and the value passes straight
// through.

// `x` holds `apply_gamma_to_linear`; the rest is unused padding. A plain `vec4<f32>` (16-byte
// align, 16-byte size) keeps this trivially layout-compatible with the Rust-side `[f32; 4]` --
// no struct-padding arithmetic to get wrong between WGSL's std140-like uniform layout rules and
// `#[repr(C)]`.
@group(0) @binding(0) var src_texture: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> blit: vec4<f32>;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// Full-screen triangle from `vertex_index` alone -- no vertex/index buffer needed.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, -1.0),
    );
    var output: VertexOutput;
    output.position = vec4<f32>(positions[index], 0.0, 1.0);
    output.uv = uvs[index];
    return output;
}

fn gamma_to_linear(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c < vec3<f32>(0.04045);
    let low = c / 12.92;
    let high = pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, cutoff);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSample(src_texture, src_sampler, input.uv);
    // Alpha is not gamma-encoded (sRGB texture/render-target formats only curve RGB), so it always
    // passes through unchanged regardless of `apply_gamma_to_linear` (`blit.x`).
    let corrected = select(sampled.rgb, gamma_to_linear(sampled.rgb), blit.x > 0.5);
    return vec4<f32>(corrected, sampled.a);
}
