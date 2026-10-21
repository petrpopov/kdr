//! Character shadows (`kdgame::level::shadow_pass`): does a real level's population get exactly
//! one shadow quad per body, is each quad's alpha the fixed `SHADOW_ALPHA`, and does a real
//! character's own mesh+clip measure the silhouette size `ShadowPass` reports.
//!
//! Skips silently when the shipped corpus is not mounted or no wgpu adapter exists -- the same
//! convention `level_character.rs` uses, since this is the same kind of real-device gate.

use crate::common::gpu::test_device;
use crate::common::{game_dir, maps_dir};
use std::fs;
use std::rc::Rc;
use std::sync::Arc;

use kdgame::data::Assets;
use kdgame::level::assets::DecodedTexture;
use kdgame::level::assets::LevelAssets;
use kdgame::level::gpu::{GpuLevel, PreparedLevel};
use kdgame::level::scene::GameScene;
use kdgame::level::shader::BlendMode;
use kdgame::level::shadow_pass::{
    light_basis, ShadowPass, ShadowPassSetup, LIGHT_DIR, SHADOW_ALPHA, SILHOUETTE_EDGE,
};
use kdgame::level::skin_pass::{
    SkinInstanceSetup, SkinKindSetup, SkinMaterialSetup, SkinPass, SkinPassSetup,
};
use kdgame::model::skin_mesh::DeformedMesh;
use skin_ui::scene::GpuFrame;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn test_camera_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// Builds the two passes a whole real population's shadows need -- the same pair, wired the same
/// way round, `GpuLevel::create` builds for a live frame. Every piece is textured with the same
/// checkerboard placeholder: nothing here looks at a body's colours, only at its silhouette.
fn population_passes<'a>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    camera_layout: &wgpu::BindGroupLayout,
    prepared: &'a PreparedLevel,
    texture: &'a DecodedTexture,
) -> (SkinPass, ShadowPass) {
    let kinds: Vec<SkinKindSetup<'a>> = prepared
        .character_kinds
        .iter()
        .map(|kind| SkinKindSetup {
            mesh: Arc::clone(&kind.mesh),
            materials: kind
                .mesh
                .pieces()
                .iter()
                .map(|piece| SkinMaterialSetup {
                    name: &piece.material,
                    texture,
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                })
                .collect(),
        })
        .collect();
    let instances: Vec<SkinInstanceSetup> = prepared
        .characters
        .iter()
        .map(|character| SkinInstanceSetup {
            kind: character.kind,
            clip_pool: Arc::clone(&character.clip_pool),
            position: character.position,
            facing_degrees: character.facing_degrees,
            rng_seed: character.rng_seed,
        })
        .collect();
    let skin_pass = SkinPass::create(
        device,
        queue,
        SkinPassSetup {
            camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );
    let shadows = ShadowPass::create(
        device,
        queue,
        ShadowPassSetup {
            camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        prepared
            .characters
            .iter()
            .map(|character| character.position)
            .collect(),
        0.1,
    );
    (skin_pass, shadows)
}

/// A real level's whole population, through a real [`GpuLevel`]: the shadow pass must draw
/// exactly one quad per placed body, neither more (a stray extra instance) nor fewer (a body
/// silently dropped between `PreparedLevel::characters` and `ShadowPass`).
#[test]
fn h_house_shadow_count_matches_the_placed_population() {
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    assert!(
        !prepared.characters.is_empty(),
        "h_house's spawn table places bodies at phase 0"
    );
    assert!(
        prepared.shadow_material.is_some(),
        "h_house's population must resolve `person_complex_shadow` on a real install"
    );

    let (device, queue) = test_device();
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level-shadows-color"),
        size: wgpu::Extent3d {
            width: 64,
            height: 64,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let frame = GpuFrame {
        device: &device,
        queue: &queue,
        encoder: &mut encoder,
        color: &view,
        format: FORMAT,
        width: 64,
        height: 64,
        scale_factor: 1.0,
    };
    let gpu = GpuLevel::create(&frame, prepared).expect("create GPU level");
    let (body_count, ..) = gpu
        .character_stats()
        .expect("a level with a placed population reports character stats");
    let shadow_count = gpu
        .shadow_stats()
        .expect("a level with a resolved shadow material reports shadow stats");
    assert_eq!(
        shadow_count, body_count,
        "every placed body must have exactly one shadow quad"
    );
}

/// The half-extents [`ShadowPass`] measures for a REAL character's mesh, deformed by a REAL clip
/// off the shipped corpus, at an identity placement this test controls directly (so the expected
/// value can be recomputed independently without replaying the level's own spawn RNG or its body's
/// real world placement/rotation -- neither of which affects the measured SIZE, only where the
/// resulting quad sits, module doc's translation-invariance point).
#[test]
fn a_real_characters_shadow_extents_match_independently_recomputed_projection() {
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    let character = prepared
        .characters
        .first()
        .expect("h_house places at least one body");
    let kind = &prepared.character_kinds[character.kind];
    let clip = Arc::clone(
        character
            .clip_pool
            .first()
            .expect("a placed body always has a non-empty clip pool"),
    );

    // Независимо пересчитать ожидаемые полуоси: деформировать ТОТ ЖЕ меш ТЕМ ЖЕ клипом на `t=0` на
    // CPU и спроецировать на ТЕ ЖЕ оси светового базиса, что `ShadowPass` (`light_basis(LIGHT_DIR)`
    // — публичны ради такого теста, чтобы не дублировать выведенную из дизассемблера математику).
    let pose = clip.sample(0.0);
    let binding = kind.mesh.bind_to(&pose);
    let mut deformed = DeformedMesh::for_mesh(&kind.mesh);
    kind.mesh.deform(&pose, &binding, &mut deformed);
    let (u, v) = light_basis(LIGHT_DIR);
    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for piece_index in 0..kind.mesh.pieces().len() {
        for &position in deformed.piece(piece_index) {
            let pu = position.dot(u);
            let pv = position.dot(v);
            min_u = min_u.min(pu);
            max_u = max_u.max(pu);
            min_v = min_v.min(pv);
            max_v = max_v.max(pv);
        }
    }
    let expected_half_u = (max_u - min_u) * 0.5;
    let expected_half_v = (max_v - min_v) * 0.5;
    assert!(
        expected_half_u > 0.0 && expected_half_v > 0.0,
        "a real human body must have a non-degenerate silhouette: {expected_half_u}, {expected_half_v}"
    );

    let (device, queue) = test_device();
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let materials: Vec<SkinMaterialSetup<'_>> = kind
        .mesh
        .pieces()
        .iter()
        .map(|piece| SkinMaterialSetup {
            name: &piece.material,
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        })
        .collect();
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        vec![SkinKindSetup {
            mesh: Arc::clone(&kind.mesh),
            materials,
        }],
        vec![SkinInstanceSetup {
            kind: 0,
            // Length-one pool (module doc): always resolves to this exact clip, at `t=0` no less
            // deterministically than the independent CPU recomputation above.
            clip_pool: Arc::from(vec![clip]),
            position: [0.0, 0.0, 0.0],
            facing_degrees: 0.0,
            rng_seed: 1,
        }],
    );
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]],
        0.1,
    );

    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);
    let (half_u, half_v) = shadows.quad_half_extents(0);

    let tolerance = 1e-3;
    assert!(
        (half_u - expected_half_u).abs() < tolerance,
        "half_u = {half_u}, expected {expected_half_u}"
    );
    assert!(
        (half_v - expected_half_v).abs() < tolerance,
        "half_v = {half_v}, expected {expected_half_v}"
    );

    // Закреплённый регресс-замер по настоящему корпусу (самосогласованность выше не поймала бы
    // общую для обоих ошибку — напр. неверный знак `LIGHT_DIR`). Допуск мягче: самосогласованность
    // ловит лишь изменение на порядок больше шума `f32`; силуэт зависит от выбранного клипа
    // (`Stay`-ячейка первого тела `h_house`) — другой настоящий клип даст другой силуэт, это не
    // баг. Пин перемерен 2026-10: «первое тело» `h_house` сменилось с человека (0.5368/0.4311) на
    // патрульного дрона после 22846584 (заказ `-1` только у `spawnz`, `{ДИЗ 0x54AAB7..0x54AABF}`:
    // двойная расстановка снята) — это замеренный силуэт нового первого тела, не правка формулы.
    assert!(
        (half_u - 0.6372).abs() < 0.01,
        "half_u drifted from its measured value: {half_u}"
    );
    assert!(
        (half_v - 0.3098).abs() < 0.01,
        "half_v drifted from its measured value: {half_v}"
    );

    // Every uploaded vertex must carry the fixed `SHADOW_ALPHA` -- read back from the real staged
    // buffer `ShadowPass::update` just built, not a hand-built literal.
    assert!(
        !shadows.vertices().is_empty(),
        "the quad must upload vertices"
    );
    for vertex in shadows.vertices() {
        assert_eq!(
            vertex.color[3], SHADOW_ALPHA,
            "vertex alpha must be exactly SHADOW_ALPHA"
        );
    }

    eprintln!(
        "h_house first body shadow: half_u={half_u} half_v={half_v} (expected {expected_half_u}, \
         {expected_half_v})"
    );
}

