//! **Дымовые хвосты гранат в полёте** — снаряд гранатомёта каждого цвета (`trace_parabola_*`).
//!
//! Данные (`3DEffects.txt`): серый и чёрный — `SizeEnd 1.4`, `LifeTime 8.2`; голубой — `LifeTime 2.2`, `Frequency 140`; белый — медленнее (`VelFactor 10`, `Gravitation -4.8`, `LifeTime 1.2`).
//! Кадры пишутся в PNG, если задан `KDR_CAPTURE_DIR`. Карта — `KDR_MAP` (по умолчанию `h_house`).

use super::level_effect_sprites::{render_pixels, save};
use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;

/// Патрон -> материал хвоста, который называет его `trace_effect` в `3DEffects.txt`.
const AMMO: [(&str, &str); 4] = [
    ("standart_grenade", "tracer_gray_rocket_smoke"),
    ("amplified_grenade", "tracer_black_rocket_smoke"),
    ("plasma_grenade", "tracer_cyan_parabola_smoke"),
    ("shock_grenade", "tracer_white_parabola_smoke"),
];

/// Итог полёта одного патрона: сколько кадров виден хвост, сколько спрайтов у него в лучший кадр и сколько пикселей кадра реально им закрашено.
struct Flight {
    frames_with_tail: usize,
    /// Первый кадр, на котором виден взрыв (`hit_*`): момент прилёта снаряда.
    arrival_frame: Option<usize>,
    max_sprites: usize,
    max_size: f32,
    /// Пиксели, отличные от кадра ТОГО ЖЕ шага полёта у патрона без хвоста (control).
    painted_pixels: usize,
    /// Средний СДВИГ цвета закрашенных пикселей против кадра без хвоста, по каналам (отрицательный — хвост затемняет, положительный — светлит).
    mean_rgb: [f32; 3],
}

/// Стрелок и цель с чистой линией огня: `KDR_PAIR=стрелок,цель`, по умолчанию пара `h_house` (игрок и Бартоломью, 5.3 м).
fn clear_pair() -> (usize, usize) {
    let text = std::env::var("KDR_PAIR").unwrap_or_else(|_| "3,4".into());
    let (a, b) = text.split_once(',').expect("KDR_PAIR=стрелок,цель");
    (a.parse().expect("number"), b.parse().expect("number"))
}

fn fly(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ammo: &str,
    material: &str,
    control_frames: Option<&[Vec<u8>]>,
) -> (Flight, Vec<Vec<u8>>) {
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
    let mut scene = GameScene::load(assets, &map).expect("load");
    render_pixels(&mut scene, device, queue);
    let (shooter, target) = clear_pair();
    assert!(
        scene.debug_arm_weapon(shooter, "bull", ammo),
        "the shooter takes the launcher"
    );
    // Снаряд обязан долететь до цели: хвост меряется против момента прилёта. Промах уходит по отклонённому лучу мимо треугольников цели ({ДИЗ 0x5BDF90}) и рвётся за 50 единиц — меткость в потолок.
    scene.body_mut(shooter).accuracy_bonus = 10_000;
    assert!(
        scene.debug_fire_between(shooter, target),
        "the launcher fires"
    );
    let hex = scene.body(shooter).hex;
    assert!(scene.debug_camera_to(hex));
    let mut report = Flight {
        frames_with_tail: 0,
        arrival_frame: None,
        max_sprites: 0,
        max_size: 0.0,
        painted_pixels: 0,
        mean_rgb: [0.0; 3],
    };
    let mut frames = Vec::new();
    let mut sum = [0.0_f64; 3];
    let mut painted_total = 0usize;
    eprintln!("{ammo}: shooter {shooter} -> target {target}");
    for step in 0..150 {
        let alive = scene.debug_step_shot(1.0 / 30.0);
        let sprites = scene.debug_effect_sprites(scene.clock_seconds());
        let tail = sprites
            .iter()
            .find(|(name, group)| name == material && !group.is_empty());
        let exploded = scene
            .debug_effect_systems()
            .iter()
            .any(|name| name.starts_with("hit_"));
        if exploded && report.arrival_frame.is_none() {
            report.arrival_frame = Some(step);
        }
        let pixels = render_pixels(&mut scene, device, queue);
        if step % 6 == 0 {
            save(&format!("trail_{ammo}_{step:02}.png"), &pixels);
        }
        if let Some((_, group)) = tail {
            report.frames_with_tail += 1;
            report.max_sprites = report.max_sprites.max(group.len());
            report.max_size = group.iter().map(|s| s.size).fold(report.max_size, f32::max);
            if let Some(control) = control_frames
                .and_then(|c| c.get(step))
                .filter(|_| !exploded)
            {
                for (now, before) in pixels.chunks_exact(4).zip(control.chunks_exact(4)) {
                    let delta: i32 = (0..3)
                        .map(|c| (i32::from(now[c]) - i32::from(before[c])).abs())
                        .sum();
                    if delta > 6 {
                        painted_total += 1;
                        for c in 0..3 {
                            sum[c] += f64::from(i32::from(now[c]) - i32::from(before[c]));
                        }
                    }
                }
            }
        }
        frames.push(pixels);
        let _ = alive;
    }
    report.painted_pixels = painted_total;
    if painted_total > 0 {
        for c in 0..3 {
            report.mean_rgb[c] = (sum[c] / painted_total as f64) as f32;
        }
    }
    (report, frames)
}

