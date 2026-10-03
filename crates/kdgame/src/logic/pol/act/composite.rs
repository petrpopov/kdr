//! Составные акты: последовательный и параллельный.

use super::*;

// composites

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
    pub(super) children: Vec<Box<dyn Act>>,
    pub(super) cursor: usize,
    pub(super) started: bool,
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
    pub(super) fn guard(&self) -> bool {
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
/// **`total` is fixed in the constructor and counts only terminating children.** That single
/// fact is what makes `camfollow` free: it is updated for as long as the group lives, it is never
/// counted, and the group ends when the last child that CAN end does. A `|` all of whose children
/// are non-terminating has `total == 0` and therefore never finishes at all.
///
/// The port replaces `stable_partition` with "skip the children that are already done", which
/// visits the same children in the same order — the partition is stable precisely so that the
/// update order does not change.
#[derive(Debug)]
pub struct ParallelAct {
    pub(super) children: Vec<Box<dyn Act>>,
    pub(super) done_count: usize,
    pub(super) total: usize,
    pub(super) started: bool,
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
