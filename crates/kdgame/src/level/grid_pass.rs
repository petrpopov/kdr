//! The GPU side of the tactical hex overlay: four blended, textured layers drawn straight onto the
//! level's own geometry -- the route (`path_grid`), the current move's zone-of-reach edge
//! (`front_grid`), the level's crossing points (`joint_grid`), and a landing-zone layer this port
//! does not populate yet (`land_grid`, transport, out of scope for M5.3).
//!
//! # There is no `PathShowDrv` here on purpose
//!
//! Recon found that `PathShowDrv` (the class the task brief started from) draws NOTHING -- it is
//! an input/mode driver that pushes a `vector<pair<int,int>>` of grid coordinates into a global
//! singleton (`sub_5478C0` sets one layer's cell list, `sub_547BB0` toggles a layer on/off). The
//! actual rasterizer is a SEPARATE object (ctor `sub_585BB0`, 0x1FFC bytes) holding four 2028-byte
//! layers, each with its own shader name and a UV scale (always `1.0`, [`UV_SCALE`]). This module
//! is that object's GPU-side reconstruction, not `PathShowDrv`'s. **`sub_585BB0` is only the
//! CONSTRUCTOR** -- the per-frame draw entry point is `sub_585D60` ([`DRAW_ORDER`]); an earlier
//! draft of this module (and of `crate::logic::path`'s own doc, since fixed) conflated the two.
//!
//! # Geometry (`sub_585DE0`, `sub_586160`) -- disassembled, not Hex-Rays-only
//!
//! One hex becomes six vertices at
//!
//! ```text
//! c_k = centre + (R * -sin(theta_k), R * cos(theta_k), ZLIFT),  theta_k = k * pi/3,  k = 0..6
//! ```
//!
//! ([`HEX_CORNER_RADIUS`], called `R` in the derivation above and in `sub_585DE0`'s own
//! pseudocode, `= 1/sqrt(3)`, the literal at `.data 0x7079C8` -- read back BYTE FOR BYTE as
//! `3a cd 13 3f` = `0x3F13CD3A`, i.e. `0.577_350_26` to the ULP, not `0.577_350_3` (`0x3F13CD3B`,
//! one ULP higher -- an earlier draft of this module carried the rounded-up literal and
//! [`corner_zero_matches_the_disassembled_bits_exactly`] exists specifically to pin the correct
//! one). [`crate::logic::hex`] carries the SAME mathematical constant (`sub_40E9F0`'s own `R`,
//! `crate::logic::hex::R`, private to that module) as `0.577_350_26` too -- the two modules now
//! agree to the bit, which they did not before this correction. [`ZLIFT`] = `0.1`, the literal at
//! `0x682D40` (`0x3DCCCCCD`) -- a hand-tuned polygon offset standing in for a real depth bias, not
//! a scale of anything else in the file. This is a POINTY-TOP hex: at `theta=0` the corner sits at
//! `centre + (0, R, ZLIFT)` (straight `+Y`, matching odd-r's own "row step is `+Y`" convention in
//! `crate::logic::hex`), giving the polygon a `1.0`-wide `X` extent and a `2*R = 1.154701`-tall `Y`
//! extent -- exactly [`crate::logic::hex::HEX_STEP_Y`] doubled, which is the right shape for hexes
//! that tile without gaps along the grid's own row spacing.
//!
//! Twelve indices per hex (`D3DPT_TRIANGLELIST`, four triangles fanned from corner 1):
//! `(1,5,0) (1,4,5) (1,3,4) (1,2,3)` -- see [`FAN`]. Independently of the literal indices,
//! [`the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap`] checks this fan is
//! a genuine, non-overlapping partition of the hexagon by AREA (shoelace formula) rather than only
//! comparing index literals -- a mutation that swaps which corner a triangle names (not just
//! reorders the whole fan) changes the covered area and is caught there even if it happens to keep
//! twelve syntactically-plausible indices. **Winding is not pinned by recon** (the shipped
//! `.shader` stanzas for all four materials carry no `cull` directive at all), so this port draws
//! with face culling off rather than guessing a side; see [`super::gpu`]'s pipeline setup in this
//! module's [`GridLayer::create`].
//!
//! Vertices are **deduplicated between adjacent hexes** (`sub_5860B0`'s hash table) -- but recon
//! did not recover that hash key's own precision, and this port's own measurement found that
//! computing `theta_k` per-hex (rather than once into a shared six-entry table and adding a
//! centre) leaves genuinely-shared corners a few ULPs apart (e.g. hex `(0,0,0)`'s corner 5 and its
//! east neighbour `(1,0,0)`'s corner 1, which are the SAME physical point, land `0.5000000596` vs
//! `0.4999999404` -- measured directly, not estimated, a `1.192e-7` gap). **An exact-bits
//! `HashMap` key does not merge THIS pair** -- but it is not a no-op either: it still merges every
//! corner pair whose arithmetic happens to round identically (measured on `h_house`: 26334 raw
//! corners fold to 18930, a real 28% reduction, entirely from exact matches). The remaining ULP-
//! split pairs are what [`quantize`] exists for: rounding each component to [`QUANTIZE_UNITS_PER_WORLD_UNIT`]
//! world units before hashing. That threshold has to sit strictly between two independently
//! corpus-measured numbers, not just "small": the ULP noise above (`1.192e-7`) on one side, and the
//! smallest real slope gap this port could find across all 31 shipped grids' 837,640 neighbour
//! pairs on the other -- `2.399832e-5`, between `suburbia.grid`'s hexes `(60,41)` and `(60,42)`
//! (an exhaustive corpus scan, not an estimate). At [`QUANTIZE_UNITS_PER_WORLD_UNIT`] = `1e6`
//! (i.e. a `1e-6` world-unit bucket), the margin is ~8x above the ULP noise and ~24x below the
//! real minimum gap -- tight enough that [`a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup`]
//! exists as a REGRESSION TEST at that exact measured gap, not a generously-sized synthetic one:
//! an earlier revision of this module used `1e-5` (only ~2.4x margin below the real minimum), and
//! a mutation that further loosened the scale by 100x (`1e-3`) passed every test that existed at
//! the time -- collapsing `h_house` from 14967 to 11150 vertices (a 25% loss) by welding shut
//! genuine steps, INCLUDING the exact `suburbia` gap this doc cites. Two hexes at different
//! heights still diverge at their shared edge on a real slope, provided the gap clears this
//! threshold: every one of a hex's six corners gets the SAME z as that one hex's own centre (the
//! corner formula above), so "only merges on genuine floor, diverges on a step" holds as long as
//! the step is bigger than a few world micro-units, which every real one measured in the corpus is.
//!
//! UV (`sub_586160`, both constants disassembled, not inferred): `uv = (x * s, y * s * 1.1547005 *
//! 0.5)`, where `x, y` are the VERTEX's OWN world position (a planar projection, not the hex
//! centre broadcast to all six corners -- otherwise the fill/contour pattern in
//! `path_grid.tga`/etc. would not line up with the hex it is drawn on) and `s` is the layer's own
//! UV scale ([`GridLayerSetup::uv_scale`], `1.0` on every shipped layer, see [`UV_SCALE`]). At
//! `s=1` this is `uv.y = y / sqrt(3)`, which is why the texture tiles across the WHOLE level rather
//! than once per hex -- a `readyeffects/special/*.tga` tile spans one column and two rows of the
//! grid (independently confirmed by measuring the shipped TGA content itself: the tile repeats
//! every `1.0` world unit in `u` and every `sqrt(3)` in `v`, with the hex contour landing exactly
//! on the tile boundary). The sampler must therefore address with `Repeat`, not the `ClampToEdge`
//! every sprite pass in this renderer otherwise uses (halos/particles are single quads, not a
//! tiled decal). The four `.tga` files themselves are ordinary Targa, NOT headerless: 262,188
//! bytes = an 18-byte type-2 (uncompressed true-colour) header + `256*256*4` pixel bytes + a
//! 26-byte footer, 32 bpp, image descriptor `0x08` (bottom-left origin, matching this renderer's
//! own bottom-up texture convention) -- corrected here after an earlier draft of the task brief
//! called them "headerless".
//!
//! # Draw order (`sub_585D60`) and what this module does NOT draw
//!
//! Per frame the original draws `joint -> path -> land -> front`, front only when BOTH its own
//! on/off flag is set AND `sub_5C3800() == 0` -- i.e. **in combat** (`sub_5C3800` is
//! `cmp byte [ecx+0x10], al; sete al`, "NOT in combat"; the fourth draw in `sub_585D60`'s
//! disassembly sits behind `v3 = sub_5C3800(); if (v3 == 0 && *(this+2028) != 0)`, [ПСК
//! 0x585D60]; the earlier note here called the flag "still unread" and drew `front`
//! unconditionally -- п.4 аудита 28.09). [`DRAW_ORDER`] fixes the order; the combat gate is
//! NOT this module's to apply -- it is a content question (WHICH hexes the caller hands the
//! layer), and `crate::level::scene::GameScene::grid_overlay_layers` withholds
//! [`GridOverlayLayers::front`] out of combat, the same way the original's own layer flag
//! (`sub_547BB0`) hides a layer without touching the rasterizer. **There is no "hex is
//! unreachable" marker anywhere in the data or the disassembly**: an
//! unreachable hex simply never makes it into a layer's cell list, so this module has nothing to
//! draw for one -- do not invent a red highlight.
//!
//! Colour is texture-only: none of the four materials carries `rgbGen`/`alphaGen vertex`
//! (`Shaders.sys/effects.shader:1607-1640`), and the original's own vertex write leaves the
//! diffuse slot (`+24` of its 44-byte vertex) untouched stack garbage -- so [`HexVertex`] carries
//! no colour attribute at all, unlike [`super::particle_pass::ParticleVertex`], where the colour
//! genuinely is read back by the shipped materials.
//!
//! [`corner_zero_matches_the_disassembled_bits_exactly`]: tests::corner_zero_matches_the_disassembled_bits_exactly
//! [`the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap`]: tests::the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap
//! [`a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup`]: tests::a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use super::assets::DecodedTexture;

