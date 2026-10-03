//! Контекст актов: события, журнал, `ActCtx`, трейт `Act` и тайминг.

use super::*;

// the log

/// One act firing: which verb, spelled the way the script spells it, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct ActEvent {
    /// The scheduler frame this happened in, counting from 1.
    pub frame: u64,
    /// The scheduler clock at that frame, in seconds.
    pub time: f32,
    /// Which verb fired.
    pub verb: ActVerbKind,
    /// The call as written in the script: `disappear(controller)`, `wait(1)`, `wingame`.
    /// `sscene` writes `sscene(enter)` / `sscene(leave)` instead, because it fires twice.
    pub text: String,
    /// The arguments the call was parsed with, so a consumer does not have to read [`Self::text`]
    /// back. Empty for the two composites that log ([`SceneAct`], [`ReportAct`]), whose text is
    /// synthetic.
    ///
    /// The log is a stub's only output channel, and [`super::runtime`] is its first consumer: task
    /// A5 turns `inc(nturns)` back into a counter write here, because a scheduler that runs the act
    /// without moving the counter cannot be told apart from one that never ran it. Sessions C and D
    /// replace that by handing the acts a world; this field is what keeps the seam one place.
    pub args: Vec<Arg>,
}

/// What the stubs write instead of touching the world.
///
/// This is the whole observable output of task A4 and the subject of its tests: the scheduler is
/// tested by running frames and reading this back, never by calling an act's methods directly.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActLog {
    pub(super) events: Vec<ActEvent>,
}

impl ActLog {
    /// Every event, oldest first.
    #[must_use]
    pub fn events(&self) -> &[ActEvent] {
        &self.events
    }

    /// The call texts alone, oldest first — the shape most assertions want.
    #[must_use]
    pub fn texts(&self) -> Vec<&str> {
        self.events
            .iter()
            .map(|event| event.text.as_str())
            .collect()
    }

    /// `(frame, text)` pairs — the shape a tick-by-tick assertion wants.
    #[must_use]
    pub fn frames(&self) -> Vec<(u64, &str)> {
        self.events
            .iter()
            .map(|event| (event.frame, event.text.as_str()))
            .collect()
    }

    /// How many events have been logged.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Has nothing fired yet?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Forget everything logged so far.
    pub fn clear(&mut self) {
        self.events.clear();
    }
}

/// What an act is handed on `start`/`update`/`stop`: the clock, the log, and the world.
///
/// The world arrived with task C0 — `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`,
/// decision 1. It is a [`ScriptWorld`] rather than a concrete level because the campaign ticks
/// outside a level too, and because every test runs it against [`NoWorld`](super::world::NoWorld).
/// C0 only lays the wire: no verb calls a single method of it yet, and none of the timings below
/// changed. C1–C3 hang the effects on it, one verb group at a time.
pub struct ActCtx<'a> {
    /// The scheduler frame, counting from 1.
    pub frame: u64,
    /// The scheduler clock, in seconds. `PoL` reads it from `dword_70D960`.
    pub time: f32,
    pub(super) log: &'a mut ActLog,
    pub(super) world: &'a mut dyn ScriptWorld,
    /// The open reward reports, oldest first, back = LAST — the port's stand-in
    /// for the original's global list `dword_7115C4`. The queue owns it and lends it here: the
    /// reward verbs sum into the back entry (≙ every original writer hits the LAST record),
    /// [`ReportAct`] pushes and pops its own ends.
    pub(super) reports: &'a mut Vec<crate::logic::pol::report::QuestReport>,
    /// **E1.** Whether the act that just ran is INSIDE a blocking call of the original — the
    /// port's stand-in for the nested game loop `PoL::SayAct::update` never returns from until the
    /// player closes the window (`[ДИЗ]` `0x45DB17 call 0x4AEB40`). Raised by
    /// [`Self::hold_queue`], read by [`super::sched::ActQueue::tick`], cleared every frame.
    pub(super) hold: bool,
}

