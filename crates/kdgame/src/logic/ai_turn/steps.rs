//! Шаги узлов стороны ИИ: служба, патруль, гражданский, бот, шина, паникёр, погоня, выбор клетки.

use super::*;

impl AiSide {
    /// `sub_5969D0`: обслуживание детей, КАЖДЫЙ кадр, даже когда ход доигран. Три половины:
    ///
    /// * **reep**: ребёнок, отвечающий слотом 7 «остановлен и ничего не играет» ([`Node::is_stopped`]), снимается с дерева: из [`Self::nodes`] и [`Self::order`], с фиксапом курсора (индекс < курсора: курсор влево; == курсора: остаётся на индексе, указывая на следующего).
    ///   Тела, покинувшие сторону (`side_bodies` их больше не называет), снимаются целиком; их активность играть уже не может, владелец мёртв. Остановка «на месте» (state 6 с сохранением узла) не годится: reep движка удаляет ребёнка, а узел привязан к сущности, которой больше нет,
    ///   так что новый жилец номера получает свежий лист (как [`Self::forget_body`]);
    /// * **доставка прерываний ходьбы** для КАЖДОГО тела: sighting снимает «отходил» и возвращает ход; курсор, уже прошедший тело, возвращается к нему (у движка ходящее тело и не перестаёт быть курсорным);
    /// * **tick(NULL)**: каждый ребёнок, кроме курсорного, получает [`Node::tick_null`] (`sub_5B8750(this, NULL)`): сброс фазы диспетчера без запуска автомата.
    pub(super) fn service(&mut self, world: &mut dyn AiWorld, bodies: &[usize]) {
        // Список детей пополняется первым появлением тела в `side_bodies`: порядок ВСТАВКИ (≙ спавна), не порядок номеров.
        for &body in bodies {
            if !self.order.contains(&body) {
                self.order.push(body);
            }
        }
        // reep: покинувшие сторону целиком; остановленные и без активности тоже (слот 7 = «остановлен и ничего не играет»).
        let mut reap: Vec<usize> = self
            .nodes
            .iter()
            .filter(|(&body, node)| !bodies.contains(&body) || node.is_stopped(false))
            .map(|(&body, _)| body)
            .collect();
        for &body in &self.order {
            if !bodies.contains(&body) && !reap.contains(&body) && !self.nodes.contains_key(&body) {
                // Тело без узла (ещё не тикалось), покинувшее сторону, просто из списка.
                reap.push(body);
            }
        }
        for body in reap {
            self.nodes.remove(&body);
            self.spent.remove(&body);
            self.repositioned.remove(&body);
            self.new_enemy_interrupts.remove(&body);
            self.move_points_events.remove(&body);
            self.fire_refused.remove(&body);
            self.forget_from_order(body);
            if self.panic_player.assigned() == Some(body) {
                self.panic_player.busy(false);
            }
        }
        // Приём событий «кончились мувпоинты» для КАЖДОГО тела: движение могло доиграть на последнем очке, пока владелец ждал завершения курсора; доставка в машину курсорному телу в кадре (см. tick).
        for &body in bodies {
            if world.take_move_points_interrupt(body) {
                self.move_points_events.insert(body);
            }
        }
        // Доставка прерываний ходьбы: ретейк снимает «отходил» и возвращает курсор.
        for &body in bodies {
            if world.take_walk_interrupt(body).is_some() {
                self.spent.remove(&body);
                self.new_enemy_interrupts.insert(body);
                if let Some(index) = self.order.iter().position(|&child| child == body) {
                    if index < self.cursor {
                        // Ход вернули телу, курсор которого ушёл дальше, как у движка, где ходящее тело не перестаёт быть курсорным. Сознательное исключение из «курсор не откатывается»: откат не регулярный выбор, а движковый ретейк (код 5).
                        self.cursor = index;
                    }
                }
            }
        }
        // tick(NULL) некурсорных: сброс фазы диспетчера (`sub_5B8750(this, NULL)`).
        for (index, &body) in self.order.iter().enumerate() {
            if index != self.cursor {
                if let Some(node) = self.nodes.get_mut(&body) {
                    node.tick_null();
                }
            }
        }
    }

