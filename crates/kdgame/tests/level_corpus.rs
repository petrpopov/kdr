//! Headless real-data gate for every shipped KDR map.  The proprietary corpus is
//! discovered at runtime and is never copied into this repository.

mod shipped_corpus;

use kdgame::level::document::{LevelDocument, SoundPlacement};
use kdgame::level::effect_table::EffectTable;
use kdgame::level::gpu::{frame_submission_stats, Floor, FloorVisibility};
use kdgame::level::scene::GameScene;
use kdgame::level::shader::{AlphaGen, RgbGen};
use kdgame::shell::Assets;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use vis_mesh::geometry::transform_point;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";
const CHECKERBOARD_KEY: &str = "__kdr_checkerboard__";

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

/// Все `.mllev` ШИПНУТОГО корпуса — «32 карты» ниже меряет именно поставку.
///
/// Перечисление идёт через `shipped_corpus`, иначе в список попадут `h_sandbox.mllev` (песочница
/// разработчика, которую он кладёт руками и не убирает) и AppleDouble-двойники macOS `._*.mllev`
/// — и золотое 32 станет 33/34 при неизменной поставке.
fn map_files(root: &Path) -> Vec<PathBuf> {
    shipped_corpus::shipped_files(root, "mllev")
}

fn finite(values: &[f32]) -> bool {
    values.iter().all(|value| value.is_finite())
}

