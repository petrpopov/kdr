//! Тесты стороны ИИ: стойки, запас ходов, комплект, проигрыш хода.

use super::*;

/// Одинаковые оружие/цель/MP, разная стойка: разные выходы. Исчерпанный ignore-набор (кадр 1 — retarget, кадр 2 — набор пуст): СИДЯЩЕЕ тело встаёт (`sub_5B6D80`), чистит ignore и повторяет попытку; СТОЯЩЕЕ завершает ход с сохранённым списком. `can_act` у обоих одинаков и роли не играет.
#[test]
fn same_mp_but_different_stance_gives_different_outcomes() {
    let build = || {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = false);
        world.visible = vec![9, 10];
        world
    };

    // Сидит: встать (`5B6D80`), очистить ignore, продолжить попытку.
    let mut world = build();
    world.sensed.entry(1).and_modify(|s| s.is_sitting = true);
    world.stand_up_ok = true;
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
    assert_eq!(
        tick.acted,
        Some(Act::StandUp { body: 1 }),
        "сидящее тело встаёт — 5B6D80, а не ветка завершения"
    );
    assert!(!tick.done, "ход продолжается: попытка повторяется");
    match side.node_of(1) {
        Some(Node::Fixed(node)) => {
            assert!(
                node.ignored_targets().is_empty(),
                "да-ветка 5B60F0 чистит ignore перед повторной попыткой"
            );
        }
        other => panic!("expected the fixed leaf, got {other:?}"),
    }
    // Цикл затухает сам: встав, тело снова перебирает набор, но второй раз уже не встаёт: стоит, и исчерпанный набор завершает ход.
    let mut stood_twice = false;
    for _ in 0..8 {
        if side.tick(&mut world).done {
            break;
        }
        if world.stood_up.len() > 1 {
            stood_twice = true;
        }
    }
    assert!(!stood_twice, "вставание — ровно одно за кадр-цикл");
    assert_eq!(world.stood_up, vec![1]);

    // Стоит (та же рука, та же цель, тот же запас MP): ветка завершения, без вставания.
    let mut world = build();
    let mut side = AiSide::new(2);
    let first = side.tick(&mut world);
    assert_eq!(
        first.acted,
        Some(Act::Retarget {
            body: 1,
            ignored: 9
        })
    );
    let tick = side.tick(&mut world);
    assert!(tick.done, "стоящее тело завершает ход без вставания");
    assert!(world.stood_up.is_empty());
}

/// Не-да ветка `sub_5B60F0` — `sub_5B6D30`: игнор-набор исчерпан, боец НЕ сидит: сесть и сдать ход (`phase = 3`, [`Act::SitDown`]). Вставания нет, список не чистится; садится тот же кадр.
#[test]
fn a_standing_guard_sits_when_its_ignore_set_is_exhausted() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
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
    assert!(tick.done, "фаза 3 — ход сдан, как у движка");
    assert_eq!(
        tick.acted,
        Some(Act::SitDown { body: 1 }),
        "sub_5B6D30: не сидит — сесть на исходе"
    );
    assert_eq!(world.sat_down, vec![1]);
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Fixed(State::Attack)),
        "состояние не меняется: сесть и стоять в thinkAttack"
    );
}

/// `Fixed::thinkAttack` садится ПЕРЕД выстрелом (`sub_5B6D30` после пройденной проверки угла, перед `sub_5B6CA0`/`sub_5B71A0`): «стреляет сидя».
#[test]
fn a_fixed_guard_sits_before_firing() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    let mut side = AiSide::new(2);
    // Кадр 1: reposition (выбор клетки стационарного листа), кадр 2: доворот готов и выстрел; присед на том же кадре, что и выстрел.
    let _ = side.tick(&mut world);
    let second = side.tick(&mut world);
    assert_eq!(second.acted, Some(Act::Fire { body: 1, target: 9 }));
    // Каждый выстрел идёт только после `sub_5B6D30` того же прохода: сколько выстрелов, столько и приседов.
    assert_eq!(
        world.sat_down.len(),
        world.fired.len(),
        "5B6D30 перед каждым 5B71A0"
    );
    assert!(!world.fired.is_empty());
}

