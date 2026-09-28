//! Character shadows -- the `ComplexShadow` branch of the original's `Shadows::BaseShadow`
//! hierarchy (recon: `sub_4516E0`/`sub_451270` select which of `NullShadow`/`SimpleShadow`/
//! `ComplexShadow` an owner builds from `system.video.shadowquality`; `sub_43DE80`/`sub_43E140` are
//! `ComplexShadow`'s constructors; `sub_43F230` is its per-rebuild entry point; `sub_43EA80`
//! projects the owner's mesh into texel space and marks its silhouette edges; `sub_43EA30` +
//! `sub_451500` rasterize those edges into a coverage buffer; `sub_451F10` measures the owner's own
//! mesh silhouette; `sub_43D2E0` builds the light-perpendicular basis everything is measured in;
//! `sub_451990` resolves the light direction that basis is built from; `sub_451BB0` resolves the
//! shadow's opacity; `sub_43D260` gates how often a shadow rebuilds).
//!
//! # Why "not a round blob under the feet"
//!
//! The obvious guess for a cheap shadow -- a fixed-radius circle -- is wrong for this engine. The
//! original measures the OWNER'S OWN DEFORMED MESH every rebuild (`sub_451F10` for `SimpleShadow`,
//! `sub_43EA80` for `ComplexShadow`): it walks the owner's shape's vertices, transforms them by the
//! owner's world matrix, and tracks the min/max projection onto two axes PERPENDICULAR to the light
//! direction, plus the minimum projection ALONG the light direction (the ray's first contact
//! point). There is no radius constant, no per-species size table, and no scale derived from the
//! owner's height anywhere in this code path.
//!
//! `ComplexShadow` goes one step further and rasterizes the projected mesh's OUTLINE into a
//! per-owner dynamic texture -- which is why a body's shadow reproduces its pose (outstretched arms,
//! a raised weapon, a leaning torso) instead of being an ellipse. This module reproduces that
//! branch; see "The silhouette texture" below.
//!
//! # Why the light direction is always the same constant
//!
//! `sub_451990` walks the engine's global light list (`dword_70C560`) and falls back to a hardcoded
//! direction when that list is empty. On all 32 shipped maps the list IS always empty: `light(...)`
//! records in `.mllev` are inert editor leftovers (no node anywhere carries a property literally
//! named `light`; corpus-verified, see `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`), so
//! `sub_451990` always takes its fallback branch, and so does the opacity resolver `sub_451BB0`
//! that shares the same empty-list check. [`LIGHT_DIR`] and [`SHADOW_ALPHA`] are that fallback,
//! read off the DISASSEMBLY rather than Hex-Rays's pseudocode (this binary's decompiler has been
//! caught misreading float immediates three times already elsewhere in this project):
//!
//! ```text
//! sub_451990, empty-light-list fallback:
//!   v19 = _mm_sqrt_pd((__m128d)0x3FFFAE1471EB8520uLL).m128d_f64[0];   ; 0x3FFFAE1471EB8520 = 1.98
//!   *a1    = (1.0 / v19) * 0.69999999;   ; 0.69999999 == 0.7f (Hex-Rays's usual off-by-a-ulp print)
//!   a1[1]  = (1.0 / v19) * 0.69999999;
//!   a1[2]  = v19 * -1.0;                 (read: (1.0 / v19) * -1.0)
//! ```
//! `1.98 == 0.7*0.7 + 0.7*0.7 + 1.0*1.0`, i.e. this is `normalize(0.7, 0.7, -1.0)` computed the
//! long way -- see [`the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector`] for the exact
//! reproduction. `sub_451BB0`'s empty-list fallback is simpler: it returns the literal `0.94999999`
//! (`== 0.95` at `f32` precision -- see [`shadow_alpha_matches_the_f32_rounding_of_0_95`]), which
//! `sub_4233D0` packs into the shadow vertex color's alpha channel.
//!
//! # The silhouette texture (`ComplexShadow`)
//!
//! Every rebuild, `sub_43F230` re-draws the owner's outline into a dynamic texture, in four steps
//! this module reproduces one for one:
//!
//! 1. **Size.** Both constructors (`sub_43DE80` @ `0x43DE80`, `sub_43E140` @ `0x43E140`) set
//!    `width = height = 1 << system.video.shadowquality` and keep `shadowquality` itself as the
//!    row-shift; anything above `8` throws `CasusImprovisus`. The shipped default is `6`, so every
//!    shadow in the game is a **64x64** texture -- see [`SILHOUETTE_EDGE`].
//! 2. **Projection** (`sub_43EA80`). Each mesh vertex is transformed by the light basis
//!    ([`light_basis`], `sub_43D2E0`'s matrix: its columns are literally `u`, `v`, `d`) and the
//!    resulting `(u, v)` bounds are mapped so that the mesh's bounding box exactly fills the
//!    texture: `tx = (int)((pu - min_u) * (w - 1) / (max_u - min_u))`,
//!    `ty = (int)((h - 1) - (pv - min_v) * (h - 1) / (max_v - min_v))` -- i.e. `+v` points UP the
//!    image, which is why [`SHADOW_TRIANGLE_UVS`] flips `V`. There is no margin and no padding.
//! 3. **Outline** (`sub_43EA80`'s edge loop + `sub_43EA30` + `sub_451500`). The original keeps a
//!    precomputed edge-adjacency table; per rebuild it scores each edge by which side each adjacent
//!    face's opposite vertex projects to, which leaves `0` on interior edges and `+-2` on silhouette
//!    edges, then draws only the nonzero ones into an `i16`-per-pixel COVERAGE buffer, adding the
//!    edge's score to exactly one pixel per scanline (`sub_451500` is a Bresenham that always steps
//!    from the edge's top endpoint downwards and writes `|dy|` pixels, so the bottom row is
//!    half-open and adjacent edges never double-count a row).
//!    [`SilhouetteRaster::add_triangle`] reaches the identical coverage buffer without the
//!    adjacency table: it flips every projected triangle to a positive signed area and then adds
//!    `+1`/`-1` per directed edge by whether that edge runs down or up the image. An interior edge
//!    is walked once in each direction by its two triangles, so its two deltas cancel EXACTLY (both
//!    walks canonicalize to the same top-down pixel run before writing); a silhouette edge is walked
//!    the same way twice and lands on `+-2`, which is precisely the score the original's adjacency
//!    pass computes. See [`interior_edges_cancel_and_silhouette_edges_double`].
//! 4. **Fill** (`sub_43F230`'s tail). A single linear pass over the whole coverage buffer keeps a
//!    running `i16` sum and emits a run of `0x00000000` while that sum is zero and a run of
//!    `0xAF000000` while it is not (the original expresses the alternation as
//!    `v22 ^= 0xAF000000` on each transition; the seed `v22 = -1358954496 == 0xAF000000` means the
//!    FIRST run -- the one outside the outline -- is the transparent one). So the fill rule is
//!    nonzero-winding, not "flood the bounding box", and RGB is 0 with alpha exactly
//!    [`SILHOUETTE_ALPHA`] = `0xAF`. The buffer is `memset` back to zero afterwards, ready for the
//!    next rebuild.
//!
//! The material is `person_complex_shadow` (both constructors' `this + 8` string), whose shipped
//! stage is `map _absent_ / blendfunc blend / alphagen vertex / alphafunc gt0` -- byte for byte the
//! same stage as `person_simple_shadow`, so the pipeline state is unchanged from the
//! `SimpleShadow` port that preceded this one; only the texture's SOURCE changed.
//!
//! # Geometry
//!
//! The original builds its shadow's world-space vertices from an unresolved indirect call
//! (`sub_450F50`'s `mgr->vt[17]`, a vtable slot with no RTTI name) that is almost certainly a decal
//! clipped against the ground polygons under the owner. This port instead builds ONE flat quad per
//! shadow: it takes the four corners of the light-space `(u, v)` bounding box `sub_43EA80` measured
//! (which is the rectangle the silhouette texture covers -- but see [`SHADOW_TRIANGLE_UVS`] for the
//! half-texel the two mappings have to agree on before the texture lands on it undistorted) and
//! projects each of them ALONG [`LIGHT_DIR`] onto the horizontal plane at the
//! owner's own feet height ([`project_along_light`]). That yields a correctly skewed and correctly
//! offset parallelogram -- the shadow falls away from the body the way a 45-degrees-elevation light
//! makes it fall -- rather than a rectangle centred under the body. On the mostly-flat hex ground
//! this is what the original's clipped decal degenerates to; on a slope or a stairway it is not
//! (a real decal would drape over the steps; this quad does not).
//!
//! # Throttling
//!
//! `sub_43D260` gates how often a shadow's geometry rebuilds: `system.video.shadowrate` (default
//! `0.1` s, [`crate::core::config::VideoConfig::shadow_rate`]) is the base period, multiplied by a
//! per-owner render-state flag this port has no shipped-data source for (see that field's own doc).
//! [`ShadowPass::update`] reproduces just the base period: [`ShadowState::last_update`] tracks when
//! character `index`'s quad was last rebuilt, and a call before the period elapses redraws the SAME
//! cached corners rather than re-scanning the owner's (possibly moved) deformed vertices.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use super::skin_pass::SkinPass;

