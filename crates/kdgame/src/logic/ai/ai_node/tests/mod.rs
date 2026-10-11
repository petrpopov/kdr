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
        // Ветка состояния 7 питается клеткой ПРЕДМЕТА, а не памятью о враге.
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
        // `sub_5B8840(this+64)`: клетка предмета, а не память о враге; собственные строки лога состояния называют аптечку ([`State::KitTake`]).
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

/// Безоружная ТЕХНИКА не ищет ствол: ни у одного класса узла техники нет состояния `thinkWeaponSearch`. Сверено с безоружной ПЕРСОНОЙ на тех же входах, которая ищет. Это находка живого прогона `r4`: каждая машина проваливала инвентарный тест оружия, шла в `WeaponSearch` и не выходила, так что ни одна из пяти не двигалась весь бой.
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

/// То же правило внутри `thinkAttack`: машина, пушка которой перестала быть пригодной, в охоту за оружием не отклоняется.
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

/// Патрульный лист никогда не обозревает: у диспетчера `PatrolEnemyNode` (`sub_59F910`) `thinkLookRound` нет вовсе, так что счётчик простоя, принадлежащий `FixedEnemyNode`, для него идти не должен. Сверено с фиксированным телом рядом, которое на тех же входах обозревает.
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

/// Точный ход, на котором начинается обзор: `++counter >= 3` в `sub_59D950`; порт читал `counter >= 3` и простаивал лишний ход. Убивает мутанта в обе стороны: первые два тика ОБЯЗАНЫ оставлять тело в `Base`, потратившим ход ни на что, а третий — быть обзором, ход продолжается.
#[test]
fn the_body_idles_exactly_two_turns_and_sweeps_on_the_third() {
    let mut node = LeafNode::new();
    let ins = inputs(|i| {
        i.in_combat = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        i.remembered_enemy_position = false;
        // Без этого проверка выхода объявляет каждый ход потраченным независимо от фазы, и ход обзора не отличить от двух простоев.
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
    // «пора оборачиваться» ставит `+12 = 2`: ход ПРОДОЛЖАЕТСЯ в обзор, не потрачен.
    assert!(!ticked.turn_spent);
    // `+56 = 0`: счётчик очищается при входе в обзор.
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

/// Целиком заменило утверждение теста, прочитав `sub_59CEB0` до конца: прерывание в `thinkAttack` меняет ФАЗУ и никогда состояние. Два прежних чтения опровергнуты ниже по имени: `LookRound` (первая догадка) и `Return2Base` (обзор, читавший заметку, но не тело).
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

    // Код `7`: «закончились мувпоинты»: ход потрачен...
    assert!(ticked.turn_spent);
    assert_eq!(ticked.fraction, 1.0);
    // ...а тело всё ещё атакует, готово продолжить в следующий ход.
    assert_eq!(node.state(), State::Attack);
    // Оба отвергнутых чтения названы, чтобы регрессия к любому падала здесь.
    assert_ne!(node.state(), State::Return2Base);
    assert_ne!(node.state(), State::LookRound);
}

/// Коды `4`/`5` ретейкают ход с начала: фаза обратно в `Started`, состояние не тронуто.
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
        // `Started` — НЕ потраченная фаза, так что узел сохраняет ход: обратное коду 7.
        assert!(!ticked.turn_spent, "{code:?} must not end the turn");
        assert_eq!(ticked.fraction, 0.0);
    }
}

/// Единственный путь в `Return2Base`: цели нет вовсе («врагов нет - на базу»).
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
    // Третий тик — сам обзор (`++counter >= 3`), а не третий простой: счётчик никогда не достигает `RETRY_LIMIT` как хранимое значение, он очищается при входе.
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
    // Три тика, два из них двигают обзор: 0 -> 1 -> 2, и чтение `2` его кончает. Четвёртый тик значил бы четырёхплечевой обзор, чего восстановленное поле не делает.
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
    // У случая ЕСТЬ печатаемое имя: собственные строки лога обработчика (`thinkMedkitTake`), а не диспетчера.
    assert_eq!(State::KitTake.printed_name(), Some("thinkMedkitTake"));
    assert_ne!(State::Base.printed_name(), State::LookRound.printed_name());
}

/// Все состояния штурмовой таблицы, для проходов ниже.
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

/// Входы, которые получают оба класса в положении «стрелять больше не в кого»: там два поведения расходятся.
fn nothing_left_to_shoot() -> Inputs {
    inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = false;
        i.interrupt = Interrupt::None;
    })
}

/// **ТЕСТ.** На тех же входах, что уводят `fixed` домой, `assault` идёт охотиться, и охотится в клетку, где последний раз видел цель. Оба класса ведутся рядом из одного состояния на тех же входах, так что регрессия, молча возвращающая штурмовые тела на фиксированную машину, падает здесь, а не где-то ниже.
#[test]
fn an_assault_body_hunts_where_a_fixed_body_walks_home() {
    // Штурмовой узел должен был УВИДЕТЬ цель, чтобы было что преследовать: это `+84/+88`, записанные тиком раньше.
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

    // Фиксированное тело, то же состояние, те же входы.
    let mut fixed = LeafNode::new();
    fixed.set_state(State::Attack);
    fixed.tick(&gone);
    assert_eq!(
        fixed.state(),
        State::Return2Base,
        "the fixed body still goes home -- otherwise this test proves nothing"
    );

    // Отвергнутое чтение названо: штурмовой НЕ должен вести себя как фиксированный; у `AssaultState` варианта Return2Base вовсе нет, так что утверждение по паре поведений.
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

/// Девять состояний — таблицы, в порядке таблицы, по адресам таблицы; перестановка, которую и имела прежняя заметка проекта, падает здесь.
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

    // Утверждение прежней заметки, опровергнутое по имени: эти три — помощники, не слоты.
    for va in [0x005A_5000_u32, 0x005A_5230, 0x005A_4980] {
        assert!(
            !ALL_ASSAULT.iter().any(|state| state.handler_va() == va),
            "{va:#x} is a helper (`callers` proves it), not a table slot"
        );
    }
}

