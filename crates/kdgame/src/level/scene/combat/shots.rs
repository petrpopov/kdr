//! Бой: выстрелы, цена, трассы пуль.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;
use crate::logic::unit_inv::UnitInv;
use std::ops::ControlFlow;
mod muzzle;
mod price;
use price::*;
mod bullet_trace;
pub(in crate::level::scene) use bullet_trace::*;

impl GameScene {
    /// ≙ шаг 2 `sub_5B9540` (`{ДИЗ 0x5B963D..0x5B9714}`): правило «сквозь кого МОЖНО стрелять» на кандидатах линии. У оригинала — гейт первой пули очереди (`sub_5BA230 → sub_5BDCA0 → sub_5BDB10 → sub_5B9540`, один вызывающий);
    /// порт ставит тот же вопрос на выстрельных дверях ФИЛЬТРОМ: тело, которому выстрел «не мешает», в кандидаты-блокеры не попадает.
    /// * сторона стрелка `4` (отряд игрока) — `{ДИЗ 0x5B9642 cmp eax,4; 0x5B9645 je 0x5B9714}`: проверка тел пропускается ЦЕЛИКОМ, «можно» ⇒ кандидатов нет;
    /// * прочий стрелок — широкий луч `sub_51FFD0` (маска `0x3B0000`): никого не задел — можно; задел ВРАЖДЕБНОГО (`sub_5767A0` ≙ [`Self::hostile_between`]) — можно (враждебные не блокируют); задел не-враждебного — нельзя (свои и нейтралы блокируют).
    ///   Геометрия уровня здесь не трогается: шаг 1 оригинала — отдельный запрос (`sub_521180`), его делает [`Self::trace_first_bullet`] на КАЖДОЙ пуле очереди (перебор костей цели, отказ без трат — [`Self::refuse_line_of_fire`]).
    pub(in crate::level::scene) fn line_bodies_for_shot(
        &self,
        shooter: usize,
        exclude: &[usize],
    ) -> Vec<BodyCandidate> {
        let side_is_player = self
            .world
            .entities
            .entry(shooter)
            .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
        self.bodies()
            .filter(|&(index, _)| index != shooter && !exclude.contains(&index))
            // Игроку тела не блокируют вовсе; не-игроку — только те, кто не враждебен ему.
            .filter(|&(index, _)| !side_is_player && !self.hostile_between(shooter, index))
            // Широкий луч `sub_51FFD0` спрашивает тот же меш сущности, что пуля ([`Self::bullet_body`]).
            .map(|(index, placement)| self.bullet_body(index, placement.position))
            .collect()
    }

    /// `attack::resolve_shot` гонит всю цепочку (цена режима → ОД → линия огня → точность → бросок попадания → бросок зоны → броня → сопротивление → пул HP), ОД и здоровье цели пишутся обратно, исход логируется.
    /// ⚠️ Клавиша — своя у порта: оригинал стреляет кнопками нижней панели, чем они привязаны, не восстановлено (расхождение записано, не догадка).
    /// `false`, если не выстрелено вовсе (причина в логе): ничего не выбрано, под курсором нет тела, стрелок без оружия или выстрел отвергнут сразу.
    pub(in crate::level::scene) fn fire_at_cursor(&mut self) -> bool {
        // `EntityShootManager` достигается только через пропускаемую ветку ввода — [`Self::player_input_locked`]. Это вход ИГРОКА; ИИ стреляет через [`Self::fire_between`] — нижнюю половину менеджера, она остаётся достижимой.
        // YOLO «приказы нескольким бойцам»: выстрел свободного бойца поверх чужих ходьб ([`Self::move_or_shot_order_locked`]; выключено — то же, что [`Self::player_input_locked`]).
        if self.move_or_shot_order_locked() {
            return false;
        }
        let Some(shooter_index) = self.world.selected else {
            eprintln!(
                "kdrport level {}: no body selected to fire with",
                self.level.name
            );
            return false;
        };
        let Some(Pick::Body { id, .. }) = self.cursor.pick else {
            // Тела под курсором нет — исполнитель `EntityShootManager` `sub_567BC0` всё равно стреляет: без цели-сущности дескриптор строится из ТОЧКИ курсора (`sub_55F1D0(this+8)`), при имени объекта — из имени ({ДИЗ sub_567BC0}: обе ветки зовут ту же фабрику `sub_5AE2E0`). Пуля по точке створки ломает разрушаемый объект в полёте («исход 4», [`Self::destructible_mesh_hit`]).
            // {ДАН} Так игроки разбивают деревянную `inner_door_17` (`HitPoints 5`) к мэру на `suburb_1`: она в `sscene_obj.txt`, руками не открывается.
            // В MISS-точку (луч ни во что не попал) не стреляем и не кидаем: прицел оригинала живёт на геометрии уровня.
            let aim = match self.cursor.pick {
                Some(Pick::Hex { point, .. } | Pick::Named { point, .. }) => point,
                _ => {
                    eprintln!(
                        "kdrport level {}: nothing under the cursor to fire at",
                        self.level.name
                    );
                    return false;
                }
            };
            // «В оригинале с Ctrl можно кинуть гранату в рандомное место» (владелец): `sub_568EB0` проверяет метательный предмет (`sub_516A10(.., 772)`) ДО цели — бросок в точку курсора.
            if self
                .try_body(shooter_index)
                .and_then(Self::throw_item_slot_of)
                .is_some()
            {
                return self.throw_between(shooter_index, aim);
            }
            return self.shoot_at_point(shooter_index, aim);
        };
        self.fire_between(shooter_index, id as usize)
    }

