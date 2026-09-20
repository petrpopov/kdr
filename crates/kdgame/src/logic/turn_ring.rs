//! M7.1: the turn driver in the original's own shape -- a SEVEN-slot ring of side players ticked
//! EVERY FRAME, `sub_557150`.
//!
//! [`super::turn`]'s [`super::turn::TurnManager`] models turn passing as a discrete request ("pass
//! the turn now"), because when it was written this port had no AI and nothing to tick. The
//! original has no such call at all: `sub_510280` (slot 3 of `UsualLogicFrame`'s vtable) drives
//! `sub_557150` once per frame, and a side ends its turn by REPORTING that it is done from inside
//! its own tick. M7 needs that shape, because an AI turn is computed and shown in the same frame.
//!
//! # `sub_557150`, read off the decompilation
//!
//! The container is `{ current: u32; slots: [BasePlayer*; 7] }`. `current == 7` is its own sentinel
//! for "no turn has begun yet" ([`NO_TURN`]). A side player is ticked through vtable slot 2 (byte
//! offset `+8`) with a single `int*` argument: `NULL` for a side that is not the current one, and a
//! pointer to a zeroed local for the current one. `*arg == 1` on return means "my side has finished
//! its turn".
//!
//! ```text
//! if slots[0] == NULL: return                        -- the whole driver is gated on SLOT 0
//! if current == 7:
//!     current = 0
//!     fire {slots[0].side_code, phase 0}             -- "began"
//!     return                                         -- nothing is ticked on this frame
//! for i in 0..7: if slots[i] && i != current: slots[i]->tick(NULL)
//! done = 0; slots[current]->tick(&done)
//! if done == 1:
//!     fire {slots[current].side_code, phase 1}       -- "ended"
//!     if sub_5C3800() != 0 && slots[current].side_code == 4:
//!         goto FIRE_BEGAN                            -- out of combat the PLAYER keeps the turn
//!     do { current = (current + 1) % 7 } while slots[current] == NULL
//!     switch slots[current].side_code:               -- 2/4/8 only; any other code sends nothing
//!         2 -> "game_new_enemy_turn"   4 -> "game_new_turn"   8 -> "game_new_neutral_turn"
//!     FIRE_BEGAN: fire {slots[current].side_code, phase 0}
//! ```
//!
//! Three details of that listing are easy to lose and each is reproduced deliberately:
//!
//! * the driver's opening guard tests **slot 0 specifically**, not "any occupied slot" -- a ring
//!   whose slot 0 is empty does nothing at all, however many later slots are filled;
//! * the ring advance is a `do`/`while`, so it always moves at least one slot and then skips empty
//!   ones -- it can never sit still on a `done` report;
//! * on the out-of-combat player branch the "ended" event still fires and is immediately followed
//!   by a fresh "began" event for the SAME side, with `current` unmoved and no `game_new_*`
//!   message in between.
//!
//! `sub_5C3800` is the combat-mode flag this port already carries (see [`super::turn`]'s own
//! "out-of-combat special case" section): it returns non-zero exactly when the game is OUT of
//! combat, which is why the parameter here is named for what the branch DOES.
//!
//! # What this module is not
//!
//! It does not decide anything about AI BEHAVIOUR: a computer side's seat holds a
//! [`super::ai_turn::AiSide`] and hands it the world once per frame, which is exactly what
//! `sub_557040` does with the tree root. [`super::turn`] keeps [`super::turn::Side`] and
//! [`super::turn::mp_restore`]; this ring calls them through the scene's own listener.

use super::ai_turn::{AiSide, AiWorld};

/// The original's own container size -- seven slots for side players.
pub const SLOTS: usize = 7;

/// The container's own sentinel value for `current`: "no turn has begun yet".
pub const NO_TURN: usize = 7;

/// Side code of the player's own side (`sub_557150`'s literal `4`).
pub const PLAYER_SIDE_CODE: i32 = 4;

