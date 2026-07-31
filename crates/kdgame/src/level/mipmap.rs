//! RGBA8 mip downsampler (M2.7 item 2), reimplementing the original's own generator. Pure Rust,
//! no external dependency, per this codebase's rule against adding one for a box filter this
//! small.
//!
//! **Recon facts (read off the disassembly, not the Hex-Rays pseudocode):**
//! - `sub_4F59E0` (`0x4F59E0`) is the 32-bit-per-texel downsample loop. It sums exactly four
//!   samples per output texel and divides with `shr acc, 2` (`0x004f5be4`, `0x004f5bec`,
//!   `0x004f5bf4`, `0x004f5c06`) -- a bare shift with **no `+2` bias, i.e. truncation toward
//!   zero**, not round-to-nearest. Every channel including alpha goes through the same code;
//!   there is no special alpha branch.
//! - The window is **always exactly 2x2**: the inner counter `[ebp+var_44]` is `2`, and each
//!   iteration reads `[edi]` (row 0) and `[esi] = src + pitch` (row 1). At an **odd** source
//!   dimension the last column/row runs through that same code with its step zeroed
//!   (`mov [ebp+var_14], 0` at `0x004f5c58` for the pixel step, `mov ebx, esi` at `0x004f5ca4`
//!   for the row), so the edge texel is averaged **with itself** rather than the window widening.
//! - `sub_4F5870` (`0x4F5870`) sizes the destination as `(w + 1) >> 1` / `(h + 1) >> 1`
//!   (`test al, 1` / `inc` / `sar 1`): halving **rounds up**, it does not floor.
//! - `sub_4BF530` (`0x4BF530`) writes `dwMipMapCount = ceil(log2(min(w, h)))`: it loads
//!   `edi = min(w, h)` and does `inc edx` while `(1 << edx) < edi`. `dwMipMapCount` counts the
//!   base level too, so a 256x256 texture gets 8 levels (256, 128, ..., 2) and **no 1x1 level is
//!   ever created**. When `min(w, h) <= 1` the counter stays `0` and neither `DDSD_MIPMAPCOUNT`
//!   nor `DDSCAPS_MIPMAP` is set -- such a surface gets no mips at all.
//! - For reference only, not used by this port: the 8-bit path `sub_4F5970` takes every second
//!   pixel of every second row with **no averaging at all** (nearest), because averaging palette
//!   *indices* is meaningless. This port decodes everything to RGBA8, so only the 32bpp path
//!   above applies -- do not go looking for a palette branch here.
//!
//! **Gamma-space, not linear.** [`gpu.rs`](super::gpu) has kept every level texture on a
//! non-sRGB, gamma-encoded byte path since M2.5 (the design doc's blending-space decision: the
//! original is a fixed-function D3D7 device blending 8-bit gamma-encoded framebuffer/texture
//! bytes directly, with no linear-light stage anywhere in its pipeline). The original's generator
//! above averages raw gamma-encoded bytes with integer adds and a shift, so this one does too:
//! no linearization, no channel reordering, alpha treated exactly like the colour channels.

