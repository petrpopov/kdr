//! Загрузка уровня: ошибки, входные данные захода (`Incoming`), отладочные опции, отчёт о ходе загрузки.

use crate::level::scene::*;

/// Контекстный отказ при построении CPU-данных сцены уровня.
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
    /// Куски сейва не сошлись со свежесобранным реестром кампании (поиндексные длины, [`crate::logic::pol::saves::PolSaveError`]) — ≙ класс `Wrong save version`: сейв от другой кампании молча смешивать нельзя.
    Save(crate::logic::pol::saves::PolSaveError),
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
            Self::Save(error) => write!(formatter, "save does not match the campaign: {error}"),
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
            Self::Save(error) => Some(error),
        }
    }
}

/// Что загрузка наследует от уровня, который игрок только что ПОКИНУЛ, вместо старта с нуля. `squad` — приехавший отряд вместо свежего [`Squad::form`] из таблицы расстановки уровня (как различаются два случая — в доке [`World::squad`]). `landing_point` — слот точки перехода назначения, на который садится отряд ([`crate::logic::transitions::Crossing::point`]); `None`, когда переход точки прибытия не объявляет (`transitions::arrival` для шипнутых односторонних заглушек): тогда работает центроидный фолбэк [`squad::land`], а отряд не теряется из-за неразрешимой посадки.
/// `camera_pose` — поза, в которой камера осталась на ПРЕДЫДУЩЕЙ карте («камеру между картами держать общей, как в оригинале»). У оригинала камеры «на карту» нет: объект `GraphPipe+60` собирается ОДИН раз за запуск в конструкторе `Shell` (`sub_4AE070` → `sub_4ADEF0` → `sub_495870` → `sub_493670`) и в стартовую позу (`sub_4B0FD0`: глаз `(0,0,0)`, взгляд `+X` и 45° вниз) садится только там же — у `sub_4B0FD0` ровно два вызывающих, оба конструкторы, ни один не связан с загрузкой уровня. Это не косметика: сторону, с которой камера встанет на новой карте, выбирает поиск `sub_4939E0` по азимуту `цель − ГЛАЗ`; пока порт заводил каждой карте свою камеру, «глазом» на второй карте был нуль координат, и сторона получалась порта. Орбитная дистанция не входит нарочно: заход кончается наведением на бойца (`sub_494300` ставит глаз ровно в `11` от цели), и она всё равно переустанавливается.
pub(in crate::level::scene) struct Incoming {
    pub(in crate::level::scene) squad: Squad,
    /// Флаг боя ПРЕДЫДУЩЕЙ карты (`+16` синглтона `sub_5C3240`): у оригинала он переживает переход — тихий сброс `sub_5C3AC0` зовут только новая игра, загрузка сейва и конструктор `Shell`. `None` — переход не с живой карты (сейв, тест). Заход читает его после расстановки ([`GameScene::settle_combat_flag_on_arrival`]): `true` и мирная новая карта дают `1 → 0` и `sub_5C3AE0` (лечение отряда); карта с врагами оставляет `1`, лечения нет.
    pub(in crate::level::scene) combat_flag: Option<bool>,
    /// Поля «везём тела» больше НЕТ — следствие устройства, не упрощение. `{ДИЗ 0x5107C0}` `UsualLevelEnter` НЕ пересоздаёт отряд: реестр сущностей оригинала — статический массив на 256 слотов, один на весь запуск; заход сносит из него чужих двумя проходами (`sub_50B960(0x700, ~4, 0x3B0000)` — все, кроме стороны `4`, и `sub_50B960(~0x100, 0xFF, 0x3B0000)` — всё не-человек, включая технику отряда), а оставшихся ПЕРЕСТАВЛЯЕТ: обход `sub_5205F0(0x700, 0xFF, 0x3B0000)` подаёт каждого в слот 8 «сесть на точку входа» и слот 11 «развернуться на случайный угол». Тела те же, номера те же, терять при переезде нечего.
    /// Раньше везли только состав ([`crate::logic::squad::SquadMember`]: имя, метка, СТАРТОВАЯ экипировка, походка, поза), тело собиралось заново по `people.txt`, и при каждом переходе пропадали ранения, подобранное и будущий опыт; затем тела ВЕЗЛИСЬ клонами (`carried_bodies`), потому что реестр умирал вместе со сценой. Реестр теперь живёт весь запуск (`super::entities`), тела лежат в нём сами, а [`load_population`] снимает их по номерам [`crate::logic::squad::SquadMember::body`]. Пустой `members` — отряд, не сформировавшийся на прошлой карте; `None` на месте тела бойца — тела не было (погибло): место собирается из таблицы этой карты.
    pub(in crate::level::scene) landing_point: Option<u8>,
    pub(in crate::level::scene) camera_pose: Option<CameraPose>,
    /// Генератор случайных чисел в состоянии, в котором остался на ПРЕДЫДУЩЕЙ карте. У движка он общий, как камера: два слова в `.data` (`0x702B44` и `0x702B4C`), заводятся один раз при старте процесса таблицей статической инициализации и ничем не сбрасываются (`crate::logic::rng`); своего генератора у уровня нет. `None` — первая загрузка запуска: сцена заводит генератор сама, [`Lehmer::at_process_start`].
    pub(in crate::level::scene) rng: Option<Lehmer>,
    /// Кошелёк (`sub_52BAD0`) — состояние КАМПАНИИ, один ленивый синглтон на весь запуск, а не поле каждой карты: переезжает через `Incoming`, как камера/генератор/реестр карт. `None` — первая загрузка, стартовые 100 (`dword_703F60`) ставит [`crate::logic::trade::Purse::new`]. Сброс — только новая игра (`sub_50E530(0)`), не переход карты.
    pub(in crate::level::scene) purse: Option<crate::logic::trade::Purse>,
    /// Справочник знаний (`sub_50EC10`) — архив запуска, часть сохранения, а не пустое поле каждой сцены: переезжает через `Incoming` вместе с прочитанностью; `None` — первая загрузка. НЕ переносить знания повторной выдачей исходных наборов: это изменило бы прочитанность и порядок записей.
    pub(in crate::level::scene) handbook: Option<crate::logic::handbook::Handbook>,
    /// Реестр карт с прошлой карты — `(посещённые, «есть новая»)`. Оригинал держит его ВНЕ уровней (синглтон `0x70FC14`, один на запуск), у порта сцена пересобирается — список едет в [`Incoming`], как камера и генератор; имя текущего уровня добавляет конструктор (ветка `sub_52C870`).
    pub(in crate::level::scene) maps: Option<(Vec<String>, bool)>,
}

