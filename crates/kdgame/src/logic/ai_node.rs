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
//! | | `Return2Base` | the target is gone, or the interrupt fired |
//! | | itself | still turning onto the target -- the ONLY handler that re-dispatches |
//! | `thinkReturn2Base` | `Base` | home reached, or no route left to walk |
//! | | itself | still walking |
//! | `thinkWeaponSearch` | `WeaponTake` | a weapon site is known AND a route was built |
//! | | itself | otherwise |
//! | `thinkWeaponTake` | `Return2Base` | taken, lost, or no route |
//! | | itself | still approaching |
//!
//! A separate INTERRUPT field (`+0x24`) is checked for the value `7` across most states and cleared
//! with a log line. ⚠️ It is not the state field (`+0x28`) -- the shared `7` is a coincidence, and
//! conflating them would fuse two different machines.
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

/// The node's own progress phase.
///
/// ⚠️ The original has at least three values here (`1`, `2` while walking, `3` when a handler is
/// stuck); this port carries two, because only `3` changes what the dispatcher does. The name says
/// what the handler MEANT -- "run me again" -- but the effect at the exit check is the opposite:
/// `Retry` is exactly what makes the node report its turn played out for this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    /// The handler could not make progress and asks to be run again -- see this enum's own warning.
    Retry,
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
    pub interrupted: bool,
    pub at_home: bool,
    pub route_available: bool,
    pub weapon_site_known: bool,
    pub weapon_taken: bool,
    pub sub_machine_finished: bool,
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
    phase: Phase,
    retries: u32,
    look_step: u32,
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
            phase: Phase::Idle,
            retries: 0,
            look_step: 0,
        }
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    #[must_use]
    pub fn phase(&self) -> Phase {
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
        if !inputs.has_usable_weapon {
            self.enter(State::WeaponSearch);
            false
        } else if inputs.target_found {
            self.enter(State::Attack);
            false
        } else if inputs.remembered_enemy_position {
            self.enter(State::PursueLastSeen);
            false
        } else if self.retries >= RETRY_LIMIT {
            self.enter(State::LookRound);
            false
        } else {
            self.retries += 1;
            self.phase = Phase::Retry;
            false
        }
    }

    fn tick_look_round(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            self.enter(State::Attack);
            false
        } else if self.look_step >= LOOK_STEPS {
            self.enter(State::Base);
            self.phase = Phase::Retry;
            false
        } else {
            self.look_step += 1;
            false
        }
    }

    fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        if !inputs.has_usable_weapon {
            self.enter(State::WeaponSearch);
            false
        } else if !inputs.target_found {
            self.enter(State::Return2Base);
            false
        } else if inputs.interrupted {
            // `Return2Base`, NOT `LookRound`. The recovered inner sub-switch sends sub-case `7` --
            // which is what `interrupted` names -- to state 3, and only its sub-cases `4`/`5` to
            // state 1. This port has no inputs for `4`/`5` at all, so that arm is simply absent
            // rather than folded into this one.
            self.enter(State::Return2Base);
            false
        } else if inputs.aimed_at_target {
            self.state = State::Attack;
            true
        } else {
            false
        }
    }

    fn tick_return_to_base(&mut self, inputs: &Inputs) -> bool {
        if inputs.at_home {
            self.enter(State::Base);
            false
        } else if inputs.interrupted || !inputs.can_act {
            self.phase = Phase::Retry;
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
        } else if inputs.interrupted || !inputs.can_act {
            self.phase = Phase::Retry;
            false
        } else if inputs.weapon_site_known {
            // The site is known but no route reaches it -- the recovered handler asks for a retry
            // here rather than idling, and an earlier revision of this port dropped that branch.
            self.phase = Phase::Retry;
            false
        } else {
            false
        }
    }

    fn tick_weapon_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_taken {
            self.enter(State::Return2Base);
            false
        } else if inputs.interrupted {
            self.phase = Phase::Retry;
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

        if self.phase == Phase::Retry || !inputs.can_act {
            self.phase = Phase::Idle;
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
            i.interrupted = false;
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
            i.interrupted = false;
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
        for _ in 0..=RETRY_LIMIT {
            node.tick(&ins);
        }
        assert_eq!(node.state(), State::LookRound);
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

    #[test]
    fn attack_interrupted_returns_to_base_not_to_look_round() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = false;
            i.interrupted = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
        // The rejected reading: an earlier revision sent the interrupt to `LookRound`, which is
        // where the sub-cases this port has no inputs for go.
        assert_ne!(node.state(), State::LookRound);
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
            i.interrupted = false;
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
            i.interrupted = false;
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
            i.interrupted = false;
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
            i.interrupted = false;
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
            i.interrupted = false;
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
            i.interrupted = false;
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
        node.tick(&ins);
        assert_eq!(node.retries(), 3);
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
            i.interrupted = true;
        });
        let result = node.tick(&ins_retry);
        assert_eq!(result.fraction, 1.0);
        assert!(result.turn_spent);
        assert_eq!(node.phase(), Phase::Idle);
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
        assert_eq!(node.phase(), Phase::Idle);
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
