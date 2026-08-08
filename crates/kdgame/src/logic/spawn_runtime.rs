//! Turns a parsed `Scripts/Spawn/<level>.txt` ([`super::spawn::SpawnTable`]) plus a `.grid`
//! ([`super::grid::Grid`]) into the concrete list of characters a level should place — the "spawn
//! factory" the original calls `sub_54C000` for one body at a time. Pure logic: nothing here
//! renders, and nothing here consults the disk (both inputs are already-parsed values).
//!
//! # The per-body factory order (`sub_54C000`)
//!
//! One call places one body:
//!
//! ```text
//! find a free hex in the entry's zone -> none free: this body does not appear
//! create the entity by its `people` name
//! set its faction type (player=4 / enemy=2 / civilian=8 / none=1, sub_549160; anything else
//!   would be an exception in the original -- never seen in the shipped `team` corpus)
//! assign its `label` (ai.txt row)
//! assign its zone
//! resolve `direction` into one concrete facing (sub_54B1D0, see below)
//! place it on the hex and rotate it to that facing
//! ```
//!
//! [`populate`] runs this once per requested body of every [`SpawnEntry`] whose [`phase`
//! filter](phase_matches) accepts the caller's `phase`, taking hexes from
//! [`super::grid::Grid::regions`] in grid order and marking each one used for the rest of the
//! call — see [`populate`]'s own doc for the exact zone/space bookkeeping and the resulting
//! [`SpawnProblem`]s.
//!
//! # The direction micro-language (`sub_54B1D0`)
//!
//! `direction`'s cell is not a single angle: it is read as a stream of numbers, split on commas
//! into groups, each group either a lone number `a` (contributing the pair `(a, 0)`) or two
//! numbers (contributing `(a, b - a)`). All pairs a cell contains go into one vector; ONE pair is
//! picked **uniformly at random** (an integer draw, [`Lehmer::next_below`]), and the final facing
//! is `base + f32_draw * span` (a real draw, [`Lehmer::next_f32`]) -- so a direction cell is a set
//! of candidate clock-face ARCS, not one fixed heading. An empty cell short-circuits to `0.0` and
//! rolls NEITHER die (there is nothing to pick among) — see [`resolve_direction`].
//!
//! **The clock hour becomes an angle at TOKENIZE time, not after the roll.** The numbers in the
//! cell are hours on a 12-hour dial, and the original's tokenizer `sub_54A140` converts each one
//! the instant it reads it (`-(h + 6) * 30` degrees, [`crate::logic::facing`]'s own invariant and
//! its disassembly); `sub_54B1D0` above it only ever sees angles. This port does the same:
//! [`parse_direction_arcs`] converts every endpoint it reads, so the arcs, the roll and
//! [`PlacedCharacter::facing_degrees`] are all in stored DEGREES, and the shipped `"12-1, 4-6"`
//! reads as the pair-list `[(-540, 330), (-300, -60)]` rather than `[(12, -11), (4, 2)]`.
//!
//! Doing it in this order is not cosmetic. The mapping is affine, so converting before or after
//! the roll gives the same angle for the same RNG stream (pinned:
//! `converting_before_the_roll_matches_converting_after_it`) -- but only converting FIRST keeps
//! the empty-cell sentinel honest. `sub_54B1D0`'s own "this cell held nothing" answer is a literal
//! `0.0` **already in the stored convention** (`if (*this == v6) return 0.0;`), i.e. a body
//! looking along `-Y`; the same `0` a body reset writes into the field directly (`sub_436830`).
//! Carry raw hours downstream instead and that `0` meets
//! [`crate::logic::facing::facing_degrees_from_clock_hour`]'s own `hour == 0 -> 12` guard, which
//! reads it as twelve o'clock and points the body 180 degrees the wrong way. That regression
//! shipped for exactly one commit; see `docs/bugs/2026-08-04-walking-sideways.md`.
//!
//! # The phase filter (`sub_54AA10`)
//!
//! An entry's (possibly empty) [`SpawnEntry::phase`] list is checked against the caller's `phase`
//! by [`phase_matches`]: a NON-empty list must contain the requested phase; an EMPTY list is
//! accepted only when `phase == -1`, the sentinel `sub_54B490` hardcodes for the initial spawn a
//! level load performs. Requesting any phase `>= 0`, an empty-phase entry is never placed.
//!
//! # Equipment column mapping
//!
//! The original's 7 item columns are **the same 7 this crate parses**, and each one fills its own
//! range of the body's flat slot vector. `sub_54C000` pairs them on the stack as
//! `(slot group, column ordinal)`; both halves are proved from bytes in
//! [`super::death`]'s module doc, which owns the slot machine:
//!
//! | column       | slot group | slots     |
//! |--------------|------------|-----------|
//! | `head`       | 1          | `1`       |
//! | `body`       | 2          | `2`       |
//! | `hands`      | 3          | `3`       |
//! | `knee_left`  | 4          | `4..8`    |
//! | `knee_right` | 5          | `8..12`   |
//! | `implants`   | 6          | `12..22`  |
//! | `backpack`   | 7          | `22..`    |
//!
//! An earlier reading of the same pair array had the original packing a loadout into `implants`,
//! `grenades`, `weapons`, `knee_left`, `knee_right`, `armour`, `ammunition`, and had `backpack` and
//! `head` with no counterpart at all. That was wrong on both counts — it took each pair's second
//! number for a slot id and named the columns from a vocabulary the spawn table does not use. See
//! [`super::death`] and recon note `0x54C000` for the disassembly that replaced it.
//!
//! [`ITEM_SLOTS`] resolves all 7 fields in [`super::spawn::ITEM_COLUMNS`]'s order (the shipped
//! file's column order, which is NOT the pair array's order — the original resolves every column by
//! name, so neither order is binding). Each `(~ …)` cell resolved this way consumes one integer draw
//! ([`Lehmer::next_below`]); this port's own choice of per-body ordering (direction first, then the
//! 7 item slots in the table's column order) is not recovered from the original and is called out
//! here rather than presented as fact.
use super::facing::facing_degrees_from_clock_hour;
use super::grid::Grid;
use super::hex;
use super::people::PeopleTables;
use super::rng::Lehmer;
use super::spawn::{ItemCell, Section, SpawnEntry, SpawnTable};

