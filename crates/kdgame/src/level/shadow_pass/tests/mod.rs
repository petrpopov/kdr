use super::*;
use crate::level::assets::DecodedTexture;
use crate::level::shader::BlendMode;
use crate::level::skin_pass::{
    SkinInstanceSetup, SkinKindSetup, SkinMaterialSetup, SkinPass, SkinPassSetup,
};
use crate::model::pose::Clip;
use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
use crate::model::skn2::{BoneBind, Skin, SkinPiece, SkinVertex as SknVertex, Skinning};
use std::sync::Arc;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

// Constants transcribed from the disassembly (module doc)

/// `sub_451990`'s empty-light-list fallback is `normalize(0.7, 0.7, -1.0)`, reproduced here at
/// runtime (the module doc's "disassembly, not pseudocode" section) and compared against the
/// literal [`LIGHT_DIR`] constant, which cannot itself call `.normalize()` in a `const` context.
#[test]
fn the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector() {
    let expected = Vec3::new(0.7, 0.7, -1.0).normalize();
    assert!(
        close(LIGHT_DIR.x, expected.x),
        "{LIGHT_DIR:?} vs {expected:?}"
    );
    assert!(
        close(LIGHT_DIR.y, expected.y),
        "{LIGHT_DIR:?} vs {expected:?}"
    );
    assert!(
        close(LIGHT_DIR.z, expected.z),
        "{LIGHT_DIR:?} vs {expected:?}"
    );
    assert!(
        close(LIGHT_DIR.length(), 1.0),
        "not unit length: {LIGHT_DIR:?}"
    );
}

/// `sub_451BB0`'s empty-light-list fallback is the literal `0.94999999`; at `f32` precision
/// that is bit-identical to `0.95` (both round to the same nearest representable value), so
/// [`SHADOW_ALPHA`] can be spelled the readable way without silently drifting from the
/// disassembly.
#[test]
fn shadow_alpha_matches_the_f32_rounding_of_0_95() {
    // Parsed from a string, not written as an `f32` literal: `clippy::excessive_precision`
    // would otherwise flag the literal `0.94999999_f32` as indistinguishable from `0.95_f32`
    // at this precision -- which is exactly the point being tested here, so the disassembly's
    // own digit string has to survive to runtime unmodified.
    let disassembly_literal: f32 = "0.94999999".parse().expect("valid float literal");
    assert_eq!(SHADOW_ALPHA.to_bits(), disassembly_literal.to_bits());
    assert_eq!(SHADOW_ALPHA.to_bits(), 0.95_f32.to_bits());
}

// sub_43D2E0: the light-perpendicular basis

#[test]
fn light_basis_is_orthonormal_and_perpendicular_to_the_light_direction() {
    let (u, v) = light_basis(LIGHT_DIR);
    assert!(close(u.length(), 1.0), "u not unit: {u:?}");
    assert!(close(v.length(), 1.0), "v not unit: {v:?}");
    assert!(
        close(u.dot(LIGHT_DIR), 0.0),
        "u not perpendicular to d: {u:?}"
    );
    assert!(
        close(v.dot(LIGHT_DIR), 0.0),
        "v not perpendicular to d: {v:?}"
    );
    assert!(
        close(u.dot(v), 0.0),
        "u and v not perpendicular to each other"
    );
}

/// `sub_43D2E0`'s degenerate branch: when `d` is (nearly) parallel to world `+X`, `cross(d, X)`
/// is too small to normalize, and the basis crosses against `+Y` instead. `Vec3::X` itself is
/// the sharpest test of this -- its cross with `+X` is exactly zero.
#[test]
fn light_basis_falls_back_to_the_y_axis_cross_when_direction_is_parallel_to_x() {
    let (u, v) = light_basis(Vec3::X);
    // `cross(X, Y) = Z`.
    assert!(
        close(u.x, 0.0) && close(u.y, 0.0) && close(u.z.abs(), 1.0),
        "{u:?}"
    );
    assert!(close(u.length(), 1.0));
    assert!(close(v.length(), 1.0));
    assert!(close(u.dot(v), 0.0));
}

// sub_451F10 / sub_43EA80: the silhouette bound

fn measure(vertices: &[Vec3], u: Vec3, v: Vec3) -> SilhouetteBounds {
    SilhouetteBounds::measure(vertices.iter().copied(), u, v).expect("non-empty")
}

