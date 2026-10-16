//! Тесты стороны ИИ: классы тел, возврат на пост, лечение, патруль и смешанные стороны.

use super::*;

/// Каждое из пяти новых поведений должно само кончать ход стороны: проверка, которая поймала бы ловушку `thinkWeaponSearch`, и дешёвая.
#[test]
fn every_new_civilian_class_plays_its_turn_out() {
    let behaviours = [
        CivilianBehaviour::Bot {
            kind: BotKind::Advertising,
        },
        CivilianBehaviour::Bot {
            kind: BotKind::Trading,
        },
        CivilianBehaviour::Bot {
            kind: BotKind::Repair,
        },
        CivilianBehaviour::Bus,
        CivilianBehaviour::Alarmist,
    ];
    for behaviour in behaviours {
        let mut world = civilian_world(&[1, 2], behaviour);
        let mut side = AiSide::new(8);
        let mut done = false;
        for _ in 0..16 {
            let tick = side.tick(&mut world);
            assert!(!tick.exhausted, "{behaviour:?} hit the frame budget");
            if tick.done {
                done = true;
                break;
            }
        }
        assert!(done, "{behaviour:?} never played out");
    }
}

/// Безоружный враг рядом с лежащим оружием идёт в `thinkWeaponSearch` -> `thinkWeaponTake` (клетка предмета паркуется на узле), ходит к ней и на прибытии выполняет `sub_5B8460`, после чего уходит домой (`Return2Base`), а не крутится на месте.
#[test]
fn an_unarmed_body_walks_to_the_weapon_site_takes_it_and_heads_home() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.has_usable_weapon = false;
        s.target = None;
        s.aimed_at_target = false;
        s.weapon_site = Some(300);
    });
    world.weapon_sites.insert(1, 300);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert_eq!(
        side.state_of(1),
        Some(State::WeaponSearch),
        "клетка предмета запаркована; в WeaponTake узел перейдёт следующим проходом"
    );
    assert_eq!(
        world.walked_to,
        vec![(1, 300)],
        "первый кадр уходит на ходьбу к предмету"
    );
    assert!(
        world.weapons_taken.is_empty(),
        "подбор — только на прибытии"
    );

    // Прибытие: тело стоит на клетке предмета.
    side.begin_turn();
    world.stands_on.insert(1, 300);
    side.tick(&mut world);
    assert_eq!(
        world.weapons_taken,
        vec![(1, 300)],
        "хвост sub_5B8460 выполнен на клетке"
    );
    assert_eq!(
        side.state_of(1),
        Some(State::Return2Base),
        "взял (или предмет пропал) — домой, как у тела sub_59F030"
    );

    // Дом задан: Return2Base уводит тело на спавн-клетку (ходьба тем же ходом).
    side.begin_turn();
    world.spawn_hexes.insert(1, 100);
    world.sensed.entry(1).and_modify(|s| s.at_home = false);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.walked_to,
        vec![(1, 300), (1, 100)],
        "взял — и ушёл домой, как у тела sub_59F030"
    );
}

/// `thinkReturn2Base` ходит ДОМОЙ на спавн-клетку, и по прибытии (`at_home` из мира) узел снимается в `Base`: состояние живёт, а не сваливается мгновенно, как при константе `at_home == true`.
#[test]
fn a_body_with_a_target_gone_walks_home_to_its_spawn_cell() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    let mut side = AiSide::new(2);
    // Ход 1: цель взята (thinkBase -> Attack).
    side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::Attack));

    // Ход 2: мир снял цель, дом известен: thinkAttack отвечает «врагов нет - на базу», и ходьба домой начинается В ТОМ ЖЕ ХОДЕ (обработчик строит маршрут сам, `sub_59E8E0`).
    side.begin_turn();
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.at_home = false;
    });
    world.spawn_hexes.insert(1, 77);
    let tick = side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::Return2Base));
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to, vec![(1, 77)], "уходит на спавн-клетку");

    // Ход 3: прибытие: at_home = true из мира -> узел в Base.
    side.begin_turn();
    world.stands_on.insert(1, 77);
    world.sensed.entry(1).and_modify(|s| s.at_home = true);
    side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::Base));
}

