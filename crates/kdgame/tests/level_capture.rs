//! Offscreen real-data render capture.
//!
//! Renders shipped levels through the exact `GameScene` -> `PreparedLevel` -> `GpuLevel` path used
//! by the window, into an offscreen target, and reports coverage/color statistics. Set
//! `KDR_CAPTURE_DIR` to also write PNGs there for eyeballing; nothing proprietary is committed.
//!
//! Skips silently when the corpus is not mounted or no wgpu adapter exists.

use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{
    frame_submission_stats, FloorVisibility, GpuLevel, GpuStats, PreparedLevel,
};
use kdgame::level::scene::GameScene;
use kdgame::level::shader::BlendMode;
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";
const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// The renderer's clear color, as it lands in this capture's 8-bit sRGB target.
///
/// M2.5 moved the main pass to a non-sRGB intermediate target (`gpu.rs`'s `LEVEL_COLOR_FORMAT`)
/// holding raw gamma-encoded bytes, `(46, 59, 77)` (`gpu.rs`'s `CLEAR_COLOR`, chosen to reproduce
/// what this same constant used to store here before that change -- see its own doc comment for
/// the derivation). The final blit corrects for this sRGB destination's automatic encode-on-store
/// by pre-applying `gamma_to_linear`, and `encode_srgb(gamma_to_linear(x)) == x` (the sRGB transfer
/// function's own round-trip identity), so the byte landing here is that same `(46, 59, 77)`.
const CLEAR: [u8; 3] = [46, 59, 77];

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn maps_dir() -> PathBuf {
    std::env::var_os("KDR_MAPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
}

/// `KDR_CAPTURE_FLOORS=ground` selects the M2.4 "roof off" ground-floor-only view; anything else
/// (including unset) captures every floor, matching the level scene's own default.
fn capture_floor_visibility() -> FloorVisibility {
    match std::env::var("KDR_CAPTURE_FLOORS").as_deref() {
        Ok("ground") => FloorVisibility::GroundOnly,
        _ => FloorVisibility::All,
    }
}

fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await?;
        adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("level-capture"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()
    })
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

/// Task B6: a draw belongs in the back-to-front transparent bucket when ANY of its stages is a
/// real alpha blend (M2.5: a multi-stage draw's later stage can blend even when its first stage is
/// opaque, e.g. the dominant folded-adjacent base+lightmap pattern), or it carries
/// `surfaceparam trans`; everything else (including the modulate-family opaque fallback) renders
/// in the material-grouped opaque bucket. Mirrors `gpu.rs`'s private `draw_is_transparent` so this
/// test can report the split without exposing that helper.
fn is_transparent_draw(draw: &kdgame::level::gpu::PreparedDraw) -> bool {
    draw.state.trans
        || draw
            .stages
            .iter()
            .any(|stage| matches!(stage.blend, BlendMode::Blend { .. }))
}

/// Mirrors `gpu.rs`'s private per-stage `PipelineKey` (minus the level-wide `lightmapped`/`shader`
/// axes, constant within one capture): the draw's stage-count and, per stage, the
/// `(blend, depth_write, depth_equal)` permutation, plus the shared material-level `cull`
/// (design doc §1 -- `MaterialState` is not duplicated per stage). M2.5 Chunk 1 grows this from one
/// label per draw to `draw.stages.len()` sub-labels for a general multipass draw (design doc §2 --
/// "one draw per stage").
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
/// [`GpuStats`], which reports the live pipeline-permutation count (Task B5). `clock_seconds`
/// pins M2.6's level animation clock to an exact, reproducible value -- this is the explicit API
/// that keeps every existing (non-animation) capture deterministic while still letting the M2.6
/// tests below capture the same level at two different clock values.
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

