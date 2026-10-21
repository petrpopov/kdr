//! **Спрайты ранения и взрыва на настоящей карте** — размер относительно тела и прозрачные края.
//!
//! Кадр пишется в PNG, если задан `KDR_CAPTURE_DIR`.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use kdgame::testkit::gpu::{self, Target};
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::level::scene::GameScene;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
pub(super) const W: u32 = 960;
pub(super) const H: u32 = 540;

pub(super) fn render_pixels(
    scene: &mut GameScene,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Vec<u8> {
    gpu::render_pixels(scene, device, queue, Target::new(W, H, FORMAT))
}

pub(super) fn save(name: &str, pixels: &[u8]) {
    let Some(dir) = std::env::var_os("KDR_CAPTURE_DIR") else {
        return;
    };
    let path = std::path::Path::new(&dir).join(name);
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

/// Сцена и позиция выбранного тела.
fn setup(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(GameScene, [f32; 3])> {
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
    let mut scene = GameScene::load(assets, &map).ok()?;
    render_pixels(&mut scene, device, queue);
    let body = scene.selected().or_else(|| scene.body_numbers().next())?;
    let at = scene.body(body).position;
    Some((scene, at))
}

fn advance(scene: &mut GameScene, seconds: f32) {
    let now = scene.clock_seconds();
    scene.set_clock_seconds(now + seconds);
}

#[test]
fn capture_wound_and_explosion_sprites() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        panic!("no scene");
    };
    let hex = scene
        .body(
            scene
                .selected()
                .or_else(|| scene.body_numbers().next())
                .unwrap(),
        )
        .hex;
    assert!(scene.debug_camera_to(hex));
    let shot = [at[0], at[1] - 0.3, at[2] + 1.2];
    let victim = [at[0] + 1.0, at[1], at[2]];
    for system in ["hit_small_blood", "hit_large_blood"] {
        scene.debug_play_body_hit_effect(system, shot, victim);
    }
    advance(&mut scene, 0.2);
    let pixels = render_pixels(&mut scene, &device, &queue);
    save("wound.png", &pixels);
    // Рост персонажа ~1.8 м: ни один спрайт ранения не крупнее человека, и ни один не режет текстуру на полоски/четверти.
    let scale = kdgame::level::particles::SPRITE_SCALE;
    let sprites = scene.debug_effect_sprites(scene.clock_seconds());
    assert!(!sprites.is_empty(), "ранение породило спрайты");
    for (material, group) in &sprites {
        for sprite in group {
            assert!(
                sprite.size * scale * 2.0 < 1.8,
                "{material}: спрайт {:.2} м шире человека",
                sprite.size * scale * 2.0
            );
            assert_eq!(
                sprite.uv,
                [0.0, 0.0, 1.0, 1.0],
                "{material}: кадр на всю текстуру"
            );
        }
    }
}

/// Искры попадания: каждый квад хвоста — тысячные доли метра (`(LifeTime - 0.8 t) * SizeBegin`), а не прежние 0.02 с яркими краями полоски.
#[test]
fn hit_sparks_are_tiny_full_texture_quads() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        panic!("no scene");
    };
    let shot = [at[0], at[1] - 0.3, at[2] + 1.2];
    let wall = [at[0] + 1.0, at[1], at[2] + 1.2];
    scene.debug_play_body_hit_effect("hit_small_sparks", shot, wall);
    advance(&mut scene, 0.1);
    let scale = kdgame::level::particles::SPRITE_SCALE;
    let sprites = scene.debug_effect_sprites(scene.clock_seconds());
    let spark = sprites
        .iter()
        .find(|(material, _)| material == "hit_spark")
        .expect("искры попадания рисуются материалом hit_spark");
    assert!(!spark.1.is_empty());
    for sprite in &spark.1 {
        assert!(
            sprite.size * scale * 2.0 < 0.05,
            "искра крупнее 5 см: {sprite:?}"
        );
        assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
    }
}

