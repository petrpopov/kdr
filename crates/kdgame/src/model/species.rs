//! `Scripts/species/*.txt` — the animation state machine: which `.SKEL` clip a character plays
//! for a given stance, weapon class and action. Without this table the ~2400 shipped clips have
//! no wiring: nothing says a dwarf holding a rifle and walking should play
//! `dwarf_rf_st_lazy_01` rather than `dwarf_f_st_lazy_01`.
//!
//! # The corpus is three different shapes, not one
//!
//! 37 files live under `Scripts/species/` across the two overlays (`kdr_scripts`, `datavz`).
//! Measured directly (`ls` + eyeballing every file), they split cleanly into three shapes:
//!
//! * **34 bipedal files** (`dwarf.txt`, `human.txt`, `dancer1.txt`, ...) — the actual state
//!   machine, handled by [`Species::parse`] below.
//! * **2 vehicle files** (`vehicle.txt`, 55 rows; `small_rat.txt`, 1 row) — one row per
//!   vehicle/robot, columns are actions directly (no weapon-class dimension: a turret has one
//!   gun, not eight). Same clip-list cell syntax, so [`VehicleAnim::from_table`] reuses
//!   [`crate::logic::table::Table`] directly — this shape fits that reader's one-header-per-file
//!   model with no adjustment. Both are of this SHAPE, but only `vehicle.txt` is ever joined to
//!   `tech.txt`: the original's record loader opens that one path and nothing else, and no shipped
//!   `tech.txt` row names `small_rat` (`crate::logic::people::VEHICLE_SPECIES_FILES`).
//! * **1 sound-scheme file** (`sounds.txt`) — a character-name × sound-category grid of *audio*
//!   references (`"2d: hacker/rs_01, hacker/rs_02 =600"`), not animation clips at all. It also
//!   fits [`crate::logic::table::Table`] as-is (114 columns, one header, no oversized record —
//!   measured with the same script used for the other 36 files). Nothing in this module wraps it
//!   specifically: a caller reads it with `Table::parse` like any `Scripts/Logic/*.txt` table.
//!   The corpus gate (`tests/model_species.rs`) still parses it, to cover all 37 files, but does
//!   not run the `.SKEL`-existence check against it — its cells name sounds, not clips.
//!
//! # Why the bipedal shape needs its own reader, not `Table`
//!
//! [`crate::logic::table::Table`] assumes ONE header record naming the columns, and its
//! `push_record` hard-errors (`TooManyFields`) on any record wider than that header — a rule
//! that holds for every other shipped table (`logic/table.rs`'s own doc comment: "no record in
//! the corpus is longer than its header"). A bipedal species file breaks both assumptions:
//!
//! * It carries **four headers**, one per stance block (`Simple Stand:` / `Guard Stand:` / `Sit:`
//!   / `Suit:`), each renaming the same 8 weapon-class columns. There is no single column schema
//!   for the file.
//! * Four shipped files (`homeless.txt`, `art_master.txt`, `big_rat.txt`, `mortimer.txt`,
//!   measured directly) have `Suit:`-block rows carrying MORE tab-separated fields than the
//!   file's own title line — but the extra fields are always blank (copy-paste padding from a
//!   wider template, not real data). `Table::parse` would reject these as `TooManyFields`; this
//!   reader tolerates trailing blank fields on any row.
//!
//! The underlying byte dialect is otherwise identical to `logic/table.rs`'s (CRLF-terminated
//! records, CP1251, a quote is quoting syntax only at a field's first character, `""` inside a
//! quoted field is one literal quote, an all-blank record is a section separator). Since
//! `logic::table`'s tokenizer is a private function of that module and the two padding rules
//! diverge as above, [`split_records`] below duplicates that dialect rather than adjusting the
//! shared one — `logic/table.rs` is out of scope for this module (two other readers, `skn2.rs`
//! and `skel.rs`, are being written against it in parallel). In practice the divergent
//! quote-handling path is inert on this corpus: zero of the 34 bipedal files contain a `"`
//! character (measured with `grep -c '"'` over the whole directory), so it is kept only for
//! faithfulness to the documented dialect, not because this corpus exercises it.
//!
//! # Layout of a bipedal file, as measured (not assumed)
//!
//! ```text
//! record 0: "Animations for dwarf."                      <- description, field 0 only
//! record 1: "" "Simple Stand" "Guard Stand" "Sit" "Suit Stand" ...   <- decorative, ignored
//! record 2: "" "X" "X" "X" "X" ...                                  <- decorative, ignored
//! record 3: "Simple Stand:" "Freehands" "Pistol" ... "Cannon" ["Special:" <clip-or-"-">]
//! record 4: "Lazy"  <8 clip-list cells>  ["fear" <clip-or-"-">]
//! record 5..18: 14 more actions, same 8 columns
//! record 19: "Guard Stand:" ...                          <- same 8 classes, no extra columns
//! record 20..34: 15 actions
//! record 35: "Sit:" ...
//! record 51: "Suit:" ...
//! (trailing all-blank records: file padding, dropped as separators)
//! ```
//!
//! Every one of the 34 files has exactly 4 stance blocks in exactly this order, and every block
//! has exactly 15 action rows in exactly this order — measured across the whole corpus before
//! writing this reader (see `tests/model_species.rs`'s corpus test for the assertions). That
//! regularity is what makes **positional** indexing the right design, not name lookup:
//!
//! * The 14th action is spelled `AimShoot` in the `Simple Stand:` block but `ShootAim` in the
//!   other three (measured on all 34 files) — same slot, inconsistent label. Matching by name
//!   would need to know both spellings; matching by position does not care.
//! * `destroyer.txt`'s `Sit:` block header names weapon-class column 6 `` ` `` instead of
//!   `Special` (a shipped typo — see `docs/bugs/2026-07-31-shipped-data-rot.md`). Position-based
//!   reading is unaffected; a reader that looked up "the Special column by name" would silently
//!   drop that column for that one stance.
//! * `homeless.txt`'s `Suit:` block spells the 7th action row `Shoot` instead of `Shoot Recoil` —
//!   colliding with the 6th row's real `Shoot` label. Position-based reading again sidesteps it.
//!
//! So [`Species`] never matches a row or column by its label text; [`Action`], [`WeaponClass`]
//! and [`Stance`] are fixed-position enums whose order IS the schema, and the shipped label text
//! is not retained (the three anomalies above are read correctly here, but by construction, not
//! because this module double-checked the label — the label mismatches are undetectable outside
//! disassembling the original loader, and the project's data-rot policy is to reproduce shipped
//! quirks rather than "fix" them).
//!
//! # The two extra columns
//!
//! Only the `Simple Stand:` block carries two more columns past the 8 weapon classes, at field
//! positions 9 and 10, and only two of its 16 records use them (measured: every other cell in
//! columns 9/10, across the whole block and across `Guard Stand:`/`Sit:`/`Suit:` entirely, is
//! blank):
//!
//! * The **header** record (`Simple Stand:`) itself: field 9 is the literal label `Special:`
//!   (present on 31 of 34 files; blank on `art_master.txt`/`big_rat.txt`/`mortimer.txt`), field
//!   10 is a single clip name or `-` — a species-wide "special idle" clip (a smoking loop, a
//!   dance loop, ...). Read into [`Species::special_clip`].
//! * The **`Lazy` action row**: field 9 is the literal label `fear` (present on 24 of 34 files),
//!   field 10 is a single clip name or `-` — the species' fear-reaction clip. Read into
//!   [`Species::fear_clip`]. It shares a text row with the `Lazy`/`Freehands` cell purely by
//!   spreadsheet layout, not because "fear" is a `Lazy`-stance thing.
//!
//! Both labels are checked (loosely — blank is accepted, since three files omit the column
//! outright) and the parse fails loudly if a stance file ever puts something else there; that
//! has not happened on the shipped corpus.