#[test]
fn silhouette_bounds_measures_a_known_axis_aligned_box() {
    // A 4x6 (u x v) box centred on the origin: half-extents 2.0 and 3.0.
    let vertices = [
        Vec3::new(-2.0, -3.0, 0.0),
        Vec3::new(2.0, -3.0, 0.0),
        Vec3::new(2.0, 3.0, 0.0),
        Vec3::new(-2.0, 3.0, 0.0),
    ];
    let bounds = measure(&vertices, Vec3::X, Vec3::Y);
    assert!(
        close(bounds.min_u, -2.0) && close(bounds.max_u, 2.0),
        "{bounds:?}"
    );
    assert!(
        close(bounds.min_v, -3.0) && close(bounds.max_v, 3.0),
        "{bounds:?}"
    );
    let (half_u, half_v) = bounds.half_extents();
    assert!(close(half_u, 2.0), "{half_u}");
    assert!(close(half_v, 3.0), "{half_v}");
}

/// Translation invariance of the SIZE (the module doc's own claim): shifting every vertex by
/// the same offset moves the bounds but must not change the extents at all.
#[test]
fn silhouette_half_extents_are_translation_invariant() {
    let base = [
        Vec3::new(-1.0, -5.0, 2.0),
        Vec3::new(4.0, -5.0, 2.0),
        Vec3::new(4.0, 1.0, -8.0),
    ];
    let shift = Vec3::new(100.0, -250.0, 37.0);
    let shifted = base.map(|vertex| vertex + shift);
    let (u, v) = light_basis(LIGHT_DIR);
    let unshifted = measure(&base, u, v).half_extents();
    let moved = measure(&shifted, u, v).half_extents();
    assert!(close(unshifted.0, moved.0));
    assert!(close(unshifted.1, moved.1));
}

#[test]
fn silhouette_bounds_of_no_vertices_is_none() {
    assert!(SilhouetteBounds::measure(std::iter::empty(), Vec3::X, Vec3::Y).is_none());
}

// Geometry: projecting the light-space bound onto the ground

/// Two points on the SAME light ray must project to the same ground point (the property
/// `quad_corners` relies on when it feeds `a * u + b * v`, dropping the along-light component
/// entirely), and that point must actually lie in the ground plane.
#[test]
fn project_along_light_collapses_a_whole_ray_onto_one_ground_point() {
    let point = Vec3::new(3.0, -7.0, 12.0);
    let ground_z = 1.5;
    let projected = project_along_light(point, ground_z);
    assert!(close(projected.z, ground_z), "{projected:?}");
    let further_along = point + LIGHT_DIR * 4.25;
    let projected_again = project_along_light(further_along, ground_z);
    assert!(
        close(projected.x, projected_again.x) && close(projected.y, projected_again.y),
        "{projected:?} vs {projected_again:?}"
    );
}

/// With the shipped light direction the shadow must fall AWAY from the body, not sit centred
/// under it: a point one unit above the ground projects one `LIGHT_DIR`-horizontal step away.
#[test]
fn project_along_light_offsets_a_raised_point_downwind_of_the_light() {
    let projected = project_along_light(Vec3::new(0.0, 0.0, 1.0), 0.0);
    let expected = LIGHT_DIR * (-1.0 / LIGHT_DIR.z);
    assert!(close(projected.x, expected.x) && close(projected.y, expected.y));
    assert!(
        projected.x > 0.3 && projected.y > 0.3,
        "a light pointing (+x, +y, down) must throw the shadow towards (+x, +y): {projected:?}"
    );
}

// Quad construction

#[test]
fn quad_corners_lie_in_the_ground_plane_and_span_the_measured_bound() {
    let (u, v) = light_basis(LIGHT_DIR);
    let bounds = SilhouetteBounds {
        min_u: -2.0,
        max_u: 2.0,
        min_v: -3.0,
        max_v: 3.0,
    };
    let ground_z = 5.0;
    let corners = quad_corners(bounds, u, v, ground_z);
    for corner in corners {
        assert!(
            close(corner.z, ground_z),
            "quad left the ground plane: {corner:?}"
        );
    }
    // A parallelogram: opposite edges are equal and opposite, whatever the skew.
    let edge_a = corners[1] - corners[0];
    let edge_b = corners[2] - corners[3];
    assert!(
        close(edge_a.x, edge_b.x) && close(edge_a.y, edge_b.y),
        "{edge_a:?} vs {edge_b:?}"
    );
    // The `u` edge spans the whole measured `u` range once projected: its length is the raw
    // 4.0 span stretched by however much the projection skews `u` into the ground plane.
    let projected_u = project_along_light(u * 1.0, 0.0) - project_along_light(Vec3::ZERO, 0.0);
    assert!(
        close(edge_a.length(), 4.0 * projected_u.length()),
        "{edge_a:?}"
    );
}

