//! M7.6: panic -- `Scripts/Logic/panic.txt`, and the one roll that picks a body's mental state.
//!
//! # The table
//!
//! Seven rows, five columns: a `morale` THRESHOLD followed by four percentages in the fixed order
//! `normal`, `shock`, `panic`, `berserk`. `sub_57EC90` turns each row into a 20-byte record --
//! `int threshold` plus four floats of a CUMULATIVE distribution over `[0, 1]` (`* 0.01f`,
//! constant `0x3C23D70A` read byte for byte). A row whose percentages sum past `1.0 + 1 ulp`
//! (`0x3F800001`) drops the game with `CasusImprovisus`; all seven shipped rows come to exactly
//! 100.
//!
//! # Choosing a state (`sub_5834E0`, slot 3 of `StrategyDetail::UsualPanicSelector`)
//!
//! In this order, and the first three branches never touch the generator:
//!
//! 1. a set flag on the body (`+36`) forces `shock` outright;
//! 2. `sub_516670(body) == 8`, or bit `0x20000`, forces `normal` outright;
//! 3. a non-zero endurance counter is DECREMENTED and the previously chosen state is reused;
//! 4. otherwise the body's own `morale` is read and `sub_57FEE0` rolls.
//!
//! `sub_57FEE0` picks the first row whose threshold is `<= morale` (the thresholds descend `60..0`)
//! and then draws ONCE, returning the index of the first cumulative bound that is `>= roll`.
//!
//! # Panic is sticky, the other three are not
//!
//! `sub_583590` applies the result: it stores the state, and **sets the endurance counter to `4`
//! only for `panic`** -- for `normal`, `shock` and `berserk` the counter is cleared, so those are
//! re-rolled at every evaluation. That asymmetry is disassembler-grade and was not known before.
//!
//! # What each state does to the body
//!
//! Recovered from the four `*Behaviour` vtables; `BerserkBehaviour` inherits everything from
//! `UsualPanicBehaviour` except its final action slot.
//!
//! * `shock` -- freeze, roughly one second of game clock (`sub_5B8B80` compares elapsed against
//!   `1.0` and keeps reporting "still busy" until it passes).
//! * `panic` -- flee: with ammunition, build a candidate list and queue a move activity; with less
//!   than one round, drop the intent and do nothing at all (`sub_5B8C20`).
//! * `berserk` -- attack: pick the best assault weapon, switch to it if needed, check ammunition,
//!   act (`sub_5B8A40`).
//! * `normal` -- no behaviour object exists for it at all.
//!
//! Not reproduced, and not guessed: how a panicking body leaves the player's control.
//! `PanicPlayerDetails::PanicPlayerImp` is a single global singleton (`sub_5AD200`), which fits the
//! seven-slot turn ring, but no code assigning a body to it was found. Until it is, this module
//! decides a STATE and nothing more.

use std::fmt;

use super::rng::Lehmer;
use super::table::{Table, TableError};

/// What can go wrong reading `panic.txt`.
///
/// The overflow arm exists because the original has a failure of its own here -- a row whose
/// percentages do not add up drops the game with `CasusImprovisus` -- and none of
/// [`TableError`]'s own kinds says that. Reporting it as "not a number" would misname a real,
/// recovered failure mode.
#[derive(Debug, Clone, PartialEq)]
pub enum PanicError {
    /// The table itself would not read.
    Table(TableError),
    /// A row's four percentages summed past [`CUMULATIVE_CEILING`].
    CumulativeOverflow { record: usize, total: f32 },
}

impl fmt::Display for PanicError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PanicError::Table(error) => write!(formatter, "{error}"),
            PanicError::CumulativeOverflow { record, total } => write!(
                formatter,
                "panic.txt record {record}: the four percentages total {total}, past 1.0"
            ),
        }
    }
}

impl std::error::Error for PanicError {}

impl From<TableError> for PanicError {
    fn from(error: TableError) -> Self {
        PanicError::Table(error)
    }
}

/// The four states, in the order the table's own columns run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicState {
    Normal,
    Shock,
    Panic,
    Berserk,
}

/// How many evaluations a chosen `Panic` survives before it is rolled again.
pub const PANIC_ENDURANCE: u32 = 4;