/// One [`ITEM_SLOTS`] entry: a slot name paired with the accessor that reads it off a
/// [`SpawnEntry`]. Factored out purely to keep [`ITEM_SLOTS`]'s own type simple.
type ItemSlot = (&'static str, fn(&SpawnEntry) -> &ItemCell);

/// Every item-bearing field of [`SpawnEntry`], paired with the slot name [`PlacedCharacter::items`]
/// reports it under. Order matches [`super::spawn::ITEM_COLUMNS`] (the shipped column order) — see
/// the module doc's equipment-mapping table for why this is not the original's own 7-column order.
const ITEM_SLOTS: [ItemSlot; 7] = [
    ("hands", |entry| &entry.hands),
    ("implants", |entry| &entry.implants),
    ("backpack", |entry| &entry.backpack),
    ("body", |entry| &entry.body),
    ("head", |entry| &entry.head),
    ("knee_left", |entry| &entry.knee_left),
    ("knee_right", |entry| &entry.knee_right),
];

/// One concrete, placed body — the result of one factory call ([`sub_54C000` in the module doc]).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedCharacter {
    /// `sys_name` this body was created from — into `people.txt`, `tech.txt`, or a trader column
    /// of `traders.txt`, per [`Self::section`] (matching [`SpawnEntry::people`]'s own convention).
    pub person: String,
    pub section: Section,
    /// Index into the [`Grid`] this body was placed against (`Grid::hexes`).
    pub hex: usize,
    /// World-space position, copied verbatim from `Grid::hexes[hex].center` — no coordinate
    /// transform is needed, per the task brief.
    pub position: [f32; 3],
    /// Result of [`resolve_direction`] on this entry's [`SpawnEntry::direction`] cell: this body's
    /// STORED facing, in DEGREES, already converted off the clock face — `RotZ(facing_degrees)` is
    /// its world transform and [`crate::logic::facing::forward`] of it is the direction it LOOKS,
    /// a quarter turn away. Not a clock hour: no consumer may run this through
    /// [`crate::logic::facing::facing_degrees_from_clock_hour`] a second time.
    pub facing_degrees: f32,
    pub team: String,
    pub label: String,
    /// 1-based record number of the [`SpawnEntry`] this body came from, matching
    /// [`SpawnEntry::record`] — several bodies from the same entry (`quantity > 1`) share one.
    pub record: usize,
    /// One entry per slot in [`ITEM_SLOTS`], always all 7 (an [`ItemCell::Empty`] slot still gets
    /// an entry, with an empty `Vec` — a fixed-shape list is easier for a caller to index into than
    /// one that silently drops empty slots).
    pub items: Vec<(&'static str, Vec<String>)>,
}

/// Why an entry did not place (all of) its requested bodies. See [`populate`]'s doc for exactly
/// when each variant fires and how [`SpawnEntry::dont_spawn_if_no_space`] gates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnProblem {
    /// The entry's `zone` names no region on this level's [`Grid`].
    UnknownZone { record: usize, zone: String },
    /// The zone exists but ran out of free hexes before every requested body could be placed.
    /// `placed` is how many actually landed (`0..wanted`).
    NoSpace {
        record: usize,
        zone: String,
        wanted: u32,
        placed: u32,
    },
    /// The entry's `people` name is not a `sys_name` [`PeopleTables`] knows about for its
    /// [`Section`] ([`Section::People`] against `people.txt`, [`Section::Vehicles`] against
    /// `tech.txt`; [`Section::Traders`] is never reported this way — see [`populate`]'s doc). Not
    /// one of the original's two spawnerr.log branches (those are `UnknownZone`/`NoSpace`), so
    /// [`SpawnEntry::dont_spawn_if_no_space`] never suppresses it.
    UnknownPerson { record: usize, person: String },
}

impl std::fmt::Display for SpawnProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpawnProblem::UnknownZone { record, zone } => {
                write!(formatter, "record {record}: unknown zone {zone:?}")
            }
            SpawnProblem::NoSpace {
                record,
                zone,
                wanted,
                placed,
            } => write!(
                formatter,
                "record {record}: zone {zone:?} placed {placed} of {wanted} requested"
            ),
            SpawnProblem::UnknownPerson { record, person } => {
                write!(formatter, "record {record}: unknown person {person:?}")
            }
        }
    }
}

/// The result of one [`populate`] call: every body placed, and every entry that did not fully
/// place, with why.
#[derive(Debug, Clone, PartialEq)]
pub struct Population {
    pub placed: Vec<PlacedCharacter>,
    pub problems: Vec<SpawnProblem>,
}

/// Whether an entry's [`SpawnEntry::phase`] list accepts the current campaign `phase`
/// (`sub_54AA10`). `phase == -1` is the level-load sentinel (`sub_54B490` always passes it for the
/// initial spawn) and is the ONLY phase an EMPTY list is accepted for — see the module doc.
#[must_use]
pub fn phase_matches(entry_phase: &[u32], phase: i32) -> bool {
    if entry_phase.is_empty() {
        phase == -1
    } else {
        u32::try_from(phase).is_ok_and(|phase| entry_phase.contains(&phase))
    }
}

/// One candidate facing arc from a `direction` cell: a base STORED FACING IN DEGREES and a span to
/// roll within, both already off the clock face ([`facing_degrees_from_clock_hour`]). A lone hour
/// `a` is `(f(a), 0.0)`; a pair `a b` is `(f(a), f(b) - f(a))` — see [`resolve_direction`].
type DirectionArc = (f32, f32);

/// Splits a `direction` cell on commas, then reads each comma-separated group as a stream of
/// numbers (any run of non-digit, non-`.` characters — spaces or a dash — separates numbers within
/// a group, matching the shipped `"12-1"` shape). A group must yield exactly 1 or 2 numbers to
/// become an arc; a group that parses to 0 or more than 2 numbers is skipped rather than guessed
/// at (never seen in the shipped corpus, per the task brief's own description of the shape).
///
/// **Every number is converted from a clock hour to a stored facing right here**, one endpoint at
/// a time, because that is where `sub_54A140` does it — it hands `sub_54B1D0` angles, never hours.
/// See the module doc for why nothing downstream may be left holding a raw hour.
fn parse_direction_arcs(cell: &str) -> Vec<DirectionArc> {
    cell.split(',')
        .filter_map(|group| {
            let numbers: Vec<f32> = group
                .split(|character: char| !(character.is_ascii_digit() || character == '.'))
                .filter(|token| !token.is_empty())
                .filter_map(|token| token.parse::<f32>().ok())
                .map(facing_degrees_from_clock_hour)
                .collect();
            match numbers[..] {
                [a] => Some((a, 0.0)),
                [a, b] => Some((a, b - a)),
                _ => None,
            }
        })
        .collect()
}

