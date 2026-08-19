//! Task C2: the verbs that touch BODIES, DOORS and the SQUAD — `spawnz`, `disappear`, `destruct`,
//! `open`, `close`, `add_hero`, `force_add_hero`, `remove_hero`.
//!
//! Recon: `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §4/§5,
//! `docs/audit/recon-script-04-acts.md` §Q6, `docs/audit/recon-script-06-campaign.md` §Вопрос 6.
//! Seam contract: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
//!
//! Every verb here is one act CLASS of the original, and this module is the body of those classes:
//! it decides what to ask of the world and when, and [`super::world::ScriptWorld`] is what answers.
//! The level-side implementation of that trait is task C4 — until it lands the game passes
//! [`super::world::NoWorld`] and these verbs are observable only through the act log and through a
//! test's own world.
//!
//! | verb | class | address | shape |
//! |---|---|---|---|
//! | `spawnz(X)` | `PoL::SpawnAct` | `0x630730` | instant |
//! | `disappear(X)` | `PoL::DisappearAct` | `0x633460` | instant |
//! | `destruct(X)` | `PoL::DestructAct` | `0x630D10` | instant |
//! | `open(X)` / `close(X)` | `PoL::DoorAct` | `0x62FFA0` / `0x630040` | ⭐ **lasting** |
//! | `add_hero` / `force_add_hero` / `remove_hero` | `PoL::HeroAct` | `0x5D11E0` | instant |
//!
//! # ⭐ The doors are the only lasting acts of session C, and they are why the seam looks like this
//!
//! `[ПСК]` `PoL::DoorAct::start` `0x62FFA0` finds the level object (`sub_4315D0(objects, name)`),
//! checks that it carries the door property (`*(obj + 384) != 0`), and then takes its DURATION from
//! the door itself: `t = sub_4367F0(obj, {now, flag ? 1.0f : 0.0f})`, `remaining = t − now`. The
//! update `0x630040` counts that remainder down exactly as `wait` does. A door that is not found
//! leaves `remaining` at its constructed `0.0`, so **the act finishes on its first `update`, with
//! no crash and no diagnostic**.
//!
//! A number handed to the act in the frame it starts cannot be recovered by walking its log
//! afterwards, which is the whole reason [`super::act::ActCtx`] carries a world at all rather than
//! `PolRuntime` reading effects back out of [`super::act::ActLog`] (contract §1).
//!
//! ⚠️ **This port's doors move instantly.** `sub_4367F0` is the max blend over the door's joints,
//! and the port has neither door animation nor the `UseActivity` that waits on one — the same
//! divergence [`crate::logic::doors::Doors::toggle`] already records. So C4's `door()` answers
//! `0.0` for a door it FOUND as well as for one it did not, and a scene that says something after
//! opening a door runs faster here than in the original. The mechanism is reproduced; the value is
//! not measured, and is not invented either.
//!
//! # ⛔ `die(X)` is not here
//!
//! `docs/audit/recon-script-04-acts.md` §Q6 records the class behind it as "probably
//! `PoL::ShootDieAct` — **not taken apart**", and the shipped campaign uses the verb zero times.
//! [`super::world::ScriptWorld`] deliberately has no method for it; the verb stays the stub task A4
//! left, and the debt is a line in `PLAN.md`.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};

/// How much damage `destruct(X)` deals — `[ДИЗ]` `PoL::DestructAct` `0x630D10` pushes the immediate
/// `1176256512` = `0x461C4000` = **10000.0f** into `dword_70BDF4->vtbl[6](X, damage)`.
///
/// ⛔ **Nothing applies it.** The port has no destructible object at all:
/// [`crate::logic::objects::is_destructible`] is a predicate with no consumer, and building a
/// destruction system was explicitly not part of task C2. The constant lives here so that the one
/// fact recon did establish about this verb is not lost between now and the task that uses it.
/// `[ДАН]` the verb occurs 0 times in the shipped `.act` files.
pub const DESTRUCT_DAMAGE: f32 = 10_000.0;

/// The `sys_id` a one-argument entity verb names, or `None` when the call carries none.
///
/// Every class in this module opens the same way — `if (name.empty()) { done; return; }` — so the
/// empty case is the original's own short-circuit rather than a guard the port added.
fn subject(args: &[Arg]) -> Option<&str> {
    args.first()
        .and_then(Arg::as_ident)
        .filter(|name| !name.is_empty())
}

