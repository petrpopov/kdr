//! Тесты сцены: снимок сцены для отладки (`F11`) — пол под телом и вершины в полу.

use super::*;

/// Пол под телом по гексу и по трассе берётся там же, где стоит тело, и снимок без собранного GPU-уровня не падает, а честно говорит об этом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_floor_probe_answers_under_a_body_and_a_dump_without_gpu_says_so() {
    let scene = real_h_house();
    let (number, placement) = scene.bodies().next().expect("на h_house есть тела");
    let probe = scene.floor_probe(placement.position);
    assert!(
        probe.hex_z.is_some() && probe.trace_z.is_some(),
        "под телом #{number} обязан найтись и гекс, и поверхность по трассе: {probe:?}"
    );
    let text = scene.scene_dump(1, placement.position, Some(5.0), None);
    // Блок обрамлён метками начала и конца с номером снимка — по ним его ищут в журнале.
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.len() > 2,
        "блок без кадра не пустой — называет причину:\n{text}"
    );
    assert!(lines[0].contains("DUMP #1"), "{text}");
    assert!(lines[lines.len() - 1].contains("DUMP #1"), "{text}");
}

/// Вершина ниже поверхности пола считается врезанной, на полу и над ним — нет: на этом держится метка `ВРЕЗАНО В ПОЛ` блока.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_vertex_below_the_floor_is_counted_as_buried_and_one_above_is_not() {
    let scene = real_h_house();
    let (_, placement) = scene.bodies().next().expect("на h_house есть тела");
    let floor = scene
        .floor_probe(placement.position)
        .trace_z
        .expect("под телом есть пол");
    let at = |z: f32| Vec3::new(placement.position[0], placement.position[1], z);
    let (buried, checked, deepest) = scene.buried_vertices(&[at(floor - 0.3), at(floor + 0.05)]);
    assert_eq!((buried, checked), (1, 2), "врезана ровно вершина под полом");
    assert!(
        (deepest - 0.3).abs() < 0.05,
        "глубина врезания ~0,3 м, а не {deepest}"
    );
}

/// Номер снимка сквозной: другая карта (новая сцена) не начинает счёт с единицы, а старые файлы в каталоге не затираются.
#[test]
fn snapshot_serial_survives_a_map_change_and_skips_existing_files() {
    let dir = std::env::temp_dir().join(format!("kdr_serial_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kdr_snapshot_005_prison.png"), b"").unwrap();
    let state = std::sync::Mutex::new(None);
    let first = crate::level::scene::scene_dump::next_serial(&state, &dir);
    let after_map_change = crate::level::scene::scene_dump::next_serial(&state, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((first, after_map_change), (6, 7));
}
