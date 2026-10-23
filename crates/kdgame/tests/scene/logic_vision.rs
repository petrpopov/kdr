//! Headless real-data gate for `logic::vision`: a visibility matrix over a handful of shipped
//! levels, plus a measure of the price of the hex-grid LOS approximation
//! (`logic::vision`'s own module doc, "The world ray trace" section). Mirrors
//! `logic_movepoints.rs`'s style (same env override, same silent skip when the data volume is
//! unavailable, same shared-`Occupancy` two-pass population shape).

use kdgame::level::assets::LevelAssets;
use kdgame::level::scene::GameScene;
use kdgame::logic::facing;
use kdgame::logic::grid::Grid;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::vision::{self, Spectator};
use kdgame::testkit::assets_plain as assets;
use std::rc::Rc;

/// Symmetry check: two spectators with IDENTICAL parameters (same radius/angle/facing, mirrored
/// positions) must agree on whether they see each other -- not a general fact about arbitrary
/// facing directions (a narrow cone easily sees forward but not backward), but true whenever both
/// observers face directly at one another, which this test constructs explicitly rather than
/// relying on real corpus data to happen to produce such a pair.
#[test]
fn two_spectators_facing_each_other_agree_on_mutual_visibility() {
    let assets = assets();
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let Some(person) = people.people.get("player") else {
        panic!("people.txt has no 'player' row");
    };

    // A 5x1 open corridor -- far enough inside the grid that `grid_line_of_sight`'s own hex-line
    // walk cannot dip off the edge (`vision`'s own module doc on `hex_line`'s negative-coordinate
    // behaviour near column 0).
    let grid = Grid {
        level: "fixture".to_owned(),
        width: 5,
        height: 1,
        hex_size: 1.0,
        hexes: (0..5)
            .map(|x| kdgame::logic::grid::Hex {
                center: [x as f32, 0.0, 0.0],
                costs: [0; kdgame::logic::grid::EDGES],
                property: None,
            })
            .collect(),
        properties: Vec::new(),
    };
    let sealed = SealedGrid::seal(grid);

    let a_position = [0.0, 0.0, 0.0];
    let b_position = [3.0, 0.0, 0.0];
    // Stored facings (`logic::facing`'s invariant), built the same way a walking body's is: `a`
    // looks along `+X` (straight at `b`), `b` looks back along `-X`.
    let a_facing = facing::facing_from_heading(glam::Vec2::new(1.0, 0.0));
    let b_facing = facing::facing_from_heading(glam::Vec2::new(-1.0, 0.0));

    let spectator_a = Spectator::for_person(
        [a_position[0], a_position[1]],
        a_facing,
        person.sight_radius as f32,
        person.sight_angle as f32,
    );
    let spectator_b = Spectator::for_person(
        [b_position[0], b_position[1]],
        b_facing,
        person.sight_radius as f32,
        person.sight_angle as f32,
    );

    let a_sees_b = vision::body_visible(
        &spectator_a,
        a_position,
        b_position,
        false,
        &sealed,
        0,
        3,
        None,
    );
    let b_sees_a = vision::body_visible(
        &spectator_b,
        b_position,
        a_position,
        false,
        &sealed,
        3,
        0,
        None,
    );
    assert_eq!(
        a_sees_b, b_sees_a,
        "two identically-sighted bodies facing directly at each other must agree"
    );
    assert!(
        a_sees_b,
        "an open corridor, in range, facing each other, must be mutually visible"
    );
}

