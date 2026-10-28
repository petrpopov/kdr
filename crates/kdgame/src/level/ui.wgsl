// The interface overlay: one quad per blit, in ABSOLUTE device pixels.
//
// There is no virtual canvas and there must not be one. A linear pass over all 10041 decompiled
// functions of `kdgame.exe` for `/ 800.0`, `/ 600.0`, `/ 640.0` and `/ 480.0` finds zero hits
// (`docs/audit/m8/recon-widget-engine.md` §C.1): widget coordinates ARE device pixels, and the
// only adaptation to a larger screen is the `link` anchor, applied on the CPU by
// `logic::screens::apply_anchors`. So the uniform below carries a viewport, not a scale factor.

struct Viewport {
    // x, y: 1 / framebuffer width, 1 / framebuffer height.
    // z: 1 when the colour attachment encodes sRGB on write, 0 when it is linear. w unused.
    scale: vec4<f32>,
};

@group(0) @binding(0) var<uniform> viewport: Viewport;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    // Integers cannot be interpolated; every vertex of a quad carries the same value anyway.
    @location(2) @interpolate(flat) blend: u32,
};

@vertex
fn vs_main(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) blend: u32,
) -> VertexOutput {
    var out: VertexOutput;
    // Device pixels -> [0,1] -> clip space, y down (screen convention) to y up (NDC).
    let normalized = position * viewport.scale.xy;
    out.position = vec4<f32>(normalized.x * 2.0 - 1.0, 1.0 - normalized.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    out.blend = blend;
    return out;
}

// The sRGB EOTF, exactly as the hardware applies it to an `Rgba8UnormSrgb` sample.
//
// `text_color` is a byte triple straight out of the `text_color` column, and the original writes it
// into the vertex diffuse of a pipeline with no colour management at all -- so the byte must reach
// the framebuffer unchanged. Against an sRGB attachment that means handing the blender the LINEAR
// value whose encoding is that byte, which is this function. Against a linear attachment the byte
// is already what gets written and this must not run.
fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c <= vec3<f32>(0.04045);
    let low = c / vec3<f32>(12.92);
    let high = pow((c + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(high, low, cutoff);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas, atlas_sampler, input.uv);
    var tint = input.color.rgb;
    if (viewport.scale.z > 0.5) {
        tint = srgb_to_linear(tint);
    }
    if (input.blend == 2u) {
        // An HD PICTURE (a texture 4x denser than the original, `kdrport_hd/`): transparency is the
        // real alpha channel, the cyan key stayed behind in the original, and cyan inside the
        // artwork is an ordinary colour. The sampler is trilinear, so no exact comparison either.
        return vec4<f32>(texel.rgb * tint, texel.a * input.color.a);
    }
    if (input.blend == 0u) {
        // A PICTURE, with the source colour key `SurfaceMgr::Load` installs: green|blue with red
        // left out, i.e. pure cyan (`sub_4BC680` @ 0x4BC80D, disassembled in `level/ui.rs`). The
        // shipped art agrees -- 300 of the 774 24-bit interface TGAs are more than 15% this one
        // colour, stored as the byte triple FF FF 00 in TGA's own B,G,R order.
        //
        // An exact comparison, not a tolerance band: the sampler is Nearest and the source is
        // 8-bit, so a keyed texel arrives bit-exact. Half a code point of slack only guards
        // against the float division 255/255 not landing on 1.0.
        //
        // ⚠️ The comparison holds under BOTH texture formats: the sRGB transfer function fixes
        // both end points (`0x00 -> 0.0`, `0xFF -> 1.0`), and cyan is nothing but end points. A
        // colour keyed on any other value would have needed the threshold moved.
        let keyed = all(abs(texel.rgb - vec3<f32>(0.0, 1.0, 1.0)) < vec3<f32>(0.5 / 255.0));
        if (keyed) {
            discard;
        }
        return vec4<f32>(texel.rgb * tint, texel.a * input.color.a);
    }
    // A GLYPH. The `.mlf` atlas byte is coverage and brightness at once -- `sub_4B9B00` expands it
    // with `*dst = 0x01010101 * b`, so the font is white and whatever tints it does so here.
    return vec4<f32>(tint, input.color.a * texel.a);
}
