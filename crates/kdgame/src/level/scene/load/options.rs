//! Загрузка уровня: ошибки, входные данные захода (`Incoming`), отладочные опции, отчёт о ходе загрузки.

use crate::level::scene::*;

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
    /// Куски сейва не сошлись со свежесобранным реестром кампании
    /// (поиндексные длины, [`crate::logic::pol::saves::PolSaveError`]) — ≙ класс
    /// `Wrong save version`: сейв от другой кампании молча смешивать нельзя (проект §3.5).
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

/// What a load inherits from the level the player just LEFT, instead of starting the destination
/// from nothing.
///
/// `squad` is the party carried in, instead of [`Squad::form`]ing a fresh one out of this level's
/// own spawn table (see [`GameScene::squad`]'s own doc for how the two cases are told apart).
/// `landing_point` is the destination's own crossing-point slot the squad should
/// appear on ([`crate::logic::transitions::Crossing::point`]); `None` when the crossing declares no
/// arrival point at all (`transitions::arrival` returning `None` for the shipped one-way stubs) --
/// [`squad::land`]'s own whole-grid-centroid fallback applies then, rather than losing the squad
/// over an unresolvable landing spot.
///
/// **L7-б (владелец, 2026-08-20: «камеру между картами держать общей, как в оригинале»).**
/// `camera_pose` — поза, в которой камера осталась на ПРЕДЫДУЩЕЙ карте. У оригинала камеры «на
/// карту» не существует вовсе: это объект `GraphPipe+60`, собираемый ОДИН раз за запуск игры в
/// конструкторе `Shell` (`sub_4AE070` → `sub_4ADEF0` → `sub_495870` → `sub_493670`), и в стартовую
/// позу (`sub_4B0FD0`: глаз `(0,0,0)`, взгляд `+X` и 45° вниз) он садится только там же, в
/// конструкторе — у `sub_4B0FD0` ровно два вызывающих, и оба конструкторы, ни один не связан с
/// загрузкой уровня.
///
/// Это НЕ косметика: сторону, с которой камера встанет на новой карте, выбирает поиск `sub_4939E0`,
/// а он берёт азимут из `цель − ГЛАЗ`. Пока порт заводил каждой карте свою камеру, «глазом» на
/// второй карте было начало координат — то есть сторона получалась порта, а не оригинала.
///
/// Орбитная дистанция сюда не входит намеренно: заход на уровень кончается наведением на бойца
/// (`sub_494300` ставит глаз ровно в `11` от цели), и она всё равно переустанавливается.
pub(in crate::level::scene) struct Incoming {
    pub(in crate::level::scene) squad: Squad,
    /// **`R8`: поля «везём тела» больше НЕТ, и это не упрощение, а следствие устройства.**
    ///
    /// `[ДИЗ 0x5107C0]` `UsualLevelEnter` НЕ пересоздаёт отряд. Реестр сущностей у оригинала —
    /// статический массив на 256 слотов, один на весь запуск; заход на карту сносит из него
    /// чужих двумя проходами (`sub_50B960(0x700, ~4, 0x3B0000)` — все, кроме стороны `4`, и
    /// `sub_50B960(~0x100, 0xFF, 0x3B0000)` — всё, что не человек, включая технику отряда), а
    /// оставшихся ПЕРЕСТАВЛЯЕТ: обход `sub_5205F0(0x700, 0xFF, 0x3B0000)` подаёт каждого в слот 8
    /// «сесть на точку входа» и слот 11 «развернуться на случайный угол». Тела те же, номера те
    /// же, и терять при переезде нечего по устройству.
    ///
    /// До 2026-08-29 везли только состав ([`crate::logic::squad::SquadMember`]: имя, метка,
    /// СТАРТОВАЯ экипировка из таблицы расстановки, походка, поза), а тело собиралось заново по
    /// `people.txt`: замер владельца и разбор кода — при каждом переходе пропадали ранения, всё
    /// подобранное на карте и будущий опыт. С 2026-08-29 по 2026-09-02 тела ВЕЗЛИСЬ —
    /// `Incoming` нёс их клоны (`carried_bodies`), потому что реестр умирал вместе со сценой.
    /// Задача `R8` вернула реестру жизнь на весь запуск
    /// ([`super::entities`]), и тела перестали быть грузом: они лежат в нём сами, а
    /// [`load_population`] снимает их оттуда по номерам [`crate::logic::squad::SquadMember::body`].
    ///
    /// Пустой список `members` — отряд, не сформировавшийся на прошлой карте; `None` на месте
    /// тела бойца — у него тела не было (тело погибло) — такое место собирается из таблицы этой
    /// карты, как и прежде.
    pub(in crate::level::scene) landing_point: Option<u8>,
    pub(in crate::level::scene) camera_pose: Option<CameraPose>,
    /// Генератор случайных чисел, в состоянии, в котором он остался на ПРЕДЫДУЩЕЙ
    /// карте. У движка он такой же общий, как камера: два слова в `.data` (`0x702B44` и
    /// `0x702B4C`), заведённые один раз при старте процесса таблицей статической инициализации и
    /// не сбрасываемые ничем (`crate::logic::rng`'s module doc). Своего генератора у уровня нет.
    ///
    /// `None` — переход без предыдущей карты (первая загрузка запуска); тогда сцена заводит
    /// генератор сама, [`Lehmer::at_process_start`].
    pub(in crate::level::scene) rng: Option<Lehmer>,
    /// D16 (аудит 10.09, `sub_52BAD0`): кошелёк — состояние КАМПАНИИ, один ленивый
    /// синглтон на весь запуск, а не поле каждой карты. Переезжает через `Incoming`, как
    /// камера/генератор/реестр карт; `None` — первая загрузка запуска, и тогда стартовые
    /// 100 (`dword_703F60`) ставит [`crate::logic::trade::Purse::new`]. Сброс — только
    /// новая игра (`sub_50E530(0)`), не переход карты.
    pub(in crate::level::scene) purse: Option<crate::logic::trade::Purse>,
    /// D17 (аудит 10.09, `sub_50EC10`): справочник знаний — архив запуска, часть
    /// сохранения, а не пустое поле каждой сцены. Переезжает через `Incoming` вместе с
    /// прочитанностью; `None` — первая загрузка. НЕ переносить знания повторной выдачей
    /// исходных наборов: это изменило бы прочитанность и порядок записей.
    pub(in crate::level::scene) handbook: Option<crate::logic::handbook::Handbook>,
    /// Реестр карт с прошлой карты — `(посещённые, «есть новая»)`. Оригинал держит
    /// его ВНЕ уровней (синглтон `0x70FC14`, [`Incoming::rng`]-образно «один на запуск»), у
    /// порта сцена пересобирается — список едет в [`Incoming`], как камера и генератор; само
    /// добавление имени текущего уровня делает конструктор (ветка `sub_52C870`).
    pub(in crate::level::scene) maps: Option<(Vec<String>, bool)>,
}

