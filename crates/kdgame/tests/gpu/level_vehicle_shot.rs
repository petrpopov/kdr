//! **Выстрел техники на настоящих кадрах** — клип `Shoot`/`ShootRecoil` меняет позу машины, а трассер из строки `tech.txt` рисуется.
//!
//! ⛔ Причина: владелец вживую видел дрона и паука стреляющими «стоя»: клип был заказан логикой (`ClipOrder`), но до рендера не доходил или не менял позу, а трассер у машины не заводился вовсе (`ShotLoadout::trace_effect` брал его только у патрона).
//! Кадр пишется в PNG, если задан `KDR_CAPTURE_DIR`.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;
use std::time::Duration;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const W: u32 = 640;
const H: u32 = 480;
const DT: f32 = 1.0 / 30.0;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn render_pixels(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("vshot-color"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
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
    {
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: W,
            height: H,
            scale_factor: 1.0,
        };
        scene.render(&mut ctx, &mut frame);
    }
    let padded = (W * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("vshot-readback"),
        size: u64::from(padded) * u64::from(H),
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
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::Maintain::Wait);
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::new();
    for row in 0..H {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (W * 4) as usize]);
    }
    pixels
}

fn save(name: &str, pixels: &[u8]) {
    let Some(dir) = std::env::var_os("KDR_CAPTURE_DIR") else {
        return;
    };
    let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
    let mut encoder = png::Encoder::new(file, W, H);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("header")
        .write_image_data(pixels)
        .expect("data");
}

fn tick(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_secs_f32(DT), &mut ctx);
}

/// Сколько пикселей центральной области (машина под камерой) разошлись между двумя кадрами.
fn centre_difference(a: &[u8], b: &[u8]) -> usize {
    let (x0, x1, y0, y1) = (W / 2 - 120, W / 2 + 120, H / 2 - 120, H / 2 + 120);
    let mut differing = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * W + x) * 4) as usize;
            let delta: i32 = (0..3)
                .map(|c| (i32::from(a[i + c]) - i32::from(b[i + c])).abs())
                .sum();
            if delta > 24 {
                differing += 1;
            }
        }
    }
    differing
}

/// Кадры `FRAMES` тактов подряд; с `fire` на третьем такте машина стреляет в пустую точку перед собой (без цели: на кадре только поза машины и трассер).
/// Тело, по которому машина стреляет и пуля вылетает (линия огня чиста): у остальных первая пуля упирается в стену и очередь рвётся. Ищется на отдельной загрузке, чтобы не сдвигать часы прогонов.
fn open_target(level: &str, tech: &str) -> Option<usize> {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, level).ok()?;
    render_pixels(&mut scene, &device, &queue);
    let machine = scene
        .bodies()
        .find(|(_, p)| p.sys_name == tech && p.health.is_some())
        .map(|(i, _)| i)?;
    let targets: Vec<usize> = scene
        .bodies()
        .filter(|(i, p)| *i != machine && !p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    for target in targets {
        scene.body_mut(machine).current_mp = Some(500);
        if scene.debug_fire_between(machine, target)
            && scene
                .debug_finish_shot()
                .iter()
                .any(|(_, action)| *action == kdgame::model::species::Action::ShootRecoil)
        {
            return Some(target);
        }
    }
    None
}

fn run(
    level: &str,
    tech: &str,
    fire: bool,
    with_tracer: bool,
    by_body: bool,
) -> Option<(Vec<Vec<u8>>, String)> {
    let open = if by_body {
        Some(open_target(level, tech)?)
    } else {
        None
    };
    const FRAMES: usize = 60;
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, level).ok()?;
    render_pixels(&mut scene, &device, &queue);
    let machine = scene
        .bodies()
        .find(|(_, p)| p.sys_name == tech && p.health.is_some())
        .map(|(i, _)| i)?;
    let hex = scene.body(machine).hex;
    assert!(scene.debug_camera_to(hex));
    scene.debug_zoom_camera(6.0);
    // Враг вне поля зрения отряда не рисуется (туман войны): снимать нечего.
    scene.debug_mark_ever_seen(machine);
    if !with_tracer {
        scene.body_mut(machine).tech_trace_effect.clear();
    }
    scene.body_mut(machine).current_mp = Some(500);
    let at = scene.body(machine).position;
    let facing = scene.body(machine).facing_degrees.to_radians();
    let aim = [
        at[0] + 4.0 * facing.cos(),
        at[1] + 4.0 * facing.sin(),
        at[2] + 1.0,
    ];
    let mut frames = Vec::new();
    let mut fired = false;
    for frame in 0..FRAMES {
        // Камера держится на машине каждый такт: сцена сама её уводит (фокус отряда).
        assert!(scene.debug_camera_to(hex));
        if fire && frame == 2 {
            fired = if by_body {
                scene.debug_fire_between(machine, open.expect("цель найдена"))
            } else {
                scene.debug_shoot_at_point(machine, aim)
            };
        }
        tick(&mut scene);
        if fire {
            let now = scene.clock_seconds();
            let sprites: usize = scene
                .debug_effect_sprites(now)
                .iter()
                .map(|(_, v)| v.len())
                .sum();
            eprintln!(
                "frame {frame}: clock {now:.2} shot={} systems={:?} sprites={sprites}",
                scene.debug_shot_playing(),
                scene.debug_effect_systems()
            );
        }
        frames.push(render_pixels(&mut scene, &device, &queue));
    }
    if fire {
        assert!(fired, "{tech} не смог выстрелить в точку {aim:?}");
    }
    Some((frames, format!("{level}/{tech}")))
}

