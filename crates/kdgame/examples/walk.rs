//! Офлайн-захват «до/после» тела, действительно идущего по маршруту: [`kdgame::logic::movement::MovingBody`] ведётся тем же кодом, что настоящий клик `CursorManager::Move` (`GameScene::debug_start_move`/`debug_advance_movement`), а получившаяся живая позиция/курс подаются в GPU так же, как делает сам `GameScene::render` (`GpuLevel::set_character_transform_override`).
//!
//! Целиком обходит методы трейтов `Scene`/`GpuScene` у `GameScene` (ни окна, ни `SceneCtx`) и строит СВЕЖИЙ `GpuLevel` на каждый захват (никогда не переиспользуя между захватами) — та же форма «один самодостаточный помощник `render`, зовущийся раз на нужный кадр», что у `examples/shoot.rs`; файл намеренно ~70% идентичен тому (настройка устройства, чтение обратно, кодирование PNG, разбор позы), почему полное слияние не пробовали — см. док того файла.
//!
//! Использование: `cargo run -p kdgame --example walk --release -- <level> <x,y,z,yawDeg,pitchDeg> <out_prefix> <select_hex> <target_hex> [seconds] [width height]`. Пишет `<out_prefix>_before.png` (тело в позиции спавна, до начала ходьбы) и `<out_prefix>_after.png` (ТО ЖЕ тело после `seconds` симулированной ходьбы — возможно, посреди маршрута, возможно, дойдя, в зависимости от дистанции и доступного бюджета MP).

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{FloorVisibility, GpuLevel, PreparedLevel};
use kdgame::level::scene::GameScene;
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn device() -> (wgpu::Device, wgpu::Queue) {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .expect("adapter");
        adapter
            .request_device(&wgpu::DeviceDescriptor::default(), None)
            .await
            .expect("device")
    })
}

/// Строит свежий [`GpuLevel`], при необходимости применяет ОДНО переопределение преобразования персонажа (ставится в очередь перед самым первым вызовом `render`, так что действует сразу — контракт `GpuLevel::set_character_transform_override` «вызывающий ставит, `render` применяет»), рисует один кадр и пишет PNG.
#[allow(clippy::too_many_arguments)]
fn capture_frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    width: u32,
    height: u32,
    override_: Option<(usize, [f32; 3], f32)>,
    out: &PathBuf,
) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("walk-color"),
        size: wgpu::Extent3d {
            width,
            height,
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
            width,
            height,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    if let Some((index, position, facing_degrees)) = override_ {
        gpu.set_character_transform_override(index, position, facing_degrees);
    }
    // Та же последовательность часов, что у `examples/shoot.rs`: ореолы разгораются за первые 0.5 с, так что один кадр при `t=0` не показывает их.
    for clock in [0.0, 0.3, 0.6] {
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width,
            height,
            scale_factor: 1.0,
        };
        gpu.render(
            &mut frame,
            prepared,
            camera,
            FloorVisibility::All,
            clock,
            1.0,
        )
        .expect("render");
    }

    let padded = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("walk-readback"),
        size: u64::from(padded) * u64::from(height),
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
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    drop(mapped);
    buffer.unmap();

    let file = std::fs::File::create(out).expect("create png");
    let mut png_encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    png_encoder.set_color(png::ColorType::Rgba);
    png_encoder.set_depth(png::BitDepth::Eight);
    png_encoder
        .write_header()
        .expect("png header")
        .write_image_data(&pixels)
        .expect("png data");
    println!("wrote {} ({width}x{height})", out.display());
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().expect("level");
    let spec = args.next().expect("x,y,z,yawDeg,pitchDeg");
    let out_prefix = args.next().expect("out_prefix");
    let select_hex: usize = args
        .next()
        .expect("select_hex")
        .parse()
        .expect("select_hex");
    let target_hex: usize = args
        .next()
        .expect("target_hex")
        .parse()
        .expect("target_hex");
    let seconds: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(3.0);
    let width: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(800);
    let height: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(600);

    let parts: Vec<f32> = spec.split(',').map(|p| p.trim().parse().unwrap()).collect();
    assert_eq!(parts.len(), 5, "pose is x,y,z,yawDeg,pitchDeg");

    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let assets = Rc::new(Assets::new(base));
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
    let mut scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");
    scene.set_possess_any(true);
    assert!(
        scene.debug_select_by_hex(select_hex),
        "nobody stands on hex {select_hex}"
    );
    scene.debug_set_cursor_hex(Some(target_hex));

    let camera = Camera::from_pose(
        &scene.prepared().bounds,
        CameraPose {
            position: glam::Vec3::new(parts[0], parts[1], parts[2]),
            yaw_radians: parts[3].to_radians(),
            pitch_radians: parts[4].to_radians(),
        },
    );
    let (device, queue) = device();

    let before_index = scene
        .bodies()
        .find(|(_, p)| p.hex == select_hex)
        .map(|(number, _)| number)
        .expect("select_hex resolved to a entity number");
    let before_position = scene.body(before_index).position;
    // Индекс тела и индекс РИСУЕМОГО тела — разные нумерации: карта, где хоть одно тело не рисуется (торговец, несобравшийся скин), сдвигает вторую относительно первой. `GameScene::drawn_body` — единственный переводчик; без него захват двигал бы чужую модель.
    let before_drawn = scene
        .drawn_body(before_index)
        .expect("the selected body must be drawn");
    eprintln!(
        "before: body #{before_index} (drawn #{before_drawn}) at hex {select_hex}, \
         position {before_position:?}"
    );
    capture_frame(
        &device,
        &queue,
        scene.prepared(),
        &camera,
        width,
        height,
        None,
        &PathBuf::from(format!("{out_prefix}_before.png")),
    );

    scene.debug_start_move();
    assert!(
        scene.is_moving(),
        "body did not start moving -- check select/target hexes"
    );
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut elapsed = 0.0f32;
    while scene.is_moving() && elapsed < seconds {
        scene.debug_advance_movement(tick);
        elapsed += tick.as_secs_f32();
    }

    let (after_position, after_facing_degrees, arrived) = match scene.active_movement_transform() {
        Some((_, position, facing_degrees)) => (position, facing_degrees, false),
        None => {
            let placement = scene.body(before_index);
            (placement.position, placement.facing_degrees, true)
        }
    };
    eprintln!(
        "after {elapsed:.2}s: body #{before_index} at position {after_position:?} \
         (arrived={arrived})"
    );
    let moved = ((after_position[0] - before_position[0]).powi(2)
        + (after_position[1] - before_position[1]).powi(2)
        + (after_position[2] - before_position[2]).powi(2))
    .sqrt();
    eprintln!("moved {moved:.3} world units");

    capture_frame(
        &device,
        &queue,
        scene.prepared(),
        &camera,
        width,
        height,
        Some((before_drawn, after_position, after_facing_degrees)),
        &PathBuf::from(format!("{out_prefix}_after.png")),
    );
}
