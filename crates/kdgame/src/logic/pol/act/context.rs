//! Контекст актов: события, журнал, `ActCtx`, трейт `Act` и тайминг.

use super::*;

/// Одно срабатывание акта: какой глагол, как он записан в скрипте, когда.
#[derive(Debug, Clone, PartialEq)]
pub struct ActEvent {
    pub frame: u64,
    pub time: f32,
    pub verb: ActVerbKind,
    /// Вызов как в скрипте: `disappear(controller)`, `wait(1)`, `wingame`; `sscene` пишет
    /// `sscene(enter)`/`sscene(leave)` — он срабатывает дважды.
    pub text: String,
    /// Аргументы разобранного вызова (чтобы потребитель не разбирал [`Self::text`] обратно); пусты
    /// у двух составных, что пишут журнал ([`SceneAct`], [`ReportAct`]) — их текст синтетический.
    /// Журнал — единственный выходной канал заглушки, `super::runtime` его читает: `inc(nturns)`
    /// превращается обратно в запись счётчика.
    pub args: Vec<Arg>,
}

/// Что заглушки пишут вместо вмешательства в мир; планировщик тестируется прогоном кадров и чтением
/// этого журнала, а не прямыми вызовами методов актов.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActLog {
    pub(super) events: Vec<ActEvent>,
}

impl ActLog {
    #[must_use]
    pub fn events(&self) -> &[ActEvent] {
        &self.events
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn texts(&self) -> Vec<&str> {
        self.events
            .iter()
            .map(|event| event.text.as_str())
            .collect()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn frames(&self) -> Vec<(u64, &str)> {
        self.events
            .iter()
            .map(|event| (event.frame, event.text.as_str()))
            .collect()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// Что получает акт на `start`/`update`/`stop`: часы, журнал и мир.
/// Мир — [`ScriptWorld`], а не конкретный уровень: кампания тикает и вне уровня,
/// и каждый тест гоняет её против `NoWorld`.
pub struct ActCtx<'a> {
    pub frame: u64,
    /// Часы планировщика, секунды (`PoL` читает `dword_70D960`).
    pub time: f32,
    pub(super) log: &'a mut ActLog,
    pub(super) world: &'a mut dyn ScriptWorld,
    /// Открытые отчёты о наградах, старые первыми, последний = ТЕКУЩИЙ; замена глобального списка
    /// `dword_7115C4`.
    /// Очередь владеет и одалживает сюда:
    /// награды суммируются в последний (≙ все писатели оригинала бьют по ПОСЛЕДНЕЙ записи),
    /// [`ReportAct`] кладёт и снимает со своих концов.
    pub(super) reports: &'a mut Vec<crate::logic::pol::report::QuestReport>,
    /// Находится ли только что отработавший акт ВНУТРИ блокирующего вызова оригинала — замена
    /// вложенного игрового цикла, из которого `PoL::SayAct::update`
    /// не возвращается, пока игрок не закроет окно (`{ДИЗ}` `0x45DB17 call 0x4AEB40`). Поднимает
    /// [`Self::hold_queue`], читает [`super::sched::ActQueue::tick`](crate::logic::pol::sched::ActQueue::tick), сбрасывается каждый кадр.
    pub(super) hold: bool,
    /// Рамка тихого разговора ([`super::QuietTalkAct`]): `Some(промолчали ли уже)` — акт идёт внутри цепочки, которую завёл щелчок игрока по персонажу; `None` — вне её.
    pub(super) quiet: Option<bool>,
}

/// Вручную: [`ScriptWorld`] — интерфейс всего уровня и печататься не должен; в трассе нужны только часы.
impl std::fmt::Debug for ActCtx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActCtx")
            .field("frame", &self.frame)
            .field("time", &self.time)
            .field("log", &self.log)
            .finish_non_exhaustive()
    }
}

impl<'a> ActCtx<'a> {
    pub fn new(
        frame: u64,
        time: f32,
        log: &'a mut ActLog,
        world: &'a mut dyn ScriptWorld,
        reports: &'a mut Vec<crate::logic::pol::report::QuestReport>,
    ) -> Self {
        Self {
            frame,
            time,
            log,
            world,
            reports,
            hold: false,
            quiet: None,
        }
    }

    /// «Этот `update` в оригинале ещё не вернулся»: пока флаг поднят, планировщик не двигает ни
    /// очередь, ни часы — ≙ реентрантный замок `+8` синглтона
    /// `dword_7112C0`, который `sub_5C27D0` держит на время вложенного цикла (`{ДИЗ}` `0x5C27FD`,
    /// `0x46BAD2`). Поднимает только `super::act_say`;
    /// арифметика `dt` — в [`super::sched::ActQueue::tick`](crate::logic::pol::sched::ActQueue::tick).
    /// YOLO «Квесты без разговоров»: промолчать ли здесь — акт внутри тихого разговора ([`super::QuietTalkAct`]), функция включена и катсцены нет (реплики катсцены показываются всегда).
    pub fn quiet_talk(&mut self) -> bool {
        self.quiet.is_some() && self.world.quiet_quest_talks() && !self.world.scene_mode_active()
    }

