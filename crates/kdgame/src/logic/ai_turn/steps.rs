//! Шаги узлов стороны ИИ: служба, патруль, гражданский, бот, шина, паникёр, погоня, выбор клетки.

use super::*;

impl AiSide {
    /// F1.3 (G1): `sub_5969D0` — обслуживание детей, выполняемое КАЖДЫЙ кадр, даже когда
    /// ход уже доигран. Две половины тела:
    ///
    /// * **reep** — ребёнок, отвечающий слотом 7 «остановлен и ничего не играет»
    ///   ([`Node::is_stopped`]), снимается с дерева: из [`Self::nodes`] и из [`Self::order`],
    ///   с фиксапом курсора (индекс < курсора — курсор влево; == курсора — курсор остаётся на
    ///   индексе, теперь указывая на следующего). Тела, покинувшие сторону (`side_bodies`
    ///   их больше не называет), снимаются целиком — прежняя пара «`spent.retain` +
    ///   `node.stop()`» заменена этим; их активность играть уже не может, владелец мёртв.
    ///   ⚠️ Прежняя остановка «на месте» (state 6 с сохранением узла) ушла: reep движка
    ///   удаляет ребёнка, а узел привязан к сущности, которой больше нет — новый жилец
    ///   номера получает свежий лист (тот же ответ, что [`Self::forget_body`]).
    /// * **доставка прерываний ходьбы** — KDR-113, для КАЖДОГО тела (прежде — в цикле
    ///   тика, до проверки «отходил»): sighting снимает «отходил» и возвращает ход; курсор,
    ///   уже прошедший тело, возвращается к нему — у движка ходящее тело и не перестаёт
    ///   быть курсорным.
    /// * **tick(NULL)** — каждый ребёнок, кроме курсорного, получает
    ///   [`Node::tick_null`] (`sub_5B8750(this, NULL)`): сброс фазы диспетчера без запуска
    ///   автомата.
    pub(super) fn service(&mut self, world: &mut dyn AiWorld, bodies: &[usize]) {
        // Список детей пополняется первым появлением тела в `side_bodies` — порядок
        // ВСТАВКИ (≙ спавна), не порядок номеров.
        for &body in bodies {
            if !self.order.contains(&body) {
                self.order.push(body);
            }
        }
        // reep: покинувшие сторону — целиком; остановленные и без активности — тоже
        // (слот 7 = «остановлен и ничего не играет»).
        let mut reap: Vec<usize> = self
            .nodes
            .iter()
            .filter(|(&body, node)| !bodies.contains(&body) || node.is_stopped(false))
            .map(|(&body, _)| body)
            .collect();
        for &body in &self.order {
            if !bodies.contains(&body) && !reap.contains(&body) && !self.nodes.contains_key(&body) {
                // Тело без узла (ещё не тикалось), покинувшее сторону, — просто из списка.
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
        // F2.1: приём событий «кончились мувпоинты» для КАЖДОГО тела — движение могло
        // доиграть на последнем очке, пока его владелец ждал завершения курсора. Доставка
        // в машину — курсорному телу в кадре (см. tick).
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
                        // Ход вернули телу, курсор уже ушедшему дальше, — как у движка,
                        // где ходящее тело не перестаёт быть курсорным. Сознательное
                        // исключение из «курсор не откатывается»: откат — не регулярный
                        // выбор, а движковый ретейк (код 5).
                        self.cursor = index;
                    }
                }
            }
        }
        // tick(NULL) некурсорных — сброс фазы диспетчера (`sub_5B8750(this, NULL)`).
        for (index, &body) in self.order.iter().enumerate() {
            if index != self.cursor {
                if let Some(node) = self.nodes.get_mut(&body) {
                    node.tick_null();
                }
            }
        }
    }

    /// M9: one pass of `thinkPatrol`'s patrol half (`sub_5A13D0`'s tail, read in full).
    ///
    /// The engine's order, which this follows literally:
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
    /// The point lives in the node across turns, which is the difference that matters: before M9
    /// this port drew a fresh random point EVERY turn, so bodies wandered the map at random instead
    /// of walking to one place and then choosing again.
    ///
    /// Returns whether a walk was actually queued.
    pub(super) fn patrol_step(&mut self, body: usize, world: &mut dyn AiWorld) -> bool {
        // Only patrolling bodies reach here, and none of them is ever an `assault` row, so the
        // fixed leaf is the right default -- see the `patrols` guard in `tick`.
        let stored = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Fixed(LeafNode::new()))
        {
            Node::Fixed(node) => node.patrol_target(),
            // У `PatrolEnemyNode` та же пара `+80/+84` — и она же его
            // точка сбора/погони; ходячую ногу оба класса делят здесь.
            Node::Patrol(node) => node.patrol_target(),
            Node::Assault(_)
            | Node::Civilian(_)
            | Node::Bot(_)
            | Node::Bus(_)
            | Node::Alarmist(_) => None,
        };
        let here = world.body_hex(body);

        // `None` covers both the constructor's zeroed point and the reset below; either way the
        // body is not standing on a point it is walking to, so it draws.
        let target = match stored {
            Some(point) if Some(point) != here => point,
            // Arrived, or nothing stored yet: draw. `None` back is "мне некуда ходить!!!" -- the
            // turn ends where the body stands, and the stored point is left alone.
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
                // An empty route clears the point: the original writes the body's own position
                // into `+80/+84`, which is exactly "arrived", so the next pass draws again.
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

    /// M12 (P1-12): one frame of a `CivilianNode` -- `sub_59A760`, the whole eleven-state machine.
    ///
    /// This REPLACES the "walk to a stored point, draw a new one on arrival" stand-in the port
    /// used to give a civilian, which was the patrol leg with a different draw bolted on. The two
    /// nodes have nothing in common: `PatrolEnemyNode` keeps its point in a field and re-routes to
    /// it every turn, `CivilianNode` asks a `CheckPoints` object, retries up to six times with
    /// fresh points inside ONE tick, and has eight other states besides the walking one.
    ///
    /// The body is declared played out only when the node itself says so (`*a2 = 1`, its case
    /// `1`), the same as for the two combat classes. Before this every civilian got exactly one
    /// action per turn whatever it had left, which no node of the engine does.
    pub(super) fn civilian_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Civilian(CivilianNode::new()))
        {
            Node::Civilian(node) => node,
            // The body already carries a combat leaf -- it was classified as an enemy earlier this
            // turn and `sense` has changed its mind. Left alone rather than silently re-classed.
            Node::Fixed(_)
            | Node::Assault(_)
            | Node::Patrol(_)
            | Node::Bot(_)
            | Node::Bus(_)
            | Node::Alarmist(_) => return None,
        };
        let mut bound = CivilianBody { world, body };
        // The activity slot: `AiSide::tick` only ever picks a body whose previous action has
        // finished, so the engine's `+64` preamble is already false by construction here.
        let ticked = node.tick(&mut bound, false, in_combat);
        let acted = node.last_act();
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        acted.map(|act| match act {
            CivilianAct::Walk => Act::Patrol { body },
            CivilianAct::Turn => Act::CivilianTurn { body },
            CivilianAct::Shoot(target) => Act::Fire { body, target },
            // Ствол в руки — мировой эффект уже случился в шве.
            CivilianAct::TakeWeapon => Act::TakeWeapon { body, taken: true },
        })
    }

    /// M12 (P1-14): the panic gate every peaceful node opens its turn with -- `sub_5AD060`
    /// followed by `sub_5AD010`.
    ///
    /// Returns whether the gate HOLDS: `true` and the node must not think this frame, because the
    /// body's panic reaction owns the turn. For a body in `normal` it is free, which is the case
    /// that runs in this port today -- see [`PanicPlayer`] for the seam that would change that.
    ///
    /// `assign` says whether this frame is the turn's first one; the engine only calls
    /// `sub_5AD060` then, and calls `sub_5AD010` on every frame of the wait.
    ///
    /// On `assign` the STATE ITSELF is re-rolled here, through
    /// [`AiWorld::refresh_panic`] -- that is what `sub_5AD060` does (`sub_5AD200` evaluates the
    /// body's own selector before parking it in the singleton). The port's former second door --
    /// rolling panic on a hit, «Блок F-b» -- is gone by the owner's decision of 2026-09-09:
    /// the original evaluates panic ONLY at the turn's start. The forced-shock flag (`+36`)
    /// survives the move: it lives on the selector and is consumed by the first evaluation.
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

    /// M12 (P1-14): one frame of a bot node -- `sub_59A520` / `sub_59AC10` / `sub_59AAE0`.
    ///
    /// The mood comes from the caller's snapshot rather than a fresh `sense`: nothing between the
    /// snapshot and here can change it, and `sense` runs a vision trace per body.
    pub(super) fn bot_step(
        &mut self,
        body: usize,
        kind: BotKind,
        world: &mut dyn AiWorld,
    ) -> Option<Act> {
        let in_combat = world.in_combat();
        // `sub_598390`: a `t_bot` learns where it lives the moment its node is built, and the zone
        // is a disc around that cell for the rest of the level.
        let home = world.bot_home_cell(body);
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Bot(BotNode::new(kind)))
        {
            Node::Bot(node) => node,
            // Already carrying another class: `sense` has changed its mind about this body. Left
            // alone rather than silently re-classed, exactly as `civilian_step` does.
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
            // The same `MoveActivity` report a patrol leg and a civilian walk make; the classes are
            // told apart by the node, not by the act.
            BotAct::Walk => Act::Patrol { body },
            BotAct::Repair => Act::Repair { body },
        })
    }

    /// M12 (P1-14): one frame of a `BusNode` -- `sub_59A660`.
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
        // No panic gate: `BusNode` is one of the two classes that never calls `sub_5AD060`.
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

    /// M12 (P1-14): one frame of an `AlarmistNode` -- `sub_59C6C0`.
    ///
    /// The node has no act of its own; what it produces is a forced `shock` on its own body, and
    /// the visible consequence is [`Act::Frozen`] -- which is what a shocked body does here, and
    /// what `ShockBehaviour` does in the engine.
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
        // The hand-over is reported OUT of the node, because the singleton it writes to belongs to
        // the side; the mood is read after the tick, since the tick is what forces it.
        let (ticked, assign) = {
            let mut bound = AlarmistBody {
                world: &mut *world,
                body,
            };
            node.tick(&mut bound, in_combat, false)
        };
        // ...and `sub_5AD060` runs after the forced-shock byte, on purpose: the flag the tick
        // above set lives on the selector, and `panic_gate`'s evaluation consumes it first
        // (`sub_5834E0`'s opening branch).
        let holds = self.panic_gate(body, assign, world);
        if holds {
            // `sub_5AD010` answered "still playing": the node's own gate would have returned 0.0
            // and held the turn. Nothing in this port can produce that answer today.
            return None;
        }
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        Some(Act::Frozen { body })
    }

    /// M11: `thinkPursuit`'s "идем в заданную точку" -- one leg of a chase.
    ///
    /// The route is built to the cell stored on the node (`+72/+76`), the same way a patrol leg
    /// routes to its stored point, because in the engine both are `sub_55C2E0` plus a
    /// `MoveActivity`. An empty route is the engine's own `*(this+72/76) = own position` case: the
    /// node forgets the cell so the next pass reads "arrived" and gives up.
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

    /// The attack chain, which is NOT the same for the two leaf classes.
    ///
    /// Both start by turning onto the target and then shooting -- `sub_59CEB0` and `sub_5A5B10`
    /// both test the angle before anything else. What differs is the WALK, and M12 made the
    /// difference the engine's rather than this port's:
    ///
    /// | class | walk | engine |
    /// |---|---|---|
    /// | `FixedEnemyNode` | to the cell `FixedHexComparator` picked, ONCE at the top of the turn, BEFORE turning or firing | `sub_59CEB0`'s `*(this+12) == 1` block -- "выбираем лучшую точку и идем в нее" |
    /// | `AssaultEnemyNode` | at the target, after failing to fire | interrupt code `1` -- "подойдем поближе" |
    ///
    /// ⚠️ **The fixed class no longer approaches at all**, and that is a removal, not an omission:
    /// `sub_59CEB0` has exactly two routing calls (`0x0059d353 call 0x55c2e0` and its
    /// `0x0059d36a call 0x5b81b0`), both inside the comparator block, and its own code-`1` branch
    /// (`0x0059d324` is not reached from it) never routes. The straight-at-the-target walk this
    /// port used to give it was invented.
    /// M12 (P1-11): which `*HexComparator` this body picks its firing cell with -- the node -> class
    /// map of `docs/audit/recon-hex-comparators.md` §7, read off the vtables and the call graph.
    ///
    /// | node class | `ai.txt` | comparator | its candidate set |
    /// |---|---|---|---|
    /// | `FixedEnemyNode` `0x695BA0` | `fixed` | **two, one per site** -- see below | the cached post disc, `sub_59C760` |
    /// | `FixedTechEnemyNode` `0x696E78` | `fixedtech` | **none at all** | — |
    /// | `PatrolEnemyNode` `0x6960B8` | `patrol` | [`HexComparatorKind::Patrol`] | `sub_59FD00`: a disc on the CURRENT cell, radius [`crate::logic::ai_node::walk_candidate_radius`] |
    /// | `PatrolTechEnemyNode` `0x69709C` | `patroltech` | [`HexComparatorKind::WalkingTech`] | `sub_5A9000` &co, the same disc |
    /// | `AssaultTechEnemyNode` `0x6974AC` | `assaulttech` | [`HexComparatorKind::WalkingTech`] | `sub_5A5730`, whose prologue repeats `sub_59FD00`'s byte for byte |
    ///
    /// **`FixedTechEnemyNode` is a measured negative, not an omission**: it is the one enemy class
    /// with NO caller of the reducer `sub_5B48A0` anywhere in it. Stationary armour does not choose
    /// a firing cell, because it does not drive.
    ///
    /// # The stationary leaf chooses a cell in TWO places, with TWO comparators
    ///
    /// | site | when | constructor | kind |
    /// |---|---|---|---|
    /// | `sub_59D950` `thinkBase` | the turn a target first appears -- `from_base` | `sub_5B30D0` / `sub_5B30F0` | [`LeafNode::comparator_kind`] |
    /// | `sub_59CEB0` `thinkAttack` | any later turn, its `*(this+12) == 1` block | `sub_5B30F0` **always** | [`HexComparatorKind::Fixed`] |
    ///
    /// Missing that split is not theoretical: letting a `fixed` body always rate cells like an
    /// assault one sends every guard charging instead of shooting, because `thinkAttack`'s site
    /// provably builds `sub_5B30F0`.
    ///
    /// `thinkBase` also only reaches its comparator **when the body cannot engage from where it
    /// stands** -- `if (sub_5B6130(enemy, me) != 0) { state = 2; phase = 2; return; }`, a body that
    /// can already hit goes straight to `thinkAttack` without picking any cell. That is
    /// [`Sensed::target_in_weapon_range`] here, whose own doc records how much less it asks than
    /// the engine does.
    ///
    /// # the walking classes are asked WITHOUT the `sub_5B6130` gate
    ///
    /// Until this task the patrol branch answered `None` for a body that could already shoot --
    /// the gate applied "because this port runs ONE leaf machine". `PatrolEnemyNode`'s own machine
    /// has since been read whole, and the gate is not in it:
    ///
    /// * `sub_59FD00` (the patrol pick-a-firing-cell, read whole, 969 bytes) contains no call of
    ///   `sub_5B6130` at all -- flood, budget disc around the CURRENT cell, keep reachable,
    ///   reduce with `sub_5B31A0`, queue the walk if the winner is not the body's own cell;
    /// * `sub_5A13D0` (`thinkPatrol`, state 0) calls it directly on the spotting turn: after
    ///   `|P|thinkPatrol: я увидел врага!` (`0x696124`) and the `sub_596A40(..., 22.0)` broadcast
    ///   it writes `*(this+40) = 1; *(this+12) = 2;` and falls into `sub_59FD00`;
    /// * `sub_5A00D0` (`thinkAttack`, state 1) calls it in the `*(this+12) == 1` block under
    ///   `|P|thinkAttack: выбираем лучшую точку и идем в нее` (`0x696318`) -- and the phase-1
    ///   block re-opens EVERY turn, so the re-pick is a per-turn habit, not a one-off.
    ///
    /// The gate's only caller in the whole image remains `sub_59D950`, the STATIONARY leaf's
    /// `thinkBase` (`tools/recon_query.py callers sub_5B6130`), and the fixed branch below keeps
    /// it. So the split the port used to fear -- "a different pipeline for a different class" --
    /// is real, and it is exactly the one expressed here: the fixed leaf asks `sub_5B6130` on its
    /// `from_base` turn, the walking classes never ask it.
    ///
    /// # P1-17: `Patrol` and `WalkingTech` are wired, and `fixedtech` still is not
    ///
    /// Their PREDICATES were ported and disassembler-proved at P1-11
    /// ([`HexComparator::patrol_prefers`], [`HexComparator::walking_tech_prefers`]) and then sat
    /// unreachable, because their CANDIDATE SET was believed undecodable. It is not:
    /// `docs/audit/recon-patrol-radius.md` read `sub_59FD00`'s prologue and `sub_5B56C0` in
    /// instructions and found **no angular arithmetic and no radius constant at all** -- the disc is
    /// [`crate::logic::ai_node::candidate_disc`] around the body's CURRENT cell, and its radius is
    /// the walking budget left after a fixed reserve
    /// ([`crate::logic::ai_node::walk_candidate_radius`]).
    ///
    /// **That reserve is the whole of the regression this used to carry.** With the naive
    /// `MP / mp_per_hex`, `h_house`'s `specops` (a `patrol` row that shoots the player from 18.4
    /// units) walked twenty hexes AWAY, because out of weapon range the patrol predicate prefers the
    /// cell FARTHEST from the target. The engine subtracts a full sweep (`8` MP on shipped data), a
    /// pose change (`7`) and one shot BEFORE dividing, which is what keeps a patrolling body in the
    /// fight. Pinned by `level::scene`'s own regression test, not by inspection.
    ///
    /// `fixedtech` (`!patrols && tech`) stays `None`, and that is a MEASURED negative rather than a
    /// gap: `FixedTechEnemyNode` is the one enemy class with no caller of the reducer `sub_5B48A0`
    /// anywhere in it. Stationary armour does not drive.
    ///
    /// The two sets of `sub_59D950`'s own branch: the body's OWN vision found the enemy ->
    /// [`HexComparatorKind::Assault`]; otherwise the GROUP's set (`sub_5B4AC0`) did ->
    /// [`HexComparatorKind::Fixed`]. KDR-7 (N3) wired the second: the group's answer now feeds a
    /// real target ([`Sensed::group_spotted_enemy`]), so `target` is `Some` here by construction
    /// (`attack_chain` returns early otherwise) and the split is exactly "me or the group".
    #[must_use]
    pub(super) fn comparator_for(sensed: &Sensed, from_base: bool) -> Option<HexComparatorKind> {
        // The two walking classes come first because they are decided by the BODY, not by
        // which of the stationary leaf's two sites is asking -- and because the engine's patrol
        // path has no in-range gate anywhere on it (the three `sub_59FD00` call sites above).
        if sensed.patrols {
            // `patrol` -> `sub_5B31A0`; `patroltech` -> `sub_5B31C0`. Both centre their disc on the
            // body's current cell (`sub_59FD00` for the first, `sub_5A9000` &co for the second).
            return Some(if sensed.tech {
                HexComparatorKind::WalkingTech
            } else {
                HexComparatorKind::Patrol
            });
        }
        if sensed.tech {
            // `fixedtech` -- no reducer call site anywhere in the class.
            return None;
        }
        if !from_base {
            // `sub_59CEB0`'s own block: `sub_5B30F0`, with no branch and no gate.
            return Some(HexComparatorKind::Fixed);
        }
        if sensed.target_in_weapon_range {
            // `sub_5B6130` said yes -- no cell is chosen at all this turn.
            return None;
        }
        // (N3): the two sets of `sub_59D950`'s branch, see this method's doc.
        Some(LeafNode::comparator_kind(!sensed.group_spotted_enemy))
    }
}
