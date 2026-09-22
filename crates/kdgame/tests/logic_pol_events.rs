//! The script graph, driven the way the game drives it: by EVENTS.
//!
//! ⚠️ Every test here goes through a public entry point the game will use — `signal(...)`,
//! `set_context(...)`, `counter_inc(...)` — and never through an internal helper. The project has
//! twice had a full green run miss a change because the tests covered the formula and not the path
//! to it (round 7, and the click tests that missed that no button worked at all).
//!
//! What is being defended here, in one line each:
//!
//! * a signal is an IMPULSE — it goes up and back down inside one call, so two signals joined by
//!   `&` can never be true at the same moment;
//! * there is no per-frame poll — a signal that arrives BETWEEN two frames still fires its trigger,
//!   and a frame that polls afterwards sees nothing;
//! * `strigger` fires once, `trigger` fires on every rising edge;
//! * a counter crossing a comparison's threshold wakes the trigger by itself;
//! * a name may be used before it is declared, in another file.

mod shipped_corpus;

use kdgame::logic::pol::ast::DeclKind;
use kdgame::logic::pol::cond::CondKind;
use kdgame::logic::pol::parse;
use kdgame::logic::pol::parse_str;
use kdgame::logic::pol::registry::{RefKind, Registry, RegistryBuilder};
use kdgame::logic::pol::signal::SignalKind;
use shipped_corpus::{game_dir, shipped_files};
use std::path::PathBuf;

/// Build a registry out of `(file name, source)` pairs. The builder sorts by file name, exactly as
/// the engine's `std::sort` over the directory listing does, so the pairs may be given in any order.
fn registry(files: &[(&str, &str)]) -> Registry {
    let mut builder = RegistryBuilder::new();
    for (name, source) in files {
        builder.add_file(*name, parse_str(source));
    }
    builder.build()
}

fn one(source: &str) -> Registry {
    registry(&[("test.act", source)])
}

/// The names of the triggers that have fired since the last call, in fire order.
fn fired(registry: &mut Registry) -> Vec<String> {
    registry
        .take_fired()
        .into_iter()
        .map(|act| act.name)
        .collect()
}

/// What a port built around polling would do once a frame: re-derive the trigger's condition.
///
/// It is here to be shown INEFFECTIVE — every test that calls it asserts that nothing comes out.
fn poll(registry: &mut Registry, trigger: &str) {
    let id = registry.trigger_by_name(trigger).expect("trigger declared");
    let root = registry.trigger(id).condition.expect("condition built");
    registry.cond_recompute(root);
}

// ---------------------------------------------------------------------------
// 1. two signals joined by `&` never coincide
// ---------------------------------------------------------------------------

