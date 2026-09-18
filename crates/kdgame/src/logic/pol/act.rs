//! `PoL::Act` — the ten-slot act interface and every act object the scheduler runs.
//!
//! Recon: `docs/audit/recon-script-04-acts.md` (the interface table in §1, the two composites in
//! §Q1, the verb table in §3, the tick-by-tick trace of the first scene in §4). Spec §2.3, plan
//! task A4.
//!
//! # The interface
//!
//! An act is an object with a ten-slot vtable; seven slots carry meaning and are the seven methods
//! of [`Act`]:
//!
//! | slot | offset | method | original |
//! |---|---|---|---|
//! | 3 | +12 | [`Act::stop`] | `SequentialAct::stop` 0x633C30 calls it on every unfinished child |
//! | 4 | +16 | [`Act::is_started`] | `WaitAct` 0x630B90 = `return this[8]` |
//! | 5 | +20 | [`Act::start`] | `SequentialAct::start` 0x633C60 calls it on the first child |
//! | 6 | +24 | [`Act::update`] | `WaitAct::update` 0x62FEF0, `float` argument |
//! | 7 | +28 | [`Act::is_done`] | checked before `update`, never merged with it |
//! | 8 | +32 | [`Act::is_terminating`] | `return 1` everywhere except `CamFollowAct` |
//! | 9 | +36 | [`Act::is_game_ending`] | `return 1` only in `WinGameAct` / `LooseGameAct` |
//!
//! # The three facts that decide every timing in the campaign
//!
//! 1. **`start()` and the first `update()` happen in DIFFERENT frames.** The racer `sub_5C27D0`
//!    is an `if (!isStarted()) start(); else update(dt);` — never both. A test that calls the two
//!    in a row measures something the game never does. See [`super::sched::ActQueue::tick`].
//! 2. **`|` finishes with the LAST child, and counts only children whose `is_terminating()` is
//!    true.** `ParallelAct::isDone` (0x62B2D0) is `total != 0 && done == total`, where `total` was
//!    counted once in the constructor over `isTerminating`. `camfollow` returns false there, so it
//!    is not in `total` at all and never holds a scene up.
//! 3. **`wait(N)` is N SECONDS of real time**, not turns and not frames: the number is `atof`'d
//!    into a `f32` field and the same `dt` that drives animation is subtracted from it.
//!
//! Together these dissolve the apparent contradiction in `(camfocus(x) | wait(1))`: `camfocus`
//! lasts exactly 0.5 s (the constant at VA `0x682AB4` is `0.5f`, read from the image), `wait(1)`
//! lasts 1 s, and the group ends after 1 s.
//!
//! # What is real here and what is a stub
//!
//! Task A4 owns the SHAPE of execution — the queue, the two composites, the clock. It deliberately
//! owns none of the effects: the verbs are stubs that write their own call text into [`ActLog`] and
//! finish. Timing, however, is not a stub, because a wrong duration would not show up until the
//! camera arrives (session D) and would then look like a camera bug:
//!
//! | verb | here | later |
//! |---|---|---|
//! | `wait(N)` | real, N seconds | — |
//! | `camfocus` | real, 0.5 s, ⭐ D2: the target lookup and the flight ([`super::act_cam`]) | — |
//! | `camfollow` | real, never finishes and never counts; ⭐ D2: it really aims, every frame | — |
//! | `sscene` | real decorator: runs its inner act, one event per mode change | S8 adds curtains, `anispeed`, muting |
//! | `open`/`close` | ⭐ C2: real — the DOOR hands `start` the duration ([`super::act_entity`]) | the duration itself, once a door can animate |
//! | `walk`/`run`/`crawl`(`z`) | ⭐ D1: real — lasts exactly as long as the WALK does ([`super::act_move`]) | — |
//! | `movie`/… | stub, finishes in its first `update` | later sessions make them last as long as the world takes |
//! | everything instant (`say`, `spawnz`, `exp`, …) | faithful timing already | C1–C3 hang the real effect on the same call |
//!
//! Since task C0 an act is also handed a [`world`](super::world::ScriptWorld) beside the log — the
//! seam sessions C and D hang those effects on
//! (`docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`). C0 laid the wire and
//! nothing else; three tasks then hung verbs on it, each in a module of its own, all called from
//! [`LeafAct::update`] in the same frame the act logs itself:
//!
//! * C1 — [`super::act_world`]: `exp`, `give`, `money`, `alignment`;
//! * C2 — [`super::act_entity`]: `spawnz`, `disappear`, `destruct`, `open`, `close`, the three
//!   `*_hero` verbs — and `open`/`close` are the only ones whose TIMING the world decides;
//! * C3 — [`super::act_campaign`]: `enable_level`, `disable_level`, `phase`, `level`, `movie`,
//!   `wingame`/`loosegame`;
//! * D1 — [`super::act_move`]: `walk`, `run`, `crawl`, `walkz`, `runz`, `crawlz`. Unlike all of the
//!   above these are LASTING, and both halves of the original's own shape are here: `start` asks
//!   the world for a walk, `update` asks it whether that walk is over.
//! * ⭐ D2 — [`super::act_cam`]: `camfocus`, `camfollow` — the only two verbs whose work is split
//!   across `start` AND `update`, which is why they are hooked from [`Timing`] rather than from the
//!   `perform` line.
//!
//! Everything else in the table above is still exactly the stub it describes.
//!
//! ⭐ **The one deliberate divergence in `camfocus` is gone as of task D2.** The original resolves
//! its target three ways and, when all three miss, back-dates the start by 0.5 s so the act ends on
//! its first `update`. Task A4 had no world to look in, so a faithful port of that branch would
//! have made `camfocus` instant ALWAYS and silently shortened every scene in the campaign; the stub
//! therefore assumed the target resolves, and said so here. D2 added the lookup and the miss branch
//! together, as that note required — see [`super::act_cam`] for both, and for the disassembly of
//! the two tails of `0x633E20`.
//!
//! # Where the log is written
//!
//! Every leaf act writes exactly one [`ActEvent`], **on its first `update()`** — the call in which
//! the original's instant acts do their work (their `update` bodies end in an unconditional
//! `done = 1`). For `wait`/`camfocus`/`camfollow` the original's work sits in `start()` instead, so
//! their event is logged one frame later than the original acts; that is a property of the LOG, not
//! of the timing, and it buys a trace in which one frame means one act. `sscene` is the one
//! composite that logs, because entering and leaving the mode is itself an observable effect.

