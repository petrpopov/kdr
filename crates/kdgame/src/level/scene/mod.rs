//! Загрузка уровня на ЦП и игровая сцена на прямом wgpu.

use super::assets::{AssetError, DecodedTexture};
use super::camera::{engine_matrix3_to_glam, Camera, CameraInput, CameraPose};
use super::effect_table::EffectTable;
use super::effects;
use super::gpu::{
    camera_clearance_geometry, decal_trace_geometry, draw_raw_triangles, fire_trace_geometry,
    gameplay_trace_geometry, vision_trace_geometry, CharacterKindInput, CharacterKindMaterialInput,
    Floor, FloorVisibility, GpuError, GpuLevel, GpuVertex, GridLayerMaterial, GridMaterials,
    HaloMaterial, ParticleMaterial, ParticleStage, PlacedCharacterInstance, PlacedParticles,
    PreparedDraw, PreparedLevel, ShadowMaterial, StageInput, StageTextureInput,
};
use super::grid_pass::{ContourStroke, GridOverlayLayers};
use super::halo::{HaloCollection, HaloInstance};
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
use crate::data::level::basis::{BasisFace, BasisGeometry};
use crate::data::level::document::{LevelDocument, LevelError};
use crate::data::level::keyanim::KeyTracks;
use crate::data::str_res;
use crate::data::Assets;
use crate::logic::accuracy;
use crate::logic::activity::{self, Activity};
use crate::logic::ai_bot;
use crate::logic::ai_bus;
use crate::logic::ai_node;
use crate::logic::ai_table;
use crate::logic::ai_turn::{self, AiWorld};
use crate::logic::alignment;
use crate::logic::attack;
use crate::logic::blast;
use crate::logic::camera_focus;
use crate::logic::camera_input::{self, CameraCommand, RotationKind};
use crate::logic::camera_take::{DamageTake, EntityTake};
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
use crate::logic::path::{Bound, PassField};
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
use crate::logic::throw_activity::{self, ThrowOrder};
use crate::logic::transitions::{self, resolve_exit, CrossingPoints, ExitOutcome};
use crate::logic::turn;
use crate::logic::turn_ring::{self, TurnEvent, TurnRing};
use crate::logic::unit_inv;
use crate::logic::vision;
use crate::logic::walkers;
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
use glam::Vec3;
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
mod cheat_ops;
mod cheats;
mod combat;
mod console;
mod debug;
pub mod entities;
mod gpu_scene;
mod grid_overlay;
mod input;
mod level_exit;
mod load;
mod scene_dump;
mod script_world;
mod settings;
mod snapshot;
mod state;
mod tactical;
#[cfg(test)]
mod tests;
mod transit_map;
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
use self::state::*;
pub use self::tactical::*;
pub use self::ui::*;
pub use self::world::*;

/// Смерть сцены возвращает реестр сущностей держателю (`super::entities::absorb`), если он ещё при ней.
/// Сдавший наследство (`entities_lent_out`) уносит пустую заглушку и держатель не перебивается.
impl Drop for GameScene {
    fn drop(&mut self) {
        // Сцена ушла посреди промотки катсцены (смена карты, выход) — звук возвращается: меню и следующая сцена его не вернут.
        if self.ui.cutscene_skip {
            crate::logic::say::set_cutscene_mute(false);
        }
        if !self.world.entities_lent_out {
            entities::absorb(&mut self.world.entities);
        }
        self.world.entities_lent_out = true;
    }
}

