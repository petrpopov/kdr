//! ⭐ **Task D3: `sscene(...)` is a MODE the running level really enters.**
//!
//! Recon: `docs/audit/recon-script-04-acts.md` §Q7 plus the disassembly this task added, all of
//! which is written down on [`kdgame::logic::script_scene`].
//!
//! # Why these tests are shaped the way they are
//!
//! `docs/REGLAMENT.md` §6 defect №1 — «written, proved, never called». So **no test in this file
//! calls a `ScriptWorld` method, a `ScriptSceneMode` method or an act method to make something
//! happen.** Every one of them installs a campaign, loads a REAL level, runs REAL frames of
//! [`GpuScene::tick`] — the same call the window loop makes — and then asks the scene what it
//! became. The mode is reached the only way the game can reach it: through the verb.
//!
//! The acceptance case is the shipped one: the `sscene(...)` chain is **read out of
//! `Scripts/acts/_bartolomiu.act`** at run time rather than retyped, so it cannot drift from the
//! data.
//!
//! Every test skips silently when the game directory is not mounted, like every other test of this
//! crate that reads shipped data.

use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::script_scene::SCENE_ANISPEED;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// How many 50 ms frames a test will wait for a scene to end before it calls that a failure. The
/// shipped chain below is about 5.5 s of game time, so this is a wide margin and not a threshold
/// anything is measured against.
const FRAME_LIMIT: usize = 600;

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