use mll_core::text::decode_cp1251;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;

use crate::logic::table::Table;

/// The four postures the state machine keys on, in the order every shipped file lists its four
/// blocks. `Stance::ALL[i]` is the block whose header text is [`STANCE_LABELS`]`[i]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stance {
    SimpleStand,
    GuardStand,
    Sit,
    Suit,
}

impl Stance {
    pub const ALL: [Stance; 4] = [
        Stance::SimpleStand,
        Stance::GuardStand,
        Stance::Sit,
        Stance::Suit,
    ];
}

/// Bridges to [`crate::logic::movepoints::Stance`] — a SEPARATE, narrower enum (three variants,
/// not this one's four) for the one bit [`crate::logic::movepoints::mp_per_hex`]'s cost formula
/// actually reads: is the body crouched. The two are not merged into one type because this one is
/// an ANIMATION state-machine key (one clip-selection block per variant, including `Suit`, which
/// has no counterpart in `unit_inv.txt`'s crouch/run formula at all) and `logic::movepoints` has no
/// business depending on the species/clip system just to ask "is this crouching" — nor could it:
/// `model` already depends on `logic` (this very file imports `crate::logic::table::Table`), so a
/// `logic::movepoints` type depending back on `model::species::Stance` would cycle. This module
/// depends on `logic` already, so the conversions live here rather than in `logic::movepoints`.
///
/// Lossless both ways: `SimpleStand`<->`SimpleStand`, `GuardStand`<->`GuardStand`, `Sit`<->`Crouch`;
/// `Suit` (scuba gear) has no movement-cost equivalent, so it is billed as standing — matching
/// `mp_per_hex`'s own formula, which only ever reads a binary crouch/not-crouch flag, never a
/// four-way posture. The reverse direction (`movepoints::Stance -> Stance`) never needs to produce
/// `Suit` for the same reason: nothing about a movement-cost `Stance` implies scuba gear.
impl From<Stance> for crate::logic::movepoints::Stance {
    fn from(stance: Stance) -> Self {
        match stance {
            Stance::SimpleStand => Self::SimpleStand,
            Stance::GuardStand => Self::GuardStand,
            Stance::Sit => Self::Crouch,
            Stance::Suit => Self::SimpleStand,
        }
    }
}

/// The reverse of [`From<Stance> for crate::logic::movepoints::Stance`] — see that impl's own doc
/// for why the two types stay separate and how the (lossless, both ways) mapping was chosen.
impl From<crate::logic::movepoints::Stance> for Stance {
    fn from(stance: crate::logic::movepoints::Stance) -> Self {
        use crate::logic::movepoints::Stance as MovementStance;
        match stance {
            MovementStance::SimpleStand => Self::SimpleStand,
            MovementStance::GuardStand => Self::GuardStand,
            MovementStance::Crouch => Self::Sit,
        }
    }
}

#[cfg(test)]
mod stance_bridge_tests {
    use super::Stance;
    use crate::logic::movepoints::Stance as MovementStance;

    #[test]
    fn simple_and_guard_stand_round_trip_both_ways() {
        for stance in [Stance::SimpleStand, Stance::GuardStand] {
            let bridged: MovementStance = stance.into();
            let back: Stance = bridged.into();
            assert_eq!(back, stance);
        }
    }

    #[test]
    fn sit_maps_to_crouch_and_back() {
        let bridged: MovementStance = Stance::Sit.into();
        assert_eq!(bridged, MovementStance::Crouch);
        let back: Stance = bridged.into();
        assert_eq!(back, Stance::Sit);
    }

    #[test]
    fn suit_is_billed_as_standing_since_movepoints_has_no_scuba_concept() {
        let bridged: MovementStance = Stance::Suit.into();
        assert_eq!(bridged, MovementStance::SimpleStand);
    }
}

/// The literal block-header text for each [`Stance`], in [`Stance::ALL`] order. Used only to
/// locate the four blocks while parsing; never used again afterwards (see the module doc for why
/// class/action labels are not retained either).
const STANCE_LABELS: [&str; 4] = ["Simple Stand:", "Guard Stand:", "Sit:", "Suit:"];

