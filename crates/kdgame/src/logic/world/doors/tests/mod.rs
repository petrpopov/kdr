use super::*;
use crate::logic::grid::{Hex, HexProperty};

/// A 3x3 grid, everything walled, the middle hex a door `door4`.
fn walled_grid() -> Grid {
    let mut hexes = Vec::new();
    for y in 0..3usize {
        for x in 0..3usize {
            hexes.push(Hex {
                center: [x as f32, y as f32, 0.0],
                costs: [SHUT_COST; EDGES],
                property: (x == 1 && y == 1).then_some(0),
            });
        }
    }
    Grid {
        level: "test".to_owned(),
        width: 3,
        height: 3,
        hex_size: 1.0,
        hexes,
        properties: vec![HexProperty {
            maneuver_object_name: "door4".to_owned(),
            // Флаг двери — `DynamicManeuverability` перед `ManObjName`; следующий за ним равен `0` на всех 31 сетке.
            height_dynamic_maneuverability: 1,
            ..HexProperty::default()
        }],
    }
}

/// A 5x3 open grid with a door at `(1, 1)` and a lift at `(3, 1)`; only the door carries the flag, as
/// shipped grids write them (`prison`: `DynHeight:1 / HeightObjName:Lift / DynamicManeuverability:0 / ManObjName:Lift`).
fn grid_with_a_door_and_a_lift() -> Grid {
    // Hexes are stored X-MAJOR (`Grid::index` is `x * height + y`).
    let mut hexes = Vec::new();
    for x in 0..5usize {
        for y in 0..3usize {
            hexes.push(Hex {
                center: [x as f32, y as f32, 0.0],
                costs: [OPEN_COST; EDGES],
                property: match (x, y) {
                    (1, 1) => Some(0),
                    (3, 1) => Some(1),
                    _ => None,
                },
            });
        }
    }
    Grid {
        level: "test".to_owned(),
        width: 5,
        height: 3,
        hex_size: 1.0,
        hexes,
        properties: vec![
            HexProperty {
                maneuver_object_name: "door4".to_owned(),
                height_dynamic_maneuverability: 1,
                ..HexProperty::default()
            },
            HexProperty {
                dynamic_height: true,
                height_object_name: "lift".to_owned(),
                maneuver_object_name: "lift".to_owned(),
                ..HexProperty::default()
            },
        ],
    }
}

/// Сетка с флагированной дверью `door4`, нефлагированным проёмом `edoor` (2 клетки, как вход жилого
/// дома h_house) и нефлагированным баком `garbagesack01`; всё открыто.
fn grid_with_doorway_and_furniture() -> Grid {
    let mut hexes = Vec::new();
    for x in 0..7usize {
        for y in 0..3usize {
            hexes.push(Hex {
                center: [x as f32, y as f32, 0.0],
                costs: [OPEN_COST; EDGES],
                property: match (x, y) {
                    (1, 1) => Some(0),          // door4, с флагом
                    (2, 1) | (3, 1) => Some(1), // edoor, без флага
                    (5, 1) => Some(2),          // бак, без флага
                    _ => None,
                },
            });
        }
    }
    Grid {
        level: "test".to_owned(),
        width: 7,
        height: 3,
        hex_size: 1.0,
        hexes,
        properties: vec![
            HexProperty {
                maneuver_object_name: "door4".to_owned(),
                height_dynamic_maneuverability: 1,
                ..HexProperty::default()
            },
            HexProperty {
                maneuver_object_name: "edoor".to_owned(),
                ..HexProperty::default()
            },
            HexProperty {
                maneuver_object_name: "garbagesack01".to_owned(),
                ..HexProperty::default()
            },
        ],
    }
}

/// Реестр оригинала берёт только флагированные блоки: нефлагированные проём (`edoor`) и бак (`garbagesack01`) в него не попадают, их клетки остаются такими, как записал редактор {ДИЗ sub_532750}.
#[test]
fn only_flagged_blocks_enter_the_registry() {
    let cells = DoorCells::from_grid(&grid_with_doorway_and_furniture());
    assert_eq!(cells.cells("door4"), [(1, 1)], "флаг — рука оригинала");
    assert!(cells.cells("edoor").is_empty(), "проём — не реестр");
    assert!(cells.cells("garbagesack01").is_empty(), "метка — не стена");

    let mut grid = grid_with_doorway_and_furniture();
    Doors::from_grid(&grid).seal_all(&mut grid);
    let solid = |grid: &Grid, x: usize, y: usize| {
        grid.hex(x, y)
            .expect("гекс на карте")
            .costs
            .iter()
            .all(|&cost| cost >= hex::MOVE_BLOCK_THRESHOLD)
    };
    assert!(!solid(&grid, 2, 1) && !solid(&grid, 3, 1), "edoor открыт");
    assert!(!solid(&grid, 5, 1), "бак проходим, как в данных");
    assert!(solid(&grid, 1, 1), "door4 запечатан флагом");
}