#[test]
fn capture_explosion_sprites() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        panic!("no scene");
    };
    let hex = scene
        .body(
            scene
                .selected()
                .or_else(|| scene.body_numbers().next())
                .unwrap(),
        )
        .hex;
    assert!(scene.debug_camera_to(hex));
    let point = [at[0] + 1.0, at[1], at[2]];
    let system = std::env::var("KDR_EFFECT").unwrap_or_else(|_| "hit_small_g_explosion".into());
    // `KDR_YOLO_FX=1` — снять тот же кадр в режиме YOLO «современные взрывы».
    let modern = std::env::var_os("KDR_YOLO_FX").is_some();
    kdgame::core::yolo::set_thread_flag(
        kdgame::core::config::YOLO_MODERN_EXPLOSIONS_KEY,
        Some(modern),
    );
    // `KDR_REPEAT=N` — N взрывов в одной точке (очередь battlemaster: `quality 4`).
    let repeat: usize = std::env::var("KDR_REPEAT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    for _ in 0..repeat {
        scene.debug_play_effect(&system, point);
    }
    let dts: Vec<f32> = std::env::var("KDR_DTS")
        .map(|v| v.split(',').map(|x| x.parse().unwrap()).collect())
        .unwrap_or_else(|_| vec![0.15, 0.3, 0.6]);
    for (i, dt) in dts.into_iter().enumerate() {
        advance(&mut scene, dt);
        let pixels = render_pixels(&mut scene, &device, &queue);
        save(&format!("explosion{i}.png"), &pixels);
        for (material, sprites) in scene.debug_effect_sprites(scene.clock_seconds()) {
            let max = sprites.iter().map(|s| s.size).fold(0.0_f32, f32::max);
            let color = sprites.first().map(|s| s.color);
            eprintln!(
                "t{i} {material}: n={} max_size={max:.3} color0={color:?}",
                sprites.len()
            );
        }
    }
    eprintln!("live: {:?}", scene.debug_effect_systems());
}

/// Доля почти белых пикселей кадра (все каналы >= 245).
fn white_fraction(pixels: &[u8]) -> f32 {
    let white = pixels
        .chunks_exact(4)
        .filter(|p| p[0] >= 245 && p[1] >= 245 && p[2] >= 245)
        .count();
    white as f32 / (pixels.len() / 4) as f32
}

/// Попадание в щит (`hit_shield`) — мелкая вспышка из сотни крошечных ячеек (`ShieldEffect`: полуразмер ячейки 0.02, `sub_4ED8A0`), а не сплошной белый купол: с размером 1.0 двести сорок билбордов по метру заливали экран белым.
#[test]
fn shield_hit_is_small_cells_not_a_solid_white_dome() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        panic!("no scene");
    };
    let hex = scene
        .body(
            scene
                .selected()
                .or_else(|| scene.body_numbers().next())
                .unwrap(),
        )
        .hex;
    assert!(scene.debug_camera_to(hex));
    let baseline = white_fraction(&render_pixels(&mut scene, &device, &queue));
    let point = [at[0] + 1.0, at[1], at[2]];
    scene.debug_play_effect("hit_shield", point);
    let scale = kdgame::level::particles::SPRITE_SCALE;
    let mut cells_seen = 0;
    for dt in [0.05, 0.1, 0.2] {
        advance(&mut scene, dt);
        scene.debug_tick_effects(scene.clock_seconds());
        let pixels = render_pixels(&mut scene, &device, &queue);
        save("shield.png", &pixels);
        for (material, sprites) in scene.debug_effect_sprites(scene.clock_seconds()) {
            if material != "hit_flash" {
                continue;
            }
            cells_seen += sprites.len();
            for sprite in &sprites {
                assert!(
                    sprite.size * scale * 2.0 < 0.2,
                    "ячейка щита шире 20 см: {}",
                    sprite.size * scale * 2.0
                );
            }
        }
        let extra = white_fraction(&pixels) - baseline;
        assert!(
            extra < 0.003,
            "щит залил кадр белым: +{:.2}% пикселей",
            extra * 100.0
        );
    }
    assert!(cells_seen > 0, "ячейки щита рисуются (материал hit_flash)");
}

