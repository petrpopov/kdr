//! Геометрия трассировки: заслон, игровая трасса, просвет камеры, видимость, непрозрачные треугольники.

use super::*;

/// The solid world triangles a halo's occlusion ray is traced against.
///
/// Takes the level's OPAQUE geometry only, in world space. Excluded, each for its own reason:
/// - transparent and additive draws, because a glowing lamp quad is exactly what a halo is mounted
///   on and must not block it (this is the port's reading of the original's unresolved trace mask;
///   see `logic::world_trace` and `oracle/KNOWN_DIVERGENCES.md`);
/// - `surfaceparam nonsolid`, the shipped flag for geometry that takes part in no collision;
/// - the skybox, which follows the camera and would occlude everything;
/// - every `general/basis` face tagged floor index `> 1` -- floor index `2` means "this level's
///   own roof cap", not a genuine second story ([`gameplay_trace_geometry`]'s own doc has the
///   corpus fact this rests on, and shares this exact exclusion for the same reason):
///   `sub_41DB40` tags such a face with flag bit 4, and `sub_425B50` skips a triangle whenever
///   `(flags & tracer_mask) != 0` -- the halo tracer's mask is 23, which contains 4. Measured on
///   `h_house`: without this, 18 of 24 halos read as occluded from the overview camera, every one
///   of them by a roof the frame does not even draw.
pub(super) fn occlusion_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::OPAQUE_GROUND, &[]))
}

/// The level's solid geometry for `logic::pick::pick_ray_world`'s own real-ray trace (
/// replaces the height-field ground march that picker previously fell back to;
/// `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry). **The vision line-of-sight check no longer
/// traces against this set**: KDR-107 settled the vision query's own face rule
/// ([ДИЗ sub_581CA0]/[ДИЗ sub_425B50], [`vision_trace_geometry`]'s doc) and it is NOT this
/// mask's rule -- vision now builds [`vision_trace_geometry`] instead.
///
/// **Deliberately its own, SEPARATE [`WorldTrace`], not a share of [`occlusion_geometry`]'s** --
/// [`GpuLevel`] (where [`occlusion_geometry`] lives) only exists once a render device does, while
/// this needs to exist the moment a [`crate::level::scene::GameScene`] loads, CPU-only, same as
/// every other field it builds at load time.
///
/// **Excludes floor index `> 1` (`exclude_upper_floors = true`), matching [`occlusion_geometry`]'s
/// own rule -- reversed from this function's FIRST cut, which kept roofs in on the theory that a
/// real upper story ought to block a ray.** That theory does not hold for this data:
/// `docs`'s own basis-floor-index finding (`recon/…`, this crate's memory
/// `kdr-basis-face-floor-index`) settled that floor index `2` means "this level's own roof cap",
/// not "a second story" -- every shipped map's `general/basis` uses `{1, 2}` for exactly that, no
/// third value, no genuine multi-story stack. **Measured, not assumed**: with roofs left IN, a
/// `4800`-ray sweep from this port's own default overview camera (`tests/logic_pick.rs`) found
/// `99-100%` of picks changed hex versus the height-field march on every sampled interior level --
/// the real trace was hitting the OUTSIDE of the roof on nearly every ray, the exact "halo blocked
/// by a roof the frame does not even draw" failure mode [`occlusion_geometry`]'s own doc already
/// names, just for picking instead of halos. Excluding floor `> 1` here dropped that to
/// `52.2%`/`64.9%`/`94.7%` (`h_house`/`china_town`/`cybercenter`, `tests/logic_pick.rs`) --
/// closer to, but still ABOVE, the ORIGINAL wall-only measurement (`50.2%`/`66.0%`/`30.4%`), which
/// `tests/logic_pick.rs`'s own `through_a_solid_wall_column` check reproduces exactly as a sanity
/// check on this harness. `cybercenter`'s own gap (`94.7%` vs `30.4%`) is real, not a bug:
/// `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry records why (a real triangle trace also resolves a
/// click against decorative clutter/uneven ground the height field never modeled at all, only
/// ~3k triangles' worth of level on `cybercenter` but dense enough at ground level to shift many
/// picks by less than one hex, which the "changed hex at all" metric still counts). Otherwise identical to
/// [`occlusion_geometry`] (opaque, solid, non-sky only) -- the CURSOR's own treatment of
/// transparency and `nonsolid` is still this port's shared-with-halos reading; the VISION
/// query's rule is no longer guessed here at all, see [`vision_trace_geometry`].
pub fn gameplay_trace_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::OPAQUE_GROUND, &[]))
}

