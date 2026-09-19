//! M12 (P1-14): the three BOT nodes of the civilian factory -- `a_bot`, `t_bot`, `r_bot`.
//!
//! Three classes in the original, one machine here, and that is a reading rather than a
//! convenience: `AdvertisingBotNode` (`sub_59A520`), `TradingBotNode` (`sub_59AC10`) and
//! `RepairBotNode` (`sub_59AAE0`) have the same dispatcher shape, the same field layout up to
//! `+28`, the same activity type (`0x47`), the same panic gate and the same three-turn/two-turn
//! counters. What differs is exactly three things, and they are [`BotKind`]:
//!
//! | | `a_bot` | `t_bot` | `r_bot` |
//! |---|---|---|---|
//! | states | 3 | 3 | **2** -- no rest state at all |
//! | where it may walk | any reachable cell | only cells of a disc `r = 10` round its home | any reachable cell |
//! | what "attack" is | follow a target | follow a target inside the zone | **fire at a point above itself** |
//!
//! # The authorial safety net, and where it stops
//!
//! All three print a Russian log line at every branch -- `|ABOT|`, `|TBOT|`, `|RBOT|`, 37 strings
//! between them in `crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`, each one's address physically
//! inside the handler that prints it. So the meaning of every branch below is the author's own,
//! not an inference. What the strings do NOT cover is the field layout and the two counters'
//! thresholds; those are disassembler-grade instead (`docs/audit/recon-bots-and-buses.md`).
//!
//! # The dispatcher (`sub_59A520`, and the other two byte for byte)
//!
//! ```text
//! if the activity slot (+16) is busy:
//!     *a2 = 0; if the activity says "finished": unsubscribe, clear the slot; return 0.0
//! if a2 == null: phase = 0; return 0.0                 -- "a new turn starts"
//! if sub_5C3800(): *a2 = 1; return 1.0                 -- the combat gate
//! if phase == 0:                                       -- the turn's first tick
//!     phase = 1; sub_5AD060(me); waiting = 1           -- hand myself to `PanicPlayerImp`
//! while waiting:
//!     if sub_5AD010(): *a2 = 0; return 0.0             -- the panic reaction still plays
//!     waiting = 0
//! loop { handler(); if !keep { break } }               -- every handler returns 0, so once
//! if phase == 3 { *a2 = 1; phase = 1; return 1.0 } else { *a2 = 0; return 0.0 }
//! ```
//!
//! Two things there are load-bearing:
//!
//! * **the phase is reset to `0` by the NULL-argument call, not by the tail.** The tail writes `1`.
//!   So `sub_5AD060` runs once per turn only because something else ticks the node with a null
//!   out-parameter first -- [`BotNode::begin_turn`] here, [`super::ai_turn::AiSide::begin_turn`]
//!   in the port;
//! * **`phase == 3` is the only way to end a turn.** A handler that leaves the phase at `2` has
//!   queued an activity and the node comes back next frame with the slot busy.
//!
//! # ⚠️ What this port cannot answer, and does not pretend to
//!
//! * ~~**`sub_5B4CB0`'s mask `256`.**~~ **CLOSED at KDR-147/D6** (audit
//!   `docs/audit/2026-09-11-recon-contracts.md` §7.3): `[ДИЗ 516AC0]` answers `entity.word & 0x700`,
//!   so `256` is the KIND-bit "human" (`registry::KIND_PEOPLE`), not any relation. The seam
//!   [`BotWorld::visible_targets`] filters by that mask (`GameScene::bot_visible_targets`); the
//!   subteam-hostility rule KDR-51 had substituted is gone. A VISIBLE PEACEFUL HUMAN is a legal
//!   target -- an advertising bot walks after a passer-by -- and a visible vehicle fails the mask.
//! * ~~**the repair bot's shot.**~~ **CLOSED at P1-18.** The engine queues a `ShootActivity` at a
//!   POINT ([`BotWorld::shoot_above_self`]), and the reason this port had no such path was a wrong
//!   reading rather than a missing subsystem: `sub_5B71F0` builds its target descriptor from the
//!   SHOOTER's own entity id (`0x5b72f0 push esi`), so the "point" is a GATE argument and the pull
//!   has no target to damage at all. `crate::logic::shoot_activity::ShootTarget` carries the
//!   difference and `GameScene::shoot_at_point` is the factory. A repair bot fires now.

use super::ai_node::Ticked;

/// The activity type all three bots build their walk with -- `sub_5AD870(entity, &path, 0x47)`.
///
/// PROVED BY DISASSEMBLER at three separate sites, one per class: `0x59c13b push 0x47`
/// (`AdvertisingBotNode` state 0), `0x59c582 push 0x47` / `0x59b7b7 push 0x47` (`TradingBotNode`
/// states 0 and 1), each followed by `call 0x5ad870`.
///
/// ⚠️ Not the same as the bus's, which is `0x42` ([`super::ai_bus::ACTIVITY_BUS`]), and not the
/// same as a civilian's `0x27` or an enemy's [`super::activity::MASK_MOVE`] (`0x3A7`). Four
/// different numbers for four different classes; sharing one would erase a measured difference.
pub const ACTIVITY_BOT: u32 = 0x47;

