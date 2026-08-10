//! Headless corpus gate for `.mlf` bitmap fonts: every one of the nine shipped files, read by the
//! port's own [`Font::parse`] and checked against facts that can only come from the DATA.
//!
//! The interesting assertions here are the ones a synthetic fixture cannot make:
//!
//! * the atlas tail is EXACTLY `width * height` bytes — that is what proves one byte per pixel,
//!   since the file stores no length for it and the original just reads to EOF;
//! * the glyph rectangles tile the atlas in rows of the file's own line height;
//! * the atlas is stored the right way up, checked by looking at actual glyph pixels rather than
//!   by trusting the fill loop in `sub_4B9B00` (whose descending destination pointer made the
//!   first version of recon note `0x4B9E40` claim the opposite — see note `0x4B9B00`).

use kdgame::model::font::{Font, GLYPHS};
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn fonts() -> Option<Vec<(String, Font)>> {
    let dir = game_dir().join("Data_unpacked/kdr_pictures/fonts");
    if !dir.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", dir.display());
        return None;
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read fonts")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mlf"))
        })
        .collect();
    files.sort();
    Some(
        files
            .into_iter()
            .map(|path| {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
                    .to_owned();
                let bytes = std::fs::read(&path).expect("read font");
                let font = Font::parse(&name, &bytes).unwrap_or_else(|e| panic!("{e}"));
                (name, font)
            })
            .collect(),
    )
}

/// All nine load, and the atlas really is one byte per pixel with nothing else in the tail.
#[test]
fn every_shipped_font_reads_and_its_atlas_is_exactly_one_byte_per_pixel() {
    let Some(fonts) = fonts() else { return };
    let names: Vec<&str> = fonts.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "biggest.mlf",
            "mila_b.mlf",
            "mila_s.mlf",
            "msg_b.mlf",
            "msg_s.mlf",
            "oskar.mlf",
            "smallest.mlf",
            "smallest_s.mlf",
            "tip.mlf",
        ],
        "the shipped set -- `debug.mlff` is a different class (FastFont) and not read here"
    );
    for (name, font) in &fonts {
        assert_eq!(
            font.atlas.len(),
            font.atlas_width as usize * font.atlas_height as usize,
            "{name}: the tail is not exactly one byte per pixel"
        );
        assert_eq!(font.glyphs.len(), GLYPHS, "{name}");
        assert!(font.line_height > 0, "{name}");
    }
    // Line heights as shipped -- a reader that drifted onto the wrong dword would move all of
    // these at once, which no structural assertion above would catch.
    let heights: Vec<u32> = fonts.iter().map(|(_, font)| font.line_height).collect();
    assert_eq!(heights, [41, 13, 12, 18, 15, 13, 14, 11, 15]);
}

/// The rectangles tile the atlas: 16 rows, stepping by the file's own line height, and every
/// glyph inside the bitmap.
#[test]
fn the_glyph_rectangles_tile_the_atlas_in_rows_of_the_line_height() {
    let Some(fonts) = fonts() else { return };
    for (name, font) in &fonts {
        let mut rows: Vec<i32> = font.glyphs.iter().map(|glyph| glyph.y).collect();
        rows.sort_unstable();
        rows.dedup();
        assert_eq!(rows.len(), 16, "{name}: 256 glyphs in 16 rows");
        for pair in rows.windows(2) {
            assert_eq!(
                pair[1] - pair[0],
                font.line_height as i32,
                "{name}: rows step by the line height"
            );
        }
        for (index, glyph) in font.glyphs.iter().enumerate() {
            assert!(
                glyph.x >= 0
                    && glyph.y >= 0
                    && glyph.x + glyph.width <= font.atlas_width as i32
                    && glyph.y + glyph.height <= font.atlas_height as i32,
                "{name}: glyph {index} {glyph:?} leaves the atlas"
            );
        }
    }
}

/// The pen advance equals the rectangle width on the overwhelming majority of glyphs, and where
/// it does not, that is AUTHORED spacing: `sub_4B9580` adds all three metrics unconditionally.
///
/// Pinned by count so that a reader which silently started using the rectangle width instead
/// (a tempting simplification, since it agrees 98% of the time) fails here.
#[test]
fn the_advance_is_the_metric_sum_and_differs_from_the_rectangle_on_46_shipped_glyphs() {
    let Some(fonts) = fonts() else { return };
    let mut differing = 0usize;
    let mut total = 0usize;
    for (_, font) in &fonts {
        for glyph in &font.glyphs {
            total += 1;
            if glyph.advance() != glyph.width {
                differing += 1;
            }
        }
    }
    assert_eq!(total, 9 * GLYPHS);
    assert_eq!(differing, 46, "authored spacing, corpus-wide");
}

/// ⭐ The orientation, proved by pixels rather than by the fill loop.
///
/// `L` is the cleanest test character in a bitmap font: a vertical stem with a foot at the
/// baseline. Read the right way up, its last inked row is much wider than its first; read upside
/// down, the reverse. Checked on every shipped font.
#[test]
fn the_atlas_is_stored_the_right_way_up() {
    let Some(fonts) = fonts() else { return };
    for (name, font) in &fonts {
        let glyph = font.glyph('L').expect("every font has an L");
        let ink_in_row = |row: i32| -> usize {
            let start = (glyph.y + row) as usize * font.atlas_width as usize + glyph.x as usize;
            font.atlas[start..start + glyph.width as usize]
                .iter()
                .filter(|&&byte| byte != 0)
                .count()
        };
        let inked: Vec<i32> = (0..glyph.height)
            .filter(|&row| ink_in_row(row) > 0)
            .collect();
        assert!(inked.len() >= 3, "{name}: `L` has no pixels at all");
        let (first, last) = (inked[0], inked[inked.len() - 1]);
        assert!(
            ink_in_row(last) > ink_in_row(first),
            "{name}: `L` is upside down -- foot {} px on row {last}, top {} px on row {first}",
            ink_in_row(last),
            ink_in_row(first)
        );
    }
}

/// A space draws nothing but still moves the pen, and a laid-out line lands where the pen says.
#[test]
fn a_shipped_font_lays_a_line_out_on_its_own_metrics() {
    let Some(fonts) = fonts() else { return };
    let (_, font) = fonts
        .iter()
        .find(|(name, _)| name == "smallest.mlf")
        .expect("smallest.mlf ships");

    let space = font.glyph(' ').expect("a space glyph");
    let start = space.y as usize * font.atlas_width as usize + space.x as usize;
    assert!(
        font.atlas[start..start + space.width as usize]
            .iter()
            .all(|&byte| byte == 0),
        "the space glyph's first row must be blank"
    );
    assert!(space.advance() > 0, "...and it must still move the pen");

    let placed = font.layout_line("AB", 10, 20);
    assert_eq!(placed.len(), 2);
    let a = font.glyph('A').expect("A");
    assert_eq!(placed[0].screen_x, 10 + a.left);
    assert_eq!(placed[1].screen_x, 10 + a.advance() + placed[1].glyph.left);
    assert_eq!(font.measure("AB"), a.advance() + placed[1].glyph.advance());
    // Measuring is the pen, not the ink: a trailing space counts.
    assert_eq!(font.measure("A "), a.advance() + space.advance());
}