/// Hand-written because [`ScriptWorld`] is an interface over the whole level and has no business
/// being printable; the two fields worth reading in a trace are the clock's.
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
    /// Wrap a log, a world and the open reward reports for one frame.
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
        }
    }

    /// **E1.** «Этот `update` в оригинале ещё не вернулся»: пока флаг поднят, планировщик не
    /// двигает ни очередь, ни свои часы — ≙ реентрантный замок `+8` синглтона `dword_7112C0`,
    /// который держит `sub_5C27D0` на всё время вложенного цикла (`[ДИЗ]` `0x5C27FD`,
    /// `0x46BAD2`). Поднимает только [`super::act_say`]; см.
    /// [`super::sched::ActQueue::tick`] — там же и вся арифметика `dt`.
    pub fn hold_queue(&mut self) {
        self.hold = true;
    }

    /// Держит ли акт очередь после этого кадра.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.hold
    }

    /// The level this act may touch. ⛔ Nothing calls it in task C0 — C1–C3 do.
    pub fn world(&mut self) -> &mut dyn ScriptWorld {
        self.world
    }

    /// The one question an act asks the world through a SHARED borrow — see
    /// [`ScriptWorld::scene_gate_open`]. Spelled out here because [`Self::world`] hands out a `&mut`
    /// and [`SceneAct`]'s gate is asked from a `&self` position.
    #[must_use]
    pub fn scene_gate_open(&self) -> bool {
        self.world.scene_gate_open()
    }

    // the reward report -------------------------------------------
    //
    // Five helpers over the report list. The original's writers all hit the LAST entry of the
    // global list `dword_7115C4` and silently ignore an empty one; the push/pop pair belongs to
    // `ReportAct`, whose start opens a report and whose tick closes it the frame the wrapped act
    // is done.

    /// ≙ `sub_624540`: a fresh `{0, 0, 0}` report at the BACK of the list.
    pub fn open_quest_report(&mut self) {
        self.reports
            .push(crate::logic::pol::report::QuestReport::default());
    }

    /// ≙ `sub_624460`'s unlink, minus the printing (that is `ReportAct`'s job): take the back
    /// report away. `None` — no report is open, exactly the original's empty-list silence.
    pub fn close_quest_report(&mut self) -> Option<crate::logic::pol::report::QuestReport> {
        self.reports.pop()
    }

    /// The back report, if any — what the reward verbs sum into.
    pub(super) fn last_report_mut(
        &mut self,
    ) -> Option<&mut crate::logic::pol::report::QuestReport> {
        self.reports.last_mut()
    }

    /// ≙ `sub_6244B0`, `GiveExpAct::Do`'s second half: the RAW script `N` (sign included,
    /// zero included) into the back report's experience.
    pub fn report_experience(&mut self, total: i32) {
        if let Some(report) = self.last_report_mut() {
            report.experience += total;
        }
    }

    /// ≙ `sub_624520`, `GiveMoneyAct::Do`'s second half.
    pub fn report_money(&mut self, amount: i32) {
        if let Some(report) = self.last_report_mut() {
            report.money += amount;
        }
    }

    /// ≙ `sub_624500`, every `ThingsGiver` slot's tail: +1 equipment per executed give.
    pub fn report_equipment(&mut self) {
        if let Some(report) = self.last_report_mut() {
            report.equipment += 1;
        }
    }

    /// Record one firing, with the arguments the call carried.
    pub fn record_call(&mut self, verb: ActVerbKind, text: String, args: Vec<Arg>) {
        self.log.events.push(ActEvent {
            frame: self.frame,
            time: self.time,
            verb,
            text,
            args,
        });
    }

    /// Record one firing whose text is synthetic and has no arguments behind it.
    pub fn record(&mut self, verb: ActVerbKind, text: String) {
        self.record_call(verb, text, Vec::new());
    }
}

// the interface

/// The seven meaningful slots of the original's ten-slot act vtable.
///
/// ⚠️ `is_done` is asked BEFORE `update`, never derived from it: `SequentialAct::update` checks
/// slot 7 and only then calls slot 6. An implementation that reported "done" out of `update`'s
/// return value would run one frame too many everywhere.
pub trait Act: std::fmt::Debug {
    /// Slot 5, `start()`. Called once, in a frame of its own — the first `update` is the frame
    /// after.
    fn start(&mut self, ctx: &mut ActCtx<'_>);

    /// Slot 6, `update(float dt)`. `dt` is seconds since the previous logic frame.
    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32);

    /// Slot 4, `isStarted()`.
    fn is_started(&self) -> bool;

    /// Slot 7, `isDone()`.
    fn is_done(&self) -> bool;

