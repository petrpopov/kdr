//! Тесты стороны ИИ: кадр хода, выстрел, граната, выбор клетки стрельбы.

use super::*;

/// Вне боя сторона доигрывает вообще не действуя: боевой гейт `sub_59CCE0`, как делала компьютерная сторона до всякого дерева. Полный кадр получает только курсорный ребёнок (`sub_596870`), и каждый из трёх сдаёт ход своим тиком.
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

/// Сторона без тел доиграна сразу, и её доля нулевая, а не деление на ноль.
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

/// В бою за кадр действует ровно ОДНО тело, и тела ходят по порядку. «Кто действует» решает КУРСОР (`sub_596870`), а не «первое несыгравшее тело»: кадр отдаётся `order[cursor]`, и следующий ребёнок получает кадр только после того, как курсорный сообщил «отходил».
/// Поэтому кадр, на котором тело 4 доигрывает (кончились очки), кадра телу 7 не приносит: оно играет следующим.
#[test]
fn one_body_acts_per_frame_and_they_go_in_order() {
    let mut world = FakeWorld::armed_and_aimed(&[4, 7], 9);
    let mut side = AiSide::new(2);

    let first = side.tick(&mut world);
    assert_eq!(first.acted, Some(Act::Fire { body: 4, target: 9 }));
    assert_eq!(world.fired, vec![(4, 9)]);
    assert!(!first.done, "a body with MP left holds the turn");
    assert_eq!(side.cursor(), 0, "body 4 is still the cursor child");

    // Тело 4 исчерпало очки хода: ЕГО кадр доигрывает его, и курсор идёт дальше.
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

    // Кадр тела 7.
    let third = side.tick(&mut world);
    assert_eq!(third.acted, Some(Act::Fire { body: 7, target: 9 }));
    assert_eq!(world.fired, vec![(4, 9), (7, 9)]);
    assert!(!third.done);

    // Оба без очков: доигранный кадр тела 7 кончает сторону.
    world.sensed.entry(7).and_modify(|s| s.can_act = false);
    let fourth = side.tick(&mut world);
    assert!(fourth.done);
    assert_eq!(fourth.acted, None);
    assert_eq!(world.fired.len(), 2, "a played-out side fires nothing");
    assert_eq!(side.cursor(), 2, "cursor == хвост");
    assert_eq!(side.still_holding(), vec![]);
}

/// Тело, которому нечего атаковать, обозревает (три плеча `RotateActivity`), и ТОЛЬКО потом ход кончен. Раньше оно сидело в `LookRound` без действия и без доигрывания, из-за чего вражеская сторона живого прогона упёрлась в бюджет кадров.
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

    // Счётчик повторов `thinkBase` идёт по ХОДАМ, не по кадрам: каждый повтор объявляет ход доигранным («еще не время обернуться»), и телу надо отдать целые ходы, прежде чем оно сдастся и оглянется. Оригинал увеличивает ДО сравнения (`++counter >= 3`): два хода простоя и ТРЕТИЙ обзор, всего `RETRY_LIMIT` ходов, а не `RETRY_LIMIT + 1`.
    for _ in 0..crate::logic::ai_node::RETRY_LIMIT {
        side.tick(&mut world);
        side.begin_turn();
    }
    assert_eq!(side.state_of(1), Some(State::LookRound));

    // Плечо `0` ставится в самый кадр ВХОДА узла в обзор: это последний кадр цикла выше, поэтому проверяется журнал, а не свежий цикл.
    assert_eq!(world.swept, vec![(1, 0)]);

    // Плечи `1` и `2` следуют по одному на кадр, затем узел уходит в `Base`.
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

/// Тело, вовсе не способное повернуться, ход не держит: ветка, застопорившая живой прогон, закрыта с обеих сторон.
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

    // Три хода поднимают счётчик до `RETRY_LIMIT`; ЧЕТВЁРТЫЙ его читает и уходит в обзор.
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

/// Угловой гейт: тело с чистой линией огня, смотрящее НЕ ТУДА, сначала поворачивается: `thinkAttack` ставит `RotateActivity` вместо выстрела.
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
    // Выстрела в этом кадре НЕ было, хотя линия огня чиста.
    assert!(world.fired.is_empty());
    assert_eq!(world.turned, vec![(1, 9)]);
}

/// ...а повернувшись, то же тело стреляет, а не поворачивается снова.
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

/// Гейт проверяется ДО линии огня: тело, не повёрнутое и не способное стрелять, поворачивается, а не проваливается к подходу.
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
    // Не подход: ветка, перед которой этот порядок поставлен.
    assert!(world.approached.is_empty());
}

