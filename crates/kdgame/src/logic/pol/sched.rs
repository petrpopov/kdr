//! The act scheduler: one queue of top-level acts, and only its HEAD runs.
//!
//! Recon: `docs/audit/recon-script-04-acts.md` §Q2. Spec §2.3, plan task A4.
//!
//! # The whole racer, `sub_5C27D0`
//!
//! ```text
//! if (this[8] != 0) return;              // re-entrancy guard
//! this[8] = 1;
//! float now = sub_5C6A00();              // = *(float*)&dword_70D960, real seconds
//! float dt  = now - lastTime;  lastTime = now;
//! Act* a = list->head;                   // the FIRST element, and only it
//! if (!a->isStarted()) a->start(); else a->update(dt);
//! if (a->isDone()) { unlink; if (list is empty) sub_5C1E80(); }
//! this[8] = 0;
//! ```
//!
//! Three things follow, and each of them is a way a plausible scheduler goes wrong:
//!
//! 1. **Two top-level acts never run at the same time.** The queue is not a set of coroutines; it
//!    is a strict FIFO with a single running head. Parallelism inside a scene comes from `|` and
//!    from nowhere else.
//! 2. ⚠️ **`start()` and the first `update()` land in different frames** — the `if/else` sees to
//!    that. A scheduler that starts and updates in one go finishes every scene one frame early and
//!    consumes the first frame's `dt` inside `wait`, which no `.act` file expects.
//! 3. **The clock is real seconds with a global pause** (`dword_70D960` is fed by
//!    `rdtsc/flt_70D964` and only while `byte_70D970 == 0`). The port takes `dt` from its own logic
//!    frame instead of reading a counter, and accumulates it into [`ActQueue::time`]; pausing is
//!    then simply not ticking.
//!
//! `sub_5C1E80` — what the original does when the queue drains (recompute the selected unit's
//! reachable cells, hand control back to the player) — is not this task's business. The scheduler
//! counts the drains ([`ActQueue::drained_count`]) so that task A5 has something to hang it on.
//!
//! # How to test this, and how not to
//!
//! Only by running frames. `tests/logic_pol_sched.rs` pushes an act, calls [`ActQueue::tick`] with
//! a chosen `dt` and reads [`ActQueue::log`] back. Calling an act's `start`/`update` directly would
//! measure the formula and not the path to it — the exact mistake round 7 of this project made
//! twice in a row with a fully green `--lib`.

use super::act::{Act, ActCtx, ActLog, ActResolver};
use super::ast::ActExpr;
use super::world::ScriptWorld;
use std::collections::VecDeque;

/// The global queue of top-level acts — the original's singleton `dword_7112C0`.
#[derive(Debug, Default)]
pub struct ActQueue {
    queue: VecDeque<Box<dyn Act>>,
    log: ActLog,
    time: f32,
    frame: u64,
    drained: u64,
    ticking: bool,
    /// ⭐ **KDR-91.** The open reward reports, back = LAST — the port's stand-in for the
    /// original's own global list `dword_7115C4` (a separate global, which is why it lives beside
    /// the queue rather than inside an act). Lent to the acts through [`ActCtx`] each tick; a
    /// report whose act never finishes (a level change mid-hand-in) stays here shadowed by the
    /// later ones, exactly as the original's unremoved node does.
    reports: Vec<super::report::QuestReport>,
    /// ⭐ **E1.** Держал ли ПРОШЛЫЙ кадр очередь — то есть сидит ли голова внутри вызова, из
    /// которого оригинал не возвращается (модальное окно реплики). Пишется из
    /// [`ActCtx::is_held`](super::act::ActCtx::is_held).
    held: bool,
    /// ⭐ **E1.** Сколько секунд прошло, пока очередь стояла. Это `now − this[+4]` оригинала: там
    /// время «прошлого тика» ставится ДО `update`, поэтому весь показ окна попадает в `dt`
    /// СЛЕДУЮЩЕГО акта — и `wait(3)` сразу за репликой обнуляется, если игрок читал ≥ 3 с
    /// (`docs/audit/recon-script-10-say-and-modality.md` §2.3).
    carry: f32,
}

impl ActQueue {
    /// An empty queue with the clock at zero.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Put an act at the BACK of the queue. It will not run until everything before it is done.
    pub fn push(&mut self, act: Box<dyn Act>) {
        self.queue.push_back(act);
    }

    /// Build an action expression and queue it — what a firing trigger will do.
    pub fn push_expr(&mut self, expr: &ActExpr, resolver: &dyn ActResolver) {
        self.push(super::act::build(expr, resolver));
    }

