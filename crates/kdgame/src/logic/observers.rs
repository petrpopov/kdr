//! Шина оповещений сущности — веха `R`, задача `N1`.
//!
//! `[ДИЗ 0x515A20..0x515A27]` `add ecx, 0x1c; jmp 0x5acb70` — у КАЖДОЙ сущности своя шина, и лежит
//! она двумя словами по смещению `+0x1C` от сущности. **Глобального диспетчера в движке нет:**
//! `sub_518BA0` — двадцать два байта пересылки, `sub_50F660(сущность + 0x1C, сущность, код,
//! аргумент)`.
//!
//! | смещение | что |
//! |---|---|
//! | `+0x1C` | счётчик вложенности рассылки: `[ДИЗ 0x50F6B5: inc dword ptr [ebx]]` на входе, `[ДИЗ 0x50F6FA: dec dword ptr [ebx]]` на выходе |
//! | `+0x20` | голова двусвязного кольцевого списка узлов |
//!
//! Узел — 16 байт: `next(0)`, `prev(4)`, **код события (8)**, **указатель на наблюдателя (12)**.
//! Список отсортирован по коду, и это несущее свойство: и вставка, и рассылка ищут место
//! ДВОИЧНЫМ поиском.
//!
//! | функция | роль |
//! |---|---|
//! | `sub_514900(сущность, наблюдатель, код)` | подписка, вставка по порядку кода |
//! | `sub_514970(наблюдатель, сущность)` | подписка сразу на 27 и 31 из базового конструктора `sub_511710` |
//! | `sub_515A20(сущность, наблюдатель)` | отписка |
//! | `sub_5ACB70` | тело отписки |
//! | `sub_50F660(шина, отправитель, код, аргумент)` | рассылка |
//! | `sub_518BA0(сущность, код, аргумент)` | рассылка по шине сущности |
//!
//! # ⛔ Четыре несущих свойства. Каждое отсекает «очевидную» реализацию
//!
//! ## 1. Отписка идёт ТОЛЬКО по наблюдателю; код события НЕ сверяется
//!
//! `[ДИЗ 0x5ACBB3: push dword ptr [ebp + 8]]` и `[ДИЗ 0x5ACBD3: lea eax, [ebp + 8]]` — в обе ветки
//! отписки уходит ОДНО значение, тот самый единственный аргумент `sub_515A20`, и сравнивается оно
//! с `узел[3]` (наблюдателем). Кода события (`узел[2]`) не касается ни одна инструкция.
//! ⇒ **один вызов снимает ВСЕ подписки этого наблюдателя на этой сущности**, и оттого
//! `sub_585690` (`PlayerTeamSpectator`) подписывает по два раза на сущность (коды 4 и 5), а парная
//! `sub_585890` отписывает по одному. Это не ошибка разведки, а устройство.
//!
//! Здесь это [`ObserverBus::unsubscribe`] — БЕЗ параметра кода. Параметр кода был бы не строгостью,
//! а дефектом: половина подписок `PlayerTeamSpectator` пережила бы отписку.
//!
//! ## 2. Удаление во время рассылки не выкидывает узел, а ЗАНУЛЯЕТ наблюдателя
//!
//! `[ДИЗ 0x5ACB77..0x5ACB7D]` `cmp dword ptr [edi], 0; mov eax, [edi + 4]; jle 0x5acbad` — развилка
//! по счётчику вложенности:
//!
//! ```text
//! счётчик > 0 :  0x5acb9f  call 0x50bbf0   ; замена значения на 0 НА МЕСТЕ, длина списка та же
//! счётчик <= 0:  0x5acbcb  call 0x50bba0   ; std::remove(first, last, value)
//!                0x5acbda  call 0x520800   ; list::erase(new_end, end) + освобождение узлов
//! ```
//!
//! ⇒ пока идёт рассылка, узел нельзя выкинуть из-под ног обхода: `sub_50F660` считает длину
//! поддиапазона ОДИН РАЗ, до цикла (`[ДИЗ 0x50F6C9..0x50F6D5]`), и дальше идёт ровно столько
//! ссылок (`[ДИЗ 0x50F6F5: mov edi,[edi]; 0x50F6F7: dec esi]`). Уборка занулённых — в конце
//! рассылки, и только когда счётчик вернулся к нулю: `[ДИЗ 0x50F6FA: dec dword ptr [ebx];
//! 0x50F703: jne 0x50f766]`, а дальше `0x50F739 call 0x5ad4f0` (`remove_copy`) и `0x50F759` —
//! освобождение хвостовых узлов по 16 байт.
//!
//! ⚠️ `std::remove` на списке — это СДВИГ СОДЕРЖИМОГО вперёд (`sub_50BBA0`/`sub_50BBF0` пишут
//! `dst[2]`/`dst[3]` из `src`), а не перецепка узлов. Здесь [`ObserverBus::remove_erase`] делает
//! ровно это: содержимое уцелевших переезжает в начальные узлы, хвост освобождается. Реализация,
//! выкидывающая узел сразу, уводит обход на чужого наблюдателя — проверка
//! `an_observer_that_unsubscribes_itself_does_not_swallow_its_neighbour` на этом краснеет.
//!
//! ## 3. Рассылка пропускает занулённые узлы
//!
//! `[ДИЗ 0x50F6E0..0x50F6E5]` `mov ecx, [edi + 0xc]; test ecx, ecx; je 0x50f6f5` — узел с нулевым
//! наблюдателем пропускается, но СЧЁТ всё равно уменьшается. Обработчик — **слот 1** таблицы
//! методов наблюдателя, `[ДИЗ 0x50F6F2: call dword ptr [eax + 4]]`, аргументы
//! `[ДИЗ 0x50F6E7..0x50F6EF]`: `push аргумент; push код; push отправитель`, приёмник — сам
//! наблюдатель.
//!
//! ## 4. Шин в игре ТРИ, и коды у них РАЗНЫЕ
//!
//! `[ДИЗ 0x518BC0..0x518C23]` — путь гибели трогает две из трёх в одиннадцати инструкциях:
//!
//! ```text
//! 0x518bcd  mov  ecx, [esi + 0x1c]   ; сущность
//! 0x518bd0  push 6                   ; ... код 6 по ШИНЕ СУЩНОСТИ, отправитель -- она сама
//! 0x518bd3  add  ecx, 0x1c
//! 0x518bd8  call 0x50f660
//! 0x518bf0  call 0x52b9d0            ; синглтон менеджера сущностей
//! 0x518bf9  push 3                   ; ... код 3 по ШИНЕ МЕНЕДЖЕРА
//! 0x518bfb  push 0                   ; ⚠️ ОТПРАВИТЕЛЬ = 0, а не сущность
//! 0x518bff  call 0x50f660
//! ```
//!
//! Код `4` на шине сущности означает «параметры обзора изменились», а на шине менеджера — «тело
//! снято с уровня» (`sub_5C6960`). Оттого здесь ДВА РАЗНЫХ ТИПА кода — [`EntityEvent`] и
//! [`ManagerEvent`], — и шина по ним обобщена: сложить два словаря в один нельзя даже опечаткой.
//!
//! ⚠️ **Честно про границу этой защиты.** Держит её система типов, и проверки на неё писать
//! бессмысленно: код, который её нарушает, просто не собирается. Но обход есть —
//! `EntityEvent::from_raw(m.raw())` собирается прекрасно, оба конструктора публичны. Такого
//! перевода в порте сегодня нет ни одного, и заводить его нельзя: число, переехавшее из словаря
//! в словарь, меняет смысл. Что порт РЕАЛЬНО шлёт по какой шине, меряется на настоящем пути
//! гибели — `crates/kdgame/tests/logic_observer_bus_wiring.rs`,
//! `a_death_sends_six_then_three_then_five_and_the_three_comes_from_the_manager_bus`.
//!
//! Третья шина оригинала — шина кампании (`dword_70FD78`, код `2` = «фаза изменилась»,
//! `[ДИЗ 0x54BFE5]`). Своего типа ей здесь НЕ заведено нарочно: у порта нет пути, который бы по
//! ней рассылал, а словарь без отправителя — это код, которого игра не зовёт.
//!
//! # Решение порта: чем представлен наблюдатель
//!
//! У оригинала наблюдатель — сырой указатель на объект плюс слот 1 его таблицы методов. В Rust
//! ни того, ни другого нет, и **представление наблюдателя — решение порта** (законное: речь о том,
//! чего в языке нет, а не о непрочитанном).
//!
//! Выбрано самое узкое, что сохраняет наблюдаемое поведение: **[`ObserverId`] — непрозрачный
//! номер РОЛИ**, а сама рассылка отдаёт этот номер вызывающему, который и зовёт нужный ему код.
//! Почему так, а не `Rc<RefCell<dyn EntityObserver>>`:
//!
//! * обработчики порта живут не в отдельных объектах, а методами `GameScene` — им нужен доступ ко
//!   всей сцене сразу, и указатель на «объект-наблюдатель» не дал бы ничего, кроме лишнего
//!   владения;
//! * личность наблюдателя нужна ровно для одного — **отписки по личности** (свойство 1); номер
//!   для этого достаточен, а `Rc` навязал бы ещё и сравнение указателей;
//! * шина обязана лежать внутри записи реестра (`сущность+0x1C`), а запись — это `Body`;
//!   `RefCell` внутри неё сделал бы невозможной обычную правку тела на месте.
//!
//! ⚠️ **Чем это отличается от оригинала, честно.** У движка личность — это АДРЕС объекта, поэтому
//! два `HumanSoundStrategy` на разных сущностях — два разных наблюдателя. Здесь номер общий на
//! роль, и различает наблюдателей ТА ШИНА, на которой они сидят: озвучка тела сидит на шине своего
//! тела, и никакой другой. Пока каждая роль подписывается на сущность ровно один раз, разницы нет;
//! появится роль, которой нужны два экземпляра на ОДНОЙ шине — номер придётся расширить парой
//! «роль + экземпляр», и вот это уже будет видно.

