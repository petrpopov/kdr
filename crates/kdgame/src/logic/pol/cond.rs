//! `PoL::Condition` и подклассы: узлы графа подписок.
//!
//! # Решение, ради которого модуль существует: тика нет
//!
//! У `PoL::Trigger` 8 слотов vtable, у `PoL::Condition` 10, у `PoL::Counter` 13, и **ни один — не
//! Update/Tick/Step**. Каждый узел подписывается на списки уведомлений своих входов в конструкторе,
//! а изменение ПРОТАЛКИВАЕТСЯ вверх: лист сдвинулся, родители пересчитались, триггер наверху
//! сработал — всё внутри вызова, сдвинувшего лист. ⛔ «Раз в кадр обойти все триггеры и вывести
//! условие заново» — не оптимизация, а другой язык: сигнал — импульс, идущий вверх и обратно вниз
//! внутри одного вызова ([`super::signal`]); опрос пропустил бы все.
//!
//! # Три булева, а не одно
//!
//! ```text
//! +16  initial          value Init returns to
//! +17  internal_state   the raw computed value -- ALWAYS updated
//! +18  state            the published value -- updated only while enabled
//! +19  enabled
//! ```
//!
//! Родители читают `internal_state` ребёнка (`0x62BA50` читает `+17`), а `Trigger` и гейты
//! счётчиков — опубликованное `state` (`+18`). Слияние в одно поле молча отключит
//! `enable_counter`/`disable_counter` и изменит то, что публикует загрузка сейва.

use super::counter::CounterId;
use super::registry::{QuestId, Registry, TriggerId};
use super::signal::SignalSpec;
use super::task::{TaskNodeId, TaskState};
use crate::logic::pol::ast::{RelOp, TaskExpr};

/// Индекс узла условия в арене условий [`Registry`] (почему не хранится упакованный id оригинала —
/// см. [`super::counter::CounterId`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CondId(pub(super) u32);

impl CondId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Кого извещать, когда условие публикует новое состояние ≙ узел интрузивного списка `+12`.
/// Оригинал хранит `boost::function<void(bool)>` на подписчика, порт — личность подписчика
/// (все подписчики — либо другое условие, либо триггер).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subscriber {
    /// Родительское условие: `AndCondition` / `OrCondition` / алиас именованного условия.
    Cond(CondId),
    /// Триггер ≙ подписка, которую ставит конструктор `Trigger`.
    Trigger(TriggerId),
    /// `depends_on` квеста ≙ `Quest::setEnabled`, `sub_625A50`, который конструктор квеста вешает
    /// на условие по `Quest+40`.
    QuestEnabled(QuestId),
    /// `remind` квеста ≙ `sub_625CD0` на условии по `Quest+36`.
    QuestRemind(QuestId),
}

/// Предикат квеста; все пять отвечает [`Registry::quest_predicate`](super::quest), там формулы и
/// доказательство.
/// ⚠️ `passed` ≠ `completed`: `completed` — строго состояние `Completed`, `passed` — «закончен с
/// любым исходом» (от разницы зависят 52 условия кампании); и `passed` — не СОСТОЯНИЕ `Passed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuestPred {
    /// `completed(<quest>)` — токен 73.
    Completed,
    /// `failed(<quest>)` — токен 74.
    Failed,
    /// `started(<quest>)` — токен 75.
    Started,
    /// `passed(<quest>)` — токен 76.
    Passed,
    /// `not_started(<quest>)` — токен 77.
    NotStarted,
}

/// Предикат задачи: `completed`/`notcompleted`/`failed` над ВЫРАЖЕНИЕМ задачи — объект задачи
/// строит само условие (`62D5D0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskPred {
    /// `completed(<task>)` — токен 89.
    Completed,
    /// `failed(<task>)` — токен 90.
    Failed,
    /// `notcompleted(<task>)` — токен 91.
    NotCompleted,
}

