//! M6.1: a body's live HP pool, and the ONE arithmetic rule the original applies to it --
//! `sub_5142C0`, the ONLY writer of the live-HP dword (recon note `0x5142C0`, disassembled in
//! full 2026-08-05, `status: understood`).
//!
//! # What `sub_5142C0` does (disassembled, not inferred)
//!
//! ```c
//! void sub_5142C0(pool, delta) {
//!     if (delta == 0) return;                       // no-op, not even a message
//!     if (pool->flags & 0x100000) return;            // some pool-state gate this port does not model
//!     hp = delta + pool->hp;
//!     hp = hp < 0 ? 0 : (hp > pool->max ? pool->max : hp);
//!     pool->hp = hp;
//!     post_message(8);                               // "HP changed" -- not modeled, nothing here
//!                                                     // has a message bus yet
//! }
//! ```
//!
//! [`Health::apply_delta`] is exactly this clamp-and-assign step: `delta == 0` is a no-op (an
//! early exit the original takes even before touching the pool at all, reproduced here rather than
//! treated as a harmless `current + 0`), a negative `delta` is damage, a positive one is healing --
//! ONE function for both directions, because the original has only one. The `flags & 0x100000` gate
//! is NOT modeled: recon never resolved what that bit means or who sets it, and a body this crate
//! tracks health for has no such flags field to test.
//!
//! A living character reaches this pool through `sub_516680(person) = *(person+19)`, and its
//! current value through the getter `sub_516340(pool) = *(pool+7)` -- both are `level::scene`'s
//! concern (`PopulationPlacement::health`), not this module's; this module is pure arithmetic over
//! `(current, max)`, with no notion of "which body" at all.
//!
//! # Death
//!
//! `sub_530710` (the start-of-turn handler, recon note `0x530710`) and `sub_5142C0`'s own callers
//! both test the pool for emptiness with `sub_516340(pool) == 0` -- never `<= 0`. Because
//! `apply_delta` already clamps its result DOWN to zero before it can ever go negative, `== 0` and
//! `<= 0` are equivalent on any value this type can hold; [`Health::is_dead`] is still written as
//! `current == 0`, matching what the original literally tests, rather than `<= 0`, which is a
//! stronger claim (that a negative `current` could exist and should also count) this type's own
//! invariant never lets happen.
//!
//! # What this module does NOT do
//!
//! No regeneration -- the original has none (M6 recon fact, see `CLAUDE.md`'s M6 section: healing
//! is `TreatmentManager`/`MedikitThing`-only, M6.7). No damage sources, no status effects, no
//! `HumanDeathStrategy` dispatch, no message bus. This module is the balance and its one clamp
//! rule; everything that decides WHEN to call [`Health::apply_delta`] and what to do once
//! [`Health::is_dead`] answers `true` is a later task's job.

/// A body's live HP pool: `(current, max)`, both taken from the original's `pool[+7]` /
/// `**(pool[+6]+80)` (module doc). `max` never changes here -- nothing in the recon corpus shows
/// the original's own max HP moving during play either, only `current` moving toward and away from
/// it.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    pub current: i32,
    pub max: i32,
}

impl Health {
    /// A freshly spawned body: full health, exactly as every placed body in this port starts (no
    /// save/load exists yet to place one at anything else).
    #[must_use]
    pub const fn full(max: i32) -> Self {
        Self { current: max, max }
    }

    /// `sub_5142C0`'s own clamp-and-assign, see the module doc. `delta == 0` changes nothing
    /// (matching the original's own early exit, taken before the pool is even read); otherwise
    /// `current` moves by `delta` and is clamped to `0..=max` -- a negative `delta` is damage, a
    /// positive one is healing, and both go through this one path because the original has only
    /// one.
    pub fn apply_delta(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.current = (self.current + delta).clamp(0, self.max);
    }

    /// The pool is empty -- `sub_516340(pool) == 0`, the literal test both `sub_530710` and
    /// `sub_5142C0`'s callers use (module doc's "Death" section on why this is `== 0`, not `<= 0`).
    #[must_use]
    pub const fn is_dead(&self) -> bool {
        self.current == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh body starts full, and full is not dead.
    #[test]
    fn full_starts_at_max_and_is_not_dead() {
        let health = Health::full(50);
        assert_eq!(health.current, 50);
        assert_eq!(health.max, 50);
        assert!(!health.is_dead());
    }

    /// Damage (a negative delta) is clamped at zero, not allowed to go negative -- `sub_5142C0`'s
    /// own `hp < 0 ? 0 : ...` branch.
    #[test]
    fn damage_clamps_at_zero_rather_than_going_negative() {
        let mut health = Health::full(10);
        health.apply_delta(-999);
        assert_eq!(health.current, 0);
    }

    /// Healing (a positive delta) is clamped at `max`, not allowed to overshoot it --
    /// `sub_5142C0`'s own `hp > max ? max : ...` branch. Also covers "healing above max does not
    /// raise max": `max` itself never moves.
    #[test]
    fn healing_clamps_at_max_and_never_raises_it() {
        let mut health = Health {
            current: 40,
            max: 50,
        };
        health.apply_delta(999);
        assert_eq!(health.current, 50);
        assert_eq!(health.max, 50);
    }

    /// `delta == 0` is a no-op -- the original's own early exit, taken before the pool is even
    /// read (module doc). Pinned against a `current` that is NOT already at a clamp boundary, so a
    /// mutation that turned this into "clamp current against itself" would still be caught.
    #[test]
    fn zero_delta_is_a_no_op() {
        let mut health = Health {
            current: 27,
            max: 50,
        };
        health.apply_delta(0);
        assert_eq!(health.current, 27);
    }

    /// Death is exactly `current == 0`, reached by damage that exactly empties the pool -- not
    /// "below zero", which [`Health::apply_delta`]'s own clamp never lets happen.
    #[test]
    fn death_is_current_reaching_exactly_zero() {
        let mut health = Health::full(10);
        assert!(!health.is_dead());
        health.apply_delta(-9);
        assert!(!health.is_dead());
        health.apply_delta(-1);
        assert!(health.is_dead());
    }

    /// One more point of damage past the pool already being empty stays dead, stays clamped --
    /// there is no "overkill" state this type can represent, matching the original's own clamp.
    #[test]
    fn damage_past_empty_stays_dead_and_clamped() {
        let mut health = Health::full(10);
        health.apply_delta(-10);
        assert!(health.is_dead());
        health.apply_delta(-5);
        assert!(health.is_dead());
        assert_eq!(health.current, 0);
    }
}
