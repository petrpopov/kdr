//! Corpus gate for the `SKN2 → MASCEV04` conversion
//! ([`kdgame::model::skin_mesh::SkinMesh::to_vis_mesh`] + `vis_mesh::mesh::Mesh::to_masce`).
//!
//! The conversion is of a mesh **in a concrete pose** — see `to_vis_mesh`'s own doc for the two
//! measurements that leave no alternative (all 1 122 778 shipped `SKN2` vertex positions are
//! bit-exact zero, so there is no unposed geometry to convert; and 26.4% of vertices are
//! multi-bone, so the rigid one-`Shape`-per-`Node` `MASCEV04` model cannot keep a skeleton).
//!
//! These tests pose with an EMPTY clip, deliberately: an empty [`Pose`] resolves no bone, so every
//! influence takes `deform`'s documented identity fallback and the vertex lands at
//! `Σ weightᵢ · offsetᵢ` — the cheapest pose that is (a) deterministic, (b) needs no `.SKEL`
//! pairing per skin, and (c) still produces distinct, non-degenerate positions. What is under test
//! here is the CONVERSION (counts, structure, reload), not the animation; the posed-with-a-real-
//! clip path is covered by `posing_with_a_real_clip_moves_the_converted_geometry` below.

use std::path::{Path, PathBuf};

use kdgame::model::pose::Clip;
use kdgame::model::skel::{Skel, Track};
use kdgame::model::skin_mesh::{DeformedMesh, SkinMesh};
use kdgame::model::skn2::Skin;
use vis_mesh::mesh::Mesh as VisMesh;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
/// Every `.SKIN` file this reader parses: 540 stamped `SKN2\0` plus — since KDR-102 — the 72
/// legacy binary `SKIN\0` files whose transcoded skinning section carries the same shape. The
/// plain-text `"Skin "` skins (2) stay foreign and are skipped.
const SHIPPED_PARSED_FILES: usize = 612;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn find_skin_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            find_skin_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("skin"))
        {
            out.push(path);
        }
    }
}

/// A clip with no bones at all — see the module doc for why this is the corpus pose.
fn empty_clip() -> Clip {
    Clip::from_skel(Skel {
        version: 0x8001,
        root: Track::default(),
        bones: Vec::new(),
    })
}

/// Convert one parsed `.SKIN` into `MASCEV04` bytes in the empty-clip pose.
fn convert(skin: &Skin, name: &str) -> (SkinMesh, VisMesh, Vec<u8>) {
    let mesh = SkinMesh::build(skin).expect("shipped skins build");
    let pose = empty_clip().sample(0.0);
    let binding = mesh.bind_to(&pose);
    let mut deformed = DeformedMesh::for_mesh(&mesh);
    mesh.deform(&pose, &binding, &mut deformed);
    let vis = mesh.to_vis_mesh(&deformed, name);
    let bytes = vis.to_masce();
    (mesh, vis, bytes)
}

#[test]
fn every_shipped_skn2_converts_to_masce_bytes_that_reload_with_the_source_counts() {
    let base = game_dir();
    let mut paths = Vec::new();
    find_skin_files(&base.join("Data_unpacked"), &mut paths);
    if paths.is_empty() {
        eprintln!("skip: set KDR_GAME_DIR to the game root (no .SKIN files found)");
        return;
    }
    paths.sort();

    let mut converted = 0usize;
    let mut pieces = 0usize;
    let mut vertices = 0usize;
    let mut triangles = 0usize;
    for path in &paths {
        let bytes = std::fs::read(path).expect("readable skin");
        let label = path.display().to_string();
        // The text-magic skins (`"Skin "`, 2 files) are a different format the reader rejects
        // on purpose; they are not part of this gate.
        let Ok(skin) = Skin::parse(&label, &bytes) else {
            continue;
        };
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("skin");
        let (_, vis, masce) = convert(&skin, name);
        let reloaded =
            VisMesh::from_masce(&masce).unwrap_or_else(|e| panic!("{label}: reload failed: {e:?}"));

        // The gate's counts: piece / vertex / triangle totals must survive SKN2 -> MASCEV04 -> load.
        assert_eq!(
            reloaded.raw_pieces.len(),
            skin.pieces.len(),
            "{label}: piece count"
        );
        assert_eq!(reloaded.nodes.len(), 1, "{label}: exactly one root node");
        assert_eq!(
            reloaded.materials.len(),
            skin.pieces.len(),
            "{label}: one material per piece"
        );
        for (index, (source, loaded)) in skin
            .pieces
            .iter()
            .zip(reloaded.raw_pieces.iter())
            .enumerate()
        {
            assert_eq!(
                loaded.vertices.len(),
                source.vertices.len(),
                "{label}: piece {index} vertex count"
            );
            assert_eq!(
                loaded.indices.len(),
                source.indices.len(),
                "{label}: piece {index} index count"
            );
            assert_eq!(
                loaded.tex_coords.len(),
                source.vertices.len(),
                "{label}: piece {index} uv count"
            );
            assert_eq!(loaded.material_index, index as u32, "{label}: material ref");
            assert_eq!(loaded.node_index, 0, "{label}: node ref");
            vertices += source.vertices.len();
            triangles += source.indices.len() / 3;
        }
        // Round-trip stability: the loaded mesh is exactly the mesh we serialized.
        assert_eq!(reloaded, vis, "{label}: model round trip");
        converted += 1;
        pieces += skin.pieces.len();
    }

    eprintln!(
        "SKN2 -> MASCEV04: {converted} skins, {pieces} pieces, {vertices} vertices, \
         {triangles} triangles converted and reloaded"
    );
    assert_eq!(
        converted, SHIPPED_PARSED_FILES,
        "shipped parsed .SKIN file count changed"
    );
    // Per-format split pinned so a dispatch regression in either direction moves a number:
    // 540 SKN2 (1 107 pieces, 1 122 778 vertices, 1 679 229 triangles — the M4 totals) +
    // 72 legacy (210 pieces, 16 547 vertices, 20 632 triangles).
    assert_eq!(pieces, 1_317, "total pieces across the parsed corpus");
    assert_eq!(
        vertices, 1_139_325,
        "total vertices across the parsed corpus"
    );
    assert_eq!(
        triangles, 1_699_861,
        "total triangles across the parsed corpus"
    );
}