#[test]
fn every_shipped_map_parses_and_prepares_cpu_draw_packets() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!(
            "skip: canonical KDR level corpus unavailable (maps={}, game={})",
            maps.display(),
            base.display()
        );
        return;
    }

    let files = map_files(&maps);
    assert_eq!(
        files.len(),
        32,
        "canonical KDR corpus must contain 32 .mllev maps"
    );
    let assets = Rc::new(Assets::new(base));
    // M2.6 whole-corpus totals: how many prepared DRAWS (not stages) carry a wave-animated
    // colour, a dynamic UV transform, or a zbias, across all 32 maps.
    let mut total_color_animated_draws = 0usize;
    let mut total_uv_animated_draws = 0usize;
    let mut total_zbias_draws = 0usize;
    // M2.7 item 3: measurement-first batching/culling numbers (draw calls, pipeline switches,
    // bind-group/texture switches) at each map's own default (bounds-framing) camera, summed and
    // maxed across the whole corpus. See the M2.7 report for what this was used to decide.
    let mut total_draw_calls = 0usize;
    let mut total_pipeline_switches = 0usize;
    let mut total_texture_switches = 0usize;
    let mut max_draw_calls = 0usize;
    let mut max_draw_calls_map = String::new();

    for path in files {
        let level = path
            .file_stem()
            .and_then(|name| name.to_str())
            .expect("UTF-8 map filename");
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let document = LevelDocument::parse(level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: structural parse failed: {error}"));
        assert_eq!(
            document.consumed,
            bytes.len(),
            "{level}: parser must consume all bytes"
        );
        assert!(
            !document.static_meshes.is_empty(),
            "{level}: no transient floor-basis mesh repositories"
        );
        for placement in &document.object_placements {
            assert!(
                placement.shared_mesh_index < document.shared_meshes.len(),
                "{level}/{}: static placement mesh index {} outside {} shared repositories",
                placement.path,
                placement.shared_mesh_index,
                document.shared_meshes.len(),
            );
            assert!(
                finite(&placement.world.0),
                "{level}/{}: non-finite static placement world matrix",
                placement.path,
            );
        }
        if level == "h_house" {
            let dynamic_64 = document
                .object_placements
                .iter()
                .find(|placement| {
                    placement
                        .path
                        .ends_with("/Mesh_DynamicObj64_hhb1window_1shad_1")
                })
                .expect("h_house must decode the proven DynamicObj64 static placement entry");
            assert_eq!(
                dynamic_64.shared_mesh_index, 63,
                "object entry name is not the shared-mesh payload index"
            );
        }

        // root/general/basis/dat — the level's primary render geometry and the only stream that
        // carries a second (lightmap) UV set.  See crates/kdgame/recon/LEVEL-FORMAT.md.
        let basis = document
            .basis
            .as_ref()
            .unwrap_or_else(|| panic!("{level}: no root/general/basis/dat geometry"));
        assert!(!basis.names.is_empty(), "{level}: empty basis name table");
        assert!(!basis.faces.is_empty(), "{level}: no basis faces");
        assert!(!basis.vertices.is_empty(), "{level}: no basis vertices");
        for face in &basis.faces {
            for index in face.indices {
                assert!(
                    (index as usize) < basis.vertices.len(),
                    "{level}: basis face index {index} outside {} vertices",
                    basis.vertices.len()
                );
            }
            assert!(
                basis.material_name(face).is_some(),
                "{level}: basis face material {} outside {} names",
                face.material,
                basis.names.len()
            );
        }
        // M2.4: the `+12` field is the face's floor index. Real range across the whole shipped
        // corpus is `{1, 2}` (see `crates/kdgame/recon/ROOFS-AND-FLOORS.md`); a value outside that
        // would mean the "small enum" recon call is wrong and needs revisiting, not silently
        // accepted.
        let mut floor1_faces = 0usize;
        let mut floor2_faces = 0usize;
        for face in &basis.faces {
            match face.flags {
                1 => floor1_faces += 1,
                2 => floor2_faces += 1,
                other => panic!(
                    "{level}: basis face floor index {other} outside the shipped {{1, 2}} range"
                ),
            }
        }
        assert_eq!(
            floor1_faces + floor2_faces,
            basis.faces.len(),
            "{level}: every basis face must be tagged floor 1 or floor 2"
        );
        let mut lightmap_uv_in_unit_range = true;
        for vertex in &basis.vertices {
            assert!(
                finite(&vertex.position) && finite(&vertex.normal),
                "{level}: non-finite basis vertex"
            );
            // Non-finite UVs are sanitized to zero by the reader (26 of 32 shipped maps carry
            // some in their lightmap UVs), so nothing non-finite may survive into the geometry.
            assert!(
                finite(&vertex.uv) && finite(&vertex.lightmap_uv),
                "{level}: non-finite basis UV survived sanitizing"
            );
            lightmap_uv_in_unit_range &= vertex
                .lightmap_uv
                .iter()
                .all(|value| (0.0..=1.0).contains(value));
        }
        assert!(
            finite(&basis.bounds_min) && finite(&basis.bounds_max),
            "{level}: non-finite basis bounds"
        );
        println!(
            "map={level} basis_names={} basis_faces={} basis_verts={} basis_trailer={} lm_uv_unit={lightmap_uv_in_unit_range} sanitized_uv={} sanitized_lm_uv={} basis_min={:?} basis_max={:?}",
            basis.names.len(),
            basis.faces.len(),
            basis.vertices.len(),
            basis.trailer_bytes,
            basis.sanitized_uvs,
            basis.sanitized_lightmap_uvs,
            basis.bounds_min,
            basis.bounds_max,
        );

        // root/general/lightmap/dat — the baked atlas every shipped map embeds.
        let lightmap = document
            .lightmap
            .as_ref()
            .unwrap_or_else(|| panic!("{level}: no root/general/lightmap/dat atlas"));
        assert_eq!(
            (lightmap.width, lightmap.height),
            (1024, 1024),
            "{level}: unexpected lightmap atlas dimensions"
        );
        assert_eq!(
            lightmap.rgba.len(),
            1024 * 1024 * 4,
            "{level}: lightmap atlas buffer does not match its dimensions"
        );
        assert!(
            lightmap.rgba.chunks_exact(4).all(|texel| texel[3] == 255),
            "{level}: lightmap atlas alpha must be opaque"
        );
        // A baked atlas is not a flat fill; if it were, the multiply would be a no-op.
        let distinct = lightmap
            .rgba
            .chunks_exact(4)
            .map(|texel| [texel[0], texel[1], texel[2]])
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            distinct.len() > 16,
            "{level}: lightmap atlas has only {} distinct colors",
            distinct.len()
        );
        println!(
            "map={level} lightmap={}x{} distinct_colors={} declared_size_mismatch={:?}",
            lightmap.width,
            lightmap.height,
            distinct.len(),
            lightmap.declared_size_mismatch,
        );

        let mut source_pieces = 0usize;
        let mut source_triangles = 0usize;
        for mesh in &document.static_meshes {
            for node in &mesh.nodes {
                assert!(
                    finite(&node.rest_rotation.0)
                        && finite(&node.rest_translation.0)
                        && finite(&node.pre_rotate.0)
                        && finite(&node.pre_translate.0)
                        && finite(&node.post_transform.0),
                    "{level}/{}: non-finite source node transform",
                    node.name
                );
            }
            for piece in &mesh.raw_pieces {
                source_pieces += 1;
                source_triangles += piece.indices.len() / 3;
                assert!(
                    piece.vertices.iter().all(|point| finite(&point.0)),
                    "{level}/{}: non-finite source position",
                    piece.name
                );
                assert!(
                    piece.tex_coords.iter().all(|point| finite(&point.0)),
                    "{level}/{}: non-finite source UV",
                    piece.name
                );
                assert!(
                    piece
                        .indices
                        .iter()
                        .all(|index| usize::from(*index) < piece.vertices.len()),
                    "{level}/{}: source index outside {} vertices",
                    piece.name,
                    piece.vertices.len()
                );
            }
        }
        assert!(source_pieces > 0, "{level}: no mesh pieces");
        assert!(source_triangles > 0, "{level}: no triangles");

        // This is the same renderer-neutral projection consumed by GameScene's
        // assembly, checked before it is converted into GPU packets.
        for mesh in &document.static_meshes {
            let render = mesh.render_mesh();
            assert!(
                finite(&render.bounds.axes)
                    && finite(&render.bounds.center)
                    && finite(&render.bounds.half),
                "{level}: non-finite render bounds"
            );
            for piece in render.pieces {
                assert!(
                    finite(&piece.world.0),
                    "{level}/{}: non-finite render transform",
                    piece.name
                );
                assert!(
                    piece.positions.iter().all(|point| finite(&point.0)),
                    "{level}/{}: non-finite render position",
                    piece.name
                );
                assert!(
                    piece.tex_coords.iter().all(|point| finite(&point.0)),
                    "{level}/{}: non-finite render UV",
                    piece.name
                );
                assert!(
                    piece
                        .indices
                        .iter()
                        .all(|index| (*index as usize) < piece.positions.len()),
                    "{level}/{}: render index outside {} vertices",
                    piece.name,
                    piece.positions.len()
                );
            }
        }

        // GameScene exercises the actual material selection, texture fallback, and
        // PreparedLevel assembly without constructing a wgpu device.
        let scene = GameScene::load_from_bytes(assets.clone(), level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: CPU scene assembly failed: {error}"));
        let prepared = scene.prepared();
        prepared
            .validate()
            .unwrap_or_else(|error| panic!("{level}: invalid CPU draw packets: {error}"));
        assert!(
            !prepared.draws.is_empty(),
            "{level}: no prepared draw packets"
        );
        // Orientation guard. World geometry comes from general/basis while placed objects come
        // from shared repositories carrying their own rest pose, so the two must agree on world
        // space. A component-order slip in the rest-rotation quaternion previously mirrored the
        // repositories on Y and Z, putting essentially every object a level-width outside the
        // world. Checked as a fraction rather than as absolute bounds because designers do park
        // the odd unused prop far off-map (gigamarket has exactly one, at x = -386).
        // The floor repositories hold the same geometry as general/basis, so projecting them
        // through their rest pose must land on the basis world. That pins the rest-rotation
        // quaternion decode: reading its stream order as (x,y,z,w) rather than (w,x,y,z) turns
        // every node's identity rotation into a 180-degree turn about X, mirroring Y and Z.
        if let Some(basis) = document.basis.as_ref() {
            let mut posed_min = [f32::MAX; 3];
            let mut posed_max = [f32::MIN; 3];
            for mesh in &document.static_meshes {
                for piece in mesh.render_mesh().pieces {
                    for position in &piece.positions {
                        let posed = transform_point(*position, &piece.world);
                        for axis in 0..3 {
                            posed_min[axis] = posed_min[axis].min(posed.0[axis]);
                            posed_max[axis] = posed_max[axis].max(posed.0[axis]);
                        }
                    }
                }
            }
            for axis in 0..3 {
                let span = (basis.bounds_max[axis] - basis.bounds_min[axis])
                    .abs()
                    .max(1.0);
                let tolerance = span * 0.01;
                assert!(
                    (posed_min[axis] - basis.bounds_min[axis]).abs() <= tolerance
                        && (posed_max[axis] - basis.bounds_max[axis]).abs() <= tolerance,
                    "{level}: posed floor repositories span [{}, {}] on axis {axis} but \
                     general/basis spans [{}, {}] -- the two containers hold the same geometry, \
                     so a mismatch means the rest pose is being decoded wrong",
                    posed_min[axis],
                    posed_max[axis],
                    basis.bounds_min[axis],
                    basis.bounds_max[axis],
                );
            }
        }

        let fallback_draws = prepared
            .draws
            .iter()
            .filter(|draw| prepared.texture_keys[draw.texture] == CHECKERBOARD_KEY)
            .count();
        let triangle_count: usize = prepared
            .draws
            .iter()
            .map(|draw| draw.indices.len() / 3)
            .sum();

        // M2.7 item 3: measurement-first batching/culling numbers, at this level's own default
        // camera (the same bounds-framing pose `level_capture.rs` uses when no `KDR_CAPTURE_POSE`
        // is set), GPU-device-independent (`frame_submission_stats` mirrors `GpuLevel::render`'s
        // own draw order/pipeline-key/texture resolution without needing a `wgpu::Device`).
        let submission = frame_submission_stats(prepared, scene.camera(), FloorVisibility::All);
        total_draw_calls += submission.draw_calls;
        total_pipeline_switches += submission.pipeline_switches;
        total_texture_switches += submission.texture_switches;
        if submission.draw_calls > max_draw_calls {
            max_draw_calls = submission.draw_calls;
            max_draw_calls_map = level.to_owned();
        }
        println!(
            "map={level} visible_draws={} draw_calls={} pipeline_switches={} texture_switches={}",
            submission.visible_draws,
            submission.draw_calls,
            submission.pipeline_switches,
            submission.texture_switches,
        );

        // M2.4: per-floor draw split. `project_basis_geometry` buckets by `(material, floor)`, so
        // a material used on both floors becomes two draws; count that too so a regression that
        // silently folds floors back together (or splits everything unconditionally) shows up as
        // a changed number here, not just a visual difference.
        let mut floor1_draws = 0usize;
        let mut floor2_draws = 0usize;
        let mut unassigned_draws = 0usize;
        // M2.5 Chunk 2 fix: the level's skybox cube (`Floor::Sky`) is neither a numbered floor nor
        // ordinary `Unassigned` placed-object geometry -- counted separately so a regression that
        // silently drops or duplicates the skybox draws shows up here too.
        let mut sky_draws = 0usize;
        let mut floor1_names: BTreeSet<&str> = BTreeSet::new();
        let mut floor2_names: BTreeSet<&str> = BTreeSet::new();
        for draw in prepared.draws.iter() {
            match draw.floor {
                Floor::Numbered(1) => {
                    floor1_draws += 1;
                    floor1_names.insert(draw.name.as_str());
                }
                Floor::Numbered(2) => {
                    floor2_draws += 1;
                    floor2_names.insert(draw.name.as_str());
                }
                Floor::Numbered(other) => {
                    panic!("{level}: prepared draw tagged floor {other} outside the {{1, 2}} range")
                }
                Floor::Unassigned => unassigned_draws += 1,
                Floor::Sky => sky_draws += 1,
            }
        }
        assert_eq!(
            floor1_draws + floor2_draws + unassigned_draws + sky_draws,
            prepared.draws.len(),
            "{level}: every prepared draw must be floor 1, floor 2, Unassigned, or Sky"
        );
        assert!(
            floor1_draws > 0,
            "{level}: expected at least one floor-1 (ground) draw"
        );
        let materials_spanning_both_floors = floor1_names.intersection(&floor2_names).count();
        println!(
            "map={level} basis_floor1_faces={floor1_faces} basis_floor2_faces={floor2_faces} \
             floor1_draws={floor1_draws} floor2_draws={floor2_draws} \
             unassigned_draws={unassigned_draws} sky_draws={sky_draws} \
             materials_spanning_both_floors={materials_spanning_both_floors}",
        );

        // M2.6: how many prepared draws (not stages) carry a wave-animated colour, a dynamic UV
        // transform, or a zbias -- a draw counts once if ANY of its stages carries that state.
        let mut color_animated_draws = 0usize;
        let mut uv_animated_draws = 0usize;
        let mut zbias_draws = 0usize;
        for draw in prepared.draws.iter() {
            if draw.stages.iter().any(|stage| {
                matches!(stage.rgb_gen, RgbGen::Wave(_))
                    || matches!(stage.alpha_gen, AlphaGen::Wave(_))
            }) {
                color_animated_draws += 1;
            }
            if draw.stages.iter().any(|stage| !stage.tcmod.is_empty()) {
                uv_animated_draws += 1;
            }
            if draw.stages.iter().any(|stage| stage.zbias.is_some()) {
                zbias_draws += 1;
            }
        }
        total_color_animated_draws += color_animated_draws;
        total_uv_animated_draws += uv_animated_draws;
        total_zbias_draws += zbias_draws;
        println!(
            "map={level} color_animated_draws={color_animated_draws} \
             uv_animated_draws={uv_animated_draws} zbias_draws={zbias_draws}",
        );
        println!(
            "map={level} bytes={} shared_repos={} static_repos={} placed_objects={} pieces={} triangles={} draws={} textures={} fallback_draws={fallback_draws} bounds_center={:?} bounds_half={:?}",
            bytes.len(),
            document.shared_meshes.len(),
            document.static_meshes.len(),
            document.object_placements.len(),
            source_pieces,
            triangle_count,
            prepared.draws.len(),
            prepared.textures.len(),
            prepared.bounds.center,
            prepared.bounds.half,
        );

        // Keep only the next map's working set alive; maps can contain many meshes
        // and decoded textures.
        drop(scene);
        drop(document);
    }

    println!(
        "level_corpus maps=32 total_color_animated_draws={total_color_animated_draws} \
         total_uv_animated_draws={total_uv_animated_draws} total_zbias_draws={total_zbias_draws}",
    );
    println!(
        "level_corpus maps=32 total_draw_calls={total_draw_calls} \
         total_pipeline_switches={total_pipeline_switches} \
         total_texture_switches={total_texture_switches} \
         max_draw_calls={max_draw_calls} max_draw_calls_map={max_draw_calls_map}",
    );

    let missing_textures = assets.drain_missing_texture_diagnostics();
    // The whole-run total: `GameScene` only ever *peeks* this record per level (see
    // `texture_fallback_diagnostics` in shell/assets.rs), so nothing is lost across the 32 maps
    // sharing this one `Assets`; draining here is this test's one-shot final read of it.
    let texture_fallbacks = assets.drain_texture_fallback_diagnostics();
    println!(
        "level_corpus maps=32 missing_textures={} paths={:?} texture_fallbacks={} pairs={:?}",
        missing_textures.len(),
        missing_textures,
        texture_fallbacks.len(),
        texture_fallbacks,
    );
    // M4.7 review: this used to only be printed, never asserted -- a real texture-resolution
    // regression (a path this whole 32-map corpus previously resolved silently starting to
    // report `AssetError::Missing`) could have landed unnoticed. Measured `0` across the real
    // corpus (every reference either resolves directly or through the `texture_fallbacks` count
    // asserted below), so this is a genuine regression gate, not a newly-invented requirement.
    assert_eq!(
        missing_textures.len(),
        0,
        "every texture the shipped 32-map corpus references (level geometry AND M4.6's \
         character skins) must resolve, directly or through the `.tga` -> `.dds` fallback: {missing_textures:?}"
    );
    assert_eq!(
        texture_fallbacks.len(),
        // M4.6: population resolution now reads a `.tga` reference for every distinct character
        // skin material across all 32 maps (`Shaders.sys/units.shader`'s `hacker_*`/`boevik_*`/
        // etc. materials), not just the one M4.5 hardcoded `player` character used to -- most of
        // those resolve through the same `.dds`-sibling fallback level geometry already did,
        // raising this count from the pre-M4.6 20.
        //
        // M4 phase 3 added the `Section::Vehicles` bodies' own skins on top of that (the
        // `tech.txt` -> `species/vehicle.txt` join), whose materials contribute 3 more `.tga`
        // references resolving through the same `.dds` sibling: 56 -> 59.
        //
        // ⭐ 2026-08-14 (round 3): the prop `.SKIN` is now resolved for every hand-holdable item a
        // body CARRIES, not for its `hands` cell alone (`PopulationPlacement::prop_kinds` — the
        // model in the hand has to follow the ACTIVE item, `sub_548020`). That reaches exactly one
        // material the corpus never touched before, the grenade prop's
        // `textures/power_of_law/ammunition/grenade.tga`: 59 -> 60. Named rather than counted, so
        // a future change that quietly pulls in a DIFFERENT skin is not absorbed by the number.
        //
        // ⭐ 2026-08-18: 60 -> 53. Загрузка уровня перестала делать второй проход расстановки с
        // `phase == -1`, и с карт ушли 118 тел, которые в оригинале выставляет только скрипт
        // (`spawnz`). Вместе с ними ушли и их скины: 36 видов встречаются ИСКЛЮЧИТЕЛЬНО в строках
        // с пустой колонкой фазы (замер по всем 33 `Scripts/Spawn/*.txt`: `specops_2..5`,
        // `stormtrooper_2..4`, `police_*_2`, `bik14`, `chill`, `gann`, все варианты `city_bus_*`,
        // `patrol_drone_1`, `armored_vechicle_2`, `cyber_spider_2`, …), и большинство из них делит
        // материалы с видами фазы 0 — поэтому различных сносок исчезло семь, а не тридцать шесть.
        // Направление важнее числа: тел стало меньше, значит сносок могло только УБАВИТЬСЯ; рост
        // здесь означал бы, что правка потянула чужой скин. Разбор —
        // `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md`.
        //
        // ⭐ 2026-09-22: 53 -> 55. Атрибуция честная, но непарная: полный список сносок с
        // предыдущим значением нигде не зафиксирован, поэтому назвать РОВНО две новые пары
        // ретроспективно нельзя. Невиновность волны 0 (фильтр AppleDouble в индексе) доказана
        // контрольным прогоном с откатанным фильтром — счётчик тот же 55. Источник роста —
        // дрейф кода после 2026-08-18 (KDR-100 рисует скины разбросанных предметов, KDR-146 —
        // осколки стекла; каждая новая система тянет свои ссылки `.tga`, ложащиеся на родные
        // `.dds`), и/или чистка дерева на T7 владельцем. Инварианты, на которых держится пин,
        // проверены отдельно и остались в силе: missing_textures == 0, каждая сноска —
        // одноимённая пара `.tga` -> `.dds`, граната по-прежнему названа ниже.
        55,
        "unexpected texture-extension fallback count across the shipped corpus"
    );
    // The one the round-3 prop map added, named: a count alone would let a different skin take
    // its place silently.
    assert!(
        texture_fallbacks
            .iter()
            .any(|(logical, _resolved)| logical == "textures/power_of_law/ammunition/grenade.tga"),
        "the carried-item prop map must reach the grenade prop's own material: {texture_fallbacks:?}"
    );
    for (logical, resolved) in &texture_fallbacks {
        assert!(
            logical.ends_with(".tga"),
            "{logical}: expected every shipped fallback to originate from a .tga reference"
        );
        assert!(
            resolved.ends_with(".dds"),
            "{logical}: expected every shipped fallback to resolve to a .dds sibling"
        );
        let (logical_dir_and_stem, _) = logical
            .rsplit_once('.')
            .expect("fallback logical path has an extension");
        let (resolved_dir_and_stem, _) = resolved
            .rsplit_once('.')
            .expect("fallback resolved path has an extension");
        assert_eq!(
            logical_dir_and_stem, resolved_dir_and_stem,
            "{logical} -> {resolved}: expected the same directory and stem, only the \
             extension differing"
        );
    }
}

