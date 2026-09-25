//! W5c спеки script-coverage: HUD-панель взломанной техники (`VehicleMonitor.txt`) и
//! событийный список `HackVehicleMgr`.
//!
//! Оригинал (разведка /tmp/kdr_w5c.exe, детальный разбор —
//! `docs/archive/audit/recon-vehicle-monitor.md` + правки W5c):
//!
//! * `sub_461C70` строит ПУЛ `vm0..vm5` панелей `VehicleMonitor` (`sub_4637F0`, раскладка
//!   `Scripts/interface/VehicleMonitor.txt`: фон `car.tga` 154×66 `right_top`, тексты
//!   `health`/`movepoints`, `icon`-статик с двумя состояниями) [ДИЗ 0x461E06..0x461E4F];
//! * список взломанных роботов ведёт `RobotIcons::onSpawnerEvent` (`sub_570D30`) — ТОЛЬКО
//!   событие 3 (`ChangeTeam`, `sub_5287F0` @ 0x528AC9) с гейтами `AsVehicle()`,
//!   `vehicle_size == robot`, маска команды РОВНО `player`; удаление — события сущности
//!   1/6 (`sub_570CE0`), полная очистка — событие спавнера 4;
//! * клик по строке — слот 12 `IconAsWidget` (`sub_465730`): код 2 → выделить
//!   (`sub_56B0E0`), код 8 → камера `0.2f` (`0x4654A0` → `sub_56E030`);
//! * список сериализуется в сейв (`sub_56D630`) — это СОСТОЯНИЕ, не производная.
//!
//! До W5c порт НЕ строил панель и пересобирал список предикатом кадра (расхождение F4) —
//! роботы, изначально стоящие в команде игрока, получали панель с первого кадра, а сейв
//! список не нёс. Здесь оба звена списочные: членство — событие/сейв, значения — живые.
//!
//! БезGameData — молчаливый пропуск (конвенция соседних corpus-тестов).

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::shell::Assets;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn corpus_available() -> bool {
    let base = game_dir();
    if base.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {:?} but it does not look like a game install",
            base
        );
    }
    false
}

/// h_house: стартовый уровень — в нём есть и хакер игрока, и шипнутые роботы
/// (`patrol_drone`/`cyber_spider`), те же вводные, что у сцен-тестов взлома в `scene.rs`.
fn real_h_house() -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
    GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        "h_house",
        &DebugOptions {
            possess_any: true,
            ..DebugOptions::default()
        },
        &SystemConfig::default(),
    )
    .expect("h_house loads headless")
}

