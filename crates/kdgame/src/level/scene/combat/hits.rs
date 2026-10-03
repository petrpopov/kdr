//! Бой: попадания, раны, анимации действий.

use crate::level::scene::*;

impl GameScene {
    /// M13 (P1-16): `sub_5BA080` -- one bullet's already-decided outcome finally lands.
    ///
    /// This is the second half of what used to be [`Self::fire_between`]'s tail, per bullet and one
    /// frame (at least) later: the HP pool, the stat penalty, the panic roll, the impact effect and
    /// its sound, the "в меня стреляли" alert, and the retirement of a body that died.
    ///
    /// A target that is ALREADY dead when the bullet lands is skipped: `sub_5BA6B0` re-traces a
    /// record whose target has left the registry, and the closest this port has to "left the
    /// registry" is [`Self::retire_dead_body`] having run.
    /// **п.24 аудита (§D-хвост): `sub_526BE0` — раны пересчитывают ЖИВЫЕ каналы**
    /// точности (A[10]) и ловкости (A[13]) при КАЖДОЙ смене ОЗ. `[ДИЗ 0x526C16..0x526C8A]`:
    ///
    /// ```text
    /// 0x526c0d  cmp eax(тек.ОЗ канала A[7]), esi(макс.ОЗ записи) ; равны -> ветка полного ОЗ
    /// 0x526c27  divss xmm1, xmm0                       ; доля = ΔОЗ / макс.ОЗ
    /// 0x526c30  call 0x5b23e0 (запись: точность)       ; база из ЗАПИСИ, не из канала
    /// 0x526c3e  mulss / cvttss2si / call 0x5140d0      ; канал += trunc(база × доля)
    /// 0x526c67  call 0x514140                          ; то же ловкости (A[13])
    /// 0x526c73  (полное ОЗ) call 0x5b23e0 -> 0x5140d0  ; канал += база — а писатель
    ///                                                  ; 0x5140e8..0x514103 клампит [0, база],
    ///                                                  ; то есть ровно «поставить запись»
    /// ```
    ///
    /// Писатели `sub_5140D0`/`sub_514140` — ПРИБАВЛЕНИЕ с клампом `[0, база записи]`
    /// (`[ДИЗ 0x5140f5: add eax,[ebp+8]; jns->0; cmp edi; cmovg edi]`). Урон шлёт
    /// ОТРИЦАТЕЛЬНОЕ Δ (`[ДИЗ 0x584f23: sub eax, до]`), лечение — положительное; каналы
    /// падают и восстанавливаются пропорционально доле здоровья. Пара с
    /// [`treatment::StatPenalties`] — у оригинала `sub_526BE0` и `sub_526B50` стоят рядом
    /// во всех трёх местах смены ОЗ (`sub_584D60` урон, `sub_52E540` аптечка, `sub_530710`
    /// реген импланта).
    ///
    /// Ловкость ниже меняет и цену шага — сразу за каналами пересчитывается движение
    /// ([`Self::refresh_movement_of`], формулы те же, что у стойки/бега).
    pub(in crate::level::scene) fn wound_channels_after_health_change(
        &mut self,
        index: usize,
        delta: i32,
        after: crate::logic::health::Health,
    ) {
        {
            let Some(placement) = self.try_body_mut(index) else {
                return;
            };
            if (placement.accuracy.is_none() && placement.dexterity.is_none())
                || after.max <= 0
                || delta == 0
            {
                return;
            }
            let (record_accuracy, record_dexterity) =
                (placement.record_accuracy, placement.record_dexterity);
            if after.current >= after.max {
                // Полное здоровье — ровно запись (ветка 0x526c73: прибавка базы + кламп).
                placement.accuracy = Some(record_accuracy as f32);
                placement.dexterity = Some(record_dexterity);
            } else {
                // Δ-ветка: канал += trunc(база × Δ / макс), кламп [0, база].
                let share = |base: i32| -> i32 {
                    ((base as f32) * (delta as f32) / (after.max as f32)).trunc() as i32
                };
                let accuracy = placement.accuracy.unwrap_or(0.0) as i32 + share(record_accuracy);
                placement.accuracy = Some(accuracy.clamp(0, record_accuracy.max(0)) as f32);
                let dexterity = placement.dexterity.unwrap_or(0) + share(record_dexterity);
                placement.dexterity = Some(dexterity.clamp(0, record_dexterity.max(0)));
            }
        }
        self.refresh_movement_of(index);
    }

