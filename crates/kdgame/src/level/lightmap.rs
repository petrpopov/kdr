//! Reader for `root/general/lightmap/dat` — the level's baked lightmap atlas.
//!
//! `sub_41E040` (call site `0x41FA7A`, progress stage `ld_loadlevellght`) loads this section into a
//! level-keyed singleton texture, gated by `system.video.lightmaps` (default `1`, `sub_4908A0`).
//! Layout is a 16-byte header `u32 width, u32 height, u32 bpp, u32 size` followed by
//! `size = width * height * bpp / 8` raw bytes. No lightmap files exist on disk; every shipped map
//! embeds one 1024x1024x24bpp RGB atlas.
//!
//! See `crates/kdgame/recon/LEVEL-FORMAT.md` and `recon/raw/sub_41E040.c`.

use super::assets::DecodedTexture;
use super::document::{LevelError, LevelErrorKind};

/// The only bit depth the shipped corpus uses, and the only one this reader accepts.
const SUPPORTED_BPP: u32 = 24;
/// 1024x1024 RGBA is 4 MiB; the budget matches the shipped atlas with no headroom for a hostile
/// header to drive a large reservation.
const MAX_RGBA_BYTES: usize = 4 * 1024 * 1024;

/// A decoded baked lightmap atlas, already expanded to RGBA8 with opaque alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightmapAtlas {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes; the source RGB with alpha forced to 255.
    pub rgba: Vec<u8>,
    /// The header's `size` field when it disagrees with `width * height * bpp / 8`.
    ///
    /// `gigamarket` ships `0x17300000` where `0x00300000` is correct — one corrupted high byte —
    /// while its payload is exactly the right length. The original sizes its image buffer from
    /// `width`/`height`/`bpp` (`sub_4B4EC0`) but then reads `size` bytes into it (`sub_41E040`),
    /// so on that map the stock engine reads 389 MB into a 3 MB allocation. The port derives the
    /// length from the dimensions and records the bogus field here instead.
    pub declared_size_mismatch: Option<u32>,
}

impl LightmapAtlas {
    /// Hand the atlas to the texture-upload path.
    ///
    /// # Errors
    /// Propagates [`super::assets::AssetError`] if the buffer and dimensions disagree, which the
    /// reader's own validation already rules out.
    pub fn into_texture(self) -> Result<DecodedTexture, super::assets::AssetError> {
        DecodedTexture::new(self.width, self.height, self.rgba)
    }
}

fn error(level: &str, section: &str, offset: usize, kind: LevelErrorKind) -> LevelError {
    LevelError {
        level: level.to_string(),
        section: section.to_string(),
        offset,
        kind,
    }
}

/// Decode a `root/general/lightmap/dat` payload, expanding RGB to RGBA.
///
/// # Errors
/// Returns a structured [`LevelError`] — never panics — for a payload shorter than the dimensions
/// require, an unsupported bit depth, zero dimensions, or an atlas beyond the allocation budget.
/// A `size` field disagreeing with the dimensions is recorded, not rejected.
pub fn parse(
    level: &str,
    section: &str,
    payload_start: usize,
    payload: &[u8],
) -> Result<LightmapAtlas, LevelError> {
    const HEADER_BYTES: usize = 16;
    if payload.len() < HEADER_BYTES {
        return Err(error(
            level,
            section,
            payload_start,
            LevelErrorKind::Truncated {
                needed: HEADER_BYTES,
                remaining: payload.len(),
            },
        ));
    }
    let word = |index: usize| {
        let at = index * 4;
        u32::from_le_bytes([
            payload[at],
            payload[at + 1],
            payload[at + 2],
            payload[at + 3],
        ])
    };
    let (width, height, bpp, declared) = (word(0), word(1), word(2), word(3));

    if bpp != SUPPORTED_BPP {
        return Err(error(
            level,
            section,
            payload_start + 8,
            LevelErrorKind::UnsupportedLightmapDepth { bpp },
        ));
    }
    if width == 0 || height == 0 {
        return Err(error(
            level,
            section,
            payload_start,
            LevelErrorKind::BadCount {
                expected: 1,
                got: 0,
            },
        ));
    }

    // Size the destination before trusting `declared`, so a hostile header is an error rather than
    // a multi-gigabyte reservation.
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| usize::try_from(pixels).ok())
        .ok_or_else(|| {
            error(
                level,
                section,
                payload_start,
                LevelErrorKind::ResourceLimit {
                    resource: "lightmap pixels",
                    limit: MAX_RGBA_BYTES / 4,
                },
            )
        })?;
    let rgba_bytes = pixels
        .checked_mul(4)
        .filter(|n| *n <= MAX_RGBA_BYTES)
        .ok_or_else(|| {
            error(
                level,
                section,
                payload_start,
                LevelErrorKind::ResourceLimit {
                    resource: "lightmap RGBA bytes",
                    limit: MAX_RGBA_BYTES,
                },
            )
        })?;

    // The byte count comes from the dimensions, not from `declared`: see
    // `LightmapAtlas::declared_size_mismatch` for why trusting the field is unsafe.
    let expected = pixels * (SUPPORTED_BPP as usize / 8);
    let declared_size_mismatch = (declared as usize != expected).then_some(declared);
    let body = payload
        .get(HEADER_BYTES..HEADER_BYTES + expected)
        .ok_or_else(|| {
            error(
                level,
                section,
                payload_start + HEADER_BYTES,
                LevelErrorKind::Truncated {
                    needed: expected,
                    remaining: payload.len() - HEADER_BYTES,
                },
            )
        })?;

    let mut rgba: Vec<u8> = Vec::new();
    rgba.try_reserve_exact(rgba_bytes).map_err(|_| {
        error(
            level,
            section,
            payload_start,
            LevelErrorKind::Allocation {
                resource: "lightmap atlas",
            },
        )
    })?;
    for texel in body.chunks_exact(3) {
        rgba.extend_from_slice(&[texel[0], texel[1], texel[2], 255]);
    }

    Ok(LightmapAtlas {
        width,
        height,
        rgba,
        declared_size_mismatch,
    })
}
