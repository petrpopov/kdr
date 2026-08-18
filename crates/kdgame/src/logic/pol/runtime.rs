//! Task A5: the seam between the campaign scripts and the running game.
//!
//! Everything under [`super`] was written, proved by tests and called by nothing. This module is
//! what makes the game call it — the loader, the per-thread singleton, the frame tick and the six
//! places a world fact reaches the condition graph. Plan: `docs/superpowers/plans/
//! 2026-08-16-script-engine-plan.md`, task A5. Spec: `docs/superpowers/specs/
//! 2026-08-16-script-engine.md`.
//!
//! # ⭐ The load happens BEFORE the game announces a level, and that is not a preference
//!
//! A signal is an impulse and a condition only notifies its trigger **on a change**
//! ([`super::cond`]'s `cond_set_internal`). The graph's own build pass settles every node quietly
//! (the same module's `cond_init_all`). So a condition that is already true when the graph is built
//! has no edge left to give, and its trigger never fires — not late, never.
//!
//! `strigger start_game = context(h_house,0) & hero(player) : …` is exactly that shape. If the game
//! could announce `h_house` before the scripts were parsed, the whole first scene of the campaign
//! would be dead, and **no automatic check would notice**: every unit test would still pass, the
//! registry would still hold 400-odd triggers, and the log would simply be quiet.
//!
//! Two things guarantee the order here, and they are deliberately belt and braces:
//!
//! * [`init`] is called from the port's `Shell` constructor
//!   ([`crate::shell::app::run`]), before any route is built — which is where the original does it
//!   (`sub_5C8420`, reached from `sub_4AE070`);
//! * [`with`] loads on first touch, so a caller that never went through `Shell` — every test, and
//!   `GameScene::load` — still gets a registry that was built before its own call ran.
//!
//! # The per-thread singleton
//!
//! ≙ the quest-server singleton `dword_711328` and the act-queue singleton `dword_7112C0`: one of
//! each per process, built once, never rebuilt per level. The port makes them per THREAD rather
//! than per process for two reasons, one forced and one welcome:
//!
//! * forced — an [`ActQueue`] holds `Box<dyn Act>`, and [`super::act::Act`] is not `Send`, so a
//!   `static Mutex<…>` would not compile without putting a thread-safety bound on an interface
//!   recovered from a single-threaded engine;
//! * welcome — the game runs its logic on one thread, so per-thread and per-process are the same
//!   thing at run time, while `cargo test` gives every test its own thread and therefore its own
//!   clean campaign, with no shared-state ordering between tests.
//!
//! # Where the acts' effects come from
//!
//! Task A4's verbs are stubs: they log their call and finish. That is enough for `spawnz` or `say`,
//! whose effects belong to later sessions — but not for `inc`. A scheduler that runs
//! `trigger inc_nturns = on_start_turn : inc(nturns);` without moving `nturns` cannot be told apart
//! from one that never ran at all, and "cannot be told apart" is precisely the defect this task
//! exists to close. So [`PolRuntime::tick`] reads the new [`ActEvent`]s back and applies the five
//! COUNTER verbs, and only those (`apply_counter_verb`). Every other verb stays a stub.
//!
//! This is a seam, not a design: sessions C and D hand the acts a world, and when they do, this
//! function goes away with them.

use super::act::{ActEvent, ActResolver};
use super::ast::{ActExpr, ActVerbKind, Arg};
use super::counter::CounterId;
use super::parse::parse;
use super::registry::{Registry, RegistryBuilder};
use super::sched::ActQueue;
use super::signal::SignalKind;
use crate::shell::Assets;
use std::cell::RefCell;

/// Logical directory the campaign's scripts live in. The original enumerates it with a real
/// `FindFirstFile` and `std::sort`s the result; [`Assets::list_directory`] is the port's listing and
/// is already sorted, and [`RegistryBuilder::build`] sorts again regardless.
pub const ACTS_DIRECTORY: &str = "Scripts/acts";

