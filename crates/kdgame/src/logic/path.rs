//! Pathfinding over a [`SealedGrid`] — `PassFieldCalcer` / `PathCalcer` / `AccessibilityCalcer`
//! from the original, reproduced as ONE data structure ([`PassField`]) with three read-only
//! queries on it, because that is what the original actually is: a single wave-search field that
//! gets filled once and then consulted three different ways. There is no A*, no priority queue,
//! and no early exit — see the "why not something smarter" section below before changing any of
//! this.
//!
//! # The pipeline
//!
//! ```text
//! PassFieldCalcer (sub_55A080) -> floods a distance field over the WHOLE map, BFS by levels
//! PathCalcer      (sub_55A720) -> descends the ALREADY-FILLED field from a target back to a start
//! AccessibilityCalcer (sub_530530) -> reads the "what did the wave hit" table the flood built
//! ```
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
//!   silently more faithful-LOOKING, but not what the original computes.
//! * **The flood is not bounded by a movement-point limit.** `limit` (an argument to the
//!   original's `sub_55A080`, already in HEXES — `sub_581A90` divides the caller's MP by the
//!   per-hex MP cost before calling in, that division is M5.5's job, not this module's) only ever
//!   gates which hexes get pushed into a separate "border" collection the original builds
//!   alongside the field. The field itself — `cell(*).dist` — is written for every reachable hex
//!   on the map, however far. [`PassField::reachable`] reproduces the OBSERVABLE effect (a hex is
//!   "in the zone" iff `dist <= limit`) as a predicate over the finished field, which is why
//!   [`PassField::compute`] has no `limit` parameter anywhere near it — adding one, or stopping
//!   the flood early once every hex within some radius is filled, would be a plausible "obvious"
//!   optimisation that quietly changes nothing here (the predicate gives the same answer either
//!   way) but would make [`the_wave_is_not_truncated_by_any_limit`](tests) false. Keep the flood
//!   unbounded.
//! * **No priority queue.** Every step costs exactly 1, so a level-order (two-frontier) BFS visits
//!   every hex in true shortest-hop order without one — the original's own `swap(cur, next)`
//!   two-buffer structure (mirrored here by `current`/`next`) is not a missing optimisation, it is
//!   the whole algorithm.
//!
//! # Two things this module deliberately does NOT reproduce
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
//!    argument to [`PassField::accessible`] rather than computed — recon did not resolve what sets
//!    it.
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
//! # An unresolved ambiguity this module had to settle: does `PathCalcer` compare, or overwrite?
//!
//! `sub_55A720`'s two branches (Hex-Rays-derived, dissasembled per the task brief but not
//! independently re-verified here) read, in the recon note's own transcription:
//!
//! ```text
//! if (nd + 1 == d) { accept(q, nd); continue; }   // strict descent
//! if (nd == d) { if (sqDist(q, ref) < sqDist(best, ref)) accept(q, nd); }  // tie-break
//! ```
//!
//! Read as "`d` itself mutates the instant the strict branch fires, and later checks in the SAME
//! scan compare against the new, lower `d`" — this port's first attempt at resolving the
//! ambiguity — a synthetic test caught a genuine correctness bug: a hex whose OWN neighbour is,
//! completely coincidentally, TWO OR MORE distance tiers closer (trivially constructed by sealing
//! the direct edge between them, so the flood never uses it, while both stay reachable via
//! unrelated routes) can cause `d` to collapse by more than one level within a single scan,
//! selecting a neighbour that is not adjacent to the CURRENT hex at the tier the descent thinks it
//! is at — silently skipping a real hop's worth of the walk. That is worse than the "ambiguity"
//! this was meant to resolve: not just an inference gap, but an outright wrong answer.
//!
//! This module instead keeps `d` FIXED for the whole scan of one hex (recomputed only once per
//! outer-loop iteration, from the chosen neighbour's own `dist`) and reproduces both of the
//! original's branches as one decision made ONLY after the full six-direction scan completes:
//!
//! * Among every neighbour with `dist == d - 1` (a genuine, one-hop-closer predecessor — at least
//!   one ALWAYS exists for `d > 0`, see below), keep the one with the smallest `sqDist(_, ref)`,
//!   first direction wins an exact tie (a strict `<` comparison, matching the original's own
//!   comparison operator, never overwriting on equality) — this is what the task's own required
//!   `tie_break_among_…` test exercises, and what reproduces the `bar.grid` finding below.
//! * ONLY if no such neighbour exists (never happens for a field this module's own
//!   [`PassField::compute`] produces — `hex::neighbour(_, opposite(dir))` always finds the exact
//!   predecessor the flood used, for whichever `dir` it advanced through, so every hex with `dist
//!   > 0` provably has one — kept only because the original's own pseudocode has this as a
//!   separate branch, and a future caller might feed `path_to` a hand-built field this proof
//!   doesn't cover), fall back to the same tie-break among neighbours with `dist == d`.
//!
//! `d` decreases by exactly one whenever a strict-tier neighbour is chosen, and never otherwise —
//! the walk can never skip a hop or select a hex that isn't a genuine, single-step-closer
//! neighbour of the CURRENT position. **This resolution is this port's own inference, not a
//! confirmed disassembly fact** — a future session with the actual instruction-level trace of
//! `sub_55A720` should verify it before treating this as settled.
//!
//! # A consequence, confirmed on real data: a descent step can cross a wall
//!
//! Because [`PassField::path_to`] never checks [`hex::edge_passable`] during descent (see above,
//! and the module's top-level "why not something smarter" section — this is the ORIGINAL's own
//! documented behaviour, not a gap this port introduced), a hex on the far side of a sealed wall
//! that HAPPENS to sit at the exact same BFS distance as the genuine, passable predecessor can win
//! the pick — if its direction is scanned first. **This is not hypothetical: it happens on shipped
//! data.** On `bar.grid`, descending toward hex 2559 (grid coords `(44, 7)`, `dist = 78`), the two
//! candidates at `dist = 77` are hex 2618 (direction 1, the edge BOTH ways sealed to `100` — a
//! coincidence of unrelated route lengths on opposite sides of a wall) and hex 2560 (direction 2,
//! genuinely reachable, edge cost `1`). Direction 1 is scanned first, so [`PassField::path_to`]
//! picks 2618 — a hop that crosses a wall. `tests::a_descent_step_can_cross_an_impassable_edge_…`
//! pins the same shape synthetically; `logic_path.rs`'s corpus gate MEASURES (does not hard-fail
//! on) how often this happens across all 31 shipped maps rather than asserting it never does,
//! because — per the reasoning two paragraphs up — asserting it never happens would be asserting
//! something false about a faithfully-reproduced original algorithm.
//!
//! [`hex`]: super::hex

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
    /// `dist` at all (see the module doc's occupancy note).
    pub cost: u32,
    /// Grid index the wave was standing on ([`Blocker::cost`]'s `p`) when it found this entity in
    /// its way — the hex it backed off from, not the occupied hex.
    pub from: usize,
}

