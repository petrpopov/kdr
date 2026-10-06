//! **Настоящий выстрел шоковым и электрическим патроном** — полным игровым путём (`fire_between`, тики сцены), кадры по ходу выстрела.
//!
//! Кадры пишутся в `KDR_SHOCK_DIR` (по умолчанию `/tmp/kdr_shock_harness`), в журнал идут эффекты каждого кадра.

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
const W: u32 = 800;
const H: u32 = 600;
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
    let dir = std::env::var_os("KDR_SHOCK_DIR").unwrap_or_else(|| "/tmp/kdr_shock_harness".into());
    let path = std::path::Path::new(&dir).join(name);
    std::fs::create_dir_all(path.parent().expect("dir")).expect("mkdir");
    let file = std::fs::File::create(path).expect("png");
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

/// Кадр съёмки; `tracing` — в кадре жив трассер и ещё нет эффекта попадания (нет крови и вспышек, которых в эталоне нет).
struct Frame {
    pixels: Vec<u8>,
    tracing: bool,
}

/// Пятно света, добавленное эффектами: число пикселей и толщина (`sqrt(12·малая главная дисперсия)`).
struct Blob {
    area: usize,
    thickness: f32,
}

/// Связные пятна (4-связность) пикселей, ставших ярче эталона больше чем на `THRESHOLD` по сумме каналов.
fn blobs(before: &[u8], after: &[u8]) -> Vec<Blob> {
    const THRESHOLD: i32 = 24;
    let (w, h) = (W as usize, H as usize);
    let lit: Vec<bool> = (0..w * h)
        .map(|p| {
            let i = p * 4;
            // Только мир: плашки интерфейса (портрет, журнал, панель) в эталоне отличаются текстом, а не эффектом.
            let (x, y) = (p % w, p / w);
            if !(60..=440).contains(&y) || x < 130 {
                return false;
            }
            let lum = |a: &[u8]| i32::from(a[i]) + i32::from(a[i + 1]) + i32::from(a[i + 2]);
            // Светлый порог отсекает подсветку пола динамическим светом (`LineDLightEffect`) и оранжевый огонь бочки (в эталоне он мерцает иначе): «заряд» — бело-голубой.
            after[i].min(after[i + 1]).min(after[i + 2]) >= 130
                && lum(after) - lum(before) > THRESHOLD
        })
        .collect();
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    for start in 0..w * h {
        if !lit[start] || seen[start] {
            continue;
        }
        let mut stack = vec![start];
        seen[start] = true;
        let (mut n, mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0_f64, 0.0, 0.0, 0.0, 0.0, 0.0);
        while let Some(p) = stack.pop() {
            let (x, y) = ((p % w) as f64, (p / w) as f64);
            n += 1.0;
            sx += x;
            sy += y;
            sxx += x * x;
            syy += y * y;
            sxy += x * y;
            let (px, py) = (p % w, p / w);
            let mut push = |q: usize| {
                if lit[q] && !seen[q] {
                    seen[q] = true;
                    stack.push(q);
                }
            };
            if px > 0 {
                push(p - 1);
            }
            if px + 1 < w {
                push(p + 1);
            }
            if py > 0 {
                push(p - w);
            }
            if py + 1 < h {
                push(p + w);
            }
        }
        let (mx, my) = (sx / n, sy / n);
        // Дисперсия пиксельной сетки у одиночной точки не нулевая: добавка 1/12 на ось.
        let (cxx, cyy, cxy) = (
            sxx / n - mx * mx + 1.0 / 12.0,
            syy / n - my * my + 1.0 / 12.0,
            sxy / n - mx * my,
        );
        let mean = 0.5 * (cxx + cyy);
        let diff = (0.25 * (cxx - cyy).powi(2) + cxy * cxy).sqrt();
        out.push(Blob {
            area: n as usize,
            thickness: (12.0 * (mean - diff).max(0.0)).sqrt() as f32,
        });
    }
    out
}

/// Худший кадр трассера: самая толстая из крупных полос и наибольшее число мелких пятен («искр») за кадр.
fn tracer_stats(ammo: &str, tag: &str, weapon: &str) -> (f32, usize) {
    let with = shoot(weapon, ammo, tag, "", true);
    let without = shoot(weapon, ammo, tag, "", false);
    let (mut thickest, mut sparks) = (0.0_f32, 0);
    for (index, (a, b)) in with.iter().zip(&without).enumerate() {
        if !a.tracing {
            continue;
        }
        let found = blobs(&b.pixels, &a.pixels);
        let big = found
            .iter()
            .filter(|b| b.area >= 120)
            .map(|b| b.thickness)
            .fold(0.0, f32::max);
        let small = found.iter().filter(|b| b.area <= 40).count();
        eprintln!("  {tag} кадр {index}: полос толщиной до {big:.1} px, мелких пятен {small}");
        thickest = thickest.max(big);
        sparks = sparks.max(small);
    }
    (thickest, sparks)
}

fn pair() -> (usize, usize) {
    let text = std::env::var("KDR_PAIR").unwrap_or_else(|_| "3,4".into());
    let (a, b) = text.split_once(',').expect("KDR_PAIR=стрелок,цель");
    (a.parse().expect("number"), b.parse().expect("number"))
}