    /// Один проход патрульной половины `thinkPatrol` (хвост `sub_5A13D0`, прочитан целиком). Порядок движка:
    ///
    /// ```text
    /// if (позиция == заданная точка) {            // "дошел до заданной точки - выбирает новую"
    ///     набор = pass field тела                  // bounded by move points -- MPLimitDrv
    ///     if (набор пуст) -> "мне некуда ходить!!!", +12 = 3, ход окончен НА МЕСТЕ
    ///     заданная точка = РАВНОМЕРНО СЛУЧАЙНЫЙ элемент набора
    /// }
    /// // "идем в заданную точку" -- falls through, so the freshly drawn point is walked to
    /// // in the SAME pass
    /// маршрут = путь к заданной точке
    /// if (маршрут пуст) заданная точка = позиция   // unreachable: put it back, do NOT end the turn
    /// else queue MoveActivity
    /// ```
    ///
    /// Точка живёт в узле между ходами: иначе тело блуждало бы случайно каждый ход, а не шло в одно место и затем выбирало снова. Возвращает, поставлена ли ходьба на деле.
    pub(super) fn patrol_step(&mut self, body: usize, world: &mut dyn AiWorld) -> bool {
        // Сюда доходят только патрулирующие тела, и ни одно не строка `assault`, так что фиксированный лист — верное умолчание (охрана `patrols` в `tick`).
        let stored = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Fixed(LeafNode::new()))
        {
            Node::Fixed(node) => node.patrol_target(),
            // У `PatrolEnemyNode` та же пара `+80/+84`, она же его точка сбора/погони; ходячую ногу оба класса делят здесь.
            Node::Patrol(node) => node.patrol_target(),
            Node::Assault(_)
            | Node::Civilian(_)
            | Node::Bot(_)
            | Node::Bus(_)
            | Node::Alarmist(_) => None,
        };
        let here = world.body_hex(body);

        // `None` покрывает и обнулённую точку конструктора, и сброс ниже: тело не стоит на точке, к которой идёт, и выбирает.
        let target = match stored {
            Some(point) if Some(point) != here => point,
            // Прибыл или ничего не сохранено: выбор. `None` обратно — «мне некуда ходить!!!»: ход кончается там, где тело стоит, сохранённая точка не трогается.
            _ => {
                let Some(drawn) = world.patrol_draw(body) else {
                    return false;
                };
                drawn
            }
        };

