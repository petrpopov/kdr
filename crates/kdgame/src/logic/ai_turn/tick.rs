//! Тик стороны ИИ: `AiSide::tick` — один кадр хода по дереву узлов.

use super::*;

impl AiSide {
    /// Один кадр стороны: `CompoundNode::slot2` (`sub_596870`), чтение порта.
    ///
    /// Ровно ОДИН ребёнок, курсорное тело `order[cursor]`, получает полный кадр («v7 = ТОЛЬКО курсорный ребёнок: slot2(child, done)»); остальные обслуживаются ([`Self::service`], `sub_5969D0`). Курсор == хвост: ход стороны доигран.
    /// Ребёнок, сообщивший «отходил», приносит свой вес (`slot4` = 1.0) в накопитель, курсор сдвигается.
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

        // `sub_5969D0()`: обслуживание ВСЕГДА, даже когда ход доигран: reep остановленных детей с фиксапом курсора, доставка прерываний ходьбы (ретейк), tick(NULL) некурсорных.
        self.service(world, &bodies);

        // Догоняющее завершение: ходьба очередью отмечает тело «отходившим» РАНЬШЕ, чем играет его активность (одна нога = ход); движок держит ходящего ребёнка КУРСОРНЫМ, пока его слот `+0x10` занят (пре-гейт BUSY). Порт повторяет наблюдаемое:
        // курсор стоит на сыгравшем теле, пока его активность играет, и завершает ребёнка тем же кадром, как только слот свободен.
        while let Some(&body) = self.order.get(self.cursor) {
            if !self.spent.contains(&body) || world.activity_owner() == Some(body) {
                break;
            }
            self.completed_weight += 1.0;
            self.cursor += 1;
        }

        let mut census = Census::default();
        // Играющая активность — прогресс; как у движка, кадр держит только активность КУРСОРНОГО ребёнка, чужие ходьбы его не замораживают.
        let mut any_action_playing = false;

        let mut sit_report: Option<usize> = None;
        // Актор кадра ТОЛЬКО курсорное тело (`sub_596870` не спрашивает никого, кроме курсорного ребёнка). Условия `actor.is_none() && !sensed.previous_action_busy` ниже сохранены: для одного тела они отвечают то же, busy-гейт пер-тельный.
        let mut actor: Option<(usize, NodeState, Sensed, bool)> = None;
        // Курсорный ребёнок: ниже цикл, исполняемый ровно один раз, записан одноитерационным циклом, чтобы `continue` ветвей сохранили смысл.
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
            // Замеченное, остановившее ходьбу тела (код 5 `sub_5C0F20`), доставляется в `service` для КАЖДОГО тела: прерывание ходьбы не спрашивает, кончило ли тело ход, оно ретейкает ход. Сам КОД доставляется узлу на его следующем тике в состоянии Attack, где обработчики чистят `*(this+9)`.
            if self.spent.contains(&body) {
                // Курсорное тело сыграло, но его активность ещё играет: кадр ждёт её (каскад выше); нового решения ветка не принимает.
                any_action_playing = true;
                continue;
            }
            // `mut`: перефокус по списку игнорирования ниже может перевести цель узла на следующего видимого врага с перезапросом угла/линии на цель.
            let mut sensed = world.sense(body);
            if sensed.previous_action_busy {
                any_action_playing = true;
            }
            // Событие «кончились мувпоинты» этого тела — поле `+0x24` узла; доставляется в ветках ниже (после подавления кода 1: поле одно, у движка последний писатель — свежее событие, а движение только что доиграло).
            let move_points_spent = self.move_points_events.remove(&body);
            // `sub_59CE60`, слот 7 vtable обоих классов: выключенный узел, у которого ничего не играет, ЗАКОНЧИЛ. Спрашивается до входа в машину, чтобы сторона не держала ход открытым на узле, который думать уже не может (собственный обработчик состояния `6` движка отвечает «готово» и не выходит).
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

            // Паникующее тело НЕ думает: в оригинале паника подменяет того, кто ведёт тело (`PanicPlayerImp`), а не питает его дерево, лист остаётся как был, а кадр решает настроение.
            //
            // `alarmist` исключён, и это не удобство: `sub_59C6C0` пишет байт принудительного шока в ВЕРХУ тела, до собственного гейта паники, и это единственный писатель байта в движке. Перестав тикать узел, когда тело в шоке, вызывающий заморозил бы флаг и превратил вечно паникующий класс в паникавший раз ([`super::ai_civil`]).
            if sensed.mood == Mood::Frozen
                && !matches!(sensed.civilian, Some(CivilianBehaviour::Alarmist))
            {
                // Шок: остаток хода потерян там, где стоит.
                self.spent.insert(body);
                if actor.is_none() {
                    actor = Some((body, NodeState::Fixed(State::Base), sensed, false));
                }
                continue;
            }

