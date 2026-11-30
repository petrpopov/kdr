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
    /// Какой тесный выход выбран и кто уже подходил к нему при сборе по очереди.
    pub(in crate::level::scene) exit_gathering: Option<(u8, BTreeSet<usize>)>,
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
    /// Поле проходимости, посчитанное выбором точки патруля ([`AiWorld::patrol_draw`](crate::logic::ai::ai_turn::world::AiWorld::patrol_draw)) для следующей за ним ходьбы к ней ([`AiWorld::patrol_walk`](crate::logic::ai::ai_turn::world::AiWorld::patrol_walk)): между вызовами ничто не двигается и не занимает клеток, так что вторая заливка той же волны дала бы то же поле. Ходьба забирает запись всегда (и берёт, только если тело и стартовая клетка те же), так что устаревшей записи не бывает.
    pub(in crate::level::scene) patrol_field: Option<PatrolField>,
    /// Недавние волны проходимости тел ИИ ([`WaveCache`]): `sense` просит волну у каждого тела с целью на КАЖДОМ кадре его хода, а мир между кадрами чаще всего тот же.
    pub(in crate::level::scene) wave_cache: std::sync::Mutex<WaveCache>,
}

/// Ключ волны: всё, от чего она зависит, — тело (его занятость вычищена из карты) и стартовая клетка, габарит, способ маршрута, правки рёбер сетки ([`crate::logic::hex::SealedGrid::revision`]) и занятость мира списком пар «гекс — тело».
#[derive(PartialEq, Eq)]
pub(in crate::level::scene) struct WaveKey {
    pub(in crate::level::scene) body: usize,
    pub(in crate::level::scene) start: usize,
    pub(in crate::level::scene) rings: usize,
    pub(in crate::level::scene) algo: crate::logic::path::PathAlgo,
    pub(in crate::level::scene) revision: u64,
    pub(in crate::level::scene) cells: Vec<(u32, u32)>,
}

/// Последние [`WaveCache::CAPACITY`] целых волн с ключами; вытесняется самая старая. Волна — чистая функция ключа, так что попадание отдаёт то же поле, что дала бы свежая заливка.
#[derive(Default)]
pub(in crate::level::scene) struct WaveCache {
    entries: std::collections::VecDeque<(WaveKey, std::sync::Arc<crate::logic::path::PassField>)>,
    /// Только для замера: попадания и промахи.
    pub(in crate::level::scene) hits: u64,
    pub(in crate::level::scene) misses: u64,
}

impl WaveCache {
    const CAPACITY: usize = 12;

    pub(in crate::level::scene) fn get(
        &mut self,
        key: &WaveKey,
    ) -> Option<std::sync::Arc<crate::logic::path::PassField>> {
        let found = self
            .entries
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, field)| std::sync::Arc::clone(field));
        if found.is_some() {
            self.hits += 1;
        } else {
            self.misses += 1;
        }
        found
    }

    pub(in crate::level::scene) fn insert(
        &mut self,
        key: WaveKey,
        field: std::sync::Arc<crate::logic::path::PassField>,
    ) {
        if self.entries.len() >= Self::CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back((key, field));
    }
}

