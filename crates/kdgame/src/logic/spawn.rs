//! `Scripts/Spawn/*.txt` and `ai.txt` — who stands where.
//!
//! **31 per-level tables ship, not 32.** `suburbia_night` has a `.mllev` but no `Spawn/*.txt` (and
//! no `.grid`, `logic::grid`'s own corpus gate) — the same unfinished map already recorded in
//! `docs/bugs/2026-07-31-shipped-data-rot.md`. Together with `ai.txt` that is 32 files under
//! `Scripts/Spawn/`, which is where the "32" in the task brief comes from.
//!
//! # Column layout
//!
//! Every per-level table shares one 15-column header, and the whole corpus fits [`super::table`]'s
//! TSV dialect unmodified (no quoted field, no bare LF, ordinary short-row padding):
//!
//! ```text
//! people  phase  zone  quantity  label  direction  team  hands  implants  backpack  body  head
//! knee_left  knee_right  dont.spawn.if.no_space
//! ```
//!
//! * `people` — a `sys_name`, resolved against a different table depending on [`Section`] (below).
//! * `phase` — a dot-separated list of campaign phases the entry is active in (`"0.1.2.3"`,
//!   `"3"`), or empty. 94 of the corpus's 725 data rows leave it empty; nothing in the shipped data
//!   says what that means, so [`SpawnEntry::phase`] just stores the (possibly empty) list and
//!   leaves the interpretation to a future consumer — the same discipline `grid::HexProperty::joint`
//!   already uses for a field this reader can measure but not yet act on.
//! * `zone` — a `.grid` `RegionName` on the SAME level (`logic::grid::Grid::regions`).
//! * `quantity` — how many of this entry to place; always a plain positive integer in the corpus
//!   (measured: every one of the 725 data rows parses as `u32`, range 1..=9).
//! * `label` — a row of `ai.txt` (below), naming the AI behaviour and faction.
//! * `direction` — a clock-face (`1`..`12`) facing spec, singles/ranges/comma-lists
//!   (`"12-1, 4-6"`). Kept as the raw string: nothing downstream needs it parsed yet, and inventing
//!   a structure for it here would be fitting code to data no consumer reads.
//! * `team` — `enemy`/`civilian`/`player`/`none`, or empty. Measured: empty ONLY on the 15
//!   [`Section::Traders`] rows in the whole corpus — traders carry no alignment of their own.
//! * `hands`/`implants`/`backpack`/`body`/`head`/`knee_left`/`knee_right` — [`ItemCell`]s. Measured
//!   non-empty ONLY on [`Section::People`] rows (3983 of them); vehicles and traders never carry
//!   one, which matches a vehicle's loadout living in `tech.txt` and a trader's stock in
//!   `traders.txt` instead.
//! * `dont.spawn.if.no_space` — `"yes"` or empty (measured: no third value anywhere in the corpus).
//!
//! # Three sections, not one table
//!
//! Every one of the 31 per-level files is laid out as three consecutive groups — `people` (no
//! marker, the file starts here), then `vehicles`, then `traders` — separated by a row that simply
//! ECHOES the header back as data: its `phase`/`zone`/`quantity`/`label`/`direction` cells read the
//! literal strings `"phase"`/`"zone"`/`"quantity"`/`"label"`/`"direction"`, and its `people` cell
//! carries the section name instead of a spawned name:
//!
//! ```text
//! vehicles  phase  zone  quantity  label  direction  team
//! traders   phase  zone  quantity  label  direction
//! ```
//!
//! Measured across the whole corpus: EXACTLY two such rows per file (62 total across 31 files),
//! always in that order, and the `people` value of a `Section::People` row is NEVER found in
//! `tech.txt`, nor a `Section::Vehicles` row's in `people.txt`, nor a `Section::Traders` row's
//! among `traders.txt`'s trader columns — the three name spaces partition cleanly along the section
//! boundary, with zero cross-section hits either way. So `resolve_exit`-style leniency ("`people.txt`
//! OR `tech.txt`") is not needed: the section alone says which single table to check, and that is
//! what the corpus gate in `tests/logic_spawn.rs` checks. `Table::parse`'s "all-blank record is a
//! separator" rule already drops the truly empty rows some files use to group entries visually
//! (`service.txt`), so this reader only has to recognise the echo rows on top of that.
//!
//! # The item micro-language
//!
//! An item cell is one of four shapes, always non-nested (measured: zero cells anywhere in the
//! corpus nest one `(...)` inside another):
//!
//! * empty or `-` — nothing in this slot ([`ItemCell::Empty`]).
//! * a bare name — exactly this item set ([`ItemCell::Fixed`]).
//! * `(~ a b c)` — pick exactly ONE at random ([`ItemCell::Choice`]). An option MAY be the literal
//!   keyword `none`, meaning "nothing" is itself one of the possible outcomes (bar.txt:
//!   `(~ none money15 money18 money23)`); measured, `none` NEVER appears inside a `(+ …)` cell.
//! * `(+ a b c)` — take ALL of them ([`ItemCell::All`]).
//!
//! The operator character may or may not be followed by a space before its first token — both
//! `(~ mac15c_normal eagle6_normal)` and `(~mac15c_normal eagle6_normal)` ship, so the parser reads
//! exactly one operator character and then splits the rest on whitespace regardless.
//!
//! **Parsing is deterministic; picking is not, and its randomness is the caller's, not this
//! module's.** [`ItemCell::parse`] never rolls a die — it only builds the [`ItemCell`] value.
//! [`ItemCell::resolve`] is the one place a `Choice` becomes a concrete answer, and it takes the
//! random index as an argument (`pick: impl FnMut(usize) -> usize`) rather than reaching for a
//! global RNG, so a corpus test — or a save-compatible replay — can supply a seeded, reproducible
//! source and get the same answer every run.
//!
//! # `ai.txt` — the `label` registry
//!
//! `label` in a per-level table is a `sys_name` into `ai.txt`, which has its own three-column shape
//! (`label`, `type`, `subteam`) and is NOT one of the 18 tables in [`super::tables::LOGIC_TABLES`]
//! (it ships under `Scripts/Spawn/`, not `Scripts/Logic/`). 64 labels, no duplicates. `type` is kept
//! raw ([`AiLabel::kind`]): most are AI-node kinds (`fixed`/`patrol`/`assault`, and their `tech`
//! variants), but some are calls — `randomNPC(4)`, `bus(train01)` — that only make sense to
//! whichever M7 AI-node builder eventually reads them, not to this table reader.