/// Без линии огня ШТУРМОВОЕ тело идёт к цели вместо выстрела: собственное «|A|thinkAttack: подойдем поближе» движка.
#[test]
fn an_assault_body_without_a_line_of_fire_approaches_instead() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| {
        s.aimed_at_target = false;
        s.assault = true;
    });
    world.line_refused.insert(1);
    let mut side = AiSide::new(2);
    // `thinkFixed` тратит первый кадр на перевод узла в `thinkAttack` (`AssaultNode::tick_fixed` воспроизводит «ставит состояние 2 и продолжает думать»); подход делает кадр ПОСЛЕ.
    side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Attack));
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 5 }));
    assert!(world.fired.is_empty());
    assert_eq!(world.approached, vec![(1, 5)]);
}

/// Отказ ЛИНИЕЙ огня (тело или стена на линии; у движка — прерывание `1` первой пули): «подойдем поближе», ход не сдаётся.
#[test]
fn a_shot_refused_by_the_line_still_approaches_instead_of_giving_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.refuse_fire.insert(1);
    world.line_refused.insert(1);
    world.sensed.entry(1).and_modify(|s| {
        s.assault = true;
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world); // thinkFixed -> Attack
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 5 }));
    assert_eq!(world.approached, vec![(1, 5)]);
}

/// Отказ ФАБРИКИ (ОД на брошенный режим), когда урон доходит или идти некуда: фаза `3` {ПСК `sub_5A5B10`, ветка `sub_5B71A0 == 0`} — ход сдан, к цели не идут.
#[test]
fn a_factory_refused_shot_within_damage_reach_gives_the_turn_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.refuse_fire.insert(1);
    world.sensed.entry(1).and_modify(|s| {
        s.assault = true;
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world); // thinkFixed -> Attack
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(world.approached.is_empty());
}

/// Отказ фабрики, когда урон не доходит и ОД хватает больше чем на две клетки: фаза `1` — кадр спустя тело ЗАНОВО выбирает клетку обстрела; повторный отказ в том же ходу сдаёт ход.
#[test]
fn a_factory_refused_shot_out_of_damage_reach_repicks_the_firing_cell_once() {
    let run = |repick: bool| {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.refuse_fire.insert(1);
        if repick {
            world.refused_shot_repicks.insert(1);
        }
        world.sensed.entry(1).and_modify(|s| {
            s.patrols = true;
        });
        let mut side = AiSide::new(2);
        let mut acts = Vec::new();
        for _ in 0..12 {
            let tick = side.tick(&mut world);
            if let Some(act) = tick.acted {
                acts.push(act);
                if matches!(act, Act::GaveUp { .. }) {
                    break;
                }
            }
        }
        assert!(world.approached.is_empty());
        (world.reposition_calls.len(), acts)
    };
    let (ends_picks, ends_acts) = run(false);
    let (repick_picks, repick_acts) = run(true);
    assert_eq!(
        ends_acts.last(),
        Some(&Act::GaveUp { body: 1 }),
        "{ends_acts:?}"
    );
    assert_eq!(
        repick_acts.last(),
        Some(&Act::GaveUp { body: 1 }),
        "{repick_acts:?}"
    );
    assert_eq!(
        repick_picks,
        ends_picks + 1,
        "phase 1 must reopen the firing-cell pick exactly once before the turn is given up"
    );
}

/// То же положение на ФИКСИРОВАННОМ теле не должно давать хода на цель: ветка кода `1` `sub_59CEB0` («нет линии огня - добавляем врага в список игнорирования») маршрутизации не содержит вовсе; единственные два вызова маршрутизации (`0x0059d353 call 0x55c2e0` и `0x0059d36a call 0x5b81b0`)
/// стоят внутри блока компаратора, который идёт к выбранной КЛЕТКЕ, а не к врагу. Прямой подход, который порт давал фиксированному классу, был выдумкой, и тест падает, как только он вернётся.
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

/// Гранатная ветка thinkAttack штурмовика (`5A5B10:375-381`): гейт прошёл (`sub_5B7900` && (`v79 == 0` || `sub_5B4310`)) → бросок, а не выстрел и не сближение.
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

/// ...а провал ГЕЙТА (`v79 != 0` и граната никого второго не накрывает): падение к обычному выстрелу тем же кадром; хвост `sub_5B77E0` вернул оружие в руки.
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

/// Гейт прошёл, но бросок не состоялся (`sub_5B71A0 == 0`, в т.ч. «небезопасно» `sub_5B5E50`): `*(this+12) = 3`: ход сдан, к выстрелу/сближению ветка НЕ падает.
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

