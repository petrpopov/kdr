//! `PoL::Act` — the ten-slot act interface and every act object the scheduler runs.
//!
//! Recon: `docs/audit/recon-script-04-acts.md` (the interface table in §1, the two composites in
//! §Q1, the verb table in §3, the tick-by-tick trace of the first scene in §4). Spec §2.3, plan
//! task A4.
//!
//! # The interface
//!
//! An act is an object with a ten-slot vtable; seven slots carry meaning and are the seven methods
//! of [`Act`]:
//!
//! | slot | offset | method | original |
//! |---|---|---|---|
//! | 3 | +12 | [`Act::stop`] | `SequentialAct::stop` 0x633C30 calls it on every unfinished child |
//! | 4 | +16 | [`Act::is_started`] | `WaitAct` 0x630B90 = `return this[8]` |
//! | 5 | +20 | [`Act::start`] | `SequentialAct::start` 0x633C60 calls it on the first child |
//! | 6 | +24 | [`Act::update`] | `WaitAct::update` 0x62FEF0, `float` argument |
//! | 7 | +28 | [`Act::is_done`] | checked before `update`, never merged with it |
//! | 8 | +32 | [`Act::is_terminating`] | `return 1` everywhere except `CamFollowAct` |
//! | 9 | +36 | [`Act::is_game_ending`] | `return 1` only in `WinGameAct` / `LooseGameAct` |
//!
//! # The three facts that decide every timing in the campaign
//!
//! 1. **`start()` and the first `update()` happen in DIFFERENT frames.** The racer `sub_5C27D0`
//!    is an `if (!isStarted()) start(); else update(dt);` — never both. A test that calls the two
//!    in a row measures something the game never does. See [`super::sched::ActQueue::tick`].
//! 2. **`|` finishes with the LAST child, and counts only children whose `is_terminating()` is
//!    true.** `ParallelAct::isDone` (0x62B2D0) is `total != 0 && done == total`, where `total` was
//!    counted once in the constructor over `isTerminating`. `camfollow` returns false there, so it
//!    is not in `total` at all and never holds a scene up.
//! 3. **`wait(N)` is N SECONDS of real time**, not turns and not frames: the number is `atof`'d
//!    into a `f32` field and the same `dt` that drives animation is subtracted from it.
//!
//! Together these dissolve the apparent contradiction in `(camfocus(x) | wait(1))`: `camfocus`
//! lasts exactly 0.5 s (the constant at VA `0x682AB4` is `0.5f`, read from the image), `wait(1)`
//! lasts 1 s, and the group ends after 1 s.
//!
//! # What is real here and what is a stub
//!
//! Task A4 owns the SHAPE of execution — the queue, the two composites, the clock. It deliberately
//! owns none of the effects: the verbs are stubs that write their own call text into [`ActLog`] and
//! finish. Timing, however, is not a stub, because a wrong duration would not show up until the
//! camera arrives (session D) and would then look like a camera bug:
//!
//! | verb | here | later |
//! |---|---|---|
//! | `wait(N)` | real, N seconds | — |
//! | `camfocus` | real, 0.5 s, D2: the target lookup and the flight ([`super::act_cam`]) | — |
//! | `camfollow` | real, never finishes and never counts; D2: it really aims, every frame | — |
//! | `sscene` | real decorator: runs its inner act, one event per mode change | S8 adds curtains, `anispeed`, muting |
//! | `open`/`close` | C2: real — the DOOR hands `start` the duration ([`super::act_entity`]) | the duration itself, once a door can animate |
//! | `walk`/`run`/`crawl`(`z`) | D1: real — lasts exactly as long as the WALK does ([`super::act_move`]) | — |
//! | `movie`/… | stub, finishes in its first `update` | later sessions make them last as long as the world takes |
//! | everything instant (`say`, `spawnz`, `exp`, …) | faithful timing already | C1–C3 hang the real effect on the same call |
//!
//! Since task C0 an act is also handed a [`world`](super::world::ScriptWorld) beside the log — the
//! seam sessions C and D hang those effects on
//! (`docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`). C0 laid the wire and
//! nothing else; three tasks then hung verbs on it, each in a module of its own, all called from
//! [`LeafAct::update`] in the same frame the act logs itself:
//!
//! * C1 — [`super::act_world`]: `exp`, `give`, `money`, `alignment`;
//! * C2 — [`super::act_entity`]: `spawnz`, `disappear`, `destruct`, `open`, `close`, the three
//!   `*_hero` verbs — and `open`/`close` are the only ones whose TIMING the world decides;
//! * C3 — [`super::act_campaign`]: `enable_level`, `disable_level`, `phase`, `level`, `movie`,
//!   `wingame`/`loosegame`;
//! * D1 — [`super::act_move`]: `walk`, `run`, `crawl`, `walkz`, `runz`, `crawlz`. Unlike all of the
//!   above these are LASTING, and both halves of the original's own shape are here: `start` asks
//!   the world for a walk, `update` asks it whether that walk is over.
//! * D2 — [`super::act_cam`]: `camfocus`, `camfollow` — the only two verbs whose work is split
//!   across `start` AND `update`, which is why they are hooked from [`Timing`] rather than from the
//!   `perform` line.
//!
//! Everything else in the table above is still exactly the stub it describes.
//!
//! **The one deliberate divergence in `camfocus` is gone as of task D2.** The original resolves
//! its target three ways and, when all three miss, back-dates the start by 0.5 s so the act ends on
//! its first `update`. Task A4 had no world to look in, so a faithful port of that branch would
//! have made `camfocus` instant ALWAYS and silently shortened every scene in the campaign; the stub
//! therefore assumed the target resolves, and said so here. D2 added the lookup and the miss branch
//! together, as that note required — see [`super::act_cam`] for both, and for the disassembly of
//! the two tails of `0x633E20`.
//!
//! # Where the log is written
//!
//! Every leaf act writes exactly one [`ActEvent`], **on its first `update()`** — the call in which
//! the original's instant acts do their work (their `update` bodies end in an unconditional
//! `done = 1`). For `wait`/`camfocus`/`camfollow` the original's work sits in `start()` instead, so
//! their event is logged one frame later than the original acts; that is a property of the LOG, not
//! of the timing, and it buys a trace in which one frame means one act. `sscene` is the one
//! composite that logs, because entering and leaving the mode is itself an observable effect.