use super::table::{Row, Table, TableError};
use super::tables::{load_table_file, LogicError};
use crate::shell::Assets;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// The 15 columns every shipped `Scripts/Spawn/<level>.txt` shares, in file order.
pub const SPAWN_COLUMNS: [&str; 15] = [
    "people",
    "phase",
    "zone",
    "quantity",
    "label",
    "direction",
    "team",
    "hands",
    "implants",
    "backpack",
    "body",
    "head",
    "knee_left",
    "knee_right",
    "dont.spawn.if.no_space",
];

/// Columns whose cells may carry the `(~ …)` / `(+ …)` micro-language.
pub const ITEM_COLUMNS: [&str; 7] = [
    "hands",
    "implants",
    "backpack",
    "body",
    "head",
    "knee_left",
    "knee_right",
];

/// Which of the three groups a [`SpawnEntry`] belongs to, and therefore which table its `people`
/// name is a `sys_name` into. See the module docs' "Three sections, not one table".
///
/// ⭐ KDR-147 P9 волна 2: serde — кусок `logic_entities` сейва несёт тела целиком
/// ([`crate::level::scene::PopulationPlacement`], проект `2026-09-20-saves-design.md` §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Section {
    /// `people.txt`. The file's default section — entries before the first marker row.
    People,
    /// `tech.txt`.
    Vehicles,
    /// The trader columns of `traders.txt` (a transposed table: a trader is a COLUMN name, not a
    /// row's `sys_name` — see `super::table::Table::parse_transposed`).
    Traders,
}

