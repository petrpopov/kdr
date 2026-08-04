//! Pathfinding over a [`SealedGrid`] — `PassFieldCalcer` / `PathCalcer` / `AccessibilityCalcer`
//! from the original, reproduced as ONE data structure ([`PassField`]) with three read-only
//! queries on it, because that is what the original actually is: a single wave-search field that
//! gets filled once and then consulted three different ways. There is no A*, no priority queue,
//! and no early exit — see the "why not something smarter" section below before changing any of
//! this. Evidence for every address cited in this module lives in `recon/annotations/kdgame.jsonl`.
//!
//! # The pipeline, and how solid the evidence for each stage is
//!
//! ```text
//! PassFieldCalcer (sub_55A080) -> floods a distance field over the WHOLE map, BFS by levels
//! PathCalcer      (sub_55A720) -> descends the ALREADY-FILLED field from a target back to a start
//! AccessibilityCalcer (sub_530530) -> reads the "what did the wave hit" table the flood built
//! ```
//! **`sub_55A080` (the flood) is Hex-Rays pseudocode only** — the recon note for this address is
//! marked `partial`, ending "Hex-Rays only, not disassembled". [`PassField::compute`] reproduces
//! that pseudocode as literally as this port can manage, but nobody has walked its actual x86
//! instructions. **`sub_55A720` (the descent) has since been fully disassembled** (a follow-up
//! recon pass, instruction addresses cited throughout [`PassField::path_to`]'s own doc) — its
//! semantics are settled fact, not inference, and the "exact semantics" section below is written
//! accordingly. `sub_530530` (`AccessibilityCalcer`) remains Hex-Rays only.
//!
//! [`PassField::compute`] is the first stage, [`PassField::path_to`] the second,
//! [`PassField::accessible`] the third. All three share one [`PassField`] because the original
//! shares one `dist` array and one blocker table between them — a caller that wants a path AND an
//! accessibility check for the same turn computes the field exactly once, same as the original.
//!
//! # Why not A*, a priority queue, or graded edge costs (read this before "improving" it)
//!
//! * **The flood is a flat, unweighted BFS.** `sub_55A080`'s own inner loop computes `nd =
//!   cell(p).dist + 1` unconditionally for every passable step — never `dist + edge_cost`. The
//!   `0..100` numbers [`super::grid::Hex::costs`] carries are read exactly ONCE per edge, as a
//!   boolean via [`hex::edge_passable`] (`< 80` = can step, `>= 80` = can't); nothing in the
//!   original's disassembly ever adds, compares, or otherwise treats that number as a weight. A
//!   Dijkstra/A* reimplementation that used the cost as a step weight would find genuinely
//!   different shortest paths on any map where a `1..79` "penalised but passable" edge exists —
//!   silently more faithful-LOOKING, but not what the original computes. A mutation that adds the
//!   edge cost into `nd` (`nd = dist[p] + 1 + costs[dir]`) does not just find different paths — it
//!   breaks [`PassField::path_to`]'s own termination invariant (a hex's `dist` no longer differs
//!   from its true predecessor's by exactly `1`), which is exactly why the guard in
//!   [`PassField::path_to`] exists: see its own doc.
//! * **The flood is not bounded by a movement-point limit.** `limit` (an argument to the
//!   original's `sub_55A080`, already in HEXES — `sub_581A90` divides the caller's MP by the
//!   per-hex MP cost before calling in, that division is M5.5's job, not this module's) only ever
//!   gates which hexes get pushed into a separate "border" collection the original builds
//!   alongside the field ([`PassField::border`]). The field itself — `cell(*).dist` — is written
//!   for every reachable hex on the map, however far. [`PassField::reachable`] reproduces the
//!   OBSERVABLE effect (a hex is "in the zone" iff `dist <= limit`) as a predicate over the
//!   finished field, which is why [`PassField::compute`] has no `limit` parameter anywhere near
//!   it — adding one, or stopping the flood early once every hex within some radius is filled,
//!   would be a plausible "obvious" optimisation that quietly changes nothing here (the predicate
//!   gives the same answer either way) but would make [`the_wave_is_not_truncated_by_any_limit`]
//!   (tests) false. Keep the flood unbounded.
//! * **No priority queue.** Every step costs exactly 1, so a level-order (two-frontier) BFS visits
//!   every hex in true shortest-hop order without one — the original's own `swap(cur, next)`
//!   two-buffer structure (mirrored here by `current`/`next`) is not a missing optimisation, it is
//!   the whole algorithm.
//!
//! # Three things this module deliberately does NOT reproduce
//!
//! 1. **The occupancy exception.** `sub_55AC80` lets a step into an occupied hex through anyway
//!    when the mover's own "side" is 4 (the player) and `sub_576A80(occupant) &&
//!    !sub_5172E0(occupant, 512)` both hold — two predicates whose semantics were not recovered by
//!    recon (plausibly "is this occupant an ally/vehicle" and "is it currently incapacitated", but
//!    that is a guess, not a finding). [`PassField::compute`]'s `occupant` closure always blocks a
//!    hex it reports as occupied, full stop; a future session that recovers those two predicates
//!    can layer the exception on top of the closure the caller supplies without touching this
//!    module.
//! 2. **`AccessibilityCalcer`'s `globalFlag`** (`sub_5C3800`) is accepted as a plain `bool`
//!    argument to [`PassField::accessible`] rather than computed. M5.7's recon settled WHAT the flag
//!    is (recon note `0x5C3800`, status `partial`, **Hex-Rays only**): it is combat mode inverted —
//!    `sub_530530` gates on `sub_5C3800() || cost <= budget + 1`, so OUT OF COMBAT every reachable
//!    hex is accessible regardless of price, which is exactly what the older
//!    `all_visible_when_moves_unlimited` / `VisMapDetails::UnlimitedMovesSpectator` lead was pointing
//!    at. `crate::level::scene::GameScene` derives it live from vision (its own `combat_mode` field);
//!    the parameter here stays a parameter because THIS module has no business consulting a global.
//!    Nothing calls [`PassField::accessible`] in this port yet — `GameScene`'s own move-range overlay
//!    applies the same rule through `GameScene::overlay_anchor_budget_hexes` instead (an unbounded
//!    budget out of combat) — so the flag reaches the port through that path, not this one.
//! 3. **A second flood entry point for multi-hex trails (vehicles).** `sub_55D4C0` calls into
//!    `sub_55A3D0`, reached through the same vtable slot family as the flood (`0x6935B8`) but
//!    building a footprint bigger than one hex per step. Vehicles enter the port's own scope in
//!    M5 (`docs/roadmap.md`'s own module list), so this is a real, near-term gap, not a
//!    speculative one — flagged here rather than silently absent.
//!
//! # Doors and other dynamic passability (not here — laying the shape only)
//!
//! The original's door toggle (`sub_437170`) rewrites a hex's stored edge cost at runtime — `open`
//! writes `0`, closed writes `100`, on BOTH the door hex's own edge and the neighbour's return edge
//! (`(d+3)%6`), and **opening a door destroys whatever non-`0` terrain cost that edge used to
//! carry** (it does not restore it on closing either — the write is unconditional, not a
//! save/restore). This module does not implement that: [`PassField::compute`] takes a
//! [`SealedGrid`] as-is, so a caller that wants a door to matter is expected to hand in a grid
//! whose edge costs already reflect the door's current state (or a fresh [`SealedGrid`] rebuilt
//! after the door toggles). The `occupant` closure is the other half of "passability supplied from
//! outside" — a blocking NPC/vehicle is a runtime fact this module has no business hardcoding.
//!
//! # Which check runs first in the flood: edge, or occupancy? (undetermined)
//!
//! [`PassField::compute`] checks [`hex::edge_passable`] before calling `occupant` — a hex behind a
//! closed door is never even asked whether something stands on it, so an entity there is NEVER
//! recorded in the blocker table (and [`PassField::accessible`] answers `false` for it, even with
//! `global = true`, since the blocker-table lookup itself fails first). The reverse order would
//! record it. Nothing in `sub_55AC80`'s Hex-Rays pseudocode pins which check the original runs
//! first, so this is this port's own arbitrary choice — worth knowing for M5.5/M6, where "can I
//! attack the guard behind that door" is exactly the question [`PassField::accessible`] answers.
//!
//! # Exact semantics of `PathCalcer`'s descent (confirmed via disassembly)
//!
//! `sub_55A720` is now fully disassembled (not Hex-Rays pseudocode — see the module's own opening
//! section on evidence quality). [`PassField::path_to`] reproduces it instruction for instruction,
//! not the earlier "keep `d` fixed for the whole scan" design this port shipped first (see below
//! for why that first design existed and why it was wrong).
//!
//! For ONE outer-loop iteration, scanning the six neighbours of the CURRENT centre `(x, y)`:
//!
//! * **`best` starts AS the centre itself** (`0x55A77F`/`0x55A782` initialise it to `(x, y)`) —
//!   not `None`, not "undefined". A same-tier side step is only ever taken if it beats the
//!   CENTRE's own squared distance to `ref`, which matters on the very first iteration of a fresh
//!   trace (`ref == (x, y)`, so the centre's own distance to `ref` is `0` — no same-tier neighbour
//!   can ever beat that, so the strict-descent branch below is the only way to move at all).
//! * **Per direction, in order `0..6`**: bounds-check the offset (`sub_533F30`, a pure
//!   in-range check that never reads a cell); if in range, look the neighbour up
//!   (`ptr < cells.end()`, i.e. [`Grid::index`](super::grid::Grid::index)'s own bounds check);
//!   read its `dist` (`nd`); skip if `nd == -1` (never reached by the flood).
//! * **`nd + 1 == d`** (`0x55a831`/`0x55a833`): accept UNCONDITIONALLY — no geometric comparison
//!   against the current `best` at all (`0x55a869`: `d <- nd` happens immediately, before the
//!   direction loop even advances). This is the single fact this port's FIRST design got wrong:
//!   it assumed a comparison had to happen here for correctness (see below). It does not, because
//!   of the next point.
//! * **The scan centre `(x, y)` itself is READ-ONLY for the whole scan** — the variables that hold
//!   it (`var_10`/`var_14` in the disassembly) are only ever WRITTEN once, at the very end of the
//!   OUTER loop (`0x55A8A4`/`0x55A8AA`), and every per-direction neighbour offset is computed from
//!   the SAME `var_14` reloaded fresh each inner-loop iteration (`0x55a88c`). So even though `d`
//!   can drop by more than one level within a single scan (see next point), every candidate
//!   examined in that scan is still, unconditionally, a genuine geometric neighbour of the ONE
//!   fixed centre — never of some earlier-accepted candidate. `d` dropping fast cannot make the
//!   scan "walk into" a hex two hops away.
//! * **`d` can drop MULTIPLE times within one scan.** Once the strict branch fires and lowers `d`,
//!   a LATER direction in the SAME scan is judged against the NEW, lower `d` — if that later
//!   neighbour's `dist` happens to satisfy `nd + 1 == (the now-lower d)` too (a real, if unusual,
//!   possibility: a hex that is coincidentally several tiers closer than the centre, reachable
//!   only because the DIRECT edge to it is sealed so the flood never used it), it is ALSO accepted
//!   unconditionally, dropping `d` again — and if `d` reaches `0` mid-scan, the direction loop
//!   itself breaks early (`0x55a7c4`). This can and does happen on real shipped data (see
//!   `tests::a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan`) — it is not
//!   a defect, it is the literal algorithm, and — per the point above — it never selects a hex
//!   that is not the centre's OWN neighbour, so it can never insert a non-adjacent hex into the
//!   path.
//! * **`nd == d`** (using whatever `d` is AT THAT POINT in the scan, post any earlier mutation):
//!   tie-break. Compare `sqDist(candidate, ref)` against `sqDist(best, ref)` — `best` being
//!   whatever this scan has accepted so far, centre or otherwise, NOT the centre alone — with a
//!   strict `<` (`0x55a861 jge` rejects on `>=`, so an exact tie keeps the EARLIER pick, i.e. the
//!   lower direction index, or whatever was `best` already). On acceptance, `d` itself is
//!   unchanged (only strict descent ever lowers it); the disassembly's own `var_18` save/restore
//!   around this branch (`0x55a86f`/`0x55a87d`) is register reuse for the comparison's scratch
//!   arithmetic, not a semantic mutation of `d`.
//! * **After the full six-direction scan**: if nothing beat the centre (`found == 0`, `0x55a89e`),
//!   the original stops with whatever partial output it already has; this port treats that as a
//!   broken-field symptom instead — see [`PassField::path_to`]'s own doc for why. Otherwise the
//!   centre moves to `best` and, if `d` is now `0`, the outer loop stops WITHOUT pushing again
//!   (`0x55a8b2`) — `start`'s own hex is never in the output, matching the `push_back` at the TOP
//!   of the outer loop (`0x55A785`, before the scan) always having already captured every hex the
//!   walk actually stood on.
//!
//! ## Why this port's first design (fixed `d`, compare-after-full-scan) was wrong
//!
//! Before the disassembly existed, this port assumed `d` had to stay fixed for an entire scan, on
//! the theory that letting it drop mid-scan would let the descent "jump" to a hex more than one
//! tier away. A synthetic probe seemed to confirm this — but it was testing a THIRD, hybrid
//! design (mutate `d` AND move the scan centre mid-loop) that this port never actually shipped and
//! the real disassembly does not describe either. Once the centre is properly held fixed for the
//! whole scan (confirmed above from `var_10`/`var_14`'s own write sites), a mid-scan `d` drop can
//! only ever land on an actual neighbour of that fixed centre, so the "jumps past a real hop"
//! failure mode this port worried about cannot occur. The fixed-`d` design was a needless
//! divergence from the original, not a correctness fix: an independent reviewer's own
//! corpus-wide comparison of the two designs (all (start, target) pairs across all 31 maps —
//! 234,782 of them) found 1,353 pairs (0.58%) where the two designs disagree, the fixed-`d`
//! version always giving a path exactly one hex LONGER than the disassembly-faithful one. This
//! module's own `logic_path.rs` corpus gate pins the totals under the correct
//! (disassembly-faithful) design as measured by this port itself, not that comparison.
//!
//! # A consequence, confirmed on real data: a descent step can cross a wall
//!
//! Because [`PassField::path_to`] never checks [`hex::edge_passable`] during descent (see above —
//! the descent reads exactly one field per cell, `dist`, never the edge-cost array — this is the
//! ORIGINAL's own documented behaviour, not a gap this port introduced), a same-tier neighbour
//! reached via a route that has NOTHING to do with the current centre can still win the tie-break
//! over a genuine, connected predecessor. **This is not hypothetical: it happens on shipped
//! data.** On `bar.grid`, descending toward hex 2559 (grid coords `(44, 7)`), the walk from the
//! map's farthest reachable hex passes through it and considers two neighbours at the same tier:
//! hex 2618 (direction 1) and hex 2560 (direction 2).
//!
//! * The edge between 2559 and 2618 is sealed BOTH ways (`100`/`100`) — 2618 sits at the matching
//!   tier purely by coincidence, via a completely unrelated route on the other side of that wall.
//! * The edge between 2559 and 2560 is a real, working **ONE-WAY** edge, not a "genuinely
//!   passable" bidirectional one: 2560's own edge toward 2559 (2560's direction 5) costs `1`
//!   (open) — this is what the FORWARD FLOOD actually used to give 2559 its own `dist` in the
//!   first place — but the RETURN direction, 2559's own edge toward 2560 (2559's direction 2),
//!   costs `80` (blocked, at [`hex::MOVE_BLOCK_THRESHOLD`] exactly). This module's [`hex`] doc
//!   already documents one-way edges as a real, if rare (~0.19% of edges), feature of the shipped
//!   data — this is that phenomenon showing up in a live trace, not a new finding.
//! * **Direction order does not decide the outcome here.** 2618 wins the tie-break on genuine
//!   merit: its squared offset distance to the trace's `ref` is `52`, against 2560's `61` — 2618
//!   would win this comparison regardless of which direction happened to be scanned first. An
//!   earlier draft of this doc claimed scan order was the deciding factor; it was not — this
//!   port's own corpus tooling reproduced the number and it was simply wrong.
//!
//! `logic_path.rs`'s corpus gate MEASURES (does not hard-fail on) how often a descent step crosses
//! an impassable edge across all 31 shipped maps, with the exact totals pinned as golden numbers,
//! because asserting zero would be asserting something false about a faithfully-reproduced
//! original algorithm.
//!
//! [`hex`]: super::hex
//! [`Grid::index`]: super::grid::Grid::index
//! [`the_wave_is_not_truncated_by_any_limit`]: tests::the_wave_is_not_truncated_by_any_limit