use std::fmt;

/// Номер узла «за концом списка». Список у оригинала кольцевой с головой-часовым; здесь конец
/// назван явно, потому что часового в `Vec`-слэбе изображать нечем.
const END: usize = usize::MAX;

/// Кто слушает — непрозрачный номер РОЛИ наблюдателя. Разбор выбора — дока модуля.
///
/// ⛔ Значения — не адреса и не коды оригинала: это внутренняя нумерация порта, и сверять её с
/// чем-либо в бинарнике нельзя.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObserverId(u16);

impl ObserverId {
    /// `StrategyDetail::HumanSoundStrategy` — озвучка тела, сидит на шине СВОЕГО тела.
    /// Подписка — `sub_57FC30`, обработчик — `sub_583800` (слот 1 таблицы `0x694A38`).
    pub const HUMAN_SOUND_STRATEGY: Self = Self(1);

    /// Приёмник события «кто-то погиб» на шине МЕНЕДЖЕРА сущностей — у порта это кампания
    /// (`logic::pol::runtime`), которой смерть заводит `dead(X)` и триггеры `on_kill`/`on_dead`.
    pub const CAMPAIGN_DEATHS: Self = Self(2);
}

/// Код события на шине СУЩНОСТИ (`сущность+0x1C`), отправитель — сама сущность.
///
/// Диапазон у оригинала — `1..=55`; строк-имён у кодов в бинарнике нет вовсе. Имена здесь заведены
/// ТОЛЬКО тем кодам, чей смысл разведан и которые порт действительно шлёт; остальные ходят
/// непрозрачным числом ([`EntityEvent::from_raw`]). Выдуманное имя было бы дефектом, даже если
/// поведение совпадёт.
///
/// Полный разбор словаря — `docs/audit/2026-08-24-registry-06-observer-bus.md` §2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityEvent(u16);

impl EntityEvent {
    /// **`4` — параметры ОБЗОРА изменились** (дальность и угол зрения).
    ///
    /// ⛔ Отправителя у порта нет, и это названо вслух. Имя заведено потому, что `4` — второй код
    /// пары, на которую `sub_585690` (`PlayerTeamSpectator`) подписывает ОДНОГО наблюдателя двумя
    /// вызовами (`4` и `5`); на этой паре и держится проверка отписки по личности, свойство 1
    /// доки модуля.
    ///
    /// ⚠️ То же число `4` есть и в словаре шины МЕНЕДЖЕРА, где означает «тело снято с уровня»
    /// (`sub_5C6960`). Держит их врозь система типов, а не проверка: [`EntityEvent`] и
    /// [`ManagerEvent`] — разные типы, и ни одна шина не примет чужой код.
    pub const VISION_PARAMS_CHANGED: Self = Self(4);

    /// **`5` — выбывание завершено**: шлётся ПОСЛЕ стратегии гибели и ПЕРЕД снятием записи,
    /// `[ДИЗ 0x518C1D: push 5]`.
    pub const RETIRED: Self = Self(5);

    /// **`6` — «умираю»**: самое первое, что делает `sub_518BC0`, `[ДИЗ 0x518BD0: push 6]`.
    pub const DYING: Self = Self(6);