/// Осанка штурмового по здоровью (`sub_5A5B10`, `{ДИЗ}`): вопрос миру звучит на прицелившемся проходе, ПОСЛЕ доворота и до гранатной ветки/выстрела.
#[test]
fn an_assault_picks_its_stance_by_health_before_arming() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.assault = true);
    let mut side = AiSide::new(2);
    // Кадр 1: thinkFixed ставит узел в thinkAttack (тот же паттерн, что у гранатных тестов: begin_turn + второй кадр: attack_chain штурмового).
    side.tick(&mut world);
    side.begin_turn();
    let second = side.tick(&mut world);
    assert_eq!(second.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert_eq!(world.health_stanced, vec![1], "stance-by-health asked");
    assert_eq!(world.grenade_asked, vec![1], "гейт гранаты — после осанки");
    assert_eq!(world.fired, vec![(1, 9)]);
}

/// У `assaulttech` атаки тело `sub_5AB170`, а не `sub_5A5B10`: ни осанки по здоровью, ни гранатного гейта. Узел тот же (`AssaultEnemyNode`).
#[test]
fn assaulttech_neither_stances_by_health_nor_arms_grenades() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.assault = true;
        s.assault_tech = true;
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    side.begin_turn();
    side.tick(&mut world);
    assert!(
        world.health_stanced.is_empty(),
        "у 5AB170 нет осанки по здоровью"
    );
    assert!(world.grenade_asked.is_empty(), "у 5AB170 нет гейта гранаты");
    assert!(!world.fired.is_empty(), "стреляет без обеих веток");
}

/// Мир, отказавший во вставании, не крутит кадр впустую: тело доигрывает ход ([`Act::GaveUp`]), как у всякого отказа мира.
#[test]
fn a_world_that_refuses_the_stand_up_ends_the_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false)
        .and_modify(|s| s.is_sitting = true);
    world.visible = vec![9, 10];
    world.stand_up_ok = false;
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
    assert!(tick.done, "отказанный подъём доигрывает ход");
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert_eq!(
        world.stood_up,
        vec![1],
        "попытка встать была, но не удалась"
    );
}

/// Обработчик события `6` `sub_59CDC0`: выстрел В тело или ближе 5.0 пишет `2` в счётчик простоя, и следующий `thinkBase` сразу доходит до `++counter >= 3` и обозревает СРАЗУ, а не после двух тихих ходов. Штурмовое тело ЭТОГО НЕ ДЕЛАЕТ: его собственный обработчик события `6` поднимает флаг «в меня стреляли».
#[test]
fn a_shot_near_a_stationary_body_sweeps_on_the_next_think_base() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
        s.at_home = true;
        s.shot_fired_nearby = true;
    });
    let mut side = AiSide::new(2);

    side.tick(&mut world);
    assert_eq!(
        side.state_of(1),
        Some(State::LookRound),
        "пора оборачиваться: the shot put the counter on the threshold"
    );
}

