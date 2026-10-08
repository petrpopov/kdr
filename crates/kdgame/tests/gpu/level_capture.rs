//! Offscreen real-data render capture.
//!
//! Renders shipped levels through the exact `GameScene` -> `PreparedLevel` -> `GpuLevel` path used
//! by the window, into an offscreen target, and reports coverage/color statistics. Set
//! `KDR_CAPTURE_DIR` to also write PNGs there for eyeballing; nothing proprietary is committed.
//!
//! Skips silently when the corpus is not mounted or no wgpu adapter exists.

use crate::common::gpu::test_device;
use crate::common::{game_dir, maps_dir};
use kdgame::data::Assets;
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{
    frame_submission_stats, FloorVisibility, GpuLevel, GpuStats, PreparedLevel,
};
use kdgame::level::scene::GameScene;
use kdgame::level::shader::BlendMode;
use skin_ui::scene::GpuFrame;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// The renderer's clear color, as it lands in this capture's 8-bit sRGB target.
const CLEAR: [u8; 3] = [46, 59, 77];

/// `KDR_CAPTURE_FLOORS=ground` selects the "roof off" ground-floor-only view; anything else
/// (including unset) captures every floor, matching the level scene's own default.
fn capture_floor_visibility() -> FloorVisibility {
    match std::env::var("KDR_CAPTURE_FLOORS").as_deref() {
        Ok("ground") => FloorVisibility::GroundOnly,
        _ => FloorVisibility::All,
    }
}

fn blend_label(blend: BlendMode) -> String {
    match blend {
        BlendMode::Opaque | BlendMode::ModulateOpaqueFallback { .. } => "opaque".to_owned(),
        BlendMode::Blend {
            source,
            destination,
        } => format!("blend({source:?},{destination:?})"),
    }
}

/// A draw belongs in the back-to-front transparent bucket when ANY of its stages is a real alpha
/// blend (a multi-stage draw's later stage can blend even when its first stage is opaque, e.g. the
/// dominant folded-adjacent base+lightmap pattern), or it carries `surfaceparam trans`; everything
/// else (including the modulate-family opaque fallback) renders in the material-grouped opaque
/// bucket.
fn is_transparent_draw(draw: &kdgame::level::gpu::PreparedDraw) -> bool {
    draw.state.trans
        || draw
            .stages
            .iter()
            .any(|stage| matches!(stage.blend, BlendMode::Blend { .. }))
}

/// Mirrors `gpu.rs`'s private per-stage `PipelineKey` (minus the level-wide `lightmapped`/`shader`
/// axes, constant within one capture): the draw's stage-count and, per stage, the `(blend,
/// depth_write, depth_equal)` permutation, plus the shared material-level `cull` (design doc §1 --
/// `MaterialState` is not duplicated per stage).
fn pipeline_permutation_label(draw: &kdgame::level::gpu::PreparedDraw) -> String {
    let stages = draw
        .stages
        .iter()
        .map(|stage| {
            format!(
                "blend={} depth_write={} depth_equal={}",
                blend_label(stage.blend),
                stage.depth_write,
                stage.depth_equal
            )
        })
        .collect::<Vec<_>>()
        .join(" -> ");
    format!("cull={:?} stages=[{stages}]", draw.state.cull)
}

/// Render one level and return the RGBA pixels (row-major, top-left origin) plus the resulting
/// [`GpuStats`], which reports the live pipeline-permutation count.
fn render_level(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
    clock_seconds: f32,
    gamma: f32,
) -> (Vec<u8>, GpuStats) {
    render_level_frames(
        device,
        queue,
        prepared,
        camera,
        floors,
        &[clock_seconds],
        gamma,
    )
}

/// Серия кадров через ОДИН [`GpuLevel`] с чтением последнего: часть состояния живёт между кадрами —
/// halo-спрайты нарастают за полсекунды, один кадр при любых часах даст их нулевой яркости (первый
/// кадр — первое наблюдение, оно и стартует нарастание).
fn render_level_frames(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
    clocks: &[f32],
    gamma: f32,
) -> (Vec<u8>, GpuStats) {
    render_level_frames_with(device, queue, prepared, camera, floors, clocks, gamma, None)
}

