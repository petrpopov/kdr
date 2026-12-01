//! Бой: броски и гранаты.

use crate::level::scene::*;

impl GameScene {
    /// Кольцо оранжевых огней под ВЫБРАННЫМ телом — `small_selection` из `3DEffects.txt`, два слоя `SelectionEffect` над одним центром. Рисунок и все числа — поставочных данных ([`crate::level::particles::SelectionParams`] несёт таблицу и дизассемблер движения); НЕ оригинала — то, КТО его запрашивает.
    /// ⛔ UNRESOLVED в движке: единственный потребитель строки `small_selection` — `sub_449A90` = слот 24 `RealEntity`/`Person`/`Vehicle` (`SetEffect(slot, action)`, слот `3` — кольцо), но прямых вызывающих у неё ноль; из 60 косвенных `call [reg+0x60]` ни один не передаёт литерал `3`;
    /// флаг, которым они охраняются, поднимается только внутри `sub_4444A0` и `sub_449A90`, а конструкторы его чистят — цепочка замыкается на себя, по корпусу подсистема недостижима, чего не может быть: владелец сфотографировал кольцо в живом оригинале. Моделируемая портом цепочка выбора (`Selector` → `SetActive` → событие `11`) слота 24 не касается.
    /// Запись и следующая зацепка (Frida-хук на `sub_49EA10`, spawn-by-name) — `recon-selection-marker.md`. ОТСТУПЛЕНИЕ: порт ведёт кольцо от выбора — то, что игрок видит у оригинала; решение порта, не разведка.
    /// Ничего не возвращает без выбора, без `small_selection` в таблице и без размещения у выбранного — молчаливый пропуск, как у `set_event_effect_sprites` для материала, не зарегистрированного уровнем.
    #[must_use]
    /// Спрайт-маркер летящей гранаты — заглушка ПОЛИГОНА полёта. У оригинала летит МОДЕЛЬ предмета (`sub_537C50` = `item_model`, колонку `trace_effect` движок не читает); временного скин-инстанса для предмета у порта нет, по полилинии ([`grenade::Flight`](crate::logic::grenade::Flight)) едет один яркий спрайт (ОТСТУПЛЕНИЕ).
    /// Материал — тот же зарегистрированный, что у кольца выделения: канал [`Self::selection_ring_sprites`] проверен, другие материалы пришлось бы сначала регистрировать в атласе.
    pub(in crate::level::scene) fn grenade_flight_sprites(
        &self,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        // Материал маркёра — ПЕРВЫЙ слой системы `trace_effect` САМОЙ гранаты (колонка grenades.txt, напр. trace_parabola_gray → материал tracer_gray_rocket_smoke); материал кольца выделения рисовал ярко-жёлтый шар («жёлтый шарик»). Нет системы у гранаты (прочерк/нет в таблице) — маркёр не рисуется:
        // у оригинала летит МОДЕЛЬ (fiery_granade.skel), а не частица (ОТСТУПЛЕНИЕ).
        let mut groups: Vec<(String, Vec<crate::level::particles::ParticleSprite>)> = Vec::new();
        for throw in &self.inflight.throws {
            if throw.brawl_hidden {
                continue;
            }
            let Some((flight, started)) = throw.flight.as_ref() else {
                continue;
            };
            // Щит летит моделью предмета, маркёра у порта для неё нет (у гранаты — колонка `trace_effect`).
            let ThrowPayload::Grenade(grenade) = &throw.payload else {
                continue;
            };
            let Some(def) = self
                .audio
                .effect_table
                .effects(&grenade.trace_effect)
                .first()
                .cloned()
            else {
                continue;
            };
            let t = (self.world.clock_seconds - started).clamp(0.0, flight.duration);
            // Линейная интерполяция по полилинии `sub_40DA40`: узлы пишутся на каждом шаге интегрирования, ломаная и есть траектория оригинала.
            let position_at = |t: f32| {
                flight
                    .nodes
                    .windows(2)
                    .find(|w| w[1].0 >= t)
                    .map_or(flight.landing, |w| {
                        let (t0, a) = w[0];
                        let (t1, b) = w[1];
                        let k = if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 };
                        [
                            a[0] + (b[0] - a[0]) * k,
                            a[1] + (b[1] - a[1]) * k,
                            a[2] + (b[2] - a[2]) * k + 0.15,
                        ]
                    })
            };
            // Голова дуги + короткий затухающий хвост из недавних точек: читается как полёт, а не одинокая пуля-спрайт.
            let mut sprites = Vec::with_capacity(5);
            for step in 0..5 {
                let step = step as f32;
                let tail = step * 0.035;
                let brightness = 1.0 - step * 0.2;
                sprites.push(crate::level::particles::ParticleSprite {
                    position: position_at((t - tail).max(0.0)),
                    size: 0.09 - step * 0.012,
                    color: [brightness, brightness, brightness, brightness],
                    uv: [0.0, 0.0, 0.5, 0.5],
                    orientation: crate::level::particles::SpriteOrientation::Billboard,
                });
            }
            if let Some(group) = groups.iter_mut().find(|(name, _)| name == &def.material) {
                group.1.extend(sprites);
            } else {
                groups.push((def.material, sprites));
            }
        }
        groups
    }

    /// Мировая точка, в которую целится бросок или выстрел, когда цель — ТЕЛО: его собственная позиция, как читает `sub_5B6E20` (`sub_546990` на сущности цели) перед `sub_5AE600`. НЕ точка глаз, которую строит [`Self::fire_between`] для линии огня: взрыв меряется от лежащей гранаты до объёма каждого тела ([`crate::logic::blast::deliver`] строит объём от `BlastTarget::position`), подъём прицела сдвинул бы каждое тело дальше от каждого взрыва на константу.
    pub(in crate::level::scene) fn body_aim_point(&self, index: usize) -> Option<[f32; 3]> {
        self.try_body(index).map(|placement| placement.position)
    }

    /// Одно тело бросает АКТИВНЫЙ метательный предмет в мировую точку, взрыв достаёт каждого живого
    /// вокруг. Предмет — [`Self::throw_item_slot_of`] ≙ `sub_516A10(inv, 772)` (открывает
    /// `ThingThrowManager`, `sub_5AE600`), не руки; арифметика броска у порта только для гранаты —
    /// два других бита отвергаются поиском в `grenades.txt`. Цепочка `ThrowActivity` →
    /// `GrenadeThrowManager` → `ParadiseExpMan`:
    /// ```text
    /// grenade::max_throw_distance   -- sub_527CC0, may this body reach that far
    /// grenade::throw_accuracy_percent + effective_scatter_radius -- sub_527310 * 0.01f, then 1 - p
    /// grenade::scatter_landing      -- sub_5BC640, TWO draws, where it actually falls
    /// explosion::Blast::from_grenade -- sub_537850 + sub_5BE550 + sub_521550, radius and damage
    /// blast::deliver                -- sub_401760, the per-body falloff and the three entries
    /// ```
    /// Чего НЕТ: ОД не списываются (`grenades.txt` колонка `mp_to_activate`: `handy_grenade` 15,
    /// `plasma_bomb` 30 → `+0x74`, но акцессор `sub_537FB0` все семь вызывающих читают как
    /// ДАЛЬНОСТЬ — `sub_5B3880` прибавляет к дальности магазина и подменяет `sub_527CC0`; списание
    /// броска не найдено, как у [`Self::use_medikit`]; выстрел платит — цену доказывает
    /// `sub_53AFE0`); нет полёта и отскоков (`sub_40DA40` строит параболу с `grenade_max_bounce`,
    /// порт детонирует в точке приземления; пять точек входа детонации по исходу трассы
    /// `sub_5BE6C0` схлопнуты в одну); метатель не исключается (`sub_401760` никого не пропускает:
    /// граната у ног ранит и тебя); броня не применяется — допущение
    /// [`crate::logic::blast::BlastTarget`]. Разрушаемое ломается ([`Self::smash_destructibles`],
    /// [`crate::logic::explosion::Blast::breaks_body`],
    /// [`crate::logic::explosion::MAX_CHAIN_DEPTH`]).
    /// `sub_5B5E50` — «безопасен ли бросок в точку», вопрос акта атаки ИИ (`sub_5B6E20`) перед
    /// `ThrowActivity`: 1. радиус — `sub_537850` начинки ПРЕДМЕТА (`[fld dword ptr [ecx + 0x80]]`,
    /// колонка `range` `grenades.txt`, как у [`crate::logic::explosion::Blast::from_grenade`]),
    /// только у человека: слот 5 нечеловека даёт `0` (`{ДИЗ 0x5B5E9D..0x5B5EA2}`), «человек» —
    /// [`PopulationPlacement::role`](crate::logic::placement::PopulationPlacement::role), `item_range` подаёт вызывающий ([`AiWorld::fire`]); 2. ×1.2 в
    /// ДВОЙНОЙ точности — `{ДАН 0x697C08}` = `double 1.2`, `{ДИЗ 0x5B5EB6..0x5B5ECA}` `cvtps2pd` →
    /// `mulsd` → `cvtpd2ps` (не `f32 * 1.2f32`: на `1.5` `1.8` против `1.8000001`, закреплено
    /// тестом); 3. самозапрет, когда радиус СТРОГО больше дистанции (`{ДИЗ 0x5B5F14..0x5B5F21}`
    /// `comiss xmm1, xmm0` / `jbe`); равенство разрешает; 4. пустое имя подкоманды актора — сразу
    /// «можно»: имя заполняется ПОСЛЕ самозапрета (`{ДИЗ 0x5B5F64..0x5B5F94}`) и только у стороны
    /// `2`/`8` с контекстом (игрок, сторона `4`, проходит); 5. обход подкоманды
    /// ([`Self::subteam_walk`], `(0x700, 0x0A, 0x3B0000)`): сосед ближе радиуса (строгий `comiss`,
    /// `{ДИЗ 0x5B606B}`) стороны ровно `8` или `2` (`{ДИЗ 0x5B6084}`, `{ДИЗ 0x5B6090}`) — отказ.
    /// ⛔ ДЕФЕКТ ОРИГИНАЛА ПЕРЕНЕСЁН БУКВАЛЬНО: `{ДИЗ 0x5B6070}` `mov ecx, ebx` — контекст берётся у
    /// `ebx` = САМ БРОСАЮЩИЙ (`a1`), не сосед: `{ПСК}` `sub_403F70(v35, имя)` сравнивает имя
    /// подкоманды актора С САМИМ СОБОЙ. Итог: рядом с точкой любая сущность стороны `2`/`8`
    /// запрещает бросок; «исправленная» версия — другой закон (краснеет
    /// `a_nearby_civilian_of_another_faction_forbids_the_ai_throw`). Запись с пустым слотом реестра
    /// оригинал читал бы по нулевому указателю; здесь тихое «можно» — решение порта.
    #[must_use]
    pub(in crate::level::scene) fn throw_is_safe(
        &self,
        thrower: usize,
        item_range: f32,
        point: [f32; 3],
    ) -> bool {
        let Some(placement) = self.try_body(thrower) else {
            return true;
        };
        // 1. Радиус: человек — из начинки предмета, не человек — 0.0.
        let raw_radius = if placement.role.is_some() {
            item_range
        } else {
            0.0
        };
        // 2. ×1.2 в двойной точности, результат обратно в `float`.
        let radius = (f64::from(raw_radius) * 1.2) as f32;
        // 3. Самозапрет: радиус СТРОГО больше дистанции(я, точка).
        if radius > distance3(placement.position, point) {
            return false;
        }
        // 4. Пустое имя подкоманды — объекта нет, обход не запускается.
        if placement.subteam.is_empty() {
            return true;
        }
        // 5. Обход: сосед ближе радиуса от ТОЧКИ и стороны `2`/`8` — отказ. Сравнения имён нет: у оригинала оно сравнивает имя актора с самим собой (дефект, док выше).
        for (_, entry) in self.world.entities.walk(
            registry::ANY_KIND,
            u32::from(registry::TEAM_ENEMY | registry::TEAM_CIVILIAN),
            registry::ANY_PLACE,
        ) {
            if radius > distance3(entry.payload().placement().position, point)
                && matches!(
                    entry.word().team(),
                    registry::TEAM_ENEMY | registry::TEAM_CIVILIAN
                )
            {
                return false;
            }
        }
        true
    }

    /// `false`, когда ничего не брошено: нет `unit_inv.txt`, метатель мёртв, нет метательного активного предмета, нет статов `people.txt`, чем бросать, или точка вне досягаемости.
    pub(in crate::level::scene) fn throw_between(
        &mut self,
        thrower_index: usize,
        aim: [f32; 3],
    ) -> bool {
        self.throw_between_at(thrower_index, aim, None)
    }

    /// [`Self::throw_between`] с целью-телом: её спрашивает слот 8 `CameramanImp` (`sub_52AEC0`), чтобы выбрать, на кого смотреть ([`Self::throw_camera_watched`]). Бросок в точку цели не несёт.
    pub(in crate::level::scene) fn throw_between_at(
        &mut self,
        thrower_index: usize,
        aim: [f32; 3],
        target: Option<usize>,
    ) -> bool {
        if self.is_gone(thrower_index) {
            eprintln!(
                "kdrport level {}: body {thrower_index} is dead and cannot throw",
                self.level.name
            );
            return false;
        }
        let Some(inv) = self.level.unit_inv else {
            eprintln!(
                "kdrport level {}: no unit_inv.txt, no throw arithmetic",
                self.level.name
            );
            return false;
        };
        let Some(thrower) = self.try_body(thrower_index) else {
            return false;
        };
        // ≙ `sub_516A10(inv, 772)` — АКТИВНЫЙ предмет, отфильтрованный маской броска ([`Self::throw_item_slot_of`]), то, что берёт `ThingThrowManager` (`sub_5AE600`); раньше `carried::grenade_slot` — только руки.
        let Some(slot) = Self::throw_item_slot_of(thrower) else {
            eprintln!(
                "kdrport level {}: body {thrower_index} has no throwable active item",
                self.level.name
            );
            return false;
        };
        // Владеемая копия: взрыв доставляется, пока тела `self.world.entities` пишутся обратно, и ничто не должно держать `self.level.item_tables` через запись.
        // Класс предмета решает менеджер (`sub_5AE600`): `4` — граната (`GrenadeThrowManager`), `& 0x300` — камера и щит (`CameraShieldThrowManager`, `sub_5BEBD0`); у порта обе ветки есть ([`ThrowPayload::Shield`], [`ThrowPayload::Camera`]).
        let payload = match thrower.inventory.slot(slot) {
            Some(item @ carried::Carried::Shield(_)) => item
                .equipment(&self.level.item_tables)
                .and_then(ShieldCharge::of)
                .map(ThrowPayload::Shield),
            // Камера — та же ветка менеджера (`sub_5BEBD0`), сторона бросившего запоминается на старте (`sub_5BEC50`: `this+24 = sub_516670(thrower)`).
            Some(item @ carried::Carried::Camera(_)) => item
                .equipment(&self.level.item_tables)
                .and_then(ShieldCharge::of)
                .map(|charge| ThrowPayload::Camera(charge, thrower.team.clone())),
            Some(item) => item
                .grenade(&self.level.item_tables)
                .cloned()
                .map(|grenade| ThrowPayload::Grenade(Box::new(grenade))),
            None => None,
        };
        let Some(payload) = payload else {
            eprintln!(
                "kdrport level {}: body {thrower_index} holds a throwable no grenades.txt/equipment.txt row backs",
                self.level.name
            );
            return false;
        };
        let (Some(strength), Some(dexterity)) = (thrower.strength, thrower.dexterity) else {
            eprintln!(
                "kdrport level {}: body {thrower_index} has no strength/dexterity to throw with",
                self.level.name
            );
            return false;
        };
        // 3-D, как меряет `sub_5BC750`: квадраты трёх осевых разностей, затем один корень.
        let from = thrower.position;
        let distance = {
            let (dx, dy, dz) = (aim[0] - from[0], aim[1] - from[1], aim[2] - from[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        let thrower_name = thrower.sys_name.clone();
        let item_name = thrower
            .inventory
            .slot(slot)
            .map_or_else(|| "?".to_owned(), |item| self.item_label(item));

        // Точность броска считается на ФАБРИКЕ (`sub_5B6E20`/`sub_567EE0`: `sub_527310 * 0.01f`), она же проверяет дальность до построения активности. Расход ГЕНЕРАТОРА (оба draw разброса) остаётся на кадр 13 — `sub_5BC640` зовётся только там.
        let accuracy_percent =
            crate::logic::grenade::throw_accuracy_percent(&inv, dexterity, distance);
        if distance > crate::logic::grenade::max_throw_distance(&inv, strength) {
            eprintln!(
                "kdrport level {}: throw {thrower_index} -> {aim:?} rejected: out of range \
                 ({distance:.1} units, acc {accuracy_percent}%)",
                self.level.name
            );
            return false;
        }
        let probability = attack::hit_probability(accuracy_percent);
        // YOLO «не показывать бой ИИ с ИИ»: бросок ИИ в тело ИИ, чей взрыв не накрывает отряд, — без камеры и со сроками клипов «сейчас» ([`Self::ai_brawl_hidden_strike`]; выключено — `false`). Точка приземления считается и для скрытого броска.
        let blast_radius = match &payload {
            ThrowPayload::Grenade(grenade) => Some(grenade.range as f32),
            ThrowPayload::Shield(_) | ThrowPayload::Camera(..) => None,
        };
        let brawl_hidden =
            self.ai_brawl_hidden_strike(thrower_index, target, Some(aim), blast_radius);

        // Активность вместо мгновенного взрыва: `sub_5AE600` строит `GrenadeThrowManager`+`ThrowActivity` (состояние 5); бросок, полёт и детонация — в [`Self::advance_active_throw`].
        self.inflight.throws.push(ActiveThrow {
            activity: throw_activity::ThrowActivity::new(thrower_index, aim, probability),
            payload,
            thrower: thrower_index,
            slot,
            flight: None,
            detonate_at: None,
            target,
            brawl_hidden,
        });
        // Бросок — тоже активность (`ActivityStatusSender`): флаги автомата промахов гаснут, как на старте ходьбы.
        self.shoot_voice_other_activity(thrower_index);
        self.note_activity_started(thrower_index);
        // Слот 8 `CameramanImp` (`sub_52AEC0`, гейт маски `0x8`): объект слежения строит фабрика броска `sub_5AE600` — как у выстрела, но со СВОИМ битом; раньше бросок камеры не имел вовсе.
        if brawl_hidden {
            self.note_ai_brawl_hidden(thrower_index, target, "throw");
        } else {
            if let Some(watched) = self.throw_camera_watched(thrower_index, target) {
                self.build_camera_take(watched, thrower_index);
            }
            // Слот 8: обёртка `DamageTake` по биту маски `0x80` ({ДИЗ 0x52AFF1}) — ПОСЛЕ выбора take, как у оригинала.
            self.build_damage_take(thrower_index);
        }

        eprintln!(
            "kdrport level {}: THROW {thrower_index} ({thrower_name}) «{item_name}» from slot {slot} -> {aim:?}: \
             {distance:.1} units, acc {accuracy_percent}%, activity queued",
            self.level.name,
        );
        true
    }

    /// Кадр летящей гранаты — `sub_5BC8F0`, слот 1 `ThrowActivity`. Машина ([`throw_activity::ThrowActivity`]) даёт заказы:
    /// * [`ThrowOrder::Turn`] — доворот, тот же [`movement::step_turn`], что у выстрела;
    /// * [`ThrowOrder::Play`] — заказ клипа через [`CharacterOutbox::throw`] и дедлайн из длины клипа (`anim_seconds`);
    /// * [`ThrowOrder::ThrowNow`] — `sub_5BE6C0`: resolve разброса (оба draw), полёт-парабола ([`grenade::flight`](crate::logic::grenade::flight) по [`LevelData::world_trace`], константы `scripts/grenade.txt`), снятие предмета с хранения (`sub_51F670`) и ПОРОГ ДЕТОНАЦИИ = длительность полёта (длина эффекта полёта в `manager+52`; у выстрела ту же роль играет время прилёта пули).
    ///   Затем детонация: часы СТРОГО больше порога — `sub_5BE9C0` рвёт гранату ([`Self::detonate_grenade`]). Активность живёт до детонации, даже когда машина уже в `2`.
    pub(in crate::level::scene) fn advance_active_throw(&mut self, dt: f32) {
        if self.inflight.throws.is_empty() {
            return;
        }
        let mut throws = core::mem::take(&mut self.inflight.throws);
        for throw in &mut throws {
            let clock = self.world.clock_seconds;
            // Кадр мира: направление и выравнивание на ТОЧКУ прицела (у выстрела — на тело).
            let (heading, turned) =
                self.try_body(throw.thrower)
                    .map_or((None, true), |placement| {
                        let delta = glam::Vec2::new(
                            throw.activity.aim[0] - placement.position[0],
                            throw.activity.aim[1] - placement.position[1],
                        );
                        if delta.length_squared() <= f32::EPSILON {
                            (None, true)
                        } else {
                            let wanted = facing::facing_from_heading(delta);
                            (
                                Some(wanted),
                                activity::is_shot_aligned(
                                    placement.facing_degrees.to_radians(),
                                    wanted,
                                ),
                            )
                        }
                    });
            throw.activity.set_frame(throw_activity::ThrowFrame {
                clock,
                heading_to_target: heading,
                turned_onto_target: turned,
            });
            throw.activity.tick();
            for order in throw_activity::take_orders(&mut throw.activity) {
                match order {
                    ThrowOrder::Turn { facing } => {
                        if let Some(placement) = self.try_body(throw.thrower) {
                            let current = placement.facing_degrees.to_radians();
                            let (next, _) = self.turn_step_as(
                                throw.thrower,
                                current,
                                facing,
                                dt,
                                throw.brawl_hidden,
                            );
                            self.set_body_facing(throw.thrower, next);
                        }
                    }
                    ThrowOrder::Play {
                        code,
                        sets_deadline,
                    } => {
                        let Some(action) = shoot_activity::anim_action(code) else {
                            // Код без строки (`fldz` у `sub_545CF0`): ничего не играет, «act again at once».
                            if sets_deadline {
                                throw.activity.set_deadline(0.0);
                            }
                            continue;
                        };
                        // Тот же порядок, что у выстрела: жребий варианта один раз на заказ, дедлайн по выбранному клипу, ранний выход гейта даёт clock+0 (ранний выход `sub_448B40`).
                        let switches =
                            self.world
                                .entities
                                .payload(throw.thrower)
                                .is_none_or(|body| {
                                    let current = body
                                        .playing
                                        .as_ref()
                                        .map_or(SNAPSHOT_ACTION, |playing| playing.action());
                                    crate::logic::idle::should_restart(current, action)
                                });
                        let clip = self.with_brawl_presentation(throw.brawl_hidden, |scene| {
                            scene.note_action_played(throw.thrower, action)
                        });
                        if !throw.brawl_hidden {
                            self.outbox.throw = Some(ClipOrder {
                                body: throw.thrower,
                                action,
                                clip,
                            });
                        }
                        if sets_deadline {
                            // {ДИЗ 0x448B40} `sub_448B40`: невидимое тело и мир под занавесом отвечают сроком `now`.
                            let seconds = if switches
                                && !throw.brawl_hidden
                                && !self.body_acts_instantly(throw.thrower)
                            {
                                clip.map_or(self.anim_seconds(throw.thrower, action), |clip| {
                                    self.anim_seconds_for_clip(throw.thrower, action, clip)
                                })
                            } else {
                                0.0
                            };
                            let end = clock + seconds;
                            throw.activity.set_deadline(end);
                        }
                    }
                    ThrowOrder::ThrowNow => {
                        let aim = throw.activity.aim;
                        // `{ДИЗ 0x5BE74E}` `sub_5BE6C0`: имя брошенного предмета — `plasma_bomb` (`sub_53BBE0`) — код `0x34` метателю; проверка ДО снятия предмета со слота (`sub_51F670` стоит в оригинале после взятия указателя).
                        let plasma = self
                            .try_body(throw.thrower)
                            .and_then(|body| body.inventory.slot(throw.slot))
                            .is_some_and(|item| {
                                matches!(item, carried::Carried::Grenade(name)
                                    if name.eq_ignore_ascii_case("plasma_bomb"))
                            });
                        self.with_brawl_presentation(throw.brawl_hidden, |scene| {
                            if plasma {
                                scene.dispatch_entity_event(
                                    throw.thrower,
                                    EntityEvent::PLASMA_BOMB_THROWN,
                                    EventArg::None,
                                );
                            }
                            match throw.payload {
                                ThrowPayload::Grenade(_) => {
                                    scene.release_grenade(
                                        throw.thrower,
                                        throw.slot,
                                        aim,
                                        &mut throw.flight,
                                    );
                                }
                                // {ВЫВ} Правило экрана: полёт кончается ПЕРВЫМ контактом, отражённого сегмента нет.
                                // Предел `0`: цикл `sub_40DA40` пишет узел на первом ударе и выходит. `-1` не годится —
                                // проверка `bounces > max_bounce` срабатывает до первого шага и обнуляет полёт.
                                ThrowPayload::Shield(_) => {
                                    scene.release_shield(
                                        throw.thrower,
                                        throw.slot,
                                        aim,
                                        &mut throw.flight,
                                        0,
                                    );
                                }
                                // Камера летит прежним путём: предел отскоков из `unit_inv.txt`.
                                ThrowPayload::Camera(..) => {
                                    let bounces = scene.level.unit_inv.map_or(
                                        crate::logic::unit_inv::GRENADE_MAX_BOUNCE_DEFAULT,
                                        |inv| inv.grenade_max_bounce,
                                    );
                                    scene.release_shield(
                                        throw.thrower,
                                        throw.slot,
                                        aim,
                                        &mut throw.flight,
                                        bounces,
                                    );
                                }
                            }
                        });
                        if let Some((flight, started)) = throw.flight.as_ref() {
                            // Летящая граната могла отклониться к отряду: такое попадание
                            // не прячем. Траектория и точка взрыва считаются в обоих случаях.
                            if let ThrowPayload::Grenade(grenade) = &throw.payload {
                                throw.brawl_hidden &= !self.brawl_blast_reaches_squad(
                                    flight.landing,
                                    grenade.range as f32,
                                );
                            }
                            let duration = if throw.brawl_hidden {
                                0.0
                            } else {
                                flight.duration
                            };
                            throw.detonate_at = Some(started + duration);
                        }
                    }
                }
            }
        }
        self.inflight.throws = throws;
        // Детонации в том же кадре, ПОСЛЕ тика всех машин: `sub_5BC8F0` зовёт `sub_5BE9C0` после диспетчера. Часы СТРОГО больше порога: порог == часы всё ещё «в полёте».
        let mut remaining = Vec::new();
        for throw in core::mem::take(&mut self.inflight.throws) {
            match throw.detonate_at {
                Some(due) if self.world.clock_seconds > due => {
                    // Полилиния последнего полёта — приёмочный шов; пишется для любого броска (запись здесь:
                    // ниже активность покидает очередь). Экран и камера тоже несут полёт `_GrenadeTracer`.
                    self.inflight.last_flight =
                        throw.flight.as_ref().map(|(flight, _)| flight.clone());
                    // Щит не взрывается: `sub_5BEEE0` кладёт его в пул. {ВЫВ} Правило порта для экрана:
                    // запись встаёт в ФАКТИЧЕСКОЙ точке посадки (первый контакт полёта), а не в точке прицела;
                    // без опоры под точкой экран не создаётся (иначе он встал бы в воздухе или в препятствии).
                    let grenade = match &throw.payload {
                        ThrowPayload::Grenade(grenade) => (**grenade).clone(),
                        ThrowPayload::Shield(charge) => {
                            let landing = throw
                                .flight
                                .as_ref()
                                .map_or(throw.activity.aim, |(flight, _)| flight.landing);
                            match self.shield_stand(landing) {
                                Some(at) => self.place_shield(at, charge),
                                None => eprintln!(
                                    "kdrport level {}: shield {} landed at {landing:?} with no \
                                     standable surface under it; not placed",
                                    self.level.name, throw.thrower
                                ),
                            }
                            continue;
                        }
                        ThrowPayload::Camera(charge, team) => {
                            self.place_camera(throw.activity.aim, charge, team);
                            continue;
                        }
                    };
                    let thrower = throw.thrower;
                    let landing = throw
                        .flight
                        .as_ref()
                        .map_or(throw.activity.aim, |(flight, _)| flight.landing);
                    let outer_aim = self.inflight.strike_aim.replace(throw.target);
                    let hidden = throw.brawl_hidden
                        && !self.brawl_blast_reaches_squad(landing, grenade.range as f32);
                    self.with_brawl_presentation(hidden, |scene| {
                        scene.detonate_grenade(thrower, &grenade, landing);
                    });
                    self.inflight.strike_aim = outer_aim;
                    // Запись умирает вместе со взрывом: manager+60 = 0, state == 2 — активности больше нет.
                }
                _ => remaining.push(throw),
            }
        }
        self.inflight.throws = remaining;
    }

    /// ≙ флаг `dword_70BE18` (`sub_40DA40`): физика гранаты инициализируется при ПЕРВОМ использовании, не при загрузке сцены. Читатель — [`crate::logic::grenade::load_physics`] (≙ `sub_40D840`: дефолты кода + перечитание `Scripts/grenade.txt`).
    pub(in crate::level::scene) fn grenade_physics(
        &mut self,
    ) -> crate::logic::grenade::GrenadePhysics {
        if self.inflight.grenade_physics.is_none() {
            self.inflight.grenade_physics =
                Some(crate::logic::grenade::load_physics(&self.level.assets));
        }
        self.inflight.grenade_physics.unwrap()
    }

    /// Кадр раскрытия руки — `sub_5BE6C0`, manager vtbl\[2\]. Resolve разброса (оба draw — тот же вызов, что был в [`Self::throw_between`]), ПОЛЁТ по параболе ([`grenade::flight`](crate::logic::grenade::flight), шаг-рейкаст по [`LevelData::world_trace`], константы `scripts/grenade.txt` через [`CombatInFlight::grenade_physics`] ≙ ленивый `sub_40D840`)
    /// и снятие предмета с хранения (`sub_516A10` + `sub_51F670` — первое действие оригинального слота). Эффект полёта — спрайт-маркер по полилинии ([`Self::grenade_flight_sprites`]), его длительность и есть порог детонации.
    pub(in crate::level::scene) fn release_grenade(
        &mut self,
        thrower: usize,
        slot: usize,
        aim: [f32; 3],
        flight: &mut Option<(crate::logic::grenade::Flight, f32)>,
    ) {
        let Some(inv) = self.level.unit_inv else {
            return;
        };
        let Some(placement) = self.try_body(thrower) else {
            return;
        };
        // Точка вылета — НАД полом, как дуло у выстрела: у оригинала трассер строится от `manager+16..24` (точка B), писатель не разведан, но старт с уровня ног кладёт НАЧАЛО дуги на 4e-5 НИЖЕ поверхности пола — односторонние треугольники оттуда не ловятся, и граната проваливается сквозь мир до потолка времени.
        // Высота глаз — тот же литерал, которым порт поднимает дуло (`vision::eye_height`).
        let mut from = placement.position;
        from[2] = vision::eye_height(
            placement.position[2],
            placement.stance == movepoints::Stance::Crouch,
        );
        let (Some(strength), Some(dexterity)) = (placement.strength, placement.dexterity) else {
            return;
        };
        // {ДИЗ sub_5BC750 case 0xD} расстояние меряется от `sub_546990` бросающего (позиция тела), не от точки вылета над полом.
        let distance = {
            let at = placement.position;
            let (dx, dy, dz) = (aim[0] - at[0], aim[1] - at[1], aim[2] - at[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        self.inflight.last_throw_distance = Some(distance);
        let resolved = match blast::resolve_throw(
            &inv,
            dexterity,
            strength,
            distance,
            aim,
            &mut self.world.rng,
        ) {
            Ok(resolved) => resolved,
            Err(rejected) => {
                eprintln!(
                    "kdrport level {}: grenade {thrower} release rejected: {rejected:?}",
                    self.level.name
                );
                return;
            }
        };
        // Граната покидает руку в кадре броска, что бы ни было дальше — `sub_5BE6C0` снимает её первым делом.
        let released = self
            .try_body_mut(thrower)
            .and_then(|body| body.inventory.take(slot));
        // Событие хранилища «предмет ушёл» (код 28): курсор быстрого доступа переезжает на следующий предмет рюкзака.
        if let Some(released) = released {
            self.reseat_fast_access_after_removal(thrower, &released);
        }
        // Полёт: один прогон, `sub_520FE0` → `sub_40DA40`; шаг-рейкаст — только геометрия уровня, сущности не задеваются. Точка прицела поднимается ДО ТРАССИРУЕМОЙ поверхности (вниз-луч): логический z клетки бывает НИЖЕ виденного пола (0.0999 против 0.11 на china_town) — дуга «прокусывает» пол за ~0.15 до цели, первый отскок начинается у порога, а не в точке прицела.
        let mut aim = resolved.landing;
        if let Some(hit) =
            self.level
                .world_trace
                .cast([aim[0], aim[1], aim[2] + 2.0], [0.0, 0.0, -1.0], 50.0)
        {
            aim[2] = aim[2].max(hit.point[2]);
        }
        let started = self.world.clock_seconds;
        let computed = self.throw_flight(
            from,
            aim,
            inv.grenade_max_bounce,
            crate::logic::grenade::MAX_FLIGHT_TIME,
        );
        eprintln!(
            "kdrport level {}: grenade {thrower} released: scatter r {:.2}, landed {:?}, \
             flight {:.2}s, {} bounces",
            self.level.name,
            resolved.scatter_radius,
            computed.landing,
            computed.duration,
            computed.bounces,
        );
        *flight = Some((computed, started));
    }

    /// Полёт брошенного предмета — парабола `sub_40DA40` с отскоками от уровня и частей объектов; общий для гранаты и щита (оба летят `_GrenadeTracer`, `sub_520FE0`).
    pub(in crate::level::scene) fn throw_flight(
        &mut self,
        from: [f32; 3],
        aim: [f32; 3],
        max_bounce: i32,
        max_time: f32,
    ) -> crate::logic::grenade::Flight {
        let physics = self.grenade_physics();
        let clock = self.world.clock_seconds;
        // Шаг-рейкаст оригинала `sub_40DF10` берёт ближайшее из трёх: меш уровня (слот 14 с маской 2), части объектов (все, кроме `ghost`, и не разрушенные), сущности `sub_401EE0`. Объектов-частей у порта прежде в трассе не было — граната летела сквозь стекло.
        let mut step = |origin: [f32; 3], direction: [f32; 3], max_distance: f32| {
            nearest_world_hit(
                &self.level,
                &self.objects,
                clock,
                origin,
                direction,
                max_distance,
            )
            .map(|hit| (hit.point, hit.normal, hit.distance))
        };
        crate::logic::grenade::flight_limited(from, aim, max_bounce, max_time, &physics, &mut step)
    }

    /// Конец трассы пули по направлению `delta` от дула: `sub_5208F0` берёт ближайшее из уровня (исход 2), объекта (4) и тела (3), иначе точка на `50` вдоль луча (`this+40 = origin + dir * 50`, исход 1).
    /// Тела — все на карте, кроме стрелка (цель не исключена: отклонённый луч может зацепить и её), треугольниками своей позы ([`Self::bullet_bodies`]).
    pub(in crate::level::scene) fn bullet_trace_end(
        &mut self,
        shooter: usize,
        muzzle: Vec3,
        delta: Vec3,
    ) -> BulletTraceEnd {
        // {ДИЗ sub_5208F0} `v7 = dir * 50.0 + origin`: длина луча без попаданий.
        let trace_reach = 50.0;
        let direction = delta.normalize_or_zero();
        if direction == Vec3::ZERO {
            return BulletTraceEnd {
                point: muzzle,
                body: None,
            };
        }
        let geometry = nearest_world_hit(
            &self.level,
            &self.objects,
            self.world.clock_seconds,
            muzzle.to_array(),
            direction.to_array(),
            trace_reach,
        );
        let reach = geometry.as_ref().map_or(trace_reach, |hit| hit.distance);
        let end = muzzle + direction * reach;
        let bodies = self.bullet_bodies_on_ray(&[shooter], muzzle, end);
        match shot::line_of_fire(muzzle, end, None, &bodies) {
            shot::LineOfFire::BlockedByBody {
                id,
                point,
                distance,
            } => BulletTraceEnd {
                point,
                body: Some((id as usize, distance)),
            },
            _ => BulletTraceEnd {
                point: muzzle + direction * reach,
                body: None,
            },
        }
    }

    /// Кадр раскрытия руки для щита — `sub_5BEC50`, слот 2 `CameraShieldThrowManager`: предмет снимается с хранения (`sub_51F670`), разброса нет (`this+4 = *a3`), полёт тот же `_GrenadeTracer`;
    /// пока длится эффект полёта (`this+16`), щит в воздухе, потом `sub_5BEEE0` кладёт его в пул ([`Self::place_shield`]).
    /// {ВЫВ} Правило порта для ЭКРАНА: полёт кончается первым контактом (предел `max_bounce = 0`, отражённого
    /// сегмента нет), а запись встаёт в фактической точке посадки ([`Self::shield_stand`]). Сток ставит экран
    /// в точку прицела после задержки полёта; отскоки у него меняют только задержку. `-1` не годится: цикл
    /// `sub_40DA40` выходит до первого шага и полёт обнуляется.
    pub(in crate::level::scene) fn release_shield(
        &mut self,
        thrower: usize,
        slot: usize,
        aim: [f32; 3],
        flight: &mut Option<(crate::logic::grenade::Flight, f32)>,
        max_bounce: i32,
    ) {
        let Some(placement) = self.try_body(thrower) else {
            return;
        };
        let mut from = placement.position;
        from[2] = vision::eye_height(
            placement.position[2],
            placement.stance == movepoints::Stance::Crouch,
        );
        let released = self
            .try_body_mut(thrower)
            .and_then(|body| body.inventory.take(slot));
        if let Some(released) = released {
            self.reseat_fast_access_after_removal(thrower, &released);
        }
        let started = self.world.clock_seconds;
        let computed = self.throw_flight(
            from,
            aim,
            max_bounce,
            crate::logic::grenade::MAX_FLIGHT_TIME,
        );
        eprintln!(
            "kdrport level {}: shield {thrower} released: aim {aim:?}, flight {:.2}s, landing {:?}",
            self.level.name, computed.duration, computed.landing
        );
        *flight = Some((computed, started));
    }

    /// Опора под фактической посадкой экрана: луч вниз от точки контакта в пределах [`SHIELD_LANDING_DROP`].
    /// `None` — опоры нет (полёт кончился в воздухе) или она глубоко ниже (контакт со стеной/сводом):
    /// экран не ставится, чтобы не создать его внутри препятствия. {ВЫВ} Проверка поверхности перед
    /// [`Self::place_shield`]; луч видит и меши объектов (`nearest_world_hit`), как трасса полёта.
    #[must_use]
    pub(in crate::level::scene) fn shield_stand(&self, landing: [f32; 3]) -> Option<[f32; 3]> {
        let hit = nearest_world_hit(
            &self.level,
            &self.objects,
            self.world.clock_seconds,
            [landing[0], landing[1], landing[2] + SHIELD_LANDING_LIFT],
            [0.0, 0.0, -1.0],
            SHIELD_LANDING_LIFT + SHIELD_LANDING_DROP,
        )?;
        Some([landing[0], landing[1], hit.point[2]])
    }

    /// Детонация — `sub_5BE9C0`: эффект/звук/урон/двери/поджиг в КОНЕЧНОЙ точке полилинии, когда часы догнали порог. Механика взрыва перенесена из [`Self::throw_between`] без изменений (только точка и момент).
    pub(in crate::level::scene) fn detonate_grenade(
        &mut self,
        thrower_index: usize,
        grenade: &crate::logic::items::GrenadeInfo,
        landing: [f32; 3],
    ) {
        let blast = explosion::Blast::from_grenade(grenade, landing);
        // Детонация — второй рассыльщик `sub_5BAF80` (`sub_5BE9C0`): событие `1` (взрыв) с именем эффекта grenades.txt. Плазменная граната несёт `hit_large_plasma_explosion` — строку, с которой `sub_583240` играет «saw termoplasma exlosion» бросившему.
        // Цели у груза нет (`0`): бита «попал» детонация не ставит; порядок против урона как у пуль (рассылка — хвост `sub_5BA080`/`sub_5BE9C0`, после применения).
        self.shoot_snd_player_explosion(thrower_index, None, grenade.hit_effect.as_str());
        self.detonate_blast(thrower_index, &blast, &grenade.hit_effect, "grenade", None);
    }

    /// Взрыв по площади в точке `blast.point`: общий для гранаты (`sub_5BE9C0`) и снаряда с радиусом (`sub_5BA080` → слоты `DamagerImp` → `ParadiseExpMan`, все пять входов сходятся в `sub_401760` + `sub_430B70`). `source` — только слово для журнала; `spare` — тело, которое блок обходит (стрелок у блока меньше `0.2`, {ДИЗ sub_401760} `i != a3`).
    pub(in crate::level::scene) fn detonate_blast(
        &mut self,
        thrower_index: usize,
        blast: &explosion::Blast,
        hit_effect: &str,
        source: &str,
        spare: Option<usize>,
    ) {
        let landing = blast.point;
        let blast = *blast;
        let hit_effect = hit_effect.to_owned();
        self.inflight.last_blast = Some(landing);
        let Some(inv) = self.level.unit_inv.as_ref() else {
            return;
        };
        // Каждое живое тело с пулом ОЗ — кандидат; `blast::deliver` сам отбрасывает вне радиуса. Метатель в списке намеренно (док метода).
        let targets: Vec<blast::BlastTarget> = self
            .bodies()
            .filter(|&(index, placement)| {
                Some(index) != spare && !self.is_gone(index) && placement.health.is_some()
            })
            .map(|(index, placement)| blast::BlastTarget {
                id: index as u32,
                position: placement.position,
                resistances: placement.resistances,
                health: placement.health.unwrap_or(health::Health::full(0)),
                vehicle: placement.is_vehicle,
                // Ящик позы — тот же, что ловит пулю ([`Self::bullet_body`]); без позы — цилиндр наведения.
                volume: self.bullet_posed_box(index),
            })
            .collect();
        let mut hits = blast::deliver(&blast, inv, &targets);
        // Режим «бога»: защищённое тело (и машина с экипажем отряда) взрывом не убивается и не рвётся.
        for hit in &mut hits {
            if self.god_floor(hit.id as usize, &mut hit.health_after) {
                hit.died = false;
                hit.torn_apart = false;
            }
        }
        // Звук взрыва играет сам [`Self::play_explosion_effect`] (слой системы строит `FixedSound`). Именуется данными насквозь: колонка `hit_effect` `grenades.txt` для системы, ячейка `Sound File` этой системы для файла. `hit_shine_explosion1` и родня звуковой ячейки не несут — граната с таким эффектом тиха: ответ поставочной таблицы, не пробел.
        // ВИДЕН сам взрыв. `sub_5BE9C0` читает `info + 0x84` = `GrenadeInfo::hit_effect` и отдаёт строку в `sub_546EA0` — перегрузку `play`, которая САЖАЕТ ЭФФЕКТ НА ЗЕМЛЮ (`call 0x40E580` → `fstp [ebp-4]`), а не оставляет на высоте удара. Маршрут Ground ([`effects::PlayRoute::Ground`]) — набор `sub_49CE60`, из которого порождаются вспышки/искры/дым взрыва;
        // путь попадания (`sub_49F010`) эти id молча съел бы.
        self.play_explosion_effect(&hit_effect, landing);
        // Взрыв с типом урона `flame` вдобавок ПОДЖИГАЕТ ЗЕМЛЮ — `ParadiseExpMan` (`sub_430BD0`) → `DSBridge` слот 3 → `FireMan` слот 3 (`sub_52CA00`). `"ground_flame"` — одна из ровно двух строк, зашитых во всё семейство эффектов ([`effects::GROUND_FLAME`], VA `0x69135C`).
        // Тип урона — из колонок урона гранаты: `sub_430BD0` идёт по слотам урона и шлёт в `FireMan` слот с типом `6`, поэтому загорается от ЛЮБОГО огненного слота, не только дополнительного; `DamageType::Flame` и есть 6 (`logic::items::DamageType::code`, золотая таблица).
        // ⚠️ Что `type == 6` — именно `flame`, разведка помечает выводом из данных (`sub_52FB70` не прочитан); порт полагается на собственное сопоставление колонок, проверенное тестом таблиц.
        let flame_kind = crate::logic::items::DamageType::Flame.code();
        if blast
            .damage
            .iter()
            .any(|&(kind, _)| Some(kind) == flame_kind)
        {
            let ground = self.ground_z_at(landing);
            let clock = self.world.clock_seconds;
            // Радиус диска = радиус взрыва (`+0x18` блока параметров, `sub_52CA00` считает от него `(int)(radius*0.8+1)` клиньев), amount = СЫРАЯ сумма flame-пары БЕЗ затухания: `sub_430BD0` (строка 199) отдаёт слоту с kind == 6 ровно `a3+28+8i+4` — то, что ляжет в RiskSiteImp+4 и станет уроном КАЖДОГО 5-го шага ({ДИЗ} `sub_584A50`: величина из слота 1 источника, тип 6 захардкожен).
            let flame_amount = blast
                .damage
                .iter()
                .find_map(|&(kind, amount)| (Some(kind) == flame_kind).then_some(amount))
                .unwrap_or(0.0);
            // СТАТИЧЕСКИЙ (`self.world.grid`), не запечатанный: клетка посадки бывает заперта в запечатанной таблице (мебель/закрытые двери — все рёбра 100), и диск умирал в одной клетке — огонь взрывался «на столе» и не расползался. Расползание огня — статическая геометрия (z-гейты + евклид + базовые рёбра), как у `sub_55AB90`.
            let Self {
                audio:
                    AudioOut {
                        effects,
                        effect_table,
                        ..
                    },
                world: World { grid, rng, .. },
                ..
            } = self;
            let Some(grid) = grid.as_ref() else {
                return;
            };
            effects.ignite_ground(
                effect_table,
                grid,
                landing,
                ground,
                clock,
                blast.radius,
                flame_amount,
                rng,
            );
        }
        // Тот же взрыв распахивает любую дверь, до которой достаёт — второй акт `sub_430BD0`.
        self.blow_doors_open(&blast);
        // ...и ломает разрушаемое в радиусе — фаза 1 того же `sub_430BD0` (предикат [`explosion::Blast::breaks_body`]).
        let objects_report = self.smash_destructibles(&blast);

        eprintln!(
            "kdrport level {}: BOOM: {source} of {thrower_index} went off at {landing:?}: \
             blast r {:.1}, dmg {:?}, {} bodies caught, {objects_report}",
            self.level.name,
            blast.radius,
            blast.damage,
            hits.len(),
        );

        for hit in &hits {
            let index = hit.id as usize;
            let before = self
                .try_body(index)
                .and_then(|body| body.health)
                .map_or(0, |health| health.current);
            if let Some(body) = self.try_body_mut(index) {
                // То же правило, что у пути выстрела: штраф ран двигается с КАЖДЫМ изменением здоровья ([`treatment::StatPenalties::after_health_change`]) по пулу, который сцена держала.
                let delta = hit.health_after.current - before;
                body.stat_penalties
                    .after_health_change(delta, hit.health_after);
                body.health = Some(hit.health_after);
            }
            // И живые каналы той же парой (`sub_526BE0`).
            let delta = hit.health_after.current - before;
            self.wound_channels_after_health_change(index, delta, hit.health_after);
            eprintln!(
                "kdrport level {}:   blast hit body {index}: {:.2} units out, falloff {:.4}, \
                 hp {before} -> {}, shock {}, electric {}{}{}",
                self.level.name,
                hit.distance,
                hit.falloff,
                hit.health_after.current,
                hit.shock,
                hit.electric,
                if hit.died { ", DEAD" } else { "" },
                if hit.torn_apart { ", TORN APART" } else { "" },
            );
            // Шок/электричество — мимо HP, в очки хода и точность, как у пули (`sub_5844B0`).
            self.apply_stun(index, hit.shock, hit.electric, hit.died);
            // Строка ленты «Повреждение» — как у пули ({ПСК sub_5299B0}), до сообщения о смерти.
            self.announce_damage_pairs(index, &hit.reported);
            if hit.died {
                // У взрыва тоже есть хозяин: `ParadiseExpMan` несёт бросившего в тот же `sub_518BC0`, убийство гранатой засчитывается как убийство пулей.
                self.retire_dead_body(index, hit.torn_apart, Some(thrower_index));
            }
            // Урон взрывом тоже НЕ паникует — вторая дверь «по попаданию» снята решением владельца; панику оценивает только начало хода (`sub_5AD060`).
        }
        // То же событие урона, что пугает, поднимает «в меня стреляли»: `sub_5A44A0` слушает урон, а не стрельбу, взрыв достаёт до него, как пуля. Единственной цели нет — применима только половина `NEAR_MISS_RADIUS`, от точки, где граната реально легла.
        if !hits.is_empty() {
            self.note_shot_landed(thrower_index, landing, None);
        }

        // Оверлей дальности оценён в мире, где эти тела ещё стояли.
        self.overlay.invalidate();
    }
}

/// Одна летящая граната — `GrenadeThrowManager` (`sub_5BE4D0`) + `ThrowActivity` (`sub_5BC4A0`) этой сцены.
pub(in crate::level::scene) struct ActiveThrow {
    /// Машина [`throw_activity::ThrowActivity`] — поворот, замах (12), бросок (13).
    pub(in crate::level::scene) activity: throw_activity::ThrowActivity,
    /// Что летит: строка `grenades.txt` (урон/эффекты нужны в кадре детонации, а слот к тому моменту пуст — `sub_5BE6C0` снимает предмет с хранения, `sub_5BE9C0` уничтожает) или заряд щита.
    pub(in crate::level::scene) payload: ThrowPayload,
    /// Бросающий — владелец активности (`activity+44`) и хозяин урона взрыва.
    pub(in crate::level::scene) thrower: usize,
    /// Слот, из которого предмет снимается в кадре броска (`sub_51F670`).
    pub(in crate::level::scene) slot: usize,
    /// Полёт, посчитанный в кадре броска (`sub_40DA40`): полилиния + момент старта на часах сцены — для спрайт-маркера; `None`, пока кадр 13 не наступил.
    pub(in crate::level::scene) flight: Option<(crate::logic::grenade::Flight, f32)>,
    /// Отложенная детонация: порог `GrenadeThrowManager+52` — длительность проигранного эффекта полёта; взрыв, когда часы сцены СТРОГО больше (`sub_5BE9C0`). `None` до кадра броска.
    pub(in crate::level::scene) detonate_at: Option<f32>,
    /// Тело, в которое бросали (бросок по телу); `None` — бросок в точку. Только для YOLO «случайные жертвы» ([`CombatInFlight::strike_aim`]).
    pub(in crate::level::scene) target: Option<usize>,
    /// YOLO «не показывать бой ИИ с ИИ»: клипы и доворот бросающего со сроком «сейчас» ([`GameScene::ai_brawl_hidden_strike`]). Выключено — всегда `false`.
    pub(in crate::level::scene) brawl_hidden: bool,
}

/// Груз активной броска: гранату взрывает кадр детонации, щит кладёт в пул щитов.
pub(in crate::level::scene) enum ThrowPayload {
    Grenade(Box<crate::logic::items::GrenadeInfo>),
    Shield(ShieldCharge),
    /// Камера: колонки те же (`charge`/`range`/`effects_visuals`), плюс команда бросившего.
    Camera(ShieldCharge, String),
}

/// Ближайшее, что видит шаг-рейкаст `sub_40DF10` и трасса `sub_5208F0` (исходы 2 и 4): статичное октодерево уровня (без объектов) и объектный проход по живым матрицам деталей с маской снаряда ([`FireTrace::for_projectile`]: `ghost` и разрушенные пропускаются).
/// Раньше статику брали из [`LevelData::world_trace`], где грани объектов лежат со слепка загрузки: разрушенный объект (`big_block_12` на cityhall) оставался в трассе невидимым, и ракеты танка рвались о пустое место, хотя линия огня его уже не видела.
pub(in crate::level::scene) fn nearest_world_hit(
    level: &LevelData,
    objects: &WorldObjects,
    clock_seconds: f32,
    origin: [f32; 3],
    direction: [f32; 3],
    max_distance: f32,
) -> Option<crate::logic::world_trace::Hit> {
    use crate::logic::world_trace::RayCast;
    FireTrace::for_projectile(level, objects, clock_seconds).cast_ray(
        origin,
        direction,
        max_distance,
    )
}

/// Где кончилась трасса пули ([`GameScene::bullet_trace_end`]).
pub(in crate::level::scene) struct BulletTraceEnd {
    /// Точка конца: тело, геометрия или `50` вдоль луча.
    pub(in crate::level::scene) point: Vec3,
    /// Тело, в которое упёрлась трасса (исход `3`), и дистанция до его объёма.
    pub(in crate::level::scene) body: Option<(usize, f32)>,
}

/// Подъём луча опоры над точкой посадки экрана, метры: точка контакта вытолкнута вдоль нормали
/// на `reflect-distance` (`0.01`), луч обязан начаться выше неё.
const SHIELD_LANDING_LIFT: f32 = 0.05;

/// Насколько ниже точки посадки ещё может лежать опора, метры. Контакт со стеной или сводом
/// оставляет под точкой пол далеко внизу — такой экран не ставится. {ВЫВ} Порог порта.
const SHIELD_LANDING_DROP: f32 = 0.3;
