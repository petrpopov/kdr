use super::*;

fn posed_camera(position: Vec3, yaw_degrees: f32, pitch_degrees: f32) -> Camera {
    Camera::from_pose(
        &Obb3::empty(),
        CameraPose {
            position,
            yaw_radians: yaw_degrees.to_radians(),
            pitch_radians: pitch_degrees.to_radians(),
        },
    )
}

// Camera::up

#[test]
fn up_is_world_up_at_the_default_pose() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    assert!(camera.up().distance(Camera::WORLD_UP) < 1e-6);
}

#[test]
fn up_stays_orthogonal_to_forward_and_right_at_a_tilted_pose() {
    let camera = posed_camera(Vec3::ZERO, 37.0, -22.0);
    let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
    assert!(
        forward.dot(up).abs() < 1e-5,
        "forward.up = {}",
        forward.dot(up)
    );
    assert!(right.dot(up).abs() < 1e-5, "right.up = {}", right.dot(up));
    assert!((up.length() - 1.0).abs() < 1e-5);
}

// unproject_direction / Camera::cursor_ray (≙ `sub_494840`)

/// ЦЕНТР экрана всегда обязан развёртываться ровно в [`Camera::forward`]: при `u = v = 0.5` и `ndcX`, и `ndcY` нули независимо от FOV и соотношения сторон, так что формула сворачивается в `dir = forward` — главное требование задачи («центр экрана даёт луч, совпадающий с camera.forward()»). Проверено по нескольким парам width/height И нескольким вертикальным FOV (не только [`Camera::VERTICAL_FOV_RADIANS`]): мутацию, меняющую местами `proj_m00`/`proj_m11`, в пикселе ЦЕНТРА не видно (оба сокращаются из луча с `ndcX = ndcY = 0`), но обмен структурно здесь всё же упражняется; один этот тест такую мутацию не поймал бы, поэтому рядом существует [`m00_and_m11_are_not_interchangeable_off_center`].
#[test]
fn screen_center_always_unprojects_to_forward() {
    let camera = posed_camera(Vec3::new(3.0, -5.0, 2.0), 40.0, -15.0);
    for (width, height) in [
        (800.0, 600.0),
        (1920.0, 1080.0),
        (1.0, 1.0),
        (640.0, 1200.0),
    ] {
        for fov_degrees in [30.0, 60.0, 90.0, 120.0] {
            let direction = unproject_direction(
                camera.forward(),
                camera.right(),
                camera.up(),
                (fov_degrees as f32).to_radians(),
                width / height,
                width / 2.0,
                height / 2.0,
                width,
                height,
            );
            assert!(
                direction.distance(camera.forward()) < 1e-4,
                "{width}x{height} @ {fov_degrees} deg: {direction:?} != {:?}",
                camera.forward()
            );
        }
    }
    // И через привязанную к Camera удобную обёртку, на её собственном фиксированном FOV.
    let via_camera = camera.cursor_ray(400.0, 300.0, 800.0, 600.0);
    assert!(via_camera.distance(camera.forward()) < 1e-4);
}

/// Противоположные углы экрана должны развёртываться в направления, зеркальные друг другу через [`Camera::forward`], то есть `(corner_a - forward)` и `(forward - corner_b)` указывают в одну сторону с точностью до нелинейности нормализации луча. Проверено дешёвым способом: отклонения двух угловых лучей от центра, спроецированные на `right`/`up`, противоположны по знаку (точно для направления ДО нормализации; нормализация лишь меняет величину, так что соотношение знаков переживает её, пока ненормированное отклонение ненулевое, что ненулевой FOV гарантирует).
#[test]
fn opposite_corners_deviate_symmetrically_from_center() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let (width, height) = (800.0_f32, 600.0_f32);
    let top_left = camera.cursor_ray(0.0, 0.0, width, height);
    let bottom_right = camera.cursor_ray(width, height, width, height);
    let deviation = |ray: Vec3| ray - camera.forward();
    let a = deviation(top_left);
    let b = deviation(bottom_right);
    // После нормализации не ровно `-b` (разные величины до неё), но компоненты RIGHT/UP обязаны иметь противоположные знаки: верхний левый уходит влево и вверх, нижний правый — вправо и вниз.
    assert!(a.dot(camera.right()) < 0.0, "top-left must lean left");
    assert!(a.dot(camera.up()) > 0.0, "top-left must lean up");
    assert!(b.dot(camera.right()) > 0.0, "bottom-right must lean right");
    assert!(b.dot(camera.up()) < 0.0, "bottom-right must lean down");
}