/// [`render_level_frames`] с геометрией, на которую ложатся тени ({ДИЗ vt[17]}); `None` — плоский четырёхугольник.
#[allow(clippy::too_many_arguments)]
fn render_level_frames_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
    clocks: &[f32],
    gamma: f32,
    shadow_geometry: Option<Arc<kdgame::logic::world_trace::WorldTrace>>,
) -> (Vec<u8>, GpuStats) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("capture-color"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());

    let mut encoder = device.create_command_encoder(&Default::default());
    let mut gpu = {
        let frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        let mut gpu = GpuLevel::create(&frame, prepared).expect("create GPU level");
        gpu.set_shadow_geometry(shadow_geometry);
        gpu
    };
    {
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        gpu.render(&mut frame, prepared, camera, floors, clocks[0], gamma)
            .expect("render");
    }
    // Every frame after the first gets its own encoder, submitted in order, so the level's
    // cross-frame state advances exactly as it would in a live session.
    for clock in &clocks[1..] {
        queue.submit([encoder.finish()]);
        encoder = device.create_command_encoder(&Default::default());
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        gpu.render(&mut frame, prepared, camera, floors, *clock, gamma)
            .expect("render");
    }

    // Readback needs a 256-byte-aligned row stride.
    let padded = (WIDTH * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("capture-readback"),
        size: u64::from(padded) * u64::from(HEIGHT),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(HEIGHT),
            },
        },
        wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);

    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in 0..HEIGHT {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (WIDTH * 4) as usize]);
    }
    drop(mapped);
    buffer.unmap();
    (pixels, gpu.stats())
}

