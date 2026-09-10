//! Read-only audit probes, NOT original-binary goldens.
//! Copy temporarily to crates/kdgame/tests/audit_20260910_followup_probe.rs,
//! run that integration target, then remove the temporary copy.
//! Assertions state the missing behavioral contract and are expected to FAIL
//! on the audited revision 30ff9ef. No production code is changed.

use kdgame::level::scene::GameScene;
use kdgame::logic::carried::Carried;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCmd, SceneCtx, SceneNode};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{path::PathBuf, rc::Rc, time::Duration};

fn load() -> GameScene {
    let base = std::env::var_os("KDR_GAME_DIR").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    assert!(base.is_dir(), "real game assets required; no silent skip");
    runtime::install(PolRuntime::from_sources(Vec::<(String, Vec<u8>)>::new()));
    GameScene::load(Rc::new(Assets::new(base)), "h_house").expect("real h_house")
}

fn cross(scene: &mut GameScene) -> Box<dyn GpuScene> {
    ScriptWorld::request_level(scene, "china_town");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx { sound: &sound, text: &text, present: None };
    for _ in 0..20 {
        if let SceneCmd::Switch(SceneNode::Gpu(next)) =
            scene.tick(Duration::from_millis(16), &mut ctx) {
            return next;
        }
    }
    panic!("the real tick did not complete the requested map transition");
}

#[test]
fn money_survives_actual_scene_transition() {
    let mut scene = load();
    ScriptWorld::give_money(&mut scene, 1234);
    let before = scene.debug_money();
    let next = cross(&mut scene);
    let next = next.as_any().downcast_ref::<GameScene>().expect("arriving GameScene");
    let after = next.debug_money();
    eprintln!("AUDIT_MONEY before={before} after={after} destination={}", next.debug_level_name());
    assert_eq!(after, before, "wallet is campaign state, not a new-map default");
}

#[test]
fn handbook_survives_actual_scene_transition() {
    let mut scene = load();
    assert!(scene.debug_give_set("database_06"), "real info set must add entries");
    assert!(!scene.debug_give_set("database_06"), "duplicate info adds nothing before crossing");
    let mut next = cross(&mut scene);
    let next = next.as_any_mut().downcast_mut::<GameScene>().expect("arriving GameScene");
    let added_again = next.debug_give_set("database_06");
    eprintln!("AUDIT_HANDBOOK duplicated_before=false duplicated_after_adds_new={added_again}");
    assert!(!added_again, "a map transition must not forget already acquired knowledge");
}

#[test]
fn treatment_spends_mp_and_starts_original_effect() {
    let mut scene = load();
    let actor = scene.bodies().find(|(_, p)| p.sys_name == "player")
        .map(|(n, _)| n).expect("player body");
    scene.debug_force_combat_flag(true);
    scene.debug_set_current_mp(actor, 100);
    assert!(scene.debug_set_body_health(actor, 1));
    assert!(scene.debug_put_in_backpack(actor, Carried::Medikit {
        equipment: "standart_medikit".to_owned(), charge: Some(24),
    }));
    let mp_before = scene.body(actor).current_mp.expect("MP pool");
    let result = scene.debug_use_medikit(actor).expect("treatment runs");
    let mp_after = scene.body(actor).current_mp.expect("MP pool");
    let effect = scene.debug_effect_systems().contains(&"hit_medikit");
    eprintln!("AUDIT_TREAT restored={} spent_charge={} mp_before={mp_before} mp_after={mp_after} hit_medikit={effect}", result.restored, result.spent);
    assert!(mp_after < mp_before && effect, "original sub_52E540 spends MP and calls sub_529C10 -> hit_medikit");
}
