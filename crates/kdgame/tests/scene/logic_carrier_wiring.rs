//! **Носителя и пассажиров гоняет НАСТОЯЩАЯ игра.** Устройство стратегии экипажа доказано
//! проверками [`kdgame::logic::carrier`] (там мутации); здесь каждая проверка грузит настоящую
//! карту, ставит машину настоящим `spawnz` из очереди актов и ходит по настоящим дверям сцены.
//! `h_house`: строка `armored_vechicle` с ПУСТОЙ фазой — ставится только скриптом (как
//! вступительная `first_scene_act`); сторона в данных — `enemy`, поэтому пассажиры — враги той же
//! стороны (слот 3 оригинала пускает в ничейный носитель или СВОЕЙ стороны).
//!
//! | путь | у оригинала |
//! |---|---|
//! | посадка + пара битов места | `sub_581EC0` → `sub_51FAD0` |
//! | «нельзя сесть в чужую машину» | слот 3 `sub_5804D0` |
//! | высадка всех на свободные клетки | `sub_598770` → `sub_515920` → слот 5 `sub_5814D0` |
//! | гибель машины уносит экипаж | `sub_5824F0` → `sub_518BC0` |
//! | номер носителя ушёл — пассажиры на карте | `sub_51F590` + `sub_51FAD0(…, 0)` |

use crate::common::game_dir;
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
use std::rc::Rc;
use std::time::Duration;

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

/// **Посадка переводит тело из обхода «на карте» в «внутри носителя» и ровно один раз шлёт по его
/// шине код `7`.** `[ДИЗ 0x51FAEA/0x51FB00]` — пара битов взаимоисключающая; `[ДИЗ 0x51FB1A: cmp
/// esi, [ecx+8]]` — оповещение, только если слово изменилось. ⛔ КРАСНЕЕТ, когда `0x10000` и
/// `0x20000` не взаимоисключающие: пассажир остался бы в обеих выдачах.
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

    // Оповещений `7` на посадку РОВНО ДВА, порядок несущий: по шине ПАССАЖИРА (из `sub_51FAD0`,
    // слот 4), затем НОСИТЕЛЯ (хвост `sub_516E60`, безусловный). ⛔ КРАСНЕЕТ без хвоста `sub_516E60`
    // — каким посадка и была написана: ушло бы одно.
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

    // Вместимость проверяет ОТДЕЛЬНАЯ дверь, и она же не пускает вторую посадку того же тела.
    assert!(
        !scene.debug_board_carrier(bus, passenger),
        "тот же боец сел дважды: слот 3 не спросил «уже сидит?»"
    );
    assert_eq!(scene.debug_crew_count(bus), 1);
    kdgame::logic::squad::roster::reset();
}

/// **В чужую машину сесть нельзя** — второе условие слота 3 `sub_5804D0`
/// (`[ДИЗ 0x580503..0x58050A]`): сторона носителя равна `1` либо совпадает со стороной пассажира.
/// ⛔ КРАСНЕЕТ на реализации без сверки сторон: боец отряда уехал бы во вражеском автобусе. ⚠️ После
/// разбора трамвая скриптовый `spawnz` НЕ применяет `team` строки — слово остаётся «ничьим» (`1`),
/// как у оригинала; «вражескую» машину тест выставляет слову сам.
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

/// **Высадка всех ставит каждого пассажира на СВОЮ свободную клетку вокруг габарита и опустошает
/// экипаж** ≙ `sub_598770`. ⚠️ Про третью маску проверка НИЧЕГО не доказывает: `sub_598770` после
/// обхода сверяет носителя по номеру (`[ДИЗ 0x598898]`), порт тоже — маску можно расширить до
/// `0x3B0000` без красного теста; она различима у `sub_566740`, там и проверка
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
    // ⚠️ Две клетки МОГУТ совпасть — это верность: `sub_55C560` пишет пометку `-2`, но не читает
    // её, стоимость берёт у клетки-источника — соседняя с двумя клетками габарита клетка лежит в
    // списке ДВАЖДЫ, и жребий способен вынуть её оба раза.
    assert_eq!(cells.len(), aboard.len());
    // А вот повторная высадка уже пустой машины не делает НИЧЕГО — условие цикла `sub_598770` это
    // «пока в носителе кто-то есть» (`[ДИЗ 0x598830]`, `[ДИЗ 0x598953]`).
    assert!(
        !scene.debug_drop_all_passengers(bus),
        "высадка пустой машины отчиталась о работе: цикл крутится не по числу экипажа"
    );
    kdgame::logic::squad::roster::reset();
}

/// **Погибла машина — выбывает и экипаж** ≙ `sub_5824F0` в стратегии гибели техники. ⛔ КРАСНЕЕТ,
/// когда отбор потерял сверку носителя: под обход попали бы все люди карты, смерть автобуса унесла
/// бы пол-уровня (мутацией). ⚠️ Про третью маску проверка не доказывает ничего: `sub_5824F0` тоже
/// сверяет носителя по номеру (`[ДИЗ 0x58262D]`), расширение до `0x3B0000` поведения не меняет ни у
/// порта, ни у оригинала.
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

/// **Номер НОСИТЕЛЯ освободился — пассажиры возвращаются на карту, а не «сидят» в новом жильце
/// слота.** У оригинала «носитель» — указатель (`sub_515EE0`), удалённая сущность не равна никому;
/// у порта — НОМЕР, а номера переиспользуются (`[ДИЗ 0x516EB7]`). ⛔ Через гибель не проверить:
/// стратегия гибели техники уносит весь экипаж (`sub_5824F0`), цикл-сирота не отработал бы ни разу
/// — прежняя редакция была зелена при любой реализации.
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

/// **Ушёл ПАССАЖИР — носитель не остаётся с мёртвым водителем и завышенным экипажем.** У оригинала
/// невыразимо: слот 5 (`sub_5814D0`) на всяком выбывании через `sub_515920`, «носитель» —
/// указатель. ⛔ КРАСНЕЕТ без этой стороны: счётчик экипажа остался бы `2`, а место водителя —
/// занятым номером, который достанется новому телу.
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

/// **Пассажир внутри носителя КЛЕТКУ НЕ ЗАНИМАЕТ.** `[ДИЗ 0x517367: test byte ptr [esi+0xa], 1]` —
/// покадровая синхронизация (`sub_50FC80` → `sub_517360`) пишет тело в клетку только при бите
/// `0x10000` («сама на карте»); у пассажира — взаимоисключающий `0x20000`. ⛔ КРАСНЕЕТ на широком
/// обходе (`self.bodies()` в `occupancy_by_hex`): севший боец держал бы прежнюю клетку, ни пройти,
/// ни встать.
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