/// Обработчик кодов `4`/`5` («сработала реакция или увидел нового врага») гонит `sub_473D30(this+22)` ДО ретейка, так что список, построенный в этом ходу, реакцию не переживает.
#[test]
fn a_reaction_clears_the_ignore_list() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
    // Два видимых врага, НИ У ОДНОГО нет линии огня: кадр 1 перефокусируется с 9.
    world.visible = vec![9, 10];
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    match side.node_of(1) {
        Some(Node::Fixed(node)) => {
            assert_eq!(
                node.ignored_targets(),
                &[9],
                "precondition: the retarget took"
            );
        }
        other => panic!("expected the fixed leaf, got {other:?}"),
    }

    // Реакция: входы ТОГО ЖЕ кадра несут код `4` (движок пишет его в поле прерывания узла, пока играет ходьба). Список очищен.
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.target = None)
        .and_modify(|s| s.aimed_at_target = false);
    let mut node = match side.node_of(1) {
        Some(Node::Fixed(node)) => node,
        other => panic!("expected the fixed leaf, got {other:?}"),
    };
    node.push_ignored(77);
    use crate::logic::activity::Interrupt;
    node.tick(&Inputs {
        in_combat: true,
        has_usable_weapon: true,
        target_found: true,
        can_act: true,
        interrupt: Interrupt::Reaction,
        ..Default::default()
    });
    assert!(
        node.ignored_targets().is_empty(),
        "sub_473D30(this+22): the reaction wipes the list"
    );
}

/// `thinkMedkitTake`: ветка `sub_5B8840(this+64)` из `thinkBase` паркует узел в состоянии `7` с клеткой предмета на нём, общий помощник ведёт тело туда, и прибытие зовёт `sub_5B64B0` («возьмем, если сможем»), прежде чем узел уходит в `Return2Base`. Случай назывался «PursueLastSeen»; собственные строки обработчика говорят иное.
#[test]
fn a_kit_site_walks_the_guard_to_the_item_and_takes_it() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
        s.at_home = true;
        s.kit_site = Some(400);
    });
    world.stands_on.insert(1, 100);
    world.take_kit_ok = true;
    let mut side = AiSide::new(2);

    let first = side.tick(&mut world);
    assert_eq!(side.state_of(1), Some(State::KitTake));
    assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.walked_to,
        vec![(1, 400)],
        "the walk goes to the ITEM cell"
    );

    // Прибыл: подбор пробуется, и узел в любом случае идёт в Return2Base.
    world.stands_on.insert(1, 400);
    world.walked_to.clear();
    let second = side.tick(&mut world);
    assert_eq!(
        second.acted,
        Some(Act::TakeKit {
            body: 1,
            taken: true
        })
    );
    assert_eq!(world.kits_taken, vec![(1, 400)]);
    assert_eq!(
        side.state_of(1),
        Some(State::Return2Base),
        "the dispatcher's return-0 arm: state 3, thinkReturn2Base"
    );
}

/// Состояние `7` штурмового (`sub_5A6F40`) — общий ходячий помощник `sub_5B8230(this+72)`: узел ДЕРЖИТ кадр, пока `act` ведёт тело к chase-клетке, на прибытии подбор (`sub_5B64B0`) и выход в thinkFixed. Прежняя проводка отвечала за помощника константой «уже закончил», и тело рапортовало `GaveUp`, ни разу не шагнув.
/// Естественный вход в state 7: погоня сдалась НА клетке (`thinkPursuit` пишет только `state = 0`, память `+72` НЕ чистит), и следующий thinkFixed видит «клетка помнится, маршрут есть». Мы уже на ней: помощник отвечает «0» первым же кадром.
#[test]
fn the_assault_wait_state_walks_to_the_chase_cell_and_takes_on_arrival() {
    let mut world = assault_world(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.route_to_target = true;
        s.shot_at = true;
    });
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 42);
    world.take_kit_ok = true;
    let mut side = AiSide::new(2);

    // Кадр 1: триггер «в меня стреляли» -> Pursuit, память = 42, ходьба.
    let first = side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Pursuit));
    assert_eq!(first.acted, Some(Act::Pursue { body: 1, cell: 42 }));

    // Кадр 2: стоим на 42: погоня сдалась в thinkFixed, память жива.
    world.stands_on.insert(1, 42);
    world.sensed.entry(1).and_modify(|s| s.shot_at = false);
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Fixed));

    // Кадр 3: thinkFixed видит «+42 помнится, маршрут есть» -> WaitMove; act на той же клетке выполняет хвост помощника: подбор `sub_5B64B0` и `state = 0`.
    side.begin_turn();
    let third = side.tick(&mut world);
    assert_eq!(
        third.acted,
        Some(Act::TakeKit {
            body: 1,
            taken: true
        })
    );
    assert_eq!(world.kits_taken, vec![(1, 42)]);
    assert_eq!(
        side.assault_state_of(1),
        Some(AssaultState::Fixed),
        "sub_5A6F40: «0» помощника пишет thinkFixed, а не «на пост»"
    );
}