/// Extension of a campaign script.
pub const ACT_EXTENSION: &str = ".act";

/// What one load of `Scripts/acts/` produced — the numbers the boot log prints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadStats {
    /// How many `.act` files the directory listing offered.
    pub files_found: usize,
    /// How many of them were read and parsed. A file that cannot be READ is counted as found and
    /// not as parsed; a file that parses badly is still parsed, because the parser never fails —
    /// it drops the declaration it choked on and records it.
    pub files_parsed: usize,
    /// Declarations the parser had to drop, summed over every file.
    pub declarations_skipped: usize,
    pub triggers: usize,
    pub counters: usize,
    pub conditions: usize,
    pub quests: usize,
    /// References that resolved to nothing. Not fatal — see [`Registry::unresolved`].
    pub unresolved: usize,
    /// Names declared twice. Shipped data does this once, on purpose.
    pub duplicates: usize,
}

/// The campaign, loaded, plus the queue that runs what it fires.
///
/// ≙ the pair of singletons `dword_711328` (the quest server, which owns every persistent `PoL::`
/// object) and `dword_7112C0` (the act queue). They are one object here because nothing in the port
/// needs one without the other and because the pump between them — "a trigger fired, queue its
/// act" — has to happen in one place or not at all.
#[derive(Debug)]
pub struct PolRuntime {
    registry: Registry,
    queue: ActQueue,
    stats: LoadStats,
    /// How many [`ActEvent`]s of the queue's log have already had their effects applied.
    applied: usize,
    /// Every trigger that has fired since load, in order, by name — the acceptance trace, and what
    /// a test asserts on instead of scraping stderr.
    fired: Vec<String>,
    /// The level [`Self::enter_level`] last announced, so [`Self::leave_level`] does not have to be
    /// told and cannot disagree.
    level: Option<String>,
}

impl PolRuntime {
    /// Parse every `Scripts/acts/*.act` and build the registry. ≙ the script load in the `Shell`
    /// constructor `sub_5C8420`.
    #[must_use]
    pub fn load(assets: &Assets) -> PolRuntime {
        let listing = assets.list_directory(ACTS_DIRECTORY);
        let mut sources = Vec::new();
        let mut files_found = 0;
        for logical in listing {
            if !logical.ends_with(ACT_EXTENSION) {
                continue;
            }
            files_found += 1;
            let path = assets.asset(&logical);
            match std::fs::read(&path) {
                Ok(bytes) => sources.push((file_name(&logical), bytes)),
                Err(error) => eprintln!("kdr pol: {logical} could not be read ({error})"),
            }
        }
        let mut runtime = PolRuntime::from_sources(sources);
        runtime.stats.files_found = files_found;
        runtime
    }

    /// The same over sources already in memory — what a test builds a campaign out of.
    ///
    /// `name` is the file name the registry sorts and reports by; `bytes` is the file verbatim,
    /// CP1251 and all ([`parse`] owns the decoding).
    #[must_use]
    pub fn from_sources(sources: Vec<(String, Vec<u8>)>) -> PolRuntime {
        let mut builder = RegistryBuilder::new();
        let mut files_parsed = 0;
        let mut declarations_skipped = 0;
        for (name, bytes) in sources {
            let script = parse(&bytes);
            declarations_skipped += script.skipped.len();
            files_parsed += 1;
            builder.add_file(name, script);
        }
        let registry = builder.build();
        let stats = LoadStats {
            files_found: files_parsed,
            files_parsed,
            declarations_skipped,
            triggers: registry.trigger_count(),
            counters: registry.counter_count(),
            conditions: registry.condition_count(),
            quests: registry.quest_count(),
            unresolved: registry.unresolved().len(),
            duplicates: registry.duplicates().len(),
        };
        PolRuntime {
            registry,
            queue: ActQueue::new(),
            stats,
            applied: 0,
            fired: Vec::new(),
            level: None,
        }
    }

