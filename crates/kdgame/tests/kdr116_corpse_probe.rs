//! SCRATCH probe for KDR-116 (corpse sunk into the floor): kill Laur on freezone, measure the
//! corpse's rendered pelvis z and world-vertex z range against the floor z of his hex, and dump a
//! PNG for eyeballing. Not an acceptance test — a measuring instrument.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::level::scene::GameScene;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn corpus_available() -> bool {
    game_dir().is_dir()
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
                    label: Some("kdr116-probe"),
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

fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("probe-color"),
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
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: &view,
        format: FORMAT,
        width: WIDTH,
        height: HEIGHT,
    };
    scene.render(&mut ctx, &mut frame);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::Maintain::Wait);

    // Dump the frame as PNG when KDR_CAPTURE_DIR is set.
    if let Some(dir) = std::env::var_os("KDR_CAPTURE_DIR") {
        let padded = (WIDTH * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe-readback"),
            size: u64::from(padded) * u64::from(HEIGHT),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut copy = device.create_command_encoder(&Default::default());
        copy.copy_texture_to_buffer(
            color.as_image_copy(),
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
        queue.submit([copy.finish()]);
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).expect("map send");
        });
        let _ = device.poll(wgpu::Maintain::Wait);
        if rx.recv().is_ok() {
            let data = slice.get_mapped_range();
            let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
            for row in 0..HEIGHT {
                let start = (row * padded) as usize;
                pixels.extend_from_slice(&data[start..start + (WIDTH * 4) as usize]);
            }
            drop(data);
            buffer.unmap();
            let count = std::fs::read_dir(&dir).map(|entries| entries.count()).unwrap_or(0);
            let path = PathBuf::from(&dir).join(format!("kdr116_probe_{count:03}.png"));
            if let Ok(png) = image_encode_png(&pixels, WIDTH, HEIGHT) {
                let _ = std::fs::write(&path, png);
                eprintln!("probe: wrote {}", path.display());
            }
        }
    }
}

fn image_encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, ()> {
    // Minimal PNG writer: store RGBA8 uncompressed (zlib stored blocks).
    fn adler(data: &[u8]) -> u32 {
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in data {
            a = (a + byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    let stride = (width * 4) as usize;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for row in 0..height as usize {
        raw.push(0u8);
        raw.extend_from_slice(&rgba[row * stride..(row + 1) * stride]);
    }
    let mut zlib = Vec::new();
    zlib.push(0x78);
    zlib.push(0x01);
    let block_size = 65535;
    let mut off = 0;
    while off < raw.len() {
        let end = (off + block_size).min(raw.len());
        let block = &raw[off..end];
        let last = if end == raw.len() { 1u8 } else { 0u8 };
        let len = block.len() as u16;
        zlib.push(last);
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
        off = end;
    }
    zlib.extend_from_slice(&adler(&raw).to_be_bytes());
    fn crc32(data: &[u8]) -> u32 {
        let mut table = [0u32; 256];
        for (n, entry) in table.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *entry = c;
        }
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc = table[((crc ^ byte as u32) & 0xFF) as usize] ^ (crc >> 8);
        }
        crc ^ 0xFFFF_FFFF
    }
    fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len() + 12);
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&[tag.as_slice(), data].concat()).to_be_bytes());
        out
    }
    let mut png = Vec::new();
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    png.extend_from_slice(&chunk(b"IHDR", &{
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        ihdr
    }));
    png.extend_from_slice(&chunk(b"IDAT", &zlib));
    png.extend_from_slice(&chunk(b"IEND", &[]));
    Ok(png)
}

fn tick_frame(scene: &mut GameScene, dt: Duration) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(dt, &mut ctx);
}

