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
use kdgame::level::gpu::GpuLevel;
use kdgame::level::scene::GameScene;
use kdgame::level::shader::BlendMode;
use kdgame::level::shadow_pass::{
    light_basis, ShadowPass, ShadowPassSetup, LIGHT_DIR, SHADOW_ALPHA,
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
        "h_house's population must resolve `person_simple_shadow` on a real install"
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
    let shadow_texture = DecodedTexture::checkerboard();
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            texture: &shadow_texture,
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
