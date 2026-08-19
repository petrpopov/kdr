//! Reader for `Models/<level>.grid` — the tactical hex grid, with movement cost baked in.
//!
//! The file is plain CP1251 text and needs no reconstruction of the original's grid builder: the
//! level editor already solved passability and wrote the answer down. Shape, verified across all
//! 31 shipped grids:
//!
//! ```text
//! Size:57 77                                     <- width height, in hexes
//! HexSize:1.000000
//! {(x y z) (c0 c1 c2 c3 c4 c5) p}                <- one line per hex, width*height of them
//! ...
//! PropsNum=220
//! ---                                            <- one block per property record
//! RegionName:player
//! Joint:0x0
//! DynHeight:0
//! HeightObjName:
//! DynamicManeuverability:0
//! ManObjName:MSGlass_8
//! DynamicManeuverability:0
//! PlaceInfo:0x0
//! SideName:
//! BirthFlags:0x0
//! SubjName:                                      <- five of these, all empty in the whole corpus
//! ```
//!
//! Measured invariants (all 31 files): the hex count is exactly `width * height`; the property
//! block count equals `PropsNum`; every block has the same 15 fields in the same order, with
//! `DynamicManeuverability` appearing twice (once after `HeightObjName`, once after `ManObjName`)
//! and `SubjName` five times.
//!
//! **The `width*height` hexes are in X-MAJOR order, not row-major**: file index `n` is
//! `x * height + y` (all of column 0, top to bottom, then all of column 1, …), NOT `y * width + x`.
//! See [`Grid::index`] for the measurement this rests on. Topology (which hex neighbours which,
//! what an edge cost means, hex↔world conversion) lives in [`super::hex`], deliberately kept out of
//! this reader.
//!
//! **The trailing number of a hex is an index into the property blocks, and `-1` means "none".**
//! No hex on any map references an index at or above `PropsNum`. Three maps (`h_house`, `reactor`,
//! `science`) contain no `-1` at all and instead point their empty space at index 0 — which is
//! why [`Hex::property`] returns an index rather than a resolved block, and why nothing here
//! treats "index 0" as special. See [`GridErrorKind::PropertyIndexOutOfRange`].
//!
//! `ManObjName`/`HeightObjName` name a `.mllev` object placement by its `Name` property
//! (`ManObjName:Door4` ↔ `Name=Door4`), which is how a hex knows which door blocks it.
//! `RegionName` names the spawn zone the `Scripts/Spawn/<level>.txt` tables address.

use mll_core::text::decode_cp1251;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// Directions are stored per hex as six edge costs; this is how many.
pub const EDGES: usize = 6;
/// Every property block carries this many `SubjName` slots (all empty in the shipped corpus).
pub const SUBJECT_SLOTS: usize = 5;

/// One tactical hex: where it is, what leaving it costs in each direction, and which property
/// block (if any) applies to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hex {
    /// Hex centre in world space, the same space level geometry uses.
    pub center: [f32; 3],
    /// Movement cost across each of the six edges, `0..=100`. **`0` is free passage, `100` is a
    /// wall** — measured from the disassembly (`sub_55C3F0`/`sub_55AC80`, a *signed*
    /// `cmp …, 50h; jge reject`, i.e. an edge is blocked once its cost reaches decimal 80) and from
    /// the corpus itself (spawn-zone hexes cluster at `0`; every map's outer rim is solid `100`).
    /// This module only carries the raw numbers; [`super::hex`] is where they get interpreted
    /// (two DIFFERENT thresholds apply, at two different times — see its module doc). An earlier
    /// version of this comment, and of `docs/inventory-game-data.md`, claimed the opposite
    /// (`100` = "normal") — that was backwards.
    pub costs: [i32; EDGES],
    /// Index into [`Grid::properties`], or `None` for the `-1` ("no properties") marker.
    pub property: Option<usize>,
}