/// Штурмовой ВСТАЁТ на клетку AssaultHex, а не подходит вплотную: `firing_cell` даёт победителя, он пишется В ПАРУ CHASE-ПОЛЕЙ (`+72/+76`, `remembered_enemy`), ходьба идёт к ПОБЕДИТЕЛЮ, не к цели.
#[test]
fn an_assault_body_takes_the_firing_cell_into_its_chase_fields_and_walks_there() {
    let mut world = assault_world(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.aimed_at_target = false;
        s.target_in_weapon_range = false;
    });
    world.firing_cells.insert(1, 42);
    let mut side = AiSide::new(2);
    // Ход 1: thinkFixed берёт цель (state 2) и тратит ход; ход 2 — первый проход thinkAttack, в котором `sub_5A5730` выбирает клетку.
    side.tick(&mut world);
    side.begin_turn();
    let tick = side.tick(&mut world);

    assert_eq!(
        world.firing_cells_asked,
        vec![1],
        "sub_5A5730 спрошен ровно один раз за ход"
    );
    assert_eq!(
        side.node_of(1).and_then(|node| match node {
            Node::Assault(node) => Some(node.remembered_enemy()),
            _ => None,
        }),
        Some(Some(42)),
        "победитель записан в chase-поля узла"
    );
    assert_eq!(
        world.walked_to,
        vec![(1, 42)],
        "ходьба к клетке обстрела, НЕ к цели (9)"
    );
    assert_eq!(tick.acted, Some(Act::Reposition { body: 1, target: 9 }));
}

/// Победитель == своя клетка: ходьбы нет, кадр падает к повороту-выстрелу тем же проходом («caller падает к триггерам тем же кадром»), клетка в полях.
#[test]
fn a_firing_cell_equal_to_the_body_cell_falls_through_to_the_shot() {
    let mut world = assault_world(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = true);
    world.firing_cells.insert(1, HOME_HEX);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    side.begin_turn();
    side.tick(&mut world);

    assert_eq!(world.walked_to, vec![], "ходить некуда");
    assert_eq!(world.fired, vec![(1, 9)], "выстрел тем же кадром");
    assert_eq!(
        side.node_of(1).and_then(|node| match node {
            Node::Assault(node) => Some(node.remembered_enemy()),
            _ => None,
        }),
        Some(Some(HOME_HEX)),
        "победитель пишется и когда он совпадает с собственной клеткой"
    );
}

/// Резерв исчерпан: `firing_cell` отвечает `None`, узел не получает клетку, и кадр падает к выстрелу: прежнее «обычное сближение» штурмового отменено.
#[test]
fn no_firing_cell_means_no_chase_write_and_no_walk() {
    let mut world = assault_world(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = true);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(world.firing_cells_asked, vec![1]);
    assert_eq!(
        side.node_of(1).and_then(|node| match node {
            Node::Assault(node) => Some(node.remembered_enemy()),
            _ => None,
        }),
        Some(None),
        "None оригинала не пишет в +72/+76"
    );
    assert_eq!(world.fired, vec![(1, 9)]);
}

/// Раненый с аптечкой лечится: `self_heal` спрашивается в верху `thinkBase` один раз за ход, и ход после этого доигрывается.
#[test]
fn a_wounded_body_at_base_self_heals_once_per_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert_eq!(world.healed, vec![1], "thinkBase зовёт sub_5B85B0 в верху");
    assert!(
        side.spent_count() == 1,
        "лечение не держит ход открытым: тело отходившее"
    );

    // Новый ход: новая попытка лечения (каждый ход, как у движка).
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(world.healed.len(), 2);
}