use super::act_campaign::{self, CampaignState};
use super::ast::{ActExpr, ActVerb, ActVerbKind, Arg, QuestMsg};
use super::world::ScriptWorld;
use std::collections::HashMap;

/// How long `camfocus` flies, in seconds. `[ДИЗ]` the `.rdata` constant at VA `0x682AB4` is
/// `00 00 00 3F` = `0.5f`; read as `f64` the same bytes would be `32.0`, which is why the recon
/// insists it is a `f32`.
pub const CAMFOCUS_SECONDS: f32 = 0.5;

/// How hard `camfollow` pulls the camera, in seconds of smoothing — the immediate `0x3E4CCCCD` in
/// `PoL::CamFollowAct::update` (0x631EA0). D2 is what finally passes it to a camera, from
/// [`super::act_cam::follow_update`].
pub const CAMFOLLOW_SMOOTHING: f32 = 0.2;

/// How deep [`build`] follows act references before it gives up. The original has no such limit and
/// would recurse until the stack ran out; a cycle is a data error, and the port would rather log it.
pub const MAX_REF_DEPTH: usize = 32;

// ---------------------------------------------------------------------------
// the log
// ---------------------------------------------------------------------------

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
    events: Vec<ActEvent>,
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
    log: &'a mut ActLog,
    world: &'a mut dyn ScriptWorld,
    /// ⭐ **KDR-91.** The open reward reports, oldest first, back = LAST — the port's stand-in
    /// for the original's global list `dword_7115C4`. The queue owns it and lends it here: the
    /// reward verbs sum into the back entry (≙ every original writer hits the LAST record),
    /// [`ReportAct`] pushes and pops its own ends.
    reports: &'a mut Vec<super::report::QuestReport>,
    /// ⭐ **E1.** Whether the act that just ran is INSIDE a blocking call of the original — the
    /// port's stand-in for the nested game loop `PoL::SayAct::update` never returns from until the
    /// player closes the window (`[ДИЗ]` `0x45DB17 call 0x4AEB40`). Raised by
    /// [`Self::hold_queue`], read by [`super::sched::ActQueue::tick`], cleared every frame.
    hold: bool,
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
        reports: &'a mut Vec<super::report::QuestReport>,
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

    /// ⭐ **E1.** «Этот `update` в оригинале ещё не вернулся»: пока флаг поднят, планировщик не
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

    // -- KDR-91: the reward report -------------------------------------------
    //
    // Five helpers over the report list. The original's writers all hit the LAST entry of the
    // global list `dword_7115C4` and silently ignore an empty one; the push/pop pair belongs to
    // `ReportAct`, whose start opens a report and whose tick closes it the frame the wrapped act
    // is done (recon `docs/audit/2026-09-05-kdr91-quest-reward-reporters.md`).

    /// ≙ `sub_624540`: a fresh `{0, 0, 0}` report at the BACK of the list.
    pub fn open_quest_report(&mut self) {
        self.reports.push(super::report::QuestReport::default());
    }

    /// ≙ `sub_624460`'s unlink, minus the printing (that is `ReportAct`'s job): take the back
    /// report away. `None` — no report is open, exactly the original's empty-list silence.
    pub fn close_quest_report(&mut self) -> Option<super::report::QuestReport> {
        self.reports.pop()
    }

    /// The back report, if any — what the reward verbs sum into.
    fn last_report_mut(&mut self) -> Option<&mut super::report::QuestReport> {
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

// ---------------------------------------------------------------------------
// the interface
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// leaf acts
// ---------------------------------------------------------------------------

/// How a leaf act spends time. Everything not listed here is instant: one `update`, done.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Timing {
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
    /// ⭐ D1: `walk`/`run`/`crawl` and their `z` forms — `PoL::MovePersonAct`. The FIRST verb whose
    /// end is decided by the world rather than by a clock: `start` (`0x633810`) either creates a
    /// move activity or does not, and `update` (`0x633AB0`) asks that activity whether it is still
    /// running, with **no timeout at all**. `None` is every one of `start`'s five silent give-ups,
    /// and finishes the act in its first `update` — the original's own `if (activity == 0)` falling
    /// through to `done = 1`. See [`super::act_move`]'s module doc.
    Move {
        started: Option<super::world::ScriptMove>,
    },
    /// ⭐ TD-Q06: `shoot(A,B)`/`kill(A,B)`/`die(X)` — `PoL::ShootDieAct` (`630D40`):
    /// `start` создаёт активность выстрела, `update` ждёт её окончания и применяет
    /// kill-режим (смерть цели с виновником). См. [`super::act_shoot`].
    ShootDie {
        state: super::act_shoot::ShootDieState,
    },
    /// ⭐ **E1: `say` — единственный акт, который ждёт ИГРОКА.** `PoL::SayAct::update`
    /// (`0x62FCD0`) ставит `+9 = 1` безусловно, то есть завершается за один вызов; но этот вызов
    /// не возвращается, пока открыто модальное окно (`[ДИЗ]` `0x45DB17 call 0x4AEB40`). Порт
    /// разворачивает один вызов в состояние [`super::act_say::SayState`] и на всё время показа
    /// ЗАМОРАЖИВАЕТ очередь ([`ActCtx::hold_queue`]) — см. [`super::act_say`].
    Say { state: super::act_say::SayState },
    /// ⭐ **V1b: `add_hero` — второй акт, который ждёт ИГРОКА.** Вступление (`sub_5C62E0`) на пути
    /// без `force_` показывает окно `gqs_add_hero` «Взять %s в команду?», и `sub_5C71E0` не
    /// возвращается, пока игрок не ответил. Порт разворачивает этот один вызов в состояние
    /// [`super::act_entity::RecruitState`] и на всё время показа замораживает очередь, ровно как
    /// [`Timing::Say`] — см. [`super::act_entity`].
    Recruit {
        state: super::act_entity::RecruitState,
    },
}