/// How many turns of "attack" a bot spends before it gives up and rests.
///
/// PROVED BY DISASSEMBLER: `0x59aed2 cmp dword ptr [esi + 0x30], 3 / jle` in
/// `AdvertisingBotNode::thinkAttack` and the same shape on `[esi + 0x28]` in
/// `RepairBotNode::thinkAttack`. The counter is incremented FIRST and the new value compared, so
/// the state runs on turns `1, 2, 3` and leaves on the fourth -- the author's own string calls it
/// "прошло три тура" (`0x695600`, `0x695A68`).
pub const BOT_ATTACK_TURNS: i32 = 3;

/// How many turns of rest, for the two classes that have a rest state.
///
/// PROVED BY DISASSEMBLER: `0x59bc28 inc dword ptr [esi + 0x2c] / cmp ..., 1 / jle`. The counter
/// is zeroed on the way IN (`thinkAttack` writes `*(this + 11) = 0`), so the state is entered with
/// `0`, reads `1` on the first turn and `2` on the second -- exactly two turns of "отдыхаем"
/// (`0x69570C`) before "на поиск новой цели!" (`0x6956E4`).
pub const BOT_REST_TURNS: i32 = 1;

/// The radius of the disc a `t_bot` may never leave, in cells.
///
/// PROVED BY DISASSEMBLER: `TradingBotNode`'s deserialiser (`sub_598390`) calls
/// `sub_5B47D0(this + 32, 10, this + 40)` right after reading the home cell -- an immediate `10`
/// in the class's own code, not a column of any table. [`super::ai_node::candidate_disc`] is that
/// function, already ported, half-open scan and all.
pub const TRADING_ZONE_RADIUS: i32 = 10;

/// The event code all three subscribe to with `sub_5AD6D0(observer, 7)`: **out of move points**.
///
/// The author names it: "кончились мувпоинты" (`0x695574` `|ABOT|`, `0x695664`, `0x6959E8`
/// `|RBOT|`). It arrives back in the node's own `+24` and every state tests `+24 == 7` before it
/// tries to walk anywhere.
pub const EVENT_OUT_OF_POINTS: i32 = 7;

/// Which of the three bot classes this node is.
///
/// The zone of a `t_bot` is NOT carried here: the node stores its home cell and the world builds
/// the disc, so this type stays `Copy` and [`super::ai_turn::Node`] with it. The engine keeps the
/// expanded cell list on the node (`+40..+48`), which is the same information.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotKind {
    /// `a_bot` -- `AdvertisingBotNode`, `sub_59A520`. Six placements in the shipped data.
    Advertising,
    /// `t_bot` -- `TradingBotNode`, `sub_59AC10`. Four placements, all of them shops.
    Trading,
    /// `r_bot` -- `RepairBotNode`, `sub_59AAE0`. Twelve placements, the most of any bot.
    Repair,
}

impl BotKind {
    /// The prefix the engine prints for this class, which is what every branch below was read
    /// against.
    #[must_use]
    pub const fn log_prefix(self) -> &'static str {
        match self {
            Self::Advertising => "|ABOT|",
            Self::Trading => "|TBOT|",
            Self::Repair => "|RBOT|",
        }
    }

    /// Whether this class has a rest state at all. `r_bot` does not: its dispatcher
    /// (`sub_59AAE0`) has two arms and its terminal state value is `2`, where the other two use
    /// `3`.
    #[must_use]
    pub const fn rests(self) -> bool {
        !matches!(self, Self::Repair)
    }
}

/// The states of a bot node -- the field `+4`, and the same three values for all three classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotState {
    /// `0` -- `sub_59BDE0` / `sub_59C1D0` / `sub_59B880`: look for a target, and walk to a drawn
    /// cell while there is none.
    Searching,
    /// `1` -- `sub_59AEA0` / `sub_59B4F0` / `sub_59B200`: three turns of "attack", which is
    /// following the target for `a_bot`/`t_bot` and firing into the air for `r_bot`.
    Attack,
    /// `2` -- `sub_59BC00` / `sub_59BCF0`: two turns of standing still. **`r_bot` never reaches
    /// this**; see [`BotKind::rests`].
    Rest,
}

/// The turn phase, the field `+8`. Not the same field as [`BotState`] and not the same values.
///
/// `sub_5B8160`'s binary fraction is decided by this alone: `3` means "the turn is over", anything
/// else means "come back next frame".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotPhase {
    /// `0` -- a new turn has started and the panic gate has not been opened yet. Written ONLY by
    /// the null-argument call; see the module doc.
    Fresh,
    /// `1` -- the gate is open and the machine is running.
    Running,
    /// `2` -- an activity was queued; the node comes back when it finishes.
    Acting,
    /// `3` -- "мой ход закончен".
    Spent,
}

/// What one tick of a bot asked the world to do, for the caller to report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotAct {
    /// A `MoveActivity` with type [`ACTIVITY_BOT`] was queued.
    Walk,
    /// `sub_5B71F0` was asked for the repair bot's shot into the air, and took it.
    Repair,
}

