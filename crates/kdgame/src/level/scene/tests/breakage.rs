//! Тесты сцены: стекло и разрушаемые объекты — граната их видит, разбитое исчезает целиком.

use super::*;

/// Пара точек по разные стороны стеклянной панели: отрезок на высоте глаз режет ТОЛЬКО эту панель (уровень и остальные объекты его не трогают).
pub(super) struct PaneCrossing {
    pub(super) pane: String,
    pub(super) from_hex: usize,
    pub(super) to_hex: usize,
    /// Точка и нормаль пересечения панели отрезком.
    pub(super) crossing: [f32; 3],
    pub(super) normal: [f32; 3],
}

pub(super) fn side(point: [f32; 3], crossing: [f32; 3], normal: [f32; 3]) -> f32 {
    (0..3)
        .map(|axis| (point[axis] - crossing[axis]) * normal[axis])
        .sum()
}

/// Первая подходящая пара гексов за стеклом в `police_dept`.
pub(super) fn find_a_pane_crossing(scene: &mut GameScene) -> PaneCrossing {
    let grid = scene.world.grid.clone().expect("сетка");
    let panes: Vec<(usize, String, [f32; 3])> = scene
        .objects
        .level
        .iter()
        .enumerate()
        .filter(|(_, object)| {
            object.mesh_name.to_ascii_lowercase().contains("glass")
                && !object.name.is_empty()
                && object
                    .box_aabb()
                    .is_some_and(|(low, high)| high[2] - low[2] > 2.0)
        })
        .filter_map(|(index, object)| {
            let (low, high) = object.box_aabb()?;
            Some((
                index,
                object.name.clone(),
                [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, low[2]],
            ))
        })
        .collect();
    for (index, name, centre) in panes {
        let near: Vec<usize> = (0..grid.hexes.len())
            .filter(|&at| {
                let c = grid.hexes[at].center;
                (c[0] - centre[0]).abs() < 6.0
                    && (c[1] - centre[1]).abs() < 6.0
                    && (c[2] - centre[2]).abs() < 1.5
            })
            .collect();
        for &a in &near {
            for &b in &near {
                let (ca, cb) = (grid.hexes[a].center, grid.hexes[b].center);
                let span = ((ca[0] - cb[0]).powi(2) + (ca[1] - cb[1]).powi(2)).sqrt();
                if !(3.0..=6.0).contains(&span) || (ca[2] - cb[2]).abs() > 0.3 {
                    continue;
                }
                let p = [ca[0], ca[1], ca[2] + 1.4];
                let q = [cb[0], cb[1], cb[2] + 1.4];
                let direction = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                if scene.level.world_trace.occluded(p, q) {
                    continue;
                }
                let Some(nearest) = nearest_world_hit(
                    &scene.level,
                    &scene.objects,
                    scene.world.clock_seconds,
                    p,
                    direction,
                    1.0,
                ) else {
                    continue;
                };
                let pane_hit = scene
                    .destruction
                    .object_mesh_trace(index, &scene.objects.object_draws, &scene.world.prepared)
                    .cast(p, direction, 1.0);
                let Some(pane_hit) = pane_hit else { continue };
                if (pane_hit.distance - nearest.distance).abs() > 1e-4 {
                    continue;
                }
                return PaneCrossing {
                    pane: name,
                    from_hex: a,
                    to_hex: b,
                    crossing: pane_hit.point,
                    normal: pane_hit.normal,
                };
            }
        }
    }
    panic!("на police_dept не нашлось пары гексов по разные стороны стеклянной панели");
}

