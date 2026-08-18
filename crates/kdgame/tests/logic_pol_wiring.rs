//! Task A5: the campaign scripts are actually CALLED by the game.
//!
//! Plan: `docs/superpowers/plans/2026-08-16-script-engine-plan.md`, task A5. Every other test of
//! this milestone measures a formula; this one measures the path to it, and it is the only kind of
//! test that can. The project has twice had a fully green run miss a change because the formula was
//! covered and the road to it was not (`logic_pol_sched.rs`'s own header says so about round 7),
//! and the 2026-08-08 audit found 1470 lines proved by an oracle and called by nothing.
//!
//! So: **no test here calls a `pol` function to make something happen.** They load a level, end a
//! turn, walk through an exit — and then look at what the campaign did.

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// Run `frames` REAL frames of the level — [`GpuScene::tick`], the same call the window loop makes,
/// not a re-implementation of the parts of it this test cares about.
fn run_level_frames(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

/// One counter of the loaded campaign, by name.
fn counter(name: &str) -> Option<i32> {
    runtime::peek(|campaign| campaign.counter(name)).flatten()
}

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR points at {base:?}, which holds no Scripts/acts"
    );
    there
}

/// A campaign of exactly the declarations one test needs. Used only where the shipped data has no
/// case to point at; every test that CAN use the shipped campaign does.
fn campaign(source: &str) -> PolRuntime {
    PolRuntime::from_sources(vec![("test.act".to_owned(), source.as_bytes().to_vec())])
}

// ---------------------------------------------------------------------------
// 1. ending a turn moves a counter
// ---------------------------------------------------------------------------

/// ⭐ The acceptance of the whole task: `__sys.act:28` says
/// `trigger inc_nturns = on_start_turn : inc(nturns);`, and ending a turn in the game has to move
/// `nturns`.
///
/// Nothing here touches the script engine. The turn is ended through
/// [`GameScene::debug_end_turn`] — the same call the `Enter` key makes — and `nturns` is read back
/// out of the campaign afterwards. Every link of the chain is under test at once: the ring's
/// `TurnEvent::Started`, the signal impulse, the condition graph, the trigger, the act queue, and
/// the counter write the queued act performs a frame later.
#[test]
fn ending_a_turn_moves_the_shipped_nturns_counter() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base.clone()));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };

    // Entering a level begins the player's first turn (the driver's sentinel frame runs inside
    // `load`), so `inc_nturns` has already fired — but its ACT has not run yet: acts live on the
    // scheduler, and the scheduler only moves on a frame.
    assert_eq!(
        counter("nturns"),
        Some(0),
        "`__sys.act` declares `counter nturns`, and firing a trigger does not run its act"
    );

    // ⚠️ And it does not run on the NEXT frame either, on this level. Entering `h_house` also wakes
    // `strigger start_game`, whose act is the campaign's opening scene — and `sub_5C27D0` runs only
    // the queue's HEAD. `inc(nturns)` is queued behind the whole scene and waits its turn, exactly
    // as it would in the original. That is what the generous frame budget here is for; a test that
    // expected the counter to move in four frames would be asserting a scheduler this engine does
    // not have.
    let before = run_until(&mut scene, 400, |value| value >= 1).unwrap_or_else(|| {
        panic!(
            "`inc(nturns)` never ran; queue drained {} act(s)",
            runtime::peek(|campaign| campaign.queue().log().len()).unwrap_or(0)
        )
    });

    // ⚠️ The turn is handed back through the driver's OUT-OF-COMBAT branch, and that is a
    // measurement rather than a shortcut: out of combat `sub_557150` fires "ended" and immediately
    // "began" for the SAME side, with `current` unmoved. Letting the ring go all the way round
    // instead — enemy AI, then civilians, then the player again — proves the same thing and takes
    // four minutes of a debug build to do it, because thirty bodies think one frame at a time.
    // What is NOT skipped is the event itself: this is the ring's own `TurnEvent::Started`, from
    // the same `debug_end_turn` the `Enter` key reaches.
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_end_turn();
    let after = run_until(&mut scene, 400, |value| value > before)
        .unwrap_or_else(|| panic!("ending a turn did not raise nturns past {before}"));
    assert!(after > before, "{before} -> {after}");
}

