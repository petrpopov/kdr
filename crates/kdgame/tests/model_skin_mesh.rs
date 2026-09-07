//! Tests for `kdgame::model::skin_mesh` — turning a parsed `.SKIN` into a deformable mesh and
//! deforming it against a `.SKEL` pose.
//!
//! Unit-level mutation coverage (row-vector/conjugate formula, `pad0`/`pad1` placement, bucket
//! index derivation, the ignored 5th weight float, case-insensitive bone matching) lives in
//! `src/model/skin_mesh.rs`'s own `#[cfg(test)]` module, built against hand-constructed `Skin`
//! values so each test can shape exactly the bind layout it wants to exercise. This file holds the
//! two real-data gates that only a shipped install can run:
//!
//! * a whole-corpus build (every parseable `.SKIN`, 540 `SKN2` + 72 legacy `SKIN\0` files since
//!   KDR-102) checking the invariants the
//!   task pinned as measured facts (weight sums to 1.0, bind targets always land inside their
//!   piece) actually hold when this reader's own code runs over them, not just in the Python
//!   byte-follower used to derive those facts before writing this module;
//! * the worked example from the task: `hacker_base.SKIN` posed by `ac_gs_fall.SKEL`'s first key
//!   produces a connected human body with a specific measured bounding box and triangle-edge-length
//!   distribution.

use std::path::{Path, PathBuf};

use glam::Vec3;
use kdgame::model::pose::Clip;
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::{DeformedMesh, SkinMesh};
use kdgame::model::skn2::Skin;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// Resolves the game install directory used by every real-data test in this file.
///
/// `None` means "genuinely no install configured or found" -- the only case a caller may quietly
/// skip: `KDR_GAME_DIR` was never set AND the hardcoded default path doesn't exist either (e.g. a
/// CI runner or a contributor's machine with no `/Volumes/T7`). If `KDR_GAME_DIR` IS set, it is a
/// deliberate instruction to use that install, so a nonexistent path there is a misconfiguration,
/// not "no install" -- this panics with a clear message instead of silently returning `None`,
/// which would otherwise make the whole content-bearing part of this test suite vanish with no
/// visible signal (measured: `KDR_GAME_DIR=/tmp/definitely_absent cargo test` used to print
/// `2 passed` here).
fn game_dir() -> Option<PathBuf> {
    match std::env::var_os("KDR_GAME_DIR") {
        Some(value) => {
            let path = PathBuf::from(&value);
            assert!(
                path.is_dir(),
                "KDR_GAME_DIR={} does not exist or is not a directory -- point it at a real \
                 ParadiseCrackedRemaster install, or unset it to fall back to the default \
                 ({DEFAULT_GAME_DIR})",
                path.display()
            );
            Some(path)
        }
        None => {
            let default = PathBuf::from(DEFAULT_GAME_DIR);
            default.is_dir().then_some(default)
        }
    }
}

/// Recursively collects every `.SKIN`-suffixed file (case-insensitive — the shipped tree mixes
/// `.SKIN` and `.skin`), matching `tests/model_skn2.rs`'s own corpus walk.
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

// ---------------------------------------------------------------------------------------------
// Whole-corpus gate
// ---------------------------------------------------------------------------------------------