/// The 8 weapon classes a stance block lists as columns, in shipped column order. Read
/// positionally (column `1 + index`), never by matching the header text — see the module doc's
/// `destroyer.txt` backtick example.
// `Ord` follows [`WeaponClass::ALL`] (= the shipped column order), so a `BTreeMap` keyed by class
// iterates left to right across a stance block rather than alphabetically.
/// ⭐ KDR-147 P9 волна 2: serde — колонка `hold_type` едет в сейве внутри
/// `PopulationPlacement::weapon_class` (проект §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WeaponClass {
    Freehands,
    Pistol,
    Rifle,
    Autocannon,
    Rocket,
    Special,
    Grenade,
    Cannon,
}

impl WeaponClass {
    pub const ALL: [WeaponClass; 8] = [
        WeaponClass::Freehands,
        WeaponClass::Pistol,
        WeaponClass::Rifle,
        WeaponClass::Autocannon,
        WeaponClass::Rocket,
        WeaponClass::Special,
        WeaponClass::Grenade,
        WeaponClass::Cannon,
    ];

    /// Which stance-block column an item's `hold_type` cell selects
    /// (`weapons.txt`/`grenades.txt`/`equipment.txt` all carry the column).
    ///
    /// **The column is the BIT NUMBER of a mask, not the value of the string's enum.** The
    /// original walks three hops, and only the third one names a column:
    ///
    /// 1. `sub_535B70` — string to a 9-valued enum: `none=0 rifle=1 pistol=2 cannon=3
    ///    autocannon=4 rocket=5 special=6 grenade=7 freehands=8`;
    /// 2. `sub_547A50` — `switch` on that enum, passing a one-bit MASK on to `sub_449850`;
    /// 3. `sub_449850` — `_BitScanForward(mask)`, storing the resulting bit number at `this+85`.
    ///
    /// That bit number indexes [`WeaponClass::ALL`] (= the shipped column order of every
    /// `species/*.txt` stance block, read positionally). The enum's own numbering is NOT the
    /// column order and must not be substituted for it — `cannon` is enum 3 but mask `0x80`,
    /// i.e. column 7, the LAST column, and that reshuffle is exactly what the mask exists for:
    ///
    /// | `hold_type` | enum (`0x535B70`) | mask (`0x547A50`) | bit = column |
    /// |-------------|-------------------|-------------------|--------------|
    /// | `freehands` | 8                 | `0x01`            | 0 `Freehands`|
    /// | `pistol`    | 2                 | `0x02`            | 1 `Pistol`   |
    /// | `rifle`     | 1                 | `0x04`            | 2 `Rifle`    |
    /// | `autocannon`| 4                 | `0x08`            | 3 `Autocannon`|
    /// | `rocket`    | 5                 | `0x10`            | 4 `Rocket`   |
    /// | `special`   | 6                 | `0x20`            | 5 `Special`  |
    /// | `grenade`   | 7                 | `0x40`            | 6 `Grenade`  |
    /// | `cannon`    | 3                 | `0x80`            | 7 `Cannon`   |
    ///
    /// `None` means **the class does not change**, not "Freehands": `sub_547A50`'s `switch` has
    /// no `case 0`, so a `none`/blank cell (and, since `sub_535B70` maps anything it does not
    /// recognise to `0`, any unknown spelling) never reaches `sub_449850` at all and the holder
    /// keeps whatever class it already had. The caller decides what a fresh body starts as —
    /// see [`crate::logic::hold::weapon_class_of`], which starts bodies at `Freehands` because
    /// `sub_548020` gives empty hands mask `0x01`.
    #[must_use]
    pub fn from_hold_type(hold_type: &str) -> Option<WeaponClass> {
        // `sub_547A50`'s switch, written as the mask it passes on rather than as a column index,
        // so the "bit number, not enum value" step above stays visible in the code.
        let mask: u8 = match hold_type.trim().to_ascii_lowercase().as_str() {
            "freehands" => 0x01,
            "pistol" => 0x02,
            "rifle" => 0x04,
            "autocannon" => 0x08,
            "rocket" => 0x10,
            "special" => 0x20,
            "grenade" => 0x40,
            "cannon" => 0x80,
            // `none`, blank (`items.rs` normalises the table's `-` to an empty string), and any
            // spelling `sub_535B70` does not know all land on enum 0 — no `sub_449850` call.
            _ => return None,
        };
        // `sub_449850`'s `_BitScanForward`.
        WeaponClass::ALL
            .get(mask.trailing_zeros() as usize)
            .copied()
    }
}

/// The 15 actions every stance block lists as rows, in shipped row order. Read positionally
/// (row index within the block), never by matching the row label — see the module doc's
/// `AimShoot`/`ShootAim` and `homeless.txt` `Shoot`/`Shoot Recoil` examples. `Reload` corresponds
/// to the shipped label `reload` (lower-case, unlike its neighbours — data, not normalized away;
/// see `docs/bugs/2026-07-31-shipped-data-rot.md`), also read by position, so the case wrinkle
/// never has to be matched at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Lazy,
    Stay,
    Hurt,
    Walk,
    Turn,
    Shoot,
    ShootRecoil,
    Death,
    Run,
    Fall,
    Use,
    Knockout,
    Reload,
    AimShoot,
    AimShootRecoil,
}

impl Action {
    pub const ALL: [Action; 15] = [
        Action::Lazy,
        Action::Stay,
        Action::Hurt,
        Action::Walk,
        Action::Turn,
        Action::Shoot,
        Action::ShootRecoil,
        Action::Death,
        Action::Run,
        Action::Fall,
        Action::Use,
        Action::Knockout,
        Action::Reload,
        Action::AimShoot,
        Action::AimShootRecoil,
    ];
}

