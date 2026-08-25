//! Hex-grid topology: neighbour offsets, edge passability, the load-time "solid hex" seal, and the
//! world↔hex coordinate maps. [`super::grid`] only reads the file (raw centres, raw edge costs,
//! raw indices); this module is where those numbers get a meaning. Kept in its own module rather
//! than folded into `grid.rs` because the parser is deliberately dumb — its own tests, and any
//! future oracle capture, are written against exactly what the file says, and mixing "what the file
//! says" with "what the loader derives from it" in one file would make a future diff ambiguous
//! about which stage disagreed.
//!
//! # The two thresholds, and why an edge cost is a flag, not a scale
//!
//! The corpus's edge costs run `0..=100`; **`0` is free passage, `100` is a wall** — the opposite of
//! what this crate's own [`super::grid`] doc comment and `docs/inventory-game-data.md` used to claim
//! (a plain reading-direction mistake this module's doc corrects). Two different cutoffs apply to
//! that range, at two different times, and they are NOT the same number:
//!
//! * **[`MOVE_BLOCK_THRESHOLD`] = 80**, checked every time something asks "can I cross this edge
//!   right now" (`sub_55C3F0`, `sub_55AC80`; the x86 literal is `0x50`, i.e. decimal 80, in a
//!   *signed* `cmp …, 50h; jge reject`).
//! * **[`SEAL_SOLID_THRESHOLD`] = 50**, checked exactly once, by the loader, to decide whether a hex
//!   is "solid" at all (`sub_43A950`) — see [`seal_solid_hexes`]. **1,052 hexes / 1,820 edges** in the
//!   shipped corpus carry a value in `50..80` (measured directly, not "roughly" — see
//!   `logic_hex.rs`'s corpus gate), so the two rules genuinely disagree on those edges; this is not a
//!   typo repeated twice.
//!
//! **A cost is a boolean, not a graded scale, and this module deliberately has no `edge_cost()` that
//! returns the raw number.** 12% of the corpus's edges sit in `1..99`, which looks like a movement
//! penalty an incremental-cost pathfinder should weigh — but the disassembly shows the ONLY operation
//! ever performed on this field is the threshold compare above; the wave search itself
//! (`sub_55A080`) advances every step by a flat `nd = dist + 1`, unconditionally. Whatever gradient
//! the level editor recorded, the shipped engine throws away at runtime. A future pathfinder
//! (M5.2) must reproduce that — a graded cost would "fix" data the original never honoured, and
//! would silently diverge from every faithful replay this port is trying to build. If a future
//! session is tempted to add `edge_cost()` for a "smarter" pathfinder, this paragraph is why not to.
//!
//! **Passability looks at the LEAVING hex only, never an AND of both sides.** [`edge_passable`]
//! reads `hex.costs[dir]`, nothing about the hex `dir` leads to — matching `sub_55C3F0`'s own single
//! read. After [`seal_solid_hexes`], roughly 0.19% of edges (≈1,600 of 837,640, this module's own
//! measurement) still disagree with their return edge on the neighbour's side. That is not a bug to
//! chase: the shipped data really does encode one-way edges (an editor placing a one-directional
//! drop, say), and treating passability as symmetric would silently remove them.
//!
//! # Six directions (`dword_703FB0` @ `0x703FB0`)
//!
//! Direction `0` is world `+X` (0°), and directions increase 60° per step going around the hex.
//! [`NEIGHBOUR_OFFSETS`] is indexed `[y & 1][dir]` because the grid is an **odd-r offset** layout
//! (odd rows are shifted `+0.5` in world X — see [`hex_to_world`]), so a neighbour's `(dx, dy)`
//! depends on whether the CURRENT hex sits on an even or odd row, even though the `costs` array
//! itself only ever has 6 slots addressed by the raw `dir`. The opposite of direction `d` is always
//! `(d + 3) % 6` ([`opposite`]).
//!
//! **This table is read directly out of the PE image, byte for byte** — confirmed independently by a
//! second reviewer extracting `dword_703FB0` straight from the binary and comparing it to
//! [`NEIGHBOUR_OFFSETS`] below: exact match. It is also corroborated by data: interpreting the file
//! x-major (as [`super::grid::Grid::index`] does) and reading every hex centre back through
//! [`hex_to_world`]/[`world_to_hex_coords`] recovers 142,325 of 142,333 real centres (row-major would
//! instead MISS 142,154 of them) — see `logic_hex.rs`'s corpus gate.
//!
//! A recon agent additionally tried to cross-check the direction table with a full corpus
//! self-consistency scan (`blocked(costs[d] @ P) == blocked(costs[(d+3)%6] @ neighbour(P, d))`),
//! reporting 97.13% agreement corpus-wide with 22/31 maps at exactly 100%. **This port could not
//! reproduce that figure under any interpretation tried**: raw data gives ~88.9% (every map between
//! 80% and 94%); after [`seal_solid_hexes`] (in this module's now-sequential, loader-faithful form)
//! it gives 99.81% with 11/31 maps at exactly 100%, not 22; alternate thresholds (50, 100, exact
//! equality, "cost > 0") on raw data give 88.9%, 88.9%, 85.2%, 92.4% respectively; even swapping row
//! parity gives 86.7%, not the recon note's claimed "next-best candidate" of 83.85%. None of these
//! land anywhere near 97.13%/22-of-31. The recon check's own methodology was never written down in
//! enough detail to reproduce, so **that number is carried here as an unverifiable historical claim,
//! not as evidence** — the table's correctness rests entirely on the byte-identical PE read and the
//! 142,325-centre corpus match above, both independently reproducible from this crate's own code.
//!
//! # World↔hex (`sub_40E9F0`, `0x40E9F0`)
//!
//! [`world_to_hex_coords`] reproduces `sub_40E9F0`'s Hex-Rays pseudocode as literally as possible.
//! **Open risk, not verified against the disassembly**: Hex-Rays labels the value fed into the
//! branch comparisons as the INTEGER part of a `modf`-style split, but by how it's used it has to be
//! the FRACTIONAL part instead (this module uses [`f32::fract`], whose sign-follows-input behaviour
//! matches C's `modf` fractional output). A numerical check across all 31 shipped grids (284,650 /
//! 284,666 random points at radius < 0.42 from a hex centre, 142,325 / 142,333 hex centres
//! themselves) landed back in the expected hex; every one of the handful of misses is on
//! `spaceport_temp.grid`, where the SOURCE DATA is off-grid (hex `(8, 25)`'s file centre is
//! `(5.5, 13.650635)`, and `13.650635 / 0.8660254 ≈ 15.76`, not an integer row) — data corruption in
//! that one map, not a formula bug. See `logic_hex.rs`'s corpus gate for the exact reproduction.
//!
//! **Domain: `wx >= -0.5`.** [`world_to_hex_coords`] computes `fx = 0.5 + wx` and then reads
//! `fx.fract()` inside both diagonal-zone branches; `f32::fract`'s sign follows its input, so once
//! `fx` goes negative (`wx < -0.5`) the two branches read the WRONG side of their own edge test and
//! the answer becomes unreliable (demonstrated in this module's own tests: a `0.02`-wide step across
//! `wx = -0.5` jumps the answer a whole column, something no `0.02` step anywhere inside the domain
//! ever does). Harmless today — every shipped grid's coordinates are `>= 0`, and
//! [`Grid::world_to_hex`] returns `None` for anything outside the grid's own bounds regardless — but
//! [`world_to_hex_coords`] is public and "raw", and a future mouse-picking caller (M5.4) WILL hand it
//! points that miss the map. Callers outside the documented domain get an answer, just not
//! necessarily the right one.
use super::grid::{Grid, Hex, EDGES};

