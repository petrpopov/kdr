//! Шина оповещений сущности.
//!
//! `[ДИЗ 0x515A20..0x515A27]` `add ecx, 0x1c; jmp 0x5acb70` — у КАЖДОЙ сущности своя шина, два
//! слова по смещению `+0x1C`. **Глобального диспетчера нет:** `sub_518BA0` — двадцать два байта
//! пересылки
//! `sub_50F660(сущность + 0x1C, сущность, код, аргумент)`.
//!
//! | смещение | что |
//! |---|---|
//! | `+0x1C` | счётчик вложенности рассылки: `[ДИЗ 0x50F6B5: inc dword ptr [ebx]]` на входе, `[ДИЗ 0x50F6FA: dec dword ptr [ebx]]` на выходе |
//! | `+0x20` | голова двусвязного кольцевого списка узлов |
//!
//! Узел — 16 байт: `next(0)`, `prev(4)`, **код события (8)**, **указатель на наблюдателя (12)**.
//! Список отсортирован по коду — несущее свойство: вставка и рассылка ищут место ДВОИЧНЫМ поиском.
//!
//! | функция | роль |
//! |---|---|
//! | `sub_514900(сущность, наблюдатель, код)` | подписка, вставка по порядку кода |
//! | `sub_515A20(сущность, наблюдатель)` | отписка |
//! | `sub_5ACB70` | тело отписки |
//! | `sub_50F660(шина, отправитель, код, аргумент)` | рассылка |
//! | `sub_518BA0(сущность, код, аргумент)` | рассылка по шине сущности |
//!
//! # ⛔ Четыре несущих свойства (каждое отсекает «очевидную» реализацию)
//!
//! ## 1. Отписка идёт ТОЛЬКО по наблюдателю; код события НЕ сверяется
//!
//! `[ДИЗ 0x5ACBB3: push dword ptr [ebp + 8]]` и `[ДИЗ 0x5ACBD3: lea eax, [ebp + 8]]` — в обе ветки
//! уходит ОДНО значение, единственный аргумент `sub_515A20`, и сравнивается с `узел[3]`
//! (наблюдателем); кода (`узел[2]`) не касается ни одна инструкция.
//! ⇒ **один вызов снимает ВСЕ подписки наблюдателя на сущности**: `sub_585690`
//! (`PlayerTeamSpectator`) подписывает по два раза (коды 4 и 5), парная `sub_585890` отписывает по
//! одному. Это устройство, а не ошибка разведки.
//! [`ObserverBus::unsubscribe`] — БЕЗ параметра кода: он был бы дефектом (половина подписок
//! `PlayerTeamSpectator` пережила бы отписку).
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
//! ⇒ пока идёт рассылка, узел нельзя выкинуть из-под обхода: `sub_50F660` считает длину
//! поддиапазона ОДИН РАЗ до цикла (`[ДИЗ 0x50F6C9..0x50F6D5]`) и идёт ровно столько ссылок (`[ДИЗ
//! 0x50F6F5: mov edi,[edi]; 0x50F6F7: dec esi]`).
//! Уборка занулённых — в конце рассылки и только когда счётчик вернулся к нулю: `[ДИЗ 0x50F6FA: dec
//! dword ptr [ebx]; 0x50F703: jne 0x50f766]`, далее `0x50F739 call 0x5ad4f0` (`remove_copy`) и
//! `0x50F759` — освобождение хвостовых узлов по 16 байт.
//! ⚠️ `std::remove` на списке — СДВИГ СОДЕРЖИМОГО вперёд (`sub_50BBA0`/`sub_50BBF0` пишут
//! `dst[2]`/`dst[3]` из `src`), а не перецепка узлов; [`ObserverBus::remove_erase`] делает ровно
//! это. Реализация, выкидывающая узел сразу,
//! уводит обход на чужого наблюдателя — на этом краснеет
//! `an_observer_that_unsubscribes_itself_does_not_swallow_its_neighbour`.
//!
//! ## 3. Рассылка пропускает занулённые узлы
//!
//! `[ДИЗ 0x50F6E0..0x50F6E5]` `mov ecx, [edi + 0xc]; test ecx, ecx; je 0x50f6f5` — узел с нулевым
//! наблюдателем пропускается, но СЧЁТ всё равно уменьшается. Обработчик — **слот 1** таблицы
//! методов наблюдателя `[ДИЗ 0x50F6F2: call dword ptr [eax + 4]]`,
//! аргументы `[ДИЗ 0x50F6E7..0x50F6EF]`: `push аргумент; push код; push отправитель`, приёмник —
//! сам наблюдатель.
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
//! Код `4` на шине сущности — «параметры обзора изменились», на шине менеджера — «тело снято с
//! уровня» (`sub_5C6960`). Поэтому ДВА РАЗНЫХ ТИПА кода — [`EntityEvent`] и [`ManagerEvent`], шина
//! по ним обобщена: два словаря в один не сложить даже опечаткой.
//! ⚠️ Границу защиты держит система типов (проверок писать бессмысленно), но обход есть:
//! `EntityEvent::from_raw(m.raw())` собирается, оба конструктора публичны. Такого перевода в порту
//! нет и заводить нельзя: число из словаря в словарь меняет смысл.
//! Что порт РЕАЛЬНО шлёт по какой шине, меряется на настоящем пути гибели —
//! `crates/kdgame/tests/logic_observer_bus_wiring.rs`,
//! `a_death_sends_six_then_three_then_five_and_the_three_comes_from_the_manager_bus`.
//! Третья шина оригинала — кампании (`dword_70FD78`, код `2` = «фаза изменилась», `[ДИЗ 0x54BFE5]`)
//! — своего типа здесь НЕ имеет: у порта нет пути, рассылающего по ней, а словарь без отправителя —
//! код, которого игра не зовёт.
//!
//! # ⛔ Долг: вторая функция подписки НЕ перенесена
//!
//! У оригинала подписок две. Вторая зовётся из базового конструктора сущности и вешает на КАЖДУЮ
//! рождающуюся сущность пару кодов `27` и `31` наблюдателем — глобальным синглтоном; в конце ещё
//! наращивает счётчик в наблюдателе.
//! ⛔ **Адреса нарочно не выписаны ни здесь, ни в коде порта**: цитата дала бы в реестре
//! соответствий (`crates/kdgame/oracle/portmap.generated.json`) строку «подключено» за одно
//! упоминание в доке.
//! Не перенесена потому, что обработчик этого наблюдателя (слот 1) разведкой НЕ прочитан, а кодов
//! `27` и `31` порт не шлёт ниоткуда: подписка без обработчика и отправителя — «написано, не
//! вызывается» в чистом виде. Переносить с разведкой обработчика одной задачей.
//!
//! # Решение порта: чем представлен наблюдатель
//!
//! У оригинала наблюдатель — сырой указатель на объект плюс слот 1 его таблицы методов; в Rust ни
//! того, ни другого нет, **представление — решение порта**. Выбрано самое узкое, сохраняющее
//! наблюдаемое поведение:
//! **[`ObserverId`] — непрозрачный номер РОЛИ**, рассылка отдаёт его вызывающему, который зовёт
//! нужный код. Почему не `Rc<RefCell<dyn EntityObserver>>`:
//! * обработчики порта — методы `GameScene`, им нужен доступ ко всей сцене, указатель на
//!   «объект-наблюдатель» дал бы лишь лишнее владение;
//! * личность нужна для одного — **отписки по личности** (свойство 1); номер достаточен, `Rc`
//!   навязал бы сравнение указателей;
//! * шина лежит внутри записи реестра (`сущность+0x1C`), запись — `Body`; `RefCell` внутри сделал
//!   бы невозможной обычную правку тела на месте.
//!
//! ⚠️ **Отличие от оригинала.** У движка личность — АДРЕС объекта: два `HumanSoundStrategy` на
//! разных сущностях — два наблюдателя. Здесь номер общий на роль, наблюдателей различает ТА ШИНА,
//! на которой они сидят.
//! Пока роль подписывается на сущность один раз, разницы нет; роли с двумя экземплярами на ОДНОЙ
//! шине потребуется пара «роль + экземпляр».
//!
//! ## ✅ Сомнение по коду `27` снято: двух экземпляров одной роли там нет
//!
//! Отчёт разведки перечислял на коде `27` трёх подписчиков — `GameFormImp`, `sub_57F180`,
//! `sub_582BA0` (класс последних двух не назван); окажись они двумя экземплярами одного класса,
//! номер роли стал бы дефектом переноса.
//! По таблицам методов (`vtables.tsv:5813-5821`,
//! `~/.cache/kdr-recon/kdgame/classes/StrategyDetail__UsualFastAccessStrategy.c`): **обе функции —
//! ОДНОГО класса `StrategyDetail::UsualFastAccessStrategy`** (таблицы `0x694AAC` и `0x694ACC`,
//! множественное наследование `FastAccessStrategy` + `EntityObserver`), конструктор и метод одного объекта:
//! * `sub_57F180` — конструктор: `[ДИЗ 0x57F1C3: mov dword ptr [esi], 0x694aac]`, `[ДИЗ 0x57F1C9:
//!   mov dword ptr [edi], 0x694acc]`, затем `[ДИЗ 0x57F1D6: mov [esi+0xc], ecx]` (запомнил
//!   сущность) и, только если она не нулевая
//!   (`[ДИЗ 0x57F1D9: test ecx,ecx; 0x57F1DB: je 0x57F21E]`), две подписки наблюдателя `this+4`:
//!   `[ДИЗ 0x57F1DD: push 0x1b]` (27) и `[ДИЗ 0x57F1E8: push 0x1c]` (28);
//! * `sub_582BA0` — **слот 2 той же таблицы `0x694AAC`**, совмещённые сохранение/загрузка; в ветке
//!   ЗАГРУЗКИ находит сущность по номеру, кладёт в `this+12` и подписывает ТОГО ЖЕ наблюдателя
//!   `this+4` на 27 и 28 `[ПСК]`.
//!
//! ⇒ пути взаимно исключающие: свежий объект подписывается в конструкторе, поднятый из сохранения —
//! при загрузке. На коде `27` сидят два РАЗНЫХ класса (`GameFormImp` и `UsualFastAccessStrategy`),
//! по экземпляру.
//! `[ВЫВ]` **Номер роли ничего не теряет; это долг переноса (кода `27` порт не шлёт), а не дефект
//! представления.**

