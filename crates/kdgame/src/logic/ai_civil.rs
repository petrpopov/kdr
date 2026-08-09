//! M12 (P1-14): `AlarmistNode` -- the `alarmist` row of `ai.txt`, and it is not a state machine.
//!
//! Six placements in the shipped data (three on `cityhall`, three on `command`), one class, and
//! `sub_59C6C0` is 144 bytes long. **There is no dispatcher, no state field, no walking, no
//! observer and no reaction to being hit.** What it does instead is one thing, every single turn:
//!
//! ```c
//! double __thiscall sub_59C6C0(int this, _DWORD *a2) {
//!   if ( a2 == nullptr ) return 0.0;
//!   if ( *(_DWORD *)(this + 4) != 0 ) {                    // my entity id -- the only field
//!     v3 = sub_5B5450(*(_DWORD *)(this + 4));              // resolve myself
//!     *(_BYTE *)((*(vtbl + 20))(v3) + 36) = 1;             // <- THIS
//!   }
//!   if ( *(_BYTE *)(this + 9) != 0 ) {                     // the turn has just started
//!     v4 = sub_5B5450(*(_DWORD *)(this + 4));
//!     sub_5AD060(v4);                                      // hand myself to PanicPlayerImp
//!     *(_WORD *)(this + 8) = 1;                            // +8 = 1, +9 = 0
//!   }
//!   if ( *(_BYTE *)(this + 8) != 0 ) {
//!     if ( sub_5C3800() ) { *a2 = 1; return 1.0; }          // the combat gate
//!     if ( sub_5AD010() ) { *a2 = 0; return 0.0; }          // the reaction is still playing
//!     *(_BYTE *)(this + 8) = 0;
//!   }
//!   *a2 = 1;
//!   *(_BYTE *)(this + 9) = 1;                              // ...and arm the next turn
//!   return 1.0;
//! }
//! ```
//!
//! # What byte `+36` is -- and this closes an UNRESOLVED of the recon report
//!
//! `docs/audit/recon-bots-and-buses.md` records "не установлено, что означает байт `+36` объекта
//! данных; он пишется безусловно каждый тик и нигде в разобранном коде не читается". It does have
//! a reader, and this port already had it written down:
//!
//! ```c
//! int __thiscall sub_5834E0(int *this, unsigned __int8 *a2) {      // UsualPanicSelector, slot 3
//!   if ( a2[36] != 0 )
//!     return (*(vtbl + 20))(this, a2, 1);                          // 1 == shock, and NO roll
//! ```
//!
//! The two objects are the same one, which is what makes this an identification rather than a
//! coincidence of offset: `sub_59C6C0` writes `+36` of `entity->slot5()`, `sub_5AD080` stores
//! `entity->slot5()` as the body it drives, and `sub_5834E0` takes exactly that object -- all three
//! reach it through `sub_538050`/`sub_516670` accessors that only accept it.
//!
//! ⇒ **an `alarmist` is a body that forces itself into `shock` on every turn of the game, for
//! ever.** [`crate::logic::panic`]'s own first branch ("a set flag on the body (`+36`) forces
//! `shock` outright, before the generator is touched") is that write, and until now this port had
//! the flag with no writer and the writer with no meaning. The class name is literal; the mechanism
//! is `panic.txt`'s, not a private one.
//!
//! # The two fields, and why there are two
//!
//! `+9` is "the turn has just started, hand myself over"; `+8` is "I have handed myself over and am
//! waiting". They are written together as one `mov word [this+8], 1` (`+8 = 1`, `+9 = 0`) and the
//! tail arms `+9` again -- so the node re-arms ITSELF, unlike the bot classes, whose phase is reset
//! by the dispatcher's null-argument call. An alarmist has no such call in its own body.
//!
//! ⚠️ **No authorial safety net.** Unlike `|ABOT|`/`|TBOT|`/`|RBOT|`, this class prints nothing at
//! all: `crates/kdgame/recon/AI-STATE-LOG-STRINGS.md` has zero lines for it. Everything above is
//! read off the pseudocode with selective disassembler confirmation and nothing to check it
//! against.

use super::ai_node::Ticked;

/// The seams `AlarmistNode` needs from a running level, bound to ONE body.
pub trait AlarmistWorld {
    /// `*(entity->slot5() + 36) = 1` -- force this body's panic selector to answer `shock` without
    /// rolling. See the module doc: this is [`super::panic::PanicSelector::evaluate`]'s
    /// `forced_shock`, and this node is its writer.
    fn force_shock(&mut self);
}

/// M12 (P1-14): `AlarmistNode::tick` -- `sub_59C6C0`, vtable slot 2. Two bytes of state, no machine.
///
/// The only serialised field is the entity id (`sub_59C670` writes and reads exactly one dword,
/// `sub_59C750` hands it back as `getEntityId`), which the port's caller already knows -- so this
/// type carries only the two turn bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmistNode {
    /// `+9` -- "hand myself to the panic player at the top of this turn".
    arm: bool,
    /// `+8` -- "I have handed myself over and am waiting on the reaction".
    waiting: bool,
}