use super::grid::EDGES;
use super::hex::{self, SealedGrid};
use std::collections::HashMap;

/// One entry of `dword_70FFD0`, the original's "what did the wave hit" table: for the entity that
/// occupies a hex the flood could not step into, the cheapest cost of entering that hex and the
/// hex the flood was standing on when it found the entity in the way.
///
/// The original's table is a fixed 256-slot array indexed directly by entity id, reset to `cost =
/// -1` before every flood (`sub_55A080`'s own preamble). That size is an allocation detail of a
/// C++ array, not behaviour this port needs to reproduce: nothing downstream
/// (`AccessibilityCalcer` / `sub_530530`) iterates the table by index or depends on its capacity,
/// it only ever looks up one entity id at a time — so a [`HashMap`] keyed by entity id, with "no
/// entry" standing in for the reset `cost == -1` state, is behaviourally identical and does not
/// silently cap a level at 256 distinct blocking entities the way the original's array would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blocker {
    /// Cost of ENTERING the occupied hex — the flood-front hex's own `dist`, plus one step
    /// (`nd`). Not `dist - 1` of the occupied hex itself, because the occupied hex never gets a
    /// `dist` at all (see [`PassField::compute`]'s own occupancy note).
    pub cost: u32,
    /// **Interpretation, not a confirmed field name**: recon has not established whether the raw
    /// `{x, y}` pair the original writes into this table slot names `p` (the frontier hex the wave
    /// backed off from — what this port assumes and stores here) or the occupied hex `q` itself.
    /// This port's own [`PassField::compute`] writes `p`, matching the reading in the task brief's
    /// pseudocode, but a future disassembly pass of `sub_55AC80`'s write site should confirm which.
    pub from: usize,
}