/// Верхняя строка физических пикселей (`screen_y = 0`) обязана смещать луч к `+up`, нижняя — к `-up`: закрепляет ведущий знак `-` у `ndcY` (экранный `y` растёт вниз, мировой `up` — нет). Мутация, убирающая этот знак (`ndcY = (2v-1)/proj_m11`), заставляет ВЕРХ экрана смотреть ВНИЗ, что тест ловит напрямую.
#[test]
fn top_of_screen_biases_up_not_down() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let (width, height) = (800.0_f32, 600.0_f32);
    let top = camera.cursor_ray(width / 2.0, 0.0, width, height);
    let bottom = camera.cursor_ray(width / 2.0, height, width, height);
    assert!(
        (top - camera.forward()).dot(camera.up()) > 0.0,
        "top must lean up"
    );
    assert!(
        (bottom - camera.forward()).dot(camera.up()) < 0.0,
        "bottom must lean down"
    );
}

/// `proj_m00` (масштаб по x) и `proj_m11` (по y) действительно различаются, когда соотношение сторон не 1:1: мутация, меняющая, какая из них управляет `ndcX`, а какая `ndcY`, переворачивает это сравнение.
///
/// Сравнение надо делать при ОДНОМ И ТОМ ЖЕ ДРОБНОМ смещении от центра по `u` и `v` (например, `10%` ширины кадра и `10%` его высоты), а не при одинаковом ЧИСЛЕ ПИКСЕЛЕЙ в каждом направлении — сравнение по одинаковому числу пикселей ловушка: шаг `ndcX` на пиксель — `(2/width)/proj_m00`, а `ndcY` — `(2/height)/proj_m11`; подстановка `proj_m00 = proj_m11/aspect = proj_m11 * height/width` делает множители `width`/`height` ТОЧНО сокращающимися с собственной поправкой `proj_m00` на соотношение сторон, так что зонд по одинаковому числу пикселей меряет ОДИНАКОВЫЙ наклон при любых сторонах (прежняя версия теста брала пиксели и не могла упасть, мутация или нет, — именно поправка на соотношение сторон делает свою работу: экранные пиксели «квадратны» в пространстве углов). При одинаковом ДРОБНОМ смещении `f` `ndcX = 2f/proj_m00` и `ndcY = 2f/proj_m11` НЕ сокращаются, и на кадре 800×600 (`aspect = 4/3 > 1`, значит `proj_m00 < proj_m11`) тот же дробный шаг вправо от центра обязан наклонять луч БОЛЬШЕ, чем такой же дробный шаг вверх, — обмен `proj_m00`/`proj_m11` в формуле переворачивает это неравенство, что тест ловит.
#[test]
fn m00_and_m11_are_not_interchangeable_off_center() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let (width, height) = (800.0_f32, 600.0_f32); // aspect 4/3, > 1
    let fraction = 0.1_f32;
    let center = camera.cursor_ray(width / 2.0, height / 2.0, width, height);
    let right_of_center =
        camera.cursor_ray(width / 2.0 + fraction * width, height / 2.0, width, height);
    let above_center =
        camera.cursor_ray(width / 2.0, height / 2.0 - fraction * height, width, height);
    let right_lean = (right_of_center - center).dot(camera.right());
    let up_lean = (above_center - center).dot(camera.up());
    assert!(right_lean > 0.0 && up_lean > 0.0);
    assert!(
        right_lean > up_lean,
        "a wider-than-tall frame must lean MORE per FRACTIONAL step horizontally than \
             vertically (proj_m00 < proj_m11 when aspect > 1): right_lean={right_lean} \
             up_lean={up_lean}"
    );
}

#[test]
fn cursor_ray_is_always_normalized() {
    let camera = posed_camera(Vec3::new(1.0, 2.0, 3.0), 71.0, 12.0);
    for (x, y) in [
        (0.0, 0.0),
        (800.0, 0.0),
        (0.0, 600.0),
        (800.0, 600.0),
        (400.0, 300.0),
    ] {
        let ray = camera.cursor_ray(x, y, 800.0, 600.0);
        assert!((ray.length() - 1.0).abs() < 1e-5, "({x},{y}) -> {ray:?}");
    }
}