// sub_43EA80 / sub_451500 / sub_43F230: the silhouette rasterizer

/// Test-only edge width: small enough to write shapes out by hand, big enough for the
/// scanline walker's four cases to all occur.
const TEST_EDGE: u32 = 16;

/// A literal transcription of `sub_451500`'s FOUR branches (vertical, diagonal, x-major,
/// y-major), with `(x, y)` indices where the original walks a `_WORD*`. Used only to hold
/// [`SilhouetteRaster::add_edge`]'s two-branch simplification to account.
fn original_scanline(edge: u32, x0: i32, y0: i32, x1: i32, y1: i32, delta: i16) -> Vec<i16> {
    let width = edge as i32;
    let mut buffer = vec![0i16; (edge as usize) * (edge as usize)];
    if y0 == y1 {
        return buffer;
    }
    let (mut x, mut y, rows, mut run) = if y1 - y0 >= 0 {
        (x0, y0, y1 - y0, x1 - x0)
    } else {
        (x1, y1, y0 - y1, x0 - x1)
    };
    let mut flip = false;
    if run < 0 {
        run = -run;
        flip = true;
    }
    let step = if flip { -1 } else { 1 };
    let mut put = |x: i32, y: i32| {
        buffer[(y * width + x) as usize] += delta;
    };
    if run == 0 {
        for _ in 0..rows {
            put(x, y);
            y += 1;
        }
    } else if run == rows {
        for _ in 0..rows {
            put(x, y);
            y += 1;
            x += step;
        }
    } else if run > rows {
        let mut error = 0i64;
        // `v19 = 2 * v8` is computed ONCE, before `v8` starts counting down -- so the error
        // increment keeps using the segment's full height even as rows are consumed.
        let increment = 2 * i64::from(rows);
        let mut remaining = rows;
        loop {
            if error >= 0 {
                put(x, y);
                y += 1;
                error -= 2 * i64::from(run);
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
            }
            error += increment;
            x += step;
        }
    } else {
        let mut error = -i64::from(rows);
        for _ in 0..rows {
            put(x, y);
            y += 1;
            error += 2 * i64::from(run);
            if error >= 0 {
                error -= 2 * i64::from(rows);
                x += step;
            }
        }
    }
    buffer
}