/// Что считает узел условия: по варианту на класс, которые строит диспетчер `sub_5DA780`, плюс
/// [`Self::Const`] (у оригинала аналога нет).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CondKind {
    /// `a & b` ≙ `PoL::AndCondition`, тип 8, callback `0x62BA50`.
    /// Памяти о прошлом нет: callback перечитывает текущий `internal_state` обоих детей
    /// («оба случились когда-то» опровергнуто чтением callback).
    And { left: CondId, right: CondId },
    /// `a | b` ≙ `PoL::OrCondition`, тип 13, callback `0x62B750`.
    Or { left: CondId, right: CondId },
    /// `nturns >= 5` ≙ `PoL::CompareCondition`, тип 9, `0x62F510`.
    /// Обе стороны — счётчики всегда (литерал заворачивается в константный счётчик: операнды
    /// читаются через v-table `Counter`, слот 10).
    /// Сравнение ЗНАКОВОЕ (`setg`/`setl`/`setge`/`setle`, не `seta`/`setb`).
    Compare {
        op: RelOp,
        left: CounterId,
        right: CounterId,
    },
    /// `context(<level>[, <phase>])` ≙ `PoL::ContextCondition`, тип 10. Второй аргумент — ФАЗА, не
    /// эпизод и не номер входа; оригинал хранит `int` и сравнивает с `-1` как «опущен».
    Context { level: String, phase: Option<i32> },
    /// `episode(N)` ≙ `PoL::EpisodeCondition`; в данных 0 вхождений.
    Episode { number: i32 },
    /// `hero(X)` / `nohero(X)` ≙ `PoL::HeroCondition`, один класс с флагом инверсии. Правило
    /// `sub_5E31A0` (токен 85) → фабрика `sub_620BE0` и `sub_5E5BF0` (токен 86) → `sub_620F60`
    /// зовут ctor `sub_62D110(имя, флаг)` с флагом `+32`: 1 = `hero`, 0 = `nohero`; начальное
    /// значение — `флаг == 0` в ctor базы `sub_62F650` (`hero` рождается false, `nohero` true).
    /// Класс подписан на шину TaskDatabase ТРИЖДЫ с ключом X (`sub_5CED20(bus, …, имя, kind)` в
    /// `sub_62D110`):
    /// * **kind 9 и kind 8** — «состав отряда изменился» (эмиттер `sub_556470`, наблюдатель
    ///   `SSceneMgrImp`, case 3: байт payload+4 выбирает kind 8 «покинул» / kind 9 «вступил»; ключ
    ///   — sys_name бойца, dword-запись — его entity-id). Обработчик `sub_62D510` событию НЕ
    ///   доверяет: резолвит X по entity-id (`sub_5C6A30` = таблица сущностей уровня) и перечитывает
    ///   сторону — `sub_516670(e) == 4`. Истина — «тело X сейчас на стороне игрока (код 4)», живое
    ///   состояние, а не список имён.
    /// * **kind 1 = `on_dead(X)`** — обработчик `sub_62D4E0` кладёт `result = (флаг == 0)` БЕЗ
    ///   перечитывания мира: смерть X всегда роняет `hero(X)` и поднимает `nohero(X)`, кто бы ни
    ///   убил (порт — [`Registry::set_alive`]). Зеркало `heroes` порта кормят вступление/уход
    ///   (`enter_level` из состава отряда, акты `add_hero`/`remove_hero`/`force_add_hero`) —
    ///   события, которыми у оригинала ходят kind 8/9.
    Hero { name: String, negated: bool },
    /// `alive(X)` / `dead(X)` ≙ `PoL::AliveCondition`, тип 7, один класс с флагом инверсии.
    /// Оригинал зеркалит живость сущности в свой байт по подписке и сущность не опрашивает; так же
    /// порт ([`Registry::set_alive`]).
    Alive { name: String, negated: bool },
    /// Один из шести `on_*` сигналов; не выводится заново, только [`Registry::signal`] и только на
    /// длину одного импульса.
    Signal(SignalSpec),
    /// `completed`/`failed`/`started`/`passed`/`not_started` по квесту ≙ `PoL::QuestCondition`,
    /// v-table `0x69A524`, вычисляется `sub_62DFA0`; пересчитывается, когда названный квест
    /// публикует новое
    /// состояние; необъявленный квест читается как `not_started` и только.
    Quest { pred: QuestPred, quest: String },
    /// `completed`/`failed`/`notcompleted` по выражению задачи ≙ `PoL::TaskCondition`: `62D5D0`
    /// строит и держит НАСТОЯЩИЙ объект задачи (той же фабрикой, что поля `task :` квестов),
    /// подписывается на смену его состояния и сравнивает published-state с кодом предиката;
    /// callback `62D840` повторяет сравнение при каждой публикации. `node` — построенный объект
    /// (`None` = пустое выражение: нет объекта — нет завершения, `notcompleted` истинно). Без этого
    /// условие было бы вечно false и блокировало финал (`we_wiiiiin`), вербовку Тони и транспорт.
    Task {
        pred: TaskPred,
        task: TaskExpr,
        node: Option<TaskNodeId>,
    },
    /// Голое имя на месте условия — `REF_COND`, токен 84: истина узла = истина названного условия;
    /// в данных 0 вхождений (`condition` нигде не объявляется).
    Ref { target: Option<CondId> },
    /// Константа. **У оригинала аналога нет**; порт использует её дважды: закрытый гейт `counter
    /// disabled X` (в данных 0 вхождений) и имя, не разрешившееся ни во что: записывается в
    /// [`Registry::unresolved`] и делается навсегда FALSE. ОТСТУПЛЕНИЕ: у оригинала неизвестное имя
    /// даёт NULL-указатель (`sub_5C97D0` пишет `*a1 = 0`, когда `lower_bound` попал на `end` или
    /// другую строку {ПСК}), а callback `AndCondition` читает NULL-ребёнка как TRUE ({ПСК
    /// 0x62BA50}: `if (left == 0 || left->internal_state != 0)`) — опечатка молча ВЫПОЛНЯЛА бы
    /// триггер. Порт делает её ложью и записывает.
    Const(bool),
}

