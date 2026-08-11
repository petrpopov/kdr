//! M8 diff-oracle: the widget engine's geometry and text layout against golden tables taken by
//! EXECUTING the original's own bytes (`tools/gen_gold_m8_text.py`, see
//! `crates/kdgame/oracle/EMULATOR-ORACLE.md`).
//!
//! Four tables:
//!
//! | table | original | what it holds |
//! |---|---|---|
//! | `interface_region_build.tsv` | `sub_4763E0`, `sub_48A8A0` + `sub_476360` | how a `region` cell becomes a point list and a box |
//! | `interface_polygon_hit.tsv` | `sub_466190` | even-odd ray crossing with SIGNED INTEGER division |
//! | `text_wrap_line.tsv` | `sub_4C0980` (+ `sub_4C0BA0`, `sub_4B9D80`, `sub_4B9DC0`) | one wrapped line |
//! | `text_paragraph.tsv` | `sub_4C0C50` | the whole paragraph |
//!
//! The font behind the two text tables is SYNTHETIC — metrics derived from the byte code by
//! [`synthetic_font`], which is the same rule `gen_gold_m8_text.py` writes into the emulator's
//! memory. That keeps the diff free of game data: `.mlf` parsing is already proven by
//! `tests/model_font.rs`, and what these tables prove is the ALGORITHM around it.

use kdgame::logic::interface::Region;
use kdgame::model::font::{Font, Glyph, GLYPHS};
use kdgame::model::text::{layout_paragraph, wrap_line, HAlign, Line, VAlign};
use std::path::PathBuf;

fn gold(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Rows of the table, comment and header dropped.
fn rows(name: &str) -> Vec<Vec<String>> {
    gold(name)
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

fn unescape(field: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut characters = field.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character as u8);
            continue;
        }
        match characters.next() {
            Some('n') => out.push(b'\n'),
            Some('t') => out.push(b'\t'),
            Some('\\') => out.push(b'\\'),
            Some(other) => out.push(other as u8),
            None => out.push(b'\\'),
        }
    }
    out
}

/// The generator's `glyph_metrics`, byte for byte.
fn synthetic_font() -> Font {
    Font {
        line_height: 13,
        glyphs: (0..GLYPHS)
            .map(|index| {
                let code = index as i32;
                Glyph {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                    left: code % 3,
                    ink: 2 + code % 7,
                    right: code % 2,
                }
            })
            .collect(),
        atlas_width: 0,
        atlas_height: 0,
        atlas: Vec::new(),
    }
}

fn words_of(line: &Line) -> String {
    line.words
        .iter()
        .map(|word| {
            String::from_utf8_lossy(word)
                .replace('\\', "\\\\")
                .replace('\t', "\\t")
                .replace('\n', "\\n")
        })
        .collect::<Vec<_>>()
        .join("|")
}

// -------------------------------------------------------------------------------------------
// geometry
// -------------------------------------------------------------------------------------------

#[test]
fn region_construction_matches_the_original_byte_for_byte() {
    let table = rows("interface_region_build.tsv");
    assert_eq!(table.len(), 8, "the generator writes eight shapes");
    for row in &table {
        let (shape, source) = (&row[0], &row[1]);
        let region = Region::parse(source).unwrap_or_else(|| panic!("{shape}: no region"));
        let points: Vec<String> = region
            .points()
            .iter()
            .map(|(x, y)| format!("{x},{y}"))
            .collect();
        assert_eq!(points.join(","), row[2], "{shape}: point list");
        let (left, top, right, bottom) = region.bounds();
        assert_eq!(
            (left, top, right, bottom),
            (
                row[3].parse().unwrap(),
                row[4].parse().unwrap(),
                row[5].parse().unwrap(),
                row[6].parse().unwrap()
            ),
            "{shape}: bounding box"
        );
        assert_eq!(
            region.points().len(),
            row[7].parse::<usize>().unwrap(),
            "{shape}: point count"
        );
    }
}

