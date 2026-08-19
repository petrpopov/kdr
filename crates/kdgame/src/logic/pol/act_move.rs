//! Task D1: the six verbs that WALK somebody — `walk`, `run`, `crawl` and their `z` forms.
//!
//! Recon: `docs/audit/recon-script-04-acts.md` §Q5 (the whole of it), plus this task's own reading
//! of `sub_5AD870`'s decorator switch and of the movement-parameter table at VA `0x70AAD8`.
//! Seam contract: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
//!
//! All six are ONE class of the original, `PoL::MovePersonAct` (vtable `0x69AB74`, second base
//! `EntityObserver` `0x69ABA0`); the verb decides two things and nothing else — which of the
//! [`MoveGait`] rows to apply, and whether the second argument is a pair of coordinates or the name
//! of a labelled grid cell.
//!
//! | verb | `[ДАН]` uses | gait row | target |
//! |---|---|---|---|
//! | `walk(who,x,y)` | 35 | 0 | coordinates |
//! | `run(who,x,y)` | 22 | 1 | coordinates |
//! | `crawl(who,x,y)` | 0 | 2 | coordinates |
//! | `walkz(who,zone)` | 0 | 0 | zone name |
//! | `runz(who,zone)` | 11 | 1 | zone name |
//! | `crawlz(who,zone)` | 0 | 2 | zone name |
//!
//! # ⭐ This is the first LASTING verb of session D, and its criterion is a real one
//!
//! `wait`/`camfocus` count seconds and `open`/`close` count a duration the door hands them; a walk
//! ends when the WORLD says the walk ended. `[ПСК]` `PoL::MovePersonAct::update` (`0x633AB0`):
//!
//! ```text
//! v3 = this->activity;                       // +64
//! if (v3 != 0) {
//!     if (v3->isRunning(1)) return;          // still walking -- nothing else happens
//!     ...restore +52/+56/+60 onto the mover, unsubscribe, release the activity...
//! }
//! this->done = 1;                            // +49, UNCONDITIONAL
//! ```
//!
//! So an act whose `start` created no activity is done in its first `update`, and one that did is
//! done in the first `update` after the body stopped. **There is no timeout**, and there is no
//! error path either: every give-up in `start` is silent.
//!
//! # ⭐ A scripted walk pays nothing, and that is measured rather than assumed
//!
//! `start` builds the activity with `sub_5AD870(entity, path, 0x80020)`, and that word carries
//! none of the three movement-point classes: `UpdateMPDrv` (bit `0x1`, the only class in the whole
//! chain that SPENDS a point), `MPLimitDrv` (`0x4`) and `StepLimitDrv` (`0x8`). Each bit's gate and
//! the constructor behind it are disassembled in [`crate::logic::activity`]'s own constants —
//! [`DRV_UPDATE_MP`](crate::logic::activity::DRV_UPDATE_MP),
//! [`DRV_MP_LIMIT`](crate::logic::activity::DRV_MP_LIMIT),
//! [`DRV_STEP_LIMIT`](crate::logic::activity::DRV_STEP_LIMIT) — and the class names come out of the
//! image's own RTTI, not out of a guess. `docs/audit/recon-script-04-acts.md` §5 listed this as
//! UNRESOLVED; it no longer is.
//!
//! Consequence for the campaign: a cutscene walks a body with no points left, over a route it could
//! never afford, and the body's balance is exactly what it was when the scene started.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use super::world::{MoveGait, MoveTarget, ScriptMove};

/// Which gait row the verb asks for, and whether its target is a name.
///
/// `None` for a verb this module does not own — [`super::act::LeafAct`] only builds the movement
/// timing for the six, so that case is unreachable rather than a fallback with a meaning.
#[must_use]
fn shape(verb: ActVerbKind) -> Option<(MoveGait, bool)> {
    match verb {
        ActVerbKind::Walk => Some((MoveGait::Walk, false)),
        ActVerbKind::Run => Some((MoveGait::Run, false)),
        ActVerbKind::Crawl => Some((MoveGait::Crawl, false)),
        ActVerbKind::WalkZ => Some((MoveGait::Walk, true)),
        ActVerbKind::RunZ => Some((MoveGait::Run, true)),
        ActVerbKind::CrawlZ => Some((MoveGait::Crawl, true)),
        _ => None,
    }
}

/// Is this verb one of the six? [`super::act::LeafAct::new`] asks before choosing its timing.
#[must_use]
pub fn is_move_verb(verb: ActVerbKind) -> bool {
    shape(verb).is_some()
}

/// ⭐ `PoL::MovePersonAct::start` (`0x633810`) — called from [`super::act::LeafAct::start`], i.e. in
/// a frame of its own, one before the first `update` that will start asking whether the walk is
/// over.
///
/// The seven steps and every give-up among them belong to
/// [`ScriptWorld::script_move`](super::world::ScriptWorld::script_move); what is decided HERE is
/// only what the verb itself says — the gait row and the shape of the target. A call whose
/// arguments do not parse into either shape is a give-up too, and a silent one: the original's own
/// constructor would have stored an empty `sys_id`, which `sub_5C6A50` then fails to find.
pub fn move_start(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) -> Option<ScriptMove> {
    let (gait, zonal) = shape(verb)?;
    let who = args
        .first()
        .and_then(Arg::as_ident)
        .filter(|s| !s.is_empty())?;
    let target = if zonal {
        MoveTarget::Zone(
            args.get(1)
                .and_then(Arg::as_ident)
                .filter(|s| !s.is_empty())?,
        )
    } else {
        // Both coordinates are `INTEGER` lexemes in every shipped call; a `walk` written with a
        // float would not parse into `Arg::Int` and is refused here rather than rounded.
        let x = i32::try_from(args.get(1).and_then(Arg::as_int)?).ok()?;
        let y = i32::try_from(args.get(2).and_then(Arg::as_int)?).ok()?;
        MoveTarget::Cell { x, y }
    };
    let started = ctx.world().script_move(who, target, gait);
    match started {
        Some(handle) => eprintln!(
            "kdr pol: {}({who}, {target:?}) -> body #{} walking",
            super::act::verb_keyword(verb),
            handle.body
        ),
        // Which of the five give-ups it was is diagnosed by the world, which is the only side that
        // knows. The original prints nothing at all here.
        None => eprintln!(
            "kdr pol: {}({who}, {target:?}) -> nobody walks; the act is done",
            super::act::verb_keyword(verb)
        ),
    }
    started
}

/// ⭐ `PoL::MovePersonAct::update` (`0x633AB0`) — called from [`super::act::LeafAct::update`] every
/// frame the act lives.
///
/// `true` when the act is finished with this frame. The restore half runs exactly once, in the
/// frame the activity is first found stopped, which is the same frame the original's `+49` goes up.
pub fn move_update(handle: Option<ScriptMove>, ctx: &mut ActCtx<'_>) -> bool {
    let Some(handle) = handle else {
        // `if (activity != 0)` was false: nothing to ask, nothing to restore, `done = 1`.
        return true;
    };
    if ctx.world().script_move_running(handle.body) {
        return false;
    }
    ctx.world().script_move_finish(handle);
    true
}