/// Радиус «я увидел врага!» — аргумент КЛАССА: гвардия (`thinkBase`, своя цель) кричит на 34.0 (`0x697c20`), штурмовик (`thinkFixed`) на 22.0 (`0x697c3c`): радиусы закреплены тестами на константы.
#[test]
fn the_alert_radius_is_the_speakers_own_constant() {
    let mut fixed_world = FakeWorld::armed_and_aimed(&[1], 5);
    let mut fixed_side = AiSide::new(2);
    fixed_side.tick(&mut fixed_world);
    assert_eq!(fixed_world.alerted, vec![(1, 5)]);
    assert_eq!(
        fixed_world.alert_ranges,
        vec![crate::logic::ai_node::AI_ALERT_RANGE_FIXED],
        "|F|thinkBase broadcasts at 34.0"
    );

    let mut assault_world = FakeWorld::armed_and_aimed(&[1], 5);
    assault_world
        .sensed
        .entry(1)
        .and_modify(|s| s.assault = true);
    let mut assault_side = AiSide::new(2);
    assault_side.tick(&mut assault_world);
    assert_eq!(assault_world.alerted, vec![(1, 5)]);
    assert_eq!(
        assault_world.alert_ranges,
        vec![crate::logic::ai_node::AI_ALERT_RANGE_ASSAULT],
        "|A|thinkFixed broadcasts at 22.0"
    );
}

/// Доклад ГРУППЫ (`sub_5B4AC0` нашёл, не своё зрение) не рассылается повторно: врага увидел кто-то другой, его «я увидел» уже разошлось; гвардия лишь берёт цель на прицел (`|F|thinkBase: моя команда засекла врага!`).
#[test]
fn a_group_report_does_not_rebroadcast() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.group_spotted_enemy = true);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert!(world.alerted.is_empty());
    assert_eq!(side.state_of(1), Some(State::Attack), "но цель взята");
}

/// Патрульное тело В ДАЛЬНОСТИ спрашивается всё равно и на КАЖДОМ ходу. Здесь порт расходился с движком: `comparator_for` отвечал `None` для патрульного тела, уже способного стрелять, и оно стояло и стреляло вечно (`h_house`: loris на 2 единицах, контроллеры на 15-16: пять патрульных строк, ни разу не сделавших шага).
/// У движка такого гейта нет. Доказано дизассемблером, три места: `sub_59FD00` (выбор клетки обстрела `PatrolEnemyNode`, прочитан целиком) не содержит вызова `sub_5B6130` вовсе: заливка, бюджетный диск вокруг ТЕКУЩЕЙ клетки, редукция `sub_5B31A0`, ходьба, когда победитель не своя клетка;
/// `sub_5A13D0` (`thinkPatrol`) зовёт её на ходе обнаружения: за `|P|thinkPatrol: я увидел врага!` (`0x696124`) следует `sub_596A40(..., 22.0)` и `sub_59FD00` со state 1 / phase 2; `sub_5A00D0` (`thinkAttack`) зовёт её в блоке `*(this+12) == 1` под `|P|thinkAttack: выбираем лучшую точку и идем в нее` (`0x696318`),
/// который заново открывается каждый ход, так что перевыбор — привычка хода. Единственный вызывающий гейта (`sub_5B6130`) во всём образе — `sub_59D950`, `thinkBase` СТАЦИОНАРНОГО листа, фиксированный класс его сохраняет (`comparator_for`).
#[test]
fn a_patrol_body_that_already_covers_the_target_repicks_its_cell_every_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| s.patrols = true);
    // `target_in_weapon_range` остаётся TRUE: в этом смысл: в дальности, а патрульный узел движка всё равно перевыбирает клетку.
    world.offer_reposition.insert(1);
    let mut side = AiSide::new(2);

    let first = side.tick(&mut world);
    assert_eq!(
        world.reposition_calls,
        vec![(1, 5)],
        "an in-range patrol body must still be asked where to stand"
    );
    assert_eq!(
        world.reposition_kinds,
        vec![HexComparatorKind::Patrol],
        "sub_59FD00 installs sub_5B31A0, whatever the range"
    );
    assert_eq!(
        first.acted,
        Some(Act::Reposition { body: 1, target: 5 }),
        "the walk is this frame's act -- it precedes the shot"
    );

    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(
        world.reposition_calls,
        vec![(1, 5), (1, 5)],
        "sub_5A00D0's phase-1 block re-opens every turn"
    );
    assert_eq!(
        world.reposition_kinds,
        vec![HexComparatorKind::Patrol, HexComparatorKind::Patrol]
    );
}