/// Запечатывает владелец-размещение: имя реестра без владельца остаётся открытым проёмом ({ДИЗ 0x436100}), с владельцем — запечатано.
#[test]
fn a_registry_name_is_sealed_only_when_something_owns_it() {
    let mut grid = grid_with_doorway_and_furniture();
    let doors = Doors::from_grid(&grid);
    doors.seal_owned(&mut grid, |_| false);
    let shut = |grid: &Grid| {
        grid.hex(1, 1)
            .expect("гекс на карте")
            .costs
            .iter()
            .all(|&cost| cost >= hex::MOVE_BLOCK_THRESHOLD)
    };
    assert!(!shut(&grid), "владельца нет — проём остался открытым");
    doors.seal_owned(&mut grid, |name| name == "door4");
    assert!(shut(&grid), "владелец есть — запечатано");
}

#[test]
fn opening_writes_both_ends_of_every_edge() {
    let mut grid = walled_grid();
    let cells = DoorCells::from_grid(&grid);
    assert_eq!(cells.cells("Door4"), [(1, 1)], "lookup is case-insensitive");
    write_edges(&mut grid, &[(1, 1)], true);
    let centre = grid.index(1, 1).unwrap();
    assert_eq!(grid.hexes[centre].costs, [OPEN_COST; EDGES]);
    // Встречное ребро соседа: без него дверь была бы односторонней стеной.
    for dir in 0..EDGES {
        let (nx, ny) = hex::neighbour(1, 1, dir).expect("interior hex has six neighbours");
        let neighbour = grid.index(nx, ny).expect("inside a 3x3");
        assert_eq!(
            grid.hexes[neighbour].costs[hex::opposite(dir)],
            OPEN_COST,
            "return edge of direction {dir}"
        );
        // Сдвинулось только встречное ребро; остальные пять рёбер соседа целы.
        let moved = grid.hexes[neighbour]
            .costs
            .iter()
            .filter(|&&cost| cost == OPEN_COST)
            .count();
        assert_eq!(moved, 1, "neighbour of direction {dir}");
    }
}

#[test]
fn shutting_writes_the_wall_cost_back_on_both_ends() {
    let mut grid = walled_grid();
    write_edges(&mut grid, &[(1, 1)], true);
    write_edges(&mut grid, &[(1, 1)], false);
    let centre = grid.index(1, 1).unwrap();
    assert_eq!(grid.hexes[centre].costs, [SHUT_COST; EDGES]);
    let (nx, ny) = hex::neighbour(1, 1, 0).unwrap();
    let neighbour = grid.index(nx, ny).unwrap();
    assert_eq!(grid.hexes[neighbour].costs[hex::opposite(0)], SHUT_COST);
    // Два значения, которые пишет оригинал, не взаимозаменяемы: `100` выше порога блокировки, `0` свободен.
    assert_eq!((OPEN_COST, SHUT_COST), (0, 100));
    assert_eq!(
        (
            SHUT_COST >= hex::MOVE_BLOCK_THRESHOLD,
            OPEN_COST >= hex::MOVE_BLOCK_THRESHOLD
        ),
        (true, false),
        "a shut edge must read as a wall and an open one must not"
    );
}

