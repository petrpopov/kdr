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
        r1.fraction.to_bits() == 0.0_f32.to_bits() || r1.fraction.to_bits() == 1.0_f32.to_bits()
    );

    let mut node2 = LeafNode::new();
    let ins2 = inputs(|_| {});
    let r2 = node2.tick(&ins2);
    assert!(
        r2.fraction.to_bits() == 0.0_f32.to_bits() || r2.fraction.to_bits() == 1.0_f32.to_bits()
    );

    let mut node3 = LeafNode::new();
    let ins3 = inputs(|i| {
        i.in_combat = true;
        i.has_usable_weapon = false;
    });
    let r3 = node3.tick(&ins3);
    assert!(
        r3.fraction.to_bits() == 0.0_f32.to_bits() || r3.fraction.to_bits() == 1.0_f32.to_bits()
    );

    let mut node4 = LeafNode::new();
    let ins4 = inputs(|i| {
        i.in_combat = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        // The state-7 arm is fed by the ITEM cell, not by an enemy memory.
        i.kit_site = Some(77);
    });
    let r4 = node4.tick(&ins4);
    assert!(
        r4.fraction.to_bits() == 0.0_f32.to_bits() || r4.fraction.to_bits() == 1.0_f32.to_bits()
    );

    let mut node5 = LeafNode::new();
    let ins5 = inputs(|i| {
        i.in_combat = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        i.kit_site = Some(77);
    });
    node5.set_state(State::KitTake);
    let r5 = node5.tick(&ins5);
    assert!(
        r5.fraction.to_bits() == 0.0_f32.to_bits() || r5.fraction.to_bits() == 1.0_f32.to_bits()
    );

    let mut node6 = LeafNode::new();
    let ins6 = inputs(|i| {
        i.in_combat = true;
        i.can_act = false;
    });
    let r6 = node6.tick(&ins6);
    assert!(
        r6.fraction.to_bits() == 0.0_f32.to_bits() || r6.fraction.to_bits() == 1.0_f32.to_bits()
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
        r7.fraction.to_bits() == 0.0_f32.to_bits() || r7.fraction.to_bits() == 1.0_f32.to_bits()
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
        r8.fraction.to_bits() == 0.0_f32.to_bits() || r8.fraction.to_bits() == 1.0_f32.to_bits()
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
        r9.fraction.to_bits() == 0.0_f32.to_bits() || r9.fraction.to_bits() == 1.0_f32.to_bits()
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
        r10.fraction.to_bits() == 0.0_f32.to_bits() || r10.fraction.to_bits() == 1.0_f32.to_bits()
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
fn base_to_kit_take() {
    let mut node = LeafNode::new();
    let ins = inputs(|i| {
        i.in_combat = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        // `sub_5B8840(this+64)` -- the item cell, not an enemy memory. The state's
        // own log strings name a medkit; see [`State::KitTake`].
        i.kit_site = Some(77);
    });
    node.tick(&ins);
    assert_eq!(node.state(), State::KitTake);
    assert_eq!(node.kit_target(), Some(77));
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

/// Replaced this test's claim outright, having read `sub_59CEB0` to the end.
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
fn kit_take_exits_immediately() {
    let mut node = LeafNode::new();
    node.set_state(State::KitTake);
    let ins = inputs(|i| {
        i.in_combat = true;
        i.sub_machine_finished = true;
    });
    let result = node.tick(&ins);
    assert_eq!(node.state(), State::Return2Base);
    assert_eq!(result.steps, 1);

    let mut node2 = LeafNode::new();
    node2.set_state(State::KitTake);
    let ins2 = inputs(|i| {
        i.in_combat = true;
        i.sub_machine_finished = false;
    });
    let result2 = node2.tick(&ins2);
    assert_eq!(node2.state(), State::KitTake);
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
    // The case HAS a printed name now -- the handler's own log strings
    // ("thinkMedkitTake"), not the dispatcher's.
    assert_eq!(State::KitTake.printed_name(), Some("thinkMedkitTake"));
    assert_ne!(State::Base.printed_name(), State::LookRound.printed_name());
}

// M11: AssaultEnemyNode

/// Every state of the assault table, for the sweeps below.
const ALL_ASSAULT: [AssaultState; 9] = [
    AssaultState::Fixed,
    AssaultState::LookRound,
    AssaultState::Attack,
    AssaultState::WeaponSearch,
    AssaultState::WeaponTake,
    AssaultState::Pursuit,
    AssaultState::Stopped,
    AssaultState::WaitMove,
    AssaultState::Interrupted,
];

/// The inputs both classes are handed in the "there is nobody left to shoot at" situation --
/// the one where the two behaviours part company.
fn nothing_left_to_shoot() -> Inputs {
    inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        i.interrupt = Interrupt::None;
    })
}

/// **THE test.** On the very inputs that walk a `fixed` body home, an `assault` body goes
/// hunting -- and it hunts the cell where it last saw the target.
///
/// Both classes are driven side by side from the same state and the same inputs, so a
/// regression that quietly puts assault bodies back on the fixed machine fails here rather than
/// somewhere downstream.
#[test]
fn an_assault_body_hunts_where_a_fixed_body_walks_home() {
    // The assault node has to have SEEN the target for there to be a cell to chase; that is
    // `+84/+88`, written on the tick before.
    let mut assault = AssaultNode::new();
    assault.set_state(AssaultState::Attack);
    assault.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = true;
        i.target_hex = Some(4242);
        i.aimed_at_target = true;
    }));

    let gone = nothing_left_to_shoot();
    assault.tick(&gone);

    assert_eq!(
        assault.state(),
        AssaultState::Pursuit,
        "an assault body chases the last known position"
    );
    assert_eq!(
        assault.remembered_enemy(),
        Some(4242),
        "and it chases the exact cell thinkAttack copied out of +84/+88"
    );

    // The fixed body, same state, same inputs.
    let mut fixed = LeafNode::new();
    fixed.set_state(State::Attack);
    fixed.tick(&gone);
    assert_eq!(
        fixed.state(),
        State::Return2Base,
        "the fixed body still goes home -- otherwise this test proves nothing"
    );

    // The rejected reading, named: assault must NOT behave like fixed here. `AssaultState` has
    // no Return2Base variant at all, so the assertion is on the pair of behaviours.
    assert_ne!(
        assault.state(),
        AssaultState::Fixed,
        "\"stand still where you are\" is the fixed body's answer, not this one's"
    );
    assert_ne!(
        format!("{:?}", assault.state()),
        format!("{:?}", fixed.state()),
        "the two classes must not agree on this input"
    );
}

/// The nine states are the table's, in the table's order, at the table's addresses. A
/// reordering -- which is exactly what the old project note had -- fails here.
#[test]
fn the_dispatch_table_is_the_engines() {
    let expected: [(AssaultState, usize, u32); 9] = [
        (AssaultState::Fixed, 0, 0x005A_6650),
        (AssaultState::LookRound, 1, 0x005A_6AC0),
        (AssaultState::Attack, 2, 0x005A_5B10),
        (AssaultState::WeaponSearch, 3, 0x005A_7480),
        (AssaultState::WeaponTake, 4, 0x005A_7860),
        (AssaultState::Pursuit, 5, 0x005A_6F70),
        (AssaultState::Stopped, 6, 0x0056_1140),
        (AssaultState::WaitMove, 7, 0x005A_6F40),
        (AssaultState::Interrupted, 8, 0x005A_7430),
    ];
    for (state, index, va) in expected {
        assert_eq!(state.index(), index, "{state:?} sits in the wrong slot");
        assert_eq!(state.handler_va(), va, "{state:?} names the wrong handler");
    }
    assert_eq!(ALL_ASSAULT.len(), 9, "the table has nine entries, not six");

    // The old note's claim, refuted by name: these three are helpers, not slots.
    for va in [0x005A_5000_u32, 0x005A_5230, 0x005A_4980] {
        assert!(
            !ALL_ASSAULT.iter().any(|state| state.handler_va() == va),
            "{va:#x} is a helper (`callers` proves it), not a table slot"
        );
    }
}

/// The two classes number their states differently, and confusing the two would send a weapon
/// hunt on a walk home. Slot `3` is the one that bites.
#[test]
fn the_two_classes_do_not_share_state_numbers() {
    assert_eq!(AssaultState::WeaponSearch.index(), 3);
    assert_eq!(
        AssaultState::WeaponSearch.printed_name(),
        Some("thinkWeaponSearch")
    );
    // Fixed's own slot 3 is `thinkReturn2Base`, which assault does not have at all.
    assert_eq!(State::Return2Base.printed_name(), Some("thinkReturn2Base"));
    assert_ne!(
        AssaultState::WeaponSearch.printed_name(),
        State::Return2Base.printed_name()
    );
    assert!(
        !ALL_ASSAULT
            .iter()
            .any(|state| state.printed_name() == Some("thinkReturn2Base")),
        "no state of this class walks back to a post"
    );
}