use super::act_campaign::{self, CampaignState};
use super::ast::{ActExpr, ActVerb, ActVerbKind, Arg, QuestMsg};
use super::world::ScriptWorld;
use std::collections::HashMap;

mod build;
mod composite;
mod context;
mod leaf;
mod scene_report;
#[cfg(test)]
mod tests;

pub use self::build::*;
pub use self::composite::*;
pub use self::context::*;
pub use self::leaf::*;
pub use self::scene_report::*;

/// How long `camfocus` flies, in seconds. `[ДИЗ]` the `.rdata` constant at VA `0x682AB4` is
/// `00 00 00 3F` = `0.5f`; read as `f64` the same bytes would be `32.0`, which is why the recon
/// insists it is a `f32`.
pub const CAMFOCUS_SECONDS: f32 = 0.5;

/// How hard `camfollow` pulls the camera, in seconds of smoothing — the immediate `0x3E4CCCCD` in
/// `PoL::CamFollowAct::update` (0x631EA0). D2 is what finally passes it to a camera, from
/// [`super::act_cam::follow_update`].
pub const CAMFOLLOW_SMOOTHING: f32 = 0.2;

/// How deep [`build`] follows act references before it gives up. The original has no such limit and
/// would recurse until the stack ran out; a cycle is a data error, and the port would rather log it.
pub const MAX_REF_DEPTH: usize = 32;