/// Every shipped `.SKIN` this reader parses (540 `SKN2` + the 72 legacy `SKIN\0` files KDR-102
/// taught it, the same set `tests/model_skn2.rs` pins) builds into a [`SkinMesh`] with no error,
/// every vertex's influence weights summing to `1.0` (measured fact, not assumed — see the module
/// doc), and the totals below matching what a Python byte-follower measured independently before
/// this reader was written (SKN2: 540 files, 1,122,778 vertices, 1,486,789 influences; legacy
/// transcode: 16,547 vertices, 19,084 influences) — a regression in either direction changes one
/// of these numbers.
///
/// One measured legacy exception to the weight-sum invariant is allowed and pinned: the original
/// transcode has bucket builders only for k = 1..5, so a vertex with more influences gets no bind
/// at all (weight sum 0). The corpus ships exactly one such vertex — `businesswoman.SKIN` piece 0
/// vertex 294 (7 influences) — and the original renders it at the origin the same way; this gate
/// refuses any OTHER unbound vertex.
#[test]
fn every_parsed_skn2_file_builds_into_a_weight_consistent_skin_mesh() {
    let Some(base) = game_dir() else {
        eprintln!("skip: no KDR_GAME_DIR set and no default game dir found -- see game_dir()");
        return;
    };
    let root = base.join("Data_unpacked");
    let mut files = Vec::new();
    find_skin_files(&root, &mut files);
    files.sort();

    let mut parsed_skn2 = 0usize;
    let mut parsed_legacy = 0usize;
    let mut built = 0usize;
    let mut total_vertices = 0usize;
    let mut total_influences = 0usize;
    let mut build_failures: Vec<String> = Vec::new();
    let mut weight_sum_failures: Vec<String> = Vec::new();
    let mut unbound_failures: Vec<String> = Vec::new();

    for path in &files {
        let bytes =
            std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let name = path.to_string_lossy();
        let Ok(skin) = Skin::parse(&name, &bytes) else {
            continue; // a text-magic skin: out of scope for this reader, see model_skn2.rs
        };
        if bytes.starts_with(b"SKN2\0") {
            parsed_skn2 += 1;
        } else {
            parsed_legacy += 1;
        }

        match SkinMesh::build(&skin) {
            Ok(mesh) => {
                built += 1;
                for (piece_index, piece) in mesh.pieces().iter().enumerate() {
                    for vertex_index in 0..piece.uvs.len() {
                        let influences = mesh.influences(piece_index, vertex_index);
                        total_vertices += 1;
                        total_influences += influences.len();
                        if influences.is_empty() {
                            // Allowed only for the one measured k>5 vertex (see the doc above);
                            // an SKN2 file always binds every vertex, so any other unbound
                            // vertex is lost geometry.
                            let is_the_measured_degenerate_vertex = bytes.starts_with(b"SKIN\0")
                                && name.ends_with("businesswoman.SKIN")
                                && piece_index == 0
                                && vertex_index == 294;
                            if !is_the_measured_degenerate_vertex {
                                unbound_failures.push(format!(
                                    "{name}: piece {piece_index} vertex {vertex_index} has no \
                                     influence"
                                ));
                            }
                            continue;
                        }
                        let weight_sum: f32 =
                            influences.iter().map(|influence| influence.weight).sum();
                        if (weight_sum - 1.0).abs() > 1.0e-3 {
                            weight_sum_failures.push(format!(
                                "{}: piece {piece_index} vertex {vertex_index}: weight sum {weight_sum}",
                                path.display()
                            ));
                        }
                    }
                }
            }
            Err(error) => build_failures.push(format!("{}: {error}", path.display())),
        }
    }

    eprintln!(
        "skin_mesh corpus: {} .SKIN files, {parsed_skn2} parsed as SKN2, {parsed_legacy} parsed \
         as legacy SKIN\\0, {built} built, {total_vertices} vertices, {total_influences} \
         influences",
        files.len(),
    );

    assert!(
        build_failures.is_empty(),
        "unexpected SkinMesh::build failures, first few: {:?}",
        &build_failures[..build_failures.len().min(5)]
    );
    assert!(
        weight_sum_failures.is_empty(),
        "unexpected weight-sum drift, first few: {:?}",
        &weight_sum_failures[..weight_sum_failures.len().min(5)]
    );
    assert!(
        unbound_failures.is_empty(),
        "unexpected unbound vertices, first few: {:?}",
        &unbound_failures[..unbound_failures.len().min(5)]
    );

    assert_eq!(parsed_skn2, 540, "shipped files parsing as SKN2");
    assert_eq!(parsed_legacy, 72, "shipped files parsing as legacy SKIN\\0");
    assert_eq!(built, 612, "every parsed file must build cleanly");
    assert_eq!(
        total_vertices, 1_139_325,
        "total vertices across the corpus (1,122,778 SKN2 + 16,547 legacy)"
    );
    assert_eq!(
        total_influences, 1_505_873,
        "total influences across the corpus (1,486,789 SKN2 + 19,084 legacy)"
    );
}

// ---------------------------------------------------------------------------------------------
// Worked example: hacker_base.SKIN posed by ac_gs_fall.SKEL's first key
// ---------------------------------------------------------------------------------------------