#[test]
fn degenerate_frame_size_falls_back_to_forward_rather_than_nan() {
    let camera = posed_camera(Vec3::ZERO, 12.0, -5.0);
    for (w, h) in [
        (0.0, 600.0),
        (800.0, 0.0),
        (f32::NAN, 600.0),
        (800.0, f32::INFINITY),
    ] {
        let ray = camera.cursor_ray(400.0, 300.0, w, h);
        assert_eq!(ray, camera.forward());
    }
}

// Camera::box_outside_view (≙ `sub_4AF970`: ящик целиком за одной из шести плоскостей)

#[test]
fn a_box_in_front_of_the_camera_is_in_view_and_one_behind_or_far_aside_is_not() {
    // Смотрит вдоль +Y (yaw 0), горизонтально.
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let half = Vec3::splat(0.5);
    let aspect = 16.0 / 9.0;
    let at = |centre: Vec3| camera.box_outside_view(aspect, centre - half, centre + half);
    assert!(!at(Vec3::new(0.0, 10.0, 0.0)), "прямо по курсу");
    assert!(at(Vec3::new(0.0, -10.0, 0.0)), "за спиной");
    assert!(at(Vec3::new(200.0, 10.0, 0.0)), "далеко вбок");
    assert!(at(Vec3::new(0.0, 10.0, 100.0)), "далеко вверх");
    assert!(at(Vec3::new(0.0, 10_000.0, 0.0)), "за дальней плоскостью");
}

#[test]
fn a_box_straddling_the_frustum_edge_still_counts_as_in_view() {
    let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
    let aspect = 4.0 / 3.0;
    // Правый край на дистанции 10: x = 10 * tan(полуугол по горизонтали); ящик шириной 4 накрывает его.
    let edge = 10.0 * ((Camera::vertical_fov_for_aspect(aspect) * 0.5).tan() * aspect);
    let low = Vec3::new(edge - 2.0, 10.0, -0.5);
    let high = Vec3::new(edge + 2.0, 10.5, 0.5);
    assert!(!camera.box_outside_view(aspect, low, high));
}

/// Размеры окна, на которых игра обязана работать ({ОТСТ решение владельца}: «уметь запускать в разных разрешениях»): от холста меню до 8K, 4:3, 16:10, 16:9, 21:9 и 32:9.
pub(crate) const SUPPORTED_WINDOW_SIZES: &[(u32, u32)] = &[
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1366, 768),
    (1600, 1200),
    (1920, 1080),
    (1920, 1200),
    (2560, 1080),
    (2560, 1440),
    (3440, 1440),
    (3840, 2160),
    (5120, 1440),
    (7680, 4320),
];

/// Клик попадает туда, где пиксель: луч под курсором, спроецированный той же матрицей кадра, возвращается в тот же пиксель при ЛЮБОМ размере окна (пропорции, поле зрения, обрезка).
#[test]
fn the_cursor_ray_lands_back_on_its_pixel_at_every_supported_window_size() {
    let camera = posed_camera(Vec3::new(10.0, 20.0, 5.0), 33.0, -35.0);
    for &(width, height) in SUPPORTED_WINDOW_SIZES {
        let (w, h) = (width as f32, height as f32);
        let view_projection = camera.view_projection_matrix(w / h);
        for (fx, fy) in [
            (0.5, 0.5),
            (0.02, 0.02),
            (0.98, 0.02),
            (0.02, 0.98),
            (0.98, 0.98),
            (0.25, 0.75),
            (0.75, 0.25),
        ] {
            let (x, y) = (fx * w, fy * h);
            let ray = camera.cursor_ray(x, y, w, h);
            let clip = view_projection * (camera.pose.position + ray * 25.0).extend(1.0);
            let (ndc_x, ndc_y) = (clip.x / clip.w, clip.y / clip.w);
            let back = ((ndc_x + 1.0) * 0.5 * w, (1.0 - ndc_y) * 0.5 * h);
            assert!(
                (back.0 - x).abs() < 0.6 && (back.1 - y).abs() < 0.6,
                "{width}x{height}: пиксель ({x:.1},{y:.1}) вернулся в ({:.1},{:.1})",
                back.0,
                back.1
            );
        }
    }
}

