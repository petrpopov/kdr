//! Hand-written RGBA8 mip downsampler (M2.7 item 2). Pure Rust, no external dependency, per this
//! codebase's rule against adding one for a box filter this small.
//!
//! **Gamma-space, not linear.** [`gpu.rs`](super::gpu) has kept every level texture on a
//! non-sRGB, gamma-encoded byte path since M2.5 (the design doc's blending-space decision: the
//! original is a fixed-function D3D7 device blending 8-bit gamma-encoded framebuffer/texture
//! bytes directly, with no linear-light stage anywhere in its pipeline). This downsampler
//! averages those same gamma-encoded bytes directly, without converting to linear light and back:
//! that is what an 8-bit fixed-function generator (or a naive box filter over the final encoded
//! bytes, which is what most contemporary mip tools of this engine's era did) actually computes,
//! and it is consistent with every other gamma-space decision this port has already made for
//! textures on this path. Linearizing first would be the "more correct" choice for a modern,
//! physically-based renderer, but it is not what this port's own blending-space decision already
//! committed to, and introducing it only for mip generation would silently reintroduce a linear
//! step the rest of the pipeline deliberately does not have.
//!
//! This is a documented assumption, not a recon fact: the original's exact mip-generation
//! algorithm (box filter vs. a sharper kernel, gamma-space vs. some other rounding) was not
//! recovered from the binary. A plain 2x2 gamma-space box filter is the simplest choice consistent
//! with the blending-space decision already made, and is recorded here as a choice, not a
//! certainty -- see `oracle/KNOWN_DIVERGENCES.md`.

/// One additional generated mip level: `width`/`height` are already halved (floored, minimum 1)
/// from the level this was downsampled from, and `rgba` is tightly packed, top-left row order,
/// the same layout [`super::assets::DecodedTexture::rgba`] uses.
pub(crate) struct GeneratedMip {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Generates a full mip chain (every level below the given base, down to `1x1`) by repeated 2x2
/// box-filter downsampling (M2.7 item 2). Returns only the levels AFTER the base -- the same
/// "extra levels beyond level 0" shape [`super::assets::DecodedTexture::shipped_mips`] and
/// [`super::dds::decode_mip_chain`] already use, so `gpu.rs`'s texture upload can treat a
/// generated chain and a shipped chain identically once this returns.
///
/// `width`/`height` must agree with `rgba.len() == width * height * 4`; an already-`1x1` base
/// produces an empty chain (there is nothing smaller to generate).
pub(crate) fn generate_mip_chain(width: u32, height: u32, rgba: &[u8]) -> Vec<GeneratedMip> {
    let mut levels = Vec::new();
    let mut current_width = width;
    let mut current_height = height;
    let mut current_rgba: Vec<u8> = rgba.to_vec();
    while current_width > 1 || current_height > 1 {
        let (next_width, next_height, next_rgba) =
            downsample_rgba8(current_width, current_height, &current_rgba);
        current_width = next_width;
        current_height = next_height;
        current_rgba = next_rgba;
        levels.push(GeneratedMip {
            width: current_width,
            height: current_height,
            rgba: current_rgba.clone(),
        });
    }
    levels
}

/// Halves `width`/`height` (floored, minimum 1) and box-filters `rgba` into the result: each
/// output texel is the rounded mean of the FULL rectangle of source texels it covers, all four
/// RGBA channels alike (no special alpha premultiplication -- a documented simplification, not a
/// recon fact; see this module's own doc comment). At an even source dimension every covering
/// rectangle is a plain 2-wide/2-tall block; at an odd one, a proportional partition
/// (`out_index * source_dimension / next_dimension`, standard box-filter area resampling) is used
/// instead of a fixed 2-tap window so every source texel -- including the "odd one out" a naive
/// fixed 2x2 window would silently never read -- still contributes to exactly one output texel.
pub(crate) fn downsample_rgba8(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    debug_assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    let next_width = (width / 2).max(1);
    let next_height = (height / 2).max(1);
    let mut next = vec![0u8; (next_width as usize) * (next_height as usize) * 4];
    for out_y in 0..next_height {
        let (y0, y1) = source_range(out_y, next_height, height);
        for out_x in 0..next_width {
            let (x0, x1) = source_range(out_x, next_width, width);
            let mut sums = [0u32; 4];
            let mut count = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    for (channel, sum) in sums.iter_mut().enumerate() {
                        *sum += u32::from(texel(rgba, width, x, y, channel as u32));
                    }
                    count += 1;
                }
            }
            let out_index = (((out_y * next_width) + out_x) * 4) as usize;
            // `count` is always >= 1 (see `source_range`), so this division never panics.
            // Round-to-nearest: `(sum + count / 2) / count`.
            for (channel, sum) in sums.into_iter().enumerate() {
                next[out_index + channel] = ((sum + count / 2) / count) as u8;
            }
        }
    }
    (next_width, next_height, next)
}

