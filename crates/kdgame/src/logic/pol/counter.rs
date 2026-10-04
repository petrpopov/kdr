//! `PoL::UsualCounter` — целочисленные листья графа условий. Счётчик — единственное изменяемое
//! значение языка: `inc(nturns)`, `reset(nturns)`, `add(money, 100)` пишут, `nturns >= 5` читает.
//! Он же единственный лист, изменение которого игра пушит в граф без события: акт пишет счётчик,
//! тот извещает подписчиков, и триггер может сработать внутри этого вызова.
//!
//! # Чего здесь НЕТ
//!
//! САМИХ актов `inc`/`dec`/`reset`/`add`/`pulse` — они дело интерпретатора актов. Модуль — носитель
//! значения плюс уведомление, через которое акты обязаны идти (писать поле мимо графа нельзя).
//!
//! # Раскладка оригинала (для сверки)
//!
//! ```text
//! +12  notification list, NotifyFn<void(int)>
//! +16  value    (i32, Save/Load write exactly this)
//! +20  initial  (i32, Init: value = initial)
//! +24  Condition* — permission to inc (its published state is read)
//! +28  Condition* — permission to dec
//! ```

use super::cond::CondId;
use super::registry::Registry;

/// Значение, с которого начинает голое `counter X;`.
/// ⚠️ ВЫВОД рекона, не замер: `Init` (`0x62BEB0`) — `value(+16) = initial(+20)`, а объявление без
/// `= N` не даёт конструктору другого источника для `+20`.
/// Все 111 счётчиков кампании объявлены голыми, отличить 0 от чего-то иного нечем.
pub const COUNTER_INITIAL_DEFAULT: i32 = 0;

/// Где порт хранит тело счётчика — индекс в арене счётчиков [`Registry`]. ⚠️ Не идентичность
/// объекта: она — [`super::registry::ObjectId`] от общекампанного счётчика ({ДИЗ} `0x5CABC1` читает
/// `server[0]`, `0x5CAC2A` увеличивает). В старших битах id — тег вида, который `sub_5CA620` снова
/// маскирует — {ДИЗ} `0x5CABCA or edi, 0x4000000`, единственное вхождение константы в образе, так
/// что тег счётчика НЕ УСТАНОВЛЕН (упакованное `(type_id << 24) | index`, тип 21 для `UsualCounter`
/// и 20 для `RefCounter` — {ПСК} по раскладке, не по инструкции записи). Порт не хранит ни тега, ни
/// упакованной формы: наблюдать их можно только в файле сейва.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CounterId(pub(super) u32);

impl CounterId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Один счётчик ≙ `PoL::UsualCounter`, v-table `0x69A420`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterNode {
    /// Объявленное имя в нижнем регистре; `None` у анонимных счётчиков, в которые сравнение
    /// заворачивает литерал (оригинал строит их тоже, под именами `<owner>:left` и
    /// `<owner>:right`): обе стороны сравнения читаются через v-table `Counter`.
    pub name: Option<String>,
    pub value: i32,
    pub initial: i32,
    /// `+24` — `inc` разрешён, пока опубликованное состояние этого условия истинно.
    /// `None` = нулевой указатель оригинала, который его `And` читает как ИСТИНУ: «всегда можно».
    pub inc_gate: Option<CondId>,
    /// `+28` — то же для `dec`.
    pub dec_gate: Option<CondId>,
    /// `+12`, список уведомлений.
    /// Подписываются только сравнения: у `NotifyFn<void(int)>` один исполнитель,
    /// `CompareCondition`.
    pub(super) subscribers: Vec<CondId>,
}

impl CounterNode {
    pub(super) fn declared(name: String, initial: i32) -> Self {
        Self {
            name: Some(name),
            value: initial,
            initial,
            inc_gate: None,
            dec_gate: None,
            subscribers: Vec::new(),
        }
    }

    /// Счётчик, в который сравнение заворачивает литерал; писателей нет, значение не меняется.
    pub(super) fn constant(value: i32) -> Self {
        Self {
            name: None,
            value,
            initial: value,
            inc_gate: None,
            dec_gate: None,
            subscribers: Vec::new(),
        }
    }
}

impl Registry {
    /// ≙ слот 10, `0x5164E0`.
    #[must_use]
    pub fn counter_value(&self, id: CounterId) -> i32 {
        self.counters[id.index()].value
    }

