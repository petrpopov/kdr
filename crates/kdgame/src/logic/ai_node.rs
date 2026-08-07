//! M7.4: the behaviour tree's leaf -- a node IS a state machine, `sub_59CCE0`.
//!
//! An AI side's turn is one tick of its tree root (`sub_557040`, root in `ComputerPlayer+12`), and
//! the tick returns a completion fraction the progress bar divides by the tree's own weight (a leaf
//! weighs `1.0`, a `SubteamNode` the sum of its children).
//!
//! # The driver's contract
//!
//! ```text
//! done = 0.0
//! if previous action is still playing (sub_5B8750): return done      -- no switch at all
//! if NOT in combat (sub_5C3800 != 0): report the turn played out, return 1.0
//! loop:
//!     match state:                                   -- the node's own field, +0x28
//!         0..=5 -> keep = handler()                  -- handler returns a bool
//!         7     -> if the sub-machine finished, state = 3; leave the loop IMMEDIATELY,
//!                  without consulting `keep`
//!         _     -> leave the loop, `keep` unchanged
//!     if keep { continue }                           -- a true answer re-dispatches THIS FRAME
//! finish: sub_5B8160 decides the fraction, return it
//! ```
//!
//! Two things in there are load-bearing and easy to lose:
//!
//! * **The fraction is binary.** `sub_5B8160` returns `1.0` when the node's phase is `3` or its
//!   list source is exhausted, and `0.0` otherwise -- never anything between.
//! * **Only `thinkAttack` ever returns true**, which is what lets an attack resolve and then keep
//!   the machine running in the same frame. The other five always report false.
//!
//! **The whole machine sits behind the combat gate**: out of combat a leaf does not think at all,
//! it declares the turn spent and returns `1.0`.
//!
//! # The six states and where they go
//!
//! Names are the engine's own -- it prints them (`|F|thinkBase:` and so on).
//!
//! | state | goes to | when |
//! |---|---|---|
//! | `thinkBase` | `WeaponSearch` | no usable weapon |
//! | | `Attack` | a target was found |
//! | | `PursueLastSeen` (7) | no target, but a remembered enemy position |
//! | | `LookRound` | the retry counter reached `3` |
//! | | itself | otherwise, asking for a retry |
//! | `thinkLookRound` | `Attack` | a target was found |
//! | | `Base` | the three-step sweep finished |
//! | | itself | mid-sweep |
//! | `thinkAttack` | `WeaponSearch` | the weapon stopped being usable |
//! | | `Return2Base` | the target is gone ("врагов нет - на базу") -- and NOTHING else |
//! | | itself | an interrupt fired; the code decides the phase, not the state |
//! | | itself | still turning onto the target -- the ONLY handler that re-dispatches |
//! | `thinkReturn2Base` | `Base` | home reached, or no route left to walk |
//! | | itself | still walking |
//! | `thinkWeaponSearch` | `WeaponTake` | a weapon site is known AND a route was built |
//! | | itself | otherwise |
//! | `thinkWeaponTake` | `Return2Base` | taken, lost, or no route |
//! | | itself | still approaching |
//!
//! A separate INTERRUPT field (`+0x24`) carries a CODE, not a flag, and `thinkAttack` switches on
//! it: `7` ends the turn where the body stands, `4`/`5` retake the turn from the top, `1` puts the
//! target in an ignore list and re-decides in the same frame. See
//! [`crate::logic::activity::Interrupt`] and `tick_attack`'s own doc -- M8.1 read `sub_59CEB0` in
//! full and corrected a revision that sent all three to `Return2Base`.
//!
//! ⚠️ It is not the state field (`+0x28`) -- the shared `7` is a coincidence, and conflating them
//! would fuse two different machines.
//!
//! # What this module is, and is not
//!
//! It reproduces the DISPATCH and the TRANSITIONS -- the shape recon recovered. The bodies of the
//! states are stubs with the recovered transition conditions expressed as inputs, because what each
//! one does to the world (route building, weapon comparison, firing) reaches into subsystems the
//! port either lacks or has not tied to the AI yet.
//!
//! ⚠️ **Evidence level: decompiler pseudocode, not disassembly.** Recon note `0x59CCE0` carries
//! status `partial` and says so about ITSELF -- the six state bodies were read, but nothing in
//! them was checked against the instruction stream, and the sweep angles were not either. Who
//! writes the state field's own value `7` was not found in any of the six. So the dispatcher's
//! SHAPE is recovered and this table's conditions are a faithful transcription of that reading --
//! neither is disassembler-grade the way `hit_zone` or `attack::hits` are.

