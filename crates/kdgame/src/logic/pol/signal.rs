//! Signals: the six places the game pokes the script graph, and the one property that makes them
//! unlike every other condition — **a signal is an IMPULSE, not a latch**.
//!
//! Recon: `docs/audit/recon-script-02-triggers.md` §2.3; confirmed by the coordinator with a
//! disassembler at `0x62E2A0`, where one handler does all four steps in a row:
//!
//! ```text
//! mov [edi+0x11], 1   ; internal state = 1
//! call 0x6295B0(1)    ; notify subscribers -- a trigger may fire HERE
//! mov [edi+0x11], 0   ; internal state = 0
//! call 0x6295B0(0)    ; notify again
//! ```
//!
//! # The two consequences that shape the whole language
//!
//! * In `on_kill(x) & context(y)` the CONTEXT has to be true **already**, before the kill. The `&`
//!   is true only for the width of the impulse, and the impulse is over before the emitting call
//!   returns.
//! * **Two signals joined by `&` never coincide.** Not a bug in the port and not a bug in the
//!   engine: it is how the language is built, and the shipped campaign is written around it —
//!   `(context(police_dept,2) | context(police_dept,3)) & (on_kill(specops) | on_kill(stormtrooper))`
//!   puts the level conditions on one side and the signals on the other, joined by `&`, with the
//!   signals only ever joined to each other by `|`. The grammar has no `AND_SIGNAL` token at all.
//!
//! A port that latched signals ("both have happened at some point") would pass every test written
//! about formulas and quietly play a different campaign.
//!
//! # Who emits
//!
//! Nobody yet, on purpose. Emission from the real places in the game — end of a conversation, a
//! death, a door being used, the start of a turn, leaving a level — is task A5 of the plan, and it
//! is a task of its own because three green merges once produced a silent loading screen for
//! exactly the reason that the wiring lay BETWEEN the tasks. This module is the receiving end:
//! [`Registry::signal`] and [`Registry::signal_about`].

use super::cond::{CondId, CondKind};
use super::registry::Registry;
use super::task::TaskNodeId;

/// Which signal. The doc of each variant is its imaginary-token name in `off_7097F8`.
///
/// Seven variants for six live signals: `on_end_turn` (`ONETURN_SIGNAL`) is in the grammar and in
/// the port's parser, and appears zero times in shipped data (recon §2.3). It is here so that a
/// file using it builds a node instead of falling into a silent hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignalKind {
    /// `on_start_turn` → `ONSTURN_SIGNAL` (122). No argument.
    ///
    /// ⭐ W6-3 (разведка R8 §2.5 закрыла UNRESOLVED-3): это ход ИГРОКА и только его.
    /// Наблюдатель скриптового слоя `sub_556210` на сообщении 2 `{сторона, фаза}`
    /// открывается гейтом `[ДИЗ]` `0x5563CA cmp dword ptr [eax], 4` — стороны 2 (враг) и
    /// 8 (нейтралы) отбрасываются ДО возникновения сигнала; фаза 0 → `sub_5C25D0` →
    /// эмиттер `sub_5D0400` → безключевой kind 6. Вне боя сигнал приходит парой
    /// `{4,1}`/`{4,0}` для той же стороны 4 (кольцо не вращается, `[ДИЗ] 0x557224`), так
    /// что `nturns` считает ходы игрока и на мирных картах. Фильтр живёт на эмитенте
    /// (сцена), а не здесь — [`crate::logic::pol::runtime::PolRuntime::start_turn`] шлёт
    /// безусловно, и это правильно.
    StartTurn,
    /// `on_end_turn` → `ONETURN_SIGNAL` (123). No argument, no shipped occurrence.
    EndTurn,
    /// `on_leave_level(<level>)` → `ONLEAVELEVEL_SIGNAL` (124), the bus's `kind = 11`.
    ///
    /// The handler (`0x62EE10`) compares its own string against the name of the level being left,
    /// and an EMPTY string is true unconditionally.
    LeaveLevel,
    /// `on_talk(<who>)` → `ONTALK_SIGNAL` (121). Fires when a conversation ENDS.
    Talk,
    /// `on_kill(<who>)` → `ONKILL_SIGNAL` (118).
    Kill,
    /// `on_dead(<who>)` → `ONDEAD_SIGNAL` (119).
    ///
    /// ⭐ W6-2 (разведка закрыла UNRESOLVED-4): оба сигнала живут в ОДНОМ эмиттере смерти
    /// `sub_5D0020` — kind 0 (`on_kill`) УСЛОВНО, kind 1 (`on_dead`) ВСЕГДА, порядок
    /// `[ДИЗ]` `0x5D01B1` (kill) перед `0x5D01BB` (dead); ключ ОБЕИХ эмиссий — sys_id
    /// ЖЕРТВЫ (`edi = запись+0x20`), убийца в ключ не попадает никогда. Условие kind 0 —
    /// трёхчастный предикат убийцы: sys_id непуст (`0x5D0172`), сущность ещё есть в таблице
    /// уровня (`0x5D0191`), байт её стороны `sub_516670 == 4` (`0x5D019C`) — «убита стороной
    /// ИГРОКА», любым бойцом отряда, не только `player`. Убийцу в запись кладёт вызывающий
    /// `sub_518BC0(жертва, убийца)`: источник урона (пуля/взрыв — семейство `sub_584D60`/
    /// `sub_585070`/`sub_585100`, убийца = поле владельца урона `this+44`), транспорт PassDrv
    /// (`sub_5BF570`, убийца = двигавшееся тело), акт `kill(A,B)`/`die(X)` (`sub_631170`:
    /// убийца = первый аргумент; у `die` слот пуст ⇒ 0 ⇒ только `on_dead`), смерть без
    /// источника (`sub_530710` — убийца 0). Порт держит то же разделение в
    /// [`crate::logic::pol::runtime::PolRuntime::body_died`].
    Dead,
    /// `on_use(<what>[, <who>])` → `ONUSE_SIGNAL` (120), the bus's `kind = 2`.
    Use,
}

