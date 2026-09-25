//! Skybox loading and placement (M2.5 Task 7, design doc §6; camera-centering/orientation fix
//! M2.5 Chunk 2 follow-up / M2.7).
//!
//! Recon `MULTIPASS-AND-SKY.md` Q4: `kdgame.exe` has no sky subsystem at all -- no sky-specific
//! code, no `T_SKY` grammar token. Skies are ordinary six-quad geometry with materials
//! `env/front|left|back|right|up|down`, drawn through the exact same per-material pipeline as
//! everything else. Q4 originally left OPEN how a level references this geometry at all (a
//! level-file section this crate does not read, vs. something the engine builds itself); a bounded
//! follow-up IDA pass for this fix settled it: `kdgame.exe`'s `PoLGameLevel` constructor (both
//! overloads, `sub_41BE60`/`sub_41C090`) unconditionally embeds one `LongShot` member
//! (`sub_4133C0`, RTTI-confirmed class name), which itself constructs exactly six `SimpleTexturedObject`
//! instances named `env/down`, `env/up`, `env/right`, `env/left`, `env/front`, `env/back` --
//! literal string construction in the decompiled constructor, not something read from any
//! `.mllev` section. **So the six faces were never level-file data the port could have missed --
//! they are an engine-synthesized, always-present per-level object, gated only by a
//! `game.environment` config check (`sub_48F550`) in the same constructor.** This module's
//! resolution of `Scripts/levels.txt`'s `Longshot` column onto a `.shader` file (below) is this
//! port's own equivalent of that same wiring, using the level-data half the recon DID confirm.
//! **The per-frame half of that was later recovered**, which the earlier text here gave up on:
//! `sub_413E40` @ `0x413E40`, reached through `PoLGameLevel` vtable slot 15 (`sub_41E260`),
//! rewrites all 36 vertex positions every frame and adds the camera position to each one — so the
//! cube IS camera-centered, and this port's convention was right. Its half-extent is
//! `far_clip / sqrt(3) * 0.99` (the `0.99` is the literal at `0x682F1C`, the `3.0` under `sqrtpd`
//! at `0x682F20`), with `far_clip` read by `sub_4B12D0` from `Scripts/camera.txt`'s
//! `far-clip-plane` — 600.0 in KDR, 420.0 by engine default. That makes it a finite cube inscribed
//! in the frustum rather than an infinite backdrop; since W5b (spec `2026-09-24-script-coverage`,
//! 5b) the port reads the SAME file through `crate::level::camera::ClipPlanes` and sizes the cube
//! with [`half_extent`] — the earlier "derive it from this port's own bounds-sized far plane"
//! workaround (kept visible in `oracle/KNOWN_DIVERGENCES.md`'s history) is gone, and the cube
//! tracks the original's far on every map, large or small.
//! Still **not** recovered, and recorded as such in `oracle/KNOWN_DIVERGENCES.md`: where in
//! the frame the six faces are drawn and what depth state they use — the original treats them as
//! ordinary world geometry with an ordinary depth test, while this port forces depth-write off.
//! See [`Face`] for the face orientations, which were recovered in the same pass.
//!
//! `Scripts/levels.txt` has one `Longshot` column per level row naming the `.shader` file
//! (relative to `kdr_textures/`, no extension) that defines that level's six faces, e.g.
//! `shaders.sys/environment_new/down_city`. Measured against the 32 shipped maps: 31 resolve to a
//! real, fully-textured `.shader` file this way; `suburbia_night` has no row in `levels.txt` at
//! all and gets no skybox (see `oracle/KNOWN_DIVERGENCES.md`'s M2.5 Chunk 2 entry for the count).
//! Every failure mode this module can hit (`levels.txt` unreadable, no row, a blank/`none` cell, a
//! `.shader` file that doesn't parse) is tolerated by returning `None`/a decodable error the
//! caller logs and skips -- design doc §6 requires the level to still load without a skybox.