/// One property block: what sits on the hexes that reference it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HexProperty {
    /// Spawn-zone name addressed by `Scripts/Spawn/<level>.txt`, empty when the block names none.
    pub region_name: String,
    /// `Joint:0x…` — raw, unread by this port so far.
    pub joint: u32,
    /// `DynHeight` flag and the object whose height changes with it (a lift floor: `lift1`).
    pub dynamic_height: bool,
    /// Lower-cased, like the original: `sub_532750` runs `tolower` over every character of this
    /// field and of [`Self::maneuver_object_name`] right after reading them, so object lookup is
    /// case-insensitive by construction.
    pub height_object_name: String,
    /// The `DynamicManeuverability` that follows `HeightObjName`.
    pub height_dynamic_maneuverability: i32,
    /// `.mllev` object placement (by its `Name` property) that governs passage over these hexes.
    /// Lower-cased for the same reason as [`Self::height_object_name`].
    pub maneuver_object_name: String,
    /// The `DynamicManeuverability` that follows `ManObjName` — set when the object can open or
    /// otherwise change what it blocks (a door: `1`).
    pub maneuver_dynamic_maneuverability: i32,
    pub place_info: u32,
    pub side_name: String,
    pub birth_flags: u32,
    /// Five `SubjName` slots; empty everywhere in the shipped corpus.
    pub subject_names: [String; SUBJECT_SLOTS],
}

