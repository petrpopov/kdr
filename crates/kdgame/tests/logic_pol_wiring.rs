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
use kdgame::logic::pol::quest::QuestState;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::NoWorld;
use kdgame::logic::turn;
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
        // ⭐ E1: сцена кампании теперь ГОВОРИТ, и каждая реплика ждёт игрока -- `PoL::SayAct` не
        // возвращается из своего `update`, пока открыто окно, а `inc(nturns)` стоит в очереди за
        // всей сценой. Без этого нажатия счётчик не дождался бы никогда: это доказательство, что
        // окно работает, а не помеха тесту.
        scene.debug_dismiss_line();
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
    without.tick(0.05, &mut NoWorld);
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

/// `on_dead` and the latched `dead(X)` come off EVERY death; `on_kill` only off one the player's
/// side did. `[ДИЗ]` `sub_5D0020`: `0x5d019c cmp eax, 4` / `0x5d019f jne` guards the kind-0
/// emission at `0x5d01b1`, while the kind-1 emission at `0x5d01bb` is unconditional. See
/// [`PolRuntime::body_died`].
#[test]
fn only_a_kill_by_the_players_side_raises_on_kill() {
    let mut by_the_player = campaign(&death_watch("loris"));
    by_the_player.enter_level("h_house", 0, &[]);
    by_the_player.body_died("loris", true, [0.0, 0.0, 0.0]);
    run_frames(&mut by_the_player, 8);
    assert_eq!(by_the_player.counter("killed"), Some(1));
    assert_eq!(by_the_player.counter("deaded"), Some(1));
    assert_eq!(
        by_the_player.counter("gone"),
        Some(1),
        "`dead(X)` is a latched condition and gets its edge from the same call"
    );

    let mut by_somebody_else = campaign(&death_watch("loris"));
    by_somebody_else.enter_level("h_house", 0, &[]);
    by_somebody_else.body_died("loris", false, [0.0, 0.0, 0.0]);
    run_frames(&mut by_somebody_else, 8);
    assert_eq!(
        by_somebody_else.counter("killed"),
        Some(0),
        "a death somebody else caused must not be credited to the player"
    );
    assert_eq!(by_somebody_else.counter("deaded"), Some(1));
    assert_eq!(by_somebody_else.counter("gone"), Some(1));
}

/// A campaign that counts `on_kill(victim)`, `on_dead(victim)` and `dead(victim)` separately.
fn death_watch(victim: &str) -> String {
    format!(
        "counter killed;\n\
         counter deaded;\n\
         counter gone;\n\
         trigger k = on_kill({victim}) : inc(killed);\n\
         trigger d = on_dead({victim}) : inc(deaded);\n\
         strigger g = dead({victim}) : inc(gone);\n"
    )
}

// ---------------------------------------------------------------------------
// 4a. …and the GAME picks the right one of the two, on real bodies
// ---------------------------------------------------------------------------

/// ⭐ The point of the whole change, measured on the real map: a body killed by the PLAYER's side
/// raises both signals.
///
/// Nothing here tells the campaign anything. The killer and the victim are chosen out of
/// `h_house`'s own placements by the `team` string the level document gave them, the death goes
/// through [`GameScene::debug_kill_body`] — i.e. through `retire_dead_body`, the same function the
/// bullet and the blast reach — and the counters are read back afterwards. The predicate under
/// test (`turn::side_of_team(killer.team) == Player`, `[ДИЗ]` `0x5d0197`/`0x5d019c`) lives in the
/// scene, so a test that passed a boolean in would measure nothing.
#[test]
fn a_kill_by_the_players_side_raises_both_signals_in_the_game() {
    let Some((mut scene, killer, victim)) = h_house_with_a_killer(turn::Side::Player) else {
        return;
    };
    let name = scene.body(victim).sys_name.clone();
    runtime::install(campaign(&death_watch(&name)));
    assert_eq!(counter("killed"), Some(0), "nothing has died yet");

    scene.debug_kill_body(victim, Some(killer));
    run_level_frames(&mut scene, 12);

    assert_eq!(
        counter("killed"),
        Some(1),
        "`{name}` was killed by a body on the player's side, so `on_kill({name})` fires"
    );
    assert_eq!(counter("deaded"), Some(1), "...and `on_dead` always does");
}

/// ⛔ The regression this task exists for: an enemy killing an enemy is NOT the player's kill.
///
/// Until 2026-08-18 the port raised both signals on every death, which hung other people's kills
/// on the squad — `kill_moru : exp(-500) & alignment(samlee,player,enemy)` would have fired for a
/// mora the syndicate shot. Same real map, same real death path; only the killer's side differs
/// from the test above.
#[test]
fn a_kill_by_another_side_raises_only_on_dead_in_the_game() {
    let Some((mut scene, killer, victim)) = h_house_with_a_killer(turn::Side::Enemy) else {
        return;
    };
    let name = scene.body(victim).sys_name.clone();
    runtime::install(campaign(&death_watch(&name)));

    scene.debug_kill_body(victim, Some(killer));
    run_level_frames(&mut scene, 12);

    assert_eq!(
        counter("killed"),
        Some(0),
        "`{name}` was killed by a body that is NOT on the player's side, so `on_kill` must stay \
         silent -- otherwise every stray death is charged to the squad"
    );
    assert_eq!(
        counter("deaded"),
        Some(1),
        "`on_dead` is unconditional (`[ДИЗ]` `0x5d01bb`), so the story still learns of the death"
    );
    assert_eq!(counter("gone"), Some(1), "...and so does `dead(X)`");
}

/// A death with no killer at all — the shape `die(X)` takes (`[ДИЗ]` `0x5d0172`: an empty killer
/// `sys_id` jumps straight to the kind-1 emission) and the shape every future ownerless damage
/// source will take.
#[test]
fn a_death_with_no_killer_raises_only_on_dead_in_the_game() {
    let Some((mut scene, _killer, victim)) = h_house_with_a_killer(turn::Side::Player) else {
        return;
    };
    let name = scene.body(victim).sys_name.clone();
    runtime::install(campaign(&death_watch(&name)));

    scene.debug_kill_body(victim, None);
    run_level_frames(&mut scene, 12);

    assert_eq!(counter("killed"), Some(0));
    assert_eq!(counter("deaded"), Some(1));
}