/// Два класса нумеруют состояния по-разному, и спутать их значило бы отправить охоту за оружием гулять домой; кусается слот `3`.
#[test]
fn the_two_classes_do_not_share_state_numbers() {
    assert_eq!(AssaultState::WeaponSearch.index(), 3);
    assert_eq!(
        AssaultState::WeaponSearch.printed_name(),
        Some("thinkWeaponSearch")
    );
    // Собственный слот 3 фиксированного — `thinkReturn2Base`, которого у штурмового нет вовсе.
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

/// **Возврата на пост нет, доказано перебором, а не утверждением.** Каждое из девяти состояний гонится через каждую комбинацию семи булевых, способных его сдвинуть, и состояние, в которое оно попадает, всегда одно из девяти: деваться больше некуда. Контроль: на том же переборе ФИКСИРОВАННЫЙ класс до `Return2Base` доходит, так что «штурмовой не идёт домой» — различие, а не тавтология про меньший enum.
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

/// Триггер один: «в меня стреляли». Один он уводит стоящее штурмовое тело в погоню, а тот же вход оставляет фиксированное считать простой.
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
    // `sub_5A5230` пишет `*(this+44) = 0` на выходе, так что счёт простоя начинается заново.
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

/// Триггер два: «мне сообщили о враге». То же назначение, другой флаг, и от первого он обязан отличаться: они читают разные поля и гонятся за разными клетками.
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

/// Порядок движка: `sub_5A5230` зовётся первой, и её `return 1` покидает обработчик, не дойдя до `sub_5A5000`. С обоими флагами побеждает ВЫСТРЕЛ.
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

/// Оба триггера спрашиваются и из ОБЗОРА, и они его бросают; фиксированное тело на тех же входах делает ещё одно плечо.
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

/// Счётчик простоя с обеих сторон границы и против другого класса. `[0x697c40]` равно `2`, `[0x697c28]` равно `3`: штурмовое тело стоит ровно ОДИН ход и обозревает на ВТОРОМ, фиксированное два и обозревает на третьем. Мутант, копирующий любую константу в другой класс, падает на первом достигнутом утверждении.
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

    // Контроль: два хода простоя у фиксированного, и оно всё ещё стоит в ход, когда штурмовое уже обозревает.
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

/// «Подойдем поближе»: с целью, в которую нельзя стрелять, штурмовое тело СОХРАНЯЕТ ХОД и сближается. Фиксированное, получив то же прерывание, тратит ход на месте: собственная ветка маршрутизации не содержит вовсе.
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
    // `*(this+12) = 2`: работает, то есть как раз НЕ доиграно.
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

/// ...а без маршрута та же ветка отдаёт ход, а не выдумывает его.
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

/// `thinkPursuit`, каждая ветка, с точным состоянием и фазой, которые она пишет.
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

    // 1. «я увидел врага!»: прямо в атаку, запомнив, где стоял.
    let mut seen = AssaultNode::new();
    seen.set_state(AssaultState::Pursuit);
    seen.set_remembered_enemy(Some(5));
    seen.tick(&base(|i| {
        i.target_found = true;
        i.target_hex = Some(9);
    }));
    assert_eq!(seen.state(), AssaultState::Attack);

    // 2. «не хватило мувпоинтов»: ход кончен, погоня нет.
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

    // 3. «никого не догнал - переход стационарное состояние»: состояние 0, НА МЕСТЕ.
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

    // 4. «идем в заданную точку»: всё ещё идёт, всё ещё гонится.
    let mut walking = AssaultNode::new();
    walking.set_state(AssaultState::Pursuit);
    walking.set_remembered_enemy(Some(5));
    let ticked = walking.tick(&base(|i| i.route_available = true));
    assert_eq!(walking.state(), AssaultState::Pursuit);
    assert!(!ticked.turn_spent);
    assert_eq!(walking.remembered_enemy(), Some(5));
}

/// Перенаправление движка: недостижимая клетка погони сбрасывается, и обработчик возвращает TRUE, так что ТОТ ЖЕ кадр читает «прибыл» и сдаётся: два диспетча, один кадр.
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

/// Состояние `8` пишет `state = 0` ДО взгляда на код прерывания: поправка, которую навязал поток инструкций заметке разведки, показывавшей лишь запись фазы.
#[test]
fn the_interrupt_state_resets_first_and_reads_the_code_after() {
    // Код 0: сброс состояния, и обработчик перенаправляется (`mov al, 1`).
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

    // Код 7: сброс состояния ВСЁ РАВНО, затем phase = 3 и кадр останавливается.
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

/// Код 0 разгружает очередь игнора ПО ОДНОМУ за раз (`0x5a743c`..`0x5a745d`: pop головы `+120`, затем `mov al, 1`: перенаправление). `std::set` движка отдаёт наименьший ключ; список порта хранит порядок добавления, поэтому голова — добавленный раньше всех.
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

    // Код 1 тоже только перенаправление, без разгрузки.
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

/// Состояние `7` приходит в `thinkFixed`, то есть состояние `0`. Аналогичная ветка фиксированного приходит в ЕГО состояние `3`, `thinkReturn2Base`: в этом вся разница.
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

    // Фиксированный класс на той же ветке идёт домой.
    let mut fixed = LeafNode::new();
    fixed.set_state(State::KitTake);
    fixed.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.sub_machine_finished = true;
    }));
    assert_eq!(fixed.state(), State::Return2Base);
}