use std::fmt;

/// Номер узла «за концом списка»: список у оригинала кольцевой с головой-часовым, здесь конец
/// назван явно (часового в `Vec`-слэбе изобразить нечем).
const END: usize = usize::MAX;

/// Кто слушает — непрозрачный номер РОЛИ наблюдателя (разбор — док модуля).
/// ⛔ Значения — внутренняя нумерация порта, не адреса и не коды оригинала; сверять с бинарником
/// нельзя.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObserverId(u16);

impl ObserverId {
    /// `StrategyDetail::HumanSoundStrategy` — озвучка тела, на шине СВОЕГО тела.
    /// Подписка — `sub_57FC30`, обработчик — `sub_583800` (слот 1 таблицы `0x694A38`).
    pub const HUMAN_SOUND_STRATEGY: Self = Self(1);

    /// Приёмник «кто-то погиб» на шине МЕНЕДЖЕРА сущностей — у порта кампания
    /// (`logic::pol::runtime`): смерть заводит `dead(X)` и триггеры `on_kill`/`on_dead`.
    pub const CAMPAIGN_DEATHS: Self = Self(2);

    /// `RespawnerDeadList` (`dword_710E74`) и оба поимённых списка — приёмник ТОГО ЖЕ оповещения
    /// `3` шины менеджера: `sub_579DF0` — слот 1 базы 2 синглтона, читающий груз `{victim, killer,
    /// suppress}` (`[ДИЗ 0x579DF6: cmp dword ptr [edx+8], 0]`)
    /// и передающий смерть `sub_57A1A0` (инкремент счётчика) и `sub_579670`/`sub_5795E0` (поимённые
    /// множества). Обработчик порта — `GameScene::respawner_hears_a_death`.
    pub const RESPAWNER_DEAD_LIST: Self = Self(3);