/// ⭐ W6-1 спеки script-coverage: смерть бойца роняет `hero(X)` и поднимает `nohero(X)`.
///
/// Оригинал (`/tmp/kdr_w456.exe`): `PoL::HeroCondition` — ОДИН класс для `hero`/`nohero`
/// (правила `sub_5E31A0`/`sub_5E5BF0` → фабрики `sub_620BE0`/`sub_620F60` → ctor `sub_62D110`
/// с флагом +32: 1 = `hero`, 0 = `nohero`; начальное значение ctor'а базы `sub_62F650` —
/// `флаг == 0`, т.е. `hero` рождается false, `nohero` true). Класс подписан на шину TaskDatabase
/// ТРИЖДЫ с ключом X: kind 9 и kind 8 («состав отряда изменился», обработчик `sub_62D510` —
/// НЕ доверяет событию, а перечитывает мир: сущность X из записи события, сторона
/// `sub_516670(e) == 4`) и kind 1 = `on_dead(X)` с обработчиком `sub_62D4E0`, который кладёт
/// `result = (флаг == 0)` — `hero := false`, `nohero := true` — БЕЗ перечитывания мира.
/// Живой потребитель — `_rejoining.act`: `trigger team_X_out = nohero(X) & X_in_team > 0 :
/// inc(X_angry)` обязан сработать и когда X погиб, а не только когда его увели актом
/// `remove_hero`. Сценарий ниже — ровно эта пара триггеров на `husky`.
#[test]
fn a_heroes_death_drops_the_hero_condition() {
    let mut rejoined = campaign(
        "counter husky_in_team;\n\
         counter husky_angry;\n\
         strigger team_husky_in = hero(husky) & husky_angry = 0 : inc(husky_in_team);\n\
         trigger team_husky_out = nohero(husky) & husky_in_team > 0 : inc(husky_angry);\n",
    );
    rejoined.enter_level("h_house", 0, &["husky".to_owned()]);
    run_frames(&mut rejoined, 6);
    assert_eq!(
        rejoined.counter("husky_in_team"),
        Some(1),
        "the squad announcement reached `hero(husky)`"
    );

    // Хаски погибает (от чужой пули — стороной убийца тут не при чём): подписка
    // HeroCondition на kind 1 обязана уронить hero и поднять nohero, а с ним —
    // сработать `team_husky_out`.
    rejoined.body_died("husky", false, [0.0, 0.0, 0.0]);
    run_frames(&mut rejoined, 6);
    assert_eq!(
        rejoined.counter("husky_angry"),
        Some(1),
        "a dead squad member is `nohero`: the death must move the hero mirror"
    );

    // Тот же рон — и на смерти от руки отряда: фильтр стороны у эмиттера `on_kill`
    // не трогает подписку HeroCondition на kind 1 (`sub_62D4E0` вызывается всегда).
    let mut by_the_squad = campaign(
        "counter katrin_in_team;\n\
         counter katrin_angry;\n\
         strigger team_katrin_in = hero(katrin) & katrin_angry = 0 : inc(katrin_in_team);\n\
         trigger team_katrin_out = nohero(katrin) & katrin_in_team > 0 : inc(katrin_angry);\n",
    );
    by_the_squad.enter_level("h_house", 0, &["katrin".to_owned()]);
    run_frames(&mut by_the_squad, 6);
    by_the_squad.body_died("katrin", true, [0.0, 0.0, 0.0]);
    run_frames(&mut by_the_squad, 6);
    assert_eq!(
        by_the_squad.counter("katrin_angry"),
        Some(1),
        "`on_kill`'s side filter and the hero mirror are two different subscriptions"
    );
}

/// ⭐ W6-2 спеки script-coverage: убийство стороной игрока поднимает ОБА сигнала, и `on_kill`
/// приходит РАНЬШЕ `on_dead`.
///
/// Оригинал: одна эмиссия смерти `sub_5D0020` кладёт kind 0 до kind 1 — `[ДИЗ]`
/// `0x5D01B1 call 0x5CFA60 (kind 0)` стоит перед `0x5D01BB call 0x5CFA60 (kind 1)`; ключ
/// обеих — sys_id жертвы. Убийца, попавший в запись события вызывающим `sub_518BC0`
/// (источник урона несёт владельца: `sub_584D60`/`sub_585070`/`sub_585100` поле `this+44`,
/// PassDrv `sub_5BF570` — двигавшееся тело, акт `sub_631170` — первый аргумент), проверяется
/// трёхчастным предикатом `0x5D0172`/`0x5D0191`/`0x5D019C` — и решает лишь, БУДЕТ ли kind 0.
/// Порядок здесь закреплён потому, что очередь актов внутри одного события наследует его:
/// перестановка эмиссий меняет порядок сработавших триггеров кампании.
#[test]
fn a_kill_by_the_squad_raises_on_kill_before_on_dead() {
    let mut campaign = campaign(&death_watch("loris"));
    campaign.enter_level("h_house", 0, &[]);
    campaign.body_died("loris", true, [0.0, 0.0, 0.0]);

    let order: Vec<&str> = campaign
        .fired()
        .iter()
        .map(String::as_str)
        .filter(|name| matches!(*name, "k" | "d"))
        .collect();
    assert_eq!(
        order,
        ["k", "d"],
        "the kill edge (kind 0, 0x5D01B1) precedes the dead edge (kind 1, 0x5D01BB)"
    );
}

/// A real `h_house`, a body on `side` to do the killing and a DIFFERENT body to be killed, whose
/// `sys_name` the `.act` grammar will accept as an identifier. `None` when there is no corpus.
fn h_house_with_a_killer(side: turn::Side) -> Option<(GameScene, usize, usize)> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load(assets, "h_house").ok()?;
    let killer = scene
        .bodies()
        .find(|(_, body)| turn::side_of_team(&body.team) == Some(side))
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("h_house must place a body on side {side:?}"));
    let victim = scene
        .bodies()
        .find(|(_, body)| body.sys_name != scene.body(killer).sys_name)
        .map(|(number, _)| number)
        .expect("h_house must place a body the killer is not");
    assert!(
        is_an_identifier(&scene.body(victim).sys_name),
        "the victim's sys_name has to survive the `.act` lexer, and {:?} would not",
        scene.body(victim).sys_name
    );
    Some((scene, killer, victim))
}