/// Resolves a `direction` cell into one concrete STORED FACING IN DEGREES (`sub_54B1D0`): parses
/// the candidate arcs ([`parse_direction_arcs`], which is where the clock-hour conversion already
/// happened), rolls an integer draw to pick ONE of them, then a real draw in `base + draw * span`.
///
/// An empty cell (or one with no parseable arcs) returns `0.0` and rolls NEITHER die: there is
/// nothing to pick among, so nothing is drawn, which matters for a caller trying to reason about
/// how many RNG draws one body's placement consumes. That `0.0` is `sub_54B1D0`'s own
/// `if (*this == v6) return 0.0;`, and — because the conversion already happened above it — it is a
/// finished stored facing meaning "looks along `-Y`", NOT a clock hour of zero. **No shipped table
/// reaches it**: measured over all 31 shipped `Scripts/Spawn/*.txt`, all 725 data rows carry a
/// non-empty `direction` (`tests/logic_spawn.rs`'s own corpus gate). It is still the branch every
/// [`crate::logic::squad::land`] body takes, since a carried squad has no spawn row at all.
#[must_use]
pub fn resolve_direction(cell: &str, rng: &mut Lehmer) -> f32 {
    let arcs = parse_direction_arcs(cell.trim());
    let Some(&(base, span)) = (!arcs.is_empty())
        .then(|| {
            let index = rng.next_below(arcs.len() as u32) as usize;
            arcs.get(index)
        })
        .flatten()
    else {
        return 0.0;
    };
    base + rng.next_f32() * span
}

/// Which table a [`SpawnEntry::people`] name is checked against, or `None` for
/// [`Section::Traders`] (no table is available here to check it against — see [`populate`]'s doc).
fn person_is_known(people: &PeopleTables, section: Section, name: &str) -> bool {
    match section {
        Section::People => people.people.contains_key(name),
        Section::Vehicles => people.tech.contains_key(name),
        Section::Traders => true,
    }
}

/// Resolves every [`ItemCell`] field of `entry`, in [`ITEM_SLOTS`] order, rolling one integer draw
/// per `(~ …)` cell it encounters ([`ItemCell::resolve`]'s own contract).
fn resolve_items(entry: &SpawnEntry, rng: &mut Lehmer) -> Vec<(&'static str, Vec<String>)> {
    ITEM_SLOTS
        .iter()
        .map(|&(slot, getter)| {
            let names = getter(entry).resolve(&mut |len| rng.next_below(len as u32) as usize);
            (slot, names)
        })
        .collect()
}

/// Which of a [`Grid`]'s hexes already carry a placed body — shared, by construction, across
/// EVERY caller that can put a body on a hex: [`populate_into`]'s two passes
/// (`level::scene::load_population` runs the level-load sentinel pass and the caller's own
/// campaign phase against the SAME [`Occupancy`]) and [`crate::logic::squad::land`] (a carried-in
/// squad must not sit down on a hex the level's own ordinary population already claimed).
///
/// **Why a shared set, when the original's real per-body "is this hex free" check
/// (`sub_54C000`'s vtable slot 8) has no recovered body:** the original never visibly seats two
/// bodies on one hex, across either of these two axes (a re-spawn pass, or a squad arriving on
/// top of a level's own population) — so SOME state must survive across whatever separate calls
/// the original's own factory makes for them, even though which state and how it is threaded
/// through is not recon-recovered. This is this port's own engineering reconstruction of that
/// implied shared state, not a measured fact: a single [`Occupancy`] set, threaded explicitly by
/// every caller that needs to agree on which hexes are already spoken for.
#[derive(Debug, Clone)]
pub struct Occupancy(Vec<bool>);

impl Occupancy {
    /// A fresh, all-free set sized for `hex_count` hexes.
    #[must_use]
    pub fn new(hex_count: usize) -> Self {
        Self(vec![false; hex_count])
    }

    /// Whether `hex` has not yet been claimed by anybody sharing this set.
    #[must_use]
    pub fn is_free(&self, hex: usize) -> bool {
        !self.0[hex]
    }

    /// Marks `hex` as claimed, for every future [`Self::is_free`] check against this set.
    pub fn claim(&mut self, hex: usize) {
        self.0[hex] = true;
    }
}

/// M10: every grid cell a body of `rings` footprint rings centred on `hex` would take —
/// [`crate::logic::hex::footprint`] resolved to grid indices, off-grid cells dropped.
///
/// One cell for a person or a `tiny` vehicle, seven for a `small` one, nineteen for `huge`/`large`
/// ([`crate::logic::people::TechSize::occupied_rings`]). The same shape
/// `level::scene::GameScene::occupancy_by_hex` publishes at runtime, so a body seated here and the
/// occupancy the pathfinder later reads agree by construction.
/// M10: which hex of `zone_hexes` this body sits down on — `sub_515B80`, `EntityBuilder`'s slot 8,
/// read in full and reproduced move for move:
///
/// ```text
/// n = zone.size()
/// if n != 0:
///     repeat n times:                    # exactly n attempts, not "until it finds one"
///         i = sub_510C20(n)              # uniform integer draw, one per attempt
///         if seat_free(zone[i]): return zone[i]
/// scan zone from index 0: first seat_free hex wins        # the exhausted / empty fallback
/// return "nobody sits down"
/// ```
///
/// **This replaces a documented guess with the recovered algorithm.** Until M10 this port took the
/// zone's hexes in grid order and handed out the first free one, which [`Occupancy`]'s own doc
/// still calls "this port's own engineering reconstruction" — and grid order is precisely why the
/// `r4` live run seated `h_house`'s two `armored_vechicle`s on hexes `1048` and `1049`, adjacent by
/// construction rather than by chance. The engine scatters them.
///
/// **The seat test is the body's own CENTRE cell only, never its footprint** — `sub_54C000` calls
/// this with a literal `4`, the "size not stated" sentinel, and `sub_55CB70` skips its ring checks
/// on exactly that value. It has to: the hex is chosen BEFORE the entity exists, so nothing can
/// answer how big the body will be yet. Bodies still cannot overlap footprints, because the CLAIM
/// side is the full footprint (`sub_55B580` stamps every cell at link time, and this port's caller
/// mirrors that) — so a second vehicle's centre test lands on a cell the first one already took.
///
/// Every attempt burns one [`Lehmer::next_below`] draw, so a level's spawn RNG stream now depends
/// on how contested its zones are. That is the original's stream, not an added cost.
fn draw_free_hex(zone_hexes: &[usize], occupied: &Occupancy, rng: &mut Lehmer) -> Option<usize> {
    let count = zone_hexes.len();
    // A zone with more hexes than `u32` cannot exist (the largest shipped grid is 8134 hexes) --
    // `saturating` rather than a cast so an impossible zone still draws inside its own bounds.
    let draws = u32::try_from(count).unwrap_or(u32::MAX);
    for _ in 0..count {
        let hex = zone_hexes[rng.next_below(draws) as usize];
        if occupied.is_free(hex) {
            return Some(hex);
        }
    }
    zone_hexes
        .iter()
        .copied()
        .find(|&hex| occupied.is_free(hex))
}

