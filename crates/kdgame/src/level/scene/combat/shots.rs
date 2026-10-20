//! Бой: выстрелы, цена, трассы пуль.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;
use crate::logic::unit_inv::UnitInv;
use std::ops::ControlFlow;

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

    /// Мировая матрица кости ЖИВОЙ позы тела `body` (`objWorld ∘ boneMatrix`); `None` — тела нет в популяции рендера или оно ещё не позировано (безоконный прогон, первый кадр).
    pub(in crate::level::scene) fn shot_bone_world(
        &self,
        body: usize,
        bone: &str,
    ) -> Option<glam::Mat4> {
        let drawn = self.drawn_body(body)?;
        self.world.gpu.as_ref()?.character_bone_world(drawn, bone)
    }

    /// Точка вылета пули — дуло, а не голова. `sub_5BA800` на КАЖДОЙ пуле зовёт слот 5 стрелка с `barrel` оружия и кладёт ответ в `mgr+12` — точку, из которой идут проверка линии, трасса пули и трассер ({ДИЗ 0x5BA843..0x5BA852}: `lea esi,[edi+0xC]; push esi; lea eax,[edi+0x38]; push eax; call 0x5466E0`;
    /// `mgr+0x38` — столбец `barrel` оружия, `ShootManagerDetails::Initializer` `sub_5BA9C0` кладёт его через `sub_537840`). Слот 5 человека — `sub_444CB0`: кость `Bip01 R Hand`, точка через матрицу кости, затем мировую ([`shot::muzzle_world`]); слот 5 машины — `sub_444DC0`: кость под флагом `Vehicle+0x3E0` из пары `Bone one`/`Bone two` строки `vehicle.txt`, точка ноль, то есть начало кости ([`crate::logic::vehicle_muzzle`]).
    /// Здесь — ПОДСМОТР без переключения флага (подсказка, отладка); настоящий вызов пули — [`Self::fire_bullet_muzzle`].
    /// ЗАПАСНОЙ путь — высота глаз ([`vision::eye_height`]), где раньше стартовали все пули: безоконный прогон и тело, ещё не позированное, кости не имеют {ВЫВ}. У оригинала при отсутствии кости ответ — нулевой вектор (`sub_444CB0` обнуляет выход), порт берёт глаз, а не начало мира.
    pub(in crate::level::scene) fn bullet_muzzle(
        &self,
        shooter: usize,
        barrel: Option<[f32; 3]>,
    ) -> Vec3 {
        let Some(body) = self.try_body(shooter) else {
            return Vec3::ZERO;
        };
        let vehicle_bone = body.is_vehicle.then(|| {
            let cycle = self.muzzle_cycle(shooter);
            self.vehicle_muzzles(shooter)
                .map(|row| row.bones[usize::from(cycle.0)].clone())
                .unwrap_or_else(|| body.muzzle_bone.clone())
        });
        let (bone, local) = match &vehicle_bone {
            Some(bone) => (bone.as_str(), Vec3::ZERO),
            None => (
                crate::model::attachment::HELD_ITEM_BONE,
                barrel.map_or(Vec3::ZERO, Vec3::from_array),
            ),
        };
        if !bone.is_empty() {
            if let Some(attachment) = self.shot_bone_world(shooter, bone) {
                // Матрица кости уже содержит мировую матрицу тела: две матрицы оригинала (кость, затем тело) сложены в одну.
                return shot::muzzle_world(glam::Mat4::IDENTITY, attachment, local);
            }
        }
        Vec3::new(
            body.position[0],
            body.position[1],
            vision::eye_height(body.position[2], body.stance == movepoints::Stance::Crouch),
        )
    }

    /// Вызов слота 5 пулей (`sub_5BA800`): точка [`Self::bullet_muzzle`], затем у машины флаг `Vehicle+0x3E0` переключается, если кость нашлась ({ДИЗ 0x444E2E} `xor [esi+3E0h], 1`).
    pub(in crate::level::scene) fn fire_bullet_muzzle(
        &self,
        shooter: usize,
        barrel: Option<[f32; 3]>,
    ) -> Vec3 {
        let point = self.bullet_muzzle(shooter, barrel);
        self.call_vehicle_muzzle(shooter, false);
        point
    }

    /// Две кости дула и вызов гильзы машины `shooter` по её `sys_name` ([`LevelData::vehicle_muzzles`]); `None` — не машина или строки нет.
    pub(in crate::level::scene) fn vehicle_muzzles(
        &self,
        shooter: usize,
    ) -> Option<&crate::logic::vehicle_muzzle::VehicleMuzzles> {
        let body = self.try_body(shooter)?;
        if !body.is_vehicle {
            return None;
        }
        let rows = self.level.vehicle_muzzles.get_or_init(|| {
            crate::logic::people::PeopleTables::load(&self.level.assets)
                .map(|people| {
                    people
                        .tech
                        .values()
                        .filter_map(|tech| {
                            people.vehicle_of(tech).map(|vehicle| {
                                (
                                    tech.sys_name.clone(),
                                    crate::logic::vehicle_muzzle::VehicleMuzzles::new(
                                        &vehicle.bone_one,
                                        &vehicle.bone_two,
                                        &tech.shells_effect,
                                    ),
                                )
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        });
        rows.get(&body.sys_name)
    }

    /// Флаг `Vehicle+0x3E0` машины `shooter` ([`CombatInFlight::muzzle_cycles`]); нет записи — первая кость.
    pub(in crate::level::scene) fn muzzle_cycle(
        &self,
        shooter: usize,
    ) -> crate::logic::vehicle_muzzle::MuzzleCycle {
        self.inflight
            .muzzle_cycles
            .borrow()
            .get(&shooter)
            .copied()
            .unwrap_or_default()
    }

    /// Нашлась ли кость `bone` в скелете машины (`sub_4557A0 >= 0`). Без позы (безоконный прогон, тело ещё не нарисовано) скелет не спросить — кость поставки считается найденной {ВЫВ}.
    fn muzzle_bone_found(&self, shooter: usize, bone: &str) -> bool {
        let posed = self.world.gpu.is_some() && self.drawn_body(shooter).is_some();
        !posed || self.shot_bone_world(shooter, bone).is_some()
    }

    /// Вызов(ы) слота 5 машины с переключением флага: `effects == false` — пуля (`sub_5BA800`), `true` — слот 2 игрока эффектов (`sub_5BA440`: вспышка, затем гильза `sub_5BA3B0`). Ответ — кость пули или вспышки; `None` — не машина или кости нет.
    fn call_vehicle_muzzle(&self, shooter: usize, effects: bool) -> Option<String> {
        let row = self.vehicle_muzzles(shooter)?;
        let mut cycle = self.muzzle_cycle(shooter);
        let found = |bone: &str| self.muzzle_bone_found(shooter, bone);
        let bone = if effects {
            row.effect_calls(&mut cycle, found)
        } else {
            row.call(&mut cycle, found)
        }
        .map(str::to_owned);
        self.inflight
            .muzzle_cycles
            .borrow_mut()
            .insert(shooter, cycle);
        bone
    }

    /// Точка вспышки выстрела — отдельный вызов слота 5 стрелка. `sub_5BA440` (слот 2 игрока эффектов) сам спрашивает у стрелка дуло {ДИЗ 0x5BA55C}, а не берёт точку пули. У человека слот 5 — `sub_444CB0` (кость `Bip01 R Hand`, без состояния): точка вспышки = точка пули.
    /// У машины слот 5 — `sub_444DC0` с флагом костей ([`crate::logic::vehicle_muzzle`]): после пули флаг указывает на другую кость, и вспышка встаёт на неё; вызов гильзы (`sub_5BA3B0`, у паука) переключает флаг ещё раз — стволы паука чередуются по пулям, у ракетного танка все ракеты из `Bone one`.
    /// Зовётся на КАЖДОЙ пуле под поднятым миром, есть у машины вспышка или нет: флаг переключает сам вызов, не эффект.
    /// ЗАПАСНОЙ путь — точка пули (`muzzle`): нет кости, нет позы или кость не нашлась (`sub_4557A0 < 0` у оригинала тоже ничего не переключает).
    pub(in crate::level::scene) fn flash_muzzle(&self, shooter: usize, muzzle: Vec3) -> Vec3 {
        let Some(bone) = self.call_vehicle_muzzle(shooter, true) else {
            return muzzle;
        };
        self.shot_bone_world(shooter, &bone)
            .map_or(muzzle, |attachment| {
                shot::muzzle_world(glam::Mat4::IDENTITY, attachment, Vec3::ZERO)
            })
    }

    /// Точки прицеливания цели по порядку костей `shot_bone` её строки: `sub_5BDB10` перебирает `sub_546AA0(тело, i)` и берёт ПЕРВУЮ, к которой `sub_5B9540` находит линию {ПСК}; у цели без костей — одна точка по умолчанию `sub_546A00` (у порта — высота глаз).
    /// Нет позы (безоконный прогон) — одна точка на высоте глаз, как до костей.
    pub(in crate::level::scene) fn aim_candidates(&self, target: usize) -> Vec<Vec3> {
        let Some(body) = self.try_body(target) else {
            return Vec::new();
        };
        let mut points: Vec<Vec3> = body
            .shot_bones
            .iter()
            .filter_map(|bone| self.shot_bone_world(target, bone))
            .map(|world| world.transform_point3(Vec3::ZERO))
            .collect();
        if points.is_empty() {
            points.push(Vec3::new(
                body.position[0],
                body.position[1],
                vision::eye_height(body.position[2], body.stance == movepoints::Stance::Crouch),
            ));
        }
        points
    }

    /// Огонь из оружия ВЫБРАННОГО тела по телу под курсором. Единая фактическая проверка выстрела — `attack::resolve_pull` с НУЛЁМ выстрелов, тот же предикат, которым гейтится клик ([`Self::fire_between`], шаг «ZERO rounds on purpose»):
    /// гейты цены режима, ОД и линии огня проходят, формула вероятности считается, ни один жребий не тратится (петля пуль при счётчике 0 не ходит). Подсказка курсора ([`Self::cursor_hint_lines`]) читает отсюда цену, вероятность и дистанцию; отказать клик и подсказка могут только одинаково.
    /// Сборка входов повторяет [`Self::fire_between`] шаг за шагом (ствол у глаз, броня цели, кандидаты-блокеры) — это вход, не вторая копия правил: правила в `attack::resolve_pull`. `&mut` — потому что предикат принимает `&mut Lehmer`; при нуле выстрелов жребий не бросается.
    pub(in crate::level::scene) fn price_shot(
        &mut self,
        shooter_index: usize,
        target_index: usize,
    ) -> Result<ShotProbe, ShotProbeRefusal> {
        // Ровно отказы `fire_between` в его порядке, до `resolve_pull`.
        if shooter_index == target_index {
            return Err(ShotProbeRefusal::NothingToDo);
        }
        if self.is_gone(shooter_index) || self.is_gone(target_index) {
            return Err(ShotProbeRefusal::NothingToDo);
        }
        let Some(inv) = self.level.unit_inv.as_ref() else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.world.entities, shooter_index),
            Self::body_of(&self.world.entities, target_index),
        ) else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.level.item_tables) else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let Some(health) = target_body.health else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let loaded = self.loaded_rounds_of(shooter_index);
        if !shot::has_rounds(loaded) {
            // `sub_528330` отвечает кодом `1` — «Магазин пуст» — и фабрика не зовётся.
            return Err(ShotProbeRefusal::NoAmmo);
        }
        if Self::machine_out_of_reach(shooter_body, target_body.position) {
            return Err(ShotProbeRefusal::OutOfRange);
        }
        let fire_mode = shooter_body.fire_mode;
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let aim = Vec3::new(
            target_body.position[0],
            target_body.position[1],
            vision::eye_height(
                target_body.position[2],
                target_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.effective_accuracy(),
            fixed_accuracy: shooter_body.vehicle_shot_accuracy(),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shooter_body.current_mp.unwrap_or(0),
        };
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.level.item_tables));
        let bare_armor;
        let armor = match worn_armor {
            Some(armor) => armor,
            None => {
                bare_armor = damage::bare_body_armor();
                &bare_armor
            }
        };
        let target = attack::Target {
            aim,
            armor: Some(armor),
            // Множитель «со спины» на вероятность не влияет (читается только уроном), но считается тем же шагом сборки, что у клика: вход не должен отличаться.
            from_rear: Self::shot_from_rear(target_body.facing_degrees, muzzle, aim),
            resistances: target_body.resistances,
            health,
            vehicle: target_body.is_vehicle,
        };
        let bystanders: Vec<BodyCandidate> =
            self.line_bodies_for_shot(shooter_index, &[target_index]);
        match attack::resolve_pull(
            inv,
            &shooter,
            &target,
            fire_mode,
            0,
            // Гейт ОЗ боевой (`sub_528330`: отказ только при `ОЗ < цены && бой`); подсказка спрашивает тот же предикат, что фабрика.
            self.world.combat.current,
            Some(&FireTrace::for_shot(
                &self.level,
                &self.objects,
                self.world.clock_seconds,
            )),
            &bystanders,
            &mut self.world.rng,
        ) {
            Err(rejected) => Err(match rejected {
                attack::ShotRejected::NotEnoughMovePoints { .. } => ShotProbeRefusal::NoMovePoints,
                attack::ShotRejected::Blocked(_) => ShotProbeRefusal::NothingToDo,
            }),
            Ok(pull) => Ok(ShotProbe {
                mp_cost: pull.mp_spent,
                distance: pull.distance,
                accuracy_percent: pull.accuracy_percent,
            }),
        }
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
            // «В оригинале с Ctrl можно кинуть гранату в рандомное место» (владелец). Активный предмет метательный, под курсором НЕТ тела (голая земля/геометрия) — бросок В ТОЧКУ курсора (`Pick::point`, слот `+116..124` пика оригинала).
            // В MISS-точку (луч ни во что не попал) не кидаем: прицел оригинала живёт на геометрии уровня.
            if matches!(self.cursor.pick, Some(Pick::Hex { .. }))
                && self
                    .try_body(shooter_index)
                    .and_then(Self::throw_item_slot_of)
                    .is_some()
            {
                let aim = self.cursor.pick.map_or([0.0; 3], |pick| pick.point());
                return self.throw_between(shooter_index, aim);
            }
            eprintln!(
                "kdrport level {}: no body under the cursor to fire at",
                self.level.name
            );
            return false;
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

    /// Отказы и переключатель до цены: выстрел в себя, мёртвый конец, нет таблицы, бросок вместо
    /// выстрела. `Break` — вызов закончен (`true` только у броска); `Continue` — таблица спуска и
    /// то, кого смотрит камера.
    fn fire_between_preflight(
        &mut self,
        shooter_index: usize,
        target_index: usize,
    ) -> ControlFlow<bool, (UnitInv, Option<usize>, bool)> {
        if target_index == shooter_index {
            eprintln!(
                "kdrport level {}: a body cannot fire at itself",
                self.level.name
            );
            return ControlFlow::Break(false);
        }
        // Ни один конец выстрела не может быть трупом: стрелок (живой прогон: мёртвый продолжал стрелять) и цель (убитое тело не должно впитывать боезапас хода).
        if self.is_gone(shooter_index) {
            eprintln!(
                "kdrport level {}: body {shooter_index} is dead and cannot fire",
                self.level.name
            );
            return ControlFlow::Break(false);
        }
        // YOLO «извлечение имплантов»: стрелок после извлечения не стреляет до начала своего следующего хода.
        if self.implant_immobilized(shooter_index) {
            eprintln!(
                "kdrport level {}: body {shooter_index} is recovering from an implant extraction and cannot fire",
                self.level.name
            );
            return ControlFlow::Break(false);
        }
        if self.is_gone(target_index) {
            eprintln!(
                "kdrport level {}: body {target_index} is already dead",
                self.level.name
            );
            return ControlFlow::Break(false);
        }
        let Some(inv) = self.level.unit_inv else {
            eprintln!(
                "kdrport level {}: no unit_inv.txt, no shot arithmetic",
                self.level.name
            );
            return ControlFlow::Break(false);
        };
        // Тело с АКТИВНЫМ метательным предметом бросает его вместо выстрела: `sub_5B6E20`
        // (единственная команда атаки ИИ) переключается по `sub_4FB390(item)`: `1` — выстрел
        // (`sub_528330`, «not safe shoot»), биты броска — `sub_528670` («not safe throw»), оба в
        // `sub_5AE600`. Предмет — [`Self::throw_item_slot_of`] ≙ `sub_516A10(inv, 772)`, не руки
        // (при опущенном quick-access совпадают); переключатель здесь, чтобы
        // [`crate::logic::ai_turn::AiWorld::fire`] получал бросок тем же путём.
        if self
            .try_body(shooter_index)
            .is_some_and(|body| Self::throw_item_slot_of(body).is_some())
        {
            let Some(aim) = self.body_aim_point(target_index) else {
                return ControlFlow::Break(false);
            };
            return ControlFlow::Break(self.throw_between_at(
                shooter_index,
                aim,
                Some(target_index),
            ));
        }
        // Вопрос камеры выстрела — слот 7 `sub_52AD60` ([`Self::shot_camera_watched`]), НЕ ходовый `shows_move_of` (слот 3): фабрика `sub_5AE2E0` зовёт слот 7 с ПАРОЙ (стрелок, цель). До заимствований полей: читает `&self` целиком.
        // YOLO «не показывать бой ИИ с ИИ»: выстрел ИИ по ИИ, не задевающий отряд, — без камеры и со сроками клипов «сейчас» ([`Self::ai_brawl_hidden_strike`]; выключено — `false`).
        let blast_radius = self.shot_blast_radius(shooter_index);
        let brawl_hidden =
            self.ai_brawl_hidden_strike(shooter_index, Some(target_index), None, blast_radius);
        let watched = if brawl_hidden {
            self.note_ai_brawl_hidden(shooter_index, Some(target_index), "shot");
            None
        } else {
            self.shot_camera_watched(shooter_index, Some(target_index))
        };
        if let Some(watched) = watched {
            self.build_camera_take(watched, shooter_index);
        }
        ControlFlow::Continue((inv, watched, brawl_hidden))
    }

    /// Входы выстрела по телу и цена спуска при нуле пуль: оружие, цель, броня, блокеры, затем
    /// `attack::resolve_pull`. `None` — отказ (текст уже в журнале); иначе цена, формула и запись
    /// активности.
    fn price_trigger_pull(
        &mut self,
        shooter_index: usize,
        target_index: usize,
        inv: &UnitInv,
        watched: Option<usize>,
    ) -> Option<PricedShot> {
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.world.entities, shooter_index),
            Self::body_of(&self.world.entities, target_index),
        ) else {
            return None;
        };
        // Оружие, магазин, режим и всё, что спуск снимает со стрелка, — один набор на обе фабрики выстрела ([`ShotLoadout`]); отказы и их порядок остаются здесь.
        let Some(mut loadout) = ShotLoadout::of(
            shooter_body,
            &self.level.item_tables,
            self.loaded_rounds_of(shooter_index),
        ) else {
            // Что тогда активно: без этой подписи «нет оружия» не отличить от «активна аптечка».
            let active = Self::active_item_slot_of(shooter_body, carried::class::ANY)
                .and_then(|slot| shooter_body.inventory.slot(slot))
                .map_or_else(|| "—".to_owned(), |item| self.item_label(item));
            eprintln!(
                "kdrport level {}: body {shooter_index} holds no weapon (active item: {active})",
                self.level.name
            );
            return None;
        };
        if shooter_body.is_vehicle {
            loadout.shell_radius = self.tech_shell_radius(&shooter_body.sys_name);
        }
        let Some(health) = target_body.health else {
            eprintln!(
                "kdrport level {}: body {target_index} has no HP pool to shoot at",
                self.level.name
            );
            return None;
        };
        if !loadout.has_rounds() {
            // Простой отказ, НЕ перезарядка: `sub_528330` отвечает кодом `1` (`aiu_no_ammo`, «Магазин пуст»), и ничто на пути выстрела не доходит до `sub_568A90` (`shot::has_rounds`). Перезарядка — отдельное действие, `Self::reload_body` на `KeyE`
            // (`gs_tip_reload` «Перезарядить (E)»; {ДИЗ} `sub_56A420` byte_70DB9A = byte_70DB88[0x12]). Шов раньше звал перезаряжать на `L`, и подсказка водила владельца не туда после того, как L заняла слой зон видимости (n.log:745).
            eprintln!(
                "kdrport level {}: body {shooter_index}'s weapon is empty (aiu_no_ammo) -- reload it \
                 with `E`; the original does not reload on a dry trigger either",
                self.level.name
            );
            return None;
        }
        if Self::machine_out_of_reach(shooter_body, target_body.position) {
            eprintln!(
                "kdrport level {}: shot {shooter_index} -> {target_index} refused: target beyond the \
                 machine's tech.txt range (aiu_out_of_rng, sub_5283B0 code 4)",
                self.level.name
            );
            return None;
        }
        let (weapon, ammo) = (loadout.weapon, loadout.ammo);
        let (fire_mode, rounds_spent) = (loadout.fire_mode, loadout.rounds_spent);
        let (mp_at_pull, muzzle) = (loadout.mp_at_pull, loadout.muzzle);
        let aim = Vec3::new(
            target_body.position[0],
            target_body.position[1],
            vision::eye_height(
                target_body.position[2],
                target_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.effective_accuracy(),
            fixed_accuracy: shooter_body.vehicle_shot_accuracy(),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: mp_at_pull,
        };
        // «Голого» случая у оригинала нет: при пустом слоте брони `sub_584750` подставляет строку `base` из `armors.txt` (`{ДИЗ 0x58475A..0x58476F}`, {ДАН} `base`: strike 1.0/0.9/0.8/1.5, rear 2.0) — голова непокрытой цели принимает ×1.5, выстрел со спины ×2.0. [`damage::bare_body_armor`] — её {ДАН}-копия.
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.level.item_tables));
        let bare_armor;
        let armor = match worn_armor {
            Some(armor) => armor,
            None => {
                bare_armor = damage::bare_body_armor();
                &bare_armor
            }
        };
        // Вычисляется, не зашито: [`Self::shot_from_rear`].
        let from_rear = Self::shot_from_rear(target_body.facing_degrees, muzzle, aim);
        let target = attack::Target {
            aim,
            armor: Some(armor),
            from_rear,
            resistances: target_body.resistances,
            health,
            vehicle: target_body.is_vehicle,
        };
        // Блокер — КАЖДОЕ ДРУГОЕ тело на линии (стрелок и цель исключены, `shot::line_of_fire`);
        // кандидаты — по правилу шага 2 `sub_5B9540` ([`Self::line_bodies_for_shot`]): стрелок
        // отряда стреляет сквозь любые тела, чужой — сквозь враждебных. Линию геометрии спрашивает
        // не фабрика, а первая пуля очереди ([`Self::trace_first_bullet`]): стена отказывает без
        // трат; не-враждебное тело стрелка отказывает очереди в `attack::resolve_pull`.
        let bystanders: Vec<BodyCandidate> =
            self.line_bodies_for_shot(shooter_index, &[target_index]);
        // НОЛЬ пуль намеренно: `attack::resolve_pull` гонит все гейты спуска (цена режима, ОД; геометрия линии — не отказ, а исход полёта) и формулу точности ДО цикла по пулям, а при счётчике ноль цикл не идёт —
        // фабрика отказывает ровно там, где `sub_5B7360`, и не тянет ничего из ГСЧ. Пули тянутся по одной позже, в состоянии 13.
        let priced = attack::resolve_pull(
            inv,
            &shooter,
            &target,
            fire_mode,
            0,
            // Гейт ОЗ боевой (`sub_528330`, `attack::resolve_pull`): вне боя фабрика не спрашивает очки и реакционный выстрел не сгорает на NotEnoughMovePoints.
            self.world.combat.current,
            Some(&FireTrace::for_shot(
                &self.level,
                &self.objects,
                self.world.clock_seconds,
            )),
            &bystanders,
            &mut self.world.rng,
        );
        let pull = match priced {
            Err(rejected) => {
                eprintln!(
                    "kdrport level {}: shot {shooter_index} -> {target_index} rejected: {rejected:?}",
                    self.level.name
                );
                // Телеметрия headless-прогона: выстрел ОТКАЗАН фабрикой (причина — в данных события).
                self.note_trace(
                    "shot_rejected",
                    Some(shooter_index),
                    Some(target_index),
                    format!("{rejected:?}"),
                );
                // Тело на линии: у движка это отказ ПЕРВОЙ ПУЛИ (`sub_5B9540`, шаг 2), т.е. прерывание `1` «нет линии огня», а не отказ фабрики; ИИ должен узнать его так же, как стену ([`Self::refuse_line_of_fire`]).
                if matches!(rejected, attack::ShotRejected::Blocked(_)) {
                    let _ = self.remember_line_refusal(shooter_index, target_index);
                }
                return None;
            }
            Ok(pull) => pull,
        };
        // Что сказали резолверу — для тестового шва [`CombatInFlight::last_shot_from_rear`]; пишется при СПУСКЕ: оригинал считает один раз на всю очередь.
        self.inflight.last_shot_from_rear = Some(from_rear);
        // Три данных члена, прописанные в строке SHOOT ниже: число точности, которое владелец не может проследить до оружия и патрона, приходится принимать на веру. Считается здесь, пока записи заимствованы.
        let formula = shot_formula(weapon, ammo);
        // Запись активности собирается здесь, пока набор ещё заимствует таблицы; в слот ложится ниже, после списания и лога.
        let active_shot = ActiveShot::new(
            shoot_activity::ShootActivity::new(shooter_index, target_index, rounds_spent),
            &loadout,
            watched,
            self.burst_interval(&loadout),
        );
        Some(PricedShot {
            pull,
            formula,
            active_shot,
            fire_mode,
            rounds_spent,
        })
    }

    /// `sub_5283B0`, код `4` (`aiu_out_of_rng`): машина не достаёт точку. `{ДИЗ 0x5283B0}` —
    /// горизонтальное расстояние от машины до точки цели против дальности ЕЁ строки `tech.txt`
    /// (`sub_516690` = поле `+0x3C`, колонка `range`, целое: `5.5` дрона — `5`):
    /// `sqrt(dx² + dy²) <= (float)range` — достаёт, иначе отказ. Гейт только у машины: людской
    /// двойник `sub_528330` дальности не проверяет. Зовут его все три машинных пути — выстрел по
    /// сущности `sub_5B7360` (ИИ), выстрел в точку `sub_5B71F0` и курсор управляемой машины
    /// `sub_571990`. Без него дрон с дальностью 5 бил шоком через полкарты (живая проверка
    /// 2026-10-09, `redhot`: 11–20 единиц, `china_town`: до 64).
    pub(in crate::level::scene) fn machine_out_of_reach(
        shooter: &crate::logic::placement::PopulationPlacement,
        point: [f32; 3],
    ) -> bool {
        if !shooter.is_vehicle {
            return false;
        }
        let Some(weapon) = shooter.tech_weapon.as_ref() else {
            return false;
        };
        let dx = point[0] - shooter.position[0];
        let dy = point[1] - shooter.position[1];
        #[expect(
            clippy::cast_precision_loss,
            reason = "`cvtdq2ps` оригинала над целой дальностью"
        )]
        let range = weapon.range as f32;
        (dy * dy + dx * dx).sqrt() > range
    }

    /// Одно тело стреляет в ТОЧКУ — `sub_5B71F0`, вторая фабрика выстрела (та же `sub_5AE2E0`,
    /// активность, менеджер и очередь; маска [`shoot_activity::MASK_SHOOT_POINT`], дескриптор цели
    /// — id САМОГО стрелка: [`crate::logic::shoot_activity`]) — [`Self::fire_between`] без целевой
    /// половины. Гейты: `sub_4714D0` «no weapon or ammo»; `sub_5283B0` (патроны, ОД, дальность
    /// машины — [`Self::machine_out_of_reach`]); вызывающий целит в 1.7 от ног;
    /// `sub_5B5D60(shooter, nullptr, point)` «not safe shoot» ([`shot::line_of_fire`] против всех
    /// тел); цена режима и бюджет — шаги 1–2 `attack::resolve_pull` вручную ([`attack::Target`]
    /// строить не из чего). ЕДИНСТВЕННЫЙ вызывающий `sub_5B71F0` — [`Self::bot_repair_shot`] =
    /// [`crate::logic::ai_bot::BotWorld::shoot_above_self`].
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
                    let clip = self.note_action_played(shooter, action);
                    self.outbox.shot = Some(ClipOrder {
                        body: shooter,
                        action,
                        clip,
                    });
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
                ShootOrder::FireOne => bullet_missed = !self.fire_one_bullet(&mut shot, clock),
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
            match shell_blast {
                Some(template) => self.shell_arrival(shooter, &hit, template, &hit_effect),
                None => self.apply_bullet_arrival(shooter, hit, &hit_effect),
            }
            self.inflight.strike_aim = outer_aim;
            if let Some(aim) = activity_target {
                self.shoot_snd_player_under_fire(shooter, aim);
            } else {
                self.voices.record_shot_at_point(shooter);
            }
            self.shoot_snd_player_explosion(shooter, hit_body, &hit_effect);
        }
        self.inflight.arrivals_live = None;
        if busy {
            self.inflight.shot = Some(shot);
            return;
        }
        // Деструктор `ActivityStatusSender` (`sub_5C11D0`): код сущности `43` с грузом `{1}` — активность закончилась. Автомат `sub_583B20` считает ПРОМАХИ (выстрел по записанной цели без попадания); третий подряд — реплика «critical miss».
        self.shoot_snd_player_activity_finished(shooter);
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
            let arrive_at = self.shield_stops_bullet(&tracer, muzzle.into(), &catch);
            eprintln!(
                "kdrport level {}: bullet {shooter_index} -> {target_index} caught by a shield at \
                 [{:.1}, {:.1}, {:.1}] (исход 5) -- без урона, патрон израсходован",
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

    /// Бросок жребия точности и трасса одной пули: стрелок, цель, броня, блокеры, `attack::resolve_pull`
    /// со счётом один. `Err` — пуля не вылетела: [`Untraced::NoLineOfFire`] — первая пуля очереди не нашла линии ни к одной кости цели (стена), [`Untraced::NotFired`] — нет таблицы, тел, отказ резолвера (текст в журнале).
    fn trace_first_bullet(
        &mut self,
        shot: &ActiveShot,
        shooter_index: usize,
        target_index: usize,
    ) -> Result<TracedBullet, Untraced> {
        let Some(inv) = self.level.unit_inv else {
            return Err(Untraced::NotFired);
        };
        // Заимствование по частям, как у брата-выстрела выше.
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.world.entities, shooter_index),
            Self::body_of(&self.world.entities, target_index),
        ) else {
            return Err(Untraced::NotFired);
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.level.item_tables) else {
            return Err(Untraced::NotFired);
        };
        let Some(health) = target_body.health else {
            return Err(Untraced::NotFired);
        };
        // Дуло и прицел — ТОЧКИ ПУЛИ, а не глаз: [`Self::bullet_muzzle`], [`Self::aim_candidates`]. Линию спрашивает КАЖДАЯ пуля очереди: `sub_5BA800` строит запись заново (`sub_5B9AA0` обнуляет `rec[14]`), так что `++rec[14] == 1` в `sub_5BA230` верно всегда. Перебор костей цели, первая с чистой линией геометрии (`sub_5B9540` → `sub_521180`) — прицел; ни одной — отказ и остановка очереди (`mgr+76`).
        let muzzle = self.fire_bullet_muzzle(shooter_index, weapon.barrel);
        let candidates = self.aim_candidates(target_index);
        let fire_trace = FireTrace::for_shot(&self.level, &self.objects, self.world.clock_seconds);
        // `sub_5B9540` на кость спрашивает И геометрию (шаг 1), И тела (шаг 2) — правилом [`Self::line_bodies_for_shot`]: стрелку отряда тела не мешают вовсе, прочему мешают только не-враждебные. Отказ по любому из шагов — «нет линии огня» без трат.
        let gate = self.line_bodies_for_shot(shooter_index, &[target_index]);
        let clear_aim = candidates.iter().copied().find(|&candidate| {
            shot::line_of_fire(muzzle, candidate, Some(&fire_trace), &gate).is_clear()
        });
        let Some(aim) = clear_aim else {
            return Err(Untraced::NoLineOfFire);
        };
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.effective_accuracy(),
            fixed_accuracy: shooter_body.vehicle_shot_accuracy(),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shot.mp_at_pull,
        };
        // Та же подстановка `base`-строки для голой цели, что в [`Self::fire_at_cursor`] (`{ДИЗ 0x58475A..0x58476F}`, {ДАН} `armors.txt base`).
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.level.item_tables));
        let bare_armor;
        let armor = match worn_armor {
            Some(armor) => armor,
            None => {
                bare_armor = damage::bare_body_armor();
                &bare_armor
            }
        };
        let from_rear = Self::shot_from_rear(target_body.facing_degrees, muzzle, aim);
        let target = attack::Target {
            aim,
            armor: Some(armor),
            from_rear,
            resistances: target_body.resistances,
            health,
            vehicle: target_body.is_vehicle,
        };
        let pull = match attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            shot.fire_mode,
            1,
            // Полёт пули СОЗДАННОГО выстрела (состояние 13 ≙ `sub_5BA230`) гейта ОЗ не имеет: цену спрашивает фабрика (`sub_528330`), активность летит без повторного вопроса — иначе принятый фабрикой выстрел сгорал бы тут.
            false,
            Some(&FireTrace::for_shot(
                &self.level,
                &self.objects,
                self.world.clock_seconds,
            )),
            // Те же тела, что у шага 2 выше: кого пуля ПОЙМАЕТ по пути, решает трасса пули ([`Self::bullet_trace_end`]), а не отказ.
            &gate,
            &mut self.world.rng,
        ) {
            Err(attack::ShotRejected::Blocked(_)) => return Err(Untraced::NoLineOfFire),
            Err(rejected) => {
                eprintln!(
                    "kdrport level {}: bullet {shooter_index} -> {target_index} not fired: \
                     {rejected:?}",
                    self.level.name
                );
                // Телеметрия headless-прогона: пуля СОЗДАННОГО выстрела не вылетела.
                self.note_trace(
                    "bullet_not_fired",
                    Some(shooter_index),
                    Some(target_index),
                    format!("{rejected:?}"),
                );
                return Err(Untraced::NotFired);
            }
            Ok(pull) => pull,
        };
        let Some(bullet) = pull.bullets.first().copied() else {
            return Err(Untraced::NotFired);
        };
        Ok(TracedBullet {
            bullet,
            line: pull.line,
            muzzle,
            aim,
        })
    }

    /// Запомнить отказ линии огня по паре ([`CombatInFlight::line_refusals`]); `false` — одного из тел нет.
    fn remember_line_refusal(&mut self, shooter: usize, target: usize) -> bool {
        let (Some(shooter_at), Some(target_at)) = (
            self.try_body(shooter).map(|body| body.position),
            self.try_body(target).map(|body| body.position),
        ) else {
            return false;
        };
        self.inflight
            .line_refusals
            .retain(|known| !(known.shooter == shooter && known.target == target));
        self.inflight.line_refusals.push(LineRefusal {
            shooter,
            target,
            shooter_at,
            target_at,
        });
        true
    }

    /// Отказ линии стрельбы на ЛЮБОЙ пуле очереди: `sub_5BA230` ставит `mgr+76`, `sub_5BA040` обнуляет остаток очереди и активность уходит домой без отдачи ([`shoot_activity::ShootActivity::interrupt`]); `sub_5BA800` вернул `0` до `AmmoDec` — патрон отказанной пули цел, уже вылетевшие остаются.
    /// ОД оригинал платит на хвосте активности и только если вылетела хоть одна пуля (`UpdateMPDrv`, бит `4` в `sub_5BBE30`): списанные на спуске ([`ActiveShot::mp_paid`]) возвращаются, лишь когда не вылетело ничего.
    /// Стороне игрока (`sub_516670 == 4`, `{ДИЗ sub_5BDCA0}`) `sub_5B9760` шлёт событие `19` (реплика `no line of fire`, свой гейт — `human_sound_strategy`) и строку `str_res["no_lof"]` с именем стрелка (`sub_52B5B0`) в ленту (`sub_56E350`); прочим — тишина.
    /// ИИ запоминает отказ ([`CombatInFlight::line_refusals`]): ветка узла «нет линии огня» ([`Self::ai_can_fire`]).
    fn refuse_line_of_fire(&mut self, shot: &mut ActiveShot, shooter: usize, target: usize) {
        shot.activity.interrupt();
        let refund = if shot.activity.has_fired() {
            0
        } else {
            core::mem::take(&mut shot.mp_paid)
        };
        if refund != 0 {
            if let Some(body) = self.try_body_mut(shooter) {
                body.current_mp = body.current_mp.map(|mp| mp + refund);
            }
        }
        if !self.remember_line_refusal(shooter, target) {
            return;
        }
        eprintln!(
            "kdrport level {}: shot {shooter} -> {target} refused: no line of fire (level geometry, \
             or a non-hostile body for an AI shooter, before every shot bone) -- no round, \
             no move points spent",
            self.level.name
        );
        // Телеметрия headless-прогона: отказ по линии огня.
        self.note_trace("shot_no_line", Some(shooter), Some(target), String::new());
        let player_side = self
            .try_body(shooter)
            .is_some_and(|body| turn::side_of_team(&body.team) == Some(turn::Side::Player));
        if !player_side {
            return;
        }
        self.dispatch_entity_event(shooter, EntityEvent::from_raw(19), EventArg::None);
        let name = self
            .try_body(shooter)
            .map(|body| body.display_name.clone())
            .unwrap_or_default();
        self.post_message(str_res::format1(self.level.strings.get("no_lof"), &name));
    }

    /// Каждая пуля подбирает своё отклонение направления (`sub_5BDF90`); кого она ранит, решает трасса этого направления ([`Self::fire_one_bullet`], {ДИЗ 0x5BDCA0} → `sub_5BDE90`).
    /// {ПСК sub_5BA800} запись, которой `sub_5BA230` ведёт счёт (`rec[14]`), каждый раз новая (`sub_5B9AA0` обнуляет поле), так что КАЖДАЯ пуля идёт по `sub_5BDCA0` → `sub_5BDF90`; нулевой вектор `0x711244` (никем не пишется) уходит лишь в неиспользуемую ветку.
    /// Удачный бросок — кандидат, бьющий в цель ([`scatter_hit_in`]), неудачный — мимо неё ([`scatter_miss_in`]). `None` — направление промаха не определено (прицел вдоль оси X): пуля без трассы остаётся промахом.
    fn pick_bullet_offset(
        &mut self,
        shot: &mut ActiveShot,
        shooter_index: usize,
        target_index: usize,
        muzzle: Vec3,
        aim: Vec3,
        hit: bool,
    ) -> Option<Vec3> {
        // Счёт пуль очереди справочный: ни запрос линии, ни подбор отклонения от номера пули не зависят.
        shot.activity.manager.take_bullet_ordinal();
        let cone_deg = Self::body_of(&self.world.entities, shooter_index)
            .and_then(|body| Self::body_weapon(body, &self.level.item_tables))
            .map_or(10.0, |(weapon, _)| attack::cone_angle_degrees(weapon));
        let candidates = self.bullet_bodies(&[shooter_index]);
        if hit {
            return Some(scatter_hit_in(
                &self.world.entities,
                &mut self.world.rng,
                &self.world.alignment,
                &candidates,
                shooter_index,
                target_index,
                muzzle,
                aim,
                cone_deg,
            ));
        }
        // Приёмочный шов: сам факт подбора направления промаха.
        self.inflight.scatter_picks += 1;
        scatter_miss_in(
            &self.world.entities,
            &mut self.world.rng,
            &self.world.alignment,
            &candidates,
            shooter_index,
            target_index,
            muzzle,
            aim,
            cone_deg,
        )
        .offset
    }

    /// Объёмы тел карты для трассы пули, кроме `exclude`: каждое тело на карте ([`Self::bodies_on_map`]) треугольниками своей текущей позы, если она известна ([`Self::bullet_hit_mesh`]), иначе стоячим цилиндром.
    /// {ДИЗ 0x51FFD0} широкий луч подбора отклонения обходит реестр сущностей и для каждой зовёт трассу её меша (`sub_547DA0` → слот `+0x2C` = `RealEntity::trace`, {ДИЗ 0x44A9C0}); трасса пули `sub_5208F0` (маска `0x80`, бит `8` снят — путь меша, а не `trace+as_box`) — тот же меш.
    pub(in crate::level::scene) fn bullet_bodies(&self, exclude: &[usize]) -> Vec<BodyCandidate> {
        self.bodies_on_map()
            .filter(|&(index, _)| !exclude.contains(&index))
            .map(|(index, placement)| self.bullet_body(index, placement.position))
            .collect()
    }

    /// Кандидат-тело трассы пули: треугольники позы и их ящик (отсев, как мировой ящик `this+0x214` у `RealEntity::trace`), а без позы — цилиндр.
    pub(in crate::level::scene) fn bullet_body(
        &self,
        index: usize,
        base: [f32; 3],
    ) -> BodyCandidate {
        let mesh = self.bullet_hit_mesh(index);
        BodyCandidate {
            id: index as u32,
            base,
            lying: false,
            posed: mesh.as_deref().and_then(mesh_bounds),
            mesh,
        }
    }

    /// Мировые треугольники ТЕКУЩЕЙ позы тела — то, чем оно ловит пулю. {ДИЗ 0x44A9C0} `RealEntity::trace`: мировой ящик (`sub_426DB0`, `this+0x214`), луч в пространство модели (обратная матрица `this+0x1D4`), локальный ящик (`this+0x22C`), затем перебор треугольников деформированного скина `sub_4B29D0` (`sub_4AF770`, ближайший `t > 0`) — у людей и у машин одинаково, обе `RealEntity`.
    /// {ВЫВ} поза — нарисованная этого кадра; оригинал пересчитывает деформацию для трассы не чаще раза в `0.333` с (`0x44AB24..0x44AB4A`, `dword_6849D4`; ноль, если взведён `this+0x2C`), разница — доля кадра анимации. `None` — тело не нарисовано или нет GPU-стороны (безоконный прогон): вызывающий берёт цилиндр.
    pub(in crate::level::scene) fn bullet_hit_mesh(
        &self,
        body: usize,
    ) -> Option<std::sync::Arc<[[Vec3; 3]]>> {
        if let Some(seam) = self.inflight.posed_mesh_seam.get(&body) {
            return Some(seam.clone());
        }
        let drawn = self.drawn_body(body)?;
        self.world
            .gpu
            .as_ref()?
            .character_world_triangles(drawn)
            .map(Into::into)
    }

    /// Ящик текущей позы тела в мире (габарит [`Self::bullet_hit_mesh`]); `None` — позы нет.
    pub(in crate::level::scene) fn bullet_posed_box(
        &self,
        body: usize,
    ) -> Option<([f32; 3], [f32; 3])> {
        mesh_bounds(&self.bullet_hit_mesh(body)?)
    }

    /// Пуля, которую трасса привела в тело `victim` (не в цель): попадание без броска точности по ЗАДЕТОМУ — его броня, тыл, сопротивления, пул ([`attack::resolve_certain_hit`]).
    /// `(пуля, None)` — у задетого нет пула или у стрелка оружия: пуля остаётся как есть.
    fn bullet_into_victim(
        &mut self,
        shot: &ActiveShot,
        shooter_index: usize,
        muzzle: Vec3,
        victim: usize,
        distance: f32,
        bullet: attack::BulletResolved,
    ) -> (attack::BulletResolved, Option<usize>) {
        let Some(shooter) = Self::body_of(&self.world.entities, shooter_index).and_then(|body| {
            Self::body_weapon(body, &self.level.item_tables).map(|(weapon, ammo)| attack::Shooter {
                muzzle,
                weapon,
                ammo,
                unit_accuracy: body.effective_accuracy(),
                fixed_accuracy: body.vehicle_shot_accuracy(),
                sitting: body.stance == movepoints::Stance::Crouch,
                current_mp: shot.mp_at_pull,
            })
        }) else {
            return (bullet, None);
        };
        let Some(victim_body) = Self::body_of(&self.world.entities, victim) else {
            return (bullet, None);
        };
        let Some(victim_health) = victim_body.health else {
            return (bullet, None);
        };
        let worn = victim_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.level.item_tables));
        let bare;
        let armor = match worn {
            Some(armor) => armor,
            None => {
                bare = damage::bare_body_armor();
                &bare
            }
        };
        let victim_aim = Vec3::new(
            victim_body.position[0],
            victim_body.position[1],
            vision::eye_height(
                victim_body.position[2],
                victim_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let victim_target = attack::Target {
            aim: victim_aim,
            armor: Some(armor),
            from_rear: Self::shot_from_rear(victim_body.facing_degrees, muzzle, victim_aim),
            resistances: victim_body.resistances,
            health: victim_health,
            vehicle: victim_body.is_vehicle,
        };
        let extra = self.level.unit_inv_extra();
        let resolved = attack::resolve_certain_hit(
            &extra,
            &shooter,
            &victim_target,
            bullet.accuracy_percent,
            distance,
            &mut self.world.rng,
        );
        (resolved, Some(victim))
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
        if first_pass && !shot.shot_sound.is_empty() && self.world_is_drawn() {
            let variant = sound::variant_path(&shot.shot_sound);
            self.audio
                .sound
                .emit_at(sound::GROUP_ONETIME, &variant, muzzle);
        }
        // {ДИЗ sub_5BA440} Слот 2 игрока эффектов: вспышка дула по двухточечной `play` (`sub_546DD0` → `sub_49BF30`) от дула к концу пути пули. Как и вся картинка выстрела, только под поднятым занавесом (`sub_4037C0`).
        // Слот 2 зовёт слот 5 стрелка на каждой пуле, есть вспышка или нет: у машины это переключает флаг костей дула ([`Self::flash_muzzle`]).
        let flash_at = self
            .world_is_drawn()
            .then(|| self.flash_muzzle(shooter_index, Vec3::from_array(muzzle)));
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
            let arrive_at = self.shield_stops_bullet(&tracer, muzzle, &catch);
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

/// Итог цены спуска по телу: всё, что [`GameScene::fire_between`] нужно после `attack::resolve_pull`.
struct PricedShot {
    pull: attack::PullResolved,
    formula: ShotFormula,
    active_shot: ActiveShot,
    fire_mode: accuracy::FireMode,
    rounds_spent: i32,
}

/// Почему пуля не вылетела ([`GameScene::trace_first_bullet`]).
enum Untraced {
    /// Первая пуля очереди не нашла линии стрельбы ни к одной кости цели (стена; у стрелка не из отряда — ещё и не-враждебное тело): отказ с репликой и строкой ([`GameScene::refuse_line_of_fire`]).
    NoLineOfFire,
    /// Нет таблицы, тела или оружия, отказ резолвера: пуля просто не идёт.
    NotFired,
}

/// Исход трассы одной пули: бросок, линия огня и дуло с прицелом, по которым она шла.
struct TracedBullet {
    bullet: attack::BulletResolved,
    line: shot::LineOfFire,
    muzzle: Vec3,
    aim: Vec3,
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

/// ≙ `sub_5BDF90` — подбор отклонения пули очереди под УЖЕ решённый ПРОМАХ: оригинал ищет
/// кандидата, который в цель не бьёт; задеть можно только ВРАЖДЕБНОГО и только если стреляет не
/// игрок. Алгоритм:
/// 1. конус = `tan(max_scatter°·π/180)`, по умолчанию `10°` (`v79 = 10.0`, `WeaponInfo+0x98`); 2.
///    случайный перпендикуляр прицела `(y²+z², −x·y, −x·z)` (на осевом направлении вырождается в
///    ноль, как у оригинала), повёрнутый на `φ ∈ [0, 2π)` формулой Родрига (ОТСТУПЛЕНИЕ:
///    `sub_4B0950`/`sub_4B07C0` не вскрыты); 3. `full = перпендикуляр · конус · |прицел|`; 4.
///    восемь долей `{0..7}·0.125` от `full` в порядке Fisher-Yates (`j = rand % (i+1)`; движок —
///    `libc rand()`, порт — `Lehmer::next_below`);
/// 5. кандидат `k`: `normalize(прицел + full·frac_k)`, широкий луч по телам (`sub_51FFD0`, без
///    стрелка). ГОДЕН: пустой луч ИЛИ задет ВРАЖДЕБНЫЙ (`sub_5767A0` ≙ `hostile_between_in`); НЕ
///    ГОДЕН: бьёт в цель, задет кто-то при стрелке отряда (`{ДИЗ 0x5BE402 cmp eax,4}`) или
///    невраждебный; 6. хвосты: промах без кандидата — исходная дельта (у порта `None`), попадание
///    без кандидата — отклонение 0. Свободная функция ради заимствований `fire_one_bullet`
///    (`&entities`, `&mut rng`, `&alignment`); возвращает `(задетый, дистанция до цилиндра)` — пуля
///    попадает в него БЕЗ броска точности ([`attack::resolve_certain_hit`]).
#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub(in crate::level::scene) fn scatter_first_miss_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &[BodyCandidate],
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> Option<(usize, f32)> {
    scatter_miss_in(
        entities,
        rng,
        alignment,
        candidates,
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
    )
    .victim
}

/// Осевой ящик треугольников; `None` — треугольников нет.
fn mesh_bounds(mesh: &[[Vec3; 3]]) -> Option<([f32; 3], [f32; 3])> {
    let mut points = mesh.iter().flatten();
    let first = *points.next()?;
    let (low, high) = points.fold((first, first), |(low, high), &point| {
        (low.min(point), high.max(point))
    });
    Some((low.to_array(), high.to_array()))
}

/// Длина широкого луча кандидата отклонения: {ДИЗ 0x51FFD0} `v30 = 1.0e10` — начальное «ближайшее», луч до бесконечности.
const CANDIDATE_RAY_REACH: f32 = crate::core::consts::FLOAT_CEILING;

/// Итог `sub_5BDF90` для промаха: кого задел принятый кандидат и КУДА он отклонил направление.
pub(in crate::level::scene) struct MissScatter {
    /// Задетый враждебный и дистанция до его объёма; `None` — луч ушёл мимо всех. Исход пули решает не он, а трасса выбранного направления ([`GameScene::bullet_trace_end`]).
    #[cfg_attr(not(test), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) victim: Option<(usize, f32)>,
    /// Прибавка к дельте прицела (`rec` результата `sub_5BDF90` = дельта + эта прибавка): `full * frac_k` принятого кандидата, а если не принят ни один из восьми — `full * rand` (`v84 = sub_510BE0()`, ветка `LABEL_34`).
    /// `None` — направление не определено: прицел строго вдоль оси X (или нулевой). Перпендикуляр оригинала `cross(d, eₓ)` там нулевой, нормировка `1/sqrt(0)` даёт NaN ({ДИЗ 0x5BE1A5..0x5BE247}), и луч с NaN ничего не задевает {ВЫВ}: промах остаётся промахом без трассы.
    pub(in crate::level::scene) offset: Option<Vec3>,
}

/// Полный разбор `sub_5BDF90` для промаха: [`scatter_first_miss_in`] плюс само отклонение направления, по которому `sub_5BDCA0` гонит луч (`sub_5BDE90`).
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_miss_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &[BodyCandidate],
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> MissScatter {
    scatter_in(
        entities,
        rng,
        alignment,
        candidates,
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
        false,
    )
}

/// `sub_5BDF90` для УДАЧНОГО броска: прибавка к дельте прицела — `full·k/8` первого в перемешанном порядке кандидата, чей широкий луч (`sub_51FFD0`) ближайшим задел саму цель ({ДИЗ 0x5BE3E4}: `cmp esi, eax` с номером цели); ни одного — ноль, пуля идёт точно в прицел ({ДИЗ 0x5BE462..0x5BE478}: при `var_25 != 0` и непринятом кандидате (`bl == 0`) отклонение обнуляется). На вырожденном направлении (прицел вдоль оси X) лучи кандидатов — NaN и никого не задевают {ВЫВ}: тоже ноль.
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_hit_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &[BodyCandidate],
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> Vec3 {
    scatter_in(
        entities,
        rng,
        alignment,
        candidates,
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
        true,
    )
    .offset
    .unwrap_or(Vec3::ZERO)
}

/// Общий перебор кандидатов `sub_5BDF90`; `hit` — исход броска (`var_25`), меняет только правило приёма кандидата и запасной вариант.
#[allow(clippy::too_many_arguments)]
fn scatter_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &[BodyCandidate],
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
    hit: bool,
) -> MissScatter {
    let none = MissScatter {
        victim: None,
        offset: hit.then_some(Vec3::ZERO),
    };
    let delta = aim - muzzle;
    let len = delta.length();
    if len <= f32::EPSILON {
        return none;
    }
    let dir = delta / len;
    // Перевёрнутый порядок компонент — как в декомпиле (v63[0]=v35, v63[1]=v34, v63[2]=v36); на строго осевом направлении вырождается в ноль, как у оригинала.
    let perp0 = Vec3::new(
        dir.y * dir.y + dir.z * dir.z,
        -(dir.x * dir.y),
        -(dir.x * dir.z),
    );
    let perp_len = perp0.length();
    if perp_len <= f32::EPSILON {
        return none;
    }
    let perp = perp0 / perp_len;
    let phi = rng.next_f32() * std::f32::consts::TAU;
    // Родриг: dir·perp = 0, третья компонента выпадает.
    let perp_rot = perp * phi.cos() + dir.cross(perp) * phi.sin();
    let full = perp_rot * (cone_deg.to_radians().tan() * len);
    // `{0..7}` в Fisher-Yates-порядке вперёд: j = rand % (i+1).
    let mut order: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
    for i in 1..8 {
        let j = rng.next_below(u32::try_from(i).unwrap() + 1) as usize;
        order.swap(i, j);
    }
    // {ДИЗ sub_5BDF90} `v84 = sub_510BE0()`: запасное отклонение `full * rand`, если ни один из восьми кандидатов не принят (`LABEL_34`).
    let fallback = full * rng.next_f32();
    let side_is_player = entities
        .entry(shooter_index)
        .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
    // Кандидаты луча (`candidates`) — все тела кроме стрелка (цель НЕ исключена: кандидат, бьющий в цель, промаху не годен — отдельный гейт ниже), треугольниками своей позы ([`GameScene::bullet_bodies`]).
    for frac_index in order {
        let frac = frac_index as f32 * 0.125;
        let cand = delta + full * frac;
        let clen = cand.length();
        if clen <= f32::EPSILON {
            continue;
        }
        let dir_k = cand / clen;
        // {ДИЗ 0x51FFD0} луч без конца: ближайшее тело ищется от `1.0e10`, а не до точки прицела — тело ЗА целью тоже задевается.
        match shot::line_of_fire(
            muzzle,
            muzzle + dir_k * CANDIDATE_RAY_REACH,
            None,
            candidates,
        ) {
            shot::LineOfFire::BlockedByBody { id, .. } if hit => {
                if id as usize == target_index {
                    return MissScatter {
                        victim: None,
                        offset: Some(full * frac),
                    };
                }
                continue;
            }
            // Удачному броску пустой луч не годен: ищется кандидат, бьющий в цель.
            _ if hit => continue,
            shot::LineOfFire::BlockedByBody { id, distance, .. } => {
                let hit = id as usize;
                if hit == target_index {
                    continue;
                }
                if side_is_player {
                    continue;
                }
                if !hostile_between_in(entities, alignment, shooter_index, hit) {
                    continue;
                }
                return MissScatter {
                    victim: Some((hit, distance)),
                    offset: Some(full * frac),
                };
            }
            // Пустой луч — годен: пуля уходит мимо всех, но по ОТКЛОНЁННОМУ направлению.
            _ => {
                return MissScatter {
                    victim: None,
                    offset: Some(full * frac),
                };
            }
        }
    }
    MissScatter {
        victim: None,
        offset: Some(if hit { Vec3::ZERO } else { fallback }),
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