/// **Приёмка отчёта владельца h_house: «хакер видит врагов из-за здания; Лорис стреляла из
/// здания».** Позиции — из `selected body` того же прогона: игрок вошёл в дом-засаду через `door05`
/// и стоял на гексе 2027 (26.5, 21.7, z 0.455); улица к западу (20.0, 21.7, z 0.1) — за западной
/// стеной, прямо через неё. Производственная композиция: [`GameScene::vision_world_trace`] (трасса,
/// которой `GameScene::visible_targets` кормит `vision::body_visible`) на исправленной высоте глаз
/// [`vision::eye_height`] ({ДИЗ sub_581870}: `z + 1.8`). Две причины, обе исправлены: правило маски
/// halo/курсора геймплейной трассы исключает floor>1 («крышу») и прозрачные/nonsolid грани — на
/// `h_house` это убрало все грани стен выше ~2 ед.; и высота глаз складывала две взаимоисключающие
/// ветки `sub_581870` в `z + 3.8`. Правило трассы видимости — {ДИЗ sub_425B50}/{ДИЗ sub_581CA0}:
/// маска `1` игнорирует только грани бита 0, стены остаются.
#[test]
fn kdr107_a_sight_line_through_the_h_house_building_is_blocked() {
    let assets = assets();
    let assets = Rc::new(assets);
    let Ok(scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        panic!("h_house: GameScene::load failed");
    };
    let Ok(grid_bytes) = assets.grid_bytes("h_house") else {
        panic!("h_house: no .grid");
    };
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");
    let sealed = SealedGrid::seal(grid);

    // A 360-degree spectator of the same shape both log bodies have (people.txt humans):
    // the CONE is not what this test measures -- the wall between the two is.
    let observer_xy = [26.5, 21.7];
    let observer_z = 0.455_f32;
    let spectator = Spectator::for_person(observer_xy, 0.0, 20.0, 360.0);
    let observer_eye = [
        observer_xy[0],
        observer_xy[1],
        vision::eye_height(observer_z, false),
    ];

    // Straight west across the house body, same y, street-level enemy on the far side.
    let target_position = [20.0, 21.7, 0.1];
    let from = sealed
        .index(26, 21)
        .unwrap_or_else(|| panic!("hex (26,21) must exist on h_house"));
    let to = sealed
        .index(19, 21)
        .unwrap_or_else(|| panic!("hex (19,21) must exist on h_house"));

    // Производственная композиция: трасса запроса видимости ПЛЮС живые двери. Прямая на запад от
    // этого гекса выходит из дома через проём `door05`, и статическая трасса одна (двери из неё
    // исключены, {ДИЗ sub_427D40}: в октодереве оригинала дверей нет) на вопрос уже не отвечает —
    // отвечает закрытая створка.
    let visible = vision::body_visible_occluders(
        &spectator,
        observer_eye,
        target_position,
        false,
        &sealed,
        from,
        to,
        Some(scene.vision_world_trace()),
        &mut |from_point, to_point| scene.door_vision_occluded(from_point, to_point),
    );
    assert!(
        !visible,
        "an enemy on the street straight behind the house's west wall must not be \
         visible from inside it (owner's KDR-107 report); the vision trace carries the \
         house walls the gameplay trace drops, and the closed door leaf covers the doorway"
    );
}

/// **control**: a street-level pair with nothing between it stays visible -- the occlusion fix must
/// never flip the OPEN answer.
#[test]
fn kdr107_an_open_street_pair_stays_visible() {
    let assets = assets();
    let assets = Rc::new(assets);
    let Ok(scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        panic!("h_house: GameScene::load failed");
    };
    let Ok(grid_bytes) = assets.grid_bytes("h_house") else {
        panic!("h_house: no .grid");
    };
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");
    let sealed = SealedGrid::seal(grid);

    let observer_xy = [29.0, 27.5];
    let spectator = Spectator::for_person(observer_xy, 0.0, 20.0, 360.0);
    let observer_eye = [
        observer_xy[0],
        observer_xy[1],
        vision::eye_height(0.1, false),
    ];
    let from = sealed
        .index(29, 27)
        .unwrap_or_else(|| panic!("hex (29,27) must exist on h_house"));
    let to = sealed
        .index(33, 27)
        .unwrap_or_else(|| panic!("hex (33,27) must exist on h_house"));

    let visible = vision::body_visible(
        &spectator,
        observer_eye,
        [33.0, 27.5, 0.0],
        false,
        &sealed,
        from,
        to,
        // The PRODUCTION path: the vision query's own trace.
        Some(scene.vision_world_trace()),
    );
    assert!(
        visible,
        "an open street pair with nothing between must stay visible"
    );
}

