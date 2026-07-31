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
//
// `system.video.gamma` (recon `LIGHTING-AND-GAMMA.md` Q2): the original applies a real,
// whole-screen `IDirectDrawGammaControl::SetGammaRamp` hardware tone curve, built once per apply
// in `sub_4ACDA0` @ `0x4acda0` and rebuilt from the raw-disassembled loop body (Hex-Rays' SSE2
// rendering of this function is unreliable, per the recon doc's own caveat -- this is the
// instruction-level reading, not the decompile):
//   for i in 0..256 {
//       x = clamp(f32(i - 128) + 128.0, 0.0, 255.0) * (1.0 / 255.0)   // == i / 255.0
//       y = pow(x, 1.0 / gamma_clamped) * 65535.0 + f32(-1)            // dword_70E0DC == -1
//       ramp[i] = clamp(y, 0.0, 65535.0) as u16                        // cvttss2si: truncates
//       // written identically into ALL THREE channel arrays (red/green/blue) -- confirmed by
//       // address arithmetic on word_70E4DE/word_70E2DE/(dword_70E0DC+2), all three landing on
//       // exactly non-overlapping 256-entry ranges of the one DDGAMMARAMP struct at unk_70E0E0 --
//       // a fully achromatic curve, refining recon's "at least two" to "all three".
//   }
// `gamma_clamped = clamp(a3, 0.5, 6.0)` (`VideoConfig::gamma`, `core/config.rs`).
//
// The exponent is `1/gamma`, NOT `gamma` -- confirmed here from the raw operand wiring
// (`divss xmm4, dword_6F3640` computing `1.0/gamma_clamped` *before* it is ever passed to
// `powf` as the exponent register), not assumed. This matters: with the default `gamma=0.8`,
// the exponent is `1/0.8 = 1.25 > 1`, and `x^1.25 < x` for `x` in `(0,1)` -- the default curve
// *darkens* midtones relative to identity, the opposite of what a naive `x^gamma` reading of
// the recon summary would predict. Raising `system.video.gamma` above `1.0` is what brightens.
//
// This shader evaluates the curve analytically (`pow`) rather than uploading the original's
// 256-entry 16-bit LUT: `gamma` is a single scalar uniform, WGSL's built-in `pow` is exact
// (no extra bind-group entry or texture needed), and the level's intermediate target already
// holds continuous 8-bit-domain float values rather than the original's fixed 16-bit ramp
// table, so an analytic curve does not introduce banding an 8-bit LUT wouldn't already have.
// Documented divergence: the additive `-1/65535` bias term recovered above is dropped here
// (its effect is far below a single 8-bit quantization step, and dropping it is what makes
// `gamma == 1.0` an exact identity, which the original's own ramp -- due to that same bias --
// is not quite).
//
// Ordering: the ramp is applied to `sampled.rgb` -- the level target's raw gamma-encoded bytes,
// the same domain the original's hardware ramp operated on -- *before* the unrelated
// `gamma_to_linear` sRGB-destination compensation below, which must still act on whatever
// gamma-encoded value ends up on screen, ramped or not.

// `x` holds `apply_gamma_to_linear`, `y` holds the already-clamped `system.video.gamma` value;
// the rest is unused padding. A plain `vec4<f32>` (16-byte align, 16-byte size) keeps this
// trivially layout-compatible with the Rust-side `[f32; 4]` -- no struct-padding arithmetic to
// get wrong between WGSL's std140-like uniform layout rules and `#[repr(C)]`.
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

// `sub_4ACDA0`'s ramp curve (see the file-level comment for the full derivation): analytic
// `pow(x, 1/gamma)` over the gamma-encoded byte value, dropping the recovered `-1/65535` bias
// (documented divergence -- negligible, and what makes `gamma == 1.0` an exact identity here).
fn gamma_ramp(c: vec3<f32>, gamma: f32) -> vec3<f32> {
    return clamp(pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / gamma)), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSample(src_texture, src_sampler, input.uv);
    let ramped = gamma_ramp(sampled.rgb, blit.y);
    // Alpha is not gamma-encoded (sRGB texture/render-target formats only curve RGB), so it always
    // passes through unchanged regardless of `apply_gamma_to_linear` (`blit.x`).
    let corrected = select(ramped, gamma_to_linear(ramped), blit.x > 0.5);
    // Alpha is forced OPAQUE, not forwarded. A level frame is an opaque image; the alpha left in
    // the intermediate target is just whatever the blended stages happened to accumulate
    // (`h_house`: 11.9% of the frame below 255, window glass at 191). Handing that to the window
    // surface let the OS compositor mix the DESKTOP into every blended pixel, so glass, smoke and
    // decals washed out on screen while the identical frame captured offscreen was correct --
    // which quietly invalidated every live-vs-offscreen comparison. `skin_ui::window` now also
    // configures an opaque surface for an opaque window (`choose_alpha_mode`); this is the other
    // half, and it still matters on a platform whose surface offers no `Opaque` mode.
    return vec4<f32>(corrected, 1.0);
}