    /// The numbers of the load.
    #[must_use]
    pub fn stats(&self) -> &LoadStats {
        &self.stats
    }

    /// The registry, for a caller that wants to read a counter or a trigger's state.
    #[must_use]
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The scheduler, for a caller that wants to read the act log back.
    #[must_use]
    pub fn queue(&self) -> &ActQueue {
        &self.queue
    }

    /// Every trigger that has fired since load, oldest first.
    #[must_use]
    pub fn fired(&self) -> &[String] {
        &self.fired
    }

    /// One counter by name, or `None` when the campaign declares no such counter.
    #[must_use]
    pub fn counter(&self, name: &str) -> Option<i32> {
        self.registry
            .counter_by_name(name)
            .map(|id| self.registry.counter_value(id))
    }

    /// The level currently announced to `context(...)`.
    #[must_use]
    pub fn level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    /// One line of the boot log — parsed files and what came out of them.
    pub fn log_load(&self) {
        let stats = &self.stats;
        eprintln!(
            "kdr pol: {} of {} script(s) parsed -- {} trigger(s), {} counter(s), {} quest(s), \
             {} condition node(s); {} unresolved name(s), {} duplicate name(s), \
             {} dropped declaration(s)",
            stats.files_parsed,
            stats.files_found,
            stats.triggers,
            stats.counters,
            stats.quests,
            stats.conditions,
            stats.unresolved,
            stats.duplicates,
            stats.declarations_skipped,
        );
    }

    // -- world facts --------------------------------------------------------

    /// A level was entered: announce it to `context(...)` and the squad to `hero(...)`.
    ///
    /// ⚠️ **Order inside this call is load-bearing.** The heroes go in FIRST and the context LAST,
    /// so that `context(h_house,0) & hero(player)` gets its rising edge from the context — the fact
    /// that actually changed. Announcing the context first and the squad second would work just as
    /// well for this particular `&`, but not for a script that only names a context: that node
    /// would go true, notify, and the `hero` side would still be false. Putting the level last
    /// means the level change is always the edge, which is what "entering a level" means.
    pub fn enter_level(&mut self, level: &str, phase: i32, heroes: &[String]) {
        for hero in heroes {
            self.registry.set_hero(hero, true);
        }
        self.registry.set_context(level, phase);
        self.level = Some(level.to_ascii_lowercase());
        self.pump();
    }

    /// The squad is leaving `level` for `destination`. ≙ `ONLEAVELEVEL_SIGNAL`, the bus's `kind=11`.
    ///
    /// The second argument is the DESTINATION: `a_system.act:137` writes
    /// `on_leave_level(pd_5floor,plaza) | on_leave_level(pd_5floor,…)`, which only reads as
    /// "leaving pd_5floor towards plaza". A one-argument node ignores it
    /// ([`super::signal::SignalSpec::matches`]).
    pub fn leave_level(&mut self, level: &str, destination: Option<&str>) {
        self.registry
            .signal_about(SignalKind::LeaveLevel, level, destination);
        self.pump();
    }

