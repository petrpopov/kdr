// Screen-space text: one quad per glyph, sampled out of the `.mlf` atlas.
//
// Vertex positions arrive in VIRTUAL pixels (the original's 800x600 interface space, see
// `text_pass.rs`), and the uniform carries the scale that maps them onto the real framebuffer.
// Keeping the CPU side in whole pixels is what lets the layout in `model::font` be the engine's
// integer arithmetic and nothing else.

struct Viewport {
    // x, y: virtual pixels per framebuffer pixel; z, w: unused, kept for 16-byte alignment.
    scale: vec4<f32>,
};

@group(0) @binding(0) var<uniform> viewport: Viewport;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> VertexOutput {
    var out: VertexOutput;
    // Virtual pixels -> [0,1] -> clip space, y down (screen convention) to y up (NDC).
    let normalized = position * viewport.scale.xy;
    out.position = vec4<f32>(normalized.x * 2.0 - 1.0, 1.0 - normalized.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // The atlas byte is BOTH the glyph's coverage and its brightness -- `sub_4B9B00` splats it
    // into all four channels of a 32-bit surface (`*dst = 0x01010101 * b`). Taken here as
    // coverage and multiplied into the caller's tint.
    //
    // The original then blits that surface with flag 0x8000, whose meaning is UNRESOLVED (recon
    // note 0x4B9B00; the candidate is DDBLT_KEYSRC, which would make the edges hard rather than
    // blended). This port blends; the two agree at coverage 0 and 255 and differ on the
    // antialiased fringe. Recorded in oracle/KNOWN_DIVERGENCES.md.
    let coverage = textureSample(atlas, atlas_sampler, input.uv).r;
    return vec4<f32>(input.color.rgb, input.color.a * coverage);
}