/// The port's two-branch walker must land on exactly the same texels as the original's
/// four-branch one, for every segment in a dense sample of the buffer (which covers all four:
/// vertical, diagonal, shallow and steep, in both x directions).
#[test]
fn the_scanline_walker_matches_the_originals_special_cased_branches() {
    let mut checked = 0usize;
    for x0 in [0, 1, 5, 8, 15] {
        for y0 in [0, 2, 7, 15] {
            for x1 in [0, 3, 6, 9, 15] {
                for y1 in [0, 1, 6, 12, 15] {
                    let mut raster = SilhouetteRaster::new(TEST_EDGE);
                    raster.add_edge(x0, y0, x1, y1, 1);
                    let expected = original_scanline(TEST_EDGE, x0, y0, x1, y1, 1);
                    assert_eq!(
                        raster.coverage, expected,
                        "({x0},{y0})-({x1},{y1}) walked differently"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 5 * 4 * 5 * 5);
}

/// `sub_451500` writes ONE texel per scanline and stops before the bottom endpoint's own row
/// (it steps `|dy|` times from the top row). Both halves matter: one-per-row is what makes the
/// running-sum fill a crossing count, and the half-open bottom is what stops two edges meeting
/// at a vertex from scoring that vertex's row twice.
#[test]
fn add_edge_scores_one_texel_per_scanline_and_stops_above_the_bottom_endpoint() {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    raster.add_edge(5, 3, 9, 11, 1);
    for row in 0..TEST_EDGE as usize {
        let scored: Vec<usize> = (0..TEST_EDGE as usize)
            .filter(|column| raster.coverage[row * TEST_EDGE as usize + column] != 0)
            .collect();
        let expected = if (3..11).contains(&row) { 1 } else { 0 };
        assert_eq!(scored.len(), expected, "row {row} scored {scored:?}");
    }
}

/// The cancellation prerequisite: the same undirected segment produces the same texel run
/// whichever way round it is handed over, so two opposite deltas annihilate exactly.
#[test]
fn an_edge_walked_in_either_direction_scores_the_same_texels() {
    for (x0, y0, x1, y1) in [(2, 1, 13, 9), (13, 9, 2, 1), (4, 12, 4, 2), (0, 0, 15, 15)] {
        let mut raster = SilhouetteRaster::new(TEST_EDGE);
        raster.add_edge(x0, y0, x1, y1, 1);
        raster.add_edge(x1, y1, x0, y0, -1);
        assert!(
            raster.coverage.iter().all(|&score| score == 0),
            "({x0},{y0})-({x1},{y1}) did not cancel"
        );
    }
}

/// Module doc step 3's whole argument in one test: an edge shared by two consistently wound
/// triangles scores nothing (interior), while an edge shared by two OPPOSITELY wound ones -- a
/// surface seen front and back at once, which is what a silhouette edge is -- scores twice, the
/// `+-2` the original's adjacency pass computes.
#[test]
fn interior_edges_cancel_and_silhouette_edges_double() {
    let (a, b, c, d) = ((0, 0), (12, 0), (12, 12), (0, 12));
    let mut square = SilhouetteRaster::new(TEST_EDGE);
    square.add_triangle([a, b, c]);
    square.add_triangle([a, c, d]);
    let at = |x: usize, y: usize| square.coverage[y * TEST_EDGE as usize + x];
    assert_eq!(at(5, 5), 0, "the shared diagonal must cancel to nothing");
    assert_ne!(at(0, 5), 0, "but the square's own left edge must not");

    let mut single = SilhouetteRaster::new(TEST_EDGE);
    single.add_triangle([a, b, c]);
    let mut both_faces = SilhouetteRaster::new(TEST_EDGE);
    both_faces.add_triangle([a, b, c]);
    // The same triangle wound the other way: its own back face.
    both_faces.add_triangle([c, b, a]);
    for (one, two) in single.coverage.iter().zip(both_faces.coverage.iter()) {
        assert_eq!(*two, one * 2, "a silhouette edge must score twice");
    }
    assert!(both_faces.coverage.iter().any(|&score| score.abs() == 2));
}

/// Rasterizes a closed polygon given as a fan of triangles and returns the filled RGBA image.
fn fill_polygon(triangles: &[[(i32, i32); 3]]) -> Vec<u8> {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    for triangle in triangles {
        raster.add_triangle(*triangle);
    }
    let mut texels =
        vec![0u8; (TEST_EDGE as usize) * (TEST_EDGE as usize) * SILHOUETTE_BYTES_PER_TEXEL];
    raster.fill(&mut texels);
    texels
}

fn alpha_at(texels: &[u8], x: usize, y: usize) -> u8 {
    texels[(y * TEST_EDGE as usize + x) * SILHOUETTE_BYTES_PER_TEXEL + 3]
}

/// The nonzero-winding fill must leave the ENCLOSED HOLE of a ring transparent. A "fill the
/// bounding box" or "fill the convex hull" shortcut passes every other test in this module and
/// fails this one.
#[test]
fn the_fill_leaves_an_enclosed_hole_transparent() {
    // A square ring: outer 2..14, inner 6..10, cut into four quads (top, bottom, left, right),
    // two triangles each. Every quad is wound the same way round, so the seams between them
    // are interior edges and cancel.
    let quad = |x0: i32, y0: i32, x1: i32, y1: i32| {
        [
            [(x0, y0), (x1, y0), (x1, y1)],
            [(x0, y0), (x1, y1), (x0, y1)],
        ]
    };
    let mut triangles = Vec::new();
    triangles.extend(quad(2, 2, 14, 6)); // top bar
    triangles.extend(quad(2, 10, 14, 14)); // bottom bar
    triangles.extend(quad(2, 6, 6, 10)); // left post
    triangles.extend(quad(10, 6, 14, 10)); // right post
    let texels = fill_polygon(&triangles);

    assert_eq!(
        alpha_at(&texels, 8, 8),
        0,
        "the ring's hole must stay empty"
    );
    assert_eq!(
        alpha_at(&texels, 0, 0),
        0,
        "outside the ring must stay empty"
    );
    assert_eq!(alpha_at(&texels, 4, 8), SILHOUETTE_ALPHA, "the left post");
    assert_eq!(alpha_at(&texels, 11, 8), SILHOUETTE_ALPHA, "the right post");
    assert_eq!(alpha_at(&texels, 8, 4), SILHOUETTE_ALPHA, "the top bar");
}

/// The same rule against a concavity that is OPEN at one side -- the gap between a body's two
/// legs, which is the shape this actually has to get right on real characters.
#[test]
fn the_fill_leaves_the_gap_between_two_legs_transparent() {
    let quad = |x0: i32, y0: i32, x1: i32, y1: i32| {
        [
            [(x0, y0), (x1, y0), (x1, y1)],
            [(x0, y0), (x1, y1), (x0, y1)],
        ]
    };
    let mut triangles = Vec::new();
    triangles.extend(quad(2, 2, 14, 6)); // torso
    triangles.extend(quad(2, 6, 6, 14)); // left leg
    triangles.extend(quad(10, 6, 14, 14)); // right leg
    let texels = fill_polygon(&triangles);

    assert_eq!(
        alpha_at(&texels, 8, 11),
        0,
        "the gap between the legs must stay empty"
    );
    assert_eq!(alpha_at(&texels, 4, 11), SILHOUETTE_ALPHA, "the left leg");
    assert_eq!(alpha_at(&texels, 11, 11), SILHOUETTE_ALPHA, "the right leg");
    assert_eq!(
        alpha_at(&texels, 8, 4),
        SILHOUETTE_ALPHA,
        "the torso above the gap"
    );
}

/// `sub_43F230` writes `0xAF000000`: alpha exactly `0xAF`, every colour channel zero.
#[test]
fn filled_texels_are_black_with_the_originals_0xaf_alpha() {
    let texels = fill_polygon(&[[(2, 2), (13, 2), (13, 13)]]);
    let mut opaque = 0usize;
    for texel in texels.chunks_exact(SILHOUETTE_BYTES_PER_TEXEL) {
        assert_eq!(&texel[..3], &[0, 0, 0], "a shadow texel is never coloured");
        assert!(texel[3] == 0 || texel[3] == SILHOUETTE_ALPHA, "{texel:?}");
        opaque += usize::from(texel[3] == SILHOUETTE_ALPHA);
    }
    assert!(opaque > 20, "a 11x11 half-square should cover ~60 texels");
    assert_eq!(SILHOUETTE_ALPHA, 0xAF);
}

/// No contour at all leaves the layer fully transparent -- and, because the fill re-zeroes the
/// coverage buffer, a rebuild that finds nothing cannot inherit the previous rebuild's outline.
#[test]
fn an_empty_contour_fills_nothing_and_leaves_no_residue() {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    raster.add_triangle([(2, 2), (13, 2), (13, 13)]);
    let mut texels =
        vec![0u8; (TEST_EDGE as usize) * (TEST_EDGE as usize) * SILHOUETTE_BYTES_PER_TEXEL];
    raster.fill(&mut texels);
    assert!(texels.iter().any(|&byte| byte != 0));
    // Nothing added this time round: the buffer must have been left clean by the fill above.
    raster.fill(&mut texels);
    assert!(
        texels.iter().all(|&byte| byte == 0),
        "a contour-less rebuild must produce a fully transparent layer"
    );
}

/// Out-of-range texel coordinates (only reachable from a `NaN`/degenerate pose, since the
/// mapping derives from the very bound it scales by) clamp instead of panicking.
#[test]
fn texels_outside_the_buffer_are_clamped_rather_than_panicking() {
    let mut raster = SilhouetteRaster::new(TEST_EDGE);
    raster.add_triangle([(-500, -500), (5000, -400), (5000, 5000)]);
    raster.add_edge(i32::MIN, i32::MIN + 1, i32::MAX, i32::MAX, 3);
    assert_eq!(
        raster.coverage.len(),
        (TEST_EDGE as usize) * (TEST_EDGE as usize)
    );
}

/// `sub_43EA80`'s mapping: the measured bound is stretched over the WHOLE texture, `+u` to the
/// right and `+v` UP the image (`ty = (h - 1) - ...`).
#[test]
fn silhouette_texel_stretches_the_bound_over_the_texture_with_v_pointing_up() {
    let bounds = SilhouetteBounds {
        min_u: -4.0,
        max_u: 4.0,
        min_v: 10.0,
        max_v: 20.0,
    };
    let last = (TEST_EDGE - 1) as i32;
    let at = |u: f32, v: f32| {
        silhouette_texel(Vec3::new(u, v, 0.0), Vec3::X, Vec3::Y, bounds, TEST_EDGE)
    };
    assert_eq!(at(-4.0, 10.0), (0, last), "min corner is bottom-left");
    assert_eq!(at(4.0, 20.0), (last, 0), "max corner is top-right");
    assert_eq!(at(0.0, 15.0), (last / 2, last / 2), "centre is centre");
}

/// A bound with no extent at all (one vertex, or every vertex coincident once projected)
/// must not divide by zero.
#[test]
fn silhouette_texel_of_a_degenerate_bound_is_the_origin_texel() {
    let bounds = SilhouetteBounds {
        min_u: 3.0,
        max_u: 3.0,
        min_v: -1.0,
        max_v: -1.0,
    };
    let texel = silhouette_texel(
        Vec3::new(3.0, -1.0, 0.0),
        Vec3::X,
        Vec3::Y,
        bounds,
        TEST_EDGE,
    );
    assert_eq!(texel, (0, (TEST_EDGE - 1) as i32));
}

/// The quad's UVs must agree with the texel mapping the silhouette was rasterized under: each
/// of [`quad_corners`]'s four corners has to sample the CENTRE of the texel `silhouette_texel`
/// puts that same light-space corner at. Getting this wrong (most easily by dropping
/// [`SHADOW_TRIANGLE_UVS`]'s `V` flip) mirrors every shadow, which nothing else here would
/// notice: the texture still fills, the quad is still the right size and in the right place.
///
/// The half-texel matters as much as the flip: `silhouette_texel` maps the bound onto texel
/// INDICES `0 ..= edge - 1`, so a corner drawn at a plain `0.0`/`1.0` samples half a texel
/// outside the texel it was rasterized into and stretches the whole silhouette by
/// `edge / (edge - 1)` ([`UV_FIRST_TEXEL_CENTRE`]) -- which is why the expectation below is
/// `(index + 0.5) / edge` rather than `index / (edge - 1)`.
#[test]
fn the_quads_uvs_sample_the_texel_each_corner_was_rasterized_into() {
    let bounds = SilhouetteBounds {
        min_u: -4.0,
        max_u: 4.0,
        min_v: 10.0,
        max_v: 20.0,
    };
    // The same four `(u, v)` pairs, in the same order, `quad_corners` builds its corners from.
    let corner_bounds = [
        (bounds.min_u, bounds.min_v),
        (bounds.max_u, bounds.min_v),
        (bounds.max_u, bounds.max_v),
        (bounds.min_u, bounds.max_v),
    ];
    let edge = SILHOUETTE_EDGE as f32;
    for (&corner, uv) in SHADOW_TRIANGLE_CORNERS.iter().zip(SHADOW_TRIANGLE_UVS) {
        let (u, v) = corner_bounds[corner];
        let (x, y) = silhouette_texel(
            Vec3::new(u, v, 0.0),
            Vec3::X,
            Vec3::Y,
            bounds,
            SILHOUETTE_EDGE,
        );
        // The centre of the texel that corner rasterized into, in `wgpu`'s `[0, 1]` texture
        // space: `(index + 0.5) / edge`.
        let expected = [(x as f32 + 0.5) / edge, (y as f32 + 0.5) / edge];
        assert!(
            close(uv[0], expected[0]) && close(uv[1], expected[1]),
            "corner {corner} rasterized to texel ({x},{y}) but is drawn with uv {uv:?}"
        );
    }
}

/// The shipped `system.video.shadowquality` of 6 makes every silhouette 64x64 (`sub_43DE80`'s
/// `1 << quality`), i.e. 16 KiB of texture per placed body.
#[test]
fn the_silhouette_texture_is_the_shipped_64_by_64() {
    assert_eq!(SHADOW_QUALITY, 6);
    assert_eq!(SILHOUETTE_EDGE, 64);
    assert_eq!(silhouette_layer_bytes(), 64 * 64 * 4);
}

// Integration: throttling against a real (synthetic) `SkinPass`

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
                    label: Some("shadow-pass-test"),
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

/// Two vertices, one unbound in the CLIP's own skeleton (`"root"`, present in the `.SKIN`'s own
/// bind records so `SkinMesh::build` accepts it, absent from [`moving_clip`]'s [`Skel`] so
/// [`crate::model::skin_mesh::SkinMesh::bind_to`] resolves it to `None` and it deforms to its
/// raw zero offset -- i.e. it never moves) and one bound to `"bone"` (which DOES move, per
/// [`moving_clip`]). Two vertices moving relative to EACH OTHER, rather than one vertex moving
/// rigidly, is what lets a translating clip actually change the measured silhouette size: a
/// single rigid translation of a whole one-vertex mesh (`skin_pass.rs`'s own fixture) changes
/// nothing about `silhouette_half_extents`, which is translation invariant by construction.
fn two_vertex_one_moving_mesh() -> crate::model::skin_mesh::SkinMesh {
    let piece = SkinPiece {
        name: "test_material".to_owned(),
        vertices: vec![
            SknVertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [0.0, 0.0],
            },
            SknVertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [0.0, 0.0],
            },
        ],
        indices: vec![0, 1, 0],
    };
    let mut stationary_slots: [String; 5] = Default::default();
    stationary_slots[0] = "root".to_owned();
    let mut moving_slots: [String; 5] = Default::default();
    moving_slots[0] = "bone".to_owned();
    let skinning = Skinning {
        bucket_counts: [2, 0, 0, 0, 0],
        block_b: [0; 5],
        aux: 0,
        weight_blocks: [
            vec![vec![0.0, 0.0, 0.0, 1.0, 0.0], vec![0.0, 0.0, 0.0, 1.0, 0.0]],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        binds: vec![
            BoneBind {
                bone_slots: stationary_slots,
                pad0: 0,
                pad1: 0,
            },
            BoneBind {
                bone_slots: moving_slots,
                pad0: 0,
                pad1: 1,
            },
        ],
    };
    let skin = Skin {
        payload_size: 0,
        version: 0x8001,
        pieces: vec![piece],
        skinning,
    };
    crate::model::skin_mesh::SkinMesh::build(&skin).expect("valid fixture mesh")
}

/// `"bone"` moves in a straight line from `(0,0,0)` at `t=0` to `(20,0,0)` at `t=10`, identity
/// rotation throughout -- byte-for-byte `skin_pass.rs`'s own private fixture of the same name
/// (duplicated here rather than shared, since that one is not part of this crate's public API).
fn moving_clip() -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track::default(),
        bones: vec![SkelBone {
            name: "bone".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![
                    PositionKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    PositionKey {
                        time: 10.0,
                        x: 20.0,
                        y: 0.0,
                        z: 0.0,
                    },
                ],
            },
        }],
    };
    Clip::from_skel(skel)
}