#[test]
fn a_two_point_region_really_becomes_four_points() {
    // Not a stylistic detail: `sub_466190` refuses a null point array outright, so a rectangle
    // that kept only its box would never be hit at all.
    let table = rows("interface_region_build.tsv");
    let rect = table.iter().find(|row| row[0] == "rect").expect("rect row");
    assert_eq!(rect[7], "4");
    assert_eq!(rect[2], "0,0,10,0,10,10,0,10");
}

#[test]
fn polygon_hit_testing_matches_the_original_at_every_probe() {
    let table = rows("interface_polygon_hit.tsv");
    assert!(
        table.len() > 600,
        "expected the full probe grid, got {}",
        table.len()
    );
    let mut inside_count = 0;
    for row in &table {
        let (shape, source) = (&row[0], &row[1]);
        let region = Region::parse(source).unwrap_or_else(|| panic!("{shape}: no region"));
        let x: i32 = row[2].parse().unwrap();
        let y: i32 = row[3].parse().unwrap();
        let expected = row[4] == "1";
        inside_count += usize::from(expected);
        assert_eq!(
            region.contains(x, y),
            expected,
            "{shape} at ({x}, {y}): the original says {expected}"
        );
    }
    // A grid that never lands inside anything would pass a broken port too.
    assert!(
        inside_count > 100,
        "the probe grid only found {inside_count} points inside"
    );
}

#[test]
fn the_probe_grid_covers_the_shapes_that_make_even_odd_differ_from_a_bounding_box() {
    let table = rows("interface_polygon_hit.tsv");
    for shape in [
        "gamescreen_metal",
        "journal_up",
        "concave_c",
        "bowtie",
        "triangle",
    ] {
        let probes: Vec<&Vec<String>> = table.iter().filter(|row| row[0] == shape).collect();
        assert!(!probes.is_empty(), "{shape}: no probes");
        assert!(
            probes.iter().any(|row| row[4] == "1"),
            "{shape}: no probe landed inside"
        );
        assert!(
            probes.iter().any(|row| row[4] == "0"),
            "{shape}: no probe landed outside"
        );
    }
    // The C's notch is the probe that separates a real polygon test from a bounding-box test:
    // it sits well inside the box and the original says it is outside.
    let notch = table
        .iter()
        .find(|row| row[0] == "concave_c" && row[2] == "20" && row[3] == "15")
        .expect("concave notch probe");
    assert_eq!(
        notch[4], "0",
        "a bounding-box test would call the notch inside"
    );
    // ...and the bow tie's waist is INSIDE, which is worth pinning down because a plausible
    // reading of even-odd says otherwise: with this vertex order the crossing point falls on the
    // filled side of both diagonals.
    let waist = table
        .iter()
        .find(|row| row[0] == "bowtie" && row[2] == "10" && row[3] == "10")
        .expect("bowtie waist probe");
    assert_eq!(waist[4], "1");
}

// -------------------------------------------------------------------------------------------
// text
// -------------------------------------------------------------------------------------------

#[test]
fn wrapping_one_line_matches_the_original_byte_for_byte() {
    let font = synthetic_font();
    let table = rows("text_wrap_line.tsv");
    assert!(
        table.len() > 150,
        "expected the full grid, got {}",
        table.len()
    );
    for row in &table {
        let text = unescape(&row[0]);
        let width: u32 = row[1].parse().unwrap();
        let tab: u32 = row[2].parse().unwrap();
        let label = format!("{:?} width={width} tab={tab}", row[0]);

        let (line, used) = wrap_line(&font, &text, width, tab);
        assert_eq!(used.to_string(), row[3], "{label}: bytes used");
        assert_eq!(words_of(&line), row[4], "{label}: words");
        assert_eq!(line.extra.to_string(), row[5], "{label}: extra");
        assert_eq!(line.x.to_string(), row[6], "{label}: x");
        assert_eq!(line.width.to_string(), row[7], "{label}: width");
        assert_eq!(
            u8::from(line.ends_with_newline).to_string(),
            row[8],
            "{label}: end-of-line flag"
        );
    }
}

