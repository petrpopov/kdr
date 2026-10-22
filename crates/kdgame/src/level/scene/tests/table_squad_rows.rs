//! ВЗ `delichi_l3`: таблица карты ставит на сторону игрока крыс `bik14`/`bik22` ({ДАН} `Spawn/delichi_l3.txt`, фазы 0–12, `team player`), а сценарий `biks_adventures.act` снимает с карты весь приехавший отряд. Порт выбрасывал при приезде ВСЕ строки стороны игрока — после сцены управлять было некем.
//! У оригинала дубли приехавших отсекает только `DoNotSpawnTeammateRule` (`sub_50BC40`), прочие строки стороны `4` встают за игрока.
use super::*;

#[test]
fn player_side_rows_of_the_arrival_map_join_the_arrived_squad() {
    let Some(base) = crate::test_support::paths::stock_dir()
        .filter(|dir| dir.join("Data").is_dir() && dir.join("PoLmis").is_dir())
    else {
        crate::testkit::skip::no_data("нет стока ВЗ (KDR_STOCK_DIR)");
        return;
    };
    install_triggerless_campaign();
    pin_level_rng("academy");
    let mut academy =
        GameScene::load(Rc::new(Assets::new(base)), "academy").expect("academy грузится");
    let arrived: Vec<String> = academy
        .world
        .squad
        .members
        .iter()
        .map(|member| member.person.clone())
        .collect();
    assert!(arrived.iter().any(|name| name == "player"), "{arrived:?}");
    crate::logic::campaign::with(|campaign| campaign.set_phase(12));
    let scene = academy
        .arrive_at_named_level("delichi_l3", None)
        .expect("delichi_l3 грузится");
    let squad: Vec<(String, Option<usize>)> = scene
        .world
        .squad
        .members
        .iter()
        .map(|member| (member.person.clone(), member.body))
        .collect();
    for rat in ["bik14", "bik22"] {
        let bodies: Vec<usize> = scene
            .bodies()
            .filter(|(_, placement)| placement.sys_name == rat)
            .map(|(number, _)| number)
            .collect();
        assert_eq!(bodies.len(), 1, "{rat}: одно тело из таблицы карты");
        let body = bodies[0];
        assert_eq!(scene.body(body).team, squad::PLAYER_TEAM, "{rat}");
        assert!(
            squad
                .iter()
                .any(|(person, linked)| person == rat && *linked == Some(body)),
            "{rat} в отряде со своим телом: {squad:?}"
        );
    }
    // Приехавшие не задвоились: у каждого одно тело.
    for name in &arrived {
        let count = scene
            .bodies()
            .filter(|(_, placement)| &placement.sys_name == name)
            .count();
        assert_eq!(count, 1, "{name}: одно тело после приезда");
    }
}

/// ВЗ: брифинг подводной станции (`aqua.act`) ставит пилота актом `spawn(pilot)`, не `spawnz`. У оригинала оба глагола — один узел 44 (`sub_6183B0`), порт исполнял только `spawnz`: пилота не было, ордер `aqua_order` отдать было некому.
#[test]
fn the_spawn_verb_places_like_spawnz() {
    let Some(base) = crate::test_support::paths::stock_dir()
        .filter(|dir| dir.join("Data").is_dir() && dir.join("PoLmis").is_dir())
    else {
        crate::testkit::skip::no_data("нет стока ВЗ (KDR_STOCK_DIR)");
        return;
    };
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "pilot.act".to_owned(),
            b"strigger pilot_spawn = context(pd_5floor_1) : spawn(pilot).\n".to_vec(),
        )],
    ));
    pin_level_rng("pd_5floor_1");
    let mut scene =
        GameScene::load(Rc::new(Assets::new(base)), "pd_5floor_1").expect("pd_5floor_1 грузится");
    let pilots = |scene: &GameScene| {
        scene
            .bodies()
            .filter(|(_, placement)| placement.sys_name == "pilot")
            .count()
    };
    let mut ctx = crate::testkit::ctx();
    for _ in 0..30 {
        scene.tick(std::time::Duration::from_millis(16), &mut ctx);
    }
    assert_eq!(
        pilots(&scene),
        1,
        "spawn(pilot) ставит пилота из таблицы карты"
    );
}