/// A wave-search distance field over one [`SealedGrid`] from one `start` hex, plus the blocker
/// table the flood built while filling it — `PassFieldCalcer`'s complete output (`sub_55A080`),
/// and the input every [`PassField::path_to`] / [`PassField::accessible`] query reads back.
/// Borrows the grid it was computed against, so a field can never outlive (or silently disagree
/// with) the topology it was built on.
#[derive(Debug, Clone)]
pub struct PassField<'grid> {
    grid: &'grid SealedGrid,
    /// `-1` = unreached, matching the original's own sentinel; `>= 0` = hop count from `start`.
    dist: Vec<i32>,
    blockers: HashMap<u32, Blocker>,
    start: usize,
}

impl<'grid> PassField<'grid> {
    /// Runs the flood (`sub_55A080`) from `start` over every hex of `grid`: a level-order
    /// (two-frontier) BFS where every passable step costs exactly `1`, `occupant(hex_index)`
    /// reports the entity id occupying a hex (`None` = free — including the mover's own hex, which
    /// the caller must never report as occupied, matching the original's own "and it is not the
    /// mover itself" clause), and passability is [`hex::edge_passable`] read off the LEAVING hex's
    /// own edge, matching `sub_55AC80`'s single-sided read.
    ///
    /// An occupied hex is never assigned a `dist` at all (not even the entering cost) — see the
    /// module doc's occupancy note — so it is unreachable by [`PassField::reachable`] and absent
    /// from [`PassField::path_to`] regardless of how far the flood otherwise spread, exactly as the
    /// original leaves it out of its own field.
    ///
    /// Panics if `start` is not a valid index into `grid`'s hexes — a caller bug, not a runtime
    /// condition this API tries to recover from.
    #[must_use]
    pub fn compute(
        grid: &'grid SealedGrid,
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
            grid,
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

    /// The blocker table entry recorded for `entity`, if the flood ever met it — see
    /// [`PassField::accessible`] for the query this table exists to answer.
    #[must_use]
    pub fn blocker(&self, entity: u32) -> Option<&Blocker> {
        self.blockers.get(&entity)
    }

    /// `AccessibilityCalcer` (`sub_530530`): whether `entity` — an occupant the flood met and
    /// recorded in the blocker table — counts as "reachable enough" to interact with (attack, talk
    /// to, …) given a move budget of `budget_hexes`.
    ///
    /// `false` when the flood never recorded this entity at all (it was never adjacent to any hex
    /// the wave actually reached — the original's `cost != -1` check). Otherwise `global` — the
    /// original's unresolved `sub_5C3800` flag, see the module doc — short-circuits the budget
    /// check entirely; when it does not, the original compares against `budget_hexes + 1` rather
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
    /// back toward [`PassField::start`], reproducing the original hex for hex — modulo one
    /// documented, unverified inference about how its two branches interact, see the module doc's
    /// "unresolved ambiguity" section.
    ///
    /// **Return value and order are this port's own choice, not the original's** (the original
    /// leaves its `dist == -1` (unreachable) and `dist == 0` (already there) cases
    /// INDISTINGUISHABLE — both simply return without writing to the caller's output vector). This
    /// port tells them apart: `None` means unreachable, `Some(vec![])` means `target == start` (a
    /// valid zero-step "path"). A non-empty `Some` is returned in MOVEMENT order — first hex to
    /// step onto first, `target` last — the reverse of the original's own `target -> ... ->
    /// just-before-start` build order, and (matching the original) NEVER includes `start` itself.
    ///
    /// The descent does not re-check [`hex::edge_passable`] at all — passability is already baked
    /// into which hexes have a `dist`, exactly as the original's own descent relies on.
    #[must_use]
    pub fn path_to(&self, target: usize) -> Option<Vec<usize>> {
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
        let (ref_x, ref_y) = self
            .grid
            .coords(target)
            .expect("distance() returned Some, so target is in bounds");

        // Built target-first (the original's own order), reversed once at the end into the
        // movement order this API documents.
        let mut from_target = Vec::new();
        let mut current = target;
        let (mut x, mut y) = (ref_x, ref_y);
        loop {
            from_target.push(current);
            // Best (smallest sqDist-to-ref, first direction wins an exact tie) neighbour in each
            // tier, collected over the WHOLE scan before any decision is made -- see the module
            // doc for why `d` must stay fixed for the entire scan rather than update as soon as a
            // candidate is found.
            let mut best_strict: Option<(usize, usize, usize, i64)> = None; // dist == d - 1
            let mut best_tie: Option<(usize, usize, usize, i64)> = None; // dist == d
            for dir in 0..EDGES {
                let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                    continue;
                };
                let Some(qi) = self.grid.index(nx, ny) else {
                    continue;
                };
                let nd = self.dist[qi];
                if nd == -1 {
                    continue;
                }
                let sq = sq_dist(nx, ny, ref_x, ref_y);
                if nd + 1 == d {
                    let better = best_strict.is_none_or(|(_, _, _, best_sq)| sq < best_sq);
                    if better {
                        best_strict = Some((qi, nx, ny, sq));
                    }
                } else if nd == d {
                    let better = best_tie.is_none_or(|(_, _, _, best_sq)| sq < best_sq);
                    if better {
                        best_tie = Some((qi, nx, ny, sq));
                    }
                }
            }
            // A strict-tier neighbour always wins over a same-tier one when both exist -- see the
            // module doc's proof that one always does for `d > 0` on a field this module's own
            // `compute` produced; the `best_tie` fallback exists only for a hand-built field that
            // proof doesn't cover.
            let chosen = best_strict.or(best_tie);
            let Some((qi, nx, ny, _)) = chosen else {
                break;
            };
            if best_strict.is_some() {
                d -= 1;
            }
            current = qi;
            x = nx;
            y = ny;
            if d == 0 {
                // Reached start's own hex -- matching the original, it is never pushed.
                break;
            }
        }
        from_target.reverse();
        Some(from_target)
    }
}

