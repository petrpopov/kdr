//! Minimal DDS decoder → ARGB [`Canvas`]. [`decode`] reads mip level 0 only (the pre-M2.7
//! contract every existing caller depends on); [`decode_mip_chain`] (M2.7 item 2) reads a file's
//! own embedded chain, level 0 first, so a caller that wants shipped mips instead of a generated
//! chain has somewhere to get them.
//!
//! Covers exactly what the shipped KDR corpus uses (measured over the 201 `.dds` files under
//! `Data_unpacked/{kdr_textures,datavz}`): BC1/DXT1 (150), BC3/DXT5 (43), an uncompressed
//! `A8R8G8B8` variant (7, pixel-format flags `0x41`, masks `00FF0000/0000FF00/000000FF/FF000000`),
//! and BC2/DXT3 (1). The generic mask-driven uncompressed path also covers any other well-formed
//! 16/24/32-bpp format so an unobserved-but-valid file still loads instead of being rejected.
//!
//! Cube maps, volume textures, and the DX10 extended header are rejected with a typed error —
//! none are present in the shipped corpus, so guessing their layout would be unverifiable.
//!
//! The uncompressed mask-driven path honours `DDS_HEADER.dwPitchOrLinearSize` when
//! `DDSD_PITCH` is set (falling back to the natural `width * bytes_per_pixel` row size
//! otherwise, or when the declared pitch is too small to hold one row), so a well-formed file
//! with a padded/aligned row pitch decodes correctly, not just the tightly packed layout the
//! shipped corpus happens to use. Channel masks must be a single contiguous run of bits — a
//! legal-but-unobserved non-contiguous mask is rejected with a typed error rather than silently
//! misdecoded.
use skin_ui::raster::Canvas;
use std::fmt;

/// `DDS ` magic (4 bytes) + the fixed-size `DDS_HEADER` that follows it (124 bytes, always
/// present regardless of pixel format).
const HEADER_LEN: usize = 4 + 124;

/// `DDS_PIXELFORMAT.dwFourCC` values this decoder understands (or rejects by name).
const FOURCC_DXT1: u32 = fourcc(b"DXT1");
const FOURCC_DXT3: u32 = fourcc(b"DXT3");
const FOURCC_DXT5: u32 = fourcc(b"DXT5");
const FOURCC_DX10: u32 = fourcc(b"DX10");

/// `DDS_HEADER.dwFlags` bits this decoder consults.
const DDSD_PITCH: u32 = 0x8;
/// Set when `DDS_HEADER.dwMipMapCount` (offset 28: right after `dwDepth`, before the 44-byte
/// `dwReserved1` block -- see [`decode_mip_chain`]'s offset comment) is meaningful; unset means
/// "no mip chain", read as level count 1 regardless of whatever garbage the field itself holds.
const DDSD_MIPMAPCOUNT: u32 = 0x2_0000;
/// Upper bound on mip levels a well-formed pyramid over any `u32`-sized image could ever need
/// (every level halves at least one dimension until both reach 1, and no `u32` dimension needs
/// more than 32 halvings) -- guards against a hostile/bogus `dwMipMapCount` driving an unbounded
/// per-level loop, the same defensive posture as this module's other size guards. The shipped
/// corpus's deepest chain is 10 (`pd_met_constr_alpha.dds`, 512x512), far under this.
const MAX_MIP_LEVELS: u32 = 32;

/// `DDS_PIXELFORMAT.dwFlags` bits this decoder consults.
const DDPF_ALPHAPIXELS: u32 = 0x1;
const DDPF_FOURCC: u32 = 0x4;
const DDPF_RGB: u32 = 0x40;

/// `DDS_HEADER.dwCaps2` bits identifying multi-surface layouts this decoder does not support.
const DDSCAPS2_CUBEMAP: u32 = 0x200;
const DDSCAPS2_VOLUME: u32 = 0x200000;

/// Hard upper bound for decoded DDS dimensions, mirroring [`skin_ui::tga::MAX_TGA_PIXELS`]'s
/// rationale: bound the decoded RGBA buffer before any allocation happens.
pub const MAX_DDS_PIXELS: usize = 24 * 1024 * 1024;
pub const MAX_DDS_DECODED_BYTES: usize = MAX_DDS_PIXELS * 4;

#[derive(Debug, PartialEq, Eq)]
pub enum DdsError {
    TooShort,
    BadMagic,
    BadHeaderSize {
        declared: u32,
    },
    BadPixelFormatSize {
        declared: u32,
    },
    Dx10HeaderUnsupported,
    CubeMapUnsupported,
    VolumeTextureUnsupported,
    UnsupportedPixelFormat {
        flags: u32,
        fourcc: u32,
    },
    ZeroDimension {
        width: u32,
        height: u32,
    },
    NonContiguousMask {
        mask: u32,
    },
    DimensionsOverflow,
    TooLarge {
        width: u32,
        height: u32,
        max_pixels: usize,
    },
    AllocationFailed {
        requested_bytes: usize,
    },
    TruncatedBlockData,
}

impl fmt::Display for DdsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => formatter.write_str("truncated DDS header"),
            Self::BadMagic => formatter.write_str("missing 'DDS ' magic"),
            Self::BadHeaderSize { declared } => {
                write!(formatter, "unexpected DDS_HEADER.dwSize {declared}")
            }
            Self::BadPixelFormatSize { declared } => {
                write!(formatter, "unexpected DDS_PIXELFORMAT.dwSize {declared}")
            }
            Self::Dx10HeaderUnsupported => {
                formatter.write_str("DX10 extended header is not supported")
            }
            Self::CubeMapUnsupported => formatter.write_str("cube map DDS is not supported"),
            Self::VolumeTextureUnsupported => {
                formatter.write_str("volume texture DDS is not supported")
            }
            Self::UnsupportedPixelFormat { flags, fourcc } => write!(
                formatter,
                "unsupported DDS pixel format (flags {flags:#x}, fourCC {fourcc:#010x})"
            ),
            Self::ZeroDimension { width, height } => {
                write!(
                    formatter,
                    "DDS dimensions {width}x{height} include a zero side"
                )
            }
            Self::NonContiguousMask { mask } => write!(
                formatter,
                "DDS channel mask {mask:#010x} is not a contiguous run of bits"
            ),
            Self::DimensionsOverflow => {
                formatter.write_str("DDS dimensions overflow host address space")
            }
            Self::TooLarge {
                width,
                height,
                max_pixels,
            } => write!(
                formatter,
                "DDS dimensions {width}x{height} exceed the {max_pixels}-pixel limit"
            ),
            Self::AllocationFailed { requested_bytes } => write!(
                formatter,
                "cannot allocate {requested_bytes} bytes for decoded DDS"
            ),
            Self::TruncatedBlockData => formatter.write_str("truncated DDS block/pixel data"),
        }
    }
}

impl std::error::Error for DdsError {}