/// Мир не отвечает `weapon_site`: безоружное тело по-прежнему доигрывает ход (а не виснет в WeaponSearch).
#[test]
fn an_unarmed_body_with_no_weapon_site_gives_the_turn_up() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.has_usable_weapon = false;
        s.target = None;
        s.aimed_at_target = false;
    });
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::WeaponSearch));
    assert!(tick.done, "телу некуда идти — ход окончен");
    assert!(world.walked_to.is_empty() && world.weapons_taken.is_empty());
}

/// Патруль ведёт собственная машина (`Node::Patrol`), и `patroltech` — тоже она: `PatrolTechEnemyNode` — три состояния патруля (`thinkPatrol`/`thinkAttack`/`thinkPursuit`) без лечения, сбора и охоты за оружием ([`PatrolNode`], `Inputs::tech`). На листе машина не гналась ни за стрелком, ни за последним врагом.
#[test]
fn the_patrol_class_and_patroltech_both_get_the_patrol_node() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
    });
    world.sensed.entry(2).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
        s.tech = true;
    });
    let mut side = AiSide::new(2);
    // Полный кадр получает только курсорный ребёнок, поэтому узел тела 2 строится на ЕГО кадре, втором.
    side.tick(&mut world);
    side.tick(&mut world);
    assert!(
        matches!(side.node_of(1), Some(Node::Patrol(_))),
        "patrol -> PatrolEnemyNode"
    );
    assert!(
        matches!(side.node_of(2), Some(Node::Patrol(_))),
        "patroltech -> PatrolTechEnemyNode, the patrol node without the human states"
    );
}

/// Раненый союзник (<50% HP) с аптечкой в запасе: тело идёт к нему и лечит (`sub_5B4490(healer, patient)`); повторный вызов не лечит дважды: пациент снят, узел в thinkPatrol. Пациент живёт НА УЗЛЕ (+56).
#[test]
fn a_wounded_ally_gets_the_patrol_medic_and_one_cure_only() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
        s.has_medikit = true;
        s.wounded_ally = Some(7);
    });
    world.cure_ok = true;
    world.distance_answer = Some(5.0);
    let mut side = AiSide::new(2);

    // Далеко: узел в Cure, нога ведёт к клетке пациента.
    world.stands_on.insert(1, 100);
    let first = side.tick(&mut world);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Cure)),
        "|P|thinkCure"
    );
    assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.walked_to,
        vec![(1, HOME_HEX)],
        "подход — к КЛЕТКЕ пациента (55CAA0 у движка); у фейка это HOME_HEX"
    );

    // В досягаемости: одно лечение, пациент снят, узел вернулся к thinkPatrol.
    world.distance_answer = None;
    let second = side.tick(&mut world);
    assert_eq!(
        second.acted,
        Some(Act::Cure {
            body: 1,
            patient: 7
        })
    );
    assert_eq!(world.cures, vec![(1, 7)]);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Patrol))
    );

    // Пациент выздоровел (мир больше не называет его раненым): Cure не возвращается.
    world.sensed.entry(1).and_modify(|s| s.wounded_ally = None);
    side.begin_turn();
    side.tick(&mut world);
    assert!(world.cures.len() == 1, "повторного лечения нет");
}

/// Событие 3 (смерть, `sub_518BC0` → подписчики Patrol/Assault), patrol-половина `sub_59FA50`: пациент `+56` умер: поле снято ДО машины, даже если мир в том же кадре всё ещё называет его раненым: `thinkCure` не держит Cure и мёртвого не лечит.
#[test]
fn a_dead_patient_is_forgotten_by_the_death_event_even_if_the_world_still_names_him() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
        s.has_medikit = true;
        s.wounded_ally = Some(7);
    });
    world.cure_ok = true;
    world.distance_answer = Some(5.0);
    world.stands_on.insert(1, 100);
    let mut side = AiSide::new(2);

    // Далеко: узел в Cure, пациент 7 живёт на узле.
    side.tick(&mut world);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Cure)),
        "|P|thinkCure"
    );

    // Тело 7 выбыло: событие 3 снимает пациента, узел падает в thinkPatrol, хотя `wounded_ally` всё ещё отвечает 7 и аптечка в запасе есть.
    world.gone_bodies.insert(7);
    side.tick(&mut world);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Patrol)),
        "sub_59FA50: patient +56 cleared by the death event"
    );
    assert!(world.cures.is_empty(), "мёртвого не лечат");
}