/// One item-column cell of the micro-language described in the module docs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemCell {
    /// Empty or `-`.
    Empty,
    /// A bare `sys_name` — exactly this item set.
    Fixed(String),
    /// `(~ a b c)`. Each option is `Some(sys_name)`, or `None` for the literal keyword `none`
    /// (only valid here, never inside `(+ …)`). Never empty — [`ItemCell::parse`] rejects `(~)`.
    Choice(Vec<Option<String>>),
    /// `(+ a b c)`. Never empty — [`ItemCell::parse`] rejects `(+)`. `none` never appears in a
    /// shipped `(+ …)` list (measured corpus-wide), so unlike [`ItemCell::Choice`] this has no
    /// slot for it; a future `(+ … none …)` would surface as a real, resolvable "none" item set
    /// reference instead of silently vanishing.
    All(Vec<String>),
}

/// Why an item cell's text did not fit the micro-language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemCellErrorKind {
    /// `(` with no matching `)`.
    Unterminated,
    /// `(<op>)` or `(<op> )` — an operator with no options at all.
    NoOptions,
    /// The character right after `(` is neither `~` nor `+`.
    UnknownOperator(char),
}

impl fmt::Display for ItemCellErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ItemCellErrorKind::Unterminated => write!(formatter, "unterminated '('"),
            ItemCellErrorKind::NoOptions => write!(formatter, "operator with no options"),
            ItemCellErrorKind::UnknownOperator(character) => {
                write!(formatter, "unknown operator {character:?}")
            }
        }
    }
}

impl ItemCell {
    /// Parse one cell. Pure and deterministic — see the module docs on why picking is separate.
    pub fn parse(cell: &str) -> Result<Self, ItemCellErrorKind> {
        let cell = cell.trim();
        if cell.is_empty() || cell == "-" {
            return Ok(ItemCell::Empty);
        }
        let Some(unclosed) = cell.strip_prefix('(') else {
            return Ok(ItemCell::Fixed(cell.to_owned()));
        };
        let inner = unclosed
            .strip_suffix(')')
            .ok_or(ItemCellErrorKind::Unterminated)?
            .trim();
        let mut characters = inner.chars();
        // Exactly one operator character; a space after it is optional in the shipped corpus
        // (`(~ a b)` and `(~a b)` both ship), which is why this reads one `char` rather than
        // splitting on whitespace first.
        let operator = characters.next().ok_or(ItemCellErrorKind::NoOptions)?;
        let options: Vec<&str> = characters.as_str().split_whitespace().collect();
        if options.is_empty() {
            return Err(ItemCellErrorKind::NoOptions);
        }
        match operator {
            '~' => Ok(ItemCell::Choice(
                options
                    .into_iter()
                    .map(|token| (token != "none").then(|| token.to_owned()))
                    .collect(),
            )),
            '+' => Ok(ItemCell::All(
                options.into_iter().map(str::to_owned).collect(),
            )),
            other => Err(ItemCellErrorKind::UnknownOperator(other)),
        }
    }

    /// Turn this cell into concrete item-set names (0, 1, or more), resolving a [`ItemCell::Choice`]
    /// through the caller-supplied `pick`. `pick(len)` must return an index in `0..len`; this is
    /// the module's ONLY source of randomness, and it never calls `pick` for any other variant.
    #[must_use]
    pub fn resolve(&self, pick: &mut impl FnMut(usize) -> usize) -> Vec<String> {
        match self {
            ItemCell::Empty => Vec::new(),
            ItemCell::Fixed(name) => vec![name.clone()],
            ItemCell::All(names) => names.clone(),
            ItemCell::Choice(options) => {
                let index = pick(options.len());
                match options.get(index).cloned().flatten() {
                    Some(name) => vec![name],
                    None => Vec::new(),
                }
            }
        }
    }
}

