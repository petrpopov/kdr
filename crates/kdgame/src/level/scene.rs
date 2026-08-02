//! CPU-first level loading and the direct-wgpu game scene.

use super::assets::{AssetError, DecodedTexture};
use super::basis::{BasisFace, BasisGeometry};
use super::camera::{Camera, CameraInput, CameraPose};
use super::document::{LevelDocument, LevelError};
use super::effect_table::EffectTable;
use super::gpu::{
    CharacterKindInput, CharacterKindMaterialInput, Floor, FloorVisibility, GpuError, GpuLevel,
    GridLayerMaterial, GridMaterials, HaloMaterial, ParticleMaterial, PlacedCharacterInstance,
    PlacedParticles, PreparedLevel, ShadowMaterial, StageInput, StageTextureInput,
};
use super::grid_pass::GridOverlayLayers;
use super::halo::{HaloCollection, HaloInstance};
use super::particles::ParticleSystem;
use super::shader::{
    MaterialState, RenderStage, ShaderDef, ShaderError, ShaderFile, StageTexture, TcGen,
};
use super::skybox;
use super::trace::{LevelTrace, LevelTraceError};
use crate::core::config::SystemConfig;
use crate::logic::grid::Grid;
use crate::logic::hex::SealedGrid;
use crate::logic::hold;
use crate::logic::item_sets::ItemSets;
use crate::logic::items::ItemTables;
use crate::logic::levels::LevelTable;
use crate::logic::path::PassField;
use crate::logic::people::PeopleTables;
use crate::logic::rng::Lehmer;
use crate::logic::spawn::{load_spawn_table, Section};
use crate::logic::spawn_runtime::{populate_into, Occupancy, PlacedCharacter};
use crate::logic::squad::{self, Squad};
use crate::logic::transitions::{resolve_exit, CrossingPoints, ExitOutcome};
use crate::model::pose::Clip;
use crate::model::skel::Skel;
use crate::model::skin_mesh::{
    clip_logical_path, skin_logical_path, vehicle_clip_logical_path, vehicle_skin_logical_path,
    SkinMesh,
};
use crate::model::skn2::Skin;
use crate::model::species::{Action, Species, Stance, VehicleAnim, WeaponClass};
use crate::shell::scenes::MenuScene;
use crate::shell::Assets;
use skin_ui::raster::Canvas;
use skin_ui::scene::{
    CursorMode, GpuFrame, GpuScene, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent,
    UiWheelDelta,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use vis::algebra::{Matrix3, Point2, Point3, Vector3};
use vis_mesh::geometry::{mat_mul, obb_from_points, obb_transform, obb_union, Obb3};
use vis_mesh::{RenderMesh, RenderPiece};
use winit::keyboard::KeyCode;

/// A contextual failure while constructing CPU-only data for a level scene.
#[derive(Debug)]
pub enum GameLoadError {
    Asset(AssetError),
    Document(LevelError),
    Shader {
        level: String,
        source: ShaderError,
    },
    Prepare(GpuError),
    Trace(LevelTraceError),
    /// A `general/basis` section with more vertices than a `u16` index can address. No shipped map
    /// comes close (33500 is the corpus maximum), so this guards modded data rather than truncating.
    BasisTooManyVertices {
        vertices: usize,
    },
}

impl fmt::Display for GameLoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Asset(error) => error.fmt(formatter),
            Self::Document(error) => error.fmt(formatter),
            Self::Shader { level, source } => {
                write!(formatter, "level {level:?} shader parse failed: {source}")
            }
            Self::Prepare(error) => write!(formatter, "level render preparation failed: {error}"),
            Self::Trace(error) => write!(formatter, "level trace construction failed: {error}"),
            Self::BasisTooManyVertices { vertices } => write!(
                formatter,
                "general/basis has {vertices} vertices, beyond the {} a u16 index can address",
                u16::MAX
            ),
        }
    }
}

impl std::error::Error for GameLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Asset(error) => Some(error),
            Self::Document(error) => Some(error),
            Self::Shader { source, .. } => Some(source),
            Self::Prepare(error) => Some(error),
            Self::Trace(error) => Some(error),
            Self::BasisTooManyVertices { .. } => None,
        }
    }
}

#[derive(Default)]
struct PressedKeys {
    forward: bool,
    backward: bool,
    left: bool,
    right: bool,
    up: bool,
    down: bool,
}

impl PressedKeys {
    fn input(&self) -> CameraInput {
        CameraInput {
            forward: self.forward,
            backward: self.backward,
            left: self.left,
            right: self.right,
            up: self.up,
            down: self.down,
        }
    }

    fn set(&mut self, code: KeyCode, pressed: bool) {
        match code {
            KeyCode::KeyW => self.forward = pressed,
            KeyCode::KeyS => self.backward = pressed,
            KeyCode::KeyA => self.left = pressed,
            KeyCode::KeyD => self.right = pressed,
            KeyCode::KeyE => self.up = pressed,
            KeyCode::KeyQ => self.down = pressed,
            _ => {}
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Maps the number-row keys `1`..`8` to an `exit_N` slot (1-based, matching `LevelEntry::exits`'s
/// own indexing). `levels.txt` never uses more than [`crate::logic::levels::SLOTS`] slots, so `9`
/// and `0` are deliberately left unbound rather than wrapping onto an existing one.
fn digit_exit_slot(code: KeyCode) -> Option<u8> {
    match code {
        KeyCode::Digit1 => Some(1),
        KeyCode::Digit2 => Some(2),
        KeyCode::Digit3 => Some(3),
        KeyCode::Digit4 => Some(4),
        KeyCode::Digit5 => Some(5),
        KeyCode::Digit6 => Some(6),
        KeyCode::Digit7 => Some(7),
        KeyCode::Digit8 => Some(8),
        _ => None,
    }
}

/// Static-level inspection scene. Loading is CPU-only; [`GpuLevel`] is created only by `render`.
pub struct GameScene {
    assets: Rc<Assets>,
    level_name: String,
    prepared: PreparedLevel,
    camera: Camera,
    pressed: PressedKeys,
    captured: bool,
    gpu: Option<GpuLevel>,
    gpu_error: Option<String>,
    load_trace: LevelTrace,
    /// M2.4: which floors render, cycled by `KeyF`. Defaults to every floor visible.
    floor_visibility: FloorVisibility,
    /// M2.6: the level's own animation clock, in seconds (recon `ANIMATION-AND-COLOR.md`'s
    /// `dword_70D960` -- a monotonically increasing wall-clock accumulator). Advanced by real
    /// elapsed time in `tick`; [`Self::set_clock_seconds`] lets a test/capture pin it to an exact
    /// value instead, so animation stays deterministic wherever determinism is required.
    clock_seconds: f32,
    /// `system.video.gamma`, already clamped (`VideoConfig::gamma`) -- the present/blit pass's
    /// whole-frame tone-curve exponent (recon `LIGHTING-AND-GAMMA.md` Q2). Read once at load time,
    /// the same way `lightmaps_enabled` above is; [`Self::set_gamma`] lets a capture/test override
    /// it, matching the pattern [`Self::set_clock_seconds`] already established.
    gamma: f32,
    /// `-phase N` (`LaunchOptions::phase`). M4.6: this now DOES drive behaviour -- it selects which
    /// phase-tagged `Scripts/Spawn/<level>.txt` entries join the level-load population (see
    /// [`load_population`]) -- but the stored value itself is unchanged from M3: `None` when no
    /// `-phase` flag was given (population then defaults to phase `0`, see [`load_population`]'s
    /// call site), `Some(n)` otherwise.
    campaign_phase: Option<u32>,
    /// The level's `.grid`, parsed once at load time and kept around so [`Self::aim_camera_at_entry`]
    /// (`-entry N`) never has to re-read and re-parse the same file a second time. `None` when the
    /// level ships no `.grid` at all, or it fails to parse -- [`Self::grid_diagnostic`] carries why.
    grid: Option<Grid>,
    /// [`Self::grid`], SEALED ([`SealedGrid::seal`]) once at load time and kept alongside it,
    /// rather than re-derived on demand -- [`Self::grid_overlay_layers`] is the only consumer today,
    /// but its own doc used to build a fresh [`SealedGrid`] (a real allocation: a full
    /// `Vec<Hex>`/`Vec<HexProperty>` clone, `~390 KB` on `h_house`) on EVERY call, which was fine
    /// while nothing called it more than once per level load. A review ahead of M5.4 (which will
    /// call the equivalent of this on every cursor move) flagged that as a trap waiting for a
    /// caller that assumes "cheap" from the doc alone; sealing once here removes the trap
    /// structurally instead of relying on every future caller reading the fine print. `None`
    /// exactly when [`Self::grid`] is.
    sealed_grid: Option<SealedGrid>,
    /// Why [`Self::grid`] is `None`, for [`Self::aim_camera_at_entry`] to report; `None` alongside a
    /// present [`Self::grid`].
    grid_diagnostic: Option<String>,
    /// The player's squad (`crate::logic::squad`). Formed from this level's OWN `team == "player"`
    /// spawn-table rows when this load carried none in (in practice the first level of a run, but
    /// see that module's doc for why this is a structural distinction, not a level-name check);
    /// otherwise the SAME [`Squad`] the caller arrived with, unchanged -- see
    /// [`Self::go_through_exit`] and [`load_population`]'s own doc for exactly where each case
    /// applies.
    squad: Squad,
    /// M5.3: every body [`load_population`] placed this load, reduced to just `hex`/`team`/
    /// `section` ([`PopulationPlacement`]) -- a SLIM projection rather than the single
    /// `Option<usize>` (one squad member's anchor hex) an earlier revision of this field carried,
    /// because M5.4 (click-to-select any body, not just "the" squad anchor) needs to look up an
    /// arbitrary placement by hex, and `PlacedCharacterInstance` itself keeps neither `hex` nor
    /// `team` (`level/gpu.rs`'s own doc on that type) -- so if this module doesn't retain the
    /// mapping here, at population-build time, nothing else in the loaded scene can recover it
    /// later. [`Self::squad_anchor_hex`] is the M5.3 debug overlay's own narrow read of this list;
    /// a future selection feature reads the same list by a different rule instead of `load_population`
    /// growing a second bespoke return field for it.
    population_placements: Vec<PopulationPlacement>,
    /// M5.3: `KeyG` toggle for the tactical hex overlay debug layers (`level/grid_pass.rs`).
    grid_overlay_visible: bool,
    /// M5.3: the overlay's four layers, cached and keyed by [`GridOverlayKey`] so a frame where
    /// nothing the key covers has changed neither re-runs [`Self::grid_overlay_layers`]'s wave
    /// flood nor re-uploads anything to the GPU (`GridPass::update`'s own content-equality check
    /// handles the upload half; this field is what avoids recomputing the CPU side at all).
    grid_overlay: Option<(GridOverlayKey, GridOverlayLayers)>,
    /// M5.3: `true` whenever [`Self::render`] has not yet pushed the CURRENT desired overlay
    /// content (`Self::grid_overlay_visible`'s value combined with whatever
    /// [`Self::grid_overlay`] holds) to [`GpuLevel::set_grid_overlay`] -- set on every event that
    /// could change what should be drawn (`KeyG`, a cache-key miss), cleared once `render` acts on
    /// it. Exists so the GameScene <-> GpuLevel boundary has an explicit "there is new content
    /// waiting" signal instead of `render` re-pushing unconditionally every frame (harmless today,
    /// since `GridPass::update` already no-ops on unchanged content, but the review that asked for
    /// this wanted the CONTRACT itself spelled out as a field, not just as an accidentally-cheap
    /// no-op two layers down).
    grid_overlay_dirty: bool,
}

/// M5.3: one body [`load_population`] placed, reduced to what a debug overlay or a future
/// selection feature (M5.4) needs to look it up by hex or filter it by team/section -- see
/// [`GameScene::population_placements`]'s own doc for why this exists as its own slim type instead
/// of either a single `Option<usize>` or the full [`PlacedCharacter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopulationPlacement {
    /// Index into the level's [`Grid::hexes`].
    pub hex: usize,
    pub team: String,
    pub section: Section,
}

/// M5.3: what [`GameScene::grid_overlay`]'s cache is keyed by -- recomputing
/// [`GameScene::grid_overlay_layers`] (a wave flood over the whole grid) is only necessary when
/// one of these inputs actually changes, not on every render call while the overlay is visible.
/// Deliberately a named struct with room to grow rather than a bare `Option<usize>`: M5.4 adds a
/// cursor-driven route target, M5.5 replaces [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] with a real
/// move budget that can change turn to turn -- both are meant to become a new field HERE, so a
/// cache-invalidation gap is a compile-time "field added, key comparison already covers it" fact
/// rather than a call site someone has to remember to update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GridOverlayKey {
    /// [`GameScene::squad_anchor_hex`] at the time [`GameScene::grid_overlay`] was last computed.
    anchor: Option<usize>,
    // TODO(M5.4): `cursor: Option<usize>` once mouse-picking selects a route target for `path`.
    // TODO(M5.5): `limit: u32` once a real per-turn move budget replaces the fixed
    // `GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES` this module still uses for `front`.
}

/// M5.3: a fixed placeholder move budget for the debug `front_grid`/`path_grid` layers, in hexes.
///
/// `TODO(M5.5)`: replace with the real per-turn move budget once movement points exist --
/// `MP / MP_per_hex`, per `crate::logic::path`'s own module doc (the flood itself is never
/// bounded; only this LIMIT, fed to [`PassField::border`], decides how far the zone-of-reach edge
/// extends). Chosen purely to make `front_grid` visible on a typical level without covering the
/// whole map -- not a measured value.
const GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES: u32 = 6;

/// A squad carried into a load from a previous level, instead of [`Squad::form`]ing a fresh one out
/// of this level's own spawn table (see [`GameScene::squad`]'s own doc for how the two cases are
/// told apart). `landing_point` is the destination's own crossing-point slot the squad should
/// appear on ([`crate::logic::transitions::Crossing::point`]); `None` when the crossing declares no
/// arrival point at all (`transitions::arrival` returning `None` for the shipped one-way stubs) --
/// [`squad::land`]'s own whole-grid-centroid fallback applies then, rather than losing the squad
/// over an unresolvable landing spot.
struct IncomingSquad {
    squad: Squad,
    landing_point: Option<u8>,
}

struct StaticAssembly {
    prepared: PreparedLevel,
    diagnostics: BTreeSet<String>,
    material_count: usize,
    fallback_count: usize,
    triangle_count: usize,
    /// How many pieces took M2.1's folded single-stage fast path vs. the M2.5 general multipass
    /// path (design doc §3), for the load summary -- not a diagnostic, since neither is a fault.
    folded_count: usize,
    general_multipass_count: usize,
}

impl GameScene {
    /// Reads and validates the data-selected start level without inventing a fallback map.
    pub fn start_level(assets: &Assets) -> Result<String, AssetError> {
        assets.start_level()
    }

    /// Loads a complete level document and render preparation without touching a wgpu device.
    /// Population resolves as if no `-phase` flag had been given -- see [`Self::load_with_phase`].
    pub fn load(assets: Rc<Assets>, level_name: &str) -> Result<Self, GameLoadError> {
        Self::load_with_phase(assets, level_name, None)
    }

    /// [`Self::load`] plus the campaign phase the level's population should resolve against
    /// (`crate::core::cli::LaunchOptions::phase`) -- `None` behaves exactly like [`Self::load`]
    /// always did (population then defaults to phase `0`, [`load_population`]'s own doc).
    pub fn load_with_phase(
        assets: Rc<Assets>,
        level_name: &str,
        phase: Option<u32>,
    ) -> Result<Self, GameLoadError> {
        let level_bytes = assets
            .level_bytes(level_name)
            .map_err(GameLoadError::Asset)?;
        Self::load_from_bytes_with_phase(assets, level_name, &level_bytes, phase)
    }

    /// Builds CPU-only scene data from caller-supplied level bytes. Shader and texture
    /// resources still resolve through `assets`; this permits corpus callers to validate
    /// a specific mounted map file without a same-name asset reread. Population resolves as if no
    /// `-phase` flag had been given -- see [`Self::load_from_bytes_with_phase`].
    pub fn load_from_bytes(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_phase(assets, level_name, level_bytes, None)
    }

    /// [`Self::load_from_bytes`] plus the campaign phase override -- see [`Self::load_with_phase`].
    pub fn load_from_bytes_with_phase(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        phase: Option<u32>,
    ) -> Result<Self, GameLoadError> {
        let mut load_trace = LevelTrace::default();
        Self::load_from_bytes_with_trace_and_phase(
            assets,
            level_name,
            level_bytes,
            &mut load_trace,
            phase,
        )
    }

    /// Builds CPU-only scene data and records the original-relative progress phases at the points
    /// this loader reaches them.  Deferred M2 sections deliberately complete immediately.
    /// Population resolves as if no `-phase` flag had been given -- see
    /// [`Self::load_from_bytes_with_trace_and_phase`].
    pub fn load_from_bytes_with_trace(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_trace_and_phase(
            assets,
            level_name,
            level_bytes,
            load_trace,
            None,
        )
    }

    /// [`Self::load_from_bytes_with_trace`] plus the campaign phase override -- the phase used to
    /// resolve [`load_population`]'s SECOND spawn pass (module doc: the first pass always runs at
    /// the level-load sentinel `phase == -1`, regardless of this argument). `None` behaves exactly
    /// like the pre-M4.6 loader always did: population resolves against phase `0`.
    ///
    /// No squad is ever carried in through this entry point -- [`Self::squad`] always forms fresh
    /// from THIS level's own spawn table (see that field's own doc). Only
    /// [`Self::go_through_exit`] ever constructs an [`IncomingSquad`], through the private
    /// [`Self::load_from_bytes_with_trace_and_phase_and_incoming`] this delegates to with `None`.
    pub fn load_from_bytes_with_trace_and_phase(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
        phase: Option<u32>,
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            level_name,
            level_bytes,
            load_trace,
            phase,
            None,
        )
    }

    /// Reads `level_name`'s bytes off `assets` and loads it as the destination of a real level
    /// transition (`Self::go_through_exit`'s `ExitOutcome::Arrives` arm): the ONLY caller that ever
    /// constructs an [`IncomingSquad`], and therefore the only path where [`Self::squad`] carries
    /// through unchanged instead of being formed fresh (see that field's own doc).
    fn load_arriving(
        assets: Rc<Assets>,
        level_name: &str,
        incoming: IncomingSquad,
    ) -> Result<Self, GameLoadError> {
        let level_bytes = assets
            .level_bytes(level_name)
            .map_err(GameLoadError::Asset)?;
        let mut load_trace = LevelTrace::default();
        Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            level_name,
            &level_bytes,
            &mut load_trace,
            None,
            Some(incoming),
        )
    }

