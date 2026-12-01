//! Реестр объектов: одно пространство имён на всю кампанию, один счётчик id, один вектор живых
//! объектов. ≙ синглтон сервера квестов `dword_711328` (акцессор `sub_5CA090`) и три его
//! контейнера.
//!
//! # Оригинал держит ТРИ контейнера, и два из них расходятся
//!
//! | | what | where | key | duplicate policy |
//! |---|---|---|---|---|
//! | **T1** | declared names | `dword_71132C`: SORTED `std::vector`, `lower_bound` (`sub_5C7A40`, stride 16) | `std::string`, lower-cased | вставка, только если имени нет — побеждает ПЕРВОЕ |
//! | **T2** | name → persistent id | hash map по `+0x2C` сервера | `std::string`, регистр не трогается | id перезаписывается — побеждает ПОСЛЕДНЕЕ |
//! | **T3** | every live object | плотный вектор по `+0x74`, индекс `id & 0xFFFFFF` | id | невозможна, id уникальны |
//!
//! Политика T1 — `sub_5CA2C0` байт в байт: {ДИЗ} `0x5CA3C8 cmp edi, [eax+4]` / `je` → вставка,
//! затем две длины, затем `char_traits::compare`, и при РАВЕНСТВЕ {ДИЗ} `0x5CA40B je 0x5CA4A4`
//! прыгает мимо блока вставки в эпилог (ни перезаписи, ни стирания). T2 — `sub_5CAB90`: ветки
//! «найден» (`add eax, 0x10`) и «создан» (`add eax, 0xC`) падают на {ДИЗ} `0x5CAC28 mov [eax], edi`
//! (`edi` — только что выданный id). ⚠️ **Какой вид объявления идёт через какой контейнер — НЕ
//! УСТАНОВЛЕНО.** Доказанный путь — правило trigger: `sub_5F6730` → `sub_5F6DE0` → `sub_6237B0` →
//! `sub_5CAB90`, т.е. T2, т.е. последнее побеждает — так порт и делает по всей кампании.
//!
//! # Id — счётчик, а не хеш имени
//!
//! ```text
//! 0x5CABC1  mov edi, [esi]        ; edi = server[0] -- the counter
//! 0x5CABCA  or  edi, 0x4000000    ; a kind tag in bit 26
//! 0x5CAC28  mov [eax], edi        ; the id goes into the name node
//! 0x5CAC2A  inc dword ptr [esi]   ; ++server[0]
//! ```
//!
//! {ДИЗ} `sub_5CAB90`. `sub_5CA620` индексирует T3 по `id & 0xFFFFFF` (ПОРЯДКОВЫЙ номер) и растит
//! вектор до `(id & 0xFFFFFF) + 1` {ПСК}. Хеш `h = c + 5*h` из `sub_5CB3B0` — внутренний бакетный
//! хеш контейнера STL, идентификатором не является («id — хеш имени» опровергнуто этими четырьмя
//! инструкциями).
//!
//! # Почему разрешение имён — отдельная фаза
//!
//! Ссылка вперёд в данных НОРМА: `strigger bartolomiu_2_pass` называет квест ниже, `__sys.act` —
//! акты из других файлов. Оригинал отвечает ОТЛОЖЕННЫМ СПИСКОМ: `sub_5C8420` разбирает весь
//! `scripts/acts/`, потом обходит циклический список, ища имя каждой записи в T1 (`sub_5C97D0`) и
//! вставляя (`sub_5CA0D0`) {ПСК 0x5C8420:225..265}. Порт объявляет все имена в проходе один и
//! строит тела в проходе два — та же форма «разрешить потом», но откладывается КАЖДАЯ ссылка.
//! Пространство одно на все файлы, файлы обходятся отсортированными (оригинал сортирует `std::sort`
//! до разбора). ⚠️ Кто кладёт записи в отложенный список и что подставляет `sub_5CA0D0` — НЕ
//! УСТАНОВЛЕНО; переписывать в отложенный список до ответа значило бы менять одну догадку на
//! другую.
//!
//! # Сломанная ссылка не фатальна
//!
//! Не разрешившееся имя пишется в [`Registry::unresolved`], ссылка навсегда false — как парсер
//! поступает с битым объявлением ([`crate::logic::pol::ast::Script::skipped`]): потерять кампанию
//! из-за опечатки хуже, чем гнать её с одним мёртвым триггером.
//!
//! # Чего здесь НЕТ
//!
//! * **Машины состояний квеста** — у квеста слот и разобранное тело дословно.
//! * **Исполнения актов и планировщика**: тело акта хранится деревом, триггер лишь ставит
//!   [`FiredAct`].
//! * **Сохранения** — [`super::saves`].

use std::collections::{BTreeMap, BTreeSet};

use super::cond::{CondId, CondKind, CondNode, QuestPred, Subscriber, TaskPred};
use super::counter::{COUNTER_INITIAL_DEFAULT, CounterId, CounterNode};
use super::quest::QuestNode;
use super::signal::{BusLeaf, SignalKind, SignalSpec};
use super::task::{BringClaim, SuspendedBring, TaskNode};
use crate::logic::pol::ast::{
    ActExpr, Arg, CondExpr, CondVerb, CondVerbKind, CounterDef, Decl, DeclKind, Operand, QuestDef,
    Script, TaskExpr, TriggerDef,
};

/// Номер постоянного объекта на всю кампанию ≙ id `sub_5CAB90`. ОДИН счётчик на все виды: {ДИЗ}
/// `0x5CABC1 mov edi, [esi]` читает `server[0]`, `0x5CAC2A inc dword ptr [esi]` увеличивает, {ДИЗ}
/// `0x5CABCA or edi, 0x4000000` ставит тег вида в бит 26, который `sub_5CA620` маскирует обратно
/// (`id & 0xFFFFFF`) для индекса T3. Порт хранит порядковый номер без тега: `or` — единственное
/// вхождение `0x4000000` в образе {ДИЗ}, теги остальных 31 фабрик НЕ УСТАНОВЛЕНЫ, а наблюдать id
/// можно только в файле сейва.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(u32);

