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
use kdgame::logic::items::ItemTables;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::populate;
use kdgame::model::attachment::HELD_ITEM_BONE;
use kdgame::model::skin_mesh::{
    vehicle_skin_logical_path, weapon_skin_logical_path, DeformedMesh, SkinMesh,
};
use kdgame::model::skn2::Skin;
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use vis_mesh::geometry::Obb3;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The level the two per-KIND dedup measurements below run on: it has to seat enough REPEATED
/// bodies for the sharing to show, and enough ARMED ones for the prop half to mean anything.
/// `prison` seats 26 bodies at phase 0, most of them `police`/`police_n`/`police_w` rows drawing
/// from the same `(~ …)` weapon set. `h_house`, this file's usual corpus level, seats 17 bodies
/// and arms 6 of them -- it stopped being a dedup showcase when the loader stopped seating
/// EMPTY-phase rows, which are `spawnz`'s alone (`level::scene::load_population`'s own doc).
const DEDUP_LEVEL: &str = "prison";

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
    // the SAME phase `GameScene::load` resolves (the default `0`) -- the seed does not matter for a
    // COUNT (hex occupancy/quantity bookkeeping never touches the RNG), only for which arc/item a
    // body's `direction`/equipment cells draw.
    //
    // ONE pass. A second one at `phase == -1` used to run alongside it, here and in the loader;
    // `-1` is `spawnz`'s own selector for EMPTY-phase rows, not a level-load sentinel
    // (`logic::spawn_runtime::phase_matches`' own doc).
    let grid = {
        let bytes = assets.grid_bytes("h_house").expect("h_house.grid");
        Grid::parse("h_house", &bytes).expect("h_house.grid parses")
    };
    let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
    let table = load_spawn_table(&assets, "h_house").expect("h_house spawn table");
    let mut rng = Lehmer::new(0xC0FF_EE42);
    let phase_zero = populate(&table, &grid, &people, 0, &mut rng);
    let all_placed: Vec<_> = phase_zero.placed.iter().collect();
    let expected_people_bodies = all_placed
        .iter()
        .filter(|body| body.section == Section::People)
        .count();
    // M4 phase 3: `Section::Vehicles` bodies render too, through the `tech.txt` -> `vehicle name`
    // -> `species/vehicle.txt` join (`logic::people`'s module doc). At phase 0 h_house seats 2 of
    // them (`patrol_drone`, `ceil(2 * 0.8) == 2`); the other three -- `patrol_drone_1` and the two
    // `armored_vechicle` -- sit on empty-phase rows only `spawnz` may place. The count is asserted
    // separately so a regression that silently drops tech again cannot hide inside the total.
    let expected_vehicle_bodies = all_placed
        .iter()
        .filter(|body| body.section == Section::Vehicles)
        .count();
    assert_eq!(expected_vehicle_bodies, 2, "h_house's own tech roster");

    assert_eq!(
        prepared.characters.len(),
        expected_people_bodies + expected_vehicle_bodies,
        "every `Section::People` AND `Section::Vehicles` body `populate` places at phase 0 must \
         render, assuming its skin/species/clip data resolves on the real corpus (h_house's own \
         roster does)"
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
         position means the hex-occupancy discipline (`Occupancy` shared by the spawn pass and the \
         squad landing) regressed"
    );
}

