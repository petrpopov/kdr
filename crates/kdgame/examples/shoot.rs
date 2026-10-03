//! Офлайн-захват одного кадра в произвольной позе и разрешении.
//!
//! Корпусный тест захвата зафиксирован на 640×480 и рисует целый список карт; сравнение с оригиналом требует ОДНОГО кадра 800×600 — зашитого разрешения оригинала (`sub_46BCE0`), — чтобы фрагменты совпадали один к одному без масштабирования. Рисует несколько кадров через один `GpuLevel`, потому что спрайты ореолов разгораются за 0.5 с: один кадр не показывает их вовсе.
//!
//! Использование: `cargo run -p kdgame --example shoot --release -- <level> <x,y,z,yawDeg,pitchDeg> <out.png> [width height] [all|ground] [gamma] [clock] [grid] [select=HEX] [cursor=HEX] [possess] [give=SYS_NAME] [effect=SYSTEM] [at=X,Y,Z]`
//!
//! Хвостовой флаг `grid` строит и кладёт содержимое тактической гекс-накладки (`level/grid_pass.rs`) для этого захвата прямо в `GpuLevel` — пример никогда не идёт через `GameScene::render`, который кладёт слои в живой игре (там они рисуются ВСЕГДА, без гейта видимости). Отдельный пример `shoot_grid` раньше нёс это; он был на ~85% идентичен этому файлу (настройка устройства, чтение обратно, кодирование PNG, разбор позы), поэтому ревью свело его в один необязательный флаг вместо двух почти одинаковых примеров.
//! `select=HEX`/`cursor=HEX`/`possess` — отладочные крючки захвата (`GameScene::debug_select_by_hex`/`debug_set_cursor_hex`/`set_possess_any`): окна, где кликать, здесь нет, так воспроизводимый скриншот «тело выбрано, зона хода нарисована» вообще получается. `select=HEX` выбирает того, кто стоит на этом гексе (с учётом `crate::logic::squad::can_select`, если не задан `possess`); `cursor=HEX` закрепляет цель маршрута слоя `path`, как это делает наведённая мышь. Любой из них подразумевает `grid` (выбирать тело, не прося показать накладку, которой оно управляет, незачем).
//! `give=SYS_NAME` — отладочный флаг (`crate::core::cli::LaunchOptions::give`/`crate::level::scene::DebugOptions::give`): кладёт названный предмет в руки каждому телу, которое уровень уже вооружает, чтобы скриншот мог показать любую из 49 поставочных моделей оружия, не ища кампанейский уровень, где она оказалась бы.
//! `effect=SYSTEM` играет названную систему `3DEffects.txt` через тот же `GameScene::play_hit_effect`, каким её играет попадание — с посадкой на землю. Точка берётся из `at=X,Y,Z`, а без него — позиция первого бойца игрока. Без этого флага у захвата нет способа показать боевой эффект глазами вообще: он рисует напрямую через `GpuLevel`, минуя `GameScene::render`, где живая игра отдаёт спрайты рендеру каждый кадр. Пример: `... h_sandbox "44,22,8,8,-20" /tmp/f.png 800 600 all 1.0 1.2 effect=ground_flame`.

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{FloorVisibility, GpuLevel, PreparedLevel};
use kdgame::level::grid_pass::GridOverlayLayers;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::squad;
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

