//! ВЗ `plaza_1`, торец моста: волна `soldier_a/soldier_b` (зона `first_wave`) стоит под конусами света прожекторов (`object04`, `ghost yes`, материал `volum_light`). Курсор оригинала конусы пропускает ({ДИЗ 0x520999..0x5209CA}: маска курсора `0x67` → маска объектов `8`, у `ghost` флаги `0x0A`), у порта луч курсора в них упирался: тела под конусом не выбирались, гекс под ними не ставился, Ctrl-выстрел и граната целились в точку на конусе (бросок Артура из лога владельца: цель на 3 м выше настила, граната улетела за край карты).
use super::*;
use crate::logic::pol::world::ScriptWorld;
use crate::logic::world_trace::RayCast;

/// `plaza_1` из данных ВЗ с заспавненной волной; `None` — данных нет. Второе — номера тел волны.
fn plaza_with_wave() -> Option<(GameScene, Vec<usize>)> {
    let base = crate::test_support::paths::stock_dir()
        .filter(|dir| dir.join("Data").is_dir() && dir.join("PoLmis").is_dir())?;
    install_triggerless_campaign();
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(base)),
        "plaza_1",
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("plaza_1 must load");
    let before: Vec<usize> = scene.bodies().map(|(n, _)| n).collect();
    assert!(
        scene.spawn_by_sys_id("soldier_a") > 0,
        "СТЕНД: волна soldier_a"
    );
    assert!(
        scene.spawn_by_sys_id("soldier_b") > 0,
        "СТЕНД: волна soldier_b"
    );
    let wave = scene
        .bodies()
        .map(|(n, _)| n)
        .filter(|n| !before.contains(n))
        .collect();
    Some((scene, wave))
}

/// Пересекает ли вертикаль над точкой `at` грани `ghost`-детали (конус света).
fn under_a_ghost_part(scene: &GameScene, at: [f32; 3]) -> bool {
    let origin = Vec3::new(at[0], at[1], at[2] + 30.0);
    let down = Vec3::new(0.0, 0.0, -1.0);
    scene.objects.anim_parts.iter().any(|part| {
        scene
            .objects
            .level
            .get(part.placement)
            .is_some_and(|object| object.ghost)
            && part.draws.iter().any(|(draw, _)| {
                let draw = &scene.world.prepared.draws[*draw];
                let model = glam::Mat4::from_cols_array(&draw.model);
                let corner =
                    |k: u32| model.transform_point3(Vec3::from(draw.vertices[k as usize].position));
                draw.indices.chunks_exact(3).any(|c| {
                    pick::ray_vs_triangle(origin, down, &[corner(c[0]), corner(c[1]), corner(c[2])])
                        .is_some()
                })
            })
    })
}

/// Луч курсора над бойцом волны, стоящим под конусом: доходит до настила, а с бойцом-кандидатом выбирает его.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_cursor_passes_the_ghost_light_cones_over_the_bridge_end() {
    let Some((scene, wave)) = plaza_with_wave() else {
        crate::testkit::skip::no_data("нет данных «Власти Закона» (KDR_STOCK_DIR) —");
        return;
    };
    let covered: Vec<usize> = wave
        .iter()
        .copied()
        .filter(|&n| under_a_ghost_part(&scene, scene.body(n).position))
        .collect();
    assert!(
        covered.len() >= 3,
        "СТЕНД: бойцы волны стоят под конусами света ({} из {})",
        covered.len(),
        wave.len()
    );
    let grid = scene.world.grid.as_ref().expect("сетка");
    let trace = FireTrace::new(&scene.level, &scene.objects, scene.world.clock_seconds);
    for &n in &covered {
        let base = scene.body(n).position;
        // Камера сверху и с наклоном, как у игрока над торцом моста.
        for offset in [[0.0f32, 0.0, 30.0], [0.0, -20.0, 20.0], [12.0, -12.0, 18.0]] {
            let origin = Vec3::new(
                base[0] + offset[0],
                base[1] + offset[1],
                base[2] + 1.0 + offset[2],
            );
            let direction = (Vec3::new(base[0], base[1], base[2] + 1.0) - origin).normalize();
            let reach = (Vec3::new(base[0], base[1], base[2] + 1.0) - origin).length();
            let hit = trace
                .cast_ray(origin.to_array(), direction.to_array(), 200.0)
                .expect("луч доходит до настила");
            assert!(
                hit.distance > reach - 0.5,
                "{}: луч сверху {offset:?} упёрся в {:?} за {:.1} до бойца ({reach:.1})",
                scene.body_id(n),
                hit.point,
                hit.distance
            );
            let candidate = [BodyCandidate {
                id: n as u32,
                base,
                lying: false,
                posed: None,
                mesh: None,
            }];
            let picked = pick::pick_ray_world(
                origin,
                direction,
                grid,
                Some(&trace),
                &candidate,
                &[],
                200.0,
            );
            assert!(
                matches!(picked, Pick::Body { id, .. } if id == n as u32),
                "{}: курсор сверху {offset:?} выбирает бойца, а не {picked:?}",
                scene.body_id(n)
            );
        }
    }
}

