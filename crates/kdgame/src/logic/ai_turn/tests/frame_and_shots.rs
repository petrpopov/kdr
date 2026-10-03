//! Тесты стороны ИИ: кадр хода, выстрел, граната, выбор клетки стрельбы.

use super::*;

/// Out of combat a side plays out without acting at all -- the combat gate of
/// `sub_59CCE0`, which is what a computer side did before any tree existed.
///
/// «один кадр» стало «по кадру на ребёнка»: полный кадр получает
/// только курсорный ребёнок (`sub_596870`), и каждый из трёх сдаёт ход своим тиком.
#[test]
fn out_of_combat_a_side_plays_out_in_one_frame_without_acting() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3], 9);
    world.in_combat = false;
    let mut side = AiSide::new(2);
    for frame in 1..4 {
        let tick = side.tick(&mut world);
        assert_eq!(
            tick.acted, None,
            "frame {frame}: nothing may be fired out of combat"
        );
        assert_eq!(
            tick.fraction,
            frame as f32 / 3.0,
            "frame {frame}: one more child has landed its weight"
        );
    }
    let tick = side.tick(&mut world);
    assert!(tick.done, "три ребёнка — три кадра, ход доигран");
    assert_eq!(tick.fraction, 1.0);
    assert_eq!(side.spent_count(), 3);
    assert!(world.fired.is_empty(), "nothing may be fired out of combat");
}

/// A side with no bodies is done immediately, and its fraction is zero rather than a division
/// by zero.
#[test]
fn an_empty_side_is_done_and_reports_zero() {
    let mut world = FakeWorld {
        in_combat: true,
        ..Default::default()
    };
    let mut side = AiSide::new(8);
    let tick = side.tick(&mut world);
    assert!(tick.done);
    assert_eq!(tick.fraction, 0.0);
    assert!(!tick.exhausted);
}

/// In combat exactly ONE body acts per frame, and the bodies take their turns in order.
///
/// «кто действует» решает КУРСОР (`sub_596870`), а не «первое
/// несыгравшее тело»: кадр отдаётся `order[cursor]`, и следующий ребёнок получает кадр
/// только после того, как курсорный сообщил «отходил». Поэтому кадр, на котором тело 4
/// доигрывает (кончились очки), кадра телу 7 уже не приносит — оно играет следующим.
#[test]
fn one_body_acts_per_frame_and_they_go_in_order() {
    let mut world = FakeWorld::armed_and_aimed(&[4, 7], 9);
    let mut side = AiSide::new(2);

    let first = side.tick(&mut world);
    assert_eq!(first.acted, Some(Act::Fire { body: 4, target: 9 }));
    assert_eq!(world.fired, vec![(4, 9)]);
    assert!(!first.done, "a body with MP left holds the turn");
    assert_eq!(side.cursor(), 0, "body 4 is still the cursor child");

    // Body 4 runs out of move points: ITS frame plays it out, and the cursor moves on.
    world.sensed.entry(4).and_modify(|s| s.can_act = false);
    let second = side.tick(&mut world);
    assert_eq!(
        world.fired,
        vec![(4, 9)],
        "the played-out frame fires nothing and nobody else's"
    );
    assert!(!second.done);
    assert_eq!(side.cursor(), 1, "the cursor passed body 4");
    assert_eq!(side.completed_weight(), 1.0, "slot4 = 1.0 landed");

    // Body 7's frame.
    let third = side.tick(&mut world);
    assert_eq!(third.acted, Some(Act::Fire { body: 7, target: 9 }));
    assert_eq!(world.fired, vec![(4, 9), (7, 9)]);
    assert!(!third.done);

    // Both out of points: body 7's played-out frame finishes the side.
    world.sensed.entry(7).and_modify(|s| s.can_act = false);
    let fourth = side.tick(&mut world);
    assert!(fourth.done);
    assert_eq!(fourth.acted, None);
    assert_eq!(world.fired.len(), 2, "a played-out side fires nothing");
    assert_eq!(side.cursor(), 2, "cursor == хвост");
    assert_eq!(side.still_holding(), vec![]);
}