    /// A new turn began. ≙ `ONSTURN_SIGNAL`, the bus's `kind=6`, emitter `sub_5D0400`.
    ///
    /// The turn is the PLAYER's, and that is the image's own filter rather than a reading of the
    /// campaign. The script layer's observer on the game message bus (`sub_556210`, branch of
    /// message `2`, payload `{side code, phase}`) opens with `[ДИЗ]` `0x5563ca cmp dword ptr
    /// [eax], 4` / `0x5563cd jne skip`: only side `4` — the player — reaches the script layer at
    /// all, and the enemy (`2`) and neutral (`8`) turns are dropped before any signal exists.
    /// Phase `0` then goes to `sub_5C25D0` → kind 6 (`[ДИЗ]` `0x5563da`), phase `1` to
    /// `sub_5C2150` → kind 5 ([`Self::end_turn`]). Recon: `docs/audit/
    /// recon-script-08-death-and-turn-signals.md` §2.5.
    ///
    /// Out of combat the signal still arrives, and that too is disassembled rather than inferred:
    /// the turn ring `sub_557150` sends `{4,1}` and then, at `[ДИЗ]` `0x557224 je 0x557386`,
    /// jumps straight to the "turn began" send for the SAME side instead of rotating the ring, so
    /// the pair `{4,1}`/`{4,0}` goes out on a peaceful map exactly as it does in a firefight.
    /// The shipped campaign agrees: `strigger job_join_call = context(china_town,0) & nturns = 1`
    /// and `trigger crazy_mary_remind = context(club_out) & on_start_turn : inc(...)` both count
    /// turns on maps with nothing hostile on them.
    ///
    /// The signal carries no key — the original subscribes through `sub_5CEE80` (no key) and
    /// broadcasts through `sub_5CFB20(bus, 6)` (empty key), so an empty string here is exact.
    pub fn start_turn(&mut self) {
        self.registry.signal(SignalKind::StartTurn, "");
        self.pump();
    }

    /// The player's turn ended. ≙ `ONETURN_SIGNAL`, the bus's `kind=5`, emitter `sub_5CFBE0`.
    ///
    /// The mirror of [`Self::start_turn`] and gated by the same instruction: `[ДИЗ]` `0x5563ca
    /// cmp dword ptr [eax], 4` admits only the player's side, and `[ДИЗ]` `0x5563e1 cmp eax, 1` /
    /// `0x5563ea call 0x5c2150` turns phase `1` into `sub_5CFB20(bus, 5)` — keyless, like kind 6.
    ///
    /// ⚠️ **No shipped `.act` listens to it**: `on_end_turn` occurs 0 times across all 53 files,
    /// including the 35 commented-out Power of Law leftovers. It is wired anyway because the
    /// engine really does send it — token 123 `ONETURN_SIGNAL`, rule `sub_5E6EA0`, factory
    /// `sub_620A20` — and a runtime that parses the keyword but never raises it would fail the
    /// first mod silently. Recon: same report, §2.7.
    pub fn end_turn(&mut self) {
        self.registry.signal(SignalKind::EndTurn, "");
        self.pump();
    }

    /// A body died. ≙ `ONDEAD_SIGNAL` always, `ONKILL_SIGNAL` only when the player's side did it.
    ///
    /// Both signals live in one emitter, `sub_5D0020`, and the branch between them is `[ДИЗ]`:
    ///
    /// ```text
    /// 0x5d0172  killer sys_id -> basic_string::empty      ; no killer      -> only on_dead
    /// 0x5d0191  entity lookup 0x516550 / 0x515c40, je     ; killer is gone -> only on_dead
    /// 0x5d0197  call 0x516670                             ; *(byte*)(entity+8) = SIDE CODE
    /// 0x5d019c  cmp eax, 4                                ; 4 = the player's side
    /// 0x5d019f  jne …                                     ; anybody else   -> only on_dead
    /// 0x5d01b1  call 0x5cfa60                             ; kind 0 = on_kill(VICTIM)
    /// 0x5d01bb  call 0x5cfa60                             ; kind 1 = on_dead(VICTIM), always
    /// ```
    ///
    /// So `killed_by_player_side` is that three-part predicate, computed by the caller that knows
    /// the killer ([`crate::level::scene::GameScene`]'s death path), and the order here — `Kill`
    /// first, `Dead` second — is the order of those two `call 0x5cfa60` sites.
    ///
    /// ⚠️ **The key of BOTH emissions is the VICTIM's `sys_id`** (`edi = record+0x20` at both
    /// `0x5d01a1` and `0x5d01b7`); the killer never reaches the key, and the `.act` language has
    /// no way to name him.
    ///
    /// The shipped campaign confirms it on a single name: `strigger add_moru_fail = on_dead(lor) :
    /// qsend(add_moru,quest_task_failed)` fails the quest whoever shot `lor`, while `strigger
    /// kill_lor = on_kill(lor) : alignment(bar_guard,player,enemy)` only turns the bar guards
    /// hostile when the squad did. Raising both — this port's behaviour until 2026-08-18 — hung
    /// other people's kills on the player. Recon: `docs/audit/
    /// recon-script-08-death-and-turn-signals.md` §1, §2.2, §2.4.
    pub fn body_died(&mut self, sys_name: &str, killed_by_player_side: bool) {
        self.registry.set_alive(sys_name, false);
        if killed_by_player_side {
            self.registry.signal(SignalKind::Kill, sys_name);
        }
        self.registry.signal(SignalKind::Dead, sys_name);
        self.pump();
    }