/// One verb of the language: a stub that logs its call, plus the real timing of the three verbs
/// whose duration the campaign's pacing depends on.
#[derive(Debug)]
pub struct LeafAct {
    verb: ActVerbKind,
    text: String,
    /// Kept verbatim so the event this act logs can carry them; see [`ActEvent::args`].
    args: Vec<Arg>,
    timing: Timing,
    game_ending: bool,
    started: bool,
    done: bool,
    logged: bool,
    /// Task C3: the per-act fields the two multi-takt campaign verbs keep — `WinGameAct+12` and
    /// `MovieAct+34`. See [`super::act_campaign`].
    campaign: CampaignState,
}

impl LeafAct {
    /// Build the act for one parsed verb call.
    #[must_use]
    pub fn new(call: &ActVerb) -> Self {
        let timing = match call.kind {
            // ⚠️ `wait` is the one verb whose number may be written as a float (`wait(0.5)` is
            // legal grammar, unused in shipped data), and the original stores it as `f32`. Keeping
            // it as `f64` here would drift against the original by whatever the `f32` rounding
            // costs, and only in scenes long enough to notice.
            ActVerbKind::Wait => Timing::Wait {
                #[allow(clippy::cast_possible_truncation)]
                remaining: call.args.first().and_then(Arg::as_number).unwrap_or(0.0) as f32,
            },
            ActVerbKind::CamFocus => Timing::CamFocus { started_at: 0.0 },
            // `PoL::CamFollowAct`'s constructor leaves `+24` (the entity) null; so does this.
            ActVerbKind::CamFollow => Timing::CamFollow { attached: false },
            // C2: `PoL::DoorAct`'s constructor `sub_62FF20` leaves `+24` (the remainder) at 0 and
            // `start` fills it in — so does this.
            ActVerbKind::Open | ActVerbKind::Close => Timing::Door { remaining: 0.0 },
            // D1: `PoL::MovePersonAct`'s constructor leaves `+64` (the activity) null and `start`
            // fills it in -- so does this.
            verb if super::act_move::is_move_verb(verb) => Timing::Move { started: None },
            // E1: `PoL::SayAct`'s constructor stores only the two strings; the window it opens
            // does not exist until `update` runs -- so does this.
            ActVerbKind::Say => Timing::Say {
                state: super::act_say::SayState::NotShown,
            },
            // ⭐ TD-Q06: конструктор `630D40` ничего не создаёт — вся работа в
            // `start`/`update`, как у MovePersonAct.
            ActVerbKind::Shoot | ActVerbKind::Kill | ActVerbKind::Die => Timing::ShootDie {
                state: super::act_shoot::ShootDieState::AwaitingShot,
            },
            // ⭐ V1b. ТОЛЬКО без `force_`: `force_add_hero` берёт молча, это и есть смысл приставки.
            ActVerbKind::AddHero => Timing::Recruit {
                state: super::act_entity::RecruitState::NotAsked,
            },
            _ => Timing::Instant,
        };
        Self {
            verb: call.kind,
            text: call_text(call.kind, &call.args),
            args: call.args.clone(),
            timing,
            game_ending: matches!(call.kind, ActVerbKind::WinGame | ActVerbKind::LooseGame),
            started: false,
            done: false,
            logged: false,
            campaign: CampaignState::default(),
        }
    }