    /// [`Self::load_from_bytes_with_trace_and_phase`]'s real body, plus the squad-carry-over
    /// argument neither it nor any other public loader ever supplies (they all pass `None`,
    /// preserving their exact pre-existing behavior) -- only [`Self::load_arriving`] passes `Some`.
    fn load_from_bytes_with_trace_and_phase_and_incoming(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
        phase: Option<u32>,
        incoming: Option<IncomingSquad>,
    ) -> Result<Self, GameLoadError> {
        load_trace
            .level_enter(level_name)
            .map_err(GameLoadError::Trace)?;
        load_trace
            .stage("ld_loadlevel")
            .map_err(GameLoadError::Trace)?;
        let document =
            LevelDocument::parse(level_name, level_bytes).map_err(GameLoadError::Document)?;
        let mut diagnostics = BTreeSet::new();
        let shader = load_level_shader_or_fallback(&assets, level_name, &mut diagnostics)?;
        load_trace
            .stage("ld_loadlevelgeom")
            .map_err(GameLoadError::Trace)?;
        // Render from `general/basis` — the stream the original itself renders — and fall back to
        // the MASCEV04 floor repositories only for a document that declares no such section. The
        // repositories keep decoding either way: they still feed tracing and the corpus gate.
        let (geometry_source, pieces, bounds) = match document.basis.as_ref() {
            Some(basis) => {
                // `general/basis` supersedes the floor-basis repositories, but NOT the placed
                // objects: the original loads those from a separate section (step 13) and draws
                // them on top of the world geometry.
                let objects = project_placed_objects(&document);
                let bounds = objects.iter().fold(basis_bounds(basis), |bounds, render| {
                    obb_union(&bounds, &render.bounds)
                });
                let mut pieces = project_basis_geometry(basis)?;
                // Placed objects carry no `general/basis` floor tag at all, so they get an explicit
                // `Unassigned` floor (M2.4) rather than a silent default -- they stay visible no
                // matter which floor(s) the level scene's toggle selects.
                pieces.extend(
                    objects
                        .into_iter()
                        .flat_map(|render| render.pieces)
                        .map(|piece| (piece, Floor::Unassigned)),
                );
                ("general/basis", pieces, bounds)
            }
            None => {
                let renders = project_static_and_placed_meshes(&document);
                let bounds = renders.iter().fold(Obb3::empty(), |bounds, render| {
                    obb_union(&bounds, &render.bounds)
                });
                // This fallback path carries no floor classification of its own (see
                // `project_basis_geometry`'s doc comment); its geometry is `Unassigned` too, so it
                // stays visible under every `FloorVisibility` setting.
                let pieces = renders
                    .into_iter()
                    .flat_map(|render| render.pieces)
                    .map(|piece| (piece, Floor::Unassigned))
                    .collect();
                ("transient/floors", pieces, bounds)
            }
        };
        // system.video.lightmaps (default 1, sub_4908A0) gates the atlas exactly as the original
        // does; with it off, or on a map that ships none, the base-only pipeline runs.
        let video_config = SystemConfig::load(&assets.base).video();
        let lightmaps_enabled = video_config.lightmaps;
        let lightmap_summary;
        let mut halo_summary = "none".to_owned();
        let mut particle_summary = "none".to_owned();
        let mut character_summary = "none".to_owned();
        let mut shadow_summary = "none".to_owned();
        let lightmap = match (lightmaps_enabled, document.lightmap.as_ref()) {
            (true, Some(atlas)) => {
                lightmap_summary = format!("{}x{}", atlas.width, atlas.height);
                if let Some(bogus) = atlas.declared_size_mismatch {
                    diagnostics.insert(format!(
                        "lightmap header declares size {bogus} but the dimensions require \
                         {}; using the dimensions",
                        atlas.rgba.len() / 4 * 3
                    ));
                }
                Some(atlas.clone().into_texture().map_err(GameLoadError::Asset)?)
            }
            (false, Some(_)) => {
                lightmap_summary = "off".to_owned();
                None
            }
            (_, None) => {
                lightmap_summary = "none".to_owned();
                None
            }
        };
        let mut assembly = assemble_static_level(&assets, pieces, bounds, &shader, lightmap)?;
        // M2.5 Task 7 (design doc §6): skybox loading and placement. Recon
        // `MULTIPASS-AND-SKY.md` Q4 -- ordinary six-face geometry, referenced per level by
        // `Scripts/levels.txt`'s `Longshot` column. Every way that reference can be absent or
        // unusable is tolerated (`load_skybox` never returns an error): this only ever adds a
        // diagnostic, never fails the level.
        if let Some(sky) = load_skybox(&assets, level_name, bounds, &mut diagnostics) {
            assembly.prepared = assembly
                .prepared
                .merge(sky.prepared)
                .map_err(GameLoadError::Prepare)?;
            assembly.material_count += sky.material_count;
            assembly.fallback_count += sky.fallback_count;
            assembly.triangle_count += sky.triangle_count;
            assembly.folded_count += sky.folded_count;
            assembly.general_multipass_count += sky.general_multipass_count;
        }
        // Halo sprites (`recon/HALO-EFFECTS.md`) and particle systems (`level/particles.rs`), both
        // resolved from the same `general/floors/*/effect/*` placements. Every failure here is
        // tolerable and reported: a level without its effect table, or without a sprite material,
        // renders exactly as it did before rather than refusing to load.
        let effects = load_effects(
            &assets,
            &document,
            video_config.effects_quality,
            &mut diagnostics,
        );
        if let Some(material) = effects.halo_material {
            let count = effects.halos.len();
            assembly.prepared = assembly
                .prepared
                .with_halos(effects.halos, material)
                .map_err(GameLoadError::Prepare)?;
            halo_summary = count.to_string();
        }
        if !effects.particles.is_empty() {
            let particles: usize = effects
                .particles
                .iter()
                .map(|placed| placed.system.particle_count())
                .sum();
            particle_summary = format!("{}({particles}p)", effects.particles.len());
            assembly.prepared = assembly
                .prepared
                .with_particles(effects.particles, effects.particle_materials)
                .map_err(GameLoadError::Prepare)?;
        }
        // M5.3: the tactical hex overlay's four materials -- engine-wide content, resolved
        // unconditionally (unlike halos/particles above, this never depends on the level's own
        // `general/floors/*/effect/*` placements at all).
        assembly.prepared = assembly
            .prepared
            .with_grid_materials(load_grid_materials(&assets, &mut diagnostics))
            .map_err(GameLoadError::Prepare)?;
        // M4.6: the level's whole population. `grid` is kept around on `Self` afterward so
        // `-entry N` (`Self::aim_camera_at_entry`) never has to re-read/re-parse the same `.grid`
        // a second time. Every reason population can legitimately resolve to nothing (no grid, no
        // spawn table, a body's skin/species/clip data failing to resolve) is tolerated by
        // `load_population` itself (diagnosed, not failed) -- mirrors `load_effects`'s own "every
        // gap is reported, none of them fails the level" contract.
        let (grid, grid_diagnostic) = load_grid(&assets, level_name);
        if let Some(reason) = &grid_diagnostic {
            diagnostics.insert(format!("no population: {reason}"));
        }
        // Sealed once here, alongside the raw parse -- see `GameScene::sealed_grid`'s own doc for
        // why this must not be redone on every `grid_overlay_layers` call.
        let sealed_grid = grid.clone().map(SealedGrid::seal);
        // The squad this scene ends up with: the SAME one it was handed, if any (never re-formed --
        // `GameScene::squad`'s own doc), or an empty one when there is no grid at all to form or
        // land anybody against (a level whose grid fails to parse loses no squad member that was
        // never rendered here in the first place; it simply carries nothing forward either).
        let mut squad = Squad::default();
        let mut population_placements = Vec::new();
        if let Some(grid) = grid.as_ref() {
            let effective_phase = phase.map_or(0, |value| i32::try_from(value).unwrap_or(i32::MAX));
            let population = load_population(
                &assets,
                level_name,
                grid,
                effective_phase,
                incoming.as_ref(),
                &mut diagnostics,
            );
            character_summary = population.summary;
            squad = population.squad;
            population_placements = population.placements;
            let placed_anyone = !population.characters.is_empty();
            if placed_anyone {
                assembly.prepared = assembly
                    .prepared
                    .with_characters(population.kinds, population.characters)
                    .map_err(GameLoadError::Prepare)?;
            }
            // Character shadows (`level/shadow_pass.rs`): only worth resolving at all when there is
            // a population to cast one -- an empty `population.characters` (no grid entries
            // resolved, or a level whose whole roster failed to load) leaves nothing for
            // `with_character_shadows` to attach to, so this stays "none" rather than resolving a
            // material and texture nobody will ever draw with.
            if placed_anyone {
                match resolve_shadow_material(&assets, video_config.shadow_rate, &mut diagnostics) {
                    Some(material) => {
                        shadow_summary = format!("complex(rate={}s)", material.shadow_rate);
                        assembly.prepared = assembly.prepared.with_character_shadows(material);
                    }
                    None => shadow_summary = "unresolved".to_owned(),
                }
            }
        } else if let Some(carried) = incoming.as_ref() {
            // No grid to land anybody against, but the squad itself is not this level's fault to
            // lose: it carries through unrendered rather than being silently dropped, the same way
            // `population.summary` already stays `"none"` here without that being an error.
            squad = carried.squad.clone();
        }
        // The original pass/object/light/effect/sound consumers are inactive in M2, but their
        // progress callbacks remain part of the compatibility contract and complete in order.
        for stage in [
            "ld_loadlevelpass",
            "ld_loadlevelobj",
            "ld_loadlevellght",
            "ld_loadleveleff",
            "ld_loadlevelsound",
            "ld_loadlevelend",
        ] {
            load_trace.stage(stage).map_err(GameLoadError::Trace)?;
        }
        diagnostics.append(&mut assembly.diagnostics);
        for diagnostic in diagnostics {
            eprintln!("kdr level {level_name}: {diagnostic}");
        }
        // Non-destructive: a session shares one `Assets` across every level it visits, so
        // clearing this on every load would hide it from a later whole-run consumer (the level
        // corpus test drains it once, for the grand total across every map).
        for (logical, resolved) in assets.texture_fallback_diagnostics() {
            eprintln!("kdr level {level_name}: texture fallback {logical} -> {resolved}");
        }
        // A placement this port cannot read is geometry it will not draw, so say so rather than
        // letting the summary read as complete coverage (`LevelDocument::deferred_object_placements`).
        if !document.deferred_object_placements.is_empty() {
            eprintln!(
                "kdr level {level_name}: {} object placement(s) skipped, trailing records too short for the static prefix",
                document.deferred_object_placements.len()
            );
        }
        eprintln!(
            "kdr level {level_name}: geometry={geometry_source} lightmap={lightmap_summary} halos={halo_summary} particles={particle_summary} character={character_summary} shadow={shadow_summary} static_repos={} placed_objects={} pieces={} triangles={} materials={} textures={} fallback={} folded={} general_multipass={}",
            document.static_meshes.len(),
            document.object_placements.len(),
            assembly.prepared.draws.len(),
            assembly.triangle_count,
            assembly.material_count,
            assembly.prepared.textures.len(),
            assembly.fallback_count,
            assembly.folded_count,
            assembly.general_multipass_count,
        );
        let camera = Camera::from_bounds(&assembly.prepared.bounds);
        load_trace.level_leave(true).map_err(GameLoadError::Trace)?;
        Ok(Self {
            assets,
            level_name: level_name.to_owned(),
            prepared: assembly.prepared,
            camera,
            pressed: PressedKeys::default(),
            captured: false,
            gpu: None,
            gpu_error: None,
            load_trace: load_trace.clone(),
            floor_visibility: FloorVisibility::default(),
            clock_seconds: 0.0,
            gamma: video_config.gamma,
            campaign_phase: phase,
            grid,
            sealed_grid,
            grid_diagnostic,
            squad,
            population_placements,
            grid_overlay_visible: false,
            grid_overlay: None,
            grid_overlay_dirty: true,
        })
    }

    /// The current level animation clock, in seconds (M2.6). See [`Self::set_clock_seconds`].
    #[must_use]
    pub fn clock_seconds(&self) -> f32 {
        self.clock_seconds
    }

    /// Pins the level animation clock to an exact value (M2.6), overriding whatever real elapsed
    /// time `tick` would otherwise have advanced it by. This is the explicit API the plan requires
    /// determinism through: a capture/test that needs two different, reproducible animation states
    /// calls this before rendering, rather than relying on real wall-clock time or a global default.
    pub fn set_clock_seconds(&mut self, seconds: f32) {
        self.clock_seconds = seconds;
    }

    /// The current `system.video.gamma`, already clamped. See [`Self::set_gamma`].
    #[must_use]
    pub fn gamma(&self) -> f32 {
        self.gamma
    }

    /// Overrides the loaded `system.video.gamma` value (already clamped by the caller, or left
    /// unclamped to exercise the shader's own `pow(x, 1/gamma)` at an out-of-range exponent --
    /// this setter does not re-clamp, matching [`Self::set_clock_seconds`]'s "caller controls it
    /// exactly" contract). Used by capture/tests that need a specific gamma sweep value rather
    /// than whatever `system.cfg` happens to say.
    pub fn set_gamma(&mut self, gamma: f32) {
        self.gamma = gamma;
    }

    #[must_use]
    pub fn load_trace(&self) -> &LevelTrace {
        &self.load_trace
    }

    #[must_use]
    pub fn prepared(&self) -> &PreparedLevel {
        &self.prepared
    }

    #[must_use]
    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    /// The `-phase N` value this scene started with, if any. No M3 code reads this back yet; see
    /// the field's own doc comment for why it exists anyway.
    #[must_use]
    pub fn campaign_phase(&self) -> Option<u32> {
        self.campaign_phase
    }

    /// The player's squad -- see the `squad` field's own doc comment on [`GameScene`] for how a
    /// "fresh" load's squad differs from an "arriving" one.
    #[must_use]
    pub fn squad(&self) -> &Squad {
        &self.squad
    }

    /// Canvas diagnostics deliberately remain usable even if no GPU scene was ever created.
    pub fn diagnostic_node(assets: Rc<Assets>, message: impl Into<String>) -> SceneNode {
        SceneNode::Canvas(Box::new(DiagnosticScene {
            assets,
            message: message.into(),
        }))
    }

    /// Converts a direct load failure into the required Canvas error scene.
    pub fn load_node(assets: Rc<Assets>, level_name: &str) -> SceneNode {
        Self::load_node_debug(assets, level_name, None, None, None)
    }

    /// [`Self::load_node`] plus the `-pose x,y,z,yawDeg,pitchDeg` command-line override
    /// ([`crate::core::cli::LaunchOptions::pose`]).
    ///
    /// Exists so a live run can be framed identically to an offscreen capture or to a screenshot
    /// of the original: comparing "about the same place" is what made a whole round of
    /// window-brightness analysis measure two different surfaces.
    pub fn load_node_posed(
        assets: Rc<Assets>,
        level_name: &str,
        pose: Option<[f32; 5]>,
    ) -> SceneNode {
        Self::load_node_debug(assets, level_name, pose, None, None)
    }

    /// [`Self::load_node_posed`] plus the `-entry N` and `-phase N` command-line overrides
    /// ([`crate::core::cli::LaunchOptions::entry`], [`crate::core::cli::LaunchOptions::phase`]).
    /// A thin `SceneNode`-wrapping shell over [`Self::load_debug`]; see that method for the actual
    /// override logic and for a way to inspect the result in tests.
    pub fn load_node_debug(
        assets: Rc<Assets>,
        level_name: &str,
        pose: Option<[f32; 5]>,
        entry: Option<u8>,
        phase: Option<u32>,
    ) -> SceneNode {
        match Self::load_debug(assets.clone(), level_name, pose, entry, phase) {
            Ok(scene) => SceneNode::Gpu(Box::new(scene)),
            Err(error) => Self::diagnostic_node(assets, error.to_string()),
        }
    }

    /// [`Self::load`] plus the `-pose`/`-entry`/`-phase` debug overrides, returning the concrete
    /// scene rather than an opaque `SceneNode` so a caller (in practice, a test) can inspect the
    /// resulting camera and [`Self::campaign_phase`] directly. [`Self::load_node_debug`] is
    /// exactly this wrapped for the shell.
    ///
    /// `pose` wins over `entry` when both are given: `-pose` is the flag that guarantees an exact
    /// reproducible frame, `-entry` only an approximate one aimed at a crossing point.
    pub fn load_debug(
        assets: Rc<Assets>,
        level_name: &str,
        pose: Option<[f32; 5]>,
        entry: Option<u8>,
        phase: Option<u32>,
    ) -> Result<Self, GameLoadError> {
        let mut scene = Self::load_with_phase(assets, level_name, phase)?;
        if let Some(phase) = phase {
            eprintln!(
                "kdr level {level_name}: -phase {phase}: population resolved against this \
                 phase, plus the level-load defaults (M4.6)"
            );
        }
        if let Some(pose) = pose {
            scene.set_camera_pose(pose);
        } else if let Some(entry) = entry {
            if let Err(message) = scene.aim_camera_at_entry(entry) {
                eprintln!("kdr level {level_name}: {message}");
            }
        }
        Ok(scene)
    }

    /// Frames the camera at an exact pose instead of the level bounds. Angles in DEGREES, matching
    /// what `-pose` accepts and what `KDR_CAPTURE_POSE` already used.
    pub fn set_camera_pose(&mut self, pose: [f32; 5]) {
        self.camera = Camera::from_pose(
            &self.prepared.bounds,
            CameraPose {
                position: glam::Vec3::new(pose[0], pose[1], pose[2]),
                yaw_radians: pose[3].to_radians(),
                pitch_radians: pose[4].to_radians(),
            },
        );
    }

    /// Aims the camera at crossing-point slot `point` (1..=8) for `-entry N`
    /// ([`crate::core::cli::LaunchOptions::entry`]), instead of requiring the exact coordinates
    /// `-pose` does. The slot's hexes come from `Models/<level>.grid`
    /// (`logic::transitions::CrossingPoints`), read from [`Self::grid`] -- parsed once at load
    /// time (M4.6 needs it for population anyway), not re-read/re-parsed here -- and framed the
    /// same way [`Camera::from_bounds`] frames the whole level at startup, so a missing or
    /// degenerate patch degrades to the same conservative fallback that gives a level with empty
    /// bounds.
    ///
    /// On any failure — no grid file, a grid that fails to parse, or a level that simply has no
    /// such slot — this reports why and leaves the camera exactly as `load` set it, rather than
    /// failing the whole level load over a debug convenience.
    pub fn aim_camera_at_entry(&mut self, point: u8) -> Result<(), String> {
        let Some(grid) = self.grid.as_ref() else {
            let reason = self
                .grid_diagnostic
                .as_deref()
                .unwrap_or("no grid available");
            return Err(format!("-entry {point}: {reason}"));
        };
        let crossing_points = CrossingPoints::from_grid(grid);
        let hexes = crossing_points.hexes(point);
        if hexes.is_empty() {
            return Err(format!(
                "-entry {point}: level {:?} has no crossing point {point}",
                self.level_name
            ));
        }
        let centers: Vec<Point3> = hexes
            .iter()
            .map(|&index| Point3(grid.hexes[index].center))
            .collect();
        self.camera = Camera::from_bounds(&obb_from_points(&centers));
        Ok(())
    }

    /// M5.3: the hex the anchor of the debug tactical overlay's `front`/`path` layers currently
    /// stands on -- the FIRST [`Self::population_placements`] entry that is both on the player's
    /// team and a body ([`Section::People`]) at all, in placement order. Deliberately mirrors
    /// [`Squad::is_member`] AND [`Squad::form`]'s OWN combined filter (`team == PLAYER_TEAM &&
    /// section == Section::People`) rather than calling [`Squad::is_member`] alone -- that
    /// function only checks `team`, and a `team == "player"` row can legitimately be a vehicle or
    /// a trader (`Squad::form`'s own doc); an earlier revision of this method used
    /// `Squad::is_member` by itself, which could in principle anchor the overlay on a parked car
    /// rather than a person. `None` when there is no grid, or nobody on the squad's team was
    /// placed as a body at all.
    #[must_use]
    fn squad_anchor_hex(&self) -> Option<usize> {
        self.population_placements
            .iter()
            .find(|placement| {
                placement.team == squad::PLAYER_TEAM && placement.section == Section::People
            })
            .map(|placement| placement.hex)
    }