    /// Опыт за убийство и штраф морали при смерти — третий приёмник оповещения `3`: обработчик
    /// смерти `sub_50F7F0` (из `sub_5106A0`, тип `3`) штрафует одноимённых (`sub_5274C0`) и, если
    /// сторона убийцы 4, раздаёт опыт `sub_526770`.
    /// Обработчик порта — `GameScene::experience_hears_a_death`.
    pub const SHARED_EXPERIENCE: Self = Self(4);

    /// Фракции-движок: `EnemyDetector` (синглтон `dword_710E5C`) — четвёртый приёмник оповещения
    /// `3`: ctor `sub_573B50` подписывается ключом `3`, обработчик — слот 1 `sub_575330` («убил
    /// члена фракции → вся фракция враг»; таблица `scripts/logic/alignment.txt`).
    /// Обработчик порта — `GameScene::enemy_detector_hears_a_death`, состояние —
    /// [`crate::logic::alignment::RuntimeEnemies`].
    pub const ENEMY_DETECTOR: Self = Self(5);
}

/// Код события на шине СУЩНОСТИ (`сущность+0x1C`), отправитель — сама сущность.
/// Диапазон у оригинала `1..=55`; строк-имён у кодов в бинарнике нет. Имена заведены ТОЛЬКО кодам с
/// разведанным смыслом, которые порт шлёт;
/// остальные ходят непрозрачным числом ([`EntityEvent::from_raw`]) — выдуманное имя было бы
/// дефектом, даже при совпавшем поведении.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityEvent(u16);

impl EntityEvent {
    /// **`5` — выбывание завершено**: после стратегии гибели и ПЕРЕД снятием записи, `[ДИЗ
    /// 0x518C1D: push 5]`.
    pub const RETIRED: Self = Self(5);

    /// **`6` — «умираю»**: первое, что делает `sub_518BC0`, `[ДИЗ 0x518BD0: push 6]`.
    pub const DYING: Self = Self(6);

    /// **`7` — «биты места сменились»**: шлют два места, оба про носителя.
    /// 1. `sub_51FAD0`, хвост переключателя пары `0x10000`/`0x20000` `[ДИЗ 0x51FB22: push 7]`. ⚠️
    ///    Отправитель и приёмник — САМ ПАССАЖИР (`ecx` из `[контекст+0x114]`), оповещение уходит
    ///    ТОЛЬКО если слово действительно изменилось (`[ДИЗ 0x51FB1A: cmp esi, [ecx+8]]`, `[ДИЗ
    ///    0x51FB1E: je]`).
    /// 2. `sub_515920`, обёртка высадки `[ДИЗ 0x51593D: push 7]`. ⚠️ Приёмник — НОСИТЕЛЬ (`ecx =
    ///    [контекст+0x4C]`), оповещение уходит **безусловно**: развилка `[ДИЗ 0x51592B: je
    ///    0x515938]` пропускает только вызов слота 5, а не рассылку.
    pub const PLACE_CHANGED: Self = Self(7);

