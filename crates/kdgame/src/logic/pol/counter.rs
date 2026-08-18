//! `PoL::UsualCounter` — the integer leaves of the condition graph.
//!
//! A counter is the only mutable value the script language has. `inc(nturns)`, `reset(nturns)` and
//! `add(money, 100)` write it; `nturns >= 5` reads it. It is also the only leaf whose change the
//! game itself pushes into the graph without an event: an act writes a counter, the counter tells
//! its subscribers, and a trigger can fire inside that call.
//!
//! Recon: `docs/audit/recon-script-02-triggers.md` §2.5 (slot table, layout, signedness).
//!
//! # What this module is NOT
//!
//! The ACTS `inc` / `dec` / `reset` / `add` / `pulse` are not here — they are the act interpreter's
//! job (task A4/C1 of `docs/superpowers/plans/2026-08-16-script-engine-plan.md`). This module is the
//! value carrier plus the notification those acts have to go through, so that whoever writes them
//! cannot accidentally write the field and skip the graph.
//!
//! # Layout of the original, for the reader who will diff this
//!
//! ```text
//! +12  notification list, NotifyFn<void(int)>
//! +16  value    (i32, Save/Load write exactly this)
//! +20  initial  (i32, Init: value = initial)
//! +24  Condition* — permission to inc (its published state is read)
//! +28  Condition* — permission to dec
//! ```

use super::cond::CondId;
use super::registry::Registry;

/// The value a bare `counter X;` starts at.
///
/// ⚠️ This is the recon report's INFERENCE, not a measurement: `Init` (`0x62BEB0`) is
/// `value(+16) = initial(+20)`, and a declaration without `= N` gives the constructor no other
/// source for `+20`. All 111 shipped counters are declared bare, so the port has no shipped case
/// that could tell 0 apart from anything else. Recon §2.5.
pub const COUNTER_INITIAL_DEFAULT: i32 = 0;

/// Where the port keeps a counter's body — an index into [`Registry`]'s counter arena.
///
/// ⚠️ Not the object's identity: that is [`super::registry::ObjectId`], handed out by one
/// campaign-wide counter ([ДИЗ] `0x5CABC1` reads `server[0]`, `0x5CAC2A` increments it). The id has
/// a kind tag in its high bits which `sub_5CA620` masks off again — [ДИЗ] `0x5CABCA or edi,
/// 0x4000000`, the only occurrence of that constant in the image, so the tag of a counter is
/// UNRESOLVED (R7 §3.3/§3.4; `docs/audit/recon-script-02-triggers.md` §2.0 reads the packed field
/// as `(type_id << 24) | index`, type 21 for `UsualCounter` and 20 for `RefCounter`, but that is
/// [ПСК] over a layout, not the instruction that writes it).
///
/// The port stores neither tag nor packed form: the only place either would be observable is a save
/// file, and the port writes none (a deliberate omission, plan §"Чего этот план сознательно
/// НЕ делает").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CounterId(pub(super) u32);

impl CounterId {
    /// The arena index.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// One counter. ≙ `PoL::UsualCounter`, v-table `0x69A420`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterNode {
    /// The declared name, lower-cased. `None` for the anonymous counters a comparison wraps its
    /// literal operand in — the original builds those too, under the names `<owner>:left` and
    /// `<owner>:right` (recon §2.5), because both sides of a comparison are read through the
    /// `Counter` v-table and a literal has to be an object to be read that way.
    pub name: Option<String>,
    /// `+16`.
    pub value: i32,
    /// `+20`.
    pub initial: i32,
    /// `+24` — `inc` happens only while this condition's published state is true. `None` is the
    /// original's null pointer, which its `And` sibling reads as TRUE (recon §2.6), so `None` here
    /// means "always allowed".
    pub inc_gate: Option<CondId>,
    /// `+28` — same for `dec`.
    pub dec_gate: Option<CondId>,
    /// `+12`, the notification list. Only comparisons ever subscribe: `NotifyFn<void(int)>` has
    /// exactly one implementor, `CompareCondition` (recon §2.2, proof Б).
    pub(super) subscribers: Vec<CondId>,
}

impl CounterNode {
    /// A declared counter: `counter X;` or `counter X = N;`.
    pub(super) fn declared(name: String, initial: i32) -> Self {
        Self {
            name: Some(name),
            value: initial,
            initial,
            inc_gate: None,
            dec_gate: None,
            subscribers: Vec::new(),
        }
    }

    /// The counter a comparison wraps a literal in. It has no writer, so its value never moves.
    pub(super) fn constant(value: i32) -> Self {
        Self {
            name: None,
            value,
            initial: value,
            inc_gate: None,
            dec_gate: None,
            subscribers: Vec::new(),
        }
    }
}

impl Registry {
    /// Current value. ≙ slot 10, `0x5164E0`.
    #[must_use]
    pub fn counter_value(&self, id: CounterId) -> i32 {
        self.counters[id.index()].value
    }