    /// **п.24 аудита (§D-хвост): живой пересчёт движения** — вес, перевес, цена шага и
    /// стартовые ОЗ хода из ТЕКУЩЕГО инвентаря и ТЕКУЩИХ каналов, теми же формулами, что
    /// строили снимок при загрузке ([`movepoints::character_movement`]). У оригинала
    /// читатели (`sub_516B20` веса, `sub_581A90` перевеса, цена шага) ходят по ЖИВЫМ
    /// каналам — снимок порта протухал при любом изменении снаряжения после загрузки
    /// (подбор, торговля, drag&drop) и при ранах (ловкость — цена шага).
    ///
    /// Зовётся там, где оригинал спрашивает: врата ходьбы, лист персонажа/прилавок
    /// (показ веса), и после пересчёта ран. Базы силы/ловкости — сами каналы
    /// (раненая ловкость уже в них), бонус силы — живое поле.
    pub(in crate::level::scene) fn refresh_movement_of(&mut self, index: usize) {
        let Some(unit_inv) = self.unit_inv else {
            return;
        };
        // Разбор по полям (`R4a1`): телу нужен mutable заём реестра, а весу — таблицы.
        let Self {
            entities,
            item_tables,
            item_sets,
            ..
        } = self;
        let Some(placement) = Self::body_of_mut(entities, index) else {
            return;
        };
        // ⛔ Только ЛЮДИ: снимок техники строит другой конструктор (`tech_movement`,
        // `vehicle_mp_per_hex`) — пересчитывать его пешеходными формулами нельзя.
        if placement.section != Section::People {
            return;
        }
        let Some(movement) = placement.movement.as_mut() else {
            return;
        };
        let (strength, dexterity) = (
            placement.strength.unwrap_or(movement.strength),
            placement.dexterity.unwrap_or(movement.dexterity),
        );
        movement.strength = strength;
        movement.dexterity = dexterity;
        // Вес — по живому инвентарю: слот за слотом, той же `weigh_equipment_cell`.
        let mut carried_weight = 0.0f32;
        let mut unweighed_items = Vec::new();
        for slot in 0..placement.inventory.slot_count() {
            if let Some(item) = placement.inventory.slot(slot) {
                if let Some(name) = item.sys_name() {
                    movepoints::weigh_equipment_cell(
                        name,
                        item_tables,
                        item_sets,
                        &mut carried_weight,
                        &mut unweighed_items,
                    );
                }
            }
        }
        movement.carried_weight = carried_weight;
        movement.unweighed_items = unweighed_items;
        movement.max_weight = movepoints::max_weight(strength, placement.strength_bonus, &unit_inv);
        movement.overloaded = movepoints::is_overloaded(
            movement.carried_weight,
            strength,
            placement.strength_bonus,
            &unit_inv,
        );
        // ⛔ `turn_start_mp`/`mp_per_hex` остаются снимком: у оригинала их читатели тоже
        // ходят по живым каналам (сила/ловкость), но пересчёт меняет экономику хода и
        // калиброванные прогоны — снятие оговорки требует перекалибровки (вопрос
        // владельцу, KNOWN_DIVERGENCES §п.24).
    }

