//! Офлайн-доказательство, что НОГИ идущего тела действительно анимируются, а не только его жёсткая позиция/курс (в `examples/walk.rs` клип не переключался — оговорка его дока).
//!
//! Ведёт тем же путём `GameScene::debug_start_move`/`debug_advance_movement`, что и `walk.rs`, чтобы настоящее тело шло по настоящему маршруту, затем ЗАМОРАЖИВАЕТ его мировую позицию/курс (один вызов `GpuLevel::set_character_transform_override`, общий для обоих захватов), так что два выходных PNG различаются ровно одним: насколько глубоко в клип `Action::Walk` (`GpuLevel::set_character_action_override`) сэмплирован риг тела — `<out_prefix>_pose_a.png` при коротком смещении по времени клипа, `<out_prefix>_pose_b.png` при длинном. Изоляция позиции такой ценой значит, что человек (или будущий пиксельный diff), сравнивающий два кадра, смотрит только на анимацию позы ног, не учитывая, что тело физически прошло несколько мировых единиц между кадрами.
//!
//! Использование: `cargo run -p kdgame --example walk_anim --release -- <level> <out_prefix> [pose_a_seconds] [pose_b_seconds] [width height]`
//!
//! `<level>` сам выбирает идущее тело и целевой гекс (самый дальний гекс, достижимый его `PassField` от настоящего размещения `Section::People` с измеренным пулом `Walk` — выбор `tests/logic_movement.rs::run_one_map`, продублированный здесь, потому что эта функция живёт в интеграционном тестовом крейте, от которого пример зависеть не может), затем ведёт его вперёд `1.0` симулированной секунды (с запасом за фазой «повернуться перед первым шагом» `MovingBody`, док `crate::logic::movement`), прежде чем заморозить преобразование. Камера кадрируется автоматически по замороженной позиции — аргумент `-pose` не нужен.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{FloorVisibility, GpuLevel, PreparedLevel};
use kdgame::level::scene::GameScene;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::path::PassField;
use kdgame::logic::spawn::Section;
use kdgame::model::species::Action;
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

/// Строит свежий [`GpuLevel`], применяет (замороженное) переопределение преобразования плюс переопределение `Action::Walk`, рисует короткую разогревочную последовательность, кончающуюся на `clip_clock` секундах (ЕДИНСТВЕННОЕ, что различает два захвата этого примера), и пишет результат PNG.
#[allow(clippy::too_many_arguments)]
fn capture_pose(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    width: u32,
    height: u32,
    index: usize,
    position: [f32; 3],
    facing_degrees: f32,
    clip_clock: f32,
    out: &PathBuf,
) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("walk-anim-color"),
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
    gpu.set_character_transform_override(index, position, facing_degrees);
    gpu.set_character_action_override(index, Action::Walk);
    // Короткий разгон к `clip_clock`, а не один вызов рендера сразу на этих часах — по соглашению `examples/shoot.rs`/`examples/walk.rs` «ореолы разгораются за первые 0.5 с»: так захват не задействует ещё и путь кода (самый первый вызов рендера тела), которого те примеры не задействуют.
    let steps = [0.0, clip_clock * 0.5, clip_clock];
    for clock in steps {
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
        label: Some("walk-anim-readback"),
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
    println!(
        "wrote {} ({width}x{height}, clip_clock={clip_clock:.3}s)",
        out.display()
    );
}