/// End-to-end regression net for a VISIBLE hex collision: at campaign phase 2 (or 3) `h_house`'s
/// `specops` entry (zone `mercenaries`, 4 bodies) and its `mercenaries` entry (phase `2.3`, the
/// SAME zone, 4 bodies) both want the identical 4 hexes -- both `Section::People` bodies that DO
/// render, unlike the `h_house`/`lift` pairs `oracle/KNOWN_DIVERGENCES.md` recorded as invisible.
/// Independent hex occupancy put them on top of each other; the shared `Occupancy`
/// (`level::scene::load_population`, which the squad landing draws from as well) makes the loser
/// report `NoSpace` and not appear, per the task's own "a body that no longer fits does not appear
/// at all" rule.
///
/// **Since 2026-08-18 the two entries no longer even meet at load**: `specops` sits on an
/// EMPTY-phase row, which only `spawnz` may place, so a phase-2 load seats `mercenaries` into a
/// free zone. The collision returns the moment `PoL::SpawnAct` spawns `specops` onto the live map,
/// and it is the same `Occupancy` that has to answer for it then -- which is why this gate stays.
///
/// Measured roster at phase 2: **18** `Section::People` bodies (`bartolomiu`, five `controller*`,
/// four `mercenaries`, seven civilians) plus **2** `Section::Vehicles` (`patrol_drone`,
/// `ceil(2 * 0.8)`). It was 30 while the loader also ran the empty-phase pass.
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
        20,
        "measured count: 18 `Section::People` bodies plus the 2 `Section::Vehicles` M4 phase 3 \
         started drawing -- if this drifts, re-measure and update, do not just widen the assertion"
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
        scale_factor: 1.0,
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
/// M4.6 entry) actually saves, printed as "naive" (what a per-BODY-not-per-kind design would have
/// built: one texture/bind-group/pipeline-slot per body per piece) vs. "actual" (what this port
/// really builds: one per KIND per piece, shared by every body of that kind).
/// `cargo test -p kdgame --release --test level_character -- --nocapture` to see the numbers.
///
/// Measured on `prison`, not `h_house`: `character_kinds` counts PROP meshes too, so a level needs
/// enough repeated bodies for the sharing to outweigh them. At phase 0 `h_house` seats 17 bodies
/// against 18 kinds -- it lost the roster that made it a dedup showcase when the loader stopped
/// seating empty-phase rows (`level::scene::load_population`'s own doc).
#[test]
fn a_shipped_level_reports_kind_level_texture_and_pipeline_dedup_savings() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let scene = GameScene::load(assets, DEDUP_LEVEL).expect("the dedup level must load");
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
        "{DEDUP_LEVEL} population dedup: {bodies} bodies, {kinds} distinct kinds\n\
         naive (one bind-group/texture-copy per body per piece):  {naive_piece_slots} slots\n\
         actual (one per KIND per piece, shared across bodies):  {actual_piece_slots} slots\n\
         distinct textures referenced by character kinds: {}\n\
         distinct pipelines (by BlendMode) the skin pass builds: {}",
        distinct_textures.len(),
        distinct_blend_modes.len()
    );
    assert!(
        bodies > kinds,
        "{DEDUP_LEVEL} must share at least one kind across several bodies"
    );
    assert!(actual_piece_slots <= naive_piece_slots);
}

/// The measurement M4 phase B's whole placement rests on: **every** prop a `weapons.txt`
/// `hold_model` names is a ONE-BONE mesh whose bone is `Bip01 R Hand` -- the same bone `sub_444CB0`
/// hardcodes as the attachment point -- with a single, full-weight influence per vertex.
///
/// That is what makes `SkinMesh::rest_positions` the right unposed geometry for a prop: the
/// vertices are already authored in the wielder's hand-bone space, so `objWorld ∘ boneMatrix`
/// applied to them is the entire chain, with no prop skeleton to pose and no bind pose to invert.
/// Measured over the shipped tree (all 49 distinct `hold_model` cells, resolved through the overlay
/// index): 49/49 parse, 49/49 one bone, 49/49 that bone. A shipped file that broke any of those
/// would change the shape of the feature, not just its numbers -- hence a test, not a comment.
#[test]
fn every_shipped_weapon_prop_is_a_one_bone_bip01_r_hand_mesh() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Assets::new(game_dir());
    let tables = ItemTables::load(&assets).expect("Scripts/Logic item tables");

    let mut hold_models: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for weapon in tables.weapons.values() {
        if !weapon.hold_model.is_empty() {
            hold_models.insert(weapon.hold_model.clone());
        }
    }
    assert!(
        !hold_models.is_empty(),
        "weapons.txt must carry hold_model cells"
    );

    let mut checked = 0usize;
    let mut problems: Vec<String> = Vec::new();
    for hold_model in &hold_models {
        let logical = weapon_skin_logical_path(hold_model);
        let Ok(bytes) = assets.asset_bytes(&logical) else {
            problems.push(format!("{logical}: not shipped"));
            continue;
        };
        let skin = match Skin::parse(&logical, &bytes) {
            Ok(skin) => skin,
            Err(error) => {
                problems.push(format!("{logical}: parse: {error}"));
                continue;
            }
        };
        let mesh = match SkinMesh::build(&skin) {
            Ok(mesh) => mesh,
            Err(error) => {
                problems.push(format!("{logical}: build: {error}"));
                continue;
            }
        };
        if mesh.bone_names().len() != 1
            || !mesh.bone_names()[0].eq_ignore_ascii_case(HELD_ITEM_BONE)
        {
            problems.push(format!("{logical}: bones {:?}", mesh.bone_names()));
            continue;
        }
        for (piece_index, piece) in mesh.pieces().iter().enumerate() {
            for vertex in 0..piece.uvs.len() {
                let influences = mesh.influences(piece_index, vertex);
                if influences.len() != 1 || (influences[0].weight - 1.0).abs() > 1.0e-5 {
                    problems.push(format!(
                        "{logical}: piece {piece_index} vertex {vertex}: {} influences",
                        influences.len()
                    ));
                    break;
                }
            }
        }
        checked += 1;
    }
    assert!(
        problems.is_empty(),
        "{} of {} weapon props are not one-bone `{HELD_ITEM_BONE}` meshes: {:?}",
        problems.len(),
        hold_models.len(),
        &problems[..problems.len().min(10)]
    );
    println!("{checked} weapon props, all one-bone `{HELD_ITEM_BONE}`, all weight 1.0");
}