const CLASS_COUNT: usize = WeaponClass::ALL.len();
const ACTION_COUNT: usize = Action::ALL.len();

/// A parsed bipedal `species/*.txt` file: the stance × weapon-class × action → clip matrix, plus
/// the two species-wide extra clips (see the module doc).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Species {
    name: String,
    /// Record 0, field 0 verbatim (e.g. `"Animations for dwarf."`).
    description: String,
    /// `Simple Stand:` header row, field 10 — species-wide "special idle" clip. Empty when the
    /// cell reads `-` or the column is absent (`art_master.txt`/`big_rat.txt`/`mortimer.txt`).
    special_clip: Vec<String>,
    /// `Lazy` action row, field 10 — species-wide fear-reaction clip. Empty under the same rules.
    fear_clip: Vec<String>,
    /// Flat `[Stance][WeaponClass][Action]` cells; index via [`cell_index`].
    cells: Vec<Vec<String>>,
}

/// Why a `species/*.txt` file did not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeciesError {
    pub species: String,
    pub kind: SpeciesErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeciesErrorKind {
    /// The file holds no records at all.
    Empty,
    /// A quoted field never closed before end of file.
    UnterminatedQuote,
    /// Something other than exactly 4 stance-block headers was found.
    WrongStanceBlockCount { found: usize },
    /// A stance block was found out of the expected `Simple Stand:` / `Guard Stand:` / `Sit:` /
    /// `Suit:` order.
    StanceOutOfOrder {
        expected: &'static str,
        found: String,
    },
    /// A stance block did not have exactly 15 action rows.
    WrongActionCount { stance: &'static str, found: usize },
    /// The `Special:`/`fear` marker column held neither the expected literal label nor blank.
    UnexpectedLabel { row: &'static str, found: String },
}

impl fmt::Display for SpeciesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: ", self.species)?;
        match &self.kind {
            SpeciesErrorKind::Empty => write!(formatter, "no records"),
            SpeciesErrorKind::UnterminatedQuote => write!(formatter, "unterminated quoted field"),
            SpeciesErrorKind::WrongStanceBlockCount { found } => {
                write!(formatter, "expected 4 stance blocks, found {found}")
            }
            SpeciesErrorKind::StanceOutOfOrder { expected, found } => write!(
                formatter,
                "expected stance block {expected:?} next, found {found:?}"
            ),
            SpeciesErrorKind::WrongActionCount { stance, found } => write!(
                formatter,
                "stance block {stance:?} has {found} action rows, expected {ACTION_COUNT}"
            ),
            SpeciesErrorKind::UnexpectedLabel { row, found } => {
                write!(formatter, "{row} marker column held {found:?}")
            }
        }
    }
}

impl Error for SpeciesError {}

fn cell_index(stance: Stance, class: WeaponClass, action: Action) -> usize {
    (stance as usize * CLASS_COUNT + class as usize) * ACTION_COUNT + action as usize
}

impl Species {
    /// Parse a bipedal `species/*.txt` file. `name` is the caller's identity for it (the file
    /// stem, e.g. `"dwarf"`), used only in error messages.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, SpeciesError> {
        let text = decode_cp1251(bytes);
        let records = split_records(name, &text)?;
        let Some(first) = records.first() else {
            return Err(SpeciesError {
                species: name.to_owned(),
                kind: SpeciesErrorKind::Empty,
            });
        };
        let description = first.first().cloned().unwrap_or_default();

        let block_starts: Vec<usize> = records
            .iter()
            .enumerate()
            .filter(|(_, fields)| {
                fields
                    .first()
                    .is_some_and(|field| STANCE_LABELS.contains(&field.as_str()))
            })
            .map(|(index, _)| index)
            .collect();
        if block_starts.len() != 4 {
            return Err(SpeciesError {
                species: name.to_owned(),
                kind: SpeciesErrorKind::WrongStanceBlockCount {
                    found: block_starts.len(),
                },
            });
        }
        for (block_index, &start) in block_starts.iter().enumerate() {
            let found = records[start][0].as_str();
            if found != STANCE_LABELS[block_index] {
                return Err(SpeciesError {
                    species: name.to_owned(),
                    kind: SpeciesErrorKind::StanceOutOfOrder {
                        expected: STANCE_LABELS[block_index],
                        found: found.to_owned(),
                    },
                });
            }
        }

        let mut cells = vec![Vec::new(); Stance::ALL.len() * CLASS_COUNT * ACTION_COUNT];
        let mut special_clip = Vec::new();
        let mut fear_clip = Vec::new();

        for (block_index, &start) in block_starts.iter().enumerate() {
            let stance = Stance::ALL[block_index];
            let header = &records[start];
            let end = block_starts
                .get(block_index + 1)
                .copied()
                .unwrap_or(records.len());
            let rows: Vec<&Vec<String>> = records[start + 1..end]
                .iter()
                .filter(|fields| !fields.iter().all(|field| field.trim().is_empty()))
                .collect();
            if rows.len() != ACTION_COUNT {
                return Err(SpeciesError {
                    species: name.to_owned(),
                    kind: SpeciesErrorKind::WrongActionCount {
                        stance: STANCE_LABELS[block_index],
                        found: rows.len(),
                    },
                });
            }

            for (action_index, row) in rows.iter().enumerate() {
                for (class_index, &class) in WeaponClass::ALL.iter().enumerate() {
                    let raw = row.get(1 + class_index).map_or("", String::as_str);
                    cells[cell_index(stance, class, Action::ALL[action_index])] = parse_cell(raw);
                }
            }

            if block_index == 0 {
                let header_label = header.get(9).map_or("", |field| field.trim());
                if !header_label.is_empty() && header_label != "Special:" {
                    return Err(SpeciesError {
                        species: name.to_owned(),
                        kind: SpeciesErrorKind::UnexpectedLabel {
                            row: "Simple Stand: header",
                            found: header_label.to_owned(),
                        },
                    });
                }
                special_clip = parse_cell(header.get(10).map_or("", String::as_str));

                let lazy_row = rows[0];
                let lazy_label = lazy_row.get(9).map_or("", |field| field.trim());
                if !lazy_label.is_empty() && lazy_label != "fear" {
                    return Err(SpeciesError {
                        species: name.to_owned(),
                        kind: SpeciesErrorKind::UnexpectedLabel {
                            row: "Lazy",
                            found: lazy_label.to_owned(),
                        },
                    });
                }
                fear_clip = parse_cell(lazy_row.get(10).map_or("", String::as_str));
            }
        }