/// Горизонтальный охват кадра не падает ниже охвата оригинала 4:3 ни на одном размере (узкие окна растят вертикальное поле), а на широких вертикальное поле остаётся прежним и охват растёт, но не безгранично сжимает картинку.
#[test]
fn the_view_never_shows_less_than_the_original_four_by_three_frame() {
    let original_horizontal =
        2.0 * ((Camera::VERTICAL_FOV_RADIANS / 2.0).tan() * Camera::ORIGINAL_ASPECT_RATIO).atan();
    for &(width, height) in SUPPORTED_WINDOW_SIZES {
        let aspect = width as f32 / height as f32;
        let vertical = Camera::vertical_fov_for_aspect(aspect);
        let horizontal = 2.0 * ((vertical / 2.0).tan() * aspect).atan();
        assert!(
            horizontal + 1e-4 >= original_horizontal,
            "{width}x{height}: охват {horizontal} меньше оригинального {original_horizontal}"
        );
        assert!(vertical.is_finite() && vertical > 0.0 && vertical < std::f32::consts::PI);
    }
}

// Camera::play_spline — пролёт по ключам `.cameras`

/// Два ключа prison 1.8 (`models/prison.cameras`, `Camera01`, время 0 и 1.5).
fn prison_keys() -> crate::data::level::keyanim::KeyTracks {
    let text = "Cameras Number:1\nCamera01\nAngles Keys:2\nTrans Keys:2\n\
        0[-0.303759 -0.0356422 -0.110953 0.945595]1.5[-0.312272 -0.0642475 -0.191006 0.928373]\n\
        0[8.89793 52.1773 10.0541]1.5[28.544 52.1773 10.0541]\n";
    crate::data::level::cameras::parse(text.as_bytes())
        .unwrap()
        .get("camera01")
        .unwrap()
        .keys
        .clone()
}

#[test]
fn a_spline_starts_from_the_current_pose_and_lands_on_the_last_key() {
    let mut camera = posed_camera(Vec3::new(1.0, 2.0, 3.0), 30.0, -40.0);
    let start_forward = camera.forward();
    let keys = prison_keys();
    camera.play_spline(&keys);
    assert!(camera.is_playing_spline());
    // Первый кадр почти не двигает: часы с −0.1, ключ текущей позы там же.
    assert!(camera.advance_spline(1.0e-4));
    assert!((camera.position() - Vec3::new(1.0, 2.0, 3.0)).length() < 0.1);
    assert!(camera.forward().dot(start_forward) > 0.999);
    // На нуле — первый ключ файла.
    camera.advance_spline(0.1 - 1.0e-4);
    assert!((camera.position() - Vec3::new(8.89793, 52.1773, 10.0541)).length() < 1e-3);
    let r = keys.angles[0].rot;
    let expected = crate::data::level::cameras::forward_of([-r[0], r[1], r[2], r[3]]);
    assert!(camera.forward().dot(Vec3::from_array(expected)) > 0.9999);
    // Конец: последний ключ + 0.05, дальше пролёта нет.
    while camera.advance_spline(0.05) {}
    assert!(!camera.is_playing_spline());
    assert!((camera.position() - Vec3::new(28.544, 52.1773, 10.0541)).length() < 1e-3);
}

#[test]
fn a_manual_move_or_a_new_focus_drops_the_spline() {
    let mut camera = posed_camera(Vec3::ZERO, 0.0, -45.0);
    camera.play_spline(&prison_keys());
    camera.cancel_flight();
    assert!(!camera.is_playing_spline());
    camera.play_spline(&prison_keys());
    camera.fly_to(camera.pose(), 0.2);
    assert!(!camera.is_playing_spline());
}

#[test]
fn the_track_rotation_of_a_pose_points_back_along_its_forward() {
    for (yaw, pitch) in [
        (0.0_f32, -45.0_f32),
        (123.0, -10.0),
        (271.0, -80.0),
        (45.0, 20.0),
    ] {
        let camera = posed_camera(Vec3::ZERO, yaw, pitch);
        let [w, x, y, z] = spline_rotation_of(camera.forward());
        let back = crate::data::level::cameras::forward_of([-w, x, y, z]);
        assert!(
            camera.forward().dot(Vec3::from_array(back)) > 0.9999,
            "yaw {yaw} pitch {pitch}"
        );
    }
}