/// Builds the `SkinMesh` a shipped vehicle `.SKIN` produces, for identity comparison against the
/// mesh a placed body actually got. Comparing whole meshes (not vertex counts) makes the
/// assertion say "this is that model", not "this is a model of about that size".
fn vehicle_mesh(assets: &Assets, name: &str) -> SkinMesh {
    let logical = vehicle_skin_logical_path(name);
    let bytes = assets
        .asset_bytes(&logical)
        .unwrap_or_else(|error| panic!("{logical}: {error}"));
    let skin =
        Skin::parse(&logical, &bytes).unwrap_or_else(|error| panic!("{logical}: parse: {error}"));
    SkinMesh::build(&skin).unwrap_or_else(|error| panic!("{logical}: build: {error}"))
}

/// The trap `tests/logic_people.rs::tech_skin_is_a_species_key_not_a_skin_basename` describes,
/// checked where it can actually bite: on the mesh a PLACED `Section::Vehicles` body was given by
/// `level::scene::resolve_vehicle_body`. That other test derives the join itself, so it stays
/// green no matter what the renderer does; this one reads the renderer's own output.
///
/// `science` places both traps at phase 0 (measured over all 31 shipped spawn tables: `mini_bus`
/// x1 and `armored_vechicle` x1 here, 10 such bodies corpus-wide across `gigamarket`, `h_house`,
/// `police_dept`, `prison`, `science`, `suburbia`). Their `tech.skin` cells (`mini_bus`,
/// `armored_bus`) are BOTH real shipped `.SKIN` basenames under `Animations/Skins/vehicles/`, so
/// a basename resolver silently draws a different, much smaller model:
///
/// | tech row | `skin` key | basename decoy | species `Skin` |
/// |---|---|---|---|
/// | `mini_bus` | `mini_bus` | `mini_bus.skin`, 73 vertices | `minibus.skin`, 226 vertices |
/// | `armored_vechicle` | `armored_bus` | `armored_bus.skin`, 109 vertices | `police_bus_kdr.skin`, 234 |
///
/// Neither decoy can appear on this level legitimately: no `tech.txt` row draws as
/// `armored_bus.skin` at all, and the one species row naming `mini_bus` as its `Skin`
/// (`city_car_5`) is referenced by no `tech.txt` row (measured). So "the decoy mesh is absent" is
/// a sound assertion, not a coincidence.
///
/// Mutation this catches (and the reason it exists): resolving `vehicle_skin_logical_path(
/// &tech.skin)` in `resolve_vehicle_body` whenever that file happens to ship. The whole suite
/// stayed green under exactly that mutation before this test existed.
#[test]
fn a_placed_tech_body_draws_the_model_its_species_row_names() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let maps = maps_dir();
    let bytes = fs::read(maps.join("science.mllev")).expect("read map");
    let scene = GameScene::load_from_bytes(assets.clone(), "science", &bytes).expect("load");
    let prepared = scene.prepared();
    let meshes: Vec<&SkinMesh> = prepared
        .character_kinds
        .iter()
        .map(|kind| kind.mesh.as_ref())
        .collect();

    for (tech_row, decoy, real) in [
        ("mini_bus", "mini_bus", "minibus"),
        ("armored_vechicle", "armored_bus", "police_bus_kdr"),
    ] {
        let real_mesh = vehicle_mesh(&assets, real);
        let decoy_mesh = vehicle_mesh(&assets, decoy);
        assert_ne!(
            real_mesh, decoy_mesh,
            "{tech_row}: the two candidate models must be genuinely different files, or this \
             test proves nothing"
        );
        assert!(
            meshes.iter().any(|mesh| **mesh == real_mesh),
            "{tech_row}: no kind on `science` carries {real}.skin ({} vertices) -- the placed \
             body was given some other model",
            (0..real_mesh.pieces().len())
                .map(|piece| real_mesh.vertex_count(piece))
                .sum::<usize>()
        );
        assert!(
            !meshes.iter().any(|mesh| **mesh == decoy_mesh),
            "{tech_row}: a kind on `science` carries the basename decoy {decoy}.skin -- the \
             `tech.skin` cell was resolved as a filename instead of as a `vehicle name` key"
        );
    }
}