        Ok(Species {
            name: name.to_owned(),
            description,
            special_clip,
            fear_clip,
            cells,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    #[must_use]
    pub fn special_clip(&self) -> &[String] {
        &self.special_clip
    }

    #[must_use]
    pub fn fear_clip(&self) -> &[String] {
        &self.fear_clip
    }

    /// The clip-name list the engine picks from for this stance/class/action, in file order.
    /// Empty when the shipped cell reads `-`.
    #[must_use]
    pub fn clips(&self, stance: Stance, class: WeaponClass, action: Action) -> &[String] {
        &self.cells[cell_index(stance, class, action)]
    }

    /// Every clip name this file references, main matrix plus the two extra columns, for a
    /// caller to cross-check against the shipped `.SKEL` corpus. Duplicates are not removed —
    /// callers that want unique names collect into a set.
    pub fn clip_references(&self) -> impl Iterator<Item = &str> {
        self.cells
            .iter()
            .chain(std::iter::once(&self.special_clip))
            .chain(std::iter::once(&self.fear_clip))
            .flat_map(|clips| clips.iter().map(String::as_str))
    }
}

/// One row of `vehicle.txt`/`small_rat.txt`: a vehicle or robot's animation set. No weapon-class
/// dimension (a vehicle has one gun, not eight), so this is flat action → clip-list, unlike
/// [`Species`]. Column names quoted below are the exact shipped header text, case included —
/// looked up by name through [`Table`] rather than by position, since (unlike the bipedal shape)
/// this table has exactly one header for the whole file and fits `Table`'s model with no
/// adjustment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VehicleAnim {
    pub name: String,
    pub skin: String,
    pub lazy: Vec<String>,
    pub stay: Vec<String>,
    pub hurt: Vec<String>,
    pub walk: Vec<String>,
    pub turn: Vec<String>,
    pub shoot: Vec<String>,
    pub shoot_recoil: Vec<String>,
    /// `"x;y;z;"`-style offset text, not parsed here — out of this module's scope (clip wiring).
    pub barrel_one: String,
    pub bone_one: String,
    pub barrel_two: String,
    pub bone_two: String,
    pub shot_sound: String,
    pub move_sound: String,
    pub damage_sound: String,
    pub explode_sound: String,
    pub engine_sound: String,
}

impl VehicleAnim {
    /// Build every row of an already-parsed `vehicle.txt`/`small_rat.txt` (`Table::parse` reads
    /// either directly — see the module doc for why this shape needs no dedicated tokenizer).
    #[must_use]
    pub fn from_table(table: &Table) -> Vec<VehicleAnim> {
        table
            .rows()
            .map(|row| VehicleAnim {
                name: row.get("vehicle name").unwrap_or_default().to_owned(),
                skin: row.get("Skin").unwrap_or_default().to_owned(),
                lazy: parse_cell(row.get("Lazy").unwrap_or_default()),
                stay: parse_cell(row.get("Stay").unwrap_or_default()),
                hurt: parse_cell(row.get("Hurt").unwrap_or_default()),
                walk: parse_cell(row.get("Walk").unwrap_or_default()),
                turn: parse_cell(row.get("Turn").unwrap_or_default()),
                shoot: parse_cell(row.get("Shoot").unwrap_or_default()),
                shoot_recoil: parse_cell(row.get("Shoot Recoil").unwrap_or_default()),
                barrel_one: row.get("Barrel one").unwrap_or_default().to_owned(),
                bone_one: row.get("Bone one").unwrap_or_default().to_owned(),
                barrel_two: row.get("Barrel two").unwrap_or_default().to_owned(),
                bone_two: row.get("Bone two").unwrap_or_default().to_owned(),
                shot_sound: row.get("shot_sound").unwrap_or_default().to_owned(),
                move_sound: row.get("move_sound").unwrap_or_default().to_owned(),
                damage_sound: row.get("damage_sound").unwrap_or_default().to_owned(),
                explode_sound: row.get("explode_sound").unwrap_or_default().to_owned(),
                engine_sound: row.get("engine_sound").unwrap_or_default().to_owned(),
            })
            .collect()
    }