/// A parsed `.grid` file.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub level: String,
    pub width: usize,
    pub height: usize,
    /// `HexSize` — the grid's hex pitch, `1.0` on every shipped map.
    pub hex_size: f32,
    /// `width * height` hexes in file order.
    pub hexes: Vec<Hex>,
    pub properties: Vec<HexProperty>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridError {
    pub level: String,
    /// 1-based physical line, when the fault belongs to one.
    pub line: Option<usize>,
    pub kind: GridErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridErrorKind {
    MissingHeader { expected: &'static str },
    Malformed { what: &'static str },
    HexCountMismatch { expected: usize, found: usize },
    PropertyCountMismatch { expected: usize, found: usize },
    PropertyIndexOutOfRange { index: i32, properties: usize },
    UnknownPropertyField { field: String },
}

impl fmt::Display for GridError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.grid", self.level)?;
        if let Some(line) = self.line {
            write!(formatter, " line {line}")?;
        }
        write!(formatter, ": ")?;
        match &self.kind {
            GridErrorKind::MissingHeader { expected } => write!(formatter, "expected {expected}"),
            GridErrorKind::Malformed { what } => write!(formatter, "malformed {what}"),
            GridErrorKind::HexCountMismatch { expected, found } => write!(
                formatter,
                "Size declares {expected} hexes but the file holds {found}"
            ),
            GridErrorKind::PropertyCountMismatch { expected, found } => write!(
                formatter,
                "PropsNum declares {expected} property blocks but the file holds {found}"
            ),
            GridErrorKind::PropertyIndexOutOfRange { index, properties } => {
                write!(formatter, "hex references property {index} of {properties}")
            }
            GridErrorKind::UnknownPropertyField { field } => {
                write!(formatter, "unknown property field {field:?}")
            }
        }
    }
}

impl Error for GridError {}

impl Grid {
    /// Parse one `.grid` file.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, GridError> {
        Parser {
            level,
            line: 0,
            lines: decode_cp1251(bytes)
                .split('\n')
                .map(|line| line.trim_end_matches('\r').to_owned())
                .collect(),
        }
        .parse()
    }

    /// File index of grid coordinates `(x, y)`, or `None` when either is out of range.
    ///
    /// **The file is X-MAJOR, not row-major**: `n = x * height + y`. Measured directly, not
    /// assumed — on `h_house.grid` (`Size:57 77`), file record 77 (`{(1.0 0.0 …`) starts a new
    /// column right after record 76 (`{(0.0 65.8 …`, the LAST hex of column 0), which only makes
    /// sense if the 77 (`= height`) records of one column all come before the next column starts.
    /// A previous version of this method (and its doc comment) assumed row-major `y*width+x` and
    /// was silently wrong on every grid where `width != height`; see the test below for the
    /// specific 57×77 case and `logic_hex.rs` for the corpus-wide check.
    ///
    /// (The ORIGINAL keeps its in-memory copy laid out differently, `index = x + y*width`
    /// — `sub_532750` — but that only matters to a hypothetical byte-exact replay of the loader's
    /// own memory, not to this file format, which is all this reader ever sees.)
    #[must_use]
    pub fn index(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width && y < self.height).then(|| x * self.height + y)
    }

    /// Hex at grid coordinates `(x, y)` — see [`Self::index`] for the file's ordering.
    #[must_use]
    pub fn hex(&self, x: usize, y: usize) -> Option<&Hex> {
        self.index(x, y).map(|at| &self.hexes[at])
    }

    /// Inverse of [`Self::index`]: the grid coordinates of file index `n`. `None` when `n` is past
    /// the end of [`Self::hexes`] (or, defensively, when `height` is `0` — never shipped, since
    /// `hexes.len() == width * height` would then be `0` too and no valid `n` could reach here).
    #[must_use]
    pub fn coords(&self, index: usize) -> Option<(usize, usize)> {
        (self.height != 0 && index < self.hexes.len())
            .then(|| (index / self.height, index % self.height))
    }

    /// Property block a hex points at, if any.
    #[must_use]
    pub fn property_of(&self, hex: &Hex) -> Option<&HexProperty> {
        hex.property.map(|index| &self.properties[index])
    }

    /// Named spawn zones → the hexes belonging to each, as [`Self::hexes`] FILE INDICES (in file
    /// order, not sorted by anything spatial). Use [`Self::coords`] on a returned index to recover
    /// its `(x, y)` — this method's own contract is unchanged by the `Self::hex`/`Self::index`
    /// x-major fix, since it never went through row/column math in the first place.
    ///
    /// A zone name can be carried by SEVERAL property blocks (`h_house` has two `player` blocks),
    /// so this collects by name rather than assuming one block per zone.
    #[must_use]
    pub fn regions(&self) -> BTreeMap<&str, Vec<usize>> {
        let mut regions: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, hex) in self.hexes.iter().enumerate() {
            let Some(property) = self.property_of(hex) else {
                continue;
            };
            if property.region_name.is_empty() {
                continue;
            }
            regions
                .entry(property.region_name.as_str())
                .or_default()
                .push(at);
        }
        regions
    }

    /// ⭐ Task D1: the grid coordinates a SCRIPT means when it writes a name instead of a pair of
    /// numbers — `runz(player,hacker_leave)`, `walkz(max,max_stepaside)`.
    ///
    /// `[ПСК]` `sub_633720`, `PoL::MovePersonAct`'s own zone resolver, walks the level's cell array
    /// from `grid[20]` to `grid[24]` in steps of 56 bytes, takes each cell's name out of the
    /// 48-byte property records (`*(grid+32) + 48 * cell[+16]`), compares it to the act's stored
    /// string, and on the first match splits the cell's ordinal:
    ///
    /// ```text
    /// v9 = (cell - begin);  a2[1] = v9 / 56 / width;  *a2 = v9 / 56 % width;
    /// ```
    ///
    /// so `y = index / width`, `x = index % width` — the array the original scans is laid out
    /// `x + y*width` (`[ПСК]` `sub_532750`'s reader loop stores each record at
    /// `base + 56 * (v23 + v141 * width)` with `v23` the OUTER index over `width` and `v141` the
    /// inner one over `height`). ⇒ **the first match is the one with the smallest `y`, and among
    /// those the smallest `x`.**
    ///
    /// ⚠️ **That is NOT the order this file is written in.** The `.grid` FILE is x-major — record
    /// `n` is `(x, y) = (n / height, n % height)` ([`Self::index`]) — so scanning
    /// [`Self::hexes`] in its own order and taking the first hit would answer a different cell of
    /// the same zone whenever the zone spans more than one column. `[ДАН]` measured on
    /// `h_house.grid`: `hacker_leave` covers two cells and both orders agree, `cyberspider` covers
    /// 22 and they do not. This walks the ORIGINAL's order, row by row.
    ///
    /// The comparison is exact and case-sensitive, as `char_traits<char>::compare` after an equal
    /// `size()` is; `None` is the original's own "name not found" (`return 0`), on which the act
    /// finishes without moving anybody and without a diagnostic.
    #[must_use]
    pub fn named_cell(&self, name: &str) -> Option<(usize, usize)> {
        (0..self.height).find_map(|y| {
            (0..self.width)
                .find(|&x| {
                    self.hex(x, y)
                        .and_then(|hex| self.property_of(hex))
                        .is_some_and(|property| property.region_name == name)
                })
                .map(|x| (x, y))
        })
    }
}