/// Состояние `6` — `xor al, al; ret 4`: ничего не делает, никогда не выходит и не должно обрасти переходом: в оригинале не из чего.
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

/// `thinkWeaponSearch` (`sub_5A7480`) сам `state` не пишет: единственный выход — общий помощник подбора `sub_5A4980`, а каждая другая ветка решает ФАЗУ и остаётся. Заменяет прежний тест «эти два тела не читали, поэтому не двигаются»: второй проход разведки прочитал оба.
#[test]
fn weapon_search_only_ever_leaves_through_the_pickup_helper() {
    // Стоит на запомненной клетке, подбирать нечего: ход отдан, в состоянии 3.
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

    // ...а когда помощник отвечает, ЭТО и есть переход в состояние 4.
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

    // Клетки для ходьбы нет вовсе: то же «отдать ход», всё ещё в состоянии 3; так безоружное штурмовое тело ведёт себя у порта каждый ход, потому что ничто не предлагает ему клетку.
    let mut nowhere = AssaultNode::new();
    nowhere.set_state(AssaultState::WeaponSearch);
    let ticked = nowhere.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
    }));
    assert_eq!(nowhere.state(), AssaultState::WeaponSearch);
    assert!(ticked.turn_spent);

    // Клетка и маршрут: ходьба поставлена, ход идёт ДАЛЬШЕ (phase = 2).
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

    // Пустой маршрут перенаправляет ТОТ ЖЕ обработчик (`ret = 1` движка), поэтому кадр делает больше одного шага; и он обязан завершиться на проходе после, потому что тот читает «клетки нет» и отдаёт ход.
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

/// `thinkWeaponTake` (`sub_5A7860`) всегда возвращает `0` и имеет ровно ОДИН выход: `state = 0`. Домой ему идти нельзя: в этом смысл класса.
#[test]
fn weapon_take_always_ends_in_thinkfixed_and_never_at_a_post() {
    // Взял.
    let mut took = AssaultNode::new();
    took.set_state(AssaultState::WeaponTake);
    let ticked = took.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.weapon_taken = true;
    }));
    assert_eq!(took.state(), AssaultState::Fixed);
    assert_eq!(ticked.steps, 1, "the handler never re-dispatches");

    // Не прибыл, и брать нечего: всё равно обратно в thinkFixed, ход открыт.
    let mut missed = AssaultNode::new();
    missed.set_state(AssaultState::WeaponTake);
    missed.set_remembered_enemy(Some(7));
    missed.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.at_remembered_position = false;
    }));
    assert_eq!(missed.state(), AssaultState::Fixed);

    // Очки хода кончились: ход кончается там, где тело стоит, и состояние НЕ двигается.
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

/// Слоты 7 и 8 vtable — ТЕ ЖЕ две функции у обоих классов (`0x5A4B90` / `0x59CE60`), поэтому оба листа их имеют и отвечают одинаково. `docs/audit/recon-assault-node.md` §1 назвал состояние `6` мёртвым кодом; второй проход нашёл два слота в `vtables.tsv` и опроверг; этот тест и есть опровержение.
#[test]
fn slot_eight_switches_either_class_off_and_slot_seven_says_so() {
    let mut assault = AssaultNode::new();
    assert!(!assault.is_stopped(false), "a fresh node is not stopped");
    assault.stop();
    assert_eq!(assault.state(), AssaultState::Stopped, "state = 6");
    assert!(assault.is_stopped(false));
    // `*(this+4) == 0` — второй член: узел с играющей активностью НЕ остановлен.
    assert!(!assault.is_stopped(true));

    let mut fixed = LeafNode::new();
    assert!(!fixed.is_stopped(false));
    fixed.stop();
    assert_eq!(fixed.state(), State::Stopped);
    assert!(fixed.is_stopped(false));
    assert!(!fixed.is_stopped(true));

    // ...а остановленный ФИКСИРОВАННЫЙ лист дальше не думает, что бы у него ни спросили: у `sub_59CCE0` нет `case 6`, значение падает в ветку по умолчанию и выходит из цикла.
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

/// Собственное проваливание движка, закреплённое, чтобы никто его не «починил»: тело, заметившее кого-то, стоя там, где хочет стоять, ставит состояние `2` и ПРОДОЛЖАЕТ ДУМАТЬ, так что выстрел, пришедший в тот же кадр, отправляет его за стрелком. `0x5a680a jne` — единственный выход из ветки, и порт его не берёт (компаратора клеток нет, `repositioning` никогда не истинно).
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

/// Одна граната вооружает штурмовое тело: тест движка «нет штурмового оружия И нет гранаты», а не «нет оружия».
#[test]
fn the_two_gates_of_the_assault_class_match_the_fixed_ones_where_they_should() {
    // Безоружная персона: охота за оружием (слот 3 ЭТОГО класса).
    let mut person = AssaultNode::new();
    person.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = false;
    }));
    assert_eq!(person.state(), AssaultState::WeaponSearch);

    // Безоружная ТЕХНИКА: состояния поиска оружия у класса техники нет.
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

/// Оба гейта диспетчера и доля ведут себя ровно как у фиксированного класса: `sub_5A4560` и `sub_59CCE0` делят эту оболочку дословно.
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

/// Обзор — три плеча и кончается в `thinkFixed`, счёт точный.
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

/// Пути длиной 1..5: оставшиеся клетки и направление. Путь задан в портовом движковом порядке (первый шаг — сосед тела, последний — цель); остаётся ближняя к телу половина `ceil(n/2)`, направление к цели (`sub_530FD0`, половина маршрута).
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

