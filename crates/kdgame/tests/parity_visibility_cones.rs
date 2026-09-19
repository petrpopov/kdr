//! KDR-147 / волна 6 (TD-H03): конусы зон видимости — БЕЛЫЙ КОНТУР материалом `purewhite`.
//!
//! Контракт — `docs/audit/2026-09-12-top-down-parity.md` §6 TD-H03 +
//! `docs/audit/kdr95-grid-vs-visibility-zones.md`:
//! * слот 22 сущности `sub_443FA0` (`0x443FA0`) строит контур поля зрения — 36 вершин:
//!   дуга радиуса «зрение» через весь FOV вокруг курса тела + замыкающая дуга
//!   «внутреннего» радиуса сзади («замочная скважина» — граница зоны предиката
//!   `sub_5800B0`), материал строки `"purewhite"` (`shaders.sys/shaders.shader`);
//! * вызывается для КАЖДОЙ нарисованной сущности с ненулевым зрением (`sub_401950`
//!   обходит весь вектор мира; гейты внутри слота: нарисована, в кадре, не труп,
//!   оба радиуса не ноль) — «Зоны видимости» НЕ про одно выделенное тело;
//! * кнопка 9 — TOGGLE (`sub_56B670`: `GameForm+40 ^= 2`), `L` — HOLD
//!   (`byte_70DC88[DIK 0x26]`), итог — OR (`sub_56A420`: `(бит2) != 0 || byte_70DCAE`).
//!
//! Проверка ведётся настоящими путями: кнопка — `debug_interface_widget_rect` +
//! `debug_interface_click` (тот же клик, что делает ввод), `L` — `on_event(UiEvent::Key)`,
//! геометрия — публичный снимок контуров сцены (тот же вызов, что кормит рендер).
//! Сетка гексов (KDR-95) проверяется соседним тестом: конусы слои меток не трогают.

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::spawn::Section;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path) -> bool {
    base.join("Data_unpacked").is_dir() || base.join("Data").is_dir()
}

/// Чистый уровень без вступительных актов — тот же приём, что у `parity_cursor_hints`.
fn load(level: &str, seed: u32) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::install(PolRuntime::from_sources(Vec::new()));
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::rng::pin_seed(Some(seed));
    let assets = Rc::new(Assets::new(base));
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    let mut scene =
        GameScene::load_debug(assets, level, &options, &SystemConfig::default()).ok()?;
    scene.debug_set_frame_size(1024, 768);
    Some(scene)
}

fn key_event(code: KeyCode, pressed: bool) -> UiEvent {
    UiEvent::Key {
        code,
        state: if pressed {
            UiElementState::Pressed
        } else {
            UiElementState::Released
        },
        repeat: false,
    }
}

/// Настоящий ввод: зажать/отпустить клавишу через `on_event` — тот же путь, которым
/// оригинал читает `byte_70DC88[DIK]`.
fn hold_key(scene: &mut GameScene, code: KeyCode, pressed: bool) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(key_event(code, pressed), &mut ctx);
}

/// Кнопка 9 «Зоны видимости» — настоящий клик по её экранному прямоугольнику
/// (тот же `screen_click`, что делает ввод; `sub_56B670` срабатывает на Press).
fn click_visibility_button(scene: &mut GameScene) -> bool {
    let (width, height) = (1024, 768);
    let [left, top, right, bottom] = scene
        .debug_interface_widget_rect("visibility", width, height)
        .expect("кнопка visibility есть на GameScreen");
    scene.debug_interface_click((left + right) / 2, (top + bottom) / 2, width, height)
}

/// Тело отряда игрока с ЧЕЛОВЕЧЕСКИМ зрением и заметным радиусом: герой всех
/// геометрических проверок.
fn sighted_hero(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && matches!(placement.sight, Some((radius, angle)) if radius >= 10.0 && angle >= 60.0)
                && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("на уровне стоит человек с нормальным зрением")
}

fn placement_of(scene: &GameScene, number: usize) -> &kdgame::level::scene::PopulationPlacement {
    scene
        .bodies()
        .find(|(candidate, _)| *candidate == number)
        .map(|(_, placement)| placement)
        .expect("тело на месте")
}

/// Сколько тел ПОЛУЧАТ конус: у порта это адресат слота 22 — нарисованные тела с
/// ненулевым зрением и не трупы (`sub_401950` + гейты `sub_443FA0`).
fn expected_cone_bodies(scene: &GameScene) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(_, placement)| placement.sight.is_some() && !placement.is_gone())
        .map(|(number, _)| number)
        .collect()
}

