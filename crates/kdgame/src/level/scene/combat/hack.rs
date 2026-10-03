//! Бой: режим взлома.

use crate::level::scene::*;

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

impl GameScene {
    /// M8 block 8: `sub_56B700` -- toggle the sticky hack mode (`GameForm+40` bit 2), the `H` key.
    ///
    /// The bit is the ONLY way `HackCursorMgr` is ever chosen: `sub_56ED30`'s selection chain
    /// cannot produce it ([`crate::logic::cursor_manager`]'s own module doc).
    pub fn toggle_hack_mode(&mut self) {
        self.hack_mode = hack::toggle_hack_mode(self.hack_mode);
        eprintln!(
            "kdr level {}: hack mode {} (GameForm+40 bit 2, sub_56B700)",
            self.level_name,
            if self.hack_mode { "ARMED" } else { "off" }
        );
    }

    /// M8 block 8: `HackCursorMgr::onClick` (`sub_568FB0`) — the left click while the hack mode is
    /// armed.
    ///
    /// ```text
    /// if (selected && (gf+40 & 4) && ...) sub_56B700(gf);   // the mode bit goes DOWN first
    /// mgr = sub_569820();                                   // the EntityHackManager SINGLETON
    /// sub_56BA40(mgr, actor, target, chance);               // the chance computed at HOVER time
    /// sub_56AE20(sub_569820());                             // GameForm::runManager
    /// ```
    ///
    /// This port has no manager object to fill and no activity queue to hand it to, so the chain
    /// collapses into one call: the gates and the chance ([`Self::hack_body`]) run at the click
    /// instead of at the hover. **The number the roll is made against is the same either way** —
    /// nothing between hover and click can change it — but the player does not see the chance
    /// before committing, which is recorded in `oracle/KNOWN_DIVERGENCES.md` rather than papered
    /// over: the cursor hint (`sub_562040`'s tip type 6, "name / chance% / cost / —") needs the
    /// widget engine.
    pub(in crate::level::scene) fn hack_at_cursor(&mut self) -> bool {
        // P1-17: `HackCursorMgr` is reached only through the input branch `sub_569F30` skips while
        // an activity plays -- [`Self::player_input_locked`].
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        // `sub_568FB0` lowers the mode bit at the click, before anything else and regardless of
        // what the click found: one press, one attempt.
        self.hack_mode = false;
        let target = match self.cursor_pick {
            Some(Pick::Body { id, .. }) => Some(id as usize),
            _ => None,
        };
        self.hack_body(target)
    }

    /// Запись таблицы `dword_70FFD0` для одной цели: волна проходимости от `actor_hex` и то, что
    /// она записала о `target` — [`crate::logic::path::Blocker`].
    ///
    /// ≙ `sub_55C270(actor, 0, 0, 3)` + `sub_55CAA0(target)`. Волна считается заново на каждый
    /// вопрос, как и у оригинала (`sub_55A080` сбрасывает всю таблицу в `-1` перед каждым заходом),
    /// поэтому кешировать её здесь нечего.
    #[must_use]
    pub(in crate::level::scene) fn blocker_toward(
        &self,
        actor_hex: usize,
        target: usize,
    ) -> Option<crate::logic::path::Blocker> {
        let sealed = self.sealed_grid.as_ref()?;
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
        field.blocker(u32::try_from(target).ok()?).copied()
    }