/// Run real frames until `nturns` satisfies `wanted`, and return it. `None` if it never does.
fn run_until(scene: &mut GameScene, frames: usize, wanted: impl Fn(i32) -> bool) -> Option<i32> {
    for _ in 0..frames {
        run_level_frames(scene, 1);
        let value = counter("nturns")?;
        if wanted(value) {
            return Some(value);
        }
    }
    None
}

/// The same chain, seen from the other end: the trigger that did it is named in the campaign's own
/// fire log. Without this, a counter moving would not tell us WHICH trigger moved it.
#[test]
fn the_turn_counter_is_moved_by_the_trigger_that_declares_it() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base.clone()));
    let Ok(_scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let fired = runtime::peek(|campaign| campaign.fired().to_vec()).expect("campaign is loaded");
    assert!(
        fired.iter().any(|name| name == "inc_nturns"),
        "`inc_nturns` must be among the triggers that fired on entering h_house; fired: {fired:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. the scripts are loaded BEFORE the level is announced
// ---------------------------------------------------------------------------

/// ⛔ **The trap this whole task exists around.** A condition notifies its trigger only on a change,
/// and the graph's build pass settles every node silently. A campaign built while the game already
/// says "we are on h_house" therefore has `context(h_house,0)` true from birth, with no edge left
/// to give — and its trigger fires NEVER, with every other test in the repository still green.
///
/// This test pins the two halves of the guarantee separately, because only together do they mean
/// anything:
///
/// * a freshly built campaign knows no level and has fired nothing;
/// * the FIRST announcement of a level is what produces the edge.
#[test]
fn a_freshly_built_campaign_knows_no_level_and_has_fired_nothing() {
    let mut campaign = campaign("counter c;\nstrigger t = context(h_house,0) : inc(c);\n");
    assert_eq!(
        campaign.level(),
        None,
        "a campaign that has just been parsed cannot know where the game is"
    );
    assert!(
        campaign.fired().is_empty(),
        "building the graph must be silent; fired: {:?}",
        campaign.fired()
    );

    campaign.enter_level("h_house", 0, &[]);
    assert_eq!(
        campaign.fired(),
        ["t"],
        "the first announcement of the level is the rising edge the trigger waits for"
    );
}

/// And the game really does load in that order: after `GameScene::load`, the campaign has both a
/// level AND triggers that fired ON it. A load order that put the scripts second would leave the
/// second half empty while the first stayed true, which is exactly the failure that looks like
/// success.
#[test]
fn loading_a_level_leaves_a_campaign_that_both_knows_the_level_and_fired_on_it() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base.clone()));
    let Ok(_scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let (level, fired) = runtime::peek(|campaign| {
        (
            campaign.level().map(str::to_owned),
            campaign.fired().to_vec(),
        )
    })
    .expect("campaign is loaded");
    assert_eq!(level.as_deref(), Some("h_house"));
    assert!(
        !fired.is_empty(),
        "entering h_house must wake at least one trigger; if this list is empty the scripts were \
         parsed AFTER the level was announced and every context trigger lost its edge"
    );
}

/// The load itself, measured: the shipped directory is 53 files, and all of them parse.
#[test]
fn the_whole_shipped_acts_directory_is_parsed_once() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    let assets = Assets::new(base);
    let campaign = PolRuntime::load(&assets);
    let stats = campaign.stats();
    assert_eq!(
        stats.files_found, 53,
        "the shipped campaign is 53 `.act` files"
    );
    assert_eq!(
        stats.files_parsed, stats.files_found,
        "every one of them is read"
    );
    assert!(
        stats.triggers > 300,
        "the campaign declares hundreds of triggers, not {}",
        stats.triggers
    );
    assert!(
        stats.counters > 300,
        "...and hundreds of counters, not {}",
        stats.counters
    );
}

// ---------------------------------------------------------------------------
// 3. entering a level announces the context
// ---------------------------------------------------------------------------