/// One additional generated mip level: `width`/`height` are already halved (rounded UP, as
/// `sub_4F5870` @ `0x4F5870` does) from the level this was downsampled from, and `rgba` is tightly
/// packed, top-left row order, the same layout [`super::assets::DecodedTexture::rgba`] uses.
pub(crate) struct GeneratedMip {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Generates the mip chain the original would have created for this base level (M2.7 item 2), by
/// repeated 2x2 downsampling. Returns only the levels AFTER the base -- the same "extra levels
/// beyond level 0" shape [`super::assets::DecodedTexture::shipped_mips`] and
/// [`super::dds::decode_mip_chain`] already use, so `gpu.rs`'s texture upload can treat a
/// generated chain and a shipped chain identically once this returns.
///
/// **Chain length is the original's, and it stops at 2, not at 1x1.** `sub_4BF530` @ `0x4BF530`
/// stores `dwMipMapCount = ceil(log2(min(w, h)))` (`edi = min(w, h)`, then `inc edx` while
/// `(1 << edx) < edi`). DirectDraw's `dwMipMapCount` includes the base level, and this function
/// returns everything *except* the base, so it yields `ceil(log2(min(w, h))) - 1` levels. Halving
/// rounds up, so that is exactly "keep halving until the smaller side reaches 2" -- the loop
/// below. Worked examples, matching what the original's surfaces get:
///
/// | base      | `dwMipMapCount` (with base) | returned here | smallest level |
/// |-----------|-----------------------------|---------------|----------------|
/// | 512x512   | 9                           | 8             | 2x2            |
/// | 256x256   | 8                           | 7             | 2x2            |
/// | 64x64     | 6                           | 5             | 2x2            |
/// | 256x64    | 6                           | 5             | 8x2            |
///
/// A base with `min(w, h) <= 1` gets **no** mip levels at all (the original's counter stays `0`,
/// so it sets neither `DDSD_MIPMAPCOUNT` nor `DDSCAPS_MIPMAP`); the same loop condition covers
/// that case without a special branch.
///
/// `width`/`height` must agree with `rgba.len() == width * height * 4`.
pub(crate) fn generate_mip_chain(width: u32, height: u32, rgba: &[u8]) -> Vec<GeneratedMip> {
    let mut levels = Vec::new();
    let mut current_width = width;
    let mut current_height = height;
    let mut current_rgba: Vec<u8> = rgba.to_vec();
    while current_width.min(current_height) > 2 {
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

/// One downsample step, reproducing `sub_4F59E0` @ `0x4F59E0` (32bpp path) exactly.
///
/// - Destination size is `(w + 1) >> 1` by `(h + 1) >> 1` -- halving **rounds up** (`sub_4F5870`
///   @ `0x4F5870`: `test al, 1` / `inc` / `sar 1`).
/// - Every output texel averages exactly **four** samples: `row0[x]`, `row1[x]`, `row0[x+1]`,
///   `row1[x+1]`. The window never widens. At an odd width/height the trailing column/row runs
///   through the same code with its step zeroed (`0x004f5c58` zeroes the pixel step, `0x004f5ca4`
///   points the second row back at the first), so the edge texel is **averaged with itself**.
/// - The divide is `shr acc, 2` (`0x004f5be4` and friends): integer **truncation**, no `+2`
///   rounding bias. All four channels, alpha included, go through that same code.
pub(crate) fn downsample_rgba8(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    debug_assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    let next_width = width.div_ceil(2).max(1);
    let next_height = height.div_ceil(2).max(1);
    let mut next = vec![0u8; (next_width as usize) * (next_height as usize) * 4];
    for out_y in 0..next_height {
        let (y0, y1) = source_pair(out_y, height);
        for out_x in 0..next_width {
            let (x0, x1) = source_pair(out_x, width);
            let out_index = (((out_y * next_width) + out_x) * 4) as usize;
            for channel in 0..4u32 {
                let sum = u32::from(texel(rgba, width, x0, y0, channel))
                    + u32::from(texel(rgba, width, x1, y0, channel))
                    + u32::from(texel(rgba, width, x0, y1, channel))
                    + u32::from(texel(rgba, width, x1, y1, channel));
                next[out_index + channel as usize] = (sum >> 2) as u8;
            }
        }
    }
    (next_width, next_height, next)
}

/// The two source indices output index `out` reads along one axis: `2*out` and `2*out + 1`, except
/// at an odd `source_size`'s trailing index, where the second one clamps back onto the first --
/// the original's zeroed step (`0x004f5c58` / `0x004f5ca4`), which makes the edge texel average
/// with itself instead of widening the window. `out < ceil(source_size / 2)` always holds here, so
/// `2*out` is always in range.
fn source_pair(out: u32, source_size: u32) -> (u32, u32) {
    let first = out * 2;
    (first, (first + 1).min(source_size.saturating_sub(1)))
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

    /// `sub_4F59E0` divides its four-sample accumulator with a bare `shr acc, 2` (`0x004f5be4`,
    /// `0x004f5bec`, `0x004f5bf4`, `0x004f5c06`) -- no `+2` added first, so the result truncates.
    #[test]
    fn truncates_rather_than_rounding() {
        // Sum = 1 + 1 + 1 + 0 = 3; `3 >> 2` is 0. A round-to-nearest generator would say 1.
        let rgba = vec![1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        let (_, _, out) = downsample_rgba8(2, 2, &rgba);
        assert_eq!(out[0], 0);
        // ...and the bias is one-sided: 3 of 4 samples at 255 gives 191, not 192.
        let rgba = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0];
        let (_, _, out) = downsample_rgba8(2, 2, &rgba);
        assert_eq!(out[0], 191);
    }

    /// An odd dimension does NOT widen the window (`sub_4F59E0`'s inner counter is a hard `2`):
    /// the trailing column runs with a zeroed pixel step (`0x004f5c58`), so it averages with
    /// itself, and the destination is one texel WIDER than a floored halving would make it
    /// (`sub_4F5870`'s `test al, 1` / `inc` / `sar 1`).
    #[test]
    fn an_odd_dimension_duplicates_its_edge_texel_instead_of_widening_the_window() {
        let rgba = vec![
            0, 0, 0, 255, // x=0
            100, 100, 100, 255, // x=1
            200, 200, 200, 255, // x=2 (the trailing column: averaged with itself)
        ];
        let (width, height, out) = downsample_rgba8(3, 1, &rgba);
        // Rounded-UP halving: 3 -> 2, not 3 -> 1.
        assert_eq!((width, height), (2, 1));
        // Texel 0 reads columns {0, 1} twice each (the row is duplicated too, height is odd):
        // (0 + 0 + 100 + 100) >> 2 = 50. A "cover the whole rectangle" filter would have said 100.
        assert_eq!(out[0], 50);
        // Texel 1 reads column 2 four times -- the edge duplicated, not blended with anything.
        assert_eq!(out[4], 200);
        assert_eq!(out[3], 255); // alpha goes through the same code, all texels opaque
    }

    /// 5x1: the destination is 3 wide (`(5 + 1) >> 1`), the first two texels are plain 2x2 blocks
    /// and the third is the duplicated edge -- not a proportional partition that would fold the
    /// leftover column into a wider window.
    #[test]
    fn a_five_wide_source_produces_three_texels_the_last_of_them_the_duplicated_edge() {
        let rgba: Vec<u8> = (0..5).flat_map(|x: u8| [x * 10, 0, 0, 255]).collect();
        let (width, height, out) = downsample_rgba8(5, 1, &rgba);
        assert_eq!((width, height), (3, 1));
        assert_eq!(out[0], 5); // columns {0, 1}: (0 + 0 + 10 + 10) >> 2 = 5
        assert_eq!(out[4], 25); // columns {2, 3}: (20 + 20 + 30 + 30) >> 2 = 25
        assert_eq!(out[8], 40); // column 4 alone, averaged with itself
    }

    /// `sub_4BF530` @ `0x4BF530` stores `dwMipMapCount = ceil(log2(min(w, h)))` INCLUDING the base
    /// level, so the chain bottoms out at 2, never at 1x1, and this function (which excludes the
    /// base) returns one fewer. The four cases are the ones worked out by hand in
    /// [`generate_mip_chain`]'s own doc comment.
    #[test]
    fn the_chain_is_the_originals_length_and_stops_at_two_never_reaching_one_by_one() {
        for (width, height, expected_extra, smallest) in [
            (512u32, 512u32, 8usize, (2u32, 2u32)),
            (256, 256, 7, (2, 2)),
            (64, 64, 5, (2, 2)),
            (256, 64, 5, (8, 2)),
        ] {
            let rgba = vec![128u8; (width as usize) * (height as usize) * 4];
            let levels = generate_mip_chain(width, height, &rgba);
            assert_eq!(
                levels.len(),
                expected_extra,
                "{width}x{height}: total levels including the base must be \
                 ceil(log2(min(w, h))) = {}",
                expected_extra + 1
            );
            let last = levels
                .last()
                .expect("every case here has at least one level");
            assert_eq!((last.width, last.height), smallest);
            assert!(
                !levels
                    .iter()
                    .any(|level| level.width == 1 || level.height == 1),
                "{width}x{height}: the original never creates a level with a side of 1"
            );
            // A flat-colour source must stay exactly that colour through every generated level --
            // proves the filter introduces no drift on uniform input (truncation included: a
            // uniform 128 sums to 512 and `512 >> 2` is exactly 128).
            for level in &levels {
                assert!(level.rgba.iter().all(|&byte| byte == 128));
            }
        }
    }

    #[test]
    fn a_four_by_four_base_generates_only_the_two_by_two_level() {
        let rgba = vec![128u8; 4 * 4 * 4];
        let levels = generate_mip_chain(4, 4, &rgba);
        assert_eq!(levels.len(), 1); // 4x4 -> 2x2, and that is where the original stops
        assert_eq!((levels[0].width, levels[0].height), (2, 2));
    }

    /// `sub_4BF530`'s counter stays `0` when `min(w, h) <= 1`, and it then sets neither
    /// `DDSD_MIPMAPCOUNT` nor `DDSCAPS_MIPMAP`: such a surface gets no mip levels at all, however
    /// long its other side is.
    #[test]
    fn a_base_with_a_side_of_one_generates_no_levels_however_wide_it_is() {
        assert!(generate_mip_chain(1, 1, &[1, 2, 3, 4]).is_empty());
        let rgba = vec![9u8; 256 * 4];
        assert!(generate_mip_chain(256, 1, &rgba).is_empty());
        assert!(generate_mip_chain(1, 256, &rgba).is_empty());
        // 2 is the floor of the chain, not a level that still generates a child.
        let rgba = vec![9u8; 256 * 2 * 4];
        assert!(generate_mip_chain(256, 2, &rgba).is_empty());
    }

    #[test]
    fn a_non_power_of_two_chain_halves_by_rounding_up_and_stops_at_two() {
        // 3x5 exercises odd dimensions on BOTH axes: 3 -> 2 and 5 -> 3, and `min` hits 2 at once.
        let rgba = vec![7u8; 3 * 5 * 4];
        let levels = generate_mip_chain(3, 5, &rgba);
        assert_eq!(levels.len(), 1);
        assert_eq!((levels[0].width, levels[0].height), (2, 3));
        // 9x9: 9 -> 5 -> 3 -> 2, i.e. ceil(log2(9)) = 4 levels counting the base.
        let rgba = vec![7u8; 9 * 9 * 4];
        let levels = generate_mip_chain(9, 9, &rgba);
        let sizes: Vec<(u32, u32)> = levels.iter().map(|l| (l.width, l.height)).collect();
        assert_eq!(sizes, vec![(5, 5), (3, 3), (2, 2)]);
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
        // texels: sum 510, and the original divides with `shr acc, 2` (truncating), so this is
        // exactly 127 -- one below the round-to-nearest 128, and NOT merely "close to" mid-grey.
        // Alpha is a uniform 255, so `1020 >> 2` leaves it exactly 255: truncation only bites
        // where the four samples do not divide evenly.
        for pixel in out.chunks_exact(4) {
            assert_eq!(pixel, [127, 127, 127, 255]);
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