impl ObjectId {
    /// Индекс в векторе живых объектов ≙ `id & 0xFFFFFF` из `sub_5CA620`.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Где порт хранит тело триггера ≙ persistent type 22. ⚠️ Не идентичность объекта ([`ObjectId`]
/// идёт от общекампанного счётчика), а индекс в хранилище по видам — аналог сырого `PoL::Trigger*`,
/// который T3 держит под id объекта.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TriggerId(pub(super) u32);

/// Где порт хранит тело акта — именованного `NAME = <act>;` или правую часть триггера (почему это
/// хранилище, а не идентичность — см. [`TriggerId`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActId(pub(super) u32);

/// Где порт хранит квест: слот и разобранное тело.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuestId(pub(super) u32);

/// Где порт хранит именованную задачу верхнего уровня (в данных на верхнем уровне 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub(super) u32);

impl TriggerId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl ActId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl QuestId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl TaskId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Один триггер ≙ `PoL::Trigger`, конструктор `0x626250`, callback `0x6265D0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerNode {
    pub name: String,
    /// `+12` — наблюдаемое условие; `None` только если объявление так сломано, что условие не
    /// построить (парсер такого сейчас не даёт).
    pub condition: Option<CondId>,
    /// `+16` — акт для запуска.
    pub act: Option<ActId>,
    /// `+28` — `true` для `strigger`; флаг приходит в конструктор из правила `sub_5F6730` (1 для
    /// токена 95, 0 для 94).
    pub single_shot: bool,
    /// `+29` — «сработал». Ставится на первом переднем фронте, сбрасывается только полным сбросом
    /// реестра; у `trigger` это учёт, у `strigger` — весь смысл.
    pub fired: bool,
}

/// Триггер сработал и хочет акт; очередь разбирает владелец планировщика.
/// Акт ЗДЕСЬ не запускается: оригинал стартует его внутри цепочки уведомлений, так что очередь
/// должна разбираться тем же стеком вызовов, а не кадром позже.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiredAct {
    /// Какой триггер; `None`, если акт поставил обработчик КВЕСТА ≙ `Quest::runAct` (`sub_625870`),
    /// кладущий акт в ту же очередь `sub_5C2B60`.
    pub trigger: Option<TriggerId>,
    /// Имя триггера или `"<quest> on <hook>"` — для строки лога без второго поиска.
    pub name: String,
    pub act: Option<ActId>,
    /// Жетон завершения pre_success-акта: планировщик взводит его обёрткой
    /// [`super::act::PreSuccessMark`], когда акт реально завершился, а
    /// `super::runtime::PolRuntime::drain_pre_success` снимает ожидание по взведённым жетонам, не
    /// по пустой очереди. `None` у остальных.
    pub token: Option<super::quest::PreSuccessToken>,
    /// Какой обработчик квеста поставил акт; `None` у триггера. Читает YOLO «Квесты без разговоров» ([`super::quiet_talk`]).
    pub hook: Option<super::ast::QuestHook>,
}

/// Сохранённое тело акта: именованного или правой части одного триггера.
#[derive(Debug, Clone, PartialEq)]
pub struct ActBody {
    /// Объявленное имя в нижнем регистре; `None` у встроенного тела триггера.
    pub name: Option<String>,
    /// Кому принадлежит тело — имя акта или триггера, на котором он висит (для логов и записи о
    /// сломанной ссылке).
    pub owner: String,
    pub file: String,
    pub body: ActExpr,
}

/// Слот квеста: разобранное объявление и построенная из него живая машина.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestSlot {
    pub name: String,
    pub file: String,
    pub def: QuestDef,
    /// Десятисостояний машина ≙ сам объект `PoL::Quest` ([`super::quest`]).
    pub(super) node: QuestNode,
}

/// Слот именованной задачи верхнего уровня.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSlot {
    pub name: String,
    pub file: String,
    pub task: TaskExpr,
}

/// Какого рода имя не разрешилось.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefKind {
    Counter,
    Condition,
    Act,
    Quest,
    Task,
}

/// Ссылка в никуда — хранится, чтобы порт мог залогировать потерянное.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedRef {
    pub file: String,
    pub owner: String,
    pub name: String,
    pub kind: RefKind,
}

/// Два объявления одного имени. **Оба объекта продолжают жить и работать.** ≙ 32 фабрики
/// `0x61FD20`…`0x621B80`: `operator new`, затем `sub_5CA620(server, obj)` `AddRef`ит объект в T3
/// {ПСК 0x5CA620, 0x620130}. Хозяин `PoL::`-объекта — этот вектор, а не таблица имён: проигравший
/// сохраняет id и подписку конструктора и срабатывает, теряя лишь доступ ПО ИМЕНИ. Кто проигрывает,
/// зависит от контейнера: T1 отбрасывает ВТОРОЕ ({ДИЗ} `0x5CA40B je 0x5CA4A4`), T2 перезаписывает
/// id ПЕРВОГО вторым ({ДИЗ} `0x5CAC28`); какой вид через какой — НЕ УСТАНОВЛЕНО, порт берёт
/// «последний побеждает» (единственный доказанный путь: trigger `sub_5F6730` → `sub_5F6DE0` →
/// `sub_6237B0` → `sub_5CAB90`).
///
/// {ДАН} Кампания объявляет имя дважды ЧЕТЫРЕ раза, три из четырёх — между разными видами (поэтому
/// пространство одно, а не по виду):
///
/// | name | first | second |
/// |---|---|---|
/// | `jerom_join` | `__sys.act:8` `counter` | `__sys.act:147` `quest` |
/// | `big_bob_join` | `__sys.act:14` `counter` | `__sys.act:287` `quest` |
/// | `kill_lil` | `__sys.act:169` `strigger` | `_trade_co.act:16` `strigger` |
/// | `oilrill_in_team` | `__sys.act:376` `strigger` | `_rejoining.act:19` `counter` |
///
/// Эталон `crates/kdgame/oracle/gold/act_names.tsv` — все 562 объявления и 558 имён
/// (`tools/gen_gold_act_names.py`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateName {
    pub file: String,
    pub name: String,
    pub kind: DeclKind,
    pub previous: DeclKind,
}

impl DuplicateName {
    /// Различаются ли виды двух объявлений (три из четырёх коллизий кампании — да).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn cross_kind(&self) -> bool {
        self.kind != self.previous
    }
}

/// Один живой `PoL::`-объект: что это и где порт хранит его тело. ≙ запись T3 (вектор по `+0x74`
/// сервера); оригинал хранит счётный указатель и различает виды только через v-table (`typeId`,
/// слот 3) —
/// ни у T1, ни у T3 нет поля «вид», потому пространство ОДНО.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Object {
    /// Какое объявление создало ≙ ответ слота `typeId` v-table.
    pub kind: DeclKind,
    body: Body,
}

/// Какая арена по видам держит тело ≙ указатель, который хранит T3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    Counter(CounterId),
    Condition(CondId),
    Trigger(TriggerId),
    Quest(QuestId),
    Act(ActId),
    Task(TaskId),
}

/// Всё, что объявляют `.act` кампании, плюс образуемый граф.
/// Строится [`RegistryBuilder`]; добавить файл потом нельзя — разрешение есть фаза, и прошедшая
/// фаза не увидит пришедший позже файл.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registry {
    pub(super) conditions: Vec<CondNode>,
    pub(super) counters: Vec<CounterNode>,
    /// `pub(super)` для сейва: `Trigger.fired` перезаписывается тихо, без нотификации (поимённо, по `name`).
    pub(super) triggers: Vec<TriggerNode>,
    acts: Vec<ActBody>,
    /// `pub(super)` для сейва: узлы квестов читаются поиндексно (порядок детерминирован
    /// `RegistryBuilder::build`).
    pub(super) quests: Vec<QuestSlot>,
    tasks: Vec<TaskSlot>,

    /// ≙ T3: все живые объекты по id.
    objects: Vec<Object>,
    /// ≙ таблица имён, T1 и T2 в одной. ОДНО пространство на кампанию — у таблиц оригинала нет поля вида.
    /// Значение — ВСЕ объявления имени по порядку, а не только победитель: оригиналу список не
    /// нужен (проигравший недостижим по имени, живёт через T3), но у порта нет диспетча по `typeId`
    /// в месте вызова, поэтому [`Registry::last_named`] берёт последнее объявление ЗАПРОШЕННОГО
    /// вида (почему это отступление намеренно — см. [`Registry::counter_by_name`]).
    names: BTreeMap<String, Vec<ObjectId>>,

    /// Все живые объекты задач ≙ экземпляры `PoL::Task`, которыми владеют квесты ([`super::task`]).
    pub(super) task_nodes: Vec<TaskNode>,
    /// Заявки give-тракта, на которых остановился обход задач, в ожидании половины мира
    /// (`super::task::Registry::take_bring_claims`).
    pub(super) bring_claims: Vec<BringClaim>,
    /// Заявка, на которой обход приостановлен: слушатели после неё ждут ответа выдачи, как обход
    /// подписчиков оригинала ждёт внутри модального вопроса
    /// (`super::task::Registry::bring_resume_walk`).
    pub(super) bring_suspended: Option<SuspendedBring>,
    /// Квесты, помеченные на пересчёт, и разбирает ли кто-то список.
    /// У оригинала аналога нет (он реентрантно зовёт `sub_625E10` на своём стеке); почему порт это
    /// расписывает — см. [`super::quest::QuestState`].
    pub(super) quest_dirty: Vec<QuestId>,
    pub(super) quest_draining: bool,
    /// Квесты с поставленным в очередь `on pre_success`, чья выдача ждёт его — в паре с ЖЕТОНОМ
    /// завершения их актов: ожидание кончается взведённым жетоном СВОЕГО акта, а не пустой
    /// очередью.
    pub(super) quest_pre_success_pending: Vec<(QuestId, super::quest::PreSuccessToken)>,
    /// Контекст разговора ≙ пара `TaskDatabase+144` (идёт обход подписчиков) / `+148` (счётчик
    /// рассылок) единственного синглтона `dword_7112C0` == `sub_5CF9E0()`:
    /// `sub_5D04B0` ставит `+144 = 1`, увеличивает `+148` до обхода и сбрасывает `+144` после;
    /// `sub_625B20` пишет счётчик в `Quest+100` под флагом, `sub_625CF0` сравнивает.
    /// `Some(n)` ≙ «идёт рассылка разговора №n»; `None` ≙ `+144 == 0`.
    pub(super) talk_context: Option<u64>,
    /// Узлы `completed(X)`/`passed(X)`/… по имени квеста в нижнем регистре ≙ карта `QuestRef` по
    /// `+128` сервера (предикат может назвать квест, объявленный позже или в другом файле).
    quest_pred_leaves: BTreeMap<String, Vec<CondId>>,
    /// Узлы `completed(<taskExpr>)`/`notcompleted(...)`/`failed(...)` по объекту задачи (индекс
    /// арены) ≙ подписка `TaskCondition` (`62D5D0` через `625610`): задача опубликовала состояние —
    /// её условия пересчитаны (`62D840`).
    pub(super) task_pred_leaves: BTreeMap<u32, Vec<CondId>>,

    /// Шина в порядке подписки: все сигнальные листья (условия и задачи) в порядке запуска конструкторов.
    /// Обход идёт по ОБРАЩЁННОМУ списку: мультикарта оригинала вставляет новый равный ключ перед
    /// нижней границей
    /// ({ДИЗ} `sub_5CF650`), новейший подписчик диспетчится первым
    /// (`super::signal::Registry::signal_about`).
    pub(super) bus_leaves: Vec<BusLeaf>,
    context_leaves: Vec<CondId>,
    episode_leaves: Vec<CondId>,
    hero_leaves: Vec<CondId>,
    alive_leaves: Vec<CondId>,

    /// Зеркала мира (`level/phase/episode/heroes/corpses`), `pub(super)` для сейва.
    /// Загрузка пишет их НАПРЯМУЮ, без `set_context`/`set_hero`/`set_alive`: тихо, чтобы не
    /// переигрывать триггеры и не будить граф (`strigger` с `fired` из сейва не должны сработать
    /// второй раз).
    pub(super) level: String,
    pub(super) phase: i32,
    /// Уровень покинут: все `context(...)` ложны до следующего входа. ≙ байт `+36` `ContextCondition`
    /// (`sub_62EAA0` пишет 0 на kind 11, `sub_62EA90` — 1 на kind 12; при 0 `sub_62EB50` сверяет с пустой
    /// строкой). Не в сейве: сейв пишется на карте, загрузка оставляет `false`.
    pub(super) context_left: bool,
    pub(super) episode: i32,
    pub(super) heroes: BTreeSet<String>,
    pub(super) corpses: BTreeSet<String>,

    files: Vec<String>,
    unresolved: Vec<UnresolvedRef>,
    duplicates: Vec<DuplicateName>,
    pending: Vec<FiredAct>,
    /// YOLO «финал миссии по разговору»: проверенные записи игры и файлы, чьи подписи совпали.
    /// В сейв не идут: после загрузки их заново ставит сцена (`prepare_story_exits`).
    pub(super) story_exit_records: &'static [super::story_exit::StoryExit],
    pub(super) story_exit_verified_files: Vec<&'static str>,
    /// Ожидающие разговора проверенные финалы; производное состояние — не в сейве.
    pub(super) story_exit_holds: Vec<super::story_exit::Hold>,
    /// Номер сверки ожиданий: ожидание спрашивает дорогую достижимость подхода не каждый кадр.
    pub(super) story_exit_clock: u64,
    /// YOLO «статистика игры»: исходы квестов идут в счёт партии ([`crate::logic::game_stats`]) только после сборки — тихий первый пересчёт `quest_reset_all` и пересборка при загрузке сейва не должны засчитать ничего.
    pub(super) count_quest_outcomes: bool,
}

/// Где строится ссылка — для записи, которую оставляет сбой.
struct Where {
    file: String,
    owner: String,
}

/// Собирает разобранные файлы и превращает в [`Registry`]. ≙ загрузка скриптов `Shell`
/// (`sub_5C8420`): перечислить `scripts/acts/`, `std::sort`, разобрать всё в ОДНО пространство,
/// разрешить потом. ⚠️ «Потом» — где формы расходятся: оригинал обходит циклический список
/// ОТЛОЖЕННЫХ ссылок, ища каждую в T1 {ПСК 0x5C8420:225..265}; порт объявляет все имена за проход и
/// строит тела следующим. Кто заполняет список — НЕ УСТАНОВЛЕНО. ⚠️ «Ничего не перечитывается на
/// уровень и новой игре» не доказано; доказано, что `sub_5C8420` достигается один раз, из
/// конструктора `Shell` `sub_5C1BE0`, и что объекты не на уровень: байт «сработал» `strigger`
/// (`Trigger+29`) сбрасывает только слот `Init`.
#[derive(Debug, Clone, Default)]
pub struct RegistryBuilder {
    files: Vec<(String, Script)>,
}

impl RegistryBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Добавить один разобранный файл; порядок неважен ([`Self::build`] сортирует по имени).
    pub fn add_file(&mut self, name: impl Into<String>, script: Script) -> &mut Self {
        self.files.push((name.into(), script));
        self
    }

    /// Объявить все имена, построить все тела, один раз тихо посчитать граф.
    #[must_use]
    pub fn build(mut self) -> Registry {
        self.files.sort_by(|left, right| left.0.cmp(&right.0));

        let mut registry = Registry {
            files: self.files.iter().map(|(name, _)| name.clone()).collect(),
            ..Registry::default()
        };

        // Объект каждого объявления идёт в проход два ПО ПОЗИЦИИ, не по имени: при дважды
        // объявленном имени таблица отвечает ПОСЛЕДНИМ, а проход два должен заполнить объект ЭТОГО
        // объявления (оригинал: правило парсера держит указатель из своей фабрики и имя заново не
        // ищет).
        let mut objects = Vec::new();
        for (file, script) in &self.files {
            for decl in &script.decls {
                objects.push(registry.declare(file, decl));
            }
        }
        let mut objects = objects.into_iter();
        for (file, script) in &self.files {
            for decl in &script.decls {
                let object = objects.next().flatten();
                registry.construct(file, decl, object);
            }
        }
        registry.resolve_act_refs();
        registry.cond_init_all();
        // Квесты идут ПОСЛЕДНИМИ: `Quest::reset` читает сырое значение условия `depends_on`
        // (`sub_625F00`: `enabled = *(cond+17)`), а оно существует, только когда граф один раз тихо
        // устаканен `cond_init_all`.
        registry.quest_reset_all();
        registry.count_quest_outcomes = true;
        registry
    }
}

/// Ключ поиска имени — в нижнем регистре ≙ `sub_5CA2C0` (вставка) и `sub_5C97D0` (поиск), две
/// половины T1: оба сперва приводят буфер к нижнему — {ДИЗ} `0x5CA330`, цикл `movsx ecx, byte
/// [esi]` / `call [0x6812a8]` (`tolower`) / `mov [edi], al`, тот же цикл на `0x5C9840`. {ДАН}
/// `Husky` и `husky` — один объект. ОТСТУПЛЕНИЕ: у оригинала нижний регистр НЕ общекампанный: T2
/// регистр не трогает ({ДИЗ} `sub_5CAB90` (`0x5CAB90`…`0x5CAC77`) не зовёт `[0x6812a8]`,
/// `sub_5CB3B0` хеширует сырые байты), так что имена правила trigger там регистрозависимы. Порт не
/// может разделить таблицы, пока не сказано, какой вид куда попадает, и приводит к нижнему всё;
/// {ДАН} все 558 имён кампании уже в нижнем регистре (`crates/kdgame/oracle/gold/act_names.tsv`),
/// расхождению нечего кусать.
fn key(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// Целое скрипта как значение счётчика: литералы дерева `i64`, движка `i32`; насыщение не даёт
/// молча завернуть большое число в малое (в данных до края далеко).
fn as_value(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Registry {
    /// Объекты, чьё использование слушает хоть одно условие `on_use(<объект>)` кампании, в нижнем регистре. Имя без карты: одноимённый объект другой карты тоже попадёт.
    #[must_use]
    pub fn use_signal_objects(&self) -> BTreeSet<&str> {
        self.conditions
            .iter()
            .filter_map(|node| match &node.kind {
                CondKind::Signal(SignalSpec {
                    kind: SignalKind::Use,
                    key,
                    ..
                }) if !key.is_empty() => Some(key.as_str()),
                _ => None,
            })
            .collect()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn files(&self) -> &[String] {
        &self.files
    }

    #[must_use]
    pub fn unresolved(&self) -> &[UnresolvedRef] {
        &self.unresolved
    }

    /// Каждое имя, объявленное дважды; имя принадлежит позднему объявлению, оба объекта живут.
    #[must_use]
    pub fn duplicates(&self) -> &[DuplicateName] {
        &self.duplicates
    }

    /// Сколько объектов объявила кампания ≙ длина T3 и значение счётчика `server[0]`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    /// Объект по id ≙ чтение T3 по `id & 0xFFFFFF`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn object(&self, id: ObjectId) -> &Object {
        &self.objects[id.index()]
    }

    /// Объект, на который указывает имя, вид игнорируется — ПОСЛЕДНЕЕ объявление (политика T2).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn object_by_name(&self, name: &str) -> Option<ObjectId> {
        self.names.get(&key(name))?.last().copied()
    }

    /// Все объявления одного имени по порядку; длиннее одного ровно четыре раза в кампании
    /// ([`DuplicateName`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn objects_named(&self, name: &str) -> &[ObjectId] {
        self.names.get(&key(name)).map_or(&[], Vec::as_slice)
    }

    /// Вся таблица имён: каждое имя со всеми объектами под ним.
    /// ОДНО пространство, все виды вместе (у двух таблиц оригинала нет поля вида).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn declared_names(&self) -> impl Iterator<Item = (&str, &[ObjectId])> {
        self.names
            .iter()
            .map(|(name, declared)| (name.as_str(), declared.as_slice()))
    }