impl Incoming {
    /// Собрать [`Incoming`] ИЗ СЕЙВА — вторая точка построения того же struct. Всё, что у оригинала переживает лоад как состояние ЗАПУСКА (кошелёк `52BAD0`, архивы `50EC10`, реестр карт `52B920`, камера `52B800` — один объект `GraphPipe+60` на запуск, генератор `0x702B44`), едет отсюда, а не дефолтится первой загрузкой. Точки высадки нет — камеру наводит штатный путь построения `aim_camera_at_entry`.
    pub(in crate::level::scene) fn from_save(save: &crate::logic::saves::SaveData) -> Incoming {
        let squad = save.squad.as_ref().map_or_else(Squad::default, |saved| {
            let mut squad = Squad::default();
            squad.apply_saved(saved);
            squad
        });
        let purse = save.purse.as_ref().map(|saved| {
            let mut purse = crate::logic::trade::Purse::with_switch(saved.amount, saved.enabled);
            purse.apply_saved(saved);
            purse
        });
        let handbook = save.handbook.as_ref().map(|saved| {
            let mut handbook = crate::logic::handbook::Handbook::new();
            handbook.apply_saved(saved);
            handbook
        });
        let maps = save
            .levels_visited
            .as_ref()
            .map(|levels| (levels.visited.clone(), levels.navigation_dirty));
        Incoming {
            squad,
            combat_flag: None,
            // Сейв снят с осевшего мира: никто не ждал точки высадки.
            landing_point: None,
            camera_pose: save.camera.map(|camera| live_camera_pose(camera.pose)),
            rng: save
                .rng
                .map(|rng| Lehmer::with_states(rng.integer_state, rng.real_state)),
            purse,
            handbook,
            maps,
        }
    }
}