/// Хакер игрока и ОДНОклеточный чужой робот — те же условия, что берут сцен-тесты взлома
/// (`a_hacker_and_a_robot`): мудрость 500 гарантирует шанс 100 % (ворота `jge` пропускают,
/// `sub_5274A4` зажимает в `1.0f`), клетка `footprint_rings == 0` — взлом без подхода.
fn hacker_and_robot(scene: &GameScene) -> (usize, usize) {
    let hacker = scene
        .bodies()
        .find(|(_, placement)| {
            kdgame::logic::turn::side_of_team(&placement.team)
                == Some(kdgame::logic::turn::Side::Player)
                && placement.movement.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with movement");
    let robot = scene
        .bodies()
        .find(|(_, placement)| {
            placement.is_robot
                && kdgame::logic::turn::side_of_team(&placement.team)
                    != Some(kdgame::logic::turn::Side::Player)
                && placement.footprint_rings == 0
        })
        .map(|(number, _)| number)
        .expect("h_house ships a one-cell hostile robot");
    (hacker, robot)
}

/// Поставить хакера ВПЛОТНУЮ к роботу (гекс волны подхода) и ВЗЛОМАТЬ — тот же
/// `debug_hack`, которым играется клик режима взлома.
fn hack_the_robot(scene: &mut GameScene, hacker: usize, robot: usize) {
    scene.debug_pin_combat_mode(Some(false));
    assert!(scene.debug_select(hacker));
    scene.body_mut(hacker).wisdom = 500;
    assert!(
        scene.debug_stand_beside(hacker, robot),
        "вплотную к роботу — гекс волны подхода (cost == 1)"
    );
    assert!(scene.debug_hack(robot), "взлом со шансом 1.0 обязан пройти");
}

/// Взлом робота → строка появилась с hp/mp, порядок = порядок взлома; изначально-игровой
/// робот НЕ появляется (событие 3 шлёт только смена команды) — расхождение F4 закрыто.
#[test]
fn hacking_a_robot_seats_it_in_the_vehicle_monitor_with_live_numbers() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = real_h_house();
    assert!(
        scene.debug_hack_vehicle_roster().is_empty(),
        "на загрузке уровня список пуст — событие 3 ещё не случалось"
    );
    assert!(
        scene.debug_hud_vehicle_rows().is_empty(),
        "и панелей нет: строки берутся из списка, не из предиката"
    );

    let (hacker, robot) = hacker_and_robot(&scene);
    let expected_health = scene.body(robot).health.map_or(0, |hp| hp.current);
    let expected_mp = scene.body(robot).current_mp.unwrap_or(0);
    hack_the_robot(&mut scene, hacker, robot);

    assert_eq!(scene.debug_hack_vehicle_roster(), &[robot]);
    let rows = scene.debug_hud_vehicle_rows();
    assert_eq!(rows.len(), 1, "взломал одного — панель ровно одна");
    assert_eq!(rows[0].body, robot);
    assert_eq!(rows[0].health, expected_health, "health — живой пул тела");
    assert_eq!(rows[0].movepoints, expected_mp, "movepoints — живой баланс");
    // `sub_56B0E0` выделяет взломанного СРАЗУ (`select_target`) — иконка зажжена.
    assert!(rows[0].selected, "взломленный робот становится выделенным");

    // Второй робот — вторая строка, порядок добавления сохраняется.
    let other = scene
        .bodies()
        .find(|(number, placement)| {
            *number != robot
                && placement.is_robot
                && kdgame::logic::turn::side_of_team(&placement.team)
                    != Some(kdgame::logic::turn::Side::Player)
                && placement.footprint_rings == 0
        })
        .map(|(number, _)| number);
    if let Some(other) = other {
        hack_the_robot(&mut scene, hacker, other);
        assert_eq!(
            scene.debug_hack_vehicle_roster(),
            &[robot, other],
            "порядок списка = порядок взлома (sub_464D40 дописывает в конец)"
        );
        assert_eq!(scene.debug_hud_vehicle_rows().len(), 2);
    }
}

/// Смерть робота (честное гашение, ≙ события сущности 1/6 → `sub_4662C0`) строку УВОДИТ;
/// ВЕРБОВКА ЧЕЛОВЕКА строку НЕ создаёт — гейты `AsVehicle()`/`robot` отсеивают его до
/// проверки команды (`0x570D69`/`0x570D7B`).
#[test]
fn a_dead_robot_leaves_the_monitor_and_a_recruited_human_never_enters() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = real_h_house();
    let (hacker, robot) = hacker_and_robot(&scene);
    hack_the_robot(&mut scene, hacker, robot);
    assert_eq!(scene.debug_hack_vehicle_roster(), &[robot]);

    scene.debug_kill_body(robot, Some(hacker));
    // Кадровый фильтр снимает строку сразу, проход наблюдателя гасит и САМ список.
    assert!(
        scene.debug_hud_vehicle_rows().is_empty(),
        "мёртвый робот не рисуется строкой"
    );
    scene.debug_observe_squad_sight();
    assert!(
        scene.debug_hack_vehicle_roster().is_empty(),
        "честное гашение (событие 1/6) убирает робота из списка"
    );

    // Человек в отряд игрока (`sub_5C6780`, приём кампании) панель не занимает.
    let human = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && kdgame::logic::turn::side_of_team(&placement.team)
                    != Some(kdgame::logic::turn::Side::Player)
        })
        .map(|(number, _)| number)
        .expect("h_house places hostile humans");
    scene.debug_set_body_team(human, 4);
    scene.debug_observe_squad_sight();
    assert!(
        scene.debug_hack_vehicle_roster().is_empty(),
        "человек не проходит гейты AsVehicle/robot (слот 7 у HumanEntity — NULL)"
    );
    assert!(scene.debug_hud_vehicle_rows().is_empty());
}

/// Клик по строке панели выделяет робота (код 2 → `sub_56B0E0`), двойной — ведёт камеру
/// (код 8 → `sub_56E030`, полёт `0.2f`). Панель №0 лежит в правом верхнем углу:
/// `485..639 × 0..66` на базовой логике 640×480, масштабируемой в размер кадра.
#[test]
fn clicking_the_monitor_row_selects_and_double_click_flies_the_camera() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let mut scene = real_h_house();
    let (hacker, robot) = hacker_and_robot(&scene);
    hack_the_robot(&mut scene, hacker, robot);
    // Снимаем выделение, чтобы клик имел что включать.
    scene.debug_select(hacker);
    scene.debug_set_frame_size(640, 480);

    // Панель №0: центр её листа в координатах устройства (правый верхний угол).
    let (consumed, selected) = {
        let consumed = scene.debug_interface_click(560, 30, 640, 480);
        (consumed, scene.selected())
    };
    assert!(consumed, "клик по панели съедается интерфейсом");
    assert_eq!(
        selected,
        Some(robot),
        "одинарный клик по строке выделяет робота (sub_465730 код 2)"
    );

    // Двойной клик — камера летит к роботу: цель полёта == позиция тела.
    let flight = {
        assert!(scene.debug_interface_double_click(560, 30, 640, 480));
        scene.debug_snapshot().camera_flight_target
    };
    let robot_position = scene.body(robot).position;
    let flight = flight.expect("полёт камеры заведён");
    assert!(
        (flight[0] - robot_position[0]).abs() < 1e-3,
        "камера летит на тело: X {:?} против {:?}",
        flight,
        robot_position
    );
    assert!(
        (flight[1] - robot_position[1]).abs() < 1e-3,
        "камера летит на тело: Y {:?} против {:?}",
        flight,
        robot_position
    );
    assert!(
        (flight[2] - robot_position[2] - 1.0).abs() < 1e-3,
        "цель — точка НАД телом (взгляд на корпус, Z+1): {:?} против {:?}",
        flight,
        robot_position
    );
}