/// **No return to post, proved by exhaustion rather than by assertion.** Every one of the nine
/// states is driven through every combination of the seven booleans that can move it, and the
/// state it lands in is always one of the nine -- there is nowhere else to go.
///
/// The half that makes this worth writing is the control: on the same sweep the FIXED class
/// does reach `Return2Base`, so "assault never goes home" is a difference and not a tautology
/// about a smaller enum.
#[test]
fn nothing_in_the_assault_class_ever_walks_back_to_a_post() {
    let mut fixed_ever_went_home = false;
    for bits in 0_u32..128 {
        let make = || {
            inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = bits & 1 != 0;
                i.target_found = bits & 2 != 0;
                i.aimed_at_target = bits & 4 != 0;
                i.shot_at = bits & 8 != 0;
                i.enemy_reported = bits & 16 != 0;
                i.route_available = bits & 32 != 0;
                i.at_remembered_position = bits & 64 != 0;
                i.sub_machine_finished = true;
                i.target_hex = Some(7);
            })
        };
        for start in ALL_ASSAULT {
            let mut node = AssaultNode::new();
            node.set_state(start);
            node.set_remembered_enemy(Some(7));
            node.tick(&make());
            assert!(
                ALL_ASSAULT.contains(&node.state()),
                "{start:?} on bits {bits} left the table"
            );
        }
        for start in [State::Attack, State::WeaponTake, State::Return2Base] {
            let mut node = LeafNode::new();
            node.set_state(start);
            node.tick(&make());
            if node.state() == State::Return2Base {
                fixed_ever_went_home = true;
            }
        }
    }
    assert!(
        fixed_ever_went_home,
        "the fixed class must reach Return2Base somewhere in this sweep, or the assault half \
             above proves nothing"
    );
}

/// Trigger one: "в меня стреляли". Alone, it takes a standing assault body into the chase --
/// and the same input leaves a fixed body counting its idle turns.
#[test]
fn being_shot_at_starts_a_chase_that_a_fixed_body_never_starts() {
    let shot_at = inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        i.shot_at = true;
    });

    let mut assault = AssaultNode::new();
    assault.tick(&shot_at);
    assert_eq!(assault.state(), AssaultState::Pursuit);
    assert_eq!(assault.last_trigger(), Some(PursuitTrigger::ShotAt));
    assert_eq!(assault.phase(), TurnPhase::Working, "the turn goes ON");
    // `sub_5A5230` writes `*(this+44) = 0` on the way out, so the idle count starts over.
    assert_eq!(assault.retries(), 0);

    let mut fixed = LeafNode::new();
    fixed.tick(&shot_at);
    assert_eq!(
        fixed.state(),
        State::Base,
        "a fixed body has no reaction to being shot at -- otherwise this proves nothing"
    );
    assert_eq!(fixed.retries(), 1, "it just counts another idle turn");
}

/// Trigger two: "мне сообщили о враге". Same destination, different flag, and it must be
/// distinguishable from trigger one -- the two read different fields and chase different cells.
#[test]
fn a_report_from_an_ally_starts_a_chase_of_its_own() {
    let told = inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        i.enemy_reported = true;
    });

    let mut assault = AssaultNode::new();
    assault.tick(&told);
    assert_eq!(assault.state(), AssaultState::Pursuit);
    assert_eq!(assault.last_trigger(), Some(PursuitTrigger::Reported));
    assert_ne!(
        assault.last_trigger(),
        Some(PursuitTrigger::ShotAt),
        "the two triggers are different fields and must stay tellable apart"
    );

    let mut fixed = LeafNode::new();
    fixed.tick(&told);
    assert_eq!(fixed.state(), State::Base);
}

/// The engine's order: `sub_5A5230` is called first, and its `return 1` leaves the handler
/// before `sub_5A5000` is ever reached. With both flags up, the SHOT wins.
#[test]
fn the_shot_trigger_is_tested_before_the_report() {
    let both = inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        i.shot_at = true;
        i.enemy_reported = true;
    });
    let mut node = AssaultNode::new();
    node.tick(&both);
    assert_eq!(node.last_trigger(), Some(PursuitTrigger::ShotAt));
    assert_ne!(node.last_trigger(), Some(PursuitTrigger::Reported));
}

/// Both triggers are consulted from the SWEEP too, and they abandon it -- a fixed body on the
/// same inputs turns another leg instead.
#[test]
fn a_trigger_abandons_the_sweep_where_a_fixed_body_carries_on_turning() {
    for (flag, expected) in [
        (PursuitTrigger::ShotAt, PursuitTrigger::ShotAt),
        (PursuitTrigger::Reported, PursuitTrigger::Reported),
    ] {
        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.shot_at = flag == PursuitTrigger::ShotAt;
            i.enemy_reported = flag == PursuitTrigger::Reported;
        });

        let mut assault = AssaultNode::new();
        assault.set_state(AssaultState::LookRound);
        assault.tick(&ins);
        assert_eq!(assault.state(), AssaultState::Pursuit, "{flag:?}");
        assert_eq!(assault.last_trigger(), Some(expected));
        assert_eq!(
            assault.look_step(),
            0,
            "the sweep was dropped, not advanced"
        );

        let mut fixed = LeafNode::new();
        fixed.set_state(State::LookRound);
        fixed.tick(&ins);
        assert_eq!(fixed.state(), State::LookRound);
        assert_eq!(fixed.look_step(), 1, "the fixed body turned another leg");
    }
}

/// The idle counter, both sides of the boundary and against the other class.
///
/// `[0x697c40]` is `2` and `[0x697c28]` is `3`: an assault body stands still for exactly ONE
/// turn and sweeps on the SECOND, a fixed body for two and sweeps on the third. A mutant that
/// copies either constant into the other class fails on the very first assertion it reaches.
#[test]
fn an_assault_body_sweeps_one_turn_earlier_than_a_fixed_one() {
    assert_eq!(ASSAULT_RETRY_LIMIT, 2);
    assert_eq!(RETRY_LIMIT, 3);
    assert_ne!(ASSAULT_RETRY_LIMIT, RETRY_LIMIT);

    let ins = inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
    });

    let mut assault = AssaultNode::new();
    let first = assault.tick(&ins);
    assert_eq!(assault.state(), AssaultState::Fixed, "turn 1 is still idle");
    assert_eq!(assault.retries(), 1);
    assert!(
        first.turn_spent,
        "\"еще не время обернуться\" ends the turn"
    );

    let second = assault.tick(&ins);
    assert_eq!(assault.state(), AssaultState::LookRound, "turn 2 sweeps");
    assert_eq!(assault.retries(), 0, "the counter is cleared on the way in");
    assert!(!second.turn_spent, "the sweep turn goes on (phase = 2)");

    // The control: two idle turns for the fixed body, and it is still standing there on the
    // turn the assault body has already started sweeping.
    let mut fixed = LeafNode::new();
    fixed.tick(&ins);
    fixed.tick(&ins);
    assert_eq!(
        fixed.state(),
        State::Base,
        "a fixed body is still idling on turn 2"
    );
    assert_ne!(fixed.state(), State::LookRound);
    fixed.tick(&ins);
    assert_eq!(fixed.state(), State::LookRound, "and sweeps on turn 3");
}

/// "Подойдем поближе": with a target it cannot shoot at, an assault body KEEPS ITS TURN and
/// closes in. The fixed body handed the same interrupt spends the turn where it stands, which
/// is what its own branch does -- it has no routing call at all.
#[test]
fn no_line_of_fire_closes_the_distance_instead_of_ending_the_turn() {
    let ins = inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = true;
        i.target_hex = Some(11);
        i.aimed_at_target = false;
        i.route_available = true;
        i.interrupt = Interrupt::NoLineOfFire;
    });

    let mut assault = AssaultNode::new();
    assault.set_state(AssaultState::Attack);
    let ticked = assault.tick(&ins);
    assert_eq!(assault.state(), AssaultState::Attack);
    // `*(this+12) = 2` -- working, which is precisely NOT played out.
    assert_eq!(assault.phase(), TurnPhase::Working);
    assert_ne!(assault.phase(), TurnPhase::Spent);
    assert!(
        !ticked.turn_spent,
        "the turn is kept so the walk can happen"
    );
    assert_eq!(ticked.fraction, 0.0);

    let mut fixed = LeafNode::new();
    fixed.set_state(State::Attack);
    let fixed_ticked = fixed.tick(&ins);
    assert!(
        fixed_ticked.turn_spent,
        "the fixed body's own code-1 branch ends the turn -- otherwise this proves nothing"
    );
    assert_eq!(fixed_ticked.fraction, 1.0);
}

/// ...and with no route to walk, the same branch gives the turn up rather than inventing one.
#[test]
fn no_line_of_fire_and_no_route_ends_the_turn() {
    let mut node = AssaultNode::new();
    node.set_state(AssaultState::Attack);
    let ticked = node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = true;
        i.route_available = false;
        i.interrupt = Interrupt::NoLineOfFire;
    }));
    assert!(ticked.turn_spent);
    assert_eq!(ticked.fraction, 1.0);
    assert_eq!(node.state(), AssaultState::Attack);
}