/// Поза камеры ↔ кусок `logic_camera_pool` сейва ([`crate::logic::saves::SaveCameraPose`]); у glam нет serde-фичи, и она не нужна — поза и есть три числа.
pub(in crate::level::scene) fn saved_camera_pose(
    pose: CameraPose,
) -> crate::logic::saves::SaveCameraPose {
    crate::logic::saves::SaveCameraPose {
        position: pose.position.to_array(),
        yaw_radians: pose.yaw_radians,
        pitch_radians: pose.pitch_radians,
    }
}

/// Пара к [`saved_camera_pose`] — восстановление.
pub(in crate::level::scene) fn live_camera_pose(
    saved: crate::logic::saves::SaveCameraPose,
) -> CameraPose {
    CameraPose {
        position: Vec3::from_array(saved.position),
        yaw_radians: saved.yaw_radians,
        pitch_radians: saved.pitch_radians,
    }
}

pub(in crate::level::scene) struct StaticAssembly {
    pub(in crate::level::scene) prepared: PreparedLevel,
    pub(in crate::level::scene) diagnostics: BTreeSet<String>,
    pub(in crate::level::scene) material_count: usize,
    pub(in crate::level::scene) fallback_count: usize,
    pub(in crate::level::scene) triangle_count: usize,
    /// Сколько кусков пошло быстрым однопроходным путём (свёрнутая пара), а сколько общим многопроходным, — для сводки загрузки; не диагностика, потому что ни то ни другое не ошибка.
    pub(in crate::level::scene) folded_count: usize,
    pub(in crate::level::scene) general_multipass_count: usize,
    /// Индексы дроу каждой анимируемой детали — `индекс размещения → (индекс дроу, локальная матрица куска)`. Считаются ЗДЕСЬ: нумерация дроу зависит от деления кусков на legacy/multipass (legacy идут первыми), знать это может только сам сборщик.
    pub(in crate::level::scene) anim_draws: BTreeMap<usize, Vec<(usize, Matrix3)>>,
    /// Индексы дроу КАЖДОГО размещения объектов — `индекс размещения → [индексы дроу]`, теми же метками, что `anim_draws`, без требования дорожки. Скрыть разрушенный объект — опустошить геометрию этих дроу.
    pub(in crate::level::scene) object_draws: BTreeMap<usize, Vec<usize>>,
}

/// Отладочные переопределения загрузки уровня — `-pose`/`-entry`/`-phase`/`-possess-any` в одной структуре, чтобы [`GameScene::load_debug`]/[`GameScene::open_node`] брали ОДИН новый параметр, сколько бы флагов ни добавилось. Заменила пару-близнецов `load_debug`/`load_debug_with_possession` (и `load_node_debug`/`load_node_debug_with_possession`): у каждой уже шесть позиционных параметров, последний — голый `bool`, по месту вызова не видно, какой позиции он соответствует. `Default` совпадает с поведением «ничего не переопределено» старых вызовов, поэтому [`GameScene::open_node`]/[`GameScene::open_node`] строят такую структуру, а не пробрасывают `None`/`None`/`None`/`false` руками.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DebugOptions {
    /// `-pose x,y,z,yawDeg,pitchDeg` — см. [`GameScene::set_camera_pose`].
    pub pose: Option<[f32; 5]>,
    /// `-entry N` — см. [`GameScene::aim_camera_at_entry`]. Уступает `pose`, когда заданы оба (док [`GameScene::load_debug`]).
    pub entry: Option<u8>,
    /// `-phase N` — см. `LevelData::campaign_phase`/`load_population`.
    pub phase: Option<u32>,
    /// `-possess-any` — см. `DebugFlags::possess_any`.
    pub possess_any: bool,
    /// `-give <sys_name>` — что это называет и зачем нужно, см. [`crate::core::cli::LaunchOptions::give`]. Применяется в `load_population`, а не post-construction, как `pose`/`entry`/`possess_any`: смена предмета в руке меняет, в какой проп `.SKIN` разрешается `held_kind`, а он запечён в GPU-пакет персонажей на загрузке, дешёвого способа применить это потом нет. Меняются только тела, чей слот `hands` УЖЕ разрешает предмет ([`hold::held_item`] даёт `Some`): `None` покрывает всех безоружных (гражданские с пустой ячейкой `hands`) и все [`Section::Vehicles`]/[`Section::Traders`] (до [`hold::held_item`] не доходят), так что проверка — ровно «не трогает никого, кого флаг не касается».
    pub give: Option<String>,
    /// `-sandbox` — закрепить сцену вне боевого режима на сессию; почему это пин, а не переключатель и почему не выдуманное состояние — [`crate::core::cli::LaunchOptions::sandbox`]. Применяется post-construction, как `pose`/`entry`/`possess_any`.
    pub sandbox: bool,
    /// `-seedanger N` — закрепить вход опасности плеера музыки на сессию ([`crate::core::cli::LaunchOptions::seen_danger`]); применяется post-construction через `Self::pin_seen_danger`, как `sandbox`.
    pub seen_danger: Option<i32>,
    /// `-autoturn` — возвращать ход игрока кольцу каждый раз, как он приходит, чтобы прогон без человека показывал, как ИИ-стороны играют свои ходы ([`crate::core::cli::LaunchOptions::autoturn`]).
    pub autoturn: bool,
    /// `-freelook` — [`crate::core::cli::LaunchOptions::free_look`]. Выключен: мышь не может захватить камеру, `T` инертна.
    pub free_look: bool,
    /// `-path-preview` — [`crate::core::cli::LaunchOptions::path_preview`]. Выключен (по умолчанию) — как у оригинала: серый маршрут принадлежит идущему телу, не курсору. Применяется post-construction через [`GameScene::set_path_preview`].
    pub path_preview: bool,
}