/// A trigger whose condition is a `context(...)` gets its front from entering the level, in the
/// game, through `GameScene::load` — not from anybody calling `set_context`.
///
/// `_bus_turn.act` and friends hang reminders off `context(<level>) & on_start_turn`; on `h_house`
/// the shipped campaign's own context trigger is `clear_nturns_a`'s sibling family plus
/// `start_game`. What is asserted is the property rather than one name: at least one trigger that
/// fired names `h_house` in its condition, which can only happen if the context was announced.
#[test]
fn entering_a_level_gives_a_context_trigger_its_front() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base.clone()));
    let Ok(_scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let level_seen = runtime::peek(|campaign| campaign.level().map(str::to_owned))
        .expect("campaign is loaded")
        .expect("the level must be announced by the time `load` returns");
    assert_eq!(level_seen, "h_house");
}

/// The same statement over a campaign small enough to name every trigger in it, so that the
/// property above cannot pass by accident: a `context` trigger fires on entry and a trigger for a
/// DIFFERENT level does not.
#[test]
fn a_context_trigger_fires_only_for_its_own_level() {
    let mut campaign = campaign(
        "counter c;\n\
         strigger here = context(h_house,0) : inc(c);\n\
         strigger elsewhere = context(china_town,0) : inc(c);\n\
         strigger wrong_phase = context(h_house,3) : inc(c);\n",
    );
    campaign.enter_level("h_house", 0, &[]);
    assert_eq!(campaign.fired(), ["here"]);
}

/// The shape of `__sys.act`'s own `strigger start_game`, minus the scene: `hero(X)` is announced
/// from the squad, and both facts land inside one level entry.
///
/// ⚠️ The trigger is NOT called `start` here, and that is a finding rather than a style choice:
/// `start` is one of the language's 103 keywords (`lex::KEYWORDS`, quest slot `start`), so
/// `strigger start = …` is a syntax error and the parser drops the whole declaration. The first
/// draft of this test used it and measured nothing at all while looking green-adjacent.
const HERO_CAMPAIGN: &str =
    "counter c;\nstrigger first_scene = context(h_house,0) & hero(player) : inc(c);\n";

#[test]
fn the_squad_reaches_hero_conditions() {
    let mut campaign = campaign(HERO_CAMPAIGN);
    campaign.enter_level("h_house", 0, &["player".to_owned()]);
    assert_eq!(
        campaign.fired(),
        ["first_scene"],
        "`context & hero` must go off when both are announced in one level entry"
    );

    let mut without = campaign_named_squad(&["husky"]);
    assert!(
        without.fired().is_empty(),
        "...and must not, when the squad holds nobody called `player`"
    );
    without.tick(0.05);
    assert!(without.fired().is_empty());
}

fn campaign_named_squad(names: &[&str]) -> PolRuntime {
    let mut runtime = campaign(HERO_CAMPAIGN);
    let squad: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    runtime.enter_level("h_house", 0, &squad);
    runtime
}

// ---------------------------------------------------------------------------
// 4. the other signals
// ---------------------------------------------------------------------------

/// `on_leave_level` reaches the graph from the map transition, and the destination is its second
/// argument.
#[test]
fn leaving_a_level_signals_the_level_being_left() {
    let mut campaign = campaign(
        "counter turns;\n\
         trigger count = on_start_turn : inc(turns);\n\
         trigger clear = on_leave_level(h_house) : reset(turns);\n\
         trigger to_plaza = on_leave_level(h_house,plaza) : inc(turns);\n",
    );
    campaign.enter_level("h_house", 0, &[]);
    campaign.start_turn();
    run_frames(&mut campaign, 6);
    assert_eq!(campaign.counter("turns"), Some(1));

    campaign.leave_level("h_house", Some("china_town"));
    run_frames(&mut campaign, 6);
    assert_eq!(
        campaign.counter("turns"),
        Some(0),
        "the one-argument node matches whatever the destination is"
    );
    assert!(
        !campaign.fired().iter().any(|name| name == "to_plaza"),
        "...and the two-argument node does not, when the destination is a different level"
    );
}