    /// **`0x2C` — «меня выгнали»**: `[ПСК] sub_589E10` шлёт его уходящему, подключ `dismiss:`.
    pub const TEAMMATE_DISMISS: Self = Self(0x2C);

    /// **`0x2D` — «наш ушёл»**: тот же `sub_589E10`, каждому оставшемуся, подключ `leave:`.
    pub const TEAMMATE_LEAVE: Self = Self(0x2D);

    /// **`0x2E` — «я вступил»**: `[ДИЗ 0x528BF0: push 0x2e]` новичку, подключ `come:`.
    pub const TEAMMATE_COME: Self = Self(0x2E);

    /// **`0x2F` — «пришёл новенький»**: `[ДИЗ 0x528C5E: push 0x2f]` каждому остальному члену
    /// команды 4, подключ `new:`.
    pub const TEAMMATE_NEW: Self = Self(0x2F);

    /// Код, которому имени не заведено, — непрозрачное число.
    #[must_use]
    pub const fn from_raw(code: u16) -> Self {
        Self(code)
    }

    /// Само число.
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }
}

impl fmt::Display for EntityEvent {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "сущность:{}", self.0)
    }
}

/// Код события на шине МЕНЕДЖЕРА сущностей (синглтон `sub_52B9D0()`), отправитель — `0`
/// (`[ДИЗ 0x518BFB: push 0]`), а НЕ сущность.
///
/// ⛔ Числа этого словаря пересекаются с числами [`EntityEvent`] и означают там другое: `3`, `4`,
/// `5`, `9`, `0x19` есть в обоих. Тип разный нарочно.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManagerEvent(u16);

impl ManagerEvent {
    /// **`3` — «кто-то погиб»**, полезная нагрузка `{жертва, убийца, 0}`:
    /// `[ДИЗ 0x518BE3: mov [ebp-0xc], eax` (жертва) `; 0x518BE6: mov [ebp-8], edi` (убийца)
    /// `; 0x518BE9: mov [ebp-4], 0]`, затем `[ДИЗ 0x518BF9: push 3]`.
    pub const SOMEBODY_DIED: Self = Self(3);

    /// Код, которому имени не заведено.
    #[must_use]
    pub const fn from_raw(code: u16) -> Self {
        Self(code)
    }

    /// Само число.
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }
}

/// На что подписывается озвучка тела — `sub_57FC30`, **шестнадцать** подписок подряд.
///
/// ⛔ Список СНЯТ С ФУНКЦИИ ПОДПИСКИ, а не выведен из удобного диапазона. Каждая подписка — пара
/// `push <код>; call 0x514900`, и вот все шестнадцать, по адресу `push`:
///
/// ```text
/// [ДИЗ 0x57FC42 push 0x13]  19   [ДИЗ 0x57FC4D push 0x28]  40
/// [ДИЗ 0x57FC5B push 0x26]  38   [ДИЗ 0x57FC66 push 0x24]  36
/// [ДИЗ 0x57FC71 push 0x27]  39   [ДИЗ 0x57FC7C push 0x2E]  46
/// [ДИЗ 0x57FC87 push 0x2F]  47   [ДИЗ 0x57FC92 push 0x2A]  42
/// [ДИЗ 0x57FC9D push 0x29]  41   [ДИЗ 0x57FCA8 push 0x2D]  45
/// [ДИЗ 0x57FCB3 push 0x2C]  44   [ДИЗ 0x57FCBE push 0x32]  50
/// [ДИЗ 0x57FCC9 push 0x30]  48   [ДИЗ 0x57FCD4 push 0x31]  49
/// [ДИЗ 0x57FCDF push 0x33]  51   [ДИЗ 0x57FCEA push 0x34]  52
/// ```
///
/// ⚠️ **Кода `43` среди них НЕТ, а код `52` ЕСТЬ** — шестнадцатой подпиской. Прежняя запись порта
/// («`19`, `36` и `38..=51`») была сплошным диапазоном, придуманным ради красоты строки: он
/// вписывал `43` и терял `52`. То же расхождение было и в отчёте разведки
/// (`docs/audit/2026-08-24-registry-06-observer-bus.md` §2.3, §3) — исправлено там же 2026-08-25.
/// Код `43` слушают ДРУГИЕ наблюдатели (`sub_56CA00`, `sub_56D830`, `sub_57FD00`), и то, что у
/// `sub_583800` на него нет ветки, к подписке отношения не имеет.
///
/// Переносится ЦЕЛИКОМ, а не «сколько порт умеет играть»: подписка — часть устройства, а какие
/// ветки `switch`-обработчика у порта есть, решает сам обработчик.
///
/// Разведанный смысл каждого числа (имён им здесь не заведено, потому что порт их не шлёт):
/// `19` видел взрыв термоплазмы, `36` оружие в руках сменилось, `38` удачное попадание,
/// `39` по мне попали тяжело, `40` принял приказ идти, `41` меня выбрали, `42` принял приказ
/// атаковать, `44`–`47` реплики о составе отряда, `48`/`49` враг взорван, `50` открыть удалось,
/// `51` попасть внутрь не удалось, `52` получил дробовик.
pub const HUMAN_SOUND_STRATEGY_CODES: [EntityEvent; 16] = [
    EntityEvent::from_raw(19),
    EntityEvent::from_raw(36),
    EntityEvent::from_raw(38),
    EntityEvent::from_raw(39),
    EntityEvent::from_raw(40),
    EntityEvent::from_raw(41),
    EntityEvent::from_raw(42),
    EntityEvent::TEAMMATE_DISMISS,
    EntityEvent::TEAMMATE_LEAVE,
    EntityEvent::TEAMMATE_COME,
    EntityEvent::TEAMMATE_NEW,
    EntityEvent::from_raw(48),
    EntityEvent::from_raw(49),
    EntityEvent::from_raw(50),
    EntityEvent::from_raw(51),
    EntityEvent::from_raw(52),
];

/// Четвёртый аргумент рассылки — тот самый `void *`, который `sub_50F660` кладёт последним
/// (`[ДИЗ 0x50F6E7: push dword ptr [ebp + 0x10]]`).
///
/// Вариантов ровно столько, сколько нагрузок порт действительно шлёт: у оригинала это указатель на
/// что угодно, у порта — перечисление, потому что типизировать `void *` иначе нечем.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventArg {
    /// `0` — самая частая нагрузка (`[ДИЗ 0x518BCB: push 0]`, `[ДИЗ 0x518C1B: push 0]`).
    None,
    /// Тройка `{жертва, убийца, 0}` кода [`ManagerEvent::SOMEBODY_DIED`].
    Death {
        /// Кто погиб — номер записи реестра.
        victim: usize,
        /// Кто нанёс смертельный урон; `None` — смерть без хозяина (скриптовая, падение).
        killer: Option<usize>,
    },
}

