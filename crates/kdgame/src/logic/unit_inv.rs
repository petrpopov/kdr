//! `Scripts/pol/unit_inv.txt` — the movement/turn/accuracy/grenade constant sheet `sub_531020`
//! reads with its own hardcoded `if (name == "...") ... else if (...) ...` name chain, one row at
//! a time. **Not** one of the 18 `Scripts/Logic/*.txt` tables [`super::tables::LOGIC_TABLES`]
//! enumerates — a different directory (`Scripts/pol/`, not `Scripts/Logic/`), a different shape
//! (three columns, NO header row at all: `name<TAB>value<TAB>comment`), and its own bespoke
//! loader in the original — so it gets its own reader here rather than being bent into
//! [`super::table::Table`], whose whole contract (named columns, a header row) this file simply
//! does not have.
//!
//! # Scope: 11 of the shipped 39 rows
//!
//! The file carries 39 non-blank rows (measured directly against the shipped file; see
//! `tests/logic_movepoints.rs`'s own corpus gate) covering FOUR unrelated subsystems: movement
//! (this module's own 11 keys, M5.5a's whole scope), ranged accuracy (`accuracy_*`), grenade
//! throwing (`grenade_*`), and a handful of character-creation stat caps
//! (`dexterity_max`/`strength+*_max`) nothing in this crate reads yet. [`UnitInv`] only types the
//! 11 keys [`super::movepoints`] needs; every other row is still READ (so a malformed LINE
//! anywhere in the file fails the whole load loudly, not just the rows this module happens to
//! want) but not kept.
//!
//! # Unknown key handling: diagnostic, not silent, and not an error
//!
//! The original's own loader is a chain of `if (name == "dexterity_max") ... else if (name ==
//! "strength+dexterity_max") ...` — a row whose name matches NONE of its branches is simply never
//! written anywhere, with no log line, no error, nothing observable at all. This reader keeps that
//! same "does not fail the load" behaviour for a row [`UnitInv`] does not (yet) need — an
//! `accuracy_*`/`grenade_*`/`*_max` row is scope this module has not grown into, not a fault — but
//! does NOT throw it away as silently as the original does: every unrecognized name is collected
//! into [`UnitInvLoad::unrecognized`] instead, matching this crate's general "diagnose, don't drop"
//! convention ([`super::inventory::Instantiated::unresolved`],
//! [`super::spawn_runtime::SpawnProblem`]) — so a session that extends [`UnitInv`] with a 12th
//! field can grep this crate's own test output for "was this key already being silently read and
//! ignored" instead of re-deriving the file's full key list by hand.
//!
//! A row this module DOES need that is simply ABSENT from the file is a different, harder failure.
//! The original's own loader initializes each of its class fields to a hardcoded default BEFORE
//! reading the file (a default this port has not recovered — there is no value for, say,
//! `hex_cost_factor2` this crate could invent that would not silently misrepresent the shipped
//! balance), so a missing REQUIRED row is [`UnitInvError::MissingKey`], a hard error, rather than a
//! fabricated `0.0`/`None`.
//!
//! # `turn_angle_for_1mp` is kept in the file's own unit; halving is `movepoints`'s job
//!
//! The raw file value (`90.0`) is kept verbatim in [`UnitInv::turn_angle_for_1mp`] — turning it
//! into a per-MP RADIAN threshold ([`UnitInv::turn_threshold_radians`]) belongs to this struct
//! (the constant the disassembly actually stores, `π/360`, is a property of THIS file's own
//! column, not of the turn-cost formula that consumes it), but [`super::movepoints::turn_cost`]'s
//! own doc carries the disassembly evidence and the corpus/mutation tests that pin the halving.

use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use crate::shell::Assets;

/// Logical path of the shipped file this module reads — `Scripts/pol/`, NOT `Scripts/Logic/` (see
/// the module doc).
pub const UNIT_INV_LOGICAL_PATH: &str = "Scripts/pol/unit_inv.txt";