    /// Одно тело АТАКУЕТ другое — ФАБРИКА `sub_5AE2E0`: выстрел не разрешается, а ЗАПУСКАЕТСЯ
    /// (иначе стрелок не играл бы клипы `Shoot`/`Shoot Recoil`). `sub_5AE2E0` строит `ShootManager`
    /// (число пуль `sub_537FF0`, [`shot::rounds_per_pull`]) и `ShootActivity` (`sub_5BBA80`),
    /// дальше по кадру — [`Self::advance_active_shot`]. Здесь отказы `sub_5B7360` (`"bad entity"`,
    /// `"no weapon or ammo"`, `"not safe shoot"`), цена спуска и ОД по разу; `true` — ЗАПУЩЕН.
    /// Путь общий с ИИ ([`crate::logic::ai_turn::AiWorld::fire`]): вторая копия — второй набор
    /// правил. Тело с ГРАНАТОЙ бросает её здесь ([`Self::throw_between`], переключатель
    /// `sub_5B6E20`). Оба читают АКТИВНЫЙ предмет, не руки
    /// ([`crate::logic::carried::grenade_slot`]): выстрел — [`Self::body_weapon`] ≙
    /// `sub_516A10(inv, 1)`, бросок — `sub_516A10(inv, 772)` ≙ `ThingThrowManager` (`sub_5AE600`),
    /// тот же `772`, что у `AttackCursorMgr` (`sub_571250`/`sub_568EB0`).
    pub(in crate::level::scene) fn fire_between(
        &mut self,
        shooter_index: usize,
        target_index: usize,
    ) -> bool {
        let (inv, watched, brawl_hidden) =
            match self.fire_between_preflight(shooter_index, target_index) {
                ControlFlow::Continue(checked) => checked,
                ControlFlow::Break(started) => return started,
            };
        let Some(priced) = self.price_trigger_pull(shooter_index, target_index, &inv, watched)
        else {
            return false;
        };
        let PricedShot {
            pull,
            formula,
            mut active_shot,
            fire_mode,
            rounds_spent,
        } = priced;
        active_shot.brawl_hidden = brawl_hidden;
        // Цена один раз на спуск: `shot::mp_cost` оценивает РЕЖИМ, не пулю. Списание — ТОЛЬКО в бою (гейт `sub_5C3800` в `sub_518DF0` ≙ `mp_accounting_enabled` у [`movepoints::spend_mp`]).
        // У оригинала ОД платит `UpdateMPDrv` на ХВОСТЕ активности и только если пуля реально вылетела; порт платит сразу и ЗАПОМИНАЕТ сколько ([`ActiveShot::mp_paid`]), чтобы вернуть при отказе линии стрельбы {ВЫВ}.
        let combat_billing = self.world.combat.current;
        if let Some(body) = self.try_body_mut(shooter_index) {
            let before = body.current_mp;
            body.current_mp =
                before.map(|mp| movepoints::spend_mp(mp, pull.mp_spent, combat_billing));
            active_shot.mp_paid = before
                .zip(body.current_mp)
                .map_or(0, |(before, after)| before - after);
        }
        let (shooter_name, target_name) = (
            self.try_body(shooter_index).map_or(String::new(), |body| {
                format!("{}/{}", body.sys_name, body.subteam)
            }),
            self.try_body(target_index).map_or(String::new(), |body| {
                format!("{}/{}", body.sys_name, body.subteam)
            }),
        );
        eprintln!(
            "kdrport level {}: SHOOT {shooter_index} ({shooter_name}) -> {target_index} \
             ({target_name}): {rounds_spent} round(s) of {fire_mode:?} at {:.1} units, acc {}% \
             (cone {:.0}\u{b0}, falloff {:.0}), {} MP (camera={})",
            self.level.name,
            pull.distance,
            pull.accuracy_percent,
            formula.cone_angle_degrees,
            formula.accuracy_falloff,
            pull.mp_spent,
            if watched.is_some() {
                "follows"
            } else {
                "hidden"
            },
        );
        // `sub_5BBA80`: состояние 5, дедлайн 0, менеджер загружен. Замена того, что было в слоте — как делают тела состояний (`crate::logic::activity::ActivitySlot::queue`).
        self.voices.begin_shot(shooter_index);
        self.note_activity_started(shooter_index);
        self.inflight.shot = Some(active_shot);
        // Телеметрия headless-прогона: выстрел НАЧАЛСЯ.
        self.note_trace(
            "shot_start",
            Some(shooter_index),
            Some(target_index),
            format!(
                "rounds={rounds_spent} mode={fire_mode:?} distance={:.1}",
                pull.distance
            ),
        );
        // Меньший бюджет — меньше досягаемая зона.
        self.invalidate_move_range();
        true
    }

    /// Одно тело стреляет в ТОЧКУ — `sub_5B71F0`, вторая фабрика выстрела (та же `sub_5AE2E0`,
    /// активность, менеджер и очередь; маска [`shoot_activity::MASK_SHOOT_POINT`], дескриптор цели
    /// — id САМОГО стрелка: [`crate::logic::shoot_activity`]) — [`Self::fire_between`] без целевой
    /// половины. Гейты: `sub_4714D0` «no weapon or ammo»; `sub_5283B0` (патроны, ОД, дальность
    /// машины — [`Self::machine_out_of_reach`]); вызывающий целит в 1.7 от ног;
    /// `sub_5B5D60(shooter, nullptr, point)` «not safe shoot» ([`shot::line_of_fire`] против всех
    /// тел); цена режима и бюджет — шаги 1–2 `attack::resolve_pull` вручную ([`attack::Target`]
    /// строить не из чего). Вызывающие: [`Self::bot_repair_shot`] =
    /// [`crate::logic::ai_bot::BotWorld::shoot_above_self`] (`sub_5B71F0`) и Ctrl-клик игрока не по телу
    /// ([`Self::fire_at_cursor`], точечная ветка `sub_567BC0` — та же фабрика `sub_5AE2E0`).
    pub(in crate::level::scene) fn shoot_at_point(
        &mut self,
        shooter_index: usize,
        aim: [f32; 3],
    ) -> bool {
        if self.is_gone(shooter_index) {
            eprintln!(
                "kdrport level {}: body {shooter_index} is dead and cannot fire",
                self.level.name
            );
            return false;
        }
        // Тот же слот 7, что у [`Self::fire_between`], но цели-тела нет (`sub_5B71F0` строит дескриптор из своего id): watched = стрелок.
        let watched = self.shot_camera_watched(shooter_index, None);
        if let Some(watched) = watched {
            self.build_camera_take(watched, shooter_index);
        }
        let Some(shooter_body) = self.try_body(shooter_index) else {
            // `"bad entity"` (`0x697B94`).
            return false;
        };
        // `sub_5B23E0` + `sub_4714D0`: `"no weapon or ammo"` (`0x697BB8`). Робот-ремонтник — машина `tech.txt`, разрешается через `tech_weapon`: строка `repair_bot` несёт `weapons/hcyber` и `24,energy`, поэтому ветка достижима на поставочных данных.
        let Some(mut loadout) = ShotLoadout::of(
            shooter_body,
            &self.level.item_tables,
            self.loaded_rounds_of(shooter_index),
        ) else {
            eprintln!(
                "kdrport level {}: body {shooter_index} holds no weapon (no weapon or ammo)",
                self.level.name
            );
            return false;
        };
        if shooter_body.is_vehicle {
            loadout.shell_radius = self.tech_shell_radius(&shooter_body.sys_name);
        }
        if !loadout.has_rounds() {
            eprintln!(
                "kdrport level {}: body {shooter_index}'s weapon is empty (no weapon or ammo)",
                self.level.name
            );
            return false;
        }
        let (weapon, fire_mode, rounds_spent) =
            (loadout.weapon, loadout.fire_mode, loadout.rounds_spent);
        let (mp_at_pull, muzzle) = (loadout.mp_at_pull, loadout.muzzle);
        // Шаги 1 и 2 `attack::resolve_pull` вручную: `shot::mp_cost` оценивает РЕЖИМ (для любого ствола и в очереди; отказа «режим недоступен» нет).
        let needed = shot::mp_cost(weapon, fire_mode, &self.level.unit_inv_extra());
        if needed > mp_at_pull {
            eprintln!(
                "kdrport level {}: body {shooter_index} has {mp_at_pull} MP, needs {needed}",
                self.level.name
            );
            return false;
        }
        // Третий шаг `sub_5283B0` — дальность машины (код `4`), после патронов и ОД, как у оригинала.
        if self
            .try_body(shooter_index)
            .is_some_and(|body| Self::machine_out_of_reach(body, aim))
        {
            eprintln!(
                "kdrport level {}: body {shooter_index} cannot reach the point (aiu_out_of_rng)",
                self.level.name
            );
            return false;
        }
        // Маска ШИРОКАЯ нарочно — порт-сторонний шаг «дойдёт ли пуля», как у [`Self::fire_between`]
        // (ближайший шаг движка — широкий луч `sub_51FFD0`, `0x3B0000`); узкая `0x10000` — только у
        // самой пули ([`Self::fire_one_bullet`]). ⚠️ `sub_5B5D60` («not safe shoot», `0x697BB8`)
        // кандидатов НЕ отбирает: берёт радиус оружия (`[ДИЗ 0x5B5DD4: mulss xmm0, [0x694AF0]]`),
        // место стрелка (`sub_546990`) и отвечает «нельзя», лишь когда радиус БОЛЬШЕ расстояния до
        // точки (`{ДИЗ 0x5B5E2E: comiss xmm1, xmm0; jbe → можно}`) — «не слишком ли близко».
        // Исключён один стрелок (цели нет); кандидаты по шагу 2 `sub_5B9540`.
        let bystanders: Vec<BodyCandidate> = self.line_bodies_for_shot(shooter_index, &[]);
        let lof = shot::line_of_fire(
            muzzle,
            Vec3::new(aim[0], aim[1], aim[2]),
            Some(&FireTrace::for_shot(
                &self.level,
                &self.objects,
                self.world.clock_seconds,
            )),
            &bystanders,
        );
        if !matches!(lof, shot::LineOfFire::Clear { .. }) {
            eprintln!(
                "kdrport level {}: shot {shooter_index} -> point blocked: {lof:?} (not safe shoot)",
                self.level.name
            );
            return false;
        }
        // Запись активности собирается до записи в тело: набор заимствует таблицы, а `try_body_mut` берёт сцену целиком.
        let active_shot = ActiveShot::new(
            shoot_activity::ShootActivity::new_at_point(shooter_index, aim, rounds_spent),
            &loadout,
            watched,
            self.burst_interval(&loadout),
        );
        if let Some(body) = self.try_body_mut(shooter_index) {
            body.current_mp = body.current_mp.map(|mp| mp - needed);
        }
        eprintln!(
            "kdrport level {}: SHOOT {shooter_index} -> point [{:.1}, {:.1}, {:.1}]: {rounds_spent} \
             round(s) of {fire_mode:?}, {needed} MP (camera={})",
            self.level.name,
            aim[0],
            aim[1],
            aim[2],
            if watched.is_some() {
                "follows"
            } else {
                "hidden"
            },
        );
        self.voices.begin_shot(shooter_index);
        self.note_activity_started(shooter_index);
        self.inflight.shot = Some(active_shot);
        // Телеметрия headless-прогона: выстрел в ТОЧКУ — цели-тела нет.
        self.note_trace(
            "shot_start",
            Some(shooter_index),
            None,
            format!(
                "rounds={rounds_spent} mode={fire_mode:?} point={:?}",
                [aim[0], aim[1], aim[2]]
            ),
        );
        self.invalidate_move_range();
        true
    }