#[test]
fn an_edge_with_no_neighbour_stays_shut_even_when_opening() {
    // Угловой гекс: четыре из шести соседей за краем сетки; `0x437275` пишет на этих рёбрах `100`
    // безусловно, так что открытие оставляет их стенами. Паники быть не должно.
    let mut grid = walled_grid();
    write_edges(&mut grid, &[(0, 0)], true);
    let corner = grid.index(0, 0).unwrap();
    let opened = grid.hexes[corner]
        .costs
        .iter()
        .filter(|&&cost| cost == OPEN_COST)
        .count();
    assert_eq!(opened, 2, "only the two edges with a real neighbour open");
    for dir in 0..EDGES {
        let neighbour = hex::neighbour(0, 0, dir).and_then(|(nx, ny)| grid.index(nx, ny));
        let expected = if neighbour.is_some() {
            OPEN_COST
        } else {
            SHUT_COST
        };
        assert_eq!(
            grid.hexes[corner].costs[dir], expected,
            "corner edge {dir}, neighbour {neighbour:?}"
        );
    }
}

#[test]
fn a_lift_is_not_a_door_even_though_it_names_an_object() {
    // `ManObjName` один пускал лифты в реестр дверей, и взрыв рядом открывал лифт как дверь (6 карт с именованным лифтом).
    let grid = grid_with_a_door_and_a_lift();
    let cells = DoorCells::from_grid(&grid);
    let names: Vec<&str> = cells.names().collect();
    assert_eq!(names, ["door4"], "the lift must not be in the registry");
    assert_eq!(cells.cells("door4"), [(1, 1)]);
    assert!(cells.cells("lift").is_empty());
    // Гекс лифта действительно называет объект, тест не пустой.
    let lift = grid
        .hex(3, 1)
        .and_then(|hex| grid.property_of(hex))
        .unwrap();
    assert_eq!(lift.maneuver_object_name, "lift");
    assert_eq!(lift.height_dynamic_maneuverability, 0);
}

#[test]
fn a_height_name_without_dynheight_is_not_a_lift() {
    // `battlemasters_factory` (ВЗ): рядом с дверью `DOOR08` клетки несут `HeightObjName:door08` при `DynHeight:0`.
    // Лифт-двойник с именем двери перехватывал клик и юз — из зала высадки было не выйти.
    let mut grid = grid_with_a_door_and_a_lift();
    grid.properties.push(HexProperty {
        height_object_name: "door4".to_owned(),
        ..HexProperty::default()
    });
    let junk = grid.index(2, 1).unwrap();
    grid.hexes[junk].property = Some(2);
    let lifts = LiftCells::from_grid(&grid);
    assert_eq!(lifts.names().collect::<Vec<_>>(), ["lift"]);
    assert!(lifts.group("door4").is_none());
    assert_eq!(lifts.group("lift").unwrap().platform, [(3, 1)]);
    assert_eq!(
        DoorCells::from_grid(&grid).names().collect::<Vec<_>>(),
        ["door4"]
    );
}

#[test]
fn sealing_shuts_the_doors_and_leaves_everything_else_alone() {
    // Хвост `sub_436100`: полностью проходимый гекс двери после сборки уровня непроходим; гекс лифта нетронут.
    use crate::logic::hex::edge_passable;
    let mut grid = grid_with_a_door_and_a_lift();
    let doors = Doors::from_grid(&grid);
    assert_eq!(doors.len(), 1);

    let door = grid.index(1, 1).unwrap();
    let lift = grid.index(3, 1).unwrap();
    assert!(
        (0..EDGES).all(|dir| edge_passable(&grid.hexes[door], dir)),
        "the authored grid lets everybody walk straight through the door"
    );

    doors.seal_all(&mut grid);

    assert_eq!(grid.hexes[door].costs, [SHUT_COST; EDGES]);
    assert!(
        (0..EDGES).all(|dir| !edge_passable(&grid.hexes[door], dir)),
        "after sealing the door hex is a wall in all six directions"
    );
    // Оба конца: в гекс двери тоже не войти.
    for dir in 0..EDGES {
        let (nx, ny) = hex::neighbour(1, 1, dir).unwrap();
        let neighbour = grid.index(nx, ny).unwrap();
        assert!(!edge_passable(&grid.hexes[neighbour], hex::opposite(dir)));
    }
    assert_eq!(
        grid.hexes[lift].costs, [OPEN_COST; EDGES],
        "the lift hex is not a door and must not be sealed"
    );

    // Взрыв открывает и после запечатки: запечатка — разовая загрузочная, не инвариант.
    let mut doors = doors;
    assert!(doors.force_open("door4", &mut grid));
    assert_eq!(grid.hexes[door].costs, [OPEN_COST; EDGES]);
    // Повторная запечатка не закрывает выбитое.
    doors.seal_all(&mut grid);
    assert_eq!(grid.hexes[door].costs, [OPEN_COST; EDGES]);
}