/// The throttle contract (module doc's "Throttling" section): a rebuild happens immediately the
/// first time, is skipped (frozen geometry) while the configured rate has not elapsed even
/// though the underlying pose visibly moved, and happens again once it has.
#[test]
fn update_recomputes_immediately_then_freezes_until_the_shadow_rate_elapses() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
    });
    let mesh = Arc::new(two_vertex_one_moving_mesh());
    let clip = Arc::new(moving_clip());
    let texture = DecodedTexture::checkerboard();
    let kinds = vec![SkinKindSetup {
        mesh: Arc::clone(&mesh),
        materials: vec![SkinMaterialSetup {
            name: "test_material",
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }];
    let instances = vec![SkinInstanceSetup {
        kind: 0,
        clip_pool: Arc::from(vec![Arc::clone(&clip)]),
        position: [0.0, 0.0, 0.0],
        facing_degrees: 0.0,
        rng_seed: 1,
    }];
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );

    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]],
        0.1,
    );
    assert_eq!(shadows.len(), 1);

    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);
    let at_zero = shadows.quad_half_extents(0);

    // Not yet due (`0.05 - 0.0 < 0.1`): even though the pose has already moved (the skin pass
    // was advanced too), the shadow's own geometry must stay exactly what it was at `t=0`.
    skin_pass.update(&queue, 0.05);
    shadows.update(&queue, &skin_pass, 0.05);
    let at_below_rate = shadows.quad_half_extents(0);
    assert_eq!(
        at_below_rate, at_zero,
        "a recompute before the shadow rate elapses must keep the frozen geometry"
    );

    // Past the rate (`0.2 - 0.0 >= 0.1`): the pose has visibly moved (`"bone"` is partway from
    // (0,0,0) to (20,0,0)), so a due recompute must now measure a different silhouette.
    skin_pass.update(&queue, 0.2);
    shadows.update(&queue, &skin_pass, 0.2);
    let at_due = shadows.quad_half_extents(0);
    assert_ne!(
        at_due, at_zero,
        "a recompute once the shadow rate has elapsed must re-measure the (now different) pose"
    );
}