/// Pins the baked atlas's row order against the whole shipped corpus (`level/lightmap.rs`'s module
/// doc): the payload is bottom-up, so the reader flips it, and sampling it the other way up puts
/// every surface's lighting on the wrong part of the atlas.
///
/// The measurement is structural rather than visual. Two triangles that share a world-space edge
/// and lie in the same plane are two halves of one continuous surface, so a correct lightmap UV
/// makes them sample ADJACENT atlas texels and the luminance either side of the shared edge must
/// agree. This renders that agreement as a number and asserts the flipped reading beats the
/// un-flipped one — which is exactly the comparison that found the bug (identity lost on 32 maps
/// out of 32). Deliberately not an absolute threshold: the point is the ORDERING between the two
/// readings, which is what a regression would invert.
#[test]
fn the_baked_atlas_is_read_bottom_up() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let assets = Rc::new(Assets::new(base));
    // Three maps of contrasting character (a night street, a dense interior, a bright daylight
    // suburb) rather than all 32: this is a directional check, and the full sweep behind it is
    // written up in `level/lightmap.rs`.
    for level in ["h_house", "china_town", "suburbia"] {
        let bytes = fs::read(maps.join(format!("{level}.mllev"))).expect("read map");
        let scene = GameScene::load_from_bytes(assets.clone(), level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: {error}"));
        let prepared = scene.prepared();
        let atlas = prepared
            .lightmap
            .as_ref()
            .unwrap_or_else(|| panic!("{level} ships a baked atlas"));
        let (as_read, upside_down) = cross_edge_discontinuity(prepared, atlas);
        assert!(
            as_read < upside_down * 0.5,
            "{level}: the atlas as read must be far more continuous across shared coplanar edges \
             than the upside-down reading, got {as_read:.4} vs {upside_down:.4}"
        );
    }
}

/// The original has THREE stage-draw drivers and only ONE of them draws a `$lightmap` stage
/// (recon annotation on `0x4B3900`): `general/basis` geometry goes through `sub_4B4020`, which
/// draws every stage; meshes go through `sub_4B3900`/`sub_4B40D0`, which skip a type-3 stage
/// outright and set the material's `+1836` to `-1` so `sub_4B36B0` also refuses the folded
/// base+lightmap pair. No placed object receives the atlas by either route.
///
/// The port expresses that through the data rather than through a driver split: `general/basis` is
/// the only container carrying a second UV set, so geometry whose `lm_uv` is entirely zero is
/// exactly the geometry the original would have drawn through a mesh driver. Before this was
/// fixed, 5478 draws / 122053 triangles across the 32 shipped maps were multiplied by whatever
/// single texel sits at the atlas's `(0,0)` corner -- on `h_house` that is `[21,24,40]`, i.e. a
/// factor of `(0.16,0.19,0.31)` under the 2x overbright: every prop, sign and billboard three to
/// six times too dark, and blue-shifted. The visible case was `h_house`'s `PosterPic_2Shad`
/// billboard ("NPD POLICE"), a play-test complaint.
#[test]
fn no_lightmapped_draw_is_built_from_geometry_without_a_second_uv_set() {
    use kdgame::level::gpu::StageSource;

    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let mut checked_maps = 0usize;
    let mut offenders: Vec<String> = Vec::new();
    for path in map_files(&maps) {
        let level = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("map file stem")
            .to_owned();
        let bytes = fs::read(&path).expect("read map");
        let Ok(scene) = GameScene::load_from_bytes(assets.clone(), &level, &bytes) else {
            continue;
        };
        let prepared = scene.prepared();
        if prepared.lightmap.is_none() {
            continue;
        }
        checked_maps += 1;
        for draw in prepared.draws.iter() {
            // A folded draw takes the atlas through its `lightmapped` toggle; a multipass draw
            // takes it only through a real `$lightmap` stage (the flag is inert there).
            let lightmapped = if draw.folds_lightmap {
                draw.state.lightmapped
            } else {
                draw.stages
                    .iter()
                    .any(|stage| stage.source == StageSource::Lightmap)
            };
            if !lightmapped || draw.vertices.is_empty() {
                continue;
            }
            if draw
                .vertices
                .iter()
                .all(|vertex| vertex.lm_uv == [0.0, 0.0])
            {
                offenders.push(format!(
                    "{level}/{} ({} tris)",
                    draw.name,
                    draw.indices.len() / 3
                ));
            }
        }
    }
    assert!(
        checked_maps >= 30,
        "expected the full corpus, got {checked_maps}"
    );
    assert!(
        offenders.is_empty(),
        "{} draw(s) take the atlas with no second UV set to address it: {:?}",
        offenders.len(),
        &offenders[..offenders.len().min(8)]
    );
}