/// Контур выбранного тела из снимка сцены.
fn cone_of<'a>(
    contours: &'a [kdgame::level::visibility_cone::ConeContour],
    body: usize,
) -> &'a kdgame::level::visibility_cone::ConeContour {
    contours
        .iter()
        .find(|cone| cone.body == body)
        .expect("конус тела в снимке")
}

/// Планарное расстояние точки контура от его центра (мир — XY, Z — вверх).
fn planar_distance(cone: &kdgame::level::visibility_cone::ConeContour, point: &[f32; 3]) -> f32 {
    let dx = point[0] - cone.origin[0];
    let dy = point[1] - cone.origin[1];
    (dx * dx + dy * dy).sqrt()
}

/// Максимальный планарный радиус контура (вершина дуги зрения).
fn max_radius(cone: &kdgame::level::visibility_cone::ConeContour) -> f32 {
    cone.points
        .iter()
        .map(|point| planar_distance(cone, point))
        .fold(0.0f32, f32::max)
}

/// Угловой размах дальних вершин (дуга зрения), радианы.
fn front_arc_span(cone: &kdgame::level::visibility_cone::ConeContour) -> f32 {
    let inner = min_radius(cone);
    let outer = max_radius(cone);
    let mid = (inner + outer) * 0.5;
    let angles: Vec<f32> = cone
        .points
        .iter()
        .filter(|point| planar_distance(cone, point) > mid)
        .map(|point| (point[1] - cone.origin[1]).atan2(point[0] - cone.origin[0]))
        .collect();
    assert!(
        angles.len() >= 2,
        "дальних вершин дуги должно быть больше одной"
    );
    let max = angles.iter().cloned().fold(f32::MIN, f32::max);
    let min = angles.iter().cloned().fold(f32::MAX, f32::min);
    max - min
}

/// Минимальный планарный радиус контура (замыкающая дуга «внутреннего» радиуса).
fn min_radius(cone: &kdgame::level::visibility_cone::ConeContour) -> f32 {
    cone.points
        .iter()
        .map(|point| planar_distance(cone, point))
        .fold(f32::MAX, f32::min)
}

/// Приёмка «кнопка toggle → конус появился, повторный клик — исчез»: до клика контуров
/// нет, после первого клика контур выделенного тела построен, после второго — снова нет.
#[test]
fn the_visibility_button_toggles_the_purewhite_contours() {
    let Some(mut scene) = load("h_house", 0x5EED_0001) else {
        eprintln!("корпус недоступен — тест пропущен");
        return;
    };
    let hero = sighted_hero(&scene);
    scene.debug_select(hero);

    // Старт: бит сброшен, L не зажата — рисовать нечего.
    assert!(scene.visibility_cone_contours().is_empty());

    // Первый клик — TOGGLE вниз (`sub_56B670`: XOR 2), конус появился.
    assert!(
        click_visibility_button(&mut scene),
        "клик по кнопке zones видимости попадает в интерфейс"
    );
    let contours = scene.visibility_cone_contours();
    assert!(
        !contours.is_empty(),
        "после включения кнопки контуры построены"
    );
    let cone = cone_of(&contours, hero);
    let placement = placement_of(&scene, hero);
    let (sight_radius, _sight_angle) = placement.sight.expect("зрение героя");
    let expected_radius = sight_radius + placement.sight_bonus;
    assert!(
        (max_radius(cone) - expected_radius).abs() < 1e-3,
        "радиус дуги = sight_radius + бонус канала ({expected_radius}), а не {:?}",
        max_radius(cone)
    );

    // Повторный клик — бит вверх, контуры исчезли.
    assert!(click_visibility_button(&mut scene));
    assert!(scene.visibility_cone_contours().is_empty());
}