    pub(in crate::level::scene) fn apply_bullet_arrival(
        &mut self,
        shooter: usize,
        hit: shoot_activity::PendingHit,
        effect: &str,
    ) {
        // P1-18: a record with no target entity -- `sub_5B71F0`'s. `sub_5BA6B0` still walks it off
        // the list on the frame the clock passes its arrival, which is all that happens here: every
        // arm of `sub_5BA080`'s switch takes the target as its first argument.
        //
        // Кроме похода по списку, прилёт БЕЗ цели пробивает разрушаемые объекты —
        // «radius <= 0» ветка `sub_430BD0`: у оригинала трассировка видит меши объектов
        // (исход трассы «4» = именованный объект) и ломает их БЕЗУСЛОВНО, без проверки
        // прочности. у порта есть и СООТВЕТСТВУЮЩИЙ ПЕРЕХВАТ В ПОЛЁТЕ
        // ([`Self::fire_one_bullet`]/[`Self::fire_one_bullet_at_point`] →
        // [`Self::destructible_mesh_hit`], «исход 4»), так что сюда пуля доходит, только
        // если объектный меш её не поймал; объект ищется габаритом
        // ([`objects::LevelObject::box_aabb`]) вокруг точки прилёта: точка внутри или на
        // границе AABB первой разрушаемой ещё целой записи (неравенство включительное) —
        // разрушить. Линия огня исход 4 по-прежнему НЕ различает (расхождение —
        // `KNOWN_DIVERGENCES.md`).
        if hit.target.is_none() {
            let point = hit.point;
            let victim = self
                .level_objects
                .iter()
                .find(|object| {
                    object.is_destructible()
                        && !self.level_objects.is_destroyed(&object.name)
                        && object.box_aabb().is_some_and(|(low, high)| {
                            (0..3).all(|axis| low[axis] <= point[axis] && point[axis] <= high[axis])
                        })
                })
                .map(|object| object.name.clone());
            if let Some(name) = victim {
                self.destroy_object(&name, "bullet", Some(point));
            }
            return;
        }
        let Some(target_index) = hit.target else {
            return;
        };
        let Some(inv) = self.unit_inv else {
            return;
        };
        if self.is_gone(target_index) {
            return;
        }
        let Some(health) = self.try_body(target_index).and_then(|body| body.health) else {
            return;
        };
        let bullet = hit.outcome;
        let lost = bullet.damage.map_or(0, |block| block.health_lost);
        let mut after = health;
        after.apply_delta(-lost);
        // Режим «бога» headless-прогона ([`Self::debug_god_mode`]): защищённое тело ОЗ не
        // теряет ниже единицы. Зажим ПОСЛЕ обычного применения — урон считается честно, а
        // зажимает только итог; мёртвым защищённое тело от пули стать не может.
        if after.current < 1
            && (self.god_bodies.contains(&target_index)
                || self
                    .try_body(target_index)
                    .is_some_and(|body| self.god_teams.contains(&body.team)))
        {
            after.current = 1;
        }
        let died = after.is_dead();
        if let Some(body) = self.try_body_mut(target_index) {
            // M11-fix (audit F3): the stat penalty moves with EVERY health change -- `sub_526B50`.
            body.stat_penalties
                .after_health_change(after.current - health.current, after);
            body.health = Some(after);
        }
        // п.24 аудита: раны — в ЖИВЫЕ каналы (`sub_526BE0`, рядом с `sub_526B50` у
        // оригинала): точность/ловкость падают долей потерянного здоровья.
        self.wound_channels_after_health_change(
            target_index,
            after.current - health.current,
            after,
        );
        // Телеметрия headless-прогона: пуля ДОЛЕТЕЛА (попала или прошла мимо). acc/roll/dist
        // едут на самой пуле ([`attack::BulletResolved`]) — состояние менеджера `+0x58` оригинала.
        let roll_note = bullet
            .roll
            .map_or("certain".to_owned(), |roll| format!("roll {roll:.3}"));
        self.note_trace(
            "shot_hit",
            Some(shooter),
            Some(target_index),
            format!(
                "acc={}% {roll_note} dist={:.1} landed={} zone={:?} hp={} -> {}{}",
                bullet.accuracy_percent,
                bullet.distance,
                bullet.hit,
                bullet.zone,
                health.current,
                after.current,
                if died { " DEAD" } else { "" }
            ),
        );
        // Разрыв на части (`tears_the_body_apart`, бит `0x200000`) считается ДО печати, чтобы
        // владелец видел его в той же строке, что и смерть.
        let torn_apart = died
            && bullet
                .damage
                .is_some_and(|block| damage::tears_the_body_apart(block.total, &inv));
        let damage_note = bullet.damage.map_or(String::new(), |block| {
            // `тип(до->после)`: база — колонки таблиц, «после» — то, что прошло броню и фаллофф;
            // на равенстве броня цели против этого слота не сыграла.
            let slots: Vec<String> = block
                .slots
                .iter()
                .map(|slot| format!("{:?}({}->{})", slot.damage_type, slot.base, slot.scaled))
                .collect();
            format!(", dmg [{} -> hp -{}]", slots.join(" + "), block.health_lost)
        });
        if bullet.hit {
            eprintln!(
                "kdr level {}: HIT {shooter} -> {target_index}: acc {}% {}{}, zone {:?}, \
                 hp {} -> {}{}",
                self.level_name,
                bullet.accuracy_percent,
                roll_note,
                damage_note,
                bullet.zone,
                health.current,
                after.current,
                if died {
                    if torn_apart {
                        ", DEAD (torn apart)"
                    } else {
                        ", DEAD"
                    }
                } else {
                    ""
                },
            );
        } else {
            eprintln!(
                "kdr level {}: MISS {shooter} -> {target_index}: acc {}% vs {}, zone -",
                self.level_name, bullet.accuracy_percent, roll_note,
            );
        }
        if bullet.hit {
            // Ветка `v41 == 1` дамагера `sub_584D60` — выстрел пришёлся
            // В ГОЛОВУ (коды зон `sub_537790`: 1=голова, 2=корпус, 3=руки, 4=ноги; порт та же
            // нумерация — `hit_zone::zone_code`). Жертве уходит код `39` «critical hurt»
            // (`[ПСК 0x584D60: sub_518BA0(a2, 0x27, 0)]`), стрелявшему — код `38` «lucky
            // strike» с жертвой в грузе (`[0x584D6E: sub_518BA0(shooter, 0x26, &victim)]`),
            // гейт враждебности цели стоит в самом обработчике
            // ([`Self::human_sound_strategy`], как у оригинала). Обе рассылки — ДО стратегии
            // смерти: у оригинала ветка `39`/`38` стоит раньше хвоста с `sub_518BC0`.
            if bullet.zone == Some(damage::HitZone::Head) {
                self.dispatch_entity_event(target_index, EntityEvent::from_raw(39), EventArg::None);
                self.dispatch_entity_event(
                    shooter,
                    EntityEvent::from_raw(38),
                    EventArg::Target { body: target_index },
                );
            }
            // (решение владельца 2026-09-09): попадание БОЛЬШЕ не паникует тело.
            // Прежняя дверь «Блок F-b» (roll_panic по попаданию) снята — оригинал оценивает
            // панику ТОЛЬКО в начале хода узла (`sub_5AD060` из `AiSide::panic_gate`).
            if let Some(impact) = self
                .try_body(target_index)
                .map(|placement| placement.position)
            {
                self.play_effect_sound(effect, impact);
                // Блок D:...и наконец ВИДНО, куда попали. `sub_5BA080` играет эффект по имени,
                // которое даёт `sub_5B9D60` ([`effects::ShotEffects::name_for`]): коды 2/3/4 —
                // `hit_effect` патрона, 5 — зашитый `"hit_shield"`, 0/1 — ничего.
                //
                // ⚠️ **Именно здесь, а не в `fire_between`.** Урон и звук применяются в момент
                // ПРИЛЁТА пули, а не нажатия: `sub_5BA6B0` зовёт `sub_5BA080` только когда часы
                // догнали время прилёта. Эффект в `fire_between` вспыхнул бы на кадр раньше самой
                // пули.
                //
                // Контракт крови (симптом владельца «фонтанов крови нет вовсе»): эффект
                // патрона ПО ЖИВОМУ ТЕЛУ идёт ДВУХТОЧЕЧНЫМ маршрутом `sub_5BA440` →
                // `sub_546DD0` → `sub_49BF30` (набор `{6,18,19,20,26,28,31,42}` — фонтаны 26 и
                // декали 31 в нём ЖИВУТ), а не выстрельным `sub_49F010`, где 26/31 нет. `from` —
                // точка прилёта пули, `to` — позиция жертвы; обе сырыми, посадку на землю эта
                // перегрузка не делает.
                //
                // Разведка 26.09 (глазная «кровь у дронов»): у попадания ДВА потребителя
                // имени -- ветвь A живой цели берёт `hit_effect` ПАТРОНА (dword_711244
                // выстрела), ветвь B техники (`sub_537B60`-менеджер) -- `hit_effect`
                // СТРОКИ техники (`sub_537840` = запись+168; [ДАН] у 47/59 строк tech.txt
                // он ПУСТ -- дрон при попадании визуально молчит). Пустое имя не играет
                // ни эффекта, ни звука (`sub_5BA080` выходит).
                let system = if self
                    .try_body(target_index)
                    .is_some_and(|placement| placement.is_tech || placement.is_robot)
                {
                    self.try_body(target_index)
                        .map_or_else(String::new, |placement| placement.tech_hit_effect.clone())
                } else {
                    effects::ShotEffects::name_for(effects::OUTCOME_HIT_ENTITY, effect).to_owned()
                };
                let victim = hit.point;
                if !system.is_empty() {
                    self.play_effect_sound(&system, impact);
                    self.play_body_hit_effect(&system, victim, impact);
                }
                // Блок D ≙ `sub_584C60` (`UsualHumanDriver` слот 0) -- кровавый след у раненого
                // тела, `sub_49E780` с ЗАШИТЫМ ключом `"fresh_meat"`. Связь «урон -> визуал» в
                // оригинале идёт не из формулы урона, а из соседнего объекта-политики того же
                // `EntityDamager`; порт вывел формулу и не заметил стоящий рядом драйвер.
                //
                // Шаг 3: `MeatEffect` (id 43) перенесён, кровь РИСУЕТСЯ. Вызов переведён
                // с `play_at` на [`effects::EffectManager::play_fresh_meat`] -- `sub_49E780` не
                // имеет набора id, она требует у первого слоя ровно 43, и фильтр `sub_49EA10`
                // (`play_at`) её бы молча съел.
                //
                // ⛔ Соседний `sub_584AF0` (тяжесть попадания 1..4) НЕ перенесён: он сравнивает с
                // тремя глобальными float `dword_703EFC`/`703F00`/`703F04`, значений которых нет
                // ни в отчёте разведки, ни здесь. Выдуманные пороги выбирали бы вариант крови
                // увереннее, чем это позволяют факты.
                //
                // Контракт `sub_584C60`: вызов ДВУХТОЧЕЧНЫЙ — `from` = точка попадания, `to` =
                // позиция жертвы с `z = земля + 1.0`; след идёт ПО ЛИНИИ from→to (разброс 10.0,
                // гравитация 6.0 — константы `MeatSystem`). И хвост того же слота: фонтан
                // `hit_large_blood` ([`effects::HIT_LARGE_BLOOD`], «посадка на землю»
                // `sub_49CE60`) в точке `2*to − from` — зеркальной к точке попадания сквозь
                // жертву, — с аргументом `to = to` (направление «на вылет», контракт разведки
                // `sub_49E780`).
                // Разведка 26.09: кровь и мясо -- слот 0 `UsualHumanDriver` (`sub_584C60`)
                // -- драйвер ЖИВОЙ цели; у техники кровавого драйвера НЕТ (её смерть --
                // взрыв `death_effect` в `VehicleDeathStrategy`), на технику блок молчит.
                let meat_to = [impact[0], impact[1], self.ground_z_at(impact) + 1.0];
                let clock = self.clock_seconds;
                let target_is_tech = self
                    .try_body(target_index)
                    .is_some_and(|placement| placement.is_tech || placement.is_robot);
                if !target_is_tech {
                    self.effects
                        .play_fresh_meat(&self.effect_table, victim, meat_to, clock);
                    let fountain_at = [
                        2.0 * meat_to[0] - victim[0],
                        2.0 * meat_to[1] - victim[1],
                        2.0 * meat_to[2] - victim[2],
                    ];
                    let fountain_ground = self.ground_z_at(fountain_at);
                    self.effects.play_ground(
                        &self.effect_table,
                        effects::HIT_LARGE_BLOOD,
                        fountain_at,
                        meat_to,
                        fountain_ground,
                        clock,
                    );
                }
                // M11: "в меня стреляли" -- `sub_5A44A0`, which fires on a DAMAGE event and so
                // needs the bullet to have landed. A killing shot still alerts the neighbours.
                self.note_shot_landed(shooter, impact, Some(target_index));
                // M12 (P1-12): ...and event `5` of `CivilianNode`'s observer, a DIFFERENT event
                // with a different reach (`sub_598AB0` only ever fires for the body that was hit).
                self.note_civilian_hit(shooter, target_index);
            }
            // Ранения (симптом владельца «когда в персонажа попадают — фигурка стоит без
            // движения»): повреждатель `sub_584D60` пихает ЖЕРТВЕ код `4` (или `7` при сумме
            // физ. слотов урона более 40 — [`damage::hit_reaction`]) через слот 6 сущности
            // (`[0x584E9E..0x584EB5]`) — тот же переводчик `sub_545CF0`, чью таблицу разбирает
            // [`shoot_activity::anim_action`]: 4 → `Action::Hurt`, 7 → `Action::Fall`. Жребий
            // варианта клипа крутится ЗДЕСЬ ([`Self::note_action_played`], как у выстрела), пуш
            // уезжает последним в [`Self::take_character_pushes`]. Это НЕ очередь активностей —
            // прямой заказ клипа поверх текущего движения.
            //
            // ⛔ Смертельное попадание клип ранения не заказывает: у оригинала пихаются ОБА кода
            // (4/7 от повреждателя и 3 от стратегии гибели), и в один кадр выигрывает поздний
            // код 3 (`Death`); порт поздний не дублирует — расхождение записано в
            // `oracle/KNOWN_DIVERGENCES.md`. Гейт бита `0x10` повреждателя у оригинала не дочитан
            // — для пуль заказ считается безусловным (там же).
            if !died {
                let action = if bullet.reaction == Some(damage::HitReaction::Heavy) {
                    Action::Fall
                } else {
                    Action::Hurt
                };
                let clip = self.note_action_played(target_index, action);
                self.pending_hit_action = Some((target_index, action, clip));
            }
        }
        if died {
            // M11-fix (audit F7): the entity bit `sub_584D60` sets when ONE event takes
            // `explosion_damage_base` points or more -- per BULLET, because the original's bit is
            // set by one damage EVENT clearing the threshold. The killer is the body that pulled
            // the trigger: `sub_518BC0(victim, killer_entity)` is reached from the damage path
            // with the shooter's entity id, and that id is what `sub_5D0020` looks the side up by.
            self.retire_dead_body(target_index, torn_apart, Some(shooter));
        }
        // п.31 аудита (§A8): рассылка `sub_5BAF80` (события `6`/`1` шины игры) зовётся НЕ
        // здесь, а в цикле прилётов [`Self::advance_active_shot`] — грузу нужна цель
        // АКТИВНОСТИ, а промах у порта долетает записью без цели (ранний выход выше).
    }