/// The seams a bot node needs from a running level, already bound to ONE body.
///
/// Bound to a body rather than taking an index because every one of the engine's own calls opens
/// with `sub_515C40(sub_516550(), *(this + 12))` -- "resolve MY entity" -- and threading that index
/// through each seam would be reproducing a lookup the caller has already made.
pub trait BotWorld {
    /// `sub_510C20(n)` -- a uniform integer over `[0, n - 1]`. The two uniform picks the engine
    /// makes (`sub_5B5470` over entity ids, `sub_5B54A0` over cells) are this plus an index, which
    /// is why they are not seams of their own.
    fn roll_int(&mut self, n: u32) -> u32;

    /// `sub_546900(sub_5164E0(entity))` -- the cell this body stands on.
    fn here(&self) -> Option<usize>;

    /// `sub_5B4CB0(myId, &out, 256)`, or `sub_5B4E00(myId, &out, 256, zone)` when a zone is given.
    ///
    /// Audit §7.3 (KDR-147/D6): the mask is `sub_516AC0(entity) & 256` -- the entity's KIND bit
    /// "human" (`registry::KIND_PEOPLE`), NOT hostility. `GameScene::bot_visible_targets` filters
    /// by it: a visible peaceful human passes, a visible vehicle does not. The zone argument IS
    /// reproduced: the trading bot's candidate targets must additionally stand on one of its own
    /// cells (`sub_5B5C70`).
    fn visible_targets(&mut self, zone: Option<BotZone>) -> Vec<usize>;

    /// `sub_55C270(entity, 0, &out, 4)` -- the cells this body can reach this turn.
    ///
    /// With a zone, the engine instead filters the ZONE by the same flood
    /// (`sub_5B54F0(this + 40, &out, 1)`, this port's [`super::ai_node::keep_reachable`]); the two
    /// describe the same set, so one seam serves both.
    fn reachable_cells(&mut self, zone: Option<BotZone>) -> Vec<usize>;

    /// `sub_55C2E0(entity, x, y, &path)` followed by `sub_5AD870(entity, &path, 0x47)`.
    ///
    /// `false` is the engine's empty route, on which every state prints "заданная точка не
    /// достижима" and puts the target cell back where the body stands.
    fn walk_to(&mut self, cell: usize) -> bool;

    /// `sub_5B5CF0(me, target)` -- "can I still see him?".
    fn can_see(&self, target: usize) -> bool;

    /// `sub_5B5C70(target, zone)` -- "is he standing inside my trading zone?".
    fn target_in_zone(&self, target: usize, zone: BotZone) -> bool;

    /// `sub_55CC20(target)` plus `sub_55CAA0(target)` -- the cell to walk to in order to reach
    /// this target, or `None` for the engine's "к цели нельзя подойти" (`0x6956B0`).
    fn approach_cell(&mut self, target: usize) -> Option<usize>;

    /// `sub_5B71F0(myId, &(my position + (1, 1, 1)), &activity, &error)` -- the repair bot's shot.
    ///
    /// P1-18: the live implementation is `GameScene::bot_repair_shot` -> `GameScene::shoot_at_point`
    /// and it really starts a `ShootActivity`. The DEFAULT stays `false` on purpose: `false` is the
    /// engine's own "выстрел не пошел" branch (`0x695B10`), so a `BotWorld` that cannot fire -- a
    /// test bench, or a level with no weapon data -- still walks a real branch of the machine
    /// instead of a fabricated one.
    fn shoot_above_self(&mut self) -> bool {
        false
    }
}

/// A trading bot's zone, as the world needs it to rebuild the cell list.
///
/// The engine expands it once, in the deserialiser, and keeps the cells; this passes the two
/// numbers instead so the node stays `Copy`. Same set either way --
/// [`super::ai_node::candidate_disc`] is `sub_5B47D0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotZone {
    /// The `+32/+36` home cell -- where the body was standing when its node was built.
    pub home: usize,
    /// [`TRADING_ZONE_RADIUS`].
    pub radius: i32,
}

/// M12 (P1-14): one bot node -- `sub_59A520` / `sub_59AC10` / `sub_59AAE0` and their six handlers.
///
/// The field names are the serialisers' (`sub_597CF0` for `a_bot`, `sub_598390` for `t_bot`), which
/// is what settles which of them are state and which are scratch: the activity slot, the observer
/// and the panic byte are NOT written to the stream and are rebuilt every load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotNode {
    kind: BotKind,
    /// `+4`.
    state: BotState,
    /// `+8`.
    phase: BotPhase,
    /// `+24` -- the last event the observer delivered. Only [`EVENT_OUT_OF_POINTS`] is ever acted
    /// on, and acting on it CLEARS it (`*(this + 6) = 0`).
    event: i32,
    /// `+28` -- the entity the searching state drew. `r_bot` has no such field at all: it never
    /// follows anybody.
    target: Option<usize>,
    /// `+32/+36` for `a_bot` (the cell being walked to) and `+28/+32` for `r_bot`.
    ///
    /// For `t_bot` the engine splits the two: `+32/+36` is the HOME cell, which never moves, and
    /// `+52/+56` is the cell being walked to. [`Self::home`] is that split.
    target_cell: Option<usize>,
    /// `t_bot`'s `+32/+36` only -- the centre of its zone. `None` for the other two classes, which
    /// have no zone.
    home: Option<usize>,
    /// `+48` for `a_bot`, `+68` for `t_bot`, `+40` for `r_bot` -- turns spent attacking.
    attack_turns: i32,
    /// `+44` for `a_bot`, `+64` for `t_bot` -- turns spent resting.
    rest_turns: i32,
    /// `+40` / `+60` / `+36` -- "the panic reaction is still playing". Not serialised.
    awaiting_panic: bool,
    /// What the last tick queued, for the caller's report. Not a field of the original.
    last_act: Option<BotAct>,
}