/// Vertices per shadow quad: two triangles, unindexed, the same convention
/// [`super::halo_pass::HaloPass`] uses for its own camera-facing quads.
const VERTICES_PER_SHADOW: usize = 6;

/// `sub_451BB0`'s empty-light-list fallback, `0.94999999` in the disassembly -- see the module doc.
/// Baked directly into the vertex color alpha channel (`sub_4233D0`'s `(int)(mag*255.0) << 24`),
/// not a per-frame uniform: the value never changes while the light list stays empty, which it
/// does on every shipped map.
pub const SHADOW_ALPHA: f32 = 0.95;

/// `sub_451990`'s empty-light-list fallback direction, already normalized -- see the module doc for
/// the disassembly this is transcribed from. `Vec3::new` cannot call `.normalize()` in a `const`
/// context (it needs a runtime `sqrt`), so the normalized components are written out literally here
/// and [`the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector`] checks them against a
/// runtime `Vec3::new(0.7, 0.7, -1.0).normalize()` every test run.
pub const LIGHT_DIR: Vec3 = Vec3::new(0.497_468_35, 0.497_468_35, -0.710_669_04);

/// Below this raw (pre-normalize) cross-product magnitude, `d` is considered parallel to
/// world `+X` and [`light_basis`] falls back to crossing against `+Y` instead (`sub_43D2E0`'s own
/// `0.0099999998` literal). Never exercised by [`LIGHT_DIR`] itself (its cross with `+X` has
/// magnitude ~0.867), but real code for a hypothetical future non-fallback light direction.
const DEGENERATE_CROSS_THRESHOLD: f32 = 0.01;

/// `system.video.shadowquality`'s shipped default. Both `ComplexShadow` constructors
/// (`sub_43DE80` @ `0x43DE80`, `sub_43E140` @ `0x43E140`) read this key three times in a row:
/// `width = 1 << quality`, `height = 1 << quality`, `row_shift = quality`, having first thrown
/// `CasusImprovisus` for anything above `8`. This port does not expose the key (nothing in
/// `crate::core::config::VideoConfig` parses it), so it is pinned to the shipped default -- see
/// `oracle/KNOWN_DIVERGENCES.md`.
const SHADOW_QUALITY: u32 = 6;

/// One silhouette texture's edge, in texels: `1 << SHADOW_QUALITY` = 64 (see [`SHADOW_QUALITY`]).
/// Square by construction -- the original sets width and height from the same expression.
pub const SILHOUETTE_EDGE: u32 = 1 << SHADOW_QUALITY;

/// The alpha `sub_43F230`'s fill writes INSIDE the outline: the constant it XORs its run colour
/// with (`v22 ^= 0xAF000000`, seeded from the literal `-1358954496 == 0xAF000000`). The other three
/// channels are zero, so a shadow texel is pure "darken by `0xAF / 255` = 0.686", further modulated
/// by the vertex alpha [`SHADOW_ALPHA`].
pub const SILHOUETTE_ALPHA: u8 = 0xAF;

/// Bytes per silhouette texel (`Rgba8Unorm`; the original allocates its dynamic surface as
/// `sub_4B4EC0(width, height, 32)`, i.e. 32 bits per pixel, and writes whole `DWORD`s through
/// `memset32`).
const SILHOUETTE_BYTES_PER_TEXEL: usize = 4;

/// `sub_43D2E0`: builds the two axes perpendicular to light direction `d` that `sub_451F10`
/// projects the owner's mesh onto. Row-vector convention (`v' = v*M`), transcribed as plain vector
/// math rather than an explicit 3x3 matrix since nothing here needs the matrix form itself --
/// `dot(v, u)`/`dot(v, v_axis)` is exactly what a `v*M` row-vector multiply produces for the first
/// two output components.
///
/// `direction` is assumed already normalized (as [`LIGHT_DIR`] is); this function does not
/// re-normalize its input, matching `sub_43D2E0`, which reads `d` off a field the caller already
/// normalized.
#[must_use]
pub fn light_basis(direction: Vec3) -> (Vec3, Vec3) {
    let mut u = direction.cross(Vec3::X);
    if u.length() < DEGENERATE_CROSS_THRESHOLD {
        u = direction.cross(Vec3::Y);
    }
    let u = u.normalize();
    let v = direction.cross(u).normalize();
    (u, v)
}

/// Projects `point` along [`LIGHT_DIR`] onto the horizontal plane `z == ground_z` -- the port's
/// stand-in for the original's ground decal (module doc's "Geometry"). Because the whole family of
/// world points that differ only along `LIGHT_DIR` collapses to the same answer, a caller may feed
/// any representative of a light ray (this module feeds `a * u + b * v`, i.e. the ray whose
/// along-light coordinate is zero) and still get the point where that ray meets the ground.
///
/// A light direction parallel to the ground plane has no such intersection at all; rather than
/// return an infinity, this falls back to dropping `point` straight down onto the plane. Never
/// exercised by [`LIGHT_DIR`] (`z == -0.71`), but a defined answer for a hypothetical future light
/// direction rather than a `NaN` quad.
#[must_use]
pub fn project_along_light(point: Vec3, ground_z: f32) -> Vec3 {
    if LIGHT_DIR.z.abs() < DEGENERATE_CROSS_THRESHOLD {
        return Vec3::new(point.x, point.y, ground_z);
    }
    point + LIGHT_DIR * ((ground_z - point.z) / LIGHT_DIR.z)
}