/// A campaign of exactly the declarations one test needs — the shipped files are not loaded at all.
fn install_campaign(source: &str) {
    runtime::install(PolRuntime::from_sources(vec![(
        "d3.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
}

/// `h_house` with a campaign already installed, or `None` when the data is not mounted.
fn level(source: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    install_campaign(source);
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_house").ok()
}

/// One REAL frame of the level: [`GpuScene::tick`], the same call the window loop makes.
fn frame(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(50), &mut ctx);
}

/// Закрыть окно реплики, если оно открыто, — тем же событием ввода, что и живой игрок.
///
/// ⭐ **E1 сделала это обязательным.** Шипнутая сцена `_bartolomiu.act` содержит две реплики, и
/// каждая из них теперь ЖДЁТ нажатия: `PoL::SayAct::update` не возвращается, пока открыто
/// модальное окно, а очередь актов стоит на реентрантном замке. Без этого шага сцена не кончилась
/// бы никогда — что и есть доказательство, что окно работает.
fn dismiss_line(scene: &mut GameScene) {
    if scene.say_line().is_none() {
        return;
    }
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::Key {
            code: KeyCode::Space,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
}

/// Run frames until `stop` answers `true`, or until [`FRAME_LIMIT`]. Answers how many ran.
fn run_until(scene: &mut GameScene, stop: impl Fn(&GameScene) -> bool) -> usize {
    for count in 0..FRAME_LIMIT {
        if stop(scene) {
            return count;
        }
        frame(scene);
        dismiss_line(scene);
    }
    FRAME_LIMIT
}

/// The `sscene(...)` call of `_bartolomiu.act`, quest `bartolomiu_1`, field `on start`, taken out
/// of the shipped file by matching brackets — so the test runs the campaign's own text and not a
/// paraphrase of it.
///
/// `[ДАН]` the line is
/// `on start : sscene(camfocus(bartolomiu) & wait(1) & say(...) & (walk(...) | camfollow(player))
/// & wait(1) & say(...) & wait(3) & runz(...) | camfollow(player)) & addrec(...) &
/// level(china_town);` — and only the `sscene(...)` half is taken, because the `level(china_town)`
/// behind it would swap the map out from under the measurement.
fn shipped_scene_chain(base: &Path) -> Option<String> {
    let path = base.join("Data_unpacked/kdr_scripts/Scripts/acts/_bartolomiu.act");
    let text = std::fs::read_to_string(path).ok()?;
    let quest = text.split("quest bartolomiu_1 =").nth(1)?;
    let quest = quest.split("\n.").next()?;
    let start = quest.lines().find(|line| line.contains("on start"))?;
    let at = start.find("sscene(")?;
    let tail = &start[at..];
    let mut depth = 0usize;
    for (index, byte) in tail.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(tail[..=index].to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 1. ⭐ the acceptance: the shipped scene turns the mode on and off by itself
// ---------------------------------------------------------------------------

/// ⭐ **The campaign's own `sscene(...)` really puts the level into the cutscene mode and really
/// takes it out again.**
///
/// Nothing here calls a mode method. A `strigger` on `context(h_house,0)` carries the shipped
/// chain; the level is loaded and frames are run; the scene is watched turning the mode on, and
/// then off when the inner act finishes.
///
/// What is measured, and why each half matters:
///
/// * the counter `dword_711688` goes `0 -> 1 -> 0` — the mode is entered once and left once;
/// * `game.anispeed` is `2.0` throughout (`0x634CFC`) and the player's own value afterwards
///   (`0x635380`) — the one effect of the mode a player feels rather than sees;
/// * the two curtains exist while it runs and are gone afterwards (`sub_465E40` / `sub_464790`);
/// * the HUD is hidden while it runs and is back afterwards, by name.
#[test]
fn the_shipped_bartolomiu_scene_turns_the_cutscene_mode_on_and_off() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    let Some(chain) = shipped_scene_chain(&base) else {
        eprintln!("skip: _bartolomiu.act holds no sscene(...) on `bartolomiu_1 / on start`");
        return;
    };
    assert!(
        chain.contains("camfollow(player)") && chain.contains("wait(3)"),
        "the chain taken from the file does not look like the shipped one: {chain}"
    );
    let Some(mut scene) = level(&format!(
        "strigger d3_scene = context(h_house,0) : {chain}.\n"
    )) else {
        return;
    };

    let idle_anispeed = scene.debug_anispeed();
    assert_eq!(scene.debug_scene_depth(), 0, "no cutscene at level entry");
    assert_eq!(scene.debug_scene_curtains(), None);

    // ...the trigger fires on the first frames, and the mode comes on by itself.
    let started = run_until(&mut scene, |scene| scene.debug_scene_depth() > 0);
    assert!(
        started < FRAME_LIMIT,
        "`sscene(...)` never turned the mode on"
    );
    assert_eq!(
        scene.debug_scene_depth(),
        1,
        "the chain nests no second scene, so exactly one lock is alive"
    );
    assert_eq!(
        scene.debug_anispeed(),
        SCENE_ANISPEED,
        "a cutscene plays at anispeed 2.0 whatever the slider says"
    );
    assert!(
        scene.debug_scene_curtains().is_some(),
        "the two black bars must be up while the scene runs"
    );
    // The HUD's own rows are down. `metal` is `GameScreen.txt`'s backdrop -- the one row that is
    // always there -- so it is the honest thing to ask about.
    assert_eq!(
        scene.debug_hud_row_visible("metal"),
        Some(false),
        "every child of `GameScreen` bar `DialogScreen` is switched off"
    );

    // ...and it goes off by itself when the inner act finishes.
    let ran = run_until(&mut scene, |scene| scene.debug_scene_depth() == 0);
    assert!(
        ran < FRAME_LIMIT,
        "the scene never ended: the inner act must finish and drop the lock"
    );
    assert_eq!(scene.debug_scene_curtains(), None, "the curtains come down");
    assert_eq!(
        scene.debug_anispeed(),
        idle_anispeed,
        "the player's own anispeed comes back"
    );
    assert_eq!(
        scene.debug_hud_row_visible("metal"),
        Some(true),
        "the HUD comes back"
    );
}

// ---------------------------------------------------------------------------
// 2. the nesting counter
// ---------------------------------------------------------------------------

/// ⭐ **Nested `sscene` is ONE mode: entered once, left once.**
///
/// `dword_711688` is why (`sub_634B80` enters only on `0 -> 1`, `sub_634BB0` leaves only on
/// `1 -> 0`). Without the counter the inner scene's exit would put the HUD back in the middle of
/// the outer one and the curtains would come down early.
///
/// Measured on a real level, through the verb: the depth is watched reaching **2**, then falling
/// to 1 with the curtains still up and the HUD still down, and only then to 0.
#[test]
fn a_nested_scene_does_not_end_the_outer_one() {
    let Some(mut scene) = level(
        "strigger d3_nested = context(h_house,0) : sscene(wait(1) & sscene(wait(1)) & wait(1)).\n",
    ) else {
        return;
    };

    let mut seen_two = false;
    let mut ones_after_two = 0usize;
    for _ in 0..FRAME_LIMIT {
        frame(&mut scene);
        match scene.debug_scene_depth() {
            2 => {
                seen_two = true;
                assert!(scene.debug_scene_curtains().is_some());
            }
            1 if seen_two => {
                ones_after_two += 1;
                assert!(
                    scene.debug_scene_curtains().is_some(),
                    "the inner lock must not take the curtains down"
                );
                assert_eq!(
                    scene.debug_hud_row_visible("metal"),
                    Some(false),
                    "...nor put the HUD back"
                );
                assert_eq!(
                    scene.debug_anispeed(),
                    SCENE_ANISPEED,
                    "...nor restore anispeed"
                );
            }
            0 if seen_two => break,
            _ => {}
        }
    }
    assert!(seen_two, "the inner `sscene` never raised the counter to 2");
    assert!(
        ones_after_two > 0,
        "the outer scene must outlive the inner one by at least a frame"
    );
    assert_eq!(scene.debug_scene_depth(), 0, "and then end");
    assert_eq!(scene.debug_scene_curtains(), None);
    assert_eq!(scene.debug_hud_row_visible("metal"), Some(true));
}

// ---------------------------------------------------------------------------
// 3. the level keeps running under the curtains
// ---------------------------------------------------------------------------

/// ⭐ **A cutscene does NOT pause the level.** §Q7: the clock keeps going (otherwise `wait` could
/// not tick), bodies keep walking, `dt` keeps flowing. The in-game menu's pause is a different
/// mechanism and must not be confused with this one.
///
/// Two things are measured at once, and together they are the claim:
///
/// * the level's own clock advances while the mode is on;
/// * a `wait(1)` INSIDE the scene really counts down — proved by what follows it happening.
///   `disappear(controller)` is the shipped `h_house` call that takes bodies off the map
///   (`recon-script-09` §6.2 counts them), so «the act after the wait ran» is visible in the
///   population and not just in a log.
#[test]
fn the_level_keeps_ticking_while_a_cutscene_runs() {
    let Some(mut scene) = level(
        "strigger d3_alive = context(h_house,0) : sscene(wait(1) & disappear(controller)).\n",
    ) else {
        return;
    };
    let standing = |scene: &GameScene| {
        scene
            .population_placements()
            .iter()
            .filter(|placement| !placement.is_gone())
            .count()
    };

    let before = standing(&scene);
    let started = run_until(&mut scene, |scene| scene.debug_scene_depth() > 0);
    assert!(started < FRAME_LIMIT, "the mode never came on");

    let clock_at_start = scene.clock_seconds();
    assert_eq!(
        standing(&scene),
        before,
        "the wait has not run out yet, so nobody has disappeared"
    );
    for _ in 0..4 {
        frame(&mut scene);
    }
    assert!(
        scene.clock_seconds() > clock_at_start,
        "the level clock must keep going under the curtains: {} vs {clock_at_start}",
        scene.clock_seconds()
    );
    assert!(
        scene.debug_scene_depth() > 0,
        "four frames is 0.2 s and the wait is 1 s, so the scene is still on"
    );

    // ...and once the second of `wait(1)` is out, the act behind it fires -- inside the scene.
    //
    // ⚠️ The depth is read BEFORE each frame, not after: `SceneAct::update` finishes the inner act
    // and drops the lock in the SAME call (`0x634320`), so the frame `disappear` runs on is also
    // the frame the mode ends on. Polling afterwards would see `0` and say nothing.
    let mut depth_before = 0;
    let mut fired = false;
    for _ in 0..FRAME_LIMIT {
        depth_before = scene.debug_scene_depth();
        frame(&mut scene);
        if standing(&scene) < before {
            fired = true;
            break;
        }
    }
    assert!(
        fired,
        "`wait(1)` inside a cutscene never ticked down: the level would be frozen"
    );
    assert!(
        depth_before > 0,
        "`disappear` sits INSIDE the scene, so the mode was still on the frame it fired"
    );
    let elapsed = scene.clock_seconds() - clock_at_start;
    assert!(
        (0.9..2.0).contains(&elapsed),
        "the wait must last about its own second, not zero and not forever: {elapsed}"
    );

    let ran = run_until(&mut scene, |scene| scene.debug_scene_depth() == 0);
    assert!(ran < FRAME_LIMIT, "the scene never ended");
}

// ---------------------------------------------------------------------------
// 4. the restore is by name and by value
// ---------------------------------------------------------------------------

/// ⭐ **The HUD goes down for the scene and comes back by NAME.**
///
/// The enter pushes each child's name and its two bits (`0x634DFD` onwards); the exit looks each
/// name up again and writes the saved bit back (`0x635233..0x635376`). What is measured on the real level is
/// that both halves reach a real `GameScreen.txt`: three named rows are down inside the scene and
/// up again after it.
///
/// ⚠️ The other half of «by name» — a row that was ALREADY hidden staying hidden — cannot be set up
/// here without pinning a widget from outside, which no seam of this port allows and which would
/// anyway be measuring the test's own poke. It is proved instead where the state can be arranged
/// honestly: `logic::script_scene`'s `a_row_that_was_already_hidden_is_still_hidden_afterwards`.
#[test]
fn the_hud_goes_down_for_the_scene_and_comes_back_by_name() {
    let Some(mut scene) = level("strigger d3_rows = context(h_house,0) : sscene(wait(1)).\n")
    else {
        return;
    };
    // Nothing is pinned yet: read what the level's own HUD says about two rows, one of which the
    // shipped sheet leaves invisible.
    let Some(metal) = scene.debug_hud_row_visible("metal") else {
        eprintln!("skip: this level has no interface");
        return;
    };
    assert!(metal, "`metal` is `GameScreen.txt`'s backdrop and is up");

    let started = run_until(&mut scene, |scene| scene.debug_scene_depth() > 0);
    assert!(started < FRAME_LIMIT, "the mode never came on");
    // EVERY row is down while the scene runs -- that is the enter loop.
    for name in ["metal", "run", "endturn"] {
        assert_eq!(
            scene.debug_hud_row_visible(name),
            Some(false),
            "{name} must be down inside a cutscene"
        );
    }

    let ran = run_until(&mut scene, |scene| scene.debug_scene_depth() == 0);
    assert!(ran < FRAME_LIMIT, "the scene never ended");
    for name in ["metal", "run", "endturn"] {
        assert_eq!(
            scene.debug_hud_row_visible(name),
            Some(true),
            "{name} must be back after the cutscene"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. the curtains are measured against the device
// ---------------------------------------------------------------------------

/// The two bars are 15% of the screen's height each, full width, flush to the top and the bottom
/// edge — `0x68775C` = `0.15f`, `sub_474E50`. The arithmetic itself has a unit test of its own in
/// `logic::script_scene`; what is measured HERE is that the numbers reach the running level, at the
/// size the level is being drawn at.
#[test]
fn the_curtains_the_running_level_puts_up_are_fifteen_percent_bars() {
    let Some(mut scene) = level("strigger d3_bars = context(h_house,0) : sscene(wait(2)).\n")
    else {
        return;
    };
    let started = run_until(&mut scene, |scene| scene.debug_scene_depth() > 0);
    assert!(started < FRAME_LIMIT, "the mode never came on");

    let (top, bottom) = scene.debug_scene_curtains().expect("the curtains");
    let (left, up, right, down) = top;
    assert_eq!((left, up), (0, 0), "the top bar starts at the corner");
    let height = bottom.3;
    let bar = (height as f32 * 0.15) as i32;
    assert_eq!(down, bar, "the top bar is 15% of the screen's height");
    assert_eq!(
        bottom,
        (0, height - bar, right, height),
        "and the bottom one is the same bar flush to the bottom edge"
    );
    assert!(right > 0 && height > 0, "the device has a size: {top:?}");
}