impl Incoming {
    /// Собрать [`Incoming`] ИЗ СЕЙВА — «вторая точка построения того
    /// же struct» (проект `docs/superpowers/specs/2026-09-20-saves-design.md` §5, строка
    /// «кошелёк/справочник в лоаде»). Всё, что у оригинала переживает лоад как состояние
    /// ЗАПУСКА (кошелёк `52BAD0`, архивы `50EC10`, реестр карт `52B920`, камера
    /// `52B800` — «один объект `GraphPipe+60` на запуск», генератор `0x702B44`), едет
    /// отсюда, а не дефолтится первой загрузкой. Точки высадки нет — камеру наводит
    /// штатный `aim_camera_at_entry`-путь построения.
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

/// Поза камеры ↔ кусок `logic_camera_pool` сейва
/// ([`crate::logic::saves::SaveCameraPose`]); glam без serde-фичи, и не нужно — поза и есть
/// три числа.
pub(in crate::level::scene) fn saved_camera_pose(
    pose: CameraPose,
) -> crate::logic::saves::SaveCameraPose {
    crate::logic::saves::SaveCameraPose {
        position: pose.position.to_array(),
        yaw_radians: pose.yaw_radians,
        pitch_radians: pose.pitch_radians,
    }
}

/// Парная к [`saved_camera_pose`] — восстановление.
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
    /// How many pieces took M2.1's folded single-stage fast path vs. the M2.5 general multipass
    /// path (design doc §3), for the load summary -- not a diagnostic, since neither is a fault.
    pub(in crate::level::scene) folded_count: usize,
    pub(in crate::level::scene) general_multipass_count: usize,
    /// Индексы дроу каждой анимируемой детали — `индекс размещения → (индекс
    /// дроу, локальная матрица куска)`. Индексы считаются ЗДЕСЬ, а не снаружи, потому что
    /// нумерация дроу зависит от деления кусков на legacy/multipass (пакеты legacy идут
    /// первыми) — знать это может только сам сборщик.
    pub(in crate::level::scene) anim_draws: BTreeMap<usize, Vec<(usize, Matrix3)>>,
    /// Индексы дроу КАЖДОГО размещения объектов — `индекс размещения → [индексы
    /// дроу]`, теми же метками, что `anim_draws`, но без требования дорожки. Скрыть
    /// разрушенный объект — значит опустошить геометрию этих дроу.
    pub(in crate::level::scene) object_draws: BTreeMap<usize, Vec<usize>>,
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
    /// this names and why it exists at all (deferred out of M4).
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
    /// `-seedanger N` -- pin the music player's danger input for the session. See
    /// [`crate::core::cli::LaunchOptions::seen_danger`]. Applied post-construction through
    /// [`Self::pin_seen_danger`], the same way `sandbox` is.
    pub seen_danger: Option<i32>,
    /// `-autoturn` -- hand the player's turn straight back to the ring every time it arrives,
    /// so a run with nobody at the keyboard shows the AI sides playing theirs. See
    /// [`crate::core::cli::LaunchOptions::autoturn`].
    pub autoturn: bool,
    /// `-freelook` -- see [`crate::core::cli::LaunchOptions::free_look`]. Off means the mouse can
    /// never grab the camera and `T` is inert.
    pub free_look: bool,
    /// `-path-preview` -- see [`crate::core::cli::LaunchOptions::path_preview`]. Off (the default)
    /// is what the original does: the grey route belongs to the walking body, not to the cursor.
    /// Applied post-construction through [`GameScene::set_path_preview`], the same way
    /// `pose`/`entry`/`possess_any` are.
    pub path_preview: bool,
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
            seen_danger: options.seen_danger,
            autoturn: options.autoturn,
            free_look: options.free_look,
            path_preview: options.path_preview,
        }
    }
}

