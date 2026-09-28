//! Character shadows (`kdgame::level::shadow_pass`): does a real level's population get exactly
//! one shadow quad per body, is each quad's alpha the fixed `SHADOW_ALPHA`, and does a real
//! character's own mesh+clip measure the silhouette size `ShadowPass` reports.
//!
//! Skips silently when the shipped corpus is not mounted or no wgpu adapter exists -- the same
//! convention `level_character.rs` uses, since this is the same kind of real-device gate.

use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use kdgame::level::assets::DecodedTexture;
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
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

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

/// `level_character.rs`'s own convention: an explicitly-set `KDR_GAME_DIR` that then can't be
/// found is a misconfiguration (panics), the default path degrades to a quiet skip.
fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {base:?} but it does not look like a game install"
        );
    }
    false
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
                    label: Some("level-shadows"),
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
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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

    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
///
/// The clip pool handed to `SkinPass` is trimmed to exactly `h_house`'s first placed body's FIRST
/// clip (a length-one pool), so there is no ambiguity about which clip plays regardless of RNG
/// seed -- `SkinPass`'s own re-pick logic (`skin_pass.rs`'s module doc) always resolves
/// `rng.next_below(1) == 0`.
#[test]
fn a_real_characters_shadow_extents_match_independently_recomputed_projection() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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

    // Independently recompute the expected half-extents: deform the SAME mesh with the SAME clip
    // at `t=0` directly (CPU only), then project onto the SAME light-basis axes `ShadowPass`
    // itself uses (`light_basis(LIGHT_DIR)`, both public precisely so a test like this one can
    // reuse them without duplicating the disassembly-derived basis math).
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

    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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

    // Pinned regression guard, measured once against the real corpus (not merely self-consistent
    // with the independent recomputation above, which would not catch a bug shared by both --
    // e.g. a wrong `LIGHT_DIR` sign that both this test and `ShadowPass` happened to use). A looser
    // tolerance than the self-consistency check above, since this one is only meant to catch a
    // change an order of magnitude bigger than `f32` noise.
    //
    // Re-measured for M4.9 (`fix/kdgame-idle-behaviour`): `character.clip_pool` used to be
    // `h_house`'s first placed body's `Lazy` cell (M4.6's shape); it is now that body's `Stay`
    // cell instead (`crate::level::gpu::PlacedCharacterInstance::clip_pool`'s own doc) -- a
    // genuinely different real clip, so a genuinely different real silhouette, not a bug.
    assert!(
        (half_u - 0.5368).abs() < 0.01,
        "half_u drifted from its measured value: {half_u}"
    );
    assert!(
        (half_v - 0.4311).abs() < 0.01,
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
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
        // doc): a rendering frame uploads each layer and forgets it. This test reads them, so it
        // has to ask for them BEFORE the update that rasterizes them.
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
/// is the same 16 KiB for every body. This copies the real texture back off the device and holds
/// every layer to the body whose silhouette was rasterized into it; getting the layer index wrong
/// (e.g. writing every body into layer 0) leaves every layer but one blank, and every body but one
/// shadowless on screen.
#[test]
fn each_bodys_silhouette_lands_in_that_bodys_own_texture_layer() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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

/// ⭐⭐ **Живой прогон 2026-08-19, находка 1: «у бегущих спецназовцев пропадают тени».**
///
/// Тень проецируется на землю под телом, и землю надо брать из ЖИВОГО положения тела, а не из
/// слепка расстановки: `[ДИЗ]` `sub_43F230` каждую пересборку спрашивает высоту у ландшафта под
/// текущей точкой владельца (`sub_40E580`), никакого слепка у тени нет.
///
/// Замер: подвинуть тело ВВЕРХ (как будто оно забежало по ступеням) и потребовать, чтобы плоскость
/// его тени поднялась ровно на столько же. До правки квад оставался на высоте клетки, где тело
/// заспавнилось, — при `LIGHT_DIR.z` это уводит тень из-под ног примерно на 1.4 единицы по
/// горизонтали на каждую единицу подъёма, то есть визуально она исчезает.
#[test]
fn a_shadow_follows_the_body_that_climbed_to_another_height() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
    skin.update(&queue, 1.0);
    // Секунда -- заведомо больше периода пересборки теней (0.1 в этой обвязке).
    shadows.update(&queue, &skin, 1.0);
    let after = ground_of(&shadows);

    assert!(
        (after - before - CLIMB).abs() < 1e-3,
        "плоскость тени обязана подняться вместе с телом: было {before}, стало {after}, \
         подъём {CLIMB}"
    );
}

/// ⭐ п.32 аудита (туман войны): тень невидимого врага вырождается. Реальная популяция `h_house`,
/// реальные силуэты — тело №0 прячут в туман ([`ShadowPass::set_unseen`]), и его квад падает в
/// нулевые полуразмеры (нулевая площадь — ни одного пикселя при том же одиночном draw-вызове),
/// остальные тени живут; туман сняли — ближайшая пересборка возвращает силуэт.
#[test]
fn a_fog_hidden_body_loses_its_shadow_until_the_fog_lifts() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    assert!(
        prepared.characters.len() >= 2,
        "h_house places several bodies -- туман одного не должен трогать другого"
    );

    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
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