impl BotNode {
    /// A node of `kind` parked in [`BotState::Searching`], with nothing drawn yet.
    ///
    /// The constructors (`sub_597C40` &co) zero everything, so the target cell starts as the cell
    /// `(0, 0)` -- a real cell on every map. `None` here rather than cell zero, for the same reason
    /// [`super::ai_node::LeafNode::new`] gives: writing cell zero would send bodies to the map
    /// corner on their first tick.
    #[must_use]
    pub fn new(kind: BotKind) -> Self {
        Self {
            kind,
            state: BotState::Searching,
            phase: BotPhase::Fresh,
            event: 0,
            target: None,
            target_cell: None,
            home: None,
            attack_turns: 0,
            rest_turns: 0,
            awaiting_panic: false,
            last_act: None,
        }
    }

    #[must_use]
    pub fn kind(&self) -> BotKind {
        self.kind
    }

    #[must_use]
    pub fn state(&self) -> BotState {
        self.state
    }

    #[must_use]
    pub fn phase(&self) -> BotPhase {
        self.phase
    }

    #[must_use]
    pub fn target(&self) -> Option<usize> {
        self.target
    }

    #[must_use]
    pub fn target_cell(&self) -> Option<usize> {
        self.target_cell
    }

    #[must_use]
    pub fn attack_turns(&self) -> i32 {
        self.attack_turns
    }

    #[must_use]
    pub fn rest_turns(&self) -> i32 {
        self.rest_turns
    }

    /// What the last [`Self::tick`] queued on the world.
    #[must_use]
    pub fn last_act(&self) -> Option<BotAct> {
        self.last_act
    }

    /// The zone this node may walk in, or `None` for a class that has none.
    ///
    /// `sub_598390` builds it from the home cell the moment the node is read, so a `t_bot` that has
    /// not been told where it lives has no zone yet and behaves like an `a_bot` for one turn.
    #[must_use]
    pub fn zone(&self) -> Option<BotZone> {
        match (self.kind, self.home) {
            (BotKind::Trading, Some(home)) => Some(BotZone {
                home,
                radius: TRADING_ZONE_RADIUS,
            }),
            _ => None,
        }
    }

    /// `sub_598390`'s "the home cell has been read" -- where a `t_bot` lives, which is also the
    /// centre of its zone.
    ///
    /// A no-op for the other two classes: they have no such field, and giving them one would give
    /// them a zone the engine never gives them.
    pub fn set_home(&mut self, cell: usize) {
        if matches!(self.kind, BotKind::Trading) {
            self.home = Some(cell);
        }
    }

    /// The `a2 == nullptr` call of the dispatcher: `*(this + 8) = 0` and nothing else.
    ///
    /// PROVED BY DISASSEMBLER -- it is the first branch of all three dispatchers, and it is the
    /// ONLY writer of phase `0`. Without it `sub_5AD060` would run once in the node's whole life,
    /// because the tail writes `1`.
    pub fn begin_turn(&mut self) {
        self.phase = BotPhase::Fresh;
    }

    /// The observer's delivery -- `sub_5AD6D0(this + 5, 7)` subscribed, and this is the callback.
    ///
    /// Only [`EVENT_OUT_OF_POINTS`] has a reader in any of the six handlers, so anything else is
    /// stored and never acted on, exactly as in the original.
    pub fn on_event(&mut self, event: i32) {
        self.event = event;
    }