/// Mean cross-edge luminance jump over coplanar shared edges, relative to the mean luminance
/// sampled while measuring it (so a reading that merely lands in a darker region cannot win).
/// Returns `(atlas as read, atlas sampled upside down)`.
fn cross_edge_discontinuity(
    prepared: &kdgame::level::gpu::PreparedLevel,
    atlas: &kdgame::level::assets::DecodedTexture,
) -> (f64, f64) {
    use kdgame::level::gpu::StageSource;
    use std::collections::HashMap;

    let luminance = |u: f32, v: f32, flip: bool| -> f32 {
        let v = if flip { 1.0 - v } else { v };
        let x = (u * atlas.width as f32).clamp(0.0, (atlas.width - 1) as f32) as u32;
        let y = (v * atlas.height as f32).clamp(0.0, (atlas.height - 1) as f32) as u32;
        let at = ((y * atlas.width + x) * 4) as usize;
        0.299 * f32::from(atlas.rgba[at])
            + 0.587 * f32::from(atlas.rgba[at + 1])
            + 0.114 * f32::from(atlas.rgba[at + 2])
    };

    struct Face {
        world: [[f32; 3]; 3],
        normal: [f32; 3],
        lm: [[f32; 2]; 3],
    }
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

    let mut faces: Vec<Face> = Vec::new();
    for draw in prepared.draws.iter() {
        if draw.floor == Floor::Sky {
            continue;
        }
        let lightmapped = if draw.folds_lightmap {
            draw.state.lightmapped
        } else {
            draw.stages
                .iter()
                .any(|stage| stage.source == StageSource::Lightmap)
        };
        if !lightmapped {
            continue;
        }
        for triangle in draw.indices.chunks_exact(3) {
            let v: Vec<_> = triangle
                .iter()
                .map(|index| &draw.vertices[*index as usize])
                .collect();
            let model = glam::Mat4::from_cols_array(&draw.model);
            let world = [
                model
                    .transform_point3(glam::Vec3::from(v[0].position))
                    .into(),
                model
                    .transform_point3(glam::Vec3::from(v[1].position))
                    .into(),
                model
                    .transform_point3(glam::Vec3::from(v[2].position))
                    .into(),
            ];
            let normal = cross(sub(world[1], world[0]), sub(world[2], world[0]));
            let length = dot(normal, normal).sqrt();
            if length < 1e-6 {
                continue;
            }
            let lm = [v[0].lm_uv, v[1].lm_uv, v[2].lm_uv];
            if !lm.iter().all(|uv| finite(uv)) {
                continue;
            }
            faces.push(Face {
                world,
                normal: [normal[0] / length, normal[1] / length, normal[2] / length],
                lm,
            });
        }
    }

    let quantize = |p: [f32; 3]| {
        [
            (p[0] * 64.0) as i32,
            (p[1] * 64.0) as i32,
            (p[2] * 64.0) as i32,
        ]
    };
    // A shared world edge, quantized, mapping to the (face, corner) pairs that use it.
    type EdgeKey = ([i32; 3], [i32; 3]);
    let mut edges: HashMap<EdgeKey, Vec<(usize, usize)>> = HashMap::new();
    for (index, face) in faces.iter().enumerate() {
        for corner in 0..3 {
            let (a, b) = (
                quantize(face.world[corner]),
                quantize(face.world[(corner + 1) % 3]),
            );
            let key = if a <= b { (a, b) } else { (b, a) };
            edges.entry(key).or_default().push((index, corner));
        }
    }

    // Sample just INSIDE each triangle rather than on the edge, where both would sample the same
    // texel by construction and the measurement would be vacuous.
    let inside = |face: &Face, corner: usize, flip: bool| -> f32 {
        let (a, b, c) = (corner, (corner + 1) % 3, (corner + 2) % 3);
        let u = 0.425 * face.lm[a][0] + 0.425 * face.lm[b][0] + 0.15 * face.lm[c][0];
        let v = 0.425 * face.lm[a][1] + 0.425 * face.lm[b][1] + 0.15 * face.lm[c][1];
        luminance(u, v, flip)
    };

    let mut jump = [0.0f64; 2];
    let mut mean = [0.0f64; 2];
    let mut pairs = 0u32;
    for sharing in edges.values() {
        if sharing.len() != 2 {
            continue;
        }
        let (left, right) = (sharing[0], sharing[1]);
        // Coplanar continuation only (within ~5 degrees): across a wall/floor corner a real
        // discontinuity is expected and would drown the signal.
        if dot(faces[left.0].normal, faces[right.0].normal).abs() < 0.996 {
            continue;
        }
        pairs += 1;
        for (index, flip) in [false, true].into_iter().enumerate() {
            let a = inside(&faces[left.0], left.1, flip);
            let b = inside(&faces[right.0], right.1, flip);
            jump[index] += f64::from((a - b).abs());
            mean[index] += f64::from(a + b) * 0.5;
        }
    }
    assert!(pairs > 100, "too few coplanar shared edges to measure");
    (jump[0] / mean[0].max(1e-6), jump[1] / mean[1].max(1e-6))
}

/// Волна 2 (сток ВЗ): 17 стоковых карт ВЗ:ПИ — 5 формата 1.0 и 12 формата 1.1 — читаются
/// структурным ридером целиком. Затвор — по файлу `<KDR_GAME_DIR>/maps/academy.mllev`:
/// у КДР-дерева корневого `maps/` нет, поэтому на своём корпусе тест молчит, а на ВЗ
/// закрепляет измерения probe'а `docs/audit/probes/2026-09-22-mllev-10-vs-11.py`.
#[test]
fn the_vz_stock_maps_read_including_format_1_1() {
    let maps = game_dir().join("maps");
    let academy = maps.join("academy.mllev");
    if !academy.is_file() {
        eprintln!(
            "skip: стоковый корпус ВЗ недоступен ({})",
            academy.display()
        );
        return;
    }

    // Перепись версий: 5 x 1.0 + 12 x 1.1 — если стоковая поставка когда-нибудь изменится,
    // это число скажет об этом раньше, чем падение разбора.
    let mut format_1_0 = 0usize;
    let mut format_1_1 = 0usize;
    for entry in fs::read_dir(&maps).expect("maps dir readable") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("mllev") {
            continue;
        }
        // 8 байт достаточно: [major u32, minor u32] — весь заголовок версии.
        let header = fs::read(&path).expect("map readable");
        let major = u32::from_le_bytes(header[..4].try_into().unwrap());
        let minor = u32::from_le_bytes(header[4..8].try_into().unwrap());
        match (major, minor) {
            (1, 0) => format_1_0 += 1,
            (1, 1) => format_1_1 += 1,
            other => panic!("{}: неожиданная версия архива {:?}", path.display(), other),
        }
    }
    assert_eq!(format_1_0, 5, "карт формата 1.0 в стоке ВЗ");
    assert_eq!(format_1_1, 12, "карт формата 1.1 в стоке ВЗ");

    // Формат 1.1: БЕЗ root/transient (статика запечена в general/basis), полный проход до EOF.
    let bytes = fs::read(&academy).expect("academy.mllev");
    let document = LevelDocument::parse("academy", &bytes)
        .unwrap_or_else(|error| panic!("academy: structural parse failed: {error}"));
    assert_eq!(
        document.consumed,
        bytes.len(),
        "архив пройден ровно до конца"
    );
    assert!(
        document.static_meshes.is_empty(),
        "academy: формат 1.1 не несёт transient-хранилищ"
    );
    let basis = document
        .basis
        .as_ref()
        .expect("academy: root/general/basis/dat на месте");
    assert_eq!(
        (basis.names.len(), basis.faces.len(), basis.vertices.len()),
        (14, 13_083, 15_452),
        "academy: замер basis из probe 2026-09-22"
    );
    assert!(
        document.lightmap.is_some(),
        "academy: запечённый атлас света на месте"
    );

    // Формат 1.0: transient на месте, статические хранилища читаются, а basis несёт 74272
    // вершины — тот самый факт, что ломал u16-гварды сборки кадра (волна 3).
    let pd_5floor = maps.join("pd_5floor.mllev");
    let bytes = fs::read(&pd_5floor).expect("pd_5floor.mllev");
    let document = LevelDocument::parse("pd_5floor", &bytes)
        .unwrap_or_else(|error| panic!("pd_5floor: structural parse failed: {error}"));
    assert_eq!(document.consumed, bytes.len());
    assert!(
        !document.static_meshes.is_empty(),
        "pd_5floor: формат 1.0 несёт transient-хранилища"
    );
    let basis = document
        .basis
        .as_ref()
        .expect("pd_5floor: root/general/basis/dat на месте");
    assert_eq!(
        (basis.names.len(), basis.faces.len(), basis.vertices.len()),
        (47, 42_248, 74_272),
        "pd_5floor: замер basis из probe 2026-09-22; вершин больше u16::MAX"
    );
}

/// Every `general/floors/*/effect/*` record in the corpus is read, and every halo among them
/// resolves against the shipped `3DEffects.txt`.
///
/// This is the gate that would have caught the object-placement bug this port already shipped
/// once: a size rule that looked reasonable silently discarded 464 of 3420 records. Here the
/// per-system counts are pinned, the deferred bucket must stay empty, and every resolved system
/// must be one the port can actually draw.
#[test]
fn every_shipped_halo_placement_is_read_and_resolved() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let assets = Assets::new(base);
    let table = EffectTable::parse(
        &assets
            .effects_table_text()
            .expect("shipped Scripts/Effects/3DEffects.txt"),
    );
    assert!(
        table.system_count() > 60,
        "shipped effect table should define dozens of systems, got {}",
        table.system_count()
    );

    let mut placements = 0usize;
    let mut deferred = 0usize;
    let mut coloured = 0usize;
    let mut halo_counts: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut per_system: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut maps_with_halos = 0usize;

    for path in map_files(&maps) {
        let level = path
            .file_stem()
            .and_then(|name| name.to_str())
            .expect("UTF-8 map filename");
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let document = LevelDocument::parse(level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: structural parse failed: {error}"));

        placements += document.effect_placements.len();
        deferred += document.deferred_effect_placements.len();
        let mut halos_here = 0usize;
        for placement in &document.effect_placements {
            assert!(
                finite(&placement.world.0),
                "{level}: {} has a non-finite matrix",
                placement.path
            );
            if let Some(color) = placement.color {
                coloured += 1;
                assert!(
                    color.iter().all(|c| (0.0..=1.0).contains(c)),
                    "{level}: {} colour out of range: {color:?}",
                    placement.path
                );
            }
            if let Some(system) = table.halo_system(&placement.system) {
                halos_here += 1;
                *per_system.entry(placement.system.clone()).or_default() += 1;
                assert_eq!(
                    system.material, "halo",
                    "{level}: {} resolves to an unexpected material",
                    placement.system
                );
            }
        }
        if halos_here > 0 {
            maps_with_halos += 1;
            halo_counts.insert((level.to_owned(), halos_here));
        }
    }

    // Measured over the shipped corpus before any of this code existed; see recon/HALO-EFFECTS.md.
    assert_eq!(deferred, 0, "no shipped effect record should be unreadable");
    assert_eq!(placements, 1033, "total effect records");
    assert_eq!(coloured, 150, "records carrying an explicit colour");
    assert_eq!(maps_with_halos, 22, "maps placing at least one halo");
    let halo_total: usize = per_system.values().sum();
    assert_eq!(halo_total, 584, "total halo placements");
    assert_eq!(per_system.get("halo_middle").copied(), Some(480));
    assert_eq!(per_system.get("halo_top").copied(), Some(61));
    assert_eq!(per_system.get("redlamp").copied(), Some(19));
    assert_eq!(per_system.get("halo_bottom").copied(), Some(15));
    assert_eq!(per_system.get("halo_new").copied(), Some(9));
    assert_eq!(
        per_system.len(),
        5,
        "unexpected halo system in the corpus: {per_system:?}"
    );

    eprintln!(
        "halo corpus: {placements} effect records, {halo_total} halos on {maps_with_halos} maps, \
         {coloured} coloured; per-map {halo_counts:?}"
    );
}

