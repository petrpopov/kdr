//! Тактика: YOLO «приказы нескольким бойцам сразу» (`port.yolo.concurrent_orders`).
//!
//! {ВЫВ решение порта} У оригинала ввод игрока заперт, пока играет ЛЮБАЯ активность: `sub_569F30` читает `GameForm+0x10` и до `UsualInputManager` не пускает ничего ([`GameScene::player_input_locked`]). Порт уже держит ходьбы пер-тельно (скриптовые `|`-группы идут параллельно), поэтому функция открывает ровно две двери поверх идущих ходьб: выбрать другого бойца и приказать ему идти или стрелять. Всё остальное (дверь, разговор, лечение, взлом, бросок, посадка, стойка, перезарядка) по-прежнему ждёт конца всех активностей — проверка [`GameScene::player_input_locked`] у них не тронута.
//!
//! Правила:
//! * поверх чужой ходьбы приказ можно отдать, только если та ходьба — обычный приказ игрока бойцу отряда ([`GameScene::walk_admits_other_orders`]); скриптовая, толчок союзника, ход ИИ, подход к двери/собеседнику/машине, поворот, выстрел, бросок, первая фраза 1.8, очередь выстрелов реакции запирают ввод целиком, как раньше;
//! * сам идущий боец нового приказа не получает (как у оригинала, второй клик посреди ходьбы не доходит до менеджера);
//! * путь нового приказа обходит остаток чужих путей и их габарит ([`GameScene::reserve_concurrent_routes`]) — двое на одну клетку не встают и сквозь друг друга не идут;
//! * камера смотрит на последний приказ ([`GameScene::hand_camera_to_latest_order`]); групповой приказ (YOLO «группа отряда») — один приказ, камера за его ведущим;
//! * конец хода, нажатый посреди ходьб, ждёт, пока все остановятся ([`GameScene::press_end_turn`]); замеченный враг отменяет ожидание;
//! * у каждого ходока свой стоп по замеченному врагу (как и было: гейт пер-тельный); если посреди параллельных ходьб начался бой, каждая из них встаёт на ближайшей клетке ([`GameScene::concurrent_walk_halts_for_combat`]); ходоки группового приказа встают всей группой по её правилам.
//!
//! Выключено — каждая проверка отвечает ровно как [`GameScene::player_input_locked`], поведение оригинала не меняется.

use crate::level::scene::*;

impl GameScene {
    /// Включена ли функция (общий YOLO и своя галка).
    #[must_use]
    pub(in crate::level::scene) fn concurrent_orders_on(&self) -> bool {
        yolo_on(crate::core::config::YOLO_CONCURRENT_ORDERS_KEY)
    }

    /// Ходьба, поверх которой другому бойцу можно отдать приказ: обычный приказ игрока (слово несёт [`activity::DRV_PATH_SHOW`] и не несёт [`activity::DRV_FORCED_MOVER`]) бойцу отряда, без ожидающего подхода.
    #[must_use]
    pub(in crate::level::scene) fn walk_admits_other_orders(
        &self,
        active: &ActiveMovement,
    ) -> bool {
        active.mask & activity::DRV_PATH_SHOW != 0
            && active.mask & activity::DRV_FORCED_MOVER == 0
            && self
                .try_body(active.index)
                .is_some_and(|placement| placement.team == squad::PLAYER_TEAM)
    }

    /// Идёт ли такая ходьба у тела `body`.
    fn walks_admitting_orders(&self, body: usize) -> bool {
        self.movement
            .active
            .iter()
            .any(|active| active.index == body && self.walk_admits_other_orders(active))
    }