fn clip_plays(level: &str, tech: &str) {
    let Some((idle_a, _)) = run(level, tech, false, false, false) else {
        eprintln!("skip: no {tech} on {level}");
        return;
    };
    let (idle_b, _) = run(level, tech, false, false, false).expect("тот же уровень");
    let (shot, name) = run(level, tech, true, false, false).expect("тот же уровень");
    // Контроль: два прогона без выстрела совпадают кадр в кадр (анимация покоя детерминирована), значит различие ниже — от клипа выстрела.
    let control: usize = (0..idle_a.len())
        .map(|i| centre_difference(&idle_a[i], &idle_b[i]))
        .max()
        .unwrap_or(0);
    let worst: usize = (3..idle_a.len())
        .map(|i| centre_difference(&idle_a[i], &shot[i]))
        .max()
        .unwrap_or(0);
    let widest = (3..idle_a.len())
        .max_by_key(|&i| centre_difference(&idle_a[i], &shot[i]))
        .unwrap_or(3);
    save(&format!("vehicle_shot_{tech}_idle.png"), &idle_a[widest]);
    save(&format!("vehicle_shot_{tech}_shot.png"), &shot[widest]);
    eprintln!("{name}: контроль {control} px, выстрел {worst} px (кадр {widest})");
    assert!(
        worst > control + 150,
        "{name}: клип выстрела не изменил позу машины (контроль {control} px, выстрел {worst} px)"
    );
}

/// Дрон: клип `drone_shoot`/`drone_shootrec` играет на кадрах, поза отличается от покоя.
#[test]
fn a_patrol_drone_plays_its_shoot_clip_on_screen() {
    clip_plays("redhot", "patrol_drone");
}

/// Паук: клип `cyber_spider_shoot` играет на кадрах.
#[test]
fn a_cyber_spider_plays_its_shoot_clip_on_screen() {
    clip_plays("cityhall", "cyber_spider");
}

/// Трассер машины рисуется: кадр с трассером ярче кадра без него (той же позы клипа).
fn tracer_draws(level: &str, tech: &str) {
    let Some((without, _)) = run(level, tech, true, false, true) else {
        eprintln!("skip: no {tech} on {level}");
        return;
    };
    let (with, name) = run(level, tech, true, true, true).expect("тот же уровень");
    let widest = (3..with.len())
        .max_by_key(|&i| centre_difference(&without[i], &with[i]))
        .unwrap_or(3);
    let worst = centre_difference(&without[widest], &with[widest]);
    save(&format!("vehicle_tracer_{tech}.png"), &with[widest]);
    let timeline: Vec<usize> = (0..with.len())
        .map(|i| centre_difference(&without[i], &with[i]))
        .collect();
    eprintln!("{name}: разница по кадрам {timeline:?}");
    for frame in [12, 16, 20, 24] {
        save(&format!("vehicle_tracer_{tech}_{frame}.png"), &with[frame]);
    }
    eprintln!("{name}: трассер добавил {worst} px (кадр {widest})");
    assert!(
        worst > 60,
        "{name}: трассер машины не нарисован ({worst} px)"
    );
}

#[test]
fn a_patrol_drone_draws_its_lightning_tracer() {
    tracer_draws("redhot", "patrol_drone");
}

#[test]
fn a_cyber_spider_draws_its_orange_tracer() {
    tracer_draws("cityhall", "cyber_spider");
}
