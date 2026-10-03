//! Действия тела стороны ИИ: цепочка атаки и `AiSide::act`.

use super::*;

impl AiSide {
    pub(super) fn attack_chain(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        let target = sensed.target?;

        // The fixed class chooses where to stand FIRST, and only once per turn. On `false` the
        // winner was the cell it already occupies, and the engine falls straight through to the
        // turn-and-shoot half in the same pass -- so this does too.
        //
        // M12 (P1-11): WHICH comparator does the choosing is the difference between the classes --
        // see `comparator_for`. `None` is `FixedTechEnemyNode`, which never chooses at all.
        let kind = if sensed.assault {
            // У штурмового класса выбор клетки делает `sub_5A5730` —
            // [`AiWorld::firing_cell`] ниже; через `reposition` он не ходит.
            None
        } else {
            Self::comparator_for(sensed, from_base)
        };
        // The turn's ONE opportunity is consumed whichever way the branch went, because both of the
        // engine's sites write the phase field: `thinkBase` sets `2` on the "I can hit from here"
        // path too (`0x59D0xx`), which is what stops `thinkAttack`'s own block running in the same
        // turn. So the insert happens even when no cell is chosen.
        let first_pass = self.repositioned.insert(body);
        if let Some(kind) = kind {
            if first_pass && world.reposition(body, target, kind) {
                return Some(Act::Reposition { body, target });
            }
        }

        // `sub_5A5730` — «взять цель» штурмового класса. Тело функции:
        // state=2/phase=2 в САМОМ ВЕРХУ (это делает `tick_fixed`), затем резерв очков хода
        // (лестница {0→2→1} внутри [`AiWorld::firing_cell`]), диск вокруг СЕБЯ, редукция,
        // лучший AssaultHex-компаратором. ПОБЕДИТЕЛЬ ПИШЕТСЯ В ПАРУ CHASE-ПОЛЕЙ `+72/+76`
        // (та же клетка погони!), и только если он не своя клетка — маршрут `0x3A7` и
        // `return 1`. Победитель == своя клетка → `0`, вызывающий падает к триггерам/выстрелу
        // тем же кадром — как и здесь, провалом в поворот-выстрел ниже.
        if sensed.assault && first_pass {
            if let Some(cell) = world.firing_cell(body, target) {
                if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                    node.set_remembered_enemy(Some(cell));
                }
                if world.body_hex(body) != Some(cell) && world.patrol_walk(body, cell) {
                    return Some(Act::Reposition { body, target });
                }
            }
        }