#[test]
fn a_blast_opens_a_door_once_and_only_once() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    assert_eq!(doors.len(), 1);
    assert_eq!(doors.get("door4").map(|door| door.open), Some(false));

    assert!(doors.force_open("Door4", &mut grid), "first blast opens it");
    let centre = grid.index(1, 1).unwrap();
    assert_eq!(grid.hexes[centre].costs, [OPEN_COST; EDGES]);
    let door = doors.get("door4").expect("door4");
    assert!(door.open && door.forced);

    // Охрана `sub_4368E0` `byte(base+400) == 0`: второе тело того же взрыва не перезапускает её.
    grid.hexes[centre].costs = [SHUT_COST; EDGES];
    assert!(!doors.force_open("door4", &mut grid), "already forced");
    assert_eq!(
        grid.hexes[centre].costs, [SHUT_COST; EDGES],
        "a refused force writes nothing at all"
    );

    assert!(!doors.force_open("no such object", &mut grid));
}

/// `sub_4370F0` -> `sub_426740`: путь использования переворачивает bool и переписывает те же рёбра в обе стороны, сколько угодно раз.
#[test]
fn using_a_door_opens_it_and_using_it_again_shuts_it() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    let centre = grid.index(1, 1).unwrap();
    doors.seal_all(&mut grid);
    assert_eq!(grid.hexes[centre].costs, [SHUT_COST; EDGES]);

    assert_eq!(
        doors.toggle("Door4", &mut grid, 0.0),
        Some(true),
        "lookup is case-insensitive"
    );
    assert_eq!(grid.hexes[centre].costs, [OPEN_COST; EDGES]);
    // Оба конца, как обещает `write_edges`.
    for dir in 0..EDGES {
        let (nx, ny) = hex::neighbour(1, 1, dir).unwrap();
        let neighbour = grid.index(nx, ny).unwrap();
        assert_eq!(grid.hexes[neighbour].costs[hex::opposite(dir)], OPEN_COST);
    }

    // Обратно; `force_open` так не умеет.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(false));
    assert_eq!(grid.hexes[centre].costs, [SHUT_COST; EDGES]);
    assert_eq!(
        doors.toggle("door4", &mut grid, 0.0),
        Some(true),
        "no once-only latch"
    );

    assert_eq!(doors.toggle("no such object", &mut grid, 0.0), None);
}

/// Окно движения: Toggle заводит дедлайн `now + клип + 0.2` ({ДИЗ 0x4267CF..0x4267E8}, константа
/// {ДАН 0x6833C0}); `moving` отвечает «едет», пока часы не догнали (предикат `UseActivity`, `sub_5BB470`).
#[test]
fn toggling_a_door_opens_a_move_window_of_clip_plus_tail() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    doors.max_clip_seconds("door4", 100.0 / 30.0);

    const NOW: f32 = 42.0;
    assert_eq!(
        doors.toggle("door4", &mut grid, NOW),
        Some(true),
        "lookup is case-insensitive, state flips"
    );
    let deadline = NOW + 100.0 / 30.0 + MOVE_TAIL_SECONDS;
    assert!(doors.moving("door4", NOW + 1.0), "внутри окна — едет");
    assert!(
        !doors.moving("door4", deadline),
        "в самый момент дедлайна уже доехала (deadline > game_time, sub_5BB470)"
    );
    assert_eq!(
        doors.get("door4").map(|door| door.moving_until),
        Some(deadline)
    );

    // Перезаезд открытой: окно пишется от нового момента.
    doors.toggle("door4", &mut grid, NOW + 5.0);
    assert!(doors.moving("door4", NOW + 5.0 + 0.1));
    assert!(!doors.moving("door4", NOW + 100.0), "окно не навсегда");
}