/// The geometry the camera's own focus search measures clearance against
/// ([`crate::logic::camera_focus::choose_focus_direction`]'s `clearance`, the original's
/// `sub_4939E0`).
///
/// **Its own trace, and deliberately a WIDER one than [`gameplay_trace_geometry`]'s** -- this is
/// the one tracer mask in this crate whose bits are recovered rather than guessed:
///
/// ```text
/// [ДИЗ] 0x493CCC  push 4                  ; sub_4939E0 asks the level's tracer with mask = 4
/// [ДИЗ] 0x493DF6..0x493E02 push 4 / call 0x433960 ; and the entity walk with the same 4
/// ```
///
/// `sub_425B50` keeps a face when `flags == 0 || (flags & mask) == 0`, and `sub_41DB40` is what
/// writes that per-face flag byte at level-load end -- one byte per `general/basis` face:
///
/// ```text
/// [ДИЗ] sub_41DB40   material[+1841] != 0     -> |= 1
///                    material[+1848] < 0      -> |= 2
///                    face[+12] > 1            -> |= 4     ; the upper-floor / roof-cap tag
///                    material[+1848] & 0x400  -> |= 8
/// ```
///
/// So mask `4` skips the roof cap and **nothing else**: the camera's clearance ray is stopped by
/// glass, by `surfaceparam nonsolid` decoration, by every material bit the cursor's own mask
/// `103 = 0x67` and the halo's `23 = 0x17` filter out. That is the whole difference between this
/// function and [`gameplay_trace_geometry`], and it is why the two cannot share one trace.
///
/// Measured consequence on `h_house`: with
/// the opaque-only trace, six of the search's sixteen candidates hit nothing at all within `150`
/// and tie at the same score, so the side was decided by the smoothing kernel's tail rather than by
/// the level.
#[must_use]
pub fn camera_clearance_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::CAMERA_CLEARANCE, &[]))
}

/// Which draws a [`opaque_triangles`] walk keeps -- this crate's stand-in for the original tracer's
/// per-face flag byte (`sub_41DB40`) and caller-supplied mask (`sub_425B50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TraceMask {
    /// Skip `surfaceparam nonsolid` and transparent/additive draws. Set for the halo and gameplay
    /// traces (this port's own reading of masks `23`/`103`, unchanged), CLEAR for the camera --
    /// see [`camera_clearance_geometry`] for the disassembly that settles the camera's `4` --
    /// and CLEAR for the vision trace, whose own query mask is `1`
    /// ([`vision_trace_geometry`]'s doc).
    pub(super) opaque_only: bool,
    /// Skip `general/basis` faces tagged floor index `> 1` -- the original's flag bit `4`, which
    /// the halo, gameplay and camera masks all contain and the vision mask deliberately does
    /// not ([ДИЗ sub_581CA0]/[ДИЗ sub_425B50], [`vision_trace_geometry`]'s doc).
    pub(super) exclude_upper_floors: bool,
}

impl TraceMask {
    /// Halo occlusion and the gameplay cursor/vision trace.
    pub(super) const OPAQUE_GROUND: Self = Self {
        opaque_only: true,
        exclude_upper_floors: true,
    };
    /// `sub_4939E0`'s own mask `4`.
    pub(super) const CAMERA_CLEARANCE: Self = Self {
        opaque_only: false,
        exclude_upper_floors: true,
    };
    /// The vision line-of-sight trace's own mask ([`vision_trace_geometry`]'s doc has the
    /// disassembly): the original's vision query mask is `1` and a face BLOCKS unless its
    /// flag byte has bit 0 -- so neither the transparent/nonsolid skip nor the upper-floor
    /// skip that the halo/cursor masks apply applies here. Everything level-shaped blocks.
    pub(super) const VISION: Self = Self {
        opaque_only: false,
        exclude_upper_floors: false,
    };
}

