//! **Проекция декалей на геометрию уровня** (`sub_424360`): след взрыва ложится на склоны и ступени, а не плоским квадом на высоте земли.
//!
//! Кадры пишутся в PNG, если задан `KDR_CAPTURE_DIR`. Карту задаёт `KDR_MAP` (по умолчанию `freezone`).

use crate::common::game_dir;
use crate::common::gpu::test_device;
use crate::level_effect_sprites::{render_pixels, save};
use std::rc::Rc;
use std::time::Instant;

use kdgame::data::Assets;
use kdgame::level::particles::{ParticleSprite, SpriteOrientation};
use kdgame::level::scene::GameScene;

const SYSTEM: &str = "flash_wave";
/// Радиус декали `SYSTEM` (колонка `Radius`).
const RADIUS: f32 = 3.5;

fn scene() -> Option<GameScene> {
    // Умолчания реестра (`game.marks_on_walls = 1`, `game.dynamic_lights = 1`), а не файл игрока: тест меряет проекцию, а не настройки владельца.
    kdgame::core::config::init_registry(kdgame::core::config::SystemConfig::default());
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "freezone".into());
    GameScene::load(assets, &map).ok()
}

/// Спрайты-треугольники декали, сыгранной в `at`, и сколько секунд ушло (на проекцию и сбор спрайтов).
fn play_and_collect(scene: &mut GameScene, at: [f32; 3]) -> (Vec<ParticleSprite>, f32) {
    // Гасим всё живое прошлых проб: часы далеко вперёд.
    let now = scene.clock_seconds() + 1000.0;
    scene.set_clock_seconds(now);
    scene.debug_tick_effects(now);
    let started = Instant::now();
    scene.debug_play_effect(SYSTEM, at);
    let all = scene.debug_effect_sprites(now);
    if std::env::var_os("KDR_DECAL_DEBUG").is_some() {
        for (material, group) in &all {
            eprintln!(
                "  {material}: {} sprites, first {:?}",
                group.len(),
                group.first().map(|s| s.orientation)
            );
        }
        eprintln!("  live {:?}", scene.debug_effect_systems());
    }
    let sprites: Vec<ParticleSprite> = all
        .into_iter()
        .flat_map(|(_, group)| group)
        .filter(|sprite| matches!(sprite.orientation, SpriteOrientation::Triangle { .. }))
        .collect();
    (sprites, started.elapsed().as_secs_f32())
}

fn vertices(sprite: &ParticleSprite) -> [[f32; 3]; 3] {
    let SpriteOrientation::Triangle { p1, p2, .. } = sprite.orientation else {
        unreachable!("фильтр оставляет только треугольники")
    };
    [sprite.position, p1, p2]
}

/// Разброс высот вершин всей декали: по плоскому полу ≈ 0, на склоне и ступенях заметен.
fn height_spread(sprites: &[ParticleSprite]) -> f32 {
    let heights: Vec<f32> = sprites
        .iter()
        .flat_map(|sprite| vertices(sprite))
        .map(|vertex| vertex[2])
        .collect();
    let low = heights.iter().copied().fold(f32::INFINITY, f32::min);
    let high = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    high - low
}

/// Каждая вершина проекции лежит внутри куба `[c − 1.1R, c + 1.1R]` вокруг точки (R = 3.5 у `flash_wave`), а на реальной карте декаль почти везде получает хотя бы один треугольник.
#[test]
fn explosion_decals_are_projected_onto_the_real_level_geometry() {
    let (_device, _queue) = test_device();
    let Some(mut scene) = scene() else {
        eprintln!("skip: no scene");
        return;
    };
    let Some(grid) = scene.debug_grid() else {
        eprintln!("skip: no grid");
        return;
    };
    let centers: Vec<[f32; 3]> = grid
        .hexes
        .iter()
        .step_by(37)
        .take(120)
        .map(|hex| hex.center)
        .collect();
    let mut with_triangles = 0usize;
    for center in &centers {
        let at = [center[0], center[1], center[2]];
        let (sprites, _) = play_and_collect(&mut scene, at);
        if sprites.is_empty() {
            continue;
        }
        with_triangles += 1;
        for sprite in &sprites {
            for vertex in vertices(sprite) {
                for axis in 0..3 {
                    assert!(
                        (vertex[axis] - at[axis]).abs() <= RADIUS * 1.1 + 0.2,
                        "вершина вне куба отсечения: {vertex:?} при центре {at:?}"
                    );
                }
            }
        }
    }
    eprintln!("decals with triangles: {with_triangles}/{}", centers.len());
    assert!(
        with_triangles * 2 > centers.len(),
        "декали почти нигде не легли на геометрию: {with_triangles}/{}",
        centers.len()
    );
}