    /// **`0x23` (35) — «перекрась подпись фракции»**: рассылку ведёт хвост `sub_577A20` — команды
    /// всей подкоманде по имени, когда смена отношения коснулась ИГРОКА (`[ДИЗ 0x577B45: push 0x23;
    /// 0x577B47: push 0; 0x577B4B: call 0x518ba0]`, аргумент `0`).
    /// Каждой сущности группы, у которой имя подкоманды совпало (`[ДИЗ 0x577AA1..0x577AB4]`:
    /// `sub_4FB390` → слот `+12` таблицы `CommonAIContext` → сравнение строк), уходит оповещение;
    /// читатель — подписчик `GraphEntity` `sub_547DD0`, `case 35`, перерисовка подписи.
    /// ⚠️ У порта подписчика на `0x23` нет, цвет подписи от него не зависит:
    /// [`crate::level::scene::GameScene`] считает его КАЖДЫЙ кадр по живым данным
    /// (`banners::colour` от `is_hostile_to_player`). Событие переносится ради самой точки входа —
    /// `GameScene::notify_player_relation_changed`.
    pub const FACTION_LABEL_REPAINT: Self = Self(0x23);

    /// **`0x33` (51) — «попасть внутрь не удалось»**: `[ДИЗ 0x56BC72: push 0x33]` в `sub_56BB00`,
    /// щелчок по машине, где некому сидеть за рулём.
    /// Уходит бойцу отряда, который в ней СИДИТ; подписана озвучка тела
    /// ([`HUMAN_SOUND_STRATEGY_CODES`], `[ДИЗ 0x57FCDF: push 0x33]`).
    pub const ENTRY_FAILED: Self = Self(0x33);

    /// **`0x2C` — «меня выгнали»**: `[ПСК] sub_589E10` шлёт уходящему, подключ `dismiss:`.
    pub const TEAMMATE_DISMISS: Self = Self(0x2C);

    /// **`0x2D` — «наш ушёл»**: тот же `sub_589E10`, каждому оставшемуся, подключ `leave:`.
    pub const TEAMMATE_LEAVE: Self = Self(0x2D);

    /// **`0x2E` — «я вступил»**: `[ДИЗ 0x528BF0: push 0x2e]` новичку, подключ `come:`.
    pub const TEAMMATE_COME: Self = Self(0x2E);

    /// **`0x2F` — «пришёл новенький»**: `[ДИЗ 0x528C5E: push 0x2f]` каждому остальному члену
    /// команды 4, подключ `new:`.
    pub const TEAMMATE_NEW: Self = Self(0x2F);

    /// Код без заведённого имени — непрозрачное число.
    #[must_use]
    pub const fn from_raw(code: u16) -> Self {
        Self(code)
    }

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

/// Код события на шине МЕНЕДЖЕРА сущностей (синглтон `sub_52B9D0()`), отправитель — `0` (`[ДИЗ
/// 0x518BFB: push 0]`), а НЕ сущность.
/// ⛔ Числа пересекаются с [`EntityEvent`] и значат там другое (`3`, `4`, `5`, `9`, `0x19` есть в
/// обоих): тип разный нарочно.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManagerEvent(u16);

impl ManagerEvent {
    /// **`3` — «кто-то погиб»**, нагрузка `{жертва, убийца, 0}`: `[ДИЗ 0x518BE3: mov [ebp-0xc],
    /// eax` (жертва) `; 0x518BE6: mov [ebp-8], edi` (убийца) `; 0x518BE9: mov [ebp-4], 0]`, затем
    /// `[ДИЗ 0x518BF9: push 3]`.
    pub const SOMEBODY_DIED: Self = Self(3);

    /// **`9` — «отношение сил изменилось»**: хвост писателя `sub_577D30` ([ПСК 0x577D30:
    /// `sub_52B9D0(); sub_50F660(0, 9, 0)`]), ТОЛЬКО на изменившемся направлении — внутри гейта
    /// `cur != rel` ([ДИЗ 0x577DFD]), рядом с рассылкой слушателям строк
    /// ([ПСК 0x577E15: `sub_577840(this + 1, A, B, rel)`]). Нагрузка и отправитель — нули.
    /// ⚠️ У порта подписчика на `9` нет — событие переносится ради живой точки входа, как `0x23`;
    /// строку в ленте пишет отдельный слушатель `PrintForceRelationChange` (`sub_510CB0`) —
    /// [`crate::level::scene::GameScene::print_relation_change`].
    pub const FORCE_RELATION_CHANGED: Self = Self(9);

