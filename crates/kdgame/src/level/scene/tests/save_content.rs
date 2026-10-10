//! Содержание сейва как у оригинала (`docs/saves-original-format.md` §3) и загрузка без повторной
//! расстановки: трупы, вещи на полу, разрушенное, двери, деньги, записи героев, память «видели»;
//! старые `.kdr` владельца открываются.

use super::*;

fn probe_campaign() {
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![("probe.act".to_owned(), b"counter nturns;".to_vec())],
    ));
}

/// Снести все синглтоны запуска — «новый процесс» перед загрузкой.
fn fresh_process() {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::kills::reset_for_tests();
    crate::logic::door_memory::reset_for_tests();
    crate::logic::destroyed_memory::reset_for_tests();
    crate::logic::hero_records::reset();
    crate::logic::squad::roster::reset();
    crate::level::scene::entities::reset_for_tests();
}

/// Сколько фигур принадлежит телу или трупу: должно равняться длине списка рисуемых.
fn owned_figures(scene: &GameScene) -> usize {
    scene
        .body_numbers()
        .filter(|number| scene.drawn_body(*number).is_some())
        .count()
        + scene
            .objects
            .corpses
            .iter()
            .filter(|corpse| corpse.display().drawn.is_some())
            .count()
}

/// Открыть сейв в свежем процессе через JSON-файл — тем же путём, что кнопка «загрузить».
fn reopen_through_json(save: &crate::logic::saves::SaveData) -> GameScene {
    let path = std::env::temp_dir().join(format!(
        "kdr-save-content-{}-{:?}.json",
        std::process::id(),
        std::thread::current().id()
    ));
    crate::logic::saves::save_to_file(&path, save).expect("сейв пишется");
    let text = std::fs::read_to_string(&path).expect("файл читается");
    assert!(
        text.trim_start().starts_with('{') && text.contains("\"format\": \"kdr-save\""),
        "сейв записан читаемым JSON"
    );
    let loaded = crate::logic::saves::load_from_file(&path).expect("JSON читается");
    let _ = std::fs::remove_file(&path);
    assert_eq!(&loaded, save, "JSON не теряет ни одного куска");
    fresh_process();
    probe_campaign();
    GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Save(&loaded))
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("сейв открывается")
}

/// После «сохранить → JSON → загрузить в свежем процессе» на месте трупы (своё место, поза смерти,
/// тот же вариант клипа), вещи на полу, разрушенное, открытая дверь, деньги, записи героев и память
/// «кого видели»; каждая фигура принадлежит телу или трупу.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_saved_prison_comes_back_with_corpses_floor_items_destruction_doors_money_and_records() {
    fresh_process();
    probe_campaign();
    let mut prison = real_level("prison");
    // Двое убитых: трупы без записи и вещи на полу.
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
    // Разрушенный объект и открытая дверь.
    let smashed = prison
        .objects
        .level
        .iter()
        .find(|object| object.is_destructible())
        .map(|object| object.name.clone())
        .expect("на prison есть разрушаемое");
    crate::logic::pol::world::ScriptWorld::destruct(&mut prison, &smashed);
    assert!(prison.objects.level.is_destroyed(&smashed));
    let door = prison
        .objects
        .doors
        .cells()
        .names()
        .map(str::to_owned)
        .find(|name| {
            prison
                .objects
                .doors
                .get(name)
                .is_some_and(|door| !door.open)
        })
        .expect("на prison есть закрытая дверь");
    assert!(prison.debug_open_object(&door), "дверь открылась");
    prison.debug_set_money(4321);
    // Запись героя (как после `disappear` героя).
    let hero = prison
        .bodies()
        .find(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
        .map(|(_, placement)| placement.clone());
    if let Some(hero) = &hero {
        crate::logic::hero_records::remember(hero);
    }
    // Память «кого видели».
    let seen: Vec<usize> = prison.body_numbers().take(3).collect();
    prison.sighting.ever_seen.extend(seen.iter().copied());

    let corpse_poses = |scene: &GameScene| -> Vec<([f32; 3], f32, Option<usize>)> {
        scene
            .objects
            .corpses
            .iter()
            .map(|corpse| {
                let display = corpse.display();
                (display.position, display.facing_degrees, display.death_clip)
            })
            .collect()
    };
    let corpses_before = corpse_poses(&prison);
    assert_eq!(corpses_before.len(), 2, "оба убитых легли трупами");
    let floor_before = prison.objects.drops.clone();
    let save = prison.snapshot().expect("сейв снимается");
    assert_eq!(
        save.corpses.as_ref().map(Vec::len),
        Some(2),
        "трупы в сейве"
    );
    let records_before = crate::logic::hero_records::all();
    drop(prison);

    let restored = reopen_through_json(&save);

    assert_eq!(corpse_poses(&restored), corpses_before, "трупы на месте");
    for corpse in restored.objects.corpses.iter() {
        let display = corpse.display();
        assert!(display.drawn.is_some(), "труп нарисован");
        let playing = display.playing.expect("труп играет движение");
        assert_eq!(
            Some(playing.action()),
            shoot_activity::anim_action(shoot_activity::ANIM_DEATH),
            "труп в позе смерти"
        );
    }
    assert_eq!(
        restored.world.prepared.characters.len(),
        owned_figures(&restored),
        "каждая фигура принадлежит телу или трупу"
    );
    assert_eq!(restored.objects.drops, floor_before, "вещи на полу те же");
    assert!(
        restored.objects.level.is_destroyed(&smashed),
        "разрушенное осталось разрушенным"
    );
    assert!(
        restored
            .objects
            .doors
            .get(&door)
            .is_some_and(|state| state.open),
        "дверь открыта"
    );
    assert_eq!(restored.trade.purse.amount(), 4321, "деньги на месте");
    assert_eq!(
        crate::logic::hero_records::all(),
        records_before,
        "записи героев на месте"
    );
    for number in &seen {
        assert!(
            restored.sighting.ever_seen.contains(number),
            "#{number}: память «видели» на месте"
        );
    }
    // Повторный сейв того же мира пишет те же трупы и столько же тел.
    let again = restored.snapshot().expect("сейв снимается");
    assert_eq!(again.corpses, save.corpses, "трупы пишутся так же");
    assert_eq!(
        again.entities.as_ref().map(Vec::len),
        save.entities.as_ref().map(Vec::len),
        "тел столько же"
    );
}

