//! Загрузка уровня: единый вход `GameScene::open` и описание запроса `LoadRequest`.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;

/// Откуда берётся уровень.
#[derive(Clone, Copy)]
pub enum LevelSource<'a> {
    /// Байты читаются из `assets` по имени уровня.
    Name(&'a str),
    /// Байты уже есть у вызывающего (корпусные и трассировочные проверки читают конкретный смонтированный файл), шейдеры и текстуры по-прежнему через `assets`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Bytes { name: &'a str, bytes: &'a [u8] },
    /// Сейв: уровень — [`crate::logic::saves::SaveData::header`]`::level`, отряд, кошелёк, справочник, реестр карт, генератор и камера едут из сейва, куски состояния применяются поверх свежей сборки.
    Save(&'a crate::logic::saves::SaveData),
}

/// Запрос на загрузку уровня: источник и всё, что его уточняет. Незаданное значит «как у простой загрузки»: фаза `0`, пустая трасса, настройки по [`SystemConfig::default`], без полосы и без отладочных переопределений.
pub struct LoadRequest<'a> {
    pub source: LevelSource<'a>,
    /// Фаза расстановки; побеждает [`DebugOptions::phase`].
    pub phase: Option<u32>,
    /// Что загрузка наследует от покинутого уровня. Строит только переход ([`GameScene::go_through_exit`]); для источника [`LevelSource::Save`] его всегда строит сейв.
    pub(in crate::level::scene) incoming: Option<Incoming>,
    /// Отладочные переопределения командной строки; применяются после построения.
    pub debug: Option<&'a DebugOptions>,
    /// Настройки, по которым загрузка разрешает поля, зависящие от реестра.
    pub system_config: std::borrow::Cow<'a, SystemConfig>,
    /// Запись фаз загрузки для проверок; без неё пишется во временную.
    pub trace: Option<&'a mut LevelTrace>,
    /// Приёмник загрузочной полосы.
    pub progress: Option<LoadProgressSink<'a>>,
}

impl<'a> LoadRequest<'a> {
    /// Запрос с настройками по умолчанию.
    pub fn new(source: LevelSource<'a>) -> Self {
        Self {
            source,
            phase: None,
            incoming: None,
            debug: None,
            system_config: std::borrow::Cow::Owned(SystemConfig::default()),
            trace: None,
            progress: None,
        }
    }

    /// Настройки, прочитанные вызывающим один раз за сессию.
    #[must_use]
    pub fn config(mut self, system_config: &'a SystemConfig) -> Self {
        self.system_config = std::borrow::Cow::Borrowed(system_config);
        self
    }

    /// Фаза расстановки.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn phase(mut self, phase: Option<u32>) -> Self {
        self.phase = phase;
        self
    }

    /// Отладочные переопределения.
    #[must_use]
    pub fn debug(mut self, options: &'a DebugOptions) -> Self {
        self.debug = Some(options);
        self
    }

    /// Запись фаз загрузки.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn trace(mut self, trace: &'a mut LevelTrace) -> Self {
        self.trace = Some(trace);
        self
    }

    /// Приёмник загрузочной полосы.
    #[must_use]
    pub fn progress(mut self, progress: LoadProgressSink<'a>) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Наследство от покинутого уровня.
    #[must_use]
    pub(in crate::level::scene) fn incoming(mut self, incoming: Incoming) -> Self {
        self.incoming = Some(incoming);
        self
    }
}