        let walked = world.patrol_walk(body, target);
        match self.nodes.get_mut(&body) {
            Some(Node::Fixed(node)) => {
                // Пустой маршрут стирает точку: оригинал пишет позицию тела в `+80/+84`, то есть «прибыл», и следующий проход выбирает снова.
                node.set_patrol_target(walked.then_some(target));
            }
            // У патруля тот же контракт той же пары `+80/+84`.
            Some(Node::Patrol(node)) => node.set_patrol_target(walked.then_some(target)),
            Some(Node::Assault(_))
            | Some(Node::Civilian(_))
            | Some(Node::Bot(_))
            | Some(Node::Bus(_))
            | Some(Node::Alarmist(_))
            | None => {}
        }
        walked
    }

    /// Один кадр `CivilianNode`: `sub_59A760`, вся одиннадцатисостоянная машина. Это ЗАМЕНЯЕТ «идти к сохранённой точке, на прибытии выбрать новую», которую порт давал гражданскому: нога патруля с другой выборкой.
    /// У узлов нет ничего общего: `PatrolEnemyNode` держит точку в поле и перемаршрутизирует каждый ход, `CivilianNode` спрашивает объект `CheckPoints`, повторяет до шести раз с новыми точками внутри ОДНОГО тика и имеет ещё восемь состояний кроме ходьбы.
    /// Тело объявлено доигравшим, только когда это говорит сам узел (`*a2 = 1`, его случай `1`), как у двух боевых классов; прежде каждый гражданский получал ровно одно действие за ход, чего ни один узел движка не делает.
    pub(super) fn civilian_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Civilian(CivilianNode::new()))
        {
            Node::Civilian(node) => node,
            // Тело уже несёт боевой лист: классифицировано врагом раньше в этот ход, и `sense` передумал. Оставлено, а не молча переклассифицировано.
            Node::Fixed(_)
            | Node::Assault(_)
            | Node::Patrol(_)
            | Node::Bot(_)
            | Node::Bus(_)
            | Node::Alarmist(_) => return None,
        };
        let mut bound = CivilianBody { world, body };
        // Слот активности: `AiSide::tick` выбирает только тело, чьё предыдущее действие кончилось, так что преамбула `+64` движка здесь ложна по построению.
        let ticked = node.tick(&mut bound, false, in_combat);
        let acted = node.last_act();
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        acted.map(|act| match act {
            CivilianAct::Walk => Act::Patrol { body },
            CivilianAct::Turn => Act::CivilianTurn { body },
            CivilianAct::Shoot(target) => Act::Fire { body, target },
            // Ствол в руки: мировой эффект уже случился в шве.
            CivilianAct::TakeWeapon => Act::TakeWeapon { body, taken: true },
        })
    }

    /// Гейт паники, которым каждый мирный узел открывает ход: `sub_5AD060` и затем `sub_5AD010`.
    ///
    /// Возвращает, ДЕРЖИТ ли гейт: `true` — узел в этот кадр не думает, ход принадлежит реакции паники тела. Для тела в `normal` свободен; это случай, который идёт сегодня ([`PanicPlayer`]: шов, который это изменил бы).
    /// `assign` — первый ли это кадр хода: движок зовёт `sub_5AD060` только тогда, а `sub_5AD010` на каждом кадре ожидания.
    ///
    /// На `assign` САМО СОСТОЯНИЕ перебрасывается здесь, через [`AiWorld::refresh_panic`]: это делает `sub_5AD060` (`sub_5AD200` оценивает собственный селектор тела, прежде чем припарковать в синглтоне). Второй путь порта, бросок паники на попадании, снят решением владельца:
    /// оригинал оценивает панику ТОЛЬКО в начале хода. Флаг принудительного шока (`+36`) переживает это: он живёт на селекторе и потребляется первой оценкой.
    pub(super) fn panic_gate(
        &mut self,
        body: usize,
        assign: bool,
        world: &mut dyn AiWorld,
    ) -> bool {
        if assign {
            let state = world.refresh_panic(body).unwrap_or(PanicState::Normal);
            self.panic_player.assign(body, state);
        }
        self.panic_player.busy(world.panic_reaction_playing(body))
    }

    /// Один кадр узла бота: `sub_59A520` / `sub_59AC10` / `sub_59AAE0`. Настроение берётся из снимка вызывающего, а не из свежего `sense`: между снимком и здесь его ничто не изменит, а `sense` гонит трассу видимости на тело.
    pub(super) fn bot_step(
        &mut self,
        body: usize,
        kind: BotKind,
        world: &mut dyn AiWorld,
    ) -> Option<Act> {
        let in_combat = world.in_combat();
        // `sub_598390`: `t_bot` узнаёт, где живёт, в момент сборки узла, и зона — диск вокруг этой клетки до конца уровня.
        let home = world.bot_home_cell(body);
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Bot(BotNode::new(kind)))
        {
            Node::Bot(node) => node,
            // Уже несёт другой класс: `sense` передумал про тело. Оставлено, а не молча переклассифицировано, как у `civilian_step`.
            _ => return None,
        };
        if let Some(home) = home {
            node.set_home(home);
        }
        let fresh = node.phase() == crate::logic::ai_bot::BotPhase::Fresh;
        let holds = self.panic_gate(body, fresh, world);
        let Some(Node::Bot(node)) = self.nodes.get_mut(&body) else {
            return None;
        };
        let mut bound = BotBody { world, body };
        let ticked = node.tick(&mut bound, false, in_combat, holds);
        let acted = node.last_act();
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        acted.map(|act| match act {
            // Тот же отчёт `MoveActivity`, что у ноги патруля и ходьбы гражданского; классы различает узел, а не акт.
            BotAct::Walk => Act::Patrol { body },
            BotAct::Repair => Act::Repair { body },
        })
    }

    /// Один кадр `BusNode`: `sub_59A660`.
    pub(super) fn bus_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Bus(BusNode::new()))
        {
            Node::Bus(node) => node,
            _ => return None,
        };
        // Гейта паники нет: `BusNode` — один из двух классов, никогда не зовущих `sub_5AD060`.
        let mut bound = BusBody { world, body };
        let ticked = node.tick(&mut bound, false, in_combat);
        let acted = node.last_act();
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        acted.map(|act| match act {
            BusAct::Drive | BusAct::Enter => Act::Patrol { body },
            BusAct::DropPassengers => Act::DropPassengers { body },
        })
    }

    /// Один кадр `AlarmistNode`: `sub_59C6C0`. Своего акта у узла нет; он производит принудительный `shock` собственного тела, а видимое следствие — [`Act::Frozen`]: что делает шокированное тело здесь и что делает `ShockBehaviour` в движке.
    pub(super) fn alarmist_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Alarmist(AlarmistNode::new()))
        {
            Node::Alarmist(node) => node,
            _ => return None,
        };
        // Передача отдаётся ИЗ узла, потому что синглтон, в который он пишет, принадлежит стороне; настроение читается после тика, ведь тик его и форсирует.
        let (ticked, assign) = {
            let mut bound = AlarmistBody {
                world: &mut *world,
                body,
            };
            node.tick(&mut bound, in_combat, false)
        };
        // ...и `sub_5AD060` идёт после байта принудительного шока намеренно: флаг, поставленный тиком выше, живёт на селекторе, и оценка `panic_gate` потребляет его первой (начальная ветка `sub_5834E0`).
        let holds = self.panic_gate(body, assign, world);
        if holds {
            // `sub_5AD010` ответила «ещё играет»: собственный гейт узла вернул бы 0.0 и удержал ход. Порт сегодня такой ответ дать не может.
            return None;
        }
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        Some(Act::Frozen { body })
    }

    /// `thinkPursuit`: «идем в заданную точку»: одна нога погони. Маршрут строится к клетке на узле (`+72/+76`), как нога патруля к своей точке: у движка обе — `sub_55C2E0` плюс `MoveActivity`. Пустой маршрут — собственный случай движка
    /// `*(this+72/76) = own position`: узел забывает клетку, следующий проход читает «прибыл» и сдаётся.
    pub(super) fn pursuit_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<usize> {
        let Some(Node::Assault(node)) = self.nodes.get(&body) else {
            return None;
        };
        let cell = node.remembered_enemy()?;
        if world.body_hex(body) == Some(cell) {
            return None;
        }
        let walked = world.patrol_walk(body, cell);
        if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
            if !walked {
                node.set_remembered_enemy(None);
            }
        }
        walked.then_some(cell)
    }

    /// Какой `*HexComparator` тело берёт для выбора клетки обстрела: отображение «класс узла → компаратор» (разведка hex-comparators §7, по vtable и графу вызовов). Обе листовые ветки сперва поворачиваются на цель и стреляют (`sub_59CEB0` и `sub_5A5B10` проверяют угол раньше всего);
    /// различается ХОДЬБА: `FixedEnemyNode` идёт к клетке, которую выбрал `FixedHexComparator`, ОДИН раз вначале хода, ДО поворота и огня (блок `*(this+12) == 1` в `sub_59CEB0`, «выбираем лучшую точку и идем в нее»); `AssaultEnemyNode` идёт на цель после неудачного выстрела (прерывание `1`, «подойдем поближе»).
    /// Фиксированный класс на цель сам не идёт вовсе: в `sub_59CEB0` ровно два вызова маршрутизации (`0x0059d353 call 0x55c2e0` и `0x0059d36a call 0x5b81b0`), оба внутри блока компаратора, а собственная ветка кода `1` (`0x0059d324`, из неё не достижима) не маршрутизирует; прямая ходьба на цель была выдумкой порта.
    ///
    /// | node class | `ai.txt` | comparator | its candidate set |
    /// |---|---|---|---|
    /// | `FixedEnemyNode` `0x695BA0` | `fixed` | **two, one per site** -- see below | the cached post disc, `sub_59C760` |
    /// | `FixedTechEnemyNode` `0x696E78` | `fixedtech` | **none at all** | — |
    /// | `PatrolEnemyNode` `0x6960B8` | `patrol` | [`HexComparatorKind::Patrol`] | `sub_59FD00`: a disc on the CURRENT cell, radius [`crate::logic::ai_node::walk_candidate_radius`] |
    /// | `PatrolTechEnemyNode` `0x69709C` | `patroltech` | [`HexComparatorKind::WalkingTech`] | `sub_5A9000` &co, the same disc |
    /// | `AssaultTechEnemyNode` `0x6974AC` | `assaulttech` | [`HexComparatorKind::WalkingTech`] | `sub_5A5730`, whose prologue repeats `sub_59FD00`'s byte for byte |
    ///
    /// `FixedTechEnemyNode` — измеренный минус, не пропуск: единственный вражеский класс без вызывающего редуктора `sub_5B48A0`; стационарная броня клетку обстрела не выбирает, потому что не ездит.
    ///
    /// # Стационарный лист выбирает клетку В ДВУХ местах ДВУМЯ компараторами
    ///
    /// | site | when | constructor | kind |
    /// |---|---|---|---|
    /// | `sub_59D950` `thinkBase` | the turn a target first appears -- `from_base` | `sub_5B30D0` / `sub_5B30F0` | [`LeafNode::comparator_kind`] |
    /// | `sub_59CEB0` `thinkAttack` | any later turn, its `*(this+12) == 1` block | `sub_5B30F0` **always** | [`HexComparatorKind::Fixed`] |
    ///
    /// Не различить их не теоретически: `fixed`, всегда оценивающий клетки как штурмовой, отправляет каждого стража в атаку вместо стрельбы, потому что место `thinkAttack` доказуемо строит `sub_5B30F0`. `thinkBase` достигает компаратора, только **когда тело не может стрелять оттуда, где стоит**:
    /// `if (sub_5B6130(enemy, me) != 0) { state = 2; phase = 2; return; }`, тело, которое уже может попасть, идёт прямо в `thinkAttack` без выбора клетки ([`Sensed::target_in_weapon_range`], там записано, насколько меньше он спрашивает, чем движок).
    ///
    /// # Ходячие классы спрашиваются БЕЗ гейта `sub_5B6130`
    ///
    /// Собственная машина `PatrolEnemyNode` прочитана целиком, и гейта в ней нет:
    ///
    /// * `sub_59FD00` (выбор клетки обстрела патруля, 969 байт) не зовёт `sub_5B6130` вовсе: заливка, бюджетный диск вокруг ТЕКУЩЕЙ клетки, оставить достижимые, редуктор `sub_5B31A0`, поставить ходьбу, если победитель не собственная клетка тела;
    /// * `sub_5A13D0` (`thinkPatrol`, состояние 0) зовёт её прямо на ходе обнаружения: после `|P|thinkPatrol: я увидел врага!` (`0x696124`) и рассылки `sub_596A40(..., 22.0)` пишет `*(this+40) = 1; *(this+12) = 2;` и проваливается в `sub_59FD00`;
    /// * `sub_5A00D0` (`thinkAttack`, состояние 1) зовёт её в блоке `*(this+12) == 1` под `|P|thinkAttack: выбираем лучшую точку и идем в нее` (`0x696318`), а блок фазы 1 заново открывается КАЖДЫЙ ход, так что перевыбор — привычка хода.
    ///
    /// Единственный вызывающий гейта во всём образе остаётся `sub_59D950`, `thinkBase` СТАЦИОНАРНОГО листа (`tools/recon_query.py callers sub_5B6130`), и фиксированная ветка ниже его сохраняет: фиксированный лист спрашивает `sub_5B6130` на ходе `from_base`, ходячие классы никогда.
    ///
    /// `Patrol` и `WalkingTech` подключены, `fixedtech` нет (измеренный минус: вызывающего редуктора `sub_5B48A0` в классе нет). Их ПРЕДИКАТЫ портированы и доказаны ([`HexComparator::patrol_prefers`], [`HexComparator::walking_tech_prefers`]) и висели недостижимыми, потому что их НАБОР КАНДИДАТОВ считали нерасшифровываемым; разведка (`recon-patrol-radius.md`) прочитала пролог `sub_59FD00` и `sub_5B56C0`
    /// по инструкциям и нашла **ни угловой арифметики, ни константы радиуса**: диск — [`crate::logic::ai_node::candidate_disc`] вокруг ТЕКУЩЕЙ клетки тела, а радиус — бюджет ходьбы после фиксированного резерва ([`crate::logic::ai_node::walk_candidate_radius`]).
    /// Этот резерв — вся регрессия, которую это несло: с наивным `MP / mp_per_hex` `specops` из `h_house` (строка `patrol`, стреляющая в игрока с 18.4 единиц) уходил на двадцать гексов ОТ цели, потому что вне дальности оружия предикат патруля предпочитает клетку ДАЛЬШЕ от цели.
    /// Движок вычитает полный разворот (`8` MP на данных), смену позы (`7`) и один выстрел ДО деления, что и держит патрулирующее тело в бою; закреплено регрессионным тестом `level::scene`.
    ///
    /// Два набора ветки `sub_59D950`: СОБСТВЕННОЕ зрение тела нашло врага → [`HexComparatorKind::Assault`]; иначе набор ГРУППЫ (`sub_5B4AC0`) → [`HexComparatorKind::Fixed`]. Ответ группы кормит настоящую цель ([`Sensed::group_spotted_enemy`]), так что `target` здесь `Some` по построению
    /// (`attack_chain` иначе возвращается раньше), и разделение ровно «я или группа».
    #[must_use]
    pub(super) fn comparator_for(sensed: &Sensed, from_base: bool) -> Option<HexComparatorKind> {
        // Два ходячих класса идут первыми: их решает ТЕЛО, а не то, какое из двух мест стационарного листа спрашивает; и у пути патруля нигде нет гейта дальности (три места вызова `sub_59FD00` выше).
        if sensed.patrols {
            // `patrol` → `sub_5B31A0`; `patroltech` → `sub_5B31C0`. Оба центрируют диск на текущей клетке тела (`sub_59FD00` у первого, `sub_5A9000` и др. у второго).
            return Some(if sensed.tech {
                HexComparatorKind::WalkingTech
            } else {
                HexComparatorKind::Patrol
            });
        }
        if sensed.tech {
            // `fixedtech`: вызывающего редуктора в классе нет.
            return None;
        }
        if !from_base {
            // Собственный блок `sub_59CEB0`: `sub_5B30F0`, без ветки и гейта.
            return Some(HexComparatorKind::Fixed);
        }
        if sensed.target_in_weapon_range {
            // `sub_5B6130` сказал да: клетка в этот ход не выбирается вовсе.
            return None;
        }
        // Два набора ветки `sub_59D950` (док метода).
        Some(LeafNode::comparator_kind(!sensed.group_spotted_enemy))
    }
}