/// Ищем по сетке место с рельефом (склон/ступени), ставим там след и снимаем кадр: след не плоский, а проходит по поверхности.
#[test]
fn a_decal_over_relief_is_not_flat_and_gets_captured() {
    let (device, queue) = test_device();
    let Some(mut scene) = scene() else {
        eprintln!("skip: no scene");
        return;
    };
    render_pixels(&mut scene, &device, &queue);
    // Камера следует за выбранным телом: ищем рельеф рядом с ним, чтобы след попал в кадр.
    let Some(body) = scene.selected().or_else(|| scene.body_numbers().next()) else {
        eprintln!("skip: no body");
        return;
    };
    let anchor = scene.body(body).position;
    let Some(grid) = scene.debug_grid() else {
        eprintln!("skip: no grid");
        return;
    };
    let hexes: Vec<(usize, [f32; 3])> = grid
        .hexes
        .iter()
        .enumerate()
        .filter(|(_, hex)| {
            let dx = hex.center[0] - anchor[0];
            let dy = hex.center[1] - anchor[1];
            dx * dx + dy * dy < 36.0
        })
        .map(|(index, hex)| (index, hex.center))
        .collect();
    let mut best: Option<(f32, usize, [f32; 3], usize)> = None;
    let mut slowest = 0.0f32;
    for (index, center) in hexes {
        let (sprites, seconds) = play_and_collect(&mut scene, center);
        slowest = slowest.max(seconds);
        if sprites.is_empty() {
            continue;
        }
        let spread = height_spread(&sprites);
        // Сплошную стену (разброс = весь куб) пропускаем: ищем склон или ступени.
        if spread > RADIUS * 2.2 * 0.85 {
            continue;
        }
        if best.is_none_or(|(spread_best, ..)| spread > spread_best) {
            best = Some((spread, index, center, sprites.len()));
        }
    }
    eprintln!("slowest projection+collect: {:.2} ms", slowest * 1000.0);
    let Some((spread, hex, center, count)) = best else {
        eprintln!("skip: no decal triangles anywhere");
        return;
    };
    eprintln!("most relief: hex {hex} at {center:?}, spread {spread:.2} m over {count} triangles");
    assert!(
        spread > 0.1,
        "на всей карте нет рельефа под следом (разброс {spread:.3} м) — карта плоская или проекция плоская"
    );
    assert!(
        slowest < 0.05,
        "проекция одной декали дольше 50 мс: {slowest:.3} с"
    );
    // Кадр у этого места: до и после следа.
    assert!(scene.debug_camera_to(hex));
    let now = scene.clock_seconds() + 2000.0;
    scene.set_clock_seconds(now);
    scene.debug_tick_effects(now);
    let before = render_pixels(&mut scene, &device, &queue);
    save("decal_before.png", &before);
    scene.debug_play_effect(SYSTEM, center);
    if std::env::var_os("KDR_DECAL_DEBUG").is_some() {
        for (material, group) in scene.debug_effect_sprites(now) {
            eprintln!(
                "  {material}: {} sprites; first {:?}",
                group.len(),
                group.first()
            );
        }
    }
    // `flash_wave` — световое пятно `splash` на 0.5 с: смотрим в начале жизни, пока оно яркое.
    scene.set_clock_seconds(now + 0.1);
    scene.debug_tick_effects(now + 0.1);
    let after = render_pixels(&mut scene, &device, &queue);
    save("decal_after.png", &after);
    // Для сравнения: тот же след плоским квадом (до правки).
    scene.set_clock_seconds(now + 5000.0);
    scene.debug_tick_effects(now + 5000.0);
    scene.debug_disable_decal_projection();
    scene.debug_play_effect(SYSTEM, center);
    scene.set_clock_seconds(now + 5000.1);
    scene.debug_tick_effects(now + 5000.1);
    let flat = render_pixels(&mut scene, &device, &queue);
    save("decal_flat.png", &flat);
    let changed = before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 200,
        "след не виден на кадре: изменилось {changed} пикселей"
    );
}

/// Стоимость: сто декалей подряд на реальной карте укладываются в разумное время (проекция один раз при создании, не каждый кадр).
#[test]
fn projecting_a_hundred_decals_is_cheap() {
    let (_device, _queue) = test_device();
    let Some(mut scene) = scene() else {
        eprintln!("skip: no scene");
        return;
    };
    let Some(grid) = scene.debug_grid() else {
        return;
    };
    let centers: Vec<[f32; 3]> = grid
        .hexes
        .iter()
        .step_by(11)
        .take(100)
        .map(|hex| hex.center)
        .collect();
    let started = Instant::now();
    let mut triangles = 0usize;
    for center in &centers {
        triangles += play_and_collect(&mut scene, *center).0.len();
    }
    let seconds = started.elapsed().as_secs_f32();
    eprintln!(
        "{} decals, {triangles} triangles, {:.1} ms total, {:.2} ms per decal",
        centers.len(),
        seconds * 1000.0,
        seconds * 1000.0 / centers.len() as f32
    );
    assert!(seconds < 5.0, "сто декалей дольше 5 с: {seconds:.2}");
}