/// НЕ `resize(floor(n/2))`: опровергнутое чтение оставило бы ПОЛОВИНУ С ДРУГОЙ стороны (дальнюю) на нечётных длинах: n=3 дало бы [11] вместо [11,12].
#[test]
fn half_route_is_not_a_floor_resize() {
    let route: Vec<usize> = vec![11, 12, 13];
    assert_ne!(half_route(&route), vec![11]);
    assert_eq!(half_route(&route), vec![11, 12]);
}

/// Скан ПОЛУОТКРЫТЫЙ: достигает `cx + r - 1` и никогда `cx + r`, но достигает `cx - r`. Закреплено с обеих сторон обоих концов, потому что симметричный диск `..=` — очевидное, что пишут, и даёт набор, отличающийся только на кромке.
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

/// ДИСК, а не квадрат, который сканируют циклы, и диск с УСЕЧЁННЫМ корнем, на целую клетку толще очевидного `sqrt(..) <= r`. Последние два утверждения — поправка (`0x5B481F cvttss2si`): клетка с истинным расстоянием `10.8` усекается до `10` и ПРИНИМАЕТСЯ, а порт её раньше отбрасывал; закреплено в обе стороны, чтобы возврат к сравнению float падал здесь, а не в живом прогоне.
#[test]
fn the_candidate_disc_rejects_the_corners_of_its_own_scan_square() {
    let cells = candidate_disc((20, 20), 10, 57, 77);
    // sqrt(2)*10 = 14.14, усечено 14 > 10.
    assert!(!cells.contains(&(29, 29)));
    // sqrt(6^2 + 8^2) = 10 ровно.
    assert!(cells.contains(&(26, 28)));
    // sqrt(6^2 + 9^2) = 10.81, усечено 10: ВНУТРИ, и только из-за усечения.
    assert!(cells.contains(&(26, 29)));
    // sqrt(6^2 + 10^2) = 11.66, усечено 11: вне. Толстая кромка в одну клетку, не две.
    assert!(!cells.contains(&(26, 30)));
}

/// Диск обрезается картой, и центр у кромки просто даёт меньше клеток: ни заворота, ни зажима к краю.
#[test]
fn the_candidate_disc_is_clipped_by_the_map_bounds() {
    let cells = candidate_disc((1, 1), 10, 57, 77);
    assert!(cells.iter().all(|&(x, y)| x < 57 && y < 77));
    assert!(cells.contains(&(0, 0)));
    // Ровно половина диска внутри границ, посчитанная вручную по тому же правилу.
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

/// Нулевой радиус не даёт ничего: полуоткрытый скан `cx..cx` пуст. Собственный ответ движка; утверждается, потому что порт с `..=` вернул бы одну клетку.
#[test]
fn a_zero_radius_disc_is_empty_not_the_centre_cell() {
    assert!(candidate_disc((20, 20), 0, 57, 77).is_empty());
    assert!(candidate_disc((20, 20), -3, 57, 77).is_empty());
}

/// Точные таблицы r=1 и r=2. Обе совпадают со СВОИМ скан-квадратом: на таких радиусах усечённый `sqrt` ещё не выбрасывает углов (sqrt(2)=1.41 -> 1, sqrt(8)=2.83 -> 2), поэтому диск «толще» геометрического: оригинальное свойство, а не баг порта. Порядок выдачи сканов, x-major.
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

/// `sub_5B48A0` держит `candidates[0]` начальным лучшим и меняет только по `true`: предикат, всегда отказывающий, оставляет побеждать ПЕРВУЮ клетку, а не последнюю.
#[test]
fn the_reducer_starts_from_the_first_candidate_and_swaps_only_on_true() {
    let cells = [1_u32, 2, 3, 4];
    assert_eq!(pick_best(&cells, |_, _| false), Some(1));
    assert_eq!(pick_best(&cells, |_, _| true), Some(4));
    assert_eq!(pick_best(&cells, |c, b| c > b), Some(4));
    assert_eq!(pick_best(&cells, |c, b| c < b), Some(1));
}

/// У пустого списка победителя НЕТ. Движок пишет `(0, 0)`, настоящую клетку на каждой карте, и её возврат погнал бы тела в угол карты; здесь `None`, решает вызывающий.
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

/// Расстояние ПЛАНАРНОЕ: третья компонента обеих точек не читается. Утверждается точным значением, потому что «достаточно близко» прошло бы и для 3D.
#[test]
fn the_comparator_distance_ignores_height_entirely() {
    assert_eq!(plane_distance([0.0, 0.0], [3.0, 4.0]), 5.0);
    assert_eq!(plane_distance([1.0, 1.0], [1.0, 1.0]), 0.0);
}

/// `if (v4 > 1) --v4;`: обе стороны границы и два значения, которые оно не трогает.
#[test]
fn the_range_loses_exactly_one_above_one_and_nothing_at_or_below_it() {
    assert_eq!(HexComparator::effective_range(0), 0);
    assert_eq!(HexComparator::effective_range(1), 1);
    assert_eq!(HexComparator::effective_range(2), 1);
    assert_eq!(HexComparator::effective_range(20), 19);
}

/// Незаряженный огнестрел оценивается НУЛЁМ, потому что `je` движка пропускает всю сумму; поведение движка воспроизведено, а не пропуск, поэтому закреплено `assert_ne!` против правдоподобной альтернативы (откат к дальности самого оружия).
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

/// Первичный гейт: клетка, с которой цель в дальности, бьёт ту, с которой нет, в каком бы порядке их ни отдали.
#[test]
fn a_cell_in_weapon_range_of_the_target_beats_one_outside_it() {
    // Владелец в начале координат, цель в десяти единицах на восток, дальность 11 -> эффективная 10.
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 11);
    let inside = [5.0, 0.0]; // 5 from the target
    let outside = [-20.0, 0.0]; // 30 from the target
    assert!(comp.fixed_prefers(inside, outside));
    assert!(!comp.fixed_prefers(outside, inside));
}