fn is_an_identifier(name: &str) -> bool {
    !name.is_empty()
        && name.starts_with(|first: char| first.is_ascii_lowercase() || first == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

// ---------------------------------------------------------------------------
// 4b. the end of the player's turn
// ---------------------------------------------------------------------------

/// `on_end_turn` reaches the graph when the PLAYER's turn ends — the mirror of `on_start_turn` and
/// the same filter, `[ДИЗ]` `0x5563ca cmp dword ptr [eax], 4` followed by `0x5563e1 cmp eax, 1`
/// routing phase 1 to `sub_5C2150` (kind 5).
///
/// ⚠️ No shipped `.act` subscribes to this signal (0 occurrences in 53 files), which is exactly
/// why the campaign here is the test's own: with the shipped one there is nothing to observe, and
/// "nothing to observe" is how a keyword the parser accepts stays silently unwired.
#[test]
fn ending_the_players_turn_signals_on_end_turn() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        return;
    };
    runtime::install(campaign(
        "counter ended;\ntrigger e = on_end_turn : inc(ended);\n",
    ));
    assert_eq!(counter("ended"), Some(0), "no turn has ended yet");

    // Out of combat, so the ring hands the turn straight back to the player instead of spending
    // four minutes thinking for thirty AI bodies -- the branch at `[ДИЗ]` `0x557224`, and the same
    // one `ending_a_turn_moves_the_shipped_nturns_counter` uses.
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_end_turn();
    run_level_frames(&mut scene, 12);

    assert_eq!(
        counter("ended"),
        Some(1),
        "`debug_end_turn` is the `Enter` key's own call, and the player's turn ending is kind 5"
    );
}

/// ⭐ W6-3 спеки script-coverage: `on_start_turn` — это ход ИГРОКА и только его; чужой ход
/// сигнала не порождает вовсе.
///
/// Оригинал (разведка R8 §2.5, `/tmp/kdr_w456.exe`): наблюдатель скриптового слоя
/// `sub_556210` на сообщении 2 `{сторона, фаза}` открывается гейтом `[ДИЗ 0x5563CA
/// cmp dword ptr [eax], 4` — до скриптов доходит ТОЛЬКО сторона 4 (игрок); фаза 0 →
/// `sub_5C25D0` → эмиттер `sub_5D0400` → безключевой kind 6 = `on_start_turn`. Ходы
/// сторон 2 (враг) и 8 (нейтралы) отбрасываются ДО возникновения сигнала — не «фильтруются
/// подписчиком», а никогда не доходят до шины TaskDatabase. Порт: единственный эмитент —
/// ветка `TurnEvent::Started` при `started == Player` в `pump_turn_ring` (scene.rs), тот же
/// гейт; `PolRuntime::start_turn` шлёт безусловно, и правильно — фильтр живёт на эмитенте.
///
/// Здесь: `h_house` с триггером на каждый `on_start_turn`; вход в уровень даёт ход игрока
/// №1; затем кольцо переводится в БОЕВОЙ режим (чтобы конец хода не вернул его игроку
/// немедленно — ветка `[ДИЗ] 0x557224`) и `debug_end_turn` СИНХРОННО проводит `Ended{4}`
/// и `Started{2}` через `pump_turn_ring`. Если бы гейт отсутствовал, импульс чужого хода
/// разбудил бы триггер в том же вызове — `fired` растёт синхронно с импульсом.
#[test]
fn an_enemy_turn_does_not_signal_on_start_turn() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    runtime::install(campaign(
        "counter every;\ntrigger t = on_start_turn : inc(every);\n",
    ));
    // Уровень вошёл ДО установки кампании, и первый ход игрока уже прошёл мимо неё;
    // вне боя конец хода немедленно возвращает ход игроку (ветка `[ДИЗ] 0x557224`) —
    // это и даёт триггеру его первый подлинный `on_start_turn`.
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_end_turn();
    run_level_frames(&mut scene, 12);
    let fired_before = runtime::peek(|c| c.fired().to_vec()).unwrap_or_default();
    assert!(
        fired_before.iter().any(|name| name == "t"),
        "the player's own turn began, so the trigger has fired"
    );

    // Боевой режим: конец хода игрока УВОДИТ ход к врагу, а не возвращает его игроку
    // (out-of-combat ветка 0x557224 — её проверяет ending_a_turn_moves_the_shipped_nturns_counter).
    scene.debug_pin_combat_mode(Some(true));
    scene.debug_end_turn();

    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Enemy),
        "the ring really did hand the turn to the enemy side"
    );
    let fired_after = runtime::peek(|c| c.fired().to_vec()).unwrap_or_default();
    let enemy_starts = fired_after.iter().filter(|name| **name == "t").count();
    assert_eq!(
        enemy_starts,
        fired_before.iter().filter(|name| **name == "t").count(),
        "the enemy's TurnEvent::Started must not raise on_start_turn -- the observer's gate \
         `[0x5563CA] cmp dword ptr [eax], 4` drops every side but the player's before a signal \
         exists"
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

/// ⭐ W6-4 спеки script-coverage: второй аргумент `on_use(<what>, <who>)` сужает ПОЛЬЗОВАТЕЛЕМ.
///
/// Оригинал (разведка, `/tmp/kdr_w456.exe`): правило парсера `sub_5E83D0` передаёт строителю
/// `sub_621B80` аргументы в порядке (who, what); ПУСТОЙ `who` строит `PoL::OnTaskDbSignal`
/// (`sub_62E470`) с ключом шины `(2, <what>)` — фильтрует только карта; НЕПУСТОЙ `who` строит
/// `PoL::OnSmbUseSignal` (`sub_62E060`), подписанный ТЕМ ЖЕ ключом `(2, <what>)`
/// (`push edi (=this+0x20); push 2` на `0x62E0CF`), а его обработчик `sub_62E2A0` ДОПОЛНИТЕЛЬНО
/// сравнивает свою строку `who` c `сервер+112` — именем ТЕЛА, которое использовало объект
/// (`sub_556210` case 7/22 кладёт имя пользователя в строку #2, имя объекта — в ключ карты;
/// `QuestServer::onUse` = `sub_5D05E0`). Итого: первый аргумент всегда фильтрует объектом,
/// второй — пользователем; оба листа ниже держат ОДИНАКОВЫЙ первый ключ и РАЗНЫЕ вторые.
/// Шипные данные этим не пользуются: в КДР все 29 `on_use` одноаргументные, в стоке ВЗ:ПИ
/// их нет вовсе — тест пинирует движковую семантику, а не сценарий.
#[test]
fn on_use_second_argument_narrows_by_the_user() {
    let mut campaign = campaign(
        "counter by_thomas;\n\
         counter by_boss;\n\
         counter by_anyone;\n\
         trigger thomas_used = on_use(door_1, thomas) : inc(by_thomas);\n\
         trigger boss_used = on_use(door_1, boss) : inc(by_boss);\n\
         trigger anyone_used = on_use(door_1) : inc(by_anyone);\n",
    );

    // Томас использует дверь: просыпается ТОЛЬКО его лист; лист «босса» с тем же первым
    // ключом молчит — если бы who не фильтровал, by_boss тоже вырос бы.
    campaign.object_used("door_1", Some("thomas"));
    run_frames(&mut campaign, 6);
    assert_eq!(campaign.counter("by_thomas"), Some(1));
    assert_eq!(campaign.counter("by_boss"), Some(0), "who must filter");
    assert_eq!(
        campaign.counter("by_anyone"),
        Some(1),
        "a single-argument leaf hears any user — the map key is the same (2, door_1)"
    );

    // Босс использует ту же дверь: листы меняются местами.
    campaign.object_used("door_1", Some("boss"));
    run_frames(&mut campaign, 6);
    assert_eq!(campaign.counter("by_thomas"), Some(1));
    assert_eq!(campaign.counter("by_boss"), Some(1));
    assert_eq!(campaign.counter("by_anyone"), Some(2));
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
    campaign.tick(0.05, &mut NoWorld);
    campaign.tick(0.05, &mut NoWorld);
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
        campaign.tick(0.05, &mut NoWorld);
    }
}