/// Renders a sequence of frames through ONE [`GpuLevel`] and reads back the last one.
///
/// Needed because some state lives across frames rather than being recomputed from scratch each
/// time: halo sprites fade in over half a second (`recon/HALO-EFFECTS.md`), so a single frame at
/// any clock value renders them at zero brightness -- the first frame is where they are first
/// observed, and observation starts the fade at that instant.
fn render_level_frames(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
    clocks: &[f32],
    gamma: f32,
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
        GpuLevel::create(&frame, prepared).expect("create GPU level")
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
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
    // M2.4: KDR_CAPTURE_FLOORS=ground hides the upper floor, matching the level scene's own `F`
    // key toggle -- the before/after evidence for the per-floor visibility work.
    let floors = capture_floor_visibility();
    let floors_suffix = match floors {
        FloorVisibility::All => "",
        FloorVisibility::GroundOnly => "_ground",
    };

    let assets = Rc::new(Assets::new(base));
    // Three contrasting maps. suburbia_night/hall_temp/lift_temp are deliberately excluded: they
    // ship an absent or stub per-level .shader, so every material falls back to the checkerboard.
    // That predates the general/basis switch and is tracked in KNOWN_DIVERGENCES.md.
    // Counts blended draws across the whole run so the opacity assertion below cannot pass
    // vacuously: with no transparent draw anywhere, nothing would ever have written a non-opaque
    // pixel and the gate would be green on a renderer that forwards alpha again.
    let mut blended_draws_seen = 0usize;
    for level in ["h_house", "cityhall", "china_town"] {
        let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
        let scene = GameScene::load_from_bytes(assets.clone(), level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
        let prepared = scene.prepared();
        let camera = match pose {
            Some(pose) => Camera::from_pose(&prepared.bounds, pose),
            // ⭐ L7: рамка по габаритам, названная явно — см. соседние снимки.
            None => Camera::from_bounds(&prepared.bounds),
        };
        // gamma=1.0: this test measures geometry coverage/pixel stats, not the gamma curve (that
        // has its own dedicated capture below) -- 1.0 is an exact identity, so `CLEAR`'s
        // byte-for-byte derivation above is unaffected.
        // Two frames rather than one: halo sprites are first observed on frame one and fade in
        // over the next half second (`recon/HALO-EFFECTS.md`), so a single-frame capture would
        // show a level with every halo at zero brightness -- correct behaviour, misleading PNG.
        let (pixels, stats) =
            render_level_frames(&device, &queue, prepared, &camera, floors, &[0.0, 1.0], 1.0);
        let transparent_draws = prepared
            .draws
            .iter()
            .filter(|draw| is_transparent_draw(draw))
            .count();
        let opaque_draws = prepared.draws.len() - transparent_draws;
        blended_draws_seen += transparent_draws;

        // A presented level frame must be fully OPAQUE. It is an image, not a layer: the alpha
        // left behind by blended stages is meaningless, and forwarding it to the window surface
        // let the OS compositor mix the desktop into every blended pixel -- glass, smoke and
        // decals washed out on screen while this very capture stayed correct, so the divergence
        // was invisible to the whole test suite. Measured before the fix on `h_house`: 11.9% of
        // the frame below 255, window glass at 191.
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

/// M2.6 determinism gate: the SAME prepared level, rendered twice with only
/// [`GameScene::set_clock_seconds`] differing, must produce a different image -- proof that
/// animated materials (`tcMod rotate`/`scroll`, `rgbGen`/`alphaGen wave`) actually change over
/// time, not just that the plumbing compiles. `china_town` is the level the manual play-test
/// specifically asked about (the rotating neon sign); its `.shader` also ships several other
/// `tcMod rotate`+`scroll` combinations and `rgbGen wave` layers
/// (`crates/kdgame/recon/ANIMATION-AND-COLOR.md`), so a full-frame diff is expected to be
/// nonzero regardless of exactly which material the default camera pose happens to frame.
#[test]
fn animated_materials_actually_change_between_two_pinned_clock_values() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
    // ⭐ L7: рамка по габаритам уровня, названная ЯВНО. До 2026-08-19 её отдавала сама сцена, но
    // теперь камера сцены — игровая: заход на уровень сажает её в позу оригинала
    // (`Camera::ENGINE_START_POSE`, `[ДИЗ] sub_4B0FD0`) и наводит на выделенного бойца. Этому
    // тесту нужен весь уровень в кадре, а не то, что видит игрок.
    let camera = Camera::from_bounds(&prepared.bounds);

    // Two explicit, reproducible clock values -- NOT real wall-clock time (that would make this
    // test nondeterministic, exactly what the plan's determinism requirement forbids). `5.0`
    // seconds is well past a full period of the dominant shipped `tcMod rotate`/`scroll` speeds
    // and most `wave` periods (`SHADER-CORPUS-CENSUS.md` §8/§7's parameter ranges).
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

/// M2.7 item 3 (batching/culling) measurement: how long `GpuLevel::render` actually takes on real
/// hardware, on the heaviest map in the 32-map corpus by draw-call count
/// (`level_corpus.rs`'s `max_draw_calls_map`, measured separately as `final`, 854 `draw_indexed`
/// calls at its own default camera). One `GpuLevel` is created once, then `render` is called
/// repeatedly on fresh encoders and the queue is drained (`device.poll(Wait)`) after each submit,
/// so each sample's wall time is CPU command recording plus actual GPU execution of that one
/// frame -- not just encoding. No PNG readback is included (a real windowed frame does not read
/// back either), so this is a closer proxy to real frame cost than `render_level`'s capture path.
/// This does not assert a tight budget (frame cost is hardware-dependent and this is a measurement,
/// not a portable gate) -- only that it stays far below any plausible frame budget, so a genuine
/// regression (e.g. an accidental O(n^2) submission bug) would still fail loudly.
///
/// Review finding: even a generous 0.5s bound is still a wall-clock assertion, and this crate's own
/// determinism rule for tests means it can flake on a loaded or emulated host regardless of how
/// generous the bound is. `frame_submission_stats` (CPU-only, no `wgpu::Device`) gives a deterministic
/// alternative for draw-call/pipeline/texture-switch *counts*, but those counts are a property of the
/// level data and the (unchanged) batching logic, not of how much CPU work `render` actually performs
/// per draw -- they would stay identical across a regression that made per-draw submission cost
/// itself quadratic, which is exactly the class of bug this test exists to catch. So: keep the timing
/// assertion (it is the only thing that actually measures that), but make it opt-in, the same way
/// this crate already gates its other heavyweight checks behind an env var (`KDR_GAME_DIR`,
/// `KDR_MAPS`, etc.) rather than running unconditionally in every default `cargo test`. The
/// measurement itself (and its printed numbers) still runs and is still useful whenever the corpus is
/// mounted; only the pass/fail assertion on wall-clock time requires explicitly opting in.
/// Visual verification for the `system.video.gamma` post-process (recon
/// `LIGHTING-AND-GAMMA.md` Q2): captures `h_house` -- the level with the reference screenshot at
/// `http://paradisecracked.ru/media/#img-44` -- at gamma `1.0` (identity, "before") and across
/// `{0.5, 0.8 (default), 1.0, 2.0}` (the sweep). Set `KDR_CAPTURE_DIR` to write the PNGs for
/// manual eyeballing against the reference; this test asserts only the *direction* of the effect
/// end to end through the real shader (mean frame luminance strictly increases with gamma, and
/// the default `0.8` is darker than identity `1.0` -- matching `gpu.rs`'s hand-computed
/// `gamma_ramp` unit tests, now exercised through the actual GPU pipeline instead of the bare
/// formula). This is NOT a pixel oracle (`oracle/DEFERRED-PIXEL-GATE.md`) -- it cannot and does
/// not claim to prove the port matches the original's exact rendered bytes, only that the curve
/// moves the rendered frame the direction the recovered formula says it should.
#[test]
fn gamma_sweep_on_h_house_moves_mean_luminance_the_recovered_direction() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
    // ⭐ L7: рамка по габаритам уровня, названная ЯВНО. До 2026-08-19 её отдавала сама сцена, но
    // теперь камера сцены — игровая: заход на уровень сажает её в позу оригинала
    // (`Camera::ENGINE_START_POSE`, `[ДИЗ] sub_4B0FD0`) и наводит на выделенного бойца. Этому
    // тесту нужен весь уровень в кадре, а не то, что видит игрок.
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
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };

    let level = "final";
    let assets = Rc::new(Assets::new(base));
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let scene = GameScene::load_from_bytes(assets, level, &bytes)
        .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
    let prepared = scene.prepared();
    // ⭐ L7: рамка по габаритам уровня, названная ЯВНО. До 2026-08-19 её отдавала сама сцена, но
    // теперь камера сцены — игровая: заход на уровень сажает её в позу оригинала
    // (`Camera::ENGINE_START_POSE`, `[ДИЗ] sub_4B0FD0`) и наводит на выделенного бойца. Этому
    // тесту нужен весь уровень в кадре, а не то, что видит игрок.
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
    // A generous sanity bound, not a tuned performance budget (measurement-first, per the plan):
    // catches a gross regression (e.g. a submission-cost blowup) without asserting a portable
    // frame-time target on unknown CI hardware. The observed numbers belong in the M2.7 report,
    // not in this assertion.
    //
    // Opt-in (see this test's doc comment): the measurement above always runs and prints whenever
    // the corpus is mounted, but the wall-clock assertion itself only fires when explicitly
    // requested, so a loaded or emulated host running the default test suite cannot flake on it.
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
///
/// Renders the same map twice from the same camera, the second time with the halo placements
/// stripped out of the prepared level and nothing else changed, then compares the two frames. This
/// is the gate that distinguishes "the halo pass ran" from "584 quads were built and then
/// discarded by a depth test, a blend state or a zero colour" — the failure mode that a capture
/// looked at by eye does not catch.
#[test]
fn halos_add_light_to_the_frame_and_never_subtract_it() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter available");
        return;
    };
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

    // ⭐ L7: рамка по габаритам уровня, названная ЯВНО. До 2026-08-19 её отдавала сама сцена, но
    // теперь камера сцены — игровая: заход на уровень сажает её в позу оригинала
    // (`Camera::ENGINE_START_POSE`, `[ДИЗ] sub_4B0FD0`) и наводит на выделенного бойца. Этому
    // тесту нужен весь уровень в кадре, а не то, что видит игрок.
    let camera = Camera::from_bounds(&with_halos.bounds);
    // Two frames, half a second apart: halos are first observed on frame one and reach full
    // brightness by frame two (`FADE_IN_SECONDS`). One frame alone would render them at zero, which
    // is correct behaviour and useless as a measurement.
    let clocks = [0.0, 1.0];
    // GroundOnly, not All: with the roof drawn, most of this map's halos sit under it and are
    // hidden by the depth test, so the measurement would be dominated by the handful outdoors.
    // The roof-off view is also how the map is actually played.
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

/// The occlusion trace hides some halos and keeps others — it neither extinguishes the level nor
/// does nothing at all.
///
/// The failure this guards against is specific and was the real risk in wiring the trace: halos sit
/// flush against the lamps they belong to, so a trace that counted those lamps as occluders would
/// leave every halo permanently dark, and the frame would look exactly like the pre-halo one.
#[test]
fn the_occlusion_trace_hides_some_halos_without_extinguishing_them_all() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter available");
        return;
    };
    let assets = Rc::new(Assets::new(base));
    let level = "h_house";
    let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
    let scene = GameScene::load_from_bytes(assets, level, &bytes).expect("load level");
    let prepared = scene.prepared();
    // ⭐ L7: рамка по габаритам уровня, названная ЯВНО. До 2026-08-19 её отдавала сама сцена, но
    // теперь камера сцены — игровая: заход на уровень сажает её в позу оригинала
    // (`Camera::ENGINE_START_POSE`, `[ДИЗ] sub_4B0FD0`) и наводит на выделенного бойца. Этому
    // тесту нужен весь уровень в кадре, а не то, что видит игрок.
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

/// ⭐ KDR-100: убитый роняет вещи, и они ДОХОДЯТ до нарисованного кадра по настоящей цепочке
/// `GameScene` -> `debug_scattered_frame` -> `GpuLevel::set_scattered_items` -> `render`:
/// `scattered_item_stats` обязан показать и построенные виды (скины по `item_model`), и
/// нарисованные модели. Оригинал рисует лежащие вещи тем же скиновым конвейером, что и тела
/// (`ScatteredItem`, `[ДИЗ 0x40F350]`); до задачи порт дроп только хранил.
#[test]
fn a_kill_scatters_models_that_reach_the_rendered_frame() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