/// {ДИЗ 0x4267CA: рёбра пишутся внутри Toggle до возврата длительности}: проходимость переключается
/// сразу, «открыта» и «едет» истинны одновременно.
#[test]
fn the_passage_is_open_while_the_door_is_still_moving() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    doors.max_clip_seconds("door4", 100.0 / 30.0);
    doors.seal_all(&mut grid);
    let centre = grid.index(1, 1).unwrap();

    doors.toggle("door4", &mut grid, 10.0);
    assert!(doors.moving("door4", 11.0), "дверь ещё едет");
    assert_eq!(
        grid.hexes[centre].costs, [OPEN_COST; EDGES],
        "рёбра уже открыты -- sub_4370A0 зовётся до возврата длительности"
    );

    // В обратную сторону: пока закрытие едет, проход уже заперт.
    doors.toggle("door4", &mut grid, 20.0);
    assert!(doors.moving("door4", 21.0), "закрытие едет");
    assert_eq!(
        grid.hexes[centre].costs, [SHUT_COST; EDGES],
        "рёбра уже заперты"
    );
}

/// `set_open` (слот 4, `sub_426670`), путь скрипта: возврат — секунды `клип × Δ + 0.2`; Δ = 1 на
/// перемену состояния, 0 если дверь уже в нём; неизвестное имя — `None`.
#[test]
fn set_open_returns_the_seconds_the_script_act_counts_down() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    doors.max_clip_seconds("door4", 100.0 / 30.0);
    let centre = grid.index(1, 1).unwrap();

    assert_eq!(
        doors.set_open("door4", &mut grid, true, 5.0),
        Some(100.0 / 30.0 + MOVE_TAIL_SECONDS),
        "открытие закрытой: весь клип плюс хвост"
    );
    assert_eq!(doors.get("door4").map(|door| door.open), Some(true));
    assert!(doors.moving("door4", 6.0));
    assert_eq!(
        doors.set_open("door4", &mut grid, true, 50.0),
        Some(MOVE_TAIL_SECONDS),
        "уже открыта: Δфазы = 0, остаётся хвост"
    );
    assert_eq!(
        doors.set_open("нет такой", &mut grid, true, 5.0),
        None,
        "неизвестное имя -- PoL::DoorAct::start оставляет +24 нулём"
    );
    assert_eq!(grid.hexes[centre].costs, [OPEN_COST; EDGES]);
}

/// Взрыв не заводит окно: форсированная дверь не анимируется ({ДИЗ 0x43712D: гейт `+400` до цикла `UpdateAnims`}).
#[test]
fn forcing_a_door_does_not_start_a_move_window() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    doors.max_clip_seconds("door4", 100.0 / 30.0);
    assert!(doors.force_open("door4", &mut grid));
    assert_eq!(doors.get("door4").map(|door| door.moving_until), Some(0.0));
    assert!(!doors.moving("door4", 0.0));
}

/// Фаза едет 0→1 за окно и защёлкивается в цели (эквивалент кадрового `sub_427EE0`: u = (now − start)/(|Δ|·duration)).
/// Недоезжавшая дверь (фаза 0.5) едет полклипа: `sub_426B50` (`1 − round(фаза)`).
#[test]
fn the_phase_advances_linearly_and_a_half_open_retoggle_rides_half_the_clip() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    let clip = 100.0 / 30.0;
    doors.max_clip_seconds("door4", clip);

    assert_eq!(doors.phase("door4", 0.0), Some(0.0), "начало: закрыта");
    doors.toggle("door4", &mut grid, 10.0);
    // Середина окна: фаза 0.5; в момент дедлайна фаза защёлкнута в 1.0 и дальше стоит.
    let mid = 10.0 + clip * 0.5;
    assert!((doors.phase("door4", mid).unwrap() - 0.5).abs() < 1e-4);
    assert_eq!(doors.phase("door4", 10.0 + clip), Some(1.0));
    assert_eq!(doors.phase("door4", 10.0 + clip + 50.0), Some(1.0));

    // Перезаезд из середины: цель 1 − round(0.5) = 0, Δ = 0.5, окно = полклипа + хвост.
    let half_open = 10.0 + clip * 0.5;
    doors.toggle("door4", &mut grid, half_open);
    let door = doors.get("door4").expect("door4");
    assert!((door.move_seconds - clip * 0.5).abs() < 1e-4, "Δ = 0.5");
    assert!((door.target - 0.0).abs() < 1e-4, "цель — закрыть");
    assert!((door.moving_until - (half_open + clip * 0.5 + MOVE_TAIL_SECONDS)).abs() < 1e-4);
    assert_eq!(doors.phase("door4", half_open + clip * 0.5), Some(0.0));
}

