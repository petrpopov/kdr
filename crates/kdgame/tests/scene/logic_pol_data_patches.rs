//! Исправления данных КДР (`kdgame::data::patches`) на НАСТОЯЩЕМ `__sys.act`: все замены
//! находят свою строку (иначе правка молча не применилась бы), а кампания грузится без новых
//! висячих ссылок.

use crate::common::game_dir;
use kdgame::data::{patches, Assets};
use kdgame::logic::pol::runtime::PolRuntime;

#[test]
fn prison_patch_applies_to_every_branch_of_the_real_script() {
    let assets = Assets::new(game_dir());
    let path = assets.asset("Scripts/acts/__sys.act");
    let Ok(original) = std::fs::read(&path) else {
        eprintln!("no __sys.act, skipped");
        return;
    };
    let patched = patches::apply("__sys.act", original.clone());
    let text = String::from_utf8_lossy(&patched);
    for hero in ["jerom", "tony", "job"] {
        for part in ["a", "b"] {
            assert!(
                text.contains(&format!(
                    ": inc(prison_scene_played) & prison_{hero}_act_{part} & inc(prison_storm_started)"
                )),
                "{hero}/{part}"
            );
        }
    }
    assert_eq!(text.matches("prison_scene_played = 0").count(), 6);
    assert!(!String::from_utf8_lossy(&original).contains("prison_scene_played"));
    let runtime = PolRuntime::load(&assets);
    assert_eq!(runtime.counter("prison_scene_played"), Some(0));
    assert_eq!(runtime.stats().unresolved, 0, "{:?}", runtime.stats());
    for trigger in [
        "prison_door_entr_01_reopen",
        "prison_door_entrance02_reopen",
        "prison_door_enterbig_reopen",
    ] {
        assert!(
            runtime.registry().trigger_by_name(trigger).is_some(),
            "добавочный триггер {trigger} собран"
        );
    }
}