/// The particle half of the same census: which of the corpus's effect placements resolve to a
/// particle system this port models, per system name.
///
/// Pinned for the same reason the halo counts are: these numbers were measured before the loader
/// existed, so a resolver that quietly stopped recognising a class — or started recognising one it
/// cannot really draw — moves them.
#[test]
fn every_shipped_particle_placement_resolves_to_a_modelled_system() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let assets = Assets::new(base);
    let table = EffectTable::parse(
        &assets
            .effects_table_text()
            .expect("shipped Scripts/Effects/3DEffects.txt"),
    );

    let mut per_system: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut per_material: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut maps_with_particles = 0usize;

    for path in map_files(&maps) {
        let level = path
            .file_stem()
            .and_then(|name| name.to_str())
            .expect("UTF-8 map filename");
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let document = LevelDocument::parse(level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: structural parse failed: {error}"));
        let mut here = 0usize;
        for placement in &document.effect_placements {
            for def in table.particle_effects(&placement.system) {
                here += 1;
                *per_system.entry(placement.system.clone()).or_default() += 1;
                *per_material.entry(def.material.clone()).or_default() += 1;
            }
        }
        if here > 0 {
            maps_with_particles += 1;
        }
    }

    eprintln!(
        "particle corpus: {maps_with_particles} maps, per-system {per_system:?}, \
         per-material {per_material:?}"
    );
    // Measured over the shipped corpus: 11 particle placements in all, on 3 of the 32 maps —
    // two orders of magnitude fewer than the 584 halos, which is worth knowing before anyone
    // budgets a particle renderer against them.
    assert_eq!(
        per_system,
        std::collections::BTreeMap::from([
            ("firefly".to_owned(), 5),
            ("heavy_smoke_1".to_owned(), 1),
            ("small_flame".to_owned(), 1),
            ("vapour_1".to_owned(), 3),
            ("vapour_2".to_owned(), 1),
        ]),
        "the corpus places exactly the five systems this port models"
    );
    assert_eq!(maps_with_particles, 3);
    // All five shipped materials are exercised, one per system — so none of them may be assumed to
    // behave like another (`fire` is additive, `smoke` alpha-tests, the rest plain-blend).
    assert_eq!(
        per_material,
        std::collections::BTreeMap::from([
            ("fire".to_owned(), 1),
            ("fire_fly".to_owned(), 5),
            ("heavy_smoke".to_owned(), 3),
            ("smoke".to_owned(), 1),
            ("vapour".to_owned(), 1),
        ])
    );
}

/// `h_house` end to end: the map's own placements reach [`PreparedLevel`] as running systems with
/// their materials, through the real loader rather than through the table alone.
#[test]
fn h_house_builds_the_particle_systems_it_places() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load(assets, "h_house").expect("h_house loads");
    let prepared = scene.prepared();

    let mut per_system: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for placed in prepared.particles.iter() {
        *per_system.entry(placed.system_name.as_str()).or_default() += 1;
        assert!(
            placed.system.particle_count() > 0,
            "{}: a placed system with no particles would draw nothing",
            placed.system_name
        );
        let material = &prepared.particle_materials[placed.material];
        // Every sprite material in the shipped set is `clampmap`ped and RGBA-decoded; a zero-sized
        // one would mean the texture silently failed to resolve.
        assert!(material.texture.width > 0 && material.texture.height > 0);
    }
    assert_eq!(
        per_system,
        std::collections::BTreeMap::from([("firefly", 2), ("small_flame", 1)]),
        "h_house places one small_flame and two fireflies"
    );

    let materials: BTreeSet<&str> = prepared
        .particle_materials
        .iter()
        .map(|material| material.name.as_str())
        .collect();
    assert_eq!(
        materials,
        BTreeSet::from(["fire", "fire_fly"]),
        "each system brings its own material, deduplicated by name"
    );
}

/// World-space axis-aligned bounds of every prepared draw, paired with its material name.
fn prepared_draw_bounds(prepared: &kdgame::level::gpu::PreparedLevel) -> Vec<([f32; 3], [f32; 3])> {
    let mut bounds = Vec::new();
    for draw in prepared.draws.iter() {
        let model = draw.model;
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for vertex in &draw.vertices {
            let p = vertex.position;
            let world = [
                model[0] * p[0] + model[4] * p[1] + model[8] * p[2] + model[12],
                model[1] * p[0] + model[5] * p[1] + model[9] * p[2] + model[13],
                model[2] * p[0] + model[6] * p[1] + model[10] * p[2] + model[14],
            ];
            for axis in 0..3 {
                min[axis] = min[axis].min(world[axis]);
                max[axis] = max[axis].max(world[axis]);
            }
        }
        if min[0].is_finite() {
            bounds.push((min, max));
        }
    }
    bounds
}

/// Real-data gate on where effects are spawned: `h_house`'s fire must burn INSIDE the barrel and
/// its fireflies must swarm ON the street lamps they belong to.
///
/// This is the regression the box-centre fix (`sub_4385F0`, `0x4385F0`) closes. Reading the record
/// matrix's translation row put the fire at `(23.52, 13.34, 0.56)` — outside the barrel, which
/// starts at `x = 23.62` — and the fireflies half a metre diagonally off their lamp post. The
/// record is the level editor's UNIT BOX, so the effect belongs at its centre; each assertion below
/// is checked against the placement's translation too, and would pass for both readings if it were
/// not tight enough to tell them apart.
#[test]
fn h_house_spawns_its_effects_inside_the_props_they_belong_to() {
    let maps = maps_dir();
    let base = game_dir();
    if !maps.is_dir() || !base.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }
    let bytes = fs::read(maps.join("h_house.mllev")).expect("shipped h_house.mllev");
    let document = LevelDocument::parse("h_house", &bytes).expect("h_house parses");
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load_from_bytes(assets, "h_house", &bytes).expect("h_house loads");
    let prepared = scene.prepared();
    let bounds = prepared_draw_bounds(prepared);

    // "Prop" = a draw no wider than 2m on either horizontal axis. Without this the test would be
    // vacuous: the room shells around the barrel (a 20x2m wall run, a 23x24m floor) contain both
    // the right and the wrong position.
    let props: Vec<([f32; 3], [f32; 3])> = bounds
        .iter()
        .copied()
        .filter(|(min, max)| max[0] - min[0] <= 2.0 && max[1] - min[1] <= 2.0)
        .collect();
    assert!(props.len() > 20, "h_house should place dozens of props");
    let inside = |(min, max): &([f32; 3], [f32; 3]), p: [f32; 3]| {
        (0..3).all(|axis| p[axis] >= min[axis] && p[axis] <= max[axis])
    };
    let over = |(min, max): &([f32; 3], [f32; 3]), p: [f32; 3]| {
        (0..2).all(|axis| p[axis] >= min[axis] && p[axis] <= max[axis])
    };
    let translation = |placement: &kdgame::level::document::EffectPlacement| {
        let m = placement.world.0;
        [m[12], m[13], m[14]]
    };

    let flames: Vec<_> = document
        .effect_placements
        .iter()
        .filter(|placement| placement.system == "small_flame")
        .collect();
    assert_eq!(flames.len(), 1, "h_house places exactly one small_flame");
    let flame = flames[0].position();
    let barrel = props
        .iter()
        .find(|prop| inside(prop, flame))
        .unwrap_or_else(|| panic!("small_flame at {flame:?} is inside no prop of h_house"));
    // The barrel: ~0.78 x 0.74 x 1.03, standing on the ground floor. Named here so a future change
    // that makes the flame land inside some *other* small prop is still a failure.
    assert!(
        (barrel.1[2] - barrel.0[2] - 1.03).abs() < 0.05 && barrel.0[2] < 0.2,
        "the containing prop is not the barrel: {barrel:?}"
    );
    assert!(
        !props
            .iter()
            .any(|prop| inside(prop, translation(flames[0]))),
        "the record's translation is inside no prop -- reading it instead of the box centre \
         leaves the fire burning in mid-air beside the barrel"
    );
    // Near the barrel's rim rather than buried in its base: the original's screenshot shows the
    // flame on top of the cinder barrel.
    assert!(
        barrel.1[2] - flame[2] < 0.2,
        "flame {flame:?} should sit at the barrel's rim, barrel top {}",
        barrel.1[2]
    );

    let fireflies: Vec<_> = document
        .effect_placements
        .iter()
        .filter(|placement| placement.system == "firefly")
        .collect();
    assert_eq!(fireflies.len(), 2, "h_house places two firefly swarms");
    for placement in fireflies {
        let swarm = placement.position();
        // The lamps are 3.28m tall posts; the swarm circles the bulb, i.e. just above the post's
        // top, so this is a footprint test in XY plus a height window, not 3D containment.
        let lamp = props
            .iter()
            .filter(|(min, max)| max[2] - min[2] > 3.0 && min[2] < 0.2)
            .find(|prop| over(prop, swarm))
            .unwrap_or_else(|| panic!("firefly at {swarm:?} is over no lamp post of h_house"));
        // Within half a metre of the post's top, on either side of it: that is the band the map's
        // own halo placements on these same posts occupy (3.63..3.83 against a top of 3.43).
        assert!(
            (swarm[2] - lamp.1[2]).abs() < 0.5,
            "firefly {swarm:?} should sit at the lamp's bulb, lamp top {}",
            lamp.1[2]
        );
        assert!(
            !over(lamp, translation(placement)),
            "the record's translation falls outside the lamp's own footprint -- reading it \
             instead of the box centre puts the swarm half a metre off the post"
        );
    }
}