/// One candidate hex considered during a single scan of [`PassField::path_to`]'s descent — named
/// instead of a positional tuple because that stretch of logic is already fiddly enough without
/// four unlabelled numbers threaded through it.
#[derive(Debug, Clone, Copy)]
struct Candidate {
    index: usize,
    x: usize,
    y: usize,
}

/// A wave-search distance field from one `start` hex, plus the blocker table the flood built
/// while filling it — `PassFieldCalcer`'s complete output (`sub_55A080`), and the input every
/// [`PassField::path_to`] / [`PassField::border`] / [`PassField::accessible`] query reads back.
///
/// Deliberately does NOT borrow the [`SealedGrid`] it was computed against (an earlier version of
/// this type did) — a level's grid tends to live in the same long-lived owner (`GameScene`) that
/// would want to hold a `PassField` computed against it, which a borrowing field cannot do in safe
/// Rust without becoming self-referential. [`PassField::path_to`] and [`PassField::border`] take
/// the grid as a parameter instead, and check it against [`PassField::hex_count`] so a caller that
/// accidentally passes a DIFFERENT grid than the one this field was computed against gets a loud
/// panic rather than silent nonsense.
#[derive(Clone, PartialEq, Eq)]
pub struct PassField {
    /// `-1` = unreached, matching the original's own sentinel; `>= 0` = hop count from `start`.
    dist: Vec<i32>,
    /// The hex count of the grid this field was computed against — not the grid itself (see the
    /// type's own doc), just enough to catch an obviously mismatched one later.
    hex_count: usize,
    blockers: HashMap<u32, Blocker>,
    start: usize,
}

/// Deliberately terse: the default derive would print the ENTIRE `dist` vector (thousands of
/// entries on a real map) and the whole blocker table on every `{:?}`, which is useless for a quick
/// look and expensive for a big one.
impl std::fmt::Debug for PassField {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PassField")
            .field("start", &self.start)
            .field("hex_count", &self.hex_count)
            .field("blockers", &self.blockers.len())
            .finish_non_exhaustive()
    }
}

impl PassField {
    /// Runs the flood (`sub_55A080`) from `start` over every hex of `grid`: a level-order
    /// (two-frontier) BFS where every passable step costs exactly `1`, `occupant(hex_index)`
    /// reports the entity id occupying a hex (`None` = free), and passability is
    /// [`hex::edge_passable`] read off the LEAVING hex's own edge, matching `sub_55AC80`'s
    /// single-sided read.
    ///
    /// `start` is never treated as occupied, regardless of what `occupant` reports for it —
    /// matching the original's own "and it is not the mover itself" clause. This is enforced HERE
    /// rather than left to the caller: a caller's occupancy set is naturally "everyone on the map
    /// right now", which includes the mover itself unless the caller remembers to filter it out on
    /// EVERY call site — a real footgun (a fresh caller's first move would record their own body
    /// as a blocker at cost `1`) this module removes instead of documenting.
    ///
    /// An occupied hex is never assigned a `dist` at all (not even the entering cost) — so it is
    /// unreachable by [`PassField::reachable`] and absent from [`PassField::path_to`] regardless
    /// of how far the flood otherwise spread, exactly as the original leaves it out of its own
    /// field. See the module doc's note on which of `edge_passable`/`occupant` runs first — it
    /// affects whether an occupant behind a closed door is ever recorded as a blocker at all.
    ///
    /// `occupant` is called up to six times per reached hex (once per direction that leads to it —
    /// a hex with several open neighbours is asked about multiple times over the whole flood, once
    /// per attempted entry), roughly the hex count times six across a full flood on a real map
    /// (tens of thousands of calls) — callers should keep it O(1). **Do not** reorder the
    /// `dist[q] != -1` check ahead of the `occupant` call as a "skip redundant calls" optimisation:
    /// that would change the OBSERVABLE call sequence of a stateful (non-pure) `occupant`, which
    /// this signature does not forbid a caller from supplying.
    ///
    /// Panics if `start` is not a valid index into `grid`'s hexes — a caller bug, not a runtime
    /// condition this API tries to recover from.
    #[must_use]
    pub fn compute(
        grid: &SealedGrid,
        start: usize,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Self {
        assert!(
            start < grid.hexes.len(),
            "start hex {start} is out of bounds for a {}-hex grid",
            grid.hexes.len()
        );
        let mut dist = vec![-1i32; grid.hexes.len()];
        dist[start] = 0;
        let mut blockers: HashMap<u32, Blocker> = HashMap::new();
        let mut current = vec![start];
        let mut next = Vec::new();
        while !current.is_empty() {
            for &p in &current {
                let (x, y) = grid
                    .coords(p)
                    .expect("wave-front index is always in bounds");
                let nd = dist[p] + 1;
                for dir in 0..EDGES {
                    let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    let Some(q) = grid.index(nx, ny) else {
                        continue;
                    };
                    if !hex::edge_passable(&grid.hexes[p], dir) {
                        continue;
                    }
                    if q != start {
                        if let Some(id) = occupant(q) {
                            // `nd` is `dist[p] + 1` with `dist[p] >= 0` (only frontier hexes reach
                            // here), so it is never negative.
                            let nd_u32 =
                                u32::try_from(nd).expect("nd is dist[p] + 1 with dist[p] >= 0");
                            let write = match blockers.get(&id) {
                                Some(existing) => nd_u32 < existing.cost,
                                None => true,
                            };
                            if write {
                                blockers.insert(
                                    id,
                                    Blocker {
                                        cost: nd_u32,
                                        from: p,
                                    },
                                );
                            }
                            continue;
                        }
                    }
                    if dist[q] == -1 || dist[q] > nd {
                        dist[q] = nd;
                        next.push(q);
                    }
                }
            }
            std::mem::swap(&mut current, &mut next);
            next.clear();
        }
        PassField {
            hex_count: grid.hexes.len(),
            dist,
            blockers,
            start,
        }
    }

    /// The hex this field was computed from.
    #[must_use]
    pub fn start(&self) -> usize {
        self.start
    }

    /// The hex count of the grid this field was computed against — the sanity check
    /// [`PassField::path_to`] and [`PassField::border`] use to catch an obviously mismatched grid.
    #[must_use]
    pub fn hex_count(&self) -> usize {
        self.hex_count
    }

    /// Hop count from [`PassField::start`] to `index`, or `None` when `index` is unreached (either
    /// off this grid, or genuinely unreachable — occupied hexes included, see
    /// [`PassField::compute`]).
    #[must_use]
    pub fn distance(&self, index: usize) -> Option<u32> {
        self.dist
            .get(index)
            .copied()
            .and_then(|d| u32::try_from(d).ok())
    }

    /// Every hex reachable within `limit_hexes` hops — the observable form of "the wave truncated
    /// by the move-limit", applied to the already-complete field. See the module doc for why the
    /// FLOOD itself never truncates: this predicate, not a bounded search, is what reproduces
    /// `AccessibilityCalcer`'s / the zone-highlight's `dist <= limit` behaviour.
    pub fn reachable(&self, limit_hexes: u32) -> impl Iterator<Item = usize> + '_ {
        self.dist.iter().enumerate().filter_map(move |(index, &d)| {
            let d = u32::try_from(d).ok()?;
            (d <= limit_hexes).then_some(index)
        })
    }