    /// The call as the log will spell it.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

impl Act for LeafAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        match &mut self.timing {
            // ⭐ D2: `CameraFocusAct::start` 0x633E20 resolves the target, stamps the clock and asks
            // the camera to fly -- OR, when all three lookups miss, stamps the clock half a second
            // in the PAST so the act is over on its first `update` (`0x633F02`). See
            // [`super::act_cam::focus_start`].
            Timing::CamFocus { started_at } => {
                let found = super::act_cam::focus_start(&self.args, ctx);
                *started_at = if found {
                    ctx.time
                } else {
                    ctx.time - CAMFOCUS_SECONDS
                };
            }
            // ⭐ D2: `CamFollowAct::start` 0x631E70 finds the body ONCE and remembers whether it
            // was there; the aiming itself happens in every `update` below.
            Timing::CamFollow { attached } => {
                *attached = super::act_cam::follow_start(&self.args, ctx);
            }
            // C2: `PoL::DoorAct::start` 0x62FFA0 moves the door and takes its duration back.
            Timing::Door { .. } => {
                let seconds = super::act_entity::door_start(self.verb, &self.args, ctx);
                self.timing = Timing::Door { remaining: seconds };
            }
            // ⭐ D1: `PoL::MovePersonAct::start` 0x633810 finds the body, resolves the target,
            // builds the path and creates the move activity -- or gives up, silently.
            Timing::Move { .. } => {
                let started = super::act_move::move_start(self.verb, &self.args, ctx);
                self.timing = Timing::Move { started };
            }
            // E1: `PoL::SayAct` overrides no `start` at all -- slot 5 is the base's, and every
            // thing it does lives in slot 6. So does this.
            Timing::Instant | Timing::Wait { .. } | Timing::Say { .. } | Timing::Recruit { .. } => {
            }
            // ⭐ TD-Q06 `630F10`: создать выстрел (или сразу перейти к смерти у die).
            Timing::ShootDie { .. } => {
                let state_now = super::act_shoot::start(self.verb, &self.args, ctx);
                self.timing = Timing::ShootDie { state: state_now };
            }
        }
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if !self.logged {
            self.logged = true;
            ctx.record_call(self.verb, self.text.clone(), self.args.clone());
            // C1 and C2: the instant verbs that touch the level do it HERE, in the frame the
            // original's instant acts run their body and set `done = 1`. `open`/`close` are absent
            // by design — their work happened in `start` above.
            super::act_world::perform(self.verb, &self.args, ctx);
            super::act_entity::perform(self.verb, &self.args, ctx);
        }
        // Task C3. `ready` is false only while a multi-takt campaign verb is still running
        // (`wingame`'s first takt, `movie(X, level)`'s first takt); every other verb answers true
        // and this line changes nothing about the timings above.
        let ready = act_campaign::perform(self.verb, &self.args, &mut self.campaign, ctx);
        match &mut self.timing {
            Timing::Instant => self.done = ready,
            Timing::Wait { remaining } => {
                // `[ДИЗ]` 0x62FEF0: `subss` then `comiss xmm0(0.0), remaining; jb skip`, i.e. keep
                // waiting while `0.0 < remaining`. Spelled `<= 0.0` the NaN case matches too.
                *remaining -= dt;
                if *remaining <= 0.0 {
                    self.done = true;
                }
            }
            Timing::CamFocus { started_at } => {
                if ctx.time - *started_at >= CAMFOCUS_SECONDS {
                    self.done = true;
                }
            }
            // ⭐ D2: `CamFollowAct::update` 0x631EA0 re-aims EVERY frame and never sets `done` --
            // the slot has no completion test in it at all.
            Timing::CamFollow { attached } => {
                super::act_cam::follow_update(&self.args, *attached, ctx);
            }
            // C2: `PoL::DoorAct::update` 0x630040 is `wait`'s countdown over the remainder `start`
            // took off the door.
            Timing::Door { remaining } => {
                *remaining -= dt;
                if *remaining <= 0.0 {
                    self.done = true;
                }
            }
            // ⭐ D1: `PoL::MovePersonAct::update` 0x633AB0 -- ask the activity whether it is still
            // running, and on the frame it is not, put the saved movement parameters back and
            // finish. `dt` takes no part: a walk is measured by the walk, not by the clock.
            Timing::Move { started } => {
                let started = *started;
                self.done = super::act_move::move_update(started, ctx);
            }
            // ⭐ E1: показать окно и держать очередь, пока игрок его не закроет. Единственный
            // `match`-рукав, который может НЕ завершиться в первом же `update` и при этом не
            // тратить `dt`: время показа копится в планировщике для следующего акта.
            Timing::Say { state } => {
                let mut state_now = *state;
                self.done = super::act_say::update(&self.args, &mut state_now, ctx);
                self.timing = Timing::Say { state: state_now };
            }
            // ⭐ V1b: тот же приём, что у реплики — спросить, держать очередь, вступить по ответу.
            Timing::Recruit { state } => {
                let mut state_now = *state;
                self.done = super::act_entity::recruit_update(&self.args, &mut state_now, ctx);
                self.timing = Timing::Recruit { state: state_now };
            }
            // ⭐ TD-Q06 `631170`: ждать активность; по завершении — смерть в kill-режиме.
            Timing::ShootDie { state } => {
                let mut state_now = *state;
                self.done = super::act_shoot::update(self.verb, &self.args, &mut state_now, ctx);
                self.timing = Timing::ShootDie { state: state_now };
            }
        }
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn is_terminating(&self) -> bool {
        !matches!(self.timing, Timing::CamFollow { .. })
    }

    fn is_game_ending(&self) -> bool {
        self.game_ending
    }

    fn stop(&mut self, _ctx: &mut ActCtx<'_>) {
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "leaf"
    }
}

/// A reference to an act nobody declared. The original resolves names in a pass of its own and
/// leaves nothing behind when the pass finds nothing; the port keeps an act, so the miss shows up
/// in the log instead of vanishing.
#[derive(Debug)]
pub struct UnresolvedRefAct {
    name: String,
    started: bool,
    done: bool,
}

impl UnresolvedRefAct {
    /// The name that did not resolve.
    #[must_use]
    pub fn missing(&self) -> &str {
        &self.name
    }
}

impl Act for UnresolvedRefAct {
    fn start(&mut self, _ctx: &mut ActCtx<'_>) {
        self.started = true;
    }

    fn update(&mut self, _ctx: &mut ActCtx<'_>, _dt: f32) {
        self.done = true;
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn stop(&mut self, _ctx: &mut ActCtx<'_>) {
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "unresolved-ref"
    }
}

// ---------------------------------------------------------------------------
// composites
// ---------------------------------------------------------------------------

/// `&` — `PoL::SequentialAct`, vtable 0x69A39C.
///
/// ```text
/// start  0x633C60: started = 1; if (guard()) { cur = begin; (*cur)->start(); } else cur = end;
/// update 0x633C90: if (!(*cur)->isDone()) (*cur)->update(dt);
///                  if ((*cur)->isDone()) { ++cur; if (!isDone()) (*cur)->start(); }
/// isDone 0x62B2F0: cur == end
/// stop   0x633C30: (*p)->stop() for p in [cur, end); started = 0
/// ```
///
/// The `++cur; (*cur)->start()` pair means the next child starts in the SAME frame the previous one
/// finished, and gets its first `update` in the next one — so a chain of instant acts advances at
/// exactly one act per frame, which is what the recon's tick-by-tick trace of the first scene
/// shows.
#[derive(Debug)]
pub struct SequentialAct {
    children: Vec<Box<dyn Act>>,
    cursor: usize,
    started: bool,
}

impl SequentialAct {
    /// Wrap children that will run one after another.
    #[must_use]
    pub fn new(children: Vec<Box<dyn Act>>) -> Self {
        Self {
            children,
            cursor: 0,
            started: false,
        }
    }