/// A body with nothing to attack sweeps -- three `RotateActivity` legs -- and THEN its
/// turn is over. Before this it sat in `LookRound` without acting and without playing out,
/// which is what stalled a live run's enemy side into the frame budget.
#[test]
fn a_body_with_no_target_sweeps_three_legs_and_then_plays_out() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
        s.at_home = true;
    });
    let mut side = AiSide::new(2);

    // `thinkBase`'s retry counter runs over TURNS, not frames: each retry declares the turn
    // played out ("еще не время обернуться"), so the body has to be handed whole turns before
    // it gives up and looks around.
    // M9: the original increments BEFORE comparing (`++counter >= 3`), so two turns are idle
    // and the THIRD is the sweep -- `RETRY_LIMIT` turns in total, not `RETRY_LIMIT + 1`.
    for _ in 0..crate::logic::ai_node::RETRY_LIMIT {
        side.tick(&mut world);
        side.begin_turn();
    }
    assert_eq!(side.state_of(1), Some(State::LookRound));

    // Leg `0` is queued on the very frame the node ENTERS the sweep -- that frame is the last
    // one of the loop above, which is why the journal is checked rather than a fresh loop.
    assert_eq!(world.swept, vec![(1, 0)]);

    // Legs `1` and `2` follow, one per frame, and then the node leaves for `Base`.
    let mut done = false;
    for _ in 0..8 {
        let tick = side.tick(&mut world);
        if side.state_of(1) == Some(State::Base) {
            done = tick.done;
            break;
        }
    }
    assert_eq!(
        world.swept,
        vec![(1, 0), (1, 1), (1, 2)],
        "three legs, in the engine's order, once each"
    );
    assert_eq!(side.state_of(1), Some(State::Base));
    assert!(done, "the sweep finished, so the side has played out");
}

/// A body that cannot turn at all does not hold the turn open -- the arm that stalled the live
/// run is closed on both sides.
#[test]
fn a_body_that_cannot_sweep_ends_its_turn_instead_of_holding_it() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
        s.at_home = true;
    });
    world.refuse_sweep.insert(1);
    let mut side = AiSide::new(2);

    // Three turns raise the counter to `RETRY_LIMIT`; the FOURTH is the one that reads it and
    // leaves for the sweep.
    for _ in 0..=crate::logic::ai_node::RETRY_LIMIT {
        side.tick(&mut world);
        side.begin_turn();
    }
    assert_eq!(side.state_of(1), Some(State::LookRound));

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(tick.done, "a body that cannot sweep must not hold the turn");
    assert!(world.swept.is_empty());
}

/// The angle gate. A body with a clear line of fire that is LOOKING THE WRONG WAY turns
/// first -- `thinkAttack` queues a `RotateActivity` instead of the shot.
#[test]
fn a_body_not_turned_onto_its_target_turns_before_it_fires() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.turned_onto_target = false);
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Turn { body: 1, target: 9 }));
    // The shot did NOT happen this frame, even though the line of fire was clear.
    assert!(world.fired.is_empty());
    assert_eq!(world.turned, vec![(1, 9)]);
}

/// ...and once it IS turned, the same body fires rather than turning again.
#[test]
fn a_turned_body_fires_and_does_not_turn_again() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert_eq!(world.fired, vec![(1, 9)]);
    assert!(
        world.turned.is_empty(),
        "a body already on target must not queue a rotation"
    );
}

/// The gate is checked BEFORE the line of fire, not after: a body that is neither turned nor
/// able to fire turns, rather than falling through to the approach.
#[test]
fn the_angle_is_checked_before_the_line_of_fire() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.turned_onto_target = false;
        s.aimed_at_target = false;
    });
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Turn { body: 1, target: 9 }));
    // Not the approach -- that is the branch this one is ordered ahead of.
    assert!(world.approached.is_empty());
}

