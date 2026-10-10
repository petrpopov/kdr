use crate::level::scene::*;

/// Шина событий: подписки менеджера, журнал рассылок, трасса и счётчики стратегий смерти.
pub(in crate::level::scene) struct EventBus {
    /// Кому ушла последняя рассылка реплик отряда — шов НАБЛЮДЕНИЯ, не второе хранилище состояния.
    /// Рассылка ([`GameScene::broadcast_teammate_voices`]) слышна только кубиком (`sub_445AD0` бросает «звучать ли», у `new:` это `70 %`,
    /// генератор общий на процесс), получателей из очереди звука не восстановить. Номеров не держит — в [`GameScene::forget_body_number`] не нужен.
    pub(in crate::level::scene) teammate_broadcast: Vec<usize>,
    /// Шина оповещений МЕНЕДЖЕРА сущностей — вторая из трёх шин оригинала.
    /// `{ДИЗ 0x518BF0: call 0x52b9d0}` — синглтон, рассылка с отправителем `0` (`{ДИЗ 0x518BFB: push 0}`); у порта менеджер сущностей и есть сцена.
    /// Словарь не пересекается со словарём шины сущности (там `4` = «параметры обзора изменились», здесь «тело снято с уровня»):
    /// типы кодов разные нарочно ([`observers::ManagerEvent`], [`observers::EntityEvent`]).
    pub(in crate::level::scene) manager: observers::ObserverBus<observers::ManagerEvent>,
    /// Тестовый шов: последние оповещения обеих шин, дошедшие до наблюдателей ([`GameScene::dispatch_entity_event`], [`GameScene::dispatch_manager_event`]); длина ограничена.
    /// Отличает «код 3 по шине менеджера от отправителя `0`» от «код 3 по шине сущности от жертвы» — склейку словарей запрещает разведка.
    pub(in crate::level::scene) log: std::collections::VecDeque<BusDispatch>,
    /// Шов телеметрии headless-прогона: журнал событий игры ([`TraceEvent`]), пишется в момент события, читается через [`GameScene::debug_drain_trace`].
    pub(in crate::level::scene) trace: std::collections::VecDeque<TraceEvent>,
    /// Сколько тиков прожила сцена — номер тика в [`TraceEvent`] и [`WorldSnapshot`] (у оригинала номеров кадров нет, только часы `dword_70D960`).
    pub(in crate::level::scene) trace_tick: u64,
    /// Сколько НЕОБРАТИМЫХ событий случилось за сессию: каждое событие трассы, кроме ходьбы и камеры ([`REVERSIBLE_TRACE_KINDS`]). Печать «отмены хода» (YOLO, [`GameScene::undo_last_move`]) запоминает число и отменяет только пока оно то же. {ВЫВ решение порта}
    pub(in crate::level::scene) irreversible_events: u64,
    /// Тестовый шов: сколько раз отработала стратегия гибели.
    /// Считается в блоке раздевания ([`GameScene::retire_dead_body`]) — на слоте 3 стратегии (`{ДИЗ 0x518C14: call eax}`).
    pub(in crate::level::scene) death_strategies_run: usize,
    /// Тестовый шов: значение [`Self::death_strategies_run`] в миг, когда кампании сказали о смерти; `None` — смертей не было ([`GameScene::campaign_hears_a_death`]).
    pub(in crate::level::scene) death_notice_after_strategies: Option<usize>,
}

/// События трассы, после которых ход ещё можно отменить: сама ходьба, камера и штраф бега (его отмена возвращает долг точности). Всё остальное в трассе (выстрел, дверь, смерть, экран, смена хода, замеченный враг, подбор, лифт, сценарий) необратимо ([`EventBus::irreversible_events`]).
pub(in crate::level::scene) const REVERSIBLE_TRACE_KINDS: &[&str] = &[
    "walk_start",
    "walk_end",
    "camera_curtain",
    "camera_focus",
    "run_accuracy_fall",
];

impl EventBus {
    /// Записать рассылку в шов наблюдения ([`Self::log`]) с ограничением длины.
    pub(in crate::level::scene) fn note_dispatch(&mut self, dispatch: BusDispatch) {
        if self.log.len() == BUS_LOG_DEPTH {
            self.log.pop_front();
        }
        self.log.push_back(dispatch);
    }

    /// Записать событие в шов телеметрии ([`Self::trace`]) с ограничением длины, как у шва рассылок выше; `seconds` — внутриигровые часы на момент события.
    pub(in crate::level::scene) fn note_trace(
        &mut self,
        seconds: f32,
        kind: &str,
        actor: Option<usize>,
        target: Option<usize>,
        data: String,
    ) {
        if !REVERSIBLE_TRACE_KINDS.contains(&kind) {
            self.irreversible_events += 1;
        }
        if self.trace.len() == TRACE_DEPTH {
            self.trace.pop_front();
        }
        self.trace.push_back(TraceEvent {
            tick: self.trace_tick,
            seconds,
            kind: kind.to_owned(),
            actor,
            target,
            data,
        });
    }
}