/// Every placed body of several real maps, through the real `ComplexShadow` rasterizer: nobody may
/// panic, produce a `NaN` quad, or come out with a blank silhouette. Blankness is the interesting
/// half -- a silhouette that rasterizes to nothing is exactly what a broken projection, a wrong
/// winding rule or an empty triangle stream produces, and it would be invisible to the
/// quad-geometry assertions the tests above make.
#[test]
fn every_body_on_every_sampled_map_rasterizes_a_non_empty_silhouette() {
    let (device, queue) = test_device();
    let camera_layout = test_camera_layout(&device);
    let maps = maps_dir();
    // A deliberately mixed sample: a house interior, an outdoor block, an industrial map and a
    // night map, so the bodies are not all the same species/pose family.
    let sampled = ["h_house", "china_town", "factory", "suburbia_night", "bar"];
    let mut checked_bodies = 0usize;
    let mut checked_maps = 0usize;
    for level in sampled {
        let Ok(bytes) = fs::read(maps.join(format!("{level}.mllev"))) else {
            eprintln!("skip {level}: not in this corpus");
            continue;
        };
        let assets = Rc::new(Assets::new(game_dir()));
        let scene = GameScene::load_from_bytes(assets, level, &bytes).expect("load map");
        let prepared = scene.prepared();
        if prepared.characters.is_empty() {
            eprintln!("skip {level}: places nobody at phase 0");
            continue;
        }
        checked_maps += 1;

        let texture = DecodedTexture::checkerboard();
        let (mut skin_pass, mut shadows) =
            population_passes(&device, &queue, &camera_layout, prepared, &texture);
        // The rasterized texels are not kept on the CPU by default (`ShadowPass::silhouette`'s own
        // doc): a rendering frame uploads each layer and forgets it.
        shadows.capture_silhouettes(true);
        skin_pass.update(&queue, 0.0);
        shadows.update(&queue, &skin_pass, 0.0);

        for index in 0..shadows.len() {
            let silhouette = shadows.silhouette(index);
            let opaque = silhouette
                .chunks_exact(4)
                .filter(|texel| texel[3] != 0)
                .count();
            assert!(
                opaque > 32,
                "{level} body {index}: silhouette covers only {opaque} texels"
            );
            assert!(
                opaque < silhouette.len() / 4,
                "{level} body {index}: silhouette covers the WHOLE texture, which means the fill \
                 ran away instead of tracing an outline"
            );
            for texel in silhouette.chunks_exact(4) {
                assert_eq!(
                    &texel[..3],
                    &[0, 0, 0],
                    "{level} body {index}: coloured texel"
                );
                assert!(texel[3] == 0 || texel[3] == 0xAF, "{level} body {index}");
            }
            let (half_u, half_v) = shadows.quad_half_extents(index);
            assert!(
                half_u.is_finite() && half_v.is_finite() && half_u > 0.0 && half_v > 0.0,
                "{level} body {index}: degenerate extents {half_u}, {half_v}"
            );
            checked_bodies += 1;
        }
        for vertex in shadows.vertices() {
            assert!(
                vertex
                    .position
                    .iter()
                    .all(|component| component.is_finite()),
                "{level}: a shadow quad corner is not finite: {:?}",
                vertex.position
            );
            assert_eq!(vertex.color[3], SHADOW_ALPHA);
        }
    }
    assert!(
        checked_maps >= 2,
        "expected at least two maps with a population"
    );
    assert!(checked_bodies >= 10, "expected a real population to check");
    eprintln!("rasterized {checked_bodies} silhouettes across {checked_maps} maps");
}