    /// Код без заведённого имени.
    #[must_use]
    pub const fn from_raw(code: u16) -> Self {
        Self(code)
    }

    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }
}

/// На что подписывается озвучка тела — `sub_57FC30`, **шестнадцать** подписок подряд.
/// ⛔ Список СНЯТ С ФУНКЦИИ, а не выведен из удобного диапазона: каждая подписка — пара `push <код>;
/// call 0x514900`, все шестнадцать по адресу `push`:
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
/// ⚠️ **Кода `43` среди них НЕТ, а код `52` ЕСТЬ.** Прежний порт записывал сплошным диапазоном
/// («`19`, `36` и `38..=51`») ради красоты строки — он вписывал `43` и терял `52` (то же
/// расхождение было в отчёте разведки, исправлено там).
/// Код `43` слушают ДРУГИЕ наблюдатели (`sub_56CA00`, `sub_56D830`, `sub_57FD00`), а что у
/// `sub_583800` на него нет ветки, к подписке отношения не имеет. Переносится ЦЕЛИКОМ, а не
/// «сколько порт умеет играть»: подписка — часть устройства.
/// Разведанный смысл (имён нет, порт их не шлёт): `19` видел взрыв термоплазмы, `36` оружие в руках
/// сменилось, `38` удачное попадание, `39` по мне попали тяжело, `40` принял приказ идти, `41` меня
/// выбрали, `42` принял приказ атаковать,
/// `44`–`47` реплики о составе отряда, `48`/`49` враг взорван, `50` открыть удалось, `51` попасть
/// внутрь не удалось, `52` получил дробовик.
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
    EntityEvent::ENTRY_FAILED,
    EntityEvent::from_raw(52),
];

/// Четвёртый аргумент рассылки — тот `void *`, который `sub_50F660` кладёт последним (`[ДИЗ
/// 0x50F6E7: push dword ptr [ebp + 0x10]]`).
/// Вариантов столько, сколько нагрузок порт реально шлёт: у оригинала указатель на что угодно, у
/// порта — перечисление.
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
    /// **Груз кода `38` «lucky strike»** — `sub_584D60` кладёт жертву (`[0x584D6E: v39 = a2;
    /// sub_518BA0(shooter, 0x26, &v39)]`), по ней обработчик `sub_583800` спрашивает враждебность
    /// (`sub_5767A0(отношения, я, груз)`).
    Target {
        /// Тело-адресат вопроса (у кода `38` — в кого попали).
        body: usize,
    },
}

/// Один узел списка — те же 16 байт оригинала, ссылки номерами слэба, а не адресами.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node<E> {
    next: usize,
    prev: usize,
    code: E,
    /// `None` — занулённый указатель наблюдателя (`[ДИЗ 0x5ACB9F: call 0x50bbf0]`).
    observer: Option<ObserverId>,
}

/// Одна идущая рассылка — сохраняемое значение, как [`crate::logic::registry::Cursor`].
/// `[ДИЗ 0x50F6C9..0x50F6D5]` длина поддиапазона считается ОДИН РАЗ до цикла, цикл идёт ровно
/// столько ссылок — поэтому два поля, а не «пока не дошли до конца».
/// ⛔ **НЕ `Copy` и не `Clone`, нарочно.** Курсор — взведённый счётчик вложенности чужой шины,
/// копируемость — дефект: курсор, отданный в [`ObserverBus::finish_dispatch`] дважды, уводит
/// счётчик в минус
/// (уборка занулённых не сработает больше НИКОГДА, отписка навсегда «занулить, но не снять»), а
/// курсор одной шины на другой индексирует чужой слэб — паника посреди игрового цикла. Тип
/// закрывает оба края: `begin_dispatch` отдаёт значение, `finish_dispatch` его СЪЕДАЕТ.
#[derive(Debug, PartialEq, Eq)]
pub struct Dispatch {
    at: usize,
    left: usize,
}

/// Шина оповещений: счётчик вложенности плюс список узлов, отсортированный по коду.
/// Обобщена по типу кода нарочно (свойство 4 в доке модуля).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserverBus<E> {
    /// `сущность+0x1C` — счётчик вложенности рассылки.
    depth: i32,
    /// Первый и последний узлы списка (`сущность+0x20` — голова у оригинала).
    head: usize,
    tail: usize,
    /// Слэб узлов: номер узла не меняется, пока узел жив, — на этом свойство 2.
    nodes: Vec<Node<E>>,
    /// Освободившиеся номера узлов.
    free: Vec<usize>,
    /// Сколько узлов в списке.
    /// У оригинала длина не хранится (`std::list` считает проходом `[ДИЗ 0x5ACA0C..0x5ACA17]`);
    /// здесь хранится, потому что тот проход нужен только для этого.
    len: usize,
}

