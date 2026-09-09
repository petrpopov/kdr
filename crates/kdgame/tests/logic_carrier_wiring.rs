//! ⭐ **Задача `N2`: носителя и пассажиров гоняет НАСТОЯЩАЯ игра.**
//!
//! `docs/REGLAMENT.md` §6, дефект №1 — «написано, доказано, не вызывается». Устройство самой
//! стратегии экипажа доказано проверками модуля [`kdgame::logic::carrier`] (там же мутации, на
//! которых они краснеют); здесь каждая проверка грузит настоящую карту, ставит машину настоящим
//! глаголом `spawnz` из очереди актов и дальше ходит по настоящим дверям сцены.
//!
//! | путь | у оригинала |
//! |---|---|
//! | посадка + пара битов места | `sub_581EC0` → `sub_51FAD0` |
//! | «нельзя сесть в чужую машину» | слот 3 `sub_5804D0` |
//! | высадка всех на свободные клетки | `sub_598770` → `sub_515920` → слот 5 `sub_5814D0` |
//! | гибель машины уносит экипаж | `sub_5824F0` → `sub_518BC0` |
//! | номер носителя ушёл — пассажиры на карте | `sub_51F590` + `sub_51FAD0(…, 0)` |
//!
//! Карта — `h_house`: в её таблице расстановки строка `armored_vechicle` стоит с ПУСТОЙ фазой,
//! то есть ставится только скриптом (`spawnz`), ровно как это делает вступительная сцена
//! `first_scene_act`. Её сторона в данных — `enemy`, поэтому пассажиров ей дают из врагов той же
//! стороны: слот 3 у оригинала пускает либо в ничейный носитель, либо в носитель СВОЕЙ стороны.

use kdgame::level::scene::{BusDispatch, BusKind, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::observers::EntityEvent;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::logic::registry::{
    ANY_KIND, ANY_PLACE, ANY_TEAM, KIND_PEOPLE, PLACE_IN_CARRIER, PLACE_ON_MAP, TEAM_ENEMY,
};
use kdgame::logic::spawn::Section;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Настоящие кадры уровня: тот же вызов, что делает оконный цикл.
fn run_frames(scene: &mut GameScene, frames: usize) -> Vec<BusDispatch> {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut log = scene.debug_drain_bus_log();
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
        log.extend(scene.debug_drain_bus_log());
    }
    log
}

/// `h_house` с очередью актов, поставившей на карту бронированный автобус — тот же глагол
/// `spawnz`, которым это делает вступительная сцена игры.
fn h_house_with_a_bus() -> Option<(GameScene, usize)> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "n2.act".to_owned(),
        b"strigger n2_bus = context(h_house,0) : spawnz(armored_vechicle).\n".to_vec(),
    )]));
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "h_house").ok()?;
    run_frames(&mut scene, 12);
    let bus = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "armored_vechicle")
        .map(|(number, _)| number)?;
    Some((scene, bus))
}

/// Номера врагов-людей, которых можно сажать в машину стороны `enemy`.
fn enemy_people(scene: &GameScene) -> Vec<usize> {
    scene
        .entities()
        .walk(KIND_PEOPLE, u32::from(TEAM_ENEMY), ANY_PLACE)
        .map(|(number, _)| number)
        .collect()
}

fn walked(scene: &GameScene, place: u32) -> Vec<usize> {
    scene
        .entities()
        .walk(ANY_KIND, ANY_TEAM, place)
        .map(|(number, _)| number)
        .collect()
}