/// Squared distance in raw grid `(x, y)` offset coordinates — NOT the hex metric (which would
/// weight the two axes differently on this odd-r layout). `sqDist` in the original's own
/// pseudocode operates on the same offset coordinates [`super::grid::Grid::coords`] returns, never
/// converting through [`hex::hex_to_world`] first.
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

    /// A path returned by [`PassField::path_to`] really is a connected, passable walk: every
    /// consecutive pair is a grid neighbour, and every step crosses a passable edge (leaving-hex
    /// side, matching [`hex::edge_passable`]'s own contract).
    fn assert_walk_is_valid(grid: &SealedGrid, start: usize, path: &[usize]) {
        let mut previous = start;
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
            assert!(
                hex::edge_passable(&grid.hexes[previous], dir),
                "step {previous} -> {step} crosses an impassable edge"
            );
            previous = step;
        }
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
            .path_to(target)
            .expect("target must still be reachable around the wall");
        assert!(
            !path.contains(&centre),
            "the routed path must not cross the sealed hex"
        );
        assert_walk_is_valid(&grid, start, &path);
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
    fn the_blocker_table_keeps_the_cheapest_recorded_cost_per_entity() {
        // width=2, height=3 (x-major indices: (0,0)=0 (0,1)=1 (0,2)=2 (1,0)=3 (1,1)=4 (1,2)=5).
        // Entity 7 occupies (0,1)=1. Two different frontier hexes border it: (0,0)=0 at dist 0
        // (attempt cost 1) and (1,0)=3 at dist 1 (attempt cost 2, reached and processed AFTER hex
        // 0 because it is farther from `start`). The recorded cost must stay 1 -- the cheaper,
        // EARLIER attempt -- not be overwritten by the later, more expensive one.
        let grid = sealed(open_grid(2, 3));
        let start = grid.index(0, 0).unwrap();
        let occupied = grid.index(0, 1).unwrap();
        let field = PassField::compute(&grid, start, |index| (index == occupied).then_some(7));

        let blocker = field.blocker(7).expect("occupant recorded");
        assert_eq!(
            blocker.cost, 1,
            "the cheaper attempt must win, not the later/costlier one"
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
        // A generously large open patch: even though a caller might only ever query
        // `reachable(2)` for this turn's move budget, the underlying field must still have real
        // distances far past that -- a future "optimisation" that stops the flood early once the
        // typical budget is covered would pass every OTHER test in this file and still be wrong.
        let grid = sealed(open_grid(20, 20));
        let field = PassField::compute(&grid, 0, |_| None);
        let farthest = grid.index(19, 19).unwrap();
        assert!(
            field.distance(farthest).is_some(),
            "the flood must reach the far corner even though no caller asked for it"
        );
        assert!(
            field.distance(farthest).unwrap() > 2,
            "sanity: the far corner really is farther than a small move-budget query"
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
    // PassField::path_to
    // -----------------------------------------------------------------------------------------

    #[test]
    fn path_to_an_unreachable_target_is_none() {
        let mut grid = open_grid(3, 1);
        // Seal hex 1 solid so hex 2 becomes provably unreachable from hex 0.
        grid.hexes[1].costs = [100; EDGES];
        let grid = sealed(grid);
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.path_to(2), None);
    }

    #[test]
    fn path_to_the_start_itself_is_an_empty_but_present_path() {
        let grid = sealed(open_grid(3, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.path_to(0), Some(Vec::new()));
    }

    #[test]
    fn path_to_walks_a_straight_line_start_first_target_last() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        let path = field.path_to(4).expect("reachable");
        assert_eq!(
            path,
            vec![1, 2, 3, 4],
            "movement order: first step .. target, start excluded"
        );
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

        let path = field.path_to(target).expect("reachable");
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
    fn a_descent_never_selects_a_neighbour_more_than_one_tier_closer() {
        // A neighbour that is coincidentally MULTIPLE tiers closer than the current hex (only
        // possible because the direct edge to it is sealed, so the flood never used it to reach
        // the current hex, and it independently has its own, much shorter, unrelated route to
        // `start`) must NEVER be selected -- doing so would silently skip a real hop of the walk,
        // producing a path shorter than the hex's own recorded distance and inserting `start`
        // itself as a bogus INTERMEDIATE step. This is the regression a broadened `nd < d` (in
        // place of the original's own `nd + 1 == d`) produces: this exact scenario, unchanged,
        // returns `[p1, start, x]` under that mutation instead of the correct `[p1, x]`.
        //
        // width=5, height=5, x-major indices: `start=(2,2)`, `p1=(3,2)` (X's direction 5, the
        // ONLY genuine one-hop-closer predecessor once both `start<->x` and `start<->p2` are
        // sealed), `x=(2,3)`. `p2=(1,3)` is not `x`'s predecessor here at all (its distance ends
        // up `2`, the SAME tier as `x`, once its direct route through `start` is sealed) -- it
        // exists in this grid only to prove the scenario is not an artefact of `p2` being absent.
        let mut grid = open_grid(5, 5);
        let start = grid.index(2, 2).unwrap();
        let p1 = grid.index(3, 2).unwrap();
        let p2 = grid.index(1, 3).unwrap();
        let x = grid.index(2, 3).unwrap();
        grid.hexes[start].costs[1] = 100; // start -> x, direction 1
        grid.hexes[start].costs[2] = 100; // start -> p2, direction 2
        let grid = sealed(grid);
        let field = PassField::compute(&grid, start, |_| None);

        assert_eq!(field.distance(start), Some(0));
        assert_eq!(field.distance(p1), Some(1));
        assert_eq!(
            field.distance(p2),
            Some(2),
            "p2 must land on x's OWN tier, not one tier closer, or this scenario is not testing \
             what it claims to"
        );
        assert_eq!(field.distance(x), Some(2));

        let path = field.path_to(x).expect("reachable");
        assert_eq!(
            path,
            vec![p1, x],
            "the only correct predecessor is p1 -- start must never appear as an intermediate \
             step, and the walk must not skip a hop"
        );
    }

    #[test]
    fn a_descent_step_can_cross_an_impassable_edge_when_an_unrelated_hex_coincidentally_ties() {
        // NOT a hypothetical -- this exact SHAPE is directly observed on real shipped data
        // (`bar.grid`: descending toward hex 2559, `path_to` picks hex 2618 -- a same-distance hex
        // on the OTHER side of a mutually sealed wall -- over the genuine, passable predecessor
        // hex 2560, because 2618 wins the sqDist tie-break; see the module doc's "consequence,
        // confirmed on real data" section for the exact numbers). `path_to` never checks
        // `hex::edge_passable` during descent (matching the original, per the task brief's own
        // spec), so a same-distance-tier neighbour reached via an ENTIRELY UNRELATED route can
        // still be picked over one reached via a genuinely passable edge.
        //
        // Five hexes on an odd-r grid, x-major indices (width=5, height=5): `start=(2,2)`,
        // `p1=(3,2)`, `p2=(1,3)`, `x=(2,3)`. Both p1 and p2 are direct (dist-1) neighbours of
        // `start`, and both are direct neighbours of `x` -- but `x`'s direction toward `p2` (3) is
        // scanned before its direction toward `p1` (5), and `p2` also has the smaller
        // squared-offset distance to `x` (1 vs 2), so `path_to` picks `p2` twice over. The direct
        // `start<->x` edge and the `p2->x` edge are both sealed, forcing `x`'s REAL predecessor to
        // be `p1` (via a genuinely open edge) while `p2` only ties `x`'s distance by coincidence.
        let mut grid = open_grid(5, 5);
        let start = grid.index(2, 2).unwrap();
        let p1 = grid.index(3, 2).unwrap();
        let p2 = grid.index(1, 3).unwrap();
        let x = grid.index(2, 3).unwrap();
        grid.hexes[start].costs[1] = 100; // start -> x, direction 1
        grid.hexes[p2].costs[0] = 100; // p2 -> x, direction 0
        let grid = sealed(grid);
        let field = PassField::compute(&grid, start, |_| None);

        assert_eq!(field.distance(p1), Some(1));
        assert_eq!(
            field.distance(p2),
            Some(1),
            "p2 is still reachable, its edge to x is sealed"
        );
        assert_eq!(
            field.distance(x),
            Some(2),
            "x is reached only via p1 now the direct and p2 routes are both sealed"
        );

        let path = field.path_to(x).expect("reachable");
        assert_eq!(
            path,
            vec![p2, x],
            "path_to must pick p2 over the genuinely-connected p1 -- direction order and \
             sqDist both favour it, exactly as on bar.grid"
        );
        assert!(
            !hex::edge_passable(&grid.hexes[p2], 0),
            "the picked step must actually be impassable, or this test is not exercising the \
             property it claims to"
        );
    }
}