/// `ShadowPass::update` writes ONE array layer per rebuilt body instead of re-uploading the whole
/// array (`shadow_pass.rs`'s `upload_layer`), which is only correct if each of those writes
/// addresses the right LAYER -- something no CPU-side assertion can see, since the staging buffer
/// is the same 16 KiB for every body.
#[test]
fn each_bodys_silhouette_lands_in_that_bodys_own_texture_layer() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let bytes = fs::read(maps_dir().join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let (mut skin_pass, mut shadows) =
        population_passes(&device, &queue, &camera_layout, prepared, &texture);
    shadows.capture_silhouettes(true);
    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);

    let bodies = shadows.len();
    assert!(bodies >= 2, "h_house places a whole population");
    // Every body was due on this first update, so every layer travelled -- one write each, not one
    // write of the whole array.
    let layer_bytes = (SILHOUETTE_EDGE * SILHOUETTE_EDGE * 4) as u64;
    assert_eq!(
        shadows.silhouette_uploads(),
        (bodies as u64, bodies as u64 * layer_bytes, 0),
        "one single-layer upload per rebuilt body"
    );

    // `64 * 4 = 256` bytes per row, already `COPY_BYTES_PER_ROW_ALIGNMENT`, so no row padding.
    let row_bytes = SILHOUETTE_EDGE * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shadow silhouette readback"),
        size: layer_bytes * bodies as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: shadows.silhouette_texture(),
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: Some(SILHOUETTE_EDGE),
            },
        },
        wgpu::Extent3d {
            width: SILHOUETTE_EDGE,
            height: SILHOUETTE_EDGE,
            depth_or_array_layers: bodies as u32,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let mapped = slice.get_mapped_range();

    let mut distinct = std::collections::HashSet::new();
    for index in 0..bodies {
        let start = index * layer_bytes as usize;
        let on_device = &mapped[start..start + layer_bytes as usize];
        assert_eq!(
            on_device,
            shadows.silhouette(index),
            "layer {index} does not hold body {index}'s own rasterized silhouette"
        );
        distinct.insert(on_device.to_vec());
    }
    // Without this the assertion above would still pass if every body happened to rasterize the
    // same image (and a layer mix-up would then be undetectable in principle, not just here).
    assert!(
        distinct.len() >= 2,
        "h_house's bodies must not all rasterize the same silhouette"
    );
    drop(mapped);
    readback.unmap();
    eprintln!(
        "checked {bodies} silhouette layers, {} distinct",
        distinct.len()
    );
}