/// `sub_585DE0`'s own literal (`.data @ 0x7079C8`, bytes `3a cd 13 3f`) -- `1/sqrt(3)`, the hex's
/// corner radius, called `R` throughout this module's derivations. Named `HEX_CORNER_RADIUS`
/// rather than the bare `R` `crate::logic::hex`'s own (private) constant uses, so
/// `kdgame::level::grid_pass::R` never has to be told apart from `logic::hex::R` at a call site --
/// see the module doc for why the two must (and, since this correction, do) agree to the bit.
pub const HEX_CORNER_RADIUS: f32 = 0.577_350_26;

/// `sub_585DE0`'s own literal (`.data @ 0x682D40`, bytes `cd cc cc 3d`) -- the hand-tuned lift
/// above the floor that stands in for a real depth bias.
pub const ZLIFT: f32 = 0.1;

/// `sub_586160`'s own literal (bytes `3a cd 93 3f`) -- `2/sqrt(3)`, halved below into the actual
/// `uv.y` multiplier.
const UV_Y_CONST: f32 = 1.154_700_5;

/// The UV scale every shipped layer uses (`sub_585BB0`'s per-layer struct always initializes it to
/// `1.0`; nothing in `Shaders.sys/effects.shader`'s four grid stanzas overrides it with a `tcmod
/// scale`). Threaded through as [`GridLayerSetup::uv_scale`] rather than hardcoded inside
/// [`GridLayer::update`], since the original's own per-layer struct genuinely carries this as a
/// field, not a shared constant -- a future modded/alternate layer set could plausibly want a
/// different one.
pub const UV_SCALE: f32 = 1.0;

/// [`quantize`]'s bucket size, in "buckets per world unit" -- see the module doc for the corpus
/// measurement this threshold is pinned between (ULP noise at `1.192e-7`, the smallest real slope
/// gap in the shipped corpus at `2.399832e-5`).
const QUANTIZE_UNITS_PER_WORLD_UNIT: f64 = 1_000_000.0;

/// The fan `sub_585DE0` writes, as LOCAL corner indices into [`hex_corners`]'s own output --
/// `(1,5,0) (1,4,5) (1,3,4) (1,2,3)`, four triangles sharing corner `1`.
const FAN: [[usize; 3]; 4] = [[1, 5, 0], [1, 4, 5], [1, 3, 4], [1, 2, 3]];

/// One vertex of the hex overlay. Position is already in world space; `normal` is the constant
/// `(0, 0, 1)` the original writes (there is no lighting on this geometry, but the slot exists in
/// the shipped 44-byte vertex and this port keeps it for fidelity's sake, same as
/// [`super::particle_pass::ParticleVertex`] keeps fields a shader could in principle ignore).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HexVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// The six corners of the hex centred at `centre`, in `sub_585DE0`'s own order (`c_k`, `k=0..6`,
/// `theta_k = k * pi/3`) -- see the module doc for the full derivation.
#[must_use]
pub fn hex_corners(centre: [f32; 3]) -> [[f32; 3]; 6] {
    let mut corners = [[0.0f32; 3]; 6];
    for (k, corner) in corners.iter_mut().enumerate() {
        let theta = (k as f32) * std::f32::consts::FRAC_PI_3;
        let (sin_t, cos_t) = theta.sin_cos();
        *corner = [
            centre[0] - HEX_CORNER_RADIUS * sin_t,
            centre[1] + HEX_CORNER_RADIUS * cos_t,
            centre[2] + ZLIFT,
        ];
    }
    corners
}

/// `sub_586160`'s UV for one already-lifted corner: a planar projection of the corner's OWN world
/// `(x, y)`, not the hex centre's -- see the module doc for why that matters.
#[must_use]
pub fn hex_uv(corner: [f32; 3], uv_scale: f32) -> [f32; 2] {
    [
        corner[0] * uv_scale,
        corner[1] * uv_scale * UV_Y_CONST * 0.5,
    ]
}