fn write_png(path: &PathBuf, pixels: &[u8]) {
    let file = fs::File::create(path).expect("create capture png");
    let mut encoder = png::Encoder::new(file, WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("png header")
        .write_image_data(pixels)
        .expect("png data");
}

#[test]
fn shipped_levels_render_textured_geometry_offscreen() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let (device, queue) = test_device();
    // KDR_CAPTURE_POSE="x,y,z,yaw_deg,pitch_deg" aims the camera at a specific spot, which is how
    // texture-orientation questions get answered (a sign has to be legible on screen).
    let pose = std::env::var("KDR_CAPTURE_POSE").ok().and_then(|spec| {
        let parts: Vec<f32> = spec
            .split(',')
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        (parts.len() == 5).then(|| CameraPose {
            position: glam::Vec3::new(parts[0], parts[1], parts[2]),
            yaw_radians: parts[3].to_radians(),
            pitch_radians: parts[4].to_radians(),
        })
    });
    let capture_dir = std::env::var_os("KDR_CAPTURE_DIR").map(PathBuf::from);
    if let Some(dir) = &capture_dir {
        fs::create_dir_all(dir).expect("create capture dir");
    }
    // KDR_CAPTURE_FLOORS=ground hides the upper floor, matching the level scene's own `F`
    // key toggle -- the before/after evidence for the per-floor visibility work.
    let floors = capture_floor_visibility();
    let floors_suffix = match floors {
        FloorVisibility::All => "",
        FloorVisibility::GroundOnly => "_ground",
    };

    let assets = Rc::new(Assets::new(base));
    // Три контрастные карты; suburbia_night/hall_temp/lift_temp исключены: у них нет или заглушка
    // `.shader` уровня, и все материалы падают на шахматку. Blended draws считаются по всему
    // прогону, чтобы проверка непрозрачности не прошла вхолостую: без прозрачной отрисовки нечему
    // записать непрозрачный пиксель, и проверка была бы зелёной на рендерере, снова пробрасывающем
    // альфу.
    let mut blended_draws_seen = 0usize;
    for level in ["h_house", "cityhall", "china_town"] {
        let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
        let scene = GameScene::load_from_bytes(assets.clone(), level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
        let prepared = scene.prepared();
        let camera = match pose {
            Some(pose) => Camera::from_pose(&prepared.bounds, pose),
            // Рамка по габаритам, названная явно — см. соседние снимки.
            None => Camera::from_bounds(&prepared.bounds),
        };
        // gamma=1.0: тест меряет покрытие геометрии и статистику пикселей, не кривую гаммы (для неё
        // отдельный захват ниже); 1.0 — точное тождество, побайтовый вывод `CLEAR` выше не
        // затрагивается. Два кадра, не один: halo первый раз наблюдаются на первом кадре и
        // нарастают полсекунды — одиночный кадр показал бы уровень с нулевыми halo (верно, но PNG
        // вводит в заблуждение).
        let (pixels, stats) =
            render_level_frames(&device, &queue, prepared, &camera, floors, &[0.0, 1.0], 1.0);
        let transparent_draws = prepared
            .draws
            .iter()
            .filter(|draw| is_transparent_draw(draw))
            .count();
        let opaque_draws = prepared.draws.len() - transparent_draws;
        blended_draws_seen += transparent_draws;

        // A presented level frame must be fully OPAQUE. Measured before the fix on `h_house`: 11.9%
        // of the frame below 255, window glass at 191.
        if let Some((index, pixel)) = pixels
            .chunks_exact(4)
            .enumerate()
            .find(|(_, pixel)| pixel[3] != 255)
        {
            panic!(
                "{level} {floors:?}: pixel {index} at ({}, {}) has alpha {} -- a level frame must be opaque",
                index as u32 % WIDTH,
                index as u32 / WIDTH,
                pixel[3]
            );
        }

        let total = (WIDTH * HEIGHT) as usize;
        let mut covered = 0usize;
        let mut distinct = std::collections::BTreeSet::new();
        let mut luminance_sum = 0u64;
        for pixel in pixels.chunks_exact(4) {
            let rgb = [pixel[0], pixel[1], pixel[2]];
            // Anything not within a hair of the clear color is rendered geometry.
            if rgb
                .iter()
                .zip(CLEAR.iter())
                .any(|(value, clear)| value.abs_diff(*clear) > 2)
            {
                covered += 1;
                distinct.insert(rgb);
                luminance_sum += u64::from(rgb[0]) + u64::from(rgb[1]) + u64::from(rgb[2]);
            }
        }
        let coverage = covered as f64 / total as f64;
        let mean_luminance = if covered == 0 {
            0.0
        } else {
            luminance_sum as f64 / (covered as f64 * 3.0)
        };
        println!(
            "capture level={level} floors={floors:?} draws={} textures={} coverage={coverage:.3} distinct_colors={} mean_luminance={mean_luminance:.1} opaque_draws={opaque_draws} transparent_draws={transparent_draws} live_pipelines={}",
            prepared.draws.len(),
            prepared.textures.len(),
            distinct.len(),
            stats.live_pipelines,
        );
        let mut permutations: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for draw in prepared.draws.iter() {
            *permutations
                .entry(pipeline_permutation_label(draw))
                .or_default() += 1;
        }
        for (permutation, count) in &permutations {
            println!("capture level={level} pipeline_permutation {permutation} draws={count}");
        }

        if let Some(dir) = &capture_dir {
            write_png(&dir.join(format!("{level}{floors_suffix}.png")), &pixels);
        }

        // The default camera frames the level bounds, so geometry must fill a real part of the
        // view, and a textured render must show many distinct colors rather than a flat fill.
        assert!(
            coverage > 0.10,
            "{level}: only {coverage:.3} of the view has geometry"
        );
        assert!(
            distinct.len() > 500,
            "{level}: only {} distinct colors -- textures are not reaching the surfaces",
            distinct.len()
        );
    }
    assert!(
        blended_draws_seen > 0,
        "no blended draw in any captured level -- the frame-opacity assertion above could not have \
         failed even on a renderer that forwards the accumulated alpha to the window surface"
    );
}

/// Проверка детерминизма: прогон ОДНОГО подготовленного уровня, различающийся только
/// [`GameScene::set_clock_seconds`], обязан дать разные картинки — доказательство, что
/// анимированные материалы (`tcMod rotate`/`scroll`, `rgbGen`/`alphaGen wave`) меняются со
/// временем, а не только собирается проводка. `china_town` — уровень, о котором спрашивал ручной
/// плейтест (вращающаяся неоновая вывеска); в его `.shader` ещё несколько `tcMod rotate`+`scroll` и
/// слоёв `rgbGen wave`, поэтому полнокадровая разница ненулевая при любой позе камеры по умолчанию.
#[test]
fn animated_materials_actually_change_between_two_pinned_clock_values() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let (device, queue) = test_device();
    let capture_dir = std::env::var_os("KDR_CAPTURE_DIR").map(PathBuf::from);
    if let Some(dir) = &capture_dir {
        fs::create_dir_all(dir).expect("create capture dir");
    }

    let assets = Rc::new(Assets::new(base));
    let level = "china_town";
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let scene = GameScene::load_from_bytes(assets, level, &bytes)
        .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
    let prepared = scene.prepared();
    // Рамка по габаритам уровня — ЯВНО: камера сцены игровая (заход сажает её в позу оригинала
    // `Camera::ENGINE_START_POSE`, `{ДИЗ} sub_4B0FD0`, и наводит на выделенного бойца); тесту нужен
    // весь уровень в кадре.
    let camera = Camera::from_bounds(&prepared.bounds);

    // Two explicit, reproducible clock values -- NOT real wall-clock time (that would make this
    // test nondeterministic, exactly what the plan's determinism requirement forbids).
    let clock_a = 0.0_f32;
    let clock_b = 5.0_f32;
    let (pixels_a, _) = render_level(
        &device,
        &queue,
        prepared,
        &camera,
        FloorVisibility::All,
        clock_a,
        1.0,
    );
    let (pixels_b, _) = render_level(
        &device,
        &queue,
        prepared,
        &camera,
        FloorVisibility::All,
        clock_b,
        1.0,
    );

    if let Some(dir) = &capture_dir {
        write_png(&dir.join(format!("{level}_clock_{clock_a}.png")), &pixels_a);
        write_png(&dir.join(format!("{level}_clock_{clock_b}.png")), &pixels_b);
    }

    let mut changed_pixels = 0usize;
    let mut min_x = WIDTH;
    let mut max_x = 0u32;
    let mut min_y = HEIGHT;
    let mut max_y = 0u32;
    for (index, (a, b)) in pixels_a
        .chunks_exact(4)
        .zip(pixels_b.chunks_exact(4))
        .enumerate()
    {
        if a != b {
            changed_pixels += 1;
            let index = index as u32;
            let x = index % WIDTH;
            let y = index / WIDTH;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    println!(
        "capture level={level} clock_a={clock_a} clock_b={clock_b} changed_pixels={changed_pixels} \
         changed_bbox=({min_x},{min_y})-({max_x},{max_y})"
    );
    assert!(
        changed_pixels > 0,
        "{level}: rendering at clock={clock_a} and clock={clock_b} produced byte-identical \
         images -- expected at least one animated material (tcMod rotate/scroll, rgbGen/alphaGen \
         wave) to visibly differ"
    );
}

/// Замер (пункт 3: батчинг/отсечение): сколько реально занимает `GpuLevel::render` на самой тяжёлой
/// карте корпуса по числу draw-вызовов (`max_draw_calls_map` `level_corpus.rs`, `final`: 854
/// `draw_indexed` на камере по умолчанию). Жёсткий бюджет не утверждается (время зависит от
/// железа): достаточно, что кадр далеко ниже любого разумного, чтобы настоящий регресс (O(n^2) в
/// подаче) упал. Проверка по времени включается явно (на загруженной или эмулируемой машине мигала
/// бы), замер и печать — всегда. Гамма-тест утверждает лишь НАПРАВЛЕНИЕ (яркость растёт с гаммой,
/// умолчание 0.8 темнее 1.0), не байты оригинала.
#[test]
fn gamma_sweep_on_h_house_moves_mean_luminance_the_recovered_direction() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let (device, queue) = test_device();
    let capture_dir = std::env::var_os("KDR_CAPTURE_DIR").map(PathBuf::from);
    if let Some(dir) = &capture_dir {
        fs::create_dir_all(dir).expect("create capture dir");
    }

    let assets = Rc::new(Assets::new(base));
    let level = "h_house";
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let scene = GameScene::load_from_bytes(assets, level, &bytes)
        .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
    let prepared = scene.prepared();
    // Рамка по габаритам уровня — ЯВНО: камера сцены игровая (заход сажает её в позу оригинала
    // `Camera::ENGINE_START_POSE`, `{ДИЗ} sub_4B0FD0`, и наводит на выделенного бойца); тесту нужен
    // весь уровень в кадре.
    let camera = Camera::from_bounds(&prepared.bounds);

    let mut mean_luminance_by_gamma = Vec::new();
    for gamma in [0.5_f32, 0.8, 1.0, 2.0] {
        let (pixels, _) = render_level(
            &device,
            &queue,
            prepared,
            &camera,
            FloorVisibility::All,
            0.0,
            gamma,
        );
        if let Some(dir) = &capture_dir {
            let label = if gamma == 1.0 {
                "before_identity".to_owned()
            } else {
                format!("gamma_{gamma}")
            };
            write_png(&dir.join(format!("{level}_{label}.png")), &pixels);
        }
        let total: u64 = pixels
            .chunks_exact(4)
            .map(|pixel| u64::from(pixel[0]) + u64::from(pixel[1]) + u64::from(pixel[2]))
            .sum();
        let mean_luminance = total as f64 / (pixels.len() / 4) as f64 / 3.0;
        println!("capture level={level} gamma={gamma} mean_luminance={mean_luminance:.2}");
        mean_luminance_by_gamma.push((gamma, mean_luminance));
    }

    // Monotonic: higher gamma -> higher exponent denominator -> lower pow exponent -> brighter.
    for pair in mean_luminance_by_gamma.windows(2) {
        let [(g_lo, lum_lo), (g_hi, lum_hi)] = pair else {
            unreachable!()
        };
        assert!(
            lum_hi > lum_lo,
            "{level}: mean luminance did not increase from gamma={g_lo} ({lum_lo:.2}) to \
             gamma={g_hi} ({lum_hi:.2})"
        );
    }
    // The default 0.8 must be DARKER than identity, not brighter -- the exact fact the task
    // required verifying from the raw disassembly rather than assuming from `x^gamma` reasoning.
    let lum_default = mean_luminance_by_gamma[1].1;
    let lum_identity = mean_luminance_by_gamma[2].1;
    assert!(
        lum_default < lum_identity,
        "{level}: default gamma=0.8 ({lum_default:.2}) should be darker than identity gamma=1.0 \
         ({lum_identity:.2})"
    );
}

#[test]
fn heaviest_map_render_time_is_far_under_frame_budget() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let (device, queue) = test_device();

    let level = "final";
    let assets = Rc::new(Assets::new(base));
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let scene = GameScene::load_from_bytes(assets, level, &bytes)
        .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
    let prepared = scene.prepared();
    // Рамка по габаритам уровня — ЯВНО: камера сцены игровая (заход сажает её в позу оригинала
    // `Camera::ENGINE_START_POSE`, `{ДИЗ} sub_4B0FD0`, и наводит на выделенного бойца); тесту нужен
    // весь уровень в кадре.
    let camera = Camera::from_bounds(&prepared.bounds);

    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("frame-time-color"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());

    let mut create_encoder = device.create_command_encoder(&Default::default());
    let mut gpu = {
        let frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut create_encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    queue.submit([create_encoder.finish()]);
    device.poll(wgpu::Maintain::Wait);

    const WARMUP: usize = 3;
    const SAMPLES: usize = 20;
    let mut samples = Vec::with_capacity(SAMPLES);
    for iteration in 0..(WARMUP + SAMPLES) {
        let mut encoder = device.create_command_encoder(&Default::default());
        let start = Instant::now();
        {
            let mut frame = GpuFrame {
                device: &device,
                queue: &queue,
                encoder: &mut encoder,
                color: &view,
                format: FORMAT,
                width: WIDTH,
                height: HEIGHT,
                scale_factor: 1.0,
            };
            gpu.render(
                &mut frame,
                prepared,
                &camera,
                FloorVisibility::All,
                0.0,
                1.0,
            )
            .expect("render");
        }
        queue.submit([encoder.finish()]);
        device.poll(wgpu::Maintain::Wait);
        let elapsed = start.elapsed();
        if iteration >= WARMUP {
            samples.push(elapsed);
        }
    }

    let total: std::time::Duration = samples.iter().sum();
    let mean = total / samples.len() as u32;
    let min = samples.iter().min().copied().unwrap_or_default();
    let max = samples.iter().max().copied().unwrap_or_default();
    let stats = gpu.stats();
    let submission = frame_submission_stats(prepared, &camera, FloorVisibility::All);
    println!(
        "frame_time level={level} prepared_draws={} draw_calls={} pipeline_switches={} \
         texture_switches={} live_pipelines={} samples={} mean_ms={:.3} min_ms={:.3} max_ms={:.3}",
        prepared.draws.len(),
        submission.draw_calls,
        submission.pipeline_switches,
        submission.texture_switches,
        stats.live_pipelines,
        samples.len(),
        mean.as_secs_f64() * 1000.0,
        min.as_secs_f64() * 1000.0,
        max.as_secs_f64() * 1000.0,
    );
    // Щедрая проверка здравого смысла, не настроенный бюджет: ловит грубый регресс (взрыв стоимости
    // подачи), не утверждая переносимое время кадра на неизвестном CI. Включается явно: замер идёт
    // всегда, жёсткое утверждение по wall-clock на загруженной или эмулируемой машине мигало бы.
    if std::env::var_os("KDR_ASSERT_FRAME_BUDGET").is_some() {
        assert!(
            mean.as_secs_f64() < 0.5,
            "{level}: mean render() time {:.3}ms is unexpectedly high for {} draw calls",
            mean.as_secs_f64() * 1000.0,
            submission.draw_calls
        );
    } else {
        eprintln!(
            "skip: frame-budget assertion not enforced (set KDR_ASSERT_FRAME_BUDGET to enforce)"
        );
    }
}

/// Halo sprites actually reach the framebuffer, and they only ever ADD light.
#[test]
fn halos_add_light_to_the_frame_and_never_subtract_it() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(base));
    let level = "h_house";
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let scene = GameScene::load_from_bytes(assets, level, &bytes).expect("load level");
    let with_halos = scene.prepared();
    assert_eq!(
        with_halos.halos.len(),
        24,
        "h_house places 24 halos: 22 halo_middle plus one halo_top and one redlamp (corpus census)"
    );
    assert!(
        with_halos.halo_material.is_some(),
        "the halo material must resolve for a map that places halos"
    );

    // The same level minus its halos. Everything else -- draws, textures, lightmap, bounds -- is
    // the same allocation, so any pixel difference below is attributable to halos alone.
    let mut without_halos = with_halos.clone();
    without_halos.halos = std::sync::Arc::from(Vec::new());
    without_halos.halo_material = None;

    // Рамка по габаритам уровня — ЯВНО: камера сцены игровая (заход сажает её в позу оригинала
    // `Camera::ENGINE_START_POSE`, `{ДИЗ} sub_4B0FD0`, и наводит на выделенного бойца); тесту нужен
    // весь уровень в кадре.
    let camera = Camera::from_bounds(&with_halos.bounds);
    // Два кадра с интервалом полсекунды: halo первый раз наблюдаются на первом и достигают полной
    // яркости ко второму (`FADE_IN_SECONDS`); одного мало — нулевая яркость, верное, но бесполезное
    // измерение.
    let clocks = [0.0, 1.0];
    // GroundOnly, not All: with the roof drawn, most of this map's halos sit under it and are
    // hidden by the depth test, so the measurement would be dominated by the handful outdoors.
    let floors = FloorVisibility::GroundOnly;
    let (lit, _) = render_level_frames(&device, &queue, with_halos, &camera, floors, &clocks, 1.0);
    let (unlit, _) = render_level_frames(
        &device,
        &queue,
        &without_halos,
        &camera,
        floors,
        &clocks,
        1.0,
    );

    let mut brighter = 0usize;
    let mut darker = 0usize;
    let mut added_luminance = 0i64;
    for (lit_pixel, unlit_pixel) in lit.chunks_exact(4).zip(unlit.chunks_exact(4)) {
        let lit_sum: i64 = lit_pixel[..3].iter().map(|c| i64::from(*c)).sum();
        let unlit_sum: i64 = unlit_pixel[..3].iter().map(|c| i64::from(*c)).sum();
        match lit_sum.cmp(&unlit_sum) {
            std::cmp::Ordering::Greater => brighter += 1,
            std::cmp::Ordering::Less => darker += 1,
            std::cmp::Ordering::Equal => {}
        }
        added_luminance += lit_sum - unlit_sum;
    }
    // `blendfunc add` cannot darken anything: a pixel that got dimmer means the sprite is being
    // blended some other way, or is writing depth and hiding geometry behind it.
    assert_eq!(darker, 0, "halos must never darken a pixel");
    assert!(
        brighter > 500,
        "halos changed only {brighter} pixels -- the pass is probably not reaching the framebuffer"
    );
    assert!(added_luminance > 0);
    eprintln!(
        "halo contribution on {level}: {brighter} pixels brighter, +{added_luminance} luminance"
    );
}