/// Sanity check on `Vec3`/light-basis usage above: the silhouette must not measure as a single
/// point (both extents zero), which would happen if the wrong axis pair (or a degenerate mesh)
/// were being projected.
#[test]
fn light_basis_axes_are_not_degenerate() {
    let (u, v) = light_basis(LIGHT_DIR);
    assert!(u.length() > 0.99 && u.length() < 1.01);
    assert!(v.length() > 0.99 && v.length() < 1.01);
    assert!(u.dot(v).abs() < 1e-4);
}

/// **«У бегущих спецназовцев пропадают тени».** Тень проецируется на землю под телом, землю берём
/// из ЖИВОГО положения: `{ДИЗ}` `sub_43F230` каждую пересборку спрашивает высоту у ландшафта под
/// текущей точкой владельца (`sub_40E580`), слепка нет. Замер: поднять тело (забежало по ступеням)
/// — плоскость тени поднимается ровно на столько же. До правки квад оставался на высоте клетки
/// спавна: при `LIGHT_DIR.z` тень уходит из-под ног ≈ на 1.4 единицы по горизонтали на единицу
/// подъёма.
#[test]
fn a_shadow_follows_the_body_that_climbed_to_another_height() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let bytes = fs::read(maps_dir().join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let (mut skin, mut shadows) =
        population_passes(&device, &queue, &camera_layout, prepared, &texture);
    let body = prepared.characters.first().expect("h_house places bodies");
    let start = body.position;

    // Плоскость тени до подъёма.
    skin.update(&queue, 0.0);
    shadows.update(&queue, &skin, 0.0);
    let ground_of = |shadows: &ShadowPass| -> f32 {
        shadows
            .vertices()
            .iter()
            .filter(|vertex| vertex.layer == 0)
            .map(|vertex| vertex.position[2])
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let before = ground_of(&shadows);
    assert!(
        before.is_finite(),
        "первое обновление обязано положить квад тела №0"
    );

    // Тело поднялось на пять единиц -- ровно то, что делает боец, забегающий по ступеням.
    const CLIMB: f32 = 5.0;
    skin.set_transform(
        0,
        glam::Vec3::new(start[0], start[1], start[2] + CLIMB),
        body.facing_degrees,
    );
    skin.update(&queue, 1.5);
    // Тело стоит (`Stay`): период пересборки `10 * 0.1 = 1.0` с (`sub_43D260`), полторы секунды -- заведомо больше.
    shadows.update(&queue, &skin, 1.5);
    let after = ground_of(&shadows);

    assert!(
        (after - before - CLIMB).abs() < 1e-3,
        "плоскость тени обязана подняться вместе с телом: было {before}, стало {after}, \
         подъём {CLIMB}"
    );
}

/// Туман войны: тень невидимого врага вырождается. Реальная популяция `h_house`,
/// реальные силуэты — тело №0 прячут в туман ([`ShadowPass::set_unseen`]), и его квад падает в
/// нулевые полуразмеры (нулевая площадь — ни одного пикселя при том же одиночном draw-вызове),
/// остальные тени живут; туман сняли — ближайшая пересборка возвращает силуэт.
#[test]
fn a_fog_hidden_body_loses_its_shadow_until_the_fog_lifts() {
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    assert!(
        prepared.characters.len() >= 2,
        "h_house places several bodies -- туман одного не должен трогать другого"
    );

    let (device, queue) = test_device();
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let (mut skin, mut shadows) =
        population_passes(&device, &queue, &camera_layout, prepared, &texture);

    skin.update(&queue, 0.0);
    shadows.update(&queue, &skin, 0.0);
    let (hu, hv) = shadows.quad_half_extents(0);
    assert!(
        hu > 0.0 && hv > 0.0,
        "предусловие: у видимого тела реальный силуэт ({hu}, {hv})"
    );

    // Туман: тело №0 скрыто, секунда -- заведомо за периодом пересборки (0.1 в этой обвязке).
    shadows.set_unseen([0].into_iter().collect());
    shadows.update(&queue, &skin, 1.0);
    assert_eq!(
        shadows.quad_half_extents(0),
        (0.0, 0.0),
        "квад скрытого тела вырожден -- нулевая площадь, ни одного пикселя"
    );
    let (other_u, other_v) = shadows.quad_half_extents(1);
    assert!(
        other_u > 0.0 && other_v > 0.0,
        "соседняя тень туманом не тронута ({other_u}, {other_v})"
    );
    // Все шесть вершин скрытого квада — одна точка: вырожденность не только в полуразмерах.
    let hidden: Vec<[f32; 3]> = shadows
        .vertices()
        .iter()
        .filter(|vertex| vertex.layer == 0)
        .map(|vertex| vertex.position)
        .collect();
    assert_eq!(hidden.len(), 6, "у квада шесть вершин");
    assert!(
        hidden.iter().all(|position| *position == hidden[0]),
        "вершины вырожденного квада совпадают: {hidden:?}"
    );

    // Туман сняли -- ближайший срок пересборки возвращает силуэт.
    shadows.set_unseen(Default::default());
    shadows.update(&queue, &skin, 2.0);
    let (hu, hv) = shadows.quad_half_extents(0);
    assert!(
        hu > 0.0 && hv > 0.0,
        "увиденное тело возвращает тень ({hu}, {hv})"
    );
}

/// `system.video.shadowquality == 1` (`SimpleShadow`, `sub_4516E0`/`sub_4522E0`/`sub_451F10`): четырёхугольник тени — габарит меша в БАЗИСЕ СВЕТА (матрица `this + 28` из `sub_43D2E0`: оси `u`, `v` и направление `d`), тот же прямоугольник, что у силуэта, спроецированный на землю; слой каждого тела — шипнутое пятно `simpleshadow.tga`, а не растеризованный силуэт.
#[test]
fn a_simple_shadow_is_the_light_basis_footprint_with_the_shipped_blob() {
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene =
        GameScene::load_from_bytes(Rc::clone(&assets), "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    let character = prepared
        .characters
        .first()
        .expect("h_house places at least one body");
    let kind = &prepared.character_kinds[character.kind];
    let clip = Arc::clone(
        character
            .clip_pool
            .first()
            .expect("a placed body always has a non-empty clip pool"),
    );
    let blob = assets
        .texture_rgba("textures.sys/simpleshadow.tga")
        .expect("simpleshadow.tga ships with the game");
    assert_eq!(blob.width, blob.height, "the blob is square");

    // Габарит в базисе света независимо: тот же меш, тот же клип на `t=0`.
    let (light_u, light_v) =
        kdgame::level::shadow_pass::light_basis(kdgame::level::shadow_pass::LIGHT_DIR);
    let pose = clip.sample(0.0);
    let binding = kind.mesh.bind_to(&pose);
    let mut deformed = DeformedMesh::for_mesh(&kind.mesh);
    kind.mesh.deform(&pose, &binding, &mut deformed);
    let (mut min_u, mut max_u, mut min_v, mut max_v) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for piece_index in 0..kind.mesh.pieces().len() {
        for &position in deformed.piece(piece_index) {
            min_u = min_u.min(position.dot(light_u));
            max_u = max_u.max(position.dot(light_u));
            min_v = min_v.min(position.dot(light_v));
            max_v = max_v.max(position.dot(light_v));
        }
    }

    let (device, queue) = test_device();
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let materials: Vec<SkinMaterialSetup<'_>> = kind
        .mesh
        .pieces()
        .iter()
        .map(|piece| SkinMaterialSetup {
            name: &piece.material,
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        })
        .collect();
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        vec![SkinKindSetup {
            mesh: Arc::clone(&kind.mesh),
            materials,
        }],
        vec![SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(vec![clip]),
            position: [0.0, 0.0, 0.0],
            facing_degrees: 0.0,
            rng_seed: 1,
        }],
    );
    let mut shadows = ShadowPass::create_with_edge(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]],
        0.1,
        blob.width,
    );
    assert!(
        !shadows.is_simple(),
        "силуэтный режим до `set_simple_texture`"
    );
    assert!(
        !shadows.set_simple_texture(&queue, &blob.rgba[..blob.rgba.len() - 4]),
        "текстура не той длины отвергается"
    );
    assert!(shadows.set_simple_texture(&queue, &blob.rgba));
    assert!(shadows.is_simple());

    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);
    let (half_u, half_v) = shadows.quad_half_extents(0);
    assert!(
        (half_u - (max_u - min_u) * 0.5).abs() < 1e-3
            && (half_v - (max_v - min_v) * 0.5).abs() < 1e-3,
        "габарит в базисе света: ({half_u}, {half_v}) против ({}, {})",
        (max_u - min_u) * 0.5,
        (max_v - min_v) * 0.5
    );
    // Четырёхугольник лежит на земле (одна высота) и невырожден: у мешa в базисе света есть площадь.
    let zs: Vec<f32> = shadows.vertices().iter().map(|v| v.position[2]).collect();
    assert!(zs.iter().all(|&z| (z - zs[0]).abs() < 1e-4), "{zs:?}");
    let xs: Vec<f32> = shadows.vertices().iter().map(|v| v.position[0]).collect();
    assert!(
        xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min)
            > 0.3,
        "четырёхугольник не вырожден: {xs:?}"
    );
    // Слой — пятно оригинала, а не пустой слой: у шипнутого файла в центре альфа > 0 (86), по углам 0.
    let centre = ((blob.height / 2 * blob.width + blob.width / 2) * 4 + 3) as usize;
    assert!(blob.rgba[centre] > 0 && blob.rgba[3] == 0);
    for vertex in shadows.vertices() {
        assert_eq!(vertex.color[3], SHADOW_ALPHA);
    }
}