/// Выбор тела и цели `tests/logic_movement.rs::run_one_map`, воспроизведённый здесь (этот примерный крейт не может зависеть от интеграционного крейта `tests/`): первое размещение `Section::People` с и снимком движения, и измеренным пулом `Walk`, ведомое к самому дальнему гексу, достижимому его полем.
fn pick_body_and_target(scene: &GameScene) -> Option<(usize, usize, usize)> {
    let grid = scene.debug_grid()?.clone();
    let sealed = SealedGrid::seal(grid.clone());
    let (start_index, start_hex) = scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, placement)| (index, placement.hex))?;
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let target_hex = (0..grid.hexes.len())
        .filter_map(|index| field.distance(index).map(|distance| (distance, index)))
        .max_by_key(|&(distance, index)| (distance, index))
        .map(|(_, index)| index)?;
    if target_hex == start_hex {
        return None;
    }
    Some((start_index, start_hex, target_hex))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().expect("level");
    let out_prefix = args.next().expect("out_prefix");
    let pose_a_seconds: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(0.15);
    let pose_b_seconds: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(0.9);
    let width: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(800);
    let height: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(600);

    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let assets = Rc::new(kdgame::shell::Assets::new(base));
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
    let mut scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");
    scene.set_possess_any(true);

    let (index, select_hex, target_hex) =
        pick_body_and_target(&scene).expect("no eligible walking body on this level");
    // Индекс тела и индекс РИСУЕМОГО тела — разные нумерации: карта, где хоть одно тело не рисуется (торговец, несобравшийся скин), сдвигает вторую относительно первой. `GameScene::drawn_body` — единственный переводчик; без него захват двигал бы чужую модель.
    let drawn = scene
        .drawn_body(index)
        .expect("the walking body must be drawn");
    eprintln!(
        "body #{index} (drawn #{drawn}) on hex {select_hex} -> farthest reachable hex {target_hex}"
    );
    assert!(scene.debug_select_by_hex(select_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(scene.is_moving(), "body did not start moving");

    // 1.0 симулированной секунды — с запасом за фазой «повернуться перед первым шагом» `MovingBody` (док `crate::logic::movement`) для каждой поставочной пары скорости поворота/хода, измеренной при написании примера, так что `active_movement_action` ниже читает `Action::Walk`, а не `Action::Turn`.
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut elapsed = 0.0f32;
    while scene.is_moving() && elapsed < 1.0 {
        scene.debug_advance_movement(tick);
        elapsed += tick.as_secs_f32();
    }
    assert!(
        scene.is_moving(),
        "body arrived before this example could freeze a mid-walk pose -- pick a farther level/\
         route"
    );
    let (transform_index, position, facing_degrees) = scene
        .active_movement_transform()
        .expect("scene.is_moving() just asserted true");
    let (action_index, action) = scene
        .active_movement_action()
        .expect("scene.is_moving() just asserted true");
    assert_eq!(transform_index, index);
    assert_eq!(action_index, index);
    assert_eq!(
        action,
        Action::Walk,
        "body must be in Action::Walk (not still Action::Turn) by {elapsed:.2}s -- got {action:?}"
    );
    eprintln!(
        "frozen at {elapsed:.2}s simulated: position={position:?} facing={facing_degrees:.1}deg"
    );

    // Камера кадрируется автоматически по замороженной позиции: сзади (-Y), сверху (+Z), чуть сбоку (+X), чтобы тело, смотрящее примерно в +Y, было видно в три четверти, а не строго со спины, взгляд вниз на него.
    let camera_offset = glam::Vec3::new(1.0, -2.2, 1.3);
    let camera_position = glam::Vec3::from_array(position) + camera_offset;
    let to_body = -camera_offset;
    let horizontal = (to_body.x * to_body.x + to_body.y * to_body.y)
        .sqrt()
        .max(1.0e-4);
    let yaw_radians = to_body.x.atan2(to_body.y);
    // Конвенция самой `Camera` (док модуля `camera.rs`/`Camera::from_bounds`): вперёд = `(sin(yaw)*cos(pitch), cos(yaw)*cos(pitch), sin(pitch))`, так что ОТРИЦАТЕЛЬНЫЙ pitch — «смотрит вниз» (согласуется с отрицательным `Camera::INITIAL_PITCH_RADIANS` обзорной камеры сверху): `to_body.z` здесь отрицателен (камера над замороженным телом), значит и `pitch` должен быть отрицательным, а не положительным переворотом `-to_body.z`.
    let pitch_radians = (to_body.z / horizontal).atan();
    let camera = Camera::from_pose(
        &scene.prepared().bounds,
        CameraPose {
            position: camera_position,
            yaw_radians,
            pitch_radians,
        },
    );
    let (device, queue) = device();

    capture_pose(
        &device,
        &queue,
        scene.prepared(),
        &camera,
        width,
        height,
        drawn,
        position,
        facing_degrees,
        pose_a_seconds,
        &PathBuf::from(format!("{out_prefix}_pose_a.png")),
    );
    capture_pose(
        &device,
        &queue,
        scene.prepared(),
        &camera,
        width,
        height,
        drawn,
        position,
        facing_degrees,
        pose_b_seconds,
        &PathBuf::from(format!("{out_prefix}_pose_b.png")),
    );
}