/// Список — СОСТОЯНИЕ и едет в сейв (≙ `sub_56D630`: eid каждого узла, чтение — чистка и
/// восстановление поиском по eid через ту же дверь добавления). Круг: взлом → snapshot →
/// «новый процесс» → лоад из сейва → список и панель на месте.
#[test]
fn the_hacked_roster_survives_save_load() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    // Кампания-проба (как у parity_saves): пустой акт — гейт «мир осел» проходит,
    // кусок кампании в сейве не пуст.
    kdgame::logic::pol::runtime::install(kdgame::logic::pol::runtime::PolRuntime::from_sources(
        vec![("probe.act".to_owned(), b"counter nturns;".to_vec())],
    ));

    let mut scene = real_h_house();
    let (hacker, robot) = hacker_and_robot(&scene);
    hack_the_robot(&mut scene, hacker, robot);
    assert_eq!(scene.debug_hack_vehicle_roster(), &[robot]);

    let data = scene
        .snapshot()
        .expect("покоящийся мир снимается (гейт §4 пройден)");
    // ≙ запись sub_56D630: eid списка, по порядку добавления.
    assert_eq!(data.hacked_vehicles.as_deref(), Some(&[robot][..]));

    // «Новый процесс»: синглтоны снесены, та же кампания-проба поднята снова (приём
    // parity_saves: пересборка реестра лоадом идёт из УСТАНОВЛЕННОГО рантайма, и
    // поиндексные куски обязаны сойтись), затем лоад из сейва — тот же тракт
    // `GameScene::load_saved_debug_with_progress`, что у parity_saves.
    kdgame::logic::pol::runtime::reset();
    kdgame::logic::campaign::reset();
    kdgame::logic::kills::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
    kdgame::level::entities::reset_for_tests();
    kdgame::logic::pol::runtime::install(kdgame::logic::pol::runtime::PolRuntime::from_sources(
        vec![("probe.act".to_owned(), b"counter nturns;".to_vec())],
    ));
    let restored = GameScene::load_saved_debug_with_progress(
        Rc::clone(&assets),
        &data,
        &DebugOptions::default(),
        &SystemConfig::default(),
        &mut |_tick| {},
    )
    .expect("лоад из сейва — обычный вход + перезапись");

    assert_eq!(
        restored.debug_hack_vehicle_roster(),
        &[robot],
        "список восстановлен из сейва (sub_56D630, чтение)"
    );
    let rows = restored.debug_hud_vehicle_rows();
    assert_eq!(rows.len(), 1, "и панель снова занята");
    assert_eq!(rows[0].body, robot);
}

/// Корпус-гейт: шипнутый `VehicleMonitor.txt` — 4 виджета + фон `car.tga`, регион
/// 154×66 (`485,0,639,66`), якорь `right_top`, `icon` — 2 состояния с `car_push.tga`.
#[test]
fn the_shipped_vehicle_monitor_sheet_measures_up() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let bytes = std::fs::read(assets.screen_file("VehicleMonitor"))
        .expect("Scripts/interface/VehicleMonitor.txt читается");
    let screen =
        kdgame::logic::interface::Screen::parse("VehicleMonitor.txt", &bytes).expect("парсится");
    // Фоновая строка листа — не виджет (картинка листа), виджетов три.
    assert_eq!(screen.widgets.len(), 3, "health + movepoints + icon");
    let names: Vec<&str> = screen
        .widgets
        .iter()
        .map(|widget| widget.name.as_str())
        .collect();
    assert_eq!(names, ["health", "movepoints", "icon"]);
    assert_eq!(
        screen.image.as_deref(),
        Some("pictures/interface/GameScreen/car.tga")
    );
    for name in ["health", "movepoints", "icon"] {
        let widget = screen.widget(name).expect(name);
        assert_eq!(widget.link, kdgame::logic::interface::Link::RightTop);
    }
    // Лист `485,0,639,66` — ширина 154: её вычитает раскладка значков (`sub_4681A0`).
    let (left, top, right, bottom) = screen.sheet.bounds();
    assert_eq!((left, top, right, bottom), (485, 0, 639, 66));
}
