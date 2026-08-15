//! ⭐ M8 block 9, the WIRING gate: the hidden-movement curtain really goes up when a computer
//! side's turn begins, and really comes down when the turn returns to the player.
//!
//! `docs/06-spec-driven-porting.md` exists because five modules of this port were written, proven
//! against golden tables and never called. A unit test of `FormMgr` cannot see that: it drives the
//! manager itself. So this one drives `GpuScene::tick` — the per-frame call the running game makes
//! — over a real level, and asserts on the state the RING left behind.
//!
//! No GPU is touched. `GameScene::tick` is the turn driver's own home (`GameScene::pump_turn_ring`
//! is called from it); `render` is where the pixels are, and `tests/gpu_smoke.rs` covers the
//! `Clear` half separately.

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::hidden_movement_screen::Form;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// `bar` is the level every M8 capture in this milestone used: it has an enemy side (four
/// `patrol_drone`s) and a civilian one, so both halves of the backdrop set are reachable.
const LEVEL: &str = "bar";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn scene() -> Option<GameScene> {
    if !game_dir()
        .join("Data_unpacked/kdr_maps/Maps")
        .join(format!("{LEVEL}.mllev"))
        .exists()
    {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            game_dir().display()
        );
        return None;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    Some(
        GameScene::load_debug(
            assets,
            LEVEL,
            &DebugOptions::default(),
            &SystemConfig::default(),
        )
        .expect("bar must load"),
    )
}

#[test]
fn the_curtain_rises_on_the_ai_turn_and_falls_when_the_player_gets_it_back() {
    let Some(mut scene) = scene() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let frame = |scene: &mut GameScene| {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(16), &mut ctx);
    };

    // The curtain must have loaded at all, or every assertion below would pass vacuously.
    let curtain = scene
        .forms()
        .screen()
        .expect("HiddenMovementScreen.txt loaded");
    assert_eq!(curtain.full_width(), 453, "the shipped wrapper");
    assert_eq!(curtain.half(), 6, "twelve backdrops, split in two");

    // The load pumped the driver's sentinel frame, which starts the PLAYER's turn: `enter_game`.
    assert_eq!(scene.forms().current(), Form::Game);
    assert!(!scene.hidden_movement_curtain_up());
    assert_eq!(scene.current_screen(), None);

    // ⭐ `PLAN.md` A5: with the shipped checkbox defaults every AI move is WATCHED, and a watched
    // activity takes the curtain down through `CameraDeviceImp` slot 3 (`sub_54F3C0`) -- which is
    // the whole point of it. This half of the test is about the curtain machinery itself, so the
    // checkbox word is cleared first and the takes are pinned separately at the bottom.
    scene.debug_set_hidden_movement(0);

    // ...and the player hands it over, exactly as the `N` key does.
    //
    // Pinned IN COMBAT first: out of combat `sub_557150`'s own branch gives the player's turn
    // straight back to the player and the ring never reaches another side at all
    // (`crate::logic::turn_ring`'s module doc). `bar` starts out of combat because the player's
    // side has no bodies on it, which is a property of the map and not of this block.
    scene.debug_pin_combat_mode(Some(true));
    scene.debug_end_turn();
    frame(&mut scene);

    assert_eq!(
        scene.forms().current(),
        Form::HiddenMovement,
        "`FormMgr::enter_hm` (`sub_550550`) must have run off `TurnEvent::Started`"
    );
    assert!(scene.hidden_movement_curtain_up());
    assert_eq!(
        scene.current_screen(),
        Some("HiddenMovementScreen"),
        "`Screens::show(8)` (`sub_4816D0`) must have run inside `HMForm::on_enter`"
    );
    // The side that took the turn picked its own half of the backdrop set.
    let backdrop = scene
        .forms()
        .screen()
        .and_then(kdgame::logic::hidden_movement_screen::HiddenMovementScreen::backdrop_state)
        .expect("a backdrop is showing");
    assert!(backdrop < 12, "index {backdrop} is inside the loaded set");

    // ⭐ `Esc` must NOT take it down -- nothing in the original can.
    assert!(scene.hidden_movement_curtain_up());

    // Run the turn out. The bar is driven every frame by `FormMgr::set_progress` (`sub_5511D0`)
    // off the ring's own quotient, so its width is never wider than the wrapper and never negative.
    let mut frames = 0usize;
    let mut widest = 0i32;
    while scene.forms().current() == Form::HiddenMovement && frames < 4000 {
        frame(&mut scene);
        frames += 1;
        let (left, _, right, _) = scene.forms().screen().expect("screen").bar_clip();
        assert_eq!(left, 172, "the bar's left edge never moves");
        assert!(
            (172..=625).contains(&right),
            "frame {frames}: the bar left its wrapper at {right}"
        );
        widest = widest.max(right - left);
    }
    assert!(frames > 0);
    assert!(
        frames < 4000,
        "the AI side never finished its turn in 4000 frames"
    );
    assert!(
        widest > 0,
        "the bar never moved at all -- `set_progress` is not wired"
    );

    // ...and the turn coming back to the player takes it down again (`sub_550490`).
    assert_eq!(scene.forms().current(), Form::Game);
    assert!(!scene.hidden_movement_curtain_up());
    assert_eq!(scene.current_screen(), None);
}

/// ⭐ `PLAN.md` A5, the WIRING gate for the other half: on a shipped install the curtain does NOT
/// stay up for the whole computer turn — a watched activity takes it down so the player can see it.
///
/// This is the defect the 2026-08-13 play-test hit. The port decided `camera=follows` for all
/// thirty activities of an enemy turn and drew the backdrop over every one of them, because nothing
/// wrote `HMForm+0xC`. Its only writer in the original is `CameraDeviceImp` slot 3 (`sub_54F3C0`),
/// reached from `AIUtilsDetail::EntityTake`.
///
/// Deliberately asserted over the WHOLE turn rather than on one frame: which body gets the first
/// watched activity is the AI's business, not this test's.
#[test]
fn a_watched_activity_lifts_the_curtain_during_the_computer_turn() {
    let Some(mut scene) = scene() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let frame = |scene: &mut GameScene| {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(16), &mut ctx);
    };

    // No `debug_set_hidden_movement` here on purpose: this must run on the checkbox word the
    // settings registry hands a shipped install, which is all ten bits (`sub_4908A0`).
    scene.debug_pin_combat_mode(Some(true));
    scene.debug_end_turn();
    frame(&mut scene);
    assert_eq!(scene.forms().current(), Form::HiddenMovement);

    let mut frames = 0usize;
    let mut world_was_visible = false;
    while scene.forms().current() == Form::HiddenMovement && frames < 4000 {
        frame(&mut scene);
        frames += 1;
        world_was_visible |= !scene.hidden_movement_curtain_up();
    }
    assert!(
        frames < 4000,
        "the AI side never finished its turn in 4000 frames"
    );
    assert!(
        world_was_visible,
        "the curtain never came down in {frames} frames of a computer turn: every `camera=follows` \
         decision was drawn over, which is exactly the defect A5 fixes"
    );
}