#[test]
fn a_converted_skin_carries_its_deformed_positions_uvs_and_indices_verbatim() {
    // Sharper companion to the corpus counts: one real skin, compared by VALUE. Mutation guard for
    // a converter that emitted the right shapes with zeroed / reordered / wrong-piece vertices —
    // every count assertion above would still pass.
    let base = game_dir();
    let mut paths = Vec::new();
    find_skin_files(&base.join("Data_unpacked"), &mut paths);
    paths.sort();
    let Some((skin, label)) = paths.iter().find_map(|path| {
        let bytes = std::fs::read(path).ok()?;
        let label = path.display().to_string();
        let skin = Skin::parse(&label, &bytes).ok()?;
        // A multi-piece skin, so a piece/channel mix-up is observable at all.
        (skin.pieces.len() > 1).then_some((skin, label))
    }) else {
        eprintln!("skip: set KDR_GAME_DIR to the game root");
        return;
    };

    let mesh = SkinMesh::build(&skin).expect("valid");
    let pose = empty_clip().sample(0.0);
    let binding = mesh.bind_to(&pose);
    let mut deformed = DeformedMesh::for_mesh(&mesh);
    mesh.deform(&pose, &binding, &mut deformed);
    let vis = mesh.to_vis_mesh(&deformed, "probe");
    let reloaded = VisMesh::from_masce(&vis.to_masce()).expect("valid");

    for (index, piece) in reloaded.raw_pieces.iter().enumerate() {
        let source = &skin.pieces[index];
        assert_eq!(
            piece.indices, source.indices,
            "{label}: piece {index} indices"
        );
        let expected_uvs: Vec<[f32; 2]> = source.vertices.iter().map(|vertex| vertex.uv).collect();
        let got_uvs: Vec<[f32; 2]> = piece
            .tex_coords
            .iter()
            .map(|uv| [uv.0[0], uv.0[1]])
            .collect();
        assert_eq!(got_uvs, expected_uvs, "{label}: piece {index} uvs");
        for (vertex_index, position) in piece.vertices.iter().enumerate() {
            let expected = deformed.piece(index)[vertex_index];
            assert_eq!(
                position.0,
                [expected.x, expected.y, expected.z],
                "{label}: piece {index} vertex {vertex_index}"
            );
        }
        // The `.SKIN`'s own zero positions must NOT be what got written (see the module doc).
        assert!(
            piece.vertices.iter().any(|v| v.0 != [0.0, 0.0, 0.0]),
            "{label}: piece {index} converted to an all-zero vertex array"
        );
        assert_eq!(
            reloaded.materials[index].name, source.name,
            "{label}: piece {index} material name"
        );
    }
}

#[test]
fn posing_with_a_real_clip_moves_the_converted_geometry() {
    // The empty-clip pose the corpus test uses is a convenience, not the only supported one: a real
    // `.SKEL` clip must produce DIFFERENT converted geometry (and different bounds), or the
    // conversion would be ignoring the pose it is handed.
    let base = game_dir();
    let skin_path =
        base.join("Data_unpacked/kdr_animations/Animations/Skins/Characters/hacker_base.SKIN");
    let clip_path = base.join("Data_unpacked/datavz/Animations/Anims/characters/ac_gs_fall.SKEL");
    let (Ok(skin_bytes), Ok(clip_bytes)) = (std::fs::read(&skin_path), std::fs::read(&clip_path))
    else {
        eprintln!("skip: set KDR_GAME_DIR to the game root (character skin/clip unavailable)");
        return;
    };
    let skin = Skin::parse("hacker_base", &skin_bytes).expect("valid skin");
    let clip = Clip::from_skel(Skel::parse("ac_gs_fall", &clip_bytes).expect("valid clip"));

    let mesh = SkinMesh::build(&skin).expect("valid");
    let mut posed = DeformedMesh::for_mesh(&mesh);
    let pose = clip.sample(0.0);
    let binding = mesh.bind_to(&pose);
    mesh.deform(&pose, &binding, &mut posed);
    let posed_vis = mesh.to_vis_mesh(&posed, "hacker_base");

    let mut unposed = DeformedMesh::for_mesh(&mesh);
    let empty = empty_clip().sample(0.0);
    let empty_binding = mesh.bind_to(&empty);
    mesh.deform(&empty, &empty_binding, &mut unposed);
    let unposed_vis = mesh.to_vis_mesh(&unposed, "hacker_base");

    assert_ne!(
        posed_vis.raw_pieces[0].vertices, unposed_vis.raw_pieces[0].vertices,
        "a real clip must move the geometry"
    );
    // ...and the posed mesh must reload and stay traceable (non-degenerate triangles).
    let reloaded = VisMesh::from_masce(&posed_vis.to_masce()).expect("valid");
    let traceable: usize = reloaded.pieces().iter().map(|p| p.triangles.len()).sum();
    assert!(
        traceable > 0,
        "posed conversion produced no traceable geometry"
    );
}