/// Один узел списка — те же 16 байт оригинала, только ссылки номерами слэба, а не адресами.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node<E> {
    next: usize,
    prev: usize,
    code: E,
    /// `None` — тот самый занулённый указатель наблюдателя (`[ДИЗ 0x5ACB9F: call 0x50bbf0]`).
    observer: Option<ObserverId>,
}

/// Одна идущая рассылка — сохраняемое значение, как [`crate::logic::registry::Cursor`] у реестра.
///
/// `[ДИЗ 0x50F6C9..0x50F6D5]` длина поддиапазона считается ОДИН РАЗ, до цикла, и дальше цикл идёт
/// ровно столько ссылок — поэтому здесь два поля, а не «пока не дошли до конца диапазона».
///
/// ⛔ **НЕ `Copy` и не `Clone`, нарочно.** Курсор — это взведённый счётчик вложенности чужой шины,
/// и оба следствия копируемости — дефекты: один курсор, отданный в [`ObserverBus::finish_dispatch`]
/// дважды, уводит счётчик в минус (уборка занулённых узлов не сработает больше НИКОГДА, и отписка
/// навсегда станет «занулить, но не снять»), а курсор одной шины, отданный другой, индексирует
/// чужой слэб узлов — паника посреди игрового цикла. Оба края закрыты типом: `begin_dispatch`
/// отдаёт значение, `finish_dispatch` его СЪЕДАЕТ.
#[derive(Debug, PartialEq, Eq)]
pub struct Dispatch {
    at: usize,
    left: usize,
}

/// Шина оповещений: счётчик вложенности плюс список узлов, отсортированный по коду.
///
/// Обобщена по типу кода нарочно — см. свойство 4 в доке модуля.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserverBus<E> {
    /// `сущность+0x1C` — счётчик вложенности рассылки.
    depth: i32,
    /// Первый и последний узлы списка (`сущность+0x20` — голова у оригинала).
    head: usize,
    tail: usize,
    /// Слэб узлов: номер узла не меняется, пока узел жив, — на этом держится свойство 2.
    nodes: Vec<Node<E>>,
    /// Освободившиеся номера узлов.
    free: Vec<usize>,
    /// Сколько узлов в списке. У оригинала длина не хранится (`std::list` её считает проходом
    /// `[ДИЗ 0x5ACA0C..0x5ACA17]`); здесь она хранится, потому что тот проход — единственное, ради
    /// чего он делается.
    len: usize,
}

impl<E> ObserverBus<E> {
    /// Пустая шина: счётчик `0`, список пуст.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            depth: 0,
            head: END,
            tail: END,
            nodes: Vec::new(),
            free: Vec::new(),
            len: 0,
        }
    }

    /// Сколько узлов в списке ПРЯМО СЕЙЧАС.
    ///
    /// ⭐ Мера свойства 2: отписка во время рассылки эту величину НЕ меняет — узел остаётся,
    /// зануляется только наблюдатель (`[ДИЗ 0x5ACB9F]`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Пуст ли список узлов.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Счётчик вложенности рассылки (`сущность+0x1C`).
    #[must_use]
    pub const fn depth(&self) -> i32 {
        self.depth
    }

    /// Номера узлов в порядке списка.
    fn node_order(&self) -> Vec<usize> {
        let mut order = Vec::with_capacity(self.len);
        let mut at = self.head;
        while at != END && order.len() < self.len {
            order.push(at);
            at = self.nodes[at].next;
        }
        order
    }

    /// Пройти `steps` ссылок вперёд от узла `at`.
    fn advance(&self, mut at: usize, steps: usize) -> usize {
        for _ in 0..steps {
            if at == END {
                return END;
            }
            at = self.nodes[at].next;
        }
        at
    }

    /// Сколько ссылок от `from` до `to`; обрывается на конце списка, чтобы расстроенный порядок
    /// давал неверный ответ, а не бесконечный цикл.
    fn distance(&self, from: usize, to: usize) -> usize {
        let mut steps = 0;
        let mut at = from;
        while at != to && at != END && steps < self.len {
            at = self.nodes[at].next;
            steps += 1;
        }
        steps
    }
}

impl<E: Copy + Ord> ObserverBus<E> {
    /// `std::lower_bound` по коду — первый узел, чей код НЕ МЕНЬШЕ заданного.
    ///
    /// `[ДИЗ 0x5AC99C: call 0x511000]` — левый край диапазона рассылки берёт именно она.
    fn lower_bound(&self, code: E) -> usize {
        let mut first = self.head;
        let mut count = self.len;
        while count > 0 {
            let half = count / 2;
            let mid = self.advance(first, half);
            if mid == END {
                return END;
            }
            if self.nodes[mid].code < code {
                first = self.nodes[mid].next;
                count -= half + 1;
            } else {
                count = half;
            }
        }
        first
    }

    /// `std::upper_bound` по коду — первый узел, чей код СТРОГО БОЛЬШЕ заданного.
    ///
    /// ⭐ Это, а не `lower_bound`, и разница видна в порядке реплик. `[ДИЗ 0x5ACA46..0x5ACA4F]`:
    ///
    /// ```text
    /// 0x5aca46  cmp ebx, dword ptr [eax + 8]   ; искомый код против кода середины
    /// 0x5aca49  jge 0x5aca4f                   ; искомый >= кода середины -> шагнуть ВПРАВО
    /// 0x5aca4b  mov esi, edi                   ; иначе сузить влево
    /// ```
    ///
    /// «Шагнуть вправо, когда код середины `<=` искомого» — это ровно `upper_bound`; у
    /// `lower_bound` условие было бы `код середины < искомого`. Вставка идёт ПЕРЕД найденным узлом
    /// (`[ДИЗ 0x514954..0x51495B]` — четыре присваивания перецепки), значит новый подписчик встаёт
    /// ПОСЛЕ всех прежних с тем же кодом: порядок оповещения — порядок подписки.
    fn upper_bound(&self, code: E) -> usize {
        let mut first = self.head;
        let mut count = self.len;
        while count > 0 {
            let half = count / 2;
            let mid = self.advance(first, half);
            if mid == END {
                return END;
            }
            if code < self.nodes[mid].code {
                count = half;
            } else {
                first = self.nodes[mid].next;
                count -= half + 1;
            }
        }
        first
    }

    /// Занять номер узла — из освободившихся, иначе новый.
    fn alloc(&mut self, node: Node<E>) -> usize {
        if let Some(slot) = self.free.pop() {
            self.nodes[slot] = node;
            slot
        } else {
            self.nodes.push(node);
            self.nodes.len() - 1
        }
    }