/// A step across an edge is blocked once its cost reaches this many "points": `sub_55C3F0` and
/// `sub_55AC80` both do a *signed* `cmp dword ptr […], 50h; jge reject` — `0x50` is decimal 80, not
/// 50. See the module doc for why this is a different number from [`SEAL_SOLID_THRESHOLD`].
pub const MOVE_BLOCK_THRESHOLD: i32 = 80;

/// `sub_43A950`'s "is this hex solid at all" cutoff, applied once by the loader
/// ([`seal_solid_hexes`]) — deliberately lower than [`MOVE_BLOCK_THRESHOLD`], see the module doc.
pub const SEAL_SOLID_THRESHOLD: i32 = 50;

/// The value [`seal_solid_hexes`] writes into a sealed return edge — `sub_532750`'s own literal,
/// the same "wall" value the shipped data itself uses (see the module doc's `0`/`100` note).
const SEALED_COST: i32 = 100;

/// Six neighbour `(dx, dy)` offsets, indexed `[y & 1][dir]` — `dword_703FB0` read out of the PE
/// image. Row 0 is an even `y`, row 1 an odd one; `dir` is the same index the `costs` array uses.
/// See the module doc for the odd-r layout this encodes and the corpus check that confirms it.
const NEIGHBOUR_OFFSETS: [[(i32, i32); EDGES]; 2] = [
    // y even
    [(1, 0), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1)],
    // y odd
    [(1, 0), (1, 1), (0, 1), (-1, 0), (0, -1), (1, -1)],
];

/// World-space step of one hex along a row: `sqrt(3)/2`, measured directly off the corpus (every
/// row is exactly this far from the next). `HexSize` never enters any of the shipped formulas (it is
/// `1.0` on every one of the 31 grids, and `sub_40E9F0`/the loader's own placement code do not
/// reference it at all), so this — and the bare `1.0` column step in [`hex_to_world`] — are literals,
/// not `hex_size * something`.
pub const HEX_STEP_Y: f32 = 0.866_025_4;

/// `sub_40E9F0`'s own constants (all hardcoded literals in the binary, `HexSize` plays no part):
/// `R = 1/sqrt(3)`, `HR = R/2`, `RP = HR + R` — which is [`HEX_STEP_Y`] exactly, tied to it by
/// definition below rather than left as a second literal that happens to agree — `DP = 2*RP`,
/// `IDP = 1/DP`.
const R: f32 = 0.577_350_26;
const HR: f32 = 0.5 * R;
const RP: f32 = HEX_STEP_Y;
const DP: f32 = 2.0 * RP;
const IDP: f32 = 1.0 / DP;

/// The direction directly across the hex from `dir` — always `(dir + 3) % 6` on this layout (module
/// doc: corpus-verified, not assumed).
#[must_use]
pub const fn opposite(dir: usize) -> usize {
    (dir + 3) % EDGES
}

/// Grid coordinates of the neighbour of `(x, y)` in direction `dir` (`dir % 6`, so an out-of-range
/// `dir` wraps rather than panics). `None` only when the offset would go negative — there is no
/// upper bound here because this function does not know a grid's `width`/`height`; a caller that
/// needs the bounded, indexed form wants [`Grid::neighbour`].
#[must_use]
pub fn neighbour(x: usize, y: usize, dir: usize) -> Option<(usize, usize)> {
    let (dx, dy) = NEIGHBOUR_OFFSETS[y & 1][dir % EDGES];
    let nx = x as i64 + i64::from(dx);
    let ny = y as i64 + i64::from(dy);
    (nx >= 0 && ny >= 0).then_some((nx as usize, ny as usize))
}