    #[must_use]
    pub fn trigger_count(&self) -> usize {
        self.triggers.len()
    }

    #[must_use]
    pub fn counter_count(&self) -> usize {
        self.counters.len()
    }

    #[must_use]
    pub fn condition_count(&self) -> usize {
        self.conditions.len()
    }

    #[must_use]
    pub fn quest_count(&self) -> usize {
        self.quests.len()
    }

    /// Последнее объявление `name`, тело которого принимает `pick`. ОТСТУПЛЕНИЕ (одно на все
    /// `*_by_name`): у оригинала ОДИН объект на имя (T1 держит первый, T2 последний), так что
    /// межвидовая коллизия прячет один объект за именем другого. Порт ищет объявления с конца вида,
    /// который просит вызывающий: `jerom_join` остаётся счётчиком для `inc(jerom_join)` и квестом
    /// для `passed(jerom_join)`. Воспроизвести оригинал — значит сперва решить, через T1 или T2
    /// идёт ссылка на счётчик (НЕ УСТАНОВЛЕНО). {ДАН} кампания исключает «схлопывающие» чтения:
    /// `__sys.act:147` объявляет `quest jerom_join`, а `:155`/`:159` ПОСЛЕ него пишут
    /// `inc(jerom_join)` и `jerom_join > 0` против счётчика с `:8`.
    fn last_named<T>(&self, name: &str, pick: impl Fn(Body) -> Option<T>) -> Option<T> {
        self.names
            .get(&key(name))?
            .iter()
            .rev()
            .find_map(|id| pick(self.objects[id.index()].body))
    }

