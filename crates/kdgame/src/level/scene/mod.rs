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

/// Смерть сцены возвращает реестр сущностей держателю (`super::entities::absorb`), если он ещё при ней.
/// Сдавший наследство (`entities_lent_out`) уносит пустую заглушку и держатель не перебивается.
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
    /// Грани анимируемых деталей (двери) в сыром кадре, по [`WorldTrace`] на дроу; параллельно [`Self::anim_parts`].
    /// Статичное октодерево оригинала двери не содержит (`[ДИЗ sub_427D40]`): их обходит объектный проход по живой матрице `+595`/`+611`.
    door_vision: Box<[Box<[WorldTrace]>]>,
    /// Отдельный, более широкий трейс для замера просвета камеры (маска трейсера `4`: пропускает только крышу).
    /// Не делится с [`Self::world_trace`] — маски курсора (`103`) и halo (`23`) режут ещё по четыре бита флагов.
    camera_trace: WorldTrace,
    camera: Camera,
    pressed: PressedKeys,
    captured: bool,
    gpu: Option<GpuLevel>,
    gpu_error: Option<String>,
    load_trace: LevelTrace,
    /// Какие этажи рисуются (переключение `KeyF`); по умолчанию все.
    floor_visibility: FloorVisibility,
    /// Часы анимации уровня, секунды (`dword_70D960`, монотонный накопитель). `tick` двигает реальным временем,
    /// [`Self::set_clock_seconds`] фиксирует для тестов.
    clock_seconds: f32,
    /// Детектор пары кликов ≙ `CMouse` оригинала ([`crate::level::double_click`]).
    /// Обновляется на каждое нажатие левой кнопки до разбора: пара живёт на МЫШИ, а не на виджете.
    double_click: crate::level::double_click::DoubleClick,
    /// `system.video.gamma` (уже ограничена) — показатель тоновой кривой финального прохода; `set_gamma` переопределяет.
    gamma: f32,
    /// `-phase N`: выбирает записи `Scripts/Spawn/<level>.txt` с этой фазой; `None` — флаг не задан (фаза 0).
    campaign_phase: Option<u32>,
    /// Уровень, запрошенный скриптом `level(X)`, переключение — в конце кадра.
    /// У оригинала `sub_523B10` отдаёт имя менеджеру экранов (`dword_70D3F4`); у порта сцена заменяет себя
    /// через [`SceneCmd::Switch`] из `tick`, поэтому имя паркуется здесь и обрабатывается в хвосте [`GpuScene::tick`].
    /// Из [`Self::pump_campaign`] нельзя: кампания там занята, а сцена — её мир.
    pending_level_change: Option<String>,
    /// Сюжетный ролик от `movie()` ([`ScriptWorld::play_movie`]): полноэкранный проигрыватель ПОВЕРХ живого уровня.
    /// ≙ вложенный цикл `sub_46BCE0` внутри `PoL::MovieAct` (`0x630350`): пока он идёт, ни ввода, ни камеры, ни хода.
    /// Это оверлей, а не [`SceneCmd::Switch`]: пересборка сбросила бы живое состояние (трупы, двери, спавн),
    /// а поднимается он изнутри [`Self::pump_campaign`], где сцена себя заменить не может.
    movie: Option<FilmScene>,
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
    /// Общий список сущностей: всё живое на карте, адресуется НОМЕРОМ СЛОТА, а не позицией в списке.
    /// `[ДИЗ 0x516550]` у оригинала — статический массив на 256 слотов (`0x70F648`), индекс слота ЕСТЬ номер сущности,
    /// живёт до конца процесса; `[ДИЗ 0x516E90..0x516F38]` `mov [ecx+4], eax` кладёт номер слота в саму сущность.
    /// Нагрузка записи — тело целиком (`[ДИЗ 0x516F38: mov [edx+eax*4], ecx]`): [`Body`]; доступ — `body`, `body_mut`, `try_body`, `try_body_mut`, `bodies`.
    /// Хранит реестр [`super::entities`] (держатель на весь запуск, протокол аренды): конструктор берёт, уход с карты сдаёт, `Drop` возвращает.
    /// Через смену карты реестр переживает команда `0x04`; чужих сносят [`level_enter_sweep`] и стирка новой игры.
    /// Пишут три места, как у оригинала: [`load_population`] (`sub_549BC0`), [`Self::script_spawn`] (слот 12 `sub_54B490`),
    /// `ScriptWorld::disappear` (`PoL::DisappearAct`, `sub_5C6960` → `sub_51F590`).
    entities: registry::Registry<Body>,
    /// Сцена сдала реестр держателю (`super::entities::stow`) и ждёт приёмника: [`Self::entities`] пока пустая заглушка.
    /// Флаг не даёт `Drop` вернуть заглушку поверх чужого реестра; в живой игре окно не читается (бойцы сняты до сдачи).
    entities_lent_out: bool,
    /// Обход реестра, ПЕРЕЖИВАЮЩИЙ КАДР — пятёрка итератора `HumanPlayer`; ход игрока у движка растянут по кадрам.
    /// `[ДИЗ 0x557576]` `sub_557510` (слот 1 второй таблицы, «начался ход») копирует `sub_5205F0(0x700, моя команда, 0x3B0000)`
    /// в поля объекта (`+0x0C…+0x1C`); `[ДИЗ 0x5570C9]` тик `sub_557090` двигает её оттуда (`call 0x513af0`).
    /// Поэтому [`registry::Cursor`] — значение (`Copy`), а не заимствующий итератор.
    /// ⛔ «Одна запись за кадр» неверно: `[ДИЗ 0x5570FF]`, `[ДИЗ 0x557133]` прыгают на вершину цикла `0x5570A0`; кадр кончается
    /// концом обхода (`0x5570BE`) или ответом `sub_5AD010()` «занято» (`0x5570C7`).
    /// ОТСТУПЛЕНИЕ: «занято» у порта не отвечает никогда (длящихся реакций паники нет, [`crate::logic::panic::PanicPlayer::busy`]),
    /// обход всегда укладывается в кадр; «ровно одну запись» зашивать нельзя. Вне хода — [`registry::Cursor::end`].
    player_turn_walk: registry::Cursor,
    /// `(номер сущности, пулы стойки)` для следующего `render` → [`GpuLevel::set_character_stance_pools_override`];
    /// `Vec`, потому что за кадр стойка может смениться у нескольких тел.
    pending_stance_pools: Vec<(usize, StancePools)>,
    /// Константы `Scripts/pol/unit_inv.txt`: смена походки заново оценивает гекс (`sub_583730` = формула `sub_57EA80`),
    /// а `mp_per_hex` нужны их коэффициенты. `None`, когда у всех расстановок `movement` пуст.
    unit_inv: Option<unit_inv::UnitInv>,
    /// Липкий бит ЗОН ВИДИМОСТИ (белые контуры обзора), НЕ сетка: бит 2 слова `GameForm+40`.
    /// Кнопка панели 9 переключает его ([ДИЗ] `sub_56B670` `0x56B670`: `*(this+10) ^= 2`, `sub_466610(widgets, 9, бит)`);
    /// пролог `sub_56A420` складывает его по ИЛИ с удержанием `L` и каждый кадр пишет `sub_547CC0(0, …)` (`ParadiseWorld+617`).
    /// Читает [`Self::visibility_zones_on`], геометрию строит [`Self::visibility_cone_contours`] (слот 22 `sub_443FA0`, `purewhite`).
    /// Сетка тактических меток от бита не зависит: ни клавиши, ни выключателя, рисуется всегда [ДИЗ].
    visibility_zones_sticky: bool,
    /// `game.mark_path` (`sub_522910` index 0): маршрут ИДУЩЕГО тела, `path_grid`.
    /// Слой принадлежит одному `PathShowDrv`: включается при создании `MoveActivity` и гаснет вместе с ним.
    /// Дефолт ключа `1` ([ДИЗ] `0x490AC4`: `push 1` / `push 0x6826F8` («game.mark_path») / `call 0x48FC80`).
    marks_path: bool,
    /// `game.mark_wave_front` (index 1): зона досягаемости выбранного тела, `front_grid`.
    /// У `game.mark_exit_zone` и `game.mark_lands` (индексы `2`, `3`) полей нет: `sub_522910` отвечает `1`, не глядя в конфиг.
    marks_wave_front: bool,
    /// ОТЛАДОЧНАЯ ОПЦИЯ ПОРТА, выключена (`-path-preview`, [`Self::set_path_preview`]): маршрут до гекса под КУРСОРОМ в `path_grid`.
    /// Оригинал так не делает: слой 0 наполняется из двух мест ([ДИЗ] `0x5C01F8`, `0x5C032D`) и включается/гасится из четырёх
    /// ([ДИЗ] `0x5C0208`, `0x5C0271`, `0x5C033D`, `0x5C0379`), все внутри `PathShowDrv`; обработчика движения мыши в цепочке нет.
    /// Оставлено по решению владельца как полезное при отладке путей. Не ключ [`crate::core::config::SystemConfig`]:
    /// там ровно 56 ключей, что пишет `sub_4908A0`.
    path_preview: bool,
    /// Четыре слоя оверлея, кэш по [`GridOverlayKey`]: без изменений не пересчитывается волна и не перезаливается GPU.
    grid_overlay: Option<(GridOverlayKey, GridOverlayLayers)>,
    /// `true`, пока [`Self::render`] не отправил текущее содержимое оверлея в [`GpuLevel::set_grid_overlay`].
    /// Явный сигнал «есть новое» на границе сцена ↔ GPU вместо безусловной отправки каждый кадр.
    grid_overlay_dirty: bool,
    /// Часть работы [`Self::grid_overlay_layers`], зависящая только от якоря ([`AnchoredOverlay`]); `None` до первого вызова или без [`Self::overlay_anchor_hex`].
    anchored_overlay: Option<AnchoredOverlay>,
    /// Переиспользуемый буфер кандидатов-тел для [`Self::update_cursor_pick`] (без выделения на каждое движение мыши).
    pick_body_scratch: Vec<BodyCandidate>,
    /// Переиспользуемый буфер кандидатов вида 4 для [`Self::update_cursor_pick`].
    /// Индекс — позиция записи в [`Self::level_objects`]; обратно в имя — [`Self::object_name_by_index`].
    pick_object_scratch: Vec<crate::logic::pick::ObjectCandidate>,
    /// Клавиша `T`: тактический курсор (выбор свободным видимым указателем) против режима осмотра (свободная камера мышью).
    /// Стартует `true`: оригинал не умеет крутить камеру мышью, поэтому свободная камера — отладочный шов,
    /// включается флагом `-freelook` ([`crate::core::cli::LaunchOptions::free_look`]); без него `T` ничего не делает.
    tactical_cursor: bool,
    /// `-freelook`: может ли мышь вообще захватывать камеру. По умолчанию нет (в оригинале режима нет).
    free_look_enabled: bool,
    /// Поза свободной камеры на момент входа в режим `eyes`: выход возвращает туда, где игрок был.
    /// Оригинал держит её в уничтожаемом объекте-стратегии (`sub_4942B0`); `None`, пока камера не едет на кости.
    person_camera_return: Option<crate::level::camera::CameraPose>,
    /// Отладка (`-possess-any` / `KeyP` вживую): обходит проверку [`crate::logic::squad::can_select`].
    possess_any: bool,
    /// Где чит-клавиша `D` ищет `cheats.txt` ([`Self::cheat_give_items`]). `None` — рабочий каталог процесса;
    /// переопределяет только тестовый шов [`Self::debug_set_cheats_path`].
    cheats_path: Option<std::path::PathBuf>,
    /// Выбранное тело (номер сущности) — аналог единственного поля выбора `GameForm` оригинала (цель `sub_56B0E0`).
    /// Выбор не пуст с самого начала: слот 11 `UsualSpawner` выбирает бойца при расстановке ([`Self::select_on_level_entry`]).
    selected: Option<usize>,
    /// Физический размер кадра по последнему [`Self::render`]; нужен [`Self::update_cursor_pick`], который бывает из цикла событий.
    /// `(0, 0)` до первого кадра = «целиться не во что».
    frame_size: (u32, u32),
    /// HiDPI: ЦЕЛЫЙ масштаб интерфейсного слоя ([`skin_ui::scene::GpuFrame::whole_ui_scale`]).
    /// Раскладка и хит-тест интерфейса идут в логических пикселях «[`Self::frame_size`] ÷ [`Self::ui_scale`]» ([`Self::ui_canvas`]),
    /// иначе HUD 640×480 на retina был бы мелким. Физическим остаётся кадр; пишется из [`Self::render`] и [`UiEvent::ScaleFactorChanged`]. `1` до первого кадра.
    ui_scale: u32,
    /// Собственный курсор порта ≙ `CMouse+0x10`/`+0x14` (снимок кадра `dword_70DA40`/`dword_70DA44`), физические пиксели кадра.
    /// Не позиция ОС-указателя: его двигают относительные счётчики (`UiEvent::RelativeMouseMotion` → [`Self::advance_own_cursor`], ≙ [ДИЗ] `0x4AD1F3`),
    /// зажим `[-1, W] × [-1, H]` ([ДИЗ] `0x46AE56`: `sub_4AD600(-1, -1, width, height)`), арифметика и голдены в [`crate::logic::cursor`].
    /// Зачем: полоса краевого скролла (`x < 2.0` слева, `x > W - 3` справа, [ДИЗ] `0x682300`, `0x403094`) содержит обе точки насыщения;
    /// с позицией от ОС события за кромкой пропадали и полосы не было.
    /// `None` до первого кадра; затем [`Self::own_cursor`] сеет центром кадра (`sub_46AE20` → `sub_4AD640(width >> 1, height >> 1)`, [ДИЗ] `0x46AE61`).
    cursor_screen: Option<(f32, f32)>,
    /// Результат единого трейса курсора (`crate::logic::pick::pick_ray`), производное от позы камеры, [`Self::cursor_screen`], [`Self::frame_size`], [`Self::bodies`].
    /// `None` до первого обновления или без [`Self::grid`]; обновление — по [`Self::cursor_pick_dirty`].
    cursor_pick: Option<Pick>,
    /// `true`, когда [`Self::cursor_pick`] устарел: сменились поза камеры, курсор или размер кадра.
    /// Ставится на каждом таком событии; сбрасывает единственное место [`Self::refresh_cursor_pick_if_dirty`]
    /// (раз за `render` и ещё раз в начале [`Self::handle_tactical_click`] — на случай клика в одной пачке с движением).
    /// Обновления только по `CursorPosition` не хватало: камера под неподвижным курсором оставляла выбор на старом гексе,
    /// а безусловный трейс каждый кадр дорог.
    cursor_pick_dirty: bool,
    /// Горизонтальный размах уровня `[min_x, min_y, max_x, max_y]` из центров гексов [`Self::grid`], для [`crate::level::camera::Camera::clamp_to_level`].
    /// Оригинал берёт целочисленные размеры сетки (`sub_4C5C40`, `dword_70FC4C+4`/`+8`). `None` до первого запроса и без сетки.
    grid_world_extent: Option<[f32; 4]>,
    /// Зажатые кнопки мыши `(left, right, middle)` для жестов камеры (`sub_402CF0`).
    /// ПСК: какая глобальная оригинала (`dword_70DA68`, `dword_70DA5C`, `dword_70DA74`) какая кнопка — не определено.
    /// ОТСТУПЛЕНИЕ: орбита — правая кнопка, зум — левая+правая, сдвиг сцены — средняя (левая занята тактическим кликом).
    held_mouse_buttons: (bool, bool, bool),
    /// Сдвиг мыши с прошлого тика, уже умноженный на [`Self::mouse_sensitivity`] (`dword_70DA48`/`dword_70DA4C`).
    /// Копится из `UiEvent::RelativeMouseMotion`, а НЕ из разности `CursorPosition`: оригинал читает относительные счётчики
    /// DirectInput (`CMouse::poll`, [ДИЗ] `0x4AD1AA`), а позиция ОС уже прошла кривую ускорения. `CursorPosition` ведёт только выбор и краевой скролл.
    cursor_delta: (f32, f32),
    /// Тела, чей курс изменил [`Self::set_body_facing`]; [`Self::take_facing_changes`] превращает их в пуши трансформов GPU.
    facing_pushes: BTreeSet<usize>,
    /// `system.input.sensitivity` — `CMouse+0xC`, множитель внутри устройства ([ДИЗ] `0x4AD1AA..0x4AD1BF`: `movss xmm3,[edi+0xC]`; `mulss xmm1,xmm3`; `+= [edi+0x18]`).
    /// Масштабирует орбиту, сдвиг и зум-перетаскивание, но не колесо. Дефолт `1.7` ([ДИЗ] `sub_4908A0`, `0x3fd9999a`).
    /// Ползунок настроек действует сразу (`sub_4AD680`): поле обновляет [`Self::refresh_live_settings`].
    mouse_sensitivity: f32,
    /// Сделан ли уже начальный ход камеры уровня.
    /// ПСК: у оригинала нет стартовой позы, лишь `LookAt(squad, 0.2)` после расстановки отряда (исключено: `left`/`top` в `levels.txt` — нули на всех 39 уровнях,
    /// `Scripts/camera.txt`, `sub_4B0FD0`, `sub_4C5540` — `SetCamera` зовёт только сплайновая камера); порт делает это ровно один раз.
    squad_introduced: bool,
    /// Печатать ли диагностику в [`Self::select`] (по умолчанию да; `false` для тестов с массовым выбором, [`Self::set_selection_diagnostics`]).
    /// Отказ в [`Self::handle_tactical_click`] этим не гасится: у него свой фильтр [`Self::refused_selection_diagnostics`].
    selection_diagnostics: bool,
    /// Номера сущностей, для которых [`Self::handle_tactical_click`] уже печатал отказ «нельзя выбрать» (причина печатается один раз).
    /// Номер освобождается (`disappear`) и выдаётся заново `[ДИЗ 0x516EB7..0x516ECC]`, а новый жилец может быть другой команды,
    /// поэтому запись чистится при освобождении ([`GameScene::forget_body_number`]).
    refused_selection_diagnostics: BTreeSet<usize>,
    /// Кому ушла последняя рассылка реплик отряда — шов НАБЛЮДЕНИЯ, не второе хранилище состояния.
    /// Рассылка ([`Self::broadcast_teammate_voices`]) слышна только кубиком (`sub_445AD0` бросает «звучать ли», у `new:` это `70 %`,
    /// генератор общий на процесс), получателей из очереди звука не восстановить. Номеров не держит — в [`Self::forget_body_number`] не нужен.
    teammate_broadcast: Vec<usize>,
    /// Шина оповещений МЕНЕДЖЕРА сущностей — вторая из трёх шин оригинала.
    /// `[ДИЗ 0x518BF0: call 0x52b9d0]` — синглтон, рассылка с отправителем `0` (`[ДИЗ 0x518BFB: push 0]`); у порта менеджер сущностей и есть сцена.
    /// Словарь не пересекается со словарём шины сущности (там `4` = «параметры обзора изменились», здесь «тело снято с уровня»):
    /// типы кодов разные нарочно ([`observers::ManagerEvent`], [`observers::EntityEvent`]).
    manager_bus: observers::ObserverBus<observers::ManagerEvent>,
    /// Тестовый шов: последние оповещения обеих шин, дошедшие до наблюдателей ([`Self::dispatch_entity_event`], [`Self::dispatch_manager_event`]); длина ограничена.
    /// Отличает «код 3 по шине менеджера от отправителя `0`» от «код 3 по шине сущности от жертвы» — склейку словарей запрещает разведка.
    bus_log: std::collections::VecDeque<BusDispatch>,
    /// Шов телеметрии headless-прогона: журнал событий игры ([`TraceEvent`]), пишется в момент события, читается через [`Self::debug_drain_trace`].
    trace: std::collections::VecDeque<TraceEvent>,
    /// Сколько тиков прожила сцена — номер тика в [`TraceEvent`] и [`WorldSnapshot`] (у оригинала номеров кадров нет, только часы `dword_70D960`).
    trace_tick: u64,
    /// Режим «бога» headless-прогона: команды (`team`), чьи тела не падают ниже 1 ОЗ. Пишет [`Self::debug_god_mode`], читает [`Self::apply_bullet_arrival`].
    god_teams: HashSet<String>,
    /// Тела-исключения того же режима: защищаются поимённо.
    god_bodies: HashSet<usize>,
    /// Тестовый шов: сколько раз отработала стратегия гибели.
    /// Считается в блоке раздевания ([`GameScene::retire_dead_body`]) — на слоте 3 стратегии (`[ДИЗ 0x518C14: call eax]`).
    death_strategies_run: usize,
    /// Тестовый шов: значение [`Self::death_strategies_run`] в миг, когда кампании сказали о смерти; `None` — смертей не было ([`GameScene::campaign_hears_a_death`]).
    death_notice_after_strategies: Option<usize>,
    /// ПЕР-ТЕЛЬНЫЕ активности движения: у каждого тела СВОЯ, как мувер у оригинала.
    /// [ДИЗ] мувер живёт НА СУЩНОСТИ: `RealEntity::slot8` (`sub_449ED0`) — `if (this[+596] == 0) { delete this[+44]; this[+44] = new mover(sub_44E1C0) }`,
    /// тикает `Person::update` (`sub_44AF50`) каждого тела (`sub_4507D0` → `sub_4501A0`). Скриптовый акт держит цепочку в `+64` (`sub_633810`:
    /// `sub_5AD870(entity, path, 0x80020)`), ИИ-узел — в `this+28` (`sub_598B80`), курсорная сторона — в `this+16` (`sub_5B8750`).
    /// Мультиселект игрока — `PoL::MultiMoveActivity` (`sub_5ADBC0` → `sub_5BD4B0`, тик `sub_5BD7A0` по слоту 1 каждой под-активности).
    /// [ДАН] `(runz(specops_1,…) | runz(specops_2,…) | …)` — `_helen.act:23`, до шести ходьб разом.
    /// Инвариант: не более одной записи на тело. Новый заказ телу с живой ходьбой — см. [`Self::start_move_along`] (`sub_449ED0`/`sub_448EA0`).
    /// Порядок — порядок стартов; «первый» (для ответов, которым нужен один ходок) — самый ранний.
    active_movements: Vec<ActiveMovement>,
    /// Единственное тело, поворачивающее на месте ([`ActiveRotation`]); не пересекается с ходьбой — поворот ставит только неидущее тело.
    active_rotation: Option<ActiveRotation>,
    /// Единственное тело, которое СТРЕЛЯЕТ: `ShootActivity` (`sub_5BBA80`, vtable `0x697ED4`, тик `sub_5BBE30`), строится [`Self::fire_between`] как `sub_5AE2E0`.
    /// Рядом с движением и поворотом, потому что у оригинала это один и тот же объект в слоте узла `+0x10`, тикаемый раз за кадр.
    active_shot: Option<ActiveShot>,
    /// `(номер сущности, действие, клип)`, заказанные активностью стрельбы с прошлого [`Self::render`] (сторона порта слота 6 `GraphEntity`).
    /// Разовый пуш, как у [`Self::just_stopped_movement`]: `request_action` — событие, а сцена не достаёт рендерер из своего тика.
    /// Тройка: вариант клипа выбран жребием записи ([`Self::note_action_played`]) при заказе, им меряется дедлайн активности (`+0x58`);
    /// повторный жребий при пуше разошёлся бы с таймером (`Shoot`/`ShootRecoil` ретриггерятся, `idle::RETRIGGERABLE_MASK`).
    pending_shot_action: Option<(usize, Action, Option<usize>)>,
    /// Летящие гранаты — `GrenadeThrowManager`+`ThrowActivity` (`sub_5AE600`), тик [`Self::advance_active_throw`]; вектор, потому что активности живут на телах.
    active_throws: Vec<ActiveThrow>,
    /// ≙ флаг `dword_70BE18` + `sub_40D840`: константы физики гранаты из `Scripts/grenade.txt` читаются при ПЕРВОМ полёте; [`None`] — ещё не читали ([`Self::grenade_physics`]).
    grenade_physics: Option<crate::logic::grenade::GrenadePhysics>,
    /// Разовый заказ клипа броска ([`Self::take_throw_action`]), тот же шов `GraphEntity` slot 6; тройка — по той же причине, что у выстрела.
    pending_throw_action: Option<(usize, Action, Option<usize>)>,
    /// Разовый заказ клипа `Hurt`/`Fall` ЖЕРТВЕ, тот же шов `GraphEntity` slot 6, что у выстрела и броска.
    /// Заказ делает повреждатель `sub_584D60` поверх текущего движения (`[0x584E9E..0x584EB5]`: код 4, или 7 при сумме физ. слотов урона более 40,
    /// [`damage::hit_reaction`]; переводчик `sub_545CF0`, таблица в `shoot_activity::anim_action`: 4 → `Hurt`, 7 → `Fall`).
    /// Не очередь активностей: потребляет [`Self::take_character_pushes`], поздний заказ побеждает.
    pending_hit_action: Option<(usize, Action, Option<usize>)>,
    /// Тестовый шов: точка ПОСЛЕДНЕЙ детонации ([`Self::detonate_grenade`]); двери рвутся по 3D-дистанции, нужна точка настоящего взрыва.
    debug_last_blast: Option<[f32; 3]>,
    /// Тестовый шов: сколько раз ветка подбора отклонения первой пули (`sub_5BDF90`) бросала жребий направления.
    /// Очередь из N пуль даёт РОВНО ОДИН подбор: прилетевшие пули её не опустошают ([`ShootManager::bullets_fired`]).
    scatter_picks: usize,
    /// Тестовый шов: полилиния последней детонации.
    debug_last_flight: Option<crate::logic::grenade::Flight>,
    /// Сколько ходов началось за сессию — номер в баннере хода ([`GameScene::begin_side_turn`]); только диагностика.
    turn_counter: u32,
    /// Куда смотрело тело в начале обзорного разворота (по номеру сущности): второй и третий отрезки меряются от этого, а не от живого курса ([`GameScene::start_sweep_leg`]).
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
    /// ≙ список `GameScreen::HackVehicleMgr` (`GameScreen+152`): взломанные роботы, добавленные СОБЫТИЕМ смены команды.
    /// Эмиттер — [`Self::recruit_into_player_squad`] (порт `sub_5287F0(тело, 4)`: событие 3 рождается там [ДИЗ 0x528AC9]);
    /// условия — `sub_570D30`: `AsVehicle() != NULL` (слот 7), `vehicle_size == robot` (`sub_517300`), команда РОВНО `player` (`cmp eax,4`).
    /// Удаление у оригинала — события сущности 1/6 (`sub_570CE0` → `sub_56E8A0` → `sub_4662C0`); у порта гашение `is_gone` в
    /// [`Self::observe_squad_sight`] (точная семантика 1/6 не снималась — [ВЫВ]). Список — СОСТОЯНИЕ, едет в сейв ([`Self::snapshot`], ≙ `sub_56D630`).
    hack_vehicle_roster: Vec<usize>,
    /// Кольцо из семи игроков-сторон `sub_557150`, тикается КАЖДЫЙ кадр из [`GpuScene::tick`] (листинг драйвера — в `crate::logic::turn_ring`).
    /// Сторона сама сообщает из своего тика, что ход отыгран — единственная форма хода ИИ, считаемого и показываемого в одном кадре.
    /// Слоты `0`/`1`/`2` — [`turn::Side::Player`]/`Enemy`/`Civilian` в порядке [`turn::REGISTERED_SIDES`], `3..7` пусты (как на всех уровнях).
    /// Слот 0 — `turn_ring::HumanPlayer` (кончает по `Enter`, [`Self::on_event`]), остальные — заглушки `ComputerPlayer`, кончающие за кадр.
    turn_ring: TurnRing,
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
    /// ≙ аргумент, который `sub_548020` отдаёт `Person::sub_449850`: имя `hold_model` предмета → индекс в
    /// [`crate::level::gpu::PreparedLevel::character_kinds`]. Ключ — логический путь `.SKIN` в нижнем регистре (как у кеша [`resolve_character_kind`]).
    /// ```text
    /// 0x548098  push 0x305                    ; the ACTIVE item, whatever slot it sits in
    /// 0x54809F  call 0x516a10
    /// 0x548105  call 0x449850                 ; Person:: weapon class + MODEL NAME
    /// ```
    /// [ДИЗ] Проп — функция ПРЕДМЕТА, а не слота: оригинал заново читает запись предмета при каждой пересборке частей тела.
    /// Заполняется только при ЗАГРУЗКЕ: таблицы предметов, материалы `units.shader` и список видов не переживают `load_population`,
    /// а вид нельзя добавить в [`crate::level::gpu::PreparedLevel`] после сборки GPU-уровня. Покрывает любую модель, с которой хоть одно тело
    /// спавнилось (в том числе перенесённый предмет), но не модель, которую не принёс никто. [ВЫВОД ПОРТА]
    /// Модели нет, если у предмета нет `hold_model` (броня, патроны, ключи, деньги) или `.SKIN` не разрешился: рука ничего не рисует (пустая ветка `sub_548020`).
    prop_kinds: BTreeMap<String, usize>,
    /// Играющая сторона `Muffle::ISound` уровня (`SndPlayerImp` оригинала, [`crate::logic::sound::SoundBridge`]); без звукового движка (все headless-прогоны) ничего не играет.
    sound: sound::SoundBridge,
    /// Фоновая музыка ≙ `ThemesManager` + `EnemyMusicChanger` + плеер `sub_557700` (`crate::logic::music`).
    /// Заводится [`Self::start_level_music`], тикается из [`GpuScene::tick`] рядом с кольцом ходов (у оригинала оба в `sub_510280`);
    /// без звуковой системы решение видно в [`Self::debug_theme`].
    music: crate::logic::music::MusicDirector,
    /// Сумма `danger_points` видимых отрядом врагов (вход `sub_50E110`; считается проходом [`Self::observe_squad_sight`]).
    /// У оригинала сумму считает сам changer по ключам видимости spectator'а.
    squad_seen_danger: i32,
    /// Отсортированный НАБОР видимых врагов прошлого кадра: изменение ≙ оповещение spectator'а `sub_510340`, взводящее пересчёт опасности для [`Self::music`].
    squad_seen_hostiles: Vec<usize>,
    /// Закрепление [`Self::squad_seen_danger`] для тестов и съёмки: флаг `-seedanger N` ([`Self::pin_seen_danger`]).
    squad_seen_danger_override: Option<i32>,
    /// `Scripts/species/sounds.txt` — звуковые схемы персонажей (`sub_448F40`); пустая таблица — без голоса.
    sound_schemes: sound::SoundSchemes,
    /// `Scripts/Logic/logic_sounds.txt` ≙ cue-таблица `SndPlayerImp` (`sub_558100` → `sub_558BF0`; ленивая инициализация: флаг `dword_70FEE8`, читатель `sub_557790`).
    /// Пустая — молчат перетаскивание, отказ покупки, продажа, levelup, журнал.
    logic_sounds: crate::logic::logic_sounds::LogicSounds,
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
    /// Двери уровня и гексы каждой ([`crate::logic::doors`]); все стартуют закрытыми, как в `sub_436100`.
    doors: doors::Doors,
    /// Клетки лифтов ([`crate::logic::doors::LiftCells`]) — третий реестр загрузчика, параллельный дверному; живые фазы — [`Self::lifts`].
    lift_cells: doors::LiftCells,
    /// Живые фазы лифтов: та же арифметика, что у дверей ([`crate::logic::doors::Door`]), но рёбра пишет правило ВЫСОТ ([`crate::logic::doors::write_lift_edges`]).
    /// Читает [`Self::use_lift`], визуальную половину двигает [`Self::door_part_pushes`].
    lifts: BTreeMap<String, doors::Door>,
    /// Пассажиры едущего лифта: тела, стоявшие на клетках платформы в момент юза.
    /// Их Z каждый кадр следует за фазой платформы ([`Self::carry_lift_riders`]). У оригинала переносит сама высота клетки
    /// (`sub_437A10` меняет высоты клеток платформы); порт хранит мировую позицию тела, поэтому дельту ведёт отдельная запись на время движения.
    lift_riders: Vec<LiftRide>,
    /// Детали уровня с непустой дорожкой ключей — визуальная половина дверей (логическая — [`Self::doors`]).
    /// [`Self::door_part_pushes`] выбирает дорожку на `фаза × длительность` и кладёт матрицу в рендер ([`GpuScene::set_draw_model_override`]) ≙ `DynObject+2380`, который оригинал пишет `sub_4282E0`.
    anim_parts: Box<[AnimatedPart]>,
    /// Свойства поведения размещений `.mllev`; открывающейся двери нужны её слоты `sounds=` ([`crate::logic::objects::LevelObject::sounds`]).
    level_objects: objects::LevelObjects,
    /// Индексы дроу каждого размещения объектов (`индекс в document.object_placements` → дроу), для ВСЕХ размещений ([`StaticAssembly::object_draws`]).
    /// Скрыть разрушенный объект — опустошить геометрию его дроу в [`Self::prepared`] ([`Debris`], [`Self::gpu`]).
    object_draws: BTreeMap<usize, Vec<usize>>,
    /// Обломки разрушенных объектов — скины `Animations/skins/items/{wood|metal|stone}_{1..5}.skin` ([ДАН], все пятнадцать в поставке).
    /// Рисуются как дроп с трупа ([`Self::scattered_item_frame`]); полёт — [ДИЗ] ctor `sub_4EE760` + тик `sub_4EF230` (слои `ModelDestructEffect`), двигает [`Self::advance_destruction`].
    debris: Vec<Debris>,
    /// ОСКОЛКИ стекла — треугольники меша разрушенного объекта ([ДИЗ] ctor `sub_4D0430` + тик `sub_4D1570`, слой `GlassDestruct` системы `wood_destruct`).
    /// Геометрия — отдельный дроу в [`Self::prepared`] (`shard:{obj}:{i}`), матрица пушится каждый кадр ([`Self::shard_pushes`] → [`super::gpu::GpuLevel::set_draw_model_override`]); тик — [`Self::advance_destruction`].
    shards: Vec<Shard>,
    /// Ленивые трейсы мешей destructible-размещений: `индекс размещения → WorldTrace` мировых треугольников его дроу.
    /// Строится по первому запросу пули ([`Self::destructible_mesh_hit`]) из [`super::gpu::draw_raw_triangles`]; геометрия статична, кэш не инвалидируется.
    object_traces: BTreeMap<usize, WorldTrace>,
    /// `Scripts/Logic/alignment.txt`: кто чей враг, по ПОДКОМАНДЕ ([`PopulationPlacement::subteam`]); по нему ИИ ищет цель.
    /// Пусто, если файл не загрузился: все тела нейтральны.
    alignment: alignment::Alignment,
    /// `Scripts/Logic/panic.txt`: распределение «мораль → состояние» для каждого броска паники ([`crate::logic::panic`]); пустая таблица — все спокойны.
    panic_table: panic::PanicTable,
    /// `PanicPlayerDetails::PanicPlayerImp` глазами СЕАНСА, не узла ИИ: `sub_556CA0`/`sub_557090`, обход реестра, зовущий `PanicPlayer::assign`
    /// и при наличии поведения показывающий экран паники (`sub_550B40`).
    /// ОТСТУПЛЕНИЕ: у оригинала объект один на игру, у порта `N + 1` — `AiSide` уже носит свою копию ([`crate::logic::ai_turn`]) для узлов ИИ
    /// (`sub_5AD060` как гейт хода) без ссылки на сцену. Пока [`crate::logic::ai_turn::AiWorld::panic_reaction_playing`] отвечает `false`,
    /// обе копии живут в пределах кадра и не пересекаются; с реакцией дольше кадра это перестанет быть верным.
    panic_player: panic::PanicPlayer,
    /// Маска скрытого движения на текущий ход ([`crate::logic::hidden_movement`]), обновляется на каждом [`TurnEvent::Started`]:
    /// пуста на ходу игрока, `BASE_MASK | checkboxes` на ходу компьютера.
    /// Решает, играется ли ход ИИ на виду или происходит сразу. Оригинал делает это камерным декоратором активности (пока камера не доехала,
    /// активность «не закончена»); цепочки активностей для декорирования у порта нет, поэтому непоказанная ходьба завершается мгновенно.
    camera_mask: hidden_movement::CameraMask,
    /// ≙ таймер слота 3 `CameramanImp` из `AIUtilsDetail::EntityTake` (`sub_52AB50`): каждые 0.2 с заново выдаёт `LookAt` камеры, пока идёт наблюдаемая активность
    /// ([`crate::logic::camera_take::EntityTake`], тик [`Self::advance_camera_take`]). `Some` от постройки активности ([`Self::look_at_shown_activity`]) до её конца.
    camera_take: Option<EntityTake>,
    /// Десять битов `game.hidden_movement.*`, из которых строится маска; собирает [`hidden_movement::checkboxes`] из реестра настроек
    /// (замена конфигуратора `sub_50DC20`: обход `off_7035F8[9..=18]`, `0x100 << (i-9)`).
    /// Ключ, которого нет в файле, получает ЗАРЕГИСТРИРОВАННЫЙ дефолт: `sub_4908A0` регистрирует все десять как `1` (`0x490B2A..0x490BA0`).
    /// Нуль здесь означал, что камера не следовала за телом. При дефолтах каждый ход ИИ ПОКАЗЫВАЕТСЯ (отключается в экране опций);
    /// для разработки — [`Self::debug_set_hidden_movement`].
    hidden_movement_checkboxes: u32,
    /// ≙ `game.anispeed`: множитель воспроизведения, прочитанный из реестра настроек при загрузке (вместо [`crate::model::pose::DEFAULT_ANISPEED`]).
    /// В `kdgame.exe` это не состояние сцены: ctor каждого `Person`/`Vehicle` перечитывает ключ (`0x441FE4`, `0x4423B0`) в `dword_70C378`/`dword_6F1EAC` — одно число на уровень.
    /// Оно должно дойти до ОБЕИХ половин: рендер масштабирует время клипа (`crate::level::skin_pass::SkinPass::set_anispeed`, из [`Self::render`]),
    /// логика делит на него корневое движение ([`crate::logic::movement::walking_speed`], [`crate::logic::movement::step_turn`], [`Self::anim_seconds`]); иначе ноги не совпадут с ходом.
    /// `1.5` на стоковой установке; `3.0` после первого сохранения `Options.exe`.
    anispeed: f32,
    /// Последние значения реестра, виденные [`Self::refresh_live_settings`]: правка из экрана опций доходит до уровня, а закреплённое тестом не затирается.
    live_settings: LiveSettings,
    /// Последний залогированный прогресс хода ИИ (печать только при изменении). Частное `sub_557040` оригинал рисует прогресс-баром `HMForm`; у порта номер идёт в лог ([`Self::pump_turn_ring`]).
    last_progress_logged: f32,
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
    /// Тема дневника и запись в ней, показанные вкладкой `journal` (0-based в [`crate::logic::pol::journal::Diary::themes`] и [`crate::logic::pol::journal::Diary::entries_of`]).
    /// ≙ пара `JF_DiarySheet` в `+28`/`+32`, которую лист СЕРИАЛИЗУЕТ (`sub_58E3C0`; `sub_593180` пишет тему, `sub_591CE0` запись):
    /// выбор переживает закрытие журнала, `screen_page = 0` в [`Self::open_screen`] их не трогает.
    journal_theme: usize,
    /// См. [`Self::journal_theme`].
    journal_entry: usize,
    /// Курсор листа новостей — индекс в [`crate::logic::pol::journal::NewsPool`].
    /// Канал берётся из записи (`NewsInfo::channel`); up/down (`58EAF0` коды 0/1) циклично меняют канал, left/right (2/3) — запись внутри канала.
    news_cursor: usize,
    /// Открытый редактор дневника (`sub_470CF0`): `Some(Header)` — заголовок новой темы (`theme_edit`), `Some(Content)` — текст записи (`content_edit`).
    /// Закрывают `ok` (команды 5/6) и `cancel`/`Esc` (`sub_470830(...,1)`, `sub_471CC0`).
    journal_editor: Option<JournalEditorKind>,
    /// Буфер ввода: оригинал читает его из виджета `edit` слотом `sub_471210(0|1)`; у порта ввод приходит клавишами (`UiEvent::Key`).
    journal_editor_text: String,
    /// Вопрос об удалении, ждущий ответа: команды 1/3 `sub_58ED90` показывают `jf_can_erase_theme`/`jf_can_erase_entry` (`sub_550A90` → модальный `QuestionBox`), удаляют ТОЛЬКО на «да».
    /// У вопроса журнала свой насос [`Self::pump_journal_question`]: общий [`Self::question`] живёт под оверлеем меню, а дневник спрашивает при закрытом меню.
    journal_question: Option<(crate::shell::question_box::QuestionBox, JournalEraseKind)>,
    /// Модальное описание флага (`FlagDescScreen`, `sub_45DCF0`); `None`, пока игрок не кликнул по маркеру карты. Пока висит — ест весь ввод (`45F7E0`).
    flag_desc: Option<FlagDescWindow>,
    /// Нажатие на `ok` модального окна; закрывает только отпускание над той же кнопкой (`sub_45EA50`, фаза 3).
    flag_desc_ok_pressed: bool,
    /// Режим карты NavigationSheet: `sub_471BB0` кнопки `localmap`/`citymap`, показ `sub_472980(0|1)`; конструктор `sub_46F5B0` зажигает `localmap` (`this+124 = 1`), поэтому старт — 0.
    navigation_mode: usize,
    /// Карта эпизода (`MapEpisode<эпизод+1>`, runtime-диалог `sub_471FB0`), разобранная в виджеты для рисования и кликов по меткам уровней.
    navigation_episode: Option<EpisodeMap>,
    /// Последний ключ HotLine: текст меняется только при изменении (хвост `sub_470080` сравнивает с текущим `hot_line` перед SetText).
    hot_line_key: String,
    /// `Scripts/interface/HotLine.txt` — дерево «контекст.виджет → строка». Ключ листа `<колонка>.<имя строки>` (колонка `default` — строка как есть); читается лениво.
    hot_line_table: Option<std::collections::BTreeMap<String, String>>,
    /// Реестр знаний игрока ≙ глобалы `0x70F5C4/C8/CC` ([`crate::logic::handbook`]); его показывает вкладка `database`.
    handbook: crate::logic::handbook::Handbook,
    /// Активная под-вкладка `DatabaseSheet` — индекс в [`crate::logic::handbook::UNITS`] ≙ `sheet+22` (`sub_471FA0`).
    /// При открытии журнала берётся первая непустая (`sub_5913A0`, ветка `a2 == 1`), прежний выбор не хранится.
    database_page: usize,
    /// Позиция просмотра каждого юнита: `(тема, запись)` ≙ `this+1` внутри юнитов оригинала; переживает закрытие журнала.
    database_cursor: [(usize, usize); 4],
    /// Таблицы карточек (`people.txt`/`tech.txt`/`forces.txt` + `locale2`) ≙ фабрики `Info`-объектов; грузятся лениво при первом показе вкладки (как [`Self::trader_table`]).
    handbook_catalog: Option<crate::logic::handbook::HandbookCatalog>,
    /// Счётчик изменений реестра ≙ `dword_710F24`, который `sub_57CBF0` дёргает из `Diary::Add` и `Archive::Add`:
    /// «В журнал добавлена запись» ([`Self::poll_journal`]) отвечает и на info-записи.
    handbook_stamp: u64,
    /// Снимок [`Self::handbook_stamp`] последнего оповещения ≙ `dword_710F20` (`sub_57CC60`).
    handbook_seen: u64,
    /// Баннер карточки, посчитанный [`Self::sync_in_game_screens`] и кладущийся отрисовкой в `image_place` (как портрет окна реплики: у `widget` картинок в таблице нет).
    database_banner: Option<String>,
    /// Реестр карт — имена уровней, где побывал игрок ≙ список синглтона `0x70FC14` (`sub_52B920`).
    /// `sub_52C870` наполняет его на КАЖДОМ входе в уровень (`UsualLevelEnter`, `0x510A51`): имя в списке — no-op, новое — push_back и `sub_57CBF0()`.
    /// Переезжает между уровнями в [`Incoming::maps`]; новая игра сносит (`sub_50E530`).
    visited_levels: Vec<String>,
    /// «Появилась новая карта» ≙ `byte_70FC20`: взводится новым именем ([`Self::visited_levels`]), гасится активацией листа navigation кликом по вкладке (`sub_591650`);
    /// от него [`Self::navigation_update_lit`] (предикат `sub_58D9E0` → `sub_52D190`).
    navigation_dirty: bool,
    /// Выбор первой непустой под-вкладки database (`sub_5913A0`, ветка `a2 == 1`) выполнен на этом уровне.
    /// Форма журнала оригинала живёт СЕССИЮ (`unk_70FDB4`), порт — уровнем: флаг гасится на нём.
    database_activated: bool,
    /// Локальная карта вкладки navigation — `Levels/<уровень>.tga`, считает [`Self::sync_in_game_screens`], рисуется в `level_map` (`sub_472980`, ветка localmap).
    navigation_map: Option<String>,
    /// Точки [`NAVIGATION_FLAG_TABLE`] текущего уровня — маркеры `Levels/Flags/<цвет>_n.tga` в координатах картинки карты [ДАН].
    navigation_flags: Vec<NavigationFlag>,
    /// Полная таблица [`NAVIGATION_FLAG_TABLE`], прочитанная лениво один раз.
    navigation_flag_rows: Option<Vec<NavigationFlagRow>>,
    /// Кнопка открытого экрана, ЗАЖАТАЯ сейчас: `Button+0x40 == 1` (`Pushed`) у оригинала; отпускание по ней узнаёт, чьё действие выполнять.
    /// `[ДИЗ]` `sub_4BD3E0` (`0x4BD3E0`): НАЖАТИЕ ставит `Pushed` и только, действие (слот 48 хозяина) выполняет ОТПУСКАНИЕ, возвращая `Selected`;
    /// иначе окно реплики закрывалось в том же кадре и нажатую картинку никто не успевал показать.
    /// Пара `(лист-диспетчер, виджет)`: вложенный лист журнала диспетчится СВОИМ именем.
    armed_screen_button: Option<(String, String)>,
    /// ≙ собственный `OptionsScreen` у `GameScreen`: `sub_465160` создаёт его (`operator new(0xA8)` → `sub_47CCC0`) и сразу переводит в **режим 1** (`0x4651E6 push 1; call 0x4807E0`).
    /// Открывают `M` (DIK `0x32`) и кнопка HUD 8 (`sub_56B350`); пока он открыт, `FormMgr::pump` (`sub_54F6E0`) форму игры не тикает — пауза [`Self::tick`].
    /// ОТСТУПЛЕНИЕ: у оригинала это дочерний экран `GameScreen` (место в [`IN_GAME_SCREENS`]), порт держит отдельным оверлеем: [`crate::shell::options_screen::OptionsScreenView`]
    /// — виджет со своим состоянием (25 правок, живой `OptionsWrapper`, перетаскивание), а табличный рендерер закрасил бы пустой лист поверх него.
    options: Option<crate::shell::options_screen::OptionsScreenView>,
    /// Тот же диалог, что [`Self::options`], пока он закрыт: `sub_465160` строит ребёнка один раз, `back` лишь гасит флаг активности — правки, `dirtyNew`, вкладка и совет дня переживают закрытие.
    /// Два поля, а не объект с флагом: `self.options.is_some()` уже значит «меню открыто» у десятка читателей (в том числе пауза [`Self::tick`]).
    parked_options: Option<crate::shell::options_screen::OptionsScreenView>,
    /// ≙ байт `+18` синглтона `dword_7112EC` — «игра кончена» (читает `sub_5C37F0`). `None` — идёт; `Some(win)` — флаг поднят (`true` — `wingame`, `false` — `loosegame`).
    /// Пишут только акты конца игры; четыре места записи по побайтовому скану оригинала: `0x5C32B1` (ctor, 0), `0x5C3AC3` (0 — сброс новой игры), `0x630BCB` (`WinGameAct`, 1), `0x63331C` (`LooseGameAct`, 1).
    /// ОТСТУПЛЕНИЕ: лежит на сцене, а не в `PolRuntime`: читатель — кадровый цикл УРОВНЯ ([`GpuScene::tick`] ≙ ветка флага `sub_46B900`, `[ДИЗ 0x46bb21: test al,al; jne 0x46bb2c]`);
    /// оригинал держит флаг до сброса новой игры (`sub_5C3AC0`), порт сносит сцену сменой сцены, новая игра строит её с флагом вниз.
    game_ended: Option<bool>,
    /// Отложенная смена сцены на ФОРМУ МЕНЮ — победный путь `wingame` (`sub_47B240(sub_403D20(), off_6F28AC)`, `off_6F28AC` = `CreditsMenu`).
    /// Как [`Self::pending_level_change`]: `end_game` зовётся из тика очереди актов ([`Self::pump_campaign`]), где сцена себя не заменит.
    pending_shell_menu: Option<&'static str>,
    /// Подтверждение кнопки `exit` (`sub_47A9C0` на `mm_exitfromgame`); рядом с меню, потому что у оригинала это вложенный `ModalLoop`, а порт блокировать не может ([`crate::shell::question_box`]). Берёт мышь первым.
    question: Option<crate::shell::question_box::QuestionBox>,
    /// Чей вопрос висит в [`Self::question`]: выхода ([`OptionsOutcome::ConfirmExit`]) или перезаписи занятого слота (`mm_resaving`, `sub_47DC30`; его «да» пишет сейв).
    /// `None` при поднятом `question` — вопрос выхода.
    resave_question: Option<crate::logic::saves::SaveSlot>,
    /// Каталог сейвов `<игра>/saves`; по умолчанию рядом с корнем ассетов, тесты подменяют [`Self::debug_set_saves_dir`].
    saves_dir: std::path::PathBuf,
    /// «Вы действительно хотите выйти на уровень %s?» — второе место, где оригинал поднимает окно да/нет.
    /// [ДАН] фраза `gf_can_exit_level` в `Scripts/Logic/str_res.txt:105`; [ДИЗ] состояние `6` `sub_569F30` (`0x569F30`, единственный xref ключа)
    /// форматирует её с `LevelName` назначения и отдаёт `sub_550A90` → `sub_46B260` → `sub_47A9C0`.
    /// Отдельное поле, а не второй пользователь [`Self::question`]: тот отвечает в [`Self::pump_ingame_menu`], который идёт только при поднятом [`Self::options`],
    /// а этот вопрос задаётся без меню; две ветки `yes` (выход в меню / переход на карту) не должны путаться.
    exit_question: Option<ExitQuestion>,
    /// Окно `gqs_add_hero` «Взять %s в команду?» — третье модальное окно уровня, у каждого свой «да».
    /// Здесь «да» лишь кладёт ответ, вступление выполняет акт `add_hero`, держащий очередь ([`crate::logic::pol::act_entity::recruit_update`]);
    /// у оригинала окно показывает `sub_5C71E0` изнутри `sub_5C62E0`, вступление — следующей строкой.
    recruit_question: Option<RecruitQuestion>,
    /// Висящий вопрос увольнения из экрана героя ([`DismissQuestion`]); модален — ест весь ввод ([`Self::pump_dismiss_question`]).
    dismiss_question: Option<DismissQuestion>,
    /// «Вы желаете отдать предметы?» (`qqs_want_give_item`) — модальная форма тракта «принеси предмет» (`sub_629330` → `sub_550A90`), четвёртое окно со своим «да».
    /// Поднимает кампания из кадра ([`crate::logic::pol::world::ScriptWorld::bring_ask`]); ответ ждёт [`crate::logic::pol::world::ScriptWorld::bring_answer`].
    bring_question: Option<BringQuestion>,
    /// `Scripts/interface/InventorySlots.txt`, читается один раз: оригинал держит таблицу в глобале (`dword_7111F0`), выбор [`InventoryFormImp3::ctor`] ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]).
    /// `None` до первого [`Self::inventory_layout`]; навсегда `None` (с одним [`Self::post_message`]), если таблица не загрузилась.
    inventory_slot_table: Option<crate::logic::slots::SlotTable>,
    /// `Scripts/Logic/str_res.txt` — текст за каждым ключом движка; пусто при нечитаемой таблице: сообщение для неизвестного ключа пустое, как у `sub_5230E0`.
    strings: crate::logic::str_res::StringTable,
    /// `Scripts/pol/locale.txt` — текст и озвучка каждой реплики кампании ≙ ленивый синглтон `sub_5C6100`.
    /// На сцене, а не в [`crate::logic::pol::runtime::PolRuntime`] (там своя копия для `addrec`): `say` доходит до уровня через
    /// [`crate::logic::pol::world::ScriptWorld::say_show`] ИЗНУТРИ `runtime::with(...)`, второй заход в тот же `RefCell` невозможен.
    /// Читается один раз на загрузку уровня; промах ключа показывает игроку `No such phrase: <key>` ([`crate::logic::locale::Locale::say`]).
    phrases: crate::logic::locale::Locale,
    /// `Scripts/pol/random_phrases.txt` — кому какие типовые фразы позволены ≙ ленивый синглтон `dword_71135C` (`sub_5CD4C0`). Пусто — болтовня молчит, как у оригинала без файла.
    random_phrases: crate::logic::random_phrases::RandomPhrases,
    /// Открытое окно реплики ≙ `DialogScreen` в состоянии «жетон `+92` ещё не взведён».
    /// `Some`, пока очередь скриптовых актов заморожена ожиданием игрока ([`crate::logic::pol::act_say`]); закрывают кнопка `back` и четыре клавиши
    /// [`crate::logic::say::CLOSING_KEYS`], таймера и автозакрытия по звуку у оригинала нет.
    say_window: Option<crate::logic::say::SayWindow>,
    /// Экран, открытый ДО реплики. `[ПСК]` `sub_45D720` запоминает состояние каждого брата-виджета битовой маской и восстанавливает на выходе; у порта «брат» один — текущий экран ([`crate::logic::screens::Screens`]).
    say_screen_before: crate::logic::screens::GameScreenState,
    /// ≙ панель сообщений: строки, которые постит `sub_56E350`, свежие последними. Накопительна, как хранилище текстбокса оригинала (его скролл возвращает ранние строки):
    /// [`MESSAGE_WINDOW_LINES`] ограничивает только показ [`Self::hud_state`]. Таймера затухания у порта нет — выдуманное число было бы выдуманным.
    messages: Vec<String>,
    /// На сколько строк лента прокручена ВВЕРХ от низа (`0` — прижата к свежим) ≙ скролл `textbox` ленты.
    /// Стрелки `message_scroll_up`/`message_scroll_down` (`MessageWindow.txt`) крутят построчно (`sub_465BD0`, `textbox`-слот 55 `+220`, шаг `1`);
    /// `sub_464590` (пост строки) тем же слотом с кодом `3` прижимает показ к концу.
    message_scroll: usize,
    /// Насколько лента ВЫДВИНУТА — три ступени `GameScreen::MessageWindow` (`this+96`, цель `f24`, диапазон `this+84..this+88`).
    /// Правый столбик (`message_up`/`message_down`) или `Num +`/`Num −` двигает цель на половину высоты окна (`sub_464BA0`/`sub_4647A0`: `pos ± (max−min)·0.5`);
    /// анимация `sub_467620` везёт позицию (`this+92`) со скоростью `144.96 px/s` (`this+100`), сжимая регион текстбокса.
    /// Конструктор `sub_463200` оставляет окно утопленным (`f24 = f22`), а `sub_56E350` перед постом поднимает его на шаг: поэтому по умолчанию лента уменьшена.
    message_extent: MessageExtent,
    /// Текущая ВИДИМАЯ высота ленты, px: летит к `message_extent.pixels()` со скоростью `sub_467620` (`144.96 px/s`).
    /// Лист рисунка сдвинут вниз на разницу, окно строк финальное: текстбокс оригинала прижат к концу, верхние строки обрезаются клипом.
    message_extent_anim: f32,
    /// Левый столбик ленты ПОД курсором и накопленный повтор — hover-скролл (`sub_465BD0` крутит и на Press, и на событие `4`).
    /// Код `4` у прочих виджетов — приход курсора, однократный; повтор каждые [`MESSAGE_ARROW_REPEAT`] мс — [ДИЗ] допущение порта.
    message_arrow_hover: Option<(MessageArrow, f32)>,
    /// ≙ `dword_710F20`: снимок формы счётчика изменений дневника ([`crate::logic::pol::runtime::PolRuntime::journal_stamp`], ≙ `dword_710F24`).
    /// Берётся, когда [`Self::poll_journal`] решает, что панели нужно сказать; счётчик принадлежит дневнику, снимок — `GameFormImp` (`sub_57CC60`).
    journal_stamp: u64,
    /// ≙ `GameFormImp+84`: показание часов уровня, когда должен идти следующий опрос дневника; перевзводится на `clock + `[`JOURNAL_POLL_PERIOD`] (`sub_569F30`: `this+84 = this+85 + dword_70D960`).
    journal_poll_due: f32,
    /// Собственный генератор сцены: оригинал держит два глобальных состояния и тянет из них каждое боевое решение.
    /// Сидится от имени уровня, как генератор населения (воспроизводимость). ПСК: чем сидит оригинал — не выяснено (`0x510BE0`), выбор порта собственный.
    rng: Lehmer,
    /// Глобальный флаг `sub_5C3800` — РЕЖИМ БОЯ: «есть ли на уровне тело, враждебное ФРАКЦИИ игрока». `sub_5C3D60` пересчитывает `sub_5C38F0()` и при смене входит
    /// (`sub_5C39D0`, событие `0x18`) или выходит (`sub_5C3AE0`, событие `0x17`). `true` = в бою = учёт ОД включён.
    /// ⛔ `sub_5C3800` возвращает ПРОТИВОПОЛОЖНОЕ полю (дизассемблер: `0x5C3800` = `cmp byte [ecx+0x10], al; sete al`, «НЕ в бою»; потребитель `0x468328` берёт ветку `"--"`, когда ответ ненулевой).
    /// Условия видимости в предикате оригинала НЕТ ([`Self::recompute_combat_mode`]). Гейтит (`0x5C3800`): списание ОД (`sub_518DF0`), оверлей доступности (`sub_530530`: вне боя в зоне ВСЕ достижимые гексы),
    /// показ цены/нехватки у курсора (`sub_572470`), передачу хода (`sub_557150`: вне боя ход игрока не передаётся).
    /// Выводится [`Self::recompute_combat_mode`] из ПОПУЛЯЦИИ уровня и `alignment.txt`.
    combat_mode: bool,
    /// Закрепление [`Self::combat_mode`] для тестов и съёмки ([`Self::debug_pin_combat_mode`]); `None` — флаг по популяции.
    combat_mode_override: Option<bool>,
    /// Тестовый шов: что последнему выстрелу сказали про спину цели ([`attack::Target::from_rear`]); `None` до первого выстрела.
    /// Нужен, чтобы отличить вычисленный флаг от зашитой константы: пишет [`Self::fire_between`] на каждом выстреле (включая промах — флаг считается до броска).
    last_shot_from_rear: Option<bool>,
    /// Всё, что выронили мёртвые на уровне — мировой реестр `sub_53DD60` ([`crate::logic::death::WorldDrops`]), разбросанный по гексам падения.
    /// Отдельный реестр, а не предметы в инвентаре трупа: номер сущности — id тела везде, из [`Self::bodies`] ничего не удаляется, а добыча должна покинуть тело;
    /// оригинал хранит так же (запись и модель рождаются одним жестом, `[ДИЗ 0x53DD60]`). Модели лежащих предметов строит [`Self::scattered_item_frame`].
    world_drops: crate::logic::death::WorldDrops<carried::Carried>,
    /// Случайные угол и масштаб каждой лежащей вещи, по одному броску на предмет
    /// (`[ДИЗ 0x40F5CF..0x40F604]`). Ключ -- номер записи реестра; записи, которых больше нет,
    /// выгляд вместе с моделью (`sub_545B60` -> `sub_401720`), что и делает
    /// [`Self::scattered_item_frame`]'s `retain`.
    scattered_looks: BTreeMap<usize, ScatteredLook>,
    /// Разрешённые виды лежащих предметов по ключу скина; `None` — не открылся даже What_is (диагностика один раз на ключ). Кэш на сцене: вид грузится один раз на предмет, как у оригинала.
    scattered_kinds: BTreeMap<String, Option<std::sync::Arc<super::gpu::ScatteredItemKind>>>,
    /// Дом трупа: всё, что осталось от погибшего тела после того, как его запись снята из общего списка.
    /// `[ДИЗ 0x518C5B..0x518C63]` смерть НЕ снимает узел показа (у `sub_50B960` и `sub_5C6960` здесь `sub_546430`, у смерти его нет), а `sub_51F590` сразу уничтожает сущность:
    /// труп у оригинала есть только на стороне отрисовки. Доказательства и выбор «список, а не таблица по номеру» — [`crate::logic::death::Corpse`]; состав показа — [`CorpseDisplay`].
    /// Заполняет [`Self::retire_dead_body`], сдвигает [`Self::undraw_bodies`], читают сборщики пересборки ([`Self::all_body_transforms`] и соседи).
    corpses: crate::logic::death::Corpses<CorpseDisplay>,
    /// Липкий режим ВЗЛОМА: бит 2 `GameForm+40`, переключается `sub_56B700` (`*(this+10) ^= 4`) клавишей `H`, сбрасывается `HackCursorMgr::onClick` (`sub_568FB0`): одно нажатие = одна попытка.
    /// Пока поднят, [`crate::logic::cursor_manager::adviser`] отвечает `hack` над чем угодно: бит проверяется ДО цепочки `sub_56ED30`.
    hack_mode: bool,
    /// Какие из пяти клавиш-модификаторов зажаты в этом кадре — половина `byte_70DC88[DIK]` каждого предиката `UsualCursorAdviser` (`sub_56DCE0`, `sub_56DA30`, `sub_56D9D0`, `sub_56DCB0`, `sub_56DCD0`).
    /// Оригинал читает массив DirectInput; winit узнаёт о клавише из события, поэтому состояние защёлкивается. Через него достижимы `Use`, `Attack`, `Treatment`, `Rotate`, `Swap`.
    held_keys: cursor_manager::HeldKeys,
    /// `Scripts/Interface/Cursors.txt` как его держит `MenuMgr::ic_MouseCursor` (`0x478430`): двенадцать строк, порядок строки = индекс картинки. Читается в [`load_interface`].
    /// Пустая таблица — не ошибка: [`Self::cursor_mode`] оставляет системный курсор видимым.
    cursor_table: crate::logic::cursors::CursorTable,
    /// Менеджер курсора ЭТОГО кадра: `sub_570DA0` (`GameForm::updateCursor`) пересчитывает его каждый кадр до отрисовки картинки.
    /// Цепочка `sub_56ED30` живёт в кадровом `sub_570DA0`, а `mgr->onClick` (слот 1) зовётся ПОСЛЕ неё и только при ЛКМ — иначе картинка отставала бы на клик.
    /// Старт — [`CursorManager::Null`] (`onClick` = `nullsub_1`): клик до первого кадра ничего не делает.
    cursor_manager: CursorManager,
    /// Предмет «на курсоре» — состояние `DragDropManager`, а не поле тела: отпускания кнопки у оригинала нет, только клик-взял/клик-положил через ОДИН общий курсор игрока.
    /// Клик СНИМАЕТ предмет с экрана либо кладёт снятый ранее; отдельного «выделения» нет. `None` — курсор пуст.
    held_item: Option<crate::logic::slot_drag::Held>,
    /// Где лежат предметы `InventoryScreen`, пока экран открыт: [`crate::logic::slot_view::CellMemory`] — объект вида оригинала ([ДИЗ] `0x48436C–0x48437C`).
    /// Без него раскладка first-fit пересобиралась каждый кадр и предмет уезжал из ячейки игрока. Обнуляется в [`Self::open_screen`] — `SlotStrategy::Fill` (`sub_5B2190`).
    inventory_cells: crate::logic::slot_view::CellMemory,
    /// Восемь временных прибавок `StandartLeveluper` (`this+12..this+40`) в порядке [`crate::logic::levelup`]: сила, ловкость, реакция, точность, интеллект, механика, зрение, HP.
    /// Плюс/минус (`sub_58A310`/`sub_589AF0` через [`Self::handle_screen_widget`]) пишут только их; тело и `free_points` не тронуты до применения
    /// (`sub_589840`, [`Self::leveluper_commit`]) при закрытии листа или смене героя (`sub_58AA00`). Деструктор (`sub_5897B0`) коммит не вызывает.
    leveluper_temps: [i32; crate::logic::levelup::TRAIT_COUNT],
    /// То же для `TradeScreen`. Отдельно от [`Self::inventory_cells`]: индексы групп свои ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`] против [`crate::logic::slots::TRADE_SLOT_BINDINGS`]).
    trade_cells: crate::logic::slot_view::CellMemory,
    /// Над каким предметом висит курсор и как давно ([`crate::logic::slot_view::IconInterest`]): вход подсветки «патрон подходит стволу».
    /// Одно поле на оба экрана: открытый экран забирает кадр целиком ([`Self::interface_overlay`]); гасится в [`Self::open_screen`] вместе с ячейками.
    icon_interest: crate::logic::slot_view::IconInterest,
    /// `dword_70FBAC` — кошелёк отряда ([`crate::logic::trade::Purse`]); деньги сквозь `Take` (`sub_52C360`) — первый путь, который их зачисляет.
    purse: crate::logic::trade::Purse,
    /// `Scripts/interface/TradeSlots.txt`, читается лениво один раз, как [`Self::inventory_slot_table`] (`dword_7111F0` служит и `InventoryFormImp3::ctor`, и `ShopFormImp::ctor`).
    trade_slot_table: Option<crate::logic::slots::SlotTable>,
    /// `Scripts/Logic/traders.txt`, лениво один раз, как [`Self::trade_slot_table`]. Не тянется из [`load_population`] вместе с [`Self::item_tables`] (тот же файл, `PeopleTables::traders`):
    /// `people` там давно вышел из области видимости, а второе чтение маленького файла дешевле переделки владения.
    trader_table: Option<crate::logic::trade::TraderTable>,
    /// Содержимое `S_TRADE` — предметы, выложенные игроком на продажу в этой сессии. Это область ПРОДАЖИ, не склад торговца ([`crate::logic::slots::TRADE_SLOT_BINDINGS`]):
    /// за декоратором `S_TRADE` (`MarketSlotDecorator`) нет `Inventory`, как и за землёй (`S_GROUND`, [`Self::world_drops`]); очищает `sell` в [`Self::click_trade_slot`].
    /// (D22/`589060`): лот — НАСТОЯЩИЙ экземпляр предмета ([`CounterLot`]) плюс номер выложившего тела: при закрытии непроданное возвращается исходному владельцу,
    /// а не «нынешнему выделенному бойцу», поэтому владелец запоминается в момент выкладывания и переживает смену героя.
    trade_counter: Vec<CounterLot>,
    /// Выделенный предмет в отфильтрованном списке ТЕКУЩЕЙ вкладки: `up_buy`/`down_buy` листают, `buy` читает. Зажимается там, где читается, потому что `buy` меняет длину списка.
    trade_selected: usize,
    /// С КАКИМ торговцем идёт торговля — тем, к телу которого кликнули и к которому подошёл боец.
    /// У оригинала поля нет: `sub_572110` (`0x572110`) получает торговца АРГУМЕНТОМ (`TraderEntity::Accept`, `0x5AFC70`, слот 2) и передаёт в `sub_550E90` (`0x550E90`);
    /// у порта данные экрана живут в `GameScene`, поэтому аргумент хранится здесь. Заполняет [`Self::open_trade_with`], обнуляет [`Self::open_screen`] на другом экране.
    trade_with: Option<usize>,
    /// Прилавок, отложенный до конца разговора. У оригинала вопрос выдачи «Вы желаете отдать предметы?» модален внутри обхода подписчиков `on_talk` (`sub_629330` → `sub_550A90`),
    /// поэтому шаг 2 визитора торговца `sub_572110` (гейт `sub_5C2060`) видит его ИСХОД: на «да» очередь несёт акты `on success`, экран не открывается, реплика играется ДО прилавка.
    /// Порт поднимает вопрос кадрами позже ([`crate::logic::pol::runtime::PolRuntime::pump_bring_deliveries`]): визитор ставит торговца сюда, экран открывает [`Self::pump_campaign`] после разговора.
    /// Сбрасывается открытием экрана ([`Self::open_trade_with`]) и новым визитором.
    trade_pending: Option<usize>,
    /// Цель, к которой боец ИДЁТ — «подход» между кликом и разговором (для торговца — и открытием экрана).
    /// У оригинала цель держит `EntityUseManager` (`sub_56AE20`) и по завершении `MoveActivity` зовёт `TraderEntity::Accept` слотом 6 (`sub_56FD70`);
    /// у порта менеджеров-объектов нет, «что сделать по прибытии» хранится рядом с единственной активностью [`Self::active_movement`].
    pending_use: Option<PendingUse>,
    /// То же для ВЗЛОМА: `EntityHackManager` слот 1 строит подход, слот 6 ждёт прибытия ([`GameScene::start_hack_approach`]).
    pending_hack: Option<PendingHack>,
    /// То же для ПОСАДКИ: `HumanShipmentManager` слот 1 (`sub_5683A0`) строит подход, слот 2 (`sub_567DF0` → `ShipmentActivity`) ждёт прибытия ([`GameScene::board_at_cursor`]).
    pending_shipment: Option<PendingShipment>,
    /// Экипажи исчезнувших носителей, ждущие нового корпуса того же скриптового переезда (`disappear`+`spawnz` одним актом) — [`RespawnCrew`].
    /// [`GameScene::pump_campaign`] чистит их видимым выбросом, если корпус не пришёл.
    respawn_crew: Vec<RespawnCrew>,
    /// Отложенные сценарные смерти (`die(X)`/`kill(A,B)`): акт идёт внутри `runtime::with`, а гибель рассылает оповещение через тот же `with` (реентрантно нельзя),
    /// поэтому заявка кладётся сюда и выполняется в [`Self::pump_campaign`] после прогона очереди.
    script_kill_queue: Vec<(String, Option<String>)>,
    /// То же для ОБЪЕКТА карты: `ObjectUseManager` слот 1 (`sub_568640`) строит подход, слот 2 (`sub_567E20`) ждёт прибытия ([`GameScene::finish_object_use`]).
    pending_object_use: Option<PendingObjectUse>,
    /// То же для ТРУПА: «использовать» по трупу строит подход к его клетке, полка земли (`UsualGround`) открывается по прибытии ([`GameScene::use_corpse_at_cursor`]).
    pending_corpse_use: Option<PendingCorpseUse>,
    /// Активное окно-хранилище контейнера (`StoreBoxGround2`), см. [`StoreBoxState`].
    storebox: Option<StoreBoxState>,
    /// Показано ли СЕЙЧАС окно-хранилище (полка ящика в листе персонажа). Открыватель `sub_550850` получает `StoreBoxGround2` АРГУМЕНТОМ:
    /// обычный инвентарь по `I` полку не показывает, даже пока [`Self::storebox`] жив; закрытие экрана гасит флаг, но не остаток.
    storebox_open: bool,
    /// Активное окно полки трупа (аналог `UsualGround`): пока открыто, `S_GROUND` показывает землю вокруг ТРУПА, а не выделенного бойца ([`GameScene::open_corpse_shelf`]).
    corpse_shelf: Option<CorpseShelf>,
    /// Чья прогулка идёт по этому номеру — замена УКАЗАТЕЛЯ `act+68`.
    /// `[ДИЗ 0x633A11..0x633A19]` `PoL::MovePersonAct::start` кладёт в `act+68` указатель на ходока и подписывает свой `EntityObserver` на код 6;
    /// `[ДИЗ 0x6336A0..0x6336DE]` слот 1 наблюдателя обнуляет `act+68`; `[ПСК 0x633AB0]` `update` возвращает походку только при `*(this+68) != 0`.
    /// У оригинала «моя ли ещё сущность» — сравнение указателей; переиспользованный номер не даст «да».
    /// ОТСТУПЛЕНИЕ: у порта указателя нет (номер переиспользуется), поэтому каждая прогулка получает номерок, он же в [`crate::logic::pol::world::ScriptMove`];
    /// не совпал или записи нет — возвращать походку некому ([`Self::script_restore_gait`]). Снимает [`Self::forget_body_number`].
    script_move_tickets: BTreeMap<usize, u64>,
    /// Источник номерков [`Self::script_move_tickets`]: просто следующий, за запуск уровня не повторяется.
    next_script_move_ticket: u64,
}