/// ⭐ **Посадка переводит тело из обхода «на карте» в обход «внутри носителя», и ровно один раз
/// шлёт по его шине код `7`.**
///
/// `[ДИЗ 0x51FAEA/0x51FB00]` — пара битов взаимоисключающая; `[ДИЗ 0x51FB1A: cmp esi, [ecx+8]]` —
/// оповещение уходит, только если слово изменилось.
///
/// ⛔ КРАСНЕЕТ на реализации, где `0x10000` и `0x20000` не взаимоисключающие: пассажир остался бы
/// в обеих выдачах разом.
#[test]
fn boarding_moves_the_passenger_from_the_on_map_walk_into_the_in_carrier_walk() {
    let Some((mut scene, bus)) = h_house_with_a_bus() else {
        return;
    };
    let passenger = *enemy_people(&scene)
        .first()
        .expect("на h_house при фазе 0 стоят враги");
    assert!(walked(&scene, PLACE_ON_MAP).contains(&passenger));
    assert!(!walked(&scene, PLACE_IN_CARRIER).contains(&passenger));

    let _ = scene.debug_drain_bus_log();
    assert!(
        scene.debug_board_carrier(bus, passenger),
        "слот 3 отказал: сторона автобуса и сторона врага обязаны совпасть (обе `enemy`)"
    );

    assert_eq!(scene.debug_body_carrier(passenger), Some(bus));
    assert_eq!(scene.debug_crew_count(bus), 1);
    assert!(
        !walked(&scene, PLACE_ON_MAP).contains(&passenger),
        "пассажир всё ещё выдаётся обходом «сама на карте»: биты не взаимоисключающие"
    );
    assert!(walked(&scene, PLACE_IN_CARRIER).contains(&passenger));

    // ⭐ Оповещений `7` на посадку РОВНО ДВА, и порядок их несущий: сперва по шине ПАССАЖИРА
    // (изнутри `sub_51FAD0`, слот 4), потом по шине НОСИТЕЛЯ (хвост `sub_516E60`, безусловный).
    //
    // ⛔ КРАСНЕЕТ на реализации без хвоста `sub_516E60` — том виде, в каком посадка и была
    // написана: ушло бы одно оповещение, по шине пассажира.
    let sevens: Vec<Option<usize>> = scene
        .debug_drain_bus_log()
        .into_iter()
        .filter(|entry| {
            entry.bus == BusKind::Entity && entry.code == EntityEvent::PLACE_CHANGED.raw()
        })
        .map(|entry| entry.sender)
        .collect();
    assert_eq!(
        sevens,
        vec![Some(passenger), Some(bus)],
        "код 7 ушёл не тем шинам либо не в том порядке"
    );

    // ⭐ Вместимость проверяет ОТДЕЛЬНАЯ дверь, и она же не пускает вторую посадку того же тела.
    assert!(
        !scene.debug_board_carrier(bus, passenger),
        "тот же боец сел дважды: слот 3 не спросил «уже сидит?»"
    );
    assert_eq!(scene.debug_crew_count(bus), 1);
    kdgame::logic::squad::roster::reset();
}

/// ⭐ **В чужую машину сесть нельзя** — второе условие слота 3 `sub_5804D0`
/// (`[ДИЗ 0x580503..0x58050A]`): сторона носителя равна `1` либо совпадает со стороной пассажира.
///
/// ⛔ КРАСНЕЕТ на реализации без сверки сторон: боец отряда уехал бы во вражеском автобусе.
///
/// ⚠️ KDR-144 (п.4, скриптовый спавн техники): после разбора трамвая скриптовый `spawnz` НЕ
/// применяет `team` строки — слово остаётся «ничьим» (`1`), как у оригинала. «Вражескую» машину
/// для проверки сверки сторон тест выставляет слову сам — тем значением, которое до того несла
/// строка расстановки.
#[test]
fn a_player_body_cannot_board_an_enemy_carrier() {
    let Some((mut scene, bus)) = h_house_with_a_bus() else {
        return;
    };
    assert!(
        scene.debug_set_body_team(bus, TEAM_ENEMY),
        "слово автобуса переводится во вражескую сторону тестовым швом"
    );
    let ours = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    assert!(
        !scene.debug_board_carrier(bus, ours),
        "наш боец сел во вражескую машину: сверки сторон нет"
    );
    assert_eq!(scene.debug_body_carrier(ours), None);
    assert_eq!(scene.debug_crew_count(bus), 0);
    kdgame::logic::squad::roster::reset();
}