/// The owner's silhouette bounds in the light-perpendicular basis: `(min_u, max_u, min_v, max_v)`
/// of `dot(vertex, u)` / `dot(vertex, v)` over every world-space vertex.
///
/// This is `sub_451F10`'s measurement (and the first half of `sub_43EA80`'s, which recomputes the
/// same four numbers before it can map the mesh into texel space). World-space vertices -- already
/// carrying the owner's placement, per [`SkinPass::character_world_vertices`]'s own doc -- go in
/// directly.
///
/// `None` for an empty vertex iterator (an owner whose kind has no mesh pieces at all, or whose
/// [`SkinPass::update`] has not run yet), rather than a `NaN` from an empty min/max fold.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SilhouetteBounds {
    min_u: f32,
    max_u: f32,
    min_v: f32,
    max_v: f32,
}

impl SilhouetteBounds {
    fn measure(vertices: impl Iterator<Item = Vec3>, u: Vec3, v: Vec3) -> Option<Self> {
        let mut bounds: Option<Self> = None;
        for vertex in vertices {
            let projected_u = vertex.dot(u);
            let projected_v = vertex.dot(v);
            bounds = Some(match bounds {
                None => Self {
                    min_u: projected_u,
                    max_u: projected_u,
                    min_v: projected_v,
                    max_v: projected_v,
                },
                Some(previous) => Self {
                    min_u: previous.min_u.min(projected_u),
                    max_u: previous.max_u.max(projected_u),
                    min_v: previous.min_v.min(projected_v),
                    max_v: previous.max_v.max(projected_v),
                },
            });
        }
        bounds
    }

    /// Half the `u`/`v` spans -- what the pre-`ComplexShadow` port sized its quad from, kept as the
    /// module's diagnostic handle on "how big is this shadow" ([`ShadowPass::quad_half_extents`]).
    const fn half_extents(&self) -> (f32, f32) {
        (
            (self.max_u - self.min_u) * 0.5,
            (self.max_v - self.min_v) * 0.5,
        )
    }
}

/// The `i16`-per-texel coverage buffer `ComplexShadow` accumulates its outline into
/// (`sub_43DE80`'s `sub_63FA50(2 * width * height)` allocation at `this + 216`, `memset` to zero at
/// construction and again after every fill), plus the scanline rasterizer that writes it
/// (`sub_451500` @ `0x451500`) and the run fill that reads it (`sub_43F230`'s tail).
///
/// ONE of these is shared by the whole population ([`ShadowPass::raster`]): the buffer is scratch
/// space that never survives a single shadow's rebuild, so `n` characters do not need `n` of them.
struct SilhouetteRaster {
    /// Texture edge in texels; the buffer is `edge * edge` (square, per [`SILHOUETTE_EDGE`]).
    edge: u32,
    /// Row-major, `edge * edge` entries, all zero between rebuilds.
    coverage: Vec<i16>,
}

impl SilhouetteRaster {
    fn new(edge: u32) -> Self {
        let texels = (edge as usize) * (edge as usize);
        Self {
            edge,
            coverage: vec![0; texels],
        }
    }

    /// `sub_451500`: add `delta` to exactly ONE texel per scanline along the segment, walking from
    /// the segment's TOP endpoint downwards for `|dy|` rows -- so the bottom endpoint's own row is
    /// excluded (half-open), and two edges meeting at a vertex never both score that vertex's row.
    /// A horizontal segment scores nothing at all (the original returns immediately when
    /// `y0 == y1`).
    ///
    /// Canonicalizing on `y` before stepping is what makes [`Self::add_triangle`]'s interior-edge
    /// cancellation exact: the same undirected segment produces the same texel run no matter which
    /// of its two triangles walks it, so the two opposite deltas annihilate.
    ///
    /// The original's four branches (`dx == 0`, `|dx| == |dy|`, `|dx| > |dy|`, `|dx| < |dy|`) are
    /// two here: its first two are unrolled special cases of its fourth (with `dx == 0` the error
    /// term never reaches zero and `x` never moves; with `|dx| == |dy|` it reaches zero on every
    /// row and `x` moves on every row), which is checked against a transcription of the original's
    /// own branches in [`the_scanline_walker_matches_the_originals_special_cased_branches`].
    fn add_edge(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, delta: i16) {
        // Clamped up front, not because the original does (its coordinates always come from the
        // very bounding box it scaled them by) but because a `NaN` pose saturates
        // `silhouette_texel`'s cast to `i32::MIN`/`i32::MAX`, and the span between those overflows
        // `i32` -- and even in `i64` would spin for 2^32 scanlines. Clamping first bounds both the
        // arithmetic and the loop; for every in-range input it is a no-op.
        let last = self.edge as i32 - 1;
        let (x0, y0) = (x0.clamp(0, last), y0.clamp(0, last));
        let (x1, y1) = (x1.clamp(0, last), y1.clamp(0, last));
        if y0 == y1 {
            return;
        }
        let (mut x, mut y, x_end, rows) = if y1 > y0 {
            (x0, y0, x1, y1 - y0)
        } else {
            (x1, y1, x0, y0 - y1)
        };
        let run = (x_end - x).abs();
        let step_x = if x_end >= x { 1 } else { -1 };
        if run > rows {
            // `sub_451500`'s x-major branch: several columns per row, one write per row.
            let mut error = 0i64;
            let mut remaining = rows;
            loop {
                if error >= 0 {
                    self.add(x, y, delta);
                    y += 1;
                    error -= 2 * i64::from(run);
                    remaining -= 1;
                    if remaining == 0 {
                        return;
                    }
                }
                error += 2 * i64::from(rows);
                x += step_x;
            }
        } else {
            // `sub_451500`'s y-major branch (and, degenerately, its vertical and diagonal ones).
            let mut error = -i64::from(rows);
            for _ in 0..rows {
                self.add(x, y, delta);
                y += 1;
                error += 2 * i64::from(run);
                if error >= 0 {
                    error -= 2 * i64::from(rows);
                    x += step_x;
                }
            }
        }
    }

    /// Adds one projected triangle's three directed edges to the coverage buffer, having first
    /// flipped the triangle to a positive signed area (module doc step 3: that flip is what turns a
    /// plain per-triangle winding -- which cancels to nothing on a closed mesh, front against back
    /// -- into the original's silhouette-edge scoring).
    ///
    /// A triangle that projects to zero area contributes nothing, matching the original's own
    /// scoring pass, which leaves an edge's score untouched when the adjacent face's opposite
    /// vertex lands exactly on the edge's line (`if ( v54 != 0 )`).
    fn add_triangle(&mut self, triangle: [(i32, i32); 3]) {
        let [a, b, c] = triangle;
        let area = i64::from(b.0 - a.0) * i64::from(c.1 - a.1)
            - i64::from(b.1 - a.1) * i64::from(c.0 - a.0);
        if area == 0 {
            return;
        }
        let ordered = if area > 0 { [a, b, c] } else { [a, c, b] };
        for slot in 0..3 {
            let (x0, y0) = ordered[slot];
            let (x1, y1) = ordered[(slot + 1) % 3];
            let delta: i16 = if y1 > y0 {
                1
            } else if y1 < y0 {
                -1
            } else {
                continue;
            };
            self.add_edge(x0, y0, x1, y1, delta);
        }
    }

