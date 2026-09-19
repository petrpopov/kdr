//! The six campaign verbs, hung on the world seam — task C3.
//!
//! Recon: `docs/audit/recon-script-06-campaign.md` (§1 for the slot table each verb is a wrapper
//! over, §Q2 for `level`, §Q4 for `phase`, §Q6 for `wingame`/`loosegame`, §Q7 for `movie`). Contract:
//! `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`, decisions 3 and 6.
//!
//! Every one of these acts is a thin wrapper over a virtual slot of the spawner
//! ([`Campaign`](crate::logic::campaign::Campaign)) plus, where the effect leaves the campaign and
//! touches the level, one call into [`ScriptWorld`](super::world::ScriptWorld):
//!
//! | verb | act, VA | slot | campaign | world |
//! |---|---|---|---|---|
//! | `enable_level(X)` | `EnableLevelAct` `0x633D60` | 10 | `set_level_enabled(X, true)` | `refresh_exit_mask()` |
//! | `disable_level(X)` | the same, flag 0 | 10 | `set_level_enabled(X, false)` | `refresh_exit_mask()` |
//! | `phase(N)` | `PhaseAct` `0x630210` | 3 | `set_phase(N)` | — |
//! | `level(X)` | `ChangeLevelAct` `0x634050` | 8 | `change_level(X, None)` | `request_level(X)` |
//! | `movie(X[,L])` | `MovieAct` `0x630350` | 7 | `change_level(L, Some(here))` | `play_movie(X)` (+ `request_level(L)`) |
//! | `wingame` | `WinGameAct` `0x630BA0` | — | — | `end_game(true)` on the SECOND takt |
//! | `loosegame` | `LooseGameAct` `0x6332F0` | — | — | `end_game(false)` |
//!
//! # ⭐ `enable_level`/`disable_level` are TWO actions, and both are mandatory
//!
//! `sub_549CF0` edits the global list of forbidden levels AND immediately rewrites the bit mask of
//! the current map's active exit zones. The port splits them — the list is global, the mask belongs
//! to the level — so the second half is the [`ScriptWorld::refresh_exit_mask`](super::world::ScriptWorld::refresh_exit_mask) call right here. With
//! only the first half the airlock in `_monorail.act`
//! (`context(gigamarket) & monorail_turns = 2 : … & disable_level(police_dept) &
//! disable_level(suburbia)`) would not shut until the map was reloaded, and the recon says so in as
//! many words.
//!
//! # ⚠️ `level(X)` passes no check at all
//!
//! `recon-script-06` §Q2, verbatim: the ordinary way out of a level (`sub_569F30` → `sub_566740` →
//! the transition screen) has to clear three tests — not in combat, the whole party on one exit
//! zone, that zone permitted — and **`level(X)` clears none of them**: "ни боя, ни зон, ни списка
//! запретов, ни `levels.txt` — увозит куда сказано и откуда угодно". Nothing below tests anything.
//! `[ДАН]` The shipped campaign uses it exactly once, `_bartolomiu.act`: the Bartolomiu scene ends
//! with `addrec(bartolomiu_1q,…) & level(china_town)`.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use crate::logic::campaign;

/// The per-act state the two multi-takt campaign verbs need.
///
/// ≙ the two fields of the original's act objects that are neither "started" nor "done":
/// `WinGameAct+12` (the takt counter) and `MovieAct+34` ("not played yet"). It lives on
/// [`super::act::LeafAct`] because that is where the original keeps them — on the act object, not on
/// the campaign — and a second `wingame` in a second script would get its own counter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CampaignState {
    /// ≙ `WinGameAct+12`, `[ПСК]` `v = this[12]++`. 0 on the first `update`, 1 on the second.
    takt: i32,
    /// ≙ the inverse of `MovieAct+34` (which the ctor holds at 1 = "not played yet"): true from
    /// the frame the film has been raised.
    movie_started: bool,
    /// ≙ `MovieAct+33`, the act's own done flag: the original sets it on the REPEAT call
    /// (`if (!this[34]) { this[33] = 1; return; }`), the tail sets it the same way here.
    movie_done: bool,
}

/// Run whatever campaign effect this verb has, and answer whether the act may finish now.
///
/// Called from [`super::act::LeafAct::update`] for EVERY verb; a verb this module does not own
/// answers `true` and changes nothing, which is exactly what the stub did before.
///
/// The return value exists for one verb and one shape: `wingame` is a **two-takt act**, the only one
/// among the acts the recon took apart, and `movie(X, level)` needs a second takt for the same
/// reason its original does. `false` means "not done with this one yet".
pub fn perform(
    verb: ActVerbKind,
    args: &[Arg],
    state: &mut CampaignState,
    ctx: &mut ActCtx<'_>,
) -> bool {
    match verb {
        ActVerbKind::EnableLevel => set_level_enabled(args, true, ctx),
        ActVerbKind::DisableLevel => set_level_enabled(args, false, ctx),
        ActVerbKind::Phase => phase(args),
        ActVerbKind::Level => level(args, ctx),
        ActVerbKind::Movie => return movie(args, state, ctx),
        ActVerbKind::WinGame => return win_game(state, ctx),
        ActVerbKind::LooseGame => loose_game(ctx),
        _ => {}
    }
    true
}