/// Поле проходимости тела `body` от клетки `start` — см. [`World::patrol_field`].
pub(in crate::level::scene) struct PatrolField {
    pub(in crate::level::scene) body: usize,
    pub(in crate::level::scene) start: usize,
    pub(in crate::level::scene) field: std::sync::Arc<crate::logic::path::PassField>,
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

/// Объекты мира: двери, лифты, анимируемые детали, размещения объектов, выпавшие вещи и трупы.
pub(in crate::level::scene) struct WorldObjects {
    /// Двери уровня и гексы каждой ([`crate::logic::doors`]); все стартуют закрытыми, как в `sub_436100`.
    pub(in crate::level::scene) doors: doors::Doors,
    /// Клетки лифтов ([`crate::logic::doors::LiftCells`]) — третий реестр загрузчика, параллельный дверному; живые фазы — [`Self::lifts`].
    pub(in crate::level::scene) lift_cells: doors::LiftCells,
    /// Живые фазы лифтов: та же арифметика, что у дверей ([`crate::logic::doors::Door`]), но рёбра пишет правило ВЫСОТ ([`crate::logic::doors::write_lift_edges`]).
    /// Читает [`GameScene::use_lift`], визуальную половину двигает [`GameScene::door_part_pushes`].
    pub(in crate::level::scene) lifts: BTreeMap<String, doors::Door>,
    /// Пассажиры едущего лифта: тела, стоявшие на клетках платформы в момент юза.
    /// Их Z каждый кадр следует за фазой платформы ([`GameScene::carry_lift_riders`]). У оригинала переносит сама высота клетки
    /// (`sub_437A10` меняет высоты клеток платформы); порт хранит мировую позицию тела, поэтому дельту ведёт отдельная запись на время движения.
    pub(in crate::level::scene) lift_riders: Vec<LiftRide>,
    /// Детали уровня с непустой дорожкой ключей — визуальная половина дверей (логическая — [`Self::doors`]).
    /// [`GameScene::door_part_pushes`] выбирает дорожку на `фаза × длительность` и кладёт матрицу в рендер (`GpuScene::set_draw_model_override`) ≙ `DynObject+2380`, который оригинал пишет `sub_4282E0`.
    pub(in crate::level::scene) anim_parts: Box<[AnimatedPart]>,
    /// Свойства поведения размещений `.mllev`; открывающейся двери нужны её слоты `sounds=` ([`crate::logic::objects::LevelObject::sounds`]).
    pub(in crate::level::scene) level: objects::LevelObjects,
    /// Индексы дроу каждого размещения объектов (`индекс в document.object_placements` → дроу), для ВСЕХ размещений ([`StaticAssembly::object_draws`]).
    /// Скрыть разрушенный объект — опустошить геометрию его дроу в [`World::prepared`] ([`Debris`], [`World::gpu`]).
    pub(in crate::level::scene) object_draws: BTreeMap<usize, Vec<usize>>,
    /// Всё, что выронили мёртвые на уровне — мировой реестр `sub_53DD60` ([`crate::logic::death::WorldDrops`]), разбросанный по гексам падения.
    /// Отдельный реестр, а не предметы в инвентаре трупа: номер сущности — id тела везде, из [`GameScene::bodies`] ничего не удаляется, а добыча должна покинуть тело;
    /// оригинал хранит так же (запись и модель рождаются одним жестом, `{ДИЗ 0x53DD60}`). Модели лежащих предметов строит [`GameScene::scattered_item_frame`].
    pub(in crate::level::scene) drops: crate::logic::death::WorldDrops<carried::Carried>,
    /// Дом трупа: всё, что осталось от погибшего тела после того, как его запись снята из общего списка.
    /// `{ДИЗ 0x518C5B..0x518C63}` смерть НЕ снимает узел показа (у `sub_50B960` и `sub_5C6960` здесь `sub_546430`, у смерти его нет), а `sub_51F590` сразу уничтожает сущность:
    /// труп у оригинала есть только на стороне отрисовки. Доказательства и выбор «список, а не таблица по номеру» — [`crate::logic::death::Corpse`]; состав показа — [`CorpseDisplay`].
    /// Заполняет [`GameScene::retire_dead_body`], сдвигает [`GameScene::undraw_bodies`], читают сборщики пересборки ([`GameScene::all_body_transforms`] и соседи).
    pub(in crate::level::scene) corpses: crate::logic::death::Corpses<CorpseDisplay>,
}

/// Движение: идущие перемещения, реакция ходьбы, прерывания по виду и точкам, билеты скриптовых перемещений.
pub(in crate::level::scene) struct MovementState {
    /// ПЕР-ТЕЛЬНЫЕ активности движения: у каждого тела СВОЯ, как у оригинала {ДИЗ}: мувер живёт НА
    /// СУЩНОСТИ: `RealEntity::slot8` (`sub_449ED0`): `if (this[+596] == 0) { delete this[+44];
    /// this[+44] = new mover(sub_44E1C0) }`, тикает `Person::update` (`sub_44AF50`, `sub_4507D0` →
    /// `sub_4501A0`). Скриптовый акт держит цепочку в `+64` (`sub_633810`: `sub_5AD870(entity,
    /// path, 0x80020)`), ИИ-узел — в `this+28` (`sub_598B80`), курсорная сторона — в `this+16`
    /// (`sub_5B8750`). Мультиселект — `PoL::MultiMoveActivity` (`sub_5ADBC0` → `sub_5BD4B0`, тик
    /// `sub_5BD7A0`); {ДАН} `_helen.act:23` — до шести ходьб разом. Инвариант: одна запись на тело;
    /// новый заказ при живой ходьбе — [`GameScene::start_move_along`] (`sub_449ED0`/`sub_448EA0`).
    /// Порядок — порядок стартов, «первый» — самый ранний.
    pub(in crate::level::scene) active: Vec<ActiveMovement>,
    /// Ходоки, чью ходьбу остановило замечание врага (`Self::interrupt_walk_at_hex`), с номером замеченного — та же пара, которую `sub_5C0F20` кладёт в код 5 (`sub_5AEB10(5, &enemy)`). Потребляет шов [`AiWorld::take_walk_interrupt`]: сторона ИИ снимает телу «отходивший» и переснимает ход (`{ДИЗ sub_59CEB0`/`sub_5A00D0`: коды 4/5 → фаза 1}. Запись живёт до потребления — второй раз одно замечание ход не переснимает.
    pub(in crate::level::scene) sighting_interrupts: BTreeMap<usize, usize>,
    /// Тела, чьё движение доиграло на ПУСТОМ балансе очков: код `7` «кончились мувпоинты», `sub_5AD6D0(this+8, 7)`; узел подписан на него тем же механизмом, что на код `5` выше ([`MovementState::sighting_interrupts`]). Потребляет шов [`AiWorld::take_move_points_interrupt`]: сторона ИИ принимает событие для КАЖДОГО своего тела (движение могло доиграть, пока владелец ждал завершения курсора), а курсорное тело разбирает код в свитче `thinkAttack` (ветка `7`: `phase = 3`, ход сдан на месте; у bots свои шесть обработчиков). Пишется ТОЛЬКО компьютерным телам: у ходока-игрока узла нет, а номер после смерти переиспользуется — устаревшее событие досталось бы чужому телу.
    pub(in crate::level::scene) point_interruptions: BTreeSet<usize>,
    /// Открытая очередь реакционного выстрела ([`WalkReaction`]) — вторая половина остановки ходьбы: `ReactionDrv` (`sub_5BFA80`/`sub_5BFE50`). Открывается там же, где замечание врага останавливает ходьбу ([`GameScene::interrupt_walk_on_new_enemy`]); доигрывается кадрами насоса ходьбы ([`GameScene::advance_walk_reaction`]).
    pub(in crate::level::scene) reaction: Option<WalkReaction>,
    /// Чья прогулка идёт по этому номеру — замена УКАЗАТЕЛЯ `act+68`: `{ДИЗ 0x633A11..0x633A19}`
    /// `PoL::MovePersonAct::start` кладёт в `act+68` указатель на ходока и подписывает
    /// `EntityObserver` на код 6; `{ДИЗ 0x6336A0..0x6336DE}` слот 1 наблюдателя обнуляет `act+68`;
    /// `{ПСК 0x633AB0}` `update` возвращает походку при `*(this+68) != 0` (сравнение указателей —
    /// переиспользованный номер «да» не даст). ОТСТУПЛЕНИЕ: у порта указателя нет, каждая прогулка
    /// получает номерок (он же в [`crate::logic::pol::world::ScriptMove`]); не совпал или записи
    /// нет — походку возвращать некому ([`GameScene::script_restore_gait`]); снимает
    /// [`GameScene::forget_body_number`].
    pub(in crate::level::scene) script_tickets: BTreeMap<usize, u64>,
    /// Источник номерков [`MovementState::script_tickets`]: просто следующий, за запуск уровня не повторяется.
    pub(in crate::level::scene) next_script_ticket: u64,
    /// Живой `FirstPhraseDrv` ходьбы игрока (1.8, [`FirstPhraseRun`]): один на сцену — ход отдаёт
    /// приказ одному бойцу за раз, а держащий драйвер запирает ввод.
    pub(in crate::level::scene) first_phrase: Option<FirstPhraseRun>,
    /// YOLO «группа отряда»: тела, ещё идущие по последнему групповому приказу (порядок раздачи, первый — ведущий). Вставший уходит отсюда в конце кадра ходьбы ([`GameScene::close_finished_group_walk`]), получивший одиночный приказ — сразу ([`GameScene::order_player_move`]).
    pub(in crate::level::scene) group_walkers: Vec<usize>,
    /// YOLO «группа отряда»: весь состав последнего группового приказа на момент приказа, вместе со стоящими (без очков, без клетки). По нему ходоки не встают на клетки своих ([`GameScene::group_cell_taken`]): выделение группы (`world.group`) посреди ходьбы может сняться (Esc, сценарий, гибель, щелчок по аватарке). Снимается вместе с приказом ([`GameScene::close_finished_group_walk`]).
    pub(in crate::level::scene) group_members: Vec<usize>,
    /// YOLO «группа отряда»: группа встала (один заметил врага или начался бой) — остальные ходоки встают на первой вошедшей свободной клетке.
    pub(in crate::level::scene) group_halt: bool,
}

impl MovementState {
    /// Снятие номера с движения: непоставленное «кончились мувпоинты» ([`Self::point_interruptions`]), маршрут ходьбы (смерть гасит её у себя, а `disappear` ничем: маршрут прежнего жильца доехал бы новому) и скриптовый номерок ([`Self::script_tickets`]: сохранённое значение лежит в акте ВНЕ сцены, но возвращает его сцена — здесь у неё отбирают это право). `sighting_interrupts` НЕ чистится.
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        self.point_interruptions.remove(&number);
        if self.active.iter().any(|active| active.index == number) {
            self.active.retain(|active| active.index != number);
        }
        self.script_tickets.remove(&number);
        // Ходок первой фразы ушёл — драйвер гибнет с ним; ушедший NPC выпадает из очереди.
        if let Some(run) = self.first_phrase.as_mut() {
            if run.walker == number {
                self.first_phrase = None;
            } else {
                run.sighted.remove(&number);
                run.turning.retain(|turn| turn.body != number);
            }
        }
    }
}