/// One signal leaf as the script declared it: what it listens for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalSpec {
    pub kind: SignalKind,
    /// The first argument, lower-cased. Empty for `on_start_turn` / `on_end_turn`, and an empty
    /// string matches any emission — which is the original's rule for `on_leave_level` and the only
    /// possible rule for an argument-less signal.
    pub key: String,
    /// The second argument of `on_use(<what>, <who>)`, lower-cased.
    ///
    /// ⭐ W6-4 (разведка закрыла вопрос): парсер `sub_5E83D0` передаёт строителю `sub_621B80`
    /// аргументы в порядке (who, what). Пустой `who` строит `PoL::OnTaskDbSignal` (`sub_62E470`)
    /// с ключом шины `(kind 2, what)` — фильтрует только карта. Непустой `who` строит
    /// `PoL::OnSmbUseSignal` (`sub_62E060`), подписанный ТЕМ ЖЕ ключом `(2, what)`
    /// (`[ДИЗ] 0x62E0CF: push edi (=this+0x20); push 2`), а его обработчик `sub_62E2A0`
    /// ДОПОЛНИТЕЛЬНО сравнивает `who` с `сервер+112` — именем ТЕЛА, использовавшего объект
    /// (`sub_556210` case 7/22 кладёт имя пользователя в строку #2 события, имя объекта —
    /// в ключ карты; `QuestServer::onUse` = `sub_5D05E0` разносит их по серверу). То есть
    /// первый аргумент фильтрует объектом всегда, второй — пользователем, и [`Self::matches`]
    /// воспроизводит это один в один. `on_leave_level` второй аргумент не использует.
    pub who: Option<String>,
}

impl SignalSpec {
    /// Does an emission of `key` (about `subject`, when the emitter knows one) reach this node?
    #[must_use]
    pub fn matches(&self, key: &str, subject: Option<&str>) -> bool {
        if !self.key.is_empty() && !self.key.eq_ignore_ascii_case(key) {
            return false;
        }
        match (&self.who, subject) {
            (Some(expected), Some(actual)) => expected.eq_ignore_ascii_case(actual),
            _ => true,
        }
    }
}

/// One bus subscriber as the script built it. ≙ one node of the subscriber multimap at
/// `sub_5CF9E0()+80`: a condition leaf (`PoL::OnTaskDbSignal`, ctor `sub_62E470`) and a task
/// (`PoL::TalkTask`/`KillTask`/`BringTask`, ctors `sub_6282C0`/`sub_627CA0`/`sub_628740`) are
/// TWO SUBSCRIBERS OF ONE LIST, in the order their constructors ran — the order the `.act`
/// files were parsed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BusLeaf {
    /// A `CondKind::Signal` leaf. ≙ the subscription node `sub_62E470` creates.
    Cond(CondId),
    /// A task leaf. ≙ the connection node the task's constructor creates (`sub_5CED20`).
    Task(TaskNodeId),
}

impl Registry {
    /// A signal arrived from the game. ≙ the shared handler body at `0x62E2A0` / `0x62EE10` /
    /// `0x629210`.
    ///
    /// Every matching leaf is raised, propagated, dropped and propagated again — one leaf fully
    /// finished before the next one starts, because in the original each subscriber's handler does
    /// the whole up-and-down itself. Any trigger this wakes has its act queued by the time the call
    /// returns; see [`Registry::take_fired`].
    pub fn signal(&mut self, kind: SignalKind, key: &str) {
        self.signal_about(kind, key, None);
    }