impl DebugOptions {
    /// Строит отладочные переопределения из разобранной командной строки `-pose`/`-entry`/`-phase`/`-possess-any`/`-sandbox` — однострочная конструкция `shell::app::route_scene`, единственное место, где настоящая сессия строит их из [`crate::core::cli::LaunchOptions`] (остальные вызывающие берут [`DebugOptions::default`] или собирают руками узкое переопределение).
    #[must_use]
    pub fn from_launch_options(options: &crate::core::cli::LaunchOptions) -> Self {
        // Запуск с отладочным флагом — сеанс разработчика: отладочные клавиши уровня работают без ключа `port.debug.enabled` ([`crate::core::dev_mode`]).
        if options.is_debug_session() {
            crate::core::dev_mode::mark_session();
        }
        Self {
            pose: options.pose,
            entry: options.entry,
            phase: options.phase,
            possess_any: options.possess_any,
            give: options.give.clone(),
            sandbox: options.sandbox,
            seen_danger: options.seen_danger,
            autoturn: options.autoturn,
            free_look: options.free_look,
            path_preview: options.path_preview,
        }
    }
}

/// Отладочные флаги ЗАПУСКА, действующие на весь сеанс ([`DebugOptions::session`]).
static SESSION_FLAGS: std::sync::Mutex<Option<DebugOptions>> = std::sync::Mutex::new(None);

impl DebugOptions {
    /// Только поведенческие флаги сеанса из командной строки (`-freelook`, `-sandbox`, `-possess-any`, `-autoturn`, `-path-preview`); поза камеры, слот входа, фаза и `-give` относятся к одной загрузке `-level` и сюда не входят.
    #[must_use]
    pub fn session_flags_of(options: &crate::core::cli::LaunchOptions) -> Self {
        Self {
            possess_any: options.possess_any,
            sandbox: options.sandbox,
            autoturn: options.autoturn,
            free_look: options.free_look,
            path_preview: options.path_preview,
            ..Self::default()
        }
    }

    /// Запоминает флаги сеанса: запуск зовёт один раз. Новая игра и загрузка из главного меню, загрузка из игрового меню и переход на другую карту берут их через [`Self::session`] — иначе флаги окна запуска `kdrport-options` действовали бы только при `-level`/`-load`.
    pub fn set_session(options: &crate::core::cli::LaunchOptions) {
        *SESSION_FLAGS.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Self::session_flags_of(options));
    }

    /// Флаги сеанса ([`Self::set_session`]); запуск их не задавал (тесты, стенд) — «ничего не переопределено».
    #[must_use]
    pub fn session() -> Self {
        SESSION_FLAGS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_default()
    }
}