    /// One logic frame. `dt` is seconds since the previous one.
    ///
    /// Starts the head if it has not started, updates it otherwise — **never both**, which is the
    /// single most load-bearing line in this module.
    ///
    /// `world` is passed straight through into [`ActCtx`] and is not read here: the queue owns the
    /// clock, the acts own the effects (task C0, contract §1).
    pub fn tick(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        // `this[8]` — the original's re-entrancy guard. Nothing re-enters yet; `on pre_success`
        // (task B) pumps this same scheduler from inside an act, and then it will.
        if self.ticking {
            return;
        }
        self.ticking = true;
        // ⭐ E1. Пока голова держит очередь (открыто окно реплики), кадр планировщика в оригинале
        // ФИЗИЧЕСКИ не наступает: он весь сидит внутри одного `update`. Поэтому здесь не растут ни
        // номер кадра, ни часы, а `dt` уходит в [`Self::carry`] и достаётся следующему акту
        // целиком — это и есть съеденный `wait(3)` из §2.3 отчёта.
        //
        // ⚠️ Тик при этом ВСЁ РАВНО доходит до головы, с `dt = 0`: кто-то должен спросить у мира,
        // не закрыл ли игрок окно, а у оригинала этот вопрос задаёт сам вложенный цикл.
        let effective = if self.held {
            self.carry += dt;
            0.0
        } else {
            dt + std::mem::take(&mut self.carry)
        };
        if !self.held {
            self.frame += 1;
            self.time += effective;
        }

        let (frame, time) = (self.frame, self.time);
        let mut finished = false;
        let mut held = false;
        if let Some(head) = self.queue.front_mut() {
            let mut ctx = ActCtx::new(frame, time, &mut self.log, world, &mut self.reports);
            if head.is_started() {
                head.update(&mut ctx, effective);
            } else {
                head.start(&mut ctx);
            }
            held = ctx.is_held();
            finished = head.is_done();
        }
        self.held = held;
        if finished {
            self.queue.pop_front();
            if self.queue.is_empty() {
                self.drained += 1;
            }
        }
        self.ticking = false;
    }

    /// Cancel the running act and drop everything queued behind it.
    ///
    /// Not a slot of the original's queue — the original's own answer to "what happens to the queue
    /// when the level changes" is listed UNRESOLVED in the recon (§5.1). This is the port's hook
    /// for that decision, and nothing calls it until the decision is made.
    pub fn clear(&mut self, world: &mut dyn ScriptWorld) {
        if let Some(head) = self.queue.front_mut() {
            let mut ctx = ActCtx::new(
                self.frame,
                self.time,
                &mut self.log,
                world,
                &mut self.reports,
            );
            head.stop(&mut ctx);
        }
        self.queue.clear();
        // ⭐ E1. Голова ушла вместе с очередью — держать больше некому, и накопленное ею время
        // некому отдать.
        self.held = false;
        self.carry = 0.0;
    }

    /// ⭐ **E1.** Стоит ли очередь на модальном окне прямо сейчас — то самое «скрипт сидит внутри
    /// одного `update`». Наблюдаемо снаружи, потому что от этого зависит вся картина кадра.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// ⭐ **E1.** Сколько секунд накопилось, пока очередь стояла: столько получит `dt` первого же
    /// кадра после закрытия окна.
    #[must_use]
    pub fn carried_seconds(&self) -> f32 {
        self.carry
    }

    /// How many acts are queued, the running one included.
    #[must_use]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Is there nothing to run?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Has the head been started yet? `false` between [`push`](Self::push) and the next tick.
    #[must_use]
    pub fn head_started(&self) -> bool {
        self.queue.front().is_some_and(|head| head.is_started())
    }

    /// Does the running act end the game — the original's `isGameEnding` slot, read from the head.
    #[must_use]
    pub fn head_ends_game(&self) -> bool {
        self.queue.front().is_some_and(|head| head.is_game_ending())
    }

    /// ⭐ Волна 4-хвост: снять префикс `[0..mark)` с головы, ни разу не запустив его. Это
    /// «чужие» акты — вставшие в очередь ДО сигнала ухода (хвост стартовой сцены, отложенный
    /// `inc(nturns)` закончившегося хода): флеш сигнала не имеет права их двигать, они
    /// доигрывают по кадру, как и без всякого флеша. Пара с [`Self::prepend`].
    pub(crate) fn split_off_prefix(&mut self, mark: usize) -> VecDeque<Box<dyn Act>> {
        self.queue.drain(..mark.min(self.queue.len())).collect()
    }

    /// ⭐ Волна 4-хвост: вернуть снятый [`Self::split_off_prefix`] префикс в голову в исходном
    /// порядке — чужие акты встают ровно туда, где стояли.
    pub(crate) fn prepend(&mut self, prefix: VecDeque<Box<dyn Act>>) {
        for act in prefix.into_iter().rev() {
            self.queue.push_front(act);
        }
    }

    /// The scheduler clock in seconds — the port's stand-in for `dword_70D960`.
    #[must_use]
    pub fn time(&self) -> f32 {
        self.time
    }

    /// How many frames have been ticked, counting from 1.
    #[must_use]
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// How many times the queue has gone from non-empty to empty — every one of these is a call to
    /// `sub_5C1E80` in the original.
    #[must_use]
    pub fn drained_count(&self) -> u64 {
        self.drained
    }

    /// What the stub verbs have written so far.
    #[must_use]
    pub fn log(&self) -> &ActLog {
        &self.log
    }

    /// The log, mutably — for callers that drain it into their own logging.
    pub fn log_mut(&mut self) -> &mut ActLog {
        &mut self.log
    }
}