    /// Every clip name this row references, across its 7 action columns (duplicates kept, same
    /// contract as [`Species::clip_references`]).
    pub fn clip_references(&self) -> impl Iterator<Item = &str> {
        [
            &self.lazy,
            &self.stay,
            &self.hurt,
            &self.walk,
            &self.turn,
            &self.shoot,
            &self.shoot_recoil,
        ]
        .into_iter()
        .flat_map(|clips| clips.iter().map(String::as_str))
    }
}

/// The delimiter set both of the original's clip-cell tokenizers are initialized with, byte for
/// byte: comma, SPACE, DOT, semicolon and tab (`sub_446FC0` @ `0x446FC0` for the bipedal matrix,
/// `sub_447200` @ `0x447200` for the vehicle rows — both build the same `", .;\t"` string into
/// their own lazily-initialized `_STL::basic_string` global, `unk_70C44C` and `unk_70C474`, and
/// walk the cell with `find_first_of`/`find_first_not_of` over it).
///
/// **Proven by disassembly, not inferred**: the port used to split on `,` alone, which is what
/// merged `bardrinker.txt`'s `drinker_lazy_03.drinker_lazy_04` into one unresolvable name — see
/// [`parse_cell`].
const CLIP_CELL_DELIMITERS: [char; 5] = [',', ' ', '.', ';', '\t'];

/// Splits one clip-list cell into clip names exactly the way the original's two tokenizers do
/// (`sub_446FC0` / `sub_447200`, whose bodies are identical apart from the path prefix global they
/// build afterwards):
///
/// * cut on any of [`CLIP_CELL_DELIMITERS`], collapsing runs of them (`find_first_not_of`);
/// * drop an empty piece, and drop any piece whose FIRST byte is `-` (`0x2D`) — the original tests
///   `token[0] != 45`, so `-` and `-anything` are both skipped, and a name is never trimmed to a
///   bare `-` first;
/// * everything else is a clip name.
///
/// The original's third rule — stop after 9 SUCCESSFULLY LOADED clips (`while (… && v4 < 9)`,
/// where `v4` only advances when the resource handle came back non-null) — cannot live here: this
/// function does not load anything. It is reproduced at the one place that does know whether a
/// clip loaded, `crate::level::scene::resolve_clip_pool` (`MAX_CLIPS_PER_CELL`).
///
/// Whitespace is no longer trimmed separately because a space IS a delimiter here; a clip name may
/// still be a relative path (`"dwarf/rl_st_lazy_01"`,
/// `Animations/Anims/characters/dwarf/rl_st_lazy_01.SKEL` on disk) — `/` is not a delimiter, so
/// such a name is still kept whole, and a caller checking `.SKEL` existence is the one that decides
/// how to resolve it (see `tests/model_species.rs`).
///
/// **What this changes on the shipped corpus, measured over all 37 files and all 16 388 bipedal
/// cells + 392 vehicle cells:** exactly FOUR cells tokenize differently, all of them
/// `bardrinker.txt`'s `Lazy` cell under `Freehands`/`Pistol` in the `Simple Stand:` and
/// `Guard Stand:` blocks, where a shipped `.` in place of a `,` used to merge `drinker_lazy_03`
/// and `drinker_lazy_04` into one name that resolves to nothing. No shipped token starts with `-`
/// (0), and no cell reaches 9 clips (max 8 bipedal, 6 vehicle) — so the other two rules are inert
/// on this data and exist for faithfulness, not for effect. See
/// `docs/bugs/2026-07-31-shipped-data-rot.md` §11 (retracted: that entry was this port's defect,
/// not shipped rot).
fn parse_cell(raw: &str) -> Vec<String> {
    raw.split(CLIP_CELL_DELIMITERS)
        .filter(|clip| !clip.is_empty() && !clip.starts_with('-'))
        .map(str::to_owned)
        .collect()
}

/// Tokenizes CP1251-decoded text into CRLF-terminated records of tab-separated fields. Same
/// dialect as `logic::table::split_records` (quote is quoting syntax only at a field's first
/// character, `""` inside a quoted field is one literal quote, a bare LF also ends a record as a
/// fallback) — duplicated rather than shared; see the module doc for why. Unlike that function,
/// this one does not enforce a maximum record width against any header, since the bipedal shape
/// has no single header (see the module doc's `homeless.txt` example of a real record wider than
/// the file's title line).
fn split_records(name: &str, text: &str) -> Result<Vec<Vec<String>>, SpeciesError> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut at_field_start = true;
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        if quoted {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    characters.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(character);
            }
            continue;
        }
        match character {
            '"' if at_field_start => quoted = true,
            '\t' => {
                fields.push(std::mem::take(&mut field));
                at_field_start = true;
            }
            '\r' | '\n' => {
                if character == '\r' && characters.peek() == Some(&'\n') {
                    characters.next();
                }
                fields.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut fields));
                at_field_start = true;
            }
            _ => {
                field.push(character);
                at_field_start = false;
            }
        }
    }
    if quoted {
        return Err(SpeciesError {
            species: name.to_owned(),
            kind: SpeciesErrorKind::UnterminatedQuote,
        });
    }
    if !field.is_empty() || !fields.is_empty() {
        fields.push(field);
        records.push(fields);
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a fully-populated, valid bipedal file: 4 stance blocks, 8 classes, 15 actions, one
    /// predictable clip name per cell (`"{stance}_{class}_{action}"`), plus a special/fear clip on
    /// the `Simple Stand:` block. `edit` runs over the raw record grid before serializing, so a
    /// test can corrupt exactly one cell/label without rebuilding the whole fixture by hand.
    fn sample(edit: impl FnOnce(&mut Vec<Vec<String>>)) -> Vec<u8> {
        const CLASS_NAMES: [&str; CLASS_COUNT] = [
            "Freehands",
            "Pistol",
            "Rifle",
            "Autocannon",
            "Rocket",
            "Special",
            "Grenade",
            "Cannon",
        ];
        // The 14th action is spelled differently on the first block than the other three — a real
        // shipped quirk (see the module doc), reproduced here so tests exercise it by default.
        let action_names = |block_index: usize| -> [&'static str; ACTION_COUNT] {
            [
                "Lazy",
                "Stay",
                "Hurt",
                "Walk",
                "Turn",
                "Shoot",
                "Shoot Recoil",
                "Death",
                "Run",
                "Fall",
                "Use",
                "Knockout",
                "reload",
                if block_index == 0 {
                    "AimShoot"
                } else {
                    "ShootAim"
                },
                "AimShoot Recoil",
            ]
        };

        let stance_keys = ["simple", "guard", "sit", "suit"];
        let mut grid: Vec<Vec<String>> = Vec::new();
        grid.push(vec!["Animations for sample.".to_owned()]);
        grid.push(vec![String::new()]);
        grid.push(vec![String::new()]);
        for (block_index, &label) in STANCE_LABELS.iter().enumerate() {
            let mut header = vec![label.to_owned()];
            header.extend(CLASS_NAMES.iter().map(|name| (*name).to_owned()));
            if block_index == 0 {
                header.push("Special:".to_owned());
                header.push("special_clip".to_owned());
            }
            grid.push(header);
            for (action_index, action_label) in action_names(block_index).iter().enumerate() {
                let mut row = vec![(*action_label).to_owned()];
                for class_key in [
                    "freehands",
                    "pistol",
                    "rifle",
                    "autocannon",
                    "rocket",
                    "special",
                    "grenade",
                    "cannon",
                ] {
                    row.push(expected_cell(
                        stance_keys[block_index],
                        class_key,
                        action_names(block_index)[action_index],
                    ));
                }
                if block_index == 0 && action_index == 0 {
                    row.push("fear".to_owned());
                    row.push("fear_clip".to_owned());
                }
                grid.push(row);
            }
        }
        edit(&mut grid);

        let mut text = String::new();
        for record in &grid {
            text.push_str(&record.join("\t"));
            text.push_str("\r\n");
        }
        text.into_bytes()
    }

    /// The fixture's per-cell clip name. Spaces in an action LABEL (`"Shoot Recoil"`) collapse to
    /// `_` here: a space is a real cell delimiter for the original's tokenizer
    /// ([`CLIP_CELL_DELIMITERS`]), so a fixture name containing one would be two clips, not one --
    /// and no shipped clip name contains a space either (measured over all 37 files).
    fn expected_cell(stance_key: &str, class_key: &str, action_label: &str) -> String {
        format!(
            "{stance_key}_{class_key}_{}",
            action_label.to_ascii_lowercase().replace(' ', "_")
        )
    }

    #[test]
    fn reads_description_and_a_worked_cell_from_every_stance() {
        let species = Species::parse("sample", &sample(|_| {})).expect("parse");
        assert_eq!(species.description(), "Animations for sample.");
        assert_eq!(
            species.clips(Stance::SimpleStand, WeaponClass::Rifle, Action::Walk),
            [expected_cell("simple", "rifle", "Walk")]
        );
        assert_eq!(
            species.clips(Stance::Suit, WeaponClass::Cannon, Action::AimShootRecoil),
            [expected_cell("suit", "cannon", "AimShoot Recoil")]
        );
    }

    #[test]
    fn a_dash_cell_reads_as_no_clips() {
        let bytes = sample(|grid| {
            // Simple Stand: header is record 3, Lazy row is record 4, Freehands column is field 1.
            grid[4][1] = "-".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert!(species
            .clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Lazy)
            .is_empty());
    }

    #[test]
    fn a_multi_clip_cell_splits_on_comma_and_trims() {
        let bytes = sample(|grid| {
            grid[4][1] = "a, b ,c".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Lazy),
            ["a", "b", "c"]
        );
    }

    /// The original cuts a clip cell on ALL of `", .;\t"`, not on the comma alone
    /// (`sub_446FC0`/`sub_447200`, see [`CLIP_CELL_DELIMITERS`]). The `.` is the one that matters
    /// on shipped data: `bardrinker.txt` writes a dot between two clip names, and a comma-only
    /// split turns those two shipped clips into one name that resolves to nothing
    /// (`docs/bugs/2026-07-31-shipped-data-rot.md` §11, retracted).
    #[test]
    fn a_cell_splits_on_every_delimiter_the_original_uses_not_just_the_comma() {
        assert_eq!(
            parse_cell(
                "drinker_lazy_01,drinker_lazy_02,drinker_lazy_03.drinker_lazy_04,drinker_lazy_05"
            ),
            [
                "drinker_lazy_01",
                "drinker_lazy_02",
                "drinker_lazy_03",
                "drinker_lazy_04",
                "drinker_lazy_05"
            ],
            "a shipped `.` between two names must cut, not merge them"
        );
        assert_eq!(parse_cell("a b"), ["a", "b"], "space is a delimiter");
        assert_eq!(parse_cell("a;b"), ["a", "b"], "semicolon is a delimiter");
        assert_eq!(parse_cell("a\tb"), ["a", "b"], "tab is a delimiter");
        assert_eq!(
            parse_cell("a, ,;.b"),
            ["a", "b"],
            "a run of delimiters collapses (`find_first_not_of`), it does not yield empty clips"
        );
        assert_eq!(
            parse_cell("dwarf/rl_st_lazy_01"),
            ["dwarf/rl_st_lazy_01"],
            "`/` is NOT a delimiter: a path-shaped clip name stays whole"
        );
    }

    /// `sub_446FC0`/`sub_447200` skip a token whose FIRST byte is `-` (`token[0] != 45`), which is
    /// wider than the port's old "the token is exactly `-`" test. No shipped cell exercises the
    /// difference (measured: 0 tokens start with `-` across all 37 files), so this is a
    /// faithfulness guard, not a fix.
    #[test]
    fn a_clip_token_starting_with_a_dash_is_skipped_whole() {
        assert!(parse_cell("-").is_empty());
        assert_eq!(parse_cell("a,-b,c"), ["a", "c"]);
        assert_eq!(parse_cell("-only").len(), 0);
    }

    #[test]
    fn special_and_fear_clips_read_from_their_own_rows() {
        let species = Species::parse("sample", &sample(|_| {})).expect("parse");
        assert_eq!(species.special_clip(), ["special_clip"]);
        assert_eq!(species.fear_clip(), ["fear_clip"]);
    }

    #[test]
    fn special_and_fear_columns_are_optional() {
        // art_master.txt/big_rat.txt/mortimer.txt ship neither column at all.
        let bytes = sample(|grid| {
            grid[3].truncate(9); // drop "Special:" + its value from the header
            grid[4].truncate(9); // drop "fear" + its value from the Lazy row
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert!(species.special_clip().is_empty());
        assert!(species.fear_clip().is_empty());
    }

    #[test]
    fn a_weapon_class_header_typo_does_not_affect_positional_reading() {
        // destroyer.txt's Sit: block names column 6 "`" instead of "Special" — reproduced here.
        let bytes = sample(|grid| {
            let sit_header = 3 + 16 * 2; // 3 header rows + two 16-row blocks (Simple, Guard) before Sit:
            grid[sit_header][6] = "`".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::Sit, WeaponClass::Special, Action::Shoot),
            [expected_cell("sit", "special", "Shoot")]
        );
    }

    #[test]
    fn a_duplicated_action_row_label_does_not_affect_positional_reading() {
        // homeless.txt's Suit: block spells its 7th row "Shoot" instead of "Shoot Recoil",
        // colliding with the 6th row's real "Shoot" — reproduced here.
        let bytes = sample(|grid| {
            let suit_header = 3 + 16 * 3; // three 16-row blocks (Simple, Guard, Sit) before Suit:
            let shoot_recoil_row = suit_header + 7; // header + 6 rows (Lazy..Shoot) lands on row 7
            grid[shoot_recoil_row][0] = "Shoot".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::Suit, WeaponClass::Freehands, Action::ShootRecoil),
            [expected_cell("suit", "freehands", "Shoot Recoil")]
        );
    }

    #[test]
    fn an_unexpected_special_label_is_an_error() {
        let bytes = sample(|grid| {
            grid[3][9] = "Not Special:".to_owned();
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::UnexpectedLabel {
                row: "Simple Stand: header",
                found: "Not Special:".to_owned(),
            }
        );
    }

    #[test]
    fn an_unexpected_fear_label_is_an_error() {
        let bytes = sample(|grid| {
            grid[4][9] = "not_fear".to_owned();
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::UnexpectedLabel {
                row: "Lazy",
                found: "not_fear".to_owned(),
            }
        );
    }

    #[test]
    fn a_missing_stance_block_is_an_error() {
        let bytes = sample(|grid| {
            grid[35][0] = "Sat:".to_owned(); // corrupt the literal "Sit:" header text
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::WrongStanceBlockCount { found: 3 }
        );
    }

    #[test]
    fn a_stance_block_out_of_order_is_an_error() {
        // Swap only the two header labels (not their rows), so block_starts still finds exactly
        // 4 blocks, in file order, but the first one now reads "Guard Stand:" where "Simple
        // Stand:" was expected.
        let bytes = sample(|grid| {
            grid[3][0] = "Guard Stand:".to_owned();
            grid[19][0] = "Simple Stand:".to_owned();
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::StanceOutOfOrder {
                expected: "Simple Stand:",
                found: "Guard Stand:".to_owned(),
            }
        );
    }

    #[test]
    fn a_short_stance_block_is_an_error() {
        let bytes = sample(|grid| {
            // Remove the last action row of Simple Stand: (record 18), leaving 14.
            grid.remove(18);
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::WrongActionCount {
                stance: "Simple Stand:",
                found: 14,
            }
        );
    }

    #[test]
    fn clip_references_covers_the_matrix_and_the_two_extra_columns() {
        let species = Species::parse("sample", &sample(|_| {})).expect("parse");
        let references: Vec<&str> = species.clip_references().collect();
        // 4 stances * 8 classes * 15 actions main cells + special_clip + fear_clip, one clip each.
        assert_eq!(references.len(), 4 * CLASS_COUNT * ACTION_COUNT + 2);
        assert!(references.contains(&"special_clip"));
        assert!(references.contains(&"fear_clip"));
    }

    #[test]
    fn an_empty_file_is_an_error() {
        let error = Species::parse("empty", b"").unwrap_err();
        assert_eq!(error.kind, SpeciesErrorKind::Empty);
    }

    #[test]
    fn an_unterminated_quote_is_an_error() {
        let error = Species::parse("sample", b"a\r\n\"open").unwrap_err();
        assert_eq!(error.kind, SpeciesErrorKind::UnterminatedQuote);
    }

    #[test]
    fn a_doubled_quote_is_one_literal_quote() {
        // No shipped species file actually contains a quote (measured), but the dialect is
        // shared with logic::table so it is exercised here regardless.
        let bytes = sample(|grid| {
            grid[4][1] = "\"a\"\"b\"".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Lazy),
            ["a\"b"]
        );
    }

    #[test]
    fn vehicle_rows_read_flat_action_columns_by_name() {
        let text = "vehicle name\tSkin\tLazy\tStay\tHurt\tWalk\tTurn\tShoot\tShoot Recoil\t\
                     Barrel one\tBone one\tBarrel two\tBone two\tshot_sound\tmove_sound\t\
                     damage_sound\texplode_sound\tengine_sound\r\n\
                     adverbot\tadverbot\tadverbot_lazy\tadverbot_stay\tadverbot_hurt_01,adverbot_hurt_02\t\
                     adverbot_walk\t-\tadverbot_shoot\t-\t\"0.1;0.1;0.1;\"\tBone02\t\"0.1;0.1;0.1;\"\t\
                     Bone02\t\t\t\t\t\r\n";
        let table = Table::parse("vehicle.txt", text.as_bytes()).expect("parse table");
        let vehicles = VehicleAnim::from_table(&table);
        assert_eq!(vehicles.len(), 1);
        let adverbot = &vehicles[0];
        assert_eq!(adverbot.name, "adverbot");
        assert_eq!(adverbot.lazy, ["adverbot_lazy"]);
        assert_eq!(adverbot.hurt, ["adverbot_hurt_01", "adverbot_hurt_02"]);
        assert!(adverbot.turn.is_empty());
        assert_eq!(adverbot.shoot, ["adverbot_shoot"]);
        assert!(adverbot.shoot_recoil.is_empty());
        assert_eq!(adverbot.barrel_one, "0.1;0.1;0.1;");
        assert_eq!(adverbot.bone_one, "Bone02");
        let references: Vec<&str> = adverbot.clip_references().collect();
        assert_eq!(
            references,
            [
                "adverbot_lazy",
                "adverbot_stay",
                "adverbot_hurt_01",
                "adverbot_hurt_02",
                "adverbot_walk",
                "adverbot_shoot"
            ]
        );
    }
}