    /// M5.3: the tactical hex overlay's four layers for THIS scene's current grid/squad, resolved
    /// fresh every call (a wave flood over a few thousand hexes is sub-millisecond against the
    /// cached [`Self::sealed_grid`], and [`Self::grid`]/[`Self::squad_anchor_hex`] never change
    /// after load) rather than only available through the cached, mutable [`Self::grid_overlay`]
    /// `KeyG` maintains -- so a caller like `examples/shoot.rs`'s `grid` flag can ask for it
    /// without needing `&mut self` or having to replay a key press. Returns silently (not an
    /// error) on every "nothing to show" case -- a level with no grid, or a grid with nobody on
    /// the squad's team placed -- since those are already reported once, at LOAD time, by the
    /// existing `no population: ...` diagnostics this method's own callers cannot usefully repeat
    /// on every call without spamming stderr once M5.4 calls the equivalent of this per cursor
    /// move.
    ///
    /// * `path`: [`PassField::path_to`] from [`Self::squad_anchor_hex`] to the single FARTHEST
    ///   reachable hex on the grid (ties broken toward the lowest hex index, for a result that does
    ///   not depend on hash/iteration order) -- there is no cursor yet (M5.4) to aim a real route
    ///   at, so this is simply the longest route the anchor could currently walk.
    /// * `front`: [`PassField::border`] at [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] -- the flood's
    ///   OWN zone-of-reach edge output. **This is now a disassembly-confirmed fact, not a
    ///   Hex-Rays-only guess**: `crate::logic::path::PassField::border`'s own doc traces the full
    ///   `sub_5C1E80` -> `sub_55C270` -> `sub_55D3B0` -> `sub_55A080` call chain showing `border`'s
    ///   output vector (`a8`), not `reachable`'s interior, is what the original hands to the
    ///   overlay manager for this slot.
    /// * `joint`: every hex of every crossing point [`CrossingPoints::from_grid`] finds on this
    ///   level -- there is no notion yet of "which exit the player is about to use", so this shows
    ///   all of them at once, a simplification worth knowing about before wiring in per-exit
    ///   highlighting later.
    /// * `land`: always empty -- landing/transport zones are out of scope for M5.3 (this module's
    ///   own doc).
    ///
    /// Both wave-search queries pass `occupant = |_| None`: nobody blocks movement yet (no turn/MP
    /// state exists to decide who is "in the way" of a debug preview), a simplification this port
    /// is choosing here rather than one recon settled.
    #[must_use]
    pub fn grid_overlay_layers(&self) -> GridOverlayLayers {
        let Some(grid) = self.grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        let crossings = CrossingPoints::from_grid(grid);
        let joint: Vec<[f32; 3]> = crossings
            .numbers()
            .flat_map(|number| crossings.hexes(number).iter().copied())
            .map(|index| grid.hexes[index].center)
            .collect();

        let (Some(anchor_hex), Some(sealed)) = (self.squad_anchor_hex(), self.sealed_grid.as_ref())
        else {
            return GridOverlayLayers {
                joint,
                ..GridOverlayLayers::default()
            };
        };
        let field = PassField::compute(sealed, anchor_hex, |_| None);

        let front: Vec<[f32; 3]> = field
            .border(sealed, GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES, |_| None)
            .into_iter()
            .map(|index| grid.hexes[index].center)
            .collect();

        let farthest = (0..grid.hexes.len())
            .filter_map(|index| field.distance(index).map(|distance| (distance, index)))
            .max_by_key(|&(distance, index)| (distance, Reverse(index)));
        let path: Vec<[f32; 3]> = farthest
            .and_then(|(_, target)| field.path_to(sealed, target))
            .unwrap_or_default()
            .into_iter()
            .map(|index| grid.hexes[index].center)
            .collect();

        GridOverlayLayers {
            path,
            front,
            joint,
            land: Vec::new(),
        }
    }

    /// Leaves the current level through exit slot `slot` (the `1`..`8` number-row keys,
    /// [`digit_exit_slot`]): the M3 "only the map change" scope of level transitions, with no
    /// party/inventory to carry across (that move is M4's, per the 2026-07-31 user decision
    /// recorded in `HANDOFF.md`).
    ///
    /// Thin by design — [`crate::logic::transitions::resolve_exit`] carries every rule about what
    /// a slot means; this only translates its answer into scene actions and a stderr line saying
    /// what happened, matching this module's existing `-entry`/`-phase` diagnostic style. On
    /// `ExitOutcome::Arrives`, the OLD scene is not kept around in any closure: building `next`
    /// only borrows `self.assets`/`self.level_name` (both copied out before `self` is discarded),
    /// and `SceneDriver::apply` (`skin_ui::scene`) drops the previous `SceneNode` outright when it
    /// overwrites its `scene` field with the `SceneCmd::Switch` payload this method returns.
    fn go_through_exit(&mut self, slot: u8) -> SceneCmd {
        let table = match LevelTable::load(&self.assets) {
            Ok(table) => table,
            Err(error) => {
                eprintln!(
                    "kdr level {}: exit {slot}: cannot read levels.txt: {error}",
                    self.level_name
                );
                return SceneCmd::Redraw;
            }
        };
        let assets = self.assets.clone();
        let outcome = resolve_exit(&table, &self.level_name, slot, |name| {
            assets.has_level(name)
        });
        match outcome {
            ExitOutcome::NoExit => {
                eprintln!(
                    "kdr level {}: exit {slot} leads nowhere; staying",
                    self.level_name
                );
                SceneCmd::Redraw
            }
            ExitOutcome::UnshippedDestination(destination) => {
                eprintln!(
                    "kdr level {}: exit {slot} leads to {destination:?}, which ships no map; staying",
                    self.level_name
                );
                SceneCmd::Redraw
            }
            ExitOutcome::Arrives {
                destination,
                crossing,
            } => {
                let from = self.level_name.clone();
                // M4 (party transfer): the squad this level ended up with -- carried in unchanged,
                // or formed fresh from `from`'s own spawn table -- rides along into `destination`,
                // landing on the SAME crossing point the camera aims at below (or, for a one-way
                // stub declaring none, `squad::land`'s whole-grid-centroid fallback).
                let incoming = IncomingSquad {
                    squad: self.squad.clone(),
                    landing_point: crossing.map(|point| point.point),
                };
                let mut next = match GameScene::load_arriving(
                    self.assets.clone(),
                    &destination,
                    incoming,
                ) {
                    Ok(scene) => scene,
                    Err(error) => {
                        eprintln!(
                                "kdr level {from}: exit {slot} to {destination:?} failed to load: {error}"
                            );
                        return SceneCmd::Redraw;
                    }
                };
                match crossing {
                    Some(point) => match next.aim_camera_at_entry(point.point) {
                        Ok(()) => eprintln!(
                            "kdr level {from}: exit {slot} -> {destination:?}, landing on crossing point {} (leads_back={})",
                            point.point, point.leads_back
                        ),
                        Err(error) => eprintln!(
                            "kdr level {from}: exit {slot} -> {destination:?}: {error}"
                        ),
                    },
                    None => eprintln!(
                        "kdr level {from}: exit {slot} -> {destination:?}, one-way (destination declares no entry back); camera stays at its default pose"
                    ),
                }
                SceneCmd::Switch(SceneNode::Gpu(Box::new(next)))
            }
        }
    }

    fn gpu_failure(&mut self, error: GpuError, frame: &mut GpuFrame<'_>) {
        self.gpu_error = Some(error.to_string());
        clear_error_frame(frame);
    }
}

/// Projects M2 world geometry.  A level's transient floor-basis meshes are already in world
/// coordinates; the safe object subset instances `shared_meshes` by applying its serialized
/// row-vector placement in map space before the shared asset's root transform.
fn project_static_and_placed_meshes(document: &LevelDocument) -> Vec<RenderMesh> {
    let mut renders = Vec::with_capacity(
        document
            .static_meshes
            .len()
            .saturating_add(document.object_placements.len()),
    );
    renders.extend(document.static_meshes.iter().map(|mesh| mesh.render_mesh()));
    renders.extend(project_placed_objects(document));
    renders
}

/// Just the placed object instances, without the floor-basis repositories.
///
/// The original loads world geometry (`general/basis`, step 7) and objects (step 13) from separate
/// sections, so rendering from `general/basis` must still draw these on top; the floor-basis
/// repositories are the part `general/basis` supersedes.
fn project_placed_objects(document: &LevelDocument) -> Vec<RenderMesh> {
    let mut renders = Vec::with_capacity(document.object_placements.len());
    for placement in &document.object_placements {
        // `LevelDocument` bounds-checks the index while parsing.  Keep this defensive guard so a
        // manually assembled public document cannot make scene projection panic.
        let Some(mesh) = document.shared_meshes.get(placement.shared_mesh_index) else {
            continue;
        };
        let mut render = mesh.render_mesh();
        let mut bounds = Obb3::empty();
        for piece in &mut render.pieces {
            piece.world = mat_mul(&placement.world, &piece.world);
            bounds = obb_union(
                &bounds,
                &obb_transform(&obb_from_points(&piece.positions), &piece.world),
            );
        }
        render.bounds = bounds;
        renders.push(render);
    }
    renders
}

/// Projects the level's `general/basis` geometry into renderer-neutral pieces, one per
/// `(material, floor)` pair, paired with the floor each piece belongs to.
///
/// This is the stream the original renders from (load step 7, `sub_418890`), and unlike the
/// `MASCEV04` floor repositories it carries a second (lightmap) UV set. Positions are already in
/// world space, so every piece's transform is the identity.
///
/// Faces are grouped by name-table material AND floor (M2.4): the renderer binds one base texture
/// per draw, and splitting by floor is what lets [`FloorVisibility`] hide the upper floor without
/// hiding materials the ground floor also uses. A material used on both floors becomes two draws
/// instead of one -- see the corpus measurement in `level_corpus.rs` for how often that happens.
/// Indices are remapped per group, which also keeps each group's vertex count inside `u16`: the
/// largest shipped map has 33500 basis vertices in total.
fn project_basis_geometry(
    basis: &BasisGeometry,
) -> Result<Vec<(RenderPiece, Floor)>, GameLoadError> {
    // Every draw carries u16 indices, so a group's remapped vertex table must fit in u16. Checking
    // the level total once makes that true for every group. The largest shipped map has 33500.
    if basis.vertices.len() > usize::from(u16::MAX) {
        return Err(GameLoadError::BasisTooManyVertices {
            vertices: basis.vertices.len(),
        });
    }

    let mut faces_by_key: BTreeMap<(u32, Floor), Vec<&BasisFace>> = BTreeMap::new();
    for face in &basis.faces {
        faces_by_key
            .entry((face.material, Floor::Numbered(face.flags)))
            .or_default()
            .push(face);
    }

    // One scratch row reused across groups, reset through `touched` so the cost stays proportional
    // to the group rather than to the level's whole vertex table.
    let mut local_of_global = vec![u16::MAX; basis.vertices.len()];
    let mut touched: Vec<u32> = Vec::new();
    let mut pieces = Vec::with_capacity(faces_by_key.len());

    for ((material, floor), faces) in faces_by_key {
        let mut indices: Vec<u16> = Vec::with_capacity(faces.len() * 3);
        let mut global_of_local: Vec<u32> = Vec::new();
        for face in faces {
            for global in face.indices {
                let slot = global as usize;
                let mut local = local_of_global[slot];
                if local == u16::MAX {
                    local = global_of_local.len() as u16;
                    local_of_global[slot] = local;
                    global_of_local.push(global);
                    touched.push(global);
                }
                indices.push(local);
            }
        }
        for global in touched.drain(..) {
            local_of_global[global as usize] = u16::MAX;
        }

        let mut positions = Vec::with_capacity(global_of_local.len());
        let mut normals = Vec::with_capacity(global_of_local.len());
        let mut tex_coords = Vec::with_capacity(global_of_local.len());
        let mut lightmap_uv = Vec::with_capacity(global_of_local.len());
        for global in &global_of_local {
            let vertex = &basis.vertices[*global as usize];
            positions.push(Point3(vertex.position));
            normals.push(Vector3(vertex.normal));
            tex_coords.push(Point2(vertex.uv));
            lightmap_uv.push(Point2(vertex.lightmap_uv));
        }
        let material_name = basis.names.get(material as usize).cloned();
        let piece = RenderPiece {
            name: material_name
                .clone()
                .unwrap_or_else(|| format!("basis_material_{material}")),
            positions,
            normals,
            tex_coords,
            lightmap_uv,
            indices,
            material_name,
            world: BASIS_WORLD,
        };
        pieces.push((piece, floor));
    }
    Ok(pieces)
}

/// The level's world-space AABB, expressed as the axis-aligned [`Obb3`] the camera framing uses.
/// `general/basis` geometry needs no per-piece transform, so the section's own derived bounds
/// (`sub_418890`'s AABB-expand over face vertices) are already in world space.
fn basis_bounds(basis: &BasisGeometry) -> Obb3 {
    let center = [
        (basis.bounds_min[0] + basis.bounds_max[0]) * 0.5,
        (basis.bounds_min[1] + basis.bounds_max[1]) * 0.5,
        (basis.bounds_min[2] + basis.bounds_max[2]) * 0.5,
    ];
    let half = [
        (basis.bounds_max[0] - basis.bounds_min[0]) * 0.5,
        (basis.bounds_max[1] - basis.bounds_min[1]) * 0.5,
        (basis.bounds_max[2] - basis.bounds_min[2]) * 0.5,
    ];
    Obb3::aabb(center, half)
}

/// The engine's row-major identity, used as every basis piece's transform: `general/basis`
/// positions are already in world space.
const BASIS_WORLD: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