/// The 11 `Scripts/pol/unit_inv.txt` rows [`super::movepoints`] needs — see the module doc for why
/// this is 11 of the shipped 39, and for the unknown/missing-key rules. Every field name matches
/// the shipped `name` column verbatim (`hex_cost_factor1`, not a Rust-cased rename), so a reader
/// cross-checking this struct against the file does not have to translate names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitInv {
    pub hex_cost_factor1: f32,
    pub hex_cost_factor2: f32,
    pub hex_cost_factor3: f32,
    pub hex_cost_run_factor: f32,
    pub hex_cost_crouch_factor: f32,
    /// Raw file value, in the file's own unit — NOT yet the per-MP radian threshold
    /// [`super::movepoints::turn_cost`] actually consumes. See [`Self::turn_threshold_radians`].
    pub turn_angle_for_1mp: f32,
    pub mps_for_pose_change: i32,
    pub max_weight_factor: f32,
    pub mps_for_turn_strength_factor: f32,
    pub mps_for_turn_weight_factor: f32,
    pub movepoints_for_use: i32,
}

impl UnitInv {
    /// `turn_angle_for_1mp * (π/360)` — the constant the disassembly actually stores (`0x3C0EFA35`,
    /// confirmed to occur exactly once in the binary; `π/180` occurs zero times), which HALVES the
    /// file's own angle: at the shipped `90.0` this returns `π/4` (45°), not `π/2` (90°). See
    /// [`super::movepoints::turn_cost`]'s own doc for the formula this feeds and the tests that pin
    /// the halving against the `π/180` mix-up.
    #[must_use]
    pub fn turn_threshold_radians(&self) -> f32 {
        self.turn_angle_for_1mp * (std::f32::consts::PI / 360.0)
    }
}

/// What [`load`] returns: the 11 typed fields, plus every row name this reader saw but does not
/// currently type — see the module doc's "unknown key handling" section for why this is a
/// diagnostic, not silently dropped and not an error.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitInvLoad {
    pub inv: UnitInv,
    /// Row names outside [`UnitInv`]'s own 11 fields, in file order. Non-empty on the real shipped
    /// file today (28 rows: `accuracy_*`, `grenade_*`, the `*_max` stat caps — see
    /// `tests/logic_movepoints.rs`'s own corpus gate for the exact count) — an EMPTY list here
    /// would mean the file shrank to exactly this module's own scope, not that something broke.
    pub unrecognized: Vec<String>,
}

/// Why [`load`] could not produce a [`UnitInvLoad`].
#[derive(Debug, Clone, PartialEq)]
pub enum UnitInvError {
    Read {
        path: PathBuf,
        error: String,
    },
    /// A non-blank line did not split into at least `name<TAB>value`.
    MalformedLine {
        line: usize,
        text: String,
    },
    /// One of [`UnitInv`]'s 11 required keys never appeared in the file at all — see the module
    /// doc for why this is a hard error rather than a fabricated default.
    MissingKey {
        key: &'static str,
    },
    NotANumber {
        key: &'static str,
        value: String,
    },
}

impl fmt::Display for UnitInvError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitInvError::Read { path, error } => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            UnitInvError::MalformedLine { line, text } => {
                write!(
                    formatter,
                    "unit_inv.txt line {line}: malformed row {text:?}"
                )
            }
            UnitInvError::MissingKey { key } => {
                write!(formatter, "unit_inv.txt: missing required key {key:?}")
            }
            UnitInvError::NotANumber { key, value } => {
                write!(
                    formatter,
                    "unit_inv.txt: key {key:?} is not a number: {value:?}"
                )
            }
        }
    }
}

impl Error for UnitInvError {}

/// Read and parse [`UNIT_INV_LOGICAL_PATH`] through the asset overlays, exactly the way
/// [`super::tables::load_logic_table`] does for `Scripts/Logic/` — same overlay resolution, own
/// file shape.
pub fn load(assets: &Assets) -> Result<UnitInvLoad, UnitInvError> {
    let path = assets.asset(UNIT_INV_LOGICAL_PATH);
    let bytes = std::fs::read(&path).map_err(|error| UnitInvError::Read {
        path: path.clone(),
        error: error.to_string(),
    })?;
    build(&parse_rows(&bytes)?)
}