    /// Реплика тихого разговора промолчала: рамка ([`super::QuietTalkAct`]) напишет строку в ленту.
    pub fn note_quiet_skip(&mut self) {
        if let Some(skipped) = self.quiet.as_mut() {
            *skipped = true;
        }
    }

    pub fn hold_queue(&mut self) {
        self.hold = true;
    }

    #[must_use]
    pub fn is_held(&self) -> bool {
        self.hold
    }

    pub fn world(&mut self) -> &mut dyn ScriptWorld {
        self.world
    }

    /// Единственный вопрос акта к миру через ОБЩЕЕ заимствование — [`ScriptWorld::scene_gate_open`]: [`Self::world`] отдаёт `&mut`, а ворота [`SceneAct`]
    /// спрашиваются из позиции `&self`.
    #[must_use]
    pub fn scene_gate_open(&self) -> bool {
        self.world.scene_gate_open()
    }

    // Помощники над списком отчётов. Писатели оригинала бьют по ПОСЛЕДНЕЙ записи глобального списка
    // `dword_7115C4` и молча игнорируют пустой;
    // пару push/pop делает `ReportAct` (start открывает, tick закрывает в кадр завершения обёрнутого акта).

    /// ≙ `sub_624540`: свежий отчёт `{0, 0, 0}` в КОНЦЕ списка.
    pub fn open_quest_report(&mut self) {
        self.reports
            .push(crate::logic::pol::report::QuestReport::default());
    }

    /// ≙ `sub_624460` без печати (её делает `ReportAct`): снять последний отчёт; `None` — пусто,
    /// как молчание оригинала при пустом списке.
    pub fn close_quest_report(&mut self) -> Option<crate::logic::pol::report::QuestReport> {
        self.reports.pop()
    }

    pub(super) fn last_report_mut(
        &mut self,
    ) -> Option<&mut crate::logic::pol::report::QuestReport> {
        self.reports.last_mut()
    }

    /// ≙ `sub_6244B0`, вторая половина `GiveExpAct::Do`: СЫРОЕ `N` (со знаком, включая ноль) в опыт
    /// последнего отчёта.
    pub fn report_experience(&mut self, total: i32) {
        if let Some(report) = self.last_report_mut() {
            report.experience += total;
        }
    }

    /// ≙ `sub_624520`, вторая половина `GiveMoneyAct::Do`.
    pub fn report_money(&mut self, amount: i32) {
        if let Some(report) = self.last_report_mut() {
            report.money += amount;
        }
    }

    /// ≙ `sub_624500`, хвост каждого слота `ThingsGiver`: +1 снаряжение за выдачу.
    pub fn report_equipment(&mut self) {
        if let Some(report) = self.last_report_mut() {
            report.equipment += 1;
        }
    }

    pub fn record_call(&mut self, verb: ActVerbKind, text: String, args: Vec<Arg>) {
        self.log.events.push(ActEvent {
            frame: self.frame,
            time: self.time,
            verb,
            text,
            args,
        });
    }

    pub fn record(&mut self, verb: ActVerbKind, text: String) {
        self.record_call(verb, text, Vec::new());
    }
}

/// Семь значимых слотов десятислотового vtable акта.
///
/// ⚠️ `is_done` спрашивают ДО `update` и не выводят из него: `SequentialAct::update` проверяет слот
/// 7 и лишь затем зовёт слот 6.
/// Отчёт «закончил» из возврата `update` дал бы лишний кадр везде.
pub trait Act: std::fmt::Debug {
    /// Слот 5, `start()`: один раз, в своём кадре; первый `update` — в следующем.
    fn start(&mut self, ctx: &mut ActCtx<'_>);

    /// Слот 6, `update(float dt)`.
    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32);

    /// Слот 4, `isStarted()`.
    fn is_started(&self) -> bool;

    /// Слот 7, `isDone()`.
    fn is_done(&self) -> bool;

    /// Слот 8, `isTerminating()` — «закончится ли когда-нибудь»; false только у `camfollow` и
    /// составных из таких детей.
    fn is_terminating(&self) -> bool {
        true
    }

    /// Слот 9, `isGameEnding()` — true только у `wingame`/`loosegame`; составные false (оригинал
    /// слот не переопределяет).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn is_game_ending(&self) -> bool {
        false
    }