    /// ⭐ Подписка ≙ `sub_514900(сущность, наблюдатель, код)`.
    ///
    /// `[ДИЗ 0x514931: call 0x5aca00]` ищет место (`upper_bound` по коду), `[ДИЗ 0x514948:
    /// call 0x520450]` заводит узел из пары `{код, наблюдатель}`, `[ДИЗ 0x514954..0x51495B]`
    /// цепляет его ПЕРЕД найденным.
    ///
    /// ⛔ Повторная подписка того же наблюдателя на другой код — это ВТОРОЙ узел, а не правка
    /// первого: `sub_585690` подписывает `PlayerTeamSpectator` на 4 и на 5 двумя вызовами.
    pub fn subscribe(&mut self, observer: ObserverId, code: E) {
        let pos = self.upper_bound(code);
        let idx = self.alloc(Node {
            next: pos,
            prev: END,
            code,
            observer: Some(observer),
        });
        let prev = if pos == END {
            self.tail
        } else {
            self.nodes[pos].prev
        };
        self.nodes[idx].prev = prev;
        if prev == END {
            self.head = idx;
        } else {
            self.nodes[prev].next = idx;
        }
        if pos == END {
            self.tail = idx;
        } else {
            self.nodes[pos].prev = idx;
        }
        self.len += 1;
    }

    /// ⭐ Отписка. **Кода события у неё НЕТ**, и это устройство, а не упущение — свойство 1 в доке
    /// модуля, там же адреса обеих её половин и инструкции.
    ///
    /// Развилка по счётчику вложенности: идёт рассылка — наблюдатель зануляется на месте, длина
    /// списка та же; не идёт — `remove` + `erase`.
    ///
    /// ⛔ **Игрой пока не зовётся, и это названо вслух, а не спрятано.** У оригинала её зовут 116
    /// мест, и ближайшее к порту — `PlayerTeamSpectator`: он подписывает наблюдателя на КАЖДОГО
    /// члена отряда двумя кодами и снимает подписку одним вызовом. Ни этого наблюдателя, ни любого
    /// другого, живущего дольше своей сущности, у порта нет — а у тех, что есть, шина умирает
    /// вместе с записью реестра, и отписываться некому. Вызывающий появится вместе с наблюдателем,
    /// переживающим сущность.
    ///
    /// ⛔ Убрать её до тех пор нельзя: «отписка по личности, а не по коду» — несущее свойство
    /// оригинала, и без реализации его нечем ни выразить, ни проверить. Адреса нарочно оставлены в
    /// доке модуля: цитата здесь завела бы в реестре соответствий запись без вызывающего — тот же
    /// приём, что у [`crate::logic::registry::Registry::erase_matching`], и по той же причине.
    pub fn unsubscribe(&mut self, observer: ObserverId) {
        if self.depth > 0 {
            for slot in self.node_order() {
                if self.nodes[slot].observer == Some(observer) {
                    self.nodes[slot].observer = None;
                }
            }
        } else {
            self.remove_erase(|node| node.observer == Some(observer));
        }
    }

    /// `std::remove(first, last, value)` плюс `list::erase(new_end, end)` — идиома
    /// `[ДИЗ 0x5ACBCB: call 0x50bba0; 0x5ACBDA: call 0x520800]`.
    ///
    /// ⚠️ `sub_50BBA0` СДВИГАЕТ СОДЕРЖИМОЕ уцелевших узлов вперёд (`dst[2]=src[2]; dst[3]=src[3]`)
    /// и только потом освобождает хвост — узлы не перецепляются. Здесь так же, и именно поэтому
    /// снятие защиты по счётчику уводит идущую рассылку на чужого наблюдателя, а не «просто
    /// пропускает удалённого».
    fn remove_erase(&mut self, drop_it: impl Fn(&Node<E>) -> bool) {
        let order = self.node_order();
        // ⚠️ Порт-сторонний ранний выход. У оригинала его нет — `std::remove` всё равно прошёл бы
        // список, — но и звать `sub_50BBA0` вхолостую ему не приходится: отписок в живой игре не
        // бывает вовсе, а конец КАЖДОЙ рассылки заходит сюда. Выход по «ни один узел не подходит»
        // наблюдаемого поведения не меняет: список без удаляемых узлов `remove_erase` и так
        // оставлял бы ровно таким же, переписав его сам в себя.
        if !order.iter().any(|&slot| drop_it(&self.nodes[slot])) {
            return;
        }
        let kept: Vec<(E, Option<ObserverId>)> = order
            .iter()
            .map(|&slot| &self.nodes[slot])
            .filter(|node| !drop_it(node))
            .map(|node| (node.code, node.observer))
            .collect();
        let left = kept.len();
        for (&slot, (code, observer)) in order.iter().zip(kept) {
            self.nodes[slot].code = code;
            self.nodes[slot].observer = observer;
        }
        for &slot in order.iter().skip(left) {
            self.free.push(slot);
        }
        if left == 0 {
            self.head = END;
            self.tail = END;
        } else {
            let last = order[left - 1];
            self.tail = last;
            self.nodes[last].next = END;
        }
        self.len = left;
    }

    /// ⭐ Начало рассылки ≙ первая половина `sub_50F660`: `[ДИЗ 0x50F6B5: inc dword ptr [ebx]]` —
    /// счётчик вложенности вверх, затем поддиапазон узлов с ЭТИМ кодом
    /// (`sub_5AC910` = `std::equal_range`, `[ДИЗ 0x5AC99C]` + `[ДИЗ 0x5AC9DF]`) и его длина
    /// (`[ДИЗ 0x50F6C9..0x50F6D5]`).
    ///
    /// ⛔ **Длину считает ОДИН РАЗ, и отсюда следует, что подписка во время рассылки в ЭТУ рассылку
    /// не попадёт.** Три шага вывода, каждый — от инструкции:
    ///
    /// 1. вставка идёт по `upper_bound` (`[ДИЗ 0x5ACA49: jge]`), то есть новый узел с тем же кодом
    ///    встаёт ЗА всеми прежними равными — в самый конец поддиапазона;
    /// 2. обход идёт ровно `left` ссылок, а `left` снят ДО цикла (`[ДИЗ 0x50F6C9..0x50F6D5]`), —
    ///    значит до нового хвостового узла он не доходит;
    /// 3. узел с ДРУГИМ кодом внутрь поддиапазона попасть не может вовсе: список отсортирован.
    ///
    /// ⇒ никого он и не вытесняет: длина поддиапазона выросла, но пройденный отрезок — прежний.
    /// ⚠️ Прежняя запись здесь утверждала обратное («попадёт в обход и вытеснит последнего»).
    /// Поведение кода от этого не менялось — неверен был ВЫВОД под верным кодом, а это дефект
    /// (`REGLAMENT` §6, ошибка 4): следующий случай разошёлся бы, и проверки этого не увидели бы.
    pub fn begin_dispatch(&mut self, code: E) -> Dispatch {
        self.depth += 1;
        let lo = self.lower_bound(code);
        let hi = self.upper_bound(code);
        Dispatch {
            at: lo,
            left: self.distance(lo, hi),
        }
    }

