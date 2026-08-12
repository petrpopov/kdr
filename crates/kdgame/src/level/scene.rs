//! CPU-first level loading and the direct-wgpu game scene.

use super::assets::{AssetError, DecodedTexture};
use super::basis::{BasisFace, BasisGeometry};
use super::camera::{Camera, CameraInput, CameraPose};
use super::document::{LevelDocument, LevelError};
use super::effect_table::EffectTable;
use super::gpu::{
    gameplay_trace_geometry, CharacterKindInput, CharacterKindMaterialInput, Floor,
    FloorVisibility, GpuError, GpuLevel, GridLayerMaterial, GridMaterials, HaloMaterial,
    ParticleMaterial, PlacedCharacterInstance, PlacedParticles, PreparedLevel, ShadowMaterial,
    StageInput, StageTextureInput,
};
use super::grid_pass::GridOverlayLayers;
use super::halo::{HaloCollection, HaloInstance};
use super::particles::ParticleSystem;
use super::shader::{
    MaterialState, RenderStage, ShaderDef, ShaderError, ShaderFile, StageTexture, TcGen,
};
use super::skin_pass::StancePools;
use super::skybox;
use super::trace::{LevelTrace, LevelTraceError};
use crate::core::config::SystemConfig;
use crate::logic::accuracy;
use crate::logic::activity::{self, Activity};
use crate::logic::ai_bot;
use crate::logic::ai_node;
use crate::logic::ai_table;
use crate::logic::ai_turn::{self, AiWorld};
use crate::logic::alignment;
use crate::logic::attack;
use crate::logic::blast;
use crate::logic::camera_focus;
use crate::logic::camera_input::{self, CameraCommand, RotationKind};
use crate::logic::carried;
use crate::logic::cursor_manager;
use crate::logic::cursor_manager::{CursorManager, CursorTarget, EntityTarget, TargetSide};
use crate::logic::damage;
use crate::logic::doors;
use crate::logic::explosion;
use crate::logic::facing;
use crate::logic::grid::Grid;
use crate::logic::hack;
use crate::logic::health;
use crate::logic::hex::{self, SealedGrid};
use crate::logic::hidden_movement;
use crate::logic::hold;
use crate::logic::implants;
use crate::logic::item_sets::ItemSets;
use crate::logic::items::ItemTables;
use crate::logic::levels::LevelTable;
use crate::logic::loadout;
use crate::logic::movement;
use crate::logic::movepoints;
use crate::logic::objects;
use crate::logic::panic;
use crate::logic::path::PassField;
use crate::logic::people::{PeopleTables, TechInfo};
use crate::logic::pick::{self, BodyCandidate, Pick};
use crate::logic::rng::Lehmer;
use crate::logic::shoot_activity::{self, ShootOrder, ShootTarget};
use crate::logic::shot;
use crate::logic::sound;
use crate::logic::spawn::{load_spawn_table, Section};
use crate::logic::spawn_runtime::{
    populate_into_with_difficulty, Difficulty, Occupancy, PlacedCharacter, DEFAULT_GAME_TYPE,
};
use crate::logic::squad::{self, Squad};
use crate::logic::str_res;
use crate::logic::transitions::{resolve_exit, CrossingPoints, ExitOutcome};
use crate::logic::turn;
use crate::logic::turn_ring::{self, TurnEvent, TurnRing};
use crate::logic::unit_inv;
use crate::logic::vision;
use crate::logic::world_trace::WorldTrace;
use crate::model::pose::{Clip, DEFAULT_ANISPEED};
use crate::model::skel::Skel;
use crate::model::skin_mesh::{
    clip_logical_path, skin_logical_path, vehicle_clip_logical_path, vehicle_skin_logical_path,
    SkinMesh,
};
use crate::model::skn2::Skin;
use crate::model::species::{Action, Species, Stance, VehicleAnim, WeaponClass};
use crate::shell::scenes::MenuScene;
use crate::shell::Assets;
use glam::Vec3;
use skin_ui::raster::Canvas;
use skin_ui::scene::{
    CursorMode, GpuFrame, GpuScene, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent,
    UiMouseButton, UiWheelDelta,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};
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
    /// M5.4: either `ShiftLeft`/`ShiftRight` currently held -- lives HERE, alongside `WASDQE`,
    /// rather than as its own `GameScene` field (an earlier revision carried it separately as
    /// `shift_held`), so [`Self::clear`] is the ONE place that has to remember to reset it. That
    /// earlier revision cleared `pressed` on `UiEvent::Focused(false)` and `Escape` but never
    /// touched `shift_held` at either site -- an Alt-Tab away with Shift physically held left it
    /// stuck `true` forever, silently turning every future bare `1..8` press into a squad-select
    /// instead of a level exit. A field this struct's own `clear()` already covers cannot repeat
    /// that mistake.
    shift: bool,
}

impl PressedKeys {
    /// ⭐ The same six keys, read the way `sub_402CF0` reads them — as PAN and TILT rather than as
    /// a free-fly axis set. M8 block 4 already moved the camera onto the original's keys
    /// ([`Self::set`]); this is the other half, the meaning of those keys.
    fn camera_keys(&self) -> camera_input::CameraKeys {
        camera_input::CameraKeys {
            up: self.forward,
            down: self.backward,
            left: self.left,
            right: self.right,
            page_up: self.up,
            page_down: self.down,
            shift: self.shift,
        }
    }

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

    /// ⭐ M8 block 4 moved the camera off `WASDQE` and onto the keys the ORIGINAL drives it with.
    ///
    /// `sub_56A420` reads the four arrows plus `PageUp`/`PageDown` as HELD keys and feeds them to
    /// `sub_402CF0` (`docs/audit/m8/recon-screens.md` §5.3), with `Shift` as the speed modifier —
    /// so this is a recovered binding, not a port choice. It had to move: `W` is the original's
    /// "stand up", `S` its "crouch" and `E` its "reload", and three of the six camera letters were
    /// sitting on them.
    ///
    /// `A`, `D` and `Q` are bound to nothing in the original at all and are simply gone.
    fn set(&mut self, code: KeyCode, pressed: bool) {
        match code {
            KeyCode::ArrowUp => self.forward = pressed,
            KeyCode::ArrowDown => self.backward = pressed,
            KeyCode::ArrowLeft => self.left = pressed,
            KeyCode::ArrowRight => self.right = pressed,
            KeyCode::PageUp => self.up = pressed,
            KeyCode::PageDown => self.down = pressed,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.shift = pressed,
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

/// ⭐ M8 block 4, part C ≙ `sub_569D80` (`0x569D80`): the number row picks a squad member.
///
/// The proof that this is the original's own binding and not a guess is byte-level: `sub_569D80`
/// reads `byte_70DB8A` … `byte_70DB93`, which is `byte_70DB88 + 0x02` … `+ 0x0B` — exactly
/// `DIK_1` … `DIK_0`. Ten keys, `0` last, and the slot it hands out is 1-based like
/// [`GameScene::squad_member_index`]'s own.
fn digit_hero_slot(code: KeyCode) -> Option<u8> {
    match code {
        KeyCode::Digit1 => Some(1),
        KeyCode::Digit2 => Some(2),
        KeyCode::Digit3 => Some(3),
        KeyCode::Digit4 => Some(4),
        KeyCode::Digit5 => Some(5),
        KeyCode::Digit6 => Some(6),
        KeyCode::Digit7 => Some(7),
        KeyCode::Digit8 => Some(8),
        KeyCode::Digit9 => Some(9),
        KeyCode::Digit0 => Some(10),
        _ => None,
    }
}

/// Static-level inspection scene. Loading is CPU-only; [`GpuLevel`] is created only by `render`.
pub struct GameScene {
    assets: Rc<Assets>,
    level_name: String,
    prepared: PreparedLevel,
    /// The level's static geometry as a CPU-walkable triangle trace ([`gameplay_trace_geometry`]),
    /// built ONCE at load time (CPU-only, no GPU device needed -- unlike [`Self::gpu`]'s own
    /// `occlusion_geometry`-derived halo trace, which only exists once a render actually happens)
    /// and shared by [`Self::update_cursor_pick`] ([`pick::pick_ray_world`]) and
    /// [`Self::visible_bodies`] ([`vision::body_visible`]) -- see `crate::logic::world_trace`'s own
    /// module doc for why one primitive now backs both M5.4's cursor pick and M5.6's line of sight
    /// (previously two independent, coarser approximations; `oracle/KNOWN_DIVERGENCES.md`'s M5.4/
    /// M5.6 entries). Deliberately its OWN [`WorldTrace`], not [`GpuLevel`]'s halo occlusion
    /// geometry -- see [`gameplay_trace_geometry`]'s own doc for why the two must not be shared.
    world_trace: WorldTrace,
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
    /// M5.9: both stance blocks' resolved clip pools per body, parallel to
    /// [`Self::population_placements`] ([`PopulationAssembly::stance_pools`]). [`Self::set_stance`]
    /// reads the entry for the stance a body just moved to and queues it for the renderer
    /// ([`Self::pending_stance_pools`]) -- the port's `sub_449800`.
    stance_pools: Vec<Option<BodyPools>>,
    /// M5.9: `(placement index, that stance's pools)` waiting for the next [`Self::render`] to hand
    /// to [`GpuLevel::set_character_stance_pools_override`] -- the same
    /// "the scene decides, `render` is the only thing holding a `&mut GpuLevel`" shape
    /// [`Self::just_stopped_movement`] already uses for a one-shot action push. A `Vec` rather than
    /// an `Option` purely because nothing structurally limits a frame to one stance change (a
    /// future AI/script caller could do several), unlike `active_movement`, which really is one
    /// body at a time.
    pending_stance_pools: Vec<(usize, StancePools)>,
    /// M5.8: the level's own `Scripts/pol/unit_inv.txt` constants, kept because a gait change has to
    /// REPRICE a body's hex on the spot (`sub_583730`, which is `sub_57EA80`'s formula re-run) and
    /// [`crate::logic::movepoints::mp_per_hex`] needs the file's factors to do that. The only two
    /// inputs that formula takes are a dexterity (already on
    /// [`crate::logic::movepoints::CharacterMovement`]) and these constants, so nothing else of the
    /// table set this scene throws away after [`load_population`] has to be kept alive alongside it.
    /// `None` exactly when every placement's `movement` is `None` (`PopulationAssembly::unit_inv`).
    unit_inv: Option<unit_inv::UnitInv>,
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
    /// M5.4: the ANCHOR-only half of [`Self::grid_overlay_layers`]'s work
    /// ([`AnchoredOverlay`]'s own doc) -- `None` before the first call, or whenever there is no
    /// [`Self::overlay_anchor_hex`] to key it by.
    anchored_overlay: Option<AnchoredOverlay>,
    /// M5.4: [`Self::update_cursor_pick`]'s reusable body-candidate scratch buffer, so a mouse move
    /// (potentially several times a second while the cursor is dragged across a level) does not
    /// allocate a fresh `Vec` every time -- the lowest-priority of the three overlay/pick
    /// performance fixes the M5.4 review asked for (after the lazy-`farthest`/split-cache fixes
    /// [`Self::grid_overlay_layers`] and [`AnchoredOverlay`]'s own docs cover), included because it
    /// was cheap once those two were already in place.
    pick_body_scratch: Vec<BodyCandidate>,
    /// M5.4: `KeyT` toggle for the tactical mouse cursor (picking/selection with a free, visible
    /// pointer) vs. this scene's M2 inspection mode (click-drag free-look camera, mouse captured).
    ///
    /// ⭐ **Starts `true` since 2026-08-11, and the previous default was a real defect.** It used
    /// to start `false` so "a fresh load behaves exactly as M2-M5.3 always did" -- but M2-M5.3 was
    /// a renderer with no game in it. Once the game had a squad, a HUD and a cursor chain, the
    /// old default meant the FIRST left click grabbed the mouse and span the camera instead of
    /// selecting a soldier, and nothing on screen said `T` was the way out. A live run found it in
    /// under a minute (user report, 2026-08-11: «если кликнуть мышью щас вращается камера во все
    /// стороны»).
    ///
    /// Free-look is now opt-in: it needs [`crate::core::cli::LaunchOptions::free_look`] (`-freelook`),
    /// and without that flag `T` does nothing at all. The original has no free-look mode whatsoever
    /// -- its camera cannot be aimed with the mouse -- so this is a debug seam, and a debug seam
    /// must not be what a player lands in by default.
    tactical_cursor: bool,
    /// `-freelook` -- may the mouse ever grab the camera at all. Off by default; the original has
    /// no such mode, and with it off a stray click can never steal the camera out from under the
    /// tactical cursor.
    free_look_enabled: bool,
    /// ⭐ M8 (A): the free camera's pose from the instant the `eyes` mode was entered, so leaving
    /// it flies back where the player was rather than to wherever the head happened to be pointing.
    ///
    /// The original keeps its pre-mode state inside the strategy object it destroys on the way out
    /// (`sub_4942B0`); this port has no such object, so the pose lives here. `None` whenever the
    /// camera is not riding a bone.
    person_camera_return: Option<crate::level::camera::CameraPose>,
    /// M5.4 debug flag (`-possess-any` / live `KeyP`) — see [`crate::logic::squad::can_select`]'s
    /// own doc for exactly what this bypasses. Starts at
    /// [`crate::core::cli::LaunchOptions::possess_any`]'s value from load time; `KeyP` flips it
    /// live so a session does not have to restart to reach it.
    possess_any: bool,
    /// M5.4: the currently selected body — an index into [`Self::population_placements`], the
    /// port's whole-scene equivalent of the original's single `GameForm` selection field
    /// (`sub_56B0E0`'s target, task brief's own "одно поле" note). `None` when nothing is
    /// selected, the scene's own starting state (the original starts with nothing selected too).
    selected: Option<usize>,
    /// The physical pixel size [`Self::render`] last saw in its own [`GpuFrame`] — cached here
    /// because [`Self::update_cursor_pick`] (which needs it for [`Camera::cursor_ray`]) can run
    /// from the EVENT loop too, with no `GpuFrame` of its own to read a live size off. `(0, 0)`
    /// before the first `render` call, which [`Self::update_cursor_pick`] treats as "nothing to
    /// pick against yet" rather than dividing by zero. [`Self::render`] marks
    /// [`Self::cursor_pick_dirty`] whenever this actually changes value.
    frame_size: (u32, u32),
    /// The last physical cursor position [`UiEvent::CursorPosition`] reported — `None` before the
    /// window ever reports one.
    cursor_screen: Option<(f32, f32)>,
    /// M5.4's single cursor trace result (`crate::logic::pick::pick_ray`), a DERIVED value of
    /// (camera pose, [`Self::cursor_screen`], [`Self::frame_size`], [`Self::population_placements`])
    /// -- see [`Self::cursor_pick_dirty`]'s own doc for exactly when it is refreshed. `None`
    /// before the first refresh, or whenever there is no [`Self::grid`] to trace against at all.
    cursor_pick: Option<Pick>,
    /// M5.4: `true` whenever [`Self::cursor_pick`] no longer reflects the CURRENT camera pose /
    /// cursor position / frame size -- i.e. an input to [`Self::update_cursor_pick`] changed since
    /// the last time it ran. Set on every event that can move one of those inputs (a `WASDQE`/`R`
    /// camera pose change in [`Self::tick`], [`Self::center_camera_on`], a `CursorPosition` event,
    /// `KeyT` turning tactical mode ON, a [`Self::frame_size`] change in [`Self::render`]);
    /// cleared, and [`Self::update_cursor_pick`] actually called, by
    /// [`Self::refresh_cursor_pick_if_dirty`] -- the ONE place that check-and-clear happens, called
    /// once per `render` (before [`GridOverlayKey`] is built) and once more at the top of
    /// [`Self::handle_tactical_click`] (idempotent if `render` already ran this frame; a safety net
    /// against a click arriving in the same input batch as the `CursorMoved`/camera-move event that
    /// dirtied this, before this frame's own `render` gets a chance to run first).
    ///
    /// This field exists BECAUSE an earlier revision only ever refreshed
    /// [`Self::cursor_pick`] from `UiEvent::CursorPosition` itself -- correct only for "mouse moved,
    /// camera still", and silently stale the instant the camera moves under a stationary cursor
    /// (`WASDQE`, `KeyR`, [`Self::select_squad_slot`]'s "press twice to center" case): the `path`
    /// overlay would visibly aim at whatever hex used to be under the cursor before the camera
    /// moved, and — once M5.5 turns a click into a move order — a click would send a body to the
    /// WRONG hex. Recomputing unconditionally on every `render` would also fix this, but at the
    /// cost of a full [`crate::logic::pick::pick_ray`] trace every frame regardless of whether
    /// anything actually moved; this flag keeps that cost paid only when something did.
    cursor_pick_dirty: bool,
    /// ⭐ M8 (camera block, A4): the level's own horizontal extent, `[min_x, min_y, max_x, max_y]`,
    /// derived once from [`Self::grid`]'s hex centres and handed to
    /// [`crate::level::camera::Camera::clamp_to_level`] every frame. The original takes it from the
    /// level object's INTEGER grid dimensions (`sub_4C5C40` reading `dword_70FC4C+4`/`+8`), so the
    /// grid is the right source here too; caching it keeps a per-frame clamp from re-scanning
    /// several thousand hexes. `None` until first asked, and for a level with no grid at all.
    grid_world_extent: Option<[f32; 4]>,
    /// ⭐ M8 (camera block, `sub_402CF0`): which mouse buttons are held, for the camera's own
    /// gestures — `(left, right, middle)`.
    ///
    /// ⚠️ WHICH original global is which button is UNRESOLVED (recon §7.3 names `dword_70DA68`,
    /// `dword_70DA5C` and `dword_70DA74` without identifying them). What IS known is the shape:
    /// one button orbits, that button TOGETHER with a second drags the zoom, and a third drags the
    /// scene. This port maps orbit to the right button, the zoom drag to left+right, and the scene
    /// drag to the middle — the only assignment compatible with the left button already being the
    /// tactical click. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    held_mouse_buttons: (bool, bool, bool),
    /// How far the cursor moved since the last tick, in physical pixels, accumulated from
    /// `UiEvent::CursorPosition` — the original's `dword_70DA48`/`dword_70DA4C`, which it divides
    /// by the screen size before use.
    cursor_delta: (f32, f32),
    /// ⭐ M8 (camera block, A6): whether the level's opening camera move has already been made.
    ///
    /// UNRESOLVED in the original, and deliberately marked as such. Ruled out by recon
    /// (`docs/audit/m8/recon-camera.md` §7.1): `left`/`top` in `levels.txt` (zero on all 39 levels),
    /// `Scripts/camera.txt` (clip planes only), `sub_4B0FD0` (FOV/clips, never a position) and
    /// `sub_4C5540` (`SetCamera`, called only by the spline camera). The recon's own most-likely
    /// hypothesis is that the original has no start POSE at all, only a `LookAt(squad, 0.2)` right
    /// after the squad is placed — which is what this port does, and what this flag makes happen
    /// exactly once. Listed in `oracle/KNOWN_DIVERGENCES.md` as a hypothesis, not a finding.
    squad_introduced: bool,
    /// M5.4: whether [`Self::select`] prints its diagnostic line at all -- `true` by default (the
    /// 2026-08-01 overlapping-characters investigation's own closing checklist explicitly wants
    /// this output), `false` for a capture/test that selects many bodies in a loop and does not
    /// want stderr spammed once per selection ([`Self::set_selection_diagnostics`]). Does not gate
    /// [`Self::handle_tactical_click`]'s "cannot select" refusal line -- that one is throttled a
    /// different way, see [`Self::refused_selection_diagnostics`]'s own doc.
    selection_diagnostics: bool,
    /// M5.4: which [`Self::population_placements`] indices [`Self::handle_tactical_click`] has
    /// already printed a "cannot select" refusal for -- so idly hovering/clicking the SAME
    /// forbidden body over and over (normal while scouting a level in `possess_any == false`
    /// tactical mode) prints the reason ONCE, not once per click, while a genuinely NEW refused
    /// body still gets its own line. Cleared by nothing on purpose: a refusal reason for a given
    /// body never changes mid-session (team is fixed at load time, and `possess_any` flipping would
    /// make the click SUCCEED, not refuse again) -- so there is nothing to invalidate this against.
    refused_selection_diagnostics: BTreeSet<usize>,
    /// M5.5b: the one body currently walking a `path` order, if any -- the port's whole-scene
    /// equivalent of `sub_44E1C0`'s single mover object. `None` whenever nobody is walking, which
    /// is most of the time: this is populated only by [`Self::start_move_to_cursor`] (a
    /// `CursorManager::Move` click) and cleared once [`Self::advance_active_movement`] observes
    /// [`crate::logic::movement::MovingBody::is_arrived`]. Only ONE body can be walking at a time in
    /// this port today -- a second `Move` click while one is already in progress simply replaces it
    /// (the previous walker is left wherever it had gotten to; there is no queue).
    active_movement: Option<ActiveMovement>,
    /// M8.3: the one body currently turning on the spot, if any -- see [`ActiveRotation`]. Like
    /// [`Self::active_movement`] there is at most one, and the two never overlap: a turn is queued
    /// only by a body that is not walking.
    active_rotation: Option<ActiveRotation>,
    /// M13 (P1-16): the one body currently SHOOTING, if any -- the port's `ShootActivity`
    /// (`sub_5BBA80`, vtable `0x697ED4`, tick `sub_5BBE30`), built by
    /// [`Self::fire_between`] the way `sub_5AE2E0` builds it.
    ///
    /// It sits beside [`Self::active_movement`]/[`Self::active_rotation`] because in the original
    /// all three are the same thing: an object in the node's slot `+0x10`, ticked once per frame,
    /// which answers for itself whether the frame is spent. Before M13 a whole trigger pull was
    /// resolved inside one call and there was no object at all -- so nothing ever asked a body to
    /// play its `Shoot`/`Shoot Recoil` clips, and the player could not see who had fired.
    active_shot: Option<ActiveShot>,
    /// M13 (P1-16): the `(placement index, action)` the shooting activity asked for since
    /// [`Self::render`] last consumed it -- the port's side of `GraphEntity` slot 6.
    ///
    /// A one-shot push exactly like [`Self::just_stopped_movement`]'s, and for the same reason:
    /// `crate::level::skin_pass::Instance::request_action` is an EVENT, not a state, and the scene
    /// cannot reach the renderer from inside its own tick.
    pending_shot_action: Option<(usize, Action)>,
    /// M8.6: how many turns have begun this session -- the number in the turn banner
    /// ([`GameScene::begin_side_turn`]). Diagnostics only; nothing reads it back.
    turn_counter: u32,
    /// M8.5: where each body was facing when its look-round sweep began, by placement index.
    ///
    /// The sweep's second and third legs are measured from this, not from the body's live facing --
    /// see [`GameScene::start_sweep_leg`]. An entry lives only for the duration of one sweep.
    sweep_origin: BTreeMap<usize, f32>,
    /// M8.3 debug seam (`-autoturn`): end the player's turn as soon as the ring hands it over.
    ///
    /// Off by default and never set by gameplay -- see
    /// [`crate::core::cli::LaunchOptions::autoturn`] for why it exists.
    autoturn: bool,
    /// M5.5c: which [`Self::population_placements`] index just stopped walking (arrived, or the
    /// budget ran out) since the last time [`Self::render`] consumed this -- so the render loop can
    /// push exactly ONE `Action::Stay` request for it (`Self::take_stopped_movement_action`).
    /// Needed because [`Self::active_movement_transform`]/[`Self::active_movement_action`] both
    /// return `None` the instant [`Self::advance_active_movement`] clears
    /// [`Self::active_movement`] on arrival -- without a separate flag, the render loop would never
    /// learn WHICH body to tell to stop, and that body's `crate::level::skin_pass::Instance` would
    /// keep replaying `Action::Walk` forever (`crate::logic::idle::dispatch`'s `LOOPING_MASK`
    /// branch never transitions itself away from `Walk` on its own -- module doc of that crate).
    /// `None` most of the time, set for exactly one frame each time a walk ends.
    just_stopped_movement: Option<usize>,
    /// M7.1: `sub_557150`'s own seven-slot ring of side players, ticked EVERY FRAME from
    /// [`GpuScene::tick`] -- `crate::logic::turn_ring`'s module doc carries the driver's listing.
    /// Replaces M5.6's discrete `crate::logic::turn::TurnManager::advance_turn`: a side no longer
    /// has its turn taken from it, it REPORTS from inside its own tick that the turn is played out,
    /// which is the only shape an AI turn (computed and shown in the same frame) can take.
    ///
    /// Slots `0`/`1`/`2` hold [`turn::Side::Player`]/`Enemy`/`Civilian` in
    /// [`turn::REGISTERED_SIDES`]' own order; `3..7` stay empty, as they do in every shipped level.
    /// Slot 0 is a `turn_ring::HumanPlayer` (finishes only when `Enter` asks -- [`Self::on_event`]),
    /// the other two are `turn_ring::ComputerPlayer` stubs that finish in one frame, which is what
    /// the original's own leaf nodes do with no combat to think about (that type's own doc).
    turn_ring: TurnRing,
    /// M7.8: the shipped item tables, alive for the whole level. Every carried item names its
    /// record by `sys_name` (`crate::logic::carried`) and is resolved back through these.
    item_tables: ItemTables,
    /// The playable side of `Muffle::ISound` for this level: what `SndPlayerImp` is in the
    /// original ([`crate::logic::sound::SoundBridge`]). Plays nothing at all when the audio engine
    /// was never initialised, which is the state every headless test and capture runs in.
    sound: sound::SoundBridge,
    /// `Scripts/species/sounds.txt` -- the per-character sound schemes (`sub_448F40`). Empty when
    /// the file would not load, and an empty table simply plays no voice.
    sound_schemes: sound::SoundSchemes,
    /// `Scripts/Effects/3DEffects.txt`, kept for the whole level so a hit or an explosion can ask
    /// which sound its named effect system carries ([`EffectTable::system_sound`]).
    effect_table: EffectTable,
    /// The level's doors and the hexes each of them governs ([`crate::logic::doors`]). Every one
    /// starts shut, as `sub_436100` starts them.
    doors: doors::Doors,
    /// The `.mllev` object placements' behaviour properties, kept because a door that opens has to
    /// find its own `sounds=` slots ([`crate::logic::objects::LevelObject::sounds`]).
    level_objects: objects::LevelObjects,
    /// M7.2: `Scripts/Logic/alignment.txt` -- who counts as an enemy of whom, by SUBTEAM
    /// ([`PopulationPlacement::subteam`]). This is what the AI's target search asks; without it a
    /// computer side has no notion of an enemy at all. Empty when the file would not load, which
    /// makes every body neutral rather than failing the level.
    alignment: alignment::Alignment,
    /// M7.3: `Scripts/Logic/panic.txt` -- the morale-to-state distribution every panic roll goes
    /// through ([`crate::logic::panic`]). Empty when the file would not load, and an empty table
    /// selects nothing, so every body simply stays calm.
    panic_table: panic::PanicTable,
    /// M7.4: the hidden-movement mask installed for the turn in progress
    /// ([`crate::logic::hidden_movement`]), refreshed on every [`TurnEvent::Started`]: empty on the
    /// player's own turn, `BASE_MASK | checkboxes` on a computer side's.
    ///
    /// What it decides HERE: whether an AI move is played out where the player can watch it, or
    /// happens at once. The original does this with a camera decorator on the activity -- while the
    /// camera has not finished, the activity reports "not done" and the leaf hands the frame back;
    /// with nothing to show, the whole turn spins out in a single frame. This port has no activity
    /// chain to decorate, so an unshown walk is completed instantly instead of being animated,
    /// which is the same observable split.
    camera_mask: hidden_movement::CameraMask,
    /// M7.4: the ten `game.hidden_movement.*` checkbox bits the mask is built from.
    ///
    /// ⚠️ **This port does not read them from anywhere.** The original's configurator
    /// (`sub_50DC20`) is not ported, `Options.exe` writes the keys into `system.cfg`, and the
    /// shipped file carries neither -- so the original's own DEFAULT is unrecovered.
    ///
    /// **Zero here, i.e. every checkbox off.** That is what the shipped `system.cfg` amounts to
    /// (no keys at all), and it is what makes a computer turn playable: with M7.7's patrols, a
    /// side of sixteen patrolling bodies takes over a minute of wall clock if every leg is
    /// animated, which is exactly the problem the original's camera mask exists to solve. Set
    /// [`ALL_MOVES_SHOWN`] through [`Self::debug_set_hidden_movement`] to watch them instead.
    hidden_movement_checkboxes: u32,
    /// M7.5: the last AI turn progress this scene logged, so the line is printed on real change
    /// rather than every frame. `sub_557040`'s quotient is what the original's own `HMForm`
    /// progress bar draws; this port has no overlay over the 3D frame at all, so the number goes to
    /// the log ([`Self::pump_turn_ring`]).
    last_progress_logged: f32,
    /// M8.4 ≙ `FontMgr` (`sub_4B89E0`, singleton `dword_70E848`): every `.mlf` face the interface
    /// has asked for, loaded at most once. Empty when the font directory is missing -- the game
    /// still runs, it just has no text, which is exactly the state this port was in before M8.
    ///
    /// Which screen uses which face is decided BY NAME in `Scripts/interface/*.txt`
    /// (`sub_48DB70` asks the manager for the widget's own `text_font`), so a single hard-coded
    /// face is not enough: `GameScreen.txt` alone names two (`oskar`, `mila_s`).
    fonts: crate::model::font_mgr::FontMgr,
    /// M8 block 4 ≙ `GameScreen` (`sub_461C70`): the HUD, its six person monitors and its message
    /// window, all four sheets loaded and wired ([`crate::level::hud::Hud`]). `None` when
    /// `Scripts/interface/GameScreen.txt` is missing or is not a screen.
    hud: Option<crate::level::hud::Hud>,
    /// M8 block 4: the decoded pictures and glyph atlases [`Self::hud`] and the in-game screens
    /// draw from, loaded once beside the level and topped up when a weapon icon is first needed.
    ui_resources: crate::level::ui::UiResources,
    /// M8 block 4 ≙ `sub_4816D0`'s singleton: which in-game screen is over the HUD.
    screens: crate::logic::screens::Screens,
    /// ⭐ M8 block 9 ≙ `FormMgr` (`sub_54F5D0`, singleton `dword_70FDE0`) and the curtain it owns:
    /// the hidden-movement screen that covers the world while a computer side takes its turn.
    ///
    /// Raised from [`Self::pump_turn_ring`] on the [`TurnEvent::Started`] of a non-player side
    /// (≙ `ComputerPlayer`'s vtable-2 slot 1, `sub_5574D0` → `FormMgr::enter_hm`), lowered on the
    /// player's own (≙ `sub_556CA0`/`sub_557090` → `FormMgr::enter_game`).
    forms: crate::logic::hidden_movement_screen::FormMgr,
    /// M8 block 4: the five other screens of the milestone, each parsed from its own
    /// `Scripts/interface/*.txt` and keyed by the stem
    /// [`GameScreenState::screen_name`](crate::logic::screens::GameScreenState::screen_name)
    /// returns. A screen whose file would not load is simply absent, and
    /// [`Self::interface_overlay`] then draws the HUD as if nothing were open.
    ///
    /// ⚠️ **Most of these are still FRAMES, not working screens.** Each is built, anchored,
    /// hit-tested and drawn; what the journal's three tabs show and what `HeroInfoScreen`'s
    /// biography says are separate blocks of M8 and belong to other hands
    /// ([`crate::logic::trade`]). `InventoryScreen` is the exception since M8/B3-1: see
    /// [`Self::inventory_layout`].
    in_game_screens: BTreeMap<String, crate::logic::interface::Screen>,
    /// M8 block 4: which of [`Self::in_game_screens`] the player last had up, so `Esc` can close
    /// it. Mirrors [`Self::screens`] and exists only because
    /// [`crate::logic::screens::Screens`] deliberately keeps ONE current screen and no stack --
    /// the receiver of the original's event `0xE` was never read (`recon-screens.md` §11.1).
    screen_page: usize,
    /// M8/B3-1: `Scripts/interface/InventorySlots.txt`, read once and memoized -- the original
    /// keeps this table in a global (`dword_7111F0`) rather than re-parsing it every frame,
    /// [`InventoryFormImp3::ctor`]'s own choice ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]'s
    /// doc). `None` until [`Self::inventory_layout`] first needs it, and permanently `None` (with
    /// one [`Self::post_message`]) if the shipped table fails to load at all.
    inventory_slot_table: Option<crate::logic::slots::SlotTable>,
    /// M8.3: `Scripts/Logic/str_res.txt` — the text behind every key the engine carries around.
    /// Empty when the table is unreadable, which makes every message resolve to the blank
    /// `sub_5230E0` itself produces for an unknown key.
    strings: crate::logic::str_res::StringTable,
    /// M8.3: ≙ the original's message pane -- the lines `sub_56E350` posts, newest last.
    ///
    /// The original's pane fades entries out on a timer this port has not read; here they are kept
    /// to the last [`MESSAGE_LINES`] and never expire, which is the smaller invention of the two
    /// (a made-up timeout would be a made-up NUMBER; a fixed window is visibly a port decision).
    messages: Vec<String>,
    /// M7.8: the scene's own generator. The original keeps two global states and draws from them
    /// for every combat decision; this port had none outside level generation at all, so a shot
    /// fired from the running game had nothing to roll against.
    ///
    /// Seeded from the level name, the same way the population's own generator is, so a session is
    /// reproducible. ⚠️ What the ORIGINAL seeds its generators with is unresolved (recon note
    /// `0x510BE0`), so this is the port's own choice and not a recovered one.
    rng: Lehmer,
    /// M5.7: `sub_5C3800`'s global flag, no longer a TODO -- **combat mode**, i.e. "does the player's
    /// side currently SEE a hostile body". `sub_5C3800` itself answers `*(dword_7112EC + 16) == 0`,
    /// and that byte is `1` exactly while a hostile body is visible: `sub_5C3D60` recomputes
    /// `sub_5C38F0()` ("is any hostile entity visible") and, on a change, enters
    /// (`sub_5C39D0`) or leaves (`sub_5C3AE0`) combat. Everything that reads it reads it INVERTED --
    /// hence the name here and on every parameter this is passed to: `true` = in combat = MP
    /// accounting on.
    ///
    /// **Evidence level: Hex-Rays only.** None of `sub_5C3800`/`sub_5C3A80`/`sub_5C38F0`/`sub_5C3D60`
    /// has been walked instruction-by-instruction, and the "hostile AND visible" reading of
    /// `sub_576A80` is an inference from context, not a recovered signature (recon note `0x5C3800`,
    /// status `partial`). What it gates, per that same note: MP deduction (`sub_518DF0`), the
    /// accessibility overlay (`sub_530530`: out of combat EVERY reachable hex is in range), the
    /// cursor's price/shortfall readout (`sub_572470`), and turn passing (`sub_557150`: out of
    /// combat the PLAYER's turn does not pass at all).
    ///
    /// Derived by [`Self::recompute_combat_mode`] from this port's own vision
    /// (`crate::logic::vision`), which really can answer "does body A see body B"; see that method
    /// for exactly when it is recomputed and what that approximates.
    combat_mode: bool,
    /// M5.7 test/capture pin for [`Self::combat_mode`] -- [`Self::debug_pin_combat_mode`]'s own doc.
    /// `None` in every ordinary session: the flag is then whatever vision says.
    combat_mode_override: Option<bool>,
    /// M11-fix test/capture seam: what the LAST shot this scene resolved was told about its
    /// target's back ([`attack::Target::from_rear`]), or `None` before any shot.
    ///
    /// It exists because the audit's finding was not "the formula is wrong" but "the call site
    /// hands the formula a constant" (`docs/audit/m6-combat.md` F6) -- and no test can tell a
    /// computed flag from a hardcoded one without seeing what the resolver was actually given. The
    /// same reason [`Self::combat_mode_override`] is a field rather than a local.
    ///
    /// Written by [`Self::fire_between`] on every shot it resolves, including a miss (the flag is
    /// computed before the roll, so a miss says just as much about the wiring as a hit).
    last_shot_from_rear: Option<bool>,
    /// M11-fix: everything the dead have dropped on this level -- `sub_53DD60`'s world registry
    /// (`crate::logic::death::WorldDrops`), scattered over the hexes their owners fell on.
    ///
    /// It is a SEPARATE registry rather than items left in the corpse's own inventory precisely
    /// because the audit's blocker was renumbering (`docs/audit/m6-combat.md` F7): a placement index
    /// is this scene's body id everywhere, so nothing may be removed from
    /// [`Self::population_placements`] -- but the loot has to leave the body, and a registry keyed
    /// by its own index is exactly how the original stores it.
    ///
    /// ⚠️ **Nothing picks an item back up, and nothing DRAWS one.** `WorldDrops::take` exists and is
    /// the original's own "pick it up" seam; this port has no inventory screen and no ground-item
    /// model, so what a drop produces today is a registry entry and a log line.
    world_drops: crate::logic::death::WorldDrops<carried::Carried>,
    /// M8 block 8: the sticky HACK mode -- `GameForm+40` bit 2, toggled by `sub_56B700`
    /// (`*(this+10) ^= 4`) off the `H` key and cleared again by `HackCursorMgr::onClick`
    /// (`sub_568FB0`), so one press arms exactly one attempt.
    ///
    /// While it is up, [`crate::logic::cursor_manager::adviser`] reports `hack` whatever the cursor
    /// is over -- the bit is tested BEFORE `sub_56ED30`'s chain, not inside it.
    hack_mode: bool,
    /// M8 block 5: which of the five modifier keys are physically down this frame -- the
    /// `byte_70DC88[DIK]` half of every `UsualCursorAdviser` predicate (`sub_56DCE0`,
    /// `sub_56DA30`, `sub_56D9D0`, `sub_56DCB0`, `sub_56DCD0`).
    ///
    /// The original reads a DirectInput array that is simply THERE whenever a predicate asks; a
    /// winit port only learns about a key from an event, so the state has to be latched. This
    /// field is that latch, and it is the reason the port can reach `Use`, `Attack`, `Treatment`,
    /// `Rotate` and `Swap` at all -- every one of them is modifier-driven, and a port that
    /// classified the target first could never produce them.
    held_keys: cursor_manager::HeldKeys,
    /// M8/B3-2: предмет «на курсоре» -- `DragDropManager`'s собственное состояние, а не
    /// per-body поле: разведка (`docs/audit/m8/recon-drag-begin.md`) не знает отпускания кнопки
    /// вовсе, только клик-взял/клик-положил, и оба хода идут через ОДИН общий курсор игрока, а не
    /// через выделенное тело. Замена прежнему `selected_item` (M8/B3-1): раньше клик по слоту
    /// просто ПОМЕЧАЛ предмет для карточки, которой ещё не было; теперь клик СНИМАЕТ предмет с
    /// экрана либо кладёт снятый раньше -- отдельного «выделения» в оригинале не существует вовсе.
    /// `None` — курсор пуст, как при заходе на уровень.
    held_item: Option<crate::logic::slot_drag::Held>,
    /// M8/B3-2: `dword_70FBAC`, кошелёк отряда -- [`crate::logic::trade::Purse`]. До этого блока
    /// нигде в живой игре не читался и не писался: деньги сквозь `Take` (`sub_52C360`) -- первый
    /// путь, который их вообще куда-то зачисляет.
    purse: crate::logic::trade::Purse,
}

/// [`GameScene::active_movement`]'s payload: which placement is walking, and its live
/// [`crate::logic::movement::MovingBody`] state.
struct ActiveMovement {
    /// Index into [`GameScene::population_placements`] -- the SAME identifier
    /// [`GameScene::occupancy_by_hex`]'s own `occupant` closure uses (that method's own doc).
    index: usize,
    body: movement::MovingBody,
    /// M8.1: whether a camera focus was built for this walk -- `CameramanImp`'s slot 3
    /// (`sub_52AB50`, recon note) returning an object rather than `nullptr`.
    ///
    /// It changes NOTHING about the walk itself, and that is the point: the original's mask decides
    /// whether the camera is pointed at a move, never whether the move is played. This port has no
    /// camera-follow yet (the camera is free-flying, `WASDQE`), so today the flag only reaches the
    /// turn log -- it exists so the follow, when it lands, reads the decision the engine actually
    /// makes instead of re-deriving it.
    camera_follows: bool,
}

/// M8.3: a body turning ON THE SPOT -- the port's `RotateActivity` (vtable `0x697F50`, tick
/// `sub_5BCBC0`).
///
/// `thinkAttack` queues one of these INSTEAD of a shot whenever the body is not yet turned onto its
/// target ([`crate::logic::activity::is_turned_onto`], threshold `AIM_EPSILON` = 6 degrees), and
/// `thinkLookRound` queues one per leg of its three-step sweep. Before M8.3 the port had no such
/// activity at all: an AI body shot in whatever direction it happened to be facing, and never
/// turned unless it was walking.
///
/// It is separate from [`ActiveMovement`] rather than a zero-hex walk because
/// [`crate::logic::movement::MovingBody::start`] refuses an empty route by construction -- and
/// because in the original they ARE two different classes.
struct ActiveRotation {
    /// Index into [`GameScene::population_placements`].
    index: usize,
    /// Where the body is turning to, in the stored facing convention
    /// ([`crate::logic::facing`]'s module doc).
    target_facing: f32,
    /// As [`ActiveMovement::camera_follows`] -- `sub_52AB50`'s answer for this activity.
    camera_follows: bool,
    /// `sub_5BC980`'s `+0x2C`: the movement points this turn has left to pay, snapshotted from
    /// [`crate::logic::movepoints::turn_cost`] (`sub_527830`) when the activity is built and
    /// drained by [`Self::bill`] as the body swings round.
    ///
    /// A RESERVE, not a running total: the original bills the body one point per threshold crossing
    /// and flushes whatever is left of this the moment the turn lands, so the sum a turn costs is
    /// always exactly the snapshot (`docs/audit/recon-rotate-billing.md` §2).
    mp_reserve: i32,
    /// `sub_5BC980`'s `+0x1C`: the heading the last movement point was billed at.
    ///
    /// The original leaves this `0` in the constructor and writes the body's live heading into it on
    /// the activity's FIRST tick; this port writes the same value one step earlier, at construction,
    /// because nothing can turn the body in between. Either way the first tick's delta is zero.
    billing_mark: f32,
    /// `sub_5BC980`'s `+0x24`: how far the body must swing past [`Self::billing_mark`] to owe
    /// another point. The original snapshots `dword_703F64` here; this port snapshots
    /// [`crate::logic::unit_inv::UnitInv::turn_threshold_radians`], which is the value the shipped
    /// `unit_inv.txt` overwrites that global with.
    ///
    /// `0.0` when the level has no `unit_inv.txt` at all -- there is no threshold to cross then, and
    /// [`Self::mp_reserve`] is `0` for the same reason.
    billing_threshold: f32,
    /// `sub_5BC980`'s `+0x30`, INVERTED: the original stores `((flags & 1) == 0)`, "billing is
    /// off", and this stores "billing is on" so the field reads the way the code that tests it does.
    ///
    /// Bit `0` of the mask `thinkAttack`/`thinkLookRound` pass is what builds the `UpdateMPDrv` link
    /// that actually takes the point, and it also gates the end-of-turn flush. Both of this port's
    /// masks ([`crate::logic::activity::MASK_ROTATE_AIM`],
    /// [`crate::logic::activity::MASK_ROTATE_SWEEP`]) carry it, so both the aim turn and every leg
    /// of a look-round are billed; the field exists rather than being assumed because the bit is a
    /// per-call argument in the original, not a property of the class.
    billing_enabled: bool,
}

impl ActiveRotation {
    /// `sub_5BCBC0` steps 5 and 7: how many movement points this tick takes off the body.
    ///
    /// Two separate deductions, and it took the audit two sessions to see that they add up:
    ///
    /// * **step 5** -- `|cur - +0x1C| > +0x24 && +0x2C > 0` bills exactly ONE point and re-marks,
    ///   which is what makes a player watch the points drain while the body swings;
    /// * **step 7** -- on the tick the turn lands, `sub_5BCB50(unit, -(+0x2C))` bills whatever is
    ///   LEFT of the reserve. The minus sign fooled the previous session into reading this as a
    ///   refund; `sub_5BCB50` ADDS its argument, so a negative one is a charge
    ///   (`docs/audit/recon-rotate-billing.md` §2.2).
    ///
    /// Hence the invariant this port's tests pin: a completed turn costs exactly
    /// [`Self::mp_reserve`]'s initial value, i.e. exactly
    /// [`crate::logic::movepoints::turn_cost`], no matter how coarse or fine the ticks were. A tick
    /// so long that it swings past several thresholds at once does NOT get the excess free -- it is
    /// collected by step 7.
    ///
    /// The comparison is the original's plain `fabs`, with no shortest-arc fold (`sub_527830` folds,
    /// this does not). A turn crossing the `0`/`2pi` seam therefore reads one huge delta and bills a
    /// point early; the TOTAL is unaffected, because the reserve caps step 5 and step 7 makes up any
    /// shortfall. Folding here would be an invention, so it is not done.
    fn bill(&mut self, heading: f32, reached: bool) -> i32 {
        if !self.billing_enabled || self.billing_threshold <= 0.0 {
            return 0;
        }
        let mut spent = 0;
        if self.mp_reserve > 0 && (heading - self.billing_mark).abs() > self.billing_threshold {
            self.mp_reserve -= 1;
            self.billing_mark = heading;
            spent += 1;
        }
        if reached {
            spent += self.mp_reserve;
            self.mp_reserve = 0;
        }
        spent
    }
}

/// M13 (P1-16): a body playing out a trigger pull -- the port's `ShootActivity`, plus the handful
/// of scene-side facts one pull was priced against.
///
/// The state machine itself lives in [`crate::logic::shoot_activity`] and knows nothing about
/// inventories or item tables; everything the scene has to remember BETWEEN frames of one pull is
/// here, and it is deliberately a snapshot: the original prices the pull once (the accuracy goes
/// into the manager's `+0x58` and every bullet compares against that same word) and then spends it.
struct ActiveShot {
    /// The machine. `shooter`/`target` live on it, so nothing here can drift out of step with them.
    activity: shoot_activity::ShootActivity,
    /// Which inventory slot the magazine to debit is in, `None` for a vehicle whose gun is a
    /// `tech.txt` row rather than a held item (`carried::armed_slot`'s own contract). One round per
    /// bullet -- `ShootManagerDetails::AmmoDec`, which fires from inside `sub_5BA800`.
    weapon_slot: Option<usize>,
    /// The mode the pull was started in ([`PopulationPlacement::fire_mode`]).
    fire_mode: accuracy::FireMode,
    /// The shooter's move-point balance AT THE MOMENT the pull was priced, before the debit.
    ///
    /// Every per-bullet [`attack::resolve_pull`] call is handed this rather than the live balance,
    /// because the price is a property of the PULL: the original charges once and never re-asks, and
    /// a per-bullet re-check against the already-debited balance would refuse the second round of
    /// every burst that cost a body its whole budget.
    mp_at_pull: i32,
    /// `sub_546900(shooter, ...)`: the cell the shot was fired from, remembered at the factory and
    /// walked back to in state `1`. Stored as a world position, since that is what
    /// `sub_546BE0` compares (squared planar distance against `RETURN_TOLERANCE`).
    home: [f32; 2],
    /// `ammunition.txt`'s (or the vehicle row's) `hit_effect`, resolved once at the factory --
    /// `items::hit_effect_at_impact`.
    hit_effect: String,
    /// `weapons.txt`'s `shot_sound`/`autoshot_sound`, picked by [`Self::fire_mode`] at the factory.
    shot_sound: String,
    /// `CameramanImp` slot 7's answer for this activity -- see [`ActiveMovement::camera_follows`].
    /// The original only points the camera at a shot once bit `4` of the activity's flags is up,
    /// i.e. once a bullet has actually left the barrel.
    camera_follows: bool,
}

/// M8 блок 3: чем кончилась попытка подобрать предмет с земли
/// ([`GameScene::pick_up_from_ground`]).
///
/// [`PickUp::Refused`] несёт КОД оригинала и его ключ `str_res` — то, что `sub_5B27D0` показал
/// бы игроку строкой; без этого «не подобралось» было бы неотличимо от «нечего подбирать».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickUp {
    /// Под ногами ничего нет, ход не тот, или предмет некуда положить.
    Nothing,
    /// `sub_527F80` отказал.
    Refused {
        refusal: crate::logic::slots::Refusal,
        key: &'static str,
    },
    /// Предмет перешёл в рюкзак за `cost` очков хода.
    Taken { slot: usize, cost: i32 },
}

/// M5.3: one body [`load_population`] placed, reduced to what a debug overlay or a future
/// selection feature (M5.4) needs to look it up by hex or filter it by team/section -- see
/// [`GameScene::population_placements`]'s own doc for why this exists as its own slim type instead
/// of either a single `Option<usize>` or the full [`PlacedCharacter`].
///
/// M5.4 grew three more fields ([`Self::position`], [`Self::sys_name`], [`Self::record`]) beyond
/// the original M5.3 `hex`/`team`/`section` trio: [`GameScene::select`]'s diagnostic print (the
/// 2026-08-01 overlapping-characters investigation's own explicit requirement -- see
/// `docs/bugs/2026-08-01-overlapping-characters.md`'s closing checklist) needs a selected body's
/// `sys_name`/`record`/world position, and [`crate::logic::pick::pick_ray`]'s body candidates need
/// a position to build a pick cylinder around -- both cheaper to carry here, alongside the fields
/// this struct already existed for, than to re-derive from [`Self::hex`] (position: cheap, just a
/// [`Grid::hexes`] re-index) or plumb a second parallel list through [`load_population`] (sys_name/
/// record: not derivable from `hex`/`team`/`section` at all).
#[derive(Debug, Clone, PartialEq)]
pub struct PopulationPlacement {
    /// Index into the level's [`Grid::hexes`].
    pub hex: usize,
    /// ⭐ M8 (A): this body's `view_bone` — the bone the view-from-a-soldier camera rides
    /// ([`crate::logic::people::PersonInfo::view_bone`]).
    ///
    /// `Bip01 Head` on 164 of `people.txt`'s 166 rows, `Bip02 Head` on one, `Bone09` on one, blank
    /// on four. Blank means the camera cannot attach at all, which is the original's own outcome:
    /// `sub_4B7C10` drops the strategy when `sub_444E70(mesh, name)` does not find the bone.
    pub view_bone: String,
    /// M9: this body is a `tech.txt` vehicle rather than a `people.txt` person.
    ///
    /// A vehicle has no inventory, so the ordinary "weapon in hands" test answers `false` for every
    /// one of them -- which is what sent all five vehicles of the `r4` live run into a weapon hunt
    /// their own node class does not even have a state for.
    pub is_vehicle: bool,
    /// M9.7: that vehicle's built-in gun, already in the shape the shot pipeline reads
    /// ([`crate::logic::people::TechInfo::as_weapon`]). `None` both for a person and for a vehicle
    /// whose `tech.txt` row has no weapon at all (`armored_vechicle`: zeroes across every damage,
    /// range and accuracy column).
    pub tech_weapon: Option<crate::logic::items::WeaponInfo>,
    /// M11-fix: that same vehicle gun's `hit_effect` -- the particle the original plays where its
    /// shot LANDS, off its own `tech.txt` row.
    ///
    /// Kept beside [`Self::tech_weapon`] rather than inside it because
    /// [`crate::logic::people::TechInfo::as_weapon`] structurally cannot carry it:
    /// [`crate::logic::items::WeaponInfo`] mirrors `weapons.txt`, and that table has no
    /// `hit_effect` column at all (measured on the shipped header, which carries only
    /// `flash_effect_name`). Inventing the field on `WeaponInfo` would put a column into
    /// `weapons.txt` that the shipped data does not have; snapshotting it here, exactly the way
    /// [`Self::tech_weapon`] itself is snapshotted, invents nothing.
    ///
    /// Empty for a person -- a person's hit effect is authored on the CARTRIDGE
    /// ([`crate::logic::items::AmmoInfo::hit_effect`]) and is read live from the item tables at the
    /// shot, so it needs no snapshot -- and for the 47 unarmed `tech.txt` rows whose cell is blank.
    pub tech_hit_effect: String,
    /// M10: how many rings of cells AROUND [`Self::hex`] this body also occupies —
    /// [`crate::logic::people::TechSize::occupied_rings`] of its `tech.txt` row, and `0` for every
    /// `people.txt` person (the human branch of the engine's own occupancy visitor never sets a
    /// size, recon note `0x55D210`).
    ///
    /// Feeds [`crate::logic::hex::footprint`] wherever this port asks "which cells are taken":
    /// [`GameScene::occupancy_by_hex`] and the spawner's own occupied set. Before M10 every body
    /// took exactly one cell, which is how the `r4` live run ended up with two `large`
    /// `armored_vechicle`s standing on adjacent hexes with their models interpenetrating.
    pub footprint_rings: usize,
    /// M9: the hex this body was PLACED on, which never changes as it walks.
    ///
    /// A civilian's wander square is drawn around this, not around wherever it currently stands
    /// (`CircleCheckPoints` captures the position once, in `sub_5221F0`) -- which is the difference
    /// between a body milling about near its own house and one drifting across the map.
    pub spawn_hex: usize,
    pub team: String,
    pub section: Section,
    /// Copied verbatim from [`crate::logic::spawn_runtime::PlacedCharacter::position`] (itself
    /// `Grid::hexes[hex].center`) -- kept alongside `hex` rather than re-derived on every read so
    /// a per-mouse-move picker ([`crate::logic::pick::pick_ray`]) does not need `&Grid` just to
    /// build its body candidate list.
    pub position: [f32; 3],
    /// M5.5b: `PlacedCharacterInstance::facing_degrees`'s own value for this body -- copied
    /// verbatim from [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`], the same
    /// already-converted angle the drawn instance carries, kept here too so
    /// [`GameScene::start_move_to_cursor`] can compute a body's turn-before-walking heading
    /// ([`crate::logic::movement::MovingBody::start`]) without re-deriving it from the raw
    /// clock-face reading a second time. In the stored convention throughout
    /// ([`crate::logic::facing`]): `RotZ(facing_degrees)` is the body's world transform, and the
    /// direction it LOOKS is [`crate::logic::facing::forward`] of it, never the angle itself.
    pub facing_degrees: f32,
    /// [`crate::logic::spawn_runtime::PlacedCharacter::person`] -- the `sys_name` this body was
    /// created from, matching the task brief's own "show its `sys_name`" wording.
    pub sys_name: String,
    /// [`crate::logic::spawn_runtime::PlacedCharacter::record`] -- the 1-based spawn-table record
    /// number this body came from (several bodies from a `quantity > 1` entry share one).
    pub record: usize,
    /// B0.2: `people.txt`'s `wisdom` column, snapshotted at load the way [`Self::walk_speed`] and
    /// [`Self::tech_weapon`] are, because the tables are dropped once the population is built.
    ///
    /// This is what `sub_566F50` compares `usewisdom` against, through
    /// `sub_516C50(sub_516680(person))` = `*(params + 32) + *(params + 72)`. **Only the first term
    /// is here**: the second is the implant/equipment BONUS side of the same stat pair (the
    /// strength accessor `sub_516760` has the identical `base + base + 40` shape), and this port
    /// applies no stat bonuses to `wisdom` anywhere, so adding a term that is always zero would
    /// only look like it had been reproduced. `0` for a vehicle, which has no `people.txt` row.
    ///
    /// ⚠️ **M8 block 8 made the second term real** -- see [`Self::wisdom_bonus`] and
    /// [`crate::logic::hack::wisdom_eff`], which is that same `sub_516C50`, disassembled
    /// (`mov eax, [ecx+0x48]; add eax, [ecx+0x20]`) and covered by a golden table. The DOOR path
    /// above deliberately still reads the base alone: changing what `sub_566F50` compares is a
    /// behaviour change to a shipped, tested mechanic and belongs to a task that measures it, not
    /// to this one. Flagged here so the inconsistency is a known debt rather than a discovery.
    pub wisdom: i32,
    /// M8 block 8: the SECOND term of `sub_516C50` -- what this body's worn equipment adds to its
    /// wisdom ([`crate::logic::implants::Bonuses::wisdom`], the `basic_effect_type = wisdom` rows
    /// of `equipment.txt`). Snapshotted beside [`Self::wisdom`] at load, from the same `worn`
    /// bonuses [`Self::resistances`] is already built from. `0` for a vehicle or a trader.
    pub wisdom_bonus: i32,
    /// M8 block 8: `sub_517300` for this body -- its `tech.txt` `type` column reads `robot`, so it
    /// can be HACKED (gate 2 of [`crate::logic::hack::test`]). `false` for every person and for
    /// the 37 `type = tech` rows (cars, buses, gates), which the original refuses outright.
    pub is_robot: bool,
    /// M8 block 8: `tech.txt::intelligence` (`sub_516C60` = `[data+0x44]`) -- how hard this robot
    /// is to hack. `0` for a person, which is also what the shipped `type = tech` rows carry.
    pub intelligence: i32,
    /// M8 block 8: `tech.txt::expirience_for_hack` (`sub_537FB0`) -- what the hacker is paid for
    /// taking this robot. The original's own column spelling carries the typo and so does this
    /// port; it is not "fixed" anywhere.
    pub experience_for_hack: i32,
    /// M8 block 8: this body's LIVE experience pool -- the `int` `sub_514190` adds to
    /// (`stats[+0x14]`), initialised from `people.txt::experience`.
    ///
    /// ⚠️ **The level-up half of `sub_514190` is NOT reproduced**: the original recomputes the
    /// level (`sub_52B570`), raises event `0x32` and calls `sub_558BF0(25, ...)` when it rises,
    /// and this port models no character level at all. What exists here is the accumulator, so
    /// that a hack's reward is a number in a running game instead of a formula only its own unit
    /// test ever called. `None` for a vehicle or a trader, matching every other `people.txt`
    /// snapshot on this struct.
    pub experience: Option<i32>,
    /// M5.5a: this body's movement-point facts (`logic::movepoints::character_movement`), computed
    /// ONCE at load time from its `people.txt` stats and carried items -- `None` for
    /// [`Section::Vehicles`]/[`Section::Traders`] (M5.5a's `unit_inv.txt` formulas are shown to
    /// apply to `people.txt` bodies only -- [`crate::logic::movepoints::character_movement`]'s own
    /// doc), or when `Scripts/pol/unit_inv.txt` itself failed to load (diagnosed separately, see
    /// [`load_population`]'s own `unit_inv` handling).
    ///
    /// A LOAD-TIME SNAPSHOT of this body's movement FORMULAS (per-hex price, carried weight, and
    /// what a fresh turn WOULD hand out) -- the live, spendable balance is [`Self::current_mp`],
    /// which is a different number the moment the body takes a step.
    pub movement: Option<crate::logic::movepoints::CharacterMovement>,
    /// M5.7: this body's LIVE movement-point balance -- the `int` the original keeps in
    /// `stats[+0x0C]` (recon note `0x518DF0`), the one number every MP consumer in this port now
    /// reads. It falls as the body walks (`crate::logic::movepoints::spend_mp`, once per hex
    /// entered) and is ASSIGNED -- never added to -- at the start of its side's turn
    /// (`crate::logic::turn::begin_turn_mp_restore`, `sub_51FCC0`: the previous turn's remainder is
    /// NOT carried over).
    ///
    /// `None` exactly when [`Self::movement`] is `None` (a `tech.txt` vehicle -- which has its own
    /// separate pool at `core[+64]` in the original, not modelled here at all -- a trader, or no
    /// `unit_inv.txt`): "this port tracks no MP for this body", which is a different statement from
    /// `Some(0)`, "this body has spent everything it had".
    ///
    /// Initialised at load to [`crate::logic::movepoints::CharacterMovement::turn_start_mp`], i.e.
    /// as if the body's turn had just begun -- the original's own `sub_530710` does exactly that for
    /// the side that starts, and `GameScene::load` self-starts the player's turn immediately.
    pub current_mp: Option<i32>,
    /// M5.5b: this body's own `SimpleStand`/`class`/`Walk` root-motion speed -- the `Run` row's
    /// sibling measurement is [`Self::run_speed`], and which of the two a moving body is actually
    /// given depends on its live [`Self::gait`]
    /// (`crate::logic::movement::walking_speed`'s own doc), measured once at load time off the
    /// FIRST clip in that pool (deterministic -- any clip in the pool is an equally valid sample,
    /// and every caller wants the SAME number for a given body regardless of which variant its idle
    /// dispatch happens to be mid-playing). `None` for [`Section::Vehicles`]/[`Section::Traders`]
    /// (no `people.txt`-shaped species pool -- the same population [`Self::movement`] is already
    /// `None` for), or when the resolved `Walk` pool is empty (no `*_wk_*`/`*_walk_*` clips at all
    /// for this species/class -- rare but not unheard of on the shipped corpus).
    pub walk_speed: Option<f32>,
    /// M5.8: this body's own `SimpleStand`/`class`/**`Run`** root-motion speed, measured exactly the
    /// way [`Self::walk_speed`] is (same [`crate::logic::movement::walking_speed`], same
    /// first-clip-of-the-pool rule) but off the `Run` row of the species matrix. `None` whenever
    /// that pool is empty -- which is the same condition [`Self::can_run`] is `false` for, so a body
    /// this port ever puts into [`crate::logic::movepoints::Gait::Run`] always has a number here.
    ///
    /// **The original has no run-speed constant.** Running is faster purely because the `Run` clip's
    /// own root track travels further per second than the `Walk` clip's does (measured on
    /// `human.txt`/`Pistol`: `p_st_walk` `2.70 u/s`, `p_st_run` `5.14 u/s` at the shipped
    /// `anispeed = 1.5`), so a port that measured only `Walk` and then ran the body at that speed
    /// would be inventing a number the data never states. Hence two fields, not a multiplier.
    pub run_speed: Option<f32>,
    /// M5.8: this body's LIVE gait -- the original's `GraphHuman+44` (`1` running, `2` walking;
    /// recon note `0x545F70`). Written ONLY through [`GameScene::set_gait`], which applies
    /// `sub_545F70`'s veto; [`crate::logic::movepoints::Gait::Walk`] at load, exactly as the
    /// original starts.
    ///
    /// It survives the end of a turn on purpose ([`crate::logic::turn::begin_turn_mp_restore`] does
    /// not touch it): the original keeps the flag across turns and even across a save/load, where it
    /// is re-validated through `canRun` on the way back in (`0x545F70`'s note).
    pub gait: crate::logic::movepoints::Gait,
    /// M5.9: this body's LIVE stance -- the original's `GraphHuman+48` (`1` crouching, `2`
    /// standing; recon note `0x545FC0`). Written ONLY through [`GameScene::set_stance`], which
    /// applies `sub_527F40`'s MP pre-check and `sub_514AF0`'s scuba veto and bills
    /// `mps_for_pose_change` (`7`); [`crate::logic::movepoints::Stance::SimpleStand`] at load,
    /// which is how a freshly constructed `GraphHuman` behaves — `sub_545720` writes a literal `0`
    /// into `+48` and every reader tests `== 1` ([`crate::logic::movepoints::Stance`]'s own doc,
    /// and [`crate::logic::movepoints::stance_change_cost`] for the one place that `0` is NOT
    /// equivalent to a `2`).
    ///
    /// Like [`Self::gait`], it survives the end of a turn
    /// ([`crate::logic::turn::begin_turn_mp_restore`] does not touch it) -- the original keeps both
    /// fields across turns and writes them to the save.
    ///
    /// **`GuardStand` is unreachable in this port.** The original picks between the two standing
    /// sub-modes with `sub_545FC0`'s `(*(this+13) != 2) + 1`, reading `GraphHuman+52` (alertness),
    /// which nothing here models; every stand-up therefore lands on `SimpleStand`, the value that
    /// expression yields for the constructor's own default. Recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`.
    pub stance: crate::logic::movepoints::Stance,
    /// M5.9: `sub_514AF0`'s (`canCrouch`) only input -- whether this body's `body` slot holds an
    /// armour whose `armors.txt` `suit` column reads `scuba`
    /// ([`crate::logic::movepoints::wears_scuba`]). Kept as its own field, rather than recomputed,
    /// because the tables it is derived from (`item_sets.txt`, `armors.txt`) are dropped when
    /// [`load_population`] returns -- the same reason [`Self::sight`]/[`Self::movement`] are
    /// snapshots.
    ///
    /// It is ALSO one of [`Self::can_run`]'s three terms, which is why a body carrying it can have
    /// `can_run` recomputed at a stance change without reopening any table.
    pub wears_scuba: bool,
    /// M5.9: [`Self::walk_speed`]'s twin, measured off the **`Sit`** block's `Walk` row instead of
    /// the standing one -- what a CROUCHING body travels at. `None` when that cell resolves no clip
    /// (common: whole species leave the `Sit` block blank, `civilian.txt` among them).
    pub crouch_walk_speed: Option<f32>,
    /// M5.9: [`Self::run_speed`]'s twin, off the `Sit` block's `Run` row. Reachable only through a
    /// script-level `SetRun` in the original, never through its UI (`Switch2Sit` forces a walk) --
    /// and likewise unreachable through this port's own two toggles, so this is measured for
    /// completeness and for [`Self::can_run`]'s recomputation, not because anything walks on it
    /// today.
    pub crouch_run_speed: Option<f32>,
    /// M5.9: how many `Run` clips each stance block actually RESOLVED for this body --
    /// `[standing, crouching]`, indexed by [`Self::stance`]`.is_crouching()`. This is
    /// [`crate::logic::movepoints::can_run`]'s third term, kept per stance so [`Self::can_run`] can
    /// be recomputed the moment the stance changes without reopening the species file.
    ///
    /// **Why this had to become per-stance (M5.9 review finding).** `can_run` was resolved once, at
    /// `SimpleStand`, and then treated as a property of the BODY -- but its clip-count term is a
    /// property of the `(stance, class, Run)` CELL. `mortimer.txt` is the shipped counterexample,
    /// measured: its `Simple Stand` block fills `Run` under seven of the eight weapon classes (all
    /// but `Cannon`), while its `Sit` block fills it under `Grenade` ALONE -- so a crouched
    /// Mortimer holding anything but a grenade may not run, even though the standing verdict for
    /// the very same body says he may.
    pub run_clips_by_stance: [usize; 2],
    /// M5.8: `sub_514A70`'s verdict for this body, resolved ONCE at load from the three things it
    /// depends on -- the armour worn in the `body` slot, the weapon class the `hands` slot put this
    /// body in, and whether its species/class actually carries a `Run` clip
    /// ([`crate::logic::movepoints::can_run`]'s own doc for all three).
    ///
    /// **M5.9: recomputed on every stance change** ([`GameScene::set_stance`]), because the third
    /// term reads the CURRENT stance's own `Run` cell -- see [`Self::run_clips_by_stance`].
    ///
    /// **The original re-validates this**, because all three inputs can change: `sub_520290` re-runs
    /// `setGait` after an equipment change, and a body already running is walked by the same veto.
    /// This port has no live equipment changes at all (a body's `hands`/`body` cells are fixed at
    /// spawn), so a load-time resolution is exact here rather than a snapshot that can go stale --
    /// the moment inventory becomes mutable, this field has to be recomputed at that seam and
    /// [`GameScene::set_gait`] re-run, which is why the veto lives in a `pub` predicate rather than
    /// inline in the loader.
    pub can_run: bool,
    /// M5.8: which `species/*.txt` COLUMN this body's `hands` slot put it in
    /// (`sub_548020` -> `crate::logic::hold::weapon_class_of`) -- resolved during the same pass that
    /// resolves its clip pools, and kept because it is one of [`Self::can_run`]'s three inputs and
    /// the only one that is not otherwise recoverable from this struct. Nothing else in the loaded
    /// scene retains it: `PlacedCharacterInstance` keeps the resolved POOLS, not the column they
    /// came from, and the spawn-time `PlacedCharacter` this was derived from is consumed by
    /// [`load_population`].
    ///
    /// `None` for [`Section::Vehicles`]/[`Section::Traders`] and for any body whose species/skin
    /// failed to resolve -- the same population every other load-time field here is `None` for.
    pub weapon_class: Option<WeaponClass>,
    /// M5.6: `(sight_radius, sight_angle_degrees_full)` off this body's own `people.txt`/`tech.txt`
    /// row -- a load-time snapshot of exactly the two columns
    /// [`crate::logic::vision::Spectator::new`] needs, kept here (rather than storing a whole
    /// [`crate::logic::people::PeopleTables`] on [`GameScene`] just to look this up live) for the
    /// same reason [`Self::movement`]/[`Self::walk_speed`] already are: this scene never keeps the
    /// table around after [`load_population`] returns. `None` for [`Section::Traders`] (no sight
    /// stats back a trader at all) or an unresolved `sys_name` -- see
    /// [`crate::logic::vision::spectator_for`]'s own doc for the matching lookup this mirrors.
    pub sight: Option<(f32, f32)>,
    /// M6.1: this body's LIVE HP pool -- the `dword` the original keeps at `pool[+7]`
    /// (`crate::logic::health`'s own module doc, recon note `0x5142C0`: the pool is reached through
    /// `sub_516680(person) = *(person+19)`, and `sub_5142C0` is the ONLY writer, clamping every
    /// change to `0..=max`). [`crate::logic::health::Health::apply_delta`] is that same clamp; a
    /// future damage/healing task writes through it, not by touching `current`/`max` directly.
    ///
    /// Read straight off the SAME `people`/`tech` row [`Self::sight`] already reads (`health`
    /// column, `people::PersonInfo::health` / `people::TechInfo::health`) -- `Section::Traders`
    /// and an unresolved `sys_name` both fall through to `None`, matching every other per-species
    /// snapshot this struct already carries for exactly those two cases.
    ///
    /// Like [`Self::current_mp`], `None` here is a DIFFERENT statement from "this body has 0 HP" --
    /// it means "this port tracks no health for this body at all" (a trader has none to track; the
    /// original's own `sub_516680` would find no pool object either, since a trader is never a
    /// `GraphHuman`/`GraphTech`). A live `Some(health)` with `health.current == 0` is the real dead
    /// state [`crate::logic::health::Health::is_dead`] tests for; `None` is never that.
    ///
    /// Initialised at load to [`crate::logic::health::Health::full`] -- a freshly placed body
    /// appears whole (`current == max`), the same "no save/load exists yet" reasoning
    /// [`Self::current_mp`]'s own doc already gives for why nothing here starts partway spent.
    /// M7.8: what this body actually carries, resolved ONCE at load through
    /// [`crate::logic::loadout::equip`] and made owning by [`crate::logic::carried::carry`].
    ///
    /// Before this the seven spawn columns were read for the animation class and then dropped with
    /// the rest of `PlacedCharacter`, so nothing in the running game could be fired, spent or
    /// stripped.
    pub inventory: crate::logic::death::Inventory<crate::logic::carried::Carried>,
    /// M7.8: the `accuracy` column of this body's own `people.txt` row -- the shooter term of the
    /// accuracy formula. Cached for the same reason [`Self::sight`] is: the table does not outlive
    /// the load. `None` for a vehicle or a trader.
    pub accuracy: Option<f32>,
    /// M11-fix wave 3: the `strength` and `dexterity` columns of the same `people.txt` row, cached
    /// alongside [`Self::accuracy`] and for the same reason -- the tables do not outlive the load,
    /// and the grenade throw needs both ([`crate::logic::grenade`]: `strength` bounds the reach,
    /// `dexterity` narrows the scatter).
    ///
    /// ⚠️ **The port reads the BASE columns and nothing else.** The original's own getters are
    /// `sub_516760` for strength -- `pool[+11] + pool[+21]`, a base PLUS a live modifier -- and
    /// `sub_581860` for dexterity, which is the bare `pool[+13]` with no modifier at all. This port
    /// keeps no live stat pool ([`Self::stat_penalties`]' own doc: the wound penalty exists and is
    /// subtracted from nothing), so the modifier summand is unavailable, not ignored. When a live
    /// pool appears, the strength half gains a term and the dexterity half does not.
    ///
    /// `None` for a vehicle or a trader, the same population every other `people.txt` snapshot here
    /// is `None` for.
    pub strength: Option<i32>,
    /// See [`Self::strength`] -- read from the same row, `sub_581860`'s own bare column.
    pub dexterity: Option<i32>,
    /// M7.8: the three resistance columns of the same row. Zero for a body no row backs -- which
    /// is what an unresisted hit means, not a placeholder.
    pub resistances: crate::logic::damage::Resistances,
    pub health: Option<crate::logic::health::Health>,
    /// M7.2: which faction of `alignment.txt` this body fights for.
    ///
    /// Resolved at load through the chain the data itself spells out: the spawn row's `label`
    /// selects a `Scripts/Spawn/ai.txt` row, and that row's `subteam` is an `alignment.txt` key.
    /// Proved by data: all 51 distinct `label` values across the shipped spawn tables resolve in
    /// `ai.txt`, and every non-`none` `subteam` there (`police`, `army`, `s_service`, ...) is a
    /// subteam `alignment.txt` declares.
    ///
    /// ⚠️ **The player's own side is this port's reading, not a recovered fact.** 17 of the 64
    /// `ai.txt` rows say `subteam none`, and the player's own body is one of them (`some_label`) --
    /// yet `alignment.txt` carries a `player` faction whose enemies (`police mercenaries army
    /// s_service crusader`) are exactly the subteams that name `player` back. So a body of
    /// [`turn::Side::Player`] is given the subteam `player` here. Where the ORIGINAL binds that is
    /// not found; the reading is the only one the data supports.
    ///
    /// Empty for a body with no faction at all -- civilians, whose `ai.txt` rows say `none` and
    /// whom `alignment.txt` never mentions. An empty subteam is nobody's enemy.
    pub subteam: String,
    /// M7.2: the behaviour its `ai.txt` row names (`patrol`, `fixed`, `randomNPC(4)`, ...).
    ///
    /// ⚠️ Carried, logged and NOT yet acted on: [`crate::logic::ai_turn`] runs ONE leaf shape for
    /// every body, because the six state bodies that would tell `patrol` from `fixed` are unread
    /// (recon note `0x59CCE0`). Wiring a behaviour to a different node needs those, not this field.
    pub behaviour: crate::logic::ai_table::Behaviour,
    /// M7.3: the `morale` column of this body's own `people.txt` row -- the only input the panic
    /// table reads (`crate::logic::panic`). `None` for a vehicle or a trader.
    pub morale: Option<i32>,
    /// M7.3: this body's own panic state and how long it stays -- one selector per body, the way
    /// the original gives each `PanicBehaviour` its own.
    pub panic: crate::logic::panic::PanicSelector,
    /// M11: "в меня стреляли" -- the cell the shooter stood on, or `None` for a body nobody has
    /// shot at since its node last looked.
    ///
    /// The original keeps this on the NODE (`AssaultEnemyNode+60/+64`, with the flag byte at `+68`)
    /// and it is written by `sub_5A44A0`, reached through the node's own damage listener. This port
    /// keeps it on the BODY because the damage path is the only place that knows the geometry the
    /// writer tests, and the node's state gate (`2 <= state <= 4` refuses the write) is applied by
    /// [`crate::logic::ai_turn::AiSide`], which is the only place that can see the state.
    ///
    /// Read by nothing but an assault node: `FixedEnemyNode` has no reaction to being shot at.
    pub shot_at_from: Option<usize>,
    /// M11: "мне сообщили о враге" -- the cell an ally within `22.0` units last reported an enemy
    /// on. The original's `AssaultEnemyNode+48` (the reported entity) plus `+52/+56` (its cell).
    ///
    /// `sub_5A5460`, the vtable slot the alert calls, keeps the CLOSEST report: with one already
    /// stored it compares `dist(me, stored)` against `dist(me, new)` and replaces only when the new
    /// one is nearer. [`GameScene::alert_allies`] reproduces that comparison.
    pub reported_enemy_at: Option<usize>,
    /// M12 (P1-12): the `CheckPoints` object of this body's `CivilianNode` -- the ONE point it is
    /// currently walking to, with the heading to end up in when it gets there.
    ///
    /// The original hangs the object off the node (`+28`) and the node off the behaviour tree;
    /// this port keeps it on the body for the same reason [`Self::shot_at_from`] lives here -- the
    /// draw needs the grid and the level's own generator, and the node has neither.
    ///
    /// `None` until the node first asks, which is the engine's own "the circle has not been walked
    /// yet"; [`GameScene::civilian_point`] draws on the spot rather than reporting failure.
    pub civilian_point: Option<crate::logic::checkpoints::CheckPoint>,
    /// M12 (P1-12): event `5` of `CivilianNode`'s observer (`sub_59AD60` -> `sub_598AB0`) --
    /// **the only sense a civilian has**, waiting to be handed to the node.
    ///
    /// A civilian notices nothing else: not a neighbour dying, not an enemy walking past, not
    /// another node's alarm. `sub_59AD60` decodes exactly two event ids, and the other one (`6`,
    /// a noise within `10.0` units) makes it start TALKING and nothing more, which this port has
    /// no subsystem for. So this field is the whole input surface, and the temptation to give a
    /// civilian eyes has to be resisted here rather than argued about later.
    pub civilian_hit: Option<ai_node::CivilianAttacker>,
    /// M11-fix: which of the three fire modes this body's NEXT shot uses -- the state the
    /// original's `GameFormDetail::WeaponSelector` buttons (`Switch2Aimshot`/`Switch2Snapshot`/
    /// `Switch2Autoshot`) write, and `sub_516640` (`*(this + 21)`) reads back for
    /// `sub_537FF0`'s burst branch (`mode == 2`).
    ///
    /// Per BODY rather than per scene because that is where the original keeps it: `sub_5BA9C0`
    /// reads the mode off the shooting entity, not off the interface. [`accuracy::FireMode::Aimed`]
    /// at load -- `sub_5B9E60` copies whatever the entity already carries and nothing in the load
    /// path writes a mode, so the port starts every body on the mode its own key toggle starts
    /// from.
    ///
    /// Before this field existed, [`GameScene::fire_between`] passed the literal
    /// `accuracy::FireMode::Aimed`, so the snap and burst multipliers
    /// ([`crate::logic::accuracy::FireMode`]) and their separate prices
    /// ([`crate::logic::shot::mp_cost`]) were unreachable in the running game
    /// (`docs/audit/m6-combat.md` F4).
    pub fire_mode: accuracy::FireMode,
    /// M11-fix: the five stat penalties this body's wounds have accumulated -- `sub_526B50`'s
    /// `pool+23..+27`, driven through [`crate::logic::treatment::StatPenalties::after_health_change`]
    /// on EVERY change to [`Self::health`].
    ///
    /// ⚠️ **Nothing subtracts it from a stat yet**, exactly as
    /// [`crate::logic::treatment`]'s own module doc says: this port recomputes no live stat from
    /// anywhere, so there is no consumer to feed. What this field closes is the other half of the
    /// audit's finding (`docs/audit/m6-combat.md` F3) -- the penalty now EXISTS in a running game
    /// and moves with the body's health, instead of being a formula only its own unit tests ever
    /// called.
    pub stat_penalties: crate::logic::treatment::StatPenalties,
    /// M11-fix: `sub_582180`'s closing branch, once this body has died and been emptied --
    /// [`crate::logic::death::corpse_fate`]. `None` while it is alive, and `None` is also what a
    /// body this port tracks no health for keeps forever.
    ///
    /// This is the "the body is dead and empty" state [`GameScene::retire_dead_body`]'s own doc
    /// asks for: the placement index survives (every id in this scene is one, and renumbering would
    /// break picking, occupancy and the AI's rosters at once), but the inventory is gone into
    /// [`GameScene::world_drops`] and the fate says whether the original would have left a corpse
    /// standing there at all.
    ///
    /// It is also the idempotence guard: a body is stripped exactly once, however many times
    /// something notices it is dead.
    pub corpse: Option<crate::logic::death::CorpseFate>,
    /// The body's biography — what `HeroInfoScreen`'s `content` textbox shows.
    pub description: String,
}

impl PopulationPlacement {
    /// M5.9: the root-motion speed of the clip this body would ACTUALLY play if sent walking right
    /// now -- picked by BOTH live posture axes, `(stance, gait)`, out of the four measurements this
    /// struct carries. There is no speed constant and no run/crouch multiplier anywhere in the
    /// original: `sub_44E1C0` derives every speed from the clip that is playing, so the port
    /// measures each of the four cells' first clip and reads the right one here
    /// ([`Self::run_speed`]'s own doc).
    ///
    /// The within-stance `run -> walk` fallback is belt-and-braces, not a reachable path: a body is
    /// only ever put into [`crate::logic::movepoints::Gait::Run`] when its CURRENT stance's `Run`
    /// cell resolved a clip ([`Self::can_run`], recomputed per stance), which is the same condition
    /// the matching speed being `Some` is derived from.
    ///
    /// # The crouch -> stand fallback IS reachable, and exists so crouching cannot immobilise a body
    ///
    /// A shipped species may leave its whole `Sit` block blank, or leave just the ONE
    /// `Sit`/`<class>`/`Walk` cell a given body sits in blank, in which case
    /// [`Self::crouch_walk_speed`] is `None` and this method used to return `None` outright — and
    /// [`GameScene::start_move_to_cursor`] refuses to route a body it has no speed for. **Crouching
    /// would then freeze the body where it stands**, which the original never does: the crouch path
    /// never looks at a clip at all (`crate::logic::movepoints::can_crouch`'s own doc), movement
    /// while crouched is allowed with no separate gate anywhere (recon note `0x527930`), and this
    /// port already states in two places that a blank `Sit` block is a RENDER fallback and never a
    /// tactical veto ([`resolve_stance_pools`]'s doc). Falling back to the STANDING cell's measured
    /// speed keeps that promise: the body crouches, pays its 7 MP, pays the doubled per-hex price,
    /// and still walks — at its standing rate.
    ///
    /// Measured over all 32 shipped maps: **31 of the 718 routable placed `Section::People` bodies
    /// take this fallback** — 25 `prostitute.txt`/`Freehands` and 6 `space.txt`/`Cannon`, spread
    /// over 11 maps (`redhot` alone has 11). The residual divergence is cosmetic and recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`: those bodies play a standing IDLE while they travel, because
    /// `SkinPass`'s own empty-pool fallback resolves an empty `Walk` pool to `Stay`.
    #[must_use]
    pub fn move_speed(&self) -> Option<f32> {
        let (walk, run) = if self.stance.is_crouching() {
            (
                self.crouch_walk_speed.or(self.walk_speed),
                self.crouch_run_speed.or(self.run_speed),
            )
        } else {
            (self.walk_speed, self.run_speed)
        };
        match self.gait {
            movepoints::Gait::Run => run.or(walk),
            movepoints::Gait::Walk => walk,
        }
    }

    /// M5.9: `sub_514AF0` (`canCrouch`) for this body -- the scuba check and nothing else
    /// ([`crate::logic::movepoints::can_crouch`]'s own doc on why it is not `can_run` with terms
    /// switched off). This is the `enabled` state of the original's own `game.button.sit`.
    #[must_use]
    pub fn can_crouch(&self) -> bool {
        movepoints::can_crouch(self.wears_scuba)
    }

    /// M5.9: [`crate::logic::movepoints::can_run`] re-evaluated for `stance` -- the SAME three
    /// terms as at load, with the clip-count one read out of [`Self::run_clips_by_stance`] for the
    /// stance in question rather than for the one this body happens to be in.
    /// [`GameScene::set_stance`] writes the result into [`Self::can_run`].
    #[must_use]
    fn can_run_in(&self, stance: movepoints::Stance) -> bool {
        let run_clips = self.run_clips_by_stance[usize::from(stance.is_crouching())];
        // `weapon_class` is `None` only for a body this port resolved no species/skin for at all,
        // which is also a body whose `run_clips_by_stance` is `[0, 0]` -- so the verdict is `false`
        // either way and the fallback never decides anything on its own.
        let class = self.weapon_class.unwrap_or(hold::EMPTY_HANDS_CLASS);
        movepoints::can_run(self.wears_scuba, class, run_clips)
    }
}

/// Writes `value` into a `text` or a `textbox` widget alike — the two are different `Body`
/// variants and the shipped screens use both. Silently does nothing if the widget is missing
/// or is not a text-bearing body.
pub fn set_widget_text(screen: &mut crate::logic::interface::Screen, widget: &str, value: String) {
    use crate::logic::interface::Body;
    let Some(w) = screen.widget_mut(widget) else {
        return;
    };
    match &mut w.body {
        Body::Text(style) => style.text = value,
        Body::TextBox(tb) => tb.style.text = value,
        _ => {}
    }
}

/// Builds the two multi-line columns of the item card from label-value pairs.
///
/// Both strings are joined with `"\n"` in one pass so the line counts are structurally
/// identical — a caller that built them separately could silently desynchronise.
pub fn item_card_columns(pairs: &[(String, String)]) -> (String, String) {
    let mut left = String::new();
    let mut right = String::new();
    for (i, (label, value)) in pairs.iter().enumerate() {
        if i > 0 {
            left.push('\n');
            right.push('\n');
        }
        left.push_str(label);
        right.push_str(value);
    }
    (left, right)
}

/// M8/B3-1: `InventoryScreen`'s two layers over its own backdrop, drawn once every frame the
/// screen is up — the hovered group's `selected_image` (its OWN `si_x, si_y`, not the group's
/// rect: [`crate::logic::slots::SlotDef`] carries the two as separate columns because the
/// original's highlight picture is not the same size as the slot it decorates), then every
/// placed item's icon.
///
/// M8/B3-2: a THIRD layer, the item on the cursor — [`crate::logic::slot_drag::Held`], drawn
/// LAST so it sits above every group's own icons (the cursor is always the topmost thing the
/// original draws over an open inventory). Its box is [`crate::logic::slot_view::item_rect`]'s
/// own formula, just anchored at `cursor - held.grab` instead of a placed cell's corner — the
/// same reason [`Held::grab`] exists at all: the box follows the item's OWN top-left, not the
/// raw pointer.
///
/// Icons go through [`crate::level::ui::UiBuilder::picture_centered`], not
/// [`crate::level::ui::UiBuilder::picture`] — see that method's own doc for the one disassembled
/// data point ([`crate::level::hud`]'s `weapon_icon`, `sub_466B30`) this reconstruction rests on.
fn draw_inventory_slots(
    builder: &mut crate::level::ui::UiBuilder<'_>,
    layout: &crate::logic::slot_view::SlotLayout,
    held: Option<&crate::logic::slot_drag::Held>,
    cursor: Option<(i32, i32)>,
    clip: crate::level::ui::Rect,
) {
    use crate::logic::slot_view::SlotHit;
    if let Some((x, y)) = cursor {
        let hovered_group = match layout.hit(x, y) {
            Some(SlotHit::Item { group, .. } | SlotHit::Cell { group, .. }) => Some(group),
            None => None,
        };
        if let Some(group) = hovered_group.and_then(|index| layout.groups.get(index)) {
            if !group.def.selected_image.is_empty() {
                builder.picture(
                    &group.def.selected_image,
                    group.def.si_x,
                    group.def.si_y,
                    clip,
                );
            }
        }
    }
    for group in &layout.groups {
        for item in &group.items {
            builder.picture_centered(&item.icon, item.rect, clip);
        }
    }
    if let (Some(held), Some((x, y))) = (held, cursor) {
        let (left, top) = (x - held.grab.0, y - held.grab.1);
        let rect = crate::logic::slot_view::item_rect(
            (left, top),
            crate::logic::slots::Placed { x: 0, y: 0 },
            held.footprint,
        );
        builder.picture_centered(&held.icon, rect, clip);
    }
}

/// M5.3: what [`GameScene::grid_overlay`]'s cache is keyed by -- recomputing
/// [`GameScene::grid_overlay_layers`] (a wave flood over the whole grid) is only necessary when
/// one of these inputs actually changes, not on every render call while the overlay is visible.
/// Deliberately a named struct with room to grow rather than a bare `Option<usize>`: M5.4 added a
/// cursor-driven route target this way.
///
/// **Still no `limit` field, even though MP became a live balance in M5.7.** An earlier revision of
/// this doc justified the omission with "`MP` is not yet a LIVE, spendable balance in this port",
/// which stopped being true the moment [`PopulationPlacement::current_mp`] started being deducted
/// (M5.7) and repriced (M5.8/M5.9). The budget is now a live number that the anchor alone does NOT
/// determine, and keying this struct on it was measured to be the wrong fix: the flood is `O(grid)`
/// and re-running it whenever the balance ticks cost 87.2 ms against 15.1 ms on `radar`. Every
/// producer of a budget change therefore drops the cache EXPLICITLY instead --
/// [`GameScene::invalidate_move_range`] from [`GameScene::set_gait`]/[`GameScene::set_stance`], and
/// the matching pair of lines on the walk/turn-boundary paths. Adding a `limit` field here would
/// re-introduce that cost, not fix a staleness bug; the invariant to keep is "every write to a
/// balance or a per-hex price is followed by an explicit drop", which
/// `tests/logic_stance.rs::crouching_shrinks_the_highlighted_move_range` pins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GridOverlayKey {
    /// [`GameScene::overlay_anchor_hex`] at the time [`GameScene::grid_overlay`] was last
    /// computed -- M5.4's selected body when one exists, [`GameScene::squad_anchor_hex`]
    /// otherwise (that method's own doc).
    anchor: Option<usize>,
    /// M5.4: [`GameScene::cursor_target_hex`] at the time [`GameScene::grid_overlay`] was last
    /// computed -- the hex `path` routes TO. `None` whenever the cursor is not over a hex at all
    /// (hovering a body, hovering nothing, or `Self::tactical_cursor` off), in which case
    /// [`GameScene::grid_overlay_layers`] falls back to its pre-M5.4 farthest-reachable-hex
    /// preview.
    cursor: Option<usize>,
}

/// M5.4: the part of [`GameScene::grid_overlay_layers`]'s work that depends ONLY on
/// [`GameScene::overlay_anchor_hex`] (and the grid/occupancy), cached separately from `path` --
/// the M5.4 review's own finding: hovering a NEW hex under the cursor changes only `path`, but
/// without this split every mouse move recomputed `CrossingPoints::from_grid` (a full pass over
/// the grid), [`GameScene::occupancy_by_hex`] (an allocation sized to the grid), and a whole
/// [`PassField::compute`] flood plus [`PassField::border`] pass -- several full grid passes a
/// second while the mouse was simply being dragged across a level. [`GameScene::anchored_overlay`]
/// holds the last one of these built; a cache miss (the anchor itself changed -- a different body
/// got selected, or the squad anchor moved) is the only thing that rebuilds it. `path` itself is
/// cheap by comparison (`PassField::path_to`'s own doc: `O(route length)`, a descent over an
/// ALREADY-FILLED field) and is recomputed on every call regardless, straight off `self.field`.
struct AnchoredOverlay {
    /// The [`GameScene::overlay_anchor_hex`] this was built for -- a mismatch is this cache's own
    /// invalidation signal, mirroring [`GridOverlayKey::anchor`] but WITHOUT `cursor` (that is
    /// exactly the field this split exists to stop invalidating this half of the cache).
    anchor: usize,
    /// The finished wave flood -- kept around (not just its `front`/`path` OUTPUTS) so
    /// [`PassField::path_to`] can descend it fresh on every call without re-running
    /// [`PassField::compute`].
    field: PassField,
    front: Vec<[f32; 3]>,
    /// Every crossing-point hex on this level -- grid-only, but recomputed alongside `front` rather
    /// than given its own cache key, since nothing on a loaded level ever changes what
    /// [`CrossingPoints::from_grid`] returns; keying it by [`Self::anchor`] anyway costs nothing
    /// (it is naturally invalidated no more often than `front` already is) and avoids a THIRD cache
    /// shape for a value this cheap to keep alongside these two.
    joint: Vec<[f32; 3]>,
    /// M5.5a: which [`GameScene::population_placements`] entry occupies [`Self::anchor`], resolved
    /// ONCE alongside `front`/`joint` (reusing the SAME `occupancy` that cache-miss branch already
    /// built for `occupant_lookup`) so [`GameScene::overlay_anchor_movement`] -- and therefore
    /// [`GameScene::cursor_route_cost`], the hot path a per-frame HUD would exercise -- does not
    /// pay for a fresh [`GameScene::occupancy_by_hex`] allocation on every call. A review found the
    /// pre-cache version doing exactly that: an allocation sized to the whole grid on every single
    /// `cursor_route_cost` call, right next to a `grid_overlay_layers` that had already gone out of
    /// its way to avoid the equivalent double-allocation for `front` itself.
    ///
    /// M5.7 keeps the INDEX rather than a clone of the body's `movement` snapshot: MP is a live
    /// balance now ([`PopulationPlacement::current_mp`]), and a clone taken at cache-fill time would
    /// be exactly the stale-snapshot bug this milestone exists to remove. Reading through the index
    /// costs one bounds-checked `Vec` index and can never disagree with the body itself.
    anchor_index: Option<usize>,
}

/// M5.3: a fixed FALLBACK move budget for the debug `front_grid`/`path_grid` layers, in hexes --
/// used only when there is no real [`crate::logic::movepoints::CharacterMovement`] to compute one
/// from (`Self::overlay_anchor_movement`'s own doc: no `unit_inv.txt`, or an anchor that is not a
/// `people.txt` body). M5.5a replaced the UNCONDITIONAL use this constant used to get with the real
/// `MP / mp_per_hex` budget (`crate::logic::movepoints::hex_budget`) whenever the anchor body's
/// movement snapshot is available -- see [`GameScene::grid_overlay_layers`]'s own call site. Chosen
/// purely to make `front_grid` visible on a typical level without covering the whole map when the
/// real number cannot be had -- not a measured value.
const GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES: u32 = 6;

/// M8.3: how many message lines the pane keeps. **This port's own number** -- the original's pane
/// is a widget with its own height and its own fade, both of which live in
/// `Scripts/interface/*.txt` and have not been read. Eight lines is what fits inside
/// `MessageWindow.txt`'s own `message_box` (`270,240,595,470`) at `smallest`'s line height.
const MESSAGE_LINES: usize = 8;

/// The face the message pane draws in — the shipped set's small message font, and the one 51 of
/// the corpus's 74 `text_font` cells name.
const MESSAGE_FACE: &str = "msg_s";

/// The HUD's own table, `Scripts/interface/GameScreen.txt`.
const HUD_SCREEN: &str = "GameScreen";

/// M8 block 4: the person monitor `sub_461C70` news six of (`this+88 .. this+135`).
const MONITOR_SCREEN: &str = "PersonMonitor";

/// M8 block 4 ≙ `GameScreen::MessageWindow` (`this+84`, `sub_463200`): the real message pane, a
/// nested `Dialog` of its own with a `textbox` and two scroll arrows.
///
/// ⭐ This REPLACES M8.3's stand-in, which drew the lines as bare text in the TOP-LEFT corner
/// because the bottom-left is `GameScreen/metal`'s. The original's window is bottom-RIGHT
/// (`230,215,630,480`, `link=right_bottom`) and that is where it is now.
const MESSAGE_SCREEN: &str = "MessageWindow";

/// M8 block 9 ≙ the curtain's own table, `Scripts/interface/HiddenMovementScreen.txt` — the sheet
/// `sub_473E10` reads. Deliberately NOT in [`IN_GAME_SCREENS`]: it is not a frame the player opens,
/// and its two widgets are re-parented by the constructor rather than drawn as authored.
const HIDDEN_MOVEMENT_SCREEN: &str = "HiddenMovementScreen";

/// M8 block 4, part B: the five in-game screens this milestone builds as frames, by the stem
/// [`GameScreenState::screen_name`](crate::logic::screens::GameScreenState::screen_name) hands out.
///
/// `JournalScreen`'s three tabs are separate sheets of their own (`JournalSheet.txt`,
/// `DatabaseSheet.txt`, `NavigationSheet.txt`) and are loaded alongside it — the recon report is
/// explicit that there are THREE tabs and four sheet files, `NewsSheet` having no tab button at
/// all (`docs/audit/m8/recon-screens.md` §7.4, refutation 4).
/// ⭐ `PanicScreen` is here because the claim that it is missing turned out to be false.
/// `HANDOFF.md` had `FormMgr::enter_panic` blocked on "there is no `PanicScreen.txt` in the KDR
/// packs — first find out what KDR replaces it with". There is one:
/// `Data_unpacked/datavz/Scripts/Interface/PanicScreen.txt`, in the overlay
/// [`crate::shell::assets`] already mounts under `kdr_scripts`. It is one line long — a single
/// `content` textbox, `link=center`, font `biggest`, colour `16777215`, text `PANIC` — and
/// `sub_550B40` overwrites that text with the panicking body's own before showing it.
const IN_GAME_SCREENS: &[&str] = &[
    "InventoryScreen",
    "HeroInfoScreen",
    "DescriptionScreen",
    "JournalScreen",
    "TradeScreen",
    "JournalSheet",
    "DatabaseSheet",
    "NavigationSheet",
    "PanicScreen",
];

/// The three tabs of `JournalScreen`, in the order their buttons sit on the sheet — the sheet each
/// one shows, and the `static` whose lit state marks it as current.
const JOURNAL_TABS: [(&str, &str); 3] = [
    ("database", "DatabaseSheet"),
    ("journal", "JournalSheet"),
    ("navigation", "NavigationSheet"),
];

/// M5.4: [`PassField::compute`]/[`PassField::border`]'s `occupant` closure, over
/// [`GameScene::occupancy_by_hex`]'s own output -- a free function returning a fresh closure
/// rather than a bare closure expression at each of [`GameScene::grid_overlay_layers`]'s two call
/// sites, since `occupant` is required by BOTH `PassField::compute` and `PassField::border`
/// (`PassField::border`'s own doc: "must be the SAME predicate") and a closure borrowing
/// `occupancy` is only trivially `Copy` if the compiler happens to infer a by-reference capture --
/// spelling the borrow out explicitly here removes any doubt.
fn occupant_lookup(occupancy: &[Option<u32>]) -> impl Fn(usize) -> Option<u32> + '_ {
    move |hex: usize| occupancy.get(hex).copied().flatten()
}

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

/// Debug/capture overrides for a level load -- `-pose`/`-entry`/`-phase`/`-possess-any`, bundled
/// into one struct so [`GameScene::load_debug`]/[`GameScene::load_node_debug`] each take ONE new
/// parameter no matter how many more debug flags a future milestone adds. M5.4 review: this
/// replaced a `load_debug`/`load_debug_with_possession` (and matching `load_node_debug`/
/// `load_node_debug_with_possession`) twin-function pair that `-possess-any` had introduced --
/// each already six positional parameters deep, the last a bare `bool` with nothing at the call
/// site marking which position it was. `Default` matches every pre-M5.4 call site's own "nothing
/// overridden" behaviour exactly, so [`GameScene::load_node`]/[`GameScene::load_node_posed`] build
/// one of these instead of forwarding `None`/`None`/`None`/`false` by hand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DebugOptions {
    /// `-pose x,y,z,yawDeg,pitchDeg` -- see [`GameScene::set_camera_pose`].
    pub pose: Option<[f32; 5]>,
    /// `-entry N` -- see [`GameScene::aim_camera_at_entry`]. Loses to `pose` when both are given
    /// (`GameScene::load_debug`'s own doc).
    pub entry: Option<u8>,
    /// `-phase N` -- see [`GameScene::campaign_phase`]/[`load_population`]'s own doc.
    pub phase: Option<u32>,
    /// `-possess-any` -- see [`GameScene::possess_any`]'s own doc.
    pub possess_any: bool,
    /// `-give <sys_name>` -- see [`crate::core::cli::LaunchOptions::give`]'s own doc for what
    /// this names and why it exists at all (M5.7, deferred out of M4).
    ///
    /// Applied in [`load_population`] itself, NOT as a post-construction override the way
    /// `pose`/`entry`/`possess_any` are (`GameScene::load_debug`'s own doc) -- swapping a body's
    /// held item changes which prop `.SKIN` its `held_kind` resolves to, which is baked into the
    /// GPU character batch at load time, so there is no cheap way to apply this after the fact.
    /// Only bodies whose `hands` slot ALREADY resolves an item ([`hold::held_item`] returns
    /// `Some`) are swapped — a `None` `held_item` covers every unarmed body (civilians whose
    /// `hands` cell is empty) as well as every [`Section::Vehicles`]/[`Section::Traders`] body
    /// (never reaches [`hold::held_item`] at all, `load_population`'s own per-section `match`),
    /// so this one check is exactly "does not touch anybody the flag is not about".
    pub give: Option<String>,
    /// `-sandbox` -- M7.0d: pin the scene out of combat mode for the session. See
    /// [`crate::core::cli::LaunchOptions::sandbox`] for why this is a pin rather than a toggle,
    /// and why it is not an invented state. Applied post-construction, the same way
    /// `pose`/`entry`/`possess_any` are.
    pub sandbox: bool,
    /// `-autoturn` -- M8.3: hand the player's turn straight back to the ring every time it arrives,
    /// so a run with nobody at the keyboard shows the AI sides playing theirs. See
    /// [`crate::core::cli::LaunchOptions::autoturn`].
    pub autoturn: bool,
    /// `-freelook` -- see [`crate::core::cli::LaunchOptions::free_look`]. Off means the mouse can
    /// never grab the camera and `T` is inert.
    pub free_look: bool,
}

impl DebugOptions {
    /// Builds the debug overrides straight out of a parsed `-pose`/`-entry`/`-phase`/
    /// `-possess-any`/`-sandbox` command line -- `shell::app::route_scene`'s own one-line construction, the
    /// only place a real session ever builds one of these from [`crate::core::cli::LaunchOptions`]
    /// (every OTHER caller either uses [`DebugOptions::default`] or builds one by hand for a
    /// narrower override, same as before M5.4).
    #[must_use]
    pub fn from_launch_options(options: &crate::core::cli::LaunchOptions) -> Self {
        Self {
            pose: options.pose,
            entry: options.entry,
            phase: options.phase,
            possess_any: options.possess_any,
            give: options.give.clone(),
            sandbox: options.sandbox,
            autoturn: options.autoturn,
            free_look: options.free_look,
        }
    }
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
            // A level entered by walking through an exit never carries `-give` (M5.7's own doc:
            // the flag is a level-load-time gallery tool, not campaign state to carry forward).
            None,
        )
    }

    /// [`Self::load_from_bytes_with_trace_and_phase`]'s real body, plus the squad-carry-over
    /// argument neither it nor any other public loader ever supplies (they all pass `None`,
    /// preserving their exact pre-existing behavior) -- only [`Self::load_arriving`] passes `Some`.
    /// `give` is likewise `None` from every caller except [`Self::load_debug`] -- see
    /// [`DebugOptions::give`]'s own doc.
    #[allow(clippy::too_many_arguments)]
    fn load_from_bytes_with_trace_and_phase_and_incoming(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
        phase: Option<u32>,
        incoming: Option<IncomingSquad>,
        give: Option<&str>,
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
        let mut sealed_grid = grid.clone().map(SealedGrid::seal);
        // Built off the SEALED grid, since that is the table a door's edge writes land in.
        let level_doors = sealed_grid
            .as_ref()
            .map_or_else(doors::Doors::default, |sealed| {
                doors::Doors::from_grid(sealed)
            });
        // `sub_436100`'s tail: every cell-blocking object seals its own cells the moment the
        // level's entities are built, over BOTH the `.grid`'s authored costs and the loader's
        // seal. Wired here, before the first `PassField::compute`, because the shipped grids do
        // NOT spell these cells shut -- 6398 of 7251 of them parse fully passable, which is why
        // the port walked squads through closed doors and parked drones under garbage bins.
        if let Some(sealed) = sealed_grid.as_mut() {
            level_doors.seal_all(sealed.door_edges_mut());
        }
        // The squad this scene ends up with: the SAME one it was handed, if any (never re-formed --
        // `GameScene::squad`'s own doc), or an empty one when there is no grid at all to form or
        // land anybody against (a level whose grid fails to parse loses no squad member that was
        // never rendered here in the first place; it simply carries nothing forward either).
        let mut squad = Squad::default();
        let mut population_placements = Vec::new();
        let mut stance_pools = Vec::new();
        // M5.8: `None` when there is no grid at all (nothing was placed, so nothing can be
        // repriced), and when `unit_inv.txt` itself failed to load -- see `GameScene::unit_inv`.
        let mut unit_inv = None;
        // M7.8: empty when no grid was loaded at all -- then no body exists to hold an item either.
        let mut item_tables = ItemTables::default();
        // M7.2/M7.3: likewise -- with no grid there is no body to have a faction or a morale.
        let mut alignment_graph = alignment::Alignment::default();
        let mut panic_table = panic::PanicTable::default();
        // Unlike the tables above this one has nothing to do with the grid: `sub_448F40` reads it
        // on first use, not per level, and a level with no bodies still has an audible world.
        // CP1251 in the description cells never reaches a lookup key -- every scheme and event
        // name in the file is ASCII.
        let sound_schemes = match assets.asset_bytes("scripts/species/sounds.txt") {
            Ok(bytes) => sound::SoundSchemes::parse(&String::from_utf8_lossy(&bytes)),
            Err(error) => {
                diagnostics.insert(format!("species sound schemes: {error}"));
                sound::SoundSchemes::default()
            }
        };
        // `load_effects` parses the same file, but only when the map places a static effect, and
        // it drops the table when it is done. Impact and explosion sounds are named by systems no
        // placement mentions (`hit_small_sparks`, `model_destruct`, ...), so the table has to
        // outlive the load and exist on maps with no placed effects at all.
        let effect_table = match assets.effects_table_text() {
            Ok(text) => EffectTable::parse(&text),
            Err(error) => {
                diagnostics.insert(format!("no effect sounds: {error}"));
                EffectTable::default()
            }
        };
        if let Some(grid) = grid.as_ref() {
            let effective_phase = phase.map_or(0, |value| i32::try_from(value).unwrap_or(i32::MAX));
            let population = load_population(
                &assets,
                level_name,
                grid,
                effective_phase,
                incoming.as_ref(),
                give,
                &mut diagnostics,
            );
            character_summary = population.summary;
            squad = population.squad;
            population_placements = population.placements;
            stance_pools = population.stance_pools;
            unit_inv = population.unit_inv;
            item_tables = population.item_tables;
            alignment_graph = population.alignment;
            panic_table = population.panic_table;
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
        // Built from the SAME `assembly.prepared` about to move into `Self::prepared` below --
        // borrowed here, before the move, purely CPU work (`gameplay_trace_geometry`'s own doc:
        // no GPU device involved).
        let world_trace = gameplay_trace_geometry(&assembly.prepared);
        eprintln!(
            "kdr level {level_name}: gameplay_trace_triangles={}",
            world_trace.triangle_count()
        );
        load_trace.level_leave(true).map_err(GameLoadError::Trace)?;
        // M8.3/M8.4: read before `assets` is moved into the scene below.
        let strings = load_string_table(&assets);
        let (hud, in_game_screens, mut ui_resources, fonts, forms) =
            load_interface(&assets, &strings);
        load_portraits(&assets, &population_placements, &mut ui_resources);
        let mut scene = Self {
            assets,
            level_name: level_name.to_owned(),
            prepared: assembly.prepared,
            world_trace,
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
            stance_pools,
            pending_stance_pools: Vec::new(),
            unit_inv,
            grid_overlay_visible: false,
            grid_overlay: None,
            grid_overlay_dirty: true,
            anchored_overlay: None,
            pick_body_scratch: Vec::new(),
            // See the field's own doc: the tactical cursor is what a tactical game starts in, and
            // free-look is the mode that has to be asked for.
            tactical_cursor: true,
            free_look_enabled: false,
            person_camera_return: None,
            // Starts `false` regardless of what a caller eventually wants: threading
            // `-possess-any` through this constructor would mean adding a parameter to all SEVEN
            // loader entry points between here and `Self::load`/`Self::load_debug` (none of which
            // otherwise need to know about M5.4 at all) for a value only [`Self::load_debug`]'s
            // own caller (`shell::app::route_scene`) ever actually has. [`Self::set_possess_any`]
            // is the same "construct plain, override after" seam
            // [`Self::set_clock_seconds`]/[`Self::set_gamma`] already established for exactly this
            // reason; [`Self::load_debug`] calls it once, right after construction, so every
            // caller that goes through that entry point still gets the flag applied before the
            // scene is ever rendered or clicked on.
            possess_any: false,
            selected: None,
            frame_size: (0, 0),
            cursor_screen: None,
            cursor_pick: None,
            cursor_pick_dirty: true,
            grid_world_extent: None,
            held_mouse_buttons: (false, false, false),
            cursor_delta: (0.0, 0.0),
            squad_introduced: false,
            selection_diagnostics: true,
            refused_selection_diagnostics: BTreeSet::new(),
            active_movement: None,
            active_rotation: None,
            active_shot: None,
            pending_shot_action: None,
            sweep_origin: BTreeMap::new(),
            turn_counter: 0,
            autoturn: false,
            just_stopped_movement: None,
            turn_ring: Self::seat_registered_sides(),
            item_tables,
            sound: sound::SoundBridge::default(),
            sound_schemes,
            effect_table,
            doors: level_doors,
            level_objects: objects::LevelObjects::from_document(&document),
            alignment: alignment_graph,
            panic_table,
            // The player's own turn is the one the ring parks on first, and its mask is empty.
            camera_mask: hidden_movement::CameraMask::for_player_turn(),
            hidden_movement_checkboxes: 0,
            last_progress_logged: -1.0,
            fonts,
            hud,
            ui_resources,
            screens: crate::logic::screens::Screens::new(),
            forms,
            in_game_screens,
            screen_page: 0,
            inventory_slot_table: None,
            held_item: None,
            purse: crate::logic::trade::Purse::new(),
            strings,
            messages: Vec::new(),
            rng: Lehmer::new(level_population_seed(level_name)),
            // M5.7: recomputed from vision by `begin_next_turn` immediately below, before anything
            // can read it -- `sub_5C3240`'s own ctor likewise starts the singleton IN combat
            // (`+16 = 1`) and lets the first visibility recompute settle it.
            combat_mode: true,
            combat_mode_override: None,
            last_shot_from_rear: None,
            world_drops: crate::logic::death::WorldDrops::new(),
            // M8 block 8: the mode bit starts DOWN -- `GameForm`'s own `+40` is zeroed by its
            // constructor and only the key raises it.
            hack_mode: false,
            // M8 block 5: nothing is held before the first key event, which is also what
            // `byte_70DC88` holds after DirectInput's own zeroing.
            held_keys: cursor_manager::HeldKeys::default(),
        };
        // M7.1: the driver's own sentinel frame -- `current == 7` starts slot 0's turn and ticks
        // nobody (`crate::logic::turn_ring`'s module doc). In the original this is simply the first
        // frame after level entry; here it is pumped once during load so that a body's movement
        // points are restored before any caller can read them, and `GpuScene::tick` carries every
        // frame after it.
        // M8.6: the roster, printed once, before any turn runs. Without it a live log names bodies
        // by index and nothing says who that index IS or where it started -- which made "what
        // happened on the map" unanswerable after the fact.
        scene.log_population_roster();
        scene.pump_turn_ring();
        Ok(scene)
    }

    /// M8.6: one line per placed body -- index, name, side, hex, world position, weapon, MP.
    ///
    /// The index is the SAME one every later line uses (`MOVE body #7`, `still holding: #7:...`),
    /// so this table is what turns those lines back into a map.
    fn log_population_roster(&self) {
        eprintln!(
            "\n================ ROSTER: {} bodies on {} ================",
            self.population_placements.len(),
            self.level_name,
        );
        for (index, placement) in self.population_placements.iter().enumerate() {
            let armed = if Self::body_weapon(placement, &self.item_tables).is_some() {
                "armed"
            } else {
                "unarmed"
            };
            let hp = placement
                .health
                .map_or_else(|| "-".to_owned(), |health| health.current.to_string());
            eprintln!(
                "  #{index:<3} {:<18} {:<10} {:<9} hex {:<6} ({:>7.1},{:>7.1},{:>6.1}) \
                 facing {:>6.1} deg  hp {hp:<4} mp {:<4} {armed}",
                placement.sys_name,
                placement.team,
                format!("{:?}", placement.section),
                placement.hex,
                placement.position[0],
                placement.position[1],
                placement.position[2],
                placement.facing_degrees,
                placement
                    .current_mp
                    .map_or_else(|| "-".to_owned(), |mp| mp.to_string()),
            );
        }
        eprintln!();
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

    /// The M5.4 debug flag — see [`crate::logic::squad::can_select`]'s own doc for exactly what
    /// setting this bypasses. [`Self::load_debug`] calls this once, right after construction, for
    /// `-possess-any`; `KeyP` (`Self::on_event`) calls it again, live, to flip it mid-session.
    #[must_use]
    pub fn possess_any(&self) -> bool {
        self.possess_any
    }

    /// Overrides [`Self::possess_any`] — see that method's own doc.
    pub fn set_possess_any(&mut self, possess_any: bool) {
        self.possess_any = possess_any;
    }

    /// Overrides [`Self::selection_diagnostics`] (`true` by default) -- `false` silences
    /// [`Self::select`]'s stderr line, for a capture/test that selects many bodies in a loop and
    /// does not want one line per selection (`Self::selection_diagnostics`'s own doc).
    pub fn set_selection_diagnostics(&mut self, enabled: bool) {
        self.selection_diagnostics = enabled;
    }

    /// M5.4: the currently selected body, as an index into [`Self::population_placements`] — for
    /// a test/capture that wants to assert or drive selection without going through
    /// [`Self::on_event`]. See [`Self::debug_select`] to set it the same way, and
    /// [`Self::debug_select_by_hex`] for a capture-friendly "select whoever stands on this hex"
    /// convenience `examples/shoot.rs` uses.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Selects [`Self::population_placements`]`[index]` the same way a tactical click would --
    /// a thin wrapper over [`Self::try_select`] (the SAME gate [`Self::handle_tactical_click`]
    /// itself calls, not a re-implementation of it) -- for a test/capture that wants the real
    /// selection path without driving mouse events through [`Self::on_event`]. Returns whether the
    /// selection actually happened (`false` when `index` is out of range, or the gate refuses it).
    pub fn debug_select(&mut self, index: usize) -> bool {
        self.try_select(index)
    }

    /// [`Self::debug_select`], but naming a HEX instead of an already-known placement index —
    /// selects the FIRST [`Self::population_placements`] entry standing on `hex`, per this
    /// module's own "which body owns a hex" convention ([`Self::squad_anchor_hex`]'s doc). `false`
    /// when nothing stands on `hex`, or the gate refuses the body that does.
    pub fn debug_select_by_hex(&mut self, hex: usize) -> bool {
        let Some(index) = self
            .population_placements
            .iter()
            .position(|placement| placement.hex == hex)
        else {
            return false;
        };
        self.debug_select(index)
    }

    /// ⭐ M8 (camera block) test/capture hook: the `Space` key's own camera focus
    /// ([`Self::center_camera_on`] -> [`Camera::focus_on`], the original's `sub_494300`) on
    /// whatever [`Self::selected`] currently is, without driving a key event through
    /// [`Self::on_event`]. `false` when nothing is selected, or the selection has no placement.
    pub fn debug_focus_camera_on_selected(&mut self) -> bool {
        let Some(position) = self
            .selected
            .and_then(|index| self.population_placements.get(index))
            .map(|placement| placement.position)
        else {
            return false;
        };
        // 0 seconds: a capture renders the very next statement, so a 0.2 s flight would photograph
        // the camera where it STARTED. Named in any report that uses it, per this file's own lesson.
        self.center_camera_on_over(position, 0.0);
        self.settle_camera();
        true
    }

    /// ⭐ M8 (camera block) test/capture hook: what the focus search actually MEASURED — the sixteen
    /// `(azimuth°, clearance)` pairs [`Self::focus_direction_for`] scored for `position`, `None`
    /// clearance meaning nothing blocked that candidate.
    ///
    /// This exists because the search is the one part of the camera whose output cannot be read off
    /// a screenshot: a frame with a wall in it proves nothing on its own, since it is equally
    /// consistent with "the search picked a blocked side" and with "every side is blocked". The
    /// numbers separate those two.
    #[must_use]
    pub fn debug_focus_clearances(&self, position: [f32; 3]) -> Vec<(f32, Option<f32>)> {
        let target = glam::Vec3::from_array(position);
        let base = camera_focus::base_azimuth_radians(self.camera.position(), target);
        (0..camera_focus::CANDIDATE_COUNT)
            .map(|k| {
                let candidate = camera_focus::candidate_direction(base, k);
                let clearance = self
                    .world_trace
                    .cast(
                        target.to_array(),
                        candidate.to_array(),
                        camera_focus::UNOBSTRUCTED_DISTANCE,
                    )
                    .map(|hit| hit.distance);
                (candidate.y.atan2(candidate.x).to_degrees(), clearance)
            })
            .collect()
    }

    /// Test/capture hook for the `Home` key's own roof cycle ([`Self::toggle_roofs`],
    /// `sub_570080`) -- a capture taken from inside a building is looking through the roof
    /// otherwise, this port having deliberately not reproduced the original's automatic roof hiding
    /// (`oracle/KNOWN_DIVERGENCES.md`, M2.4).
    pub fn debug_toggle_roofs(&mut self) {
        self.toggle_roofs();
    }

    /// ⭐ M8 (camera block) test/capture hook: `wheel_units` notches of the mouse wheel's zoom
    /// ([`Camera::zoom_from_wheel`], the original's `sub_4C63D0`), positive zooming IN.
    pub fn debug_zoom_camera(&mut self, wheel_units: f32) {
        self.camera.zoom_from_wheel(wheel_units);
        self.cursor_pick_dirty = true;
    }

    /// ⭐ M8 (A) test/capture hook: the `eyes` button ([`Self::toggle_person_camera`]), the exact
    /// path the HUD's own widget runs. Named so a report cannot claim it exercised the button when
    /// it only poked the camera.
    pub fn debug_toggle_person_camera(&mut self) {
        self.toggle_person_camera();
    }

    /// ⭐ M8 (A): which body the camera is riding — the port's `*(*(cam+76) - 4) == 2`.
    #[must_use]
    pub fn debug_person_camera_body(&self) -> Option<usize> {
        self.camera.attached_body()
    }

    /// M5.5b test/capture hook: this level's own parsed `.grid` (`Self::grid`), read-only -- for a
    /// corpus test that wants the RAW file contents (hex centres, property blocks, `hexes.len()`).
    /// `None` for a level with no grid (or one that failed to parse) -- same as every other
    /// `.grid`-dependent feature in this scene.
    ///
    /// ⚠️ **Not the table this scene routes on.** Passability comes from
    /// [`Self::debug_sealed_grid`], and re-deriving it with `SealedGrid::seal(debug_grid().clone())`
    /// silently drops the post-load pass and answers a DIFFERENT question -- see that method's doc
    /// for the h_house numbers.
    #[must_use]
    pub fn debug_grid(&self) -> Option<&Grid> {
        self.grid.as_ref()
    }

    /// The very table this scene's own pathfinding reads (`Self::sealed_grid`), read-only -- what a
    /// corpus test must build its [`crate::logic::path::PassField`] on if it intends to agree with
    /// [`Self::start_move_to_cursor`].
    ///
    /// This exists because `SealedGrid::seal(scene.debug_grid().clone())` is NOT the same grid, and
    /// the difference is enormous. The load path is parse -> [`SealedGrid::seal`] ->
    /// [`crate::logic::doors::Doors::seal_all`] (`sub_436100`'s tail), and only that third step
    /// shuts the level's doors; re-sealing the raw grid reproduces the first two and stops. On
    /// `h_house` a body standing on hex `2567` reaches **2168** hexes without the third step and
    /// **46** with it -- the single doorway hex `door05` owns 2084 of that difference, because the
    /// body is inside a room whose only exit is that door. A test that picks its target from the
    /// re-sealed grid therefore aims through a shut door and the scene, correctly, refuses to move.
    ///
    /// `None` exactly when [`Self::debug_grid`] is.
    #[must_use]
    pub fn debug_sealed_grid(&self) -> Option<&SealedGrid> {
        self.sealed_grid.as_ref()
    }

    /// M5.4: pins [`Self::cursor_pick`] to a specific hex directly, bypassing
    /// [`Self::update_cursor_pick`]'s screen-space unproject entirely — for a test/capture that
    /// wants a deterministic `path`/`front` overlay (routed to an exact hex) without a window, a
    /// physical cursor position, or a frame size to unproject against. `None` clears it, matching
    /// hovering nothing.
    ///
    /// Also clears [`Self::cursor_pick_dirty`], which starts `true` on a fresh scene: without that,
    /// the first consumer to go through [`Self::refresh_cursor_pick_if_dirty`] (
    /// [`Self::handle_tactical_click`], [`Self::use_object_at_cursor`]) would immediately throw the
    /// pinned pick away and re-derive `None` from a scene that has no cursor position and no frame
    /// size — i.e. the seam would silently do nothing for exactly the callers that need it most.
    pub fn debug_set_cursor_hex(&mut self, hex: Option<usize>) {
        self.cursor_pick_dirty = false;
        self.cursor_pick = hex.and_then(|hex| {
            let grid = self.grid.as_ref()?;
            let point = grid.hexes.get(hex)?.center;
            Some(Pick::Hex {
                hex,
                point,
                distance: 0.0,
            })
        });
    }

    #[must_use]
    pub fn load_trace(&self) -> &LevelTrace {
        &self.load_trace
    }

    #[must_use]
    pub fn prepared(&self) -> &PreparedLevel {
        &self.prepared
    }

    /// The level's real-triangle gameplay trace ([`Self::world_trace`]'s own doc) -- exposed for
    /// a caller (in practice, a corpus test measuring how much [`pick::pick_ray_world`]/
    /// [`vision::body_visible`]'s answers changed once this replaced their own coarser
    /// approximations) that wants the SAME trace this scene's own cursor pick and vision queries
    /// use, without duplicating [`gameplay_trace_geometry`]'s own call.
    #[must_use]
    pub fn world_trace(&self) -> &WorldTrace {
        &self.world_trace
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

    /// Every body this load placed, reduced to what [`PopulationPlacement`] carries -- a
    /// read-only window onto [`Self::population_placements`] for a caller (in practice,
    /// `examples/shoot.rs`'s M5.4 `select=HEX` capture hook) that needs to find a hex to select
    /// without duplicating this scene's own placement bookkeeping.
    #[must_use]
    pub fn population_placements(&self) -> &[PopulationPlacement] {
        &self.population_placements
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
        Self::load_node_debug(assets, level_name, &DebugOptions::default())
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
        Self::load_node_debug(
            assets,
            level_name,
            &DebugOptions {
                pose,
                ..DebugOptions::default()
            },
        )
    }

    /// [`Self::load_node_posed`] plus every OTHER debug override [`DebugOptions`] carries -- a
    /// thin `SceneNode`-wrapping shell over [`Self::load_debug`]; see that method for the actual
    /// override logic and for a way to inspect the result in tests.
    pub fn load_node_debug(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
    ) -> SceneNode {
        match Self::load_debug(assets.clone(), level_name, options) {
            Ok(scene) => SceneNode::Gpu(Box::new(scene)),
            Err(error) => Self::diagnostic_node(assets, error.to_string()),
        }
    }

    /// [`Self::load`] plus every debug/capture override [`DebugOptions`] bundles
    /// (`-pose`/`-entry`/`-phase`/`-possess-any`), returning the concrete scene rather than an
    /// opaque `SceneNode` so a caller (in practice, a test) can inspect the resulting camera,
    /// [`Self::campaign_phase`] and [`Self::possess_any`] directly. [`Self::load_node_debug`] is
    /// exactly this wrapped for the shell.
    ///
    /// `options.pose` wins over `options.entry` when both are given: `-pose` is the flag that
    /// guarantees an exact reproducible frame, `-entry` only an approximate one aimed at a
    /// crossing point. `options.possess_any` is applied through [`Self::set_possess_any`] right
    /// after construction -- that setter's own doc explains why this is a post-construction
    /// override rather than a constructor field.
    ///
    /// M5.4 review: this ONE `&DebugOptions` parameter replaced a `load_debug`/
    /// `load_debug_with_possession` TWIN-FUNCTION pair (and the matching `load_node_debug` pair)
    /// that M5.4's own `-possess-any` flag had introduced -- each already six positional
    /// parameters deep, the last a bare `bool` a call site could trivially pass in the wrong
    /// position. [`DebugOptions`]'s own doc has the rest of the reasoning; the point of THIS
    /// signature specifically is that M5.5's own next debug flag adds a [`DebugOptions`] field,
    /// not a THIRD twin function.
    pub fn load_debug(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
    ) -> Result<Self, GameLoadError> {
        // Not `Self::load_with_phase` (which every OTHER public loader goes through): `-give`
        // (M5.7) has to reach [`load_population`] itself -- see [`DebugOptions::give`]'s own doc
        // for why it cannot be applied post-construction the way `pose`/`entry`/`possess_any`
        // are below -- and [`load_with_phase`]'s own public signature is not this flag's to grow
        // (`DebugOptions`'s own doc: exactly the twin-function trap this struct exists to avoid).
        let level_bytes = assets
            .level_bytes(level_name)
            .map_err(GameLoadError::Asset)?;
        let mut load_trace = LevelTrace::default();
        let mut scene = Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            level_name,
            &level_bytes,
            &mut load_trace,
            options.phase,
            None,
            options.give.as_deref(),
        )?;
        scene.set_possess_any(options.possess_any);
        // `-freelook`: the only place free-look can ever be switched on. Without it the scene
        // stays on its tactical cursor for the whole session and the mouse never grabs the camera.
        scene.free_look_enabled = options.free_look;
        if options.free_look {
            scene.tactical_cursor = false;
            eprintln!(
                "kdr level {level_name}: -freelook: mouse grabs the camera, `T` switches back to \
                 the tactical cursor"
            );
        }
        if options.sandbox {
            // Pin, do not merely set: `refresh_combat_mode` re-asks vision at the start of every
            // turn and at the end of every walk, so anything short of the override would flip back
            // the first time an enemy came into view.
            scene.debug_pin_combat_mode(Some(false));
            eprintln!(
                "kdr level {level_name}: -sandbox: combat mode PINNED off -- move points are not \
                 spent and the turn stays with the player"
            );
        }
        if options.autoturn {
            scene.autoturn = true;
            eprintln!(
                "kdr level {level_name}: -autoturn: the player's turn is handed straight back to \
                 the ring, so the AI sides play on their own"
            );
        }
        if let Some(phase) = options.phase {
            eprintln!(
                "kdr level {level_name}: -phase {phase}: population resolved against this \
                 phase, plus the level-load defaults (M4.6)"
            );
        }
        if let Some(pose) = options.pose {
            scene.set_camera_pose(pose);
        } else if let Some(entry) = options.entry {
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

    /// ⭐ M8 (camera block, A1): what the camera focuses on when the player asks it to — the
    /// selection's position, or the squad's own anchor body when nothing is selected.
    ///
    /// The fallback is the whole of live-run defect A1: on entering a level this port selects
    /// nobody, so `Space` aimed at `Self::selected == None` and did **nothing at all**, which is
    /// how the first M8 camera pass could measure a perfect focus and still ship a dead key — the
    /// capture harness selected a body first and the game never did (`HANDOFF.md`'s own trap).
    ///
    /// ⚠️ Whether the ORIGINAL enters a level with the squad already selected is UNRESOLVED, so this
    /// deliberately does not invent a selection: it leaves `Self::selected` alone and only answers
    /// the camera's question. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    fn focus_subject_position(&self) -> Option<[f32; 3]> {
        self.selected
            .and_then(|index| self.population_placements.get(index))
            .or_else(|| {
                self.population_placements.iter().find(|placement| {
                    placement.team == squad::PLAYER_TEAM && placement.section == Section::People
                })
            })
            .map(|placement| placement.position)
    }

    /// M5.4: the hex [`Self::grid_overlay_layers`]'s `front`/`path` layers anchor from --
    /// [`Self::selected`]'s own hex when something is selected (task brief requirement 5: "оверлей
    /// от выделенного"), [`Self::squad_anchor_hex`] otherwise, so a session that never selects
    /// anything keeps the exact M5.3 preview it always had.
    #[must_use]
    fn overlay_anchor_hex(&self) -> Option<usize> {
        self.selected_hex().or_else(|| self.squad_anchor_hex())
    }

    /// M5.5a: [`Self::overlay_anchor_hex`]'s OWN [`PopulationPlacement::movement`] snapshot --
    /// `None` whenever there is no anchor at all, OR whichever body stands on it never got one
    /// (`PopulationPlacement::movement`'s own doc: no `unit_inv.txt`, or a `tech.txt`/trader
    /// anchor). [`Self::cursor_route_cost`] reads this.
    ///
    /// **Fast path:** if [`Self::anchored_overlay`] is already cached for THIS exact anchor, reads
    /// [`AnchoredOverlay::anchor_movement`] straight off it -- zero allocation, that field's own doc
    /// has the review finding this exists to fix (a fresh, per-call
    /// [`Self::occupancy_by_hex`] allocation on every `cursor_route_cost` call, the exact
    /// double-allocation [`Self::grid_overlay_layers`] itself already went out of its way to avoid
    /// for `front`). **Slow path:** falls back to a direct, one-off [`Self::occupancy_by_hex`]
    /// lookup when there is no fresh cache to read yet (this is called before
    /// [`Self::grid_overlay_layers`] has ever run for the current anchor -- both this crate's own
    /// tests and a caller that only wants the anchor's OWN stats, not the whole overlay, can hit
    /// this path).
    #[must_use]
    fn overlay_anchor_movement(&self) -> Option<&crate::logic::movepoints::CharacterMovement> {
        let index = self.overlay_anchor_index()?;
        self.population_placements
            .get(index)
            .and_then(|placement| placement.movement.as_ref())
    }

    /// M5.7: which [`Self::population_placements`] entry the overlay anchor's hex holds -- the one
    /// lookup [`Self::overlay_anchor_movement`] and the live-MP readers below share, with the same
    /// cache fast path / [`Self::occupancy_by_hex`] slow path split that method's own doc describes.
    #[must_use]
    fn overlay_anchor_index(&self) -> Option<usize> {
        let hex = self.overlay_anchor_hex()?;
        if let Some(anchored) = self.anchored_overlay.as_ref() {
            if anchored.anchor == hex {
                return anchored.anchor_index;
            }
        }
        let occupancy = self.occupancy_by_hex();
        let index = occupancy.get(hex).copied().flatten()?;
        usize::try_from(index).ok()
    }

    /// M5.7: the overlay anchor's own LIVE movement-point balance
    /// ([`PopulationPlacement::current_mp`]) -- what every MP consumer in this scene now prices
    /// against, instead of the body's turn-start snapshot.
    #[must_use]
    fn overlay_anchor_current_mp(&self) -> Option<i32> {
        self.population_placements
            .get(self.overlay_anchor_index()?)
            .and_then(|placement| placement.current_mp)
    }

    /// M5.7: the move-range budget, IN HEXES, of whoever stands on the overlay anchor --
    /// `sub_581A90`'s own `MP / mp_per_hex` over the LIVE balance
    /// ([`crate::logic::movepoints::hex_budget`], which also answers `0` for an overloaded body).
    ///
    /// **The combat check comes FIRST, before anything about the anchor is looked at.** This is
    /// `sub_530530`'s own short-circuit (`sub_5C3800() || cost <= budget + 1`, disassembled at
    /// `0x530550`): out of combat every reachable hex is accessible, whatever body the overlay is
    /// anchored on and whether or not this port could compute a real budget for it. An earlier
    /// revision asked for the movement snapshot first, so out of combat a body WITH a snapshot got
    /// `u32::MAX` while a vehicle/trader without one got the 6-hex debug fallback -- two rules where
    /// the original has one. [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] is now what it says it is: a
    /// fallback for "no real number can be had", reachable only in combat.
    #[must_use]
    fn overlay_anchor_budget_hexes(&self) -> u32 {
        if !self.combat_mode {
            return u32::MAX;
        }
        let Some(movement) = self.overlay_anchor_movement() else {
            return GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES;
        };
        movepoints::hex_budget(
            self.overlay_anchor_current_mp().unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// The currently [`Self::selected`] body's hex, or `None` when nothing is selected (or the
    /// index has somehow gone stale -- it cannot in practice, [`Self::population_placements`]
    /// never shrinks after load, but this stays a lookup rather than an assumption regardless).
    #[must_use]
    fn selected_hex(&self) -> Option<usize> {
        self.selected
            .and_then(|index| self.population_placements.get(index))
            .map(|placement| placement.hex)
    }

    /// M5.4: the hex [`Self::cursor_pick`] currently reports, or `None` when the cursor is not
    /// over a hex at all (hovering a body, hovering nothing, [`Self::tactical_cursor`] off with a
    /// stale/absent pick, or no pick has been computed yet) --
    /// [`crate::logic::pick::Pick::hex`]'s own "hex and entity are mutually exclusive outcomes"
    /// rule (that type's doc) means this is `None` even while hovering a real, on-screen body.
    ///
    /// This is a read of WHATEVER [`Self::cursor_pick`] currently holds, not a re-derivation from
    /// [`Self::tactical_cursor`]'s own state -- [`Self::debug_set_cursor_hex`] deliberately writes
    /// [`Self::cursor_pick`] directly, bypassing [`Self::update_cursor_pick`]'s screen-space
    /// unproject entirely (that method's own doc), so this CAN return `Some` even with
    /// [`Self::tactical_cursor`] `false` -- `examples/shoot.rs`'s `cursor=HEX` capture hook relies
    /// on exactly that to preview a route with no window, mouse, or tactical mode active at all.
    #[must_use]
    fn cursor_target_hex(&self) -> Option<usize> {
        self.cursor_pick.as_ref().and_then(Pick::hex)
    }

    /// M5.4: which [`Self::population_placements`] index (if any) currently stands on each hex --
    /// [`PassField::compute`]/[`PassField::border`]'s `occupant` closure's data source, so a
    /// placed body actually blocks the wave flood the way requirement 6 of the task brief asks
    /// ("проведи её в `PassField::compute`, чтобы тела блокировали путь"). The port's own body
    /// identifier is simply the placement's own index into [`Self::population_placements`], cast
    /// to `u32` (`PassField::compute`'s own signature): the original's blocker table keys on an
    /// engine-side entity id this port never recovered ([`crate::logic::path`]'s own module doc),
    /// and a placement index is the closest stable, already-available substitute -- it uniquely
    /// identifies a body for exactly as long as one `PassField` computation needs it (the whole
    /// vector never changes after load), which is all [`PassField::compute`]'s own `occupant`
    /// contract requires.
    ///
    /// Built once per [`Self::anchored_overlay`] cache miss (i.e. on an anchor change, not on
    /// every call -- an earlier revision built this fresh on every `grid_overlay_layers` call,
    /// which meant every mouse move re-allocated it; `AnchoredOverlay`'s own doc has the full
    /// review finding this was one symptom of) -- a `Vec<Option<u32>>` sized to the grid is a few
    /// KB even on the largest shipped map (`cybercenter.grid`, 8134 hexes), so the allocation
    /// itself was never the expensive part; the wasted `PassField::compute` flood that consumed it
    /// was.
    ///
    /// **Excludes [`Section::Traders`]**, matching [`Self::update_cursor_pick`]'s own body-candidate
    /// filter -- see that method's doc for why a trader (nothing renders one at all,
    /// `load_population`'s own doc) must not be pickable; the SAME reasoning applies here: an
    /// earlier revision of this method included traders while picking excluded them, so a route
    /// could detour around a hex the player can never see occupied, and hovering that same hex
    /// gave `Pick::Hex` (since nothing pickable stood there) that then silently collapsed back to
    /// the farthest-hex fallback once [`PassField::distance`] reported it unreachable -- two
    /// bespoke answers to the same question, agreeing with neither the render nor each other. Both
    /// now agree: an invisible body blocks nothing.
    #[must_use]
    fn occupancy_by_hex(&self) -> Vec<Option<u32>> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let mut occupancy = vec![None; grid.hexes.len()];
        for (index, placement) in self.population_placements.iter().enumerate() {
            if placement.section == Section::Traders {
                continue;
            }
            // M7.6: a corpse does not block a route. The original walks over its dead -- and this
            // port must not let a body killed in a doorway seal a level shut. ⚠️ It still stands
            // where it fell: nothing here removes the body or drops its loot
            // (`crate::logic::death::corpse_fate` is written and NOT wired), so the visible model
            // stays upright on that hex.
            if placement.health.is_some_and(|health| health.is_dead()) {
                continue;
            }
            for hex in Self::footprint_hexes(grid, placement) {
                let Some(slot) = occupancy.get_mut(hex) else {
                    continue;
                };
                // First writer wins on a hex two bodies somehow share (see
                // `docs/bugs/2026-08-01-overlapping-characters.md`: the corpus invariant is
                // "never happens" on shipped data, but this must not panic if it ever did) --
                // either occupant still blocks the hex, which is the only property `compute`'s
                // wave flood actually reads. M10 made this case ordinary rather than exceptional:
                // two large vehicles parked three cells apart genuinely share ring cells, and the
                // engine's own `sub_55B580` resolves that the same way, by overwriting.
                if slot.is_none() {
                    *slot = Some(index as u32);
                }
            }
        }
        occupancy
    }

    /// M10: every grid cell `placement` occupies right now — its own hex plus
    /// [`PopulationPlacement::footprint_rings`] rings around it
    /// ([`crate::logic::hex::footprint`]), resolved to `grid` indices with off-grid cells dropped.
    ///
    /// One cell for a person and for a `tiny` vehicle, seven for a `small` one, nineteen for
    /// `huge`/`large` — `sub_55B580`'s own shape. Kept as an associated function rather than a
    /// method on [`PopulationPlacement`] because it needs the grid to turn `(x, y)` back into an
    /// index, and a placement deliberately carries no grid reference.
    fn footprint_hexes(grid: &Grid, placement: &PopulationPlacement) -> Vec<usize> {
        let Some((x, y)) = grid.coords(placement.hex) else {
            return Vec::new();
        };
        if placement.footprint_rings == 0 {
            // The overwhelmingly common case (every person on every map): skip the allocation the
            // general path needs and hand back the hex this placement already knows.
            return vec![placement.hex];
        }
        hex::footprint(x, y, placement.footprint_rings)
            .into_iter()
            .filter_map(|(cx, cy)| grid.index(cx, cy))
            .collect()
    }

    /// Every crossing-point hex on `grid` -- the grid-only half of [`AnchoredOverlay::joint`],
    /// pulled out so both branches of [`Self::grid_overlay_layers`] (anchored and anchor-less) can
    /// build it the same way.
    #[must_use]
    fn joint_hexes(grid: &Grid) -> Vec<[f32; 3]> {
        let crossings = CrossingPoints::from_grid(grid);
        crossings
            .numbers()
            .flat_map(|number| crossings.hexes(number).iter().copied())
            .map(|index| grid.hexes[index].center)
            .collect()
    }

    /// M5.3/M5.4: the tactical hex overlay's four layers for THIS scene's current grid/squad/
    /// selection/cursor. `&mut self` (M5.4; M5.3's original version took `&self`) because it now
    /// maintains [`Self::anchored_overlay`], the cache [`AnchoredOverlay`]'s own doc explains --
    /// still callable without going through [`Self::render`]/`KeyG` (a caller like
    /// `examples/shoot.rs`'s `grid` flag just needs a `mut` binding now instead of none at all).
    /// Returns silently (not an error) on every "nothing to show" case -- a level with no grid, or
    /// a grid with nobody on the squad's team placed -- since those are already reported once, at
    /// LOAD time, by the existing `no population: ...` diagnostics this method's own callers
    /// cannot usefully repeat on every call without spamming stderr once M5.4 calls the equivalent
    /// of this per cursor move.
    ///
    /// * `path`: M5.4 -- [`PassField::path_to`] from [`Self::overlay_anchor_hex`] to
    ///   [`Self::cursor_target_hex`], when the cursor is over a hex THIS SAME FIELD can reach
    ///   (task brief requirement 5: "маршрут (`path`) — до гекса под курсором, пересчёт при
    ///   движении мыши"). Falls back to the pre-M5.4 behaviour -- the single FARTHEST reachable
    ///   hex on the grid, ties broken toward the lowest hex index -- whenever there is no cursor
    ///   target at all (hovering a body, hovering nothing, `Self::tactical_cursor` off) OR the
    ///   cursor's hex is outside this field's own reach (an unreachable hex has no `path_to`
    ///   answer regardless; falling back rather than showing nothing keeps `examples/shoot.rs`'s
    ///   `grid` flag -- which never drives a cursor -- showing exactly what it always has). The
    ///   FARTHEST search only runs when it is actually needed (an earlier revision computed it
    ///   unconditionally -- a full pass over the field -- even on the common path where the
    ///   cursor's own hex already answers the question).
    /// * `front`/`joint`: [`AnchoredOverlay::front`]/[`AnchoredOverlay::joint`] verbatim -- see
    ///   that type's own doc for the disassembled `sub_5C1E80` -> `sub_55C270` -> `sub_55D3B0` ->
    ///   `sub_55A080` call chain backing `front`'s specific source, and for why both are cached by
    ///   anchor rather than recomputed on every call.
    /// * `land`: always empty -- landing/transport zones are out of scope for M5.3 (this module's
    ///   own doc).
    ///
    /// M5.4: both wave-search queries pass [`Self::occupancy_by_hex`] as `occupant` (task brief
    /// requirement 6) instead of M5.3's `|_| None` -- a placed body genuinely blocks the flood now,
    /// so `front`/`path` route around occupied hexes rather than through them.
    ///
    /// # When `front` is rebuilt -- and why NOT while a body is walking
    ///
    /// The move-range highlight is layer `1` of the original's own grid-overlay renderer
    /// (`sub_5478C0(1, …)`), and exactly two functions ever publish that layer:
    ///
    /// * `sub_527060(entity)` -- floods from `entity` (`sub_55C270(…, 0, 3)`) and republishes layer
    ///   `1` (the `push 1` at `0x5270ee`, read off the bytes -- Hex-Rays misattributes that push to
    ///   `sub_546870`, which takes no arguments at all; `crate::logic::path::PassField::border`'s
    ///   own doc has the artefact written out). Its callers are `sub_572720`/`sub_572760`
    ///   (selection) and `sub_5731D0`/`sub_573240`/`sub_5732F0`
    ///   (`Switch2Run`/`Switch2Sit`/`Switch2Stand`, which reprice the hex).
    /// * `sub_5C1E80` -- called from ONE place, `sub_5C27D0`, and only on the branch that has just
    ///   unlinked a FINISHED activity and found the activity list empty
    ///   (`if (**this == *this) sub_5C1E80();`).
    ///
    /// So the original rebuilds the highlight on selection, on a gait/stance change, and when the
    /// activity queue DRAINS -- i.e. once the walk is over, from the hex the body actually ended on.
    /// It does not rebuild it per hex entered: what shrinks visibly during a walk is layer `0`, the
    /// PATH line, which `PathShowDrv` (`sub_5C0300`) pops one point off per step. This port matches
    /// that: the cache is keyed on the anchor hex, and the three events above drop it explicitly
    /// (`Self::try_select` via the anchor changing, `Self::set_gait`,
    /// `Self::advance_active_movement` on arrival), plus one the original has no counterpart for --
    /// [`Self::refresh_combat_mode`] flipping, since this port's own out-of-combat range is
    /// unbounded. `tests/logic_movement.rs`'s
    /// `the_move_range_zone_is_not_rebuilt_while_the_body_is_still_walking` pins the "not per hex
    /// entered" half of this against a real map, and fails if the cache is treated as always stale.
    ///
    /// **Evidence level.** "Exactly two functions publish layer `1`" is MEASURED, not inferred: the
    /// slot is `sub_5478C0`'s own first stack argument, and all six of its call sites in the image
    /// were disassembled and read (`push <slot>` immediately before the `call sub_546870` whose
    /// return becomes `ecx`):
    ///
    /// ```text
    /// sub_5C0190  slot 0 (path)     sub_527060  slot 1 (FRONT)
    /// sub_5C0300  slot 0 (path)     sub_5C1E80  slot 1 (FRONT)
    /// sub_526E50  slot 2 (joint)    sub_526FB0  slot 3 (land)
    /// ```
    ///
    /// -- which also confirms `PathShowDrv` (`sub_5C0300`) touches layer `0` and never `1`, and
    /// independently corroborates `grid_pass`'s own `SLOT_PATH`/`SLOT_FRONT`/`SLOT_JOINT`/
    /// `SLOT_LAND` numbering. Everything else named here -- WHO calls `sub_527060`, `sub_5C27D0`'s
    /// drained-queue branch, what `PathShowDrv` pops per step -- is still **Hex-Rays only**.
    #[must_use]
    pub fn grid_overlay_layers(&mut self) -> GridOverlayLayers {
        let Some(grid) = self.grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        let Some(anchor_hex) = self.overlay_anchor_hex() else {
            return GridOverlayLayers {
                joint: Self::joint_hexes(grid),
                ..GridOverlayLayers::default()
            };
        };

        // The cache is stale when the anchor MOVED, and otherwise only when something explicitly
        // drops it -- see this method's own doc for the exact set of events the ORIGINAL rebuilds
        // the highlight on, and which `self.anchored_overlay = None` reproduces each. It is
        // deliberately NOT keyed on the live budget: an M5.7 revision was, which re-ran the whole
        // `PassField::compute` flood on every hex a body walked over AND drew each of those floods
        // from the body's STALE hex, since `placement.hex` is only written on arrival. Measured on
        // `radar`, one 643-tick walk with this method called per tick: 87.2 ms keyed on the budget
        // against 15.1 ms keyed on the anchor alone.
        let stale = match self.anchored_overlay.as_ref() {
            None => true,
            Some(cached) => cached.anchor != anchor_hex,
        };
        if stale {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, anchor_hex, occupant_lookup(&occupancy));
            // M5.5a: which body occupies the anchor hex, resolved ONCE here (reusing `occupancy`,
            // already built above for `occupant_lookup`) and cached on `AnchoredOverlay` -- both the
            // real `MP / mp_per_hex` budget below AND `Self::overlay_anchor_movement`'s fast path
            // (`AnchoredOverlay::anchor_index`'s own doc) read this SAME resolution, so a cache-miss
            // pays for exactly one `occupancy_by_hex` allocation, not two or three.
            let anchor_index = occupancy
                .get(anchor_hex)
                .copied()
                .flatten()
                .and_then(|index| usize::try_from(index).ok())
                .filter(|&index| index < self.population_placements.len());
            self.anchored_overlay = Some(AnchoredOverlay {
                anchor: anchor_hex,
                field,
                front: Vec::new(),
                joint: Vec::new(),
                anchor_index,
            });
            // Read AFTER the (index-carrying) cache entry is in place, so the fast path answers it.
            let budget_hexes = self.overlay_anchor_budget_hexes();
            let front = self
                .anchored_overlay
                .as_ref()
                .map(|anchored| {
                    anchored
                        .field
                        .border(sealed, budget_hexes, occupant_lookup(&occupancy))
                })
                .unwrap_or_default()
                .into_iter()
                .map(|index| grid.hexes[index].center)
                .collect();
            let joint = Self::joint_hexes(grid);
            if let Some(anchored) = self.anchored_overlay.as_mut() {
                anchored.front = front;
                anchored.joint = joint;
            }
        }
        // `unwrap`-free by construction: the branch above just set it whenever it was missing or
        // stale, so this is always `Some` here.
        let Some(anchored) = self.anchored_overlay.as_ref() else {
            debug_assert!(false, "anchored_overlay must be Some right after being set");
            return GridOverlayLayers::default();
        };

        let cursor_target = self
            .cursor_target_hex()
            .filter(|&hex| anchored.field.distance(hex).is_some());
        let target = cursor_target.or_else(|| {
            // Only walked when the cursor did not already answer the question -- see this
            // method's own doc on why an earlier revision paid for this unconditionally.
            (0..grid.hexes.len())
                .filter_map(|index| {
                    anchored
                        .field
                        .distance(index)
                        .map(|distance| (distance, index))
                })
                .max_by_key(|&(distance, index)| (distance, Reverse(index)))
                .map(|(_, index)| index)
        });
        let path: Vec<[f32; 3]> = target
            .and_then(|target| anchored.field.path_to(sealed, target))
            .unwrap_or_default()
            .into_iter()
            .map(|index| grid.hexes[index].center)
            .collect();

        GridOverlayLayers {
            path,
            front: anchored.front.clone(),
            joint: anchored.joint.clone(),
            land: Vec::new(),
        }
    }

    /// M5.5a: the movement-point PRICE (or shortfall) of the route [`Self::grid_overlay_layers`]'s
    /// `path` layer currently previews -- `logic::movepoints::route_cost`, priced against
    /// [`Self::overlay_anchor_movement`]'s own `mp_per_hex`/`turn_start_mp`/`overloaded` snapshot
    /// and the CACHED [`PassField`]'s hop count to [`Self::cursor_target_hex`] (the same field
    /// [`Self::grid_overlay_layers`] itself descends for `path` -- this does not recompute it).
    ///
    /// M5.7: `current_mp` is the anchor's LIVE balance
    /// ([`PopulationPlacement::current_mp`]), not its turn-start snapshot -- the red SHORTFALL the
    /// player sees (`sub_572470`'s own negative number) has to grow as the body spends its points,
    /// or a route the body can no longer afford still prices as affordable.
    ///
    /// `None` when there is no overlay anchor at all, the anchor body has no movement snapshot
    /// (`Self::overlay_anchor_movement`'s own doc), [`Self::grid_overlay_layers`] has not been
    /// called yet this anchor (no [`Self::anchored_overlay`] to read a hop count off), or the
    /// cursor is not currently over a hex this field can reach at all.
    ///
    /// MP accounting is [`Self::combat_mode`] -- out of combat `sub_572470` shows the full price and
    /// never computes a shortfall at all (that field's own doc).
    #[must_use]
    pub fn cursor_route_cost(&self) -> Option<i32> {
        let current_mp = self.overlay_anchor_current_mp().unwrap_or(0);
        let movement = self.overlay_anchor_movement()?;
        let anchored = self.anchored_overlay.as_ref()?;
        let target = self
            .cursor_target_hex()
            .filter(|&hex| anchored.field.distance(hex).is_some())?;
        let hexes = anchored.field.distance(target)?;
        Some(movepoints::route_cost(
            hexes,
            movement.mp_per_hex,
            current_mp,
            self.combat_mode,
            movement.overloaded,
        ))
    }

    /// M5.4 CRITICAL FIX: refreshes [`Self::cursor_pick`] via [`Self::update_cursor_pick`], but
    /// ONLY when [`Self::cursor_pick_dirty`] says an input actually changed since the last refresh
    /// -- that field's own doc lists every site that sets it, and why an earlier revision
    /// (refreshing only from `UiEvent::CursorPosition`) left the pick silently stale the moment the
    /// camera moved under a stationary cursor. Called once per [`Self::render`] (before
    /// [`GridOverlayKey`] is built, so the SAME frame's overlay reflects the fresh pick) and once
    /// more at the top of [`Self::handle_tactical_click`] (a click can arrive in the same input
    /// batch as the event that dirtied this, before `render` gets a chance to run first this
    /// frame; idempotent here, so paying for it twice in the common case costs one branch, not a
    /// second trace).
    fn refresh_cursor_pick_if_dirty(&mut self) {
        if !self.cursor_pick_dirty {
            return;
        }
        if self.tactical_cursor && !self.captured {
            self.update_cursor_pick();
        }
        self.cursor_pick_dirty = false;
    }

    /// M5.4 CRITICAL FIX: recomputes [`Self::cursor_pick`] from [`Self::cursor_screen`], this
    /// scene's own [`Self::camera`] and [`Self::frame_size`] -- a DERIVATION of those three plus
    /// [`Self::population_placements`], not an "event handler" (an earlier revision was called
    /// only from `UiEvent::CursorPosition`, which is exactly what left it stale under camera
    /// movement -- see [`Self::cursor_pick_dirty`]'s own doc). Call through
    /// [`Self::refresh_cursor_pick_if_dirty`], not this directly, outside of tests. A no-op (clears
    /// the pick to `None`) whenever there is nothing to trace against yet: no [`Self::grid`], no
    /// cursor position seen yet, or a `(0, 0)` frame size (`Self::frame_size`'s own doc on why that
    /// happens before the first `render`).
    ///
    /// `max_distance` is [`Self::camera`]`.`[`Camera::far_plane`] -- M5.4 CRITICAL FIX: an earlier
    /// revision reused [`pick::MISS_DISTANCE`] (`50.0`, a disassembled fact about the ORIGINAL's
    /// tactical camera, which sits `~10..15` units off the ground) as the trace's own search
    /// cutoff too. This port's own DEFAULT camera (`Camera::from_bounds`) frames a level from
    /// `2.2 * bounds_radius` away -- on `h_house` alone (a `77`-row grid, `76 * HEX_STEP_Y ~= 66`
    /// world units, so a bounds radius comfortably past `35`) that already puts the camera beyond
    /// `50` units from the nearest hex, so EVERY pick returned [`Pick::Miss`] at the scene's own
    /// starting pose -- picking only ever worked after flying `WASD` close enough to halve the
    /// distance by hand. [`Camera::far_plane`] is this port's own render-distance bound already,
    /// so reusing it here costs nothing new and guarantees the trace reaches at least as far as
    /// anything the level actually draws. See [`pick::MISS_DISTANCE`]'s own doc for why the miss
    /// FALLBACK POINT stays `50.0` regardless -- that literal's role never changed, only the
    /// search cutoff's source did.
    fn update_cursor_pick(&mut self) {
        let (Some(grid), Some((screen_x, screen_y))) = (self.grid.as_ref(), self.cursor_screen)
        else {
            self.cursor_pick = None;
            return;
        };
        let (width, height) = self.frame_size;
        if width == 0 || height == 0 {
            self.cursor_pick = None;
            return;
        }
        let origin = self.camera.position();
        let direction = self
            .camera
            .cursor_ray(screen_x, screen_y, width as f32, height as f32);
        let max_distance = self.camera.far_plane();
        // Traders are excluded: nothing renders one at all (`load_population`'s own doc, "no
        // skin/species table backs a trader identity"), so a cursor ray finding an invisible pick
        // cylinder there would be pure confusion -- clicking empty space would silently "select"
        // something the player never saw. `Self::occupancy_by_hex` mirrors this SAME exclusion
        // (that method's own doc), so a route and a hover agree on what an invisible body means.
        self.pick_body_scratch.clear();
        self.pick_body_scratch.extend(
            self.population_placements
                .iter()
                .enumerate()
                .filter(|(_, placement)| placement.section != Section::Traders)
                .map(|(index, placement)| BodyCandidate {
                    id: index as u32,
                    base: placement.position,
                }),
        );
        self.cursor_pick = Some(pick::pick_ray_world(
            origin,
            direction,
            grid,
            Some(&self.world_trace),
            &self.pick_body_scratch,
            max_distance,
        ));
    }

    /// M5.4: [`Self::cursor_pick`] turned into the [`CursorTarget`]
    /// [`crate::logic::cursor_manager::choose_cursor_manager`]'s chain branches on. Team -> [`TargetSide`] resolution itself now
    /// lives in [`squad::side_of`], not here -- `crate::logic::cursor_manager`'s own module doc
    /// promises "a future session has to change ONE call site" to teach this port a real side
    /// table; that promise is now true by WHERE the code lives (beside
    /// [`crate::logic::squad::can_select`], the other half of the same team-string question), not
    /// just by a docstring saying so.
    #[must_use]
    fn cursor_target(&self) -> CursorTarget {
        match self.cursor_pick {
            Some(Pick::Body { id, .. }) => {
                let index = id as usize;
                let is_selected = self.selected == Some(index);
                let side = self
                    .population_placements
                    .get(index)
                    .map(|placement| squad::side_of(&placement.team))
                    .unwrap_or(TargetSide::Other);
                CursorTarget::Entity(EntityTarget {
                    is_selected,
                    side,
                    // `sub_5767A0(sub_576080(sel, e))` is a RELATION between the selected unit and
                    // this one; this port has no such table and approximates it by the target's
                    // own side, exactly as `EntityTarget::hostile`'s own doc says it does.
                    hostile: side == TargetSide::Enemy,
                    // `e->vtable[7]` -- who is riding the entity under the cursor. This port's
                    // pick carries no rider, so the branch is unreachable rather than guessed.
                    carrier: None,
                })
            }
            Some(Pick::Hex { .. }) => CursorTarget::Hex,
            Some(Pick::Miss { .. }) | None => CursorTarget::Nothing,
        }
    }

    /// P1-17: **the original's one gate on player input** -- `GameFormImp::tick`, `sub_569F30`,
    /// slot 2 of vtable `0x693868`, the very slot `sub_54F6E0` (`Inputs::previous_action_busy`)
    /// calls with the `done` out-parameter from `HumanPlayer::tick` (`sub_557090`).
    ///
    /// While an ordered activity is still playing, **the game does not read the player's input at
    /// all**. Proved by the disassembler (`0x56A0FC`..`0x56A11E`, not Hex-Rays):
    ///
    /// ```text
    /// cmp dword ptr [edi+0x10], 0   ; "an order is in flight"
    /// je  0x56A123                  ; == 0 -> the normal branch: state machine + UsualInputManager
    /// cmp dword ptr [edi+0x18], 1   ; form state == 1 (playing)
    /// jne 0x56A115                  ; else -> sub_56EBC0(this, 1)
    /// mov ecx, [edi+0x24]           ; +0x24 = ActivityInputManager
    /// call [[ecx]+4]                ; slot 1 = sub_569E80 -- picks a CURSOR SHAPE and nothing else
    /// jmp end                       ; input is never read
    /// ```
    ///
    /// `[edi+0x20]` (`UsualInputManager`, slot 1 = `sub_56A420`: every hotkey, plus `sub_570DA0`,
    /// the cursor/click loop that ends in `GameForm::runManager`) is reached ONLY down the `je`.
    /// The field is raised by `runManager` itself (`sub_56AE20`, disassembled at `0x56AEAF`:
    /// `mov [esi+0x14], mgr` then `mov dword ptr [esi+0x10], 2`, then `mgr->test`, then
    /// `GameForm[+0x2C] = mgr->execute()` -- the `Activity*`), and it is lowered in exactly one
    /// place, `sub_56EBC0`, and only once the activity's own tick reports it has finished:
    /// `if (a == 0 || a->slot1(cursor) == 0) { delete a; GF[+0x2C] = 0; switch (GF[+0x10]) {..};
    /// GF[+0x10] = 0; }`.
    ///
    /// So of the three shapes a second order could take -- **ignored**, **interrupting**,
    /// **queued** -- the original does the first. There is no order queue in the image and no
    /// interrupt path: the click simply never reaches a manager. Recon note `0x569F30`.
    ///
    /// Without this gate a second `Move` click mid-walk rebuilt the route from
    /// [`PopulationPlacement::hex`] -- the hex the INTERRUPTED walk started from, since the
    /// placement only commits on arrival -- so the body snapped back to its starting hex and the
    /// route was paid for a second time. That is the live symptom this reproduces away.
    ///
    /// The same three activities [`Self::sense`] already reports to the AI as
    /// `Sensed::previous_action_busy`: in the original all three are one object in the node's
    /// slot, and `sub_569F30` does not care which class is in it either.
    ///
    /// # B0.1: the SECOND gate on the same function -- whose turn it is
    ///
    /// The block quoted above is not the first thing `sub_569F30` does. **The whole body sits
    /// inside `if (a2 != nullptr)`**, disassembled at `0x569F5D`:
    ///
    /// ```text
    /// mov ebx, dword ptr [ebp + 8]   ; the `done` out-parameter
    /// test ebx, ebx
    /// je  0x56A3EA                   ; nullptr -> straight to the epilogue, nothing runs
    /// mov dword ptr [ebx], 0         ; *done = false
    /// ```
    ///
    /// And whether that parameter is null is exactly how the original encodes "whose turn is it".
    /// The turn ring `sub_557150` ticks slot 2 of all seven seats every frame, but hands the
    /// out-parameter only to the current one (`0x5571B0`..`0x5571DF`):
    ///
    /// ```text
    /// for (i = 0; i < 7; ++i)
    ///     if (players[i] && i != current) players[i]->slot2(0);   ; push 0
    /// players[current]->slot2(&done);                             ; lea edx,[ebp-0x14]; push edx
    /// ```
    ///
    /// `HumanPlayer::tick` (`sub_557090`) passes that parameter straight through to
    /// `sub_54F6E0`, which hands it to `Inputs[0]->slot2` -- the `GameForm`, i.e. `sub_569F30`.
    /// So during a computer side's turn the player's form is never ticked at all, and no click,
    /// hotkey or cursor manager can run. There is no separate `if (side != player)` anywhere on
    /// the input path, and looking for one is what cost the previous session its lead.
    ///
    /// This port carries the same `Option<&mut bool>` in
    /// [`crate::logic::turn_ring::SidePlayer::tick`], so the condition is simply "is the player's
    /// side the current one". Before the first turn has begun the ring answers `None`, and that
    /// locks input too -- faithful, since the original's `current` sentinel `7` is handled by an
    /// early return in `sub_557150` that ticks nobody.
    ///
    /// ⚠️ Camera input is deliberately NOT gated here and must stay ungated: the original keys it
    /// off `byte_6F1001` (`sub_522510`), which `sub_550490` raises once when the level's form is
    /// installed and only a menu lowers -- it does not follow the turn.
    #[must_use]
    fn player_input_locked(&self) -> bool {
        self.activity_in_flight() || !self.player_side_has_the_turn()
    }

    /// P1-17's half of [`Self::player_input_locked`]: is one of this port's three activities still
    /// playing? `GameForm+0x10` for the player, the node's own slot (`sub_5B8750`) for the AI.
    ///
    /// ⚠️ Kept SEPARATE from [`Self::player_input_locked`] on purpose. The AI asks this question
    /// too, through `Sensed::previous_action_busy` -- and for the AI the turn-side half of that
    /// gate is not just wrong but fatal: during a computer turn it is `true` by construction, so
    /// folding it in makes every node believe its own previous action never finished and the side
    /// plays nothing at all. (Caught by `an_enemy_turn_shoots_the_player`, which is exactly the
    /// kind of live-scene test the arithmetic ones cannot be.)
    #[must_use]
    fn activity_in_flight(&self) -> bool {
        self.active_movement.is_some()
            || self.active_rotation.is_some()
            || self.active_shot.is_some()
    }

    /// M8.3 ≙ `sub_56E350`: post a line to the message pane.
    ///
    /// The original's pane is a widget; this port's is [`Self::messages`] drawn by the text
    /// overlay. Every line still goes to the log as well, because the log is what the headless
    /// tests and the live-run transcripts read, and because a caller that loses its font must not
    /// lose its diagnostics with it.
    ///
    /// ⚠️ What the original does with the second argument of `sub_56E350` (`0` for the ordinary
    /// lines, `1` for `open_fail`) is UNRESOLVED -- a colour, a chime or a priority. The port
    /// carries no distinction rather than inventing one.
    pub fn post_message(&mut self, line: impl Into<String>) {
        let line = line.into();
        eprintln!("kdr level {}: {line}", self.level_name);
        self.messages.push(line);
        let excess = self.messages.len().saturating_sub(MESSAGE_LINES);
        self.messages.drain(..excess);
    }

    /// Live data into already-parsed in-game screen widgets, once per frame — the same role
    /// [`crate::level::hud::Hud::sync`] plays for the HUD. In the original this is done by
    /// screen controllers (`sub_54F7A0` for the item description, `HeroInfoScreen::Controller`
    /// for the biography).
    fn sync_in_game_screens(&mut self) {
        use crate::logic::interface::Body;

        // Snapshot data that borrows `&self` so we can later take `&mut self.in_game_screens`.
        let selected_description = self.selected.and_then(|index| {
            let placement = self.population_placements.get(index)?;
            Some(placement.description.clone())
        });
        let selected_sys_name = self.selected.and_then(|index| {
            let placement = self.population_placements.get(index)?;
            Some(placement.sys_name.clone())
        });

        // Weapon card data.
        let weapon_card = self.selected.and_then(|index| {
            let placement = self.population_placements.get(index)?;
            let (weapon, ammo) =
                carried::weapon_in_hands_with_ammo(&placement.inventory, &self.item_tables)?;
            let name = weapon.common.name.clone();
            let description = weapon.common.description.clone();
            let weight = weapon.weight.to_string();
            let basic_cost = weapon.common.basic_cost.to_string();
            // ⭐ A FIREARM'S DAMAGE IS ON THE CARTRIDGE, not on the gun. Measured on the shipped
            // `weapons.txt`: `amc4`'s own `basic_damage`/`additional_damage` are both `0`, and the
            // numbers that hurt live in the `ammunition.txt` row it is loaded with. This is the
            // same trap that once made the port's whole combat do no damage at all
            // (`HANDOFF.md`'s "gate was green, the oracle agreed, and the weapon dealt nothing"),
            // so the card asks the cartridge FIRST and only falls back to the weapon — which is
            // what a melee weapon, carrying no cartridge, needs.
            //
            // ⚠️ The pair is NOT a min-max range either: `basic_damage` and `additional_damage`
            // each carry their OWN type (`basic_damage_type`/`additional_damage_type`), so they
            // are two components of one hit. `12-18` would state a spread this data does not have.
            let (basic, additional) = ammo
                .filter(|ammo| ammo.basic_damage != 0 || ammo.additional_damage != 0)
                .map_or((weapon.basic_damage, weapon.additional_damage), |ammo| {
                    (ammo.basic_damage, ammo.additional_damage)
                });
            let damage = if additional == 0 {
                basic.to_string()
            } else {
                format!("{basic}+{additional}")
            };
            let ammo_name = ammo.map_or_else(|| "-".to_owned(), |a| a.common.name.clone());
            Some((name, description, weight, basic_cost, damage, ammo_name))
        });

        // --- HeroInfoScreen ---
        if let Some(screen) = self.in_game_screens.get_mut("HeroInfoScreen") {
            // Biography textbox.
            let bio = selected_description.clone().unwrap_or_default();
            set_widget_text(screen, "content", bio);

            // Portrait — only if the widget is a `Static` (the shipped table declares it as
            // `widget`, so this branch is unlikely to fire; documented as such).
            if let Some(sys_name) = &selected_sys_name {
                if let Some(widget) = screen.widget_mut("portrait") {
                    if let Body::Static(art) = &mut widget.body {
                        art.images = vec![crate::level::hud::portrait_path(
                            sys_name,
                            crate::level::hud::PortraitState::Normal,
                        )];
                        art.state = 0;
                    }
                }
            }
        }

        // --- DescriptionScreen ---
        if let Some(screen) = self.in_game_screens.get_mut("DescriptionScreen") {
            match weapon_card {
                Some((name, description, weight, basic_cost, damage, ammo_name)) => {
                    set_widget_text(screen, "name", name);
                    set_widget_text(screen, "text", description);

                    // TODO(str_res): label strings are hard-coded Russian — the original's
                    // labels come from `str_res`/`locale2` whose keys are not yet decoded.
                    let pairs = vec![
                        ("Вес".to_owned(), weight),
                        ("Цена".to_owned(), basic_cost),
                        ("Урон".to_owned(), damage),
                        ("Патрон".to_owned(), ammo_name),
                    ];
                    let (left, right) = item_card_columns(&pairs);
                    set_widget_text(screen, "left", left);
                    set_widget_text(screen, "right", right);
                }
                None => {
                    set_widget_text(screen, "name", String::new());
                    set_widget_text(screen, "text", String::new());
                    set_widget_text(screen, "left", String::new());
                    set_widget_text(screen, "right", String::new());
                }
            }
        }

        // --- InventoryScreen ---
        // M8/B3-2: виджет `money` -- деньги ОТРЯДА, один глобальный счётчик на всех
        // (`dword_70FBAC`, геттер `sub_52BCE0`), а не кошелёк бойца: оттого он и назван `money`,
        // а не `<имя>_money`. Стартовое значение `dword_703F60` = 100. Стартовый текст `0` в
        // таблице -- плейсхолдер до первого апдейта, а не локализация.
        let money = self.purse.amount();
        if let Some(screen) = self.in_game_screens.get_mut("InventoryScreen") {
            set_widget_text(screen, "money", money.to_string());
        }
    }

    /// M8/B3-1: memoizes [`Self::inventory_slot_table`] — read once, kept for the rest of the
    /// level, exactly the role `dword_7111F0` plays in the original
    /// (`InventoryFormImp3::ctor`/`ShopFormImp::ctor` both read the SAME global rather than
    /// re-parsing the file every time a screen opens).
    fn ensure_inventory_slot_table(&mut self) {
        if self.inventory_slot_table.is_some() {
            return;
        }
        match crate::logic::slots::SlotTable::load(&self.assets, "InventorySlots") {
            Ok(table) => self.inventory_slot_table = Some(table),
            Err(error) => self.post_message(format!("InventorySlots.txt не загрузился: {error}")),
        }
    }

    /// M8/B3-1: `InventoryScreen`'s own slot grid for the SELECTED body —
    /// [`crate::logic::slot_view::SlotLayout::build`] over [`Self::inventory_slot_table`],
    /// [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`], the body's own
    /// [`crate::logic::death::Inventory`] and [`Self::ground_under`]'s answer for `S_GROUND`.
    ///
    /// `None` with nobody selected, or before [`Self::ensure_inventory_slot_table`] has ever run
    /// (call it first — this method does not, on purpose: it borrows `&self`, so a caller that
    /// also wants [`Self::held_item`] or another `&self` field alongside its result does not
    /// have to fight the borrow checker for a table load that only ever needs to happen once).
    #[must_use]
    fn inventory_layout(&self) -> Option<crate::logic::slot_view::SlotLayout> {
        let table = self.inventory_slot_table.as_ref()?;
        let placement = self.population_placements.get(self.selected?)?;
        let ground = self.ground_under(placement);
        Some(crate::logic::slot_view::SlotLayout::build(
            table,
            &crate::logic::slots::INVENTORY_SLOT_BINDINGS,
            &placement.inventory,
            &ground,
            &self.item_tables,
        ))
    }

    /// M8/B3-1: `S_GROUND`'s own source — what [`Self::pick_up_from_ground`] would find under
    /// `placement`, by the exact same rule (same hex,
    /// [`crate::logic::hex::world_to_hex_coords`] on both positions).
    ///
    /// ⚠️ Not the WHOLE of what a real `S_GROUND` would ever show: the market's own `S_TRADE`
    /// counter is a later task ([`crate::logic::slots::TRADE_SLOT_BINDINGS`]'s `None`-group row
    /// needs its own source, not this one), and this reads `self.world_drops` fresh on every call
    /// rather than caching it, which is deliberately cheap enough not to need caching (a level's
    /// dropped-item registry stays in the tens of entries, not thousands).
    #[must_use]
    fn ground_under(&self, placement: &PopulationPlacement) -> Vec<carried::Carried> {
        self.ground_entries_under(placement)
            .into_iter()
            .map(|(_, item)| item)
            .collect()
    }

    /// M8/B3-2: [`Self::ground_under`]'s own filter, but keeping the
    /// [`crate::logic::death::WorldDrops`] entry index alongside each item -- the index
    /// `SlotLayout::build` cannot see (it only ever gets [`Self::ground_under`]'s plain `Vec`), and
    /// the one thing [`Self::click_inventory_slot`] needs to actually LIFT a ground item out of the
    /// registry rather than merely display it. The k-th entry here is, by construction, the same
    /// item [`Self::ground_under`]'s k-th slot shows -- both walk `self.world_drops.iter()` in the
    /// same order over the same filter, and nothing mutates the registry between the two calls a
    /// single click makes (`Self::inventory_layout` then this).
    #[must_use]
    fn ground_entries_under(
        &self,
        placement: &PopulationPlacement,
    ) -> Vec<(usize, carried::Carried)> {
        let standing =
            crate::logic::hex::world_to_hex_coords(placement.position[0], placement.position[1]);
        self.world_drops
            .iter()
            .filter(|(_, ground)| {
                crate::logic::hex::world_to_hex_coords(ground.position[0], ground.position[1])
                    == standing
            })
            .map(|(entry, ground)| (entry, ground.item.clone()))
            .collect()
    }

    /// ⭐ M8.4: the whole interface overlay for one frame — the HUD, then the message pane on top.
    ///
    /// Everything is in ABSOLUTE device pixels, because that is the only coordinate system the
    /// original has (`crate::logic::screens`' module doc: zero occurrences of `/ 800.0`,
    /// `/ 600.0`, `/ 640.0` or `/ 480.0` across all 10041 decompiled functions). The HUD is
    /// authored for 640x480 and reaches the real window through the `link` anchor and nothing
    /// else, which is what [`crate::logic::screens::apply_anchors`] applies just below — from
    /// `&mut self`, because the applier is INCREMENTAL and stores the size it last saw.
    ///
    /// Anchoring here rather than in a resize handler is deliberate: the applier's own first
    /// instruction is "if the delta is zero, return", so calling it every frame is free and can
    /// never be missed by a resize path that forgot to fire.
    #[must_use]
    fn interface_overlay(&mut self, width: u32, height: u32) -> crate::level::ui::UiFrame {
        use crate::level::ui;
        if width == 0 || height == 0 {
            return ui::UiFrame::default();
        }
        let (width_px, height_px) = (width as i32, height as i32);
        let clip = [0, 0, width_px, height_px];
        // ⭐ The live data, every frame: `sub_571B50` + `sub_571D00` + `sub_466B30` + `sub_4668F0`
        // + `sub_4669B0`, gathered by `Self::hud_state` and applied by `Hud::sync`. Before this the
        // HUD was pictures only -- every button on its authored state 0, every number blank.
        let state = self.hud_state();
        self.load_hud_icons(&state);
        if let Some(hud) = self.hud.as_mut() {
            hud.layout(width_px, height_px);
            hud.sync(&state);
        }
        self.sync_in_game_screens();
        for screen in self.in_game_screens.values_mut() {
            crate::logic::screens::apply_anchors(screen, width_px, height_px);
        }
        self.forms.layout(width_px, height_px);
        // M8/B3-1: built BEFORE `builder` below takes its borrow of `self.ui_resources` -- see
        // `Self::inventory_layout`'s own doc for why the load and the build are split like this.
        // Loaded lazily, only once the screen is actually the one up, which is when the original's
        // own `InventoryFormImp3::ctor` would first touch `dword_7111F0` too.
        if self.screens.current_name() == Some("InventoryScreen") {
            self.ensure_inventory_slot_table();
        }
        let inventory_layout = self.inventory_layout();
        // M8/B3-1: иконки предметов не упомянуты НИ ОДНИМ виджетом `InventoryScreen.txt`, поэтому
        // предзагрузка по `ui::screen_assets` их не видит, и `UiBuilder::picture` молча рисовал бы
        // пустоту. Догружаем ровно так же лениво, как `Self::load_hud_icons` догружает иконку
        // ствола в руке -- один раз на путь, промах закрывается прозрачной заглушкой 1×1.
        if let Some(layout) = &inventory_layout {
            let pictures: Vec<String> = layout
                .groups
                .iter()
                .flat_map(|group| {
                    group
                        .items
                        .iter()
                        .map(|item| item.icon.clone())
                        // Подсветка группы приходит из той же таблицы слотов и той же
                        // предзагрузкой не видна.
                        .chain(std::iter::once(group.def.selected_image.clone()))
                })
                .collect();
            for picture in pictures {
                self.ensure_picture(&picture);
            }
        }
        // M8/B3-2: the item riding the cursor is drawn on top of the grid ([`draw_inventory_slots`]
        // own doc) and needs the very same lazy-load treatment -- no widget of `InventoryScreen.txt`
        // names it either.
        if let Some(held) = &self.held_item {
            let icon = held.icon.clone();
            self.ensure_picture(&icon);
        }
        let cursor_point = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let mut builder = ui::UiBuilder::new(&self.ui_resources);
        // ⭐ M8 block 9: the curtain takes the whole frame — no HUD, no in-game screen. This is
        // `Screens::show(8)` having made `HiddenMovementScreen` the active child of `GameScreen`:
        // the original draws exactly one of them.
        if self.forms.curtain_up(self.screens) {
            self.forms.draw(self.screens, &mut builder, clip);
            return builder.finish();
        }
        // ≙ `sub_4816D0`: the HUD is what shows while no in-game screen is up, and an open screen
        // takes the frame over completely -- `sub_466FC0` clears the input byte of every sibling
        // of the new screen, the HUD included. The WORLD under it keeps drawing: the only thing
        // that stops the 3-D frame is `byte_70BC94`, and only the hidden-movement curtain clears
        // it (`crate::logic::screens::Gates`).
        match self
            .screens
            .current_name()
            .and_then(|name| self.in_game_screens.get(name).map(|screen| (name, screen)))
        {
            Some((name, screen)) => {
                builder.screen(screen, clip);
                // `JournalScreen` shows one of its three sheets inside itself.
                if name == "JournalScreen" {
                    if let Some(sheet) = JOURNAL_TABS
                        .get(self.screen_page)
                        .and_then(|(_, sheet)| self.in_game_screens.get(*sheet))
                    {
                        builder.screen(sheet, clip);
                    }
                }
                // M8/B3-1: the slot grid has no widgets of its own in `InventoryScreen.txt` (its
                // background picture is authored WITH the grid drawn on it already) -- this is the
                // layer that puts live items on top of that backdrop.
                if name == "InventoryScreen" {
                    if let Some(layout) = &inventory_layout {
                        draw_inventory_slots(
                            &mut builder,
                            layout,
                            self.held_item.as_ref(),
                            cursor_point,
                            clip,
                        );
                    }
                }
            }
            None => {
                if let Some(hud) = self.hud.as_ref() {
                    hud.draw(&mut builder, clip);
                }
            }
        }
        builder.finish()
    }

    /// B0.1: `a2 != nullptr` at `0x569F5D` -- is the player's seat the one the turn ring
    /// (`sub_557150`) is currently handing its `done` out-parameter to?
    ///
    /// Split out of [`Self::player_input_locked`] so a test can name the two halves apart, and so
    /// the "may I act at all" question has one answer for the whole scene.
    #[must_use]
    pub fn player_side_has_the_turn(&self) -> bool {
        self.turn_ring.current_side_code() == Some(turn_ring::PLAYER_SIDE_CODE)
    }

    /// M5.4: the tactical cursor's own click (`Self::on_event`'s `MouseButton` handler) --
    /// resolves [`crate::logic::cursor_manager::choose_cursor_manager`] over [`Self::cursor_target`] and [`Self::selected`], the
    /// same chain the original's `sub_56ED30` uses to pick a manager, then dispatches on it.
    /// [`CursorManager::Select`]/[`CursorManager::Use`] select the hovered body through
    /// [`Self::try_select`]; [`CursorManager::Move`] starts a walk (M5.5b,
    /// [`Self::start_move_to_cursor`]); [`CursorManager::Attack`] is still an explicit `TODO`,
    /// since combat is a later milestone this port has not reached yet.
    ///
    /// M5.4 CRITICAL FIX: refreshes [`Self::cursor_pick`] first
    /// ([`Self::refresh_cursor_pick_if_dirty`]'s own doc) -- a click must act on where the cursor
    /// IS right now, not wherever it was as of the last `render`.
    ///
    /// P1-17: the WHOLE method is the original's `sub_570DA0`, and `sub_570DA0` is reached only
    /// from `UsualInputManager::slot1` -- so an activity in flight skips it entirely, selection
    /// click and all ([`Self::player_input_locked`]).
    /// M8 block 5: the three questions `sub_573360` asks about the SELECTED unit before it looks
    /// at the cursor -- `sub_538050`/`sub_515EE0` for the seat and `sub_516A10(info, 32)` for the
    /// item in hand.
    ///
    /// `None` IS `GameForm+0x30 == nullptr` (`0x56ED60`): with nobody selected the original cannot
    /// ask any of the three, and answers [`CursorManager::Select`] outright.
    #[must_use]
    fn cursor_selection(&self) -> Option<cursor_manager::Selection> {
        let index = self.selected?;
        let placement = self.population_placements.get(index)?;
        Some(cursor_manager::Selection {
            // Every placement this port puts on a map is a person; the vehicle visitor
            // (`sub_573620`) is reachable only once a vehicle can be the SELECTED unit, which
            // needs the boarding branch this port has not ported.
            is_human: true,
            // `sub_515EE0` -- no body in this port is ever seated in a vehicle yet, so this is a
            // literal rather than a recovered fact, and it is flagged as such here.
            in_vehicle: false,
            // `sub_516A10(info, 32)` -- class 32 is the medikit, and this port already answers
            // exactly that question for the `K` key.
            holds_treatment_item: carried::medikit_slot(&placement.inventory).is_some(),
        })
    }

    /// M8 block 5: the sticky half of the adviser predicates -- `GameForm+0x28`, the bit field the
    /// HUD's own mode buttons toggle.
    ///
    /// Only bit 2 (`STICKY_HACK`) can be up in this port today: the `H` key is wired
    /// ([`Self::toggle_hack_mode`]) and the other two buttons live on a HUD that does not exist
    /// yet. `selected_can_act` is the original's `GameForm+0x30 != nullptr && sel->vtable[5]()`.
    #[must_use]
    fn sticky_modes(&self) -> cursor_manager::StickyModes {
        cursor_manager::StickyModes {
            bits: if self.hack_mode {
                cursor_manager::STICKY_HACK
            } else {
                0
            },
            selected_can_act: self.selected.is_some(),
        }
    }

    /// ⭐ M8 block 4: one frame of live game state in the shape
    /// [`crate::level::hud::Hud::sync`] reads — the inputs of `sub_571B50`, `sub_571D00`,
    /// `sub_466B30`, `sub_4668F0` and `sub_4669B0` gathered in one place.
    ///
    /// This is the wiring the milestone is about: before it, `GameScreen.txt` was drawn as
    /// pictures on their authored state and nothing in the running game touched a single widget.
    ///
    /// ⚠️ **The status mask is always zero.** `sub_516DF0(person, {2,4,6})` reads three effect
    /// timers whose damage types are `shock`, `electric` and `flame`, and this port routes exactly
    /// those two of the three into [`crate::logic::damage::DamageOutcome::UnmodelledPool`] — it
    /// keeps no such pool at all. So `electric`/`shock`/`flame` stay dark, which is honest: the
    /// lamps are wired to the right question and this port has no answer yet.
    #[must_use]
    fn hud_state(&self) -> crate::level::hud::HudState {
        use crate::level::hud::{HudState, MonitorRow, SelectedBody, MONITORS};

        let monitors: Vec<MonitorRow> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            .take(MONITORS)
            .map(|(index, placement)| MonitorRow {
                body: index,
                // `sub_4666F0` writes `itoa` of the live pool; `maxhealth` is its `max`.
                health: placement.health.map_or(0, |health| health.current),
                max_health: placement.health.map_or(0, |health| health.max),
                // `sub_466820`, the same for the MP balance the whole port already spends from.
                movepoints: placement.current_mp.unwrap_or(0),
                max_movepoints: placement
                    .movement
                    .as_ref()
                    .map_or(0, |movement| movement.turn_start_mp),
                selected: self.selected == Some(index),
                // ⚠️ A player-team VEHICLE gets no portrait: `Pictures/Interface/Portraits` ships
                // exactly 13 small faces and every one of them is a `people.txt` row with
                // `type == hero`, so a `tech.txt` `sys_name` would name a file that does not
                // exist. The original does not put a vehicle on a `PersonMonitor` at all -- it has
                // a `VehicleMonitor` panel of its own (`GameScreen+140`), which this port has not
                // built. An empty name hides the `icon` rather than asking for a missing picture,
                // and it keeps this in step with `load_portraits`, which skips vehicles too.
                sys_name: if placement.is_vehicle {
                    String::new()
                } else {
                    placement.sys_name.clone()
                },
                portrait: if placement.health.is_some_and(|health| health.current > 0) {
                    crate::level::hud::PortraitState::Normal
                } else {
                    crate::level::hud::PortraitState::Dead
                },
            })
            .collect();

        let selected = self.selected.and_then(|index| {
            let placement = self.population_placements.get(index)?;
            let armed = carried::weapon_in_hands_with_ammo(&placement.inventory, &self.item_tables);
            let shot_costs = [
                accuracy::FireMode::Aimed,
                accuracy::FireMode::Snapshot,
                accuracy::FireMode::Autoshot,
            ]
            .map(|mode| armed.and_then(|(weapon, _)| shot::mp_cost(weapon, mode)));
            // `sub_515D60(person, zone)` is `*(person + 23 + zone)` and the zone codes run
            // `1 head, 2 body, 3 hands, 4 legs` -- exactly slots 1..4 of the same five-dword block
            // `StatPenalties` already models (`pool+23..+27`).
            let slots = placement.stat_penalties.slots();
            Some(SelectedBody {
                wounds: [slots[1], slots[2], slots[3], slots[4]],
                effects: 0,
                running: placement.gait == movepoints::Gait::Run,
                crouching: placement.stance.is_crouching(),
                can_run: placement.can_run,
                can_crouch: movepoints::can_crouch(placement.wears_scuba),
                sticky_use: self.sticky_modes().bits & cursor_manager::STICKY_USE != 0,
                sticky_hack: self.sticky_modes().bits & cursor_manager::STICKY_HACK != 0,
                // `sub_516C40`, the backpack flag -- nothing in this port sets it.
                backpack_open: false,
                // M8/B3-1: was `item_model` -- see `crate::level::hud::ICON_PREFIX`'s corrected
                // doc, the whole-corpus measurement is the other way (181/182 resolve via
                // `item_shader`, only 45/182 via `item_model`).
                weapon_icon: armed
                    .map(|(weapon, _)| weapon.common.item_shader.clone())
                    .filter(|stem| !stem.is_empty()),
                ammo_text: armed
                    .and_then(|(_, ammo)| ammo)
                    .map_or(String::new(), |ammo| ammo.common.name.clone()),
                shot_costs,
                fire_mode: placement.fire_mode as usize,
                current_mp: placement.current_mp.unwrap_or(0),
                can_reload: carried::can_reload(&placement.inventory, &self.item_tables),
            })
        });

        HudState {
            selected,
            monitors,
            in_combat: self.combat_mode,
            roofs_hidden: self.floor_visibility == FloorVisibility::GroundOnly,
            visibility_shown: self.grid_overlay_visible,
            messages: self.messages.clone(),
        }
    }

    /// The weapon icon `sub_466B30` builds a path for is chosen at RUN TIME, so it cannot be in the
    /// load-time census: this pulls one in the first time a body holds that weapon.
    fn load_hud_icons(&mut self, state: &crate::level::hud::HudState) {
        let Some(stem) = state
            .selected
            .as_ref()
            .and_then(|body| body.weapon_icon.as_deref())
        else {
            return;
        };
        let logical = format!("{}{stem}.tga", crate::level::hud::ICON_PREFIX);
        self.ensure_picture(&logical);
    }

    /// Догрузить одну картинку в [`Self::ui_resources`], если её там ещё нет.
    ///
    /// Нужна всему, что рисуется НЕ по виджету: предзагрузка ходит по `ui::screen_assets`, то есть
    /// видит только пути, названные в самом `Scripts/interface/*.txt`. Иконки предметов и подсветки
    /// слотов названы в `InventorySlots.txt`, которого та предзагрузка не касается.
    fn ensure_picture(&mut self, logical: &str) {
        if logical.is_empty() || self.ui_resources.picture(logical).is_some() {
            return;
        }
        match self.assets.texture_rgba(logical) {
            Ok(image) => self.ui_resources.insert_picture(logical, image),
            Err(error) => {
                // Insert nothing and say so once: the widget then draws nothing, which is what an
                // unloaded `WidgetImage` does in the original too (`sub_460320` answers 0).
                eprintln!("kdr interface: no picture {logical}: {error}");
                // A one-pixel transparent stand-in stops the miss being retried every frame.
                if let Ok(blank) = crate::level::assets::DecodedTexture::new(1, 1, vec![0; 4]) {
                    self.ui_resources.insert_picture(logical, blank);
                }
            }
        }
    }

    /// ⭐ M8 block 4: a left click that landed on the interface, dispatched the original's way —
    /// `Widget::HitTest` (slot 8) names the widget, `GameScreen::onStaticEvent` (`sub_4657B0`)
    /// decides what it means, and `GameScreenController::onButton` (`sub_56DEE0`) is the table
    /// below.
    ///
    /// Returns whether the click was CONSUMED, which is the answer
    /// [`Self::handle_tactical_click`]'s `over_ui` argument has been waiting for since M5.
    fn handle_hud_click(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        use crate::level::hud::{HudAction, HudHit, WidgetEvent};

        // The anchors have to be current before a point can be tested against them; `render` does
        // this every frame, but a click can arrive before the first one ever ran.
        if let Some(hud) = self.hud.as_mut() {
            hud.layout(width.max(1), height.max(1));
        }
        let Some(hud) = self.hud.as_ref() else {
            return false;
        };
        let Some(hit) = hud.hit_test(x, y) else {
            return false;
        };
        let action = match hit {
            HudHit::MessageWindow => None,
            HudHit::Monitor(index) => self
                .hud_state()
                .monitors
                .get(index)
                .map(|row| HudAction::SelectSquadMember(row.body)),
            HudHit::Widget(name) => {
                // The original raises a PRESS and then a CLICK; the fourteen pairs act on the
                // press (`case 2`), the three repeatables on the release (`case 3`). Both are
                // delivered here because a winit left-button-down is the whole gesture as far as
                // this scene is concerned.
                let hud = self.hud.as_mut().expect("checked above");
                hud.act(&name, WidgetEvent::Press)
                    .or_else(|| hud.act(&name, WidgetEvent::Click))
            }
        };
        let Some(action) = action else {
            // Still consumed: the click landed on the frame, and a body must not walk to a hex
            // hidden behind it.
            return true;
        };
        self.run_hud_action(action);
        true
    }

    /// ≙ `GameScreenController` (`sub_56DEE0` / `sub_56DE20` / `sub_56E1A0` / `sub_56E140`): what
    /// each of the HUD's own actions runs in THIS port.
    ///
    /// Every arm either calls a method the port already had — which is the point: the buttons are
    /// wired to the mechanics, not to new copies of them — or says in one line what it is waiting
    /// for.
    fn run_hud_action(&mut self, action: crate::level::hud::HudAction) {
        use crate::level::hud::HudAction;
        use crate::logic::screens::GameScreenState;

        match action {
            HudAction::ToggleRun => {
                if !self.player_input_locked() {
                    self.toggle_selected_gait();
                }
            }
            HudAction::ToggleCrouch => {
                if !self.player_input_locked() {
                    self.toggle_selected_stance();
                }
            }
            // `sub_56B700` / `sub_56B7B0`: both are XORs of one bit of `GameForm+0x28`, and the
            // hack bit is the one this port already keeps ([`Self::hack_mode`]).
            HudAction::ToggleHack => self.toggle_hack_mode(),
            HudAction::ToggleUse => {
                // The port has no sticky USE bit -- `cursor_manager::adviser` reads the held Alt
                // key for it and nothing latches it. Using the object under the cursor outright is
                // the same end result for one click.
                self.use_object_at_cursor();
            }
            HudAction::ToggleEyes => self.toggle_person_camera(),
            // `sub_570080`, the same code the `Home` key runs.
            HudAction::ToggleRoof => self.toggle_roofs(),
            HudAction::ToggleVisibility => {
                self.grid_overlay_visible = !self.grid_overlay_visible;
                self.grid_overlay_dirty = true;
            }
            HudAction::EndTurn => {
                if !self.player_input_locked() {
                    self.turn_ring.end_turn_current();
                }
            }
            HudAction::SelectAimshot => self.set_selected_fire_mode(accuracy::FireMode::Aimed),
            HudAction::SelectSnapshot => self.set_selected_fire_mode(accuracy::FireMode::Snapshot),
            HudAction::SelectAutoshot => self.set_selected_fire_mode(accuracy::FireMode::Autoshot),
            HudAction::Reload => {
                if let (Some(index), false) = (self.selected, self.player_input_locked()) {
                    self.reload_body(index);
                }
            }
            HudAction::OpenJournal => self.open_screen(GameScreenState::Journal),
            HudAction::OpenBackpack | HudAction::DescribeWeapon => {
                // `sub_56B780` opens the ground/backpack panel of `InventoryScreen`, `sub_56E1A0`
                // the description of the item in hand. Both are the same frame in this port until
                // the slots engine lands.
                self.open_screen(if matches!(action, HudAction::OpenBackpack) {
                    GameScreenState::Inventory
                } else {
                    GameScreenState::Description
                });
            }
            HudAction::OpenMenu => self.open_screen(GameScreenState::Options),
            HudAction::PreviousItem | HudAction::NextItem => {
                // `sub_56EFF0(hero, 0/1)` cycles the item in hand through the body's own slots,
                // which needs the slots engine -- another agent's block of M8.
                self.post_message("смена предмета в руках ещё не подключена");
            }
            HudAction::ScrollMessagesUp | HudAction::ScrollMessagesDown => {
                // `sub_464BA0`/`sub_4647A0` scroll a `textbox` this port draws in one piece; there
                // is nothing off-screen to scroll to yet.
            }
            HudAction::SelectSquadMember(body) => {
                // `sub_56E140(idx, 1)` -- the monitor's own "select this soldier".
                self.try_select(body);
            }
        }
    }

    /// ⭐ M8 block 4: a left click offered to the interface — the open in-game screen first, then
    /// the HUD. `true` when it was consumed and must not reach the world.
    ///
    /// An open screen consumes EVERYTHING inside its own sheet, which after
    /// [`crate::logic::screens::apply_anchors`] is the whole window.
    ///
    /// ⚠️ This used to say "the original stops the world under an open screen outright
    /// (`sub_522510(0)`)". **That was wrong about `sub_522510`** — a scan of the whole image for
    /// `byte_6F1001` finds exactly two references, the write and one read in the camera-input tick
    /// `sub_402CF0`, so what it takes away is the camera and nothing else
    /// ([`crate::logic::screens::Gates`]). Swallowing the click is still right, and for the reason
    /// `sub_466FC0` gives: opening a screen clears the input byte of every sibling of the new
    /// screen, so the HUD and the world under it stop answering the mouse.
    fn screen_click(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        if let Some(name) = self.screens.current_name() {
            let hit = self
                .in_game_screens
                .get(name)
                .and_then(|screen| screen.hit_test(x, y))
                .map(|widget| widget.name.clone());
            match hit {
                Some(widget) => self.handle_screen_widget(name, &widget),
                // M8/B3-1: `InventoryScreen`'s slot grid has no widget of its own -- a click that
                // missed every REAL widget is the game's own signal that the click landed on the
                // grid instead, and this is where `SlotLayout::hit` gets asked about it.
                None if name == "InventoryScreen" => self.click_inventory_slot(x, y),
                None => {}
            }
            return true;
        }
        self.handle_hud_click(x, y, width, height)
    }

    /// The three things a FRAME can honestly do: close itself, and — on `JournalScreen` — change
    /// which of its three sheets is up.
    ///
    /// Everything else on these five screens is data another block of M8 owns, so this deliberately
    /// stops here instead of guessing.
    fn handle_screen_widget(&mut self, screen: &str, widget: &str) {
        use crate::logic::screens::GameScreenState;
        // `is_tip_back` = «Закрыть (Esc)», and every one of the five sheets carries the same widget
        // name for it (`back` on the inventory and the trade screen, `ok` on the hero info,
        // `power` on the journal).
        if matches!(widget, "back" | "ok" | "cancel" | "power") {
            self.open_screen(GameScreenState::None);
            return;
        }
        if screen == "JournalScreen" {
            if let Some(page) = JOURNAL_TABS.iter().position(|(tab, _)| *tab == widget) {
                self.screen_page = page;
                for (index, (tab, _)) in JOURNAL_TABS.iter().enumerate() {
                    if let Some(button) = self
                        .in_game_screens
                        .get_mut(screen)
                        .and_then(|sheet| sheet.widget_mut(tab))
                    {
                        crate::logic::screens::set_static_state(button, usize::from(index == page));
                    }
                }
            }
        }
    }

    /// M8/B3-2: клик ЛКМ по слоту инвентаря — «клик взял, клик положил»
    /// (`docs/audit/m8/recon-drag-begin.md`, доказано дизассемблером; отпускания кнопки в
    /// оригинале нет вовсе). Пусто на курсоре -> [`crate::logic::slot_drag::take`]; непусто ->
    /// [`crate::logic::slot_drag::drop_into`]. Земля (`S_GROUND`) — особый случай ОБЕИХ веток:
    /// у неё нет собственного [`crate::logic::death::Inventory`] за собой, только
    /// [`Self::world_drops`], пересобираемый в [`Self::ground_under`] заново каждый кадр —
    /// [`crate::logic::slot_drag`] структурно не может этим владеть, и правильно, что не пытается
    /// (см. `slot_drag`'s own module doc про [`crate::logic::slot_drag::DropOutcome::NoStorage`]).
    ///
    /// ⚠️ **`can_use_scuba` здесь недоступен** — тот же пробел, что уже задокументирован у
    /// [`Self::pick_up_from_ground`]: `people.txt::can_use_scuba` не снят ни на одном поле
    /// [`PopulationPlacement`]. Передаётся `false`, и здесь это РЕАЛЬНАЯ неточность (в отличие от
    /// подъёма с земли, который никогда не бьёт по этой ветке): дропая скафандр в `S_BODY`,
    /// [`crate::logic::slots::Refusal::Scuba`] может отказать бойцу, который на самом деле обучен
    /// его носить. Записано, а не спрятано за похожим значением.
    fn click_inventory_slot(&mut self, x: i32, y: i32) {
        use crate::logic::slot_drag::{self, DropOutcome, TakeOutcome};
        use crate::logic::slot_view::SlotHit;
        use crate::logic::slots::StrategyKind;

        let Some(index) = self.selected else {
            return;
        };
        let Some(layout) = self.inventory_layout() else {
            return;
        };

        match self.held_item.take() {
            None => {
                // Take: `sub_5B0FB0`. Никакого предиката отказа -- оригинал спрашивает
                // `CanAccept` только у `Drop`.
                let Some(hit) = layout.hit(x, y) else {
                    return;
                };
                let SlotHit::Item { group, item } = hit else {
                    return;
                };
                let is_ground = layout
                    .groups
                    .get(group)
                    .is_some_and(|view| view.strategy.group.is_none());
                if is_ground {
                    self.take_from_ground(&layout, index, group, item, (x, y));
                    return;
                }
                let Some(placement) = self.population_placements.get_mut(index) else {
                    return;
                };
                match slot_drag::take(&layout, hit, &mut placement.inventory, (x, y)) {
                    TakeOutcome::Took(held) => {
                        let icon = held.icon.clone();
                        self.held_item = Some(held);
                        self.post_message(format!("на курсоре: {icon}"));
                    }
                    TakeOutcome::Money(amount) => {
                        // `sub_52C360`: деньги на курсор не уходят, они зачисляются в кошелёк.
                        self.purse.set(self.purse.amount() + amount);
                        self.post_message(format!("подобрано {amount} монет"));
                    }
                    TakeOutcome::Nothing => {}
                }
            }
            Some(held) => {
                // Drop: `sub_5B1530` + `sub_5B0650`.
                let Some(placement) = self.population_placements.get_mut(index) else {
                    self.held_item = Some(held);
                    return;
                };
                let taker = crate::logic::slots::Taker {
                    move_points: placement.current_mp.unwrap_or(0),
                    wisdom: placement.wisdom + placement.wisdom_bonus,
                    strength: placement.strength.unwrap_or(0),
                    can_use_scuba: false, // см. doc-комментарий метода
                };
                let position = placement.position;
                let outcome = slot_drag::drop_into(
                    &layout,
                    &held,
                    (x, y),
                    &mut placement.inventory,
                    &self.item_tables,
                    &taker,
                    self.combat_mode,
                );
                match outcome {
                    DropOutcome::Placed { slot, mp_spent } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        self.post_message(format!("предмет лёг в слот {slot} (-{mp_spent} ОЗ)"));
                    }
                    DropOutcome::Merged {
                        merge, mp_spent, ..
                    } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        if merge.consumed {
                            self.post_message("стопка слилась целиком");
                        } else {
                            // `Merge::changed` без `consumed`: оба предмета уже изменены оригиналом
                            // (`sub_5B2F50`'s own trap, `slots`' module doc), остаток остаётся на
                            // курсоре с новым счётчиком.
                            let mut remainder = held.clone();
                            if let carried::Carried::Ammo { count, .. } = &mut remainder.item {
                                *count = Some(merge.source);
                            }
                            self.held_item = Some(remainder);
                            self.post_message("стопка приняла только часть -- остаток на курсоре");
                        }
                    }
                    DropOutcome::Swapped { evicted, mp_spent } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        let icon = evicted.icon.clone();
                        self.held_item = Some(evicted);
                        self.post_message(format!("своп: на курсоре теперь {icon}"));
                    }
                    DropOutcome::Refused(refusal) => {
                        // `sub_5B1530` вернул 0 -- предмет остаётся на курсоре как есть, оригинал
                        // никуда его не убирает и не возвращает на старое место.
                        let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
                        self.held_item = Some(held);
                        self.post_message(format!("не влезает: {key}"));
                    }
                    DropOutcome::Missed => {
                        self.held_item = Some(held);
                    }
                    DropOutcome::NoStorage { group } => {
                        let kind = layout.groups.get(group).map(|view| view.strategy.kind);
                        if kind == Some(StrategyKind::Ground) {
                            let icon = held.icon.clone();
                            self.world_drops.add(held.item.clone(), position);
                            self.post_message(format!("предмет брошен на землю: {icon}"));
                        } else {
                            // `S_TRADE` не привязан в `INVENTORY_SLOT_BINDINGS` и с этого экрана
                            // недостижим; если это всё же когда-нибудь изменится, предмет остаётся
                            // на курсоре, а не пропадает молча.
                            self.held_item = Some(held);
                        }
                    }
                }
            }
        }
    }

    /// M8/B3-2: земля — особый случай `Take`. У `S_GROUND` нет собственного
    /// [`crate::logic::death::Inventory`] (эту группу [`Self::inventory_layout`] заново собирает
    /// из [`Self::world_drops`] каждый кадр — [`Self::ground_under`]), так что
    /// [`crate::logic::slot_drag::take`] тут неприменим буквально: он умеет вынимать только из
    /// живого `Inventory`. Оригинал не проверяет ничего при взятии в любом случае (только `Drop`
    /// зовёт `CanAccept`), так что здесь и не должно быть предиката отказа — только снятие с земли
    /// на курсор.
    fn take_from_ground(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        body_index: usize,
        group: usize,
        item: usize,
        cursor: (i32, i32),
    ) {
        let Some(placement) = self.population_placements.get(body_index) else {
            return;
        };
        let Some(slot_item) = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
        else {
            return;
        };
        let ground_index = slot_item.inventory_slot;
        let entries = self.ground_entries_under(placement);
        let Some((entry, ground_item)) = entries.get(ground_index).cloned() else {
            return;
        };
        let held = crate::logic::slot_drag::Held {
            item: ground_item,
            from_group: group,
            from_slot: ground_index,
            footprint: slot_item.footprint,
            icon: slot_item.icon.clone(),
            grab: (cursor.0 - slot_item.rect[0], cursor.1 - slot_item.rect[1]),
        };
        self.world_drops.take(entry);
        let icon = held.icon.clone();
        self.held_item = Some(held);
        self.post_message(format!("поднято с земли: {icon}"));
    }

    /// ≙ `Screens::show` (`sub_4816D0`, `0x4816D0`) as the game calls it: put an in-game screen
    /// over the HUD, or take it down again with [`GameScreenState::None`].
    ///
    /// Refuses a state whose sheet did not load, so a missing `.txt` cannot leave the player facing
    /// a blank window with no way back.
    fn open_screen(&mut self, state: crate::logic::screens::GameScreenState) {
        use crate::logic::screens::GameScreenState;
        if state != GameScreenState::None
            && !state
                .screen_name()
                .is_some_and(|name| self.in_game_screens.contains_key(name))
        {
            self.post_message(format!("экран {state:?} не загружен"));
            return;
        }
        // ⭐ `open`, not `show`: the gates are the session opener's half of the job
        // ([`crate::logic::screens::Screens::open`]), and they are what modality actually IS in
        // this engine.
        self.screens.open(state);
        self.screen_page = 0;
        // M8/B3-2: `self.held_item` deliberately survives closing `InventoryScreen` -- the
        // original's `DragDropManager` cursor is a level-wide singleton, not a property of the
        // screen that happens to be drawing it (module doc on the field itself). Only the DRAWING
        // of a held item is gated on `InventoryScreen` being current; the item itself stays on the
        // cursor exactly the way the player's own mouse pointer does across any other menu.
        if let Some(name) = state.screen_name() {
            eprintln!("kdr level {}: screen {name} shown", self.level_name);
        }
    }

    /// ⭐ M8 (A) ≙ the `eyes` button, `sub_56DEE0` case 4 → `sub_56FF10`: the view-from-a-soldier
    /// toggle.
    ///
    /// The original's own two arms, in its own order:
    ///
    /// * already in mode `2` (`*(*(cam+76) - 4) == 2`) → `sub_4942B0(cam)`, which flies the free
    ///   camera back over [`Camera::PERSON_CAMERA_EXIT_SECONDS`];
    /// * otherwise → walk the entity registry for the FIRST selected body and hand it to
    ///   `sub_493980(cam, id)` → `sub_4B7FE0`, which builds the strategy on that body's bone.
    ///
    /// This port has one selection rather than a registry walk, so "the first selected" is
    /// [`Self::selected`]. Everything else is the original's: no selection, no mode change; no
    /// `view_bone`, no mode change either — `sub_4B7C10`'s own gate.
    ///
    /// Where the free camera returns TO is this port's choice and is recorded as such: the original
    /// keeps the pre-mode pose inside the strategy it destroys, which this port has no object to
    /// hold, so it flies back to the pose the camera had when the mode was entered.
    fn toggle_person_camera(&mut self) {
        if self.camera.attached_body().is_some() {
            let destination = self
                .person_camera_return
                .take()
                .unwrap_or_else(|| self.camera.pose());
            self.camera.detach_from_person(destination);
            self.cursor_pick_dirty = true;
            return;
        }
        let Some(index) = self.selected else {
            self.post_message("вид из глаз: никто не выделен");
            return;
        };
        let bone = self
            .population_placements
            .get(index)
            .map(|placement| placement.view_bone.clone())
            .unwrap_or_default();
        if bone.is_empty() {
            self.post_message("вид из глаз: у этого тела нет кости view_bone");
            return;
        }
        self.person_camera_return = Some(self.camera.pose());
        self.camera.attach_to_person(index);
        self.cursor_pick_dirty = true;
    }

    /// ⭐ M8 (A) ≙ `sub_4B84E0`, the strategy's own per-frame slot: put the camera back on the bone
    /// after the population has been posed for this frame.
    ///
    /// Returns `true` when it wrote a pose, so the caller can invalidate whatever a pose change
    /// invalidates.
    ///
    /// ⚠️ **A missing bone matrix is NOT a reason to detach**, and an earlier revision that treated
    /// it as one was visibly wrong: on the very first frame after the button, the population has
    /// not been posed yet, `SkinPass::character_bone_world` therefore answers `None`, and the mode
    /// dropped itself before it ever drew a frame ("вид из глаз: кость пропала" in the capture).
    /// The original checks the bone ONCE, at attach (`sub_4B7C10`'s `sub_444E70` gate); its
    /// per-frame slot `sub_4B84E0` simply uses what is there. Here the per-frame answer can also be
    /// absent for a frame at a clip switch, so an absent matrix leaves the pose where it was and
    /// the mode alone. The only thing that DOES end the mode by itself is the body leaving the
    /// population — there is no head left to sit in.
    fn drive_person_camera(&mut self) -> bool {
        let Some(index) = self.camera.attached_body() else {
            return false;
        };
        let Some(bone) = self
            .population_placements
            .get(index)
            .map(|placement| placement.view_bone.clone())
            .filter(|bone| !bone.is_empty())
        else {
            let destination = self
                .person_camera_return
                .take()
                .unwrap_or_else(|| self.camera.pose());
            self.camera.detach_from_person(destination);
            self.post_message("вид из глаз: тела больше нет, камера свободна");
            return true;
        };
        let Some(world) = self
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.character_bone_world(index, &bone))
        else {
            return false;
        };
        self.camera.set_person_pose(world);
        true
    }

    /// M2.4's floor cycle under the name the HUD's own button gives it — `sub_570080`, the code
    /// both the `roof` widget and the `Home` key run.
    fn toggle_roofs(&mut self) {
        self.floor_visibility = match self.floor_visibility {
            FloorVisibility::All => FloorVisibility::GroundOnly,
            FloorVisibility::GroundOnly => FloorVisibility::All,
        };
    }

    /// `sub_56B3F0`/`sub_56B530`/`sub_56B440`: the three fire-mode buttons SET a mode, where this
    /// port's own key only cycled through them.
    fn set_selected_fire_mode(&mut self, mode: accuracy::FireMode) {
        let Some(index) = self.selected else {
            return;
        };
        let Some(placement) = self.population_placements.get_mut(index) else {
            return;
        };
        placement.fire_mode = mode;
    }

    /// ⭐ M8 block 4 CLOSED THE LITERAL. `over_ui` used to be a hardcoded `false` with a note
    /// saying "the moment a HUD exists, whatever tells `on_event` a click landed on it must feed
    /// this argument instead of the literal". The HUD exists, and
    /// [`Self::handle_hud_click`]'s answer is what arrives here — a click the interface swallowed
    /// resolves [`CursorManager::Menu`], which does nothing, instead of walking the body to a hex
    /// hidden behind the panel.
    fn handle_tactical_click(&mut self, over_ui: bool) {
        if self.player_input_locked() {
            return;
        }
        self.refresh_cursor_pick_if_dirty();
        let target = self.cursor_target();
        // M8 block 5: the modifiers are resolved FIRST and handed to the chain, because that is
        // the order `sub_573360` uses -- every adviser predicate is tested before the target is
        // classified at all. An earlier revision of this port classified first, and that is
        // precisely why it could reach only six of the thirteen managers.
        let manager = cursor_manager::select_manager(
            over_ui,
            self.cursor_selection(),
            cursor_manager::adviser(self.held_keys, self.sticky_modes()),
            target,
        );
        match manager {
            CursorManager::Menu | CursorManager::Null => {}
            CursorManager::Hack => {
                self.hack_at_cursor();
            }
            CursorManager::Select => {
                // `sub_5692D0` -> `sub_56B0E0(target, 1)`. No body under the cursor at all (a bare
                // hex, empty space, or nothing): `Select` also covers "nothing selected yet,
                // cursor over nothing" (module doc), which has nothing for a click to act on.
                if let Some(Pick::Body { id, .. }) = self.cursor_pick {
                    self.try_select(id as usize);
                }
            }
            CursorManager::Use => {
                // M8 block 5: `sub_569380` fills the `EntityUseManager` singleton, and this port
                // already owns that whole chain (`sub_567E20` -> `UseActivity` -> `sub_5242D0` ->
                // `Entity::Toggle`) behind [`Self::use_object_at_cursor`]. Until now it was
                // reachable only through this port's own `U` key; holding Alt is the ORIGINAL's
                // way in, and this is that way.
                self.use_object_at_cursor();
            }
            CursorManager::Attack => {
                // `sub_568EB0`. The shot itself is M6's and already wired to the `X` key --
                // Ctrl-click is the original's own trigger for the same activity.
                self.fire_at_cursor();
            }
            CursorManager::Treatment => {
                // `sub_569350`. The original treats the body UNDER THE CURSOR; this port's
                // `Self::use_medikit` treats the body BY INDEX, so the cursor's body is the
                // argument -- which is also what makes Ctrl-click on an ally different from the
                // `K` key's "treat myself".
                if let Some(Pick::Body { id, .. }) = self.cursor_pick {
                    let index = id as usize;
                    match self.use_medikit(index) {
                        Some(treatment) => {
                            self.post_message(format!("лечение: +{} ОЗ", treatment.restored))
                        }
                        None => self.post_message("лечить нечем"),
                    }
                }
            }
            CursorManager::Move => {
                self.start_move_to_cursor();
            }
            // The remaining five resolve correctly and have nothing to run yet. Each is a named
            // gap rather than a silent one, and each names what it waits for:
            CursorManager::Rotate => {
                // `sub_5691D0`. Turning in place is M5.9's `RotateActivity`, but the original
                // aims it at the CURSOR's hex, and this port has no "turn to face that hex"
                // entry point -- only "turn to face the shot" inside the shoot chain.
                self.post_message("поворот курсором ещё не подключён");
            }
            CursorManager::Swap => {
                // `sub_569320`. Two bodies exchange hexes. Needs a two-body move this port's
                // single `ActiveMovement` cannot express.
                self.post_message("обмен местами ещё не подключён");
            }
            CursorManager::Landing | CursorManager::Shipment => {
                // `sub_569020` / `sub_5692F0`. Both are vehicle seats, and no body in this port is
                // ever seated in one ([`Self::cursor_selection`]'s `in_vehicle`).
                self.post_message("посадка и погрузка ещё не подключены");
            }
            CursorManager::Debug => {
                // `sub_561A90`'s manager. `sub_56ED30` never returns this index at all (module
                // doc), so reaching it would be a defect in the chain, not in the click.
                eprintln!(
                    "kdr level {}: DebugCursorMgr resolved -- the selector cannot produce it",
                    self.level_name
                );
            }
        }
    }

    /// M5.5b: begins walking [`Self::selected`] along the route
    /// [`Self::grid_overlay_layers`]'s `path` layer already previews, toward
    /// [`Self::cursor_target_hex`] -- `sub_44E1C0`'s mover construction, reproduced by
    /// [`crate::logic::movement::MovingBody::start`]. A fresh [`PassField`] is computed here
    /// (rather than reused from [`Self::anchored_overlay`]) so this does not depend on
    /// [`Self::grid_overlay_layers`] having already run this frame -- a click can arrive before a
    /// single `render` ever has, and the overlay might be toggled off entirely.
    ///
    /// A silent (diagnosed, not panicking) no-op when there is nothing to walk: no selection, no
    /// grid, no cursor hex, the selected body is already standing on the target hex, the target is
    /// unreachable from it, the selected body carries no [`PopulationPlacement::movement`]/
    /// [`PopulationPlacement::walk_speed`] snapshot (a vehicle/trader, `unit_inv.txt` unavailable,
    /// or a species with no measurable `Walk` clip), or the affordable budget
    /// ([`crate::logic::movepoints::hex_budget`]) is zero hexes -- too few MP for one hex, or an
    /// overloaded body, both of which `sub_5BB8B0`'s first-step gate refuses outright, in or out of
    /// combat ([`crate::logic::movement::MovingBody::start`]'s own doc).
    ///
    /// Replaces [`Self::active_movement`] outright if a DIFFERENT body was already walking -- this
    /// port has no move queue (that struct's own doc).
    fn start_move_to_cursor(&mut self) {
        // P1-17: the second click mid-walk. `sub_569F30` never lets it reach a manager
        // ([`Self::player_input_locked`]); before this line the port rebuilt the route from the
        // hex the INTERRUPTED walk had started on and charged for it again.
        if self.player_input_locked() {
            return;
        }
        let Some(index) = self.selected else {
            return;
        };
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return;
        };
        let Some(target_hex) = self.cursor_target_hex() else {
            return;
        };
        let Some(placement) = self.population_placements.get(index) else {
            return;
        };
        let start_hex = placement.hex;
        if start_hex == target_hex {
            return;
        }
        // The movement snapshot and the clip speed are checked (and diagnosed) inside
        // `Self::start_move_along`, which is what actually builds the mover.
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, start_hex, occupant_lookup(&occupancy));
        let Some(path) = field.path_to(sealed, target_hex) else {
            eprintln!(
                "kdr level {}: body #{index}: hex {target_hex} is unreachable from hex {start_hex}",
                self.level_name
            );
            return;
        };
        if path.is_empty() {
            return;
        }
        self.start_move_along(index, &path);
    }

    /// M7.2: start `index` walking along an already-built route -- the half of
    /// [`Self::start_move_to_cursor`] that has nothing to do with the cursor.
    ///
    /// Split out so an AI body walks through EXACTLY the same mover the player's own click builds
    /// ([`crate::logic::movement::MovingBody::start`], `sub_5BB8B0`'s first-step gate and all).
    /// `false` when the walk did not start: no movement snapshot, no measurable speed, or the gate
    /// refusing the first step.
    ///
    /// # P1-15: this line IS `RealEntity`'s slot 8, `sub_449ED0` — and slot 7 is script-only
    ///
    /// The audit filed the `RealEntity` mover pair (`sub_448EA0` slot 7 / `sub_449ED0` slot 8) as
    /// port debt. It is half debt: the two differ by ONE latch, and the half this port actually
    /// reaches is already right here. The chain, read end to end in the corpus (Hex-Rays only, no
    /// instruction was walked for this note):
    ///
    /// ```text
    /// sub_5BB8B0  MoveActivity::step, one-shot first-step block (the gate MovingBody::start is)
    ///   entity = activity[+56];  observer = sub_5164E0(entity) = entity[+16]   // its Graph* twin
    ///   activity[+76] != 0 ? observer->slot7(path, controller)                 // FORCED
    ///                      : observer->slot8(path, controller)                 // DEFAULT
    /// sub_547550 / sub_5475A0   GraphHuman::slot8 / GraphVehicle::slot8
    ///   -> entity->slot8(flags, path, controller)      // flags 8, or 0x100 when GraphHuman+44 == 1
    /// sub_449ED0  RealEntity::slot8: if (this[+596] == 0) { this[+44] = new mover(sub_44E1C0) }
    /// sub_448EA0  RealEntity::slot7: the same, unconditional, and it SETS this[+596] = 1
    /// ```
    ///
    /// `activity[+76]` is the MoveActivity constructor's last argument (`sub_5BB5D0`:
    /// `*((_BYTE *)this + 76) = a6`), which `sub_5AD870` fills with `(mask & 0x80000) != 0` — the
    /// same activity mask [`crate::logic::activity`] already carries. **All 22 call sites of
    /// `sub_5AD870` in the image were read:** the click-to-move path (`sub_5683A0`, `sub_568480`,
    /// `sub_568640`) passes `0x8FBB`, every AI `think*` passes `0x3A7`/`0x227`/`0x47`/`0x27`/`0x42`
    /// (and `0x87`/`0x187`/`0x3` through `sub_5B81B0`), and **exactly one caller sets `0x80000`** —
    /// `sub_633810`, slot 5 of the scripted scenario action `PoL::MovePersonAct`. So in the whole
    /// original, the player and the AI both take the DEFAULT branch, and only a script forces.
    ///
    /// Therefore this method is `sub_449ED0` with an always-false condition, and that is not an
    /// approximation. `RealEntity+596` is written in exactly four places, and **`sub_448EA0` is the
    /// only one that raises it**: the constructor `sub_442070` zeroes it, `sub_443880` (the clip
    /// family picker this crate already reproduces as
    /// [`crate::logic::movement::action_for`]) zeroes it before delegating to slot 4, and
    /// `Person::update` (`sub_44AF50`) zeroes it when the mover's own tick answers `0` — which is
    /// [`Self::advance_active_movement`] dropping [`Self::active_movement`] on arrival, the same
    /// place the original deletes the mover and nulls `+44`. With no script-action runtime in this
    /// port there is nothing that can raise the latch, so reproducing the test would add a field no
    /// code path could ever make `true`. Not written, on purpose —
    /// `docs/06-spec-driven-porting.md`. The forced setter, the latch and `RealEntity`'s slot 4
    /// (`sub_449280`, which hands back the speed unchanged instead of calling `sub_448B40` while
    /// the latch is up) are recorded in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// The third argument both slots pass on (`sub_44E1C0`'s `a5`, the mover's own `+16`) is the
    /// activity's `MovementController` subobject (`sub_5BB5D0`: `this + 20` holds
    /// `PoL::MovementController::vftable`) — the per-hex deduct-then-ask chain
    /// [`crate::logic::movement::MovingBody::advance`] already runs inline.
    fn start_move_along(&mut self, index: usize, path: &[usize]) -> bool {
        // M7.6: the fifth place a corpse had to be stopped, and the one the first pass missed --
        // a live run walked a DEAD body across the map on the move points it had left when it
        // died. Every route into the mover goes through here, so this is the gate.
        if self.is_dead(index) {
            eprintln!(
                "kdr level {}: body {index} is dead and cannot move",
                self.level_name
            );
            return false;
        }
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return false;
        };
        let Some(placement) = self.population_placements.get(index) else {
            return false;
        };
        let Some(movement_snapshot) = placement.movement.clone() else {
            eprintln!(
                "kdr level {}: body #{index} sys_name={:?}: no movement snapshot (vehicle/trader, \
                 or unit_inv.txt unavailable) -- cannot walk it",
                self.level_name, placement.sys_name
            );
            return false;
        };
        let Some(speed) = placement.move_speed() else {
            eprintln!(
                "kdr level {}: body #{index} sys_name={:?}: no measurable {:?}/{:?} root-motion \
                 speed -- cannot move it",
                self.level_name, placement.sys_name, placement.stance, placement.gait
            );
            return false;
        };
        // M5.7: the LIVE balance, not the turn-start snapshot -- a body that already walked this
        // turn gets exactly what it has left (`PopulationPlacement::current_mp`'s own doc).
        let current_mp = placement.current_mp.unwrap_or(0);
        let start_position = Vec3::from_array(placement.position);
        let start_facing = placement.facing_degrees.to_radians();
        let hex_center = |hex: usize| sealed.hexes[hex].center;
        let Some(body) = movement::MovingBody::start(
            start_position,
            start_facing,
            path,
            hex_center,
            current_mp,
            movement_snapshot.mp_per_hex,
            movement_snapshot.overloaded,
            self.combat_mode,
            speed,
            DEFAULT_ANISPEED,
        ) else {
            eprintln!(
                "kdr level {}: body #{index}: {} on a {}-hex route -- not moving (sub_5BB8B0's \
                 first-step gate)",
                self.level_name,
                if movement_snapshot.overloaded {
                    format!(
                        "carrying {:.1} of a {:.1} limit",
                        movement_snapshot.carried_weight, movement_snapshot.max_weight
                    )
                } else {
                    format!(
                        "{current_mp} MP does not buy a single {}-MP hex",
                        movement_snapshot.mp_per_hex
                    )
                },
                path.len()
            );
            return false;
        };
        // M8.1: `CameramanImp` slot 3 (`sub_52AB50`) is consulted when the activity is BUILT, and
        // its answer only decides whether a focus object exists -- see `ActiveMovement::camera_follows`.
        let camera_follows = self.shows_move_of(index);
        // M8.6: WHO walks, FROM where, TO where -- in both hex indices and world coordinates.
        // Reading a live log back used to be impossible: the line named a body and a hex count, so
        // "who went where on the map" could not be answered at all.
        let from_hex = placement.hex;
        let to_hex = path.last().copied().unwrap_or(from_hex);
        let from_xy = placement.position;
        let to_xy = sealed.hexes.get(to_hex).map_or(from_xy, |hex| hex.center);
        eprintln!(
            "kdr level {}: MOVE body #{index} {:?} [{}] hex {from_hex} ({:.1},{:.1}) -> \
             hex {to_hex} ({:.1},{:.1}) | {:?}/{:?} {} of {} hexes \
             (mp_per_hex={} mp={current_mp} combat_mode={} speed={speed:.2}u/s camera={})",
            self.level_name,
            placement.sys_name,
            placement.team,
            from_xy[0],
            from_xy[1],
            to_xy[0],
            to_xy[1],
            placement.stance,
            placement.gait,
            body.affordable_hexes(),
            path.len(),
            movement_snapshot.mp_per_hex,
            self.combat_mode,
            if camera_follows { "follows" } else { "hidden" },
        );
        self.active_movement = Some(ActiveMovement {
            index,
            body,
            camera_follows,
        });
        if camera_follows {
            // `sub_5B8B80`'s single `LookAt`, at the moment the shown activity begins. Issued HERE
            // rather than beside the `shows_move_of` call above only because the `sealed_grid`
            // borrow is still live up there.
            self.look_at_shown_activity(index);
        }
        true
    }

    /// M5.5b: advances [`Self::active_movement`] by `dt` real seconds -- [`Self::tick`]'s own
    /// caller, every frame. Once the walk finishes ([`crate::logic::movement::MovingBody::is_arrived`]),
    /// this updates the walked body's OWN [`PopulationPlacement`] (`hex`/`position`) to where it
    /// ended up -- so occupancy/picking/a future overlay all see the body at its new spot, not its
    /// stale spawn-time one -- and clears [`Self::active_movement`]. `facing_degrees` is likewise
    /// refreshed to the mover's own final heading, converted back from radians.
    ///
    /// M5.7: the walker's LIVE movement-point balance
    /// ([`crate::logic::movement::MovingBody::mp_remaining`]) is written back into its own
    /// [`PopulationPlacement::current_mp`] on EVERY tick, not just on arrival. The NUMBER is what
    /// the original keeps live mid-walk: `sub_518DF0` fires event `0x0A` on every deduction and the
    /// HUD is subscribed to it. (The highlighted move RANGE is not -- see
    /// [`Self::grid_overlay_layers`]'s "when `front` is rebuilt" section; it is rebuilt once, when
    /// the activity queue drains.) The route is walked whole or cut short by that balance running
    /// out (`crate::logic::movement`'s own module doc); either way the body's `hex`/`position` end
    /// up wherever it actually STOPPED ([`crate::logic::movement::MovingBody::reached_hex`]), not at
    /// the route's nominal end.
    fn advance_active_movement(&mut self, dt: f32) {
        let Some(active) = self.active_movement.as_mut() else {
            return;
        };
        active.body.advance(dt);
        let index = active.index;
        let live_mp = active.body.mp_remaining();
        let arrived = active.body.is_arrived();
        if let Some(placement) = self.population_placements.get_mut(index) {
            if placement.current_mp.is_some() {
                placement.current_mp = Some(live_mp);
            }
        }
        if !arrived {
            return;
        }
        let Some(active) = self.active_movement.as_ref() else {
            return;
        };
        let final_position = active.body.position();
        let final_facing = active.body.facing();
        let final_hex = active
            .body
            .reached_hex()
            .or_else(|| self.population_placements.get(index).map(|p| p.hex));
        // M8.1: a walk the camera was NOT following still ran, hex by hex, for as many frames as
        // any other -- this line is here to make that visible in a live run, because the previous
        // revision skipped such walks entirely and nothing in the log said so.
        if !active.camera_follows {
            let name = self
                .population_placements
                .get(index)
                .map_or("?", |placement| placement.sys_name.as_str());
            eprintln!(
                "kdr level {}: ARRIVED body #{index} {name:?} at hex {:?} ({:.1},{:.1}) -- \
                 unwatched walk, played in full (sub_52AB50)",
                self.level_name, final_hex, final_position.x, final_position.y,
            );
        }
        self.active_movement = None;
        // M5.5c: this body's `crate::level::skin_pass::Instance` is (still) playing `Action::Walk`
        // -- record it so the NEXT `Self::render` pushes exactly one `Action::Stay` request
        // (`Self::just_stopped_movement`'s own doc), the same way it already pushes one for a body
        // that just STARTED walking (`Self::active_movement_action`).
        self.just_stopped_movement = Some(index);
        if let Some(placement) = self.population_placements.get_mut(index) {
            placement.position = final_position.to_array();
            placement.facing_degrees = final_facing.to_degrees();
            if let Some(hex) = final_hex {
                placement.hex = hex;
            }
        }
        // A completed walk moved the anchor's own hex -- the cached wave flood/front/path overlay
        // (`Self::anchored_overlay`) was computed against the OLD hex and is now stale regardless
        // of whether `Self::overlay_anchor_hex` itself changed value (the anchor is often the SAME
        // selected body that just finished walking). `Self::grid_overlay_layers`'s own cache-key
        // check only compares hex VALUES, so an anchor that moved (a different hex, same role) is
        // already caught there -- this clears the cache outright so a body that somehow ends up
        // back on its own anchor hex (not reachable today, since a route target is never the start
        // hex, but not worth relying on) does not read a stale field either.
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        // M5.7: a body that just moved changed who can see whom -- `sub_5C3A80` is subscribed to
        // exactly that event in the original (`Self::recompute_combat_mode`'s own doc on how coarse
        // this port's "at the end of a walk" stand-in is).
        self.refresh_combat_mode();
    }

    /// M5.5b: `(placement index, world position, facing degrees)` of whoever
    /// [`Self::active_movement`] is currently walking, for a caller (the live render loop's own
    /// GPU-transform push, or a capture/test driving the same thing without a window) to feed into
    /// [`crate::level::gpu::GpuLevel::set_character_transform_override`]. `None` whenever nobody is
    /// walking.
    #[must_use]
    pub fn active_movement_transform(&self) -> Option<(usize, [f32; 3], f32)> {
        let active = self.active_movement.as_ref()?;
        Some((
            active.index,
            active.body.position().to_array(),
            active.body.facing().to_degrees(),
        ))
    }

    /// M5.5c: `(placement index, action)` of whoever [`Self::active_movement`] is currently
    /// walking, for a caller to feed into
    /// [`crate::level::gpu::GpuLevel::set_character_action_override`] the same frame it pushes
    /// [`Self::active_movement_transform`] -- `crate::logic::movement::action_for`'s own table,
    /// applied to this walker's live [`crate::logic::movement::MovingBody::progress`].
    ///
    /// M5.8: `gait` is the WALKING BODY's own live [`PopulationPlacement::gait`], so a body put into
    /// [`movepoints::Gait::Run`] actually plays the species matrix's `Run` row rather than its
    /// `Walk` one (the original picks the row by mask, `8` vs `0x100`, recon note `0x5476B0`). This
    /// used to be a hardcoded `Gait::Walk` -- it is the one call site that had to start reading a
    /// live value.
    ///
    /// Falls back to [`movepoints::Gait::Walk`] if the walker's own placement has somehow gone
    /// (impossible in practice: [`Self::population_placements`] never shrinks after load), rather
    /// than dropping the action entirely -- a walking body must always be given SOME action to play.
    ///
    /// `None` whenever nobody is walking, same as [`Self::active_movement_transform`].
    #[must_use]
    pub fn active_movement_action(&self) -> Option<(usize, Action)> {
        let active = self.active_movement.as_ref()?;
        let gait = self
            .population_placements
            .get(active.index)
            .map_or(movepoints::Gait::Walk, |placement| placement.gait);
        Some((
            active.index,
            movement::action_for(active.body.progress(), gait),
        ))
    }

    /// M5.5c: consumes [`Self::just_stopped_movement`] -- `Some((index, Action::Stay))` exactly
    /// once, the frame after a walk this scene was driving actually ends, `None` every other call.
    /// A caller (the live render loop, or a capture/test driving the same thing) pushes this into
    /// [`crate::level::gpu::GpuLevel::set_character_action_override`] whenever it is `Some`, so the
    /// body that just arrived actually stops replaying its `Action::Walk` pool
    /// ([`Self::just_stopped_movement`]'s own doc explains why one explicit push is required here,
    /// unlike [`Self::active_movement_transform`]'s position, which stays put on its own once
    /// pushed).
    pub fn take_stopped_movement_action(&mut self) -> Option<(usize, Action)> {
        self.just_stopped_movement
            .take()
            .map(|index| (index, Action::Stay))
    }

    /// M5.5b test/capture hook: starts a walk from [`Self::selected`] to
    /// [`Self::cursor_target_hex`] the same way a real `CursorManager::Move` click would --
    /// [`Self::start_move_to_cursor`]'s own public seam, mirroring [`Self::debug_select`]/
    /// [`Self::debug_select_by_hex`]/[`Self::debug_set_cursor_hex`]'s existing "drive the real
    /// path, not a re-implementation of it" convention.
    pub fn debug_start_move(&mut self) {
        self.start_move_to_cursor();
    }

    /// M5.5b test/capture hook: advances [`Self::active_movement`] by `dt` seconds without going
    /// through the full [`GpuScene::tick`] (which also drives the camera/animation clock) --
    /// [`Self::advance_active_movement`]'s own public seam.
    pub fn debug_advance_movement(&mut self, dt: Duration) {
        self.advance_active_movement(dt.as_secs_f32());
    }

    /// M5.5b: whether a body is currently walking ([`Self::active_movement`]).
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.active_movement.is_some()
    }

    /// M5.8: `sub_545F70` applied to ONE placed body -- request a gait, get back what that body's
    /// gait actually became ([`movepoints::GaitChange`]), with `sub_514A70`'s veto already applied
    /// ([`PopulationPlacement::can_run`]).
    ///
    /// A real change does three things beyond writing the field, all of them the port's stand-in for
    /// the events the original broadcasts:
    ///
    /// 1. **Reprices the body's hex** (`sub_583730`, whose formula is literally
    ///    [`movepoints::mp_per_hex`]'s):
    ///    [`crate::logic::movepoints::CharacterMovement::mp_per_hex`] is recomputed in place from
    ///    the body's own dexterity and this level's [`Self::unit_inv`]. Nothing else on that
    ///    snapshot depends on gait, so nothing else is recomputed.
    /// 2. **Drops the move-range overlay cache** ([`Self::anchored_overlay`]), because the highlight
    ///    is `MP / mp_per_hex` hexes wide and that number just changed. The original's own overlay
    ///    is subscribed to the `0x15` event `sub_583730` fires for exactly this reason, so it
    ///    redraws the instant the button is clicked -- and so does this.
    /// 3. **Leaves an in-flight walk alone.** `sub_5AD870` snapshots the price into `UpdateMPDrv+12`
    ///    when the mover is built (`crate::logic::movement`'s own module doc), so a gait change
    ///    mid-route cannot reprice a route already under way in the original either. The change
    ///    takes effect on the NEXT route.
    ///
    /// **A gait change costs nothing** -- `sub_545F70` touches no MP at all, unlike the stance
    /// setter it sits next to (`sub_545FC0`, `mps_for_pose_change` = 7). Nothing here calls
    /// [`movepoints::spend_mp`].
    ///
    /// `None` when `index` is out of range. A body with no
    /// [`PopulationPlacement::movement`] snapshot (a vehicle, a trader) still gets its field
    /// written and its verdict reported -- there is simply no price to recompute for it.
    pub fn set_gait(
        &mut self,
        index: usize,
        requested: movepoints::Gait,
    ) -> Option<movepoints::GaitChange> {
        let unit_inv = self.unit_inv;
        let placement = self.population_placements.get_mut(index)?;
        let change = movepoints::set_gait(placement.gait, requested, placement.can_run);
        placement.gait = change.gait;
        if !change.changed {
            // `sub_545F70`'s own `if (v4 && v3 != result)`: no event, so nothing downstream is
            // invalidated either. This early return is the whole reason `changed` is reported.
            return Some(change);
        }
        // `sub_583730` -- M5.9: `stance` is now a live READ, not the `Stance::SimpleStand` literal
        // this line carried while the port had no stance field.
        let stance = placement.stance;
        if let (Some(unit_inv), Some(movement)) = (unit_inv, placement.movement.as_mut()) {
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, change.gait, &unit_inv);
        }
        self.invalidate_move_range();
        Some(change)
    }

    /// M5.9: `sub_545FC0` (with its `sub_527F40` pre-check) applied to ONE placed body -- request a
    /// stance, get back what that body's stance actually became
    /// ([`movepoints::StanceChange`]), with `sub_514AF0`'s scuba veto
    /// ([`PopulationPlacement::can_crouch`]) already applied.
    ///
    /// A real change does five things beyond writing the field:
    ///
    /// 1. **Bills [`movepoints::StanceChange::cost`]** (`7` on the shipped data for a real
    ///    standing<->crouching flip, `0` for `Simple <-> Guard`) through the ONE deduction seam,
    ///    [`movepoints::spend_mp`] -- so it is combat-gated exactly like a walked hex, and clamped
    ///    at zero the same way. `sub_545FC0` calls `sub_518DF0` with `-mps_for_pose_change` and
    ///    nothing else.
    /// 2. **Reprices the body's hex** (`sub_583730`, the same call [`Self::set_gait`] makes):
    ///    crouching multiplies `mp_per_hex` by `hex_cost_crouch_factor` (`2.0`), FIRST, before the
    ///    run divide ([`movepoints::mp_per_hex`]'s own doc on why that order is coded literally).
    /// 3. **Recomputes [`PopulationPlacement::can_run`]** for the new stance, because its
    ///    clip-count term reads the CURRENT stance's own `Run` cell
    ///    ([`PopulationPlacement::run_clips_by_stance`]). A body that stands up into a stance whose
    ///    `Run` cell is blank is walked by the same veto `sub_520290` applies after an equipment
    ///    change -- so the gait is re-run through [`movepoints::set_gait`] here, which is exactly
    ///    what that function's refuse-by-substitution is for.
    /// 4. **Drops the move-range overlay cache**, because the highlight is `MP / mp_per_hex` hexes
    ///    wide and BOTH of those numbers just changed. The original's own overlay is subscribed to
    ///    `sub_583730`'s `0x15` event for exactly this reason.
    /// 5. **Hands the renderer the other stance block's clip pools** ([`Self::stance_pools`] ->
    ///    [`Self::pending_stance_pools`]) -- `sub_449800`, which is the WHOLE animation side of a
    ///    stance change: no transition clip exists, only a `0.5 s` cross-fade
    ///    (`crate::level::skin_pass::STANCE_BLEND_SECONDS`).
    ///
    /// **A route already under way is NOT repriced**, same as [`Self::set_gait`]: `sub_5AD870`
    /// snapshots the price into `UpdateMPDrv+12` when the mover is built, so neither the original
    /// nor this port reprices one. This port additionally does not change the moving body's SPEED
    /// mid-route, which the original WOULD (it derives speed from the clip that is playing,
    /// `sub_44E1C0`) -- that half is a port simplification, not a reproduced behaviour, and is
    /// written up as such in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// **This is the STANCE AXIS ALONE, not a button.** The original never changes a stance without
    /// also writing a gait: all three of its posture buttons go through [`Self::switch_posture`],
    /// which runs `sub_527F40` in FRONT of both writes. [`Self::switch_posture`] is this method's
    /// only caller in the crate; this seam stays public because it is the one that isolates
    /// `sub_545FC0` for a test, and it carries its own copy of the same gate (through
    /// [`movepoints::set_stance`]) so that calling it directly cannot bill an unaffordable change.
    ///
    /// `None` when `index` is out of range, or when this level has no `unit_inv.txt` at all --
    /// without [`crate::logic::unit_inv::UnitInv::mps_for_pose_change`] there is no price to check
    /// against and no `sub_527F40` gate to run, so refusing outright is the honest answer rather
    /// than billing an invented `0`.
    pub fn set_stance(
        &mut self,
        index: usize,
        requested: movepoints::Stance,
    ) -> Option<movepoints::StanceChange> {
        let unit_inv = self.unit_inv?;
        let combat_mode = self.combat_mode;
        let placement = self.population_placements.get_mut(index)?;
        let change = movepoints::set_stance(
            placement.stance,
            requested,
            // `None`, not `0`: a body this port keeps no balance for (a vehicle, a trader) has
            // nothing for `sub_527F40` to compare against, and the gate is skipped for it rather
            // than refusing it outright -- `movepoints::set_stance`'s own doc on why reading a
            // missing balance as zero made this asymmetric with `Self::set_gait`.
            placement.current_mp,
            placement.can_crouch(),
            &unit_inv,
        );
        if !change.changed {
            // `sub_545FC0`'s own `if (*(this+12) != v9)`: no `0x18` event, so nothing downstream is
            // invalidated, nothing is billed, and the renderer is not told anything either.
            return Some(change);
        }
        placement.stance = change.stance;
        if let Some(current_mp) = placement.current_mp.as_mut() {
            *current_mp = movepoints::spend_mp(*current_mp, change.cost, combat_mode);
        }
        // `sub_514A70` re-run for the new stance (point 3 above), then `sub_545F70` re-applied so a
        // body whose new stance has no `Run` clip is walked rather than left running into a blank
        // cell.
        placement.can_run = placement.can_run_in(change.stance);
        let gait = movepoints::set_gait(placement.gait, placement.gait, placement.can_run).gait;
        placement.gait = gait;
        let stance = change.stance;
        if let Some(movement) = placement.movement.as_mut() {
            // `sub_583730`, the same formula `Self::set_gait` re-runs -- crouch multiplies first.
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, &unit_inv);
        }
        if let Some(Some(pools)) = self.stance_pools.get(index) {
            let pools = if stance.is_crouching() {
                pools.crouch.clone()
            } else {
                pools.stand.clone()
            };
            self.pending_stance_pools.push((index, pools));
        }
        self.invalidate_move_range();
        // M11-fix: `classes/StanceChangeDrv.c`'s own class header -- `class StanceChangeDrv :
        // public DecoratorDrv, public EntityObserver, public MarkerObserver, public
        // SpectatorObserver`. Inheriting `SpectatorObserver` is what makes a stance change a
        // visibility EVENT in the original, and it has to be one here too now that the stance
        // really moves the eye (`Self::visible_targets`).
        //
        // There is no per-body visibility cache to invalidate -- `Self::visible_targets` answers
        // fresh on every call and `logic::vision`'s own module doc says the original keeps no fog
        // cache either. The one thing this scene DOES cache off visibility is `Self::combat_mode`
        // (`sub_5C3800`'s flag, recomputed from "does any player body see a hostile one"), so that
        // is what a crouch has to re-derive: dropping behind a wall can end combat mode, and
        // standing up can start it.
        self.refresh_combat_mode();
        Some(change)
    }

    /// The two lines every posture setter ends with: the cached move-range flood
    /// ([`Self::anchored_overlay`]) was computed against a per-hex price that just changed, so it is
    /// dropped and the overlay is marked for a rebuild. The original broadcasts `0x15`
    /// (`sub_583730`) and its own overlay is subscribed to it; this is that subscription.
    fn invalidate_move_range(&mut self) {
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// M5.9: the body shared by all three posture BUTTONS (`Switch2Sit` `sub_573240`,
    /// `Switch2Run` `sub_5731D0`, `Switch2Stand` `sub_5732F0`), all three 112 bytes long and
    /// identical bar the two pushed immediates and the sense of the head branch. Disassembled from
    /// the shipped binary (not read out of Hex-Rays, which had this shape wrong for the port's
    /// first attempt -- recon note `0x573240`):
    ///
    /// ```text
    /// sub_573240 (Sit)                     sub_5731D0 (Run) / sub_5732F0 (Stand)
    ///   call sub_5164E0                      call sub_5164E0
    ///   cmp  [eax+0x30], 1                   cmp  [eax+0x30], 1
    ///   je   ret          ; already sitting  jne  skip_gate    ; already standing -> no gate
    ///   call sub_561630   ; the MP gate      call sub_561630
    ///   test al, al                          test al, al
    ///   je   ret          ; < 7 MP: NOTHING  je   ret          ; < 7 MP: NOTHING
    ///   call sub_56CBF0   ; the crew gate  skip_gate:
    ///   jne  ret                             call sub_56CBF0 / jne ret
    ///   call sub_545F70(gait)                call sub_545F70(gait)
    ///   call sub_545FC0(stance)              call sub_545FC0(stance)
    /// ```
    ///
    /// **The `je ret` after the MP gate jumps over BOTH field writes.** A body that cannot afford
    /// `mps_for_pose_change` does not get half the click applied: it keeps its stance AND its gait,
    /// so a running body refused the crouch keeps running. An earlier revision of this port called
    /// `set_stance` and `set_gait` unconditionally on the reading that `sub_5731D0` "makes both
    /// writes unconditionally and `sub_527F40` only ever greys the BUTTON out" -- both halves of
    /// that sentence are false (the gate is inside the handler, and code `3` is a message, not a
    /// greyed button: `movepoints::StanceRefusal::NotEnoughMovePoints`'s own doc). The visible
    /// symptom was a live `h_house` body with 3 MP being walked by a refused crouch, and a
    /// crouched body being put into the crouch+run combination this port's own docs call
    /// unreachable.
    ///
    /// **The gate is skipped when the button would not flip the tactical field**, which is what the
    /// `cmp [+0x30], 1` head test does: there is nothing to pay for, so `Switch2Run` on an already
    /// standing body sets the gait even at `0` MP. `Switch2Sit` differs in one detail -- its head
    /// test is an early `ret`, so pressing "sit" on an already crouching body writes NOTHING, not
    /// even the gait; the other two proceed to their writes.
    ///
    /// Within the writes, the stance half runs FIRST (the original's order is gait then stance) so
    /// that the gait half's own `can_run` veto is evaluated against the stance the body ends up in
    /// -- a body may have a `Run` clip standing and none crouched
    /// ([`PopulationPlacement::run_clips_by_stance`]). That reordering is a port choice and is
    /// recorded in `oracle/KNOWN_DIVERGENCES.md`; it cannot change an outcome the MP gate above
    /// already decided, because the gate now precedes both.
    ///
    /// The third gate, `sub_56CBF0`, is not modelled: it refuses the click for a body riding in a
    /// vehicle crew (`aiu_in_crew`, reason `6`) and this port has no crews at all
    /// (`oracle/KNOWN_DIVERGENCES.md`).
    ///
    /// `(None, None)` only when `index` is out of range or this level has no `unit_inv.txt`
    /// ([`Self::set_stance`]); a gated refusal reports both halves as unchanged, with the stance
    /// half carrying [`movepoints::StanceRefusal::NotEnoughMovePoints`].
    fn switch_posture(
        &mut self,
        index: usize,
        requested_stance: movepoints::Stance,
        requested_gait: movepoints::Gait,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        let Some(unit_inv) = self.unit_inv else {
            return (None, None);
        };
        let Some(placement) = self.population_placements.get(index) else {
            return (None, None);
        };
        let stance = placement.stance;
        let gait = placement.gait;
        let unchanged = |refused| {
            (
                Some(movepoints::StanceChange {
                    stance,
                    changed: false,
                    cost: 0,
                    refused,
                }),
                Some(movepoints::GaitChange {
                    gait,
                    changed: false,
                    vetoed: false,
                }),
            )
        };
        if stance.is_crouching() == requested_stance.is_crouching() {
            // `cmp [+0x30], 1` did not take the branch that leads to the gate. For `Switch2Sit`
            // (`requested_stance` crouching) that is the `je ret` -- the whole handler returns.
            if requested_stance.is_crouching() {
                return unchanged(None);
            }
            // For `Switch2Run`/`Switch2Stand` it is `jne skip_gate`: no flip, nothing to pay,
            // straight to the writes.
        } else {
            // `call sub_561630 / test al, al / je ret` -- `sub_527F40` compares the RAW balance
            // against `mps_for_pose_change`, not against what this particular flip costs, and a
            // failure returns before either `sub_545F70` or `sub_545FC0` is reached.
            let price = unit_inv.mps_for_pose_change;
            if placement.current_mp.is_some_and(|mp| mp < price) {
                return unchanged(Some(movepoints::StanceRefusal::NotEnoughMovePoints));
            }
        }
        let stance = self.set_stance(index, requested_stance);
        let gait = self.set_gait(index, requested_gait);
        (stance, gait)
    }

    /// M5.9: `Switch2Run` (`sub_5731D0`) -- gait `1` AND stance `2`, the two field writes that
    /// button makes, behind the MP gate they share ([`Self::switch_posture`]). Returns both halves'
    /// verdicts.
    pub fn switch_to_run(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(
            index,
            movepoints::Stance::SimpleStand,
            movepoints::Gait::Run,
        )
    }

    /// M5.9: `Switch2Sit` (`sub_573240`) -- gait `2` AND stance `1`. **Sitting down forces a walk**,
    /// which is why the crouch+run combination is unreachable from the original's UI at all (recon
    /// note `0x527930`) and is unreachable here. The MP gate covers both writes
    /// ([`Self::switch_posture`]).
    pub fn switch_to_sit(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(index, movepoints::Stance::Crouch, movepoints::Gait::Walk)
    }

    /// M5.9: `Switch2Stand` (`sub_5732F0`) -- gait `2` AND stance `2`, i.e. the "neither button
    /// pressed" state of the original's two mutually exclusive toggles, behind the same MP gate
    /// ([`Self::switch_posture`]).
    pub fn switch_to_stand(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(
            index,
            movepoints::Stance::SimpleStand,
            movepoints::Gait::Walk,
        )
    }

    /// M5.9: the `game.button.sit` toggle on the SELECTED body -- what the `KeyC` binding runs
    /// ([`GpuScene::on_event`]). A standing body sits ([`Self::switch_to_sit`]), a crouching one
    /// stands back up ([`Self::switch_to_stand`]), exactly like the original's two-state button.
    ///
    /// `None` when nothing is selected.
    pub fn toggle_selected_stance(
        &mut self,
    ) -> Option<(
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    )> {
        // P1-17: `Switch2Sit`/`Switch2Stand` are read inside `sub_56A420`, which an activity in
        // flight skips whole -- [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let crouching = self.population_placements.get(index)?.stance.is_crouching();
        Some(if crouching {
            self.switch_to_stand(index)
        } else {
            self.switch_to_sit(index)
        })
    }

    /// ⭐ M8 block 4, part C: `W` (DIK `0x11`, `byte_70DB99`) — stand up UNCONDITIONALLY.
    ///
    /// `sub_56A420` reads it as a key of its own, beside the two toggles: `S` flips crouch and `R`
    /// flips run, but `W` only ever calls `Switch2Stand`. This port had no such entry point at all
    /// — both of its posture keys were toggles.
    pub fn stand_selected_up(&mut self) -> Option<()> {
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        self.switch_to_stand(index);
        Some(())
    }

    /// M5.8/M5.9: the `game.button.run` toggle on the SELECTED body -- what the `KeyB` binding runs
    /// (see [`GpuScene::on_event`]). A walking body is put into [`Self::switch_to_run`] (gait `1`,
    /// stance `2`), a running one back into [`Self::switch_to_stand`] (gait `2`, stance `2`), which
    /// is exactly the pressed/unpressed pair of the original's own two-state button.
    ///
    /// **Completed in M5.9.** Through M5.8 this wrote the gait alone, because no live stance field
    /// existed to force -- so pressing "run" while crouched left the body crouching, which the
    /// original's `sub_5731D0` never does. Both halves are written now, so the two toggles
    /// (`KeyB` here, `KeyC` -> [`Self::toggle_selected_stance`]) are mutually exclusive the way the
    /// original's two buttons are.
    ///
    /// The original has no HOTKEY for either (recon note `0x545F70`: nothing in
    /// `Scripts/Interface/*.txt` binds one; they are buttons in the bottom panel), so the keys
    /// themselves are this port's addition -- recorded in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// Returns the GAIT half's verdict, the one `KeyB`'s own diagnostic prints; the stance half is
    /// reachable through [`Self::switch_to_run`]/[`Self::switch_to_stand`] for a caller that wants
    /// both. `None` when nothing is selected.
    pub fn toggle_selected_gait(&mut self) -> Option<movepoints::GaitChange> {
        // P1-17: `Switch2Run`/`Switch2Stand` live in the same skipped `sub_56A420` block --
        // [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let running = self.population_placements.get(index)?.gait == movepoints::Gait::Run;
        let (_, gait) = if running {
            self.switch_to_stand(index)
        } else {
            self.switch_to_run(index)
        };
        gait
    }

    /// M11-fix (audit F4): the SELECTED body's fire mode, advanced one step -- what the `KeyM`
    /// binding runs ([`GpuScene::on_event`]).
    ///
    /// The original switches modes with three interface buttons,
    /// `GameFormDetail::WeaponSelector`'s `Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`, and
    /// keeps the chosen one on the shooting entity (`sub_516640` reads it back for `sub_537FF0`'s
    /// `mode == 2` branch). **This port has no interface at all**, so the KEY is this port's own
    /// addition, on exactly the same standing as `KeyB` (gait) and `KeyC` (stance) already are --
    /// see [`Self::toggle_selected_gait`]'s own doc and `oracle/KNOWN_DIVERGENCES.md`. A three-state
    /// cycle on one key, rather than three keys, because the original's three buttons are mutually
    /// exclusive and nothing here needs to reach a given mode in one press.
    ///
    /// **A weapon with no burst is skipped, not offered and refused.**
    /// [`crate::logic::shot::mp_cost`] returns `None` for [`accuracy::FireMode::Autoshot`] when
    /// `qty_in_auto_shot <= 1` (21 of the 49 shipped weapons), which is the tooltip's own `"-"`
    /// branch; cycling into a mode the body cannot fire in would leave it unable to shoot at all.
    ///
    /// Returns the mode the body ended up on, or `None` when nothing is selected. A body holding no
    /// weapon still cycles -- the mode is the BODY's state in the original too, not the weapon's --
    /// but it can only reach the two modes every weapon has.
    pub fn toggle_selected_fire_mode(&mut self) -> Option<(usize, accuracy::FireMode)> {
        // P1-17: `GameFormDetail::WeaponSelector` is polled from the skipped `sub_56A420` block --
        // [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let placement = self.population_placements.get(index)?;
        let burst_available =
            Self::body_weapon(placement, &self.item_tables).is_some_and(|(weapon, _ammo)| {
                shot::mp_cost(weapon, accuracy::FireMode::Autoshot).is_some()
            });
        let next = match placement.fire_mode {
            accuracy::FireMode::Aimed => accuracy::FireMode::Snapshot,
            accuracy::FireMode::Snapshot if burst_available => accuracy::FireMode::Autoshot,
            accuracy::FireMode::Snapshot | accuracy::FireMode::Autoshot => {
                accuracy::FireMode::Aimed
            }
        };
        self.population_placements.get_mut(index)?.fire_mode = next;
        Some((index, next))
    }

    /// M11-fix (audit F3): apply the first medikit `index` is carrying to `index` itself --
    /// `sub_52E540`, through [`crate::logic::treatment::treat`].
    ///
    /// The heal amount is `min(equipment.basic_effect, charge)`, the charge is debited by exactly
    /// that, and the same [`crate::logic::health::Health::apply_delta`] clamp damage uses caps it at
    /// `max` -- all of that is `treatment`'s, not this seam's. What this adds is the three lookups
    /// the original does around it: which item ([`crate::logic::carried::medikit_slot`]), what its
    /// row says, and writing the remaining charge back into the item.
    ///
    /// # What is NOT modelled, and why nothing is invented here
    ///
    /// * **No MP is charged.** `equipment.txt` has an `mp_to_activate` column and the medikit rows
    ///   fill it, but recon never found the code that debits it for an equipment use, so a number
    ///   that looks obvious is still a guess. Firing pays MP here because `sub_53AFE0` proves the
    ///   price; healing does not, so it is free until the debit is found.
    /// * **No range check, and no healing anyone else.** `sub_52E540` takes a patient as an
    ///   argument, so the original clearly heals others; which selector picks the patient, and
    ///   whether adjacency is required, is unread. Self-treatment is the one case that needs no
    ///   unrecovered rule.
    /// * **A spent medikit is not destroyed.** It stays at charge `0`, where
    ///   [`crate::logic::treatment::treat`] refuses it.
    /// * **The always-on implants (`metabolism_accelerator` +6, `auto_medikit` +9) are not ticked.**
    ///   `treatment`'s own module doc names the tick as the one UNRESOLVED thing standing between it
    ///   and working regeneration, and this seam deliberately does not invent one.
    ///
    /// Returns `None` when the body carries no medikit, its row is missing or has no
    /// `basic_effect`, the charge is spent, or the body is already whole.
    fn use_medikit(&mut self, index: usize) -> Option<crate::logic::treatment::Treatment> {
        // P1-17: a player-only entry (`TreatmentManager` in the original, reached through
        // `runManager`), so it is gated here rather than at the key site --
        // [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let placement = self.population_placements.get(index)?;
        let (slot, carried_charge) = carried::medikit_slot(&placement.inventory)?;
        let record = placement
            .inventory
            .slot(slot)?
            .equipment(&self.item_tables)?;
        let effect = record.basic_effect?;
        // The instance's own charge when the spawn spelling gave it one, otherwise the row's --
        // `things::ThingSpec`'s third argument is optional and `equipment.txt` carries the default.
        let charge = carried_charge.or(record.charge)?;
        let mut health = placement.health?;
        let placement = self.population_placements.get_mut(index)?;
        let done = crate::logic::treatment::treat(
            &mut health,
            &mut placement.stat_penalties,
            effect,
            charge,
        )?;
        placement.health = Some(health);
        carried::set_medikit_charge(&mut placement.inventory, slot, done.remaining_charge);
        Some(done)
    }

    /// M11-fix wave 4: **reload `index`'s weapon** -- `sub_568A90` behind its own enable predicate
    /// `sub_566AD0`, through [`crate::logic::carried::can_reload`] and
    /// [`crate::logic::carried::reload`].
    ///
    /// Until this existed a magazine could only ever go DOWN: wave 3 taught the port to spend
    /// rounds and gave it no way to put any back, so a weapon emptied itself once and stayed empty
    /// for the rest of the level. That is worse than not tracking ammunition at all.
    ///
    /// The three steps are the original's own, in its order:
    ///
    /// 1. **The predicate.** `sub_566AD0` -- both places that call the action call it first, and it
    ///    is also what greys the interface's own button out. A body it refuses reloads nothing and
    ///    is charged nothing.
    /// 2. **The price.** `weapons.txt`'s `mp2reload` column (`WeaponInfo+0xF4`, `sub_537F50`),
    ///    gated by [`crate::logic::carried::reload_affordable`]: out of combat the balance is not
    ///    consulted, in combat a body short of the price is refused with `aui_no_movepnts`
    ///    («Не хватает ходов!»). The debit that follows is UNCONDITIONAL -- it runs on the
    ///    out-of-combat path too, where nothing checked it -- which is why it is written here as a
    ///    plain subtraction rather than inside the gate.
    /// 3. **The rounds.** [`crate::logic::carried::reload`], which fills to the magazine's capacity
    ///    out of as many compatible stacks as it takes.
    ///
    /// ⚠️ **The KEY is this port's own addition.** The original reloads from a bottom-panel button
    /// (`GameFormDetail::ReloadButtonSelector`, `sub_572E10`) and this port has no interface at all
    /// -- exactly the standing `KeyB`/`KeyC`/`KeyM`/`KeyH`/`KeyV`/`KeyX` already have, and recorded
    /// in `oracle/KNOWN_DIVERGENCES.md` alongside them.
    ///
    /// Returns what moved, or `None` when the body reloads nothing -- with the reason logged.
    fn reload_body(&mut self, index: usize) -> Option<crate::logic::carried::Reload> {
        let placement = self.population_placements.get(index)?;
        if !carried::can_reload(&placement.inventory, &self.item_tables) {
            eprintln!(
                "kdr level {}: body #{index} cannot reload (no weapon in hand, the magazine is \
                 already full, or nothing of its caliber is carried) -- sub_566AD0",
                self.level_name
            );
            return None;
        }
        // The predicate has already established there IS a weapon in the hands whose row the table
        // carries, so this lookup cannot fail -- it is here for the price, not for the check.
        let (weapon, _ammo) =
            carried::weapon_in_hands_with_ammo(&placement.inventory, &self.item_tables)?;
        let cost = weapon.mp_to_reload;
        let balance = placement.current_mp.unwrap_or(0);
        if !carried::reload_affordable(balance, cost, self.combat_mode) {
            eprintln!(
                "kdr level {}: body #{index} cannot afford a reload (needs {cost} MP, has \
                 {balance}) -- aui_no_movepnts",
                self.level_name
            );
            return None;
        }
        let placement = self.population_placements.get_mut(index)?;
        // Unconditional, exactly as `sub_518DF0(unit, -mp2reload)` is: out of combat the gate above
        // never bites and this still runs.
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        let done = carried::reload(&mut placement.inventory, &self.item_tables)?;
        eprintln!(
            "kdr level {}: body #{index} reloaded {} {} -> {} (capacity), {cost} MP, drawn from \
             {:?}, emptied {:?}",
            self.level_name, done.ammo, done.before, done.after, done.drawn_from, done.emptied
        );
        Some(done)
    }

    /// M11-fix wave 4 test/capture seam: `KeyL` on a chosen body ([`Self::reload_body`]).
    pub fn debug_reload_body(&mut self, index: usize) -> Option<crate::logic::carried::Reload> {
        self.reload_body(index)
    }

    /// ⭐ M8 блок 3: **подобрать предмет с земли** — `sub_527F80` (предикат приёма) и
    /// `sub_5275C0` (цена в очках хода), через [`crate::logic::slots::can_take`] и
    /// [`crate::logic::slots::mp_cost`].
    ///
    /// До этого [`Self::world_drops`] был односторонним: `sub_582180` клал в него всё, что нёс
    /// убитый, и достать оттуда не мог никто. Предметы уходили из игры навсегда.
    ///
    /// Три шага — те же, что у оригинала, и в его порядке:
    ///
    /// 1. **Что под ногами.** Оригинал показывает слот `S_GROUND` инвентаря, а тот заполняется из
    ///    реестра `sub_53DD60` по позиции; здесь это самый близкий предмет, лежащий на ТОМ ЖЕ
    ///    гексе, что и боец ([`crate::logic::hex::world_to_hex_coords`] от обеих позиций).
    /// 2. **Предикат.** [`crate::logic::slots::can_take`] с [`slots::Source::Ground`] и группой
    ///    [`Group::Backpack`] — ровно та ветка `sub_527F80`, которую drag&drop проходит при
    ///    перетаскивании с земли в рюкзак, `extra = 0` (и `sub_5B0720`, и `sub_5B06C0` передают
    ///    литеральный ноль). Отказ печатается СВОИМ кодом и СВОИМ ключом `str_res`
    ///    ([`crate::logic::slots::refusal_message`]), как его показал бы `sub_5B27D0`.
    /// 3. **Цена и перенос.** [`crate::logic::slots::mp_cost`] на той же паре (источник, группа),
    ///    списание БЕЗУСЛОВНОЕ (вне боя гейт шага 2 не срабатывает, а списание всё равно идёт —
    ///    то же решение, что в [`Self::reload_body`]), затем `sub_516F50`
    ///    ([`crate::logic::death::Inventory::insert`]) и освобождение записи реестра.
    ///
    /// ⚠️ **Клавиша `Z` — добавка порта**, как `KeyK`/`KeyV`/`KeyL`: в оригинале подъём делается
    /// перетаскиванием в экране инвентаря, а экранов у порта пока нет. Записано в
    /// `oracle/KNOWN_DIVERGENCES.md` рядом с ними.
    ///
    /// ⚠️ **`sub_514BA0` (`people.txt::can_use_scuba`) здесь недоступен**: он не снят на
    /// [`PopulationPlacement`], и добавлять поле ради ветки, до которой этот путь не доходит,
    /// нечестно. Отказ [`crate::logic::slots::Refusal::Scuba`] читает его ТОЛЬКО при `group == 2`
    /// (надеть броню), а сюда предметы кладутся в группу 7; поэтому передаётся `false`, и
    /// значение не участвует ни в одном исходе. Снимается вместе с экраном инвентаря, где
    /// появится настоящее перетаскивание в слот брони.
    fn pick_up_from_ground(&mut self, index: usize) -> PickUp {
        // P1-17: игрок не действует посреди чужой активности -- тот же гейт, что у медикита.
        if self.player_input_locked() {
            return PickUp::Nothing;
        }
        let Some(placement) = self.population_placements.get(index) else {
            return PickUp::Nothing;
        };
        let standing =
            crate::logic::hex::world_to_hex_coords(placement.position[0], placement.position[1]);
        let Some((entry, item)) = self
            .world_drops
            .iter()
            .filter(|(_, ground)| {
                crate::logic::hex::world_to_hex_coords(ground.position[0], ground.position[1])
                    == standing
            })
            .map(|(entry, ground)| (entry, ground.item.clone()))
            .next()
        else {
            return PickUp::Nothing;
        };
        let Some(facts) = crate::logic::slots::facts_for(&item, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body #{index} cannot weigh {item:?} -- no item-table record",
                self.level_name
            );
            return PickUp::Nothing;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.strength.unwrap_or(0),
            // См. doc-комментарий: группа 7 этого поля не читает.
            can_use_scuba: false,
        };
        let group = crate::logic::death::Group::Backpack;
        let refusal = crate::logic::slots::can_take(
            crate::logic::slots::Source::Ground,
            &taker,
            &facts,
            group.code(),
            false,
            self.combat_mode,
        );
        if !refusal.allowed() {
            let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
            eprintln!(
                "kdr level {}: body #{index} refuses {item:?} -- {refusal:?} ({key}) -- sub_527F80",
                self.level_name
            );
            return PickUp::Refused { refusal, key };
        }
        let cost = crate::logic::slots::mp_cost(
            crate::logic::slots::Source::Ground,
            group.code(),
            facts.kind,
            facts.weight,
            facts.equip,
            false,
        );
        let Some(placement) = self.population_placements.get_mut(index) else {
            return PickUp::Nothing;
        };
        // Безусловно, ровно как `sub_518DF0(unit, -cost)`: вне боя гейт выше не кусается, а
        // списание всё равно происходит.
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        let slot = match placement.inventory.insert(group, item.clone()) {
            Ok(slot) => slot,
            Err(full) => {
                eprintln!(
                    "kdr level {}: body #{index} has nowhere to put {item:?}: {full}",
                    self.level_name
                );
                return PickUp::Nothing;
            }
        };
        self.world_drops.take(entry);
        eprintln!(
            "kdr level {}: body #{index} picked up {item:?} into slot {slot} for {cost} MP \
             (weight {:.2} kg) -- sub_5275C0",
            self.level_name, facts.weight
        );
        PickUp::Taken { slot, cost }
    }

    /// M8 блок 3 test/capture seam: `KeyZ` на выбранном бойце ([`Self::pick_up_from_ground`]).
    pub fn debug_pick_up_from_ground(&mut self, index: usize) -> PickUp {
        self.pick_up_from_ground(index)
    }

    /// M11-fix test/capture seam: `KeyH` on the selected body ([`Self::use_medikit`]).
    pub fn debug_use_medikit(
        &mut self,
        index: usize,
    ) -> Option<crate::logic::treatment::Treatment> {
        self.use_medikit(index)
    }

    /// M5.9 test/capture seam: what [`Self::set_stance`] has queued for the renderer and
    /// [`Self::render`] has not yet handed to
    /// [`GpuLevel::set_character_stance_pools_override`] -- `(placement index, that stance's five
    /// clip pools)`. Exists so a headless test can assert that a body which just crouched was given
    /// its `Sit` block's OWN pools (by measuring the queued `walk` pool's root motion and comparing
    /// it against [`PopulationPlacement::crouch_walk_speed`]) without a GPU in the process.
    #[must_use]
    pub fn debug_pending_stance_pools(&self) -> &[(usize, StancePools)] {
        &self.pending_stance_pools
    }

    /// M5.9 test/capture seam: overwrite body `index`'s live movement-point balance
    /// ([`PopulationPlacement::current_mp`]) -- the ONE state a test needs to reach the
    /// `sub_527F40` refusal path deterministically, without walking a body most of the way across a
    /// map first to drain it. A no-op for a body this port tracks no MP for at all
    /// (`current_mp == None`, a vehicle/trader), which must not silently GAIN a balance here.
    pub fn debug_set_current_mp(&mut self, index: usize, mp: i32) {
        if let Some(placement) = self.population_placements.get_mut(index) {
            if placement.current_mp.is_some() {
                placement.current_mp = Some(mp);
            }
        }
    }

    /// M5.8: the move-range budget IN HEXES of whoever the overlay is anchored on -- what the
    /// highlighted zone's width actually is ([`Self::overlay_anchor_budget_hexes`]'s public seam),
    /// so a test can watch it widen when a body starts running instead of inferring it from the
    /// border polygon's vertex count.
    #[must_use]
    pub fn debug_move_budget_hexes(&self) -> u32 {
        self.overlay_anchor_budget_hexes()
    }

    /// Test/capture seam: the per-hex price the walk currently under way was BUILT with
    /// ([`crate::logic::movement::MovingBody::mp_per_hex`], `sub_5AD870`'s snapshot into
    /// `UpdateMPDrv+12`), or `None` when nothing is walking. Exists so a test can tell that snapshot
    /// apart from the body's own live [`crate::logic::movepoints::CharacterMovement::mp_per_hex`],
    /// which [`Self::set_gait`] can change mid-route -- without it, "the price is a snapshot" can
    /// only be asserted as `4 == 4` against a field nothing was able to write.
    #[must_use]
    pub fn debug_active_route_price(&self) -> Option<i32> {
        self.active_movement
            .as_ref()
            .map(|active| active.body.mp_per_hex())
    }

    /// M5.4: the ONE gate every path into [`Self::select`] goes through --
    /// [`Self::handle_tactical_click`]'s `Select`/`Use` arms and [`Self::debug_select`] both call
    /// this instead of each re-checking [`crate::logic::squad::can_select`] by hand (an earlier
    /// revision duplicated that check at both call sites, which is exactly the kind of "two places
    /// agree by convention, not by construction" gap this crate's own doc conventions warn about
    /// elsewhere). Returns whether the selection happened; refuses (and reports why, throttled --
    /// [`Self::refused_selection_diagnostics`]'s own doc) when `index` is out of range or the gate
    /// refuses the body that owns it.
    fn try_select(&mut self, index: usize) -> bool {
        let Some(placement) = self.population_placements.get(index) else {
            return false;
        };
        // M7.6: a corpse is not a soldier. Until this gate existed, a body whose HP had reached
        // zero stayed selectable, kept its move points refilled every turn and could fire -- a live
        // run had a DEAD player kill an enemy on the turn after his own death.
        if self.is_dead(index) {
            if self.refused_selection_diagnostics.insert(index) {
                eprintln!(
                    "kdr level {}: cannot select body #{index} sys_name={:?}: it is dead",
                    self.level_name, placement.sys_name
                );
            }
            return false;
        }
        if !squad::can_select(&placement.team, self.possess_any) {
            if self.refused_selection_diagnostics.insert(index) {
                eprintln!(
                    "kdr level {}: cannot select body #{index} sys_name={:?} (team {:?}); pass \
                     -possess-any or press KeyP to enable the M5.4 debug possession mode",
                    self.level_name, placement.sys_name, placement.team
                );
            }
            return false;
        }
        self.select(index);
        true
    }

    /// M5.4: the single selection setter -- the port's equivalent of `sub_56B0E0`, which the task
    /// brief's own recon establishes is TEAM-AGNOSTIC (does the same work for any body regardless
    /// of team). [`Self::try_select`] is what actually gates on team
    /// ([`crate::logic::squad::can_select`]), matching that same brief's "possession is exactly
    /// removing the two CALL-SITE checks, not a new mechanic in the setter" conclusion -- so this
    /// method itself never checks `possess_any` at all, and is private (only [`Self::try_select`]
    /// and [`Self::cycle_squad_selection`]/[`Self::select_squad_slot`] -- both of which only ever
    /// name an ALREADY-team-`player` body, module doc -- call it directly).
    ///
    /// Also prints the diagnostic line the 2026-08-01 overlapping-characters investigation's own
    /// closing checklist asked for (`sys_name`, `record`, hex index, world position, distance to
    /// the nearest OTHER body) -- to stderr, not an on-screen overlay: this scene has no text
    /// compositing path for a direct-`wgpu` [`GpuScene`] at all (unlike the Canvas-based
    /// [`DiagnosticScene`] below, which draws through a completely different, CPU-raster code
    /// path), and building one only for this one diagnostic was judged out of scope for M5.4 --
    /// see the task report's own "Решения" section for the full reasoning. Gated by
    /// [`Self::selection_diagnostics`] (`true` by default) rather than unconditional: a
    /// `Tab`/`Shift+N` cycle through a squad, or a capture that selects many bodies in a loop,
    /// would otherwise spam one line per selection during perfectly ordinary play, not just the
    /// deliberate investigation this line exists for.
    ///
    /// M5.5a additionally appends this body's OWN [`PopulationPlacement::movement`] snapshot
    /// (`mp_per_hex`/`turn_start_mp`/carried weight/overload) to the same line, per the task
    /// brief's "вывести в ту же диагностику, что уже печатает выделение" instruction. The route
    /// COST to whatever the cursor currently targets is deliberately NOT included here: selecting a
    /// body only moves [`Self::overlay_anchor_hex`] as of THIS call, and [`Self::anchored_overlay`]
    /// is only refreshed by the NEXT [`Self::grid_overlay_layers`] call (typically the following
    /// `render`) -- printing [`Self::cursor_route_cost`] from inside `select` itself would read the
    /// STALE, previous anchor's cached field almost every time. [`Self::cursor_route_cost`] stays
    /// its own public method precisely so a caller that already knows it ran `grid_overlay_layers`
    /// this frame (a future HUD, M5.5b) can read a fresh number instead.
    ///
    /// M5.6 additionally appends WHO this body currently sees ([`Self::visible_bodies`],
    /// `crate::logic::vision`) to the same line -- the task's own "минимально: сообщать, кого видит
    /// выделенное тело" requirement, wired the same way M5.5a's `movement=[...]` field already was:
    /// onto the one diagnostic line this scene has, not a new on-screen HUD (this direct-`wgpu`
    /// scene still has no text compositing path at all -- see this method's own doc above).
    fn select(&mut self, index: usize) {
        self.selected = Some(index);
        if !self.selection_diagnostics {
            return;
        }
        let Some(placement) = self.population_placements.get(index) else {
            return;
        };
        let neighbor = self
            .nearest_neighbor_distance(index)
            .map_or_else(|| "n/a".to_owned(), |distance| format!("{distance:.3}"));
        let movement = placement.movement.as_ref().map_or_else(
            || "n/a".to_owned(),
            |movement| {
                format!(
                    // M5.7: `mp` is the LIVE balance (`PopulationPlacement::current_mp`), printed
                    // FIRST and next to the fresh-turn number it is spent down from -- reading only
                    // `turn_start_mp` here would report a body that has already walked as still
                    // holding a full turn's worth.
                    // M5.8 appends the live gait and whether this body may run at all -- the two
                    // fields `KeyB` writes, so a play-tester can tell "the key did nothing" from
                    // "the veto refused it" without reading the key handler's own line. M5.9 adds
                    // the live stance and whether the body may crouch, for the same reason and for
                    // `KeyC`.
                    "mp={} of turn_start_mp={} mp_per_hex={} weight={:.1}/{:.1} overloaded={} \
                     gait={:?} can_run={} stance={:?} can_crouch={}",
                    placement
                        .current_mp
                        .map_or_else(|| "n/a".to_owned(), |mp| mp.to_string()),
                    movement.turn_start_mp,
                    movement.mp_per_hex,
                    movement.carried_weight,
                    movement.max_weight,
                    movement.overloaded,
                    placement.gait,
                    placement.can_run,
                    placement.stance,
                    placement.can_crouch()
                )
            },
        );
        let sees = self.visible_bodies(index).map_or_else(
            || "n/a".to_owned(),
            |bodies| {
                if bodies.is_empty() {
                    "none".to_owned()
                } else {
                    bodies
                        .iter()
                        .filter_map(|&other| self.population_placements.get(other))
                        .map(|other| format!("{:?}", other.sys_name))
                        .collect::<Vec<_>>()
                        .join(",")
                }
            },
        );
        eprintln!(
            "kdr level {}: selected body #{index} sys_name={:?} record={} team={:?} hex={} \
             pos=({:.3}, {:.3}, {:.3}) nearest_neighbor={neighbor} movement=[{movement}] sees=[{sees}]",
            self.level_name,
            placement.sys_name,
            placement.record,
            placement.team,
            placement.hex,
            placement.position[0],
            placement.position[1],
            placement.position[2],
        );
    }

    /// M5.6: builds a [`vision::Spectator`] for `Self::population_placements[index]`, off its own
    /// load-time [`PopulationPlacement::sight`] snapshot -- `None` when `index` is out of range,
    /// carries no `sight` snapshot at all ([`Section::Traders`], or an unresolved `sys_name`;
    /// [`PopulationPlacement::sight`]'s own doc), or names a [`Section`] this function does not
    /// recognise as a spectator kind (only [`Section::People`]/[`Section::Vehicles`] map to a
    /// [`vision::Spectator`] at all -- matching [`vision::spectator_for`]'s own cases).
    #[must_use]
    fn spectator_of(&self, index: usize) -> Option<vision::Spectator> {
        let placement = self.population_placements.get(index)?;
        let (sight_radius, sight_angle) = placement.sight?;
        let eye_xy = [placement.position[0], placement.position[1]];
        let facing = placement.facing_degrees.to_radians();
        match placement.section {
            Section::People => Some(vision::Spectator::for_person(
                eye_xy,
                facing,
                sight_radius,
                sight_angle,
            )),
            Section::Vehicles => Some(vision::Spectator::for_tech(
                eye_xy,
                facing,
                sight_radius,
                sight_angle,
            )),
            Section::Traders => None,
        }
    }

    /// M5.6: every OTHER [`Self::population_placements`] index the body at `index` can currently
    /// see (`crate::logic::vision::body_visible`) -- this scene's minimal "who does the selected
    /// body see" wiring; there is no live-updating fog/cache behind it (`logic::vision`'s own module
    /// doc: the original has none either), this simply answers fresh every call. `None` when
    /// [`Self::sealed_grid`] is unavailable or [`Self::spectator_of`] returns `None` for `index`.
    ///
    /// M5.6-followup: passes [`Self::world_trace`] through, so this now resolves against the real
    /// triangle geometry (`vision::body_visible`'s own doc) rather than the hex-edge grid walk it
    /// used before -- the grid walk stays available as [`vision::body_visible`]'s own fallback
    /// whenever [`Self::world_trace`] is empty (a level with no `general/basis` at all).
    #[must_use]
    fn visible_bodies(&self, index: usize) -> Option<Vec<usize>> {
        self.visible_bodies_matching(index, |_| true)
    }

    /// [`Self::visible_bodies`] restricted to the targets `keep` accepts, by
    /// [`Self::population_placements`] index. [`Self::visible_targets`]'s own iterator, collected.
    #[must_use]
    fn visible_bodies_matching(
        &self,
        index: usize,
        keep: impl Fn(usize) -> bool,
    ) -> Option<Vec<usize>> {
        Some(self.visible_targets(index, keep)?.collect())
    }

    /// [`Self::visible_bodies_matching`]'s question reduced to a yes/no, **and evaluated lazily**:
    /// stops at the first target that answers `true` instead of tracing every remaining one. The
    /// one caller that only ever asked `!is_empty()` is [`Self::recompute_combat_mode`], which runs
    /// once per turn start and per finished walk over every player-vs-enemy PAIR on the map --
    /// collecting the whole list there paid for a full triangle trace to every hostile body beyond
    /// the first visible one, all of it discarded by the very next expression.
    ///
    /// `false` (not `None`) when there is no grid or no [`Self::spectator_of`] for `index` at all:
    /// a body that cannot look cannot see anybody, which is the only thing a caller of THIS shape
    /// can do with the distinction anyway.
    #[must_use]
    fn sees_any_matching(&self, index: usize, keep: impl Fn(usize) -> bool) -> bool {
        self.visible_targets(index, keep)
            .is_some_and(|mut targets| targets.next().is_some())
    }

    /// The shared body of the two methods above: every OTHER placement `keep` accepts that the body
    /// at `index` can currently see, **as a lazy iterator** -- nothing is traced until it is pulled.
    ///
    /// **`keep` runs BEFORE the trace, and that is the whole point of this method existing.** A
    /// `vision::body_visible` call ends in a triangle-level occlusion trace against
    /// [`Self::world_trace`] -- by a wide margin the most expensive thing on this path -- so a
    /// caller that only cares about SOME of the bodies (`Self::recompute_combat_mode`: only hostile
    /// ones) must say so here rather than filter the answer afterwards. An M5.7 revision did filter
    /// afterwards, paying for a full occlusion trace to every friendly and civilian body on the map
    /// only to discard it.
    #[must_use]
    fn visible_targets<'a>(
        &'a self,
        index: usize,
        keep: impl Fn(usize) -> bool + 'a,
    ) -> Option<impl Iterator<Item = usize> + 'a> {
        let grid = self.sealed_grid.as_ref()?;
        let observer = self.population_placements.get(index)?;
        let spectator = self.spectator_of(index)?;
        let from_hex = observer.hex;
        // M11-fix: the observer's own LIVE stance (`PopulationPlacement::stance`, live since M5.9
        // and written through `Self::set_stance`). This read used to be the literal `false` under a
        // comment saying no live crouch state existed -- which had been untrue since M5.9, and cost
        // a crouching body the `1.8 -> 1.2` eye drop `vision::eye_height` disassembled. The shot
        // path (`Self::fire_between`, `Self::ai_can_fire`) had already been reading the real stance
        // for its muzzle and aim, so this file disagreed with itself about how tall a crouched body
        // is depending on whether it was looking or shooting.
        let observer_eye = [
            observer.position[0],
            observer.position[1],
            vision::eye_height(observer.position[2], observer.stance.is_crouching()),
        ];
        Some(
            self.population_placements
                .iter()
                .enumerate()
                .filter(move |&(other_index, _)| other_index != index && keep(other_index))
                .filter(move |&(_, target)| {
                    vision::body_visible(
                        &spectator,
                        observer_eye,
                        target.position,
                        // The TARGET's own live stance -- `vision::sample_points` puts its upper
                        // sample at the crouched eye height, so a crouching body is harder to see
                        // over a low wall, which is the whole point of the stance.
                        target.stance.is_crouching(),
                        grid,
                        from_hex,
                        target.hex,
                        Some(&self.world_trace),
                    )
                })
                .map(|(other_index, _)| other_index),
        )
    }

    /// M5.7: `sub_5C3D60`'s own question -- **is the player's side currently looking at a hostile
    /// body**, i.e. is combat mode on ([`Self::combat_mode`]'s own doc for what that gates and how
    /// weak the evidence for the flag itself is).
    ///
    /// Reproduced with the machinery this port actually has: for every body of
    /// [`turn::Side::Player`], ask [`Self::visible_bodies`] (`vision::body_visible`, M5.6: sight
    /// cone off the body's own `people.txt` row plus a real triangle-level occlusion trace) whether
    /// it sees any body of [`turn::Side::Enemy`]. Short-circuits on the first pair that answers yes.
    ///
    /// **Three deliberate approximations, none of them silent:**
    /// * *Which bodies count as "hostile"* is [`turn::side_of_team`]`== Some(Side::Enemy)` -- the
    ///   `team` column, this port's only notion of sides at all. The original asks `sub_576A80`
    ///   (entity walk `sub_5205F0`, mask `1792`, side `255`), whose exact predicate recon labels a
    ///   GUESS from context; a real faction-relations table would go here.
    /// * *Only the PLAYER's side does the looking.* The original's own entity walk is not restricted
    ///   that way in any recovered code -- but every consumer of the flag (`sub_557150`'s "the
    ///   player's turn does not pass", the player's own accessibility overlay) is player-facing, and
    ///   `sub_576080` (the entity the question is asked ON BEHALF OF) is by every indication the
    ///   player. Recorded rather than assumed away.
    /// * *When it is recomputed*: at the start of every turn and at the end of every walk this scene
    ///   drives, not continuously. The original subscribes `sub_5C3A80` to a visibility EVENT, so it
    ///   flips the instant a body steps into view -- including MID-walk, where it also refills every
    ///   body's MP (`sub_5C39D0`). This port reproduces neither the mid-walk flip nor that refill;
    ///   see `oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    fn recompute_combat_mode(&self) -> bool {
        let hostile: HashSet<usize> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
            .map(|(index, _)| index)
            .collect();
        if hostile.is_empty() {
            return false;
        }
        self.population_placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| {
                turn::side_of_team(&placement.team) == Some(turn::Side::Player)
            })
            .any(|(index, _)| {
                // The hostile filter is handed DOWN, so only player-vs-enemy pairs are ever traced
                // (`Self::visible_targets`'s own doc on why filtering afterwards is not the same
                // thing), and the trace stops at the FIRST hostile body that is visible
                // (`Self::sees_any_matching`) rather than building a list nothing reads.
                self.sees_any_matching(index, |other| hostile.contains(&other))
            })
    }

    /// M5.7: whether combat mode is currently on ([`Self::combat_mode`]'s own doc) -- for a
    /// test/capture that wants to know which side of `sub_5C3800`'s gate this scene is on.
    #[must_use]
    pub fn combat_mode(&self) -> bool {
        self.combat_mode
    }

    /// M5.7 test/capture seam: PINS [`Self::combat_mode`] to a chosen value, the same "supply the
    /// input explicitly instead of letting the scene derive it" convention
    /// [`Self::set_clock_seconds`] already establishes for the animation clock. The pin sticks:
    /// [`Self::refresh_combat_mode`] honours it instead of asking vision, so a test can drive a
    /// whole turn cycle in a chosen mode. Pass `None` to hand the decision back to vision.
    pub fn debug_pin_combat_mode(&mut self, in_combat: Option<bool>) {
        self.combat_mode_override = in_combat;
        self.refresh_combat_mode();
    }

    /// M5.7: re-derives [`Self::combat_mode`] -- from [`Self::combat_mode_override`] when a
    /// test/capture pinned one, from vision ([`Self::recompute_combat_mode`]) otherwise. Called at
    /// the start of every turn and at the end of every walk this scene drives.
    ///
    /// A flag that actually CHANGED value drops the cached move-range overlay: this port's own
    /// out-of-combat range is unbounded (`Self::overlay_anchor_budget_hexes`), so the highlight's
    /// width depends on the flag even when the anchor has not moved. See
    /// [`Self::grid_overlay_layers`]'s "when `front` is rebuilt" section for the events the ORIGINAL
    /// rebuilds on -- this is the one addition to that list, and it exists because of a port
    /// decision (unbounded out-of-combat range), not because the original does it.
    fn refresh_combat_mode(&mut self) {
        let before = self.combat_mode;
        self.combat_mode = self
            .combat_mode_override
            .unwrap_or_else(|| self.recompute_combat_mode());
        if self.combat_mode != before {
            self.anchored_overlay = None;
            self.grid_overlay_dirty = true;
        }
    }

    /// M7.1: seats the three sides every shipped level registers, in `sub_557150`'s own order --
    /// [`turn::REGISTERED_SIDES`]. The player's own side gets a `turn_ring::HumanPlayer` (it holds
    /// the turn until `Enter` asks), the other two get `turn_ring::ComputerPlayer` stubs.
    fn seat_registered_sides() -> TurnRing {
        let mut ring = TurnRing::new();
        for (slot, side) in turn::REGISTERED_SIDES.into_iter().enumerate() {
            let code = i32::try_from(side.code()).unwrap_or(0);
            if side == turn::Side::Player {
                ring.seat(slot, Box::new(turn_ring::HumanPlayer::new(code)));
            } else {
                ring.seat(slot, Box::new(turn_ring::ComputerPlayer::new(code)));
            }
        }
        ring
    }

    /// M7.1: **one frame of the turn driver** (`sub_557150` via
    /// [`crate::logic::turn_ring::TurnRing::frame`]), plus this scene's own reaction to whatever it
    /// produced. Called from [`GpuScene::tick`] every frame, and once during
    /// [`Self::load`]/[`Self::load_arriving`] for the driver's sentinel frame.
    ///
    /// [`Self::combat_mode`] is recomputed FIRST -- the driver's out-of-combat branch (`sub_5C3800`)
    /// reads it, and the ring takes it inverted, as "out of combat the player keeps the turn".
    ///
    /// ⚠️ **That recompute now runs EVERY FRAME**, where before M7.1 it ran once per turn change,
    /// and it is a full pass over every player-versus-hostile pair. The original does not do this:
    /// `sub_5C3800` reads a CACHED byte that `sub_5C3D60`/`sub_5C3A80` refresh on a visibility
    /// event. Matching that needs a visibility event this port does not raise yet, so the cadence
    /// is a deliberate, temporary divergence rather than an oversight -- and the first place to
    /// look if frame time regresses on a crowded map.
    ///
    /// A [`TurnEvent::Started`] is what carries `sub_530710`'s step 1: the new side's bodies get
    /// their movement points restored ([`Self::begin_side_turn`]). [`TurnEvent::Message`] is the
    /// original's `game_new_*_turn` script call, and this port has no script VM to send it to, so it
    /// is logged and dropped.
    fn pump_turn_ring(&mut self) {
        // M8.3 (`-autoturn`): hand the player's turn straight back, exactly as pressing `N` would.
        //
        // Asked EVERY frame rather than on the `Started` event, because the very first player turn
        // begins during level load -- before `load_debug` has had a chance to set the flag -- and a
        // run started that way would sit on the player's turn forever. Debug seam only; see
        // `Self::autoturn`.
        if self.autoturn && self.current_turn_side() == Some(turn::Side::Player) {
            self.turn_ring.end_turn_current();
        }
        self.refresh_combat_mode();
        // The ring is lifted out of the scene for the duration of the frame because a computer
        // side thinks WITH the scene: `SidePlayer::tick` takes `&mut dyn AiWorld`, and `GameScene`
        // is that world. Nothing inside the driver touches `turn_ring`, so the swap is invisible;
        // it is the borrow checker's price for the original's own arrangement, where the tree
        // reaches the world through globals.
        let mut ring = std::mem::take(&mut self.turn_ring);
        let out_of_combat = !self.combat_mode;
        let events = ring.frame(self, out_of_combat);
        self.turn_ring = ring;
        for event in events {
            match event {
                TurnEvent::Started { side } => match turn::Side::from_code(side) {
                    Some(started) => {
                        // M7.4: `HiddenMovementConfigurator` (`sub_5104A0`) hangs off exactly this
                        // event -- the mask is installed when a side's turn begins, and the
                        // player's own turn installs an empty one.
                        self.camera_mask = if started == turn::Side::Player {
                            hidden_movement::CameraMask::for_player_turn()
                        } else {
                            hidden_movement::CameraMask::for_computer_turn(
                                self.hidden_movement_checkboxes,
                            )
                        };
                        // ⭐ M8 block 9: the SAME event the original hangs the curtain off.
                        // `ComputerPlayer`/`EnemyPlayer`/`CivilianPlayer` receive `{side, 0}` on
                        // their second vtable's slot 1 (`sub_5574D0`) and, when the side is their
                        // own, call `FormMgr::enter_hm` (`sub_550550`); the turn coming back to the
                        // player is `sub_556CA0`/`sub_557090` calling `FormMgr::enter_game`
                        // (`sub_550490`). This port has one listener instead of one per seat, and
                        // dispatches on the side code the ring reports -- the same two cases.
                        if started == turn::Side::Player {
                            self.forms.enter_game(&mut self.screens);
                        } else {
                            self.forms.enter_hm(side, &mut self.screens, &mut self.rng);
                        }
                        self.last_progress_logged = -1.0;
                        self.begin_side_turn(started);
                    }
                    None => eprintln!(
                        "kdr level {}: turn began for unregistered side code {side} -- no bodies \
                         restored",
                        self.level_name
                    ),
                },
                TurnEvent::Ended { side } => {
                    eprintln!(
                        "kdr level {}: turn ended for side code {side} (combat_mode={})",
                        self.level_name, self.combat_mode
                    );
                }
                TurnEvent::Message(message) => {
                    // No script VM exists in this port at all -- `crate::logic::turn_ring`'s own
                    // module doc. The message is surfaced so a divergence in turn order is visible
                    // in a log next to the original's own.
                    eprintln!("kdr level {}: script message {message}", self.level_name);
                }
            }
        }
        // ⭐ M8 block 9, the other half of the wiring: the bar and the three-second re-assert.
        //
        // `FormMgr::set_progress` (`sub_5511D0`) is called by `ComputerPlayer::tick` (`sub_557040`)
        // with `done / total` off the behaviour tree -- which is exactly what
        // [`crate::logic::turn_ring::SidePlayer::progress`] already returns, and the ring has just
        // ticked the current side. `FormMgr::pump` (`sub_54F6E0`) is the once-a-frame form tick;
        // in the original it hangs off the application update, here off the same per-frame call.
        if let Some(progress) = self.turn_ring.current_progress() {
            self.forms.set_progress(progress);
        }
        self.forms.pump(self.clock_seconds, &mut self.screens);
        self.log_turn_progress();
    }

    /// M7.5: the AI turn's completion fraction -- `sub_557040`'s own quotient, which the original
    /// draws as a progress bar (`HMForm`).
    ///
    /// **This port has no overlay over the 3D frame at all**, so it goes to the log. `GameScene`
    /// implements `GpuScene`, whose `render` returns a GPU frame and ignores the `TextRenderer` in
    /// its context; text in this project is drawn into a CPU canvas for a different KIND of scene
    /// entirely. Compositing one over a `GpuFrame` (or adding a wgpu text pass) is a RENDERER task,
    /// not a logic one -- see `HANDOFF.md`.
    ///
    /// Logged on a real change of a tenth, not per frame: a computer turn is hundreds of frames.
    fn log_turn_progress(&mut self) {
        let Some(progress) = self.turn_ring.current_progress() else {
            return;
        };
        if self.turn_ring.current_side_code() == Some(turn_ring::PLAYER_SIDE_CODE) {
            return;
        }
        let step = (progress * 10.0).floor() / 10.0;
        if (step - self.last_progress_logged).abs() < f32::EPSILON {
            return;
        }
        self.last_progress_logged = step;
        eprintln!(
            "kdr level {}: AI turn {:.0}% played out (side code {:?})",
            self.level_name,
            progress * 100.0,
            self.turn_ring.current_side_code(),
        );
    }

    /// M7.4 test/capture seam: choose which categories' moves are WATCHED this level
    /// ([`GameScene::hidden_movement_checkboxes`]). Takes effect on the next turn change, the way
    /// the original's own configurator does -- it hangs off the turn-start event.
    pub fn debug_set_hidden_movement(&mut self, checkboxes: u32) {
        self.hidden_movement_checkboxes = checkboxes;
    }

    /// M7.4: what the hidden-movement matcher sees when it looks at this body.
    ///
    /// The categories are the camera's own, i.e. relative to the PLAYER: a body of
    /// [`turn::Side::Enemy`] is [`hidden_movement::Category::Enemy`], the player's own side is
    /// `Friend`, civilians are `Neutral`. A vehicle takes the crewed/empty arm instead -- and
    /// always the empty one here, because this port models no crews at all (`aiu_in_crew`, recon
    /// debt `sub_56CBF0`).
    #[must_use]
    fn hidden_movement_candidate(&self, body: usize) -> hidden_movement::Candidate {
        let Some(placement) = self.population_placements.get(body) else {
            return hidden_movement::Candidate::Body(hidden_movement::Category::Other(-1));
        };
        if placement.section == Section::Vehicles {
            return hidden_movement::Candidate::Vehicle { crewed: false };
        }
        let category = match turn::side_of_team(&placement.team) {
            Some(turn::Side::Enemy) => hidden_movement::Category::Enemy,
            Some(turn::Side::Player) => hidden_movement::Category::Friend,
            Some(turn::Side::Civilian) => hidden_movement::Category::Neutral,
            None => hidden_movement::Category::Other(-1),
        };
        hidden_movement::Candidate::Body(category)
    }

    /// M7.4: may this body's move be WATCHED, or does it happen off screen?
    #[must_use]
    fn shows_move_of(&self, body: usize) -> bool {
        self.camera_mask.shows(
            hidden_movement::Slot::Move,
            self.hidden_movement_candidate(body),
        )
    }

    /// M8.1: an AI body walks a route. It is walked at NORMAL SPEED whether or not the mask shows
    /// it -- the mask decides only whether the camera follows.
    ///
    /// **This corrects M7.4, whose instant path was an invention.** That revision skipped the whole
    /// walk when the mask hid it, on the reasoning that "no `EntityFocus` is built, the activity
    /// never reports still busy, and the rest of the turn spins out inside one frame". Recon note
    /// `0x52AB50` disproves every step of that: `CameramanImp`'s slot 3 returns `nullptr` when the
    /// mask matcher refuses, the activity is then constructed with `a5 == 0` (recon `0x5BB5D0`,
    /// argument order taken off the disassembler), and the ONLY consequence is that the focus
    /// object's slot 2 is never called. The activity is queued, ticked and reported busy exactly as
    /// before. The original plays a hidden turn out in full; it just does not look at it.
    ///
    /// That invention is also the whole reason a live run showed sixteen patrolling bodies walking
    /// in the log while nothing moved on screen.
    fn start_ai_move(&mut self, body: usize, path: &[usize]) -> bool {
        self.start_move_along(body, path)
    }

    /// M8.3: queue a `RotateActivity` -- turn `body` on the spot to face `target`.
    ///
    /// `thinkAttack` does this instead of shooting whenever the body is not aimed yet
    /// (`sub_59CEB0`: `sub_5B81F0(&v53, this+60, 0x87)` on the `else` of the `AIM_EPSILON` test),
    /// which is why an AI body in the original visibly turns before it fires.
    ///
    /// `false` when there is nothing to turn to (a missing body, or the two standing on the same
    /// spot so no heading can be derived) -- the caller then treats the turn as impossible rather
    /// than queueing an activity that can never finish.
    fn start_ai_turn(&mut self, body: usize, target: usize) -> bool {
        let Some(wanted) = self.facing_from_body_to(body, target) else {
            return false;
        };
        self.queue_rotation(body, wanted, activity::MASK_ROTATE_AIM)
    }

    /// `sub_5AE170`, in full: price the turn with [`movepoints::turn_cost`] (`sub_527830`), then
    /// build the `RotateActivity` around that price (`sub_5ADFC0` -> `sub_5BC980`).
    ///
    /// The order matters and is the original's: the cost is a SNAPSHOT taken against the heading the
    /// body has right now, before a single frame of turning has happened. The activity then spends
    /// that snapshot down ([`ActiveRotation::bill`]) instead of re-pricing the remaining angle every
    /// tick, which is the same "price once, spend the snapshot" shape `UpdateMPDrv` gives a walk
    /// (`crate::logic::movement::MovingBody`'s own doc).
    ///
    /// `mask` is the flag word the caller's `think*` passes to `sub_5AE170`; only bit `0` is read
    /// here, and it is what decides whether this turn is billed at all
    /// ([`ActiveRotation::billing_enabled`]).
    ///
    /// `false` when the body is gone -- there is then nothing to price and nothing to turn.
    fn queue_rotation(&mut self, body: usize, target_facing: f32, mask: u32) -> bool {
        let Some(placement) = self.population_placements.get(body) else {
            return false;
        };
        let billing_mark = placement.facing_degrees.to_radians();
        // `sub_527830` at `sub_5AE170`'s call site. No `unit_inv.txt` means no threshold, so there
        // is no price to charge either -- reported as a free turn rather than an invented one.
        let (mp_reserve, billing_threshold) = match self.unit_inv {
            Some(unit_inv) => (
                i32::try_from(movepoints::turn_cost(
                    billing_mark,
                    target_facing,
                    &unit_inv,
                ))
                .unwrap_or(i32::MAX),
                unit_inv.turn_threshold_radians(),
            ),
            None => (0, 0.0),
        };
        let camera_follows = self.shows_move_of(body);
        if camera_follows {
            self.look_at_shown_activity(body);
        }
        self.active_rotation = Some(ActiveRotation {
            index: body,
            target_facing,
            camera_follows,
            mp_reserve,
            billing_mark,
            billing_threshold,
            billing_enabled: mask & 1 != 0,
        });
        true
    }

    /// The facing `from` would have if it looked at `to`, or `None` when either body is missing or
    /// they occupy the same spot.
    ///
    /// `thinkAttack` computes this with `atan2` and stores it in the node's `+60`; here it goes
    /// through [`crate::logic::facing::facing_from_heading`], the port's ONE conversion from a
    /// world heading into the stored facing convention.
    #[must_use]
    fn facing_from_body_to(&self, from: usize, to: usize) -> Option<f32> {
        let a = self.population_placements.get(from)?.position;
        let b = self.population_placements.get(to)?.position;
        let delta = glam::Vec2::new(b[0] - a[0], b[1] - a[1]);
        if delta.length_squared() <= f32::EPSILON {
            return None;
        }
        Some(facing::facing_from_heading(delta))
    }

    /// Is `body` already turned onto `target` closely enough to shoot?
    ///
    /// The test is the engine's own, quirk included -- see
    /// [`crate::logic::activity::is_turned_onto`]. A body with no derivable heading to its target
    /// counts as aimed, so a degenerate pair cannot deadlock the turn.
    #[must_use]
    fn is_aimed_at(&self, body: usize, target: usize) -> bool {
        let Some(wanted) = self.facing_from_body_to(body, target) else {
            return true;
        };
        let Some(placement) = self.population_placements.get(body) else {
            return true;
        };
        activity::is_turned_onto(placement.facing_degrees.to_radians(), wanted)
    }

    /// M8.5: queue one leg of the look-round sweep -- `thinkLookRound`'s own `RotateActivity`
    /// (`sub_59E110`, mask `0x187`).
    ///
    /// The three legs and their angles are the engine's, read out of the image:
    ///
    /// | leg | target facing | constant |
    /// |---|---|---|
    /// | `0` | current facing + 2pi/3 | `0x69609C` = `2.0943952` |
    /// | `1` | REMEMBERED facing + 4pi/3 | `4.1887903` |
    /// | `2` | the remembered facing itself | -- |
    ///
    /// The origin is captured on leg `0` and kept in [`Self::sweep_origin`] until the sweep ends,
    /// because legs `1` and `2` are measured from where the body STARTED, not from where it is
    /// now -- adding to the live facing each time would walk the body around in a circle instead of
    /// bringing it home.
    ///
    /// `false` when the body is gone.
    fn start_sweep_leg(&mut self, body: usize, leg: u32) -> bool {
        let Some(placement) = self.population_placements.get(body) else {
            self.sweep_origin.remove(&body);
            return false;
        };
        let current = placement.facing_degrees.to_radians();
        let origin = if leg == 0 {
            self.sweep_origin.insert(body, current);
            current
        } else {
            // A missing origin means the sweep started before this body was tracked (a reload, or a
            // node restored mid-sweep): fall back to where it stands rather than refusing the leg.
            *self.sweep_origin.entry(body).or_insert(current)
        };
        let target_facing = match leg {
            0 => activity::normalize_angle(origin + activity::SWEEP_FIRST_LEG),
            1 => activity::normalize_angle(origin + activity::SWEEP_SECOND_LEG),
            _ => activity::normalize_angle(origin),
        };
        if leg >= 2 {
            // Last leg: nothing after this reads the origin.
            self.sweep_origin.remove(&body);
        }
        self.queue_rotation(body, target_facing, activity::MASK_ROTATE_SWEEP)
    }

    /// M8.3: one frame of [`Self::active_rotation`] -- the `RotateActivity`'s own tick
    /// (`sub_5BCBC0`, vtable `0x697F50` slot 1).
    ///
    /// Turning uses the same [`crate::logic::movement::step_turn`] a walk's own turn-in-place leg
    /// does, so an AI body turns at exactly the rate a walking body does. When it lands, the
    /// activity is dropped, which is what frees the node to act on the next frame.
    ///
    /// # The turn is BILLED here (P0-8, 2026-08-08)
    ///
    /// Until this revision a turn cost the body nothing at all: the activity existed, the price
    /// existed ([`movepoints::turn_cost`]), and the two had never been introduced -- that function
    /// had no caller outside its own tests, which is exactly the "written, proven, never wired"
    /// defect `docs/06-spec-driven-porting.md` exists for.
    ///
    /// Both halves of `sub_5BCBC0`'s billing are reproduced, in [`ActiveRotation::bill`]: one point
    /// per threshold crossing while the body swings (the original's `UpdateMPDrv` link,
    /// `sub_5BF9F0`), and the unspent remainder of the reserve on the tick the turn lands
    /// (`sub_5BCB50` with a negated argument). The deduction itself goes through
    /// [`movepoints::spend_mp`] -- the port's ONE deduction seam, which already carries the clamp at
    /// zero and the `sub_5C3800` "MP accounting is off" gate, so no second one is opened here.
    ///
    /// Consequence worth stating out loud: the total a completed turn costs is exactly
    /// [`movepoints::turn_cost`], and the clamp means a body cannot pay more than it has.
    fn advance_active_rotation(&mut self, dt: f32) {
        let Some(rotation) = self.active_rotation.as_ref() else {
            return;
        };
        let index = rotation.index;
        let target_facing = rotation.target_facing;
        let camera_follows = rotation.camera_follows;
        let Some(placement) = self.population_placements.get(index) else {
            // The body left the level mid-turn: the activity has nothing to drive.
            self.active_rotation = None;
            return;
        };
        let current = placement.facing_degrees.to_radians();
        let (next, reached) = movement::step_turn(current, target_facing, dt, DEFAULT_ANISPEED);
        if let Some(placement) = self.population_placements.get_mut(index) {
            placement.facing_degrees = next.to_degrees();
        }
        // `sub_5BCBC0` reads the body's heading back out of the entity and bills against it -- so
        // the angle billed is the one the body ACTUALLY reached this tick, never the target.
        let spent = self
            .active_rotation
            .as_mut()
            .map_or(0, |rotation| rotation.bill(next, reached));
        if spent > 0 {
            let combat_mode = self.combat_mode;
            if let Some(current_mp) = self
                .population_placements
                .get_mut(index)
                .and_then(|placement| placement.current_mp.as_mut())
            {
                *current_mp = movepoints::spend_mp(*current_mp, spent, combat_mode);
            }
            // A smaller budget means a smaller reachable area: the cached move-range overlay was
            // built against the pre-turn balance, exactly as after `Self::set_stance` bills a pose.
            self.invalidate_move_range();
        }
        if reached {
            let (name, left) = self
                .population_placements
                .get(index)
                .map_or(("?", None), |placement| {
                    (placement.sys_name.as_str(), placement.current_mp)
                });
            eprintln!(
                "kdr level {}: TURNED body #{index} {name:?} {:.1} -> {:.1} deg (camera={}, \
                 {spent} MP on this last tick, {left:?} MP left)",
                self.level_name,
                current.to_degrees(),
                next.to_degrees(),
                if camera_follows { "follows" } else { "hidden" },
            );
            self.active_rotation = None;
        }
    }

    /// M5.6/M5.7, now driven by a [`TurnEvent::Started`]: restores the movement points of every body
    /// on the side whose turn just began ([`turn::begin_turn_mp_restore`] -- `sub_530710`'s ONLY
    /// implemented step, `crate::logic::turn`'s own module doc lists the rest as TODO).
    ///
    /// The restore is a real write into a real live balance ([`PopulationPlacement::current_mp`]),
    /// and it is an **assignment**, not an addition -- `sub_51FCC0` stores
    /// `max(0, sub_5165F0(person))` outright, so a body that ended its turn with MP to spare does
    /// NOT start the next one with more than a fresh turn's worth. Unlike the deduction side, the
    /// refill has no combat gate at all (recon note `0x51FCC0`): MP are handed out even out of
    /// combat.
    fn begin_side_turn(&mut self, started: turn::Side) {
        // M7.6: a dead body is not refilled. It kept getting a fresh turn's worth of move points
        // every round before this, which is how a corpse could go on shooting.
        let dead: Vec<bool> = (0..self.population_placements.len())
            .map(|index| self.is_dead(index))
            .collect();
        let bodies = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|&(index, _)| !dead[index])
            .map(|(index, placement)| {
                (
                    index,
                    placement.team.as_str(),
                    placement
                        .movement
                        .as_ref()
                        .map(|movement| movement.turn_start_mp),
                )
            });
        let restored = turn::begin_turn_mp_restore(started, bodies);
        let restored_total: i64 = restored.iter().map(|&(_, mp)| i64::from(mp)).sum();
        // `sub_51FCC0`: an ASSIGNMENT into the live balance (this method's own doc) -- whatever the
        // body had left over is overwritten, never added to.
        for &(index, mp) in &restored {
            if let Some(placement) = self.population_placements.get_mut(index) {
                placement.current_mp = Some(mp);
            }
        }
        // A refilled anchor makes the cached move-range overlay stale (it was built against the
        // pre-refill budget) without moving its hex, so the cache has to be dropped by hand -- see
        // `Self::grid_overlay_layers`'s own "when `front` is rebuilt" section.
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        // M7.6: the LIVING count, so the line stops claiming 21 enemies on a map where several are
        // already dead.
        let side_body_count = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|&(index, placement)| {
                turn::side_of_team(&placement.team) == Some(started) && !dead[index]
            })
            .count();
        // M8.6: one loud banner per turn. A live run's log is hundreds of lines of walks and
        // fractions with nothing separating one turn from the next, and reading it back meant
        // counting `turn begins` by eye.
        self.turn_counter += 1;
        eprintln!(
            "\n================ TURN {:>3}  |  {started:?}  |  {side_body_count} bodies, \
             {} refilled ({restored_total} MP)  |  combat_mode={} ================",
            self.turn_counter,
            restored.len(),
            self.combat_mode,
        );
    }

    /// M7.8: fire the SELECTED body's weapon at whatever body the cursor is over.
    ///
    /// The first thing in this port that spends the combat arithmetic on live bodies:
    /// `attack::resolve_shot` runs the whole chain (mode cost -> move points -> line of fire ->
    /// accuracy -> hit roll -> zone roll -> armour -> resistance -> HP pool), the move points and
    /// the target's health are written back, and the outcome is logged.
    ///
    /// ⚠️ **The key is this port's own.** The original fires from its bottom-panel weapon buttons,
    /// and what binds them is not recovered; a divergence is recorded rather than a guess dressed
    /// up as a finding.
    ///
    /// Returns `false` when nothing was fired at all, with the reason logged: nothing selected, no
    /// body under the cursor, the shooter holding no weapon, or the shot rejected outright.
    fn fire_at_cursor(&mut self) -> bool {
        // P1-17: `EntityShootManager` is reached only through the skipped input branch --
        // [`Self::player_input_locked`]. Note this is the PLAYER's entry; the AI shoots through
        // [`Self::fire_between`], which is the manager's downstream half and stays reachable.
        if self.player_input_locked() {
            return false;
        }
        let Some(shooter_index) = self.selected else {
            eprintln!(
                "kdr level {}: no body selected to fire with",
                self.level_name
            );
            return false;
        };
        let Some(Pick::Body { id, .. }) = self.cursor_pick else {
            eprintln!(
                "kdr level {}: no body under the cursor to fire at",
                self.level_name
            );
            return false;
        };
        self.fire_between(shooter_index, id as usize)
    }

    /// M7.2 / M13 (P1-16): one body ATTACKS another -- **the factory**, `sub_5AE2E0`.
    ///
    /// ⚠️ **This function no longer resolves a shot; it starts one.** Until M13 the whole trigger
    /// pull happened inside this call -- accuracy, every bullet's roll, the damage, the death -- in
    /// a single frame. That is not what the original does, and it is why the 2026-08-09 run had a
    /// body shot dead by nobody visible: with no object left alive across frames, nothing ever asked
    /// the shooter to play its `Shoot`/`Shoot Recoil` clips.
    ///
    /// `sub_5AE2E0` builds a `ShootManager` (loaded with `sub_537FF0`'s round count --
    /// [`shot::rounds_per_pull`]) and a `ShootActivity` (`sub_5BBA80`) and hands the activity over.
    /// Everything after that happens in [`Self::advance_active_shot`], one frame at a time. So this
    /// function keeps exactly the refusals `sub_5B7360` has (`"bad entity"`, `"no weapon or ammo"`,
    /// `"not safe shoot"`), prices the pull once, charges the move points once, and returns.
    ///
    /// The return value is unchanged and so are its callers: `true` means **a shot was started**.
    ///
    /// Split out of [`Self::fire_at_cursor`] so the AI attacks through EXACTLY the same path the
    /// player's own key does ([`crate::logic::ai_turn::AiWorld::fire`]); a second copy of this
    /// would be a second set of rules for the same act.
    ///
    /// M11-fix wave 3: "attacks", not "fires" -- a body holding a GRENADE throws it here instead
    /// ([`Self::throw_between`]), which is the switch `sub_5B6E20` makes on the hands item and the
    /// only way the AI reaches a throw at all.
    fn fire_between(&mut self, shooter_index: usize, target_index: usize) -> bool {
        if target_index == shooter_index {
            eprintln!(
                "kdr level {}: a body cannot fire at itself",
                self.level_name
            );
            return false;
        }
        // M7.6: neither end of a shot may be a corpse. The shooter case is the one a live run
        // caught (a dead body kept firing); the target case keeps a killed body from soaking the
        // rest of a turn's ammunition.
        if self.is_dead(shooter_index) {
            eprintln!(
                "kdr level {}: body {shooter_index} is dead and cannot fire",
                self.level_name
            );
            return false;
        }
        if self.is_dead(target_index) {
            eprintln!(
                "kdr level {}: body {target_index} is already dead",
                self.level_name
            );
            return false;
        }
        let Some(inv) = self.unit_inv else {
            eprintln!(
                "kdr level {}: no unit_inv.txt, no shot arithmetic",
                self.level_name
            );
            return false;
        };
        // M11-fix wave 3 (audit F2): **a body holding a GRENADE throws it instead of shooting.**
        // That branch is the original's own, not a convenience: `sub_5B6E20` -- the one command the
        // AI issues to attack -- reads the hands item once and switches on `sub_4FB390(item)`,
        // `1` taking the shooting path (`sub_528330`, "not safe shoot") and `4` the throwing one
        // (`sub_528670`, "not safe throw"); both ends converge on `sub_5AE600`, which builds either
        // a `ShootActivity` or a `ThrowActivity` out of the SAME command. Putting the switch here
        // rather than at the key is what gives `crate::logic::ai_turn::AiWorld::fire` the throw for
        // free, through exactly the path the original gives it.
        if self
            .population_placements
            .get(shooter_index)
            .is_some_and(|body| carried::grenade_slot(&body.inventory).is_some())
        {
            let Some(aim) = self.body_aim_point(target_index) else {
                return false;
            };
            return self.throw_between(shooter_index, aim);
        }
        // `CameramanImp` slot 7 (`sub_5AE2E0` takes the focus from a DIFFERENT slot than the move
        // path's `sub_5AD870` does). Asked here, before any field borrow, because it reads `&self`
        // as a whole.
        let camera_follows = self.shows_move_of(shooter_index);
        if camera_follows {
            self.look_at_shown_activity(shooter_index);
        }
        let (Some(shooter_body), Some(target_body)) = (
            self.population_placements.get(shooter_index),
            self.population_placements.get(target_index),
        ) else {
            return false;
        };
        // M9.7: one weapon lookup for both kinds of body -- `Self::body_weapon`.
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body {shooter_index} holds no weapon",
                self.level_name
            );
            return false;
        };
        let Some(health) = target_body.health else {
            eprintln!(
                "kdr level {}: body {target_index} has no HP pool to shoot at",
                self.level_name
            );
            return false;
        };
        // M11-fix (audit F4): the magazine. `armed_slot` is `None` for a vehicle -- its gun is a
        // `tech.txt` row, not an inventory item, and the original's own `AmmoDec` visitor reaches
        // the magazine THROUGH the held item, so a body with no held item is not charged a round.
        let (weapon_slot, loaded) =
            match carried::armed_slot(&shooter_body.inventory, &self.item_tables) {
                Some((slot, rounds)) => (Some(slot), rounds),
                None => (None, None),
            };
        if !shot::has_rounds(loaded) {
            // A plain refusal, and deliberately NOT a reload: `sub_528330` answers error code `1`
            // (`aiu_no_ammo`, «Магазин пуст») and nothing on the fire path ever reaches
            // `sub_568A90` -- see `shot::has_rounds`'s own doc. The reload is a separate action,
            // `Self::reload_body` on `KeyL`.
            eprintln!(
                "kdr level {}: body {shooter_index}'s weapon is empty (aiu_no_ammo) -- reload it \
                 with `L`; the original does not reload on a dry trigger either",
                self.level_name
            );
            return false;
        }
        // M11-fix (audit F4): the mode this body is on, not the literal `Aimed` two call sites used
        // to pass -- `PopulationPlacement::fire_mode`'s own doc.
        let fire_mode = shooter_body.fire_mode;
        // `sub_537FF0(weapon, mode)` -- `mgr+68`, the ONLY thing that decides how many bullets this
        // pull sends, and therefore how many passes of state 13 the activity makes.
        let rounds_spent = shot::rounds_per_pull(weapon, fire_mode, loaded);
        // M11-fix: resolved HERE, off the shipped tables, and owned -- `items::hit_effect_at_impact`
        // for which of the two sources answers.
        let hit_effect =
            crate::logic::items::hit_effect_at_impact(&shooter_body.tech_hit_effect, ammo)
                .to_owned();
        // `autoshot_sound` is a separate shipped column, not the same file under another name.
        let shot_sound = match fire_mode {
            accuracy::FireMode::Autoshot => weapon.autoshot_sound.clone(),
            accuracy::FireMode::Aimed | accuracy::FireMode::Snapshot => weapon.shot_sound.clone(),
        };
        // `sub_546900(shooter, this+4)`: the cell the shot is fired FROM, remembered now and walked
        // back to in state `1`.
        let home = [shooter_body.position[0], shooter_body.position[1]];
        let mp_at_pull = shooter_body.current_mp.unwrap_or(0);
        // Muzzle and aim both sit at eye height, the same point vision already traces between --
        // this port has no barrel bone wired up, and `shot_bone` is an open recon debt.
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let aim = Vec3::new(
            target_body.position[0],
            target_body.position[1],
            vision::eye_height(
                target_body.position[2],
                target_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.accuracy.unwrap_or(0.0),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: mp_at_pull,
        };
        let armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
        // M11-fix: computed, not hardcoded -- `Self::shot_from_rear`.
        let from_rear = Self::shot_from_rear(target_body.facing_degrees, muzzle, aim);
        let target = attack::Target {
            aim,
            armor,
            from_rear,
            resistances: target_body.resistances,
            health,
        };
        // Every OTHER body is a potential blocker on the line -- the shooter and the target
        // themselves must be excluded, which is `shot::line_of_fire`'s own contract.
        let bystanders: Vec<BodyCandidate> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|&(index, _)| index != shooter_index && index != target_index)
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect();
        // ⭐ **ZERO rounds on purpose.** `attack::resolve_pull` runs every gate a pull has (the
        // mode's price, the move points, the line of fire) and the accuracy formula BEFORE its
        // per-bullet loop, and with a count of zero that loop does not execute -- so the factory
        // refuses exactly where `sub_5B7360` refuses and, crucially, **draws nothing from the
        // PRNG**. The bullets are drawn one at a time, later, in state 13.
        let priced = attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            fire_mode,
            0,
            // Both falloff terms are unresolved in recon (`accuracy::ShotInputs::falloff` and
            // `damage::after_falloff`), so the neutral values are passed deliberately rather than
            // a guessed column being wired in silently.
            1.0,
            0.0,
            SHOT_CONE_ANGLE_DEGREES,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
        );
        let pull = match priced {
            Err(rejected) => {
                eprintln!(
                    "kdr level {}: shot {shooter_index} -> {target_index} rejected: {rejected:?}",
                    self.level_name
                );
                return false;
            }
            Ok(pull) => pull,
        };
        // M11-fix: what the resolver was told, kept for the test/capture seam --
        // `Self::last_shot_from_rear`'s own doc. Written at the PULL, because that is where the
        // original computes it once for the whole burst.
        self.last_shot_from_rear = Some(from_rear);
        // The price, once for the pull. `shot::mp_cost` prices the MODE, not the round.
        if let Some(body) = self.population_placements.get_mut(shooter_index) {
            body.current_mp = body.current_mp.map(|mp| mp - pull.mp_spent);
        }
        let (shooter_name, target_name) = (
            self.population_placements
                .get(shooter_index)
                .map_or(String::new(), |body| {
                    format!("{}/{}", body.sys_name, body.subteam)
                }),
            self.population_placements
                .get(target_index)
                .map_or(String::new(), |body| {
                    format!("{}/{}", body.sys_name, body.subteam)
                }),
        );
        eprintln!(
            "kdr level {}: SHOOT {shooter_index} ({shooter_name}) -> {target_index} \
             ({target_name}): {rounds_spent} round(s) of {fire_mode:?} at {:.1} units, acc {}%, \
             {} MP (camera={})",
            self.level_name,
            pull.distance,
            pull.accuracy_percent,
            pull.mp_spent,
            if camera_follows { "follows" } else { "hidden" },
        );
        // `sub_5BBA80`: state 5, deadline 0, the manager loaded. Replacing whatever was in the slot
        // is what the state bodies do (`crate::logic::activity::ActivitySlot::queue`).
        self.active_shot = Some(ActiveShot {
            activity: shoot_activity::ShootActivity::new(shooter_index, target_index, rounds_spent),
            weapon_slot,
            fire_mode,
            mp_at_pull,
            home,
            hit_effect,
            shot_sound,
            camera_follows,
        });
        // A smaller budget means a smaller reachable area.
        self.invalidate_move_range();
        true
    }

    /// P1-18: one body fires at a POINT -- **`sub_5B71F0`**, the engine's other shot factory.
    ///
    /// Same factory (`sub_5AE2E0`), same activity, same manager, same burst; the mask is
    /// [`shoot_activity::MASK_SHOOT_POINT`] and the target descriptor is built from **the shooter's
    /// own entity id**, which is the whole of the difference and is proved on the bytes in
    /// [`crate::logic::shoot_activity`]'s module doc. So this is [`Self::fire_between`] with the
    /// target half deleted rather than replaced: nothing is aimed at, nothing is damaged, and the
    /// point survives only as the argument of the two gates the original runs it through.
    ///
    /// The gates, in the original's own order:
    ///
    /// * `sub_4714D0` -- "no weapon or ammo". Both halves: a weapon at all, and rounds in it.
    /// * `sub_5283B0` -- can this body reach the point? **Not reproduced**: the engine asks a
    ///   `PassFieldCalcer` this port has no equivalent of. It is the permissive direction and the
    ///   one caller aims 1.7 units from its own feet, so the branch could not fire anyway.
    /// * `sub_5B5D60(shooter, nullptr, point)` -- "not safe shoot", the line of fire, reproduced
    ///   with [`shot::line_of_fire`] against every other body.
    /// * the mode's price and the budget, `attack::resolve_pull`'s own steps 1 and 2, run by hand
    ///   because there is no [`attack::Target`] to build and therefore no pull to resolve.
    ///
    /// Wired from [`Self::bot_repair_shot`], which is
    /// [`crate::logic::ai_bot::BotWorld::shoot_above_self`] -- the ONE caller `sub_5B71F0` has in
    /// the whole engine.
    fn shoot_at_point(&mut self, shooter_index: usize, aim: [f32; 3]) -> bool {
        if self.is_dead(shooter_index) {
            eprintln!(
                "kdr level {}: body {shooter_index} is dead and cannot fire",
                self.level_name
            );
            return false;
        }
        // `CameramanImp` slot 7, asked before any field borrow -- as in `Self::fire_between`.
        let camera_follows = self.shows_move_of(shooter_index);
        if camera_follows {
            self.look_at_shown_activity(shooter_index);
        }
        let Some(shooter_body) = self.population_placements.get(shooter_index) else {
            // `"bad entity"` (`0x697B94`).
            return false;
        };
        // `sub_5B23E0` + `sub_4714D0`: `"no weapon or ammo"` (`0x697BB8`). A repair bot is a
        // `tech.txt` vehicle, so this resolves through `tech_weapon` -- `repair_bot`'s row carries
        // `weapons/hcyber` and `24,energy`, which is why the branch is reachable in shipped data at
        // all.
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body {shooter_index} holds no weapon (no weapon or ammo)",
                self.level_name
            );
            return false;
        };
        let (weapon_slot, loaded) =
            match carried::armed_slot(&shooter_body.inventory, &self.item_tables) {
                Some((slot, rounds)) => (Some(slot), rounds),
                None => (None, None),
            };
        if !shot::has_rounds(loaded) {
            eprintln!(
                "kdr level {}: body {shooter_index}'s weapon is empty (no weapon or ammo)",
                self.level_name
            );
            return false;
        }
        let fire_mode = shooter_body.fire_mode;
        // `sub_537FF0(weapon, mode)` -- `mgr+68`, one pass of state 13 per round.
        let rounds_spent = shot::rounds_per_pull(weapon, fire_mode, loaded);
        let hit_effect =
            crate::logic::items::hit_effect_at_impact(&shooter_body.tech_hit_effect, ammo)
                .to_owned();
        let shot_sound = match fire_mode {
            accuracy::FireMode::Autoshot => weapon.autoshot_sound.clone(),
            accuracy::FireMode::Aimed | accuracy::FireMode::Snapshot => weapon.shot_sound.clone(),
        };
        let home = [shooter_body.position[0], shooter_body.position[1]];
        let mp_at_pull = shooter_body.current_mp.unwrap_or(0);
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        // `attack::resolve_pull` steps 1 and 2, by hand: `shot::mp_cost` prices the MODE.
        let Some(needed) = shot::mp_cost(weapon, fire_mode) else {
            eprintln!(
                "kdr level {}: body {shooter_index} cannot fire in {fire_mode:?}",
                self.level_name
            );
            return false;
        };
        if needed > mp_at_pull {
            eprintln!(
                "kdr level {}: body {shooter_index} has {mp_at_pull} MP, needs {needed}",
                self.level_name
            );
            return false;
        }
        // `sub_5B5D60(shooter, nullptr, point)` -- "not safe shoot" (`0x697BB8`). The shooter is the
        // only body excluded, because unlike `Self::fire_between` there is no target to exclude as
        // well: any body on the line really would be shot at.
        let bystanders: Vec<BodyCandidate> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|&(index, _)| index != shooter_index)
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect();
        let lof = shot::line_of_fire(
            muzzle,
            Vec3::new(aim[0], aim[1], aim[2]),
            Some(&self.world_trace),
            &bystanders,
        );
        if !matches!(lof, shot::LineOfFire::Clear { .. }) {
            eprintln!(
                "kdr level {}: shot {shooter_index} -> point blocked: {lof:?} (not safe shoot)",
                self.level_name
            );
            return false;
        }
        if let Some(body) = self.population_placements.get_mut(shooter_index) {
            body.current_mp = body.current_mp.map(|mp| mp - needed);
        }
        eprintln!(
            "kdr level {}: SHOOT {shooter_index} -> point [{:.1}, {:.1}, {:.1}]: {rounds_spent} \
             round(s) of {fire_mode:?}, {needed} MP (camera={})",
            self.level_name,
            aim[0],
            aim[1],
            aim[2],
            if camera_follows { "follows" } else { "hidden" },
        );
        self.active_shot = Some(ActiveShot {
            activity: shoot_activity::ShootActivity::new_at_point(shooter_index, aim, rounds_spent),
            weapon_slot,
            fire_mode,
            mp_at_pull,
            home,
            hit_effect,
            shot_sound,
            camera_follows,
        });
        self.invalidate_move_range();
        true
    }

    /// M13 (P1-16): one frame of [`Self::active_shot`] -- `sub_5BBE30`, slot 1 of vtable `0x697ED4`.
    ///
    /// The machine itself is [`crate::logic::shoot_activity::ShootActivity`]; this is the half that
    /// needs a level. It answers the three questions the original's visitor asks the entity, ticks,
    /// and then carries out whatever the tick ordered:
    ///
    /// * [`ShootOrder::Turn`] -- `sub_547870`, the swing onto the target, on the same
    ///   [`crate::logic::movement::step_turn`] a walk's turn-in-place leg uses;
    /// * [`ShootOrder::Play`] -- `GraphEntity` slot 6, i.e. **the animation**. The anim code becomes
    ///   a `species/*.txt` row through
    ///   [`crate::logic::shoot_activity::anim_action`] and is pushed at the renderer; the clip's own
    ///   length becomes the activity's next deadline, which is what spreads the shot over frames;
    /// * [`ShootOrder::FireOne`] -- `sub_5BA800`, one bullet resolved and put in the air;
    /// * [`ShootOrder::GoHome`] -- `sub_5475E0`, which this port has nothing to do about (see below).
    ///
    /// Then every bullet whose arrival time the clock has passed is applied
    /// ([`Self::apply_bullet_arrival`]) -- `sub_5BA6B0` -> `sub_5BA080`.
    ///
    /// ⚠️ **`GoHome` is a no-op here and that is a divergence, recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`.** In the original the shot can leave the body off its firing
    /// cell and state `1` walks it back; nothing in this port moves a body during a shot, so it is
    /// already home and state `1` lasts exactly one frame -- which is also what the original does
    /// when the body never left.
    fn advance_active_shot(&mut self, dt: f32) {
        let Some((shooter, target)) = self
            .active_shot
            .as_ref()
            .map(|shot| (shot.activity.shooter, shot.activity.target))
        else {
            return;
        };
        // `sub_547630` / `sub_546BE0`, answered off this port's own bodies.
        //
        // ⚠️ A POINT shot answers them without asking. `sub_5B71F0` builds its descriptor from the
        // SHOOTER's own entity id (`0x5b72f0 push esi`), so state `5` computes `atan2` of a body
        // minus itself -- the degenerate case `facing_from_body_to` already reports as `None` and
        // `is_turned_onto` already treats as "aimed". Feeding the POINT in here instead would make
        // the bot swing round to face its own feet, which is a turn the engine never orders.
        let (heading_to_target, turned_onto_target) = match target {
            ShootTarget::Body(index) => (
                self.facing_from_body_to(shooter, index),
                self.is_aimed_at(shooter, index),
            ),
            ShootTarget::Point(_) => (None, true),
        };
        let home = self
            .active_shot
            .as_ref()
            .map_or([0.0, 0.0], |shot| shot.home);
        let at_home = self
            .population_placements
            .get(shooter)
            .is_none_or(|placement| {
                let dx = placement.position[0] - home[0];
                let dy = placement.position[1] - home[1];
                dx * dx + dy * dy
                    < shoot_activity::RETURN_TOLERANCE * shoot_activity::RETURN_TOLERANCE
            });
        let clock = self.clock_seconds;
        let Some(mut shot) = self.active_shot.take() else {
            return;
        };
        shot.activity.set_frame(shoot_activity::ShootFrame {
            clock,
            dt,
            heading_to_target,
            turned_onto_target,
            at_home,
        });
        let busy = shot.activity.tick();
        for order in shot.activity.take_orders() {
            match order {
                ShootOrder::Turn { facing } => {
                    if let Some(placement) = self.population_placements.get(shooter) {
                        let current = placement.facing_degrees.to_radians();
                        let (next, _) = movement::step_turn(current, facing, dt, DEFAULT_ANISPEED);
                        if let Some(placement) = self.population_placements.get_mut(shooter) {
                            placement.facing_degrees = next.to_degrees();
                        }
                    }
                }
                ShootOrder::Play {
                    code,
                    sets_deadline,
                } => {
                    // A code with no row (`sub_545CF0`'s `fldz` default) plays nothing and, in the
                    // original, hands back `0.0` -- which as a deadline means "act again at once".
                    let Some(action) = shoot_activity::anim_action(code) else {
                        if sets_deadline {
                            shot.activity.set_deadline(0.0);
                        }
                        continue;
                    };
                    self.pending_shot_action = Some((shooter, action));
                    if sets_deadline {
                        shot.activity
                            .set_deadline(clock + self.anim_seconds(shooter, action));
                    }
                }
                ShootOrder::FireOne => self.fire_one_bullet(&mut shot, clock),
                // `sub_5475E0(entity, remembered cell)` -- see this method's own doc.
                ShootOrder::GoHome => {}
            }
        }
        let hit_effect = shot.hit_effect.clone();
        for hit in shot.activity.take_arrivals() {
            self.apply_bullet_arrival(shooter, hit, &hit_effect);
        }
        if busy {
            self.active_shot = Some(shot);
            return;
        }
        eprintln!(
            "kdr level {}: SHOT DONE {shooter} -> {target:?} (camera={}, {} fired)",
            self.level_name,
            if shot.camera_follows {
                "follows"
            } else {
                "hidden"
            },
            if shot.activity.has_fired() {
                "something was"
            } else {
                "nothing"
            },
        );
        // The move-range overlay was priced against the pre-shot budget.
        self.invalidate_move_range();
    }

    /// M13 (P1-16): `sub_5BA800` -- ONE bullet leaves the barrel.
    ///
    /// Everything the outcome depends on is decided HERE, at the pull of the trigger: the trace, the
    /// accuracy roll, the zone roll and the damage block, all through
    /// [`attack::resolve_pull`] with a count of exactly one. Only the APPLICATION waits
    /// ([`Self::apply_bullet_arrival`]).
    ///
    /// The move-point budget handed to the resolver is [`ActiveShot::mp_at_pull`], the balance the
    /// pull was priced against -- see that field's own doc for why the live (already debited)
    /// balance would refuse the second round of a burst.
    ///
    /// ⚠️ **The arrival time is the clock itself, and that is a recorded divergence.** The original
    /// asks `EffectPlayer` slot 3 for it (`rec[19] = slot3(from, to)`); which effect player and what
    /// speed is UNRESOLVED. Rather than invent a bullet velocity this takes the original's OWN other
    /// branch -- `if (sub_4037C0() == 0) *((_DWORD *)rec + 19) = dword_70D960;`, the one it uses when
    /// effects are off -- so the bullet lands on the frame after it is fired.
    fn fire_one_bullet(&mut self, shot: &mut ActiveShot, clock: f32) {
        let shooter_index = shot.activity.shooter;
        let target_index = match shot.activity.target {
            ShootTarget::Body(index) => index,
            // `sub_5B71F0`'s record names no target entity -- see [`Self::fire_one_bullet_at_point`].
            ShootTarget::Point(point) => {
                self.fire_one_bullet_at_point(shot, clock, point);
                return;
            }
        };
        let Some(inv) = self.unit_inv else {
            return;
        };
        let (Some(shooter_body), Some(target_body)) = (
            self.population_placements.get(shooter_index),
            self.population_placements.get(target_index),
        ) else {
            return;
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            return;
        };
        let Some(health) = target_body.health else {
            return;
        };
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let aim = Vec3::new(
            target_body.position[0],
            target_body.position[1],
            vision::eye_height(
                target_body.position[2],
                target_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.accuracy.unwrap_or(0.0),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shot.mp_at_pull,
        };
        let armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
        let from_rear = Self::shot_from_rear(target_body.facing_degrees, muzzle, aim);
        let target = attack::Target {
            aim,
            armor,
            from_rear,
            resistances: target_body.resistances,
            health,
        };
        let bystanders: Vec<BodyCandidate> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|&(index, _)| index != shooter_index && index != target_index)
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect();
        let resolved = attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            shot.fire_mode,
            1,
            1.0,
            0.0,
            SHOT_CONE_ANGLE_DEGREES,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
        );
        let bullet = match resolved {
            Err(rejected) => {
                eprintln!(
                    "kdr level {}: bullet {shooter_index} -> {target_index} not fired: \
                     {rejected:?}",
                    self.level_name
                );
                return;
            }
            Ok(pull) => match pull.bullets.first().copied() {
                Some(bullet) => bullet,
                None => return,
            },
        };
        // The gun's own shot sound, played AT the muzzle in the 3-D one-shot group -- `sub_5BA440`,
        // the `EffectPlayer` slot 2 call `sub_5BA230` makes on the FIRST pass. One per bullet, which
        // is where the original puts it.
        if !shot.shot_sound.is_empty() {
            let variant = sound::variant_path(&shot.shot_sound);
            self.sound
                .emit_at(sound::GROUP_ONETIME, &variant, muzzle.into());
        }
        // `ShootManagerDetails::AmmoDec`, once per `sub_5BA800` -- so a burst debits exactly as many
        // rounds as it resolves bullets, by construction rather than by two numbers agreeing.
        if let Some(slot) = shot.weapon_slot {
            if let Some(body) = self.population_placements.get_mut(shooter_index) {
                carried::spend_rounds(&mut body.inventory, slot, 1);
            }
        }
        shot.activity.push_bullet(shoot_activity::PendingHit {
            arrive_at: clock,
            target: Some(target_index),
            outcome: bullet,
        });
    }

    /// P1-18: `sub_5BA800` for a POINT shot -- the same call, on a record that names no target.
    ///
    /// `sub_5BA800` does not branch on the descriptor at all: it decrements `mgr+68`, copies the aim
    /// structure (`sub_5B9AA0`), hands it to `sub_5BA230` (which traces, fills the 92-byte record
    /// and pushes it onto the in-flight list) and then runs `ShootManagerDetails::AmmoDec` unless
    /// `mgr+104` is set -- and `0x10085` does not carry `0x40000`, so **a point shot spends its
    /// rounds like any other**. All of that is reproduced here.
    ///
    /// What is NOT reproduced is the outcome. `sub_5BA230` writes a code into `rec+80` and
    /// `sub_5BA080` switches on it across six arms, each calling a slot of the singleton
    /// `sub_5228E0()` **with the target entity**; there is no target entity here, and which of the
    /// six codes a trace that ends inside the shooter's own cell produces is UNRESOLVED. So this
    /// port puts a bullet in the air with an outcome that hits nothing and, at arrival, applies
    /// nothing. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// ⚠️ **No draw is taken from the generator either.** The original rolls (`sub_5BDF90` is inside
    /// the trace), so a port that consumed a draw here and one that does not are both wrong; not
    /// drawing is the one of the two that cannot silently shift every LATER shot's roll by a
    /// fabricated amount.
    fn fire_one_bullet_at_point(&mut self, shot: &mut ActiveShot, clock: f32, point: [f32; 3]) {
        let shooter_index = shot.activity.shooter;
        let Some(muzzle) = self.body_aim_point(shooter_index) else {
            return;
        };
        // `sub_5BA440` -- the `EffectPlayer` slot 2 call `sub_5BA230` makes on the first pass. It is
        // upstream of the outcome, so it plays for a point shot exactly as it does for any other,
        // and it is the thing that makes a repair bot AUDIBLE.
        if !shot.shot_sound.is_empty() {
            let variant = sound::variant_path(&shot.shot_sound);
            self.sound.emit_at(sound::GROUP_ONETIME, &variant, muzzle);
        }
        if let Some(slot) = shot.weapon_slot {
            if let Some(body) = self.population_placements.get_mut(shooter_index) {
                carried::spend_rounds(&mut body.inventory, slot, 1);
            }
        }
        eprintln!(
            "kdr level {}: bullet {shooter_index} -> point [{:.1}, {:.1}, {:.1}] (no target \
             entity: sub_5B71F0's descriptor names the shooter)",
            self.level_name, point[0], point[1], point[2],
        );
        shot.activity.push_bullet(shoot_activity::PendingHit {
            arrive_at: clock,
            target: None,
            outcome: attack::BulletResolved {
                roll: None,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            },
        });
    }

    /// M13 (P1-16): `sub_5BA080` -- one bullet's already-decided outcome finally lands.
    ///
    /// This is the second half of what used to be [`Self::fire_between`]'s tail, per bullet and one
    /// frame (at least) later: the HP pool, the stat penalty, the panic roll, the impact effect and
    /// its sound, the "в меня стреляли" alert, and the retirement of a body that died.
    ///
    /// A target that is ALREADY dead when the bullet lands is skipped: `sub_5BA6B0` re-traces a
    /// record whose target has left the registry, and the closest this port has to "left the
    /// registry" is [`Self::retire_dead_body`] having run.
    fn apply_bullet_arrival(
        &mut self,
        shooter: usize,
        hit: shoot_activity::PendingHit,
        effect: &str,
    ) {
        // P1-18: a record with no target entity -- `sub_5B71F0`'s. `sub_5BA6B0` still walks it off
        // the list on the frame the clock passes its arrival, which is all that happens here: every
        // arm of `sub_5BA080`'s switch takes the target as its first argument.
        let Some(target_index) = hit.target else {
            return;
        };
        let Some(inv) = self.unit_inv else {
            return;
        };
        if self.is_dead(target_index) {
            return;
        }
        let Some(health) = self
            .population_placements
            .get(target_index)
            .and_then(|body| body.health)
        else {
            return;
        };
        let bullet = hit.outcome;
        let lost = bullet.damage.map_or(0, |block| block.health_lost);
        let mut after = health;
        after.apply_delta(-lost);
        let died = after.is_dead();
        if let Some(body) = self.population_placements.get_mut(target_index) {
            // M11-fix (audit F3): the stat penalty moves with EVERY health change -- `sub_526B50`.
            body.stat_penalties
                .after_health_change(after.current - health.current, after);
            body.health = Some(after);
        }
        let damage_note = bullet.damage.map_or(String::new(), |block| {
            let slots: Vec<String> = block
                .slots
                .iter()
                .map(|slot| format!("{:?}({})", slot.damage_type, slot.scaled))
                .collect();
            format!(", dmg [{} -> hp -{}]", slots.join(" + "), block.health_lost)
        });
        eprintln!(
            "kdr level {}: HIT {shooter} -> {target_index}: {}{damage_note}, zone {:?}, \
             hp {} -> {}{}",
            self.level_name,
            if bullet.hit { "landed" } else { "missed" },
            bullet.zone,
            health.current,
            after.current,
            if died { ", DEAD" } else { "" },
        );
        if bullet.hit {
            // M7.3: being shot is what makes a body panic here.
            if !died {
                self.roll_panic(target_index);
            }
            if let Some(impact) = self
                .population_placements
                .get(target_index)
                .map(|placement| placement.position)
            {
                self.play_effect_sound(effect, impact);
                // M11: "в меня стреляли" -- `sub_5A44A0`, which fires on a DAMAGE event and so
                // needs the bullet to have landed. A killing shot still alerts the neighbours.
                self.note_shot_landed(shooter, impact, Some(target_index));
                // M12 (P1-12): ...and event `5` of `CivilianNode`'s observer, a DIFFERENT event
                // with a different reach (`sub_598AB0` only ever fires for the body that was hit).
                self.note_civilian_hit(shooter, target_index);
            }
        }
        if died {
            // M11-fix (audit F7): the entity bit `sub_584D60` sets when ONE event takes
            // `explosion_damage_base` points or more -- per BULLET, because the original's bit is
            // set by one damage EVENT clearing the threshold.
            let torn_apart = bullet
                .damage
                .is_some_and(|block| damage::tears_the_body_apart(block.total, &inv));
            self.retire_dead_body(target_index, torn_apart);
        }
    }

    /// M13 (P1-16): how long the clip a body would play for `action` runs, in the CLOCK's own
    /// seconds -- the number `GraphEntity` slot 6 hands back as an absolute deadline.
    ///
    /// ⚠️ **The port measures the FIRST clip of the cell; the renderer picks a random one.** That is
    /// the same "any clip in the pool is an equally valid sample" rule
    /// [`PopulationPlacement::walk_speed`] already runs on, and it is recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`: the original returns the length of the clip it actually
    /// started, because in it the animation and the timer are one call.
    ///
    /// The `/ DEFAULT_ANISPEED` converts the clip's own (already anispeed-scaled) duration back into
    /// the unscaled seconds the level clock counts -- exactly the inverse of
    /// `crate::level::skin_pass::Instance::update`'s `raw_time` computation.
    ///
    /// `0.0` for a body with no resolved pools at all, which as a deadline means "act again on the
    /// next frame" -- the original's own answer when nothing plays (`sub_545CF0`'s `fldz`).
    fn anim_seconds(&self, body: usize, action: Action) -> f32 {
        let Some(Some(pools)) = self.stance_pools.get(body) else {
            return 0.0;
        };
        let crouching = self
            .population_placements
            .get(body)
            .is_some_and(|placement| placement.stance == movepoints::Stance::Crouch);
        let block = if crouching {
            &pools.crouch
        } else {
            &pools.stand
        };
        let pool = match action {
            Action::Shoot => &block.shoot,
            Action::ShootRecoil => &block.shoot_recoil,
            Action::Walk => &block.walk,
            Action::Run => &block.run,
            Action::Turn => &block.turn,
            Action::Lazy => &block.lazy,
            // Every other row falls back to `Stay`, which is exactly what
            // `crate::level::skin_pass::Instance::pool_for` will do with it.
            _ => &block.stay,
        };
        let pool = if pool.is_empty() { &block.stay } else { pool };
        pool.first()
            .map_or(0.0, |clip| clip.duration() / DEFAULT_ANISPEED)
    }

    /// M13 (P1-16): consumes [`Self::pending_shot_action`] -- `Some((index, action))` for exactly
    /// one frame each time the shooting activity asked for a clip, `None` otherwise.
    ///
    /// The same one-shot push [`Self::take_stopped_movement_action`] is, feeding the same
    /// `crate::level::gpu::GpuLevel::set_character_action_override`. **This is the line the user's
    /// symptom hangs on:** without it a firing body plays its idle pool and the player cannot tell
    /// who shot.
    pub fn take_shot_action(&mut self) -> Option<(usize, Action)> {
        self.pending_shot_action.take()
    }

    /// M13 (P1-16) test/capture seam: run [`Self::active_shot`] to completion right now, jumping the
    /// level clock forward to each animation deadline instead of waiting for real frames.
    ///
    /// A headless test has no frame loop, and the whole point of this milestone is that a shot no
    /// longer finishes inside [`Self::fire_between`]. Bounded rather than `while`, so a machine that
    /// somehow cannot finish fails the test instead of hanging it.
    ///
    /// Returns **every clip request the shot made**, in order -- the same
    /// `(index, action)` pairs [`Self::take_shot_action`] hands the renderer frame by frame. That is
    /// the only way a test without a window can see the thing this whole milestone exists for.
    pub fn debug_finish_shot(&mut self) -> Vec<(usize, Action)> {
        let dt = 1.0 / 30.0;
        let mut played = Vec::new();
        for _ in 0..4096 {
            let Some(shot) = self.active_shot.as_ref() else {
                break;
            };
            let deadline = shot.activity.deadline();
            self.clock_seconds = self.clock_seconds.max(deadline) + dt;
            self.advance_active_shot(dt);
            if let Some(request) = self.take_shot_action() {
                played.push(request);
            }
        }
        played
    }

    /// M13 (P1-16) test seam: how many clips the `(stance, class, action)` cell of `body` resolved.
    ///
    /// Exists so a test can tell "the port never asked for the shot animation" from "the shipped
    /// data has no shot animation for this body", which is the one distinction
    /// `docs/06-spec-driven-porting.md` insists on not guessing at.
    #[must_use]
    pub fn debug_action_clip_count(&self, body: usize, action: Action) -> usize {
        let Some(Some(pools)) = self.stance_pools.get(body) else {
            return 0;
        };
        let crouching = self
            .population_placements
            .get(body)
            .is_some_and(|placement| placement.stance == movepoints::Stance::Crouch);
        let block = if crouching {
            &pools.crouch
        } else {
            &pools.stand
        };
        match action {
            Action::Shoot => block.shoot.len(),
            Action::ShootRecoil => block.shoot_recoil.len(),
            Action::Walk => block.walk.len(),
            Action::Run => block.run.len(),
            Action::Turn => block.turn.len(),
            Action::Lazy => block.lazy.len(),
            _ => block.stay.len(),
        }
    }

    /// M13 (P1-16) test/capture seam: is a shot playing out right now?
    #[must_use]
    pub fn debug_shot_playing(&self) -> bool {
        self.active_shot.is_some()
    }

    /// M7.8 test/capture hook: fires exactly the way the key does.
    pub fn debug_fire_at_cursor(&mut self) -> bool {
        self.fire_at_cursor()
    }

    /// P1-18 test/capture seam: what the pull running right now is aimed at.
    ///
    /// Exists because "a shot happened" and "a shot at a POINT happened" are two different claims,
    /// and only the second one is what `sub_5B71F0` adds. A turn-long test cannot tell them apart
    /// from outside without this.
    #[must_use]
    pub fn debug_shot_target(&self) -> Option<ShootTarget> {
        self.active_shot.as_ref().map(|shot| shot.activity.target)
    }

    /// M11-fix wave 3: the world point a throw or a shot is aimed at when the target is a BODY --
    /// that body's own position, which is what `sub_5B6E20` reads (`sub_546990` on the target
    /// entity) before handing it to `sub_5AE600`.
    ///
    /// Deliberately NOT the eye-height point [`Self::fire_between`] builds for the line of fire: a
    /// blast is measured from where the grenade lies to where each body stands
    /// ([`crate::logic::blast::deliver`] measures to `BlastTarget::position`), so raising the aim
    /// would put every body a constant distance further from every blast.
    fn body_aim_point(&self, index: usize) -> Option<[f32; 3]> {
        self.population_placements
            .get(index)
            .map(|placement| placement.position)
    }

    /// M11-fix wave 3 (audit F2): the SELECTED body throws the grenade in its hands at whatever the
    /// cursor is over -- the `V` key.
    ///
    /// ⚠️ **The key is this port's own**, on exactly the same standing as `KeyB` (gait), `KeyC`
    /// (stance), `KeyM` (fire mode) and `KeyH` (medikit) already are. The original has no hotkey
    /// here either: a throw starts from the bottom panel, which puts the cursor into
    /// `GrenadeThrowManager`'s own aiming mode, and this port has neither an interface nor a cursor
    /// manager for it (`crate::logic::cursor_manager`'s own doc: six of the original's thirteen
    /// managers exist here and none of them is a throw cursor). `V` is unbound and is the initial of
    /// nothing in particular -- the mnemonic letters `G` (overlay) and `T` (tactical cursor) have
    /// been bound since M2/M5 and rebinding a tested key to free a letter is the worse trade.
    ///
    /// Unlike firing, the cursor may be over a HEX rather than a body: the original throws at a
    /// POINT (`sub_567EE0` takes one straight off the command, `this+4..12`), so aiming at empty
    /// ground is the throw's normal case and not a degenerate one.
    fn throw_at_cursor(&mut self) -> bool {
        // P1-17: `ThingThrowManager` is reached only through the skipped input branch --
        // [`Self::player_input_locked`].
        if self.player_input_locked() {
            return false;
        }
        let Some(thrower_index) = self.selected else {
            eprintln!(
                "kdr level {}: no body selected to throw with",
                self.level_name
            );
            return false;
        };
        let aim = match self.cursor_pick {
            Some(Pick::Body { id, .. }) => match self.body_aim_point(id as usize) {
                Some(point) => point,
                None => return false,
            },
            Some(Pick::Hex { point, .. }) => point,
            Some(Pick::Miss { .. }) | None => {
                eprintln!(
                    "kdr level {}: the cursor is over nothing to throw at",
                    self.level_name
                );
                return false;
            }
        };
        self.throw_between(thrower_index, aim)
    }

    /// M11-fix wave 3 (audit F2): one body throws the grenade in its hands at a world point, and the
    /// blast reaches every living body around it.
    ///
    /// This is the whole `ThrowActivity` -> `GrenadeThrowManager` -> `ParadiseExpMan` chain, as much
    /// of it as this port has arithmetic for:
    ///
    /// ```text
    /// grenade::max_throw_distance   -- sub_527CC0, may this body reach that far
    /// grenade::throw_accuracy_percent + effective_scatter_radius -- sub_527310 * 0.01f, then 1 - p
    /// grenade::scatter_landing      -- sub_5BC640, TWO draws, where it actually falls
    /// explosion::Blast::from_grenade -- sub_537850 + sub_5BE550 + sub_521550, radius and damage
    /// blast::deliver                -- sub_401760, the per-body falloff and the three entries
    /// ```
    ///
    /// # What is NOT modelled, spelled out rather than guessed
    ///
    /// * **No move points are charged.** `grenades.txt` has an `mp_to_activate` column and every row
    ///   fills it (`handy_grenade` 15, `plasma_bomb` 30), and the loader stores it at the item
    ///   record's `+0x74` -- but the only accessor for that field, `sub_537FB0`, is read as a RANGE
    ///   by every one of its seven callers (`sub_5B3880` adds it to a magazine's range for a weapon
    ///   and swaps in `sub_527CC0` for a grenade), so it is a different table's field at the same
    ///   offset. The code that debits a throw was not found. Firing pays MP because `sub_53AFE0`
    ///   proves the price; a throw does not, so it is free until the debit is found -- the same
    ///   standing [`Self::use_medikit`] already records for the medikit.
    /// * **No flight, no bounce, no chain.** `sub_40DA40` builds a real parabola with
    ///   `grenade_max_bounce` bounces and traces it; this port detonates at the landing point
    ///   directly. So a grenade thrown into a wall goes off past the wall here, and the five
    ///   detonation entry points `sub_5BE6C0`'s trace outcome selects between (nothing / geometry /
    ///   entity / named object / sprites) collapse into one.
    /// * **Scenery is not broken.** [`crate::logic::explosion::Blast::breaks_body`] is the OBJECT
    ///   curve and this port has no destructible-object registry to hand it, so only the living are
    ///   touched. That is why [`crate::logic::explosion::MAX_CHAIN_DEPTH`] has nothing to limit.
    /// * **The thrower is not excluded.** `sub_401760` walks the scene's entities and nothing in it
    ///   skips the one that threw; a grenade dropped at your own feet hurts you here too.
    /// * **Armour is not applied**, which is [`crate::logic::blast::BlastTarget`]'s own recorded
    ///   assumption, not a shortcut taken here.
    ///
    /// Returns `false` when nothing was thrown: no `unit_inv.txt`, a dead thrower, no grenade in
    /// hand, no `people.txt` stats to throw with, or the point out of reach.
    fn throw_between(&mut self, thrower_index: usize, aim: [f32; 3]) -> bool {
        if self.is_dead(thrower_index) {
            eprintln!(
                "kdr level {}: body {thrower_index} is dead and cannot throw",
                self.level_name
            );
            return false;
        }
        let Some(inv) = self.unit_inv else {
            eprintln!(
                "kdr level {}: no unit_inv.txt, no throw arithmetic",
                self.level_name
            );
            return false;
        };
        let Some(thrower) = self.population_placements.get(thrower_index) else {
            return false;
        };
        let Some(slot) = carried::grenade_slot(&thrower.inventory) else {
            eprintln!(
                "kdr level {}: body {thrower_index} holds no grenade",
                self.level_name
            );
            return false;
        };
        // Owned: the blast is delivered while `self.population_placements` is being written back,
        // so nothing may still be borrowing `self.item_tables` through the record.
        let Some(grenade) = thrower
            .inventory
            .slot(slot)
            .and_then(|item| item.grenade(&self.item_tables))
            .cloned()
        else {
            eprintln!(
                "kdr level {}: body {thrower_index} holds a grenade no grenades.txt row backs",
                self.level_name
            );
            return false;
        };
        let (Some(strength), Some(dexterity)) = (thrower.strength, thrower.dexterity) else {
            eprintln!(
                "kdr level {}: body {thrower_index} has no strength/dexterity to throw with",
                self.level_name
            );
            return false;
        };
        // 3-D, exactly as `sub_5BC750` measures it: the squares of all three axis gaps, then one
        // square root.
        let from = thrower.position;
        let distance = {
            let (dx, dy, dz) = (aim[0] - from[0], aim[1] - from[1], aim[2] - from[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        let thrower_name = thrower.sys_name.clone();

        let resolved =
            match blast::resolve_throw(&inv, dexterity, strength, distance, aim, &mut self.rng) {
                Ok(resolved) => resolved,
                Err(rejected) => {
                    eprintln!(
                        "kdr level {}: throw {thrower_index} -> {aim:?} rejected: {rejected:?}",
                        self.level_name
                    );
                    return false;
                }
            };

        // The grenade leaves the hand whether or not it lands where it was aimed --
        // `sub_5BE6C0` pulls it out of the storage as its FIRST act (`sub_516A10` then
        // `sub_51F670`) and `sub_5BE9C0` destroys it once it goes off.
        if let Some(body) = self.population_placements.get_mut(thrower_index) {
            body.inventory.take(slot);
        }

        let blast = explosion::Blast::from_grenade(&grenade, resolved.landing);
        // Every living body with an HP pool is a candidate; `blast::deliver` drops the ones outside
        // the radius itself. The thrower is in this list on purpose -- see this method's own doc.
        let targets: Vec<blast::BlastTarget> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|&(index, placement)| !self.is_dead(index) && placement.health.is_some())
            .map(|(index, placement)| blast::BlastTarget {
                id: index as u32,
                position: placement.position,
                resistances: placement.resistances,
                health: placement.health.unwrap_or_else(|| health::Health::full(0)),
            })
            .collect();
        let hits = blast::deliver(&blast, &inv, &targets);
        // The explosion's own sound, where it actually went off. Named by data end to end:
        // `grenades.txt`'s `hit_effect` column for the system, that system's `Sound File` cell for
        // the file. `hit_shine_explosion1` and its siblings carry no sound cell, so a grenade whose
        // effect names none is silent -- the shipped table's answer, not a gap here.
        self.play_effect_sound(&grenade.hit_effect.clone(), resolved.landing);
        // ...and the same blast blows open any door it reaches -- `sub_430BD0`'s own second act.
        self.blow_doors_open(&blast);

        eprintln!(
            "kdr level {}: throw {thrower_index} ({thrower_name}) -> {aim:?}: \
             {} at {distance:.1} units, acc {}%, scatter r {:.2}, landed {:?}, \
             blast r {:.1}, dmg {:?}, {} bodies caught",
            self.level_name,
            grenade.common.sys_name,
            resolved.accuracy_percent,
            resolved.scatter_radius,
            resolved.landing,
            blast.radius,
            blast.damage,
            hits.len(),
        );

        for hit in &hits {
            let index = hit.id as usize;
            let before = self
                .population_placements
                .get(index)
                .and_then(|body| body.health)
                .map_or(0, |health| health.current);
            if let Some(body) = self.population_placements.get_mut(index) {
                // Same rule the shot path follows: the wound penalty moves with EVERY health change
                // (`treatment::StatPenalties::after_health_change`), off the pool this scene held.
                let delta = hit.health_after.current - before;
                body.stat_penalties
                    .after_health_change(delta, hit.health_after);
                body.health = Some(hit.health_after);
            }
            eprintln!(
                "kdr level {}:   blast hit body {index}: {:.2} units out, falloff {:.4}, \
                 hp {before} -> {}{}{}",
                self.level_name,
                hit.distance,
                hit.falloff,
                hit.health_after.current,
                if hit.died { ", DEAD" } else { "" },
                if hit.torn_apart { ", TORN APART" } else { "" },
            );
            if hit.died {
                self.retire_dead_body(index, hit.torn_apart);
            } else if hit.health_lost > 0 {
                // M7.3: taking damage is what makes a body panic, blast or bullet.
                self.roll_panic(index);
            }
        }
        // M11: the same damage event that panics them raises "в меня стреляли" -- `sub_5A44A0` is a
        // listener on damage, not on shooting, so a blast reaches it exactly as a bullet does. It
        // has no single target, so only the `NEAR_MISS_RADIUS` half of the test applies, measured
        // from where the grenade actually landed.
        if !hits.is_empty() {
            self.note_shot_landed(thrower_index, resolved.landing, None);
        }

        // The move-range overlay was priced against a world where those bodies were still standing.
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        true
    }

    /// M11-fix wave 3 test/capture seam: throws exactly the way the `V` key does.
    pub fn debug_throw_at_cursor(&mut self) -> bool {
        self.throw_at_cursor()
    }

    /// M11-fix wave 3 test/capture seam: `throw_between` without a cursor, so a headless test can
    /// aim at a chosen point.
    pub fn debug_throw_between(&mut self, thrower_index: usize, aim: [f32; 3]) -> bool {
        self.throw_between(thrower_index, aim)
    }

    /// M11-fix test/capture hook: what the last resolved shot was told about its target's back --
    /// [`Self::last_shot_from_rear`]'s own doc for why this is observable at all.
    #[must_use]
    pub fn debug_last_shot_from_rear(&self) -> Option<bool> {
        self.last_shot_from_rear
    }

    /// M7.6/M11-fix: everything that happens the moment a body dies -- the scene state that has to
    /// let go of it, and `HumanDeathStrategy`'s own slot 3 (`sub_582180`).
    ///
    /// The gates in [`Self::is_dead`]'s own doc refuse a corpse's ACTIONS; this drops the state
    /// that would otherwise keep pointing at it: the selection (a live run had a body die while
    /// selected, and the next click sent the corpse walking), the leftover move points it died
    /// with, and a walk it was in the middle of.
    ///
    /// # The death strategy itself, in the original's own order
    ///
    /// `sub_582180` runs two inventory passes and only then branches on the entity, and the order
    /// is what makes the passes differ ([`crate::logic::death`]'s module doc): group 6 (the
    /// implants) is destroyed outright, then group 8 (slot 1 to the end, which CONTAINS group 6) is
    /// dropped into the world registry. [`crate::logic::death::die_over_hex`] is both passes plus
    /// the four-draw scatter each dropped item costs, and [`Self::world_drops`] is the registry.
    ///
    /// `torn_apart` is the entity's `0x200000` bit, which the damage pipeline sets when one event
    /// takes [`crate::logic::damage::tears_the_body_apart`]'s worth of points. It decides only
    /// [`crate::logic::death::corpse_fate`]: the loot passes have already run either way. That
    /// contradicts one sentence of `death`'s own module doc ("a body that loses 70 or more in one
    /// hit leaves neither a corpse nor anything on the ground") -- the disassembled order at
    /// `0x582180` puts `sub_53DD60` before the branch, so the drops happen first and the branch
    /// only removes the BODY.
    ///
    /// # What this still does not do
    ///
    /// [`crate::logic::death::CorpseFate::RemovedFromScene`] is RECORDED, not rendered: this port
    /// has no per-character hide in `level/skin_pass.rs` at all, so a torn-apart body keeps its
    /// model and its shadow. Every LOGIC consumer already treats it as gone
    /// ([`Self::is_dead`] gates selection, firing, the MP refill, the AI roster and
    /// [`Self::occupancy_by_hex`]), which is why this is a render debt rather than a rules one.
    /// The placement index itself is never removed -- see [`PopulationPlacement::corpse`].
    /// Blows every door the blast reaches open — the ONE runtime door trigger recon found.
    ///
    /// `sub_430BD0` (the explosion's damage function) is the single caller of
    /// `Entity::ForceOpen` (`sub_4368E0`) in the whole binary; there is no other path from
    /// gameplay to `sub_437170`, and in particular no "the player clicked it" path (see
    /// [`crate::logic::doors`]'s module doc and `docs/audit/recon-doors.md` §7). A door this port
    /// opens therefore stays open: nothing shuts it again, exactly as the original's persistent
    /// `+400` flag arranges.
    ///
    /// Reach is measured from a door's own hex centres with the blast's own radius test
    /// ([`explosion::reaches`]) — the original walks a red-black tree of objects in range and this
    /// port has no such tree, but the RADIUS is the grenade's own, off `grenades.txt`.
    fn blow_doors_open(&mut self, blast: &explosion::Blast) {
        let Self {
            sealed_grid: Some(sealed),
            doors,
            level_objects,
            sound,
            grid_overlay_dirty,
            level_name,
            ..
        } = self
        else {
            return;
        };
        let grid = sealed.door_edges_mut();
        let reached: Vec<(String, [f32; 3])> = doors
            .cells()
            .names()
            .filter_map(|name| {
                doors
                    .cells()
                    .cells(name)
                    .iter()
                    .filter_map(|&(x, y)| grid.hex(x, y).map(|hex| hex.center))
                    .find(|centre| {
                        let (dx, dy, dz) = (
                            centre[0] - blast.point[0],
                            centre[1] - blast.point[1],
                            centre[2] - blast.point[2],
                        );
                        explosion::reaches((dx * dx + dy * dy + dz * dz).sqrt(), blast.radius)
                    })
                    .map(|centre| (name.to_owned(), centre))
            })
            .collect();
        for (name, centre) in reached {
            if !doors.force_open(&name, grid) {
                continue;
            }
            *grid_overlay_dirty = true;
            eprintln!("kdr level {level_name}: blast forced door {name:?} open (sub_4368E0)");
            // Slot 2 of the object's `sounds=`: "started moving, and it was shut"
            // (`sub_426BD0`), played one-shot in `lodinamic` (`sub_410060`).
            let slot = sound::object_motion_slot(0.0);
            let Some(group) = sound::object_slot_group(slot) else {
                continue;
            };
            let Some(name) = level_objects
                .by_name(&name)
                .map(|object| object.sounds[slot].as_str())
                .find(|slot| !slot.is_empty())
            else {
                continue;
            };
            sound.emit_at(group, &sound::plain_variant_path(name), centre);
        }
    }

    /// The player uses the object under the cursor — the `U` key, and the SECOND runtime door
    /// trigger, the one recon spent four passes finding (`docs/audit/recon-doors-open.md`).
    ///
    /// This is the tail of the original's own click chain, which is disassembled in full in
    /// [`crate::logic::doors`]'s module doc: `ObjectUseManager` slot 2 (`sub_567E20`) takes the
    /// default branch for a plain usable object, `sub_5AE860` starts a `UseActivity` with bit 1,
    /// and that activity's `Update` (`sub_5BB470`, `0x5BB4CA`) calls `sub_5242D0`, "use the object
    /// named X", which resolves the name to an entity (`sub_433890` → `sub_42D340`) and calls
    /// `Entity::Toggle` (`sub_4370F0`) on it. This method is `sub_5242D0` downwards; everything
    /// above it is this port's own input, because the port has no interface (that is M8).
    ///
    /// ⚠️ **The key is this port's own**, on exactly the standing `KeyB` (gait), `KeyC` (stance),
    /// `KeyM` (fire mode), `KeyH` (medikit), `KeyL` (reload), `KeyX` (shot) and `KeyV` (grenade)
    /// already have, and is recorded in `oracle/KNOWN_DIVERGENCES.md`. The original uses a LEFT
    /// CLICK routed through `ObjectUseManager`, which this port cannot reproduce yet: its click
    /// already belongs to [`Self::handle_tactical_click`]'s manager chain, and the manager that
    /// would have to win here (`CursorManager::Use` over a non-body pick) is not one of the six
    /// `crate::logic::cursor_manager` models. `U` is unbound and is the initial of the verb.
    ///
    /// # Two divergences, both deliberate
    ///
    /// * **The object is found from the hex, not from a ray against its mesh.** The original picks
    ///   the entity and then looks its cells up by name; this port picks a hex and then asks
    ///   [`crate::logic::doors::Doors::object_on_cell`] which name is registered on it. Same
    ///   registry, opposite direction — the port has no per-object pick geometry.
    /// * ~~`sub_566F50` is skipped~~ — **no longer true (B0.2).** That 1515-byte gate was read end
    ///   to end and IS the consumer of `usekey`/`usewisdom`; it runs here, as
    ///   [`crate::logic::doors::use_permission`], and a refusal returns `false` without toggling
    ///   anything. What is still missing of it is only what needs subsystems this port has not
    ///   built: the original walks the body to the object first (the refused mask `0x8083` keeps
    ///   the whole walk-and-turn preamble and drops only the toggle bit), prints five `str_res`
    ///   lines through a HUD that does not exist before M8, and plays sound events `0x30`/`0x31`
    ///   plus the key item's own use sound. Those go to the log instead.
    ///
    /// Returns `false` when nothing happened: no grid, the cursor is not over a hex, no
    /// passage-blocking object is registered on that hex, or that object carries no `use` property
    /// (the `+32 & 4` half of `sub_436BC0` — see
    /// [`crate::logic::doors::Doors::is_usable`]).
    fn use_object_at_cursor(&mut self) -> bool {
        // P1-17: `EntityUseManager`/`ObjectUseManager` are reached only through the skipped input
        // branch -- [`Self::player_input_locked`].
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        let Some(hex) = self.cursor_pick.and_then(|pick| pick.hex()) else {
            eprintln!(
                "kdr level {}: the cursor is over nothing to use",
                self.level_name
            );
            return false;
        };
        let Self {
            sealed_grid: Some(sealed),
            doors,
            level_objects,
            sound,
            grid_overlay_dirty,
            level_name,
            population_placements,
            selected,
            strings,
            ..
        } = self
        else {
            return false;
        };
        // B0.2: `sub_566F50` reads the ACTOR (`[this+120]`, the body `ObjectUseManager` was armed
        // with), not the level. No body selected, no actor -- the original's `sub_567E20` bails on
        // exactly the same test (`mov eax,[esi+0x78]; test eax,eax; je`).
        let Some(actor) = selected.and_then(|index| population_placements.get(index)) else {
            eprintln!("kdr level {level_name}: nobody is selected to use anything");
            return false;
        };
        let actor_wisdom = actor.wisdom;
        let grid = sealed.door_edges_mut();
        let Some((x, y)) = grid.coords(hex) else {
            return false;
        };
        let Some(name) = doors.object_on_cell(x, y).map(str::to_owned) else {
            eprintln!("kdr level {level_name}: hex {hex} carries no usable object");
            return false;
        };
        // `sub_436BC0`'s `+32 & 4`: the `use` string in the `.mllev` is what makes an object
        // clickable at all, and its value is the caption key (`uo_wooddoor` → «Деревянная дверь»).
        // A placement's name may repeat, so any placement carrying a `use` is enough -- the
        // original's registry is keyed by name and shares the cells between them.
        let use_label = level_objects
            .by_name(&name)
            .find_map(|object| object.use_label.as_deref())
            .map(str::to_owned);
        if !doors.is_usable(&name, use_label.as_deref()) {
            eprintln!(
                "kdr level {level_name}: object {name:?} has no `use` property -- \
                 it is scenery that blocks its hexes, not something to open"
            );
            return false;
        }
        // ⭐ B0.2: the gate that four recon passes could not place -- `sub_566F50`, the only thing
        // between the click and `Entity::Toggle`. Its inputs are the `.mllev` record's `usekey`
        // (`+36` of `sub_4315D0`'s view) and `usewisdom` (`+60`), and the actor's keys and wisdom.
        //
        // Same "any placement of this name" rule the `use` caption above uses, and for the same
        // reason: the original's record registry is keyed by name.
        let use_key = level_objects
            .by_name(&name)
            .find_map(|object| object.use_key.as_deref())
            .map(str::to_owned);
        // `-1` is `sub_5232B0`'s "no record for this name at all", the `js` arm of the gate.
        // FIRST, not max: `sub_4315D0` -> `sub_42D340` is a `lower_bound` on a name-keyed
        // container, so the original reads the first record filed under the name. On shipped data
        // the duplicates agree (`cybercenter`'s `door_1` twice, both `150`), so this is a
        // tie-break rule rather than a behaviour change -- but it is the original's tie-break.
        let use_wisdom = level_objects
            .by_name(&name)
            .map(|object| object.use_wisdom)
            .next()
            .unwrap_or(-1);
        let verdict = doors::use_permission(
            doors.was_used(&name),
            use_key.as_deref(),
            use_wisdom,
            actor
                .inventory
                .iter_items()
                .filter_map(|(slot, item)| match item {
                    carried::Carried::Key(key) => Some((slot, key.as_str())),
                    _ => None,
                }),
            actor_wisdom,
        );
        // M8.3: the gate's own `str_res` lines, now on the SCREEN. `sub_566F50` posts them
        // through `sub_56E350` with the actor's name as the first `%s`; the port posts the same
        // keys with the same argument. Collected here and posted after the borrow of `self` ends.
        let actor_name = actor.sys_name.clone();
        let mut posted: Vec<String> = Vec::new();
        let mut say = |key: &str| {
            posted.push(str_res::format1(strings.get(key), &actor_name));
        };
        if !verdict.opens() {
            match verdict {
                doors::UseVerdict::NeedKey => say("gf_need_key"),
                doors::UseVerdict::NoWisdom => say("gf_no_wisdom"),
                _ => {}
            }
            say("open_fail");
            eprintln!(
                "kdr level {level_name}: {name:?} stays shut (usekey={:?} usewisdom={} \
                 wisdom={actor_wisdom}, sub_566F50)",
                use_key.as_deref().unwrap_or(""),
                use_wisdom,
            );
            for line in posted {
                self.post_message(line);
            }
            return false;
        }
        // `0x567213 call 0x51F650` unlinks the key from the body and `0x567226 call [eax]` runs its
        // deleting destructor: **the key is spent**, lockpick included (25 of the corpus's 46 locks
        // want `picklock`). Nothing puts it back.
        if let doors::UseVerdict::KeyUsed { slot } = verdict {
            if let Some(actor) = selected.and_then(|index| population_placements.get_mut(index)) {
                actor.inventory.take(slot);
            }
            // `gf_key_used` is `%s: использовали: %s` -- the actor, then the key. The original
            // pushes the item's DISPLAY name (`prototype+40`); a key has no item-table record in
            // this port (`ItemInstance::Key`'s own doc: "the name is everything there is"), so its
            // own name is what there is to show.
            posted.push(str_res::format2(
                strings.get("gf_key_used"),
                &actor_name,
                use_key.as_deref().unwrap_or(""),
            ));
            posted.push(str_res::format1(strings.get("open_success"), &actor_name));
        } else if matches!(verdict, doors::UseVerdict::Hacked) {
            // `0x56725E test esi,esi; je` -- a threshold of 0 opens SILENTLY, only a real one
            // announces itself.
            posted.push(str_res::format1(strings.get("open_success"), &actor_name));
        }
        doors.mark_used(&name);
        let was_open = doors.get(&name).is_some_and(|door| door.open);
        let Some(open) = doors.toggle(&name, grid) else {
            return false;
        };
        let centre = grid.hex(x, y).map(|hex| hex.center);
        *grid_overlay_dirty = true;
        eprintln!(
            "kdr level {level_name}: used {name:?} ({}) -- now {} (sub_4370F0)",
            use_label.as_deref().unwrap_or(""),
            if open { "OPEN" } else { "SHUT" }
        );
        // Slot 1 of the object's `sounds=` when it was open, slot 2 when it was shut --
        // `sub_426BD0`'s "started moving" pair, one-shot in `lodinamic` (`sub_410060`). The same
        // call `blow_doors_open` makes, with the state this port actually has to hand rather than
        // its hardcoded "was shut".
        let slot = sound::object_motion_slot(if was_open { 1.0 } else { 0.0 });
        let cue = level_objects
            .by_name(&name)
            .map(|object| object.sounds[slot].as_str())
            .find(|cue| !cue.is_empty());
        if let (Some(group), Some(centre), Some(cue)) =
            (sound::object_slot_group(slot), centre, cue)
        {
            sound.emit_at(group, &sound::plain_variant_path(cue), centre);
        }
        // The move-range overlay was flooded against a world where that door was the other way
        // round -- the same invalidation the throw path does after a blast moves the walls.
        self.anchored_overlay = None;
        // M8.3: the gate's success lines, posted now that the borrow above has ended.
        for line in posted {
            self.post_message(line);
        }
        true
    }

    /// M8.3 test/capture seam: the message pane's current contents, oldest first.
    #[must_use]
    pub fn debug_messages(&self) -> &[String] {
        &self.messages
    }

    /// ≙ the `FontMgr` singleton (`dword_70E848`, `sub_4B9130`): every `.mlf` face the interface
    /// asked for, loaded at most once.
    ///
    /// Public because the manager IS the port's model of that singleton and a caller outside the
    /// scene — a capture, a test, the tooltip layer — has the same question the widget engine has:
    /// "give me the face this row names".
    #[must_use]
    pub fn fonts(&self) -> &crate::model::font_mgr::FontMgr {
        &self.fonts
    }

    /// M8 block 4: the HUD, once it has been built — for a test that wants to ask which picture a
    /// widget is showing without going through a GPU frame.
    #[must_use]
    pub fn hud(&self) -> Option<&crate::level::hud::Hud> {
        self.hud.as_ref()
    }

    /// M8 block 4: which in-game screen is over the HUD — [`crate::logic::screens::Screens`]'s own
    /// answer, for the same reason.
    #[must_use]
    pub fn current_screen(&self) -> Option<&'static str> {
        self.screens.current_name()
    }

    /// M8 block 4 test/capture seam: [`Self::open_screen`] without a click or a key — the same
    /// `Screens::show` (`sub_4816D0`) path, so a capture proves the real one.
    pub fn debug_open_screen(&mut self, state: crate::logic::screens::GameScreenState) {
        self.open_screen(state);
    }

    /// M8 block 9 ≙ `FormMgr` (`sub_54F5D0`), for a test or a capture that wants to see the curtain
    /// without waiting out an AI turn.
    #[must_use]
    pub fn forms(&self) -> &crate::logic::hidden_movement_screen::FormMgr {
        &self.forms
    }

    /// M8 block 9: is the curtain on the frame this instant — both halves of slot 15's own gate
    /// (`Screens::show(8)` is up AND the screen's `+20` byte is set).
    #[must_use]
    pub fn hidden_movement_curtain_up(&self) -> bool {
        self.forms.curtain_up(self.screens)
    }

    /// M8 block 9 test/capture seam: raise the curtain for `side` through the REAL
    /// `FormMgr::enter_hm` (`sub_550550`), the same call [`Self::pump_turn_ring`] makes when a
    /// computer side's turn begins. `2` is the enemy, `8` the civilians.
    pub fn debug_enter_hidden_movement(&mut self, side: i32) {
        self.forms.enter_hm(side, &mut self.screens, &mut self.rng);
    }

    /// M8 block 9 test/capture seam: `FormMgr::set_progress` (`sub_5511D0`) with a fraction of the
    /// caller's choosing, instead of the one the behaviour tree happens to be at.
    pub fn debug_set_hidden_movement_progress(&mut self, fraction: f32) {
        self.forms.set_progress(fraction);
    }

    /// M8 block 9 test/capture seam ≙ the console command `hm 0` (`sub_46A8C0`, `byte_70D3CA`):
    /// leave the world visible under the bar. This port has no console for the original's own
    /// caller to live in.
    pub fn debug_set_hidden_movement_bar_only(&mut self, bar_only: bool) {
        self.forms.set_bar_only(bar_only);
    }

    /// M8 block 4 test/capture seam: a left click at an absolute device point, offered to the
    /// interface exactly as [`GpuScene::on_event`] offers it. Returns whether it was consumed —
    /// the `over_ui` answer itself.
    pub fn debug_interface_click(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        self.screen_click(x, y, width, height)
    }

    /// Test/capture seam: uses the object under the cursor exactly the way the `U` key does.
    pub fn debug_use_at_cursor(&mut self) -> bool {
        self.use_object_at_cursor()
    }

    /// M8 block 8: `sub_56B700` -- toggle the sticky hack mode (`GameForm+40` bit 2), the `H` key.
    ///
    /// The bit is the ONLY way `HackCursorMgr` is ever chosen: `sub_56ED30`'s selection chain
    /// cannot produce it ([`crate::logic::cursor_manager`]'s own module doc).
    pub fn toggle_hack_mode(&mut self) {
        self.hack_mode = hack::toggle_hack_mode(self.hack_mode);
        eprintln!(
            "kdr level {}: hack mode {} (GameForm+40 bit 2, sub_56B700)",
            self.level_name,
            if self.hack_mode { "ARMED" } else { "off" }
        );
    }

    /// M8 block 8: whether the sticky hack mode is armed — for the live HUD/log and for tests.
    #[must_use]
    pub fn debug_hack_mode(&self) -> bool {
        self.hack_mode
    }

    /// M8 block 8: `HackCursorMgr::onClick` (`sub_568FB0`) — the left click while the hack mode is
    /// armed.
    ///
    /// ```text
    /// if (selected && (gf+40 & 4) && ...) sub_56B700(gf);   // the mode bit goes DOWN first
    /// mgr = sub_569820();                                   // the EntityHackManager SINGLETON
    /// sub_56BA40(mgr, actor, target, chance);               // the chance computed at HOVER time
    /// sub_56AE20(sub_569820());                             // GameForm::runManager
    /// ```
    ///
    /// This port has no manager object to fill and no activity queue to hand it to, so the chain
    /// collapses into one call: the gates and the chance ([`Self::hack_body`]) run at the click
    /// instead of at the hover. **The number the roll is made against is the same either way** —
    /// nothing between hover and click can change it — but the player does not see the chance
    /// before committing, which is recorded in `oracle/KNOWN_DIVERGENCES.md` rather than papered
    /// over: the cursor hint (`sub_562040`'s tip type 6, "name / chance% / cost / —") needs the
    /// widget engine.
    fn hack_at_cursor(&mut self) -> bool {
        // P1-17: `HackCursorMgr` is reached only through the input branch `sub_569F30` skips while
        // an activity plays -- [`Self::player_input_locked`].
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        // `sub_568FB0` lowers the mode bit at the click, before anything else and regardless of
        // what the click found: one press, one attempt.
        self.hack_mode = false;
        let target = match self.cursor_pick {
            Some(Pick::Body { id, .. }) => Some(id as usize),
            _ => None,
        };
        self.hack_body(target)
    }

    /// M8 block 8: `HackCursorMgr::test` (`sub_562040`) followed by `EntityHackManager` slot 6
    /// (`sub_56FBF0`) — the whole mechanic, against an explicit target.
    ///
    /// Split from [`Self::hack_at_cursor`] so a test can name a robot without driving a camera and
    /// a picking ray, the same way [`Self::start_move_along`] is split out of the click that
    /// builds its route.
    ///
    /// `false` when nothing happened: one of the six gates refused (its `str_res` line is posted),
    /// or the robot is one this port cannot walk to first (see below).
    ///
    /// # The one piece of `EntityHackManager` this port does not run
    ///
    /// Slot 4 (`sub_56DA70`, [`crate::logic::hack::needs_approach`]) says whether the actor must
    /// walk to the robot before the roll, and slot 1 (`sub_5683A0`) builds that walk as an ordinary
    /// `MoveActivity`. This port has no way to chain "walk, then act" — nothing here queues an
    /// order behind a movement — so a hack that would need an approach is REFUSED with a log line
    /// instead of silently rolling from across the map. Measured on the shipped `tech.txt`, that
    /// is 4 robot rows of 22 (`cyber_spider`, `guardian`, `gorn_4`, `gorn_5` — every `small` and
    /// `large` one); the other 18 are one cell and are hacked from wherever the actor stands, which
    /// is what the original does too.
    fn hack_body(&mut self, target: Option<usize>) -> bool {
        let actor_index = self.selected;
        let target_index = target;
        let attempt = self.hack_attempt(actor_index, target_index);
        let chance = match hack::test(&attempt) {
            Ok(chance) => chance,
            Err(refusal) => {
                eprintln!(
                    "kdr level {}: hack refused ({refusal:?}, {}) -- actor {actor_index:?} \
                     target {target_index:?} wisdom_eff={} intelligence={} mp={:?}",
                    self.level_name,
                    refusal.str_res_key(),
                    attempt.wisdom_eff,
                    attempt.intelligence,
                    attempt.current_mp,
                );
                self.post_str_res(refusal.str_res_key());
                return false;
            }
        };
        // Both indices are `Some` past `hack::test`: gate 1 refuses a missing actor and gate 2 a
        // missing target.
        let (Some(actor_index), Some(target_index)) = (actor_index, target_index) else {
            return false;
        };
        let (actor_hex, actor_name, mp_before) = {
            let actor = &self.population_placements[actor_index];
            (actor.hex, actor.sys_name.clone(), actor.current_mp)
        };
        let (target_hex, target_name, target_cells, experience_for_hack) = {
            let target = &self.population_placements[target_index];
            (
                target.hex,
                target.sys_name.clone(),
                hack::footprint_cells(target.footprint_rings),
                target.experience_for_hack,
            )
        };
        if hack::needs_approach(actor_hex, target_hex, target_cells) {
            eprintln!(
                "kdr level {}: body #{actor_index} {actor_name:?} must walk to \
                 #{target_index} {target_name:?} first ({target_cells} cells, sub_56DA70) -- \
                 this port cannot chain a MoveActivity behind an order, so the hack is refused \
                 (walk there and press H again)",
                self.level_name
            );
            return false;
        }
        // `sub_510BE0`, the same generator every other roll in this port draws from.
        let roll = self.rng.next_f32();
        let outcome = hack::resolve(chance, roll, experience_for_hack);
        // `sub_567AD0`: the tail BOTH branches fall into -- event, ten move points, one line.
        let combat_mode = self.combat_mode;
        if let Some(actor) = self.population_placements.get_mut(actor_index) {
            if let Some(current_mp) = actor.current_mp.as_mut() {
                *current_mp = movepoints::spend_mp(*current_mp, outcome.mp_cost, combat_mode);
            }
        }
        if let Some(side) = outcome.joins {
            // `sub_5287F0(target, 4)`. This port encodes a side as the spawn table's own `team`
            // string ([`crate::logic::turn::side_of_team`] is the mapping), so joining side 4 is
            // written as joining `squad::PLAYER_TEAM` -- which is what makes the robot selectable,
            // countable in the squad slots, and skipped by the enemy turn, all at once.
            debug_assert_eq!(side, turn::Side::Player);
            if let Some(robot) = self.population_placements.get_mut(target_index) {
                robot.team = squad::PLAYER_TEAM.to_owned();
            }
            // `sub_526650` -> `sub_514190`: `stats[+0x14] += xp`. The level-up half is not
            // reproduced -- `PopulationPlacement::experience`'s own doc.
            if let Some(actor) = self.population_placements.get_mut(actor_index) {
                if let Some(experience) = actor.experience.as_mut() {
                    *experience = experience.saturating_add(outcome.experience);
                }
            }
        }
        let line = str_res::format2(
            self.strings.get(outcome.message_key),
            &actor_name,
            &target_name,
        );
        eprintln!(
            "kdr level {}: HACK body #{actor_index} {actor_name:?} -> #{target_index} \
             {target_name:?}: chance={chance:.4} roll={roll:.4} => {} (event {:#04x}, \
             -{} MP: {:?} -> {:?}, xp +{})",
            self.level_name,
            if outcome.success {
                "SUCCESS, the robot is the player's forever"
            } else {
                "FAILED"
            },
            outcome.event,
            outcome.mp_cost,
            mp_before,
            self.population_placements[actor_index].current_mp,
            outcome.experience,
        );
        self.post_message(line);
        if outcome.select_target {
            // `sub_56B0E0(GameForm(), target, 0)` -- the hacked robot becomes the selected unit.
            self.select(target_index);
        }
        outcome.success
    }

    /// M8 block 8: the six inputs `HackCursorMgr::test` (`sub_562040`) branches on, gathered from
    /// this scene -- see [`crate::logic::hack::HackAttempt`] for what each one is in the original.
    #[must_use]
    fn hack_attempt(&self, actor: Option<usize>, target: Option<usize>) -> hack::HackAttempt {
        let actor_body = actor.and_then(|index| self.population_placements.get(index));
        let target_body = target.and_then(|index| self.population_placements.get(index));
        // Gate 1 also refuses a corpse: a dead body is not an actor anywhere else in this scene
        // either ([`Self::try_select`]'s own gate).
        let has_actor = actor_body.is_some() && !actor.is_some_and(|index| self.is_dead(index));
        hack::HackAttempt {
            has_actor,
            // Gate 2 is `sub_517300(target->data)` -- `tech.txt::type == robot`. A dead robot is
            // refused here for the same reason a dead actor is refused above.
            target_is_robot: target_body.is_some_and(|body| body.is_robot)
                && !target.is_some_and(|index| self.is_dead(index)),
            // Gate 3 is `force(target) != force(actor)`: the same faction code
            // (`crate::logic::turn::Side::code`) on both sides means "already hacked".
            same_force: match (actor_body, target_body) {
                (Some(actor), Some(target)) => {
                    turn::side_of_team(&actor.team) == turn::side_of_team(&target.team)
                }
                _ => false,
            },
            reachable: self.hack_reachable(actor, target),
            current_mp: actor_body.and_then(|body| body.current_mp),
            mp_accounting: self.combat_mode,
            wisdom_eff: actor_body
                .map_or(0, |body| hack::wisdom_eff(body.wisdom, body.wisdom_bonus)),
            intelligence: target_body.map_or(0, |body| body.intelligence),
        }
    }

    /// M8 block 8: gate 4 of `sub_562040` -- `sub_52CBC0`
    /// (`AIUtilsDetail::AccessibilityCalcer`), which this port already carries as
    /// [`PassField::accessible`] (`sub_530530`).
    ///
    /// ⚠️ The ORIGINAL's exact rule is UNRESOLVED (recon §8.3: `sub_52CBC0` builds a visitor on the
    /// stack and the rule lives inside it, unread). What runs here is this port's own already-ported
    /// accessibility: flood the tactical field from the actor's hex, and ask whether the wave met
    /// the robot within the actor's remaining move budget -- out of combat, `global` short-circuits
    /// the budget entirely, exactly as `sub_530530` does. That is the same class of answer, from
    /// the same subsystem, and it is stated here rather than presented as recovered.
    ///
    /// Before this call site existed, [`PassField::accessible`] was reachable from its own unit
    /// tests and from nowhere else (`portmap.generated.json`: `no-callers`).
    #[must_use]
    fn hack_reachable(&self, actor: Option<usize>, target: Option<usize>) -> bool {
        let (Some(actor_index), Some(target_index)) = (actor, target) else {
            return false;
        };
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return false;
        };
        let Some(actor_body) = self.population_placements.get(actor_index) else {
            return false;
        };
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, actor_body.hex, occupant_lookup(&occupancy));
        let budget = actor_body.movement.as_ref().map_or(0, |movement| {
            movepoints::hex_budget(
                actor_body.current_mp.unwrap_or(0),
                movement.mp_per_hex,
                movement.overloaded,
            )
        });
        field.accessible(target_index as u32, budget, !self.combat_mode)
    }

    /// M8.3: post one `str_res.txt` line that takes no arguments -- the six refusals of
    /// `sub_562040` are all bare captions.
    ///
    /// The SCREEN gets [`str_res::StringTable::get`]'s own answer (an unknown key prints nothing,
    /// which is `sub_5230E0`'s own behaviour); the LOG gets the diagnostic form, so a key that
    /// went missing is visible instead of silent.
    fn post_str_res(&mut self, key: &str) {
        let text = self.strings.get(key).to_owned();
        if text.is_empty() {
            eprintln!(
                "kdr level {}: str_res key {key:?} resolves to nothing -- {}",
                self.level_name,
                self.strings.resolve(key)
            );
            return;
        }
        self.post_message(text);
    }

    /// M8 block 8 test/capture seam: hacks `target` exactly the way a left click in hack mode
    /// does, without a camera or a picking ray.
    pub fn debug_hack(&mut self, target: usize) -> bool {
        self.hack_body(Some(target))
    }

    /// Hands `muffle` the listener the 3-D groups attenuate against — position and facing of the
    /// camera.
    ///
    /// **вывод, not disassembly.** `kdgame.exe` moves emitters (`ActiveSound::sub_4FAA80`) and
    /// this port has read no call site that moves the LISTENER; the `.seng` groups' `distance
    /// 20.0 100.0` only means anything against one, and the camera is the only viewpoint this port
    /// has. Left at the origin, every sound on the map would be past the 100-unit cutoff and the
    /// whole feature would be inaudible — which is why this is stated rather than skipped.
    fn update_listener(&self) {
        let position = self.camera.pose().position;
        let front = self.camera.forward();
        muffle::Sound::with(|engine| {
            engine.set_listener(muffle::Listener {
                position: muffle::Vec3::new(position.x, position.y, position.z),
                front: muffle::Vec3::new(front.x, front.y, front.z),
            });
        });
    }

    /// Plays the sound a named effect system carries, at a world point — the port's stand-in for
    /// the `FixedSound`/`ActiveSound` an effect's constructor builds (`sub_4D2A50` and siblings).
    ///
    /// The name comes from shipped data on both ends: the SYSTEM from the cartridge's `hit_effect`
    /// or the grenade's, the FILE from that system's `Sound File` column.
    fn play_effect_sound(&mut self, system: &str, at: [f32; 3]) {
        let Some((group, variant)) = self.effect_table.system_sound(system) else {
            return;
        };
        self.sound.emit_at(group, &variant, at);
    }

    /// Plays one row of a body's `Scripts/species/sounds.txt` scheme at that body.
    ///
    /// The scheme is looked up by the body's `sys_name`. **вывод:** `sub_448F40` keys the table by
    /// its column headers and `sub_447440` takes a scheme name as its argument, but the call that
    /// supplies that argument was not read; `sys_name` is the link because 97 of the 112 column
    /// headers are `people.txt` `sys_name` values verbatim. A body whose `sys_name` names no
    /// column simply has no voice, which is also what the original does with a miss.
    fn play_voice(&mut self, body: usize, event: &str) {
        let Some((scheme, position)) = self
            .population_placements
            .get(body)
            .map(|placement| (placement.sys_name.clone(), placement.position))
        else {
            return;
        };
        let Some(cue) = self.sound_schemes.cue(&scheme, event) else {
            return;
        };
        self.sound.play_cue(&cue, position);
    }

    fn retire_dead_body(&mut self, index: usize, torn_apart: bool) {
        self.play_voice(index, sound::EVENT_DEATH);
        if self.selected == Some(index) {
            self.selected = None;
        }
        if self
            .active_movement
            .as_ref()
            .is_some_and(|active| active.index == index)
        {
            self.active_movement = None;
            self.just_stopped_movement = Some(index);
        }
        // Split borrows: `die_over_hex` needs the body's own inventory, the scene's registry and
        // the scene's generator at once, and a whole-`self` method borrow cannot give all three.
        let Self {
            population_placements,
            world_drops,
            rng,
            grid,
            level_name,
            ..
        } = self;
        if let Some(placement) = population_placements.get_mut(index) {
            if placement.current_mp.is_some() {
                placement.current_mp = Some(0);
            }
            // Stripped exactly once, however many times something notices the death.
            if placement.corpse.is_none() {
                // Where the loot lands: the CENTRE of the hex the body fell on, which is what
                // `sub_546900`/`sub_546160` look up before scattering. The body's own `position` is
                // that same centre for a body that has not moved, but a walker's is wherever it
                // stopped, and the original re-derives the hex either way.
                let hex_centre = grid
                    .as_ref()
                    .and_then(|grid| grid.hexes.get(placement.hex))
                    .map_or(placement.position, |hex| hex.center);
                let (destroyed, dropped) = crate::logic::death::die_over_hex(
                    &mut placement.inventory,
                    world_drops,
                    hex_centre,
                    rng,
                );
                let fate = crate::logic::death::corpse_fate(if torn_apart {
                    crate::logic::death::VANISH_BIT
                } else {
                    0
                });
                placement.corpse = Some(fate);
                eprintln!(
                    "kdr level {level_name}: body {index} ({}) died on hex {}: {} implants \
                     destroyed, {} items dropped, fate {fate:?}",
                    placement.sys_name,
                    placement.hex,
                    destroyed.len(),
                    dropped.len(),
                );
            }
        }
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// M11-fix test/capture seam: the level's registry of dropped loot
    /// ([`Self::world_drops`]).
    #[must_use]
    pub fn debug_world_drops(&self) -> &crate::logic::death::WorldDrops<carried::Carried> {
        &self.world_drops
    }

    /// M7.6: has this body's HP pool run out?
    ///
    /// `false` for a body this port tracks no health for at all (a vehicle, a trader) -- that is a
    /// DIFFERENT statement from "at zero HP" ([`PopulationPlacement::health`]'s own doc), and
    /// treating it as dead would take every vehicle out of the game.
    ///
    /// This is the one predicate every "is it still in the game" check goes through: selection,
    /// firing (as shooter and as target), the move-point refill, the AI's own roster, hex
    /// occupancy and the turn-start body count. Before it existed each of those decided for itself,
    /// and most of them decided wrong.
    #[must_use]
    fn is_dead(&self, index: usize) -> bool {
        self.population_placements
            .get(index)
            .and_then(|placement| placement.health)
            .is_some_and(|health| health.is_dead())
    }

    /// M7.3: one evaluation of a body's own panic selector (`sub_5834E0`).
    ///
    /// The four states, the single roll against the cumulative bounds of `panic.txt`, and the fact
    /// that only `panic` is sticky all live in [`crate::logic::panic`] and are recovered. What is
    /// NOT recovered is WHEN the original evaluates -- the parser's only caller (`sub_581930`) was
    /// not followed through to a call site. **This port evaluates when a body is hit and survives**,
    /// which is a port decision: it is the event that makes the state visible, and evaluating every
    /// frame would burn the generator the whole game long.
    ///
    /// Both of the original's forcing flags are passed as `false`: one is a body field this port has
    /// no equivalent for, the other is `sub_516670(body) == 8` (a vehicle), and vehicles have no
    /// morale to roll with here anyway -- they take the `None` branch below instead.
    fn roll_panic(&mut self, body: usize) {
        let Some(morale) = self
            .population_placements
            .get(body)
            .and_then(|placement| placement.morale)
        else {
            return;
        };
        if self.panic_table.is_empty() {
            return;
        }
        // The table and the generator are scene fields; the selector is the body's own, so it is
        // taken out for the evaluation and put back.
        let Some(mut selector) = self
            .population_placements
            .get(body)
            .map(|placement| placement.panic)
        else {
            return;
        };
        let before = selector.state();
        let state = selector.evaluate(&self.panic_table, morale, false, false, &mut self.rng);
        if let Some(placement) = self.population_placements.get_mut(body) {
            placement.panic = selector;
        }
        if state != before {
            let name = self
                .population_placements
                .get(body)
                .map_or(String::new(), |placement| placement.sys_name.clone());
            eprintln!(
                "kdr level {}: body {body} ({name}) morale {morale}: {before:?} -> {state:?}",
                self.level_name
            );
        }
    }

    /// M7.2: is `other` an enemy of `body`, by the factions of `alignment.txt`?
    ///
    /// The whole question is [`crate::logic::alignment::Alignment::is_enemy`] on the two bodies'
    /// [`PopulationPlacement::subteam`]s, which is the original's own relation direction: the graph
    /// is NOT symmetric, and `A` may hunt `B` without `B` hunting back (`syndicate` lists
    /// `trade_coalition`, which lists `syndicate` right back -- but `bar_guard` lists only
    /// `pub_security` while `samlee` lists `bar_guard`).
    ///
    /// A dead body is nobody's enemy: a corpse must not hold a computer side's turn open.
    #[must_use]
    fn is_hostile(&self, body: usize, other: usize) -> bool {
        let (Some(subject), Some(object)) = (
            self.population_placements.get(body),
            self.population_placements.get(other),
        ) else {
            return false;
        };
        if object.health.is_some_and(|health| health.is_dead()) {
            return false;
        }
        !subject.subteam.is_empty()
            && !object.subteam.is_empty()
            && self.alignment.is_enemy(&subject.subteam, &object.subteam)
    }

    /// M7.2: the enemy this body would shoot at -- the NEAREST hostile body it can currently see.
    ///
    /// ⚠️ **"Nearest" is this port's own rule.** The original picks with `EnemyComparator`
    /// (vtable `0x695B94`) and its `*WeaponComparator` siblings, none of which has been read; what
    /// they weigh (distance, health, threat, cover) is unknown. Distance is the one term that is
    /// certainly among them.
    #[must_use]
    fn ai_target_for(&self, body: usize) -> Option<usize> {
        let observer = self.population_placements.get(body)?;
        let visible = self.visible_bodies_matching(body, |other| self.is_hostile(body, other))?;
        visible.into_iter().min_by(|&a, &b| {
            let distance = |index: usize| {
                self.population_placements.get(index).map_or(f32::MAX, |p| {
                    Vec3::from_array(p.position)
                        .distance_squared(Vec3::from_array(observer.position))
                })
            };
            distance(a)
                .partial_cmp(&distance(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// M9.7: the weapon `body` shoots with, whichever kind of body it is.
    ///
    /// A person's is the item in their hands with a cartridge in it; a vehicle's is its own
    /// `tech.txt` row ([`crate::logic::people::TechInfo::as_weapon`], whose doc carries the
    /// disassembly showing the engine reads the two through different vtable slots and lets the
    /// vehicle's answer win). The ammunition is `None` for a vehicle, and that is not a gap: the
    /// base damage slot takes its TYPE from the cartridge ([`crate::logic::damage::shot_slots`]),
    /// and a `tech.txt` row authors its own type in the damage cell itself (`41,shock`).
    ///
    /// Every combat path goes through here, so a vehicle either shoots everywhere or nowhere --
    /// which is the property the `r4`/`r5` runs kept breaking on, once per call site.
    ///
    /// An associated function over the two FIELDS it needs rather than a `&self` method, so that a
    /// caller can hold the weapon and still reach `self.rng` -- the borrow checker splits field
    /// borrows but not whole-`self` ones.
    #[must_use]
    fn body_weapon<'a>(
        placement: &'a PopulationPlacement,
        tables: &'a ItemTables,
    ) -> Option<(
        &'a crate::logic::items::WeaponInfo,
        Option<&'a crate::logic::items::AmmoInfo>,
    )> {
        if placement.is_vehicle {
            return placement.tech_weapon.as_ref().map(|weapon| (weapon, None));
        }
        carried::weapon_in_hands_with_ammo(&placement.inventory, tables)
    }

    /// M11-fix: `attack::Target::from_rear`, computed instead of hardcoded.
    ///
    /// The predicate itself is `sub_584B90` and lives in [`crate::logic::facing::is_from_rear`],
    /// with the disassembly in its own doc. What this seam adds is the two conversions the shot
    /// site has to get right and nothing else checks:
    /// * the target's facing is stored in DEGREES on [`PopulationPlacement::facing_degrees`] while
    ///   [`crate::logic::facing`] works in radians throughout, and
    /// * the direction handed over must run MUZZLE -> AIM (the way the shot travels, not the way
    ///   back to the shooter) and must be NORMALIZED, because the predicate's `z * z` term is only
    ///   scale-free against a unit vector.
    ///
    /// Until this existed the call site passed a literal `false`, so `armors.txt`'s `rear_amplify`
    /// column never took part in a single shot in the running game.
    #[must_use]
    fn shot_from_rear(target_facing_degrees: f32, muzzle: Vec3, aim: Vec3) -> bool {
        facing::is_from_rear(
            target_facing_degrees.to_radians(),
            (aim - muzzle).normalize_or_zero(),
        )
    }

    /// M7.2: can `body` fire at `target` RIGHT NOW -- a clear line of fire and an affordable shot.
    ///
    /// This is [`crate::logic::ai_node::Inputs::aimed_at_target`]. The original's own handler turns
    /// the body onto its target over several frames and only then fires; this port has no recovered
    /// turn-onto-target step for the AI at all, so "aimed" means the shot would not be rejected.
    #[must_use]
    fn ai_can_fire(&self, body: usize, target: usize) -> bool {
        let (Some(shooter), Some(victim)) = (
            self.population_placements.get(body),
            self.population_placements.get(target),
        ) else {
            return false;
        };
        let Some((weapon, _ammo)) = Self::body_weapon(shooter, &self.item_tables) else {
            return false;
        };
        // M11-fix (audit F4): priced in the mode this body is actually on, so the AI's affordability
        // check and `Self::fire_between`'s own debit can never disagree about what a shot costs.
        let Some(cost) = shot::mp_cost(weapon, shooter.fire_mode) else {
            return false;
        };
        if cost > shooter.current_mp.unwrap_or(0) {
            return false;
        }
        // M11-fix (audit F4): an empty magazine is `sub_5BA800`'s own first refusal. Without this
        // the AI would keep choosing a shot `Self::fire_between` then declines, and spend its whole
        // turn doing it.
        if !shot::has_rounds(
            carried::armed_slot(&shooter.inventory, &self.item_tables)
                .and_then(|(_slot, rounds)| rounds),
        ) {
            return false;
        }
        let muzzle = Vec3::new(
            shooter.position[0],
            shooter.position[1],
            vision::eye_height(
                shooter.position[2],
                shooter.stance == movepoints::Stance::Crouch,
            ),
        );
        let aim = Vec3::new(
            victim.position[0],
            victim.position[1],
            vision::eye_height(
                victim.position[2],
                victim.stance == movepoints::Stance::Crouch,
            ),
        );
        let bystanders: Vec<BodyCandidate> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|&(index, _)| index != body && index != target)
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect();
        shot::line_of_fire(muzzle, aim, Some(&self.world_trace), &bystanders).is_clear()
    }

    /// M7.2: the reachable hex that gets `body` CLOSEST to `target`, and the route to it.
    ///
    /// Returns `None` when the body is already as close as its own passability field can take it --
    /// which is what "no route" means for [`crate::logic::ai_node::Inputs::route_available`].
    ///
    /// ⚠️ This walks STRAIGHT AT the target, which no comparator ever does. It is now reached by
    /// one path only -- `AssaultEnemyNode`'s interrupt-`1` branch, "подойдем поближе", which really
    /// does route at the enemy (`sub_5A5B10`). Every leaf that chooses WHERE TO STAND goes through
    /// [`Self::ai_reposition_route`] instead.
    #[must_use]
    fn ai_route_toward(&self, body: usize, target: usize) -> Option<(usize, Vec<usize>)> {
        self.ai_route(body, target, true)
    }

    /// M12: `|F|thinkAttack: выбираем лучшую точку и идем в нее` -- the route a FIXED body walks
    /// when it decides where to shoot from, and the replacement for the invented straight walk at
    /// the target that stood here before.
    ///
    /// The pipeline is the engine's, function for function (`sub_59CEB0`'s `*(this+12) == 1` block;
    /// the disassembly is quoted on [`crate::logic::ai_turn::AiWorld::reposition`]):
    ///
    /// 1. **`sub_5B47D0`** -- the candidate cells, a disc of radius
    ///    [`crate::logic::ai_node::POST_CANDIDATE_RADIUS`] around the body's POST. The engine builds
    ///    that list once, in `sub_59CAC0`, and caches it on the node at `+76`; this rebuilds it per
    ///    call, which is the same set for the same post and saves carrying a cache the node has no
    ///    other use for.
    /// 2. **`sub_55C270`** -- flood the body's pass field, which is
    ///    [`crate::logic::path::PassField`].
    /// 3. **`sub_5B54F0`** -- keep the cells the flood reached (`+12 != -1`).
    /// 4. **`sub_5B30F0` + `sub_5B48A0`** -- build `FixedHexComparator` off the two bodies' world
    ///    points and reduce.
    /// 5. **`sub_5B5370`** -- if the winner is the cell the body already stands on there is no walk
    ///    at all, and the engine falls through to turning and shooting. `None` says exactly that.
    ///
    /// **The POST is [`PopulationPlacement::spawn_hex`], and as of P1-11 that is a READING.** It
    /// used to be flagged here as an inference for want of a writer of the node's `+44/+48`; the
    /// writer is `FixedEnemyNode`'s own constructor, disassembled on
    /// [`crate::logic::ai_node::POST_CANDIDATE_RADIUS`]:
    ///
    /// ```asm
    /// 0x0059c898  mov  eax, [ebx + 0x18]   ; node+24 = the body's entity id
    /// 0x0059c8a4  call 0x5b5370            ; ...which cell it is standing on RIGHT NOW
    /// 0x0059c8ae  lea  esi, [ebx + 0x2c]   ; node+44 <- that cell
    /// 0x0059c8d1  push 0xa                 ; ...and the disc of radius 10 around it
    /// 0x0059c8d4  call 0x5b47d0
    /// ```
    ///
    /// The node is built with the level, so "the cell the body stands on when its node is created"
    /// IS the cell it was placed on. The guess was right; it is no longer a guess.
    ///
    /// M12 (P1-11): `kind` chooses the predicate, and that is the ONLY thing that differs between a
    /// guard holding its post, a patrol drifting off it and a vehicle closing in -- everything
    /// above is shared by all four classes in the engine too. Picked by
    /// [`crate::logic::ai_turn::AiSide::comparator_for`].
    ///
    /// # M12 (P1-17): the WALKING classes centre the disc somewhere else, and size it themselves
    ///
    /// Steps 2-5 are shared by all four classes; step 1 is not, and getting that wrong is what kept
    /// `Patrol`/`WalkingTech` unwired for a milestone. Two shapes, both the engine's:
    ///
    /// | class | centre | radius |
    /// |---|---|---|
    /// | `fixed` (`sub_59CEB0`/`sub_59D950`) | the POST, [`PopulationPlacement::spawn_hex`] | [`crate::logic::ai_node::POST_CANDIDATE_RADIUS`] = `10`, a real immediate |
    /// | `patrol`/`patroltech` (`sub_59FD00`, `sub_5A9000` &co) | the cell the body is standing on, `sub_5B5370` | [`Self::ai_walk_radius`] -- what is LEFT of the move points |
    ///
    /// A walking body whose radius comes out non-positive chooses no cell at all this turn, which is
    /// `sub_59FD00`'s own `0x59FE0D je 0x5A00A9`, reproduced here as an empty candidate list rather
    /// than as a special case.
    #[must_use]
    fn ai_reposition_route(
        &self,
        body: usize,
        target: usize,
        kind: ai_node::HexComparatorKind,
    ) -> Option<Vec<usize>> {
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.population_placements.get(body)?;
        let victim = self.population_placements.get(target)?;
        let walking = matches!(
            kind,
            ai_node::HexComparatorKind::Patrol | ai_node::HexComparatorKind::WalkingTech
        );
        let (centre, radius) = if walking {
            (mover.hex, self.ai_walk_radius(body))
        } else {
            (mover.spawn_hex, ai_node::POST_CANDIDATE_RADIUS)
        };
        let (post_x, post_y) = sealed.coords(centre)?;
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded (57x77 on the largest shipped map)"
        )]
        let raw = ai_node::candidate_disc(
            (post_x as i32, post_y as i32),
            radius,
            sealed.width,
            sealed.height,
        );
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let reachable = ai_node::keep_reachable(
            &raw,
            |(x, y)| {
                sealed
                    .index(x, y)
                    .is_some_and(|hex| field.distance(hex).is_some())
            },
            // The engine passes `1` here. What the extra `+52 == 0` test means is unread, so the
            // flag is carried and does nothing -- see `keep_reachable`.
            true,
        );
        let candidates: Vec<usize> = reachable
            .into_iter()
            .filter_map(|(x, y)| sealed.index(x, y))
            .collect();

        let comparator = ai_node::HexComparator::new(
            [mover.position[0], mover.position[1]],
            [victim.position[0], victim.position[1]],
            Self::ai_weapon_range(mover, &self.item_tables),
        )
        .with_armament(
            Self::ai_assault_armament(mover, &self.item_tables, self.unit_inv.as_ref()),
            self.unit_inv.map_or(
                crate::logic::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
                |inv| inv.damage_fall_off_factor,
            ),
        );
        let point = |hex: usize| {
            let centre = sealed.hexes[hex].center;
            [centre[0], centre[1]]
        };
        let best = ai_node::pick_best(&candidates, |candidate, best| {
            comparator.prefers(kind, point(candidate), point(best))
        })?;
        if best == mover.hex {
            return None;
        }
        let path = field.path_to(sealed, best)?;
        if path.is_empty() {
            return None;
        }
        Some(path)
    }

    /// M12: the `v4` every `*HexComparator` computes at the top of its `operator()`, before the
    /// shared `if (v4 > 1) --v4`.
    ///
    /// Two branches, both the engine's and both proved on
    /// [`crate::logic::ai_node::HexComparator::person_range`]:
    ///
    /// * a PERSON sums the `range` column of the weapon in their hands and of the cartridge loaded
    ///   in it -- and scores **zero** with nothing loaded, because the engine's `je` skips the sum;
    /// * a VEHICLE's slot-7 answer overwrites that unconditionally (`sub_516690(sub_5B23E0(...))`),
    ///   and this port already presents a `tech.txt` row through
    ///   [`crate::logic::people::TechInfo::as_weapon`], so its `range` is taken directly.
    #[must_use]
    fn ai_weapon_range(placement: &PopulationPlacement, tables: &ItemTables) -> i32 {
        let Some((weapon, ammo)) = Self::body_weapon(placement, tables) else {
            return 0;
        };
        if placement.is_vehicle {
            return weapon.range;
        }
        ai_node::HexComparator::person_range(weapon.range, ammo.map(|ammo| ammo.range))
    }

    /// M12 (P1-17): how wide a disc a WALKING combat class may choose its firing cell from --
    /// `sub_59FD00`'s `sub_5B5280`/`sub_527720`/`sub_5B55B0`/`sub_5B56C0` chain, assembled out of
    /// this port's own numbers.
    ///
    /// The arithmetic itself is [`crate::logic::ai_node::walk_candidate_radius`], whose doc carries
    /// the disassembly. What this seam does is decide WHERE each of its five inputs comes from:
    ///
    /// | engine | here |
    /// |---|---|
    /// | `sub_5B5280` -- the body's move points | [`PopulationPlacement::current_mp`] |
    /// | `sub_527720(2*pi)` -- a full sweep, priced | [`crate::logic::ai_node::angle_mp`] with [`crate::logic::unit_inv::UnitInv::turn_threshold_radians`] (`8` MP on shipped data) |
    /// | `dword_703EA4` | [`crate::logic::unit_inv::UnitInv::mps_for_pose_change`] (`7`) |
    /// | `sub_5B55B0(id, mode)` -- one shot, in three fire modes | [`shot::mp_cost`] |
    /// | `sub_516510` -- the price of one hex | the body's own `mp_per_hex` snapshot, the same one a walked hex debits |
    ///
    /// ⚠️ **One deliberate deviation from [`shot::mp_cost`], and it is in the ORIGINAL's favour.**
    /// `sub_537EF0` (`0x537EF0`-`0x537F34`, read whole) divides `mp_to_shot` by
    /// `autoshot_mps_factor` for mode `2` with **no `qty_in_auto_shot > 1` gate**; `shot::mp_cost`
    /// adds that gate because the weapon TOOLTIP has it, and answers `None`. A `None` here would
    /// silently skip the middle rung of the ladder, so the division is redone directly for that one
    /// case, with `shot::AUTOSHOT_MP_FACTOR` -- the same constant, no new number.
    ///
    /// Without a `unit_inv.txt` (a test scene, a level loaded without assets) there is no reserve to
    /// compute and this answers `0`, which is the engine's own "choose no cell this turn".
    #[must_use]
    fn ai_walk_radius(&self, body: usize) -> i32 {
        let Some(placement) = self.population_placements.get(body) else {
            return 0;
        };
        let (Some(unit_inv), Some(movement)) = (self.unit_inv, placement.movement.as_ref()) else {
            return 0;
        };
        let full_turn_mp =
            ai_node::angle_mp(std::f32::consts::TAU, unit_inv.turn_threshold_radians());
        // `sub_5B55B0` on a body with nothing usable in its hands reserves nothing.
        let shot_mp =
            Self::body_weapon(placement, &self.item_tables).map_or([0; 3], |(weapon, _)| {
                let priced = |mode| {
                    shot::mp_cost(weapon, mode).unwrap_or_else(|| {
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "the engine's own `cvtdq2ps` on `mp_to_shot`"
                        )]
                        let aimed = weapon.mp_to_shot as f32;
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "the engine's own `cvttss2si` at 0x537F2F"
                        )]
                        let cost = (aimed / shot::AUTOSHOT_MP_FACTOR).trunc() as i32;
                        cost
                    })
                };
                // The ladder's own order: mode 0, then 2, then 1 (`0x59FD3E`/`0x59FD45`).
                [
                    priced(accuracy::FireMode::Aimed),
                    priced(accuracy::FireMode::Autoshot),
                    priced(accuracy::FireMode::Snapshot),
                ]
            });
        ai_node::walk_candidate_radius(
            placement.current_mp.unwrap_or(0),
            full_turn_mp,
            unit_inv.mps_for_pose_change,
            shot_mp,
            movement.mp_per_hex,
        )
        .radius
    }

    /// M12 (P1-17): what `AssaultHexComparator` finds in this body's hands --
    /// [`crate::logic::ai_node::AssaultArmament`], whose doc carries the disassembly for every field.
    ///
    /// Three sources, all of them already read by this port for other reasons:
    ///
    /// * a firearm with a cartridge -> `basic_damage` of both rows summed, and the CARTRIDGE's
    ///   `damage_falloff`. `sub_538050`/`sub_516A10(.., 5)` is [`Self::body_weapon`]'s own hand slot.
    /// * a grenade in the hands -> `strength / grenade_distance_factor` (`sub_527CC0`).
    ///   [`PopulationPlacement::strength`] carries the base column only -- the original's
    ///   `sub_516760` adds a live modifier this port does not model, which that field's own doc
    ///   already records -- so the throw comes out slightly short for an implanted body.
    /// * anything else, including **every vehicle**, -> `None` and the `5.0` tail. The engine's own
    ///   vehicle branch dereferences a null `this` twice and takes an access violation; not
    ///   reproduced, recorded in `oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    fn ai_assault_armament(
        placement: &PopulationPlacement,
        tables: &ItemTables,
        unit_inv: Option<&crate::logic::unit_inv::UnitInv>,
    ) -> ai_node::AssaultArmament {
        if placement.is_vehicle {
            return ai_node::AssaultArmament::None;
        }
        if let Some((weapon, Some(ammo))) = Self::body_weapon(placement, tables) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the column is an f32 in the original; this port parses it as an int"
            )]
            let falloff = ammo.damage_falloff as f32;
            return ai_node::AssaultArmament::Firearm {
                damage: weapon.basic_damage + ammo.basic_damage,
                falloff,
            };
        }
        // `sub_4FB390` type `4`. The hand group is the same one `carried::armed_slot` scans.
        let held = placement
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .find_map(|(_slot, item)| item.grenade(tables));
        match (held, placement.strength, unit_inv) {
            (Some(_), Some(strength), Some(inv)) if inv.grenade_distance_factor != 0.0 => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "the engine's own `cvtdq2ps` at 0x527CDE"
                )]
                let strength = strength as f32;
                ai_node::AssaultArmament::Grenade {
                    throw_distance: strength / inv.grenade_distance_factor,
                }
            }
            _ => ai_node::AssaultArmament::None,
        }
    }

    /// M9: draw this body's NEXT patrol point -- `thinkPatrol`'s "дошел до заданной точки -
    /// выбирает новую" (`sub_5A13D0`, tail read in full, recon note `0x5A13D0`).
    ///
    /// **The pick is uniformly random** -- the original builds the candidate set with `sub_55C270`
    /// (a `PathUtilsDetail::PassFieldCalcer` handed to slot 4 of the entity's vtable) and then calls
    /// `sub_5B54A0`, whose whole body is `vec[sub_510C20(len)]`: a uniform integer draw, no
    /// comparator. `HexComparator` and its four subclasses belong to `thinkAttack`, not here. That
    /// half is read and settled.
    ///
    /// **What bounds the set IS settled as of M10: the body's own hex budget** -- recon note
    /// `0x55D3B0`, and no longer a choice by analogy. `sub_55C270` hands its `PassFieldCalcer` to
    /// slot 4 of the entity's vtable, which is a double dispatch back into the calculator
    /// (`sub_55D3B0` for a person, `sub_55D4C0` for a vehicle); both then do
    /// `budget = moveStrategy->slot3()` -- `sub_581A90`/`sub_581B00`, the same
    /// [`crate::logic::movepoints::hex_budget`] the player's move-range outline is drawn from --
    /// and hand it to the wave `sub_55A080`, where it is the only limit in the loop
    /// (`dist <= budget` admits a cell, `dist == budget` marks the border).
    ///
    /// Two earlier readings are dead: `MPLimitDrv` does NOT bound the set (it is built only by
    /// `sub_5AD870`, the chain builder for a queued MOVE ACTIVITY, so it limits how far a body
    /// actually WALKS), and the `a4` argument that differs between the two call sites (`3` for the
    /// overlay, `0` here) is not the limit either -- it reaches the wave as `a4 & 1`, the flag that
    /// relaxes `sub_55AC80`'s occupancy test, not its distance test.
    ///
    /// ⚠️ Still unexplained by any of this: the `r4` live run had `loris` (an ordinary `patrol`
    /// body by data) crossing the whole map over three turns. Her budget is the same one that draws
    /// a move-range outline, so the bound above does not account for it.
    ///
    /// ⚠️ **What this replaces, and why it was wrong twice over.** Until M9 this filtered the
    /// candidates by [`PATROL_RADIUS`] and took the whole connected region (`reachable(u32::MAX)`).
    /// The radius is the group's ALERT range (`sub_596A40`, `22.0` for `PatrolEnemyNode` and `34.0`
    /// for `FixedEnemyNode`) and never chooses a destination; the unbounded region let a body pick
    /// a point across the map. Bounding by [`crate::logic::movepoints::hex_budget`] is the same
    /// number the player's own move-range outline is drawn from.
    ///
    /// `None` is "мне некуда ходить!!!" -- the empty set, on which the caller ends the turn.
    #[must_use]
    fn ai_patrol_draw(&mut self, body: usize) -> Option<usize> {
        let budget = self.body_budget_hexes(body);
        if budget == 0 {
            return None;
        }
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.population_placements.get(body)?;
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let candidates: Vec<usize> = field
            .reachable(budget)
            .filter(|&hex| hex != mover.hex)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        Some(candidates[self.rng.next_below(candidates.len() as u32) as usize])
    }

    /// M12 (P1-14): the cells of a trading bot's zone -- `sub_5B47D0(this + 32, 10, this + 40)`.
    ///
    /// `sub_598390` expands this ONCE, when the node is read, and the bot never leaves the result
    /// for the rest of the level. [`crate::logic::ai_node::candidate_disc`] is that function --
    /// already ported for the `fixed` leaf's post disc, half-open scan, real `sqrt` and all -- so
    /// this is a call and not a second implementation.
    #[must_use]
    fn bot_zone_cells(&self, zone: ai_bot::BotZone) -> Vec<usize> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let Some((cx, cy)) = grid.coords(zone.home) else {
            return Vec::new();
        };
        let (Ok(cx), Ok(cy)) = (i32::try_from(cx), i32::try_from(cy)) else {
            return Vec::new();
        };
        ai_node::candidate_disc((cx, cy), zone.radius, grid.width, grid.height)
            .into_iter()
            .filter_map(|(x, y)| grid.index(x, y))
            .collect()
    }

    /// M12 (P1-12): `sub_598AB0` -- event `5` of `CivilianNode`'s observer, "somebody hit ME".
    ///
    /// **This is the only sense a civilian has in the whole engine.** `sub_59AD60` decodes two
    /// event ids and no more: `5` (this) and `6` (a noise within `10.0` units, which makes the
    /// body start talking and changes no state at all). There is no death handler, no vision
    /// handler and no ally-alarm handler anywhere in the class, so until a bullet lands on a
    /// civilian it does not know a fight is happening.
    ///
    /// Raised only for bodies that actually run a `CivilianNode`; a hit on anybody else has no
    /// reader.
    ///
    /// ⚠️ **Only the SHOT path calls this.** A civilian caught by a grenade or an explosion is not
    /// told, because those paths do not resolve a single "who did this to me" body the way
    /// [`Self::fire_between`] does. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    fn note_civilian_hit(&mut self, shooter: usize, victim: usize) {
        if !matches!(
            self.population_placements.get(victim).map(|p| &p.behaviour),
            Some(ai_table::Behaviour::RandomNpc(_))
        ) {
            return;
        }
        let Some(faction) = self
            .population_placements
            .get(shooter)
            .and_then(|placement| turn::side_of_team(&placement.team))
            .map(turn::Side::code)
        else {
            return;
        };
        let Some(away) = self.civilian_away_from(victim, shooter) else {
            return;
        };
        if let Some(placement) = self.population_placements.get_mut(victim) {
            placement.civilian_hit = Some(ai_node::CivilianAttacker {
                faction,
                away,
                // `sub_597BA0` evaluated at the moment of the hit -- always false in this port,
                // see `AiWorld::civilian_weapon_nearby`.
                weapon_nearby: false,
            });
        }
    }

    /// M12 (P1-12): `CheckPoints` slot 3 for a `randomNPC(<n>)` body -- the point it is walking to,
    /// drawn on the spot if it has none yet.
    ///
    /// `wait` is always `false` here and that is measured, not defaulted: see
    /// [`crate::logic::checkpoints::CheckPoint`]. It is why the pause states `5`/`2` of
    /// `CivilianNode` are live code that the shipped `randomNPC` data can never trigger.
    fn civilian_point(&mut self, body: usize) -> Option<crate::logic::checkpoints::CheckPoint> {
        if let Some(point) = self
            .population_placements
            .get(body)
            .and_then(|placement| placement.civilian_point)
        {
            return Some(point);
        }
        self.civilian_next_point(body);
        self.population_placements
            .get(body)
            .and_then(|placement| placement.civilian_point)
    }

    /// M12 (P1-12): `CheckPoints` slot 5 -- `CircleCheckPoints::operator++` (`sub_523EF0`), a fresh
    /// draw in the square of `+-spread` around the cell this body was PLACED on.
    ///
    /// The engine's loop tests only the map bounds, so a drawn cell may well be unwalkable; that is
    /// caught downstream by the route coming back empty, which is exactly what makes state `3`
    /// re-draw up to ten times per attempt.
    fn civilian_next_point(&mut self, body: usize) {
        let spread = match self
            .population_placements
            .get(body)
            .map(|placement| &placement.behaviour)
        {
            Some(ai_table::Behaviour::RandomNpc(spread)) => *spread,
            _ => return,
        };
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        let (width, height) = (grid.width, grid.height);
        let Some(base) = self
            .population_placements
            .get(body)
            .and_then(|placement| grid.coords(placement.spawn_hex))
        else {
            return;
        };
        let drawn = crate::logic::checkpoints::CirclePoints::new(base, spread).draw(
            width,
            height,
            &mut self.rng,
        );
        let point = drawn.and_then(|drawn| {
            // Re-borrowed rather than held across the draw: `self.rng` is taken mutably above.
            let cell = self.grid.as_ref()?.index(drawn.cell.0, drawn.cell.1)?;
            Some(drawn.as_check_point(cell))
        });
        if let Some(placement) = self.population_placements.get_mut(body) {
            placement.civilian_point = point;
        }
    }

    /// M12 (P1-12): `sub_5993A0`'s projection -- this body's own cell in world XY plus
    /// `range * direction`, taken back to a cell by `sub_40E9F0`.
    ///
    /// `None` reproduces the engine's own three rejections in one: off the map, or a cell whose
    /// `+52` (the "occupied" word of the 56-byte grid record) is set.
    fn civilian_projected_cell(&self, body: usize, away: [f32; 3], range: i32) -> Option<usize> {
        let here = self.population_placements.get(body)?.hex;
        let (x, y) = self.grid.as_ref()?.coords(here)?;
        let world = crate::logic::hex::hex_to_world(x, y, 0.0);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own `cvtdq2ps` on the same int scalar"
        )]
        let range = range as f32;
        self.civilian_walkable(world[0] + range * away[0], world[1] + range * away[1])
    }

    /// M12 (P1-12): the same test for the fallback's integer `(dx, dy)` offset from the current
    /// cell -- `sub_5993A0`'s second half.
    fn civilian_offset_cell(&self, body: usize, dx: i32, dy: i32) -> Option<usize> {
        let here = self.population_placements.get(body)?.hex;
        let grid = self.grid.as_ref()?;
        let (x, y) = grid.coords(here)?;
        let x = usize::try_from(i64::try_from(x).ok()? + i64::from(dx)).ok()?;
        let y = usize::try_from(i64::try_from(y).ok()? + i64::from(dy)).ok()?;
        let cell = grid.index(x, y)?;
        self.civilian_cell_is_free(cell).then_some(cell)
    }

    /// A world point taken back to a cell index, refusing the ones the engine refuses.
    fn civilian_walkable(&self, wx: f32, wy: f32) -> Option<usize> {
        let cell = self.sealed_grid.as_ref()?.world_to_hex(wx, wy)?;
        self.civilian_cell_is_free(cell).then_some(cell)
    }

    /// The engine's `*(cells + 56 * index + 52) != 0` rejection, as this port spells it: a cell
    /// somebody already stands on.
    fn civilian_cell_is_free(&self, cell: usize) -> bool {
        !self.population_placements.iter().any(|placement| {
            placement.hex == cell && !placement.health.is_some_and(|health| health.is_dead())
        })
    }

    /// M12 (P1-12): the body scan of `sub_598550` -- the first LIVING body whose faction code is in
    /// this civilian's grudge mask and which it can actually shoot at from here.
    ///
    /// The engine's own test is `sub_516670(entity) & *(node + 56)` followed by `sub_528330`, a
    /// can-I-hit-it question; [`Self::ai_can_fire`] is this port's nearest equivalent and is the
    /// same one every other node uses.
    fn civilian_hostile_in_sight(&self, body: usize, factions: u32) -> Option<usize> {
        if factions == 0 {
            return None;
        }
        self.population_placements
            .iter()
            .enumerate()
            .position(|(index, placement)| {
                index != body
                    && !placement.health.is_some_and(|health| health.is_dead())
                    && turn::side_of_team(&placement.team)
                        .is_some_and(|side| side.code() & factions != 0)
                    && self.ai_can_fire(body, index)
            })
    }

    /// M11: the world point of a hex INDEX, for the two distance tests the assault node's inputs
    /// rest on ([`ALERT_RADIUS`] and [`NEAR_MISS_RADIUS`]).
    ///
    /// `z` is `0.0`: both engine tests square three differences, but every cell this is asked about
    /// is a floor cell on the same level as the body asking, and this port has no per-cell height
    /// to feed the third term. Said out loud because it is a simplification, not a reading.
    #[must_use]
    fn hex_world_point(&self, hex: usize) -> Option<[f32; 3]> {
        let (x, y) = self.grid.as_ref()?.coords(hex)?;
        Some(crate::logic::hex::hex_to_world(x, y, 0.0))
    }

    /// M11: `sub_5A44A0` -- "в меня стреляли", raised on every body a shot came near.
    ///
    /// PROVED BY DISASSEMBLER (`0x5A44A0`, the flag's only writer, read whole): the body remembers
    /// the SHOOTER's cell when the shot landed within [`NEAR_MISS_RADIUS`] of it **or** it was the
    /// shot's own target, and never when the shooter is itself.
    ///
    /// The one part of that function this cannot do here is its state gate (`2 <= state <= 4`
    /// refuses the write) -- see [`PopulationPlacement::shot_at_from`];
    /// [`crate::logic::ai_turn::AiSide`] applies it, because it is the only place that can see the
    /// node's state.
    ///
    /// Only an assault node ever reads the flag, so raising it on every body is harmless and keeps
    /// this out of the business of guessing which class a body has.
    fn note_shot_landed(&mut self, shooter: usize, impact: [f32; 3], target: Option<usize>) {
        let Some(shooter_hex) = self.body_hex(shooter) else {
            return;
        };
        let noticed: Vec<usize> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|(index, placement)| {
                *index != shooter
                    && !placement.health.is_some_and(|health| health.is_dead())
                    && (target == Some(*index)
                        || distance3(placement.position, impact) < NEAR_MISS_RADIUS)
            })
            .map(|(index, _)| index)
            .collect();
        for index in noticed {
            self.population_placements[index].shot_at_from = Some(shooter_hex);
        }
    }

    /// M9: the route to a patrol point already drawn -- `thinkPatrol`'s "идем в заданную точку".
    ///
    /// `None` is the original's empty-route case (`sub_55C2E0` returning nothing), on which it puts
    /// the stored point back where the body stands instead of ending the turn.
    #[must_use]
    fn ai_patrol_path(&mut self, body: usize, target: usize) -> Option<Vec<usize>> {
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.population_placements.get(body)?;
        if mover.hex == target {
            return None;
        }
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let sealed = self.sealed_grid.as_ref()?;
        let path = field.path_to(sealed, target)?;
        if path.is_empty() {
            return None;
        }
        Some(path)
    }

    /// The move-range budget IN HEXES of an arbitrary body -- [`Self::overlay_anchor_budget_hexes`]
    /// for a body named by index rather than by whatever the overlay is anchored on.
    ///
    /// Out of combat the original's own short-circuit makes every reachable hex accessible
    /// (`sub_530530`), which is why the combat test comes first here too.
    #[must_use]
    fn body_budget_hexes(&self, body: usize) -> u32 {
        if !self.combat_mode {
            return u32::MAX;
        }
        let Some(placement) = self.population_placements.get(body) else {
            return 0;
        };
        let Some(movement) = placement.movement.as_ref() else {
            // A body with no movement snapshot at all -- a vehicle, until M9's tech work lands.
            return 0;
        };
        movepoints::hex_budget(
            placement.current_mp.unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// M7.3: the mirror image -- the reachable hex that gets `body` FURTHEST from `from`, which is
    /// what a panicking body does (`sub_5B8C20`: flee builds a candidate list and queues a move).
    #[must_use]
    fn ai_route_away_from(&self, body: usize, from: usize) -> Option<(usize, Vec<usize>)> {
        self.ai_route(body, from, false)
    }

    /// The shared body of the two: score every reachable hex by its distance to `other` and take
    /// the extreme, `toward` deciding which end.
    #[must_use]
    fn ai_route(&self, body: usize, other: usize, toward: bool) -> Option<(usize, Vec<usize>)> {
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.population_placements.get(body)?;
        let anchor = Vec3::from_array(self.population_placements.get(other)?.position);
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let distance =
            |hex: usize| Vec3::from_array(sealed.hexes[hex].center).distance_squared(anchor);
        // Every hex the field can reach at all. The move-point budget is applied by
        // `MovingBody::start` afterwards, exactly as it is for the player's own click: the route
        // may be longer than this turn's points and is then walked as far as they go.
        let candidates = field.reachable(u32::MAX).filter(|&hex| hex != mover.hex);
        let best = if toward {
            candidates.min_by(|&a, &b| {
                distance(a)
                    .partial_cmp(&distance(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        } else {
            candidates.max_by(|&a, &b| {
                distance(a)
                    .partial_cmp(&distance(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        }?;
        // Standing still is not a move: if nothing reachable improves on where the body already
        // stands, there is no route in the sense the node means.
        let here = distance(mover.hex);
        let improved = if toward {
            distance(best) < here
        } else {
            distance(best) > here
        };
        if !improved {
            return None;
        }
        let path = field.path_to(sealed, best)?;
        if path.is_empty() {
            return None;
        }
        Some((best, path))
    }

    /// M7.1 test/capture hook: ends the current side's turn the same way `Enter` would -- the request
    /// goes to the seated player, and ONE frame of the driver is pumped, which is exactly what the
    /// next [`GpuScene::tick`] would have done. Mirrors [`Self::debug_start_move`]'s existing "drive
    /// the real path, not a re-implementation of it" convention.
    ///
    /// A caller that wants to reach a particular side still has to call this repeatedly: a computer
    /// side plays out in its own frame (`turn_ring::ComputerPlayer`), so one call moves the turn on
    /// by one side, not to the player's own next turn.
    pub fn debug_end_turn(&mut self) {
        self.turn_ring.end_turn_current();
        self.pump_turn_ring();
    }

    /// M5.6: the side whose turn it currently is -- [`Self::turn_ring`]'s own read, for a
    /// test/capture that wants to assert turn order without going through [`Self::on_event`].
    /// `None` before the driver's sentinel frame, and for a side code no [`turn::Side`] names.
    #[must_use]
    pub fn current_turn_side(&self) -> Option<turn::Side> {
        self.turn_ring
            .current_side_code()
            .and_then(turn::Side::from_code)
    }

    /// Clears [`Self::selected`], if anything was selected -- `Self::on_event`'s `Escape` handler
    /// is the only caller today. NOT called from a click on the selection itself
    /// ([`CursorManager::Null`]'s arm in [`Self::handle_tactical_click`] is deliberately empty, not
    /// a `self.deselect()`) -- the task brief describes only "target == selected -> idx 0 (Null)",
    /// a no-op cursor manager, with no click-to-deselect behaviour documented anywhere in the
    /// original's own chain; an earlier revision of this doc comment claimed `Null` used this
    /// method too, which was never true of the code.
    fn deselect(&mut self) {
        if self.selected.take().is_some() {
            eprintln!("kdr level {}: selection cleared", self.level_name);
        }
    }

    /// The straight-line distance, in world units, from [`Self::population_placements`]`[index]`
    /// to the nearest OTHER placement -- the exact measurement
    /// `docs/bugs/2026-08-01-overlapping-characters.md`'s closing checklist asks for
    /// ("расстояние между выделенным телом и ближайшим соседом"). `None` only when `index` is out
    /// of range or this is the only body on the level.
    #[must_use]
    fn nearest_neighbor_distance(&self, index: usize) -> Option<f32> {
        let target = self.population_placements.get(index)?.position;
        self.population_placements
            .iter()
            .enumerate()
            .filter(|&(other, _)| other != index)
            .map(|(_, placement)| {
                let [dx, dy, dz] = [
                    placement.position[0] - target[0],
                    placement.position[1] - target[1],
                    placement.position[2] - target[2],
                ];
                (dx * dx + dy * dy + dz * dz).sqrt()
            })
            .fold(None, |nearest: Option<f32>, distance| {
                Some(nearest.map_or(distance, |current| current.min(distance)))
            })
    }

    /// The [`Self::population_placements`] index of the `slot`-th (1-based) player-team body, in
    /// placement order -- [`Self::select_squad_slot`]'s own lookup. `None` for `slot == 0` or a
    /// slot past however many player-team bodies this level actually placed.
    ///
    /// Ordering by [`Self::population_placements`] rather than [`Self::squad`]`.members` is a
    /// deliberate choice: the latter has no `hex` of its own to select BY at all (`SquadMember`'s
    /// own doc lists exactly what a squad member carries across a level transition, and a
    /// position/hex is not part of it) -- this level's OWN placement list is the only thing this
    /// scene holds that ties a squad member to a clickable, world-positioned body.
    #[must_use]
    fn squad_member_index(&self, slot: usize) -> Option<usize> {
        if slot == 0 {
            return None;
        }
        self.population_placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            .nth(slot - 1)
            .map(|(index, _)| index)
    }

    /// `Shift+1..8`: selects squad slot `slot` (1-based) -- [`Self::squad_member_index`]'s own
    /// doc explains what "slot" means here. Pressing the SAME slot a second time in a row (the
    /// task brief's own requirement) centers the camera on it instead of re-selecting it, matching
    /// the original's "цифры 1..8 — i-й слот отряда, причём повторное нажатие по уже выделенному
    /// центрирует камеру".
    fn select_squad_slot(&mut self, slot: usize) {
        let Some(index) = self.squad_member_index(slot) else {
            eprintln!("kdr level {}: squad slot {slot} is empty", self.level_name);
            return;
        };
        if self.selected == Some(index) {
            if let Some(placement) = self.population_placements.get(index) {
                self.center_camera_on(placement.position);
            }
        } else {
            self.select(index);
        }
    }

    /// `Tab`: selects the NEXT of the six squad slots after [`Self::selected`], wrapping around --
    /// the task brief's own "Tab — следующий по шести слотам". Selects the first slot outright
    /// when nothing is selected yet, or the current selection is not a squad member at all (a
    /// possessed non-player body, in `possess_any` mode) -- `Tab` always lands ON a squad member
    /// rather than refusing to act just because the CURRENT selection is not one.
    fn cycle_squad_selection(&mut self) {
        let members: Vec<usize> = self
            .population_placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            .map(|(index, _)| index)
            .collect();
        let Some(&first) = members.first() else {
            return;
        };
        let next = self
            .selected
            .and_then(|current| members.iter().position(|&member| member == current))
            .map_or(first, |position| members[(position + 1) % members.len()]);
        self.select(next);
    }

    /// Puts a single world point in the middle of the view -- `Space` and
    /// `Self::select_squad_slot`'s "press the same slot twice" behaviour, and the original's
    /// `Cameraman::MoveTo` (`sub_494300`) through [`Camera::focus_on`].
    ///
    /// ⭐ M8 (camera block) FIX. This used to be
    /// `self.camera = Camera::from_bounds(&obb_from_points(&[Point3(position)]))` -- a whole camera
    /// rebuilt from a DEGENERATE one-point OBB, whose `bounds_radius` floors at `1.0` and therefore
    /// framed the point from `2.2` units away, i.e. INSIDE the soldier, with `yaw` reset to `0` and
    /// `pitch` to -30°. That is the "не могу нормально приблизить камеру и сфокусироваться на
    /// хакере" of the 2026-08-11 live run. [`Camera::focus_on`] instead parks the eye
    /// [`Camera::FOCUS_DISTANCE`] (the original's own `11.0`) away along the CURRENT heading.
    fn center_camera_on(&mut self, position: [f32; 3]) {
        self.center_camera_on_over(position, Camera::LOOK_AT_SECONDS);
    }

    /// [`Self::center_camera_on`] with the flight duration spelled out — `seconds == 0.0` arriving
    /// at once, for the capture hooks that have no frame loop to advance a flight with.
    fn center_camera_on_over(&mut self, position: [f32; 3], seconds: f32) {
        let target = glam::Vec3::from_array(position);
        let direction = self.focus_direction_for(target);
        self.camera.focus_on(target, direction, seconds);
        // M5.4 CRITICAL FIX: a pose change outside `Self::tick`'s own before/after compare --
        // see `Self::cursor_pick_dirty`'s own doc for the full list of invalidation sites.
        self.cursor_pick_dirty = true;
    }

    /// ⭐ M8 (camera block, A3): which way the camera should look at `target` — this scene's wiring
    /// of [`crate::logic::camera_focus::choose_focus_direction`], the original's `sub_4939E0`.
    ///
    /// The search itself is pure and lives in `logic/`; what this supplies is the one thing it
    /// cannot know, the clearance measurement. The original casts from the target toward each
    /// candidate camera position in two collision worlds; this port casts in the one it has
    /// ([`Self::world_trace`], the same real-triangle trace the cursor picker uses), capping the cast
    /// at [`crate::logic::camera_focus::UNOBSTRUCTED_DISTANCE`] because anything past it already
    /// scores as unobstructed.
    ///
    /// With no world trace loaded there is nothing to be blocked BY, so every candidate ties and the
    /// search keeps the side the camera is already on — the same answer the old
    /// keep-the-current-heading code gave, and the reason a trace-less test level does not suddenly
    /// swing its camera.
    fn focus_direction_for(&self, target: glam::Vec3) -> glam::Vec3 {
        let eye = self.camera.position();
        let trace = &self.world_trace;
        camera_focus::choose_focus_direction(eye, target, |candidate| {
            trace
                .cast(
                    target.to_array(),
                    candidate.to_array(),
                    camera_focus::UNOBSTRUCTED_DISTANCE,
                )
                .map(|hit| hit.distance)
        })
    }

    /// The level's horizontal extent for [`Camera::clamp_to_level`], computed from
    /// [`Self::grid`]'s hex centres on first use and cached in [`Self::grid_world_extent`].
    ///
    /// Hex CENTRES, not a padded box: the original bounds the point 15 units ahead of the eye by the
    /// grid's own integer dimensions, and a centre-derived box is the closest thing this port's
    /// parsed grid offers to those. Half a hex of slack either way is far below the 15-unit probe
    /// distance that dominates the clamp.
    fn level_world_extent(&mut self) -> Option<[f32; 4]> {
        if let Some(extent) = self.grid_world_extent {
            return Some(extent);
        }
        let grid = self.grid.as_ref()?;
        let mut extent = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for hex in &grid.hexes {
            let [x, y, _] = hex.center;
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            extent[0] = extent[0].min(x);
            extent[1] = extent[1].min(y);
            extent[2] = extent[2].max(x);
            extent[3] = extent[3].max(y);
        }
        if extent[0] > extent[2] || extent[1] > extent[3] {
            return None;
        }
        self.grid_world_extent = Some(extent);
        Some(extent)
    }

    /// ⭐ M8 (camera block): the ONE `LookAt` the original issues when an activity the player is
    /// meant to WATCH begins — `kdgame.exe:sub_5B8B80`:
    ///
    /// ```text
    /// if (this[8] && this[9]) {                 ; shown, and not aimed at yet
    ///     pos = entity position (sub_546990)
    ///     sub_523EA0(pos, 0x3E4CCCCD)           ; LookAt(pos, 0.2)
    ///     this[9] = 0                           ; ...exactly once
    /// }
    /// return (now - this[4]) <= 1.0             ; then hold for a second
    /// ```
    ///
    /// 🔴 **This corrects a recon claim.** `docs/audit/m8/recon-camera.md` §7.6 read the camera's
    /// tracking as `PoL::CamFollowAct` (`sub_633E20`) repeating `MoveTo(body, 0.5)` along the walk.
    /// It is not: `sub_633E20` is a `.act` SCRIPT command (its target may be an entity, a named
    /// point or a body, and it stamps its own completion time), and this port has no script runtime
    /// to drive it. The tactical camera does not track a moving body at all — it turns to look at it
    /// once, when the activity starts, and then stays put.
    ///
    /// `shows_move_of` (`sub_52AB50`) is `this[8]`: a move the player cannot see is not looked at.
    fn look_at_shown_activity(&mut self, index: usize) {
        let Some(position) = self
            .population_placements
            .get(index)
            .map(|placement| placement.position)
        else {
            return;
        };
        self.center_camera_on(position);
    }

    /// ⭐ M8 (camera block): one frame of `kdgame.exe:sub_402CF0`, the original's ENTIRE camera
    /// input — arrows pan, `PageUp`/`PageDown` tilt, `Shift` swaps both for rotation and zoom, the
    /// cursor scrolls at the screen edge, the middle button drags the scene and the right button
    /// orbits.
    ///
    /// The table lives in [`crate::logic::camera_input`]; this is the half that needs a camera and
    /// a frame size. Commands are applied in the order the original issues them, each one seeing the
    /// camera the previous one left — that is why the original does not sum two held arrows into a
    /// single vector, and neither does this.
    ///
    /// ⚠️ `-freelook` keeps this port's own fly-around ([`Camera::update`]) instead: it is a debug
    /// mode the original has no equivalent of, and giving it the original's ground-locked panning
    /// would remove the only way to inspect geometry from an arbitrary angle.
    fn drive_camera_input(&mut self, dt_seconds: f32) {
        let cursor_delta = std::mem::replace(&mut self.cursor_delta, (0.0, 0.0));
        // ⭐ M8 (A): in mode `2` the bone owns the pose. `sub_402CF0` does not fall through to the
        // free camera there either -- at mode `2` it routes the mouse into `sub_4B8410`/`sub_4B8460`
        // (tilt and turn AROUND the bone), which this port has not read, so the mode is currently
        // look-only. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
        if self.camera.attached_body().is_some() {
            return;
        }
        // ⭐ `if (byte_6F1001 != 0 && ...)` at `0x402E5F` — the gate the session's screen openers
        // clear with `sub_522510(0)`. The delta above is consumed either way, exactly as the
        // original consumes the mouse state before the test.
        if !self.screens.gates().camera_input {
            return;
        }
        if self.free_look_enabled {
            self.camera.update(self.pressed.input(), dt_seconds);
            return;
        }
        let (width, height) = (self.frame_size.0 as f32, self.frame_size.1 as f32);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let mouse = camera_input::CameraMouse {
            dx_fraction: cursor_delta.0 / width,
            dy_fraction: cursor_delta.1 / height,
            cursor: self.cursor_screen.unwrap_or((width * 0.5, height * 0.5)),
            middle_down: self.held_mouse_buttons.2,
            orbit_down: self.held_mouse_buttons.1,
            zoom_drag_down: self.held_mouse_buttons.0,
        };
        let commands = camera_input::camera_commands(
            self.pressed.camera_keys(),
            mouse,
            (width, height),
            dt_seconds,
            self.camera.camera_speed(),
        );
        for command in commands {
            match command {
                CameraCommand::Pan {
                    right,
                    forward,
                    zoom,
                } => self.camera.pan(right, forward, zoom),
                CameraCommand::Rotate { delta, kind } => match kind {
                    RotationKind::OrbitPitch => self.camera.orbit_pitch(delta),
                    RotationKind::OrbitYaw => self.camera.orbit_yaw(delta),
                    RotationKind::PitchInPlace => self.camera.pitch_in_place(delta),
                    RotationKind::YawInPlace => self.camera.yaw_in_place(delta),
                },
            }
        }
    }

    /// ⭐ M8 (camera block, A4/A5): one frame of the two things the original does to the camera after
    /// the player is finished moving it — re-aim the orbit at whatever the view is pointing at
    /// (`sub_4C56C0`, through [`Camera::aim_orbit_at`]) and pull the view back inside the level
    /// (`sub_4C5C40`, through [`Camera::clamp_to_level`]).
    ///
    /// `true` when the camera ended up somewhere else than it started, so the caller can invalidate
    /// the cursor pick.
    ///
    /// Order matters and matches the original's: the clamp runs at the END of the camera's own input
    /// function, after everything that could have moved it.
    fn settle_camera(&mut self) -> bool {
        // M8 (A): neither of these two belongs to the bone camera. `sub_4C56C0` re-aims the ORBIT
        // pivot and `sub_4C5C40` pulls the ORBIT back inside the level; mode `2` has no orbit at
        // all -- its whole pose comes from `sub_4B84E0`.
        if self.camera.attached_body().is_some() {
            return false;
        }
        let before = self.camera.pose();
        if let Some(distance) = self.distance_to_view_target() {
            self.camera.aim_orbit_at(distance);
        }
        if let Some([min_x, min_y, max_x, max_y]) = self.level_world_extent() {
            self.camera.clamp_to_level(min_x, min_y, max_x, max_y);
        }
        self.camera.pose() != before
    }

    /// How far ahead the thing the camera is looking AT actually is — the measurement
    /// [`Camera::aim_orbit_at`] wants, traced along the view with the same world trace the cursor
    /// picker uses. `None` when the view hits nothing at all (looking at the sky), which leaves the
    /// orbit distance alone rather than inventing a pivot.
    fn distance_to_view_target(&self) -> Option<f32> {
        self.world_trace
            .cast(
                self.camera.position().to_array(),
                self.camera.forward().to_array(),
                Camera::MAX_ORBIT_DISTANCE,
            )
            .map(|hit| hit.distance)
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

/// M8.3: `Scripts/Logic/str_res.txt`, the text every message key resolves through.
///
/// Unreadable is not fatal, for the same reason a missing font is not: the table only decides what
/// the messages SAY, and `sub_5230E0` itself answers with a blank for anything it cannot find.
fn load_string_table(assets: &Assets) -> crate::logic::str_res::StringTable {
    match crate::logic::tables::load_logic_table(assets, "str_res") {
        Ok(table) => crate::logic::str_res::StringTable::from_table(&table),
        Err(error) => {
            eprintln!("kdr: no str_res.txt, every message will be blank: {error}");
            crate::logic::str_res::StringTable::default()
        }
    }
}

/// M8.4 ≙ `WidgetFactory::Load("GameScreen")` (`sub_48B4D0`) plus the picture and font loads the
/// eight widget constructors do: the HUD, its art, and every face it names.
///
/// A missing table, picture or font is NOT a load failure. The original would have no interface at
/// all without them, but this port drew nothing over the frame for eight milestones and every
/// other subsystem still works; refusing to open a level because one `.tga` is gone would turn a
/// cosmetic gap into an unplayable one. Every reason goes to the log and the scene runs bare.
///
/// [`MESSAGE_FACE`] is loaded whether or not the HUD names it, because the message pane is this
/// port's own overlay and has no widget to ask for its font.
fn load_interface(
    assets: &Assets,
    strings: &crate::logic::str_res::StringTable,
) -> (
    Option<crate::level::hud::Hud>,
    BTreeMap<String, crate::logic::interface::Screen>,
    crate::level::ui::UiResources,
    crate::model::font_mgr::FontMgr,
    crate::logic::hidden_movement_screen::FormMgr,
) {
    use crate::level::ui;
    use crate::logic::interface::Screen;
    use crate::model::font::Font;
    use crate::model::font_mgr::FontMgr;

    let mut resources = ui::UiResources::new();
    let mut fonts = FontMgr::new();
    let load_face = |name: &str, fonts: &mut FontMgr, resources: &mut ui::UiResources| {
        if fonts.is_resolved(name) {
            return;
        }
        // `FontMgr::Get` builds `fonts/<name>.mlf` itself (`sub_4B9130`); resolving it through the
        // overlay index is what lets a mod ship its own face.
        let path = assets.asset(&FontMgr::path(name));
        let font = match std::fs::read(&path) {
            Ok(bytes) => match Font::parse(name, &bytes) {
                Ok(font) => Some(font),
                Err(error) => {
                    eprintln!("kdr: interface font unreadable: {error}");
                    None
                }
            },
            Err(error) => {
                eprintln!("kdr: no interface font ({}): {error}", path.display());
                None
            }
        };
        if let Some(font) = font.clone() {
            resources.insert_font(name, font);
        }
        fonts.insert(name, font);
    };
    load_face(MESSAGE_FACE, &mut fonts, &mut resources);

    let sheet = |stem: &str| -> Option<Screen> {
        let path = assets.screen_file(stem);
        match std::fs::read(&path) {
            Ok(bytes) => match Screen::parse(&format!("{stem}.txt"), &bytes) {
                Ok(mut screen) => {
                    // `sub_48C2B0`: every `tip` cell is a string-resource KEY, resolved at load.
                    screen.resolve_tips(strings);
                    Some(screen)
                }
                Err(error) => {
                    eprintln!("kdr interface: {stem} unreadable: {error}");
                    None
                }
            },
            Err(error) => {
                eprintln!("kdr interface: no {} ({error})", path.display());
                None
            }
        }
    };

    // ≙ `sub_461C70`: the HUD is FOUR sheets, not one -- `GameScreen.txt` plus the three nested
    // `Dialog`s its constructor news (`MessageWindow`, six `PersonIconMgr::Monitor`, and the
    // vehicle monitor this port has no seated body to fill).
    let hud = match (
        sheet(HUD_SCREEN),
        sheet(MONITOR_SCREEN),
        sheet(MESSAGE_SCREEN),
    ) {
        (Some(screen), Some(monitor), Some(message)) => {
            Some(crate::level::hud::Hud::new(screen, &monitor, message))
        }
        (screen, monitor, message) => {
            eprintln!(
                "kdr interface: no HUD (GameScreen={} PersonMonitor={} MessageWindow={})",
                screen.is_some(),
                monitor.is_some(),
                message.is_some(),
            );
            None
        }
    };

    // M8 block 4, part B: the five other in-game screens, as frames.
    let mut in_game_screens: BTreeMap<String, Screen> = BTreeMap::new();
    for stem in IN_GAME_SCREENS {
        if let Some(screen) = sheet(stem) {
            in_game_screens.insert((*stem).to_owned(), screen);
        }
    }

    // ⭐ M8 block 9 ≙ `sub_461C70`'s call to `sub_473E10`: the level's screen factory builds the
    // hidden-movement curtain alongside every other in-game screen. It is NOT one of
    // `IN_GAME_SCREENS` because it is not a frame the player opens -- it is assembled
    // (`HiddenMovementScreen::new` pulls the bar out of the child list) and driven by the form
    // machine, not by `Screens::show` alone.
    let forms = crate::logic::hidden_movement_screen::FormMgr::new(
        sheet(HIDDEN_MOVEMENT_SCREEN)
            .map(crate::logic::hidden_movement_screen::HiddenMovementScreen::new),
    );

    let mut census = ui::ScreenAssets::default();
    if let Some(hud) = hud.as_ref() {
        census = hud.assets();
    }
    for screen in in_game_screens.values() {
        let more = ui::screen_assets(screen);
        census.pictures.extend(more.pictures);
        census.fonts.extend(more.fonts);
    }
    if let Some(curtain) = forms.screen() {
        let more = curtain.assets();
        census.pictures.extend(more.pictures);
        census.fonts.extend(more.fonts);
    }
    for face in &census.fonts {
        load_face(face, &mut fonts, &mut resources);
    }
    let mut missing = 0usize;
    for logical in &census.pictures {
        match assets.texture_rgba(logical) {
            Ok(image) => resources.insert_picture(logical, image),
            Err(_) => missing += 1,
        }
    }
    eprintln!(
        "kdr interface: hud={} screens={} curtain={} pictures={}/{} fonts={}",
        hud.is_some(),
        in_game_screens.len(),
        forms.screen().is_some(),
        resources.picture_count(),
        census.pictures.len(),
        resources.font_count(),
    );
    if missing > 0 {
        eprintln!("kdr interface: {missing} interface picture(s) did not load");
    }
    (hud, in_game_screens, resources, fonts, forms)
}

/// Portraits the person monitors will need on this level.
///
/// The static census `ui::screen_assets` does not see them: `icon` in `PersonMonitor.txt` has
/// `static_states = 0`; the runtime (`sub_4682A0`) sets the picture.  The original loads it at the
/// moment it builds the path; the port loads all of them up front at level load — the same
/// pictures, just before the first frame, and there are not many.
fn load_portraits(
    assets: &Assets,
    placements: &[PopulationPlacement],
    resources: &mut crate::level::ui::UiResources,
) {
    use crate::level::hud::portrait_path;
    use crate::level::hud::PortraitState;

    let mut paths = BTreeSet::new();
    for placement in placements {
        if placement.team != crate::logic::squad::PLAYER_TEAM || placement.is_vehicle {
            continue;
        }
        let normal = portrait_path(&placement.sys_name, PortraitState::Normal);
        if !normal.is_empty() {
            paths.insert(normal);
        }
        let dead = portrait_path(&placement.sys_name, PortraitState::Dead);
        if !dead.is_empty() {
            paths.insert(dead);
        }
    }
    let mut missing = 0usize;
    for logical in &paths {
        match assets.texture_rgba(logical) {
            Ok(image) => resources.insert_picture(logical, image),
            Err(_) => missing += 1,
        }
    }
    if missing > 0 {
        eprintln!("kdr interface: {missing} portrait(s) did not load");
    }
}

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
    /// M5.8: the `Scripts/pol/unit_inv.txt` constants this load read, handed back so
    /// [`GameScene::set_gait`] can REPRICE a body's hex (`sub_583730`) without re-reading the file
    /// or keeping the whole table set alive. `None` under exactly the condition every placement's
    /// `movement` is `None` for: the file itself failed to load.
    ///
    /// A `Copy` struct of eleven `f32`s ([`crate::logic::unit_inv::UnitInv`]) -- cheap enough to
    /// hand up by value, which is why this is a scene-level field rather than a per-placement copy.
    unit_inv: Option<unit_inv::UnitInv>,
    /// M5.9: both stance blocks' resolved clip pools per placed body, parallel to `placements` --
    /// `None` for every body no species backs (a vehicle, a trader, a failed skin). This is what
    /// [`GameScene::set_stance`] hands the renderer when a body crouches or stands up
    /// (`sub_449800`); see [`BodyPools`]'s own doc.
    stance_pools: Vec<Option<BodyPools>>,
    /// M7.8: the item tables this load read, handed up so the SCENE can own them. A carried item
    /// keeps a `sys_name` (`crate::logic::carried`), and resolving one back to a record needs the
    /// tables alive for the whole level -- they used to die with this function.
    item_tables: ItemTables,
    /// M7.2: `alignment.txt`, handed up for the same reason: the AI asks it every frame of every
    /// computer turn ([`GameScene::alignment`]).
    alignment: alignment::Alignment,
    /// M7.3: `panic.txt`, likewise ([`GameScene::panic_table`]).
    panic_table: panic::PanicTable,
}

/// M7.2: `Scripts/Spawn/ai.txt` -- outside `Scripts/Logic/`, like the spawn tables it keys off.
const AI_TABLE_LOGICAL_PATH: &str = "Scripts/Spawn/ai.txt";
/// M7.2: the faction graph.
const ALIGNMENT_LOGICAL_PATH: &str = "Scripts/Logic/alignment.txt";
/// M7.3: the morale-to-panic-state distribution.
const PANIC_LOGICAL_PATH: &str = "Scripts/Logic/panic.txt";

/// Read one shipped table through the asset overlays, or diagnose why not.
///
/// The three M7 tables have no loader of their own: each module parses BYTES, deliberately, so that
/// its tests never touch a disk. This is the one place that turns a logical path into bytes for
/// them, and a missing file is a diagnostic rather than a failed level -- the same rule every other
/// optional table in `load_population` follows.
fn read_table_bytes(
    assets: &Assets,
    logical: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<Vec<u8>> {
    let path = assets.asset(logical);
    match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            diagnostics.insert(format!("population: {logical} unreadable ({error})"));
            None
        }
    }
}

/// Upper bound for a per-body clip-RNG seed draw ([`Lehmer::next_below`]) -- comfortably under the
/// generator's own domain (`crate::logic::rng`'s private modulus, `2^31 - 2`), so the draw can
/// never reach `next_below`'s rejection loop pathologically. [`Lehmer::new`] folds any `u32` seed
/// into its valid range regardless, so this only needs to spread seeds widely, not cover the full
/// `u32` space.
const SEED_DRAW_RANGE: u32 = 1_000_000_000;

/// M7.4: every MOVE checkbox of the hidden-movement mask, lit.
///
/// Not the default (see [`GameScene::hidden_movement_checkboxes`]) -- this is what a caller passes
/// to [`GameScene::debug_set_hidden_movement`] to WATCH the AI move instead of having its turn play
/// out at once.
#[allow(dead_code)]
///
/// See [`GameScene::hidden_movement_checkboxes`] for why this port picks a default at all and why
/// it picks this one. The SHOOT bits are deliberately absent: the matcher never reads one
/// (`crate::logic::hidden_movement`'s own doc -- that is the shipped defect, not an omission here).
const ALL_MOVES_SHOWN: u32 = hidden_movement::ENEMY_MOVE
    | hidden_movement::FRIEND_MOVE
    | hidden_movement::NEUTRAL_MOVE
    | hidden_movement::TECH_CREWED
    | hidden_movement::TECH_EMPTY;

/// M7.2: the `alignment.txt` faction a body of [`turn::Side::Player`] fights for.
///
/// See [`PopulationPlacement::subteam`] for why this is assigned by SIDE rather than read out of
/// `ai.txt` like every other faction, and what evidence there is for it.
const PLAYER_SUBTEAM: &str = "player";

/// The cone angle `fire_at_cursor` prices its shots at.
///
/// ⚠️ The port's own number. `accuracy::shot_accuracy`'s cone gate takes it, and where the ORIGINAL
/// reads it from is unresolved -- a narrow cone is the honest neutral choice, because a wide one
/// makes `cone_radius` negative and silently disables the gate.
const SHOT_CONE_ANGLE_DEGREES: f32 = 1.0;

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
/// (`PlacedCharacterInstance::facing_degrees`) is
/// [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`] copied verbatim. **This file
/// performs no facing conversion of its own any more.** The clock hour became a stored angle where
/// the original converts it, inside the `direction` tokenizer
/// (`crate::logic::spawn_runtime::parse_direction_arcs`, `sub_54A140`'s disassembled
/// `-(h + 6) * 30`); converting here instead is what let a squad member's "no direction data"
/// sentinel be re-read as twelve o'clock, see `docs/bugs/2026-08-04-walking-sideways.md`.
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
///
/// # `-give` (M5.7)
///
/// `give` is [`DebugOptions::give`]'s value, resolved once against [`ItemTables`] up front
/// (`hold::resolve`) rather than per body. Every body whose OWN `hands` resolution
/// ([`hold::held_item`]) is `Some` gets this resolved item substituted in instead, right before
/// it picks the species-matrix column and the prop `.SKIN` off it -- so both halves of
/// `sub_548020`'s split (`hold`'s own module doc) see the substitute, exactly as if the spawn
/// table had named it. A body whose `hands` resolves to `None` (empty-handed, or a name neither
/// `item_sets.txt` nor the item tables carry) is left alone. `give` naming something that does
/// not resolve at all is diagnosed once here, up front, and then behaves exactly like `give ==
/// None` — nobody's weapon changes.
fn load_population(
    assets: &Assets,
    level_name: &str,
    grid: &Grid,
    phase: i32,
    incoming: Option<&IncomingSquad>,
    give: Option<&str>,
    diagnostics: &mut BTreeSet<String>,
) -> PopulationAssembly {
    let carried_or_empty = || incoming.map_or_else(Squad::default, |value| value.squad.clone());
    let empty = |squad: Squad| PopulationAssembly {
        kinds: Vec::new(),
        characters: Vec::new(),
        summary: "none".to_owned(),
        squad,
        placements: Vec::new(),
        // No body was placed at all, so there is nothing whose hex price could ever be recomputed
        // -- see `PopulationAssembly::unit_inv`.
        unit_inv: None,
        stance_pools: Vec::new(),
        item_tables: ItemTables::default(),
        alignment: alignment::Alignment::default(),
        panic_table: panic::PanicTable::default(),
    };
    let people = match PeopleTables::load(assets) {
        Ok(people) => people,
        Err(error) => {
            diagnostics.insert(format!("no population: {error}"));
            return empty(carried_or_empty());
        }
    };
    // ⭐ M8 (B2): the biography `HeroInfoScreen` shows lives in the OVERLAY, not in the table.
    // `people.txt`'s own `description` column reads `-` on all 166 rows (measured), and the real
    // text is `people.<sys_name>.description` in `Scripts/pol/locale2.txt` (317 `people.*` keys).
    // `PeopleTables::localize` deliberately does not fold it into `PersonInfo::description` -- its
    // own doc says so, and says the reason is that no screen existed to show it. One does now, so
    // the screen's own loader reads the overlay directly, exactly as that note prescribed.
    let locale2 = crate::logic::locale2::Locale2::load_or_empty(assets);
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
    // M5.7 `-give <sys_name>`: resolved ONCE here, against the SAME `item_tables` every body's
    // own `hands` slot resolves against, rather than once per body -- see this function's own
    // "`-give`" doc section above for the substitution rule and
    // `crate::core::cli::LaunchOptions::give` for why the flag exists at all. `None` either
    // because `-give` was not given, or because the name it named resolves nowhere -- the two
    // are told apart below so the second one is diagnosed instead of silently doing nothing.
    let give_override = give.and_then(|name| hold::resolve(&item_tables, name));
    if let Some(name) = give {
        if give_override.is_none() {
            diagnostics.insert(format!(
                "-give {name:?}: not a known item sys_name (checked weapons.txt/grenades.txt/\
                 equipment.txt); every armed body keeps its own original weapon"
            ));
        }
    }
    // M5.5a: `Scripts/pol/unit_inv.txt` -- its own file shape, outside `Scripts/Logic/`
    // (`logic::unit_inv`'s own module doc). Missing/unparseable is diagnosed the same way as the
    // tables above rather than failing the level; every placement's `movement` then reads `None`
    // (`PopulationPlacement::movement`'s own doc).
    let unit_inv = match unit_inv::load(assets) {
        Ok(load) => Some(load.inv),
        Err(error) => {
            diagnostics.insert(format!(
                "population: unit_inv.txt unreadable ({error}); movement points unavailable"
            ));
            None
        }
    };

    // M7.2/M7.3: the three tables the AI, the faction graph and panic read. Each is optional the
    // same way the tables above are: a level still loads without them, with every body factionless
    // (nobody's enemy, so no computer side ever attacks) and calm.
    let ai_table = read_table_bytes(assets, AI_TABLE_LOGICAL_PATH, diagnostics)
        .and_then(|bytes| match ai_table::AiTable::parse(&bytes) {
            Ok(table) => Some(table),
            Err(error) => {
                diagnostics.insert(format!("population: {AI_TABLE_LOGICAL_PATH}: {error}"));
                None
            }
        })
        .unwrap_or_default();
    let alignment_graph = read_table_bytes(assets, ALIGNMENT_LOGICAL_PATH, diagnostics)
        .and_then(|bytes| match alignment::Alignment::parse(&bytes) {
            Ok(graph) => Some(graph),
            Err(error) => {
                diagnostics.insert(format!("population: {ALIGNMENT_LOGICAL_PATH}: {error}"));
                None
            }
        })
        .unwrap_or_default();
    let panic_table = read_table_bytes(assets, PANIC_LOGICAL_PATH, diagnostics)
        .and_then(|bytes| match panic::PanicTable::parse(&bytes) {
            Ok(table) => Some(table),
            Err(error) => {
                diagnostics.insert(format!("population: {PANIC_LOGICAL_PATH}: {error}"));
                None
            }
        })
        .unwrap_or_default();

    let mut rng = Lehmer::new(level_population_seed(level_name));
    // One shared `Occupancy` across BOTH spawn passes (not one per call) so the caller's own
    // campaign-phase pass never claims a hex the level-load sentinel pass already gave to
    // somebody else -- see `Occupancy`'s own doc for why this is this port's reconstruction of
    // whatever shared state the original's factory must have had.
    let mut occupied = Occupancy::new(grid.hexes.len());
    // `sub_549F10` reads `game.type` and hands it to `sub_50D980`, which scales every spawn
    // record's `quantity` BEFORE anybody is placed. Read here rather than defaulted inside
    // `spawn_runtime` so the options screen's difficulty combo actually reaches the level; no
    // shipped `system.cfg` carries the key, so on stock data this resolves to the same
    // `DEFAULT_GAME_TYPE` (2 = Hard) the original registers.
    let difficulty = Difficulty::from_config_int(
        SystemConfig::load(&assets.base)
            .get_int("game.type")
            .unwrap_or(DEFAULT_GAME_TYPE),
    );
    let initial = populate_into_with_difficulty(
        &table,
        grid,
        &people,
        -1,
        &mut rng,
        &mut occupied,
        difficulty,
    );
    let this_phase = populate_into_with_difficulty(
        &table,
        grid,
        &people,
        phase,
        &mut rng,
        &mut occupied,
        difficulty,
    );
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
    let mut placements: Vec<PopulationPlacement> = placed_bodies
        .iter()
        .map(|body| {
            // M5.5a: `None` whenever `unit_inv.txt` failed to load, OR (structurally, via
            // `character_movement`'s own `people.people.get` lookup) whenever `body.person` is a
            // `tech.txt`/trader name rather than a `people.txt` one -- see
            // `PopulationPlacement::movement`'s own doc.
            // M9: a `tech.txt` body gets its own snapshot -- move points straight out of the
            // table's `movepoints` column and `VehicleMoveStrategy`'s own hex price. Before this
            // every vehicle showed `mp -` in the roster and stood still for the whole battle,
            // because the human path above structurally cannot serve it.
            let movement = movepoints::vehicle_movement(&body.person, &people).or_else(|| {
                unit_inv.as_ref().and_then(|inv| {
                    movepoints::character_movement(
                        body,
                        &people,
                        &item_tables,
                        &item_sets,
                        inv,
                        // No live per-turn stance/gait state exists yet (M5.5b) -- the original's
                        // own resting default, per `PopulationPlacement::movement`'s own doc.
                        movepoints::Stance::SimpleStand,
                        movepoints::Gait::Walk,
                        // TODO(M5.5): strength bonus from implants/traits -- not modeled in this
                        // port yet (`movepoints::turn_start_mp`'s own doc on why this stays a
                        // visible `0` at the call site rather than hardcoded inside the module).
                        0,
                    )
                })
            });
            // M11-fix: resolved HERE, before the struct literal, because two of its fields need it
            // -- `inventory` takes it whole, and `resistances` reads the worn equipment out of it.
            // The tables it is resolved against (`item_sets`, `item_tables`) do not outlive this
            // function, which is the same reason every other per-body snapshot in this struct is
            // taken at load.
            let inventory = carried::carry(&loadout::equip(&item_sets, &item_tables, body));
            // M11-fix: the SECOND summand of every resistance the original reads. Its three
            // resistance getters are each an addition of two fields (`sub_5166E0` shock,
            // `sub_516480` flame, `sub_516410` electric -- `crate::logic::implants`'s own module
            // doc quotes all three), and until this line the port passed only the first, so
            // `implants::Bonuses` was reachable from its own unit tests and from nowhere else.
            //
            // ⚠️ **Which pockets contribute is this port's reading, not a recovered fact.** The
            // writer of the original's bonus field was never located, so there is no evidence about
            // which slots feed it. `Group::Implants` is the pocket the shipped `implants` spawn
            // column fills (measured: `anna` on `club_out` carries `(+ auto_medikit antishocker
            // antishocker antishocker brain_accelarator)`, `oilrill` on `science` three
            // `thermoregulator`s), and `Group::Body` is included because an `item_sets.txt` script
            // may nest an `implant(...)` inside the same set the `body` column names, which
            // `loadout::equip` then files under `Group::Body`. Head, knees and backpack are NOT
            // read: a medikit in a knee pocket is carried, not worn. `Bonuses::from_worn` drops
            // everything whose `status` is not `always` on top of that.
            let worn = implants::Bonuses::from_worn(
                inventory
                    .iter_group(crate::logic::death::Group::Body)
                    .chain(inventory.iter_group(crate::logic::death::Group::Implants))
                    .filter_map(|(_slot, item)| item.equipment(&item_tables)),
            );
            PopulationPlacement {
                hex: body.hex,
                // ⭐ M8 (A): `people.txt`'s own `view_bone` column, snapshotted here for the same
                // reason `tech_weapon`/`tech_hit_effect` are -- `PeopleTables` does not outlive
                // this function, and the view-from-a-soldier camera needs the name every frame.
                // A `tech.txt` row's column may be blank (`TechInfo::view_bone` is an `Option`),
                // and a blank name is exactly the original's "no bone, stay on the free camera":
                // `sub_4B7C10` refuses to attach when `sub_444E70(mesh, name)` finds nothing.
                view_bone: people
                    .people
                    .get(&body.person)
                    .map(|person| person.view_bone.clone())
                    .or_else(|| {
                        people
                            .tech
                            .get(&body.person)
                            .and_then(|tech| tech.view_bone.clone())
                    })
                    .unwrap_or_default(),
                is_vehicle: people.tech.contains_key(&body.person),
                tech_weapon: people
                    .tech
                    .get(&body.person)
                    .filter(|tech| tech.is_armed())
                    .map(TechInfo::as_weapon),
                // M11-fix: read off the SAME `tech.txt` row `tech_weapon` just read, because
                // `as_weapon` drops it on the floor -- `PopulationPlacement::tech_hit_effect`'s own
                // doc for why the field lives here and not on `WeaponInfo`. Not filtered by
                // `is_armed`: an unarmed row's cell is blank anyway (measured: all 47 of them), so
                // filtering would only add a branch that cannot change the answer.
                tech_hit_effect: people
                    .tech
                    .get(&body.person)
                    .map_or_else(String::new, |tech| tech.hit_effect.clone()),
                // M10: `tech.txt`'s `size` column, translated through the engine's own out-of-order
                // size codes -- `PopulationPlacement::footprint_rings`' own doc. A person is not in
                // `people.tech` at all and keeps `0`, which is what the original gives it too.
                footprint_rings: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.size.occupied_rings()),
                // M9: where this body STARTED. `hex` moves as it walks; a civilian's
                // `CircleCheckPoints` draws around the cell it was placed on and nothing else
                // (`sub_5221F0` captures the position at construction, once).
                spawn_hex: body.hex,
                team: body.team.clone(),
                section: body.section,
                position: body.position,
                facing_degrees: body.facing_degrees,
                sys_name: body.person.clone(),
                record: body.record,
                // B0.2: read here, from the tables this function still has open -- the use gate
                // needs it long after they are dropped. See `PopulationPlacement::wisdom`.
                wisdom: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.wisdom),
                // M8 block 8: the second summand of `sub_516C50`, off the same `worn` bonuses the
                // resistances below are built from -- `PopulationPlacement::wisdom_bonus`.
                wisdom_bonus: worn.wisdom,
                // M8 block 8: the three `tech.txt` columns the hack reads. A person is not in
                // `people.tech` at all and keeps `false`/`0`/`0`, which is what the original's own
                // getters would find for one.
                is_robot: people
                    .tech
                    .get(&body.person)
                    .is_some_and(|tech| hack::is_robot(tech.kind)),
                intelligence: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.intelligence),
                experience_for_hack: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.experience_for_hack),
                // M8 block 8: the live pool starts at the `people.txt` column, the way
                // `current_mp` starts at a fresh turn's worth.
                experience: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.experience),
                    Section::Vehicles | Section::Traders => None,
                },
                // M5.7: the live balance starts a fresh turn's worth (`PopulationPlacement::current_mp`'s
                // own doc), and is `None` for exactly the bodies `movement` itself is `None` for.
                current_mp: movement.as_ref().map(|movement| movement.turn_start_mp),
                movement,
                // Filled in below, once `class` (M4 phase A) is resolved for this body -- see the
                // `placements[placement_index].walk_speed = ...` write site further down (M5.5b,
                // M5.8, M5.9). A body that never reaches that write site (a vehicle, a trader, or
                // one whose species/skin fails to resolve) keeps these: no measured speeds, no
                // resolved `Run` cells, and `can_run = false`, which is the correct answer for a
                // body this port has no gait system for at all rather than a placeholder.
                walk_speed: None,
                run_speed: None,
                crouch_walk_speed: None,
                crouch_run_speed: None,
                run_clips_by_stance: [0, 0],
                gait: movepoints::Gait::Walk,
                // M5.9: how a freshly constructed `GraphHuman` behaves -- walk / stand / Simple
                // (`movepoints::Stance`'s doc: `sub_545720` writes 0/0/2, readers test `== 1`).
                stance: movepoints::Stance::SimpleStand,
                // M5.9: read here, from the tables this function still has open, because
                // `can_crouch`/`can_run` both need it long after they are dropped
                // (`PopulationPlacement::wears_scuba`'s own doc). A vehicle/trader wears no armour
                // this port models, and `wears_scuba` on one is `false` for the same reason it is
                // on an unarmoured person: no `body` cell resolves to a scuba armour.
                wears_scuba: movepoints::wears_scuba(body, &item_tables, &item_sets),
                // M7.8: the seven spawn columns become a live, slotted inventory here and nowhere
                // else -- this is the last place `PlacedCharacter::items` exists at all.
                inventory,
                // M7.2: `label` -> `ai.txt` -> `subteam`, with the player's own side filled in --
                // `PopulationPlacement::subteam`'s own doc carries the evidence and the one reading
                // that is not evidence.
                subteam: ai_table
                    .get(&body.label)
                    .map(|row| row.subteam.as_str())
                    .filter(|subteam| *subteam != "none")
                    .map_or_else(
                        || {
                            if turn::side_of_team(&body.team) == Some(turn::Side::Player) {
                                PLAYER_SUBTEAM.to_owned()
                            } else {
                                String::new()
                            }
                        },
                        str::to_owned,
                    ),
                behaviour: ai_table
                    .get(&body.label)
                    .map_or(ai_table::Behaviour::None, |row| row.behaviour.clone()),
                morale: match body.section {
                    Section::People => people.people.get(&body.person).map(|person| person.morale),
                    Section::Vehicles | Section::Traders => None,
                },
                panic: panic::PanicSelector::new(),
                // M11: both start empty -- nobody has been shot at or told anything before the
                // first turn, which is also what the node's own zeroed fields mean.
                shot_at_from: None,
                reported_enemy_at: None,
                // M12 (P1-12): no civilian has a route point until its node asks for one, and
                // nobody has been shot yet.
                civilian_point: None,
                civilian_hit: None,
                accuracy: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.accuracy as f32),
                    Section::Vehicles | Section::Traders => None,
                },
                // M11-fix wave 3: the two throw stats, off the same row and the same section match
                // -- `PopulationPlacement::strength`'s own doc for what the original adds to
                // strength that this port cannot.
                strength: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.strength),
                    Section::Vehicles | Section::Traders => None,
                },
                dexterity: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.dexterity),
                    Section::Vehicles | Section::Traders => None,
                },
                // M11-fix: `people.txt` base PLUS the worn-equipment bonus, which is what all three
                // of the original's getters return (`worn`'s own comment above). No clamp, on
                // purpose: `damage::resisted` has none either, so a total past `100` turns the hit
                // into healing, and the implants are the only data path that can get a body there
                // (`implants`'s module doc; `oilrill` reaches `10 + 3*45 = 145` flame off the
                // shipped `science.txt` row).
                resistances: match body.section {
                    Section::People => {
                        let row = people.people.get(&body.person);
                        worn.resistances(
                            row.map_or(0, |person| person.shock_res),
                            row.map_or(0, |person| person.electric_res),
                            row.map_or(0, |person| person.flame_res),
                        )
                    }
                    // A vehicle/trader keeps no resistance columns in `tech.txt` at all (measured:
                    // no `*_res` header there) and this port models no worn equipment for one, so
                    // both summands are zero and the sum is `Resistances::default()`.
                    Section::Vehicles | Section::Traders => damage::Resistances::default(),
                },
                can_run: false,
                weapon_class: None,
                // M5.6: read straight off the SAME `people`/`tech` row `movement`/`character_movement`
                // just consulted above -- `Section::Traders` and an unresolved `sys_name` both fall
                // through to `None`, matching `crate::logic::vision::spectator_for`'s own cases.
                sight: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| (person.sight_radius as f32, person.sight_angle as f32)),
                    Section::Vehicles => people
                        .tech
                        .get(&body.person)
                        .map(|tech| (tech.sight_radius as f32, tech.sight_angle as f32)),
                    Section::Traders => None,
                },
                // M6.1: same section match as `sight` immediately above, off the same two tables'
                // `health` column (`PopulationPlacement::health`'s own doc) -- a freshly placed
                // body appears whole (`Health::full`).
                health: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| health::Health::full(person.health)),
                    Section::Vehicles => people
                        .tech
                        .get(&body.person)
                        .map(|tech| health::Health::full(tech.health)),
                    Section::Traders => None,
                },
                // M11-fix: the mode every body starts on -- `PopulationPlacement::fire_mode`'s own
                // doc for why it is a body field and not a scene one.
                fire_mode: accuracy::FireMode::Aimed,
                // M11-fix: a freshly placed body is whole, and `sub_526B50` resets all five slots
                // at full health anyway, so an unwounded body's penalty is zero by both routes.
                stat_penalties: crate::logic::treatment::StatPenalties::default(),
                // M11-fix: alive.
                corpse: None,
                // The overlay, not the table -- see the `locale2` binding's own comment. `people`
                // first and `tech` second, matching every other row lookup in this literal; a
                // missing key yields an empty biography, which is what the original shows too
                // (`Locale2::field` has no fallback by design).
                description: {
                    let from_people = locale2.field("people", &body.person, "description");
                    if from_people.is_empty() {
                        locale2.field_owned("tech", &body.person, "description")
                    } else {
                        from_people.to_owned()
                    }
                },
            }
        })
        .collect();

    let mut kinds: Vec<CharacterKindInput> = Vec::new();
    let mut kind_cache: BTreeMap<String, usize> = BTreeMap::new();
    let mut clip_caches = ClipCaches {
        pools: BTreeMap::new(),
        clips: BTreeMap::new(),
        species: BTreeMap::new(),
    };
    // M5.9: parallel to `placements` -- `None` for every body that never resolves a species (a
    // vehicle, a trader, a failed skin), filled in the people loop below. `GameScene::stance_pools`
    // is what this becomes; see `BodyPools`'s own doc for why the level keeps both blocks.
    let mut stance_pools: Vec<Option<BodyPools>> = (0..placements.len()).map(|_| None).collect();
    let mut characters: Vec<PlacedCharacterInstance> = Vec::new();
    let (mut tech_skipped, mut trader_skipped, mut people_skipped) = (0usize, 0usize, 0usize);
    // Which species-matrix column each body ended up in, for the load summary -- the one place
    // the equipment-derived class is visible without a renderer attached.
    let mut class_counts: BTreeMap<WeaponClass, usize> = BTreeMap::new();

    let mut tech_drawn = 0usize;
    // `.enumerate()` over the SAME `placed_bodies` order `placements` above was built from
    // (`.iter()` there, `.into_iter()` here -- neither reorders) -- M5.5b's own way to write
    // `walk_speed` back onto `placements[placement_index]` once `class` is known, without needing
    // a second lookup key (`hex`/`record` are not guaranteed unique enough on their own: several
    // bodies from one `quantity > 1` spawn-table row share a `record`).
    for (placement_index, placed) in placed_bodies.into_iter().enumerate() {
        match placed.section {
            // M4 phase 3: a `tech.txt` body is a full skinned model animated by the same
            // seven-action mechanism a person is, only joined through `species/vehicle.txt`
            // rather than through an `animations` column (`logic::people`'s module doc).
            Section::Vehicles => {
                // M9.6: a vehicle's walking speed comes back out of here, measured off its own
                // `Walk` clip -- see `resolve_vehicle_idle_pools`.
                let mut vehicle_walk_speed = None;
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
                    &mut vehicle_walk_speed,
                    diagnostics,
                ) {
                    tech_drawn += 1;
                    if let Some(entry) = placements.get_mut(placement_index) {
                        entry.walk_speed = vehicle_walk_speed;
                    }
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
        // M5.7 `-give`: substitutes the resolved override for whatever THIS body's own `hands`
        // named, but only when the body was already going to hold something (`give_override`
        // wins over the body's own resolution via `.or`, so an unresolved `-give` name -- already
        // diagnosed above -- falls straight back to it). An empty-handed body's `held_item` is
        // `None` here and stays `None`, which is what keeps every civilian/vehicle/trader out of
        // reach of the flag (this function's own "`-give`" doc section above).
        let held_item = if held_item.is_some() {
            give_override.clone().or(held_item)
        } else {
            held_item
        };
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
        // M5.5b: `logic::movement::walking_speed`'s own root-motion measurement, off the FIRST clip
        // in this body's `Walk` pool (`PopulationPlacement::walk_speed`'s own doc: any clip in the
        // pool is an equally valid sample, and this needs exactly ONE deterministic number, not a
        // per-variant one). `None` when the pool itself is empty -- diagnosed, not silently
        // swallowed, since a body with no measurable walk speed cannot be sent on a route later.
        let walk_speed = match idle_pools.stand.walk.first() {
            Some(clip) => Some(movement::walking_speed(clip, DEFAULT_ANISPEED)),
            None => {
                diagnostics.insert(format!(
                    "population: species {:?}: SimpleStand/{class:?}/Walk cell resolved no clip -- \
                     this body has no measurable walking speed and cannot be sent on a route",
                    person.animations
                ));
                None
            }
        };
        // M5.8/M5.9: the other three cells' speeds, measured exactly the way `walk_speed` just was
        // -- the `Run` row standing, and both rows again in the `Sit` block. An empty pool is NOT
        // diagnosed for any of these three (unlike `walk`'s): most shipped species/class cells
        // genuinely have no run clip, 166 of 272 `Sit`/`Run` cells are blank and whole species
        // leave the entire `Sit` block blank (measured), and `can_run`/the crouch `Stay` fallback
        // turn those into a veto and a render fallback rather than into a fault.
        let measure = |pool: &Arc<[Arc<Clip>]>| {
            pool.first()
                .map(|clip| movement::walking_speed(clip, DEFAULT_ANISPEED))
        };
        let run_speed = measure(&idle_pools.stand.run);
        let crouch_walk_speed = measure(&idle_pools.crouch.walk);
        let crouch_run_speed = measure(&idle_pools.crouch.run);
        // M5.9: `can_run`'s clip-count term is a property of the `(stance, class, Run)` CELL, so
        // both stance blocks' counts are kept and the live verdict is recomputed whenever the
        // stance changes (`PopulationPlacement::run_clips_by_stance`'s own doc).
        let run_clips_by_stance = [idle_pools.stand.run.len(), idle_pools.crouch.run.len()];
        // `sub_514A70`, resolved from this body's worn armour, its species-matrix column, and
        // whether the STANDING column's `Run` cell resolved anything at all -- standing because
        // that is the stance a body starts in (`movepoints::can_run`'s own doc for what each term
        // rests on).
        let can_run = movepoints::can_run(
            movepoints::wears_scuba(&placed, &item_tables, &item_sets),
            class,
            run_clips_by_stance[0],
        );
        if let Some(entry) = placements.get_mut(placement_index) {
            entry.walk_speed = walk_speed;
            entry.run_speed = run_speed;
            entry.crouch_walk_speed = crouch_walk_speed;
            entry.crouch_run_speed = crouch_run_speed;
            entry.run_clips_by_stance = run_clips_by_stance;
            entry.can_run = can_run;
            entry.weapon_class = Some(class);
        }
        if let Some(slot) = stance_pools.get_mut(placement_index) {
            *slot = Some(idle_pools.clone());
        }
        let rng_seed = rng.next_below(SEED_DRAW_RANGE);
        characters.push(PlacedCharacterInstance {
            kind,
            clip_pool: idle_pools.stand.stay,
            lazy_clip_pool: idle_pools.stand.lazy,
            walk_clip_pool: idle_pools.stand.walk,
            run_clip_pool: idle_pools.stand.run,
            turn_clip_pool: idle_pools.stand.turn,
            shoot_clip_pool: idle_pools.stand.shoot,
            shoot_recoil_clip_pool: idle_pools.stand.shoot_recoil,
            position: placed.position,
            facing_degrees: placed.facing_degrees,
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
        unit_inv,
        stance_pools,
        item_tables,
        alignment: alignment_graph,
        panic_table,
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
    walk_speed_out: &mut Option<f32>,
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
    // M9.6: the same root-motion measurement a person's `walk_speed` gets, off this vehicle's own
    // `Walk` pool. `None` when the row's cell resolved nothing -- `armored_bus` and friends still
    // have one, but a row whose `Walk` clip was never shipped simply cannot be routed, which is
    // reported at the move site rather than guessed at here.
    *walk_speed_out = idle_pools
        .walk
        .first()
        .map(|clip| movement::walking_speed(clip, DEFAULT_ANISPEED));
    if walk_speed_out.is_none() {
        diagnostics.insert(format!(
            "population: vehicle {:?}: Walk cell resolved no clip -- this body has no measurable              speed and cannot be sent on a route",
            tech.skin
        ));
    }
    characters.push(PlacedCharacterInstance {
        kind,
        clip_pool: idle_pools.stay,
        lazy_clip_pool: idle_pools.lazy,
        walk_clip_pool: idle_pools.walk,
        run_clip_pool: idle_pools.run,
        turn_clip_pool: idle_pools.turn,
        shoot_clip_pool: idle_pools.shoot,
        shoot_recoil_clip_pool: idle_pools.shoot_recoil,
        position: placed.position,
        facing_degrees: placed.facing_degrees,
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

/// Every clip pool one placed body needs: the default `Action::Stay` pool and the occasional
/// `Action::Lazy` fidget `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll switches into (M4.9,
/// `crate::level::skin_pass`'s module doc's "Idle dispatch" section), plus the three a MOVING body
/// plays -- `Walk`/`Turn` (M5.5c) and `Run` (M5.8).
/// The two caches [`resolve_idle_pools`] and [`resolve_action_pool`] thread through the whole
/// population loop: resolved clip POOLS keyed by `"<species path>\0<class>\0<action>"`, and the
/// individual `Clip`s those pools are made of keyed by normalized clip path (a clip named by
/// several species files, or by two cells of the SAME file, loads once). Bundled into one struct
/// rather than passed as two parameters purely to keep the call sites' arity readable.
struct ClipCaches {
    pools: BTreeMap<String, Arc<[Arc<Clip>]>>,
    clips: BTreeMap<String, Arc<Clip>>,
    /// M5.9: parsed `species/*.txt` files, keyed by normalized path. Added when the crouch block
    /// became a second reader of the same file: before this, `resolve_idle_pools` re-read and
    /// re-parsed the whole species file once per PLACED BODY (a 60-body level with 4 species parsed
    /// it 60 times), and asking for a second stance block would simply have doubled that.
    /// `None` records a file that failed to read or parse, so a broken species is diagnosed once
    /// rather than once per body.
    species: BTreeMap<String, Option<Arc<Species>>>,
}

/// M5.9: both stance blocks' resolved pools for ONE placed body -- what
/// [`resolve_idle_pools`] hands back now that a body can crouch. `stand` is the
/// `Simple Stand` block (every pool this loader has resolved since M4.9); `crouch` is the `Sit`
/// block, resolved by the identical machinery one stance index over.
///
/// Kept for the whole level (`GameScene::stance_pools`), not consumed at load: a live stance change
/// (`sub_449800`) is exactly "hand the renderer the OTHER one of these two", and re-resolving a
/// species file mid-frame is not something this scene is set up to do.
#[derive(Clone)]
struct BodyPools {
    stand: StancePools,
    /// The `Sit` block. Its `stay` is guaranteed non-empty the same way `stand`'s is -- see
    /// [`resolve_stance_pools`]'s own fallback chain, which ends at `stand.stay` for a species whose
    /// whole `Sit` block is blank (`civilian.txt`; measured).
    crouch: StancePools,
}

/// Resolves (and caches, by normalized species path + weapon class + action) both stance blocks'
/// five clip pools each for `species_path` (`people.txt`'s `animations` column):
/// `Species::clips(stance, class, Stay)` and `..Lazy)`/`..Walk)`/`..Run)`/`..Turn)` for
/// `Stance::SimpleStand` and (M5.9) for `Stance::Sit`, individually cached by normalized clip path
/// too (a clip referenced by several species files, by two cells of the same file, or by BOTH
/// stance blocks -- which the `Sit` block does constantly -- loads once).
///
/// `class` is the column [`crate::logic::hold::weapon_class_of`] derived from what the body is
/// holding (M4 phase A) -- it used to be hardcoded to [`WeaponClass::Freehands`] here.
///
/// A species whose `Stay` cell is blank in the data (`Species::clips` returns empty -- the module
/// doc's `-` marker) falls back to its OWN `Lazy` pool for `Stay` too (diagnosed, not silent) --
/// see `oracle/KNOWN_DIVERGENCES.md`'s M4.9 entry for why: a body's default action always needs
/// SOMETHING to play, and `Lazy` is the only other pool this cell resolution ever has on hand.
/// `None` only when the species file itself does not resolve, or BOTH of the STANDING block's
/// cells resolve to nothing playable; a clip within either cell that individually fails to load is
/// skipped (diagnosed) rather than discarding the whole pool. A blank `Sit` block is never fatal --
/// it falls back to the standing `Stay` pool ([`resolve_stance_pools`]).
fn resolve_idle_pools(
    assets: &Assets,
    species_path: &str,
    class: WeaponClass,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Option<BodyPools> {
    let species = cached_species(assets, species_path, caches, diagnostics)?;
    let stand = resolve_stance_pools(
        assets,
        species_path,
        &species,
        class,
        Stance::SimpleStand,
        None,
        caches,
        diagnostics,
    );
    if stand.stay.is_empty() {
        diagnostics.insert(format!(
            "population: species {species_path:?}: neither its SimpleStand/{class:?}/Stay nor \
             Lazy cell resolved any clip"
        ));
        return None;
    }
    // M5.9: the SAME five cells, one stance index over. `stand.stay` is the last-resort fallback
    // for the crouch block's own `stay`, which is why it is resolved first and passed in here.
    let crouch = resolve_stance_pools(
        assets,
        species_path,
        &species,
        class,
        Stance::Sit,
        Some(&stand.stay),
        caches,
        diagnostics,
    );
    Some(BodyPools { stand, crouch })
}

/// Reads (and caches) one `species/*.txt`. Split out of [`resolve_idle_pools`] when a second stance
/// block became a second reader of the same file -- see [`ClipCaches::species`] for what this saves.
fn cached_species(
    assets: &Assets,
    species_path: &str,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Option<Arc<Species>> {
    let key = species_path.to_lowercase();
    if let Some(cached) = caches.species.get(&key) {
        return cached.clone();
    }
    let parsed = assets
        .asset_bytes(species_path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| Species::parse(species_path, &bytes).map_err(|error| error.to_string()));
    let parsed = match parsed {
        Ok(species) => Some(Arc::new(species)),
        Err(error) => {
            diagnostics.insert(format!("population: species {species_path:?}: {error}"));
            None
        }
    };
    caches.species.insert(key, parsed.clone());
    parsed
}

/// ONE stance block's five pools ([`StancePools`]), resolved by [`resolve_action_pool`] cell by
/// cell.
///
/// `stay_fallback` is the pool to use when this block's own `Stay` AND `Lazy` cells both resolve
/// nothing -- `None` for the standing block (there is nothing further to fall back to, and an empty
/// result there fails the body outright, M4.9's own rule), `Some(&standing stay)` for the crouch
/// block. **That fallback is a port necessity, not a reproduced behaviour**: `StancePools::stay` is
/// every other action's own fallback and must never be empty, and whole shipped species leave the
/// entire `Sit` block blank (`civilian.txt`, measured) while still being perfectly able to crouch
/// tactically -- the original charges its 7 MP with no clip lookup anywhere in the path
/// (`crate::logic::movepoints::can_crouch`'s own doc). A crouched civilian in this port therefore
/// keeps standing IDLE clips; it does not fail to crouch, and it is not refused the posture.
#[allow(clippy::too_many_arguments)] // one per real input; grouping would move the count, not cut it
fn resolve_stance_pools(
    assets: &Assets,
    species_path: &str,
    species: &Species,
    class: WeaponClass,
    stance: Stance,
    stay_fallback: Option<&Arc<[Arc<Clip>]>>,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> StancePools {
    let pool = |action: Action, caches: &mut ClipCaches, diagnostics: &mut BTreeSet<String>| {
        resolve_action_pool(
            assets,
            species_path,
            species,
            class,
            stance,
            action,
            caches,
            diagnostics,
        )
    };
    let lazy = pool(Action::Lazy, caches, diagnostics);
    let stay_own = pool(Action::Stay, caches, diagnostics);
    let stay = if stay_own.is_empty() {
        if !lazy.is_empty() {
            diagnostics.insert(format!(
                "population: species {species_path:?}: {stance:?}/{class:?}/Stay cell is empty, \
                 falling back to its Lazy pool as the default idle action too"
            ));
            Arc::clone(&lazy)
        } else {
            // Both blank. The standing block has nothing further to try (the caller turns that into
            // a skipped body); the crouch block borrows the standing `stay` -- see this function's
            // own doc for why that is a render fallback and not a tactical one.
            match stay_fallback {
                Some(fallback) => {
                    diagnostics.insert(format!(
                        "population: species {species_path:?}: {stance:?}/{class:?} has neither a \
                         Stay nor a Lazy clip -- a body in this stance keeps its standing idle"
                    ));
                    Arc::clone(fallback)
                }
                None => stay_own,
            }
        }
    } else {
        stay_own
    };
    StancePools {
        stay,
        lazy,
        walk: pool(Action::Walk, caches, diagnostics),
        run: pool(Action::Run, caches, diagnostics),
        turn: pool(Action::Turn, caches, diagnostics),
        // M13 (P1-16): the two rows `ShootActivity` plays. Resolved exactly like the other five and
        // allowed to be empty -- a `Shoot Recoil` cell reading `-` is the shipped data's own answer
        // (`army.txt`'s `Special` column is one), and an empty pool falls back to `Stay` rather than
        // being invented.
        shoot: pool(Action::Shoot, caches, diagnostics),
        shoot_recoil: pool(Action::ShootRecoil, caches, diagnostics),
    }
}

/// Resolves (and caches, by normalized species path + `stance` + `class` + `action`) one
/// `(stance, class, action)` cell's clip pool -- shared by all five of [`resolve_stance_pools`]'s
/// fetches (`Stay`, `Lazy`, `Walk`, `Run`, `Turn`), for both stance blocks. May return an empty
/// pool (the cell reads `-`/blank in the data, or every named clip individually failed to load);
/// the caller decides what an empty result means for that action.
///
/// `class` AND `stance` are both part of the cache key, not just the lookup: the same species file
/// feeds a rifle-carrying body and a bare-handed one on the same level, and a standing body and a
/// crouched one, and none of those pairs may share a pool.
#[allow(clippy::too_many_arguments)] // one per real input; grouping would move the count, not cut it
fn resolve_action_pool(
    assets: &Assets,
    species_path: &str,
    species: &Species,
    class: WeaponClass,
    stance: Stance,
    action: Action,
    caches: &mut ClipCaches,
    diagnostics: &mut BTreeSet<String>,
) -> Arc<[Arc<Clip>]> {
    resolve_clip_pool(
        assets,
        format!(
            "{}\0{stance:?}\0{class:?}\0{action:?}",
            species_path.to_lowercase()
        ),
        species.clips(stance, class, action),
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
) -> Option<StancePools> {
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
    // M9.6: a vehicle's `Walk` and `Turn` cells are now resolved. They were deliberately left
    // empty until M9 gave vehicles move points -- with none, nothing could ever route one. A live
    // `r5` run then showed the next link missing: every drone reported "no measurable
    // SimpleStand/Walk root-motion speed" and stood still, because its speed comes from THIS pool.
    //
    // The speed itself is root motion out of the clip, exactly as for a person (recon note
    // `0x44E1C0`: `speed = |p1 - p0| / (endTime - startTime)`, no speed constant exists anywhere in
    // the data) -- so a vehicle needs no new formula, only its own clip. `drone`'s `Walk` cell is
    // `drone_move`; its `Turn` cell is `-`, which resolves to nothing, and that is authored, not a
    // failure: a drone has no turning animation.
    let walk = pool(Action::Walk, &vehicle.walk, caches, diagnostics);
    let turn = pool(Action::Turn, &vehicle.turn, caches, diagnostics);
    // A `vehicle.txt` row has no `Run` column at all -- there is no such cell to resolve.
    let run: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
    // M13 (P1-16): a `vehicle.txt` row DOES carry its own `Shoot`/`Shoot Recoil` columns
    // (`crate::model::species::VehicleAnim`), and `sub_5BBFA0` -- the vehicle half of the shoot
    // visitor -- plays exactly those two rows. Same "may be blank, falls back to Stay" contract as
    // everything else here.
    let shoot = pool(Action::Shoot, &vehicle.shoot, caches, diagnostics);
    let shoot_recoil = pool(
        Action::ShootRecoil,
        &vehicle.shoot_recoil,
        caches,
        diagnostics,
    );
    Some(StancePools {
        stay,
        lazy,
        walk,
        run,
        turn,
        shoot,
        shoot_recoil,
    })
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

/// M7.2: the scene AS the AI sees it -- the world a computer side's behaviour tree thinks with.
///
/// Everything here is a read or an action this scene already had; the trait exists so
/// [`crate::logic::ai_turn`] can be tested against a table of numbers instead of a level, and so
/// the AI cannot grow its own private rules for firing or walking.
impl AiWorld for GameScene {
    fn in_combat(&self) -> bool {
        self.combat_mode
    }

    /// Every living body of the side, in placement order. A dead body has nothing left to play out.
    fn side_bodies(&self, side_code: i32) -> Vec<usize> {
        let Some(side) = turn::Side::from_code(side_code) else {
            return Vec::new();
        };
        self.population_placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| turn::side_of_team(&placement.team) == Some(side))
            .filter(|(_, placement)| !placement.health.is_some_and(|health| health.is_dead()))
            .map(|(index, _)| index)
            .collect()
    }

    fn sense(&self, body: usize) -> ai_turn::Sensed {
        let Some(placement) = self.population_placements.get(body) else {
            return ai_turn::Sensed::default();
        };
        // M9: a vehicle's gun is its `tech.txt` row, not something in its hands.
        let has_usable_weapon = Self::body_weapon(placement, &self.item_tables).is_some();
        let target = self.ai_target_for(body);
        ai_turn::Sensed {
            // ANY body walking blocks the whole side's frame: this port has one mover, not a queue
            // (`ActiveMovement`'s own doc), and the original shows AI moves one at a time anyway.
            // M8.3: a turn on the spot holds the side exactly as a walk does -- both are
            // activities, and `sub_5B8750` does not care which class is in the slot.
            // M13 (P1-16): a SHOT holds the side exactly as a walk or a turn does -- it is the
            // third activity, and `sub_5B8750` does not care which class is in the slot. Without
            // this the node would re-decide every frame while its own burst was still playing.
            // P1-17: the same three activities, asked through one method, because the PLAYER's
            // side asks the identical question of the identical slot -- `sub_569F30` reads
            // `GameForm+0x10` exactly where `sub_5B8750` reads the node's. See
            // [`Self::activity_in_flight`].
            // B0.1: deliberately NOT `player_input_locked` -- that one also asks whose turn it is,
            // which is `false` for the AI by construction and would freeze every computer side.
            previous_action_busy: self.activity_in_flight(),
            // Move points left. See `ai_node::Inputs::can_act`'s own warning about this standing in
            // for two different questions of the original.
            can_act: placement.current_mp.unwrap_or(0) > 0,
            has_usable_weapon,
            target,
            aimed_at_target: target.is_some_and(|target| self.ai_can_fire(body, target)),
            // M8.3: the engine's own 6-degree angle test, asked separately from "can I fire" --
            // see `Sensed::turned_onto_target`. A body with no target counts as turned, so the
            // field never holds a turn open for a body with nothing to aim at.
            turned_onto_target: target.is_none_or(|target| self.is_aimed_at(body, target)),
            // ⚠️ A CHEAP predicate on purpose: "this body could walk if it had somewhere to go".
            // The real route is built in `Self::approach`, once, for the one body that actually
            // acts this frame -- `PassField::compute` floods the whole grid, and asking it here
            // would run that flood once per body per frame for a side of twenty.
            route_to_target: target.is_some()
                && placement.movement.is_some()
                && placement.current_mp.unwrap_or(0) > 0,
            // No body has a home to return to: the original's `Return2Base` walks back to a spawn
            // site this port does not record. Saying "already home" sends the node straight back to
            // `Base` instead of parking it in a state that can never complete.
            at_home: true,
            // M7.7: only the two patrolling behaviours of `ai.txt` walk when idle. `fixed` stands
            // its ground by name, and the civilian behaviours (`randomNPC`, `indifferent`,
            // `alarmist`, the bots) have their own nodes this port does not model at all.
            patrols: matches!(
                placement.behaviour,
                ai_table::Behaviour::Patrol | ai_table::Behaviour::PatrolTech
            ),
            // M11: `assault`/`assaulttech` is a DIFFERENT node class (`AssaultEnemyNode`,
            // `sub_5A4560`), not a mode of the fixed leaf -- nine states against six, two pursuit
            // triggers the fixed class has none of, and no return-to-post state anywhere. It is
            // also the heaviest combat behaviour in the shipped data: 125 of the 787 placements
            // across all 31 maps, 3.3x as many as `fixed` (38).
            assault: matches!(
                placement.behaviour,
                ai_table::Behaviour::Assault | ai_table::Behaviour::AssaultTech
            ),
            // M11: the two pursuit triggers. Both are flags on the node in the original
            // (`+68` and `+48`); see `PopulationPlacement::shot_at_from` for why this port keeps
            // them on the body.
            shot_at: placement.shot_at_from.is_some(),
            enemy_reported: placement.reported_enemy_at.is_some(),
            // M11: `thinkAttack`'s `+84/+88`, which becomes the cell an assault body chases the
            // moment its target is gone. Without it the chase would have nowhere to go.
            target_hex: target.and_then(|target| self.body_hex(target)),
            // M12 (P1-11): `sub_5B6130` -- the RANGE half of it, which is all this port can answer.
            // Same number and same planar distance the four comparators gate on, so a guard that
            // stays put is one whose own cell would have won its comparator's range test anyway.
            target_in_weapon_range: target.is_some_and(|target| {
                self.population_placements
                    .get(target)
                    .is_some_and(|victim| {
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "the engine's own `(float)v4` on an int range column"
                        )]
                        let range = ai_node::HexComparator::effective_range(Self::ai_weapon_range(
                            placement,
                            &self.item_tables,
                        )) as f32;
                        let here = [placement.position[0], placement.position[1]];
                        let there = [victim.position[0], victim.position[1]];
                        range >= ai_node::plane_distance(here, there)
                    })
            }),
            // M9: the civilian factory's own types get civilian nodes. Before this every one of
            // them was handed a combat leaf, which saw "no weapon", went to `thinkWeaponSearch`
            // and stayed there -- nine bodies on `h_house` that never moved all battle.
            tech: placement.is_vehicle,
            civilian: match &placement.behaviour {
                ai_table::Behaviour::RandomNpc(spread) => {
                    Some(ai_turn::CivilianBehaviour::Wanders { spread: *spread })
                }
                ai_table::Behaviour::Indifferent => Some(ai_turn::CivilianBehaviour::Still),
                // M12 (P1-14): the five classes that used to come through as `Still`, which was a
                // stand-in and said so. They have their own machines now
                // (`crate::logic::ai_bot`, `ai_bus`, `ai_civil`) -- 43 placements of the shipped
                // data between them.
                ai_table::Behaviour::AdvertisingBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Advertising,
                }),
                ai_table::Behaviour::TradingBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Trading,
                }),
                ai_table::Behaviour::RepairBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Repair,
                }),
                ai_table::Behaviour::Bus(_) => Some(ai_turn::CivilianBehaviour::Bus),
                ai_table::Behaviour::Alarmist => Some(ai_turn::CivilianBehaviour::Alarmist),
                _ => None,
            },
            mood: match placement.panic.state() {
                panic::PanicState::Normal => ai_turn::Mood::Normal,
                panic::PanicState::Shock => ai_turn::Mood::Frozen,
                panic::PanicState::Panic => ai_turn::Mood::Fleeing,
                panic::PanicState::Berserk => ai_turn::Mood::Berserk,
            },
        }
    }

    fn fire(&mut self, body: usize, target: usize) -> bool {
        self.fire_between(body, target)
    }

    fn approach(&mut self, body: usize, target: usize) -> bool {
        let Some((_hex, path)) = self.ai_route_toward(body, target) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    fn reposition(&mut self, body: usize, target: usize, kind: ai_node::HexComparatorKind) -> bool {
        let Some(path) = self.ai_reposition_route(body, target, kind) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    fn flee(&mut self, body: usize, from: usize) -> bool {
        let Some((_hex, path)) = self.ai_route_away_from(body, from) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    fn body_hex(&self, body: usize) -> Option<usize> {
        self.population_placements
            .get(body)
            .map(|placement| placement.hex)
    }

    fn patrol_draw(&mut self, body: usize) -> Option<usize> {
        self.ai_patrol_draw(body)
    }

    // -- M12 (P1-12): `CivilianNode`'s own seams -----------------------------------------------

    fn roll_int(&mut self, n: u32) -> u32 {
        self.rng.next_below(n)
    }

    fn roll_real(&mut self) -> f32 {
        self.rng.next_f32()
    }

    fn civilian_point(&mut self, body: usize) -> Option<crate::logic::checkpoints::CheckPoint> {
        GameScene::civilian_point(self, body)
    }

    fn civilian_next_point(&mut self, body: usize) {
        GameScene::civilian_next_point(self, body);
    }

    /// `sub_5AE170(body, facing, 3)` -- mask `3`, so bit `0` is set and the turn IS billed, unlike
    /// the sweep's `0x187`.
    fn civilian_turn(&mut self, body: usize, facing: f32) -> bool {
        self.queue_rotation(body, facing, activity::MASK_ROTATE_CIVILIAN)
    }

    /// ⚠️ **A port DECISION, recorded in `oracle/KNOWN_DIVERGENCES.md`.** The engine reads
    /// `(*(vtbl + 12))(character)` and uses the answer both as a `>= 2` gate and as a distance in
    /// CELLS; the move-range budget in hexes is the only scalar of this port that reads sensibly as
    /// both. Nothing proves they are the same number.
    fn civilian_range(&self, body: usize) -> i32 {
        i32::try_from(self.body_budget_hexes(body)).unwrap_or(i32::MAX)
    }

    /// ⚠️ The same decision for `sub_5B23E0(sub_516680(character))`, which is a DIFFERENT accessor
    /// on a different object and is compared against `3`. Also in `KNOWN_DIVERGENCES.md`.
    fn civilian_wander_budget(&self, body: usize) -> i32 {
        i32::try_from(self.body_budget_hexes(body)).unwrap_or(i32::MAX)
    }

    /// `sub_597BA0` -- "is there a type-8 (mode 1) item to be had".
    ///
    /// **Always `false` here, and that is a missing subsystem rather than a reading**: nothing in
    /// this port can find, reach or pick up a dropped item (`Inputs::weapon_site_known` is
    /// permanently false for the same reason). The consequence is visible and worth naming: a
    /// civilian that gets shot ALWAYS raises its alarm flag, so it always runs (state `4`) on the
    /// tick after the hit instead of ever taking the "grab that weapon and shoot back" branch
    /// straight away.
    fn civilian_weapon_nearby(&self, _body: usize) -> bool {
        false
    }

    /// `sub_516A10(character, 1)` **with a non-empty stack** -- a weapon that can actually fire.
    ///
    /// ⚠️ **Narrowed at P1-17, and the narrowing is what makes the reload branch reachable.** While
    /// this answered the wider "is there a weapon in the hands at all"
    /// ([`Self::civilian_has_weapon`]'s question) it was never `true` and `false` at the same time
    /// as its sibling, so `CivilianNode`'s "I have a gun but it is empty -> reload" arm could not be
    /// entered by any body. The pair now asks the two different questions the node asks:
    /// [`carried::armed_slot`] reports the rounds, and an empty magazine reads as unloaded.
    fn civilian_loaded_weapon(&self, body: usize) -> bool {
        self.population_placements
            .get(body)
            .and_then(|placement| carried::armed_slot(&placement.inventory, &self.item_tables))
            .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
    }

    /// `sub_516A10(character, 1)` alone -- a weapon in the hands, loaded or not.
    fn civilian_has_weapon(&self, body: usize) -> bool {
        self.population_placements
            .get(body)
            .is_some_and(|placement| Self::body_weapon(placement, &self.item_tables).is_some())
    }

    /// `sub_599EA0`'s own-container reload -- the same [`Self::reload_body`] the player's own key
    /// reaches, so a civilian is priced (`mp2reload`) and refused (`sub_566AD0`) exactly as a
    /// player body is.
    fn civilian_reload(&mut self, body: usize) -> bool {
        self.reload_body(body).is_some()
    }

    /// `sub_545F70(entity->graphHuman(), 1 | 2)` -- a frightened civilian runs, and stops running
    /// when the fright wears off.
    ///
    /// The same [`Self::set_gait`] the posture buttons call, so the gait change reprices
    /// `mp_per_hex` and drops the move-range overlay exactly as a player's does.
    fn civilian_set_gait(&mut self, body: usize, gait: movepoints::Gait) {
        GameScene::set_gait(self, body, gait);
    }

    fn civilian_hostile(&self, body: usize, factions: u32) -> Option<usize> {
        self.civilian_hostile_in_sight(body, factions)
    }

    fn civilian_away_from(&self, body: usize, target: usize) -> Option<[f32; 3]> {
        let me = self.population_placements.get(body)?.position;
        let him = self.population_placements.get(target)?.position;
        Some([me[0] - him[0], me[1] - him[1], me[2] - him[2]])
    }

    fn civilian_flee_cell(&self, body: usize, away: [f32; 3], range: i32) -> Option<usize> {
        self.civilian_projected_cell(body, away, range)
    }

    fn civilian_cell_offset(&self, body: usize, dx: i32, dy: i32) -> Option<usize> {
        self.civilian_offset_cell(body, dx, dy)
    }

    /// `sub_5B59A0` -- the nearest object of type `7`.
    ///
    /// **Always `None`**: this port has no index of the engine's typed level objects, so the 40%
    /// branch of state `8` can never be taken and every civilian falls through to its route point.
    /// Recorded in `oracle/KNOWN_DIVERGENCES.md` rather than approximated with some other object
    /// list, which would put civilians in places the engine never sends them.
    fn civilian_interest_cell(&mut self, _body: usize) -> Option<usize> {
        None
    }

    fn take_civilian_hit(&mut self, body: usize) -> Option<ai_node::CivilianAttacker> {
        self.population_placements
            .get_mut(body)?
            .civilian_hit
            .take()
    }

    fn patrol_walk(&mut self, body: usize, target: usize) -> bool {
        let Some(path) = self.ai_patrol_path(body, target) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    // -- M12 (P1-14): the BOT seams ------------------------------------------------------------

    /// `sub_5B4CB0(myId, &out, 256)`, and the mask is **not** reproduced.
    ///
    /// ⚠️ **A port DECISION, recorded in `oracle/KNOWN_DIVERGENCES.md`.** The bit `256` is one of
    /// `sub_516AC0`'s relation flags and `docs/audit/recon-bots-and-buses.md` records, as a
    /// negative result, that nothing in the corpus says which relation it encodes. What is
    /// answered here is this port's own vision -- every OTHER living body this one can see -- with
    /// no relation filter at all. The consequence is that an `a_bot` follows the first thing it
    /// sees rather than whatever class the bit selects.
    ///
    /// The ZONE half of `sub_5B4E00` IS reproduced: a trading bot's candidate must additionally
    /// stand on one of its own cells (`sub_5B5C70`).
    fn bot_visible_targets(&mut self, body: usize, zone: Option<ai_bot::BotZone>) -> Vec<usize> {
        let cells = zone.map(|zone| self.bot_zone_cells(zone));
        self.visible_bodies_matching(body, |other| {
            if self.is_dead(other) {
                return false;
            }
            match (&cells, self.body_hex(other)) {
                (None, _) => true,
                (Some(cells), Some(hex)) => cells.contains(&hex),
                (Some(_), None) => false,
            }
        })
        .unwrap_or_default()
    }

    /// `sub_55C270(entity, 0, &out, 4)`, intersected with the zone when the class has one.
    ///
    /// The flood is [`Self::ai_patrol_draw`]'s own -- `PassField` bounded by the body's move
    /// points, which is what `MPLimitDrv` makes of the engine's mode `4`. The intersection is
    /// [`crate::logic::ai_node::keep_reachable`] (`sub_5B54F0`) run the other way round: the
    /// engine filters the zone by the flood, this filters the flood by the zone, and the set is
    /// the same one.
    fn bot_reachable_cells(&mut self, body: usize, zone: Option<ai_bot::BotZone>) -> Vec<usize> {
        let Some(here) = self.body_hex(body) else {
            return Vec::new();
        };
        let budget = self.body_budget_hexes(body);
        if budget == 0 {
            return Vec::new();
        }
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, here, occupant_lookup(&occupancy));
        let reachable: Vec<usize> = field.reachable(budget).filter(|&hex| hex != here).collect();
        let Some(zone) = zone else {
            return reachable;
        };
        let cells = self.bot_zone_cells(zone);
        reachable
            .into_iter()
            .filter(|hex| cells.contains(hex))
            .collect()
    }

    fn bot_can_see(&self, body: usize, target: usize) -> bool {
        !self.is_dead(target) && self.sees_any_matching(body, |other| other == target)
    }

    fn bot_target_in_zone(&self, body: usize, target: usize, zone: ai_bot::BotZone) -> bool {
        let _ = body;
        self.body_hex(target)
            .is_some_and(|hex| self.bot_zone_cells(zone).contains(&hex))
    }

    /// `sub_55CC20(target)` + `sub_55CAA0(target)` -- where to walk in order to reach a target.
    ///
    /// The engine asks a `PassFieldCalcer` for the cell it would approach the target on; this port
    /// has no such object, so it answers the target's OWN cell, which is what
    /// [`Self::ai_patrol_path`] then routes toward. A port decision, in
    /// `oracle/KNOWN_DIVERGENCES.md`: the bot walks at its target rather than to the cell the
    /// engine's calcer would have chosen beside it.
    fn bot_approach_cell(&mut self, body: usize, target: usize) -> Option<usize> {
        let _ = body;
        if self.is_dead(target) {
            return None;
        }
        self.body_hex(target)
    }

    /// `sub_5B71F0(myId, &(mine + (1, 1, 1)), &activity, &error)` -- the repair bot's "repair".
    ///
    /// **P1-18: this fires now.** It used to answer `false` unconditionally, on the reading that a
    /// shot needs a target body; reading `sub_5B71F0` on the bytes showed the opposite -- it has no
    /// target at all, because the descriptor it builds names the SHOOTER
    /// (`0x5b72f0 push esi`, and `esi` is `[ebp+8]`). [`Self::shoot_at_point`] is that factory, and
    /// what a repair bot does is stand over its work firing its own `hcyber` into its feet for
    /// three turns.
    ///
    /// The point is `sub_59B200`'s: the bot's own world position plus `1.0f` on each of the three
    /// axes. **The constant is bytes, not the decompiler** -- `0x59b328 movss xmm0, [0x68210c]` and
    /// the four bytes there are `00 00 80 3f`.
    fn bot_repair_shot(&mut self, body: usize) -> bool {
        let Some(position) = self
            .population_placements
            .get(body)
            .map(|placement| placement.position)
        else {
            return false;
        };
        self.shoot_at_point(
            body,
            [position[0] + 1.0, position[1] + 1.0, position[2] + 1.0],
        )
    }

    /// `sub_598390`'s home cell: where the trading bot was placed.
    ///
    /// The engine reads it out of the save stream; this port has none, so the placement's own hex
    /// is used. They are the same cell on a level that has just been loaded, which is every level
    /// this port can produce.
    fn bot_home_cell(&self, body: usize) -> Option<usize> {
        self.population_placements
            .get(body)
            .map(|placement| placement.hex)
    }

    // -- M12 (P1-14): the ALARMIST seam ---------------------------------------------------------

    /// `*(byte)(entity->slot5() + 36) = 1` -- force this body's panic selector to `shock`.
    ///
    /// The write and the read are two halves of one mechanism that this port had separately and
    /// could not connect: [`crate::logic::panic::PanicSelector::evaluate`] has taken a
    /// `forced_shock` flag since M7.3 with the note "a body field this port has no equivalent
    /// for", and `sub_59C6C0` is its only writer in the whole engine. See
    /// [`crate::logic::ai_civil`].
    ///
    /// Applied by evaluating the selector immediately, because that is what the engine's own
    /// branch does -- `sub_5834E0` answers `shock` from the flag WITHOUT touching the generator,
    /// so there is no roll to defer.
    fn force_shock(&mut self, body: usize) {
        let table = std::mem::take(&mut self.panic_table);
        if let Some(placement) = self.population_placements.get_mut(body) {
            let morale = placement.morale.unwrap_or(0);
            let before = placement.panic.state();
            let after = placement
                .panic
                .evaluate(&table, morale, true, false, &mut self.rng);
            if before != after {
                eprintln!(
                    "kdr level {}: alarmist body {body}: {before:?} -> {after:?} (forced)",
                    self.level_name
                );
            }
        }
        self.panic_table = table;
    }

    fn turn_toward(&mut self, body: usize, target: usize) -> bool {
        self.start_ai_turn(body, target)
    }

    fn sweep_turn(&mut self, body: usize, leg: u32) -> bool {
        self.start_sweep_leg(body, leg)
    }

    /// M11: `sub_596A40(group, self, 0, &target, 22.0)` -- the broadcast that raises
    /// `enemy_reported` on the allies who did not see the enemy themselves.
    ///
    /// PROVED BY DISASSEMBLER for the radius (`0x5a67da  movss xmm0, [0x697c3c]`; `0x697c3c` holds
    /// `00 00 b0 41` = `22.0f`) and for the shape: `sub_596A40` walks the group's node list, skips
    /// the caller, computes a 3-D distance between the two bodies' world points and calls slot
    /// `+36` on every one within the radius.
    ///
    /// The receiver, `sub_5A5460`, keeps the CLOSEST report -- reproduced below.
    fn alert_allies(&mut self, body: usize, target: usize) {
        let Some((origin, side)) = self
            .population_placements
            .get(body)
            .map(|placement| (placement.position, turn::side_of_team(&placement.team)))
        else {
            return;
        };
        let Some(enemy_hex) = self.body_hex(target) else {
            return;
        };
        let Some(enemy_pos) = self
            .population_placements
            .get(target)
            .map(|placement| placement.position)
        else {
            return;
        };
        // Decided first, written afterwards: the "closest report wins" test reads the grid, and the
        // write borrows the placements mutably.
        let mut told: Vec<usize> = Vec::new();
        for (index, placement) in self.population_placements.iter().enumerate() {
            if index == body {
                continue;
            }
            if turn::side_of_team(&placement.team) != side {
                continue;
            }
            if placement.health.is_some_and(|health| health.is_dead()) {
                continue;
            }
            let listener = placement.position;
            if distance3(listener, origin) > ALERT_RADIUS {
                continue;
            }
            // `sub_5A5460`: with a report already stored, the new one wins only if its cell is
            // nearer to the LISTENER than the stored cell is.
            let replace = match placement.reported_enemy_at {
                None => true,
                Some(stored) => match self.hex_world_point(stored) {
                    Some(stored_point) => {
                        distance3(listener, enemy_pos) < distance3(listener, stored_point)
                    }
                    // A stored cell that no longer resolves is worse than any live report.
                    None => true,
                },
            };
            if replace {
                told.push(index);
            }
        }
        for index in told {
            self.population_placements[index].reported_enemy_at = Some(enemy_hex);
        }
    }

    /// M11: the tail of `sub_5A5230` (`ShotAt`) and `sub_5A5000` (`Reported`) -- hand the node the
    /// cell to chase and clear the flag that offered it (`*(this+68) = 0` / `*(this+12) = 0`), so
    /// one shot cannot start the same chase on every later turn.
    fn take_pursuit_trigger(
        &mut self,
        body: usize,
        which: ai_node::PursuitTrigger,
    ) -> Option<usize> {
        let placement = self.population_placements.get_mut(body)?;
        match which {
            ai_node::PursuitTrigger::ShotAt => placement.shot_at_from.take(),
            ai_node::PursuitTrigger::Reported => placement.reported_enemy_at.take(),
        }
    }

    /// M11: `sub_5A44A0`'s state gate. The engine never RAISES the shot-at flag while the node sits
    /// in state `2`, `3` or `4`; this port raises it on the body when damage lands and drops it here
    /// on the frames the engine would have refused.
    fn forget_being_shot_at(&mut self, body: usize) {
        if let Some(placement) = self.population_placements.get_mut(body) {
            placement.shot_at_from = None;
        }
    }
}

/// M11: how far "я увидел врага!" carries -- `sub_596A40`'s own last argument.
///
/// PROVED BY DISASSEMBLER: `0x5a67da  movss xmm0, dword ptr [0x697c3c]`, and the four bytes at
/// `0x697c3c` are `00 00 b0 41` = `22.0f`. The same constant appears in `thinkLookRound` and
/// `thinkPursuit`, and it is the same one `sub_5A13D0` uses -- it is the group's alert range, not
/// anything to do with patrol radii.
const ALERT_RADIUS: f32 = 22.0;

/// M11: how close a shot has to land for a body that was not its target to notice.
///
/// PROVED BY DISASSEMBLER: `sub_5A44A0` compares the distance against `[0x697c18]`
/// (`0x5a4511 movss xmm0, dword ptr [0x697c18]`, `0x5a451c comiss xmm0, xmm1`, `0x5a451f ja`), and
/// the four bytes at `0x697c18` are `00 00 a0 40` = `5.0f`. A body that WAS the target notices
/// whatever the distance.
const NEAR_MISS_RADIUS: f32 = 5.0;

/// Plain 3-D distance between two world points, which is what both radii above are measured in
/// (`sub_596A40` and `sub_5A44A0` each square three differences and take one `sqrt`).
fn distance3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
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
        let pose_before = self.camera.pose();
        self.drive_camera_input(dt.as_secs_f32());
        // ⭐ M8 (camera block, A2): one frame of the focus flight -- `Cameraman::MoveTo`'s own
        // 0.2 s, the live-run complaint «слишком быстро -- в ориге это плавно». Runs AFTER
        // `Camera::update` because a player touching `WASDQE` this frame has already cancelled the
        // flight by then, and a cancelled flight must not get one last frame of travel.
        self.camera.advance_flight(dt.as_secs_f32());
        // ⭐ A6: the level's opening camera move, made once, on the first frame that has a squad to
        // move to. See `Self::squad_introduced` for why this is a hypothesis and what it replaced.
        if !self.squad_introduced {
            if let Some(position) = self.focus_subject_position() {
                self.center_camera_on(position);
                self.squad_introduced = true;
            }
        }
        // ...and A4/A5: re-aim the orbit at what the view is on, then keep the view inside the map.
        self.settle_camera();
        if self.camera.pose() != pose_before {
            // M5.4 CRITICAL FIX: `WASDQE` moving the camera invalidates `Self::cursor_pick` just
            // as much as the cursor itself moving does -- see `Self::cursor_pick_dirty`'s own doc
            // for why an earlier revision (dirtying only from `UiEvent::CursorPosition`) left the
            // overlay's `path` aimed at a hex the camera had long since moved away from.
            self.cursor_pick_dirty = true;
        }
        // M2.6: real elapsed time advances the level clock every tick, mirroring the original's
        // own per-frame `dword_70D960 += elapsed seconds` accumulator (recon
        // `ANIMATION-AND-COLOR.md`'s Q1). `set_clock_seconds` overrides this for deterministic
        // tests/captures.
        self.clock_seconds += dt.as_secs_f32();
        // M5.5b: the one active walker, if any, advances on the same real-time `dt` the camera
        // just did.
        self.advance_active_movement(dt.as_secs_f32());
        // M8.3: and the one body turning on the spot, on the same clock -- `RotateActivity`.
        self.advance_active_rotation(dt.as_secs_f32());
        // M13 (P1-16): ...and the one body SHOOTING -- `ShootActivity`, ticked here for the same
        // reason the other two are: in the original all three sit in the node's slot `+0x10` and
        // `sub_5B8750` ticks whatever is there, once per frame, without caring which class it is.
        self.advance_active_shot(dt.as_secs_f32());
        // M7.1: one frame of `sub_557150`'s turn driver, exactly where the original runs it -- slot
        // 3 of `UsualLogicFrame`'s vtable (`sub_510280`) drives it once per frame, not on a key.
        self.pump_turn_ring();
        // The audio engine's own frame: the listener follows the camera, and the emitters parked
        // by the one-shots this frame's events raised are released once their voices are done.
        self.update_listener();
        self.sound.reap();
        SceneCmd::Redraw
    }

    fn on_event(&mut self, event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        // ⭐ M8 (camera block): every button edge is latched for `sub_402CF0`'s own gestures BEFORE
        // the match below decides what else the click means -- the camera's gestures and the
        // tactical click are two readings of the same event, not competing ones. Same reasoning
        // `PressedKeys::shift` records: one place to get right, and one place
        // (`UiEvent::Focused(false)`) to clear.
        if let UiEvent::MouseButton { state, button } = &event {
            let pressed = *state == UiElementState::Pressed;
            match button {
                UiMouseButton::Left => self.held_mouse_buttons.0 = pressed,
                UiMouseButton::Right => self.held_mouse_buttons.1 = pressed,
                UiMouseButton::Middle => self.held_mouse_buttons.2 = pressed,
                _ => {}
            }
        }
        match event {
            UiEvent::Key {
                code,
                state,
                repeat,
            } => {
                let pressed = state == UiElementState::Pressed;
                self.pressed.set(code, pressed);
                // ⭐ M8 block 4, part C ≙ `GameFormDetail::UsualInputManager::update`
                // (`sub_56A420`, `0x56A420`) -- the ORIGINAL's keyboard, replacing the temporary
                // letters this port had invented for eight milestones.
                //
                // The binding table is recovered twice over, and the two readings agree:
                // `sub_56A420` indexes `byte_70DB88[256]` (pressed this frame) and
                // `byte_70DC88[256]` (held) by DIK scan code, and `Scripts/Logic/str_res.txt`
                // prints the same keys on the panel buttons in Russian
                // (`gs_tip_run` «Бежать (R)», `gs_tip_sit` «Сидеть (S)», `gs_tip_reload`
                // «Перезарядить (E)», `gs_tip_roof` «Крыши (Home)», `gs_tip_backpack` «Рюкзак (B)»,
                // `gs_tip_end_turn` «Передать ход (Enter)», `gs_tip_journal` «Журнал (J)»,
                // `gs_tip_visibility` «Зоны видимости (Заж. L)», `gs_tip_use` «Использовать
                // (заж. Alt)», `gs_tip_weapon` «Оружие в руках (заж. Ctrl)»). Full table:
                // `docs/audit/m8/recon-screens.md` §5.3.
                //
                // `alternate-sit-key` (`sub_55D7B0`, `scripts/version.txt`) would swap `S`↔`C` and
                // `/`↔`,`; the shipped data has no such file, so the default column is what runs
                // and the flag is not modelled.

                // M8 block 5: latch the five modifier keys on every edge, press AND release --
                // the original reads `byte_70DC88[DIK]`, an array DirectInput keeps current for
                // it, and a winit port has to rebuild that array from events. `repeat` is
                // deliberately ignored: "is the key down" has no notion of auto-repeat.
                match code {
                    KeyCode::AltLeft | KeyCode::AltRight => self.held_keys.alt = pressed,
                    KeyCode::ControlLeft | KeyCode::ControlRight => self.held_keys.ctrl = pressed,
                    KeyCode::ShiftLeft | KeyCode::ShiftRight => self.held_keys.shift = pressed,
                    KeyCode::KeyH => self.held_keys.hack = pressed,
                    KeyCode::KeyG => self.held_keys.swap = pressed,
                    _ => {}
                }
                // `L` HELD is the visibility overlay -- `sub_547CC0(0, on)`, and the tip says
                // «Заж. L» rather than a press. The port's own hex overlay is the nearest thing it
                // has to the original's zones, so that is what it shows.
                if code == KeyCode::KeyL && !repeat {
                    self.grid_overlay_visible = pressed;
                    self.grid_overlay_dirty = true;
                }

                // `Esc`: an open screen closes first, then a selection is dropped, then the mouse
                // is released, and only a fourth press leaves the level. `is_tip_back` is
                // «Закрыть (Esc)», so the screen is the original's own first step.
                if pressed && code == KeyCode::Escape {
                    // M8 block 9: the hidden-movement curtain is NOT one of them. Nothing in the
                    // original can close it -- only `FormMgr::enter_game`/`enter_panic` change the
                    // form, and neither is reachable from a key. Letting `Esc` do it here would
                    // leave the player watching a turn the engine says it is hiding.
                    if self.forms.curtain_up(self.screens) {
                        return SceneCmd::Continue;
                    }
                    if self.screens.current().screen_name().is_some() {
                        self.open_screen(crate::logic::screens::GameScreenState::None);
                        return SceneCmd::Redraw;
                    }
                    if self.selected.is_some() {
                        self.deselect();
                        return SceneCmd::Redraw;
                    }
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

                if !pressed {
                    return SceneCmd::Redraw;
                }

                // While a screen is up, the world's keys are dead -- the original swaps the whole
                // input manager (`EmptyInputManager`, vtable `0x693D30`) rather than testing each
                // key. The CAMERA's keys die separately, through `sub_522510(0)`
                // ([`crate::logic::screens::Gates::camera_input`]); the world itself keeps
                // running under an open screen.
                if self.screens.current().screen_name().is_some() {
                    return SceneCmd::Redraw;
                }

                match code {
                    // -------- the original's own bindings --------
                    // `Enter` / `NumpadEnter` (DIK 0x1C / 0x9C, `byte_70DBA4` + `byte_70DC24`):
                    // end the turn, gated on `endturn_hot` being visible.
                    KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                        if !self.player_input_locked() {
                            self.turn_ring.end_turn_current();
                        }
                    }
                    // `R` (0x13): run ⇄ stand -- `Switch2Run`/`Switch2Stand`, the HUD's own k = 0.
                    KeyCode::KeyR if !repeat => {
                        if !self.player_input_locked() {
                            self.run_hud_action(crate::level::hud::HudAction::ToggleRun);
                        }
                    }
                    // `S` (0x1F): crouch ⇄ stand, the HUD's k = 1.
                    KeyCode::KeyS if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleCrouch);
                    }
                    // `W` (0x11): stand up UNCONDITIONALLY -- a separate key in `sub_56A420`, not
                    // the same toggle.
                    KeyCode::KeyW if !repeat => {
                        if !self.player_input_locked() {
                            self.stand_selected_up();
                        }
                    }
                    // `E` (0x12): reload -- `sub_566AD0` -> `sub_568A90`.
                    KeyCode::KeyE if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::Reload);
                    }
                    // `/` (0x35), `.` (0x34), `,` (0x33): the three fire modes, which are BUTTONS
                    // in the panel and single keys here, exactly as the original has them.
                    KeyCode::Slash if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectAimshot);
                    }
                    KeyCode::Period if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectSnapshot);
                    }
                    KeyCode::Comma if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::SelectAutoshot);
                    }
                    // `Home` (0xC7): roofs -- `sub_570080`, the very code the `roof` widget runs.
                    KeyCode::Home if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::ToggleRoof);
                    }
                    // `N` (0x31): the next soldier -- `GameFormHeroScroller` -> `sub_56B0E0`.
                    KeyCode::KeyN if !repeat => {
                        if !self.player_input_locked() {
                            self.cycle_squad_selection();
                        }
                    }
                    // `J` (0x24) journal, `M` (0x32) menu, `I` (0x17) inventory, `B` (0x30)
                    // backpack -- four screens, and this port has frames for three of them.
                    KeyCode::KeyJ if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::OpenJournal);
                    }
                    KeyCode::KeyM if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::OpenMenu);
                    }
                    KeyCode::KeyI | KeyCode::KeyB if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::OpenBackpack);
                    }
                    // `[` (0x1A) / `]` (0x1B): the item in hand -- the same `sub_56EFF0` the two
                    // HUD arrows call.
                    KeyCode::BracketLeft if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::PreviousItem);
                    }
                    KeyCode::BracketRight if !repeat => {
                        self.run_hud_action(crate::level::hud::HudAction::NextItem);
                    }
                    // `Space` (0x39): the camera to the selected soldier over the original's own
                    // 0.2 s (`0x3E4CCCCD`), landing `Camera::FOCUS_DISTANCE` = 11 units away at
                    // 45° (`sub_494300` + `sub_4939E0`). Falls back to the squad when nothing is
                    // selected -- see `Self::focus_subject_position`, which is live-run defect A1.
                    KeyCode::Space if !repeat => {
                        if let Some(position) = self.focus_subject_position() {
                            self.center_camera_on(position);
                        }
                    }

                    // -------- kept, and each one is an addition of this port --------
                    // `F`: the camera reset M2 put on `R`, moved because `R` is the original's run
                    // toggle. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
                    KeyCode::KeyF => {
                        self.camera.reset();
                        // M5.4 CRITICAL FIX: a camera reset is a pose change `Self::tick`'s own
                        // before/after compare never sees (this runs in `on_event`, not `tick`).
                        self.cursor_pick_dirty = true;
                    }
                    // `G`: the debug hex overlay. Doubles as the `swap` cursor modifier while held,
                    // latched above.
                    KeyCode::KeyG => {
                        self.grid_overlay_visible = !self.grid_overlay_visible;
                        self.grid_overlay_dirty = true;
                    }
                    // `T`: free-look ⇄ tactical cursor. The original has no free-look mode at all,
                    // so the toggle only exists when `-freelook` asked for one; otherwise the
                    // tactical cursor is the only mode there is and `T` is inert.
                    KeyCode::KeyT if !repeat && self.free_look_enabled => {
                        self.tactical_cursor = !self.tactical_cursor;
                        if self.tactical_cursor {
                            self.captured = false;
                            self.pressed.clear();
                            self.cursor_pick_dirty = true;
                            self.refresh_cursor_pick_if_dirty();
                        } else {
                            self.cursor_pick = None;
                            self.cursor_pick_dirty = false;
                        }
                    }
                    // `P`: the `-possess-any` debug flag.
                    KeyCode::KeyP if !repeat => {
                        self.possess_any = !self.possess_any;
                        eprintln!(
                            "kdr level {}: possess_any = {}",
                            self.level_name, self.possess_any
                        );
                    }
                    // `H`: the sticky hack mode. This one IS the original's
                    // (`gs_tip_special` «Взломать (Заж. H)»), kept from M8 block 8.
                    KeyCode::KeyH if !repeat => self.toggle_hack_mode(),
                    // `K`: the medikit. The original has no hotkey (it is an inventory action).
                    KeyCode::KeyK if !repeat => {
                        if let Some(index) = self.selected {
                            match self.use_medikit(index) {
                                Some(done) => eprintln!(
                                    "kdr level {}: body #{index} treated: +{}",
                                    self.level_name, done.restored
                                ),
                                None => eprintln!(
                                    "kdr level {}: body #{index} has no usable medikit",
                                    self.level_name
                                ),
                            }
                        }
                    }
                    // `V`: the grenade. Kept DESPITE being an addition, and this is the one
                    // deliberate exception to "replace, do not add": the original throws from the
                    // panel through `GrenadeThrowManager`'s aiming cursor, which this port does not
                    // have, so removing the key would make grenades unreachable rather than
                    // faithful. `X` (the shot) had no such excuse and is GONE -- Ctrl-click is the
                    // original's own trigger and this port already resolves it
                    // (`CursorManager::Attack`).
                    KeyCode::KeyV if !repeat => {
                        self.throw_at_cursor();
                    }
                    // ⭐ M8 блок 3, `Z`: подобрать предмет с земли под ногами выбранного бойца.
                    // В оригинале это перетаскивание из слота `S_GROUND` экрана инвентаря, и
                    // экрана у порта пока нет -- клавиша стоит на том же основании, что `K`/`V`.
                    // Без неё `sub_527F80` и `sub_5275C0` не исполнялись бы в игре ни разу, а
                    // всё, что упало с убитого, оставалось бы на земле навсегда.
                    //
                    // Буква произвольна: все мнемоничные заняты, а `U` НЕЛЬЗЯ -- она снята
                    // намеренно, потому что Alt-клик уже разрешает `CursorManager::Use`
                    // (`KNOWN_DIVERGENCES.md`, раздел про горячие клавиши).
                    KeyCode::KeyZ if !repeat => {
                        if let Some(index) = self.selected {
                            self.pick_up_from_ground(index);
                        }
                    }
                    _ => {}
                }

                // The number row. `1`..`9`, `0` select squad members in the original
                // (`sub_569D80` reads `byte_70DB8A..93`, i.e. `DIK_1..DIK_0`); this port's own
                // `exit_N` level change, which used to own them, moves to `Shift` + the digit and
                // is recorded as an addition.
                //
                // P1-17: the original's `sub_56B8F0` digit selection sits inside the skipped
                // `sub_56A420` block, so it does not act mid-activity either.
                if let Some(slot) = digit_hero_slot(code) {
                    if self.pressed.shift {
                        if let Some(exit) = digit_exit_slot(code) {
                            return self.go_through_exit(exit);
                        }
                    } else if !self.player_input_locked() {
                        self.select_squad_slot(slot as usize);
                    }
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                button: UiMouseButton::Left,
            } if self.tactical_cursor => {
                // M5.4: the tactical cursor's own click -- pick/select, never grabs the mouse (the
                // whole point of the mode, `Self::tactical_cursor`'s own doc).
                //
                // ⭐ M8 block 4: the INTERFACE gets the click first, exactly as the original's
                // `Widget::OnMouseButton` (slot 28) bubbles it through the widget tree before
                // `GameForm` ever hears of it -- and whether it was swallowed is what feeds
                // `over_ui`.
                let (x, y) = self
                    .cursor_screen
                    .map_or((-1, -1), |(x, y)| (x as i32, y as i32));
                let (width, height) = (self.frame_size.0 as i32, self.frame_size.1 as i32);
                let over_ui = self.screen_click(x, y, width, height);
                self.handle_tactical_click(over_ui);
                SceneCmd::Redraw
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } if self.tactical_cursor => {
                // A non-left click in tactical mode is not bound to anything (yet) -- deliberately
                // NOT falling through to the free-look capture below, so a stray right-click while
                // aiming the tactical cursor cannot silently steal the mouse out from under it.
                SceneCmd::Continue
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } if self.free_look_enabled => {
                self.captured = true;
                SceneCmd::Redraw
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } => {
                // Free-look is off (the default): the mouse never grabs the camera. Without this
                // arm the click fell through to the capture above, span the view, and left the
                // player with no way back that the game had told them about.
                SceneCmd::Continue
            }
            UiEvent::RelativeMouseMotion { delta } if self.captured => {
                let (x, y) = delta;
                if x.is_finite() && y.is_finite() {
                    self.camera.look((x as f32) * 0.003, -(y as f32) * 0.003);
                }
                SceneCmd::Redraw
            }
            UiEvent::CursorPosition { physical } => {
                // M5.4: `skin_ui::window::route_cursor` reports this for a GPU scene regardless of
                // `Self::cursor_mode` (Captured or Released) -- [`Self::refresh_cursor_pick_if_dirty`]'s
                // own `tactical_cursor && !captured` guard is what actually restricts picking to
                // the tactical cursor's own free-mouse mode, not this handler.
                //
                // M5.4 CRITICAL FIX: this only marks the pick DIRTY now, rather than recomputing
                // it immediately -- an earlier revision called `update_cursor_pick` straight from
                // here, which is exactly the design `Self::cursor_pick_dirty`'s own doc explains
                // was the bug: correct only for "mouse moved, camera still", stale the instant the
                // camera moves under a stationary cursor. `Self::render` (or, for a click arriving
                // before the next `render`, `Self::handle_tactical_click`) is what actually
                // refreshes it now.
                let position = (physical.0 as f32, physical.1 as f32);
                // ⭐ M8 (camera block): the per-frame motion `sub_402CF0` needs (`dword_70DA48`/
                // `dword_70DA4C`). Accumulated here and consumed once per tick, so a frame that saw
                // three cursor events drags exactly as far as one that saw a single big jump.
                if let Some((previous_x, previous_y)) = self.cursor_screen {
                    self.cursor_delta.0 += position.0 - previous_x;
                    self.cursor_delta.1 += position.1 - previous_y;
                }
                self.cursor_screen = Some(position);
                self.cursor_pick_dirty = true;
                SceneCmd::Redraw
            }
            UiEvent::Wheel(delta) => {
                let units = match delta {
                    UiWheelDelta::Lines(_, y) => y,
                    UiWheelDelta::Pixels(_, y) => (y / 120.0) as f32,
                };
                // ⭐ M8 (camera block): the wheel is the ZOOM, as it is in the original --
                // `sub_402CF0`'s `dword_70DA50` path feeds `sub_4C63D0`, which moves the eye along
                // the view ray and clamps the distance to the pivot into `[7, 40]`. Changing the
                // FLY SPEED with it was this port's own invention and is what made "приблизить
                // камеру" impossible: no amount of scrolling brought the camera any closer.
                //
                // Speed keeps a control, on `Shift`+wheel, because the arrow keys still need one
                // (the original's is a settings slider, `Scripts/interface/System.txt:6`).
                if self.pressed.shift {
                    // `Shift`+wheel stands in for the original's settings slider. In `-freelook` it
                    // scales that mode's own fly rate, otherwise `game.camera_speed`, which is what
                    // every line of `sub_402CF0` is multiplied by.
                    if self.free_look_enabled {
                        self.camera.adjust_speed_from_wheel(units);
                    } else {
                        self.camera.adjust_camera_speed_from_wheel(units);
                    }
                } else {
                    self.camera.zoom_from_wheel(units);
                }
                // A zoom moves the eye, so the hex under a stationary cursor changes -- the same
                // invalidation `Self::tick` does after `Camera::update`.
                self.cursor_pick_dirty = true;
                SceneCmd::Redraw
            }
            UiEvent::Focused(false) => {
                // An Alt-Tab away with a button physically held must not leave the camera orbiting
                // forever -- the exact failure `PressedKeys::shift`'s own doc records for keys.
                self.held_mouse_buttons = (false, false, false);
                self.cursor_delta = (0.0, 0.0);
                self.captured = false;
                self.pressed.clear();
                SceneCmd::Redraw
            }
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, _ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>) {
        // M5.4: cached for `Self::update_cursor_pick`, which needs a live physical size to
        // unproject against but can also run from the EVENT loop (`Self::refresh_cursor_pick_if_dirty`),
        // with no `GpuFrame` of its own there (`Self::frame_size`'s own doc). Updated
        // unconditionally, even on the early-return GPU-error/failure paths below, so a size that
        // changed while the GPU was broken is not lost the moment it recovers. A size that
        // actually CHANGED also dirties the pick -- `Self::cursor_pick_dirty`'s own doc lists this
        // as one of its invalidation sites (unproject math depends on `width`/`height` directly).
        let new_frame_size = (frame.width, frame.height);
        if new_frame_size != self.frame_size {
            self.frame_size = new_frame_size;
            self.cursor_pick_dirty = true;
        }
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
        // M5.4 CRITICAL FIX: the ONE authoritative refresh point -- see
        // `Self::cursor_pick_dirty`'s own doc for the full list of sites that can set it, and why
        // an earlier revision (recomputing only from `UiEvent::CursorPosition`) left `Self::cursor_pick`
        // stale under camera movement. Must run BEFORE `GridOverlayKey` is built below, so this
        // frame's overlay reflects whatever the pick refresh just found, not last frame's.
        self.refresh_cursor_pick_if_dirty();
        // ⭐ M8 (A) ≙ `sub_4B84E0`: while the camera rides a bone, its pose is rebuilt here, from
        // the pose the population update left on that body.
        //
        // ⚠️ **One frame late, and deliberately so.** `SkinPass::update` runs inside
        // `GpuLevel::render` below, so what this reads is the pose of the PREVIOUS frame. Sampling
        // the clip a second time here to get today's would put the eye on a pose the body itself is
        // not drawn in -- the same trap `Instance::update_held` documents for the held prop.
        // Recorded in `oracle/KNOWN_DIVERGENCES.md`.
        if self.drive_person_camera() {
            self.cursor_pick_dirty = true;
        }
        // M5.3/M5.4: recomputed only when the CURRENT key (`Self::overlay_anchor_hex` +
        // `Self::cursor_target_hex`) disagrees with whatever `Self::grid_overlay` was last cached
        // under -- see `GridOverlayKey`'s own doc for why this is a named key rather than an
        // ever-Some-after-the-first-call cache. A key miss also marks the overlay dirty: the
        // CONTENT changed, so the GPU needs the new content regardless of `grid_overlay_visible`.
        let current_key = GridOverlayKey {
            anchor: self.overlay_anchor_hex(),
            cursor: self.cursor_target_hex(),
        };
        if self.grid_overlay.as_ref().map(|(key, _)| *key) != Some(current_key) {
            self.grid_overlay = Some((current_key, self.grid_overlay_layers()));
            self.grid_overlay_dirty = true;
        }
        // M5.5b/M5.5c: read before `self.gpu` is borrowed mutably below (`Self::active_movement_transform`/
        // `Self::active_movement_action`/`Self::take_stopped_movement_action` all take `&self`/
        // `&mut self`, which would otherwise alias the `&mut self.gpu` borrow next). This point is
        // already past both early-return GPU-error paths above, so `Self::just_stopped_movement`
        // stays queued (not consumed, not lost) across any `render` call that returns before here --
        // the NEXT one that reaches this point still finds it and pushes the one `Action::Stay`
        // request a body that arrived needs.
        let active_movement_transform = self.active_movement_transform();
        let active_movement_action = self.active_movement_action();
        let stopped_movement_action = self.take_stopped_movement_action();
        // M13 (P1-16): and the shooting activity's own clip request, taken here for the same borrow
        // reason -- `GraphEntity` slot 6, i.e. the frame a body raises its weapon or recoils.
        let shot_action = self.take_shot_action();
        // M5.9: whatever `Self::set_stance` queued since the last frame -- taken here, alongside
        // the two action pushes above, for the same borrow reason (`&mut self.gpu` below holds a
        // mutable borrow of `self` for the rest of this block).
        let stance_pools: Vec<(usize, StancePools)> = self.pending_stance_pools.drain(..).collect();
        // M8.4: built here for the same borrow reason as everything above -- `&mut self.gpu`
        // below holds a mutable borrow of `self` for the rest of the block. `&mut self` because
        // `apply_anchors` is incremental and records the size it was last applied at.
        let interface_overlay = self.interface_overlay(frame.width, frame.height);
        // M8 block 9: read alongside the overlay, for the same borrow reason.
        let curtain = self.forms.clears_the_frame(self.screens);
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
            // M5.5b: the one active walker's live position/facing (if any) -- same "caller sets,
            // render uploads" contract as `set_grid_overlay` just above
            // (`GpuLevel::set_character_transform_override`'s own doc).
            if let Some((index, position, facing_degrees)) = active_movement_transform {
                gpu.set_character_transform_override(index, position, facing_degrees);
            }
            // M5.5c: the SAME walker's clip -- `Action::Walk`/`Action::Turn` while it moves
            // (`Self::active_movement_action`), or the one `Action::Stay` request queued for
            // whoever just stopped (`Self::take_stopped_movement_action`). At most one of these two
            // is ever `Some` on a given frame (a body cannot both be `Self::active_movement`'s
            // walker THIS frame and have just been cleared from it), so pushing both unconditionally
            // is never a real race between them.
            if let Some((index, action)) = active_movement_action {
                gpu.set_character_action_override(index, action);
            }
            if let Some((index, action)) = stopped_movement_action {
                gpu.set_character_action_override(index, action);
            }
            // M13 (P1-16): **the shot itself becoming visible.** `Action::Shoot` as the weapon
            // comes up, `Action::ShootRecoil` once per bullet -- the two rows `sub_5BC260` plays
            // through anim codes `12` and `13`. Pushed last of the three so a body that fires wins
            // over a stale walk request in the same frame; a body cannot be walking and shooting at
            // once in this port anyway (one activity at a time).
            if let Some((index, action)) = shot_action {
                gpu.set_character_action_override(index, action);
            }
            // M5.9: `sub_449800` -- the body's whole clip-matrix row changes when it crouches or
            // stands up. `GpuLevel::render` applies these BEFORE the action overrides it also
            // queued, so a body that crouches and starts walking in one frame resolves its `Walk`
            // against the crouch row (that method's own ordering comment).
            for (index, pools) in stance_pools {
                gpu.set_character_stance_pools_override(index, pools);
            }
            // M8.4 ⭐ the HUD and the message pane, over the finished frame. The pictures and
            // glyph atlases are uploaded on first sight and cached by key; the quad list is
            // re-sent every frame, the same "caller sets, render uploads" contract every mutable
            // pass above follows.
            gpu.set_ui(interface_overlay);
            // M8 block 9 ⭐ `sub_474CC0`'s own `Clear(dwColor = 0)`: with the curtain up the world
            // this frame just drew is thrown away and the backdrop lands on black.
            gpu.set_curtain(curtain);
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

    /// [`real_h_house`], generalized to any shipped level name -- M5.4's own tests use this for
    /// `prison` (multi-member squad) alongside the pre-existing `h_house` corpus gates.
    fn real_level(name: &str) -> Option<GameScene> {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return None;
        }
        let assets = Rc::new(Assets::new(base));
        Some(
            GameScene::load(assets, name)
                .unwrap_or_else(|error| panic!("{name} must load: {error}")),
        )
    }

    fn real_h_house() -> Option<GameScene> {
        real_level("h_house")
    }

    /// B0.2 helper: select the first body whose `people.txt` `wisdom` is above zero, and answer
    /// what it is. Three shipped rows really do carry `wisdom 0` and, by `sub_566F50`'s
    /// `cmp eax, esi; jle` (strictly greater), such a body cannot open even a threshold-`0` door —
    /// so a use test must not draw one by accident.
    fn select_a_body_with_wisdom(scene: &mut GameScene) -> i32 {
        let Some((index, wisdom)) = scene
            .population_placements
            .iter()
            .enumerate()
            .map(|(index, placement)| (index, placement.wisdom))
            .find(|(_, wisdom)| *wisdom > 0)
        else {
            return 0;
        };
        scene.selected = Some(index);
        wisdom
    }

    /// **This file must apply NO facing conversion of its own.** A carried squad member has no
    /// spawn row, so `logic::squad::land` gives it the "no direction in the data" sentinel --
    /// `logic::facing`'s stored `0.0`, a body looking along `-Y`. If this file ever converts a
    /// facing again (the shape it had until `docs/bugs/2026-08-04-walking-sideways.md`), that
    /// `0.0` meets `facing_degrees_from_clock_hour`'s `hour == 0 -> 12` guard and arrives as
    /// `-540` -- looking along `+Y`, 180 degrees wrong, on every level transition.
    ///
    /// `tests/logic_population.rs`'s corpus gate cannot see this: it only loads levels WITHOUT an
    /// incoming squad, so every body it checks came from a real `direction` cell and a
    /// conversion moved back downstream would still land its bodies in the legal `[-540, -210]`.
    /// The squad path is the one that tells the two designs apart, which is why the check lives
    /// here, on a real shipped level, going through the private arrival loader.
    #[test]
    fn a_carried_squad_member_arrives_on_the_stored_zero_facing_unconverted() {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return;
        }
        let assets = Rc::new(Assets::new(base));
        // Form a real squad off one shipped level, then arrive on another with it in hand --
        // exactly what `go_through_exit` does.
        let source = GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load");
        let squad = source.squad().clone();
        assert!(
            !squad.is_empty(),
            "h_house must supply a player squad for this test to mean anything"
        );
        let arrived = GameScene::load_arriving(
            assets,
            "prison",
            IncomingSquad {
                squad,
                landing_point: None,
            },
        )
        .expect("prison must load with an incoming squad");

        let landed: Vec<&PopulationPlacement> = arrived
            .population_placements()
            .iter()
            .filter(|placement| placement.record == 0)
            .collect();
        assert!(
            !landed.is_empty(),
            "the carried squad must actually be among the arrival's placements (record 0 is \
             `squad::land`'s own marker)"
        );
        for placement in landed {
            assert_eq!(
                placement.facing_degrees, 0.0,
                "carried body {:?} arrived on facing_degrees {} -- this file converted a facing \
                 that was already converted",
                placement.sys_name, placement.facing_degrees
            );
            let looking = crate::logic::facing::forward(placement.facing_degrees.to_radians());
            assert!(
                (looking - glam::Vec2::new(0.0, -1.0)).length() < 1.0e-5,
                "carried body {:?} must look along -Y, got {looking:?}",
                placement.sys_name
            );
        }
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
            None,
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
            facing_degrees: -270.0,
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
            species: BTreeMap::new(),
        };
        let mut rng = Lehmer::new(1);
        let mut characters = Vec::new();
        let mut walk_speed = None;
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
            &mut walk_speed,
            &mut diagnostics,
        );
        assert!(drawn, "the body itself must still render: {diagnostics:?}");
        assert_eq!(characters.len(), 1);
        assert_eq!(
            characters[0].held_kind, None,
            "a tech body has no prop path at all, armed or not"
        );
        // M9.6: a vehicle's `Walk` cell is resolved and measured now. Before this it was
        // deliberately left empty, and every drone of a live run reported "no measurable
        // root-motion speed" and never moved.
        assert!(
            !characters[0].walk_clip_pool.is_empty(),
            "the vehicle's own Walk cell must resolve: {diagnostics:?}"
        );
        let speed = walk_speed.expect("a measurable walking speed");
        assert!(speed > 0.0, "root motion measured {speed}");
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
            species: BTreeMap::new(),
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

    /// M8 block 4, part C: the exit slots now live behind `Shift`, because the bare number row is
    /// the original's own squad selection.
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
        scene.on_event(
            UiEvent::Key {
                code: KeyCode::ShiftLeft,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx,
        );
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
            "pressing `Shift+1` on h_house must leave through exit 1"
        );
    }

    // -----------------------------------------------------------------------------------------
    // M5.4 review fixes -- real-corpus regression tests for the wiring `pick.rs`/`cursor_manager.rs`/
    // `squad.rs`'s own pure-function tests cannot see (event plumbing, real camera framing, real
    // occupancy).
    // -----------------------------------------------------------------------------------------

    fn key_event(code: KeyCode, pressed: bool) -> UiEvent {
        UiEvent::Key {
            code,
            state: if pressed {
                UiElementState::Pressed
            } else {
                UiElementState::Released
            },
            repeat: false,
        }
    }

    /// CRITICAL FIX regression: picking must work at the scene's OWN starting camera pose
    /// (`Camera::from_bounds`), not only after flying close enough by hand -- see
    /// [`crate::logic::pick::MISS_DISTANCE`]'s own doc for the exact arithmetic this pins (an
    /// earlier revision reused that `50.0` literal as the trace's own search cutoff too, and
    /// `h_house`'s default camera framing already sits well past it). Drives
    /// [`GameScene::update_cursor_pick`] directly (not through [`GameScene::on_event`]'s
    /// `CursorPosition` handler) since the point under test is the pick's own math against a real
    /// level and a real default camera, not the event plumbing -- that plumbing has its own
    /// coverage in [`shift_digit_selects_a_squad_slot_instead_of_leaving_the_level`] and
    /// [`escape_clears_selection_before_releasing_the_mouse_or_leaving_the_level`] below.
    #[test]
    fn picking_straight_ahead_from_the_scenes_default_camera_does_not_miss() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        // The exact arithmetic `pick::MISS_DISTANCE`'s own doc cites -- printed here (not asserted
        // on directly; the corpus can shift) so a report reproducing this fix has the real numbers
        // for THIS build, not just the doc's own worked example. `Camera::from_bounds`'s own
        // formula puts the camera `2.2 * bounds_radius` from the bounds centre; `far_plane` (now
        // the trace's own search cutoff, `update_cursor_pick`'s own doc) is
        // `max(bounds_radius * 4, 600)`.
        eprintln!(
            "h_house: bounds_radius={:.3} camera_distance_from_bounds_centre={:.3} \
             far_plane={:.3} (pick::MISS_DISTANCE={})",
            scene.camera().bounds_radius(),
            scene.camera().bounds_radius() * 2.2,
            scene.camera().far_plane(),
            pick::MISS_DISTANCE,
        );
        scene.frame_size = (800, 600);
        scene.cursor_screen = Some((400.0, 300.0));
        scene.tactical_cursor = true;
        scene.update_cursor_pick();
        let pick = scene
            .cursor_pick
            .expect("update_cursor_pick must have computed something");
        assert!(
            !matches!(pick, Pick::Miss { .. }),
            "picking straight ahead from h_house's own starting camera must not miss: {pick:?}"
        );
    }

    /// M5.4 review fix #1 (Escape ordering): a selection is cleared by the FIRST `Escape`, without
    /// switching the scene or touching `Self::captured`; only a SECOND `Escape` (nothing left to
    /// clear) opens the menu -- the task brief's own "sticky modes first, selection second" order,
    /// which this port's own lack of any other sticky mode collapses into "selection first"
    /// (`Self::deselect`'s own doc).
    #[test]
    fn escape_clears_selection_before_releasing_the_mouse_or_leaving_the_level() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let anchor_hex = scene
            .squad_anchor_hex()
            .expect("h_house names exactly one player-team body");
        assert!(scene.debug_select_by_hex(anchor_hex));
        assert!(scene.selected().is_some());

        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let first = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
        assert!(
            matches!(first, SceneCmd::Redraw),
            "the first Escape must only redraw, not switch scenes"
        );
        assert_eq!(
            scene.selected(),
            None,
            "the first Escape must clear the selection"
        );
        assert_eq!(
            scene.level_name, "h_house",
            "the first Escape must not have left the level"
        );

        let second = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
        assert!(
            matches!(second, SceneCmd::Switch(SceneNode::Canvas(_))),
            "with nothing left to clear, a second Escape must open the menu"
        );
    }

    /// M5.4 review fix #3 (`KeyT` + captured mouse deadlock): entering tactical mode while the
    /// mouse is captured must release it immediately, not leave `cursor_mode()` reporting
    /// `Captured` until the player finds `Escape`.
    ///
    /// ⚠️ Rewritten 2026-08-11: free-look is no longer the default, so this test has to ASK for
    /// it before it can test the way back out of it. What it guards is unchanged.
    #[test]
    fn key_t_releases_a_captured_mouse_when_entering_tactical_mode() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        // `-freelook`: without it the mouse cannot be captured at all and there is nothing to
        // release. See `GameScene::free_look_enabled`.
        scene.free_look_enabled = true;
        scene.tactical_cursor = false;
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        scene.on_event(
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state: UiElementState::Pressed,
            },
            &mut ctx,
        );
        assert_eq!(scene.cursor_mode(), CursorMode::Captured);
        scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx);
        assert_eq!(
            scene.cursor_mode(),
            CursorMode::Released,
            "KeyT must release a captured mouse when entering tactical mode"
        );
        assert!(scene.tactical_cursor);
    }

    /// ⭐ 2026-08-11, the live defect this default change fixes: with `-freelook` NOT given, a
    /// left click must never grab the camera. The old default did, and a player's first click
    /// span the view instead of selecting a soldier.
    #[test]
    fn without_freelook_a_click_never_grabs_the_camera() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        assert!(
            scene.tactical_cursor,
            "a fresh scene starts on the tactical cursor"
        );
        assert!(!scene.free_look_enabled);
        for button in [UiMouseButton::Left, UiMouseButton::Right] {
            scene.on_event(
                UiEvent::MouseButton {
                    button,
                    state: UiElementState::Pressed,
                },
                &mut ctx,
            );
            assert_eq!(
                scene.cursor_mode(),
                CursorMode::Released,
                "{button:?} must not capture the mouse without -freelook"
            );
        }
        // And `T` is inert, rather than silently handing the player a mode the original has not
        // got and this build did not ask for.
        scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx);
        assert!(
            scene.tactical_cursor,
            "T must not leave the tactical cursor"
        );
    }

    /// M5.4 review fix #3 (`!repeat` guards): an OS key-repeat event for `KeyT`/`KeyP`/`Tab` must
    /// NOT re-toggle/re-cycle -- only the first (non-repeat) press does.
    #[test]
    fn os_key_repeat_does_not_re_toggle_the_new_m54_bindings() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        // `T` only toggles when free-look was asked for; start from the free-look side so the
        // repeat guard is testable at all (2026-08-11 default change).
        scene.free_look_enabled = true;
        scene.tactical_cursor = false;
        let repeat_t = UiEvent::Key {
            code: KeyCode::KeyT,
            state: UiElementState::Pressed,
            repeat: true,
        };
        assert!(!scene.tactical_cursor);
        scene.on_event(repeat_t, &mut ctx); // a REPEAT event with nothing pressed before it yet
        assert!(
            !scene.tactical_cursor,
            "a repeat event must not toggle tactical_cursor on its own"
        );
        scene.on_event(key_event(KeyCode::KeyT, true), &mut ctx); // real, non-repeat press
        assert!(scene.tactical_cursor);
        scene.on_event(repeat_t, &mut ctx); // OS auto-repeat while still held
        assert!(
            scene.tactical_cursor,
            "a repeat event must not toggle tactical_cursor back off"
        );
    }

    /// ⭐ M8 block 4, part C SWAPPED THE TWO HALVES OF THIS. The bare number row is the
    /// ORIGINAL's squad selection (`sub_569D80` reads `byte_70DB8A..93` = `DIK_1..DIK_0`), so it
    /// takes the digits back; this port's own `exit_N` level change, which held them since M3,
    /// moves onto `Shift` + the digit and is recorded as an addition in
    /// `oracle/KNOWN_DIVERGENCES.md`.
    #[test]
    fn shift_digit_selects_a_squad_slot_instead_of_leaving_the_level() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let bare = scene.on_event(key_event(KeyCode::Digit1, true), &mut ctx);
        assert!(
            matches!(bare, SceneCmd::Redraw),
            "a bare `1` is the original's squad selection and must not leave the level"
        );
        assert_eq!(scene.level_name, "h_house");
        assert!(
            scene.selected().is_some(),
            "a bare `1` selects squad slot 1"
        );

        scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
        let shifted = scene.on_event(key_event(KeyCode::Digit1, true), &mut ctx);
        assert!(
            matches!(shifted, SceneCmd::Switch(SceneNode::Gpu(_))),
            "Shift+1 is this port's own level exit and must still leave through exit 1"
        );
    }

    /// M5.4 review fix #4: [`GameScene::debug_select_by_hex`] must go through the SAME
    /// [`crate::logic::squad::can_select`] gate a real tactical click does -- not just the pure
    /// predicate `tests/logic_squad.rs` already covers, but the actual scene-level call path.
    #[test]
    fn debug_select_by_hex_is_gated_by_possess_any_end_to_end() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let non_player_hex = scene
            .population_placements()
            .iter()
            .find(|placement| placement.team != squad::PLAYER_TEAM)
            .map(|placement| placement.hex)
            .expect("h_house places at least one non-player body");

        assert!(
            !scene.debug_select_by_hex(non_player_hex),
            "a non-player body must not be selectable without possess_any"
        );
        assert_eq!(scene.selected(), None);

        scene.set_possess_any(true);
        assert!(
            scene.debug_select_by_hex(non_player_hex),
            "the SAME body must become selectable once possess_any is on"
        );
        assert!(scene.selected().is_some());
    }

    /// M5.7: `-give <sys_name>` swaps every ALREADY-armed body's held item for the one named, and
    /// touches nothing else -- `h_house` is a real corpus fact worth pinning down first
    /// (`examples/dump_hold.rs -- h_house`, checked by hand while writing this test): 17 of its 26
    /// `People` bodies hold something, spread across 7 DISTINCT item sets (`mag31_normal`
    /// included), and 9 hold nothing at all. `-give mag31` must collapse the 17 down to exactly
    /// ONE held prop kind while leaving the same 9 empty-handed -- proving both halves of the
    /// flag's contract (armed bodies swap, unarmed bodies don't) against real data, not a
    /// hand-built fixture. `mag31` itself is real too: `weapons.txt`'s own `sys_name`, the item
    /// `mag31_normal`'s script instantiates (`hold`'s own module doc).
    #[test]
    fn give_collapses_every_armed_bodys_prop_kind_and_leaves_unarmed_bodies_untouched() {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return;
        }
        let held_kinds = |assets: Rc<Assets>, give: Option<&str>| -> Vec<Option<usize>> {
            let scene = GameScene::load_debug(
                assets,
                "h_house",
                &DebugOptions {
                    give: give.map(str::to_owned),
                    ..DebugOptions::default()
                },
            )
            .expect("h_house must load");
            scene
                .prepared()
                .characters
                .iter()
                .map(|character| character.held_kind)
                .collect()
        };

        // NOTE: `before`/`after` cover EVERY drawn body (`prepared().characters`), People and
        // `Section::Vehicles` tech alike (`h_house` places 5) -- vehicles never resolve a
        // `held_kind` at all (`resolve_vehicle_body`'s own `held_kind: None` push), so they land
        // in "unarmed" below alongside the 9 empty-handed People bodies `dump_hold.rs` reports;
        // the 17-armed figure is People-only either way, since only `Section::People` ever
        // reaches [`hold::held_item`].
        let before = held_kinds(Rc::new(Assets::new(base.clone())), None);
        let armed_before = before.iter().filter(|kind| kind.is_some()).count();
        let unarmed_before = before.iter().filter(|kind| kind.is_none()).count();
        let distinct_before: std::collections::BTreeSet<usize> =
            before.iter().filter_map(|kind| *kind).collect();
        assert_eq!(armed_before, 17, "h_house's own armed-body count moved");
        assert!(
            distinct_before.len() > 1,
            "h_house must arm its population with more than one distinct prop kind, or `-give` \
             collapsing it to one proves nothing: {distinct_before:?}"
        );

        let after = held_kinds(Rc::new(Assets::new(base)), Some("mag31"));
        assert_eq!(
            after.len(),
            before.len(),
            "-give must not add or remove bodies"
        );
        let armed_after = after.iter().filter(|kind| kind.is_some()).count();
        let unarmed_after = after.iter().filter(|kind| kind.is_none()).count();
        assert_eq!(armed_after, armed_before, "-give must not unarm anybody");
        assert_eq!(
            unarmed_after, unarmed_before,
            "-give must not arm a previously empty-handed body"
        );
        for (index, (was, is)) in before.iter().zip(after.iter()).enumerate() {
            assert_eq!(
                was.is_some(),
                is.is_some(),
                "body {index}: -give changed whether this body is armed at all"
            );
        }
        let distinct_after: std::collections::BTreeSet<usize> =
            after.iter().filter_map(|kind| *kind).collect();
        assert_eq!(
            distinct_after.len(),
            1,
            "-give mag31 must leave every armed body holding the SAME one prop kind: {distinct_after:?}"
        );
    }

    /// M5.7: an unresolvable `-give` name must not panic the load, and must not touch anybody's
    /// weapon either -- diagnosed (`load_population`'s own diagnostics set, printed to the same
    /// stderr stream selection/turn diagnostics already use) and then treated exactly like no
    /// `-give` at all. Compares the FULL `held_kind` sequence against a plain load rather than just
    /// a count, so a bug that reshuffled which body holds what (rather than changing how many) would
    /// still fail this.
    #[test]
    fn give_with_an_unknown_name_changes_nothing_and_does_not_panic() {
        let base = game_dir();
        if !base.is_dir() {
            eprintln!("skip: KDR game dir unavailable ({})", base.display());
            return;
        }
        let held_kinds = |assets: Rc<Assets>, give: Option<&str>| -> Vec<Option<usize>> {
            let scene = GameScene::load_debug(
                assets,
                "h_house",
                &DebugOptions {
                    give: give.map(str::to_owned),
                    ..DebugOptions::default()
                },
            )
            .expect("h_house must load even with an unresolvable -give name");
            scene
                .prepared()
                .characters
                .iter()
                .map(|character| character.held_kind)
                .collect()
        };

        let before = held_kinds(Rc::new(Assets::new(base.clone())), None);
        let after = held_kinds(
            Rc::new(Assets::new(base)),
            Some("this_sys_name_does_not_exist_in_any_item_table"),
        );
        assert_eq!(
            before, after,
            "an unresolvable -give name must leave every body's own weapon exactly as it was"
        );
    }

    /// M5.4 review fix #4: selecting a body moves the overlay's `path` anchor to ITS hex (task
    /// brief requirement 5, "оверлей от выделенного"), not the squad anchor's -- checked against
    /// `path`'s own first element, since [`PassField::path_to`]'s "movement order" (that method's
    /// own doc) starts AT the anchor.
    #[test]
    fn selecting_a_body_moves_the_overlay_anchor_to_its_own_hex() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let anchor_hex = scene
            .squad_anchor_hex()
            .expect("h_house names exactly one player-team body");
        let (other_index, other_hex) = scene
            .population_placements()
            .iter()
            .enumerate()
            .find(|(_, placement)| placement.hex != anchor_hex)
            .map(|(index, placement)| (index, placement.hex))
            .expect("h_house places more than one body");

        scene.set_possess_any(true);
        assert!(scene.debug_select(other_index));

        // `grid_overlay_layers` builds `Self::anchored_overlay` keyed by exactly the anchor hex
        // (`AnchoredOverlay::anchor`'s own doc) -- the direct way to check "the overlay is now
        // anchored on this body", unlike `path`'s own first element: `PassField::path_to`'s doc
        // ("reached start's own hex -- matching the original, it is never pushed") means `path`
        // never actually CONTAINS the anchor's own hex at all, only the steps AWAY from it, so
        // checking `path.first()` against the anchor's own centre is checking the wrong thing
        // entirely (an earlier revision of this test did exactly that, and failed on real data:
        // `path[0]` is the anchor's NEAREST neighbour along the route, one hex off).
        let _ = scene.grid_overlay_layers();
        assert_eq!(
            scene.anchored_overlay.as_ref().map(|cached| cached.anchor),
            Some(other_hex),
            "the overlay must now be anchored on the newly selected body's own hex, not the squad \
             anchor's"
        );
        assert_eq!(
            scene
                .anchored_overlay
                .as_ref()
                .map(|cached| cached.field.start()),
            Some(other_hex),
            "the cached PassField itself must also have been recomputed from the new anchor"
        );
    }

    /// M5.4 review fix #4: [`GameScene::occupancy_by_hex`] must mark every non-trader placement's
    /// OWN hex with its OWN placement index -- the exact `occupant` data
    /// [`PassField::compute`]/[`PassField::border`] consume (task brief requirement 6).
    #[test]
    fn occupancy_by_hex_marks_each_non_trader_placement_at_its_own_hex() {
        let Some(scene) = real_h_house() else {
            return;
        };
        let grid_len = scene
            .grid
            .as_ref()
            .expect("h_house ships a grid")
            .hexes
            .len();
        let occupancy = scene.occupancy_by_hex();
        assert_eq!(occupancy.len(), grid_len);
        let mut checked_a_trader = false;
        for (index, placement) in scene.population_placements.iter().enumerate() {
            if placement.section == Section::Traders {
                checked_a_trader = true;
                continue;
            }
            assert_eq!(
                occupancy[placement.hex],
                Some(index as u32),
                "hex {} (placement {index}, {:?}) is not marked occupied by it",
                placement.hex,
                placement.sys_name
            );
        }
        // Not a hard requirement (a level could ship none), but h_house is known to -- if this
        // ever stops holding the trader-exclusion half of this test silently stops exercising
        // anything.
        let _ = checked_a_trader;
    }

    /// M10: a vehicle blocks its whole footprint, not just the cell it stands on --
    /// [`crate::logic::people::TechSize::occupied_rings`] rings of it (`sub_55B580`). `h_house`
    /// ships two `large` `armored_vechicle`s and a `tiny` `patrol_drone`, so this exercises both
    /// the ringed and the single-cell case against real data.
    #[test]
    fn occupancy_by_hex_blocks_a_vehicles_whole_footprint() {
        let Some(scene) = real_h_house() else {
            return;
        };
        let grid = scene.grid.as_ref().expect("h_house ships a grid");
        let occupancy = scene.occupancy_by_hex();
        let mut saw_a_ringed_body = false;
        for (index, placement) in scene.population_placements.iter().enumerate() {
            if placement.footprint_rings == 0 {
                continue;
            }
            saw_a_ringed_body = true;
            for cell in GameScene::footprint_hexes(grid, placement) {
                assert!(
                    occupancy[cell].is_some(),
                    "hex {cell} is inside placement {index} ({})'s {}-ring footprint but reads free",
                    placement.sys_name,
                    placement.footprint_rings
                );
            }
        }
        assert!(
            saw_a_ringed_body,
            "h_house ships two `large` armored_vechicle -- if none of them has rings any more, \
             this test has stopped checking anything"
        );
    }

    /// M5.4 review fix #4: [`GameScene::debug_set_cursor_hex`] must route `path` to that EXACT
    /// hex, and clearing it back to `None` must fall back to the pre-M5.4 farthest-reachable-hex
    /// preview again -- not leave `path` pointing at whatever the cursor last named.
    #[test]
    fn debug_set_cursor_hex_routes_the_path_and_none_restores_the_farthest_fallback() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let grid = scene.grid.clone().expect("h_house ships a grid");
        let default_layers = scene.grid_overlay_layers();
        assert!(
            default_layers.path.len() >= 2,
            "h_house's squad anchor must reach at least one hex away"
        );
        let second_step_center = default_layers.path[1];
        let target_hex = grid
            .world_to_hex(second_step_center[0], second_step_center[1])
            .expect("a path center must resolve back to a real hex");

        scene.debug_set_cursor_hex(Some(target_hex));
        let cursor_layers = scene.grid_overlay_layers();
        assert_eq!(
            cursor_layers.path.last().copied(),
            Some(second_step_center),
            "path must now end at the cursor's own hex"
        );

        scene.debug_set_cursor_hex(None);
        let fallback_layers = scene.grid_overlay_layers();
        assert_eq!(
            fallback_layers.path.last().copied(),
            default_layers.path.last().copied(),
            "clearing the cursor must restore the farthest-hex fallback"
        );
    }

    /// M5.5a: `front_grid`'s hex budget must come from the anchor body's real
    /// [`crate::logic::movepoints::hex_budget`], not the fixed
    /// [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] placeholder every earlier milestone used
    /// unconditionally.
    #[test]
    fn front_grid_budget_uses_the_anchor_bodys_real_movement_not_the_fixed_placeholder() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let movement = scene
            .overlay_anchor_movement()
            .cloned()
            .expect("h_house's squad anchor must resolve a movement snapshot");
        let expected_budget = movepoints::hex_budget(
            movement.turn_start_mp,
            movement.mp_per_hex,
            movement.overloaded,
        );
        eprintln!(
            "h_house squad anchor: mp_per_hex={} turn_start_mp={} -> budget={expected_budget} hexes \
             (old fixed placeholder was {GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES})",
            movement.mp_per_hex, movement.turn_start_mp
        );
        assert_ne!(
            expected_budget, GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES,
            "sanity: h_house's real budget must differ from the old fixed placeholder, or this \
             test cannot tell the two apart"
        );

        let layers = scene.grid_overlay_layers();
        let grid = scene.grid.clone().expect("h_house ships a grid");
        let anchored = scene
            .anchored_overlay
            .as_ref()
            .expect("anchor set after grid_overlay_layers");
        let mut max_distance = None;
        for &center in &layers.front {
            let hex = grid
                .world_to_hex(center[0], center[1])
                .expect("a front hex centre must resolve back to a real hex");
            let distance = anchored
                .field
                .distance(hex)
                .expect("a front hex must be reachable by the same field it was built from");
            assert!(
                distance <= expected_budget,
                "front hex at distance {distance} exceeds the real budget {expected_budget}"
            );
            max_distance =
                Some(max_distance.map_or(distance, |current: u32| current.max(distance)));
        }
        // The UPPER-BOUND check above (`distance <= expected_budget`) alone cannot catch a budget
        // that is too SMALL -- a review found exactly that hole: mutating the budget computation to
        // `hex_budget(...) / 2` still passed every assertion above, because `front` simply shrank
        // to a smaller, still entirely-within-bounds set. h_house is open enough around the squad
        // anchor that the wave genuinely reaches the full `expected_budget` distance, so the
        // MAXIMUM distance among `front` hexes must equal it exactly, not merely be bounded by it --
        // this is the assertion that actually pins the budget's own VALUE, not just its ceiling.
        assert_eq!(
            max_distance,
            Some(expected_budget),
            "front must reach exactly the real budget's own distance, not merely stay under it -- \
             a too-small budget (e.g. hex_budget(...)/2) would still pass every <= check above"
        );
    }

    /// M5.5a: [`GameScene::cursor_route_cost`] must agree with
    /// [`crate::logic::movepoints::route_cost`] computed by hand from the same anchor movement
    /// snapshot and the same cached [`PassField`]'s own hop count.
    #[test]
    fn cursor_route_cost_matches_the_movepoints_formula_for_a_reachable_hex() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let grid = scene.grid.clone().expect("h_house ships a grid");
        let default_layers = scene.grid_overlay_layers();
        assert!(
            default_layers.path.len() >= 2,
            "h_house's squad anchor must reach at least one hex away"
        );
        let target_center = default_layers.path[1];
        let target_hex = grid
            .world_to_hex(target_center[0], target_center[1])
            .expect("a path centre must resolve back to a real hex");

        scene.debug_set_cursor_hex(Some(target_hex));
        let _ = scene.grid_overlay_layers();

        let movement = scene
            .overlay_anchor_movement()
            .cloned()
            .expect("h_house's squad anchor must resolve a movement snapshot");
        let anchored = scene
            .anchored_overlay
            .as_ref()
            .expect("anchor set after grid_overlay_layers");
        let hexes = anchored
            .field
            .distance(target_hex)
            .expect("the cursor's own hex must be reachable");
        let expected = movepoints::route_cost(
            hexes,
            movement.mp_per_hex,
            movement.turn_start_mp,
            true,
            movement.overloaded,
        );

        assert_eq!(scene.cursor_route_cost(), Some(expected));
    }

    /// M5.5a: with no cursor target at all, there is no route to price.
    #[test]
    fn cursor_route_cost_is_none_with_no_cursor_target() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let _ = scene.grid_overlay_layers();
        scene.debug_set_cursor_hex(None);
        assert_eq!(scene.cursor_route_cost(), None);
    }

    /// M5.4 review fix #4: `Tab` selects the first squad member from nothing, and a single-member
    /// squad's cycle wraps straight back to itself (h_house's own squad is exactly one body,
    /// `tests/logic_squad.rs`'s own corpus fact) -- [`multi_member_squads_key_n_cycle_wraps_after_the_last_one`]
    /// below repeats this on a level with more than one member.
    #[test]
    fn key_n_selects_the_first_squad_member_and_a_single_member_squad_wraps_to_itself() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        assert_eq!(scene.selected(), None);
        scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
        let first = scene.selected();
        assert!(
            first.is_some(),
            "`N` with nothing selected must select the first squad slot"
        );
        scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
        assert_eq!(
            scene.selected(),
            first,
            "a one-member squad's cycle must wrap back to itself"
        );
    }

    /// [`key_n_selects_the_first_squad_member_and_a_single_member_squad_wraps_to_itself`]'s own doc:
    /// the multi-member case. `crate::logic::squad`'s own module doc names TWO levels shipping
    /// three `team == "player"` spawn-table rows each -- `prison` (whose three are documented,
    /// measured zone-contention losers: only ONE of them actually places, so its OWN squad ends up
    /// size 1, no good for this test) and `cybercenter`, whose three all place successfully
    /// (measured here: `squad=3`), which is why this uses THAT level, not the one the module doc
    /// leads with.
    #[test]
    fn multi_member_squads_key_n_cycle_wraps_after_the_last_one() {
        let Some(mut scene) = real_level("cybercenter") else {
            return;
        };
        let member_count = scene.squad().len();
        assert!(
            member_count >= 2,
            "cybercenter must ship a multi-member squad ({member_count} found)"
        );
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let mut seen = Vec::new();
        for _ in 0..member_count {
            scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
            seen.push(scene.selected().expect("`N` must always land on a body"));
        }
        assert_eq!(
            seen.len(),
            seen.iter().collect::<BTreeSet<_>>().len(),
            "one full cycle must visit {member_count} DISTINCT members, not repeat one: {seen:?}"
        );
        scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
        assert_eq!(
            scene.selected(),
            Some(seen[0]),
            "one more Tab past the last member must wrap back to the first"
        );
    }

    // -----------------------------------------------------------------------------------------
    // M5.6 -- turn order and vision, wired through the scene.
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_fresh_level_load_self_starts_the_players_turn() {
        let Some(scene) = real_h_house() else {
            return;
        };
        assert_eq!(
            scene.current_turn_side(),
            Some(turn::Side::Player),
            "`Self::load` must self-start turn 1 the same way the original's own first frame does"
        );
    }

    /// M7.8: the seven spawn columns really do become live inventories on a shipped level.
    ///
    /// Asserted on REAL data rather than a fixture, because the thing that was broken was the
    /// wiring, not the resolver: `equip` was already tested and already correct, and its output was
    /// being thrown away at load. A fixture would have passed the whole time.
    #[test]
    fn a_loaded_level_gives_its_bodies_live_inventories_with_weapons() {
        let Some(scene) = real_h_house() else {
            return;
        };
        let armed = scene
            .population_placements
            .iter()
            .filter(|placement| {
                carried::weapon_in_hands(&placement.inventory, &scene.item_tables).is_some()
            })
            .count();
        assert!(
            armed > 0,
            "no body on h_house holds a weapon -- the spawn columns are being dropped again"
        );
        // And the tables the lookup goes through outlived the load, which is the whole point of
        // `logic::carried`.
        assert!(
            !scene.item_tables.weapons.is_empty(),
            "the scene must own the item tables, not borrow them from a dropped loader"
        );
    }

    /// M7.1: the end-turn key no longer PASSES the turn -- it hands the interface's own "end turn" command to
    /// the seated player, and `sub_557150`'s driver picks it up on the next frame
    /// ([`GameScene::pump_turn_ring`]). Both halves are asserted here, because the gap between them
    /// IS the change: the side must still be the player's immediately after the key, and only the
    /// frame may move it.
    #[test]
    fn enter_asks_and_the_next_frame_passes_the_turn() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let frame = std::time::Duration::from_millis(16);
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));

        // M8 block 4, part C: `Enter`, not `N` -- `gs_tip_end_turn` reads «Передать ход (Enter)»
        // and `sub_56A420` tests `byte_70DBA4` (`DIK_RETURN`) beside `byte_70DC24`
        // (`DIK_NUMPADENTER`). `N` is the hero scroller now, which is what it is in the original.
        scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
        assert_eq!(
            scene.current_turn_side(),
            Some(turn::Side::Player),
            "the key only asks -- nothing may move the turn before the driver's next frame"
        );
        scene.tick(frame, &mut ctx);
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));

        // M7.2: a computer side no longer finishes inside one frame -- it holds the turn while its
        // behaviour tree plays its bodies out (`turn_ring::ComputerPlayer`, `logic::ai_turn`). So
        // the ring is pumped until it comes back round, with a frame budget generous enough for a
        // whole enemy and civilian turn and small enough to fail rather than hang.
        //
        // M8.1 raised that budget from 4000 to 12000, and the reason is the milestone's whole
        // point: an AI walk is no longer fast-forwarded when the camera is not watching it, so a
        // side's turn now costs the frames its bodies actually spend walking. Measured on this very
        // level, both computer sides together take ~6160 frames of 16ms -- about a minute and a half
        // of game time for 21 enemies and the civilians. The budget is twice that: enough to be a
        // hang detector, not a stopwatch.
        let mut frames = 0;
        while scene.current_turn_side() != Some(turn::Side::Player) {
            scene.tick(frame, &mut ctx);
            frames += 1;
            assert!(
                frames < 12000,
                "the ring never came back to the player: stuck on {:?}",
                scene.current_turn_side()
            );
        }
        // Both computer sides really did play -- the ring did not skip straight past them.
        assert!(
            frames >= 2,
            "each computer side needs at least its own frame"
        );

        // ...and back on the player, the ring parks again until the key is pressed once more.
        scene.tick(frame, &mut ctx);
        assert_eq!(
            scene.current_turn_side(),
            Some(turn::Side::Player),
            "a human side must hold its turn until asked, however many frames run"
        );
    }

    /// M7.2: the enemy side's turn is not a formality any more -- its bodies find the player
    /// through `alignment.txt` and shoot at him.
    ///
    /// This is the test the arithmetic ones cannot be: everything it needs (a faction graph, a
    /// visible target, a loaded weapon, a resolved shot) comes from the shipped data through the
    /// real scene, which is exactly where the M7.1 damage defect hid from 1100 green tests.
    #[test]
    fn an_enemy_turn_shoots_the_player() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let frame = std::time::Duration::from_millis(16);

        let player_body = scene
            .population_placements
            .iter()
            .position(|placement| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
            .expect("h_house places a player body");
        let before = scene.population_placements[player_body]
            .health
            .expect("a person has an HP pool")
            .current;
        assert!(before > 0);

        // Hand the turn over and let the enemy side play itself out.
        scene.debug_end_turn();
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
        // M8.1 raised this from 4000 for the same reason as
        // `enter_asks_and_the_next_frame_passes_the_turn`: the enemy side's walks are played at
        // normal speed now, so its turn costs real frames. See that test's own note for the
        // measurement.
        let mut frames = 0;
        while scene.current_turn_side() == Some(turn::Side::Enemy) {
            scene.tick(frame, &mut ctx);
            frames += 1;
            assert!(frames < 12000, "the enemy turn never ended");
        }

        let after = scene.population_placements[player_body]
            .health
            .expect("a person has an HP pool")
            .current;
        assert!(
            after < before,
            "the enemy side must have shot the player: {before} -> {after}"
        );
    }

    /// ⭐ M12 (P1-17): the `specops` regression, on the real level that produced it.
    ///
    /// `AiSide::comparator_for` used to answer `None` for `patrol`/`patroltech` because the first
    /// attempt to wire them handed the patrol predicate the naive `MP / mp_per_hex` disc, and
    /// `h_house`'s `specops` walked twenty hexes out of the fight. This asserts the two halves of
    /// what closed it, on the shipped data rather than on a fixture:
    ///
    /// 1. the reserve really bites -- the walking radius is a small fraction of the move-range
    ///    budget the same body's overlay would draw;
    /// 2. the route the patrol comparator picks is inside that radius, so no body can walk out of
    ///    the fight through this path however the predicate rates the cells.
    ///
    /// [`Self::an_enemy_turn_shoots_the_player`](fn@an_enemy_turn_shoots_the_player) is the other
    /// half of the same oracle: it fails the moment a patrol body repositions instead of firing.
    #[test]
    fn a_patrolling_body_is_held_near_the_fight_by_its_own_reserve() {
        let Some(scene) = real_h_house() else {
            return;
        };
        let patrols: Vec<usize> = scene
            .population_placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| {
                matches!(
                    placement.behaviour,
                    ai_table::Behaviour::Patrol | ai_table::Behaviour::PatrolTech
                ) && placement.movement.is_some()
            })
            .map(|(index, _)| index)
            .collect();
        assert!(
            !patrols.is_empty(),
            "h_house places `patrol` rows -- this test is pointless without them"
        );
        let target = scene
            .population_placements
            .iter()
            .position(|placement| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
            .expect("h_house places a player body");

        let mut routed = 0;
        for body in patrols {
            let radius = scene.ai_walk_radius(body);
            let budget = i32::try_from(scene.body_budget_hexes(body)).unwrap_or(i32::MAX);
            let placement = &scene.population_placements[body];
            let mp = placement.current_mp.unwrap_or(0);
            let per_hex = placement
                .movement
                .as_ref()
                .expect("filtered on `movement.is_some()`")
                .mp_per_hex;
            let unit_inv = scene.unit_inv.expect("a real level loads unit_inv.txt");
            // The FIXED half of the reserve, which no fire-mode rung can hand back: a full sweep
            // plus a pose change. `8 + 7` on the shipped file, computed rather than spelled so the
            // assertion still means the same thing under a data overlay.
            let fixed = ai_node::angle_mp(std::f32::consts::TAU, unit_inv.turn_threshold_radians())
                + unit_inv.mps_for_pose_change;
            assert_eq!(fixed, 15, "the shipped unit_inv.txt reserves 8 + 7");
            assert!(
                radius >= 0 && radius <= (mp - fixed) / per_hex,
                "body #{body}: radius {radius} did not pay the fixed reserve \
                 (mp {mp}, per hex {per_hex}, reserve {fixed})"
            );
            assert!(
                radius < budget,
                "body #{body}: radius {radius} against a move-range budget of {budget}"
            );

            if let Some(path) =
                scene.ai_reposition_route(body, target, ai_node::HexComparatorKind::Patrol)
            {
                routed += 1;
                // A hex path may wind, but it cannot leave the disc the candidates came from: the
                // winner is a cell of `candidate_disc(current, radius)`, so its Chebyshev offset
                // from the start is bounded by the radius.
                let sealed = scene.sealed_grid.as_ref().expect("h_house has a grid");
                let start = sealed
                    .coords(scene.population_placements[body].hex)
                    .expect("the body stands on a real cell");
                let end = sealed
                    .coords(*path.last().expect("a non-empty route"))
                    .expect("the winner is a real cell");
                let dx = i64::try_from(end.0).unwrap_or(0) - i64::try_from(start.0).unwrap_or(0);
                let dy = i64::try_from(end.1).unwrap_or(0) - i64::try_from(start.1).unwrap_or(0);
                assert!(
                    dx.abs() <= i64::from(radius) && dy.abs() <= i64::from(radius),
                    "body #{body} left its own disc: ({dx}, {dy}) against radius {radius}"
                );
            }
        }
        assert!(
            routed > 0,
            "no patrol body chose a cell at all -- the wiring would be untested"
        );
    }

    /// ⭐ M12 (P1-17), part C: the three `CivilianNode` seams `8708e88` left on their defaults.
    ///
    /// `AiWorld::civilian_set_gait`, `civilian_has_weapon` and `civilian_reload` were defined,
    /// called by the node every frame and NOT overridden here, so in a running level a shot
    /// civilian neither ran nor reloaded. The fourth change is what makes the third reachable:
    /// `civilian_loaded_weapon` used to answer the same question as `civilian_has_weapon`, so the
    /// node's "armed but empty -> reload" arm could not be entered by any body at all.
    ///
    /// Asserted through the trait, not through the inherent methods, because the defect was that
    /// the TRAIT impl was missing while the inherent methods were all there.
    #[test]
    fn a_civilian_with_an_empty_magazine_reloads_and_can_be_told_to_run() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let armed = scene
            .population_placements
            .iter()
            .position(|placement| {
                !placement.is_vehicle
                    && carried::armed_slot(&placement.inventory, &scene.item_tables)
                        .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
            })
            .expect("h_house places bodies with loaded weapons");

        assert!(AiWorld::civilian_has_weapon(&scene, armed));
        assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

        // Empty the magazine: the two questions must now DIFFER, which is the whole point.
        let slot = carried::armed_slot(
            &scene.population_placements[armed].inventory,
            &scene.item_tables,
        )
        .expect("just checked")
        .0;
        // ⚠️ **Доказано данными: NO shipped `h_house` body carries a spare box of its own
        // caliber**, so the reload half has to be given one -- otherwise `sub_566AD0` refuses and
        // the seam would be exercised only through its "no". Measured, not assumed: the search
        // above was first written to require one and found nothing on the whole level.
        let ammo_name = match scene.population_placements[armed].inventory.slot(slot) {
            Some(carried::Carried::Weapon {
                ammo: Some(name), ..
            }) => name.clone(),
            _ => panic!("an armed body's hand slot holds a loaded weapon"),
        };
        scene.population_placements[armed]
            .inventory
            .insert(
                crate::logic::death::Group::Backpack,
                carried::Carried::Ammo {
                    ammo: ammo_name,
                    count: Some(30),
                },
            )
            .expect("the backpack grows rather than filling up");
        assert!(carried::set_rounds(
            &mut scene.population_placements[armed].inventory,
            slot,
            0
        ));
        assert!(AiWorld::civilian_has_weapon(&scene, armed));
        assert!(
            !AiWorld::civilian_loaded_weapon(&scene, armed),
            "an empty magazine must read as UNLOADED, or the reload arm is unreachable"
        );

        // ...and the reload seam really reloads, through `GameScene::reload_body`.
        assert!(AiWorld::civilian_reload(&mut scene, armed));
        assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

        // The gait seam is `GameScene::set_gait`, so it writes the field the mover reads.
        AiWorld::civilian_set_gait(&mut scene, armed, movepoints::Gait::Run);
        assert_eq!(
            scene.population_placements[armed].gait,
            if scene.population_placements[armed].can_run {
                movepoints::Gait::Run
            } else {
                movepoints::Gait::Walk
            },
            "the seam must go through `set_gait`, veto and all -- not write the field raw"
        );
    }

    /// M11-fix wave 3 (audit F2): a THROWN GRENADE reaches live bodies through the real scene.
    ///
    /// This is the test the arithmetic ones could not be, and the reason the audit called
    /// `blast`/`grenade`/`explosion` unreachable: all three were oracle-verified and no running
    /// game ever called any of them. It goes through `GameScene::throw_between` -- the same method
    /// the `V` key and the AI's own `fire_between` reach -- on a shipped level, with a shipped
    /// `grenades.txt` row.
    #[test]
    fn a_thrown_grenade_takes_health_off_the_bodies_around_it() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let thrower = scene
            .population_placements
            .iter()
            .position(|placement| {
                turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                    && placement.strength.is_some()
            })
            .expect("h_house places a player body with people.txt stats");
        let victim = scene
            .population_placements
            .iter()
            .position(|placement| {
                turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                    && placement.health.is_some()
            })
            .expect("h_house places an enemy with an HP pool");
        assert_ne!(thrower, victim);

        // Stand the victim one unit from the thrower, well inside every shipped grenade's `range`
        // and inside every body's throw reach -- the geometry of the shipped level is not the
        // thing under test here.
        let at = scene.population_placements[thrower].position;
        scene.population_placements[victim].position = [at[0] + 1.0, at[1], at[2]];

        // Put a shipped grenade in the thrower's hands. `handy_grenade` is `range 4`,
        // `basic_dmg 30 strike` -- the row `explosion::Blast::from_grenade`'s own test spells out.
        assert!(
            scene.item_tables.grenades.contains_key("handy_grenade"),
            "grenades.txt must carry handy_grenade"
        );
        let hands = crate::logic::death::Group::Hands
            .range(scene.population_placements[thrower].inventory.slot_count())
            .start;
        scene.population_placements[thrower]
            .inventory
            .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));

        let before = scene.population_placements[victim]
            .health
            .expect("a person has an HP pool")
            .current;
        let aim = scene.population_placements[victim].position;
        assert!(
            scene.debug_throw_between(thrower, aim),
            "the throw must happen"
        );

        let after = scene.population_placements[victim]
            .health
            .expect("a person has an HP pool")
            .current;
        assert!(
            after < before,
            "the blast must have reached the body next to it: {before} -> {after}"
        );
        // The grenade left the hand -- `sub_5BE6C0` pulls it out of the storage as its first act.
        assert!(
            carried::grenade_slot(&scene.population_placements[thrower].inventory).is_none(),
            "a thrown grenade must leave the thrower's hands"
        );
        // ...and the thrower, standing one unit from the blast, is inside it too: nothing in
        // `sub_401760` skips the entity that threw.
        let thrower_hp = scene.population_placements[thrower]
            .health
            .expect("a person has an HP pool");
        assert!(
            thrower_hp.current < thrower_hp.max,
            "a grenade at your own feet hurts you: {thrower_hp:?}"
        );
    }

    /// The one runtime door trigger recon found: `sub_430BD0` (the explosion's damage function) is
    /// the ONLY caller of `Entity::ForceOpen` (`sub_4368E0`) in the whole binary.
    ///
    /// Asserted on the grid the pathfinder reads, on a shipped level, on a shipped door: before
    /// the blast the door's hexes are walled, after it they are not, and the effect is idempotent
    /// (`byte(base+400)`).
    #[test]
    fn a_grenade_next_to_a_shipped_door_blows_it_open() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let thrower = scene
            .population_placements
            .iter()
            .position(|placement| {
                turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                    && placement.strength.is_some()
            })
            .expect("h_house places a player body with people.txt stats");

        // A real door of a real map, and its real hexes. `door4`, not `edoor`: `EDoor`'s two
        // `h_house` blocks both carry `DynamicManeuverability:0`, so the engine never makes it a
        // door at all (`doors::DoorCells`), and picking it here was picking by name instead of by
        // flag. `door2` and `door05` would do as well.
        let door = "door4";
        let cells = scene.doors.cells().cells(door).to_vec();
        assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
        let blocked = |scene: &GameScene| {
            let grid = scene.sealed_grid.as_ref().expect("h_house has a grid");
            cells
                .iter()
                .filter(|&&(x, y)| {
                    grid.hex(x, y).is_some_and(|hex| {
                        hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD)
                    })
                })
                .count()
        };
        assert!(blocked(&scene) > 0, "a shut door blocks something");
        assert_eq!(scene.doors.get(door).map(|door| door.open), Some(false));

        // Stand the thrower on the door's own hex so the blast certainly reaches it, and hand him
        // the shipped `handy_grenade` (`range 4`).
        let centre = scene
            .sealed_grid
            .as_ref()
            .and_then(|grid| grid.hex(cells[0].0, cells[0].1))
            .expect("the door hex exists")
            .center;
        scene.population_placements[thrower].position = centre;
        let hands = crate::logic::death::Group::Hands
            .range(scene.population_placements[thrower].inventory.slot_count())
            .start;
        scene.population_placements[thrower]
            .inventory
            .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
        assert!(
            scene.debug_throw_between(thrower, centre),
            "the throw lands"
        );

        assert_eq!(
            blocked(&scene),
            0,
            "the blast opened every edge of the door"
        );
        let state = scene.doors.get(door).expect(door);
        assert!(state.open && state.forced);
        // ...and it opened the doors it REACHED, not every door on the map: a radius test that
        // did nothing would open all of them, which is the failure this pins.
        let opened = scene
            .doors
            .cells()
            .names()
            .filter(|name| scene.doors.get(name).is_some_and(|door| door.open))
            .count();
        assert!(
            opened < scene.doors.len(),
            "{opened} of {} doors opened -- a 4-unit blast must not reach the whole map",
            scene.doors.len()
        );

        // ...and a second blast changes nothing: `sub_4368E0` returns early once `+400` is set.
        let grid = scene
            .sealed_grid
            .as_mut()
            .expect("grid")
            .door_edges_mut()
            .clone();
        let blast = explosion::Blast {
            point: centre,
            radius: 4.0,
            damage: [(0, 0.0); crate::logic::explosion::DAMAGE_ENTRIES],
        };
        scene.blow_doors_open(&blast);
        assert_eq!(
            scene.sealed_grid.as_ref().expect("grid").hexes,
            grid.hexes,
            "a door already forced is not written again"
        );
    }

    /// The SECOND runtime trigger, wired: the player hovers a door's own hex, presses `U`, and the
    /// scene's own passability table changes — `Self::use_object_at_cursor`, i.e. `sub_5242D0`
    /// downwards.
    ///
    /// Asserted on `Self::sealed_grid`, the table `start_move_to_cursor` routes on, and on a
    /// shipped door of a shipped map. `Door05` is the one that matters: on `h_house` its single
    /// cell is worth 2084 reachable hexes (`tests/logic_grid.rs::
    /// a_used_door_gives_h_house_its_map_back`).
    #[test]
    fn pressing_use_over_a_shipped_door_opens_it_and_pressing_it_again_shuts_it() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        // B0.2: `sub_566F50` reads the ACTOR's keys and wisdom, so a use command now needs a body
        // behind it -- the original bails on the same test (`sub_567E20`: `mov eax,[esi+0x78];
        // test eax,eax; je`). Any body will do; `-possess-any` is how this port picks one.
        scene.set_possess_any(true);
        let actor = select_a_body_with_wisdom(&mut scene);
        assert!(
            actor > 0,
            "the chosen body must be able to open an unlocked door"
        );

        let door = "door05";
        let cells = scene.doors.cells().cells(door).to_vec();
        assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
        // `door05` names no `usekey` and no `usewisdom`, so its threshold is `0` and the gate's
        // quiet arm (`0x56725E test esi,esi; je`) opens it for anyone with any wisdom at all.
        assert_eq!(
            scene
                .level_objects
                .by_name(door)
                .find_map(|object| object.use_key.clone()),
            None
        );
        assert_eq!(
            scene
                .level_objects
                .by_name(door)
                .map(|object| object.use_wisdom)
                .next(),
            Some(0)
        );
        // ...and it carries the `use` property that makes it clickable at all (`sub_436BC0`'s
        // `+32 & 4`) -- the shipped value is `uo_wooddoor`, «Деревянная дверь».
        let label = scene
            .level_objects
            .by_name(door)
            .find_map(|object| object.use_label.clone());
        assert_eq!(label.as_deref(), Some("uo_wooddoor"));

        let blocked = |scene: &GameScene| {
            let grid = scene.sealed_grid.as_ref().expect("h_house has a grid");
            cells
                .iter()
                .filter(|&&(x, y)| {
                    grid.hex(x, y).is_some_and(|hex| {
                        hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD)
                    })
                })
                .count()
        };
        assert_eq!(
            blocked(&scene),
            cells.len(),
            "the post-load pass left every one of the door's hexes a wall"
        );

        // Hovering nothing does nothing at all.
        scene.debug_set_cursor_hex(None);
        assert!(!scene.debug_use_at_cursor());
        assert_eq!(blocked(&scene), cells.len());

        // Hover the door's own hex and use it.
        let hex = scene
            .sealed_grid
            .as_ref()
            .and_then(|grid| grid.index(cells[0].0, cells[0].1))
            .expect("the door hex exists");
        scene.debug_set_cursor_hex(Some(hex));
        assert!(scene.debug_use_at_cursor(), "the use lands");
        assert_eq!(blocked(&scene), 0, "the door is open on the routing table");
        assert_eq!(scene.doors.get(door).map(|state| state.open), Some(true));
        // `sub_4370F0` never touches `+400`, so a used door is still a door a blast can force.
        assert_eq!(scene.doors.get(door).map(|state| state.forced), Some(false));

        // ...and again, which is the whole difference from `force_open`.
        assert!(scene.debug_use_at_cursor());
        assert_eq!(blocked(&scene), cells.len(), "using it again shuts it");
        assert_eq!(scene.doors.get(door).map(|state| state.open), Some(false));

        // A hex with no registered object on it is not usable, and neither is a registered object
        // with no `use` property -- `h_house`'s bins and crates are in the same registry as its
        // doors (`doors::DoorCells`) and must NOT answer to a use command.
        let scenery = scene
            .doors
            .cells()
            .names()
            .map(str::to_owned)
            .find(|name| {
                scene
                    .level_objects
                    .by_name(name)
                    .all(|object| object.use_label.is_none())
            })
            .expect("h_house registers at least one blocking object with no `use`");
        let scenery_cell = scene.doors.cells().cells(&scenery)[0];
        let scenery_hex = scene
            .sealed_grid
            .as_ref()
            .and_then(|grid| grid.index(scenery_cell.0, scenery_cell.1))
            .expect("the hex exists");
        scene.debug_set_cursor_hex(Some(scenery_hex));
        assert!(
            !scene.debug_use_at_cursor(),
            "{scenery:?} blocks its hexes but has no `use` -- it is scenery, not a door"
        );
    }

    /// ⭐ B0.2 end to end on shipped data: `h_house`'s `door2` is `usekey=picklock usewisdom=60`,
    /// and `sub_566F50` decides what happens to it.
    ///
    /// Three states of the same door, in the order the original checks them
    /// ([`crate::logic::doors::use_permission`]):
    ///
    /// 1. no key, wisdom at or under the threshold → refused, and the routing table does not move;
    /// 2. a `key(picklock)` in the pack → opens, **and the key is gone** (`0x567213` unlinks it,
    ///    `0x567226` destroys it);
    /// 3. shut it again → still opens, on the "already used" memo alone, with no key left to spend.
    ///
    /// Step 3 is the one that proves the memo has to exist: without it a body could open a door and
    /// then be unable to close the door it just opened.
    #[test]
    fn a_locked_shipped_door_wants_its_key_and_spends_it() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        scene.set_possess_any(true);
        let door = "door2";
        let cells = scene.doors.cells().cells(door).to_vec();
        assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
        assert_eq!(
            scene
                .level_objects
                .by_name(door)
                .find_map(|object| object.use_key.clone())
                .as_deref(),
            Some("picklock")
        );
        assert_eq!(
            scene
                .level_objects
                .by_name(door)
                .map(|object| object.use_wisdom)
                .next(),
            Some(60)
        );

        // A body the threshold really does exclude -- picked by its own stat, not by name, so the
        // test cannot start passing because some other body was chosen.
        let actor = scene
            .population_placements
            .iter()
            .position(|placement| placement.wisdom > 0 && placement.wisdom <= 60)
            .expect("h_house places a body of ordinary wisdom");
        scene.selected = Some(actor);
        let actor_name = scene.population_placements[actor].sys_name.clone();
        let hex = scene
            .sealed_grid
            .as_ref()
            .and_then(|grid| grid.index(cells[0].0, cells[0].1))
            .expect("the door hex exists");
        scene.debug_set_cursor_hex(Some(hex));

        assert!(
            !scene.debug_use_at_cursor(),
            "no key and wisdom <= 60: gf_need_key, and the door stays shut"
        );
        assert_eq!(scene.doors.get(door).map(|state| state.open), Some(false));
        // ⭐ M8.3: and the refusal is now VISIBLE -- the two `str_res` lines `sub_566F50` posts,
        // resolved through the shipped table and filled with the actor's name. Asserted on the
        // shipped Russian text, so a reader that lost the table or the `%s` shows up here.
        assert_eq!(
            scene.debug_messages(),
            [
                format!("{actor_name}: нужен ключ"),
                format!("{actor_name}: не открывается!"),
            ],
            "the pane must carry gf_need_key then open_fail"
        );

        // Hand it a lockpick -- the item 25 of the corpus's 46 locks ask for.
        let slot = scene.population_placements[actor]
            .inventory
            .insert(
                crate::logic::death::Group::Backpack,
                carried::Carried::Key("picklock".to_owned()),
            )
            .expect("the backpack has room");
        assert!(scene.debug_use_at_cursor(), "the key opens it");
        assert_eq!(scene.doors.get(door).map(|state| state.open), Some(true));
        assert_eq!(
            scene.debug_messages().last().map(String::as_str),
            Some(format!("{actor_name}: вскрыто!").as_str()),
            "open_success closes the successful use"
        );
        assert!(
            scene
                .debug_messages()
                .iter()
                .any(|line| line.contains("picklock")),
            "gf_key_used names the key that was spent: {:?}",
            scene.debug_messages()
        );
        assert!(
            scene.population_placements[actor]
                .inventory
                .slot(slot)
                .is_none(),
            "the key is spent -- sub_566F50 destroys it on use"
        );

        // And the memo carries the body past a lock it can no longer pick.
        assert!(scene.doors.was_used(door));
        assert!(
            scene.debug_use_at_cursor(),
            "an already-used object needs no key the second time"
        );
        assert_eq!(scene.doors.get(door).map(|state| state.open), Some(false));
    }

    /// M8 block 8 helper: the player's own body and a shipped ROBOT on the same map, or `None`
    /// when this level places no robot at all (8 of the 32 shipped maps do not).
    fn a_hacker_and_a_robot(scene: &GameScene) -> Option<(usize, usize)> {
        let hacker = scene.population_placements.iter().position(|placement| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.movement.is_some()
        })?;
        let robot = scene.population_placements.iter().position(|placement| {
            placement.is_robot
                && turn::side_of_team(&placement.team) != Some(turn::Side::Player)
                // Only the one-cell robots can be hacked without walking there first
                // (`hack::needs_approach`), which is what this port refuses to chain.
                && placement.footprint_rings == 0
        })?;
        Some((hacker, robot))
    }

    /// M8 block 8, wired end to end on a shipped map: the `H` key arms the mode, the next click
    /// runs `sub_562040`'s gates and `sub_56FBF0`'s roll, and a taken robot is the player's
    /// **forever**.
    ///
    /// `h_house` ships three robots (two `patrol_drone`, one `cyber_spider`) against the player's
    /// own `wisdom 70` body, so the whole chain runs against real `tech.txt`/`people.txt` numbers
    /// rather than a fixture. The actor's wisdom is raised for the roll alone: at the shipped
    /// `70 vs 60` the chance is exactly `0.5` and the outcome would be a coin flip on the level's
    /// seed, which would make this test say nothing on half the runs.
    #[test]
    fn arming_hack_mode_and_clicking_a_robot_takes_it_for_the_player_forever() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
            panic!("h_house ships patrol_drone/cyber_spider rows -- see Scripts/Spawn/h_house.txt");
        };
        // Out of combat `sub_5C3800` skips gate 5 AND makes `AccessibilityCalcer` ignore the move
        // budget, which is the state a player hacks in before the shooting starts.
        scene.debug_pin_combat_mode(Some(false));
        scene.select(hacker);

        // The `H` key is the ORIGINAL's binding (`locale.txt`), and the bit is sticky.
        assert!(!scene.debug_hack_mode());
        scene.toggle_hack_mode();
        assert!(scene.debug_hack_mode(), "sub_56B700 raised the bit");

        // The cursor manager the click will resolve is `3 Hack`, over the whole chain -- with a
        // selection, without one, over a body or over nothing.
        assert_eq!(
            cursor_manager::select_manager(
                false,
                scene.cursor_selection(),
                cursor_manager::adviser(cursor_manager::HeldKeys::default(), scene.sticky_modes()),
                scene.cursor_target(),
            ),
            CursorManager::Hack,
            "the sticky bit alone reaches Hack, with no key held"
        );

        let intelligence = scene.population_placements[robot].intelligence;
        assert!(
            intelligence > 0,
            "a shipped robot row carries a real `intelligence`"
        );
        let reward = scene.population_placements[robot].experience_for_hack;
        assert!(reward > 0, "a shipped robot row pays for being hacked");
        // A certain success: `(500 - intelligence) * 2 + 30` is far past 100, so `sub_527440`
        // takes its `1.0f` branch and only a `1.0` draw could still fail.
        scene.population_placements[hacker].wisdom = 500;
        let experience_before = scene.population_placements[hacker]
            .experience
            .expect("a person carries an experience pool");
        let messages_before = scene.debug_messages().len();

        assert!(scene.debug_hack(robot), "the hack must land");

        assert_eq!(
            scene.population_placements[robot].team,
            squad::PLAYER_TEAM,
            "sub_5287F0(target, 4): the robot joins side 4"
        );
        assert_eq!(
            turn::side_of_team(&scene.population_placements[robot].team),
            Some(turn::Side::Player)
        );
        assert_eq!(
            scene.population_placements[hacker].experience,
            Some(experience_before + reward),
            "the hacker is paid tech.txt::expirience_for_hack"
        );
        assert_eq!(
            scene.selected,
            Some(robot),
            "sub_56B0E0 makes the hacked robot the selected unit"
        );
        assert!(
            scene.debug_messages().len() > messages_before,
            "`gf_hack_succeed` must reach the message pane, not just the log"
        );

        // Irreversible, and visible as such: the robot is now on the actor's own side, so gate 3
        // (`gf_can_not_hack_teammate`, «Уже взломан.») refuses a second attempt.
        scene.select(hacker);
        assert!(!scene.debug_hack(robot), "a teammate cannot be hacked");
        assert_eq!(
            scene.population_placements[robot].team,
            squad::PLAYER_TEAM,
            "and nothing took it back"
        );
        assert_eq!(
            scene.debug_messages().last().map(String::as_str),
            Some(scene.strings.get("gf_can_not_hack_teammate")),
        );
    }

    /// M8 block 8: `sub_567AD0` deducts its ten movement points on the COMMON tail of both
    /// outcomes -- a failed hack is paid for exactly like a successful one.
    ///
    /// In combat, because that is the only state `sub_518DF0` deducts anything in at all
    /// (`crate::logic::movepoints::spend_mp`'s own doc).
    #[test]
    fn a_hack_costs_ten_move_points_in_combat_whether_it_works_or_not() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
            panic!("h_house ships patrol_drone/cyber_spider rows");
        };
        scene.debug_pin_combat_mode(Some(true));
        scene.select(hacker);
        // Enough to buy the whole map, so gate 4's budget test cannot be what refuses.
        scene.population_placements[hacker].current_mp = Some(1_000);
        // The lowest chance the gate can leave: equal wisdom -> exactly 30 %. Whichever way the
        // level's own seed sends this roll, the price is the same.
        let intelligence = scene.population_placements[robot].intelligence;
        scene.population_placements[hacker].wisdom = intelligence;
        scene.population_placements[hacker].wisdom_bonus = 0;

        let outcome = scene.debug_hack(robot);
        assert_eq!(
            scene.population_placements[hacker].current_mp,
            Some(1_000 - hack::MP_COST),
            "ten points, {} (sub_518DF0(stats, -10))",
            if outcome { "won" } else { "lost" }
        );
        // ...and the loss really is a loss: nothing changed sides and nothing was paid.
        if !outcome {
            assert_ne!(scene.population_placements[robot].team, squad::PLAYER_TEAM);
        }
    }

    /// M8 block 8: gate 6 (`0x562769`, `jge`) refuses a robot brighter than the hacker, and says
    /// so on the screen rather than in the log alone.
    #[test]
    fn a_robot_brighter_than_the_hacker_refuses_with_the_shipped_line() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
            panic!("h_house ships patrol_drone/cyber_spider rows");
        };
        scene.debug_pin_combat_mode(Some(false));
        scene.select(hacker);
        let intelligence = scene.population_placements[robot].intelligence;
        scene.population_placements[hacker].wisdom = intelligence - 1;
        scene.population_placements[hacker].wisdom_bonus = 0;
        assert!(!scene.debug_hack(robot));
        assert_eq!(
            scene.debug_messages().last().map(String::as_str),
            Some(scene.strings.get("gf_no_wisdom_4_hack")),
        );
        assert_ne!(scene.population_placements[robot].team, squad::PLAYER_TEAM);

        // ...and ONE point of implant bonus is enough to pass it, because the gate is `jge` and
        // `sub_516C50` adds the worn bonus in. Both halves of one line.
        scene.population_placements[hacker].wisdom_bonus = 1;
        // The roll itself is the level seed's business; what is asserted is that the GATE no
        // longer refuses.
        let _rolled = scene.debug_hack(robot);
        assert_ne!(
            scene.debug_messages().last().map(String::as_str),
            Some(scene.strings.get("gf_no_wisdom_4_hack")),
            "the refusal must be gone"
        );
    }

    /// M8 block 8: a `type = tech` body (a car, a gate) is not hackable at all -- `sub_517300`.
    #[test]
    fn a_vehicle_that_is_not_a_robot_is_refused_outright() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let hacker = scene
            .population_placements
            .iter()
            .position(|placement| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
            .expect("h_house places the player");
        let Some(vehicle) = scene
            .population_placements
            .iter()
            .position(|placement| placement.is_vehicle && !placement.is_robot)
        else {
            return;
        };
        scene.debug_pin_combat_mode(Some(false));
        scene.select(hacker);
        scene.population_placements[hacker].wisdom = 500;
        assert!(!scene.debug_hack(vehicle));
        assert_eq!(
            scene.debug_messages().last().map(String::as_str),
            Some(scene.strings.get("gf_no_ent_4_hack")),
        );
    }

    /// M11-fix wave 3: `fire_between` DISPATCHES on what is in the hands -- a body holding a
    /// grenade throws it instead of shooting, which is the branch `sub_5B6E20` makes on
    /// `sub_4FB390(item)` and the only way the AI reaches a throw at all.
    ///
    /// Asserted on the effect rather than on the call: a shot only touches the target, a blast
    /// touches everyone in radius -- including the thrower, whom a shot can never hurt.
    #[test]
    fn a_body_holding_a_grenade_throws_it_instead_of_firing() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let thrower = scene
            .population_placements
            .iter()
            .position(|placement| {
                turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                    && placement.strength.is_some()
            })
            .expect("h_house places a player body with people.txt stats");
        let victim = scene
            .population_placements
            .iter()
            .position(|placement| {
                turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                    && placement.health.is_some()
            })
            .expect("h_house places an enemy with an HP pool");

        let at = scene.population_placements[thrower].position;
        scene.population_placements[victim].position = [at[0] + 1.0, at[1], at[2]];
        let hands = crate::logic::death::Group::Hands
            .range(scene.population_placements[thrower].inventory.slot_count())
            .start;
        // Whatever weapon the spawn row gave this body is REPLACED, so the branch is the only
        // reason a throw could happen.
        scene.population_placements[thrower]
            .inventory
            .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));

        let thrower_before = scene.population_placements[thrower]
            .health
            .expect("a person has an HP pool")
            .current;
        assert!(
            scene.fire_between(thrower, victim),
            "the attack must happen"
        );
        let thrower_after = scene.population_placements[thrower]
            .health
            .expect("a person has an HP pool")
            .current;
        assert!(
            thrower_after < thrower_before,
            "only a blast can hurt the attacker itself -- a shot never does: \
             {thrower_before} -> {thrower_after}"
        );
        assert!(
            carried::grenade_slot(&scene.population_placements[thrower].inventory).is_none(),
            "the grenade must have been spent"
        );
    }

    /// M7.6: a body whose HP reached zero is out of the game -- it cannot be selected, cannot
    /// fire, is not fired at, gets no move points and blocks no route.
    ///
    /// Every one of those was broken until this test existed, and a live run proved it: a DEAD
    /// player killed an enemy on the turn after his own death, having been handed a fresh 59 move
    /// points by the turn-start refill.
    #[test]
    fn a_dead_body_is_out_of_the_game() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let player = scene
            .population_placements
            .iter()
            .position(|placement| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
            .expect("h_house places a player body");
        let enemy = scene
            .population_placements
            .iter()
            .position(|placement| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
            .expect("h_house places enemies");
        let dead_hex = scene.population_placements[player].hex;

        // Alive first: everything below must be a CHANGE, not a property of the fixture.
        assert!(scene.try_select(player), "a living body selects");
        assert_eq!(scene.occupancy_by_hex()[dead_hex], Some(player as u32));
        assert!(scene
            .side_bodies(turn_ring::PLAYER_SIDE_CODE)
            .contains(&player));

        // Kill it.
        scene.population_placements[player].health = Some(health::Health {
            current: 0,
            max: 100,
        });
        scene.selected = None;

        assert!(scene.is_dead(player));
        assert!(!scene.try_select(player), "a corpse must not select");
        assert!(
            !scene.start_move_along(player, &[dead_hex]),
            "a corpse must not walk -- a live run marched one across the map"
        );
        assert!(!scene.fire_between(player, enemy), "a corpse must not fire");
        assert!(
            !scene.fire_between(enemy, player),
            "a corpse is not a target"
        );
        assert_eq!(
            scene.occupancy_by_hex()[dead_hex],
            None,
            "a corpse must not block the route through its hex"
        );
        assert!(
            !scene
                .side_bodies(turn_ring::PLAYER_SIDE_CODE)
                .contains(&player),
            "a corpse must not hold its side's turn"
        );

        // And the refill skips it: the pool stays where death left it.
        scene.population_placements[player].current_mp = Some(0);
        scene.begin_side_turn(turn::Side::Player);
        assert_eq!(
            scene.population_placements[player].current_mp,
            Some(0),
            "a corpse must not be handed a fresh turn's move points"
        );
    }

    /// M7.4: the hidden-movement mask is really installed per turn, and it really decides by
    /// category -- an empty checkbox word hides every side's moves, the port's own default shows
    /// them.
    #[test]
    fn the_hidden_movement_mask_follows_the_turn_and_the_category() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let enemy = scene
            .population_placements
            .iter()
            .position(|placement| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
            .expect("h_house places enemies");

        // The player's own turn installs an EMPTY mask: nothing is shown through it at all.
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
        assert_eq!(
            scene.camera_mask,
            hidden_movement::CameraMask::for_player_turn()
        );
        assert!(!scene.shows_move_of(enemy));

        // A computer side's turn installs `BASE_MASK | checkboxes`. The shipped default is no
        // checkboxes at all, and the base alone shows nobody -- `hidden_movement`'s own finding,
        // and the reason an AI turn plays out instantly rather than over a minute of walking.
        scene.debug_end_turn();
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
        assert_eq!(
            scene.camera_mask,
            hidden_movement::CameraMask::for_computer_turn(0)
        );
        assert!(!scene.shows_move_of(enemy));

        // Turning every MOVE checkbox on makes the same body's move watched.
        scene.camera_mask = hidden_movement::CameraMask::for_computer_turn(ALL_MOVES_SHOWN);
        assert!(scene.shows_move_of(enemy));
    }

    /// M5.6 review convention (`!repeat`, matching every other single-shot binding in
    /// `Self::on_event`): an OS key-repeat event must not pass several turns for one held key.
    #[test]
    fn a_repeat_enter_event_does_not_advance_the_turn() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let before = scene.current_turn_side();
        scene.on_event(
            UiEvent::Key {
                code: KeyCode::Enter,
                state: UiElementState::Pressed,
                repeat: true,
            },
            &mut ctx,
        );
        assert_eq!(
            scene.current_turn_side(),
            before,
            "a repeat event must not pass the turn"
        );
    }

    #[test]
    fn debug_end_turn_matches_the_enter_key() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
        scene.debug_end_turn();
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
    }

    /// [`GameScene::visible_bodies`]/[`GameScene::spectator_of`] wiring: a real squad body's own
    /// `people.txt` sight stats resolve into a real [`vision::Spectator`], and the query itself
    /// runs end to end (no panic, a real answer) against the level's own [`SealedGrid`] -- the
    /// scene-level plumbing `logic::vision`'s own unit tests cannot see at all (they never touch a
    /// real [`GameScene`]/[`PopulationPlacement`]).
    #[test]
    fn visible_bodies_resolves_for_a_real_squad_member() {
        let Some(scene) = real_h_house() else {
            return;
        };
        let index = scene
            .population_placements()
            .iter()
            .position(|placement| placement.team == squad::PLAYER_TEAM)
            .expect("h_house names a player-team body");
        assert!(
            scene.population_placements()[index].sight.is_some(),
            "a player-team person body must carry a load-time sight snapshot"
        );
        let visible = scene.visible_bodies(index);
        assert!(
            visible.is_some(),
            "a body with a sight snapshot and a loaded grid must resolve a visibility answer"
        );
    }

    /// M11-fix, audit `docs/audit/m6-combat.md` F1: the equipment summand of a resistance actually
    /// reaches a live body.
    ///
    /// Every number asserted here is read off the SHIPPED TABLES by hand, not produced by the code
    /// under test. `science` at phase 0 spawns `oilrill`
    /// (`Scripts/Spawn/science.txt`: `oilrill ... (+ antishocker thermoregulator thermoregulator
    /// thermoregulator metabolism_accelerator ir_filter)` in the `implants` column), whose
    /// `people.txt` row reads `flame_res 10  electric_res 50  shock_res 25`, and whose implants are
    /// priced by `equipment.txt` at `antishocker shock 45` and `thermoregulator flame 45`:
    ///
    /// | axis | base | worn | expected |
    /// |---|---|---|---|
    /// | shock | 25 | one `antishocker`, `+45` | `70` |
    /// | flame | 10 | three `thermoregulator`s, `+135` | `145` |
    /// | electric | 50 | nothing of that flavour | `50` |
    ///
    /// The three axes are asserted separately and only two of them move, so a port that added the
    /// bonus to the wrong field, or to all three, fails on the electric row. `145` is also past
    /// `100`, i.e. past the point where `damage::resisted` (which deliberately has no clamp) turns
    /// a flame hit into healing -- the behaviour `implants`'s module doc exists for, previously
    /// unreachable in a running game.
    #[test]
    fn worn_implants_are_added_to_the_base_resistances_a_live_body_fights_with() {
        let Some(scene) = real_level("science") else {
            return;
        };
        let body = scene
            .population_placements()
            .iter()
            .find(|placement| placement.sys_name == "oilrill")
            .expect("`science` spawns `oilrill` at phase 0 -- Scripts/Spawn/science.txt");
        assert_eq!(
            body.resistances.shock, 70,
            "shock: people.txt 25 + one antishocker 45"
        );
        assert_eq!(
            body.resistances.flame, 145,
            "flame: people.txt 10 + three thermoregulators, 45 each"
        );
        assert_eq!(
            body.resistances.electric, 50,
            "electric: people.txt 50 and NOTHING worn of that flavour -- a bonus landing here \
             would mean the effect type is being ignored"
        );
    }

    /// The same level's own two controls for the test above, both read off the shipped tables:
    ///
    /// * `chingiz` -- `implants` cell `-`, `people.txt` row `shock 80  electric 20  flame 80`. A
    ///   body wearing nothing must read its row EXACTLY, so a bonus added unconditionally (or a
    ///   base silently replaced by the bonus) is caught here, on three different non-zero numbers.
    /// * `police` -- `implants` cell `(+ strength_amplifier accuracy_implant ir_filter
    ///   metabolism_accelerator)`, all four of them `status always` in `equipment.txt` but none of
    ///   a RESISTED flavour (`strength`, `accuracy`, `sight`, `health`), against a `people.txt` row
    ///   of all zeroes. This is the effect-type routing gate: an implementation that summed every
    ///   worn `always` effect into the resistances would give this body `+7` sight and `+6` health
    ///   worth of resistance and fail.
    #[test]
    fn a_body_wearing_nothing_of_a_resisted_flavour_keeps_exactly_its_table_resistances() {
        let Some(scene) = real_level("science") else {
            return;
        };
        let triple = |name: &str| {
            let body = scene
                .population_placements()
                .iter()
                .find(|placement| placement.sys_name == name)
                .unwrap_or_else(|| {
                    panic!("`science` spawns `{name}` -- Scripts/Spawn/science.txt")
                });
            (
                body.resistances.shock,
                body.resistances.electric,
                body.resistances.flame,
            )
        };
        assert_eq!(
            triple("chingiz"),
            (80, 20, 80),
            "chingiz wears nothing: its people.txt row must arrive untouched"
        );
        assert_eq!(
            triple("police"),
            (0, 0, 0),
            "police wears four `always` implants, none of a resisted flavour"
        );
    }

    /// M11-fix, audit `docs/audit/m6-combat.md` F6: the two conversions
    /// [`GameScene::shot_from_rear`] exists for.
    ///
    /// The predicate itself is pinned in `logic::facing`'s own tests; what is checked here is that
    /// the SHOT SITE hands it the right things. Each assertion below fails on a different specific
    /// mistake:
    /// * swapping `muzzle`/`aim` (the direction would run target -> shooter, and every face-on shot
    ///   would count as a back shot),
    /// * dropping `.to_radians()` (`120` degrees answers "not from behind", `120` RADIANS answers
    ///   the opposite -- `cos(120 deg) = -0.5` against `cos(120 rad) = +0.81`),
    /// * dropping the normalization (the last pair: the same geometry answers differently when the
    ///   `z * z` term is fed a world-space delta instead of a unit direction).
    #[test]
    fn the_rear_flag_runs_muzzle_to_aim_in_degrees_and_on_a_unit_direction() {
        // Facing `0` is `logic::facing`'s sentinel: the body looks along -Y.
        let target = Vec3::new(0.0, 0.0, 0.0);
        let from_behind = Vec3::new(0.0, 5.0, 0.0);
        let from_the_front = Vec3::new(0.0, -5.0, 0.0);
        assert!(GameScene::shot_from_rear(0.0, from_behind, target));
        assert!(!GameScene::shot_from_rear(0.0, from_the_front, target));

        // Degrees, not radians.
        assert!(
            !GameScene::shot_from_rear(120.0, from_behind, target),
            "at 120 DEGREES the body has turned away from that line; only reading the number as \
             radians makes this a back shot"
        );

        // Unit direction, not a world-space delta: the shooter is 5 units behind and 4 units above.
        let steeply_behind = Vec3::new(0.0, 5.0, 4.0);
        assert!(
            GameScene::shot_from_rear(0.0, steeply_behind, target),
            "normalized this is dot 0.781 against z*z 0.390 -- a back shot; unnormalized it would \
             be dot 5 against z*z 16 and answer the opposite"
        );
    }

    /// M11-fix, the other half of audit `docs/audit/m6-combat.md` F6: the SHOT SITE really computes
    /// the flag, rather than handing the resolver a constant.
    ///
    /// The finding being fixed was not "the formula is wrong" -- `damage::armour_multiplier` was
    /// always right -- but "`fire_between` writes `from_rear: false` literally". The only way to
    /// tell those apart from a test is to see what the resolver was given, which is what
    /// [`GameScene::debug_last_shot_from_rear`] exists for.
    ///
    /// One resolvable shot is found on a shipped level, and then fired TWICE with nothing changed
    /// but the target's own `facing_degrees` -- once turned along the line of fire (shot in the
    /// back), once turned into it (shot in the face). The recorded flag must follow. A hardcoded
    /// `false` fails the first assertion, a hardcoded `true` the second, and a version that read
    /// the SHOOTER's facing instead of the target's fails one of them too, since only the target
    /// is turned.
    #[test]
    fn the_shot_site_computes_the_rear_flag_from_the_targets_own_live_facing() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let count = scene.population_placements.len();
        // Any pair whose shot the resolver actually accepts (line of fire clear, weapon in hand).
        // MP and HP are restored around every probe so the search cannot exhaust or kill anybody.
        let mut pair = None;
        'search: for shooter in 0..count {
            for target in 0..count {
                if shooter == target || scene.population_placements[target].health.is_none() {
                    continue;
                }
                let full = scene.population_placements[target].health;
                scene.population_placements[shooter].current_mp = Some(500);
                scene.last_shot_from_rear = None;
                let fired = scene.fire_between(shooter, target);
                scene.population_placements[target].health = full;
                if fired && scene.debug_last_shot_from_rear().is_some() {
                    pair = Some((shooter, target));
                    break 'search;
                }
            }
        }
        let (shooter, target) =
            pair.expect("h_house must offer at least one shot the resolver accepts");

        let along = {
            let (from, to) = (
                scene.population_placements[shooter].position,
                scene.population_placements[target].position,
            );
            glam::Vec2::new(to[0] - from[0], to[1] - from[1])
        };
        // `facing_from_heading` is `forward`'s exact inverse (`logic::facing`'s own round-trip
        // test), so this is the facing of a body looking exactly ALONG the incoming shot -- its
        // back to the shooter.
        let mut fire_with_target_facing = |heading: glam::Vec2| {
            let full = scene.population_placements[target]
                .health
                .map(|health| health::Health::full(health.max));
            scene.population_placements[target].health = full;
            scene.population_placements[target].facing_degrees =
                facing::facing_from_heading(heading).to_degrees();
            scene.population_placements[shooter].current_mp = Some(500);
            scene.last_shot_from_rear = None;
            assert!(
                scene.fire_between(shooter, target),
                "the pair the search accepted must keep resolving"
            );
            scene.debug_last_shot_from_rear()
        };
        assert_eq!(
            fire_with_target_facing(along),
            Some(true),
            "the target is looking away along the line of fire -- this is a shot in the back"
        );
        assert_eq!(
            fire_with_target_facing(-along),
            Some(false),
            "the same shot with the target turned to face it"
        );
    }

    /// M11-fix, audit `docs/audit/m4-characters.md` F6: a vehicle's own `hit_effect` survives the
    /// `tech.txt` -> [`crate::logic::items::WeaponInfo`] synthesis that cannot carry it.
    ///
    /// `science` spawns `cyber_spider_small` at phase 0, and its `tech.txt` row's `hit_effect` cell
    /// reads `hit_shock_explosion` (read off the shipped table, not off the port). The person
    /// control matters as much: a `people.txt` body must carry NOTHING here, because its hit effect
    /// is authored on the cartridge and looked up live -- a port that filled this field for
    /// everybody would give every human shot a vehicle's explosion.
    #[test]
    fn a_vehicles_own_hit_effect_survives_into_the_running_scene() {
        let Some(scene) = real_level("science") else {
            return;
        };
        let spider = scene
            .population_placements()
            .iter()
            .find(|placement| placement.sys_name == "cyber_spider_small")
            .expect("`science` spawns `cyber_spider_small` at phase 0");
        assert_eq!(spider.tech_hit_effect, "hit_shock_explosion");
        let person = scene
            .population_placements()
            .iter()
            .find(|placement| !placement.is_vehicle)
            .expect("`science` spawns people too");
        assert!(
            person.tech_hit_effect.is_empty(),
            "{} is a person and must carry no tech-row hit effect, got {:?}",
            person.sys_name,
            person.tech_hit_effect
        );
    }

    /// M11-fix, the second half of audit `docs/audit/m5-tactical.md` F2: a stance change is a
    /// VISIBILITY event, because `StanceChangeDrv` inherits `SpectatorObserver`
    /// (`classes/StanceChangeDrv.c`'s own class header).
    ///
    /// This scene keeps exactly one thing cached off visibility -- [`GameScene::combat_mode`] --
    /// so that is what a crouch has to re-derive. The flag is deliberately falsified before the
    /// change and must come back agreeing with [`GameScene::recompute_combat_mode`] afterwards; a
    /// `set_stance` that only invalidated the move-range overlay (its shape until this fix) leaves
    /// the falsified value in place and fails here.
    #[test]
    fn a_stance_change_re_derives_the_visibility_flag_this_scene_caches() {
        let Some(mut scene) = real_level("h_house") else {
            return;
        };
        let expected = scene.recompute_combat_mode();
        // Deliberately stale, the way it would be after a crouch that changed who sees whom.
        scene.combat_mode = !expected;
        let mut changed_index = None;
        for index in 0..scene.population_placements.len() {
            if scene
                .set_stance(index, movepoints::Stance::Crouch)
                .is_some_and(|change| change.changed)
            {
                changed_index = Some(index);
                break;
            }
        }
        let index =
            changed_index.expect("h_house must hold at least one body that can afford to crouch");
        assert!(scene.population_placements[index].stance.is_crouching());
        assert_eq!(
            scene.combat_mode, expected,
            "the crouch left `combat_mode` at the falsified value -- nothing re-derived it"
        );
    }

    /// M11-fix, audit `docs/audit/m5-tactical.md` F2: [`GameScene::visible_targets`] traces at the
    /// bodies' LIVE stance, on both ends of the ray.
    ///
    /// The test does not assume that crouching changes any particular pair's answer -- it SEARCHES
    /// the shipped levels for a pair whose answer `vision::body_visible` itself gives differs
    /// between the standing and the crouching flag, and only then checks that the scene agrees with
    /// the crouching one. That keeps the expectation coming from `logic::vision` (an independent
    /// source that this file's change does not touch) rather than from the code under test, and it
    /// makes the test impossible to satisfy vacuously: if no such pair exists anywhere in the list,
    /// the test fails rather than passing quietly.
    ///
    /// The stance is written directly into the placement rather than through
    /// [`GameScene::set_stance`], on purpose: that setter has its own MP and scuba gates (M5.9) and
    /// what is under test here is the visibility read, not the gate.
    #[test]
    fn visibility_is_traced_at_the_live_stance_of_both_bodies() {
        const LEVELS: [&str; 3] = ["h_house", "prison", "science"];
        let mut checked_target_side = false;
        let mut checked_observer_side = false;
        for level in LEVELS {
            let Some(mut scene) = real_level(level) else {
                return;
            };
            // Whose visibility does the TARGET's own crouch change, and whose the OBSERVER's?
            let (target_pair, observer_pair) = {
                let Some(grid) = scene.sealed_grid.as_ref() else {
                    continue;
                };
                let bodies = &scene.population_placements;
                let trace = Some(&scene.world_trace);
                let mut target_pair = None;
                let mut observer_pair = None;
                for observer_index in 0..bodies.len() {
                    let Some(spectator) = scene.spectator_of(observer_index) else {
                        continue;
                    };
                    let observer = &bodies[observer_index];
                    let eye = |crouching: bool| {
                        [
                            observer.position[0],
                            observer.position[1],
                            vision::eye_height(observer.position[2], crouching),
                        ]
                    };
                    for (target_index, target) in bodies.iter().enumerate() {
                        if target_index == observer_index {
                            continue;
                        }
                        let seen = |observer_crouching: bool, target_crouching: bool| {
                            vision::body_visible(
                                &spectator,
                                eye(observer_crouching),
                                target.position,
                                target_crouching,
                                grid,
                                observer.hex,
                                target.hex,
                                trace,
                            )
                        };
                        if target_pair.is_none() && seen(false, false) != seen(false, true) {
                            target_pair = Some((observer_index, target_index, seen(false, true)));
                        }
                        if observer_pair.is_none() && seen(false, false) != seen(true, false) {
                            observer_pair = Some((observer_index, target_index, seen(true, false)));
                        }
                    }
                }
                (target_pair, observer_pair)
            };

            if let Some((observer_index, target_index, expected)) = target_pair {
                if !checked_target_side {
                    scene.population_placements[target_index].stance = movepoints::Stance::Crouch;
                    let visible = scene
                        .visible_bodies(observer_index)
                        .expect("the observer resolved a spectator during the search above");
                    assert_eq!(
                        visible.contains(&target_index),
                        expected,
                        "{level}: body {target_index} crouched, so the scene must answer the way \
                         `vision::body_visible` answers for a crouching TARGET"
                    );
                    scene.population_placements[target_index].stance =
                        movepoints::Stance::SimpleStand;
                    checked_target_side = true;
                }
            }
            if let Some((observer_index, target_index, expected)) = observer_pair {
                if !checked_observer_side {
                    scene.population_placements[observer_index].stance = movepoints::Stance::Crouch;
                    let visible = scene
                        .visible_bodies(observer_index)
                        .expect("the observer resolved a spectator during the search above");
                    assert_eq!(
                        visible.contains(&target_index),
                        expected,
                        "{level}: body {observer_index} crouched, so the scene must trace from \
                         the CROUCHED eye height"
                    );
                    checked_observer_side = true;
                }
            }
            if checked_target_side && checked_observer_side {
                break;
            }
        }
        assert!(
            checked_target_side,
            "no shipped pair in {LEVELS:?} changes visibility when the TARGET crouches -- the \
             test proved nothing and must not pass"
        );
        assert!(
            checked_observer_side,
            "no shipped pair in {LEVELS:?} changes visibility when the OBSERVER crouches -- the \
             test proved nothing and must not pass"
        );
    }

    // -----------------------------------------------------------------------------------------
    // M11-fix -- audit `docs/audit/m6-combat.md` F3/F4/F7: four modules that were written,
    // proved and never called from the running game.
    // -----------------------------------------------------------------------------------------

    /// F7: dying really runs `sub_582180` -- implants destroyed, everything else on the ground,
    /// the placement index untouched.
    ///
    /// The expected drop count comes from counting the body's own slots BEFORE the death, group by
    /// group, rather than from anything [`crate::logic::death::die_over_hex`] returns: implants sit
    /// inside `Group::Everything`, so "dropped == everything minus implants" is a statement about
    /// the shipped inventory that the code under test cannot make true by itself.
    #[test]
    fn death_destroys_the_implants_drops_the_rest_and_keeps_the_index() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let before_count = scene.population_placements.len();
        // A body carrying BOTH kinds, so the two passes are told apart rather than assumed equal.
        let index = scene
            .population_placements
            .iter()
            .position(|body| {
                body.inventory
                    .iter_group(crate::logic::death::Group::Implants)
                    .count()
                    > 0
                    && body
                        .inventory
                        .iter_group(crate::logic::death::Group::Everything)
                        .count()
                        > body
                            .inventory
                            .iter_group(crate::logic::death::Group::Implants)
                            .count()
            })
            .expect("h_house must place at least one body wearing an implant AND carrying gear");
        let implants = scene.population_placements[index]
            .inventory
            .iter_group(crate::logic::death::Group::Implants)
            .count();
        let everything = scene.population_placements[index]
            .inventory
            .iter_group(crate::logic::death::Group::Everything)
            .count();
        assert_eq!(scene.debug_world_drops().len(), 0, "nothing is dropped yet");

        scene.retire_dead_body(index, false);

        assert_eq!(
            scene.debug_world_drops().len(),
            everything - implants,
            "group 8 minus group 6 lands on the ground: {everything} carried, {implants} of them \
             implants"
        );
        assert_ne!(
            scene.debug_world_drops().len(),
            everything,
            "an implant must be DESTROYED, not dropped -- running the passes the other way round \
             is exactly the bug `strip_on_death`'s order exists to prevent"
        );
        assert!(
            scene.population_placements[index]
                .inventory
                .is_empty_of_items(),
            "a corpse keeps nothing at all"
        );
        assert_eq!(
            scene.population_placements[index].corpse,
            Some(crate::logic::death::CorpseFate::CorpseState),
            "an ordinary death leaves a corpse: the tear-apart bit was clear"
        );
        assert_eq!(
            scene.population_placements.len(),
            before_count,
            "no index may be renumbered -- every body id in this scene is one"
        );

        // Idempotent: something noticing the death a second time must not re-drop an empty body.
        let dropped = scene.debug_world_drops().len();
        scene.retire_dead_body(index, false);
        assert_eq!(scene.debug_world_drops().len(), dropped);
    }

    /// F7, the branch: the tear-apart bit changes the BODY's fate and nothing about the loot.
    ///
    /// This is the assertion that pins the disassembled ORDER of `sub_582180` (both inventory
    /// passes, then `if (bit) sub_546430`) against `logic::death`'s own module doc, which claims a
    /// torn-apart body "leaves neither a corpse nor anything on the ground". The drops happen
    /// first, so they survive the branch.
    #[test]
    fn a_torn_apart_body_still_drops_its_loot_and_only_its_fate_changes() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let index = scene
            .population_placements
            .iter()
            .position(|body| {
                body.inventory
                    .iter_group(crate::logic::death::Group::Everything)
                    .count()
                    > 0
            })
            .expect("h_house must place at least one body carrying something");

        scene.retire_dead_body(index, true);

        assert_eq!(
            scene.population_placements[index].corpse,
            Some(crate::logic::death::CorpseFate::RemovedFromScene)
        );
        assert!(
            !scene.debug_world_drops().is_empty(),
            "the drop pass runs BEFORE the fate branch, so a torn-apart body still leaves its \
             belongings behind"
        );
    }

    /// ⭐ M8 блок 3, ПРОВОДКА: то, что упало с убитого, можно поднять обратно — и это стоит
    /// очков хода ровно столько, сколько насчитал `sub_5275C0`.
    ///
    /// До этой задачи [`GameScene::world_drops`] был односторонним, и весь блок «предикат приёма
    /// плюс цена подъёма» не исполнялся в игре ни разу. Тест ведёт живую сцену через настоящую
    /// смерть, ставит второе тело на тот же гекс и подбирает — то есть проверяет ИМЕННО шов, а не
    /// формулу (её держит `tests/oracle_m8_slots.rs`).
    #[test]
    fn what_a_corpse_drops_can_be_picked_back_up_and_it_costs_move_points() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let victim = scene
            .population_placements
            .iter()
            .position(|body| {
                body.inventory
                    .iter_group(crate::logic::death::Group::Everything)
                    .count()
                    > 0
            })
            .expect("h_house must place at least one body carrying something");
        let taker = scene
            .population_placements
            .iter()
            .enumerate()
            .position(|(index, body)| {
                index != victim
                    && !body.is_vehicle
                    && body.current_mp.is_some()
                    && body.health.is_some()
            })
            .expect("h_house must place a SECOND person with a move-point balance");
        assert_ne!(victim, taker, "подбирает ДРУГОЕ тело, а не труп");

        scene.retire_dead_body(victim, false);
        let on_the_ground = scene.debug_world_drops().iter().count();
        assert!(on_the_ground > 0, "смерть обязана что-то уронить");

        // Ставим подбирающего на тот же гекс: слот `S_GROUND` оригинала показывает ровно то, что
        // лежит под ногами.
        let where_it_fell = scene.population_placements[victim].position;
        scene.population_placements[taker].position = where_it_fell;
        scene.debug_set_current_mp(taker, 200);
        let carried_before = scene.population_placements[taker]
            .inventory
            .iter_group(crate::logic::death::Group::Everything)
            .count();

        let outcome = scene.debug_pick_up_from_ground(taker);
        let PickUp::Taken { cost, .. } = outcome else {
            panic!("предмет под ногами обязан подняться, а не дать {outcome:?}");
        };
        assert!(cost >= 1, "минимальная цена подъёма -- одно очко хода");
        assert_eq!(
            scene.population_placements[taker].current_mp,
            Some(200 - cost),
            "цена списана ровно та, что вернул sub_5275C0"
        );
        assert_eq!(
            scene.population_placements[taker]
                .inventory
                .iter_group(crate::logic::death::Group::Everything)
                .count(),
            carried_before + 1,
            "предмет перешёл В РЮКЗАК (sub_516F50), а не растворился"
        );
        assert_eq!(
            scene.debug_world_drops().iter().count(),
            on_the_ground - 1,
            "с земли исчезла ровно одна запись"
        );

        // Тело, стоящее не на том гексе, не поднимает ничего -- и это не «отказ», а «нечего».
        let far = scene
            .population_placements
            .iter()
            .position(|body| {
                crate::logic::hex::world_to_hex_coords(body.position[0], body.position[1])
                    != crate::logic::hex::world_to_hex_coords(where_it_fell[0], where_it_fell[1])
            })
            .expect("на карте есть тело в стороне");
        assert_eq!(scene.debug_pick_up_from_ground(far), PickUp::Nothing);
    }

    /// ⭐ M8 блок 3: отказ приходит СВОИМ кодом и СВОИМ ключом `str_res`, а не «просто не
    /// получилось» — то, ради чего `sub_527F80` вообще возвращает восемь разных чисел.
    ///
    /// Гейт очков хода бьёт **только в бою** (`sub_5C3800`), поэтому боевой режим взводится явно:
    /// иначе тест доказывал бы обратное тому, что написано в `can_take`.
    #[test]
    fn a_body_without_move_points_refuses_the_pickup_with_the_originals_reason() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let victim = scene
            .population_placements
            .iter()
            .position(|body| {
                body.inventory
                    .iter_group(crate::logic::death::Group::Everything)
                    .count()
                    > 0
            })
            .expect("h_house must place at least one body carrying something");
        let taker = scene
            .population_placements
            .iter()
            .enumerate()
            .position(|(index, body)| {
                index != victim
                    && !body.is_vehicle
                    && body.current_mp.is_some()
                    && body.health.is_some()
            })
            .expect("h_house must place a SECOND person with a move-point balance");
        scene.retire_dead_body(victim, false);
        let where_it_fell = scene.population_placements[victim].position;
        scene.population_placements[taker].position = where_it_fell;
        scene.debug_set_current_mp(taker, 0);

        scene.combat_mode = false;
        assert!(
            matches!(scene.debug_pick_up_from_ground(taker), PickUp::Taken { .. }),
            "вне боя баланс не смотрят вовсе -- это ветка sub_5C3800, а не поблажка порта"
        );

        scene.debug_set_current_mp(taker, 0);
        scene.combat_mode = true;
        let outcome = scene.debug_pick_up_from_ground(taker);
        assert_eq!(
            outcome,
            PickUp::Refused {
                refusal: crate::logic::slots::Refusal::NoMovePoints,
                key: "aui_no_movepnts",
            },
            "в бою -- отказ кодом 6 и ключом оригинала"
        );
    }

    /// F4: a shot really takes rounds out of the magazine, and an empty magazine really refuses.
    ///
    /// The expected debit is computed from the weapon's own columns through
    /// [`crate::logic::shot::rounds_per_pull`] -- an independent source from the scene wiring under
    /// test -- and the magazine is loaded with far more than one pull needs, so an implementation
    /// that always debited `1` fails whenever the weapon's `qty_in_aim_shot` is not `1`. The
    /// empty-magazine half cannot be satisfied by a lucky number: it asserts the whole call is
    /// refused.
    #[test]
    fn a_shot_spends_the_pulls_rounds_and_an_empty_magazine_refuses_to_fire() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let count = scene.population_placements.len();
        let mut pair = None;
        'search: for shooter in 0..count {
            if carried::armed_slot(
                &scene.population_placements[shooter].inventory,
                &scene.item_tables,
            )
            .is_none()
            {
                continue;
            }
            for target in 0..count {
                if shooter == target || scene.population_placements[target].health.is_none() {
                    continue;
                }
                let full = scene.population_placements[target].health;
                scene.population_placements[shooter].current_mp = Some(500);
                let fired = scene.fire_between(shooter, target);
                scene.population_placements[target].health = full;
                if fired {
                    pair = Some((shooter, target));
                    break 'search;
                }
            }
        }
        let (shooter, target) =
            pair.expect("h_house must offer one shot from a body holding a real weapon");
        let (slot, _) = carried::armed_slot(
            &scene.population_placements[shooter].inventory,
            &scene.item_tables,
        )
        .expect("the search only accepted a body with an inventory weapon");
        let (weapon, _ammo) =
            GameScene::body_weapon(&scene.population_placements[shooter], &scene.item_tables)
                .expect("the same body resolves a weapon record");
        let mode = scene.population_placements[shooter].fire_mode;
        let expected = shot::rounds_per_pull(weapon, mode, Some(100));

        // A full magazine, written directly so the count is exact whatever the spawn spelled.
        assert!(carried::set_rounds(
            &mut scene.population_placements[shooter].inventory,
            slot,
            100
        ));
        scene.population_placements[shooter].current_mp = Some(500);
        let full = scene.population_placements[target].health;
        assert!(scene.fire_between(shooter, target));
        // M13 (P1-16): `fire_between` now only STARTS the pull -- the rounds leave the magazine one
        // per bullet, inside `ShootActivity`'s state 13, so the pull has to be played out.
        scene.debug_finish_shot();
        scene.population_placements[target].health = full;
        assert_eq!(
            carried::armed_slot(
                &scene.population_placements[shooter].inventory,
                &scene.item_tables
            ),
            Some((slot, Some(100 - expected))),
            "one pull must take `rounds_per_pull` rounds, not a constant"
        );

        assert!(carried::set_rounds(
            &mut scene.population_placements[shooter].inventory,
            slot,
            0
        ));
        scene.population_placements[shooter].current_mp = Some(500);
        assert!(
            !scene.fire_between(shooter, target),
            "an empty magazine is `sub_5BA800`'s own first refusal"
        );
        assert!(
            carried::set_rounds(&mut scene.population_placements[shooter].inventory, slot, 1),
            "and the refusal is about the count, not about the slot"
        );
        scene.population_placements[shooter].current_mp = Some(500);
        let full = scene.population_placements[target].health;
        assert!(scene.fire_between(shooter, target));
        scene.population_placements[target].health = full;
    }

    /// ⭐ **M13 (P1-16): the acceptance criterion of this whole milestone.**
    ///
    /// The user's report, 2026-08-09: *«хакера на каком-то ходу застрелили, но непонятно кто, потому
    /// что анимации стрельбы нету»*. This test is the one that would have failed then and passes
    /// now: a body that fires must ASK for the `Shoot` row as its weapon comes up and for the
    /// `Shoot Recoil` row **once per bullet**, on a shipped level with shipped data.
    ///
    /// Three separate things are pinned, because three different bugs could produce a still body:
    ///
    /// 1. the pull OUTLIVES the call that started it (`fire_between` is a factory now, not a
    ///    resolver) -- a port that still resolved everything in one frame fails here;
    /// 2. the exact clip sequence `sub_5BC260` plays: anim `12` (`Shoot`), then anim `13`
    ///    (`ShootRecoil`) once per round of `shot::rounds_per_pull`, then anim `1` (`Walk`) and
    ///    anim `2` (`Stay`) -- the codes read off the disassembled `sub_545CF0` table;
    /// 3. that those two rows RESOLVE CLIPS in the shipped `species/*.txt` for this body. Without
    ///    that last check a green result here would only prove the port asks for something the data
    ///    might not have, which `docs/06-spec-driven-porting.md` counts as no proof at all.
    #[test]
    fn a_shooting_body_asks_for_the_shoot_and_recoil_rows_once_per_bullet() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let count = scene.population_placements.len();
        // Any pair whose shot the factory accepts, from a body with a real inventory weapon (so the
        // magazine, and therefore the round count, is under this test's control).
        let mut pair = None;
        'search: for shooter in 0..count {
            if carried::armed_slot(
                &scene.population_placements[shooter].inventory,
                &scene.item_tables,
            )
            .is_none()
            {
                continue;
            }
            for target in 0..count {
                if shooter == target || scene.population_placements[target].health.is_none() {
                    continue;
                }
                let full = scene.population_placements[target].health;
                scene.population_placements[shooter].current_mp = Some(500);
                let fired = scene.fire_between(shooter, target);
                scene.debug_finish_shot();
                scene.population_placements[target].health = full;
                if fired {
                    pair = Some((shooter, target));
                    break 'search;
                }
            }
        }
        let (shooter, target) =
            pair.expect("h_house must offer one shot from a body holding a real weapon");
        let (slot, _) = carried::armed_slot(
            &scene.population_placements[shooter].inventory,
            &scene.item_tables,
        )
        .expect("the search only accepted a body with an inventory weapon");
        assert!(carried::set_rounds(
            &mut scene.population_placements[shooter].inventory,
            slot,
            100
        ));
        let (weapon, _ammo) =
            GameScene::body_weapon(&scene.population_placements[shooter], &scene.item_tables)
                .expect("the same body resolves a weapon record");
        let mode = scene.population_placements[shooter].fire_mode;
        let rounds = shot::rounds_per_pull(weapon, mode, Some(100));
        assert!(
            rounds > 0,
            "a pull that sends no bullet proves nothing here"
        );

        scene.population_placements[shooter].current_mp = Some(500);
        let full = scene.population_placements[target].health;
        assert!(scene.fire_between(shooter, target));
        // (1) The pull is an OBJECT now. Before M13 this call had already resolved everything.
        assert!(
            scene.debug_shot_playing(),
            "the shot must outlive the call that started it -- that is the whole milestone"
        );
        let played = scene.debug_finish_shot();
        scene.population_placements[target].health = full;
        assert!(!scene.debug_shot_playing(), "and it must finish");

        // (2) Every request goes to the SHOOTER, and the sequence is the engine's own.
        assert!(
            played.iter().all(|&(index, _)| index == shooter),
            "a shot animates the shooter, nobody else: {played:?}"
        );
        let actions: Vec<Action> = played.iter().map(|&(_, action)| action).collect();
        assert_eq!(
            actions.first(),
            Some(&Action::Shoot),
            "anim code 12 first -- the weapon comes up: {actions:?}"
        );
        assert_eq!(
            actions
                .iter()
                .filter(|&&action| action == Action::ShootRecoil)
                .count(),
            rounds as usize,
            "anim code 13 once per bullet of `rounds_per_pull`: {actions:?}"
        );
        assert_eq!(
            actions.last(),
            Some(&Action::Stay),
            "anim code 2 closes the activity out: {actions:?}"
        );
        assert!(
            actions.contains(&Action::Walk),
            "anim code 1 -- back onto the firing cell -- sits between the last recoil and the \
             settle: {actions:?}"
        );

        // (3) ...and the shipped data really has those clips for this body, so what was asked for
        // can actually be drawn.
        assert!(
            scene.debug_action_clip_count(shooter, Action::Shoot) > 0,
            "the species matrix must resolve a Shoot clip for the body this test picked"
        );
        assert!(
            scene.debug_action_clip_count(shooter, Action::ShootRecoil) > 0,
            "...and a Shoot Recoil clip -- if this ever fails, MEASURE the cell, do not invent one"
        );
    }

    /// F4, the mode: the key cycles all three, skips a burst the weapon does not have, and the
    /// shot is PRICED in whatever mode the body ended up on.
    ///
    /// The expected prices come from [`crate::logic::shot::mp_cost`] against the weapon's own
    /// `mp_to_shot`, which is a different source from the scene's spend path -- and they are
    /// asserted as exact numbers, so a wiring that kept passing `FireMode::Aimed` to the resolver
    /// fails on the second shot rather than on the field.
    #[test]
    fn the_fire_mode_key_cycles_and_the_shot_is_priced_in_the_chosen_mode() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let count = scene.population_placements.len();
        let mut pair = None;
        'search: for shooter in 0..count {
            for target in 0..count {
                if shooter == target || scene.population_placements[target].health.is_none() {
                    continue;
                }
                let full = scene.population_placements[target].health;
                scene.population_placements[shooter].current_mp = Some(5000);
                let fired = scene.fire_between(shooter, target);
                scene.population_placements[target].health = full;
                if fired {
                    pair = Some((shooter, target));
                    break 'search;
                }
            }
        }
        let (shooter, target) = pair.expect("h_house must offer at least one resolvable shot");
        // P1-19: the search loop above fired for real, and since M13 (P1-16) a shot is an ACTIVITY
        // that is still playing when the loop breaks. The original reads no player input at all
        // while one is in flight (`sub_569F30`, `0x56A0FC cmp [edi+0x10], 0; je` -- the branch that
        // reaches `UsualInputManager` is the zero one), so `toggle_selected_fire_mode` below would
        // now correctly refuse. Drop the leftover activity: this test is about the PRICE of a mode,
        // not about the input gate, which `a_second_order_mid_walk_is_ignored` covers on its own.
        scene.active_shot = None;
        let (weapon, _ammo) =
            GameScene::body_weapon(&scene.population_placements[shooter], &scene.item_tables)
                .expect("a body that fired holds a weapon");
        let aimed = shot::mp_cost(weapon, accuracy::FireMode::Aimed).expect("aimed always exists");
        let snapshot =
            shot::mp_cost(weapon, accuracy::FireMode::Snapshot).expect("snapshot always exists");
        let burst = shot::mp_cost(weapon, accuracy::FireMode::Autoshot);
        assert_ne!(
            aimed, snapshot,
            "the two prices must differ, or this test cannot tell the modes apart"
        );

        scene.selected = Some(shooter);
        assert_eq!(
            scene.population_placements[shooter].fire_mode,
            accuracy::FireMode::Aimed,
            "every body starts aimed"
        );
        assert_eq!(
            scene.toggle_selected_fire_mode(),
            Some((shooter, accuracy::FireMode::Snapshot))
        );
        let after_snapshot = match burst {
            Some(_) => Some((shooter, accuracy::FireMode::Autoshot)),
            None => Some((shooter, accuracy::FireMode::Aimed)),
        };
        assert_eq!(
            scene.toggle_selected_fire_mode(),
            after_snapshot,
            "a weapon whose `qty_in_auto_shot <= 1` has no burst and must be skipped, not offered"
        );
        // However long the cycle is, it comes back round to aimed.
        for _ in 0..3 {
            if scene.population_placements[shooter].fire_mode == accuracy::FireMode::Aimed {
                break;
            }
            scene.toggle_selected_fire_mode();
        }
        assert_eq!(
            scene.population_placements[shooter].fire_mode,
            accuracy::FireMode::Aimed
        );

        // And the price actually follows the field.
        let mut price_of = |mode: accuracy::FireMode| {
            scene.population_placements[shooter].fire_mode = mode;
            scene.population_placements[shooter].current_mp = Some(5000);
            let full = scene.population_placements[target].health;
            let (slot, _) = carried::armed_slot(
                &scene.population_placements[shooter].inventory,
                &scene.item_tables,
            )
            .unwrap_or((3, None));
            carried::set_rounds(
                &mut scene.population_placements[shooter].inventory,
                slot,
                100,
            );
            assert!(scene.fire_between(shooter, target));
            scene.population_placements[target].health = full;
            5000 - scene.population_placements[shooter]
                .current_mp
                .expect("a person has a pool")
        };
        assert_eq!(price_of(accuracy::FireMode::Aimed), aimed);
        assert_eq!(price_of(accuracy::FireMode::Snapshot), snapshot);
    }

    /// F3: a wound raises the body's stat penalty in the running game, and a medikit lowers it.
    ///
    /// The expected penalty is `sub_526B50`'s own `delta / 5` computed here from the health the
    /// scene actually lost, not read back out of [`crate::logic::treatment`], so a wiring that
    /// called `apply` with the WRONG SIGN (the confusion `after_health_change` exists to prevent)
    /// fails: it would floor every slot at zero instead.
    #[test]
    fn a_wound_raises_the_stat_penalty_and_a_medikit_lowers_it() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let count = scene.population_placements.len();
        let mut wounded = None;
        'search: for shooter in 0..count {
            for target in 0..count {
                if shooter == target || scene.population_placements[target].health.is_none() {
                    continue;
                }
                scene.population_placements[shooter].current_mp = Some(5000);
                scene.population_placements[target].health = scene.population_placements[target]
                    .health
                    .map(|health| health::Health::full(health.max));
                scene.population_placements[target].stat_penalties =
                    crate::logic::treatment::StatPenalties::default();
                let before = scene.population_placements[target]
                    .health
                    .expect("checked above")
                    .current;
                if scene.fire_between(shooter, target) {
                    // M13 (P1-16): the damage lands when the BULLET does, not when the trigger is
                    // pulled -- play the pull out before reading the pool.
                    scene.debug_finish_shot();
                    let after = scene.population_placements[target]
                        .health
                        .expect("checked above")
                        .current;
                    if after < before {
                        wounded = Some((target, before - after));
                        break 'search;
                    }
                }
            }
        }
        let (body, lost) =
            wounded.expect("h_house must offer at least one shot that actually connects");
        let expected_step = (lost / 5).max(1);
        assert_eq!(
            scene.population_placements[body].stat_penalties.slots(),
            &[expected_step; 5],
            "{lost} points lost must raise every one of the five slots by `delta / 5`"
        );

        // Now heal it, with a kit of KNOWN strength. Whichever body the search landed on may
        // already be carrying one (`specops_1` on h_house carries an `advanced_medikit`), so its
        // own kits are taken out first -- the expected numbers below are the shipped
        // `standart_medikit` row's and must not silently become some other row's.
        let existing: Vec<usize> = scene.population_placements[body]
            .inventory
            .iter_group(crate::logic::death::Group::Everything)
            .filter(|(_, item)| matches!(item, carried::Carried::Medikit { .. }))
            .map(|(slot, _)| slot)
            .collect();
        for slot in existing {
            scene.population_placements[body].inventory.take(slot);
        }
        assert_eq!(
            carried::medikit_slot(&scene.population_placements[body].inventory),
            None
        );
        let slot = scene.population_placements[body]
            .inventory
            .insert(
                crate::logic::death::Group::Backpack,
                carried::Carried::Medikit {
                    equipment: "standart_medikit".to_owned(),
                    charge: Some(24),
                },
            )
            .expect("the backpack grows rather than filling up");
        assert!(slot > 0);
        let hurt = scene.population_placements[body]
            .health
            .expect("checked above")
            .current;
        let done = scene
            .debug_use_medikit(body)
            .expect("`standart_medikit` is `basic_effect 6`, `charge 24` in the shipped table");
        assert_eq!(done.spent, 6, "the shipped row's own `basic_effect`");
        assert_eq!(
            done.remaining_charge, 18,
            "24 - 6, a POOL and not a use count"
        );
        assert_eq!(
            scene.population_placements[body]
                .health
                .expect("checked above")
                .current,
            hurt + done.restored
        );
        assert_eq!(
            carried::medikit_slot(&scene.population_placements[body].inventory),
            Some((slot, Some(18))),
            "the debited charge is written back into the item, not thrown away"
        );
        // Healing repairs the penalty through the same engine, so every slot fell.
        let after = *scene.population_placements[body].stat_penalties.slots();
        assert!(
            after.iter().all(|slot| *slot < expected_step) || expected_step == 0,
            "healing must LOWER the penalty ({expected_step} before, {after:?} after) -- a wiring \
             that passed the health delta through unflipped would raise it instead"
        );
    }

    // -----------------------------------------------------------------------
    // M11: the assault leaf's seams, against shipped data
    // -----------------------------------------------------------------------

    /// The shipped level this port's assault work is checked on. `prison` carries ten `assault`
    /// placements (`Scripts/Spawn/prison.txt` labels `p_a`/`a_a`/... against `ai.txt`), where
    /// `h_house` -- the file's usual corpus level -- carries none at all.
    const ASSAULT_LEVEL: &str = "prison";

    /// The class a body gets is decided by shipped data and reaches the AI through `sense`. Held
    /// against the bodies on the SAME level that are not assault, so a `sense` that answered `true`
    /// for everybody would fail here.
    #[test]
    fn shipped_assault_rows_reach_the_ai_as_the_assault_class() {
        let Some(scene) = real_level(ASSAULT_LEVEL) else {
            return;
        };
        let mut assault = 0_usize;
        let mut other = 0_usize;
        for body in 0..scene.population_placements.len() {
            let is_assault_row = matches!(
                scene.population_placements[body].behaviour,
                ai_table::Behaviour::Assault | ai_table::Behaviour::AssaultTech
            );
            assert_eq!(
                AiWorld::sense(&scene, body).assault,
                is_assault_row,
                "body {body} ({:?}) reached the AI as the wrong class",
                scene.population_placements[body].behaviour
            );
            if is_assault_row {
                assault += 1;
            } else {
                other += 1;
            }
        }
        assert!(
            assault > 0,
            "{ASSAULT_LEVEL} must carry assault placements, or this test measures nothing"
        );
        assert!(
            other > 0,
            "...and non-assault ones, or the equality above is trivially satisfiable"
        );

        // The level the rest of this file uses has none, which is why the check moved here.
        if let Some(h_house) = real_h_house() {
            assert!(
                (0..h_house.population_placements.len())
                    .all(|body| !AiWorld::sense(&h_house, body).assault),
                "h_house has no assault row -- a `sense` that said otherwise would be inventing"
            );
        }
    }

    // -----------------------------------------------------------------------
    // M12 (P1-14): the bots, the bus and the alarmist, against shipped data
    // -----------------------------------------------------------------------

    /// The shipped level the BOT and BUS half of P1-14 is checked on. `china_town` carries three
    /// `a_bot` rows, two `t_bot` and six `bus(...)`; `h_house` -- this file's usual corpus level --
    /// carries none of the five.
    const CIVIL_LEVEL: &str = "china_town";

    /// ...and the level the ALARMIST half is checked on: `cityhall` carries three `alarm` rows and
    /// `china_town` none.
    const ALARMIST_LEVEL: &str = "cityhall";

    /// P1-18: the levels whose shipped `Spawn/*.txt` carries an `r_bot` row -- measured with
    /// `grep -l r_bot`, which answers exactly these seven (`ai.txt` being the behaviour table
    /// itself, not a level). More than one because the first that LOADS is the one that matters and
    /// naming a single map would make this test hostage to that map's own loader debts.
    const REPAIR_BOT_LEVELS: &[&str] =
        &["factory", "service", "science", "radar", "sewer", "reactor"];

    /// ⭐ **P1-18: the repair bot fires.** The acceptance criterion of this task, on shipped data.
    ///
    /// Until this commit `bot_repair_shot` answered `false` for every body in the game, on the
    /// reading that a shot needs a target and `sub_5B71F0` has none this port could supply. The
    /// bytes say the opposite: `sub_5B71F0` builds its target descriptor from the SHOOTER's own
    /// entity id (`0x5b72f0 push esi`, `esi = [ebp+8]`), so the pull genuinely has no target and the
    /// missing piece was a TYPE ([`ShootTarget`]), not a subsystem.
    ///
    /// Three things are pinned, and each one would have been green on its own before:
    ///
    /// 1. the seam the node actually calls returns `true` and leaves a pull running;
    /// 2. that pull asks for the same clips a real shot does -- `Shoot`, then `ShootRecoil` per
    ///    round -- which is the only thing a player can SEE of it;
    /// 3. **nobody's health moves.** A point shot that quietly went through the body pipeline would
    ///    pass (1) and (2) and be a fabrication; this is the assertion that says it did not.
    #[test]
    fn a_shipped_repair_bot_really_fires_and_damages_nobody() {
        let mut found = None;
        for name in REPAIR_BOT_LEVELS {
            let Some(scene) = real_level(name) else {
                // No game directory at all -- the same silent skip every other real-data test takes.
                return;
            };
            if let Some(body) = (0..scene.population_placements.len()).find(|&body| {
                matches!(
                    scene.population_placements[body].behaviour,
                    ai_table::Behaviour::RepairBot
                )
            }) {
                found = Some((scene, body, *name));
                break;
            }
        }
        let (mut scene, body, level) = found.expect(
            "one of the shipped r_bot levels must place a repair bot, or this test measures nothing",
        );
        // `tech.txt`'s `repair_bot` row carries `weapons/hcyber` and `24,energy`, so `sub_4714D0`
        // has something to answer with. A row that did not would be a DATA answer, and saying so
        // beats a green test that proves nothing.
        assert!(
            GameScene::body_weapon(&scene.population_placements[body], &scene.item_tables)
                .is_some(),
            "{level}: the repair bot's own tech row must carry a weapon"
        );
        let before: Vec<Option<i32>> = scene
            .population_placements
            .iter()
            .map(|placement| placement.health.map(|health| health.current))
            .collect();
        scene.population_placements[body].current_mp = Some(500);

        assert!(
            AiWorld::bot_repair_shot(&mut scene, body),
            "{level}: body {body} is an r_bot with a weapon -- `sub_5B71F0` must take the shot"
        );
        assert!(
            scene.debug_shot_playing(),
            "a point shot is an activity like any other and must outlive its factory"
        );
        let played = scene.debug_finish_shot();
        assert!(!scene.debug_shot_playing(), "...and must finish");

        assert!(
            played.iter().all(|&(index, _)| index == body),
            "the repair bot animates itself and nobody else: {played:?}"
        );
        let actions: Vec<Action> = played.iter().map(|&(_, action)| action).collect();
        assert_eq!(
            actions.first(),
            Some(&Action::Shoot),
            "anim code 12 first, exactly as at a body: {actions:?}"
        );
        assert!(
            actions.contains(&Action::ShootRecoil),
            "anim code 13 -- the shot itself, once per round: {actions:?}"
        );

        let after: Vec<Option<i32>> = scene
            .population_placements
            .iter()
            .map(|placement| placement.health.map(|health| health.current))
            .collect();
        assert_eq!(
            before, after,
            "{level}: a point shot has no target entity and must take nobody's health"
        );

        // ...and the body really does reach the AI as the class whose node makes that call. Without
        // this the test would prove a seam nothing routes to.
        assert_eq!(
            AiWorld::sense(&scene, body).civilian,
            Some(ai_turn::CivilianBehaviour::Bot {
                kind: ai_bot::BotKind::Repair
            }),
            "{level}: body {body} must reach `BotNode` as an r_bot"
        );
    }

    /// ⭐ **P1-18, the wiring half: a repair bot fires ON ITS OWN, inside a real turn.**
    ///
    /// The test above drives the seam by hand. This one never mentions it: it plays whole civilian
    /// turns of the shipped `factory` through `ai_turn::AiSide` and `GameScene::tick`, exactly the
    /// two calls the running game makes, and watches for a pull whose target is a POINT.
    ///
    /// Two turns, because the machine needs them: an `r_bot` in `thinkSearching` draws a cell and
    /// enters `thinkAttack` in the SAME tick (`sub_59B880` writes `*(this + 1) = 1` in the "дошел до
    /// заданной точки" branch) but ends its turn there, so the first shot can only fall on the turn
    /// after. That is the engine's own shape, not a delay this port added.
    #[test]
    fn a_repair_bot_fires_at_a_point_inside_a_real_civilian_turn() {
        let Some(mut scene) = real_level("factory") else {
            return;
        };
        let bots: Vec<usize> = (0..scene.population_placements.len())
            .filter(|&body| {
                matches!(
                    scene.population_placements[body].behaviour,
                    ai_table::Behaviour::RepairBot
                )
            })
            .collect();
        assert!(
            !bots.is_empty(),
            "`factory` must carry r_bot rows, or this test measures nothing"
        );
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let frame = std::time::Duration::from_millis(16);
        let mut side = ai_turn::AiSide::new(
            i32::try_from(turn::Side::Civilian.code()).expect("a side code fits"),
        );
        let mut point_shots = 0_u32;
        for _ in 0..2 {
            for &body in &bots {
                scene.population_placements[body].current_mp = Some(500);
            }
            side.begin_turn();
            let mut frames = 0;
            loop {
                // `sub_5C3800` -- the same forced gate `a_real_civilian_turn_on_china_town_...`
                // opens, and for the same reason.
                scene.combat_mode = true;
                let ticked = AiWorld::in_combat(&scene)
                    .then(|| side.tick(&mut scene))
                    .expect("the gate was just forced open");
                if matches!(scene.debug_shot_target(), Some(ShootTarget::Point(_))) {
                    point_shots += 1;
                }
                scene.tick(frame, &mut ctx);
                frames += 1;
                if ticked.done {
                    break;
                }
                assert!(frames < 24000, "the side never played out");
            }
        }
        assert!(
            point_shots > 0,
            "no r_bot of `factory` fired in two whole turns -- `sub_5B71F0` is not wired"
        );
    }

    /// A shipped `a_bot`/`t_bot`/`r_bot`/`bus`/`alarmist` row must reach the AI as ITS OWN class.
    ///
    /// This is the check the whole task turns on: before P1-14 every one of these came through as
    /// `CivilianBehaviour::Still`, and no unit test of any machine could see it. Held against the
    /// bodies on the SAME level that are none of the five, so a `sense` that answered the same
    /// thing for everybody would fail here.
    #[test]
    fn shipped_bot_bus_and_alarmist_rows_reach_the_ai_as_their_own_classes() {
        let Some(scene) = real_level(CIVIL_LEVEL) else {
            return;
        };
        let mut seen = std::collections::BTreeMap::<&'static str, usize>::new();
        for body in 0..scene.population_placements.len() {
            let row = &scene.population_placements[body].behaviour;
            let expected = match row {
                ai_table::Behaviour::AdvertisingBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Advertising,
                }),
                ai_table::Behaviour::TradingBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Trading,
                }),
                ai_table::Behaviour::RepairBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Repair,
                }),
                ai_table::Behaviour::Bus(_) => Some(ai_turn::CivilianBehaviour::Bus),
                ai_table::Behaviour::Alarmist => Some(ai_turn::CivilianBehaviour::Alarmist),
                _ => None,
            };
            let got = AiWorld::sense(&scene, body).civilian;
            if let Some(expected) = expected {
                assert_eq!(got, Some(expected), "body {body} ({row:?})");
                let name = match expected {
                    ai_turn::CivilianBehaviour::Bot { kind } => kind.log_prefix(),
                    ai_turn::CivilianBehaviour::Bus => "bus",
                    _ => "alarmist",
                };
                *seen.entry(name).or_default() += 1;
            } else {
                assert_ne!(
                    got,
                    Some(ai_turn::CivilianBehaviour::Alarmist),
                    "body {body} ({row:?}) is not an alarmist row"
                );
                assert!(
                    !matches!(got, Some(ai_turn::CivilianBehaviour::Bot { .. })),
                    "body {body} ({row:?}) is not a bot row"
                );
            }
        }
        assert!(
            seen.get("|ABOT|").copied().unwrap_or(0) > 0
                && seen.get("|TBOT|").copied().unwrap_or(0) > 0
                && seen.get("bus").copied().unwrap_or(0) > 0,
            "{CIVIL_LEVEL} must carry these rows, or this test measures nothing: {seen:?}"
        );
    }

    /// `sub_59C6C0`'s only act, on a real body: the forced-shock byte, and what `panic.txt` makes
    /// of it. An alarmist that reached `PanicState::Normal` would mean the write never landed.
    #[test]
    fn a_shipped_alarmist_forces_itself_into_shock() {
        let Some(mut scene) = real_level(ALARMIST_LEVEL) else {
            return;
        };
        let Some(body) = (0..scene.population_placements.len()).find(|&body| {
            matches!(
                scene.population_placements[body].behaviour,
                ai_table::Behaviour::Alarmist
            )
        }) else {
            panic!("{ALARMIST_LEVEL} must carry an alarmist row");
        };
        assert_eq!(
            scene.population_placements[body].panic.state(),
            panic::PanicState::Normal,
            "nothing has forced it yet"
        );
        AiWorld::force_shock(&mut scene, body);
        assert_eq!(
            scene.population_placements[body].panic.state(),
            panic::PanicState::Shock,
            "`sub_5834E0`'s first branch: the flag answers shock without a roll"
        );
        assert_eq!(
            AiWorld::sense(&scene, body).mood,
            ai_turn::Mood::Frozen,
            "...and the turn sees it"
        );
    }

    /// A trading bot's zone is the disc `sub_5B47D0(home, 10)` on a real grid -- non-empty, centred
    /// on where the body stands, and NOT the whole map.
    #[test]
    fn a_shipped_trading_bot_gets_a_real_zone_around_where_it_stands() {
        let Some(scene) = real_level(CIVIL_LEVEL) else {
            return;
        };
        let Some(body) = (0..scene.population_placements.len()).find(|&body| {
            matches!(
                scene.population_placements[body].behaviour,
                ai_table::Behaviour::TradingBot
            )
        }) else {
            panic!("{CIVIL_LEVEL} must carry a t_bot row");
        };
        let home = AiWorld::bot_home_cell(&scene, body).expect("a placed body has a cell");
        assert_eq!(home, scene.population_placements[body].hex);
        let zone = ai_bot::BotZone {
            home,
            radius: ai_bot::TRADING_ZONE_RADIUS,
        };
        let cells = scene.bot_zone_cells(zone);
        assert!(!cells.is_empty(), "the disc must land on the grid");
        assert!(
            cells.contains(&home),
            "and must contain the cell it is centred on"
        );
        let total = scene.grid.as_ref().map_or(0, |g| g.width * g.height);
        assert!(
            cells.len() < total,
            "a radius-10 disc is not the whole map ({} of {total})",
            cells.len()
        );
        assert!(
            AiWorld::bot_target_in_zone(&scene, body, body, zone),
            "the bot itself stands inside its own zone"
        );
    }

    /// The closest thing to running the game by eye that a test can be: `china_town` -- three
    /// `a_bot`, two `t_bot` and six `bus(...)` placements -- given a whole civilian turn on the
    /// real scene, with the walks actually played out frame by frame.
    ///
    /// It asserts the two things the unit tests structurally cannot:
    ///
    /// * **the five new machines do not hang the game.** Every failure mode this task could have
    ///   had (a bot that queues a walk every frame for ever, a bus that never ends its turn, an
    ///   alarmist that holds the side open) shows up here as a side that never plays out;
    /// * **a bot actually moves.** Standing still is exactly what `CivilianBehaviour::Still`
    ///   produced before this task, so a green "did not hang" on its own would not tell the old
    ///   behaviour from the new one.
    ///
    /// ⚠️ `combat_mode` is forced on EVERY iteration, and that is not a cheat: `china_town` ships
    /// no player squad at all, so [`Self::recompute_combat_mode`] -- which runs again after every
    /// finished walk -- can only ever answer `false` there. Every AI class in this port is behind
    /// that gate (`sub_5C3800`, whose meaning is UNRESOLVED and whose polarity the port has
    /// committed to), so without the force this test would measure nothing at all. That it has to
    /// be forced is itself worth knowing.
    #[test]
    fn a_real_civilian_turn_on_china_town_walks_the_bots_and_ends() {
        let Some(mut scene) = real_level(CIVIL_LEVEL) else {
            return;
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        let frame = std::time::Duration::from_millis(16);

        // Where every bot stands before the turn, so its walk can be seen afterwards.
        let bots: Vec<(usize, usize)> = (0..scene.population_placements.len())
            .filter(|&body| {
                matches!(
                    scene.population_placements[body].behaviour,
                    ai_table::Behaviour::AdvertisingBot
                        | ai_table::Behaviour::TradingBot
                        | ai_table::Behaviour::RepairBot
                )
            })
            .map(|body| (body, scene.population_placements[body].hex))
            .collect();
        assert!(
            !bots.is_empty(),
            "{CIVIL_LEVEL} must carry bot rows, or this test measures nothing"
        );

        let mut side = ai_turn::AiSide::new(
            i32::try_from(turn::Side::Civilian.code()).expect("a side code fits"),
        );
        side.begin_turn();
        let mut frames = 0;
        loop {
            scene.combat_mode = true;
            let ticked = AiWorld::in_combat(&scene).then(|| side.tick(&mut scene));
            let ticked = ticked.expect("the gate was just forced open");
            // Let whatever was queued actually play, exactly as the driver does.
            scene.tick(frame, &mut ctx);
            frames += 1;
            assert!(
                !ticked.exhausted,
                "the civilian side stalled after {frames} frames, still holding {:?}",
                side.still_holding()
            );
            if ticked.done {
                break;
            }
            assert!(frames < 24000, "the side never played out");
        }

        let moved = bots
            .iter()
            .filter(|(body, hex)| scene.population_placements[*body].hex != *hex)
            .count();
        assert!(
            moved > 0,
            "no bot of {CIVIL_LEVEL} moved in a whole turn: {bots:?}"
        );
    }

    /// `sub_5A44A0` against a real level: a landing shot raises "в меня стреляли" on its target and
    /// on every body within `NEAR_MISS_RADIUS` of the impact, remembers the SHOOTER's cell, and
    /// never touches the shooter itself.
    #[test]
    fn a_landing_shot_raises_the_shot_at_flag_on_the_bodies_near_it() {
        let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
            return;
        };
        let shooter = 0_usize;
        let target = scene
            .population_placements
            .iter()
            .position(|placement| {
                turn::side_of_team(&placement.team)
                    != turn::side_of_team(&scene.population_placements[shooter].team)
            })
            .expect("a shipped level has more than one side");
        let impact = scene.population_placements[target].position;
        let shooter_hex = scene.population_placements[shooter].hex;

        scene.note_shot_landed(shooter, impact, Some(target));

        assert_eq!(
            scene.population_placements[target].shot_at_from,
            Some(shooter_hex),
            "the target notices whatever the distance, and remembers WHERE the shot came from"
        );
        assert_eq!(
            scene.population_placements[shooter].shot_at_from, None,
            "`sub_5B5450(owner) != a2` -- a body never reports itself"
        );
        for (index, placement) in scene.population_placements.iter().enumerate() {
            if index == shooter || index == target {
                continue;
            }
            let near = distance3(placement.position, impact) < NEAR_MISS_RADIUS;
            assert_eq!(
                placement.shot_at_from.is_some(),
                near,
                "body {index} at {:.2} units from the impact",
                distance3(placement.position, impact)
            );
        }
        // The radius is the engine's, and it is not "everybody": a shipped level is far wider than
        // five units, so somebody must have been left out.
        assert!(
            scene
                .population_placements
                .iter()
                .any(|placement| placement.shot_at_from.is_none()),
            "a 5.0-unit radius that caught the whole level would not be a radius"
        );
    }

    /// `sub_596A40` against a real level: spotting an enemy tells the ALLIES within `ALERT_RADIUS`
    /// and nobody else -- not the other side, and not the caller.
    #[test]
    fn spotting_an_enemy_reports_it_to_the_allies_within_the_alert_radius() {
        let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
            return;
        };
        // The body with the most same-side neighbours nearby, so the broadcast has an audience.
        let side_of = |scene: &GameScene, body: usize| {
            turn::side_of_team(&scene.population_placements[body].team)
        };
        let speaker = (0..scene.population_placements.len())
            .max_by_key(|&body| {
                scene
                    .population_placements
                    .iter()
                    .enumerate()
                    .filter(|&(index, placement)| {
                        index != body
                            && turn::side_of_team(&placement.team) == side_of(&scene, body)
                            && distance3(
                                placement.position,
                                scene.population_placements[body].position,
                            ) <= ALERT_RADIUS
                    })
                    .count()
            })
            .expect("a shipped level has bodies");
        let enemy = scene
            .population_placements
            .iter()
            .position(|placement| turn::side_of_team(&placement.team) != side_of(&scene, speaker))
            .expect("a shipped level has more than one side");
        let enemy_hex = scene.population_placements[enemy].hex;
        let origin = scene.population_placements[speaker].position;
        let speaker_side = side_of(&scene, speaker);

        scene.alert_allies(speaker, enemy);

        let mut told = 0_usize;
        for (index, placement) in scene.population_placements.iter().enumerate() {
            if index == speaker {
                assert_eq!(
                    placement.reported_enemy_at, None,
                    "`v10 != a2` -- the caller is skipped"
                );
                continue;
            }
            let expected = turn::side_of_team(&placement.team) == speaker_side
                && !placement.health.is_some_and(|health| health.is_dead())
                && distance3(placement.position, origin) <= ALERT_RADIUS;
            assert_eq!(
                placement.reported_enemy_at.is_some(),
                expected,
                "body {index} at {:.2} units, side {:?}",
                distance3(placement.position, origin),
                turn::side_of_team(&placement.team)
            );
            if expected {
                assert_eq!(placement.reported_enemy_at, Some(enemy_hex));
                told += 1;
            }
        }
        assert!(
            told > 0,
            "the broadcast must reach somebody, or it proves nothing"
        );
        // And it is a RADIUS, not a side-wide announcement.
        assert!(
            scene
                .population_placements
                .iter()
                .enumerate()
                .any(|(index, placement)| index != speaker
                    && turn::side_of_team(&placement.team) == speaker_side
                    && placement.reported_enemy_at.is_none()),
            "a 22.0-unit radius that reached every ally on a shipped level would not be a radius"
        );
    }

    /// The trigger seam is one-shot: `take_pursuit_trigger` hands the cell over and clears the flag,
    /// so one shot cannot restart the same chase on every later turn.
    #[test]
    fn a_pursuit_trigger_is_consumed_exactly_once() {
        let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
            return;
        };
        scene.population_placements[1].shot_at_from = Some(31);
        scene.population_placements[1].reported_enemy_at = Some(77);

        assert_eq!(
            AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt),
            Some(31)
        );
        assert_eq!(
            AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt),
            None,
            "the flag is cleared on the way out (`*(this+68) = 0`)"
        );
        // The other trigger is a DIFFERENT field and must survive the first one being taken.
        assert_eq!(
            AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported),
            Some(77)
        );
        assert_eq!(
            AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported),
            None
        );
    }

    // -----------------------------------------------------------------------------------------
    // P0-8 -- audit `docs/audit/recon-rotate-billing.md`: turning on the spot is BILLED.
    //
    // `movepoints::turn_cost` (`sub_527830`) had no caller outside its own tests until 2026-08-08,
    // so an AI body could swing round all turn for free. The first two tests below are the ones
    // that matter: they prove movement points actually leave a real body on a shipped level.
    // -----------------------------------------------------------------------------------------

    /// A rotation with the billing bit set (both of this port's masks have it) prices itself with
    /// [`movepoints::turn_cost`] and takes exactly that many points off the body -- not more, and
    /// not the zero it took before P0-8.
    ///
    /// The expected number is not a literal: it is `turn_cost` re-run against the level's own
    /// `unit_inv.txt` and the angle `start_sweep_leg` actually chose, so the test says "the game
    /// bills the formula", not "the game bills 3".
    #[test]
    fn a_sweep_leg_bills_the_body_exactly_turn_costs_movement_points() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let unit_inv = scene
            .unit_inv
            .expect("h_house must resolve unit_inv.txt, or there is no threshold to bill against");
        // `sub_5C3800`: out of combat nothing is deducted at all, so the gate has to be open for
        // this test to be able to observe anything.
        scene.debug_pin_combat_mode(Some(true));
        let body = scene
            .population_placements
            .iter()
            .position(|placement| placement.current_mp.is_some())
            .expect("h_house must place at least one body this port keeps an MP balance for");
        scene.population_placements[body].facing_degrees = 0.0;
        scene.population_placements[body].current_mp = Some(50);
        let before = scene.population_placements[body]
            .current_mp
            .expect("just set");

        assert!(
            scene.start_sweep_leg(body, 0),
            "the sweep leg must be queued"
        );
        let rotation = scene
            .active_rotation
            .as_ref()
            .expect("start_sweep_leg queues the activity");
        let expected = i32::try_from(movepoints::turn_cost(
            0.0,
            rotation.target_facing,
            &unit_inv,
        ))
        .expect("a turn price fits an i32");
        assert!(
            expected > 0,
            "a 120-degree sweep leg must cost something, or this test cannot tell billing from \
             the old free turn"
        );
        assert_eq!(
            rotation.mp_reserve, expected,
            "`sub_5BC980`'s +0x2C is the price snapshot taken at construction"
        );
        assert!(
            rotation.billing_enabled,
            "MASK_ROTATE_SWEEP carries bit 0, so a look-round leg is a billed turn"
        );

        let mut ticks = 0;
        while scene.active_rotation.is_some() {
            scene.advance_active_rotation(1.0 / 60.0);
            ticks += 1;
            assert!(ticks < 10_000, "the turn must finish, not spin forever");
        }

        let after = scene.population_placements[body]
            .current_mp
            .expect("the balance is not removed by a turn");
        assert_eq!(
            before - after,
            expected,
            "a completed turn must cost exactly `turn_cost` -- one point per threshold crossing \
             plus the flush of whatever is left of the reserve (`sub_5BCB50` with a negated \
             argument, which ADDS, so a negative argument charges)"
        );
    }

    /// ...and the points leave DURING the swing, not all at once when it lands.
    ///
    /// This is the half the closed formula alone would not give: `sub_5BCBC0` bills one point per
    /// crossing of `+0x24` precisely so a player watches the counter drop while the body turns.
    #[test]
    fn a_turn_bills_while_the_body_swings_not_only_when_it_lands() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        scene.debug_pin_combat_mode(Some(true));
        let body = scene
            .population_placements
            .iter()
            .position(|placement| placement.current_mp.is_some())
            .expect("h_house must place at least one body this port keeps an MP balance for");
        scene.population_placements[body].facing_degrees = 0.0;
        scene.population_placements[body].current_mp = Some(50);
        let before = scene.population_placements[body]
            .current_mp
            .expect("just set");

        assert!(scene.start_sweep_leg(body, 0));
        let mut billed_mid_turn = false;
        let mut ticks = 0;
        while scene.active_rotation.is_some() {
            scene.advance_active_rotation(1.0 / 60.0);
            ticks += 1;
            assert!(ticks < 10_000, "the turn must finish, not spin forever");
            if scene.active_rotation.is_some()
                && scene.population_placements[body].current_mp < Some(before)
            {
                billed_mid_turn = true;
            }
        }
        assert!(
            billed_mid_turn,
            "every point was taken on the landing tick -- the per-crossing deduction of \
             `sub_5BCBC0` step 5 is not running"
        );
    }

    /// The AIM turn is priced by the same seam as a sweep leg -- `sub_5AE170` is one function and
    /// both `think*` callers go through it, so [`GameScene::queue_rotation`] is exercised on the
    /// [`activity::MASK_ROTATE_AIM`] mask too rather than only on the sweep's.
    ///
    /// A half turn, so the price is the shipped threshold's maximum (`pi / (pi/4)` = 4 MP) and a
    /// wrong threshold could not hide behind a coincidence.
    #[test]
    fn the_aim_turn_is_priced_by_the_same_seam_as_a_sweep_leg() {
        let Some(mut scene) = real_h_house() else {
            return;
        };
        let unit_inv = scene.unit_inv.expect("h_house must resolve unit_inv.txt");
        let body = scene
            .population_placements
            .iter()
            .position(|placement| placement.current_mp.is_some())
            .expect("h_house must place at least one body this port keeps an MP balance for");
        scene.population_placements[body].facing_degrees = 0.0;

        assert!(scene.queue_rotation(body, std::f32::consts::PI, activity::MASK_ROTATE_AIM));

        let rotation = scene.active_rotation.as_ref().expect("queued");
        assert!(rotation.billing_enabled, "MASK_ROTATE_AIM carries bit 0");
        assert_eq!(
            rotation.mp_reserve,
            i32::try_from(movepoints::turn_cost(0.0, std::f32::consts::PI, &unit_inv))
                .expect("a turn price fits an i32")
        );
        assert_eq!(
            rotation.mp_reserve, 4,
            "a 180-degree turn at the shipped 45-degree threshold is the 4 MP maximum"
        );
    }

    /// A rotation the caller did NOT set bit `0` for is free, including its landing flush
    /// (`+0x30` locks both halves in the original).
    ///
    /// No shipped caller does this today -- both port masks carry the bit -- so the field is
    /// exercised here rather than left as an untested branch.
    #[test]
    fn a_rotation_without_the_billing_bit_costs_nothing_at_all() {
        let mut rotation = billing_fixture(4, true);
        rotation.billing_enabled = false;
        assert_eq!(rotation.bill(std::f32::consts::PI, true), 0);
        assert_eq!(
            rotation.mp_reserve, 4,
            "the reserve is not even drained when billing is off"
        );
    }

    /// One crossing bills exactly ONE point, however far past the threshold the tick swung --
    /// `sub_5BCBC0` step 5 is an `if`, not a loop.
    #[test]
    fn one_threshold_crossing_bills_exactly_one_point() {
        let mut rotation = billing_fixture(4, true);
        // Two thresholds' worth of swing in a single tick.
        assert_eq!(rotation.bill(std::f32::consts::FRAC_PI_2, false), 1);
        assert_eq!(rotation.mp_reserve, 3);
        assert_eq!(
            rotation.billing_mark,
            std::f32::consts::FRAC_PI_2,
            "the mark moves to where the body actually is, not to mark + threshold"
        );
    }

    /// ...and the excess is not lost: the landing tick flushes the rest of the reserve, so even a
    /// turn that completes in ONE coarse tick costs the full `turn_cost`.
    ///
    /// This is the exact claim the previous audit session got backwards ("a big jump loses the
    /// excess for free"), which is why it has a test of its own.
    #[test]
    fn a_single_coarse_tick_still_bills_the_whole_reserve() {
        let mut rotation = billing_fixture(4, true);
        assert_eq!(rotation.bill(std::f32::consts::PI, true), 4);
        assert_eq!(rotation.mp_reserve, 0);
    }

    /// A body that turns without a `unit_inv.txt` has no threshold to cross, and is billed nothing
    /// rather than billed an invented price.
    #[test]
    fn a_rotation_without_a_threshold_is_free() {
        let mut rotation = billing_fixture(4, true);
        rotation.billing_threshold = 0.0;
        assert_eq!(rotation.bill(std::f32::consts::PI, true), 0);
    }

    /// An [`ActiveRotation`] with nothing but its billing state filled in -- the four tests above
    /// drive [`ActiveRotation::bill`] directly, which needs no body and no level.
    fn billing_fixture(mp_reserve: i32, billing_enabled: bool) -> ActiveRotation {
        ActiveRotation {
            index: 0,
            target_facing: std::f32::consts::PI,
            camera_follows: false,
            mp_reserve,
            billing_mark: 0.0,
            // The shipped `unit_inv.txt`'s own threshold: `turn_angle_for_1mp = 90` folded through
            // `pi/360`, i.e. 45 degrees (`UnitInv::turn_threshold_radians`).
            billing_threshold: std::f32::consts::FRAC_PI_4,
            billing_enabled,
        }
    }
}
