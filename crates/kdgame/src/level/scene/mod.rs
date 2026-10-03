//! CPU-first level loading and the direct-wgpu game scene.

use super::assets::{AssetError, DecodedTexture};
use super::basis::{BasisFace, BasisGeometry};
use super::camera::{engine_matrix3_to_glam, Camera, CameraInput, CameraPose};
use super::document::{LevelDocument, LevelError};
use super::effect_table::EffectTable;
use super::effects;
use super::gpu::{
    camera_clearance_geometry, draw_raw_triangles, gameplay_trace_geometry, vision_trace_geometry,
    CharacterKindInput, CharacterKindMaterialInput, Floor, FloorVisibility, GpuError, GpuLevel,
    GpuVertex, GridLayerMaterial, GridMaterials, HaloMaterial, ParticleMaterial,
    PlacedCharacterInstance, PlacedParticles, PreparedDraw, PreparedLevel, ShadowMaterial,
    StageInput, StageTextureInput,
};
use super::grid_pass::{ContourStroke, GridOverlayLayers};
use super::halo::{HaloCollection, HaloInstance};
use super::keyanim::KeyTracks;
use super::load_progress::{LoadStage, LogicStage};
use super::particles::ParticleSystem;
use super::shader::{
    BlendMode, MaterialState, RenderStage, ShaderDef, ShaderError, ShaderFile, StageTexture, TcGen,
};
use super::skin_pass::StancePools;
use super::skybox;
use super::sounds::LevelSounds;
use super::trace::{LevelTrace, LevelTraceError};
use super::visibility_cone;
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
use crate::logic::camera_take::EntityTake;
use crate::logic::carried;
use crate::logic::carrier;
use crate::logic::cursor_manager;
use crate::logic::cursor_manager::{CursorManager, CursorTarget, EntityTarget, TargetSide};
use crate::logic::cursors::CursorKind;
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
use crate::logic::inventory;
use crate::logic::item_sets::ItemSets;
use crate::logic::items::ItemTables;
use crate::logic::levels::LevelTable;
use crate::logic::loadout;
use crate::logic::movement;
use crate::logic::movepoints;
use crate::logic::objects;
use crate::logic::observers::{self, EntityEvent, EventArg, ManagerEvent, ObserverId};
use crate::logic::panic;
use crate::logic::path::PassField;
use crate::logic::people::{PeopleTables, TechDamage, TechInfo};
use crate::logic::pick::{self, BodyCandidate, Pick};
use crate::logic::registry;
use crate::logic::rng::Lehmer;
use crate::logic::saves;
use crate::logic::shoot_activity::{self, ShootOrder, ShootTarget};
use crate::logic::shot;
use crate::logic::sound;
use crate::logic::spawn::{load_spawn_table, Section};
use crate::logic::spawn_runtime::{
    self, phase_matches, populate_into_with_difficulty, spawn_by_sys_id, Difficulty, Occupancy,
    PlacedCharacter,
};
use crate::logic::squad::{self, Squad};
use crate::logic::str_res;
use crate::logic::throw_activity::{self, ThrowOrder};
use crate::logic::transitions::{self, resolve_exit, CrossingPoints, ExitOutcome};
use crate::logic::turn;
use crate::logic::turn_ring::{self, TurnEvent, TurnRing};
use crate::logic::unit_inv;
use crate::logic::vision;
use crate::logic::world_trace::WorldTrace;
use crate::model::pose::Clip;
use crate::model::skel::Skel;
use crate::model::skin_mesh::{
    clip_logical_path, skin_logical_path, vehicle_clip_logical_path, vehicle_skin_logical_path,
    SkinMesh,
};
use crate::model::skn2::Skin;
use crate::model::species::{Action, Species, Stance, VehicleAnim, WeaponClass};
use crate::shell::scenes::{FilmClip, FilmScene, MenuScene};
use crate::shell::Assets;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use skin_ui::raster::Canvas;
use skin_ui::scene::{
    CursorMode, GpuFrame, GpuScene, Presenter, Scene, SceneCmd, SceneCtx, SceneNode,
    UiElementState, UiEvent, UiMouseButton, UiWheelDelta,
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

mod accessors;
mod ai;
mod ai_bridge;
mod ai_world;
mod audio;
mod bodies;
mod camera;
mod cheats;
mod combat;
mod debug;
mod gpu_scene;
mod grid_overlay;
mod input;
mod level_exit;
mod load;
mod script_world;
mod settings;
mod snapshot;
mod tactical;
#[cfg(test)]
mod tests;
mod ui;
mod world;

use self::ai_world::*;
pub use self::audio::*;
use self::cheats::*;
use self::combat::*;
use self::gpu_scene::*;
use self::grid_overlay::*;
use self::input::*;
pub use self::level_exit::*;
pub use self::load::*;
use self::settings::*;
pub use self::snapshot::*;
pub use self::tactical::*;
pub use self::ui::*;
pub use self::world::*;

/// **`R8`: смерть сцены возвращает реестр держателю** ([`super::entities::absorb`]) — если он
/// ещё при ней. Сдавший наследство (`super::entities::stow`, флаг [`GameScene::
/// entities_lent_out`]) уносит пустую заглушку, и держатель не перебивается: там уже лежит
/// реестр карты назначения.
impl Drop for GameScene {
    fn drop(&mut self) {
        if !self.entities_lent_out {
            super::entities::absorb(&mut self.entities);
        }
        self.entities_lent_out = true;
    }
}

/// Static-level inspection scene. Loading is CPU-only; [`GpuLevel`] is created only by `render`.
pub struct GameScene {
    assets: Rc<Assets>,
    /// The settings this scene was loaded with, carried on `self` (the same reason `assets` is)
    /// so a mid-session level transition ([`Self::go_through_exit`], through [`Self::load_arriving`])
    /// and a return to the main menu on a load error both reuse the EXACT values this scene loaded
    /// with, rather than each re-reading `system.cfg` off disk. The original fills its own settings
    /// registry once at process start and never again -- see [`crate::core::config`]'s own module
    /// doc; this field is that registry's lifetime translated onto a value handed down instead of a
    /// global.
    system_config: SystemConfig,
    level_name: String,
    prepared: PreparedLevel,
    /// The level's static geometry as a CPU-walkable triangle trace ([`gameplay_trace_geometry`]),
    /// built ONCE at load time (CPU-only, no GPU device needed -- unlike [`Self::gpu`]'s own
    /// `occlusion_geometry`-derived halo trace, which only exists once a render actually happens)
    /// and shared by [`Self::update_cursor_pick`] ([`pick::pick_ray_world`]) and the line-of-fire
    /// checks -- see `crate::logic::world_trace`'s own module doc for why one primitive backs
    /// M5.4's cursor pick and the shot path's segment checks. Deliberately its OWN
    /// [`WorldTrace`], not [`GpuLevel`]'s halo occlusion geometry -- see
    /// [`gameplay_trace_geometry`]'s own doc for why the two must not be shared. **Line of
    /// sight is NOT on this trace any more**: the vision query's face rule is a
    /// different mask, see [`Self::vision_world_trace`].
    world_trace: WorldTrace,
    /// The vision line-of-sight trace ([`vision_trace_geometry`]) -- the vision
    /// query's own face rule ([ДИЗ sub_581CA0] mask `1`, [ДИЗ sub_425B50]: a face blocks
    /// unless its flag byte has bit 0) keeps the upper-floor/roof-cap and transparent/
    /// `nonsolid` faces that [`Self::world_trace`]'s halo/cursor-mask rule drops, so the two
    /// cannot share one trace. Built at the same moment and from the same `assembly.prepared`
    /// as [`Self::world_trace`]. Consumers: [`Self::visible_targets`], [`Self::walk_eye_sees`],
    /// [`Self::walk_eye_trace_sees`].
    vision_world_trace: WorldTrace,
    /// KDR-107-двери: грани анимируемых деталей в СЫРОМ кадре, по одному [`WorldTrace`] на
    /// дроу, вектор параллелен [`Self::anim_parts`] (а внутри — [`AnimatedPart::draws`]).
    /// Живая половина трейса видимости: статичное октодерево оригинала дверей не содержит
    /// ([ДИЗ sub_427D40]), их обходит объектный проход по живой матрице `+595`/`+611`.
    /// Сборка — рядом с [`Self::anim_parts`], из того же `assembly.prepared`.
    door_vision: Box<[Box<[WorldTrace]>]>,
    /// L7-в: the SEPARATE, wider trace the camera's focus search measures clearance against
    /// ([`camera_clearance_geometry`], the original's tracer mask `4`). Not a share of
    /// [`Self::world_trace`] because the two masks genuinely differ -- `4` skips only the roof cap,
    /// the cursor's `103` and the halo's `23` skip four more flag bits each.
    camera_trace: WorldTrace,
    camera: Camera,
    pressed: PressedKeys,
    captured: bool,
    gpu: Option<GpuLevel>,
    gpu_error: Option<String>,
    load_trace: LevelTrace,
    /// Which floors render, cycled by `KeyF`. Defaults to every floor visible.
    floor_visibility: FloorVisibility,
    /// The level's own animation clock, in seconds (recon `ANIMATION-AND-COLOR.md`'s
    /// `dword_70D960` -- a monotonically increasing wall-clock accumulator). Advanced by real
    /// elapsed time in `tick`; [`Self::set_clock_seconds`] lets a test/capture pin it to an exact
    /// value instead, so animation stays deterministic wherever determinism is required.
    clock_seconds: f32,
    /// Детектор пары кликов ≙ `CMouse` оригинала
    /// ([`crate::level::double_click`], спека
    /// `docs/superpowers/specs/2026-09-04-kdr68-icon-click-single-vs-double.md`).
    /// Обновляется на каждое нажатие левой тактической ветки ввода, до разбора, куда клик
    /// пришёл: у оригинала пара живёт на МЫШИ, а не на виджете, и код `8` получает тот
    /// виджет, под которым курсор оказался на втором нажатии.
    double_click: crate::level::double_click::DoubleClick,
    /// `system.video.gamma`, already clamped (`VideoConfig::gamma`) -- the present/blit pass's
    /// whole-frame tone-curve exponent (recon `LIGHTING-AND-GAMMA.md` Q2). Read once at load time,
    /// the same way `lightmaps_enabled` above is; [`Self::set_gamma`] lets a capture/test override
    /// it, matching the pattern [`Self::set_clock_seconds`] already established.
    gamma: f32,
    /// `-phase N` (`LaunchOptions::phase`). this now DOES drive behaviour -- it selects which
    /// phase-tagged `Scripts/Spawn/<level>.txt` entries join the level-load population (see
    /// [`load_population`]) -- but the stored value itself is unchanged from M3: `None` when no
    /// `-phase` flag was given (population then defaults to phase `0`, see [`load_population`]'s
    /// call site), `Some(n)` otherwise.
    campaign_phase: Option<u32>,
    /// C4: the level the script asked for with `level(X)`, waiting for the END of the frame.
    ///
    /// ≙ nothing of the original as a FIELD: there `sub_523B10` hands the name to the screen manager
    /// (`dword_70D3F4`) and the manager changes the level between frames. This port has no screen
    /// manager; a scene replaces itself by returning [`SceneCmd::Switch`] out of its own `tick`, and
    /// `tick` is exactly where the act queue is running when the act asks. So the name is parked
    /// here and acted on a few lines later, in [`GpuScene::tick`]'s tail — contract §6.
    ///
    /// ⛔ Handling it inside [`Self::pump_campaign`] is not merely awkward, it is impossible: the
    /// campaign is borrowed for the duration of that call and this very scene is the world it is
    /// running against.
    pending_level_change: Option<String>,
    /// Сюжетный ролик, поднятый `movie()` ([`ScriptWorld::play_movie`]), —
    /// настоящий полноэкранный проигрыватель ([`FilmScene::overlay`]) ПОВЕРХ живого уровня.
    ///
    /// ≙ вложенный цикл проигрывателя `sub_46BCE0`, который `PoL::MovieAct` (`0x630350`)
    /// крутит ВНУТРИ своего start-вызова: пока он идёт, кадровой функции уровня нет вовсе —
    /// ни ввода, ни камеры, ни логики хода, ни кольца, ни насоса очереди актов (сам акт
    /// держится вопросом [`ScriptWorld::movie_playing`]). По выходе из цикла управление
    /// продолжается тем же актом ТОГО ЖЕ мира — поэтому это оверлей на той же сцене, а не
    /// переключение: пересборка уровня сбросила бы живое состояние (трупы, двери, спавн),
    /// которого у оригинала после плёнки не бывает.
    ///
    /// ⛔ Поднимается ИЗНУТРИ [`Self::pump_campaign`] — то есть из собственного тика, где
    /// сцене нельзя заменить саму себя (contract §6) — и потому живёт полем, а не
    /// [`SceneCmd::Switch`]. Кадр фильма рендерится в [`GpuScene::render`] поверх занавеса,
    /// ввод разбирает сам [`FilmScene`] (политика TD-V01), дорожка — `.ogg` ролика
    /// тема уровня на время плёнки заглушена ([`MusicDirector::film_cut_theme`]).
    movie: Option<FilmScene>,
    /// п.28 аудита (docs/archive/audit/2026-09-28-port-vs-original-audit.md §A5): защёлка
    /// зазора «разговор -> окно реплики». У оригинала реплика модальна — `SayAct` крутит
    /// вложенный цикл (`sub_550FB0`/`sub_4AF750`), форма игрока не тикает, и второго
    /// `on_talk` физически не бывает. Порт качает очередь актов кадрами, и между «talk()
    /// поставил акты» и «окно реплики открылось» проваливался второй тактический Use-клик.
    /// Защёлка ставится ТОЛЬКО в [`Self::finish_use_approach`] (клик-разговор — случай
    /// аудита) и снимается в [`Self::pump_campaign`] на опустевшей очереди: ЧУЖИЕ акты
    /// (`wait`/`walk` катсцен без разговора) ввод не запирают — у оригинала нет такого
    /// гейта, и приёмка `logic_headless_walk` кликает именно в такой зазор.
    talk_hold: bool,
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
    /// Every body [`load_population`] placed this load, reduced to just `hex`/`team`/
    /// `section` ([`PopulationPlacement`]) -- a SLIM projection rather than the single
    /// `Option<usize>` (one squad member's anchor hex) an earlier revision of this field carried,
    /// because M5.4 (click-to-select any body, not just "the" squad anchor) needs to look up an
    /// arbitrary placement by hex, and `PlacedCharacterInstance` itself keeps neither `hex` nor
    /// `team` (`level/gpu.rs`'s own doc on that type) -- so if this module doesn't retain the
    /// mapping here, at population-build time, nothing else in the loaded scene can recover it
    /// later. [`Self::squad_anchor_hex`] is the M5.3 debug overlay's own narrow read of this list;
    /// a future selection feature reads the same list by a different rule instead of `load_population`
    /// growing a second bespoke return field for it.
    ///
    /// **`R4a1`: адресуется НОМЕРОМ СУЩНОСТИ, а не позицией в списке.** `[ДИЗ 0x516E90..0x516F38]`
    /// у оригинала тело живёт в слоте реестра, и `mov [ecx+4], eax` кладёт номер слота внутрь самой
    /// сущности: второго адреса у тела нет вовсе.
    ///
    /// **`R4a2`: и самого списка тел больше нет — тело ЛЕЖИТ В ЗАПИСИ** ([`Body`],
    /// [`Self::entities`]). Дверь прежняя: [`Self::body`], [`Self::body_mut`], [`Self::try_body`],
    /// [`Self::try_body_mut`], [`Self::bodies`].
    ///
    /// `R3`: **общий список сущностей** — то, чем у движка адресуется всё живое на карте.
    ///
    /// `[ДИЗ 0x516550]` у оригинала это один статический массив на 256 слотов (`0x70F648`), где
    /// индекс слота ЕСТЬ номер сущности, и живёт он до конца процесса. **`R8`: теперь и у
    /// порта** — хранит его [`super::entities`] (держатель на весь запуск, там протокол аренды),
    /// а сцена держит его в аренду на время своей жизни: конструктор берёт ([`super::entities::
    /// lease`]), уход с карты сдаёт ([`super::entities::stow`]), смерть возвращает
    /// ([`std::ops::Drop`] сцены → [`super::entities::absorb`]). Через смену карты реестр
    /// переживает команда `0x04` — теми же записями и с теми же номерами слотов; сносят чужих на
    /// заходе [`level_enter_sweep`] и стёрка новой игры, оба места стоят в конструкторе.
    ///
    /// **`R4a2`: нагрузка записи ЕСТЬ тело целиком.** `[ДИЗ 0x516F38: mov [edx+eax*4], ecx]` —
    /// в слоте у оригинала лежит сам объект. До этой задачи нагрузка была пуста, а тело лежало
    /// рядом, в четырёх хранилищах с ключом-номером; расхождение «слот занят, а тела нет» держалось
    /// на договорённости и один раз уже случилось (`disappear`). Теперь оно невыразимо по типу.
    ///
    /// Пишут реестр три места, и все три отвечают местам оригинала: [`load_population`] (проход
    /// расстановки, `sub_549BC0`), [`Self::script_spawn`] (`spawnz`, слот 12 `sub_54B490`) и
    /// `ScriptWorld::disappear` (`PoL::DisappearAct`, чей `sub_5C6960` и зовёт удаление из
    /// реестра, `sub_51F590`).
    entities: registry::Registry<Body>,
    /// **`R8`: сцена сдала реестр в держатель (`super::entities::stow`) и ждёт приёмника.**
    ///
    /// Между сдачей и приёмником (или [`Self::entities_give_back`] при неудачной перезагрузке)
    /// поле [`Self::entities`] — пустая заглушка, и любой читатель тел увидел бы пустую карту.
    /// Флаг существует, чтобы `Drop` сцены НЕ возвращал заглушку в держатель поверх чужого
    /// ([`super::entities::absorb`] и так защищён, но флаг делает намерение явным), а вызовы
    /// дверей тела в этом окне оставались бы честным отказом, а не тихой пустотой. В живой игре
    /// это окно не читается: бойцы сняты в `carried_squad` ДО сдачи, а после загрузки сцена
    /// заменяется целиком.
    entities_lent_out: bool,
    /// **`R5.6`: обход реестра, ПЕРЕЖИВАЮЩИЙ КАДР** — пятёрка итератора `HumanPlayer`.
    ///
    /// `[ДИЗ 0x557576]` `sub_557510` (слот 1 второй таблицы `HumanPlayer`, приём «начался ход»)
    /// копирует пятёрку `sub_5205F0(0x700, моя команда, 0x3B0000)` В ПОЛЯ ОБЪЕКТА — `lea ecx,
    /// [edi+4]` при `edi = объект+8`, то есть по абсолютным смещениям `+0x0C … +0x1C`; а
    /// `[ДИЗ 0x5570C9]` тик кадра `sub_557090` двигает её оттуда же: `lea ecx,[edi+0xC]; call
    /// 0x513af0` при `edi = объект+0`, сверяясь с концом парой `[edi+0x18]`/`[edi+0x1C]`.
    ///
    /// ⇒ **ход игрока у движка — это обход реестра, растянутый по кадрам.** Ровно ради этого
    /// [`registry::Cursor`] сделан значением (`Copy`), а не заимствующим `Iterator`: заимствуй он
    /// реестр, полем он бы не стал.
    ///
    /// ⛔ **«Одна запись за кадр» — НЕВЕРНО, и порт, зашивший это, разошёлся бы.**
    /// `[ДИЗ 0x5570FF]` и `[ДИЗ 0x557133]` — оба хвоста тела прыгают обратно на вершину цикла
    /// `0x5570A0`. Кадр кончается только по одному из двух условий вершины: обход упёрся в конец
    /// (`0x5570BE`) либо `sub_5AD010()` ответил «занято» (`0x5570C7`). То есть за кадр проходит
    /// столько записей, сколько подряд НЕ породили длящегося действия. Разбор —
    ///
    /// ⚠️ **Правило перенесено, а условие остановки у порта ВЫРОЖДЕНО.** Длящихся реакций паники
    /// у порта нет ни одной ([`crate::logic::panic::PanicPlayer::busy`] — свой док: `Mood`
    /// разрешает состояние в один акт в том же кадре), поэтому «занято» не отвечает никогда и
    /// обход всякий раз укладывается в один кадр. Это разные вещи, и путать их нельзя: зашей
    /// порт «ровно одну запись за кадр» — и он разошёлся бы на сущностях без обработчика, которых
    /// оригинал проскакивает в том же кадре. Свойство «переживает кадр» держится устройством
    /// (курсор — поле, шаг — цикл с проверкой занятости), а не обещанием: появится реакция —
    /// обход растянется сам.
    ///
    /// Между ходами и до первого хода здесь стоит [`registry::Cursor::end`] — «обходить нечего».
    player_turn_walk: registry::Cursor,
    /// `(entity number, that stance's pools)` waiting for the next [`Self::render`] to hand
    /// to [`GpuLevel::set_character_stance_pools_override`] -- the same
    /// "the scene decides, `render` is the only thing holding a `&mut GpuLevel`" shape
    /// [`Self::just_stopped_movement`] already uses for a one-shot action push. A `Vec` rather than
    /// an `Option` purely because nothing structurally limits a frame to one stance change (a
    /// future AI/script caller could do several), unlike `active_movement`, which really is one
    /// body at a time.
    pending_stance_pools: Vec<(usize, StancePools)>,
    /// The level's own `Scripts/pol/unit_inv.txt` constants, kept because a gait change has to
    /// REPRICE a body's hex on the spot (`sub_583730`, which is `sub_57EA80`'s formula re-run) and
    /// [`crate::logic::movepoints::mp_per_hex`] needs the file's factors to do that. The only two
    /// inputs that formula takes are a dexterity (already on
    /// [`crate::logic::movepoints::CharacterMovement`]) and these constants, so nothing else of the
    /// table set this scene throws away after [`load_population`] has to be kept alive alongside it.
    /// `None` exactly when every placement's `movement` is `None` (`PopulationAssembly::unit_inv`).
    unit_inv: Option<unit_inv::UnitInv>,
    /// **Липкий бит ЗОН ВИДИМОСТИ (белые контуры обзора), НЕ сетка.** ≙ бит 2 слова
    /// `GameForm+40`: кнопка панели 9 его переключает ([ДИЗ] `sub_56B670` `0x56B670`:
    /// `*(this+10) ^= 2`, затем `sub_466610(widgets, 9, бит)` — нажатое состояние кнопки), а
    /// пролог `sub_56A420` складывает его по ИЛИ с удержанием `L` и КАЖДЫЙ кадр пишет
    /// `sub_547CC0(0, …)` — флаг `ParadiseWorld+617`
    /// (`docs/audit/kdr95-grid-vs-visibility-zones.md` §2–3).
    ///
    /// Конусы перенесены — итоговый гейт читает
    /// [`Self::visibility_zones_on`], геометрию строит [`Self::visibility_cone_contours`]
    /// (слот 22 `sub_443FA0`, белый контур `purewhite`). От сетки тактических меток бит
    /// отделён: у той ни клавиши, ни выключателя нет вообще, она рисуется всегда
    /// ([ДИЗ] `docs/audit/recon-tactical-markers.md` §3, §6).
    visibility_zones_sticky: bool,
    /// `game.mark_path` (`sub_522910` index 0) — the route of the body that is WALKING, `path_grid`.
    ///
    /// ⛔ This doc used to read «the route preview under the cursor», which described an invention of
    /// the port and not the engine: the layer is `PathShowDrv`'s alone, lit at
    /// `MoveActivity` construction and gone with it (`Self::grid_overlay_layers`'s own `path`
    /// section, `docs/audit/recon-path-preview.md`). Дефолт ключа — `1` ([ДИЗ] `0x490AC4`:
    /// `push 1` / `push 0x6826F8` («game.mark_path») / `call 0x48FC80`).
    marks_path: bool,
    /// `game.mark_wave_front` (index 1) — the selected body's reachable area, `front_grid`.
    ///
    /// The other two layers have no field: `game.mark_exit_zone` and `game.mark_lands` are indices
    /// `2` and `3`, and `sub_522910` returns `1` for those two before consulting the config at all.
    marks_wave_front: bool,
    /// **A DEBUG OPTION OF THE PORT, off by default** (`-path-preview`, [`Self::set_path_preview`]):
    /// draw the route to the hex under the CURSOR in `path_grid`, before any order is given.
    ///
    /// ⛔ The original does no such thing — recon `docs/audit/recon-path-preview.md` closed that
    /// question: layer 0 is filled from exactly two points ([ДИЗ] `0x5C01F8`, `0x5C032D`), both
    /// inside `PathShowDrv`, and switched on/off from exactly four ([ДИЗ] `0x5C0208`, `0x5C0271`,
    /// `0x5C033D`, `0x5C0379`), all four inside the same class. There is no mouse-move handler
    /// anywhere in that chain. Kept (rather than deleted) on the owner's own direction — «если
    /// выдумка — не удалять, а сделать дополнительной опцией», 2026-08-15 — because the preview is
    /// genuinely useful while inspecting pathfinding.
    ///
    /// ⛔ Deliberately NOT a key of [`crate::core::config::SystemConfig`]: that registry reproduces
    /// the 56 keys `sub_4908A0` really writes, and an invented 57th has no business there.
    path_preview: bool,
    /// The overlay's four layers, cached and keyed by [`GridOverlayKey`] so a frame where
    /// nothing the key covers has changed neither re-runs [`Self::grid_overlay_layers`]'s wave
    /// flood nor re-uploads anything to the GPU (`GridPass::update`'s own content-equality check
    /// handles the upload half; this field is what avoids recomputing the CPU side at all).
    grid_overlay: Option<(GridOverlayKey, GridOverlayLayers)>,
    /// `true` whenever [`Self::render`] has not yet pushed the CURRENT desired overlay
    /// content (whatever [`Self::grid_overlay`] holds; since KDR-95 it is drawn ALWAYS -- no
    /// visibility gate) to [`GpuLevel::set_grid_overlay`] -- set on every event that
    /// could change what should be drawn (a cache-key miss, any layer-content change), cleared once `render` acts on
    /// it. Exists so the GameScene <-> GpuLevel boundary has an explicit "there is new content
    /// waiting" signal instead of `render` re-pushing unconditionally every frame (harmless today,
    /// since `GridPass::update` already no-ops on unchanged content, but the review that asked for
    /// this wanted the CONTRACT itself spelled out as a field, not just as an accidentally-cheap
    /// no-op two layers down).
    grid_overlay_dirty: bool,
    /// The ANCHOR-only half of [`Self::grid_overlay_layers`]'s work
    /// ([`AnchoredOverlay`]'s own doc) -- `None` before the first call, or whenever there is no
    /// [`Self::overlay_anchor_hex`] to key it by.
    anchored_overlay: Option<AnchoredOverlay>,
    /// [`Self::update_cursor_pick`]'s reusable body-candidate scratch buffer, so a mouse move
    /// (potentially several times a second while the cursor is dragged across a level) does not
    /// allocate a fresh `Vec` every time -- the lowest-priority of the three overlay/pick
    /// performance fixes the M5.4 review asked for (after the lazy-`farthest`/split-cache fixes
    /// [`Self::grid_overlay_layers`] and [`AnchoredOverlay`]'s own docs cover), included because it
    /// was cheap once those two were already in place.
    pick_body_scratch: Vec<BodyCandidate>,
    /// [`Self::update_cursor_pick`]'s reusable kind-4 candidate buffer — тот же
    /// приём против покадровых выделений, что и [`Self::pick_body_scratch`]. Индекс —
    /// позиция записи в [`Self::level_objects`]; потребители разворачивают его назад в имя
    /// через [`Self::object_name_by_index`].
    pick_object_scratch: Vec<crate::logic::pick::ObjectCandidate>,
    /// `KeyT` toggle for the tactical mouse cursor (picking/selection with a free, visible
    /// pointer) vs. this scene's M2 inspection mode (click-drag free-look camera, mouse captured).
    ///
    /// **Starts `true` since 2026-08-11, and the previous default was a real defect.** It used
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
    /// M8 (A): the free camera's pose from the instant the `eyes` mode was entered, so leaving
    /// it flies back where the player was rather than to wherever the head happened to be pointing.
    ///
    /// The original keeps its pre-mode state inside the strategy object it destroys on the way out
    /// (`sub_4942B0`); this port has no such object, so the pose lives here. `None` whenever the
    /// camera is not riding a bone.
    person_camera_return: Option<crate::level::camera::CameraPose>,
    /// Debug flag (`-possess-any` / live `KeyP`) — see [`crate::logic::squad::can_select`]'s
    /// own doc for exactly what this bypasses. Starts at
    /// [`crate::core::cli::LaunchOptions::possess_any`]'s value from load time; `KeyP` flips it
    /// live so a session does not have to restart to reach it.
    possess_any: bool,
    /// Где чит-клавиша `D` ищет `cheats.txt` — [`Self::cheat_give_items`].
    /// `None` (вся живая игра) — `cheats.txt` в РАБОЧЕМ КАТАЛОГЕ процесса, то есть там,
    /// откуда игра запущена. Переопределяется только тестовым швом
    /// [`Self::debug_set_cheats_path`] (проверки с временным файлом), у окна писателя нет.
    cheats_path: Option<std::path::PathBuf>,
    /// The currently selected body — an entity number, the
    /// port's whole-scene equivalent of the original's single `GameForm` selection field
    /// (`sub_56B0E0`'s target, task brief's own "одно поле" note). `None` when nothing is selected.
    ///
    /// ⛔ An earlier revision of this doc claimed "the original starts with nothing selected too".
    /// **That was false** — `UsualSpawner`'s slot 11 selects a squad member the moment the level's
    /// bodies are placed ([`Self::select_on_level_entry`]).
    selected: Option<usize>,
    /// The physical pixel size [`Self::render`] last saw in its own [`GpuFrame`] — cached here
    /// because [`Self::update_cursor_pick`] (which needs it for [`Camera::cursor_ray`]) can run
    /// from the EVENT loop too, with no `GpuFrame` of its own to read a live size off. `(0, 0)`
    /// before the first `render` call, which [`Self::update_cursor_pick`] treats as "nothing to
    /// pick against yet" rather than dividing by zero. [`Self::render`] marks
    /// [`Self::cursor_pick_dirty`] whenever this actually changes value.
    frame_size: (u32, u32),
    /// HiDPI: ЦЕЛЫЙ масштаб интерфейсного слоя —
    /// [`skin_ui::scene::GpuFrame::whole_ui_scale`] от фактора окна. Всё, что раскладывает и
    /// хит-тестит интерфейс, живёт в ЛОГИЧЕСКИХ пикселях «[`Self::frame_size`] ÷
    /// [`Self::ui_scale`]» ([`Self::ui_canvas`]), потому что иначе HUD 640×480 ложится в
    /// физические пиксели retina 1:1 — тот замер владельца «HUD и инвентарь невероятно мелкие на
    /// нативном retina». Физический кадр ([`Self::frame_size`]) остаётся физическим: луч пикинга
    /// ([`Self::update_cursor_pick`]) умножает логический курсор обратно, заливка квадов
    /// (`crate::level::ui_pass::UiPass::set_frame`) — прямоугольники.
    ///
    /// Пишется из кадра ([`Self::render`]) и из [`UiEvent::ScaleFactorChanged`] (событие может
    /// прийти раньше следующего кадра, а раскладка по событию уже идёт), читается через
    /// [`Self::ui_canvas`]. `1` до первого кадра: дефолт воспроизводит прежнее поведение РОВНО —
    /// на фактор-1 дисплеях не меняется ни один пиксель.
    ui_scale: u32,
    /// **Собственный курсор порта** ≙ `CMouse+0x10`/`+0x14` (снимок кадра — `dword_70DA40`/
    /// `dword_70DA44`), в физических пикселях кадра.
    ///
    /// ⛔ Это больше НЕ позиция ОС-указателя. Её двигают относительные счётчики устройства
    /// (`UiEvent::RelativeMouseMotion` -> [`Self::advance_own_cursor`], ≙ [ДИЗ] `0x4AD1F3`), и она
    /// зажата в **`[-1, W] × [-1, H]`** ([ДИЗ] `0x46AE56`: `sub_4AD600(-1, -1, width, height)`) —
    /// то есть на единицу ШИРЕ кадра с каждой стороны. Вся арифметика и её голдены — в
    /// [`crate::logic::cursor`].
    ///
    /// Зачем: полоса краевого скролла — `x < 2.0` слева и `x > W - 3` справа ([ДИЗ] `0x682300`,
    /// `0x403094`), и обе точки насыщения (`-1` и `W`) лежат ВНУТРИ неё. Пока позиция бралась у
    /// ОС, события за кромкой окна просто прекращались, позиция замирала внутри кадра, и полосы
    /// не было вовсе — ровно жалоба живого прогона «краевой скролл почти не ловится».
    ///
    /// `None` до первого кадра: границы зажима — это [`Self::frame_size`], которого до первого
    /// [`Self::render`] нет. Как только размер известен, [`Self::own_cursor`] СЕЯЕТ позицию
    /// центром кадра — и это тоже дизассемблер, а не выдумка порта: `sub_46AE20` зовёт
    /// `sub_4AD640(width >> 1, height >> 1)` сразу за постановкой границ ([ДИЗ] `0x46AE61`).
    cursor_screen: Option<(f32, f32)>,
    /// 's single cursor trace result (`crate::logic::pick::pick_ray`), a DERIVED value of
    /// (camera pose, [`Self::cursor_screen`], [`Self::frame_size`], [`Self::bodies`])
    /// -- see [`Self::cursor_pick_dirty`]'s own doc for exactly when it is refreshed. `None`
    /// before the first refresh, or whenever there is no [`Self::grid`] to trace against at all.
    cursor_pick: Option<Pick>,
    /// `true` whenever [`Self::cursor_pick`] no longer reflects the CURRENT camera pose /
    /// cursor position / frame size -- i.e. an input to [`Self::update_cursor_pick`] changed since
    /// the last time it ran. Set on every event that can move one of those inputs (a `WASDQE`/`R`
    /// camera pose change in [`Self::tick`], [`Self::center_camera_on_over`], a `CursorPosition` event,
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
    /// M8 (camera block, A4): the level's own horizontal extent, `[min_x, min_y, max_x, max_y]`,
    /// derived once from [`Self::grid`]'s hex centres and handed to
    /// [`crate::level::camera::Camera::clamp_to_level`] every frame. The original takes it from the
    /// level object's INTEGER grid dimensions (`sub_4C5C40` reading `dword_70FC4C+4`/`+8`), so the
    /// grid is the right source here too; caching it keeps a per-frame clamp from re-scanning
    /// several thousand hexes. `None` until first asked, and for a level with no grid at all.
    grid_world_extent: Option<[f32; 4]>,
    /// M8 (camera block, `sub_402CF0`): which mouse buttons are held, for the camera's own
    /// gestures — `(left, right, middle)`.
    ///
    /// ⚠️ WHICH original global is which button is UNRESOLVED (recon §7.3 names `dword_70DA68`,
    /// `dword_70DA5C` and `dword_70DA74` without identifying them). What IS known is the shape:
    /// one button orbits, that button TOGETHER with a second drags the zoom, and a third drags the
    /// scene. This port maps orbit to the right button, the zoom drag to left+right, and the scene
    /// drag to the middle — the only assignment compatible with the left button already being the
    /// tactical click. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    held_mouse_buttons: (bool, bool, bool),
    /// How far the mouse moved since the last tick, already scaled by
    /// [`Self::mouse_sensitivity`] — the original's `dword_70DA48`/`dword_70DA4C`, which it divides
    /// by the screen size before use.
    ///
    /// ⛔ **Accumulated from `UiEvent::RelativeMouseMotion`, NOT from the difference between two
    /// `UiEvent::CursorPosition` values**, and the distinction is the whole of the "camera feels
    /// slow and has inertia" defect a live run found. The original reads DirectInput's own relative
    /// counters (`CMouse::poll`, [ДИЗ] `0x4AD1AA`); an OS cursor position has already been through
    /// the pointer-acceleration curve, so the same physical flick produced a different number
    /// depending on how fast it was made. `CursorPosition` still drives the pick and the edge
    /// scroll — it just no longer drives the camera.
    cursor_delta: (f32, f32),
    /// Bodies whose heading [`Self::set_body_facing`] changed since the last frame, drained by
    /// [`Self::take_facing_changes`] into GPU transform pushes. See `set_body_facing`'s own doc for
    /// the defect this exists to prevent.
    facing_pushes: BTreeSet<usize>,
    /// `system.input.sensitivity` — `CMouse+0xC`, the factor the original applies **inside the
    /// device** ([ДИЗ] `0x4AD1AA..0x4AD1BF`: `movss xmm3,[edi+0xC]`; `mulss xmm1,xmm3`;
    /// `+= [edi+0x18]`).
    ///
    /// Living in the device rather than in the camera is load-bearing: it scales the orbit, the
    /// middle-button scene drag and the two-button zoom drag alike, and it does NOT scale the wheel
    /// (the wheel arrives on its own path). Registered default `1.7` ([ДИЗ] `sub_4908A0`,
    /// `0x3fd9999a`) — this port had no sensitivity multiplier at all, so every camera drag ran at
    /// `1/1.7` of the original's rate.
    ///
    /// ⚡ Live: the settings slider applies immediately (`sub_4AD680`), so this field follows the
    /// registry through [`Self::refresh_live_settings`].
    mouse_sensitivity: f32,
    /// M8 (camera block, A6): whether the level's opening camera move has already been made.
    ///
    /// UNRESOLVED in the original, and deliberately marked as such. Ruled out by recon
    /// `left`/`top` in `levels.txt` (zero on all 39 levels),
    /// `Scripts/camera.txt` (clip planes only), `sub_4B0FD0` (FOV/clips, never a position) and
    /// `sub_4C5540` (`SetCamera`, called only by the spline camera). The recon's own most-likely
    /// hypothesis is that the original has no start POSE at all, only a `LookAt(squad, 0.2)` right
    /// after the squad is placed — which is what this port does, and what this flag makes happen
    /// exactly once. Listed in `oracle/KNOWN_DIVERGENCES.md` as a hypothesis, not a finding.
    squad_introduced: bool,
    /// Whether [`Self::select`] prints its diagnostic line at all -- `true` by default (the
    /// 2026-08-01 overlapping-characters investigation's own closing checklist explicitly wants
    /// this output), `false` for a capture/test that selects many bodies in a loop and does not
    /// want stderr spammed once per selection ([`Self::set_selection_diagnostics`]). Does not gate
    /// [`Self::handle_tactical_click`]'s "cannot select" refusal line -- that one is throttled a
    /// different way, see [`Self::refused_selection_diagnostics`]'s own doc.
    selection_diagnostics: bool,
    /// Which НОМЕРА СУЩНОСТЕЙ [`Self::handle_tactical_click`] has already printed a
    /// "cannot select" refusal for -- so idly hovering/clicking the SAME forbidden body over and
    /// over (normal while scouting a level in `possess_any == false` tactical mode) prints the
    /// reason ONCE, not once per click, while a genuinely NEW refused body still gets its own line.
    ///
    /// ⚠️ **`R4a1b`: «причина отказа за сессию не меняется» — снятая правда.** Держалась она на
    /// том, что номер тела принадлежал одному телу до конца уровня. Теперь номер освобождается
    /// (`disappear`) и выдаётся заново `[ДИЗ 0x516EB7..0x516ECC]`, а новый жилец слота может быть
    /// другой команды — поэтому чистится при освобождении номера
    /// ([`GameScene::forget_body_number`]). Внутри жизни ОДНОГО тела прежнее рассуждение в силе:
    /// команда фиксируется на загрузке, а `possess_any` заставил бы клик пройти, а не отказать
    /// заново.
    refused_selection_diagnostics: BTreeSet<usize>,
    /// **`R5f`: кому ушла последняя рассылка реплик отряда** — шов НАБЛЮДЕНИЯ, а не второе
    /// хранилище состояния.
    ///
    /// Сама рассылка ([`Self::broadcast_teammate_voices`]) слышна только кубиком: `sub_445AD0`
    /// сперва бросает «звучать ли» (у `new:` это `70 %` почти у всех), и генератор у него общий на
    /// весь процесс. То есть кто получил сигнал, из очереди звука не восстановить, и точечный
    /// откат — «вернуть в рассылку строковый фильтр, оставив общую дверь на месте» — остался бы
    /// незамеченным. Список пишется ровно в момент рассылки и живёт до следующей; ключом-номером
    /// он ничего не держит, поэтому в [`Self::forget_body_number`] ему делать нечего.
    teammate_broadcast: Vec<usize>,
    /// **`N1`: шина оповещений МЕНЕДЖЕРА сущностей** — вторая из трёх шин оригинала.
    ///
    /// `[ДИЗ 0x518BF0: call 0x52b9d0]` — у движка это синглтон, отдельный от сущностей объект, и
    /// рассылка по нему идёт с отправителем `0` (`[ДИЗ 0x518BFB: push 0]`). Здесь он полем сцены,
    /// потому что менеджер сущностей у порта и есть сцена.
    ///
    /// ⛔ **Со словарём шины сущности не пересекается**: число `4` там «параметры обзора
    /// изменились», а здесь «тело снято с уровня». Типы кодов разные нарочно
    /// ([`observers::ManagerEvent`] против [`observers::EntityEvent`]).
    manager_bus: observers::ObserverBus<observers::ManagerEvent>,
    /// `N1` test seam: последние оповещения, дошедшие до наблюдателей, — обеих шин сразу.
    ///
    /// Пишется в момент доставки ([`Self::dispatch_entity_event`],
    /// [`Self::dispatch_manager_event`]); длина ограничена, потому что рассылка идёт всю игру.
    /// Наблюдение нужно ровно затем, что иначе неразличимы две реализации: «код 3 ушёл по шине
    /// МЕНЕДЖЕРА с отправителем `0`» и «код 3 ушёл по шине сущности с отправителем-жертвой», —
    /// а вторая и есть та самая склейка двух словарей, которую запрещает разведка.
    bus_log: std::collections::VecDeque<BusDispatch>,
    /// Шов телеметрии headless-прогона: журнал событий игры ([`TraceEvent`]) — выстрелы,
    /// ходьба, ходы, спавн, смерти, отношения, экраны. Пишется в МОМЕНТ события теми же
    /// функциями, которые его совершают; читается только через
    /// [`Self::debug_drain_trace`], как [`Self::bus_log`] через свой шов. Писателей не имеет
    /// в живой игре — ни один путь окна его не читает.
    trace: std::collections::VecDeque<TraceEvent>,
    /// Сколько тиков (кадров логики) прожила сцена — номер тика в [`TraceEvent`] и
    /// [`WorldSnapshot`]. У оригинала номера кадров нет (время — только часы `dword_70D960`),
    /// так что это собственный счётчик порта, растущий на 1 за каждый [`Self::tick`].
    trace_tick: u64,
    /// Режим «бога» headless-прогона: команды (`team`), чьи тела не могут упасть ниже 1 ОЗ.
    /// Пусто по умолчанию; пишет только [`Self::debug_god_mode`], читает
    /// [`Self::apply_bullet_arrival`] — единственное место, где пуля забирает ОЗ.
    god_teams: HashSet<String>,
    /// Тела-исключения того же режима: номера, которые режим защищает поимённо (когда
    /// сценарию нужен конкретный боец, а не вся команда).
    god_bodies: HashSet<usize>,
    /// `N1f` test seam: сколько раз за жизнь этой сцены отработала стратегия гибели.
    ///
    /// Считается ВНУТРИ блока раздевания ([`GameScene::retire_dead_body`]) — там же, где падают
    /// вещи и ставится поза трупа, то есть ровно на слоте 3 стратегии
    /// (`[ДИЗ 0x518C14: call eax]`). Признак независимый: сторож рассылки его не трогает.
    death_strategies_run: usize,
    /// `N1f` test seam: чему равнялся [`Self::death_strategies_run`] в тот миг, когда кампании
    /// сказали о смерти. `None` — смерти в этой сцене ещё не случалось.
    ///
    /// Разбор, зачем отметка нужна, — [`GameScene::campaign_hears_a_death`].
    death_notice_after_strategies: Option<usize>,
    /// п.2-бис (директива 29.09, «ходьбы параллельны»): ПЕР-ТЕЛЬНЫЕ активности движения —
    /// у каждого тела СВОЯ, как мувер у оригинала.
    ///
    /// [ДИЗ] у оригинала мувер живёт НА СУЩНОСТИ: `RealEntity::slot8` (`sub_449ED0`) —
    /// `if (this[+596] == 0) { delete this[+44]; this[+44] = new mover(sub_44E1C0) }`, а тикает
    /// его `Person::update` (`sub_44AF50`) КАЖДОГО тела отдельно (`sub_4507D0` → `sub_4501A0`).
    /// Хозяин активности — тоже не сцена: скриптовый акт держит свою цепочку в `+64`
    /// (`sub_633810`: `sub_5AD870(entity, path, 0x80020)` → `act+64`), ИИ-узел — свою
    /// (`sub_598B80`: `this+28`), курсорная сторона — свою (`sub_5B8750`: `this+16`). Поэтому
    /// ходьбы двух тел сосуществуют и итерируются кадром независимо — мультиселект игрока и
    /// вовсе собирает их в `PoL::MultiMoveActivity` (`sub_5ADBC0` → `sub_5BD4B0`, тик
    /// `sub_5BD7A0` — по слоту 1 КАЖДОЙ под-активности). `[ДАН]` язык сцен подтверждает:
    /// `(runz(specops_1,…) | runz(specops_2,…) | …)` — `_helen.act:23`, до шести ходьб разом.
    ///
    /// Инвариант порта: **не более одной записи на тело** (индексы уникальны). Новый заказ телу
    /// с живой ходьбой — семантика того же `sub_449ED0`/`sub_448EA0`, см.
    /// [`Self::start_move_along`]. Порядок вектора — порядок стартов; «первый» (для камерных и
    /// диагностических ответов, которым нужен ОДИН ходок) — голова, т.е. самый ранний.
    active_movements: Vec<ActiveMovement>,
    /// The one body currently turning on the spot, if any -- see [`ActiveRotation`]. Like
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
    /// M13 (P1-16): the `(entity number, action, clip)` the shooting activity asked for since
    /// [`Self::render`] last consumed it -- the port's side of `GraphEntity` slot 6.
    ///
    /// A one-shot push exactly like [`Self::just_stopped_movement`]'s, and for the same reason:
    /// `crate::level::skin_pass::Instance::request_action` is an EVENT, not a state, and the scene
    /// cannot reach the renderer from inside its own tick.
    ///
    /// P7: тройка, а не пара — ВАРИАНТ клипа здесь, выбранный жребием записи
    /// ([`Self::note_action_played`]) в момент заказа, а не при разборе пуша. Именно этим
    /// вариантом меряется дедлайн активности (`+0x58`), поэтому рендер обязан играть его же;
    /// повторный жребий на стороне пуша разошёлся бы с таймером (ячейки `Shoot`/`ShootRecoil`
    /// ретриггерятся — `idle::RETRIGGERABLE_MASK` — и перекатывали бы вариант каждый кадр).
    pending_shot_action: Option<(usize, Action, Option<usize>)>,
    /// Летящие гранаты — `GrenadeThrowManager`+`ThrowActivity` (`sub_5AE600`), тикаются
    /// в [`Self::advance_active_throw`]. Вектор, а не один слот: активности живут на телах, и
    /// бросок одного тела не обязан ждать чужой детонации.
    active_throws: Vec<ActiveThrow>,
    /// W5a ≙ флаг `dword_70BE18` + `sub_40D840`: константы физики гранаты читаются из
    /// `Scripts/grenade.txt` при ПЕРВОМ полёте (как у оригинала — не при загрузке сцены),
    /// [`None`] = «ещё не читали». Аксессор — [`Self::grenade_physics`].
    grenade_physics: Option<crate::logic::grenade::GrenadePhysics>,
    /// Разовый заказ клипа броска ([`Self::pending_shot_action`]'s twin) —
    /// [`Self::take_throw_action`], тот же шов `GraphEntity` slot 6. Тройка с выбранным
    /// вариантом — та же причина, что у выстрела выше.
    pending_throw_action: Option<(usize, Action, Option<usize>)>,
    /// Ранения (симптом владельца «когда в персонажа попадают — фигурка стоит без движения»):
    /// разовый заказ клипа `Hurt`/`Fall` ЖЕРТВЕ, тот же шов `GraphEntity` slot 6, что у выстрела
    /// и броска. Заказ делает повреждатель `sub_584D60` ПОВЕРХ текущего движения жертвы
    /// (`[0x584E9E..0x584EB5]`: код 4, или 7 при сумме физ. слотов урона более 40 —
    /// [`damage::hit_reaction`] — через тот же переводчик `sub_545CF0`, чью таблицу разбирает
    /// `shoot_activity::anim_action`: 4 → `Action::Hurt`, 7 → `Action::Fall`). Это НЕ очередь
    /// активностей — прямой заказ клипа поверх текущего, поэтому поле — одноразовый пуш рядом
    /// с [`Self::pending_shot_action`], потребляет его [`Self::take_character_pushes`], где
    /// поздний заказ побеждает (прилетевшая пуля перебивает и ходьбу, и стреляющего).
    pending_hit_action: Option<(usize, Action, Option<usize>)>,
    /// Test seam: точка ПОСЛЕДНЕЙ детонации ([`Self::detonate_grenade`]). Двери
    /// взрываются по 3D-дистанции, и проверке «уже взломанную дверь не пишут дважды» нужна
    /// ровно та точка, где реально рвалась граната, — воспроизводить её в тесте вручную
    /// значило бы дублировать физику полёта.
    debug_last_blast: Option<[f32; 3]>,
    /// P7 test seam: сколько раз за всю жизнь сцены first-ветка подбора отклонения
    /// первой пули (`sub_5BDF90`) крутила жребий направления. Приёмка контракта
    /// «устойчивый счётчик первой пули»: очередь из N пуль с промахами обязана дать РОВНО ОДИН
    /// подбор — прилетевшие пули очередь не опустошают ([`ShootManager::bullets_fired`]).
    scatter_picks: usize,
    /// Глазная доводка 10.09: полилиния последней детонации (для приёмочных проверок
    /// «куда легла граната»).
    debug_last_flight: Option<crate::logic::grenade::Flight>,
    /// How many turns have begun this session -- the number in the turn banner
    /// ([`GameScene::begin_side_turn`]). Diagnostics only; nothing reads it back.
    turn_counter: u32,
    /// Where each body was facing when its look-round sweep began, by entity number.
    ///
    /// The sweep's second and third legs are measured from this, not from the body's live facing --
    /// see [`GameScene::start_sweep_leg`]. An entry lives only for the duration of one sweep.
    sweep_origin: BTreeMap<usize, f32>,
    /// Debug seam (`-autoturn`): end the player's turn as soon as the ring hands it over.
    ///
    /// Off by default and never set by gameplay -- see
    /// [`crate::core::cli::LaunchOptions::autoturn`] for why it exists.
    autoturn: bool,
    /// c: which entity number just stopped walking (arrived, or the
    /// budget ran out) since the last time [`Self::render`] consumed this -- so the render loop can
    /// push exactly ONE `Action::Stay` request for it (`Self::take_stopped_movement_action`).
    /// Needed because [`Self::active_movement_transform`]/[`Self::active_movement_action`] both
    /// return `None` the instant [`Self::advance_active_movement`] clears
    /// [`Self::active_movement`] on arrival -- without a separate flag, the render loop would never
    /// learn WHICH body to tell to stop, and that body's `crate::level::skin_pass::Instance` would
    /// keep replaying `Action::Walk` forever (`crate::logic::idle::dispatch`'s `LOOPING_MASK`
    /// branch never transitions itself away from `Walk` on its own -- module doc of that crate).
    /// `None` most of the time, set for exactly one frame each time a walk ends.
    /// п.2-бис: ВЕКТОР — пер-тельные ходьбы могут закончиться одним кадром (две
    /// параллельные прибыли разом), и каждое остановившееся тело обязано получить
    /// свой `Action::Stay`.
    just_stopped_movements: Vec<usize>,
    /// Ходоки, чью ходьбу остановило замечание врага (`Self::interrupt_walk_at_hex`),
    /// с номером замеченного — та же пара, которую `sub_5C0F20` кладёт в код 5
    /// (`sub_5AEB10(5, &enemy)`). Потребляет шов [`AiWorld::take_walk_interrupt`]: сторона ИИ
    /// снимает телу «отходивший» и переснимает ход (`[ДИЗ sub_59CEB0`/`sub_5A00D0`: коды 4/5 →
    /// фаза 1]. Запись живёт до Consumption — второй раз одно замечание ход не переснимает.
    walk_sighting_interrupts: BTreeMap<usize, usize>,
    /// (G5): тела, чьё движение доиграло на ПУСТОМ балансе очков —
    /// код `7` «кончились мувпоинты», `sub_5AD6D0(this+8, 7)`: узел подписан на него тем же
    /// подписочным механизмом, что и на код `5` выше (см. [`Self::walk_sighting_interrupts`]).
    /// Потребляет шов [`AiWorld::take_move_points_interrupt`]: сторона ИИ принимает событие
    /// для КАЖДОГО своего тела (движение могло доиграть, пока его владелец ждал завершения
    /// курсора), а курсорное тело разбирает код в свитче `thinkAttack` (ветка `7`:
    /// `phase = 3`, ход сдан на месте — у bots свои шесть обработчиков). Пишется ТОЛЬКО
    /// компьютерным телам: у ходока-игрока узла нет, а номер после смерти переиспользуется —
    /// устаревшее событие могло бы достаться чужому компьютерному телу.
    move_point_interruptions: BTreeSet<usize>,
    /// Открытая очередь реакционного выстрела ([`WalkReaction`]) —
    /// «вторая половина» момента KDR-83, `ReactionDrv` (`sub_5BFA80`/`sub_5BFE50`).
    /// Открывается там же, где гёт KDR-83 останавливает ходьбу
    /// ([`Self::interrupt_walk_on_new_enemy`]); доигрывается кадрами насоса ходьбы
    /// ([`Self::advance_walk_reaction`]).
    walk_reaction: Option<WalkReaction>,
    /// Body numbers of hostiles the player's squad has EVER spotted since this
    /// scene was loaded — «уже видели». The original keeps the same memory as the KEYS of
    /// the visibility matrix (`sub_554EF0`): a target's row/column key is inserted once,
    /// at its FIRST sighting (`sub_554FE0`'s insert-on-miss), and the per-step purge
    /// ([ДИЗ 0x555740..0x5557AE] — binary-search the row, then refresh every CELL via
    /// `sub_5853B0`) never removes keys; the spotted-enemies icon list is rebuilt from
    /// ALL matrix keys ([ДИЗ `sub_55DD70`]) — "seen at least once", current visibility
    /// notwithstanding. `ReactionDrv`'s ctor ([ДИЗ `sub_5BFA80`]) pre-fills its
    /// already-known set by walking the walker's matrix row, so an enemy already in the
    /// matrix never blocks or re-blocks anything: the walk-interrupt gate's «new» means
    /// «first sight this level», not «not in this walk's snapshot» (the n.log defect:
    /// two stops on the same enemy #5, hexes 552 and 1169).
    ///
    /// The memory is per-SCENE on purpose: the original resets it exactly when a level
    /// loads — `sub_555550` (full matrix reset) runs from `sub_50E610`, whose callers are
    /// the new-game path `sub_50C4C0` and the save-load path `sub_50EC10`, and the matrix
    /// is not serialized into any `logic_*` chunk. A fresh [`GameScene`] (per load, per
    /// exit transition) reproduces that without extra plumbing.
    ///
    /// Recorded ONLY from the squad's own eyes ([`squad::PLAYER_TEAM`] walkers): the
    /// original aggregates the team's sight into ONE shared row (the team spectator,
    /// `sub_52BB60` — "the player team sees what any of its members sees"), while AI
    /// walkers hold rows of their own; the AI's sightings are not this set's business.
    ever_seen_hostiles: std::collections::HashSet<usize>,
    /// **п.31 аудита (§A8): память `StrategyDetail::VisSndPlayer`** (композит `sub_57EBA0`
    /// строит его по `sub_57F3B0` на КАЖДОЕ тело со схемой звука): карта «уже отреагированных»
    /// номеров (`+16`, чистится `sub_583BC0`) и максимум видимой опасности (`+8`).
    ///
    /// Ключ — номер тела-НАБЛЮДАТЕЛЯ; запись умирает вместе с телом (наблюдатель висит на
    /// сущности) — порт вычищает записи исчезнувших тел в [`Self::observe_squad_sight`].
    /// См. [`Self::vis_snd_player_notices`] — сам обработчик.
    vis_voice_memory: std::collections::BTreeMap<usize, VisVoiceMemory>,
    /// **п.31 аудита (§A8): состояние `StrategyDetail::ShootSndPlayer`** (тот же композит):
    /// флаги `+8` (бит 3 «снова та же цель», бит 2 «взрыв лёг на записанную цель»), записанная
    /// цель `+16` и счётчик промахов `+12` ( ветка `sub_583B20`: три ПОДРЯД завершённых
    /// выстрела по одной цели без попадания → «critical miss»).
    ///
    /// Ключ — номер тела-СТРЕЛКА; см. [`Self::shoot_snd_player_*`] — обработчики.
    shoot_voice_state: std::collections::BTreeMap<usize, ShootVoiceState>,
    /// п.31 аудита (§A8): чья стрелковая активность обрабатывает ПРИЛЁТЫ ПУЛЬ прямо
    /// сейчас. `advance_active_shot` вынимает `active_shot` из поля на время кадра, а
    /// слушателю смерти (`sub_5832E0`, гейт `sub_633800(entity+48)` «стреляю») нужно знать,
    /// что выстрел ещё ЖИВ, — убийство пулей происходит именно в этом окне.
    shot_arrivals_live: Option<usize>,
    /// The spotted-enemy ICON LIST as ORDER — the port's rendition of the
    /// original's linked list on the game form, `GameScreen+148` ([ДИЗ] ctor `sub_55DD70`
    /// restores it from all visibility-matrix keys; `sub_464BE0` APPENDS a new icon and
    /// stamps `"%d", len+1` as its on-screen number; `sub_466260` removes a node and
    /// re-lays the grid; `sub_4646D0` clears it). The order is the spotting order, and it
    /// is what makes Ctrl+digit stable ("jump to the N-th SPOTTED enemy", `sub_56B830`).
    ///
    /// The original's own dimming rules, each proven: an icon is REMOVED when the enemy
    /// dies/disappears (the matrix drops the dead body's keys — [ДИЗ sub_582180 →
    /// sub_5553C0/sub_555470], [ДИЗ sub_5C6960]) or stops being hostile ([ДИЗ
    /// `sub_5738A0`: `sub_576130(entity) != 1` → `sub_56E6F0`); losing LINE OF SIGHT does
    /// NOT remove it — the cell value ([ДИЗ `sub_585720`]) has no "visible right now"
    /// term at all, so the "target lost" event cannot fire on a mere LOS break, and the
    /// owner's nn.log defect («счёт до одного») never happens in the original.
    ///
    /// Maintained by [`Self::memorize_sighted`] (append) and [`Self::observe_squad_sight`]
    /// (append + honest removals); per-scene for the same reason [`Self::ever_seen_hostiles`]
    /// is. Hostility regained returns the icon WITHOUT a fresh sighting — `sub_56C300` asks
    /// only "not listed yet" and "hostile", no visibility term ([ДИЗ `0x56C3CA..0x56C3E3`]),
    /// the relations observer adds on the up-event ([ДИЗ `sub_5738A0`: `0x5738FA` →
    /// `0x57390C`]) and the form-ctor restore runs over matrix keys ([ДИЗ `sub_55DD70`:
    /// `0x55DE32..0x55DE53`]) — so the pass keeps "ever seen ∩ hostile ∩ alive". The one
    /// approximated corner is ordering: a down-and-up hostility flip INSIDE one observation
    /// gap keeps the old slot, while the original's remove-then-append moved the icon to
    /// the end.
    enemy_icon_roster: Vec<usize>,
    /// W5c ≙ список `GameScreen::HackVehicleMgr` (`GameScreen+152`): взломанные роботы,
    /// добавленные СОБЫТИЕМ смены команды, а не пересбором перебора. Эмиттер —
    /// [`Self::recruit_into_player_squad`] (порт `sub_5287F0(тело, 4)`: событие 3 рождается
    /// ровно там [ДИЗ 0x528AC9]), гейты — `sub_570D30`: `AsVehicle() != NULL` (слот 7),
    /// `vehicle_size == robot` (`sub_517300`), маска команды РОВНО `player` (`cmp eax,4`).
    /// Удаление — события сущности 1/6 (`sub_570CE0` → `sub_56E8A0` → `sub_4662C0`), у порта
    /// — честные гашения `is_gone` в [`Self::observe_squad_sight`] (смерть/уход; точная
    /// семантика 1/6 в оригинале не снималась — [ВЫВ], отчёт `recon-vehicle-monitor.md`).
    /// Сериализация — [`Self::snapshot`] (≙ `sub_56D630`: список — СОСТОЯНИЕ, едет в сейв).
    hack_vehicle_roster: Vec<usize>,
    /// `sub_557150`'s own seven-slot ring of side players, ticked EVERY FRAME from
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
    /// The shipped item tables, alive for the whole level. Every carried item names its
    /// record by `sys_name` (`crate::logic::carried`) and is resolved back through these.
    item_tables: ItemTables,
    /// `Scripts/Logic/item_sets.txt` этого захода, живой для всей карты. Два потребителя:
    /// Хранилище контейнера (`storage items(<набор>)`) резолвится через него в хвосте
    /// вскрытия (см. [`Self::use_object_at_cursor`]); KDR-77 — имя предмета квеста
    /// `bring(...)` есть имя НАБОРА этого файла (`docs/audit/recon-bring-tract.md` §4: все 28
    /// живых `task : bring(...)` — такие строки), и скан носительства разрешает его при
    /// каждом разговоре ([`crate::logic::bring::resolve_set_checks`]). Живёт уровнем рядом
    /// с [`Self::item_tables`] по той же причине: расстановка читает только при спавне,
    /// а вскрытие банкомата и квестовый скан случаются потом.
    item_sets: ItemSets,
    /// Кеш клипов, продлённый последним проходом расстановки
    /// ([`load_population`] отдаёт свой через `PopulationAssembly::clip_caches`). Единственный
    /// читатель — [`Self::reread_weapon_class`]: переразрешение пулов при смене оружейного
    /// класса идёт из разобранного при загрузке, не с диска.
    clip_caches: ClipCaches,
    /// Пороги уровней `Scripts/Logic/levelups.txt` ≙ синглтон `sub_52BA60`;
    /// читаются один раз при загрузке населения и живут уровнем.
    level_thresholds: crate::logic::experience::LevelThresholds,
    /// 2026-08-20 ≙ the argument `sub_548020` hands to `Person::sub_449850`: the `hold_model`
    /// NAME an item names, resolved to an index into
    /// [`crate::level::gpu::PreparedLevel::character_kinds`]. Keyed by the lowercased logical
    /// `.SKIN` path — the same key [`resolve_character_kind`]'s own dedup cache uses.
    ///
    /// ```text
    /// 0x548098  push 0x305                    ; the ACTIVE item, whatever slot it sits in
    /// 0x54809F  call 0x516a10
    /// 0x548105  call 0x449850                 ; Person:: weapon class + MODEL NAME
    /// ```
    ///
    /// [ДИЗ], `docs/audit/recon-fastaccess-hands.md` §4. The prop is a function of the ITEM and of
    /// nothing else — the original never keys it by slot, because it never keeps a table at all: it
    /// re-reads the item's own record every time it rebuilds the body's parts.
    ///
    /// ⛔ **This replaces `PopulationPlacement::prop_kinds`, which was keyed by SLOT** and was
    /// therefore only correct until an item first moved. Owner's measurement 2026-08-20: Job's
    /// shotgun, dragged into the hands, landed in a slot the load-time per-body map had no row for
    /// and the hand drew nothing; the hacker's gun kept working only because it had lain in the
    /// hands since the load.
    ///
    /// Still filled at LOAD and only at load, for the reason the per-body map was: the item tables,
    /// the `units.shader` materials and the kind list do not outlive `load_population`, and a kind
    /// cannot be added to [`crate::level::gpu::PreparedLevel`] after the GPU level is built. So the
    /// map answers for every model SOME body on this level spawned carrying — which now covers an
    /// item moved between bodies as well, and still cannot cover a model no body on the map brought
    /// with it. [ВЫВОД ПОРТА]
    ///
    /// A model is absent when its item names no `hold_model` (armour, ammunition, keys, money) or
    /// when the `.SKIN` failed to resolve — both are "the hand draws nothing", which is
    /// `sub_548020`'s own empty arm.
    prop_kinds: BTreeMap<String, usize>,
    /// The playable side of `Muffle::ISound` for this level: what `SndPlayerImp` is in the
    /// original ([`crate::logic::sound::SoundBridge`]). Plays nothing at all when the audio engine
    /// was never initialised, which is the state every headless test and capture runs in.
    sound: sound::SoundBridge,
    /// Фоновая музыка уровней ≙ `ThemesManager` + `EnemyMusicChanger` +
    /// плеер `sub_557700` (`crate::logic::music`). Заводится при загрузке уровня
    /// ([`Self::start_level_music`]), тикается из [`GpuScene::tick`] рядом с насосом кольца
    /// ходов (в оригинале оба живут в одном `sub_510280`). Без звуковой системы запросы
    /// директора никуда не уходят — решение остаётся наблюдаемым в [`Self::debug_theme`].
    music: crate::logic::music::MusicDirector,
    /// Суммарная «опасность» того, что отряд видит ПРЯМО СЕЙЧАС — сумма
    /// `danger_points` видимых врагов ([`Self::observe_squad_sight`], тот же проход, что
    /// держит значки врагов KDR-94). Вход `sub_50E110`; в оригинале сумму считает сам
    /// changer по ключам видимости spectator'а, у порта набор уже собран этим проходом.
    squad_seen_danger: i32,
    /// НАБОР видимых врагов прошлого кадра (отсортирован) — детектор изменений
    /// для [`Self::music`]: любое его изменение ≙ оповещение spectator'а `sub_510340`,
    /// взводящее пересчёт опасности.
    squad_seen_hostiles: Vec<usize>,
    /// test/capture pin for [`Self::squad_seen_danger`] — written once at load by
    /// the `-seedanger N` flag ([`Self::pin_seen_danger`]). `None` in every ordinary session.
    squad_seen_danger_override: Option<i32>,
    /// `Scripts/species/sounds.txt` -- the per-character sound schemes (`sub_448F40`). Empty when
    /// the file would not load, and an empty table simply plays no voice.
    sound_schemes: sound::SoundSchemes,
    /// **W1** (спека script-coverage): `Scripts/Logic/logic_sounds.txt` ≙ cue-таблица
    /// `SndPlayerImp` (`sub_558100` → `sub_558BF0`; ленивая инициализация — флаг
    /// `dword_70FEE8` + читатель `sub_557790`, первый вызов). Пустая таблица — все пять
    /// точек W1 (перетаскивание, отказ покупки, продажа, levelup, журнал) молчат.
    logic_sounds: crate::logic::logic_sounds::LogicSounds,
    /// `Scripts/Effects/3DEffects.txt`, kept for the whole level so a hit or an explosion can ask
    /// which sound its named effect system carries ([`EffectTable::system_sound`]).
    effect_table: EffectTable,
    /// Блок D: живые СОБЫТИЙНЫЕ эффекты — `EffectManager` (`0x4A2490`, `level/effects.rs`).
    ///
    /// До него бой был визуально нем: [`Self::play_effect_sound`] играл звук попадания и на этом
    /// всё. Кадровый тик — в [`GpuScene::tick`], рядом с часами уровня; походовый — на смене хода
    /// в [`Self::pump_turn_ring`]; спрайты уходят в рендер в [`GpuScene::render`].
    effects: effects::EffectManager,
    /// **U8: источники звука самой карты** — узлы `general/floors/*/sound/*`, фаза `G`
    /// загрузки (`sub_41FED0`, `0x41FED0`). Вектор поля уровня `+0x8E0`.
    ///
    /// Хранятся отдельно от [`Self::sounds`] потому, что активация уровня (`sub_420A50`) читает
    /// их уже ПОСЛЕ полной загрузки, а до неё они просто лежат разобранными.
    sound_placements: Vec<super::document::SoundPlacement>,
    /// **U8: те же источники в работе** — заведённые зацикленные голоса и сроки случайных.
    ///
    /// Заводится в конце загрузки ([`Self::activate_level_sounds`] ≙ `sub_420A50`), тикает
    /// каждый кадр в [`GpuScene::tick`] ≙ `sub_4210E0`, `PoLGameLevel` слот 3.
    sounds: LevelSounds,
    /// The level's doors and the hexes each of them governs ([`crate::logic::doors`]). Every one
    /// starts shut, as `sub_436100` starts them.
    doors: doors::Doors,
    /// Клетки лифтов карты ([`crate::logic::doors::LiftCells`]) — третий реестр
    /// загрузчика, параллельный дверному; живые фазы лифтов — [`Self::lifts`].
    lift_cells: doors::LiftCells,
    /// Живые фазы лифтов — тот же носитель арифметики KDR-97/90, что и двери
    /// ([`crate::logic::doors::Door`]: фаза, окно движения, клип), но рёбра переписывает
    /// правило ВЫСОТ ([`crate::logic::doors::write_lift_edges`]), а не дверной флаг. Читает
    /// [`Self::use_lift`], визуальную половину двигает [`Self::door_part_pushes`].
    lifts: BTreeMap<String, doors::Door>,
    /// 2026-09-23, живой баг «платформа проехала сквозь хакера»: пассажиры едущего
    /// лифта — тела, стоявшие на клетках платформы в момент юза. Каждый кадр
    /// ([`Self::carry_lift_riders`]) их Z следует за фазой платформы, тем же ходом,
    /// каким матрицу платформы двигает [`Self::door_part_pushes`]. У оригинала
    /// переносит сама высота клетки (перестановка `sub_437A10` меняет высоту клеток
    /// платформы, а Z тела следует клетке); порт хранит мировую позицию тела, поэтому
    /// дельту высоты ведёт отдельная запись на время окна движения.
    lift_riders: Vec<LiftRide>,
    /// Детали уровня с непустой дорожкой ключей — визуальная половина дверей.
    /// Логическая половина живёт в [`Self::doors`] (фаза, [`crate::logic::doors::Door`]),
    /// дорожки ключей — здесь ([`super::keyanim::KeyTracks`]); каждый кадр
    /// [`Self::door_part_pushes`] выбирает дорожку на `фаза × длительность` и кладёт
    /// матрицу в рендер ([`GpuScene::set_draw_model_override`]) — ≙ `DynObject+2380`,
    /// который оригинал перезаписывает `sub_4282E0`'ом.
    anim_parts: Box<[AnimatedPart]>,
    /// The `.mllev` object placements' behaviour properties, kept because a door that opens has to
    /// find its own `sounds=` slots ([`crate::logic::objects::LevelObject::sounds`]).
    level_objects: objects::LevelObjects,
    /// Индексы дроу каждого размещения объектов — `индекс размещения в
    /// `document.object_placements` → индексы дроу`. Даёт сборка
    /// ([`StaticAssembly::object_draws`], по тем же меткам, что [`StaticAssembly::anim_draws`],
    /// но для ВСЕХ размещений, не только анимируемых): скрыть разрушенный объект — значит
    /// опустошить геометрию его дроу в [`Self::prepared`] ([`Debris`] и [`Self::gpu`]).
    object_draws: BTreeMap<usize, Vec<usize>>,
    /// Обломки разрушенных объектов уровня — скины
    /// `Animations/skins/items/{wood|metal|stone}_{1..5}.skin` ([ДАН], все пятнадцать в
    /// поставке), вылетающие из объёма части. Рисуются тем же конвейером, что дроп с трупа
    /// ([`Self::scattered_item_frame`]); полёт — [ДИЗ] ctor `sub_4EE760` + тик `sub_4EF230`
    /// (слои `ModelDestructEffect`), двигает [`Self::advance_destruction`] в [`Self::tick`].
    debris: Vec<Debris>,
    /// ОСКОЛКИ стекла — треугольники меша разрушенного объекта ([ДИЗ] ctor
    /// `sub_4D0430` + тик `sub_4D1570`, слой `GlassDestruct` системы `wood_destruct`).
    /// Геометрия каждого живёт отдельным дроу в [`Self::prepared`] (`shard:{obj}:{i}`),
    /// матрица положения/вращения пушится в рендер каждый кадр
    /// ([`Self::shard_pushes`] → [`super::gpu::GpuLevel::set_draw_model_override`], механизм
    /// дверей KDR-97); тик — [`Self::advance_destruction`] в [`Self::tick`].
    shards: Vec<Shard>,
    /// «исход 4»: ленивые трейсы мешей destructible-размещений —
    /// `индекс размещения → WorldTrace` мировых треугольников его дроу. Строится по
    /// первому запросу пули ([`Self::destructible_mesh_hit`]) из
    /// [`super::gpu::draw_raw_triangles`] с модельной матрицей дроу; уже разрушенные имена
    /// не запрашиваются (гейт в вызывающем), поэтому кэш не инвалидируется никогда —
    /// геометрия объекта статична.
    object_traces: BTreeMap<usize, WorldTrace>,
    /// `Scripts/Logic/alignment.txt` -- who counts as an enemy of whom, by SUBTEAM
    /// ([`PopulationPlacement::subteam`]). This is what the AI's target search asks; without it a
    /// computer side has no notion of an enemy at all. Empty when the file would not load, which
    /// makes every body neutral rather than failing the level.
    alignment: alignment::Alignment,
    /// `Scripts/Logic/panic.txt` -- the morale-to-state distribution every panic roll goes
    /// through ([`crate::logic::panic`]). Empty when the file would not load, and an empty table
    /// selects nothing, so every body simply stays calm.
    panic_table: panic::PanicTable,
    /// Блок F-b: `PanicPlayerDetails::PanicPlayerImp` глазами СЕАНСА, а не узла ИИ —
    /// `sub_556CA0`/`sub_557090`, обход реестра, который зовёт `PanicPlayer::assign` и при
    /// наличии поведения показывает экран паники (`sub_550B40`).
    ///
    /// ⚠️ **У оригинала объект ОДИН на всю игру, у порта их теперь `N + 1`**, и это названо
    /// расхождением, а не воспроизведением: `AiSide` уже носит свою копию
    /// ([`crate::logic::ai_turn`]) для второго рода вызывающих — узлов ИИ (`sub_5AD060` как гейт
    /// хода), — и ссылки на сцену у неё нет. Пока
    /// [`crate::logic::ai_turn::AiWorld::panic_reaction_playing`] отвечает `false`, обе копии
    /// назначаются и освобождаются внутри одного кадра, так что делить им нечего; это перестанет
    /// быть верным ровно тогда, когда появится реакция, живущая дольше кадра. Записано в
    panic_player: panic::PanicPlayer,
    /// The hidden-movement mask installed for the turn in progress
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
    /// Блок E ≙ the `AIUtilsDetail::EntityTake` `CameramanImp`'s slot 3 (`sub_52AB50`) builds:
    /// the timer that RE-ISSUES the camera's `LookAt` every 0.2 s while a watched activity runs
    /// ([`crate::logic::camera_take::EntityTake`], ticked by [`Self::advance_camera_take`]).
    ///
    /// `Some` from the moment a watched activity is built ([`Self::look_at_shown_activity`]) until
    /// the frame that activity ends; the camera rides the body for exactly that long.
    camera_take: Option<EntityTake>,
    /// `PLAN.md` A2: the ten `game.hidden_movement.*` checkbox bits the mask is built from,
    /// assembled by [`hidden_movement::checkboxes`] from the settings registry — the port's stand-in
    /// for the configurator `sub_50DC20`, which walks `off_7035F8[9..=18]` and ORs `0x100 << (i-9)`.
    ///
    /// ⛔ **Previous revisions hard-coded `0` here and the reasoning was wrong.** The note said the
    /// original's default was "unrecovered" because the shipped `system.cfg` carries no such key.
    /// A key absent from the file resolves to its REGISTERED default, and `sub_4908A0` registers
    /// all ten as `1` (disassembled at `0x490B2A..0x490BA0`). The zero is why the camera never
    /// followed a body in a live run, which is exactly the symptom the 2026-08-13 play-test hit.
    ///
    /// ⚠️ At the shipped defaults every AI move is therefore SHOWN, and a side of sixteen
    /// patrolling bodies takes real wall-clock time to play out. That is the original's behaviour;
    /// the player turns it off in the options screen. For a dev run, clear the word through
    /// [`Self::debug_set_hidden_movement`].
    hidden_movement_checkboxes: u32,
    /// A3 ≙ `game.anispeed`: the live playback multiplier, read off the settings registry at
    /// load instead of the compile-time [`crate::model::pose::DEFAULT_ANISPEED`] every consumer
    /// used to bake in.
    ///
    /// In `kdgame.exe` this is not scene state at all — every `Person`/`Vehicle` ctor re-reads the
    /// key (`0x441FE4`, `0x4423B0`) into `dword_70C378`/`dword_6F1EAC`, so the whole level runs on
    /// ONE number. This field is that number, and it must reach BOTH halves or the port breaks in a
    /// way no unit test would see: the RENDERER scales clip time by it
    /// (`crate::level::skin_pass::SkinPass::set_anispeed`, fed from [`Self::render`]) and the
    /// LOGIC divides root motion by it ([`crate::logic::movement::walking_speed`],
    /// [`crate::logic::movement::step_turn`], [`Self::anim_seconds`]). Feed one and not the other
    /// and a body's legs cycle at a speed its travel does not match.
    ///
    /// `1.5` on a stock install (no key in `system.cfg`); `3.0` once the original's `Options.exe`
    /// has saved once — see `docs/audit/recon-config-readers.md`.
    anispeed: f32,
    /// The last registry values [`Self::refresh_live_settings`] saw, so a change made by the
    /// in-game options screen reaches this running level and a value pinned by a test does not get
    /// overwritten. See that method's own doc.
    live_settings: LiveSettings,
    /// The last AI turn progress this scene logged, so the line is printed on real change
    /// rather than every frame. `sub_557040`'s quotient is what the original's own `HMForm`
    /// progress bar draws; this port has no overlay over the 3D frame at all, so the number goes to
    /// the log ([`Self::pump_turn_ring`]).
    last_progress_logged: f32,
    /// ≙ `FontMgr` (`sub_4B89E0`, singleton `dword_70E848`): every `.mlf` face the interface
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
    /// M8 block 9 ≙ `FormMgr` (`sub_54F5D0`, singleton `dword_70FDE0`) and the curtain it owns:
    /// the hidden-movement screen that covers the world while a computer side takes its turn.
    ///
    /// Raised from [`Self::pump_turn_ring`] on the [`TurnEvent::Started`] of a non-player side
    /// (≙ `ComputerPlayer`'s vtable-2 slot 1, `sub_5574D0` → `FormMgr::enter_hm`), lowered on the
    /// player's own (≙ `sub_556CA0`/`sub_557090` → `FormMgr::enter_game`).
    forms: crate::logic::hidden_movement_screen::FormMgr,
    /// D3 ≙ the counter `dword_711688` and the state `sub_634BD0`/`sub_6350B0` swap around it:
    /// the `sscene(...)` cutscene MODE ([`crate::logic::script_scene::ScriptSceneMode`]).
    ///
    /// Raised and lowered by the campaign's own acts through
    /// [`crate::logic::pol::world::ScriptWorld::enter_scene_mode`] — nothing else may touch it, the
    /// way nothing but a `SceneLock` touches the original's counter.
    scene_mode: crate::logic::script_scene::ScriptSceneMode,
    /// The device size [`Self::interface_overlay`] last drew at, which is what
    /// [`crate::logic::script_scene::ScriptSceneScreen`] measures its two bars against
    /// (≙ `sub_493130`/`sub_493140`, which the original reads inside the screen's constructor).
    /// Seeded with the authored base, so a scene that starts before the first frame still gets
    /// bars of the right proportion.
    scene_mode_size: (i32, i32),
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
    /// Which THEME of the quest log the `journal` tab is showing, and which ENTRY under
    /// it — positions (0-based) in [`crate::logic::pol::journal::Diary::themes`] and
    /// [`crate::logic::pol::journal::Diary::entries_of`].
    ///
    /// ≙ the pair the original's `JF_DiarySheet` keeps at `+28`/`+32` and SERIALIZES with the
    /// sheet (`sub_58E3C0` reads/writes both; `sub_593180` stores the theme there,
    /// `sub_591CE0` the entry), so the choice survives closing and reopening the journal:
    /// [`Self::open_screen`]'s `screen_page = 0` deliberately does not touch these.
    journal_theme: usize,
    /// See [`Self::journal_theme`].
    journal_entry: usize,
    /// Курсор листа новостей — индекс в [`crate::logic::pol::journal::NewsPool`].
    /// Канал выводится из самой записи (`NewsInfo::channel`); up/down (`58EAF0` коды 0/1)
    /// циклично меняют канал, left/right (2/3) — запись внутри канала.
    news_cursor: usize,
    /// Открытый редактор дневника — `sub_470CF0`: `Some(Header)` — ввод
    /// заголовка новой темы (`theme_edit` виден), `Some(Content)` — ввод текста новой
    /// записи (`content_edit`); `None` — обычный показ. Закрывают его `ok` (принять,
    /// команды 5/6) и `cancel`/`Esc` (`sub_470830(...,1)`, `sub_471CC0`).
    journal_editor: Option<JournalEditorKind>,
    /// Буфер ввода — то, что оригинал читает из виджета `edit` слотом
    /// `sub_471210(0|1)` при принятии. Держится сценой, потому что ввод приходит
    /// клавишами (`UiEvent::Key`), а не через тело виджета.
    journal_editor_text: String,
    /// Вопрос об удалении, ждущий ответа — `sub_58ED90` команды 1/3 показывают
    /// `jf_can_erase_theme`/`jf_can_erase_entry` (`sub_550A90` → модальный `QuestionBox`)
    /// и удаляют ТОЛЬКО на «да». Поле несёт вопрос ВМЕСТЕ с тем, чей он: у вопроса
    /// журнала свой насос — [`Self::pump_journal_question`] — потому что общий
    /// [`Self::question`] живёт под оверлеем меню (`pump_ingame_menu`), а дневник
    /// спрашивает при закрытом меню.
    journal_question: Option<(crate::shell::question_box::QuestionBox, JournalEraseKind)>,
    /// Модальное описание флага (`FlagDescScreen`, `sub_45DCF0`) — `None` пока
    /// игрок не кликнул по маркеру карты. Пока висит, ест весь ввод (`45F7E0`).
    flag_desc: Option<FlagDescWindow>,
    /// Нажатие на `ok` модального окна — закрывает только отпускание над той же
    /// кнопкой (`sub_45EA50`, фаза 3).
    flag_desc_ok_pressed: bool,
    /// Режим карты NavigationSheet — `sub_471BB0` кнопки `localmap`/`citymap`,
    /// показ через `sub_472980(0|1)`. Конструктор (`sub_46F5B0`) зажигает `localmap`
    /// (`this+124 = 1`), поэтому 0 — стартовое значение.
    navigation_mode: usize,
    /// Карта эпизода (`MapEpisode<эпизод+1>` — runtime-диалог `sub_471FB0`),
    /// разобранная в виджеты для рисования и кликов по меткам уровней.
    navigation_episode: Option<EpisodeMap>,
    /// Последний ключ HotLine — чтобы менять текст только при изменении
    /// (`sub_470080`'s хвост: сравнение с текущим текстом `hot_line` перед SetText).
    hot_line_key: String,
    /// `Scripts/interface/HotLine.txt` — дерево ключей «контекст.виджет →
    /// строка». Ключ листа = `<колонка>.<имя строки>` (колонка `default` — строка как
    /// есть). Читается лениво, один раз, как остальные таблицы.
    hot_line_table: Option<std::collections::BTreeMap<String, String>>,
    /// Реестр знаний игрока ≙ глобалы `0x70F5C4/C8/CC` оригинала (см.
    /// [`crate::logic::handbook`]) — то, что вкладка `database` журнала показывает.
    handbook: crate::logic::handbook::Handbook,
    /// Какая из четырёх под-вкладок листа `DatabaseSheet` активна — индекс в
    /// [`crate::logic::handbook::UNITS`]. ≙ `sheet+22` (`sub_471FA0`); при ОТКРЫТИИ журнала
    /// берётся первая непустая (`sub_5913A0`, ветка `a2 == 1` — безусловный выбор первой
    /// непустой, прежний выбор не хранится).
    database_page: usize,
    /// Позиция просмотра каждого юнита: `(тема, запись)` по
    /// [`crate::logic::handbook::Unit`] — ≙ `this+1` внутри юнитов оригинала (переживает
    /// закрытие журнала; `open_screen`'s `screen_page = 0` её не трогает).
    database_cursor: [(usize, usize); 4],
    /// Таблицы для карточек (`people.txt`/`tech.txt`/`forces.txt` + `locale2`) ≙ фабрики
    /// `Info`-объектов. Грузится лениво при первом показе вкладки — тем же приёмом, что
    /// [`Self::trader_table`] (чтение при показе экрана, не при загрузке уровня).
    handbook_catalog: Option<crate::logic::handbook::HandbookCatalog>,
    /// Счётчик изменений реестра ≙ `dword_710F24`, который `sub_57CBF0` дёргает и из
    /// `Diary::Add`, и из `Archive::Add`: «В журнал добавлена запись» ([`Self::poll_journal`])
    /// отвечает и на info-записи, не только на квестовые.
    handbook_stamp: u64,
    /// Снимок [`Self::handbook_stamp`] последнего оповещения ≙ `dword_710F20` (`sub_57CC60`).
    handbook_seen: u64,
    /// Баннер карточки, посчитанный [`Self::sync_in_game_screens`] на кадр — отрисовка
    /// ([`Self::interface_overlay`]) кладёт его в `image_place` поверх листа, тем же приёмом,
    /// что портрет окна реплики: виджет `image_place` объявлен типом `widget` и картинок в
    /// таблице не несёт.
    database_banner: Option<String>,
    /// Реестр карт — имена уровней, где побывал игрок. ≙ список синглтона
    /// `0x70FC14` (`sub_52B920`), который `sub_52C870` наполняет на КАЖДОМ входе в уровень
    /// (`UsualLevelEnter`, `0x510A51`): имя уже в списке — no-op, новое — push_back и
    /// `sub_57CBF0()` (общий счётчик «В журнал добавлена запись»). Переезжает между уровнями
    /// в [`Incoming::maps`], как камера и генератор; новая игра сносит его (`sub_50E530`).
    visited_levels: Vec<String>,
    /// «появилась новая карта» ≙ `byte_70FC20` реестра. Взводится добавлением
    /// нового имени ([`Self::visited_levels`]), гасится активацией листа navigation — кликом
    /// по вкладке (`sub_591650`); им жив [`Self::navigation_update_lit`], предикат
    /// `sub_58D9E0` → `sub_52D190`.
    navigation_dirty: bool,
    /// Выбор первой непустой под-вкладки database (`sub_5913A0`, ветка `a2 == 1`)
    /// выполнен на этом уровне. Форма журнала у оригинала живёт СЕССИЮ (`unk_70FDB4`), так что
    /// выбор с началом не повторяется; порт живёт уровнем — на нём и гасим флаг.
    database_activated: bool,
    /// Локальная карта вкладки navigation — `Levels/<уровень>.tga`, посчитанная
    /// [`Self::sync_in_game_screens`]; рисуется в `level_map` тем же приёмом, что баннер
    /// database (`widget` картинок в таблице не несёт; `sub_472980`, ветка localmap).
    navigation_map: Option<String>,
    /// Точки [`NAVIGATION_FLAG_TABLE`] текущего уровня — маркеры
    /// `Levels/Flags/<цвет>_n.tga` в координатах картинки карты [ДАН].
    navigation_flags: Vec<NavigationFlag>,
    /// Полная таблица [`NAVIGATION_FLAG_TABLE`], прочитанная один раз лениво — та же роль, что
    /// у [`Self::handbook_catalog`] и [`Self::trader_table`].
    navigation_flag_rows: Option<Vec<NavigationFlagRow>>,
    /// **Кнопка открытого экрана, ЗАЖАТАЯ прямо сейчас** — `Button+0x40 == 1` (`Pushed`) у
    /// оригинала, и одновременно ответ на вопрос «по какой кнопке было нажатие», без которого
    /// отпускание не знает, чьё действие выполнять.
    ///
    /// `[ДИЗ]` `sub_4BD3E0` (`0x4BD3E0`) разводит их так: НАЖАТИЕ ставит `Pushed` и больше ничего,
    /// а действие (слот 48 у хозяина) выполняет ОТПУСКАНИЕ, возвращая кнопку в `Selected`. Порт
    /// делал действие прямо на нажатии, поэтому нажатую картинку не успевал показать никто:
    /// окно реплики закрывалось в том же кадре (находка владельца 2026-08-19, находка 2).
    /// P2/K-3: пара `(лист-диспетчер, виджет)` — отпускание должно знать и то, куда
    /// диспетчировать действие (вложенный лист журнала диспетчится СВОИМ именем), и что
    /// именно было вдавлено.
    armed_screen_button: Option<(String, String)>,
    /// B3 ≙ `GameScreen`'s OWN `OptionsScreen` child, the one `sub_465160` news with
    /// `operator new(0xA8)` -> `sub_47CCC0` and immediately puts into **mode 1** (`0x4651E6
    /// push 1; call 0x4807E0`). `M` (DIK `0x32`) and HUD button 8 both open it (`sub_56B350`), and
    /// while it is up `FormMgr::pump` (`sub_54F6E0`) does not tick the game form at all --
    /// [`Self::tick`]'s own pause.
    ///
    /// ⚠️ **Structural divergence, deliberate.** In the original this is a CHILD SCREEN of
    /// `GameScreen` (`Screens::show(7)` makes it the active child, exactly like `InventoryScreen`),
    /// so it would belong in [`IN_GAME_SCREENS`]. This port models it as a separate OVERLAY
    /// instead, because [`crate::shell::options_screen::OptionsScreenView`] is a widget with its
    /// own state (25 staged values, a live `OptionsWrapper`, a drag) rather than a sheet the table
    /// renderer can draw -- and putting `Options` in [`IN_GAME_SCREENS`] would have the table
    /// renderer paint an empty sheet straight over it.
    options: Option<crate::shell::options_screen::OptionsScreenView>,
    /// The SAME dialog as [`Self::options`] while it is down — `sub_465160` builds its child once
    /// and `back` only clears the child's active flag, so the staged values, the raised `dirtyNew`
    /// flags, the open tab and the chosen tip of the day all survive a close in the original.
    ///
    /// Two fields rather than one object plus a flag because `self.options.is_some()` is what a
    /// dozen readers already mean by "the menu is up" — including [`Self::tick`]'s pause. Moving the
    /// object aside keeps every one of them honest; adding a flag would have left each of them able
    /// to get it wrong.
    parked_options: Option<crate::shell::options_screen::OptionsScreenView>,
    /// ≙ байт `+18` синглтона `dword_7112EC` — «игра кончена» (`sub_5C37F0` его
    /// читает). `None` — игра идёт; `Some(win)` — флаг поднят (`true` — `wingame`, `false` —
    /// `loosegame`). Пишут его только два акта конца игры — то же четыре места записи, что
    /// снял побайтовый скан оригинала: `0x5C32B1` (ctor, 0), `0x5C3AC3` (0 — сброс новой игры),
    /// `0x630BCB` (`WinGameAct`, 1), `0x63331C` (`LooseGameAct`, 1).
    ///
    /// ⚠️ **Лежит на СЦЕНЕ, а не в `PolRuntime`**, хотя у оригинала байт — поле скриптового
    /// синглтона: читатель флага — кадровый цикл УРОВНЯ ([`GpuScene::tick`] ≙ ветка флага
    /// `sub_46B900`, `[ДИЗ 0x46bb21: test al,al; jne 0x46bb2c]`), а в оригинале флаг держится
    /// до сброса новой игры (`sub_5C3AC0`). Порт достигает того же наблюдаемого: сцена с
    /// поднятым флагом сносится сменой сцены (титры/меню), и любая новая игра строит сцену
    /// заново, с флагом вниз — это и есть роль ctor-сброса.
    game_ended: Option<bool>,
    /// Отложенная смена сцены на ФОРМУ МЕНЮ — победный путь `wingame`
    /// (`sub_47B240(sub_403D20(), off_6F28AC)`, `off_6F28AC` = `CreditsMenu`,
    /// recon-menu-graph). Второй потребитель контракта §6 рядом с
    /// [`Self::pending_level_change`]: `end_game` зовётся ИЗНУТРИ тика очереди актов
    /// ([`Self::pump_campaign`]), где сцена не может заменить сама себя.
    pending_shell_menu: Option<&'static str>,
    /// B3: the `exit` button's confirmation (`sub_47A9C0` on `mm_exitfromgame`). Lives beside
    /// the menu rather than inside it because the original's is a nested `ModalLoop` and this port
    /// cannot block -- see [`crate::shell::question_box`]. While it is up it takes the mouse first.
    question: Option<crate::shell::question_box::QuestionBox>,
    /// ЧЕЙ вопрос сейчас висит в [`Self::question`] — выхода
    /// ([`OptionsOutcome::ConfirmExit`]) или перезаписи занятого слота (`mm_resaving`,
    /// `sub_47DC30`). У вопроса перезаписи свой «да» — не снос уровня, а запись сейва.
    /// `None` при поднятом `question` — вопрос выхода (так его ставили до волны 3).
    resave_question: Option<crate::logic::saves::SaveSlot>,
    /// Каталог сейвов `<игра>/saves`, откуда пишутся и читаются слоты.
    /// По умолчанию — рядом с корнем ассетов; тесты подменяют швом
    /// [`Self::debug_set_saves_dir`].
    saves_dir: std::path::PathBuf,
    /// «Вы действительно хотите выйти на уровень %s?» — the SECOND place the original raises the
    /// yes/no box, and the one the 2026-08-16 live run found missing entirely.
    ///
    /// **[ДАН]** the sentence is `gf_can_exit_level` in `Scripts/Logic/str_res.txt:105`; **[ДИЗ]**
    /// `sub_569F30`'s state `6` (`0x569F30`, the only xref of that key) formats it with the
    /// destination's `LevelName` and passes it to `sub_550A90` → `sub_46B260` → `sub_47A9C0`, the
    /// same box [`Self::question`] already is.
    ///
    /// A SEPARATE field rather than a second user of [`Self::question`]: that one is the in-game
    /// menu's, answered inside [`Self::pump_ingame_menu`], which only runs while
    /// [`Self::options`] is up — and this question is asked with no menu open at all. Two fields
    /// also keep the two `yes` branches (quit to the main menu / walk to the next map) from ever
    /// being confused for one another.
    exit_question: Option<ExitQuestion>,
    /// **V1b** окно `gqs_add_hero` «Взять %s в команду?».
    ///
    /// Третье модальное окно уровня и третье отдельное поле — по той же причине, что и второе:
    /// у каждого свой «да». Здесь «да» не делает НИЧЕГО сам, он только кладёт ответ, а вступление
    /// выполняет акт `add_hero`, который всё это время держит очередь
    /// ([`crate::logic::pol::act_entity::recruit_update`]). Так и у оригинала: окно показывает
    /// `sub_5C71E0` изнутри `sub_5C62E0`, и вступление идёт следующей строкой той же функции.
    recruit_question: Option<RecruitQuestion>,
    /// п.30 аудита (§D): висящий вопрос увольнения из экрана героя — см.
    /// [`DismissQuestion`]. Модален: пока висит, ест весь ввод
    /// ([`Self::pump_dismiss_question`]).
    dismiss_question: Option<DismissQuestion>,
    /// **N5.** «Вы желаете отдать предметы?» (`qqs_want_give_item`) — модальная форма тракта
    /// «принеси предмет» (`sub_629330` → `sub_550A90`). Четвёртое модальное окно уровня и
    /// четвёртое отдельное поле — по той же причине, что и предыдущие три: у каждого свой «да».
    /// Поднимается кампанией из кадра
    /// ([`crate::logic::pol::world::ScriptWorld::bring_ask`]), кормится событиями, ответ ждёт
    /// [`crate::logic::pol::world::ScriptWorld::bring_answer`].
    bring_question: Option<BringQuestion>,
    /// M8/B3-1: `Scripts/interface/InventorySlots.txt`, read once and memoized -- the original
    /// keeps this table in a global (`dword_7111F0`) rather than re-parsing it every frame,
    /// [`InventoryFormImp3::ctor`]'s own choice ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]'s
    /// doc). `None` until [`Self::inventory_layout`] first needs it, and permanently `None` (with
    /// one [`Self::post_message`]) if the shipped table fails to load at all.
    inventory_slot_table: Option<crate::logic::slots::SlotTable>,
    /// `Scripts/Logic/str_res.txt` — the text behind every key the engine carries around.
    /// Empty when the table is unreadable, which makes every message resolve to the blank
    /// `sub_5230E0` itself produces for an unknown key.
    strings: crate::logic::str_res::StringTable,
    /// **E1: `Scripts/pol/locale.txt`** — текст и озвучка каждой реплики кампании.
    ///
    /// ≙ ленивому синглтону `sub_5C6100` оригинала. Лежит на сцене, а не в
    /// [`crate::logic::pol::runtime::PolRuntime`] (где своя копия уже есть — её читает `addrec`),
    /// потому что спрашивает его МИР: `say` доходит до уровня через
    /// [`crate::logic::pol::world::ScriptWorld::say_show`], а тот вызван ИЗНУТРИ
    /// `runtime::with(...)` — второй заход в тот же `RefCell` был бы отказом на ровном месте.
    /// Файл читается один раз на загрузку уровня; промах ключа не ошибка, а показанная игроку
    /// строка `No such phrase: <key>` ([`crate::logic::locale::Locale::say`]).
    phrases: crate::logic::locale::Locale,
    /// **E4: `Scripts/pol/random_phrases.txt`** — кому какие типовые фразы позволены.
    /// ≙ ленивому синглтону `dword_71135C` (`sub_5CD4C0`). Пустая таблица = болтовня молчит, и это
    /// поведение оригинала без файла.
    random_phrases: crate::logic::random_phrases::RandomPhrases,
    /// **E1: открытое окно реплики** — ≙ `DialogScreen` в состоянии «жетон `+92` ещё не взведён».
    ///
    /// `Some` ровно тогда, когда очередь скриптовых актов заморожена ожиданием игрока
    /// ([`crate::logic::pol::act_say`]). Закрывают его только кнопка `back` и четыре клавиши
    /// [`crate::logic::say::CLOSING_KEYS`] — ни таймера, ни автозакрытия по звуку в оригинале нет
    say_window: Option<crate::logic::say::SayWindow>,
    /// **E1:** какой экран был открыт ДО реплики. `[ПСК]` `sub_45D720` запоминает состояние
    /// каждого брата-виджета в битовую маску и восстанавливает его на выходе; у порта «братья» —
    /// это один текущий экран ([`crate::logic::screens::Screens`]'s own doc), поэтому и
    /// запоминается один.
    say_screen_before: crate::logic::screens::GameScreenState,
    /// ≙ the original's message pane -- the lines `sub_56E350` posts, newest last.
    ///
    /// ACCUMULATIVE, like the original's textbox storage —
    /// its scroll returns early lines, so nothing is ever drained here. [`MESSAGE_WINDOW_LINES`]
    /// bounds only what [`Self::hud_state`] shows, never this model. (The original's pane fades
    /// entries out on a timer this port has not read; a made-up timeout would have been a
    /// made-up NUMBER, so the port never carried one.)
    messages: Vec<String>,
    /// Сколько строк лента прокручена ВВЕРХ от низа (`0` — прижата к
    /// свежим). ≙ скролл собственного `textbox` ленты: стрелки `message_scroll_up`/
    /// `message_scroll_down` (левый столбик `MessageWindow.txt`) крутят его ПОСТРОЧНО —
    /// `sub_465BD0` жмёт `textbox`-слот 55 (`+220`) с шагом `1` — а `sub_464590` (пост строки)
    /// тем же слотом с кодом `3` ПРИЖИМАЕТ показ к концу: новое сообщение возвращает читателя
    /// к свежим строкам, откуда бы он ни листал.
    message_scroll: usize,
    /// Насколько лента ВЫДВИНУТА — три ступени `GameScreen::MessageWindow`
    /// (`this+96`, цель `f24`, диапазон `this+84..this+88`). Каждое нажатие правого столбика
    /// (`message_up`/`message_down`, зоны `GameScreen.txt`) или `Num +`/`Num −` двигает цель на
    /// ПОЛОВИНУ высоты окна (`sub_464BA0`/`sub_4647A0`: `pos ± (max−min)·0.5`, клампы), анимация
    /// `sub_467620` везёт туда текущую позицию (`this+92`) со скоростью `144.96 px/s` (`this+100`)
    /// и по пути СЖИМАЕТ регион текстбокса. Конструктор `sub_463200` оставляет окно утопленным
    /// (`f24 = f22`), и `sub_56E350` перед каждым постом поднимает утопленную ленту ровно на один
    /// шаг — потому «по умолчанию лента в уменьшенном размере»: её подняло первое же сообщение
    /// уровня.
    message_extent: MessageExtent,
    /// Текущая ВИДИМАЯ высота ленты в пикселях — летит к
    /// `message_extent.pixels()` со скоростью `sub_467620` (`144.96 px/s`). Пока летит, лист
    /// рисунка сдвинут вниз на разницу (низ окна прижат к низу экрана), а окно строк уже
    /// финальное: текстбокс оригинала прижат к концу, верхние строки просто обрезаются клипом.
    message_extent_anim: f32,
    /// Левый столбик ленты ПОД курсором и сколько повтора накопилось —
    /// hover-скролл `message_scroll_up`/`message_scroll_down` (`sub_465BD0` крутит и на Press,
    /// и на событие `4`). Код `4` у остальных виджетов — это приход курсора, и стреляет он
    /// однократно; повтор «с определённой скоростью» — [ДИЗ] допущение порта: пока курсор стоит
    /// на стрелке, скролл повторяется каждые [`MESSAGE_ARROW_REPEAT`] мс.
    message_arrow_hover: Option<(MessageArrow, f32)>,
    /// ≙ `dword_710F20`: this form's SNAPSHOT of the diary change counter
    /// ([`crate::logic::pol::runtime::PolRuntime::journal_stamp`], ≙ `dword_710F24`). Taken the
    /// moment [`Self::poll_journal`] decides the pane must be told — the same split the original
    /// has: the counter belongs to the diary, the snapshot to `GameFormImp` (`sub_57CC60` writes
    /// its own global).
    journal_stamp: u64,
    /// ≙ `GameFormImp+84`: the level-clock reading the next diary poll is due at.
    /// Re-armed to `clock + [`JOURNAL_POLL_PERIOD`]` on every poll, exactly as `sub_569F30`'s
    /// `this+84 = this+85 + dword_70D960` does.
    journal_poll_due: f32,
    /// The scene's own generator. The original keeps two global states and draws from them
    /// for every combat decision; this port had none outside level generation at all, so a shot
    /// fired from the running game had nothing to roll against.
    ///
    /// Seeded from the level name, the same way the population's own generator is, so a session is
    /// reproducible. ⚠️ What the ORIGINAL seeds its generators with is unresolved (recon note
    /// `0x510BE0`), so this is the port's own choice and not a recovered one.
    rng: Lehmer,
    /// `sub_5C3800`'s global flag -- **combat mode**, i.e. "is there a body hostile to the
    /// PLAYER'S FACTION on this level at all". `sub_5C3D60` recomputes `sub_5C38F0()` and, on a
    /// change, enters (`sub_5C39D0`, event `0x18`) or leaves (`sub_5C3AE0`, event `0x17`) combat.
    /// Everything that reads it reads it INVERTED -- hence the name here and on every parameter
    /// this is passed to: `true` = in combat = MP accounting on.
    ///
    /// ⛔ **`sub_5C3800` returns the OPPOSITE of this field**, and the reading is now a
    /// disassembler fact rather than a Hex-Rays guess: `0x5C3800` is
    /// `cmp byte [ecx+0x10], al; sete al`, i.e. "NOT in combat", and its consumer
    /// (`0x468328`) takes the `"--"` branch exactly when it answers non-zero.
    ///
    /// **There is NO visibility term in the original's predicate** -- see
    /// [`Self::recompute_combat_mode`] and `docs/audit/recon-combat-mode-k1-k3.md` §2.
    /// What it gates, per recon note `0x5C3800`: MP deduction (`sub_518DF0`), the
    /// accessibility overlay (`sub_530530`: out of combat EVERY reachable hex is in range), the
    /// cursor's price/shortfall readout (`sub_572470`), and turn passing (`sub_557150`: out of
    /// combat the PLAYER's turn does not pass at all).
    ///
    /// Derived by [`Self::recompute_combat_mode`] from the level's POPULATION and
    /// `alignment.txt`, which is what the original derives it from.
    combat_mode: bool,
    /// test/capture pin for [`Self::combat_mode`] -- [`Self::debug_pin_combat_mode`]'s own doc.
    /// `None` in every ordinary session: the flag is then whatever the population says.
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
    /// because the audit's blocker was renumbering (`docs/audit/m6-combat.md` F7): a entity number
    /// is this scene's body id everywhere, so nothing may be removed from
    /// [`Self::bodies`] -- but the loot has to leave the body, and a registry keyed
    /// by its own index is exactly how the original stores it.
    ///
    /// ⚠️ **Nothing picks an item back up.** `WorldDrops::take` exists and is the original's own
    /// "pick it up" seam; this port has no inventory screen, so what a drop produces today is a
    /// registry entry and a log line.
    /// Рисовать дроп СТАЛО -- модели лежащих предметов строит
    /// [`Self::scattered_item_frame`] из этого реестра (у оригинала запись и модель тоже
    /// рождаются одним жестом, `[ДИЗ 0x53DD60]`).
    world_drops: crate::logic::death::WorldDrops<carried::Carried>,
    /// Случайные угол и масштаб каждой лежащей вещи, по одному броску на предмет
    /// (`[ДИЗ 0x40F5CF..0x40F604]`). Ключ -- номер записи реестра; записи, которых больше нет,
    /// выгляд вместе с моделью (`sub_545B60` -> `sub_401720`), что и делает
    /// [`Self::scattered_item_frame`]'s `retain`.
    scattered_looks: BTreeMap<usize, ScatteredLook>,
    /// Разрешённые виды лежащих предметов по ключу скина. `None` -- «не открылся
    /// даже What_is» (диагностика дана один раз на ключ); кэш живёт на сцене, чтобы вид
    /// грузился один раз, как скин у оригинала грузится один раз на предмет.
    scattered_kinds: BTreeMap<String, Option<std::sync::Arc<super::gpu::ScatteredItemKind>>>,
    /// **`R4b`: дом трупа** — всё, что от погибшего тела осталось после того, как `R4c` сняла его
    /// запись из общего списка.
    ///
    /// `[ДИЗ 0x518C5B..0x518C63]` смерть НЕ снимает узел показа со сцены (у `sub_50B960` и
    /// `sub_5C6960` на этом месте стоит `sub_546430`, у смерти его нет), а `sub_51F590` тут же
    /// уничтожает саму сущность ⇒ труп у оригинала есть только на стороне отрисовки. Устройство,
    /// доказательства и «почему список, а не таблица по номеру» — в доке
    /// [`crate::logic::death::Corpse`]; состав показа — [`CorpseDisplay`].
    ///
    /// Заполняется [`Self::retire_dead_body`], сдвигается [`Self::undraw_bodies`], читается тремя
    /// сборщиками пересборки ([`Self::all_body_transforms`] и соседи).
    corpses: crate::logic::death::Corpses<CorpseDisplay>,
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
    /// Блок B: `Scripts/Interface/Cursors.txt`, каким его держит `MenuMgr::ic_MouseCursor`
    /// (`0x478430`) — двенадцать строк, порядок строки = индекс картинки.
    ///
    /// Читается один раз в [`load_interface`], рядом с остальными листами интерфейса. Пустая
    /// таблица (файла нет) — не ошибка: [`Self::cursor_mode`] тогда оставляет системный курсор
    /// видимым, вместо того чтобы отнять у игрока и системный, и свой.
    cursor_table: crate::logic::cursors::CursorTable,
    /// Блок B: менеджер курсора ЭТОГО кадра — то, что `sub_570DA0` (`GameForm::updateCursor`)
    /// пересчитывает каждый кадр перед тем, как снимок устройства нарисует картинку.
    ///
    /// ⚠️ **Переехало сюда из клика.** До 2026-08-13 `sub_56ED30`'s chain был посчитан только
    /// внутри [`Self::handle_tactical_click`], то есть один раз на нажатие; рисовать курсор так
    /// нельзя — картинка отставала бы на клик. Разведка
    /// говорит прямо: цепочка живёт в кадровом
    /// `sub_570DA0`, а `mgr->onClick` (слот 1) вызывается ПОСЛЕ неё и только при ЛКМ. Значит
    /// кадровый пересчёт — это не оптимизация порта, а собственный порядок оригинала.
    ///
    /// Стартовое значение — [`CursorManager::Null`], чей `onClick` — `nullsub_1`: клик, успевший
    /// прийти до первого кадра, не сделает ничего, а не сделает что-то не то.
    cursor_manager: CursorManager,
    /// M8/B3-2: предмет «на курсоре» -- `DragDropManager`'s собственное состояние, а не
    /// per-body поле: разведка не знает отпускания кнопки
    /// вовсе, только клик-взял/клик-положил, и оба хода идут через ОДИН общий курсор игрока, а не
    /// через выделенное тело. Замена прежнему `selected_item` (M8/B3-1): раньше клик по слоту
    /// просто ПОМЕЧАЛ предмет для карточки, которой ещё не было; теперь клик СНИМАЕТ предмет с
    /// экрана либо кладёт снятый раньше -- отдельного «выделения» в оригинале не существует вовсе.
    /// `None` — курсор пуст, как при заходе на уровень.
    held_item: Option<crate::logic::slot_drag::Held>,
    /// Блок A: где лежат предметы `InventoryScreen`, пока экран открыт —
    /// [`crate::logic::slot_view::CellMemory`], то есть объект вида оригинала ([ДИЗ]
    /// `0x48436C–0x48437C`), а не поле предмета.
    ///
    /// До этого блока [`Self::interface_overlay`] пересобирал раскладку first-fit'ом КАЖДЫЙ КАДР,
    /// и предмет уезжал из ячейки, куда его положил игрок, на первом же кадре после сброса.
    /// Обнуляется в [`Self::open_screen`] — `SlotStrategy::Fill` (`sub_5B2190`).
    inventory_cells: crate::logic::slot_view::CellMemory,
    /// Восемь временных прибавок `StandartLeveluper`
    /// (`this+12..this+40`), в порядке [`crate::logic::levelup`]: сила, ловкость, реакция,
    /// точность, интеллект, механика, зрение, HP.
    ///
    /// Живут, пока лист персонажа распределён: плюс/минус (`sub_58A310`/`sub_589AF0` через
    /// [`Self::handle_screen_widget`]) пишут ТОЛЬКО их — каналы тела и `free_points` не тронуты
    /// до применения (`sub_589840`, [`Self::leveluper_commit`]), которое делает закрытие листа
    /// или смена героя (`sub_58AA00`); после применения массив снова нулевой, поэтому «повторное
    /// открытие — прибавки обнулены». Деструктор (в оригинале `sub_5897B0`) коммита не вызывает.
    leveluper_temps: [i32; crate::logic::levelup::TRAIT_COUNT],
    /// Блок A: то же самое для `TradeScreen`. Отдельное поле, а не общее с
    /// [`Self::inventory_cells`]: индексы групп у двух экранов свои
    /// ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`] против
    /// [`crate::logic::slots::TRADE_SLOT_BINDINGS`]), и общая карта означала бы, что ячейка,
    /// назначенная в рюкзаке, применяется к прилавку.
    trade_cells: crate::logic::slot_view::CellMemory,
    /// Блок F: над каким предметом висит курсор и как давно —
    /// [`crate::logic::slot_view::IconInterest`], вход подсветки «патрон подходит стволу».
    ///
    /// Одно поле на оба экрана (инвентарь и торговля): держит оно ПАРУ `(группа, номер)` внутри
    /// той раскладки, что нарисована сейчас, а нарисована всегда ровно одна — открытый экран
    /// забирает кадр целиком ([`Self::interface_overlay`]). Гасится в [`Self::open_screen`]
    /// вместе с ячейками.
    icon_interest: crate::logic::slot_view::IconInterest,
    /// M8/B3-2: `dword_70FBAC`, кошелёк отряда -- [`crate::logic::trade::Purse`]. До этого блока
    /// нигде в живой игре не читался и не писался: деньги сквозь `Take` (`sub_52C360`) -- первый
    /// путь, который их вообще куда-то зачисляет.
    purse: crate::logic::trade::Purse,
    /// M8/B3-3: `Scripts/interface/TradeSlots.txt`, memoized the same way
    /// [`Self::inventory_slot_table`] is -- see that field's own doc, `dword_7111F0` serves both
    /// `InventoryFormImp3::ctor` and `ShopFormImp::ctor`.
    trade_slot_table: Option<crate::logic::slots::SlotTable>,
    /// M8/B3-3: `Scripts/Logic/traders.txt`, memoized the same lazy-load-once way
    /// [`Self::trade_slot_table`] is. Not threaded up from [`load_population`] alongside
    /// [`Self::item_tables`] (which reads the SAME file, through `PeopleTables::traders`)
    /// because that function's `people` goes out of scope long before this screen exists to want
    /// it -- a second, screen-scoped read is one small file, not a redesign of that function's
    /// ownership for a caller most levels never reach.
    trader_table: Option<crate::logic::trade::TraderTable>,
    /// M8/B3-3: `S_TRADE`'s own contents -- the items the player has put up for sale this session.
    /// ⚠️ **This is the SELLING area, not the trader's stock** -- see
    /// [`crate::logic::slots::TRADE_SLOT_BINDINGS`]'s own doc and `docs/audit/m8/recon-trade.md`
    /// §2: `S_TRADE`'s decorator (`MarketSlotDecorator`) has no `Inventory` behind it any more than
    /// the floor (`S_GROUND`, [`Self::world_drops`]) does, so it is this scene's own `Vec`, cleared
    /// by [`Self::click_trade_slot`]'s `sell` handler rather than tied to any body or hex.
    ///
    /// **(D22/`589060`):** лот прилавка — это НАСТОЯЩИЙ экземпляр предмета
    /// ([`CounterLot`]) плюс номер тела, который его выложил. Контракт закрытия торговли
    /// требует возврата непроданного «исходные экземпляры исходному владельцу» и прямо
    /// запрещает связывать его с «нынешним выделенным бойцом»: поэтому владелец запоминается
    /// В МОМЕНТ выкладывания, при [`Self::click_trade_slot`], и переживает смену героя.
    trade_counter: Vec<CounterLot>,
    /// M8/B3-3: which item of the CURRENT tab's filtered stock list is highlighted --
    /// `up_buy`/`down_buy` page through it, `buy` reads off it. Clamped to the current tab's list
    /// length wherever it is read, rather than kept in range on every write, because the list itself
    /// changes size the moment a `buy` empties one row.
    trade_selected: usize,
    /// Блок C: **с КАКИМ торговцем** идёт торговля — тем, к телу которого игрок кликнул и к
    /// которому боец подошёл, а не «первым посаженным на уровне».
    ///
    /// В оригинале этого поля нет и быть не может: `sub_572110` (`0x572110`) получает торговца
    /// АРГУМЕНТОМ — визитор вызван на конкретной сущности через `TraderEntity::Accept`
    /// (`0x5AFC70`, слот 2) — и передаёт его прямо в `sub_550E90` (`0x550E90`), открывающий экран.
    /// У порта экран и его данные живут в `GameScene`, а не в объекте формы, поэтому аргумент
    /// приходится где-то держать; это поле и есть тот аргумент.
    ///
    /// Заполняется [`Self::open_trade_with`] и обнуляется [`Self::open_screen`] на любом ДРУГОМ
    /// экране: закрыли торговлю — партнёра больше нет.
    trade_with: Option<usize>,
    /// **/баг26:** прилавок, отложенный до конца разговора. У оригинала вопрос выдачи
    /// «Вы желаете отдать предметы?» модален ВНУТРИ обхода подписчиков `on_talk` (`sub_629330` →
    /// `sub_550A90`), поэтому шаг 2 визитора торговца `sub_572110` — гейт `sub_5C2060` — видит
    /// его ИСХОД: на «да» очередь уже несёт акты `on success`, и экран в этот клик не открывается
    /// вовсе; реплика играется ДО прилавка, а не поверх него. Порт поднимает вопрос кадрами
    /// позже ([`crate::logic::pol::runtime::PolRuntime::pump_bring_deliveries`]), поэтому визитор
    /// ставит сюда торговца, а открывает экран кадровый насос ([`Self::pump_campaign`]) — когда
    /// разговор доигран (очередь пуста и выдача resolved).
    ///
    /// Сбрасывается открытием экрана ([`Self::open_trade_with`]) и заменой новым визитором.
    trade_pending: Option<usize>,
    /// Блок C, E2: цель, к которой боец ИДЁТ прямо сейчас — «подход», между кликом и
    /// разговором (а для торговца — и открытием экрана).
    ///
    /// Оригинал ничего подобного не хранит: `EntityUseManager` (`sub_56AE20`) держит цель внутри
    /// себя и сам вызывает `TraderEntity::Accept` слотом 6 (`sub_56FD70`) по завершении
    /// `MoveActivity`. У порта менеджеров-объектов нет — активность одна, [`Self::active_movement`],
    /// и она ничего за собой не тянет, — поэтому «что сделать по прибытии» хранится рядом с ней.
    pending_use: Option<PendingUse>,
    /// То же самое для ВЗЛОМА: `EntityHackManager` слот 1 построил подход, слот 6 ждёт прибытия.
    /// См. [`GameScene::start_hack_approach`].
    pending_hack: Option<PendingHack>,
    /// То же самое для ПОСАДКИ: `HumanShipmentManager` слот 1 (`sub_5683A0`) построил
    /// подход, слот 2 (`sub_567DF0` → `ShipmentActivity`) ждёт прибытия.
    /// См. [`GameScene::board_at_cursor`].
    pending_shipment: Option<PendingShipment>,
    /// Экипажи исчезнувших носителей, ждущие нового корпуса того же скриптового
    /// переезда (`disappear`+`spawnz` одним актом) — [`RespawnCrew`]. Чистится в
    /// [`GameScene::pump_campaign`] видимым выбросом, если новый корпус не пришёл.
    respawn_crew: Vec<RespawnCrew>,
    /// Отложенные сценарные смерти (`die(X)`/`kill(A,B)`). Акт исполняется
    /// ВНУТРИ `runtime::with`, а гибель рассылает оповещение кампании через тот же
    /// `with` — реентрантно это невозможно, поэтому шов кладёт заявку сюда, а кадр
    /// ([`Self::pump_campaign`]) выполняет её сразу после прогона очереди актов.
    script_kill_queue: Vec<(String, Option<String>)>,
    /// То же самое для ОБЪЕКТА карты: `ObjectUseManager` слот 1 (`sub_568640`)
    /// построил подход, слот 2 (`sub_567E20`) ждёт прибытия.
    /// См. [`GameScene::finish_object_use`].
    pending_object_use: Option<PendingObjectUse>,
    /// То же самое для ТРУПА: клик «использовать» по трупу строит подход к его
    /// клетке, полка земли (`UsualGround`-эквивалент) открывается по прибытии.
    /// См. [`GameScene::use_corpse_at_cursor`].
    pending_corpse_use: Option<PendingCorpseUse>,
    /// Активное окно-хранилище контейнера (`StoreBoxGround2`). См. [`StoreBoxState`].
    storebox: Option<StoreBoxState>,
    /// Показано ли ПРЯМО СЕЙЧАС окно-хранилище (полка ящика в листе
    /// персонажа). У оригинала открыватель `sub_550850` получает `StoreBoxGround2`
    /// АРГУМЕНТОМ: обычный инвентарь по `I` полку ящика не показывает, даже пока
    /// [`Self::storebox`] с остатком жив; закрытие экрана гасит флаг, но не остаток.
    storebox_open: bool,
    /// Активное окно полки трупа (`UsualGround`-эквивалент оригинала). Пока
    /// оно открыто, нижняя полка `S_GROUND` листа персонажа показывает землю вокруг
    /// ТРУПА, а не вокруг выделенного бойца. См. [`GameScene::open_corpse_shelf`].
    corpse_shelf: Option<CorpseShelf>,
    /// **`R4e`: чья прогулка идёт по этому номеру — то, чем порт заменяет УКАЗАТЕЛЬ `act+68`.**
    ///
    /// `[ДИЗ 0x633A11..0x633A19]` `PoL::MovePersonAct::start` кладёт в `act+68` УКАЗАТЕЛЬ на ходока
    /// и подписывает свой `EntityObserver` на его код 6; `[ДИЗ 0x6336A0..0x6336DE]` слот 1 этого
    /// наблюдателя обнуляет `act+68`, а `[ПСК 0x633AB0]` `update` возвращает походку только при
    /// `*(this+68) != 0`. ⇒ у оригинала «моя ли это ещё сущность» — сравнение указателей, и
    /// переиспользованный номер на него не отвечает «да».
    ///
    /// ⛔ **У порта указателя нет** (тела живут в слотах реестра, номер переиспользуется), поэтому
    /// каждая начатая прогулка получает свой номерок, и он же лежит в
    /// [`crate::logic::pol::world::ScriptMove`]. Совпали — прогулка та же самая; не совпали или
    /// записи нет вовсе — возвращать походку некому ([`Self::script_restore_gait`]). Снимает запись
    /// [`Self::forget_body_number`], то есть та же дверь, что и всё остальное с ключом-номером.
    script_move_tickets: BTreeMap<usize, u64>,
    /// Откуда берутся номерки [`Self::script_move_tickets`]: просто следующий, никогда не
    /// повторяется за запуск уровня.
    next_script_move_ticket: u64,
}