    /// Один кадр [`CombatInFlight::shot`] — `sub_5BBE30`, слот 1 vtable `0x697ED4`; автомат —
    /// [`crate::logic::shoot_activity::ShootActivity`], здесь половина с уровнем: отвечает на три
    /// вопроса визитора, тикает, исполняет заказ. [`ShootOrder::Turn`] — `sub_547870`, разворот тем
    /// же [`crate::logic::movement::step_turn`]; [`ShootOrder::Play`] — слот 6 `GraphEntity`: код →
    /// строка `species/*.txt` ([`crate::logic::shoot_activity::anim_action`]), длина клипа —
    /// следующий дедлайн (так выстрел растягивается по кадрам); [`ShootOrder::FireOne`] —
    /// `sub_5BA800`, пуля в воздух; [`ShootOrder::GoHome`] — `sub_5475E0`. Затем применяется каждая
    /// пуля с прошедшим сроком ([`Self::apply_bullet_arrival`]) — `sub_5BA6B0` → `sub_5BA080`.
    /// ОТСТУПЛЕНИЕ: `GoHome` — no-op: выстрел тело не двигает, состояние `1` длится кадр.
    pub(in crate::level::scene) fn advance_active_shot(&mut self, dt: f32) {
        let Some((shooter, target)) = self
            .inflight
            .shot
            .as_ref()
            .map(|shot| (shot.activity.shooter, shot.activity.target))
        else {
            return;
        };
        // `sub_547630` / `sub_546BE0` — по собственным телам порта. ⚠️ Выстрел в ТОЧКУ отвечает без вопроса: `sub_5B71F0` строит дескриптор из id САМОГО стрелка (`0x5b72f0 push esi`), состояние `5` считает `atan2` тела минус само тело —
        // вырожденный случай, который `facing_from_body_to` уже отдаёт как `None`, а `is_turned_onto` читает как «нацелен». Подставь сюда ТОЧКУ — бот развернулся бы лицом к своим ногам, чего движок не заказывает.
        let (heading_to_target, turned_onto_target) = match target {
            ShootTarget::Body(index) => (
                self.facing_from_body_to(shooter, index),
                self.is_aimed_at(shooter, index),
            ),
            ShootTarget::Point(_) => (None, true),
        };
        let home = self
            .inflight
            .shot
            .as_ref()
            .map_or([0.0, 0.0], |shot| shot.home);
        let at_home = self.try_body(shooter).is_none_or(|placement| {
            let dx = placement.position[0] - home[0];
            let dy = placement.position[1] - home[1];
            dx * dx + dy * dy < shoot_activity::RETURN_TOLERANCE * shoot_activity::RETURN_TOLERANCE
        });
        let clock = self.world.clock_seconds;
        let Some(mut shot) = self.inflight.shot.take() else {
            return;
        };
        shot.activity.set_frame(shoot_activity::ShootFrame {
            clock,
            dt,
            heading_to_target,
            turned_onto_target,
            at_home,
        });
        let busy = shot.activity.tick();
        // Пуля, которая не вылетела, не играет клип отдачи: у оригинала `sub_5BC260` ставит бит `4` и клип `13` только после `sub_5BA800 != 0`; безпульный проход лишь сжигает счётчик очереди.
        let mut bullet_missed = false;
        for order in shot.activity.take_orders() {
            match order {
                ShootOrder::Turn { facing } => {
                    if let Some(placement) = self.try_body(shooter) {
                        let current = placement.facing_degrees.to_radians();
                        let (next, _) =
                            self.turn_step_as(shooter, current, facing, dt, shot.brawl_hidden);
                        // ⛔ Через шов ([`Self::set_body_facing`]): через этого писателя поворачивался дрон, стрелявший, будучи нарисован лицом в другую сторону.
                        self.set_body_facing(shooter, next);
                    }
                }
                ShootOrder::Play {
                    code,
                    sets_deadline,
                } => {
                    // Код без строки (`fldz` по умолчанию у `sub_545CF0`) ничего не играет и у оригинала отдаёт `0.0` — как дедлайн «действуй сразу».
                    if bullet_missed && code == shoot_activity::ANIM_FIRE {
                        bullet_missed = false;
                        continue;
                    }
                    let Some(action) = shoot_activity::anim_action(code) else {
                        if sets_deadline {
                            shot.activity.set_deadline(0.0);
                        }
                        continue;
                    };
                    // Жребий варианта крутится ЗДЕСЬ, один раз на заказ, тем же заходом `note_action_played`, что пишет реестр (+0x160 оригинала). Дедлайн меряется ИМЕННО выбранным клипом: у оригинала слот 6 — один вызов (анимация играет и тем же ответом ставит `+0x58`);
                    // `pool.first()` мерил бы не тот клип, если ячейка держит варианты разной длины. Ранний выход гейта (`idle::should_restart` == false — заказ не сменил движение) у оригинала возвращает ПЕРЕДАННЫЕ ЧАСЫ (`sub_448B40`): дедлайн clock+0, не длина чужого клипа.
                    let switches = self.world.entities.payload(shooter).is_none_or(|body| {
                        let current = body
                            .playing
                            .as_ref()
                            .map_or(SNAPSHOT_ACTION, |playing| playing.action());
                        crate::logic::idle::should_restart(current, action)
                    });
                    let clip = self.with_brawl_presentation(shot.brawl_hidden, |scene| {
                        scene.note_action_played(shooter, action)
                    });
                    if !shot.brawl_hidden {
                        self.outbox.shot = Some(ClipOrder {
                            body: shooter,
                            action,
                            clip,
                        });
                    }
                    if sets_deadline {
                        // {ДИЗ 0x448B40} `sub_448B40`: невидимое тело и мир под занавесом отвечают сроком `now`.
                        let seconds =
                            if switches && !shot.brawl_hidden && !self.body_acts_instantly(shooter)
                            {
                                clip.map_or(
                                    // Пустая ячейка: вариант выбирает сам инстанс (записанное расхождение) — прежняя оценка пула.
                                    self.anim_seconds(shooter, action),
                                    |clip| self.anim_seconds_for_clip(shooter, action, clip),
                                )
                            } else {
                                0.0
                            };
                        // {ВЫВ} Темп очереди — длина записи на пулю, клип отдачи обрезается следующей пулёй (отдача — разрез в `0.01` с, повтор разрешён `0x1C052`). Дизассемблер даёт срок = конец клипа (`sub_4566E0`), но так очередь из 12 пуль идёт втрое дольше своего звука — факт владельца: в оригинале звук, отдача и трассеры совпадают.
                        let seconds = match shot.burst_interval {
                            Some(interval) if code == shoot_activity::ANIM_FIRE => {
                                seconds.min(interval)
                            }
                            _ => seconds,
                        };
                        shot.activity.set_deadline(clock + seconds);
                    }
                }
                ShootOrder::FireOne => {
                    bullet_missed = !self.with_brawl_presentation(shot.brawl_hidden, |scene| {
                        scene.fire_one_bullet(&mut shot, clock)
                    });
                }
                // `sub_5475E0(entity, remembered cell)` — см. док метода.
                ShootOrder::GoHome => {}
            }
        }
        let hit_effect = shot.hit_effect.clone();
        let shell_blast = shot.shell_blast;
        // Окно «активность ещё жива»: убийство пулей происходит здесь, а `active_shot` на это время вынут; слушатель смерти спрашивает этот маркер (гейт `sub_633800(entity+48)` оригинала).
        self.inflight.arrivals_live = Some(shooter);
        // Хвост `sub_5BA080`: рассылка `sub_5BAF80` ПОСЛЕ урона, НА ПУЛЮ: событие `6` (выстрел произведён) с целью МЕНЕДЖЕРА — у порта промах летит «мимо всех» без цели, а груз оригинала несёт цель активности и в промахе
        // (`sub_5833B0` говорит «under fire» ЦЕЛИ выстрела, не результату); событие `1` (взрыв) с тем, КОГО догнала пуля (`0` на промахе, включая рассеянные «мимо всех»).
        let activity_target = match target {
            ShootTarget::Body(index) => Some(index),
            // Выстрел в точку имени цели не несёт (`sub_5B71F0`) — реплики «бьют по мне» не бывает.
            ShootTarget::Point(_) => None,
        };
        for hit in shot.activity.take_arrivals() {
            let hit_body = hit.outcome.hit.then_some(hit.target).flatten();
            let outer_aim = self.inflight.strike_aim.replace(activity_target);
            // Случайное попадание по отряду оставляем видимым, как и взрыв у его ног.
            let hidden = shot.brawl_hidden
                && !hit_body.is_some_and(|body| self.in_squad_word(body))
                && !shell_blast
                    .is_some_and(|blast| self.brawl_blast_reaches_squad(hit.point, blast.radius));
            self.with_brawl_presentation(hidden, |scene| {
                match shell_blast {
                    Some(template) => scene.shell_arrival(shooter, &hit, template, &hit_effect),
                    None => scene.apply_bullet_arrival(shooter, hit, &hit_effect),
                }
                scene.inflight.strike_aim = outer_aim;
                if let Some(aim) = activity_target {
                    scene.shoot_snd_player_under_fire(shooter, aim);
                } else {
                    scene.voices.record_shot_at_point(shooter);
                }
                scene.shoot_snd_player_explosion(shooter, hit_body, &hit_effect);
            });
        }
        self.inflight.arrivals_live = None;
        if busy {
            self.inflight.shot = Some(shot);
            return;
        }
        // Деструктор `ActivityStatusSender` (`sub_5C11D0`): код сущности `43` с грузом `{1}` — активность закончилась. Автомат `sub_583B20` считает ПРОМАХИ (выстрел по записанной цели без попадания); третий подряд — реплика «critical miss».
        self.with_brawl_presentation(shot.brawl_hidden, |scene| {
            scene.shoot_snd_player_activity_finished(shooter);
        });
        eprintln!(
            "kdrport level {}: SHOT DONE {shooter} -> {target:?} (camera={}, {} fired)",
            self.level.name,
            if shot.watched.is_some() {
                "follows"
            } else {
                "hidden"
            },
            if shot.activity.has_fired() {
                "something was"
            } else {
                "nothing"
            },
        );
        // Телеметрия headless-прогона: выстрел ЗАКОНЧИЛСЯ (активность отпустила сцену).
        self.note_trace(
            "shot_done",
            Some(shooter),
            match target {
                ShootTarget::Body(index) => Some(index),
                ShootTarget::Point(_) => None,
            },
            format!("fired={}", shot.activity.has_fired(),),
        );
        // Зона досягаемости оценена по бюджету до выстрела.
        self.invalidate_move_range();
    }

