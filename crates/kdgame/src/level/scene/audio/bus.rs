//! Звук: шина событий наблюдателей и журнал трассы.

use crate::level::scene::*;

impl GameScene {
    /// Рассылка по шине СУЩНОСТИ ≙ `sub_518BA0` → `sub_50F660(сущность + 0x1C, сущность, код, аргумент)`.
    /// `[ПСК 0x518BA0]` `return sub_50F660(this + 7, this, a2, a3)`: вся работа в том, что отправитель — сама сущность, а шину берём у неё же. Обход идёт ЖИВЬЁМ, не по снимку: обработчик волен подписать или отписать кого угодно ([`crate::logic::observers`], свойство 2).
    /// ⛔ Край, которого у оригинала нет: обработчик снял запись реестра прямо во время рассылки по её шине. У движка это невыразимо — `sub_50F660` держит АДРЕС шины, а шина живёт в сущности, и снятие записи (`[ДИЗ 0x51F5C2, 0x51F5CD]`) уничтожает её вместе со счётчиком. У порта шина берётся по НОМЕРУ каждый шаг, а `Registry::add` отдаёт тот же первый свободный слот: курсор старой шины пошёл бы по узлам новой (паника по индексу), а счётчик новой ушёл бы в минус.
    /// «Та же шина» или «уже другая» различает счётчик вложенности `сущность+0x1C`: у идущей рассылки он взведён (`[ДИЗ 0x50F6B5: inc dword ptr [ebx]]`), у свежей шины нового жильца ноль.
    pub(in crate::level::scene) fn dispatch_entity_event(
        &mut self,
        entity: usize,
        code: EntityEvent,
        arg: EventArg,
    ) {
        let Some(body) = self.world.entities.payload_mut(entity) else {
            // Записи нет — нет и шины (у оригинала невыразимо, у порта номер могли освободить раньше): тихий выход, не паника.
            return;
        };
        let mut run = body.bus.begin_dispatch(code);
        let mut delivered = Vec::new();
        // `depth() > 0` — шина та же, на которой началась рассылка. Запись сняли — ушла и шина со счётчиком, как у оригинала; слот занял новый жилец — его шина (счётчик `0`) не трогается.
        while let Some(observer) = self
            .world
            .entities
            .payload(entity)
            .filter(|body| body.bus.depth() > 0)
            .and_then(|body| body.bus.next(&mut run))
        {
            delivered.push(observer);
            self.deliver_entity_event(observer, entity, code, arg);
        }
        if let Some(body) = self
            .world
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

    /// Рассылка по шине МЕНЕДЖЕРА сущностей, `[ДИЗ 0x518BF0: call 0x52b9d0]`.
    /// ⛔ Отправитель `0`, а не сущность `[ДИЗ 0x518BFB: push 0]`, и словарь кодов СВОЙ ([`ManagerEvent`]). Склеить с шиной сущности — значит доставлять код `4` («тело снято с уровня») подписчикам кода `4` шины сущности («обзор изменился»).
    pub(in crate::level::scene) fn dispatch_manager_event(
        &mut self,
        code: ManagerEvent,
        arg: EventArg,
    ) {
        let mut run = self.bus.manager.begin_dispatch(code);
        let mut delivered = Vec::new();
        while let Some(observer) = self.bus.manager.next(&mut run) {
            delivered.push(observer);
            self.deliver_manager_event(observer, code, arg);
        }
        self.bus.manager.finish_dispatch(run);
        self.note_bus_dispatch(BusDispatch {
            bus: BusKind::Manager,
            sender: None,
            code: code.raw(),
            arg,
            delivered,
        });
    }

    /// Обработчик наблюдателя шины сущности ≙ слот 1 его таблицы методов (`[ДИЗ 0x50F6F2: call dword ptr [eax + 4]]`), сигнатура `(наблюдатель, сущность-отправитель, код, аргумент)`.
    /// Груз доходит СЮДА, а не теряется: четвёртый аргумент (`[ДИЗ 0x50F6E7: push dword ptr [ebp + 0x10]]`) раньше был в подписи и в журнале, но в обработчик не передавался.
    pub(in crate::level::scene) fn deliver_entity_event(
        &mut self,
        observer: ObserverId,
        sender: usize,
        code: EntityEvent,
        arg: EventArg,
    ) {
        // Ролей у порта пока две, вторая на другой шине. Наблюдатель без ветки здесь пропускается молча — как `switch` без нужной ветки у `sub_583800`.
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

    /// Записать рассылку в шов наблюдения ([`EventBus::log`]) с ограничением длины.
    pub(in crate::level::scene) fn note_bus_dispatch(&mut self, dispatch: BusDispatch) {
        if self.bus.log.len() == BUS_LOG_DEPTH {
            self.bus.log.pop_front();
        }
        self.bus.log.push_back(dispatch);
    }

    // Телеметрия headless-прогона (`kdr-harness`): писатели — те же функции, что совершают событие; оконный запуск журнал не читает.

    /// Записать событие в шов телеметрии ([`EventBus::trace`]) с ограничением длины, как у шва рассылок выше.
    pub(in crate::level::scene) fn note_trace(
        &mut self,
        kind: &str,
        actor: Option<usize>,
        target: Option<usize>,
        data: String,
    ) {
        if self.bus.trace.len() == TRACE_DEPTH {
            self.bus.trace.pop_front();
        }
        self.bus.trace.push_back(TraceEvent {
            tick: self.bus.trace_tick,
            seconds: self.world.clock_seconds,
            kind: kind.to_owned(),
            actor,
            target,
            data,
        });
    }
}

/// Сколько последних доставок держит шов наблюдения [`EventBus::log`]. Ограничение — гигиена порта, не устройство оригинала: без него список рос бы всю игру. Проверки забирают журнал КАЖДЫЙ кадр ([`GameScene::debug_drain_bus_log`]), поэтому глубина обязана быть больше числа рассылок в ОДНОМ кадре.
/// Поднята с `64` до `512`: хвост загрузки ([`GameScene::broadcast_level_loaded`], `sub_50F780`) шлёт рассылку по КАЖДОЙ записи реестра (65 подряд на `redhot`), и прежняя глубина теряла первые, так что проверка не могла увидеть доставку телу номер `1`. Потолок реестра — [`registry::SLOTS`] (256), `512` покрывает с запасом.
pub(in crate::level::scene) const BUS_LOG_DEPTH: usize = 512;

/// На какой из шин случилась доставка (свойство 4 в [`crate::logic::observers`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusKind {
    /// Шина сущности (`сущность+0x1C`), отправитель — она сама.
    Entity,
    /// Шина менеджера сущностей (`sub_52B9D0()`), отправитель — `0`.
    Manager,
}

/// Одна рассылка — шов наблюдения.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusDispatch {
    /// Чья шина.
    pub bus: BusKind,
    /// Отправитель: сущность у шины сущности (`[ПСК 0x518BA0]`), `None` (`0`) у шины менеджера (`[ДИЗ 0x518BFB: push 0]`).
    pub sender: Option<usize>,
    /// Код события ЧИСЛОМ: словари у шин разные, общего типа нет; какой словарь — говорит [`Self::bus`].
    pub code: u16,
    /// Четвёртый аргумент рассылки.
    pub arg: EventArg,
    /// Кому дошло, по порядку списка; пусто — подписчиков на этот код не нашлось.
    pub delivered: Vec<ObserverId>,
}