/// {ПСК sub_426BD0, подтверждено дизассемблером}: у двери без дорожки (клип 0) движения нет, фаза сразу в ноль, окно хвостовое.
#[test]
fn a_door_without_a_track_never_moves_its_phase() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    doors.toggle("door4", &mut grid, 5.0);
    assert_eq!(doors.get("door4").map(|door| door.open), Some(true));
    assert_eq!(doors.phase("door4", 5.5), Some(0.0), "фазы нет — всегда 0");
    assert_eq!(
        doors.get("door4").map(|door| door.moving_until),
        Some(5.0 + MOVE_TAIL_SECONDS),
        "окно остаётся хвостовым (расхождение KDR-90: у оригинала такой объект вообще не дверь)"
    );
}

/// `sub_4370F0` не читает и не пишет `+400`, в отличие от [`Doors::force_open`].
#[test]
fn using_a_door_neither_reads_nor_writes_the_forced_flag() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(true));
    assert_eq!(doors.get("door4").map(|door| door.forced), Some(false));
    // Открытую игроком дверь взрыв всё равно может выбить.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(false));
    assert!(doors.force_open("door4", &mut grid));
    // Форсированная дверь остаётся используемой: защёлка останавливает `force_open`, не `toggle`.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(false));
    assert_eq!(doors.get("door4").map(|door| door.forced), Some(true));
}

/// `sub_436BC0`: членство в реестре и непустой `use` (`use uo_wooddoor` у `Door05`).
#[test]
fn only_a_registered_object_with_a_use_caption_can_be_clicked() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    assert!(doors.is_usable("Door4", Some("uo_wooddoor")));
    assert!(
        !doors.is_usable("door4", None),
        "no `use` property, no bit 4"
    );
    assert!(
        !doors.is_usable("door4", Some("   ")),
        "an empty `use` is no `use`"
    );
    assert!(
        !doors.is_usable("trash01", Some("uo_wooddoor")),
        "a name with no DoorProperty has nothing to toggle"
    );
    // Открытая дверь всё ещё используема: `IsClosed` из `sub_436BC0` гейтит подпись курсора, не клик.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(true));
    assert!(doors.is_usable("door4", Some("uo_wooddoor")));
}

/// Направление гекс -> объект (`Doors::object_on_cell`).
#[test]
fn a_door_hex_names_its_own_object() {
    let grid = walled_grid();
    let doors = Doors::from_grid(&grid);
    assert_eq!(doors.object_on_cell(1, 1), Some("door4"));
    assert_eq!(doors.object_on_cell(0, 0), None);
}

/// Настоящая сетка `h_house`: двери названы на гексах, файл оставляет их открытыми, [`Doors::seal_all`] закрывает, взрыв открывает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_grid_names_doors_on_real_hexes() {
    let base = crate::test_support::paths::game_dir();
    let Some(bytes) = crate::data::Assets::new(base).read_bytes("models/h_house.grid") else {
        return;
    };
    let mut grid = Grid::parse("h_house", &bytes).expect("h_house.grid parses");
    let mut doors = Doors::from_grid(&grid);
    assert!(doors.len() >= 2, "h_house names more than one door");
    // `door4` размещена в `h_house` дважды, гексы обоих лежат под одним ключом; реестр оригинала тоже ключуется именем.
    let named: Vec<&str> = doors.cells().names().collect();
    assert!(named.contains(&"door4"), "names: {named:?}");
    // То же имя стоит и на нефлагированных блоках (h_house 44 и 45, `ManObjName:Door4`): статичный след, вне
    // реестра. Таких имён в корпусе 788; ещё 361 (`edoor`, все лифты) вовсе без флагированного блока и не двери.
    assert!(
        !named.contains(&"edoor"),
        "edoor's blocks are all unflagged: {named:?}"
    );
    let cells = doors.cells().cells("door4").to_vec();
    assert!(!cells.is_empty());
    let blocked = |grid: &Grid, cells: &[(usize, usize)]| {
        cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count()
    };
    // Как в файле: ни один гекс `Door4` ничего не блокирует; порт, остановившийся на файле, пропускает отряд сквозь дверь.
    assert_eq!(blocked(&grid, &cells), 0, "the file leaves the door open");
    // Загрузочная запечатка из конструктора сущности.
    doors.seal_all(&mut grid);
    assert_eq!(
        blocked(&grid, &cells),
        cells.len(),
        "after sealing every one of the door's hexes is a wall"
    );
    // Взрыв по-прежнему снимает запечатку.
    assert!(doors.force_open("door4", &mut grid));
    assert_eq!(blocked(&grid, &cells), 0, "a forced door blocks nothing");
}