    /// `case 0` -- `thinkSearching`, and the state where a bot spends nearly all its life.
    ///
    /// The order below is the engine's, and the FALL-THROUGH after a fresh cell is drawn is real:
    /// `sub_59BDE0`'s "дошел до заданной точки" block does not return unless the candidate set was
    /// empty, so a bot that has arrived draws a new cell and starts walking to it in the SAME tick.
    fn tick_searching(&mut self, world: &mut dyn BotWorld) -> bool {
        let zone = self.zone();
        // 1. "вижу цель - в атаку" (`0x695510`). The target is chosen UNIFORMLY AT RANDOM out of
        //    everything visible -- `sub_5B5470(vec)` is `vec[sub_510C20(len)]` -- and NOT the
        //    nearest one, which is what every combat class picks.
        //
        //    `r_bot` skips this whole branch: `sub_59B880` has no `sub_5B4CB0` call in it and no
        //    target field to put an answer in.
        if !matches!(self.kind, BotKind::Repair) {
            let seen = world.visible_targets(zone);
            if !seen.is_empty() {
                let pick = world.roll_int(u32::try_from(seen.len()).unwrap_or(1)) as usize;
                self.target = seen.get(pick).copied();
                self.state = BotState::Attack;
                self.phase = BotPhase::Acting;
                self.attack_turns = 0;
                return false;
            }
        }

        // 2. "дошел до заданной точки" (`0x69553C`, `0x69598C`).
        if self.target_cell.is_none() || self.target_cell == world.here() {
            let cells = world.reachable_cells(zone);
            if cells.is_empty() {
                // "мне некуда ходить!!!" (`0x6959C0`, `0x69579C`) -- `a_bot` has no such string
                // because its pass field is never intersected with anything, but the branch is the
                // same one and it ends the turn where the body stands.
                self.phase = BotPhase::Spent;
                return false;
            }
            let pick = world.roll_int(u32::try_from(cells.len()).unwrap_or(1)) as usize;
            self.target_cell = cells.get(pick).copied();
            // ⚠️ `r_bot` ALSO changes state here, and that is the whole difference between it and
            // the other two: `sub_59B880` writes `*(this + 1) = 1` and `*(this + 10) = 0` in this
            // very branch, so a repair bot that has arrived spends its next three turns
            // "repairing" instead of walking again.
            if matches!(self.kind, BotKind::Repair) {
                self.state = BotState::Attack;
                self.attack_turns = 0;
                self.phase = BotPhase::Spent;
                return false;
            }
            // ...and the other two fall through into the walk below, in the same tick.
        }

        // 3. "кончились мувпоинты" (`0x695574`, `0x6959E8`).
        if self.event == EVENT_OUT_OF_POINTS {
            self.event = 0;
            self.phase = BotPhase::Spent;
            return false;
        }

        // 4. "иду в заданную точку" (`0x6955A0`, `0x695A10`).
        let Some(cell) = self.target_cell else {
            self.phase = BotPhase::Spent;
            return false;
        };
        if world.walk_to(cell) {
            self.last_act = Some(BotAct::Walk);
        } else {
            // "заданная точка не достижима" (`0x6955CC`, `0x695A38`): the target cell is reset to
            // the body's own, so the next tick reads "arrived" and draws again.
            self.target_cell = world.here();
        }
        self.phase = BotPhase::Acting;
        false
    }

    /// `case 1` -- `thinkAttack`, which for two of the three classes fires nothing at all.
    ///
    /// PROVED BY DISASSEMBLER + the author's own strings: `sub_59AEA0` and `sub_59B4F0` contain no
    /// call to `sub_5B71F0` or any other weapon path anywhere in their 860 and 830 bytes. An
    /// advertising bot "attacking" a passer-by is an advertising bot walking after him.
    fn tick_attack(&mut self, world: &mut dyn BotWorld) -> bool {
        // `if (*(this + 2) == 1) ++counter` -- the counter only advances on the turn's FIRST tick,
        // so a turn in which the bot queues a walk and comes back does not cost it two turns.
        if self.phase == BotPhase::Running {
            self.attack_turns += 1;
        }
        // "прошло три тура" (`0x695600` `|ABOT|`, `0x695A68` `|RBOT|`).
        if self.attack_turns > BOT_ATTACK_TURNS {
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        }

        if matches!(self.kind, BotKind::Repair) {
            return self.tick_repair(world);
        }

        let Some(target) = self.target else {
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        };
        // "цель потеряна" (`0x695630`). `t_bot` asks a SECOND question here and leaves on either
        // one: "цель ушла из зоны торговли" (`0x695884`), `sub_5B5C70(target, this + 40) == 0`.
        let lost = !world.can_see(target)
            || self
                .zone()
                .is_some_and(|zone| !world.target_in_zone(target, zone));
        if lost {
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        }
        // "кончились мувпоинты" (`0x695664`).
        if self.event == EVENT_OUT_OF_POINTS {
            self.event = 0;
            self.phase = BotPhase::Spent;
            return false;
        }
        // "идем к цели" (`0x695690`). ⚠️ The pass field is flooded in mode **5** here and in mode
        // **4** in the searching state (`0x59b03b push 5` against `0x59c116 push 4`); this port has
        // one flood and cannot tell the two apart, which is recorded in
        // `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
        let Some(cell) = world.approach_cell(target) else {
            // "к цели нельзя подойти - на отдых" (`0x6956B0`).
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        };
        if world.here() == Some(cell) {
            // Standing on it already: the engine gives the turn back without routing anywhere.
            self.phase = BotPhase::Spent;
            return false;
        }
        if world.walk_to(cell) {
            self.last_act = Some(BotAct::Walk);
            self.phase = BotPhase::Acting;
        } else {
            // The same string `0x6956B0` a second time -- an empty route is "нельзя подойти" too.
            self.leave_attack();
            self.phase = BotPhase::Spent;
        }
        false
    }

    /// The repair half of `case 1` -- `sub_59B200`, and the one place any of the six classes fires.
    ///
    /// "Repairing" is a shot from the bot's own weapon at the point `(x + 1, y + 1, z + 1)` off its
    /// own world position -- into the air directly above itself. The constant is the same for all
    /// three axes and is `1.0f` exactly: `0x59b328 movss xmm0, dword ptr [0x68210c]`, and the four
    /// bytes at `0x68210C` are `00 00 80 3f`. Checked against the instruction stream rather than
    /// taken from Hex-Rays, because float constants are precisely where the decompiler has lied to
    /// this project before.
    fn tick_repair(&mut self, world: &mut dyn BotWorld) -> bool {
        // "кончились мувпоинты" (`0x695A98`).
        if self.event == EVENT_OUT_OF_POINTS {
            self.event = 0;
            self.phase = BotPhase::Spent;
            return false;
        }
        // "будем стрелять" (`0x695AC4`), then either "выстрел пошел!!!" (`0x695AE8`) or the error
        // line (`0x695B10`).
        if world.shoot_above_self() {
            self.last_act = Some(BotAct::Repair);
            self.phase = BotPhase::Acting;
        } else {
            self.phase = BotPhase::Spent;
        }
        false
    }

