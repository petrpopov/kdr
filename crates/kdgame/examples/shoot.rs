//! Offscreen single-frame capture at an arbitrary pose and resolution.
//!
//! The corpus capture test is fixed at 640x480 and renders a whole map list; comparing against the
//! original wants ONE frame at 800x600 -- the original's hardcoded resolution (`sub_46BCE0`) -- so
//! crops line up one-to-one with no rescaling.
//!
//! Renders several frames through one `GpuLevel` because halo sprites fade in over 0.5 s: a single
//! frame shows none of them.
//!
//! Usage:
//!   cargo run -p kdgame --example shoot --release -- <level> <x,y,z,yawDeg,pitchDeg> <out.png> \
//!       [width height] [all|ground] [gamma] [clock] [grid] [select=HEX] [cursor=HEX] [possess] \
//!       [give=SYS_NAME] [effect=SYSTEM] [at=X,Y,Z]
//!
//! The trailing `grid` flag builds and pushes the M5.3 tactical hex overlay
//! (`level/grid_pass.rs`) content for this capture directly into `GpuLevel` -- the example
//! never goes through `GameScene::render`, which is what pushes the layers in the live game
//! (since KDR-95 they are drawn ALWAYS there; no visibility gate). A dedicated `shoot_grid`
//! example used to carry this instead;
//! it was ~85% identical to this file (device setup, readback, PNG encode, pose parsing), so a
//! review folded it into one optional flag here rather than keeping two near-duplicate examples.
//!
//! `select=HEX`/`cursor=HEX`/`possess` are M5.4's own debug-capture hooks
//! (`GameScene::debug_select_by_hex`/`debug_set_cursor_hex`/`set_possess_any`) -- there is no
//! window here to click through, so this is how a reproducible screenshot of "a body selected,
//! its move zone drawn" gets made at all. `select=HEX` selects whoever stands on that hex (subject
//! to `crate::logic::squad::can_select` unless `possess` is also given); `cursor=HEX` pins the
//! `path` layer's route target the way a hovering mouse would. Either implies `grid` (there is no
//! point selecting a body without also asking to see the overlay it drives).
//!
//! `give=SYS_NAME` is M5.7's own debug flag (`crate::core::cli::LaunchOptions::give`/
//! `crate::level::scene::DebugOptions::give`) -- puts the named item in the hands of every body
//! this level already arms, so a screenshot can show off any one of the 49 shipped weapon models
//! without hunting for a campaign level that happens to carry it.
//!
//! ⭐ `effect=SYSTEM` (блок D) играет названную систему `3DEffects.txt` через тот же
//! `GameScene::play_hit_effect`, каким её играет попадание — с посадкой на землю. Точка берётся
//! из `at=X,Y,Z`, а без него — позиция первого бойца игрока. Без этого флага у капчура нет
//! способа показать боевой эффект глазами вообще: он рисует напрямую через `GpuLevel`, минуя
//! `GameScene::render`, где живая игра отдаёт спрайты рендеру каждый кадр.
//! Пример: `... h_sandbox "44,22,8,8,-20" /tmp/f.png 800 600 all 1.0 1.2 effect=ground_flame`.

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
    // Pushed once, before the first `render` call: `GpuLevel::set_grid_overlay`'s own doc --
    // `render` uploads/consumes it on its NEXT call and the pass keeps drawing it on every call
    // after that, so there is nothing to repeat here per frame.
    if let Some(overlay) = grid_overlay {
        gpu.set_grid_overlay(overlay.clone());
    }
    // ⭐ Блок D: спрайты событийных эффектов, снятые со сцены ДО того, как `prepared` забрал её
    // взаймы. Как и оверлей сетки, отправляются один раз: пул рисует их на каждом кадре, пока не
    // придёт следующий список.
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
    // The final clock value. Particles animate, so the same pose at two clocks is two different
    // frames; a measurement has to know how much of its number is that.
    let clock: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(0.6);
    // Remaining tokens can appear in any order/combination -- see this file's own module doc for
    // what each means.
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
    // `load_debug` rather than `load_from_bytes` + a separate `set_possess_any` call: `give`
    // (M5.7) has to reach `load_population` itself (`DebugOptions::give`'s own doc), which only
    // this entry point does -- and it folds `possess` in too, one fewer divergence from a real
    // `-possess-any`/`-give` session to keep in sync by hand.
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
        // A discovery aid, not required output -- `select=HEX` needs SOME hex to name, and this
        // is the cheapest way to find one that actually has a body on it without a window to
        // click through.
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
    // ⭐ Блок D: `effect=СИСТЕМА` играет названную систему `3DEffects.txt` — с посадкой на землю,
    // тем же путём, каким её играет попадание. Точку берёт `at=X,Y,Z`, а без неё — позиция первого
    // бойца игрока: без этого флага у капчура нет способа показать боевой эффект глазами вообще
    // (он рисует мимо `GameScene::render`, напрямую через `GpuLevel`).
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
                // Один тик на тех же часах, что и кадр: без него у частиц нет ни одного шага и
                // `FlySystem` вообще не двигается.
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
    // 0.0 observes the halos (starting their fade-in), 0.6 is past the 0.5 s fade; anything the
    // caller asks for beyond that advances the particle systems to that instant.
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