    /// `sub_633BC0`, read instruction by instruction in the recon (`cmp ebx,1; ja fail; jne ok`,
    /// then the last child's slot 8): with `k` non-terminating children the sequence runs only when
    /// `k <= 1`, and when `k == 1` the LAST child must be terminating. Otherwise the whole sequence
    /// is silently treated as finished and does nothing at all.
    ///
    /// ⚠️ The recon calls the rule semantically odd — it still admits sequences that hang forever —
    /// and no shipped file exercises it. It is reproduced literally rather than repaired.
    fn guard(&self) -> bool {
        let non_terminating = self
            .children
            .iter()
            .filter(|child| !child.is_terminating())
            .count();
        match non_terminating {
            0 => true,
            1 => self
                .children
                .last()
                .is_some_and(|child| child.is_terminating()),
            _ => false,
        }
    }
}

impl Act for SequentialAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        if self.guard() && !self.children.is_empty() {
            self.cursor = 0;
            self.children[0].start(ctx);
        } else {
            self.cursor = self.children.len();
        }
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if self.cursor >= self.children.len() {
            return;
        }
        if !self.children[self.cursor].is_done() {
            self.children[self.cursor].update(ctx, dt);
        }
        if self.children[self.cursor].is_done() {
            self.cursor += 1;
            if self.cursor < self.children.len() {
                self.children[self.cursor].start(ctx);
            }
        }
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.cursor >= self.children.len()
    }

    /// `sub_633B90`, cached in the constructor: "does at least one child ever finish".
    fn is_terminating(&self) -> bool {
        self.children.iter().any(|child| child.is_terminating())
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        let from = self.cursor.min(self.children.len());
        for child in &mut self.children[from..] {
            child.stop(ctx);
        }
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "sequential"
    }
}

/// `|` — `PoL::ParallelAct`, vtable 0x69A370.
///
/// ```text
/// ctor   0x6299F0: done = 0; total = countIf(isTerminating)
/// start  0x6319C0: started = 1; child->start() for EVERY child
/// update 0x6319F0: if (!isDone()) for (p in [begin, partition)) (*p)->update(dt);
///                  partition = stable_partition(begin, end, unfinished);
///                  done = (end - partition) / 4
/// isDone 0x62B2D0: total != 0 && done == total
/// stop   0x631990: (*p)->stop() for p in [begin, partition)
/// ```
///
/// ⭐ **`total` is fixed in the constructor and counts only terminating children.** That single
/// fact is what makes `camfollow` free: it is updated for as long as the group lives, it is never
/// counted, and the group ends when the last child that CAN end does. A `|` all of whose children
/// are non-terminating has `total == 0` and therefore never finishes at all.
///
/// The port replaces `stable_partition` with "skip the children that are already done", which
/// visits the same children in the same order — the partition is stable precisely so that the
/// update order does not change.
#[derive(Debug)]
pub struct ParallelAct {
    children: Vec<Box<dyn Act>>,
    done_count: usize,
    total: usize,
    started: bool,
}

impl ParallelAct {
    /// Wrap children that will run at once.
    #[must_use]
    pub fn new(children: Vec<Box<dyn Act>>) -> Self {
        let total = children
            .iter()
            .filter(|child| child.is_terminating())
            .count();
        Self {
            children,
            done_count: 0,
            total,
            started: false,
        }
    }
}

impl Act for ParallelAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        for child in &mut self.children {
            child.start(ctx);
        }
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if !self.is_done() {
            for child in &mut self.children {
                if !child.is_done() {
                    child.update(ctx, dt);
                }
            }
        }
        self.done_count = self.children.iter().filter(|child| child.is_done()).count();
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.total != 0 && self.done_count == self.total
    }

    /// `sub_62B2C0`: `total != 0`.
    fn is_terminating(&self) -> bool {
        self.total != 0
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        for child in &mut self.children {
            if !child.is_done() {
                child.stop(ctx);
            }
        }
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "parallel"
    }
}

/// `sscene(...)` — `PoL::ScriptSceneAct`: a decorator over ONE inner act that holds the cutscene
/// MODE open for as long as that act runs.
///
/// ```text
/// start  0x634300: started = 1; if (gateOpen()) enter();
/// update 0x634320: if (locked) { if (!inner->isDone()) inner->update(dt);
///                                if (inner->isDone()) { done = 1; leave(); } }
///                  else if (gateOpen()) enter();
/// enter  0x634250: inner->start(); lock = new SceneLock;
/// stop   0x6342E0: inner->stop(); started = 0;
/// ```
///
/// ⭐ **D3: the mode is real.** The lock is [`ScriptWorld::enter_scene_mode`] /
/// [`ScriptWorld::leave_scene_mode`] — the counter `dword_711688` and everything its `0 -> 1`
/// transition takes away, which lives in [`crate::logic::script_scene`]. The two log events stay,
/// because the ORDER of entering and leaving is what the scheduler tests measure.
///
/// ⭐ **The gate is real too.** `gate_open` was a stub returning `true` «until S8 has widgets»;
/// it now asks the world, i.e. `sub_6341B0` (`0x6341B0`) — «is the `LoadingScreen` gone».
///
/// ⚠️ Note the `done = 1` sits in the SAME `update` that finished the inner act: the scene leaves
/// its mode in the frame the last inner act ends, not a frame later. The recon's tick table lists
/// the exit as a takt of its own (T23), which its own pseudocode contradicts.
///
/// ⚠️ One divergence, away from getting stuck: `stop()` leaves the mode, whereas the original
/// relies on the RAII lock being destroyed together with the act.
#[derive(Debug)]
pub struct SceneAct {
    inner: Box<dyn Act>,
    started: bool,
    entered: bool,
    done: bool,
}

impl SceneAct {
    /// Wrap the act the cutscene plays.
    #[must_use]
    pub fn new(inner: Box<dyn Act>) -> Self {
        Self {
            inner,
            started: false,
            entered: false,
            done: false,
        }
    }

    /// `sub_6341B0` — may a scene start yet? The world answers, because the widget the original
    /// asks about (`"LoadingScreen"`) belongs to the level, not to the act.
    #[allow(clippy::unused_self)]
    fn gate_open(&self, ctx: &ActCtx<'_>) -> bool {
        ctx.scene_gate_open()
    }