/// The largest cumulative total a row may reach: `1.0` plus one ulp, the original's own tolerance.
pub const CUMULATIVE_CEILING: f32 = f32::from_bits(0x3F80_0001);

/// Is this cumulative total past what the original tolerates?
///
/// Split out of [`PanicTable::parse`] so the single-ulp tolerance can be tested at exactly the
/// values that surround it -- percentages read from text cannot be made to land there.
#[must_use]
pub fn overshoots(total: f32) -> bool {
    total > CUMULATIVE_CEILING
}

/// One row: a morale threshold and the cumulative bounds it selects between.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanicRow {
    pub morale_threshold: i32,
    /// Cumulative, ascending, ending at `1.0` on every shipped row.
    pub bounds: [f32; 4],
}

impl PanicRow {
    /// Which state a given roll selects. Split out so every bound can be tested at an exact value.
    #[must_use]
    pub fn state_of_roll(&self, roll: f32) -> PanicState {
        for (i, &bound) in self.bounds.iter().enumerate() {
            if bound >= roll {
                return match i {
                    0 => PanicState::Normal,
                    1 => PanicState::Shock,
                    2 => PanicState::Panic,
                    _ => PanicState::Berserk,
                };
            }
        }
        PanicState::Berserk
    }
}

/// The parsed table.
#[derive(Debug, Clone, Default)]
pub struct PanicTable {
    rows: Vec<PanicRow>,
}

impl PanicTable {
    /// The four state columns, in the order the file writes them.
    const COLUMNS: [&'static str; 4] = ["normal", "shock", "panic", "berserk"];

    /// Parse `panic.txt` out of raw file bytes. Errors on a row whose percentages overshoot
    /// [`CUMULATIVE_CEILING`] -- see the module doc.
    ///
    /// Goes through this crate's own [`Table`] reader rather than splitting lines here, so the
    /// shipped encoding, the separator rules and the blank-record handling are the same ones every
    /// other table in the port gets.
    pub fn parse(bytes: &[u8]) -> Result<Self, PanicError> {
        let table = Table::parse("panic.txt", bytes)?;
        let mut rows = Vec::with_capacity(table.len());
        for row in table.rows() {
            let morale_threshold = row.i32("morale")?;
            // Cumulative, left to right, in `f32` -- the original sums the scaled percentages the
            // same way rather than re-deriving each bound from the raw column.
            let mut cumulative = 0.0_f32;
            let mut bounds = [0.0_f32; 4];
            for (bound, column) in bounds.iter_mut().zip(Self::COLUMNS) {
                cumulative += row.f32(column)? * 0.01;
                *bound = cumulative;
            }
            if overshoots(cumulative) {
                return Err(PanicError::CumulativeOverflow {
                    record: row.number(),
                    total: cumulative,
                });
            }
            rows.push(PanicRow {
                morale_threshold,
                bounds,
            });
        }
        Ok(PanicTable { rows })
    }

    /// The first row whose threshold is `<= morale`, or `None` when no row applies.
    #[must_use]
    pub fn row_for(&self, morale: i32) -> Option<&PanicRow> {
        self.rows.iter().find(|row| row.morale_threshold <= morale)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = &PanicRow> {
        self.rows.iter()
    }
}

/// A body's own panic selector: it remembers the last state and how long it stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanicSelector {
    state: PanicState,
    endurance: u32,
}

impl Default for PanicSelector {
    fn default() -> Self {
        Self {
            state: PanicState::Normal,
            endurance: 0,
        }
    }
}

impl PanicSelector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The state chosen last time.
    #[must_use]
    pub fn state(&self) -> PanicState {
        self.state
    }

    /// Evaluations remaining before the current state is rolled again.
    #[must_use]
    pub fn endurance(&self) -> u32 {
        self.endurance
    }

