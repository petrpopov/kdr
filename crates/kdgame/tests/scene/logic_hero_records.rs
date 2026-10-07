//! Запись героя (`crate::logic::hero_records`) на настоящей карте `prison`: сцена штурма тюрьмы
//! (`__sys.act` `prison_job_act_a/b`) делает с Джобом `remove_hero → disappear → … → spawnz →
//! force_add_hero`. Оригинал: деструктор `HumanEntity` (`sub_512CB0` → `sub_57C640`) пишет запись
//! героя, спавнер (`sub_54C000`, ветка `sub_57C2B0`) возвращает предметы в пустые группы,
//! недостающие импланты, прокачку, опыт и полное здоровье (`sub_511DF0`). Раньше порт ставил
//! Джоба заново из строки `prison.txt` (все колонки `-`): голым, без опыта и прокачки.

use crate::common::{game_dir, maps_dir};
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::carried::Carried;
use kdgame::logic::death::Group;
use kdgame::logic::levelup;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::ScriptWorld as _;

fn load_prison() -> Option<GameScene> {
    let bytes = std::fs::read(maps_dir().join("prison.mllev")).ok()?;
    runtime::install(PolRuntime::from_sources(Vec::new()));
    kdgame::logic::campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::hero_records::reset();
    kdgame::logic::rng::pin_seed(Some(0x0b5e_55ed));
    GameScene::load_from_bytes(Rc::new(Assets::new(game_dir())), "prison", &bytes).ok()
}

fn body_named(scene: &GameScene, name: &str) -> Option<usize> {
    scene
        .body_numbers()
        .find(|&number| scene.body(number).sys_name == name && !scene.body(number).is_gone())
}

fn group_items(scene: &GameScene, number: usize, group: Group) -> Vec<Carried> {
    scene
        .body(number)
        .inventory
        .iter_group(group)
        .map(|(_, item)| item.clone())
        .collect()
}

#[test]
fn a_hero_respawned_by_name_comes_back_with_his_gear_experience_and_training() {
    let Some(mut scene) = load_prison() else {
        eprintln!("prison.mllev недоступна — тест пропущен");
        return;
    };
    assert!(
        body_named(&scene, "job").is_none(),
        "до сцены Джоба на карте нет"
    );
    assert_eq!(scene.spawn_by_sys_id("job"), 1, "строка `job` prison.txt");
    let job = body_named(&scene, "job").expect("Джоб посажен");
    assert!(
        group_items(&scene, job, Group::Body).is_empty()
            && group_items(&scene, job, Group::Hands).is_empty(),
        "строка `job` пустая: свежий Джоб голый"
    );

    // Джоб, каким он пришёл к тюрьме: броня, ствол с патронами, рюкзак, имплант, прокачка, опыт, рана.
    let armor = Carried::Armor("kerk_suit12".to_owned());
    let gun = Carried::Weapon {
        weapon: "amc4".to_owned(),
        ammo: Some("standart_shell".to_owned()),
        rounds: Some(9),
    };
    let spare = Carried::Ammo {
        ammo: "advanced_shell".to_owned(),
        count: Some(17),
    };
    let implant = Carried::Implant("strength_amplifier".to_owned());
    let mut trained = [0; levelup::TRAIT_COUNT];
    trained[levelup::STRENGTH] = 4;
    trained[levelup::ACCURACY] = 6;
    trained[levelup::HEALTH] = 15;
    let (level, exp, points) = {
        let placement = scene.body_mut(job);
        placement
            .inventory
            .insert(Group::Body, armor.clone())
            .expect("броня");
        placement
            .inventory
            .insert(Group::Hands, gun.clone())
            .expect("руки");
        placement
            .inventory
            .insert(Group::Backpack, spare.clone())
            .expect("рюкзак");
        placement
            .inventory
            .insert(Group::Implants, implant.clone())
            .expect("имплант");
        placement.levelup = trained;
        let health = placement.health.as_mut().expect("здоровье человека");
        health.max += trained[levelup::HEALTH];
        health.current = 11;
        let experience = placement.experience.as_mut().expect("опыт человека");
        experience.level = 7;
        experience.exp = 4321;
        experience.free_points = 3;
        experience.morale = 1;
        (experience.level, experience.exp, experience.free_points)
    };
    let health_max = scene.body(job).health.expect("здоровье").max;

    // Сцена штурма: тело уходит из реестра, потом ставится заново по имени.
    assert_eq!(scene.disappear("job"), 1);
    assert!(body_named(&scene, "job").is_none());
    assert_eq!(scene.spawn_by_sys_id("job"), 1);
    let job = body_named(&scene, "job").expect("Джоб снова на карте");
    let placement = scene.body(job);

    assert_eq!(
        group_items(&scene, job, Group::Body),
        vec![armor],
        "бронежилет"
    );
    assert_eq!(
        group_items(&scene, job, Group::Hands),
        vec![gun],
        "ствол с патронами"
    );
    assert_eq!(
        group_items(&scene, job, Group::Backpack),
        vec![spare],
        "рюкзак"
    );
    assert_eq!(
        group_items(&scene, job, Group::Implants),
        vec![implant],
        "имплант"
    );

    let experience = placement.experience.expect("опыт");
    assert_eq!(
        (experience.level, experience.exp, experience.free_points),
        (level, exp, points),
        "уровень, опыт и очки — из записи"
    );
    assert_eq!(
        experience.morale, experience.morale_max,
        "мораль — максимум блока B"
    );
    assert_eq!(placement.levelup, trained, "прокачка");
    let health = placement.health.expect("здоровье");
    assert_eq!(health.max, health_max, "максимум с прокачкой HP");
    assert_eq!(health.current, health.max, "A[7] = B[0]: здоровье полное");
    assert!(
        placement.strength_bonus >= trained[levelup::STRENGTH]
            && placement.accuracy_bonus >= trained[levelup::ACCURACY],
        "прокачка видна в действующих каналах: сила {} точность {}",
        placement.strength_bonus,
        placement.accuracy_bonus
    );
    let movement = placement
        .movement
        .as_ref()
        .expect("снимок движения человека");
    assert!(
        movement.carried_weight > 0.0,
        "вес считается по восстановленному снаряжению"
    );
    assert_eq!(
        placement.current_mp,
        Some(movement.turn_start_mp),
        "очки хода — по итоговому снаряжению"
    );
}

#[test]
fn a_non_hero_leaves_no_record() {
    let Some(mut scene) = load_prison() else {
        eprintln!("prison.mllev недоступна — тест пропущен");
        return;
    };
    let Some(enemy) = scene.body_numbers().find(|&number| {
        let body = scene.body(number);
        body.role == Some(kdgame::logic::people::PersonRole::Enemy) && !body.is_gone()
    }) else {
        panic!("на prison есть враги");
    };
    let name = scene.body(enemy).sys_name.clone();
    scene.disappear(&name);
    assert!(
        kdgame::logic::hero_records::lookup(&name).is_none(),
        "{name}: запись ведут только hero/antihero (`HumanInfo+0x1A8` ∈ {{1, 4}})"
    );
}