    /// ≙ `sub_634250`: `inner->start(); lock = new SceneLock;` — and the lock's constructor is the
    /// counter (`sub_634B80`), which is why the mode is entered through the world.
    fn enter(&mut self, ctx: &mut ActCtx<'_>) {
        self.entered = true;
        ctx.record(ActVerbKind::SScene, "sscene(enter)".to_owned());
        ctx.world().enter_scene_mode();
        self.inner.start(ctx);
    }

    /// ≙ the lock's destructor (`sub_634BB0`).
    fn leave(&mut self, ctx: &mut ActCtx<'_>) {
        self.entered = false;
        ctx.record(ActVerbKind::SScene, "sscene(leave)".to_owned());
        ctx.world().leave_scene_mode();
    }
}

impl Act for SceneAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        if self.gate_open(ctx) {
            self.enter(ctx);
        }
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if self.entered {
            if !self.inner.is_done() {
                self.inner.update(ctx, dt);
            }
            if self.inner.is_done() {
                self.done = true;
                self.leave(ctx);
            }
        } else if self.gate_open(ctx) {
            self.enter(ctx);
        }
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn is_terminating(&self) -> bool {
        self.inner.is_terminating()
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.stop(ctx);
        if self.entered {
            self.leave(ctx);
        }
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "sscene"
    }
}

/// `report(...)` — the reward reporter. ⭐ **KDR-91:** the same class the quest machinery wraps
/// EVERY handler act in (`PoL::QuestReportAct`, vtable `0x699ED4`; the verb's factory is
/// `sub_62AA10`, verb code 215 of the table at `sub_5F9910`). No shipped `.act` file spells the
/// verb (measured: zero occurrences across all 53 files), but the quest hooks reach it on every
/// quest hand-in — that is how «Команда получила: …» gets into the message pane.
///
/// The two halves, straight off the vtable:
///
/// * slot 5, `start` (`0x61C8E0`): `running = 1`, then `sub_624540()` — a fresh zeroed
///   `{experience, money, equipment}` record at the back of the global list `dword_7115C4`;
/// * slot 6, `update` (`0x61C900`): tick the wrapped act until it is done, then `sub_624460(id)`
///   — take the record off the list. Removing it drops the last reference, and the
///   `sp_counted_base_impl`'s dispose (slot 1 @ `0x69A020` = `0x624440`) prints through
///   `sub_624080` → `sub_56E350`: one line, ONLY if some field is nonzero
///   ([`super::report::compose_quest_reward_line`] is that composition).
///
/// While the report is open the reward verbs sum into it ([`ActCtx::report_experience`] and
/// siblings), so the line carries the WHOLE hook's take, once.
#[derive(Debug)]
pub struct ReportAct {
    inner: Box<dyn Act>,
    started: bool,
    logged: bool,
    /// The record leaves the list exactly once — the original disposes on the refcount hitting
    /// zero, which cannot happen twice. A scheduler change must not turn that into a double line.
    reported: bool,
}

impl ReportAct {
    /// Wrap the reported act.
    #[must_use]
    pub fn new(inner: Box<dyn Act>) -> Self {
        Self {
            inner,
            started: false,
            logged: false,
            reported: false,
        }
    }
}

impl Act for ReportAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        ctx.open_quest_report();
        self.inner.start(ctx);
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if !self.logged {
            self.logged = true;
            ctx.record(ActVerbKind::Report, "report(<act>)".to_owned());
        }
        // ≙ slot 6's own shape: tick the child only while it runs, then ask again — the frame
        // the child finishes is the frame the report closes and prints.
        if !self.inner.is_done() {
            self.inner.update(ctx, dt);
        }
        if self.inner.is_done() && !self.reported {
            self.reported = true;
            if let Some(report) = ctx.close_quest_report() {
                if !report.is_empty() {
                    let line = super::report::compose_quest_reward_line(&report, |key| {
                        ctx.world().str_res(key)
                    });
                    ctx.world().post_feed_line(&line);
                }
            }
        }
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.inner.is_done()
    }

    fn is_terminating(&self) -> bool {
        self.inner.is_terminating()
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.stop(ctx);
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "report"
    }
}

/// ⭐ **TD-Q02 (KDR-147).** Обёртка pre_success-акта с ЖЕТОНОМ завершения — общим
/// `Rc<Cell<bool>>`, который взводится в тот кадр, когда планировщик впервые видит
/// `isDone() == true` у этого конкретного акта.
///
/// ≙ пара «обёрнутый акт → его же `isFinished()»` из `sub_625B20`: оригинал ждёт не пустую
/// очередь, а СВОЙ акт (`for (state = act->isFinished(); !state; …) sub_5C2750();`). В порту
/// ожидающая сторона ([`super::runtime::PolRuntime::drain_pre_success`]) не имеет доступа к
/// акту в очереди — реестр не владеет планировщиком, — поэтому конкретность ожидания
/// переносится в жетон: реестр хранит его рядом с квестом ([`super::quest`]), планировщик
/// взводит, drain снимает ожидание по взведённым жетонам. Независимый долгий акт, вставший
/// в очередь ПОСЛЕ pre_success-акта, ожидание больше не отодвигает.
///
/// Ставится СНАРУЖИ [`ReportAct`] — как у оригинала, где `Quest::runAct` (`sub_625870`)
/// возвращает уже обёрнутый в репортёр акт, и именно у него спрашивают `isFinished()`.
#[derive(Debug)]
pub struct PreSuccessMark {
    inner: Box<dyn Act>,
    /// Общий жетон: `true` = акт завершился. Одна половина у реестра, вторая здесь.
    done: std::rc::Rc<std::cell::Cell<bool>>,
}

impl PreSuccessMark {
    /// Wrap the act whose completion the delivery seam waits for.
    #[must_use]
    pub fn new(inner: Box<dyn Act>, done: std::rc::Rc<std::cell::Cell<bool>>) -> Self {
        Self { inner, done }
    }
}