// ⛔ `Default` не заведён нарочно: шина всегда создаётся вместе с записью реестра явным
// `ObserverBus::new()`, лишняя дверь — лишний способ завести шину не там, где заводит оригинал.
#[allow(clippy::new_without_default)]
impl<E> ObserverBus<E> {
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

    /// Сколько узлов в списке ПРЯМО СЕЙЧАС — мера свойства 2: отписка во время рассылки её НЕ
    /// меняет, зануляется только наблюдатель (`[ДИЗ 0x5ACB9F]`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Счётчик вложенности рассылки (`сущность+0x1C`).
    #[must_use]
    pub const fn depth(&self) -> i32 {
        self.depth
    }

    fn node_order(&self) -> Vec<usize> {
        let mut order = Vec::with_capacity(self.len);
        let mut at = self.head;
        while at != END && order.len() < self.len {
            order.push(at);
            at = self.nodes[at].next;
        }
        order
    }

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

    /// `std::upper_bound` по коду — первый узел, чей код СТРОГО БОЛЬШЕ заданного (не `lower_bound`:
    /// разница видна в порядке реплик).
    /// `[ДИЗ 0x5ACA46..0x5ACA4F]`:
    ///
    /// ```text
    /// 0x5aca46  cmp ebx, dword ptr [eax + 8]   ; искомый код против кода середины
    /// 0x5aca49  jge 0x5aca4f                   ; искомый >= кода середины -> шагнуть ВПРАВО
    /// 0x5aca4b  mov esi, edi                   ; иначе сузить влево
    /// ```
    ///
    /// «Шагнуть вправо при коде середины `<=` искомого» — это `upper_bound`; у `lower_bound` было
    /// бы `код середины < искомого`. Вставка — ПЕРЕД найденным узлом (`[ДИЗ 0x514954..0x51495B]`,
    /// четыре присваивания перецепки),
    /// значит новый подписчик встаёт ПОСЛЕ всех прежних с тем же кодом: порядок оповещения —
    /// порядок подписки.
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

    fn alloc(&mut self, node: Node<E>) -> usize {
        if let Some(slot) = self.free.pop() {
            self.nodes[slot] = node;
            slot
        } else {
            self.nodes.push(node);
            self.nodes.len() - 1
        }
    }

    /// Подписка ≙ `sub_514900(сущность, наблюдатель, код)`.
    /// `[ДИЗ 0x514931: call 0x5aca00]` ищет место (`upper_bound`), `[ДИЗ 0x514948: call 0x520450]`
    /// заводит узел из пары `{код, наблюдатель}`, `[ДИЗ 0x514954..0x51495B]` цепляет его ПЕРЕД
    /// найденным.
    /// ⛔ Повторная подписка того же наблюдателя на другой код — ВТОРОЙ узел, а не правка первого:
    /// `sub_585690` подписывает `PlayerTeamSpectator` на 4 и на 5 двумя вызовами.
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

    /// Отписка. **Кода события у неё НЕТ** — устройство (свойство 1 в доке модуля: адреса обеих
    /// половин и инструкции там же).
    /// Развилка по счётчику вложенности: идёт рассылка — наблюдатель зануляется на месте, длина та
    /// же; не идёт — `remove` + `erase`.
    /// ⛔ **Игрой пока не зовётся — названо вслух.** У оригинала её зовут 116 мест, ближайшее к
    /// порту — `PlayerTeamSpectator`: подписывает наблюдателя на КАЖДОГО члена отряда двумя кодами
    /// и снимает одним вызовом. Ни его, ни другого наблюдателя,
    /// живущего дольше своей сущности, у порта нет, а у имеющихся шина умирает вместе с записью
    /// реестра; вызывающий появится с наблюдателем, переживающим сущность.
    /// ⛔ Убрать нельзя: «отписка по личности, а не по коду» — несущее свойство оригинала, без
    /// реализации его нечем выразить и проверить. Адреса оставлены в доке модуля: цитата здесь
    /// завела бы в реестре соответствий запись без вызывающего
    /// (как у [`crate::logic::registry::Registry::erase_matching`]).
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