    /// `sub_5BA800` — ОДНА пуля покидает ствол. Всё, от чего зависит исход, решается ЗДЕСЬ, при спуске: трасса, бросок точности, бросок зоны, блок урона — через [`attack::resolve_pull`] со счётом ровно один; применение ждёт ([`Self::apply_bullet_arrival`]).
    /// Бюджет ОД резолверу — [`ActiveShot::mp_at_pull`], баланс, по которому оценён спуск: живой (уже списанный) отказал бы второй пуле очереди.
    /// ОТСТУПЛЕНИЕ: время прилёта = сами часы. Оригинал спрашивает его у слота 3 `EffectPlayer` (`rec[19] = slot3(from, to)`); какой плеер и какая скорость — UNRESOLVED. Вместо выдуманной скорости пуля берёт собственную другую ветку оригинала —
    /// `if (sub_4037C0() == 0) *((_DWORD *)rec + 19) = dword_70D960;` (когда эффекты выключены): прилёт на кадр после выстрела.
    /// `true` — пуля вылетела (патрон списан, запись в списке полёта); `false` — нет: `sub_5BA800` возвращает `0`, и активность не играет отдачу ([`Self::advance_active_shot`]).
    pub(in crate::level::scene) fn fire_one_bullet(
        &mut self,
        shot: &mut ActiveShot,
        clock: f32,
    ) -> bool {
        let shooter_index = shot.activity.shooter;
        let target_index = match shot.activity.target {
            ShootTarget::Body(index) => index,
            // Запись `sub_5B71F0` цели-сущности не называет — [`Self::fire_one_bullet_at_point`].
            ShootTarget::Point(point) => {
                return self.fire_one_bullet_at_point(shot, clock, point);
            }
        };
        let TracedBullet {
            bullet,
            line,
            muzzle,
            aim,
        } = match self.trace_first_bullet(shot, shooter_index, target_index) {
            Ok(traced) => traced,
            Err(Untraced::NoLineOfFire) => {
                self.refuse_line_of_fire(shot, shooter_index, target_index);
                return false;
            }
            Err(Untraced::NotFired) => return false,
        };
        self.release_round(shot, shooter_index, muzzle.into(), aim.into());
        // Щит ловит пулю ДО всех остальных исходов: хвост `sub_5208F0` перезаписывает результат трассы исходом `5`, что бы она нашла раньше ([`GameScene::shield_catching`]).
        if let Some(catch) = self.shield_catching(muzzle.into(), aim.into()) {
            let tracer = shot.trace_effect.clone();
            let arrive_at =
                self.shield_stops_bullet(&tracer, muzzle.into(), &catch, shot.round_blast);
            eprintln!(
                "kdrport level {}: bullet {shooter_index} -> {target_index} caught by a shield at \
                 [{:.1}, {:.1}, {:.1}] (исход 5) -- урон блоком пули в этой точке, патрон израсходован",
                self.level.name, catch.point[0], catch.point[1], catch.point[2],
            );
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at,
                target: None,
                point: catch.point,
                outcome: attack::BulletResolved {
                    roll: None,
                    accuracy_percent: bullet.accuracy_percent,
                    distance: bullet.distance,
                    hit: false,
                    zone: None,
                    damage: None,
                    reaction: None,
                },
            });
            return true;
        }
        // «Пуля в стену» при чистой линии кости: остаток — стена, которую линия кости не видит, но трасса резолвера видит. Такая пуля гибнет в стене: трасса до точки удара, звук, патрон израсходован, урона нет.
        if let shot::LineOfFire::BlockedByGeometry { point, .. } = line {
            let tracer = shot.trace_effect.clone();
            let arrive_at = self.play_tracer_effect(&tracer, muzzle.into(), point.to_array());
            eprintln!(
                "kdrport level {}: bullet {shooter_index} -> {target_index} died in the level \
                 geometry at [{:.1}, {:.1}, {:.1}] -- no damage, round spent",
                self.level.name, point[0], point[1], point[2],
            );
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at,
                target: None,
                point: point.to_array(),
                outcome: bullet,
            });
            return true;
        }
        let offset =
            self.pick_bullet_offset(shot, shooter_index, target_index, muzzle, aim, bullet.hit);
        // Пуля летит по ОТКЛОНЁННОМУ направлению, и исход пишет трасса этого луча, а не бросок: {ДИЗ 0x5BDF90} бросок (`var_25`) наружу не выходит, функция отдаёт только вектор; {ДИЗ 0x5BDCA0} вектор уходит в `sub_5BDE90` (маска `0x80`), `sub_5BA080` ветвится по коду трассы (`rec+0x50`), код `3` — урон телу `rec+0x3C` без броска.
        // Удачный бросок, чей луч ближайшим встретил цель, — попадание с уже снятым блоком урона; луч, упёршийся в другое тело (или неудачный бросок в саму цель — вплотную к машине все восемь кандидатов бьют в неё), — попадание по ЗАДЕТОМУ ([`Self::bullet_into_victim`]); ни во что — промах, пуля кончается там, где кончилась трасса.
        let end = offset
            .map(|offset| self.bullet_trace_end(shooter_index, muzzle, aim - muzzle + offset));
        let (bullet, stray_target) = match end.as_ref().and_then(|end| end.body) {
            Some((victim, _)) if bullet.hit && victim == target_index => (bullet, None),
            Some((victim, distance)) => {
                self.bullet_into_victim(shot, shooter_index, muzzle, victim, distance, bullet)
            }
            None => (
                attack::BulletResolved {
                    hit: false,
                    zone: None,
                    damage: None,
                    reaction: None,
                    ..bullet
                },
                None,
            ),
        };

        // «Исход 4»: трасса ловит меш целого destructible-объекта ДО тела ({ДИЗ} «4 = именованный
        // объект»): СТЕКЛО ломается ([`Self::destroy_object`], точка пересечения — точка удара),
        // урон не наносится, пуля израсходована. ОТСТУПЛЕНИЕ: линия огня исход 4 не различает —
        // перехват только у летящей пули. Трассер (`EffectPlayer` слот 3, `sub_5BA690`) идёт ПОСЛЕ
        // выбора тела и перехвата — к ФАКТИЧЕСКОМУ концу трассы ({ПСК sub_5BA230}: `rec[0..2]` — конец
        // трассы `sub_5BDE90`, `rec[3..5]` — дуло; слот 3 зовётся с ними). Тем же вызовом
        // (`sub_49F010`, §6.1) снимается АБСОЛЮТНОЕ время прилёта (поле `+0x4C`, `now` не
        // прибавляется; нет слоя — 0).
        let tracer = shot.trace_effect.clone();
        // Без направления (прицел вдоль оси X у промаха) трассы нет — пуля рисуется в прицел.
        let end_point = end.as_ref().map_or(aim, |end| end.point);
        // Конец трассы может лежать НА поверхности стекла: отрезок для перехвата чуть длиннее.
        let glass_to = (end_point + (end_point - muzzle).normalize_or_zero() * 0.05).to_array();
        let glass = self.destructible_mesh_hit(muzzle.into(), glass_to);
        let aim_point = end_point.to_array();
        let tracer_to = glass.as_ref().map_or(aim_point, |(_, point)| *point);
        let arrive_at = self.play_tracer_effect(&tracer, muzzle.into(), tracer_to);
        if let Some((name, point)) = glass {
            eprintln!(
                "kdrport level {}: bullet {shooter_index} -> {target_index} caught by object \
                 {name:?} (исход 4) at [{:.1}, {:.1}, {:.1}] -- тело без урона, пуля израсходована",
                self.level.name, point[0], point[1], point[2],
            );
            self.destroy_object(&name, "bullet", Some(point));
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at,
                target: None,
                point,
                outcome: attack::BulletResolved {
                    roll: None,
                    accuracy_percent: bullet.accuracy_percent,
                    distance: bullet.distance,
                    hit: false,
                    zone: None,
                    damage: None,
                    reaction: None,
                },
            });
            return true;
        }

        shot.activity.push_bullet(shoot_activity::PendingHit {
            arrive_at,
            target: stray_target.or(Some(target_index)),
            // Точка прилёта — конец трассы: прицел у попадания, у промаха — где отклонённый луч упёрся в тело, геометрию или кончился (у снаряда с радиусом там и взрыв).
            point: aim_point,
            outcome: bullet,
        });
        true
    }

    /// Интервал между пулями очереди: длина записи `autoshot_sound` на число пуль ({ВЫВ}; `*_as.wav` записан на всю очередь — Mark8_as: 12 пуль за 1.17 с, Penta2_as: 7 за 0.74 с). `None` — не очередь, одна пуля или записи нет в паках.
    fn burst_interval(&self, loadout: &ShotLoadout<'_>) -> Option<f32> {
        if loadout.fire_mode != accuracy::FireMode::Autoshot || loadout.rounds_spent < 2 {
            return None;
        }
        let bytes = self
            .level
            .assets
            .read_bytes(&sound::variant_path(&loadout.shot_sound))?;
        let seconds = sound::wav_seconds(&bytes)?;
        (seconds > 0.0).then(|| seconds / loadout.rounds_spent as f32)
    }

    /// Общая половина обеих пуль: звук выстрела ствола в точке дула (3-D группа одноразовых) и списание патрона. Звук один на спуск, до исхода — для точечного выстрела тоже (это делает робота-ремонтника слышимым).
    fn release_round(
        &mut self,
        shot: &mut ActiveShot,
        shooter_index: usize,
        muzzle: [f32; 3],
        aim: [f32; 3],
    ) {
        // `sub_5BA440` — слот 2 `EffectPlayer`; `sub_5BA230` зовёт его на КАЖДОЙ пуле (`rec[14]` свежей записи `sub_5B9AA0` всегда `0`, `++` даёт `1`), а звук внутри слота 5. {ДИЗ sub_5BA9C0} режим `2` (очередь) строит `SingleShotEffectPlayer`, чей слот 5 `sub_5BA650` пускает звук только при `this[7]++ == 0` — раз на очередь; любой другой режим — `UsualEffectPlayer`, слот 5 `sub_5BA680` без счётчика: звук `shot_sound` на каждой пуле.
        // `ShootManagerDetails::AmmoDec` — раз на `sub_5BA800`: очередь списывает ровно столько патронов, сколько разрешает пуль, по построению.
        let first_pass = !shot.sound_started || shot.fire_mode != accuracy::FireMode::Autoshot;
        shot.sound_started = true;
        // {ДИЗ 0x5BA230} слот 2 игрока эффектов (звук и вспышка первой пули) живёт в той же ветке `sub_4037C0() != 0`, что трассер: под занавесом выстрел беззвучен.
        let visible = !self.inflight.brawl_presentation_hidden && self.world_is_drawn();
        if first_pass && !shot.shot_sound.is_empty() && visible {
            let variant = sound::variant_path(&shot.shot_sound);
            self.audio
                .sound
                .emit_at(sound::GROUP_ONETIME, &variant, muzzle);
        }
        // {ДИЗ sub_5BA440} Слот 2 игрока эффектов: вспышка дула по двухточечной `play` (`sub_546DD0` → `sub_49BF30`) от дула к концу пути пули. Как и вся картинка выстрела, только под поднятым занавесом (`sub_4037C0`).
        // Слот 2 зовёт слот 5 стрелка на каждой пуле, есть вспышка или нет: у машины это переключает флаг костей дула ([`Self::flash_muzzle`]).
        let flash_at = visible.then(|| self.flash_muzzle(shooter_index, Vec3::from_array(muzzle)));
        if let Some(flash_at) = flash_at.filter(|_| !shot.flash_effect.is_empty()) {
            let clock = self.world.clock_seconds;
            self.audio.effects.play_two_point(
                &self.audio.effect_table,
                &shot.flash_effect,
                flash_at.to_array(),
                aim,
                clock,
            );
        }
        if let Some(slot) = shot.weapon_slot {
            if let Some(body) = self.try_body_mut(shooter_index) {
                carried::spend_rounds(&mut body.inventory, slot, 1);
            }
        } else if let Some(ammo) = self.machine_ammo_of(shooter_index) {
            // {ДИЗ sub_5BA800 → AmmoDec (sub_5BA990) → sub_51FA60}: у машины тот же один патрон на пулю, из остатка тела, с зажимом нулём.
            self.inflight
                .machine_ammo
                .insert(shooter_index, (ammo - 1).max(0));
        }
    }

    /// `sub_5BA800` для выстрела в ТОЧКУ — тот же вызов на записи без цели. `sub_5BA800` на дескрипторе не ветвится: уменьшает `mgr+68`, копирует структуру прицела (`sub_5B9AA0`), отдаёт `sub_5BA230` (трассирует, заполняет 92-байтную запись, кладёт в список летящих)
    /// и гонит `ShootManagerDetails::AmmoDec`, если не поднят `mgr+104`; `0x10085` не несёт `0x40000`, так что точечный выстрел тратит патроны как любой — всё воспроизведено.
    /// НЕ воспроизведён исход: `sub_5BA230` пишет код в `rec+80`, `sub_5BA080` ветвится по шести веткам, каждая зовёт слот синглтона `sub_5228E0()` С целью-сущностью; цели нет, а какой из шести кодов даёт трасса, кончающаяся в клетке самого стрелка, — UNRESOLVED.
    /// ОТСТУПЛЕНИЕ: пуля в воздухе с исходом, ничего не задевающим, и при прилёте ничего не применяется. ⚠️ Из генератора тоже ничего не тянется: оригинал бросает (`sub_5BDF90` внутри трейса), и порт, потребивший жребий, и порт, не потребивший, оба неверны;
    /// «не тянуть» — тот, что не сдвигает молча бросок каждого ПОСЛЕДУЮЩЕГО выстрела на выдуманную величину.
    pub(in crate::level::scene) fn fire_one_bullet_at_point(
        &mut self,
        shot: &mut ActiveShot,
        clock: f32,
        point: [f32; 3],
    ) -> bool {
        let shooter_index = shot.activity.shooter;
        let Some(muzzle) = self.body_aim_point(shooter_index) else {
            return false;
        };
        self.release_round(shot, shooter_index, muzzle, point);
        // Тот же перехват щитом, что у выстрела по телу.
        if let Some(catch) = self.shield_catching(muzzle, point) {
            let tracer = shot.trace_effect.clone();
            let arrive_at = self.shield_stops_bullet(&tracer, muzzle, &catch, shot.round_blast);
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at,
                target: None,
                point: catch.point,
                outcome: attack::BulletResolved {
                    roll: None,
                    accuracy_percent: 0,
                    distance: 0.0,
                    hit: false,
                    zone: None,
                    damage: None,
                    reaction: None,
                },
            });
            return true;
        }
        eprintln!(
            "kdrport level {}: bullet {shooter_index} -> point [{:.1}, {:.1}, {:.1}] (no target \
             entity: sub_5B71F0's descriptor names the shooter)",
            self.level.name, point[0], point[1], point[2],
        );
        // «Исход 4»: тот же перехват мешем, что у выстрела по телу — сегмент дуло → точка прицела, ближайший целый destructible ДО точки; пуля израсходована стеклом: прилёт переносится в ТОЧКУ ПЕРЕСЕЧЕНИЯ.
        if let Some((name, hit_point)) = self.destructible_mesh_hit(muzzle, point) {
            eprintln!(
                "kdrport level {}: bullet {shooter_index} -> point caught by object {name:?} \
                 (исход 4) at [{:.1}, {:.1}, {:.1}]",
                self.level.name, hit_point[0], hit_point[1], hit_point[2],
            );
            self.destroy_object(&name, "bullet", Some(hit_point));
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at: clock,
                target: None,
                point: hit_point,
                outcome: attack::BulletResolved {
                    roll: None,
                    accuracy_percent: 0,
                    distance: 0.0,
                    hit: false,
                    zone: None,
                    damage: None,
                    reaction: None,
                },
            });
            return true;
        }
        shot.activity.push_bullet(shoot_activity::PendingHit {
            arrive_at: clock,
            target: None,
            // Точка прилёта — сама точка прицела: сюда пуля трассируется у оригинала и здесь её ловит разрушаемый объект (`apply_bullet_arrival`).
            point,
            outcome: attack::BulletResolved {
                roll: None,
                // У точечного выстрела нет цели для броска; числа — заглушки, которых путь прилёта не читает (`target: None` возвращается до лога).
                accuracy_percent: 0,
                distance: 0.0,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            },
        });
        true
    }
}