    /// Что запирает ввод ЦЕЛИКОМ и при включённой функции: всё из [`Self::activity_in_flight`], кроме ходьб, допускающих чужие приказы (и хвостов их слежения камерой).
    fn concurrent_blocker_in_flight(&self) -> bool {
        self.turn.active_rotation.is_some()
            || self.inflight.shot.is_some()
            || !self.inflight.throws.is_empty()
            || self.first_phrase_holds(None)
            || self.movement.reaction.is_some()
            || self.approaches.any_pending()
            || self
                .movement
                .active
                .iter()
                .any(|active| !self.walk_admits_other_orders(active))
            || self
                .rig
                .takes
                .iter()
                .any(|take| !self.walks_admitting_orders(take.owner()))
            || self
                .rig
                .damage_takes
                .iter()
                .any(|take| !self.walks_admitting_orders(take.owner()))
    }

    /// Общая часть двух ослабленных проверок: чей ход, защёлка разговора, дверь — как у [`Self::player_input_locked`]; активности — [`Self::concurrent_blocker_in_flight`].
    pub(in crate::level::scene) fn concurrent_gate_locked(&self) -> bool {
        self.concurrent_blocker_in_flight()
            || !self.player_side_has_the_turn()
            || self.world.talk_hold
            || self.door_use_in_flight()
    }

    /// Заперт ли ВЫБОР бойца (щелчок по телу на карте, цифры, `N`). Выключено — [`Self::player_input_locked`].
    #[must_use]
    pub(in crate::level::scene) fn selection_input_locked(&self) -> bool {
        if self.concurrent_orders_on() {
            self.concurrent_gate_locked()
        } else {
            self.player_input_locked()
        }
    }

    /// Заперт ли приказ ИДТИ или СТРЕЛЯТЬ выбранному бойцу. Включено — сверх [`Self::selection_input_locked`] заперт только сам занятый боец ([`Self::activity_of_body`]). Выключено — [`Self::player_input_locked`].
    #[must_use]
    pub(in crate::level::scene) fn move_or_shot_order_locked(&self) -> bool {
        if !self.concurrent_orders_on() {
            return self.player_input_locked();
        }
        self.concurrent_gate_locked()
            || self
                .world
                .selected
                .is_some_and(|body| self.activity_of_body(body))
    }

    /// Какую проверку спрашивает вид курсора и подсказки: ту же, что ждёт щелчок под этим курсором.
    #[must_use]
    pub(in crate::level::scene) fn cursor_input_locked(&self) -> bool {
        if !self.concurrent_orders_on() {
            return self.player_input_locked();
        }
        match self.cursor.manager {
            // YOLO «группа отряда»: ход при группе — групповой приказ, у него своя проверка.
            CursorManager::Move if !self.world.group.is_empty() => self.group_order_locked(),
            CursorManager::Select => self.selection_input_locked(),
            CursorManager::Move | CursorManager::Attack => self.move_or_shot_order_locked(),
            _ => self.player_input_locked(),
        }
    }

    /// Резервирование клеток для приказа идти бойцу `walker`: остаток пути каждой ДРУГОЙ ходьбы, допускающей чужие приказы, вместе с клеткой, где тело сейчас, и его габаритом, помечается занятым этим ходоком. Ходьбы тел `ignore` (члены группы, YOLO «группа отряда») не резервируются. Выключено — ничего.
    pub(in crate::level::scene) fn reserve_concurrent_routes(
        &self,
        walker: usize,
        ignore: &[usize],
        occupancy: &mut [Option<u32>],
    ) {
        if !self.concurrent_orders_on() {
            return;
        }
        let Some(grid) = self.world.sealed_grid.as_ref() else {
            return;
        };
        for active in &self.movement.active {
            if active.index == walker
                || ignore.contains(&active.index)
                || !self.walk_admits_other_orders(active)
            {
                continue;
            }
            let rings = self
                .try_body(active.index)
                .map_or(0, |placement| placement.footprint_rings);
            let Ok(owner) = u32::try_from(active.index) else {
                continue;
            };
            for hex in Self::concurrent_route_hexes(active) {
                let cells = match grid.coords(hex) {
                    Some((x, y)) if rings > 0 => hex::footprint(x, y, rings)
                        .into_iter()
                        .filter_map(|(cx, cy)| grid.index(cx, cy))
                        .collect(),
                    _ => vec![hex],
                };
                for cell in cells {
                    if let Some(slot) = occupancy.get_mut(cell) {
                        *slot = Some(owner);
                    }
                }
            }
        }
    }