#[allow(clippy::too_many_arguments)]
fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
    clocks: &[f32],
    gamma: f32,
    width: u32,
    height: u32,
    grid_overlay: Option<&GridOverlayLayers>,
    event_sprites: &[(String, Vec<kdgame::level::particles::ParticleSprite>)],
) -> Vec<u8> {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shoot-color"),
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
    // Кладётся один раз перед первым вызовом `render`: док `GpuLevel::set_grid_overlay` — `render` загружает и потребляет его на СЛЕДУЮЩЕМ вызове, а проход продолжает рисовать на каждом вызове после, так что повторять по кадру здесь нечего.
    if let Some(overlay) = grid_overlay {
        gpu.set_grid_overlay(overlay.clone());
    }
    // Спрайты событийных эффектов, снятые со сцены ДО того, как `prepared` забрал её взаймы. Как и оверлей сетки, отправляются один раз: пул рисует их на каждом кадре, пока не придёт следующий список.
    if !event_sprites.is_empty() {
        gpu.set_event_effect_sprites(event_sprites.to_vec());
    }
    for (index, clock) in clocks.iter().enumerate() {
        if index > 0 {
            queue.submit([encoder.finish()]);
            encoder = device.create_command_encoder(&Default::default());
        }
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
        gpu.render(&mut frame, prepared, camera, floors, *clock, gamma)
            .expect("render");
    }
    if let Some(drawn) = gpu.event_effect_stats() {
        eprintln!("event effect sprites drawn: {drawn}");
    }

    let padded = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shoot-readback"),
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
    pixels
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().expect("level");
    let spec = args.next().expect("x,y,z,yawDeg,pitchDeg");
    let out = PathBuf::from(args.next().expect("out.png"));
    let width: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(800);
    let height: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(600);
    let floors = match args.next().as_deref() {
        Some("ground") => FloorVisibility::GroundOnly,
        _ => FloorVisibility::All,
    };
    let gamma: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    // Финальное значение часов. Частицы анимируются, так что одна поза на двух часах — два разных кадра; замер должен знать, сколько в его числе от этого.
    let clock: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(0.6);
    // Остальные токены могут идти в любом порядке/сочетании — что каждый значит, см. док модуля файла.
    let rest: Vec<String> = args.collect();
    let possess_any = rest.iter().any(|token| token == "possess");
    let select_hex: Option<usize> = rest
        .iter()
        .find_map(|token| token.strip_prefix("select="))
        .and_then(|value| value.parse().ok());
    let cursor_hex: Option<usize> = rest
        .iter()
        .find_map(|token| token.strip_prefix("cursor="))
        .and_then(|value| value.parse().ok());
    let give: Option<String> = rest
        .iter()
        .find_map(|token| token.strip_prefix("give="))
        .map(str::to_owned);
    let show_grid =
        rest.iter().any(|token| token == "grid") || select_hex.is_some() || cursor_hex.is_some();
    let parts: Vec<f32> = spec.split(',').map(|p| p.trim().parse().unwrap()).collect();
    assert_eq!(parts.len(), 5, "pose is x,y,z,yawDeg,pitchDeg");

    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let assets = Rc::new(Assets::new(base));
    // `load_debug`, а не `load_from_bytes` + отдельный `set_possess_any`: `give` должен дойти до самой `load_population` (док `DebugOptions::give`), что делает только эта точка входа, — и она заодно сворачивает `possess`, одним расхождением меньше с настоящей сессией `-possess-any`/`-give`, которое пришлось бы синхронизировать вручную.
    let mut scene = GameScene::load_debug(
        assets,
        &level,
        &DebugOptions {
            possess_any,
            give,
            ..DebugOptions::default()
        },
        &SystemConfig::default(),
    )
    .expect("load");
    if let Some(hex) = select_hex {
        let selected = scene.debug_select_by_hex(hex);
        eprintln!(
            "select=hex {hex}: {}",
            if selected {
                "selected"
            } else {
                "nobody there, or the possession gate refused it (try `possess`)"
            }
        );
    }
    if let Some(hex) = cursor_hex {
        scene.debug_set_cursor_hex(Some(hex));
    }
    if select_hex.is_none() {
        // Помощь в поиске, не обязательный вывод: `select=HEX` нужно назвать КАКОЙ-НИБУДЬ гекс, и это самый дешёвый способ найти тот, на котором действительно стоит тело, без окна для кликов.
        if let Some((_, first_player)) = scene
            .bodies()
            .find(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        {
            eprintln!(
                "hint: population has {} bodies; first team=player one stands on hex {} \
                 (try `select={}`)",
                scene.bodies().count(),
                first_player.hex,
                first_player.hex,
            );
        }
    }
    // `effect=СИСТЕМА` играет названную систему `3DEffects.txt` — с посадкой на землю, тем же путём, каким её играет попадание. Точку берёт `at=X,Y,Z`, а без неё — позиция первого бойца игрока: без этого флага у захвата нет способа показать боевой эффект глазами вообще (он рисует мимо `GameScene::render`, напрямую через `GpuLevel`).
    let effect_system: Option<String> = rest
        .iter()
        .find_map(|token| token.strip_prefix("effect="))
        .map(str::to_owned);
    let effect_at: Option<[f32; 3]> = rest
        .iter()
        .find_map(|token| token.strip_prefix("at="))
        .and_then(|value| {
            let parts: Vec<f32> = value
                .split(',')
                .filter_map(|p| p.trim().parse().ok())
                .collect();
            <[f32; 3]>::try_from(parts.as_slice()).ok()
        });
    let mut event_sprites = Vec::new();
    if let Some(system) = &effect_system {
        let at = effect_at.or_else(|| {
            scene
                .bodies()
                .find(|(_, placement)| placement.team == squad::PLAYER_TEAM)
                .map(|(_, placement)| placement.position)
        });
        match at {
            Some(at) => {
                scene.debug_play_effect(system, at);
                eprintln!(
                    "effect={system} at {at:?}: live systems {:?}",
                    scene.debug_effect_systems()
                );
                // Один тик на тех же часах, что и кадр: без него у частиц нет ни одного шага и `FlySystem` вообще не двигается.
                scene.debug_tick_effects(clock);
                event_sprites = scene.debug_effect_sprites(clock);
                eprintln!(
                    "effect sprite groups: {:?}",
                    event_sprites
                        .iter()
                        .map(|(material, sprites)| (material.as_str(), sprites.len()))
                        .collect::<Vec<_>>()
                );
            }
            None => eprintln!("effect={system}: nowhere to put it (no player body, no at=X,Y,Z)"),
        }
    }
    let grid_overlay = show_grid.then(|| scene.grid_overlay_layers());
    if let Some(overlay) = &grid_overlay {
        eprintln!(
            "grid overlay: path={} front={} joint={} land={}",
            overlay.path.len(),
            overlay.front.len(),
            overlay.joint.len(),
            overlay.land.len()
        );
    }
    let prepared = scene.prepared();
    let camera = Camera::from_pose(
        &prepared.bounds,
        CameraPose {
            position: glam::Vec3::new(parts[0], parts[1], parts[2]),
            yaw_radians: parts[3].to_radians(),
            pitch_radians: parts[4].to_radians(),
        },
    );
    let (device, queue) = device();
    // 0.0 наблюдает ореолы (запускает их разгорание), 0.6 — за 0.5 с разгорания; всё, что вызывающий просит сверх этого, продвигает системы частиц до того момента.
    let mut clocks = vec![0.0, 0.3, 0.6];
    if clock > 0.6 {
        clocks.push(clock);
    }
    let pixels = render(
        &device,
        &queue,
        prepared,
        &camera,
        floors,
        &clocks,
        gamma,
        width,
        height,
        grid_overlay.as_ref(),
        &event_sprites,
    );

    let file = std::fs::File::create(&out).expect("create png");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("png header")
        .write_image_data(&pixels)
        .expect("png data");
    println!("wrote {} ({width}x{height})", out.display());
}
