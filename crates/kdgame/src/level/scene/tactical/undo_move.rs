//! Тактика: YOLO «отмена хода» (E4) -- вернуть бойца на место до приказа идти.
//!
//! {ВЫВ решение порта} У оригинала отмены хода нет: приказ идти необратим, очки списаны (`UpdateMPDrv`, `sub_518DF0`), клавиши мертвы, пока идёт активность. Функция живёт за галкой `port.yolo.undo_move` ([`crate::core::config::YOLO_UNDO_MOVE_KEY`]) и общим YOLO; при выключенной галке сюда не заходит ни один путь, а [`GameScene::order_player_move`] ничего не запоминает.
//!
//! # Что запоминается
//!
//! Перед каждым приказом игрока идти ([`GameScene::order_player_move`]; тем же входом идёт и довод недошедшего) снимок тела [`MoveUndo`]: гекс, мировое место, курс, очки действия, долг точности бега, запись таблицы недошедших ([`crate::logic::walkers`]) и «отпечаток необратимого» (см. ниже). Снимки лежат стопкой по телу ([`TurnState::move_undo`]), глубина — `tactical.undo_depth` ([`crate::core::tuning`]): Backspace снимает верхний.
//!
//! # Правила: когда отмена есть
//!
//! Отмена возможна и посреди ходьбы (ходьба обрывается, тело встаёт на место снимка), и после неё. Она ОТКАЗЫВАЕТ, и вся стопка тела сбрасывается, если после приказа случилось хоть одно из:
//!
//! 1. любое необратимое событие трассы ([`REVERSIBLE_TRACE_KINDS`] -- всё, что не из этого списка: выстрел, бросок, дверь, лифт, подбор, смерть, экран, `spawn`, замеченный враг `enemy_spotted`, смена хода) -- счётчик [`EventBus::irreversible_events`] ушёл от записанного;
//! 2. любая другая активность тела: поворот, стрельба, бросок, посадка ([`GameScene::note_activity_started`] запечатывает);
//! 3. сменился ход ([`TurnState::counter`]) или режим боя ([`World::combat`]);
//! 4. у бойца изменились здоровье (огонь, урон), стойка или шаг/бег;
//! 5. сценарий ведёт игру ([`GameScene::script_leads_the_game`]) -- проверяется и каждый кадр, ведь акт мог пройти между нажатиями;
//! 6. боец погиб или исчез;
//! 7. исходный гекс теперь занят другим телом (поставить не на что) -- этот отказ СТОПКУ не сбрасывает: освободят клетку, отмена снова пойдёт.
//!
//! Что откатывается: место, курс, очки действия, долг точности бега, запись недошедшего; стирается ожидающий заказ в [`TurnState::walker_orders`]. Что НЕ откатывается (потому и не должно случиться): всё из списка выше. Известное упрощение: разведка тумана, открытая ходьбой, остаётся открытой.
use crate::level::scene::*;

/// Снимок тела ДО приказа идти и отпечаток мира на момент после запуска ходьбы.
#[derive(Clone, Debug)]
pub(in crate::level::scene) struct MoveUndo {
    /// Номер тела.
    pub(in crate::level::scene) body: usize,
    /// Гекс до приказа.
    pub(in crate::level::scene) hex: usize,
    /// Мировое место до приказа.
    pub(in crate::level::scene) position: [f32; 3],
    /// Курс до приказа, градусы.
    pub(in crate::level::scene) facing_degrees: f32,
    /// Очки действия до приказа (`None` -- тело очков не ведёт).
    pub(in crate::level::scene) current_mp: Option<i32>,
    /// Долг точности бега до приказа ([`PopulationPlacement::run_accuracy_debt`]).
    pub(in crate::level::scene) run_accuracy_debt: i32,
    /// Запись таблицы недошедших до приказа.
    pub(in crate::level::scene) walker_target: Option<usize>,
    /// [`EventBus::irreversible_events`] сразу после запуска ходьбы.
    pub(in crate::level::scene) epoch: u64,
    /// [`TurnState::counter`] на момент приказа.
    pub(in crate::level::scene) turn: u32,
    /// Режим боя на момент приказа.
    pub(in crate::level::scene) combat: bool,
    /// Здоровье на момент приказа.
    pub(in crate::level::scene) health: Option<i32>,
    pub(in crate::level::scene) stance: movepoints::Stance,
    pub(in crate::level::scene) gait: movepoints::Gait,
    /// Номер группового приказа: снимки с одним номером откатываются вместе.
    pub(in crate::level::scene) group: Option<u32>,
    /// Порядок принятых приказов, независимый от границы необратимых событий.
    pub(in crate::level::scene) order: u64,
    /// Состав группового приказа (все тела со снимком этого номера): откат — всё или ничего, у каждого из них снимок приказа обязан быть верхним.
    pub(in crate::level::scene) group_bodies: Vec<usize>,
}

