//! Signals: the six places the game pokes the script graph, and the one property that makes them
//! unlike every other condition — **a signal is an IMPULSE, not a latch**.
//!
//! Recon: `docs/audit/recon-script-02-triggers.md` §2.3; confirmed by the coordinator with a
//! disassembler at `0x62E2A0`, where one handler does all four steps in a row:
//!
//! ```text
//! mov [edi+0x11], 1   ; internal state = 1
//! call 0x6295B0(1)    ; notify subscribers -- a trigger may fire HERE
//! mov [edi+0x11], 0   ; internal state = 0
//! call 0x6295B0(0)    ; notify again
//! ```
//!
//! # The two consequences that shape the whole language
//!
//! * In `on_kill(x) & context(y)` the CONTEXT has to be true **already**, before the kill. The `&`
//!   is true only for the width of the impulse, and the impulse is over before the emitting call
//!   returns.
//! * **Two signals joined by `&` never coincide.** Not a bug in the port and not a bug in the
//!   engine: it is how the language is built, and the shipped campaign is written around it —
//!   `(context(police_dept,2) | context(police_dept,3)) & (on_kill(specops) | on_kill(stormtrooper))`
//!   puts the level conditions on one side and the signals on the other, joined by `&`, with the
//!   signals only ever joined to each other by `|`. The grammar has no `AND_SIGNAL` token at all.
//!
//! A port that latched signals ("both have happened at some point") would pass every test written
//! about formulas and quietly play a different campaign.
//!
//! # Who emits
//!
//! Nobody yet, on purpose. Emission from the real places in the game — end of a conversation, a
//! death, a door being used, the start of a turn, leaving a level — is task A5 of the plan, and it
//! is a task of its own because three green merges once produced a silent loading screen for
//! exactly the reason that the wiring lay BETWEEN the tasks. This module is the receiving end:
//! [`Registry::signal`] and [`Registry::signal_about`].

use super::cond::{CondId, CondKind};
use super::registry::Registry;

/// Which signal. The doc of each variant is its imaginary-token name in `off_7097F8`.
///
/// Seven variants for six live signals: `on_end_turn` (`ONETURN_SIGNAL`) is in the grammar and in
/// the port's parser, and appears zero times in shipped data (recon §2.3). It is here so that a
/// file using it builds a node instead of falling into a silent hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignalKind {
    /// `on_start_turn` → `ONSTURN_SIGNAL` (122). No argument.
    ///
    /// ⚠️ WHOSE turn is recon UNRESOLVED-3 — the class was not identified. The port emits it from
    /// one place (A5) and that place decides.
    StartTurn,
    /// `on_end_turn` → `ONETURN_SIGNAL` (123). No argument, no shipped occurrence.
    EndTurn,
    /// `on_leave_level(<level>)` → `ONLEAVELEVEL_SIGNAL` (124), the bus's `kind = 11`.
    ///
    /// The handler (`0x62EE10`) compares its own string against the name of the level being left,
    /// and an EMPTY string is true unconditionally.
    LeaveLevel,
    /// `on_talk(<who>)` → `ONTALK_SIGNAL` (121). Fires when a conversation ENDS.
    Talk,
    /// `on_kill(<who>)` → `ONKILL_SIGNAL` (118).
    Kill,
    /// `on_dead(<who>)` → `ONDEAD_SIGNAL` (119).
    ///
    /// A different token and a different hidden task type from [`Self::Kill`] (`KILL_TASK` 61 vs
    /// `DEAD_TASK` 62). What the mechanical difference is — who counts as the killer, whether death
    /// by scenery counts — is recon UNRESOLVED-4 and is NOT decided here: the port keeps them
    /// separate so that the answer can be applied to one of them without touching the other.
    Dead,
    /// `on_use(<what>[, <who>])` → `ONUSE_SIGNAL` (120), the bus's `kind = 2`.
    Use,
}

/// One signal leaf as the script declared it: what it listens for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalSpec {
    pub kind: SignalKind,
    /// The first argument, lower-cased. Empty for `on_start_turn` / `on_end_turn`, and an empty
    /// string matches any emission — which is the original's rule for `on_leave_level` and the only
    /// possible rule for an argument-less signal.
    pub key: String,
    /// The second argument of `on_use(<what>, <who>)` and `on_leave_level(<level>, <who>)`,
    /// lower-cased.
    ///
    /// ⚠️ Unverified: the read handler (`0x62E2A0`) compares only the FIRST key, so what the second
    /// argument narrows is not established. The port matches on it when the emitter supplies a
    /// subject and ignores it when the emitter supplies none, which cannot make a node fire that
    /// the original would not.
    pub who: Option<String>,
}

impl SignalSpec {
    /// Does an emission of `key` (about `subject`, when the emitter knows one) reach this node?
    #[must_use]
    pub fn matches(&self, key: &str, subject: Option<&str>) -> bool {
        if !self.key.is_empty() && !self.key.eq_ignore_ascii_case(key) {
            return false;
        }
        match (&self.who, subject) {
            (Some(expected), Some(actual)) => expected.eq_ignore_ascii_case(actual),
            _ => true,
        }
    }
}

impl Registry {
    /// A signal arrived from the game. ≙ the shared handler body at `0x62E2A0` / `0x62EE10` /
    /// `0x629210`.
    ///
    /// Every matching leaf is raised, propagated, dropped and propagated again — one leaf fully
    /// finished before the next one starts, because in the original each subscriber's handler does
    /// the whole up-and-down itself. Any trigger this wakes has its act queued by the time the call
    /// returns; see [`Registry::take_fired`].
    pub fn signal(&mut self, kind: SignalKind, key: &str) {
        self.signal_about(kind, key, None);
    }

    /// [`Self::signal`] with the subject the second argument of `on_use` names.
    pub fn signal_about(&mut self, kind: SignalKind, key: &str, subject: Option<&str>) {
        let listeners: Vec<CondId> = self
            .signal_leaves(kind)
            .iter()
            .copied()
            .filter(|id| match &self.condition(*id).kind {
                CondKind::Signal(spec) => spec.matches(key, subject),
                _ => false,
            })
            .collect();
        for id in listeners {
            self.cond_pulse(id);
        }
        // The tasks of a quest hang off the same signal objects the condition leaves do
        // ([`super::task`]); a `talk(moru)` criterion and an `on_talk(moru)` trigger are two
        // subscribers of one impulse.
        self.task_signal(kind, key);
    }
}
