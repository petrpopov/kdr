//! Герой, возвращённый сценой `remove_hero → disappear → spawnz → force_add_hero` (`__sys.act` `prison_job_act_a/b`), — полноценный боец отряда: переезжает на следующую карту, стоит на её клетке и рисуется.

use super::*;

fn body_named(scene: &GameScene, name: &str) -> Option<usize> {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == name && !placement.is_gone())
        .map(|(number, _)| number)
}

fn cross(from: &mut GameScene, to: &str) -> GameScene {
    // Точка входа — как у настоящего перехода (`arrive_at_named_level`): `entry_N` назначения по имени карты, которую покидают.
    let landing_point = LevelTable::load(&from.level.assets)
        .ok()
        .and_then(|table| transitions::arrival(&table, to, &from.level.name))
        .map(|point| point.point);
    assert!(
        landing_point.is_some(),
        "у {to} есть вход с {}",
        from.level.name
    );
    let incoming = Incoming {
        combat_flag: None,
        squad: from.carried_squad(),
        landing_point,
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    from.stow_entities_for_arrival();
    GameScene::open(
        from.level.assets.clone(),
        LoadRequest::new(LevelSource::Name(to))
            .incoming(incoming)
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .unwrap_or_else(|error| panic!("{to} must load: {error}"))
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hero_brought_back_by_the_prison_scene_crosses_to_the_next_map_like_any_squad_member() {
    install_triggerless_campaign();
    crate::logic::squad::roster::reset();
    crate::logic::hero_records::reset();
    let mut prison = real_level("prison");
    // Сцена штурма: Джоб уходит из отряда и с карты, потом ставится заново по имени и снова вступает.
    // Строка `job` тюрьмы — `team = player`: поставленное тело сразу боец отряда (сторона `4`).
    assert_eq!(prison.spawn_by_sys_id("job"), 1);
    assert!(
        prison
            .world
            .squad
            .members
            .iter()
            .any(|member| member.person == "job"),
        "тело стороны игрока — в списке отряда"
    );
    // Каким Джоб пришёл к тюрьме: бронежилет и опыт.
    let armor = crate::logic::carried::Carried::Armor("kerk_suit12".to_owned());
    {
        let job = body_named(&prison, "job").expect("Джоб");
        let placement = prison.body_mut(job);
        placement
            .inventory
            .insert(crate::logic::death::Group::Body, armor.clone())
            .expect("броня");
        if let Some(experience) = placement.experience.as_mut() {
            experience.level = 6;
            experience.exp = 3000;
        }
    }
    prison.roster_set("job", false);
    assert!(prison.squad_remove("job"), "remove_hero");
    assert_eq!(prison.disappear("job"), 1);
    assert_eq!(prison.spawn_by_sys_id("job"), 1);
    prison.roster_set("job", true);
    // `force_add_hero`: тело уже на стороне игрока, вступать некуда — но в отряде оно ровно одно.
    let _ = prison.squad_add("job");
    assert_eq!(
        prison
            .world
            .squad
            .members
            .iter()
            .filter(|member| member.person == "job")
            .count(),
        1,
        "Джоб в списке отряда ровно один раз"
    );
    let on_prison = body_named(&prison, "job").expect("Джоб на тюрьме");
    assert!(
        prison
            .squad_body_indices()
            .any(|number| number == on_prison),
        "Джоб — пеший боец отряда: {:?}",
        prison.squad_body_indices().collect::<Vec<_>>()
    );

    // Путь владельца: тюрьма → гигамаркет → lift (у lift прямого входа с тюрьмы нет).
    let mut gigamarket = cross(&mut prison, "gigamarket");
    let lift = cross(&mut gigamarket, "lift");
    let job = body_named(&lift, "job").expect("Джоб приехал на lift");
    let grid_hexes = lift
        .world
        .sealed_grid
        .as_ref()
        .map_or(0, |grid| grid.hexes.len());
    let placement = lift.body(job);
    assert!(
        placement.hex < grid_hexes,
        "Джоб стоит на клетке lift: hex {} при {grid_hexes} клетках",
        placement.hex
    );
    assert_eq!(
        placement.record, 0,
        "место дала посадка отряда, не строка тюрьмы"
    );
    assert!(
        lift.squad_body_indices().any(|number| number == job),
        "Джоб в отряде на новой карте"
    );
    assert!(
        lift.drawn_body(job).is_some(),
        "у Джоба есть рисуемая фигура на новой карте"
    );
    let worn: Vec<&crate::logic::carried::Carried> = placement
        .inventory
        .iter_group(crate::logic::death::Group::Body)
        .map(|(_, item)| item)
        .collect();
    assert_eq!(worn, vec![&armor], "бронежилет переехал");
    assert_eq!(
        placement.experience.map(|experience| experience.level),
        Some(6),
        "опыт переехал"
    );
    // И ходит: маршрут с его клетки строится, ходьба встаёт.
    let mut lift = lift;
    let here = lift.body(job).position;
    let mut nearby: Vec<(f32, usize)> = lift
        .world
        .sealed_grid
        .as_ref()
        .expect("сетка lift")
        .hexes
        .iter()
        .enumerate()
        .map(|(hex, cell)| {
            let (dx, dy) = (cell.center[0] - here[0], cell.center[1] - here[1]);
            (dx * dx + dy * dy, hex)
        })
        .collect();
    nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
    let path = nearby
        .iter()
        .skip(1)
        .take(30)
        .find_map(|&(_, hex)| lift.ai_patrol_path(job, hex))
        .expect("с клетки Джоба есть маршрут к соседней клетке");
    assert!(
        lift.start_move_along(job, &path, crate::logic::activity::MASK_MOVE),
        "Джоб пошёл"
    );
}