/// `thinkPursuit`, every branch, with the exact state and phase each one writes.
#[test]
fn think_pursuit_takes_each_of_its_four_exits() {
    let base = |f: fn(&mut Inputs)| {
        inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            f(i);
        })
    };

    // 1. "я увидел врага!" -- straight into the attack, remembering where it stood.
    let mut seen = AssaultNode::new();
    seen.set_state(AssaultState::Pursuit);
    seen.set_remembered_enemy(Some(5));
    seen.tick(&base(|i| {
        i.target_found = true;
        i.target_hex = Some(9);
    }));
    assert_eq!(seen.state(), AssaultState::Attack);

    // 2. "не хватило мувпоинтов" -- the turn ends, the chase does not.
    let mut spent = AssaultNode::new();
    spent.set_state(AssaultState::Pursuit);
    spent.set_remembered_enemy(Some(5));
    let ticked = spent.tick(&base(|i| {
        i.interrupt = Interrupt::OutOfMovePoints;
    }));
    assert!(ticked.turn_spent);
    assert_eq!(
        spent.state(),
        AssaultState::Pursuit,
        "still chasing next turn"
    );
    assert_eq!(spent.remembered_enemy(), Some(5));

    // 3. "никого не догнал - переход стационарное состояние" -- state 0, ON THE SPOT.
    let mut caught_nobody = AssaultNode::new();
    caught_nobody.set_state(AssaultState::Pursuit);
    caught_nobody.set_remembered_enemy(Some(5));
    caught_nobody.tick(&base(|i| i.at_remembered_position = true));
    assert_eq!(caught_nobody.state(), AssaultState::Fixed);
    assert_ne!(
        caught_nobody.state(),
        AssaultState::Pursuit,
        "giving up must actually leave the chase"
    );

    // 4. "идем в заданную точку" -- still walking, still chasing.
    let mut walking = AssaultNode::new();
    walking.set_state(AssaultState::Pursuit);
    walking.set_remembered_enemy(Some(5));
    let ticked = walking.tick(&base(|i| i.route_available = true));
    assert_eq!(walking.state(), AssaultState::Pursuit);
    assert!(!ticked.turn_spent);
    assert_eq!(walking.remembered_enemy(), Some(5));
}

/// The engine's re-dispatch: an unreachable chase cell is dropped and the handler returns TRUE,
/// so the SAME frame reads "arrived" and gives up. Two dispatches, one frame.
#[test]
fn an_unreachable_chase_gives_up_in_the_same_frame() {
    let mut node = AssaultNode::new();
    node.set_state(AssaultState::Pursuit);
    node.set_remembered_enemy(Some(5));
    let ticked = node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.route_available = false;
    }));
    assert_eq!(ticked.steps, 2, "the handler re-dispatched exactly once");
    assert_eq!(node.state(), AssaultState::Fixed);
    assert_eq!(node.remembered_enemy(), None);
}

/// State `8` writes `state = 0` BEFORE it looks at the interrupt code -- the correction the
/// instruction stream forced on the recon note, which showed only the phase write.
#[test]
fn the_interrupt_state_resets_first_and_reads_the_code_after() {
    // Code 0: state reset, and the handler re-dispatches (`mov al, 1`).
    let mut clean = AssaultNode::new();
    clean.set_state(AssaultState::Interrupted);
    let ticked = clean.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.interrupt = Interrupt::None;
    }));
    assert_eq!(clean.state(), AssaultState::Fixed);
    assert_ne!(clean.state(), AssaultState::Interrupted);
    assert!(ticked.steps >= 2, "code 0 re-dispatches");

    // Code 7: state reset ALL THE SAME, then phase = 3 and the frame stops.
    let mut out_of_points = AssaultNode::new();
    out_of_points.set_state(AssaultState::Interrupted);
    let ticked = out_of_points.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.interrupt = Interrupt::OutOfMovePoints;
    }));
    assert_eq!(
        out_of_points.state(),
        AssaultState::Fixed,
        "the reset is unconditional -- this is the line Hex-Rays dropped"
    );
    assert_eq!(ticked.steps, 1, "code 7 stops the frame");
    assert!(ticked.turn_spent);
}

/// Код 0 разгружает очередь игнора ПО ОДНОМУ за раз
/// (`0x5a743c`..`0x5a745d`: pop головы `+120`, затем `mov al, 1` — re-dispatch).
/// `std::set` движка отдаёт наименьший ключ; список порта хранит порядок добавления,
/// поэтому голова — раньше всех добавленный.
#[test]
fn the_interrupt_cleanup_pops_one_ignored_target_per_code_zero() {
    let mut node = AssaultNode::new();
    node.set_state(AssaultState::Interrupted);
    node.push_ignored(11);
    node.push_ignored(22);
    node.push_ignored(33);
    let ticked = node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.interrupt = Interrupt::None;
    }));
    assert_eq!(
        node.state(),
        AssaultState::Fixed,
        "the reset is unconditional"
    );
    assert!(
        ticked.steps >= 2,
        "the pop falls into the re-dispatch (`mov al, 1`)"
    );
    assert_eq!(node.ignored_targets(), &[22, 33], "exactly the FRONT left");

    // Код 7 pop НЕ делает: очередь нетронута, ход доигран.
    let mut keeps = AssaultNode::new();
    keeps.set_state(AssaultState::Interrupted);
    keeps.push_ignored(11);
    keeps.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.interrupt = Interrupt::OutOfMovePoints;
    }));
    assert_eq!(keeps.ignored_targets(), &[11], "code 7 never pops");

    // Код 1 — тоже только re-dispatch, без разгрузки.
    let mut keeps_too = AssaultNode::new();
    keeps_too.set_state(AssaultState::Interrupted);
    keeps_too.push_ignored(11);
    keeps_too.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.interrupt = Interrupt::NoLineOfFire;
    }));
    assert_eq!(keeps_too.ignored_targets(), &[11]);
}

/// State `7` lands in `thinkFixed`, which is state `0`. Fixed's equivalent branch lands in ITS
/// state `3`, and that is `thinkReturn2Base` -- the difference is the whole point.
#[test]
fn the_wait_state_returns_to_thinkfixed_and_not_to_a_post() {
    let mut node = AssaultNode::new();
    node.set_state(AssaultState::WaitMove);
    node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.sub_machine_finished = true;
    }));
    assert_eq!(node.state(), AssaultState::Fixed);

    let mut still_waiting = AssaultNode::new();
    still_waiting.set_state(AssaultState::WaitMove);
    still_waiting.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.sub_machine_finished = false;
    }));
    assert_eq!(still_waiting.state(), AssaultState::WaitMove);

    // The fixed class on the same branch goes home instead.
    let mut fixed = LeafNode::new();
    fixed.set_state(State::KitTake);
    fixed.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.sub_machine_finished = true;
    }));
    assert_eq!(fixed.state(), State::Return2Base);
}

/// State `6` is `xor al, al; ret 4`. It does nothing, it never leaves, and it must not grow a
/// transition -- there is nothing in the original to grow one from.
#[test]
fn the_stopped_state_does_nothing_whatever_it_is_asked() {
    for bits in 0_u32..64 {
        let mut node = AssaultNode::new();
        node.set_state(AssaultState::Stopped);
        let ticked = node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = bits & 1 != 0;
            i.target_found = bits & 2 != 0;
            i.shot_at = bits & 4 != 0;
            i.enemy_reported = bits & 8 != 0;
            i.route_available = bits & 16 != 0;
            i.aimed_at_target = bits & 32 != 0;
        }));
        assert_eq!(node.state(), AssaultState::Stopped, "bits {bits}");
        assert_eq!(ticked.steps, 1, "bits {bits}");
    }
}

/// `thinkWeaponSearch` (`sub_5A7480`) never writes `state` itself: the only way out of it is the
/// shared pickup helper `sub_5A4980`, and every other branch decides the PHASE and stays.
///
/// Replaces the old "these two bodies were not read, so they must not move" test -- the second
/// recon pass read both, and this is what it read.
#[test]
fn weapon_search_only_ever_leaves_through_the_pickup_helper() {
    // Standing on the remembered cell with nothing to pick up: the turn is given up, in state 3.
    let mut stuck = AssaultNode::new();
    stuck.set_state(AssaultState::WeaponSearch);
    stuck.set_remembered_enemy(Some(7));
    let ticked = stuck.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.at_remembered_position = true;
        i.weapon_taken = false;
    }));
    assert_eq!(stuck.state(), AssaultState::WeaponSearch);
    assert!(ticked.turn_spent, "phase = 3 ends the turn on the spot");

    // ...and with the helper answering, THAT is the move to state 4.
    let mut took = AssaultNode::new();
    took.set_state(AssaultState::WeaponSearch);
    took.set_remembered_enemy(Some(7));
    took.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.at_remembered_position = true;
        i.weapon_taken = true;
    }));
    assert_eq!(took.state(), AssaultState::WeaponTake);

    // No cell to walk to at all -> the same "give the turn up", still in state 3. This is what
    // an unarmed assault body does in this port every turn, because nothing offers it a cell.
    let mut nowhere = AssaultNode::new();
    nowhere.set_state(AssaultState::WeaponSearch);
    let ticked = nowhere.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
    }));
    assert_eq!(nowhere.state(), AssaultState::WeaponSearch);
    assert!(ticked.turn_spent);

    // A cell and a route -> the walk is queued and the turn goes ON (phase = 2).
    let mut walking = AssaultNode::new();
    walking.set_state(AssaultState::WeaponSearch);
    walking.set_remembered_enemy(Some(7));
    let ticked = walking.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.route_available = true;
    }));
    assert_eq!(walking.state(), AssaultState::WeaponSearch);
    assert!(!ticked.turn_spent, "phase = 2 keeps the turn open");

    // An empty route re-dispatches the SAME handler (the engine's `ret = 1`), which is why the
    // frame takes more than one step -- and it must terminate on the pass after, because that
    // one reads "no cell" and gives the turn up.
    let mut blocked = AssaultNode::new();
    blocked.set_state(AssaultState::WeaponSearch);
    blocked.set_remembered_enemy(Some(7));
    let ticked = blocked.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.route_available = false;
    }));
    assert_eq!(blocked.state(), AssaultState::WeaponSearch);
    assert_eq!(
        ticked.steps, 2,
        "an empty route re-dispatches once, it is not a state change and it is not a loop"
    );
    assert!(ticked.turn_spent, "and the pass after it ends the turn");
}