/// БЕЗОРУЖНОЕ тело доигрывает, а не паркуется в `WeaponSearch` вечно: ловушка, в которую попал живой прогон (вся гражданская сторона упёрлась в бюджет кадров).
#[test]
fn an_unarmed_body_gives_up_instead_of_searching_for_a_weapon_forever() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.sensed.entry(1).and_modify(|s| {
        s.has_usable_weapon = false;
    });
    let mut side = AiSide::new(8);
    let tick = side.tick(&mut world);
    // `thinkBase` отправляет безоружное тело в `WeaponSearch` на самом первом тике, и действие, следующее в ТОМ ЖЕ кадре, не даёт ему там запарковаться.
    assert_eq!(side.state_of(1), Some(State::WeaponSearch));
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(tick.done);
    assert!(!tick.exhausted, "and not by the frame budget either");
}

/// Тело, которому мир отказывает в ОБОИХ действиях, объявляется доигравшим, а не держит ход: собственное расхождение модуля, не дающее ходу повиснуть.
#[test]
fn a_body_that_can_neither_shoot_nor_walk_gives_up_and_the_turn_ends() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 5);
    world.refuse_fire.insert(1);
    world.refuse_approach.insert(1);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(tick.done, "the side must not hold the turn on a stuck body");
    assert!(!tick.exhausted, "and not by running out of frames either");
}

/// Машина повёрнута на цель, но не достаёт её (`sub_5283B0`, код `4`): у техники отказ фабрики `sub_5B7360` синхронный, узел ставит фазу `3` (`{ДИЗ 0x5A9000}`) — ход сдан. Это НЕ прерывание «нет линии огня»: ни приседа ветки завершения, ни игнор-списка, ни перенацеливания на вторую видимую цель.
#[test]
fn a_machine_out_of_reach_gives_up_its_turn_without_sitting_or_retargeting() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.aimed_at_target = false;
        s.out_of_reach = true;
        s.tech = true;
        s.patrols = true;
    });
    world.visible = vec![9, 10];
    let mut side = AiSide::new(2);
    let mut acts = Vec::new();
    for _ in 0..8 {
        let tick = side.tick(&mut world);
        acts.extend(tick.acted);
        if tick.done {
            break;
        }
    }
    assert!(
        acts.contains(&Act::GaveUp { body: 1 }),
        "ход сдан на отказе дальности: {acts:?}"
    );
    assert!(world.sat_down.is_empty(), "машина не садится: {acts:?}");
    assert!(
        !acts.iter().any(|act| matches!(act, Act::Retarget { .. })),
        "дальность — не линия огня, перенацеливания нет: {acts:?}"
    );
    assert!(world.fired.is_empty());
}