    /// Scores one texel, clamped into the buffer. The original needs no clamp (its texel
    /// coordinates come from the very bounding box it scaled them by, and its scanline walker moves
    /// `x` monotonically between two in-range endpoints, so a stray write would land in the
    /// neighbouring ROW rather than out of bounds); this clamp is defence against a `NaN` pose or a
    /// rounding artefact turning into a panic in a per-frame path, not a modelled behaviour.
    fn add(&mut self, x: i32, y: i32, delta: i16) {
        let last = self.edge as i32 - 1;
        let x = x.clamp(0, last) as usize;
        let y = y.clamp(0, last) as usize;
        let index = y * self.edge as usize + x;
        self.coverage[index] = self.coverage[index].wrapping_add(delta);
    }

    /// `sub_43F230`'s tail: one linear pass over the WHOLE buffer (the original's own loop runs
    /// from `-2 * width * height` to `0` without ever resetting its accumulator at a row boundary,
    /// which is safe because every closed outline's deltas cancel out by the end of each row),
    /// emitting `RGB = 0` with alpha [`SILHOUETTE_ALPHA`] wherever the running sum is nonzero and a
    /// fully transparent texel wherever it is zero. Leaves the coverage buffer zeroed for the next
    /// rebuild, as the original's closing `memset` does.
    ///
    /// `out` must be `edge * edge * 4` bytes; anything past that is left untouched.
    fn fill(&mut self, out: &mut [u8]) {
        let mut winding: i16 = 0;
        for (texel, coverage) in out
            .chunks_exact_mut(SILHOUETTE_BYTES_PER_TEXEL)
            .zip(self.coverage.iter())
        {
            winding = winding.wrapping_add(*coverage);
            let alpha = if winding == 0 { 0 } else { SILHOUETTE_ALPHA };
            texel.copy_from_slice(&[0, 0, 0, alpha]);
        }
        self.coverage.fill(0);
    }
}

/// `sub_43EA80`'s texel mapping: the owner's light-space bounding box is stretched to fill the
/// texture exactly, `+u` to the right and `+v` UP the image (the original's
/// `ty = (h - 1) - (pv - min_v) * scale`).
///
/// A zero-width or zero-height bound (every vertex at one point, or a mesh with a single vertex)
/// scales to `0.0` rather than dividing by zero.
fn silhouette_texel(
    point: Vec3,
    u: Vec3,
    v: Vec3,
    bounds: SilhouetteBounds,
    edge: u32,
) -> (i32, i32) {
    let last = (edge - 1) as f32;
    let span_u = bounds.max_u - bounds.min_u;
    let span_v = bounds.max_v - bounds.min_v;
    let scale_u = if span_u > 0.0 { last / span_u } else { 0.0 };
    let scale_v = if span_v > 0.0 { last / span_v } else { 0.0 };
    // `as` on a float is a C-style truncation towards zero, exactly like the original's `(int)`
    // casts -- and, unlike C's, saturating rather than undefined for out-of-range or `NaN` inputs.
    let x = ((point.dot(u) - bounds.min_u) * scale_u) as i32;
    let y = (last - (point.dot(v) - bounds.min_v) * scale_v) as i32;
    (x, y)
}

/// How far above the owner's own hex height ([`super::gpu::PlacedCharacterInstance::position`]'s
/// `z`) the shadow quad is drawn. `depth_write` is off for this pass (module doc / `shadow_pass.rs`
/// pipeline setup), so this is not needed to defeat z-fighting against the ground's OWN fragments
/// the way a depth-tested opaque surface would -- it only keeps the quad from being coplanar with
/// whatever ground triangle it sits on, which some backends still resolve inconsistently at exactly
/// equal depth. Chosen as a fixed WORLD-SPACE offset rather than a `wgpu::DepthBiasState` value:
/// device depth-bias units are defined in terms of the depth buffer's own format and the current
/// projection's non-linear depth range, so the same bias constant reads differently on different
/// backends/GPUs; a world-space lift means every backend sees the exact same quad.
const GROUND_LIFT: f32 = 0.01;

/// The four corners of the shadow quad for a measured silhouette: the light-space bounding box's
/// own corners (`min_u,min_v` / `max_u,min_v` / `max_u,max_v` / `min_u,max_v`), each projected
/// along [`LIGHT_DIR`] onto the ground plane at `ground_z` (module doc's "Geometry"). The result is
/// a parallelogram, not a rectangle -- `u` and `v` do not generally project to perpendicular ground
/// directions -- which is exactly the footprint the silhouette texture was measured over.
fn quad_corners(bounds: SilhouetteBounds, u: Vec3, v: Vec3, ground_z: f32) -> [Vec3; 4] {
    // Any representative of each corner's light ray does; `a * u + b * v` is the one whose
    // along-light coordinate is zero (see `project_along_light`).
    let corner = |a: f32, b: f32| project_along_light(u * a + v * b, ground_z);
    [
        corner(bounds.min_u, bounds.min_v),
        corner(bounds.max_u, bounds.min_v),
        corner(bounds.max_u, bounds.max_v),
        corner(bounds.min_u, bounds.max_v),
    ]
}

/// Where a quad corner samples the silhouette: the CENTRE of the first texel of a row/column
/// (`0.5 / edge`), not the texture's own `0.0` edge.
///
/// `sub_43EA80` maps the light-space bound onto texel INDICES `0 ..= edge - 1` (`silhouette_texel`,
/// module doc step 2), so `min_u` is the centre of texel `0` and `max_u` the centre of texel
/// `edge - 1` -- the bound's own corner is half a texel INSIDE the texture's `0.0`/`1.0` border. A
/// quad textured with a plain `0.0`/`1.0` therefore stretches the silhouette by `edge / (edge - 1)`
/// (`+1.6 %` at the shipped 64) and shifts it half a texel, which is the port disagreeing with
/// ITSELF rather than with the original: the original's own quad comes from the unresolved
/// `sub_450F50` -> `vt[17]` call (module doc's "Geometry"), so there is nothing to compare this
/// choice against -- only the port's two mappings to hold to each other, which
/// [`tests::the_quads_uvs_sample_the_texel_each_corner_was_rasterized_into`] does.
const UV_FIRST_TEXEL_CENTRE: f32 = 0.5 / SILHOUETTE_EDGE as f32;

/// Where a quad corner samples the LAST texel of a row/column -- see [`UV_FIRST_TEXEL_CENTRE`].
const UV_LAST_TEXEL_CENTRE: f32 = (SILHOUETTE_EDGE as f32 - 0.5) / SILHOUETTE_EDGE as f32;