/// `thinkWeaponTake` (`sub_5A7860`) always returns `0` and has exactly ONE exit -- `state = 0`.
/// There is no walk home for it to take, which is the whole point of the class.
#[test]
fn weapon_take_always_ends_in_thinkfixed_and_never_at_a_post() {
    // Took it.
    let mut took = AssaultNode::new();
    took.set_state(AssaultState::WeaponTake);
    let ticked = took.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.weapon_taken = true;
    }));
    assert_eq!(took.state(), AssaultState::Fixed);
    assert_eq!(ticked.steps, 1, "the handler never re-dispatches");

    // Did not arrive, and nothing to take -> back to thinkFixed anyway, with the turn open.
    let mut missed = AssaultNode::new();
    missed.set_state(AssaultState::WeaponTake);
    missed.set_remembered_enemy(Some(7));
    missed.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.at_remembered_position = false;
    }));
    assert_eq!(missed.state(), AssaultState::Fixed);

    // Out of move points -> the turn ends where the body stands, and the state does NOT move.
    let mut spent = AssaultNode::new();
    spent.set_state(AssaultState::WeaponTake);
    let ticked = spent.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.interrupt = Interrupt::OutOfMovePoints;
    }));
    assert_eq!(spent.state(), AssaultState::WeaponTake);
    assert!(ticked.turn_spent);
}

/// Vtable slots 7 and 8 are the SAME two functions for both classes (`0x5A4B90` / `0x59CE60`),
/// so both leaves have them and both answer the same way.
///
/// `docs/audit/recon-assault-node.md` §1 called state `6` dead code; the second pass found the
/// two slots in `vtables.tsv` and refuted it. This test is that refutation.
#[test]
fn slot_eight_switches_either_class_off_and_slot_seven_says_so() {
    let mut assault = AssaultNode::new();
    assert!(!assault.is_stopped(false), "a fresh node is not stopped");
    assault.stop();
    assert_eq!(assault.state(), AssaultState::Stopped, "state = 6");
    assert!(assault.is_stopped(false));
    // `*(this+4) == 0` is the second term: a node with an activity still playing is NOT stopped.
    assert!(!assault.is_stopped(true));

    let mut fixed = LeafNode::new();
    assert!(!fixed.is_stopped(false));
    fixed.stop();
    assert_eq!(fixed.state(), State::Stopped);
    assert!(fixed.is_stopped(false));
    assert!(!fixed.is_stopped(true));

    // ...and a stopped FIXED leaf thinks no further, whatever it is asked -- `sub_59CCE0` has no
    // `case 6`, so the value falls into its default arm and leaves the loop.
    for bits in 0_u32..32 {
        let mut node = LeafNode::new();
        node.stop();
        let ticked = node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = bits & 1 != 0;
            i.target_found = bits & 2 != 0;
            i.aimed_at_target = bits & 4 != 0;
            i.route_available = bits & 8 != 0;
            i.at_home = bits & 16 != 0;
        }));
        assert_eq!(node.state(), State::Stopped, "bits {bits}");
        assert_eq!(ticked.steps, 1, "bits {bits}");
    }
}

/// The engine's own fall-through, pinned so nobody "fixes" it: a body that spots somebody while
/// standing where it wants to stand sets state `2` and then KEEPS THINKING, so a shot arriving
/// in the same frame sends it chasing the shooter instead.
///
/// `0x5a680a jne` is the only exit from that branch, and this port never takes it (no hex
/// comparator, so `repositioning` is never true).
#[test]
fn spotting_an_enemy_does_not_stop_thinkfixed_thinking() {
    let seen_and_shot = inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = true;
        i.target_hex = Some(3);
        i.shot_at = true;
    });
    let mut node = AssaultNode::new();
    node.tick(&seen_and_shot);
    assert_eq!(
        node.state(),
        AssaultState::Pursuit,
        "the trigger runs AFTER the target was taken -- 0x5a6828 follows 0x5a6803"
    );
    assert_ne!(node.state(), AssaultState::Attack);

    // ...and with the repositioning walk queued, the handler leaves at `0x5a680a` instead.
    let mut repositioning = AssaultNode::new();
    let mut ins = seen_and_shot;
    ins.repositioning = true;
    repositioning.tick(&ins);
    assert_eq!(repositioning.state(), AssaultState::Attack);
    assert_ne!(repositioning.state(), AssaultState::Pursuit);
}

/// A grenade alone arms an assault body: the engine's test is "no assault weapon AND no
/// grenade", not "no weapon".
#[test]
fn the_two_gates_of_the_assault_class_match_the_fixed_ones_where_they_should() {
    // Unarmed person -> weapon hunt (slot 3 of THIS class).
    let mut person = AssaultNode::new();
    person.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = false;
    }));
    assert_eq!(person.state(), AssaultState::WeaponSearch);

    // Unarmed VEHICLE -> no weapon-search state exists for a tech class.
    let mut vehicle = AssaultNode::new();
    vehicle.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = false;
        i.tech = true;
    }));
    assert_ne!(vehicle.state(), AssaultState::WeaponSearch);
    assert_eq!(vehicle.state(), AssaultState::Fixed);
}

/// Both gates of the dispatcher, and the fraction, behave exactly as the fixed class's do --
/// `sub_5A4560` and `sub_59CCE0` share that shell verbatim.
#[test]
fn the_assault_dispatcher_keeps_the_shared_gates() {
    let mut busy = AssaultNode::new();
    let ticked = busy.tick(&inputs(|i| {
        i.previous_action_busy = true;
        i.in_combat = true;
        i.target_found = true;
    }));
    assert_eq!(
        ticked,
        Ticked {
            fraction: 0.0,
            turn_spent: false,
            steps: 0
        }
    );
    assert_eq!(busy.state(), AssaultState::Fixed);

    let mut peace = AssaultNode::new();
    let ticked = peace.tick(&inputs(|_| {}));
    assert_eq!(
        ticked,
        Ticked {
            fraction: 1.0,
            turn_spent: true,
            steps: 0
        }
    );
}

/// The sweep is three legs and ends in `thinkFixed`, counted exactly.
#[test]
fn the_assault_sweep_runs_three_legs_and_ends_in_thinkfixed() {
    let ins = inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
    });
    let mut node = AssaultNode::new();
    node.set_state(AssaultState::LookRound);

    node.tick(&ins);
    assert_eq!(node.look_step(), 1);
    assert_eq!(node.state(), AssaultState::LookRound);
    node.tick(&ins);
    assert_eq!(node.look_step(), 2);
    assert_eq!(node.state(), AssaultState::LookRound);
    let ticked = node.tick(&ins);
    assert_eq!(node.state(), AssaultState::Fixed);
    assert_eq!(node.look_step(), 0);
    assert!(
        ticked.turn_spent,
        "\"полностью закончил разворот\": phase = 3"
    );
}

// `sub_530FD0`, половина маршрута ---------------------------------------

/// Приёмка аудита §2.2: пути длиной 1..5 — оставшиеся клетки и направление. Путь задан в
/// портовом движковом порядке (первый шаг — сосед тела, последний — цель); остаётся
/// ближняя к телу половина `ceil(n/2)`, направление — к цели.
#[test]
fn half_route_keeps_the_near_ceil_half_for_paths_of_one_to_five() {
    let route: Vec<usize> = vec![11, 12, 13, 14, 15];
    assert_eq!(
        half_route(&route[..1]),
        &[11],
        "n=1: erase(0) — не режется вовсе"
    );
    assert_eq!(
        half_route(&route[..2]),
        &[11],
        "n=2: стирается дальняя, остаётся ближняя"
    );
    assert_eq!(
        half_route(&route[..3]),
        &[11, 12],
        "n=3: остаётся ceil(3/2)=2 ближних"
    );
    assert_eq!(
        half_route(&route[..4]),
        &[11, 12],
        "n=4: остаётся 2 ближних"
    );
    assert_eq!(
        half_route(&route[..5]),
        &[11, 12, 13],
        "n=5: остаётся 3 ближних"
    );
}

/// НЕ `resize(floor(n/2))` — опровергнутое аудитом чтение оставило бы ПОЛОВИНУ С ДРУГОЙ
/// стороны (дальнюю) на нечётных длинах: n=3 дало бы [11] вместо [11,12].
#[test]
fn half_route_is_not_a_floor_resize() {
    let route: Vec<usize> = vec![11, 12, 13];
    assert_ne!(half_route(&route), vec![11]);
    assert_eq!(half_route(&route), vec![11, 12]);
}