/// With no line of fire an ASSAULT body walks toward its target instead of shooting -- the
/// engine's own "|A|thinkAttack: подойдем поближе".
#[test]
fn an_assault_body_without_a_line_of_fire_approaches_instead() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| {
        s.aimed_at_target = false;
        s.assault = true;
    });
    let mut side = AiSide::new(2);
    // `thinkFixed` spends the first frame putting the node into `thinkAttack` -- see
    // `AssaultNode::tick_fixed`, which reproduces the engine's own "sets state 2 and then keeps
    // thinking". The approach is what the frame AFTER that does.
    side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Attack));
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 5 }));
    assert!(world.fired.is_empty());
    assert_eq!(world.approached, vec![(1, 5)]);
}

/// (b): ОТКАЗ выстрела при живом маршруте — то же «подойдем поближе»: первый
/// отказ честно падает к подходу, ход не сдаётся.
#[test]
fn a_first_refused_shot_still_approaches_instead_of_giving_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.refuse_fire.insert(1);
    world.sensed.entry(1).and_modify(|s| {
        s.assault = true;
        s.route_to_target = true;
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world); // thinkFixed -> Attack
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 5 }));
    assert_eq!(world.approached, vec![(1, 5)]);
}

/// (b): повторный отказ выстрела В ТОМ ЖЕ ХОДУ — ход сдан. Прежнее падение к
/// `None` держало кадр до сторожа бюджета и складывало ходы в живой цикл «топчется
/// туда-сюда» (Лорис на h_house).
#[test]
fn a_second_refused_shot_in_one_turn_gives_the_turn_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.refuse_fire.insert(1);
    world.sensed.entry(1).and_modify(|s| {
        s.assault = true;
        s.route_to_target = true;
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world); // thinkFixed -> Attack
    side.begin_turn();
    let first = side.tick(&mut world);
    assert_eq!(first.acted, Some(Act::Approach { body: 1, target: 5 }));
    // Кадр после подхода: выстрел отказывает ВТОРОЙ раз за ход.
    let second = side.tick(&mut world);
    assert_eq!(second.acted, Some(Act::GaveUp { body: 1 }));
    assert!(
        second.done,
        "сдавший ход тело не держит: сторона должна доиграться"
    );
}

/// M12: **the same setup on a FIXED body must not produce a walk at the target.**
///
/// `sub_59CEB0`'s code-`1` branch ("нет линии огня - добавляем врага в список игнорирования")
/// contains no routing call at all; its only two routing calls (`0x0059d353 call 0x55c2e0` and
/// `0x0059d36a call 0x5b81b0`) sit inside the comparator block, which walks to a chosen CELL
/// and not to the enemy. The straight approach this port used to give the fixed class was
/// invented, and this test fails the moment it comes back.
#[test]
fn a_fixed_body_never_walks_at_its_target() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| {
        s.aimed_at_target = false;
        s.route_to_target = true;
        s.assault = false;
    });
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_ne!(
        tick.acted,
        Some(Act::Approach { body: 1, target: 5 }),
        "FixedEnemyNode has no walk-at-the-target anywhere in thinkAttack"
    );
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(world.approached.is_empty());
}

/// Гранатная ветка thinkAttack штурмовика (`5A5B10:375-381`) — гейт прошёл
/// (`sub_5B7900` && (`v79 == 0` || `sub_5B4310`)) → бросок, а не выстрел и не сближение.
#[test]
fn an_assault_grenadier_throws_when_the_gate_passes() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| {
        s.aimed_at_target = false; // как в живой сцене: бросок не ждёт ствольной наводки
        s.assault = true;
    });
    world.grenade_armed.insert(1);
    let mut side = AiSide::new(2);
    side.tick(&mut world); // thinkFixed -> Attack
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 5 }));
    assert_eq!(
        world.grenade_asked,
        vec![1],
        "гейт спрошен ровно раз за кадр"
    );
    assert_eq!(world.fired, vec![(1, 5)], "бросок — это следующий fire");
    assert!(
        world.approached.is_empty(),
        "сближения при живой гранате нет"
    );
}