/// Приёмка «геометрия = 443FA0»: 36 вершин, замкнут, дуга зрения на радиусе данных,
/// замыкающая дуга на внутреннем радиусе человека, угловой размах = sight_angle.
#[test]
fn the_contour_geometry_carries_both_radii_and_the_full_fov() {
    let Some(mut scene) = load("h_house", 0x5EED_0002) else {
        eprintln!("корпус недоступен — тест пропущен");
        return;
    };
    let hero = sighted_hero(&scene);
    scene.debug_select(hero);
    hold_key(&mut scene, KeyCode::KeyL, true);
    let contours = scene.visibility_cone_contours();
    let cone = cone_of(&contours, hero);

    let placement = placement_of(&scene, hero);
    let (sight_radius, sight_angle) = placement.sight.expect("зрение героя");
    let expected_radius = sight_radius + placement.sight_bonus;

    // 36 вершин — ровно цикл `sub_443FA0` (17 + 1 + 17 + 1), и контур замкнут.
    assert_eq!(cone.points.len(), 36, "ровно 36 вершин слота 22");
    let first = cone.points[0];
    let last = cone.points[35];
    assert!(
        (first[0] - last[0]).abs() < 1e-4 && (first[1] - last[1]).abs() < 1e-4,
        "контур замкнут: последняя вершина совпадает с первой"
    );

    // Центр — в теле (живая позиция), подъём над полом — тот же ZLIFT, что у гексов.
    assert!(
        (cone.origin[0] - placement.position[0]).abs() < 1e-3
            && (cone.origin[1] - placement.position[1]).abs() < 1e-3,
        "центр контура в теле"
    );

    // ОБЕ дистанции: дуга зрения на радиусе данных, замыкающая — на внутреннем
    // радиусе человека (`PERSON_INNER_RADIUS` = 3.0).
    assert!(
        (max_radius(cone) - expected_radius).abs() < 1e-3,
        "внешний радиус = действующее зрение ({expected_radius})"
    );
    assert!(
        (min_radius(cone) - kdgame::logic::vision::PERSON_INNER_RADIUS).abs() < 1e-3,
        "внутренний радиус = константа человека 3.0, а не {:?}",
        min_radius(cone)
    );

    // Угол — ПОЛНЫЙ sight_angle в градусах, а не половина.
    let span = front_arc_span(cone);
    let expected_span = sight_angle.to_radians();
    assert!(
        (span - expected_span).abs() < 1e-2,
        "угловой размах дуги = полный FOV ({expected_span} рад), а не {span}"
    );

    hold_key(&mut scene, KeyCode::KeyL, false);
}

/// Приёмка «удержание L при отжатой кнопке — тоже показывает (OR)»: зажали — появилось,
/// отпустили — исчезло; вместе с кнопкой — OR, и после отпускания L остаётся кнопка.
#[test]
fn holding_l_shows_the_cones_orred_with_the_sticky_button() {
    let Some(mut scene) = load("h_house", 0x5EED_0003) else {
        eprintln!("корпус недоступен — тест пропущен");
        return;
    };
    scene.debug_select(sighted_hero(&scene));

    // HOLD: L зажата при отжатой кнопке — контуры есть; отпустили — нет.
    hold_key(&mut scene, KeyCode::KeyL, true);
    assert!(
        !scene.visibility_cone_contours().is_empty(),
        "удержание L само по себе показывает конусы"
    );
    hold_key(&mut scene, KeyCode::KeyL, false);
    assert!(scene.visibility_cone_contours().is_empty());

    // OR: кнопка включена, L зажата и отпускается — конусы остаются (липкая половина).
    assert!(click_visibility_button(&mut scene));
    hold_key(&mut scene, KeyCode::KeyL, true);
    assert!(!scene.visibility_cone_contours().is_empty());
    hold_key(&mut scene, KeyCode::KeyL, false);
    assert!(
        !scene.visibility_cone_contours().is_empty(),
        "после отпускания L конусы держит включённая кнопка"
    );

    // И финальный повторный клик всё-таки гасит.
    assert!(click_visibility_button(&mut scene));
    assert!(scene.visibility_cone_contours().is_empty());
}