/// Тело, отыгрывающее спуск — `ShootActivity` порта плюс несколько фактов сцены, по которым оценён один спуск. Автомат — в [`crate::logic::shoot_activity`] (про инвентари и таблицы не знает);
/// всё, что сцене помнить МЕЖДУ кадрами одного спуска — здесь, намеренно снимком: оригинал оценивает спуск один раз (точность идёт в `+0x58` менеджера, каждая пуля сравнивается с тем же словом) и затем тратит.
pub(in crate::level::scene) struct ActiveShot {
    /// Автомат; `shooter`/`target` живут на нём, рассинхрона нет.
    pub(in crate::level::scene) activity: shoot_activity::ShootActivity,
    /// В каком слоте инвентаря магазин для списания; `None` у машины, чьё орудие — строка `tech.txt`, а не предмет в руках (контракт `carried::armed_slot`). Один патрон на пулю — `ShootManagerDetails::AmmoDec` изнутри `sub_5BA800`.
    pub(in crate::level::scene) weapon_slot: Option<usize>,
    /// Режим, в котором начат спуск ([`PopulationPlacement::fire_mode`]).
    pub(in crate::level::scene) fire_mode: accuracy::FireMode,
    /// Баланс ОД стрелка В МОМЕНТ оценки спуска, до списания. Каждый покулевой [`attack::resolve_pull`] получает его, а не живой баланс: цена — свойство СПУСКА (оригинал платит один раз и не переспрашивает), а повторная проверка по уже списанному отказала бы второй пуле каждой очереди, стоившей телу весь бюджет.
    pub(in crate::level::scene) mp_at_pull: i32,
    /// `sub_546900(shooter, ...)`: клетка, ИЗ которой стреляли, запоминается на фабрике и возвращается в состоянии `1`. Мировая позиция: её сравнивает `sub_546BE0` (квадрат плоской дистанции против `RETURN_TOLERANCE`).
    pub(in crate::level::scene) home: [f32; 2],
    /// `hit_effect` из `ammunition.txt` (или строки машины), разрешённый один раз на фабрике — `items::hit_effect_at_impact`.
    pub(in crate::level::scene) hit_effect: String,
    /// `trace_effect` из `ammunition.txt`, разрешённый тем же вызовом фабрики. Оригинал берёт обе строки сразу (`ShootManager::init`, `sub_5BA9C0`, строит `UsualEffectPlayer`: `+4` = `item+140` = `hit_effect`, `+16` = `item+152` = `trace_effect`);
    /// порядок в структуре ОБРАТЕН порядку колонок — ровно та пара, которую порт может молча поменять местами и рисовать трассер в точке удара.
    pub(in crate::level::scene) trace_effect: String,
    /// Вспышка дула: `flash_effect_name` ствола (`weapons.txt`) или `flash_effect` машины (`tech.txt`) — {ДИЗ sub_5BA440} слот 2 игрока эффектов, на КАЖДОЙ пуле (запись пули свежая, `rec[14]` каждый раз `1`).
    pub(in crate::level::scene) flash_effect: String,
    /// `shot_sound`/`autoshot_sound` из `weapons.txt` по [`Self::fire_mode`] на фабрике.
    pub(in crate::level::scene) shot_sound: String,
    /// Звук спуска уже запущен. Очередь (`Autoshot`) играет его один раз на первой пуле; остальные режимы — на каждой пуле ([`GameScene::release_round`]).
    pub(in crate::level::scene) sound_started: bool,
    /// Интервал между пулями очереди, секунды: длина записи `autoshot_sound`, делённая на число пуль ({ВЫВ}, [`GameScene::burst_interval`]). `None` — не очередь или записи нет: темп задаёт клип отдачи.
    pub(in crate::level::scene) burst_interval: Option<f32>,
    /// Кого смотрит камера, пока идёт выстрел — ответ слота 7 `CameramanImp` (`sub_52AD60`, `Self::shot_camera_watched`). Обычно ЦЕЛЬ; `None` — слот ответил `nullptr` (гейт маски либо shoot-чекбоксы), выстрел играется за кадром.
    pub(in crate::level::scene) watched: Option<usize>,
    /// Сколько ОД списано со стрелка на спуске ([`GameScene::fire_between`]): возвращается, если очередь оборвана отказом линии стрельбы, — у оригинала ОД платит `UpdateMPDrv` на хвосте активности, и только когда пуля вылетела.
    pub(in crate::level::scene) mp_paid: i32,
    /// Взрыв, который несёт каждая пуля этого спуска (радиус патрона от `0.2`, [`explosion::Blast::from_shell`]); точка — на прилёте. `None` — обычная пуля, прямое попадание.
    pub(in crate::level::scene) shell_blast: Option<explosion::Blast>,
    /// Блок урона той же пули без порога `0.2` ([`explosion::Blast::from_round`]): им бьёт пуля, упёршаяся в щит (исход `5`), в точке на стенке. `None` — радиус ноль.
    pub(in crate::level::scene) round_blast: Option<explosion::Blast>,
    /// YOLO «не показывать бой ИИ с ИИ»: клипы и доворот стрелка со сроком «сейчас», как у ненарисованного тела ([`GameScene::ai_brawl_hidden_strike`]). Выключено — всегда `false`.
    pub(in crate::level::scene) brawl_hidden: bool,
}

