//! Цена выстрела и проверка до выстрела: кандидаты прицела, отказ дальности машины, нажатие спуска.

use super::*;

/// Итог цены спуска по телу: всё, что [`GameScene::fire_between`] нужно после `attack::resolve_pull`.
pub(super) struct PricedShot {
    pub(super) pull: attack::PullResolved,
    pub(super) formula: ShotFormula,
    pub(super) active_shot: ActiveShot,
    pub(super) fire_mode: accuracy::FireMode,
    pub(super) rounds_spent: i32,
}

impl GameScene {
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

    /// Отказы и переключатель до цены: выстрел в себя, мёртвый конец, нет таблицы, бросок вместо
    /// выстрела. `Break` — вызов закончен (`true` только у броска); `Continue` — таблица спуска и
    /// то, кого смотрит камера.
    pub(super) fn fire_between_preflight(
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
    pub(super) fn price_trigger_pull(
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
}