/// Quantizes one position component to [`QUANTIZE_UNITS_PER_WORLD_UNIT`] for
/// [`build_hex_layer`]'s dedup key -- see the module doc for why this is rounded rather than an
/// exact `f32` bit-match.
#[must_use]
fn quantize(value: f32) -> i64 {
    (f64::from(value) * QUANTIZE_UNITS_PER_WORLD_UNIT).round() as i64
}

/// Builds one layer's deduplicated vertex/index buffers from a list of hex centres INTO
/// caller-supplied scratch storage, clearing it first -- the allocation-reusing half of
/// [`build_hex_layer`], which [`GridLayer::update`] calls every frame with its OWN persistent
/// `Vec`/`HashMap` fields so a level whose overlay content is unchanged frame-to-frame (the common
/// case: `crate::level::scene::GameScene` only pushes a new [`GridOverlayLayers`] when something
/// about it actually changed) allocates nothing here, matching the reuse pattern
/// [`super::shadow_pass::ShadowPass`] already uses for its own per-frame scratch buffers.
///
/// Indices are `u32`: the largest shipped grid (`cybercenter.grid`, `83*98 = 8134` hexes) would
/// still fit comfortably inside `u16` even undeduplicated (`8134*6 = 48804 < 65536`), but `u32`
/// removes the whole question rather than resting correctness on a corpus maximum that could
/// change with modded data, at a cost (two more bytes per index) this decal-scale geometry does
/// not need to economize on.
fn build_hex_layer_into(
    centres: &[[f32; 3]],
    uv_scale: f32,
    vertices: &mut Vec<HexVertex>,
    indices: &mut Vec<u32>,
    seen: &mut HashMap<[i64; 3], u32>,
) {
    vertices.clear();
    indices.clear();
    seen.clear();
    for &centre in centres {
        let corners = hex_corners(centre);
        let mut local = [0u32; 6];
        for (k, corner) in corners.iter().enumerate() {
            let key = [
                quantize(corner[0]),
                quantize(corner[1]),
                quantize(corner[2]),
            ];
            let index = *seen.entry(key).or_insert_with(|| {
                let vertex = HexVertex {
                    position: *corner,
                    normal: [0.0, 0.0, 1.0],
                    uv: hex_uv(*corner, uv_scale),
                };
                let next = vertices.len() as u32;
                vertices.push(vertex);
                next
            });
            local[k] = index;
        }
        for triangle in FAN {
            for corner in triangle {
                indices.push(local[corner]);
            }
        }
    }
}

/// Builds one layer's deduplicated vertex/index buffers from a list of hex centres, exactly as
/// `sub_585DE0`/`sub_5860B0` build one of the original's four 2028-byte layers. Pure CPU geometry
/// -- no wgpu handle anywhere in the signature -- so this is the seam the module's own tests probe
/// without a GPU device. Allocates fresh storage every call; [`GridLayer::update`] calls
/// [`build_hex_layer_into`] instead, against its own reused buffers.
///
/// Two centres whose corners fall within [`quantize`]'s tolerance of each other share that corner
/// (the module doc's own measurement of why an exact-bits match does not catch every real
/// duplicate); centres from a real, distinct pair of grid coordinates are always at least this
/// port's `1.0`-unit hex pitch apart, so in practice this dedup only ever fires between
/// geometrically ADJACENT hexes sharing an edge or corner, never between unrelated ones.
#[must_use]
pub fn build_hex_layer(centres: &[[f32; 3]], uv_scale: f32) -> (Vec<HexVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(centres.len() * 2);
    let mut indices = Vec::with_capacity(centres.len() * 12);
    let mut seen = HashMap::with_capacity(centres.len() * 2);
    build_hex_layer_into(centres, uv_scale, &mut vertices, &mut indices, &mut seen);
    (vertices, indices)
}

/// The four layers' hex CENTRES for one frame -- world-space, already resolved from grid indices
/// by the caller (`crate::level::scene::GameScene::grid_overlay_layers`), so this module never has
/// to know what a `Grid`/hex index is. Field order matches the original's own slot numbers
/// (`game.mark_path`=0, `game.mark_wave_front`=1, `game.mark_exit_zone`=2, `game.mark_lands`=3);
/// see [`DRAW_ORDER`] for the separate DRAW order, and [`Self::slots`] for the single place that
/// order is written down as code rather than repeated by hand at each call site.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridOverlayLayers {
    /// Slot 0, `path_grid`: the current route.
    pub path: Vec<[f32; 3]>,
    /// Slot 1, `front_grid`: this move's zone-of-reach edge (`PassField::border`, not the whole
    /// zone) -- see `crate::logic::path::PassField::border`'s own doc for the disassembled
    /// `sub_5C1E80` -> `sub_55C270` -> `sub_55D3B0` -> `sub_55A080` call chain confirming that
    /// `border`'s output, not `reachable`'s, is what the original's overlay manager receives for
    /// this slot.
    pub front: Vec<[f32; 3]>,
    /// Slot 2, `joint_grid`: the level's crossing points.
    pub joint: Vec<[f32; 3]>,
    /// Slot 3, `land_grid`: always empty in this port -- transport/landing zones are out of scope
    /// for M5.3 (see the module doc).
    pub land: Vec<[f32; 3]>,
}

impl GridOverlayLayers {
    /// The four HEX layers in [`DRAW_ORDER`]'s own SLOT order (index `i` is slot `i`), not draw
    /// order -- the one place `SLOT_*` <-> field correspondence is written down as code. Both
    /// [`GridPass::update`] (this module) and [`super::gpu::GridMaterials::slots`] (the matching
    /// material list) go through their own version of this rather than hand-writing `[self.path,
    /// self.front, self.joint, self.land]` at each call site, which is exactly the kind of
    /// "two places agree by convention, not by construction" gap
    /// [`tests::grid_overlay_layers_slots_indices_match_the_named_slot_constants`] exists to close.
    ///
    /// ⭐ KDR-147/TD-H03: пятый слот ([`SLOT_CONTOUR`], `purewhite`) в это соответствие НЕ
    /// входит — его содержимое ([`ContourStroke`]) живёт отдельным входом
    /// ([`GridPass::update_contours`]) с собственной проверкой равенства, потому что меняется
    /// независимо от четырёх слоёв гексов.
    fn slots(&self) -> [&Vec<[f32; 3]>; 5] {
        // Пятый слот — заглушка под CONTOUR_LAYER (см. `update`: он из цикла исключён,
        // гек-центров не потребляет — геометрия конусов идёт своим входом).
        let mut slots = [&self.path, &self.path, &self.path, &self.path, &self.path];
        slots[SLOT_PATH] = &self.path;
        slots[SLOT_FRONT] = &self.front;
        slots[SLOT_JOINT] = &self.joint;
        slots[SLOT_LAND] = &self.land;
        slots
    }
}