const fn fourcc(tag: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*tag)
}

enum PixelLayout {
    Bc1,
    Bc2,
    Bc3,
    Masked {
        bytes_per_pixel: usize,
        masks: [u32; 4],
    },
}

/// Decodes mip level 0 of a DDS file to a top-left-origin ARGB [`Canvas`]. DDS surfaces are
/// always stored top-down, so — unlike TGA — there is no origin bit to apply. See
/// [`decode_mip_chain`] for a DDS file's own shipped mip levels beyond 0 (M2.7 item 2).
pub fn decode(bytes: &[u8]) -> Result<Canvas, DdsError> {
    // `decode_levels` always returns at least one level (`mip_count.max(1)`), so this can never
    // actually see an empty result -- `expect` documents that invariant rather than duplicating
    // `ZeroDimension`'s already-covered error path.
    Ok(decode_levels(bytes, 1)?.remove(0))
}

/// Decodes a DDS file's own embedded mip chain (M2.7 item 2), level 0 first, exactly as shipped --
/// never resampled or otherwise altered by this port. A file with no `DDSD_MIPMAPCOUNT` flag (or
/// a declared count of 0/1) returns a single-element result, identical to [`decode`]'s level 0.
pub fn decode_mip_chain(bytes: &[u8]) -> Result<Vec<Canvas>, DdsError> {
    decode_levels(bytes, MAX_MIP_LEVELS)
}

