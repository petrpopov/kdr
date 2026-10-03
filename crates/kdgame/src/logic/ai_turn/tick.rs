//! Тик стороны ИИ: `AiSide::tick` — один кадр хода по дереву узлов.

use super::*;

impl AiSide {
    /// One frame of this side -- `CompoundNode::slot2` (`sub_596870`), the port's own reading.
    ///
    /// F1.2 (G2): ровно ОДИН ребёнок — курсорное тело `order[cursor]` — получает полный кадр
    /// («v7 = ТОЛЬКО курсорный ребёнок: slot2(child, done)»); остальные обслуживаются
    /// ([`Self::service`], `sub_5969D0`). Курсор == хвост — ход стороны доигран. Ребёнок,
    /// сообщивший «отходил», приносит свой вес (`slot4` = 1.0) в накопитель, курсор сдвигается.
    pub fn tick(&mut self, world: &mut dyn AiWorld) -> SideTick {
        let bodies = world.side_bodies(self.side);
        if bodies.is_empty() {
            return SideTick {
                done: true,
                fraction: self.completed_weight,
                acted: None,
                exhausted: false,
                holding: 0,
                census: Census::default(),
            };
        }
        let spent_before = self.spent.len();
        let weight_before = self.completed_weight;
        let in_combat = world.in_combat();

        // F1.3 (G1): `sub_5969D0()` — обслуживание ВСЕГДА, даже когда ход доигран: reep
        // остановленных детей с фиксапом курсора, доставка прерываний ходьбы (ретейк),
        // tick(NULL) некурсорных.
        self.service(world, &bodies);

        // F1.3: догоняющее завершение. Ходьба очередью отмечает тело «отходившим» РАНЬШЕ,
        // чем играет его активность (одна нога = ход); движок в такой момент держит
        // ходящего ребёнка КУРСОРНЫМ, пока его слот `+0x10` занят (пре-гейт BUSY). Порт
        // повторяет это наблюдаемое: курсор стоит на сыгравшем теле, пока его активность
        // играет, — и завершает ребёнка тем же кадром, как только слот свободен.
        while let Some(&body) = self.order.get(self.cursor) {
            if !self.spent.contains(&body) || world.activity_owner() == Some(body) {
                break;
            }
            self.completed_weight += 1.0;
            self.cursor += 1;
        }

        let mut census = Census::default();
        // An activity playing IS progress (see the constants' own docs). F1.2: как и у
        // движка, кадр держит только активность КУРСОРНОГО ребёнка — чужие ходьбы его не
        // замораживают, но и его собственная ждёт в том числе в этом флаге.
        let mut any_action_playing = false;

        let mut sit_report: Option<usize> = None;
        // F1.2: актор кадра — ТОЛЬКО курсорное тело (`sub_596870` не спрашивает никого,
        // кроме курсорного ребёнка). Условия `actor.is_none() && !sensed.previous_action_busy`
        // ниже сохранены как есть: для одного тела они отвечают то же, а busy-гейт теперь
        // пер-тельный (G3, F1.1).
        let mut actor: Option<(usize, NodeState, Sensed, bool)> = None;
        // F1.2: курсорный ребёнок. Ниже — прежний цикл `1304-1928`, исполняемый ровно один
        // раз, для него; записан одноитерационным циклом, чтобы `continue` ветвей сохранили
        // прежний смысл.
        let Some(&cursor_body) = self.order.get(self.cursor) else {
            // Курсор == хвост: дети доиграли (возможно, прямо в каскаде выше).
            return SideTick {
                done: true,
                fraction: self.fraction_of(),
                acted: None,
                exhausted: false,
                holding: 0,
                census: Census::default(),
            };
        };
        for &body in std::iter::once(&cursor_body) {
            // The sighting that stopped this body's walk (`sub_5C0F20`'s code 5)
            // is delivered in `service` for EVERY body now -- the engine's walk interrupt does
            // not ask whether the body had finished its turn, it retakes the turn. The CODE
            // itself is delivered to the node at its next Attack-state tick, where the handlers
            // clear `*(this+9)`.
            if self.spent.contains(&body) {
                // Курсорное тело сыграло, но его активность ещё играет — кадр ждёт её
                // (см. каскад выше); нового решения эта ветка не принимает.
                any_action_playing = true;
                continue;
            }
            // `mut` because the ignore-list re-focus below may move the node's target
            // onto the next visible enemy, with its own angle/line answers re-asked per target.
            let mut sensed = world.sense(body);
            if sensed.previous_action_busy {
                any_action_playing = true;
            }
            // F2.1 (G5): событие «кончились мувпоинты» этого тела — поле `+0x24` узла.
            // Доставляется в arms'ах ниже (после подавления кода 1: поле одно, у движка
            // последний писатель — свежее событие, а движение только что доиграло).
            let move_points_spent = self.move_points_events.remove(&body);
            // `sub_59CE60`, vtable slot 7 of both classes: a node that has been switched off and
            // has nothing still playing is FINISHED. Asked before the machine is entered, because
            // the side must not hold its turn open waiting on a node that can no longer think --
            // the engine's own state-`6` handler answers "done" and never leaves.
            if self
                .nodes
                .get(&body)
                .is_some_and(|node| node.is_stopped(sensed.previous_action_busy))
            {
                self.spent.insert(body);
                continue;
            }
            census.asked += 1;
            if sensed.target.is_some() {
                census.with_target += 1;
            }
            if sensed.aimed_at_target {
                census.could_fire += 1;
            }
            if !sensed.has_usable_weapon {
                census.unarmed += 1;
            }
            if !sensed.can_act {
                census.spent_points += 1;
            }

            // A panicking body does NOT think. In the original panic replaces whoever drives
            // the body (`PanicPlayerImp`) instead of feeding its tree, so the leaf is left exactly
            // as it was and the mood decides the frame.
            //
            // ⚠️ M12 (P1-14): **an `alarmist` is exempt, and that is not a convenience.**
            // `sub_59C6C0` writes the forced-shock byte at the TOP of its body, before its own
            // panic gate, and it is the only writer of that byte in the engine. A caller that
            // stopped ticking the node once the body was shocked would freeze the flag in place
            // and turn a class that panics for ever into one that panicked once. See
            // [`super::ai_civil`].
            if sensed.mood == Mood::Frozen
                && !matches!(sensed.civilian, Some(CivilianBehaviour::Alarmist))
            {
                // Shock: the rest of the turn is lost where it stands.
                self.spent.insert(body);
                if actor.is_none() {
                    actor = Some((body, NodeState::Fixed(State::Base), sensed, false));
                }
                continue;
            }

            // M9: a CIVILIAN is a different node class, not a combat leaf with the fighting turned
            // off. `CivilianNode`/`IndifferentNode`/`FixedNPCNode` come out of their own factory
            // (`sub_5526E0`) and share no state machine with `FixedEnemyNode` -- none of them has a
            // `thinkWeaponSearch` to fall into, which is exactly where this port used to strand
            // them. So the combat leaf is never entered for these bodies at all.
            if let Some(civilian) = sensed.civilian {
                // M12: `CivilianNode::tick` (`sub_59A760`) opens with the SAME gate the two combat
                // leaves do -- `sub_5C3800()` non-zero and the whole eleven-state switch is skipped,
                // `*a2 = 1` (played out) and `return 1.0`, without touching a single field. The
                // civilian path used to reach `AiSide::tick` in front of the gate and walk
                // regardless; it does not any more.
                //
                // ⚠️ **The gate's MEANING is unresolved and stays that way.** `sub_5C3800` is
                // `*(dword_7112EC + 16) == 0` with 54 callers across unrelated subsystems, and
                // `docs/audit/recon-civilian-node.md` §4 records two readings of it that cannot be
                // told apart without a runtime capture. What is used here is the polarity this port
                // already committed to for `LeafNode`/`AssaultNode` (`in_combat == false` is the
                // skipping case), so at worst every node in the port is wrong the same way instead
                // of two classes disagreeing.
                if !in_combat {
                    self.spent.insert(body);
                    continue;
                }
                match civilian {
                    // `IndifferentNode` (`sub_59AA50`) — «подготовка паники»: в ПЕРВОМ кадре хода
                    // (`phase == 0`, сбрасываемый `begin_turn`) тело отдаётся `PanicPlayerImp`
                    // ([`Self::panic_gate`] с `assign`; на выдаче состояние переснимается),
                    // байт ожидания `+12 = 1`; пока реакция играет (`sub_5AD010`), кадр держится
                    // (`*a2 = 0`, 0.0), затем ход сдаётся (`*a2 = 1`, 1.0). `sub_5C3800`-гейт
                    // оригинал ставит ПЕРЕД выдачей — вне боя ход сдаётся сразу. ПОИСКА ОРУЖИЯ
                    // у класса нет вовсе (recon-contracts §7.1) — в боевые машины он не падает.
                    CivilianBehaviour::Indifferent => {
                        let fresh = self.indifferent_gated.insert(body);
                        let holds = self.panic_gate(body, fresh, world);
                        if !holds {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                    // `FixedNPCNode::tick` (`sub_59A9B0`) просто отдаёт ход — в теле нет НИ
                    // ОДНОГО panic-вызова (callees: 515C40/516550/5164E0), только перезавод
                    // часов idle-клипа. Именно этим два класса `Still` и различаются.
                    CivilianBehaviour::Still => {
                        self.spent.insert(body);
                        continue;
                    }
                    // M12 (P1-12): a real `CivilianNode`. The machine itself runs in `act`,
                    // because several of its states build routes and only one body may move per
                    // frame in this port -- see the module doc.
                    CivilianBehaviour::Wanders { .. } => {
                        // `sub_59AD60` event `5`. Delivered here, before anything decides who
                        // acts, so a civilian shot during somebody else's turn already knows it
                        // by the time its own turn reaches the machine.
                        if let Some(hit) = world.take_civilian_hit(body) {
                            if let Node::Civilian(node) = self
                                .nodes
                                .entry(body)
                                .or_insert_with(|| Node::Civilian(CivilianNode::new()))
                            {
                                // M12 wave 2: the handler needs the world now -- `sub_598AB0`
                                // does not only write fields, it calls `sub_545F70(.., 1)` and
                                // puts the body into a RUN. See [`CivilianWorld::set_gait`].
                                let mut bound = CivilianBody { world, body };
                                node.on_hit(&mut bound, Some(hit));
                            }
                        }
                        if sensed.can_act {
                            if actor.is_none() && !sensed.previous_action_busy {
                                actor = Some((
                                    body,
                                    NodeState::Civilian(CivilianState::Root),
                                    sensed,
                                    false,
                                ));
                            }
                        } else {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                    // M12 (P1-14): the three bot classes. Same shape as the civilian arm and for
                    // the same reason -- their states build routes and queue walks, and this port
                    // moves one body per frame.
                    CivilianBehaviour::Bot { kind } => {
                        // `sub_5AD6D0(this + 5, 7)` subscribed the node to "кончились мувпоинты",
                        // and this delivers it. It is NOT a shortcut for ending the turn: every
                        // one of the six handlers tests `+24 == 7` itself, clears the field and
                        // ends the turn from inside the machine, which is what stops a bot walking
                        // one hex per frame for ever. F2.1: событие приходит КАНАЛОМ
                        // ([`AiWorld::take_move_points_interrupt`], писатель — мир при
                        // завершении движения с mp == 0), как у боевых классов.
                        if move_points_spent {
                            if let Node::Bot(node) = self
                                .nodes
                                .entry(body)
                                .or_insert_with(|| Node::Bot(BotNode::new(kind)))
                            {
                                node.on_event(crate::logic::ai_bot::EVENT_OUT_OF_POINTS);
                            }
                        }
                        if actor.is_none() && !sensed.previous_action_busy {
                            let state = self
                                .nodes
                                .get(&body)
                                .map_or(NodeState::Bot(BotState::Searching), |node| node.state());
                            actor = Some((body, state, sensed, false));
                        }
                        continue;
                    }
                    // The bus has no such observer -- `sub_59A660` subscribes to nothing and no
                    // handler of it reads an event field. A bus out of move points is therefore
                    // declared played out by the caller, which is this port's own answer and is
                    // recorded in `oracle/KNOWN_DIVERGENCES.md`.
                    CivilianBehaviour::Bus => {
                        if sensed.can_act {
                            if actor.is_none() && !sensed.previous_action_busy {
                                let state = self
                                    .nodes
                                    .get(&body)
                                    .map_or(NodeState::Bus(BusState::Classify), |node| {
                                        node.state()
                                    });
                                actor = Some((body, state, sensed, false));
                            }
                        } else {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                    // M12 (P1-14): the alarmist, which is NOT gated on move points -- it never
                    // walks, and a body with an empty budget still forces its own panic byte and
                    // still burns its turn on the reaction.
                    CivilianBehaviour::Alarmist => {
                        if actor.is_none() && !sensed.previous_action_busy {
                            actor = Some((body, NodeState::Alarmist, sensed, false));
                        }
                        continue;
                    }
                }
            }

            // M11: where this body stands, for `thinkPursuit`'s "дошел до заданной точки" test. The
            // chased cell lives on the NODE (`+72/+76`), so the comparison cannot be made in
            // `sense`.
            let here = world.body_hex(body);
            let assault = sensed.assault;
            // M11 seams the world has to be told about AFTER the node has thought; collected here
            // because the node entry holds a mutable borrow while it does.
            let mut drop_shot_at = false;
            // «я увидел врага!» уезжает в мир с РАДИУСОМ своего класса —
            // 34.0 у гвардии (`0x697c20`), 22.0 у штурмовика и патруля (`0x697c3c`/`0x697c30`).
            let mut alert_about: Option<(usize, f32)> = None;
            let mut consume_trigger: Option<PursuitTrigger> = None;

            let entry = self.nodes.entry(body).or_insert_with(|| {
                if assault {
                    Node::Assault(AssaultNode::new())
                } else if sensed.patrols && !sensed.tech {
                    // `patrol` — ОТДЕЛЬНЫЙ класс (7 состояний, свой
                    // диспетчер `sub_59F910`); `patroltech` остаётся на листе — у техники
                    // из трёх состояний нет ни лечения, ни сбора, ни охоты за оружием.
                    Node::Patrol(PatrolNode::new())
                } else {
                    Node::Fixed(LeafNode::new())
                }
            }); // re-focus the node through its own ignore list -- the engine's
                // `sub_5B7F10(visible, ignore, &rest)` difference, run against the NODE's set. The
                // first surviving target becomes the focus this frame; the second is `next_target`,
                // what interrupt `1` ("нет линии огня") hands the node when it drops the current one.
                // With an empty list nothing is re-asked, so every world and test written before
                // KDR-131 keeps asking exactly what it used to.
            let ignored: &[usize] = match entry {
                Node::Fixed(node) => node.ignored_targets(),
                Node::Assault(node) => node.ignored_targets(),
                Node::Patrol(node) => node.ignored_targets(),
                Node::Civilian(_) | Node::Bot(_) | Node::Bus(_) | Node::Alarmist(_) => &[],
            };
            {
                let mut visible = world.visible_targets(body);
                if visible.is_empty() {
                    if let Some(current) = sensed.target {
                        visible.push(current);
                    }
                }
                let live: Vec<usize> = visible
                    .into_iter()
                    .filter(|target| !ignored.contains(target))
                    .collect();
                sensed.next_target = live.get(1).copied();
                match live.first().copied() {
                    // The focus is already the target `sense` named: nothing is re-asked, and
                    // every world and test written before KDR-131 keeps its answers.
                    Some(focus) if sensed.target == Some(focus) => {}
                    Some(focus) => {
                        sensed.aimed_at_target = world.aimed_at(body, focus);
                        sensed.turned_onto_target = world.turned_onto(body, focus);
                        sensed.target_hex = world.body_hex(focus);
                        sensed.target = Some(focus);
                    }
                    None => {
                        sensed.target = None;
                        sensed.aimed_at_target = false;
                    }
                }
            }
            // M12 (P1-11): the engine chooses a firing cell in TWO different places, and they do
            // not use the same comparator -- see `AiSide::comparator_for`. This says which of the
            // two this frame is: `thinkBase` handing the node over to `thinkAttack`, or
            // `thinkAttack` opening a turn it was already in.
            let mut left_base = false;
            // The engine's thinkAttack ORDER is "pick the firing cell FIRST
            // (`*(this+12) == 1`), switch on the interrupt AFTER" -- the phase-1 reposition block
            // falls into the interrupt switch only when the winner is the body's own cell. So on
            // the pass whose cell choice is still AHEAD of the node, code `1` ("нет линии огня")
            // must not reach the state machine: it would spend a body's turn before it ever
            // repositioned. The pass is this port's `first_pass` (`repositioned` is cleared at
            // `begin_turn`, the engine's phase `1` is written at the turn boundary); a body whose
            // comparator answers no cell at all (in-range guard, `fixedtech`) skips the choice and
            // therefore the suppression too.
            let first_pass = !self.repositioned.contains(&body);
            let ticked = match entry {
                Node::Fixed(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // The kit cell lives ON the node (`+64/+68`), like the chase cell on
                    // the assault class -- once `thinkBase` has parked the node in `KitTake`, the
                    // world's fresh answer no longer decides where it walks.
                    if node.state() == State::KitTake {
                        ins.kit_site = node.kit_target();
                    }
                    // У состояний охоты за оружием тот же слот `+64/+68`
                    // несёт клетку ПРЕДМЕТА. Тело `sub_59EC80` зовёт `sub_5B59A0` внутри
                    // `thinkWeaponSearch` — свежим ответом мира на каждом проходе, а
                    // `thinkWeaponTake` судит «предмет пропал» по ЗАПАСЁННОЙ клетке.
                    // Безоружность — достаточное условие парковки: переход Base ->
                    // WeaponSearch происходит в том же проходе диспетчера, и вопросы
                    // мира должны быть готовы ДО него. `kit_site` в этих состояниях
                    // сбрасывается: два продюсера одного слота не спорят.
                    let weapon_hunt = node.state() == State::WeaponSearch
                        || node.state() == State::WeaponTake
                        || !ins.has_usable_weapon;
                    if node.state() == State::WeaponSearch
                        || (!ins.has_usable_weapon && node.state() != State::WeaponTake)
                    {
                        node.set_kit_target(sensed.weapon_site);
                    }
                    if weapon_hunt {
                        ins.kit_site = None;
                        ins.weapon_site_known = node.kit_target().is_some();
                        ins.weapon_taken = false;
                        // Достижимость клетки предмета узел проверяет самим маршрутом
                        // (`act`): «route есть, пока тело способно идти».
                        ins.route_available = ins.can_act;
                    }
                    // `route_available` у `thinkReturn2Base` — про МАРШРУТ
                    // ДОМОЙ, а не к цели (`sense` отвечает целевой достижимостью): дом есть
                    // и тело способно идти → шаг делается в `act`, пустой маршрут честно
                    // доигрывает ход.
                    if node.state() == State::Return2Base {
                        ins.route_available = ins.can_act && world.spawn_hex(body).is_some();
                    }
                    // `sub_59D950`/`sub_5A13D0` зовут `sub_5B85B0` в самом
                    // верху thinkBase/thinkPatrol — вопрос мира обязан звучать ДО решения
                    // обработчика, поэтому он здесь, в тике, а не в `act`. Один раз на кадр
                    // МЫШЛЕНИЯ: пока играет активность, обработчик не запускается вовсе.
                    if node.state() == State::Base && !sensed.previous_action_busy {
                        world.self_heal(body);
                    }
                    if ins.interrupt == Interrupt::NoLineOfFire
                        && first_pass
                        && Self::comparator_for(&sensed, node.state() == State::Base).is_some()
                    {
                        ins.interrupt = Interrupt::None;
                    }
                    // F2.1 (G5): код 7 — из канала, не из `can_act`. После подавления кода 1:
                    // у движка поле одно, последний писатель — свежее событие.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    let before = node.state();
                    // (merge поверх дерева KDR-131): the sighting's CODE is the engine's
                    // `*(this+9)`, consumed by `thinkAttack` itself -- so it is delivered on the
                    // node's first tick that reaches `tick_attack` (the state is entered one pass
                    // earlier, by `tick_base`'s "target found" branch, which reads no interrupt),
                    // and cleared right after, exactly where the handlers write `*(this+9) = 0`.
                    // Delivery stands AFTER the code-1 suppression above: the engine's one field
                    // is written by the last writer. An assault node gets the unspent walk back
                    // but NOT the code: its `thinkAttack` (`sub_5A5730`) is unread, and inventing
                    // its interrupt handling is exactly what this port does not do.
                    if before == State::Attack
                        && ins.interrupt == Interrupt::None
                        && self.new_enemy_interrupts.remove(&body)
                    {
                        ins.interrupt = Interrupt::NewEnemy;
                        // The engine's handlers answer codes 4/5 with `phase = 1` -- and phase `1`
                        // is what re-opens the choose-a-firing-cell block on the next pass. This
                        // set is the port's stand-in for that block's gate, so it re-opens the
                        // same way: a retaken turn may choose its firing cell again.
                        self.repositioned.remove(&body);
                    }
                    let ticked = node.tick(&ins);
                    left_base = before == State::Base && node.state() == State::Attack;
                    if before == State::Attack {
                        // The handler had its frame (or the state left Attack for another
                        // reason); the field does not outlive it.
                        self.new_enemy_interrupts.remove(&body);
                    }
                    // `sub_59D950`'s ветка СВОЕЙ цели (`sub_5B4950` нашёл,
                    // не доклад группы) печатает «я увидел врага!» и рассылает его СВОИМ с
                    // радиусом 34.0 — дальше, чем слышат штурмовики/патруль: гвардия стоит
                    // на посту и держит большую связь. Ветка группы (`sub_5B4AC0`) не
                    // рассылает — врага увидел кто-то другой, его «я увидел» уже разошлось.
                    if left_base && !sensed.group_spotted_enemy {
                        if let Some(target) = sensed.target {
                            alert_about = Some((target, AI_ALERT_RANGE_FIXED));
                        }
                    }
                    ticked
                }
                Node::Assault(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // хвост: событие 3 (смерть) assault-половина — `sub_5A4650`:
                    // репортёр доклада умер → доклад снят целиком, «сообщили» больше не
                    // открывает погоню.
                    world.forget_dead_report(body);
                    // `sub_5A6650` (thinkFixed) зовёт `sub_5B85B0` в своём
                    // верху — та же проводка, что у стационарного листа выше.
                    if node.state() == AssaultState::Fixed && !sensed.previous_action_busy {
                        world.self_heal(body);
                    }
                    // Охота за оружием штурмового класса живёт на chase-паре
                    // (`+72/+76`, порт-сжатие из доки `AssaultNode::tick_weapon_search`).
                    // В `WeaponSearch` клетка перечитывается из мира КАЖДЫЙ кадр (тело
                    // `sub_5A7480` зовёт `sub_5B59A0` на каждом проходе); безоружность —
                    // достаточное условие, чтобы вопрос мира опередил вход в состояние.
                    // У техники (`assaulttech`) оружейных состояний нет вовсе.
                    if node.state() == AssaultState::WeaponSearch
                        || (!ins.has_usable_weapon
                            && !ins.tech
                            && node.state() != AssaultState::WeaponTake)
                    {
                        node.set_remembered_enemy(sensed.weapon_site);
                    }
                    // The chase memory is the node's, so these two inputs are filled from it.
                    ins.remembered_enemy_position = node.remembered_enemy().is_some();
                    ins.at_remembered_position =
                        node.remembered_enemy().is_some() && node.remembered_enemy() == here;
                    // `sub_5A6F40` (state 7) зовёт общий ходячий помощник
                    // `sub_5B8230(this+72)`; его «0» (прибытие/пустой маршрут) пишет
                    // `state = 0`. У порта помощника выполняет `act` (ходьба + хвост подбора),
                    // поэтому честное значение здесь — «ещё не ответило» (`false`): кадр
                    // держится, пока `act` не доведёт ходьбу и не переведёт узел сам. Прежняя
                    // константа `true` заставляла WaitMove проваливаться в thinkFixed без
                    // единого шага к погоне — тело в `act` возвращало `None` и рапортовало
                    // `GaveUp` на месте.
                    // Same order argument as the fixed arm -- `sub_5A5B10` runs its
                    // `sub_5A5730` cell choice on phase 1 BEFORE the interrupt switch. The assault
                    // class always has a cell choice on the retake (`sub_5A5730`), so the
                    // suppression is unconditional here.
                    if ins.interrupt == Interrupt::NoLineOfFire && first_pass {
                        ins.interrupt = Interrupt::None;
                    }
                    // F2.1 (G5): код 7 из канала — как у фиксированной ветки выше.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    // `sub_5A44A0` refuses to raise the shot-at flag while the node sits in state
                    // 2, 3 or 4 -- so a body shot at while attacking must not remember it.
                    if ins.shot_at
                        && matches!(
                            node.state(),
                            AssaultState::Attack
                                | AssaultState::WeaponSearch
                                | AssaultState::WeaponTake
                        )
                    {
                        ins.shot_at = false;
                        drop_shot_at = true;
                    }
                    let before = node.state();
                    let ticked = node.tick(&ins);
                    // "я увидел врага!" -- the three handlers that print it all follow it with
                    // `sub_596A40(..., 22.0)` (`0x697c3c`), which is what raises
                    // `enemy_reported` on the allies.
                    if let Some(target) = sensed.target {
                        if matches!(
                            before,
                            AssaultState::Fixed | AssaultState::LookRound | AssaultState::Pursuit
                        ) {
                            alert_about = Some((target, AI_ALERT_RANGE_ASSAULT));
                        }
                    }
                    if before != AssaultState::Pursuit && node.state() == AssaultState::Pursuit {
                        consume_trigger = node.last_trigger();
                    }
                    ticked
                }
                // `PatrolEnemyNode` (`sub_59F910`) — свой набор входных
                // правок, по тем же правилам, что у двух других классов.
                Node::Patrol(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // хвост: событие 3 (смерть), patrol-половина `sub_59FA50`:
                    // пациент `+56` умер → поле снято, лечение мёртвого не планируется.
                    // (Вторая половина — цель `+44` — у порта не хранится: цель перечитывается
                    // из мира каждый кадр, и мёртвое тело в выборку не попадает.)
                    if let Some(patient) = node.patient() {
                        if world.body_gone(body, patient) {
                            node.set_patient(None);
                        }
                    }
                    // `sub_5B85B0` зовут в верху thinkPatrol/thinkWeaponSearch/thinkThingTake/
                    // thinkCure (по телам всех четырёх обработчиков) — до машины.
                    if matches!(
                        node.state(),
                        PatrolState::Patrol
                            | PatrolState::WeaponSearch
                            | PatrolState::ThingTake
                            | PatrolState::Cure
                    ) && !sensed.previous_action_busy
                    {
                        world.self_heal(body);
                    }
                    // Охота за оружием живёт на ТОЙ ЖЕ паре `+80/+84`, что и точка патруля:
                    // `sub_5B59A0(me, this+20)` пишет клетку предмета прямо в неё.
                    if node.state() == PatrolState::WeaponSearch
                        || (!ins.has_usable_weapon
                            && !ins.has_grenade
                            && node.state() != PatrolState::WeaponTake)
                    {
                        node.set_patrol_target(sensed.weapon_site);
                    }
                    if node.state() == PatrolState::WeaponSearch
                        || node.state() == PatrolState::WeaponTake
                    {
                        ins.kit_site = None;
                        ins.weapon_site_known = node.patrol_target().is_some();
                        ins.weapon_taken = false;
                        ins.route_available = ins.can_act;
                    }
                    // Пациент и его досягаемость:.patient живёт на узле (+56), дистанцию
                    // спрашивает мир (`sub_5B59FAD0`, порог 1.5).
                    ins.patient_in_reach = match node.patient() {
                        Some(p) => world
                            .bodies_distance(body, p)
                            .is_none_or(|d| d <= CURE_REACH),
                        None => false,
                    };
                    // «Стоим на запомненной точке» (`+80/+84 == here`): сбор на точке,
                    // сдача погони. Тот же вопрос, что у chase-пары штурмовика.
                    ins.at_remembered_position =
                        node.patrol_target().is_some() && node.patrol_target() == here;
                    // `sub_59FD00`'s резерв на ретейке — как у штурмовой ветки: код 1 не
                    // должен списать ход до выбора клетки обстрела.
                    if ins.interrupt == Interrupt::NoLineOfFire && first_pass {
                        ins.interrupt = Interrupt::None;
                    }
                    // F2.1 (G5): код 7 из канала — как у двух других классов.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    let before = node.state();
                    let ticked = node.tick(&ins);
                    // «я увидел врага!» у патруля — в thinkPatrol/thinkThingTake/thinkCure/
                    // thinkPursuit, всегда с 22.0 (`0x697c30`); thinkAttack не рассылает.
                    if let Some(target) = sensed.target {
                        if node.state() == PatrolState::Attack
                            && matches!(
                                before,
                                PatrolState::Patrol
                                    | PatrolState::ThingTake
                                    | PatrolState::Cure
                                    | PatrolState::Pursuit
                            )
                        {
                            alert_about = Some((target, AI_ALERT_RANGE_ASSAULT));
                        }
                    }
                    if before != PatrolState::Pursuit && node.state() == PatrolState::Pursuit {
                        consume_trigger = node.last_trigger();
                    }
                    ticked
                }
                // Unreachable by construction: the civilian arm above `continue`s before this,
                // and nothing else ever puts a `Node::Civilian` in the map. Reported as "played
                // out" rather than silently ticked on the wrong machine, so a future caller that
                // does reach here loses a turn instead of gaining an enemy leaf's behaviour.
                Node::Civilian(_) | Node::Bot(_) | Node::Bus(_) | Node::Alarmist(_) => {
                    crate::logic::ai_node::Ticked {
                        fraction: 1.0,
                        turn_spent: true,
                        steps: 0,
                    }
                }
            };
            if drop_shot_at {
                world.forget_being_shot_at(body);
            }
            if let Some((target, range)) = alert_about {
                world.alert_allies(body, target, range);
            }
            if let Some(which) = consume_trigger {
                let cell = world.take_pursuit_trigger(body, which);
                if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                    node.set_remembered_enemy(cell);
                }
                // У патруля клетка триггера пишется в ТО ЖЕ поле, что и
                // точка патруля (`+80/+84`), — погоня и маршрут живут на одной паре.
                if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                    node.set_patrol_target(cell);
                }
            }
            let state_now = self
                .nodes
                .get(&body)
                .map_or(NodeState::Fixed(State::Base), |node| node.state());
            if ticked.turn_spent {
                // `thinkPatrol` is state 0 of `PatrolEnemyNode` the way `thinkBase` is state
                // 0 of `FixedEnemyNode` -- a patrolling body with nothing to attack does not stand
                // still, it walks to a point near itself and THAT is its turn. This port models one
                // leaf shape for both, so the patrol leg happens here, after the node has reported
                // the turn played out.
                //
                // Such a body is deliberately NOT marked spent yet: only one body acts per frame,
                // so marking them all on the frame their nodes first报 played out would leave
                // exactly one body of a patrolling side ever walking. It is marked in `act`, once
                // it has had its leg -- or been refused one.
                if sensed.patrols && sensed.target.is_none() && sensed.can_act {
                    if actor.is_none() && !sensed.previous_action_busy {
                        actor = Some((body, NodeState::Fixed(State::Base), sensed, false));
                    }
                    continue;
                }
                // M11: an assault body that has ended its turn in `thinkPursuit` still owes the
                // world the walk toward the cell it is chasing -- the same shape as the patrol leg
                // above, and for the same reason (one actor per frame).
                if matches!(state_now, NodeState::Assault(AssaultState::Pursuit)) && sensed.can_act
                {
                    if actor.is_none() && !sensed.previous_action_busy {
                        actor = Some((body, state_now, sensed, false));
                    }
                    continue;
                }
                // Хвост (B6): не-да ветка `sub_5B6D30` (`sub_59CEB0`, после
                // `sub_5B60F0 == 0`) — у движка сесть происходит ВНУТРИ того же прохода
                // обработчика, где ход сдан; у порта отходившее тело акт не получает, поэтому
                // присед играется здесь, до пометки «отходил». Отказ мира (`527F40`) ход уже
                // не спасает — возвращаемое значение, как у движка, игнорируется.
                if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                    if node.take_sit_down_request().is_some() {
                        let _ = world.sit_down(body);
                        sit_report = Some(body);
                    }
                }
                self.spent.insert(body);
                continue;
            }
            if actor.is_none() && !sensed.previous_action_busy {
                actor = Some((body, state_now, sensed, left_base));
            }
        }

        let acted = if let Some(body) = sit_report {
            Some(Act::SitDown { body })
        } else {
            actor.and_then(|(body, state, sensed, from_base)| {
                self.act(world, body, state, &sensed, from_base)
            })
        };

        // F1.2: завершение курсорного ребёнка — порт-версия `sub_596870`'s
        // `if (*done == 1) { this+12 += child->slot4(); курсор = следующий; }`. «Отходил» =
        // тело в `spent` — и ветви тика, и `act` (ходьба-очередь, отказ мира и т.д.).
        // Активность самого ребёнка, ещё играющая, завершение держит (см. каскад в начале
        // кадра): у движка ходящий ребёнок и остаётся курсорным, пока его слот занят.
        if let Some(&body) = self.order.get(self.cursor) {
            if self.spent.contains(&body) && world.activity_owner() != Some(body) {
                self.completed_weight += 1.0;
                self.cursor += 1;
            }
        }

        // F2.2: кадр, ждущий активность курсорного ребёнка (сыгравшего, но ещё играющего),
        // — тоже прогресс: активность ВИДИМА.
        if !any_action_playing {
            if let Some(&body) = self.order.get(self.cursor) {
                any_action_playing =
                    self.spent.contains(&body) && world.activity_owner() == Some(body);
            }
        }

        // The safety net counts frames WITHOUT PROGRESS, not frames: a side of twenty patrolling
        // bodies legitimately takes a walk's worth of frames each, and a wall-clock budget would
        // cut the turn short mid-patrol. Progress is anything moving: a body playing out, or an
        // action being performed.
        if self.spent.len() != spent_before
            || self.completed_weight != weight_before
            || acted.is_some()
        {
            self.frames = 0;
        } else {
            self.frames += 1;
        }
        // Waiting on an activity that is visibly playing is not the stall this net catches --
        // it gets its own, much larger ceiling. See `MAX_FRAMES_WHILE_ACTION_PLAYS`.
        let budget = if any_action_playing {
            MAX_FRAMES_WHILE_ACTION_PLAYS
        } else {
            MAX_FRAMES_PER_TURN
        };
        let exhausted = self.frames >= budget;
        // F1.2: ход доигран, когда курсор == хвост (`sub_596870`'s `*done = 1`).
        let done = self.cursor >= self.order.len() || exhausted;
        SideTick {
            done,
            // F2.2: числитель — накопитель веса + доля курсорного ребёнка; знаменатель —
            // число детей (reep уменьшает знаменатель — «остановленный ребёнок исчезает
            // из slot4»). Детали — на [`Self::fraction_of`].
            fraction: self.fraction_of(),
            acted,
            exhausted,
            holding: self.order.len().saturating_sub(self.cursor),
            census,
        }
    }
}