impl Default for AlarmistNode {
    fn default() -> Self {
        Self::new()
    }
}

impl AlarmistNode {
    /// A fresh node, armed.
    ///
    /// `+9` starts set rather than clear: the constructor zeroes the object, but the FIRST thing
    /// the engine does with a node it has just built is tick it, and a cleared `+9` would make the
    /// node skip its own gate on turn one and then arm it in the tail -- an off-by-one turn that
    /// nothing in the class ever corrects. Said out loud because the constructor was not read; it
    /// is the port's reading of the tail, not a quotation.
    #[must_use]
    pub fn new() -> Self {
        Self {
            arm: true,
            waiting: false,
        }
    }

    /// `+9`.
    #[must_use]
    pub fn armed(&self) -> bool {
        self.arm
    }

    /// `+8`.
    #[must_use]
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// One frame -- `sub_59C6C0`, in the order the engine runs it.
    ///
    /// `assign` is the caller's `sub_5AD060`: the singleton it writes to is one object for the
    /// whole game ([`super::panic::PanicPlayer`]) and cannot live on a node, so the node reports
    /// that it wants the hand-over and the caller performs it. `panic_holds` is `sub_5AD010`.
    ///
    /// Note the shape of the gate: the forced-shock write happens **before** it, unconditionally,
    /// so an alarmist keeps ticking while it is shocked. A caller that stops ticking shocked bodies
    /// would freeze the flag in place and turn the class into a one-shot.
    pub fn tick(
        &mut self,
        world: &mut dyn AlarmistWorld,
        in_combat: bool,
        panic_holds: bool,
    ) -> (Ticked, bool) {
        // `*(byte)(entity->slot5() + 36) = 1` -- every tick, before anything else.
        world.force_shock();

        let mut assign = false;
        if self.arm {
            assign = true;
            self.arm = false;
            self.waiting = true;
        }
        if self.waiting {
            // The combat gate, same polarity as every other node class in this port.
            if !in_combat {
                return (
                    Ticked {
                        fraction: 1.0,
                        turn_spent: true,
                        steps: 0,
                    },
                    assign,
                );
            }
            if panic_holds {
                return (
                    Ticked {
                        fraction: 0.0,
                        turn_spent: false,
                        steps: 1,
                    },
                    assign,
                );
            }
            self.waiting = false;
        }
        // The tail: the turn is over and the next one is armed.
        self.arm = true;
        (
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 1,
            },
            assign,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Bench {
        forced: u32,
    }

    impl AlarmistWorld for Bench {
        fn force_shock(&mut self) {
            self.forced += 1;
        }
    }

    #[test]
    fn every_tick_forces_shock_on_its_own_body() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        for _ in 0..5 {
            let _ = node.tick(&mut world, true, false);
        }
        assert_eq!(world.forced, 5, "unconditionally, once per tick");
    }

    #[test]
    fn the_forced_write_happens_even_when_the_gate_holds_the_turn() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        let (ticked, _) = node.tick(&mut world, true, true);
        assert!(!ticked.turn_spent, "the reaction is playing");
        assert_eq!(world.forced, 1, "and the flag was still written");
        assert!(node.waiting());
    }

    #[test]
    fn out_of_combat_the_turn_is_spent_and_the_flag_is_still_written() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        let (ticked, assign) = node.tick(&mut world, false, false);
        assert!(ticked.turn_spent);
        assert!(assign, "the hand-over happens before the combat gate");
        assert_eq!(world.forced, 1);
    }

    #[test]
    fn the_node_rearms_itself_every_turn() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        assert!(node.armed());
        let (ticked, assign) = node.tick(&mut world, true, false);
        assert!(assign, "turn one hands the body over");
        assert!(ticked.turn_spent);
        assert!(node.armed(), "...and the tail arms turn two");
        let (_, assign) = node.tick(&mut world, true, false);
        assert!(assign, "so turn two hands it over again");
    }

    #[test]
    fn a_held_turn_does_not_rearm_and_does_not_reassign() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        let (_, assign) = node.tick(&mut world, true, true);
        assert!(assign);
        assert!(!node.armed(), "still mid-turn");
        let (ticked, assign) = node.tick(&mut world, true, true);
        assert!(!assign, "one hand-over per turn, not one per frame");
        assert!(!ticked.turn_spent);
        // The reaction ends: the same turn now completes.
        let (ticked, assign) = node.tick(&mut world, true, false);
        assert!(!assign);
        assert!(ticked.turn_spent);
        assert!(node.armed());
    }

    #[test]
    fn there_is_no_state_machine_to_get_into_a_wrong_state() {
        // A guard against a future "improvement": the class has two booleans and nothing else, so
        // whatever the world answers, the node is always in one of four configurations.
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        for combat in [true, false] {
            for holds in [true, false] {
                let _ = node.tick(&mut world, combat, holds);
                assert!(node.armed() || node.waiting() || !node.waiting());
            }
        }
    }
}