/// Настоящие старые сейвы владельца (`<игра>/saves/*.kdr`, только чтение; каталог —
/// `KDR_LEGACY_SAVES`) открываются этой сборкой: карта строится из файла, у каждого бойца отряда
/// есть фигура и место на панели, фигур без хозяина нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_legacy_kdr_save_of_the_owner_opens_with_its_squad() {
    let dir = std::env::var_os("KDR_LEGACY_SAVES")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| game_dir().join("saves"));
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "kdr"))
                .filter(|path| {
                    !path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("._"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    if files.is_empty() {
        eprintln!(
            "нет ни одного .kdr в {} — проверка пропущена",
            dir.display()
        );
        return;
    }
    for path in files {
        let save = crate::logic::saves::load_from_file(&path)
            .unwrap_or_else(|error| panic!("{}: не читается: {error}", path.display()));
        fresh_process();
        let assets = Rc::new(Assets::new(game_dir()));
        // Настоящая кампания: поиндексные куски сейва сходятся только с ней.
        crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::load(&assets));
        let scene = GameScene::open(
            assets,
            LoadRequest::new(LevelSource::Save(&save))
                .config(&SystemConfig::default())
                .progress(&mut ignore_load_progress),
        )
        .unwrap_or_else(|error| panic!("{}: не открывается: {error}", path.display()));
        let panel = scene.squad_panel_order();
        assert!(!panel.is_empty(), "{}: отряд пуст", path.display());
        for member in &scene.world.squad.members {
            let Some(number) = member.body else {
                continue;
            };
            assert!(
                scene.drawn_body(number).is_some(),
                "{}: боец {} #{number} без фигуры",
                path.display(),
                member.person
            );
            assert!(
                panel.contains(&number),
                "{}: боец {} #{number} не на панели {panel:?}",
                path.display(),
                member.person
            );
        }
        assert_eq!(
            scene.world.prepared.characters.len(),
            owned_figures(&scene),
            "{}: фигуры без хозяина",
            path.display()
        );
    }
}

/// Герой ушёл (`disappear`), мир сохранён и загружен в свежем процессе, герой вернулся (`spawnz`): вещи, опыт и уровень на месте. Запись героя ({ДИЗ sub_57C640}/`sub_57C3E0`) едет в сейве (`SaveData::hero_records`), иначе вернулся бы голый новичок.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hero_who_left_returns_after_save_and_load_with_gear_and_experience() {
    fresh_process();
    probe_campaign();
    let mut prison = real_level("prison");
    let named = |scene: &GameScene| {
        scene
            .bodies()
            .find(|(_, placement)| placement.sys_name == "job" && !placement.is_gone())
            .map(|(number, _)| number)
    };
    assert_eq!(prison.spawn_by_sys_id("job"), 1);
    let armor = crate::logic::carried::Carried::Armor("kerk_suit12".to_owned());
    let job = named(&prison).expect("Джоб");
    {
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
    prison.roster_set("job", true);
    assert_eq!(prison.disappear("job"), 1);
    assert_eq!(named(&prison), None, "герой ушёл с карты");
    let save = prison.snapshot().expect("сейв снимается");
    assert!(
        save.hero_records
            .as_ref()
            .is_some_and(|records| records.iter().any(|(name, _)| name == "job")),
        "запись героя лежит в сейве"
    );
    drop(prison);

    let mut restored = reopen_through_json(&save);
    assert_eq!(named(&restored), None, "после загрузки героя на карте нет");
    assert!(
        crate::logic::squad::roster::peek(|roster| roster.allows("job")),
        "список допущенных героев пережил загрузку"
    );
    assert_eq!(restored.spawn_by_sys_id("job"), 1, "spawnz");
    let job = named(&restored).expect("Джоб вернулся");
    let placement = restored.body(job);
    assert!(
        placement
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .any(|(_, item)| *item == armor),
        "броня вернулась"
    );
    let experience = placement.experience.expect("у героя есть опыт");
    assert_eq!((experience.level, experience.exp), (6, 3000));
}