    /// Ячейка `(стойка, класс, действие)` с тем же пустым фолбэком в `Stay`, каким играет
    /// инстанс ([`crate::level::skin_pass::Instance::pool_for`]). Пустой срез — у тела нет
    /// пулов вовсе; иначе всегда непуст (фолбэк в непустой `stay`).
    pub(in crate::level::scene) fn anim_action_pool(
        &self,
        body: usize,
        action: Action,
    ) -> &[Arc<Clip>] {
        let Some(pools) = self.body_pools(body) else {
            return &[];
        };
        let stance = self
            .try_body(body)
            .map_or(movepoints::Stance::SimpleStand, |placement| {
                placement.stance
            });
        let block = pools.for_stance(stance);
        let pool = match action {
            Action::Shoot => &block.shoot,
            Action::ShootRecoil => &block.shoot_recoil,
            Action::Walk => &block.walk,
            Action::Run => &block.run,
            Action::Turn => &block.turn,
            Action::Lazy => &block.lazy,
            // Every other row falls back to `Stay`, which is exactly what
            // `crate::level::skin_pass::Instance::pool_for` will do with it.
            _ => &block.stay,
        };
        if pool.is_empty() {
            &block.stay
        } else {
            pool
        }
    }

    /// Длительность КОНКРЕТНОГО варианта клипа действия — та, которой меряется дедлайн
    /// активности ([`Self::advance_active_shot`]'s `Play` arm), когда жребий записи уже выбрал
    /// вариант ([`Self::note_action_played`]). `anispeed` — тот же обратный масштаб, что в
    /// [`Self::anim_seconds`].
    pub(in crate::level::scene) fn anim_seconds_for_clip(
        &self,
        body: usize,
        action: Action,
        clip: usize,
    ) -> f32 {
        self.anim_action_pool(body, action)
            .get(clip)
            .map_or(0.0, |clip| clip.duration() / self.anispeed)
    }