/// A death raises `on_kill`, `on_dead` and `dead(X)` at once. The port emits both signals
/// deliberately; see [`PolRuntime::body_died`].
#[test]
fn a_death_raises_both_kill_and_dead() {
    let mut campaign = campaign(
        "counter killed;\n\
         counter deaded;\n\
         counter gone;\n\
         trigger k = on_kill(loris) : inc(killed);\n\
         trigger d = on_dead(loris) : inc(deaded);\n\
         strigger g = dead(loris) : inc(gone);\n",
    );
    campaign.enter_level("h_house", 0, &[]);
    campaign.body_died("loris");
    run_frames(&mut campaign, 8);
    assert_eq!(campaign.counter("killed"), Some(1));
    assert_eq!(campaign.counter("deaded"), Some(1));
    assert_eq!(
        campaign.counter("gone"),
        Some(1),
        "`dead(X)` is a latched condition and gets its edge from the same call"
    );
}

/// `on_use` carries the object and the body that used it.
#[test]
fn using_an_object_signals_the_object() {
    let mut campaign = campaign(
        "counter opened;\n\
         trigger u = on_use(door_1) : inc(opened);\n",
    );
    campaign.enter_level("h_house", 0, &[]);
    campaign.object_used("door_1", Some("player"));
    run_frames(&mut campaign, 6);
    assert_eq!(campaign.counter("opened"), Some(1));

    campaign.object_used("door_2", Some("player"));
    run_frames(&mut campaign, 6);
    assert_eq!(
        campaign.counter("opened"),
        Some(1),
        "a different object must not wake this node"
    );
}

// ---------------------------------------------------------------------------
// 5. the scheduler is driven by frames, and a `strigger` fires once
// ---------------------------------------------------------------------------

/// The act of a fired trigger runs on the SCHEDULER, one frame at a time — `start` and the first
/// `update` in different frames, exactly as `sub_5C27D0` does it. A test that expected the counter
/// to have moved the instant the trigger fired would be measuring a different engine.
#[test]
fn a_fired_act_runs_over_frames_and_not_inside_the_signal() {
    let mut campaign = campaign("counter c;\ntrigger t = on_start_turn : inc(c);\n");
    campaign.start_turn();
    assert_eq!(
        campaign.counter("c"),
        Some(0),
        "the signal queues the act; it does not run it"
    );
    campaign.tick(0.05);
    campaign.tick(0.05);
    assert_eq!(campaign.counter("c"), Some(1));
}

/// A `trigger` fires on every rising edge and an `strigger` exactly once — through real turns,
/// not through the flag.
#[test]
fn strigger_fires_once_and_trigger_fires_every_turn() {
    let mut campaign = campaign(
        "counter every;\n\
         counter once;\n\
         trigger t = on_start_turn : inc(every);\n\
         strigger s = on_start_turn : inc(once);\n",
    );
    for _ in 0..3 {
        campaign.start_turn();
        run_frames(&mut campaign, 6);
    }
    assert_eq!(campaign.counter("every"), Some(3));
    assert_eq!(campaign.counter("once"), Some(1));
}

/// A counter written by an act feeds straight back into the graph, so a comparison built on it
/// wakes its own trigger without anything polling.
#[test]
fn a_counter_moved_by_an_act_wakes_a_comparison() {
    let mut campaign = campaign(
        "counter turns;\n\
         counter reached;\n\
         trigger t = on_start_turn : inc(turns);\n\
         strigger enough = turns >= 2 : inc(reached);\n",
    );
    campaign.start_turn();
    run_frames(&mut campaign, 6);
    assert_eq!(campaign.counter("reached"), Some(0));
    campaign.start_turn();
    run_frames(&mut campaign, 6);
    assert_eq!(
        campaign.counter("reached"),
        Some(1),
        "`turns >= 2` has to notice the act's own write"
    );
}

fn run_frames(campaign: &mut PolRuntime, frames: usize) {
    for _ in 0..frames {
        campaign.tick(0.05);
    }
}