/// Тень на ступени ({ДИЗ vt[17]}: призма в базисе света, `crate::logic::shadow_cast`): настоящее тело стоит на нижнем ярусе, справа от него ступень вверх; свет идёт к +x +y и вниз, так что тень ложится и на нижний пол, и на подступенок, и на верхний ярус. Без геометрии тень — один плоский четырёхугольник на высоте земли под телом (6 вершин); с геометрией — меш, у которого есть вершины на ОБЕИХ высотах.
#[test]
fn a_shadow_on_a_step_lies_on_the_floor_the_riser_and_the_upper_tread() {
    use kdgame::logic::world_trace::WorldTrace;
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let Ok(bytes) = fs::read(maps.join("h_house.mllev")) else {
        return;
    };
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    let character = prepared.characters.first().expect("h_house places a body");
    let kind = &prepared.character_kinds[character.kind];
    let clip = Arc::clone(character.clip_pool.first().expect("non-empty clip pool"));
    let (device, queue) = test_device();
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let materials: Vec<SkinMaterialSetup<'_>> = kind
        .mesh
        .pieces()
        .iter()
        .map(|piece| SkinMaterialSetup {
            name: &piece.material,
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        })
        .collect();
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        vec![SkinKindSetup {
            mesh: Arc::clone(&kind.mesh),
            materials,
        }],
        vec![SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(vec![clip]),
            position: [0.0, 0.0, 0.0],
            facing_degrees: 0.0,
            rng_seed: 1,
        }],
    );
    let make_pass = || {
        ShadowPass::create(
            &device,
            &queue,
            ShadowPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
                blend: None,
            },
            vec![[0.0, 0.0, 0.0]],
            0.1,
        )
    };
    skin_pass.update(&queue, 0.0);

    // Плоская тень: ровно шесть вершин на теле.
    let mut flat = make_pass();
    flat.update(&queue, &skin_pass, 0.0);
    assert_eq!(
        flat.vertices().len(),
        6,
        "без геометрии — один четырёхугольник"
    );

    // Нижний пол z = 0 при x < 0.4, подступенок на x = 0.4, верхний ярус z = 0.6 при x > 0.4.
    let big = 20.0;
    let low = [[-big, -big, 0.0], [0.4, -big, 0.0], [0.4, big, 0.0]];
    let low2 = [[-big, -big, 0.0], [0.4, big, 0.0], [-big, big, 0.0]];
    let riser = [[0.4, -big, 0.0], [0.4, -big, 0.6], [0.4, big, 0.6]];
    let riser2 = [[0.4, -big, 0.0], [0.4, big, 0.6], [0.4, big, 0.0]];
    let high = [[0.4, -big, 0.6], [big, -big, 0.6], [big, big, 0.6]];
    let high2 = [[0.4, -big, 0.6], [big, big, 0.6], [0.4, big, 0.6]];
    let geometry = WorldTrace::build(vec![low, low2, riser, riser2, high, high2]);
    let mut stepped = make_pass();
    stepped.set_geometry(Some(Arc::new(geometry)));
    stepped.update(&queue, &skin_pass, 0.0);
    let vertices = stepped.vertices();
    assert!(
        vertices.len() > 6 && vertices.len() % 3 == 0,
        "тень на ступени — меш из нескольких треугольников, а не квад: {} вершин",
        vertices.len()
    );
    let heights: Vec<f32> = vertices.iter().map(|vertex| vertex.position[2]).collect();
    assert!(
        heights
            .iter()
            .any(|z| (z - 0.01).abs() < 0.02 || z.abs() < 0.03),
        "часть тени лежит на нижнем полу: {heights:?}"
    );
    assert!(
        heights.iter().any(|z| (z - 0.6).abs() < 0.03),
        "часть тени лежит на верхнем ярусе: {heights:?}"
    );
    for vertex in vertices {
        assert!(vertex.position.iter().all(|c| c.is_finite()));
        assert!((0.0..=1.0).contains(&vertex.uv[0]) && (0.0..=1.0).contains(&vertex.uv[1]));
        assert_eq!(vertex.color[3], SHADOW_ALPHA);
    }
}

