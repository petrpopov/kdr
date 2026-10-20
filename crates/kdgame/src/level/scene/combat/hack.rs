//! Бой: режим взлома.

use crate::level::scene::*;

impl GameScene {
    /// `sub_56B700` — переключатель липкого режима взлома (`GameForm+40` бит 2). Зовут его кнопка HUD (`sub_56DEE0`, команда `2`), `Esc` (`sub_56A420`, только снять) и клик взлома; клавиша `H` бит НЕ трогает — она удерживаемая половина того же предиката `hack()` (`byte_70DCAB`, [`cursor_manager::adviser`]).
    pub fn toggle_hack_mode(&mut self) {
        self.world.hack_mode = hack::toggle_hack_mode(self.world.hack_mode);
        eprintln!(
            "kdrport level {}: hack mode {} (GameForm+40 bit 2, sub_56B700)",
            self.level.name,
            if self.world.hack_mode { "ARMED" } else { "off" }
        );
    }

    /// `HackCursorMgr::onClick` (`sub_568FB0`) — левый клик при взведённом режиме взлома:
    ///
    /// ```text
    /// if (selected && (gf+40 & 4) && ...) sub_56B700(gf);   // the mode bit goes DOWN first
    /// mgr = sub_569820();                                   // the EntityHackManager SINGLETON
    /// sub_56BA40(mgr, actor, target, chance);               // the chance computed at HOVER time
    /// sub_56AE20(sub_569820());                             // GameForm::runManager
    /// ```
    ///
    /// У порта нет менеджера и очереди активностей: цепочка — один вызов, гейты и шанс
    /// ([`Self::hack_body`]) считаются на клике, а не на наведении (число то же, но игрок не видит
    /// шанс до решения). ОТСТУПЛЕНИЕ: подсказка курсора (`sub_562040`, тип 6, «имя / шанс% / цена /
    /// —») требует движка виджетов.
    pub(in crate::level::scene) fn hack_at_cursor(&mut self) -> bool {
        // `HackCursorMgr` достигается только через ветку ввода, которую `sub_569F30` пропускает, пока играет активность ([`Self::player_input_locked`]).
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        // `sub_568FB0` опускает бит режима на клике, первым делом и независимо от того, что клик нашёл: одно нажатие — одна попытка.
        self.world.hack_mode = false;
        let target = match self.cursor.pick {
            Some(Pick::Body { id, .. }) => Some(id as usize),
            _ => None,
        };
        self.hack_body(target)
    }