/// One row of a `Scripts/Spawn/<level>.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnEntry {
    pub section: Section,
    /// `sys_name` into `people.txt`/`tech.txt`/`traders.txt`, per [`Self::section`].
    pub people: String,
    /// Dot-separated campaign phases; empty when the column is blank. Not interpreted here — see
    /// the module docs.
    pub phase: Vec<u32>,
    /// A `.grid` `RegionName` on the same level.
    pub zone: String,
    pub quantity: u32,
    /// `sys_name` into `ai.txt`.
    pub label: String,
    /// Raw clock-face facing spec, kept as shipped.
    pub direction: String,
    /// `enemy`/`civilian`/`player`/`none`, or empty (always empty for [`Section::Traders`]).
    pub team: String,
    pub hands: ItemCell,
    pub implants: ItemCell,
    pub backpack: ItemCell,
    pub body: ItemCell,
    pub head: ItemCell,
    pub knee_left: ItemCell,
    pub knee_right: ItemCell,
    pub dont_spawn_if_no_space: bool,
    /// 1-based record number in the source table, for error messages that point back at the file.
    pub record: usize,
}

/// A parsed `Scripts/Spawn/<level>.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnTable {
    pub level: String,
    pub entries: Vec<SpawnEntry>,
}

/// Why a `Scripts/Spawn/<level>.txt` row could not be turned into a [`SpawnEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnError {
    pub level: String,
    /// 1-based record number, matching [`super::table::Row::number`].
    pub record: usize,
    pub kind: SpawnErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnErrorKind {
    Table(TableError),
    /// A row echoes the header (see the module docs) but its `people` cell names neither
    /// `"vehicles"` nor `"traders"` — an unrecognised THIRD section. Never seen in the shipped
    /// corpus; kept as a hard error rather than silently folding it into `Section::People`, which
    /// would misfile every row after it.
    UnknownSectionMarker(String),
    BadPhase(String),
    BadQuantity(String),
    BadItemCell {
        column: &'static str,
        value: String,
        error: ItemCellErrorKind,
    },
}

impl fmt::Display for SpawnError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.txt record {}: ", self.level, self.record)?;
        match &self.kind {
            SpawnErrorKind::Table(error) => write!(formatter, "{error}"),
            SpawnErrorKind::UnknownSectionMarker(value) => {
                write!(formatter, "unrecognised section marker {value:?}")
            }
            SpawnErrorKind::BadPhase(value) => write!(formatter, "malformed phase {value:?}"),
            SpawnErrorKind::BadQuantity(value) => write!(formatter, "malformed quantity {value:?}"),
            SpawnErrorKind::BadItemCell {
                column,
                value,
                error,
            } => write!(formatter, "column {column:?} cell {value:?}: {error}"),
        }
    }
}

impl Error for SpawnError {}

impl SpawnTable {
    /// Parse one `Scripts/Spawn/<level>.txt`.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, SpawnError> {
        let table = Table::parse(&format!("{level}.txt"), bytes).map_err(|error| SpawnError {
            level: level.to_owned(),
            record: error.record.unwrap_or(0),
            kind: SpawnErrorKind::Table(error),
        })?;
        let mut entries = Vec::with_capacity(table.len());
        let mut section = Section::People;
        for row in table.rows() {
            match section_marker(&row) {
                Some(Ok(next)) => {
                    section = next;
                    continue;
                }
                Some(Err(value)) => {
                    return Err(SpawnError {
                        level: level.to_owned(),
                        record: row.number(),
                        kind: SpawnErrorKind::UnknownSectionMarker(value),
                    })
                }
                None => {}
            }
            entries.push(parse_entry(level, section, row)?);
        }
        Ok(SpawnTable {
            level: level.to_owned(),
            entries,
        })
    }
}

/// Logical archive path of `Scripts/Spawn/<level>.txt`.
#[must_use]
pub fn spawn_table_logical_path(level: &str) -> String {
    format!("Scripts/Spawn/{level}.txt")
}