/// Один узел условия ≙ `PoL::Condition`, конструктор `0x62F650`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondNode {
    pub kind: CondKind,
    pub initial: bool,
    /// `+17` — «сырое» вычисленное значение, ведётся всегда.
    pub internal: bool,
    /// `+18` — опубликованное значение; его читают триггеры и гейты счётчиков.
    pub state: bool,
    /// `+19` — конструктор ставит 1.
    pub enabled: bool,
    /// `+12`, список уведомлений в порядке подписки.
    pub(super) subscribers: Vec<Subscriber>,
}

impl CondNode {
    pub(super) fn new(kind: CondKind) -> Self {
        Self {
            kind,
            initial: false,
            internal: false,
            state: false,
            enabled: true,
            subscribers: Vec::new(),
        }
    }
}

/// Шесть операторов сравнения, знаковые ≙ таблица переходов `0x62F5B4`.
/// ⚠️ `=` в условии — `==`, не присваивание: токен `EQUAL_COND` (80) → опкод 4 = `sete`.
#[must_use]
pub fn compare(op: RelOp, left: i32, right: i32) -> bool {
    match op {
        RelOp::Greater => left > right,
        RelOp::Less => left < right,
        RelOp::GreaterEqual => left >= right,
        RelOp::LessEqual => left <= right,
        RelOp::Equal => left == right,
        RelOp::NotEqual => left != right,
    }
}

impl Registry {
    #[must_use]
    pub fn condition(&self, id: CondId) -> &CondNode {
        &self.conditions[id.index()]
    }

    /// ОПУБЛИКОВАННОЕ значение — то, что видят триггер и гейт счётчика ≙ `+18`.
    #[must_use]
    pub fn cond_state(&self, id: CondId) -> bool {
        self.conditions[id.index()].state
    }

    /// СЫРОЕ значение — то, что читает родитель `And`/`Or` ≙ `+17`.
    #[must_use]
    pub fn cond_internal(&self, id: CondId) -> bool {
        self.conditions[id.index()].internal
    }

    /// Вычислить, каким должно быть значение узла сейчас.
    /// `None` — не выводится здесь: сигнал, значение которого задаёт только импульс. Предикаты
    /// задач ВЫВОДИМЫ (читают published-state объекта задачи,
    /// которым владеет условие). В обоих случаях узел остаётся как был, а не молча false.
    #[must_use]
    fn cond_derive(&self, id: CondId) -> Option<bool> {
        match &self.conditions[id.index()].kind {
            CondKind::And { left, right } => {
                Some(self.cond_internal(*left) && self.cond_internal(*right))
            }
            CondKind::Or { left, right } => {
                Some(self.cond_internal(*left) || self.cond_internal(*right))
            }
            CondKind::Compare { op, left, right } => Some(compare(
                *op,
                self.counter_value(*left),
                self.counter_value(*right),
            )),
            CondKind::Context { level, phase } => Some(
                !self.context_left
                    && self.level().eq_ignore_ascii_case(level)
                    && phase.is_none_or(|wanted| wanted == self.phase()),
            ),
            CondKind::Episode { number } => Some(self.episode() == *number),
            CondKind::Hero { name, negated } => Some(self.is_hero(name) != *negated),
            CondKind::Alive { name, negated } => Some(self.is_alive(name) != *negated),
            CondKind::Ref { target } => Some(target.is_some_and(|id| self.cond_internal(id))),
            CondKind::Const(value) => Some(*value),
            CondKind::Quest { pred, quest } => Some(self.quest_predicate(*pred, quest)),
            // ≙ `62D5D0`: сравнение PUBLISHED-состояния (`_enabled` гейтит публикацию:
            // «забанкованный» при выключенной задаче факт виден условию только после включения, как
            // у оригинала).
            CondKind::Task { pred, node, .. } => Some(match pred {
                TaskPred::Completed => node
                    .is_some_and(|task| self.task_node(task).published() == TaskState::Completed),
                TaskPred::NotCompleted => !node
                    .is_some_and(|task| self.task_node(task).published() == TaskState::Completed),
                TaskPred::Failed => {
                    node.is_some_and(|task| self.task_node(task).published() == TaskState::Failed)
                }
            }),
            CondKind::Signal(_) => None,
        }
    }

