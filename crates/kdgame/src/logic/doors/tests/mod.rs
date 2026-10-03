use super::*;
use crate::logic::grid::{Hex, HexProperty};

/// A 3x3 grid where the middle hex is a door called `door4` and everything is walled.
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
            // The DOOR flag is the `DynamicManeuverability` that precedes `ManObjName`, which
            // the reader names after its file position; the one that follows it is `0` on all
            // 31 shipped grids. See `DoorCells`'s doc.
            height_dynamic_maneuverability: 1,
            ..HexProperty::default()
        }],
    }
}

/// A 5x3 grid, everything open, with a DOOR at `(1, 1)` and a LIFT at `(3, 1)` — two hexes far
/// enough apart that neither is the other's neighbour. Both name an object in `ManObjName`;
/// only the door carries the maneuverability flag, exactly as the shipped grids write them
/// (`prison`: `DynHeight:1 / HeightObjName:Lift / DynamicManeuverability:0 / ManObjName:Lift`).
fn grid_with_a_door_and_a_lift() -> Grid {
    // Hexes are stored X-MAJOR (`Grid::index` is `x * height + y`), so build them in that
    // order rather than row by row.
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

/// Баг владельца #7: сетка с тремя именами — ФЛАГИРОВАННАЯ дверь `door4`,
/// НЕфлагированный дверной проём `edoor` (2 клетки, как вход жилого дома h_house)
/// и НЕфлагированный бак `garbagesack01`. Всё открыто, как их оставил редактор.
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

/// Баг владельца #7: расширенный допуск НЕ запечатывает дверные
/// проёмы. `edoor` — нефлагированный след (открытый проём, как вход жилого дома
/// h_house): без исключения расширение берёт его и `seal_all` делает проём стеной
/// («нельзя зайти в дом», run.log 2026-09-24); с исключением в реестре его нет, а
/// мебель (`garbagesack01`) запечатывается как раньше. ФЛАГИРОВАННАЯ дверь
/// исключением не трогается — даже если её имя попало в множество: флаг — рука
/// оригинала, её снимает только use/взрыв.
#[test]
fn the_widened_admission_leaves_door_placements_out() {
    let mut excluded: BTreeSet<String> = BTreeSet::new();
    excluded.insert("edoor".to_owned());
    // Флагированное имя в множестве — нарочно: исключение НЕ должно его снять.
    excluded.insert("door4".to_owned());

    // Без исключения (корпусной замер «до»): расширение берёт и проём, и бак.
    let plain = DoorCells::from_grid_admitting(&grid_with_doorway_and_furniture());
    assert_eq!(plain.cells("edoor").len(), 2);
    assert_eq!(plain.cells("garbagesack01").len(), 1);

    let admitting =
        DoorCells::from_grid_admitting_excluding(&grid_with_doorway_and_furniture(), &excluded);
    assert!(admitting.cells("edoor").is_empty(), "проём — не мебель");
    assert_eq!(admitting.cells("garbagesack01").len(), 1, "мебель на месте");
    assert_eq!(admitting.cells("door4").len(), 1, "флаг — рука оригинала");

    // И запечатка: после seal_all бак — стена, проём — проход.
    let mut grid = grid_with_doorway_and_furniture();
    let mut doors = Doors::from_grid_admitting_excluding(&grid, &excluded);
    doors.seal_all(&mut grid);
    let solid = |x: usize, y: usize| {
        grid.hex(x, y)
            .expect("гекс на карте")
            .costs
            .iter()
            .all(|&cost| cost >= hex::MOVE_BLOCK_THRESHOLD)
    };
    assert!(
        !solid(2, 1) && !solid(3, 1),
        "edoor открыт, как оставил оригинал"
    );
    assert!(solid(5, 1), "бак запечатан расширением");
    assert!(solid(1, 1), "door4 запечатан флагом");
}

#[test]
fn opening_writes_both_ends_of_every_edge() {
    let mut grid = walled_grid();
    let cells = DoorCells::from_grid(&grid);
    assert_eq!(cells.cells("Door4"), [(1, 1)], "lookup is case-insensitive");
    write_edges(&mut grid, &[(1, 1)], true);
    let centre = grid.index(1, 1).unwrap();
    assert_eq!(grid.hexes[centre].costs, [OPEN_COST; EDGES]);
    // ...and every neighbour's RETURN edge, which is the half a one-sided write would miss:
    // without it the door would be a one-way wall.
    for dir in 0..EDGES {
        let (nx, ny) = hex::neighbour(1, 1, dir).expect("interior hex has six neighbours");
        let neighbour = grid.index(nx, ny).expect("inside a 3x3");
        assert_eq!(
            grid.hexes[neighbour].costs[hex::opposite(dir)],
            OPEN_COST,
            "return edge of direction {dir}"
        );
        // Only the return edge moved; the neighbour's other five are untouched.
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
    // The two costs are the two the original writes, and they are NOT interchangeable: `100`
    // is above the pathfinder's block threshold and `0` is free.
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
    // Corner hex: four of its six neighbours are outside the grid (`hex::neighbour` answers
    // `None` for the three negative offsets, and `Grid::index` rejects the one past the rim).
    // `0x437275` writes 100 on those edges unconditionally, so OPENING this hex leaves them
    // walls. The write must also not panic.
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
    // The bug this filter fixes: `ManObjName` alone let lifts into the door registry, so a
    // blast beside one flung it open like a door. Six shipped maps carry a named lift
    // (`crossroad`, `Freezone`, `h_house`, `prison`, `spaceport`, `spaceport_temp`).
    let grid = grid_with_a_door_and_a_lift();
    let cells = DoorCells::from_grid(&grid);
    let names: Vec<&str> = cells.names().collect();
    assert_eq!(names, ["door4"], "the lift must not be in the registry");
    assert_eq!(cells.cells("door4"), [(1, 1)]);
    assert!(cells.cells("lift").is_empty());
    // ...and the lift's hex really does name an object, so the test is not vacuous.
    let lift = grid
        .hex(3, 1)
        .and_then(|hex| grid.property_of(hex))
        .unwrap();
    assert_eq!(lift.maneuver_object_name, "lift");
    assert_eq!(lift.height_dynamic_maneuverability, 0);
}

#[test]
fn sealing_shuts_the_doors_and_leaves_everything_else_alone() {
    // `sub_436100`'s tail: a grid whose door hex is fully passable as authored stops being
    // passable the moment the level is built. The lift hex, one of the two named objects on
    // this grid, must come out untouched.
    use super::super::hex::edge_passable;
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
    // Both ends, as always: nobody can step INTO the door hex either.
    for dir in 0..EDGES {
        let (nx, ny) = hex::neighbour(1, 1, dir).unwrap();
        let neighbour = grid.index(nx, ny).unwrap();
        assert!(!edge_passable(&grid.hexes[neighbour], hex::opposite(dir)));
    }
    assert_eq!(
        grid.hexes[lift].costs, [OPEN_COST; EDGES],
        "the lift hex is not a door and must not be sealed"
    );

    // A blast still opens it afterwards -- sealing is a load-time pass, not an invariant.
    let mut doors = doors;
    assert!(doors.force_open("door4", &mut grid));
    assert_eq!(grid.hexes[door].costs, [OPEN_COST; EDGES]);
    // ...and a second seal cannot re-shut what the blast opened.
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

    // `sub_4368E0`'s `byte(base+400) == 0` guard: the second body the same explosion damages
    // must not re-run it.
    grid.hexes[centre].costs = [SHUT_COST; EDGES];
    assert!(!doors.force_open("door4", &mut grid), "already forced");
    assert_eq!(
        grid.hexes[centre].costs, [SHUT_COST; EDGES],
        "a refused force writes nothing at all"
    );

    assert!(!doors.force_open("no such object", &mut grid));
}

/// `sub_4370F0` -> `sub_426740`: the use path flips the bool and rewrites the same edges, in
/// both directions, for ever. This is the blocker's own shape in miniature.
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
    // Both ends, exactly as `write_edges` promises: the neighbours can step in too.
    for dir in 0..EDGES {
        let (nx, ny) = hex::neighbour(1, 1, dir).unwrap();
        let neighbour = grid.index(nx, ny).unwrap();
        assert_eq!(grid.hexes[neighbour].costs[hex::opposite(dir)], OPEN_COST);
    }

    // ...and back. `force_open` cannot do this at all.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(false));
    assert_eq!(grid.hexes[centre].costs, [SHUT_COST; EDGES]);
    assert_eq!(
        doors.toggle("door4", &mut grid, 0.0),
        Some(true),
        "no once-only latch"
    );

    assert_eq!(doors.toggle("no such object", &mut grid, 0.0), None);
}

/// Окно движения. Toggle заводит дедлайн `now + клип + 0.2`
/// ([ДИЗ 0x4267CF..0x4267E8], константа [ДАН 0x6833C0]); `moving` отвечает «едет»,
/// пока часы его не догнали, — предикат занятости `UseActivity` (`sub_5BB470`).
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

    // Перезаезд уже открытой: окно перезаписывается от нового момента.
    doors.toggle("door4", &mut grid, NOW + 5.0);
    assert!(doors.moving("door4", NOW + 5.0 + 0.1));
    assert!(!doors.moving("door4", NOW + 100.0), "окно не навсегда");
}