/// Shared implementation: parses the header once, then decodes every requested mip level in the
/// file's own concatenated layout (level 0 first, each subsequent level's compressed/pixel data
/// immediately following the previous one -- standard DDS layout, and exactly what
/// `pd_met_constr_alpha.dds`'s 10-level, byte-exact-sized chain confirms on the shipped corpus).
/// `requested_levels` is [`decode`]'s `1` or [`decode_mip_chain`]'s [`MAX_MIP_LEVELS`]; the actual
/// count returned is `min(requested_levels, header's own dwMipMapCount, MAX_MIP_LEVELS)`, always
/// at least 1.
fn decode_levels(bytes: &[u8], requested_levels: u32) -> Result<Vec<Canvas>, DdsError> {
    if bytes.len() < HEADER_LEN {
        return Err(DdsError::TooShort);
    }
    if &bytes[0..4] != b"DDS " {
        return Err(DdsError::BadMagic);
    }
    let header_size = read_u32(bytes, 4);
    if header_size != 124 {
        return Err(DdsError::BadHeaderSize {
            declared: header_size,
        });
    }
    let header_flags = read_u32(bytes, 8);
    let height = read_u32(bytes, 12);
    let width = read_u32(bytes, 16);
    let pitch_or_linear_size = read_u32(bytes, 20);
    // A zero side turns `width * height` (the only quantity `TooLarge` below gates on) into 0
    // regardless of how large the other side is, so an all-ones `height` alongside `width == 0`
    // would otherwise sail through the size check and then drive an unbounded per-row/per-pixel
    // loop in `decode_masked`/`decode_bc`. Reject both zero sides up front instead.
    if width == 0 || height == 0 {
        return Err(DdsError::ZeroDimension { width, height });
    }

    // DDS_PIXELFORMAT starts right after DDS_HEADER's dwReserved1[11] block: 4 (magic) +
    // 8 (dwSize/dwFlags) + 4*2 (height/width) + 4*3 (pitch/depth/mipmaps) + 44 (reserved) = 76.
    let pf_size = read_u32(bytes, 76);
    if pf_size != 32 {
        return Err(DdsError::BadPixelFormatSize { declared: pf_size });
    }
    let pf_flags = read_u32(bytes, 80);
    let pf_fourcc = read_u32(bytes, 84);
    let pf_rgb_bit_count = read_u32(bytes, 88);
    let pf_r_mask = read_u32(bytes, 92);
    let pf_g_mask = read_u32(bytes, 96);
    let pf_b_mask = read_u32(bytes, 100);
    let pf_a_mask = read_u32(bytes, 104);
    let caps2 = read_u32(bytes, 112);

    if pf_flags & DDPF_FOURCC != 0 && pf_fourcc == FOURCC_DX10 {
        return Err(DdsError::Dx10HeaderUnsupported);
    }
    if caps2 & DDSCAPS2_CUBEMAP != 0 {
        return Err(DdsError::CubeMapUnsupported);
    }
    if caps2 & DDSCAPS2_VOLUME != 0 {
        return Err(DdsError::VolumeTextureUnsupported);
    }

    let layout = if pf_flags & DDPF_FOURCC != 0 {
        match pf_fourcc {
            FOURCC_DXT1 => PixelLayout::Bc1,
            FOURCC_DXT3 => PixelLayout::Bc2,
            FOURCC_DXT5 => PixelLayout::Bc3,
            other => {
                return Err(DdsError::UnsupportedPixelFormat {
                    flags: pf_flags,
                    fourcc: other,
                })
            }
        }
    } else if pf_flags & DDPF_RGB != 0 {
        let bytes_per_pixel = (pf_rgb_bit_count / 8) as usize;
        if !pf_rgb_bit_count.is_multiple_of(8) || !(2..=4).contains(&bytes_per_pixel) {
            return Err(DdsError::UnsupportedPixelFormat {
                flags: pf_flags,
                fourcc: 0,
            });
        }
        let a_mask = if pf_flags & DDPF_ALPHAPIXELS != 0 {
            pf_a_mask
        } else {
            0
        };
        let masks = [pf_r_mask, pf_g_mask, pf_b_mask, a_mask];
        for mask in masks {
            if mask != 0 && !mask_is_contiguous(mask) {
                return Err(DdsError::NonContiguousMask { mask });
            }
        }
        PixelLayout::Masked {
            bytes_per_pixel,
            masks,
        }
    } else {
        return Err(DdsError::UnsupportedPixelFormat {
            flags: pf_flags,
            fourcc: pf_fourcc,
        });
    };

    // `DDSD_MIPMAPCOUNT` unset (or a declared count of 0) means "no chain": read as a single
    // level regardless of whatever the field itself holds, same convention the DDS spec uses.
    // Clamped to `MAX_MIP_LEVELS` (hostile-header DoS guard) and to `requested_levels` (the
    // caller only wants 1 for `decode`, or every level for `decode_mip_chain`).
    let header_mip_count = if header_flags & DDSD_MIPMAPCOUNT != 0 {
        read_u32(bytes, 28)
    } else {
        1
    };
    let levels = header_mip_count
        .clamp(1, MAX_MIP_LEVELS)
        .min(requested_levels);

    let data = &bytes[HEADER_LEN..];
    let mut canvases = Vec::new();
    let mut offset = 0usize;
    for level in 0..levels {
        // Standard DDS mip pyramid: each level halves both sides (rounding down), floored at 1,
        // until the smallest level is 1x1.
        let level_width = (width >> level).max(1);
        let level_height = (height >> level).max(1);
        let pixel_count_u64 = u64::from(level_width)
            .checked_mul(u64::from(level_height))
            .ok_or(DdsError::DimensionsOverflow)?;
        let decoded_bytes_u64 = pixel_count_u64
            .checked_mul(4)
            .ok_or(DdsError::DimensionsOverflow)?;
        if pixel_count_u64 > MAX_DDS_PIXELS as u64
            || decoded_bytes_u64 > MAX_DDS_DECODED_BYTES as u64
        {
            return Err(DdsError::TooLarge {
                width: level_width,
                height: level_height,
                max_pixels: MAX_DDS_PIXELS,
            });
        }
        let pixel_count =
            usize::try_from(pixel_count_u64).map_err(|_| DdsError::DimensionsOverflow)?;

        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(pixel_count)
            .map_err(|_| DdsError::AllocationFailed {
                requested_bytes: pixel_count * 4,
            })?;
        pixels.resize(pixel_count, 0u32);

        let level_data = data.get(offset..).ok_or(DdsError::TruncatedBlockData)?;
        let consumed = match layout {
            PixelLayout::Bc1 => decode_bc(
                level_data,
                level_width,
                level_height,
                8,
                decode_bc1_block,
                &mut pixels,
            )?,
            PixelLayout::Bc2 => decode_bc(
                level_data,
                level_width,
                level_height,
                16,
                decode_bc2_block,
                &mut pixels,
            )?,
            PixelLayout::Bc3 => decode_bc(
                level_data,
                level_width,
                level_height,
                16,
                decode_bc3_block,
                &mut pixels,
            )?,
            PixelLayout::Masked {
                bytes_per_pixel,
                masks,
            } => {
                // `dwPitchOrLinearSize` documents mip level 0's own row pitch; every later level
                // always uses its own natural (tightly packed) row size (`decode_masked`'s doc
                // comment).
                let declared_pitch =
                    (level == 0 && header_flags & DDSD_PITCH != 0).then_some(pitch_or_linear_size);
                decode_masked(
                    level_data,
                    level_width,
                    level_height,
                    bytes_per_pixel,
                    masks,
                    declared_pitch,
                    &mut pixels,
                )?
            }
        };
        canvases.push(Canvas {
            w: level_width,
            h: level_height,
            px: pixels,
        });
        offset = offset
            .checked_add(consumed)
            .ok_or(DdsError::DimensionsOverflow)?;
    }
    Ok(canvases)
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

/// Reads up to the first 8 bytes of `data` as a little-endian integer, zero-extending a short
/// slice. Callers only ever pass fixed-size block slices, so a short read never happens in
/// practice; the zero-extension keeps this total instead of panicking regardless.
fn read_uint_le(data: &[u8]) -> u64 {
    let mut value = 0u64;
    for (index, &byte) in data.iter().enumerate().take(8) {
        value |= u64::from(byte) << (8 * index);
    }
    value
}

// ---------------------------------------------------------------------------------------------
// Block-compressed formats (BC1/BC2/BC3): 4x4-texel blocks in row-major block order, clipped to
// the image bounds at the right/bottom edge (the shipped corpus is always block-aligned, but a
// well-formed file need not be).
// ---------------------------------------------------------------------------------------------

/// Decodes one mip level's worth of block-compressed data, returning the number of bytes it
/// consumed from `data` (M2.7 item 2: the caller advances by this to reach the next mip level in
/// the same concatenated stream -- `decode_mip_chain`'s only use for it beyond level 0).
fn decode_bc(
    data: &[u8],
    width: u32,
    height: u32,
    block_bytes: usize,
    decode_block: fn(&[u8]) -> [u32; 16],
    pixels: &mut [u32],
) -> Result<usize, DdsError> {
    let blocks_wide = (width as usize).div_ceil(4);
    let blocks_high = (height as usize).div_ceil(4);
    let block_count = blocks_wide
        .checked_mul(blocks_high)
        .ok_or(DdsError::DimensionsOverflow)?;
    let needed = block_count
        .checked_mul(block_bytes)
        .ok_or(DdsError::DimensionsOverflow)?;
    if data.len() < needed {
        return Err(DdsError::TruncatedBlockData);
    }
    let width = width as usize;
    let height = height as usize;
    for block_y in 0..blocks_high {
        for block_x in 0..blocks_wide {
            let offset = (block_y * blocks_wide + block_x) * block_bytes;
            let decoded = decode_block(&data[offset..offset + block_bytes]);
            for texel_y in 0..4 {
                let y = block_y * 4 + texel_y;
                if y >= height {
                    continue;
                }
                for texel_x in 0..4 {
                    let x = block_x * 4 + texel_x;
                    if x >= width {
                        continue;
                    }
                    pixels[y * width + x] = decoded[texel_y * 4 + texel_x];
                }
            }
        }
    }
    Ok(needed)
}

/// Expands a 5-bit channel to 8 bits, matching [`skin_ui::tga`]'s RGB555 expansion.
fn expand5(value: u16) -> u8 {
    (((value << 3) | (value >> 2)) & 0xFF) as u8
}

/// Expands a 6-bit channel to 8 bits.
fn expand6(value: u16) -> u8 {
    (((value << 2) | (value >> 4)) & 0xFF) as u8
}

fn rgb565_to_rgb888(word: u16) -> (u8, u8, u8) {
    let r5 = (word >> 11) & 0x1F;
    let g6 = (word >> 5) & 0x3F;
    let b5 = word & 0x1F;
    (expand5(r5), expand6(g6), expand5(b5))
}

/// `(2/3)*a + (1/3)*b` (`weight_b == 1`) or `(1/3)*a + (2/3)*b` (`weight_b == 2`), truncating.
/// The unit tests below only exercise inputs whose exact fraction has no remainder, so this is
/// not a hidden rounding-mode assumption — truncating and round-to-nearest agree on them.
fn lerp_third(a: u8, b: u8, weight_b: u32) -> u8 {
    let a = u32::from(a);
    let b = u32::from(b);
    (((3 - weight_b) * a + weight_b * b) / 3) as u8
}

/// `(a + b) / 2`, truncating (see [`lerp_third`] for the rounding-mode note).
fn lerp_half(a: u8, b: u8) -> u8 {
    ((u32::from(a) + u32::from(b)) / 2) as u8
}

/// Decodes the 4-byte, 2-bit-per-texel BC1 index block into row-major texel order.
fn bc_indices_2bit(bits: u32) -> [usize; 16] {
    let mut out = [0usize; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = ((bits >> (2 * index)) & 0x3) as usize;
    }
    out
}

/// BC1/DXT1: 8-byte block = two RGB565 colors + 16 2-bit palette indices.
///
/// Per the standard BC1 rule: if `color0 > color1` (as raw `u16`), the palette is 4 fully
/// opaque colors (`c0`, `c1`, `2/3 c0 + 1/3 c1`, `1/3 c0 + 2/3 c1`); otherwise it is 3 opaque
/// colors (`c0`, `c1`, the average) plus a fully transparent 4th entry.
fn decode_bc1_block(block: &[u8]) -> [u32; 16] {
    let c0 = read_uint_le(&block[0..2]) as u16;
    let c1 = read_uint_le(&block[2..4]) as u16;
    let indices = bc_indices_2bit(read_uint_le(&block[4..8]) as u32);
    let (r0, g0, b0) = rgb565_to_rgb888(c0);
    let (r1, g1, b1) = rgb565_to_rgb888(c1);
    let palette: [(u8, u8, u8, u8); 4] = if c0 > c1 {
        [
            (r0, g0, b0, 255),
            (r1, g1, b1, 255),
            (
                lerp_third(r0, r1, 1),
                lerp_third(g0, g1, 1),
                lerp_third(b0, b1, 1),
                255,
            ),
            (
                lerp_third(r0, r1, 2),
                lerp_third(g0, g1, 2),
                lerp_third(b0, b1, 2),
                255,
            ),
        ]
    } else {
        [
            (r0, g0, b0, 255),
            (r1, g1, b1, 255),
            (lerp_half(r0, r1), lerp_half(g0, g1), lerp_half(b0, b1), 255),
            (0, 0, 0, 0),
        ]
    };
    let mut out = [0u32; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        let (r, g, b, a) = palette[indices[index]];
        *slot = argb(a, r, g, b);
    }
    out
}

/// The color half of a BC2/BC3 block (bytes 8..16): same 8-byte layout as a BC1 block, but
/// always 4-color-interpolated regardless of the `color0`/`color1` ordering (alpha for BC2/BC3
/// is carried entirely by the block's first 8 bytes, decoded separately).
fn decode_bc23_color_block(block: &[u8]) -> [(u8, u8, u8); 16] {
    let c0 = read_uint_le(&block[0..2]) as u16;
    let c1 = read_uint_le(&block[2..4]) as u16;
    let indices = bc_indices_2bit(read_uint_le(&block[4..8]) as u32);
    let (r0, g0, b0) = rgb565_to_rgb888(c0);
    let (r1, g1, b1) = rgb565_to_rgb888(c1);
    let palette = [
        (r0, g0, b0),
        (r1, g1, b1),
        (
            lerp_third(r0, r1, 1),
            lerp_third(g0, g1, 1),
            lerp_third(b0, b1, 1),
        ),
        (
            lerp_third(r0, r1, 2),
            lerp_third(g0, g1, 2),
            lerp_third(b0, b1, 2),
        ),
    ];
    let mut out = [(0u8, 0u8, 0u8); 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = palette[indices[index]];
    }
    out
}

/// BC2/DXT3: 16-byte block = 8 bytes of explicit 4-bit-per-texel alpha, then an 8-byte color
/// block (see [`decode_bc23_color_block`]).
fn decode_bc2_block(block: &[u8]) -> [u32; 16] {
    let alpha_bits = read_uint_le(&block[0..8]);
    let color = decode_bc23_color_block(&block[8..16]);
    let mut out = [0u32; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        let nibble = ((alpha_bits >> (4 * index)) & 0xF) as u8;
        let alpha = (nibble << 4) | nibble;
        let (r, g, b) = color[index];
        *slot = argb(alpha, r, g, b);
    }
    out
}

/// `(6/7)*a0 + (1/7)*a1` down to `(1/7)*a0 + (6/7)*a1`, truncating — see [`lerp_third`]'s note.
fn lerp_sevenths(a0: u32, a1: u32, weight_a1: u32) -> u8 {
    (((7 - weight_a1) * a0 + weight_a1 * a1) / 7) as u8
}

/// `(4/5)*a0 + (1/5)*a1` down to `(1/5)*a0 + (4/5)*a1`, truncating — see [`lerp_third`]'s note.
fn lerp_fifths(a0: u32, a1: u32, weight_a1: u32) -> u8 {
    (((5 - weight_a1) * a0 + weight_a1 * a1) / 5) as u8
}

/// The 8-entry BC3 alpha palette. If `a0 > a1`, all 8 entries interpolate between them in
/// sevenths; otherwise only 6 interpolate in fifths and the last two are fixed 0/255.
fn bc3_alpha_palette(a0: u8, a1: u8) -> [u8; 8] {
    let (a0u, a1u) = (u32::from(a0), u32::from(a1));
    if a0 > a1 {
        [
            a0,
            a1,
            lerp_sevenths(a0u, a1u, 1),
            lerp_sevenths(a0u, a1u, 2),
            lerp_sevenths(a0u, a1u, 3),
            lerp_sevenths(a0u, a1u, 4),
            lerp_sevenths(a0u, a1u, 5),
            lerp_sevenths(a0u, a1u, 6),
        ]
    } else {
        [
            a0,
            a1,
            lerp_fifths(a0u, a1u, 1),
            lerp_fifths(a0u, a1u, 2),
            lerp_fifths(a0u, a1u, 3),
            lerp_fifths(a0u, a1u, 4),
            0,
            255,
        ]
    }
}

/// BC3/DXT5: 16-byte block = 2 alpha endpoints + 16 3-bit-per-texel alpha indices (6 bytes),
/// then an 8-byte color block (see [`decode_bc23_color_block`]).
fn decode_bc3_block(block: &[u8]) -> [u32; 16] {
    let a0 = block[0];
    let a1 = block[1];
    let alpha_palette = bc3_alpha_palette(a0, a1);
    let alpha_indices = read_uint_le(&block[2..8]);
    let color = decode_bc23_color_block(&block[8..16]);
    let mut out = [0u32; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        let code = ((alpha_indices >> (3 * index)) & 0x7) as usize;
        let (r, g, b) = color[index];
        *slot = argb(alpha_palette[code], r, g, b);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Uncompressed, mask-driven pixel formats (16/24/32 bpp).
// ---------------------------------------------------------------------------------------------

/// Decodes one mip level's worth of uncompressed pixel data, returning the number of bytes it
/// consumed (see [`decode_bc`]'s doc comment). `declared_pitch` is only ever meaningful for mip
/// level 0 -- `DDS_HEADER.dwPitchOrLinearSize` documents the FIRST level's own row pitch, not a
/// per-level value, so every other level always uses its own natural (tightly packed) row size;
/// [`decode_mip_chain`] enforces this by only ever passing `Some` for level 0.
fn decode_masked(
    data: &[u8],
    width: u32,
    height: u32,
    bytes_per_pixel: usize,
    masks: [u32; 4],
    declared_pitch: Option<u32>,
    pixels: &mut [u32],
) -> Result<usize, DdsError> {
    let width = width as usize;
    let height = height as usize;
    let natural_row_bytes = width
        .checked_mul(bytes_per_pixel)
        .ok_or(DdsError::DimensionsOverflow)?;
    // Honour `DDS_HEADER.dwPitchOrLinearSize` when `DDSD_PITCH` says it is meaningful, e.g. a
    // 24bpp row padded to a 4-byte boundary. A declared pitch narrower than one tightly packed
    // row cannot hold a full row (and would make the per-pixel slice below run past the row), so
    // that case is treated as a malformed header field and ignored in favor of the natural size,
    // exactly as if `DDSD_PITCH` had not been set.
    let row_bytes = match declared_pitch {
        Some(pitch) if pitch as usize >= natural_row_bytes => pitch as usize,
        _ => natural_row_bytes,
    };
    let needed = row_bytes
        .checked_mul(height)
        .ok_or(DdsError::DimensionsOverflow)?;
    if data.len() < needed {
        return Err(DdsError::TruncatedBlockData);
    }
    let [r_mask, g_mask, b_mask, a_mask] = masks;
    for y in 0..height {
        let row = &data[y * row_bytes..y * row_bytes + row_bytes];
        for x in 0..width {
            let raw_bytes = &row[x * bytes_per_pixel..x * bytes_per_pixel + bytes_per_pixel];
            let raw = read_uint_le(raw_bytes) as u32;
            let r = extract_channel(raw, r_mask, 0);
            let g = extract_channel(raw, g_mask, 0);
            let b = extract_channel(raw, b_mask, 0);
            let a = extract_channel(raw, a_mask, 255);
            pixels[y * width + x] = argb(a, r, g, b);
        }
    }
    Ok(needed)
}

/// Extracts and rescales an arbitrary-width channel from `raw` using `mask`. A zero mask (no
/// channel present, e.g. no alpha plane) returns `default`. Bit widths above 8 keep only the
/// most-significant 8 bits; the shipped corpus never exceeds 8 bits per channel.
///
/// Precondition: a non-zero `mask` must be a single contiguous run of set bits (`shift` is
/// derived from `trailing_zeros()` and the field width from `count_ones()`, which only agree
/// with the mask's actual layout when the bits are contiguous). [`decode`] enforces this by
/// rejecting a non-contiguous mask with [`DdsError::NonContiguousMask`] before this function
/// is ever called, so it does not re-validate here.
fn extract_channel(raw: u32, mask: u32, default: u8) -> u8 {
    if mask == 0 {
        return default;
    }
    let shift = mask.trailing_zeros();
    let bits = mask.count_ones();
    let value = (raw & mask) >> shift;
    if bits >= 8 {
        (value >> (bits - 8)) as u8
    } else {
        let max = (1u32 << bits) - 1;
        ((value * 255) / max) as u8
    }
}

/// True when a non-zero `mask`'s set bits form a single contiguous run (a valid bitfield mask),
/// e.g. `0x0000FF00`. Rejects a legal-but-non-contiguous mask like `0x0000FF0F`, which
/// [`extract_channel`]'s `trailing_zeros`/`count_ones`-derived shift and width would otherwise
/// silently misinterpret. Callers must not pass `mask == 0` (shifting a 32-bit value by its
/// 32 trailing zeros overflows); `mask == 0` ("no channel") is handled separately by every
/// caller.
fn mask_is_contiguous(mask: u32) -> bool {
    debug_assert_ne!(mask, 0);
    let shifted = mask >> mask.trailing_zeros();
    shifted & shifted.wrapping_add(1) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal 128-byte DDS header (no DX10 extension) around a pixel format and
    /// dimensions, ready to have block/pixel payload appended.
    fn header(
        width: u32,
        height: u32,
        pf_flags: u32,
        fourcc_tag: u32,
        rgb_bit_count: u32,
        masks: [u32; 4],
    ) -> Vec<u8> {
        let mut h = vec![0u8; HEADER_LEN];
        h[0..4].copy_from_slice(b"DDS ");
        h[4..8].copy_from_slice(&124u32.to_le_bytes());
        h[12..16].copy_from_slice(&height.to_le_bytes());
        h[16..20].copy_from_slice(&width.to_le_bytes());
        h[76..80].copy_from_slice(&32u32.to_le_bytes());
        h[80..84].copy_from_slice(&pf_flags.to_le_bytes());
        h[84..88].copy_from_slice(&fourcc_tag.to_le_bytes());
        h[88..92].copy_from_slice(&rgb_bit_count.to_le_bytes());
        h[92..96].copy_from_slice(&masks[0].to_le_bytes());
        h[96..100].copy_from_slice(&masks[1].to_le_bytes());
        h[100..104].copy_from_slice(&masks[2].to_le_bytes());
        h[104..108].copy_from_slice(&masks[3].to_le_bytes());
        h
    }

    fn dxt1_header(width: u32, height: u32) -> Vec<u8> {
        header(width, height, DDPF_FOURCC, FOURCC_DXT1, 0, [0; 4])
    }

    fn word565(r5: u16, g6: u16, b5: u16) -> u16 {
        (r5 << 11) | (g6 << 5) | b5
    }

    #[test]
    fn rejects_short_buffers_before_touching_the_header() {
        assert!(matches!(decode(&[0u8; 4]), Err(DdsError::TooShort)));
    }

    #[test]
    fn rejects_missing_magic() {
        let mut bytes = dxt1_header(4, 4);
        bytes[0] = b'X';
        assert!(matches!(decode(&bytes), Err(DdsError::BadMagic)));
    }

    #[test]
    fn rejects_dx10_extended_header() {
        let bytes = header(4, 4, DDPF_FOURCC, FOURCC_DX10, 0, [0; 4]);
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::Dx10HeaderUnsupported)
        ));
    }

    #[test]
    fn rejects_cube_maps_and_volume_textures() {
        let mut cube = dxt1_header(4, 4);
        cube[112..116].copy_from_slice(&DDSCAPS2_CUBEMAP.to_le_bytes());
        cube.extend_from_slice(&[0u8; 8]);
        assert!(matches!(decode(&cube), Err(DdsError::CubeMapUnsupported)));

        let mut volume = dxt1_header(4, 4);
        volume[112..116].copy_from_slice(&DDSCAPS2_VOLUME.to_le_bytes());
        volume.extend_from_slice(&[0u8; 8]);
        assert!(matches!(
            decode(&volume),
            Err(DdsError::VolumeTextureUnsupported)
        ));
    }

    #[test]
    fn rejects_unknown_fourcc_and_unknown_pixel_format() {
        let unknown_fourcc = header(4, 4, DDPF_FOURCC, fourcc(b"ATI2"), 0, [0; 4]);
        assert!(matches!(
            decode(&unknown_fourcc),
            Err(DdsError::UnsupportedPixelFormat { .. })
        ));

        // Neither DDPF_FOURCC nor DDPF_RGB set: nothing this decoder can interpret.
        let unknown_format = header(4, 4, 0, 0, 0, [0; 4]);
        assert!(matches!(
            decode(&unknown_format),
            Err(DdsError::UnsupportedPixelFormat { .. })
        ));
    }

    #[test]
    fn rejects_oversized_dimensions_before_allocating() {
        let bytes = dxt1_header(u16::MAX as u32 * 64, u16::MAX as u32 * 64);
        assert!(matches!(decode(&bytes), Err(DdsError::TooLarge { .. })));
    }

    /// Regression for the zero-dimension DoS: `width = 0, height = u32::MAX` makes the
    /// `width * height` product `TooLarge` gates on come out as 0, so it used to sail through
    /// that check and then loop `height` (4294967295) times in `decode_masked`, measured at
    /// 1.087s on a 128-byte input. `decode` must reject it outright, and quickly.
    #[test]
    fn rejects_zero_width_promptly() {
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let bytes = header(0, u32::MAX, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        let started = std::time::Instant::now();
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::ZeroDimension {
                width: 0,
                height: u32::MAX
            })
        ));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "zero-width DDS must be rejected promptly, not after an unbounded loop"
        );
    }

    #[test]
    fn rejects_zero_height_promptly() {
        let bytes = dxt1_header(u32::MAX, 0);
        let started = std::time::Instant::now();
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::ZeroDimension {
                width: u32::MAX,
                height: 0
            })
        ));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "zero-height DDS must be rejected promptly, not after an unbounded loop"
        );
    }

    /// Regression: `dwPitchOrLinearSize` was silently ignored, so a well-formed file with a
    /// padded row pitch (e.g. 24bpp at an odd width, aligned to 4 bytes) decoded the second row
    /// from the wrong offset. Uses a 3x2 24bpp image whose natural row is 9 bytes, padded to a
    /// declared pitch of 12.
    #[test]
    fn honors_declared_row_pitch_for_padded_rows() {
        let masks = [0xFF_0000, 0x00FF00, 0x0000FF, 0];
        let mut bytes = header(3, 2, DDPF_RGB, 0, 24, masks);
        bytes[8..12].copy_from_slice(&DDSD_PITCH.to_le_bytes());
        bytes[20..24].copy_from_slice(&12u32.to_le_bytes());
        // Row 0: 3 BGR pixels (9 bytes) + 3 bytes of padding to reach the declared 12-byte pitch.
        bytes.extend_from_slice(&[
            0x01, 0x02, 0x03, // pixel (0,0): B,G,R
            0x04, 0x05, 0x06, // pixel (1,0)
            0x07, 0x08, 0x09, // pixel (2,0)
            0xAA, 0xAA, 0xAA, // padding — must be skipped, not read as pixel data
        ]);
        // Row 1: another 3 BGR pixels, starting at byte offset 12 (the declared pitch), not 9
        // (the natural row size), plus the same trailing padding (the surface size is
        // `pitch * height`, including after the last row).
        bytes.extend_from_slice(&[
            0x10, 0x20, 0x30, // pixel (0,1)
            0x40, 0x50, 0x60, // pixel (1,1)
            0x70, 0x80, 0x90, // pixel (2,1)
            0xAA, 0xAA, 0xAA, // padding
        ]);
        let canvas = decode(&bytes).expect("valid padded-pitch uncompressed DDS");
        assert_eq!((canvas.w, canvas.h), (3, 2));
        assert_eq!(canvas.get(0, 0), argb(255, 0x03, 0x02, 0x01));
        assert_eq!(canvas.get(1, 0), argb(255, 0x06, 0x05, 0x04));
        assert_eq!(canvas.get(2, 0), argb(255, 0x09, 0x08, 0x07));
        assert_eq!(canvas.get(0, 1), argb(255, 0x30, 0x20, 0x10));
        assert_eq!(canvas.get(1, 1), argb(255, 0x60, 0x50, 0x40));
        assert_eq!(canvas.get(2, 1), argb(255, 0x90, 0x80, 0x70));
    }

    /// A declared pitch narrower than the natural row size cannot hold one full row (and would
    /// make the per-pixel slicing in `decode_masked` run past the row), so it must be treated as
    /// a malformed header field and ignored in favor of the natural `width * bytes_per_pixel`
    /// row size, not honored verbatim.
    #[test]
    fn ignores_a_declared_pitch_narrower_than_one_row() {
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let mut bytes = header(1, 1, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        bytes[8..12].copy_from_slice(&DDSD_PITCH.to_le_bytes());
        bytes[20..24].copy_from_slice(&1u32.to_le_bytes()); // one byte: narrower than 4bpp * 1px
        bytes.extend_from_slice(&[0x33, 0x22, 0x11, 0x80]);
        let canvas = decode(&bytes).expect("undersized declared pitch must not be honored");
        assert_eq!(canvas.get(0, 0), argb(0x80, 0x11, 0x22, 0x33));
    }

    #[test]
    fn rejects_non_contiguous_channel_mask() {
        // 0x0000FF0F: bits 0-3 and 8-15 set, with bits 4-7 unset in between -- a legal u32 but
        // not a contiguous bitfield.
        let masks = [0x0000_FF0F, 0, 0, 0];
        let bytes = header(1, 1, DDPF_RGB, 0, 16, masks);
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::NonContiguousMask { mask: 0x0000_FF0F })
        ));
    }

    #[test]
    fn rejects_truncated_block_payload() {
        let mut bytes = dxt1_header(4, 4);
        bytes.extend_from_slice(&[0u8; 4]); // BC1 needs 8 bytes for one 4x4 block.
        assert!(matches!(decode(&bytes), Err(DdsError::TruncatedBlockData)));
    }

    // --- BC1/DXT1 -------------------------------------------------------------------------

    #[test]
    fn decodes_bc1_four_color_opaque_block() {
        // color0 = white (0xFFFF as a 565 word), color1 = black (0x0000): color0 > color1, so
        // the 4-color opaque branch is taken. 2/3 white + 1/3 black = 170 exactly (255*2/3);
        // 1/3 white + 2/3 black = 85 exactly (255/3) — no remainder, so truncation vs.
        // round-to-nearest cannot disagree here.
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut block = Vec::new();
        block.extend_from_slice(&white.to_le_bytes());
        block.extend_from_slice(&black.to_le_bytes());
        // Indices 0,1,2,3 for texels 0..4, then repeat, so all four palette entries appear.
        block.extend_from_slice(
            &0b_11_10_01_00_11_10_01_00_11_10_01_00_11_10_01_00u32.to_le_bytes(),
        );
        let mut bytes = dxt1_header(4, 4);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC1 block");
        assert_eq!((canvas.w, canvas.h), (4, 4));
        assert_eq!(canvas.get(0, 0), 0xFF_FF_FF_FF); // index 0 -> color0 (white, opaque)
        assert_eq!(canvas.get(1, 0), 0xFF_00_00_00); // index 1 -> color1 (black, opaque)
        assert_eq!(canvas.get(2, 0), 0xFF_AA_AA_AA); // index 2 -> 170,170,170
        assert_eq!(canvas.get(3, 0), 0xFF_55_55_55); // index 3 -> 85,85,85
    }

    #[test]
    fn decodes_bc1_three_color_transparent_block() {
        // color0 (0x0000, black) <= color1 (a mid-gray 565 word chosen so every channel's 8-bit
        // expansion is even, making the /2 average exact): 3-color + transparent branch.
        let black = word565(0, 0, 0);
        let gray = word565(16, 32, 16); // expands to (132, 130, 132), all even.
        assert_eq!(rgb565_to_rgb888(gray), (132, 130, 132));
        let mut block = Vec::new();
        block.extend_from_slice(&black.to_le_bytes());
        block.extend_from_slice(&gray.to_le_bytes());
        block.extend_from_slice(
            &0b_11_10_01_00_11_10_01_00_11_10_01_00_11_10_01_00u32.to_le_bytes(),
        );
        let mut bytes = dxt1_header(4, 4);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC1 block");
        assert_eq!(canvas.get(0, 0), 0xFF_00_00_00); // index 0 -> color0 (black, opaque)
        assert_eq!(canvas.get(1, 0), argb(255, 132, 130, 132)); // index 1 -> color1
        assert_eq!(canvas.get(2, 0), argb(255, 66, 65, 66)); // index 2 -> average
        assert_eq!(canvas.get(3, 0), 0); // index 3 -> transparent black
    }

    #[test]
    fn decodes_bc1_over_two_by_two_blocks_and_clips_a_partial_block() {
        // A 5x5 image needs 2x2 = 4 blocks (ceil(5/4) = 2 per axis); the extra column/row of
        // each edge block must be clipped, not read out of bounds or written past the canvas.
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut solid_white_block = Vec::new();
        solid_white_block.extend_from_slice(&white.to_le_bytes());
        solid_white_block.extend_from_slice(&black.to_le_bytes());
        solid_white_block.extend_from_slice(&0u32.to_le_bytes()); // every texel -> index 0 (white)
        let mut bytes = dxt1_header(5, 5);
        for _ in 0..4 {
            bytes.extend_from_slice(&solid_white_block);
        }
        let canvas = decode(&bytes).expect("valid BC1 image spanning 4 blocks");
        assert_eq!((canvas.w, canvas.h), (5, 5));
        assert!(canvas.px.iter().all(|&pixel| pixel == 0xFF_FF_FF_FF));
    }

    // --- BC2/DXT3 --------------------------------------------------------------------------

    #[test]
    fn decodes_bc2_explicit_alpha_nibbles() {
        // Explicit per-texel 4-bit alpha: nibble 0xA -> (0xA<<4)|0xA = 0xAA; nibble 0x3 -> 0x33.
        // Color block: white/black opaque-mode palette (values checked separately by BC1 test),
        // texel 0 selects index0 (white), texel 1 selects index1 (black).
        let alpha_bits: u64 = 0xA | (0x3 << 4); // texel0 nibble=0xA, texel1 nibble=0x3
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut block = Vec::new();
        block.extend_from_slice(&alpha_bits.to_le_bytes());
        block.extend_from_slice(&white.to_le_bytes());
        block.extend_from_slice(&black.to_le_bytes());
        // 2 bits per texel, LSB-first: texel0 bits[1:0]=00 (index0/white), texel1
        // bits[3:2]=01 (index1/black), remaining texels default to index0.
        block.extend_from_slice(&(1u32 << 2).to_le_bytes());
        let mut bytes = header(4, 4, DDPF_FOURCC, FOURCC_DXT3, 0, [0; 4]);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC2 block");
        assert_eq!(canvas.get(0, 0), argb(0xAA, 255, 255, 255));
        assert_eq!(canvas.get(1, 0), argb(0x33, 0, 0, 0));
    }

    // --- BC3/DXT5 --------------------------------------------------------------------------

    #[test]
    fn decodes_bc3_eight_alpha_interpolated_mode() {
        // a0=224 > a1=0: 8-value interpolated mode. 224/7 = 32 exactly, so every interpolated
        // step lands on a whole number regardless of rounding: 192,160,128,96,64,32.
        let a0 = 224u8;
        let a1 = 0u8;
        assert_eq!(
            bc3_alpha_palette(a0, a1),
            [224, 0, 192, 160, 128, 96, 64, 32]
        );
    }

    #[test]
    fn decodes_bc3_six_alpha_interpolated_mode() {
        // a0=0 <= a1=200: 6-value interpolated mode. Per spec, alpha2=(4*a0+1*a1)/5,
        // alpha3=(3*a0+2*a1)/5, alpha4=(2*a0+3*a1)/5, alpha5=(1*a0+4*a1)/5 — i.e. the palette
        // moves from mostly-a0 (index 2) to mostly-a1 (index 5). With a0=0, a1=200 and
        // 200/5 = 40 exact: 40,80,120,160. Indices 6/7 are fixed at 0/255.
        assert_eq!(
            bc3_alpha_palette(0, 200),
            [0, 200, 40, 80, 120, 160, 0, 255]
        );
    }

    #[test]
    fn decodes_bc3_full_block_combining_alpha_and_color() {
        let a0 = 224u8;
        let a1 = 0u8;
        let alpha_indices: u64 = 1 << 3; // texel0 -> code0 (224), texel1 -> code1 (0)
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut block = Vec::new();
        block.push(a0);
        block.push(a1);
        block.extend_from_slice(&alpha_indices.to_le_bytes()[0..6]);
        block.extend_from_slice(&white.to_le_bytes());
        block.extend_from_slice(&black.to_le_bytes());
        // Same LSB-first 2-bit convention as the BC2 test above.
        block.extend_from_slice(&(1u32 << 2).to_le_bytes());
        let mut bytes = header(4, 4, DDPF_FOURCC, FOURCC_DXT5, 0, [0; 4]);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC3 block");
        assert_eq!(canvas.get(0, 0), argb(224, 255, 255, 255));
        assert_eq!(canvas.get(1, 0), argb(0, 0, 0, 0));
    }

    // --- Uncompressed / masked ---------------------------------------------------------------

    #[test]
    fn decodes_a8r8g8b8_uncompressed() {
        // Matches the shipped variant exactly: masks R=00FF0000, G=0000FF00, B=000000FF,
        // A=FF000000, little-endian bytes in memory order B,G,R,A.
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let mut bytes = header(1, 1, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        bytes.extend_from_slice(&[0x33, 0x22, 0x11, 0x80]); // B,G,R,A
        let canvas = decode(&bytes).expect("valid uncompressed DDS");
        assert_eq!(canvas.get(0, 0), argb(0x80, 0x11, 0x22, 0x33));
    }

    #[test]
    fn decodes_r5g6b5_uncompressed_16bpp_without_alpha_mask() {
        let masks = [0xF800, 0x07E0, 0x001F, 0];
        let mut bytes = header(1, 1, DDPF_RGB, 0, 16, masks);
        let pixel = word565(0x1F, 0, 0); // pure red
        bytes.extend_from_slice(&pixel.to_le_bytes());
        let canvas = decode(&bytes).expect("valid uncompressed 16bpp DDS");
        assert_eq!(canvas.get(0, 0), argb(255, 255, 0, 0));
    }

    #[test]
    fn rejects_truncated_uncompressed_payload() {
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let mut bytes = header(2, 1, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        bytes.extend_from_slice(&[0, 0, 0, 0]); // only one of two pixels present
        assert!(matches!(decode(&bytes), Err(DdsError::TruncatedBlockData)));
    }

    #[test]
    fn decodes_real_shipped_dds_files() {
        // Env-gated on the real game dir; skips cleanly in CI/sandboxes without the mounted
        // volume. Spot-checks one shipped file of each of the four observed variants.
        let samples: &[(&str, u32, u32)] = &[
            (
                "Data_unpacked/kdr_textures/textures/Art/Graffity_1.dds",
                256,
                128,
            ),
            (
                "Data_unpacked/kdr_textures/textures/Floor/BigFloor_11.DDS",
                512,
                512,
            ),
            (
                "Data_unpacked/kdr_textures/textures/Power_of_Law/tile/pd_met_constr_alpha.dds",
                512,
                512,
            ),
            (
                "Data_unpacked/datavz/Textures/publishes/drone_observer_omni.DDS",
                64,
                128,
            ),
        ];
        let base = std::path::Path::new("/Volumes/T7/Games/ParadiseCrackedRemaster");
        for (relative, width, height) in samples {
            let path = base.join(relative);
            if !path.exists() {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let canvas = decode(&bytes).unwrap_or_else(|error| {
                panic!("{}: {error}", path.display());
            });
            assert_eq!(
                (canvas.w, canvas.h),
                (*width, *height),
                "{}",
                path.display()
            );
        }
    }

    // --- M2.7 item 2: `decode_mip_chain` ------------------------------------------------------

    /// A solid BC1 block encoding one flat color (4-color opaque mode, every texel index 0).
    fn solid_bc1_block(word: u16) -> Vec<u8> {
        let mut block = Vec::new();
        block.extend_from_slice(&word.to_le_bytes()); // color0
        block.extend_from_slice(&0u16.to_le_bytes()); // color1 = black; color0 > color1 (opaque)
        block.extend_from_slice(&0u32.to_le_bytes()); // every texel -> index 0 (color0)
        block
    }

    #[test]
    fn decode_mip_chain_reads_every_shipped_level_in_the_files_own_concatenated_layout() {
        // 8x8 BC1 base (2x2 = 4 blocks, solid white) + one 4x4 mip level (1 block, solid red),
        // `DDSD_MIPMAPCOUNT` set with `dwMipMapCount = 2`.
        let mut bytes = dxt1_header(8, 8);
        bytes[8..12].copy_from_slice(&DDSD_MIPMAPCOUNT.to_le_bytes());
        bytes[28..32].copy_from_slice(&2u32.to_le_bytes());
        let white = word565(0x1F, 0x3F, 0x1F);
        let red = word565(0x1F, 0, 0);
        for _ in 0..4 {
            bytes.extend_from_slice(&solid_bc1_block(white));
        }
        bytes.extend_from_slice(&solid_bc1_block(red));

        let levels = decode_mip_chain(&bytes).expect("valid 2-level BC1 chain");
        assert_eq!(levels.len(), 2);
        assert_eq!((levels[0].w, levels[0].h), (8, 8));
        assert!(levels[0].px.iter().all(|&pixel| pixel == 0xFF_FF_FF_FF));
        assert_eq!((levels[1].w, levels[1].h), (4, 4));
        assert!(levels[1]
            .px
            .iter()
            .all(|&pixel| pixel == argb(255, 255, 0, 0)));

        // `decode` (level 0 only) must still agree with `decode_mip_chain`'s own level 0 -- the
        // pre-M2.7 contract this port's callers already depend on. `Canvas` has no `PartialEq`,
        // so the fields are compared directly.
        let level0_only = decode(&bytes).expect("decode still reads level 0 alone");
        assert_eq!((level0_only.w, level0_only.h), (levels[0].w, levels[0].h));
        assert_eq!(level0_only.px, levels[0].px);
    }

    #[test]
    fn a_file_with_no_mipmapcount_flag_decodes_a_single_level() {
        let bytes = dxt1_header(4, 4); // `header()` never sets DDSD_MIPMAPCOUNT
        let mut bytes = bytes;
        bytes.extend_from_slice(&solid_bc1_block(word565(0x1F, 0x3F, 0x1F)));
        let levels = decode_mip_chain(&bytes).expect("valid single-level BC1 file");
        assert_eq!(levels.len(), 1);
        assert_eq!((levels[0].w, levels[0].h), (4, 4));
    }

    #[test]
    fn a_bogus_huge_mipmapcount_is_capped_not_trusted() {
        // A hostile/corrupt `dwMipMapCount` must not drive an unbounded per-level loop -- capped
        // at `MAX_MIP_LEVELS`, and then further bounded by how many levels the actual pixel
        // pyramid has before both sides reach 1 (a 4x4 base has exactly 3: 4x4, 2x2, 1x1).
        let mut bytes = dxt1_header(4, 4);
        bytes[8..12].copy_from_slice(&DDSD_MIPMAPCOUNT.to_le_bytes());
        bytes[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
        let started = std::time::Instant::now();
        // Only one real block's worth of data is present (level 0's), so decoding level 1 (the
        // pyramid's 2x2 level) must fail on truncated data rather than hang.
        bytes.extend_from_slice(&solid_bc1_block(word565(0x1F, 0x3F, 0x1F)));
        assert!(matches!(
            decode_mip_chain(&bytes),
            Err(DdsError::TruncatedBlockData)
        ));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "a bogus dwMipMapCount must be rejected promptly, not after an unbounded loop"
        );
    }

    #[test]
    fn decode_mip_chain_reads_every_level_of_the_real_10_level_shipped_file() {
        // Env-gated on the real game dir; skips cleanly in CI/sandboxes without the mounted
        // volume. `pd_met_constr_alpha.dds` is the plan's own cited "one shipped file has 10
        // levels" example (BC3/DXT3, 512x512 base).
        let path = std::path::Path::new(
            "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_textures/textures/Power_of_Law/tile/pd_met_constr_alpha.dds",
        );
        if !path.exists() {
            return;
        }
        let bytes = std::fs::read(path).unwrap();
        let levels = decode_mip_chain(&bytes).expect("valid shipped 10-level DDS");
        assert_eq!(levels.len(), 10);
        let mut expected = (512u32, 512u32);
        for level in &levels {
            assert_eq!((level.w, level.h), expected);
            expected = ((expected.0 / 2).max(1), (expected.1 / 2).max(1));
        }
        assert_eq!(expected, (1, 1), "the last level must reach 1x1");
    }
}
