//! M4.6: does a level actually place its WHOLE population (not just one hardcoded body), deform
//! every one of them to something sane, and carry it all the way through a real `GpuLevel`?
//!
//! Skips silently when the shipped corpus is not mounted or no wgpu adapter exists (same
//! convention as `level_capture.rs`) -- this is the one gate below that touches a real device;
//! everything else here is CPU-only ([`kdgame::model::pose`]/[`kdgame::model::skin_mesh`] sampling,
//! or `kdgame::logic::spawn_runtime::populate` directly) and always runs.

use kdgame::level::gpu::GpuLevel;
use kdgame::level::scene::GameScene;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::populate;
use kdgame::model::skin_mesh::DeformedMesh;
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use vis_mesh::geometry::Obb3;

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

/// `KDR_GAME_DIR`/maps must exist if the env var was set explicitly (`model_skin_mesh.rs`'s own
/// convention: an explicit override that then can't be found is a misconfiguration, not "corpus
/// unavailable"); the default path degrades to a quiet skip instead.
fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {:?} but it does not look like a game install",
            base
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

/// Whether `point` lies within `obb` (any orientation), with a small `margin` for float slop --
/// used to check a body's world placement genuinely lands inside the level's own bounds (mutation
/// coverage: a body dropped at the world origin instead of its zone would almost always fail
/// this).
fn point_in_obb(point: [f32; 3], obb: &Obb3, margin: f32) -> bool {
    let relative = [
        point[0] - obb.center[0],
        point[1] - obb.center[1],
        point[2] - obb.center[2],
    ];
    for axis_index in 0..3 {
        let axis = [
            obb.axes[3 * axis_index],
            obb.axes[3 * axis_index + 1],
            obb.axes[3 * axis_index + 2],
        ];
        let projection = relative[0] * axis[0] + relative[1] * axis[1] + relative[2] * axis[2];
        if projection.abs() > obb.half[axis_index] + margin {
            return false;
        }
    }
    true
}

/// Every `.grid` hex center's exact bit pattern, for an exact (not approximate) "is this position
/// one of the grid's own hex centers" membership test -- `PlacedCharacterInstance::position` is
/// documented to be copied verbatim from `Grid::hexes[hex].center`, so exact equality is the right
/// bar, not a distance tolerance.
fn hex_center_bits(grid: &Grid) -> std::collections::BTreeSet<[u32; 3]> {
    grid.hexes
        .iter()
        .map(|hex| {
            [
                hex.center[0].to_bits(),
                hex.center[1].to_bits(),
                hex.center[2].to_bits(),
            ]
        })
        .collect()
}