// -- M12: the `*HexComparator` pipeline ------------------------------------------------

/// The scan is HALF-OPEN: it reaches `cx + r - 1` and never `cx + r`, while it does reach
/// `cx - r`. Pinned on both sides of both ends, because a symmetric `..=` disc is the obvious
/// thing to write and produces a set that differs only at the rim.
#[test]
fn the_candidate_disc_is_lopsided_by_one_cell_on_the_high_side() {
    let cells = candidate_disc((20, 20), 10, 57, 77);
    assert!(cells.contains(&(10, 20)), "cx - r must be in");
    assert!(cells.contains(&(29, 20)), "cx + r - 1 must be in");
    assert!(!cells.contains(&(30, 20)), "cx + r must be OUT");
    assert!(cells.contains(&(20, 10)), "cy - r must be in");
    assert!(cells.contains(&(20, 29)), "cy + r - 1 must be in");
    assert!(!cells.contains(&(20, 30)), "cy + r must be OUT");
}

/// A DISC, not the square the loops scan -- and a disc drawn with a TRUNCATED root, which is a
/// whole cell fatter than the obvious `sqrt(..) <= r`.
///
/// The last two assertions are the P1-17 correction (`0x5B481F cvttss2si`): a cell whose true
/// distance is `10.8` truncates to `10` and IS admitted, where the port used to drop it. Pinned
/// in both directions so a "tidy-up" back to a float compare fails here rather than in a live
/// run.
#[test]
fn the_candidate_disc_rejects_the_corners_of_its_own_scan_square() {
    let cells = candidate_disc((20, 20), 10, 57, 77);
    // sqrt(2)*10 = 14.14, truncated 14 > 10.
    assert!(!cells.contains(&(29, 29)));
    // sqrt(6^2 + 8^2) = 10 exactly.
    assert!(cells.contains(&(26, 28)));
    // sqrt(6^2 + 9^2) = 10.81, truncated 10 -- IN, and only because of the truncation.
    assert!(cells.contains(&(26, 29)));
    // sqrt(6^2 + 10^2) = 11.66, truncated 11 -- out. The fat rim is one cell wide, not two.
    assert!(!cells.contains(&(26, 30)));
}

/// The disc is clipped by the map, and a centre near the rim simply yields fewer cells --
/// there is no wrap and no clamp-to-edge.
#[test]
fn the_candidate_disc_is_clipped_by_the_map_bounds() {
    let cells = candidate_disc((1, 1), 10, 57, 77);
    assert!(cells.iter().all(|&(x, y)| x < 57 && y < 77));
    assert!(cells.contains(&(0, 0)));
    // Exactly the in-bounds half of the disc, counted by hand against the same rule.
    let expected = (-10_i32..10)
        .flat_map(|dx| (-10_i32..10).map(move |dy| (dx, dy)))
        .filter(|&(dx, dy)| {
            #[expect(clippy::cast_precision_loss, reason = "small integers")]
            let root = ((dx * dx + dy * dy) as f32).sqrt();
            #[expect(clippy::cast_possible_truncation, reason = "the engine's `cvttss2si`")]
            let far = root as i32;
            far <= 10 && 1 + dx >= 0 && 1 + dy >= 0
        })
        .count();
    assert_eq!(cells.len(), expected);
}

/// A radius of zero yields nothing at all: the half-open scan `cx..cx` is empty. The engine's
/// own answer, and the reason this is asserted is that a `..=` port would return one cell.
#[test]
fn a_zero_radius_disc_is_empty_not_the_centre_cell() {
    assert!(candidate_disc((20, 20), 0, 57, 77).is_empty());
    assert!(candidate_disc((20, 20), -3, 57, 77).is_empty());
}

/// Приёмка аудита §2.3: точные таблицы r=1 и r=2. Обе совпадают со СВОИМ
/// скан-квадратом — на таких радиусах усечённый `sqrt` ещё не выбрасывает углов
/// (sqrt(2)=1.41 -> 1, sqrt(8)=2.83 -> 2), поэтому диск «толще» геометрического: это
/// оригинальное свойство, а не баг порта. Порядок выдачи — скановый, x-major.
#[test]
fn the_candidate_disc_exact_tables_for_radii_one_and_two() {
    assert_eq!(
        candidate_disc((10, 10), 1, 57, 77),
        vec![(9, 9), (9, 10), (10, 9), (10, 10)],
        "r=1: полузакрытый скан x,y в [9,11), все четыре проходят усечённый sqrt"
    );
    assert_eq!(
        candidate_disc((10, 10), 2, 57, 77).len(),
        16,
        "r=2: весь скан-квадрат [8,12)^2 — углы sqrt(8)=2.83 усекаются до 2 и проходят"
    );
    let r2 = candidate_disc((10, 10), 2, 57, 77);
    assert_eq!(r2[0], (8, 8), "первый кандидат — левый верх скана");
    assert_eq!(r2[15], (11, 11), "последний — правый низ скана");
}

/// Край карты при r=1: скан уходит за границы, остаётся одна клетка.
#[test]
fn the_candidate_disc_at_the_map_corner_is_one_cell() {
    assert_eq!(candidate_disc((0, 0), 1, 57, 77), vec![(0, 0)]);
}

/// `sub_5B48A0` keeps `candidates[0]` as its opening best and only swaps on a `true`. So a
/// predicate that always refuses leaves the FIRST cell winning, not the last.
#[test]
fn the_reducer_starts_from_the_first_candidate_and_swaps_only_on_true() {
    let cells = [1_u32, 2, 3, 4];
    assert_eq!(pick_best(&cells, |_, _| false), Some(1));
    assert_eq!(pick_best(&cells, |_, _| true), Some(4));
    assert_eq!(pick_best(&cells, |c, b| c > b), Some(4));
    assert_eq!(pick_best(&cells, |c, b| c < b), Some(1));
}

/// An empty list has NO winner. The engine writes `(0, 0)`, which is a real cell on every
/// shipped map -- returning it would walk bodies to the map corner, so this reports `None` and
/// the caller decides.
#[test]
fn the_reducer_reports_no_winner_for_an_empty_list() {
    let none: [u32; 0] = [];
    assert_eq!(pick_best(&none, |_, _| true), None);
    assert_ne!(
        pick_best(&none, |_: u32, _: u32| true),
        Some(0),
        "the engine's own (0,0) must NOT be forwarded as a cell"
    );
}

/// The distance is PLANAR -- the third component of both points is never read. Asserted with
/// an exact value, because "close enough" would pass for a 3-D distance too.
#[test]
fn the_comparator_distance_ignores_height_entirely() {
    assert_eq!(plane_distance([0.0, 0.0], [3.0, 4.0]), 5.0);
    assert_eq!(plane_distance([1.0, 1.0], [1.0, 1.0]), 0.0);
}

/// `if (v4 > 1) --v4;` -- both sides of the boundary, and the two values it leaves alone.
#[test]
fn the_range_loses_exactly_one_above_one_and_nothing_at_or_below_it() {
    assert_eq!(HexComparator::effective_range(0), 0);
    assert_eq!(HexComparator::effective_range(1), 1);
    assert_eq!(HexComparator::effective_range(2), 1);
    assert_eq!(HexComparator::effective_range(20), 19);
}

/// An unloaded firearm rates ZERO, because the engine's `je` skips the whole sum. This is the
/// engine's behaviour reproduced, not an omission -- so it is pinned with `assert_ne!` against
/// the plausible alternative (falling back to the weapon's own range).
#[test]
fn an_unloaded_weapon_has_no_range_at_all() {
    assert_eq!(HexComparator::person_range(20, None), 0);
    assert_ne!(
        HexComparator::person_range(20, None),
        20,
        "the engine does NOT fall back to the weapon's own range"
    );
    assert_eq!(HexComparator::person_range(20, Some(6)), 26);
}

/// The primary gate: a cell from which the target is within range beats one from which it is
/// not, whichever way round the two are handed over.
#[test]
fn a_cell_in_weapon_range_of_the_target_beats_one_outside_it() {
    // Owner at the origin, target ten units east, range 11 -> effective 10.
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 11);
    let inside = [5.0, 0.0]; // 5 from the target
    let outside = [-20.0, 0.0]; // 30 from the target
    assert!(comp.fixed_prefers(inside, outside));
    assert!(!comp.fixed_prefers(outside, inside));
}

/// The tie-break, and the whole reason the class exists: with BOTH cells able to shoot, the
/// one nearer to where the body was standing wins. Reversed (`>` the other way) this test
/// fails, which is the mutation that would turn a stationary guard into a patrol.
#[test]
fn with_both_cells_in_range_the_one_nearer_the_owners_own_point_wins() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let near_home = [1.0, 0.0];
    let far_from_home = [8.0, 0.0];
    assert!(comp.fixed_prefers(near_home, far_from_home));
    assert!(!comp.fixed_prefers(far_from_home, near_home));
}

/// With BOTH cells out of range the same tie-break runs -- the body does not creep toward the
/// target when it cannot shoot from anywhere. `assert_ne!` against the "step toward the enemy"
/// reading that the port used to implement.
#[test]
fn with_both_cells_out_of_range_it_still_prefers_the_one_nearer_home() {
    let comp = HexComparator::new([0.0, 0.0], [100.0, 0.0], 5);
    let near_home = [1.0, 0.0];
    let near_target = [50.0, 0.0];
    assert!(comp.fixed_prefers(near_home, near_target));
    assert!(
        !comp.fixed_prefers(near_target, near_home),
        "a fixed body must NOT close on a target it cannot reach"
    );
}

