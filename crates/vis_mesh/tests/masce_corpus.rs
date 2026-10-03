//! Real-data gate for the `MASCEV04` writer ([`vis_mesh::mesh::Mesh::to_masce`]).
//!
//! # Where the real meshes are — and why this crate's oracle was never actually data-blocked
//!
//! `oracle/DEFERRED-ORACLE.md` deferred the differential oracle on the premise that **no
//! `MASCEV04` mesh ships**, so there would be nothing to feed both the original DLL and this port.
//! That premise is wrong, and this test is the measurement that retires it: **3162 `MASCEV04`
//! `Storage::Repository`s ship**, embedded inside the 32 `.mllev` maps under
//! `root/general/shared/mesh/<n>`. `kdgame.exe` hands exactly those to
//! `Vis::MeshMgr::embedMesh(name, istream&)` — one call site, `sub_431620`, which walks
//! `general/shared/mesh` and embeds each entry — so they are the original engine's own mesh input,
//! not a reconstruction. (`crates/kdgame/src/level/document.rs` already loads them into
//! `LevelDocument::shared_meshes`.)
//!
//! # What this test proves
//!
//! For every one of those shipped repositories: `from_masce` → [`Mesh::to_masce`] → `from_masce`
//! reproduces the identical `Mesh`, with the piece / vertex / triangle counts of the source. That
//! is a writer verified against the original exporter's own output on 3162 real meshes, not
//! against a synthetic fixture.
//!
//! The scan finds the repositories by locating the `MASCEV04` tag and letting
//! `Repository::restore` decide whether what follows is really one — the same restore the runtime
//! does. It deliberately does NOT reimplement the enclosing `.mllev` archive framing (that reader
//! lives in `kdgame`, which depends on this crate, so it cannot be used from here).

use std::path::PathBuf;

use mll_core::io::IbinStream;
use storage::registry::Registry;
use storage::repository::Repository;
use vis_mesh::mesh::{Mesh, MASCE_TAG};

/// Repositories embedded across the 32 shipped `.mllev` maps, counted independently (a standalone
/// Python scan of the same tag + framing) before this test was written.
const SHIPPED_MASCE_REPOSITORIES: usize = 3162;
/// Shipped maps under `Data_unpacked/**/Maps`.
const SHIPPED_MAPS: usize = 32;

/// Корпус меряет ПОСТАВКУ, а рабочий каталог — живой человека: те же два не-шипнутых класса,
/// что фильтрует `kdgame/tests/shipped_corpus/mod.rs` (см. его док), — песочница разработчика
/// `h_sandbox` (кладётся руками, остаётся на месте, несёт свои MASCE-репозитории) и
/// AppleDouble-двойники macOS `._*` (появляются и исчезают сами). Без фильтра золотые 32/3162
/// превращаются в 33/32xx при неизменной поставке.
fn is_shipped_map(path: &std::path::Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if name.starts_with("._") {
        return false;
    }
    let stem = name.trim_end_matches(".mllev").trim_end_matches(".MLLEV");
    !stem.eq_ignore_ascii_case("h_sandbox")
}

fn game_dir() -> Option<PathBuf> {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    base.is_dir().then_some(base)
}