/// Splits the decoded file into `(name, value)` pairs, in file order, skipping blank lines (the
/// file's own trailing blank line included) — the comment column is read (so a malformed line
/// missing even a value column is still caught) but never kept, since nothing in this module needs
/// it.
fn parse_rows(bytes: &[u8]) -> Result<Vec<(String, String)>, UnitInvError> {
    let text = decode_cp1251(bytes);
    let mut rows = Vec::new();
    // The file is CRLF throughout (measured), but a bare LF is tolerated the same way
    // `logic::table` tolerates one for a hand-edited (unix-saved) file.
    for (offset, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        // `splitn` on a non-empty string always yields at least one item.
        let name = fields.next().expect("non-empty line yields a first field");
        let Some(value) = fields.next() else {
            return Err(UnitInvError::MalformedLine {
                line: offset + 1,
                text: line.to_owned(),
            });
        };
        rows.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    Ok(rows)
}

/// Types [`parse_rows`]'s output into a [`UnitInvLoad`] — split out from [`load`] so a unit test
/// can exercise the field-matching/error rules without touching disk.
fn build(rows: &[(String, String)]) -> Result<UnitInvLoad, UnitInvError> {
    let mut hex_cost_factor1 = None;
    let mut hex_cost_factor2 = None;
    let mut hex_cost_factor3 = None;
    let mut hex_cost_run_factor = None;
    let mut hex_cost_crouch_factor = None;
    let mut turn_angle_for_1mp = None;
    let mut mps_for_pose_change = None;
    let mut max_weight_factor = None;
    let mut mps_for_turn_strength_factor = None;
    let mut mps_for_turn_weight_factor = None;
    let mut movepoints_for_use = None;
    let mut unrecognized = Vec::new();

    for (name, value) in rows {
        // `number`/`integer` take a `&'static str` key for the error message, so every arm names
        // its own literal rather than reusing the borrowed `name` (which only lives as long as
        // `rows`) -- this doubles as the exhaustive "one literal per known key" list the match
        // itself already needs.
        match name.as_str() {
            "hex_cost_factor1" => hex_cost_factor1 = Some(number("hex_cost_factor1", value)?),
            "hex_cost_factor2" => hex_cost_factor2 = Some(number("hex_cost_factor2", value)?),
            "hex_cost_factor3" => hex_cost_factor3 = Some(number("hex_cost_factor3", value)?),
            "hex_cost_run_factor" => {
                hex_cost_run_factor = Some(number("hex_cost_run_factor", value)?);
            }
            "hex_cost_crouch_factor" => {
                hex_cost_crouch_factor = Some(number("hex_cost_crouch_factor", value)?);
            }
            "turn_angle_for_1mp" => turn_angle_for_1mp = Some(number("turn_angle_for_1mp", value)?),
            "mps_for_pose_change" => {
                mps_for_pose_change = Some(integer("mps_for_pose_change", value)?);
            }
            "max_weight_factor" => max_weight_factor = Some(number("max_weight_factor", value)?),
            "mps_for_turn_strength_factor" => {
                mps_for_turn_strength_factor = Some(number("mps_for_turn_strength_factor", value)?);
            }
            "mps_for_turn_weight_factor" => {
                mps_for_turn_weight_factor = Some(number("mps_for_turn_weight_factor", value)?);
            }
            "movepoints_for_use" => {
                movepoints_for_use = Some(integer("movepoints_for_use", value)?)
            }
            _ => unrecognized.push(name.clone()),
        }
    }

    let inv = UnitInv {
        hex_cost_factor1: require(hex_cost_factor1, "hex_cost_factor1")?,
        hex_cost_factor2: require(hex_cost_factor2, "hex_cost_factor2")?,
        hex_cost_factor3: require(hex_cost_factor3, "hex_cost_factor3")?,
        hex_cost_run_factor: require(hex_cost_run_factor, "hex_cost_run_factor")?,
        hex_cost_crouch_factor: require(hex_cost_crouch_factor, "hex_cost_crouch_factor")?,
        turn_angle_for_1mp: require(turn_angle_for_1mp, "turn_angle_for_1mp")?,
        mps_for_pose_change: require(mps_for_pose_change, "mps_for_pose_change")?,
        max_weight_factor: require(max_weight_factor, "max_weight_factor")?,
        mps_for_turn_strength_factor: require(
            mps_for_turn_strength_factor,
            "mps_for_turn_strength_factor",
        )?,
        mps_for_turn_weight_factor: require(
            mps_for_turn_weight_factor,
            "mps_for_turn_weight_factor",
        )?,
        movepoints_for_use: require(movepoints_for_use, "movepoints_for_use")?,
    };
    Ok(UnitInvLoad { inv, unrecognized })
}

fn require<T>(value: Option<T>, key: &'static str) -> Result<T, UnitInvError> {
    value.ok_or(UnitInvError::MissingKey { key })
}

fn number(key: &'static str, value: &str) -> Result<f32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

fn integer(key: &'static str, value: &str) -> Result<i32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped 11 movement rows, in file order, with a handful of the other-subsystem rows
    /// mixed in around them (matching the real file's own interleaving) plus the file's own
    /// trailing blank line — a synthetic fixture rather than the real file, so this test does not
    /// need disk access.
    const FIXTURE: &str = "\
dexterity_max\t100\tcomment\r\n\
turn_angle_for_1mp\t90.0\tcomment\r\n\
mps_for_pose_change\t7\tcomment\r\n\
hex_cost_factor1\t10.0\r\n\
hex_cost_factor2\t1.2\tcomment\r\n\
hex_cost_factor3\t100.0\r\n\
hex_cost_run_factor\t1.31\tcomment\r\n\
hex_cost_crouch_factor\t2.0\tcomment\r\n\
max_weight_factor\t2.5\tcomment\r\n\
mps_for_turn_strength_factor\t1.5\tcomment\r\n\
mps_for_turn_weight_factor\t1.1\r\n\
accuracy_distance_factor\t1.0\tcomment\r\n\
movepoints_for_use\t3\r\n\
\r\n";

    fn fixture_load() -> UnitInvLoad {
        build(&parse_rows(FIXTURE.as_bytes()).expect("parse")).expect("build")
    }

    #[test]
    fn all_eleven_known_keys_read_the_documented_values() {
        let load = fixture_load();
        assert_eq!(load.inv.hex_cost_factor1, 10.0);
        assert_eq!(load.inv.hex_cost_factor2, 1.2);
        assert_eq!(load.inv.hex_cost_factor3, 100.0);
        assert_eq!(load.inv.hex_cost_run_factor, 1.31);
        assert_eq!(load.inv.hex_cost_crouch_factor, 2.0);
        assert_eq!(load.inv.turn_angle_for_1mp, 90.0);
        assert_eq!(load.inv.mps_for_pose_change, 7);
        assert_eq!(load.inv.max_weight_factor, 2.5);
        assert_eq!(load.inv.mps_for_turn_strength_factor, 1.5);
        assert_eq!(load.inv.mps_for_turn_weight_factor, 1.1);
        assert_eq!(load.inv.movepoints_for_use, 3);
    }

    #[test]
    fn turn_threshold_radians_halves_ninety_degrees_to_pi_over_four() {
        let load = fixture_load();
        let threshold = load.inv.turn_threshold_radians();
        assert!(
            (threshold - std::f32::consts::FRAC_PI_4).abs() < 1e-6,
            "90.0 * (pi/360) must be pi/4 (45 degrees), got {threshold}"
        );
        // The mix-up this exists to catch: pi/180 would give pi/2 (90 degrees) instead.
        assert!(
            (threshold - std::f32::consts::FRAC_PI_2).abs() > 1e-3,
            "threshold must NOT equal pi/180's result (pi/2)"
        );
    }

    #[test]
    fn a_row_outside_the_known_eleven_is_diagnosed_not_dropped_silently() {
        let load = fixture_load();
        assert_eq!(
            load.unrecognized,
            ["dexterity_max", "accuracy_distance_factor"]
        );
    }

    #[test]
    fn a_missing_required_key_is_a_hard_error() {
        let rows = parse_rows(b"hex_cost_factor1\t10.0\r\n").expect("parse");
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MissingKey {
                key: "hex_cost_factor2"
            }
        );
    }

    #[test]
    fn a_line_with_no_value_column_is_malformed() {
        let error = parse_rows(b"hex_cost_factor1\r\n").unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MalformedLine {
                line: 1,
                text: "hex_cost_factor1".to_owned()
            }
        );
    }

    #[test]
    fn a_non_numeric_value_is_reported_by_key_and_value() {
        let rows = vec![("hex_cost_factor1".to_owned(), "not_a_number".to_owned())];
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::NotANumber {
                key: "hex_cost_factor1",
                value: "not_a_number".to_owned()
            }
        );
    }

    #[test]
    fn blank_lines_including_a_trailing_one_are_not_rows() {
        let rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        // 13 data rows in the fixture above; the trailing blank line contributes nothing.
        assert_eq!(rows.len(), 13);
    }
}