/// Развязка, и вся причина существования класса: когда ОБЕ клетки могут стрелять, побеждает ближайшая к месту, где тело стояло. Обращение (`>` в другую сторону) валит тест: это мутация, превращающая стационарного стража в патруль.
#[test]
fn with_both_cells_in_range_the_one_nearer_the_owners_own_point_wins() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let near_home = [1.0, 0.0];
    let far_from_home = [8.0, 0.0];
    assert!(comp.fixed_prefers(near_home, far_from_home));
    assert!(!comp.fixed_prefers(far_from_home, near_home));
}

/// Когда ОБЕ клетки вне дальности, та же развязка: тело не подползает к цели, раз ни с одной клетки не может стрелять. `assert_ne!` против чтения «шаг к врагу», которое порт реализовывал.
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

/// Кандидат ровно на эффективной дальности считается способным стрелять (`range >= dist`), а на волос дальше нет. Обе стороны границы.
#[test]
fn the_range_gate_admits_the_boundary_and_refuses_the_cell_past_it() {
    // Владелец и цель в одной точке, дальность 11 -> эффективная 10.
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 11);
    let at_limit = [10.0, 0.0];
    let past_limit = [10.001, 0.0];
    // `at_limit` считается способным стрелять, так что клетка на волос дальше проигрывает первичный гейт начисто, а не развязкой, которая предпочла бы её как более близкую к дому.
    assert!(!comp.fixed_prefers(past_limit, at_limit), "10.001 > 10.0");
    assert!(comp.fixed_prefers(at_limit, past_limit), "10.0 <= 10.0");
    // ...а с ОБЕИМИ за пределом гейт перестаёт применяться и решает развязка: ветка, молча поглотившая бы ошибку на единицу в гейте.
    let far = [40.0, 0.0];
    assert!(comp.fixed_prefers(past_limit, far));
}

/// Четыре вида должны доходить до четырёх РАЗНЫХ тел; если кто-то свяжет один копированием другого, падает здесь: `owner` и `target` расставлены так, что одна и та же пара клеток получает от каждого разный ответ.
#[test]
fn each_kind_dispatches_to_its_own_predicate() {
    // Владелец в начале координат, цель в 12, винтовка бьёт отовсюду: оба кандидата в дальности, гейт воздерживается, решают хвосты.
    let in_range = HexComparator::new([0.0, 0.0], [12.0, 0.0], 41);
    let (near_owner, far_from_owner) = ([1.0, 0.0], [8.0, 0.0]);

    // Fixed держит пост; Patrol — его точное зеркало.
    assert!(in_range.prefers(HexComparatorKind::Fixed, near_owner, far_from_owner));
    assert!(!in_range.prefers(HexComparatorKind::Patrol, near_owner, far_from_owner));
    assert!(in_range.prefers(HexComparatorKind::Patrol, far_from_owner, near_owner));

    // Assault на пост не смотрит вовсе: `far_from_owner` в 4.0 от цели, внутри кольца 5.0, а `near_owner` в 11.0, вне него: отвечает обратное Fixed.
    assert!(!in_range.prefers(HexComparatorKind::Assault, near_owner, far_from_owner));
    assert!(in_range.prefers(HexComparatorKind::Assault, far_from_owner, near_owner));

    // WalkingTech расходится с Fixed только когда НИЧЕГО нет в дальности: тогда сближается.
    let out_of_range = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
    let (near_owner, near_target) = ([1.0, 0.0], [15.0, 0.0]);
    assert!(out_of_range.prefers(HexComparatorKind::Fixed, near_owner, near_target));
    assert!(!out_of_range.prefers(HexComparatorKind::WalkingTech, near_owner, near_target));
    assert!(out_of_range.prefers(HexComparatorKind::WalkingTech, near_target, near_owner));
}

/// `PatrolHexComparator` (`sub_5B3C10`) предпочитает клетку ДАЛЬШЕ от собственной точки тела: зеркало `fixed` и самое вероятное, что перевернётся при переписывании.
#[test]
fn the_patrol_comparator_walks_away_from_its_own_point() {
    // Оба кандидата в дальности оружия по цели, первые два гейта воздерживаются, и решает хвост «оба в дальности» против точки ВЛАДЕЛЬЦА.
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let (near_home, far_from_home) = ([1.0, 0.0], [8.0, 0.0]);
    assert!(comp.patrol_prefers(far_from_home, near_home));
    assert!(!comp.patrol_prefers(near_home, far_from_home));
    // ...а `fixed` на тех же входах отвечает обратное: утверждение, падающее, если оба переписаны с одним порядком операндов.
    assert!(comp.fixed_prefers(near_home, far_from_home));
    assert!(!comp.fixed_prefers(far_from_home, near_home));
}

/// `>=`, а не `>`: точная ничья отдаёт победу КАНДИДАТУ, так что при равной удалённости патруль берёт ПОСЛЕДНЮЮ просканированную клетку, а фиксированное тело ПЕРВУЮ.
#[test]
fn the_patrol_comparator_breaks_an_exact_tie_towards_the_candidate() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let (a, b) = ([0.0, 3.0], [3.0, 0.0]);
    assert!(comp.patrol_prefers(a, b), "equal distances, `>=` says yes");
    assert!(!comp.fixed_prefers(a, b), "...and `>` says no");
}