impl GameScene {
    /// Загружает уровень из `request.source` (CPU-данные сцены, без wgpu-устройства) и применяет то, что запрос к нему добавил.
    /// Порядок по источникам несущий. [`LevelSource::Name`]: байты читаются из `assets`, затем построение. [`LevelSource::Bytes`]: сразу построение. [`LevelSource::Save`] — аналог тракта загрузки из меню оригинала: экран-менеджер сносит уровень целиком и строит обычным входом, затем куски перезаписывают состояние. Три шага, порядок несущий:
    /// 1. [`crate::logic::saves::apply`] — независимые от сцены синглтоны (кампания, живое PoL, убитые, память дверей) ДО построения: свежая расстановка обязана пройти вето от восстановленных списков убитых и получить восстановленную память дверей;
    /// 2. обычная постройка уровня с `Incoming` из сейва — тот же struct, что везёт их между картами;
    /// 3. обиды фракций ([`crate::logic::campaign::Campaign::apply_saved_enemy_detector`]) и [`Self::apply_loaded`] — перезапись живых состояний поверх свежей сборки.
    ///
    /// Отладочные переопределения ([`LoadRequest::debug`]) применяются последними, у сейва — тем же кодом, а не копией.
    /// # Errors
    /// [`GameLoadError`] — уровень, его шейдер, трасса, сборка или сейв не сошлись.
    pub fn open(assets: Rc<Assets>, request: LoadRequest<'_>) -> Result<Self, GameLoadError> {
        let LoadRequest {
            source,
            phase,
            incoming,
            debug,
            system_config,
            trace,
            progress,
        } = request;
        let (phase, give) = population_inputs(phase, debug);
        let mut default_progress = ignore_load_progress;
        let progress: LoadProgressSink<'_> = match progress {
            Some(sink) => sink,
            None => &mut default_progress,
        };
        let mut default_trace = LevelTrace::default();
        let load_trace: &mut LevelTrace = match trace {
            Some(trace) => trace,
            None => &mut default_trace,
        };
        let (level_name, level_bytes, incoming): (&str, std::borrow::Cow<'_, [u8]>, _) =
            match source {
                LevelSource::Name(level_name) => {
                    let bytes = assets
                        .level_bytes(level_name)
                        .map_err(GameLoadError::Asset)?;
                    (level_name, std::borrow::Cow::Owned(bytes), incoming)
                }
                LevelSource::Bytes { name, bytes } => {
                    (name, std::borrow::Cow::Borrowed(bytes), incoming)
                }
                LevelSource::Save(save) => {
                    crate::logic::saves::apply(save, &assets).map_err(GameLoadError::Save)?;
                    let level_name = save.header.level.as_str();
                    let bytes = assets
                        .level_bytes(level_name)
                        .map_err(GameLoadError::Asset)?;
                    (
                        level_name,
                        std::borrow::Cow::Owned(bytes),
                        Some(Incoming::from_save(save)),
                    )
                }
            };
        // Сейв с куском тел строит карту из файла, без расстановки (как `sub_50EC10`); сейв без тел
        // (отладочный минимальный) — обычным входом.
        let restore = match source {
            LevelSource::Save(save) => {
                save.entities
                    .as_deref()
                    .map(|bodies| super::population::RestorePlan {
                        bodies,
                        corpses: save.corpses.as_deref().unwrap_or(&[]),
                    })
            }
            LevelSource::Name(_) | LevelSource::Bytes { .. } => None,
        };
        let mut scene = Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            level_name,
            &level_bytes,
            load_trace,
            phase,
            incoming,
            give,
            &system_config,
            progress,
            restore,
        )?;
        // «Помощник»: помощники строятся (и ждущая новая игра применяется) ДО события загрузки; событие идёт ПЕРЕД применением сейва, чтобы состояние из файла перекрыло его (куски `sub_50EC10` читаются после построения уровня).
        crate::logic::helper::ensure(&scene.level.assets);
        crate::logic::helper::event(&crate::logic::helper::HelperEvent::LevelLoaded(
            level_name.to_owned(),
        ));
        if let LevelSource::Save(save) = source {
            // Обиды фракций: построение уровня выше — событие 4 спавнера стёрло рантайм-контейнеры. Хвост лоада оригинала перезаписывает кусок `logic_enemy_detector` ПОВЕРХ этого, и обиды из файла переживают загрузку. Порт применяет куски ДО построения (вето убитых), поэтому на место возвращает только эту половину сразу за построением; кампанию целиком не трогаем, она уже пересчитала эпизод/фазу/выходы из `levels.txt`.
            if let Some(saved) = &save.campaign {
                crate::logic::campaign::with(|live| {
                    live.apply_saved_enemy_detector(&saved.enemy_detector);
                });
            }
            scene.apply_loaded(save);
        }
        if let Some(options) = debug {
            scene.apply_debug_options(level_name, options);
        }
        Ok(scene)
    }

    /// [`Self::open`] в обёртке [`SceneNode`] ([`Self::node_of`]) — для вызывающих без экрана загрузки (тесты, стенды). Игра идёт через `LoadingScene`, который зовёт [`Self::node_of`] сам, чтобы между сборкой и обёрткой поставить удержание экрана загрузки.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn open_node(assets: Rc<Assets>, request: LoadRequest<'_>) -> SceneNode {
        let system_config = request.system_config.clone().into_owned();
        let opened = Self::open(assets.clone(), request);
        Self::node_of(assets, opened, system_config)
    }

    /// Итог сборки уровня → узел сцены — точка, через которую лоад (в том числе из сейва) подключён к экрану загрузки (≙ `sub_50FC80`: «прогрузка тел с полосой» идёт за сборкой уровня). Отказ — диагностический Canvas-экран, не паника (класс «Wrong save version» обязан оставлять процесс живым). Настройки запроса едут в экран ошибки, чтобы его «назад в главное меню» передал ТЕ ЖЕ настройки.
    pub fn node_of(
        assets: Rc<Assets>,
        opened: Result<Self, GameLoadError>,
        system_config: SystemConfig,
    ) -> SceneNode {
        match opened {
            Ok(scene) => SceneNode::Gpu(Box::new(scene)),
            Err(error) => Self::diagnostic_node(assets, error.to_string(), system_config),
        }
    }
}

/// Фаза расстановки и `-give` одной загрузки: фаза единственного прохода спавна — `dword_70FD68` оригинала, `None` — фаза `0`, которую `sub_54DD60` пишет в глобал при входе в новый эпизод; без отладочных опций настроек у запроса нет, и поля, зависящие от реестра, разрешаются по [`SystemConfig::default`] (зарегистрированные дефолты `sub_4908A0`, как свежая установка без `system.cfg`).
fn population_inputs(
    phase: Option<u32>,
    debug: Option<&DebugOptions>,
) -> (Option<u32>, Option<&str>) {
    (
        phase.or_else(|| debug.and_then(|options| options.phase)),
        debug.and_then(|options| options.give.as_deref()),
    )
}