    /// The OTHER output of the same flood (`sub_55A080`'s own `border` vector, built alongside the
    /// field when the original is called with a `limit`): every hex within `limit_hexes` hops of
    /// [`PassField::start`] that is NOT a fully-interior hex of the reachable zone — either it
    /// sits EXACTLY on the limit (`dist == limit_hexes`), or at least one of its six directions is
    /// off-grid or blocked by the same `canStep` rule the flood itself uses (edge passability AND
    /// occupancy — `sub_55AC80`, matching the original's own `passable < 6` per-hex counter).
    ///
    /// **This is `front_grid`'s own data source, now confirmed by a fully disassembled call
    /// chain** (a follow-up M5.3 recon pass, not the earlier Hex-Rays-only guess this doc used to
    /// carry): `sub_5C1E80` pushes `a4=3`, `a3=0` and a local output vector, calls `sub_55C270`,
    /// then hands the result to the overlay manager (`crate::level::grid_pass`'s own doc — the
    /// manager's ctor is `sub_585BB0`, its per-frame draw is `sub_585D60`) as layer `1`:
    ///
    /// ```text
    /// 005c1efe  lea eax, [ebp-0x18]   ; the output vector sub_55C270 just filled
    /// 005c1f01  push eax              ;   -> sub_5478C0's 2nd stack argument
    /// 005c1f02  push 1                ;   -> sub_5478C0's 1st: the LAYER SLOT
    /// 005c1f04  call 0x546870         ; takes NO arguments (see below)
    /// 005c1f09  mov ecx, eax          ; ...its return value is the `this` of
    /// 005c1f0b  call 0x5478c0         ;    the __thiscall that follows
    /// ```
    ///
    /// ⚠️ **`sub_546870(1, …)`, as Hex-Rays prints it in `sub_527060`, is a decompiler artefact.**
    /// The function takes no arguments at all: it is a lazy singleton getter for that overlay
    /// manager — `if ((dword_70FD5C & 1) == 0) { … dword_70FD58 = sub_585BB0(); … } return
    /// &dword_70FD54;` — and the arguments Hex-Rays attaches to it are the pushes belonging to the
    /// `__thiscall` on the NEXT line, which it then shows with undefined locals
    /// (`sub_5478C0(v5, v7)`). Measured on the shipped bytes, not inferred: at `0x5270ea` the same
    /// `push <vector>` / `push 1` / `call sub_546870` / `mov ecx, eax` / `call sub_5478C0` shape
    /// appears, so **`sub_527060` really does publish layer `1`** — a fact the pseudocode alone
    /// does not show. All six `sub_5478C0` call sites in the image were read this way; the slot
    /// table is in `crate::level::scene::GameScene::grid_overlay_layers`'s own doc.
    /// Inside `sub_55D3B0`, the pushes at `0x55d3fe`/`0x55d401` put
    /// `calcer+12` into `a9` and `calcer+8` into `a8` — and `a8` (the border vector this method
    /// computes) is what actually reaches the layer; `a9` ("every hex the wave touched") is passed
    /// as `NULL` on this path and never populated. `a4` turned out to be a BITMASK, not a plain
    /// count (Hex-Rays had only shown `v4 & 1`): bit 0 selects "record blocked entities into the
    /// `dword_70FFD0` table", bit 1 selects "an occupied hex only blocks if
    /// `*(byte*)(sub_5164E0(occupant)+8) != 0`" (a visibility/active filter on the occupant). Across
    /// all 48 call sites of `sub_55C270` in the binary, the value passed is only ever `0` (AI
    /// pathing) or `3` (player/UI paths, `sub_5C1E80` included) — never a bare `1`.
    ///
    /// Computed as a post-pass over the ALREADY-FINISHED field rather than collected incrementally
    /// during [`PassField::compute`] (the original's own approach): every fact this depends on —
    /// `dist`, [`hex::edge_passable`], `occupant` — is static once the field exists, so the
    /// resulting SET is identical either way; the discovery ORDER is not (this returns hexes in
    /// ascending index order, not the original's incremental push order). A consumer that only
    /// needs the set is unaffected; one that depends on discovery order is not served by this
    /// method as written. Opt-in by construction — nothing pays for this unless a caller calls it.
    ///
    /// `occupant` must be the SAME predicate passed to the [`PassField::compute`] call that built
    /// `self` — a closure has no stable identity this type could retain, so the caller re-supplies
    /// it. `grid` must be the same grid `self` was computed against (checked against
    /// [`PassField::hex_count`], see the type's own doc on why this is a parameter, not a field).
    #[must_use]
    pub fn border(
        &self,
        grid: &SealedGrid,
        limit_hexes: u32,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Vec<usize> {
        assert_eq!(
            grid.hexes.len(),
            self.hex_count,
            "PassField::border called with a {}-hex grid, but this field was computed against a \
             {}-hex one -- these must be the same grid",
            grid.hexes.len(),
            self.hex_count
        );
        let mut border = Vec::new();
        for index in 0..self.dist.len() {
            let Some(d) = self.distance(index) else {
                continue;
            };
            if d > limit_hexes {
                continue;
            }
            if d == limit_hexes {
                border.push(index);
                continue;
            }
            let (x, y) = grid.coords(index).expect("index in bounds");
            let mut passable_count = 0u32;
            for dir in 0..EDGES {
                let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                    continue;
                };
                let Some(qi) = grid.index(nx, ny) else {
                    continue;
                };
                if hex::edge_passable(&grid.hexes[index], dir) && occupant(qi).is_none() {
                    passable_count += 1;
                }
            }
            if passable_count < 6 {
                border.push(index);
            }
        }
        border
    }

    /// The blocker table entry recorded for `entity`, if the flood ever met it — see
    /// [`PassField::accessible`] for the query this table exists to answer.
    #[must_use]
    pub fn blocker(&self, entity: u32) -> Option<&Blocker> {
        self.blockers.get(&entity)
    }

    /// `AccessibilityCalcer` (`sub_530530`): whether `entity` — an occupant the flood met and
    /// recorded in the blocker table — counts as "reachable enough" to interact with (attack, talk
    /// to, …) given a move budget of `budget_hexes`. Example call:
    /// `field.accessible(entity_id, /* budget_hexes */ 5, /* global */ true)`.
    ///
    /// `false` when the flood never recorded this entity at all (it was never adjacent to any hex
    /// the wave actually reached — the original's `cost != -1` check). Otherwise `global` —
    /// `sub_5C3800`, i.e. **NOT in combat** (module doc; `crate::level::scene::GameScene`'s own
    /// `combat_mode` is its negation) — short-circuits the budget check entirely, so out of combat
    /// anything the flood reached at all is accessible however far away it is. `budget_hexes` itself
    /// is expected to be `hex_budget` of a body's LIVE movement points
    /// (`crate::logic::movepoints::spend_mp` keeps that balance falling as it walks), not of its
    /// turn-start snapshot; when the short-circuit does not apply, the original compares against
    /// `budget_hexes + 1` rather
    /// than `budget_hexes`, because [`Blocker::cost`] already counts the step INTO the occupied hex
    /// — the entity is "reachable" once the mover could stand on the hex NEXT TO it, one hop
    /// cheaper than the recorded cost.
    #[must_use]
    pub fn accessible(&self, entity: u32, budget_hexes: u32, global: bool) -> bool {
        match self.blockers.get(&entity) {
            None => false,
            Some(blocker) => global || blocker.cost <= budget_hexes.saturating_add(1),
        }
    }