/// One resolved layer material, reduced to what [`GridPass`] needs -- the sprite pass equivalent
/// of [`super::gpu::HaloMaterial`].
pub struct GridLayerSetup<'a> {
    /// Only used to label GPU objects.
    pub name: &'a str,
    pub texture: &'a DecodedTexture,
    /// From the material's own `blendfunc` (`blendfunc blend` on all four shipped materials),
    /// resolved through the same `blend_state` every other pass in this renderer uses.
    pub blend: Option<wgpu::BlendState>,
    /// The layer's own UV scale -- [`UV_SCALE`] (`1.0`) for every shipped layer, but a genuine
    /// per-layer field in the original's own struct (module doc), so this port threads it the same
    /// way rather than hardcoding [`UV_SCALE`] inside [`GridLayer::update`].
    pub uv_scale: f32,
}

/// The GPU-side settings [`GridPass`] is built with -- one optional setup per slot, `None` when
/// that layer's material did not resolve (missing shader definition, missing/undecodable texture);
/// see [`super::gpu::PreparedLevel::grid_materials`] for how a level's four materials get here.
pub struct GridPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// Indexed by slot, matching [`GridOverlayLayers::slots`]'s own order for the first four:
    /// `[path, front, joint, land]`, then [`SLOT_CONTOUR`] (`purewhite`).
    pub layers: [Option<GridLayerSetup<'a>>; 5],
}

/// Slot indices, named for readability at call sites instead of bare `0..4`.
pub const SLOT_PATH: usize = 0;
pub const SLOT_FRONT: usize = 1;
pub const SLOT_JOINT: usize = 2;
pub const SLOT_LAND: usize = 3;
/// Пятый слой пасса — контуры видимости ([`ContourStroke`]): гек-центров не ест.
const CONTOUR_LAYER: usize = 4;
/// ⭐ KDR-147/TD-H03: пятый слот, `purewhite` — белые КОНТУРЫ зон видимости
/// (`sub_443FA0`). Отдельный материал того же `Shaders.sys` (текстура
/// `textures.sys/white.tga`, без `blendfunc` — непрозрачный), отдельный вход содержимого
/// ([`ContourStroke`], не гексы), но один пасс с четырьмя слоями меток: в оригинале и
/// метки, и конус рисуются «поверх мира» в одном тактическом поверхностном слое.
pub const SLOT_CONTOUR: usize = 4;

/// `sub_585D60`'s own per-frame draw order: `joint -> path -> land -> front`. The combat half
/// of the original's front gate (`sub_5C3800() == 0`, i.e. IN combat) is applied by the CALLER
/// -- `GameScene::grid_overlay_layers` hands an empty [`GridOverlayLayers::front`] out of
/// combat (п.4 аудита 28.09, see the module doc) -- so this module stays a pure rasterizer and
/// a caller that wants the layer hidden simply hands it an empty list. The contour slot is
/// drawn LAST: it belongs to a different producer than the four hex
/// layers (visibility cones, not the marker driver), and no shipped frame pins its order relative
/// to them.
pub const DRAW_ORDER: [usize; 5] = [SLOT_JOINT, SLOT_PATH, SLOT_LAND, SLOT_FRONT, SLOT_CONTOUR];

/// ⭐ KDR-147/TD-H03: ширина квадов контура, мировых единиц. ВЫБОР ПОРТА — примитив
/// отрисовки `sub_496860` по корпусу не восстанавливается, а D3D-линиям ширину в
/// мировых единицах задать нельзя; 0.1 — та же доля гекса (1.0), что и [`ZLIFT`].
pub const CONTOUR_WIDTH: f32 = 0.1;

/// Один замкнутый штрих контура (`sub_443FA0`'s 36-vertex loop): полилиния, которую
/// [`build_contour_layer`] обводит тонкими квадами. Полилиния НЕЯВНО замкнута —
/// отрезок из последней вершины в первую строится всегда (нулевые отрезки — вершины
/// 17/18 и 35/0 оригинала — пропускаются).
#[derive(Clone, Debug, PartialEq)]
pub struct ContourStroke {
    pub points: Vec<[f32; 3]>,
}

/// Обводит штрихи тонкими квадами: каждый отрезок полилинии (включая замыкающий) —
/// два треугольника, перпендикуляр в плоскости XY, высота вершин берётся из самих точек
/// (строитель контуров уже поднял их на [`ZLIFT`]). Pure CPU — тестовый шов модуля.
///
/// UV — тот же планарный проекция-проекция [`hex_uv`], что у гексов: `purewhite`
/// заливает всю текстуру одним цветом, так что UV здесь просто держит формат вершины
/// осмысленным.
#[must_use]
pub fn build_contour_layer(strokes: &[ContourStroke]) -> (Vec<HexVertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    build_contour_layer_into(strokes, &mut vertices, &mut indices);
    (vertices, indices)
}