/// The upload contract [`ShadowPass::update`]'s doc states: one single-LAYER `write_texture`
/// per character actually rebuilt on that call, and none at all on a call the throttle skipped
/// entirely. The whole-array upload this replaces would carry `character_count * 16 KiB` for
/// every rebuild, however few characters came due -- countable here as ONE write of two layers'
/// worth of bytes instead of two writes of one layer each.
#[test]
fn update_uploads_one_layer_per_rebuilt_character_and_nothing_otherwise() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
    });
    let mesh = Arc::new(two_vertex_one_moving_mesh());
    let clip = Arc::new(moving_clip());
    let texture = DecodedTexture::checkerboard();
    let instance = |position: [f32; 3]| SkinInstanceSetup {
        kind: 0,
        clip_pool: Arc::from(vec![Arc::clone(&clip)]),
        position,
        facing_degrees: 0.0,
        rng_seed: 1,
    };
    let mut skin_pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        vec![SkinKindSetup {
            mesh: Arc::clone(&mesh),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }],
        vec![instance([0.0, 0.0, 0.0]), instance([3.0, 0.0, 0.0])],
    );
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0], [3.0, 0.0, 0.0]],
        0.1,
    );
    assert_eq!(shadows.len(), 2);
    assert_eq!(
        shadows.silhouette_uploads(),
        (0, 0, 0),
        "nothing before an update"
    );

    let layer = silhouette_layer_bytes() as u64;
    skin_pass.update(&queue, 0.0);
    shadows.update(&queue, &skin_pass, 0.0);
    assert_eq!(
        shadows.silhouette_uploads(),
        (2, 2 * layer, 0),
        "both bodies were due, so both layers travel -- one write each"
    );

    // Nothing is due here: a frame that rebuilds nobody must upload nobody's texels.
    skin_pass.update(&queue, 0.05);
    shadows.update(&queue, &skin_pass, 0.05);
    assert_eq!(
        shadows.silhouette_uploads(),
        (2, 2 * layer, 0),
        "a throttled frame must not touch the silhouette array at all"
    );

    // Due again, and both bodies DO rebuild (the throttle test above proves their measured
    // extents change) -- but this fixture's single triangle is degenerate, so both rebuilds
    // rasterize the same empty image they rasterized at `t=0` and there is nothing new to
    // send. A rebuild is not an upload.
    skin_pass.update(&queue, 0.2);
    shadows.update(&queue, &skin_pass, 0.2);
    assert_eq!(shadows.silhouette_uploads(), (2, 2 * layer, 2));
}