/// One seat of the ring: anything that can be ticked once per frame and report a finished turn.
pub trait SidePlayer: std::fmt::Debug {
    /// The faction code this player takes its turn under: `4` player, `2` enemy, `8` civilians.
    fn side_code(&self) -> i32;

    /// One frame of this player. `done` is `None` for a side that is not the current one, and
    /// `Some(flag)` for the current one; writing `true` into it means "my side has finished".
    ///
    /// `world` is what a computer side thinks WITH -- in the original the behaviour tree reaches
    /// the world through global singletons, and this port passes it in instead. A human side
    /// ignores it.
    fn tick(&mut self, world: &mut dyn AiWorld, done: Option<&mut bool>);

    /// This side's turn just began. The port's own seam, for a player that keeps per-turn state
    /// ([`ComputerPlayer`] resets who has played out); the original's own tree keeps its nodes
    /// across turns the same way.
    fn begin_turn(&mut self) {}

    /// How far through its turn this side is, `0.0..=1.0` -- `sub_557040`'s own quotient, which
    /// the original's progress bar (`HMForm`) divides by the tree's weight. `1.0` for a side that
    /// has nothing to think about.
    fn progress(&self) -> f32 {
        1.0
    }

    /// The user interface's own "end turn" command reaching this side's player.
    ///
    /// This is the port's own seam, NOT a recovered vtable slot: the original's `HumanPlayer` is
    /// wired to the bottom panel's end-turn button, and nothing in the recon corpus says through
    /// which call. The default is to ignore the command -- only a human-driven side has a button.
    fn end_turn(&mut self) {}

    /// ⭐ **`R4a2b`: тело с этим номером уничтожено — забыть о нём всё.**
    ///
    /// `[ДИЗ 0x51F5C2..0x51F5CD]` удаление из реестра обнуляет слот и зовёт удаляющий деструктор,
    /// а `[ДИЗ 0x516EB7..0x516ECC]` отдаёт освободившийся номер следующему созданному телу. У
    /// движка забывать нечего — там лист дерева держит саму сущность; у порта место в дереве
    /// адресуется НОМЕРОМ, и без этой двери новый жилец слота получал бы чужой лист.
    ///
    /// Умолчание — ничего не делать: человеческая сторона состояния по телам не держит вовсе.
    fn forget_body(&mut self, _body: usize) {}

    /// ⭐ `R4a2b` test seam: номера тел, за которыми эта сторона ещё держит лист дерева. Пусто у
    /// человеческой стороны — ей помнить нечего.
    fn bodies_with_nodes(&self) -> Vec<usize> {
        Vec::new()
    }
}

/// The side a person plays: it finishes its turn only when the interface asks it to.
///
/// The original's `HumanPlayer` (vtable `0x693164`). What is reproduced here is only the tick
/// contract -- a human side is never "done" on its own -- and not that class's own state.
#[derive(Debug)]
pub struct HumanPlayer {
    side: i32,
    end_turn_requested: bool,
}

impl HumanPlayer {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            end_turn_requested: false,
        }
    }
}

impl SidePlayer for HumanPlayer {
    fn side_code(&self) -> i32 {
        self.side
    }

    /// Reports finished exactly once per [`SidePlayer::end_turn`], and consumes the request so a
    /// later turn of this same side does not end on the previous turn's button press.
    fn tick(&mut self, _world: &mut dyn AiWorld, done: Option<&mut bool>) {
        if let Some(flag) = done {
            *flag = std::mem::take(&mut self.end_turn_requested);
        }
    }

    fn end_turn(&mut self) {
        self.end_turn_requested = true;
    }
}