/// Сцена статического уровня: загрузка только на ЦП, [`GpuLevel`] создаётся лишь в `render`.
pub struct GameScene {
    /// Данные уровня: ресурсы, настройки, имя, фаза кампании, таблицы предметов, трассы и строки; после загрузки только читаются.
    level: LevelData,
    /// Общее изменяемое ядро: реестр сущностей, отряд, сетка, генератор, часы, выбор, боевой режим, готовый уровень и GPU.
    world: World,
    /// Камера: сама камера, трасса просвета, текущий кадр съёмки, свободный взгляд и тактический курсор.
    rig: CameraRig,
    /// Ввод: нажатые клавиши и кнопки мыши, смещение курсора, захват, двойной щелчок, размер кадра и масштаб интерфейса.
    input: InputState,
    /// Связь с оболочкой: окно настроек, признак конца игры, отложенные переходы, каталог сейвов и сюжетный ролик.
    shell: ShellState,
    /// Цикл ходов: кольцо сторон, счётчик, откуда ходит обход, автоход, маска камеры, паника и вращение.
    turn: TurnState,
    /// Исходящее персонажам: заказанные клипы выстрела, броска и попадания, остановки, развороты и пулы стойки (разбирается take_character_pushes).
    outbox: CharacterOutbox,
    /// Память «видели»: враги, значки, взломанная техника, опасность, липкий бит зон видимости.
    sighting: Sighting,
    /// Слои сетки: флаги пометок, предпросмотр пути, кэш слоёв и якорный слой.
    overlay: GridOverlay,
    /// Курсор: выбранное под ним, признак пересчёта, буферы выбора, таблица и менеджер курсоров.
    cursor: CursorState,
    /// Отладка и читы: вселение в любого, диагностика выбора, бессмертные, путь читов и живые настройки.
    debug: DebugFlags,
    /// Шина событий: подписки менеджера, журнал рассылок, трасса и счётчики стратегий смерти.
    bus: EventBus,
    /// Движение: идущие перемещения, реакция ходьбы, прерывания по виду и точкам, билеты скриптовых перемещений.
    movement: MovementState,
    /// Бой в полёте: идущий выстрел, броски, физика гранаты, ожидающие прилёты и последние отладочные замеры.
    inflight: CombatInFlight,
    /// Озвучка: память голосов видимости, состояние голосов выстрела, схемы и логические звуки.
    voices: Voices,
    /// Звук и эффекты: мост звука, музыка, менеджер эффектов, таблица эффектов, размещения и источники звука уровня (только данные).
    audio: AudioOut,
    /// Объекты мира: двери, лифты, анимируемые детали, размещения объектов, выпавшие вещи и трупы.
    objects: WorldObjects,
    /// Разрушение: обломки, осколки, трассы разрушаемых объектов и виды разбросанных предметов (трогает только combat/destruction.rs).
    destruction: Destruction,
    /// Интерфейс уровня: шрифты, HUD, ресурсы, экраны, формы, режим сцены и листы внутриигровых экранов (только данные).
    ui: UiRoot,
    /// Дневник: страница, запись, лента новостей, редактор, вопрос о стирании и отметки опроса.
    journal: JournalUi,
    /// Навигация: режим карты, эпизод, карта, флаги и посещённые уровни.
    navigation: Navigation,
    /// Справочник: каталог, страница, курсоры, горячая линия.
    database: Database,
    /// Модальные вопросы: меню, выход, найм, увольнение, доставка.
    questions: Questions,
    /// Инвентарь: рука с предметом, память ячеек, таблица слотов, прибавки лвл-апа, интерес к значкам, ящик и полка трупа.
    inventory: InventoryUi,
    /// Окно реплики и фразовые таблицы: само окно, экран до него, локаль и случайные фразы.
    say: SayState,
    /// «Помощник»: окно-подсказка, очередь и F1.
    helper_ui: HelperUi,
    /// Лента сообщений: строки, прокрутка, высота ленты и подсветка стрелок.
    messages: MessageLog,
    /// Торговля: память ячеек, таблицы слотов и торговца, прилавок, выбор, партнёр, ожидание и кошелёк.
    trade: TradeUi,
    /// Ожидающие подходы: использование, взлом, доставка, объект, труп (не взаимоисключающие).
    approaches: PendingApproaches,
}