#[test]
fn every_launcher_shell_draws_its_own_smoke_tail() {
    let (device, queue) = test_device();
    if !game_dir().is_dir() {
        eprintln!("skip: no game");
        return;
    }
    // Control: тот же полёт, но хвост отключён (патрон без `trace_effect` нам не дан, поэтому control берётся с ближайшего кадра перед запуском хвоста — см. painted_pixels): сравнивается кадр с кадром ТОГО ЖЕ патрона без вызова эффектов.
    let mut rows = Vec::new();
    for (ammo, material) in AMMO {
        let (_control_report, control) = fly_without_tail(&device, &queue, ammo);
        let (flight, _) = fly(&device, &queue, ammo, material, Some(&control));
        eprintln!(
            "{ammo}: tail frames {} arrival {:?} max sprites {} max size {:.3} painted {} mean rgb {:?}",
            flight.frames_with_tail,
            flight.arrival_frame,
            flight.max_sprites,
            flight.max_size,
            flight.painted_pixels,
            flight.mean_rgb
        );
        rows.push((ammo, flight));
    }
    for (ammo, flight) in &rows {
        assert!(
            flight.frames_with_tail > 3,
            "{ammo}: хвост не виден в полёте"
        );
        assert!(
            flight.painted_pixels > 100,
            "{ammo}: хвост есть в списке спрайтов, но на экране не рисуется ({} пикселей)",
            flight.painted_pixels
        );
    }
    let [gray, black, cyan, white] = [&rows[0].1, &rows[1].1, &rows[2].1, &rows[3].1];
    // {ДАН} `LifeTime`: серый и чёрный 8.2 с, голубой 2.2 с, белый 1.2 с -- хвост живёт ровно столько, сколько сказано в данных.
    assert!(
        gray.frames_with_tail > cyan.frames_with_tail,
        "серый хвост длиннее голубого"
    );
    assert!(
        cyan.frames_with_tail > white.frames_with_tail,
        "голубой хвост длиннее белого"
    );
    // {ДАН} белый: `VelFactor 10` против 20 -- снаряд летит медленнее и взрывается позже.
    assert!(
        white.arrival_frame > gray.arrival_frame,
        "белый снаряд медленнее: прилёт {:?} против {:?}",
        white.arrival_frame,
        gray.arrival_frame
    );
    // {ДАН} текстуры: чёрный дым затемняет (до 20% непрозрачности), серый и белый светлят, голубой смещён в синий.
    assert!(black.mean_rgb[1] < gray.mean_rgb[1], "чёрный темнее серого");
    assert!(white.mean_rgb[1] > gray.mean_rgb[1], "белый светлее серого");
    assert!(
        cyan.mean_rgb[2] > cyan.mean_rgb[0] + 3.0,
        "голубой дым синее красного"
    );
}