    /// One evaluation, in the original's own branch order -- see the module doc. `forced_shock`
    /// and `forced_normal` are the two flags that short-circuit before the generator is touched;
    /// `morale` is only read on the branch that actually rolls.
    pub fn evaluate(
        &mut self,
        table: &PanicTable,
        morale: i32,
        forced_shock: bool,
        forced_normal: bool,
        rng: &mut Lehmer,
    ) -> PanicState {
        // ⚠️ Both forced branches CLEAR the endurance counter, and that is this port's own
        // reading, not a recovered one: recon establishes that they answer without rolling, but
        // not whether they reach the step that writes the counter. The visible difference is
        // whether a forced shock cancels a sticky panic's remaining evaluations -- here it does.
        if forced_shock {
            self.state = PanicState::Shock;
            self.endurance = 0;
            return PanicState::Shock;
        }
        if forced_normal {
            self.state = PanicState::Normal;
            self.endurance = 0;
            return PanicState::Normal;
        }
        if self.endurance > 0 {
            self.endurance -= 1;
            return self.state;
        }
        let state = match table.row_for(morale) {
            Some(row) => {
                let roll = rng.next_f32();
                row.state_of_roll(roll)
            }
            None => PanicState::Normal,
        };
        self.state = state;
        self.endurance = if state == PanicState::Panic {
            PANIC_ENDURANCE
        } else {
            0
        };
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANIC_TXT: &str = "morale\tnormal\tshock\tpanic\tberserk\n\
        60\t100\t0\t0\t0\n\
        50\t90\t0\t10\t0\n\
        40\t70\t10\t20\t0\n\
        30\t40\t20\t30\t10\n\
        20\t30\t20\t30\t20\n\
        10\t10\t30\t40\t20\n\
        0\t0\t25\t50\t25\n";

    fn encode_cp1251(text: &str) -> Vec<u8> {
        text.chars()
            .map(|character| match character {
                '\u{0}'..='\u{7F}' => character as u8,
                'А'..='я' => (character as u32 - 0x0410 + 0xC0) as u8,
                'Ё' => 0xA8,
                'ё' => 0xB8,
                other => panic!("no CP1251 byte for {other:?}"),
            })
            .collect()
    }

    fn parse_shipped() -> PanicTable {
        PanicTable::parse(&encode_cp1251(PANIC_TXT)).expect("parse shipped table")
    }

    // A1 -- parsing

    #[test]
    fn shipped_table_has_seven_rows() {
        assert_eq!(parse_shipped().len(), 7);
    }

    #[test]
    fn row_40_bounds_are_exact() {
        let table = parse_shipped();
        let row = table.row_for(40).expect("row for morale 40");
        assert_eq!(row.morale_threshold, 40);
        let expected = [0.7, 0.8, 1.0, 1.0];
        for (i, (got, want)) in row.bounds.iter().zip(expected.iter()).enumerate() {
            let diff = (got - want).abs();
            assert!(
                diff < 1e-6,
                "bounds[{i}]: got {got}, want {want}, diff {diff}"
            );
        }
    }

    #[test]
    fn row_60_bounds_are_all_one() {
        let table = parse_shipped();
        let row = table.row_for(60).expect("row for morale 60");
        assert_eq!(row.morale_threshold, 60);
        for (i, &b) in row.bounds.iter().enumerate() {
            assert_eq!(b, 1.0, "bounds[{i}] must be exactly 1.0");
        }
    }

    // A2 -- row selection, both sides of each boundary

    #[test]
    fn morale_60_selects_threshold_60() {
        let table = parse_shipped();
        assert_eq!(table.row_for(60).unwrap().morale_threshold, 60);
    }

    #[test]
    fn morale_100_selects_threshold_60() {
        let table = parse_shipped();
        assert_eq!(table.row_for(100).unwrap().morale_threshold, 60);
    }

    #[test]
    fn morale_59_selects_threshold_50() {
        let table = parse_shipped();
        assert_eq!(table.row_for(59).unwrap().morale_threshold, 50);
    }

    #[test]
    fn morale_0_selects_threshold_0() {
        let table = parse_shipped();
        assert_eq!(table.row_for(0).unwrap().morale_threshold, 0);
    }

    #[test]
    fn morale_negative_selects_nothing() {
        let table = parse_shipped();
        assert!(table.row_for(-1).is_none());
    }

    // A3 -- state_of_roll on row 60 (all bounds 1.0)

    #[test]
    fn state_of_roll_on_row_60_always_normal() {
        let table = parse_shipped();
        let row = table.row_for(60).unwrap();
        assert_eq!(row.state_of_roll(0.0), PanicState::Normal);
        assert_eq!(row.state_of_roll(0.5), PanicState::Normal);
        assert_eq!(row.state_of_roll(1.0), PanicState::Normal);
        assert_ne!(row.state_of_roll(0.5), PanicState::Berserk);
    }

    // A4 -- state_of_roll on row 0 (bounds [0.0, 0.25, 0.75, 1.0])

    #[test]
    fn state_of_roll_on_row_0_boundaries() {
        let table = parse_shipped();
        let row = table.row_for(0).unwrap();
        // boundary: 0.0 >= 0.0 -> Normal
        assert_eq!(row.state_of_roll(0.0), PanicState::Normal);
        // just above 0.0 -> Shock
        assert_eq!(row.state_of_roll(0.000_000_1), PanicState::Shock);
        // exactly at Shock/Panic boundary: 0.25 >= 0.25 -> Shock
        assert_eq!(row.state_of_roll(0.25), PanicState::Shock);
        // just above Shock/Panic boundary -> Panic
        assert_eq!(row.state_of_roll(0.250_000_04), PanicState::Panic);
        // exactly at Panic/Berserk boundary: 0.75 >= 0.75 -> Panic
        assert_eq!(row.state_of_roll(0.75), PanicState::Panic);
        // just above Panic/Berserk boundary -> Berserk
        assert_eq!(row.state_of_roll(0.750_000_1), PanicState::Berserk);
        // exactly 1.0 -> Berserk
        assert_eq!(row.state_of_roll(1.0), PanicState::Berserk);
    }

    // A5 -- rejected strictness at the 0.25 boundary

    #[test]
    fn boundary_025_is_not_strict() {
        let table = parse_shipped();
        let row = table.row_for(0).unwrap();
        assert_ne!(
            row.state_of_roll(0.25),
            row.state_of_roll(0.250_000_04),
            "the two rolls must differ across the boundary"
        );
    }

    // A6 -- stickiness of Panic, four rounds of no-advance

    #[test]
    fn panic_is_sticky_for_four_rounds() {
        // Artificial table: 100% Panic, so the roll cannot pick anything else.
        let txt = "morale\tnormal\tshock\tpanic\tberserk\n0\t0\t0\t100\t0\n";
        let table = PanicTable::parse(&encode_cp1251(txt)).expect("parse");
        let mut rng = Lehmer::new(42);
        let mut sel = PanicSelector::new();
        // First call: rolls, gets Panic, endurance = 4.
        let s1 = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(s1, PanicState::Panic);
        assert_eq!(sel.endurance(), 4);

        // Capture RNG state after the roll by cloning.
        let mut rng_copy = rng;

        // Four calls: endurance 3, 2, 1, 0 -- no RNG advance.
        for expected_endurance in (0..4).rev() {
            let s = sel.evaluate(&table, 0, false, false, &mut rng);
            assert_eq!(s, PanicState::Panic);
            assert_eq!(sel.endurance(), expected_endurance);
        }
        // RNG must not have moved.
        let bits_now = rng.next_f32().to_bits();
        let bits_copy = rng_copy.next_f32().to_bits();
        assert_eq!(
            bits_now, bits_copy,
            "RNG must not advance during endurance countdown"
        );

        // Fifth call: rolls again.
        let _ = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(sel.endurance(), 4);
    }

    // A7 -- non-stickiness of Normal

    #[test]
    fn normal_resets_endurance() {
        let txt = "morale\tnormal\tshock\tpanic\tberserk\n0\t100\t0\t0\t0\n";
        let table = PanicTable::parse(&encode_cp1251(txt)).expect("parse");
        let mut rng = Lehmer::new(99);
        let mut sel = PanicSelector::new();
        let s = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(s, PanicState::Normal);
        assert_eq!(sel.endurance(), 0);
        // Second call rolls again -- clone before, compare after.
        let mut rng_before = rng;
        let _ = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(sel.endurance(), 0);
        // rng advanced past rng_before: their next draws differ.
        let mut rng_after = rng;
        assert_ne!(
            rng_after.next_f32().to_bits(),
            rng_before.next_f32().to_bits(),
            "second evaluate must advance the generator"
        );
    }

    // A8 -- forced flags do not touch the generator

    #[test]
    fn forced_flags_do_not_advance_rng() {
        let mut rng = Lehmer::new(77);
        let mut sel = PanicSelector::new();
        let txt = "morale\tnormal\tshock\tpanic\tberserk\n0\t100\t0\t0\t0\n";
        let table = PanicTable::parse(&encode_cp1251(txt)).expect("parse");

        // forced_shock
        let mut rng_before = rng;
        let s = sel.evaluate(&table, 0, true, false, &mut rng);
        assert_eq!(s, PanicState::Shock);
        let mut rng_after = rng;
        assert_eq!(
            rng_after.next_f32().to_bits(),
            rng_before.next_f32().to_bits(),
            "forced_shock must not advance RNG"
        );

        // forced_normal
        let mut rng_before2 = rng;
        let s2 = sel.evaluate(&table, 0, false, true, &mut rng);
        assert_eq!(s2, PanicState::Normal);
        let mut rng_after2 = rng;
        assert_eq!(
            rng_after2.next_f32().to_bits(),
            rng_before2.next_f32().to_bits(),
            "forced_normal must not advance RNG"
        );

        // Both flags: shock wins.
        let s3 = sel.evaluate(&table, 0, true, true, &mut rng);
        assert_eq!(s3, PanicState::Shock);
    }

    // A9 -- overshoot error

    #[test]
    fn row_exceeding_cumulative_ceiling_is_error() {
        let bad = "morale\tnormal\tshock\tpanic\tberserk\n0\t60\t60\t0\t0\n";
        let result = PanicTable::parse(&encode_cp1251(bad));
        // Named exactly: this failure is the original's own `CasusImprovisus`, not a parse slip,
        // and reporting it as one would hide a recovered failure mode.
        match result {
            Err(PanicError::CumulativeOverflow { record, total }) => {
                assert_eq!(record, 1);
                assert!((total - 1.2).abs() < 1e-6, "total was {total}");
            }
            other => panic!("expected a cumulative overflow, got {other:?}"),
        }
    }

    /// The tolerance is `1.0` plus ONE ulp, and both sides of that single step are checked --
    /// a mutation to plain `1.0`, or from `>` to `>=`, has to fail here.
    #[test]
    fn the_ceiling_is_exactly_one_ulp_above_one() {
        assert_eq!(CUMULATIVE_CEILING.to_bits(), 0x3F80_0001);
        assert_eq!(
            f32::from_bits(CUMULATIVE_CEILING.to_bits() - 1),
            1.0,
            "the tolerance is exactly one representable step above 1.0"
        );
        // A total sitting exactly ON the tolerance is accepted; the next step up is not.
        assert!(!overshoots(1.0), "exactly 1.0 must pass");
        assert!(
            !overshoots(CUMULATIVE_CEILING),
            "a total equal to the ceiling must pass"
        );
        assert!(
            overshoots(f32::from_bits(CUMULATIVE_CEILING.to_bits() + 1)),
            "one representable step past the ceiling must not"
        );
    }

    #[test]
    fn row_at_exactly_100_is_ok() {
        let exact = "morale\tnormal\tshock\tpanic\tberserk\n0\t100\t0\t0\t0\n";
        let result = PanicTable::parse(&encode_cp1251(exact));
        assert!(result.is_ok(), "exactly 100% must be accepted");
    }

    // A10 -- row_for returning None does not touch the generator

    #[test]
    fn none_row_for_does_not_advance_rng() {
        let table = parse_shipped();
        let mut rng = Lehmer::new(55);
        let mut sel = PanicSelector::new();
        // Clone BEFORE evaluate to get the true pre-state.
        let mut rng_before = rng;
        let s = sel.evaluate(&table, -1, false, false, &mut rng);
        assert_eq!(s, PanicState::Normal);
        assert_eq!(sel.endurance(), 0);
        // rng must not have moved: their next draws are identical.
        let mut rng_after = rng;
        assert_eq!(
            rng_after.next_f32().to_bits(),
            rng_before.next_f32().to_bits(),
            "None row_for must not advance RNG"
        );
    }
}