/// [ДИЗ 0x4267CA — рёбра пишутся ВНУТРИ Toggle, до возврата длительности]:
/// проходимость переключается в момент toggle и НЕ ждёт конца окна. «Открыта» и
/// «едет» — истины одновременно.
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

    // И в обратную сторону: пока закрытие едет, проход уже заперт.
    doors.toggle("door4", &mut grid, 20.0);
    assert!(doors.moving("door4", 21.0), "закрытие едет");
    assert_eq!(
        grid.hexes[centre].costs, [SHUT_COST; EDGES],
        "рёбра уже заперты"
    );
}

/// `set_open` — слот 4 (`sub_426670`), путь скрипта. Состояние ставится явно,
/// возврат — секунды `клип × Δ + 0.2`; Δ = 1 на перемену состояния и 0, когда дверь уже
/// в нём; неизвестное имя — `None`.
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

/// Взрыв не заводит окно: форсированная дверь в оригинале не анимируется вовсе
/// ([ДИЗ 0x43712D — гейт `+400` до цикла `UpdateAnims`]).
#[test]
fn forcing_a_door_does_not_start_a_move_window() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    doors.max_clip_seconds("door4", 100.0 / 30.0);
    assert!(doors.force_open("door4", &mut grid));
    assert_eq!(doors.get("door4").map(|door| door.moving_until), Some(0.0));
    assert!(!doors.moving("door4", 0.0));
}