/// Исходящее персонажам: заказанные клипы выстрела, броска и попадания, остановки, развороты и пулы стойки (разбирается take_character_pushes).
pub(in crate::level::scene) struct CharacterOutbox {
    /// `(номер сущности, пулы стойки)` для следующего `render` → [`GpuLevel::set_character_stance_pools_override`];
    /// `Vec`, потому что за кадр стойка может смениться у нескольких тел.
    pub(in crate::level::scene) stance_pools: Vec<(usize, StancePools)>,
    /// Тела, чей курс изменил [`GameScene::set_body_facing`]; [`GameScene::take_facing_changes`] превращает их в пуши трансформов GPU.
    pub(in crate::level::scene) facing: BTreeSet<usize>,
    /// `(номер сущности, действие, клип)`, заказанные активностью стрельбы с прошлого [`GameScene::render`] (сторона порта слота 6 `GraphEntity`).
    /// Разовый пуш, как у `GameScene::just_stopped_movement`: `request_action` — событие, а сцена не достаёт рендерер из своего тика.
    /// Тройка: вариант клипа выбран жребием записи ([`GameScene::note_action_played`]) при заказе, им меряется дедлайн активности (`+0x58`);
    /// повторный жребий при пуше разошёлся бы с таймером (`Shoot`/`ShootRecoil` ретриггерятся, `idle::RETRIGGERABLE_MASK`).
    pub(in crate::level::scene) shot: Option<ClipOrder>,
    /// Разовый заказ клипа броска ([`GameScene::take_throw_action`]), тот же шов `GraphEntity` slot 6; тройка — по той же причине, что у выстрела.
    pub(in crate::level::scene) throw: Option<ClipOrder>,
    /// Разовый заказ клипа `Hurt`/`Fall` ЖЕРТВЕ, тот же шов `GraphEntity` slot 6, что у выстрела и броска.
    /// Заказ делает повреждатель `sub_584D60` поверх текущего движения (`[0x584E9E..0x584EB5]`: код 4, или 7 при сумме физ. слотов урона более 40,
    /// [`damage::hit_reaction`]; переводчик `sub_545CF0`, таблица в `shoot_activity::anim_action`: 4 → `Hurt`, 7 → `Fall`).
    /// Не очередь активностей: потребляет [`GameScene::take_character_pushes`], поздний заказ побеждает.
    pub(in crate::level::scene) hit: Option<ClipOrder>,
    /// Номера тел, остановившихся с прошлого [`GameScene::render`] (дошли или кончился бюджет), — чтобы рендер выдал каждому ровно ОДИН `Action::Stay` (`Self::take_stopped_movement_action`). Нужен, потому что [`GameScene::active_movement_transform`]/[`GameScene::active_movement_action`] отвечают `None`, едва [`GameScene::advance_active_movement`] сбросил `GameScene::active_movement` при прибытии: без списка рендер не узнал бы, КАКОМУ телу сказать «стой», и его `crate::level::skin_pass::Instance` крутил бы `Action::Walk` вечно (ветка `LOOPING_MASK` в `crate::logic::idle::dispatch` сама из `Walk` не выходит). Вектор, потому что параллельные ходьбы могут кончиться одним кадром.
    pub(in crate::level::scene) stopped: Vec<usize>,
}

/// Разовый заказ клипа: чьё тело, какое действие и выбранный жребием записи вариант клипа (тройка прежних кортежей).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::level::scene) struct ClipOrder {
    pub(in crate::level::scene) body: usize,
    pub(in crate::level::scene) action: Action,
    pub(in crate::level::scene) clip: Option<usize>,
}

impl ClipOrder {
    /// Тройка `(номер, действие, клип)` — вид, в котором заказ уходит в пуши рендера и в публичные швы.
    pub(in crate::level::scene) fn into_tuple(self) -> (usize, Action, Option<usize>) {
        (self.body, self.action, self.clip)
    }
}

impl CharacterOutbox {
    /// Снятие номера с пушей: признак «развернуть» и разовый пуш стрелка. Пуш стрелка ([`Self::shot`]) адресован НОМЕРУ, а номер уйдёт; пуш переживает свою очередь на кадр (потребляет [`GameScene::render`]), и завязывать одно на другое значило бы держать в голове их порядок. Бросок, удар и остановки не чистятся (как и раньше).
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        self.facing.remove(&number);
        if self.shot.is_some_and(|order| order.body == number) {
            self.shot = None;
        }
    }
}