    /// `PathCalcer` (`sub_55A720`): the greedy descent of the already-filled field from `target`
    /// back toward [`PassField::start`], reproducing the original instruction for instruction — see
    /// the module doc's "exact semantics" section for the full derivation and the addresses it
    /// rests on.
    ///
    /// **Return value and order are this port's own choice, not the original's** (the original
    /// leaves its `dist == -1` (unreachable) and `dist == 0` (already there) cases
    /// INDISTINGUISHABLE — both simply return without writing to the caller's output vector). This
    /// port tells them apart: `None` means unreachable, `Some(vec![])` means `target == start` (a
    /// valid zero-step "path"). A non-empty `Some` is returned in MOVEMENT order — first hex to
    /// step onto first, `target` last — the reverse of the original's own `target -> ... ->
    /// just-before-start` build order, and (matching the original) NEVER includes `start` itself.
    ///
    /// **`None` also covers a broken-field symptom the original does not guard against**: if a
    /// scan ever finds nothing better than staying put before `d` reaches `0` (`found == 0` in the
    /// original, which just stops there and hands back a partial, disconnected vector), or if the
    /// walk takes more steps than the field has hexes (impossible for a real BFS field; only
    /// reachable by feeding a hand-built or corrupted [`PassField`] in, e.g. after mutation G's
    /// graded-cost experiment breaks the "differs by exactly 1" invariant this descent depends on),
    /// this method returns `None` and fires a `debug_assert!` rather than handing back a path that
    /// silently stops short of `start`.
    ///
    /// `grid` must be the same grid `self` was computed against — see [`PassField`]'s own doc for
    /// why this is a parameter rather than a borrowed field, and [`PassField::hex_count`] for the
    /// check this performs.
    #[must_use]
    pub fn path_to(&self, grid: &SealedGrid, target: usize) -> Option<Vec<usize>> {
        assert_eq!(
            grid.hexes.len(),
            self.hex_count,
            "PassField::path_to called with a {}-hex grid, but this field was computed against a \
             {}-hex one -- these must be the same grid",
            grid.hexes.len(),
            self.hex_count
        );
        let target_distance = self.distance(target)?;
        if target_distance == 0 {
            return Some(Vec::new());
        }
        // `dist` itself is stored as `i32` (see the field's own doc), so the descent below stays
        // in that representation throughout rather than re-converting on every comparison.
        let mut d = i32::try_from(target_distance)
            .expect("distance() values come from dist entries this port never lets exceed i32");
        // `ref` in the original is the trace's OWN starting point, i.e. `target` itself — fixed
        // for the whole descent, never re-anchored as the walk moves away from it
        // (`sub_55D570` calls `sub_55A720(x, y, out, x, y)`, both pairs the same coordinates).
        let (ref_x, ref_y) = grid
            .coords(target)
            .expect("distance() returned Some, so target is in bounds");

        // Built target-first (the original's own order), reversed once at the end into the
        // movement order this API documents.
        let mut from_target = Vec::new();
        let mut current = target;
        let (mut x, mut y) = (ref_x, ref_y);
        loop {
            // `0x55A785`: pushed at the TOP of the outer loop, before the scan.
            from_target.push(current);
            // Runaway guard: a genuine field can never need more steps than it has hexes -- see
            // this method's own doc for what tripping this means.
            if from_target.len() > self.dist.len() {
                debug_assert!(
                    false,
                    "path_to walked more steps than the field has hexes -- broken field invariant"
                );
                return None;
            }

            // `best` starts AS the current centre (`0x55A77F`/`0x55A782`) -- a same-tier side
            // step is only accepted if it is STRICTLY closer to `ref` than staying at the centre.
            let mut best = Candidate {
                index: current,
                x,
                y,
            };
            let mut moved = false;

            for dir in 0..EDGES {
                let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                    continue;
                };
                let Some(qi) = grid.index(nx, ny) else {
                    continue;
                };
                let nd = self.dist[qi];
                if nd == -1 {
                    continue;
                }
                if nd + 1 == d {
                    // Strict descent (`0x55a831`/`0x55a833`): UNCONDITIONAL accept, no geometric
                    // comparison. `d` drops to `nd` immediately (`0x55a869`), so a LATER
                    // direction in this same scan is judged against a lower threshold than an
                    // earlier one was -- see the module doc's "exact semantics" section.
                    best = Candidate {
                        index: qi,
                        x: nx,
                        y: ny,
                    };
                    d = nd;
                    moved = true;
                    if d == 0 {
                        // `0x55a7c4`: the direction scan itself breaks early once `d` hits 0.
                        break;
                    }
                    continue;
                }
                if nd == d {
                    // Tie-break against the CURRENT best (centre, or an already-accepted
                    // candidate from earlier in this scan), strict `<` (`0x55a861 jge` rejects on
                    // `>=`, so an exact tie keeps the earlier pick).
                    let candidate_sq = sq_dist(nx, ny, ref_x, ref_y);
                    let best_sq = sq_dist(best.x, best.y, ref_x, ref_y);
                    if candidate_sq < best_sq {
                        best = Candidate {
                            index: qi,
                            x: nx,
                            y: ny,
                        };
                        moved = true;
                    }
                }
            }

            if !moved {
                // `found == 0` (`0x55a89e`): see this method's own doc for why this returns
                // `None` instead of the original's "stop with a partial vector" behaviour.
                debug_assert!(
                    false,
                    "path_to found no descent step with d > 0 -- broken field invariant"
                );
                return None;
            }
            current = best.index;
            x = best.x;
            y = best.y;
            if d == 0 {
                // `0x55a8b2`: reached start's own hex -- matching the original, it is never
                // pushed.
                break;
            }
        }
        from_target.reverse();
        Some(from_target)
    }
}