/// Assault-половина события 3 (`sub_5A4650`) спрашивается у мира в каждом кадре тика штурмового узла: «репортёр доклада умер? снимай доклад».
#[test]
fn the_assault_arm_asks_the_world_to_drop_dead_reporters() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.assault = true);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert_eq!(world.dead_reports, vec![1]);
}

/// Предмет классов 35 на земле: точка сбора переписывается, и тело собирает тройню подбора; после точки сбора thinkPatrol.
#[test]
fn the_patrol_collects_the_rally_point_and_returns_to_patrol() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
        s.item_site = Some(400);
    });
    world.stands_on.insert(1, 100);
    world.take_things_ok = true;
    world.next_draw = 42;
    let mut side = AiSide::new(2);

    let first = side.tick(&mut world);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::ThingTake)),
        "|P|thinkThingTake"
    );
    assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.walked_to,
        vec![(1, 400)],
        "точка сбора = клетка предмета (+80/+84)"
    );
    assert!(
        world.draws.is_empty(),
        "добыча предмета не переписывает точку патруля жеребьёвкой"
    );

    // На точке: тройня подбора + нормализация, затем thinkPatrol.
    world.stands_on.insert(1, 400);
    let second = side.tick(&mut world);
    assert_eq!(
        second.acted,
        Some(Act::TakeThings {
            body: 1,
            taken: true
        })
    );
    assert_eq!(world.things_taken, vec![(1, 400)]);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Patrol)),
        "sub_5A2330: LABEL_7 — state = 0"
    );
}

/// Живой прогон cityhall: наёмник дошёл до клетки с предметом, а поднять его не на что (5 MP при цене выше) — предмет остаётся, и
/// порт каждый кадр крутил «Patrol -> ThingTake -> подбор впустую -> Patrol», ход стороны вставал навсегда (страховка кадров
/// сбрасывалась ненулевым `acted`). У движка переход в ThingTake — только с НЕПУСТЫМ маршрутом ({ДИЗ 0x5A1AF6 `call sub_55C2E0`,
/// 0x5A1B01 `cmp eax,[ebp+var_3C]`, 0x5A1B04 `jz loc_5A1B80`}): тело, уже стоящее на клетке, идёт дальше по патрулю.
#[test]
fn a_patrol_standing_on_an_untakeable_item_finishes_its_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
        s.item_site = Some(400);
    });
    world.stands_on.insert(1, 400);
    world.take_things_ok = false;
    world.next_draw = 42;
    let mut side = AiSide::new(2);
    for _ in 0..50 {
        if side.tick(&mut world).done {
            break;
        }
    }
    assert!(
        side.still_holding().is_empty(),
        "тело на клетке неподнимаемого предмета держит ход: {}",
        side.stall_report()
    );
    assert!(
        world.things_taken.is_empty(),
        "пустой маршрут не входит в thinkThingTake, подбора нет: {:?}",
        world.things_taken
    );
}

/// Цель скрылась из thinkAttack: не «на базу» (его нет), а погоня по последней позиции (+80/+84 = +92/+96, state 6).
#[test]
fn a_patrol_that_loses_the_target_chases_where_it_last_saw_him() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.patrols = true;
        s.target_in_weapon_range = false;
    });
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);

    // Кадр 1: «я увидел врага!» -> thinkAttack (и рассылка 22.0: ветка thinkPatrol).
    side.tick(&mut world);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Attack))
    );

    // Кадр 2: цель скрылась: погоня по последней позиции.
    world.sensed.entry(1).and_modify(|s| s.target = None);
    let second = side.tick(&mut world);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Pursuit))
    );
    assert_eq!(
        second.acted,
        Some(Act::Patrol { body: 1 }),
        "нога погони — та же ходьба, клетка = последняя виденная"
    );
    assert_eq!(
        world.walked_to.last(),
        Some(&(1, TARGET_HEX)),
        "+92/+96 = клетка цели, туда и идём"
    );
}

