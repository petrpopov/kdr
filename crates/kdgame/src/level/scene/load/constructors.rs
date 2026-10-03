//! Загрузка уровня: конструкторы `GameScene` и главный конструктор `load_from_bytes_with_trace_and_phase_and_incoming`.

use super::fresh_scene::SceneParts;
use super::stages::{CacheStage, DocumentStage, LoadStages, LoadSummary, PopulationParts};
use crate::level::assets::LevelAssets;
use crate::level::scene::*;

impl GameScene {
    /// Читает и проверяет стартовый уровень, выбранный данными, без запасной карты-выдумки.
    pub fn start_level(assets: &Assets) -> Result<String, AssetError> {
        assets.start_level()
    }

    /// Загружает документ уровня и подготовку к рендеру без wgpu-устройства; население — как без `-phase` ([`Self::load_with_phase`]).
    pub fn load(assets: Rc<Assets>, level_name: &str) -> Result<Self, GameLoadError> {
        Self::load_with_phase(assets, level_name, None)
    }

    /// [`Self::load`] плюс фаза кампании для населения (`crate::core::cli::LaunchOptions::phase`); `None` — фаза `0` ([`load_population`]).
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

    /// CPU-данные сцены из переданных байтов уровня: шейдеры и текстуры по-прежнему через `assets` (корпусные вызовы проверяют конкретный смонтированный файл без повторного чтения). Население — как без `-phase`.
    pub fn load_from_bytes(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_phase(assets, level_name, level_bytes, None)
    }

    /// [`Self::load_from_bytes`] плюс переопределение фазы ([`Self::load_with_phase`]).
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

    /// CPU-данные сцены, с записью фаз прогресса оригинала в точках, которых достигает загрузчик (отложенные секции завершаются сразу). Население — как без `-phase`.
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