    /// Значение, к которому возвращает `Init` ≙ слот 12, `0x4FB390`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn counter_initial(&self, id: CounterId) -> i32 {
        self.counters[id.index()].initial
    }

    /// Записать счётчик и, **если значение реально сдвинулось**, протолкнуть изменение в граф ≙
    /// слот 11, `0x62BEF0`.
    /// Единственный писатель: уведомление идёт вверх до триггеров внутри вызова, акт триггера
    /// ставится в очередь до возврата — так граф событийный.
    pub fn counter_set(&mut self, id: CounterId, value: i32) {
        if self.counters[id.index()].value == value {
            return;
        }
        self.counters[id.index()].value = value;
        self.notify_counter(id);
    }

    /// `value += 1`, пока открыт гейт `inc` ≙ слот 8, `0x62BE90`.
    pub fn counter_inc(&mut self, id: CounterId) {
        if !self.gate_open(self.counters[id.index()].inc_gate) {
            return;
        }
        self.counter_set(id, self.counters[id.index()].value.wrapping_add(1));
    }

    /// `value -= 1`, пока открыт гейт `dec` ≙ слот 9, `0x62BE70`.
    /// `dec(` в данных 0 раз; симметричный механизм гейтов не стоит обрезать.
    pub fn counter_dec(&mut self, id: CounterId) {
        if !self.gate_open(self.counters[id.index()].dec_gate) {
            return;
        }
        self.counter_set(id, self.counters[id.index()].value.wrapping_sub(1));
    }

    /// `value += delta` — арифметика акта `add(X, N)`, гейт как у [`Self::counter_inc`].
    /// ⚠️ Гейт — чтение порта, не замер: тело `ADD_ACT` не читали, только `Inc`/`Dec`; `add` как
    /// повторный `inc` — единственное чтение, при котором `enable_counter` что-то значит.
    pub fn counter_add(&mut self, id: CounterId, delta: i32) {
        if !self.gate_open(self.counters[id.index()].inc_gate) {
            return;
        }
        self.counter_set(id, self.counters[id.index()].value.wrapping_add(delta));
    }

    /// Вернуть начальное значение с уведомлением подписчиков — нужно `reset(X)`. ⚠️ НАМЕРЕННО не
    /// слот 6 оригинала (`Init`, `0x62BEB0`), который пишет `+16` напрямую и никого не уведомляет.
    /// Тело `RESET_ACT` не читали; молчаливое чтение не может быть верным: `trigger clear_nturns_a
    /// = on_leave_level(...) : reset(nturns).` нужен, чтобы `nturns >= 5` перестало выполняться, а
    /// тихая запись оставила бы сравнения по `nturns` на устаревшем результате. Тихая форма —
    /// [`Self::counter_init`].
    pub fn counter_reset(&mut self, id: CounterId) {
        self.counter_set(id, self.counters[id.index()].initial);
    }

    /// `value = initial` БЕЗ уведомления ≙ слот 6, `0x62BEB0`.
    /// Оригинал достигает его только полным сбросом реестра (кто зовёт слот 6, не установлено).
    /// Отдельно от [`Self::counter_reset`], чтобы два чтения не слились.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn counter_init(&mut self, id: CounterId) {
        let node = &mut self.counters[id.index()];
        node.value = node.initial;
    }

    /// Поднять счётчик на `delta` и тут же вернуть: две волны уведомлений, значение прежнее ≙
    /// `PoL::PulseAct::Do`, `0x630530`.
    /// Счётчиковая половина `pulse(X, N)`;
    /// единственный способ дать входу-счётчику форму импульса. `pulse` в данных 0 раз.
    pub fn counter_pulse(&mut self, id: CounterId, delta: i32) {
        let value = self.counters[id.index()].value;
        self.counter_set(id, value.wrapping_add(delta));
        self.counter_set(id, value);
    }

    /// Открыто ли условие-разрешение `inc`/`dec`; отсутствие гейта = открыто (нулевой
    /// указатель-ребёнок оригинала читается как истина).
    fn gate_open(&self, gate: Option<CondId>) -> bool {
        gate.is_none_or(|id| self.cond_state(id))
    }

    /// Велеть каждому сравнению на этом счётчике пересчитаться ≙ `0x6295B0` над `+12`.
    /// Порядок — порядок подписки (порядок разбора `.act`; оригинал обходит интрузивный список с
    /// push-back),
    /// другой порядок дал бы другой порядок сработавших актов на одном событии.
    fn notify_counter(&mut self, id: CounterId) {
        let subscribers = self.counters[id.index()].subscribers.clone();
        for subscriber in subscribers {
            self.cond_recompute(subscriber);
        }
    }
}