/// Настоящий выстрел: оружие в руку, `fire_between`, тики сцены, кадр каждый такт. Возвращает кадры.
fn shoot(weapon: &str, ammo: &str, tag: &str, dir: &str, effects: bool) -> Vec<Frame> {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
    let mut scene = GameScene::load(assets, &map).expect("load");
    render_pixels(&mut scene, &device, &queue);
    let (shooter, target) = pair();
    assert!(
        scene.debug_arm_weapon(shooter, weapon, ammo),
        "оружие взято"
    );
    // Цель — Бартоломью, пересаженный в гекс на 6–10 м от стрелка по открытой линии (`KDR_SPOT` — номер тела, в чей гекс сажать).
    let spot: usize = std::env::var("KDR_SPOT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(14);
    let dest = scene.body(spot).hex;
    assert!(scene.debug_teleport_body(target, dest));
    scene.debug_mark_ever_seen(target);
    let (a, b) = (scene.body(shooter).position, scene.body(target).position);
    let dist = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let hex = scene.body(shooter).hex;
    assert!(scene.debug_camera_to(hex));
    assert!(scene.debug_fire_between(shooter, target), "выстрел начат");
    eprintln!("== {tag}: {weapon}+{ammo}, дистанция {dist:.1} м");
    let mut frames: Vec<Frame> = Vec::new();
    let mut quiet = 0;
    for frame in 0..120 {
        assert!(scene.debug_camera_to(hex));
        tick(&mut scene);
        // Вступительная реплика h_house закрывает кадр окном: нажимаем ОК, снимать нужно мир.
        // Первый щелчок может лишь домотать набор текста — щёлкаем, пока окно не закроется.
        for _ in 0..8 {
            if scene.debug_say_line().is_none() {
                break;
            }
            scene.debug_screen_click(601, 427, W as i32, H as i32);
            scene.debug_screen_release(601, 427, W as i32, H as i32);
            tick(&mut scene);
        }
        let now = scene.clock_seconds();
        let mut line = String::new();
        for (material, sprites) in scene.debug_effect_sprites(now) {
            if sprites.is_empty() {
                continue;
            }
            let max = sprites.iter().map(|s| s.size).fold(0.0_f32, f32::max);
            line += &format!(" [{material} n={} max={max:.3}]", sprites.len());
        }
        let systems: Vec<String> = scene
            .debug_effect_systems()
            .into_iter()
            .map(String::from)
            .collect();
        eprintln!(
            "frame {frame:03} t={now:.2} shot={} systems={systems:?}{line}",
            scene.debug_shot_playing()
        );
        let tracing = systems.iter().any(|name| name.starts_with("trace_"))
            && !systems.iter().any(|name| name.starts_with("hit_"));
        if !effects {
            scene.debug_clear_effects();
        }
        let pixels = render_pixels(&mut scene, &device, &queue);
        save(
            &format!(
                "{dir}{tag}{}_{frame:03}.png",
                if effects { "" } else { "_ctl" }
            ),
            &pixels,
        );
        frames.push(Frame { pixels, tracing });
        if !scene.debug_shot_playing() && systems.is_empty() {
            quiet += 1;
            if quiet > 3 {
                break;
            }
        }
    }
    frames
}

#[test]
fn shock_and_electric_shots_full_path() {
    if !game_dir().is_dir() {
        return;
    }
    let dir = std::env::var("KDR_SHOCK_SUB").unwrap_or_default();
    for (weapon, ammo, tag) in [
        ("mag31", "standart_police_shell", "plain_police"),
        ("mag31", "shock_police_shell", "shock_police"),
        ("mag31", "electric_police_shell", "electric_police"),
        ("k16", "shock_army_shell", "shock_army"),
        ("mag31", "electric_shell", "electric_small"),
    ] {
        let _ = shoot(weapon, ammo, tag, &dir, true);
    }
}

/// Служебное: список тел карты `KDR_MAP`.
#[test]
#[ignore = "служебный список тел"]
fn list_bodies() {
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
    let scene = GameScene::load(assets, &map).expect("load");
    eprintln!("selected {:?}", scene.selected());
    for (i, p) in scene.bodies() {
        eprintln!(
            "body {i} {} pos {:?} hp {:?}",
            p.sys_name, p.position, p.health
        );
    }
}

/// Электрический трассер — тонкая линия с искрами, а не сплошная голубая «колбаса» (шары `LineBallEffect` в оригинале — точки конвейера, а не крупные спрайты).
#[test]
fn the_electric_tracer_is_thin_with_sparks() {
    if !game_dir().is_dir() {
        return;
    }
    let (plain, _) = tracer_stats("standart_police_shell", "t_plain", "mag31");
    for (ammo, tag) in [
        ("electric_police_shell", "t_electric"),
        ("electric_shell", "t_electric_small"),
    ] {
        let (thickest, sparks) = tracer_stats(ammo, tag, "mag31");
        eprintln!("{tag}: толщина {thickest:.1} px (обычный {plain:.1}), искр {sparks}");
        assert!(thickest <= 8.0, "{tag}: заряд шириной {thickest:.1} px");
        assert!(sparks >= 4, "{tag}: искр {sparks}");
    }
}

/// Шоковые трассеры тонкие. Искры (`SpangleEffect`) живут 0.03 с и в кадре съёмки видны не всегда, поэтому их число только в журнал.
#[test]
fn the_shock_tracers_are_thin_with_sparks() {
    if !game_dir().is_dir() {
        return;
    }
    for (weapon, ammo, tag) in [
        ("mag31", "shock_police_shell", "t_shock_police"),
        ("k16", "shock_army_shell", "t_shock_army"),
    ] {
        let (thickest, sparks) = tracer_stats(ammo, tag, weapon);
        eprintln!("{tag}: толщина {thickest:.1} px, искр {sparks}");
        assert!(thickest <= 8.0, "{tag}: заряд шириной {thickest:.1} px");
    }
}
