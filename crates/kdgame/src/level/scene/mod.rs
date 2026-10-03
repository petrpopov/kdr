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
    assets: Rc<Assets>,
    /// Настройки, с которыми загружена сцена: переиспользуются при переходе между уровнями и возврате в меню
    /// (оригинал читает реестр настроек один раз за процесс).
    system_config: SystemConfig,
    level_name: String,
    prepared: PreparedLevel,
    /// Статическая геометрия уровня как CPU-трейс ([`gameplay_trace_geometry`]), строится один раз при загрузке.
    /// Служит выбору курсором и проверкам линии огня; видимость — отдельный трейс [`Self::vision_world_trace`].
    /// НЕ делить с halo-геометрией [`GpuLevel`]: маски граней различаются.
    world_trace: WorldTrace,
    /// Трейс линии видимости ([`vision_trace_geometry`]): правило граней запроса видимости
    /// (`[ДИЗ sub_581CA0]` маска `1`, `[ДИЗ sub_425B50]` — грань блокирует, если в её флагах нет бита 0)
    /// оставляет верхние этажи и прозрачные грани, которые [`Self::world_trace`] отбрасывает.
    vision_world_trace: WorldTrace,
    /// Грани анимируемых деталей (двери) в сыром кадре, по [`WorldTrace`] на дроу; параллельно [`WorldObjects::anim_parts`].
    /// Статичное октодерево оригинала двери не содержит (`[ДИЗ sub_427D40]`): их обходит объектный проход по живой матрице `+595`/`+611`.
    door_vision: Box<[Box<[WorldTrace]>]>,
    /// Камера: сама камера, трасса просвета, текущий кадр съёмки, свободный взгляд и тактический курсор.
    rig: CameraRig,
    /// Ввод: нажатые клавиши и кнопки мыши, смещение курсора, захват, двойной щелчок, размер кадра и масштаб интерфейса.
    input: InputState,
    gpu: Option<GpuLevel>,
    gpu_error: Option<String>,
    load_trace: LevelTrace,
    /// Какие этажи рисуются (переключение `KeyF`); по умолчанию все.
    floor_visibility: FloorVisibility,
    /// Часы анимации уровня, секунды (`dword_70D960`, монотонный накопитель). `tick` двигает реальным временем,
    /// [`Self::set_clock_seconds`] фиксирует для тестов.
    clock_seconds: f32,
    /// `system.video.gamma` (уже ограничена) — показатель тоновой кривой финального прохода; `set_gamma` переопределяет.
    gamma: f32,
    /// `-phase N`: выбирает записи `Scripts/Spawn/<level>.txt` с этой фазой; `None` — флаг не задан (фаза 0).
    campaign_phase: Option<u32>,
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
    /// Почему [`Self::grid`] пуст (для отчёта `aim_camera_at_entry`).
    grid_diagnostic: Option<String>,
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
    /// Константы `Scripts/pol/unit_inv.txt`: смена походки заново оценивает гекс (`sub_583730` = формула `sub_57EA80`),
    /// а `mp_per_hex` нужны их коэффициенты. `None`, когда у всех расстановок `movement` пуст.
    unit_inv: Option<unit_inv::UnitInv>,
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
    /// Таблицы предметов поставки на весь уровень; носимый предмет называет запись по `sys_name` (`crate::logic::carried`).
    item_tables: ItemTables,
    /// `Scripts/Logic/item_sets.txt` этого захода, на всю карту. Потребители: хранилище контейнера (`storage items(<набор>)`,
    /// хвост [`Self::use_object_at_cursor`]) и имя предмета квеста `bring(...)` — это имя НАБОРА этого файла (все 28 живых `task : bring(...)`);
    /// скан носительства разрешает его при каждом разговоре ([`crate::logic::bring::resolve_set_checks`]).
    item_sets: ItemSets,
    /// Кеш клипов от прохода расстановки (`PopulationAssembly::clip_caches`); читает только [`Self::reread_weapon_class`] (переразрешение пулов при смене класса оружия).
    clip_caches: ClipCaches,
    /// Пороги уровней `Scripts/Logic/levelups.txt` ≙ синглтон `sub_52BA60`; читаются при загрузке населения.
    level_thresholds: crate::logic::experience::LevelThresholds,
    /// ≙ аргумент `Person::sub_449850` от `sub_548020`: `hold_model` предмета → индекс в
    /// [`crate::level::gpu::PreparedLevel::character_kinds`], ключ — путь `.SKIN` в нижнем регистре
    /// (как у [`resolve_character_kind`]).
    /// ```text
    /// 0x548098  push 0x305                    ; the ACTIVE item, whatever slot it sits in
    /// 0x54809F  call 0x516a10
    /// 0x548105  call 0x449850                 ; Person:: weapon class + MODEL NAME
    /// ```
    /// [ДИЗ] Проп — функция ПРЕДМЕТА, не слота (запись читается заново при каждой пересборке
    /// частей). Заполняется только при ЗАГРУЗКЕ (таблицы предметов, материалы `units.shader` и виды
    /// не переживают `load_population`; вид нельзя добавить в [`crate::level::gpu::PreparedLevel`]
    /// после сборки): покрывает любую модель, с которой спавнилось тело (и перенесённый предмет),
    /// но не принесённую никем. [ВЫВОД ПОРТА] Нет модели без `hold_model` (броня, патроны, ключи,
    /// деньги) или с неразрешённым `.SKIN`: рука пуста (пустая ветка `sub_548020`).
    prop_kinds: BTreeMap<String, usize>,
    /// Играющая сторона `Muffle::ISound` уровня (`SndPlayerImp` оригинала, [`crate::logic::sound::SoundBridge`]); без звукового движка (все headless-прогоны) ничего не играет.
    sound: sound::SoundBridge,
    /// Фоновая музыка ≙ `ThemesManager` + `EnemyMusicChanger` + плеер `sub_557700` (`crate::logic::music`).
    /// Заводится [`Self::start_level_music`], тикается из [`GpuScene::tick`] рядом с кольцом ходов (у оригинала оба в `sub_510280`);
    /// без звуковой системы решение видно в [`Self::debug_theme`].
    music: crate::logic::music::MusicDirector,
    /// `Scripts/Effects/3DEffects.txt` на весь уровень: звук именованной системы эффектов ([`EffectTable::system_sound`]).
    effect_table: EffectTable,
    /// Живые событийные эффекты — `EffectManager` (`0x4A2490`, `level/effects.rs`).
    /// Кадровый тик — в [`GpuScene::tick`], походовый — на смене хода в [`Self::pump_turn_ring`]; спрайты — в [`GpuScene::render`].
    effects: effects::EffectManager,
    /// Источники звука самой карты — узлы `general/floors/*/sound/*`, фаза `G` загрузки (`sub_41FED0`, `0x41FED0`); вектор поля уровня `+0x8E0`.
    /// Отдельно от [`Self::sounds`]: активация уровня (`sub_420A50`) читает их уже после полной загрузки.
    sound_placements: Vec<super::document::SoundPlacement>,
    /// Те же источники в работе: зацикленные голоса и сроки случайных. Заводит [`Self::activate_level_sounds`] ≙ `sub_420A50`,
    /// тикает [`GpuScene::tick`] ≙ `sub_4210E0` (`PoLGameLevel` слот 3).
    sounds: LevelSounds,
    /// Объекты мира: двери, лифты, анимируемые детали, размещения объектов, выпавшие вещи и трупы.
    objects: WorldObjects,
    /// Разрушение: обломки, осколки, трассы разрушаемых объектов и виды разбросанных предметов (трогает только combat/destruction.rs).
    destruction: Destruction,
    /// `Scripts/Logic/alignment.txt`: кто чей враг, по ПОДКОМАНДЕ ([`PopulationPlacement::subteam`]); по нему ИИ ищет цель.
    /// Пусто, если файл не загрузился: все тела нейтральны.
    alignment: alignment::Alignment,
    /// `Scripts/Logic/panic.txt`: распределение «мораль → состояние» для каждого броска паники ([`crate::logic::panic`]); пустая таблица — все спокойны.
    panic_table: panic::PanicTable,
    /// ≙ `game.anispeed`: множитель воспроизведения, прочитанный из реестра настроек при загрузке (вместо [`crate::model::pose::DEFAULT_ANISPEED`]).
    /// В `kdgame.exe` это не состояние сцены: ctor каждого `Person`/`Vehicle` перечитывает ключ (`0x441FE4`, `0x4423B0`) в `dword_70C378`/`dword_6F1EAC` — одно число на уровень.
    /// Оно должно дойти до ОБЕИХ половин: рендер масштабирует время клипа (`crate::level::skin_pass::SkinPass::set_anispeed`, из [`Self::render`]),
    /// логика делит на него корневое движение ([`crate::logic::movement::walking_speed`], [`crate::logic::movement::step_turn`], [`Self::anim_seconds`]); иначе ноги не совпадут с ходом.
    /// `1.5` на стоковой установке; `3.0` после первого сохранения `Options.exe`.
    anispeed: f32,
    /// ≙ `FontMgr` (`sub_4B89E0`, синглтон `dword_70E848`): каждое лицо `.mlf` загружается не более одного раза; пусто без каталога шрифтов (игра идёт без текста).
    /// Лицо выбирается ПО ИМЕНИ в `Scripts/interface/*.txt` (`sub_48DB70` спрашивает `text_font` виджета): один `GameScreen.txt` называет два (`oskar`, `mila_s`).
    fonts: crate::model::font_mgr::FontMgr,
    /// ≙ `GameScreen` (`sub_461C70`): HUD, шесть мониторов персон и окно сообщений ([`crate::level::hud::Hud`]); `None`, если `Scripts/interface/GameScreen.txt` нет или это не экран.
    hud: Option<crate::level::hud::Hud>,
    /// Картинки и атласы глифов для [`Self::hud`] и внутриигровых экранов; грузятся один раз, иконки оружия — по первой надобности.
    ui_resources: crate::level::ui::UiResources,
    /// ≙ синглтон `sub_4816D0`: какой внутриигровой экран поверх HUD.
    screens: crate::logic::screens::Screens,
    /// ≙ `FormMgr` (`sub_54F5D0`, синглтон `dword_70FDE0`) и его занавес: экран скрытого движения, закрывающий мир на ходу компьютера.
    /// Поднимается из [`Self::pump_turn_ring`] на [`TurnEvent::Started`] не-игрока (≙ слот 1 vtable-2 `ComputerPlayer`, `sub_5574D0` → `FormMgr::enter_hm`),
    /// опускается на ходу игрока (`sub_556CA0`/`sub_557090` → `FormMgr::enter_game`).
    forms: crate::logic::hidden_movement_screen::FormMgr,
    /// ≙ счётчик `dword_711688` и состояние, которое меняют `sub_634BD0`/`sub_6350B0`: РЕЖИМ катсцены `sscene(...)` ([`crate::logic::script_scene::ScriptSceneMode`]).
    /// Поднимают и опускают только акты кампании ([`crate::logic::pol::world::ScriptWorld::enter_scene_mode`]), как у оригинала только `SceneLock`.
    scene_mode: crate::logic::script_scene::ScriptSceneMode,
    /// Размер устройства по последней отрисовке [`Self::interface_overlay`], от него меряются две полосы [`crate::logic::script_scene::ScriptSceneScreen`]
    /// (≙ `sub_493130`/`sub_493140` в конструкторе экрана). Засеян авторской базой.
    scene_mode_size: (i32, i32),
    /// Остальные пять экранов: каждый разобран из своего `Scripts/interface/*.txt`, ключ — [`GameScreenState::screen_name`](crate::logic::screens::GameScreenState::screen_name).
    /// Не загрузился — отсутствует, HUD рисуется как без открытого. Большинство пока КАРКАСЫ (построены, якорены, кликаются, рисуются);
    /// вкладки журнала и биография `HeroInfoScreen` — отдельная работа ([`crate::logic::trade`]); `InventoryScreen` — исключение, см. [`Self::inventory_layout`].
    in_game_screens: BTreeMap<String, crate::logic::interface::Screen>,
    /// Какой из [`Self::in_game_screens`] игрок открыл последним, чтобы `Esc` его закрыл: [`crate::logic::screens::Screens`] хранит ОДИН текущий экран без стека
    /// (получатель события `0xE` оригинала не читался).
    screen_page: usize,
    /// Дневник: страница, запись, лента новостей, редактор, вопрос о стирании и отметки опроса.
    journal: JournalUi,
    /// Навигация: режим карты, эпизод, карта, флаги и посещённые уровни.
    navigation: Navigation,
    /// Справочник: каталог, страница, курсоры, горячая линия.
    database: Database,
    /// Кнопка открытого экрана, ЗАЖАТАЯ сейчас: `Button+0x40 == 1` (`Pushed`) у оригинала; отпускание по ней узнаёт, чьё действие выполнять.
    /// `[ДИЗ]` `sub_4BD3E0` (`0x4BD3E0`): НАЖАТИЕ ставит `Pushed` и только, действие (слот 48 хозяина) выполняет ОТПУСКАНИЕ, возвращая `Selected`;
    /// иначе окно реплики закрывалось в том же кадре и нажатую картинку никто не успевал показать.
    /// Пара `(лист-диспетчер, виджет)`: вложенный лист журнала диспетчится СВОИМ именем.
    armed_screen_button: Option<(String, String)>,
    /// Модальные вопросы: меню, выход, найм, увольнение, доставка.
    questions: Questions,
    /// Инвентарь: рука с предметом, память ячеек, таблица слотов, прибавки лвл-апа, интерес к значкам, ящик и полка трупа.
    inventory: InventoryUi,
    /// `Scripts/Logic/str_res.txt` — текст за каждым ключом движка; пусто при нечитаемой таблице: сообщение для неизвестного ключа пустое, как у `sub_5230E0`.
    strings: crate::logic::str_res::StringTable,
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