    /// Where a bot goes when its three turns of attack are over -- and it is not the same place for
    /// all three classes.
    fn leave_attack(&mut self) {
        if self.kind.rests() {
            // `*(this + 1) = 2; *(this + 11) = 0` -- the rest counter is zeroed on the way IN,
            // which is why [`BOT_REST_TURNS`] reads the way it does.
            self.state = BotState::Rest;
            self.rest_turns = 0;
        } else {
            // `sub_59B200`'s own tail: `*(this + 1) = 0`. A repair bot has no rest state, so it
            // goes straight back to drawing a new cell.
            self.state = BotState::Searching;
        }
    }

    /// `case 2` -- `sub_59BC00` / `sub_59BCF0`, two turns of standing still.
    ///
    /// The two handlers are byte-for-byte the same function on two different counter offsets, which
    /// is why one body serves both classes here.
    fn tick_rest(&mut self) -> bool {
        self.rest_turns += 1;
        if self.rest_turns > BOT_REST_TURNS {
            // "на поиск новой цели!" (`0x6956E4`).
            self.state = BotState::Searching;
        }
        // ...otherwise "отдыхаем" (`0x69570C`). Either way the turn is over.
        self.phase = BotPhase::Spent;
        false
    }

    /// One frame -- `sub_59A520` / `sub_59AC10` / `sub_59AAE0`.
    ///
    /// `action_busy` is the engine's `+16` activity slot, `in_combat` the `sub_5C3800` gate, and
    /// `panic_holds` the answer of `sub_5AD010` -- the port's [`super::panic::PanicPlayer::busy`].
    /// The panic gate's own `sub_5AD060` half is the caller's, because the singleton it assigns to
    /// is one object for the whole game and cannot live on a node.
    pub fn tick(
        &mut self,
        world: &mut dyn BotWorld,
        action_busy: bool,
        in_combat: bool,
        panic_holds: bool,
    ) -> Ticked {
        self.last_act = None;
        if action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        // The combat gate, with the polarity this port committed to for every other node class --
        // see `CivilianNode::tick`'s own note on `sub_5C3800` being UNRESOLVED.
        if !in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }
        if self.phase == BotPhase::Fresh {
            self.phase = BotPhase::Running;
            // `sub_5AD060(me)` happens in the caller; this is the `*(this + 40) = 1` that follows.
            self.awaiting_panic = true;
        }
        if self.awaiting_panic {
            if panic_holds {
                return Ticked {
                    fraction: 0.0,
                    turn_spent: false,
                    steps: 0,
                };
            }
            self.awaiting_panic = false;
        }

        // Every handler returns `0`, so the engine's `while (1)` runs exactly once. Reproduced as
        // one call rather than a loop, and the handlers' return value is kept so a future reading
        // that finds a `1` has somewhere to put it.
        let again = match self.state {
            BotState::Searching => self.tick_searching(world),
            BotState::Attack => self.tick_attack(world),
            BotState::Rest => self.tick_rest(),
        };
        debug_assert!(!again, "no bot handler of the original ever returns 1");