/// Почему отмена отказала (текст для ленты сообщений).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::level::scene) enum UndoRefusal {
    /// Стопка пуста.
    Nothing,
    /// После приказа случилось необратимое (пункты 1-6 правил).
    Sealed,
    /// Исходный гекс занят другим телом (пункт 7).
    OriginTaken,
    /// YOLO «группа отряда»: снимок группового приказа у кого-то из группы уже не верхний (после приказа он ходил отдельно) — откат всем сразу невозможен. Стопки не трогаются: отменив сначала одиночный ход, групповой снова откатывается весь. {ВЫВ решение порта}
    GroupSplit,
}

impl UndoRefusal {
    fn line(self) -> &'static str {
        match self {
            UndoRefusal::Nothing => "Нечего отменять.",
            UndoRefusal::Sealed => "Ход уже нельзя отменить: после него случилось необратимое.",
            UndoRefusal::OriginTaken => "Отменить ход нельзя: прежнее место занято.",
            UndoRefusal::GroupSplit => "Групповой ход уже нельзя отменить целиком.",
        }
    }
}

impl GameScene {
    /// Снимок тела для будущей отмены -- ДО [`Self::start_move_along`] (он стирает запись недошедшего и пишет живой баланс). `None`, если функция выключена или тела нет.
    pub(in crate::level::scene) fn snapshot_for_undo(&self, index: usize) -> Option<MoveUndo> {
        if !yolo_on(crate::core::config::YOLO_UNDO_MOVE_KEY) {
            return None;
        }
        let placement = self.try_body(index)?;
        Some(MoveUndo {
            body: index,
            hex: placement.hex,
            position: placement.position,
            facing_degrees: placement.facing_degrees,
            current_mp: placement.current_mp,
            run_accuracy_debt: placement.run_accuracy_debt,
            walker_target: self
                .turn
                .walkers
                .target_of(index)
                .or(self.turn.walker_before_bring),
            epoch: 0,
            turn: self.turn.counter,
            combat: self.world.combat.current,
            health: placement.health.map(|health| health.current),
            stance: placement.stance,
            gait: placement.gait,
            group: None,
            order: 0,
            group_bodies: Vec::new(),
        })
    }

    /// Сшить верхние снимки отмены тел `bodies` в один групповой приказ (YOLO «группа отряда»): отмена откатывает их одной записью.
    pub(in crate::level::scene) fn tag_group_undo(&mut self, bodies: &[usize]) {
        if bodies.len() < 2 || !yolo_on(crate::core::config::YOLO_UNDO_MOVE_KEY) {
            return;
        }
        self.turn.move_undo_group_seq += 1;
        let id = self.turn.move_undo_group_seq;
        for body in bodies {
            if let Some(top) = self
                .turn
                .move_undo
                .get_mut(body)
                .and_then(|stack| stack.last_mut())
            {
                top.group = Some(id);
                top.order = self.turn.move_undo_order_seq;
                top.group_bodies = bodies.to_vec();
            }
        }
    }