impl ActiveShot {
    /// Запись активности по набору стрелка ([`ShotLoadout`]) и слоту камеры; строки набора копируются, набор остаётся у фабрики для её строки лога.
    pub(in crate::level::scene) fn new(
        activity: shoot_activity::ShootActivity,
        loadout: &ShotLoadout<'_>,
        watched: Option<usize>,
        burst_interval: Option<f32>,
    ) -> Self {
        Self {
            activity,
            weapon_slot: loadout.weapon_slot,
            fire_mode: loadout.fire_mode,
            mp_at_pull: loadout.mp_at_pull,
            home: loadout.home,
            hit_effect: loadout.hit_effect.clone(),
            trace_effect: loadout.trace_effect.clone(),
            flash_effect: loadout.weapon.flash_effect_name.clone(),
            shot_sound: loadout.shot_sound.clone(),
            sound_started: false,
            burst_interval,
            watched,
            mp_paid: 0,
            brawl_hidden: false,
            round_blast: explosion::Blast::from_round(
                loadout.weapon,
                loadout.ammo,
                loadout.shell_radius,
                [0.0; 3],
            ),
            shell_blast: match loadout.ammo {
                Some(ammo) => explosion::Blast::from_shell(loadout.weapon, ammo, [0.0; 3]),
                // Машина без патрона: радиус — её колонка `radius` (`sub_5BABF0`).
                None => explosion::Blast::from_machine_shell(
                    loadout.weapon,
                    loadout.shell_radius,
                    [0.0; 3],
                ),
            },
        }
    }
}