fn load_level_shader_or_fallback(
    assets: &Assets,
    level_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Result<ShaderFile, GameLoadError> {
    match assets.level_shader_bytes(level_name) {
        Ok(bytes) => ShaderFile::parse_bytes(&bytes).map_err(|source| GameLoadError::Shader {
            level: level_name.to_owned(),
            source,
        }),
        Err(AssetError::Missing { logical }) => {
            diagnostics.insert(format!(
                "missing shader {logical:?}; using empty material set"
            ));
            Ok(ShaderFile::default())
        }
        Err(error) => Err(GameLoadError::Asset(error)),
    }
}

/// Splits a piece between M2.1's folded single-stage fast path and M2.5's general multipass path
/// (design doc §3): a material whose [`StageList`](super::shader::StageList) is exactly the folded
/// base+lightmap pair, or resolves to at most one stage, keeps rendering through the untouched
/// legacy path -- [`ShaderDef::base_material`]/[`ShaderDef::material_state`] already produce the
/// right result for both cases (including the 19 divergent reflection-placeholder-then-real-texture
/// materials the census found, whose selected single stage is never the reflection placeholder
/// itself -- `ShaderStage::base_material` excludes any stage carrying `tcGen reflection`).
/// Everything else, INCLUDING every material that carries a `tcGen reflection` stage anywhere
/// (Chunk 2: `folds_to_lightmap_pair` no longer drops it first, `oracle/KNOWN_DIVERGENCES.md`),
/// goes through [`PreparedLevel::from_multistage_pieces`], which draws every stage for real.
enum PiecePlan {
    Legacy {
        texture_key: String,
        texture: DecodedTexture,
        uv_scale: [f32; 2],
    },
    Multistage {
        stage_inputs: Vec<StageInput<String>>,
    },
}

#[allow(clippy::too_many_arguments)]
fn assemble_static_level<I>(
    assets: &Assets,
    render_pieces: I,
    bounds: Obb3,
    shader: &ShaderFile,
    lightmap: Option<DecodedTexture>,
) -> Result<StaticAssembly, GameLoadError>
where
    I: IntoIterator<Item = (RenderPiece, Floor)>,
{
    let mut legacy_pieces = Vec::new();
    let mut multistage_pieces = Vec::new();
    let mut diagnostics = BTreeSet::new();
    let mut material_count = 0_usize;
    let mut fallback_count = 0_usize;
    let mut triangle_count = 0_usize;
    let mut folded_count = 0_usize;
    let mut general_multipass_count = 0_usize;
    for (piece, floor) in render_pieces {
        triangle_count = triangle_count.saturating_add(piece.indices.len() / 3);
        let definition = piece
            .material_name
            .as_deref()
            .and_then(|name| shader.definition(name));
        // Extracted even when the material has no usable stage at all: a definition that only has
        // lightmap-only/reflection-only stages still has real material-level `cull`/`surfaceparam`
        // directives worth keeping, even though its texture falls back to the checkerboard below.
        // A piece with no resolvable definition at all gets the conservative default.
        let material_state =
            definition.map_or_else(MaterialState::default, ShaderDef::material_state);
        let stages = definition.map_or_else(Vec::new, |definition| definition.stage_list().stages);
        // What actually decides whether the baked atlas modulates this material is whether it has
        // a `$lightmap` STAGE -- not `surfaceparam nolightmap`, which is a hint to the offline
        // baker rather than a render state (`MaterialState::lightmapped` carries the surfaceparam
        // and is intersected with this). The distinction is invisible for `general/basis` walls
        // and floors, which nearly all carry the stage, and decisive for placed objects, which
        // carry NO second UV set at all: every shipped `[Vis.Shape]` owns exactly one `TexCoord2`,
        // so their `lm_uv` is zeroed and modulating them samples one arbitrary atlas texel,
        // darkening every prop, sign and crate in the level by a constant. The original cannot do
        // that -- its `$lightmap` stage reads `TEXCOORDINDEX = 1`, which those meshes do not have.
        let has_lightmap_stage = stages
            .iter()
            .any(|stage| matches!(stage.texture, StageTexture::Lightmap));
        // ...and the other half of the same question, settled by recon (annotation on `0x4B3900`):
        // WHICH geometry the original is even willing to hand the atlas to. It has three stage-draw
        // drivers and they are not equivalent. `general/basis` reaches `sub_4B4020`, which draws
        // every stage including type 3 (`$lightmap`). Meshes reach `sub_4B3900`/`sub_4B40D0`, and
        // both skip a type-3 stage outright AND set the material's `+1836` to `-1`, which is the
        // flag `sub_4B36B0` reads to also refuse the folded base+lightmap pair. So a placed object
        // never receives the atlas by either route, however its material happens to be written.
        // The port has no draw-path split to mirror, but it does not need one: `general/basis` is
        // the only container carrying a second UV set, so an empty `lightmap_uv` is exactly the
        // geometry the original would have drawn through a mesh driver.
        let carries_lightmap_uv = !piece.lightmap_uv.is_empty();
        let folds =
            definition.is_some_and(|definition| definition.stage_list().folds_to_lightmap_pair());
        // M2.6: a stage carrying ANY dynamic state (`rgbGen`/`alphaGen` wave/vertex, dynamic
        // `tcMod`, `zbias`) forces the general multipass path even when it is the material's ONLY
        // stage -- the legacy path's `MaterialState` has nowhere to carry that state at all (the
        // same reasoning M2.5 Chunk 2 already applied to `tcGen reflection`). This is what lets a
        // single-stage animated material like `china_town.shader`'s `NS_Dragon_signShad` (a
        // `tcMod rotate`-only rotating sign, one stage) actually animate; see the M2.6 report.
        let any_dynamic = stages.iter().any(RenderStage::has_dynamic_state);
        let plan = if folds || (stages.len() <= 1 && !any_dynamic) {
            if folds {
                folded_count = folded_count.saturating_add(1);
            }
            let material = definition.and_then(ShaderDef::base_material);
            let (texture_key, texture, uv_scale) = match material {
                Some(material) => {
                    material_count = material_count.saturating_add(1);
                    match assets.texture_rgba(&material.texture) {
                        Ok(texture) => (material.texture, texture, material.uv_scale),
                        Err(error) => {
                            fallback_count = fallback_count.saturating_add(1);
                            diagnostics.insert(format!("texture error: {error}"));
                            (
                                "__kdr_checkerboard__".to_owned(),
                                DecodedTexture::checkerboard(),
                                material.uv_scale,
                            )
                        }
                    }
                }
                None => {
                    fallback_count = fallback_count.saturating_add(1);
                    let name = piece.material_name.as_deref().unwrap_or("<none>");
                    diagnostics.insert(format!("no usable base material {name:?}"));
                    (
                        "__kdr_checkerboard__".to_owned(),
                        DecodedTexture::checkerboard(),
                        [1.0, 1.0],
                    )
                }
            };
            PiecePlan::Legacy {
                texture_key,
                texture,
                uv_scale,
            }
        } else {
            general_multipass_count = general_multipass_count.saturating_add(1);
            material_count = material_count.saturating_add(1);
            let mut stage_inputs = Vec::with_capacity(stages.len());
            for stage in stages {
                let texture = match stage.texture {
                    StageTexture::Map(name) => match assets.texture_rgba(&name) {
                        Ok(texture) => StageTextureInput::Map { key: name, texture },
                        Err(error) => {
                            fallback_count = fallback_count.saturating_add(1);
                            diagnostics.insert(format!("texture error: {error}"));
                            StageTextureInput::Map {
                                key: "__kdr_checkerboard__".to_owned(),
                                texture: DecodedTexture::checkerboard(),
                            }
                        }
                    },
                    // No atlas at this level (disabled, or the map ships none): there is nothing
                    // for this stage to sample, so it is dropped rather than kept as a dangling
                    // reference -- the same structural reasoning M2.1 already applies to the
                    // legacy path's `lightmapped` toggle.
                    StageTexture::Lightmap if lightmap.is_none() || !carries_lightmap_uv => {
                        continue
                    }
                    StageTexture::Lightmap => StageTextureInput::Lightmap,
                };
                stage_inputs.push(StageInput {
                    texture,
                    blend: stage.blend,
                    uv_scale: stage.uv_scale,
                    alpha_test: stage.alpha_test,
                    depth_write: stage.depth_write,
                    depth_equal: stage.depth_equal,
                    clamp: stage.clamp,
                    // Task 6 (§5): a stage carrying `tcGen reflection` renders a view-space
                    // reflection UV instead of its stored vertex UV (`gpu.rs`'s
                    // `ShaderKind::Reflection`); never `true` together with `clamp` in the shipped
                    // corpus (`SHADER-CORPUS-CENSUS.md` §4).
                    reflection: stage.tcgen == TcGen::Reflection,
                    no_mipmap: stage.no_mipmap,
                    rgb_gen: stage.rgb_gen,
                    alpha_gen: stage.alpha_gen,
                    tcmod: stage.tcmod,
                    zbias: stage.zbias,
                });
            }
            PiecePlan::Multistage { stage_inputs }
        };
        // Resolved once for both plans so the flag never disagrees with what is actually drawn:
        // the folded pipeline reads it as its lightmap toggle, and a multipass draw carries it
        // only as material state, where a stale `true` would misreport a draw whose `$lightmap`
        // stage was just dropped.
        let material_state = MaterialState {
            lightmapped: material_state.lightmapped && has_lightmap_stage && carries_lightmap_uv,
            ..material_state
        };
        match plan {
            PiecePlan::Legacy {
                texture_key,
                texture,
                uv_scale,
            } => {
                legacy_pieces.push((piece, texture_key, texture, uv_scale, material_state, floor));
            }
            PiecePlan::Multistage { stage_inputs } => {
                multistage_pieces.push((piece, material_state, stage_inputs, floor));
            }
        }
    }
    let mut prepared =
        PreparedLevel::from_pieces(legacy_pieces, bounds).map_err(GameLoadError::Prepare)?;
    if !multistage_pieces.is_empty() {
        let general = PreparedLevel::from_multistage_pieces(multistage_pieces, bounds)
            .map_err(GameLoadError::Prepare)?;
        prepared = prepared.merge(general).map_err(GameLoadError::Prepare)?;
    }
    if let Some(atlas) = lightmap {
        prepared = prepared
            .with_lightmap(atlas)
            .map_err(GameLoadError::Prepare)?;
    }
    Ok(StaticAssembly {
        prepared,
        diagnostics,
        material_count,
        fallback_count,
        triangle_count,
        folded_count,
        general_multipass_count,
    })
}

/// What a level's `general/floors/*/effect/*` placements resolved to. Every field is independently
/// empty-able: a map can place halos and no particles, particles and no halos, or effects this port
/// still does not draw and therefore neither.
#[derive(Default)]
struct LoadedEffects {
    halos: Vec<HaloInstance>,
    /// `None` — with [`Self::halos`] then ignored — whenever the sprite material did not resolve.
    halo_material: Option<HaloMaterial>,
    particles: Vec<PlacedParticles>,
    particle_materials: Vec<ParticleMaterial>,
}

/// Resolves a level's `general/floors/*/effect/*` placements into halo sprites and particle
/// systems, each with the material it draws with (`recon/HALO-EFFECTS.md`, `level/particles.rs`).
///
/// Every reason a level can legitimately end up with nothing — it places no effects at all, the
/// shipped effect table is missing, a material is not in `Shaders.sys/effects.shader`, or its
/// texture will not decode — is recorded and then tolerated. None of those is a load failure; the
/// level simply renders as it did before these effects existed.
///
/// Halos and particles are resolved together because they come out of the SAME placement list and
/// the same shader file, and because the "not drawn" report has to know about both: a system this
/// pass builds must not still be reported as missing.
fn load_effects(
    assets: &Assets,
    document: &LevelDocument,
    density: f32,
    diagnostics: &mut BTreeSet<String>,
) -> LoadedEffects {
    let mut loaded = LoadedEffects::default();
    if document.effect_placements.is_empty() {
        return loaded;
    }
    if !document.deferred_effect_placements.is_empty() {
        diagnostics.insert(format!(
            "{} effect placement(s) unreadable",
            document.deferred_effect_placements.len()
        ));
    }
    let table = match assets.effects_table_text() {
        Ok(text) => EffectTable::parse(&text),
        Err(error) => {
            diagnostics.insert(format!("no effects: {error}"));
            return loaded;
        }
    };
    let mut collection = HaloCollection::collect(&document.effect_placements, &table);
    // Built before any material is resolved so the "not drawn" report below can distinguish a
    // system this port does not model (stays reported) from one it models but could not texture
    // (dropped here, reported separately by `resolve_effect_material`).
    let candidates = collect_particle_systems(document, &table, density, diagnostics);
    let shader = (!collection.instances.is_empty() || !candidates.is_empty())
        .then(|| load_effect_shader(assets, diagnostics))
        .flatten();
    if let Some(shader) = shader {
        if !collection.instances.is_empty() {
            // Every halo system in the shipped corpus draws with the same material, asserted by the
            // corpus test; taking the first one's is therefore exact today. A future system naming a
            // different material would need a second pass, so say so rather than silently drawing it
            // with this one. Particles below are NOT treated this way: their five shipped systems
            // genuinely name five different materials.
            let materials: BTreeSet<String> = document
                .effect_placements
                .iter()
                .filter_map(|placement| table.halo_system(&placement.system))
                .map(|system| system.material)
                .collect();
            if let Some(material_name) = materials.iter().next().cloned() {
                if materials.len() > 1 {
                    diagnostics.insert(format!(
                        "halo systems ask for {} different materials {materials:?}; drawing all with {material_name:?}",
                        materials.len()
                    ));
                }
                if let Some((texture, state)) =
                    resolve_effect_material(assets, &shader, &material_name, diagnostics)
                {
                    loaded.halos = std::mem::take(&mut collection.instances);
                    loaded.halo_material = Some(HaloMaterial {
                        texture,
                        blend: state.blend,
                    });
                }
            }
        }
        resolve_particle_materials(assets, &shader, candidates, &mut loaded, diagnostics);
    }
    let not_drawn = undrawn_effect_systems(collection.unresolved, &loaded.particles);
    if !not_drawn.is_empty() {
        let placements: usize = not_drawn.values().sum();
        diagnostics.insert(format!(
            "{placements} effect placement(s) in {} system(s) not drawn: {not_drawn:?}",
            not_drawn.len()
        ));
    }
    loaded
}

/// The systems still not reaching the screen, out of those [`HaloCollection`] could not resolve.
///
/// A system this loader built as particles is drawn, so it drops out of the gap report even though
/// the halo collection — which only knows about halos — counted it. What has to stay in the report
/// is everything genuinely missing: the weapon/explosion VFX, and the `light(...)` records, which
/// are inert editor leftovers: the loader only takes a light record when the node carries a
/// property NAMED `light`, and no shipped map has one (recon `0x41E660`), so the original creates
/// nothing from them either. Skipping them IS the faithful behaviour, not a gap.
fn undrawn_effect_systems(
    unresolved: BTreeMap<String, usize>,
    particles: &[PlacedParticles],
) -> BTreeMap<String, usize> {
    let drawn: BTreeSet<&str> = particles
        .iter()
        .map(|placed| placed.system_name.as_str())
        .collect();
    unresolved
        .into_iter()
        .filter(|(system, _)| !drawn.contains(system.as_str()))
        .collect()
}

/// Builds one [`ParticleSystem`] per particle row of every placement, in placement order.
///
/// Returns them paired with their system and material names rather than already-resolved
/// materials, so the shader file is read once for the whole level instead of once per placement.
fn collect_particle_systems(
    document: &LevelDocument,
    table: &EffectTable,
    density: f32,
    diagnostics: &mut BTreeSet<String>,
) -> Vec<(String, String, ParticleSystem)> {
    let mut candidates = Vec::new();
    for (index, placement) in document.effect_placements.iter().enumerate() {
        for (row, def) in table.particle_effects(&placement.system).iter().enumerate() {
            // `now = 0.0`: the level clock starts at zero (`GameScene::clock_seconds`), and a
            // system's initial population is spread over its own lifetime by its constructor, so
            // nothing has to be pre-rolled here to keep it from pulsing in lockstep.
            match ParticleSystem::from_def(
                def,
                placement.position(),
                density,
                particle_seed(index, row),
                0.0,
            ) {
                Some(system) => {
                    candidates.push((placement.system.clone(), def.material.clone(), system))
                }
                None => {
                    diagnostics.insert(format!(
                        "particle system {:?} row {row} ({}) has unusable parameters",
                        placement.system, def.class
                    ));
                }
            }
        }
    }
    candidates
}

/// Resolves each distinct particle material once and keeps the systems whose material resolved.
fn resolve_particle_materials(
    assets: &Assets,
    shader: &ShaderFile,
    candidates: Vec<(String, String, ParticleSystem)>,
    loaded: &mut LoadedEffects,
    diagnostics: &mut BTreeSet<String>,
) {
    let mut resolved: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for (system_name, material_name, system) in candidates {
        let material = match resolved.get(&material_name) {
            Some(index) => *index,
            None => {
                let index = resolve_effect_material(assets, shader, &material_name, diagnostics)
                    .map(|(texture, state)| {
                        loaded.particle_materials.push(ParticleMaterial {
                            name: material_name.clone(),
                            texture,
                            blend: state.blend,
                            alpha_test: state.alpha_test,
                        });
                        loaded.particle_materials.len() - 1
                    });
                resolved.insert(material_name.clone(), index);
                index
            }
        };
        if let Some(material) = material {
            loaded.particles.push(PlacedParticles {
                system_name,
                system,
                material,
            });
        }
    }
}

/// A per-placement seed for a particle system's generator.
///
/// Deterministic — it is the placement's own index in the level's effect list — so two captures of
/// the same map produce byte-identical particles. It is mixed rather than used raw because
/// consecutive seeds in the original's LCG produce visibly correlated first draws: every system's
/// first particle would otherwise come out at nearly the same random size.
fn particle_seed(placement: usize, row: usize) -> u32 {
    let index = (placement as u32).wrapping_mul(31).wrapping_add(row as u32);
    index.wrapping_mul(2_654_435_761)
}

/// Reads and parses the engine-wide effect shader file, recording why if it cannot.
fn load_effect_shader(assets: &Assets, diagnostics: &mut BTreeSet<String>) -> Option<ShaderFile> {
    let bytes = match assets.environment_shader_bytes(EFFECT_SHADER_PATH) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("no effects: {EFFECT_SHADER_PATH}: {error}"));
            return None;
        }
    };
    match ShaderFile::parse_bytes(&bytes) {
        Ok(shader) => Some(shader),
        Err(error) => {
            diagnostics.insert(format!("no effects: {EFFECT_SHADER_PATH}: {error}"));
            None
        }
    }
}

/// Resolves one effect material to its sprite texture and render state. `None` — with a diagnostic
/// — for a material the shader file does not define, one with no usable stage, or one whose
/// texture will not decode.
fn resolve_effect_material(
    assets: &Assets,
    shader: &ShaderFile,
    material_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<(DecodedTexture, MaterialState)> {
    let Some(definition) = shader.definition(material_name) else {
        diagnostics.insert(format!(
            "effect material {material_name:?} missing from {EFFECT_SHADER_PATH}"
        ));
        return None;
    };
    let Some(base) = definition.base_material() else {
        diagnostics.insert(format!(
            "effect material {material_name:?} has no usable stage"
        ));
        return None;
    };
    match assets.texture_rgba(&base.texture) {
        Ok(texture) => Some((texture, definition.material_state())),
        Err(error) => {
            diagnostics.insert(format!("effect sprite {:?}: {error}", base.texture));
            None
        }
    }
}

/// M5.3: the level's four tactical hex overlay materials -- `joint_grid`/`front_grid`/
/// `path_grid`/`land_grid`, all defined in [`EFFECT_SHADER_PATH`] alongside `halo` and the five
/// particle materials (`Shaders.sys/effects.shader:1607-1640`, confirmed on disk). Unlike
/// [`load_effects`] this never depends on the level's own placements -- the overlay exists whether
/// or not a level places any `general/floors/*/effect/*` record at all -- so it re-reads and
/// re-parses the shader file rather than threading [`load_effects`]'s already-parsed
/// [`ShaderFile`] through: a small, one-per-load cost against keeping the two concerns (placed
/// visual effects vs. this UI overlay) independent.
fn load_grid_materials(assets: &Assets, diagnostics: &mut BTreeSet<String>) -> GridMaterials {
    let Some(shader) = load_effect_shader(assets, diagnostics) else {
        return GridMaterials::default();
    };
    GridMaterials {
        path: resolve_grid_layer_material(assets, &shader, "path_grid", diagnostics),
        front: resolve_grid_layer_material(assets, &shader, "front_grid", diagnostics),
        joint: resolve_grid_layer_material(assets, &shader, "joint_grid", diagnostics),
        land: resolve_grid_layer_material(assets, &shader, "land_grid", diagnostics),
    }
}

/// One grid overlay layer's material, through the exact same resolution
/// [`resolve_effect_material`] gives halos/particles -- these four materials are shaped
/// identically (`blendfunc blend`, one `map` stage, no `rgbGen`), so there is nothing layer-specific
/// to add on top.
fn resolve_grid_layer_material(
    assets: &Assets,
    shader: &ShaderFile,
    material_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<GridLayerMaterial> {
    resolve_effect_material(assets, shader, material_name, diagnostics).map(|(texture, state)| {
        GridLayerMaterial {
            texture,
            blend: state.blend,
        }
    })
}

/// Where the halo and particle materials live. Not a per-level `.shader`: effect sprites are
/// engine-wide content, referenced by `3DEffects.txt` rather than by level geometry.
const EFFECT_SHADER_PATH: &str = "shaders.sys/effects.shader";

/// Where `person_simple_shadow`/`person_complex_shadow` live (`level/shadow_pass.rs`'s module doc).
/// Engine-wide content like [`EFFECT_SHADER_PATH`]/[`UNITS_SHADER_PATH`], not a per-level `.shader`.
const SHADOW_SHADER_PATH: &str = "shaders.sys/shaders.shader";

/// Resolves the `person_complex_shadow` material this port draws (`level/shadow_pass.rs`'s module
/// doc: `system.video.shadowquality`'s shipped default of `6` selects `ComplexShadow`, and
/// `person_simple_shadow` -- otherwise a byte-identical stage -- is only what the original picks at
/// quality `1`). `None` -- with a diagnostic -- when the shader file or the material definition do
/// not resolve; a level's population then simply renders with no shadows, the same tolerant
/// contract [`resolve_effect_material`] already has for halos/particles.
fn resolve_shadow_material(
    assets: &Assets,
    shadow_rate: f32,
    diagnostics: &mut BTreeSet<String>,
) -> Option<ShadowMaterial> {
    let bytes = match assets.environment_shader_bytes(SHADOW_SHADER_PATH) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("no shadows: {SHADOW_SHADER_PATH}: {error}"));
            return None;
        }
    };
    let shader = match ShaderFile::parse_bytes(&bytes) {
        Ok(shader) => shader,
        Err(error) => {
            diagnostics.insert(format!("no shadows: {SHADOW_SHADER_PATH}: {error}"));
            return None;
        }
    };
    const MATERIAL_NAME: &str = "person_complex_shadow";
    let Some(definition) = shader.definition(MATERIAL_NAME) else {
        diagnostics.insert(format!(
            "no shadows: material {MATERIAL_NAME:?} missing from {SHADOW_SHADER_PATH}"
        ));
        return None;
    };
    // Deliberately NOT `definition.base_material()`: the shipped stage's own texture is the
    // placeholder `_absent_` (`level/shadow_pass.rs`'s module doc) -- only the blend/alpha-test
    // state is read off the material here, and the texture each shadow samples is rasterized at
    // runtime from its owner's own pose.
    let state = definition.material_state();
    Some(ShadowMaterial {
        blend: state.blend,
        shadow_rate,
    })
}

/// Attempts to build and prepare `level_name`'s skybox (M2.5 Task 7, design doc §6). `None` covers
/// every tolerated reason there is nothing to add: an unreadable `Scripts/levels.txt`, no row for
/// this level, a blank/`none` `Longshot` cell, or a referenced `.shader`/prepare failure -- each of
/// those is recorded in `diagnostics` (the caller's usual per-level diagnostic set) instead of
/// failing the level load. `bounds` is the level's own framing bounds, unaffected by the skybox
/// geometry itself: [`PreparedLevel::merge`] keeps `self`'s (the caller's un-merged level
/// assembly's) `bounds`, not the sky assembly's, so [`Camera::from_bounds`] still frames the
/// level, not the much larger sky cube.
fn load_skybox(
    assets: &Assets,
    level_name: &str,
    bounds: Obb3,
    diagnostics: &mut BTreeSet<String>,
) -> Option<StaticAssembly> {
    let levels_txt = match assets.levels_table_text() {
        Ok(text) => text,
        Err(error) => {
            diagnostics.insert(format!("no skybox: {error}"));
            return None;
        }
    };
    // Review finding: `environment_shader_name`'s `None` covers TWO of this function's own four
    // tolerated reasons (no `levels.txt` row for this level, e.g. `suburbia_night`; a blank/`none`
    // `Longshot` cell), and this `?` used to drop both without recording anything -- silently
    // contradicting this function's own doc comment, which promises every tolerated reason is
    // recorded. `environment_shader_name` deliberately does not distinguish the two (see its own
    // doc comment), so this is one diagnostic covering both, not two.
    let Some(environment) = skybox::environment_shader_name(&levels_txt, level_name) else {
        diagnostics.insert(format!(
            "no skybox: level {level_name:?} has no configured Longshot skybox in levels.txt"
        ));
        return None;
    };
    let shader = match skybox::load_environment_shader(assets, &environment) {
        Ok(shader) => shader,
        Err(error) => {
            diagnostics.insert(format!("skybox {environment:?}: {error}"));
            return None;
        }
    };
    // Built once around the ORIGIN, not `bounds.center`: `Floor::Sky` (`gpu.rs`) re-centers this
    // cube on the camera's current position every frame, so its local geometry only needs to be
    // "big enough to read as distant, small enough to stay inside the far plane" -- it is never
    // baked to a fixed world position. `Camera::from_bounds(&bounds).far_plane()` depends only on
    // `bounds` (`camera.rs`'s `bounds_radius`), not on any particular pose, so this stays valid for
    // every camera pose later used to view this same level.
    //
    // The far-plane bound is on a cube CORNER, not its face center: a camera exactly at the cube's
    // center sees its farthest point (a corner) at distance `half_extent * sqrt(3)`, not
    // `half_extent` -- using `half_extent` alone (this module's first version of this fix) let
    // every corner/edge region of the cube exceed `far_plane()` and clip, showing the clear color
    // through a visible gap between faces exactly where the play-test's "horizontal band" was.
    // `0.99` is the original's own margin (the literal at `0x682F1C`; `sub_413E40` builds the cube
    // as `far_clip / sqrt(3) * 0.99`). What differs is where `far_clip` comes from: the original
    // reads `Scripts/camera.txt`'s `far-clip-plane` (600.0 in KDR), while this port uses its own
    // camera's far plane, which it sizes from the level bounds -- tying the cube to the frustum it
    // actually has is what keeps it from clipping. Visually immaterial, because the cube is
    // camera-centered either way (`level/skybox.rs`'s module doc).
    let half_extent = (Camera::from_bounds(&bounds).far_plane() * 0.99 / 3.0_f32.sqrt()).max(1.0);
    let pieces = skybox::skybox_pieces([0.0, 0.0, 0.0], half_extent)
        .into_iter()
        .map(|piece| (piece, Floor::Sky));
    match assemble_static_level(assets, pieces, bounds, &shader, None) {
        Ok(assembly) => Some(assembly),
        Err(error) => {
            diagnostics.insert(format!("skybox {environment:?}: prepare failed: {error}"));
            None
        }
    }
}

/// Where the `.SKIN` piece materials (`hacker_body_shad` and its siblings) live. Engine-wide
/// content, not a per-level `.shader` -- a character's own material names never change with the
/// level it stands on, same reasoning as [`EFFECT_SHADER_PATH`].
const UNITS_SHADER_PATH: &str = "shaders.sys/units.shader";

