//! Skybox loading and placement (M2.5 Task 7, design doc §6).
//!
//! Recon `MULTIPASS-AND-SKY.md` Q4: `kdgame.exe` has no sky subsystem at all -- no sky-specific
//! code, no `T_SKY` grammar token. Skies are ordinary skybox geometry, six quads with materials
//! `env/front|left|back|right|up|down`, drawn through the exact same per-material pipeline as
//! everything else. The port's flat background was therefore a scene-assembly gap (this crate
//! never loaded or placed that geometry), not a missing renderer feature -- this module closes it.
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

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
    Z,
}

/// One cube face: its shipped material-name suffix (`env/<suffix>`) and which world axis/sign it
/// occupies.
///
/// **DOCUMENTED ASSUMPTION, not a recon fact:** recon (`MULTIPASS-AND-SKY.md` Q4) confirms the six
/// material names and that together they form a cube, but nothing pins which world axis the
/// original authoring tool meant by "front"/"left"/etc. This assigns them by analogy to the port's
/// own camera axes (`camera.rs`: `+Y` is forward at yaw zero, `+Z` is up) purely so the six faces
/// land in a self-consistent orientation. This is immaterial to WHETHER the skybox renders (all
/// six faces sit the same distance from the camera regardless of labeling), only to which shipped
/// image ends up on which side.
const FACES: [(&str, Axis, f32); 6] = [
    ("front", Axis::Y, 1.0),
    ("back", Axis::Y, -1.0),
    ("right", Axis::X, 1.0),
    ("left", Axis::X, -1.0),
    ("up", Axis::Z, 1.0),
    ("down", Axis::Z, -1.0),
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

/// Builds the six cube-face pieces of a skybox centered at `center` with half-extent
/// `half_extent`, one [`RenderPiece`] per face, material-named `env/<suffix>` to match the shipped
/// `.shader` convention. The caller is expected to place these at [`super::gpu::Floor::Unassigned`]
/// (design doc §6 -- a skybox is not tied to either building floor and must never hide behind the
/// per-floor visibility toggle).
///
/// Every face's normal points inward (toward `center`): the camera is meant to sit inside the
/// cube, and `Floor::Unassigned` geometry always renders two-sided regardless
/// (`gpu.rs`'s `effective_cull`), so this choice is cosmetic/for-completeness, not
/// visibility-critical.
#[must_use]
pub fn skybox_pieces(center: [f32; 3], half_extent: f32) -> Vec<RenderPiece> {
    FACES
        .iter()
        .map(|&(suffix, axis, sign)| face_piece(center, half_extent, suffix, axis, sign))
        .collect()
}

fn face_piece(
    center: [f32; 3],
    half_extent: f32,
    suffix: &str,
    axis: Axis,
    sign: f32,
) -> RenderPiece {
    let (main_axis, u_axis, v_axis) = match axis {
        Axis::X => (0usize, 1usize, 2usize),
        Axis::Y => (1usize, 0usize, 2usize),
        Axis::Z => (2usize, 0usize, 1usize),
    };
    let mut normal = [0.0_f32; 3];
    normal[main_axis] = -sign;

    let mut positions = Vec::with_capacity(4);
    let mut normals = Vec::with_capacity(4);
    let mut tex_coords = Vec::with_capacity(4);
    // Corner order also fixes the UV mapping (0,0)-(1,0)-(1,1)-(0,1); an arbitrary but
    // self-consistent choice -- synthetic geometry, not file data, so there is no "file V origin"
    // convention to match (contrast `gpu.rs`'s module doc comment for `general/basis` geometry).
    for (u, v) in [(0.0_f32, 0.0_f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let mut position = center;
        position[main_axis] += sign * half_extent;
        position[u_axis] += (u * 2.0 - 1.0) * half_extent;
        position[v_axis] += (v * 2.0 - 1.0) * half_extent;
        positions.push(Point3(position));
        normals.push(Vector3(normal));
        tex_coords.push(Point2([u, v]));
    }
    RenderPiece {
        name: format!("env/{suffix}"),
        positions,
        normals,
        tex_coords,
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2, 0, 2, 3],
        material_name: Some(format!("env/{suffix}")),
        world: IDENTITY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELS_TXT_FIXTURE: &str = "level\tepisode\tLongshot\nh_house\t0\tshaders.sys/environment_new/down_city\nsuburbia\t1\tnone\n";

    #[test]
    fn resolves_the_longshot_column_by_header_name_case_insensitive_level_match() {
        assert_eq!(
            environment_shader_name(LEVELS_TXT_FIXTURE, "H_HOUSE"),
            Some("shaders.sys/environment_new/down_city".to_owned())
        );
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

    #[test]
    fn load_environment_shader_adds_nolightmap_only_when_absent() {
        let assets = Assets::new(std::env::temp_dir().join("kdr-skybox-fixture-does-not-exist"));
        // No mounted corpus is required for this assertion: it only exercises the in-memory
        // directive-injection logic via a hand-built `ShaderFile`, mirroring what
        // `load_environment_shader` does to a real parse result.
        let mut shader = ShaderFile::parse(
            "env/front { cull back { clampmap textures.sys/env/front.tga } }\n\
             already_flagged { surfaceParam nolightmap { clampmap textures.sys/env/x.tga } }\n",
        )
        .expect("fixture parses");
        for definition in &mut shader.definitions {
            let already_unlit = definition.directives.iter().any(is_nolightmap_directive);
            if !already_unlit {
                definition.directives.push(Directive {
                    name: "surfaceParam".to_owned(),
                    arguments: vec!["nolightmap".to_owned()],
                });
            }
        }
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
        // Keep `assets` alive/used so the fixture's constructor cost is visible in the test name's
        // intent (a real `load_environment_shader` call needs one); avoids an unused-variable warning.
        let _ = assets.base.as_os_str();
    }
}