    /// Slot 8, `isTerminating()` — "can this act ever finish". False only for `camfollow` and for
    /// composites built entirely out of such children.
    fn is_terminating(&self) -> bool {
        true
    }

    /// Slot 9, `isGameEnding()` — true only in `wingame` / `loosegame`. Composites are false,
    /// because the original's composites do not override the slot.
    fn is_game_ending(&self) -> bool {
        false
    }

    /// Slot 3, `stop()` — cancellation, not completion.
    fn stop(&mut self, ctx: &mut ActCtx<'_>);

    /// A name for diagnostics. Not a slot of the original.
    fn name(&self) -> &'static str;
}

// leaf acts

/// How a leaf act spends time. Everything not listed here is instant: one `update`, done.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Timing {
    /// Every instant verb and every verb still stubbed: finishes in its first `update`.
    Instant,
    /// `wait(N)` — `PoL::WaitAct` 0x62FEF0: `remaining -= dt`, done at `remaining <= 0`.
    Wait { remaining: f32 },
    /// `camfocus` — done when the clock has moved [`CAMFOCUS_SECONDS`] past `started_at`.
    ///
    /// D2: `started_at` is `now` when `start` found the target and `now − `[`CAMFOCUS_SECONDS`]
    /// when it did not — `[ДИЗ]` `0x633F02 subss xmm0, [0x682ab4]`, which is how the original makes
    /// a missed `camfocus` end on its first `update`.
    CamFocus { started_at: f32 },
    /// `camfollow` — never done, never counted. D2: `attached` is what `start` (`0x631E70`) found,
    /// and `update` (`0x631EA0`) checks the pointer it stored rather than looking the name up
    /// again — so a body that was not there when the act began is never followed.
    CamFollow { attached: bool },
    /// C2: `open(X)`/`close(X)` — `PoL::DoorAct`. The remainder is NOT known when the act is built:
    /// `start` (`0x62FFA0`) asks the door itself for it and only then is there anything to count
    /// down. `update` (`0x630040`) then subtracts `dt` exactly as `wait` does. See
    /// [`super::act_entity`]'s module doc.
    Door { remaining: f32 },
    /// D1: `walk`/`run`/`crawl` and their `z` forms — `PoL::MovePersonAct`. The FIRST verb whose
    /// end is decided by the world rather than by a clock: `start` (`0x633810`) either creates a
    /// move activity or does not, and `update` (`0x633AB0`) asks that activity whether it is still
    /// running, with **no timeout at all**. `None` is every one of `start`'s five silent give-ups,
    /// and finishes the act in its first `update` — the original's own `if (activity == 0)` falling
    /// through to `done = 1`. See [`super::act_move`]'s module doc.
    Move {
        started: Option<crate::logic::pol::world::ScriptMove>,
    },
    /// `shoot(A,B)`/`kill(A,B)`/`die(X)` — `PoL::ShootDieAct` (`630D40`):
    /// `start` создаёт активность выстрела, `update` ждёт её окончания и применяет
    /// kill-режим (смерть цели с виновником). См. [`super::act_shoot`].
    ShootDie {
        state: crate::logic::pol::act_shoot::ShootDieState,
    },
    /// **E1: `say` — единственный акт, который ждёт ИГРОКА.** `PoL::SayAct::update`
    /// (`0x62FCD0`) ставит `+9 = 1` безусловно, то есть завершается за один вызов; но этот вызов
    /// не возвращается, пока открыто модальное окно (`[ДИЗ]` `0x45DB17 call 0x4AEB40`). Порт
    /// разворачивает один вызов в состояние [`super::act_say::SayState`] и на всё время показа
    /// ЗАМОРАЖИВАЕТ очередь ([`ActCtx::hold_queue`]) — см. [`super::act_say`].
    Say {
        state: crate::logic::pol::act_say::SayState,
    },
    /// **V1b: `add_hero` — второй акт, который ждёт ИГРОКА.** Вступление (`sub_5C62E0`) на пути
    /// без `force_` показывает окно `gqs_add_hero` «Взять %s в команду?», и `sub_5C71E0` не
    /// возвращается, пока игрок не ответил. Порт разворачивает этот один вызов в состояние
    /// [`super::act_entity::RecruitState`] и на всё время показа замораживает очередь, ровно как
    /// [`Timing::Say`] — см. [`super::act_entity`].
    Recruit {
        state: crate::logic::pol::act_entity::RecruitState,
    },
}
