use crate::level::scene::*;

/// Общее изменяемое ядро: реестр сущностей, отряд, сетка, генератор, часы, выбор, боевой режим, готовый уровень и GPU.
pub(in crate::level::scene) struct World {
    pub(in crate::level::scene) prepared: PreparedLevel,
    pub(in crate::level::scene) gpu: Option<GpuLevel>,
    /// Сколько раз уровень собирался на видеокарте ЦЕЛИКОМ (`GpuLevel::create`: шейдеры, все текстуры, вся геометрия). Только счётчик для замера: пересборка после `spawnz`/`disappear` обязана обходиться без полной сборки.
    pub(in crate::level::scene) gpu_full_builds: u64,
    /// Уровень, снятый с показа [`Self::invalidate_gpu`]: следующий кадр пересобирает из него ([`GpuLevel::rebuild`]) только то, что изменилось в [`Self::prepared`], а не собирает всё заново.
    pub(in crate::level::scene) gpu_spare: Option<GpuLevel>,
    pub(in crate::level::scene) gpu_error: Option<String>,
    /// Какие этажи рисуются (переключение `KeyF`); по умолчанию все.
    pub(in crate::level::scene) floor_visibility: FloorVisibility,
    /// Часы анимации уровня, секунды (`dword_70D960`, монотонный накопитель). `tick` двигает реальным временем,
    /// [`GameScene::set_clock_seconds`] фиксирует для тестов.
    pub(in crate::level::scene) clock_seconds: f32,
    /// `system.video.gamma` (уже ограничена) — показатель тоновой кривой финального прохода; `set_gamma` переопределяет.
    pub(in crate::level::scene) gamma: f32,
    /// Защёлка зазора «разговор → окно реплики»: у оригинала `SayAct` модален (`sub_550FB0`/`sub_4AF750`), второго `on_talk` не бывает.
    /// Порт качает акты кадрами, и в зазоре проваливался второй Use-клик. Ставится в [`GameScene::finish_use_approach`],
    /// снимается в [`GameScene::pump_campaign`] на пустой очереди; чужие акты (катсцены) ввод не запирают.
    pub(in crate::level::scene) talk_hold: bool,
    /// Игровой момент, до которого игрок занят использованием двери: дедлайн `UseActivity` ({ДИЗ `sub_5BB470`: пока `deadline > game_time` активность жива, форма игрока не тикает}); `0.0` — не занят.
    pub(in crate::level::scene) use_busy_until: f32,
    /// YOLO «извлечение имплантов»: накопленное вне боя время до следующей ступени штрафа ([`crate::logic::implant_fade::PEACE_STEP_SECONDS`]).
    pub(in crate::level::scene) implant_peace_clock: f32,
    /// `.grid` уровня, разобранный один раз при загрузке (для `-entry N`); `None` — файла нет или не разобрался (причина в `grid_diagnostic`).
    pub(in crate::level::scene) grid: Option<Grid>,
    /// [`Self::grid`] в запечатанном виде ([`SealedGrid::seal`]); печать один раз, потому что клон ~390 КБ на `h_house` недёшев.
    pub(in crate::level::scene) sealed_grid: Option<SealedGrid>,
    /// Отряд игрока (`crate::logic::squad`): из строк `team == "player"` спавн-таблицы этого уровня,
    /// а если загрузка принесла отряд с собой — тот же [`Squad`] без изменений.
    pub(in crate::level::scene) squad: Squad,
    /// Общий список сущностей: всё живое на карте, адресуется НОМЕРОМ СЛОТА. `{ДИЗ 0x516550}` —
    /// статический массив на 256 слотов (`0x70F648`) до конца процесса, индекс = номер сущности;
    /// `{ДИЗ 0x516E90..0x516F38}` `mov [ecx+4], eax` кладёт номер в сущность, нагрузка записи
    /// (`[ДИЗ 0x516F38: mov [edx+eax*4], ecx]`) — [`Body`]; доступ — `body`, `body_mut`,
    /// `try_body`, `try_body_mut`, `bodies`. Реестр `crate::level::entities` — держатель на запуск
    /// (аренда: конструктор берёт, уход сдаёт, `Drop` возвращает); смену карты переживает команда
    /// `0x04`, чужих сносят [`level_enter_sweep`] и стирка новой игры. Пишут три места, как у
    /// оригинала: [`load_population`] (`sub_549BC0`), [`GameScene::script_spawn`] (слот 12
    /// `sub_54B490`), `ScriptWorld::disappear` (`PoL::DisappearAct`, `sub_5C6960` → `sub_51F590`).
    pub(in crate::level::scene) entities: registry::Registry<Body>,
    /// Сцена сдала реестр держателю (`crate::level::entities::stow`) и ждёт приёмника: [`Self::entities`] пока пустая заглушка.
    /// Флаг не даёт `Drop` вернуть заглушку поверх чужого реестра; в живой игре окно не читается (бойцы сняты до сдачи).
    pub(in crate::level::scene) entities_lent_out: bool,
    /// Выбранное тело (номер сущности) — аналог единственного поля выбора `GameForm` оригинала (цель `sub_56B0E0`).
    /// Выбор не пуст с самого начала: слот 11 `UsualSpawner` выбирает бойца при расстановке ([`GameScene::select_on_level_entry`]).
    pub(in crate::level::scene) selected: Option<usize>,
    /// YOLO «группа отряда»: выделенные группой бойцы в порядке панели ([`GameScene::squad_panel_order`]). Пусто — группы нет. Пока не пусто, [`Self::selected`] — `None`: нижняя панель, выстрел и инвентарь без выбранного недоступны сами.
    pub(in crate::level::scene) group: Vec<usize>,
    /// Активный предмет выбранного тела, каким его видел прошлый кадр (номер тела, подпись): от него строка лога «активный предмет: …» на КАЖДОЙ смене — выбор, расход, перекладка. Только диагностика.
    pub(in crate::level::scene) active_item_seen: Option<(usize, String)>,
    /// Сделан ли уже начальный ход камеры уровня.
    /// ПСК: у оригинала нет стартовой позы, лишь `LookAt(squad, 0.2)` после расстановки отряда (исключено: `left`/`top` в `levels.txt` — нули на всех 39 уровнях,
    /// `Scripts/camera.txt`, `sub_4B0FD0`, `sub_4C5540` — `SetCamera` зовёт только сплайновая камера); порт делает это ровно один раз.
    pub(in crate::level::scene) squad_introduced: bool,
    /// `Scripts/Logic/alignment.txt`: кто чей враг, по ПОДКОМАНДЕ ([`PopulationPlacement::subteam`](crate::logic::placement::PopulationPlacement::subteam)); по нему ИИ ищет цель.
    /// Пусто, если файл не загрузился: все тела нейтральны.
    pub(in crate::level::scene) alignment: alignment::Alignment,
    /// ≙ `game.anispeed`: множитель воспроизведения, прочитанный из реестра настроек при загрузке (вместо [`crate::model::pose::DEFAULT_ANISPEED`]).
    /// В `kdgame.exe` это не состояние сцены: ctor каждого `Person`/`Vehicle` перечитывает ключ (`0x441FE4`, `0x4423B0`) в `dword_70C378`/`dword_6F1EAC` — одно число на уровень.
    /// Оно должно дойти до ОБЕИХ половин: рендер масштабирует время клипа (`crate::level::skin_pass::SkinPass::set_anispeed`, из [`GameScene::render`]),
    /// логика делит на него корневое движение ([`crate::logic::movement::walking_speed`], [`crate::logic::movement::step_turn`], [`GameScene::anim_seconds`]); иначе ноги не совпадут с ходом.
    /// `1.5` на стоковой установке; `3.0` после первого сохранения `Options.exe`.
    pub(in crate::level::scene) anispeed: f32,
    /// ≙ `game.animaquality` (`Person+592`, ctor `sub_441F00`): разброс `dt` поворота на месте ([`crate::logic::anim_jitter`]); качество читается при создании сцены, как у ctor `Person`.
    pub(in crate::level::scene) anim_jitter: crate::logic::anim_jitter::AnimJitter,
    /// Собственный генератор сцены: оригинал держит два глобальных состояния и тянет из них каждое боевое решение.
    /// Сидится от имени уровня, как генератор населения (воспроизводимость). ПСК: чем сидит оригинал — не выяснено (`0x510BE0`), выбор порта собственный.
    pub(in crate::level::scene) rng: Lehmer,
    /// Боевой режим: живое значение и закрепление (тест или съёмка).
    pub(in crate::level::scene) combat: CombatMode,
    /// Липкий режим ВЗЛОМА: бит 2 `GameForm+40`, переключается `sub_56B700` (`*(this+10) ^= 4`) клавишей `H`, сбрасывается `HackCursorMgr::onClick` (`sub_568FB0`): одно нажатие = одна попытка.
    /// Пока поднят, [`crate::logic::cursor_manager::adviser`] отвечает `hack` над чем угодно: бит проверяется ДО цепочки `sub_56ED30`.
    pub(in crate::level::scene) hack_mode: bool,
    /// Экипажи исчезнувших носителей, ждущие нового корпуса того же скриптового переезда (`disappear`+`spawnz` одним актом) — [`RespawnCrew`].
    /// [`GameScene::pump_campaign`] чистит их видимым выбросом, если корпус не пришёл.
    pub(in crate::level::scene) respawn_crew: Vec<RespawnCrew>,
    /// Тела, которые поставил последний `spawnz`, и его `sys_id`. Глаголы сцен 1.8
    /// (`kdr_place`/`kdr_surround`/`kdr_face`, `crate::logic::pol::act_port`) ведут ТЕ тела, что
    /// сцена `game.exe` создала сама (`sub_5AE1C0(name, 1)`), а не одноимённые тела карты.
    pub(in crate::level::scene) last_spawnz: (String, Vec<usize>),
    /// Отложенные сценарные смерти (`die(X)`/`kill(A,B)`): акт идёт внутри `runtime::with`, а гибель рассылает оповещение через тот же `with` (реентрантно нельзя),
    /// поэтому заявка кладётся сюда и выполняется в [`GameScene::pump_campaign`] после прогона очереди.
    pub(in crate::level::scene) script_kill_queue: Vec<(String, Option<String>)>,
    /// Спавны и уничтожения тел от скриптовых актов (`spawnz`, `disappear`) для задач `eliminate`: акт идёт внутри `runtime::with`, словарь задач живёт там же,
    /// поэтому события копятся здесь в порядке появления и уходят в кампанию в [`GameScene::pump_campaign`] после прогона очереди ([`GameScene::flush_script_eliminate_events`]).
    pub(in crate::level::scene) script_eliminate_queue: Vec<EliminateEvent>,
}