/// A candidate at EXACTLY the effective range counts as able to shoot (`range >= dist`), and
/// one a hair beyond does not. Both sides of the boundary.
#[test]
fn the_range_gate_admits_the_boundary_and_refuses_the_cell_past_it() {
    // Owner and target on the same spot, range 11 -> effective 10.
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 11);
    let at_limit = [10.0, 0.0];
    let past_limit = [10.001, 0.0];
    // `at_limit` counts as able to shoot, so a cell a hair further out loses the primary gate
    // outright -- not on the tie-break, which would have preferred it for being nearer home.
    assert!(!comp.fixed_prefers(past_limit, at_limit), "10.001 > 10.0");
    assert!(comp.fixed_prefers(at_limit, past_limit), "10.0 <= 10.0");
    // ...and with BOTH past the limit the gate stops applying and the tie-break decides, which
    // is the branch that would silently absorb an off-by-one in the gate.
    let far = [40.0, 0.0];
    assert!(comp.fixed_prefers(past_limit, far));
}

/// The four kinds must reach four DIFFERENT bodies. If anyone ever wires one of them up by
/// copying another, this fails: `owner` and `target` are placed so that the same pair of cells
/// gets a different answer from each.
#[test]
fn each_kind_dispatches_to_its_own_predicate() {
    // Owner at the origin, target 12 away, a rifle that reaches from anywhere: both candidates
    // are in range, so the range gate abstains and the tails decide.
    let in_range = HexComparator::new([0.0, 0.0], [12.0, 0.0], 41);
    let (near_owner, far_from_owner) = ([1.0, 0.0], [8.0, 0.0]);

    // Fixed keeps its post; Patrol is its exact mirror.
    assert!(in_range.prefers(HexComparatorKind::Fixed, near_owner, far_from_owner));
    assert!(!in_range.prefers(HexComparatorKind::Patrol, near_owner, far_from_owner));
    assert!(in_range.prefers(HexComparatorKind::Patrol, far_from_owner, near_owner));

    // Assault does not look at the post at all: `far_from_owner` is 4.0 from the target, inside
    // the 5.0 ring, and `near_owner` is 11.0, outside it -- so it answers the opposite of Fixed.
    assert!(!in_range.prefers(HexComparatorKind::Assault, near_owner, far_from_owner));
    assert!(in_range.prefers(HexComparatorKind::Assault, far_from_owner, near_owner));

    // WalkingTech only parts company with Fixed when NOTHING is in range: then it closes in.
    let out_of_range = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
    let (near_owner, near_target) = ([1.0, 0.0], [15.0, 0.0]);
    assert!(out_of_range.prefers(HexComparatorKind::Fixed, near_owner, near_target));
    assert!(!out_of_range.prefers(HexComparatorKind::WalkingTech, near_owner, near_target));
    assert!(out_of_range.prefers(HexComparatorKind::WalkingTech, near_target, near_owner));
}

/// `PatrolHexComparator` (`sub_5B3C10`) prefers the cell FARTHER from the body's own point --
/// the mirror of `fixed`, and the single most likely thing to get inverted while transcribing.
#[test]
fn the_patrol_comparator_walks_away_from_its_own_point() {
    // Both candidates are inside weapon range of the target, so the first two gates abstain and
    // the "both in range" tail decides against the OWNER point.
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let (near_home, far_from_home) = ([1.0, 0.0], [8.0, 0.0]);
    assert!(comp.patrol_prefers(far_from_home, near_home));
    assert!(!comp.patrol_prefers(near_home, far_from_home));
    // ...and `fixed`, on the very same inputs, answers the opposite. This is the assertion that
    // fails if both were transcribed with the same operand order.
    assert!(comp.fixed_prefers(near_home, far_from_home));
    assert!(!comp.fixed_prefers(far_from_home, near_home));
}

/// `>=` and not `>`: an exact tie hands the win to the CANDIDATE, so with everything
/// equidistant a patrol takes the LAST cell scanned where a fixed body keeps the FIRST.
#[test]
fn the_patrol_comparator_breaks_an_exact_tie_towards_the_candidate() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let (a, b) = ([0.0, 3.0], [3.0, 0.0]);
    assert!(comp.patrol_prefers(a, b), "equal distances, `>=` says yes");
    assert!(!comp.fixed_prefers(a, b), "...and `>` says no");
}

/// Out of range, a patrol measures against the TARGET and still prefers the farther cell --
/// the second of its two branches, which uses a different reference point from the first.
#[test]
fn the_patrol_comparator_out_of_range_measures_to_the_target() {
    // Range 1 puts both candidates out of range of a target 20 away.
    let comp = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
    let (near_target, far_from_target) = ([15.0, 0.0], [2.0, 0.0]);
    assert!(comp.patrol_prefers(far_from_target, near_target));
    assert!(!comp.patrol_prefers(near_target, far_from_target));
}

/// The gate is a PREFERENCE, not a filter -- a cell in range always beats a cell out of it, in
/// every one of the four bodies, and that is why "no cell passed" cannot happen.
#[test]
fn every_comparator_puts_a_cell_in_range_above_one_out_of_range() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 6);
    // 5.0 from the target (in range), against 10.0 from it (out of range).
    let (inside, outside) = ([5.0, 0.0], [0.0, 0.0]);
    for kind in [
        HexComparatorKind::Fixed,
        HexComparatorKind::Patrol,
        HexComparatorKind::WalkingTech,
    ] {
        assert!(comp.prefers(kind, inside, outside), "{kind:?} takes it");
        assert!(!comp.prefers(kind, outside, inside), "{kind:?} keeps it");
    }
}

/// `WalkingTechHexComparator`'s third branch, the one `fixed` has not got: with NOTHING in
/// range, walking armour closes on the target instead of hugging its own point.
#[test]
fn walking_tech_closes_in_when_nothing_is_in_range() {
    let comp = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
    let (near_target, near_owner) = ([15.0, 0.0], [1.0, 0.0]);
    assert!(comp.walking_tech_prefers(near_target, near_owner));
    assert!(!comp.walking_tech_prefers(near_owner, near_target));
    // `fixed` on the same inputs does the opposite -- this is the whole difference.
    assert!(comp.fixed_prefers(near_owner, near_target));
}

/// ...and with something in range it behaves exactly like `fixed`: nearer to its own point.
#[test]
fn walking_tech_in_range_hugs_its_own_point_like_fixed() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let (near_home, far_from_home) = ([1.0, 0.0], [8.0, 0.0]);
    assert!(comp.walking_tech_prefers(near_home, far_from_home));
    assert!(!comp.walking_tech_prefers(far_from_home, near_home));
}

/// `AssaultHexComparator`'s tail is a STAND-OFF: the best cell is as close to `5.0` as it can
/// get FROM BELOW. All three of its branches, on the ring the disassembly reads.
#[test]
fn the_assault_tail_prefers_the_cell_just_inside_five() {
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 0);
    let at = |d: f32| [d, 0.0];

    // Both outside: come closer.
    assert!(comp.assault_standoff(at(6.0), at(9.0)));
    assert!(!comp.assault_standoff(at(9.0), at(6.0)));
    // One of each: the one inside wins, however far inside it is.
    assert!(comp.assault_standoff(at(0.5), at(5.001)));
    assert!(!comp.assault_standoff(at(5.001), at(0.5)));
    // Both inside: back off towards the ring.
    assert!(comp.assault_standoff(at(4.9), at(1.0)));
    assert!(!comp.assault_standoff(at(1.0), at(4.9)));
    // The ring itself counts as inside -- `<= 5.0`, not `< 5.0`.
    assert!(comp.assault_standoff(at(5.0), at(5.001)));
}

/// The stand-off ignores the weapon range: it is the one predicate of the four whose tail never
/// looks at `v4`. If the range ever leaks into it, this fails.
#[test]
fn the_assault_tail_ignores_the_weapon_range() {
    let close = HexComparator::new([0.0, 0.0], [0.0, 0.0], 1);
    let long = HexComparator::new([0.0, 0.0], [0.0, 0.0], 40);
    let (a, b) = ([4.9, 0.0], [1.0, 0.0]);
    assert_eq!(close.assault_standoff(a, b), long.assault_standoff(a, b));
}

/// The `5.0` is the engine's own dword at `0x68B200`, and it is the SIDE of the comparison that
/// carries it -- a cell exactly on the ring beats one a hair outside.
#[test]
fn the_standoff_constant_is_five() {
    assert_eq!(ASSAULT_STANDOFF, 5.0);
}

/// `FixedEnemyNode` swaps its OWN comparator between the two branches of `thinkBase`: the
/// guard who spots you himself charges to the stand-off ring, the one told over the radio does
/// not leave his post.
#[test]
fn a_stationary_guard_who_sees_you_himself_uses_the_assault_comparator() {
    assert_eq!(
        LeafNode::comparator_kind(true),
        HexComparatorKind::Assault,
        "|F|thinkBase: я увидел врага! -> sub_5B30D0"
    );
    assert_eq!(
        LeafNode::comparator_kind(false),
        HexComparatorKind::Fixed,
        "|F|thinkBase: моя команда засекла врага! -> sub_5B30F0"
    );
}

