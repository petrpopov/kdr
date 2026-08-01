//! M4.5: does a level actually place its animated character, deform it to something sane, and
//! carry it all the way through a real `GpuLevel`?
//!
//! Skips silently when the shipped corpus is not mounted or no wgpu adapter exists (same
//! convention as `level_capture.rs`) -- this is the one gate below that touches a real device;
//! everything else here is CPU-only ([`kdgame::model::pose`]/[`kdgame::model::skin_mesh`] sampling)
//! and always runs.

use kdgame::level::gpu::GpuLevel;
use kdgame::level::scene::GameScene;
use kdgame::model::skin_mesh::DeformedMesh;
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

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
                    label: Some("level-character"),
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

#[test]
fn h_house_places_the_player_character_standing_on_the_ground() {
    let base = game_dir();
    let maps = maps_dir();
    if !base.is_dir() || !maps.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    let character = prepared
        .character
        .as_ref()
        .expect("h_house's .grid has a 'player' zone and people.txt's 'player' row resolves");

    // `PreparedLevel::validate` (already run at load time, inside `with_character`) checks this
    // same invariant; re-asserted here so a regression shows up as a readable failure right at the
    // data that caused it, not only as a `GpuError::CharacterMaterialCount` several layers down in
    // a capture test.
    let piece_count = character.mesh.pieces().len();
    assert_eq!(character.materials.len(), piece_count);
    assert!(piece_count > 0, "hacker_base ships at least one piece");

    // Sample the clip at a spread of points across its own duration (CPU-only -- no GPU needed:
    // `crate::model::pose`/`crate::model::skin_mesh` know nothing about wgpu) and check every
    // resulting vertex, once placed in world space, lands in a generous box around the placement
    // point: feet within a few centimeters of the ground, head within human height, never far off
    // to the side. This is the regression net for the "model space vs. world space" mixup
    // `pose.rs`'s own doc repeatedly warns about, and for a gross deformation bug (e.g. an
    // un-bound bone silently pulling a whole limb to the origin).
    let bind_pose = character.clip.sample(0.0);
    let binding = character.mesh.bind_to(&bind_pose);
    let mut deformed = DeformedMesh::for_mesh(&character.mesh);
    let duration = character.clip.duration();
    assert!(
        duration > 0.0,
        "f_st_lazy_02 has more than an instant of keys"
    );

    let [origin_x, origin_y, origin_z] = character.position;
    let mut min_world_z = f32::INFINITY;
    let mut max_world_z = f32::NEG_INFINITY;
    let mut max_horizontal_offset = 0.0_f32;
    const SAMPLES: usize = 6;
    for sample in 0..SAMPLES {
        #[allow(clippy::cast_precision_loss)]
        let time = duration * (sample as f32) / (SAMPLES as f32);
        let pose = character.clip.sample(time);
        character.mesh.deform(&pose, &binding, &mut deformed);
        for piece_index in 0..piece_count {
            for local in deformed.piece(piece_index) {
                let world_z = origin_z + local.z;
                min_world_z = min_world_z.min(world_z);
                max_world_z = max_world_z.max(world_z);
                let dx = local.x;
                let dy = local.y;
                max_horizontal_offset = max_horizontal_offset.max((dx * dx + dy * dy).sqrt());
            }
        }
    }
    assert!(
        min_world_z >= origin_z - 0.1,
        "feet should stay within a few cm of the ground ({origin_z}), lowest vertex was at \
         {min_world_z}"
    );
    assert!(
        (origin_z + 1.4..=origin_z + 1.8).contains(&max_world_z),
        "head height should land 1.4..=1.8m above the placement point ({origin_z}), got \
         {max_world_z}"
    );
    assert!(
        max_horizontal_offset < 1.0,
        "no vertex should stray more than 1m from the character's own vertical axis \
         (x={origin_x}, y={origin_y}), got {max_horizontal_offset}"
    );

    // And the GPU side: a real `GpuLevel` must build a `SkinPass` whose piece/vertex counts match
    // the CPU-side mesh exactly -- this is what would catch a `skin_pass.rs` regression that lost
    // or duplicated a piece, without needing to eyeball a screenshot.
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level-character-color"),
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
    let (gpu_piece_count, gpu_vertex_count) = gpu
        .character_stats()
        .expect("a level with a placed character reports character stats");
    assert_eq!(gpu_piece_count, piece_count);
    let expected_vertices: usize = character.mesh.pieces().iter().map(|p| p.uvs.len()).sum();
    assert_eq!(gpu_vertex_count, expected_vertices);
}