    /// Слот 1 `EntityHackManager` (`sub_5683A0`): построить ходьбу к цели и отложить сам взлом до
    /// прибытия.
    ///
    /// `[ДИЗ 0x5683A0]`: `sub_55CAA0(target)` → `sub_55C2E0(actor, v3[1], v3[2], &out)` →
    /// `sub_5AD870(actor, &out, 0x8FBB)`. То есть идти надо в клетку, ЗАПИСАННУЮ волной рядом с
    /// целью ([`crate::logic::path::Blocker::from`]), а маска маршрута — та же `0x8FBB`, что у
    /// обычного приказа идти и у подхода к собеседнику ([`Self::start_use_approach`]).
    ///
    /// Отвечает `true` в любом случае, кроме отказа мувера: щелчок съеден, дальше решает прибытие.
    pub(in crate::level::scene) fn start_hack_approach(
        &mut self,
        actor: usize,
        target: usize,
        actor_hex: usize,
        blocker: Option<crate::logic::path::Blocker>,
    ) -> bool {
        // Волна цель не встретила вовсе — у оригинала это `cost == -1`, и идти некуда.
        let Some(goal_hex) = blocker.map(|entry| entry.from) else {
            eprintln!(
                "kdr level {}: body #{target} is unreachable from hex {actor_hex} -- no approach \
                 to build, gf_out_of_rng",
                self.level_name
            );
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        let route = self.sealed_grid.as_ref().and_then(|sealed| {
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
            "kdr level {}: body #{actor} walks {} hexes to hack #{target} (goal hex {goal_hex}) \
             -- the roll happens on arrival (sub_56AE20 state 2 -> sub_570460)",
            self.level_name,
            route.len()
        );
        self.pending_hack = Some(PendingHack {
            actor,
            target,
            goal_hex,
        });
        true
    }

    /// Подход кончился: `sub_570460` в состоянии `2`. Дошёл до намеченной клетки — гейты и бросок
    /// заново; не дошёл — действие отменяется, как отменяет его и оригинал.
    pub(in crate::level::scene) fn finish_hack_approach(&mut self, pending: PendingHack) {
        let Some(reached) = self.try_body(pending.actor).map(|body| body.hex) else {
            return;
        };
        if reached != pending.goal_hex {
            eprintln!(
                "kdr level {}: body #{} stopped at hex {reached} short of hex {} -- no hack",
                self.level_name, pending.actor, pending.goal_hex
            );
            return;
        }
        // Выделение могло уехать за время ходьбы, а гейт 1 читает именно его.
        if self.selected != Some(pending.actor) {
            return;
        }
        self.hack_body_inner(Some(pending.target), false);
    }

    /// M8 block 8: `HackCursorMgr::test` (`sub_562040`) followed by `EntityHackManager` slot 6
    /// (`sub_56FBF0`) — the whole mechanic, against an explicit target.
    ///
    /// Split from [`Self::hack_at_cursor`] so a test can name a robot without driving a camera and
    /// a picking ray, the same way [`Self::start_move_along`] is split out of the click that
    /// builds its route.
    ///
    /// `false` when nothing happened: one of the six gates refused (its `str_res` line is posted).
    ///
    /// # Подход к цели ≙ `sub_56AE20`, состояние `2`
    ///
    /// Слот 4 (`sub_56DA70`, [`crate::logic::hack::needs_approach`]) говорит, надо ли сперва дойти,
    /// слот 1 (`sub_5683A0`) строит эту ходьбу обычной `MoveActivity`, а по её концу состояние
    /// формы `2` разбирает `sub_570460`. Здесь то же самое в терминах порта: подход ставится
    /// [`Self::start_hack_approach`], а по прибытии [`Self::finish_hack_approach`] проходит гейты
    /// ЗАНОВО — ровно как `sub_570460` заново спрашивает слот 4 и отменяет действие, если боец не
    /// дошёл.
    ///
    /// ⛔ **До 2026-08-29 порт вместо подхода ОТКАЗЫВАЛ**, и держалось это на неверном чтении
    /// таблицы `dword_70FFD0` (разбор — [`crate::logic::hack::needs_approach`]): считалось, что
    /// подход нужен лишь четырём робо-строкам из 22, а всякий дрон взламывается с любого места.
    /// Замер владельца на живой игре: «хакер не подбегает к роботу, очки тратятся только на взлом».
    ///
    /// ⚠️ **Поворота к цели тут по-прежнему нет.** У оригинала за подходом идёт состояние `3` —
    /// слот 5 (`sub_56DBF0`) спрашивает, надо ли повернуться, слот 3 (`sub_5687D0`) строит
    /// `RotateActivity`. Это следующий шаг, а не забытый: он общий для всех менеджеров действий и
    /// его стоит подключать сразу всем, а не одному взлому.
    pub(in crate::level::scene) fn hack_body(&mut self, target: Option<usize>) -> bool {
        self.hack_body_inner(target, true)
    }

    /// [`Self::hack_body`] с одним переключателем: строить ли подход, если цель не вплотную.
    ///
    /// `allow_approach == false` — это второй заход, уже ПОСЛЕ ходьбы (`sub_570460` в состоянии
    /// `2`): если цель всё ещё не вплотную, действие отменяется, а не назначается второй подход.
    pub(in crate::level::scene) fn hack_body_inner(
        &mut self,
        target: Option<usize>,
        allow_approach: bool,
    ) -> bool {
        let actor_index = self.selected;
        let target_index = target;
        let attempt = self.hack_attempt(actor_index, target_index);
        let chance = match hack::test(&attempt) {
            Ok(chance) => chance,
            Err(refusal) => {
                eprintln!(
                    "kdr level {}: hack refused ({refusal:?}, {}) -- actor {actor_index:?} \
                     target {target_index:?} wisdom_eff={} intelligence={} mp={:?}",
                    self.level_name,
                    refusal.str_res_key(),
                    attempt.wisdom_eff,
                    attempt.intelligence,
                    attempt.current_mp,
                );
                self.post_str_res(refusal.str_res_key());
                return false;
            }
        };
        // Both indices are `Some` past `hack::test`: gate 1 refuses a missing actor and gate 2 a
        // missing target.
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
        // Слот 4 `sub_56DA70`: волна проходимости от бойца, и «вплотную ли» = `cost == 1`.
        let blocker = self.blocker_toward(actor_hex, target_index);
        if hack::needs_approach(actor_index, target_index, blocker.map(|entry| entry.cost)) {
            if !allow_approach {
                eprintln!(
                    "kdr level {}: body #{actor_index} {actor_name:?} did not reach \
                     #{target_index} {target_name:?} (cost {:?}, sub_56DA70) -- the hack is \
                     cancelled, as sub_570460 cancels it",
                    self.level_name,
                    blocker.map(|entry| entry.cost),
                );
                return false;
            }
            return self.start_hack_approach(actor_index, target_index, actor_hex, blocker);
        }
        // `sub_510BE0`, the same generator every other roll in this port draws from.
        let roll = self.rng.next_f32();
        let outcome = hack::resolve(chance, roll, experience_for_hack);
        // `sub_567AD0`: the tail BOTH branches fall into -- event, ten move points, one line.
        let combat_mode = self.combat_mode;
        if let Some(actor) = self.try_body_mut(actor_index) {
            if let Some(current_mp) = actor.current_mp.as_mut() {
                *current_mp = movepoints::spend_mp(*current_mp, outcome.mp_cost, combat_mode);
            }
        }
        if let Some(side) = outcome.joins {
            // `sub_5287F0(target, 4)`. This port encodes a side as the spawn table's own `team`
            // string ([`crate::logic::turn::side_of_team`] is the mapping), so joining side 4 is
            // written as joining `squad::PLAYER_TEAM` -- which is what makes the robot selectable,
            // countable in the squad slots, and skipped by the enemy turn, all at once.
            debug_assert_eq!(side, turn::Side::Player);
            // `R4a1b`: сторона правится ОДНОЙ дверью — и строка тела, и младший байт слова
            // записи реестра ([`GameScene::recruit_into_player_squad`]).
            self.recruit_into_player_squad(target_index);
            // `sub_526650` -> `sub_514190`: `stats[+0x14] += xp` с пересчётом уровня
            // (половина level-up воспроизведена — [`crate::logic::experience::Experience::give`]).
            let thresholds = self.level_thresholds.clone();
            if let Some(actor) = self.try_body_mut(actor_index) {
                let rise = actor.levelup_rise;
                if let Some(experience) = actor.experience.as_mut() {
                    // W1 ≙ [0x5141EA]: взлом поднял уровень — cue 25.
                    let raised = experience.give(&thresholds, outcome.experience, rise);
                    self.play_levelup_if_raised(raised);
                }
            }
        }
        let line = str_res::format2(
            self.strings.get(outcome.message_key),
            &actor_name,
            &target_name,
        );
        eprintln!(
            "kdr level {}: HACK body #{actor_index} {actor_name:?} -> #{target_index} \
             {target_name:?}: chance={chance:.4} roll={roll:.4} => {} (event {:#04x}, \
             -{} MP: {:?} -> {:?}, xp +{})",
            self.level_name,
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
            // `sub_56B0E0(GameForm(), target, 0)` -- the hacked robot becomes the selected unit.
            self.select(target_index);
        }
        outcome.success
    }

    /// M8 block 8: the six inputs `HackCursorMgr::test` (`sub_562040`) branches on, gathered from
    /// this scene -- see [`crate::logic::hack::HackAttempt`] for what each one is in the original.
    #[must_use]
    pub(in crate::level::scene) fn hack_attempt(
        &self,
        actor: Option<usize>,
        target: Option<usize>,
    ) -> hack::HackAttempt {
        let actor_body = actor.and_then(|index| self.try_body(index));
        let target_body = target.and_then(|index| self.try_body(index));
        // Gate 1 also refuses a corpse: a dead body is not an actor anywhere else in this scene
        // either ([`Self::try_select`]'s own gate).
        let has_actor = actor_body.is_some() && !actor.is_some_and(|index| self.is_gone(index));
        hack::HackAttempt {
            has_actor,
            // Gate 2 is `sub_517300(target->data)` -- `tech.txt::type == robot`. A dead robot is
            // refused here for the same reason a dead actor is refused above.
            target_is_robot: target_body.is_some_and(|body| body.is_robot)
                && !target.is_some_and(|index| self.is_gone(index)),
            // Gate 3 is `force(target) != force(actor)`: the same faction code
            // (`crate::logic::turn::Side::code`) on both sides means "already hacked".
            same_force: match (actor_body, target_body) {
                (Some(actor), Some(target)) => {
                    turn::side_of_team(&actor.team) == turn::side_of_team(&target.team)
                }
                _ => false,
            },
            reachable: self.hack_reachable(actor, target),
            current_mp: actor_body.and_then(|body| body.current_mp),
            mp_accounting: self.combat_mode,
            wisdom_eff: actor_body
                .map_or(0, |body| hack::wisdom_eff(body.wisdom, body.wisdom_bonus)),
            intelligence: target_body.map_or(0, |body| body.intelligence),
        }
    }

    /// M8 block 8: gate 4 of `sub_562040` -- `sub_52CBC0`
    /// (`AIUtilsDetail::AccessibilityCalcer`), which this port already carries as
    /// [`PassField::accessible`] (`sub_530530`).
    ///
    /// ⚠️ The ORIGINAL's exact rule is UNRESOLVED (recon §8.3: `sub_52CBC0` builds a visitor on the
    /// stack and the rule lives inside it, unread). What runs here is this port's own already-ported
    /// accessibility: flood the tactical field from the actor's hex, and ask whether the wave met
    /// the robot within the actor's remaining move budget -- out of combat, `global` short-circuits
    /// the budget entirely, exactly as `sub_530530` does. That is the same class of answer, from
    /// the same subsystem, and it is stated here rather than presented as recovered.
    ///
    /// Before this call site existed, [`PassField::accessible`] was reachable from its own unit
    /// tests and from nowhere else (`portmap.generated.json`: `no-callers`).
    #[must_use]
    pub(in crate::level::scene) fn hack_reachable(
        &self,
        actor: Option<usize>,
        target: Option<usize>,
    ) -> bool {
        let (Some(actor_index), Some(target_index)) = (actor, target) else {
            return false;
        };
        let Some(sealed) = self.sealed_grid.as_ref() else {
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
        field.accessible(target_index as u32, budget, !self.combat_mode)
    }
}