    /// ⭐ Следующий наблюдатель рассылки ≙ тело цикла `[ДИЗ 0x50F6E0..0x50F6F8]`: занулённый узел
    /// пропускается (`test ecx, ecx; je`), но счёт всё равно уменьшается (`dec esi`).
    ///
    /// Читает список ЖИВЬЁМ, а не по снимку: наблюдатель, которого отписали из-под предыдущего
    /// обработчика, эту рассылку уже не получит.
    pub fn next(&self, run: &mut Dispatch) -> Option<ObserverId> {
        while run.left > 0 && run.at != END {
            let slot = run.at;
            run.at = self.nodes[slot].next;
            run.left -= 1;
            if let Some(observer) = self.nodes[slot].observer {
                return Some(observer);
            }
        }
        None
    }

    /// ⭐ Конец рассылки ≙ хвост `sub_50F660`: `[ДИЗ 0x50F6FA: dec dword ptr [ebx]; 0x50F703:
    /// jne 0x50f766]` — счётчик вниз, и ТОЛЬКО при возврате к нулю убираются занулённые узлы
    /// (`[ДИЗ 0x50F739: call 0x5ad4f0]` — `remove_copy` со значением `0`, дальше освобождение
    /// хвоста по 16 байт `[ДИЗ 0x50F759]`).
    ///
    /// ⛔ Счётчик обязан быть взведён: `dec` без парного `inc` увёл бы его в минус, и тогда условие
    /// уборки (`== 0`) не выполнится больше НИКОГДА — отписка навсегда останется «занулить, но не
    /// снять». Ловится это только тестом, потому что молча ломается на первом же лишнем вызове.
    /// Здесь два запора: `debug_assert` в отладке и уборка по `<= 0` вместо `== 0` в выпуске.
    pub fn finish_dispatch(&mut self, _run: Dispatch) {
        debug_assert!(
            self.depth > 0,
            "конец рассылки без её начала: счётчик вложенности уйдёт в минус, и занулённые узлы \
             не уберутся больше никогда"
        );
        self.depth -= 1;
        if self.depth <= 0 {
            self.remove_erase(|node| node.observer.is_none());
        }
    }

    /// Коды, на которые подписан наблюдатель, по порядку списка — шов для проверок.
    ///
    /// Занулённые узлы сюда не попадают: снаружи их не видно ни рассылке, ни этому шву.
    #[doc(hidden)]
    #[must_use]
    pub fn codes_of(&self, observer: ObserverId) -> Vec<E> {
        self.node_order()
            .into_iter()
            .filter(|&slot| self.nodes[slot].observer == Some(observer))
            .map(|slot| self.nodes[slot].code)
            .collect()
    }

    /// Все коды списка по порядку — шов для проверки сортировки.
    #[doc(hidden)]
    #[must_use]
    pub fn codes(&self) -> Vec<E> {
        self.node_order()
            .into_iter()
            .map(|slot| self.nodes[slot].code)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ObserverId = ObserverId(11);
    const B: ObserverId = ObserverId(22);
    const C: ObserverId = ObserverId(33);

    fn code(n: u16) -> EntityEvent {
        EntityEvent::from_raw(n)
    }

    /// Рассылка целиком, как её делает вызывающий: между наблюдателями шина свободна.
    fn deliver(bus: &mut ObserverBus<EntityEvent>, event: EntityEvent) -> Vec<ObserverId> {
        let mut run = bus.begin_dispatch(event);
        let mut got = Vec::new();
        while let Some(observer) = bus.next(&mut run) {
            got.push(observer);
        }
        bus.finish_dispatch(run);
        got
    }

    // -- мутация 1: отписка сверяет код события ----------------------------------------------

    /// ⭐ **Один вызов отписки снимает ВСЕ подписки наблюдателя** — `[ДИЗ 0x5ACB70..0x5ACBE2]`,
    /// код события не сверяется ни в одной ветке.
    ///
    /// ⛔ КРАСНЕЕТ на реализации с параметром кода: `PlayerTeamSpectator` подписывается на 4 и 5
    /// (`sub_585690`), а отписывается ОДИН раз (`sub_585890`), — сверка кода оставила бы половину
    /// его подписок живой.
    #[test]
    fn one_unsubscribe_takes_every_subscription_of_that_observer() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        // Ровно то, что делает `sub_585690`: два кода, один наблюдатель, одна сущность.
        bus.subscribe(A, EntityEvent::VISION_PARAMS_CHANGED);
        bus.subscribe(A, EntityEvent::RETIRED);
        bus.subscribe(B, EntityEvent::RETIRED);
        assert_eq!(bus.len(), 3);

        bus.unsubscribe(A);

        assert_eq!(
            bus.codes_of(A),
            Vec::<EntityEvent>::new(),
            "у наблюдателя осталась подписка: отписка сверила код события"
        );
        assert_eq!(bus.len(), 1, "снялась только одна подписка из двух");
        assert_eq!(deliver(&mut bus, EntityEvent::RETIRED), vec![B]);
        assert!(deliver(&mut bus, EntityEvent::VISION_PARAMS_CHANGED).is_empty());
    }

    // -- мутация 2: узел выкидывается прямо во время рассылки ---------------------------------

    /// ⭐ **Отписка ВО ВРЕМЯ рассылки зануляет узел, а не выкидывает его** — `[ДИЗ 0x5ACB77]`
    /// развилка по счётчику вложенности.
    ///
    /// Наблюдатель `A` отписывает сам себя из-под собственного оповещения. Уцелеть обязаны оба
    /// соседа, а длина списка обязана остаться прежней до конца рассылки.
    ///
    /// ⛔ КРАСНЕЕТ на реализации без счётчика: `std::remove` сдвигает СОДЕРЖИМОЕ узлов вперёд
    /// (`[ДИЗ 0x5ACBCB: call 0x50bba0]`), поэтому узел, на котором стоит обход, начинает нести
    /// СЛЕДУЮЩЕГО наблюдателя — и `B` пропадёт из выдачи, а `C` придёт вместо него.
    #[test]
    fn an_observer_that_unsubscribes_itself_does_not_swallow_its_neighbour() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        for observer in [A, B, C] {
            bus.subscribe(observer, EntityEvent::DYING);
        }

