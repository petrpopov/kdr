//! Звук: шина событий наблюдателей и журнал трассы.

use crate::level::scene::*;

impl GameScene {
    /// **`N1`: рассылка по шине СУЩНОСТИ** ≙ `sub_518BA0` → `sub_50F660(сущность + 0x1C,
    /// сущность, код, аргумент)`.
    ///
    /// `[ПСК 0x518BA0]` `return sub_50F660(this + 7, this, a2, a3)` — двадцать два байта, и вся
    /// работа в том, что **отправитель — сама сущность**, а шина берётся у неё же.
    ///
    /// Обход идёт ЖИВЬЁМ, а не по снимку: между наблюдателями шина никем не занята, и обработчик
    /// волен подписать или отписать кого угодно — устройство защиты разобрано в
    /// [`crate::logic::observers`], свойство 2.
    ///
    /// ⛔ **Край, которого у оригинала нет: обработчик снял запись реестра прямо во время рассылки
    /// по её же шине.** У движка это невыразимо — `sub_50F660` держит АДРЕС шины (`ebx`), а шина
    /// живёт в самой сущности, и снятие записи (`[ДИЗ 0x51F5C2, 0x51F5CD]`) уничтожает объект
    /// вместе со счётчиком. У порта же шина берётся по НОМЕРУ на каждом шаге, а `Registry::add`
    /// отдаёт ПЕРВЫЙ свободный слот — то есть тот же самый номер. Без сторожа было бы два дефекта
    /// сразу: курсор старой шины пошёл бы по узлам новой (паника по индексу в игровом цикле), а
    /// счётчик новой ушёл бы в минус на `finish_dispatch`.
    ///
    /// Различает «та же шина» / «уже другая» **счётчик вложенности**, то есть само
    /// `сущность+0x1C`: у идущей рассылки он взведён (`[ДИЗ 0x50F6B5: inc dword ptr [ebx]]`), у
    /// свежей шины нового жильца он ноль. Ничего порт-стороннего для этого заводить не пришлось.
    pub(in crate::level::scene) fn dispatch_entity_event(
        &mut self,
        entity: usize,
        code: EntityEvent,
        arg: EventArg,
    ) {
        let Some(body) = self.entities.payload_mut(entity) else {
            // Записи нет — нет и шины. У оригинала это невыразимо (шина лежит В сущности), у порта
            // номер могли освободить раньше; тихий выход, а не паника.
            return;
        };
        let mut run = body.bus.begin_dispatch(code);
        let mut delivered = Vec::new();
        // `depth() > 0` — «шина всё ещё та, на которой началась рассылка». Запись сняли — ушла и
        // шина вместе со счётчиком, ровно как у оригинала; слот занял новый жилец — его шина
        // нетронута (счётчик `0`), и мы к ней не прикасаемся.
        while let Some(observer) = self
            .entities
            .payload(entity)
            .filter(|body| body.bus.depth() > 0)
            .and_then(|body| body.bus.next(&mut run))
        {
            delivered.push(observer);
            self.deliver_entity_event(observer, entity, code, arg);
        }
        if let Some(body) = self
            .entities
            .payload_mut(entity)
            .filter(|body| body.bus.depth() > 0)
        {
            body.bus.finish_dispatch(run);
        }
        self.note_bus_dispatch(BusDispatch {
            bus: BusKind::Entity,
            sender: Some(entity),
            code: code.raw(),
            arg,
            delivered,
        });
    }

    /// **`N1`: рассылка по шине МЕНЕДЖЕРА сущностей**, `[ДИЗ 0x518BF0: call 0x52b9d0]`.
    ///
    /// ⛔ **Отправитель — `0`, а не сущность** `[ДИЗ 0x518BFB: push 0]`, и словарь кодов у этой
    /// шины СВОЙ ([`ManagerEvent`]). Сложить её с шиной сущности — значит начать доставлять код `4`
    /// («тело снято с уровня») подписчикам кода `4` шины сущности («обзор изменился»).
    pub(in crate::level::scene) fn dispatch_manager_event(
        &mut self,
        code: ManagerEvent,
        arg: EventArg,
    ) {
        let mut run = self.manager_bus.begin_dispatch(code);
        let mut delivered = Vec::new();
        while let Some(observer) = self.manager_bus.next(&mut run) {
            delivered.push(observer);
            self.deliver_manager_event(observer, code, arg);
        }
        self.manager_bus.finish_dispatch(run);
        self.note_bus_dispatch(BusDispatch {
            bus: BusKind::Manager,
            sender: None,
            code: code.raw(),
            arg,
            delivered,
        });
    }