/// Трасса окклюзии скрывает одни halo и оставляет другие — не гасит уровень и не бездействует.
/// Реальный риск проводки: halo прижаты к своим фонарям, и трасса, считающая эти фонари заслонкой,
/// оставила бы все halo тёмными (кадр совпал бы с дохаловым).
#[test]
fn the_occlusion_trace_hides_some_halos_without_extinguishing_them_all() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(base));
    let level = "h_house";
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let scene = GameScene::load_from_bytes(assets, level, &bytes).expect("load level");
    let prepared = scene.prepared();
    // Рамка по габаритам уровня — ЯВНО: камера сцены игровая (заход сажает её в позу оригинала
    // `Camera::ENGINE_START_POSE`, `{ДИЗ} sub_4B0FD0`, и наводит на выделенного бойца); тесту нужен
    // весь уровень в кадре.
    let camera = Camera::from_bounds(&prepared.bounds);

    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("halo-occlusion"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut gpu = {
        let frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    for clock in [0.0, 1.0] {
        let mut frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        gpu.render(
            &mut frame,
            prepared,
            &camera,
            FloorVisibility::All,
            clock,
            1.0,
        )
        .expect("render");
    }
    queue.submit([encoder.finish()]);

    let (visible, occluders) = gpu.halo_stats().expect("h_house has halos");
    eprintln!("{level}: {visible}/24 halos visible, traced against {occluders} triangles");
    assert!(
        occluders > 1000,
        "the level should contribute real occluders"
    );
    assert!(
        visible > 0,
        "every halo was traced as occluded -- the lamps they sit on are being counted as walls"
    );
    assert!(visible <= 24);
}

/// Убитый роняет вещи, и они ДОХОДЯТ до нарисованного кадра по настоящей цепочке
/// `GameScene` -> `debug_scattered_frame` -> `GpuLevel::set_scattered_items` -> `render`:
/// `scattered_item_stats` обязан показать и построенные виды (скины по `item_model`), и
/// нарисованные модели. Оригинал рисует лежащие вещи тем же скиновым конвейером, что и тела
/// (`ScatteredItem`, `{ДИЗ 0x40F350}`).
#[test]
fn a_kill_scatters_models_that_reach_the_rendered_frame() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(base));
    let level = "china_town";
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let mut scene = GameScene::load_from_bytes(assets, level, &bytes)
        .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
    scene.debug_set_frame_size(WIDTH, HEIGHT);
    scene.debug_pin_combat_mode(Some(false));

    let actor = scene.debug_spawn_at("stormtrooper_2", 2652);
    scene.debug_kill_body(actor, None);
    let (kinds, items) = scene.debug_scattered_frame();
    assert!(
        !items.is_empty(),
        "дроп с убитого не построил ни одной модели -- рендеру нечего рисовать"
    );
    assert!(
        !kinds.is_empty(),
        "модели есть, а видов нет -- скины item_model не разрешаются"
    );
    assert!(
        items
            .iter()
            .any(|item| item.kind.contains("standart_rifle_shell")),
        "модели патронов с трупа нет в списке рисуемого: {items:?}"
    );

    let prepared = scene.prepared();
    let camera = Camera::from_bounds(&prepared.bounds);
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scattered-capture-color"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut gpu = {
        let frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    gpu.set_scattered_items(kinds, items.clone());
    {
        let mut frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        gpu.render(
            &mut frame,
            prepared,
            &camera,
            FloorVisibility::All,
            0.0,
            1.0,
        )
        .expect("render");
    }
    queue.submit([encoder.finish()]);

    let (drawn, built) = gpu.scattered_item_stats().expect("population pass exists");
    assert_eq!(
        drawn,
        items.len(),
        "в кадр вошли не все модели лежащих предметов"
    );
    assert!(
        built >= 1,
        "ни один вид лежащих предметов не построился на GPU"
    );
}

