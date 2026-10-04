//! Облик тела по надетой броне: снял/надел — меняется вид; пересборка уровня не возвращает старый.

use super::*;
use crate::logic::death::Group;

/// Боец h_house с РАЗНЫМИ видами `norm` и `suit1` (у героев `people.txt` скины `_base` и `_commando` различны).
fn body_with_two_looks(scene: &GameScene) -> (usize, [Option<usize>; 6]) {
    scene
        .body_numbers()
        .find_map(|index| {
            let kinds = *scene
                .level
                .person_skin_kinds
                .get(&scene.try_body(index)?.sys_name)?;
            (kinds[0].is_some() && kinds[1].is_some() && kinds[0] != kinds[1])
                .then_some((index, kinds))
        })
        .expect("на h_house есть человек с разными скинами norm и suit1")
}

fn strip_body_armor(scene: &mut GameScene, body: usize) {
    let slots: Vec<usize> = scene
        .body(body)
        .inventory
        .iter_group(Group::Body)
        .map(|(slot, _)| slot)
        .collect();
    for slot in slots {
        scene.body_mut(body).inventory.take(slot);
    }
}

fn put_on(scene: &mut GameScene, body: usize, armor: &str) {
    let item = crate::logic::carried::Carried::from_kind(
        armor,
        crate::logic::items::ItemKind::Armor,
        &scene.level.item_tables,
    )
    .expect("броня есть в armors.txt");
    scene
        .body_mut(body)
        .inventory
        .insert(Group::Body, item)
        .expect("слот тела свободен");
}

/// ≙ `sub_5479D0` → `sub_449430`: снял броню — облик базовый, надел `suit1` — облик `suit1`; пуш один на смену, повтор молчит.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn taking_armor_off_and_on_changes_the_drawn_look() {
    let mut scene = real_h_house();
    let (body, kinds) = body_with_two_looks(&scene);
    let (norm, suit1) = (kinds[0].unwrap(), kinds[1].unwrap());

    strip_body_armor(&mut scene, body);
    assert_eq!(scene.active_body_kind(body), Some(norm));
    // Что бы ни стояло при загрузке, после «снял» вид базовый; повтор того же состояния молчит.
    let _ = scene.take_body_kind_changes();
    assert!(
        scene.take_body_kind_changes().is_empty(),
        "то же состояние дважды не пушится"
    );

    put_on(&mut scene, body, "nohomoto");
    assert_eq!(scene.active_body_kind(body), Some(suit1));
    assert_eq!(scene.take_body_kind_changes(), vec![(body, suit1)]);
    assert!(scene.take_body_kind_changes().is_empty());

    strip_body_armor(&mut scene, body);
    assert_eq!(scene.take_body_kind_changes(), vec![(body, norm)]);
}

/// Пересборка уровня собирает инстансы из слепка загрузки: надетый облик обязан назвать список пересборки; облик, равный слепку, из него выпадает.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_level_rebuild_does_not_bring_back_the_old_look() {
    let mut scene = real_h_house();
    let (body, kinds) = body_with_two_looks(&scene);
    let suit1 = kinds[1].unwrap();
    strip_body_armor(&mut scene, body);
    let drawn = scene.drawn_body(body).expect("боец рисуется");
    let snapshot = scene.world.prepared.characters[drawn].kind;
    assert_ne!(
        snapshot, suit1,
        "слепок загрузки не suit1, иначе проверять нечего"
    );
    put_on(&mut scene, body, "nohomoto");
    let _ = scene.take_body_kind_changes();
    assert!(
        scene.all_body_kinds().contains(&(drawn, suit1)),
        "пересборка обязана снова поставить облик брони"
    );
    strip_body_armor(&mut scene, body);
    let _ = scene.take_body_kind_changes();
    let wanted = scene.active_body_kind(body).unwrap();
    assert_eq!(
        scene.all_body_kinds().iter().any(|(d, _)| *d == drawn),
        wanted != snapshot
    );
}

/// Мёртвое тело не раздевается в рендере вслед за опустошённым складом.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_dead_body_keeps_the_look_it_died_in() {
    let mut scene = real_h_house();
    let (body, _) = body_with_two_looks(&scene);
    strip_body_armor(&mut scene, body);
    put_on(&mut scene, body, "nohomoto");
    let _ = scene.take_body_kind_changes();
    scene.retire_dead_body(body, false, None);
    assert!(
        scene
            .take_body_kind_changes()
            .iter()
            .all(|(number, _)| *number != body),
        "труп не переодевается"
    );
}