/// Сколько последних событий держит шов телеметрии ([`GameScene::debug_drain_trace`]). Гигиена порта: прогонщик дренирует очередь каждый шаг, глубина — запас на «сколько событий между двумя шагами сценария».
pub const TRACE_DEPTH: usize = 4096;

/// Одно событие трассы игры — шов телеметрии headless-прогона (`kdr-harness`). В отличие от [`BusDispatch`] (точная копия рассылки оригинала) это СОБСТВЕННЫЙ словарь порта: «выстрел начат/пуля долетела/ход начался/тело умерло» есть в шинах не все, а прогонщику нужны все в одном формате. `data` — готовая строка «поле=значение» через пробел: отдельные структуры под каждый вид дали бы десяток почти пустых вариантов.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceEvent {
    /// Сколько тиков логики прожила сцена к моменту события.
    pub tick: u64,
    /// Секунды внутриигровых часов ([`World::clock_seconds`]) на момент события.
    pub seconds: f32,
    /// Вид события: `shot_start` / `shot_hit` / `shot_done` / `walk_start` / `walk_end` / `turn_start` / `turn_end` / `spawn` / `death` / `relation` / `screen`.
    pub kind: String,
    /// Кто действовал (номер тела), если событие про одно тело.
    pub actor: Option<usize>,
    /// На кого действовали (номер тела), если есть вторая сторона.
    pub target: Option<usize>,
    /// Дополнительные поля «ключ=значение», зависят от вида.
    pub data: String,
}