    /// Слот 3, `stop()` — отмена, не завершение.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn stop(&mut self, ctx: &mut ActCtx<'_>);

    /// Имя для диагностики (не слот оригинала).
    fn name(&self) -> &'static str;
}

/// Как листовой акт тратит время; всё, что не перечислено, мгновенно: один `update` и готово.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Timing {
    Instant,
    /// `wait(N)` — `PoL::WaitAct` 0x62FEF0: `remaining -= dt`, готов при `remaining <= 0`.
    Wait {
        remaining: f32,
    },
    /// `camfocus` — готов, когда часы ушли на [`CAMFOCUS_SECONDS`] от `started_at`.
    /// `started_at` = `now`, если `start` нашёл цель, и
    /// `now − `[`CAMFOCUS_SECONDS`] если нет (`{ДИЗ}` `0x633F02 subss xmm0, [0x682ab4]`): так
    /// промахнувшийся `camfocus` кончается на первом `update`.
    CamFocus {
        started_at: f32,
    },
    /// `camspline(N[, t])`/`cam(N[, t])` — `PoL::CamSplineAct`: готов, когда часы дошли до `ends_at`
    /// (`sub_632150`: `now − end >= 0`). `start` (`sub_631F90`) кладёт `now + длина`; пролёта нет —
    /// поле конструктора (`0`), и акт кончается на первом `update`.
    /// `kdr_surround` (глагол порта): прогулки группы; готов, когда встали все.
    Group {
        moves: [Option<crate::logic::pol::world::ScriptMove>;
            crate::logic::pol::act_port::SURROUND_BODIES],
    },
    CamSpline {
        ends_at: f32,
        /// `+32` акта: флаг «все этажи» уровня, каким его застал `start` (`sub_631F90`, слот 72
        /// уровня = `sub_41E3E0`, чтение `byte_70C048`); `update` возвращает его на конце.
        all_floors_before: bool,
    },
    /// `camfollow` — никогда не готов и не считается.
    /// `attached` — то, что нашёл `start` (`0x631E70`); `update` (`0x631EA0`) проверяет сохранённый
    /// указатель,
    /// а не ищет имя заново: тело, которого не было к началу акта, не преследуется никогда.
    CamFollow {
        attached: bool,
    },
    /// `open(X)`/`close(X)` — `PoL::DoorAct`.
    /// Остаток при построении НЕ известен: `start` (`0x62FFA0`) спрашивает его у двери, затем
    /// `update` (`0x630040`) отсчитывает `dt`, как `wait`
    /// (см. `super::act_entity`).
    Door {
        remaining: f32,
    },
    /// `walk`/`run`/`crawl` и формы `z` — `PoL::MovePersonAct`. ПЕРВЫЙ глагол, конец которого
    /// решает мир, а не часы: `start` (`0x633810`) создаёт активность движения или нет, `update`
    /// (`0x633AB0`) спрашивает, идёт ли она, **без таймаута**. `None` — любой из пяти молчаливых
    /// отказов `start`: акт кончается на первом `update` (`if (activity == 0)` оригинала
    /// проваливается в `done = 1`), `super::act_move`.
    Move {
        started: Option<crate::logic::pol::world::ScriptMove>,
    },
    /// `shoot(A,B)`/`kill(A,B)`/`die(X)` — `PoL::ShootDieAct` (`630D40`): `start` создаёт выстрел,
    /// `update` ждёт его конца и применяет kill-режим.
    /// См. `super::act_shoot`.
    ShootDie {
        state: crate::logic::pol::act_shoot::ShootDieState,
    },
    /// `say` — единственный акт, ждущий ИГРОКА.
    /// `PoL::SayAct::update` (`0x62FCD0`) безусловно ставит `+9 = 1`, но вызов не возвращается,
    /// пока открыто модальное окно
    /// (`{ДИЗ}` `0x45DB17 call 0x4AEB40`). Порт разворачивает вызов в [`super::act_say::SayState`](crate::logic::pol::act_say::SayState)
    /// и на время показа ЗАМОРАЖИВАЕТ очередь ([`ActCtx::hold_queue`]).
    Say {
        state: crate::logic::pol::act_say::SayState,
    },
    /// `add_hero` — второй акт, ждущий ИГРОКА: вступление (`sub_5C62E0`) без `force_` показывает
    /// окно `gqs_add_hero` «Взять %s в команду?», `sub_5C71E0` не возвращается до ответа.
    /// Порт разворачивает вызов в [`super::act_entity::RecruitState`](crate::logic::pol::act_entity::RecruitState) и замораживает очередь, как
    /// [`Timing::Say`].
    Recruit {
        state: crate::logic::pol::act_entity::RecruitState,
    },
}