/// [`build_contour_layer`] в переиспользуемые буферы — так же, как [`build_hex_layer_into`]
/// переиспользуется [`GridLayer::update`].
fn build_contour_layer_into(
    strokes: &[ContourStroke],
    vertices: &mut Vec<HexVertex>,
    indices: &mut Vec<u32>,
) {
    vertices.clear();
    indices.clear();
    let half_width = CONTOUR_WIDTH * 0.5;
    for stroke in strokes {
        for pair in 0..stroke.points.len() {
            let start = &stroke.points[pair];
            let end = &stroke.points[(pair + 1) % stroke.points.len()];
            let dx = end[0] - start[0];
            let dy = end[1] - start[1];
            let length = (dx * dx + dy * dy).sqrt();
            // Нулевые отрезки (дубли вершин 17/18 и 35/0 в цикле 443FA0) квада не дают.
            if length <= f32::EPSILON {
                continue;
            }
            let (normal_x, normal_y) = (-dy / length * half_width, dx / length * half_width);
            let base = vertices.len() as u32;
            for (offset_x, offset_y) in [(normal_x, normal_y), (-normal_x, -normal_y)] {
                for point in [start, end] {
                    let vertex = HexVertex {
                        position: [point[0] + offset_x, point[1] + offset_y, point[2]],
                        normal: [0.0, 0.0, 1.0],
                        uv: hex_uv(
                            [point[0] + offset_x, point[1] + offset_y, point[2]],
                            UV_SCALE,
                        ),
                    };
                    vertices.push(vertex);
                }
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
    }
}

/// One layer's whole GPU state: its own pipeline (blend state can differ per material, even though
/// every shipped one happens to be `blendfunc blend`), texture/sampler bind group, and a
/// vertex/index buffer pair that GROWS on [`Self::update`] rather than being fixed at creation --
/// unlike [`super::particle_pass::ParticlePass`] (whose particle counts are known and fixed the
/// moment a level loads), a layer's hex COUNT depends on live gameplay state (a move budget, a
/// squad member's position) this module cannot see at `GridPass::create` time.
///
/// `vertex`/`index` start as `None`: no buffer is allocated at all until the first
/// [`Self::update`] actually has something to upload, rather than the earlier design's
/// always-allocate-a-minimum-sized-buffer (a `1`-vertex / `1`-index buffer that existed purely to
/// have SOME `wgpu::Buffer` to hold, not because anything was ever drawn from it).
struct GridLayer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uv_scale: f32,
    vertex: Option<wgpu::Buffer>,
    vertex_capacity: usize,
    live_vertices: u32,
    index: Option<wgpu::Buffer>,
    index_capacity: usize,
    live_indices: u32,
    /// Reused across every [`Self::update`] call ([`build_hex_layer_into`]'s own doc) so an
    /// unchanged overlay allocates nothing.
    scratch_vertices: Vec<HexVertex>,
    scratch_indices: Vec<u32>,
    scratch_seen: HashMap<[i64; 3], u32>,
}

impl GridLayer {
    #[allow(clippy::too_many_arguments)]
    fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        texture_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        setup: &GridLayerSetup<'_>,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let texture = setup.texture;
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("grid layer {}", setup.name)),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &gpu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texture.rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(texture.width * 4),
                rows_per_image: Some(texture.height),
            },
            wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
        );
        let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("grid layer bindings {}", setup.name)),
            layout: texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&format!("grid layer pipeline {}", setup.name)),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HexVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x2,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: setup.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // Recon could not pin a winding for this geometry (module doc): none of the four
                // `.shader` stanzas carries a `cull` directive, so this port draws both sides
                // rather than guess and risk backface-culling half of every hex.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                // Tested but never written, like every other blended decal in this renderer
                // (halos/particles/shadows): the `ZLIFT` offset is the original's OWN substitute
                // for a depth bias, not something this port adds on top.
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            bind_group,
            uv_scale: setup.uv_scale,
            vertex: None,
            vertex_capacity: 0,
            live_vertices: 0,
            index: None,
            index_capacity: 0,
            live_indices: 0,
            scratch_vertices: Vec::new(),
            scratch_indices: Vec::new(),
            scratch_seen: HashMap::new(),
        }
    }

    /// Rebuilds this layer's geometry from `centres` and uploads it, growing (allocating, the
    /// first time) the vertex/index buffers first when the new content no longer fits.
    fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, centres: &[[f32; 3]]) {
        build_hex_layer_into(
            centres,
            self.uv_scale,
            &mut self.scratch_vertices,
            &mut self.scratch_indices,
            &mut self.scratch_seen,
        );
        self.upload_scratch(device, queue);
    }

    /// ⭐ KDR-147/TD-H03: то же для слота контуров — [`build_contour_layer_into`] вместо
    /// [`build_hex_layer_into`], буферы растут по той же схеме.
    fn update_strokes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        strokes: &[ContourStroke],
    ) {
        build_contour_layer_into(
            strokes,
            &mut self.scratch_vertices,
            &mut self.scratch_indices,
        );
        self.upload_scratch(device, queue);
    }

    /// Заливает уже собранные scratch-буферы в GPU-буферы, сперва вырастив их, когда новое
    /// содержимое не влезает. Общий хвост обоих входов (`update`/`update_strokes`).
    fn upload_scratch(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.scratch_vertices.len() > self.vertex_capacity {
            self.vertex_capacity = self.scratch_vertices.len();
            self.vertex = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grid layer vertices"),
                size: (self.vertex_capacity * std::mem::size_of::<HexVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if self.scratch_indices.len() > self.index_capacity {
            self.index_capacity = self.scratch_indices.len();
            self.index = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grid layer indices"),
                size: (self.index_capacity * std::mem::size_of::<u32>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        self.live_vertices = self.scratch_vertices.len() as u32;
        self.live_indices = self.scratch_indices.len() as u32;
        if let Some(vertex) = self
            .vertex
            .as_ref()
            .filter(|_| !self.scratch_vertices.is_empty())
        {
            queue.write_buffer(vertex, 0, bytemuck::cast_slice(&self.scratch_vertices));
        }
        if let Some(index) = self
            .index
            .as_ref()
            .filter(|_| !self.scratch_indices.is_empty())
        {
            queue.write_buffer(index, 0, bytemuck::cast_slice(&self.scratch_indices));
        }
    }

    fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.live_indices == 0 {
            return;
        }
        // Both buffers are guaranteed `Some` here: `live_indices > 0` only after `update` has run
        // with a non-empty `scratch_indices`, which is exactly the branch that allocates them.
        let (Some(vertex), Some(index)) = (self.vertex.as_ref(), self.index.as_ref()) else {
            debug_assert!(false, "live_indices > 0 with no allocated buffer");
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(1, &self.bind_group, &[]);
        let vertex_bytes =
            (self.live_vertices as usize * std::mem::size_of::<HexVertex>()) as wgpu::BufferAddress;
        let index_bytes =
            (self.live_indices as usize * std::mem::size_of::<u32>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, vertex.slice(..vertex_bytes));
        pass.set_index_buffer(index.slice(..index_bytes), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.live_indices, 0, 0..1);
    }

    /// Hexes currently drawn (`live_indices / 12` -- `FAN.len()` triangles of 3 indices each per
    /// hex), for [`GridPass::stats`].
    fn hex_count(&self) -> usize {
        self.live_indices as usize / (FAN.len() * 3)
    }
}

/// The whole tactical hex overlay for one level: up to four hex [`GridLayer`]s plus the
/// `purewhite` contour layer (KDR-147/TD-H03), one per slot whose material resolved.
pub struct GridPass {
    layers: [Option<GridLayer>; 5],
    /// The last [`GridOverlayLayers`] actually uploaded, so a caller pushing the SAME content two
    /// frames running (the common case once `crate::level::scene::GameScene` caches its own
    /// overlay, module doc) costs one `PartialEq` comparison instead of four
    /// hash-table-and-vertex-buffer rebuilds.
    last: Option<GridOverlayLayers>,
    /// The same content-equality skip for the contour slot — его содержимое меняется
    /// независимо от четырёх слоёв гексов (конусы живут/ходят/поворачивают сами по себе).
    last_contour: Option<Vec<ContourStroke>>,
}

impl GridPass {
    pub fn create(device: &wgpu::Device, queue: &wgpu::Queue, setup: GridPassSetup<'_>) -> Self {
        let GridPassSetup {
            camera_layout,
            color_format,
            depth_format,
            layers,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("grid overlay shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("grid.wgsl").into()),
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grid overlay texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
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
        // `Repeat`, not `ClampToEdge`: the UV is a world-space planar projection that tiles the
        // decal across the whole level (module doc) -- every other sprite pass in this renderer
        // clamps because it draws a single, self-contained quad instead.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grid overlay sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grid overlay pipeline layout"),
            bind_group_layouts: &[camera_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let built = layers.map(|slot| {
            slot.as_ref().map(|setup| {
                GridLayer::create(
                    device,
                    queue,
                    &shader,
                    &pipeline_layout,
                    &texture_layout,
                    &sampler,
                    setup,
                    color_format,
                    depth_format,
                )
            })
        });
        Self {
            layers: built,
            last: None,
            last_contour: None,
        }
    }

    /// Rebuilds and uploads whichever layers have a live material, from this frame's
    /// [`GridOverlayLayers`]. A slot whose material never resolved is a permanent no-op: there is
    /// nothing to draw it with. A no-op ENTIRELY when `layers` is `PartialEq` to whatever the
    /// previous call uploaded -- see [`Self::last`]'s own doc.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layers: &GridOverlayLayers,
    ) {
        if self.last.as_ref() == Some(layers) {
            return;
        }
        let centres = layers.slots();
        for (slot, layer) in self.layers.iter_mut().enumerate() {
            if slot == CONTOUR_LAYER {
                // Пятый слой (конусы видимости) НЕ питается гек-центрами: его геометрия
                // приходит собственным входом `update_contours`. Кормить его центрами
                // пути нельзя — рисует белую заливку поверх карты (живой прогон 21.09).
                continue;
            }
            if let Some(layer) = layer.as_mut() {
                layer.update(device, queue, centres[slot]);
            }
        }
        self.last = Some(layers.clone());
    }

    /// Draws whatever the last [`Self::update`] produced, in `sub_585D60`'s own [`DRAW_ORDER`].
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        for &slot in &DRAW_ORDER {
            if let Some(layer) = self.layers[slot].as_ref() {
                layer.draw(pass, camera_bind_group);
            }
        }
    }

    /// ⭐ KDR-147/TD-H03: заливает слот контуров (`purewhite`) из штрихов этого кадра.
    /// Контракт тот же, что у [`Self::update`]: слот без материала — постоянный no-op,
    /// одинаковое содержимое — no-op целиком.
    pub fn update_contours(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        strokes: &[ContourStroke],
    ) {
        if self.last_contour.as_deref() == Some(strokes) {
            return;
        }
        if let Some(layer) = self.layers[SLOT_CONTOUR].as_mut() {
            layer.update_strokes(device, queue, strokes);
        }
        self.last_contour = Some(strokes.to_vec());
    }

    /// Hexes currently drawn per slot (`[path, front, joint, land]` -- [`GridOverlayLayers::slots`]'s
    /// own order), `0` for a slot whose material never resolved. Diagnostic and test seam, the
    /// same role [`super::shadow_pass::ShadowPass::len`]/[`super::particle_pass::ParticlePass::len`]
    /// play for their own passes.
    #[must_use]
    pub fn stats(&self) -> [usize; 4] {
        let mut stats = [0usize; 4];
        for (slot, layer) in self.layers.iter().enumerate().take(4) {
            stats[slot] = layer.as_ref().map_or(0, GridLayer::hex_count);
        }
        stats
    }

    /// ⭐ KDR-147/TD-H03: сколько ОТРЕЗКОВ контура сейчас в слоте `purewhite` — по 2
    /// треугольника на отрезок (`build_contour_layer`), `0` когда материал не разрешился
    /// или конусы выключены. Диагностический шов, как [`Self::stats`].
    #[must_use]
    pub fn contour_segments(&self) -> usize {
        self.layers[SLOT_CONTOUR]
            .as_ref()
            .map_or(0, |layer| layer.live_indices as usize / 6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------------------------
    // hex_corners
    // -----------------------------------------------------------------------------------------

    #[test]
    fn six_corners_sit_at_the_disassembled_formula() {
        let centre = [10.0, 20.0, 3.0];
        let corners = hex_corners(centre);
        assert_eq!(corners.len(), 6);
        for (k, corner) in corners.iter().enumerate() {
            let theta = (k as f32) * std::f32::consts::FRAC_PI_3;
            let expected = [
                centre[0] - HEX_CORNER_RADIUS * theta.sin(),
                centre[1] + HEX_CORNER_RADIUS * theta.cos(),
                centre[2] + ZLIFT,
            ];
            assert_eq!(*corner, expected, "corner {k}");
        }
        // theta=0 is straight +Y (pointy-top): corner 0 is the "north" tip.
        assert!((corners[0][0] - centre[0]).abs() < 1e-6);
        assert!(corners[0][1] > centre[1]);
        // theta=pi (corner 3) is straight -Y: the "south" tip.
        assert!((corners[3][0] - centre[0]).abs() < 1e-6);
        assert!(corners[3][1] < centre[1]);
    }

    /// Pins the disassembled `HEX_CORNER_RADIUS`/`ZLIFT` bytes EXACTLY (`0x3F13CD3A`,
    /// `0x3DCCCCCD` -- read straight off the PE image at `0x7079C8`/`0x682D40`), by bit pattern
    /// rather than an approximate comparison: an earlier revision of this module carried
    /// `0.577_350_3` (`0x3F13CD3B`, one ULP high) and an `abs() < 1e-6` tolerance test did not
    /// catch it -- a `6e-8` error is invisible at `1e-6`. This test would have failed on that
    /// revision.
    #[test]
    fn corner_zero_matches_the_disassembled_bits_exactly() {
        let corner0 = hex_corners([0.0, 0.0, 0.0])[0];
        assert_eq!(corner0[0], 0.0);
        assert_eq!(
            corner0[1].to_bits(),
            0x3F13_CD3A,
            "R = 1/sqrt(3) must match sub_585DE0's own .data literal to the bit, got {:#010x}",
            corner0[1].to_bits()
        );
        assert_eq!(
            corner0[2].to_bits(),
            0x3DCC_CCCD,
            "ZLIFT must match the .data literal to the bit, got {:#010x}",
            corner0[2].to_bits()
        );
    }

    #[test]
    fn every_corner_is_lifted_by_zlift_above_its_own_centre() {
        let centre = [0.0, 0.0, 5.0];
        for corner in hex_corners(centre) {
            // Literal `0.1`, not `ZLIFT` -- see `corner_zero_matches_the_disassembled_bits_exactly`'s
            // own doc for why a mutation-catching test must not recompute its expectation from the
            // same constant the production code was mutated to have.
            assert!((corner[2] - (centre[2] + 0.1)).abs() < 1e-6);
        }
    }

    #[test]
    fn the_hex_is_one_wide_and_two_r_tall() {
        let corners = hex_corners([0.0, 0.0, 0.0]);
        let min_x = corners.iter().map(|c| c[0]).fold(f32::MAX, f32::min);
        let max_x = corners.iter().map(|c| c[0]).fold(f32::MIN, f32::max);
        let min_y = corners.iter().map(|c| c[1]).fold(f32::MAX, f32::min);
        let max_y = corners.iter().map(|c| c[1]).fold(f32::MIN, f32::max);
        assert!(
            (max_x - min_x - 1.0).abs() < 1e-5,
            "width {}",
            max_x - min_x
        );
        assert!(
            (max_y - min_y - 2.0 * HEX_CORNER_RADIUS).abs() < 1e-5,
            "height {}",
            max_y - min_y
        );
    }

    /// Independent of [`FAN`]'s own literal indices: the four triangles must partition the
    /// hexagon's AREA exactly, with no gap and no overlap -- computed via the shoelace formula
    /// both for the whole hexagon (over `c0..c5` in order) and for each of [`FAN`]'s triangles.
    /// A mutation that swaps which CORNER a triangle names (not just reorders the whole fan, but
    /// changes one index within it -- e.g. accidentally naming `c4` where `c2` belongs) changes
    /// the covered area even when it still emits twelve syntactically-plausible indices, which is
    /// exactly the class of mistake the literal-index comparison in
    /// `one_hex_is_six_vertices_and_the_fan_in_original_order` cannot see on its own (it only
    /// checks that the specific literal sequence is unchanged, not that the sequence describes a
    /// valid covering).
    #[test]
    fn the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap() {
        let corners = hex_corners([1.0, -2.0, 0.5]);
        let xy = |c: [f32; 3]| [c[0], c[1]];

        let mut hexagon_area = 0.0f32;
        for k in 0..6 {
            let a = xy(corners[k]);
            let b = xy(corners[(k + 1) % 6]);
            hexagon_area += a[0] * b[1] - b[0] * a[1];
        }
        hexagon_area = (hexagon_area / 2.0).abs();
        assert!(hexagon_area > 0.5, "sanity: a real hexagon has real area");

        let mut fan_area = 0.0f32;
        for triangle in FAN {
            let [a, b, c] = triangle.map(|index| xy(corners[index]));
            let signed = 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]));
            assert!(signed.abs() > 1e-4, "triangle {triangle:?} is degenerate");
            fan_area += signed.abs();
        }
        assert!(
            (fan_area - hexagon_area).abs() < 1e-4,
            "fan area {fan_area} != hexagon area {hexagon_area} -- the fan must partition the \
             hexagon exactly, not overlap or leave a gap"
        );
    }

    // -----------------------------------------------------------------------------------------
    // hex_uv
    // -----------------------------------------------------------------------------------------

    #[test]
    fn uv_at_unit_scale_is_x_and_y_over_sqrt_three() {
        let corner = [3.0, 6.0, 0.1];
        let uv = hex_uv(corner, 1.0);
        assert!((uv[0] - 3.0).abs() < 1e-6);
        assert!(
            (uv[1] - 6.0 / 3.0f32.sqrt()).abs() < 1e-5,
            "uv.y = {}",
            uv[1]
        );
    }

    #[test]
    fn uv_scales_linearly_with_the_layer_scale() {
        let corner = [3.0, 6.0, 0.1];
        let unit = hex_uv(corner, 1.0);
        let doubled = hex_uv(corner, 2.0);
        assert!((doubled[0] - unit[0] * 2.0).abs() < 1e-5);
        assert!((doubled[1] - unit[1] * 2.0).abs() < 1e-5);
    }

    // -----------------------------------------------------------------------------------------
    // build_hex_layer / quantize
    // -----------------------------------------------------------------------------------------

    #[test]
    fn an_empty_hex_list_builds_empty_buffers() {
        let (vertices, indices) = build_hex_layer(&[], UV_SCALE);
        assert!(vertices.is_empty());
        assert!(indices.is_empty());
    }

    #[test]
    fn one_hex_is_six_vertices_and_the_fan_in_original_order() {
        let (vertices, indices) = build_hex_layer(&[[0.0, 0.0, 0.0]], UV_SCALE);
        assert_eq!(vertices.len(), 6);
        assert_eq!(indices.len(), 12);
        // A hardcoded literal, deliberately NOT derived from the [`FAN`] constant under test (the
        // same reasoning as `corner_zero_matches_the_disassembled_bits_exactly`): reading the
        // expectation back off `FAN` itself would make a mutation to `FAN`'s own order invisible,
        // since the "expected" value would silently mutate right along with it.
        assert_eq!(
            indices,
            vec![1u32, 5, 0, 1, 4, 5, 1, 3, 4, 1, 2, 3],
            "sub_585DE0's own fan order: (1,5,0) (1,4,5) (1,3,4) (1,2,3)"
        );
        // Every corner really is a genuine neighbour of hex_corners's own output -- pin the
        // vertex positions against it directly rather than trusting the count alone.
        let corners = hex_corners([0.0, 0.0, 0.0]);
        for (k, vertex) in vertices.iter().enumerate() {
            assert_eq!(vertex.position, corners[k]);
            assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn two_adjacent_hexes_share_exactly_two_vertices() {
        // Two flat-same-z hexes one column step apart on an odd/even row pair really do touch
        // along one edge on this layout (`crate::logic::hex`'s odd-r offset): centre (0,0,0) and
        // its direction-0 neighbour (1,0,0) sit exactly `1.0` apart on X, matching the hex's own
        // `1.0`-wide extent measured above, so they share their east/west edge. The two corners
        // that coincide here are the ULP-split pair the module doc measures directly
        // (`0.5000000596` vs `0.4999999404`), so this test is also this module's own evidence that
        // `quantize` closes that gap at its CURRENT threshold, not just at some threshold.
        let (vertices, indices) = build_hex_layer(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], UV_SCALE);
        assert_eq!(
            vertices.len(),
            10,
            "6 + 6 - 2 shared corners on the touching edge"
        );
        assert_eq!(indices.len(), 24, "12 indices per hex regardless of dedup");
        // Every index must be in range of the deduplicated vertex list.
        assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));
    }

    #[test]
    fn two_hexes_at_different_heights_do_not_dedup_at_all() {
        // The module doc's "relief is not conformed" case: same XY neighbour pair as above, but a
        // different Z on the second hex, so even a corner that WOULD coincide in XY diverges. `1.0`
        // is a synthetic, generously-sized gap; `a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup`
        // below repeats this at the actual smallest real gap the shipped corpus contains.
        let (vertices, _) = build_hex_layer(&[[0.0, 0.0, 0.0], [1.0, 0.0, 1.0]], UV_SCALE);
        assert_eq!(vertices.len(), 12, "no shared z means no shared corner");
    }

    /// The `quantize` threshold has to clear BOTH corpus-measured numbers, not just be "small" --
    /// see the module doc for the full derivation. This pins the threshold at the SMALLEST real
    /// gap this port could find across all 31 shipped grids (`suburbia.grid`, hexes `(60,41)` and
    /// `(60,42)`, `|dz| = 2.399832e-5`), rather than at a generously-sized synthetic gap like the
    /// `1.0` the neighbouring test above uses.
    ///
    /// This is the exact regression the review round that requested it found: a mutation from
    /// `QUANTIZE_UNITS_PER_WORLD_UNIT = 1_000_000.0` down to `1_000.0` (a `1e-3` bucket, still
    /// "obviously small") passed every OTHER test in this module and silently welded shut every
    /// real slope in the shipped corpus narrower than a millimetre, including this exact one.
    #[test]
    fn a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup() {
        const MEASURED_MINIMUM_GAP: f32 = 2.399832e-5;
        let (vertices, _) = build_hex_layer(
            &[[0.0, 0.0, 0.0], [1.0, 0.0, MEASURED_MINIMUM_GAP]],
            UV_SCALE,
        );
        assert_eq!(
            vertices.len(),
            12,
            "the corpus's smallest measured real slope gap must not be quantized away"
        );
    }

    #[test]
    fn a_repeated_identical_centre_dedupes_down_to_one_hexs_worth_of_vertices() {
        let (vertices, indices) = build_hex_layer(&[[5.0, 5.0, 0.0], [5.0, 5.0, 0.0]], UV_SCALE);
        assert_eq!(vertices.len(), 6);
        assert_eq!(indices.len(), 24);
    }

    #[test]
    fn uv_written_into_the_vertex_matches_hex_uv_for_that_corner() {
        let (vertices, _) = build_hex_layer(&[[2.0, -3.0, 0.0]], 1.0);
        for vertex in &vertices {
            assert_eq!(vertex.uv, hex_uv(vertex.position, 1.0));
        }
    }

    #[test]
    fn the_vertex_layout_is_tightly_packed() {
        assert_eq!(std::mem::size_of::<HexVertex>(), 8 * 4);
    }

    // -----------------------------------------------------------------------------------------
    // slot <-> field correspondence
    // -----------------------------------------------------------------------------------------

    #[test]
    fn draw_order_puts_joint_first_and_front_last_matching_sub_585d60() {
        // Literals, deliberately NOT `[SLOT_JOINT, SLOT_PATH, SLOT_LAND, SLOT_FRONT]` -- the same
        // "don't derive the expectation from the thing under test" rule as
        // `one_hex_is_six_vertices_and_the_fan_in_original_order`'s own indices. The fifth entry
        // (KDR-147/TD-H03) is the CONTOUR slot, drawn last: its producer is the visibility-cone
        // system, not the marker driver, and no shipped frame pins its order.
        assert_eq!(DRAW_ORDER, [2, 0, 3, 1, 4]);
        assert_eq!(
            (SLOT_PATH, SLOT_FRONT, SLOT_JOINT, SLOT_LAND, SLOT_CONTOUR),
            (0, 1, 2, 3, 4),
            "the named SLOT_* constants must still mean what DRAW_ORDER's own literal assumes"
        );
    }

    #[test]
    fn grid_overlay_layers_slots_indices_match_the_named_slot_constants() {
        let layers = GridOverlayLayers {
            path: vec![[1.0, 0.0, 0.0]],
            front: vec![[2.0, 0.0, 0.0]],
            joint: vec![[3.0, 0.0, 0.0]],
            land: vec![[4.0, 0.0, 0.0]],
        };
        let slots = layers.slots();
        assert_eq!(slots[SLOT_PATH], &layers.path);
        assert_eq!(slots[SLOT_FRONT], &layers.front);
        assert_eq!(slots[SLOT_JOINT], &layers.joint);
        assert_eq!(slots[SLOT_LAND], &layers.land);
        // And, since all four are distinguishable single-element lists here, a transposition
        // between any two slots would fail at least one of the equalities above.
    }

    // -----------------------------------------------------------------------------------------
    // Contour layer (KDR-147/TD-H03, `purewhite`)
    // -----------------------------------------------------------------------------------------

    /// Каждый отрезок полилинии (включая НЕЯВНОЕ замыкание) даёт ровно 4 вершины и
    /// 2 треугольника; нулевые отрезки (дубли вершин в цикле 443FA0) — ни-чего.
    #[test]
    fn a_closed_polyline_strokes_every_segment_including_the_closing_one() {
        // Квадрат: 4 вершины, 4 отрезка с замыканием.
        let stroke = ContourStroke {
            points: vec![
                [0.0, 0.0, 0.1],
                [1.0, 0.0, 0.1],
                [1.0, 1.0, 0.1],
                [0.0, 1.0, 0.1],
            ],
        };
        let (vertices, indices) = build_contour_layer(&[stroke.clone()]);
        assert_eq!(vertices.len(), 16, "4 отрезка по 4 вершины");
        assert_eq!(indices.len(), 24, "4 отрезка по 2 треугольника");

        // Один отрезок, заданный дублированной точкой: короткое замыкание не квады.
        let degenerate = ContourStroke {
            points: vec![[5.0, 5.0, 0.1], [5.0, 5.0, 0.1], [5.0, 5.0, 0.1]],
        };
        let (vertices, indices) = build_contour_layer(&[degenerate]);
        assert!(vertices.is_empty() && indices.is_empty());
    }

    /// Квад отрезка ОБВОДИТ отрезок: центр квада лежит на отрезке, а ширина равна
    /// [`CONTOUR_WIDTH`]. Двухточечный штрих даёт ОТРЕЗОК и его обратную пару
    /// (замыкание) — обе нулевой длины НЕ являются, поэтому 8 вершин; настоящий контур
    /// `sub_443FA0` такой пары не даёт: его замыкающая вершина 35 совпадает с вершиной 0
    /// и отсекается epsilon-порогом.
    #[test]
    fn a_segment_quad_is_centered_on_the_segment_with_the_port_width() {
        let stroke = ContourStroke {
            points: vec![[0.0, 0.0, 0.1], [10.0, 0.0, 0.1]],
        };
        let (vertices, indices) = build_contour_layer(&[stroke]);
        assert_eq!(vertices.len(), 8, "прямой отрезок + замыкающая пара");
        assert_eq!(indices.len(), 12);
        // Все вершины в полосе y ∈ [-w/2, +w/2], x ∈ [0, 10].
        for vertex in &vertices {
            assert!(vertex.position[0] >= -1e-6 && vertex.position[0] <= 10.0 + 1e-6);
            assert!((vertex.position[1].abs() - CONTOUR_WIDTH * 0.5) <= 1e-6);
            assert!((vertex.position[2] - 0.1).abs() < 1e-6, "высота из точек");
        }
        // И обе стороны полосы представлены (по 4 вершины на каждую).
        let above = vertices
            .iter()
            .filter(|vertex| vertex.position[1] > 0.0)
            .count();
        assert_eq!(above, 4);
    }

    /// Реальный случай 443FA0: замыкающая вершина дублирует первую (нулевая длина) и
    /// НЕ рисуется — 36-вершинный контур обводится 35 отрезками.
    #[test]
    fn the_duplicate_closing_vertex_draws_nothing() {
        let mut points = vec![[1.0, 0.0, 0.1], [2.0, 0.0, 0.1], [1.0, 1.0, 0.1]];
        points.push(points[0]); // вершина 35 ≙ вершина 0
        let stroke = ContourStroke { points };
        let (vertices, indices) = build_contour_layer(&[stroke]);
        assert_eq!(vertices.len(), 12, "3 отрезка, замыкающий нулевой отсечён");
        assert_eq!(indices.len(), 18);
    }
}