/// Что спуск снимает со стрелка до первого отказа: оружие и патрон, магазин, режим, число пуль, строки эффектов и звука, клетка «дома», баланс ОД и дуло. Общий вход обеих фабрик выстрела ([`GameScene::fire_between`], [`GameScene::shoot_at_point`]); ничего не логирует и не отказывает сам — отказы, их тексты и порядок (у выстрела по телу между оружием и магазином стоит проверка пула цели) остаются у вызывающих.
pub(in crate::level::scene) struct ShotLoadout<'a> {
    pub(in crate::level::scene) weapon: &'a crate::logic::items::WeaponInfo,
    pub(in crate::level::scene) ammo: Option<&'a crate::logic::items::AmmoInfo>,
    /// Магазин: `None` у машины (её орудие — строка `tech.txt`, не предмет инвентаря; `AmmoDec` оригинала достаёт магазин ЧЕРЕЗ держимый предмет), тело без предмета патрон не платит.
    pub(in crate::level::scene) weapon_slot: Option<usize>,
    pub(in crate::level::scene) loaded: Option<i32>,
    /// Режим, на котором стоит это тело ([`PopulationPlacement::fire_mode`]), а не литерал `Aimed`.
    pub(in crate::level::scene) fire_mode: accuracy::FireMode,
    /// `sub_537FF0(weapon, mode)` — `mgr+68`, ЕДИНСТВЕННОЕ, что решает, сколько пуль несёт спуск, а значит сколько проходов состояния 13 делает активность.
    pub(in crate::level::scene) rounds_spent: i32,
    /// Разрешается по поставочным таблицам и владеется: какой из двух источников отвечает — `items::hit_effect_at_impact`.
    pub(in crate::level::scene) hit_effect: String,
    /// Вторая строка той же пары: `ShootManager::init` берёт их ОДНИМ вызовом. У ствола колонки трассера нет — источник один, патрон.
    pub(in crate::level::scene) trace_effect: String,
    /// `autoshot_sound` — отдельная поставочная колонка, не тот же файл под другим именем.
    pub(in crate::level::scene) shot_sound: String,
    /// `sub_546900(shooter, this+4)`: клетка, ИЗ которой стреляют, запоминается сейчас и возвращается в состоянии `1`.
    pub(in crate::level::scene) home: [f32; 2],
    pub(in crate::level::scene) mp_at_pull: i32,
    /// Ствол и прицел на высоте глаз — той же точке, между которой уже трассирует видимость; кости ствола у порта нет, `shot_bone` — открытый долг разведки.
    pub(in crate::level::scene) muzzle: Vec3,
    /// Радиус снаряда машины (`tech.txt`, `radius`): `0.0` у человека (его радиус — на патроне).
    pub(in crate::level::scene) shell_radius: f32,
}