    /// Обработчик наблюдателя шины сущности ≙ слот 1 его таблицы методов
    /// (`[ДИЗ 0x50F6F2: call dword ptr [eax + 4]]`), сигнатура
    /// `(наблюдатель, сущность-отправитель, код, аргумент)`.
    ///
    /// `N1f`: **груз доходит СЮДА**, а не теряется по дороге. До правки четвёртый аргумент
    /// (`[ДИЗ 0x50F6E7: push dword ptr [ebp + 0x10]]`) в подписи стоял, в журнале выглядел
    /// доставленным, а в обработчик не передавался вовсе.
    pub(in crate::level::scene) fn deliver_entity_event(
        &mut self,
        observer: ObserverId,
        sender: usize,
        code: EntityEvent,
        arg: EventArg,
    ) {
        // Ролей у порта пока две, и вторая сидит на другой шине. Наблюдатель, которому здесь ветки
        // нет, молча пропускается — ровно как `switch` без нужной ветки у `sub_583800`.
        if observer == ObserverId::HUMAN_SOUND_STRATEGY {
            self.human_sound_strategy(sender, code, arg);
        }
    }

    /// Обработчик наблюдателя шины менеджера.
    pub(in crate::level::scene) fn deliver_manager_event(
        &mut self,
        observer: ObserverId,
        code: ManagerEvent,
        arg: EventArg,
    ) {
        if observer == ObserverId::CAMPAIGN_DEATHS && code == ManagerEvent::SOMEBODY_DIED {
            self.campaign_hears_a_death(arg);
        }
        if observer == ObserverId::RESPAWNER_DEAD_LIST && code == ManagerEvent::SOMEBODY_DIED {
            self.respawner_hears_a_death(arg);
        }
        if observer == ObserverId::SHARED_EXPERIENCE && code == ManagerEvent::SOMEBODY_DIED {
            self.experience_hears_a_death(arg);
        }
        if observer == ObserverId::ENEMY_DETECTOR && code == ManagerEvent::SOMEBODY_DIED {
            self.enemy_detector_hears_a_death(arg);
        }
    }

    /// Записать рассылку в шов наблюдения ([`Self::bus_log`]), не давая ему расти без предела.
    pub(in crate::level::scene) fn note_bus_dispatch(&mut self, dispatch: BusDispatch) {
        if self.bus_log.len() == BUS_LOG_DEPTH {
            self.bus_log.pop_front();
        }
        self.bus_log.push_back(dispatch);
    }

    // Телеметрия headless-прогона (`kdr-harness`). Все писатели ниже — те же
    // функции, что совершают само событие; живой оконный запуск журнал не читает.

    /// Записать событие в шов телеметрии ([`Self::trace`]), не давая ему расти без предела —
    /// тот же приём, что у шва рассылок выше.
    pub(in crate::level::scene) fn note_trace(
        &mut self,
        kind: &str,
        actor: Option<usize>,
        target: Option<usize>,
        data: String,
    ) {
        if self.trace.len() == TRACE_DEPTH {
            self.trace.pop_front();
        }
        self.trace.push_back(TraceEvent {
            tick: self.trace_tick,
            seconds: self.clock_seconds,
            kind: kind.to_owned(),
            actor,
            target,
            data,
        });
    }
}