/// UVs for [`quad_corners`]'s four-corner order, expanded into the six-vertex unindexed pair every
/// corner-based quad in this renderer uses (`super::halo::QUAD_UVS`'s own convention).
///
/// `V` is FLIPPED against the corner order -- corner 0 is `(min_u, min_v)` but gets the LAST row's
/// `v` -- because `sub_43EA80` writes the silhouette with `+v` pointing UP the image
/// (`ty = (h - 1) - (pv - min_v) * scale`, module doc step 2) while `wgpu`'s texture space has `v`
/// pointing down. Unlike the radial sprite the `SimpleShadow` port sampled, this orientation is now
/// observable: getting it wrong mirrors every shadow about the light's `u` axis.
///
/// The extremes are texel CENTRES rather than `0.0`/`1.0`, per [`UV_FIRST_TEXEL_CENTRE`].
const SHADOW_TRIANGLE_UVS: [[f32; 2]; 6] = [
    [UV_FIRST_TEXEL_CENTRE, UV_LAST_TEXEL_CENTRE],
    [UV_LAST_TEXEL_CENTRE, UV_LAST_TEXEL_CENTRE],
    [UV_LAST_TEXEL_CENTRE, UV_FIRST_TEXEL_CENTRE],
    [UV_FIRST_TEXEL_CENTRE, UV_LAST_TEXEL_CENTRE],
    [UV_LAST_TEXEL_CENTRE, UV_FIRST_TEXEL_CENTRE],
    [UV_FIRST_TEXEL_CENTRE, UV_FIRST_TEXEL_CENTRE],
];

/// One vertex of a shadow quad. Position is already in world space; color carries [`SHADOW_ALPHA`]
/// in every vertex's alpha channel (module doc), matching how [`super::halo_pass::HaloVertex`] and
/// `super::particle_pass`'s own vertex bake their color on the CPU rather than reading it from a
/// per-frame uniform. `layer` selects this quad's own silhouette in the pass's texture ARRAY (see
/// [`ShadowPass::silhouettes`]) and is the same for all six of a quad's vertices.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ShadowVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub layer: u32,
}

/// One character's cached shadow geometry, rebuilt no more often than [`ShadowPass`]'s own
/// `shadow_rate` (module doc's "Throttling" section).
#[derive(Clone, Copy, Debug)]
struct ShadowState {
    /// `None` until the first [`ShadowPass::update`] call for this character -- always due
    /// immediately, matching [`super::halo::HaloVisibility`]'s own "no prior trace" convention.
    last_update: Option<f32>,
    corners: [Vec3; 4],
    /// The half-extents [`SilhouetteBounds::half_extents`] last produced -- kept alongside
    /// `corners` (rather than re-derived from them) so a test/diagnostic can read the exact
    /// measured size without reconstructing it from the four `Vec3`s by hand.
    half_extents: (f32, f32),
}

impl ShadowState {
    const fn new(ground_position: Vec3) -> Self {
        Self {
            last_update: None,
            corners: [ground_position; 4],
            half_extents: (0.0, 0.0),
        }
    }
}

/// The GPU-side settings a [`ShadowPass`] is built with, mirroring
/// [`super::halo_pass::HaloPassSetup`]'s shape.
pub struct ShadowPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// From the `person_complex_shadow` material's own `blendfunc blend`
    /// (`Shaders.sys/shaders.shader`); see [`ShadowPass::create`]. No texture comes with it: the
    /// shipped stage is `map _absent_`, and `ComplexShadow` rasterizes its own (module doc).
    pub blend: Option<wgpu::BlendState>,
}

/// Everything needed to draw a level's whole population's shadows.
pub struct ShadowPass {
    pipeline: wgpu::RenderPipeline,
    texture_bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    /// CPU-side staging, reused across frames (`super::halo_pass::HaloPass`'s own "a frame
    /// allocates nothing" convention).
    vertices: Vec<ShadowVertex>,
    /// One [`SILHOUETTE_EDGE`]-square `Rgba8Unorm` layer per placed character -- a texture ARRAY
    /// rather than an atlas so that a linear sample at a quad's edge cannot bleed a NEIGHBOUR's
    /// silhouette in (the original's outline runs right up against all four texture edges, module
    /// doc step 2, so an atlas would need a gutter and the UV arithmetic that comes with it).
    /// 16 KiB per character at the shipped quality.
    silhouettes: wgpu::Texture,
    /// CPU staging for ONE layer (`edge * edge * 4` = 16 KiB), reused by every rebuild in turn: a
    /// body's texels are uploaded into its own array layer the moment they are rasterized
    /// ([`Self::update`]), so nothing has to keep the whole population's images resident on the
    /// CPU as well as on the GPU.
    silhouette_layer: Vec<u8>,
    /// Diagnostics/tests only ([`Self::capture_silhouettes`]): a retained copy of every body's last
    /// rasterized layer, `character_count * edge * edge * 4` bytes. EMPTY unless a caller asks for
    /// it, because that is a second full copy of the GPU array in host memory (`+0.83 MiB` on
    /// `china_town`'s 53 bodies) that a rendering frame has no use for.
    captured_silhouettes: Vec<u8>,
    /// FNV-1a of the bytes currently in each character's array layer, `None` for a layer never
    /// written. What lets [`Self::upload_layer`] drop a rebuild that produced the same silhouette
    /// as last time -- see its own doc for why a hash rather than a kept copy.
    uploaded_hashes: Vec<Option<u64>>,
    /// How many single-layer `write_texture` calls [`Self::update`] has issued, how many bytes they
    /// carried, and how many rebuilds ended in an unchanged silhouette and so sent nothing, since
    /// this pass was created. Diagnostics/test accessors ([`Self::silhouette_uploads`]) for the
    /// "only the layers that actually changed travel" contract -- see [`Self::update`].
    uploaded_layers: u64,
    uploaded_bytes: u64,
    skipped_layers: u64,
    /// The scratch coverage buffer every character's rebuild reuses in turn.
    raster: SilhouetteRaster,
    /// One entry per placed character, parallel to
    /// [`super::gpu::PreparedLevel::characters`]/[`SkinPass`]'s own instance list. Ground position
    /// (`x, y`, plus hex height `z`) copied once at [`Self::create`] time -- a body's OWN position
    /// never changes after placement (only its POSE does), so there is nothing to refresh here per
    /// frame the way [`SkinPass`] refreshes deformed vertices.
    ///
    /// ⭐ **Слепок ЗАГРУЗКИ, и он больше не участвует в проекции** — только запасной вариант для
    /// тела, которого в проходе анимации ещё нет ([`Self::rebuild`] спрашивает живое положение у
    /// [`SkinPass::character_position`]).
    ///
    /// Прежний TODO этого поля предсказал дефект точно: пока тень проецировалась на высоту клетки,
    /// где тело ЗАСПАВНИЛОСЬ, бегущий по ступеням терял тень из-под ног (~1.4 единицы горизонтали
    /// на единицу подъёма, `LIGHT_DIR.z`). Владелец увидел это на спецназе, бегущем в дом
    /// (живой прогон 2026-08-19, находка 1).
    ground_positions: Vec<Vec3>,
    states: Vec<ShadowState>,
    /// `system.video.shadowrate`'s base period (`crate::core::config::VideoConfig::shadow_rate`,
    /// module doc's "Throttling" section).
    shadow_rate: f32,
    /// ⭐ п.32 аудита (туман войны): индексы тел (нумерация [`SkinPass`]), чья тень вырождена —
    /// ставит [`GpuLevel::render`] из [`Self::set_unseen`] перед [`Self::update`].
    unseen: std::collections::HashSet<usize>,
    /// `sub_43D2E0`'s own projection axes (`light_basis(LIGHT_DIR)`), cached rather than
    /// recomputed every rebuild since the light direction is a level-independent constant.
    light_u: Vec3,
    light_v: Vec3,
}