/// Кадры теней при `system.video.shadowquality` 0, 1 и 6 над первым телом `h_house` (камера сверху сзади). Только вручную: `KDR_CAPTURE_SHADOWS=<каталог> cargo test -p kdgame --features gpu --test gpu shadow_quality_frames -- --test-threads=1` (реестр настроек общий на процесс, поэтому остальные тесты слоя рядом гонялись бы с ним). Без переменной — пропуск.
#[test]
fn shadow_quality_frames() {
    let Some(dir) = std::env::var_os("KDR_CAPTURE_SHADOWS").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).expect("create capture dir");
    let base = game_dir();
    let maps = maps_dir();
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(base));
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let mut means = Vec::new();
    for quality in [0, 1, 6] {
        let mut config = kdgame::core::config::SystemConfig::default();
        config.set_int("system.video.shadowquality", quality);
        kdgame::core::config::init_registry(config);
        let scene = GameScene::load_from_bytes(assets.clone(), "h_house", &bytes).expect("load");
        let prepared = scene.prepared();
        let body = prepared
            .characters
            .first()
            .expect("h_house has bodies")
            .position;
        let pose = CameraPose {
            position: glam::Vec3::new(body[0], body[1] - 4.0, body[2] + 5.0),
            yaw_radians: 0.0,
            pitch_radians: -50f32.to_radians(),
        };
        let camera = Camera::from_pose(&prepared.bounds, pose);
        let (pixels, _) = render_level_frames(
            &device,
            &queue,
            prepared,
            &camera,
            FloorVisibility::All,
            &[0.0, 1.0],
            1.0,
        );
        write_png(&dir.join(format!("shadow_q{quality}.png")), &pixels);
        let sum: u64 = pixels
            .chunks_exact(4)
            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
            .sum();
        means.push((quality, sum));
        eprintln!(
            "shadowquality {quality}: яркость кадра {sum}, shadow_material={:?}",
            prepared
                .shadow_material
                .as_ref()
                .map(|m| m.simple_texture.is_some())
        );
    }
    // При 0 теней нет: кадр светлее всех, при 1 и 6 под телом темнее.
    assert!(
        means[0].1 > means[1].1 && means[0].1 > means[2].1,
        "{means:?}"
    );
}