/// The check recon itself asked for: a patrol and a stationary body standing the SAME
/// distance from the SAME target, choosing out of the SAME candidate list, must walk apart.
///
/// This is the one failure a formula test cannot catch. If the predicate is not really plugged
/// into the pipeline -- if both classes end up running the same `operator()` -- every unit test
/// above still passes and both bodies pick the same cell.
#[test]
fn a_patrol_and_a_stationary_body_choose_opposite_cells() {
    // The body stands at the origin; the enemy is 12 away along +x. The candidates are the real
    // pipeline's: a disc around the post, laid out on a unit grid.
    let owner = [0.0_f32, 0.0];
    let target = [12.0_f32, 0.0];
    let cells: Vec<[f32; 2]> = candidate_disc((10, 10), 6, 40, 40)
        .into_iter()
        .map(|(x, y)| [(x as f32) - 10.0, (y as f32) - 10.0])
        .collect();
    assert!(cells.len() > 20, "the disc really has candidates in it");

    // A rifle that reaches the enemy from anywhere in the disc, so the range gate abstains on
    // every pair and the tie-break -- the part that differs -- is what decides.
    let comp = HexComparator::new(owner, target, 41);

    let patrol = pick_best(&cells, |c, b| comp.prefers(HexComparatorKind::Patrol, c, b))
        .expect("a winner always exists");
    let stationary = pick_best(&cells, |c, b| comp.prefers(HexComparatorKind::Fixed, c, b))
        .expect("a winner always exists");

    assert_ne!(
        patrol, stationary,
        "the two classes must not choose the same cell"
    );
    let from_post = |cell: [f32; 2]| plane_distance(cell, owner);
    assert!(
        from_post(patrol) > from_post(stationary),
        "the patrol leaves its point ({patrol:?}), the guard stays on it ({stationary:?})"
    );
    assert!(
        from_post(stationary) == 0.0,
        "the guard's own cell is in the disc and wins outright: {stationary:?}"
    );
}

// -- M12 (P1-17): the walking classes' candidate RADIUS ---------------------------------

/// The `2*pi` sweep costs exactly `8` MP on the shipped data, and the assertion that matters is
/// the second one: the IMAGE's own built-in threshold gives `5`, not `4` and not `8`. So a port
/// that hardcoded "a full circle is 8 MP" would be recording a property of `unit_inv.txt`, not
/// of the engine.
#[test]
fn a_full_sweep_costs_eight_mp_on_shipped_data_and_five_on_the_images_own_default() {
    let shipped = 90.0_f32 * (std::f32::consts::PI / 360.0);
    assert_eq!(angle_mp(std::f32::consts::TAU, shipped), 8);
    // `0x703F64`'s built-in `0x3FC90FDA`, one ULP BELOW f32 `pi/2`.
    let image_default = f32::from_bits(0x3FC9_0FDA);
    assert_eq!(angle_mp(std::f32::consts::TAU, image_default), 5);
    // ...and the neighbouring exact `pi/2` would have given 4, which is what makes the ULP
    // matter rather than being trivia.
    assert_eq!(
        angle_mp(std::f32::consts::TAU, std::f32::consts::FRAC_PI_2),
        4
    );
}

/// `sub_5B56C0`'s own three answers: `mp < 1` short-circuits before the divide, the division is
/// signed and truncates toward zero, and a zero hex price does not fault.
#[test]
fn the_radius_is_a_signed_divide_with_the_engines_own_early_out() {
    assert_eq!(mp_radius_hexes(0, 4), 0);
    assert_eq!(mp_radius_hexes(-40, 4), 0, "`cmp edi, 1 / jge` comes first");
    assert_eq!(mp_radius_hexes(23, 4), 5);
    assert_eq!(mp_radius_hexes(3, 4), 0);
    assert_eq!(mp_radius_hexes(40, 0), 0, "the original would `#DE` here");
}

/// **The regression this whole task exists to prevent**, at the arithmetic seam.
///
/// `h_house`'s body #4: `94` MP, `4` MP per hex, a `s_service` shot priced at `56`. Without the
/// reserve it would get a radius of `23` hexes and walk out of the fight; with it the ladder
/// buys a cheaper shot and lands on `5`.
#[test]
fn the_reserve_is_what_keeps_a_patrolling_body_in_the_fight() {
    let naive = mp_radius_hexes(94, 4);
    assert_eq!(naive, 23, "this is the number that walked specops away");

    // Mode 0 = 56, mode 2 = 56/1.5 = 37, mode 1 = 56/2.5 = 22.
    let got = walk_candidate_radius(94, 8, 7, [56, 37, 22], 4);
    assert_eq!(
        got,
        WalkRadius {
            radius: 5,
            shot_reserved: true
        }
    );
    assert!(
        got.radius * 4 <= naive,
        "and by a wide margin, not by one hex: {} vs {naive}",
        got.radius
    );
}

/// The first rung already fits, so the ladder never runs: `94 - 8 - 7 - 4 = 75`, `75 / 4 = 18`.
#[test]
fn a_cheap_shot_is_reserved_at_full_price_and_the_ladder_is_skipped() {
    assert_eq!(
        walk_candidate_radius(94, 8, 7, [4, 3, 2], 4),
        WalkRadius {
            radius: 18,
            shot_reserved: true
        }
    );
}

/// All three rungs fail, so the shot reserve is handed back whole (`0x59FDF7`) and the flag says
/// so -- the body walks with everything it has and no shot held for later.
#[test]
fn an_unaffordable_shot_is_dropped_outright_after_the_third_rung() {
    // 40 MP, sweep 8, pose 7 -> 25 to play with, against a 90/60/36 shot ladder.
    let got = walk_candidate_radius(40, 8, 7, [90, 60, 36], 4);
    assert_eq!(
        got,
        WalkRadius {
            radius: 6,
            shot_reserved: false
        },
        "25 / 4 = 6, with no shot reserved at all"
    );
}

/// A body too poor even to turn round chooses NO cell, which is `sub_59FD00`'s own
/// `test eax, eax / je` -- not a radius of one.
#[test]
fn a_body_with_nothing_left_gets_no_disc_at_all() {
    let got = walk_candidate_radius(10, 8, 7, [0, 0, 0], 4);
    assert_eq!(got.radius, 0);
    assert!(candidate_disc((20, 20), got.radius, 57, 77).is_empty());
}

// -- M12 (P1-17): `AssaultHexComparator`'s two decided keys ------------------------------

/// With nothing usable in the hands every key ties and the class IS its tail -- which is what
/// the port did for all bodies before P1-17, so this pins the backward-compatible case.
#[test]
fn an_empty_handed_assault_body_is_still_exactly_the_five_metre_ring() {
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 20);
    for &(candidate, best) in &[
        ([4.0_f32, 0.0], [3.0_f32, 0.0]),
        ([9.0, 0.0], [7.0, 0.0]),
        ([4.0, 0.0], [9.0, 0.0]),
    ] {
        assert_eq!(
            comp.assault_prefers(candidate, best),
            comp.assault_standoff(candidate, best)
        );
    }
}

/// K1: a grenadier prefers the cell it can actually reach from, and only when exactly ONE of
/// the two is in reach. `strength 30 / 3.3 = 9.09`, minus `1.0`, so the reach is `8.09`.
#[test]
fn a_grenadier_decides_on_whether_the_throw_reaches_at_all() {
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 20).with_armament(
        AssaultArmament::Grenade {
            throw_distance: 30.0 / 3.3,
        },
        10.0,
    );
    // In reach vs out of reach -> the one in reach wins, whichever side it is on...
    assert!(comp.assault_prefers([8.0, 0.0], [9.0, 0.0]));
    assert!(!comp.assault_prefers([9.0, 0.0], [8.0, 0.0]));
    // ...and with BOTH in reach the key ties and the `5.0` ring decides, which prefers the
    // FARTHER of two cells inside it.
    assert!(comp.assault_prefers([4.0, 0.0], [3.0, 0.0]));
    assert_eq!(
        comp.assault_prefers([4.0, 0.0], [3.0, 0.0]),
        comp.assault_standoff([4.0, 0.0], [3.0, 0.0])
    );
}

/// K2: it is DAMAGE AT THE DISTANCE, not "in range / out of range".
///
/// `R = 40`, `W = 21` (`heavy_shot`), `damage_fall_off_factor = 10`, `ai_min_damage = 0.5`:
/// `40 - d*2.1 > 20` holds while `d < 9.52`. So the key changes hands at `9.52` -- a number
/// that appears in NO range column anywhere, which is the whole point.
#[test]
fn a_shotgunner_decides_on_damage_left_at_that_distance_not_on_range() {
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 40).with_armament(
        AssaultArmament::Firearm {
            damage: 40,
            falloff: 21.0,
        },
        10.0,
    );
    assert!(comp.assault_prefers([9.0, 0.0], [10.0, 0.0]));
    assert!(!comp.assault_prefers([10.0, 0.0], [9.0, 0.0]));
    // The crossing point is `9.52` and NOT this comparator's own `range` (`40`, `39` after
    // `effective_range`), which is what "not an effective-range test" means concretely: two
    // cells the range gate calls identical are split by this key.
    assert!(comp.assault_prefers([8.0, 0.0], [11.0, 0.0]));
    assert!(!comp.assault_prefers([11.0, 0.0], [8.0, 0.0]));
    // Both still worth shooting from -> the key ties and the ring decides, and INSIDE the ring
    // the ring prefers the FARTHER cell -- the opposite habit to the key's.
    assert!(comp.assault_prefers([4.0, 0.0], [3.0, 0.0]));
    assert!(!comp.assault_prefers([3.0, 0.0], [4.0, 0.0]));
}