/// Цена перестроения теней, лёгших на геометрию (`shadow_cast`): все тела настоящей карты (`china_town`, десятки тел) перестраиваются разом, как при первом кадре и при смене множителя. Печатает время плоского и спроецированного перестроения; порог щедрый (1 с на ВСЕ тела), чтобы поймать лишь порядковую регрессию, а не шум машины.
#[test]
fn rebuilding_every_shadow_on_a_real_map_stays_cheap() {
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let Ok(bytes) = fs::read(maps.join("china_town.mllev")) else {
        return;
    };
    let scene = GameScene::load_from_bytes(assets, "china_town", &bytes).expect("load");
    let prepared = scene.prepared();
    let (device, queue) = test_device();
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let (mut skin_pass, mut flat) =
        population_passes(&device, &queue, &camera_layout, prepared, &texture);
    let (_, mut projected) = population_passes(&device, &queue, &camera_layout, prepared, &texture);
    let geometry = Arc::new(kdgame::level::gpu::decal_trace_geometry(prepared, &[]));
    projected.set_geometry(Some(geometry));
    skin_pass.update(&queue, 0.0);
    let bodies = flat.len();
    let time = |pass: &mut ShadowPass| {
        let started = std::time::Instant::now();
        let mut now = 100.0;
        for _ in 0..10 {
            // Шаг больше `1000 × shadowrate`: перестраиваются все тела.
            now += 500.0;
            pass.update(&queue, &skin_pass, now);
        }
        started.elapsed().as_secs_f64() * 1000.0 / 10.0
    };
    let flat_ms = time(&mut flat);
    let projected_ms = time(&mut projected);
    eprintln!(
        "china_town: {bodies} тел, полное перестроение теней: плоско {flat_ms:.2} мс, на геометрии {projected_ms:.2} мс ({} вершин)",
        projected.vertices().len()
    );
    assert!(projected_ms < 1000.0, "{projected_ms} мс на все тела");
}