/// Squared distance in raw grid `(x, y)` offset coordinates — NOT the hex metric (which would
/// weight the two axes differently on this odd-r layout, since a hex step is not the same offset
/// delta in every direction). `sqDist` in the original's own pseudocode operates on the same
/// offset coordinates [`super::grid::Grid::coords`] returns, never converting through
/// [`hex::hex_to_world`] first — a confirmed recon fact (`sub_55A720`'s own disassembly), not this
/// port's inference.
fn sq_dist(ax: usize, ay: usize, bx: usize, by: usize) -> i64 {
    let dx = ax as i64 - bx as i64;
    let dy = ay as i64 - by as i64;
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex};

    /// Same shape as `hex.rs`'s own `synthetic_grid`: an all-open `width` x `height` patch with
    /// real, `hex_to_world`-consistent centres and zero-cost edges everywhere, x-major indexed
    /// exactly like [`Grid::index`].
    fn open_grid(width: usize, height: usize) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: hex::hex_to_world(x, y, 0.0),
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

    fn sealed(grid: Grid) -> SealedGrid {
        SealedGrid::seal(grid)
    }

    /// A path returned by [`PassField::path_to`] really is a connected walk: every consecutive
    /// pair is a grid neighbour. Returns the number of steps that cross an edge
    /// [`hex::edge_passable`] would reject -- NOT asserted to be zero by this helper, see the
    /// module doc's "a descent step can cross a wall" section for why.
    fn walk_stats(grid: &SealedGrid, start: usize, path: &[usize]) -> usize {
        let mut previous = start;
        let mut impassable = 0usize;
        for &step in path {
            let (px, py) = grid.coords(previous).expect("previous in bounds");
            let mut found = None;
            for dir in 0..EDGES {
                if grid.neighbour(px, py, dir) == Some(step) {
                    found = Some(dir);
                    break;
                }
            }
            let dir = found.unwrap_or_else(|| {
                panic!("{step} is not a grid neighbour of {previous} ({px},{py})")
            });
            if !hex::edge_passable(&grid.hexes[previous], dir) {
                impassable += 1;
            }
            previous = step;
        }
        impassable
    }

    // -----------------------------------------------------------------------------------------
    // PassField::compute -- the flood
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_straight_open_line_gets_a_monotonically_increasing_distance_field() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        for index in 0..5 {
            assert_eq!(field.distance(index), Some(index as u32));
        }
    }

    #[test]
    fn start_equals_target_has_distance_zero() {
        let grid = sealed(open_grid(3, 3));
        let field = PassField::compute(&grid, 4, |_| None);
        assert_eq!(field.distance(4), Some(0));
    }

    #[test]
    #[should_panic(expected = "out of bounds")]
    fn compute_panics_when_start_is_out_of_bounds() {
        let grid = sealed(open_grid(3, 3));
        let _ = PassField::compute(&grid, 9, |_| None);
    }

    #[test]
    fn distance_of_an_out_of_range_index_is_none() {
        let grid = sealed(open_grid(3, 3));
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.distance(999), None);
    }

    #[test]
    fn an_isolated_single_hex_grid_reaches_only_itself() {
        let grid = sealed(open_grid(1, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.distance(0), Some(0));
        assert_eq!(field.path_to(&grid, 0), Some(Vec::new()));
    }

    #[test]
    fn compute_never_treats_start_as_occupied_even_if_the_caller_says_so() {
        // A caller's occupancy set naturally includes the mover's own body unless it remembers to
        // filter it out -- this must be a non-issue regardless.
        let grid = sealed(open_grid(3, 1));
        let field = PassField::compute(&grid, 0, |index| (index == 0).then_some(99));
        assert_eq!(
            field.distance(0),
            Some(0),
            "start must still have its own dist"
        );
        assert_eq!(
            field.blocker(99),
            None,
            "start must never be recorded as its own blocker"
        );
    }

    #[test]
    fn a_sealed_wall_hex_is_never_reached_and_the_wave_routes_around_it() {
        // 3x3 open patch with the centre hex made SOLID (costs >= 50 on every edge) -- sealing
        // writes 100 into every neighbour's edge back into it, matching the loader's own pass.
        let mut grid = open_grid(3, 3);
        let centre = grid.index(1, 1).unwrap();
        grid.hexes[centre].costs = [100; EDGES];
        let grid = sealed(grid);

        let start = grid.index(0, 0).unwrap();
        let target = grid.index(2, 2).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        assert_eq!(
            field.distance(centre),
            None,
            "the solid hex must stay unreached"
        );
        let path = field
            .path_to(&grid, target)
            .expect("target must still be reachable around the wall");
        assert!(
            !path.contains(&centre),
            "the routed path must not cross the sealed hex"
        );
        assert_eq!(walk_stats(&grid, start, &path), 0);
        assert_eq!(path.last(), Some(&target));
    }

    #[test]
    fn an_occupied_hex_blocks_the_wave_and_is_recorded_in_the_blocker_table() {
        // Straight 3-hex line: 0 -- 1 -- 2, hex 1 occupied by entity 42.
        let grid = sealed(open_grid(3, 1));
        let occupied = grid.index(1, 0).unwrap();
        let beyond = grid.index(2, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(42));

        assert_eq!(
            field.distance(occupied),
            None,
            "an occupied hex is never assigned a dist"
        );
        assert_eq!(
            field.distance(beyond),
            None,
            "nothing behind the occupant is reachable either"
        );

        let blocker = field
            .blocker(42)
            .expect("entity 42 must be recorded as a blocker");
        assert_eq!(blocker.cost, 1, "cost is dist[start] (0) + 1");
        assert_eq!(
            blocker.from, 0,
            "recorded FROM the hex the wave backed off from, not the occupied hex"
        );
    }

    #[test]
    fn the_blocker_table_never_lets_a_later_costlier_attempt_overwrite_an_earlier_one() {
        // width=2, height=3 (x-major indices: (0,0)=0 (0,1)=1 (0,2)=2 (1,0)=3 (1,1)=4 (1,2)=5).
        // Entity 7 occupies (0,1)=1. Two different frontier hexes border it: (0,0)=0 at dist 0
        // (attempt cost 1, processed in the FIRST BFS round) and (1,0)=3 at dist 1 (attempt cost
        // 2, processed in the SECOND round, strictly after the first). Because every hex within
        // one BFS round shares the same `nd`, a later attempt can only ever have an EQUAL or
        // LARGER `nd` than an earlier one -- the `nd_u32 < existing.cost` comparison in
        // `PassField::compute` can therefore only ever keep the FIRST recorded attempt, never
        // truly pick a "cheapest of several" from a genuine tie; it happens to equal "cheapest"
        // only because BFS round order and cost order coincide. This test pins that the later,
        // costlier attempt does NOT clobber the earlier one -- the property that matters
        // downstream in `AccessibilityCalcer`.
        let grid = sealed(open_grid(2, 3));
        let start = grid.index(0, 0).unwrap();
        let occupied = grid.index(0, 1).unwrap();
        let field = PassField::compute(&grid, start, |index| (index == occupied).then_some(7));

        let blocker = field.blocker(7).expect("occupant recorded");
        assert_eq!(
            blocker.cost, 1,
            "the earlier (round-0) attempt must win, not the later (round-1) one"
        );
        assert_eq!(blocker.from, start);
    }

    #[test]
    fn reachable_cuts_off_exactly_at_dist_less_or_equal_limit() {
        let grid = sealed(open_grid(6, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        let mut within_two: Vec<usize> = field.reachable(2).collect();
        within_two.sort_unstable();
        assert_eq!(within_two, vec![0, 1, 2]);
        let mut within_zero: Vec<usize> = field.reachable(0).collect();
        within_zero.sort_unstable();
        assert_eq!(within_zero, vec![0]);
    }

    #[test]
    fn the_wave_is_not_truncated_by_any_limit() {
        // A generously large open patch -- big enough that its own diameter comfortably exceeds
        // not just any plausible per-turn move budget, but any plausible ROUND-COUNT cap a future
        // "optimisation" might impose too (e.g. "stop after 100 BFS rounds", a mutation this exact
        // test must catch on its own, not just via the corpus gate -- an 80x80 grid's diameter is
        // comfortably past 100, unlike a smaller one that might coincidentally stay under it).
        // Even though a caller might only ever query `reachable(2)` for this turn's move budget,
        // the underlying field must still have real distances far past that.
        let grid = sealed(open_grid(80, 80));
        let field = PassField::compute(&grid, 0, |_| None);
        let farthest = grid.index(79, 79).unwrap();
        let farthest_distance = field
            .distance(farthest)
            .expect("the flood must reach the far corner even though no caller asked for it");
        assert!(
            farthest_distance > 100,
            "sanity: the far corner is farther than both a typical move budget AND a round-count cap"
        );
        // Every hex on this fully open map must be reached -- not just the ones near `start`.
        for index in 0..grid.hexes.len() {
            assert!(
                field.distance(index).is_some(),
                "hex {index} was never reached"
            );
        }
    }

    // -----------------------------------------------------------------------------------------
    // PassField::border
    // -----------------------------------------------------------------------------------------

    #[test]
    fn border_includes_hexes_exactly_on_the_limit_and_interior_hexes_next_to_a_wall() {
        // 5x1 open line, hex 2 sealed solid (so hex 1's east edge and hex 3's west edge both
        // become impassable once sealed). limit=3: hex 3 sits exactly on the limit (always
        // border); hex 1, though inside the limit (dist 1), borders the sealed hex 2 and so has
        // `passable < 6`, making it a border hex too even though it is nowhere near the limit.
        let mut grid = open_grid(5, 1);
        let wall = grid.index(2, 0).unwrap();
        grid.hexes[wall].costs = [100; EDGES];
        let grid = sealed(grid);
        let field = PassField::compute(&grid, 0, |_| None);

        let mut border = field.border(&grid, 3, |_| None);
        border.sort_unstable();
        let hex1 = grid.index(1, 0).unwrap();
        assert!(border.contains(&hex1), "hex 1 borders the sealed wall");
        assert!(
            !border.contains(&wall),
            "the sealed hex itself is unreached, not a border hex"
        );
    }

    #[test]
    fn border_respects_occupancy_the_same_way_the_flood_does() {
        let grid = sealed(open_grid(4, 1));
        let occupied = grid.index(2, 0).unwrap();
        let occupant = move |index: usize| (index == occupied).then_some(1u32);
        let field = PassField::compute(&grid, 0, occupant);
        let border = field.border(&grid, 5, occupant);
        let hex1 = grid.index(1, 0).unwrap();
        assert!(
            border.contains(&hex1),
            "hex 1 borders the occupied hex, so it is not fully interior"
        );
    }

    // -----------------------------------------------------------------------------------------
    // PassField::accessible
    // -----------------------------------------------------------------------------------------

    #[test]
    fn accessible_is_false_for_an_entity_the_flood_never_met() {
        let grid = sealed(open_grid(3, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        assert!(!field.accessible(123, 999, false));
        assert!(
            !field.accessible(123, 999, true),
            "global must not manufacture a hit the blocker table never recorded"
        );
    }

    #[test]
    fn accessible_uses_budget_plus_one_because_cost_already_counts_the_entry_step() {
        let grid = sealed(open_grid(3, 1));
        let occupied = grid.index(1, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(9));
        // blocker.cost == 1 here (dist[start] 0 + 1).
        assert!(field.accessible(9, 0, false), "budget 0, cost 1 == 0 + 1");
        // A budget one hex SHORT of cost - 1 must fail.
        let far_grid = sealed(open_grid(6, 1));
        let far_occupied = far_grid.index(5, 0).unwrap();
        let far_field =
            PassField::compute(&far_grid, 0, |index| (index == far_occupied).then_some(9));
        // blocker.cost == 5 here (dist[start..4] 4 + 1).
        assert!(far_field.accessible(9, 4, false), "cost 5 == budget 4 + 1");
        assert!(
            !far_field.accessible(9, 3, false),
            "cost 5 > budget 3 + 1 (4)"
        );
    }

    #[test]
    fn accessible_budget_at_u32_max_does_not_overflow() {
        let grid = sealed(open_grid(3, 1));
        let occupied = grid.index(1, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(9));
        assert!(field.accessible(9, u32::MAX, false));
    }

    #[test]
    fn accessible_global_short_circuits_the_budget_check_but_still_needs_a_recorded_blocker() {
        let grid = sealed(open_grid(6, 1));
        let occupied = grid.index(5, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(9));
        assert!(
            field.accessible(9, 0, true),
            "global must waive the budget entirely once the entity is a recorded blocker"
        );
    }

    // -----------------------------------------------------------------------------------------
    // PassField::path_to
    // -----------------------------------------------------------------------------------------

    #[test]
    fn path_to_an_unreachable_target_is_none() {
        let mut grid = open_grid(3, 1);
        // Seal hex 1 solid so hex 2 becomes provably unreachable from hex 0.
        grid.hexes[1].costs = [100; EDGES];
        let grid = sealed(grid);
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.path_to(&grid, 2), None);
    }

    #[test]
    fn path_to_the_start_itself_is_an_empty_but_present_path() {
        let grid = sealed(open_grid(3, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.path_to(&grid, 0), Some(Vec::new()));
    }

    #[test]
    fn path_to_walks_a_straight_line_start_first_target_last() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        let path = field.path_to(&grid, 4).expect("reachable");
        assert_eq!(
            path,
            vec![1, 2, 3, 4],
            "movement order: first step .. target, start excluded"
        );
    }

    #[test]
    #[should_panic(expected = "must be the same grid")]
    fn path_to_panics_on_a_grid_with_a_different_hex_count() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        let other = sealed(open_grid(9, 1));
        let _ = field.path_to(&other, 4);
    }

    #[test]
    fn path_length_always_equals_the_targets_own_distance() {
        // Every step of a genuine descent is strict, so the returned path's length must equal
        // `distance(target)` exactly -- the cheapest, strongest invariant this module has, and the
        // one a "skip a hop" or "wander in place" regression would violate immediately.
        let grid = sealed(open_grid(9, 7));
        let field = PassField::compute(&grid, 0, |_| None);
        for target in 0..grid.hexes.len() {
            let Some(expected) = field.distance(target) else {
                continue;
            };
            let path = field.path_to(&grid, target).expect("reachable");
            assert_eq!(
                path.len() as u32,
                expected,
                "path_to({target}) returned {} steps but distance() says {expected}",
                path.len()
            );
        }
    }

    #[test]
    fn tie_break_among_equal_distance_neighbours_is_won_by_the_earlier_direction() {
        // Search a real, plain BFS field (no hand-traced coordinates -- hex geometry is easy to
        // get subtly wrong by hand) for a hex X with two or more distinct neighbour directions
        // that are genuine BFS predecessors of X (dist == dist(X) - 1) tied at the SAME squared
        // grid-offset distance to X itself -- exactly the scenario `path_to`'s tie-break exists
        // for. Open, obstacle-free grids always contain such forks (any two hexes at the same
        // distance from `start` that are also both adjacent to some common hex farther out).
        let grid = sealed(open_grid(9, 9));
        let start = grid.index(0, 0).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        let mut found: Option<(usize, usize)> = None; // (target, expected winning direction)
        'search: for x in 0..grid.width {
            for y in 0..grid.height {
                let Some(index) = grid.index(x, y) else {
                    continue;
                };
                let Some(d) = field.distance(index) else {
                    continue;
                };
                if d == 0 {
                    continue;
                }
                // (dir, sqDist-to-(x,y)) of every genuine predecessor, in direction order.
                let mut predecessors: Vec<(usize, i64)> = Vec::new();
                for dir in 0..EDGES {
                    let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    let Some(qi) = grid.index(nx, ny) else {
                        continue;
                    };
                    if field.distance(qi) == Some(d - 1) {
                        predecessors.push((dir, sq_dist(nx, ny, x, y)));
                    }
                }
                if predecessors.len() < 2 {
                    continue;
                }
                let min_sq = predecessors.iter().map(|&(_, sq)| sq).min().unwrap();
                let ties = predecessors.iter().filter(|&&(_, sq)| sq == min_sq).count();
                // The first predecessor found (lowest direction index) must itself be an
                // untied-with-a-lower-index winner: it must achieve the minimum, and at least one
                // OTHER direction must tie it exactly, or this hex is not the scenario we want.
                if predecessors[0].1 == min_sq && ties >= 2 {
                    found = Some((index, predecessors[0].0));
                    break 'search;
                }
            }
        }
        let (target, expected_dir) =
            found.expect("a 9x9 open grid must contain a genuine tied fork");
        let (tx, ty) = grid.coords(target).unwrap();
        let (ex, ey) = hex::neighbour(tx, ty, expected_dir).unwrap();
        let expected_predecessor = grid.index(ex, ey).unwrap();

        let path = field.path_to(&grid, target).expect("reachable");
        let predecessor_in_path = if path.len() >= 2 {
            path[path.len() - 2]
        } else {
            field.start()
        };
        assert_eq!(
            predecessor_in_path, expected_predecessor,
            "the earlier direction among tied-distance predecessors must win"
        );
    }

    #[test]
    fn tie_break_uses_squared_offset_distance_not_the_true_hex_metric() {
        // Regression for mutation B (replacing sq_dist's offset-space formula with a real
        // odd-r -> axial hex distance). The expected winner below is computed INLINE by this test
        // using its OWN independent formula, not by calling `super::sq_dist` -- so a mutation to
        // that function cannot flip this test's own expectation along with the code under test.
        fn axial(col: i64, row: i64) -> (i64, i64) {
            (col - (row - (row & 1)).div_euclid(2), row)
        }
        fn hex_distance(a: (usize, usize), b: (usize, usize)) -> i64 {
            let (q1, r1) = axial(a.0 as i64, a.1 as i64);
            let (q2, r2) = axial(b.0 as i64, b.1 as i64);
            let (dq, dr) = (q1 - q2, r1 - r2);
            (dq.abs() + dr.abs() + (dq + dr).abs()) / 2
        }
        fn offset_sq(a: (usize, usize), b: (usize, usize)) -> i64 {
            let dx = a.0 as i64 - b.0 as i64;
            let dy = a.1 as i64 - b.1 as i64;
            dx * dx + dy * dy
        }

        // Runs the SAME order-dependent rule `path_to` itself does (first strict-tier predecessor
        // wins outright; each LATER one only overrides if STRICTLY closer to `ref` than the
        // current best, under whichever `distance` metric is supplied) -- a naive pairwise "does
        // metric X prefer A over B" check is not enough, because a later candidate can only ever
        // unseat whatever the scan has already accepted, never compete against an arbitrary other
        // candidate directly.
        fn simulate_winner(
            centre: (usize, usize),
            ref_point: (usize, usize),
            predecessors_in_direction_order: &[(usize, usize)],
            distance: impl Fn((usize, usize), (usize, usize)) -> i64,
        ) -> (usize, usize) {
            let mut best = centre;
            let mut has_strict = false;
            for &candidate in predecessors_in_direction_order {
                if !has_strict {
                    best = candidate;
                    has_strict = true;
                } else if distance(candidate, ref_point) < distance(best, ref_point) {
                    best = candidate;
                }
            }
            best
        }

        // Search a walled field (an open one turns out not to diverge reliably between the two
        // metrics -- every direct neighbour of a fresh trace's own target ties at hex-distance 1,
        // so only the SECOND-and-later same-scan candidate's comparison can differ, and that needs
        // real obstacles to arise often) for a hex X with >= 2 genuine dist-(d-1) predecessors
        // where the two metrics' full, order-dependent simulations disagree on the final winner.
        let mut grid = open_grid(13, 13);
        for gx in 0..13 {
            for gy in 0..13 {
                if (gx * 7 + gy * 5) % 11 == 0 {
                    let index = grid.index(gx, gy).unwrap();
                    grid.hexes[index].costs[0] = 100;
                    grid.hexes[index].costs[3] = 100;
                }
            }
        }
        let grid = sealed(grid);
        let start = grid.index(0, 0).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        let mut found: Option<(usize, (usize, usize))> = None;
        'search: for x in 0..grid.width {
            for y in 0..grid.height {
                let Some(index) = grid.index(x, y) else {
                    continue;
                };
                let Some(d) = field.distance(index) else {
                    continue;
                };
                if d == 0 {
                    continue;
                }
                let mut predecessors: Vec<(usize, usize)> = Vec::new();
                for dir in 0..EDGES {
                    let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    let Some(qi) = grid.index(nx, ny) else {
                        continue;
                    };
                    if field.distance(qi) == Some(d - 1) {
                        predecessors.push((nx, ny));
                    }
                }
                if predecessors.len() < 2 {
                    continue;
                }
                let offset_winner = simulate_winner((x, y), (x, y), &predecessors, offset_sq);
                let hex_winner = simulate_winner((x, y), (x, y), &predecessors, hex_distance);
                if offset_winner != hex_winner {
                    found = Some((index, offset_winner));
                    break 'search;
                }
            }
        }
        let (target, offset_winner) =
            found.expect("a 13x13 walled grid must contain an offset/hex-metric disagreement");
        let (wx, wy) = offset_winner;
        let expected_predecessor = grid.index(wx, wy).unwrap();

        let path = field.path_to(&grid, target).expect("reachable");
        let predecessor_in_path = if path.len() >= 2 {
            path[path.len() - 2]
        } else {
            field.start()
        };
        assert_eq!(
            predecessor_in_path, expected_predecessor,
            "path_to must follow the OFFSET metric's winner, not the true hex metric's"
        );
    }

    #[test]
    fn a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan() {
        // Pins the disassembly-confirmed property that `d` can drop by MORE than one level within
        // a single scan (see the module doc's "exact semantics" section): a hex whose own
        // neighbour is, by pure coincidence, several distance tiers closer (only possible because
        // the DIRECT edge between them is sealed, so the flood never used it, while both stay
        // reachable via unrelated routes) can still be the FINAL pick for that scan -- and this is
        // CORRECT per the disassembly, not the "skip a hop" bug this port's first design worried
        // about, because it never selects anything but a genuine geometric neighbour of the fixed
        // scan centre. width=5, height=5: `start=(2,2)`, `p1=(3,2)` (X's direction 5, dist 1, a
        // genuinely open predecessor), `x=(2,3)` (X's own direct edge to `start`, direction 4, is
        // sealed -- `start` only ties X's tier by coincidence, via the flood's OTHER route
        // through p1). Direction 4 (start) is scanned before direction 5 (p1) is never reached at
        // all here, because `start`'s own arrival collapses `d` straight to `0` and the scan
        // breaks early -- so the correct, disassembly-faithful result is the ONE-ELEMENT path
        // `[x]`, not `[p1, x]` (this port's earlier, over-cautious fixed-`d` design) and
        // certainly not a THREE-element path inserting `start` as a bogus middle step (the
        // combined "mutate d AND move the centre" hybrid bug the fixed-`d` design was built to
        // avoid, and which never actually matches either design).
        let mut grid = open_grid(5, 5);
        let start = grid.index(2, 2).unwrap();
        let p1 = grid.index(3, 2).unwrap();
        let x = grid.index(2, 3).unwrap();
        grid.hexes[start].costs[1] = 100; // start -> x, direction 1 (start's own edge)
        let grid = sealed(grid);
        let field = PassField::compute(&grid, start, |_| None);

        assert_eq!(field.distance(p1), Some(1));
        assert_eq!(field.distance(x), Some(2));

        let path = field.path_to(&grid, x).expect("reachable");
        assert_eq!(
            path,
            vec![x],
            "the disassembly-faithful descent settles on x directly within one scan"
        );
    }

    #[test]
    fn a_descent_never_selects_a_neighbour_that_is_not_the_centres_own_neighbour() {
        // The property the module doc's "why the first design was wrong" section rests on:
        // regardless of how many times `d` drops within one scan, the finally-accepted hex is
        // ALWAYS a direct grid neighbour of whatever the scan's centre was -- checked here on a
        // grid deliberately shaped to encourage multi-level drops (several sealed short-cuts),
        // across every reachable target, rather than trusted on a single hand-built case.
        let mut grid = open_grid(9, 9);
        for x in 0..9 {
            for y in 0..9 {
                if (x + y) % 3 == 0 {
                    let index = grid.index(x, y).unwrap();
                    // Seal only SOME of this hex's edges (not solid enough to trigger
                    // `seal_solid_hexes`) so it stays reachable via other directions but creates
                    // exactly the kind of coincidental-tier neighbour this test wants.
                    grid.hexes[index].costs[0] = 100;
                    grid.hexes[index].costs[3] = 100;
                }
            }
        }
        let grid = sealed(grid);
        let start = grid.index(0, 0).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        for target in 0..grid.hexes.len() {
            let Some(path) = field.path_to(&grid, target) else {
                continue;
            };
            let mut previous = start;
            for &step in &path {
                let (px, py) = grid.coords(previous).unwrap();
                let is_neighbour = (0..EDGES).any(|dir| grid.neighbour(px, py, dir) == Some(step));
                assert!(
                    is_neighbour,
                    "step {previous} -> {step} is not a grid neighbour"
                );
                previous = step;
            }
        }
    }

    // A hand-built synthetic reproduction of the exact `bar.grid` mechanism (a same-tier
    // neighbour across a sealed wall beating a genuine one-way predecessor purely on
    // squared-distance merit) was attempted here and dropped: constructing it by hand proved
    // unreliable (two different geometry attempts both failed to reproduce the needed tier
    // coincidence), and a randomised search over hundreds of synthetic wall configurations never
    // found one either -- the coincidence this module's doc describes is apparently rare enough
    // that it needs real, structured level geometry, not a small synthetic patch, to show up
    // reliably. `logic_path.rs`'s corpus gate pins the REAL occurrence (bar.grid, exactly one
    // impassable step) as a golden number instead, which is both stronger evidence and consistent
    // with this crate's own convention of keeping real-data dependencies out of `src/**`'s own
    // unit tests. `a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan` above
    // covers the synthetic side of the same disassembly property (multi-tier drop within one
    // scan) with a construction that IS reliably reproducible.

    #[test]
    #[should_panic(expected = "broken field invariant")]
    fn path_to_refuses_a_truncated_path_when_the_field_invariant_breaks() {
        // A hand-corrupted field (impossible from `PassField::compute`, but reachable if a future
        // caller deserialises one or builds it some other way): hex 1's dist is set to a value
        // that does NOT differ from hex 0's by exactly 1, breaking the invariant `path_to`'s
        // descent depends on. Debug builds (this crate's own tests included) fire the
        // `debug_assert!` and panic loudly rather than silently continuing; a release build
        // would instead see this as `path_to` returning `None` -- either way, never a
        // partial/incorrect path. This test pins the debug-build behaviour actually exercised by
        // `cargo test`.
        let grid = sealed(open_grid(2, 1));
        let mut field = PassField::compute(&grid, 0, |_| None);
        field.dist[1] = 5; // was 1; now nothing satisfies nd+1==d nor nd==d from hex 1's scan
        let _ = field.path_to(&grid, 1);
    }
}