use super::assets::AssetError;
use super::shader::{Directive, ShaderError, ShaderFile};
use crate::shell::Assets;
use std::fmt;
use vis::algebra::{Matrix3, Point2, Point3, Vector3};
use vis_mesh::RenderPiece;

/// Row-major identity: skybox quads are generated directly in world space, so every piece's
/// transform is a no-op (mirrors `scene.rs`'s `BASIS_WORLD` for the same reason).
const IDENTITY: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// One cube face: its shipped material-name suffix (`env/<suffix>`), the world direction it faces
/// (`view`, the outward normal), and the (`right`, `up`) basis its image is authored in.
///
/// **Recovered from the original, not reconstructed.** The per-frame update `sub_413E40` @
/// `0x413E40` writes all 36 vertex positions and the constructor `sub_4133C0` writes the UV table
/// at `0x70BF28..0x70C044`; both were read out with a disassembler rather than Hex-Rays, since
/// component order is exactly where this project has been misled before. 108 position constants
/// and 72 UVs came out consistent on their own terms: every face has exactly one constant
/// coordinate, opposite faces mirror, and all four side faces share `v = (1 - Z) / 2`.
///
/// The mapping, with `s` the half-extent:
///
/// | name | plane | u | v |
/// |---|---|---|---|
/// | `env/down`  | `Z = -s` | `(1 - X) / 2` | `(1 + Y) / 2` |
/// | `env/up`    | `Z = +s` | `(1 - Y) / 2` | `(1 + X) / 2` |
/// | `env/right` | `Y = -s` | `(1 - X) / 2` | `(1 - Z) / 2` |
/// | `env/left`  | `Y = +s` | `(1 + X) / 2` | `(1 - Z) / 2` |
/// | `env/front` | `X = -s` | `(1 + Y) / 2` | `(1 - Z) / 2` |
/// | `env/back`  | `X = +s` | `(1 - Y) / 2` | `(1 - Z) / 2` |
///
/// Two consequences the port had wrong. First, **the whole panorama sat 90 degrees off**: looking
/// along `+Y` (yaw zero) the original shows `env/left`, and its `env/front` lies on `-X`, to the
/// player's left. The four side faces were already right geometrically and in their UVs — only
/// which NAME went on which axis was wrong, which is why a specific painted landmark could be
/// found by turning the camera left rather than where the original puts it. Second, `up` and
/// `down` really are rotated relative to the sides — `up` by 90 degrees, `down` by 180 — so the
/// port's assumption that every face shares the same authoring convention was wrong too.
///
/// All four side faces do share `up = +Z`, so the horizon stays level and continuous across
/// `front`/`right`/`back`/`left`; that part of the earlier reconstruction survived contact with
/// the original. Winding is outward-facing triangle lists, visible from inside under `cull back`
/// with a `Cw` front face, matching the port's convention.
struct Face {
    suffix: &'static str,
    view: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
}