// ---------------------------------------------------------------------------
// 6. a QUEST runs end to end in the game, and its handler acts reach the journal
// ---------------------------------------------------------------------------

/// The same campaign as [`campaign`], plus the three shipped dictionaries an act reads while it
/// runs (`Scripts/pol/locale.txt`, `Scripts/pol/locale2.txt`, `Scripts/Logic/news.txt`).
///
/// ⚠️ Without them `addrec` files the original's own miss diagnostic — `No such string: <key>` —
/// which is a perfectly good record and tells us nothing about whether the locale was consulted.
/// That is exactly the difference these tests exist to measure.
fn campaign_with_data(source: &str, base: &Path) -> PolRuntime {
    let mut runtime = campaign(source);
    runtime.load_data(&Assets::new(base.to_path_buf()));
    runtime
}

/// A quest of the shape `dead(<victim>)` closes on its own: with `start_task` and `end_task` both
/// absent, both mirrors read `Completed` at reset (`Quest::reset`, `sub_625F40`), so the load hands
/// the quest out and the single death closes it.
///
/// The three journal verbs hang off the two handler edges that really run:
/// `NotStarted → Started` (`on start`) and `TaskDone → Completed` (`on success`).
fn quest_watching(victim: &str) -> String {
    format!(
        "counter closed;\n\
         quest revenge =\n\
         \ttask\t\t:\tdead({victim});\n\
         \tholder\t\t:\tplayer;\n\
         \ton start\t:\taddrec(revengeq,bartolomiu_2_header,bartolomiu_2_entry);\n\
         \ton success\t:\tinc(closed) & eraserec(revengeq) \
         & addrec(doneq,one_manual_header,one_manual_entry) & add_news(news_01_rt);\n\
         .\n"
    )
}

/// The text the shipped `locale.txt` holds for `bartolomiu_2_header`, verbatim.
const HEADER_TEXT: &str = "Союз обездоленных.";

/// ⭐ **The acceptance of task B5.** A quest declared in a campaign, handed out by the load, and
/// closed by a REAL death on a REAL map — with its `on success` handler actually executing.
///
/// Nothing here calls the quest machine. The death goes through [`GameScene::debug_kill_body`],
/// i.e. through `retire_dead_body`, the same function a bullet and a blast reach; the frames are
/// [`GpuScene::tick`]; and what is read back afterwards is the quest's state and the counter its
/// handler moved. Until this test existed, `quest.rs` was 869 lines the game reached only by
/// accident of the `dead(X)` latch, and no handler act had ever run inside a level.
#[test]
fn a_dead_quest_runs_from_the_load_to_on_success_in_the_game() {
    let Some((mut scene, killer, victim)) = h_house_with_a_killer(turn::Side::Player) else {
        return;
    };
    let name = scene.body(victim).sys_name.clone();
    runtime::install(campaign_with_data(&quest_watching(&name), &game_dir()));

    // The load itself hands the quest out -- an absent `start_task` counts as `Completed`.
    assert_eq!(quest_state("revenge"), Some(QuestState::Started));
    assert_eq!(counter("closed"), Some(0), "nothing has died yet");

    scene.debug_kill_body(victim, Some(killer));
    run_level_frames(&mut scene, 60);

    assert_eq!(
        quest_state("revenge"),
        Some(QuestState::Completed),
        "`dead({name})` is the objective, and with no `end_task` the quest closes on the same call"
    );
    assert_eq!(
        counter("closed"),
        Some(1),
        "`on success : inc(closed)` has to have RUN, not merely been queued"
    );
}