/// Кадры теней ЛЮДЕЙ на нескольких картах при `shadowquality` 1 и 6 (`h_house`, `freezone`, `china_town`; по два человека на карту — тела с непустыми клипами ходьбы и смерти). Только вручную: `KDR_CAPTURE_SHADOWS=<каталог> cargo test -p kdgame --features gpu --test gpu shadow_people_frames -- --test-threads=1`. Без переменной — пропуск.
#[test]
fn shadow_people_frames() {
    let Some(dir) = std::env::var_os("KDR_CAPTURE_SHADOWS").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).expect("create capture dir");
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    for map in ["h_house", "freezone", "china_town"] {
        let bytes = fs::read(maps.join(format!("{map}.mllev"))).expect("read map");
        for quality in [0, 1, 6] {
            let mut config = kdgame::core::config::SystemConfig::default();
            config.set_int("system.video.shadowquality", quality);
            kdgame::core::config::init_registry(config);
            let scene = GameScene::load_from_bytes(assets.clone(), map, &bytes).expect("load");
            let prepared = scene.prepared();
            let people: Vec<[f32; 3]> = prepared
                .characters
                .iter()
                .filter(|c| !c.walk_clip_pool.is_empty() && !c.death_clip_pool.is_empty())
                .take(2)
                .map(|c| c.position)
                .collect();
            for (n, body) in people.iter().enumerate() {
                let pose = CameraPose {
                    position: glam::Vec3::new(body[0], body[1] - 3.5, body[2] + 4.5),
                    yaw_radians: 0.0,
                    pitch_radians: -50f32.to_radians(),
                };
                let camera = Camera::from_pose(&prepared.bounds, pose);
                let (pixels, _) = render_level_frames(
                    &device,
                    &queue,
                    prepared,
                    &camera,
                    FloorVisibility::All,
                    &[0.0, 1.0],
                    1.0,
                );
                write_png(
                    &dir.join(format!("people_{map}_{n}_q{quality}.png")),
                    &pixels,
                );
            }
        }
    }
}