/// Граната оригинала летит по трассе, в которой есть меши объектов (`sub_40DF10` → `sub_433E00`): стеклянная панель её отражает, а не пропускает. Порт пропускал: граната падала внутри здания, и стекло оставалось проходимым после взрыва.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_thrown_grenade_bounces_off_a_glass_pane_instead_of_flying_through() {
    let mut scene = real_level("police_dept");
    let crossing = find_a_pane_crossing(&mut scene);
    let grid = scene.world.grid.clone().expect("сетка");
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .or_else(|| {
            scene
                .bodies()
                .find(|(_, placement)| placement.strength.is_some())
        })
        .map(|(number, _)| number)
        .expect("на police_dept есть тело со статами");
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    assert!(scene.debug_teleport_body(thrower, crossing.from_hex));
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    let aim = grid.hexes[crossing.to_hex].center;
    let start_side = side(
        grid.hexes[crossing.from_hex].center,
        crossing.crossing,
        crossing.normal,
    );
    assert!(scene.debug_throw_between(thrower, aim), "бросок состоялся");
    scene.debug_finish_throw();
    let flight = scene.debug_last_flight().expect("полёт записан").clone();
    let wrong_side: Vec<_> = flight
        .nodes
        .iter()
        .filter(|(_, point)| side(*point, crossing.crossing, crossing.normal) * start_side < 0.0)
        .collect();
    assert!(
        wrong_side.is_empty(),
        "граната пролетела сквозь {} ({} узлов за панелью, посадка {:?})",
        crossing.pane,
        wrong_side.len(),
        flight.landing
    );
}

/// Нарисовано ли ещё хоть одно размещение имени (непустая геометрия дроу в слепке уровня).
fn is_still_drawn(scene: &GameScene, name: &str) -> bool {
    scene
        .objects
        .level
        .iter()
        .enumerate()
        .filter(|(_, object)| object.name.eq_ignore_ascii_case(name))
        .any(|(index, _)| {
            scene.objects.object_draws.get(&index).is_some_and(|draws| {
                draws
                    .iter()
                    .any(|&draw| !scene.world.prepared.draws[draw].indices.is_empty())
            })
        })
}

fn blast_at(point: [f32; 3]) -> explosion::Blast {
    explosion::Blast {
        point,
        radius: 4.0,
        // Стекло `police_dept` держит 800 ОЗ: взрыв без урона его не пробивает ({ПСК sub_430BD0}).
        damage: [(1, 10_000.0), (0, 0.0), (0, 0.0)],
    }
}

/// Стекло, которого достал взрыв, открывает клетки и исчезает с экрана: нарисованное окно поверх проходимых клеток — дефект. `glass_01` police_dept — не анимированная деталь, раньше с экрана снимались только створки.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn glass_opened_by_a_blast_is_no_longer_drawn() {
    let mut scene = real_level("police_dept");
    let name = "glass_01";
    assert!(is_still_drawn(&scene, name), "до взрыва стекло стоит");
    let cells = scene.objects.doors.cells().cells(name).to_vec();
    assert!(!cells.is_empty(), "стекло стоит в реестре клеток");
    let centre = scene
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.hex(cells[0].0, cells[0].1))
        .expect("гекс стекла")
        .center;
    scene.blow_doors_open(&blast_at(centre));
    assert!(
        scene
            .objects
            .doors
            .get(name)
            .is_some_and(|door| door.forced),
        "взрыв выбил стекло"
    );
    assert!(
        !is_still_drawn(&scene, name),
        "выбитое стекло убрано с экрана"
    );
}

/// Разрушение прячет ВСЕ детали объекта, а не первую найденную: `door_conf` police_dept — две створки под одним именем (сущность оригинала — владелец всех деталей, `sub_436100`).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn destroying_an_object_hides_every_part_sharing_its_name() {
    let mut scene = real_level("police_dept");
    let name = "door_conf";
    let parts = scene.objects.level.by_name(name).count();
    assert!(parts >= 2, "у {name} несколько деталей, нашлось {parts}");
    assert!(is_still_drawn(&scene, name));
    assert!(scene.destroy_object(name, "script", None).is_some());
    assert!(
        !is_still_drawn(&scene, name),
        "остались нарисованными детали {name}"
    );
}