/// A side driven by the computer -- the original's `ComputerPlayer` (vtable `0x693190`) and its two
/// concrete sides, `EnemyPlayer` (`0x6931E0`) and `CivilianPlayer` (`0x6931B0`).
///
/// M7.2: this now holds the behaviour tree. `sub_557040` makes a computer side's turn exactly one
/// tick of its tree root, and that is [`AiSide::tick`] here; the fraction it returns is the
/// progress-bar numerator ([`SidePlayer::progress`]).
///
/// The out-of-combat path is unchanged and still comes from the tree rather than from a shortcut:
/// recon note `0x59CCE0` has a leaf declare the turn played out and return `1.0` without thinking
/// at all when `sub_5C3800` says there is no combat, which [`super::ai_turn`] reproduces.
#[derive(Debug)]
pub struct ComputerPlayer {
    side: i32,
    ai: AiSide,
    progress: f32,
}

impl ComputerPlayer {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            ai: AiSide::new(side),
            progress: 1.0,
        }
    }

    /// The tree, for a log line or a test that wants to see which state a body's leaf is in.
    #[must_use]
    pub fn ai(&self) -> &AiSide {
        &self.ai
    }
}

impl SidePlayer for ComputerPlayer {
    fn side_code(&self) -> i32 {
        self.side
    }

    /// One tick of the tree root (`sub_557040`). A side that is not the current one is ticked with
    /// `None` and does NOT think -- the original ticks it too, but its tree is entered only for the
    /// side whose turn it is.
    fn tick(&mut self, world: &mut dyn AiWorld, done: Option<&mut bool>) {
        let Some(flag) = done else {
            return;
        };
        let ticked = self.ai.tick(world);
        // M7.6: one census line per turn, on the FIRST frame -- that is the frame every body is
        // still holding the turn, so the counts describe the whole side. A live run showed a side
        // of 21 firing twice and the log said nothing about the other 19.
        if self.progress < 0.0 {
            let census = ticked.census;
            eprintln!(
                "kdr ai: side {} turn: {} bodies asked, {} see a target, {} can fire now, \
                 {} unarmed, {} out of move points",
                self.side,
                census.asked,
                census.with_target,
                census.could_fire,
                census.unarmed,
                census.spent_points,
            );
        }
        self.progress = ticked.fraction;
        if ticked.exhausted {
            // M8.3: name the bodies that never finished. The budget's own message used to say "this
            // is a bug" without saying whose, which cost a live run's worth of guessing.
            let holding = self.ai.still_holding();
            eprintln!(
                "kdr ai: side {} hit the frame budget and gave up the turn -- this is a bug, not a \
                 rule. {} bodies still holding: {:?}",
                self.side,
                ticked.holding,
                holding
                    .iter()
                    .map(|(body, state)| format!("#{body}:{state:?}"))
                    .collect::<Vec<_>>(),
            );
        }
        *flag = ticked.done;
    }

    fn begin_turn(&mut self) {
        self.ai.begin_turn();
        // Negative marks "this turn has not been ticked yet", which is what makes the census line
        // above fire exactly once per turn.
        self.progress = -1.0;
    }

    fn progress(&self) -> f32 {
        self.progress.max(0.0)
    }

    fn forget_body(&mut self, body: usize) {
        self.ai.forget_body(body);
    }

    fn bodies_with_nodes(&self) -> Vec<usize> {
        self.ai.bodies_with_nodes()
    }
}

/// What one frame of the driver produced, in the order the original fires it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEvent {
    /// A side's turn just began.
    Started { side: i32 },
    /// A side's turn just ended.
    Ended { side: i32 },
    /// The `game_new_*_turn` script message the original sends on a side change.
    Message(&'static str),
}

#[derive(Debug)]
pub struct TurnRing {
    slots: [Option<Box<dyn SidePlayer>>; SLOTS],
    current: usize,
}

impl Default for TurnRing {
    fn default() -> Self {
        Self::new()
    }
}