/// Приёмник прогресса загрузки: `(фаза, доля ВНУТРИ фазы)`. Доля, а не готовая позиция полосы: позицию считает `LoadProgressRanges::position` по диапазону фазы — там же, где живёт шипнутый баг «эффекты берут диапазон кэша»; загрузчик про числа `loadprogress.txt` не знает и знать не должен.
pub type LoadProgressSink<'a> = &'a mut dyn FnMut(ProgressTick);

/// Один тик загрузочной полосы: первая половина идёт фазами загрузчика ([`LoadStage`], диапазоны из `Scripts/loadprogress.txt`), вторая — шагами свежего уровня ([`LogicStage`], диапазон `[0.5, 1.0]` константой в коде, {ДИЗ 0x50C595}).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProgressTick {
    /// Первая половина: `entrant_load_stage` — фаза и доля внутри неё.
    Stage(LoadStage, f32),
    /// Вторая половина: шаг пути свежего уровня и ЛОКАЛЬНАЯ доля `0..1` (экран remap'ит её через [`super::load_progress::logic_position`](crate::level::load_progress::logic_position)).
    Logic(LogicStage, f32),
}

/// Умолчание для вызывающих, которым экран загрузки не нужен (тесты, корпус, оракл).
pub(in crate::level::scene) fn ignore_load_progress(_tick: ProgressTick) {}

/// Объявляет начало фазы загрузки: ОДНА запись в [`LevelTrace`] плюс толчок полосы на её левый край. ≙ плита `sub_41EF70`, ставящая диапазон фазы вызовом `sub_40F1A0` ПЕРЕД работой шага. Трасса и полоса — два РАЗНЫХ канала: [`LevelTrace::stage`] отвергает повторную стадию ([`LevelTraceError::DuplicateStage`]) — трасса оракловый артефакт, отвечает на «в каком порядке загрузчик прошёл восемь фаз» и сверяется с захватом оригинала, а полоса обязана двигаться ВНУТРИ фазы, получая несколько долей на одну фазу. В один вызов их не смешать: `stage()` на каждую долю уронил бы трассу на второй же; ослабление `stage()` до «повтор разрешён» лишило бы трассу способности ловить настоящий дефект (фазу, эмитированную дважды) ради рисовалки. Поэтому [`LevelTrace`] пишется РОВНО раз на фазу здесь, а коллбэк полосы — канал без ограничений на число вызовов; первый его вызов на фазе всегда `f = 0.0`, то есть полоса встаёт на `from` этой фазы.
pub(in crate::level::scene) fn enter_load_stage(
    load_trace: &mut LevelTrace,
    progress: LoadProgressSink<'_>,
    stage: LoadStage,
) -> Result<(), GameLoadError> {
    load_trace
        .stage(stage.str_res_key())
        .map_err(GameLoadError::Trace)?;
    progress(ProgressTick::Stage(stage, 0.0));
    Ok(())
}

#[cfg(test)]
mod session_flag_tests {
    use super::*;
    use crate::core::cli::LaunchOptions;

    fn parse(args: &[&str]) -> LaunchOptions {
        LaunchOptions::from_args(args.iter().map(|s| (*s).to_owned()))
    }

    /// Пять поведенческих флагов окна запуска доезжают до новой игры/загрузки; то, что относится к одной загрузке `-level`, — нет.
    #[test]
    fn session_flags_carry_the_five_launcher_flags_and_nothing_else() {
        let flags = DebugOptions::session_flags_of(&parse(&[
            "-freelook",
            "-sandbox",
            "-possess-any",
            "-autoturn",
            "-path-preview",
            "-pose",
            "1,2,3,4,5",
            "-entry",
            "2",
            "-phase",
            "3",
            "-give",
            "mag31",
            "-seedanger",
            "7",
        ]));
        assert_eq!(
            flags,
            DebugOptions {
                possess_any: true,
                sandbox: true,
                autoturn: true,
                free_look: true,
                path_preview: true,
                ..DebugOptions::default()
            }
        );
        assert_eq!(
            DebugOptions::session_flags_of(&parse(&["-nointro"])),
            DebugOptions::default()
        );
    }
}