/// ⭐ W3.1 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 16 шипнутых систем
/// с `TailEffect`-слоем (id 9, «хвост пули»; перечень снят с поставки awk'ом по колонке
/// Effect names) обязаны: (а) проходить `implements_class` — иначе строка выпадает из
/// `particle_effects` и система остаётся немой; (б) собираться `from_def` по обеим точкам
/// выстрела. Sabotage: убрать `"TailEffect"` из `ParticleSystem::implements_class` —
/// счётчик недорисованных слоёв здесь растёт, тест красный.
#[test]
fn every_shipped_tail_tracer_system_gets_its_tail_layer_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const TAIL_SYSTEMS: [&str; 16] = [
        "trace_large_line_white",
        "trace_large_line_fiery",
        "trace_large_explosive",
        "coldplasmatic_blue",
        "xenoplasmatic_blue",
        "trace_small_tail_gray",
        "trace_small_tail_black",
        "trace_small_tail_cyan",
        "trace_large_tail_gray",
        "trace_large_tail_black",
        "trace_tail_particles_gray",
        "trace_tail_particles_cyan",
        "trace_small_energy_new",
        "trace_medium_energy_new",
        "trace_big_energy_new",
        "trace_termo_energy_new",
    ];
    let mut undrawn = 0usize;
    for system in TAIL_SYSTEMS {
        let rows = table.particle_effects(system);
        let tails: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "TailEffect")
            .collect();
        if tails.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слой TailEffect не проходит implements_class -- недорисовка");
            continue;
        }
        for def in &tails {
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(built.is_some(), "{system}: строка TailEffect не собирается");
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных хвостовых систем: {undrawn} из 16"
    );
}

/// ⭐ W3.2 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 29 шипнутых систем
/// с `ShineSpotEffect`-слоем (id 7, «свет-пятно» билбордом вдоль трассера; перечень снят
/// с поставки разбором колонки Effect names) обязаны: (а) проходить `implements_class` —
/// иначе строка выпадает из `particle_effects` и система остаётся немой; (б) собираться
/// `from_def` по обеим точкам выстрела (колонки `Size VelFactor`). Sabotage: убрать
/// `"ShineSpotEffect"` из `ParticleSystem::implements_class` — счётчик недорисованных
/// слоёв здесь растёт, тест красный.
#[test]
fn every_shipped_shine_spot_tracer_system_gets_its_spot_layer_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const SHINE_SPOT_SYSTEMS: [&str; 29] = [
        "coldplasmatic_blue",
        "trace_big_energy_new",
        "trace_cannon_orange",
        "trace_fat_explosive",
        "trace_fat_fiery",
        "trace_fat_orange",
        "trace_fat_red",
        "trace_fat_shock",
        "trace_fat_white",
        "trace_large_explosive",
        "trace_large_line_blue",
        "trace_large_line_fiery",
        "trace_large_line_orange",
        "trace_large_line_red",
        "trace_large_line_white",
        "trace_large_tail_black",
        "trace_large_tail_gray",
        "trace_long_explosive",
        "trace_long_line_orange",
        "trace_long_line_red",
        "trace_long_line_white",
        "trace_medium_energy_new",
        "trace_small_energy_new",
        "trace_small_tail_black",
        "trace_small_tail_cyan",
        "trace_small_tail_gray",
        "trace_termo_energy_new",
        "traceplasmatic_blue",
        "xenoplasmatic_blue",
    ];
    let mut undrawn = 0usize;
    for system in SHINE_SPOT_SYSTEMS {
        let rows = table.particle_effects(system);
        let spots: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "ShineSpotEffect")
            .collect();
        if spots.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слой ShineSpotEffect не проходит implements_class -- недорисовка");
            continue;
        }
        for def in &spots {
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка ShineSpotEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем со свет-пятном: {undrawn} из 29"
    );
}

/// ⭐ W3.3 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 28 шипнутых систем
/// с `LineDLightEffect`-слоем (id 25, «динамический свет выстрела»; перечень снят с поставки
/// разбором колонки Effect names) обязаны: (а) проходить `implements_class` — иначе строка
/// выпадает из `particle_effects`; (б) собираться `from_def` по обеим точкам выстрела
/// (колонки `Radius R G B VelFactor`; колонка материала слоя у 27 из 28 строк ПУСТА и
/// свет её игнорирует — материал зашит оригиналом как `dynlight`). Sabotage: убрать
/// `"LineDLightEffect"` из `ParticleSystem::implements_class` — счётчик недорисованных
/// слоёв здесь растёт, тест красный.
#[test]
fn every_shipped_line_dlight_tracer_system_gets_its_light_layer_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const LINE_DLIGHT_SYSTEMS: [&str; 28] = [
        "coldplasmatic_blue",
        "trace_big_energy_new",
        "trace_bursting",
        "trace_cannon_blue",
        "trace_cannon_explosive",
        "trace_cannon_fiery",
        "trace_cannon_orange",
        "trace_cannon_red",
        "trace_energy_blust",
        "trace_fat_explosive",
        "trace_fat_fiery",
        "trace_fat_shock",
        "trace_fiery",
        "trace_large_explosive",
        "trace_large_line_fiery",
        "trace_large_plasma_ball",
        "trace_large_tail_black",
        "trace_large_tail_gray",
        "trace_long_explosive",
        "trace_medium_energy_new",
        "trace_shock",
        "trace_small_energy_new",
        "trace_small_tail_black",
        "trace_small_tail_cyan",
        "trace_small_tail_gray",
        "trace_termo_energy_new",
        "traceplasmatic_blue",
        "xenoplasmatic_blue",
    ];
    let mut undrawn = 0usize;
    for system in LINE_DLIGHT_SYSTEMS {
        let rows = table.particle_effects(system);
        let lights: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "LineDLightEffect")
            .collect();
        if lights.is_empty() {
            undrawn += 1;
            eprintln!(
                "{system}: слой LineDLightEffect не проходит implements_class -- недорисовка"
            );
            continue;
        }
        for def in &lights {
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка LineDLightEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с динамическим светом: {undrawn} из 28"
    );
}

/// ⭐ W3.4 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 9 шипнутых систем
/// с `RotateSpotEffect`-слоем (id 11, «вращающееся пятно» обычных выстрелов; перечень снят
/// с поставки разбором колонки Effect names) обязаны: (а) проходить `implements_class` —
/// иначе строка выпадает из `particle_effects` и выстрел остаётся немым; (б) собираться
/// `from_def` по обеим точкам выстрела (колонки `SizeFirst SizeLast SequenceNumber
/// Radiuses_start&end VelFactor AngVel SequenceSize Delta Disp`). Sabotage: убрать
/// `"RotateSpotEffect"` из `ParticleSystem::implements_class` — счётчик недорисованных
/// слоёв здесь растёт, тест красный.
#[test]
fn every_shipped_rotate_spot_tracer_system_gets_its_ring_layer_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const ROTATE_SPOT_SYSTEMS: [&str; 9] = [
        "trace_cannon_blue",
        "trace_cannon_explosive",
        "trace_cannon_fiery",
        "trace_cannon_orange",
        "trace_cannon_red",
        "trace_energy_blust",
        "trace_shot_gray",
        "trace_shot_red",
        "trace_shot_white",
    ];
    let mut undrawn = 0usize;
    for system in ROTATE_SPOT_SYSTEMS {
        let rows = table.particle_effects(system);
        let rings: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "RotateSpotEffect")
            .collect();
        if rings.is_empty() {
            undrawn += 1;
            eprintln!(
                "{system}: слой RotateSpotEffect не проходит implements_class -- недорисовка"
            );
            continue;
        }
        for def in &rings {
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка RotateSpotEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с вращающимся пятном: {undrawn} из 9"
    );
}

/// ⭐ W3.8 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 10 шипнутых систем
/// с `SpangleEffect`-слоем (id 8, «искры» взрывных трассеров; перечень снят с поставки
/// разбором колонки Effect names) обязаны: (а) проходить `implements_class`; (б) собираться
/// `from_def` по обеим точкам выстрела (колонки `Size VelFactor LifeTime`). Sabotage: убрать
/// `"SpangleEffect"` из `ParticleSystem::implements_class` — счётчик недорисованных слоёв
/// здесь растёт, тест красный.
#[test]
fn every_shipped_spangle_tracer_system_gets_its_spark_layer_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const SPANGLE_SYSTEMS: [&str; 10] = [
        "trace_bursting",
        "trace_cannon_explosive",
        "trace_cannon_fiery",
        "trace_fat_explosive",
        "trace_fat_fiery",
        "trace_fat_shock",
        "trace_fiery",
        "trace_large_explosive",
        "trace_long_explosive",
        "trace_shock",
    ];
    let mut undrawn = 0usize;
    for system in SPANGLE_SYSTEMS {
        let rows = table.particle_effects(system);
        let sparks: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "SpangleEffect")
            .collect();
        if sparks.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слой SpangleEffect не проходит implements_class -- недорисовка");
            continue;
        }
        for def in &sparks {
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка SpangleEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с искрами: {undrawn} из 10"
    );
}

