//! Дверь Бейкера на `pd_5floor` («Власть Закона»): `usewisdom = 10000`, но пара `pd_5floor beyker_door`
//! стоит в `scripts/pol/sscene_obj.txt` — use идёт мимо проверки мудрости (`sub_56CD00` в `sub_567E20`),
//! сразу в `on_use`-сцену, которая сама открывает дверь. Нужен сток 1.64 (`KDR_STOCK_DIR`).

use crate::common::stock_dir;
use kdgame::data::vfs::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::registry::TEAM_PLAYER_SQUAD;
use std::rc::Rc;

#[test]
fn a_door_listed_in_sscene_obj_is_used_without_the_wisdom_check() {
    let Some(base) = stock_dir() else {
        return;
    };
    if !base.join("polmis.exe").is_file() && !base.join("Data/Scripts.pak").is_file() {
        kdgame::testkit::skip::no_data(format!("нет стока 1.64 в {base:?}"));
        return;
    }
    let mut scene =
        GameScene::load(Rc::new(Assets::new(base)), "pd_5floor").expect("pd_5floor грузится");
    let actor = *scene
        .debug_body_numbers()
        .first()
        .expect("на pd_5floor есть живые тела");
    assert!(scene.debug_set_body_team(actor, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(actor));
    scene.debug_set_wisdom(actor, 52);
    assert!(
        scene.debug_use_object("beyker_door"),
        "wisdom 52 против usewisdom 10000: список sscene_obj.txt обходит проверку"
    );
    assert_eq!(
        scene.debug_door_state("beyker_door").map(|(open, _)| open),
        Some(false),
        "створку открывает сцена, а не сам use"
    );
}