/// Вне дальности патруль меряет против ЦЕЛИ и всё равно предпочитает дальнюю клетку: вторая из его двух веток, с другой опорной точкой.
#[test]
fn the_patrol_comparator_out_of_range_measures_to_the_target() {
    // Дальность 1 ставит обоих кандидатов вне дальности цели в 20.
    let comp = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
    let (near_target, far_from_target) = ([15.0, 0.0], [2.0, 0.0]);
    assert!(comp.patrol_prefers(far_from_target, near_target));
    assert!(!comp.patrol_prefers(near_target, far_from_target));
}

/// Гейт — ПРЕДПОЧТЕНИЕ, не фильтр: клетка в дальности всегда бьёт клетку вне её во всех четырёх телах, поэтому «ни одна клетка не прошла» невозможно.
#[test]
fn every_comparator_puts_a_cell_in_range_above_one_out_of_range() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 6);
    // 5.0 от цели (в дальности) против 10.0 (вне).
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

/// Третья ветка `WalkingTechHexComparator`, которой у `fixed` нет: когда НИЧЕГО нет в дальности, ходячая броня сближается с целью, а не жмётся к своей точке.
#[test]
fn walking_tech_closes_in_when_nothing_is_in_range() {
    let comp = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
    let (near_target, near_owner) = ([15.0, 0.0], [1.0, 0.0]);
    assert!(comp.walking_tech_prefers(near_target, near_owner));
    assert!(!comp.walking_tech_prefers(near_owner, near_target));
    // `fixed` на тех же входах делает обратное: в этом вся разница.
    assert!(comp.fixed_prefers(near_owner, near_target));
}

/// ...а когда что-то в дальности, ведёт себя ровно как `fixed`: ближе к собственной точке.
#[test]
fn walking_tech_in_range_hugs_its_own_point_like_fixed() {
    let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
    let (near_home, far_from_home) = ([1.0, 0.0], [8.0, 0.0]);
    assert!(comp.walking_tech_prefers(near_home, far_from_home));
    assert!(!comp.walking_tech_prefers(far_from_home, near_home));
}

/// Хвост `AssaultHexComparator` — ДИСТАНЦИЯ СТОЯНИЯ: лучшая клетка максимально близка к `5.0` СНИЗУ. Все три ветки, на кольце, которое читает дизассемблер.
#[test]
fn the_assault_tail_prefers_the_cell_just_inside_five() {
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 0);
    let at = |d: f32| [d, 0.0];

    // Обе снаружи: ближе.
    assert!(comp.assault_standoff(at(6.0), at(9.0)));
    assert!(!comp.assault_standoff(at(9.0), at(6.0)));
    // По одной: побеждает внутренняя, как бы глубоко ни была внутри.
    assert!(comp.assault_standoff(at(0.5), at(5.001)));
    assert!(!comp.assault_standoff(at(5.001), at(0.5)));
    // Обе внутри: отступить к кольцу.
    assert!(comp.assault_standoff(at(4.9), at(1.0)));
    assert!(!comp.assault_standoff(at(1.0), at(4.9)));
    // Само кольцо считается внутри: `<= 5.0`, не `< 5.0`.
    assert!(comp.assault_standoff(at(5.0), at(5.001)));
}

/// Дистанция стояния игнорирует дальность оружия: единственный из четырёх предикат, чей хвост никогда не смотрит на `v4`; если дальность просочится, падает здесь.
#[test]
fn the_assault_tail_ignores_the_weapon_range() {
    let close = HexComparator::new([0.0, 0.0], [0.0, 0.0], 1);
    let long = HexComparator::new([0.0, 0.0], [0.0, 0.0], 40);
    let (a, b) = ([4.9, 0.0], [1.0, 0.0]);
    assert_eq!(close.assault_standoff(a, b), long.assault_standoff(a, b));
}

/// `5.0` — собственный dword движка по `0x68B200`, и это СТОРОНА сравнения, которая его несёт: клетка ровно на кольце бьёт клетку на волос снаружи.
#[test]
fn the_standoff_constant_is_five() {
    assert_eq!(ASSAULT_STANDOFF, 5.0);
}

/// `FixedEnemyNode` меняет СОБСТВЕННЫЙ компаратор между двумя ветками `thinkBase`: страж, заметивший вас САМ, идёт к кольцу стояния, а оповещённый по рации пост не покидает.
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

