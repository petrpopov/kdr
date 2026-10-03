//! `.mlf` bitmap fonts — the format every screen of the original's interface draws through.
//!
//! Recon: notes `0x4B9E40` (the reader), `0x4B9580` (the pen) and `0x4B9B00` (the correction
//! below). Ten font files ship; nine are `.mlf` and this module reads all nine.
//!
//! # The file
//!
//! ```text
//! 0x00  u32       offset of the block, 24 on every shipped file
//! 0x04  char[15]  "MiST land Font\0"
//! 0x13  u16       version, 1
//! --- at `offset`, one 7184-byte block (the original reads it in a single call) ---
//! +0       u32                   block size, 7184 -- also the atlas's offset FROM THE BLOCK
//! +4       u32                   line height
//! +8       [256] { i32 x,y,w,h } glyph rectangle in the atlas
//! +4104    [256] { i32 a,b,c }   glyph metrics, see [`Glyph::advance`]
//! +7176    u32                   atlas width
//! +7180    u32                   atlas height
//! --- at `offset + block size` = 7208, to end of file ---
//!          u8[width * height]    the atlas, ONE BYTE PER PIXEL, no header, no palette
//! ```
//!
//! The tail length is not stored anywhere: the original just reads to the end. That it is exactly
//! `width * height` is a MEASUREMENT over all nine shipped files, and it is what proves the pixel
//! is one byte — see the corpus test.
//!
//! # Two things that would be guesses if they were not measured
//!
//! * **The byte is both the colour and the alpha.** `sub_4B9B00` expands each source byte with
//!   `*dst++ = 16843009 * b`, and `16843009` is `0x01010101`: the byte lands in all four channels
//!   of a 32-bit surface. So a glyph is white, modulated by intensity — the font carries no colour
//!   of its own and whatever tints it does so at draw time.
//! * **The atlas is NOT stored upside down**, even though the loop in `sub_4B9B00` fills its
//!   destination surface from the last row upwards. The glyph rectangles address the file's rows
//!   directly. Read off the DATA, not the pseudocode: taking `biggest.mlf`'s `A` (rect
//!   `34,164,28,40`) straight out of the file draws a flawless capital A, and flipping it draws
//!   noise. The first version of recon note `0x4B9E40` claimed the opposite and was withdrawn the
//!   same hour — recon note `0x4B9B00` records the refutation.
//!
//! # The pen
//!
//! `sub_4B9580` draws one glyph and reports where the next one starts:
//!
//! ```text
//! blit source = the glyph's whole rectangle
//! blit at     = (pen_x + a, y)
//! next pen_x  = pen_x + a + b + c
//! ```
//!
//! so the three metrics are (left bearing, ink width, right bearing) and their sum is the advance.
//! On 2258 of the 2304 shipped glyphs that sum equals the rectangle's own width; the 46 that
//! differ are authored spacing, not a misread table — the disassembly adds all three regardless.
//!
//! A line break advances by the file's own line height (`sub_4B9F50`: `y += *(this + 3)`).
//!
//! # What this module deliberately does not do
//!
//! Word wrapping and word spacing. `sub_4B9F50` draws a paragraph that is ALREADY laid out —
//! lines of 28 bytes holding words of 12 — and inserts a `0x20` between words itself. Whoever
//! builds that layout is `sub_48DB70`'s widget, which is the interface engine and not read yet.
//! This module lays out a single line, which is what its one consumer needs.

use mll_core::text::encode_cp1251;

/// Glyphs in a `.mlf` table — the engine indexes it by CP1251 byte, so it is always 256.
pub const GLYPHS: usize = 256;

/// `sub_4B9E40` reads exactly this many bytes for the block, in one call.
pub const BLOCK_LEN: usize = 0x1C10;

/// The magic that follows the leading offset.
pub const MAGIC: &[u8] = b"MiST land Font\0";

/// One glyph: where it lives in the atlas and how far the pen moves over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Glyph {
    /// Atlas rectangle, from the `+8` table. In atlas pixels, origin top-left.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// `+4104`'s first int — the glyph is blitted at `pen + left`.
    pub left: i32,
    /// Its second.
    pub ink: i32,
    /// Its third.
    pub right: i32,
}

impl Glyph {
    /// How far the pen moves: `left + ink + right`, the sum `sub_4B9580` writes back through its
    /// out-parameter (`v36 + *(this + 12*ch + 4120) + *(this + 12*ch + 4116)`).
    #[must_use]
    pub fn advance(self) -> i32 {
        self.left + self.ink + self.right
    }
}