/// Приёмник прогресса загрузки: `(фаза, доля ВНУТРИ фазы)`.
///
/// Долю, а не готовую позицию полосы: позицию считает
/// [`LoadProgressRanges::position`](super::load_progress::LoadProgressRanges::position) по
/// диапазону фазы — там же, где живёт shipped-баг «эффекты берут диапазон кэша». Загрузчик про
/// числа `loadprogress.txt` не знает вовсе и знать не должен.
pub type LoadProgressSink<'a> = &'a mut dyn FnMut(ProgressTick);

/// Один тик загрузочной полосы: первая половина идёт фазами загрузчика
/// ([`LoadStage`], диапазоны из `Scripts/loadprogress.txt`), вторая — шагами свежего
/// уровня ([`LogicStage`], диапазон `[0.5, 1.0]` константой в коде, [ДИЗ 0x50C595];
/// раскладка — `docs/audit/recon-logic-load-progress.md`, `recon-spawn-progress-bar.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProgressTick {
    /// Первая половина: `entrant_load_stage` -- фаза и доля внутри неё.
    Stage(LoadStage, f32),
    /// Вторая половина: шаг пути свежего уровня и ЛОКАЛЬНАЯ доля `0..1`
    /// (экран remap'ит её через [`super::load_progress::logic_position`]).
    Logic(LogicStage, f32),
}

/// Умолчание для каждого вызывающего, которому экран загрузки не нужен (тесты, корпус, оракл).
pub(in crate::level::scene) fn ignore_load_progress(_tick: ProgressTick) {}

/// Объявляет начало фазы загрузки: ОДНА запись в [`LevelTrace`] плюс толчок полосы на её левый
/// край. ≙ плита `sub_41EF70`, ставящая диапазон фазы вызовом `sub_40F1A0` ПЕРЕД работой шага.
///
/// # Почему трасса и полоса — два РАЗНЫХ канала
///
/// [`LevelTrace::stage`] отвергает повторную стадию ([`LevelTraceError::DuplicateStage`]), и это
/// правильно: трасса — оракловый артефакт, она отвечает на вопрос «в каком порядке загрузчик
/// прошёл восемь фаз» и сверяется с захватом с оригинала. Полоса же обязана уметь двигаться
/// ВНУТРИ фазы, то есть получать несколько долей на одну и ту же фазу.
///
/// Смешать это в один вызов нельзя ни одним из двух способов:
/// * звать `stage()` на каждую долю — уронит трассу на второй же доле;
/// * ослабить `stage()` до «повтор разрешён» — трасса перестанет ловить настоящий дефект
///   (фазу, эмитированную дважды), ради удобства рисовалки.
///
/// Поэтому: [`LevelTrace`] пишется РОВНО один раз на фазу, здесь; коллбэк полосы — отдельный
/// канал без всяких ограничений на число вызовов. Первый его вызов на фазе всегда `f = 0.0`,
/// то есть полоса встаёт на `from` этой фазы.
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