    /// [`Self::signal`] with the subject the second argument of `on_use` names.
    ///
    /// # ⭐ KDR-123: the walk order is the REVERSE of the subscription order
    ///
    /// The original keeps every subscriber of one (kind, key) in one multimap
    /// (`bus+80`), and its insert-with-hint lands a new EQUAL key immediately BEFORE the
    /// lower bound ([ДИЗ] `sub_5CF650` → `sub_5CE9A0`: `hint->left = new` / `pred->right = new`
    /// — both put the node right before `hint`, which `sub_5CED20` passes as the lower bound
    /// from `sub_5CEC90`). The dispatch walk (`sub_5CF170`: lower_bound, forward while equal,
    /// groups by `tag`) therefore visits the NEWEST subscriber first. Nothing in the shipped
    /// campaign sets a tag (`Task::setTag`'s slot has no callers in the corpus), so every node
    /// keeps its constructor's `tag = 0` and the walk is one group in that reverse order.
    ///
    /// The condition leaves and the task leaves share the one list, so a `talk(moru)`
    /// criterion and an `on_talk(moru)` trigger interleave at their construction positions —
    /// and the quest whose file parsed FIRST (`__sys.act`'s `add_moru`) acts LAST. That order
    /// is the owner's own measurement: on the first conversation with Moru the son line
    /// (`samlee___2a`, `_samlee.act`, parsed later) plays before the `add_hero` question
    /// (`add_moru`, `__sys.act`).
    pub fn signal_about(&mut self, kind: SignalKind, key: &str, subject: Option<&str>) {
        let leaves: Vec<BusLeaf> = self.bus_leaves.iter().rev().copied().collect();
        self.walk_bus(&leaves, kind, key, subject);
    }

    /// One pass over the bus. Two layers, each walked in the reverse subscription order
    /// (⭐ KDR-123, see [`Self::signal_about`]): first the matching CONDITION leaves, then
    /// the matching TASK leaves — the port's own layering, kept since the A5 wiring.
    ///
    /// A live `bring` claim parks the task walk at its position ([`super::task`]'s N5
    /// tract): the leaves AFTER it — in walk order — wait for the delivery's answer, which
    /// is what [`Registry::bring_resume_walk`] continues with.
    pub(super) fn walk_bus(
        &mut self,
        leaves: &[BusLeaf],
        kind: SignalKind,
        key: &str,
        subject: Option<&str>,
    ) {
        for leaf in leaves {
            if let BusLeaf::Cond(id) = *leaf {
                let matches = match &self.condition(id).kind {
                    // The bus is keyed by (kind, string) — the kind is part of the map key
                    // ([ДИЗ] `sub_5CF170` compares node+48 == запрос.kind), so an
                    // `on_start_turn` leaf never hears a `leave_level` emission.
                    CondKind::Signal(spec) => spec.kind == kind && spec.matches(key, subject),
                    _ => false,
                };
                if matches {
                    self.cond_pulse(id);
                }
            }
        }
        for (position, leaf) in leaves.iter().enumerate() {
            let BusLeaf::Task(id) = *leaf else {
                continue;
            };
            if !self.task_leaf_matches(id, kind, key) {
                continue;
            }
            // ⭐ N5/KDR-104: the walk stops at the first UNSOLVED bring, whatever its
            // enabled state — the gate (`bring_claim_alive`) is re-read when the delivery
            // reaches the question. An already-parked walk (a nested impulse the original
            // cannot produce) lets this impulse pass without a second claim and without
            // sweeping the later brings.
            // The suspension holds only the TASK leaves this impulse would still reach —
            // matching the same (kind, key); the condition layer has already been walked in
            // full (and would be pulsed twice otherwise).
            let remaining: Vec<BusLeaf> = leaves[position + 1..]
                .iter()
                .filter(|leaf| match leaf {
                    BusLeaf::Task(id) => self.task_leaf_matches(*id, kind, key),
                    _ => false,
                })
                .copied()
                .collect();
            if self.task_park_bring(id, kind, remaining) {
                return;
            }
            if self.task_leaf_is_unsolved_bring(id, kind) {
                continue;
            }
            // ⭐ TD-Q07: реакция на сигнал — ПО ВИДУ задачи: kill/dead завершаются
            // «забанкованным» фактом и при выключенной задаче, а dead-сигнал у kill(X)
            // фейлит (`627D40`/`627CD0`); talk/bring остаются на правиле `628340`.
            self.task_react(id, kind);
        }
    }
}