/// `sub_566F50` по веткам; номера слотов свои, итератор оригинала идёт в том же порядке.
#[test]
fn the_use_gate_answers_each_of_the_originals_six_arms() {
    let none: [(usize, &str); 0] = [];
    let keyring = [(3usize, "picklock"), (5, "old_key")];

    // 1. Множество использованных замыкает всё.
    assert_eq!(
        use_permission(true, Some("old_key"), 150, none.into_iter(), 0),
        UseVerdict::AlreadyUsed
    );
    // 2. Подходящий ключ побеждает и называет слот, который освободит вызывающий.
    assert_eq!(
        use_permission(false, Some("old_key"), 150, keyring.into_iter(), 20),
        UseVerdict::KeyUsed { slot: 5 }
    );
    // 3. Порог 0: обычный открытый объект, тихо (`test esi,esi; je`).
    assert_eq!(
        use_permission(false, None, 0, none.into_iter(), 20),
        UseVerdict::Unlocked
    );
    // 4. Взлом: строго больше, `cmp eax,esi; jle fail` по `0x567256`.
    assert_eq!(
        use_permission(false, None, 20, none.into_iter(), 21),
        UseVerdict::Hacked
    );
    assert_eq!(
        use_permission(false, None, 20, none.into_iter(), 20),
        UseVerdict::NoWisdom,
        "equal wisdom must NOT open it -- jle, not jl"
    );
    // 5. Не тот ключ: ветка навыка всё равно идёт, и при заданном ключе отказ печатает `gf_need_key`.
    assert_eq!(
        use_permission(false, Some("science_key"), 150, keyring.into_iter(), 90),
        UseVerdict::NeedKey
    );
    // 6. Записи нет: `sub_5232B0` возвращает -1, `js` по `0x567242`.
    assert_eq!(
        use_permission(false, None, -1, none.into_iter(), 90),
        UseVerdict::Refused
    );
    assert!(!UseVerdict::Refused.opens());
    assert!(UseVerdict::AlreadyUsed.opens());
}

/// Без правила `150` ([`crate::logic::objects::KEY_ONLY_WISDOM`]) объект с ключом имел бы порог `0`, и
/// ветка 3 открыла бы любой замок кому угодно.
#[test]
fn a_keyed_object_with_no_authored_threshold_cannot_be_picked() {
    let none: [(usize, &str); 0] = [];
    assert_eq!(
        use_permission(false, Some("old_key"), 0, none.into_iter(), 1),
        UseVerdict::Unlocked,
        "this is what the port did before the reader rule -- the bug being fixed"
    );
    assert_eq!(
        use_permission(
            false,
            Some("old_key"),
            crate::logic::objects::KEY_ONLY_WISDOM,
            none.into_iter(),
            100
        ),
        UseVerdict::NeedKey,
        "150 is out of reach of any people.txt wisdom"
    );
}

/// YOLO «скорость дверей»: 200 % — створка едет полклипа, и столько же (плюс прежний хвост) ждёт скрипт; фаза доезжает к концу укороченного окна. 100 % — ровно оригинал.
#[test]
fn door_speed_divides_the_ride_and_the_script_wait_but_not_the_tail() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    let clip = 100.0 / 30.0;
    doors.max_clip_seconds("door4", clip);

    set_thread_door_speed(Some(200));
    let seconds = doors.set_open("door4", &mut grid, true, 5.0);
    set_thread_door_speed(None);
    assert_eq!(seconds, Some(clip / 2.0 + MOVE_TAIL_SECONDS));
    let door = doors.get("door4").unwrap();
    assert!(
        (door.phase_at(5.0 + clip / 4.0) - 0.5).abs() < 1e-4,
        "на четверти клипа уже полпути"
    );
    assert_eq!(door.phase_at(5.0 + clip / 2.0), 1.0, "доехала за полклипа");

    set_thread_door_speed(Some(100));
    doors.toggle("door4", &mut grid, 50.0);
    set_thread_door_speed(None);
    assert_eq!(
        doors.get("door4").map(|door| door.moving_until),
        Some(50.0 + clip + MOVE_TAIL_SECONDS),
        "100 % — арифметика оригинала"
    );
}