    /// `std::remove(first, last, value)` плюс `list::erase(new_end, end)` — идиома `[ДИЗ 0x5ACBCB:
    /// call 0x50bba0; 0x5ACBDA: call 0x520800]`.
    /// ⚠️ `sub_50BBA0` СДВИГАЕТ СОДЕРЖИМОЕ уцелевших узлов вперёд (`dst[2]=src[2]; dst[3]=src[3]`)
    /// и лишь потом освобождает хвост — узлы не перецепляются.
    /// Здесь так же; поэтому снятие защиты по счётчику уводит идущую рассылку на чужого
    /// наблюдателя, а не «просто пропускает удалённого».
    fn remove_erase(&mut self, drop_it: impl Fn(&Node<E>) -> bool) {
        let order = self.node_order();
        // ⚠️ Ранний выход порта: у оригинала его нет (`std::remove` всё равно прошёл бы список), но
        // отписок в живой игре нет вовсе, а конец КАЖДОЙ рассылки заходит сюда. Выход по «ни один
        // узел не подходит» наблюдаемого поведения не меняет.
        // Холостой вызов `sub_50BBA0` оригиналу тоже не нужен.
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

    /// Начало рассылки ≙ первая половина `sub_50F660`: `[ДИЗ 0x50F6B5: inc dword ptr [ebx]]` —
    /// счётчик вложенности вверх, затем поддиапазон узлов с ЭТИМ кодом (`sub_5AC910` =
    /// `std::equal_range`, `[ДИЗ 0x5AC99C]` + `[ДИЗ 0x5AC9DF]`) и его длина (`[ДИЗ
    /// 0x50F6C9..0x50F6D5]`).
    /// ⛔ **Длину считает ОДИН РАЗ, и подписка во время рассылки в ЭТУ рассылку не попадает.** Три
    /// шага вывода, каждый от инструкции:
    /// 1. вставка идёт по `upper_bound` (`[ДИЗ 0x5ACA49: jge]`): новый узел с тем же кодом встаёт
    ///    ЗА всеми прежними равными — в конец поддиапазона;
    /// 2. обход идёт ровно `left` ссылок, `left` снят ДО цикла (`[ДИЗ 0x50F6C9..0x50F6D5]`) — до
    ///    нового хвостового узла он не доходит;
    /// 3. узел с ДРУГИМ кодом внутрь поддиапазона попасть не может: список отсортирован.
    /// ⇒ никого он не вытесняет: длина поддиапазона выросла, пройденный отрезок прежний. (Прежняя
    /// запись утверждала обратное — «попадёт в обход и вытеснит последнего»; поведение кода не
    /// менялось, неверен был ВЫВОД, а это дефект.)
    pub fn begin_dispatch(&mut self, code: E) -> Dispatch {
        self.depth += 1;
        let lo = self.lower_bound(code);
        let hi = self.upper_bound(code);
        Dispatch {
            at: lo,
            left: self.distance(lo, hi),
        }
    }

    /// Следующий наблюдатель рассылки ≙ тело цикла `[ДИЗ 0x50F6E0..0x50F6F8]`: занулённый узел
    /// пропускается (`test ecx, ecx; je`), счёт всё равно уменьшается (`dec esi`). Читает список
    /// ЖИВЬЁМ, а не по снимку: отписанный из-под предыдущего обработчика эту рассылку не получит.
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

    /// Конец рассылки ≙ хвост `sub_50F660`: `[ДИЗ 0x50F6FA: dec dword ptr [ebx]; 0x50F703: jne
    /// 0x50f766]` — счётчик вниз, и ТОЛЬКО при возврате к нулю убираются занулённые узлы (`[ДИЗ
    /// 0x50F739: call 0x5ad4f0]` — `remove_copy` со значением `0`, затем освобождение хвоста по 16
    /// байт `[ДИЗ 0x50F759]`).
    /// ⛔ Счётчик обязан быть взведён: `dec` без парного `inc` увёл бы его в минус, условие уборки
    /// (`== 0`) не выполнилось бы больше НИКОГДА, и отписка навсегда осталась бы «занулить, но не
    /// снять»; ловится только тестом. Два запора: `debug_assert` в отладке и уборка по `<= 0`
    /// вместо `== 0` в выпуске.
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

    /// Коды, на которые подписан наблюдатель, по порядку списка — шов для проверок; занулённые узлы
    /// снаружи не видны.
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

    /// **Один вызов отписки снимает ВСЕ подписки наблюдателя** — `[ДИЗ 0x5ACB70..0x5ACBE2]`, код не
    /// сверяется ни в одной ветке.
    /// ⛔ КРАСНЕЕТ на реализации с параметром кода: `PlayerTeamSpectator` подписывается на 4 и 5
    /// (`sub_585690`), а отписывается ОДИН раз (`sub_585890`).
    #[test]
    fn one_unsubscribe_takes_every_subscription_of_that_observer() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        // Ровно `sub_585690` (`PlayerTeamSpectator`): два кода, один наблюдатель, одна сущность.
        // Код `4` («параметры обзора изменились») имени не имеет: порт его не шлёт, а имя без
        // отправителя — мёртвая запись в реестре соответствий.
        bus.subscribe(A, code(4));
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
        assert!(deliver(&mut bus, code(4)).is_empty());
    }

    /// **Отписка ВО ВРЕМЯ рассылки зануляет узел, а не выкидывает** — `[ДИЗ 0x5ACB77]`, развилка по
    /// счётчику вложенности.
    /// `A` отписывает сам себя из-под своего оповещения: оба соседа обязаны уцелеть, длина списка —
    /// остаться прежней до конца рассылки.
    /// ⛔ КРАСНЕЕТ на реализации без счётчика: `std::remove` сдвигает СОДЕРЖИМОЕ узлов вперёд (`[ДИЗ
    /// 0x5ACBCB: call 0x50bba0]`), узел под обходом начинает нести СЛЕДУЮЩЕГО наблюдателя — `B`
    /// пропадёт, `C` придёт вместо него.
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