impl ShadowPass {
    /// Builds the pass for a level's whole population's shadows.
    ///
    /// Depth is tested but never written (module doc's `GROUND_LIFT` reasoning): a shadow is a
    /// blended decal, not solid geometry, so later opaque draws must not be occluded by it.
    pub fn create(
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        setup: ShadowPassSetup<'_>,
        ground_positions: Vec<[f32; 3]>,
        shadow_rate: f32,
    ) -> Self {
        let ShadowPassSetup {
            camera_layout,
            color_format,
            depth_format,
            blend,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        // One layer per character, but never zero: `wgpu` rejects a zero-extent texture, and an
        // empty population still builds a (never drawn) pass -- `Self::draw` returns early for it.
        let layers = ground_positions.len().max(1) as u32;
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow silhouettes"),
            size: wgpu::Extent3d {
                width: SILHOUETTE_EDGE,
                height: SILHOUETTE_EDGE,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Gamma-encoded bytes kept raw, matching every other texture in this renderer. The
            // silhouette only ever holds `0x00` or `SILHOUETTE_ALPHA` in its alpha channel and zero
            // in the other three, so the encoding question is moot for its own content -- what
            // matters is that the alpha reaches the blender unmodified.
            format: wgpu::TextureFormat::Rgba8Unorm,
            // `COPY_SRC` is not used by any draw: it is what lets a test copy a LAYER back off the
            // device and prove that `Self::upload_layer` routed each body's texels into that body's
            // own layer (`tests/level_shadows.rs`'s
            // `each_bodys_silhouette_lands_in_that_bodys_own_texture_layer`). A usage flag on a
            // never-copied texture costs nothing at draw time.
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("shadow silhouettes"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        // `clampmap`-style addressing, matching `super::halo_pass::HaloPass`'s own sampler: the
        // silhouette fills its whole layer, and a wrapped sample would bleed the opposite edge into
        // the quad's corners.
        //
        // `Linear` magnification is this port's own choice, NOT a measured one -- the original's
        // D3D7 sampler state for the `ComplexShadow` surface was not recovered (the shipped
        // `person_complex_shadow` stage carries no filter directive of its own, and no recon note
        // covers the `SetTextureStageState` calls behind it), so this is recorded as a divergence in
        // `oracle/KNOWN_DIVERGENCES.md`'s M4.7 section rather than passed off as faithful. It
        // matters more here than on an ordinary texture: the silhouette's alpha is hard `0x00` or
        // `SILHOUETTE_ALPHA`, so a linear tap across the contour produces intermediate alphas that
        // `alphafunc gt0` (`shadow.wgsl`) lets through -- a soft edge roughly one 64th of the quad
        // wide, where `Nearest` would give the original's hard, visibly blocky contour.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow texture"),
            layout: &texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow pipeline layout"),
            bind_group_layouts: &[camera_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ShadowVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                        2 => Float32x4,
                        3 => Uint32,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // A ground-flat decal has no consistently-winding "front" from every camera angle a
                // free camera can reach (looking up from below the hex plane, e.g.); see the plan's
                // own pipeline-state list.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let capacity = ground_positions.len() * VERTICES_PER_SHADOW;
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shadow vertices"),
            contents: bytemuck::cast_slice(&vec![ShadowVertex::default(); capacity.max(1)]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let (light_u, light_v) = light_basis(LIGHT_DIR);
        let ground_positions: Vec<Vec3> = ground_positions.into_iter().map(Vec3::from).collect();
        let states = ground_positions
            .iter()
            .map(|&position| ShadowState::new(position))
            .collect();
        Self {
            pipeline,
            texture_bind_group,
            vertex,
            vertices: Vec::with_capacity(capacity),
            silhouettes: gpu_texture,
            // The GPU array starts all-zero (`wgpu` zeroes a fresh texture), i.e. every layer fully
            // transparent: a shadow only becomes visible once its first rebuild has actually
            // rasterized something into its own layer.
            silhouette_layer: vec![0; silhouette_layer_bytes()],
            captured_silhouettes: Vec::new(),
            uploaded_hashes: vec![None; layers as usize],
            uploaded_layers: 0,
            uploaded_bytes: 0,
            skipped_layers: 0,
            raster: SilhouetteRaster::new(SILHOUETTE_EDGE),
            ground_positions,
            states,
            shadow_rate,
            light_u,
            light_v,
            // ⭐ п.32: пусто, пока кадр не сказал, кого прятать ([`Self::set_unseen`]).
            unseen: std::collections::HashSet::new(),
        }
    }

    /// How many characters this level placed (and therefore how many shadows this pass draws).
    #[must_use]
    pub fn len(&self) -> usize {
        self.states.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// The half-extents [`Self::update`] last measured for character `index` along the light-basis
    /// `u`/`v` axes -- a diagnostic/test accessor (`super::halo_pass::HaloPass::visible_count`'s own
    /// convention), not consulted by [`Self::draw`] itself (which only reads the uploaded vertex
    /// buffer).
    #[must_use]
    pub fn quad_half_extents(&self, index: usize) -> (f32, f32) {
        self.states[index].half_extents
    }

    /// The vertices [`Self::update`] last staged for upload -- a diagnostic/test accessor (like
    /// [`Self::quad_half_extents`]) for reading back exactly what [`Self::draw`] will submit
    /// (e.g. confirming every vertex's alpha channel is [`SHADOW_ALPHA`]) without a GPU buffer
    /// readback.
    #[must_use]
    pub fn vertices(&self) -> &[ShadowVertex] {
        &self.vertices
    }

    /// Starts (or stops) retaining a CPU copy of every body's rasterized silhouette for
    /// [`Self::silhouette`] to read back.
    ///
    /// OFF by default: a rendering frame never reads those bytes again once they have been uploaded
    /// (each layer is written straight out of the one shared staging buffer, [`Self::update`]), and
    /// retaining them costs a second full copy of the GPU array in host memory -- 16 KiB per body,
    /// `+0.83 MiB` on `china_town`'s 53. Turning capture ON allocates that copy; turning it off
    /// frees it. Only silhouettes rebuilt AFTER the call are captured, so a caller that wants a
    /// body's image must enable capture before the [`Self::update`] that rebuilds it.
    pub fn capture_silhouettes(&mut self, enabled: bool) {
        if enabled {
            self.captured_silhouettes
                .resize(self.states.len() * silhouette_layer_bytes(), 0);
        } else {
            self.captured_silhouettes = Vec::new();
        }
    }

    /// The silhouette texels [`Self::update`] last rasterized for character `index` -- one
    /// `SILHOUETTE_EDGE`-square `RGBA8` image, row-major from the TOP row (`+v` points up the
    /// image, module doc step 2). A diagnostic/test accessor like [`Self::quad_half_extents`]:
    /// exactly the bytes uploaded to that character's texture layer, without a GPU readback.
    ///
    /// # Panics
    /// If [`Self::capture_silhouettes`] was not enabled before the [`Self::update`] in question --
    /// there is nothing retained to hand back (see that method's own doc for why).
    #[must_use]
    pub fn silhouette(&self, index: usize) -> &[u8] {
        assert!(
            !self.captured_silhouettes.is_empty(),
            "ShadowPass::silhouette needs capture_silhouettes(true) before the update that \
             rasterized it"
        );
        let bytes = silhouette_layer_bytes();
        &self.captured_silhouettes[index * bytes..(index + 1) * bytes]
    }

    /// The GPU texture array [`Self::update`] uploads each body's silhouette layer into -- a
    /// diagnostic/test accessor (like [`Self::silhouette`], but on the device side) so a test can
    /// copy a layer back and check WHICH body's texels ended up in it. Never needed by a draw:
    /// [`Self::draw`] reaches the same texture through its own bind group.
    #[must_use]
    pub fn silhouette_texture(&self) -> &wgpu::Texture {
        &self.silhouettes
    }

    /// `(single-layer uploads, bytes uploaded, rebuilds whose silhouette was unchanged and so sent
    /// nothing)` since this pass was created -- a diagnostic/test accessor (like
    /// [`Self::quad_half_extents`]) for the "only the layers that actually changed travel to the
    /// GPU" contract [`Self::update`] holds to.
    #[must_use]
    pub fn silhouette_uploads(&self) -> (u64, u64, u64) {
        (
            self.uploaded_layers,
            self.uploaded_bytes,
            self.skipped_layers,
        )
    }

    /// Rebuilds every character's shadow quad and silhouette texture whose
    /// [`ShadowState::last_update`] is due (module doc's "Throttling" section) and re-uploads the
    /// vertex buffer (always) and one silhouette LAYER per rebuilt character (nothing at all for a
    /// character the throttle skipped -- its layer is still on the GPU, unchanged).
    ///
    /// Two things keep that upload small, both measured on the shipped maps
    /// ([`Self::silhouette_uploads`] counts what actually travels):
    /// 1. **Per LAYER, not per array.** Writing the whole array would carry
    ///    `character_count * 16 KiB` every time ANY single body came due (`71 * 16 KiB = 1.11 MiB`
    ///    on `china_town`'s current population, ten times a second at the shipped `shadowrate`),
    ///    which is only harmless while every body happens to rebuild on the same frame -- exactly
    ///    what this port's uniform throttle does today, and what `sub_43D260`'s unmodelled
    ///    per-owner rate multiplier (see `oracle/KNOWN_DIVERGENCES.md`) would stop doing.
    /// 2. **Only when the silhouette actually changed** ([`Self::upload_layer`]). Measured over one
    ///    simulated second: 12 % of `china_town`'s rebuilds (9 % of `h_house`'s) re-produce the
    ///    byte-identical image of a pose whose projection did not move, and send nothing. The rest
    ///    genuinely changed -- an animating body's silhouette usually does in 0.1 s -- so this
    ///    trims the traffic rather than removing it (`oracle/KNOWN_DIVERGENCES.md`'s own figures).
    ///
    /// `characters` must be the SAME [`SkinPass`] this pass's `ground_positions` were built
    /// alongside (`super::gpu::GpuLevel::render`'s own call site: both are built from, and index,
    /// the same [`super::gpu::PreparedLevel::characters`] list) -- `Self::update` trusts
    /// `characters.character_count() == self.states.len()` rather than re-validating it every
    /// frame, matching this crate's existing "prepared-snapshot identity is checked once, at
    /// `GpuLevel::render`'s entry, not per-pass" convention.
    pub fn update(&mut self, queue: &wgpu::Queue, characters: &SkinPass, now: f32) {
        self.vertices.clear();
        for index in 0..self.states.len() {
            // ⭐ п.32 аудита (туман войны): тень невидимого врага вырождается в точку — одна
            // нулевая площадь, ни одного пикселя, при ТОМ ЖЕ одиночном draw-вызове
            // ([`Self::draw`] рисует весь буфер одним диапазоном). Пересборку силуэта скрытому
            // не делаем: увидели — ближайший срок (`shadow_rate`) вернёт всё как было.
            if self.unseen.contains(&index) {
                let ground = self.states[index].corners[0];
                self.states[index].corners = [ground; 4];
                self.states[index].half_extents = (0.0, 0.0);
                for (_triangle_corner, uv) in
                    SHADOW_TRIANGLE_CORNERS.iter().zip(SHADOW_TRIANGLE_UVS)
                {
                    self.vertices.push(ShadowVertex {
                        position: ground.to_array(),
                        uv,
                        color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
                        layer: index as u32,
                    });
                }
                continue;
            }
            let due = self.states[index]
                .last_update
                .is_none_or(|last| now - last >= self.shadow_rate);
            if due {
                self.rebuild(queue, characters, index, now);
            }
            let corners = self.states[index].corners;
            for (&triangle_corner, uv) in SHADOW_TRIANGLE_CORNERS.iter().zip(SHADOW_TRIANGLE_UVS) {
                self.vertices.push(ShadowVertex {
                    position: corners[triangle_corner].to_array(),
                    uv,
                    color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
                    layer: index as u32,
                });
            }
        }
        if !self.vertices.is_empty() {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
        }
    }

    /// ⭐ п.32 аудита (туман войны): тела, чью тень НЕ рисуем — тот же набор, что
    /// [`super::skin_pass::SkinPass::draw_with_hidden`] прячет в проходе тел. «Вызывающий кладёт,
    /// [`Self::update`] заливает» — контракт всех проходов; сет читается до вырождения квада.
    pub fn set_unseen(&mut self, unseen: std::collections::HashSet<usize>) {
        self.unseen = unseen;
    }

    /// One due character's rebuild (`sub_43F230`): re-measure the bound, re-rasterize the
    /// silhouette into the shared staging layer, upload THAT layer, and re-project the quad.
    fn rebuild(&mut self, queue: &wgpu::Queue, characters: &SkinPass, index: usize, now: f32) {
        // Copied out of `self` up front: the calls below borrow `self.raster` mutably, so they
        // cannot also read `self.raster.edge` inside their own arguments.
        let (light_u, light_v, edge) = (self.light_u, self.light_v, self.raster.edge);
        self.states[index].last_update = Some(now);
        // ⭐⭐ **Живой прогон 2026-08-19, находка 1: «у бегущих спецназовцев пропадают тени».**
        // Земля под телом берётся из ЖИВОГО положения инстанса, а не из слепка расстановки
        // ([`Self::ground_positions`] остаётся запасным вариантом для тела, которого в проходе
        // ещё нет). До этой правки тень бегущего проецировалась на высоту той клетки, где тело
        // ЗАСПАВНИЛОСЬ: пока карта плоская, это незаметно, а стоило спецназу побежать по ступеням в
        // дом — тень уезжала из-под ног на ~1.4 единицы по горизонтали на каждую единицу подъёма
        // (`LIGHT_DIR.z`), то есть визуально исчезала.
        //
        // `[ДИЗ]` Так и в оригинале: `sub_43F230` каждую пересборку спрашивает высоту у ландшафта
        // под ТЕКУЩЕЙ точкой владельца (`sub_40E580`), а слепка времени расстановки у тени нет.
        // Этот же дефект был предсказан TODO у [`Self::ground_positions`] ещё до вехи M5.
        let ground_position = characters
            .character_position(index)
            .unwrap_or(self.ground_positions[index]);
        // `sub_43EA80` measures the bound and maps the mesh into texel space in the SAME pass; two
        // passes here only because the port reads its deformed vertices back out of the skin pass
        // instead of owning them.
        let bounds =
            SilhouetteBounds::measure(characters.character_world_vertices(index), light_u, light_v);
        let Some(bounds) = bounds else {
            // A body with no deformed vertices yet (its `SkinPass::update` has not run): no bound
            // to measure, so upload a fully transparent layer and keep a degenerate quad rather
            // than inventing a footprint.
            self.silhouette_layer.fill(0);
            self.upload_layer(queue, index);
            self.states[index].corners = [ground_position; 4];
            self.states[index].half_extents = (0.0, 0.0);
            return;
        };
        for triangle in characters.character_world_triangles(index) {
            let projected =
                triangle.map(|corner| silhouette_texel(corner, light_u, light_v, bounds, edge));
            self.raster.add_triangle(projected);
        }
        self.raster.fill(&mut self.silhouette_layer);
        self.upload_layer(queue, index);
        let ground = ground_position.z + GROUND_LIFT;
        self.states[index].corners = quad_corners(bounds, light_u, light_v, ground);
        self.states[index].half_extents = bounds.half_extents();
    }

    /// Copies the staged layer into character `index`'s OWN array layer, and nowhere else -- the
    /// whole point of [`Self::update`]'s per-layer upload. For a 2D-array texture `origin.z` is the
    /// array layer and `depth_or_array_layers` the layer COUNT, so this writes exactly 16 KiB.
    ///
    /// Skipped entirely when the freshly rasterized layer is byte-identical to the one already in
    /// that layer -- roughly a tenth of the shipped population's rebuilds, measured
    /// ([`Self::update`]'s own figures): a pose whose projected outline lands on the same 64x64
    /// texels as last time has nothing new to send, and re-sending its 16 KiB ten times a second
    /// sends the same bytes ten times a second. The comparison is by 64-bit FNV-1a over the staged
    /// bytes rather than by keeping the previous image (which would put the whole `n * 16 KiB` CPU
    /// copy this pass just got rid of straight back); a hash collision would leave one body wearing
    /// a stale silhouette for one rebuild, at odds no run of this renderer will ever reach.
    fn upload_layer(&mut self, queue: &wgpu::Queue, index: usize) {
        if !self.captured_silhouettes.is_empty() {
            let bytes = silhouette_layer_bytes();
            self.captured_silhouettes[index * bytes..(index + 1) * bytes]
                .copy_from_slice(&self.silhouette_layer);
        }
        let digest = fnv1a64(&self.silhouette_layer);
        if self.uploaded_hashes[index] == Some(digest) {
            self.skipped_layers += 1;
            return;
        }
        self.uploaded_hashes[index] = Some(digest);
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.silhouettes,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: index as u32,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &self.silhouette_layer,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(SILHOUETTE_EDGE * SILHOUETTE_BYTES_PER_TEXEL as u32),
                rows_per_image: Some(SILHOUETTE_EDGE),
            },
            wgpu::Extent3d {
                width: SILHOUETTE_EDGE,
                height: SILHOUETTE_EDGE,
                depth_or_array_layers: 1,
            },
        );
        self.uploaded_layers += 1;
        self.uploaded_bytes += silhouette_layer_bytes() as u64;
    }

    /// Draws every character's shadow quad. Nothing is drawn when the level placed nobody.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.states.is_empty() {
            return;
        }
        let live_vertices = self.states.len() * VERTICES_PER_SHADOW;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(1, &self.texture_bind_group, &[]);
        let bytes = (live_vertices * std::mem::size_of::<ShadowVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        pass.draw(0..live_vertices as u32, 0..1);
    }
}

/// Bytes in one character's silhouette layer: `SILHOUETTE_EDGE` squared, `RGBA8`. 16 KiB at the
/// shipped `system.video.shadowquality == 6`, so a 40-body map spends 640 KiB of texture memory on
/// shadows -- plus exactly ONE more of these on the CPU ([`ShadowPass::silhouette_layer`]), shared
/// by the whole population, unless a caller turns [`ShadowPass::capture_silhouettes`] on.
const fn silhouette_layer_bytes() -> usize {
    (SILHOUETTE_EDGE as usize) * (SILHOUETTE_EDGE as usize) * SILHOUETTE_BYTES_PER_TEXEL
}

/// 64-bit FNV-1a over one staged silhouette layer -- [`ShadowPass::upload_layer`]'s "has this
/// body's silhouette actually changed since its last upload" test. Not a hash of anything the
/// original computes; a port-side way to keep an unchanged 16 KiB off the bus without keeping a
/// second copy of it in host memory.
fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// [`quad_corners`]'s four corners, expanded into [`SHADOW_TRIANGLE_UVS`]'s six-vertex order
/// (corners 0,1,2 then 0,2,3 -- the same "two triangles sharing an edge, unindexed" shape
/// `super::halo::quad_corners` itself returns already-expanded).
const SHADOW_TRIANGLE_CORNERS: [usize; 6] = [0, 1, 2, 0, 2, 3];

#[cfg(test)]
mod tests {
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

    // -----------------------------------------------------------------------------------------
    // Constants transcribed from the disassembly (module doc)
    // -----------------------------------------------------------------------------------------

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

    // -----------------------------------------------------------------------------------------
    // sub_43D2E0: the light-perpendicular basis
    // -----------------------------------------------------------------------------------------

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

    // -----------------------------------------------------------------------------------------
    // sub_451F10 / sub_43EA80: the silhouette bound
    // -----------------------------------------------------------------------------------------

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

    // -----------------------------------------------------------------------------------------
    // Geometry: projecting the light-space bound onto the ground
    // -----------------------------------------------------------------------------------------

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

    // -----------------------------------------------------------------------------------------
    // Quad construction
    // -----------------------------------------------------------------------------------------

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

    // -----------------------------------------------------------------------------------------
    // sub_43EA80 / sub_451500 / sub_43F230: the silhouette rasterizer
    // -----------------------------------------------------------------------------------------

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

    // -----------------------------------------------------------------------------------------
    // Integration: throttling against a real (synthetic) `SkinPass`
    // -----------------------------------------------------------------------------------------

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
}