impl TurnRing {
    /// An empty ring parked on the [`NO_TURN`] sentinel.
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            current: NO_TURN,
        }
    }

    /// Seat a player in `slot`. Panics if `slot >= SLOTS`.
    pub fn seat(&mut self, slot: usize, player: Box<dyn SidePlayer>) {
        self.slots[slot] = Some(player);
    }

    /// The slot whose turn it is, or [`NO_TURN`] before the first turn has begun.
    #[must_use]
    pub fn current(&self) -> usize {
        self.current
    }

    /// ⭐ KDR-147 P9 волна 2: чья очередь — единственное живое состояние кольца, которое
    /// уходит в сейв (кусок `logic_players`, проект `docs/superpowers/specs/2026-09-20-saves-design.md`
    /// §2.2: сидящие стороны пересобираются входом на уровень, `current` — нет). Шов восстановления
    /// [`crate::level::scene::GameScene::apply_loaded`]: значение из [`super::saves::SaveData`],
    /// `NO_TURN` включительно. Сами стороны не трогаются.
    #[doc(hidden)]
    pub fn restore_current(&mut self, current: usize) {
        self.current = current;
    }

    /// The side code seated in the current slot, or `None` before the first turn has begun.
    #[must_use]
    pub fn current_side_code(&self) -> Option<i32> {
        if self.current == NO_TURN {
            None
        } else {
            self.side_code_at(self.current)
        }
    }

    /// Pass the interface's "end turn" command to whoever is playing right now. Does nothing before
    /// the first turn has begun, and nothing at all for a side that ignores the command
    /// ([`SidePlayer::end_turn`]'s own default).
    pub fn end_turn_current(&mut self) {
        if self.current == NO_TURN {
            return;
        }
        if let Some(player) = self.slots[self.current].as_mut() {
            player.end_turn();
        }
    }

    /// ⭐ **`R4a2b`: номер слота реестра освободился — сказать об этом КАЖДОЙ стороне.**
    ///
    /// Всем семи, а не той, чьё тело ушло: [`SidePlayer::side_code`] у порта отвечает за сторону,
    /// а к какой стороне тело было приписано, здесь уже не спросить — тела нет. Зато дверь
    /// [`SidePlayer::forget_body`] у стороны, которая про этот номер ничего не знает, ничего и не
    /// делает, так что широкий обход дешевле и не может промахнуться. Единственный вызывающий —
    /// `GameScene::forget_body_number`.
    pub fn forget_body(&mut self, body: usize) {
        for player in self.slots.iter_mut().flatten() {
            player.forget_body(body);
        }
    }

    /// ⭐ `R4a2b`: за какие номера тел стороны ещё держат листья дерева — шов для проверки.
    ///
    /// Наружу иначе не видно ничего: [`ComputerPlayer::ai`] отдаёт дерево, но добраться до него
    /// через `dyn SidePlayer` нельзя, а именно унаследованный лист и есть то, что чинит `R4a2b`.
    #[must_use]
    pub fn bodies_with_ai_nodes(&self) -> Vec<usize> {
        let mut bodies: Vec<usize> = self
            .slots
            .iter()
            .flatten()
            .flat_map(|player| player.bodies_with_nodes())
            .collect();
        bodies.sort_unstable();
        bodies.dedup();
        bodies
    }

    /// The side code seated in `slot`, or `None` for an empty one. Every use below sits on the
    /// invariant that [`Self::current`] always indexes an OCCUPIED slot -- it is set only to `0`
    /// (behind the slot-0 gate) or to a slot the advance loop just found occupied -- but the
    /// invariant is carried in the type rather than asserted with `unwrap`.
    fn side_code_at(&self, slot: usize) -> Option<i32> {
        self.slots[slot].as_ref().map(|player| player.side_code())
    }

    /// The progress of the side whose turn it is -- [`SidePlayer::progress`]. `None` before the
    /// first turn has begun.
    #[must_use]
    pub fn current_progress(&self) -> Option<f32> {
        if self.current == NO_TURN {
            return None;
        }
        self.slots[self.current]
            .as_ref()
            .map(|player| player.progress())
    }

    /// One frame of the driver. Returns the events it produced, in order.
    #[must_use]
    pub fn frame(
        &mut self,
        world: &mut dyn AiWorld,
        out_of_combat_player_keeps_turn: bool,
    ) -> Vec<TurnEvent> {
        let mut events = Vec::new();

        // -- gate on slot 0: an empty one stops the whole driver, whatever the later slots hold
        let Some(slot_zero_side) = self.side_code_at(0) else {
            return events;
        };

        // -- sentinel branch: the first turn begins, and nothing is ticked on this frame
        if self.current == NO_TURN {
            self.current = 0;
            if let Some(player) = self.slots[0].as_mut() {
                player.begin_turn();
            }
            events.push(TurnEvent::Started {
                side: slot_zero_side,
            });
            return events;
        }

        // -- tick non-current slots with None
        for i in 0..SLOTS {
            if i != self.current {
                if let Some(player) = self.slots[i].as_mut() {
                    player.tick(world, None);
                }
            }
        }

        // -- tick the current slot with Some, and read back whether its side is finished
        let mut done = false;
        if let Some(player) = self.slots[self.current].as_mut() {
            player.tick(world, Some(&mut done));
        }

        if !done {
            return events;
        }

        // -- the current side's turn ended
        let Some(side) = self.side_code_at(self.current) else {
            return events;
        };
        events.push(TurnEvent::Ended { side });

        // -- out of combat the player keeps the turn: no advance, no message, but the "began"
        //    event below still fires for the very same side
        if !(out_of_combat_player_keeps_turn && side == PLAYER_SIDE_CODE) {
            // -- advance to the next occupied slot; always at least one step, so a lone player
            //    hands the turn back to itself
            for step in 1..=SLOTS {
                let candidate = (self.current + step) % SLOTS;
                if self.slots[candidate].is_some() {
                    self.current = candidate;
                    break;
                }
            }

            // -- the script message for the new side's code; any other code sends nothing at all
            match self.side_code_at(self.current) {
                Some(2) => events.push(TurnEvent::Message("game_new_enemy_turn")),
                Some(PLAYER_SIDE_CODE) => events.push(TurnEvent::Message("game_new_turn")),
                Some(8) => events.push(TurnEvent::Message("game_new_neutral_turn")),
                _ => {}
            }
        }

        if let Some(new_side) = self.side_code_at(self.current) {
            // The side about to play gets its per-turn state reset BEFORE the `Started` event goes
            // out, so a listener that reacts to the event (restoring movement points) cannot be
            // undone by a later reset.
            if let Some(player) = self.slots[self.current].as_mut() {
                player.begin_turn();
            }
            events.push(TurnEvent::Started { side: new_side });
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, Default, PartialEq, Eq)]
    struct Log {
        none_ticks: u32,
        some_ticks: u32,
    }

    #[derive(Debug)]
    struct Fake {
        side: i32,
        reports_done: bool,
        log: Rc<RefCell<Log>>,
    }

    /// The ring drives a WORLD it never looks at itself -- these tests are about the driver, so
    /// the world answers nothing and records nothing.
    #[derive(Debug, Default)]
    struct NoWorld;

    impl AiWorld for NoWorld {
        fn in_combat(&self) -> bool {
            false
        }
        fn side_bodies(&self, _side_code: i32) -> Vec<usize> {
            Vec::new()
        }
        fn sense(&self, _body: usize) -> super::super::ai_turn::Sensed {
            super::super::ai_turn::Sensed::default()
        }
        fn fire(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
        fn approach(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
        fn turn_toward(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
        fn sweep_turn(&mut self, _body: usize, _leg: u32) -> bool {
            false
        }
        fn flee(&mut self, _body: usize, _from: usize) -> bool {
            false
        }
        fn body_hex(&self, _body: usize) -> Option<usize> {
            None
        }
        fn patrol_draw(&mut self, _body: usize) -> Option<usize> {
            None
        }
        fn patrol_walk(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
    }

    impl SidePlayer for Fake {
        fn side_code(&self) -> i32 {
            self.side
        }
        fn tick(&mut self, _world: &mut dyn AiWorld, done: Option<&mut bool>) {
            match done {
                None => self.log.borrow_mut().none_ticks += 1,
                Some(flag) => {
                    self.log.borrow_mut().some_ticks += 1;
                    *flag = self.reports_done;
                }
            }
        }
    }

    fn fake(side: i32, reports_done: bool) -> (Box<dyn SidePlayer>, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        let player = Fake {
            side,
            reports_done,
            log: Rc::clone(&log),
        };
        (Box::new(player), log)
    }

    #[test]
    fn empty_ring() {
        let mut ring = TurnRing::new();
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), NO_TURN);
    }

    #[test]
    fn gate_on_slot_zero() {
        let (p1, log1) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(1, p1);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), NO_TURN);
        assert_eq!(log1.borrow().none_ticks, 0);
        assert_eq!(log1.borrow().some_ticks, 0);
    }

    #[test]
    fn sentinel_branch_starts_slot_zero() {
        let (p0, log0) = fake(4, false);
        let (p1, log1) = fake(2, false);
        let (p2, log2) = fake(8, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        ring.seat(2, p2);

        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![TurnEvent::Started { side: 4 }]);
        assert_eq!(ring.current(), 0);
        assert_eq!(log0.borrow().none_ticks, 0);
        assert_eq!(log0.borrow().some_ticks, 0);
        assert_eq!(log1.borrow().none_ticks, 0);
        assert_eq!(log1.borrow().some_ticks, 0);
        assert_eq!(log2.borrow().none_ticks, 0);
        assert_eq!(log2.borrow().some_ticks, 0);
    }

    #[test]
    fn non_current_tick_none_current_tick_some() {
        let (p0, log0) = fake(4, false);
        let (p1, log1) = fake(2, false);
        let (p2, log2) = fake(8, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        ring.seat(2, p2);

        // frame 1 -- sentinel branch
        let _ = ring.frame(&mut NoWorld, false);
        // frame 2 -- tick loop
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(log0.borrow().some_ticks, 1);
        assert_eq!(log0.borrow().none_ticks, 0);
        assert_eq!(log1.borrow().none_ticks, 1);
        assert_eq!(log1.borrow().some_ticks, 0);
        assert_eq!(log2.borrow().none_ticks, 1);
        assert_eq!(log2.borrow().some_ticks, 0);
    }

    #[test]
    fn not_done_no_events_no_move() {
        let (p0, _log0) = fake(4, false);
        let (p1, _log1) = fake(2, false);
        let (p2, _log2) = fake(8, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        ring.seat(2, p2);

        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn done_advances_and_skips_empty() {
        let (p0, _log0) = fake(4, true);
        let (p3, _log3) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(3, p3);

        // frame 1 -- sentinel
        let _ = ring.frame(&mut NoWorld, false);
        // frame 2 -- done triggers advance
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_enemy_turn"),
                TurnEvent::Started { side: 2 },
            ]
        );
        assert_eq!(ring.current(), 3);
    }

    #[test]
    fn message_matches_side_code() {
        // code 2
        {
            let (p0, _l0) = fake(4, true);
            let (p1, _l1) = fake(2, false);
            let mut ring = TurnRing::new();
            ring.seat(0, p0);
            ring.seat(1, p1);
            let _ = ring.frame(&mut NoWorld, false);
            let events = ring.frame(&mut NoWorld, false);
            assert_eq!(
                events,
                vec![
                    TurnEvent::Ended { side: 4 },
                    TurnEvent::Message("game_new_enemy_turn"),
                    TurnEvent::Started { side: 2 },
                ]
            );
        }
        // code 4
        {
            let (p0, _l0) = fake(4, true);
            let (p1, _l1) = fake(4, false);
            let mut ring = TurnRing::new();
            ring.seat(0, p0);
            ring.seat(1, p1);
            let _ = ring.frame(&mut NoWorld, false);
            let events = ring.frame(&mut NoWorld, false);
            assert_eq!(
                events,
                vec![
                    TurnEvent::Ended { side: 4 },
                    TurnEvent::Message("game_new_turn"),
                    TurnEvent::Started { side: 4 },
                ]
            );
        }
        // code 8
        {
            let (p0, _l0) = fake(4, true);
            let (p1, _l1) = fake(8, false);
            let mut ring = TurnRing::new();
            ring.seat(0, p0);
            ring.seat(1, p1);
            let _ = ring.frame(&mut NoWorld, false);
            let events = ring.frame(&mut NoWorld, false);
            assert_eq!(
                events,
                vec![
                    TurnEvent::Ended { side: 4 },
                    TurnEvent::Message("game_new_neutral_turn"),
                    TurnEvent::Started { side: 8 },
                ]
            );
        }
    }

    #[test]
    fn unknown_side_code_no_message() {
        let (p0, _l0) = fake(4, true);
        let (p1, _l1) = fake(1, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![TurnEvent::Ended { side: 4 }, TurnEvent::Started { side: 1 },]
        );
        assert!(!events.iter().any(|e| matches!(e, TurnEvent::Message(_))));
    }

    #[test]
    fn out_of_combat_player_keeps_turn() {
        let (p0, _l0) = fake(4, true);
        let (p1, _l1) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, true);
        assert_eq!(
            events,
            vec![TurnEvent::Ended { side: 4 }, TurnEvent::Started { side: 4 },]
        );
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn out_of_combat_enemy_passes_turn() {
        let (p0, _l0) = fake(2, true);
        let (p1, _l1) = fake(4, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, true);
        assert_eq!(ring.current(), 1);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
    }

    #[test]
    fn in_combat_player_passes_turn() {
        let (p0, _l0) = fake(4, true);
        let (p1, _l1) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 1);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_enemy_turn"),
                TurnEvent::Started { side: 2 },
            ]
        );
    }

    #[test]
    fn wraps_from_last_slot_to_zero() {
        let (p0, _l0) = fake(4, true);
        let (p6, _l6) = fake(2, true);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(6, p6);
        // frame 1 -- sentinel -> current = 0
        let _ = ring.frame(&mut NoWorld, false);
        // frame 2 -- slot 0 done -> current = 6
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 6);
        // frame 3 -- slot 6 done -> current = 0
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
    }

    #[test]
    fn human_player_holds_the_turn_until_the_interface_asks() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(HumanPlayer::new(4)));
        ring.seat(1, Box::new(ComputerPlayer::new(2)));
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);

        // -- a frame with no request at all: the human side does not end its own turn
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);

        ring.end_turn_current();
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_enemy_turn"),
                TurnEvent::Started { side: 2 },
            ]
        );
        assert_eq!(ring.current(), 1);
    }

    #[test]
    fn the_end_turn_request_is_consumed_not_sticky() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(HumanPlayer::new(4)));
        ring.seat(1, Box::new(ComputerPlayer::new(2)));
        let _ = ring.frame(&mut NoWorld, false);
        ring.end_turn_current();
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 1);

        // -- the computer side finishes in the very next frame and the turn comes back
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
        assert_eq!(ring.current(), 0);

        // -- and the human's turn does NOT end on the previous turn's button press
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn computer_player_finishes_in_one_frame() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(ComputerPlayer::new(2)));
        ring.seat(1, Box::new(HumanPlayer::new(4)));
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
        assert_eq!(ring.current(), 1);
    }

    #[test]
    fn end_turn_before_the_first_turn_is_ignored() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(HumanPlayer::new(4)));
        assert_eq!(ring.current_side_code(), None);
        ring.end_turn_current();
        // -- the sentinel frame starts slot 0 and ticks nobody, so the ignored request cannot
        //    surface here either
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![TurnEvent::Started { side: 4 }]);
        assert_eq!(ring.current_side_code(), Some(4));
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn single_player_returns_to_self() {
        let (p0, _l0) = fake(4, true);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        // frame 1 -- sentinel
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        // frame 2 -- done -> advance wraps to 0
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
    }
}