/// Reads and parses `Models/<level>.grid`, once, into the shape both [`load_population`] and
/// [`GameScene::aim_camera_at_entry`] need. Every failure is reported through the returned
/// `String` rather than propagated: a level with no usable grid places nobody and cannot answer
/// `-entry N`, but still loads (mirrors [`load_effects`]'s own "every gap is diagnosed, none of
/// them fails the level" contract). The `String` always starts with either `"cannot read grid"`
/// or `"cannot parse grid"`, matched verbatim by `tests/debug_flags.rs`.
fn load_grid(assets: &Assets, level_name: &str) -> (Option<Grid>, Option<String>) {
    let bytes = match assets.grid_bytes(level_name) {
        Ok(bytes) => bytes,
        Err(error) => return (None, Some(format!("cannot read grid: {error}"))),
    };
    match Grid::parse(level_name, &bytes) {
        Ok(grid) => (Some(grid), None),
        Err(error) => (None, Some(format!("cannot parse grid: {error}"))),
    }
}

/// Result of [`load_population`]: every distinct skin+material set the level's population needs,
/// every placed body, a one-line human summary for the load report, and the squad this load ends
/// up with (see [`GameScene`]'s own `squad` field doc for how that is decided).
struct PopulationAssembly {
    kinds: Vec<CharacterKindInput>,
    characters: Vec<PlacedCharacterInstance>,
    summary: String,
    squad: Squad,
    /// M5.3: every body this load placed, reduced to `hex`/`team`/`section` -- see
    /// [`GameScene::population_placements`]'s own doc for why this is a slim projection of the
    /// whole placement list rather than a single pre-picked `Option<usize>` anchor.
    placements: Vec<PopulationPlacement>,
}

/// Upper bound for a per-body clip-RNG seed draw ([`Lehmer::next_below`]) -- comfortably under the
/// generator's own domain (`crate::logic::rng`'s private modulus, `2^31 - 2`), so the draw can
/// never reach `next_below`'s rejection loop pathologically. [`Lehmer::new`] folds any `u32` seed
/// into its valid range regardless, so this only needs to spread seeds widely, not cover the full
/// `u32` space.
const SEED_DRAW_RANGE: u32 = 1_000_000_000;

/// Degrees per clock-face hour (`360.0 / 12.0`), the M4.8 review's fix for
/// [`crate::logic::spawn_runtime::PlacedCharacter::facing`]: measured directly over every shipped
/// `direction` cell in all 31 levels' `Scripts/Spawn/*.txt` (1377 raw arc endpoints, min `1.0`, max
/// `12.0`, no exceptions) -- a 12-hour dial, not a bare angle. Reading the raw reading as DEGREES
/// (the M4.6 shape this replaces) put the whole population's facing inside one 12-degree sector;
/// reading it as RADIANS (considered and rejected at the time, `KNOWN_DIVERGENCES.md`'s M4.6 entry)
/// would have been narrower still (roughly 1/57th as wide), so neither previous argument singled
/// out "hour times 30" as the one alternative that actually spans a full 360 degrees the way the
/// shipped `"12-1, 4-6"`-style ranges suggest they are meant to. Still an assumption, not a
/// recovered fact: the renderer-side unit is nowhere in the corpus or the disassembly
/// (`spawn_runtime::resolve_direction`'s own doc) -- this is the measured DATA RANGE ruling out the
/// two units this port could otherwise have picked, not proof of which one the original used.
pub(super) const CLOCK_HOUR_DEGREES: f32 = 360.0 / 12.0;

/// A deterministic, level-name-derived seed for [`load_population`]'s shared spawn RNG
/// (`crate::logic::rng::Lehmer`). **Not a recovered fact**: the original's actual seeding source
/// at level load is unresolved (`Lehmer::new`'s own doc); this port picks a stable per-level seed
/// purely so a given map's population -- including which clip each body starts on -- is
/// reproducible run to run (needed for captures/tests), not a claim about the original's real
/// seed. FNV-1a 32-bit over the level name's bytes; any stable hash would do equally well.
fn level_population_seed(level_name: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in level_name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Resolves the level's whole population (M4.6): every body `crate::logic::spawn_runtime::populate`
/// places, turned into drawable [`PlacedCharacterInstance`]s against deduplicated
/// [`CharacterKindInput`]s.
///
/// Two spawn passes, combined (`crate::logic::spawn_runtime`'s own module doc, and the task brief
/// this milestone implements): first `phase == -1` (the level-load sentinel -- entries with an
/// EMPTY phase list), then `phase` itself (the caller's current campaign phase, `0` when no
/// `-phase` override was given). Both passes draw from the SAME [`Lehmer`] stream
/// ([`level_population_seed`]) AND the SAME [`Occupancy`], in that order, so the result is
/// deterministic per level+phase and the second pass can never claim a hex the first pass already
/// gave to somebody else (`oracle/KNOWN_DIVERGENCES.md`'s hex-occupancy entry).
///
/// [`Section::People`] and [`Section::Vehicles`] bodies are both drawn, by the same skinned-mesh
/// path -- a car, drone or gate is a full skinned model with a seven-action clip set in the
/// original too, only joined through `Scripts/species/vehicle.txt` instead of a `people.txt`
/// `animations` column ([`resolve_vehicle_body`]). Only [`Section::Traders`] is skipped outright
/// (no skin/species data exists for a trader identity, `spawn_runtime`'s own module doc). A body
/// of either drawn section whose skin/species/clip chain does not resolve is skipped and
/// diagnosed, never fails the level; the counts land in [`PopulationAssembly::summary`].
///
/// Weapon class is always [`WeaponClass::Freehands`] (`TODO(M5)`: no equipment-derived weapon class
/// resolution exists yet -- see `oracle/KNOWN_DIVERGENCES.md`), and a body's facing
/// (`PlacedCharacterInstance::facing_degrees`) is [`crate::logic::spawn_runtime::PlacedCharacter::facing`]
/// (a clock-face reading, `1.0..=12.0` measured across every shipped `direction` cell in all 31
/// levels -- see that field's own doc) turned into world degrees by [`CLOCK_HOUR_DEGREES`] (an
/// explicit assumption, see `KNOWN_DIVERGENCES.md`'s M4.6 entry for why "hour * 30" rather than the
/// raw reading itself).
///
/// # Squad carry-over (M4's last piece)
///
/// `incoming` is `Some` on every load [`GameScene::go_through_exit`] performs, `None` everywhere
/// else (see [`GameScene`]'s own `squad` field doc). When it is `Some`:
///
/// * this level's OWN `team == "player"` spawn-table rows are dropped from the ordinary population
///   ([`Squad::is_member`]) -- rendering them too would duplicate the carried squad on screen, the
///   task brief's own "no duplicates" requirement;
/// * the carried squad is placed on the destination's crossing hexes instead
///   ([`crate::logic::squad::land`], sharing the SAME [`Occupancy`] the two ordinary spawn passes
///   above just built, so a landing squad member cannot sit down on a hex an ordinary NPC already
///   claimed), then folded into the SAME per-body kind/clip resolution loop below, rather than a
///   second one;
/// * [`PopulationAssembly::squad`] is the SAME [`Squad`] handed in, unchanged.
///
/// When `incoming` is `None`, nothing about the ordinary population changes at all --
/// `team == "player"` rows render exactly as any other spawn-table row always has -- and
/// [`PopulationAssembly::squad`] is FORMED from them ([`Squad::form`]) so a later transition out of
/// THIS level has a squad to carry.
fn load_population(
    assets: &Assets,
    level_name: &str,
    grid: &Grid,
    phase: i32,
    incoming: Option<&IncomingSquad>,
    diagnostics: &mut BTreeSet<String>,
) -> PopulationAssembly {
    let carried_or_empty = || incoming.map_or_else(Squad::default, |value| value.squad.clone());
    let empty = |squad: Squad| PopulationAssembly {
        kinds: Vec::new(),
        characters: Vec::new(),
        summary: "none".to_owned(),
        squad,
        placements: Vec::new(),
    };
    let people = match PeopleTables::load(assets) {
        Ok(people) => people,
        Err(error) => {
            diagnostics.insert(format!("no population: {error}"));
            return empty(carried_or_empty());
        }
    };
    let table = match load_spawn_table(assets, level_name) {
        Ok(table) => table,
        Err(error) => {
            diagnostics.insert(format!("no population: cannot read spawn table: {error}"));
            return empty(carried_or_empty());
        }
    };
    let units_shader_bytes = match assets.environment_shader_bytes(UNITS_SHADER_PATH) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("no population: {UNITS_SHADER_PATH}: {error}"));
            return empty(carried_or_empty());
        }
    };
    let units_shader = match ShaderFile::parse_bytes(&units_shader_bytes) {
        Ok(shader) => shader,
        Err(error) => {
            diagnostics.insert(format!("no population: {UNITS_SHADER_PATH}: {error}"));
            return empty(carried_or_empty());
        }
    };

    // M4 phase A: what a body holds decides which `species/*.txt` COLUMN its clips come from
    // (`crate::logic::hold`). A table that will not load is diagnosed and replaced with an empty
    // one rather than failing the level -- every body then resolves to
    // `hold::EMPTY_HANDS_CLASS`, exactly the behavior this port had before the class existed.
    let item_tables = match ItemTables::load(assets) {
        Ok(tables) => tables,
        Err(error) => {
            diagnostics.insert(format!(
                "population: item tables unreadable ({error}); every body falls back to \
                 {:?} animations",
                hold::EMPTY_HANDS_CLASS
            ));
            ItemTables::default()
        }
    };
    // A spawn table's `hands` cell names an `item_sets.txt` SET, never an item directly
    // (`crate::logic::hold::hands_item_name`'s own doc measures this) -- without the sets no body
    // resolves a weapon at all, so an unreadable file is diagnosed the same way.
    let item_sets = match ItemSets::load(assets) {
        Ok(sets) => sets,
        Err(error) => {
            diagnostics.insert(format!(
                "population: item_sets.txt unreadable ({error}); every body falls back to \
                 {:?} animations",
                hold::EMPTY_HANDS_CLASS
            ));
            ItemSets::default()
        }
    };

    let mut rng = Lehmer::new(level_population_seed(level_name));
    // One shared `Occupancy` across BOTH spawn passes (not one per call) so the caller's own
    // campaign-phase pass never claims a hex the level-load sentinel pass already gave to
    // somebody else -- see `Occupancy`'s own doc for why this is this port's reconstruction of
    // whatever shared state the original's factory must have had.
    let mut occupied = Occupancy::new(grid.hexes.len());
    let initial = populate_into(&table, grid, &people, -1, &mut rng, &mut occupied);
    let this_phase = populate_into(&table, grid, &people, phase, &mut rng, &mut occupied);
    for problem in initial.problems.iter().chain(this_phase.problems.iter()) {
        diagnostics.insert(format!("population: {problem}"));
    }
    let all_placed: Vec<PlacedCharacter> = initial
        .placed
        .into_iter()
        .chain(this_phase.placed)
        .collect();

    let squad = match incoming {
        Some(value) => value.squad.clone(),
        None => Squad::form(&all_placed),
    };
    let mut squad_landed = 0usize;
    let placed_bodies: Vec<PlacedCharacter> = match incoming {
        Some(value) => {
            let mut bodies: Vec<PlacedCharacter> = all_placed
                .into_iter()
                .filter(|body| !Squad::is_member(body))
                .collect();
            let landing_hexes = value
                .landing_point
                .map(|point| CrossingPoints::from_grid(grid).hexes(point).to_vec())
                .unwrap_or_default();
            // SAME `occupied` set the two ordinary spawn passes above just built -- a landing
            // squad member must not sit down on a hex an ordinary NPC already claimed either.
            let landed = squad::land(&value.squad, grid, &landing_hexes, &mut occupied);
            squad_landed = landed.len();
            bodies.extend(landed);
            bodies
        }
        None => all_placed,
    };
    // M5.3: every body's `hex`/`team`/`section`, taken here -- before the loop below consumes
    // `placed_bodies` -- rather than tracked from `characters` as it fills: a body whose
    // skin/species/clip data fails to resolve still occupies a real hex and is still a fine
    // candidate for `GameScene::squad_anchor_hex` (or a future selection query), even though it
    // never becomes a drawn [`PlacedCharacterInstance`] (which itself carries neither `hex` nor
    // `team` at all -- `PlacedCharacterInstance`'s own doc).
    let placements: Vec<PopulationPlacement> = placed_bodies
        .iter()
        .map(|body| PopulationPlacement {
            hex: body.hex,
            team: body.team.clone(),
            section: body.section,
        })
        .collect();

    let mut kinds: Vec<CharacterKindInput> = Vec::new();
    let mut kind_cache: BTreeMap<String, usize> = BTreeMap::new();
    let mut clip_caches = ClipCaches {
        pools: BTreeMap::new(),
        clips: BTreeMap::new(),
    };
    let mut characters: Vec<PlacedCharacterInstance> = Vec::new();
    let (mut tech_skipped, mut trader_skipped, mut people_skipped) = (0usize, 0usize, 0usize);
    // Which species-matrix column each body ended up in, for the load summary -- the one place
    // the equipment-derived class is visible without a renderer attached.
    let mut class_counts: BTreeMap<WeaponClass, usize> = BTreeMap::new();

    let mut tech_drawn = 0usize;
    for placed in placed_bodies {
        match placed.section {
            // M4 phase 3: a `tech.txt` body is a full skinned model animated by the same
            // seven-action mechanism a person is, only joined through `species/vehicle.txt`
            // rather than through an `animations` column (`logic::people`'s module doc).
            Section::Vehicles => {
                if resolve_vehicle_body(
                    assets,
                    &units_shader,
                    &people,
                    &placed,
                    &mut kinds,
                    &mut kind_cache,
                    &mut clip_caches,
                    &mut rng,
                    &mut characters,
                    diagnostics,
                ) {
                    tech_drawn += 1;
                } else {
                    tech_skipped += 1;
                }
                continue;
            }
            // No skin/species table backs a trader identity (`spawn_runtime`'s own module doc).
            Section::Traders => {
                trader_skipped += 1;
                continue;
            }
            Section::People => {}
        }
        let Some(person) = people.people.get(&placed.person) else {
            // Defensive: `populate` already checked this name against `people.people` before
            // placing the body, so this is unreachable on real data -- kept as a diagnosed skip
            // rather than a panic/`.expect`, matching this crate's panic-free data paths.
            people_skipped += 1;
            diagnostics.insert(format!(
                "population: record {}: {:?} vanished from people.txt after placement",
                placed.record, placed.person
            ));
            continue;
        };
        let Some(kind) = resolve_character_kind(
            assets,
            &units_shader,
            &skin_logical_path(&person.skin),
            &mut kinds,
            &mut kind_cache,
            diagnostics,
        ) else {
            people_skipped += 1;
            continue;
        };
        // `sub_548020`: the item in this body's `hands` slot picks the species-matrix column AND
        // the prop drawn in that hand -- both come off the ONE `hold::held_item` resolution
        // (`logic::hold`'s module doc: the two halves are the same `sub_548020` call), so it runs
        // once here instead of once per consumer. Bodies with empty hands (or an item whose
        // `hold_type` selects nothing) stay in `Freehands`, which is what the whole population
        // used to be hardcoded to -- `hold::weapon_class_of`'s own fallback, spelled out.
        let held_item = hold::held_item(&item_sets, &item_tables, &placed);
        let class = held_item
            .as_ref()
            .and_then(|item| item.class)
            .unwrap_or(hold::EMPTY_HANDS_CLASS);
        *class_counts.entry(class).or_default() += 1;
        // M4 phase B: the prop is an ordinary character kind (same `.SKIN` reader, same
        // `units.shader` materials, same dedup by normalized path), so 20 bodies carrying one
        // weapon share ONE mesh/texture/index buffer. A prop whose skin does not resolve is
        // diagnosed by `resolve_character_kind` and leaves the body empty-handed on screen rather
        // than failing it.
        let held_kind = held_item
            .as_ref()
            .and_then(|item| item.skin_logical.as_deref())
            .and_then(|skin_logical| {
                resolve_character_kind(
                    assets,
                    &units_shader,
                    skin_logical,
                    &mut kinds,
                    &mut kind_cache,
                    diagnostics,
                )
            });
        let Some(idle_pools) = resolve_idle_pools(
            assets,
            &person.animations,
            class,
            &mut clip_caches,
            diagnostics,
        ) else {
            people_skipped += 1;
            continue;
        };
        let rng_seed = rng.next_below(SEED_DRAW_RANGE);
        characters.push(PlacedCharacterInstance {
            kind,
            clip_pool: idle_pools.stay,
            lazy_clip_pool: idle_pools.lazy,
            position: placed.position,
            facing_degrees: placed.facing * CLOCK_HOUR_DEGREES,
            rng_seed,
            held_kind,
        });
    }

    // How many bodies actually got a prop resolved into their hand (M4 phase B) -- the load
    // summary's only visible handle on the feature without a framebuffer. Counted off the
    // COMMITTED bodies, not incremented while resolving: a body whose clip pool fails to resolve
    // after its prop did is skipped entirely, and must not show up here.
    let held_drawn = characters
        .iter()
        .filter(|character| character.held_kind.is_some())
        .count();

    // In `WeaponClass::ALL` (shipped column) order, since `WeaponClass: Ord` follows it.
    let classes: Vec<String> = class_counts
        .iter()
        .map(|(class, count)| format!("{class:?}={count}"))
        .collect();
    let summary = format!(
        "{} bodies ({} kinds), {held_drawn} armed, {tech_drawn} tech drawn, \
         {tech_skipped} tech skipped, {trader_skipped} traders skipped, \
         {people_skipped} people skipped, squad={} ({squad_landed} landed), classes[{}]",
        characters.len(),
        kinds.len(),
        squad.len(),
        classes.join(" "),
    );
    PopulationAssembly {
        kinds,
        characters,
        summary,
        squad,
        placements,
    }
}

/// Turns one placed [`Section::Vehicles`] body into a drawable [`PlacedCharacterInstance`],
/// pushing it onto `characters`. `true` when the body was placed, `false` when any step of the
/// join failed (every failure is diagnosed; none is fatal to the level).
///
/// The chain is the original's, from `sub_444980` (see `crate::logic::people`'s module doc for the
/// disassembly this reads off):
///
/// ```text
/// spawn row -> tech.txt[sys_name] -> .skin cell -> species/vehicle.txt["vehicle name"]
///                                              -> ["Skin"]      -> animations/skins/vehicles/*.skin
///                                              -> Stay / Lazy   -> animations/anims/vehicles/*.skel
/// ```
///
/// The `.skin` cell is a KEY, never a filename -- resolving it as a filename picks a real but
/// WRONG model for three shipped identities (`mini_bus`, `armored_vechicle`,
/// `armored_vechicle_2`). What holds that down is
/// `tests/level_character.rs::a_placed_tech_body_draws_the_model_its_species_row_names`, which
/// compares the MESH a placed body was given against both candidate files;
/// `tests/logic_people.rs::tech_skin_is_a_species_key_not_a_skin_basename` only measures the trap
/// in the data (it re-derives the join itself, so it cannot see this function at all -- it stayed
/// green under a mutation that resolved the basename here).
#[allow(clippy::too_many_arguments)]
fn resolve_vehicle_body(
    assets: &Assets,
    units_shader: &ShaderFile,
    people: &PeopleTables,
    placed: &PlacedCharacter,
    kinds: &mut Vec<CharacterKindInput>,
    kind_cache: &mut BTreeMap<String, usize>,
    clip_caches: &mut ClipCaches,
    rng: &mut Lehmer,
    characters: &mut Vec<PlacedCharacterInstance>,
    diagnostics: &mut BTreeSet<String>,
) -> bool {
    let Some(tech) = people.tech.get(&placed.person) else {
        // Defensive, same reasoning as [`load_population`]'s own `people.people` lookup:
        // `populate` already checked this name against `people.tech` before placing the body.
        diagnostics.insert(format!(
            "population: record {}: {:?} vanished from tech.txt after placement",
            placed.record, placed.person
        ));
        return false;
    };
    let Some(vehicle) = people.vehicle_of(tech) else {
        diagnostics.insert(format!(
            "population: tech {:?}: skin key {:?} is no `vehicle name` in \
             Scripts/species/vehicle.txt or small_rat.txt",
            tech.sys_name, tech.skin
        ));
        return false;
    };
    let Some(kind) = resolve_character_kind(
        assets,
        units_shader,
        &vehicle_skin_logical_path(&vehicle.skin),
        kinds,
        kind_cache,
        diagnostics,
    ) else {
        return false;
    };
    let Some(idle_pools) =
        resolve_vehicle_idle_pools(assets, &tech.skin, vehicle, clip_caches, diagnostics)
    else {
        return false;
    };
    let rng_seed = rng.next_below(SEED_DRAW_RANGE);
    // M4-review correction: a vehicle drawing no prop is a decision of THIS function, not a shape
    // guaranteed by the data. Every `PlacedCharacter` carries all seven `ITEM_SLOTS` regardless of
    // its section (`logic::spawn_runtime::ITEM_SLOTS`), so a spawn row CAN put an item in a tech
    // body's `hands` -- no shipped one does (measured: all 194 tech bodies across the 31 shipped
    // tables have every slot empty at phase 0), and `tech.txt` has no `hold_type`/`hold_model`
    // wiring for one to be drawn with. So the answer stays `None`, but a modded table that arms a
    // vehicle is now told its items are being ignored instead of being dropped in silence.
    for slot in ignored_vehicle_item_slots(placed) {
        diagnostics.insert(format!(
            "population: tech {:?} (record {}): item slot {slot:?} is not drawn -- a tech.txt body \
             has no prop path (no hold_type/hold_model columns exist for it)",
            tech.sys_name, placed.record
        ));
    }
    characters.push(PlacedCharacterInstance {
        kind,
        clip_pool: idle_pools.stay,
        lazy_clip_pool: idle_pools.lazy,
        position: placed.position,
        facing_degrees: placed.facing * CLOCK_HOUR_DEGREES,
        rng_seed,
        held_kind: None,
    });
    true
}