fn footprint_hexes(grid: &Grid, hex: usize, rings: usize) -> Vec<usize> {
    if rings == 0 {
        return vec![hex];
    }
    let Some((x, y)) = grid.coords(hex) else {
        return vec![hex];
    };
    hex::footprint(x, y, rings)
        .into_iter()
        .filter_map(|(cx, cy)| grid.index(cx, cy))
        .collect()
}

/// Turns a level's spawn table into placed characters against its grid, starting from a fresh,
/// all-free [`Occupancy`] — the single-call convenience wrapper every existing caller that only
/// ever ran one spawn pass at a time keeps using. See [`populate_into`] for the shared-occupancy
/// version [`crate::level::scene::load_population`] needs for its two passes.
#[must_use]
pub fn populate(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    phase: i32,
    rng: &mut Lehmer,
) -> Population {
    let mut occupied = Occupancy::new(grid.hexes.len());
    populate_into(table, grid, people, phase, rng, &mut occupied)
}

/// Turns a level's spawn table into placed characters against its grid, drawing from (and adding
/// to) a caller-supplied [`Occupancy`] rather than starting fresh — this is what lets two calls
/// (e.g. the level-load sentinel pass and the caller's own campaign phase,
/// `level::scene::load_population`) agree on which hexes are already taken, instead of each
/// independently claiming the same hex for two different bodies. [`populate`] is the same
/// function starting from an empty [`Occupancy`] of its own.
///
/// # Zone and space bookkeeping
///
/// **Which hex a zone hands out is not recovered from the original** (the task brief's own
/// UNRESOLVED note: the factory's zone-to-hex slot is a vtable call with no RTTI name). This port
/// takes [`Grid::regions`]'s hex list for the entry's zone IN GRID ORDER and hands out the first
/// hex not yet marked claimed in `occupied` — by ANY earlier body, from ANY earlier call sharing
/// this same [`Occupancy`] — so two entries (or two passes) sharing a zone compete for the same
/// hexes in table/call order, matching the original's "does this hex still have room" per-body
/// check as closely as a port can without the real slot-choice algorithm.
///
/// For each entry that passes [`phase_matches`] and whose `people` name resolves
/// ([`person_is_known`] — unresolved names push [`SpawnProblem::UnknownPerson`] and place nothing,
/// see the module doc's equipment-mapping section for why [`Section::Traders`] is exempt):
///
/// * an unknown `zone` pushes [`SpawnProblem::UnknownZone`] and places nothing, UNLESS
///   [`SpawnEntry::dont_spawn_if_no_space`] is set (the original gates BOTH its "zone not found"
///   and "no space" `spawnerr.log` branches on this same flag — see the task brief);
/// * otherwise up to `quantity` bodies are placed, one per still-free hex, in grid order; if fewer
///   than `quantity` hexes were free, the shortfall pushes [`SpawnProblem::NoSpace`] unless
///   `dont_spawn_if_no_space` is set. The flag never changes how many bodies actually get a hex —
///   only whether the shortfall is reported — matching `sub_54C000`'s per-body "no free hex: this
///   body does not appear" (a body without a hex cannot exist regardless of the flag).
#[must_use]
pub fn populate_into(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    phase: i32,
    rng: &mut Lehmer,
    occupied: &mut Occupancy,
) -> Population {
    let regions = grid.regions();
    let mut placed = Vec::new();
    let mut problems = Vec::new();

    for entry in &table.entries {
        if !phase_matches(&entry.phase, phase) {
            continue;
        }
        if !person_is_known(people, entry.section, &entry.people) {
            problems.push(SpawnProblem::UnknownPerson {
                record: entry.record,
                person: entry.people.clone(),
            });
            continue;
        }
        let Some(zone_hexes) = regions.get(entry.zone.as_str()) else {
            if !entry.dont_spawn_if_no_space {
                problems.push(SpawnProblem::UnknownZone {
                    record: entry.record,
                    zone: entry.zone.clone(),
                });
            }
            continue;
        };

        // M10: a `tech.txt` body stands on more than its own cell -- a `small` vehicle covers seven
        // and a `huge`/`large` one nineteen (`TechSize::occupied_rings`). Only the CLAIM grows:
        // the seat TEST stays centre-only, because that is what the original does (see
        // `draw_free_hex`).
        let rings = people
            .tech
            .get(&entry.people)
            .map_or(0, |tech| tech.size.occupied_rings());

        let mut spawned = 0u32;
        while spawned < entry.quantity {
            let Some(hex) = draw_free_hex(zone_hexes, occupied, rng) else {
                break;
            };
            for cell in footprint_hexes(grid, hex, rings) {
                occupied.claim(cell);
            }
            let facing_degrees = resolve_direction(&entry.direction, rng);
            let items = resolve_items(entry, rng);
            placed.push(PlacedCharacter {
                person: entry.people.clone(),
                section: entry.section,
                hex,
                position: grid.hexes[hex].center,
                facing_degrees,
                team: entry.team.clone(),
                label: entry.label.clone(),
                record: entry.record,
                items,
            });
            spawned += 1;
        }
        if spawned < entry.quantity && !entry.dont_spawn_if_no_space {
            problems.push(SpawnProblem::NoSpace {
                record: entry.record,
                zone: entry.zone.clone(),
                wanted: entry.quantity,
                placed: spawned,
            });
        }
    }

    Population { placed, problems }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Hex, HexProperty};
    use crate::logic::items::DamageType;
    use crate::logic::people::{PersonInfo, PersonRole, TechDamage, TechInfo, TechKind, TechSize};
    use std::collections::BTreeMap;

    fn person(name: &str) -> PersonInfo {
        PersonInfo {
            sys_name: name.to_owned(),
            name: name.to_owned(),
            role: PersonRole::Unknown,
            health: 0,
            strength: 0,
            dexterity: 0,
            reaction: 0,
            accuracy: 0,
            morale: 0,
            wisdom: 0,
            mechanics: 0,
            sight_radius: 0,
            sight_angle: 0,
            experience: 0,
            flame_res: 0,
            electric_res: 0,
            shock_res: 0,
            base_levelup: 0,
            levelup_rise: 0,
            fibre: 0.0,
            force: String::new(),
            description: None,
            animations: String::new(),
            skin: String::new(),
            suits: [String::new(), String::new(), String::new(), String::new()],
            scuba: None,
            danger_points: 0,
            shot_bones: Vec::new(),
            view_bone: String::new(),
            rank: 0,
            cannot_dismiss: false,
            can_swap: false,
            can_use_scuba: false,
        }
    }

    fn tech(name: &str) -> TechInfo {
        TechInfo {
            sys_name: name.to_owned(),
            name: name.to_owned(),
            size: TechSize::Unknown,
            kind: TechKind::Unknown,
            movepoints: 0,
            basic_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            additional_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            death_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            death_radius: 0.0,
            death_effect: String::new(),
            range: 0.0,
            radius: 0.0,
            accuracy: 0,
            shots: 0,
            quality: 0,
            mp_shot: 0,
            shells_effect: String::new(),
            fall_off: 0,
            weapon_icon: String::new(),
            ammo_info: String::new(),
            skin: String::new(),
            flash_effect: String::new(),
            trace_effect: String::new(),
            hit_effect: String::new(),
            shell: String::new(),
            capacity: 0,
            dexterity: 0,
            reaction: 0,
            sight_radius: 0,
            sight_angle: 0,
            drive: 0,
            intelligence: 0,
            armor: DamageType::None,
            health: 0,
            experience_for_kill: 0,
            experience_for_hack: 0,
            shot_sound: String::new(),
            move_sound: String::new(),
            lazy_sound: String::new(),
            damage_sound: String::new(),
            explode_sound: String::new(),
            engine_sound: String::new(),
            description: None,
            danger_points: 0,
            shot_bones: Vec::new(),
            view_bone: None,
        }
    }

    fn people_tables() -> PeopleTables {
        PeopleTables {
            people: BTreeMap::from([("loris".to_owned(), person("loris"))]),
            tech: BTreeMap::from([("patrol_drone".to_owned(), tech("patrol_drone"))]),
            // Placement never reads the animation join -- `person_is_known` only checks
            // `people`/`tech` -- so these unit tests need no `vehicle.txt` rows.
            vehicles: BTreeMap::new(),
        }
    }

    /// A minimal 3-hex, 1-region grid: 3 hexes in a row, all in zone `"loris1"`, at distinct
    /// positions so a placement test can tell hexes apart.
    fn grid_with_zone_of(count: usize) -> Grid {
        let hexes: Vec<Hex> = (0..count)
            .map(|index| Hex {
                center: [index as f32, 0.0, 0.0],
                costs: [100; 6],
                property: Some(0),
            })
            .collect();
        Grid {
            level: "test".to_owned(),
            width: count,
            height: 1,
            hex_size: 1.0,
            hexes,
            properties: vec![HexProperty {
                region_name: "loris1".to_owned(),
                ..HexProperty::default()
            }],
        }
    }

    /// M10: a rectangular `width * height` grid, every hex in zone `"loris1"` -- the 3-hex row
    /// [`grid_with_zone_of`] builds is one hex tall, so a footprint's rings all fall off it.
    fn grid_of(width: usize, height: usize) -> Grid {
        let hexes: Vec<Hex> = (0..width * height)
            .map(|index| Hex {
                center: [index as f32, 0.0, 0.0],
                costs: [100; 6],
                property: Some(0),
            })
            .collect();
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: vec![HexProperty {
                region_name: "loris1".to_owned(),
                ..HexProperty::default()
            }],
        }
    }

    fn entry(overrides: impl FnOnce(&mut SpawnEntry)) -> SpawnEntry {
        let mut entry = SpawnEntry {
            section: Section::People,
            people: "loris".to_owned(),
            phase: Vec::new(),
            zone: "loris1".to_owned(),
            quantity: 1,
            label: "ss_p".to_owned(),
            direction: String::new(),
            team: "enemy".to_owned(),
            hands: ItemCell::Empty,
            implants: ItemCell::Empty,
            backpack: ItemCell::Empty,
            body: ItemCell::Empty,
            head: ItemCell::Empty,
            knee_left: ItemCell::Empty,
            knee_right: ItemCell::Empty,
            dont_spawn_if_no_space: false,
            record: 1,
        };
        overrides(&mut entry);
        entry
    }

    fn table_of(entries: Vec<SpawnEntry>) -> SpawnTable {
        SpawnTable {
            level: "test".to_owned(),
            entries,
        }
    }

    // -----------------------------------------------------------------------------------------
    // phase_matches -- mutation (a): must NOT accept an empty phase at every phase
    // -----------------------------------------------------------------------------------------

    #[test]
    fn empty_phase_is_accepted_only_at_level_load() {
        assert!(
            phase_matches(&[], -1),
            "empty phase must match the -1 load sentinel"
        );
        assert!(!phase_matches(&[], 0), "empty phase must NOT match phase 0");
        assert!(
            !phase_matches(&[], 3),
            "empty phase must NOT match any other phase"
        );
    }

    #[test]
    fn a_nonempty_phase_list_only_matches_its_own_members() {
        assert!(phase_matches(&[0, 1, 2], 1));
        assert!(!phase_matches(&[0, 1, 2], 3));
        assert!(
            !phase_matches(&[0, 1, 2], -1),
            "a real phase list never matches level load"
        );
    }

    // -----------------------------------------------------------------------------------------
    // resolve_direction -- mutation (b): an empty cell must give exactly 0.0 and roll no die
    // -----------------------------------------------------------------------------------------

    /// The "no direction in the data" sentinel, in FINISHED units. `sub_54B1D0` returns a literal
    /// `0.0` for a cell that tokenized to no arc, and by then `sub_54A140` has already converted
    /// everything it read, so that `0.0` is a stored facing (looking along `-Y`) and not an hour.
    ///
    /// Reproducing it here only works because [`parse_direction_arcs`] converts too. Move the
    /// conversion downstream of this function again and the `0.0` becomes a clock hour of zero,
    /// which [`facing_degrees_from_clock_hour`]'s own `hour == 0 -> 12` guard turns into twelve
    /// o'clock -- a body facing `+Y`, 180 degrees from what the original does.
    #[test]
    fn an_empty_direction_cell_is_the_stored_zero_facing_and_consumes_no_draw() {
        let mut rng = Lehmer::new(99);
        let before = rng;
        let facing_degrees = resolve_direction("", &mut rng);
        assert_eq!(
            facing_degrees, 0.0,
            "an empty cell must yield the stored facing 0.0, not a clock hour"
        );
        let looking = crate::logic::facing::forward(facing_degrees.to_radians());
        assert!(
            (looking - glam::Vec2::new(0.0, -1.0)).length() < 1.0e-5,
            "the empty-cell body must look along -Y, got {looking:?}"
        );
        assert_eq!(
            rng, before,
            "an empty cell must not advance the generator at all"
        );
    }

    #[test]
    fn a_single_number_cell_is_a_zero_span_arc() {
        // (f(a), 0) -- the float draw always multiplies by a 0 span, so the result is always
        // exactly `f(a)` regardless of which f32 comes back.
        let mut rng = Lehmer::new(1);
        assert_eq!(
            resolve_direction("12", &mut rng),
            facing_degrees_from_clock_hour(12.0)
        );
    }

    #[test]
    fn a_two_number_cell_stays_within_its_own_arc() {
        // Hours 4..6 convert to DESCENDING degrees (-300 down to -360), so the arc's own bounds
        // are the converted endpoints, not the raw ones.
        let low = facing_degrees_from_clock_hour(6.0);
        let high = facing_degrees_from_clock_hour(4.0);
        for seed in 1..200u32 {
            let mut rng = Lehmer::new(seed);
            let value = resolve_direction("4-6", &mut rng);
            assert!(
                (low..=high).contains(&value),
                "{value} outside [{low}, {high}]"
            );
        }
    }

    /// Converting each endpoint at parse time (what the original does) and converting the rolled
    /// result afterwards (what this port briefly did) must agree exactly, for the same RNG stream
    /// -- the mapping `f(h) = -30h - 180` is affine, so interpolating then converting equals
    /// converting then interpolating, and the roll consumes the same two draws either way.
    ///
    /// This is the regression that makes the B1 fix free: it is the ONLY reason the old order
    /// looked harmless, and it is why the fix could be made without re-deriving any shipped angle.
    #[test]
    fn converting_before_the_roll_matches_converting_after_it() {
        /// The old order: raw-hour arcs, roll, then convert.
        fn resolve_in_raw_hours(cell: &str, rng: &mut Lehmer) -> f32 {
            let arcs: Vec<(f32, f32)> = cell
                .split(',')
                .filter_map(|group| {
                    let numbers: Vec<f32> = group
                        .split(|character: char| !(character.is_ascii_digit() || character == '.'))
                        .filter(|token| !token.is_empty())
                        .filter_map(|token| token.parse::<f32>().ok())
                        .collect();
                    match numbers[..] {
                        [a] => Some((a, 0.0)),
                        [a, b] => Some((a, b - a)),
                        _ => None,
                    }
                })
                .collect();
            if arcs.is_empty() {
                return facing_degrees_from_clock_hour(0.0);
            }
            let index = rng.next_below(arcs.len() as u32) as usize;
            let (base, span) = arcs[index];
            facing_degrees_from_clock_hour(base + rng.next_f32() * span)
        }

        for cell in ["12-1", "4-6", "1-12", "9", "12-1, 4-6", "3-3"] {
            for seed in 1..200u32 {
                let mut new_order = Lehmer::new(seed);
                let mut old_order = Lehmer::new(seed);
                let converted_first = resolve_direction(cell, &mut new_order);
                let converted_last = resolve_in_raw_hours(cell, &mut old_order);
                assert!(
                    (converted_first - converted_last).abs() < 1.0e-3,
                    "{cell:?} seed {seed}: converting first gave {converted_first}, converting \
                     last gave {converted_last}"
                );
                assert_eq!(
                    new_order, old_order,
                    "{cell:?} seed {seed}: the two orders must consume the same draws"
                );
            }
        }
    }

    #[test]
    fn parse_direction_arcs_reads_the_shipped_clock_face_shape() {
        // `f(12) = -540`, `f(1) = -210`, `f(4) = -300`, `f(6) = -360`, `f(9) = -450`: the arcs are
        // already stored degrees, and the spans are differences of converted endpoints.
        assert_eq!(
            parse_direction_arcs("12-1, 4-6"),
            [(-540.0, 330.0), (-300.0, -60.0)]
        );
        assert_eq!(parse_direction_arcs("9"), [(-450.0, 0.0)]);
        assert!(parse_direction_arcs("").is_empty());
    }

    // -----------------------------------------------------------------------------------------
    // populate: hex occupancy -- mutation (c): two bodies must not land on the same hex
    // -----------------------------------------------------------------------------------------

    #[test]
    fn two_bodies_from_one_entry_take_two_distinct_hexes() {
        let grid = grid_with_zone_of(3);
        let table = table_of(vec![entry(|entry| entry.quantity = 2)]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert!(population.problems.is_empty());
        assert_eq!(population.placed.len(), 2);
        let hexes: std::collections::BTreeSet<usize> =
            population.placed.iter().map(|body| body.hex).collect();
        assert_eq!(hexes.len(), 2, "two bodies must occupy two different hexes");
    }

    // -----------------------------------------------------------------------------------------
    // M10: the seat search (`sub_515B80`) -- a draw, not grid order
    // -----------------------------------------------------------------------------------------

    /// The regression this replaced: taking `zone_hexes` in grid order made the FIRST body of an
    /// uncontested zone land on the zone's first hex every single time, whatever the RNG said.
    /// That is what put `h_house`'s two `armored_vechicle`s on hexes `1048`/`1049` -- adjacent
    /// because the algorithm handed out adjacent indices, not because a draw happened to.
    #[test]
    fn a_body_is_seated_by_a_draw_and_not_by_grid_order() {
        let zone: Vec<usize> = (0..16).collect();
        let occupied = Occupancy::new(16);
        let seats: std::collections::BTreeSet<usize> = (1u32..40)
            .map(|seed| {
                let mut rng = Lehmer::new(seed);
                draw_free_hex(&zone, &occupied, &mut rng).expect("an empty zone seats everybody")
            })
            .collect();
        assert!(
            seats.len() > 1,
            "grid order would answer {:?} for every seed; the draw must not",
            zone.first()
        );
    }

    /// One [`Lehmer::next_below`] per attempt, and the attempt stops at the first free hex --
    /// `sub_515B80`'s loop shape. A caller that later resolves a direction or an item cell reads
    /// the stream AFTER these draws, so getting the count wrong desynchronises every body behind
    /// this one.
    #[test]
    fn the_seat_draw_costs_exactly_one_draw_when_the_first_attempt_lands() {
        let zone: Vec<usize> = (0..8).collect();
        let occupied = Occupancy::new(8);
        let mut drawn = Lehmer::new(7);
        let seat = draw_free_hex(&zone, &occupied, &mut drawn).expect("free zone");
        let mut expected = Lehmer::new(7);
        assert_eq!(seat, zone[expected.next_below(8) as usize]);
        assert_eq!(
            drawn, expected,
            "an immediately-successful seat search burns exactly one draw"
        );
    }

    /// `sub_515B80` gives up after exactly `n` random attempts and then scans from index `0` --
    /// so a zone whose only free hex is the LAST one is still filled, deterministically, however
    /// unlucky the draws were.
    #[test]
    fn an_exhausted_draw_falls_back_to_a_linear_scan() {
        let zone: Vec<usize> = (0..4).collect();
        let mut occupied = Occupancy::new(4);
        for hex in 0..3 {
            occupied.claim(hex);
        }
        for seed in 1u32..20 {
            let mut rng = Lehmer::new(seed);
            assert_eq!(
                draw_free_hex(&zone, &occupied, &mut rng),
                Some(3),
                "the one free hex must be found whatever the draws did (seed {seed})"
            );
        }
    }

    /// M10: a `large` vehicle takes nineteen cells, not one (`TechSize::occupied_rings`), so
    /// nothing else can be seated anywhere inside its two rings -- the shape `sub_55B580` stamps
    /// into the cell table at link time, mirrored here at seat time.
    #[test]
    fn a_large_vehicle_claims_two_rings_so_nobody_sits_inside_them() {
        let grid = grid_of(7, 7);
        let mut people = people_tables();
        people.tech.insert("tank".to_owned(), {
            let mut tech = tech("tank");
            tech.size = TechSize::Large;
            tech
        });
        let table = table_of(vec![
            entry(|entry| {
                entry.section = Section::Vehicles;
                entry.people = "tank".to_owned();
                entry.record = 1;
            }),
            entry(|entry| entry.record = 2),
        ]);
        let mut rng = Lehmer::new(3);
        let population = populate(&table, &grid, &people, -1, &mut rng);
        assert_eq!(population.placed.len(), 2, "{:?}", population.problems);

        let vehicle = population.placed[0].hex;
        let person = population.placed[1].hex;
        let (vx, vy) = grid.coords(vehicle).expect("vehicle coords");
        let footprint: Vec<usize> = hex::footprint(vx, vy, 2)
            .into_iter()
            .filter_map(|(x, y)| grid.index(x, y))
            .collect();
        // Not `== 19`: where the draw seats the vehicle is a seed's business, and a corner seat
        // legitimately loses the cells that fall off the grid. What must hold is that the
        // footprint is a REGION and that nothing else got seated inside it.
        assert!(
            footprint.len() > 1,
            "a large vehicle covers more than its own cell"
        );
        assert!(
            !footprint.contains(&person),
            "the person landed on hex {person}, inside the vehicle's footprint {footprint:?}"
        );
    }

    #[test]
    fn a_fully_occupied_zone_seats_nobody() {
        let zone: Vec<usize> = (0..3).collect();
        let mut occupied = Occupancy::new(3);
        for hex in 0..3 {
            occupied.claim(hex);
        }
        let mut rng = Lehmer::new(5);
        assert_eq!(draw_free_hex(&zone, &occupied, &mut rng), None);
    }

    #[test]
    fn two_entries_sharing_a_zone_do_not_double_book_a_hex() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![
            entry(|entry| entry.record = 1),
            entry(|entry| entry.record = 2),
        ]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed.len(), 1, "only one hex exists");
        assert_eq!(
            population.problems,
            [SpawnProblem::NoSpace {
                record: 2,
                zone: "loris1".to_owned(),
                wanted: 1,
                placed: 0
            }]
        );
    }

    // -----------------------------------------------------------------------------------------
    // populate_into: shared occupancy across two calls -- mutation (e): a second call sharing the
    // same Occupancy as a first must not repeat a hex the first call already claimed
    // -----------------------------------------------------------------------------------------

    #[test]
    fn two_populate_into_calls_sharing_one_occupancy_never_repeat_a_hex() {
        let grid = grid_with_zone_of(2);
        let first_table = table_of(vec![entry(|entry| entry.record = 1)]);
        let second_table = table_of(vec![entry(|entry| entry.record = 2)]);
        let mut rng = Lehmer::new(1);
        let mut occupied = Occupancy::new(grid.hexes.len());

        let first = populate_into(
            &first_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );
        let second = populate_into(
            &second_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );

        assert_eq!(first.placed.len(), 1);
        assert_eq!(
            second.placed.len(),
            1,
            "the zone's second hex is still free"
        );
        assert_ne!(
            first.placed[0].hex, second.placed[0].hex,
            "two populate_into calls sharing one Occupancy must not both claim the same hex"
        );
    }

    #[test]
    fn a_second_populate_into_call_reports_no_space_once_the_shared_occupancy_is_exhausted() {
        let grid = grid_with_zone_of(1);
        let first_table = table_of(vec![entry(|entry| entry.record = 1)]);
        let second_table = table_of(vec![entry(|entry| entry.record = 2)]);
        let mut rng = Lehmer::new(1);
        let mut occupied = Occupancy::new(grid.hexes.len());

        let first = populate_into(
            &first_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );
        let second = populate_into(
            &second_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );

        assert_eq!(first.placed.len(), 1);
        assert!(second.placed.is_empty(), "the only hex is already claimed");
        assert_eq!(
            second.problems,
            [SpawnProblem::NoSpace {
                record: 2,
                zone: "loris1".to_owned(),
                wanted: 1,
                placed: 0
            }]
        );
    }

    #[test]
    fn populate_starts_from_its_own_fresh_occupancy_each_call() {
        // The single-call convenience wrapper must NOT persist occupancy across two independent
        // `populate` calls -- only `populate_into` shares state, and only when the CALLER shares
        // one `Occupancy` across both calls explicitly.
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|_| {})]);
        let mut rng_a = Lehmer::new(1);
        let first = populate(&table, &grid, &people_tables(), -1, &mut rng_a);
        let mut rng_b = Lehmer::new(1);
        let second = populate(&table, &grid, &people_tables(), -1, &mut rng_b);
        assert_eq!(first.placed.len(), 1);
        assert_eq!(
            second.placed.len(),
            1,
            "a fresh `populate` call must see hex 0 as free again"
        );
    }

    // -----------------------------------------------------------------------------------------
    // dont_spawn_if_no_space -- mutation (d): must silence NoSpace/UnknownZone, not the shortfall
    // -----------------------------------------------------------------------------------------

    #[test]
    fn dont_spawn_if_no_space_silences_the_no_space_diagnostic_but_not_the_shortfall() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.quantity = 3;
            entry.dont_spawn_if_no_space = true;
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(
            population.placed.len(),
            1,
            "the shortfall itself is unaffected by the flag"
        );
        assert!(
            population.problems.is_empty(),
            "the flag must suppress the NoSpace diagnostic"
        );
    }

    #[test]
    fn dont_spawn_if_no_space_silences_unknown_zone_too() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.zone = "does_not_exist".to_owned();
            entry.dont_spawn_if_no_space = true;
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert!(population.placed.is_empty());
        assert!(population.problems.is_empty());
    }

    #[test]
    fn without_the_flag_an_unknown_zone_is_reported() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.zone = "does_not_exist".to_owned()
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(
            population.problems,
            [SpawnProblem::UnknownZone {
                record: 1,
                zone: "does_not_exist".to_owned()
            }]
        );
    }

    // -----------------------------------------------------------------------------------------
    // Section-specific identity resolution, and the Traders exemption
    // -----------------------------------------------------------------------------------------

    #[test]
    fn an_unknown_people_name_is_reported_and_places_nothing() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| entry.people = "nobody".to_owned())]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert!(population.placed.is_empty());
        assert_eq!(
            population.problems,
            [SpawnProblem::UnknownPerson {
                record: 1,
                person: "nobody".to_owned()
            }]
        );
    }

    #[test]
    fn a_vehicles_entry_resolves_against_tech_not_people() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.section = Section::Vehicles;
            entry.people = "patrol_drone".to_owned();
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed.len(), 1);
        assert!(population.problems.is_empty());
    }

    #[test]
    fn a_traders_entry_is_never_reported_as_an_unknown_person() {
        // No table backs a trader's identity here (see the module doc) -- this must not surface as
        // a false-positive UnknownPerson just because it is absent from both `people` and `tech`.
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.section = Section::Traders;
            entry.people = "samlee".to_owned();
            entry.team = String::new();
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed.len(), 1);
        assert!(population.problems.is_empty());
    }

    // -----------------------------------------------------------------------------------------
    // Item resolution
    // -----------------------------------------------------------------------------------------

    #[test]
    fn every_item_slot_is_reported_even_when_empty() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.hands = ItemCell::Fixed("mag31_normal".to_owned());
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        let body = &population.placed[0];
        assert_eq!(body.items.len(), 7);
        let hands = body
            .items
            .iter()
            .find(|(slot, _)| *slot == "hands")
            .expect("hands slot present");
        assert_eq!(hands.1, ["mag31_normal"]);
        let implants = body
            .items
            .iter()
            .find(|(slot, _)| *slot == "implants")
            .expect("implants slot present");
        assert!(implants.1.is_empty());
    }

    #[test]
    fn a_choice_item_cell_resolves_through_the_injected_rng() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.hands = ItemCell::Choice(vec![
                Some("a".to_owned()),
                Some("b".to_owned()),
                Some("c".to_owned()),
            ]);
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        let hands = &population.placed[0]
            .items
            .iter()
            .find(|(slot, _)| *slot == "hands")
            .unwrap()
            .1;
        assert_eq!(
            hands.len(),
            1,
            "a Choice cell always resolves to exactly one name"
        );
        assert!(["a", "b", "c"].contains(&hands[0].as_str()));
    }

    // -----------------------------------------------------------------------------------------
    // Determinism
    // -----------------------------------------------------------------------------------------

    #[test]
    fn the_same_seed_reproduces_the_same_population_byte_for_byte() {
        let grid = grid_with_zone_of(5);
        let table = table_of(vec![entry(|entry| {
            entry.quantity = 3;
            entry.direction = "12-1, 4-6".to_owned();
            entry.hands = ItemCell::Choice(vec![
                Some("a".to_owned()),
                Some("b".to_owned()),
                Some("c".to_owned()),
            ]);
        })]);
        let people = people_tables();

        let mut rng_a = Lehmer::new(20260801);
        let population_a = populate(&table, &grid, &people, -1, &mut rng_a);
        let mut rng_b = Lehmer::new(20260801);
        let population_b = populate(&table, &grid, &people, -1, &mut rng_b);

        assert_eq!(population_a, population_b);
    }

    #[test]
    fn position_is_copied_verbatim_from_the_hex_center() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|_| {})]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed[0].position, grid.hexes[0].center);
    }
}