/// The TWELVE `(dx, dy)` offsets of the second ring around a hex, indexed `[y & 1][slot]` —
/// `dword_704010` read out of the PE image exactly the way [`NEIGHBOUR_OFFSETS`] (`dword_703FB0`)
/// was, and immediately after it in memory (`0x703FB0 + 2*6*8 = 0x704010`).
///
/// `sub_55C730` is the only reader: it is the second half of the footprint an occupying body writes
/// (`sub_55B580`, recon note `0x55D210`), so the port needs the table verbatim rather than a
/// re-derived "everything at hex distance 2" — the engine writes THESE twelve cells, in this order,
/// with no distance metric anywhere in the loop.
const SECOND_RING_OFFSETS: [[(i32, i32); 12]; 2] = [
    // y even
    [
        (2, 0),
        (1, 1),
        (1, 2),
        (0, 2),
        (-1, 2),
        (-2, 1),
        (-2, 0),
        (-2, -1),
        (-1, -2),
        (0, -2),
        (1, -2),
        (1, -1),
    ],
    // y odd
    [
        (2, 0),
        (2, 1),
        (1, 2),
        (0, 2),
        (-1, 2),
        (-1, 1),
        (-2, 0),
        (-1, -1),
        (-1, -2),
        (0, -2),
        (1, -2),
        (2, -1),
    ],
];

/// How many rings of cells a body of some size occupies AROUND its own centre — the shape
/// `sub_55B580`/`sub_55BAA0` (occupy/release) write into the cell table's occupant field, and the
/// shape [`footprint`] expands.
///
/// The engine spells it as two nested tests on the size code the entity handed the visitor
/// (`if (size != 0) { first ring; if (size != 2) { second ring } }`), so the mapping from a
/// `tech.txt` `size` word to a ring count is NOT ordinal — see
/// [`crate::logic::people::TechSize::occupied_rings`], which does that translation and carries the
/// enum's own out-of-order numbering.
pub const MAX_FOOTPRINT_RINGS: usize = 2;

/// Every grid cell a body centred on `(x, y)` occupies, given how many rings it spreads over
/// ([`MAX_FOOTPRINT_RINGS`] at most; a larger count is clamped, never panics).
///
/// Centre first, then the six first-ring cells in [`NEIGHBOUR_OFFSETS`] order, then the twelve
/// second-ring cells in [`SECOND_RING_OFFSETS`] order — `sub_55B580`'s own write order, so a port
/// caller that only wants "the first N" gets the same cells the engine would have written first.
/// **1 / 7 / 19 cells** for `rings` `0` / `1` / `2`.
///
/// Cells whose offset would go negative are dropped, exactly as [`neighbour`] drops them; this
/// function knows no grid, so it applies no upper bound either — [`Grid::index`]'s own bounds check
/// is what a caller holding a grid uses (the original applies NO bound at all here and writes
/// straight into the cell table, which is why a large body parked at the map edge is a hazard
/// there and simply a shorter footprint here).
#[must_use]
pub fn footprint(x: usize, y: usize, rings: usize) -> Vec<(usize, usize)> {
    let mut cells = Vec::with_capacity(1 + 6 * rings.min(MAX_FOOTPRINT_RINGS));
    cells.push((x, y));
    let mut push = |dx: i32, dy: i32| {
        let nx = x as i64 + i64::from(dx);
        let ny = y as i64 + i64::from(dy);
        if nx >= 0 && ny >= 0 {
            cells.push((nx as usize, ny as usize));
        }
    };
    if rings >= 1 {
        for &(dx, dy) in &NEIGHBOUR_OFFSETS[y & 1] {
            push(dx, dy);
        }
    }
    if rings >= 2 {
        for &(dx, dy) in &SECOND_RING_OFFSETS[y & 1] {
            push(dx, dy);
        }
    }
    cells
}

/// ⭐ **`N2`: НЕ то же самое, что [`footprint`]** — оболочка, которую перебирает `sub_55C0D0`,
/// собирая свободные клетки вокруг тела.
///
/// `[ДИЗ 0x55C130..0x55C1AB]` развилка там своя, по тому же полю прототипа `+0x30`, но ветки
/// собирают РАЗНЫЕ наборы:
///
/// ```text
/// 0x55c139  call 0x517350        ; [прототип+0x30] == 0 -- человек
/// 0x55c168    call 0x55c560(&cell,  &cell+1 )   ; ...ОДНА пара: сама клетка
/// 0x55c187  call 0x517310        ; [прототип+0x30] == 2 -- средний
/// 0x55c1ab    call 0x55c680(x, y, &out)         ; ...ШЕСТЬ пар первого кольца
///             (иначе)  call 0x55c730            ; ...ДВЕНАДЦАТЬ пар второго кольца
/// ```
///
/// ⇒ у среднего своя клетка в набор НЕ входит, у крупного не входит ни своя, ни первое кольцо.
/// [`footprint`] (занятость, `sub_55B580`) наоборот накапливает: `1` / `7` / `19` клеток.
/// Здесь — `1` / `6` / `12`.
#[must_use]
pub fn size_shell(x: usize, y: usize, rings: usize) -> Vec<(usize, usize)> {
    let offsets: &[(i32, i32)] = match rings {
        0 => return vec![(x, y)],
        1 => &NEIGHBOUR_OFFSETS[y & 1],
        _ => &SECOND_RING_OFFSETS[y & 1],
    };
    offsets
        .iter()
        .filter_map(|&(dx, dy)| {
            let nx = x as i64 + i64::from(dx);
            let ny = y as i64 + i64::from(dy);
            (nx >= 0 && ny >= 0).then_some((nx as usize, ny as usize))
        })
        .collect()
}