/// The equipment slots a [`Section::Vehicles`] body carries something in -- i.e. exactly what
/// [`resolve_vehicle_body`]'s `held_kind: None` throws away. Empty on every one of the 194 tech
/// bodies the 31 shipped spawn tables place (measured at phase 0, both passes), which is why this
/// costs nothing on real data and exists only so that a modded table arming a vehicle produces a
/// diagnostic rather than silence.
fn ignored_vehicle_item_slots(placed: &PlacedCharacter) -> Vec<&'static str> {
    placed
        .items
        .iter()
        .filter(|(_, items)| !items.is_empty())
        .map(|(slot, _)| *slot)
        .collect()
}

/// Resolves (and caches, by normalized skin path) one [`CharacterKindInput`] for an already-built
/// logical `.SKIN` path. Callers pick the prefix: [`skin_logical_path`] for a `people.txt` body,
/// [`vehicle_skin_logical_path`] for a `tech.txt` one -- the engine keeps those two trees strictly
/// apart (see [`vehicle_skin_logical_path`]'s own doc for the four prefix globals and which
/// loader uses which). Several bodies sharing a skin resolve to the SAME kind index -- see
/// `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry for why this dedup matters. `None` on any unresolved
/// step (skin bytes missing, `.SKIN` parse/mesh-build failure); every step is diagnosed.
fn resolve_character_kind(
    assets: &Assets,
    units_shader: &ShaderFile,
    skin_logical: &str,
    kinds: &mut Vec<CharacterKindInput>,
    cache: &mut BTreeMap<String, usize>,
    diagnostics: &mut BTreeSet<String>,
) -> Option<usize> {
    let cache_key = skin_logical.to_lowercase();
    if let Some(&index) = cache.get(&cache_key) {
        return Some(index);
    }
    let skin_bytes = match assets.asset_bytes(skin_logical) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("population: skin {skin_logical:?}: {error}"));
            return None;
        }
    };
    let skin = match Skin::parse(skin_logical, &skin_bytes) {
        Ok(skin) => skin,
        Err(error) => {
            diagnostics.insert(format!("population: skin {skin_logical:?}: {error}"));
            return None;
        }
    };
    let mesh = match SkinMesh::build(&skin) {
        Ok(mesh) => mesh,
        Err(error) => {
            diagnostics.insert(format!("population: skin mesh {skin_logical:?}: {error}"));
            return None;
        }
    };

    let mut materials = Vec::with_capacity(mesh.pieces().len());
    for piece in mesh.pieces() {
        let definition = units_shader.definition(&piece.material);
        let material_state =
            definition.map_or_else(MaterialState::default, ShaderDef::material_state);
        let base = definition.and_then(ShaderDef::base_material);
        let (texture_key, texture) = match base {
            Some(base) => match assets.texture_rgba(&base.texture) {
                Ok(texture) => (base.texture.clone(), texture),
                Err(error) => {
                    diagnostics.insert(format!(
                        "character material {:?}: texture {:?}: {error}",
                        piece.material, base.texture
                    ));
                    (
                        "__kdr_checkerboard__".to_owned(),
                        DecodedTexture::checkerboard(),
                    )
                }
            },
            None => {
                diagnostics.insert(format!(
                    "character material {:?}: no usable base stage in {UNITS_SHADER_PATH}",
                    piece.material
                ));
                (
                    "__kdr_checkerboard__".to_owned(),
                    DecodedTexture::checkerboard(),
                )
            }
        };
        materials.push(CharacterKindMaterialInput {
            texture_key,
            texture,
            blend: material_state.blend,
            alpha_test: material_state.alpha_test,
        });
    }

    let index = kinds.len();
    kinds.push(CharacterKindInput {
        mesh: Arc::new(mesh),
        materials,
    });
    cache.insert(cache_key, index);
    Some(index)
}

/// Both idle pools one placed body needs (M4.9, `crate::level::skin_pass`'s module doc's "Idle
/// dispatch" section): the default `Action::Stay` pool and the occasional `Action::Lazy` fidget
/// `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll switches into.
/// The two caches [`resolve_idle_pools`] and [`resolve_action_pool`] thread through the whole
/// population loop: resolved clip POOLS keyed by `"<species path>\0<class>\0<action>"`, and the
/// individual `Clip`s those pools are made of keyed by normalized clip path (a clip named by
/// several species files, or by two cells of the SAME file, loads once). Bundled into one struct
/// rather than passed as two parameters purely to keep the call sites' arity readable.
struct ClipCaches {
    pools: BTreeMap<String, Arc<[Arc<Clip>]>>,
    clips: BTreeMap<String, Arc<Clip>>,
}

struct IdlePools {
    stay: Arc<[Arc<Clip>]>,
    /// May be empty -- `crate::level::skin_pass::IdleInstanceSetup::lazy_pool`'s own doc.
    lazy: Arc<[Arc<Clip>]>,
}

/// Resolves (and caches, by normalized species path + weapon class + action) both idle pools for
/// `species_path` (`people.txt`'s `animations` column): `Species::clips(SimpleStand, class, Stay)`
/// and `..Lazy)`, individually cached by normalized clip path too (a clip referenced by several
/// species files, or by both actions of the SAME file, loads once).
///
/// `class` is the column [`crate::logic::hold::weapon_class_of`] derived from what the body is
/// holding (M4 phase A) -- it used to be hardcoded to [`WeaponClass::Freehands`] here.
///
/// A species whose `Stay` cell is blank in the data (`Species::clips` returns empty -- the module
/// doc's `-` marker) falls back to its OWN `Lazy` pool for `Stay` too (diagnosed, not silent) --
/// see `oracle/KNOWN_DIVERGENCES.md`'s M4.9 entry for why: a body's default action always needs
/// SOMETHING to play, and `Lazy` is the only other pool this cell resolution ever has on hand.
/// `None` only when the species file itself does not resolve, or BOTH cells resolve to nothing
/// playable; a clip within either cell that individually fails to load is skipped (diagnosed)
/// rather than discarding the whole pool.
fn resolve_idle_pools(
    assets: &Assets,
    species_path: &str,
    class: WeaponClass,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Option<IdlePools> {
    let species_bytes = match assets.asset_bytes(species_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("population: species {species_path:?}: {error}"));
            return None;
        }
    };
    let species = match Species::parse(species_path, &species_bytes) {
        Ok(species) => species,
        Err(error) => {
            diagnostics.insert(format!("population: species {species_path:?}: {error}"));
            return None;
        }
    };
    let lazy = resolve_action_pool(
        assets,
        species_path,
        &species,
        class,
        Action::Lazy,
        caches,
        diagnostics,
    );
    let stay_own = resolve_action_pool(
        assets,
        species_path,
        &species,
        class,
        Action::Stay,
        caches,
        diagnostics,
    );
    let stay = if stay_own.is_empty() {
        if !lazy.is_empty() {
            diagnostics.insert(format!(
                "population: species {species_path:?}: SimpleStand/{class:?}/Stay cell is empty, \
                 falling back to its Lazy pool as the default idle action too"
            ));
        }
        Arc::clone(&lazy)
    } else {
        stay_own
    };
    if stay.is_empty() {
        diagnostics.insert(format!(
            "population: species {species_path:?}: neither its SimpleStand/{class:?}/Stay nor \
             Lazy cell resolved any clip"
        ));
        return None;
    }
    Some(IdlePools { stay, lazy })
}