/// Граната в точку, которую курсор выбрал над бойцом под конусом, ложится рядом с ним, а не улетает за край карты.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_aimed_by_the_cursor_under_a_light_cone_lands_on_the_bridge() {
    let Some((mut scene, wave)) = plaza_with_wave() else {
        crate::testkit::skip::no_data("нет данных «Власти Закона» (KDR_STOCK_DIR) —");
        return;
    };
    let victim = wave
        .iter()
        .copied()
        .find(|&n| under_a_ghost_part(&scene, scene.body(n).position))
        .expect("СТЕНД: боец волны под конусом света");
    let base = scene.body(victim).position;
    let grid = scene.world.grid.clone().expect("сетка");
    // Метатель — на настиле в 6 гексах от цели, с одной стороны с камерой.
    let thrower = scene
        .bodies()
        .find(|(n, b)| !wave.contains(n) && b.strength.is_some() && b.dexterity.is_some())
        .map(|(n, _)| n)
        .expect("СТЕНД: тело со статами");
    let (vx, vy) = grid
        .coords(scene.body(victim).hex)
        .expect("координаты цели");
    let stand = (vy.saturating_sub(12)..vy)
        .rev()
        .filter_map(|y| grid.index(vx, y))
        .find(|&h| {
            !crate::logic::hex::hex_is_solid(&grid.hexes[h])
                && (grid.hexes[h].center[2] - base[2]).abs() < 0.5
                && scene.bodies().all(|(_, b)| b.hex != h)
                && {
                    let c = grid.hexes[h].center;
                    ((c[0] - base[0]).powi(2) + (c[1] - base[1]).powi(2)).sqrt() > 4.0
                }
        })
        .expect("СТЕНД: свободный гекс настила перед целью");
    assert!(scene.debug_teleport_body(thrower, stand));
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    // Точка прицела — та, что даст курсор при взгляде сверху на цель (вид игрока над торцом моста).
    let origin = Vec3::new(base[0], base[1], base[2] + 31.0);
    let direction = Vec3::new(0.0, 0.0, -1.0);
    let aim = {
        let trace = FireTrace::new(&scene.level, &scene.objects, scene.world.clock_seconds);
        match pick::pick_ray_world(origin, direction, &grid, Some(&trace), &[], &[], 200.0) {
            Pick::Hex { point, .. } => point,
            other => panic!("курсор над целью выбирает пол, а не {other:?}"),
        }
    };
    assert!(
        (aim[2] - base[2]).abs() < 0.5,
        "точка курсора на настиле ({aim:?}), а не на конусе над бойцом ({base:?})"
    );
    assert!(scene.debug_throw_between(thrower, aim), "бросок состоялся");
    scene.debug_finish_throw();
    let landing = scene.debug_last_flight().expect("полёт записан").landing;
    let miss = ((landing[0] - aim[0]).powi(2) + (landing[1] - aim[1]).powi(2)).sqrt();
    assert!(
        (landing[2] - base[2]).abs() < 0.5 && miss < 5.0,
        "граната легла на мост у цели: посадка {landing:?}, прицел {aim:?}"
    );
}