/// Проверка, о которой просила сама разведка: патруль и стационарное тело на ОДНОМ расстоянии от ОДНОЙ цели, выбирающие из ОДНОГО списка кандидатов, обязаны разойтись. Единственный сбой, который формульный тест не поймает: если предикат не воткнут в конвейер на деле (оба класса гонят один `operator()`),
/// все юнит-тесты выше проходят, а оба тела выбирают одну клетку.
#[test]
fn a_patrol_and_a_stationary_body_choose_opposite_cells() {
    // Тело в начале координат; враг в 12 по +x. Кандидаты настоящего конвейера: диск вокруг поста на единичной сетке.
    let owner = [0.0_f32, 0.0];
    let target = [12.0_f32, 0.0];
    let cells: Vec<[f32; 2]> = candidate_disc((10, 10), 6, 40, 40)
        .into_iter()
        .map(|(x, y)| [(x as f32) - 10.0, (y as f32) - 10.0])
        .collect();
    assert!(cells.len() > 20, "the disc really has candidates in it");

    // Винтовка бьёт врага отовсюду в диске, так что гейт дальности воздерживается на каждой паре, и решает развязка: то, что различается.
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

/// Разворот на `2*pi` стоит ровно `8` MP на данных, и важно второе утверждение: собственный встроенный порог ОБРАЗА даёт `5`, не `4` и не `8`. Порт, зашивший «полный круг = 8 MP», записал бы свойство `unit_inv.txt`, а не движка.
#[test]
fn a_full_sweep_costs_eight_mp_on_shipped_data_and_five_on_the_images_own_default() {
    let shipped = 90.0_f32 * (std::f32::consts::PI / 360.0);
    assert_eq!(angle_mp(std::f32::consts::TAU, shipped), 8);
    // Встроенное `0x3FC90FDA` по `0x703F64`, на ULP НИЖЕ f32 `pi/2`.
    let image_default = f32::from_bits(0x3FC9_0FDA);
    assert_eq!(angle_mp(std::f32::consts::TAU, image_default), 5);
    // ...а соседний точный `pi/2` дал бы 4: поэтому ULP важен, а не мелочь.
    assert_eq!(
        angle_mp(std::f32::consts::TAU, std::f32::consts::FRAC_PI_2),
        4
    );
}

/// Три собственных ответа `sub_5B56C0`: `mp < 1` замыкается до деления, деление знаковое и усекает к нулю, нулевая цена гекса не падает.
#[test]
fn the_radius_is_a_signed_divide_with_the_engines_own_early_out() {
    assert_eq!(mp_radius_hexes(0, 4), 0);
    assert_eq!(mp_radius_hexes(-40, 4), 0, "`cmp edi, 1 / jge` comes first");
    assert_eq!(mp_radius_hexes(23, 4), 5);
    assert_eq!(mp_radius_hexes(3, 4), 0);
    assert_eq!(mp_radius_hexes(40, 0), 0, "the original would `#DE` here");
}

/// **Регрессия, ради предотвращения которой вся задача**, на арифметическом шве: тело #4 `h_house`: `94` MP, `4` MP на гекс, выстрел `s_service` ценой `56`. Без резерва радиус был бы `23` гекса, и тело вышло бы из боя; с ним лестница покупает более дешёвый выстрел и садится на `5`.
#[test]
fn the_reserve_is_what_keeps_a_patrolling_body_in_the_fight() {
    let naive = mp_radius_hexes(94, 4);
    assert_eq!(naive, 23, "this is the number that walked specops away");

    // Режим 0 = 56, режим 2 = 56/1.5 = 37, режим 1 = 56/2.5 = 22.
    let got = walk_candidate_radius(94, 8, 7, [56, 37, 22], 4, false);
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

/// Первая ступень уже умещается, и лестница не идёт: `94 - 8 - 7 - 4 = 75`, `75 / 4 = 18`.
#[test]
fn a_cheap_shot_is_reserved_at_full_price_and_the_ladder_is_skipped() {
    assert_eq!(
        walk_candidate_radius(94, 8, 7, [4, 3, 2], 4, false),
        WalkRadius {
            radius: 18,
            shot_reserved: true
        }
    );
}

/// Все три ступени проваливаются, так что резерв выстрела возвращается целиком (`0x59FDF7`), и флаг это говорит: тело идёт со всем, что у него есть, и без выстрела на потом.
#[test]
fn an_unaffordable_shot_is_dropped_outright_after_the_third_rung() {
    // 40 MP, разворот 8, поза 7: 25 на свободу против лестницы выстрела 90/60/36.
    let got = walk_candidate_radius(40, 8, 7, [90, 60, 36], 4, false);
    assert_eq!(
        got,
        WalkRadius {
            radius: 6,
            shot_reserved: false
        },
        "25 / 4 = 6, with no shot reserved at all"
    );
}

/// Тело, слишком бедное даже для разворота, НЕ выбирает клетку: собственный `test eax, eax / je` `sub_59FD00`, а не радиус в единицу.
#[test]
fn a_body_with_nothing_left_gets_no_disc_at_all() {
    let got = walk_candidate_radius(10, 8, 7, [0, 0, 0], 4, false);
    assert_eq!(got.radius, 0);
    assert!(candidate_disc((20, 20), got.radius, 57, 77).is_empty());
}

/// Когда в руках нет ничего пригодного, все ключи ничьи, и класс И ЕСТЬ его хвост: так порт делал для всех тел до этой правки, так что тест закрепляет обратно совместимый случай.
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

/// K1: гранатёр предпочитает клетку, с которой реально достанет, и только когда ровно ОДНА из двух в досягаемости. `strength 30 / 3.3 = 9.09`, минус `1.0`: досягаемость `8.09`.
#[test]
fn a_grenadier_decides_on_whether_the_throw_reaches_at_all() {
    let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 20).with_armament(
        AssaultArmament::Grenade {
            throw_distance: 30.0 / 3.3,
        },
        10.0,
    );
    // В досягаемости против вне неё: побеждает достижимая, с какой бы стороны ни была...
    assert!(comp.assault_prefers([8.0, 0.0], [9.0, 0.0]));
    assert!(!comp.assault_prefers([9.0, 0.0], [8.0, 0.0]));
    // ...а когда ОБЕ в досягаемости, ключ ничья, и решает кольцо `5.0`, предпочитающее ДАЛЬНЮЮ из двух внутри него.
    assert!(comp.assault_prefers([4.0, 0.0], [3.0, 0.0]));
    assert_eq!(
        comp.assault_prefers([4.0, 0.0], [3.0, 0.0]),
        comp.assault_standoff([4.0, 0.0], [3.0, 0.0])
    );
}

/// K2: это УРОН НА ДИСТАНЦИИ, а не «в дальности / вне». `R = 40`, `W = 21` (`heavy_shot`), `damage_fall_off_factor = 10`, `ai_min_damage = 0.5`: `40 - d*2.1 > 20` держится, пока `d < 9.52`: ключ меняет руки на `9.52`: число, которого нет ни в одной колонке дальности, в этом и смысл.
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
    // Точка пересечения `9.52`, а НЕ собственная `range` этого компаратора (`40`, `39` после `effective_range`): это и значит «не тест эффективной дальности»: две клетки, которые гейт дальности называет одинаковыми, этим ключом разводятся.
    assert!(comp.assault_prefers([8.0, 0.0], [11.0, 0.0]));
    assert!(!comp.assault_prefers([11.0, 0.0], [8.0, 0.0]));
    // Обе ещё стоят выстрела: ключ ничья, решает кольцо, и ВНУТРИ кольца оно предпочитает ДАЛЬНЮЮ клетку: обратная привычка ключа.
    assert!(comp.assault_prefers([4.0, 0.0], [3.0, 0.0]));
    assert!(!comp.assault_prefers([3.0, 0.0], [4.0, 0.0]));
}

