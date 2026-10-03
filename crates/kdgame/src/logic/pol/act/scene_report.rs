//! Акты сцены, отчёта и пред-успеха: `SceneAct`, `ReportAct`, `PreSuccessMark`.

use super::*;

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
/// **D3: the mode is real.** The lock is [`ScriptWorld::enter_scene_mode`] /
/// [`ScriptWorld::leave_scene_mode`] — the counter `dword_711688` and everything its `0 -> 1`
/// transition takes away, which lives in [`crate::logic::script_scene`]. The two log events stay,
/// because the ORDER of entering and leaving is what the scheduler tests measure.
///
/// **The gate is real too.** `gate_open` was a stub returning `true` «until S8 has widgets»;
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
    pub(super) inner: Box<dyn Act>,
    pub(super) started: bool,
    pub(super) entered: bool,
    pub(super) done: bool,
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
    pub(super) fn gate_open(&self, ctx: &ActCtx<'_>) -> bool {
        ctx.scene_gate_open()
    }

    /// ≙ `sub_634250`: `inner->start(); lock = new SceneLock;` — and the lock's constructor is the
    /// counter (`sub_634B80`), which is why the mode is entered through the world.
    pub(super) fn enter(&mut self, ctx: &mut ActCtx<'_>) {
        self.entered = true;
        ctx.record(ActVerbKind::SScene, "sscene(enter)".to_owned());
        ctx.world().enter_scene_mode();
        self.inner.start(ctx);
    }

    /// ≙ the lock's destructor (`sub_634BB0`).
    pub(super) fn leave(&mut self, ctx: &mut ActCtx<'_>) {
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

/// `report(...)` — the reward reporter. the same class the quest machinery wraps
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
    pub(super) inner: Box<dyn Act>,
    pub(super) started: bool,
    pub(super) logged: bool,
    /// The record leaves the list exactly once — the original disposes on the refcount hitting
    /// zero, which cannot happen twice. A scheduler change must not turn that into a double line.
    pub(super) reported: bool,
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
                    let line =
                        crate::logic::pol::report::compose_quest_reward_line(&report, |key| {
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

/// Обёртка pre_success-акта с ЖЕТОНОМ завершения — общим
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
    pub(super) inner: Box<dyn Act>,
    /// Общий жетон: `true` = акт завершился. Одна половина у реестра, вторая здесь.
    pub(super) done: std::rc::Rc<std::cell::Cell<bool>>,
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