/// One loaded `.mlf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    /// `+4` of the block, and the amount `sub_4B9F50` adds to `y` per line.
    pub line_height: u32,
    pub glyphs: Vec<Glyph>,
    pub atlas_width: u32,
    pub atlas_height: u32,
    /// `atlas_width * atlas_height` bytes, row-major from the TOP — see the module doc.
    pub atlas: Vec<u8>,
}

/// Why a `.mlf` did not load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontError {
    pub file: String,
    pub reason: String,
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file, self.reason)
    }
}

impl std::error::Error for FontError {}

/// One glyph, placed: where to read from the atlas and where to put it on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedGlyph {
    pub glyph: Glyph,
    /// Screen position of the glyph's own rectangle — `pen + left`, per `sub_4B9580`.
    pub screen_x: i32,
    pub screen_y: i32,
}

impl Font {
    /// ≙ `sub_4B9E40` (`0x4B9E40`): read a whole `.mlf`.
    ///
    /// # Errors
    /// Short file, wrong magic, a block that does not say `7184`, or an atlas whose declared size
    /// does not match the bytes left in the file.
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Font, FontError> {
        let fail = |reason: String| FontError {
            file: file.to_owned(),
            reason,
        };
        let u32_at = |offset: usize| -> Option<u32> {
            bytes
                .get(offset..offset + 4)
                .map(|slice| u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
        };
        let i32_at = |offset: usize| -> Option<i32> { u32_at(offset).map(|value| value as i32) };

        let block =
            u32_at(0).ok_or_else(|| fail("shorter than its own header".to_owned()))? as usize;
        if bytes.get(4..4 + MAGIC.len()) != Some(MAGIC) {
            return Err(fail(
                "not a MiST land Font (the magic after the leading offset does not match)"
                    .to_owned(),
            ));
        }
        let block_len = u32_at(block)
            .ok_or_else(|| fail("no block where the header points".to_owned()))?
            as usize;
        if block_len != BLOCK_LEN {
            return Err(fail(format!(
                "block says {block_len} bytes, every shipped font says {BLOCK_LEN}"
            )));
        }
        if bytes.len() < block + block_len {
            return Err(fail("the block runs past the end of the file".to_owned()));
        }

        let line_height = u32_at(block + 4).expect("inside the checked block");
        let rects = block + 8;
        let metrics = rects + GLYPHS * 16;
        let mut glyphs = Vec::with_capacity(GLYPHS);
        for index in 0..GLYPHS {
            let rect = rects + index * 16;
            let metric = metrics + index * 12;
            glyphs.push(Glyph {
                x: i32_at(rect).expect("inside the block"),
                y: i32_at(rect + 4).expect("inside the block"),
                width: i32_at(rect + 8).expect("inside the block"),
                height: i32_at(rect + 12).expect("inside the block"),
                left: i32_at(metric).expect("inside the block"),
                ink: i32_at(metric + 4).expect("inside the block"),
                right: i32_at(metric + 8).expect("inside the block"),
            });
        }

        let atlas_width = u32_at(metrics + GLYPHS * 12).expect("inside the block");
        let atlas_height = u32_at(metrics + GLYPHS * 12 + 4).expect("inside the block");
        let atlas = &bytes[block + block_len..];
        let expected = atlas_width as usize * atlas_height as usize;
        if atlas.len() != expected {
            return Err(fail(format!(
                "atlas says {atlas_width}x{atlas_height} = {expected} bytes, the file has \
                 {} left after the block",
                atlas.len()
            )));
        }

        Ok(Font {
            line_height,
            glyphs,
            atlas_width,
            atlas_height,
            atlas: atlas.to_vec(),
        })
    }

    /// The glyph a character maps to. `None` for a codepoint CP1251 cannot hold — the engine's
    /// table is 256 entries indexed by BYTE, so there is nothing to fall back to.
    #[must_use]
    pub fn glyph(&self, c: char) -> Option<Glyph> {
        encode_cp1251(c).and_then(|byte| self.glyphs.get(byte as usize).copied())
    }

    /// How wide one line comes out — the pen's total travel, `sub_4B9580`'s advance summed.
    #[must_use]
    pub fn measure(&self, text: &str) -> i32 {
        text.chars()
            .filter_map(|c| self.glyph(c))
            .map(Glyph::advance)
            .sum()
    }

    /// Lay one line out at `(x, y)`, dropping characters CP1251 has no byte for and glyphs with
    /// nothing to draw. The pen advances over a dropped-because-blank glyph exactly as the
    /// original's does — `sub_4B9580` writes its out-parameter on every call, blit or no blit.
    pub fn layout_line(&self, text: &str, x: i32, y: i32) -> Vec<PlacedGlyph> {
        let mut pen = x;
        let mut placed = Vec::new();
        for c in text.chars() {
            let Some(glyph) = self.glyph(c) else {
                continue;
            };
            if glyph.width > 0 && glyph.height > 0 {
                placed.push(PlacedGlyph {
                    glyph,
                    screen_x: pen + glyph.left,
                    screen_y: y,
                });
            }
            pen += glyph.advance();
        }
        placed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal well-formed file, built the way the reader expects to find one.
    fn synthetic() -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&24u32.to_le_bytes());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&1u16.to_le_bytes());
        assert_eq!(bytes.len(), 21);
        bytes.resize(24, 0);
        bytes.extend_from_slice(&(BLOCK_LEN as u32).to_le_bytes());
        bytes.extend_from_slice(&7u32.to_le_bytes()); // line height
        for index in 0..GLYPHS {
            let x = (index as i32 % 16) * 4;
            let y = (index as i32 / 16) * 7;
            for value in [x, y, 3, 7] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        for _ in 0..GLYPHS {
            for value in [1i32, 2, 1] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&64u32.to_le_bytes());
        bytes.extend_from_slice(&112u32.to_le_bytes());
        assert_eq!(bytes.len(), 24 + BLOCK_LEN);
        bytes.resize(24 + BLOCK_LEN + 64 * 112, 0xAB);
        bytes
    }