/// The INSTANT half of task C2, called from [`super::act::LeafAct::update`] beside the log write —
/// the frame in which the original's instant acts do their work and then set `done = 1`.
///
/// A verb this module does not own falls through untouched, so C1 (`act_reward`) and C3
/// (`act_campaign`) can hang their own appliers on the same line without ordering trouble.
pub fn perform(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(name) = subject(args) else {
        return;
    };
    match verb {
        // `PoL::SpawnAct::execute` `0x630730`: build a one-rule list `SpawnOnlyWithSysId(X)`, hand
        // it to spawner slot 12 (`sub_54B490`), then raise event 25 "the level's cast changed".
        // A name the table does not carry places nothing and is not an error (recon 09 §4.3).
        ActVerbKind::SpawnZ => {
            let placed = ctx.world().spawn_by_sys_id(name);
            eprintln!("kdr pol: spawnz({name}) -> {placed} body(ies)");
        }
        // `PoL::DisappearAct::execute` `0x633460`: `while (e = sub_5C6A50(X)) sub_5C6960(e);` --
        // a LOOP, so every body carrying this `sys_id` goes, not just the first. On `h_house`
        // `disappear(controller)` takes both the light and the medium one. None found: nothing
        // happens, no diagnostic. ⚠️ This is not a death (recon 09 §5).
        ActVerbKind::Disappear => {
            let removed = ctx.world().disappear(name);
            eprintln!("kdr pol: disappear({name}) -> {removed} body(ies)");
        }
        // `PoL::DestructAct` `0x630D10`, see `DESTRUCT_DAMAGE`. The damage is in the diagnostic
        // rather than in an argument on purpose: the world has nothing to apply it to yet, and a
        // parameter nobody reads would look like the mechanic exists.
        ActVerbKind::Destruct => {
            ctx.world().destruct(name);
            eprintln!(
                "kdr pol: destruct({name}) -- {} damage, nothing takes it yet",
                DESTRUCT_DAMAGE
            );
        }
        // `PoL::HeroAct` `0x5D11E0`. The `force_` prefix is the ROSTER half and only that half:
        // write the name in first (`sub_5C9640(sub_5CA090(), name)`), because the join itself
        // (`sub_5C62E0`) opens with `sub_5CA0A0(name)` and refuses a name that is not there.
        ActVerbKind::ForceAddHero => {
            ctx.world().roster_set(name, true);
            let joined = ctx.world().squad_add(name);
            eprintln!("kdr pol: force_add_hero({name}) -> joined={joined}");
        }
        // ⚠️ Without `force_` nothing is written to the roster, so this does nothing at all for a
        // name that was never admitted -- silently, exactly as the original does. See
        // `crate::logic::squad::HeroRoster` for what that costs while the roster's seed is unknown.
        ActVerbKind::AddHero => {
            let joined = ctx.world().squad_add(name);
            eprintln!("kdr pol: add_hero({name}) -> joined={joined}");
        }
        // The remove branch. `force_remove_hero` is not a keyword of the language, so the roster
        // erase (`sub_5CA730`) is unreachable from shipped data and is not called here: this is the
        // non-force path, which only calls `sub_5C71A0(e)`.
        ActVerbKind::RemoveHero => {
            let left = ctx.world().squad_remove(name);
            eprintln!("kdr pol: remove_hero({name}) -> left={left}");
        }
        _ => {}
    }
}

/// ⭐ `PoL::DoorAct::start` `0x62FFA0` — ask the door to move and take its duration back, in
/// SECONDS. Called from [`super::act::LeafAct::start`], i.e. in a frame of its own, one before the
/// first `update` that will start counting it down.
///
/// `open` is the `flag = 1` branch (`sub_4367F0`'s second argument `1.0f`), `close` the `flag = 0`
/// one. `0.0` means "finish on the first `update`", which is what the original does for a name that
/// is not a door on this level — and, in this port, also for a door that IS one (see the module
/// doc).
pub fn door_start(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) -> f32 {
    let open = match verb {
        ActVerbKind::Open => true,
        ActVerbKind::Close => false,
        // Not a door verb: the caller only builds `Timing::Door` for the two above, so this is
        // unreachable rather than a fallback with a meaning.
        _ => return 0.0,
    };
    let Some(name) = subject(args) else {
        return 0.0;
    };
    let seconds = ctx.world().door(name, open);
    eprintln!(
        "kdr pol: {}({name}) -> {seconds}s",
        if open { "open" } else { "close" }
    );
    seconds
}