    /// Приказ принят и ходьба пошла: снимок встаёт в стопку, отпечаток необратимого берётся ТЕПЕРЬ (старт ходьбы сам пишет `walk_start` -- обратимое).
    pub(in crate::level::scene) fn push_move_undo(&mut self, mut snapshot: MoveUndo) {
        snapshot.epoch = self.bus.irreversible_events;
        self.turn.move_undo_order_seq += 1;
        snapshot.order = self.turn.move_undo_order_seq;
        let stack = self.turn.move_undo.entry(snapshot.body).or_default();
        let depth = crate::core::tuning::tuning().tactical.undo_depth;
        // `>=` и срез, а не `== → remove(0)`: глубину можно уменьшить на ходу (`tuning reload`).
        if stack.len() >= depth {
            stack.drain(..=stack.len() - depth);
        }
        stack.push(snapshot);
    }

    /// Запечатать все стопки отмены: что-то необратимое случилось вне трассы (другая активность, сценарий).
    pub(in crate::level::scene) fn seal_move_undo(&mut self) {
        self.bus.irreversible_events += 1;
    }

    /// Раз в кадр: сценарий ведёт игру -- отменять нечего ({ВЫВ} акт мог пройти целиком между двумя нажатиями клавиши).
    pub(in crate::level::scene) fn watch_move_undo_seals(&mut self) {
        if !self.turn.move_undo.is_empty() && self.script_leads_the_game() {
            self.seal_move_undo();
        }
    }

    /// Можно ли сейчас откатить снимок: `None` -- можно. `ignore` -- тела, которые откатываются вместе с ним (групповой приказ): их нынешние клетки и пути прежнее место не занимают, они с них уйдут.
    fn undo_refusal(&self, undo: &MoveUndo, ignore: &[usize]) -> Option<UndoRefusal> {
        let sealed = undo.epoch != self.bus.irreversible_events
            || undo.turn != self.turn.counter
            || undo.combat != self.world.combat.current
            || self.script_leads_the_game()
            || self.is_gone(undo.body);
        if sealed {
            return Some(UndoRefusal::Sealed);
        }
        let placement = self.try_body(undo.body)?;
        if placement.health.map(|health| health.current) != undo.health
            || placement.stance != undo.stance
            || placement.gait != undo.gait
        {
            return Some(UndoRefusal::Sealed);
        }
        let taken = self
            .occupancy_by_hex()
            .get(undo.hex)
            .copied()
            .flatten()
            .is_some_and(|occupant| {
                occupant as usize != undo.body && !ignore.contains(&(occupant as usize))
            });
        // YOLO «приказы нескольким бойцам»: место на пути другого идущего бойца тоже занято.
        let taken = taken || self.concurrent_route_holds(undo.hex, undo.body, ignore);
        taken.then_some(UndoRefusal::OriginTaken)
    }