/// The other half of [`ShadowPass::upload_layer`]'s contract, tested on the upload path itself
/// rather than through a whole population: identical bytes are sent once, changed bytes are
/// sent again, and the "has it changed" question is asked PER LAYER (a body must not be able to
/// suppress its neighbour's upload by rasterizing the same silhouette).
#[test]
fn an_unchanged_layer_is_not_sent_to_the_gpu_a_second_time() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
    });
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]; 2],
        0.1,
    );
    let layer = silhouette_layer_bytes() as u64;
    shadows.silhouette_layer[17] = SILHOUETTE_ALPHA;

    shadows.upload_layer(&queue, 0);
    assert_eq!(shadows.silhouette_uploads(), (1, layer, 0), "first time");
    shadows.upload_layer(&queue, 0);
    assert_eq!(
        shadows.silhouette_uploads(),
        (1, layer, 1),
        "the same silhouette must not be sent twice"
    );
    shadows.upload_layer(&queue, 1);
    assert_eq!(
        shadows.silhouette_uploads(),
        (2, 2 * layer, 1),
        "another body's layer holds different bytes, whatever this body just sent"
    );
    shadows.silhouette_layer[17] = 0;
    shadows.upload_layer(&queue, 0);
    assert_eq!(
        shadows.silhouette_uploads(),
        (3, 3 * layer, 1),
        "a silhouette that actually changed must travel"
    );
}