#[derive(Clone, Copy)]
enum BorderMode {
    Alpha,
    AlphaAdditive,
    Additive,
}

/// Видимость края текстуры под её смешиванием: ненулевой край — ровная рамка на всю сторону спрайта. Меряется по видимому вкладу: для `blend`/`src_alpha one` — альфа края, для `add`/`inv_dst_color one` — яркость края.
fn border_visibility(rgba: &[u8], width: usize, height: usize, mode: BorderMode) -> f32 {
    let mut worst = 0.0_f32;
    let mut probe = |x: usize, y: usize| {
        let p = &rgba[(y * width + x) * 4..][..4];
        let luma = f32::from(p[0].max(p[1]).max(p[2])) / 255.0;
        let alpha = f32::from(p[3]) / 255.0;
        let visible = match mode {
            // `blend`: край заливает фон цветом текстуры с весом альфы.
            BorderMode::Alpha => alpha,
            // `src_alpha one`: прибавляется цвет × альфа.
            BorderMode::AlphaAdditive => alpha * luma,
            // `add` / `inv_dst_color one` (у устройства `INVSRCCOLOR ONE`, имена движок путает): прибавляется цвет.
            BorderMode::Additive => luma,
        };
        worst = worst.max(visible);
    };
    for x in 0..width {
        probe(x, 0);
        probe(x, height - 1);
    }
    for y in 0..height {
        probe(0, y);
        probe(width - 1, y);
    }
    worst
}

/// Взрыв гранаты: у каждого материала его спрайтов край текстуры (после правил `rgbGen`/`alphaGen`/`blendfunc`) почти невидим, а UV остаются внутри кадра атласа — то есть квад не рисует рамку прямыми резкими краями. Прямые края ОТ ГЛУБИНЫ (спрайт режется землёй и стеной, как у оригинала: ZENABLE, ZFUNC = LESSEQUAL, ZWRITE выключен) сюда не входят.
#[test]
fn grenade_explosion_sprites_have_no_visible_quad_border() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        panic!("no scene");
    };
    let hex = scene
        .body(
            scene
                .selected()
                .or_else(|| scene.body_numbers().next())
                .unwrap(),
        )
        .hex;
    assert!(scene.debug_camera_to(hex));
    scene.debug_play_effect("hit_small_g_explosion", [at[0] + 1.0, at[1], at[2]]);
    advance(&mut scene, 0.3);
    scene.debug_tick_effects(scene.clock_seconds());
    let pixels = render_pixels(&mut scene, &device, &queue);
    save("grenade.png", &pixels);

    let assets = Assets::new(game_dir());
    let shader_bytes = assets
        .environment_shader_bytes("shaders.sys/effects.shader")
        .expect("effects.shader");
    let shader = kdgame::level::shader::ShaderFile::parse_bytes(&shader_bytes).expect("parse");
    let sprites = scene.debug_effect_sprites(scene.clock_seconds());
    assert!(!sprites.is_empty(), "взрыв породил спрайты");
    for (material, group) in &sprites {
        for sprite in group {
            if matches!(
                sprite.orientation,
                kdgame::level::particles::SpriteOrientation::Billboard
            ) {
                let [u0, v0, u1, v1] = sprite.uv;
                assert!(
                    (0.0..=1.0).contains(&u0) && (0.0..=1.0).contains(&v0),
                    "{material}: UV вне кадра"
                );
                assert!(u1 <= 1.0 && v1 <= 1.0, "{material}: UV вне кадра");
            }
        }
        let Some(definition) = shader.definition(material) else {
            continue;
        };
        let Some(base) = definition.base_material() else {
            continue;
        };
        let texture = assets.texture_rgba(&base.texture).expect("texture");
        let state = definition.material_state();
        let mode = match state.blend {
            kdgame::level::shader::BlendMode::Blend {
                source: kdgame::level::shader::BlendFactor::SrcAlpha,
                destination: kdgame::level::shader::BlendFactor::One,
            } => BorderMode::AlphaAdditive,
            kdgame::level::shader::BlendMode::Blend {
                source: kdgame::level::shader::BlendFactor::SrcAlpha,
                ..
            } => BorderMode::Alpha,
            _ => BorderMode::Additive,
        };
        let border = border_visibility(
            &texture.rgba,
            texture.width as usize,
            texture.height as usize,
            mode,
        );
        assert!(
            border < 0.08,
            "{material}: край текстуры виден на {:.0}% — прямая рамка у квада",
            border * 100.0
        );
    }
}

