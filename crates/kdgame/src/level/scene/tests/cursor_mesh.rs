//! Курсор ловит тело ТРЕУГОЛЬНИКАМИ его позы, а не цилиндром. Жалоба владельца 2026-10-16: «курсор часто промахивается по модели, пока не повернёшь камеру» — у порта цилиндр `0.5 × 1.9` от ступней, у оригинала меш.
//!
//! {ДИЗ 0x55DBB8} курсор строит трассер `sub_4993C0` маской `0x67`; {ДИЗ 0x4994D6..0x4994DB} бит `8` маски → байт `+0x63` (у `0x67` он снят); {ДИЗ 0x520DA8..0x520DBC} `sub_5208F0` отдаёт этот байт последним аргументом `sub_547DA0` → слот `+0x2C` = `RealEntity::trace`; {ДИЗ 0x44AAA4} нулевой байт уводит на `0x44AB24` — перебор треугольников деформированного скина (`sub_4B29D0`, `0x44ABB0`). Тот же путь, что у пули (маска `0x80`), поэтому кандидат-тело курсора строится тем же [`GameScene::bullet_body`].
//! Поза безоконного прогона задаётся швом [`GameScene::bullet_hit_mesh`] (`posed_mesh_seam`), как в `bullet_trace.rs`.

use super::bullet_trace::box_mesh;
use super::*;

/// Физическая экранная точка кадра `frame_size`, в которую камера проецирует `world`.
fn screen_of(scene: &GameScene, world: Vec3) -> (f64, f64) {
    let (width, height) = scene.input.frame_size;
    let clip = scene
        .rig
        .camera
        .view_projection_matrix(width as f32 / height as f32)
        * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    (
        f64::from((ndc.x + 1.0) * 0.5 * width as f32),
        f64::from((1.0 - ndc.y) * 0.5 * height as f32),
    )
}

/// Мышь в физическую точку `at` и кадр после движения — тот же пересчёт, что у `move_mouse`, но без округления до пикселя.
fn hover(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, at: (f64, f64)) -> Option<Pick> {
    scene.on_event(UiEvent::CursorPosition { physical: at }, ctx);
    scene.refresh_cursor_manager(800, 600);
    scene.cursor.pick
}

/// `h_house` с мышью, камера над бойцом отряда `body`, направление луча на его грудь и горизонталь поперёк луча.
fn aimed_at_squad_body(index_in_squad: usize) -> (GameScene, usize, Vec3, Vec3) {
    let mut scene = h_house_with_a_mouse().expect("h_house");
    let body = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .nth(index_in_squad)
        .expect("на h_house стоит отряд");
    let position = scene.body(body).position;
    scene.center_camera_on_body_over(position, 0.0);
    scene.settle_camera();
    scene.rig.tactical_cursor = true;
    let chest = Vec3::from_array(position) + Vec3::Z * 1.2;
    let ray = (chest - scene.rig.camera.position()).normalize();
    let across = ray.cross(Vec3::Z).normalize();
    (scene, body, chest, across)
}

/// Поза тела `body` — осевой ящик `centre ± half` по горизонтали, от ступней до `height`.
fn pose_box(scene: &mut GameScene, body: usize, centre: Vec3, half: f32, height: f32) {
    let floor = scene.body(body).position[2];
    scene.inflight.posed_mesh_seam.insert(
        body,
        box_mesh(
            Vec3::new(centre.x - half, centre.y - half, floor),
            Vec3::new(centre.x + half, centre.y + half, floor + height),
        ),
    );
    scene.cursor.pick_dirty = true;
}

/// Луч в грудь бойца: пока фигура на месте — тело выбрано; фигура сдвинута поперёк луча на `0.35` м (внутри прежнего цилиндра радиуса `0.5`, мимо треугольников) — тело НЕ выбрано, курсор уходит на то, что за ним. Краснеет на цилиндре: он ловил оба луча.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_ray_past_the_figure_misses_the_body_the_old_cylinder_would_catch() {
    let (mut scene, body, chest, across) = aimed_at_squad_body(0);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let base = Vec3::from_array(scene.body(body).position);
    let at = screen_of(&scene, chest);

    pose_box(&mut scene, body, base, 0.25, 1.8);
    let on = hover(&mut scene, &mut ctx, at).expect("наведение обязано что-то посчитать");
    assert_eq!(
        on.body(),
        Some(body as u32),
        "луч в грудь фигуры обязан выбрать тело: {on:?}"
    );

    pose_box(&mut scene, body, base + across * 0.35, 0.1, 1.8);
    let beside = hover(&mut scene, &mut ctx, (at.0 + 1.0, at.1)).expect("наведение");
    assert_ne!(
        beside.body(),
        Some(body as u32),
        "луч в 0.35 м от фигуры прошёл мимо её треугольников, тело выбираться не должно \
         (цилиндр радиуса 0.5 его ловил): {beside:?}"
    );
}

/// Первая экранная точка на борту корпуса `body` (в 1–1.5 м от оси, по обе стороны поперёк луча), которая выбирает тело. Стороны перебираются: в доме `h_house` с одной стороны луч упирается в навес. `None` — ни одна точка борта тело не выбрала (цилиндр радиуса `0.5` до них не дотягивается).
fn hull_edge(
    scene: &mut GameScene,
    ctx: &mut SceneCtx<'_>,
    body: usize,
    chest: Vec3,
    across: Vec3,
) -> Option<(f64, f64)> {
    [1.5_f32, -1.5, 1.0, -1.0].into_iter().find_map(|offset| {
        let at = screen_of(scene, chest + across * offset);
        let pick = hover(scene, ctx, at)?;
        (pick.body() == Some(body as u32)).then_some(at)
    })
}