/// ⭐ **Высадка всех ставит каждого пассажира на СВОЮ свободную клетку вокруг габарита и опустошает
/// экипаж** ≙ `sub_598770`.
///
/// ⚠️ **Про третью маску эта проверка НИЧЕГО не доказывает, и обещать обратное нельзя.**
/// `sub_598770` после обхода ещё раз сверяет носителя по номеру (`[ДИЗ 0x598898]`), и порт делает
/// то же самое, — значит маску можно расширить до `0x3B0000` без единого красного теста. Маска
/// различима у `sub_566740`, и проверка на неё стоит там
/// (`a_seated_squad_member_contributes_no_hex_mask_because_pass_three_is_narrower`).
#[test]
fn dropping_every_passenger_empties_the_crew_and_puts_them_on_free_cells() {
    let Some((mut scene, bus)) = h_house_with_a_bus() else {
        return;
    };
    let enemies = enemy_people(&scene);
    let aboard: Vec<usize> = enemies.into_iter().take(3).collect();
    assert!(aboard.len() >= 2, "нужны хотя бы двое пассажиров");
    for &passenger in &aboard {
        assert!(scene.debug_board_carrier(bus, passenger));
    }
    assert_eq!(scene.debug_crew_count(bus), aboard.len() as u32);
    let bus_hex = scene.body(bus).hex;

    assert!(
        scene.debug_drop_all_passengers(bus),
        "высадка не состоялась"
    );

    assert_eq!(scene.debug_crew_count(bus), 0, "экипаж не опустел");
    assert!(
        walked(&scene, PLACE_IN_CARRIER).is_empty(),
        "кто-то остался под маской «внутри носителя»"
    );
    let mut cells = Vec::new();
    for &passenger in &aboard {
        assert_eq!(scene.debug_body_carrier(passenger), None);
        assert!(walked(&scene, PLACE_ON_MAP).contains(&passenger));
        let hex = scene.body(passenger).hex;
        assert_ne!(hex, bus_hex, "пассажира поставили в саму машину");
        cells.push(hex);
    }
    // ⚠️ Совпасть две клетки МОГУТ, и это верность, а не дефект: `sub_55C560` пишет пометку `-2`,
    // но не читает её ни одной инструкцией, а стоимость берёт у клетки-источника — значит клетка,
    // соседняя сразу с двумя клетками габарита, лежит в списке ДВАЖДЫ, и жребий способен вынуть её
    // оба раза. Проверять здесь уникальность значило бы требовать от порта поведения, которого у
    // оригинала нет.
    assert_eq!(cells.len(), aboard.len());
    // А вот повторная высадка уже пустой машины не делает НИЧЕГО — условие цикла `sub_598770` это
    // «пока в носителе кто-то есть» (`[ДИЗ 0x598830]`, `[ДИЗ 0x598953]`).
    assert!(
        !scene.debug_drop_all_passengers(bus),
        "высадка пустой машины отчиталась о работе: цикл крутится не по числу экипажа"
    );
    kdgame::logic::squad::roster::reset();
}

/// ⭐ **Погибла машина — выбывает и экипаж** ≙ `sub_5824F0` внутри стратегии гибели техники.
///
/// Ввод настоящий: тот же [`GameScene::debug_kill_body`], которым кончают выстрел и взрыв.
///
/// ⛔ КРАСНЕЕТ на реализации, где отбор потерял сверку носителя: под обход попали бы все люди
/// карты, и смерть автобуса унесла бы половину уровня (проверено мутацией).
///
/// ⚠️ А про саму третью маску проверка не доказывает ничего: `sub_5824F0` тоже сверяет носителя
/// по номеру после обхода (`[ДИЗ 0x58262D]`), так что расширение маски до `0x3B0000` наблюдаемого
/// поведения не меняет — ни у порта, ни у оригинала.
#[test]
fn killing_the_carrier_retires_its_whole_crew() {
    let Some((mut scene, bus)) = h_house_with_a_bus() else {
        return;
    };
    let aboard: Vec<usize> = enemy_people(&scene).into_iter().take(2).collect();
    for &passenger in &aboard {
        assert!(scene.debug_board_carrier(bus, passenger));
    }
    let outside: Vec<usize> = enemy_people(&scene)
        .into_iter()
        .filter(|number| !aboard.contains(number))
        .collect();
    assert!(!outside.is_empty(), "нужен хоть кто-то СНАРУЖИ машины");

    scene.debug_kill_body(bus, None);

    for &passenger in &aboard {
        assert!(
            scene.entities().payload(passenger).is_none(),
            "пассажир {passenger} пережил гибель машины"
        );
    }
    for number in outside {
        assert!(
            scene.entities().payload(number).is_some(),
            "тело {number} снаружи машины унесло вместе с экипажем: маска обхода шире 0x20000"
        );
    }
    kdgame::logic::squad::roster::reset();
}

