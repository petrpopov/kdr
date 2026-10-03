//! Бой: выстрелы, цена, трассы пуль.

use crate::level::scene::*;

impl GameScene {
    /// ≙ шаг 2 `sub_5B9540` (`[ДИЗ 0x5B963D..0x5B9714]`): правило «сквозь кого МОЖНО стрелять» на кандидатах линии. У оригинала — гейт первой пули очереди (`sub_5BA230 → sub_5BDCA0 → sub_5BDB10 → sub_5B9540`, один вызывающий);
    /// порт ставит тот же вопрос на выстрельных дверях ФИЛЬТРОМ: тело, которому выстрел «не мешает», в кандидаты-блокеры не попадает.
    /// * сторона стрелка `4` (отряд игрока) — `[ДИЗ 0x5B9642 cmp eax,4; 0x5B9645 je 0x5B9714]`: проверка тел пропускается ЦЕЛИКОМ, «можно» ⇒ кандидатов нет;
    /// * прочий стрелок — широкий луч `sub_51FFD0` (маска `0x3B0000`): никого не задел — можно; задел ВРАЖДЕБНОГО (`sub_5767A0` ≙ [`Self::hostile_between`]) — можно (враждебные не блокируют); задел не-враждебного — нельзя (свои и нейтралы блокируют).
    /// Геометрия уровня не трогается: шаг 1 оригинала — отдельный запрос (`sub_521180`), его роль у порта — `LineOfFire::BlockedByGeometry`.
    pub(in crate::level::scene) fn line_bodies_for_shot(
        &self,
        shooter: usize,
        exclude: &[usize],
    ) -> Vec<BodyCandidate> {
        let side_is_player = self
            .entities
            .entry(shooter)
            .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
        self.bodies()
            .filter(|&(index, _)| index != shooter && !exclude.contains(&index))
            // Игроку тела не блокируют вовсе; не-игроку — только те, кто не враждебен ему.
            .filter(|&(index, _)| !side_is_player && !self.hostile_between(shooter, index))
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect()
    }