fn shipped_maps() -> Vec<PathBuf> {
    let Some(base) = game_dir() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![base.join("Data_unpacked")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("mllev"))
                && is_shipped_map(&path)
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Every `MASCEV04` repository embedded in one `.mllev` byte image, restored through the same
/// `storage`+`vis` path the runtime uses.
fn embedded_meshes(bytes: &[u8], registry: &Registry) -> Vec<Mesh> {
    let tag: Vec<u8> = MASCE_TAG
        .bytes()
        .chain(std::iter::once(0u8))
        .collect::<Vec<u8>>();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + tag.len() <= bytes.len() {
        let Some(found) = bytes[at..]
            .windows(tag.len())
            .position(|window| window == tag.as_slice())
        else {
            break;
        };
        let start = at + found;
        let mut stream = IbinStream::new(&bytes[start..]);
        match Repository::restore(&mut stream, MASCE_TAG, registry) {
            Ok(repository) => {
                let consumed = stream.tell();
                out.push(Mesh::from_repository(&repository));
                at = start + consumed.max(1);
            }
            // A `MASCEV04` byte sequence that is not a repository header (it can occur inside a
            // payload) simply is not one; step past it and keep scanning.
            Err(_) => at = start + 1,
        }
    }
    out
}

#[test]
fn every_shipped_masce_mesh_round_trips_through_the_writer() {
    let maps = shipped_maps();
    if maps.is_empty() {
        eprintln!("skip: set KDR_GAME_DIR to the game root (no .mllev maps found)");
        return;
    }
    assert_eq!(maps.len(), SHIPPED_MAPS, "shipped map count changed");

    let mut registry = Registry::new();
    vis::register_all(&mut registry);

    let mut meshes = 0usize;
    let mut pieces = 0usize;
    let mut vertices = 0usize;
    let mut triangles = 0usize;
    for map in &maps {
        let bytes = std::fs::read(map).expect("readable shipped map");
        for (index, mesh) in embedded_meshes(&bytes, &registry).into_iter().enumerate() {
            let label = format!("{}#{index}", map.display());
            let reloaded = Mesh::from_masce(&mesh.to_masce())
                .unwrap_or_else(|error| panic!("{label}: our own bytes must reload: {error:?}"));

            // The counts the task's gate names, asserted per mesh before the whole-model compare
            // so a size regression reports as a count, not as an opaque struct diff.
            assert_eq!(
                reloaded.raw_pieces.len(),
                mesh.raw_pieces.len(),
                "{label}: piece count"
            );
            for (piece_index, (before, after)) in mesh
                .raw_pieces
                .iter()
                .zip(reloaded.raw_pieces.iter())
                .enumerate()
            {
                assert_eq!(
                    after.vertices.len(),
                    before.vertices.len(),
                    "{label}: piece {piece_index} vertex count"
                );
                assert_eq!(
                    after.indices.len(),
                    before.indices.len(),
                    "{label}: piece {piece_index} index count"
                );
                vertices += before.vertices.len();
                triangles += before.indices.len() / 3;
            }
            assert_eq!(reloaded, mesh, "{label}: full model round trip");
            meshes += 1;
            pieces += mesh.raw_pieces.len();
        }
    }

    eprintln!(
        "MASCEV04 writer corpus: {meshes} shipped meshes, {pieces} pieces, {vertices} vertices, \
         {triangles} triangles round-tripped across {} maps",
        maps.len()
    );
    assert_eq!(
        meshes, SHIPPED_MASCE_REPOSITORIES,
        "shipped MASCEV04 repository count changed"
    );
}

#[test]
fn a_shipped_mesh_survives_being_rewritten_with_its_geometry_intact() {
    // Narrower, sharper companion to the corpus sweep: one known mesh, checked by VALUE rather
    // than by count, so a writer that emitted the right shapes with (say) zeroed or reordered
    // vertices would still be caught. Mutation guard for `to_masce` writing the Position3 channel
    // from the wrong piece.
    let maps = shipped_maps();
    let Some(map) = maps.first() else {
        eprintln!("skip: set KDR_GAME_DIR to the game root");
        return;
    };
    let mut registry = Registry::new();
    vis::register_all(&mut registry);
    let bytes = std::fs::read(map).expect("readable shipped map");
    let meshes = embedded_meshes(&bytes, &registry);
    assert!(
        !meshes.is_empty(),
        "{} holds no MASCEV04 mesh",
        map.display()
    );

    // Pick the first mesh with more than one piece — a single-piece mesh cannot expose a
    // piece/channel mix-up at all.
    let mesh = meshes
        .iter()
        .find(|mesh| mesh.raw_pieces.len() > 1)
        .unwrap_or(&meshes[0]);
    let reloaded = Mesh::from_masce(&mesh.to_masce()).expect("valid");
    for (before, after) in mesh.raw_pieces.iter().zip(reloaded.raw_pieces.iter()) {
        assert_eq!(after.name, before.name);
        assert_eq!(after.vertices, before.vertices);
        assert_eq!(after.normals, before.normals);
        assert_eq!(after.tex_coords, before.tex_coords);
        assert_eq!(after.indices, before.indices);
    }
    // The traceable geometry built from the rewritten mesh is the same too — that is the property
    // the oracle actually diffs.
    assert_eq!(reloaded.pieces().len(), mesh.pieces().len());
    for (before, after) in mesh.pieces().iter().zip(reloaded.pieces().iter()) {
        assert_eq!(after.triangles, before.triangles);
        assert_eq!(after.local_obb.center, before.local_obb.center);
        assert_eq!(after.local_obb.half, before.local_obb.half);
    }
}