/// Read and parse one level's spawn table through the asset overlays.
pub fn load_spawn_table(assets: &Assets, level: &str) -> Result<SpawnTable, SpawnFileError> {
    let path = assets.asset(&spawn_table_logical_path(level));
    let bytes = std::fs::read(&path).map_err(|error| SpawnFileError::Read {
        path: path.clone(),
        error,
    })?;
    Ok(SpawnTable::parse(level, &bytes)?)
}

/// Why loading a spawn table failed, including the disk-I/O boundary [`SpawnError`] itself does
/// not cover — the same split `super::tables::LogicError` uses for `Scripts/Logic/` tables.
#[derive(Debug)]
pub enum SpawnFileError {
    Read { path: PathBuf, error: io::Error },
    Parse(SpawnError),
}

impl fmt::Display for SpawnFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpawnFileError::Read { path, error } => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            SpawnFileError::Parse(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for SpawnFileError {}

impl From<SpawnError> for SpawnFileError {
    fn from(error: SpawnError) -> Self {
        SpawnFileError::Parse(error)
    }
}

/// A row whose `phase`/`zone`/`quantity`/`label`/`direction` cells echo the column header is a
/// section marker, not a spawn entry — see the module docs. `Some(Ok(section))` when it is one and
/// names a known section, `Some(Err(value))` when it is one but names an unknown section, `None`
/// when the row is ordinary data.
fn section_marker(row: &Row) -> Option<Result<Section, String>> {
    const ECHOED: [&str; 5] = ["phase", "zone", "quantity", "label", "direction"];
    let echoes = ECHOED.iter().all(|column| row.get(column) == Some(*column));
    if !echoes {
        return None;
    }
    Some(match row.get("people").unwrap_or_default().trim() {
        "vehicles" => Ok(Section::Vehicles),
        "traders" => Ok(Section::Traders),
        other => Err(other.to_owned()),
    })
}

fn parse_entry(level: &str, section: Section, row: Row) -> Result<SpawnEntry, SpawnError> {
    let table_error = |error: TableError| SpawnError {
        level: level.to_owned(),
        record: row.number(),
        kind: SpawnErrorKind::Table(error),
    };
    let people = row
        .required("people")
        .map_err(table_error)?
        .trim()
        .to_owned();
    let phase = parse_phase(
        row.required("phase").map_err(table_error)?,
        level,
        row.number(),
    )?;
    let zone = row.required("zone").map_err(table_error)?.trim().to_owned();
    let quantity = parse_quantity(
        row.required("quantity").map_err(table_error)?,
        level,
        row.number(),
    )?;
    let label = row
        .required("label")
        .map_err(table_error)?
        .trim()
        .to_owned();
    let direction = row
        .required("direction")
        .map_err(table_error)?
        .trim()
        .to_owned();
    let team = row.required("team").map_err(table_error)?.trim().to_owned();
    let item_cell = |column: &'static str| -> Result<ItemCell, SpawnError> {
        let value = row.required(column).map_err(table_error)?;
        ItemCell::parse(value).map_err(|error| SpawnError {
            level: level.to_owned(),
            record: row.number(),
            kind: SpawnErrorKind::BadItemCell {
                column,
                value: value.to_owned(),
                error,
            },
        })
    };
    Ok(SpawnEntry {
        section,
        people,
        phase,
        zone,
        quantity,
        label,
        direction,
        team,
        hands: item_cell("hands")?,
        implants: item_cell("implants")?,
        backpack: item_cell("backpack")?,
        body: item_cell("body")?,
        head: item_cell("head")?,
        knee_left: item_cell("knee_left")?,
        knee_right: item_cell("knee_right")?,
        dont_spawn_if_no_space: row
            .required("dont.spawn.if.no_space")
            .map_err(table_error)?
            .trim()
            == "yes",
        record: row.number(),
    })
}