/// ⭐ The single most load-bearing fact of the milestone, and it looks like a bug until it is read:
/// `on_kill(a) & on_kill(b)` can NEVER fire. Each signal is raised and dropped inside its own
/// emission (`0x62E2A0`), so the two are never true at the same moment — in either order, at any
/// distance apart, however many times.
///
/// The shipped campaign is written around it: signals are joined to each other only by `|`, and the
/// grammar has no `AND_SIGNAL` token at all.
#[test]
fn two_signals_joined_by_and_never_fire_together() {
    let mut registry = one("trigger both = on_kill(alpha) & on_kill(beta) : wait(1);
         trigger either = on_kill(alpha) | on_kill(beta) : wait(1);");

    for _ in 0..3 {
        registry.signal(SignalKind::Kill, "alpha");
        registry.signal(SignalKind::Kill, "beta");
        registry.signal(SignalKind::Kill, "beta");
        registry.signal(SignalKind::Kill, "alpha");
    }

    let names = fired(&mut registry);
    assert!(
        !names.iter().any(|name| name == "both"),
        "`&` of two signals fired {names:?}; the port has latched signals instead of pulsing them"
    );
    assert_eq!(
        names.iter().filter(|name| *name == "either").count(),
        12,
        "every emission must reach the `|` trigger, or the test is measuring nothing"
    );
}

/// The same fact from the other side: after an emission the signal leaf is back at false, so a
/// second signal arriving later finds nothing waiting for it.
#[test]
fn a_signal_leaf_is_false_again_the_moment_its_emission_returns() {
    let mut registry = one("trigger t = on_talk(bob) : wait(1);");

    registry.signal(SignalKind::Talk, "bob");
    assert_eq!(fired(&mut registry), ["t"]);

    let id = registry.trigger_by_name("t").expect("trigger declared");
    let leaf = registry.trigger(id).condition.expect("condition built");
    assert!(
        matches!(registry.condition(leaf).kind, CondKind::Signal(_)),
        "the trigger's condition should BE the signal leaf here"
    );
    assert!(
        !registry.cond_state(leaf) && !registry.cond_internal(leaf),
        "a signal that stayed true is a latch, not an impulse"
    );
}

// ---------------------------------------------------------------------------
// 2. the context has to be true BEFORE the signal
// ---------------------------------------------------------------------------

/// `(context(a) | context(b)) & (on_kill(x) | on_kill(y))` — the shape 21 shipped triggers use.
/// The level condition holds a state, the signal does not, so the trigger fires only when the level
/// was already right at the instant of the kill.
#[test]
fn a_signal_fires_only_while_its_context_already_holds() {
    let mut registry = one("trigger police_dept_kill_trigger =
             (context(police_dept,2) | context(police_dept,3))
           & (on_kill(specops) | on_kill(stormtrooper)) : wait(1);");

    // Wrong level: the kill is lost, and nothing about it is remembered.
    registry.signal(SignalKind::Kill, "specops");
    assert!(fired(&mut registry).is_empty());

    // Right level, wrong phase: still lost.
    registry.set_context("police_dept", 0);
    registry.signal(SignalKind::Kill, "specops");
    assert!(fired(&mut registry).is_empty());

    // Right level and phase: the kill goes through.
    registry.set_context("police_dept", 2);
    registry.signal(SignalKind::Kill, "specops");
    assert_eq!(fired(&mut registry), ["police_dept_kill_trigger"]);

    // The other half of each `|` works too.
    registry.set_context("police_dept", 3);
    registry.signal(SignalKind::Kill, "stormtrooper");
    assert_eq!(fired(&mut registry), ["police_dept_kill_trigger"]);

    // Arriving at the right level AFTER the kill changes nothing: there is nothing left to satisfy.
    registry.set_context("bar", 0);
    registry.signal(SignalKind::Kill, "specops");
    registry.set_context("police_dept", 2);
    assert!(fired(&mut registry).is_empty());
}

/// Level conditions on both sides, in contrast, meet whenever the last of them becomes true — in
/// either order. This is `strigger start_game = context(h_house,0) & hero(player)` from `__sys.act`,
/// and it is what makes the impulse asymmetry above a property of the LEAF and not of the `&`.
#[test]
fn two_level_conditions_meet_in_either_order() {
    let source = "strigger start_game = context(h_house,0) & hero(player) : wait(1);";

    let mut context_last = one(source);
    context_last.set_hero("player", true);
    assert!(fired(&mut context_last).is_empty());
    context_last.set_context("h_house", 0);
    assert_eq!(fired(&mut context_last), ["start_game"]);

    let mut hero_last = one(source);
    hero_last.set_context("h_house", 0);
    assert!(fired(&mut hero_last).is_empty());
    hero_last.set_hero("player", true);
    assert_eq!(fired(&mut hero_last), ["start_game"]);
}

// ---------------------------------------------------------------------------
// 3. `strigger` once, `trigger` every time
// ---------------------------------------------------------------------------

/// Token 95 passes 1 to the constructor and token 94 passes 0 (`sub_5F6730`); the flag decides
/// whether the "has fired" mark blocks the next rising edge.
#[test]
fn strigger_fires_once_and_trigger_fires_every_time() {
    let mut registry = one("trigger every = on_talk(bartolomiu) : wait(1);
         strigger once = on_talk(bartolomiu) : wait(1);");

    for _ in 0..4 {
        registry.signal(SignalKind::Talk, "bartolomiu");
    }

    let names = fired(&mut registry);
    assert_eq!(names.iter().filter(|name| *name == "every").count(), 4);
    assert_eq!(names.iter().filter(|name| *name == "once").count(), 1);

    let once = registry.trigger_by_name("once").expect("declared");
    let every = registry.trigger_by_name("every").expect("declared");
    assert!(registry.trigger(once).single_shot);
    assert!(!registry.trigger(every).single_shot);
    assert!(registry.trigger(once).fired && registry.trigger(every).fired);
}

/// A `trigger` fires on the EDGE, not while the condition holds: entering the same level twice
/// gives two fires, and staying there gives none.
#[test]
fn a_trigger_fires_on_the_rising_edge_only() {
    let mut registry = one("trigger arrive = context(china_town) : wait(1);");

    registry.set_context("china_town", 0);
    assert_eq!(fired(&mut registry), ["arrive"]);

    registry.set_context("china_town", 1);
    assert!(
        fired(&mut registry).is_empty(),
        "the condition never became false, so there was no new edge"
    );

    registry.set_context("bar", 0);
    registry.set_context("china_town", 0);
    assert_eq!(fired(&mut registry), ["arrive"]);
}

// ---------------------------------------------------------------------------
// 4. a counter crossing a threshold wakes the trigger by itself
// ---------------------------------------------------------------------------

/// `inc(nturns)` walks up through the comparison to the trigger inside the call that wrote the
/// counter. No frame is involved, and none is available: `Counter` has no Update slot either.
#[test]
fn a_counter_crossing_a_threshold_wakes_the_trigger_with_no_poll() {
    let mut registry = one("counter nturns;
         trigger long_enough = nturns >= 3 : wait(1);");
    let nturns = registry.counter_by_name("nturns").expect("declared");

    registry.counter_inc(nturns);
    registry.counter_inc(nturns);
    assert!(fired(&mut registry).is_empty(), "2 is below the threshold");

    registry.counter_inc(nturns);
    assert_eq!(fired(&mut registry), ["long_enough"]);
    assert_eq!(registry.counter_value(nturns), 3);

    // Above the threshold the comparison does not move, so nothing fires again.
    registry.counter_inc(nturns);
    assert!(fired(&mut registry).is_empty());

    // `reset` has to notify, or every comparison on this counter would stay stuck at its stale
    // result. `trigger clear_nturns_a = on_leave_level(h_house) ... : reset(nturns).` exists for it.
    registry.counter_reset(nturns);
    assert_eq!(registry.counter_value(nturns), 0);
    for _ in 0..3 {
        registry.counter_inc(nturns);
    }
    assert_eq!(
        fired(&mut registry),
        ["long_enough"],
        "after a reset the threshold is a fresh edge"
    );
}

/// The six operators, signed, through the language rather than through the comparison function:
/// `=` in a condition is equality (token `EQUAL_COND` → opcode `sete`), and negative literals are
/// compared as signed values.
#[test]
fn the_six_comparison_operators_are_signed() {
    let mut registry = one("counter c;
         trigger gt = c > 1 : wait(1);
         trigger lt = c < 0 : wait(1);
         trigger ge = c >= 2 : wait(1);
         trigger le = c <= -2 : wait(1);
         trigger eq = c = 2 : wait(1);
         trigger ne = c != 0 : wait(1);");
    let counter = registry.counter_by_name("c").expect("declared");

    registry.counter_set(counter, 2);
    let mut names = fired(&mut registry);
    names.sort();
    assert_eq!(names, ["eq", "ge", "gt", "ne"]);

    registry.counter_set(counter, -2);
    let mut names = fired(&mut registry);
    names.sort();
    assert_eq!(
        names,
        ["le", "lt"],
        "an unsigned comparison would make -2 the biggest number there is"
    );
}

/// `pulse(X, N)` is the only way the language has to give a COUNTER the impulse shape a signal has
/// natively: the value goes up, the graph is notified, and it comes straight back down.
/// Zero shipped occurrences — this is here so the runtime is complete, not because anything uses it.
#[test]
fn a_counter_pulse_is_two_waves_and_leaves_the_value_alone() {
    let mut registry = one("counter c;
         trigger up = c > 0 : wait(1);");
    let counter = registry.counter_by_name("c").expect("declared");

    registry.counter_pulse(counter, 5);

    assert_eq!(fired(&mut registry), ["up"]);
    assert_eq!(registry.counter_value(counter), 0);
}

// ---------------------------------------------------------------------------
// 5. a name may be used before it is declared, in another file
// ---------------------------------------------------------------------------

/// The registry is one namespace for the whole campaign, and resolution is a phase of its own that
/// runs after every file has been parsed. `a_first.act` here refers to a counter and to an act that
/// only `b_second.act` declares — and `b_second.act` is parsed second, because the builder sorts by
/// file name exactly as the engine's `std::sort` does.
#[test]
fn a_forward_reference_into_a_later_file_resolves() {
    let mut registry = registry(&[
        (
            "a_first.act",
            "trigger needs_later = nturns > 0 : late_act;",
        ),
        (
            "b_second.act",
            "counter nturns;
             late_act = say(bartolomiu, hello);",
        ),
    ]);

    assert_eq!(registry.files(), ["a_first.act", "b_second.act"]);
    assert!(
        registry.unresolved().is_empty(),
        "forward references were left unresolved: {:?}",
        registry.unresolved()
    );

    let late = registry.act_by_name("late_act").expect("act declared");
    let nturns = registry
        .counter_by_name("nturns")
        .expect("counter declared");

    registry.counter_inc(nturns);

    let fired = registry.take_fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].name, "needs_later");
    assert_eq!(
        fired[0].act.and_then(|id| registry.act(id).name.clone()),
        None,
        "a trigger's act is its own inline body"
    );
    assert_eq!(
        registry.act(late).name.as_deref(),
        Some("late_act"),
        "and the act it calls resolves by name at run time"
    );
}

/// A name that resolves to nothing must not take the campaign down with it: it is recorded and made
/// permanently false, the same way the parser records a declaration it had to drop.
#[test]
fn a_broken_reference_is_recorded_and_never_fires() {
    let mut registry = one("trigger typo = nturnss > 0 : missing_act;
         trigger sane = on_talk(bob) : wait(1);");

    let kinds: Vec<RefKind> = registry.unresolved().iter().map(|item| item.kind).collect();
    assert_eq!(kinds, [RefKind::Counter, RefKind::Act]);
    assert_eq!(registry.unresolved()[0].name, "nturnss");
    assert_eq!(registry.unresolved()[0].owner, "typo");

    registry.signal(SignalKind::Talk, "bob");
    assert_eq!(
        fired(&mut registry),
        ["sane"],
        "the rest of the file has to keep working"
    );
}

// ---------------------------------------------------------------------------
// 6. no poll, proved from the frame's side
// ---------------------------------------------------------------------------

/// ⭐ The anti-poll test. The signal arrives BETWEEN two frames: it fires the trigger by itself, and
/// the frame that follows sees a condition that is already false again.
///
/// A port that fired triggers by re-deriving conditions once a frame would produce the exact
/// opposite of every assertion here — nothing at emission time, nothing at poll time.
#[test]
fn a_signal_between_two_frames_still_wakes_the_trigger() {
    let mut registry = one("trigger door = context(h_house) & on_use(door_9) : wait(1);
         counter c;
         trigger counted = c > 0 : wait(1);");
    registry.set_context("h_house", 0);
    let counter = registry.counter_by_name("c").expect("declared");

    // frame N — a polling port would look here, and there is nothing to see.
    poll(&mut registry, "door");
    poll(&mut registry, "counted");
    assert!(fired(&mut registry).is_empty());

    // between frames: the game reports a door being used, and a counter being written.
    registry.signal(SignalKind::Use, "door_9");
    registry.counter_inc(counter);
    let mut names = fired(&mut registry);
    names.sort();
    assert_eq!(
        names,
        ["counted", "door"],
        "both fired inside the emitting call, with no frame in between"
    );

    // frame N+1 — the impulse is over; polling finds nothing and must not fire anything twice.
    poll(&mut registry, "door");
    poll(&mut registry, "counted");
    assert!(fired(&mut registry).is_empty());
}

/// `on_start_turn` takes no argument, so every emission reaches it. Same for the empty-string form
/// of `on_leave_level`, which the original's handler treats as "any level".
#[test]
fn an_argument_less_signal_matches_every_emission() {
    let mut registry = one("counter nturns;
         trigger inc_nturns = on_start_turn : inc(nturns);
         trigger leaving = on_leave_level(china_town) : wait(1);");

    for _ in 0..3 {
        registry.signal(SignalKind::StartTurn, "");
    }
    assert_eq!(
        fired(&mut registry)
            .iter()
            .filter(|n| *n == "inc_nturns")
            .count(),
        3
    );

    registry.signal(SignalKind::LeaveLevel, "h_house");
    assert!(fired(&mut registry).is_empty());
    registry.signal(SignalKind::LeaveLevel, "china_town");
    assert_eq!(fired(&mut registry), ["leaving"]);
}

/// `alive`/`dead` mirror the world; nobody is dead until the game says so.
///
/// ⭐ And a consequence worth stating out loud, because it decides the order of A5's wiring:
/// **a condition that is ALREADY true when the graph is built never fires its trigger.** The
/// original computes the whole tree once, silently (`Init` passes 0 for "notify"), and the trigger's
/// callback only ever runs on a CHANGE. So `trigger guarded = alive(husky)` sits there quietly
/// until husky actually dies and comes back — and, in the same way, the game must load the scripts
/// BEFORE it announces the first level, or `strigger start_game = context(h_house,0) & ...` will
/// have been true since birth and will never go off.
#[test]
fn alive_and_dead_are_a_mirror_the_game_updates() {
    let mut registry = one("trigger avenged = dead(stream) : wait(1);
         trigger guarded = alive(husky) : wait(1);");

    assert!(
        fired(&mut registry).is_empty(),
        "`alive(husky)` is true from the start, and a value that never changed is not an edge"
    );

    registry.set_alive("stream", false);
    assert_eq!(fired(&mut registry), ["avenged"]);

    registry.set_alive("husky", false);
    assert!(
        fired(&mut registry).is_empty(),
        "a falling edge fires nothing"
    );
    registry.set_alive("husky", true);
    assert_eq!(
        fired(&mut registry),
        ["guarded"],
        "coming back to life is a rising edge"
    );
}

/// ⭐ A name written with a capital reaches the mirror it was written into.
///
/// `hero(X)` and `alive(X)` are mirrors: the game writes them, the leaves read them. The writer
/// stored the name as given while the reader looked it up lower-cased, so a name with a capital in
/// it was written to one key and read from another — `set_hero("Husky", true)` followed by
/// `is_hero("Husky")` answered `false`, forever. [ДАН] 12 shipped names carry capitals
/// (`police_dept_FField`, `science_Door_01`, … — see `act_names.tsv`), and none of them is a
/// character name, which is why a green campaign never showed it.
///
/// Lower-casing the key is the original's rule for its name table: [ДИЗ] `0x5CA330` and the same
/// loop at `0x5C9840`, `movsx ecx, byte [esi]` / `call [0x6812a8]` (`tolower`) / `mov [edi], al`.
/// ⚠️ It is NOT the rule for the server's own name → id table — [ДИЗ] `sub_5CAB90`
/// (`0x5CAB90`…`0x5CAC77`) has no `tolower` at all — so the port applies it more widely than the
/// original does; `crates/kdgame/oracle/gold/act_names.tsv` guards the reason that costs nothing,
/// namely that no shipped name is written two ways.
#[test]
fn a_capitalised_name_reaches_the_hero_and_alive_mirrors() {
    let mut registry = one("trigger joined = hero(Husky) : wait(1);
         trigger mourned = dead(Stream) : wait(1);");

    assert!(!registry.is_hero("Husky"), "nobody is in the squad yet");
    registry.set_hero("Husky", true);
    assert!(
        registry.is_hero("Husky"),
        "written as `Husky`, read as `Husky` -- the two used to be different keys"
    );
    assert!(
        registry.is_hero("husky"),
        "and either spelling names one object"
    );
    assert_eq!(
        fired(&mut registry),
        ["joined"],
        "the leaf built from `hero(Husky)` has to see the write"
    );

    assert!(registry.is_alive("Stream"));
    registry.set_alive("Stream", false);
    assert!(!registry.is_alive("Stream") && !registry.is_alive("stream"));
    assert_eq!(fired(&mut registry), ["mourned"]);
}

/// ⭐ One name, two declarations, in two different files — and both objects are live.
///
/// This is not a hypothetical: `strigger kill_lil` is declared in `__sys.act` AND in
/// `_trade_co.act`, with different conditions and different acts.
///
/// The owner of a `PoL::` object is not the name table: every factory calls `sub_5CA620` right
/// after `operator new`, and that `AddRef`s the object into the server's `+0x74` vector
/// [ПСК 0x5CA620, 0x620130]. So the loser of a name collision keeps its id, keeps the subscription
/// its constructor made, and keeps firing — all it loses is reachability by name. A registry that
/// keeps one object per NAME instead of one per DECLARATION drops half of that behaviour silently.
#[test]
fn a_name_declared_twice_leaves_both_triggers_alive() {
    let mut registry = registry(&[
        (
            "__sys.act",
            "strigger kill_lil = on_kill(lil) & hero(husky) : wait(1);",
        ),
        (
            "_trade_co.act",
            "strigger kill_lil = on_kill(lil) : wait(2);",
        ),
    ]);

    assert_eq!(registry.trigger_count(), 2);
    assert_eq!(registry.duplicates().len(), 1);
    assert_eq!(registry.duplicates()[0].name, "kill_lil");
    assert!(
        !registry.duplicates()[0].cross_kind(),
        "two striggers are the same kind; this is the one shipped collision that is"
    );

    registry.set_hero("husky", true);
    registry.signal(SignalKind::Kill, "lil");
    assert_eq!(
        fired(&mut registry),
        ["kill_lil", "kill_lil"],
        "both declarations have to run, in declaration order"
    );
}

/// ⭐ A CROSS-KIND collision: a counter and a quest under one name, and neither one is lost.
///
/// The original has one namespace for the campaign, not one per kind: neither the name table (a
/// sorted `string → ptr` vector) nor the live-object vector (dense, indexed by `id & 0xFFFFFF`)
/// carries a kind field at all — the only way to tell an object's kind is its v-table (R7 §2.4).
/// A port with six name maps by kind does not even notice this case.
///
/// [ДАН] It is three of the four shipped collisions: `jerom_join` and `big_bob_join` are each a
/// counter and a quest, `oilrill_in_team` is a strigger and a counter. The shape below is
/// `__sys.act` lines 8/147/155/159 shortened — note that BOTH counter references sit after the
/// quest that took the name.
#[test]
fn a_counter_and_a_quest_may_share_one_name_and_both_go_on_working() {
    let mut registry = one("counter jerom_join;
         quest jerom_join = task : talk(jerom); holder : jerom; .
         strigger reward = on_talk(jerom) : inc(jerom_join);
         trigger rewarded = jerom_join > 0 : wait(1);");

    assert_eq!(registry.duplicates().len(), 1);
    let clash = &registry.duplicates()[0];
    assert_eq!(clash.name, "jerom_join");
    assert_eq!(clash.kind, DeclKind::Quest);
    assert_eq!(clash.previous, DeclKind::Counter);
    assert!(clash.cross_kind());

    // Neither object was displaced by the other, and the name reaches both.
    let counter = registry
        .counter_by_name("jerom_join")
        .expect("the counter survives a quest of the same name");
    assert!(registry.quest_by_name("jerom_join").is_some());
    assert!(
        registry.unresolved().is_empty(),
        "`jerom_join > 0` names the counter, not the quest: {:?}",
        registry.unresolved()
    );

    // And both really work: the comparison is wired to the counter the quest did not displace.
    registry.counter_inc(counter);
    assert_eq!(fired(&mut registry), ["rewarded"]);
    assert_eq!(registry.counter_value(counter), 1);
}

/// ⭐ Ids are handed out by ONE campaign-wide counter, so no two objects share a number whatever
/// their kinds.
///
/// [ДИЗ] `0x5CABC1 mov edi, [esi]` reads `server[0]`, `0x5CAC2A inc dword ptr [esi]` bumps it, and
/// `sub_5CA620` indexes the live-object vector with `id & 0xFFFFFF` — the ordinal. The refuted
/// reading ("the id is the hash of the name") and the port's four independent per-kind index spaces
/// both allowed a trigger and a quest to be object number 0 at the same time.
#[test]
fn every_object_gets_its_own_number_across_all_kinds() {
    let registry = one("counter c;
         trigger t = c > 0 : named_act;
         quest q = task : talk(bob); holder : bob; .
         named_act = wait(1);");

    assert_eq!(registry.object_count(), 4, "one object per declaration");

    let numbered: Vec<(usize, DeclKind)> = ["c", "t", "q", "named_act"]
        .iter()
        .map(|name| {
            let id = registry
                .object_by_name(name)
                .unwrap_or_else(|| panic!("{name} is declared"));
            (id.index(), registry.object(id).kind)
        })
        .collect();

    assert_eq!(
        numbered,
        [
            (0, DeclKind::Counter),
            (1, DeclKind::Trigger),
            (2, DeclKind::Quest),
            (3, DeclKind::Act),
        ],
        "declaration order, one counter, no kind gets its own number space"
    );
}

/// A quest predicate naming a quest NOBODY DECLARED is a finding, not a crash — and it answers
/// `not_started` and nothing else (`sub_62DFA0`, the only branch that admits a null quest).
///
/// The predicates themselves are session B's and are exercised in `logic_pol_quest.rs`; what is
/// pinned here is that a dangling name neither fires a trigger nor goes unrecorded.
#[test]
fn a_predicate_naming_no_quest_is_recorded_and_answers_not_started() {
    let mut registry = one(
        "quest bartolomiu_1 = task : talk(bartolomiu); holder : bartolomiu; .
         trigger after = passed(bartolomiu_1) : wait(1);
         trigger unknown_quest = completed(no_such_quest) : wait(1);",
    );

    assert_eq!(registry.quest_count(), 1);
    assert!(
        fired(&mut registry).is_empty(),
        "nothing may fire at build time"
    );

    let after = registry.trigger_by_name("after").expect("declared");
    let root = registry.trigger(after).condition.expect("built");
    assert!(matches!(
        registry.condition(root).kind,
        CondKind::Quest { .. }
    ));
    registry.cond_recompute(root);
    assert!(fired(&mut registry).is_empty());

    let names: Vec<&str> = registry
        .unresolved()
        .iter()
        .filter(|item| item.kind == RefKind::Quest)
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["no_such_quest"],
        "a predicate naming a quest nobody declares is a finding, not a crash"
    );
}

// ---------------------------------------------------------------------------
// the shipped campaign
// ---------------------------------------------------------------------------

fn acts_dir() -> PathBuf {
    game_dir().join("Data_unpacked/kdr_scripts/Scripts/acts")
}

/// Build the registry the game will build: all 53 shipped files, one namespace, sorted.
fn shipped_registry() -> Option<Registry> {
    let directory = acts_dir();
    if !directory.is_dir() {
        eprintln!("skip: KDR act corpus unavailable ({})", directory.display());
        return None;
    }
    let mut builder = RegistryBuilder::new();
    for path in shipped_files(&directory, "act") {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let bytes = std::fs::read(&path).expect("read act");
        builder.add_file(name, parse(&bytes));
    }
    Some(builder.build())
}

/// `oracle/gold/act_names.tsv` as `(object number, lower-cased name, kind)`, in file order.
///
/// The table is data, not a capture of executed bytes — the names live in the shipped scripts, not
/// in `kdgame.exe` — so it ships in the repository and is read from there.
fn golden_names() -> Option<Vec<(usize, String, DeclKind)>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("oracle/gold/act_names.tsv");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} must be readable: {error}", path.display()));

    let rows = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1) // the column header
        .map(|line| {
            let mut column = line.split('\t');
            let ordinal: usize = column.next().expect("ordinal").parse().expect("a number");
            let name = column.next().expect("name").to_ascii_lowercase();
            let kind = match column.next().expect("kind") {
                "counter" => DeclKind::Counter,
                "condition" => DeclKind::Condition,
                "task" => DeclKind::Task,
                "trigger" => DeclKind::Trigger,
                "strigger" => DeclKind::Strigger,
                "quest" => DeclKind::Quest,
                "act" => DeclKind::Act,
                other => panic!("unknown declaration kind {other:?} in act_names.tsv"),
            };
            (ordinal, name, kind)
        })
        .collect();
    Some(rows)
}

/// The whole campaign builds into one namespace, and the numbers are measured here.
///
/// ⚠️ The recon report's §5 says "313 triggers (178 `trigger` + 135 `strigger`)". Counted through
/// the port's own parser the campaign holds **312**: 177 + 135. The `strigger` half agrees exactly;
/// the `trigger` half is one short, which is what a text count over files that are 66% commented
/// out tends to be. 111 counters and 34 named acts agree with the report to the unit.
///
/// The counter arena is much larger than the 111 declared, because every literal in a comparison
/// becomes a counter of its own — exactly as in the original, where both sides of a comparison are
/// read through the `Counter` v-table and a literal therefore has to be an object.
///
/// ⚠️ **Two of the arena sizes moved on 2026-08-18 and the reason is what makes them still a
/// measurement.** Until then a quest kept only its parsed body: its `depends_on` and `remind`
/// fields were never turned into condition nodes, because nothing read them. Session B's machine
/// does, so the trees under those 84 + 56 fields are now built like any other — conditions
/// 1294 → 1498, and with them the literals their comparisons wrap, counters 360 → 394. Nothing
/// about the SHIPPED data changed; what changed is how much of it the port instantiates. The
/// declared counts below (111 counters, 105 quests, 312 triggers) are counted off the files and did
/// not move.
#[test]
fn the_shipped_campaign_builds_into_one_namespace() {
    let Some(registry) = shipped_registry() else {
        return;
    };

    assert_eq!(registry.files().len(), 53);
    assert_eq!(registry.trigger_count(), 312);
    assert_eq!(registry.quest_count(), 105);
    assert_eq!(registry.counter_count(), 394);
    assert_eq!(registry.condition_count(), 1498);

    let declared: usize = shipped_files(&acts_dir(), "act")
        .iter()
        .map(|path| parse(&std::fs::read(path).expect("read act")).count(DeclKind::Counter))
        .sum();
    assert_eq!(declared, 111, "the recon report's counter count");
    assert_eq!(
        registry.counter_count() - declared,
        283,
        "the rest are the literals comparisons wrap"
    );
}

/// ⭐ The campaign declares a name twice FOUR times, and three of the four span two kinds.
///
/// [ДАН] Measured by `tools/gen_gold_act_names.py` straight off the shipped files and frozen in
/// `crates/kdgame/oracle/gold/act_names.tsv`: 562 declarations, 558 distinct names. A port with one
/// name map per kind sees only the fourth of these — the two `strigger kill_lil` — because the
/// other three collide ACROSS kinds, which is the case the original cannot have: neither its name
/// table nor its live-object vector has a kind field (R7 §2.4).
#[test]
fn the_shipped_campaign_declares_four_names_twice() {
    let Some(registry) = shipped_registry() else {
        return;
    };

    let collisions: Vec<(&str, &str, DeclKind, DeclKind)> = registry
        .duplicates()
        .iter()
        .map(|item| {
            (
                item.file.as_str(),
                item.name.as_str(),
                item.previous,
                item.kind,
            )
        })
        .collect();
    assert_eq!(
        collisions,
        [
            (
                "__sys.act",
                "jerom_join",
                DeclKind::Counter,
                DeclKind::Quest
            ),
            (
                "__sys.act",
                "big_bob_join",
                DeclKind::Counter,
                DeclKind::Quest
            ),
            (
                "_rejoining.act",
                "oilrill_in_team",
                DeclKind::Strigger,
                DeclKind::Counter
            ),
            (
                "_trade_co.act",
                "kill_lil",
                DeclKind::Strigger,
                DeclKind::Strigger
            ),
        ],
        "the four collisions of `act_names.tsv`, in declaration order"
    );
    assert_eq!(
        registry
            .duplicates()
            .iter()
            .filter(|item| item.cross_kind())
            .count(),
        3
    );

    // Both objects of every collision are still there, and reachable by their own kind.
    assert!(registry.counter_by_name("jerom_join").is_some());
    assert!(registry.quest_by_name("jerom_join").is_some());
    assert!(registry.counter_by_name("big_bob_join").is_some());
    assert!(registry.quest_by_name("big_bob_join").is_some());
    assert!(registry.counter_by_name("oilrill_in_team").is_some());
    assert!(registry.trigger_by_name("oilrill_in_team").is_some());
    assert_eq!(registry.objects_named("kill_lil").len(), 2);
}

/// ⭐ The whole namespace, against a table this parser did not produce.
///
/// `crates/kdgame/oracle/gold/act_names.tsv` is taken off the shipped `.act` files by
/// `tools/gen_gold_act_names.py`, which strips the comments and walks the declarations itself. It
/// self-checks against the four collisions the recon report measured by hand, with their files and
/// line numbers, and refuses to write a table that disagrees with them.
///
/// So this compares two independent readings of the same 562 declarations: the name, the kind and
/// — because the original hands out ids from ONE counter in declaration order — the object NUMBER.
#[test]
fn the_shipped_campaign_matches_the_golden_name_table() {
    let Some(registry) = shipped_registry() else {
        return;
    };
    let Some(golden) = golden_names() else {
        return;
    };

    assert_eq!(golden.len(), 562, "562 declarations in the golden table");
    assert_eq!(
        registry.object_count(),
        golden.len(),
        "one object per declaration, one namespace, one id counter"
    );

    let mut mine: Vec<(usize, String, DeclKind)> = Vec::new();
    for (name, declared) in registry.declared_names() {
        for id in declared {
            mine.push((id.index(), name.to_owned(), registry.object(*id).kind));
        }
    }
    mine.sort();
    assert_eq!(mine, golden, "the campaign's namespace, object by object");

    let distinct: std::collections::BTreeSet<&str> =
        golden.iter().map(|(_, name, _)| name.as_str()).collect();
    assert_eq!(distinct.len(), 558, "558 distinct names, 4 declared twice");
}

/// ⭐ **Not one name in the whole campaign resolves to nothing** — counters, acts, quests, bare
/// condition names, all of them.
///
/// Measured, not assumed, and it is the strongest evidence the deferred-resolution design is right:
/// a resolver that only looked backwards would have to invent something for every forward
/// reference, and here there would be nothing to tell a forward reference from a typo.
#[test]
fn the_shipped_campaign_has_no_dangling_names_at_all() {
    let Some(registry) = shipped_registry() else {
        return;
    };

    let dangling: Vec<(RefKind, &str, &str)> = registry
        .unresolved()
        .iter()
        .map(|item| (item.kind, item.owner.as_str(), item.name.as_str()))
        .collect();
    assert!(
        dangling.is_empty(),
        "names that resolve to nothing: {dangling:?}"
    );
}

// ---------------------------------------------------------------------------
// ⭐ «живой кейс владельца» — расследовано до байтов: 35 завёрнутых файлов МЕРТВЫ и в оригинале.
// ---------------------------------------------------------------------------

/// Дословная копия условия `lower.act:86`: ИЛИ пяти on_kill. Убийство любого из
/// перечисленных бойцов обязано взводить триггер. Форма условия — из мёртвого файла, но сама
/// форма живёт и в живых файлах (`kill_deny` = один on_kill; ИЛИ пяти — 21 шипнутый триггер),
/// поэтому условие тестируется на мини-скрипте как форма.
#[test]
fn an_or_of_kills_fires_on_each_member_verbatim_lower_act_shape() {
    let mut registry = one(concat!(
        "counter mutant;\n",
        "counter syndicate;\n",
        "trigger syndicate_under_attack = on_kill(soldier_a)| on_kill(soldier_b) | ",
        "on_kill(igor) | on_kill(alexander)|on_kill(mikey) : ",
        "inc(mutant)&reset(syndicate)&alignment(syndicate,player,enemy);\n"
    ));

    registry.signal(SignalKind::Kill, "soldier_b");
    assert_eq!(
        fired(&mut registry),
        ["syndicate_under_attack"],
        "убийство soldier_b взводит ИЛИ-триггер (форма 21 шипнутого триггера)"
    );

    registry.signal(SignalKind::Kill, "mikey");
    assert_eq!(
        fired(&mut registry),
        ["syndicate_under_attack"],
        "повторяемый триггер стреляет на каждом rising edge"
    );
}

/// Случай `soldier_b`, доведённый до измерения. `trigger syndicate_under_attack` действительно
/// написан в `lower.act:86` — но `lower.act` это ОДИН комментарий `/* … */` от первого байта до
/// последнего (ровно один `/*` в нуле и один `*/` в конце, как ещё в 34 шипнутых файлах; стоковые
/// оригиналы в `PowerOfLawMissions/Scripts/acts/` — открытый текст, ремейк их завернул). А лексер
/// оригинала блочные комментарии ест, это измерено, не гипотеза:
///
/// * `nextToken` = `sub_5FDF70` (слот 0 vtable `ActScriptLexer` `0x699514`) посылает символ 47
///   в `mWS` = `sub_5FDE00`, тот по case 47 — в `mSLASH` = `sub_5FBDA0` (`0x5FBDA0`);
/// * `sub_5FBDA0`: `match('/')`; `LA(1) == '*'` → `match('*')`, правило содержимого `sub_5FD000`
///   (ест всё ВМЕСТЕ с `\r\n`/`\r`/`\n`, `newline()`-учёт строк; `*` не перед `/` — контент),
///   затем `match("*/")` (слот vtable +48 = `CharScanner::match(const char*)`) — и НИ ОДНОГО
///   токена; `//` — до `\r`/`\n`, тоже без токена.
///
/// Поэтому в пространстве имён, которое строит оригинал, `syndicate_under_attack` НЕТ — и порт
/// обязан его НЕ иметь. Порт и не имеет (это и есть приёмка), а наблюдаемое со скриншота —
/// «Синдикат стал врагом после убийства» — в оригинале живёт в ЖИВОМ `_syndicate.act`:
/// `strigger kill_deny = on_kill(deny) : alignment(syndicate,player,enemy) & …` (строка 3) и
/// `kill_lor` (строка 4). Ответ на самый `on_kill(soldier_b)` в живых файлах тоже есть —
/// `strigger trade_doshi_0_task = (on_kill(soldier) | on_kill(soldier_b))` из `_trade_co.act:18`,
/// и это ровно то, что порт и взводит.
#[test]
fn the_campaign_answers_a_guard_kill_the_way_the_original_does() {
    let Some(mut registry) = shipped_registry() else {
        return;
    };

    // мёртвого триггера в реестре быть не должно: порт, в котором он есть, читает `/* … */`
    // как код и расходится с `sub_5FBDA0`
    assert!(
        registry.trigger_by_name("syndicate_under_attack").is_none(),
        "syndicate_under_attack лежит внутри единственного комментария lower.act; лексер \
         оригинала (sub_5FBDA0 @ 0x5FBDA0) его пропускает — порт с этим триггером \
         раскомментировал бы мёртвые файлы"
    );

    // живой ответ на того же бойца — тот, что и в оригинале
    registry.signal(SignalKind::Kill, "soldier_b");
    assert_eq!(
        fired(&mut registry),
        ["trade_doshi_0_task"],
        "on_kill(soldier_b) взводит живой trade_doshi_0_task (_trade_co.act:18) — и больше \
         ничего: оригинал отвечает на этого бойца ровно так же"
    );

    // наблюдаемое со скриншота: Синдикат — враг, путём файла, который оригинал реально исполняет
    registry.signal(SignalKind::Kill, "deny");
    assert_eq!(
        fired(&mut registry),
        ["kill_deny"],
        "on_kill(deny) взводит живой kill_deny (_syndicate.act:3): alignment(syndicate,player,enemy)"
    );
    registry.signal(SignalKind::Kill, "lor");
    assert_eq!(
        fired(&mut registry),
        ["kill_lor"],
        "on_kill(lor) взводит живой kill_lor (_syndicate.act:4)"
    );
}

/// Реестр кампании — реестр 18 живых файлов, и по именам диагностического прогона 22.09 это
/// видно напрямую: мёртвого триггера нет, живые построены с условиями.
#[test]
fn the_campaign_registry_is_the_registry_of_the_live_files() {
    let Some(registry) = shipped_registry() else {
        return;
    };

    for (name, alive) in [
        ("syndicate_under_attack", false),
        ("mutant_under_attack", false),
        ("player_killer", false),
        ("kill_deny", true),
        ("kill_lor", true),
    ] {
        assert_eq!(
            registry.trigger_by_name(name).is_some(),
            alive,
            "{name}: {}",
            if alive {
                "живой триггер обязан быть в реестре"
            } else {
                "объявлен только внутри завёрнутых файлов — в оригинале его нет"
            }
        );
    }
    for name in ["kill_deny", "kill_lor"] {
        let id = registry
            .trigger_by_name(name)
            .unwrap_or_else(|| panic!("{name} обязан существовать"));
        assert!(
            registry.trigger(id).condition.is_some(),
            "{name}: условие построено"
        );
    }
}

/// Что `parse` даёт для `lower.act` — нуль деклараций и нуль сброшенных: файл целиком съеден
/// ЛЕКСЕРОМ как один комментарий (`sub_5FBDA0`), до парсера не доходит ничего, и «заставки» не
/// рожают ни dropped-деклараций, ни ошибок лексера.
#[test]
fn lower_act_is_one_comment_and_parses_to_nothing() {
    let path = acts_dir().join("lower.act");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("skip: no lower.act");
        return;
    };
    let script = parse(&bytes);
    assert!(
        script.decls.is_empty(),
        "lower.act — один `/* … */`, деклараций быть не должно; есть {:?}",
        script.decls.iter().map(|d| d.kind()).collect::<Vec<_>>()
    );
    assert!(
        script.skipped.is_empty(),
        "сброшенных деклараций быть не должно; есть {:?}",
        script.skipped
    );
}

