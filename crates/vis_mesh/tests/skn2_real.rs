//! Env-gated real-`.SKIN` structural test: parse every shipped `SKN2` skin and assert structural
//! sanity — it parses to raw tables, has bones (nodes) + drawable pieces, non-zero total geometry,
//! and every triangle index is a multiple of 3 and in range for its piece. Skips cleanly when the
//! skin dir is absent. Honors `$KDR_SKINS`.
//!
//! This is the ground-truth check that `recon/SKN2-FORMAT.md` + `skn2::parse` pinned the format
//! correctly: the parser also enforces exact-EOF consumption, so a wrong layout fails here on real
//! bytes rather than passing on a synthetic round-trip. The one shipped file using the **legacy
//! `"Skin "`** magic (`Vehicles/chmo.SKIN`) is a different, older format and is skipped by design.

use std::path::PathBuf;
use vis_mesh::mesh::Mesh;
use vis_mesh::skn2;

fn skins_dir() -> Option<PathBuf> {
    let p = std::env::var("KDR_SKINS").unwrap_or_else(|_| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/datavz/Animations/Skins/Characters"
            .to_string()
    });
    let p = PathBuf::from(p);
    p.is_dir().then_some(p)
}

#[test]
fn every_shipped_skin_parses_with_sane_geometry() {
    let Some(dir) = skins_dir() else {
        eprintln!("KDR_SKINS not present — skipping");
        return;
    };

    let mut checked = 0usize;
    let mut legacy_skipped = 0usize;
    let mut total_verts = 0usize;
    let mut total_tris = 0usize;

    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("skin"))
            != Some(true)
        {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();

        // The legacy "Skin " format is a different reader; only SKN2 is pinned here.
        if bytes.len() < 5 || &bytes[..5] != skn2::MAGIC {
            legacy_skipped += 1;
            eprintln!("skn2_real: skipping non-SKN2 {}", path.display());
            continue;
        }

        let mesh = Mesh::from_skn2(&bytes)
            .unwrap_or_else(|e| panic!("parse {} failed: {e:?}", path.display()));

        assert!(
            !mesh.nodes.is_empty(),
            "no bones/nodes in {}",
            path.display()
        );
        assert!(
            !mesh.raw_pieces.is_empty(),
            "no pieces in {}",
            path.display()
        );

        for (pi, p) in mesh.raw_pieces.iter().enumerate() {
            assert_eq!(
                p.indices.len() % 3,
                0,
                "piece {pi} index count not a multiple of 3 in {}",
                path.display()
            );
            let nv = p.vertices.len();
            for &idx in &p.indices {
                assert!(
                    (idx as usize) < nv,
                    "piece {pi} index {idx} >= {nv} verts in {}",
                    path.display()
                );
            }
        }

        let v = mesh.vertex_count();
        let t = mesh.triangle_count();
        assert!(v > 0, "no vertices in {}", path.display());
        assert!(t > 0, "no triangles in {}", path.display());
        total_verts += v;
        total_tris += t;

        // Spotlight the canonical fixture (proof the counts match the pinned format).
        if path.file_name().and_then(|n| n.to_str()) == Some("bik14.SKIN") {
            eprintln!(
                "skn2_real: bik14.SKIN -> {} piece(s), {v} vertices, {t} triangles, {} bones",
                mesh.raw_pieces.len(),
                mesh.nodes.len()
            );
            assert_eq!(v, 820, "bik14.SKIN vertex count");
            assert_eq!(t, 870, "bik14.SKIN triangle count");
        }

        checked += 1;
    }

    eprintln!(
        "skn2_real: {checked} SKN2 files parsed OK ({legacy_skipped} legacy skipped); \
         totals: {total_verts} vertices, {total_tris} triangles"
    );
    assert!(checked >= 30, "expected >=30 SKN2 skins, checked {checked}");
}