/// A shipped level actually arms its population: bodies carry a resolved `held_kind`, and those
/// props are DEDUPLICATED into far fewer kinds than there are armed bodies -- the "49 models for
/// 434 bodies" budget, in miniature, on a level that can be checked without loading all 31.
///
/// The dedup half is the load-bearing assertion: nothing else in this suite would notice a
/// regression that gave every armed body its own copy of the same weapon mesh and texture.
///
/// [`DEDUP_LEVEL`] rather than `h_house` for the same reason as
/// [`a_shipped_level_reports_kind_level_texture_and_pipeline_dedup_savings`]: at phase 0 `h_house`
/// arms 6 bodies, too few for either half to mean anything.
#[test]
fn a_shipped_level_arms_its_population_from_deduplicated_prop_kinds() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let scene = GameScene::load(assets, DEDUP_LEVEL).expect("the dedup level must load");
    let prepared = scene.prepared();

    let armed: Vec<usize> = prepared
        .characters
        .iter()
        .filter_map(|character| character.held_kind)
        .collect();
    let distinct: std::collections::BTreeSet<usize> = armed.iter().copied().collect();

    // What the feature actually costs on the GPU, split the way it is paid: everything except the
    // per-body staging buffer is shared per KIND. `cargo test -p kdgame --release --test
    // level_character -- --nocapture` prints it.
    let prop_textures: std::collections::BTreeSet<usize> = distinct
        .iter()
        .flat_map(|kind| {
            prepared.character_kinds[*kind]
                .materials
                .iter()
                .map(|material| material.texture)
        })
        .collect();
    let texture_bytes: usize = prop_textures
        .iter()
        .map(|index| prepared.textures[*index].rgba.len())
        .sum();
    let index_bytes: usize = distinct
        .iter()
        .map(|kind| {
            prepared.character_kinds[*kind]
                .mesh
                .pieces()
                .iter()
                .map(|piece| piece.indices.len() * 2)
                .sum::<usize>()
        })
        .sum();
    // 20 bytes per `level::skin_pass::SkinVertex` (position + uv), one buffer per ARMED BODY.
    let staging_bytes: usize = armed
        .iter()
        .map(|kind| {
            prepared.character_kinds[*kind]
                .mesh
                .pieces()
                .iter()
                .map(|piece| piece.uvs.len() * 20)
                .sum::<usize>()
        })
        .sum();
    // What the same 17 props would have cost with no kind-level sharing at all -- one texture and
    // one index buffer per BODY, the shape this feature deliberately does not have.
    let naive_bytes: usize = armed
        .iter()
        .map(|kind| {
            let kind = &prepared.character_kinds[*kind];
            let textures: usize = kind
                .materials
                .iter()
                .map(|material| prepared.textures[material.texture].rgba.len())
                .sum();
            let indices: usize = kind
                .mesh
                .pieces()
                .iter()
                .map(|piece| piece.indices.len() * 2)
                .sum();
            textures + indices
        })
        .sum();
    let megabytes = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);
    println!(
        "{DEDUP_LEVEL}: {} of {} bodies armed, {} distinct prop kinds\n\
         prop GPU cost: textures {:.3} MB ({} distinct) + indices {:.3} MB (per KIND) + \
         per-body vertex staging {:.3} MB = {:.3} MB\n\
         same props with no kind sharing (per-body textures+indices): {:.3} MB",
        armed.len(),
        prepared.characters.len(),
        distinct.len(),
        megabytes(texture_bytes),
        prop_textures.len(),
        megabytes(index_bytes),
        megabytes(staging_bytes),
        megabytes(texture_bytes + index_bytes + staging_bytes),
        megabytes(naive_bytes + staging_bytes),
    );
    assert!(
        armed.len() >= 15,
        "{DEDUP_LEVEL}'s spawn table arms most of its population; got {}",
        armed.len()
    );
    assert!(
        distinct.len() < armed.len(),
        "several bodies carry the same weapon, so the prop kinds must dedupe: {} kinds for {} \
         armed bodies",
        distinct.len(),
        armed.len()
    );
    for kind in &distinct {
        assert!(
            *kind < prepared.character_kinds.len(),
            "a held kind index must name a real kind"
        );
        let mesh = &prepared.character_kinds[*kind].mesh;
        assert_eq!(
            mesh.bone_names().len(),
            1,
            "every prop h_house places is a one-bone mesh"
        );
    }
}