/// Фаза едет 0→1 за окно движения и защёлкивается в цели — функциональный
/// эквивалент кадрового `sub_427EE0` (u = (now − start)/(|Δ|·duration); при u ≥ 1
/// фаза = цель). Перезаезд недоезжавшей двери (фаза 0.5) едет ПОЛКЛИПА — Δ теперь
/// настоящая, `sub_426B50` (`1 − round(фаза)`).
#[test]
fn the_phase_advances_linearly_and_a_half_open_retoggle_rides_half_the_clip() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    let clip = 100.0 / 30.0;
    doors.max_clip_seconds("door4", clip);

    assert_eq!(doors.phase("door4", 0.0), Some(0.0), "начало: закрыта");
    doors.toggle("door4", &mut grid, 10.0);
    // Середина окна: фаза 0.5 (10 + clip/2); ровно в момент дедлайна движения фаза
    // защёлкнута в 1.0, и дальше стоит.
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

/// [ПСК sub_426BD0, подтверждено дизассемблером]: у двери без дорожки
/// (клип 0) движения нет вовсе — фаза мгновенно в ноль, окно хвостовое.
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

/// The one difference from [`Doors::force_open`] a reader is most likely to get wrong:
/// `sub_4370F0` never reads and never writes `+400`.
#[test]
fn using_a_door_neither_reads_nor_writes_the_forced_flag() {
    let mut grid = walled_grid();
    let mut doors = Doors::from_grid(&grid);
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(true));
    assert_eq!(doors.get("door4").map(|door| door.forced), Some(false));
    // A door the player opened by hand is still a door a blast can force.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(false));
    assert!(doors.force_open("door4", &mut grid));
    // ...and a FORCED door is still usable: the latch stops `force_open`, not `toggle`.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(false));
    assert_eq!(doors.get("door4").map(|door| door.forced), Some(true));
}

/// `sub_436BC0`: registry membership AND a non-empty `use`. `Door05`'s two shipped values are
/// the fixture here (`use uo_wooddoor`).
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
    // An OPEN door is still usable -- `sub_436BC0`'s `IsClosed` conjunct gates the cursor
    // caption, not the click, and a door you cannot use while it is open is a door you can
    // never shut.
    assert_eq!(doors.toggle("door4", &mut grid, 0.0), Some(true));
    assert!(doors.is_usable("door4", Some("uo_wooddoor")));
}

/// The port's own hex -> object direction (`Doors::object_on_cell`).
#[test]
fn a_door_hex_names_its_own_object() {
    let grid = walled_grid();
    let doors = Doors::from_grid(&grid);
    assert_eq!(doors.object_on_cell(1, 1), Some("door4"));
    assert_eq!(doors.object_on_cell(0, 0), None);
}