/// **Двери**: открытая ПОСЛЕ загрузки дверь перестаёт резать луч. {ДИЗ sub_427D40 @
/// 0x427D6A..0x427D7C}: в статичном октодереве дверей нет — их обходит резервный проход по объектам
/// уровня, трассируя грани детали по ЖИВОЙ матрице (`sub_427EE0` → `sub_4282E0` пишет `+595`/`+611`
/// из фазы) и пропуская объекты с байтом принудительного открытия `+400 != 0`. Тест ищет на
/// `h_house` пару гексов, чей отрезок пересекает закрытую створку (production-запрос — «не видно»),
/// открывает дверь тем же toggle, что клик игрока, доводит часы за `клип + 0.2` и требует, чтобы ТА
/// ЖЕ пара стала видимой (дверные грани раньше стояли в статичном трейсе в позе загрузки).
#[test]
fn kdr107_doors_an_opened_door_stops_blocking_sight() {
    let assets = assets();
    let assets = Rc::new(assets);
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        panic!("h_house: GameScene::load failed");
    };
    let Ok(grid_bytes) = assets.grid_bytes("h_house") else {
        panic!("h_house: no .grid");
    };
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");

    // Позиция створки: шов отдаёт мировую трансляцию детали (до toggle — позиция
    // размещения). Двери h_house: door05, door4, door2.
    let door = ["door05", "door4", "door2"]
        .into_iter()
        .find(|name| scene.debug_door_part(name).is_some())
        .unwrap_or_else(|| panic!("h_house обязан нести хотя бы одну дверь"));
    let (phase, leaf) = scene.debug_door_part(door).expect("дверь найдена");
    assert_eq!(phase, 0.0, "на входе в уровень дверь закрыта (фаза 0)");

    // Скан пар: два гекса по разные стороны створки, отрезок между центрами проходит
    // ближе 0.7 к створке. Глаз — на высоте стоя (z + 1.8, {ДИЗ sub_581870}).
    let mut pair: Option<([f32; 3], [f32; 3])> = None;
    'search: for (a_index, a) in grid.hexes.iter().enumerate() {
        let offset_a = [a.center[0] - leaf[0], a.center[1] - leaf[1]];
        let distance_a = (offset_a[0] * offset_a[0] + offset_a[1] * offset_a[1]).sqrt();
        if !(0.6..3.5).contains(&distance_a) {
            continue;
        }
        for (b_index, b) in grid.hexes.iter().enumerate() {
            if b_index == a_index {
                continue;
            }
            let offset_b = [b.center[0] - leaf[0], b.center[1] - leaf[1]];
            let distance_b = (offset_b[0] * offset_b[0] + offset_b[1] * offset_b[1]).sqrt();
            if !(0.6..3.5).contains(&distance_b) {
                continue;
            }
            // По разные стороны створки (взаимная проекция на направление из створки).
            let dot = offset_a[0] * offset_b[0] + offset_a[1] * offset_b[1];
            if dot >= 0.0 {
                continue;
            }
            // Ближайшая точка отрезка a→b к створке — обязана быть рядом с ней.
            let segment = [b.center[0] - a.center[0], b.center[1] - a.center[1]];
            let length_squared = segment[0] * segment[0] + segment[1] * segment[1];
            if length_squared < f32::EPSILON {
                continue;
            }
            let t = (((leaf[0] - a.center[0]) * segment[0] + (leaf[1] - a.center[1]) * segment[1])
                / length_squared)
                .clamp(0.0, 1.0);
            let closest = [
                a.center[0] + segment[0] * t - leaf[0],
                a.center[1] + segment[1] * t - leaf[1],
            ];
            if closest[0] * closest[0] + closest[1] * closest[1] > 0.7 * 0.7 {
                continue;
            }
            let eye_a = [
                a.center[0],
                a.center[1],
                vision::eye_height(a.center[2], false),
            ];
            let eye_b = [
                b.center[0],
                b.center[1],
                vision::eye_height(b.center[2], false),
            ];
            pair = Some((eye_a, eye_b));
            break 'search;
        }
    }
    let (eye_a, eye_b) = pair.expect("дверь h_house обязана иметь гексы по обе стороны");

    // 1) Закрытая дверь режет луч живым (ещё не статичным) запросом.
    assert!(
        scene.vision_occluded(eye_a, eye_b),
        "закрытая створка {door} обязана блокировать луч сквозь проём"
    );

    // 2) Toggle тем же путём, что и щелчок игрока, часы — за пределы «клип + 0.2».
    assert!(
        scene.debug_open_object(door),
        "дверь {door} обязана открыться toggle'ом"
    );
    scene.set_clock_seconds(10.0);
    let (phase, _) = scene.debug_door_part(door).expect("дверь найдена");
    assert!(
        (phase - 1.0).abs() < 1e-3,
        "после клип+хвост фаза обязана стоять в 1.0, получено {phase}"
    );

    // 3) Та же пара: створка уехала из проёма — луч проходит.
    assert!(
        !scene.vision_occluded(eye_a, eye_b),
        "открытая дверь {door} обязана пропустить тот же луч \
         ([ДИЗ sub_427D40]: трасса деталей по живой матрице)"
    );
}