    /// Огонь из оружия ВЫБРАННОГО тела по телу под курсором. Единая фактическая проверка выстрела — `attack::resolve_pull` с НУЛЁМ выстрелов, тот же предикат, которым гейтится клик ([`Self::fire_between`], шаг «ZERO rounds on purpose»):
    /// гейты цены режима, ОД и линии огня проходят, формула вероятности считается, ни один жребий не тратится (петля пуль при счётчике 0 не ходит). Подсказка курсора ([`Self::cursor_hint_lines`]) читает отсюда цену, вероятность и дистанцию; отказать клик и подсказка могут только одинаково.
    /// Сборка входов повторяет [`Self::fire_between`] шаг за шагом (ствол у глаз, броня цели, кандидаты-блокеры) — это вход, не вторая копия правил: правила в `attack::resolve_pull`. `&mut` — потому что предикат принимает `&mut Lehmer`; при нуле выстрелов жребий не бросается.
    #[must_use]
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
        let Some(inv) = self.unit_inv.as_ref() else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.entities, shooter_index),
            Self::body_of(&self.entities, target_index),
        ) else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let Some(health) = target_body.health else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let loaded = Self::active_weapon_slot_of(shooter_body, &self.item_tables)
            .map_or(None, |(_, rounds)| rounds);
        if !shot::has_rounds(loaded) {
            // `sub_528330` отвечает кодом `1` — «Магазин пуст» — и фабрика не зовётся.
            return Err(ShotProbeRefusal::NoAmmo);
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
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shooter_body.current_mp.unwrap_or(0),
        };
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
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
            self.combat_mode,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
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
        if self.player_input_locked() {
            return false;
        }
        let Some(shooter_index) = self.selected else {
            eprintln!(
                "kdr level {}: no body selected to fire with",
                self.level_name
            );
            return false;
        };
        let Some(Pick::Body { id, .. }) = self.cursor_pick else {
            // «В оригинале с Ctrl можно кинуть гранату в рандомное место» (владелец). Активный предмет метательный, под курсором НЕТ тела (голая земля/геометрия) — бросок В ТОЧКУ курсора (`Pick::point`, слот `+116..124` пика оригинала).
            // В MISS-точку (луч ни во что не попал) не кидаем: прицел оригинала живёт на геометрии уровня.
            if matches!(self.cursor_pick, Some(Pick::Hex { .. }))
                && self
                    .try_body(shooter_index)
                    .and_then(Self::throw_item_slot_of)
                    .is_some()
            {
                let aim = self.cursor_pick.map_or([0.0; 3], |pick| pick.point());
                return self.throw_between(shooter_index, aim);
            }
            eprintln!(
                "kdr level {}: no body under the cursor to fire at",
                self.level_name
            );
            return false;
        };
        self.fire_between(shooter_index, id as usize)
    }

    /// Одно тело АТАКУЕТ другое — ФАБРИКА `sub_5AE2E0`. Функция выстрел не разрешает, а ЗАПУСКАЕТ: целая вытяжка спуска за один кадр (точность, бросок каждой пули, урон, смерть) — не то, что делает оригинал,
    /// и из-за этого стрелок не играл клипы `Shoot`/`Shoot Recoil` (некому было спросить без живого между кадрами объекта).
    /// `sub_5AE2E0` строит `ShootManager` (с числом пуль `sub_537FF0`, [`shot::rounds_per_pull`]) и `ShootActivity` (`sub_5BBA80`) и отдаёт активность; дальше по кадру в [`Self::advance_active_shot`].
    /// Здесь остаются отказы `sub_5B7360` (`"bad entity"`, `"no weapon or ammo"`, `"not safe shoot"`), цена спуска один раз, ОД один раз. `true` — выстрел ЗАПУЩЕН.
    /// Выделена из [`Self::fire_at_cursor`], чтобы ИИ атаковал ТЕМ ЖЕ путём ([`crate::logic::ai_turn::AiWorld::fire`]): вторая копия — второй набор правил для одного акта.
    /// «Атакует», а не «стреляет»: тело с ГРАНАТОЙ бросает её здесь ([`Self::throw_between`]) — переключатель `sub_5B6E20` по предмету в руках и единственный путь ИИ к броску.
    /// Обе ветки читают АКТИВНЫЙ предмет: выстрел — [`Self::body_weapon`] ≙ `sub_516A10(inv, 1)`; бросок — `sub_516A10(inv, 772)` ≙ `ThingThrowManager` (`sub_5AE600`), тот же `772` второго шага `AttackCursorMgr` (`sub_571250`/`sub_568EB0`) для цены броска.
    /// Раньше бросок читал руки ([`crate::logic::carried::grenade_slot`]): граната под курсором быстрого доступа показывалась на панели и не бросалась, а граната в руках отбирала спуск у ствола, на который указывал курсор.
    pub(in crate::level::scene) fn fire_between(
        &mut self,
        shooter_index: usize,
        target_index: usize,
    ) -> bool {
        if target_index == shooter_index {
            eprintln!(
                "kdr level {}: a body cannot fire at itself",
                self.level_name
            );
            return false;
        }
        // Ни один конец выстрела не может быть трупом: стрелок (живой прогон: мёртвый продолжал стрелять) и цель (убитое тело не должно впитывать боезапас хода).
        if self.is_gone(shooter_index) {
            eprintln!(
                "kdr level {}: body {shooter_index} is dead and cannot fire",
                self.level_name
            );
            return false;
        }
        if self.is_gone(target_index) {
            eprintln!(
                "kdr level {}: body {target_index} is already dead",
                self.level_name
            );
            return false;
        }
        let Some(inv) = self.unit_inv else {
            eprintln!(
                "kdr level {}: no unit_inv.txt, no shot arithmetic",
                self.level_name
            );
            return false;
        };
        // Тело, чей АКТИВНЫЙ предмет метательный, бросает его вместо выстрела — ветка оригинала: `sub_5B6E20` (единственная команда атаки ИИ) читает один предмет и переключается по `sub_4FB390(item)`:
        // `1` — путь выстрела (`sub_528330`, «not safe shoot»), биты броска — `sub_528670` («not safe throw»); оба конца сходятся в `sub_5AE600`, строящий `ShootActivity` или `ThrowActivity` из ОДНОЙ команды.
        // Переключатель здесь, а не на клавише, чтобы [`crate::logic::ai_turn::AiWorld::fire`] получал бросок бесплатно, тем же путём, что у оригинала.
        // Предмет — [`Self::throw_item_slot_of`] ≙ `sub_516A10(inv, 772)`, не руки: при опущенном флаге быстрого доступа ответы совпадают (каждое ИИ-тело и игрок, не нажимавший `B`).
        if self
            .try_body(shooter_index)
            .is_some_and(|body| Self::throw_item_slot_of(body).is_some())
        {
            let Some(aim) = self.body_aim_point(target_index) else {
                return false;
            };
            return self.throw_between(shooter_index, aim);
        }
        // Вопрос камеры выстрела — слот 7 `sub_52AD60` ([`Self::shot_camera_watched`]), НЕ ходовый `shows_move_of` (слот 3): фабрика `sub_5AE2E0` зовёт слот 7 с ПАРОЙ (стрелок, цель). До заимствований полей: читает `&self` целиком.
        let watched = self.shot_camera_watched(shooter_index, Some(target_index));
        if let Some(watched) = watched {
            self.look_at_shown_activity(watched);
        }
        // Заимствование по частям ([`Self::body_of`]): ниже из той же сцены берутся таблицы предметов, трасса мира и генератор — целиком её занять нельзя.
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.entities, shooter_index),
            Self::body_of(&self.entities, target_index),
        ) else {
            return false;
        };
        // Один поиск оружия для обоих видов тел — `Self::body_weapon`.
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body {shooter_index} holds no weapon",
                self.level_name
            );
            return false;
        };
        let Some(health) = target_body.health else {
            eprintln!(
                "kdr level {}: body {target_index} has no HP pool to shoot at",
                self.level_name
            );
            return false;
        };
        // Магазин: `armed_slot` — `None` у машины (её орудие — строка `tech.txt`, не предмет инвентаря; `AmmoDec` оригинала достаёт магазин ЧЕРЕЗ держимый предмет), тело без предмета патрон не платит.
        let (weapon_slot, loaded) =
            match Self::active_weapon_slot_of(shooter_body, &self.item_tables) {
                Some((slot, rounds)) => (Some(slot), rounds),
                None => (None, None),
            };
        if !shot::has_rounds(loaded) {
            // Простой отказ, НЕ перезарядка: `sub_528330` отвечает кодом `1` (`aiu_no_ammo`, «Магазин пуст»), и ничто на пути выстрела не доходит до `sub_568A90` (`shot::has_rounds`). Перезарядка — отдельное действие, `Self::reload_body` на `KeyE`
            // (`gs_tip_reload` «Перезарядить (E)»; [ДИЗ] `sub_56A420` byte_70DB9A = byte_70DB88[0x12]). Шов раньше звал перезаряжать на `L`, и подсказка водила владельца не туда после того, как L заняла слой зон видимости (n.log:745).
            eprintln!(
                "kdr level {}: body {shooter_index}'s weapon is empty (aiu_no_ammo) -- reload it \
                 with `E`; the original does not reload on a dry trigger either",
                self.level_name
            );
            return false;
        }
        // Режим, на котором стоит это тело ([`PopulationPlacement::fire_mode`]), а не литерал `Aimed`.
        let fire_mode = shooter_body.fire_mode;
        // `sub_537FF0(weapon, mode)` — `mgr+68`, ЕДИНСТВЕННОЕ, что решает, сколько пуль несёт спуск, а значит сколько проходов состояния 13 делает активность.
        let rounds_spent = shot::rounds_per_pull(weapon, fire_mode, loaded);
        // Разрешается ЗДЕСЬ по поставочным таблицам и владеется: какой из двух источников отвечает — `items::hit_effect_at_impact`.
        let hit_effect =
            crate::logic::items::hit_effect_at_impact(&shooter_body.tech_hit_effect, ammo)
                .to_owned();
        // Вторая строка той же пары: `ShootManager::init` берёт их ОДНИМ вызовом. У ствола колонки трассера нет — источник один, патрон.
        let trace_effect = ammo.map_or_else(String::new, |ammo| ammo.trace_effect.clone());
        // `autoshot_sound` — отдельная поставочная колонка, не тот же файл под другим именем.
        let shot_sound = match fire_mode {
            accuracy::FireMode::Autoshot => weapon.autoshot_sound.clone(),
            accuracy::FireMode::Aimed | accuracy::FireMode::Snapshot => weapon.shot_sound.clone(),
        };
        // `sub_546900(shooter, this+4)`: клетка, ИЗ которой стреляют, запоминается сейчас и возвращается в состоянии `1`.
        let home = [shooter_body.position[0], shooter_body.position[1]];
        let mp_at_pull = shooter_body.current_mp.unwrap_or(0);
        // Ствол и прицел на высоте глаз — той же точке, между которой уже трассирует видимость; кости ствола у порта нет, `shot_bone` — открытый долг разведки.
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
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: mp_at_pull,
        };
        // «Голого» случая у оригинала нет: при пустом слоте брони `sub_584750` подставляет строку `base` из `armors.txt` (`[ДИЗ 0x58475A..0x58476F]`, [ДАН] `base`: strike 1.0/0.9/0.8/1.5, rear 2.0) — голова непокрытой цели принимает ×1.5, выстрел со спины ×2.0. [`damage::bare_body_armor`] — её [ДАН]-копия.
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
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
        };
        // Блокер — КАЖДОЕ ДРУГОЕ тело на линии; стрелок и цель исключены (контракт `shot::line_of_fire`).
        // Шага «дойдёт ли пуля» здесь больше нет: он отказывал очередь на геометрии — порт-сторонняя дверь, которой у фабрики `sub_5B71A0` нет; выстрел ставится после ценовых гейтов ВСЕГДА, стену разбирает полёт пули ([`Self::fire_one_bullet`], «пуля в стену»).
        // Список тел остался для правила «сквозь кого можно стрелять» (`R6`, перенос не закончен): не-враждебное тело стрелка по-прежнему отказывает очереди внутри `attack::resolve_pull`.
        // Кандидаты-блокеры — ПО ПРАВИЛУ шага 2 `sub_5B9540` ([`Self::line_bodies_for_shot`]): стрелок отряда стреляет сквозь любые тела, чужой — только сквозь враждебных себе.
        let bystanders: Vec<BodyCandidate> =
            self.line_bodies_for_shot(shooter_index, &[target_index]);
        // НОЛЬ пуль намеренно: `attack::resolve_pull` гонит все гейты спуска (цена режима, ОД; геометрия линии — не отказ, а исход полёта) и формулу точности ДО цикла по пулям, а при счётчике ноль цикл не идёт —
        // фабрика отказывает ровно там, где `sub_5B7360`, и не тянет ничего из ГСЧ. Пули тянутся по одной позже, в состоянии 13.
        let priced = attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            fire_mode,
            0,
            // Гейт ОЗ боевой (`sub_528330`, `attack::resolve_pull`): вне боя фабрика не спрашивает очки и реакционный выстрел не сгорает на NotEnoughMovePoints.
            self.combat_mode,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
        );
        let pull = match priced {
            Err(rejected) => {
                eprintln!(
                    "kdr level {}: shot {shooter_index} -> {target_index} rejected: {rejected:?}",
                    self.level_name
                );
                return false;
            }
            Ok(pull) => pull,
        };
        // Что сказали резолверу — для тестового шва [`Self::last_shot_from_rear`]; пишется при СПУСКЕ: оригинал считает один раз на всю очередь.
        self.last_shot_from_rear = Some(from_rear);
        // Три данных члена, прописанные в строке SHOOT ниже: число точности, которое владелец не может проследить до оружия и патрона, приходится принимать на веру. Считается здесь, пока записи заимствованы.
        let formula = shot_formula(weapon, ammo);
        // Цена один раз на спуск: `shot::mp_cost` оценивает РЕЖИМ, не пулю. Списание — ТОЛЬКО в бою (гейт `sub_5C3800` в `sub_518DF0` ≙ `mp_accounting_enabled` у [`movepoints::spend_mp`]).
        let combat_billing = self.combat_mode;
        if let Some(body) = self.try_body_mut(shooter_index) {
            body.current_mp = body
                .current_mp
                .map(|mp| movepoints::spend_mp(mp, pull.mp_spent, combat_billing));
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
            "kdr level {}: SHOOT {shooter_index} ({shooter_name}) -> {target_index} \
             ({target_name}): {rounds_spent} round(s) of {fire_mode:?} at {:.1} units, acc {}% \
             (cone {:.0}\u{b0}, falloff {:.0}), {} MP (camera={})",
            self.level_name,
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
        self.active_shot = Some(ActiveShot {
            activity: shoot_activity::ShootActivity::new(shooter_index, target_index, rounds_spent),
            weapon_slot,
            fire_mode,
            mp_at_pull,
            home,
            hit_effect,
            trace_effect,
            shot_sound,
            watched,
        });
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

    /// Одно тело стреляет в ТОЧКУ — `sub_5B71F0`, вторая фабрика выстрела движка. Та же фабрика (`sub_5AE2E0`), активность, менеджер и очередь; маска [`shoot_activity::MASK_SHOOT_POINT`], дескриптор цели строится из id САМОГО стрелка —
    /// вся разница, доказанная по байтам в [`crate::logic::shoot_activity`]. Это [`Self::fire_between`] с УДАЛЁННОЙ целевой половиной: ничего не нацелено, ничего не ранено, точка живёт лишь аргументом двух гейтов оригинала.
    /// Гейты в порядке оригинала:
    /// * `sub_4714D0` — «no weapon or ammo»: оружие вообще и патроны в нём;
    /// * `sub_5283B0` — достанет ли тело точку? НЕ воспроизведён: движок спрашивает `PassFieldCalcer`, аналога у порта нет; направление разрешающее, а единственный вызывающий целит в 1.7 от своих ног, ветка всё равно не сработала бы;
    /// * `sub_5B5D60(shooter, nullptr, point)` — «not safe shoot», линия огня, [`shot::line_of_fire`] против всех других тел;
    /// * цена режима и бюджет — шаги 1 и 2 `attack::resolve_pull`, вручную: [`attack::Target`] строить не из чего, разрешать нечего.
    /// Подключено из [`Self::bot_repair_shot`] = [`crate::logic::ai_bot::BotWorld::shoot_above_self`] — ЕДИНСТВЕННЫЙ вызывающий `sub_5B71F0` во всём движке.
    pub(in crate::level::scene) fn shoot_at_point(
        &mut self,
        shooter_index: usize,
        aim: [f32; 3],
    ) -> bool {
        if self.is_gone(shooter_index) {
            eprintln!(
                "kdr level {}: body {shooter_index} is dead and cannot fire",
                self.level_name
            );
            return false;
        }
        // Тот же слот 7, что у [`Self::fire_between`], но цели-тела нет (`sub_5B71F0` строит дескриптор из своего id): watched = стрелок.
        let watched = self.shot_camera_watched(shooter_index, None);
        if let Some(watched) = watched {
            self.look_at_shown_activity(watched);
        }
        let Some(shooter_body) = self.try_body(shooter_index) else {
            // `"bad entity"` (`0x697B94`).
            return false;
        };
        // `sub_5B23E0` + `sub_4714D0`: `"no weapon or ammo"` (`0x697BB8`). Робот-ремонтник — машина `tech.txt`, разрешается через `tech_weapon`: строка `repair_bot` несёт `weapons/hcyber` и `24,energy`, поэтому ветка достижима на поставочных данных.
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body {shooter_index} holds no weapon (no weapon or ammo)",
                self.level_name
            );
            return false;
        };
        let (weapon_slot, loaded) =
            match Self::active_weapon_slot_of(shooter_body, &self.item_tables) {
                Some((slot, rounds)) => (Some(slot), rounds),
                None => (None, None),
            };
        if !shot::has_rounds(loaded) {
            eprintln!(
                "kdr level {}: body {shooter_index}'s weapon is empty (no weapon or ammo)",
                self.level_name
            );
            return false;
        }
        let fire_mode = shooter_body.fire_mode;
        // `sub_537FF0(weapon, mode)` — `mgr+68`, один проход состояния 13 на пулю.
        let rounds_spent = shot::rounds_per_pull(weapon, fire_mode, loaded);
        let hit_effect =
            crate::logic::items::hit_effect_at_impact(&shooter_body.tech_hit_effect, ammo)
                .to_owned();
        // Вторая строка той же пары: `ShootManager::init` берёт их ОДНИМ вызовом. У ствола колонки трассера нет, источник один — патрон.
        let trace_effect = ammo.map_or_else(String::new, |ammo| ammo.trace_effect.clone());
        let shot_sound = match fire_mode {
            accuracy::FireMode::Autoshot => weapon.autoshot_sound.clone(),
            accuracy::FireMode::Aimed | accuracy::FireMode::Snapshot => weapon.shot_sound.clone(),
        };
        let home = [shooter_body.position[0], shooter_body.position[1]];
        let mp_at_pull = shooter_body.current_mp.unwrap_or(0);
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        // Шаги 1 и 2 `attack::resolve_pull` вручную: `shot::mp_cost` оценивает РЕЖИМ (для любого ствола и в очереди; отказа «режим недоступен» нет).
        let needed = shot::mp_cost(weapon, fire_mode);
        if needed > mp_at_pull {
            eprintln!(
                "kdr level {}: body {shooter_index} has {mp_at_pull} MP, needs {needed}",
                self.level_name
            );
            return false;
        }
        // `R6`: и здесь маска ШИРОКАЯ нарочно — тот же порт-сторонний шаг «дойдёт ли пуля», что у [`Self::fire_between`], с тем же обоснованием (у оригинала соответствия нет, ближайший шаг движка ходит широким лучом `sub_51FFD0`, `0x3B0000`).
        // Узкая маска `0x10000` начинается только у самой пули, [`Self::fire_one_bullet`].
        // ⚠️ `sub_5B5D60` («not safe shoot», `0x697BB8`) кандидатов НЕ отбирает (раньше комментарий приводил её как объяснение, кого исключать, — неверно): она берёт у оружия радиус (`[ДИЗ 0x5B5DD4: mulss xmm0, [0x694AF0]]`),
        // место стрелка (`sub_546990`), считает расстояние до точки и отвечает «нельзя» лишь когда радиус БОЛЬШЕ него (`[ДИЗ 0x5B5E2E: comiss xmm1, xmm0; jbe → можно]`): «не слишком ли близко», не отбор тел.
        // Из кандидатов исключён один стрелок: цели нет вовсе, и любое тело на линии оказалось бы под огнём. Те же кандидаты-блокеры по правилу шага 2 `sub_5B9540`.
        let bystanders: Vec<BodyCandidate> = self.line_bodies_for_shot(shooter_index, &[]);
        let lof = shot::line_of_fire(
            muzzle,
            Vec3::new(aim[0], aim[1], aim[2]),
            Some(&self.world_trace),
            &bystanders,
        );
        if !matches!(lof, shot::LineOfFire::Clear { .. }) {
            eprintln!(
                "kdr level {}: shot {shooter_index} -> point blocked: {lof:?} (not safe shoot)",
                self.level_name
            );
            return false;
        }
        if let Some(body) = self.try_body_mut(shooter_index) {
            body.current_mp = body.current_mp.map(|mp| mp - needed);
        }
        eprintln!(
            "kdr level {}: SHOOT {shooter_index} -> point [{:.1}, {:.1}, {:.1}]: {rounds_spent} \
             round(s) of {fire_mode:?}, {needed} MP (camera={})",
            self.level_name,
            aim[0],
            aim[1],
            aim[2],
            if watched.is_some() {
                "follows"
            } else {
                "hidden"
            },
        );
        self.active_shot = Some(ActiveShot {
            activity: shoot_activity::ShootActivity::new_at_point(shooter_index, aim, rounds_spent),
            weapon_slot,
            fire_mode,
            mp_at_pull,
            home,
            hit_effect,
            trace_effect,
            shot_sound,
            watched,
        });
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

    /// Один кадр [`Self::active_shot`] — `sub_5BBE30`, слот 1 vtable `0x697ED4`. Автомат — [`crate::logic::shoot_activity::ShootActivity`]; здесь половина, которой нужен уровень: отвечает на три вопроса визитора к сущности, тикает и исполняет заказанное:
    /// * [`ShootOrder::Turn`] — `sub_547870`, разворот на цель тем же [`crate::logic::movement::step_turn`], что у отрезка поворота на месте при ходьбе;
    /// * [`ShootOrder::Play`] — слот 6 `GraphEntity`, АНИМАЦИЯ: код становится строкой `species/*.txt` ([`crate::logic::shoot_activity::anim_action`]) и пушится рендеру; длина клипа — следующий дедлайн активности, что и растягивает выстрел по кадрам;
    /// * [`ShootOrder::FireOne`] — `sub_5BA800`, одна пуля разрешена и поднята в воздух;
    /// * [`ShootOrder::GoHome`] — `sub_5475E0`, порту делать нечего (ниже).
    /// Затем применяется каждая пуля, чей срок прилёта прошёл по часам ([`Self::apply_bullet_arrival`]) — `sub_5BA6B0` → `sub_5BA080`.
    /// ОТСТУПЛЕНИЕ: `GoHome` — no-op: у оригинала выстрел может сдвинуть тело с огневой клетки, и состояние `1` ведёт его назад; у порта выстрел тело не двигает, оно дома, и состояние `1` длится ровно кадр — как у оригинала, когда тело не уходило.
    pub(in crate::level::scene) fn advance_active_shot(&mut self, dt: f32) {
        let Some((shooter, target)) = self
            .active_shot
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
            .active_shot
            .as_ref()
            .map_or([0.0, 0.0], |shot| shot.home);
        let at_home = self.try_body(shooter).is_none_or(|placement| {
            let dx = placement.position[0] - home[0];
            let dy = placement.position[1] - home[1];
            dx * dx + dy * dy < shoot_activity::RETURN_TOLERANCE * shoot_activity::RETURN_TOLERANCE
        });
        let clock = self.clock_seconds;
        let Some(mut shot) = self.active_shot.take() else {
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
        for order in shot.activity.take_orders() {
            match order {
                ShootOrder::Turn { facing } => {
                    if let Some(placement) = self.try_body(shooter) {
                        let current = placement.facing_degrees.to_radians();
                        let (next, _) = movement::step_turn(current, facing, dt, self.anispeed);
                        // ⛔ Через шов ([`Self::set_body_facing`]): через этого писателя поворачивался дрон, стрелявший, будучи нарисован лицом в другую сторону.
                        self.set_body_facing(shooter, next);
                    }
                }
                ShootOrder::Play {
                    code,
                    sets_deadline,
                } => {
                    // Код без строки (`fldz` по умолчанию у `sub_545CF0`) ничего не играет и у оригинала отдаёт `0.0` — как дедлайн «действуй сразу».
                    let Some(action) = shoot_activity::anim_action(code) else {
                        if sets_deadline {
                            shot.activity.set_deadline(0.0);
                        }
                        continue;
                    };
                    // Жребий варианта крутится ЗДЕСЬ, один раз на заказ, тем же заходом `note_action_played`, что пишет реестр (+0x160 оригинала). Дедлайн меряется ИМЕННО выбранным клипом: у оригинала слот 6 — один вызов (анимация играет и тем же ответом ставит `+0x58`);
                    // `pool.first()` мерил бы не тот клип, если ячейка держит варианты разной длины. Ранний выход гейта (`idle::should_restart` == false — заказ не сменил движение) у оригинала возвращает ПЕРЕДАННЫЕ ЧАСЫ (`sub_448B40`): дедлайн clock+0, не длина чужого клипа.
                    let switches = self.entities.payload(shooter).map_or(true, |body| {
                        let current = body
                            .playing
                            .as_ref()
                            .map_or(SNAPSHOT_ACTION, |playing| playing.action());
                        crate::logic::idle::should_restart(current, action)
                    });
                    let clip = self.note_action_played(shooter, action);
                    self.pending_shot_action = Some((shooter, action, clip));
                    if sets_deadline {
                        let seconds = if switches {
                            clip.map_or(
                                // Пустая ячейка: вариант выбирает сам инстанс (записанное расхождение KDR-34 п. 2) — прежняя оценка пула.
                                self.anim_seconds(shooter, action),
                                |clip| self.anim_seconds_for_clip(shooter, action, clip),
                            )
                        } else {
                            0.0
                        };
                        shot.activity.set_deadline(clock + seconds);
                    }
                }
                ShootOrder::FireOne => self.fire_one_bullet(&mut shot, clock),
                // `sub_5475E0(entity, remembered cell)` — см. док метода.
                ShootOrder::GoHome => {}
            }
        }
        let hit_effect = shot.hit_effect.clone();
        // Окно «активность ещё жива»: убийство пулей происходит здесь, а `active_shot` на это время вынут; слушатель смерти спрашивает этот маркер (гейт `sub_633800(entity+48)` оригинала).
        self.shot_arrivals_live = Some(shooter);
        // Хвост `sub_5BA080`: рассылка `sub_5BAF80` ПОСЛЕ урона, НА ПУЛЮ: событие `6` (выстрел произведён) с целью МЕНЕДЖЕРА — у порта промах летит «мимо всех» без цели, а груз оригинала несёт цель активности и в промахе
        // (`sub_5833B0` говорит «under fire» ЦЕЛИ выстрела, не результату); событие `1` (взрыв) с тем, КОГО догнала пуля (`0` на промахе, включая рассеянные «мимо всех»).
        let activity_target = match target {
            ShootTarget::Body(index) => Some(index),
            // Выстрел в точку имени цели не несёт (`sub_5B71F0`) — реплики «бьют по мне» не бывает.
            ShootTarget::Point(_) => None,
        };
        for hit in shot.activity.take_arrivals() {
            let hit_body = hit.outcome.hit.then_some(hit.target).flatten();
            self.apply_bullet_arrival(shooter, hit, &hit_effect);
            if let Some(aim) = activity_target {
                self.shoot_snd_player_under_fire(shooter, aim);
            }
            self.shoot_snd_player_explosion(shooter, hit_body, &hit_effect);
        }
        self.shot_arrivals_live = None;
        if busy {
            self.active_shot = Some(shot);
            return;
        }
        // Деструктор `ActivityStatusSender` (`sub_5C11D0`): код сущности `43` с грузом `{1}` — активность закончилась. Автомат `sub_583B20` считает ПРОМАХИ (выстрел по записанной цели без попадания); третий подряд — реплика «critical miss».
        self.shoot_snd_player_activity_finished(shooter);
        eprintln!(
            "kdr level {}: SHOT DONE {shooter} -> {target:?} (camera={}, {} fired)",
            self.level_name,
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
    pub(in crate::level::scene) fn fire_one_bullet(&mut self, shot: &mut ActiveShot, clock: f32) {
        let shooter_index = shot.activity.shooter;
        let target_index = match shot.activity.target {
            ShootTarget::Body(index) => index,
            // Запись `sub_5B71F0` цели-сущности не называет — [`Self::fire_one_bullet_at_point`].
            ShootTarget::Point(point) => {
                self.fire_one_bullet_at_point(shot, clock, point);
                return;
            }
        };
        let Some(inv) = self.unit_inv else {
            return;
        };
        // Заимствование по частям, как у брата-выстрела выше.
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.entities, shooter_index),
            Self::body_of(&self.entities, target_index),
        ) else {
            return;
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            return;
        };
        let Some(health) = target_body.health else {
            return;
        };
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
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shot.mp_at_pull,
        };
        // Та же подстановка `base`-строки для голой цели, что в [`Self::fire_at_cursor`] (`[ДИЗ 0x58475A..0x58476F]`, [ДАН] `armors.txt base`).
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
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
        };
        // `R6`: САМА ПУЛЯ — узкая маска. `sub_5BDE90` строит трассировщик (`[ДИЗ 0x5BDEC6: push 0x80]`, маска `128`), конструктор `sub_4993C0` сразу идёт в `sub_5208F0` с третьей маской `0x10000` ([`Self::bodies_on_map`]) ⇒ сидящий в машине пулю НЕ перехватывает.
        // ⛔ Предикат ④ не применяется — не забывчивость: бит `0x20` маски `128` СНЯТ, пуля бьёт и по телу, из глаз которого смотрит камера ([`shot::TracerMask::skips_camera_body`]).
        // ⚠️ Геометрия луча: дуло строится на [`vision::eye_height`] — `z + 1.8` стоя ([ДИЗ sub_581870]). Раньше порт читал ветки псевдокода как сумму и стрелял с `z + 3.8`: луч шёл НАД цилиндром наведения `pick::BODY_PICK_HEIGHT` = `1.9`, и `shot::line_of_fire` на ровной земле на линии никого не находило (расхождение `R6`).
        // Кто на линии — спрашивают [`Self::fire_between`] и эта пуля; у обоих концы отрезка на уровне глаз, луч идёт на `1.8`, цилиндр до `1.9`. (`shoot_at_point` целит в ТОЧКУ; его единственный вызывающий — робот-ремонтник, стреляющий себе под ноги.)
        let bystanders: Vec<BodyCandidate> = self
            .bodies_on_map()
            .filter(|&(index, _)| index != shooter_index && index != target_index)
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect();
        let pull = match attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            shot.fire_mode,
            1,
            // Полёт пули СОЗДАННОГО выстрела (состояние 13 ≙ `sub_5BA230`) гейта ОЗ не имеет: цену спрашивает фабрика (`sub_528330`), активность летит без повторного вопроса — иначе принятый фабрикой выстрел сгорал бы тут.
            false,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
        ) {
            Err(rejected) => {
                eprintln!(
                    "kdr level {}: bullet {shooter_index} -> {target_index} not fired: \
                     {rejected:?}",
                    self.level_name
                );
                return;
            }
            Ok(pull) => pull,
        };
        let bullet = match pull.bullets.first().copied() {
            Some(bullet) => bullet,
            None => return,
        };
        // Звук выстрела ствола — В ТОЧКЕ дула, в 3-D группе одноразовых: `sub_5BA440`, вызов слота 2 `EffectPlayer`, который `sub_5BA230` делает на ПЕРВОМ проходе. Один на пулю, как у оригинала.
        if !shot.shot_sound.is_empty() {
            let variant = sound::variant_path(&shot.shot_sound);
            self.sound
                .emit_at(sound::GROUP_ONETIME, &variant, muzzle.into());
        }
        // `ShootManagerDetails::AmmoDec`, раз на `sub_5BA800`: очередь списывает ровно столько патронов, сколько разрешает пуль — по построению, а не потому что два числа сошлись.
        if let Some(slot) = shot.weapon_slot {
            if let Some(body) = self.try_body_mut(shooter_index) {
                carried::spend_rounds(&mut body.inventory, slot, 1);
            }
        }
        // «Пуля в стену»: очередь, чья линия упёрлась в геометрию, СТАРТУЕТ (гейта у фабрики нет — [`Self::ai_can_fire`], `attack::resolve_pull`), исход каждой пули решает полёт: трасса до точки удара, звук, патрон израсходован, урона цели НЕТ.
        // Так у оригинала живёт выстрел «в упор в стену»: фабрика ставит его, пуля застревает в геометрии (`sub_5BA230` → `sub_5B9540`), ни бросков, ни попадания. Запись прилёта — как у исхода 4 (стекло): цель `None`, точка — точка удара, исход-промах;
        // разброс не подбирается (стене отклонение не нужно), до стекла пуля не доходит — статическая геометрия ближе.
        if let shot::LineOfFire::BlockedByGeometry { point, .. } = pull.line {
            let tracer = shot.trace_effect.clone();
            let arrive_at = self.play_tracer_effect(&tracer, muzzle.into(), point.to_array());
            eprintln!(
                "kdr level {}: bullet {shooter_index} -> {target_index} died in the level \
                 geometry at [{:.1}, {:.1}, {:.1}] -- no damage, round spent",
                self.level_name, point[0], point[1], point[2],
            );
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at,
                target: None,
                point: point.to_array(),
                outcome: bullet,
            });
            return;
        }
        // ПЕРВАЯ пуля очереди с ПРОМАХОМ подбирает отклонение по `sub_5BDF90` (`[ДИЗ 0x5BE3C9..0x5BE458]`) — у оригинала ВНУТРИ трейса первой пули, до полёта. Кандидат, упёршийся во враждебное тело, отправляет пулю в ЗАДЕТОГО —
        // исход пишет трейс, без броска точности (`attack::resolve_certain_hit`); пустой кандидат и хвост «все восемь не годны» оставляют пулю мимо всех. Дальнейшие пули летят по посчитанному направлению ([ПСК sub_5BA230]: счётчик 1 — `sub_5BDCA0`, иначе `sub_5BDE90` напрямую) — у порта исход `bullet` без изменений.
        // ⚠️ Стрелок строится ЗАНОВО из живого реестра: `body_weapon` объединяет времена жизни тела и таблиц, старый заём продлил бы immutable borrow `self.entities` за `play_tracer_effect`/`spend_rounds` выше.
        // «Первая» — по УСТОЙЧИВОМУ счётчику записей (`sub_5BA230` `[edi+0x38]`), а не по пустоте `in_flight`: насос удаляет прилетевшие записи, и после прилёта первой пули очередь выглядела бы пустой, а следующая пуля заново прошла бы first-ветку (повторный подбор, лишние броски RNG).
        let first_bullet = shot.activity.manager.take_bullet_ordinal() == 1;
        let (bullet, stray_target) = if first_bullet && !bullet.hit {
            let fresh_shooter = Self::body_of(&self.entities, shooter_index).and_then(|body| {
                Self::body_weapon(body, &self.item_tables).map(|(weapon, ammo)| attack::Shooter {
                    muzzle,
                    weapon,
                    ammo,
                    unit_accuracy: body.effective_accuracy(),
                    sitting: body.stance == movepoints::Stance::Crouch,
                    current_mp: shot.mp_at_pull,
                })
            });
            let cone_deg = fresh_shooter
                .as_ref()
                .map_or(10.0, |shooter| attack::cone_angle_degrees(shooter.weapon));
            // Приёмочный шов: сам факт подбора направления; очередь из N пуль с промахами обязана насчитать РОВНО ОДИН такой заход.
            self.scatter_picks += 1;
            let stray = scatter_first_miss_in(
                &self.entities,
                &mut self.rng,
                &self.alignment,
                shooter_index,
                target_index,
                muzzle,
                aim,
                cone_deg,
            );
            match (fresh_shooter, stray) {
                (Some(shooter), Some((victim, distance))) => {
                    // Target по ЗАДЕТОМУ: его броня/тыл/сопротивления/пул — как у цели выше.
                    let mut resolved = (bullet, None);
                    if let (Some(victim_body), Some(victim_health)) = (
                        Self::body_of(&self.entities, victim),
                        Self::body_of(&self.entities, victim).and_then(|body| body.health),
                    ) {
                        let worn = victim_body
                            .inventory
                            .iter_group(crate::logic::death::Group::Body)
                            .find_map(|(_, item)| item.armor(&self.item_tables));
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
                            from_rear: Self::shot_from_rear(
                                victim_body.facing_degrees,
                                muzzle,
                                victim_aim,
                            ),
                            resistances: victim_body.resistances,
                            health: victim_health,
                        };
                        resolved = (
                            attack::resolve_certain_hit(
                                &shooter,
                                &victim_target,
                                bullet.accuracy_percent,
                                distance,
                                &mut self.rng,
                            ),
                            Some(victim),
                        );
                    }
                    resolved
                }
                _ => (bullet, None),
            }
        } else {
            (bullet, None)
        };

        // «Исход 4»: трасса от дула к цели ловит меш целого destructible-объекта ДО тела ([ДИЗ] исход трассы «4 = именованный объект»): СТЕКЛО ломается ([`Self::destroy_object`], точка пересечения — точка удара для разлёта), урон телу НЕ наносится,
        // пуля израсходована (прилёт БЕЗ цели — тот же вид записи, что у точки прилёта; разрушенное имя в AABB-поиск прилёта не попадает). ОТСТУПЛЕНИЕ: линия огня исход 4 не различает: прицел сквозь стекло разрешён, перехват только у летящей пули.
        // Трассер (`EffectPlayer` слот 3, `sub_5BA690`) идёт ПОСЛЕ выбора задетого тела и перехвата мешом — к ФАКТИЧЕСКОМУ концу трассы, а не к исходному прицелу: у оригинала трасса первой пули уже развёрнута подбором, и рисуемый путь обязан совпадать с решённым исходом.
        // Тем же вызовом (`sub_49F010`, §6.1) снимается АБСОЛЮТНОЕ время прилёта — оно целиком едет в поле записи `+0x4C`, `now` второй раз не прибавляется; нет системы/слоя — 0, «мгновенно».
        let tracer = shot.trace_effect.clone();
        let aim_point = [aim.x, aim.y, aim.z];
        let glass = self.destructible_mesh_hit(muzzle.into(), aim_point);
        let tracer_to = glass
            .as_ref()
            .map(|(_, point)| *point)
            .or_else(|| {
                stray_target
                    .and_then(|victim| self.try_body(victim))
                    .map(|victim| {
                        [
                            victim.position[0],
                            victim.position[1],
                            vision::eye_height(
                                victim.position[2],
                                victim.stance == movepoints::Stance::Crouch,
                            ),
                        ]
                    })
            })
            .unwrap_or(aim_point);
        let arrive_at = self.play_tracer_effect(&tracer, muzzle.into(), tracer_to);
        if let Some((name, point)) = glass {
            eprintln!(
                "kdr level {}: bullet {shooter_index} -> {target_index} caught by object \
                 {name:?} (исход 4) at [{:.1}, {:.1}, {:.1}] -- тело без урона, пуля израсходована",
                self.level_name, point[0], point[1], point[2],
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
            return;
        }

        shot.activity.push_bullet(shoot_activity::PendingHit {
            arrive_at,
            target: stray_target.or(Some(target_index)),
            // Точка прилёта — прицел цели на момент спуска: пуля, промахнувшаяся мимо тела (и стреляного), у оригинала ловится объектом по исходу трассы, у порта — габаритом вокруг этой точки.
            point: [aim.x, aim.y, aim.z],
            outcome: bullet,
        });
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
    ) {
        let shooter_index = shot.activity.shooter;
        let Some(muzzle) = self.body_aim_point(shooter_index) else {
            return;
        };
        // `sub_5BA440` — вызов слота 2 `EffectPlayer`, который `sub_5BA230` делает на первом проходе. Он выше исхода и играет для точечного выстрела как для любого — это делает робота-ремонтника СЛЫШИМЫМ.
        if !shot.shot_sound.is_empty() {
            let variant = sound::variant_path(&shot.shot_sound);
            self.sound.emit_at(sound::GROUP_ONETIME, &variant, muzzle);
        }
        if let Some(slot) = shot.weapon_slot {
            if let Some(body) = self.try_body_mut(shooter_index) {
                carried::spend_rounds(&mut body.inventory, slot, 1);
            }
        }
        eprintln!(
            "kdr level {}: bullet {shooter_index} -> point [{:.1}, {:.1}, {:.1}] (no target \
             entity: sub_5B71F0's descriptor names the shooter)",
            self.level_name, point[0], point[1], point[2],
        );
        // «Исход 4»: тот же перехват мешем, что у выстрела по телу — сегмент дуло → точка прицела, ближайший целый destructible ДО точки; пуля израсходована стеклом: прилёт переносится в ТОЧКУ ПЕРЕСЕЧЕНИЯ.
        if let Some((name, hit_point)) = self.destructible_mesh_hit(muzzle, point) {
            eprintln!(
                "kdr level {}: bullet {shooter_index} -> point caught by object {name:?} \
                 (исход 4) at [{:.1}, {:.1}, {:.1}]",
                self.level_name, hit_point[0], hit_point[1], hit_point[2],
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
            return;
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
    /// `shot_sound`/`autoshot_sound` из `weapons.txt` по [`Self::fire_mode`] на фабрике.
    pub(in crate::level::scene) shot_sound: String,
    /// Кого смотрит камера, пока идёт выстрел — ответ слота 7 `CameramanImp` (`sub_52AD60`, [`Self::shot_camera_watched`]). Обычно ЦЕЛЬ; `None` — слот ответил `nullptr` (гейт маски либо shoot-чекбоксы), выстрел играется за кадром.
    pub(in crate::level::scene) watched: Option<usize>,
}

/// ≙ `sub_5BDF90` — подбор отклонения ПЕРВОЙ пули очереди под УЖЕ решённый ПРОМАХ. Оригинал не «сыплет» разброс, а ПОДБИРАЕТ отклонение под исход: промах ищет кандидата, который в цель не бьёт; задеть можно только ВРАЖДЕБНОГО и только если стреляет не игрок. Алгоритм дословно:
/// 1. конус = `tan(max_scatter°·π/180)`, умолчание `10°` (`v79 = 10.0`, `WeaponInfo+0x98`);
/// 2. случайный перпендикуляр направления прицела — арифметика движка (`(y²+z², −x·y, −x·z)`, нормировка; на строго осевом направлении вырождается в ноль, как у оригинала), повёрнутый на случайный угол `φ ∈ [0, 2π)` вокруг направления
///    (`sub_4B0950`/`sub_4B07C0` не вскрыты — поворот формулой Родрига, ОТСТУПЛЕНИЕ);
/// 3. `full = перпендикуляр · конус · |прицел|`;
/// 4. восемь долей `{0..7} · 0.125` от `full` в перемешанном порядке — Fisher-Yates вперёд (`j = rand % (i+1)`); ⚠️ движок крутит `libc rand()`, порт — генератором сцены (`Lehmer::next_below`): генераторы различаются, устройство совпадает;
/// 5. кандидат `k`: направление `normalize(прицел + full·frac_k)`, широкий луч по телам (`sub_51FFD0`, без стрелка). При промахе ГОДЕН: пустой луч ИЛИ задел ВРАЖДЕБНОГО (`sub_5767A0` ≙ `hostile_between_in`);
///    НЕ ГОДЕН: бьёт в цель, задел кого-то при стрелке отряда игрока (`[ДИЗ 0x5BE402 cmp eax,4]`), задел невраждебного;
/// 6. хвосты: промах без кандидата — исходная случайная дельта (у порта «мимо всех» ⇒ `None`), попадание без кандидата — отклонение 0, пуля ровно в прицел (у порта попадание уже в цель).
/// Свободная функция (не метод сцены) ради заимствований `fire_one_bullet`: тела стрелка и цели заняты, подбор берёт сцену кусками — `&entities`, `&mut rng`, `&alignment`.
/// Возвращает `(задетый, дистанция до его цилиндра)` — пуля с упавшим в тело лучом попадает в него БЕЗ броска точности (исход пишет трейс, [`attack::resolve_certain_hit`]).
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_first_miss_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> Option<(usize, f32)> {
    let delta = aim - muzzle;
    let len = delta.length();
    if len <= f32::EPSILON {
        return None;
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
        return None;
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
    let side_is_player = entities
        .entry(shooter_index)
        .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
    // Кандидаты луча — все тела кроме стрелка (цель НЕ исключена: кандидат, бьющий в цель, промаху не годен — отдельный гейт ниже).
    let candidates: Vec<BodyCandidate> = entities
        .walk(
            registry::ANY_KIND,
            registry::ANY_TEAM,
            registry::PLACE_ON_MAP,
        )
        .filter(|&(number, _)| number != shooter_index)
        .map(|(number, entry)| BodyCandidate {
            id: number as u32,
            base: entry.payload().placement().position,
        })
        .collect();
    for frac_index in order {
        let frac = frac_index as f32 * 0.125;
        let cand = delta + full * frac;
        let clen = cand.length();
        if clen <= f32::EPSILON {
            continue;
        }
        let dir_k = cand / clen;
        match shot::line_of_fire(muzzle, muzzle + dir_k * len, None, &candidates) {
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
                return Some((hit, distance));
            }
            // Пустой луч — годен: пуля уходит мимо всех.
            _ => return None,
        }
    }
    None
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
    /// Самострел, мёртвые тела, нет оружия/пула, недоступный режим, перекрытая линия огня — строки отказа в образе не восстановлено, подсказка не врёт числом.
    NothingToDo,
}