    /// Отписанный ВПЕРЕДИ обхода этой же рассылки её уже НЕ получает: `[ДИЗ 0x50F6E3: test ecx,
    /// ecx; je]` читает узел живьём.
    /// ⛔ КРАСНЕЕТ на «снять список получателей и разослать по снимку».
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

    /// **Подписка ВО ВРЕМЯ рассылки в эту рассылку не попадает и никого не вытесняет.** Следствие
    /// двух инструкций: `[ДИЗ 0x5ACA49: jge]` ставит новый узел с тем же кодом в КОНЕЦ
    /// поддиапазона, а `[ДИЗ 0x50F6C9..0x50F6D5]` снимает длину ДО цикла, цикл идёт ровно столько
    /// ссылок (`[ДИЗ 0x50F6F7: dec esi]`).
    /// ⛔ КРАСНЕЕТ на двух наивных записях: «идти, пока код узла равен искомому» (новичок `C` придёт
    /// в ту же рассылку, выдача `[A, B, C]`) и «новый вытесняет последнего» (выдача `[A, C]`, `B`
    /// теряет рассылку).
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
        // А в следующую рассылку он приходит последним, по порядку подписки.
        assert_eq!(
            deliver(&mut bus, EntityEvent::TEAMMATE_NEW),
            vec![A, B, C],
            "новичок встал не в конец поддиапазона: место вставки ищет не upper_bound"
        );
    }

    /// **Список отсортирован по коду, и на этом держится рассылка**: левый и правый края диапазона
    /// ищутся ДВОИЧНЫМ поиском (`[ДИЗ 0x5AC99C: call 0x511000]`, `[ДИЗ 0x5AC9DF: call 0x5aca00]`).
    /// ⛔ КРАСНЕЕТ на вставке в хвост: поиск по неупорядоченному списку находит не тот край, часть
    /// подписчиков рассылку не получает.
    #[test]
    fn the_list_stays_sorted_by_code_or_the_binary_search_loses_subscribers() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        // Подписки вразнобой — как их подаёт игра.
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

        // Каждая рассылка находит ВСЕХ своих.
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

    /// Место вставки ищет `upper_bound`, а не `lower_bound` (`[ДИЗ 0x5ACA49: jge]`), поэтому среди
    /// РАВНЫХ кодов порядок оповещения — порядок подписки.
    /// ⛔ КРАСНЕЕТ на `lower_bound`: выдача перевернётся в `[C, B, A]`.
    #[test]
    fn equal_codes_are_notified_in_subscription_order() {
        let mut bus: ObserverBus<EntityEvent> = ObserverBus::new();
        for observer in [A, B, C] {
            bus.subscribe(observer, EntityEvent::TEAMMATE_NEW);
        }
        assert_eq!(deliver(&mut bus, EntityEvent::TEAMMATE_NEW), vec![A, B, C]);
    }

    /// **Курсор одной шины, отданный другой, ловится, а не уводит счётчик в минус.** Счётчик
    /// вложенности — `сущность+0x1C` (`[ДИЗ 0x50F6B5: inc dword ptr [ebx]]` / `[ДИЗ 0x50F6FA: dec
    /// dword ptr [ebx]]`), у оригинала пара `inc`/`dec` неразрывна (одна функция),
    /// у порта половины — два вызова, и разорвать их может вызывающий. ⛔ КРАСНЕЕТ на записи без
    /// сторожа: счётчик уходит в `-1`, условие уборки (`== 0`) не выполняется никогда, всякая
    /// отписка навсегда «занулить, но не снять» — молча.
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

    /// Номера узлов переиспользуются, порядок не портится.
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

    /// **Озвучка подписана ровно на шестнадцать кодов `sub_57FC30`** — на `43` НЕ подписана, на
    /// `52` подписана.
    /// ⛔ КРАСНЕЕТ на записи диапазоном («`19`, `36`, `38..=51`»): он вписывает `43`, которого в
    /// функции нет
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
        // Ровно шестнадцать чисел `sub_57FC30` по возрастанию (список шины отсортирован).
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
        // ⛔ `43` до озвучки НЕ доходит: подписки у `sub_57FC30` на него нет, запись диапазоном была бы видна.
        assert!(
            deliver(&mut bus, code(43)).is_empty(),
            "код 43 дошёл до озвучки: набор подписок записан диапазоном, а не снят с функции"
        );
        // ...а `52` доходит — шестнадцатая подписка `[ДИЗ 0x57FCEA: push 0x34]`.
        assert_eq!(
            deliver(&mut bus, code(52)),
            vec![ObserverId::HUMAN_SOUND_STRATEGY],
            "код 52 до озвучки не дошёл: потеряна шестнадцатая подписка"
        );
        // На смерть озвучка НЕ подписана: код 6 слушают другие наблюдатели.
        assert!(deliver(&mut bus, EntityEvent::DYING).is_empty());
    }
}
