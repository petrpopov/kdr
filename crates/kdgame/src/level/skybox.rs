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
//! `LongShot`'s own vtable has exactly one virtual (the destructor) -- its face objects have no
//! per-frame behavior of their own to recover; whatever positions/recenters them each frame is
//! generic per-frame game code the bounded recon pass could not isolate (`SimpleTexturedObject`'s
//! shared vtable alone has 24 unrelated call sites across the binary). **The camera-centering,
//! exact extent, and depth-write behavior implemented below are therefore this port's own
//! self-consistent reconstruction of the "classic distant skybox" convention, not a recovered
//! original render path** -- see `oracle/KNOWN_DIVERGENCES.md`.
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
/// **DOCUMENTED RECONSTRUCTION, not a recon fact:** recon (`MULTIPASS-AND-SKY.md` Q4, this
/// module's own doc comment) confirms the six material names and that they form a cube, but
/// nothing pins which world axis the original authoring tool meant by "front"/"left"/etc., or
/// which way each face's image is oriented. `view` is assigned by analogy to the port's own
/// camera axes (`camera.rs`: `+Y` is forward at yaw zero, `+Z` is up). `right`/`up` are not
/// arbitrary given that choice, though: they are exactly the (`Camera::right`, camera "up") basis
/// `camera.rs` itself would compute for a virtual camera looking along `view` --
/// `right = view × WORLD_UP`, `up = right × view` -- taken in the limit for the two faces (`up`,
/// `down`) where `view` is parallel to `WORLD_UP` and that formula degenerates (approached along
/// the `yaw = 0` meridian, both poles' limit is `right = +X`, matching camera.rs's own `right()`
/// approaching either pole from inside its valid pitch range). Concretely this guarantees: all
/// four side faces share the SAME `up` (`+Z`, world up), so the horizon is level and continuous
/// across `front`/`right`/`back`/`left` with no face rotated relative to its neighbours; and each
/// pair of adjacent faces meets at their shared cube edge with the SAME physical point at the same
/// parameter value on both sides (no mirroring across seams) -- see `face_piece`'s corner mapping
/// and this module's tests for the seam-continuity check. This is what fixes the previously
/// scrambled/rotated/mirrored faces and the "room, not distant environment" framing (the
/// unconditional `(u_axis, v_axis)` pick keyed only by the main axis, independent of `sign`, used
/// to mirror every negative-sign face against its positive-sign counterpart).
struct Face {
    suffix: &'static str,
    view: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
}

const FACES: [Face; 6] = [
    Face {
        suffix: "front",
        view: [0.0, 1.0, 0.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "back",
        view: [0.0, -1.0, 0.0],
        right: [-1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "right",
        view: [1.0, 0.0, 0.0],
        right: [0.0, -1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "left",
        view: [-1.0, 0.0, 0.0],
        right: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    Face {
        suffix: "up",
        view: [0.0, 0.0, 1.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, -1.0, 0.0],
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

    /// Seam continuity between two side faces that share a physical cube edge: `front`'s right
    /// edge (`u=1`) must land on the exact same world points as `right`'s left edge (`u=0`), at
    /// matching `v`, with no mirroring (the play-test's "seams do not join" observation).
    #[test]
    fn front_and_right_faces_meet_at_a_shared_seam_without_mirroring() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 5.0);
        let front = piece_by_suffix(&pieces, "front");
        let right = piece_by_suffix(&pieces, "right");
        // front corner 1 = (u=1,v=0); right corner 0 = (u=0,v=0) -- same shared point.
        assert_eq!(front.positions[1].0, right.positions[0].0);
        // front corner 2 = (u=1,v=1); right corner 3 = (u=0,v=1) -- same shared point.
        assert_eq!(front.positions[2].0, right.positions[3].0);
    }

    /// Seam continuity across the top of the cube: `front`'s top edge (`v=0`) must land on the
    /// exact same world points as `up`'s bottom edge (`v=1`), at matching `u`.
    #[test]
    fn front_and_up_faces_meet_at_a_shared_seam_without_mirroring() {
        let pieces = skybox_pieces([0.0, 0.0, 0.0], 5.0);
        let front = piece_by_suffix(&pieces, "front");
        let up = piece_by_suffix(&pieces, "up");
        // front corner 0 = (u=0,v=0); up corner 3 = (u=0,v=1) -- same shared point.
        assert_eq!(front.positions[0].0, up.positions[3].0);
        // front corner 1 = (u=1,v=0); up corner 2 = (u=1,v=1) -- same shared point.
        assert_eq!(front.positions[1].0, up.positions[2].0);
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