/// У фиксированного листа гранатной ветки нет вовсе (`sub_59CEB0` её не зовёт): гейт его не спрашивают.
#[test]
fn a_fixed_body_is_never_asked_for_the_grenade_gate() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    let mut side = AiSide::new(2);
    let _ = side.tick(&mut world);
    let _ = side.tick(&mut world);
    assert!(world.grenade_asked.is_empty());
    assert_eq!(world.fired.len(), 2, "стреляет как стрелял");
}

/// Фиксированное тело ХОДИТ, к клетке, выбранной `FixedHexComparator`, на ВТОРОМ ходу, как у движка: в ход первого появления цели выбор принадлежит `thinkBase` (`sub_59D950`), а он пропускает его целиком, когда тело уже может попасть оттуда, где стоит. Собственный блок `thinkAttack`
/// (его и проверяет тест: он всегда берёт `sub_5B30F0`) идёт на ходах после ([`AiSide::comparator_for`]).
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

/// ...а в ход ПЕРВОГО появления цели выбирает `thinkBase` компаратором своей ветки, но только если тело ещё не может попасть.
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

/// `sub_5B6130`: страж, который уже может попасть, пост не покидает, и единственная возможность хода тратится всё равно, так что `thinkAttack` в тот же ход тоже не выбирает.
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

/// ...и только ОДИН раз за ход: блок движка гейтится по `*(this+12) == 1`, а сам блок пишет туда `2`. Второй кадр того же хода стреляет, а не спрашивает снова.
#[test]
fn the_firing_cell_is_chosen_once_per_turn_and_again_after_it_ends() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    // Вне дальности, так что `thinkBase` на первом ходу действительно выбирает.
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

/// Компаратор, выбравший клетку, на которой тело уже стоит, не сбой: `jne` движка просто не берётся, и проход проваливается к повороту и выстрелу в ТОМ ЖЕ кадре; отказанная перепозиция обязана пускать тело стрелять в этом кадре.
#[test]
fn staying_on_the_chosen_cell_falls_straight_through_to_the_shot() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    let mut side = AiSide::new(2);
    // Ход один — `thinkBase`; собственный блок `thinkAttack` открывается на ходу два.
    side.tick(&mut world);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(world.reposition_calls, vec![(1, 5)], "it WAS asked");
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 5 }));
}

/// Штурмового тела не спрашивают, где стоять: тело его собственного компаратора не прочитано, и проводка к фиксированному была бы выдумкой. Уровня `assert_ne!`, потому что «спросили и отказали» и «не спрашивали» по одному акту не различить.
#[test]
fn an_assault_body_is_never_asked_for_a_firing_cell() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| s.assault = true);
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);
    // Та же двухкадровая форма, что у теста подхода выше: кадр один только ставит узел в `thinkAttack`.
    side.tick(&mut world);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert!(
        world.reposition_calls.is_empty(),
        "the step that would call it, sub_5A5730, is unread -- see Inputs::repositioning"
    );
    assert_ne!(tick.acted, Some(Act::Reposition { body: 1, target: 5 }));
}

/// Классы обязаны спрашивать разное, а один из четырёх вовсе не спрашиваться. Если проводка схлопнется в один ответ, все формульные тесты пройдут, и упадёт только это.
#[test]
fn each_leaf_class_asks_for_its_own_comparator() {
    let cases = [
        // (patrols, tech, expected)
        (false, false, Some(HexComparatorKind::Assault)),
        // `patrol` -> `sub_5B31A0`, `patroltech` -> `sub_5B31C0`; оба были `None`, пока набор кандидатов считали нерасшифровываемым: это `sub_5B47D0` на ТЕКУЩЕЙ клетке с радиусом `ai_node::walk_candidate_radius`.
        (true, false, Some(HexComparatorKind::Patrol)),
        (true, true, Some(HexComparatorKind::WalkingTech)),
        // `fixedtech`: единственный вражеский класс без вызывающего `sub_5B48A0`.
        (false, true, None),
    ];
    for (patrols, tech, expected) in cases {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.patrols = patrols;
            s.tech = tech;
            // Вне дальности отсюда, так что `thinkBase` вообще доходит до компаратора.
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

/// Проверка, которую просила разведка, на шве, а не в формуле: патрульное и стационарное тело, чувствующие того же врага с того же расстояния, НЕ должны выходить отсюда одинаково. Они различаются одним полем `Sensed`, так что объяснить это может только класс.
/// Половина предикатов этой проверки — `ai_node::tests::a_patrol_and_a_stationary_body_choose_opposite_cells`: они идут к противоположным концам одного диска.
#[test]
fn a_patrol_and_a_stationary_guard_do_not_choose_alike() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 5);
    world.sensed.entry(2).and_modify(|s| s.patrols = true);
    // Ни одно не может вступить в бой оттуда, где стоит: иначе `sub_5B6130` отправляет стража прямо в `thinkAttack`, и клетка не выбирается вовсе. Это значит и что каждое доигрывает ход сразу после выбора, и второе тело получает кадр.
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
    // Патруль СПРАШИВАЕТСЯ теперь, и со своим предикатом; раньше не спрашивался вовсе, из-за чего тест проходил по неверной причине.
    assert_eq!(world.reposition_calls, vec![(1, 5), (2, 5)]);
    assert_eq!(
        world.reposition_kinds,
        vec![HexComparatorKind::Assault, HexComparatorKind::Patrol],
        "the guard rates cells like an assault one; the patrol like a patrol"
    );
}