/// ...а провал ГЕЙТА (`v79 != 0` и граната никого второго не накрывает) — честное падение
/// к обычному выстрелу тем же кадром; `sub_5B77E0`-хвост вернул оружие в руки.
#[test]
fn a_failed_grenade_gate_falls_through_to_the_shot() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| {
        s.assault = true;
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 5 }));
    assert_eq!(world.grenade_asked, vec![1]);
    assert_eq!(world.fired, vec![(1, 5)]);
}

/// Гейт прошёл, но бросок не состоялся (`sub_5B71A0 == 0`, в т.ч. «небезопасно»
/// `sub_5B5E50`) — `*(this+12) = 3`: ход сдан, к выстрелу/сближению ветка НЕ падает.
#[test]
fn a_refused_throw_ends_the_assault_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| {
        s.assault = true;
    });
    world.grenade_armed.insert(1);
    world.refuse_fire.insert(1);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(tick.holding == 0, "фаза 3 — тело сыграло");
    assert!(world.approached.is_empty());
}

/// Фиксированный лист гранатной ветки не имеет вовсе (`sub_59CEB0` её не зовёт) —
/// гейту его не спрашивают.
#[test]
fn a_fixed_body_is_never_asked_for_the_grenade_gate() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    let mut side = AiSide::new(2);
    let _ = side.tick(&mut world);
    let _ = side.tick(&mut world);
    assert!(world.grenade_asked.is_empty());
    assert_eq!(world.fired.len(), 2, "стреляет как стрелял");
}

/// M12: a fixed body DOES walk -- to the cell `FixedHexComparator` picked.
///
/// P1-11 moved this to the SECOND turn, which is where the engine has it: on the turn a target
/// first appears the choice belongs to `thinkBase` (`sub_59D950`), and `thinkBase` skips it
/// entirely when the body can already hit from where it stands. `thinkAttack`'s own block --
/// the one this test is about, the one that always uses `sub_5B30F0` -- runs on the turns after
/// that. See `AiSide::comparator_for`.
#[test]
fn a_fixed_body_walks_to_the_cell_its_comparator_chose() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert!(world.reposition_calls.is_empty(), "it can hit from here");
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Reposition { body: 1, target: 5 }));
    assert_eq!(world.reposition_calls, vec![(1, 5)]);
    assert_eq!(world.reposition_kinds, vec![HexComparatorKind::Fixed]);
    assert_eq!(
        world.fired.len(),
        1,
        "one shot on the first turn, and the cell chosen before the second's"
    );
}

/// ...and on the turn the target FIRST appears it is `thinkBase` that chooses, with the
/// comparator its own branch picked -- but only if the body cannot already hit.
#[test]
fn the_first_turn_of_a_fight_is_think_bases_choice_and_only_when_it_cannot_shoot() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.target_in_weapon_range = false);
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Reposition { body: 1, target: 5 }));
    assert_eq!(
        world.reposition_kinds,
        vec![HexComparatorKind::Assault],
        "|F|thinkBase: я увидел врага! -> sub_5B30D0"
    );
}

/// `sub_5B6130` -- a guard that can already hit does not leave its post, and the turn's one
/// opportunity is spent all the same, so `thinkAttack` does not choose in the same turn either.
#[test]
fn a_guard_that_can_already_shoot_never_chooses_a_cell_that_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);
    assert_eq!(
        side.tick(&mut world).acted,
        Some(Act::Fire { body: 1, target: 5 })
    );
    assert_eq!(
        side.tick(&mut world).acted,
        Some(Act::Fire { body: 1, target: 5 })
    );
    assert!(
        world.reposition_calls.is_empty(),
        "thinkBase set the phase to 2, so thinkAttack's block is closed for this turn"
    );
}

/// ...and only ONCE per turn -- the engine's block is gated on `*(this+12) == 1` and the block
/// itself writes `2` there. A second frame of the same turn shoots instead of asking again.
#[test]
fn the_firing_cell_is_chosen_once_per_turn_and_again_after_it_ends() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    // Out of range, so `thinkBase` really does choose on the first turn.
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.target_in_weapon_range = false);
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);

    assert_eq!(
        side.tick(&mut world).acted,
        Some(Act::Reposition { body: 1, target: 5 })
    );
    side.tick(&mut world);
    assert_eq!(world.reposition_calls, vec![(1, 5)], "asked exactly once");

    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(
        world.reposition_calls,
        vec![(1, 5), (1, 5)],
        "a new turn re-opens the choice"
    );
    assert_eq!(
        world.reposition_kinds,
        vec![HexComparatorKind::Assault, HexComparatorKind::Fixed],
        "thinkBase chose the first, thinkAttack the second"
    );
}

