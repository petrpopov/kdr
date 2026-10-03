//! Загрузка уровня на ЦП и игровая сцена на прямом wgpu.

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
use crate::data::Assets;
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
mod cheats;
mod combat;
mod debug;
pub mod entities;
mod gpu_scene;
mod grid_overlay;
mod input;
mod level_exit;
mod load;
mod script_world;
mod settings;
mod snapshot;
mod state;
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
use self::state::*;
pub use self::tactical::*;
pub use self::ui::*;
pub use self::world::*;

/// Смерть сцены возвращает реестр сущностей держателю (`super::entities::absorb`), если он ещё при ней.
/// Сдавший наследство (`entities_lent_out`) уносит пустую заглушку и держатель не перебивается.
impl Drop for GameScene {
    fn drop(&mut self) {
        if !self.entities_lent_out {
            entities::absorb(&mut self.entities);
        }
        self.entities_lent_out = true;
    }
}

/// Сцена статического уровня: загрузка только на ЦП, [`GpuLevel`] создаётся лишь в `render`.
pub struct GameScene {
    /// Данные уровня: ресурсы, настройки, имя, фаза кампании, таблицы предметов, трассы и строки; после загрузки только читаются.
    level: LevelData,
    prepared: PreparedLevel,
    /// Камера: сама камера, трасса просвета, текущий кадр съёмки, свободный взгляд и тактический курсор.
    rig: CameraRig,
    /// Ввод: нажатые клавиши и кнопки мыши, смещение курсора, захват, двойной щелчок, размер кадра и масштаб интерфейса.
    input: InputState,
    gpu: Option<GpuLevel>,
    gpu_error: Option<String>,
    /// Какие этажи рисуются (переключение `KeyF`); по умолчанию все.
    floor_visibility: FloorVisibility,
    /// Часы анимации уровня, секунды (`dword_70D960`, монотонный накопитель). `tick` двигает реальным временем,
    /// [`Self::set_clock_seconds`] фиксирует для тестов.
    clock_seconds: f32,
    /// `system.video.gamma` (уже ограничена) — показатель тоновой кривой финального прохода; `set_gamma` переопределяет.
    gamma: f32,
    /// Связь с оболочкой: окно настроек, признак конца игры, отложенные переходы, каталог сейвов и сюжетный ролик.
    shell: ShellState,
    /// Защёлка зазора «разговор → окно реплики»: у оригинала `SayAct` модален (`sub_550FB0`/`sub_4AF750`), второго `on_talk` не бывает.
    /// Порт качает акты кадрами, и в зазоре проваливался второй Use-клик. Ставится в [`Self::finish_use_approach`],
    /// снимается в [`Self::pump_campaign`] на пустой очереди; чужие акты (катсцены) ввод не запирают.
    talk_hold: bool,
    /// `.grid` уровня, разобранный один раз при загрузке (для `-entry N`); `None` — файла нет или не разобрался (причина в `grid_diagnostic`).
    grid: Option<Grid>,
    /// [`Self::grid`] в запечатанном виде ([`SealedGrid::seal`]); печать один раз, потому что клон ~390 КБ на `h_house` недёшев.
    sealed_grid: Option<SealedGrid>,
    /// Отряд игрока (`crate::logic::squad`): из строк `team == "player"` спавн-таблицы этого уровня,
    /// а если загрузка принесла отряд с собой — тот же [`Squad`] без изменений.
    squad: Squad,
    /// Общий список сущностей: всё живое на карте, адресуется НОМЕРОМ СЛОТА. `[ДИЗ 0x516550]` —
    /// статический массив на 256 слотов (`0x70F648`) до конца процесса, индекс = номер сущности;
    /// `[ДИЗ 0x516E90..0x516F38]` `mov [ecx+4], eax` кладёт номер в сущность, нагрузка записи
    /// (`[ДИЗ 0x516F38: mov [edx+eax*4], ecx]`) — [`Body`]; доступ — `body`, `body_mut`,
    /// `try_body`, `try_body_mut`, `bodies`. Реестр [`super::entities`] — держатель на запуск
    /// (аренда: конструктор берёт, уход сдаёт, `Drop` возвращает); смену карты переживает команда
    /// `0x04`, чужих сносят [`level_enter_sweep`] и стирка новой игры. Пишут три места, как у
    /// оригинала: [`load_population`] (`sub_549BC0`), [`Self::script_spawn`] (слот 12
    /// `sub_54B490`), `ScriptWorld::disappear` (`PoL::DisappearAct`, `sub_5C6960` → `sub_51F590`).
    entities: registry::Registry<Body>,
    /// Сцена сдала реестр держателю (`super::entities::stow`) и ждёт приёмника: [`Self::entities`] пока пустая заглушка.
    /// Флаг не даёт `Drop` вернуть заглушку поверх чужого реестра; в живой игре окно не читается (бойцы сняты до сдачи).
    entities_lent_out: bool,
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
    /// Выбранное тело (номер сущности) — аналог единственного поля выбора `GameForm` оригинала (цель `sub_56B0E0`).
    /// Выбор не пуст с самого начала: слот 11 `UsualSpawner` выбирает бойца при расстановке ([`Self::select_on_level_entry`]).
    selected: Option<usize>,
    /// Сделан ли уже начальный ход камеры уровня.
    /// ПСК: у оригинала нет стартовой позы, лишь `LookAt(squad, 0.2)` после расстановки отряда (исключено: `left`/`top` в `levels.txt` — нули на всех 39 уровнях,
    /// `Scripts/camera.txt`, `sub_4B0FD0`, `sub_4C5540` — `SetCamera` зовёт только сплайновая камера); порт делает это ровно один раз.
    squad_introduced: bool,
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
    /// `Scripts/Logic/alignment.txt`: кто чей враг, по ПОДКОМАНДЕ ([`PopulationPlacement::subteam`]); по нему ИИ ищет цель.
    /// Пусто, если файл не загрузился: все тела нейтральны.
    alignment: alignment::Alignment,
    /// ≙ `game.anispeed`: множитель воспроизведения, прочитанный из реестра настроек при загрузке (вместо [`crate::model::pose::DEFAULT_ANISPEED`]).
    /// В `kdgame.exe` это не состояние сцены: ctor каждого `Person`/`Vehicle` перечитывает ключ (`0x441FE4`, `0x4423B0`) в `dword_70C378`/`dword_6F1EAC` — одно число на уровень.
    /// Оно должно дойти до ОБЕИХ половин: рендер масштабирует время клипа (`crate::level::skin_pass::SkinPass::set_anispeed`, из [`Self::render`]),
    /// логика делит на него корневое движение ([`crate::logic::movement::walking_speed`], [`crate::logic::movement::step_turn`], [`Self::anim_seconds`]); иначе ноги не совпадут с ходом.
    /// `1.5` на стоковой установке; `3.0` после первого сохранения `Options.exe`.
    anispeed: f32,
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
    /// Лента сообщений: строки, прокрутка, высота ленты и подсветка стрелок.
    messages: MessageLog,
    /// Собственный генератор сцены: оригинал держит два глобальных состояния и тянет из них каждое боевое решение.
    /// Сидится от имени уровня, как генератор населения (воспроизводимость). ПСК: чем сидит оригинал — не выяснено (`0x510BE0`), выбор порта собственный.
    rng: Lehmer,
    /// Боевой режим: живое значение и закрепление (тест или съёмка).
    combat_mode: CombatMode,
    /// Липкий режим ВЗЛОМА: бит 2 `GameForm+40`, переключается `sub_56B700` (`*(this+10) ^= 4`) клавишей `H`, сбрасывается `HackCursorMgr::onClick` (`sub_568FB0`): одно нажатие = одна попытка.
    /// Пока поднят, [`crate::logic::cursor_manager::adviser`] отвечает `hack` над чем угодно: бит проверяется ДО цепочки `sub_56ED30`.
    hack_mode: bool,
    /// Торговля: память ячеек, таблицы слотов и торговца, прилавок, выбор, партнёр, ожидание и кошелёк.
    trade: TradeUi,
    /// Ожидающие подходы: использование, взлом, доставка, объект, труп (не взаимоисключающие).
    approaches: PendingApproaches,
    /// Экипажи исчезнувших носителей, ждущие нового корпуса того же скриптового переезда (`disappear`+`spawnz` одним актом) — [`RespawnCrew`].
    /// [`GameScene::pump_campaign`] чистит их видимым выбросом, если корпус не пришёл.
    respawn_crew: Vec<RespawnCrew>,
    /// Отложенные сценарные смерти (`die(X)`/`kill(A,B)`): акт идёт внутри `runtime::with`, а гибель рассылает оповещение через тот же `with` (реентрантно нельзя),
    /// поэтому заявка кладётся сюда и выполняется в [`Self::pump_campaign`] после прогона очереди.
    script_kill_queue: Vec<(String, Option<String>)>,
}