#[test]
fn the_wrap_grid_exercises_the_branches_it_was_built_for() {
    let table = rows("text_wrap_line.tsv");
    assert!(
        table.iter().any(|row| row[8] == "1"),
        "no row ended at a newline"
    );
    assert!(
        table.iter().any(|row| row[5] != "0"),
        "no row got justification slack"
    );
    assert!(
        table.iter().any(|row| row[4].contains('|')),
        "no row fitted more than one word"
    );
    // The single-word overflow: the rollback runs `used` one short of the word, and it is the
    // caller's `+1` that makes the total come out right.
    let overflow = table
        .iter()
        .find(|row| row[0] == "aaaaaaaaaaaaaaaa bb" && row[1] == "1")
        .expect("the overflow row");
    assert_eq!(overflow[3], "15");
    assert_eq!(overflow[4], "aaaaaaaaaaaaaaaa");
}

#[test]
fn laying_out_a_paragraph_matches_the_original_byte_for_byte() {
    let font = synthetic_font();
    let table = rows("text_paragraph.tsv");
    assert!(
        table.len() > 150,
        "expected the full grid, got {}",
        table.len()
    );
    for row in &table {
        let text = unescape(&row[0]);
        let halign = HAlign::from_index(row[1].parse().unwrap());
        let valign = VAlign::from_index(row[2].parse().unwrap());
        let width: u32 = row[3].parse().unwrap();
        let height: u32 = row[4].parse().unwrap();
        let label = format!("{:?} h={halign:?} v={valign:?} {width}x{height}", row[0]);

        let paragraph = layout_paragraph(&font, &text, halign, valign, width, height, 0);
        assert_eq!(
            paragraph.total_height.to_string(),
            row[5],
            "{label}: total height"
        );
        assert_eq!(paragraph.y_offset.to_string(), row[6], "{label}: y offset");

        let index: i32 = row[7].parse().unwrap();
        if index < 0 {
            assert!(paragraph.lines.is_empty(), "{label}: expected no lines");
            continue;
        }
        let line = paragraph
            .lines
            .get(index as usize)
            .unwrap_or_else(|| panic!("{label}: line {index} missing"));
        assert_eq!(words_of(line), row[8], "{label} line {index}: words");
        assert_eq!(
            line.extra.to_string(),
            row[9],
            "{label} line {index}: extra"
        );
        assert_eq!(line.x.to_string(), row[10], "{label} line {index}: x");
        assert_eq!(
            line.width.to_string(),
            row[11],
            "{label} line {index}: width"
        );
        assert_eq!(
            u8::from(line.ends_with_newline).to_string(),
            row[12],
            "{label} line {index}: end-of-line flag"
        );
    }
}

#[test]
fn the_paragraph_grid_covers_every_alignment_and_both_overflow_directions() {
    let table = rows("text_paragraph.tsv");
    for halign in 0..4 {
        assert!(
            table.iter().any(|row| row[1] == halign.to_string()),
            "halign {halign} missing"
        );
    }
    for valign in 0..3 {
        assert!(
            table.iter().any(|row| row[2] == valign.to_string()),
            "valign {valign} missing"
        );
    }
    // A paragraph that fits (y_offset can move) and one that does not (it must stay at zero).
    assert!(
        table
            .iter()
            .any(|row| row[2] != "0" && row[6] != "0" && row[5] <= row[4]),
        "no paragraph that fits and was pushed down"
    );
    assert!(
        table.iter().any(|row| {
            let total: i64 = row[5].parse().unwrap();
            let height: i64 = row[4].parse().unwrap();
            total > height && row[6] == "0"
        }),
        "no paragraph that overflowed its box"
    );
}