/// A comparator that picks the cell the body already occupies is not a failure: the engine's
/// `jne` is simply not taken and the pass falls through to turning and shooting in the SAME
/// frame. So a refused reposition must still let the body fire that frame.
#[test]
fn staying_on_the_chosen_cell_falls_straight_through_to_the_shot() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    let mut side = AiSide::new(2);
    // Turn one is `thinkBase`'s; `thinkAttack`'s own block opens on turn two.
    side.tick(&mut world);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(world.reposition_calls, vec![(1, 5)], "it WAS asked");
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 5 }));
}

/// An assault body is never asked where to stand: its own comparator's body is unread, so
/// wiring it to the fixed one would be an invention. `assert_ne!`-grade, because "asked and
/// refused" and "not asked" look identical from the act alone.
#[test]
fn an_assault_body_is_never_asked_for_a_firing_cell() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| s.assault = true);
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);
    // Same two-frame shape as the approach test above: frame one only puts the node in
    // `thinkAttack`.
    side.tick(&mut world);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert!(
        world.reposition_calls.is_empty(),
        "the step that would call it, sub_5A5730, is unread -- see Inputs::repositioning"
    );
    assert_ne!(tick.acted, Some(Act::Reposition { body: 1, target: 5 }));
}

/// P1-11/P1-17: the classes must ask for different things, and one of the four must not be
/// asked at all. If the wiring ever collapses to one answer, every formula test still passes
/// and this is the only thing that fails.
#[test]
fn each_leaf_class_asks_for_its_own_comparator() {
    let cases = [
        // (patrols, tech, expected)
        (false, false, Some(HexComparatorKind::Assault)),
        // P1-17: `patrol` -> `sub_5B31A0`, `patroltech` -> `sub_5B31C0`. Both were `None`
        // while the candidate set was believed undecodable; it is `sub_5B47D0` on the CURRENT
        // cell with the radius of `ai_node::walk_candidate_radius`.
        (true, false, Some(HexComparatorKind::Patrol)),
        (true, true, Some(HexComparatorKind::WalkingTech)),
        // `fixedtech` -- the one enemy class with no caller of `sub_5B48A0` anywhere in it.
        (false, true, None),
    ];
    for (patrols, tech, expected) in cases {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.patrols = patrols;
            s.tech = tech;
            // Out of range from here, so `thinkBase` reaches its comparator at all.
            s.target_in_weapon_range = false;
        });
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert_eq!(
            world.reposition_kinds.first().copied(),
            expected,
            "patrols={patrols} tech={tech}"
        );
    }
}

/// The check recon asked for, at the seam rather than in the formula: a patrol body and a
/// stationary one sensing the same enemy from the same distance must NOT come out of this the
/// same way. They differ in one `Sensed` field, so nothing but the class can account for it.
///
/// The predicates' own half of this check is
/// `ai_node::tests::a_patrol_and_a_stationary_body_choose_opposite_cells`, which shows the two
/// walking to opposite ends of the same disc.
#[test]
fn a_patrol_and_a_stationary_guard_do_not_choose_alike() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 5);
    world.sensed.entry(2).and_modify(|s| s.patrols = true);
    // Neither can engage from where it stands -- otherwise `sub_5B6130` sends the guard
    // straight to `thinkAttack` and no cell is chosen at all. It also means each plays its turn
    // out right after choosing, so the second body gets its frame.
    for body in [1, 2] {
        world.sensed.entry(body).and_modify(|s| {
            s.target_in_weapon_range = false;
            s.aimed_at_target = false;
        });
        world.offer_reposition.insert(body);
    }
    let mut side = AiSide::new(2);
    for _ in 0..8 {
        if side.tick(&mut world).done {
            break;
        }
    }
    // P1-17: the patrol IS asked now, and with its own predicate. Before, it was not asked at
    // all -- which made this test pass for the wrong reason.
    assert_eq!(world.reposition_calls, vec![(1, 5), (2, 5)]);
    assert_eq!(
        world.reposition_kinds,
        vec![HexComparatorKind::Assault, HexComparatorKind::Patrol],
        "the guard rates cells like an assault one; the patrol like a patrol"
    );
}