/// Сколько последних доставок держит шов наблюдения [`GameScene::bus_log`].
///
/// Ограничение — не устройство оригинала, а гигиена порта: рассылка идёт всю игру, и неограниченный
/// список стал бы утечкой. Глубины хватает на весь путь гибели (`6` → `3` → `5`) и на рассылку
/// реплик отряду из шести.
///
/// ⚠️ **Проверки забирают журнал КАЖДЫЙ кадр** ([`GameScene::debug_drain_bus_log`]), поэтому от
/// числа кадров они не зависят вовсе. Остаточное условие одно: глубина обязана быть больше, чем
/// число рассылок в ОДНОМ кадре.
///
/// **`R7`: глубина поднята с `64` до `512`, и вот почему.** Хвост загрузки уровня
/// ([`GameScene::broadcast_level_loaded`], `sub_50F780`) шлёт по рассылке КАЖДОЙ записи реестра —
/// на `redhot` это 65 подряд, то есть прежняя глубина теряла первые записи и проверка не могла
/// сказать, дошло ли событие до тела номер `1`. Потолок реестра — [`registry::SLOTS`] (256), так
/// что `512` покрывает такую рассылку с запасом даже вместе с соседними в том же кадре.
pub(in crate::level::scene) const BUS_LOG_DEPTH: usize = 512;

/// На какой из шин случилась доставка — `N1`, свойство 4 в доке [`crate::logic::observers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusKind {
    /// Шина сущности (`сущность+0x1C`), отправитель — она сама.
    Entity,
    /// Шина менеджера сущностей (`sub_52B9D0()`), отправитель — `0`.
    Manager,
}

/// Одна рассылка — шов наблюдения задачи `N1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusDispatch {
    /// Чья шина.
    pub bus: BusKind,
    /// Отправитель: сущность у шины сущности (`[ПСК 0x518BA0]`), `None` (`0`) у шины менеджера
    /// (`[ДИЗ 0x518BFB: push 0]`).
    pub sender: Option<usize>,
    /// Код события — ЧИСЛОМ, потому что словари у двух шин разные и общего типа у них нет; какой
    /// это словарь, говорит [`Self::bus`].
    pub code: u16,
    /// Четвёртый аргумент рассылки.
    pub arg: EventArg,
    /// Кому дошло, по порядку списка; пусто — подписчиков на этот код не нашлось.
    pub delivered: Vec<ObserverId>,
}

/// Сколько последних событий держит шов телеметрии headless-прогона ([`GameScene::debug_drain_trace`]).
///
/// Гигиена порта, а не устройство оригинала: очередь дренируется прогонщиком КАЖДЫЙ шаг,
/// поэтому глубина — это «сколько событий может случиться между двумя шагами сценария» с
/// запасом; всплеск выстрелов по отряду в один кадр укладывается многократно.
pub const TRACE_DEPTH: usize = 4096;

/// Одно событие трассы игры — шов телеметрии headless-прогона (`kdr-harness`).
///
/// В отличие от [`BusDispatch`] (точная копия одной рассылки шины оригинала) это СОБСТВЕННЫЙ
/// словарь порта: события «выстрел начат/пуля долетела/ход начался/тело умерло» в шинах есть
/// не все, а прогонщику нужны они все в одном формате. `data` — уже готовая к печати строка
/// «поле=значение» через пробел: словарь событий широкий, и отдельные структуры под каждый
/// вид дали бы десяток вариантов почти пустого перечисления.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceEvent {
    /// Сколько тиков (кадров логики) прожила сцена к моменту события.
    pub tick: u64,
    /// Секунды внутриигровых часов ([`GameScene::clock_seconds`]) на момент события.
    pub seconds: f32,
    /// Вид события: `shot_start` / `shot_hit` / `shot_done` / `walk_start` / `walk_end` /
    /// `turn_start` / `turn_end` / `spawn` / `death` / `relation` / `screen`.
    pub kind: String,
    /// Кто действовал (номер тела), когда событие про одно действующее тело.
    pub actor: Option<usize>,
    /// На кого действовали (номер тела), когда есть вторая сторона.
    pub target: Option<usize>,
    /// Дополнительные поля строки «ключ=значение», видоспецифичные.
    pub data: String,
}