const FACES: [Face; 6] = [
    Face {
        suffix: "front",
        view: [1.0, 0.0, 0.0],
        right: [0.0, -1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "back",
        view: [-1.0, 0.0, 0.0],
        right: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "right",
        view: [0.0, 1.0, 0.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "left",
        view: [0.0, -1.0, 0.0],
        right: [-1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    // The two poles do NOT share the sides' authoring convention: `up` is turned 90 degrees
    // against them and `down` 180, straight out of the original's own UV table.
    Face {
        suffix: "up",
        view: [0.0, 0.0, 1.0],
        right: [0.0, 1.0, 0.0],
        up: [1.0, 0.0, 0.0],
    },
    Face {
        suffix: "down",
        view: [0.0, 0.0, -1.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
    },
];

/// A tolerated failure to load a resolved skybox reference (design doc §6): the caller logs this
/// and renders the level without a skybox rather than failing the load.
#[derive(Debug)]
pub enum SkyboxError {
    Asset(AssetError),
    Shader(ShaderError),
}

impl fmt::Display for SkyboxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Asset(error) => error.fmt(formatter),
            Self::Shader(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SkyboxError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Asset(error) => Some(error),
            Self::Shader(error) => Some(error),
        }
    }
}

/// Looks up `level_name`'s skybox `.shader` reference from an already-read `Scripts/levels.txt`
/// (the `Longshot` column, matched by the `level` column's header name rather than a hardcoded
/// index, so a reordered TSV does not silently misread a different column).
///
/// Returns `None` for every way the census found this reference legitimately absent (design doc
/// §6): no row at all for this level (`suburbia_night`, the one shipped map with none), or a row
/// whose `Longshot` cell is blank or spelled `none`. The caller must treat `None` as "no skybox
/// this level", not an error.
#[must_use]
pub fn environment_shader_name(levels_txt: &str, level_name: &str) -> Option<String> {
    let mut lines = levels_txt.lines().filter(|line| !line.trim().is_empty());
    let header = lines.next()?;
    let columns: Vec<&str> = header.split('\t').map(str::trim).collect();
    let level_column = columns
        .iter()
        .position(|column| column.eq_ignore_ascii_case("level"))?;
    let longshot_column = columns
        .iter()
        .position(|column| column.eq_ignore_ascii_case("longshot"))?;
    for line in lines {
        let row: Vec<&str> = line.split('\t').collect();
        if !row
            .get(level_column)
            .is_some_and(|name| name.trim().eq_ignore_ascii_case(level_name))
        {
            continue;
        }
        let value = row
            .get(longshot_column)
            .map(|value| value.trim())
            .unwrap_or("");
        return (!value.is_empty() && !value.eq_ignore_ascii_case("none"))
            .then(|| value.to_owned());
    }
    None
}

/// Loads and parses the skybox `.shader` file `environment` names (e.g.
/// `shaders.sys/environment_new/down_city` -- `Scripts/levels.txt`'s own spelling, no extension).
///
/// Marks every definition `surfaceParam nolightmap` first, unless it already says so. This is a
/// deliberate, documented correction for a mismatch between the shipped data and this port's
/// single-stage lightmap model, not a recon fact: every shipped skybox material has exactly ONE
/// stage (an opaque `clampmap`, no `$lightmap` stage at all), so the original never applies any
/// ambient-lightmap multiply to it -- the fold/multiply mechanism only exists for a material with
/// a genuine second `$lightmap` stage (design doc §3). But `MaterialState::lightmapped` (M2.1/M2.2)
/// defaults to "on" for any single-stage material that does not explicitly say `nolightmap`, on the
/// (previously always true) assumption that ordinary shipped level materials pair the two
/// consistently -- measured directly against the mounted corpus: every existing single-stage,
/// no-`$lightmap` material in the 32 shipped levels already carries `nolightmap` explicitly (e.g.
/// `h_house.shader`'s `STLLamp_1Shad`), so this gap never fired before. Skybox `.shader` files are
/// the first data this port loads that violates that pairing (they have no reason to specify a
/// flag that only matters for a lightmap-bearing material), so without this correction every
/// skybox face on a lightmapped level would sample the level's lightmap atlas at UV (0,0) (the sky
/// piece's lightmap UV fallback, since it carries none) and multiply it into the sky texture --
/// visibly wrong. See `oracle/KNOWN_DIVERGENCES.md`'s M2.5 Chunk 2 entry.
///
/// # Errors
/// [`SkyboxError`] if the referenced `.shader` file cannot be read or fails to parse. Design doc
/// §6 requires the CALLER to treat this as tolerable (log and skip), not a level-load failure.
pub fn load_environment_shader(
    assets: &Assets,
    environment: &str,
) -> Result<ShaderFile, SkyboxError> {
    let logical = format!("{environment}.shader");
    let bytes = assets
        .environment_shader_bytes(&logical)
        .map_err(SkyboxError::Asset)?;
    let mut shader = ShaderFile::parse_bytes(&bytes).map_err(SkyboxError::Shader)?;
    for definition in &mut shader.definitions {
        let already_unlit = definition.directives.iter().any(is_nolightmap_directive);
        if !already_unlit {
            definition.directives.push(Directive {
                name: "surfaceParam".to_owned(),
                arguments: vec!["nolightmap".to_owned()],
            });
        }
    }
    Ok(shader)
}

fn is_nolightmap_directive(directive: &Directive) -> bool {
    directive.name.eq_ignore_ascii_case("surfaceparam")
        && directive
            .arguments
            .iter()
            .any(|argument| argument.eq_ignore_ascii_case("nolightmap"))
}

/// ⭐ W5b (спека script-coverage, 5b): полуребро skybox-куба ≙ `sub_413E40` (`LongShot::update`):
/// `s = far_clip / sqrt(3) * 0.99` — литерал `0.99f` по `0x682F1C`, `double 3.0` под `sqrtpd` по
/// `0x682F20`. `far_clip` — `far-clip-plane` из `Scripts/camera.txt` (аксессор `sub_4B1770`;
/// шипнутый КДР — 600 ⇒ s ≈ 342.946, кодовый дефолт `sub_4B12D0` — 420 ⇒ s ≈ 240.594).
///
/// Диагональ куба `s*sqrt(3) = far*0.99` — куб вписан во фрустум с запасом 1%. Раньше порт
/// выводил то же число из СВОЕЙ far по габаритам уровня (`(bounds*4).max(600)`); с W5b оба
/// конца — оригинальные: файл даёт far, эта функция даёт ребро.
#[must_use]
pub fn half_extent(far_clip: f32) -> f32 {
    far_clip / 3.0_f32.sqrt() * 0.99
}

/// Builds the six cube-face pieces of a skybox centered at `center` with half-extent
/// `half_extent`, one [`RenderPiece`] per face, material-named `env/<suffix>` to match the shipped
/// `.shader` convention. The caller is expected to place these at [`super::gpu::Floor::Sky`]
/// (design doc §6 -- a skybox is not tied to either building floor and must never hide behind the
/// per-floor visibility toggle; `Floor::Sky` additionally re-centers `center` on the camera every
/// frame, so a caller building the level's permanent, camera-following skybox should pass
/// `[0.0, 0.0, 0.0]` here and let the renderer translate it -- see `scene.rs`'s `load_skybox`).
///
/// Every face's normal points inward (toward `center`): the camera is meant to sit inside the
/// cube, and both `Floor::Unassigned` and `Floor::Sky` geometry always render two-sided regardless
/// (`gpu.rs`'s `effective_cull`), so this choice is cosmetic/for-completeness, not
/// visibility-critical.
#[must_use]
pub fn skybox_pieces(center: [f32; 3], half_extent: f32) -> Vec<RenderPiece> {
    FACES
        .iter()
        .map(|face| face_piece(center, half_extent, face))
        .collect()
}

fn face_piece(center: [f32; 3], half_extent: f32, face: &Face) -> RenderPiece {
    let mut positions = Vec::with_capacity(4);
    let mut normals = Vec::with_capacity(4);
    let mut tex_coords = Vec::with_capacity(4);
    let normal = [-face.view[0], -face.view[1], -face.view[2]];
    // Corner order fixes the UV mapping (0,0)-(1,0)-(1,1)-(0,1): `u` runs along `face.right`
    // (0=left edge, 1=right edge) and `v` runs along `-face.up` (0=top edge, 1=bottom edge, since
    // synthetic geometry has no "file V origin" to match -- contrast `gpu.rs`'s module doc comment
    // for `general/basis` -- so top-to-bottom-with-increasing-V is this module's own choice, kept
    // internally consistent across all six faces by `Face`'s shared derivation).
    for (u, v) in [(0.0_f32, 0.0_f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let s = u * 2.0 - 1.0;
        let t = 1.0 - v * 2.0;
        let mut position = [0.0_f32; 3];
        for axis in 0..3 {
            position[axis] = center[axis]
                + half_extent * (face.view[axis] + s * face.right[axis] + t * face.up[axis]);
        }
        positions.push(Point3(position));
        normals.push(Vector3(normal));
        tex_coords.push(Point2([u, v]));
    }
    RenderPiece {
        name: format!("env/{}", face.suffix),
        positions,
        normals,
        tex_coords,
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2, 0, 2, 3],
        material_name: Some(format!("env/{}", face.suffix)),
        world: IDENTITY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const LEVELS_TXT_FIXTURE: &str = "level\tepisode\tLongshot\nh_house\t0\tshaders.sys/environment_new/down_city\nsuburbia\t1\tnone\n";

    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

    /// A throwaway `Assets` overlay root carrying exactly one real file: the shader text
    /// [`load_environment_shader`] itself reads through `Assets::environment_shader_bytes`
    /// (unlike the rest of this module's tests, this one must exercise the real asset-reading
    /// path, not just the in-memory directive logic, per the review finding below).
    struct ShaderFixture {
        base: std::path::PathBuf,
    }

    impl ShaderFixture {
        fn new(environment: &str, contents: &str) -> Self {
            let base = std::env::temp_dir().join(format!(
                "kdr-skybox-shader-fixture-{}-{}",
                std::process::id(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            ));
            let path = base
                .join("Data_unpacked/kdr_textures")
                .join(format!("{environment}.shader"));
            std::fs::create_dir_all(path.parent().expect("fixture parent"))
                .expect("fixture parent dirs");
            std::fs::write(&path, contents).expect("fixture shader file");
            Self { base }
        }
    }

    impl Drop for ShaderFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn resolves_the_longshot_column_by_header_name_case_insensitive_level_match() {
        assert_eq!(
            environment_shader_name(LEVELS_TXT_FIXTURE, "H_HOUSE"),
            Some("shaders.sys/environment_new/down_city".to_owned())
        );
    }

    /// ⭐ W5b ≙ `sub_413E40`: полуребро = `far/√3·0.99`, оба конца — оригинальные числа
    /// (шипнутый far 600 ⇒ 342.946…, дефолт `sub_4B12D0` 420 ⇒ 240.594…).
    #[test]
    fn the_half_extent_is_far_over_sqrt3_times_0_99() {
        assert!((half_extent(600.0) - 342.946_42).abs() < 1.0e-3);
        assert!((half_extent(420.0) - 240.062_24).abs() < 1.0e-3);
        // Диагональ куба = far·0.99 — «вписан во фрустум с запасом 1%».
        assert!((half_extent(600.0) * 3.0_f32.sqrt() - 594.0).abs() < 1.0e-2);
        // Прежняя схема порта (far из габаритов уровня) дала бы ДРУГОЕ число на большой карте —
        // теперь far может прийти только из файла.
        assert!((half_extent(1200.0) - 2.0 * half_extent(600.0)).abs() < 1.0e-3);
    }

    #[test]
    fn a_none_cell_and_a_missing_row_both_resolve_to_none() {
        assert_eq!(
            environment_shader_name(LEVELS_TXT_FIXTURE, "suburbia"),
            None
        );
        assert_eq!(
            environment_shader_name(LEVELS_TXT_FIXTURE, "suburbia_night"),
            None
        );
    }

    #[test]
    fn empty_or_headerless_text_resolves_to_none_rather_than_panicking() {
        assert_eq!(environment_shader_name("", "h_house"), None);
        assert_eq!(environment_shader_name("just one line\n", "h_house"), None);
    }

    #[test]
    fn skybox_pieces_produces_six_inward_facing_quads_around_the_center() {
        let pieces = skybox_pieces([1.0, 2.0, 3.0], 10.0);
        assert_eq!(pieces.len(), 6);
        for piece in &pieces {
            assert_eq!(piece.positions.len(), 4);
            assert_eq!(piece.normals.len(), 4);
            assert_eq!(piece.tex_coords.len(), 4);
            assert_eq!(piece.indices, vec![0, 1, 2, 0, 2, 3]);
            assert!(piece.lightmap_uv.is_empty());
            assert_eq!(piece.material_name.as_deref(), Some(piece.name.as_str()));
            assert!(piece.name.starts_with("env/"));
            for position in &piece.positions {
                assert!(position.0.iter().all(|value| value.is_finite()));
            }
        }
        let names: std::collections::BTreeSet<&str> =
            pieces.iter().map(|piece| piece.name.as_str()).collect();
        assert_eq!(
            names,
            std::collections::BTreeSet::from([
                "env/front",
                "env/back",
                "env/left",
                "env/right",
                "env/up",
                "env/down"
            ])
        );
    }

    fn piece_by_suffix<'a>(pieces: &'a [RenderPiece], suffix: &str) -> &'a RenderPiece {
        pieces
            .iter()
            .find(|piece| piece.name == format!("env/{suffix}"))
            .unwrap_or_else(|| panic!("no env/{suffix} piece"))
    }

    /// The bug this fix targets: the port's four side faces (`front`/`back`/`left`/`right`) must
    /// all share the SAME "up" reference (world `+Z`), so the horizon reads level and continuous
    /// across every one of them -- not rotated or mirrored relative to its neighbours (the manual
    /// play-test capture's "some faces are rotated or flipped" observation).
    #[test]
    fn all_four_side_faces_share_a_level_horizon() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 5.0);
        for suffix in ["front", "back", "left", "right"] {
            let piece = piece_by_suffix(&pieces, suffix);
            // Corner order is (u,v) = (0,0),(1,0),(1,1),(0,1): indices 0/1 are the top edge
            // (v=0), indices 2/3 are the bottom edge (v=1).
            for &top in &[0, 1] {
                assert_eq!(
                    piece.positions[top].0[2], 5.0,
                    "{suffix}: top-edge corner {top} is not at the shared horizon height"
                );
            }
            for &bottom in &[2, 3] {
                assert_eq!(
                    piece.positions[bottom].0[2], -5.0,
                    "{suffix}: bottom-edge corner {bottom} is not at the shared floor height"
                );
            }
        }
    }

    /// Pins the mapping recovered from the original with a disassembler ([`Face`]'s doc comment:
    /// positions from `sub_413E40` @ `0x413E40`, UV table from `sub_4133C0` @ `0x70BF28`). Every
    /// generated corner must satisfy the original's own formula for its face, which is what fixes
    /// the port's 90-degree-rotated panorama and its wrongly-oriented poles. Written as the
    /// formula rather than as corner indices so a change to the corner ORDER cannot quietly
    /// satisfy it while moving the image.
    #[test]
    fn every_face_reproduces_the_originals_uv_table() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 1.0);
        // (suffix, expected u, expected v) as functions of the corner's world position.
        type UvRule = (&'static str, fn([f32; 3]) -> f32, fn([f32; 3]) -> f32);
        let table: [UvRule; 6] = [
            ("down", |p| (1.0 + p[0]) / 2.0, |p| (1.0 - p[1]) / 2.0),
            ("up", |p| (1.0 + p[1]) / 2.0, |p| (1.0 - p[0]) / 2.0),
            ("right", |p| (1.0 + p[0]) / 2.0, |p| (1.0 - p[2]) / 2.0),
            ("left", |p| (1.0 - p[0]) / 2.0, |p| (1.0 - p[2]) / 2.0),
            ("front", |p| (1.0 - p[1]) / 2.0, |p| (1.0 - p[2]) / 2.0),
            ("back", |p| (1.0 + p[1]) / 2.0, |p| (1.0 - p[2]) / 2.0),
        ];
        for (suffix, expect_u, expect_v) in table {
            let piece = piece_by_suffix(&pieces, suffix);
            for (corner, position) in piece.positions.iter().enumerate() {
                let uv = piece.tex_coords[corner].0;
                assert_eq!(
                    (uv[0], uv[1]),
                    (expect_u(position.0), expect_v(position.0)),
                    "env/{suffix} corner {corner} at {:?} does not match the original's UV table",
                    position.0
                );
            }
        }
    }

    /// Geometric seam continuity, stated the only way that survives the poles being rotated
    /// against the sides: two faces that share a physical cube edge must produce the SAME pair of
    /// endpoints for it. Comparing corner indices instead (as this test's earlier version did)
    /// encodes an assumption the original turns out not to hold -- `up` is turned 90 degrees
    /// against `front` -- while the cube itself is still gapless.
    #[test]
    fn adjacent_faces_share_their_cube_edge_without_a_gap() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 5.0);
        let edge_points = |suffix: &str, other: &Face| -> Vec<[i32; 3]> {
            let piece = piece_by_suffix(&pieces, suffix);
            let mut shared: Vec<[i32; 3]> = piece
                .positions
                .iter()
                .filter(|position| {
                    // A corner lies on the neighbour's plane when it is at the extreme along the
                    // neighbour's outward normal.
                    (0..3)
                        .map(|axis| position.0[axis] * other.view[axis])
                        .sum::<f32>()
                        > 4.9
                })
                .map(|position| {
                    [
                        position.0[0] as i32,
                        position.0[1] as i32,
                        position.0[2] as i32,
                    ]
                })
                .collect();
            shared.sort();
            shared
        };
        // Every ordered pair of non-opposite faces shares exactly one edge, i.e. two corners.
        for a in FACES.iter() {
            for b in FACES.iter() {
                let opposite: f32 = (0..3).map(|axis| a.view[axis] * b.view[axis]).sum();
                if opposite.abs() > 0.5 {
                    continue;
                }
                let from_a = edge_points(a.suffix, b);
                let from_b = edge_points(b.suffix, a);
                assert_eq!(from_a.len(), 2, "env/{} vs env/{}", a.suffix, b.suffix);
                assert_eq!(
                    from_a, from_b,
                    "env/{} and env/{} do not meet on the same cube edge",
                    a.suffix, b.suffix
                );
            }
        }
    }

    #[test]
    fn load_environment_shader_adds_nolightmap_only_when_absent() {
        // Review finding: this test used to re-implement `load_environment_shader`'s
        // directive-injection loop inline against a hand-built `ShaderFile`, so it could not fail
        // if the real function regressed. Exercise the real function end to end instead, through a
        // real `Assets` overlay carrying exactly the shader text it reads.
        let environment = "shaders.sys/environment_new/fixture_test";
        let fixture = ShaderFixture::new(
            environment,
            "env/front { cull back { clampmap textures.sys/env/front.tga } }\n\
             already_flagged { surfaceParam nolightmap { clampmap textures.sys/env/x.tga } }\n",
        );
        let assets = Assets::new(fixture.base.clone());
        let shader = load_environment_shader(&assets, environment).expect("fixture shader loads");

        let front = shader.definition("env/front").unwrap();
        assert_eq!(
            front
                .directives
                .iter()
                .filter(|directive| is_nolightmap_directive(directive))
                .count(),
            1
        );
        let already_flagged = shader.definition("already_flagged").unwrap();
        assert_eq!(
            already_flagged
                .directives
                .iter()
                .filter(|directive| is_nolightmap_directive(directive))
                .count(),
            1,
            "an existing nolightmap flag must not be duplicated"
        );
    }
}