/// `enable_level(X)` / `disable_level(X)` — `PoL::EnableLevelAct` `0x633D60`, spawner slot 10.
///
/// `[ПСК]` The act's whole body is `(*(spawner_vt + 40))(dword_70FD74, this + 8, this[20]); this[21]
/// = 1;` — one call into slot 10 with the name and the flag, then done. Slot 10 itself is the two
/// actions described in this module's doc.
fn set_level_enabled(args: &[Arg], on: bool, ctx: &mut ActCtx<'_>) {
    let Some(name) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    campaign::with(|campaign| campaign.set_level_enabled(name, on));
    eprintln!(
        "kdr campaign: {} {name}",
        if on {
            "level allowed"
        } else {
            "LEVEL FORBIDDEN"
        }
    );
    // The second half of `sub_549CF0`: the current map's exit-zone mask, recomputed at once.
    ctx.world().refresh_exit_mask();
}

/// `phase(N)` — `PoL::PhaseAct` `0x630210`, spawner slot 3 `sub_54BFD0`.
///
/// `[ПСК]` `(*(spawner_vt + 12))(dword_70FD74, *(int*)(this + 12)); this[9] = 1;` — the literal from
/// the script goes into slot 3, which STORES it (`dword_70FD68 = n`). ⚠️ Assignment, never an
/// increment. `[ДАН]` 16 calls in the shipped campaign, values 1..5.
fn phase(args: &[Arg]) {
    let Some(value) = args.first().and_then(Arg::as_int) else {
        return;
    };
    #[allow(clippy::cast_possible_truncation)]
    let value = value as i32;
    campaign::with(|campaign| campaign.set_phase(value));
    // ⭐ KDR-147 J1 ≙ событие 2 наблюдателя спавнера (хвост слота 3 `sub_54BFD0` —
    // `sub_50F660(&dword_70FD78, spawner, 2, 0)`): смена фазы перечитывает пул новостей
    // по новому фильтру (разведдок docs/audit/2026-09-19-journal-full-recon.md §2).
    crate::logic::pol::runtime::refresh_news_if_loaded();
    eprintln!("kdr campaign: phase = {value}");
}

/// `level(X)` — `PoL::ChangeLevelAct` `0x634050`, spawner slot 8 `sub_549ED0`.
///
/// `[ПСК]` the whole act:
///
/// ```text
/// (*(spawner_vt + 32))(dword_70FD74, this + 8);   // slot 8
/// this[21] = 1;                                    // done AT ONCE, in the same takt
/// ```
///
/// See this module's doc for why there is no check of any kind here.
fn level(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(destination) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    campaign::with(|campaign| campaign.change_level(destination, None));
    ctx.world().request_level(destination);
}