/// A shipped grid, not a fixture: `h_house` really does name doors on its hexes, the file
/// really does leave them wide open, [`Doors::seal_all`] really does shut them, and a blast
/// really does open them again.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_grid_names_doors_on_real_hexes() {
    let base = crate::test_support::paths::game_dir();
    let Some(bytes) = crate::shell::Assets::new(base).read_bytes("models/h_house.grid") else {
        return;
    };
    let mut grid = Grid::parse("h_house", &bytes).expect("h_house.grid parses");
    let mut doors = Doors::from_grid(&grid);
    assert!(doors.len() >= 2, "h_house names more than one door");
    // `door4` is placed twice in `h_house` (see `logic::objects`), so both placements' hexes
    // land under one key -- the original's registry is keyed by name too, and shares them.
    let named: Vec<&str> = doors.cells().names().collect();
    assert!(named.contains(&"door4"), "names: {named:?}");
    // ...and the same name ALSO appears on unflagged blocks (h_house blocks 44 and 45 carry
    // `ManObjName:Door4` with `DynamicManeuverability:0`), which are the door's static
    // footprint and stay out of the registry. 788 corpus-wide names are split like that; 361
    // more — `edoor` here, every lift everywhere — have no flagged block at all and are not
    // doors despite the name. See `DoorCells`.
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
    // As authored: not one of `Door4`'s hexes blocks anything. This is the whole defect —
    // a port that stops at the file walks its squad straight through a shut door.
    assert_eq!(blocked(&grid, &cells), 0, "the file leaves the door open");
    // The post-load pass the original runs from the entity constructor.
    doors.seal_all(&mut grid);
    assert_eq!(
        blocked(&grid, &cells),
        cells.len(),
        "after sealing every one of the door's hexes is a wall"
    );
    // ...and a blast still takes it back down.
    assert!(doors.force_open("door4", &mut grid));
    assert_eq!(blocked(&grid, &cells), 0, "a forced door blocks nothing");
}

/// `sub_566F50`, arm by arm. Slot numbers are this port's own; the original's inventory
/// iterator walks the same list in index order.
#[test]
fn the_use_gate_answers_each_of_the_originals_six_arms() {
    let none: [(usize, &str); 0] = [];
    let keyring = [(3usize, "picklock"), (5, "old_key")];

    // 1. The used set short-circuits everything, key or no key.
    assert_eq!(
        use_permission(true, Some("old_key"), 150, none.into_iter(), 0),
        UseVerdict::AlreadyUsed
    );
    // 2. A matching key wins and names the slot the caller must empty.
    assert_eq!(
        use_permission(false, Some("old_key"), 150, keyring.into_iter(), 20),
        UseVerdict::KeyUsed { slot: 5 }
    );
    // 3. Threshold 0 -- the ordinary unlocked object: opens, and quietly (`test esi,esi; je`).
    assert_eq!(
        use_permission(false, None, 0, none.into_iter(), 20),
        UseVerdict::Unlocked
    );
    // 4. Picked open. STRICTLY greater: `cmp eax,esi; jle fail` at `0x567256`.
    assert_eq!(
        use_permission(false, None, 20, none.into_iter(), 21),
        UseVerdict::Hacked
    );
    assert_eq!(
        use_permission(false, None, 20, none.into_iter(), 20),
        UseVerdict::NoWisdom,
        "equal wisdom must NOT open it -- jle, not jl"
    );
    // 5. Wrong key: the wisdom arm still runs, and `gf_need_key` is what a failure prints when
    //    a key was named -- even though the reason it failed was the threshold.
    assert_eq!(
        use_permission(false, Some("science_key"), 150, keyring.into_iter(), 90),
        UseVerdict::NeedKey
    );
    // 6. No record at all -- `sub_5232B0` returns -1 and the `js` at `0x567242` takes it.
    assert_eq!(
        use_permission(false, None, -1, none.into_iter(), 90),
        UseVerdict::Refused
    );
    assert!(!UseVerdict::Refused.opens());
    assert!(UseVerdict::AlreadyUsed.opens());
}

/// The half of B0.2 that makes the other half bite: without the `150` rule
/// (`crate::logic::objects::KEY_ONLY_WISDOM`) a keyed object would carry threshold `0`, and
/// arm 3 above would open every lock in the game for anybody who walked up to it.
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