    /// M13 (P1-16): how long the body's clip for `action` plays, in unscaled level seconds.
    ///
    /// ⚠️ P7: эталон для «сколько играет действие» — теперь [`Self::anim_seconds_for_clip`]
    /// по варианту, выбранному [`Self::note_action_played`]; эта функция остаётся для мест без
    /// заказа варианта (двери, пустые ячейки) и отвечает первой ячейкой пула по прежнему правилу
    /// «любой клип пула равнодостоин» (`PopulationPlacement::walk_speed`), записанному в
    /// `oracle/KNOWN_DIVERGENCES.md`: оригинал возвращает длину реально запущенного клипа.
    pub(in crate::level::scene) fn anim_seconds(&self, body: usize, action: Action) -> f32 {
        self.anim_action_pool(body, action)
            .first()
            .map_or(0.0, |clip| clip.duration() / self.anispeed)
    }

    /// M13 (P1-16): consumes [`Self::pending_shot_action`] -- `Some((index, action, clip))` for
    /// exactly one frame each time the shooting activity asked for a clip, `None` otherwise.
    ///
    /// The same one-shot push [`Self::take_stopped_movement_action`] is, feeding the same
    /// `crate::level::gpu::GpuLevel::set_character_action_clip_override`. **This is the line the user's
    /// symptom hangs on:** without it a firing body plays its idle pool and the player cannot tell
    /// who shot.
    ///
    /// P7: вариант клипа едет ВНУТРИ заказа — он выбран (и записан в реестр) в момент
    /// заказа, тем же жребием, каким отмерен дедлайн активности; здесь его остаётся доставить.
    pub fn take_shot_action(&mut self) -> Option<(usize, Action, Option<usize>)> {
        self.pending_shot_action.take()
    }

    /// Consumes [`Self::pending_throw_action`] — [`Self::take_shot_action`]'s twin for
    /// the `ThrowActivity` clips (`sub_5BC750`'s codes 12/13).
    pub fn take_throw_action(&mut self) -> Option<(usize, Action, Option<usize>)> {
        self.pending_throw_action.take()
    }
}