/// Слоты стопа vtable `0x6960B8`: `sub_59FAC0` пишет СЕМЁРКУ, и `sub_59FB00` отвечает «остановлен» только у пустой активности.
#[test]
fn the_patrol_stopped_slot_writes_seven_and_answers_slot_seven() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
    });
    // Второе тело нужно лишь чтобы кольцо не опустело; даём ему доиграть за кадр.
    world.sensed.entry(2).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
    });
    let mut side = AiSide::new(2);
    // Узлы строятся на кадрах своих тел.
    side.tick(&mut world);
    side.tick(&mut world);
    assert!(matches!(side.node_of(1), Some(Node::Patrol(_))));

    // Тело покидает сторону: reep (`sub_5969D0`) снимает узел с дерева ЦЕЛИКОМ (`a_body_that_leaves_the_side_is_reaped_from_the_tree`); юнит-семантика слота 8 (`sub_59FAC0` пишет СЕМЁРКУ, не шестёрку: у патруля 6 занята thinkPursuit) остаётся в тестах `ai_node`.
    world.bodies.retain(|&b| b != 1);
    let tick = side.tick(&mut world);
    assert!(side.node_of(1).is_none(), "reep: узла нет");
    assert_eq!(side.child_order(), &[2], "и из списка детей");
    assert!(tick.done, "снятое тело не держит ход");
}

/// Безоружный гвардеец у подходящего оружия идёт в 4→5 и поднимает его, затем возвращается на пост.
#[test]
fn an_unarmed_guard_walks_to_a_dropped_weapon_picks_it_up_and_returns() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.has_usable_weapon = false;
        s.target = None;
        s.aimed_at_target = false;
        s.at_home = false;
        s.weapon_site = Some(400);
    });
    world.stands_on.insert(1, 100);
    world.spawn_hexes.insert(1, HOME_HEX);
    let mut side = AiSide::new(2);

    // 4: WeaponSearch, нога к клетке предмета.
    let first = side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::WeaponSearch));
    assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to, vec![(1, 400)]);

    // 5: прибытие: полный хвост `sub_5B8460`, затем Return2Base («взял, домой»).
    world.stands_on.insert(1, 400);
    let second = side.tick(&mut world);
    assert_eq!(
        second.acted,
        Some(Act::TakeWeapon {
            body: 1,
            taken: true
        })
    );
    assert_eq!(side.state_of(1), Some(State::Return2Base));

    // Возврат на пост: ходьба к спавну.
    world.walked_to.clear();
    let _third = side.tick(&mut world);
    assert_eq!(world.walked_to, vec![(1, HOME_HEX)], "домой = спавн-клетка");
}

/// Интеграционная приёмка: ПОЛНЫЙ ход смешанной ИИ-стороны (гвардия, патруль, штурмовик, patroltech, безоружный) доигрывается без предохранителя («this is a bug» не срабатывает), и каждый класс рапортует узнаваемо.
#[test]
fn a_mixed_side_plays_out_its_whole_turn_without_the_fuse() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3, 4, 5], 9);
    world.fire_ends_turn = true;
    // 1 — гвардия: стоит, считает пустые кадры, доигрывает.
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
    });
    // 2 — патруль: ходит (патрульная нога).
    world.sensed.entry(2).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
    });
    // 3 — штурмовик: видит цель, стреляет.
    world.sensed.entry(3).and_modify(|s| s.assault = true);
    // 4 — patroltech: лист с флагами, ходит.
    world.sensed.entry(4).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
        s.tech = true;
    });
    // 5 — безоружный: мир молчит об оружии, честно доигрывает.
    world.sensed.entry(5).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.has_usable_weapon = false;
    });
    let mut side = AiSide::new(2);

    // Три хода: штурмовик по прочитанному телу thinkFixed тратит кадр обнаружения на вход в thinkAttack (фаза 3), а стреляет со следующего хода, как в оригинале.
    for _ in 0..3 {
        side.begin_turn();
        let mut frames = 0;
        loop {
            let tick = side.tick(&mut world);
            frames += 1;
            assert!(
                !tick.exhausted,
                "предохранитель сработал на кадре {frames}: это баг, а не правило"
            );
            assert!(frames < MAX_FRAMES_PER_TURN, "ход не кончается сам по себе");
            if tick.done {
                break;
            }
        }
    }
    assert_eq!(side.spent_count(), 5, "все тела сыграли");
    assert!(
        !world.walked_to.is_empty(),
        "патруль и patroltech сходили с места"
    );
    assert!(
        world.fired.iter().any(|&(body, _)| body == 3),
        "штурмовик выстрелил"
    );
}