    /// An object was used. ≙ `ONUSE_SIGNAL`, the bus's `kind=2`.
    ///
    /// `what` is the object's own name as the level document spells it; `who` is the `sys_name` of
    /// the body that used it, which is what the signal's second argument is read as
    /// ([`super::signal::SignalSpec::who`]).
    pub fn object_used(&mut self, what: &str, who: Option<&str>) {
        self.registry.signal_about(SignalKind::Use, what, who);
        self.pump();
    }

    // -- the frame ----------------------------------------------------------

    /// One logic frame. `dt` is seconds since the previous one.
    ///
    /// Four steps, in an order that matters: queue whatever fired since the last frame, run one
    /// frame of the head act, apply the counter writes that frame produced — which can fire further
    /// triggers, inside this call — and queue those too.
    pub fn tick(&mut self, dt: f32) {
        self.pump();
        self.queue.tick(dt);
        self.apply_new_effects();
        self.pump();
    }

    /// Drain [`Registry::take_fired`] into the scheduler, resolving `REF_ACT` names as it goes.
    ///
    /// A trigger whose act is missing is still recorded as fired: the trigger DID go off, and
    /// hiding that would make an empty `.act` right-hand side look like a wiring failure.
    fn pump(&mut self) {
        loop {
            let fired = self.registry.take_fired();
            if fired.is_empty() {
                return;
            }
            for entry in fired {
                let name = entry.name.clone();
                match entry.act {
                    Some(id) => {
                        let body = self.registry.act(id).body.clone();
                        let resolver = RegistryActs(&self.registry);
                        self.queue.push_expr(&body, &resolver);
                        eprintln!("kdr pol: trigger {name} fired -> act queued");
                    }
                    None => eprintln!("kdr pol: trigger {name} fired -> no act"),
                }
                self.fired.push(name);
            }
        }
    }

    /// Apply the effects of every act event logged since the last pass. See this module's own doc
    /// for why a stub's log is where the effects come from, and for how long.
    fn apply_new_effects(&mut self) {
        let events: Vec<ActEvent> = self.queue.log().events()[self.applied..].to_vec();
        self.applied += events.len();
        for event in events {
            eprintln!("kdr pol: act {}", event.text);
            apply_counter_verb(&mut self.registry, event.verb, &event.args);
        }
    }
}

/// The five verbs that write a counter — the whole of what task A5 takes out of stub state.
///
/// ⚠️ `enable_counter`/`disable_counter` are deliberately NOT here: they move a counter's GATE, the
/// gate is a condition, and which condition `enable_counter(x)` names was never established (the
/// gates the port builds come from `counter x = <cond> : inc` clauses, not from a name). Session C
/// owns that; guessing it here would put a live node under a reader that does not exist.
fn apply_counter_verb(registry: &mut Registry, verb: ActVerbKind, args: &[Arg]) {
    let Some(target) = counter_argument(registry, args) else {
        return;
    };
    #[allow(clippy::cast_possible_truncation)]
    let delta = || args.get(1).and_then(Arg::as_number).unwrap_or(0.0) as i32;
    match verb {
        ActVerbKind::Inc => registry.counter_inc(target),
        ActVerbKind::Dec => registry.counter_dec(target),
        ActVerbKind::Add => registry.counter_add(target, delta()),
        ActVerbKind::Reset => registry.counter_reset(target),
        ActVerbKind::Pulse => registry.counter_pulse(target, delta()),
        _ => {}
    }
}