/// ⭐ **Номер НОСИТЕЛЯ освободился — пассажиры возвращаются на карту, а не «сидят» в новом
/// жильце слота.**
///
/// У оригинала поле «носитель» — указатель (`sub_515EE0`), и удалённая сущность не равна никому;
/// у порта там НОМЕР, а номера переиспользуются (`[ДИЗ 0x516EB7]` — первый свободный слот).
///
/// Ввод настоящий — глагол `disappear(X)` очереди актов, тот самый, которым `_bus_turn.act` каждый
/// ход снимает автобусы. ⛔ Через гибель это НЕ проверить: стратегия гибели техники уносит весь
/// экипаж (`sub_5824F0`), и цикл-сирота не отработал бы ни разу — прежняя редакция этой проверки
/// была зелена при любой реализации.
#[test]
fn a_disappearing_carrier_puts_its_passengers_back_on_the_map() {
    let Some((mut scene, bus)) = h_house_with_a_bus() else {
        return;
    };
    let aboard: Vec<usize> = enemy_people(&scene).into_iter().take(2).collect();
    assert!(aboard.len() >= 2, "нужны хотя бы двое пассажиров");
    for &passenger in &aboard {
        assert!(scene.debug_board_carrier(bus, passenger));
    }
    assert_eq!(scene.debug_crew_count(bus), aboard.len() as u32);
    assert!(!walked(&scene, PLACE_IN_CARRIER).is_empty());

    let taken = scene.disappear("armored_vechicle");
    assert!(taken > 0, "глагол не унёс с карты ни одного автобуса");
    assert!(
        scene.entities().payload(bus).is_none(),
        "автобус остался в реестре -- дальше мерили бы не то"
    );

    for &passenger in &aboard {
        assert!(
            scene.entities().payload(passenger).is_some(),
            "пассажир {passenger} исчез вместе с носителем: disappear -- не гибель"
        );
        assert_eq!(
            scene.debug_body_carrier(passenger),
            None,
            "тело {passenger} всё ещё ссылается на снятый номер {bus}"
        );
        assert!(
            walked(&scene, PLACE_ON_MAP).contains(&passenger),
            "тело {passenger} не вернулось под маску «сама на карте»"
        );
    }
    assert!(
        walked(&scene, PLACE_IN_CARRIER).is_empty(),
        "кто-то остался под маской «внутри носителя» без носителя"
    );
    kdgame::logic::squad::roster::reset();
}