struct Parser<'a> {
    level: &'a str,
    lines: Vec<String>,
    line: usize,
}

impl Parser<'_> {
    fn parse(mut self) -> Result<Grid, GridError> {
        let (width, height) = self.header_size()?;
        let hex_size = self.header_hex_size()?;
        let hexes = self.hexes()?;
        if hexes.len() != width * height {
            return Err(self.error(
                None,
                GridErrorKind::HexCountMismatch {
                    expected: width * height,
                    found: hexes.len(),
                },
            ));
        }
        let properties = self.properties()?;
        let mut grid = Grid {
            level: self.level.to_owned(),
            width,
            height,
            hex_size,
            hexes,
            properties,
        };
        // Resolve after both halves are read: an index is only meaningful against the real block
        // count, and an out-of-range one is a hard error rather than a silently dropped hex.
        for (at, hex) in grid.hexes.iter_mut().enumerate() {
            let raw = hex.property.map_or(-1, |value| value as i32);
            if raw < 0 {
                hex.property = None;
            } else if (raw as usize) < grid.properties.len() {
                hex.property = Some(raw as usize);
            } else {
                return Err(GridError {
                    level: self.level.to_owned(),
                    line: Some(at + 3),
                    kind: GridErrorKind::PropertyIndexOutOfRange {
                        index: raw,
                        properties: grid.properties.len(),
                    },
                });
            }
        }
        Ok(grid)
    }

    fn header_size(&mut self) -> Result<(usize, usize), GridError> {
        let line = self.next_line().ok_or_else(|| {
            self.error(
                None,
                GridErrorKind::MissingHeader {
                    expected: "Size:W H",
                },
            )
        })?;
        let rest = line.strip_prefix("Size:").ok_or_else(|| {
            self.error(
                Some(self.line),
                GridErrorKind::MissingHeader {
                    expected: "Size:W H",
                },
            )
        })?;
        let mut parts = rest.split_whitespace();
        let width = parts.next().and_then(|value| value.parse().ok());
        let height = parts.next().and_then(|value| value.parse().ok());
        match (width, height) {
            (Some(width), Some(height)) => Ok((width, height)),
            _ => Err(self.error(
                Some(self.line),
                GridErrorKind::Malformed {
                    what: "Size header",
                },
            )),
        }
    }

    fn header_hex_size(&mut self) -> Result<f32, GridError> {
        let line = self.next_line().ok_or_else(|| {
            self.error(
                None,
                GridErrorKind::MissingHeader {
                    expected: "HexSize:<f>",
                },
            )
        })?;
        line.strip_prefix("HexSize:")
            .and_then(|value| value.trim().parse().ok())
            .ok_or_else(|| {
                self.error(
                    Some(self.line),
                    GridErrorKind::Malformed {
                        what: "HexSize header",
                    },
                )
            })
    }

    /// Reads `{(x y z) (c0 … c5) p}` lines until something else appears.
    fn hexes(&mut self) -> Result<Vec<Hex>, GridError> {
        let mut hexes = Vec::new();
        while self
            .lines
            .get(self.line)
            .is_some_and(|line| line.starts_with('{'))
        {
            let line = self.next_line().unwrap_or_default();
            hexes.push(self.parse_hex(&line)?);
        }
        Ok(hexes)
    }

    fn parse_hex(&self, line: &str) -> Result<Hex, GridError> {
        let malformed = || {
            self.error(
                Some(self.line),
                GridErrorKind::Malformed { what: "hex record" },
            )
        };
        let body = line
            .trim()
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
            .ok_or_else(malformed)?;
        let (centre, rest) = split_parens(body).ok_or_else(malformed)?;
        let (costs, rest) = split_parens(rest).ok_or_else(malformed)?;

        let mut center = [0.0f32; 3];
        let mut values = centre.split_whitespace();
        for slot in &mut center {
            *slot = values
                .next()
                .and_then(|value| value.parse().ok())
                .ok_or_else(malformed)?;
        }
        if values.next().is_some() {
            return Err(malformed());
        }

        let mut edge_costs = [0i32; EDGES];
        let mut values = costs.split_whitespace();
        for slot in &mut edge_costs {
            *slot = values
                .next()
                .and_then(|value| value.parse().ok())
                .ok_or_else(malformed)?;
        }
        if values.next().is_some() {
            return Err(malformed());
        }

        let index: i32 = rest.trim().parse().map_err(|_| malformed())?;
        Ok(Hex {
            center,
            costs: edge_costs,
            // Stashed as-is; `parse` resolves it against the real block count below.
            property: (index >= 0).then_some(index as usize),
        })
    }

    fn properties(&mut self) -> Result<Vec<HexProperty>, GridError> {
        let line = self.next_line().ok_or_else(|| {
            self.error(
                None,
                GridErrorKind::MissingHeader {
                    expected: "PropsNum=<n>",
                },
            )
        })?;
        let declared: usize = line
            .strip_prefix("PropsNum=")
            .and_then(|value| value.trim().parse().ok())
            .ok_or_else(|| {
                self.error(
                    Some(self.line),
                    GridErrorKind::Malformed {
                        what: "PropsNum header",
                    },
                )
            })?;

        let mut properties = Vec::with_capacity(declared);
        let mut current: Option<HexProperty> = None;
        let mut maneuverability_seen = 0usize;
        let mut subjects_seen = 0usize;
        while let Some(line) = self.next_line() {
            let line = line.trim().to_owned();
            if line.is_empty() {
                continue;
            }
            if line == "---" {
                if let Some(property) = current.take() {
                    properties.push(property);
                }
                current = Some(HexProperty::default());
                maneuverability_seen = 0;
                subjects_seen = 0;
                continue;
            }
            let Some(property) = current.as_mut() else {
                continue; // text before the first separator: nothing in the corpus, ignore
            };
            let (field, value) = line.split_once(':').ok_or_else(|| {
                self.error(
                    Some(self.line),
                    GridErrorKind::Malformed {
                        what: "property field",
                    },
                )
            })?;
            let value = value.trim();
            match field {
                "RegionName" => property.region_name = value.to_owned(),
                "Joint" => property.joint = parse_hex_u32(value),
                "DynHeight" => property.dynamic_height = value != "0",
                // Both object names are lower-cased on read, exactly as `sub_532750` does with
                // its `tolower` loop — a C-locale `tolower`, hence ASCII-only.
                "HeightObjName" => property.height_object_name = value.to_ascii_lowercase(),
                "ManObjName" => property.maneuver_object_name = value.to_ascii_lowercase(),
                // The two `DynamicManeuverability` fields are told apart by position: the first
                // belongs to HeightObjName, the second to ManObjName. Every shipped block has
                // both, in that order.
                "DynamicManeuverability" => {
                    let parsed = value.parse().unwrap_or(0);
                    if maneuverability_seen == 0 {
                        property.height_dynamic_maneuverability = parsed;
                    } else {
                        property.maneuver_dynamic_maneuverability = parsed;
                    }
                    maneuverability_seen += 1;
                }
                "PlaceInfo" => property.place_info = parse_hex_u32(value),
                "SideName" => property.side_name = value.to_owned(),
                "BirthFlags" => property.birth_flags = parse_hex_u32(value),
                "SubjName" => {
                    if subjects_seen < SUBJECT_SLOTS {
                        property.subject_names[subjects_seen] = value.to_owned();
                    }
                    subjects_seen += 1;
                }
                other => {
                    return Err(self.error(
                        Some(self.line),
                        GridErrorKind::UnknownPropertyField {
                            field: other.to_owned(),
                        },
                    ))
                }
            }
        }
        if let Some(property) = current.take() {
            properties.push(property);
        }
        if properties.len() != declared {
            return Err(self.error(
                None,
                GridErrorKind::PropertyCountMismatch {
                    expected: declared,
                    found: properties.len(),
                },
            ));
        }
        Ok(properties)
    }

    fn next_line(&mut self) -> Option<String> {
        let line = self.lines.get(self.line)?.clone();
        self.line += 1;
        Some(line)
    }

    fn error(&self, line: Option<usize>, kind: GridErrorKind) -> GridError {
        GridError {
            level: self.level.to_owned(),
            line,
            kind,
        }
    }
}