/// Сыграть попадание в тело (`blood`: 0 — без крови повреждателя, 1 — фонтаны, 2 — куски), прогнать часы и вернуть спрайты по материалам.
fn play_wound(
    blood: u8,
    steps: &[f32],
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    capture: &str,
) -> Option<Vec<(String, Vec<kdgame::level::particles::ParticleSprite>)>> {
    let (mut scene, at) = setup(device, queue)?;
    let body = scene.selected().or_else(|| scene.body_numbers().next())?;
    let hex = scene.body(body).hex;
    assert!(scene.debug_camera_to(hex));
    scene.debug_zoom_camera(6.0);
    let hit = [at[0] + 0.3, at[1] - 0.4, at[2] + 1.2];
    scene.debug_bullet_impact_effects(body, hit, "hit_small_sparks", blood);
    for (i, dt) in steps.iter().enumerate() {
        advance(&mut scene, *dt);
        scene.debug_tick_effects(scene.clock_seconds());
        let pixels = render_pixels(&mut scene, device, queue);
        save(&format!("{capture}{i}.png"), &pixels);
    }
    Some(scene.debug_effect_sprites(scene.clock_seconds()))
}

/// Обычное попадание: только искры патрона и декаль, ни мяса, ни крови повреждателя; искра тоньше 5 см. Кадры пишутся в `wound_plain*.png`.
#[test]
fn an_ordinary_bullet_hit_throws_sparks_and_no_meat() {
    let (device, queue) = test_device();
    let Some(sprites) = play_wound(0, &[0.05, 0.1], &device, &queue, "wound_plain") else {
        panic!("no scene");
    };
    let materials: Vec<&str> = sprites.iter().map(|(m, _)| m.as_str()).collect();
    assert!(materials.contains(&"hit_spark"), "{materials:?}");
    assert!(
        !materials.contains(&"fresh_meat") && !materials.contains(&"hit_blood2"),
        "кровь повреждателя не зовётся без урона: {materials:?}"
    );
    let scale = kdgame::level::particles::SPRITE_SCALE;
    for sprite in &sprites.iter().find(|(m, _)| m == "hit_spark").unwrap().1 {
        assert!(sprite.size * scale * 2.0 < 0.05, "{sprite:?}");
    }
}

/// Тяжёлое попадание: два фонтана `hit_blood` (24 капли), кадр на всю текстуру, ни одна капля не крупнее человека; мяса нет.
#[test]
fn a_heavy_bullet_hit_sprays_blood_fountains_and_no_meat() {
    let (device, queue) = test_device();
    let Some(sprites) = play_wound(1, &[0.1], &device, &queue, "wound_blood") else {
        panic!("no scene");
    };
    assert!(!sprites.iter().any(|(m, _)| m == "fresh_meat"));
    let blood = &sprites
        .iter()
        .find(|(m, _)| m == "hit_blood2")
        .expect("фонтаны рисуются")
        .1;
    assert_eq!(blood.len(), 24, "два фонтана по 12 капель");
    let scale = kdgame::level::particles::SPRITE_SCALE;
    for sprite in blood {
        assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
        assert!(sprite.size * scale * 2.0 < 1.8, "{sprite:?}");
    }
}

