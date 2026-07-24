//! Minimal uncompressed TGA decoder (image type 2, 16/24/32 bpp) → raster::Canvas (ARGB).
use crate::raster::Canvas;

#[derive(Debug)]
pub enum TgaError {
    TooShort,
    Unsupported(u8),
    BadBpp(u8),
}

/// Decode an uncompressed (type 2) 16-, 24-, or 32-bpp TGA. Handles the vertical-flip bit.
pub fn decode(bytes: &[u8]) -> Result<Canvas, TgaError> {
    if bytes.len() < 18 {
        return Err(TgaError::TooShort);
    }
    let id_len = bytes[0] as usize;
    let img_type = bytes[2];
    if img_type != 2 {
        return Err(TgaError::Unsupported(img_type));
    }
    let w = u16::from_le_bytes([bytes[12], bytes[13]]) as u32;
    let h = u16::from_le_bytes([bytes[14], bytes[15]]) as u32;
    let bpp = bytes[16];
    let desc = bytes[17];
    let top_down = desc & 0x20 != 0; // bit5: 1 = origin top-left
    let bpb = match bpp {
        16 => 2usize,
        24 => 3usize,
        32 => 4usize,
        b => return Err(TgaError::BadBpp(b)),
    };
    let off = 18 + id_len;
    let need = off + (w * h) as usize * bpb;
    if bytes.len() < need {
        return Err(TgaError::TooShort);
    }
    // Some shipped 16-bpp menu TGAs advertise one attribute bit but store zero in that bit for
    // every pixel. The original renderer treats those images as opaque RGB555, not invisible.
    let alpha_plane_used = bpp == 16
        && desc & 0x0F != 0
        && bytes[off..need]
            .chunks_exact(2)
            .any(|pair| u16::from_le_bytes([pair[0], pair[1]]) & 0x8000 != 0);
    let mut c = Canvas::new(w, h);
    for row in 0..h {
        let src_row = if top_down { row } else { h - 1 - row };
        for col in 0..w {
            let i = off + ((src_row * w + col) as usize) * bpb;
            let (r, g, b, a) = if bpp == 16 {
                let pixel = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
                let expand5 = |v: u16| -> u32 {
                    let v = v as u32;
                    (v << 3) | (v >> 2)
                };
                (
                    expand5((pixel >> 10) & 0x1F),
                    expand5((pixel >> 5) & 0x1F),
                    expand5(pixel & 0x1F),
                    if !alpha_plane_used || pixel & 0x8000 != 0 {
                        0xFF
                    } else {
                        0
                    },
                )
            } else {
                (
                    bytes[i + 2] as u32,
                    bytes[i + 1] as u32,
                    bytes[i] as u32, // TGA is BGRA
                    if bpp == 32 { bytes[i + 3] as u32 } else { 0xFF },
                )
            };
            c.px[(row * w + col) as usize] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Build a 1×1 uncompressed 32bpp TGA (BGRA), bottom-up.
    fn tga_1x1_bgra(b: u8, g: u8, r: u8, a: u8) -> Vec<u8> {
        let mut v = vec![0u8; 18];
        v[2] = 2;
        v[12] = 1;
        v[14] = 1;
        v[16] = 32;
        v.extend_from_slice(&[b, g, r, a]);
        v
    }

    fn tga_1x1_a1r5g5b5(pixel: u16) -> Vec<u8> {
        let mut v = vec![0u8; 18];
        v[2] = 2;
        v[12] = 1;
        v[14] = 1;
        v[16] = 16;
        v[17] = 1; // one attribute/alpha bit
        v.extend_from_slice(&pixel.to_le_bytes());
        v
    }

    #[test]
    fn decodes_16bpp_a1r5g5b5_pixel() {
        let c = decode(&tga_1x1_a1r5g5b5(0xFC00)).unwrap();
        assert_eq!(c.get(0, 0), 0xFFFF0000);
    }

    #[test]
    fn treats_all_zero_alpha_plane_as_opaque_for_shipped_16bpp_art() {
        let c = decode(&tga_1x1_a1r5g5b5(0x7C00)).unwrap();
        assert_eq!(c.get(0, 0), 0xFFFF0000);
    }

    #[test]
    fn decodes_32bpp_pixel() {
        let png = tga_1x1_bgra(0x11, 0x22, 0x33, 0x80);
        let c = decode(&png).unwrap();
        assert_eq!(c.get(0, 0), 0x80_33_22_11);
    }
    #[test]
    fn rejects_rle() {
        let mut v = tga_1x1_bgra(0, 0, 0, 0);
        v[2] = 10;
        assert!(matches!(decode(&v), Err(TgaError::Unsupported(10))));
    }
    #[test]
    fn decodes_real_shipped_tga() {
        // Env-gated on the real game dir; skips cleanly in CI.
        let base =
            std::path::Path::new("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher/images");
        let p = base.join("options.tga");
        if !p.exists() {
            return;
        }
        let c = decode(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!((c.w, c.h), (144, 29)); // matches hotspot rect {44,334,188,363}
    }
}
