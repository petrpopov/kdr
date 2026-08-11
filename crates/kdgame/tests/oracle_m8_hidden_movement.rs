//! Diff-oracle for M8 block 9 — the hidden-movement curtain against the ORIGINAL'S OWN BYTES.
//!
//! The tables in `crates/kdgame/oracle/gold/` were taken by executing `kdgame.exe` in an x86-32
//! emulator on the mac (`tools/gen_gold_m8_hidden_movement.py`, `oracle/EMULATOR-ORACLE.md`), not
//! by reading the disassembly and writing down what it seemed to say. That distinction is the
//! whole point: every other test in this milestone confirms the port against OUR READING, and a
//! misread instruction would pass all of them.
//!
//! Two functions are covered, both named as golden-table candidates by the recon report
//! (`docs/audit/m8/recon-hidden-movement-screen.md` §4):
//!
//! * `sub_475000` — the progress bar's width. Single-precision throughout, multiply before the
//!   `x1` is added, one truncation toward zero at the end.
//! * `sub_474D10` — which backdrop the side's half of the set produces.

use std::path::{Path, PathBuf};

fn gold(name: &str) -> Option<Vec<Vec<String>>> {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    let text = std::fs::read_to_string(&path).ok()?;
    let mut lines = text.lines();
    lines.next()?; // the header
    Some(
        lines
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.split('\t').map(str::to_owned).collect())
            .collect(),
    )
}

/// A curtain whose wrapper is exactly `x1 .. x1 + full_width` — the geometry the table's two
/// leading columns name.
fn curtain(
    full_width: i32,
    x1: i32,
) -> kdgame::logic::hidden_movement_screen::HiddenMovementScreen {
    use kdgame::logic::hidden_movement_screen::HiddenMovementScreen;
    use kdgame::logic::interface::Screen;
    let sheet = format!(
        "name\ttype\tregion\tstatic_states\tstatic_image0\r\n\
\t\t0,0,640,480\t\t\r\n\
background\tstatic\t0,0,640,480\t1\tb.tga\r\n\
progress\tstatic\t{x1},437,{},452\t1\tbar.tga\r\n",
        x1 + full_width
    );
    let screen = HiddenMovementScreen::new(
        Screen::parse("HiddenMovementScreen.txt", sheet.as_bytes()).expect("parses"),
    );
    assert_eq!(screen.full_width(), full_width);
    screen
}

/// ⭐ `sub_475000` bit for bit, on 70 points taken by executing `0x475050..0x47506D`.
///
/// The fraction is carried as a `f32` BIT PATTERN and not as a decimal, because four of the rows
/// exist purely to tell single precision from double: on `0x3E9F5D3E` with the shipped wrapper the
/// original answers 313 and the same arithmetic in `f64` answers 312. Those four were found by
/// search (`tools/gen_gold_m8_hidden_movement.py`, `DISCRIMINATING`) — without them the table
/// would happily accept a port that promoted to `f64`, which is exactly the class of mistake a
/// golden table is for.
#[test]
fn the_progress_bar_matches_the_originals_own_arithmetic() {
    let Some(rows) = gold("hm_progress_width.tsv") else {
        panic!("oracle/gold/hm_progress_width.tsv is missing");
    };
    assert_eq!(rows.len(), 70);
    // The four discriminating rows really are in the table; losing them would leave this test
    // green against a `f64` port.
    for bits in ["0x3E9F5D3E", "0x3EA3E29D", "0x3F051EB8", "0x3F7FFFFF"] {
        assert!(
            rows.iter().any(|row| row[2] == bits),
            "{bits} is missing -- regenerate the table"
        );
    }
    let mut widths = std::collections::BTreeSet::new();
    for row in &rows {
        let full_width: i32 = row[0].parse().expect("full_width");
        let x1: i32 = row[1].parse().expect("x1");
        let bits = u32::from_str_radix(row[2].trim_start_matches("0x"), 16).expect("bits");
        let expected: i32 = row[3].parse().expect("x2");
        let fraction = f32::from_bits(bits);

        let mut screen = curtain(full_width, x1);
        screen.set_progress(fraction);
        let (left, _, right, _) = screen.bar_clip();
        assert_eq!(left, x1, "the LEFT edge never moves");
        assert_eq!(
            right, expected,
            "full_width={full_width} x1={x1} f={fraction} ({})",
            row[2]
        );
        widths.insert(full_width);
    }
    // The grid really covered the shipped wrapper and the degenerate one, or the table above
    // proves the formula only where it is easy.
    assert!(widths.contains(&453), "the shipped 625 - 172");
    assert!(widths.contains(&0), "a zero-width wrapper");
}

/// ⭐ `sub_474D10` on 80 points taken by executing `0x474D10` up to the `call sub_4BC060` in each
/// branch and reading the index off the stack.
#[test]
fn the_backdrop_index_matches_the_originals_own_arithmetic() {
    use kdgame::logic::hidden_movement_screen::backdrop_index;

    let Some(rows) = gold("hm_backdrop_index.tsv") else {
        panic!("oracle/gold/hm_backdrop_index.tsv is missing");
    };
    assert_eq!(rows.len(), 80);
    let mut halves = std::collections::BTreeSet::new();
    let mut upper_seen = 0usize;
    for row in &rows {
        let half: usize = row[0].parse().expect("half");
        let draw: u32 = row[1].parse().expect("draw");
        let upper = row[2] == "1";
        let expected: usize = row[3].parse().expect("index");
        assert_eq!(
            backdrop_index(half, draw, upper),
            Some(expected),
            "half={half} draw={draw} upper={upper}"
        );
        halves.insert(half);
        upper_seen += usize::from(upper);
    }
    // The grid covers the shipped `half`, both branches, and draws on both sides of `half` --
    // without which the `%` and the `+ half` would both be untested.
    assert!(halves.contains(&6), "the shipped half");
    assert_eq!(upper_seen, rows.len() / 2, "both branches, evenly");
    assert!(rows
        .iter()
        .any(|row| row[1].parse::<u32>().expect("draw") > 6));

    // ...and the two halves the table describes really are disjoint, which is the property the
    // whole `+ half` exists for.
    for half in 1..=8usize {
        for draw in 0..64u32 {
            let lower = backdrop_index(half, draw, false).expect("lower");
            let upper = backdrop_index(half, draw, true).expect("upper");
            assert!(lower < half);
            assert!((half..2 * half).contains(&upper));
        }
    }
    // A backdrop with no pictures divides by zero in the original; the port refuses instead.
    assert_eq!(backdrop_index(0, 3, true), None);
}
