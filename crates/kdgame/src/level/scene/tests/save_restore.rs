//! Загрузка сейва восстанавливает тела карты целиком: отряд, фигура каждого тела, трупы, подписи.

use super::*;

/// Диагностика сейва владельца (не в наборе): `KDR_SAVE=/tmp/x.json cargo test ... -- --ignored --nocapture`.
#[test]
#[ignore = "диагностика живого сейва владельца"]
fn dump_owner_save() {
    let Ok(path) = std::env::var("KDR_SAVE") else {
        return;
    };
    let save = crate::logic::saves::load_from_file(&path).expect("сейв читается");
    eprintln!("level {} squad:", save.header.level);
    for member in &save.squad.as_ref().unwrap().members {
        eprintln!("  squad {} body {:?}", member.person, member.body);
    }
    for body in save.entities.as_ref().unwrap() {
        let word = registry::EntityWord::from_raw(body.word);
        eprintln!(
            "  saved #{} {} team={} word_team={} gone={} hex={} record={}",
            body.number,
            body.placement.sys_name,
            body.placement.team,
            word.team(),
            body.placement.is_gone(),
            body.placement.hex,
            body.placement.record,
        );
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let scene = GameScene::open(
        assets,
        LoadRequest::new(LevelSource::Save(&save))
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("сейв открывается");
    eprintln!(
        "characters {} corpses {}",
        scene.world.prepared.characters.len(),
        scene.objects.corpses.len()
    );
    for (number, placement) in scene.bodies() {
        eprintln!(
            "  live #{number} {} team={} gone={} drawn={:?} kind={:?}",
            placement.sys_name,
            placement.team,
            placement.is_gone(),
            scene.drawn_body(number),
            scene
                .drawn_body(number)
                .and_then(|d| scene.world.prepared.characters.get(d))
                .map(|c| c.kind),
        );
    }
    for member in &scene.world.squad.members {
        eprintln!("  live squad {} body {:?}", member.person, member.body);
    }
    eprintln!("  panel {:?}", scene.squad_panel_order());
}

fn probe_campaign() {
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![("probe.act".to_owned(), b"counter nturns;".to_vec())],
    ));
}