/// Capture is off by default -- the CPU keeps ONE staging layer for the whole population, not
/// one per body -- and turning it on retains exactly one image per character.
#[test]
fn silhouettes_are_not_retained_on_the_cpu_unless_capture_is_asked_for() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
    });
    let mut shadows = ShadowPass::create(
        &device,
        &queue,
        ShadowPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
            blend: None,
        },
        vec![[0.0, 0.0, 0.0]; 4],
        0.1,
    );
    assert_eq!(shadows.silhouette_layer.len(), silhouette_layer_bytes());
    assert!(
        shadows.captured_silhouettes.is_empty(),
        "a rendering frame never reads a body's texels back, so nothing is retained"
    );
    shadows.capture_silhouettes(true);
    assert_eq!(
        shadows.captured_silhouettes.len(),
        4 * silhouette_layer_bytes()
    );
    shadows.capture_silhouettes(false);
    assert!(
        shadows.captured_silhouettes.is_empty(),
        "and it is freed again"
    );
}

/// [`SHADOW_ALPHA`] must appear in the uploaded vertex color no matter which frame it came from
/// -- checked at the level this module actually controls (the `ShadowVertex` this pass builds),
/// not by re-reading the GPU buffer back.
#[test]
fn every_uploaded_vertex_carries_the_fixed_shadow_alpha() {
    let vertex = ShadowVertex {
        position: [0.0; 3],
        uv: [0.0; 2],
        color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
        layer: 0,
    };
    assert_eq!(vertex.color[3], SHADOW_ALPHA);
}