/// `"(a b c) rest"` → `("a b c", "rest")`.
fn split_parens(text: &str) -> Option<(&str, &str)> {
    let start = text.find('(')?;
    let end = text[start..].find(')')? + start;
    Some((&text[start + 1..end], &text[end + 1..]))
}

/// `0x1F` / `31` → 31; anything else → 0, matching a C `strtoul` that simply finds no digits.
fn parse_hex_u32(value: &str) -> u32 {
    let value = value.trim();
    value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .map_or_else(
            || value.parse().unwrap_or(0),
            |digits| u32::from_str_radix(digits, 16).unwrap_or(0),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = "\
---\r
RegionName:player\r
Joint:0x2\r
DynHeight:1\r
HeightObjName:lift1\r
DynamicManeuverability:3\r
ManObjName:Door4\r
DynamicManeuverability:1\r
PlaceInfo:0x10\r
SideName:enemy\r
BirthFlags:0x4\r
SubjName:\r
SubjName:\r
SubjName:\r
SubjName:\r
SubjName:\r
";

    fn grid(text: &str) -> Grid {
        Grid::parse("test", text.as_bytes()).expect("parse")
    }

    fn minimal() -> String {
        format!(
            "Size:2 1\r\n\
             HexSize:1.000000\r\n\
             {{(0.000000 0.000000 0.000000) (100 100 100 100 100 100) 0}}\r\n\
             {{(0.500000 0.866025 0.149963) (100 90 80 70 60 50) -1}}\r\n\
             PropsNum=1\r\n{BLOCK}"
        )
    }

    #[test]
    fn reads_the_header_hexes_and_properties() {
        let grid = grid(&minimal());
        assert_eq!((grid.width, grid.height), (2, 1));
        assert_eq!(grid.hex_size, 1.0);
        assert_eq!(grid.hexes.len(), 2);
        assert_eq!(grid.properties.len(), 1);
        let first = grid.hex(0, 0).expect("hex");
        assert_eq!(first.center, [0.0, 0.0, 0.0]);
        assert_eq!(first.costs, [100; EDGES]);
        assert_eq!(first.property, Some(0));
        let second = grid.hex(1, 0).expect("hex");
        assert_eq!(second.costs, [100, 90, 80, 70, 60, 50]);
        assert_eq!(second.property, None, "-1 means no property block");
    }

    #[test]
    fn reads_every_field_of_a_property_block() {
        let grid = grid(&minimal());
        let property = &grid.properties[0];
        assert_eq!(property.region_name, "player");
        assert_eq!(property.joint, 2);
        assert!(property.dynamic_height);
        assert_eq!(property.height_object_name, "lift1");
        // Lower-cased on read, matching `sub_532750`'s tolower loop.
        assert_eq!(property.maneuver_object_name, "door4");
        assert_eq!(property.place_info, 0x10);
        assert_eq!(property.side_name, "enemy");
        assert_eq!(property.birth_flags, 4);
        assert!(property.subject_names.iter().all(String::is_empty));
    }

    #[test]
    fn the_two_dynamic_maneuverability_fields_are_told_apart_by_position() {
        // The first belongs to HeightObjName, the second to ManObjName. Collapsing them would
        // make a lift look like a door and vice versa.
        let grid = grid(&minimal());
        let property = &grid.properties[0];
        assert_eq!(property.height_dynamic_maneuverability, 3);
        assert_eq!(property.maneuver_dynamic_maneuverability, 1);
    }

    #[test]
    fn a_hex_count_that_disagrees_with_the_size_header_is_an_error() {
        let text = "Size:3 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) -1}\r\nPropsNum=0\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::HexCountMismatch {
                expected: 3,
                found: 1
            }
        );
    }

    #[test]
    fn a_property_count_that_disagrees_with_propsnum_is_an_error() {
        let text = format!(
            "Size:1 1\r\nHexSize:1.0\r\n{{(0 0 0) (1 1 1 1 1 1) -1}}\r\nPropsNum=2\r\n{BLOCK}"
        );
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::PropertyCountMismatch {
                expected: 2,
                found: 1
            }
        );
    }

    #[test]
    fn a_hex_pointing_past_the_property_blocks_is_an_error() {
        let text = "Size:1 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) 7}\r\nPropsNum=0\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::PropertyIndexOutOfRange {
                index: 7,
                properties: 0
            }
        );
    }

    #[test]
    fn an_unknown_property_field_is_an_error_not_a_shrug() {
        let text = "Size:1 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) -1}\r\nPropsNum=1\r\n\
                    ---\r\nRegionName:x\r\nSomethingElse:1\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::UnknownPropertyField {
                field: "SomethingElse".to_owned()
            }
        );
    }

    #[test]
    fn regions_collect_every_hex_of_a_zone_across_several_blocks() {
        // h_house really does carry two separate `player` blocks.
        let text = format!(
            "Size:3 1\r\nHexSize:1.0\r\n\
             {{(0 0 0) (1 1 1 1 1 1) 0}}\r\n\
             {{(1 0 0) (1 1 1 1 1 1) 1}}\r\n\
             {{(2 0 0) (1 1 1 1 1 1) -1}}\r\n\
             PropsNum=2\r\n{BLOCK}{BLOCK}"
        );
        let grid = grid(&text);
        let regions = grid.regions();
        assert_eq!(regions.get("player"), Some(&vec![0, 1]));
        assert_eq!(regions.len(), 1, "unnamed blocks are not zones");
    }

    /// ⭐ D1: `sub_633720` takes the first cell in the ORIGINAL's storage order (`x + y*width`),
    /// which on an x-major FILE is not the first record of the file.
    ///
    /// The grid below is 2 wide and 2 tall, and the zone covers `(1, 0)` and `(0, 1)`. In file
    /// order (column by column) `(0, 1)` comes first — record 1 against record 2; in the original's
    /// order `(1, 0)` does, because its `y` is smaller. The answer must be `(1, 0)`.
    #[test]
    fn a_named_cell_is_the_first_in_the_originals_row_major_order() {
        let text = format!(
            "Size:2 2\r\nHexSize:1.0\r\n\
             {{(0 0 0) (1 1 1 1 1 1) -1}}\r\n\
             {{(0 1 0) (1 1 1 1 1 1) 0}}\r\n\
             {{(1 0 0) (1 1 1 1 1 1) 0}}\r\n\
             {{(1 1 0) (1 1 1 1 1 1) -1}}\r\n\
             PropsNum=1\r\n{BLOCK}"
        );
        let grid = grid(&text);
        assert_eq!(
            grid.regions().get("player"),
            Some(&vec![1, 2]),
            "the FILE order is x-major: record 1 is (0,1) and record 2 is (1,0)"
        );
        assert_eq!(
            grid.named_cell("player"),
            Some((1, 0)),
            "sub_633720 scans `x + y*width`, so the smaller y wins over the smaller x"
        );
        assert_eq!(
            grid.named_cell("nobody"),
            None,
            "an unknown name resolves to nothing"
        );
    }

    #[test]
    fn a_malformed_hex_line_is_an_error() {
        let text = "Size:1 1\r\nHexSize:1.0\r\n{(0 0) (1 1 1 1 1 1) -1}\r\nPropsNum=0\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(error.kind, GridErrorKind::Malformed { what: "hex record" });
    }

    #[test]
    fn cp1251_region_names_decode() {
        let bytes: Vec<u8> = {
            let head = b"Size:1 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) 0}\r\nPropsNum=1\r\n---\r\nRegionName:".to_vec();
            let mut bytes = head;
            bytes.extend_from_slice(&[0xC7, 0xEE, 0xED, 0xE0]); // "Зона"
            bytes.extend_from_slice(b"\r\n");
            bytes
        };
        let grid = Grid::parse("test", &bytes).expect("parse");
        assert_eq!(grid.properties[0].region_name, "Зона");
    }
}