/// `movie(X)` / `movie(X, level)` — `PoL::MovieAct` `0x630350`.
///
/// `[ПСК]` the body, with the fields the recon named (`+8` the movie, `+20` the level after it,
/// `+34` "not played yet"):
///
/// ```text
/// if (!this[34]) { this[33] = 1; return; }     // a repeat call only marks it done
/// from = string(sub_522AE0());                 // the name of the CURRENT level
/// sub_46AF10( string(this+8).c_str() );        // ← the movie starts AND PLAYS TO THE END
/// this[34] = 0;
/// if (string(this+20).empty())  this[33] = 1;                  // a movie and nothing else
/// else (*(spawner_vt + 28))(spawner, this + 20, from);          // slot 7 = ChangeLevel(to, from)
/// ```
///
/// ⭐ **The movie's name is passed with no path and no extension** — `sub_46AF10` builds a
/// `std::vector<std::string>` of that one string and hands it to the playlist player `sub_46BCE0`.
/// That is the seam, and the port keeps it: [`ScriptWorld::play_movie`](super::world::ScriptWorld::play_movie) gets the bare name.
///
/// ⭐ **TD-V02: the act HOLDS THE QUEUE while the film plays.** `sub_46BCE0` runs its playback as a
/// nested loop INSIDE the start call — no `update` of this act (nor of anything behind it in the
/// queue) happens until the film is over or legally skipped, and the level change of the tail only
/// follows the film. The port has no nested loop: `play_movie` raises the player and the act asks
/// [`ScriptWorld::movie_playing`](super::world::ScriptWorld::movie_playing) —
///
/// * a player that answers `true` holds the act (and the queue behind it) frame by frame until the
///   film is over — the port's spelling of the nested loop, [`GameScene`](crate::level::scene::GameScene);
/// * a player that answers `false` — the SYNCHRONOUS player of the original, whose `play_movie`
///   only returns once the film has played — falls through to the tail IN THE SAME CALL, exactly
///   the shape of `sub_630350` above: `movie(X)` marks `+33` right there (start + one takt), and
///   `movie(X, level)` issues slot 7 and leaves `+33` to the repeat call (start + two takts).
///
/// The tail itself is one or two calls: `movie(X)` marks done as soon as the film is over;
/// `movie(X, level)` issues `change_level(L, Some(here))` + `request_level(L)` and marks done on
/// the next call (`slot 7` leaves `+33` alone; the repeat call sets it).
///
/// ⚠️ The MIDDLE of `sub_630350` is UNRESOLVED (`recon-script-06` §3 item 3): Hex-Rays shows a
/// `sub_54B1B0`/`sub_523B10` pair before the movie starts whose arguments it has plainly lost, and
/// nobody has read it with a disassembler. The tail — movie, then slot 7 — is unambiguous and is
/// what this reproduces.
///
/// `[ДАН]` All four shipped calls: `movie(episode2,lift)`, `movie(episode3,hall)`,
/// `movie(episode4,dock)` — the three episode changes — and `movie(add_final)` before `wingame`.
fn movie(args: &[Arg], state: &mut CampaignState, ctx: &mut ActCtx<'_>) -> bool {
    // The repeat call after the tail: only marks the act done (`this[33] = 1`).
    if state.movie_done {
        return true;
    }
    // Raise the film once; while the world's player keeps it on the screen — and that is
    // EVERY update of the real scene, not just the first — the act, and the whole queue
    // behind it, stand still.
    if !state.movie_started {
        let Some(name) = args.first().and_then(Arg::as_ident) else {
            return true;
        };
        state.movie_started = true;
        ctx.world().play_movie(name);
    }
    if ctx.world().movie_playing() {
        return false;
    }
    // The film is over (or the player was synchronous and it is over already): the tail.
    state.movie_done = true;
    let Some(destination) = args.get(1).and_then(Arg::as_ident) else {
        // `this[33] = 1` right in the start call: a movie and nothing else.
        return true;
    };
    // Slot 7 `sub_549EB0(to, from)`: unlike slot 8 the entry point is named outright, and what it
    // is named is `from = sub_522AE0()` — the level the film is being watched from.
    campaign::with(|campaign| {
        let from = campaign.current_level().to_owned();
        campaign.change_level(destination, Some(&from));
    });
    ctx.world().request_level(destination);
    false
}

/// `wingame` — `PoL::WinGameAct` `0x630BA0`. ⭐ **Two takts, the only such act taken apart.**
///
/// `[ПСК]`:
///
/// ```text
/// v = this[12]++;
/// if (v == 0)      { sub_54F5D0(); sub_550A10(); }            // takt 1 — does NOT mark done
/// else if (v == 1) { sub_47B240(sub_403D20(), off_6F28AC);    // takt 2 — the victory screen
///                    *(sub_5C3960() + 18) = 1;                //          "the game is over"
///                    this[9] = 1; }                            //          done
/// ```
///
/// The two-takt shape is reproduced literally because it is observable: the act holds the queue for
/// one extra frame, and everything behind it in the act queue waits.
///
/// ⚠️ What takt 1 actually does is NOT established — `sub_54F5D0` and `sub_550A10` are not
/// identified anywhere in the recon, and guessing would be prohibition 1. The port spends the takt
/// and touches nothing.
///
/// `off_6F28AC` is the victory screen (the same id `sub_475270` and `sub_478FD0` use); raising the
/// flag and going there is [`ScriptWorld::end_game`](super::world::ScriptWorld::end_game), whose picture is task C4's.
///
/// `[ДАН]` `__sys.act:792` — `context(final) & completed(eliminate(...)) : wait(3) &
/// movie(add_final) & wingame`.
fn win_game(state: &mut CampaignState, ctx: &mut ActCtx<'_>) -> bool {
    let takt = state.takt;
    state.takt += 1;
    match takt {
        0 => false,
        1 => {
            ctx.world().end_game(true);
            true
        }
        _ => true,
    }
}

/// `loosegame` — `PoL::LooseGameAct` `0x6332F0`. One takt.
///
/// `[ПСК]` it raises the same `*(sub_5C3960() + 18) = 1` flag, then finds the MAIN GAME screen
/// (`off_6F20F4`) and the widget inside it (`off_6F27E4`), hides that widget and raises a modal —
/// i.e. defeat does not leave for a screen of its own the way victory does. What is drawn is task
/// C4's; the flag is [`ScriptWorld::end_game`](super::world::ScriptWorld::end_game).
///
/// `[ДАН]` The shipped campaign never calls it: losing is the engine's business, not the script's.
fn loose_game(ctx: &mut ActCtx<'_>) {
    ctx.world().end_game(false);
}