        if self.phase == BotPhase::Spent {
            self.phase = BotPhase::Running;
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 1,
            }
        } else {
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 1,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world of plain numbers: the trait exists so the machine can be driven without a level.
    struct Bench {
        rolls: Vec<u32>,
        here: Option<usize>,
        visible: Vec<usize>,
        reachable: Vec<usize>,
        walk_ok: bool,
        can_see: bool,
        in_zone: bool,
        approach: Option<usize>,
        shot_ok: bool,
        walked: Vec<usize>,
        shots: u32,
        zones_asked: Vec<Option<BotZone>>,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                rolls: Vec::new(),
                here: Some(100),
                visible: Vec::new(),
                reachable: vec![7, 8, 9],
                walk_ok: true,
                can_see: true,
                in_zone: true,
                approach: Some(42),
                shot_ok: false,
                walked: Vec::new(),
                shots: 0,
                zones_asked: Vec::new(),
            }
        }
    }

    impl BotWorld for Bench {
        fn roll_int(&mut self, n: u32) -> u32 {
            if self.rolls.is_empty() {
                return 0;
            }
            self.rolls.remove(0) % n.max(1)
        }
        fn here(&self) -> Option<usize> {
            self.here
        }
        fn visible_targets(&mut self, zone: Option<BotZone>) -> Vec<usize> {
            self.zones_asked.push(zone);
            self.visible.clone()
        }
        fn reachable_cells(&mut self, zone: Option<BotZone>) -> Vec<usize> {
            self.zones_asked.push(zone);
            self.reachable.clone()
        }
        fn walk_to(&mut self, cell: usize) -> bool {
            if self.walk_ok {
                self.walked.push(cell);
            }
            self.walk_ok
        }
        fn can_see(&self, _target: usize) -> bool {
            self.can_see
        }
        fn target_in_zone(&self, _target: usize, _zone: BotZone) -> bool {
            self.in_zone
        }
        fn approach_cell(&mut self, _target: usize) -> Option<usize> {
            self.approach
        }
        fn shoot_above_self(&mut self) -> bool {
            self.shots += 1;
            self.shot_ok
        }
    }

    fn run(node: &mut BotNode, world: &mut Bench) -> Ticked {
        node.tick(world, false, true, false)
    }

    // -- the gates ---------------------------------------------------------------------------

    #[test]
    fn a_busy_activity_slot_stops_the_machine_dead() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, true, true, false);
        assert_eq!(ticked.steps, 0);
        assert!(!ticked.turn_spent);
        assert_eq!(node.state(), BotState::Searching);
        assert!(world.walked.is_empty());
    }

    #[test]
    fn out_of_combat_the_turn_is_declared_spent_without_thinking() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, false, false);
        assert!(ticked.turn_spent);
        assert_eq!(ticked.fraction, 1.0);
        assert_eq!(ticked.steps, 0);
        assert!(world.walked.is_empty());
    }

    #[test]
    fn a_playing_panic_reaction_holds_the_turn_and_the_node_does_not_think() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, true, true);
        assert!(!ticked.turn_spent);
        assert_eq!(ticked.fraction, 0.0);
        assert!(world.walked.is_empty());
        // ...and it is still waiting on the next frame.
        let ticked = node.tick(&mut world, false, true, true);
        assert!(!ticked.turn_spent);
    }

    #[test]
    fn begin_turn_reopens_the_panic_gate() {
        let mut node = BotNode::new(BotKind::Advertising);
        assert_eq!(node.phase(), BotPhase::Fresh);
        let mut world = Bench::new();
        let _ = run(&mut node, &mut world);
        assert_ne!(node.phase(), BotPhase::Fresh);
        node.begin_turn();
        assert_eq!(node.phase(), BotPhase::Fresh);
    }

    // -- searching ---------------------------------------------------------------------------

    #[test]
    fn a_seen_target_is_drawn_uniformly_and_not_taken_nearest() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![11, 22, 33];
        // The engine's `sub_5B5470` indexes with one `sub_510C20(len)` draw.
        world.rolls = vec![2];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.target(), Some(33), "the THIRD entity, not the first");
        assert_eq!(node.state(), BotState::Attack);
        assert_eq!(node.attack_turns(), 0);
    }

    #[test]
    fn arriving_draws_a_new_cell_and_walks_to_it_in_the_same_tick() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.reachable = vec![70, 80, 90];
        world.rolls = vec![1];
        let ticked = run(&mut node, &mut world);
        assert_eq!(node.target_cell(), Some(80));
        assert_eq!(world.walked, vec![80], "the fall-through is real");
        assert!(!ticked.turn_spent, "an activity was queued, phase 2");
    }

    #[test]
    fn an_empty_pass_field_ends_the_turn_where_the_body_stands() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.reachable = Vec::new();
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert!(world.walked.is_empty());
    }

    #[test]
    fn an_unreachable_point_is_reset_to_the_body_own_cell() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.reachable = vec![55];
        world.walk_ok = false;
        let _ = run(&mut node, &mut world);
        assert_eq!(
            node.target_cell(),
            Some(100),
            "reset to `here`, so the next tick draws again"
        );
    }

    #[test]
    fn out_of_move_points_ends_the_turn_and_clears_the_event() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        // Already standing on the cell it was walking to would draw a new one, so give it one it
        // is NOT standing on.
        node.set_home(0);
        let mut world2 = Bench::new();
        world2.reachable = vec![13];
        let _ = run(&mut node, &mut world2);
        assert_eq!(node.target_cell(), Some(13));
        node.on_event(EVENT_OUT_OF_POINTS);
        node.begin_turn();
        let ticked = node.tick(&mut world, false, true, false);
        assert!(ticked.turn_spent);
        assert!(world.walked.is_empty(), "no walk on the out-of-points turn");
    }

    // -- attack ------------------------------------------------------------------------------

    #[test]
    fn attack_runs_three_turns_and_then_rests_for_two() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);

        // Three turns of following.
        for turn in 1..=3 {
            node.begin_turn();
            let _ = run(&mut node, &mut world);
            assert_eq!(node.attack_turns(), turn, "turn {turn}");
            assert_eq!(node.state(), BotState::Attack);
        }
        // The fourth reads `4 > 3`.
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest);
        assert_eq!(node.rest_turns(), 0, "zeroed on the way in");

        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest, "first rest turn");
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Searching, "exactly two rest turns");
    }

    #[test]
    fn an_advertising_bot_never_fires() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        for _ in 0..6 {
            node.begin_turn();
            let _ = run(&mut node, &mut world);
        }
        assert_eq!(world.shots, 0);
    }

    #[test]
    fn losing_sight_of_the_target_sends_the_bot_to_rest() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        world.can_see = false;
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest);
    }

    /// ⭐ KDR-51: «к цели нельзя подойти - на отдых» (`0x6956B0`) — `approach_cell == None`
    /// (цель-«остров», волна в неё ни разу не упёрлась) уводит узел в `Rest` этим же тиком, без
    /// единой попытки маршрута; ход отдан, сторона не виснет.
    #[test]
    fn an_unapproachable_target_sends_the_bot_to_rest_without_a_walk() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);
        world.approach = None;
        node.begin_turn();
        let ticked = run(&mut node, &mut world);
        assert_eq!(
            node.state(),
            BotState::Rest,
            "«к цели нельзя подойти - на отдых»"
        );
        assert!(ticked.turn_spent, "ход отдан сразу, а не застрял");
        assert!(world.walked.is_empty(), "в никуда узел не идёт");
    }

    // -- the trading zone --------------------------------------------------------------------

    #[test]
    fn only_a_trading_bot_has_a_zone_and_only_once_it_knows_its_home() {
        let mut trading = BotNode::new(BotKind::Trading);
        assert_eq!(trading.zone(), None, "no home read yet");
        trading.set_home(4);
        assert_eq!(
            trading.zone(),
            Some(BotZone {
                home: 4,
                radius: TRADING_ZONE_RADIUS
            })
        );
        let mut advertising = BotNode::new(BotKind::Advertising);
        advertising.set_home(4);
        assert_eq!(advertising.zone(), None, "a_bot has no such field");
    }

    #[test]
    fn a_trading_bot_asks_the_world_only_about_its_zone() {
        let mut node = BotNode::new(BotKind::Trading);
        node.set_home(4);
        let mut world = Bench::new();
        let _ = run(&mut node, &mut world);
        assert!(
            world
                .zones_asked
                .iter()
                .all(|zone| zone == &node.zone() && zone.is_some()),
            "every seam call carried the zone: {:?}",
            world.zones_asked
        );
    }

    #[test]
    fn a_target_that_leaves_the_trading_zone_is_dropped_even_while_visible() {
        let mut node = BotNode::new(BotKind::Trading);
        node.set_home(4);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);
        world.can_see = true;
        world.in_zone = false;
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest, "«цель ушла из зоны торговли»");
    }

    // -- the repair bot ----------------------------------------------------------------------

    #[test]
    fn a_repair_bot_never_looks_for_a_target() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.visible = vec![5, 6, 7];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.target(), None);
        assert!(
            world.zones_asked.len() == 1,
            "only the pass-field call was made"
        );
    }

    #[test]
    fn arriving_puts_a_repair_bot_straight_into_its_repair_turns() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.reachable = vec![70];
        let ticked = run(&mut node, &mut world);
        assert_eq!(node.target_cell(), Some(70));
        assert_eq!(node.state(), BotState::Attack, "no fall-through for r_bot");
        assert!(ticked.turn_spent);
        assert!(world.walked.is_empty(), "r_bot does NOT walk in that tick");
    }

    #[test]
    fn a_repair_bot_shoots_for_three_turns_and_then_goes_back_to_searching() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.shot_ok = true;
        world.reachable = vec![70];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);
        for _ in 0..3 {
            node.begin_turn();
            let _ = run(&mut node, &mut world);
        }
        assert_eq!(world.shots, 3, "three shots, one per turn");
        assert_eq!(node.state(), BotState::Attack);
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(
            node.state(),
            BotState::Searching,
            "r_bot has no rest state at all"
        );
        assert!(!BotKind::Repair.rests());
    }

    #[test]
    fn a_refused_shot_is_the_engine_own_branch_and_costs_the_turn() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.shot_ok = false;
        world.reachable = vec![70];
        let _ = run(&mut node, &mut world);
        node.begin_turn();
        let ticked = run(&mut node, &mut world);
        assert_eq!(world.shots, 1);
        assert!(ticked.turn_spent, "«выстрел не пошел» ends the turn");
        assert_eq!(node.state(), BotState::Attack, "and stays in the state");
    }

    #[test]
    fn the_default_seam_refuses_the_shot() {
        struct Bare;
        impl BotWorld for Bare {
            fn roll_int(&mut self, _n: u32) -> u32 {
                0
            }
            fn here(&self) -> Option<usize> {
                None
            }
            fn visible_targets(&mut self, _zone: Option<BotZone>) -> Vec<usize> {
                Vec::new()
            }
            fn reachable_cells(&mut self, _zone: Option<BotZone>) -> Vec<usize> {
                Vec::new()
            }
            fn walk_to(&mut self, _cell: usize) -> bool {
                false
            }
            fn can_see(&self, _target: usize) -> bool {
                false
            }
            fn target_in_zone(&self, _target: usize, _zone: BotZone) -> bool {
                false
            }
            fn approach_cell(&mut self, _target: usize) -> Option<usize> {
                None
            }
        }
        assert!(!Bare.shoot_above_self());
    }

    // -- the constants -----------------------------------------------------------------------

    #[test]
    fn the_measured_constants_are_the_measured_values() {
        assert_eq!(ACTIVITY_BOT, 0x47);
        assert_eq!(BOT_ATTACK_TURNS, 3);
        assert_eq!(BOT_REST_TURNS, 1);
        assert_eq!(TRADING_ZONE_RADIUS, 10);
        assert_eq!(EVENT_OUT_OF_POINTS, 7);
        assert_eq!(BotKind::Advertising.log_prefix(), "|ABOT|");
        assert_eq!(BotKind::Trading.log_prefix(), "|TBOT|");
        assert_eq!(BotKind::Repair.log_prefix(), "|RBOT|");
    }
}