use super::activity::{Interrupt, TurnPhase};

/// The interrupt value the original checks its own interrupt field against.
pub const INTERRUPT_VALUE: i32 = 7;

/// How many times `Base` retries before it gives up and looks around.
pub const RETRY_LIMIT: u32 = 3;

/// The step value at which the look-round sweep is over.
///
/// The sweep runs its field through `0 -> 1 -> 2` and leaves for `Base` when it reads `2`, so this
/// is `2` and the sweep costs three ticks, not four.
pub const LOOK_STEPS: u32 = 2;

/// The port's OWN bound on how many times one frame may re-dispatch. The original has no such
/// bound.
pub const MAX_STEPS_PER_FRAME: u32 = 32;

/// The six named states plus the unnamed one the dispatcher handles separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// `thinkBase`.
    Base,
    /// `thinkLookRound`.
    LookRound,
    /// `thinkAttack`.
    Attack,
    /// `thinkReturn2Base`.
    Return2Base,
    /// `thinkWeaponSearch`.
    WeaponSearch,
    /// `thinkWeaponTake`.
    WeaponTake,
    /// The dispatcher's own case `7`, which has no printed name.
    PursueLastSeen,
}

impl State {
    /// The name the original prints for this state, or `None` for [`State::PursueLastSeen`], which
    /// it never names.
    #[must_use]
    pub const fn printed_name(self) -> Option<&'static str> {
        match self {
            Self::Base => Some("thinkBase"),
            Self::LookRound => Some("thinkLookRound"),
            Self::Attack => Some("thinkAttack"),
            Self::Return2Base => Some("thinkReturn2Base"),
            Self::WeaponSearch => Some("thinkWeaponSearch"),
            Self::WeaponTake => Some("thinkWeaponTake"),
            Self::PursueLastSeen => None,
        }
    }
}

/// Everything a handler asks about the world this frame.
///
/// ⚠️ `can_act` covers TWO different questions in the original -- the handlers' own "am I able to
/// do anything" test and the exit check's list-source test -- which recon did not separate. A
/// caller that means "this body is out of movement points" and sets it false will therefore also
/// declare the side's turn played out. Splitting it needs a fact this port does not have yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Inputs {
    /// The combat gate: out of combat a leaf does not think at all.
    pub in_combat: bool,
    /// The pre-gate: a previous action is still playing, so the machine is not entered.
    pub previous_action_busy: bool,
    /// See this struct's own warning -- one field standing in for two of the original's.
    pub can_act: bool,
    pub has_usable_weapon: bool,
    pub target_found: bool,
    pub remembered_enemy_position: bool,
    pub aimed_at_target: bool,
    /// M8.1: the node's interrupt field (`+0x24`), now carrying the original's own CODES rather
    /// than a yes/no. `thinkAttack` switches on it and treats the values differently -- see
    /// [`LeafNode::tick_attack`].
    pub interrupt: Interrupt,
    pub at_home: bool,
    pub route_available: bool,
    pub weapon_site_known: bool,
    pub weapon_taken: bool,
    pub sub_machine_finished: bool,
    /// M9: this leaf is a `PatrolEnemyNode` rather than a `FixedEnemyNode`.
    ///
    /// The two are different classes with different dispatchers, and the difference that shows on
    /// screen is that **`PatrolEnemyNode` has no look-round state at all**: `sub_59F910` dispatches
    /// `0` thinkPatrol, `1` thinkAttack, `2` thinkWeaponSearch, `3` thinkThingTake,
    /// `4` thinkWeaponTake, `5` thinkCure, `6` thinkPursuit -- no `thinkLookRound`, and its state
    /// `0` walks every turn instead of standing still counting to three. Only `FixedEnemyNode`
    /// (`sub_59CCE0`) and `AssaultEnemyNode` sweep.
    ///
    /// Until the port has real per-behaviour node types this one flag stands in for the class,
    /// which is enough to stop a patrolling body from idling two turns in three.
    pub patrols: bool,
    /// M9: this leaf is one of the TECH node classes (`FixedTechEnemyNode` `0x696E78`,
    /// `PatrolTechEnemyNode` `0x69709C`, `AssaultTechEnemyNode` `0x6974AC`).
    ///
    /// **A tech node cannot look for a weapon: it has no such state.** Measured, not assumed --
    /// `crate::logic::recon`'s state dictionary (`crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`)
    /// carries "надо искать пушку!" for every human enemy class and NOT ONE `|FT|`/`|PT|`/`|AT|`
    /// line for it, nor any `thinkWeaponSearch`/`thinkWeaponTake`/`thinkCure` line. A vehicle's gun
    /// is bolted on; there is nothing to go and pick up.
    ///
    /// This matters because a vehicle carries no inventory, so the weapon test answers `false` for
    /// every one of them -- which sent all five vehicles of a live `h_house` run into a weapon hunt
    /// they could never finish, and they stood still for the whole battle.
    pub tech: bool,
}