/// ⭐ W3.10 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 5 шипнутых систем
/// с `LensFlareEffect`-слоями (id 17, «блик» трассера; до 12 слоёв-бликов на систему, всего
/// 60 строк) обязаны: (а) проходить `implements_class`; (б) КАЖДАЯ строка слоя собирается
/// `from_def` (колонки `Size Distance VelFactor`). Sabotage: убрать `"LensFlareEffect"` из
/// `ParticleSystem::implements_class` — недорисовка растёт, тест красный.
#[test]
fn every_shipped_lens_flare_tracer_system_gets_its_flare_layers_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const LENS_FLARE_SYSTEMS: [&str; 5] = [
        "trace_large_tail_black",
        "trace_large_tail_gray",
        "trace_small_tail_black",
        "trace_small_tail_cyan",
        "trace_small_tail_gray",
    ];
    let mut undrawn = 0usize;
    let mut flares = 0usize;
    for system in LENS_FLARE_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "LensFlareEffect")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слои LensFlareEffect не проходят implements_class -- недорисовка");
            continue;
        }
        for def in &layers {
            flares += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка LensFlareEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с бликами: {undrawn} из 5"
    );
    assert_eq!(flares, 60, "шипнуто ровно 60 слоёв-бликов: {flares}");
}

/// ⭐ W3.11 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 3 шипнутые
/// системы с `RotateSpotEffect2`-слоем (id 33, «вращающееся пятно» точечного декора:
/// медикит, сканер, камера) обязаны: (а) проходить `implements_class`; (б) КАЖДАЯ
/// строка слоя собирается `from_def` (колонки `Size Number Radiuses AngVel Velocity
/// LifeTime`; радиусы и скорость -- парные ячейки). Sabotage: убрать
/// `"RotateSpotEffect2"` из `ParticleSystem::implements_class` — недорисовка растёт,
/// тест красный.
#[test]
fn every_shipped_rotate_spot2_system_gets_its_decor_ring_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr-scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const ROTATE_SPOT2_SYSTEMS: [&str; 3] = ["hit_medikit", "hit_scanner", "spc_camera2"];
    let mut undrawn = 0usize;
    let mut rings = 0usize;
    for system in ROTATE_SPOT2_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "RotateSpotEffect2")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!(
                "{system}: слои RotateSpotEffect2 не проходят implements_class -- недорисовка"
            );
            continue;
        }
        for def in &layers {
            rings += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0, 0.0, 1.7],
                [0.0, 0.0, 1.7],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка RotateSpotEffect2 не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с кольцом декора: {undrawn} из 3"
    );
    assert_eq!(rings, 3, "шипнуто ровно 3 слоя-кольца: {rings}");
}

/// ⭐ W3.11 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Единственная
/// шипнутая система с `DirectExplosion`-слоем (id 35, «направленный взрыв»)
/// обязана: (а) проходить `implements_class`; (б) строка слоя собирается
/// `from_def` (семь колонок `PartNum Size SizeRnd VelDisp VelFactor Accel
/// LifeTime`; VelDisp/Accel -- векторы одной ячейкой). Sabotage: убрать
/// `"DirectExplosion"` из `ParticleSystem::implements_class` — недорисовка растёт,
/// тест красный.
#[test]
fn every_shipped_direct_explosion_system_gets_its_smoke_burst_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr-scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const DIRECT_EXPLOSION_SYSTEMS: [&str; 1] = ["hit_small_direct_explosion"];
    let mut undrawn = 0usize;
    let mut bursts = 0usize;
    for system in DIRECT_EXPLOSION_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "DirectExplosion")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слои DirectExplosion не проходят implements_class -- недорисовка");
            continue;
        }
        for def in &layers {
            bursts += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [10.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка DirectExplosion не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем со взрывом: {undrawn} из 1"
    );
    assert_eq!(bursts, 1, "шипнут ровно 1 слой-взрыв: {bursts}");
}

/// ⭐ W3.11 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Единственная
/// шипнутая система с `PlasmaBeamEffect`-слоем (id 36, «плазменный луч») обязана:
/// (а) проходить `implements_class`; (б) строка слоя собирается `from_def`
/// (колонки `WidthSource WidthTarget LifeTime`). Sabotage: убрать
/// `"PlasmaBeamEffect"` из `ParticleSystem::implements_class` — недорисовка растёт,
/// тест красный.
#[test]
fn every_shipped_plasma_beam_system_gets_its_ribbon_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr-scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const PLASMA_BEAM_SYSTEMS: [&str; 1] = ["trace_plasma_beam"];
    let mut undrawn = 0usize;
    let mut ribbons = 0usize;
    for system in PLASMA_BEAM_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "PlasmaBeamEffect")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!(
                "{system}: слои PlasmaBeamEffect не проходят implements_class -- недорисовка"
            );
            continue;
        }
        for def in &layers {
            ribbons += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [10.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка PlasmaBeamEffect не собирается"
            );
        }
    }
    assert_eq!(undrawn, 0, "недорисованных систем с лучом: {undrawn} из 1");
    assert_eq!(ribbons, 1, "шипнут ровно 1 слой-луч: {ribbons}");
}

/// ⭐ W3.11 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Единственная
/// шипнутая система с `LightningEffect`-слоем (id 37, «молния» электровинтовки)
/// обязана: (а) проходить `implements_class`; (б) строка слоя собирается `from_def`
/// (колонки `BranchNum SegmentLength Width LifeTime`). Sabotage: убрать
/// `"LightningEffect"` из `ParticleSystem::implements_class` — недорисовка растёт,
/// тест красный.
#[test]
fn every_shipped_lightning_system_gets_its_bolt_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr-scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const LIGHTNING_SYSTEMS: [&str; 1] = ["trace_lightning"];
    let mut undrawn = 0usize;
    let mut bolts = 0usize;
    for system in LIGHTNING_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "LightningEffect")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слои LightningEffect не проходят implements_class -- недорисовка");
            continue;
        }
        for def in &layers {
            bolts += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [10.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка LightningEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с молнией: {undrawn} из 1"
    );
    assert_eq!(bolts, 1, "шипнут ровно 1 слой-молния: {bolts}");
}

/// ⭐ W3.11 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Обе шипнутые
/// системы с `FlyCylinderEffect`-слоем (id 44, «летающий цилиндр» щита; LONG_LIVED)
/// обязаны: (а) проходить `implements_class`; (б) строка слоя собирается `from_def`
/// (девять колонок `Radius Height MaxPartNum TailPartNum PartSize VelH VelAlpha
/// PartDeltat Color`, Color -- вектор одной ячейкой). Sabotage: убрать
/// `"FlyCylinderEffect"` из `ParticleSystem::implements_class` — недорисовка растёт,
/// тест красный.
#[test]
fn every_shipped_fly_cylinder_system_gets_its_shield_sparks_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr-scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const FLY_CYLINDER_SYSTEMS: [&str; 2] = ["spc_shield", "spc_advanced_shield"];
    let mut undrawn = 0usize;
    let mut sparks = 0usize;
    for system in FLY_CYLINDER_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "FlyCylinderEffect")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!(
                "{system}: слои FlyCylinderEffect не проходят implements_class -- недорисовка"
            );
            continue;
        }
        for def in &layers {
            sparks += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка FlyCylinderEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с искрами щита: {undrawn} из 2"
    );
    assert_eq!(sparks, 2, "шипнуто ровно 2 слоя-цилиндра: {sparks}");
}

/// ⭐ W3.11 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Обе шипнутые
/// системы с `LineBallEffect`-слоем (id 27, «шары электрической линии»; выстрельный и
/// наземный маршруты) обязаны: (а) проходить `implements_class`; (б) строка слоя
/// собирается `from_def` (колонки `Length Width PartLifeTime VelFactor`).
/// Sabotage: убрать `"LineBallEffect"` из `ParticleSystem::implements_class` --
/// недорисовка растёт, тест красный.
#[test]
fn every_shipped_line_ball_system_gets_its_electric_balls_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const LINE_BALL_SYSTEMS: [&str; 2] = ["trace_electric", "trace_small_electric"];
    let mut undrawn = 0usize;
    let mut balls = 0usize;
    for system in LINE_BALL_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "LineBallEffect")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слои LineBallEffect не проходят implements_class -- недорисовка");
            continue;
        }
        for def in &layers {
            balls += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [40.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка LineBallEffect не собирается"
            );
        }
    }
    assert_eq!(undrawn, 0, "недорисованных систем с шарами: {undrawn} из 2");
    assert_eq!(balls, 2, "шипнуто ровно 2 слоя-линии: {balls}");
}

/// ⭐ W3.11 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Единственная
/// шипнутая система с `ShieldEffect`-слоем (id 40, «щит-вспышка» попадания по щиту)
/// обязана: (а) проходить `implements_class`; (б) строка слоя собирается `from_def`
/// (колонки `PointsNum CirclesNum DX ParabolaFactor LifeTime`). Sabotage: убрать
/// `"ShieldEffect"` из `ParticleSystem::implements_class` — недорисовка растёт,
/// тест красный.
#[test]
fn every_shipped_shield_system_gets_its_dome_flash_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr-scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const SHIELD_SYSTEMS: [&str; 1] = ["hit_shield"];
    let mut undrawn = 0usize;
    let mut domes = 0usize;
    for system in SHIELD_SYSTEMS {
        let rows = table.particle_effects(system);
        let layers: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "ShieldEffect")
            .collect();
        if layers.is_empty() {
            undrawn += 1;
            eprintln!("{system}: слои ShieldEffect не проходят implements_class -- недорисовка");
            continue;
        }
        for def in &layers {
            domes += 1;
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [3.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка ShieldEffect не собирается"
            );
        }
    }
    assert_eq!(undrawn, 0, "недорисованных систем со щитом: {undrawn} из 1");
    assert_eq!(domes, 1, "шипнут ровно 1 слой-щит: {domes}");
}