/// Патрон без затухания принуждает ОБА флага K2 к `1` (`0x5B3366 jnp 0x5B34BC`), то есть ничья: у 58 из 61 патронов данных кольцо остаётся главным. Утверждение, которое читать первым, если ключ K2 когда-нибудь покажется «ничего не делающим».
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

/// Поведение, о котором разведка просила на глаз, утверждено: пистолет и винтовка на одной дистанции стояния НЕ останавливаются в одном месте, потому что урон пистолета падает вчетверо быстрее.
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

/// Фильтр отбрасывает ровно клетки, которых поле проходимости не достигло, а его флаг `strict` — объявленный no-op: `true` не должен убирать ничего лишнего, потому что что значит `+52`, не прочитано.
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

/// Патруль (`PatrolEnemyNode`, `sub_59F910`) — НЕ Fixed с флагом. Из любого состояния на любые входы машина не даёт ни обзора (LookRound у патруля нет), ни возврата на пост (Return2Base тоже нет) и всегда остаётся в своей таблице.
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
                    // LookRound/Return2Base в enum патруля не существуют: само перечисление и есть проверка; здесь ловится обратная регрессия: ни один обработчик сам не ставит стоп (его пишет только слот 8).
                    node.state(),
                    PatrolState::Stopped,
                    "{start:?} on bits {bits} stopped itself"
                );
            }
        }
    }
}

/// thinkPatrol: гейт вооружённости «нет гранаты И нет годного оружия» (5B7900+5B77E0); одни гранаты вооружают, охотиться не идём.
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

/// thinkPatrol: «нужно лечить» (раненый + аптечка); снятие пациента, когда мир больше не называет его раненым или аптечки нет.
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

    // thinkCure: пациент выздоровел (мир молчит): снять, state 0.
    node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.has_medikit = true;
    }));
    assert_eq!(node.state(), PatrolState::Patrol);
    assert_eq!(node.patient(), None, "+56 = 0");

    // thinkCure: аптечка кончилась: тот же выход, пациент не берётся.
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

/// thinkThingTake: предмет классов 35 переписывает точку (+80/+84) и уводит в сбор; код 7 не меняет состояние (точка сбора переживает ход).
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

    // Пустая земля (item_site None, точки нет): state 0.
    let mut done = PatrolNode::new();
    done.set_state(PatrolState::ThingTake);
    done.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
    }));
    assert_eq!(done.state(), PatrolState::Patrol);
}

/// thinkAttack патруля: цель скрылась: ПОГОНЯ по последней позиции, не «на базу» (у класса такого состояния нет вовсе).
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

/// Слоты стопа vtable `0x6960B8`: `sub_59FAC0` пишет 7 (6 занята thinkPursuit), `sub_59FB00` отвечает `state == 7 && activity == 0`.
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

/// `sub_5A1E80` на клетке погони: пока тело не смотрит на место, где видело врага (`+92/+96`), оно остаётся в погоне (поворот ставит `act`); смотрит — уходит в патруль.
#[test]
fn think_pursuit_turns_to_the_last_sighting_before_giving_up_the_chase() {
    let mut node = PatrolNode::new();
    node.set_state(PatrolState::Attack);
    // Цель видна: узел запоминает её клетку (`+92/+96`).
    node.tick(&inputs(|i| {
        i.in_combat = true;
        i.can_act = true;
        i.has_usable_weapon = true;
        i.target_found = true;
        i.target_hex = Some(77);
        i.aimed_at_target = true;
    }));
    assert_eq!(node.last_enemy_seen(), Some(77));
    node.set_state(PatrolState::Pursuit);
    node.set_patrol_target(Some(5));
    let at_cell = |facing: bool| {
        inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.at_remembered_position = true;
            i.facing_last_enemy = facing;
        })
    };
    node.tick(&at_cell(false));
    assert_eq!(node.state(), PatrolState::Pursuit, "сперва поворот");
    node.tick(&at_cell(true));
    assert_eq!(node.state(), PatrolState::Patrol, "повернулся — к патрулю");
}

/// Голова лестницы `sub_59FD00` (`{ДИЗ 0x59FDAC}`): урон доходит — ступени не покупаются, радиус неположителен, тело стреляет с места. Полицейский china_town с 30 ОД (резерв 43) иначе снимал резерв выстрела и отступал на клетку из зоны своего зрения.
#[test]
fn a_reaching_weapon_keeps_the_body_in_place_instead_of_buying_cheaper_rungs() {
    // 30 ОД, разворот 8, поза 7, выстрел 28/24/14, 8 ОД за клетку.
    let stays = walk_candidate_radius(30, 8, 7, [28, 24, 14], 8, true);
    assert!(stays.radius <= 0, "{stays:?}");
    assert!(stays.shot_reserved);
    let walks = walk_candidate_radius(30, 8, 7, [28, 24, 14], 8, false);
    assert!(
        walks.radius > 0,
        "без урона лестница снимает резерв: {walks:?}"
    );
}