/// Смерть с разрывом: куски разлетаются по путям, капли берут четверть текстуры 2x2 и мелки (до 0.1 в единицах размера); фонтанов нет. Кадры — `wound_gibs*.png`.
#[test]
fn a_torn_apart_body_throws_gibs_with_a_blood_trail() {
    let (device, queue) = test_device();
    let Some(sprites) = play_wound(2, &[0.2, 0.2, 0.2, 0.2], &device, &queue, "wound_gibs") else {
        panic!("no scene");
    };
    assert!(!sprites.iter().any(|(m, _)| m == "hit_blood2"));
    let meat = &sprites
        .iter()
        .find(|(m, _)| m == "fresh_meat")
        .expect("след рисуется")
        .1;
    assert!(!meat.is_empty());
    for sprite in meat {
        assert!(
            (sprite.uv[2] - sprite.uv[0] - 0.5).abs() < 1e-6,
            "{sprite:?}"
        );
        assert!(
            (sprite.uv[3] - sprite.uv[1] - 0.5).abs() < 1e-6,
            "{sprite:?}"
        );
        assert!(sprite.size <= 0.1 + 1e-6, "{sprite:?}");
    }
}

/// Доля «огненных» пикселей кадра: красный заметно выше синего, яркий, но не белый.
fn orange_fraction(pixels: &[u8]) -> f32 {
    let orange = pixels
        .chunks_exact(4)
        .filter(|p| p[0] >= 180 && i32::from(p[0]) - i32::from(p[2]) >= 90 && p[2] < 200)
        .count();
    orange as f32 / (pixels.len() / 4) as f32
}

/// YOLO «современные взрывы» (`port.yolo.modern_explosions`): очередь из четырёх попаданий «Бога войны» (`hit_medium_g_explosion_fire`, `quality 4`) в одну точку. В режиме оригинала дым (`src·(1 − src)` на спрайт, двадцать спрайтов) и вспышки заливают пятно белым; с галкой белого заметно меньше, а огня (оранжевого) не меньше. Кадр с галкой проходит проверку wgpu: буферы эффектов, глубина сцены на чтение и семплирование той же глубины в одном проходе.
#[test]
fn modern_explosions_keep_the_fire_orange_and_the_smoke_off_white() {
    let (device, queue) = test_device();
    let shoot = |modern: bool| {
        kdgame::core::yolo::set_thread_flag(
            kdgame::core::config::YOLO_MODERN_EXPLOSIONS_KEY,
            Some(modern),
        );
        let (mut scene, at) = setup(&device, &queue).expect("сцена");
        let hex = scene
            .body(
                scene
                    .selected()
                    .or_else(|| scene.body_numbers().next())
                    .unwrap(),
            )
            .hex;
        assert!(scene.debug_camera_to(hex));
        let point = [at[0] + 1.0, at[1], at[2]];
        for _ in 0..4 {
            scene.debug_play_effect("hit_medium_g_explosion_fire", point);
        }
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let frames: Vec<Vec<u8>> = [0.15, 0.45]
            .into_iter()
            .map(|dt| {
                advance(&mut scene, dt);
                render_pixels(&mut scene, &device, &queue)
            })
            .collect();
        let error = pollster::block_on(device.pop_error_scope());
        assert!(error.is_none(), "modern={modern}: {error:?}");
        frames
    };
    let original = shoot(false);
    let modern = shoot(true);
    kdgame::core::yolo::set_thread_flag(kdgame::core::config::YOLO_MODERN_EXPLOSIONS_KEY, None);
    save("modern_original.png", &original[1]);
    save("modern_yolo.png", &modern[1]);
    let white = |frames: &[Vec<u8>]| white_fraction(&frames[1]);
    assert!(
        white(&modern) < white(&original) * 0.5,
        "белого с галкой {} против {} без неё",
        white(&modern),
        white(&original)
    );
    assert!(
        orange_fraction(&modern[0]) >= orange_fraction(&original[0]),
        "огонь не пропал: оранжевого {} с галкой против {} без неё",
        orange_fraction(&modern[0]),
        orange_fraction(&original[0])
    );
}