/// Whether `hex` can be LEFT across edge `dir` right now — [`MOVE_BLOCK_THRESHOLD`], the runtime
/// rule. `dir % 6` so an out-of-range direction wraps rather than panics, matching [`neighbour`].
/// Reads only `hex`'s own side of the edge — see the module doc's note on one-way edges.
#[must_use]
pub fn edge_passable(hex: &Hex, dir: usize) -> bool {
    hex.costs[dir % EDGES] < MOVE_BLOCK_THRESHOLD
}

/// Whether every one of `hex`'s six edges is at least [`SEAL_SOLID_THRESHOLD`] — `sub_43A950`'s
/// "solid" predicate, the load-time rule [`seal_solid_hexes`] applies.
#[must_use]
pub fn hex_is_solid(hex: &Hex) -> bool {
    hex.costs.iter().all(|&cost| cost >= SEAL_SOLID_THRESHOLD)
}

/// World-space centre of grid hex `(x, y)` at height `z` — `X = x + 0.5*(y&1)`, `Y = y * sqrt(3)/2`,
/// `Z` unconverted. Matches every shipped `.grid` centre exactly (see `logic_hex.rs`'s corpus gate);
/// use this to derive a position from grid coordinates alone (e.g. a pathfinder's own output) rather
/// than reading [`Hex::center`] back out of an already-parsed [`Grid`].
#[must_use]
pub fn hex_to_world(x: usize, y: usize, z: f32) -> [f32; 3] {
    let odd_row_shift = if y & 1 == 1 { 0.5 } else { 0.0 };
    [x as f32 + odd_row_shift, y as f32 * HEX_STEP_Y, z]
}

/// `sub_40E9F0`: the RAW grid coordinates world point `(wx, wy)` falls in — not bounds-checked
/// against any particular grid's `width`/`height` at all, so the result can be negative or past a
/// real map's edge; see the module doc for the open `fract`-vs-`modf` risk this carries forward from
/// Hex-Rays, and for the `wx >= -0.5` domain this function is only known-good over.
/// [`Grid::world_to_hex`] is the bounds-checked, indexed form built on top of this.
#[must_use]
pub fn world_to_hex_coords(wx: f32, wy: f32) -> (i32, i32) {
    let t = R + wy;
    let dr = (IDP * t).floor();
    let mut y = 2 * (dr as i32);
    let local = t - dr * DP; // in [0, DP)
    let mut fx = 0.5 + wx;

    if local >= R - HR {
        if local >= HR + R {
            if local >= 2.0 * R {
                y += 1;
            } else {
                // Diagonal zone on the TOP edge of the double-row band.
                let f = fx.fract();
                let edge = if f >= 0.5 { (f - 1.0) * -R } else { f * R };
                if local - (HR + R) > edge {
                    y += 1;
                }
            }
        }
    } else {
        // Diagonal zone on the BOTTOM edge of the double-row band.
        let f = fx.fract();
        let edge = if f >= 0.5 {
            (f - 0.5) * R
        } else {
            (f - 0.5) * -R
        };
        if local <= edge {
            y -= 1;
        }
    }

    if y & 1 != 0 {
        fx -= 0.5; // undo the odd row's world-space shift before flooring to a column index
    }
    (fx.floor() as i32, y)
}

/// Reproduces `sub_532750`'s post-load pass (Hex-Rays pseudocode, lines ~601–640; **not verified
/// against the disassembly**). For every hex where [`hex_is_solid`] holds, the original writes
/// [`SEALED_COST`] into the return edge — `(d + 3) % 6`, i.e. [`opposite`] — of each of that hex's
/// six neighbours, sealing every entrance INTO the solid hex from outside even when a neighbour's own
/// recorded cost into it was lower.
///
/// **Traversal order is part of the behaviour, not an implementation detail — this is a single
/// SEQUENTIAL pass over the live array, not a two-phase snapshot-then-apply.** The original's outer
/// loop walks `x`, inner loop walks `y` (`v13[1]`/`v13[2]` in the Hex-Rays pseudocode), and its
/// "is this hex solid" predicate (`sub_43A950`) reads costs directly out of the same array earlier
/// iterations have already written into. Because [`super::grid::Grid::index`] already stores the
/// file x-major (`n = x*height + y`), walking file index `0..len` in order performs exactly that
/// external-x/internal-y traversal, so this function does not need to reconstruct `x`/`y` loops by
/// hand — it just must NOT collect the "solid" set up front before mutating, or it silently drops a
/// real cascade: a hex that is only "solid" BECAUSE an earlier hex in traversal order already sealed
/// one of its edges to `100` still seals ITS OWN neighbours in turn, same as the original. Measured
/// on the shipped corpus: this cascade changes the result on exactly 9 hexes across 2 maps
/// (`police_dept`: 2, `radar`: 7) relative to a snapshot-based version — always in the direction of
/// sealing MORE, i.e. a snapshot implementation leaves real walls open that the original closes. See
/// `logic_hex.rs`'s `sealing_cascades_the_same_way_a_hex_becoming_solid_mid_pass_does` corpus check.
///
/// A hex whose neighbour lies off the grid entirely (an edge hex) simply has nothing sealed on that
/// side — matching the loader, which only ever touches hexes that exist.
///
/// Prefer [`SealedGrid::seal`] over calling this directly: it returns a value whose TYPE says the
/// seal has run, so a caller that forgot to seal — and would otherwise silently path through a wall
/// — cannot type-check. This free function stays available for tests and for callers building their
/// own wrapper, but [`SealedGrid`] is the one this crate's own pathfinding is meant to consume.
pub fn seal_solid_hexes(grid: &mut Grid) {
    for index in 0..grid.hexes.len() {
        if !hex_is_solid(&grid.hexes[index]) {
            continue;
        }
        // `grid.coords`/`grid.neighbour` only need `&self`, so this borrow ends before the mutable
        // write below -- no simultaneous borrow of `grid.hexes` in two modes.
        let Some((x, y)) = grid.coords(index) else {
            continue;
        };
        for dir in 0..EDGES {
            if let Some(neighbour_index) = grid.neighbour(x, y, dir) {
                grid.hexes[neighbour_index].costs[opposite(dir)] = SEALED_COST;
            }
        }
    }
}