/// FixedTech state 2 — `sub_5A8910`, возврат НАПРАВЛЕНИЯ: после боя машина доворачивается на КУРС расстановки (`sub_5AE170(.., 0x87)`), а не идёт на клетку; прежняя проводка (at_home=true) сваливала Return2Base в Base мгновенно.
#[test]
fn a_fixedtech_returns_to_its_original_heading_not_to_a_cell() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.tech = true;
        s.at_spawn_heading = false;
    });
    world.spawn_facings.insert(1, 1.0);
    let mut side = AiSide::new(2);

    // Ход 1: цель есть -> Attack (техника стоит, компаратора у неё нет).
    side.tick(&mut world);
    // Ход 2: цель ушла -> thinkAttack отвечает «врагов нет» -> Return2Base = направление.
    world.sensed.entry(1).and_modify(|s| s.target = None);
    side.begin_turn();
    let second = side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::Return2Base));
    assert_eq!(
        second.acted,
        Some(Act::ReturnHeading { body: 1 }),
        "разворот НАПРАВЛЕНИЯ, а не шаг к клетке"
    );
    assert_eq!(world.heading_turns, vec![(1, 1.0)]);
    assert!(world.wandered.is_empty(), "техника не ходит");

    // Фейк повернул тело (`at_spawn_heading = true`): следующий проход Base.
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::Base));
}

/// AssaultTech в ожидании НЕ делает патрульный шаг без цели или сигнала (отличие от PatrolTech) и не охотится за оружием.
#[test]
fn an_assaulttech_standby_never_patrol_steps() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    // В сцене `assaulttech` читается `assault: true` (свой класс), а НЕ `patrols: true` (она у Patrol/PatrolTech): решает очередь «if assault { AssaultNode }» в тике.
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.assault = true;
        s.tech = true;
    });
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_ne!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert!(
        world.wandered.is_empty(),
        "никакого патрульного шага без цели"
    );
    assert!(
        world.weapon_site_asked.is_empty(),
        "у техники оружейных состояний нет"
    );
    assert_eq!(
        side.assault_state_of(1),
        Some(AssaultState::Fixed),
        "thinkFixed стоит на месте (после двух пустых проходов — sweep, не шаг)"
    );
}

/// PatrolTech патрулирует (точка всегда проходимая) и в атаке выбирает клетку WalkingTech-компаратором.
#[test]
fn a_patroltech_walks_its_patrol_and_picks_cells_like_a_walker() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.patrols = true;
        s.tech = true;
    });
    world.next_draw = 42;
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to, vec![(1, 42)]);

    // В бою: WalkingTech (`sub_5B31C0`).
    world.sensed.entry(1).and_modify(|s| {
        s.target = Some(9);
        s.target_in_weapon_range = false;
    });
    world.offer_reposition.insert(1);
    side.begin_turn();
    let second = side.tick(&mut world);
    assert_eq!(second.acted, Some(Act::Reposition { body: 1, target: 9 }));
    assert_eq!(world.reposition_kinds, vec![HexComparatorKind::WalkingTech]);
}