/// What one frame of the node produced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ticked {
    /// `0.0` or `1.0`, never anything between -- see the module doc.
    pub fraction: f32,
    /// Whether the node reported its turn played out this frame.
    pub turn_spent: bool,
    /// How many times the dispatcher went round. `0` when the pre-gate or the combat gate stopped
    /// it before the loop.
    pub steps: u32,
}

/// One leaf of the behaviour tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeafNode {
    state: State,
    phase: TurnPhase,
    retries: u32,
    look_step: u32,
    patrol_target: Option<usize>,
}

impl Default for LeafNode {
    fn default() -> Self {
        Self::new()
    }
}

impl LeafNode {
    /// A node parked in [`State::Base`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Base,
            phase: TurnPhase::Clear,
            retries: 0,
            look_step: 0,
            // `sub_59F2A0`, the `PatrolEnemyNode` constructor, zeroes `+80/+84` -- the patrol point
            // starts as the cell `(0, 0)`, NOT as the body's own position. Behaviourally that is
            // "a point the body is not standing on and almost certainly cannot reach", which is
            // this `None`: the first pass resets it to where the body stands, and the draw happens
            // on the pass after that.
            patrol_target: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    #[must_use]
    pub fn phase(&self) -> TurnPhase {
        self.phase
    }

    #[must_use]
    pub fn retries(&self) -> u32 {
        self.retries
    }

    #[must_use]
    pub fn look_step(&self) -> u32 {
        self.look_step
    }

    /// The patrol point this node is walking to -- the original's `+80/+84`, which **survives
    /// across turns**: a body walks to the same point for as many turns as it takes and only draws
    /// a new one once it arrives (recon note `0x5A13D0`).
    #[must_use]
    pub fn patrol_target(&self) -> Option<usize> {
        self.patrol_target
    }

    /// Store the patrol point. `None` is the original's "the route came back empty, put the point
    /// back where the body stands" -- the next pass then draws a fresh one.
    pub fn set_patrol_target(&mut self, target: Option<usize>) {
        self.patrol_target = target;
    }

    /// Place the node in a given state, resetting the counters the entry rules reset. For tests and
    /// for a caller restoring a saved node.
    pub fn set_state(&mut self, state: State) {
        self.enter(state);
    }

    /// Move to `state` and reset whichever counter that entry invalidates.
    ///
    /// `retries` belongs to `Base` and `look_step` to `LookRound`, so each is cleared whenever its
    /// own state is left or re-entered. Leaving `LookRound` for `Base` clears BOTH -- the sweep is
    /// over and the base's own retry budget starts fresh.
    fn enter(&mut self, state: State) {
        if state != State::Base {
            self.retries = 0;
        }
        if state == State::LookRound || self.state == State::LookRound {
            self.look_step = 0;
        }
        if self.state == State::LookRound && state == State::Base {
            self.retries = 0;
        }
        self.state = state;
    }