    /// Клавиша «Отменить ход»: верхний снимок выбранного бойца; при выделенной группе (YOLO «группа отряда») -- самый свежий снимок её членов. Снимок группового приказа ([`MoveUndo::group`]) откатывается вместе со всеми снимками того же приказа: либо все, либо никто. `true` -- откат сделан.
    pub(in crate::level::scene) fn undo_last_move(&mut self) -> bool {
        if !yolo_on(crate::core::config::YOLO_UNDO_MOVE_KEY) {
            return false;
        }
        // Клавиша мира: ей достаточно «ход игрока» (идущая ходьба форму запирает для приказов, но не для отмены).
        if !self.player_side_has_the_turn() {
            return false;
        }
        let body = match self.world.selected {
            Some(body) => body,
            // При группе — последний принятый приказ, включая более свежий одиночный.
            None => match self
                .world
                .group
                .iter()
                .copied()
                .filter_map(|body| {
                    let top = self.turn.move_undo.get(&body)?.last()?;
                    Some((body, top.order))
                })
                .max_by_key(|&(_, key)| key)
            {
                Some((body, _)) => body,
                None => return false,
            },
        };
        let Some(undo) = self
            .turn
            .move_undo
            .get(&body)
            .and_then(|stack| stack.last())
            .cloned()
        else {
            self.post_message(UndoRefusal::Nothing.line());
            return false;
        };
        // Групповой снимок: у каждого тела состава приказа верхний снимок — этого приказа, иначе отказ без движения (всё или ничего).
        let batch: Vec<MoveUndo> = match undo.group {
            Some(id) => {
                let tops: Option<Vec<MoveUndo>> = undo
                    .group_bodies
                    .iter()
                    .map(|body| {
                        self.turn
                            .move_undo
                            .get(body)
                            .and_then(|stack| stack.last())
                            .filter(|top| top.group == Some(id))
                            .cloned()
                    })
                    .collect();
                let Some(tops) = tops else {
                    self.post_message(UndoRefusal::GroupSplit.line());
                    return false;
                };
                tops
            }
            None => vec![undo],
        };
        let bodies: Vec<usize> = batch.iter().map(|undo| undo.body).collect();
        for undo in &batch {
            if let Some(refusal) = self.undo_refusal(undo, &bodies) {
                if refusal == UndoRefusal::Sealed {
                    for body in &bodies {
                        self.turn.move_undo.remove(body);
                    }
                }
                self.post_message(refusal.line());
                return false;
            }
        }
        if let [undo] = batch.as_slice() {
            let name = self.apply_undo(undo.clone());
            self.post_message(format!(
                "Ход отменён: {name} вернулся на место, очки действия возвращены."
            ));
            return true;
        }
        for undo in batch {
            self.apply_undo(undo);
        }
        // Пути считаются по занятости: первые откаченные считали свои при чужих ещё не вернувшихся телах.
        for &body in &bodies {
            self.refresh_movement_of(body);
        }
        self.post_message(format!(
            "Ход отменён: {} бойцов вернулись на места, очки действия возвращены.",
            bodies.len()
        ));
        true
    }
    /// Откатить проверенный снимок `undo`: снять его с верха стопки, оборвать ходьбу, вернуть место, курс, очки, долг точности и запись недошедшего. Возвращает имя бойца для строки ленты.
    fn apply_undo(&mut self, undo: MoveUndo) -> String {
        let body = undo.body;
        if let Some(stack) = self.turn.move_undo.get_mut(&body) {
            stack.pop();
        }
        // Идущая ходьба снимается (слот пер-тельный), ожидающий заказ «длиннее запаса» -- тоже: заказа больше нет.
        if let Some(slot) = self
            .movement
            .active
            .iter()
            .position(|active| active.index == body)
        {
            self.movement.active.remove(slot);
        }
        self.turn.walker_orders.remove(&body);
        // Тот же финиш, что у оборванной ходьбы: стоп-кадр, место, курс, слои, режим боя, отложенные подходы (дверь, торговля к цели снимаются без действия).
        self.halt_walk_at_hex(
            body,
            undo.hex,
            Vec3::from_array(undo.position),
            undo.facing_degrees.to_radians(),
        );
        if let Some(placement) = self.try_body_mut(body) {
            placement.current_mp = undo.current_mp;
            placement.run_accuracy_debt = undo.run_accuracy_debt;
        }
        // Запись недошедшего: подход мог занести новую -- возвращается ровно прежнее состояние.
        self.turn.walkers.erase(body);
        if let Some(target) = undo.walker_target {
            self.turn.walkers.add(body, target);
        }
        self.refresh_movement_of(body);
        self.refresh_walker_sight(body);
        self.overlay.invalidate();
        self.cursor.pick_dirty = true;
        eprintln!(
            "kdrport level {}: move of body #{body} UNDONE -> hex {} (mp {:?})",
            self.level.name, undo.hex, undo.current_mp
        );
        self.try_body(body)
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Боец".to_owned())
    }
}