/// Адресат слота 22 — ВСЕ нарисованные тела со зрением, не только выделенный боец
/// (`sub_401950` обходит весь вектор мира; упрощение «один конус выделенного» —
/// расхождение). Торговцы (без sight) и трупы контуров не получают.
#[test]
fn every_sighted_body_gets_a_cone_not_only_the_selected_one() {
    let Some(mut scene) = load("h_house", 0x5EED_0004) else {
        eprintln!("корпус недоступен — тест пропущен");
        return;
    };
    let hero = sighted_hero(&scene);
    let other = expected_cone_bodies(&scene)
        .into_iter()
        .find(|number| *number != hero)
        .expect("на уровне есть второе тело со зрением");
    scene.debug_select(hero);

    hold_key(&mut scene, KeyCode::KeyL, true);
    let contours = scene.visibility_cone_contours();
    let expected = expected_cone_bodies(&scene);
    assert_eq!(
        contours.len(),
        expected.len(),
        "конус у каждого тела со зрением, а не один у выделенного"
    );
    // И у невыделенного тела конус своей геометрии.
    let other_cone = cone_of(&contours, other);
    let other_placement = placement_of(&scene, other);
    assert!(
        (other_cone.origin[0] - other_placement.position[0]).abs() < 1e-3
            && (other_cone.origin[1] - other_placement.position[1]).abs() < 1e-3,
        "конус невыделенного тела стоит в нём самом"
    );
    hold_key(&mut scene, KeyCode::KeyL, false);
}

/// Бонус импланта зрения (`vision_amplifier`, канал Sight писателя `sub_516CD0`)
/// немедленно расширяет контур: конус читает ДЕЙСТВУЮЩИЙ радиус `A[14] + A.float[26]`.
#[test]
fn the_sight_implant_bonus_widens_the_cone() {
    let Some(mut scene) = load("h_house", 0x5EED_0005) else {
        eprintln!("корпус недоступен — тест пропущен");
        return;
    };
    let hero = sighted_hero(&scene);
    scene.debug_select(hero);

    hold_key(&mut scene, KeyCode::KeyL, true);
    let before = max_radius(cone_of(&scene.visibility_cone_contours(), hero));

    // Установка импланта настоящим путём: выдача набора, клик из рюкзака, клик в слот
    // имплантов (`parity_implants::install_implant`).
    assert!(scene.debug_give_set("vision_amplifier"));
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::Inventory);
    let layout = scene.debug_inventory_layout().expect("раскладка инвентаря");
    let backpack = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_BACKPACK")
        .expect("S_BACKPACK в раскладке");
    let slot = layout.groups[backpack]
        .items
        .iter()
        .find(|item| item.icon.contains("vision_amplifier"))
        .expect("имплант зрения выдан в рюкзак")
        .rect;
    scene.debug_click_inventory_slot((slot[0] + slot[2]) / 2, (slot[1] + slot[3]) / 2);
    let layout = scene.debug_inventory_layout().expect("раскладка инвентаря");
    let implants = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_IMPLANT")
        .expect("S_IMPLANT в раскладке");
    let [left, top, right, bottom] = layout.groups[implants].def.region();
    scene.debug_click_inventory_slot((left + right) / 2, (top + bottom) / 2);

    // Шипнутый `vision_amplifier` несёт basic_effect 11 (equipment.txt).
    let placement = placement_of(&scene, hero);
    assert!(
        (placement.sight_bonus - 11.0).abs() < 1e-4,
        "имплант встал в канал зрения (+11), а не {}",
        placement.sight_bonus
    );

    let after = max_radius(cone_of(&scene.visibility_cone_contours(), hero));
    assert!(
        (after - before - 11.0).abs() < 1e-3,
        "конус вырос ровно на бонус импланта ({before} -> {after})"
    );
    hold_key(&mut scene, KeyCode::KeyL, false);
}

/// KDR-95 не сломана: конусы и слои тактических меток («сетка гексов») — разные
/// подсистемы. Включение конусов не меняет ни один слой меток, joint по-прежнему горит
/// с загрузки, и порт-онли шов «видна ли сетка» остаётся «всегда да».
#[test]
fn the_hex_grid_layers_do_not_care_about_the_cones() {
    let Some(mut scene) = load("h_house", 0x5EED_0006) else {
        eprintln!("корпус недоступен — тест пропущен");
        return;
    };
    scene.debug_select(sighted_hero(&scene));

    let joint_before = scene.grid_overlay_layers().joint;
    assert!(
        !joint_before.is_empty(),
        "joint_grid горит с загрузки карты (KDR-95)"
    );

    assert!(click_visibility_button(&mut scene));
    assert!(!scene.visibility_cone_contours().is_empty());

    let joint_after = scene.grid_overlay_layers().joint;
    assert_eq!(
        joint_before, joint_after,
        "кнопка зон видимости слои меток не трогает"
    );
    assert!(
        scene.debug_grid_overlay_visible(),
        "у сетки гексов выключателя нет — она видна всегда"
    );
    assert!(click_visibility_button(&mut scene));
}
