//! Тесты стороны ИИ: патруль, гражданский, шок и паника.

use super::*;

/// A patrolling body with nothing to attack WALKS -- that is its turn. A `fixed` body in
/// the same position stands still, which is the difference the two behaviours are named for.
#[test]
fn a_patrolling_body_walks_when_it_has_nothing_to_attack() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.wandered, vec![1]);
    assert!(tick.done, "one patrol leg is the whole turn");

    // The same body without the patrol flag stands still.
    let mut fixed = FakeWorld::armed_and_aimed(&[1], 9);
    fixed.sensed.entry(1).and_modify(|s| s.target = None);
    let mut fixed_side = AiSide::new(2);
    let fixed_tick = fixed_side.tick(&mut fixed);
    assert_eq!(fixed_tick.acted, None);
    assert!(fixed.wandered.is_empty(), "a fixed body does not patrol");
}

/// M9: **the patrol point survives across turns.** `thinkPatrol` keeps it in the node
/// (`+80/+84`) and only draws a new one once the body is standing on it -- which is the whole
/// difference between a body walking somewhere and a body wandering the map at random, the
/// symptom the live `r3` run showed.
#[test]
fn the_patrol_point_is_drawn_once_and_walked_to_until_the_body_arrives() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.next_draw = 42;
    let mut side = AiSide::new(2);

    // Turn one: nothing stored, so the body draws `42` and walks toward it.
    side.tick(&mut world);
    assert_eq!(world.draws, vec![1], "the first turn draws");
    assert_eq!(world.walked_to, vec![(1, 42)]);

    // Turns two and three: still short of `42`, so it must NOT draw again -- it walks to the
    // SAME point. A fresh draw here is exactly the pre-M9 behaviour.
    world.next_draw = 77;
    for _ in 0..2 {
        side.begin_turn();
        side.tick(&mut world);
    }
    assert_eq!(world.draws, vec![1], "a body en route must not draw again");
    assert_eq!(world.walked_to, vec![(1, 42), (1, 42), (1, 42)]);

    // Arrived: standing on the stored point is what makes it draw the next one.
    world.stands_on.insert(1, 42);
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(world.draws, vec![1, 1], "arriving draws a new point");
    assert_eq!(world.walked_to.last(), Some(&(1, 77)));
}

/// M9: an unreachable point is put back rather than ending the patrol for good -- the
/// original's empty-route case writes the body's own position into `+80/+84`.
#[test]
fn an_unreachable_patrol_point_is_cleared_so_the_next_turn_draws_again() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.next_draw = 42;
    world.unreachable.insert(42);
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, None, "no walk was queued");
    assert!(tick.done, "the turn still ends");

    // Nothing was stored, so the next turn draws afresh instead of retrying `42` forever.
    world.next_draw = 77;
    world.unreachable.clear();
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(world.draws, vec![1, 1]);
    assert_eq!(world.walked_to, vec![(1, 77)]);
}

/// A walk interrupt on a SIGHTING retakes the played-out turn. The patrol leg
/// marks its body played out the moment the walk is queued; the engine's `OpponentViewDrv`
/// (`sub_5C0F20` -> code 5) then stops that walk mid-route and the node RETAKES the turn
/// (`[ДИЗ sub_59CEB0`/`sub_5A00D0`: codes 4/5 -> фаза 1]) -- chooses the target afresh and
/// fires, all in the same turn. Until the sighting arrived, the side asks the body nothing:
/// that is the defect the owner's `td.log` turn 14 shows.
#[test]
fn a_walk_interrupt_on_a_sighting_retakes_a_played_out_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert!(tick.done, "the leg played the turn out");
    assert!(world.fired.is_empty(), "there was nothing to shoot at");

    // The control: no sighting, the side asks the spent body NOTHING.
    side.tick(&mut world);
    assert!(
        world.wandered.len() + world.fired.len() == 1,
        "a spent body is not asked again: {:?} / {:?}",
        world.wandered,
        world.fired
    );

    // The sighting stops the walk and names the enemy; the SAME turn retakes: the body is
    // unspent, sees its target (the world changed under the walk) and fires.
    world.walk_interrupts.insert(1, 9);
    world.sensed.entry(1).and_modify(|s| s.target = Some(9));
    let retaken = side.tick(&mut world);
    assert_eq!(retaken.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert_eq!(world.fired, vec![(1, 9)]);
    assert!(
        !retaken.done,
        "a retaken turn is not played out -- the side keeps ticking"
    );
    assert!(
        world.walk_interrupts.is_empty(),
        "the sighting was consumed, not kept"
    );
}