/// Событие словаря TaskDatabase для `eliminate` ≙ спавн (`62CEA0`) и деструкция (сигнал 14, `62CC60`) сущности.
#[derive(Debug, Clone)]
pub(in crate::level::scene) enum EliminateEvent {
    /// Тело НЕигрока со своей группой появилось на уровне.
    Spawn {
        entity: usize,
        name: String,
        group: String,
    },
    /// Тело снято с уровня по-настоящему (`disappear`: `sub_5C6960` → `sub_51F590`, удаляющий деструктор).
    Destroy { entity: usize, name: String },
    /// Тело перешло на сторону игрока (`sub_5287F0` → `sub_54B1B0(3, {тело, 1})` → `sub_5C2250` → событие 9 словаря задач): наблюдатель `sub_62CC60` подписан на 9 так же, как на 14, и снимает запись; заново тело добавил бы `sub_62CEA0`, но сторону 4 он отсекает.
    JoinedPlayer { entity: usize, name: String },
}

impl World {
    /// Снимок уровня [`Self::prepared`] изменился (спавн, снятие, посадка, разрушение): следующий кадр пересобирает уровень на видеокарте. Собранный уровень не выбрасывается, а уходит в [`Self::gpu_spare`] — пересборка заберёт из него всё, что не изменилось.
    pub(in crate::level::scene) fn invalidate_gpu(&mut self) {
        if let Some(gpu) = self.gpu.take() {
            self.gpu_spare = Some(gpu);
        }
    }

    /// [`Self::invalidate_gpu`], после которого население строится заново даже при том же слепке тел: сцена поменяла то, что телам сообщается только разовыми пушами (загрузка сейва, шов тестов), и пересборка обязана повторить их все.
    pub(in crate::level::scene) fn invalidate_gpu_population(&mut self) {
        self.invalidate_gpu();
        if let Some(spare) = self.gpu_spare.as_mut() {
            spare.mark_population_stale();
        }
    }
}