fn parse_phase(value: &str, level: &str, record: usize) -> Result<Vec<u32>, SpawnError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(Vec::new());
    }
    value
        .split('.')
        .map(|part| {
            part.parse().map_err(|_| SpawnError {
                level: level.to_owned(),
                record,
                kind: SpawnErrorKind::BadPhase(value.to_owned()),
            })
        })
        .collect()
}

fn parse_quantity(value: &str, level: &str, record: usize) -> Result<u32, SpawnError> {
    value.trim().parse().map_err(|_| SpawnError {
        level: level.to_owned(),
        record,
        kind: SpawnErrorKind::BadQuantity(value.to_owned()),
    })
}

/// One row of `Scripts/Spawn/ai.txt` — what a [`SpawnEntry::label`] means for behaviour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiLabel {
    pub label: String,
    /// AI-node kind (`fixed`/`patrol`/`assault`, …) or a call (`randomNPC(4)`, `bus(train01)`).
    /// Kept raw: interpreting it is the AI layer's job (roadmap M7), not this reader's.
    pub kind: String,
    /// Faction group (`police`, `army`, …), or `none`.
    pub subteam: String,
}

/// All of `Scripts/Spawn/ai.txt`.
#[derive(Debug, Clone, Default)]
pub struct AiTable {
    labels: BTreeMap<String, AiLabel>,
}

impl AiTable {
    /// Build from an already-parsed `ai.txt`.
    #[must_use]
    pub fn from_table(table: &Table) -> Self {
        let mut labels = BTreeMap::new();
        for row in table.rows() {
            let Some(label) = row.get("label") else {
                continue;
            };
            labels.insert(
                label.to_owned(),
                AiLabel {
                    label: label.to_owned(),
                    kind: row.get("type").unwrap_or_default().to_owned(),
                    subteam: row.get("subteam").unwrap_or_default().to_owned(),
                },
            );
        }
        AiTable { labels }
    }