impl Act for PreSuccessMark {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.start(ctx);
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        self.inner.update(ctx, dt);
    }

    fn is_started(&self) -> bool {
        self.inner.is_started()
    }

    fn is_done(&self) -> bool {
        let done = self.inner.is_done();
        // Планировщик спрашивает `is_done` у ГОЛОВЫ каждый тик и после завершения выталкивает
        // акт; взвод жетона здесь — единственное место, где «вопрос о состоянии» становится
        // фактом для ожидающей стороны, как `isFinished()` у оригинала.
        if done {
            self.done.set(true);
        }
        done
    }

    fn is_terminating(&self) -> bool {
        self.inner.is_terminating()
    }

    fn is_game_ending(&self) -> bool {
        self.inner.is_game_ending()
    }

    fn stop(&mut self, ctx: &mut ActCtx<'_>) {
        self.inner.stop(ctx);
    }

    fn name(&self) -> &'static str {
        "pre_success"
    }
}

// ---------------------------------------------------------------------------
// building acts out of the syntax tree
// ---------------------------------------------------------------------------

/// Where [`build`] looks up `REF_ACT` names.
///
/// The registry itself is another task; this is the seam. Names are matched case-insensitively,
/// because the original lowercases the key before the lookup (`sub_5C97D0`).
pub trait ActResolver {
    /// The action expression declared under `name`, if any.
    fn resolve(&self, name: &str) -> Option<&ActExpr>;
}

/// A resolver that knows nothing — the right one until the registry exists.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoActs;

impl ActResolver for NoActs {
    fn resolve(&self, _name: &str) -> Option<&ActExpr> {
        None
    }
}

/// The simplest possible registry: named acts in a map, keyed case-insensitively.
#[derive(Debug, Clone, Default)]
pub struct ActMap {
    by_name: HashMap<String, ActExpr>,
}

impl ActMap {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declare a named act, replacing any earlier one of the same name.
    pub fn insert(&mut self, name: &str, action: ActExpr) {
        self.by_name.insert(name.to_lowercase(), action);
    }

    /// How many names are declared.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// Are there no names at all?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

impl ActResolver for ActMap {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.by_name.get(&name.to_lowercase())
    }
}

/// Turn a parsed action expression into the object tree the scheduler runs.
///
/// `&` and `|` chains are FLATTENED into one composite each, the way the original's `vector<Act*>`
/// holds them: the parser's tree is binary and right-associative, and nesting
/// `Sequential(a, Sequential(b, c))` would behave identically frame for frame — flattening only
/// makes the `sub_633BC0` guard count the same children the original counts.
#[must_use]
pub fn build(expr: &ActExpr, resolver: &dyn ActResolver) -> Box<dyn Act> {
    build_at(expr, resolver, 0)
}

fn build_at(expr: &ActExpr, resolver: &dyn ActResolver, depth: usize) -> Box<dyn Act> {
    match expr {
        ActExpr::Sequential(..) => {
            let mut children = Vec::new();
            flatten(expr, resolver, depth, &mut children, true);
            Box::new(SequentialAct::new(children))
        }
        ActExpr::Parallel(..) => {
            let mut children = Vec::new();
            flatten(expr, resolver, depth, &mut children, false);
            Box::new(ParallelAct::new(children))
        }
        ActExpr::Verb(call) => build_verb(call, resolver, depth),
        ActExpr::Ref(reference) => match resolver.resolve(&reference.name) {
            Some(target) if depth < MAX_REF_DEPTH => build_at(target, resolver, depth + 1),
            _ => Box::new(UnresolvedRefAct {
                name: reference.name.clone(),
                started: false,
                done: false,
            }),
        },
    }
}

/// Collect one right-associative chain of the same operator into a flat child list.
fn flatten(
    expr: &ActExpr,
    resolver: &dyn ActResolver,
    depth: usize,
    out: &mut Vec<Box<dyn Act>>,
    sequential: bool,
) {
    let halves = match expr {
        ActExpr::Sequential(left, right) if sequential => Some((left, right)),
        ActExpr::Parallel(left, right) if !sequential => Some((left, right)),
        _ => None,
    };
    match halves {
        Some((left, right)) => {
            flatten(left, resolver, depth, out, sequential);
            flatten(right, resolver, depth, out, sequential);
        }
        None => out.push(build_at(expr, resolver, depth)),
    }
}

fn build_verb(call: &ActVerb, resolver: &dyn ActResolver, depth: usize) -> Box<dyn Act> {
    match (call.kind, nested(call)) {
        (ActVerbKind::SScene, Some(inner)) => {
            Box::new(SceneAct::new(build_at(inner, resolver, depth)))
        }
        (ActVerbKind::Report, Some(inner)) => {
            Box::new(ReportAct::new(build_at(inner, resolver, depth)))
        }
        _ => Box::new(LeafAct::new(call)),
    }
}

fn nested(call: &ActVerb) -> Option<&ActExpr> {
    call.args.iter().find_map(|arg| match arg {
        Arg::Act(inner) => Some(inner.as_ref()),
        _ => None,
    })
}

// ---------------------------------------------------------------------------
// spelling
// ---------------------------------------------------------------------------

/// The call as the script writes it: `disappear(controller)`, `run(specops_2,28,36)`, `wingame`.
#[must_use]
pub fn call_text(kind: ActVerbKind, args: &[Arg]) -> String {
    let mut text = String::from(verb_keyword(kind));
    if !args.is_empty() {
        text.push('(');
        for (index, arg) in args.iter().enumerate() {
            if index > 0 {
                text.push(',');
            }
            text.push_str(&arg_text(arg));
        }
        text.push(')');
    }
    text
}

fn arg_text(arg: &Arg) -> String {
    match arg {
        Arg::Ident(name) => name.clone(),
        Arg::Int(value) => value.to_string(),
        Arg::Float(value) => value.to_string(),
        Arg::Str(value) => format!("\"{value}\""),
        Arg::QuestMsg(msg) => quest_msg_keyword(*msg).to_owned(),
        Arg::Act(_) => "<act>".to_owned(),
        Arg::Task(_) => "<task>".to_owned(),
    }
}