/// M9: `randomNPC(<n>)` walks -- and it draws through the CIVILIAN draw, carrying its spread,
/// not through the patrol one. Before M9 these bodies were handed a combat leaf, saw "no
/// weapon", went to `thinkWeaponSearch` and never came out.
#[test]
fn a_random_npc_walks_its_own_square_and_never_enters_the_combat_leaf() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        // A civilian carries no weapon, which is precisely what used to strand it.
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.civilian_draws,
        vec![1],
        "it must take its point from its own `CheckPoints` object"
    );
    assert!(
        world.draws.is_empty(),
        "a civilian must not use the patrol pass-field draw"
    );
    assert_eq!(world.walked_to, vec![(1, 55)]);

    // M12 (P1-12): the walk does NOT end the turn. `sub_599020` writes state `5` and returns
    // `0`, so the dispatcher leaves the loop without ever reaching its case `1` -- the one
    // place `*a2 = 1` is written. Until the node landed, this port declared a civilian played
    // out after exactly one action per turn, which no node of the engine does.
    assert!(!tick.done);
    assert_eq!(
        side.node_of(1).map(Node::state),
        Some(NodeState::Civilian(CivilianState::Arrived))
    );

    // Standing on the point: `sub_598A00` queues the turn onto the point's own heading...
    world.stands_on.insert(1, 55);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::CivilianTurn { body: 1 }));
    assert_eq!(world.civilian_turns, vec![(1, 1.0)]);
    assert!(
        !tick.done,
        "...and still returns 0, so the turn is not over"
    );

    // ...and the frame after that runs case `1`, which is what plays the turn out.
    let tick = side.tick(&mut world);
    assert!(tick.done);
    assert_eq!(tick.fraction, 1.0);

    // And it never touched the combat machine: no leaf was left parked in `WeaponSearch`.
    assert_ne!(side.state_of(1), Some(State::WeaponSearch));
}

/// M12 (P1-12): the observer, end to end -- a hit parked on the body is handed to the node in
/// `tick` and the machine runs along the stored vector instead of walking its route.
///
/// This is the wiring the whole task rests on: without it the eleven states are unreachable
/// past the walking one, because being shot is a civilian's ONLY sense.
#[test]
fn a_hit_delivered_through_the_world_sends_the_civilian_running() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    world.flee_cell = Some(70);
    world.civilian_hits.insert(
        1,
        CivilianAttacker {
            faction: 4,
            away: [0.0, -1.0, 0.0],
            weapon_nearby: false,
        },
    );
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.walked_to,
        vec![(1, 70)],
        "it ran to the projected cell, not to its route point 55"
    );
    // M12 wave 2: and "ran" is literal -- `sub_598AB0` calls `sub_545F70(.., 1)` on delivery,
    // which is this port's own `set_gait`. The seam is asked BEFORE the machine ticks.
    assert_eq!(
        world.gaits,
        vec![(1, Gait::Run)],
        "the hit put the body into a run through the world's gait seam"
    );
    // `sub_5993A0` left the node in state `1` and returned `0`, so the body still holds its
    // turn; the frame after is the one that plays it out. (In a live scene that frame comes
    // after the walk has finished, because `previous_action_busy` holds the body off.)
    assert!(side.tick(&mut world).done);

    // ...and the hit was consumed exactly once: the next turn it is back to wandering.
    side.begin_turn();
    world.walked_to.clear();
    side.tick(&mut world);
    assert_eq!(world.walked_to, vec![(1, 55)]);
}