    /// Пересчитать узел и опубликовать, если сдвинулся ≙ callback `onChildChanged`: `0x62BA50`
    /// (and), `0x62B750` (or), `0x62F4F0` (compare).
    pub fn cond_recompute(&mut self, id: CondId) {
        if let Some(value) = self.cond_derive(id) {
            self.cond_set_internal(id, value);
        }
    }

    /// Записать `internal` и, только пока включён, опубликовать и уведомить ≙ общий хвост callback.
    pub(super) fn cond_set_internal(&mut self, id: CondId, value: bool) {
        {
            let node = &mut self.conditions[id.index()];
            if node.internal == value {
                return;
            }
            node.internal = value;
            if !node.enabled {
                return;
            }
            node.state = value;
        }
        self.notify_cond(id, value);
    }

    /// Вверх и сразу вниз, обе половины уведомляются ≙ тело обработчика сигнала `0x62E2A0`.
    /// Триггер, разбуженный передним фронтом, ставит акт в очередь до отправки заднего.
    pub(super) fn cond_pulse(&mut self, id: CondId) {
        self.cond_set_internal(id, true);
        self.cond_set_internal(id, false);
    }

    /// Включить/выключить публикацию ≙ хуки v-table 8 и 9.
    /// ⚠️ Реконструкция: рекон перечислил хуки, тела не читал. Измерена форма, которой они служат:
    /// `internal` считается безусловно, `state` следует за ним только пока включён, и повторное
    /// включение обязано переопубликовать — `Condition::Load` (`0x62F730`) явно уведомляет, когда
    /// загруженный `enabled` отличается.
    pub fn cond_set_enabled(&mut self, id: CondId, enabled: bool) {
        let value = {
            let node = &mut self.conditions[id.index()];
            if node.enabled == enabled {
                return;
            }
            node.enabled = enabled;
            if !enabled || node.state == node.internal {
                return;
            }
            node.state = node.internal;
            node.internal
        };
        self.notify_cond(id, value);
    }

    /// Обойти список уведомлений ≙ `0x6295B0`.
    /// Порядок подписки важен: оригинал обходит интрузивный список с push-back, подписчики идут в
    /// порядке конструкторов = порядке разбора `.act`;
    /// другой порядок — другой порядок сработавших актов на одно событие.
    fn notify_cond(&mut self, id: CondId, value: bool) {
        let subscribers = self.conditions[id.index()].subscribers.clone();
        for subscriber in subscribers {
            match subscriber {
                Subscriber::Cond(parent) => self.cond_recompute(parent),
                Subscriber::Trigger(trigger) => self.trigger_notify(trigger, value),
                Subscriber::QuestEnabled(quest) => self.quest_set_enabled(quest, value),
                Subscriber::QuestRemind(quest) => self.quest_on_remind(quest, value),
            }
        }
    }