/// A [`Grid`] that has had [`seal_solid_hexes`] applied — the loader-equivalent form pathfinding (and
/// any other runtime consumer that cares about passability) should hold onto, rather than a bare
/// [`Grid`] fresh out of [`Grid::parse`]. The distinction exists so "forgot to seal" is a type error
/// instead of a silent path through a wall the original engine treats as solid — both reviewers of
/// this module flagged the raw/sealed ambiguity as the module's biggest remaining risk.
///
/// Deliberately `Deref`-only (no `DerefMut`): nothing can reach back into the sealed costs and mutate
/// them through this handle, so once a `SealedGrid` exists its seal cannot be silently invalidated.
/// Mutate the source [`Grid`] BEFORE sealing it, not after.
///
/// [`Grid::parse`] itself still returns a bare, unsealed [`Grid`] — the parser stays pinned to the
/// file's raw contents for its own tests and any future oracle capture (see the module doc); wrap the
/// result in [`SealedGrid::seal`] at the point a caller actually needs loader-equivalent data.
#[derive(Debug, Clone, PartialEq)]
pub struct SealedGrid(Grid);

impl SealedGrid {
    /// Applies [`seal_solid_hexes`] to `grid` and returns a handle whose TYPE records that it ran.
    #[must_use]
    pub fn seal(mut grid: Grid) -> Self {
        seal_solid_hexes(&mut grid);
        SealedGrid(grid)
    }

    /// Discards the sealed/raw distinction and hands back the plain [`Grid`] — for a caller that
    /// genuinely needs to store both forms, or hand the sealed data to code that predates this type.
    #[must_use]
    pub fn into_inner(self) -> Grid {
        self.0
    }

    /// Write access for the ONE mutation the original performs on already-sealed cell data:
    /// `sub_437170` (`0x437170`) rewrites a hex's six edge costs every time a door or a lift
    /// changes state, long after the loader's seal has run. The seal is a load-time pass, not an
    /// invariant the engine maintains, so a door opening genuinely edits this table in place.
    ///
    /// Deliberately a named method rather than a `DerefMut` impl: this is the door path
    /// ([`crate::logic::doors::write_edges`]), spelled out, and not general write access that
    /// would let any caller silently invalidate the seal — which is exactly what this type's own
    /// doc comment says must not be possible.
    pub fn door_edges_mut(&mut self) -> &mut Grid {
        &mut self.0
    }
}

impl std::ops::Deref for SealedGrid {
    type Target = Grid;

    fn deref(&self) -> &Grid {
        &self.0
    }
}

impl Grid {
    /// Bounds-checked index of the hex containing world point `(wx, wy)`, or `None` when
    /// [`world_to_hex_coords`] lands outside `0..width` × `0..height`.
    #[must_use]
    pub fn world_to_hex(&self, wx: f32, wy: f32) -> Option<usize> {
        let (x, y) = world_to_hex_coords(wx, wy);
        let x = usize::try_from(x).ok()?;
        let y = usize::try_from(y).ok()?;
        self.index(x, y)
    }