/// M9: `indifferent`/`fixednpc` hand the turn straight back -- `sub_59AA50` and `sub_59A9B0`
/// have no walk in them at all.
#[test]
fn an_indifferent_body_ends_its_turn_without_moving_or_drawing() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Still);
    });
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, None, "it does nothing at all");
    assert!(tick.done, "and its turn is over immediately");
    assert!(world.civilian_draws.is_empty());
    assert!(world.walked_to.is_empty());
    // A body reporting a full fraction is what keeps the progress bar honest.
    assert_eq!(tick.fraction, 1.0);
}

/// M12: `CivilianNode::tick`'s own preamble gate. Out of combat the eleven-state switch is not
/// entered at all -- the node reports the turn played out and returns `1.0` without touching a
/// field -- and the civilian path used to skip past that gate and walk anyway.
///
/// `assert_ne!` on the walk, because "did not act this frame" and "did not walk" are different
/// answers and only the second is the engine's.
#[test]
fn a_civilian_does_not_walk_when_the_combat_gate_is_shut() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.in_combat = false;
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_ne!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(tick.acted, None);
    assert!(world.civilian_draws.is_empty(), "it must not even draw");
    assert!(world.walked_to.is_empty());
    assert!(tick.done, "\"*a2 = 1\" -- the turn is declared played out");
    assert_eq!(tick.fraction, 1.0, "\"return 1.0\"");
}

/// ...and with the gate open the very same body walks, so the test above is pinning the gate
/// and not some other refusal.
#[test]
fn the_same_civilian_walks_once_the_combat_gate_is_open() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.in_combat = true;
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    let mut side = AiSide::new(8);

    assert_eq!(side.tick(&mut world).acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.civilian_draws, vec![1]);
}

/// A patrolling body that SEES somebody attacks instead of patrolling.
#[test]
fn a_patrolling_body_with_a_target_attacks_instead() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.patrols = true);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert!(world.wandered.is_empty(), "a target beats a patrol leg");
}

/// Nowhere to patrol to: the body simply spends its turn standing, without asking again every
/// frame.
#[test]
fn a_patrolling_body_with_nowhere_to_go_still_ends_its_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.refuse_wander.insert(1);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, None);
    assert!(tick.done);
    assert!(!tick.exhausted);
}

/// A body in SHOCK loses the rest of its turn where it stands, and its tree is left
/// untouched -- panic replaces the driver in the original, it does not feed the tree.
#[test]
fn a_body_in_shock_loses_its_turn_without_thinking() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
    assert!(tick.done);
    assert!(world.fired.is_empty(), "a frozen body must not shoot");
    assert_eq!(side.state_of(1), None, "its leaf must not have been ticked");
}

/// A PANICKING body runs from its target instead of firing at it, even with a clear shot.
#[test]
fn a_panicking_body_flees_instead_of_firing() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Flee { body: 1, from: 9 }));
    assert_eq!(world.fled, vec![(1, 9)]);
    assert!(
        world.fired.is_empty(),
        "fleeing must beat a clear line of fire"
    );
}

/// Nowhere to run: the body loses the turn rather than being asked every frame forever.
#[test]
fn a_cornered_panicking_body_gives_up_its_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
    world.refuse_flee.insert(1);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(tick.done);
}

/// BERSERK is not a special case of acting: it fires exactly like a calm body. Pinned so the
/// arm cannot be quietly folded into the fleeing one.
#[test]
fn a_berserk_body_attacks_like_a_calm_one() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Berserk);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert!(world.fled.is_empty(), "berserk is not flight");
}