        let mut run = bus.begin_dispatch(EntityEvent::DYING);
        let mut got = Vec::new();
        let mut length_during = Vec::new();
        while let Some(observer) = bus.next(&mut run) {
            got.push(observer);
            if observer == A {
                bus.unsubscribe(A);
            }
            length_during.push(bus.len());
        }
        assert_eq!(
            bus.depth(),
            1,
            "счётчик вложенности не взведён на время рассылки"
        );
        bus.finish_dispatch(run);

        assert_eq!(
            got,
            vec![A, B, C],
            "рассылка потеряла соседа отписавшегося: узел выкинут из-под обхода"
        );
        assert_eq!(
            length_during,
            vec![3, 3, 3],
            "длина списка изменилась во время рассылки: узел выкинут, а не занулён"
        );
        assert_eq!(bus.len(), 2, "занулённый узел не убран после рассылки");
        assert_eq!(bus.depth(), 0, "счётчик вложенности не вернулся к нулю");
        assert_eq!(deliver(&mut bus, EntityEvent::DYING), vec![B, C]);
    }

    /// ⭐ Отписанный ВПЕРЕДИ обхода этой же рассылки уже НЕ получает её — `[ДИЗ 0x50F6E3:
    /// test ecx, ecx; je]` читает узел живьём, а не по снимку.
    ///
    /// ⛔ КРАСНЕЕТ на реализации «снять список получателей и разослать по снимку».
    #[test]
    fn unsubscribing_someone_ahead_of_the_walk_skips_him_in_the_same_dispatch() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        for observer in [A, B, C] {
            bus.subscribe(observer, EntityEvent::DYING);
        }

        let mut run = bus.begin_dispatch(EntityEvent::DYING);
        let mut got = Vec::new();
        while let Some(observer) = bus.next(&mut run) {
            got.push(observer);
            if observer == A {
                bus.unsubscribe(C);
            }
        }
        bus.finish_dispatch(run);

        assert_eq!(got, vec![A, B], "снятый впереди получил рассылку по снимку");
        assert_eq!(bus.len(), 2);
    }

    /// ⭐ **Подписка ВО ВРЕМЯ рассылки в эту рассылку не попадает и никого не вытесняет.**
    ///
    /// Следствие двух инструкций сразу: `[ДИЗ 0x5ACA49: jge]` ставит новый узел с тем же кодом в
    /// КОНЕЦ поддиапазона, а `[ДИЗ 0x50F6C9..0x50F6D5]` снимает длину поддиапазона ДО цикла, и
    /// цикл идёт ровно столько ссылок (`[ДИЗ 0x50F6F7: dec esi]`).
    ///
    /// ⛔ КРАСНЕЕТ сразу на двух наивных записях:
    /// * «идти, пока код узла равен искомому» (пересчёт правого края живьём) — новичок `C` придёт
    ///   в ту же рассылку, выдача станет `[A, B, C]`;
    /// * «новый вытесняет последнего» (запись, стоявшая в доке до `N1f`) — выдача стала бы
    ///   `[A, C]`, и `B` рассылку потерял бы.
    #[test]
    fn subscribing_during_a_dispatch_joins_the_next_one_not_this_one() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        bus.subscribe(A, EntityEvent::TEAMMATE_NEW);
        bus.subscribe(B, EntityEvent::TEAMMATE_NEW);

        let mut run = bus.begin_dispatch(EntityEvent::TEAMMATE_NEW);
        let mut got = Vec::new();
        while let Some(observer) = bus.next(&mut run) {
            got.push(observer);
            if observer == A {
                // Обработчик `A` подписывает нового наблюдателя на ТОТ ЖЕ код.
                bus.subscribe(C, EntityEvent::TEAMMATE_NEW);
            }
        }
        bus.finish_dispatch(run);

        assert_eq!(
            got,
            vec![A, B],
            "подписавшийся из-под обработчика попал в свою же рассылку либо вытеснил соседа"
        );
        assert_eq!(bus.len(), 3, "узел новичка не заведён");
        // А в следующую рассылку он приходит — последним, по порядку подписки.
        assert_eq!(
            deliver(&mut bus, EntityEvent::TEAMMATE_NEW),
            vec![A, B, C],
            "новичок встал не в конец поддиапазона: место вставки ищет не upper_bound"
        );
    }

    // -- мутация 3: список не отсортирован по коду --------------------------------------------

    /// ⭐ **Список отсортирован по коду, и на этом держится сама рассылка**: и левый, и правый край
    /// диапазона ищутся ДВОИЧНЫМ поиском (`[ДИЗ 0x5AC99C: call 0x511000]`,
    /// `[ДИЗ 0x5AC9DF: call 0x5aca00]`).
    ///
    /// ⛔ КРАСНЕЕТ на вставке в хвост: двоичный поиск по неупорядоченному списку находит не тот
    /// край, и часть подписчиков рассылку не получает.
    #[test]
    fn the_list_stays_sorted_by_code_or_the_binary_search_loses_subscribers() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        // Подписки идут вразнобой — ровно так, как их подаёт игра.
        for (observer, raw) in [
            (A, 51),
            (B, 6),
            (C, 44),
            (A, 19),
            (B, 44),
            (C, 5),
            (A, 4),
            (B, 50),
        ] {
            bus.subscribe(observer, code(raw));
        }
        let ordered: Vec<u16> = bus.codes().into_iter().map(EntityEvent::raw).collect();
        assert_eq!(
            ordered,
            vec![4, 5, 6, 19, 44, 44, 50, 51],
            "список не отсортирован по коду"
        );

        // И каждая рассылка находит ВСЕХ своих.
        assert_eq!(deliver(&mut bus, code(4)), vec![A]);
        assert_eq!(deliver(&mut bus, code(5)), vec![C]);
        assert_eq!(deliver(&mut bus, code(6)), vec![B]);
        assert_eq!(deliver(&mut bus, code(19)), vec![A]);
        assert_eq!(deliver(&mut bus, code(50)), vec![B]);
        assert_eq!(deliver(&mut bus, code(51)), vec![A]);
        // Код, на который никто не подписан, не выдаёт никого и соседей не задевает.
        assert!(deliver(&mut bus, code(45)).is_empty());
        assert!(deliver(&mut bus, code(3)).is_empty());
        assert!(deliver(&mut bus, code(99)).is_empty());
    }

    /// ⭐ Место вставки ищет `upper_bound`, а не `lower_bound` (`[ДИЗ 0x5ACA49: jge]`), поэтому
    /// среди РАВНЫХ кодов порядок оповещения — порядок подписки.
    ///
    /// ⛔ КРАСНЕЕТ на `lower_bound`: выдача перевернётся в `[C, B, A]`.
    #[test]
    fn equal_codes_are_notified_in_subscription_order() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        for observer in [A, B, C] {
            bus.subscribe(observer, EntityEvent::TEAMMATE_NEW);
        }
        assert_eq!(deliver(&mut bus, EntityEvent::TEAMMATE_NEW), vec![A, B, C]);
    }

    // -- мутация 4: конец рассылки без её начала -----------------------------------------------

    /// ⭐ **Курсор одной шины, отданный другой, ловится, а не уводит счётчик в минус.**
    ///
    /// Счётчик вложенности — это `сущность+0x1C` (`[ДИЗ 0x50F6B5: inc dword ptr [ebx]]` /
    /// `[ДИЗ 0x50F6FA: dec dword ptr [ebx]]`), и у оригинала пара `inc`/`dec` неразрывна: обе
    /// половины стоят в одной функции. У порта половины — два разных вызова, и разорвать их
    /// вызывающий может.
    ///
    /// ⛔ КРАСНЕЕТ на записи без сторожа: счётчик уходит в `-1`, условие уборки (`== 0`) не
    /// выполняется больше НИКОГДА, и всякая отписка навсегда становится «занулить, но не снять».
    /// Молча — ни одна другая проверка этого не увидит.
    #[test]
    #[should_panic(expected = "конец рассылки без её начала")]
    fn finishing_a_dispatch_that_never_began_is_caught_not_silently_negative() {
        let mut mine: ObserverBus<EntityEvent> = ObserverBus::new();
        let mut foreign: ObserverBus<EntityEvent> = ObserverBus::new();
        mine.subscribe(A, EntityEvent::DYING);

        let run = mine.begin_dispatch(EntityEvent::DYING);
        // Взведена шина `mine`, а конец рассылки отдан `foreign` — её счётчик пошёл бы в минус.
        foreign.finish_dispatch(run);
    }

    // -- прочее -------------------------------------------------------------------------------

    /// Вложенная рассылка изнутри обработчика: уборка занулённых откладывается до ВНЕШНЕГО конца.
    #[test]
    fn cleanup_waits_for_the_outermost_dispatch_to_finish() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        bus.subscribe(A, EntityEvent::DYING);
        bus.subscribe(B, EntityEvent::RETIRED);

        let mut outer = bus.begin_dispatch(EntityEvent::DYING);
        assert_eq!(bus.next(&mut outer), Some(A));
        // Обработчик `A` шлёт вложенное оповещение и по дороге отписывает `B`.
        let mut inner = bus.begin_dispatch(EntityEvent::RETIRED);
        assert_eq!(bus.next(&mut inner), Some(B));
        bus.unsubscribe(B);
        assert_eq!(bus.depth(), 2);
        bus.finish_dispatch(inner);
        assert_eq!(bus.depth(), 1);
        assert_eq!(bus.len(), 2, "уборка прошла на вложенном конце рассылки");
        assert_eq!(bus.next(&mut outer), None);
        bus.finish_dispatch(outer);
        assert_eq!(bus.len(), 1, "уборка не прошла на внешнем конце");
    }

    /// Номера узлов переиспользуются, и порядок от этого не портится.
    #[test]
    fn freed_nodes_are_reused_without_disturbing_the_order() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        for raw in [10u16, 20, 30] {
            bus.subscribe(A, code(raw));
        }
        bus.unsubscribe(A);
        assert!(bus.is_empty());
        for raw in [30u16, 10, 20] {
            bus.subscribe(B, code(raw));
        }
        assert_eq!(
            bus.codes()
                .into_iter()
                .map(EntityEvent::raw)
                .collect::<Vec<_>>(),
            vec![10, 20, 30]
        );
        assert_eq!(deliver(&mut bus, code(20)), vec![B]);
    }

    /// ⭐ **Озвучка подписана ровно на те шестнадцать кодов, что перечисляет `sub_57FC30`** — и
    /// на `43` она НЕ подписана, а на `52` подписана.
    ///
    /// ⛔ КРАСНЕЕТ на записи диапазоном («`19`, `36`, `38..=51`»), которая и стояла здесь до
    /// `N1f`: диапазон вписывает `43`, которого в функции нет
    /// (`[ДИЗ 0x57FC42..0x57FCEA]` — шестнадцать `push`, ни одного `push 0x2B`), и теряет `52`
    /// (`[ДИЗ 0x57FCEA: push 0x34]`).
    #[test]
    fn the_sound_strategy_subscribes_to_its_whole_list() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        for event in HUMAN_SOUND_STRATEGY_CODES {
            bus.subscribe(ObserverId::HUMAN_SOUND_STRATEGY, event);
        }
        assert_eq!(bus.len(), 16);
        let ordered: Vec<u16> = bus
            .codes_of(ObserverId::HUMAN_SOUND_STRATEGY)
            .into_iter()
            .map(EntityEvent::raw)
            .collect();
        // Ровно шестнадцать чисел `sub_57FC30`, по возрастанию (список шины отсортирован).
        assert_eq!(
            ordered,
            vec![19, 36, 38, 39, 40, 41, 42, 44, 45, 46, 47, 48, 49, 50, 51, 52],
            "набор подписок озвучки разошёлся с sub_57FC30"
        );

        // Четыре реплики о составе отряда доходят.
        for event in [
            EntityEvent::TEAMMATE_DISMISS,
            EntityEvent::TEAMMATE_LEAVE,
            EntityEvent::TEAMMATE_COME,
            EntityEvent::TEAMMATE_NEW,
        ] {
            assert_eq!(
                deliver(&mut bus, event),
                vec![ObserverId::HUMAN_SOUND_STRATEGY],
                "код {event} не дошёл до озвучки"
            );
        }
        // ⛔ А `43` до озвучки НЕ доходит: подписки на него у `sub_57FC30` нет вовсе, и запись
        // диапазоном была бы здесь видна.
        assert!(
            deliver(&mut bus, code(43)).is_empty(),
            "код 43 дошёл до озвучки: набор подписок записан диапазоном, а не снят с функции"
        );
        // …а `52` доходит — шестнадцатая подписка `[ДИЗ 0x57FCEA: push 0x34]`.
        assert_eq!(
            deliver(&mut bus, code(52)),
            vec![ObserverId::HUMAN_SOUND_STRATEGY],
            "код 52 до озвучки не дошёл: потеряна шестнадцатая подписка"
        );
        // А на смерть озвучка НЕ подписана: код 6 слушают другие наблюдатели.
        assert!(deliver(&mut bus, EntityEvent::DYING).is_empty());
    }
}