    /// Посчитать все условия один раз, тихо, дети раньше родителей ≙ проход `Init` в конструкторе:
    /// для `CompareCondition` `0x62F500` → `0x62F510(this, 0)` (ноль = «не уведомлять»).
    /// Порядок «ребёнок раньше родителя» даёт порядок создания: родитель не строится раньше детей,
    /// чьи id хранит.
    ///
    /// ⚠️ Исключение из этого порядка — узел-алиас `condition X = …;` (`Decl::Condition` в
    /// `registry.rs`): порт заводит его ДО тела, чтобы ранним ссылкам было на что указывать, и
    /// алиас стоит РАНЬШЕ своего корня. Один проход по возрастанию оставлял алиас с ещё не
    /// посчитанным корнем (`false`), а корень, который потом не меняется (`1`, `alive(chill)`,
    /// `hero(x)`), его уже не будил: `condition g = 1;` навсегда ложно. У оригинала такого нет — имя
    /// разрешается после разбора всего каталога, на готовый объект. `{ВЫВ ПОРТА}` проход
    /// повторяется, пока что-то меняется (алиасов в цепочке немного: проходов два-три).
    pub(super) fn cond_init_all(&mut self) {
        for _ in 0..=self.conditions.len() {
            let mut changed = false;
            for index in 0..self.conditions.len() {
                let id = CondId(index as u32);
                if let Some(value) = self.cond_derive(id) {
                    let node = &mut self.conditions[index];
                    changed |= node.internal != value;
                    node.internal = value;
                    if node.enabled {
                        node.state = value;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Вход на уровень или смена фазы: пересчитать все `context(...)` С уведомлением — так и должен
    /// срабатывать `strigger start_game = context(h_house,0) & hero(player) : ...`, не от кадра, а
    /// от смены уровня.
    pub fn set_context(&mut self, level: &str, phase: i32) {
        self.store_context(&level.to_ascii_lowercase(), phase);
        let nodes = self.context_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    /// Акт `phase(N)` посреди уровня ≙ событие шины kind 13: `sub_54BFD0` → наблюдатель
    /// `sub_556470` case 2 → `sub_5C2450` → `sub_5D02A0` (`sub_5CFB20(this, 13)`). `{ПСК}` ctor
    /// `sub_62E6C0` подписывает на kind 13 (`sub_62EAB0` → `sub_62EB50(1)`) ТОЛЬКО `context(L, фаза)`
    /// с фазой (`this+32 != -1`); флаг ухода `+36` не трогается. Без этого `context(plaza,0)` после
    /// `phase(1)` оставался истинным, а `context(plaza,1)` ложным до следующего входа на карту:
    /// проводник ВЗ говорил реплику Фича и не брал пароль.
    pub fn change_phase(&mut self, phase: i32) {
        self.phase = phase;
        let nodes: Vec<CondId> = self
            .context_leaves()
            .iter()
            .copied()
            .filter(|id| {
                matches!(
                    self.conditions[id.index()].kind,
                    CondKind::Context { phase: Some(_), .. }
                )
            })
            .collect();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    /// Уход с уровня: все `context(...)` падают в ложь С уведомлением ≙ `sub_62EAA0` на kind 11.
    /// Без этого `(context(a) | context(b))` при переходе a -> b не падает и `trigger` не берёт
    /// фронт: тела, пересозданные из шаблона карты, не убираются повторно.
    pub fn leave_context(&mut self) {
        self.context_left = true;
        let nodes = self.context_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    /// Добавить/убрать персонажа в то, что проверяет `hero(X)`.
    /// Ключ нормализуется один раз в `Registry::store_hero`; нормализация ещё и здесь скрывала,
    /// что само хранилище её не делает.
    pub fn set_hero(&mut self, name: &str, present: bool) {
        self.store_hero(name, present);
        let nodes = self.hero_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    /// Отразить живость сущности в `alive(X)` / `dead(X)`. Все живы, пока не сказано иное
    /// (`dead(stream)` в начале игры должно быть false). Смерть ОДНОВРЕМЕННО роняет `hero(X)`:
    /// `PoL::HeroCondition` подписан на ту же эмиссию kind 1 — третья подписка ctor `sub_62D110`
    /// (ключ = имя X), обработчик `sub_62D4E0` кладёт `hero := false` / `nohero := true` без
    /// перечитывания мира. Потребитель — `_rejoining.act`: `trigger team_X_out = nohero(X) &
    /// X_in_team > 0 : inc(X_angry)` обязан сработать и на гибель X, не только на `remove_hero`.
    /// Возвращение к жизни героя НЕ поднимает: у оригинала `hero` поднимается только событием
    /// состава (kind 9) с перечитыванием стороны — в порту `enter_level`/`apply_hero_verb`.
    pub fn set_alive(&mut self, name: &str, alive: bool) {
        self.store_alive(name, alive);
        let nodes = self.alive_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
        if !alive {
            // ≙ подписка `sub_62D110` на kind 1 и обработчик `sub_62D4E0`.
            self.set_hero(name, false);
        }
    }
}