/// Широкая машина (ящик 4×4×2.5) ловит курсор всем корпусом: луч в борт в 1–1.5 м от оси выбирает тело. Краснеет на цилиндре радиуса `0.5`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_wide_hull_is_picked_far_from_its_axis() {
    let (mut scene, body, chest, across) = aimed_at_squad_body(0);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let base = Vec3::from_array(scene.body(body).position);
    pose_box(&mut scene, body, base, 2.0, 2.5);

    assert!(
        hull_edge(&mut scene, &mut ctx, body, chest, across).is_some(),
        "борт широкого корпуса в 1–1.5 м от оси обязан ловить курсор"
    );
}

/// Клик рукой (нажатие, дрожь мыши, отпускание) по краю широкого корпуса своего НЕвыделенного бойца выделяет его: клик решает тот же меш. Краснеет на цилиндре: под курсором гекс, выделять некого. На `h_house` в отряде один боец, поэтому выделение снимается заранее.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_jittery_click_on_the_edge_of_a_wide_hull_selects_it() {
    let (mut scene, target, chest, across) = aimed_at_squad_body(0);
    scene.world.selected = None;
    let base = Vec3::from_array(scene.body(target).position);
    pose_box(&mut scene, target, base, 2.0, 2.5);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    let edge = hull_edge(&mut scene, &mut ctx, target, chest, across)
        .expect("курсор над краем корпуса обязан выбирать тело");
    scene.on_event(mouse_event(true), &mut ctx);
    hover(&mut scene, &mut ctx, (edge.0 + 1.0, edge.1 + 1.0));
    scene.on_event(mouse_event(false), &mut ctx);
    assert_eq!(
        scene.world.selected,
        Some(target),
        "клик по краю корпуса своего бойца обязан выделить его"
    );
}

/// ВЗ, `pd_5floor_ua`: у `Box127` в данных `box_size` 33×26 м — ящик накрывает весь зал. {ДИЗ sub_570DA0} Оригинал ловит именованный объект по мешу, поэтому курсор над полом зала — гекс, а не «использовать box127»; раньше порт ловил по ящику, и клик уводил бойца к ящику. Краснеет на ящике: почти каждый гекс зала отвечал объектом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn power_of_law_an_oversized_box_size_does_not_capture_the_cursor_over_the_hall() {
    let Some(base) = crate::test_support::paths::stock_dir()
        .filter(|dir| dir.join("Data").is_dir() && dir.join("PoLmis").is_dir())
    else {
        eprintln!("нет данных «Власти Закона» (KDR_STOCK_DIR) — тест пропущен");
        return;
    };
    let mut scene = GameScene::load(Rc::new(Assets::new(base)), "pd_5floor_ua")
        .expect("pd_5floor_ua must load");
    let (index, (low, high)) = scene
        .objects
        .level
        .iter()
        .enumerate()
        .find(|(_, object)| object.name.eq_ignore_ascii_case("box127"))
        .and_then(|(index, object)| Some((index, object.box_aabb()?)))
        .expect("на pd_5floor_ua есть Box127 с box_size");
    assert!(
        high[0] - low[0] > 20.0,
        "ящик Box127 огромный — иначе тест ничего не меряет: {low:?}..{high:?}"
    );
    let hexes: Vec<(usize, Vec3)> = scene
        .debug_grid()
        .expect("сетка pd_5floor_ua")
        .hexes
        .iter()
        .enumerate()
        .map(|(hex, cell)| (hex, Vec3::from_array(cell.center)))
        .filter(|(_, c)| {
            (low[0]..=high[0]).contains(&c.x)
                && (low[1]..=high[1]).contains(&c.y)
                && c.z < high[2]
                && c.z > low[2] - 0.5
        })
        .collect();
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;
    let (mut total, mut named) = (0usize, 0usize);
    for (hex, centre) in hexes.iter().step_by(25) {
        assert!(scene.debug_camera_to(*hex));
        scene.settle_camera();
        let (x, y) = screen_of(&scene, *centre);
        scene.input.cursor_screen = Some((x as f32, y as f32));
        scene.update_cursor_pick();
        total += 1;
        if matches!(scene.cursor.pick, Some(Pick::Named { id, .. }) if id as usize == index) {
            named += 1;
        }
    }
    assert!(total >= 10, "в ящике мало гексов: {total}");
    assert!(
        named * 10 <= total,
        "курсор над полом зала ловит Box127 на {named} из {total} гексов"
    );

    // Сам шкаф ловится: луч в центр каждого его треугольника — хоть один отвечает Box127.
    let centres: Vec<Vec3> = scene.objects.object_draws[&index]
        .iter()
        .flat_map(|&draw| {
            let draw = &scene.world.prepared.draws[draw];
            let model = glam::Mat4::from_cols_array(&draw.model);
            draw.indices
                .chunks_exact(3)
                .map(|corners| {
                    corners
                        .iter()
                        .map(|&i| {
                            model.transform_point3(Vec3::from(draw.vertices[i as usize].position))
                        })
                        .sum::<Vec3>()
                        / 3.0
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut caught = 0usize;
    for centre in &centres {
        scene.center_camera_on_over(centre.to_array(), 0.0);
        scene.settle_camera();
        let (x, y) = screen_of(&scene, *centre);
        scene.input.cursor_screen = Some((x as f32, y as f32));
        scene.update_cursor_pick();
        if matches!(scene.cursor.pick, Some(Pick::Named { id, .. }) if id as usize == index) {
            caught += 1;
        }
    }
    assert!(
        caught > 0,
        "луч в треугольники шкафа ни разу не выбрал Box127 ({} треугольников)",
        centres.len()
    );
}
