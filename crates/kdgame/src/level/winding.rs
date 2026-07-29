//! Per-asset front-face polarity for placed-object geometry (M2.7 item 1).
//!
//! `SHADER-RENDER-STATE.md`'s "Object-mesh winding — second measurement round" found the
//! aggregate 80.4%/19.4% object-triangle split (§"Winding convention") is not per-triangle noise:
//! it is bimodal **per shared-mesh asset** — 79.84% of connected components agree with their own
//! stored normals at least 90% of the time, 14.06% disagree at least 90% of the time
//! (self-consistently, just the other way), and only 6.10% are genuinely mixed. This module votes
//! that same per-asset polarity, once per [`vis_mesh::RenderPiece`] (`gpu.rs`'s `prepare_geometry`
//! calls it once per piece at level-prepare time, not per frame), so `gpu.rs` can pick an effective
//! `wgpu::FrontFace` for that piece's draw instead of the M2.2/M2.6 blanket `CullMode::None` for
//! every `Floor::Unassigned` draw.

use vis::algebra::{Point3, Vector3};

/// One [`vis_mesh::RenderPiece`]'s majority-vote winding polarity, relative to the convention
/// `SHADER-RENDER-STATE.md`'s "Winding convention" section already settled for `general/basis`
/// (`wgpu::FrontFace::Cw` is front-facing there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontFacePolarity {
    /// `>= 90%` of the piece's own non-degenerate triangles agree with the stored-normal
    /// convention `general/basis` uses (negative `cross(v1-v0, v2-v0) . mean_normal`):
    /// `wgpu::FrontFace::Cw` is this piece's front face too.
    MatchesBasis,
    /// `>= 90%` disagree (positive dot): this piece's front face is `wgpu::FrontFace::Ccw`,
    /// the mirror image of the basis convention.
    Reversed,
    /// Neither side reaches 90% (recon's "mixed" bucket, or a piece with no non-degenerate
    /// triangle to vote with at all): most likely intentionally double-sided geometry (glass,
    /// foliage cards, decals) where "front" is not a meaningful concept. Callers must keep this
    /// piece's cull mode `None` regardless of what its material's `cull` directive says.
    Ambiguous,
}

/// The per-component majority threshold `SHADER-RENDER-STATE.md`'s Test 2b already used to
/// produce the 79.84% / 14.06% / 6.10% split this design cites. This is not a round number picked
/// for this task: re-using the exact cutoff the measurement itself used is what makes "the ~6%
/// mixed bucket" the same, reproducible set the recon doc's numbers describe — a different
/// threshold would silently partition the corpus differently and no longer match the cited
/// figures or the "~94% of object triangles" expected outcome.
const MAJORITY_THRESHOLD: f32 = 0.90;

/// Degenerate-triangle cutoff on `|cross(v1-v0, v2-v0)|`, identical to every winding measurement
/// in `SHADER-RENDER-STATE.md` (Fact 1, and the "Object geometry" / "second measurement round"
/// sections).
const DEGENERATE_EPSILON: f32 = 1e-6;