/// The counter an `inc`/`dec`/`add`/`reset`/`pulse` names, or `None` when it names nothing the
/// campaign declared — which [`Registry::unresolved`] has already recorded at load.
fn counter_argument(registry: &Registry, args: &[Arg]) -> Option<CounterId> {
    registry.counter_by_name(args.first()?.as_ident()?)
}

/// [`ActResolver`] over the registry's name table — how `REF_ACT` finds `first_scene_act`.
struct RegistryActs<'a>(&'a Registry);

impl ActResolver for RegistryActs<'_> {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.0.act_by_name(name).map(|id| &self.0.act(id).body)
    }
}

/// The bare file name of a logical path, which is what the registry sorts and reports by.
fn file_name(logical: &str) -> String {
    logical
        .rsplit('/')
        .next()
        .unwrap_or(logical)
        .to_ascii_lowercase()
}

// ---------------------------------------------------------------------------
// the singleton
// ---------------------------------------------------------------------------

thread_local! {
    /// ≙ `dword_711328` + `dword_7112C0`. See this module's doc for why per-thread.
    static RUNTIME: RefCell<Option<PolRuntime>> = const { RefCell::new(None) };
}

/// Load the campaign now. ≙ the script load in the `Shell` constructor.
///
/// ⭐ Called from [`crate::shell::app::run`] before any route is built, i.e. before the game can
/// possibly announce a level. Loading a SECOND time would throw away every counter and every
/// `strigger` mark, so this is a one-shot: a runtime that already exists is left alone.
pub fn init(assets: &Assets) {
    RUNTIME.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_some() {
            return;
        }
        let runtime = PolRuntime::load(assets);
        runtime.log_load();
        *slot = Some(runtime);
    });
}

/// Do something with the campaign, loading it first if nobody has yet.
///
/// The lazy branch is the second half of the ordering guarantee this module's doc describes: a
/// caller that never went through `Shell` — every test, and `GameScene::load` — still gets a
/// registry that finished building before its own closure ran.
///
/// # Panics
/// If called re-entrantly (a closure that calls `with` again). Nothing does; the closures at the
/// call sites are one statement each.
pub fn with<R>(assets: &Assets, body: impl FnOnce(&mut PolRuntime) -> R) -> R {
    RUNTIME.with(|cell| {
        let mut slot = cell.borrow_mut();
        let runtime = slot.get_or_insert_with(|| {
            let runtime = PolRuntime::load(assets);
            runtime.log_load();
            runtime
        });
        body(runtime)
    })
}

/// Read something out of the campaign without being able to change it. `None` before it is loaded —
/// this one never loads, so a reader cannot accidentally be the thing that decides the load order.
pub fn peek<R>(body: impl FnOnce(&PolRuntime) -> R) -> Option<R> {
    RUNTIME.with(|cell| cell.borrow().as_ref().map(body))
}

/// Put `runtime` in place of whatever campaign is loaded.
///
/// The seam an integration test needs to watch a REAL game event reach a script: the shipped
/// campaign subscribes to `on_kill`/`on_dead` by NAME, and to `on_end_turn` not at all (0
/// occurrences across all 53 `.act` files), so a test that ends a turn or kills a body on a real
/// map has to bring its own subscriber for the signal to be visible at all.
///
/// The game never calls this — [`init`] is a one-shot and [`with`] loads lazily.
pub fn install(runtime: PolRuntime) {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = Some(runtime);
    });
}

/// Throw the campaign away, so the next [`with`] loads a fresh one.
///
/// For tests that need to measure the load itself. The game never calls it: a campaign is loaded
/// once per run, and "new game" does not re-read the scripts in the original either.
pub fn reset() {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = None;
    });
}