/// "нет линии огня - добавляем врага в список игнорирования"
/// (`sub_59CEB0`'s interrupt-`1` branch). A body that cannot fire at the first visible enemy
/// puts it into the node's ignore list and RE-FOCUSES on the next one instead of giving the
/// turn up -- the frame reports [`Act::Retarget`], the node stays in `Attack`, and the shot
/// lands on the second enemy the following frame.
#[test]
fn a_body_without_a_line_retargets_the_next_visible_enemy() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
    // Two visible enemies; only the second one can be fired at.
    world.visible = vec![9, 10];
    world.aimed_bodies.insert(10);
    world.stands_on.insert(9, 900);
    world.stands_on.insert(10, 1000);
    let mut side = AiSide::new(2);

    // Frame 1: the focus is 9, the line of fire is refused, the ignore list takes it.
    let first = side.tick(&mut world);
    assert_eq!(
        first.acted,
        Some(Act::Retarget {
            body: 1,
            ignored: 9
        }),
        "the frame reports a retarget, not a give-up"
    );
    assert!(!first.done, "a retargeting body holds the turn");
    assert_eq!(
        side.state_of(1),
        Some(State::Attack),
        "the node stays in thinkAttack"
    );
    match side.node_of(1) {
        Some(Node::Fixed(node)) => {
            assert_eq!(
                node.ignored_targets(),
                &[9],
                "the ENTITY goes into the list, as sub_576700 pushes it"
            );
        }
        other => panic!("expected the fixed leaf, got {other:?}"),
    }

    // Frame 2: the focus moved to 10, whose line is clear -- the shot lands on IT.
    let second = side.tick(&mut world);
    assert_eq!(
        second.acted,
        Some(Act::Fire {
            body: 1,
            target: 10
        })
    );
    assert_eq!(
        world.fired,
        vec![(1, 10)],
        "the SECOND enemy is shot, not the first"
    );
}

/// The same branch with NO next target. ⚠️ KDR-147/D6 ОБНОВЛЁН по аудиту §2.1
/// `sub_5B60F0` — «человек и сидит», а не
/// «есть MP». СТОЯЩЕЕ тело (кадр 1 уводит фокус на второго врага, кадр 2 исчерпывает
/// ignore-набор) попадает в ветку завершения: ход сыгран, список НЕ чистится — её чистит
/// только да-ветка (сидит) и ретейк.
#[test]
fn a_standing_body_with_nowhere_to_retarget_keeps_the_list_and_gives_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
    // Two visible enemies, NEITHER with a line of fire: frame 1 retargets off 9, frame 2
    // stands before the exhausted set.
    world.visible = vec![9, 10];
    let mut side = AiSide::new(2);

    let first = side.tick(&mut world);
    assert_eq!(
        first.acted,
        Some(Act::Retarget {
            body: 1,
            ignored: 9
        }),
        "precondition: the set is down to one enemy"
    );

    let tick = side.tick(&mut world);
    assert!(tick.done, "a STANDING body takes the completion branch");
    assert_eq!(world.fired, Vec::<(usize, usize)>::new());
    assert!(
        world.stood_up.is_empty(),
        "стоящее тело не встаёт: да-ветка 5B60F0 про сидящих"
    );
    match side.node_of(1) {
        Some(Node::Fixed(node)) => {
            assert_eq!(
                node.ignored_targets(),
                &[9],
                "ветка завершения список НЕ чистит: чистит её только да-ветка (сидит)"
            );
        }
        other => panic!("expected the fixed leaf, got {other:?}"),
    }
}