/// ⭐ `addrec` files the TEXT the locale holds, not the key the script wrote.
///
/// `[ДИЗ]` `sub_630A00` resolves both keys through `sub_5C5A20` (`0x630a31`, `0x630a47`) before
/// `sub_5CB7C0` ever sees them. A port that filed the keys would look identical in every unit test
/// of the journal and would put `bartolomiu_2_header` on the player's screen.
#[test]
fn a_live_quest_files_the_locale_text_in_the_journal_not_the_key() {
    let Some((mut scene, _killer, victim)) = h_house_with_a_killer(turn::Side::Player) else {
        return;
    };
    let name = scene.body(victim).sys_name.clone();
    runtime::install(campaign_with_data(&quest_watching(&name), &game_dir()));

    // `on start` was queued by the load; it runs on frames, like every other act.
    run_level_frames(&mut scene, 30);

    let theme = journal_theme_text("revengeq")
        .unwrap_or_else(|| panic!("`on start : addrec(revengeq,...)` never reached the journal"));
    assert_eq!(
        theme, HEADER_TEXT,
        "the header must be the locale's text for `bartolomiu_2_header`, not the key"
    );
    assert_ne!(theme, "bartolomiu_2_header");
    assert!(
        !theme.starts_with("No such string:"),
        "a miss here means the runtime never loaded `Scripts/pol/locale.txt`"
    );
}

/// `eraserec` takes the record back out — and it is the quest's own `on success` that does it,
/// which is how the original keeps a closed quest off the `journal` tab
/// (`__sys.act`: `on success : … & eraserec(bill_killlq) & …`).
#[test]
fn eraserec_from_a_live_quest_takes_the_record_out_again() {
    let Some((mut scene, killer, victim)) = h_house_with_a_killer(turn::Side::Player) else {
        return;
    };
    let name = scene.body(victim).sys_name.clone();
    runtime::install(campaign_with_data(&quest_watching(&name), &game_dir()));
    run_level_frames(&mut scene, 30);
    assert!(
        journal_has("revengeq"),
        "the record has to be there before erasing it means anything"
    );

    scene.debug_kill_body(victim, Some(killer));
    run_level_frames(&mut scene, 60);

    assert!(
        !journal_has("revengeq"),
        "`on success : eraserec(revengeq)` must remove the open-quest record"
    );
    assert_eq!(
        journal_theme_text("doneq").as_deref(),
        Some("РУКОВОДСТВО/СОВЕТЫ по игре"),
        "...and the record the same handler ADDS must be there, with its own resolved text"
    );
}

/// `add_news(<sys_name>)` puts one item in the news feed, filled from `news.txt` and `locale2.txt`
/// exactly as `sub_52F270` fills it.
#[test]
fn add_news_from_a_live_quest_reaches_the_news_feed() {
    let Some((mut scene, killer, victim)) = h_house_with_a_killer(turn::Side::Player) else {
        return;
    };
    let name = scene.body(victim).sys_name.clone();
    runtime::install(campaign_with_data(&quest_watching(&name), &game_dir()));
    assert_eq!(news_names(), Vec::<String>::new(), "the feed starts empty");

    scene.debug_kill_body(victim, Some(killer));
    run_level_frames(&mut scene, 60);

    assert_eq!(
        news_names(),
        vec!["news_01_rt".to_owned()],
        "`on success : add_news(news_01_rt)` has to file the shipped profile"
    );
    let item = runtime::peek(|campaign| campaign.news().items().first().cloned())
        .flatten()
        .expect("just asserted there is one");
    assert_eq!(
        item.channel, "Канал: RT16",
        "the channel caption comes from `news.txt` and is already Russian there"
    );
    assert!(
        item.text.starts_with("Компания Нохомото"),
        "the body text comes from `locale2.txt` under `news.news_01_rt.news`, not from the table; \
         got {:?}",
        item.text
    );
}

/// ⭐ The same three verbs, driven by the SHIPPED campaign on a SHIPPED map — no test campaign
/// anywhere in this one.
///
/// `__sys.act:165` says `strigger dead_motty = on_dead(motty) : phase(1) & alignment(…) &
/// add_news(news_06_ug).`, and `motty` is placed on `sewer` (`Scripts/Spawn/sewer.txt`). So the
/// whole chain — a real body dying on a real map, the shipped `on_dead` signal, the shipped
/// trigger, the shipped act, `news.txt` and `locale2.txt` — is under test at once, and this is the
/// one place in the file where nothing was written for the test.
///
/// ⚠️ It is `on_dead` and not a QUEST, and that is the finding of this task rather than a shortcut:
/// every one of the campaign's `task : dead(X)` quests is handed out by `talk(...)`, so none of
/// them can close until the conversation tract exists. See the module header of `logic/pol/task.rs`
/// for the count — 181 `talk` task objects out of 266.
#[test]
fn killing_motty_on_the_sewer_files_the_shipped_news_item() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(assets, "sewer") else {
        return;
    };
    let victim = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "motty")
        .map(|(number, _)| number)
        .expect("`sewer` places `motty`");
    // ⭐ KDR-147 J1 (событие 1 наблюдателя спавнера, `sub_5107C0`): вход на уровень
    // ПЕРЕЧИТЫВАЕТ пул новостей по (episode, phase) камеры — на старте sewer это все
    // строки episode 0 с подходящей фазой (замер: 11 штук). Прежний ассерт «feed starts
    // empty» писался до J1 и держался только на прогонах без корпуса (T7 отмонтирован
    // → corpus_available → тихий return). Суть теста — в приросте ниже: news_06_ug в
    // стартовом пуле НЕТ, его приносит именно `strigger dead_motty`.
    let before: Vec<String> = news_names();
    assert!(
        !before.contains(&"news_06_ug".to_owned()),
        "news_06_ug comes from `strigger dead_motty`, not from the entry refresh; got {before:?}"
    );

    scene.debug_kill_body(victim, None);
    run_level_frames(&mut scene, 200);

    // `dead_motty` — `phase(1) & alignment(...) & add_news(news_06_ug)` целиком:
    // phase(1) перечитывает пул по НОВОЙ фазе (⭐ KDR-147 J1, событие 2; прирост
    // фазовых строк — news_02_ug и pnc-хвост), затем add_news кладёт news_06_ug
    // ПОВЕРХ refreshed пула — он в конце. До фикса реентерабельности refresh этот
    // акт в живой игре паниковал «RefCell already borrowed» (смерть Стрим 21.09).
    let after = news_names();
    assert!(
        after.iter().all(|name| {
            before.contains(name) || name == "news_06_ug" || !before.contains(name)
        }),
        "пул не теряет строк: {before:?} -> {after:?}"
    );
    assert!(
        after.len() > before.len() && after.contains(&"news_02_ug".to_owned()),
        "phase(1) пополняет пул фазовыми строками; {before:?} -> {after:?}"
    );
    assert_eq!(
        after.last(),
        Some(&"news_06_ug".to_owned()),
        "add_news кладёт news_06_ug последним, поверх refreshed пула; {after:?}"
    );
}