    /// Запись таблицы `dword_70FFD0` для одной цели: волна проходимости от `actor_hex` и то, что она записала о `target` ([`crate::logic::path::Blocker`]); ≙ `sub_55C270(actor, 0, 0, 3)` + `sub_55CAA0(target)`. Волна считается заново на каждый вопрос, как у оригинала (`sub_55A080` сбрасывает всю таблицу в `-1` перед каждым заходом), кешировать здесь нечего.
    #[must_use]
    pub(in crate::level::scene) fn blocker_toward(
        &self,
        actor_hex: usize,
        target: usize,
    ) -> Option<crate::logic::path::Blocker> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
        field.blocker(u32::try_from(target).ok()?).copied()
    }

    /// Слот 1 `EntityHackManager` (`sub_5683A0`): построить ходьбу к цели и отложить сам взлом до прибытия. `{ДИЗ 0x5683A0}`: `sub_55CAA0(target)` → `sub_55C2E0(actor, v3[1], v3[2], &out)` → `sub_5AD870(actor, &out, 0x8FBB)`: идти надо в клетку, ЗАПИСАННУЮ волной рядом с целью ([`crate::logic::path::Blocker::from`]), а маска маршрута та же `0x8FBB`, что у обычного приказа идти и подхода к собеседнику ([`Self::start_use_approach`]). Отвечает `true` в любом случае, кроме отказа мувера: щелчок съеден, дальше решает прибытие.
    pub(in crate::level::scene) fn start_hack_approach(
        &mut self,
        actor: usize,
        target: usize,
        actor_hex: usize,
        blocker: Option<crate::logic::path::Blocker>,
    ) -> bool {
        // Волна цель не встретила вовсе — у оригинала это `cost == -1`, идти некуда.
        let Some(goal_hex) = blocker.map(|entry| entry.from) else {
            eprintln!(
                "kdrport level {}: body #{target} is unreachable from hex {actor_hex} -- no approach \
                 to build, gf_out_of_rng",
                self.level.name
            );
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        let route = self.world.sealed_grid.as_ref().and_then(|sealed| {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
            field.path_to(sealed, goal_hex)
        });
        let Some(route) = route else {
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        if route.is_empty() {
            // Боец уже стоит в намеченной клетке: ходьбы нет, слот 6 срабатывает сразу.
            return self.hack_body_inner(Some(target), false);
        }
        if !self.start_move_along(actor, &route, activity::MASK_MOVE_PLAYER) {
            return true;
        }
        eprintln!(
            "kdrport level {}: body #{actor} walks {} hexes to hack #{target} (goal hex {goal_hex}) \
             -- the roll happens on arrival (sub_56AE20 state 2 -> sub_570460)",
            self.level.name,
            route.len()
        );
        self.approaches.hack = Some(PendingHack {
            actor,
            target,
            goal_hex,
        });
        true
    }

    /// Подход кончился: `sub_570460` в состоянии `2`. Дошёл до намеченной клетки — гейты и бросок заново; не дошёл — действие отменяется, как у оригинала.
    pub(in crate::level::scene) fn finish_hack_approach(&mut self, pending: PendingHack) {
        let Some(reached) = self.try_body(pending.actor).map(|body| body.hex) else {
            return;
        };
        if reached != pending.goal_hex {
            eprintln!(
                "kdrport level {}: body #{} stopped at hex {reached} short of hex {} -- no hack",
                self.level.name, pending.actor, pending.goal_hex
            );
            return;
        }
        // Выделение могло уехать за время ходьбы, а гейт 1 читает именно его.
        if self.world.selected != Some(pending.actor) {
            return;
        }
        self.hack_body_inner(Some(pending.target), false);
    }

    /// `HackCursorMgr::test` (`sub_562040`), затем слот 6 `EntityHackManager` (`sub_56FBF0`) — вся механика против явной цели. Отделён от [`Self::hack_at_cursor`], чтобы тест мог назвать робота без камеры и луча пикинга (как [`Self::start_move_along`] выделен из клика, строящего маршрут). `false`, когда ничего не произошло: один из шести гейтов отказал (его строка `str_res` поставлена).
    /// Подход к цели ≙ `sub_56AE20`, состояние `2`: слот 4 (`sub_56DA70`, [`crate::logic::hack::needs_approach`]) говорит, надо ли сперва дойти, слот 1 (`sub_5683A0`) строит ходьбу обычной `MoveActivity`, по её концу состояние формы `2` разбирает `sub_570460`. У порта то же: подход ставит [`Self::start_hack_approach`], по прибытии [`Self::finish_hack_approach`] проходит гейты ЗАНОВО — как `sub_570460` заново спрашивает слот 4 и отменяет действие, если боец не дошёл. Раньше порт вместо подхода ОТКАЗЫВАЛ из-за неверного чтения таблицы `dword_70FFD0` (разбор — [`crate::logic::hack::needs_approach`]): считалось, что подход нужен лишь четырём робо-строкам из 22 («хакер не подбегает к роботу, очки тратятся только на взлом»).
    /// ⚠️ Поворота к цели нет и сейчас: у оригинала за подходом идёт состояние `3` — слот 5 (`sub_56DBF0`) спрашивает, надо ли повернуться, слот 3 (`sub_5687D0`) строит `RotateActivity`. Это следующий шаг, а не забытый: он общий для всех менеджеров действий, и подключать его стоит сразу всем, а не одному взлому.
    pub(in crate::level::scene) fn hack_body(&mut self, target: Option<usize>) -> bool {
        self.hack_body_inner(target, true)
    }

    /// [`Self::hack_body`] с одним переключателем: строить ли подход, если цель не вплотную. `allow_approach == false` — второй заход, уже ПОСЛЕ ходьбы (`sub_570460` в состоянии `2`): цель всё ещё не вплотную — действие отменяется, а не назначается второй подход.
    pub(in crate::level::scene) fn hack_body_inner(
        &mut self,
        target: Option<usize>,
        allow_approach: bool,
    ) -> bool {
        let actor_index = self.world.selected;
        let target_index = target;
        let attempt = self.hack_attempt(actor_index, target_index);
        let chance = match hack::test(&attempt) {
            Ok(chance) => chance,
            Err(refusal) => {
                eprintln!(
                    "kdrport level {}: hack refused ({refusal:?}, {}) -- actor {actor_index:?} \
                     target {target_index:?} wisdom_eff={} intelligence={} mp={:?}",
                    self.level.name,
                    refusal.str_res_key(),
                    attempt.wisdom_eff,
                    attempt.intelligence,
                    attempt.current_mp,
                );
                self.post_str_res(refusal.str_res_key());
                return false;
            }
        };
        // Оба индекса `Some` после `hack::test`: гейт 1 отказывает на отсутствующем актёре, гейт 2 — на отсутствующей цели.
        let (Some(actor_index), Some(target_index)) = (actor_index, target_index) else {
            return false;
        };
        let (actor_hex, actor_name, mp_before) = {
            let actor = self.body(actor_index);
            (actor.hex, actor.sys_name.clone(), actor.current_mp)
        };
        let (target_name, experience_for_hack) = {
            let target = self.body(target_index);
            (target.sys_name.clone(), target.experience_for_hack)
        };
        // Слот 4 `sub_56DA70`: волна проходимости от бойца, «вплотную ли» = `cost == 1`.
        let blocker = self.blocker_toward(actor_hex, target_index);
        if hack::needs_approach(actor_index, target_index, blocker.map(|entry| entry.cost)) {
            if !allow_approach {
                eprintln!(
                    "kdrport level {}: body #{actor_index} {actor_name:?} did not reach \
                     #{target_index} {target_name:?} (cost {:?}, sub_56DA70) -- the hack is \
                     cancelled, as sub_570460 cancels it",
                    self.level.name,
                    blocker.map(|entry| entry.cost),
                );
                return false;
            }
            return self.start_hack_approach(actor_index, target_index, actor_hex, blocker);
        }
        // `sub_510BE0` — тот же генератор, из которого берут все остальные броски порта.
        let roll = self.world.rng.next_f32();
        let outcome = hack::resolve(chance, roll, experience_for_hack);
        // `sub_567AD0`: хвост, в который падают ОБЕ ветки — событие, десять очков хода, одна строка.
        let combat_mode = self.world.combat.current;
        if let Some(actor) = self.try_body_mut(actor_index) {
            if let Some(current_mp) = actor.current_mp.as_mut() {
                *current_mp = movepoints::spend_mp(*current_mp, outcome.mp_cost, combat_mode);
            }
        }
        if let Some(side) = outcome.joins {
            // `sub_5287F0(target, 4)`. Сторону порт кодирует строкой `team` таблицы расстановки ([`crate::logic::turn::side_of_team`] — отображение), поэтому вступление в сторону 4 пишется как вступление в `squad::PLAYER_TEAM` — это сразу делает робота выделяемым, считаемым в слотах отряда и пропускаемым ходом врага.
            debug_assert_eq!(side, turn::Side::Player);
            // Сторона правится ОДНОЙ дверью — и строка тела, и младший байт слова записи реестра ([`GameScene::recruit_into_player_squad`]).
            self.recruit_into_player_squad(target_index);
            // `sub_526650` → `sub_514190`: `stats[+0x14] += xp` с пересчётом уровня (половина level-up воспроизведена — [`crate::logic::experience::Experience::give`]).
            let thresholds = self.level.level_thresholds.clone();
            if let Some(actor) = self.try_body_mut(actor_index) {
                let rise = actor.levelup_rise;
                if let Some(experience) = actor.experience.as_mut() {
                    // ≙ [0x5141EA]: взлом поднял уровень — cue 25.
                    let raised = experience.give(&thresholds, outcome.experience, rise);
                    self.play_levelup_if_raised(actor_index, raised);
                }
            }
        }
        // {ПСК sub_567AD0} оба `%s` — отображаемые имена (`sub_52B5B0`), коды расстановки остаются только в логе.
        let line = str_res::format2(
            self.level.strings.get(outcome.message_key),
            &self.shown_body_name(actor_index),
            &self.shown_body_name(target_index),
        );
        eprintln!(
            "kdrport level {}: HACK body #{actor_index} {actor_name:?} -> #{target_index} \
             {target_name:?}: chance={chance:.4} roll={roll:.4} => {} (event {:#04x}, \
             -{} MP: {:?} -> {:?}, xp +{})",
            self.level.name,
            if outcome.success {
                "SUCCESS, the robot is the player's forever"
            } else {
                "FAILED"
            },
            outcome.event,
            outcome.mp_cost,
            mp_before,
            self.body(actor_index).current_mp,
            outcome.experience,
        );
        self.post_message(line);
        if outcome.select_target {
            // `sub_56B0E0(GameForm(), target, 0)`: взломанный робот становится выделенным юнитом.
            self.select(target_index);
        }
        outcome.success
    }

    /// Шесть входов, по которым ветвится `HackCursorMgr::test` (`sub_562040`), собранные со сцены; что каждый из них у оригинала — в [`crate::logic::hack::HackAttempt`].
    #[must_use]
    pub(in crate::level::scene) fn hack_attempt(
        &self,
        actor: Option<usize>,
        target: Option<usize>,
    ) -> hack::HackAttempt {
        let actor_body = actor.and_then(|index| self.try_body(index));
        let target_body = target.and_then(|index| self.try_body(index));
        // Проверка 1 отказывает и трупу: мёртвое тело нигде в сцене не актёр (та же проверка в [`Self::try_select`]).
        let has_actor = actor_body.is_some() && !actor.is_some_and(|index| self.is_gone(index));
        hack::HackAttempt {
            has_actor,
            // Проверка 2 — `sub_517300(target->data)`: `tech.txt::type == robot`. Мёртвый робот отказывается по той же причине, что и мёртвый актёр выше.
            target_is_robot: target_body.is_some_and(|body| body.is_robot)
                && !target.is_some_and(|index| self.is_gone(index)),
            // Проверка 3 — `force(target) != force(actor)`: один и тот же код фракции ([`crate::logic::turn::Side::code`]) с обеих сторон значит «уже взломан».
            same_force: match (actor_body, target_body) {
                (Some(actor), Some(target)) => {
                    turn::side_of_team(&actor.team) == turn::side_of_team(&target.team)
                }
                _ => false,
            },
            reachable: self.hack_reachable(actor, target),
            current_mp: actor_body.and_then(|body| body.current_mp),
            mp_accounting: self.world.combat.current,
            wisdom_eff: actor_body
                .map_or(0, |body| hack::wisdom_eff(body.wisdom, body.wisdom_bonus)),
            intelligence: target_body.map_or(0, |body| body.intelligence),
        }
    }

    /// Проверка 4 из `sub_562040` — `sub_52CBC0` (`AIUtilsDetail::AccessibilityCalcer`), которую порт уже несёт как [`PassField::accessible`] (`sub_530530`).
    /// ⚠️ Точное правило оригинала не установлено: `sub_52CBC0` строит посетителя на стеке, и правило лежит внутри него, не читанное. Здесь идёт уже портированная доступность порта: заливка тактического поля от гекса актёра и вопрос, встретила ли волна робота в пределах оставшегося бюджета хода; вне боя `global` обходит бюджет целиком, как `sub_530530`. Это ответ того же класса из той же подсистемы, и он так и назван, а не выдан за восстановленный.
    #[must_use]
    pub(in crate::level::scene) fn hack_reachable(
        &self,
        actor: Option<usize>,
        target: Option<usize>,
    ) -> bool {
        let (Some(actor_index), Some(target_index)) = (actor, target) else {
            return false;
        };
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return false;
        };
        let Some(actor_body) = self.try_body(actor_index) else {
            return false;
        };
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, actor_body.hex, occupant_lookup(&occupancy));
        let budget = actor_body.movement.as_ref().map_or(0, |movement| {
            movepoints::hex_budget(
                actor_body.current_mp.unwrap_or(0),
                movement.mp_per_hex,
                movement.overloaded,
            )
        });
        field.accessible(target_index as u32, budget, !self.world.combat.current)
    }
}

/// Отложенный ВЗЛОМ: кто к кому идёт, чтобы взломать. Тот же приём, что [`PendingUse`], и по той
/// же причине — у оригинала подход к цели общий для всех менеджеров действий (`sub_56AE20`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) struct PendingHack {
    pub(in crate::level::scene) actor: usize,
    pub(in crate::level::scene) target: usize,
    /// Клетка, записанная волной рядом с целью ([`crate::logic::path::Blocker::from`]). Взлом
    /// состоится, только если боец дошёл именно до неё.
    pub(in crate::level::scene) goal_hex: usize,
}