/// ⭐ **Вторая сторона: ушёл ПАССАЖИР — носитель не остаётся с мёртвым водителем и завышенным
/// экипажем.**
///
/// У оригинала это невыразимо: слот 5 (`sub_5814D0`) отрабатывает на всяком выбывании через
/// `sub_515920`, а поле «носитель» там указатель. У порта дверь одна —
/// `GameScene::leave_any_carrier`, и зовётся она перед снятием записи обоими путями.
///
/// ⛔ КРАСНЕЕТ на реализации, где эту сторону не закрыли: счётчик экипажа остался бы `2`, а место
/// водителя — занятым номером, который вот-вот достанется новому телу.
#[test]
fn a_disappearing_passenger_leaves_the_carrier_a_seat_lighter() {
    let Some((mut scene, bus)) = h_house_with_a_bus() else {
        return;
    };
    // Сажаем ОБОИХ контролёров: `disappear` унесёт их разом, а третьего оставит.
    let aboard: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == "controller")
        .map(|(number, _)| number)
        .collect();
    assert!(!aboard.is_empty(), "на h_house при фазе 0 стоят controller");
    let extra = *enemy_people(&scene)
        .iter()
        .find(|number| !aboard.contains(number))
        .expect("нужен ещё один враг, который останется");
    for &passenger in aboard.iter().chain(std::iter::once(&extra)) {
        assert!(scene.debug_board_carrier(bus, passenger));
    }
    let before = scene.debug_crew_count(bus);
    assert_eq!(before as usize, aboard.len() + 1);

    let taken = scene.disappear("controller");
    assert_eq!(taken, aboard.len(), "глагол унёс не тех");

    assert_eq!(
        scene.debug_crew_count(bus),
        before - aboard.len() as u32,
        "счётчик экипажа не уменьшился: ушедший пассажир не слез с носителя"
    );
    assert_eq!(
        scene.debug_body_carrier(extra),
        Some(bus),
        "оставшийся пассажир слез вместе с чужими"
    );
    assert!(
        scene
            .debug_driver_of(bus)
            .is_none_or(|driver| driver != aboard[0]),
        "за рулём остался снятый номер"
    );
    kdgame::logic::squad::roster::reset();
}

/// Спутник: на карте, где ни один носитель никого не везёт, обход `0x20000` пуст, а обход
/// `0x10000` выдаёт всех. Без этого «пусто» выше объяснялось бы немотой обхода.
#[test]
fn with_nobody_aboard_the_in_carrier_walk_is_empty_and_the_on_map_walk_is_everybody() {
    let Some((scene, _bus)) = h_house_with_a_bus() else {
        return;
    };
    let everybody: Vec<usize> = scene
        .entities()
        .walk(ANY_KIND, ANY_TEAM, ANY_PLACE)
        .map(|(number, _)| number)
        .collect();
    assert!(!everybody.is_empty());
    assert_eq!(walked(&scene, PLACE_ON_MAP), everybody);
    assert!(walked(&scene, PLACE_IN_CARRIER).is_empty());
    assert!(scene
        .bodies()
        .any(|(_, placement)| placement.section == Section::Vehicles));
    kdgame::logic::squad::roster::reset();
}

/// ⭐ `R7`: **пассажир внутри носителя КЛЕТКУ НЕ ЗАНИМАЕТ.**
///
/// `[ДИЗ 0x517367: test byte ptr [esi+0xa], 1]` — покадровая синхронизация (`sub_50FC80` →
/// `sub_517360`) пишет тело в клетку сетки только при взведённом бите `0x10000` («сама на карте»);
/// у пассажира взведён взаимоисключающий `0x20000`. До `R7` занятость строилась широким обходом, и
/// севший в машину боец продолжал держать свою прежнюю клетку — по ней нельзя было ни пройти, ни
/// встать.
///
/// ⛔ КРАСНЕЕТ на широком обходе: верните `self.bodies()` в `occupancy_by_hex` — клетка останется
/// занятой.
#[test]
fn a_passenger_inside_a_carrier_stops_holding_its_own_cell() {
    let Some((mut scene, bus)) = h_house_with_a_bus() else {
        return;
    };
    let passenger = *enemy_people(&scene)
        .first()
        .expect("на h_house при фазе 0 стоят враги");
    let hex = scene.try_body(passenger).expect("номер взят из обхода").hex;
    assert_eq!(
        scene.debug_occupant_of_hex(hex),
        Some(passenger),
        "до посадки клетка держится самим бойцом"
    );

    assert!(
        scene.debug_board_carrier(bus, passenger),
        "слот 3 отказал: сторона автобуса и сторона врага обязаны совпасть"
    );

    assert_ne!(
        scene.debug_occupant_of_hex(hex),
        Some(passenger),
        "боец сел в машину, а его прежняя клетка всё ещё числится за ним"
    );
}