/// The `[start, end)` range of source indices (out of `source_size`) output index `out` covers,
/// when downsampling to `target_size` entries -- a proportional partition, not a fixed-width
/// window, so it stays correct when `source_size` is not an exact multiple of `target_size` (see
/// [`downsample_rgba8`]'s doc comment). `target_size <= source_size` always holds here (the
/// caller only ever halves), so `end > start` always holds too -- the range is never empty.
fn source_range(out: u32, target_size: u32, source_size: u32) -> (u32, u32) {
    let start = out * source_size / target_size;
    let end = ((out + 1) * source_size / target_size).max(start + 1);
    (start, end)
}

fn texel(rgba: &[u8], width: u32, x: u32, y: u32, channel: u32) -> u8 {
    rgba[(((y * width) + x) * 4 + channel) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_a_flat_2x2_block_into_one_texel() {
        let rgba = vec![
            10, 20, 30, 40, // (0,0)
            30, 40, 50, 60, // (1,0)
            50, 60, 70, 80, // (0,1)
            70, 80, 90, 100, // (1,1)
        ];
        let (width, height, out) = downsample_rgba8(2, 2, &rgba);
        assert_eq!((width, height), (1, 1));
        // Each channel's mean: (10+30+50+70)/4 = 40, (20+40+60+80)/4 = 50, etc.
        assert_eq!(out, vec![40, 50, 60, 70]);
    }

    #[test]
    fn rounds_to_nearest_rather_than_truncating() {
        // Sum = 1 + 1 + 1 + 0 = 3; 3/4 truncates to 0 but rounds to 1 -- this must round.
        let rgba = vec![1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        let (_, _, out) = downsample_rgba8(2, 2, &rgba);
        assert_eq!(out[0], 1);
    }

    #[test]
    fn odd_dimension_still_reads_every_source_column_exactly_once() {
        // 3x1 -> 1x1: a naive fixed 2-tap window (columns 0/1 only) would silently never read
        // column 2 at all. The proportional partition instead covers all three equally.
        let rgba = vec![
            0, 0, 0, 255, // x=0
            100, 100, 100, 255, // x=1
            200, 200, 200, 255, // x=2 (the "odd one out" a fixed 2-tap window would drop)
        ];
        let (width, height, out) = downsample_rgba8(3, 1, &rgba);
        assert_eq!((width, height), (1, 1));
        assert_eq!(out[0], 100); // mean of 0, 100, 200
        assert_eq!(out[3], 255); // alpha unaffected, all texels are opaque
    }

    #[test]
    fn a_wide_source_splits_its_extra_column_into_the_second_output_texel() {
        // 5x1 -> 2x1: column 0 is `[0]`, but the 5-source/2-target split is uneven, so the SECOND
        // output texel absorbs the leftover column: `[2, 3, 4]`, not just `[2, 3]`.
        let rgba: Vec<u8> = (0..5).flat_map(|x: u8| [x * 10, 0, 0, 255]).collect();
        let (width, height, out) = downsample_rgba8(5, 1, &rgba);
        assert_eq!((width, height), (2, 1));
        assert_eq!(out[0], 5); // mean of columns {0, 1}: (0 + 10) / 2 = 5
        assert_eq!(out[4], 30); // mean of columns {2, 3, 4}: (20 + 30 + 40) / 3 = 30
    }

    #[test]
    fn generates_a_full_chain_down_to_one_by_one() {
        let rgba = vec![128u8; 4 * 4 * 4]; // flat 4x4, every texel the same value
        let levels = generate_mip_chain(4, 4, &rgba);
        assert_eq!(levels.len(), 2); // 4x4 -> 2x2 -> 1x1
        assert_eq!((levels[0].width, levels[0].height), (2, 2));
        assert_eq!((levels[1].width, levels[1].height), (1, 1));
        // A flat-color source must stay exactly that color through every generated level --
        // proves the box filter introduces no bias/rounding drift on uniform input.
        for level in &levels {
            assert!(level.rgba.iter().all(|&byte| byte == 128));
        }
    }

    #[test]
    fn an_already_one_by_one_base_generates_no_extra_levels() {
        let levels = generate_mip_chain(1, 1, &[1, 2, 3, 4]);
        assert!(levels.is_empty());
    }

    #[test]
    fn a_non_power_of_two_chain_still_terminates_at_one_by_one() {
        // 3x5 exercises odd dimensions on BOTH axes at different points of the chain
        // (3 -> 1, 5 -> 2 -> 1), not just a single power-of-two-adjacent edge case.
        let rgba = vec![7u8; 3 * 5 * 4];
        let levels = generate_mip_chain(3, 5, &rgba);
        let mut expected = (3u32, 5u32);
        for level in &levels {
            expected = ((expected.0 / 2).max(1), (expected.1 / 2).max(1));
            assert_eq!((level.width, level.height), expected);
        }
        assert_eq!(expected, (1, 1));
    }

    /// M2.7 quality-regression triage (see `oracle/KNOWN_DIVERGENCES.md`): a fine 1-texel
    /// checkerboard must downsample to a flat mid-grey, not drift toward either extreme -- this is
    /// the textbook box-filter correctness check every mip generator must pass, and it is exactly
    /// the pattern a buggy 2x2 window (e.g. one that samples the same corner twice) would get
    /// wrong.
    #[test]
    fn a_fine_checkerboard_downsamples_to_flat_mid_grey() {
        let size = 8u32;
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let white = (x + y).is_multiple_of(2);
                let value = if white { 255 } else { 0 };
                let index = (((y * size) + x) * 4) as usize;
                rgba[index..index + 4].copy_from_slice(&[value, value, value, 255]);
            }
        }
        let (width, height, out) = downsample_rgba8(size, size, &rgba);
        assert_eq!((width, height), (4, 4));
        // Every 2x2 source block this covers holds exactly two black (0) and two white (255)
        // texels: sum 510, and `downsample_rgba8` rounds to nearest (`(sum + count/2) / count`),
        // so 510/4 rounds up to 128 -- not merely "close to" mid-grey, but this exact value.
        for pixel in out.chunks_exact(4) {
            assert_eq!(pixel, [128, 128, 128, 255]);
        }
    }

    /// A hard half-black/half-white vertical split must downsample to the SAME sharp split, not
    /// blur into a uniform grey band -- this is what would happen if the box filter's coverage
    /// window silently spanned more than the one output texel it was computing (e.g. an
    /// off-by-one `source_range` reading across the whole row instead of just its own share).
    #[test]
    fn a_half_black_half_white_split_stays_a_split_not_a_blur() {
        let (width, height) = (8u32, 4u32);
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let value = if x < width / 2 { 0 } else { 255 };
                let index = (((y * width) + x) * 4) as usize;
                rgba[index..index + 4].copy_from_slice(&[value, value, value, 255]);
            }
        }
        let (out_width, out_height, out) = downsample_rgba8(width, height, &rgba);
        assert_eq!((out_width, out_height), (4, 2));
        for row in 0..out_height {
            for col in 0..out_width {
                let index = (((row * out_width) + col) * 4) as usize;
                let expected = if col < out_width / 2 { 0 } else { 255 };
                assert_eq!(
                    &out[index..index + 4],
                    [expected, expected, expected, 255],
                    "col {col} row {row} must stay on its own side of the split"
                );
            }
        }
    }
}