/// The task's own worked example, re-measured here (not copied) against this crate's actual
/// reader/sampler/deformer rather than the Python byte-follower used to derive the numbers before
/// this module was written: `hacker_base.SKIN` deformed by `ac_gs_fall.SKEL`'s first keyframe
/// (`Clip::sample(0.0)`, which clamps every independently-timed track to its first key — see
/// `pose.rs`'s doc) produces a connected human body, not a torn-apart pile of parts.
///
/// A row-vector/column-vector mixup (mutation a) moves the mean edge length from ~0.027 to ~0.031
/// and the max from ~0.16 to ~0.51 — checked directly against a from-scratch Python
/// reimplementation of both readings before picking this test's tolerances, not against the task's
/// numbers blindly: both this reader and the wrong-convention variant were run independently and
/// reproduced the task's 0.0269/0.16 vs 0.0315/0.51 pair exactly.
#[test]
fn hacker_base_posed_by_ac_gs_fall_first_key_is_a_connected_human() {
    let Some(game_dir) = game_dir() else {
        eprintln!("skip: no KDR_GAME_DIR set and no default game dir found -- see game_dir()");
        return;
    };
    let base = game_dir.join("Data_unpacked");
    let skin_path = base.join("kdr_animations/Animations/Skins/Characters/hacker_base.SKIN");
    let skel_path = base.join("datavz/Animations/Anims/characters/ac_gs_fall.SKEL");
    let (Ok(skin_bytes), Ok(skel_bytes)) = (std::fs::read(&skin_path), std::fs::read(&skel_path))
    else {
        eprintln!(
            "skip: hacker_base.SKIN / ac_gs_fall.SKEL unavailable ({}, {})",
            skin_path.display(),
            skel_path.display()
        );
        return;
    };

    let skin = Skin::parse("hacker_base", &skin_bytes).expect("hacker_base.SKIN parses");
    let mesh = SkinMesh::build(&skin).expect("hacker_base.SKIN builds into a SkinMesh");
    let skel = Skel::parse("ac_gs_fall", &skel_bytes).expect("ac_gs_fall.SKEL parses");
    let clip = Clip::from_skel(skel);
    let pose = clip.sample(0.0);

    let binding = mesh.bind_to(&pose);
    let mut deformed = DeformedMesh::for_mesh(&mesh);
    mesh.deform(&pose, &binding, &mut deformed);

    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    let mut edge_lengths: Vec<f32> = Vec::new();
    for (piece_index, piece) in mesh.pieces().iter().enumerate() {
        let positions = deformed.piece(piece_index);
        for &position in positions {
            min = min.min(position);
            max = max.max(position);
        }
        for triangle in piece.indices.chunks_exact(3) {
            let a = positions[triangle[0] as usize];
            let b = positions[triangle[1] as usize];
            let c = positions[triangle[2] as usize];
            edge_lengths.push(a.distance(b));
            edge_lengths.push(b.distance(c));
            edge_lengths.push(c.distance(a));
        }
    }

    assert!(
        !edge_lengths.is_empty(),
        "hacker_base.SKIN has at least one triangle"
    );
    let mean_edge: f32 = edge_lengths.iter().sum::<f32>() / edge_lengths.len() as f32;
    let max_edge: f32 = edge_lengths.iter().copied().fold(0.0f32, f32::max);

    eprintln!(
        "hacker_base @ ac_gs_fall[0]: bbox min {min:?} max {max:?}, {} edges, mean {mean_edge}, \
         max {max_edge}",
        edge_lengths.len()
    );

    // Bounding box, per the task: x[-0.34..0.27] y[-0.38..0.26] z[0.00..1.56].
    assert!((min.x - -0.34).abs() < 0.01, "min.x = {}", min.x);
    assert!((max.x - 0.27).abs() < 0.01, "max.x = {}", max.x);
    assert!((min.y - -0.38).abs() < 0.01, "min.y = {}", min.y);
    assert!((max.y - 0.26).abs() < 0.01, "max.y = {}", max.y);
    assert!((min.z - 0.00).abs() < 0.01, "min.z = {}", min.z);
    assert!((max.z - 1.56).abs() < 0.01, "max.z = {}", max.z);

    // A torn-apart (wrong-convention) mesh measures ~0.0315 mean / ~0.51 max instead; the
    // tolerances below are tight enough to fail on that reading but loose enough for f32 vs. the
    // f64 Python reference's last-digit drift.
    assert!(
        (mean_edge - 0.0269).abs() < 0.002,
        "mean edge length {mean_edge}, expected ~0.0269"
    );
    assert!(
        (max_edge - 0.162).abs() < 0.02,
        "max edge length {max_edge}, expected ~0.162"
    );
}
