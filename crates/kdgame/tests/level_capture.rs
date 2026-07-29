//! Offscreen real-data render capture.
//!
//! Renders shipped levels through the exact `GameScene` -> `PreparedLevel` -> `GpuLevel` path used
//! by the window, into an offscreen target, and reports coverage/color statistics. Set
//! `KDR_CAPTURE_DIR` to also write PNGs there for eyeballing; nothing proprietary is committed.
//!
//! Skips silently when the corpus is not mounted or no wgpu adapter exists.

use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{FloorVisibility, GpuLevel, GpuStats, PreparedLevel};
use kdgame::level::scene::GameScene;
use kdgame::level::shader::BlendMode;
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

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
/// [`GpuStats`], which reports the live pipeline-permutation count (Task B5).
fn render_level(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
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
        };
        gpu.render(&mut frame, prepared, camera, floors)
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
    for level in ["h_house", "cityhall", "china_town"] {
        let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
        let scene = GameScene::load_from_bytes(assets.clone(), level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: load failed: {error}"));
        let prepared = scene.prepared();
        let camera = match pose {
            Some(pose) => Camera::from_pose(&prepared.bounds, pose),
            None => scene.camera().clone(),
        };
        let (pixels, stats) = render_level(&device, &queue, prepared, &camera, floors);
        let transparent_draws = prepared
            .draws
            .iter()
            .filter(|draw| is_transparent_draw(draw))
            .count();
        let opaque_draws = prepared.draws.len() - transparent_draws;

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
}