/// Votes [`FrontFacePolarity`] over one piece's own LOCAL-space triangles: `cross(v1-v0, v2-v0)`
/// dotted against the UNNORMALIZED mean of the triangle's three stored vertex normals (exactly
/// `SHADER-RENDER-STATE.md`'s method), majority-voted at [`MAJORITY_THRESHOLD`]. A vertex with no
/// stored normal falls back to `[0, 0, 1]`, the same defensive fallback `gpu.rs::prepare_geometry`
/// already uses when building [`super::gpu::GpuVertex`] -- the shipped corpus carries a normal for
/// 100% of its vertices (see that fallback's own doc comment), so this never actually fires on
/// real data.
///
/// Indices are read in triples; a triangle referencing an out-of-range vertex index is skipped
/// rather than panicking (the same tolerant posture `prepare_geometry`'s own index-range check
/// enforces one level up, and index validity is re-checked there regardless of what this function
/// does with it).
pub(crate) fn vote_front_face_polarity(
    positions: &[Point3],
    normals: &[Vector3],
    indices: &[u16],
) -> FrontFacePolarity {
    let normal_at = |vertex: usize| -> [f32; 3] {
        normals
            .get(vertex)
            .map_or([0.0, 0.0, 1.0], |normal| normal.0)
    };
    let mut negative = 0u32;
    let mut positive = 0u32;
    for triangle in indices.chunks_exact(3) {
        let (Some(a), Some(b), Some(c)) = (
            positions.get(usize::from(triangle[0])),
            positions.get(usize::from(triangle[1])),
            positions.get(usize::from(triangle[2])),
        ) else {
            continue;
        };
        let e1 = sub(b.0, a.0);
        let e2 = sub(c.0, a.0);
        let n = cross(e1, e2);
        if length(n) < DEGENERATE_EPSILON {
            continue;
        }
        let mean_normal = [
            normal_at(usize::from(triangle[0]))[0]
                + normal_at(usize::from(triangle[1]))[0]
                + normal_at(usize::from(triangle[2]))[0],
            normal_at(usize::from(triangle[0]))[1]
                + normal_at(usize::from(triangle[1]))[1]
                + normal_at(usize::from(triangle[2]))[1],
            normal_at(usize::from(triangle[0]))[2]
                + normal_at(usize::from(triangle[1]))[2]
                + normal_at(usize::from(triangle[2]))[2],
        ];
        // Keep the recon's binary vote: an exact perpendicular dot joins the non-negative bucket.
        if dot(n, mean_normal) < 0.0 {
            negative += 1;
        } else {
            positive += 1;
        }
    }
    let total = negative + positive;
    if total == 0 {
        return FrontFacePolarity::Ambiguous;
    }
    let negative_share = f64::from(negative) / f64::from(total);
    let positive_share = f64::from(positive) / f64::from(total);
    if negative_share >= f64::from(MAJORITY_THRESHOLD) {
        FrontFacePolarity::MatchesBasis
    } else if positive_share >= f64::from(MAJORITY_THRESHOLD) {
        FrontFacePolarity::Reversed
    } else {
        FrontFacePolarity::Ambiguous
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A single flat-on-the-ground triangle with an explicit `+Y` stored normal on every vertex:
    /// `cross(v1-v0, v2-v0)` for this `(0, 1, 2)` order is `(0, -1, 0)`, so its dot against the
    /// `+Y` mean normal is negative -- [`FrontFacePolarity::MatchesBasis`] under this module's
    /// convention.
    fn negative_dot_triangle() -> (Vec<Point3>, Vec<Vector3>, Vec<u16>) {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 1.0]),
        ];
        let normals = vec![Vector3([0.0, 1.0, 0.0]); 3];
        (positions, normals, vec![0, 1, 2])
    }

    /// The same triangle with its winding reversed (`v1`/`v2` swapped): the cross product flips
    /// sign against the SAME `+Y` normal, giving a positive dot ([`FrontFacePolarity::Reversed`]).
    fn positive_dot_triangle() -> (Vec<Point3>, Vec<Vector3>, Vec<u16>) {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 1.0]),
        ];
        let normals = vec![Vector3([0.0, 1.0, 0.0]); 3];
        (positions, normals, vec![0, 2, 1])
    }

    #[test]
    fn single_triangle_is_never_ambiguous() {
        let (positions, normals, indices) = negative_dot_triangle();
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::MatchesBasis
        );
        let (positions, normals, indices) = positive_dot_triangle();
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::Reversed
        );
    }

    #[test]
    fn nine_against_one_clears_the_ninety_percent_majority() {
        let (positions, normals, one) = negative_dot_triangle();
        let mut indices = Vec::new();
        for _ in 0..9 {
            indices.extend_from_slice(&[0, 1, 2]); // negative-dot winding, 9 times
        }
        indices.extend_from_slice(&one); // one dissenting triangle -- 90% share, clears the gate
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::MatchesBasis
        );
    }

    #[test]
    fn even_split_is_ambiguous() {
        let (positions, normals, negative) = negative_dot_triangle();
        let mut indices = negative;
        indices.extend_from_slice(&[0, 2, 1]); // the positive-dot winding of the same triangle
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::Ambiguous
        );
    }

    #[test]
    fn degenerate_triangles_are_excluded_from_the_vote() {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 0.0]),
        ];
        let normals = vec![Vector3([0.0, 1.0, 0.0]); 3];
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &[0, 1, 2]),
            FrontFacePolarity::Ambiguous,
            "an all-degenerate piece has no non-degenerate triangle to vote with"
        );
    }

    #[test]
    fn missing_normals_fall_back_to_positive_z_like_prepare_geometry_does() {
        let positions = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ];
        // No normals at all: falls back to [0, 0, 1] for every vertex, giving a deterministic,
        // non-ambiguous verdict rather than an all-degenerate/undecidable one.
        let polarity = vote_front_face_polarity(&positions, &[], &[0, 1, 2]);
        assert_ne!(polarity, FrontFacePolarity::Ambiguous);
    }

    #[test]
    fn out_of_range_index_triangle_is_skipped_not_panicked() {
        let (positions, normals, _) = negative_dot_triangle();
        // A bogus trailing triangle referencing vertex 9 (out of range): skipped, so the vote
        // still resolves from the one valid (negative-dot) triangle alone instead of panicking.
        let indices = vec![0, 1, 2, 9, 9, 9];
        assert_eq!(
            vote_front_face_polarity(&positions, &normals, &indices),
            FrontFacePolarity::MatchesBasis
        );
    }
}