    /// The value `Init` returns to. ≙ slot 12, `0x4FB390`.
    #[must_use]
    pub fn counter_initial(&self, id: CounterId) -> i32 {
        self.counters[id.index()].initial
    }

    /// Write the counter and, **if the value really moved**, push the change into the graph.
    /// ≙ slot 11, `0x62BEF0`.
    ///
    /// This is the only writer. Every act that changes a counter goes through it, which is what
    /// makes the graph event-driven: the notification travels up to the triggers inside this call,
    /// and a trigger's act is queued before it returns.
    pub fn counter_set(&mut self, id: CounterId, value: i32) {
        if self.counters[id.index()].value == value {
            return;
        }
        self.counters[id.index()].value = value;
        self.notify_counter(id);
    }

    /// `value += 1`, but only while the inc gate is open. ≙ slot 8, `0x62BE90`.
    pub fn counter_inc(&mut self, id: CounterId) {
        if !self.gate_open(self.counters[id.index()].inc_gate) {
            return;
        }
        self.counter_set(id, self.counters[id.index()].value.wrapping_add(1));
    }

    /// `value -= 1`, but only while the dec gate is open. ≙ slot 9, `0x62BE70`.
    ///
    /// `dec(` has zero occurrences in shipped data (recon §2.5); it exists here because the gate
    /// mechanism is symmetric and leaving half of it out would hide that.
    pub fn counter_dec(&mut self, id: CounterId) {
        if !self.gate_open(self.counters[id.index()].dec_gate) {
            return;
        }
        self.counter_set(id, self.counters[id.index()].value.wrapping_sub(1));
    }

    /// `value += delta`, the `add(X, N)` act's arithmetic. Gated like [`Self::counter_inc`].
    ///
    /// ⚠️ The gate here is the port's reading, not a measurement: `ADD_ACT`'s body was not read in
    /// recon, only `Inc`/`Dec`. Treating `add` as a repeated `inc` is the only reading under which
    /// `enable_counter` means anything.
    pub fn counter_add(&mut self, id: CounterId, delta: i32) {
        if !self.gate_open(self.counters[id.index()].inc_gate) {
            return;
        }
        self.counter_set(id, self.counters[id.index()].value.wrapping_add(delta));
    }

    /// Back to the initial value, notifying subscribers. This is what `reset(X)` needs.
    ///
    /// ⚠️ Deliberately NOT the original's slot 6 (`Init`, `0x62BEB0`), which assigns `+16` directly
    /// and therefore notifies nobody. `RESET_ACT`'s body was not read in recon; the silent reading
    /// cannot be right, because `trigger clear_nturns_a = on_leave_level(...) : reset(nturns).`
    /// exists precisely so that `nturns >= 5` stops holding, and a silent write would leave every
    /// comparison on `nturns` stuck at its stale result forever. Use [`Self::counter_init`] for the
    /// silent form.
    pub fn counter_reset(&mut self, id: CounterId) {
        self.counter_set(id, self.counters[id.index()].initial);
    }

    /// `value = initial` with NO notification. ≙ slot 6, `0x62BEB0`.
    ///
    /// The original reaches this only through a full registry reset (recon UNRESOLVED-1: who calls
    /// slot 6 was not established). The port keeps it separate from [`Self::counter_reset`] so that
    /// the two readings never get silently merged.
    pub fn counter_init(&mut self, id: CounterId) {
        let node = &mut self.counters[id.index()];
        node.value = node.initial;
    }

    /// Raise the counter by `delta` and drop it straight back, producing two waves of notification
    /// and leaving the value where it was. ≙ `PoL::PulseAct::Do`, `0x630530`.
    ///
    /// This is the counter-side half of `pulse(X, N)`; the act itself belongs to A4. It is the only
    /// way the language has to give a COUNTER input the impulse shape a signal has natively — and
    /// `pulse` appears zero times in shipped data, so nothing in the campaign depends on it.
    pub fn counter_pulse(&mut self, id: CounterId, delta: i32) {
        let value = self.counters[id.index()].value;
        self.counter_set(id, value.wrapping_add(delta));
        self.counter_set(id, value);
    }

    /// Is an `inc`/`dec` permission condition open? A missing gate is open, matching the original's
    /// null-pointer-is-true reading of a child (recon §2.6).
    fn gate_open(&self, gate: Option<CondId>) -> bool {
        gate.is_none_or(|id| self.cond_state(id))
    }

    /// Tell every comparison built on this counter to recompute. ≙ `0x6295B0` over `+12`.
    ///
    /// Order is the subscription order, i.e. the order the `.act` files were parsed in — the
    /// original walks an intrusive list built by push-back, and a different order means a different
    /// order of fired acts on one event.
    fn notify_counter(&mut self, id: CounterId) {
        let subscribers = self.counters[id.index()].subscribers.clone();
        for subscriber in subscribers {
            self.cond_recompute(subscriber);
        }
    }
}