    /// Index of the neighbour of `(x, y)` in direction `dir`, or `None` when that neighbour is off
    /// this grid (either past `0` or past `width`/`height`).
    #[must_use]
    pub fn neighbour(&self, x: usize, y: usize, dir: usize) -> Option<usize> {
        let (nx, ny) = neighbour(x, y, dir)?;
        self.index(nx, ny)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(costs: [i32; EDGES]) -> Hex {
        Hex {
            center: [0.0; 3],
            costs,
            property: None,
        }
    }

    // -----------------------------------------------------------------------------------------
    // direction table
    // -----------------------------------------------------------------------------------------

    #[test]
    fn even_row_neighbour_offsets_match_the_spec_table() {
        assert_eq!(neighbour(5, 4, 0), Some((6, 4)));
        assert_eq!(neighbour(5, 4, 1), Some((5, 5)));
        assert_eq!(neighbour(5, 4, 2), Some((4, 5)));
        assert_eq!(neighbour(5, 4, 3), Some((4, 4)));
        assert_eq!(neighbour(5, 4, 4), Some((4, 3)));
        assert_eq!(neighbour(5, 4, 5), Some((5, 3)));
    }

    #[test]
    fn odd_row_neighbour_offsets_match_the_spec_table() {
        assert_eq!(neighbour(5, 5, 0), Some((6, 5)));
        assert_eq!(neighbour(5, 5, 1), Some((6, 6)));
        assert_eq!(neighbour(5, 5, 2), Some((5, 6)));
        assert_eq!(neighbour(5, 5, 3), Some((4, 5)));
        assert_eq!(neighbour(5, 5, 4), Some((5, 4)));
        assert_eq!(neighbour(5, 5, 5), Some((6, 4)));
    }

    // -----------------------------------------------------------------------------------------
    // M10: the occupancy footprint (`sub_55B580` / `sub_55C680` / `sub_55C730`)
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_footprint_is_one_seven_or_nineteen_cells() {
        assert_eq!(footprint(5, 4, 0).len(), 1);
        assert_eq!(footprint(5, 4, 1).len(), 7);
        assert_eq!(footprint(5, 4, 2).len(), 19);
        assert_eq!(footprint(5, 5, 2).len(), 19, "odd rows count the same");
    }

    #[test]
    fn a_footprint_starts_at_its_own_centre_and_never_repeats_a_cell() {
        for (x, y) in [(5, 4), (5, 5), (9, 12), (2, 7)] {
            let cells = footprint(x, y, 2);
            assert_eq!(cells[0], (x, y), "the centre is written first");
            let unique: std::collections::BTreeSet<_> = cells.iter().copied().collect();
            assert_eq!(unique.len(), cells.len(), "no cell is claimed twice");
        }
    }

    /// The first ring is exactly the six [`neighbour`]s, in [`neighbour`] order -- the engine reads
    /// `sub_55C680` off the SAME `dword_703FB0` table this module already uses for stepping, so the
    /// two must not be allowed to drift apart.
    #[test]
    fn the_first_ring_is_the_six_neighbours_in_direction_order() {
        for (x, y) in [(5, 4), (5, 5)] {
            let expected: Vec<(usize, usize)> = (0..EDGES)
                .map(|dir| neighbour(x, y, dir).expect("in range"))
                .collect();
            assert_eq!(footprint(x, y, 1)[1..], expected[..]);
        }
    }

    /// Every second-ring cell is two steps out and none of them is a first-ring cell — the check
    /// that would catch a transcription slip in [`SECOND_RING_OFFSETS`] (read out of the PE image
    /// at `dword_704010`), on BOTH row parities, since the two tables genuinely differ.
    #[test]
    fn the_second_ring_is_two_steps_out_on_both_parities() {
        for (x, y) in [(9, 12), (9, 13)] {
            let inner: std::collections::BTreeSet<(usize, usize)> =
                footprint(x, y, 1).into_iter().collect();
            let outer: Vec<(usize, usize)> = footprint(x, y, 2)[7..].to_vec();
            assert_eq!(outer.len(), 12);
            for cell in &outer {
                assert!(
                    !inner.contains(cell),
                    "{cell:?} is already a first-ring cell"
                );
                // Two steps out means: reachable from SOME first-ring cell in one more step.
                let reachable = inner
                    .iter()
                    .any(|&(ix, iy)| (0..EDGES).any(|dir| neighbour(ix, iy, dir) == Some(*cell)));
                assert!(reachable, "{cell:?} is not one step past the first ring");
            }
        }
    }

    #[test]
    fn a_footprint_at_the_grid_origin_drops_the_cells_that_would_go_negative() {
        let cells = footprint(0, 0, 2);
        assert_eq!(cells[0], (0, 0));
        assert!(
            cells.len() < 19,
            "cells with a negative offset must be dropped, not wrapped"
        );
    }

    #[test]
    fn asking_for_more_rings_than_exist_is_clamped_rather_than_a_panic() {
        assert_eq!(footprint(5, 4, 99), footprint(5, 4, MAX_FOOTPRINT_RINGS));
    }

    #[test]
    fn opposite_of_every_direction_is_three_steps_around() {
        assert_eq!(
            (0..EDGES).map(opposite).collect::<Vec<_>>(),
            [3, 4, 5, 0, 1, 2]
        );
    }

    #[test]
    fn walking_a_direction_then_its_opposite_returns_to_the_start_even_row() {
        for dir in 0..EDGES {
            let (nx, ny) = neighbour(5, 4, dir).expect("in range");
            assert_eq!(
                neighbour(nx, ny, opposite(dir)),
                Some((5, 4)),
                "dir {dir} did not round-trip from an even row"
            );
        }
    }

    #[test]
    fn walking_a_direction_then_its_opposite_returns_to_the_start_odd_row() {
        for dir in 0..EDGES {
            let (nx, ny) = neighbour(5, 5, dir).expect("in range");
            assert_eq!(
                neighbour(nx, ny, opposite(dir)),
                Some((5, 5)),
                "dir {dir} did not round-trip from an odd row"
            );
        }
    }

    #[test]
    fn a_neighbour_that_would_go_negative_is_none() {
        // Direction 3 (west) from column 0 has nowhere to go.
        assert_eq!(neighbour(0, 4, 3), None);
        assert_eq!(
            neighbour(4, 0, 4),
            None,
            "dir 4 goes north-west on an even row"
        );
    }

    #[test]
    fn an_out_of_range_direction_wraps_rather_than_panics() {
        assert_eq!(neighbour(5, 4, 6), neighbour(5, 4, 0));
        assert_eq!(neighbour(5, 4, 7), neighbour(5, 4, 1));
    }

    // -----------------------------------------------------------------------------------------
    // thresholds
    // -----------------------------------------------------------------------------------------

    #[test]
    fn zero_cost_is_passable_and_a_hundred_is_a_wall() {
        let h = hex([0, 0, 0, 0, 0, 0]);
        assert!(edge_passable(&h, 0));
        let wall = hex([100, 100, 100, 100, 100, 100]);
        assert!(!edge_passable(&wall, 0));
    }

    #[test]
    fn the_move_threshold_is_exactly_eighty() {
        let just_under = hex([79, 79, 79, 79, 79, 79]);
        let at_threshold = hex([80, 80, 80, 80, 80, 80]);
        assert!(edge_passable(&just_under, 3));
        assert!(!edge_passable(&at_threshold, 3));
    }

    #[test]
    fn move_threshold_lookup_wraps_the_direction_index() {
        let h = hex([1, 2, 3, 4, 5, 6]);
        assert_eq!(edge_passable(&h, 0), edge_passable(&h, 6));
    }

    #[test]
    fn hex_is_solid_needs_every_edge_over_the_seal_threshold() {
        assert!(hex_is_solid(&hex([50, 50, 50, 50, 50, 50])));
        assert!(hex_is_solid(&hex([100, 100, 100, 100, 100, 100])));
        assert!(!hex_is_solid(&hex([49, 100, 100, 100, 100, 100])));
    }

    #[test]
    fn a_hex_solid_by_the_seal_threshold_can_still_have_a_passable_edge() {
        // 60 is >= SEAL_SOLID_THRESHOLD (50) but < MOVE_BLOCK_THRESHOLD (80): this hex is "solid"
        // for sealing purposes even though every one of its edges is still individually crossable
        // right now -- the two thresholds are independent, not nested.
        let sixty = hex([60, 60, 60, 60, 60, 60]);
        assert!(hex_is_solid(&sixty));
        assert!(edge_passable(&sixty, 0));
        // Edges of 49 are under BOTH thresholds -- not solid, not blocked.
        assert!(!hex_is_solid(&hex([49, 49, 49, 49, 49, 49])));
        assert!(edge_passable(&hex([49; EDGES]), 0));
    }

    // -----------------------------------------------------------------------------------------
    // hex <-> world
    // -----------------------------------------------------------------------------------------

    #[test]
    fn hex_to_world_matches_the_even_and_odd_row_shift() {
        assert_eq!(hex_to_world(0, 0, 1.5), [0.0, 0.0, 1.5]);
        assert_eq!(hex_to_world(1, 0, 0.0), [1.0, 0.0, 0.0]);
        // The doc example: h_house.grid's 77th record (index 77, x=1 y=0) sits at (1.0, 0.0, ...)
        // right after the 76th (index 76, x=0 y=76) -- a fresh column, not a continued row.
        assert_eq!(hex_to_world(0, 76, 0.0)[1], 76.0 * HEX_STEP_Y);
        let odd = hex_to_world(3, 1, 0.0);
        assert_eq!(odd, [3.5, HEX_STEP_Y, 0.0]);
    }

    #[test]
    fn world_to_hex_coords_round_trips_every_synthetic_centre() {
        for y in 0..40usize {
            for x in 0..40usize {
                let [wx, wy, _] = hex_to_world(x, y, 0.0);
                assert_eq!(
                    world_to_hex_coords(wx, wy),
                    (x as i32, y as i32),
                    "({x}, {y}) -> world ({wx}, {wy}) did not round-trip"
                );
            }
        }
    }

    #[test]
    fn world_to_hex_coords_is_well_behaved_at_the_very_edge_of_its_domain() {
        // wx = -0.5 is the documented boundary (fx = 0.5 + wx = 0.0, still non-negative); a small
        // step still inside the domain (wy = 0.0 keeps both cases in the flat middle band, so
        // neither diagonal branch even runs) behaves like any other one-hex-wide step.
        assert_eq!(world_to_hex_coords(-0.6, 0.0), (-1, 0));
        assert_eq!(world_to_hex_coords(-0.4, 0.0), (0, 0));
    }

    #[test]
    fn world_to_hex_coords_is_unreliable_below_the_documented_domain() {
        // Regression-pin, not a claim of correctness: once wx < -0.5, `fx = 0.5 + wx` goes negative
        // and `f32::fract`'s sign-follows-input behaviour reads the wrong side of the diagonal-zone
        // edge test. The signature of this: a 0.02-wide step across wx = -0.5 (a fiftieth of a hex)
        // jumps the answer a WHOLE column, something no 0.02 step safely inside the domain ever
        // does (see `world_to_hex_coords_is_well_behaved_at_the_very_edge_of_its_domain` for the
        // in-domain contrast). If this test's exact numbers ever need to change because the
        // underlying formula got fixed, that is progress, not a regression -- update the doc's
        // domain note along with it.
        assert_eq!(world_to_hex_coords(-0.51, -2.0), (-1, -2));
        assert_eq!(
            world_to_hex_coords(-0.49, -2.0),
            (0, -2),
            "a 0.02 step must not jump a whole column -- this is the wx < -0.5 domain violation"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Grid::index / Grid::coords / Grid::hex (x-major layout)
    // -----------------------------------------------------------------------------------------

    fn synthetic_grid(width: usize, height: usize) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: hex_to_world(x, y, 0.0),
                    costs: [0; EDGES],
                    property: None,
                });
            }
        }
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        }
    }

    #[test]
    fn grid_hex_uses_x_major_indexing() {
        // width=57, height=77: file index 77 is (x=1, y=0), matching the doc's h_house example.
        let grid = synthetic_grid(57, 77);
        assert_eq!(grid.index(1, 0), Some(77));
        assert_eq!(grid.hex(1, 0).unwrap().center, hex_to_world(1, 0, 0.0));
        assert_eq!(grid.coords(77), Some((1, 0)));
        assert_eq!(grid.coords(76), Some((0, 76)));
    }

    #[test]
    fn grid_world_to_hex_finds_every_synthetic_centre() {
        let grid = synthetic_grid(12, 9);
        for (index, h) in grid.hexes.iter().enumerate() {
            assert_eq!(
                grid.world_to_hex(h.center[0], h.center[1]),
                Some(index),
                "hex {index} did not round-trip through Grid::world_to_hex"
            );
        }
    }

    #[test]
    fn grid_world_to_hex_is_none_past_the_edge() {
        let grid = synthetic_grid(4, 4);
        assert_eq!(grid.world_to_hex(-10.0, -10.0), None);
        assert_eq!(grid.world_to_hex(1000.0, 1000.0), None);
    }

    // -----------------------------------------------------------------------------------------
    // seal_solid_hexes
    // -----------------------------------------------------------------------------------------

    #[test]
    fn sealing_blocks_the_neighbours_entrance_but_not_their_other_edges() {
        // A 3x1 line: hex 1 is fully solid (all edges 100); hex 0 and hex 2 start open.
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[1].costs = [100; EDGES];
        grid.hexes[0].costs = [0; EDGES];
        grid.hexes[2].costs = [0; EDGES];
        seal_solid_hexes(&mut grid);
        // hex 0's direction-0 edge (east, toward hex 1) must now be sealed...
        assert_eq!(grid.hexes[0].costs[0], 100);
        // ...but its other edges are untouched.
        assert!(grid.hexes[0].costs[1..].iter().all(|&c| c == 0));
        // hex 2's direction-3 edge (west, toward hex 1) must also be sealed.
        assert_eq!(grid.hexes[2].costs[3], 100);
        assert!(grid.hexes[2].costs[..3].iter().all(|&c| c == 0));
    }

    #[test]
    fn sealing_leaves_a_non_solid_hexs_neighbours_untouched() {
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[1].costs = [49, 100, 100, 100, 100, 100]; // one edge under the seal threshold
        grid.hexes[0].costs = [0; EDGES];
        grid.hexes[2].costs = [0; EDGES];
        seal_solid_hexes(&mut grid);
        assert!(grid.hexes[0].costs.iter().all(|&c| c == 0));
        assert!(grid.hexes[2].costs.iter().all(|&c| c == 0));
    }

    #[test]
    fn sealing_a_hex_at_the_edge_of_the_grid_does_not_panic() {
        // A single solid hex with no neighbours at all must be a no-op, not a crash.
        let mut grid = synthetic_grid(1, 1);
        grid.hexes[0].costs = [100; EDGES];
        seal_solid_hexes(&mut grid); // must not panic
        assert_eq!(grid.hexes[0].costs, [100; EDGES]);
    }

    #[test]
    fn seal_threshold_is_fifty_not_eighty() {
        // An edge of exactly 50 makes the hex solid; one of exactly 49 does not, per SEAL_SOLID_THRESHOLD.
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[1].costs = [50; EDGES];
        grid.hexes[0].costs = [0; EDGES];
        seal_solid_hexes(&mut grid);
        assert_eq!(
            grid.hexes[0].costs[0], 100,
            "50 is already solid by the seal rule"
        );
    }

    #[test]
    fn sealing_cascades_when_a_hex_only_becomes_solid_mid_pass() {
        // Three hexes in a row: hex 0 is solid outright. Hex 1 is NOT solid on the raw data (its
        // west edge, dir 3, is 1 -- well under the seal threshold) but every one of its OTHER five
        // edges already sits at exactly the seal threshold (50). Processing hex 0 first (traversal
        // order 0, 1, 2, matching the file's own x-major order) seals hex 1's dir-3 edge to 100,
        // which makes hex 1 SOLID for the rest of this very pass -- so hex 1 must, in turn, seal
        // hex 2's return edge. A two-phase "collect solid hexes up front, then apply" implementation
        // misses this: hex 1 was never solid in the pre-mutation snapshot, so hex 2 stays open.
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[0].costs = [100; EDGES];
        grid.hexes[1].costs = [50, 50, 50, 1, 50, 50];
        grid.hexes[2].costs = [0; EDGES];

        seal_solid_hexes(&mut grid);

        assert_eq!(
            grid.hexes[1].costs[3], 100,
            "hex 0 must seal hex 1's west edge first"
        );
        assert_eq!(
            grid.hexes[2].costs[3], 100,
            "hex 1, now solid mid-pass, must cascade and seal hex 2's west edge too -- a \
             snapshot-based seal would leave this at 0"
        );
    }

    // -----------------------------------------------------------------------------------------
    // SealedGrid
    // -----------------------------------------------------------------------------------------

    #[test]
    fn sealed_grid_applies_the_same_seal_as_the_free_function() {
        let mut expected = synthetic_grid(3, 1);
        expected.hexes[1].costs = [100; EDGES];
        expected.hexes[0].costs = [0; EDGES];
        expected.hexes[2].costs = [0; EDGES];
        seal_solid_hexes(&mut expected);

        let mut raw = synthetic_grid(3, 1);
        raw.hexes[1].costs = [100; EDGES];
        raw.hexes[0].costs = [0; EDGES];
        raw.hexes[2].costs = [0; EDGES];
        let sealed = SealedGrid::seal(raw);

        assert_eq!(sealed.hexes, expected.hexes);
    }

    #[test]
    fn sealed_grid_derefs_to_the_underlying_grid() {
        let grid = synthetic_grid(2, 1);
        let sealed = SealedGrid::seal(grid);
        // Deref gives read access to ordinary Grid methods without unwrapping.
        assert_eq!(sealed.hexes.len(), 2);
        assert_eq!(sealed.width, 2);
    }

    #[test]
    fn sealed_grid_into_inner_hands_back_a_plain_grid() {
        let grid = synthetic_grid(2, 1);
        let sealed = SealedGrid::seal(grid);
        let plain: Grid = sealed.into_inner();
        assert_eq!(plain.width, 2);
    }
}