#[test]
fn h_house_places_a_population_matching_populate_on_distinct_valid_hexes() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let base = game_dir();
    let maps = maps_dir();
    let assets_for_scene = Rc::new(Assets::new(base.clone()));
    let assets = Assets::new(base);
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene =
        GameScene::load_from_bytes(assets_for_scene, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();
    assert!(
        !prepared.characters.is_empty(),
        "h_house's spawn table places bodies at phase 0"
    );

    // Independently recompute how many `Section::People` bodies `populate` places on h_house at
    // the SAME two phases `GameScene::load` resolves (level-load `-1`, then the default phase
    // `0`) -- the seed does not matter for a COUNT (hex occupancy/quantity bookkeeping never
    // touches the RNG), only for which arc/item a body's `direction`/equipment cells draw.
    let grid = {
        let bytes = assets.grid_bytes("h_house").expect("h_house.grid");
        Grid::parse("h_house", &bytes).expect("h_house.grid parses")
    };
    let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
    let table = load_spawn_table(&assets, "h_house").expect("h_house spawn table");
    let mut rng = Lehmer::new(0xC0FF_EE42);
    let initial = populate(&table, &grid, &people, -1, &mut rng);
    let phase_zero = populate(&table, &grid, &people, 0, &mut rng);
    let expected_people_bodies = initial
        .placed
        .iter()
        .chain(phase_zero.placed.iter())
        .filter(|body| body.section == Section::People)
        .count();

    assert_eq!(
        prepared.characters.len(),
        expected_people_bodies,
        "every `Section::People` body `populate` places at phase 0 must render, assuming its \
         skin/species/clip data resolves on the real corpus (h_house's own roster does)"
    );

    // Every placed body's position: a real `.grid` hex center (verbatim, not just "nearby"), and
    // inside the level's own bounds. Mutation coverage: dropping the world-space translation, or
    // hardcoding `[0, 0, 0]` instead of the zone's hex, both fail this (bit-exact hex-center
    // membership almost never survives either mutation by accident).
    let hex_centers = hex_center_bits(&grid);
    let mut distinct_positions = std::collections::BTreeSet::new();
    for character in prepared.characters.iter() {
        let bits = [
            character.position[0].to_bits(),
            character.position[1].to_bits(),
            character.position[2].to_bits(),
        ];
        assert!(
            hex_centers.contains(&bits),
            "body position {:?} is not any hex's own center",
            character.position
        );
        assert!(
            point_in_obb(character.position, &prepared.bounds, 0.5),
            "body position {:?} lands outside the level's own bounds",
            character.position
        );
        distinct_positions.insert(bits);
    }
    assert_eq!(
        distinct_positions.len(),
        prepared.characters.len(),
        "every rendered body must sit on its OWN hex -- two characters sharing one bit-exact \
         position means the hex-occupancy fix (`Occupancy` shared across both spawn passes) \
         regressed"
    );
}

/// End-to-end regression net for the actual VISIBLE hex-collision bug this task fixes: before the
/// fix, at campaign phase 2 (or 3), `h_house`'s own `specops` entry (level-load pass, zone
/// `mercenaries`, 4 bodies) and `mercenaries` entry (phase `2.3`, the SAME zone, 4 bodies) claimed
/// the identical 4 hexes -- both real `Section::People` bodies that DO render, unlike the
/// `h_house`/`lift` pairs `oracle/KNOWN_DIVERGENCES.md` already recorded as invisible (measured
/// directly: 29 rendered bodies before this fix, 4 of them exact position duplicates).
///
/// `GameScene` now shares one `Occupancy` across both spawn passes AND the squad-landing call
/// (`level::scene::load_population`), so `mercenaries` finds its zone already fully claimed by
/// `specops` and reports `NoSpace` instead of overlapping it -- **25** bodies render, 4 fewer than
/// before, matching the task's own "a body that no longer fits does not appear at all" rule rather
/// than standing on top of somebody else.
#[test]
fn h_house_at_phase_two_places_no_two_bodies_on_the_same_hex() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let scene =
        GameScene::load_with_phase(assets, "h_house", Some(2)).expect("load h_house at phase 2");
    let prepared = scene.prepared();
    assert_eq!(
        prepared.characters.len(),
        25,
        "measured post-fix count: `mercenaries` (4 bodies) now loses its zone to `specops` \
         entirely instead of overlapping it -- if this drifts, re-measure and update, do not just \
         widen the assertion"
    );

    let mut distinct_positions = std::collections::BTreeSet::new();
    for character in prepared.characters.iter() {
        let bits = [
            character.position[0].to_bits(),
            character.position[1].to_bits(),
            character.position[2].to_bits(),
        ];
        distinct_positions.insert(bits);
    }
    assert_eq!(
        distinct_positions.len(),
        prepared.characters.len(),
        "h_house at phase 2 must not place two bodies (e.g. a `specops` and a `mercenaries`) on \
         the same hex -- this is the real, visible bug this task fixes, not merely the \
         tech/trader collisions that never rendered"
    );
}