    /// ≙ sub_4b9e40.
    #[test]
    fn the_reader_walks_the_block_exactly_as_the_original_does() {
        let font = Font::parse("synthetic.mlf", &synthetic()).expect("parse");
        assert_eq!(font.line_height, 7);
        assert_eq!((font.atlas_width, font.atlas_height), (64, 112));
        assert_eq!(font.atlas.len(), 64 * 112);
        assert_eq!(font.glyphs.len(), GLYPHS);
        assert_eq!(
            font.glyphs[17],
            Glyph {
                x: 4,
                y: 7,
                width: 3,
                height: 7,
                left: 1,
                ink: 2,
                right: 1
            }
        );
    }

    #[test]
    fn the_pen_moves_by_the_sum_of_the_three_metrics_not_by_the_rectangle() {
        let font = Font::parse("synthetic.mlf", &synthetic()).expect("parse");
        // 1 + 2 + 1 = 4, while the rectangle is 3 wide. `sub_4B9580` adds all three.
        assert_eq!(font.glyphs[65].advance(), 4);
        assert_eq!(font.measure("AAA"), 12);
        let placed = font.layout_line("AA", 100, 50);
        assert_eq!(placed.len(), 2);
        // Each glyph sits at pen + left, and the pen moved by the advance, not by the width.
        assert_eq!((placed[0].screen_x, placed[0].screen_y), (101, 50));
        assert_eq!((placed[1].screen_x, placed[1].screen_y), (105, 50));
    }

    #[test]
    fn a_cyrillic_character_indexes_the_table_by_its_cp1251_byte() {
        let font = Font::parse("synthetic.mlf", &synthetic()).expect("parse");
        // 'Д' is 0xC4 in CP1251, and the table is addressed by that byte -- not by U+0414.
        assert_eq!(font.glyph('Д'), Some(font.glyphs[0xC4]));
        // A codepoint CP1251 cannot hold has no glyph at all, and the pen does not move over it.
        assert_eq!(font.glyph('中'), None);
        assert_eq!(font.measure("中"), 0);
    }

    #[test]
    fn a_file_that_is_not_a_font_is_refused_by_name() {
        let mut bytes = synthetic();
        bytes[6] = b'X';
        let error = Font::parse("broken.mlf", &bytes).expect_err("must refuse");
        assert_eq!(error.file, "broken.mlf");
        assert!(error.reason.contains("MiST land Font"), "{error}");

        let mut short = synthetic();
        short.truncate(24 + BLOCK_LEN + 10);
        let error = Font::parse("short.mlf", &short).expect_err("must refuse");
        assert!(error.reason.contains("atlas says"), "{error}");
    }
}