/// «нет линии огня - добавляем врага в список игнорирования» (ветка прерывания `1` `sub_59CEB0`): тело, не способное стрелять в первого видимого врага, кладёт его в список игнорирования узла и ПЕРЕФОКУСИРУЕТСЯ на следующего, а не сдаёт ход: кадр сообщает [`Act::Retarget`], узел остаётся в `Attack`, выстрел ложится на второго врага в следующем кадре.
#[test]
fn a_body_without_a_line_retargets_the_next_visible_enemy() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
    // Два видимых врага; стрелять можно только во второго.
    world.visible = vec![9, 10];
    world.aimed_bodies.insert(10);
    world.stands_on.insert(9, 900);
    world.stands_on.insert(10, 1000);
    let mut side = AiSide::new(2);

    // Кадр 1: фокус 9, линия огня отказана, список игнорирования его принимает.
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

    // Кадр 2: фокус перешёл на 10, чья линия чиста: выстрел идёт в НЕГО.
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

/// Та же ветка БЕЗ следующей цели. `sub_5B60F0` — «человек и сидит», а не «есть MP». СТОЯЩЕЕ тело (кадр 1 уводит фокус на второго врага, кадр 2 исчерпывает ignore-набор) попадает в ветку завершения: ход сыгран, список НЕ чистится: его чистит только да-ветка (сидит) и ретейк.
#[test]
fn a_standing_body_with_nowhere_to_retarget_keeps_the_list_and_gives_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
    // Два видимых врага, НИ У ОДНОГО нет линии огня: кадр 1 перефокусируется с 9, кадр 2 стоит перед исчерпанным набором.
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

/// Лог 2026-10-14 (china_town): полицейский-патруль повёрнут на цель, выстрел отказан (линию закрыл свой охранник), а ход сдан с 51 ОД — подход гейтился «клетка цели достижима», а её занимает сама цель. У движка ветка кода `1` гейта нет: подход идёт по маршруту «подойдем поближе» ([`Sensed::approach_route`]).
#[test]
fn a_patrol_whose_shot_is_refused_approaches_even_though_the_target_cell_is_occupied() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.refuse_fire.insert(1);
    // Линию закрыл свой охранник.
    world.line_refused.insert(1);
    world.sensed.entry(1).and_modify(|s| {
        s.patrols = true;
        // Клетку цели занимает цель: волна туда не входит никогда.
        s.route_to_target = false;
        s.approach_route = true;
    });
    let mut side = AiSide::new(2);
    let mut acted = None;
    for _ in 0..8 {
        let tick = side.tick(&mut world);
        if tick.acted.is_some() {
            acted = tick.acted;
            if matches!(acted, Some(Act::Approach { .. } | Act::GaveUp { .. })) {
                break;
            }
        }
    }
    assert_eq!(acted, Some(Act::Approach { body: 1, target: 5 }));
    assert_eq!(world.approached, vec![(1, 5)]);
}

/// Линия закрыта, но подходить некуда (маршрут пуст): ход сдан, как фаза `3` движка.
#[test]
fn a_patrol_with_no_approach_route_gives_its_turn_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.refuse_fire.insert(1);
    world.line_refused.insert(1);
    world.sensed.entry(1).and_modify(|s| {
        s.patrols = true;
        s.route_to_target = true;
        s.approach_route = false;
    });
    let mut side = AiSide::new(2);
    let mut acted = None;
    for _ in 0..8 {
        let tick = side.tick(&mut world);
        if tick.acted.is_some() {
            acted = tick.acted;
            if matches!(acted, Some(Act::Approach { .. } | Act::GaveUp { .. })) {
                break;
            }
        }
    }
    assert_eq!(acted, Some(Act::GaveUp { body: 1 }));
    assert!(world.approached.is_empty());
}