    /// Read and parse the shipped table.
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let table = load_table_file(&assets.asset("Scripts/Spawn/ai.txt"), "ai")?;
        Ok(Self::from_table(&table))
    }

    #[must_use]
    pub fn get(&self, label: &str) -> Option<&AiLabel> {
        self.labels.get(label)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.labels.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "people\tphase\tzone\tquantity\tlabel\tdirection\tteam\thands\timplants\t\
backpack\tbody\thead\tknee_left\tknee_right\tdont.spawn.if.no_space";

    fn table(rows: &str) -> String {
        format!("{HEADER}\r\n{rows}")
    }

    #[test]
    fn item_cell_parses_the_four_shapes() {
        assert_eq!(ItemCell::parse("").unwrap(), ItemCell::Empty);
        assert_eq!(ItemCell::parse("-").unwrap(), ItemCell::Empty);
        assert_eq!(
            ItemCell::parse("armor_1").unwrap(),
            ItemCell::Fixed("armor_1".to_owned())
        );
        assert_eq!(
            ItemCell::parse("(~ a b none)").unwrap(),
            ItemCell::Choice(vec![Some("a".to_owned()), Some("b".to_owned()), None])
        );
        assert_eq!(
            ItemCell::parse("(+ a b c)").unwrap(),
            ItemCell::All(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
        );
    }

    #[test]
    fn item_cell_reads_the_operator_with_no_space_after_it() {
        // Shipped shape: `(~mac15c_normal eagle6_normal)`, no space after the `~`.
        assert_eq!(
            ItemCell::parse("(~mac15c_normal eagle6_normal)").unwrap(),
            ItemCell::Choice(vec![
                Some("mac15c_normal".to_owned()),
                Some("eagle6_normal".to_owned())
            ])
        );
    }

    #[test]
    fn item_cell_handles_degenerate_single_option_lists() {
        // Shipped shape: `(+ add_10_ultra)`, exactly one item behind a `+`.
        assert_eq!(
            ItemCell::parse("(+ add_10_ultra)").unwrap(),
            ItemCell::All(vec!["add_10_ultra".to_owned()])
        );
        assert_eq!(
            ItemCell::parse("(~ only_option)").unwrap(),
            ItemCell::Choice(vec![Some("only_option".to_owned())])
        );
    }

    #[test]
    fn item_cell_rejects_an_unterminated_paren() {
        assert_eq!(
            ItemCell::parse("(~ a b"),
            Err(ItemCellErrorKind::Unterminated)
        );
    }

    #[test]
    fn item_cell_rejects_an_operator_with_no_options() {
        assert_eq!(ItemCell::parse("(~)"), Err(ItemCellErrorKind::NoOptions));
        assert_eq!(ItemCell::parse("(~ )"), Err(ItemCellErrorKind::NoOptions));
    }

    #[test]
    fn item_cell_rejects_an_unknown_operator() {
        assert_eq!(
            ItemCell::parse("(? a b)"),
            Err(ItemCellErrorKind::UnknownOperator('?'))
        );
    }

    #[test]
    fn resolve_is_a_pure_function_of_the_cell_and_the_injected_pick() {
        let fixed = ItemCell::Fixed("armor_1".to_owned());
        assert_eq!(
            fixed.resolve(&mut |_| panic!("Fixed must never call pick")),
            ["armor_1"]
        );

        let all = ItemCell::All(vec!["a".to_owned(), "b".to_owned()]);
        assert_eq!(
            all.resolve(&mut |_| panic!("All must never call pick")),
            ["a", "b"]
        );

        let choice = ItemCell::Choice(vec![Some("a".to_owned()), Some("b".to_owned()), None]);
        assert_eq!(
            choice.resolve(&mut |len| {
                assert_eq!(len, 3);
                0
            }),
            ["a"]
        );
        assert_eq!(choice.resolve(&mut |_| 1), ["b"]);
        // Index 2 is the `none` branch: resolving it yields nothing, not an error.
        assert_eq!(choice.resolve(&mut |_| 2), Vec::<String>::new());

        assert_eq!(
            ItemCell::Empty.resolve(&mut |_| panic!("Empty must never call pick")),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_people_section_row_parses_every_column() {
        let text = table(
            "loris\t\tloris1\t1\tss_p\t12\tenemy\tmag31_normal\tauto_medikit\tadd_06_ultra\t\
armor_4\thead_set_2\t-\tgrenade_3\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries.len(), 1);
        let entry = &spawned.entries[0];
        assert_eq!(entry.section, Section::People);
        assert_eq!(entry.people, "loris");
        assert_eq!(
            entry.phase,
            Vec::<u32>::new(),
            "blank phase is an empty list"
        );
        assert_eq!(entry.zone, "loris1");
        assert_eq!(entry.quantity, 1);
        assert_eq!(entry.label, "ss_p");
        assert_eq!(entry.direction, "12");
        assert_eq!(entry.team, "enemy");
        assert_eq!(entry.hands, ItemCell::Fixed("mag31_normal".to_owned()));
        assert_eq!(entry.knee_left, ItemCell::Empty);
        assert_eq!(entry.knee_right, ItemCell::Fixed("grenade_3".to_owned()));
        assert!(!entry.dont_spawn_if_no_space);
    }

    #[test]
    fn a_dotted_phase_list_parses_in_order() {
        let text = table(
            "controller\t0.1.2\tlight_controller\t1\tp_p\t1-12\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries[0].phase, [0, 1, 2]);
    }

    #[test]
    fn dont_spawn_if_no_space_is_true_only_for_the_literal_yes() {
        let text = table(
            "mercenaries\t2.3\tmercenaries\t4\tm_p\t1-12\tenemy\t-\t-\t-\t-\t-\t-\t-\tyes\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert!(spawned.entries[0].dont_spawn_if_no_space);
    }

    #[test]
    fn a_vehicles_marker_switches_the_section_for_the_rows_after_it() {
        let text = table(
            "player\t0\tplayer\t1\tsome_label\t3\tplayer\t-\t-\t-\t-\t-\t-\t-\r\n\
vehicles\tphase\tzone\tquantity\tlabel\tdirection\tteam\t\t\t\t\t\t\t\t\r\n\
patrol_drone\t0.1.2\tpatroldrone\t2\tpt_p\t1-12\tenemy\t\t\t\t\t\t\t\t\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        // The marker row itself must not become an entry: two rows in, one entry out (plus one
        // more after the marker).
        assert_eq!(spawned.entries.len(), 2);
        assert_eq!(spawned.entries[0].section, Section::People);
        assert_eq!(spawned.entries[1].section, Section::Vehicles);
        assert_eq!(spawned.entries[1].people, "patrol_drone");
    }

    #[test]
    fn a_traders_marker_after_a_vehicles_marker_switches_again() {
        let text = table(
            "vehicles\tphase\tzone\tquantity\tlabel\tdirection\tteam\t\t\t\t\t\t\t\t\r\n\
traders\tphase\tzone\tquantity\tlabel\tdirection\t\t\t\t\t\t\t\t\t\r\n\
samlee\t0.1.2.3\tsamlee\t1\tsamlee\t9\t\t\t\t\t\t\t\t\t\r\n",
        );
        let spawned = SpawnTable::parse("china_town", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries.len(), 1);
        assert_eq!(spawned.entries[0].section, Section::Traders);
        assert_eq!(spawned.entries[0].people, "samlee");
        assert_eq!(spawned.entries[0].team, "", "traders never carry a team");
    }

    #[test]
    fn an_unrecognised_section_marker_is_a_hard_error() {
        let text =
            table("mercenaries\tphase\tzone\tquantity\tlabel\tdirection\tteam\t\t\t\t\t\t\t\t\r\n");
        let error = SpawnTable::parse("h_house", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            SpawnErrorKind::UnknownSectionMarker("mercenaries".to_owned())
        );
    }

    #[test]
    fn a_row_that_only_partially_echoes_the_header_is_ordinary_data() {
        // `zone` happens to be a real zone name that is NOT the literal "zone" -- this must not be
        // mistaken for a marker just because `phase` also reads "phase" would be a coincidence.
        let text = table("phase\t3\tzone\t1\tlabel\tdirection\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n");
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries.len(), 1);
        assert_eq!(spawned.entries[0].people, "phase");
    }

    #[test]
    fn a_malformed_item_cell_is_a_spawn_error_naming_its_column() {
        let text = table("loris\t\tloris1\t1\tss_p\t12\tenemy\t(? a b)\t-\t-\t-\t-\t-\t-\r\n");
        let error = SpawnTable::parse("h_house", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            SpawnErrorKind::BadItemCell {
                column: "hands",
                value: "(? a b)".to_owned(),
                error: ItemCellErrorKind::UnknownOperator('?'),
            }
        );
    }

    #[test]
    fn a_malformed_phase_is_a_spawn_error() {
        let text = table("loris\tabc\tloris1\t1\tss_p\t12\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n");
        let error = SpawnTable::parse("h_house", text.as_bytes()).unwrap_err();
        assert_eq!(error.kind, SpawnErrorKind::BadPhase("abc".to_owned()));
    }

    #[test]
    fn ai_table_reads_label_type_and_subteam() {
        let table = Table::parse(
            "ai.txt",
            "label\ttype\tsubteam\r\np_p\tpatrol\tpolice\r\nc4\trandomNPC(4)\tnone\r\n".as_bytes(),
        )
        .expect("parse");
        let ai = AiTable::from_table(&table);
        assert_eq!(ai.len(), 2);
        let entry = ai.get("p_p").expect("p_p");
        assert_eq!(entry.kind, "patrol");
        assert_eq!(entry.subteam, "police");
        assert_eq!(ai.get("c4").unwrap().kind, "randomNPC(4)");
        assert!(ai.get("missing").is_none());
    }
}