/// Тел больше предела слоёв массива текстуры (`max_texture_array_layers`, у `wgpu` 256): проход теней
/// обязан собраться и обновиться без ошибки проверки. {ДАН} `plaza_1` «Власти Закона»: волны
/// `spawnz(soldier_a/soldier_b)` и трупы накопили 275 тел, `create_texture` с 275 слоями ронял игру.
#[test]
fn more_bodies_than_texture_array_layers_still_cast_shadows() {
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let Ok(bytes) = fs::read(maps.join("h_house.mllev")) else {
        return;
    };
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    let character = prepared.characters.first().expect("h_house places a body");
    let kind = &prepared.character_kinds[character.kind];
    let (device, queue) = test_device();
    let limit = device.limits().max_texture_array_layers as usize;
    let count = limit + 44;
    let camera_layout = test_camera_layout(&device);
    let texture = DecodedTexture::checkerboard();
    let materials: Vec<SkinMaterialSetup<'_>> = kind
        .mesh
        .pieces()
        .iter()
        .map(|piece| SkinMaterialSetup {
            name: &piece.material,
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        })
        .collect();
    let positions: Vec<[f32; 3]> = (0..count)
        .map(|i| [(i % 20) as f32 * 2.0, (i / 20) as f32 * 2.0, 0.0])
        .collect();
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        vec![SkinKindSetup {
            mesh: Arc::clone(&kind.mesh),
            materials,
        }],
        positions
            .iter()
            .enumerate()
            .map(|(i, &position)| SkinInstanceSetup {
                kind: 0,
                clip_pool: Arc::clone(&character.clip_pool),
                position,
                facing_degrees: 0.0,
                rng_seed: i as u32 + 1,
            })
            .collect(),
    );
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        positions,
        0.1,
    );
    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);
    queue.submit([]);
    let error = pollster::block_on(device.pop_error_scope());
    assert!(error.is_none(), "{count} тел: {error:?}");
    assert_eq!(shadows.len(), count);
    assert!(
        shadows
            .vertices()
            .iter()
            .all(|vertex| (vertex.layer as usize) < limit),
        "слой вершины внутри своего куска массива"
    );
}