#[test]
fn two_samples_of_the_same_clip_at_different_times_produce_different_deformed_positions() {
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
    let clip = character
        .clip_pool
        .first()
        .expect("a placed body always has a non-empty clip pool");
    let duration = clip.duration();
    assert!(
        duration > 0.0,
        "the sampled clip has more than an instant of keys"
    );

    let binding = kind.mesh.bind_to(&clip.sample(0.0));
    let mut deformed_start = DeformedMesh::for_mesh(&kind.mesh);
    kind.mesh
        .deform(&clip.sample(0.0), &binding, &mut deformed_start);
    let mut deformed_mid = DeformedMesh::for_mesh(&kind.mesh);
    kind.mesh
        .deform(&clip.sample(duration * 0.5), &binding, &mut deformed_mid);

    let differs = (0..kind.mesh.pieces().len()).any(|piece| {
        deformed_start
            .piece(piece)
            .iter()
            .zip(deformed_mid.piece(piece))
            .any(|(a, b)| a != b)
    });
    assert!(
        differs,
        "sampling the same clip at two different times must move at least one vertex -- a \
         frozen animation clock would leave every vertex identical"
    );
}

#[test]
fn h_house_gpu_stats_match_the_source_skins_piece_and_index_counts() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();

    let expected_vertices: usize = prepared
        .characters
        .iter()
        .map(|character| {
            prepared.character_kinds[character.kind]
                .mesh
                .pieces()
                .iter()
                .map(|piece| piece.uvs.len())
                .sum::<usize>()
        })
        .sum();
    // Mutation coverage: an index buffer silently truncated to one triangle per piece would still
    // report the correct VERTEX count (vertex count comes from the mesh's own UV list, never
    // touched by an index-buffer bug) -- so the index-count total below is checked independently,
    // not inferred from the vertex count.
    let expected_indices: usize = prepared
        .characters
        .iter()
        .map(|character| {
            prepared.character_kinds[character.kind]
                .mesh
                .pieces()
                .iter()
                .map(|piece| piece.indices.len())
                .sum::<usize>()
        })
        .sum();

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
    let (body_count, vertex_count, index_count) = gpu
        .character_stats()
        .expect("a level with a placed population reports character stats");
    assert_eq!(body_count, prepared.characters.len());
    assert_eq!(vertex_count, expected_vertices);
    assert_eq!(index_count, expected_indices);
}

/// Measurement for the M4.6 report: how much the per-KIND dedup (`oracle/KNOWN_DIVERGENCES.md`'s
/// M4.6 entry) actually saves on `h_house`, printed as "naive" (what a per-BODY-not-per-kind
/// design would have built: one texture/bind-group/pipeline-slot per body per piece) vs. "actual"
/// (what this port really builds: one per KIND per piece, shared by every body of that kind).
/// `cargo test -p kdgame --release --test level_character -- --nocapture` to see the numbers.
#[test]
fn h_house_reports_kind_level_texture_and_pipeline_dedup_savings() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("h_house.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load h_house");
    let prepared = scene.prepared();

    let bodies = prepared.characters.len();
    let kinds = prepared.character_kinds.len();
    let naive_piece_slots: usize = prepared
        .characters
        .iter()
        .map(|character| prepared.character_kinds[character.kind].materials.len())
        .sum();
    let actual_piece_slots: usize = prepared
        .character_kinds
        .iter()
        .map(|kind| kind.materials.len())
        .sum();
    let distinct_textures: std::collections::BTreeSet<usize> = prepared
        .character_kinds
        .iter()
        .flat_map(|kind| kind.materials.iter().map(|material| material.texture))
        .collect();
    let distinct_blend_modes: std::collections::HashSet<_> = prepared
        .character_kinds
        .iter()
        .flat_map(|kind| kind.materials.iter().map(|material| material.blend))
        .collect();

    println!(
        "h_house population dedup: {bodies} bodies, {kinds} distinct kinds\n\
         naive (one bind-group/texture-copy per body per piece):  {naive_piece_slots} slots\n\
         actual (one per KIND per piece, shared across bodies):  {actual_piece_slots} slots\n\
         distinct textures referenced by character kinds: {}\n\
         distinct pipelines (by BlendMode) the skin pass builds: {}",
        distinct_textures.len(),
        distinct_blend_modes.len()
    );
    assert!(
        bodies > kinds,
        "h_house must share at least one kind across several bodies"
    );
    assert!(actual_piece_slots <= naive_piece_slots);
}