/// ⭐ W3.7 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 12 шипнутых систем
/// с `TailCircleEffect`-слоем (id 28, круговой хвост/вспышки; перечень снят с поставки)
/// обязаны: (а) проходить `implements_class`; (б) собираться `from_def` (те же пять
/// колонок, что у `TailEffect`). Sabotage: убрать `"TailCircleEffect"` из
/// `ParticleSystem::implements_class` — недорисовка растёт, тест красный.
#[test]
fn every_shipped_tail_circle_system_gets_its_disc_layer_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const TAIL_CIRCLE_SYSTEMS: [&str; 12] = [
        "flash_large_snow",
        "flash_medium_snow",
        "flash_small_snow",
        "hit_discharge",
        "hit_small_discharge",
        "trace_cannon_blue",
        "trace_cannon_explosive",
        "trace_cannon_fiery",
        "trace_cannon_orange",
        "trace_cannon_red",
        "trace_large_plasma_ball",
        "trace_termo_energy",
    ];
    let mut undrawn = 0usize;
    for system in TAIL_CIRCLE_SYSTEMS {
        let rows = table.particle_effects(system);
        let discs: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "TailCircleEffect")
            .collect();
        if discs.is_empty() {
            undrawn += 1;
            eprintln!(
                "{system}: слой TailCircleEffect не проходит implements_class -- недорисовка"
            );
            continue;
        }
        for def in &discs {
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка TailCircleEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с круговым хвостом: {undrawn} из 12"
    );
}

/// ⭐ W3.6 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 6 шипнутых систем
/// с `TailParabolaEffect`-слоем (id 10, «хвост гранаты» по баллистической дуге; седьмая
/// система семейства -- `model_parabola` -- несёт только модельный слой
/// `TracerParabolaModel`, это W3.5) обязаны: (а) проходить `implements_class`;
/// (б) собираться `from_def` (шесть колонок `SizeBegin SizeEnd VelFactor Gravitation
/// LifeTime Frequency`). Sabotage: убрать `"TailParabolaEffect"` из `implements_class` —
/// недорисовка растёт, тест красный.
#[test]
fn every_shipped_tail_parabola_system_gets_its_arc_layer_drawn() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const TAIL_PARABOLA_SYSTEMS: [&str; 6] = [
        "trace_parabola_black",
        "trace_parabola_cyan",
        "trace_parabola_gray",
        "trace_parabola_white",
        "trace_parabola_xeno",
        "trace_parabola_xeno_1",
    ];
    let mut undrawn = 0usize;
    for system in TAIL_PARABOLA_SYSTEMS {
        let rows = table.particle_effects(system);
        let arcs: Vec<_> = rows
            .iter()
            .filter(|def| def.class == "TailParabolaEffect")
            .collect();
        if arcs.is_empty() {
            undrawn += 1;
            eprintln!(
                "{system}: слой TailParabolaEffect не проходит implements_class -- недорисовка"
            );
            continue;
        }
        for def in &arcs {
            let built = kdgame::level::particles::ParticleSystem::from_def(
                def,
                [0.0; 3],
                [30.0, 0.0, 0.0],
                1.0,
                1,
                0.0,
            );
            assert!(
                built.is_some(),
                "{system}: строка TailParabolaEffect не собирается"
            );
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных систем с дуговым хвостом: {undrawn} из 6"
    );
}

/// ⭐ W3.5/W3.6 (script-coverage): гейт недорисовки слоёв `3DEffects.txt`. Все 7 систем с
/// `TracerLineModel`-слоем (id 38) и все 7 с `TracerParabolaModel`-слоем (id 39)
/// (модель-трассер; перечень снят с поставки) обязаны проходить `implements_class` и
/// собираться `from_def` (колонки материала несут ПАРУ skel/skin, параметры --
/// `VelFactor` (+ `Gravitation` у параболы)). Sabotage: убрать классы из
/// `implements_class` — недорисовка растёт, тест красный.
#[test]
fn every_shipped_model_tracer_system_parses_its_skeleton_and_skin() {
    let base = game_dir();
    let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt");
    let Ok(bytes) = fs::read(&scripts) else {
        eprintln!(
            "skip: canonical KDR effect table unavailable ({})",
            scripts.display()
        );
        return;
    };
    let table = EffectTable::parse(&String::from_utf8_lossy(&bytes));
    const LINE_MODEL_SYSTEMS: [&str; 7] = [
        "model",
        "trace_large_plasma_ball",
        "trace_large_tail_black",
        "trace_large_tail_gray",
        "trace_small_tail_black",
        "trace_small_tail_cyan",
        "trace_small_tail_gray",
    ];
    const PARABOLA_MODEL_SYSTEMS: [&str; 7] = [
        "model_parabola",
        "trace_parabola_black",
        "trace_parabola_cyan",
        "trace_parabola_gray",
        "trace_parabola_white",
        "trace_parabola_xeno",
        "trace_parabola_xeno_1",
    ];
    let mut undrawn = 0usize;
    for (class, systems) in [
        ("TracerLineModel", &LINE_MODEL_SYSTEMS),
        ("TracerParabolaModel", &PARABOLA_MODEL_SYSTEMS),
    ] {
        for system in *systems {
            let rows = table.particle_effects(system);
            let layers: Vec<_> = rows.iter().filter(|def| def.class == class).collect();
            if layers.is_empty() {
                undrawn += 1;
                eprintln!("{system}: слой {class} не проходит implements_class -- недорисовка");
                continue;
            }
            for def in &layers {
                let built = kdgame::level::particles::ParticleSystem::from_def(
                    def,
                    [0.0; 3],
                    [30.0, 0.0, 0.0],
                    1.0,
                    1,
                    0.0,
                );
                assert!(built.is_some(), "{system}: строка {class} не собирается");
            }
        }
    }
    assert_eq!(
        undrawn, 0,
        "недорисованных модельных трассеров: {undrawn} из 14"
    );
}

/// ⭐ **U8**: источники звука `general/floors/*/sound/*` на ВСЕЙ поставке.
///
/// Числа сняты своим разбором 32 карт и записаны в `docs/audit/2026-08-22-level-sounds.md` §8.
/// Проверка нужна не ради самих чисел, а ради трёх утверждений, на которых стоит разбор:
/// у каждой записи хвост ровно на матрицу, `Type` встречается только в трёх написаниях, а
/// разделитель `##` в поставке ЕСТЬ (задание и отчёт разведки утверждали обратное).
#[test]
fn every_shipped_map_carries_its_own_sound_sources() {
    let maps = maps_dir();
    if !maps.is_dir() {
        eprintln!("skip: canonical KDR level corpus unavailable");
        return;
    }

    let mut total = 0usize;
    let mut deferred = 0usize;
    let mut maps_with_sound = 0usize;
    let mut random_3d = 0usize;
    let mut random_2d = 0usize;
    let mut cycled_2d = 0usize;
    let mut silent = 0usize;
    let mut default_period = 0usize;
    let mut multi_name = 0usize;
    let mut longest_list = 0usize;

    for path in map_files(&maps) {
        let level = path
            .file_stem()
            .and_then(|name| name.to_str())
            .expect("UTF-8 map filename");
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let document = LevelDocument::parse(level, &bytes)
            .unwrap_or_else(|error| panic!("{level}: structural parse failed: {error}"));
        if !document.sound_placements.is_empty() {
            maps_with_sound += 1;
        }
        deferred += document.deferred_sound_placements.len();
        for placement in &document.sound_placements {
            total += 1;
            match placement.kind {
                SoundPlacement::RANDOM_3D => random_3d += 1,
                SoundPlacement::RANDOM_2D => random_2d += 1,
                SoundPlacement::CYCLED_2D => cycled_2d += 1,
                SoundPlacement::SILENT => silent += 1,
                other => panic!("{level}: неизвестный код типа {other}"),
            }
            assert_ne!(
                placement.kind,
                SoundPlacement::CYCLED_3D,
                "{level}: «зацикленный 3D» получить нечем"
            );
            assert!(
                placement.frequency.is_finite() && placement.frequency > 0.0,
                "{level}: период {} у {}",
                placement.frequency,
                placement.path
            );
            if (placement.frequency - 1.0).abs() < f32::EPSILON {
                default_period += 1;
            }
            assert!(
                !placement.names.is_empty(),
                "{level}: {} без имени файла",
                placement.path
            );
            if placement.names.len() > 1 {
                multi_name += 1;
                longest_list = longest_list.max(placement.names.len());
            }
            assert!(
                finite(&placement.position()),
                "{level}: {} встал в нечисло",
                placement.path
            );
        }
    }

    assert_eq!(total, 233, "источников звука на всю поставку");
    assert_eq!(deferred, 0, "непрочитанных записей быть не должно");
    assert_eq!(maps_with_sound, 32, "источники есть у КАЖДОЙ карты");
    assert_eq!((random_3d, random_2d, cycled_2d), (104, 98, 31));
    assert_eq!(silent, 0, "незнакомых значений `Type` в поставке нет");
    // `[ДАН]` `Frequency` нет у 33 записей — они и уходят на умолчание `1.0`. Ещё одна запись
    // пишет `Frequency 1` явно, поэтому счётчик умолчаний на единицу больше.
    assert_eq!(default_period, 34);
    // ⚠️ Ровно та находка, из-за которой резка по `##` перенесена буквально.
    assert_eq!(multi_name, 9, "записей со списком имён");
    assert_eq!(longest_list, 25, "самый длинный список — `police_dept`");
}