    #[must_use]
    pub fn counter_by_name(&self, name: &str) -> Option<CounterId> {
        self.last_named(name, |body| match body {
            Body::Counter(id) => Some(id),
            _ => None,
        })
    }

    /// Именованное условие — то, против чего разрешается `REF_COND` (токен 84).
    #[must_use]
    pub fn condition_by_name(&self, name: &str) -> Option<CondId> {
        self.last_named(name, |body| match body {
            Body::Condition(id) => Some(id),
            _ => None,
        })
    }

    #[must_use]
    pub fn trigger_by_name(&self, name: &str) -> Option<TriggerId> {
        self.last_named(name, |body| match body {
            Body::Trigger(id) => Some(id),
            _ => None,
        })
    }

    /// Именованный акт — поиск `REF_ACT` во время работы.
    #[must_use]
    pub fn act_by_name(&self, name: &str) -> Option<ActId> {
        self.last_named(name, |body| match body {
            Body::Act(id) => Some(id),
            _ => None,
        })
    }

    #[must_use]
    pub fn quest_by_name(&self, name: &str) -> Option<QuestId> {
        self.last_named(name, |body| match body {
            Body::Quest(id) => Some(id),
            _ => None,
        })
    }

    /// Именованная задача верхнего уровня — то, против чего разрешается `REF_TASK` (токен 64).
    #[must_use]
    pub fn task_by_name(&self, name: &str) -> Option<TaskId> {
        self.last_named(name, |body| match body {
            Body::Task(id) => Some(id),
            _ => None,
        })
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn trigger(&self, id: TriggerId) -> &TriggerNode {
        &self.triggers[id.index()]
    }

    #[must_use]
    pub fn act(&self, id: ActId) -> &ActBody {
        &self.acts[id.index()]
    }

    /// Карта-заглушка смены эпизода: `(ролик, следующая карта)`, если у `level` есть триггер, чьё
    /// условие — ровно `context(level[, фаза])`, а тело — ровно `movie(ролик, карта)`. `{ДАН}`
    /// `__sys.act`: `go_highcity = context(lift_temp,0) : movie(episode2,lift)` и `go_skycity =
    /// context(hall_temp,0) : movie(episode3,hall)`; у обеих заглушек все материалы пустые —
    /// показывать их некому. Решение порта (у оригинала такого шага нет): ролик играет ДО
    /// загрузки, заглушка проходится молча под экраном загрузки следующей карты.
    #[must_use]
    pub fn transit_film(&self, level: &str) -> Option<(String, String)> {
        self.triggers.iter().find_map(|trigger| {
            let condition = &self.conditions.get(trigger.condition?.index())?.kind;
            let CondKind::Context { level: here, .. } = condition else {
                return None;
            };
            if !here.eq_ignore_ascii_case(level) {
                return None;
            }
            let ActExpr::Verb(verb) = &self.acts.get(trigger.act?.index())?.body else {
                return None;
            };
            if verb.kind != super::ast::ActVerbKind::Movie || verb.args.len() != 2 {
                return None;
            }
            let film = verb.args[0].as_ident()?;
            let next = verb.args[1].as_ident()?;
            Some((film.to_owned(), next.to_owned()))
        })
    }

    #[must_use]
    pub fn quests(&self) -> &[QuestSlot] {
        &self.quests
    }

    #[must_use]
    pub fn tasks(&self) -> &[TaskSlot] {
        &self.tasks
    }

    /// Забрать акты триггеров, сработавших с прошлого вызова; планировщик разбирает их в том же
    /// вызове, что породил событие, на следующий кадр ничто не переживает.
    pub fn take_fired(&mut self) -> Vec<FiredAct> {
        std::mem::take(&mut self.pending)
    }

    /// Уровень, с которым сравнивается `context(...)`, в нижнем регистре.
    #[must_use]
    pub fn level(&self) -> &str {
        &self.level
    }

    /// Фаза — ВТОРОЙ аргумент `context(level, phase)`.
    #[must_use]
    pub fn phase(&self) -> i32 {
        self.phase
    }

    #[must_use]
    pub fn episode(&self) -> i32 {
        self.episode
    }

    #[must_use]
    pub fn is_hero(&self, name: &str) -> bool {
        self.heroes.contains(&key(name))
    }

    /// Жив ли персонаж; неизвестный считается живым.
    #[must_use]
    pub fn is_alive(&self, name: &str) -> bool {
        !self.corpses.contains(&key(name))
    }

    pub(super) fn store_context(&mut self, level: &str, phase: i32) {
        self.context_left = false;
        self.level = level.to_owned();
        self.phase = phase;
    }

    /// Записать зеркало `hero(X)`.
    /// ⚠️ Ключ идёт через [`key`] обязательно: [`Registry::is_hero`] читает ключ в нижнем регистре,
    /// а [`Registry::build_cond_verb`] приводит имя в листе к нижнему.
    /// Хранение «как написано» давало `store_hero("Husky")` затем `is_hero("Husky")` = `false`
    /// навсегда для любого имени с заглавной (в кампании таких нет, потому тесты не ловили).
    pub(super) fn store_hero(&mut self, name: &str, present: bool) {
        let name = key(name);
        if present {
            self.heroes.insert(name);
        } else {
            self.heroes.remove(&name);
        }
    }

    /// Записать зеркало `alive(X)`/`dead(X)`; ключ как у [`Self::store_hero`], по той же причине.
    pub(super) fn store_alive(&mut self, name: &str, alive: bool) {
        let name = key(name);
        if alive {
            self.corpses.remove(&name);
        } else {
            self.corpses.insert(name);
        }
    }

    /// Эпизод кампании для `episode(N)` С уведомлением (как [`Self::set_context`]). Ставит вход на
    /// уровень ([`super::PolRuntime::enter_level`]) — до контекста, чтобы
    /// `context(lift) & episode(1)` брал фронт от входа на уровень уже с верным эпизодом. Без
    /// этого `episode(N)` в живой игре был ложен всегда: эпизод писали только загрузка сейва и
    /// импорт `.sav` (на 1.8 не играли ролики `FinalVideo`, не срабатывали проводы эпизода).
    /// Изменения нет — пересчёта нет. Сейчас `episode(…)` есть только в переводе 1.8.
    pub fn set_episode(&mut self, episode: i32) {
        if self.episode == episode {
            return;
        }
        self.episode = episode;
        let nodes = self.episode_leaves.clone();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    pub(super) fn context_leaves(&self) -> &[CondId] {
        &self.context_leaves
    }

    pub(super) fn hero_leaves(&self) -> &[CondId] {
        &self.hero_leaves
    }

    pub(super) fn alive_leaves(&self) -> &[CondId] {
        &self.alive_leaves
    }

    /// Условие под триггером опубликовало новое состояние ≙ `0x6265D0`. Три строки оригинала, все важны:
    /// * callback идёт только на СМЕНУ, так что `value == true` — ПЕРЕДНИЙ фронт; при спаде ничего;
    /// * `trigger` срабатывает на каждом переднем фронте, всегда;
    /// * `strigger` срабатывает, пока флаг «сработал» чист, т.е. один раз.
    ///
    /// YOLO «финал миссии по разговору»: проверенный одноразовый финал на переднем фронте вместо
    /// срабатывания записывает ожидание ([`super::story_exit`]). `fired` не ставится и акт в очередь
    /// не идёт, пока игрок не подойдёт к собеседнику; спад условия ожидание снимает.
    pub(super) fn trigger_notify(&mut self, id: TriggerId, value: bool) {
        if !value {
            self.story_exit_cancel(id);
            return;
        }
        if self.triggers[id.index()].fired && self.triggers[id.index()].single_shot {
            return;
        }
        if self.story_exit_waiting(id) {
            return;
        }
        if let Some(record) = self.story_exit_record(id) {
            if self.story_exit_verified_files.contains(&record.file) && super::story_exit::enabled()
            {
                eprintln!(
                    "kdrport pol: story exit {} waits for talk({}) -- YOLO manual_story_exit",
                    self.triggers[id.index()].name,
                    record.speaker
                );
                self.story_exit_holds.push(super::story_exit::Hold {
                    trigger: id,
                    record,
                    notified: false,
                    next_check: 0,
                });
                return;
            }
        }
        self.fire_trigger(id);
    }

    /// Пометить триггер сработавшим и поставить его акт в очередь — ровно то, что делал
    /// [`Self::trigger_notify`] до YOLO-ожидания.
    fn fire_trigger(&mut self, id: TriggerId) {
        let node = &mut self.triggers[id.index()];
        node.fired = true;
        let fired = FiredAct {
            trigger: Some(id),
            name: node.name.clone(),
            act: node.act,
            token: None,
            hook: None,
        };
        self.pending.push(fired);
    }

    /// Есть ли уже ожидание этого триггера.
    fn story_exit_waiting(&self, id: TriggerId) -> bool {
        self.story_exit_holds.iter().any(|hold| hold.trigger == id)
    }

    /// Проверенная запись для этого триггера (по эффективной форме объявления).
    fn story_exit_record(&self, id: TriggerId) -> Option<&'static super::story_exit::StoryExit> {
        self.story_exit_records
            .iter()
            .find(|record| super::story_exit::matches_trigger(self, id, record))
    }

    /// Условие триггера сейчас истинно (опубликованное `state` — его читает сам триггер).
    #[must_use]
    pub fn story_exit_condition(&self, id: TriggerId) -> bool {
        self.triggers[id.index()]
            .condition
            .is_some_and(|root| self.conditions[root.index()].state)
    }

    /// Снять ожидание этого триггера (условие стало ложным).
    fn story_exit_cancel(&mut self, id: TriggerId) {
        self.story_exit_holds.retain(|hold| hold.trigger != id);
    }

    /// Проверить подписи эффективных файлов и запомнить, какие записи активны. Зовёт сцена ДО
    /// объявления уровня: иначе первый же передний фронт ушёл бы в оригинальный запуск.
    pub fn prepare_story_exits(&mut self, assets: &crate::data::Assets) {
        let (records, verified) = super::story_exit::verify_effective_files(assets);
        self.story_exit_records = records;
        self.story_exit_verified_files = verified;
        self.story_exit_holds.clear();
    }

    /// Восстановить ожидания для проверенных триггеров, чьё условие уже истинно, но которые ещё не
    /// срабатывали. Нужно после загрузки сейва: загрузка пишет условия тихо, фронта нет.
    ///
    /// Заодно раздаёт номер сверки ожиданиям: достижимость подхода спрашивается не каждый кадр.
    /// Возвращает снимок ожиданий для сцены.
    pub fn story_exit_waits(&mut self) -> Vec<super::story_exit::Wait> {
        self.story_exit_clock += 1;
        let records = self.story_exit_records;
        for record in records {
            if !self.story_exit_verified_files.contains(&record.file) {
                continue;
            }
            let Some(id) = self.trigger_by_name(record.trigger) else {
                continue;
            };
            let (fired, single_shot) = {
                let node = &self.triggers[id.index()];
                (node.fired, node.single_shot)
            };
            if fired || !single_shot || !self.story_exit_condition(id) {
                continue;
            }
            if !super::story_exit::matches_trigger(self, id, record) {
                continue;
            }
            if !self.story_exit_waiting(id) {
                eprintln!(
                    "kdrport pol: story exit {} restored as waiting for talk({})",
                    record.trigger, record.speaker
                );
                // После загрузки первый кадр может ещё не иметь тел отряда (расстановка/спавн
                // доезжают позже): первую проверку подхода откладываем, чтобы не принять
                // «бойца ещё нет на карте» за «подойти нельзя».
                self.story_exit_holds.push(super::story_exit::Hold {
                    trigger: id,
                    record,
                    notified: false,
                    next_check: self.story_exit_clock + super::story_exit::RESTORE_SETTLE_CHECKS,
                });
            }
        }
        let clock = self.story_exit_clock;
        self.story_exit_holds
            .iter_mut()
            .map(|hold| {
                let check = clock >= hold.next_check;
                if check {
                    // Следующий вопрос миру — примерно через треть секунды (20 кадров 60 Гц).
                    hold.next_check = clock + 20;
                }
                super::story_exit::Wait {
                    trigger: hold.trigger,
                    speaker: hold.record.speaker,
                    notified: hold.notified,
                    check,
                }
            })
            .collect()
    }

    /// Запустить исходный финал из ожидания (один раз) или снять ожидание. `fire == false` —
    /// снять молча: условие ложно либо уже начался выход/проигрыш.
    pub(super) fn resolve_story_exit(&mut self, id: TriggerId, fire: bool) -> bool {
        let Some(position) = self
            .story_exit_holds
            .iter()
            .position(|hold| hold.trigger == id)
        else {
            return false;
        };
        self.story_exit_holds.remove(position);
        if !fire {
            return false;
        }
        if !self.story_exit_condition(id) {
            return false;
        }
        let (fired, single_shot) = {
            let node = &self.triggers[id.index()];
            (node.fired, node.single_shot)
        };
        if fired && single_shot {
            return false;
        }
        self.fire_trigger(id);
        true
    }

    /// Настоящий разговор игрока с собеседником ожидающего финала: снять ожидание и запустить
    /// исходный акт. Возвращает `true`, если был запущен финал.
    pub(super) fn release_story_exit_for_talk(&mut self, target: &str) -> bool {
        let waiting: Vec<TriggerId> = self
            .story_exit_holds
            .iter()
            .filter(|hold| hold.record.speaker.eq_ignore_ascii_case(target))
            .map(|hold| hold.trigger)
            .collect();
        let mut fired = false;
        for id in waiting {
            fired |= self.resolve_story_exit(id, true);
        }
        fired
    }

    /// Пометить, что текст «поговорите с …» уже показан.
    pub fn mark_story_exit_notified(&mut self, id: TriggerId) {
        if let Some(hold) = self
            .story_exit_holds
            .iter_mut()
            .find(|hold| hold.trigger == id)
        {
            hold.notified = true;
        }
    }

    /// Поставить акт в очередь, которую разбирает владелец планировщика; зовут callback триггера и
    /// поля-обработчики [`super::quest`] (у оригинала одна очередь, `sub_5C2B60`).
    pub(super) fn push_fired(&mut self, fired: FiredAct) {
        self.pending.push(fired);
    }

    pub(super) fn set_quest_node(&mut self, id: QuestId, node: QuestNode) {
        self.quests[id.index()].node = node;
    }

    pub(super) fn quest_node_mut(&mut self, id: QuestId) -> &mut QuestNode {
        &mut self.quests[id.index()].node
    }

    /// Узлы предикатов, называющие один квест, по имени в нижнем регистре ≙ поиск имени в карте
    /// `QuestRef` сервера (`+128`) при публикации квеста.
    pub(super) fn quest_pred_leaves(&self, key: &str) -> Vec<CondId> {
        self.quest_pred_leaves.get(key).cloned().unwrap_or_default()
    }

    pub(super) fn build_quest_cond(&mut self, file: &str, owner: &str, expr: &CondExpr) -> CondId {
        let site = Where {
            file: file.to_owned(),
            owner: owner.to_owned(),
        };
        self.build_cond(&site, expr)
    }

    /// Тело одного `on <hook> :` в той же арене, что правая часть триггера, чтобы `REF_ACT` внутри
    /// проверялся тем же проходом.
    pub(super) fn push_quest_act(&mut self, file: &str, owner: &str, body: ActExpr) -> ActId {
        let id = ActId(self.acts.len() as u32);
        self.acts.push(ActBody {
            name: None,
            owner: owner.to_owned(),
            file: file.to_owned(),
            body,
        });
        id
    }

    pub(super) fn note_task_ref(&mut self, file: &str, owner: &str, name: &str) {
        self.unresolved.push(UnresolvedRef {
            file: file.to_owned(),
            owner: owner.to_owned(),
            name: name.to_owned(),
            kind: RefKind::Task,
        });
    }

    /// Дать объявлению объект, id и запись в таблице имён. ⚠️ **Один объект на ОБЪЯВЛЕНИЕ, а не на
    /// имя.** ≙ 32 фабрики `0x61FD20`…`0x621B80`: `operator new`, затем `sub_5CA620(server, obj)`
    /// `AddRef`ит объект в T3 {ПСК 0x620130, 0x5CA620}. Таблица имён — лишь второй, более слабый
    /// хозяин, поэтому дважды объявленное имя оставляет два живых объекта, каждый подписан на своё
    /// условие; схлопывание в один слот молча теряет один. {ДАН} `strigger kill_lil` объявлен в
    /// `__sys.act` и снова в `_trade_co.act` с разными условиями и актами, убийство `lil` запускает
    /// оба (остальные три коллизии — [`DuplicateName`]).
    fn declare(&mut self, file: &str, decl: &Decl) -> Option<ObjectId> {
        let raw = decl.name()?;
        let name = key(raw);
        let body = match decl {
            Decl::Counter(def) => {
                let initial = def.initial.map_or(COUNTER_INITIAL_DEFAULT, as_value);
                let id = CounterId(self.counters.len() as u32);
                self.counters
                    .push(CounterNode::declared(name.clone(), initial));
                Body::Counter(id)
            }
            Decl::Condition(_) => {
                // Узел-алиас: чтобы ссылке, сделанной до построения тела, было на что указывать. ⚠️
                // Реконструкция, не замер: у оригинала есть класс той же идеи — `PoL::QuestRef`, но
                // в корпусе у него только деструктор, `nullsub_1` и scalar-deleting stub (оболочка
                // без логики), и ничто не доказывает, что отложенный список несёт его (НЕ
                // УСТАНОВЛЕНО). Оригиналу заглушка-id не нужна: имя разрешается после разбора всего
                // каталога, когда настоящий объект уже есть.
                let id = self.push_cond(CondKind::Ref { target: None });
                Body::Condition(id)
            }
            Decl::Trigger(def) => {
                let id = TriggerId(self.triggers.len() as u32);
                self.triggers.push(TriggerNode {
                    name: def.name.clone(),
                    condition: None,
                    act: None,
                    single_shot: def.saved,
                    fired: false,
                });
                Body::Trigger(id)
            }
            Decl::Quest(def) => {
                let id = QuestId(self.quests.len() as u32);
                self.quests.push(QuestSlot {
                    name: def.name.clone(),
                    file: file.to_owned(),
                    def: def.clone(),
                    node: QuestNode::default(),
                });
                Body::Quest(id)
            }
            Decl::Act(def) => {
                let id = ActId(self.acts.len() as u32);
                self.acts.push(ActBody {
                    name: Some(name.clone()),
                    owner: def.name.clone(),
                    file: file.to_owned(),
                    body: def.action.clone(),
                });
                Body::Act(id)
            }
            Decl::Task(def) => {
                let id = TaskId(self.tasks.len() as u32);
                self.tasks.push(TaskSlot {
                    name: name.clone(),
                    file: file.to_owned(),
                    task: def.task.clone(),
                });
                Body::Task(id)
            }
        };
        Some(self.register(file, raw, name, decl.kind(), body))
    }

    /// Положить свежий объект в T3, имя — в таблицу.
    /// Id — от ОДНОГО общекампанного счётчика ({ДИЗ} `0x5CABC1` читает `server[0]`, `0x5CAC2A`
    /// увеличивает), так что номера не делятся между видами.
    /// Вектор плотный и растёт до `(id & 0xFFFFFF) + 1` {ПСК 0x5CA620}, здесь это просто `push`.
    fn register(
        &mut self,
        file: &str,
        raw: &str,
        name: String,
        kind: DeclKind,
        body: Body,
    ) -> ObjectId {
        let previous = self
            .names
            .get(&name)
            .and_then(|declared| declared.last().copied());
        let id = ObjectId(self.objects.len() as u32);
        self.objects.push(Object { kind, body });
        self.names.entry(name).or_default().push(id);
        if let Some(previous) = previous {
            self.duplicates.push(DuplicateName {
                file: file.to_owned(),
                name: raw.to_owned(),
                kind,
                previous: self.objects[previous.index()].kind,
            });
        }
        id
    }

    fn construct(&mut self, file: &str, decl: &Decl, object: Option<ObjectId>) {
        let body = object.map(|id| self.objects[id.index()].body);
        match (decl, body) {
            (Decl::Counter(def), Some(Body::Counter(id))) => {
                self.construct_counter(file, def, id);
            }
            (Decl::Condition(def), Some(Body::Condition(alias))) => {
                let site = Where {
                    file: file.to_owned(),
                    owner: def.name.clone(),
                };
                let root = self.build_cond(&site, &def.condition);
                self.conditions[alias.index()].kind = CondKind::Ref { target: Some(root) };
                self.subscribe_cond(root, Subscriber::Cond(alias));
            }
            (Decl::Trigger(def), Some(Body::Trigger(id))) => {
                self.construct_trigger(file, def, id);
            }
            // Анонимная `task = ...;` верхнего уровня: грамматика позволяет, данные не содержат.
            (Decl::Task(def), None) => self.tasks.push(TaskSlot {
                name: String::new(),
                file: file.to_owned(),
                task: def.task.clone(),
            }),
            (Decl::Quest(_), Some(Body::Quest(id))) => self.construct_quest(id, file),
            _ => {}
        }
    }

    fn construct_counter(&mut self, file: &str, def: &CounterDef, id: CounterId) {
        let site = Where {
            file: file.to_owned(),
            owner: def.name.clone(),
        };
        for clause in &def.clauses {
            let gate = self.build_cond(&site, &clause.condition);
            let node = &mut self.counters[id.index()];
            if clause.increment {
                node.inc_gate = Some(gate);
            } else {
                node.dec_gate = Some(gate);
            }
        }
        if def.disabled {
            // `counter disabled X` — в данных 0. Закрытый гейт — чтение «disabled» портом (флаг
            // может действовать только в `Inc`/`Dec` оригинала).
            let closed = self.push_cond(CondKind::Const(false));
            let node = &mut self.counters[id.index()];
            node.inc_gate = Some(closed);
            node.dec_gate = Some(closed);
        }
    }

    fn construct_trigger(&mut self, file: &str, def: &TriggerDef, id: TriggerId) {
        let site = Where {
            file: file.to_owned(),
            owner: def.name.clone(),
        };
        let root = self.build_cond(&site, &def.condition);
        let act = ActId(self.acts.len() as u32);
        self.acts.push(ActBody {
            name: None,
            owner: def.name.clone(),
            file: file.to_owned(),
            body: def.action.clone(),
        });

        let node = &mut self.triggers[id.index()];
        node.condition = Some(root);
        node.act = Some(act);
        node.single_shot = def.saved;
        self.subscribe_cond(root, Subscriber::Trigger(id));
    }

    /// Добавить узел условия в арену и проиндексировать по подходящему списку листьев. ⚠️ Узел
    /// отсюда НЕ получает [`ObjectId`], если не просило объявление. У оригинала каждый узел
    /// поддерева — `PoL::`-объект (фабрика зовёт `sub_5CA620`: номер и слот в векторе живых {ПСК
    /// 0x5CA620}), так же константный счётчик в сравнении. Порт нумерует только ОБЪЯВЛЕННЫЕ: номер
    /// видим лишь в сейве, безымянный узел не может ни столкнуться с именем, ни быть достигнут им.
    fn push_cond(&mut self, kind: CondKind) -> CondId {
        let id = CondId(self.conditions.len() as u32);
        match &kind {
            CondKind::Context { .. } => self.context_leaves.push(id),
            CondKind::Episode { .. } => self.episode_leaves.push(id),
            CondKind::Hero { .. } => self.hero_leaves.push(id),
            CondKind::Alive { .. } => self.alive_leaves.push(id),
            CondKind::Signal(_) => self.bus_leaves.push(BusLeaf::Cond(id)),
            CondKind::Quest { quest, .. } => self
                .quest_pred_leaves
                .entry(quest.to_ascii_lowercase())
                .or_default()
                .push(id),
            // Индекс условий по объекту задачи, который они держат.
            CondKind::Task {
                node: Some(node), ..
            } => self.task_pred_leaves.entry(node.0).or_default().push(id),
            _ => {}
        }
        self.conditions.push(CondNode::new(kind));
        id
    }

    pub(super) fn subscribe_cond(&mut self, source: CondId, subscriber: Subscriber) {
        self.conditions[source.index()].subscribers.push(subscriber);
    }

    fn note_unresolved(&mut self, site: &Where, name: &str, kind: RefKind) {
        self.unresolved.push(UnresolvedRef {
            file: site.file.clone(),
            owner: site.owner.clone(),
            name: name.to_owned(),
            kind,
        });
    }

    /// Построить поддерево условия и провести подписки ≙ диспетчер `sub_5DA780` и зовомые им
    /// конструкторы (каждый подписывается на свои входы).
    fn build_cond(&mut self, site: &Where, expr: &CondExpr) -> CondId {
        match expr {
            CondExpr::And(left, right) => {
                let left = self.build_cond(site, left);
                let right = self.build_cond(site, right);
                let id = self.push_cond(CondKind::And { left, right });
                self.subscribe_cond(left, Subscriber::Cond(id));
                self.subscribe_cond(right, Subscriber::Cond(id));
                id
            }
            CondExpr::Or(left, right) => {
                let left = self.build_cond(site, left);
                let right = self.build_cond(site, right);
                let id = self.push_cond(CondKind::Or { left, right });
                self.subscribe_cond(left, Subscriber::Cond(id));
                self.subscribe_cond(right, Subscriber::Cond(id));
                id
            }
            CondExpr::Verb(verb) => self.build_cond_verb(site, verb),
            CondExpr::Test { left, compare } => match compare {
                Some((op, right)) => {
                    let left = self.build_operand(site, left);
                    let right = self.build_operand(site, right);
                    let id = self.push_cond(CondKind::Compare {
                        op: *op,
                        left,
                        right,
                    });
                    self.counters[left.index()].subscribers.push(id);
                    self.counters[right.index()].subscribers.push(id);
                    id
                }
                None => self.build_bare_name(site, left),
            },
        }
    }

    /// Одна сторона сравнения.
    /// Литерал становится собственным счётчиком — как у оригинала: обе стороны читаются через
    /// v-table `Counter`, обе обязаны быть объектами (рекон §2.5).
    fn build_operand(&mut self, site: &Where, operand: &Operand) -> CounterId {
        match operand {
            Operand::Int(value) => {
                let id = CounterId(self.counters.len() as u32);
                self.counters.push(CounterNode::constant(as_value(*value)));
                id
            }
            Operand::Ident(name) => match self.counter_by_name(name) {
                Some(id) => id,
                None => {
                    self.note_unresolved(site, name, RefKind::Counter);
                    let id = CounterId(self.counters.len() as u32);
                    self.counters.push(CounterNode::constant(0));
                    id
                }
            },
        }
    }

    /// Узел предиката задачи (`62D5D0`): условие строит и держит НАСТОЯЩИЙ объект задачи тем же
    /// [`Self::build_task`], что поля `task :` квестов.
    /// Без него `completed/notcompleted(...)` навсегда false,
    /// и живые триггеры (`we_wiiiiin`, вербовка Тони, интервалы транспорта) стоят на мёртвом предикате.
    fn task_pred(&mut self, site: &Where, pred: TaskPred, verb: &CondVerb) -> CondKind {
        let task = match verb.args.first() {
            Some(Arg::Task(task)) => task.clone(),
            _ => TaskExpr { parts: Vec::new() },
        };
        let node = self.build_task(&task, &site.owner, &site.file);
        // Объект условия — не собственность квеста, и никто не включит его в
        // `Quest::recalcEnabled`: рождается включённым. Иначе published-state стоит в NotCompleted
        // вечно, и 15 живых eliminate-условий кампании мертвы.
        if let Some(node) = node {
            self.task_nodes[node.index()].condition_owned = true;
            self.task_set_enabled(node, true);
        }
        CondKind::Task { pred, task, node }
    }

    /// Голое имя (или голое число) на месте условия — `REF_COND`, токен 84.
    fn build_bare_name(&mut self, site: &Where, operand: &Operand) -> CondId {
        match operand {
            Operand::Int(value) => self.push_cond(CondKind::Const(*value != 0)),
            Operand::Ident(name) => match self.condition_by_name(name) {
                Some(target) => {
                    let id = self.push_cond(CondKind::Ref {
                        target: Some(target),
                    });
                    self.subscribe_cond(target, Subscriber::Cond(id));
                    id
                }
                None => {
                    self.note_unresolved(site, name, RefKind::Condition);
                    self.push_cond(CondKind::Const(false))
                }
            },
        }
    }

    fn build_cond_verb(&mut self, site: &Where, verb: &CondVerb) -> CondId {
        let first = verb.ident(0).unwrap_or_default().to_ascii_lowercase();
        let second = verb.ident(1).map(str::to_ascii_lowercase);
        let kind = match verb.kind {
            CondVerbKind::CompletedQuest => self.quest_pred(site, QuestPred::Completed, &first),
            CondVerbKind::FailedQuest => self.quest_pred(site, QuestPred::Failed, &first),
            CondVerbKind::StartedQuest => self.quest_pred(site, QuestPred::Started, &first),
            CondVerbKind::PassedQuest => self.quest_pred(site, QuestPred::Passed, &first),
            CondVerbKind::NotStartedQuest => self.quest_pred(site, QuestPred::NotStarted, &first),
            CondVerbKind::CompletedTask => self.task_pred(site, TaskPred::Completed, verb),
            CondVerbKind::FailedTask => self.task_pred(site, TaskPred::Failed, verb),
            CondVerbKind::NotCompletedTask => self.task_pred(site, TaskPred::NotCompleted, verb),
            CondVerbKind::Hero => CondKind::Hero {
                name: first,
                negated: false,
            },
            CondVerbKind::NoHero => CondKind::Hero {
                name: first,
                negated: true,
            },
            CondVerbKind::Alive => CondKind::Alive {
                name: first,
                negated: false,
            },
            CondVerbKind::Dead => CondKind::Alive {
                name: first,
                negated: true,
            },
            CondVerbKind::Episode => CondKind::Episode {
                number: verb.int(0).map_or(0, as_value),
            },
            CondVerbKind::Context => CondKind::Context {
                level: first,
                phase: verb.int(1).map(as_value),
            },
            CondVerbKind::OnKill => signal(SignalKind::Kill, first, second),
            CondVerbKind::OnDead => signal(SignalKind::Dead, first, second),
            CondVerbKind::OnUse => signal(SignalKind::Use, first, second),
            CondVerbKind::OnTalk => signal(SignalKind::Talk, first, second),
            CondVerbKind::OnStartTurn => signal(SignalKind::StartTurn, first, second),
            CondVerbKind::OnEndTurn => signal(SignalKind::EndTurn, first, second),
            CondVerbKind::OnLeaveLevel => signal(SignalKind::LeaveLevel, first, second),
        };
        self.push_cond(kind)
    }

    /// Узел предиката квеста, плюс запись, если названного квеста нет.
    /// Узел строится в любом случае: что отвечает неизвестный квест, решает машина квеста, не этот
    /// проход.
    fn quest_pred(&mut self, site: &Where, pred: QuestPred, quest: &str) -> CondKind {
        if self.quest_by_name(quest).is_none() {
            self.note_unresolved(site, quest, RefKind::Quest);
        }
        CondKind::Quest {
            pred,
            quest: quest.to_owned(),
        }
    }

    /// Проверить каждый `REF_ACT` по таблице имён. Разрешение — во время работы через
    /// [`Self::act_by_name`]; проход нужен, чтобы висящее имя НАХОДИЛОСЬ при загрузке. ⚠️
    /// Послеразборный проход оригинала не только проверяет, но и ПОДСТАВЛЯЕТ: зовёт `sub_5CA0D0` на
    /// найденном `sub_5C97D0` {ПСК 0x5C8420:225..265}. Что она делает — НЕ УСТАНОВЛЕНО (Hex-Rays:
    /// varargs-рекурсия по связному списку, шаблонный обход). Пока не прочитано, подстановка по
    /// имени во время работы — честная замена.
    fn resolve_act_refs(&mut self) {
        let mut missing = Vec::new();
        for act in &self.acts {
            let owner = act.owner.clone();
            let mut names = Vec::new();
            collect_act_refs(&act.body, &mut names);
            for name in names {
                if self.act_by_name(&name).is_none() {
                    missing.push((act.file.clone(), owner.clone(), name));
                }
            }
        }
        for (file, owner, name) in missing {
            self.unresolved.push(UnresolvedRef {
                file,
                owner,
                name,
                kind: RefKind::Act,
            });
        }
    }
}

/// Объявление сигнального листа.
/// Отсутствующий ключ совпадает с любой эмиссией: правило оригинала для `on_leave_level` с пустой
/// строкой и единственно возможное для сигнала без аргументов.
fn signal(kind: SignalKind, key: String, who: Option<String>) -> CondKind {
    CondKind::Signal(SignalSpec { kind, key, who })
}

/// Каждое имя `REF_ACT` внутри одного тела акта в порядке исходника.
fn collect_act_refs(expr: &ActExpr, out: &mut Vec<String>) {
    match expr {
        ActExpr::Parallel(left, right) | ActExpr::Sequential(left, right) => {
            collect_act_refs(left, out);
            collect_act_refs(right, out);
        }
        ActExpr::Ref(reference) => out.push(reference.name.clone()),
        ActExpr::Verb(verb) => {
            for arg in &verb.args {
                if let Arg::Act(nested) = arg {
                    collect_act_refs(nested, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod transit_tests {
    use super::super::parse::parse_str;
    use super::RegistryBuilder;

    fn registry(source: &str) -> super::Registry {
        let mut builder = RegistryBuilder::new();
        builder.add_file("probe.act", parse_str(source));
        builder.build()
    }

    #[test]
    fn a_bare_context_trigger_with_a_two_argument_movie_marks_a_transit_map() {
        let registry = registry(
            "strigger go_highcity = context(lift_temp,0) : movie(episode2,lift).\n\
             strigger go_skycity = context(hall_temp,0) : movie(episode3,hall).\n",
        );
        assert_eq!(
            registry.transit_film("lift_temp"),
            Some(("episode2".to_owned(), "lift".to_owned()))
        );
        assert_eq!(
            registry.transit_film("HALL_TEMP"),
            Some(("episode3".to_owned(), "hall".to_owned()))
        );
        assert_eq!(registry.transit_film("lift"), None);
    }

    #[test]
    fn a_guarded_trigger_or_a_movie_with_a_tail_is_not_a_transit() {
        let registry = registry(
            "strigger a = context(final) & done = 1 : movie(add_final,pd).\n\
             strigger b = context(bar,0) : wait(3) & movie(episode4,dock).\n\
             strigger c = context(dock,0) : movie(add_final).\n",
        );
        for level in ["final", "bar", "dock"] {
            assert_eq!(registry.transit_film(level), None, "{level}");
        }
    }
}