/// Номера сейва расходятся со свежей расстановкой (скриптовые `disappear`/`spawnz`, смерти, герой
/// из `spawnz`), а загрузка всё равно отдаёт каждому телу СВОЮ фигуру, держит героя в отряде и не
/// оставляет на карте фигур без записи. До исправления фигура бралась по номеру слота: Джоб
/// рисовался чужим видом и выпадал из HUD (вид слова — от дрона), бизнесмен был без модели,
/// убитые стояли «пустыми» телами.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_loaded_save_gives_every_body_its_own_figure_and_keeps_the_hero_in_the_squad() {
    probe_campaign();
    crate::logic::squad::roster::reset();
    crate::logic::hero_records::reset();
    crate::logic::kills::reset_for_tests();
    crate::logic::door_memory::reset_for_tests();
    let mut prison = real_level("prison");
    // Расхождение номеров: снять ранних, поставить скриптом новых — им достаются освободившиеся слоты.
    assert!(prison.disappear("homeless") > 0);
    assert!(prison.spawn_by_sys_id("police_driver") > 0);
    assert_eq!(prison.spawn_by_sys_id("job"), 1);
    // Двое убитых до сохранения.
    let victims: Vec<usize> = prison
        .bodies()
        .filter(|(_, placement)| placement.sys_name == "police_n" && !placement.is_gone())
        .map(|(number, _)| number)
        .take(2)
        .collect();
    assert_eq!(victims.len(), 2);
    for victim in &victims {
        prison.debug_kill_body(*victim, None);
    }
    let before: Vec<(usize, String)> = prison
        .bodies()
        .filter(|(number, placement)| !placement.is_gone() && prison.drawn_body(*number).is_some())
        .map(|(number, placement)| (number, placement.sys_name.clone()))
        .collect();
    let job = before
        .iter()
        .find(|(_, name)| name == "job")
        .map(|(number, _)| *number)
        .expect("Джоб поставлен");
    let save = prison.snapshot().expect("сейв снимается");
    drop(prison);

    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::kills::reset_for_tests();
    crate::logic::door_memory::reset_for_tests();
    probe_campaign();
    let restored = GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Save(&save))
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("сейв открывается");

    // Каждое тело, рисовавшееся до сохранения, рисуется после — и видом своего имени.
    for (number, name) in &before {
        let placement = restored.body(*number);
        assert_eq!(
            &placement.sys_name, name,
            "#{number}: то же тело на том же номере"
        );
        let drawn = restored
            .drawn_body(*number)
            .unwrap_or_else(|| panic!("#{number} {name}: без фигуры после загрузки"));
        let kind = restored.world.prepared.characters[drawn].kind;
        if let Some(kinds) = restored.level.person_skin_kinds.get(name) {
            assert!(
                kinds.contains(&Some(kind)),
                "#{number} {name}: фигура чужого вида {kind} (свои {kinds:?})"
            );
        }
    }
    // Фигур без записи нет: каждый экземпляр списка рисуемых принадлежит телу или трупу.
    let owned = restored
        .body_numbers()
        .filter(|number| restored.drawn_body(*number).is_some())
        .count()
        + restored
            .objects
            .corpses
            .iter()
            .filter(|corpse| corpse.display().drawn.is_some())
            .count();
    assert_eq!(
        restored.world.prepared.characters.len(),
        owned,
        "на карте нет фигур, не принадлежащих ни телу, ни трупу"
    );
    // Убитые до сохранения не стоят живыми.
    for victim in &victims {
        assert!(
            restored
                .try_body(*victim)
                .is_none_or(|placement| placement.sys_name != "police_n" || placement.is_gone()),
            "#{victim}: убитый вернулся живым"
        );
    }
    // Герой из `spawnz` — человек стороны 4: в обходе отряда и на панели.
    assert!(
        restored.squad_panel_order().contains(&job),
        "Джоб #{job} на панели отряда: {:?}",
        restored.squad_panel_order()
    );
}

/// Остаток патронов машины идёт в сейв (`SaveData::machine_ammo`, `VehicleContext+0x44` ≙ `sub_518A20`): после загрузки он тот, что был, а не полный. Сейв без куска (старый файл) отдаёт начальный остаток — колонку `shots` строки `tech.txt`.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_loaded_save_keeps_machine_ammo_and_an_old_save_refills_it() {
    probe_campaign();
    crate::logic::squad::roster::reset();
    crate::logic::hero_records::reset();
    crate::logic::kills::reset_for_tests();
    crate::logic::door_memory::reset_for_tests();
    let mut scene = real_level("cityhall");
    let spider = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "cyber_spider")
        .map(|(number, _)| number)
        .expect("на cityhall есть cyber_spider");
    scene.debug_set_tech_ammo(spider, 3);
    assert_eq!(scene.debug_machine_ammo(spider), Some(3));
    let save = scene.snapshot().expect("сейв снимается");
    assert_eq!(
        save.machine_ammo
            .as_ref()
            .and_then(|saved| saved.iter().find(|(number, _)| *number == spider)),
        Some(&(spider, 3)),
        "остаток стрелявшей машины лежит в куске сейва"
    );
    drop(scene);

    let reopen = |save: &crate::logic::saves::SaveData| {
        crate::logic::pol::runtime::reset();
        crate::logic::campaign::reset();
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        probe_campaign();
        GameScene::open(
            Rc::new(Assets::new(game_dir())),
            LoadRequest::new(LevelSource::Save(save))
                .config(&SystemConfig::default())
                .progress(&mut ignore_load_progress),
        )
        .expect("сейв открывается")
    };
    let restored = reopen(&save);
    assert_eq!(restored.debug_machine_ammo(spider), Some(3));
    drop(restored);

    // Старый файл: куска нет — тело несёт начальный остаток.
    let mut old = save.clone();
    old.machine_ammo = None;
    let refilled = reopen(&old);
    assert_eq!(refilled.debug_machine_ammo(spider), Some(50));
}