/// A cartridge with no falloff forces BOTH K2 flags to `1` (`0x5B3366 jnp 0x5B34BC`), i.e. a
/// tie -- so 58 of the 61 shipped cartridges leave the ring in charge.
///
/// This is the assertion to read first if key K2 ever looks like it "does nothing".
#[test]
fn a_cartridge_with_no_falloff_ties_the_key_and_leaves_the_ring_in_charge() {
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 40).with_armament(
        AssaultArmament::Firearm {
            damage: 40,
            falloff: 0.0,
        },
        10.0,
    );
    for &(candidate, best) in &[([9.0_f32, 0.0], [10.0_f32, 0.0]), ([4.0, 0.0], [3.0, 0.0])] {
        assert_eq!(
            comp.assault_prefers(candidate, best),
            comp.assault_standoff(candidate, best)
        );
    }
}

/// The behaviour the recon report asked for by eye, asserted instead: a pistol and a rifle at
/// the same stand-off do NOT stop in the same place, because the pistol's damage falls off
/// four times faster.
#[test]
fn a_pistol_and_a_rifle_stop_at_different_distances() {
    let cells: Vec<[f32; 2]> = (1_i8..=20).map(|x| [f32::from(x), 0.0]).collect();
    let armed = |damage, falloff| {
        HexComparator::new([0.0, 0.0], [0.0, 0.0], 40)
            .with_armament(AssaultArmament::Firearm { damage, falloff }, 10.0)
    };
    let pick = |comp: HexComparator| {
        pick_best(&cells, |c, b| {
            comp.prefers(HexComparatorKind::Assault, c, b)
        })
        .expect("a winner always exists")
    };
    let pistol = pick(armed(20, 21.0));
    let rifle = pick(armed(60, 5.0));
    assert!(
        pistol[0] < rifle[0],
        "the pistol must close in: pistol {pistol:?} vs rifle {rifle:?}"
    );
}

/// The filter drops exactly the cells the pass field never reached, and its `strict` flag is a
/// declared no-op -- passing `true` must not remove anything extra, because what `+52` means
/// has not been read.
#[test]
fn the_filter_keeps_the_reachable_cells_and_strict_changes_nothing_yet() {
    let cells = [(1_usize, 1_usize), (2, 2), (3, 3)];
    let reachable = |cell: (usize, usize)| cell.0 != 2;
    assert_eq!(
        keep_reachable(&cells, reachable, false),
        vec![(1, 1), (3, 3)]
    );
    assert_eq!(
        keep_reachable(&cells, reachable, true),
        keep_reachable(&cells, reachable, false),
        "`+52` is unread, so `strict` must not invent a rejection"
    );
}

// PatrolEnemyNode (`sub_59F910`) --------------------------------------

/// Спека §2.2: «Патруль — НЕ Fixed с флагом». Из любого состояния, на любые входы,
/// машина не выдаёт ни sweep'а (LookRound у патруля нет), ни возврата на пост
/// (Return2Base тоже нет) — и всегда остаётся в своей таблице.
#[test]
fn the_patrol_machine_never_sweeps_and_never_walks_home() {
    const ALL_PATROL: [PatrolState; 8] = [
        PatrolState::Patrol,
        PatrolState::Attack,
        PatrolState::WeaponSearch,
        PatrolState::ThingTake,
        PatrolState::WeaponTake,
        PatrolState::Cure,
        PatrolState::Pursuit,
        PatrolState::Stopped,
    ];
    for bits in 0_u32..256 {
        let make = || {
            inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = bits & 1 != 0;
                i.has_grenade = bits & 2 != 0;
                i.target_found = bits & 4 != 0;
                i.aimed_at_target = bits & 8 != 0;
                i.shot_at = bits & 16 != 0;
                i.enemy_reported = bits & 32 != 0;
                i.wounded_ally = (bits & 64 != 0).then_some(3);
                i.has_medikit = bits & 128 != 0;
                i.target_hex = Some(9);
            })
        };
        for start in ALL_PATROL {
            let mut node = PatrolNode::new();
            node.set_state(start);
            node.set_patrol_target(Some(5));
            node.set_patient(Some(3));
            node.tick(&make());
            assert!(
                ALL_PATROL.contains(&node.state()),
                "{start:?} on bits {bits} left the table"
            );
            if start != PatrolState::Stopped {
                assert_ne!(
                    // LookRound/Return2Base в enum патруля не существуют — само
                    // перечисление и есть проверка; здесь ловим обратную регрессию:
                    // ни один обработчик сам не ставит стоп (его пишет только слот 8).
                    node.state(),
                    PatrolState::Stopped,
                    "{start:?} on bits {bits} stopped itself"
                );
            }
        }
    }
}

/// thinkPatrol: гейт вооружённости — «нет гранаты И нет годного оружия» (5B7900+5B77E0);
/// одни гранаты вооружают, охотиться не идём.
#[test]
fn a_grenade_alone_keeps_the_patrol_from_weapon_hunting() {
    let mut grenade_only = PatrolNode::new();
    grenade_only.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = false;
        i.has_grenade = true;
        i.target_found = false;
    }));
    assert_eq!(grenade_only.state(), PatrolState::Patrol);

    let mut unarmed = PatrolNode::new();
    unarmed.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = false;
        i.has_grenade = false;
    }));
    assert_eq!(
        unarmed.state(),
        PatrolState::WeaponSearch,
        "надо искать пушку!"
    );
}

/// thinkPatrol: «нужно лечить» — раненый + аптечка; снятие пациента, когда мир больше
/// не называет его раненым или аптечки нет.
#[test]
fn the_patrol_cure_gate_needs_ally_and_medikit_and_releases_the_patient() {
    let mut node = PatrolNode::new();
    node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.wounded_ally = Some(7);
        i.has_medikit = true;
    }));
    assert_eq!(node.state(), PatrolState::Cure);
    assert_eq!(node.patient(), Some(7));

    // thinkCure: пациент выздоровел (мир молчит) -> снять, state 0.
    node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.has_medikit = true;
    }));
    assert_eq!(node.state(), PatrolState::Patrol);
    assert_eq!(node.patient(), None, "+56 = 0");

    // thinkCure: аптечка кончилась -> тот же выход, пациент не берётся.
    let mut no_kit = PatrolNode::new();
    no_kit.set_state(PatrolState::Cure);
    no_kit.set_patient(Some(7));
    no_kit.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.wounded_ally = Some(7);
        i.has_medikit = false;
    }));
    assert_eq!(no_kit.state(), PatrolState::Patrol);
    assert_eq!(no_kit.patient(), None);
}

/// thinkThingTake: предмет классов 35 переписывает точку (+80/+84) и уводит в сбор;
/// код 7 не меняет состояние (точка сбора переживает ход).
#[test]
fn the_patrol_rally_survives_out_of_move_points_but_not_empty_ground() {
    let mut node = PatrolNode::new();
    node.set_state(PatrolState::ThingTake);
    node.set_patrol_target(Some(400));
    let ticked = node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.interrupt = Interrupt::OutOfMovePoints;
    }));
    assert_eq!(node.state(), PatrolState::ThingTake, "код 7: только фаза 3");
    assert!(ticked.turn_spent);

    // Пустая земля (item_site None, точки нет) -> state 0.
    let mut done = PatrolNode::new();
    done.set_state(PatrolState::ThingTake);
    done.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
    }));
    assert_eq!(done.state(), PatrolState::Patrol);
}

/// thinkAttack патруля: цель скрылась — ПОГОНЯ по последней позиции, не «на базу»
/// (у класса такого состояния нет вовсе).
#[test]
fn a_patrol_losing_the_target_chases_instead_of_walking_home() {
    let mut node = PatrolNode::new();
    node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = true;
        i.target_hex = Some(200);
    }));
    assert_eq!(node.state(), PatrolState::Attack);
    let ticked = node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
    }));
    assert_eq!(node.state(), PatrolState::Pursuit);
    assert_eq!(node.patrol_target(), Some(200), "+80/+84 = +92/+96");
    assert!(!ticked.turn_spent, "фаза 2 — ход продолжается");
}

/// Слоты стопа vtable `0x6960B8`: `sub_59FAC0` пишет 7 (6 занята thinkPursuit),
/// `sub_59FB00` отвечает `state == 7 && activity == 0`.
#[test]
fn the_patrol_stop_slot_writes_seven_not_six() {
    let mut node = PatrolNode::new();
    node.stop();
    assert_eq!(node.state(), PatrolState::Stopped);
    assert!(node.is_stopped(false));
    assert!(
        !node.is_stopped(true),
        "активность ещё играет — не «остановлен»"
    );
}