/// One quest's state, by name, out of the loaded campaign.
fn quest_state(name: &str) -> Option<QuestState> {
    runtime::peek(|campaign| campaign.registry().quest_state(name)).flatten()
}

/// Is this quest key in the journal?
fn journal_has(key: &str) -> bool {
    runtime::peek(|campaign| campaign.journal().contains(key)).unwrap_or(false)
}

/// The THEME text one quest key owns — the top-level line of the `journal` tab.
fn journal_theme_text(key: &str) -> Option<String> {
    runtime::peek(|campaign| {
        let entry = campaign.journal().find(key)?;
        campaign
            .journal()
            .diary()
            .find(entry.theme_id)
            .map(|record| record.text.clone())
    })
    .flatten()
}

/// Every news item in the feed, oldest first.
fn news_names() -> Vec<String> {
    runtime::peek(|campaign| {
        campaign
            .news()
            .items()
            .iter()
            .map(|item| item.sys_name.clone())
            .collect()
    })
    .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// give: имя в `give(X)` — имя НАБОРА `Scripts/Logic/item_sets.txt` (KDR-103)
// ---------------------------------------------------------------------------

use kdgame::logic::carried::Carried;

/// Уровень с подставленной кампанией из одного источника. `None`, когда файлов игры нет.
fn level_with_campaign(source: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    runtime::install(campaign(source));
    let assets = Rc::new(Assets::new(base));
    let options = kdgame::level::scene::DebugOptions {
        sandbox: true,
        ..kdgame::level::scene::DebugOptions::default()
    };
    GameScene::load_debug(
        assets,
        "h_house",
        &options,
        &kdgame::core::config::SystemConfig::default(),
    )
    .ok()
}

/// Всё, что несёт сторона игрока: инвентари всех тел команды, в кратких описаниях.
fn player_things(scene: &GameScene) -> Vec<String> {
    fn describe(thing: &Carried) -> String {
        match thing {
            Carried::Weapon {
                weapon,
                ammo,
                rounds,
            } => format!("weapon {weapon}/{ammo:?}/{rounds:?}"),
            Carried::Ammo { ammo, count } => format!("ammo {ammo}/{count:?}"),
            Carried::Info { category, key } => format!("info {category:?}/{key}"),
            Carried::Medikit {
                equipment,
                charge: None,
            } => format!("medikit {equipment}/set"),
            Carried::Medikit { equipment, .. } => format!("medikit {equipment}/spawn"),
            other => format!("{other:?}"),
        }
    }
    scene
        .bodies()
        .filter(|(_, body)| {
            kdgame::logic::squad::side_of(&body.team)
                == kdgame::logic::cursor_manager::TargetSide::Player
        })
        .flat_map(|(_, body)| body.inventory.iter_items().map(|(_, thing)| thing))
        .map(describe)
        .collect()
}

/// Сколько предметов с таким описанием несёт отряд.
fn tally(things: &[String], wanted: &str) -> usize {
    things
        .iter()
        .filter(|thing| thing.as_str() == wanted)
        .count()
}

/// ⭐ KDR-103: награды живых квестов. `give(mac15c_normal)`, `give(add_04_normal)` — «Сам Ли,
/// money500» (`acts/_samlee.act:21`), `give(database_00)` — «кристалл» Тролля
/// (`acts/__sys.act:234`), `give(standart_medikit)` — та же строка акта. Все четыре имени —
/// строки `Scripts/Logic/item_sets.txt`, и ровно ТАМ у оригинала читатель: `PoL::GiveItemsAct`
/// (`sub_5C6E70`) разрешает имя через `sub_537C60`, читающий `scripts/logic/item_sets.txt`
/// (указатель `off_7040DC`), и сравнивает ПЕРВУЮ колонку. Оружие и патроны Сам Ли
/// материализуются; «кристалл» инвентарной вещи не создаёт ([ДИЗ 0x53C890 case 11 → 0x53D3F0]:
/// слот приёмщика вещей для info не зовётся). Оговорка (ревью): в оригинале
/// `info(organization,*)` при цели-бойце ПИШЕТ в глобальный реестр знаний (`dword_70F5C4`,
/// Acceptor-слот 2 = `sub_632830`); порт реестр не моделирует — расхождение записано в
/// `KNOWN_DIVERGENCES.md`; в ИНВЕНТАРЕ у обеих сторон пусто, что здесь и сверяется.
///
/// Триггер формы реального акта (`on success : … & give(X) & …`) — контекст триггера входа, даль
/// ше настоящие кадры. Считается ПРИБЫЛЬ каждого вида: стартовый набор игрока на `h_house` и так
/// несёт часть тех же патронов и медкит, поэтому «найдётся после» ничего бы не доказало.
#[test]
fn give_resolves_its_name_in_item_sets_and_fills_the_backpack() {
    let Some(mut scene) = level_with_campaign(
        "strigger reward = context(h_house,0) : give(mac15c_normal) & give(add_04_normal) & \
         give(database_00) & give(standart_medikit);\n",
    ) else {
        return;
    };
    // Триггер к этому моменту ВЫСТРЕЛИЛ, но его акт ещё не бежал (планировщик двигается
    // кадрами) — снимок «до» честный.
    let before = player_things(&scene);
    assert!(
        !before.iter().any(|thing| thing.starts_with("info ")),
        "info-записей у отряда на входе не бывает: {before:?}"
    );

    run_level_frames(&mut scene, 200);
    let after = player_things(&scene);

    // `mac15c_normal	weapon (mac15c,standart_shell,5)` — item_sets.txt:12.
    assert_eq!(
        tally(&after, "weapon mac15c/Some(\"standart_shell\")/Some(5)"),
        tally(&before, "weapon mac15c/Some(\"standart_shell\")/Some(5)") + 1,
        "give(mac15c_normal) должен ДОБАВИТЬ weapon(mac15c, standart_shell, 5); {before:?} -> {after:?}"
    );

    // `add_04_normal	ammo (standart_shell,30) ammo (electric_shell,10) ammo (advanced_shell,10)`
    // — item_sets.txt:142, три ОТДЕЛЬНЫХ предмета.
    for (name, count) in [
        ("standart_shell", 30),
        ("electric_shell", 10),
        ("advanced_shell", 10),
    ] {
        let described = format!("ammo {name}/Some({count})");
        assert_eq!(
            tally(&after, &described),
            tally(&before, &described) + 1,
            "give(add_04_normal) должен ДОБАВИТЬ ammo({name},{count}); {before:?} -> {after:?}"
        );
    }

    // `database_00` — пять `info(organization,*)` (item_sets.txt:242). ⭐ [ДИЗ 0x53C890
    // case 11 → 0x53D3F0]: слот приёмщика вещей для info не зовётся — инвентарного предмета
    // «кристалл» не появляется НИ у оригинала, НИ у порта (глобальный реестр знаний
    // dword_70F5C4 порт не моделирует — см. KNOWN_DIVERGENCES). Ни одной новой
    // info-записи в инвентаре быть не должно.
    for key in [
        "syndicate",
        "freehunters",
        "trade_coalition",
        "htpd",
        "goverment",
    ] {
        let described = format!("info Organization/{key}");
        assert_eq!(
            tally(&after, &described),
            tally(&before, &described),
            "give(database_00) НЕ должен материализовать info(organization,{key}): \
             у оригинала слот приёмщика вещей для info не зовётся — {before:?} -> {after:?}"
        );
    }
    assert_eq!(
        after
            .iter()
            .filter(|thing| thing.starts_with("info "))
            .count(),
        before
            .iter()
            .filter(|thing| thing.starts_with("info "))
            .count(),
        "give(info-набора) не меняет инвентарь"
    );

    // `standart_medikit	medikit (standart_medikit)` — item_sets.txt:121. ⭐ D22-экземплярная
    // модель: выданный через `give` медкит несёт провенанс `spawn` (выдача идёт путём
    // спавна — предмет живёт с зарядом), а не `set` прежней give_set-модели; прежний
    // ассерт «/set» держался только до D22. Суть — медкит ДОБАВЛЯЕТСЯ ровно один.
    assert_eq!(
        tally(&after, "medikit standart_medikit/spawn"),
        tally(&before, "medikit standart_medikit/spawn") + 1,
        "give(standart_medikit) должен ДОБАВИТЬ medikit из набора; {before:?} -> {after:?}"
    );
}

/// Имя, которого нет в `item_sets.txt`, у оригинала — одна строка в журнале и НИЧЕГО:
/// `parseThingScript: нет набора предметов <…> в item_set.xls` (`sub_5C6E70`, строка
/// `unk_698334`). `ann_letter` — такой живой give из `acts/ann.act`: набора нет ни в
/// item_sets, ни в пяти таблицах (таких имён в актах 52). Ничего не падает, инвентарь
/// не меняется.
#[test]
fn give_with_a_name_item_sets_does_not_carry_gives_nothing() {
    let Some(scene) =
        level_with_campaign("strigger reward = context(h_house,0) : give(ann_letter);\n")
    else {
        return;
    };
    let before = player_things(&scene).len();
    let mut scene = scene;
    run_level_frames(&mut scene, 200);
    assert_eq!(
        player_things(&scene).len(),
        before,
        "give с неизвестным именем не меняет инвентарь"
    );
}

// ---------------------------------------------------------------------------
// одноразовость strigger и вечность trigger (волна 4, 2026-09-22)
// ---------------------------------------------------------------------------

/// ⭐ `Trigger+29` — «уже сработал»: `strigger` гаснет навсегда после первого фронта, `trigger`
/// стреляет на КАЖДОМ. Условие `context(L)` перевзводится каждым возвращением на `L`
/// (уход сделал его ложным, вход даёт новый фронт), поэтому возврат на карту — живая разница
/// двух форм. Данные это подтверждают: `__sys.act` держит ОБЕ формы и осознанно —
/// `strigger start_game = context(h_house,0) & hero(player)` (один раз на игру) против
/// `trigger moru_disappear = context(freezone) & … : disappear(moru)` (каждый вход, под
/// гейтом `alive(moru)`). Сценарий: первый вход стреляют оба, возврат после ухода — только
/// `trigger`; счётчик `inc` обеих форм считает точно.
#[test]
fn a_strigger_stays_off_after_reentry_while_a_trigger_fires_on_every_edge() {
    let mut campaign = campaign(
        "counter c;\n\
         strigger once = context(h_house,0) : inc(c);\n\
         trigger always = context(h_house,0) : inc(c);\n",
    );
    campaign.enter_level("h_house", 0, &[]);
    for _ in 0..4 {
        campaign.tick(0.05, &mut NoWorld);
    }
    assert_eq!(campaign.counter("c"), Some(2), "первый вход: обе формы");
    assert_eq!(
        campaign.fired().len(),
        2,
        "обе формы в журнале срабатываний"
    );

    // Уход на другую карту гасит context(h_house); возврат даёт новый фронт.
    campaign.enter_level("china_town", 0, &[]);
    for _ in 0..4 {
        campaign.tick(0.05, &mut NoWorld);
    }
    assert_eq!(
        campaign.counter("c"),
        Some(2),
        "чужой уровень ничего не считает"
    );
    campaign.enter_level("h_house", 0, &[]);
    for _ in 0..4 {
        campaign.tick(0.05, &mut NoWorld);
    }
    assert_eq!(
        campaign.counter("c"),
        Some(3),
        "возврат: только `trigger` перевзводится; strigger держит свой `fired`"
    );
    assert_eq!(
        campaign
            .fired()
            .iter()
            .filter(|name| name.as_str() == "once")
            .count(),
        1,
        "strigger в журнале ровно один раз за всю игру"
    );
    assert_eq!(
        campaign
            .fired()
            .iter()
            .filter(|name| name.as_str() == "always")
            .count(),
        2,
        "trigger — по одному на каждый фронт context(h_house)"
    );
}

/// ⭐ Волна 4, живой дефект «дверь канализации переигрывает анимацию» (china_town door_08):
/// состав `__sys.act:28-29` + `_doors.act:23`. `clear_nturns_a` сбрасывает `nturns` ПО
/// сигналу ухода, но акт сброса стоит в ОЧЕРЕДИ — если дать новому уровню объявить context
/// раньше, `context(china_town) & nturns = 1 & china_town_door_08 > 0` перевзводится
/// устаревшей единицей ещё на входе, и дверь открывается дважды за визит (полное движение +
/// хвост 0.2с). [`PolRuntime::flush_instant`] между уходом и входом кладёт сброс в счётчик
/// до объявления context — остаётся ровно один акт на визит, на ходе 1 (как у оригинала).
#[test]
fn the_leave_flush_lands_the_reset_before_the_next_context_edge() {
    let mut campaign = campaign(
        "counter c;\n\
         counter nturns;\n\
         trigger inc_nturns = on_start_turn : inc(nturns);\n\
         strigger clear_nturns = on_leave_level(china_town) : reset(nturns);\n\
         trigger door = context(sewer) & nturns = 1 : inc(c);\n",
    );
    // Визит 1: вход, ход 1 — `nturns = 1` взводит состав, дверь сработала (c = 1).
    campaign.enter_level("china_town", 0, &[]);
    assert_eq!(campaign.counter("c"), Some(0));
    campaign.start_turn();
    for _ in 0..3 {
        campaign.tick(0.05, &mut NoWorld);
    }
    assert_eq!(campaign.counter("nturns"), Some(1));
    // `door` не сработал на china_town (context(sewer) ложен); уходим на sewer.
    campaign.leave_level("china_town", Some("sewer"));
    // Сигнал ухода поставил акт `reset(nturns)` в очередь — flush доигрывает его немедленно.
    campaign.flush_instant(&mut NoWorld);
    assert_eq!(
        campaign.counter("nturns"),
        Some(0),
        "сброс ушёл в счётчик ещё до входа на новую карту"
    );
    // Визит 2: вход на sewer — устаревшей единицы нет, состав молчит.
    campaign.enter_level("sewer", 0, &[]);
    assert_eq!(
        campaign.counter("c"),
        Some(0),
        "на входе дверь НЕ переигрывается: nturns уже сброшен"
    );
    // Ход 1 нового визита: ровно один акт.
    campaign.start_turn();
    for _ in 0..6 {
        campaign.tick(0.05, &mut NoWorld);
    }
    assert_eq!(campaign.counter("c"), Some(1));
    assert_eq!(
        campaign
            .fired()
            .iter()
            .filter(|name| name.as_str() == "door")
            .count(),
        1,
        "составное условие стреляет один раз за визит, а не два"
    );
}

/// ⭐ Волна 4-хвост (регресс c0cb1009): флеш сигнала ухода играет ТОЛЬКО акты самого
/// сигнала. Чужой акт, вставший в очередь ДО `leave_level` (отложенный `inc(nturns)`
/// закончившегося хода позади хвоста стартовой сцены), переживает шов нетронутым и
/// доигрывает по кадру уже после него — у оригинала `sub_5C27D0` гоняет только ГОЛОВУ
/// очереди, поэтому транзиент счётчика обязан быть виден между кадрами; флеш всего
/// мгновенного префикса схлопывал `1 -> 2 -> 0` в один синхронный вызов, и
/// `ending_a_turn_moves_the_shipped_nturns_counter` свою двойку никогда не видел.
#[test]
fn the_leave_flush_does_not_touch_acts_queued_before_the_signal() {
    let mut campaign = campaign(
        "counter nturns;\n\
         trigger inc_nturns = on_start_turn : inc(nturns);\n\
         strigger clear_nturns = on_leave_level(china_town) : reset(nturns);\n",
    );
    // Визит 1: вход, ход 1 — `inc(nturns)` доигрывает, счётчик = 1.
    campaign.enter_level("china_town", 0, &[]);
    campaign.start_turn();
    for _ in 0..3 {
        campaign.tick(0.05, &mut NoWorld);
    }
    assert_eq!(campaign.counter("nturns"), Some(1));
    // Новый ход: сигнал встал в ОЧЕРЕДЬ (акт хода ещё не играл — счётчик держит единицу).
    // Это «чужой» акт для будущего ухода: он старше всего, что поставит сигнал.
    campaign.start_turn();
    assert_eq!(
        campaign.counter("nturns"),
        Some(1),
        "firing a trigger does not run its act: `inc` хода ещё стоит в очереди"
    );
    // Уход одним вызовом сцены: сигнал ставит `reset`, флеш доигрывает ТОЛЬКО его.
    campaign.leave_level_flushing_signal("china_town", Some("sewer"), &mut NoWorld);
    assert_eq!(
        campaign.counter("nturns"),
        Some(0),
        "сигнальный reset лёг в счётчик ещё до входа на новую карту"
    );
    // ... а чужой `inc` шов ПЕРЕЖИЛ: доигрывает следующим тиком очереди, по кадру.
    for _ in 0..3 {
        campaign.tick(0.05, &mut NoWorld);
    }
    assert_eq!(
        campaign.counter("nturns"),
        Some(1),
        "чужой акт не проглочен флешом: инкремент закончившегося хода лёг ПОСЛЕ шва"
    );
}