    /// [`Self::load_from_bytes_with_trace`] плюс фаза единственного прохода спавна [`load_population`] — `dword_70FD68` оригинала; `None` — фаза `0`, которую `sub_54DD60` пишет в глобал при входе в новый эпизод.
    /// Отряд сюда не приносится: [`World::squad`] формируется из спавн-таблицы ЭТОГО уровня; [`Incoming`] строит только [`Self::go_through_exit`] через приватный [`Self::load_from_bytes_with_trace_and_phase_and_incoming`].
    /// Своих настроек не несёт (в отличие от [`Self::load_debug`], входа живой игры): поля, зависящие от реестра, разрешаются по [`SystemConfig::default`] (зарегистрированные дефолты `sub_4908A0`, как свежая установка без `system.cfg`).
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
            &SystemConfig::default(),
            &mut ignore_load_progress,
        )
    }

    /// Читает байты `level_name` из `assets` и грузит как назначение настоящего перехода (`Self::go_through_exit`, ветка `ExitOutcome::Arrives`): единственный вызывающий, строящий [`Incoming`], а значит единственный путь,
    /// где [`World::squad`] переезжает без изменений. `system_config` — всегда [`LevelData::system_config`] СТАРОЙ сцены: переход посреди сессии использует настройки, с которыми она стартовала, а не перечитывает `system.cfg`.
    /// `progress` — приёмник загрузочной полосы; на этом пути он живой: `on_event` отдаёт [`Self::go_through_exit`] свой `SceneCtx::present`, тот заворачивает вызов в [`crate::shell::loading_screen::with_loading_screen`], переход показывает тот же экран, что запуск.
    pub(in crate::level::scene) fn load_arriving(
        assets: Rc<Assets>,
        level_name: &str,
        incoming: Incoming,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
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
            // Уровень, в который вошли через выход, `-give` не несёт: флаг — инструмент времени загрузки, не состояние кампании.
            None,
            system_config,
            progress,
        )
    }

    /// Настоящее тело [`Self::load_from_bytes_with_trace_and_phase`] плюс перенос отряда (остальные
    /// загрузчики — `None`; `Some` только [`Self::load_arriving`]); `give` — `None` кроме
    /// [`Self::load_debug`] ([`DebugOptions::give`]). `system_config` — настройки, по которым
    /// загрузка разрешает поля, зависящие от реестра (лайтмапы, скрытое движение, `anispeed`,
    /// `game.type`, `game.environment`, скорость камеры, флаги меток); передаётся вызывающим: игра
    /// читает `system.cfg` один раз ([`LevelData::system_config`], `crate::shell::app::run`), у
    /// тестов — [`SystemConfig::default`] (`sub_4908A0`). `progress` — загрузочная полоса
    /// ([`LoadProgressSink`], числа `Scripts/loadprogress.txt` — [`super::load_progress`]).
    /// # ⚠️ Порядок эмиссий НЕ совпадает с порядком оригинала
    /// Оригинал (`sub_41EF70`, [`super::trace::LEVEL_LOAD_STAGES`]): `level → geom → pass → obj →
    /// lght → eff → sound → end`; порт: `level → geom → obj → lght → end → eff → pass → sound`
    /// (`.grid` читается ПОСЛЕ эффектов, `assemble_static_level` идёт сразу за лайтмапом). Фазы
    /// посажены на шаги по смыслу; перестановка загрузчика ради отчёта была бы правкой поведения.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::level::scene) fn load_from_bytes_with_trace_and_phase_and_incoming(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
        phase: Option<u32>,
        incoming: Option<Incoming>,
        give: Option<&str>,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> Result<Self, GameLoadError> {
        load_trace
            .level_enter(level_name)
            .map_err(GameLoadError::Trace)?;
        let mut load = LoadStages {
            assets: &assets,
            level_name,
            system_config,
            incoming: incoming.as_ref(),
            give,
            phase,
            load_trace,
            progress,
            diagnostics: BTreeSet::new(),
        };
        let DocumentStage {
            document,
            shader,
            geometry_source,
            pieces,
            bounds,
        } = load.load_document_stage(level_bytes)?;
        // `system.video.lightmaps` (default 1, sub_4908A0) гейтит атлас как у оригинала; выключен или карта без атласа — конвейер только с базой. `system_config` — параметр, не чтение с диска.
        let video_config = system_config.video();
        let lightmaps_enabled = video_config.lightmaps;
        // ≙ `sub_50DC20`: слово галочек, из которого строится маска хода компьютера, читается из реестра настроек; все десять по умолчанию `1`.
        let hidden_movement_checkboxes = hidden_movement::checkboxes(|key| system_config.flag(key));
        // ≙ `game.world.anispeed` (`0x441FE4`, ctor каждого `Person`/`Vehicle`): читается ОДИН раз и отдаётся обеим половинам (`GameScene::anispeed`).
        let anispeed = system_config.float("game.anispeed");
        let (lightmap, lightmap_summary) =
            load.load_lightmap_stage(&document, lightmaps_enabled)?;
        let CacheStage {
            assembly,
            anim_parts,
            object_draws,
            anim_skip_draws,
            door_vision,
        } = load.build_cache_stage(&document, pieces, bounds, &shader, lightmap)?;
        let (assembly, halo_summary, particle_summary) =
            load.load_effects_stage(&document, assembly, &video_config)?;
        let pass = load.build_pass_stage(&document)?;
        let mut parts = PopulationParts::degraded();
        // Общий список сущностей уровня; пуст без сетки (тел нет). Он единственный хозяин тел — нагрузка записи есть тело ([`Body`]).
        // АРЕНДОВАН у держателя ([`super::entities`]: протокол и `[ДИЗ 0x516550]` там): на переходе аренда возвращает реестр уходящей карты с телами отряда и их номерами, на чистом запуске — новый пустой.
        // Сносы захода — ниже, перед расстановкой ([`level_enter_sweep`]).
        let mut entities: registry::Registry<Body> = crate::level::scene::entities::lease();
        let sounds = load.load_sound_stage(&document)?;
        let entry = load.resolve_campaign_phase();
        // ОДИН генератор на весь запуск, как два слова в `.data` оригинала: на первой карте — здесь
        // (целочисленный поток от часов, вещественный от единицы, `Lehmer::at_process_start`,
        // `crate::logic::rng`), дальше едет с отрядом и камерой (`Incoming::rng`). ⛔ Зерно из хеша
        // ИМЕНИ УРОВНЯ (`level_population_seed`) — выдумка порта: одна раскладка каждый запуск (оба
        // бронеавтобуса вступления `h_house` в одном углу зоны); у движка клетку выбирает поток,
        // посеянный `time64(NULL)`.
        let mut engine_rng = incoming
            .as_ref()
            .and_then(|value| value.rng)
            .unwrap_or_else(Lehmer::at_wall_clock);
        let living_at_spawn_start =
            load.begin_level_bookkeeping(&mut entities, pass.grid.is_some(), entry);
        let mut assembly = load.populate_stage(
            pass.grid.as_ref(),
            &mut entities,
            &mut engine_rng,
            entry,
            living_at_spawn_start,
            assembly,
            &video_config,
            &mut parts,
        )?;
        load.report_load_summary(
            &document,
            &mut assembly,
            LoadSummary {
                geometry_source,
                lightmap_summary,
                halo_summary,
                particle_summary,
                character_summary: parts.character_summary.clone(),
                shadow_summary: parts.shadow_summary.clone(),
            },
        );
        let camera = load.build_camera_and_traces(&assembly.prepared, &anim_skip_draws)?;
        let interface = load.load_interface_stage(&entities);
        let load_trace = load.load_trace.clone();
        let mut scene = Self::from_parts(SceneParts {
            assets,
            level_name,
            system_config,
            phase,
            incoming: incoming.as_ref(),
            load_trace,
            document: &document,
            video_config,
            hidden_movement_checkboxes,
            anispeed,
            prepared: assembly.prepared,
            anim_parts,
            object_draws,
            door_vision,
            pass,
            parts,
            sounds,
            camera,
            interface,
            entities,
            engine_rng,
        });
        scene.enter_level();
        Ok(scene)
    }

    /// Хвост загрузки: события входа в уровень в порядке оригинала (ростер, память разрушений, кампания, боевой режим, выделение, стойки, очки хода, музыка, звуки карты).
    fn enter_level(&mut self) {
        // Sentinel-кадр драйвера: `current == 7` стартует ход слота 0 и никого не тикает (`crate::logic::turn_ring`). У оригинала это первый кадр после входа; здесь прокачивается один раз при загрузке, чтобы очки хода были восстановлены до любого чтения, дальше — `GpuScene::tick`.
        // Ростер печатается один раз до любого хода: иначе живой лог называет тела индексами и не говорит, кто это и откуда стартовал.
        self.log_population_roster();
        // Разрушенное в прошлый заход восстанавливается ДО первого хода — флаги/меши/рёбра/мемо, чтобы расстановка и первая команда PassField не видели воскресшую мебель (класс `sub_436BF0` оригинала применяет секции `levels.dat` при входе).
        self.restore_destroyed_objects();
        // Контракт §4: `alignment.txt` только что разобран `load_population` с нуля; каждый `alignment(a,b,rel)`, который кампания ставила на прежних картах, возвращается поверх по порядку записи. Выше всех потребителей таблицы — пересчёт боевого режима ниже спрашивает, кто чей враг.
        self.replay_alignment_overrides();
        // Кампания узнаёт, какой это уровень и кто в отряде — этого ждёт `context(h_house,0) & hero(player)`. Выше `pump_turn_ring`: тот гонит sentinel-кадр драйвера, начинающий первый ход игрока и шлющий первый `on_start_turn` кампании.
        // Сигнал — импульс: триггер `context(X) & on_start_turn : …` видит этот первый ход, только если контекст уже объявлен; ниже насоса каждый такой триггер молча терял бы первый ход на каждом уровне.
        self.announce_level_to_campaign();
        // Порядок `sub_5C2A50` — причина существования `sub_5C3AC0`: логика игры сбрасывается ТИХО (`sub_5C2970` → `sub_5C3AC0`, без выдачи ОД и событий), затем уровень строится и громкий пересчёт (`sub_5C3D60(1)`) идёт поверх.
        // Здесь это `resync_combat_mode_silently`, затем `refresh_combat_mode` из `pump_turn_ring`: без тихого ctor-овский `combat_mode: true` читался бы как ИЗМЕНЕНИЕ на уровне с недружественным населением (`command`, `factory`, `suburbia`), и порт выдал бы полный ход ОД на входе.
        self.resync_combat_mode_silently();
        self.pump_turn_ring();
        self.select_on_level_entry();
        // Узел 1 из шести: `[ДИЗ 0x50C87C]` — ПОСЛЕДНИЙ содержательный шаг загрузки, прямо перед
        // полосой 100 % (порядок тот же):
        // ```text
        // 0x50c87c  call 0x510000    ; боевая стойка всем людям сторон 2 и 4
        // 0x50c881  call 0x50dbc0    ; очки хода всем записям
        // 0x50c886  push 0 / push 3 / call 0x50f780   ; событие 3 каждой записи
        // 0x50c8b6  mov dword [esp], 0x3f800000       ; полоса = 100 %
        // ```
        self.recompute_alert_stances();
        self.refill_every_bodys_move_points();
        self.broadcast_level_loaded();
        // Тема карты стартует в момент входа (`sub_50E370`, событие 1) — после расстановки и пересчёта боевого режима, рядом с активацией источников звука карты.
        self.start_level_music();
        // ≙ шаг 4 «Старта уровня» `sub_402990`: слот 8 мира → `PoLGameLevel` слот 4 = `sub_420A50`. Стоит ПОСЛЕ всей загрузки: активация тратит жребии общего `rand()` (выбор имени зацикленному, разброс старта каждому), до неё их тратит расстановка; смена порядка сдвинула бы расстановку.
        self.activate_level_sounds();
    }
}