#[test]
fn probe_laur_corpse_z() {
    if !corpus_available() {
        eprintln!("skip: corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "freezone") else {
        eprintln!("skip: freezone did not load");
        return;
    };

    render_frame(&mut scene, &device, &queue);

    // Camera over Laur BEFORE death (selection is cleared by death).
    let laur = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "lor")
        .map(|(index, _)| index)
        .expect("freezone has lor");
    let laur_hex = scene.body(laur).hex;
    let live_position = scene.body(laur).position;
    let grid = scene.debug_grid().expect("grid");
    let floor_z = grid.hexes.get(laur_hex).map(|hex| hex.center[2]);
    let drawn_live = scene.drawn_body(laur).expect("lor is drawn");
    let gpu = scene.debug_gpu().expect("gpu");
    let live_pelvis = gpu
        .character_bone_world(drawn_live, "Bip01 Pelvis")
        .expect("pelvis");
    eprintln!(
        "LIVE lor #{laur} hex={laur_hex} floor_z={floor_z:?} placement_z={:.4} pelvis_world_z={:.4}",
        live_position[2],
        live_pelvis.w_axis.z
    );

    scene.set_possess_any(true);
    assert!(scene.debug_select(laur), "select lor");
    assert!(scene.debug_focus_camera_on_selected(), "focus camera");
    scene.debug_zoom_camera(14.0); // zoom IN so the lying body fills the frame
    render_frame(&mut scene, &device, &queue);

    // Camera SE of Laur looking NW at his corpse (the focus search put the wall in front).
    scene.debug_place_camera_at(kdgame::level::camera::CameraPose {
        position: glam::Vec3::new(20.5, 27.4, 3.4),
        yaw_radians: -135.0_f32.to_radians(),
        pitch_radians: -28.0_f32.to_radians(),
    });
    render_frame(&mut scene, &device, &queue);

    scene.debug_kill_body(laur, None);

    // Owner's-approximation view: camera south of the player's hex 1218 (17.0,24.25) looking north.
    scene.debug_place_camera_at(kdgame::level::camera::CameraPose {
        position: glam::Vec3::new(17.0, 17.8, 4.6),
        yaw_radians: 0.0,
        pitch_radians: -31.0_f32.to_radians(),
    });
    render_frame(&mut scene, &device, &queue);

    // Let the death clip play out (~2s at anispeed) and settle.
    for frame in 0..150 {
        tick_frame(&mut scene, Duration::from_millis(33));
        if frame % 10 == 0 {
            render_frame(&mut scene, &device, &queue);
        }
    }
    render_frame(&mut scene, &device, &queue);

    // Project Laur's world position to screen so the crop lands exactly on the corpse.
    {
        let cam = scene.camera();
        let vp = cam.view_projection_matrix(WIDTH as f32 / HEIGHT as f32);
        let world = glam::Vec4::new(16.5, 23.38268, 0.55, 1.0);
        let clip = vp * world;
        let ndc = [clip.x / clip.w, clip.y / clip.w];
        let sx = (ndc[0] * 0.5 + 0.5) * WIDTH as f32;
        let sy = (1.0 - (ndc[1] * 0.5 + 0.5)) * HEIGHT as f32;
        eprintln!("LAUR screen=({sx:.0},{sy:.0}) ndc=({:.2},{:.2})", ndc[0], ndc[1]);
    }
    // Every drawn body's pelvis z after the kill -- who is where, really.
    for (index, placement) in scene.bodies() {
        let Some(drawn) = scene.drawn_body(index) else { continue };
        let Some(gpu) = scene.debug_gpu() else { continue };
        let pelvis = gpu
            .character_bone_world(drawn, "Bip01 Pelvis")
            .map(|m| m.w_axis.z)
            .unwrap_or(f32::NAN);
        eprintln!(
            "body #{index} {:?} hex={} drawn={drawn} placement=({:.2},{:.2},{:.2}) pelvis_z={pelvis:.3}",
            placement.sys_name,
            placement.hex,
            placement.position[0],
            placement.position[1],
            placement.position[2],
        );
    }
    let corpse = scene.debug_corpse_display(laur);
    eprintln!("CORPSE facts: {corpse:?}");
    let (drawn, position, _facing, _pools, death_clip, _held) = corpse[0];
    let gpu = scene.debug_gpu().expect("gpu");
    if let Some(drawn) = drawn {
        if let Some(pelvis) = gpu.character_bone_world(drawn, "Bip01 Pelvis") {
            eprintln!(
                "CORPSE pelvis_world_z={:.4} (floor_z={floor_z:?}, placement_z={:.4})",
                pelvis.w_axis.z,
                position[2]
            );
        } else {
            eprintln!("CORPSE pelvis: no bone matrix (drawn={drawn})");
        }
    } else {
        eprintln!("CORPSE not drawn");
    }
    eprintln!("death_clip={death_clip:?}");
}