            // ГРАЖДАНСКИЙ — другой класс узла, а не боевой лист с выключенным боем: `CivilianNode`/`IndifferentNode`/`FixedNPCNode` идут из своей фабрики (`sub_5526E0`) и не делят автомат с `FixedEnemyNode`; ни у одного нет `thinkWeaponSearch`, куда порт их раньше загонял. Боевой лист для этих тел не входится вовсе.
            if let Some(civilian) = sensed.civilian {
                // `CivilianNode::tick` (`sub_59A760`) открывается ТЕМ ЖЕ гейтом, что оба боевых листа: `sub_5C3800()` ненулевой, и весь одиннадцатисостоянный `switch` пропускается, `*a2 = 1` (доиграно) и `return 1.0`, ни одно поле не тронуто.
                //
                // Смысл гейта не решён: `sub_5C3800` это `*(dword_7112EC + 16) == 0` с 54 вызывающими из несвязанных подсистем, и разведка записывает два чтения, неразличимых без захвата в рантайме. Здесь полярность, принятая для `LeafNode`/`AssaultNode` (`in_combat == false` пропускает), так что в худшем случае все узлы порта ошибаются одинаково.
                if !in_combat {
                    self.spent.insert(body);
                    continue;
                }
                match civilian {
                    // `IndifferentNode` (`sub_59AA50`) — «подготовка паники»: в ПЕРВОМ кадре хода (`phase == 0`, сбрасывается `begin_turn`) тело отдаётся `PanicPlayerImp` ([`Self::panic_gate`] с `assign`; на выдаче состояние переснимается), байт ожидания `+12 = 1`; пока реакция играет (`sub_5AD010`),
                    // кадр держится (`*a2 = 0`, 0.0), затем ход сдаётся (`*a2 = 1`, 1.0). `sub_5C3800`-гейт оригинал ставит ПЕРЕД выдачей: вне боя ход сдаётся сразу. ПОИСКА ОРУЖИЯ у класса нет вовсе, в боевые машины он не падает.
                    CivilianBehaviour::Indifferent => {
                        let fresh = self.indifferent_gated.insert(body);
                        let holds = self.panic_gate(body, fresh, world);
                        if !holds {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                    // `FixedNPCNode::tick` (`sub_59A9B0`) просто отдаёт ход: в теле нет НИ ОДНОГО panic-вызова (callees: 515C40/516550/5164E0), только перезавод часов idle-клипа; этим два класса `Still` и различаются.
                    CivilianBehaviour::Still => {
                        self.spent.insert(body);
                        continue;
                    }
                    // Настоящий `CivilianNode`. Машина идёт в `act`: несколько состояний строят маршруты, а за кадр у порта двигается одно тело (док модуля).
                    CivilianBehaviour::Wanders { .. } => {
                        // Событие `5` `sub_59AD60`. Доставляется здесь, до решения, кто действует, чтобы гражданский, подстреленный в чужой ход, знал об этом к своему ходу.
                        if let Some(hit) = world.take_civilian_hit(body) {
                            if let Node::Civilian(node) = self
                                .nodes
                                .entry(body)
                                .or_insert_with(|| Node::Civilian(CivilianNode::new()))
                            {
                                // Обработчику нужен мир: `sub_598AB0` не только пишет поля, но и зовёт `sub_545F70(.., 1)` и пускает тело БЕЖАТЬ ([`CivilianWorld::set_gait`]).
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
                    // Три класса ботов: та же форма, что у гражданской ветки, и по той же причине (состояния строят маршруты и ставят ходьбу, а порт двигает одно тело за кадр).
                    CivilianBehaviour::Bot { kind } => {
                        // `sub_5AD6D0(this + 5, 7)` подписал узел на «кончились мувпоинты», и это доставка. Это НЕ сокращение конца хода: каждый из шести обработчиков сам проверяет `+24 == 7`, чистит поле и кончает ход изнутри машины, что и мешает боту ходить по гексу за кадр вечно.
                        // Событие приходит КАНАЛОМ ([`AiWorld::take_move_points_interrupt`], писатель мир при завершении движения с mp == 0), как у боевых классов.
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
                    // У автобуса такого наблюдателя нет: `sub_59A660` ни на что не подписана, ни один обработчик не читает поле события. Автобус без очков хода вызывающий объявляет доигравшим: собственный ответ порта.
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
                    // Паникёр НЕ завязан на очки хода: он не ходит, и тело с пустым бюджетом всё равно форсирует свой байт паники и тратит ход на реакцию.
                    CivilianBehaviour::Alarmist => {
                        if actor.is_none() && !sensed.previous_action_busy {
                            actor = Some((body, NodeState::Alarmist, sensed, false));
                        }
                        continue;
                    }
                }
            }

            // Где стоит тело, для теста «дошел до заданной точки» в `thinkPursuit`; преследуемая клетка живёт на УЗЛЕ (`+72/+76`), в `sense` сравнение не сделать.
            let here = world.body_hex(body);
            let assault = sensed.assault;
            // Швы мира, о которых надо сообщить ПОСЛЕ того, как узел подумал; собираются здесь, потому что запись узла держит изменяемое заимствование.
            let mut drop_shot_at = false;
            // «я увидел врага!» уезжает в мир с РАДИУСОМ своего класса: 34.0 у гвардии (`0x697c20`), 22.0 у штурмовика и патруля (`0x697c3c`/`0x697c30`).
            let mut alert_about: Option<(usize, f32)> = None;
            let mut consume_trigger: Option<PursuitTrigger> = None;

            let entry = self.nodes.entry(body).or_insert_with(|| {
                if assault {
                    Node::Assault(AssaultNode::new())
                } else if sensed.patrols && !sensed.tech {
                    // `patrol` — ОТДЕЛЬНЫЙ класс (7 состояний, свой диспетчер `sub_59F910`); `patroltech` остаётся на листе: у техники из трёх состояний нет ни лечения, ни сбора, ни охоты за оружием.
                    Node::Patrol(PatrolNode::new())
                } else {
                    Node::Fixed(LeafNode::new())
                }
            }); // re-focus the node through its own ignore list -- the engine's
                // Разность `sub_5B7F10(visible, ignore, &rest)` по набору УЗЛА. Первая уцелевшая цель становится фокусом кадра; вторая — `next_target`, что прерывание `1` («нет линии огня») отдаёт узлу, когда он бросает текущую. С пустым списком ничего не перезапрашивается.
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
                    // Фокус уже та цель, что назвал `sense`: ничего не перезапрашивается.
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
            // Движок выбирает клетку обстрела в ДВУХ разных местах, и компараторы у них разные ([`AiSide::comparator_for`]); это говорит, какое из двух этот кадр: `thinkBase`, передающий узел в `thinkAttack`, или `thinkAttack`, открывающий ход, в котором уже был.
            let mut left_base = false;
            // Порядок `thinkAttack` движка: «выбрать клетку обстрела ПЕРВЫМ (`*(this+12) == 1`), переключать по прерыванию ПОСЛЕ»; блок перепозиции фазы 1 проваливается в `switch` по прерыванию, только когда победитель — собственная клетка тела. Поэтому на проходе, где выбор клетки ещё впереди,
            // код `1` («нет линии огня») не должен дойти до автомата: он потратил бы ход тела до перепозиции. Проход — `first_pass` порта (`repositioned` чистится в `begin_turn`, фаза `1` движка пишется на границе хода); тело, чей компаратор не отвечает клеткой вовсе (охрана дальности, `fixedtech`), пропускает выбор и подавление.
            let first_pass = !self.repositioned.contains(&body);
            let ticked = match entry {
                Node::Fixed(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // Клетка набора живёт НА узле (`+64/+68`), как клетка погони у штурмового класса: когда `thinkBase` припарковал узел в `KitTake`, свежий ответ мира уже не решает, куда он идёт.
                    if node.state() == State::KitTake {
                        ins.kit_site = node.kit_target();
                    }
                    // У состояний охоты за оружием тот же слот `+64/+68` несёт клетку ПРЕДМЕТА. Тело `sub_59EC80` зовёт `sub_5B59A0` внутри `thinkWeaponSearch` свежим ответом на каждом проходе, а `thinkWeaponTake` судит «предмет пропал» по ЗАПАСЁННОЙ клетке.
                    // Безоружность — достаточное условие парковки: переход Base -> WeaponSearch идёт в том же проходе диспетчера, и вопросы мира должны быть готовы ДО него. `kit_site` в этих состояниях сбрасывается: два продюсера одного слота не спорят.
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
                        // Достижимость клетки предмета узел проверяет самим маршрутом (`act`): «route есть, пока тело способно идти».
                        ins.route_available = ins.can_act;
                    }
                    // `route_available` у `thinkReturn2Base` про МАРШРУТ ДОМОЙ, а не к цели (`sense` отвечает целевой достижимостью): дом есть и тело способно идти → шаг делается в `act`, пустой маршрут честно доигрывает ход.
                    if node.state() == State::Return2Base {
                        ins.route_available = ins.can_act && world.spawn_hex(body).is_some();
                    }
                    // `sub_59D950`/`sub_5A13D0` зовут `sub_5B85B0` в самом верху thinkBase/thinkPatrol: вопрос мира должен звучать ДО решения обработчика, поэтому он здесь, в тике, а не в `act`. Один раз на кадр МЫШЛЕНИЯ: пока играет активность, обработчик не запускается вовсе.
                    if node.state() == State::Base && !sensed.previous_action_busy {
                        world.self_heal(body);
                    }
                    if ins.interrupt == Interrupt::NoLineOfFire
                        && first_pass
                        && Self::comparator_for(&sensed, node.state() == State::Base).is_some()
                    {
                        ins.interrupt = Interrupt::None;
                    }
                    // Код 7 из канала, не из `can_act`; после подавления кода 1 (поле одно, последний писатель — свежее событие).
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    let before = node.state();
                    // КОД замеченного — `*(this+9)` движка, потребляемое самим `thinkAttack`: доставляется на первом тике узла, дошедшем до `tick_attack` (состояние входится проходом раньше веткой «цель найдена» `tick_base`, которая прерывание не читает), и чистится сразу после, где обработчики пишут `*(this+9) = 0`.
                    // Доставка стоит ПОСЛЕ подавления кода 1: единственное поле движка пишет последний писатель. Штурмовой узел получает непотраченную ходьбу, но НЕ код: его `thinkAttack` (`sub_5A5730`) не прочитан, и выдумывать его обработку порт не станет.
                    if before == State::Attack
                        && ins.interrupt == Interrupt::None
                        && self.new_enemy_interrupts.remove(&body)
                    {
                        ins.interrupt = Interrupt::NewEnemy;
                        // Обработчики движка отвечают на коды 4/5 `phase = 1`, а фаза `1` заново открывает блок «выбрать клетку обстрела» на следующем проходе. Этот набор — замена гейта блока в порте и открывается так же: ретейк хода может снова выбрать клетку обстрела.
                        self.repositioned.remove(&body);
                    }
                    let ticked = node.tick(&ins);
                    left_base = before == State::Base && node.state() == State::Attack;
                    if before == State::Attack {
                        // Обработчик получил кадр (или состояние ушло из Attack по другой причине); поле его не переживает.
                        self.new_enemy_interrupts.remove(&body);
                    }
                    // Ветка СВОЕЙ цели `sub_59D950` (`sub_5B4950` нашёл, не доклад группы) печатает «я увидел врага!» и рассылает СВОИМ с радиусом 34.0, дальше, чем слышат штурмовики/патруль: гвардия стоит на посту и держит большую связь. Ветка группы (`sub_5B4AC0`) не рассылает: врага увидел кто-то другой, его «я увидел» уже разошлось.
                    if left_base && !sensed.group_spotted_enemy {
                        if let Some(target) = sensed.target {
                            alert_about = Some((target, AI_ALERT_RANGE_FIXED));
                        }
                    }
                    ticked
                }
                Node::Assault(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // Событие 3 (смерть), assault-половина `sub_5A4650`: репортёр доклада умер → доклад снят целиком, «сообщили» больше не открывает погоню.
                    world.forget_dead_report(body);
                    // `sub_5A6650` (thinkFixed) зовёт `sub_5B85B0` в своём верху: та же проводка, что у стационарного листа выше.
                    if node.state() == AssaultState::Fixed && !sensed.previous_action_busy {
                        world.self_heal(body);
                    }
                    // Охота за оружием штурмового класса живёт на chase-паре (`+72/+76`, порт-сжатие, [`AssaultNode::tick_weapon_search`]). В `WeaponSearch` клетка перечитывается из мира КАЖДЫЙ кадр (тело `sub_5A7480` зовёт `sub_5B59A0` на каждом проходе);
                    // безоружность — достаточное условие, чтобы вопрос мира опередил вход в состояние. У техники (`assaulttech`) оружейных состояний нет вовсе.
                    if node.state() == AssaultState::WeaponSearch
                        || (!ins.has_usable_weapon
                            && !ins.tech
                            && node.state() != AssaultState::WeaponTake)
                    {
                        node.set_remembered_enemy(sensed.weapon_site);
                    }
                    // Память погони — узла, поэтому эти два входа заполняются из неё.
                    ins.remembered_enemy_position = node.remembered_enemy().is_some();
                    ins.at_remembered_position =
                        node.remembered_enemy().is_some() && node.remembered_enemy() == here;
                    // `sub_5A6F40` (состояние 7) зовёт общий ходячий помощник `sub_5B8230(this+72)`; его «0» (прибытие/пустой маршрут) пишет `state = 0`. У порта помощника выполняет `act` (ходьба + хвост подбора), поэтому честное значение здесь «ещё не ответило» (`false`): кадр держится, пока `act`
                    // не доведёт ходьбу и не переведёт узел сам; константа `true` заставляла WaitMove проваливаться в thinkFixed без шага к погоне.
                    // Тот же порядок, что у фиксированной ветки: `sub_5A5B10` гонит выбор клетки `sub_5A5730` на фазе 1 ДО `switch` по прерыванию; у штурмового класса выбор клетки на ретейке всегда есть (`sub_5A5730`), подавление безусловно.
                    if ins.interrupt == Interrupt::NoLineOfFire && first_pass {
                        ins.interrupt = Interrupt::None;
                    }
                    // Код 7 из канала, как у фиксированной ветки выше.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    // `sub_5A44A0` отказывается ПОДНЯТЬ флаг «в меня стреляли» в состояниях 2, 3 или 4: подстреленное при атаке тело не должно его помнить.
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
                    // «я увидел врага!»: все три обработчика, которые его печатают, следом зовут `sub_596A40(..., 22.0)` (`0x697c3c`), поднимающий `enemy_reported` у союзников.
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
                // `PatrolEnemyNode` (`sub_59F910`): свой набор входных правок по тем же правилам, что у двух других классов.
                Node::Patrol(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // Событие 3 (смерть), patrol-половина `sub_59FA50`: пациент `+56` умер → поле снято, лечение мёртвого не планируется. (Вторая половина, цель `+44`, у порта не хранится: цель перечитывается из мира каждый кадр, и мёртвое тело в выборку не попадает.)
                    if let Some(patient) = node.patient() {
                        if world.body_gone(body, patient) {
                            node.set_patient(None);
                        }
                    }
                    // `sub_5B85B0` зовут в верху thinkPatrol/thinkWeaponSearch/thinkThingTake/thinkCure (по телам всех четырёх обработчиков), до машины.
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
                    // Охота за оружием живёт на ТОЙ ЖЕ паре `+80/+84`, что и точка патруля: `sub_5B59A0(me, this+20)` пишет клетку предмета прямо в неё.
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
                    // Пациент живёт на узле (+56), дистанцию спрашивает мир (`sub_5B59FAD0`, порог 1.5).
                    ins.patient_in_reach = match node.patient() {
                        Some(p) => world
                            .bodies_distance(body, p)
                            .is_none_or(|d| d <= CURE_REACH),
                        None => false,
                    };
                    // «Стоим на запомненной точке» (`+80/+84 == here`): сбор на точке, сдача погони; тот же вопрос, что у chase-пары штурмовика.
                    ins.at_remembered_position =
                        node.patrol_target().is_some() && node.patrol_target() == here;
                    // Резерв `sub_59FD00` на ретейке как у штурмовой ветки: код 1 не должен списать ход до выбора клетки обстрела.
                    if ins.interrupt == Interrupt::NoLineOfFire && first_pass {
                        ins.interrupt = Interrupt::None;
                    }
                    // Код 7 из канала, как у двух других классов.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    let before = node.state();
                    let ticked = node.tick(&ins);
                    // «я увидел врага!» у патруля: в thinkPatrol/thinkThingTake/thinkCure/thinkPursuit, всегда с 22.0 (`0x697c30`); thinkAttack не рассылает.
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
                // Недостижимо по построению: гражданская ветка выше делает `continue` до этого, и ничто больше не кладёт `Node::Civilian` в карту. Сообщается «доиграно», а не тикается молча не той машиной: будущий вызывающий, дошедший сюда, потеряет ход, а не получит поведение вражеского листа.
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
                // У патруля клетка триггера пишется в ТО ЖЕ поле, что и точка патруля (`+80/+84`): погоня и маршрут живут на одной паре.
                if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                    node.set_patrol_target(cell);
                }
            }
            let state_now = self
                .nodes
                .get(&body)
                .map_or(NodeState::Fixed(State::Base), |node| node.state());
            if ticked.turn_spent {
                // `thinkPatrol` — состояние 0 `PatrolEnemyNode`, как `thinkBase` у `FixedEnemyNode`: патрулирующее тело, которому нечего атаковать, не стоит, а идёт к точке рядом, и ЭТО его ход. Порт моделирует одну форму листа на оба, поэтому нога патруля идёт здесь, после того как узел сообщил «доиграно».
                //
                // Такое тело НАМЕРЕННО ещё не помечается «отходило»: за кадр действует одно тело, и пометка всех в кадр, когда их узлы впервые отчитались, оставила бы ходить ровно одно тело патрулирующей стороны. Пометка в `act`, когда оно сделало свою ногу или ему отказано.
                if sensed.patrols && sensed.target.is_none() && sensed.can_act {
                    if actor.is_none() && !sensed.previous_action_busy {
                        actor = Some((body, NodeState::Fixed(State::Base), sensed, false));
                    }
                    continue;
                }
                // Штурмовое тело, кончившее ход в `thinkPursuit`, всё ещё должно миру ходьбу к преследуемой клетке: та же форма, что у ноги патруля выше, и по той же причине (один актор за кадр).
                if matches!(state_now, NodeState::Assault(AssaultState::Pursuit)) && sensed.can_act
                {
                    if actor.is_none() && !sensed.previous_action_busy {
                        actor = Some((body, state_now, sensed, false));
                    }
                    continue;
                }
                // Не-да ветка `sub_5B6D30` (`sub_59CEB0`, после `sub_5B60F0 == 0`): у движка присед идёт ВНУТРИ того же прохода обработчика, где ход сдан; у порта отходившее тело акт не получает, поэтому присед играется здесь, до пометки «отходил».
                // Отказ мира (`527F40`) ход уже не спасает: возврат игнорируется, как у движка.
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

        // Завершение курсорного ребёнка: порт-версия `if (*done == 1) { this+12 += child->slot4(); курсор = следующий; }` из `sub_596870`. «Отходил» = тело в `spent`, и ветви тика, и `act` (ходьба-очередь, отказ мира и т.д.).
        // Ещё играющая активность самого ребёнка завершение держит (каскад в начале кадра): у движка ходящий ребёнок остаётся курсорным, пока его слот занят.
        if let Some(&body) = self.order.get(self.cursor) {
            if self.spent.contains(&body) && world.activity_owner() != Some(body) {
                self.completed_weight += 1.0;
                self.cursor += 1;
            }
        }

        // Кадр, ждущий активность курсорного ребёнка (сыгравшего, но ещё играющего), тоже прогресс: активность ВИДНА.
        if !any_action_playing {
            if let Some(&body) = self.order.get(self.cursor) {
                any_action_playing =
                    self.spent.contains(&body) && world.activity_owner() == Some(body);
            }
        }

        // Страховка считает кадры БЕЗ ПРОГРЕССА, а не кадры: сторона из двадцати патрулирующих тел законно берёт по ходьбе кадров на каждое, и бюджет по времени обрубил бы ход посреди патруля. Прогресс — всё, что движется: доигрывающее тело или выполняемое действие.
        if self.spent.len() != spent_before
            || self.completed_weight != weight_before
            || acted.is_some()
        {
            self.frames = 0;
        } else {
            self.frames += 1;
        }
        // Ожидание видимо играющей активности — не тот застой, что ловит страховка: у неё свой, куда больший потолок (`MAX_FRAMES_WHILE_ACTION_PLAYS`).
        let budget = if any_action_playing {
            MAX_FRAMES_WHILE_ACTION_PLAYS
        } else {
            MAX_FRAMES_PER_TURN
        };
        let exhausted = self.frames >= budget;
        // Ход доигран, когда курсор == хвост (`*done = 1` в `sub_596870`).
        let done = self.cursor >= self.order.len() || exhausted;
        SideTick {
            done,
            // Числитель — накопитель веса плюс доля курсорного ребёнка; знаменатель — число детей (reep уменьшает знаменатель: «остановленный ребёнок исчезает из slot4»); подробности в [`Self::fraction_of`].
            fraction: self.fraction_of(),
            acted,
            exhausted,
            holding: self.order.len().saturating_sub(self.cursor),
            census,
        }
    }
}