/// The level's solid geometry for `logic::vision::body_visible`'s own real-ray trace.
/// The gameplay trace the vision consumers used before answered "visible" through the `h_house`
/// ambush house: [`gameplay_trace_geometry`]'s own exclusions (floor `> 1`,
/// transparent/nonsolid) are the HALO/CURSOR masks' rules, not the vision query's.
///
/// **Its own trace, separate from [`gameplay_trace_geometry`]'s** -- the same reason that one
/// is separate from [`camera_clearance_geometry`]: the vision query's face rule differs from
/// both.
///
/// ```text
/// [ДИЗ sub_581CA0] запрос видимости: kind = 1 (v9[0] = 1); kind уходит маской в уровень
/// [ДИЗ sub_425B50] грань блокирует, когда флаг==0 || (флаг & маска)==0 -- маска перечисляет
///                  КАТЕГОРИИ, которые луч ИГНОРИРУЕТ
/// [ДИЗ sub_41DB40] флаг грани: бит0 = шейдер[+1841]!=0, бит1 = (char)шейдер[+1848]<0,
///                  бит2 = грань[+12]>1 (этаж), бит3 = слово[шейдер+1848]&0x400
/// ```
///
/// With mask `1` only bit-0 faces pass through: roof caps and upper-floor faces (bit 2),
/// transparent faces (bit 1) and `nonsolid` faces (bit 3) ALL block vision. Hence the empty
/// exclusions here -- everything level-shaped stays in, and the only faces the port drops are
/// its own skybox construction (`Floor::Sky`), which is not level data at all.
///
/// **Recorded divergence**: the bit-0 exception itself is NOT modeled -- which shipped shader
/// directive drives `+1841` was never resolved (corpus note 2026-07-31, still unresolved; the
/// writer is `sub_4B2E00`, `+1841` = stage 0's own flag byte). If some sight-relevant faces
/// turn out to be bit-0 (window glass is the candidate), the original sees through them and
/// this trace still blocks -- the conservative direction for the KDR-107 complaint ("видно
/// сквозь стены"), never the opposite.
#[must_use]
pub fn vision_trace_geometry(prepared: &PreparedLevel, skip_draws: &[usize]) -> WorldTrace {
    // KDR-107-двери: анимируемые детали (створки дверей) в статичный трейс не попадают
    // вовсе — [ДИЗ sub_427D40] статичное октодерево оригинала дверей не содержит, их обходит
    // резервный проход по объектам уровня и по ЖИВОЙ матрице (sub_427EE0 → sub_4282E0 пишет
    // +595/+611 из фазы). Живую половину строит сцена
    // ([`crate::level::scene::GameScene::vision_occluded`]) поверх сырых граней
    // [`draw_raw_triangles`]. Статичные не-анимированные объекты (ящики, стеллажи) остаются
    // здесь: у оригинала их блокировку даёт тот же объектный обход с тем же ответом «закрытый
    // объект блокирует», расхождения в ответе нет.
    WorldTrace::build(opaque_triangles(prepared, TraceMask::VISION, skip_draws))
}

/// The shared triangle-collection walk [`occlusion_geometry`], [`gameplay_trace_geometry`],
/// [`vision_trace_geometry`] and [`camera_clearance_geometry`] build their own [`WorldTrace`]
/// from; `mask` is the only difference
/// between the three callers, and `skip_draws` (индексы дроу, целиком выброшенные из обхода)
/// отличает vision-маску с её живыми дверями от остальных масок.
pub(super) fn opaque_triangles(
    prepared: &PreparedLevel,
    mask: TraceMask,
    skip_draws: &[usize],
) -> Vec<[[f32; 3]; 3]> {
    let mut triangles = Vec::new();
    for (draw_index, draw) in prepared.draws.iter().enumerate() {
        if skip_draws.contains(&draw_index) {
            continue;
        }
        // The skybox is this port's own construction, not level data (see `Floor::Sky`), so it is
        // in no tracer's face list at all -- excluded for every mask, not by one.
        if draw.floor == Floor::Sky {
            continue;
        }
        if mask.opaque_only && (draw.state.nonsolid || !trace_blocks(&draw.state, &draw.stages)) {
            continue;
        }
        if mask.exclude_upper_floors && matches!(draw.floor, Floor::Numbered(index) if index > 1) {
            continue;
        }
        let model = Mat4::from_cols_array(&draw.model);
        let position = |index: u32| {
            let vertex = draw.vertices[index as usize].position;
            model.transform_point3(Vec3::from(vertex)).to_array()
        };
        for corners in draw.indices.chunks_exact(3) {
            triangles.push([
                position(corners[0]),
                position(corners[1]),
                position(corners[2]),
            ]);
        }
    }
    triangles
}

/// Грани ОДНОГО дроу в СЫРОМ кадре меша — вершины без всякой матрицы. Это тот кадр, в котором
/// детали объекта держит оригинал ([ДИЗ sub_4B29D0]: вершины деталей читаются без матриц,
/// объектную матрицу применяет сама трасса, переводя сегмент обратной `+611`), и в котором их
/// держит живая половина дверного трейса сцены: мировая матрица детали =
/// `выборка дорожки × локальная` (тот же состав, что у `GameScene::door_part_pushes`),
/// обратной к ней сегмент переводится на каждом запросе.
#[must_use]
pub fn draw_raw_triangles(prepared: &PreparedLevel, draw_index: usize) -> Vec<[[f32; 3]; 3]> {
    let Some(draw) = prepared.draws.get(draw_index) else {
        return Vec::new();
    };
    let mut triangles = Vec::with_capacity(draw.indices.len() / 3);
    for corners in draw.indices.chunks_exact(3) {
        triangles.push([
            draw.vertices[corners[0] as usize].position,
            draw.vertices[corners[1] as usize].position,
            draw.vertices[corners[2] as usize].position,
        ]);
    }
    triangles
}