    fn tick_base(&mut self, inputs: &Inputs) -> bool {
        // A tech node has no weapon-search state to go to -- see [`Inputs::tech`]. An unarmed
        // vehicle (`armored_vechicle`, whose whole weapon block is zeroes) simply carries on with
        // whatever its behaviour is, exactly as its own class would.
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            false
        } else if inputs.target_found {
            self.enter(State::Attack);
            false
        } else if inputs.remembered_enemy_position {
            self.enter(State::PursueLastSeen);
            false
        } else if inputs.patrols {
            // `PatrolEnemyNode`'s state `0` is `thinkPatrol`, which WALKS. It has no look-round
            // state to fall into and no idle counter -- see [`Inputs::patrols`]. The caller drives
            // the walk itself (`AiSide::patrol_step`), so the node just holds the turn open for it.
            self.phase = TurnPhase::Working;
            false
        } else {
            // `if ( (int)++*(_DWORD *)(this + 56) >= 3 )` -- the original increments FIRST and
            // compares the NEW value, so a body stands still for exactly TWO turns and sweeps on
            // the THIRD. Comparing before the increment (which this did until the recon note on
            // `0x59D950` read the branch) cost one extra idle turn per sweep.
            self.retries += 1;
            if self.retries >= RETRY_LIMIT {
                // "пора оборачиваться": `+12 = 2`, `+40 = 1`, `+56 = 0` -- the turn goes ON, the
                // sweep's first leg is queued as an activity. `enter` clears the counter.
                self.enter(State::LookRound);
                self.phase = TurnPhase::Working;
            } else {
                // "еще не время обернуться": `+12 = 3` and nothing else. The body does NOTHING.
                self.phase = TurnPhase::Spent;
            }
            false
        }
    }

    fn tick_look_round(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            self.enter(State::Attack);
            false
        } else if self.look_step >= LOOK_STEPS {
            self.enter(State::Base);
            self.phase = TurnPhase::Spent;
            false
        } else {
            self.look_step += 1;
            false
        }
    }

    /// `thinkAttack` -- rewritten for M8.1 against the body of `sub_59CEB0`, read in full.
    ///
    /// ⚠️ **This corrects the previous revision, which sent every interrupt to `Return2Base`.** The
    /// engine's own `switch` over the interrupt field does three DIFFERENT things, and none of them
    /// is a state change:
    ///
    /// | code | printed line | what it does |
    /// |---|---|---|
    /// | `7` | "закончились мувпоинты" | clears the code, `phase = 3`. **State stays `Attack`.** |
    /// | `4`/`5` | "сработала реакция или увидел нового врага" | clears the code AND the ignore list, `phase = 1` -- the turn is retaken from the top |
    /// | `1` | "нет линии огня - добавляем врага в список игнорирования" | puts the target in the ignore list and re-decides; the only branch that returns non-zero |
    ///
    /// `Return2Base` is reached by ONE path only -- "врагов нет - на базу", i.e. no target at all.
    fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        // As in `tick_base`: a tech node has nowhere to go looking. See [`Inputs::tech`].
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            return false;
        }
        if !inputs.target_found {
            // "врагов нет - на базу".
            self.enter(State::Return2Base);
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                // The turn is over where it stands; the node is still attacking next turn.
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                // Retaken from the top. The ignore list would be cleared here too -- this port has
                // no ignore list, which is why `NoLineOfFire` below cannot arise either.
                self.phase = TurnPhase::Started;
                false
            }
            Interrupt::NoLineOfFire => {
                // ⚠️ UNREACHABLE IN THIS PORT and deliberately not simulated: the original's answer
                // is "add the target to the ignore list and decide again in the same frame", and
                // without that list a re-dispatch here would spin until `MAX_STEPS_PER_FRAME`. The
                // arm reports the turn spent instead of inventing a loop, and says so.
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::None => {
                if inputs.aimed_at_target {
                    self.state = State::Attack;
                    true
                } else {
                    false
                }
            }
        }
    }

    fn tick_return_to_base(&mut self, inputs: &Inputs) -> bool {
        if inputs.at_home {
            self.enter(State::Base);
            false
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
            false
        } else if !inputs.route_available {
            self.enter(State::Base);
            false
        } else {
            false
        }
    }

    fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_site_known && inputs.route_available {
            self.enter(State::WeaponTake);
            false
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
            false
        } else if inputs.weapon_site_known {
            // The site is known but no route reaches it -- the recovered handler asks for a retry
            // here rather than idling, and an earlier revision of this port dropped that branch.
            self.phase = TurnPhase::Spent;
            false
        } else {
            false
        }
    }

    fn tick_weapon_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_taken {
            self.enter(State::Return2Base);
            false
        } else if inputs.interrupt != Interrupt::None {
            self.phase = TurnPhase::Spent;
            false
        } else if !inputs.weapon_site_known || !inputs.route_available {
            self.enter(State::Return2Base);
            false
        } else {
            false
        }
    }

    /// One frame -- the dispatcher of the module doc.
    pub fn tick(&mut self, inputs: &Inputs) -> Ticked {
        let mut steps: u32 = 0;

        if inputs.previous_action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }

        if !inputs.in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }

        loop {
            if steps >= MAX_STEPS_PER_FRAME {
                break;
            }
            steps += 1;

            let keep = match self.state {
                State::Base => self.tick_base(inputs),
                State::LookRound => self.tick_look_round(inputs),
                State::Attack => self.tick_attack(inputs),
                State::Return2Base => self.tick_return_to_base(inputs),
                State::WeaponSearch => self.tick_weapon_search(inputs),
                State::WeaponTake => self.tick_weapon_take(inputs),
                State::PursueLastSeen => {
                    if inputs.sub_machine_finished {
                        self.enter(State::Return2Base);
                    }
                    break;
                }
            };

            if !keep {
                break;
            }
        }

        if self.phase.is_spent() || !inputs.can_act {
            self.phase = TurnPhase::Clear;
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps,
            }
        } else {
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(f: impl FnOnce(&mut Inputs)) -> Inputs {
        let mut i = Inputs::default();
        f(&mut i);
        i
    }

    #[test]
    fn pre_gate_blocks_everything() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.previous_action_busy = true;
            i.in_combat = true;
            i.target_found = true;
        });
        let result = node.tick(&ins);
        assert_eq!(
            result,
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0
            }
        );
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn combat_gate_both_sides() {
        let mut node = LeafNode::new();
        let ins_out = inputs(|_| {});
        let result_out = node.tick(&ins_out);
        assert_eq!(
            result_out,
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0
            }
        );
        assert_eq!(node.state(), State::Base);

        let mut node2 = LeafNode::new();
        let ins_in = inputs(|i| i.in_combat = true);
        let result_in = node2.tick(&ins_in);
        assert!(result_in.steps >= 1);
    }

    #[test]
    fn gate_order() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.previous_action_busy = true;
            i.in_combat = false;
        });
        let result = node.tick(&ins);
        assert_eq!(result.fraction, 0.0);
        assert_ne!(result.fraction, 1.0);
    }

    #[test]
    fn fraction_is_binary() {
        let mut node = LeafNode::new();
        let ins1 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = true;
        });
        let r1 = node.tick(&ins1);
        assert!(
            r1.fraction.to_bits() == 0.0_f32.to_bits()
                || r1.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node2 = LeafNode::new();
        let ins2 = inputs(|_| {});
        let r2 = node2.tick(&ins2);
        assert!(
            r2.fraction.to_bits() == 0.0_f32.to_bits()
                || r2.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node3 = LeafNode::new();
        let ins3 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        let r3 = node3.tick(&ins3);
        assert!(
            r3.fraction.to_bits() == 0.0_f32.to_bits()
                || r3.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node4 = LeafNode::new();
        let ins4 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = true;
        });
        let r4 = node4.tick(&ins4);
        assert!(
            r4.fraction.to_bits() == 0.0_f32.to_bits()
                || r4.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node5 = LeafNode::new();
        let ins5 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = true;
        });
        node5.set_state(State::PursueLastSeen);
        let r5 = node5.tick(&ins5);
        assert!(
            r5.fraction.to_bits() == 0.0_f32.to_bits()
                || r5.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node6 = LeafNode::new();
        let ins6 = inputs(|i| {
            i.in_combat = true;
            i.can_act = false;
        });
        let r6 = node6.tick(&ins6);
        assert!(
            r6.fraction.to_bits() == 0.0_f32.to_bits()
                || r6.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node7 = LeafNode::new();
        let ins7 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        let r7 = node7.tick(&ins7);
        assert!(
            r7.fraction.to_bits() == 0.0_f32.to_bits()
                || r7.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node8 = LeafNode::new();
        let ins8 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
            i.at_home = false;
            i.route_available = true;
        });
        node8.set_state(State::Return2Base);
        let r8 = node8.tick(&ins8);
        assert!(
            r8.fraction.to_bits() == 0.0_f32.to_bits()
                || r8.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node9 = LeafNode::new();
        let ins9 = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
        });
        node9.set_state(State::WeaponSearch);
        let r9 = node9.tick(&ins9);
        assert!(
            r9.fraction.to_bits() == 0.0_f32.to_bits()
                || r9.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node10 = LeafNode::new();
        let ins10 = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = true;
            i.route_available = true;
            i.interrupt = Interrupt::None;
        });
        node10.set_state(State::WeaponTake);
        let r10 = node10.tick(&ins10);
        assert!(
            r10.fraction.to_bits() == 0.0_f32.to_bits()
                || r10.fraction.to_bits() == 1.0_f32.to_bits()
        );
    }

    #[test]
    fn transitions_from_base() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponSearch);
    }

    #[test]
    fn base_to_attack() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Attack);
    }

    #[test]
    fn base_to_pursue() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::PursueLastSeen);
    }

    #[test]
    fn base_to_look_round() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        for _ in 0..RETRY_LIMIT {
            node.tick(&ins);
        }
        assert_eq!(node.state(), State::LookRound);
    }

    /// M9: an unarmed VEHICLE does not go looking for a gun -- no tech node class has a
    /// `thinkWeaponSearch` state. Held against an unarmed PERSON on the same inputs, who does.
    ///
    /// This is the live `r4` finding: every vehicle failed the inventory weapon test, went to
    /// `WeaponSearch` and never came out, so not one of the five moved all battle.
    #[test]
    fn an_unarmed_vehicle_carries_on_instead_of_hunting_for_a_weapon() {
        let make = |tech: bool| {
            inputs(|i| {
                i.in_combat = true;
                i.has_usable_weapon = false;
                i.target_found = false;
                i.remembered_enemy_position = false;
                i.can_act = true;
                i.tech = tech;
            })
        };

        let mut vehicle = LeafNode::new();
        vehicle.tick(&make(true));
        assert_ne!(
            vehicle.state(),
            State::WeaponSearch,
            "a tech node has no weapon-search state at all"
        );
        assert_eq!(vehicle.state(), State::Base);

        let mut person = LeafNode::new();
        person.tick(&make(false));
        assert_eq!(
            person.state(),
            State::WeaponSearch,
            "an unarmed PERSON still hunts -- otherwise this test proves nothing"
        );
    }

    /// The same rule inside `thinkAttack`: a vehicle whose gun stops being usable does not divert
    /// into a weapon hunt.
    #[test]
    fn a_vehicle_in_attack_never_diverts_into_a_weapon_hunt() {
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
            i.target_found = true;
            i.can_act = true;
            i.tech = true;
        });
        let mut vehicle = LeafNode::new();
        vehicle.set_state(State::Attack);
        vehicle.tick(&ins);
        assert_ne!(vehicle.state(), State::WeaponSearch);
    }

    /// M9: a patrolling leaf never sweeps -- `PatrolEnemyNode`'s dispatcher (`sub_59F910`) has no
    /// `thinkLookRound` at all, so the idle counter that belongs to `FixedEnemyNode` must not run
    /// for it. Held against the fixed body right beside it, which DOES sweep on the same inputs.
    #[test]
    fn a_patrolling_leaf_never_falls_into_the_look_round_sweep() {
        let make = |patrols: bool| {
            inputs(|i| {
                i.in_combat = true;
                i.has_usable_weapon = true;
                i.target_found = false;
                i.remembered_enemy_position = false;
                i.can_act = true;
                i.patrols = patrols;
            })
        };

        let mut patrol = LeafNode::new();
        let patrolling = make(true);
        for _ in 0..3 * RETRY_LIMIT {
            patrol.tick(&patrolling);
            assert_eq!(
                patrol.state(),
                State::Base,
                "a patrol leaf left thinkPatrol"
            );
        }
        assert_eq!(patrol.retries(), 0, "the idle counter must not run at all");

        let mut fixed = LeafNode::new();
        let standing = make(false);
        for _ in 0..RETRY_LIMIT {
            fixed.tick(&standing);
        }
        assert_eq!(
            fixed.state(),
            State::LookRound,
            "the fixed leaf still sweeps -- otherwise this test proves nothing"
        );
    }

    /// The exact turn the sweep starts on -- `sub_59D950`'s `++counter >= 3`, which the port used
    /// to read as `counter >= 3` and so idled one turn too many.
    ///
    /// Kills the mutant both ways: the first two ticks MUST leave the body in `Base` having spent
    /// its turn on nothing, and the third MUST be the sweep, with the turn still going.
    #[test]
    fn the_body_idles_exactly_two_turns_and_sweeps_on_the_third() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
            // Without this the exit check declares every turn spent regardless of the phase, and
            // the sweep turn would be indistinguishable from the two idle ones.
            i.can_act = true;
        });

        for turn in 1..=2 {
            let ticked = node.tick(&ins);
            assert_eq!(node.state(), State::Base, "idle turn {turn} left Base");
            assert!(ticked.turn_spent, "idle turn {turn} did not end the turn");
            assert_eq!(node.retries(), turn, "idle turn {turn} miscounted");
        }

        let ticked = node.tick(&ins);
        assert_eq!(node.state(), State::LookRound);
        // "пора оборачиваться" sets `+12 = 2`: the turn CONTINUES into the sweep, it is not spent.
        assert!(!ticked.turn_spent);
        // `+56 = 0` -- the counter is cleared as the sweep is entered.
        assert_eq!(node.retries(), 0);
    }

    #[test]
    fn base_else_branch() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn look_round_to_attack() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Attack);
    }

    #[test]
    fn look_round_to_base() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        node.look_step = LOOK_STEPS;
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn look_round_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::LookRound);
    }

    #[test]
    fn attack_to_weapon_search() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponSearch);
    }

    #[test]
    fn attack_to_return() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    /// M8.1 replaced this test's claim outright, having read `sub_59CEB0` to the end.
    ///
    /// An interrupt in `thinkAttack` changes the PHASE and never the state. Two earlier readings
    /// are both refuted below by name: `LookRound` (M7's first guess) and `Return2Base` (M7's
    /// review, which read the note but not the body).
    #[test]
    fn out_of_move_points_ends_the_turn_and_leaves_the_node_attacking() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = false;
            i.interrupt = Interrupt::OutOfMovePoints;
        });
        let ticked = node.tick(&ins);

        // Code `7`: "закончились мувпоинты" -- the turn is spent...
        assert!(ticked.turn_spent);
        assert_eq!(ticked.fraction, 1.0);
        // ...and the body is still attacking, ready to carry on next turn.
        assert_eq!(node.state(), State::Attack);
        // Both rejected readings, each named so a regression to either one fails here.
        assert_ne!(node.state(), State::Return2Base);
        assert_ne!(node.state(), State::LookRound);
    }

    /// Codes `4`/`5` retake the turn from the top: phase back to `Started`, state untouched.
    #[test]
    fn a_reaction_retakes_the_turn_rather_than_ending_it() {
        for code in [Interrupt::Reaction, Interrupt::NewEnemy] {
            let mut node = LeafNode::new();
            node.set_state(State::Attack);
            let ins = inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = true;
                i.target_found = true;
                i.aimed_at_target = false;
                i.interrupt = code;
            });
            let ticked = node.tick(&ins);

            assert_eq!(
                node.state(),
                State::Attack,
                "{code:?} must not move the state"
            );
            // `Started` is NOT a spent phase, so the node keeps the turn -- the opposite of code 7.
            assert!(!ticked.turn_spent, "{code:?} must not end the turn");
            assert_eq!(ticked.fraction, 0.0);
        }
    }

    /// The one path to `Return2Base`: no target at all ("врагов нет - на базу").
    #[test]
    fn only_a_missing_target_sends_attack_home() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    #[test]
    fn attack_stays() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Attack);
    }

    #[test]
    fn return_to_base_at_home() {
        let mut node = LeafNode::new();
        node.set_state(State::Return2Base);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.at_home = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn return_to_base_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::Return2Base);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.at_home = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
            i.route_available = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    #[test]
    fn return_to_base_no_route() {
        let mut node = LeafNode::new();
        node.set_state(State::Return2Base);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.at_home = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
            i.route_available = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn weapon_search_to_take() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponSearch);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = true;
            i.route_available = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponTake);
    }

    #[test]
    fn weapon_search_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponSearch);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponSearch);
    }

    #[test]
    fn weapon_take_to_return() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponTake);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    #[test]
    fn weapon_take_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponTake);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = true;
            i.route_available = true;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponTake);
    }

    #[test]
    fn weapon_take_no_route_or_site() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponTake);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = false;
            i.route_available = true;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);

        let mut node2 = LeafNode::new();
        node2.set_state(State::WeaponTake);
        let ins2 = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = true;
            i.route_available = false;
            i.interrupt = Interrupt::None;
        });
        node2.tick(&ins2);
        assert_eq!(node2.state(), State::Return2Base);
    }

    #[test]
    fn only_attack_keeps_spinning() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = true;
        });
        let result = node.tick(&ins);
        assert!(result.steps > 1);

        for state in [
            State::Base,
            State::LookRound,
            State::Return2Base,
            State::WeaponSearch,
            State::WeaponTake,
        ] {
            let mut n = LeafNode::new();
            n.set_state(state);
            let r = n.tick(&inputs(|i| {
                i.in_combat = true;
                i.has_usable_weapon = true;
                i.target_found = true;
                i.aimed_at_target = true;
                i.weapon_site_known = true;
                i.route_available = true;
                i.at_home = true;
                i.weapon_taken = true;
            }));
            assert_eq!(r.steps, 1, "state {state:?} should stop after one step");
        }
    }

    #[test]
    fn max_steps_per_frame_stops() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = true;
        });
        let result = node.tick(&ins);
        assert_eq!(result.steps, MAX_STEPS_PER_FRAME);
    }

    #[test]
    fn pursue_exits_immediately() {
        let mut node = LeafNode::new();
        node.set_state(State::PursueLastSeen);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.sub_machine_finished = true;
        });
        let result = node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
        assert_eq!(result.steps, 1);

        let mut node2 = LeafNode::new();
        node2.set_state(State::PursueLastSeen);
        let ins2 = inputs(|i| {
            i.in_combat = true;
            i.sub_machine_finished = false;
        });
        let result2 = node2.tick(&ins2);
        assert_eq!(node2.state(), State::PursueLastSeen);
        assert_eq!(result2.steps, 1);
    }

    #[test]
    fn retry_counter() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        node.tick(&ins);
        assert_eq!(node.retries(), 1);
        node.tick(&ins);
        assert_eq!(node.retries(), 2);
        // The third tick is the sweep itself (`++counter >= 3`), not a third idle turn: the
        // counter never reaches `RETRY_LIMIT` as a stored value, it is cleared on the way in.
        node.tick(&ins);
        assert_eq!(node.state(), State::LookRound);
        assert_eq!(node.retries(), 0);
    }

    #[test]
    fn look_round_steps() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = false;
        });
        // Three ticks, two of them advancing the sweep: 0 -> 1 -> 2, and the reading of `2` ends
        // it. A fourth tick would mean a four-step sweep, which the recovered field does not do.
        node.tick(&ins);
        assert_eq!(node.look_step(), 1);
        assert_eq!(node.state(), State::LookRound);
        node.tick(&ins);
        assert_eq!(node.look_step(), 2);
        assert_eq!(
            node.state(),
            State::LookRound,
            "step 2 is reached, not yet read"
        );
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
        assert_eq!(node.look_step(), 0);
    }

    #[test]
    fn phase_retry_gives_full_fraction() {
        let mut node = LeafNode::new();
        let ins_no_weapon = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        node.tick(&ins_no_weapon);
        assert_eq!(node.state(), State::WeaponSearch);
        let ins_retry = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = false;
            i.can_act = true;
            i.interrupt = Interrupt::OutOfMovePoints;
        });
        let result = node.tick(&ins_retry);
        assert_eq!(result.fraction, 1.0);
        assert!(result.turn_spent);
        assert_eq!(node.phase(), TurnPhase::Clear);
    }

    #[test]
    fn can_act_false_gives_full_fraction() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.can_act = false;
        });
        let result = node.tick(&ins);
        assert_eq!(result.fraction, 1.0);
        assert!(result.turn_spent);
        assert_eq!(node.phase(), TurnPhase::Clear);
    }

    #[test]
    fn state_names() {
        assert_eq!(State::Base.printed_name(), Some("thinkBase"));
        assert_eq!(State::LookRound.printed_name(), Some("thinkLookRound"));
        assert_eq!(State::Attack.printed_name(), Some("thinkAttack"));
        assert_eq!(State::Return2Base.printed_name(), Some("thinkReturn2Base"));
        assert_eq!(
            State::WeaponSearch.printed_name(),
            Some("thinkWeaponSearch")
        );
        assert_eq!(State::WeaponTake.printed_name(), Some("thinkWeaponTake"));
        assert_eq!(State::PursueLastSeen.printed_name(), None);
        assert_ne!(State::Base.printed_name(), State::LookRound.printed_name());
    }
}