/// Resolves (and caches, by normalized species path + `class` + `action`) one `(SimpleStand,
/// class, action)` cell's clip pool -- shared by [`resolve_idle_pools`]'s `Stay` and `Lazy`
/// fetches. May return an empty pool (the cell reads `-`/blank in the data, or every named clip
/// individually failed to load); the caller decides what an empty result means for that action.
///
/// `class` is part of the cache key, not just the lookup: the same species file feeds a
/// rifle-carrying body and a bare-handed one on the same level, and they must not share a pool.
fn resolve_action_pool(
    assets: &Assets,
    species_path: &str,
    species: &Species,
    class: WeaponClass,
    action: Action,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Arc<[Arc<Clip>]> {
    resolve_clip_pool(
        assets,
        format!("{}\0{class:?}\0{action:?}", species_path.to_lowercase()),
        species.clips(Stance::SimpleStand, class, action),
        clip_logical_path,
        caches,
        diagnostics,
    )
}

/// Both idle pools one placed VEHICLE needs, from its `species/vehicle.txt` row: `Stay`, with the
/// same `Stay`-empty -> `Lazy` fallback [`resolve_idle_pools`] applies to people (M4.9). A vehicle
/// row has no weapon-class dimension at all (`VehicleAnim`'s own doc), so unlike the bipedal
/// resolver this one takes no [`WeaponClass`] and reads the action columns directly.
///
/// `None` only when neither cell resolves a single playable clip. A clip that individually fails
/// to load is dropped and diagnosed, never fatal to the row -- that is what `sub_447200` does:
/// it splits the cell on `", .;\t"` ([`crate::model::species`]'s `CLIP_CELL_DELIMITERS`, where the
/// splitting half of this now lives), skips any token whose first byte is `-`, loads each
/// remaining one, and increments its clip counter ONLY when the resource handle came back non-null
/// -- stopping at nine loaded clips ([`MAX_CLIPS_PER_CELL`]). So a `.SKEL` the data names but the
/// tree never shipped simply leaves the vehicle with one clip fewer.
///
/// **Corrected in the M4 review:** this paragraph used to describe the original's tokenizer while
/// the port split on `,` alone, ignored the `-` prefix rule (it dropped only a token that WAS `-`)
/// and had no bound at all. All three now match, and the first of them was not cosmetic -- see
/// [`crate::model::species::parse_cell`] for the four shipped cells it was silently mangling.
fn resolve_vehicle_idle_pools(
    assets: &Assets,
    tech_skin: &str,
    vehicle: &VehicleAnim,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Option<IdlePools> {
    let pool = |action: Action, clips: &[String], caches: &mut ClipCaches, diagnostics: &mut _| {
        resolve_clip_pool(
            assets,
            format!("vehicle\0{}\0{action:?}", vehicle.name.to_lowercase()),
            clips,
            vehicle_clip_logical_path,
            caches,
            diagnostics,
        )
    };
    let lazy = pool(Action::Lazy, &vehicle.lazy, caches, diagnostics);
    let stay_own = pool(Action::Stay, &vehicle.stay, caches, diagnostics);
    let stay = if stay_own.is_empty() {
        if !lazy.is_empty() {
            diagnostics.insert(format!(
                "population: vehicle {tech_skin:?}: Stay cell is empty, falling back to its Lazy \
                 pool as the default idle action too"
            ));
        }
        Arc::clone(&lazy)
    } else {
        stay_own
    };
    if stay.is_empty() {
        diagnostics.insert(format!(
            "population: vehicle {tech_skin:?}: neither its Stay nor its Lazy cell resolved any \
             clip"
        ));
        return None;
    }
    Some(IdlePools { stay, lazy })
}

/// How many clips one cell can contribute to a pool. Both of the original's clip-cell loaders
/// (`sub_446FC0` for a bipedal `species/*.txt` cell, `sub_447200` for a `vehicle.txt` action cell)
/// end their tokenizer loop on `while (next != -1 && v4 < 9)`, where `v4` counts only the tokens
/// whose resource handle came back NON-NULL -- so the bound is nine LOADED clips, not nine tokens,
/// and a token that fails to load costs the cell nothing. Read off the decompilation of both
/// functions, not inferred.
///
/// Inert on the shipped corpus (measured: the widest cell anywhere is 8 clips in a bipedal file
/// and 6 in a vehicle row), so this is faithfulness, not behaviour -- but it is the difference
/// between reproducing the original's array bound and hoping no data ever reaches it.
const MAX_CLIPS_PER_CELL: usize = 9;

/// The shared body of [`resolve_action_pool`] and [`resolve_vehicle_idle_pools`]: load every clip
/// `references` names under `logical_path`'s prefix, caching the pool under `cache_key` and each
/// individual clip under its own normalized path (a clip named by two cells, or by a species file
/// and a vehicle row, loads once). A clip that fails to read or parse is diagnosed and skipped --
/// see [`resolve_vehicle_idle_pools`] for the `sub_447200` behaviour this reproduces -- and the
/// pool stops growing at [`MAX_CLIPS_PER_CELL`] successfully loaded clips, exactly where the
/// original's own loop stops.
fn resolve_clip_pool(
    assets: &Assets,
    cache_key: String,
    references: &[String],
    logical_path: fn(&str) -> String,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Arc<[Arc<Clip>]> {
    if let Some(pool) = caches.pools.get(&cache_key) {
        return Arc::clone(pool);
    }
    let mut clips = Vec::with_capacity(references.len());
    for reference in references {
        // `v4 < 9`: the original stops consuming tokens once nine of them have LOADED.
        if clips.len() == MAX_CLIPS_PER_CELL {
            break;
        }
        let clip_logical = logical_path(reference);
        let clip_key = clip_logical.to_lowercase();
        if let Some(existing) = caches.clips.get(&clip_key) {
            clips.push(Arc::clone(existing));
            continue;
        }
        let clip_bytes = match assets.asset_bytes(&clip_logical) {
            Ok(bytes) => bytes,
            Err(error) => {
                diagnostics.insert(format!("population: clip {clip_logical:?}: {error}"));
                continue;
            }
        };
        let skel = match Skel::parse(&clip_logical, &clip_bytes) {
            Ok(skel) => skel,
            Err(error) => {
                diagnostics.insert(format!("population: clip {clip_logical:?}: {error}"));
                continue;
            }
        };
        let clip = Arc::new(Clip::from_skel(skel));
        caches.clips.insert(clip_key, Arc::clone(&clip));
        clips.push(clip);
    }
    let pool: Arc<[Arc<Clip>]> = Arc::from(clips);
    caches.pools.insert(cache_key, Arc::clone(&pool));
    pool
}

impl GpuScene for GameScene {
    fn tick(&mut self, dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        if let Some(error) = self.gpu_error.take() {
            self.captured = false;
            return SceneCmd::Switch(Self::diagnostic_node(
                self.assets.clone(),
                format!("level {:?} GPU error: {error}", self.level_name),
            ));
        }
        self.camera.update(self.pressed.input(), dt.as_secs_f32());
        // M2.6: real elapsed time advances the level clock every tick, mirroring the original's
        // own per-frame `dword_70D960 += elapsed seconds` accumulator (recon
        // `ANIMATION-AND-COLOR.md`'s Q1). `set_clock_seconds` overrides this for deterministic
        // tests/captures.
        self.clock_seconds += dt.as_secs_f32();
        SceneCmd::Redraw
    }

    fn on_event(&mut self, event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        match event {
            UiEvent::Key {
                code,
                state,
                repeat: _,
            } => {
                let pressed = state == UiElementState::Pressed;
                self.pressed.set(code, pressed);
                if pressed && code == KeyCode::KeyR {
                    self.camera.reset();
                }
                if pressed && code == KeyCode::KeyF {
                    // M2.4: cycles the original's "roof" toggle. Unlike the original, this is not
                    // gated by camera zoom -- the port shows or hides the upper floor at any
                    // distance (product decision in the M2.4 plan).
                    self.floor_visibility = match self.floor_visibility {
                        FloorVisibility::All => FloorVisibility::GroundOnly,
                        FloorVisibility::GroundOnly => FloorVisibility::All,
                    };
                }
                if pressed && code == KeyCode::KeyG {
                    // M5.3: toggles the debug tactical hex overlay (`level/grid_pass.rs`). The
                    // actual layer content is computed lazily, in `render`, the first time the
                    // current `GridOverlayKey` is not already cached -- see `Self::grid_overlay`'s
                    // own doc. Visibility alone (with the cache unchanged) still needs a push to
                    // the GPU -- toggling off must actually clear what is drawn -- so this marks
                    // the overlay dirty either way.
                    self.grid_overlay_visible = !self.grid_overlay_visible;
                    self.grid_overlay_dirty = true;
                }
                if pressed && code == KeyCode::Escape {
                    // Escape releases the mouse first and only leaves the level once it is already
                    // free. Going straight to the menu made the pointer feel trapped: the one key
                    // that frees it also threw away the level you were inspecting.
                    let was_captured = self.captured;
                    self.captured = false;
                    self.pressed.clear();
                    if was_captured {
                        return SceneCmd::Redraw;
                    }
                    return SceneCmd::Switch(SceneNode::Canvas(Box::new(MenuScene::open(
                        self.assets.clone(),
                        "MainMenu",
                    ))));
                }
                if pressed {
                    // M3: the number row leaves through the level's own `exit_N` slots. Free of
                    // any other binding (WASDQE moves, R/F/Escape above are all letters), unlike
                    // those this can switch away from the current `GameScene` entirely.
                    if let Some(slot) = digit_exit_slot(code) {
                        return self.go_through_exit(slot);
                    }
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } => {
                self.captured = true;
                SceneCmd::Redraw
            }
            UiEvent::RelativeMouseMotion { delta } if self.captured => {
                let (x, y) = delta;
                if x.is_finite() && y.is_finite() {
                    self.camera.look((x as f32) * 0.003, -(y as f32) * 0.003);
                }
                SceneCmd::Redraw
            }
            UiEvent::Wheel(delta) => {
                let units = match delta {
                    UiWheelDelta::Lines(_, y) => y,
                    UiWheelDelta::Pixels(_, y) => (y / 120.0) as f32,
                };
                self.camera.adjust_speed_from_wheel(units);
                SceneCmd::Redraw
            }
            UiEvent::Focused(false) => {
                self.captured = false;
                self.pressed.clear();
                SceneCmd::Redraw
            }
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, _ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>) {
        if self.gpu_error.is_some() {
            clear_error_frame(frame);
            return;
        }
        if self.gpu.is_none() {
            match GpuLevel::create(frame, &self.prepared) {
                Ok(gpu) => self.gpu = Some(gpu),
                Err(error) => {
                    self.gpu_failure(error, frame);
                    return;
                }
            }
        }
        // M5.3: recomputed only when the CURRENT key (`Self::squad_anchor_hex`, today's only
        // input) disagrees with whatever `Self::grid_overlay` was last cached under -- see
        // `GridOverlayKey`'s own doc for why this is a named key rather than an
        // ever-Some-after-the-first-call cache. A key miss also marks the overlay dirty: the
        // CONTENT changed, so the GPU needs the new content regardless of `grid_overlay_visible`.
        let current_key = GridOverlayKey {
            anchor: self.squad_anchor_hex(),
        };
        if self.grid_overlay.as_ref().map(|(key, _)| *key) != Some(current_key) {
            self.grid_overlay = Some((current_key, self.grid_overlay_layers()));
            self.grid_overlay_dirty = true;
        }
        if let Some(gpu) = &mut self.gpu {
            // Pushed only when `Self::grid_overlay_dirty` -- set by `KeyG` and by the cache-key
            // miss above, cleared here once acted on. `GpuLevel::set_grid_overlay` only records
            // the content; `GpuLevel::render`'s own next call is what actually uploads and draws
            // it (that method's own "caller sets, `render` uploads" doc).
            if self.grid_overlay_dirty {
                let layers = if self.grid_overlay_visible {
                    self.grid_overlay
                        .as_ref()
                        .map(|(_, layers)| layers.clone())
                        .unwrap_or_default()
                } else {
                    GridOverlayLayers::default()
                };
                gpu.set_grid_overlay(layers);
                self.grid_overlay_dirty = false;
            }
            if let Err(error) = gpu.render(
                frame,
                &self.prepared,
                &self.camera,
                self.floor_visibility,
                self.clock_seconds,
                self.gamma,
            ) {
                self.gpu_failure(error, frame);
            }
        }
    }

    fn cursor_mode(&self) -> CursorMode {
        if self.captured {
            CursorMode::Captured
        } else {
            CursorMode::Released
        }
    }
}

struct DiagnosticScene {
    assets: Rc<Assets>,
    message: String,
}

impl Scene for DiagnosticScene {
    fn on_event(&mut self, event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        match event {
            UiEvent::Key {
                state: UiElementState::Pressed,
                ..
            }
            | UiEvent::MouseDown
            | UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } => SceneCmd::Switch(SceneNode::Canvas(Box::new(MenuScene::open(
                self.assets.clone(),
                "MainMenu",
            )))),
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        ctx.text
            .draw_str(&mut canvas, 32, 48, "Level load error", 28.0, 0xFFFF_6060);
        for (line, text) in self.message.lines().enumerate() {
            ctx.text.draw_str(
                &mut canvas,
                32,
                96 + line as i32 * 24,
                text,
                16.0,
                0xFFFF_FFFF,
            );
        }
        ctx.text.draw_str(
            &mut canvas,
            32,
            560,
            "Back (any key or mouse button)",
            18.0,
            0xFFFF_FFFF,
        );
        canvas
    }
}

fn clear_error_frame(frame: &mut GpuFrame<'_>) {
    let _pass = frame
        .encoder
        .begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("level GPU error clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: frame.color,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.65,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::document::{EffectPlacement, ObjectPlacement};
    use crate::level::gpu::StageSource;
    use crate::level::shader::{BlendFactor, BlendMode};
    use crate::logic::grid::{Hex, HexProperty};
    use skin_ui::audio::SilentPlayer;
    use skin_ui::text::{TextRenderer, BUNDLED_FONT};
    use std::path::PathBuf;
    use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
    use vis_mesh::mesh::{Mesh, MeshNode, RawPiece};
    use vis_mesh::RenderPiece;

    fn identity() -> Matrix3 {
        Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ])
    }

    #[test]
    fn projects_serialized_object_placement_before_non_commuting_shared_root_world() {
        let placement_world = Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 4.0, 5.0, 6.0, 1.0,
        ]);
        // Shared assets often contain this coordinate-system conversion at their root.  Applying
        // the serialized placement after it would leave the placement translation unconverted.
        let shared_root_world = Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 10.0, 20.0, 30.0, 1.0,
        ]);
        let mesh = Mesh {
            name: "shared".into(),
            nodes: vec![MeshNode {
                name: "root".into(),
                parent: None,
                rest_rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
                rest_translation: Vector3([0.0, 0.0, 0.0]),
                pre_rotate: identity(),
                pre_translate: identity(),
                post_transform: shared_root_world,
            }],
            materials: vec![],
            poly_groups: vec![],
            raw_pieces: vec![RawPiece {
                name: "triangle".into(),
                node_index: 0,
                material_index: u32::MAX,
                vertices: vec![
                    Point3([0.0, 0.0, 0.0]),
                    Point3([2.0, 0.0, 0.0]),
                    Point3([0.0, 4.0, 0.0]),
                ],
                normals: vec![],
                tex_coords: vec![Point2([0.0, 0.0]); 3],
                indices: vec![0, 1, 2],
            }],
        };
        let document = LevelDocument {
            shared_meshes: vec![mesh],
            static_meshes: vec![],
            deferred_object_placements: vec![],
            effect_placements: vec![],
            deferred_effect_placements: vec![],
            object_placements: vec![ObjectPlacement {
                path: "root/general/floors/floor1/object/StaticObj".into(),
                shared_mesh_index: 0,
                world: placement_world,
                properties: vec![],
            }],
            basis: None,
            lightmap: None,
            sections: vec![],
            consumed: 0,
        };

        let renders = project_static_and_placed_meshes(&document);
        assert_eq!(renders.len(), 1);
        assert_eq!(
            renders[0].pieces[0].world,
            mat_mul(&placement_world, &shared_root_world)
        );
        assert_eq!(renders[0].bounds.center, [15.0, 13.0, 24.0]);
        assert_eq!(renders[0].bounds.half, [1.0, 2.0, 0.0]);
    }

    #[test]
    fn missing_level_shader_uses_empty_material_set_and_reports_it() {
        let assets = Assets::new(std::env::temp_dir().join("kdr-missing-level-shader"));
        let mut diagnostics = BTreeSet::new();
        let shader = load_level_shader_or_fallback(&assets, "fixture", &mut diagnostics)
            .expect("a missing shader file is a resource fallback");

        assert!(shader.definitions.is_empty());
        assert_eq!(
            diagnostics,
            BTreeSet::from([
                "missing shader \"shaders/fixture.shader\"; using empty material set".to_owned()
            ])
        );
    }

    #[test]
    fn empty_shader_assembles_missing_material_as_checkerboard_with_diagnostic() {
        let assets = Assets::new(std::env::temp_dir().join("kdr-empty-shader-assembly"));
        let piece = RenderPiece {
            name: "fixture-piece".to_owned(),
            positions: vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ],
            normals: Vec::new(),
            tex_coords: vec![Point2([0.0, 0.0]); 3],
            lightmap_uv: Vec::new(),
            indices: vec![0, 1, 2],
            material_name: Some("missing/material".to_owned()),
            world: Matrix3([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]),
        };
        let assembly = assemble_static_level(
            &assets,
            vec![(piece, Floor::Unassigned)],
            Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
            &ShaderFile::default(),
            None,
        )
        .expect("missing shader material is a render fallback");

        assert_eq!(assembly.prepared.draws.len(), 1);
        assert_eq!(
            assembly.prepared.textures.as_ref(),
            [DecodedTexture::checkerboard()]
        );
        assert_eq!(assembly.fallback_count, 1);
        assert_eq!(
            assembly.diagnostics,
            BTreeSet::from(["no usable base material \"missing/material\"".to_owned()])
        );
    }

    /// A 1x1 atlas standing in for the level's baked lightmap. Its single texel is deliberately
    /// dark, which is what makes the divergence measurable rather than cosmetic.
    fn dark_atlas() -> DecodedTexture {
        DecodedTexture {
            width: 1,
            height: 1,
            rgba: vec![21, 24, 40, 255],
            shipped_mips: Vec::new(),
        }
    }

    fn triangle_piece(material: &str, lightmap_uv: Vec<Point2>) -> RenderPiece {
        RenderPiece {
            name: material.to_owned(),
            positions: vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ],
            normals: Vec::new(),
            tex_coords: vec![Point2([0.0, 0.0]); 3],
            lightmap_uv,
            indices: vec![0, 1, 2],
            material_name: Some(material.to_owned()),
            world: identity(),
        }
    }

    /// Recon (`recon/annotations/kdgame.jsonl` @ `0x4B3900`): the original has THREE stage-draw
    /// drivers and they are not equivalent. Level geometry (`general/basis`) reaches
    /// `sub_4B4020`, which draws every stage including type 3 (`$lightmap`). Meshes reach
    /// `sub_4B3900`/`sub_4B40D0`, and both SKIP a type-3 stage outright and set the material's
    /// `+1836` to `-1`, which also disables the folded base+lightmap pair in `sub_4B36B0`. So no
    /// placed object ever receives the atlas, however its material is written.
    ///
    /// This port cannot express that as a draw-path split, but it does not need to: the same
    /// distinction is already in the data. `general/basis` is the only container that carries a
    /// second UV set, so an empty `lightmap_uv` IS "the original would have drawn this through the
    /// mesh driver". Before the fix, such a piece kept `lightmapped: true` and multiplied the whole
    /// surface by the single texel its zeroed `lm_uv` addresses.
    #[test]
    fn a_placed_mesh_never_receives_the_folded_lightmap() {
        let assets = Assets::new(std::env::temp_dir().join("kdr-placed-mesh-lightmap"));
        let shader = ShaderFile::parse(
            "prop {\n {\n  map textures/prop.tga\n  blendFunc ONE ZERO\n }\n \
             {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
        )
        .expect("fixture shader parses");
        let assembly = assemble_static_level(
            &assets,
            vec![(triangle_piece("prop", Vec::new()), Floor::Unassigned)],
            Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
            &shader,
            Some(dark_atlas()),
        )
        .expect("assembles");

        assert_eq!(assembly.prepared.draws.len(), 1);
        assert!(
            !assembly.prepared.draws[0].state.lightmapped,
            "a mesh with no second UV set must not be modulated by the atlas"
        );
    }

    /// The same rule for the general multipass path: the `$lightmap` stage is dropped, not kept as
    /// a stage that samples the atlas at (0,0). `PosterPic_2Shad` (h_house's "NPD POLICE"
    /// billboard) is exactly this shape and is the placement that made the divergence visible.
    #[test]
    fn a_placed_mesh_drops_the_lightmap_stage_of_a_multipass_material() {
        let assets = Assets::new(std::env::temp_dir().join("kdr-placed-mesh-multipass"));
        let shader = ShaderFile::parse(
            "billboard {\n {\n  map textures/poster.tga\n  blendFunc ONE ZERO\n }\n \
             {\n  map textures/scanline.tga\n  blendFunc DST_COLOR ONE\n }\n \
             {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
        )
        .expect("fixture shader parses");
        let assembly = assemble_static_level(
            &assets,
            vec![(triangle_piece("billboard", Vec::new()), Floor::Unassigned)],
            Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
            &shader,
            Some(dark_atlas()),
        )
        .expect("assembles");

        assert_eq!(assembly.prepared.draws.len(), 1);
        let sources: Vec<StageSource> = assembly.prepared.draws[0]
            .stages
            .iter()
            .map(|stage| stage.source)
            .collect();
        assert!(
            !sources.contains(&StageSource::Lightmap),
            "the mesh driver skips a type-3 stage entirely; got {sources:?}"
        );
        assert_eq!(sources.len(), 2, "the other two stages still draw");
    }

    /// The other half of the same rule, and the reason this is not simply "stop applying the
    /// atlas": `general/basis` geometry DOES carry a second UV set and DOES take the lightmap,
    /// through `sub_4B4020`. A regression here would flatten every wall and floor in the game.
    #[test]
    fn basis_geometry_with_a_second_uv_set_still_takes_the_lightmap() {
        let assets = Assets::new(std::env::temp_dir().join("kdr-basis-lightmap"));
        let shader = ShaderFile::parse(
            "wall {\n {\n  map textures/wall.tga\n  blendFunc ONE ZERO\n }\n \
             {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
        )
        .expect("fixture shader parses");
        let piece = triangle_piece(
            "wall",
            vec![
                Point2([0.25, 0.25]),
                Point2([0.75, 0.25]),
                Point2([0.25, 0.75]),
            ],
        );
        let assembly = assemble_static_level(
            &assets,
            vec![(piece, Floor::Numbered(1))],
            Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
            &shader,
            Some(dark_atlas()),
        )
        .expect("assembles");

        assert_eq!(assembly.prepared.draws.len(), 1);
        assert!(
            assembly.prepared.draws[0].state.lightmapped,
            "level geometry keeps the atlas"
        );
    }

    #[test]
    fn a_single_stage_clampmap_material_gets_clamp_addressing_through_the_legacy_path() {
        // Review finding: every shipped skybox face is exactly this shape -- one stage, `clampmap`,
        // no `$lightmap` stage -- so `stage_list().folds_to_lightmap_pair()` is `false` (that
        // predicate only ever runs on a two-stage sequence) AND `stages.len() <= 1`, which routes
        // it through `PiecePlan::Legacy`/`prepare_draw`. Before the fix, `MaterialState` had no
        // `clamp` field at all and `prepare_draw` hard-coded `clamp: false`, so this always came
        // out `false` regardless of the `clampmap` directive -- REPEAT addressing for what should
        // be clamp-to-edge.
        let assets = Assets::new(std::env::temp_dir().join("kdr-clampmap-legacy-path"));
        let shader = ShaderFile::parse("env/wall {\n {\n  clampmap textures/sky.tga\n }\n}\n")
            .expect("fixture shader parses");
        let piece = RenderPiece {
            name: "env/wall".to_owned(),
            positions: vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ],
            normals: Vec::new(),
            tex_coords: vec![Point2([0.0, 0.0]); 3],
            lightmap_uv: Vec::new(),
            indices: vec![0, 1, 2],
            material_name: Some("env/wall".to_owned()),
            world: identity(),
        };
        let assembly = assemble_static_level(
            &assets,
            vec![(piece, Floor::Sky)],
            Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
            &shader,
            None,
        )
        .expect("single-stage clampmap material still assembles");

        assert_eq!(assembly.prepared.draws.len(), 1);
        // `folds_lightmap: true` confirms this draw took the legacy path (not the general
        // multipass path), which is exactly the routing this finding is about.
        assert!(assembly.prepared.draws[0].folds_lightmap);
        assert!(assembly.prepared.draws[0].stages[0].clamp);
    }

    #[test]
    fn load_skybox_records_a_diagnostic_when_the_level_has_no_levels_txt_row() {
        // Review finding: `environment_shader_name`'s `None` (this function's own doc comment
        // lists it as one of four TOLERATED reasons there is no skybox) used to be propagated with
        // a bare `?`, recording nothing -- contradicting this function's own doc comment, which
        // promises every tolerated reason is recorded in `diagnostics`. Concretely this is
        // `suburbia_night`, the one shipped map with no `levels.txt` row at all.
        let base = std::env::temp_dir().join("kdr-skybox-no-levels-txt-row");
        let scripts_dir = base.join("Data_unpacked/kdr_scripts/Scripts");
        std::fs::create_dir_all(&scripts_dir).expect("create fixture scripts dir");
        std::fs::write(
            scripts_dir.join("levels.txt"),
            "level\tepisode\tLongshot\nh_house\t0\tshaders.sys/environment_new/down_city\n",
        )
        .expect("write fixture levels.txt");
        let assets = Assets::new(base);
        let mut diagnostics = BTreeSet::new();

        let sky = load_skybox(
            &assets,
            "suburbia_night",
            Obb3::aabb([0.0; 3], [1.0; 3]),
            &mut diagnostics,
        );

        assert!(sky.is_none());
        assert_eq!(diagnostics.len(), 1);
        let message = diagnostics.iter().next().unwrap();
        assert!(
            message.starts_with("no skybox:"),
            "expected a recorded diagnostic, got {diagnostics:?}"
        );
    }

    /// The particle rows of the shipped `3DEffects.txt`, verbatim apart from the CP1251
    /// description column (replaced by an ASCII placeholder — this port never reads it).
    const PARTICLE_TABLE: &str = "small_flame\tdescription\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\tSizeBegin=0.05\tSizeRnd=0.05\tSizeRange=0.04\tLifeTime=1.8\tTurnsNum=-1\tReduceTime=3.0\n\
heavy_smoke_1\tdescription\t1\n\
\t\t\tHeavySmokeEffect\tsmoke\t\t0\tBirthRange=0.2\tVel=0.2,0.2, 1.3\tAccel=-0.3, -0.3, 0.1\tSizeBegin=0.1\tSizeRnd=0.2\tSizeRange=0.4\tLifeTime=5.0\tMaxPartNum=30\n\
firefly\tdescription\t1\n\
\t\t\tFlyEffect\tfire_fly\t\t0\tSize=0.01\tSizeRnd=0.005\tMaxPartNum=20\tMinRadius=0.2\tRadiusRange=0.4\tMinVel=3.0, 3.0, 1.0\n\
broken_flame\tdescription\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\n";

    /// Two of the five shipped particle materials, spelled as `Shaders.sys/effects.shader` spells
    /// them: they differ in blend AND in alpha test, which is exactly what a single shared
    /// material (the halo model) would lose.
    const PARTICLE_SHADER: &str = "fire\n{\n{\nblendfunc src_alpha one\nclampmap textures.sys/fire.tga\nrgbGen vertex\n}\n}\n\
smoke\n{\n{\nblendfunc blend\nclampmap textures.sys/smoke.tga\nalphafunc gt0\nalphaGen vertex\n}\n}\n";

    /// `box_origin` is the record matrix's translation, i.e. the corner of the editor's unit box.
    /// The effect itself lands at `box_origin + (0.5, 0.5, 0.5)` — the box's centre, which is what
    /// `sub_4385F0` computes (see `EffectPlacement::position`).
    fn effect_placement(system: &str, box_origin: [f32; 3]) -> EffectPlacement {
        let mut world = identity();
        world.0[12] = box_origin[0];
        world.0[13] = box_origin[1];
        world.0[14] = box_origin[2];
        EffectPlacement {
            path: format!("root/general/floors/floor1/effect/{system}"),
            system: system.to_owned(),
            floor: Some(1),
            color: None,
            world,
        }
    }

    fn document_placing(placements: Vec<EffectPlacement>) -> LevelDocument {
        LevelDocument {
            shared_meshes: vec![],
            static_meshes: vec![],
            deferred_object_placements: vec![],
            effect_placements: placements,
            deferred_effect_placements: vec![],
            object_placements: vec![],
            basis: None,
            lightmap: None,
            sections: vec![],
            consumed: 0,
        }
    }

    /// A 1x1 opaque white uncompressed 32-bit TGA — the smallest thing `Assets::texture_rgba` will
    /// decode, so a fixture can exercise material resolution without shipping a real sprite.
    fn one_pixel_tga() -> Vec<u8> {
        let mut bytes = vec![0u8; 18];
        bytes[2] = 2;
        bytes[12] = 1;
        bytes[14] = 1;
        bytes[16] = 32;
        bytes[17] = 0x20;
        bytes.extend_from_slice(&[255, 255, 255, 255]);
        bytes
    }

    /// Lays out a game directory holding just the effect table, the effect shader and its two
    /// sprite textures, in the overlay directories `Assets` indexes.
    fn particle_fixture_assets(name: &str) -> Assets {
        let base = std::env::temp_dir().join(name);
        let scripts = base.join("Data_unpacked/kdr_scripts/Scripts/Effects");
        let shaders = base.join("Data_unpacked/kdr_textures/Shaders.sys");
        let textures = base.join("Data_unpacked/kdr_textures/textures.sys");
        std::fs::create_dir_all(&scripts).expect("create fixture scripts dir");
        std::fs::create_dir_all(&shaders).expect("create fixture shaders dir");
        std::fs::create_dir_all(&textures).expect("create fixture textures dir");
        std::fs::write(scripts.join("3DEffects.txt"), PARTICLE_TABLE).expect("write fixture table");
        std::fs::write(shaders.join("effects.shader"), PARTICLE_SHADER)
            .expect("write fixture shader");
        for sprite in ["fire.tga", "smoke.tga"] {
            std::fs::write(textures.join(sprite), one_pixel_tga()).expect("write fixture sprite");
        }
        Assets::new(base)
    }

    /// The whole wiring in one pass: a placement resolves to a system, the system sits at the
    /// placement's world position, and its material carries that material's OWN blend and alpha
    /// test rather than one shared setting.
    #[test]
    fn placed_particle_systems_reach_the_loader_with_their_own_material() {
        let assets = particle_fixture_assets("kdr-particles-fixture");
        let document = document_placing(vec![
            effect_placement("small_flame", [1.0, 2.0, 3.0]),
            effect_placement("heavy_smoke_1", [-4.0, 5.0, 6.0]),
        ]);
        let mut diagnostics = BTreeSet::new();

        let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

        let names: Vec<&str> = effects
            .particles
            .iter()
            .map(|placed| placed.system_name.as_str())
            .collect();
        assert_eq!(names, ["small_flame", "heavy_smoke_1"]);
        // Fire has no acceleration and its particles are all born at the effect's origin, so at the
        // level clock's own zero every sprite of it sits exactly on the placement -- which is the
        // CENTRE of the record's unit box, i.e. its translation plus (0.5, 0.5, 0.5).
        for sprite in effects.particles[0].system.sprites(0.0) {
            assert_eq!(sprite.position, [1.5, 2.5, 3.5]);
        }
        assert!(effects.particles[0].system.particle_count() > 0);

        let material = |placed: &PlacedParticles| &effects.particle_materials[placed.material];
        let fire = material(&effects.particles[0]);
        let smoke = material(&effects.particles[1]);
        assert_eq!(fire.name, "fire");
        assert_eq!(
            fire.blend,
            BlendMode::Blend {
                source: BlendFactor::SrcAlpha,
                destination: BlendFactor::One,
            }
        );
        assert_eq!(fire.alpha_test, None);
        assert_eq!(smoke.name, "smoke");
        assert_eq!(
            smoke.blend,
            BlendMode::Blend {
                source: BlendFactor::SrcAlpha,
                destination: BlendFactor::InvSrcAlpha,
            }
        );
        assert_eq!(smoke.alpha_test, Some(0.0), "`alphafunc gt0` on smoke only");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    /// Two placements of the SAME system must not run in lockstep, and the same placement must
    /// produce the same particles twice — the seed is the placement's index, deliberately, so a
    /// capture is reproducible.
    #[test]
    fn two_placements_of_one_system_are_seeded_apart_but_each_is_reproducible() {
        let assets = particle_fixture_assets("kdr-particles-seed");
        let document = document_placing(vec![
            effect_placement("small_flame", [0.0, 0.0, 0.0]),
            effect_placement("small_flame", [0.0, 0.0, 0.0]),
        ]);
        let mut diagnostics = BTreeSet::new();

        let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);
        assert_eq!(effects.particles.len(), 2);
        // Same origin, same parameters, same clock: any difference is the seed alone.
        assert_ne!(
            effects.particles[0].system.sprites(0.5),
            effects.particles[1].system.sprites(0.5)
        );

        let again = load_effects(&assets, &document, 1.0, &mut BTreeSet::new());
        assert_eq!(effects.particles[0].system, again.particles[0].system);
        assert_eq!(effects.particles[1].system, again.particles[1].system);
    }

    /// `system.video.effectsquality` is the one knob every system's count scales by, so it has to
    /// reach the constructor from the level loader rather than being defaulted here.
    #[test]
    fn the_effects_quality_setting_reaches_the_placed_systems() {
        let assets = particle_fixture_assets("kdr-particles-density");
        let document = document_placing(vec![effect_placement("small_flame", [0.0; 3])]);

        let full = load_effects(&assets, &document, 1.0, &mut BTreeSet::new());
        let half = load_effects(&assets, &document, 0.5, &mut BTreeSet::new());

        assert_eq!(full.particles[0].system.particle_count(), 60);
        assert_eq!(half.particles[0].system.particle_count(), 35);
    }

    /// A row of a modelled class whose parameters do not parse is broken DATA, and is reported as
    /// such instead of being dropped silently or counted as "not implemented".
    #[test]
    fn a_particle_row_missing_parameters_is_reported_rather_than_dropped_silently() {
        let assets = particle_fixture_assets("kdr-particles-broken-row");
        let document = document_placing(vec![effect_placement("broken_flame", [0.0; 3])]);
        let mut diagnostics = BTreeSet::new();

        let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

        assert!(effects.particles.is_empty());
        assert!(
            diagnostics
                .iter()
                .any(|message| message.contains("broken_flame") && message.contains("parameters")),
            "{diagnostics:?}"
        );
    }

    /// The gap report is what tells us how much of the corpus still does not reach the screen. A
    /// system this loader now builds must leave it; `light(...)` — which feeds character blob
    /// shadows, not sprites — must stay in it.
    #[test]
    fn implemented_systems_leave_the_not_drawn_report_and_lights_stay_in_it() {
        let assets = particle_fixture_assets("kdr-particles-report");
        let document = document_placing(vec![
            effect_placement("small_flame", [0.0; 3]),
            effect_placement("light(128,7)", [1.0; 3]),
            effect_placement("light(128,7)", [2.0; 3]),
            effect_placement("blood_splash", [3.0; 3]),
        ]);
        let mut diagnostics = BTreeSet::new();

        let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

        assert_eq!(effects.particles.len(), 1);
        let report = diagnostics
            .iter()
            .find(|message| message.contains("not drawn"))
            .expect("the gap report is still emitted");
        assert!(
            report.starts_with("3 effect placement(s) in 2 system(s) not drawn:"),
            "{report}"
        );
        assert!(report.contains("\"light(128,7)\": 2"), "{report}");
        assert!(report.contains("\"blood_splash\": 1"), "{report}");
        assert!(
            !report.contains("small_flame"),
            "a system the port now draws must leave the report: {report}"
        );
    }

    /// Filtering by system NAME is only correct because a name resolves the same way everywhere;
    /// this pins the rule the report depends on.
    #[test]
    fn undrawn_systems_drop_only_the_names_that_were_actually_built() {
        let table = EffectTable::parse(PARTICLE_TABLE);
        let document = document_placing(vec![effect_placement("firefly", [0.0; 3])]);
        let built = collect_particle_systems(&document, &table, 1.0, &mut BTreeSet::new());
        let particles = vec![PlacedParticles {
            system_name: built[0].0.clone(),
            system: built[0].2.clone(),
            material: 0,
        }];
        let unresolved = BTreeMap::from([
            ("firefly".to_owned(), 2),
            ("light(128,7)".to_owned(), 15),
            ("small_flame".to_owned(), 1),
        ]);

        let remaining = undrawn_effect_systems(unresolved, &particles);

        assert_eq!(
            remaining,
            BTreeMap::from([
                ("light(128,7)".to_owned(), 15),
                ("small_flame".to_owned(), 1)
            ]),
            "only the built system leaves the report"
        );
    }

    /// A level that places effects but ships no effect table must load anyway, saying so.
    #[test]
    fn a_missing_effect_table_is_reported_and_leaves_the_level_loadable() {
        let assets = Assets::new(std::env::temp_dir().join("kdr-particles-no-table"));
        let document = document_placing(vec![effect_placement("small_flame", [0.0; 3])]);
        let mut diagnostics = BTreeSet::new();

        let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

        assert!(effects.particles.is_empty());
        assert!(effects.halos.is_empty());
        assert!(
            diagnostics
                .iter()
                .any(|message| message.starts_with("no effects:")),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn digit_exit_slot_maps_the_number_row_and_nothing_else() {
        assert_eq!(digit_exit_slot(KeyCode::Digit1), Some(1));
        assert_eq!(digit_exit_slot(KeyCode::Digit8), Some(8));
        // Digit9/Digit0 are deliberately unbound: `levels.txt` never uses more than 8 slots.
        assert_eq!(digit_exit_slot(KeyCode::Digit9), None);
        assert_eq!(digit_exit_slot(KeyCode::Digit0), None);
        assert_eq!(digit_exit_slot(KeyCode::KeyW), None);
        assert_eq!(digit_exit_slot(KeyCode::Escape), None);
    }

    /// Real-corpus gate for the M3 "only the map change" wiring
    /// (`GameScene::go_through_exit`/`on_event`'s digit-key handling). The decision logic itself
    /// (`resolve_exit`) has its own exhaustive corpus gate in `tests/logic_transitions.rs`; this
    /// only has to prove the scene glue actually calls it and acts on the answer.
    const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

    fn game_dir() -> PathBuf {
        std::env::var_os("KDR_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
    }

    fn real_h_house() -> Option<GameScene> {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return None;
        }
        let assets = Rc::new(Assets::new(base));
        Some(GameScene::load(assets, "h_house").expect("h_house must load"))
    }

    #[test]
    fn a_slot_h_house_does_not_use_stays_on_h_house() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let pose_before = scene.camera().pose();
        // h_house only occupies slots 1..=3 (`debug_flags.rs`'s own corpus fact); slot 4 is `none`.
        assert!(matches!(scene.go_through_exit(4), SceneCmd::Redraw));
        assert_eq!(
            scene.level_name, "h_house",
            "a `NoExit` slot must not switch levels"
        );
        assert_eq!(
            scene.camera().pose(),
            pose_before,
            "a `NoExit` slot must not touch the camera either"
        );
    }

    #[test]
    fn exit_1_switches_the_scene_away_from_h_house() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        // `resolve_exit`'s own corpus gate (`tests/logic_transitions.rs`) independently pins
        // h_house's exit 1 to china_town; here the only thing under test is that the key-driven
        // glue actually performs a scene switch rather than staying, which -- being a
        // `SceneCmd::Switch(SceneNode::Gpu(Box<dyn GpuScene>))` -- is deliberately opaque to any
        // further inspection from outside `GameScene` (see `go_through_exit`'s own doc comment).
        assert!(matches!(
            scene.go_through_exit(1),
            SceneCmd::Switch(SceneNode::Gpu(_))
        ));
    }

    /// M4 (party transfer): the squad `real_h_house` forms (exactly its one `player` body, per
    /// `logic::squad`'s own doc and `tests/logic_squad.rs`'s corpus measurement) actually arrives on
    /// `china_town`'s crossing point 3 -- a level whose OWN `Scripts/Spawn/china_town.txt` ships
    /// ZERO `team == "player"` rows (measured directly, `grep -c player china_town.txt` on the
    /// shipped corpus), so this position match can only be the carried squad, not a coincidence with
    /// china_town's own roster. Exercises the private [`GameScene::load_arriving`] directly rather
    /// than through `go_through_exit`'s opaque `SceneCmd`, which -- deliberately, see
    /// `exit_1_switches_the_scene_away_from_h_house`'s own comment -- cannot be inspected from
    /// outside `GameScene` at all.
    #[test]
    fn the_carried_squad_actually_renders_on_the_destinations_crossing_point() {
        let Some(from) = real_h_house() else {
            return;
        };
        assert_eq!(
            from.squad().len(),
            1,
            "h_house names exactly one player-team body"
        );

        let incoming = IncomingSquad {
            squad: from.squad().clone(),
            landing_point: Some(3),
        };
        let next = GameScene::load_arriving(from.assets.clone(), "china_town", incoming)
            .expect("china_town must load");
        assert_eq!(
            next.squad().len(),
            1,
            "the squad carries through unchanged, not re-formed from china_town's own table"
        );

        // Independently recomputed crossing-3 hex centers, the same technique
        // `tests/logic_transitions.rs`'s own h_house/china_town test uses.
        let grid = next
            .grid
            .as_ref()
            .expect("china_town.grid must have loaded");
        let landing_hexes = CrossingPoints::from_grid(grid).hexes(3).to_vec();
        assert!(
            !landing_hexes.is_empty(),
            "china_town must have crossing point 3"
        );
        let landing_positions: Vec<[f32; 3]> = landing_hexes
            .iter()
            .map(|&index| grid.hexes[index].center)
            .collect();

        let squad_rendered = next
            .prepared()
            .characters
            .iter()
            .any(|character| landing_positions.contains(&character.position));
        assert!(
            squad_rendered,
            "no rendered body sits on china_town's crossing-3 patch -- the squad did not land"
        );
    }

    /// The other half of "no duplicates": unlike china_town, `prison.txt` ships its OWN
    /// `team == "player"` row (`jerom`, `oracle/KNOWN_DIVERGENCES.md`'s squad entry and
    /// `spawn_runtime`'s zone-contention entry -- `tony`/`job` lose the same zone's one hex to it).
    /// A fresh, squad-less load of `prison` therefore renders `jerom`; arriving with h_house's
    /// carried squad must render the SAME total body count, not one more -- `jerom` suppressed,
    /// the carried member landed in its place -- which a "forgot to filter this level's own
    /// `team == player` rows" regression would not.
    #[test]
    fn arriving_at_a_level_with_its_own_player_row_does_not_double_the_squad() {
        let Some(from) = real_h_house() else {
            return;
        };
        let base = game_dir();
        let assets = Rc::new(Assets::new(base));
        let fresh =
            GameScene::load(assets.clone(), "prison").expect("prison must load stand-alone");

        let incoming = IncomingSquad {
            squad: from.squad().clone(),
            landing_point: Some(1),
        };
        let arrived = GameScene::load_arriving(assets, "prison", incoming)
            .expect("prison must load as an arrival destination");

        assert_eq!(
            arrived.prepared().characters.len(),
            fresh.prepared().characters.len(),
            "arriving must not add the carried squad ON TOP OF prison's own team==player row \
             (jerom) -- the two carried/local single bodies must trade places, not add up"
        );
    }

    /// Forces the exact scenario the shipped corpus never happens to exercise (measured directly,
    /// `tests/logic_squad.rs`'s `a_landing_squad_never_shares_a_hex_with_the_destinations_own_...`
    /// doc comment: zero organic collisions across all 87 real transitions): an arriving squad's
    /// crossing hex is ALSO the one hex `h_house.txt`'s own ordinary `loris` entry (phase empty,
    /// zone `loris1`, real shipped data -- not invented) claims. Uses `h_house`'s REAL spawn table
    /// (`level_name = "h_house"`, so `loris`'s row loads from disk exactly as shipped) against a
    /// HAND-BUILT two-hex [`Grid`] whose hex 0 carries `region_name = "loris1"` (so the ordinary
    /// pass claims it) AND `joint = 0x1` (so it is ALSO crossing point 1's first hex), with hex 1
    /// as the crossing patch's only other member. This directly tests `load_population`'s own
    /// private wiring -- squad landing sharing the SAME `Occupancy` the ordinary population passes
    /// just built -- which no end-to-end test using only real shipped grids can reach, since none
    /// of them happen to put an ordinary body on a real crossing hex.
    #[test]
    fn an_arriving_squad_does_not_land_on_a_hex_the_destinations_own_population_already_claimed() {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return;
        }
        let assets = Assets::new(base);

        let grid = Grid {
            level: "h_house".to_owned(),
            width: 2,
            height: 1,
            hex_size: 1.0,
            hexes: vec![
                Hex {
                    center: [0.0, 0.0, 0.0],
                    costs: [100; 6],
                    property: Some(0),
                },
                Hex {
                    center: [10.0, 0.0, 0.0],
                    costs: [100; 6],
                    property: Some(1),
                },
            ],
            properties: vec![
                HexProperty {
                    region_name: "loris1".to_owned(),
                    joint: 0x1,
                    ..HexProperty::default()
                },
                HexProperty {
                    joint: 0x1,
                    ..HexProperty::default()
                },
            ],
        };

        let incoming = IncomingSquad {
            squad: Squad {
                members: vec![crate::logic::squad::SquadMember {
                    person: "player".to_owned(),
                    label: "lbl".to_owned(),
                    items: Vec::new(),
                }],
            },
            landing_point: Some(1),
        };
        let mut diagnostics = BTreeSet::new();
        let assembly = load_population(
            &assets,
            "h_house",
            &grid,
            0,
            Some(&incoming),
            &mut diagnostics,
        );

        let positions: Vec<[f32; 3]> = assembly
            .characters
            .iter()
            .map(|character| character.position)
            .collect();
        assert_eq!(
            positions.len(),
            2,
            "loris (ordinary, hex 0) and the arriving squad member (hex 1) must both render: {:?}",
            diagnostics
        );
        let distinct: std::collections::BTreeSet<[u32; 3]> = positions
            .iter()
            .map(|position| position.map(f32::to_bits))
            .collect();
        assert_eq!(
            distinct.len(),
            2,
            "the arriving squad member must NOT land on hex 0 (loris's own hex) just because it \
             is the crossing patch's first hex -- it must be pushed onto hex 1 instead"
        );
        assert!(
            positions.contains(&grid.hexes[1].center),
            "the squad member must land on the crossing patch's remaining free hex (hex 1)"
        );
    }

    /// A `tech.txt` body never draws a prop -- but that is this port's decision, not something the
    /// data shape prevents: `PlacedCharacter` carries all seven equipment slots whatever section it
    /// came from. No shipped table arms a vehicle (measured: 0 of 194 tech bodies), so the only way
    /// to check the branch is to build such a body by hand, exactly as a mod could.
    ///
    /// Mutation this catches: dropping the `ignored_vehicle_item_slots` diagnostic (back to
    /// silently ignoring the items), or having it report nothing.
    #[test]
    fn an_armed_tech_body_still_draws_no_prop_but_says_so() {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return;
        }
        let assets = Assets::new(base);
        let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
        let shader_bytes = assets
            .environment_shader_bytes(UNITS_SHADER_PATH)
            .expect("units.shader");
        let units_shader = ShaderFile::parse_bytes(&shader_bytes).expect("units.shader parses");
        // A real shipped tech identity (`h_house` places two of these), handed the loadout a
        // modded spawn row could give it.
        let placed = PlacedCharacter {
            person: "armored_vechicle".to_owned(),
            section: Section::Vehicles,
            hex: 0,
            position: [1.0, 2.0, 3.0],
            facing: 3.0,
            team: "army".to_owned(),
            label: "lbl".to_owned(),
            record: 7,
            items: vec![
                ("hands", vec!["pistol_9mm".to_owned()]),
                ("body", Vec::new()),
            ],
        };
        let mut kinds = Vec::new();
        let mut kind_cache = BTreeMap::new();
        let mut clip_caches = ClipCaches {
            pools: BTreeMap::new(),
            clips: BTreeMap::new(),
        };
        let mut rng = Lehmer::new(1);
        let mut characters = Vec::new();
        let mut diagnostics = BTreeSet::new();
        let drawn = resolve_vehicle_body(
            &assets,
            &units_shader,
            &people,
            &placed,
            &mut kinds,
            &mut kind_cache,
            &mut clip_caches,
            &mut rng,
            &mut characters,
            &mut diagnostics,
        );
        assert!(drawn, "the body itself must still render: {diagnostics:?}");
        assert_eq!(characters.len(), 1);
        assert_eq!(
            characters[0].held_kind, None,
            "a tech body has no prop path at all, armed or not"
        );
        assert!(
            diagnostics
                .iter()
                .any(|line| line.contains("armored_vechicle")
                    && line.contains("\"hands\"")
                    && line.contains("not drawn")),
            "the ignored `hands` item must be diagnosed, not silently dropped: {diagnostics:?}"
        );
        assert_eq!(
            ignored_vehicle_item_slots(&placed),
            ["hands"],
            "only the slots that actually carry something are reported"
        );
    }

    /// `sub_446FC0`/`sub_447200` stop consuming a clip cell after NINE clips have loaded
    /// (`while (… && v4 < 9)`, `v4` counting only non-null resource handles) --
    /// [`MAX_CLIPS_PER_CELL`]. No shipped cell is that wide (the widest is 8), so the only way to
    /// exercise the bound is to hand the resolver a cell that is: twelve references to one REAL
    /// shipped clip, which the per-clip cache makes twelve distinct pool entries, not one.
    #[test]
    fn a_clip_cell_stops_at_nine_loaded_clips() {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return;
        }
        let assets = Assets::new(base);
        let references: Vec<String> = std::iter::repeat_n("f_st_stay_01".to_owned(), 12).collect();
        let mut caches = ClipCaches {
            pools: BTreeMap::new(),
            clips: BTreeMap::new(),
        };
        let mut diagnostics = BTreeSet::new();
        let pool = resolve_clip_pool(
            &assets,
            "test\0cap".to_owned(),
            &references,
            clip_logical_path,
            &mut caches,
            &mut diagnostics,
        );
        assert!(
            diagnostics.is_empty(),
            "f_st_stay_01 is a real shipped clip: {diagnostics:?}"
        );
        assert_eq!(
            pool.len(),
            MAX_CLIPS_PER_CELL,
            "a 12-clip cell must yield the original's nine, not all twelve"
        );
    }

    #[test]
    fn the_digit_keys_reach_go_through_exit_through_on_event() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let cmd = scene.on_event(
            UiEvent::Key {
                code: KeyCode::Digit1,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx,
        );
        assert!(
            matches!(cmd, SceneCmd::Switch(SceneNode::Gpu(_))),
            "pressing `1` on h_house must leave through exit 1"
        );
    }
}