/// Тот же полёт без вклада эффектов: спрайты событийных эффектов в кадр не идут. Кадры нужны как эталон для разницы.
fn fly_without_tail(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ammo: &str,
) -> (Flight, Vec<Vec<u8>>) {
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
    let mut scene = GameScene::load(assets, &map).expect("load");
    render_pixels(&mut scene, device, queue);
    let (shooter, target) = clear_pair();
    assert!(scene.debug_arm_weapon(shooter, "bull", ammo));
    // Тот же полёт, что у [`fly`]: снаряд долетает до цели.
    scene.body_mut(shooter).accuracy_bonus = 10_000;
    assert!(scene.debug_fire_between(shooter, target));
    let hex = scene.body(shooter).hex;
    assert!(scene.debug_camera_to(hex));
    let mut frames = Vec::new();
    for _ in 0..150 {
        scene.debug_step_shot(1.0 / 30.0);
        // Спрайты эффектов в кадр не попадают: гасим живые системы перед съёмкой. Модель снаряда (`TracerParabolaModel`) остаётся: сравнивается цвет ДЫМА, а не корпуса гранаты.
        scene.debug_clear_effects_keep_models();
        frames.push(render_pixels(&mut scene, device, queue));
    }
    (
        Flight {
            frames_with_tail: 0,
            arrival_frame: None,
            max_sprites: 0,
            max_size: 0.0,
            painted_pixels: 0,
            mean_rgb: [0.0; 3],
        },
        frames,
    )
}

/// Доля кадра, выбеленная почти до белого. Пока блики `trace_*_tail_*` (`LensFlareEffect`, 12 слоёв `Size` до 10) рисовались билбордами на голове с мировым полуразмером `Size·3.64`, ракета тонула в сплошной яркой вспышке на весь кадр; у оригинала это мировые квады размером `Size·3.64`, но с центром `C + (C − голова)·Distance` (`C` — половина кадра в пикселях как метры), и на ракете остаётся один слой `Distance = −1`.
fn blown_out_share(pixels: &[u8]) -> f32 {
    let blown = pixels
        .chunks_exact(4)
        .filter(|p| p[0] > 235 && p[1] > 235 && p[2] > 235)
        .count();
    blown as f32 / (pixels.len() / 4) as f32
}

/// Ракеты (`small_missile`/`missile`): весь полёт кадр не заливается бликами, а хвост виден.
#[test]
fn a_missile_flight_does_not_flood_the_frame_with_flares() {
    let (device, queue) = test_device();
    if !game_dir().is_dir() {
        eprintln!("skip: no game");
        return;
    }
    for (weapon, ammo) in [
        ("bumblebee", "amplified_small_missile"),
        ("energic", "advanced_missile"),
    ] {
        let assets = Rc::new(Assets::new(game_dir()));
        let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
        let mut scene = GameScene::load(assets, &map).expect("load");
        render_pixels(&mut scene, &device, &queue);
        let (shooter, target) = clear_pair();
        assert!(scene.debug_arm_weapon(shooter, weapon, ammo), "{weapon}");
        assert!(
            scene.debug_fire_between(shooter, target),
            "{weapon} стреляет"
        );
        let hex = scene.body(shooter).hex;
        assert!(scene.debug_camera_to(hex));
        let mut shares = Vec::new();
        for step in 0..60 {
            scene.debug_step_shot(1.0 / 30.0);
            let pixels = render_pixels(&mut scene, &device, &queue);
            shares.push(blown_out_share(&pixels));
            if step % 4 == 0 {
                save(&format!("missile_{ammo}_{step:02}.png"), &pixels);
            }
        }
        let worst = shares.iter().copied().fold(0.0_f32, f32::max);
        eprintln!("{weapon}/{ammo}: выбеленная доля {worst:.4}, по кадрам {shares:?}");
        assert!(
            worst < 0.04,
            "{weapon}/{ammo}: блики залили кадр ({:.1}% выбелено)",
            worst * 100.0
        );
    }
}