/// The keyword that spells this verb.
///
/// Written out as a match on purpose: it is the one place in this module that has to name every
/// verb, so a verb added to [`ActVerbKind`] stops compiling here instead of quietly acquiring a
/// blank name. A unit test checks every arm against [`KEYWORDS`](super::lex::KEYWORDS), which is
/// the lexer's own table.
#[must_use]
pub const fn verb_keyword(kind: ActVerbKind) -> &'static str {
    match kind {
        ActVerbKind::Walk => "walk",
        ActVerbKind::Run => "run",
        ActVerbKind::Crawl => "crawl",
        ActVerbKind::WalkZ => "walkz",
        ActVerbKind::RunZ => "runz",
        ActVerbKind::CrawlZ => "crawlz",
        ActVerbKind::Level => "level",
        ActVerbKind::WinGame => "wingame",
        ActVerbKind::LooseGame => "loosegame",
        ActVerbKind::Wait => "wait",
        ActVerbKind::QSend => "qsend",
        ActVerbKind::SScene => "sscene",
        ActVerbKind::Inc => "inc",
        ActVerbKind::Dec => "dec",
        ActVerbKind::CamFocus => "camfocus",
        ActVerbKind::EnableCounter => "enable_counter",
        ActVerbKind::DisableCounter => "disable_counter",
        ActVerbKind::Exp => "exp",
        ActVerbKind::Money => "money",
        ActVerbKind::Report => "report",
        ActVerbKind::Pulse => "pulse",
        ActVerbKind::Give => "give",
        ActVerbKind::Add => "add",
        ActVerbKind::Reset => "reset",
        ActVerbKind::AddRank => "add_rank",
        ActVerbKind::AddHero => "add_hero",
        ActVerbKind::RemoveHero => "remove_hero",
        ActVerbKind::Phase => "phase",
        ActVerbKind::ForceAddHero => "force_add_hero",
        ActVerbKind::EnableLevel => "enable_level",
        ActVerbKind::DisableLevel => "disable_level",
        ActVerbKind::Disappear => "disappear",
        ActVerbKind::CamSet => "camset",
        ActVerbKind::CamSpline => "camspline",
        ActVerbKind::Cam => "cam",
        ActVerbKind::Movie => "movie",
        ActVerbKind::Spawn => "spawn",
        ActVerbKind::SpawnZ => "spawnz",
        ActVerbKind::Destruct => "destruct",
        ActVerbKind::Shoot => "shoot",
        ActVerbKind::Die => "die",
        ActVerbKind::Kill => "kill",
        ActVerbKind::AddRec => "addrec",
        ActVerbKind::EraseRec => "eraserec",
        ActVerbKind::Say => "say",
        ActVerbKind::Open => "open",
        ActVerbKind::Close => "close",
        ActVerbKind::AddNews => "add_news",
        ActVerbKind::CamFollow => "camfollow",
        ActVerbKind::Alignment => "alignment",
        ActVerbKind::Print => "print",
    }
}

/// The keyword of one `qsend` message, tokens 239..=244.
#[must_use]
pub const fn quest_msg_keyword(msg: QuestMsg) -> &'static str {
    match msg {
        QuestMsg::TaskCompleted => "quest_task_completed",
        QuestMsg::TaskFailed => "quest_task_failed",
        QuestMsg::StartTaskCompleted => "quest_start_task_completed",
        QuestMsg::StartTaskFailed => "quest_start_task_failed",
        QuestMsg::EndTaskCompleted => "quest_end_task_completed",
        QuestMsg::EndTaskFailed => "quest_end_task_failed",
    }
}

#[cfg(test)]
mod tests {
    use super::super::lex::KEYWORDS;
    use super::super::parse::ACT_VERBS;
    use super::*;

    fn verb(kind: ActVerbKind) -> Box<dyn Act> {
        build(
            &ActExpr::Verb(ActVerb {
                kind,
                args: Vec::new(),
            }),
            &NoActs,
        )
    }

    /// Every verb the parser can produce spells itself the way the LEXER spells it. Two independent
    /// tables — [`verb_keyword`] here and `lex::KEYWORDS` — have to agree, or a stub would log a
    /// name no `.act` file contains.
    #[test]
    fn every_verb_spells_itself_the_way_the_lexer_does() {
        for row in ACT_VERBS {
            let expected = KEYWORDS
                .iter()
                .find(|(_, token)| *token == row.token)
                .map(|(text, _)| *text)
                .unwrap_or_else(|| panic!("{:?} has no keyword in the lexer table", row.token));
            assert_eq!(
                verb_keyword(row.kind),
                expected,
                "{:?} is spelled differently by the two tables",
                row.kind
            );
        }
    }

    /// Nothing in the verb table is missing a stub: [`build`] answers for every row.
    #[test]
    fn every_verb_in_the_table_builds_into_an_act() {
        for row in ACT_VERBS {
            let act = verb(row.kind);
            assert!(
                !act.is_started(),
                "{:?} claims to be started before start()",
                row.kind
            );
            assert!(!act.is_done(), "{:?} is done before it ran", row.kind);
        }
    }

    /// `camfollow` is the only verb that never terminates. Getting this wrong is invisible until a
    /// scene runs too long or ends too early.
    #[test]
    fn camfollow_is_the_only_non_terminating_verb() {
        for row in ACT_VERBS {
            assert_eq!(
                verb(row.kind).is_terminating(),
                row.kind != ActVerbKind::CamFollow,
                "{:?} has the wrong isTerminating",
                row.kind
            );
        }
    }

    /// `wingame`/`loosegame` are the only two acts that end the game.
    #[test]
    fn only_wingame_and_loosegame_end_the_game() {
        for row in ACT_VERBS {
            let expected = matches!(row.kind, ActVerbKind::WinGame | ActVerbKind::LooseGame);
            assert_eq!(
                verb(row.kind).is_game_ending(),
                expected,
                "{:?} has the wrong isGameEnding",
                row.kind
            );
        }
    }
}