    /// Клетка, где ходок сейчас, и все клетки пути впереди.
    fn concurrent_route_hexes(active: &ActiveMovement) -> Vec<usize> {
        let walked = usize::try_from(active.body.hexes_traveled()).unwrap_or(usize::MAX);
        let mut hexes: Vec<usize> = active.body.reached_hex().into_iter().collect();
        if let Some(rest) = active.body.path().get(walked..) {
            hexes.extend_from_slice(rest);
        }
        hexes
    }

    /// Лежит ли `hex` на пути чужой ходьбы, допускающей чужие приказы (для отмены хода: место, куда вернуть бойца, не должно быть на чужом пути). Ходьбы тел `ignore` не в счёт: их откатывают вместе (групповой приказ).
    #[must_use]
    pub(in crate::level::scene) fn concurrent_route_holds(
        &self,
        hex: usize,
        body: usize,
        ignore: &[usize],
    ) -> bool {
        self.concurrent_orders_on()
            && self.movement.active.iter().any(|active| {
                active.index != body
                    && !ignore.contains(&active.index)
                    && self.walk_admits_other_orders(active)
                    && Self::concurrent_route_hexes(active).contains(&hex)
            })
    }

    /// Хвост старта ходьбы `walker`: если рядом уже идут другие приказы игрока, все они (и новая) помечаются «параллельными» — им положен стоп при начале боя ([`Self::concurrent_walk_halts_for_combat`]).
    pub(in crate::level::scene) fn mark_concurrent_walks(&mut self, walker: usize) {
        if !self.concurrent_orders_on() {
            return;
        }
        let admitting: Vec<usize> = self
            .movement
            .active
            .iter()
            .filter(|active| self.walk_admits_other_orders(active))
            .map(|active| active.index)
            .collect();
        if admitting.len() < 2 || !admitting.contains(&walker) {
            return;
        }
        for active in &mut self.movement.active {
            if admitting.contains(&active.index) {
                active.concurrent = true;
            }
        }
    }

    /// Камера смотрит на последний приказ: новый объект слежения бойца отряда `owner` снимает объекты слежения ДРУГИХ идущих бойцов (ходьба при этом продолжается). Выключено или не ход игрока — ничего.
    pub(in crate::level::scene) fn hand_camera_to_latest_order(&mut self, owner: usize) {
        if !self.concurrent_orders_on() || !self.player_side_has_the_turn() {
            return;
        }
        if !self
            .try_body(owner)
            .is_some_and(|placement| placement.team == squad::PLAYER_TEAM)
        {
            return;
        }
        // YOLO «группа отряда»: ходоки одного группового приказа камеру друг у друга не отбирают — за ведущим её оставляет сам приказ ([`Self::order_group_to_hex`]).
        let group = &self.movement.group_walkers;
        let own_group = group.contains(&owner);
        let walking: Vec<usize> = self
            .movement
            .active
            .iter()
            .filter(|active| {
                active.index != owner
                    && self.walk_admits_other_orders(active)
                    && !(own_group && group.contains(&active.index))
            })
            .map(|active| active.index)
            .collect();
        if walking.is_empty() {
            return;
        }
        self.rig
            .takes
            .retain(|take| take.owner() == owner || !walking.contains(&take.owner()));
    }