        // THE ANGLE COMES FIRST. `thinkAttack` tests `fabs(wanted - facing)` against
        // `AIM_EPSILON` before anything else and, when it fails, queues a `RotateActivity` rather
        // than a shot (`sub_59CEB0`'s `sub_5B81F0(..., 0x87)` branch). Before this the port fired
        // regardless of where the body was looking.
        if !sensed.turned_onto_target && world.turn_toward(body, target) {
            return Some(Act::Turn { body, target });
        }
        // хвост: осанка штурмовика по ЗДОРОВЬЮ (`sub_5A5B10`, `[ДИЗ 0x5A627F]`) —
        // `sub_510BE0` (доля здоровья) против 0.6: здоров → `sub_5B6D80` (встать, если
        // сидит), ранен → `sub_5B6D30` (сесть, если стоит); no-op в нужной стойке, отказ
        // цены решением не мешает (возвращаемое значение движок игнорирует). Стоит ПОСЛЕ
        // доворота и до оружия/гранаты/выстрела — как в теле; у `assaulttech` (тело
        // `sub_5AB170`) этой строки нет, как и гранатной ветки ниже. Дошёл сюда только
        // «прицелившийся» проход — как у движка, где ветка кода 1 («подойдем поближе»)
        // выходит раньше проверки угла.
        if sensed.assault && !sensed.assault_tech && sensed.aimed_at_target {
            let _ = world.stance_by_health(body);
        }
        // Гранатная ветка thinkAttack (`5A5B10:375-475`) — между доворотом
        // и выстрелом, в порядке тела. Гейт с побочками (`sub_5B7900` ПЕРЕКЛЮЧАЕТ руки,
        // `sub_5B77E0(AssaultWC)` ставит штурмовое оружие) живёт в шве; `true` — бросаем:
        // следующий `fire` уходит в ThrowActivity через активный предмет. Отказ броска
        // (`sub_5B71A0 == 0`, в т.ч. «небезопасно» `sub_5B5E50` внутри) — `*(this+12) = 3`:
        // ход сдан (у оригинала ветка НЕ падает к выстрелу). Провал ГЕЙТА — наоборот,
        // честное падение к выстрелу тем же кадром (`false` шва). KDR-131 хвост: тело
        // `sub_5A5B10` — только у `assault`; у `assaulttech` атаки `sub_5AB170` гранатного
        // гейта нет вовсе (ни одного `sub_5B7900` в callee).
        if sensed.assault && !sensed.assault_tech && world.arm_grenade(body, target) {
            if world.fire(body, target) {
                return Some(Act::Fire { body, target });
            }
            // Отказ броска (`sub_5B71A0 == 0`) — фаза 3: ход сдан.
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }
        // Хвост (B6): `Fixed::thinkAttack` (`sub_59CEB0`, default-ветка) САДИТСЯ перед
        // выстрелом — `sub_5B6D30` сразу после пройденной проверки угла, перед `sub_5B6CA0`/
        // `sub_5B71A0`. «Стреляет сидя» — штатное поведение класса; no-op, если уже сидит;
        // отказ по MP выстрелу не мешает. У Patrol (`sub_5A00D0`) и техники этих вызовов нет.
        if sensed.aimed_at_target && !sensed.assault && !sensed.patrols && !sensed.tech {
            let _ = world.sit_down(body);
        }
        if sensed.aimed_at_target && world.fire(body, target) {
            return Some(Act::Fire { body, target });
        }
        // (b): отказ ВЫСТРЕЛА. У оригинала доживший до фабрики выстрел не
        // отказывает (см. доку [`Sensed::aimed_at_target`] в scene); здесь мир ещё может —
        // чужое не-враждебное тело на линии, соревновавшийся расход очков. Прежнее падение
        // к `None` крутило кадр впустую до сторожа бюджета, а ход за ходом складывалось в
        // живой цикл «отход — подход — отход». Теперь: первый отказ — честное падение к
        // «подойдем поближе» ниже; повторный отказ В ТОМ ЖЕ ХОДУ — ход сдан.
        if sensed.aimed_at_target && !self.fire_refused.insert(body) {
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }
        // «подойдем поближе» с half-route (`sub_530FD0`) — у ШТУРМОВИКА и
        // ПАТРУЛЯ (callers `sub_530FD0`: `5A5B10`, `5A00D0`, `5A9000`, `5AB170`); фиксированный
        // лист маршрута в коде 1 не строит вовсе.
        if (sensed.assault || sensed.patrols)
            && sensed.route_to_target
            && world.approach(body, target)
        {
            return Some(Act::Approach { body, target });
        }
        // "нет линии огня - добавляем врага в список игнорирования". THIS is where the
        // target goes into the node's ignore list -- the engine's `sub_576700` pushes the ENTITY,
        // and only this function knows it as a number -- and `tick_attack`'s interrupt-`1` arm
        // has already confirmed a next target exists (`Inputs::next_target`). The frame reports a
        // RETARGET rather than a give-up: the node stays in `Attack` and fires at the re-focused
        // target on a later frame.
        if !sensed.aimed_at_target && sensed.turned_onto_target && sensed.next_target.is_some() {
            match self.nodes.get_mut(&body) {
                Some(Node::Fixed(node)) => node.push_ignored(target),
                Some(Node::Assault(node)) => node.push_ignored(target),
                _ => {}
            }
            return Some(Act::Retarget {
                body,
                ignored: target,
            });
        }
        // да-ветка `sub_5B60F0` (аудит §2.1) — узел решил «сидит: встать и
        // повторить попытку», очистил ignore и держит `phase = 2`; мир выполняет само вставание
        // (`sub_5B6D80`) действием кадра. Отказ мира — честный [`Act::GaveUp`] через `None`
        // ниже, чтобы сидячее тело не крутило кадр впустую.
        if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
            if node.take_stand_up_request().is_some() {
                if world.stand_up(body) {
                    return Some(Act::StandUp { body });
                }
                return None;
            }
        }
        // (b): подход недоступен (маршрут пуст или тело уже вплотную), ретаргета
        // нет — прежний `None` держал `phase = Working` до сторожа бюджета кадра и складывал
        // ход за ходом в живой цикл «топчется туда-сюда». Честный конец: узел переиграет
        // попытку со свежего хода.
        self.spent.insert(body);
        Some(Act::GaveUp { body })
    }

    /// The body of the state the node is in -- this port's own minimum, see the module doc.
    pub(super) fn act(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        state: NodeState,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        // M12 (P1-14): ...except for an ALARMIST, whose node runs before the mood is consulted --
        // because its node is what SETS the mood. `sub_59C6C0` writes the forced-shock byte at the
        // top of its body, ahead of its own panic gate; letting the mood arm below answer first
        // would make the class panic exactly once and then never think again. See
        // [`super::ai_civil`] and `tick`'s matching exemption.
        if let Some(CivilianBehaviour::Alarmist) = sensed.civilian {
            return self.alarmist_step(body, world);
        }

        // The mood comes first, because in the original it is a different driver entirely.
        match sensed.mood {
            Mood::Frozen => return Some(Act::Frozen { body }),
            Mood::Fleeing => {
                return match sensed.target {
                    Some(from) if world.flee(body, from) => Some(Act::Flee { body, from }),
                    // Nowhere to run, or nothing to run from: the body loses its turn rather than
                    // standing there being asked again every frame.
                    _ => {
                        self.spent.insert(body);
                        Some(Act::GaveUp { body })
                    }
                };
            }
            // Berserk reaches the same act as a calm body -- see `Mood`'s own doc.
            Mood::Normal | Mood::Berserk => {}
        }

        // M9: a civilian never reaches either combat state machine -- see the `civilian` arm in
        // `tick`. M12 (P1-12): it reaches its OWN, which is where its whole turn happens.
        match sensed.civilian {
            Some(CivilianBehaviour::Wanders { .. }) => return self.civilian_step(body, world),
            // M12 (P1-14): each of the three new classes runs its whole turn here, for the same
            // reason the civilian one does.
            Some(CivilianBehaviour::Bot { kind }) => {
                return self.bot_step(body, kind, world);
            }
            Some(CivilianBehaviour::Bus) => return self.bus_step(body, world),
            // Handled above, ahead of the mood dispatch.
            Some(CivilianBehaviour::Alarmist) => return self.alarmist_step(body, world),
            // `Indifferent` свой ход сдаёт В ТИКЕ (panic-гейт `sub_59AA50`),
            // актора он не становится; ветка — страховка на случай будущей проводки.
            Some(CivilianBehaviour::Indifferent) => {
                self.spent.insert(body);
                return Some(Act::GaveUp { body });
            }
            Some(CivilianBehaviour::Still) | None => {}
        }

        // The look-round sweep is THREE RotateActivity legs, not an idle counter.
        //
        // Before this, `LookRound` fell into the give-up arm and returned `None` without marking
        // the body spent, so a body that entered the sweep just sat there: its counter only moved
        // on frames when nobody else was walking, and a live run stalled fifteen bodies in this
        // state until the frame budget cut the turn off.
        //
        // The leg is the node's own counter AFTER this frame's tick, which lines up with the
        // engine: `thinkBase`/`thinkFixed` queues the first leg on the way in, so leg `0` is the
        // entry turn, `1` and `2` are queued by the sweep itself, and reading `2` ends it.
        if matches!(
            state,
            NodeState::Fixed(State::LookRound) | NodeState::Assault(AssaultState::LookRound)
        ) {
            let leg = match self.nodes.get(&body) {
                Some(Node::Fixed(node)) => node.look_step(),
                Some(Node::Assault(node)) => node.look_step(),
                // У `PatrolEnemyNode` look-round нет вовсе — сюда он не
                // доходит по построению (guards выше), счётчик читать не у кого.
                Some(Node::Patrol(_)) => 0,
                // No civilian node has a look-round state at all -- the guard above cannot select
                // one, and a `CivilianNode` that somehow got here has no sweep counter to read.
                Some(Node::Civilian(_) | Node::Bot(_) | Node::Bus(_) | Node::Alarmist(_))
                | None => 0,
            };
            if world.sweep_turn(body, leg) {
                return Some(Act::Sweep { body, leg });
            }
            // Nowhere to turn: end the turn rather than hold it.
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }

        let acted = match state {
            NodeState::Fixed(state) => match state {
                State::Attack => self.attack_chain(world, body, sensed, from_base),
                // `sub_5B8230`, the shared item walk. Arrival calls `sub_5B64B0`
                // ("возьмем, если сможем") and moves the node on to `Return2Base` either way --
                // exactly what the helper's dispatcher does on its `return 0`.
                State::KitTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Fixed(node)) => node.kit_target(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_kit(body, cell);
                            if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                                node.set_state(State::Return2Base);
                                node.set_kit_target(None);
                            }
                            return Some(Act::TakeKit { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // An empty route: the original's helper returns 0 and the DISPATCHER
                            // writes state 3 (`Return2Base`) for this body -- staying in KitTake
                            // would spin GaveUp forever, because only `sub_machine_finished`
                            // leaves it and this port drives that from the take itself.
                            if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                                node.set_kit_target(None);
                                node.set_state(State::Return2Base);
                            }
                            None
                        }
                        None => None,
                    }
                }
                // A patrolling body walks a leg of its patrol; anything else in these states
                // ends on its own (`tick_base`'s retry branch, `tick_look_round`'s step counter).
                State::Base if sensed.patrols && sensed.target.is_none() => {
                    let walked = self.patrol_step(body, world);
                    // Either way this body's turn is over: it either walked toward its point or has
                    // nowhere to walk to, and asking it again every frame would hold the turn open.
                    self.spent.insert(body);
                    return walked.then_some(Act::Patrol { body });
                }
                // `thinkReturn2Base` ожив — спавн-клетка приходит из мира
                // ([`AiWorld::spawn_hex`], `PopulationPlacement::spawn_hex`), ходьба домой —
                // тот же маршрут+MoveActivity (`0x227`), каким ходит патруль. «Маршрут пуст»
                // — тело доигрывает ход; random-из-диска базы (`sub_5B54A0`) не
                // воспроизводим и остаётся задокументированной разницей.
                //
                // У ТЕХНИКИ тот же state 2 — `sub_5A8910`, возврат
                // НАПРАВЛЕНИЯ: доворот на курс расстановки, а не путь на клетку. Тело не
                // ходит, поэтому `at_home` у него всегда true — раньше состояние мгновенно
                // сваливалось в Base и разворот не играл вовсе.
                State::Return2Base if sensed.tech => {
                    // Arm принимает обе tech-строки листа: `fixedtech` — по контракту §2.4,
                    // `patroltech` — у которого состояния возврата в таблице нет вовсе
                    // (§2.5), и разворот на курс для него честнее прежней ходьбы «домой»
                    // через карту. Курс восстановлен — Base, дальше патруль.
                    if sensed.at_spawn_heading {
                        // Курс восстановлен: тик следующим проходом снимет узел в Base.
                        return None;
                    }
                    let heading = world.spawn_facing(body)?;
                    if world.turn_to_heading(body, heading) {
                        return Some(Act::ReturnHeading { body });
                    }
                    None
                }
                State::Return2Base => {
                    let home = world.spawn_hex(body)?;
                    if world.body_hex(body) == Some(home) {
                        // На месте: `tick_return_to_base` следующим проходом снимет узел
                        // в `Base` (at_home из мира).
                        return None;
                    }
                    if world.patrol_walk(body, home) {
                        return Some(Act::Patrol { body });
                    }
                    // Пустой маршрут — «в диске базы» у движка; здесь честный конец хода.
                    self.spent.insert(body);
                    Some(Act::GaveUp { body })
                }
                State::Base => return None,
                // Ходьба к запасённой клетке предмета и `sub_5B8460` на ней.
                // Без запаса (мир не ответил `weapon_site`) тело по-прежнему доигрывает ход —
                // но теперь это случай «оружия нигде нет», а не вечная дыра.
                State::WeaponSearch | State::WeaponTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Fixed(node)) => node.kit_target(),
                        _ => None,
                    };
                    let Some(cell) = cell else {
                        // Оружия нигде нет: тело доигрывает ход — прежняя честная дыра,
                        // теперь с понятной причиной (мир ответил «предметов нет»).
                        self.spent.insert(body);
                        return Some(Act::GaveUp { body });
                    };
                    if world.body_hex(body) == Some(cell) {
                        // Прибытие: полный хвост `sub_5B8460` (подбор 1.5, граната,
                        // экипировка, нормализация ≤2) — в мире. Его ответ — всегда 1
                        // при состоявшемся прибытии; узел уходит домой ("взял, домой")
                        // независимо от того, прошёл ли ствол компаратору.
                        let taken = world.take_weapon_at(body, cell);
                        if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                            node.set_state(State::Return2Base);
                            node.set_kit_target(None);
                        }
                        return Some(Act::TakeWeapon { body, taken });
                    }
                    if world.patrol_walk(body, cell) {
                        return Some(Act::Patrol { body });
                    }
                    // Маршрута нет: `sub_59F030`/`sub_5A30A0` отвечают «домой»
                    // (возврат к `thinkReturn2Base`), клетка предмета сбрасывается.
                    if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                        node.set_kit_target(None);
                        node.set_state(State::Return2Base);
                    }
                    None
                }
                // Switched off (`sub_5A4B90`). A stopped node is caught in `tick` before it is ever
                // asked to act; this arm exists so a caller restoring a saved node cannot fall
                // through into somebody else's behaviour.
                State::Stopped => None,
                // Handled above, before the class dispatch.
                State::LookRound => None,
            },
            // M11: `AssaultEnemyNode`. The states that HAVE a body in this port are the four whose
            // engine handlers were read whole.
            NodeState::Assault(state) => match state {
                AssaultState::Attack => self.attack_chain(world, body, sensed, from_base),
                // "|A|thinkPursuit: идем в заданную точку" -- the walk `FixedEnemyNode` never
                // makes, because it has no such state.
                AssaultState::Pursuit => {
                    let walked = self.pursuit_step(body, world);
                    self.spent.insert(body);
                    return walked.map(|cell| Act::Pursue { body, cell });
                }
                // `thinkFixed` decided on its own (idle, sweep entry, weapon hunt) and reported the
                // turn through the phase, exactly like `thinkBase`.
                AssaultState::Fixed => return None,
                // Тела `sub_5A7480`/`sub_5A7860` прочитаны (аудит round2 §2):
                // ходьба к chase-паре и подбор `sub_5B8460` на ней; единственный выход обоих —
                // `state = 0` (thinkFixed), взял или нет.
                AssaultState::WeaponSearch | AssaultState::WeaponTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Assault(node)) => node.remembered_enemy(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_weapon_at(body, cell);
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_remembered_enemy(None);
                                node.set_state(AssaultState::Fixed);
                            }
                            return Some(Act::TakeWeapon { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // Маршрут пуст — «target_cell = своя клетка, return 1» тела
                            // `sub_5A7480`: следующий проход читает «стоим на ней» и
                            // завершает через подбор. Здесь — сброс клетки, состояние
                            // снимет тик тем же способом.
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_remembered_enemy(None);
                            }
                            None
                        }
                        None => None,
                    }
                }
                // `sub_5A6F40` — общий ходячий помощник `sub_5B8230(this+72)`
                // над chase-парой: ходьба к запомненной клетке, на прибытии — подбор
                // (`sub_5B64B0`, хвост помощника) и `state = 0`; пустой маршрут — тот же
                // «0» без подбора. Раньше состояние возвращало `None` и тело рапортовало
                // `GaveUp`, ни разу не шагнув к погоне.
                AssaultState::WaitMove => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Assault(node)) => node.remembered_enemy(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_kit(body, cell);
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_state(AssaultState::Fixed);
                            }
                            return Some(Act::TakeKit { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // Пустой маршрут — помощник ответил «0»: в thinkFixed.
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_state(AssaultState::Fixed);
                            }
                            None
                        }
                        None => {
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_state(AssaultState::Fixed);
                            }
                            None
                        }
                    }
                }
                // `sub_561140` does nothing at all -- and a node in state `6` never reaches `act`
                // anyway, because `tick` asks slot 7 first. `sub_5A7430` puts the node back in
                // `thinkFixed` inside the tick itself and has no act of its own.
                AssaultState::Stopped | AssaultState::Interrupted => None,
                // Handled above, before the class dispatch.
                AssaultState::LookRound => None,
            },
            // `PatrolEnemyNode`'s own acts. Ноги ходьбы у него те же, что у
            // фиксированного листа (patrol_step / patrol_walk), но состояния — свои семь.
            NodeState::Patrol(state) => match state {
                PatrolState::Attack => self.attack_chain(world, body, sensed, from_base),
                // `thinkPatrol`'s ходячая нога — тот же `patrol_step`, что у листа: кадр либо
                // ведёт тело к точке, либо честно доигрывает ход («мне некуда ходить!!!»).
                PatrolState::Patrol => {
                    let walked = self.patrol_step(body, world);
                    self.spent.insert(body);
                    return walked.then_some(Act::Patrol { body });
                }
                // `sub_5A2B60`/`sub_5A30A0`: ходьба к клетке предмета (+80/+84) и хвост
                // `sub_5B8460` на ней; «домой» у патруля — это thinkPatrol, а не Return2Base.
                PatrolState::WeaponSearch | PatrolState::WeaponTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Patrol(node)) => node.patrol_target(),
                        _ => None,
                    };
                    let Some(cell) = cell else {
                        // Оружия нигде нет: доигрываем ход — прежняя честная дыра.
                        self.spent.insert(body);
                        return Some(Act::GaveUp { body });
                    };
                    if world.body_hex(body) == Some(cell) {
                        let taken = world.take_weapon_at(body, cell);
                        if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                            node.set_patrol_target(None);
                            node.set_state(PatrolState::Patrol);
                        }
                        return Some(Act::TakeWeapon { body, taken });
                    }
                    if world.patrol_walk(body, cell) {
                        return Some(Act::Patrol { body });
                    }
                    // Маршрута нет — к патрулю; следующий thinkPatrol переспросит гейт оружия.
                    if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                        node.set_patrol_target(None);
                        node.set_state(PatrolState::Patrol);
                    }
                    None
                }
                // `sub_5A2330` на точке сбора: тройня подбора + нормализация, затем thinkPatrol.
                PatrolState::ThingTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Patrol(node)) => node.patrol_target(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_things_at(body, cell);
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patrol_target(None);
                                node.set_state(PatrolState::Patrol);
                            }
                            return Some(Act::TakeThings { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patrol_target(None);
                                node.set_state(PatrolState::Patrol);
                            }
                            None
                        }
                        None => None,
                    }
                }
                // `sub_5A0BB0`: в досягаемости — `sub_5B4490(healer, patient)`; иначе — подход
                // к пациенту. Отказ мира снимает пациента и возвращает тело к патрулю.
                PatrolState::Cure => {
                    let patient = self.nodes.get(&body).and_then(|node| match node {
                        Node::Patrol(node) => node.patient(),
                        _ => None,
                    })?;
                    let in_reach = world
                        .bodies_distance(body, patient)
                        .is_none_or(|d| d <= CURE_REACH);
                    if in_reach {
                        if world.cure_ally(body, patient) {
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patient(None);
                                node.set_state(PatrolState::Patrol);
                            }
                            return Some(Act::Cure { body, patient });
                        }
                        return None;
                    }
                    let Some(hex) = world.body_hex(patient) else {
                        if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                            node.set_patient(None);
                            node.set_state(PatrolState::Patrol);
                        }
                        return None;
                    };
                    if world.patrol_walk(body, hex) {
                        return Some(Act::Patrol { body });
                    }
                    // Подхода нет (`55CC20` ложь у движка): пациента снять, к патрулю.
                    if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                        node.set_patient(None);
                        node.set_state(PatrolState::Patrol);
                    }
                    None
                }
                // `sub_5A1E80`'s нога: та же ходьба, но клетка — общая точка `+80/+84`.
                PatrolState::Pursuit => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Patrol(node)) => node.patrol_target(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // Пустой маршрут: точка = своя клетка, следующий проход сдается.
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patrol_target(None);
                            }
                            None
                        }
                        None => None,
                    }
                }
                PatrolState::Stopped => None,
            },
            // M12 (P1-12): handled above, before the mood and the sweep -- a civilian's whole turn
            // is `CivilianNode::tick` and it never reaches the class dispatch.
            //
            // M12 (P1-14): and the same for the three new classes, whose whole turns are
            // `bot_step`, `bus_step` and `alarmist_step`. Reachable only when `sense` has changed
            // its mind about a body between the frame that built the node and this one.
            NodeState::Civilian(_)
            | NodeState::Bot(_)
            | NodeState::Bus(_)
            | NodeState::Alarmist => None,
        };
        match acted {
            Some(act) => Some(act),
            // It had a target and could act on neither -- see the module doc.
            None => {
                self.spent.insert(body);
                Some(Act::GaveUp { body })
            }
        }
    }
}