/// Кадры тени ЛЮДЕЙ там, где под ними неровная земля (ступени, склоны, стена рядом): до (плоский четырёхугольник) и после (проекция на геометрию уровня, {ДИЗ vt[17]}). Только вручную: `KDR_CAPTURE_SHADOWS=<каталог> cargo test -p kdgame --features gpu --test gpu shadow_projection_frames -- --test-threads=1`. Без переменной — пропуск. Тела выбираются по числу разных высот пола в призме тени (≥ 2 ярусов), по два на карту.
#[test]
fn shadow_projection_frames() {
    use kdgame::level::shadow_pass::{light_basis, LIGHT_DIR};
    use kdgame::logic::shadow_cast::Prism;
    let Some(dir) = std::env::var_os("KDR_CAPTURE_SHADOWS").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).expect("create capture dir");
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let (u, v) = light_basis(LIGHT_DIR);
    for (quality, map) in [1, 6]
        .into_iter()
        .flat_map(|quality| ["h_house", "freezone", "china_town", "prison"].map(|m| (quality, m)))
    {
        let mut config = kdgame::core::config::SystemConfig::default();
        config.set_int("system.video.shadowquality", quality);
        kdgame::core::config::init_registry(config);
        let Ok(bytes) = fs::read(maps.join(format!("{map}.mllev"))) else {
            continue;
        };
        let scene = GameScene::load_from_bytes(assets.clone(), map, &bytes).expect("load");
        let prepared = scene.prepared();
        let geometry = Arc::new(kdgame::level::gpu::decal_trace_geometry(prepared, &[]));
        let mut scored: Vec<(usize, [f32; 3])> = prepared
            .characters
            .iter()
            .filter(|c| !c.walk_clip_pool.is_empty())
            .map(|c| {
                let p = glam::Vec3::from(c.position);
                let prism = Prism::new(
                    u.to_array(),
                    v.to_array(),
                    LIGHT_DIR.to_array(),
                    (
                        p.dot(u) - 0.6,
                        p.dot(u) + 0.6,
                        p.dot(v) - 0.5,
                        p.dot(v) + 0.5,
                    ),
                    c.position,
                );
                let levels = prism.map_or(0, |prism| {
                    let (low, high) = prism.query_box();
                    let mut found = Vec::new();
                    geometry.triangles_in_box(low, high, &mut found);
                    let mut heights: Vec<i32> = prism
                        .project(&found)
                        .iter()
                        .flat_map(|t| t.vertices)
                        .map(|vertex| (vertex[2] / 0.15).round() as i32)
                        .collect();
                    heights.sort_unstable();
                    heights.dedup();
                    heights.len()
                });
                (levels, c.position)
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        for (n, (levels, body)) in scored.into_iter().take(2).enumerate() {
            eprintln!("q{quality} {map} #{n}: ярусов пола под тенью {levels}, тело {body:?}");
            let pose = CameraPose {
                position: glam::Vec3::new(body[0], body[1] - 3.5, body[2] + 4.5),
                yaw_radians: 0.0,
                pitch_radians: -50f32.to_radians(),
            };
            let camera = Camera::from_pose(&prepared.bounds, pose);
            for (name, shadow_geometry) in [("flat", None), ("projected", Some(geometry.clone()))] {
                let (pixels, _) = render_level_frames_with(
                    &device,
                    &queue,
                    prepared,
                    &camera,
                    FloorVisibility::All,
                    &[0.0, 1.0],
                    1.0,
                    shadow_geometry,
                );
                write_png(
                    &dir.join(format!("proj_{map}_{n}_q{quality}_{name}.png")),
                    &pixels,
                );
            }
        }
    }
}