impl GameScene {
    /// Радиус взрыва снаряда машины — колонка `radius` её строки `tech.txt` ({ДИЗ sub_5BABF0}: `this+28` записи выстрела = `sub_516350(tech)`). Таблица читается один раз на сцену; нет строки или таблица не прочиталась — `0.0` (обычная пуля).
    pub(in crate::level::scene) fn tech_shell_radius(&self, sys_name: &str) -> f32 {
        self.level
            .tech_shell_radii
            .get_or_init(|| {
                crate::logic::people::PeopleTables::load(&self.level.assets)
                    .map(|people| {
                        people
                            .tech
                            .values()
                            .map(|tech| (tech.sys_name.clone(), tech.radius))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .get(sys_name)
            .copied()
            .unwrap_or(0.0)
    }
}

impl GameScene {
    /// Остаток патронов машины `index` — `VehicleContext+0x44` оригинала: записанный стрельбой ([`CombatInFlight::machine_ammo`]) либо начальный, колонка `shots` строки `tech.txt` ({ДИЗ sub_512240}: `this[17] = tech[+0x68]`). `None` — не машина с оружием: счёта нет, патронов хватает.
    #[must_use]
    pub(in crate::level::scene) fn machine_ammo_of(&self, index: usize) -> Option<i32> {
        let body = self.try_body(index)?;
        if !body.is_vehicle || body.tech_weapon.is_none() {
            return None;
        }
        if let Some(&ammo) = self.inflight.machine_ammo.get(&index) {
            return Some(ammo);
        }
        self.level
            .tech_shots
            .get_or_init(|| {
                crate::logic::people::PeopleTables::load(&self.level.assets)
                    .map(|people| {
                        people
                            .tech
                            .values()
                            .map(|tech| (tech.sys_name.clone(), tech.shots))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .get(&body.sys_name)
            .copied()
    }

    /// Может ли тело `index` надеть скафандр — `sub_514BA0` = колонка `can_use_scuba` его строки `people.txt` (вход [`crate::logic::slots::Taker::can_use_scuba`]). Нет строки (машина, торговец) — `false`.
    #[must_use]
    pub(in crate::level::scene) fn can_use_scuba_of(&self, index: usize) -> bool {
        let Some(body) = self.try_body(index) else {
            return false;
        };
        self.level
            .people_scuba
            .get_or_init(|| {
                crate::logic::people::PeopleTables::load(&self.level.assets)
                    .map(|people| {
                        people
                            .people
                            .values()
                            .filter(|person| person.can_use_scuba)
                            .map(|person| person.sys_name.clone())
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .contains(&body.sys_name)
    }

    /// Сколько патронов у ствола тела `index` — то, что `sub_5BABF0`/`sub_5283B0` читают как `sub_516C60`: у человека счёт магазина активного оружия ([`Self::active_weapon_slot_of`]), у машины — её остаток ([`Self::machine_ammo_of`]). `None` — не ведётся (нет оружия, неотслеживаемый ствол): патронов хватает ([`shot::has_rounds`]).
    #[must_use]
    pub(in crate::level::scene) fn loaded_rounds_of(&self, index: usize) -> Option<i32> {
        let body = self.try_body(index)?;
        if body.is_vehicle {
            return self.machine_ammo_of(index);
        }
        Self::active_weapon_slot_of(body, &self.level.item_tables)
            .and_then(|(_slot, rounds)| rounds)
    }
}

impl<'a> ShotLoadout<'a> {
    /// Набор по телу стрелка; `None` — у тела нет оружия (поиск общий для обоих видов тел — [`GameScene::body_weapon`]).
    pub(in crate::level::scene) fn of(
        body: &'a PopulationPlacement,
        tables: &'a ItemTables,
        loaded: Option<i32>,
    ) -> Option<Self> {
        let (weapon, ammo) = GameScene::body_weapon(body, tables)?;
        let weapon_slot = GameScene::active_weapon_slot_of(body, tables).map(|(slot, _)| slot);
        let fire_mode = body.fire_mode;
        let shot_sound = match fire_mode {
            accuracy::FireMode::Autoshot => weapon.autoshot_sound.clone(),
            accuracy::FireMode::Aimed | accuracy::FireMode::Snapshot => weapon.shot_sound.clone(),
        };
        Some(Self {
            weapon,
            ammo,
            weapon_slot,
            loaded,
            fire_mode,
            rounds_spent: shot::rounds_per_pull(weapon, fire_mode, loaded),
            hit_effect: crate::logic::items::hit_effect_at_impact(&body.tech_hit_effect, ammo)
                .to_owned(),
            // Машина без патрона берёт трассер из своей строки `tech.txt`; пустой он давал выстрел без видимого луча.
            trace_effect: ammo.map_or_else(
                || body.tech_trace_effect.clone(),
                |ammo| ammo.trace_effect.clone(),
            ),
            shot_sound,
            shell_radius: 0.0,
            home: [body.position[0], body.position[1]],
            mp_at_pull: body.current_mp.unwrap_or(0),
            muzzle: Vec3::new(
                body.position[0],
                body.position[1],
                vision::eye_height(body.position[2], body.stance == movepoints::Stance::Crouch),
            ),
        })
    }

    /// Не пустой ли магазин: пустой не стреляет, что бы ни говорил счёт режима ([`shot::has_rounds`]).
    pub(in crate::level::scene) fn has_rounds(&self) -> bool {
        shot::has_rounds(self.loaded)
    }
}

/// Факты одного прицелившегося выстрела — что показывает курсор `Attack` и чем гейтится клик ([`GameScene::fire_between`] ≙ `sub_5B7360`).
pub(in crate::level::scene) struct ShotProbe {
    /// Цена СПУСКА курка (`shot::mp_cost` — за очередь, не за пулю).
    pub(in crate::level::scene) mp_cost: i32,
    /// Длина чистой линии огня, мировые единицы (`sub_5B9540`, distance).
    pub(in crate::level::scene) distance: f32,
    /// `accuracy::shot_accuracy` — вероятность попадания, целые проценты.
    pub(in crate::level::scene) accuracy_percent: i32,
}

/// Почему [`GameScene::price_shot`] не дал чисел. Отказы, чью строку курсора образ НЕ показывает, схлопнуты в [`ShotProbeRefusal::NothingToDo`] — подсказка молчит, как молчал бы оригинал (для них читаны только голос/лента).
pub(in crate::level::scene) enum ShotProbeRefusal {
    /// Пустой магазин — красная строка `aiu_no_ammo` «Магазин пуст» (`sub_528330`, код `1`).
    NoAmmo,
    /// МП меньше цены режима — красная строка `gf_no_mps` («не хватает ходов!»; тот же предикат, что гейт 5 курсора взлома: `mp(actor) >= cost || sub_5C3800()`).
    NoMovePoints,
    /// Цель машины дальше колонки `range` её строки `tech.txt` — красная строка `aiu_out_of_rng` (`sub_5283B0`, код `4`).
    OutOfRange,
    /// Самострел, мёртвые тела, нет оружия/пула, недоступный режим, перекрытая линия огня — строки отказа в образе не восстановлено, подсказка не врёт числом.
    NothingToDo,
}