    /// Гейт пер-гексового шага параллельной ходьбы в слоте `slot`: ходьба началась вне боя, а теперь бой — боец встаёт на клетке, в которую только что вошёл (тем же финишем, что обрыв замеченным врагом, без сообщения). `true` — ходьба снята.
    pub(in crate::level::scene) fn concurrent_walk_halts_for_combat(
        &mut self,
        slot: usize,
    ) -> bool {
        let Some(active) = self.movement.active.get(slot) else {
            return false;
        };
        // YOLO «группа отряда»: ходок группового приказа встаёт не сам по себе, а со всей группой и по её правилам (на клетку своего не встаёт, [`Self::halt_pending_group_mate`]).
        if self.movement.group_walkers.contains(&active.index) {
            if !active.started_in_combat
                && self.world.combat.current
                && !self.movement.group_halt
                && self.concurrent_orders_on()
            {
                eprintln!(
                    "kdrport level {}: combat began during a group walk -- the whole group halts \
                     (YOLO concurrent_orders + squad_group)",
                    self.level.name
                );
                self.turn.end_turn_deferred = false;
                self.movement.group_halt = true;
            }
            return false;
        }
        if !active.concurrent
            || active.started_in_combat
            || !self.world.combat.current
            || active.body.hexes_traveled() == active.gated_hexes
            || !self.concurrent_orders_on()
        {
            return false;
        }
        let active = self.movement.active.remove(slot);
        let walker = active.index;
        let hex = active
            .body
            .reached_hex()
            .unwrap_or_else(|| self.body(walker).hex);
        if active.run_accuracy {
            self.apply_run_accuracy_fall(walker, active.body.hexes_traveled());
        }
        eprintln!(
            "kdrport level {}: body #{walker}: combat began during a concurrent walk -- halting at hex \
             {hex} (YOLO concurrent_orders)",
            self.level.name
        );
        self.note_trace(
            "concurrent_combat_halt",
            Some(walker),
            None,
            format!("hex={hex}"),
        );
        self.turn.end_turn_deferred = false;
        self.halt_walk_at_hex(walker, hex, active.body.position(), active.body.facing());
        true
    }

    /// Конец хода (клавиша и кнопка панели). Включено и идут ходьбы — запоминается и сработает, когда все остановятся ([`Self::pump_deferred_end_turn`]). Иначе как раньше: только при свободном вводе.
    pub(in crate::level::scene) fn press_end_turn(&mut self) {
        // YOLO «приказы нескольким бойцам» и «группа отряда»: посреди ходьб конец хода откладывается. При включённых параллельных приказах `concurrent_gate_locked` равен `selection_input_locked` -- поведение той опции прежнее.
        let parallel = self.concurrent_orders_on() || self.group_walk_in_flight();
        if parallel && !self.concurrent_gate_locked() && self.activity_in_flight() {
            self.turn.end_turn_deferred = true;
            eprintln!(
                "kdrport level {}: end turn deferred until every walk stops (YOLO concurrent_orders / squad_group)",
                self.level.name
            );
            return;
        }
        if !self.player_input_locked() {
            self.request_end_turn();
        }
    }

    /// Кадр: отложенный конец хода срабатывает, когда все активности кончились. Ход ушёл сам — отложенное снимается.
    pub(in crate::level::scene) fn pump_deferred_end_turn(&mut self) {
        if !self.turn.end_turn_deferred {
            return;
        }
        if !self.player_side_has_the_turn() {
            self.turn.end_turn_deferred = false;
            return;
        }
        if self.activity_in_flight() || self.game_form_held_by_script() {
            return;
        }
        self.turn.end_turn_deferred = false;
        if !self.player_input_locked() {
            self.request_end_turn();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::core::config::{registered_default, Setting, YOLO_CONCURRENT_ORDERS_KEY};

    /// Ключ зарегистрирован выключенным: без правки `port.cfg` игра ведёт себя как оригинал.
    #[test]
    fn the_key_is_registered_off() {
        assert_eq!(
            registered_default(YOLO_CONCURRENT_ORDERS_KEY),
            Some(Setting::Int(0))
        );
    }

    /// Без общего выключателя YOLO своя галка не включает функцию.
    #[test]
    fn the_master_switch_gates_it() {
        crate::core::yolo::set_thread_override(Some(false));
        assert!(!crate::core::yolo::flag(YOLO_CONCURRENT_ORDERS_KEY));
        crate::core::yolo::set_thread_override(None);
    }
}
